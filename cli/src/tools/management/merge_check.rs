//! The check before a git merge (`merge_check`, roadmap 3.31 PR 2): the merge base and both sides are read from git
//! (ours also from the folder), the analysis lists what both sides touched, and each finding gets a text and the
//! name of its object. Nothing is written.

use super::{commit_of, files_at, half_merged, in_work_tree, merge_bases, merging, project_paths, reads_content};
use crate::session::{same_file, Session};
use crate::tools::files::{names, OnDisk};
use crate::tools::{optional, Args, Kind, Tool};
use openecraft_core::fsys::{self, FileSystem};
use openecraft_core::merge_check::{self, Clash};
use openecraft_core::storage::merge::analysis::{analyse, Finding, Kind as Found};
use openecraft_core::storage::merge::{merge_files, Change, Side};
use openecraft_core::storage::{file_check, parse_id_key, Files};
use openecraft_core::store::journal_history::{self, Segment};
use openecraft_core::store::{fold, layout, split_stopped_save};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub const TOOL: Tool = Tool {
    name: "merge_check",
    help: tr_const!("Lists before a git merge of a project folder or split project what both sides touched since their merge base: properties and objects edited on both sides, objects one side deleted and the other changed, IDs, tags, wire numbers and page numbers given to different objects (a tag or wire number with whether each side gave it automatically or typed it), clashes of client numbers and different file formats. Only reads: the folder, the index and the branches stay as they are"),
    params: &[
        optional("theirs", Kind::Str, tr_const!("Git revision of the other side (default: the upstream branch of the current one)")).no_file(),
        optional("ours", Kind::Str, tr_const!("Git revision of our side (default: the files in the folder, changes not committed included)")).no_file(),
        optional("path", Kind::Str, tr_const!("Project folder, its .oecproj file or the index of a split project (.oecp); default: the open project, on the command line the current folder")),
    ],
    needs_project: false,
    run,
};

pub(super) type Names = HashMap<u64, String>;

/// The files of a merge without their history, and the tags each side gave automatically since the base.
pub(super) struct Sides {
    pub base: Files,
    pub ours: Files,
    pub theirs: Files,
    pub marks: [BTreeSet<String>; 2],
}

impl Sides {
    /// The sides of the files read with their history.
    pub fn of(mut base: Files, mut ours: Files, mut theirs: Files) -> Result<Sides, String> {
        let before = take_history(&mut base)?;
        let marks = [merge_check::automatic_tags(&before, &take_history(&mut ours)?), merge_check::automatic_tags(&before, &take_history(&mut theirs)?)];
        Ok(Sides { base, ours, theirs, marks })
    }
}

fn run(s: &mut Session, a: &Args) -> Result<Value, String> {
    let given = |name: &str| a.str(name).map(str::trim).filter(|v| !v.is_empty());
    let path = match given("path").map(PathBuf::from).or_else(|| s.path.clone()) {
        Some(path) => path,
        None if s.origin == openecraft_core::engine::Origin::Mcp => return Err(tr("Name the folder: no project folder is open").into()),
        None => std::env::current_dir().map_err(|e| openecraft_i18n::io_error(&e))?,
    };
    let on = OnDisk::named(&path)?;
    let dir = on.dir.as_path();
    let entry = on.opener.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    in_work_tree(dir)?;
    let theirs_at = commit_of(dir, given("theirs").unwrap_or("@{upstream}"))?;
    let ours_at = given("ours").map(|rev| commit_of(dir, rev)).transpose()?;
    if ours_at.is_none() {
        if s.unsaved() && s.path.as_deref().is_some_and(|open| same_file(open, &on.opener)) {
            return Err(tr("Save the open project first").into());
        }
        // Some files are of the state before that save, some of the one after it.
        if split_stopped_save(&on.opener).is_some() || fsys::Native.exists(&dir.join(fold::JOURNAL)) {
            return Err(tr("A save of the project was stopped, so the folder holds parts of two states: open the project once, which finishes the save, or name the revision of our side with ours").into());
        }
        // The files of the folder would hold what the merge already brought in.
        if merging(dir)? || half_merged(dir)? {
            return Err(tr("A merge, rebase, cherry-pick or revert is under way, so the folder holds parts of both sides: finish or abort it first, or name the revision of our side with ours").into());
        }
    }
    let head = ours_at.as_deref().unwrap_or("HEAD");
    let bases = merge_bases(dir, head, &theirs_at)?;
    let base_at = bases.first().ok_or_else(|| tr("The two sides have no common commit in this repository: fetch the whole history if it is shallow (git fetch --unshallow)"))?;
    let missing = || tr_fmt!("{} is missing at this revision", entry);
    let at = |rev: &str| files_at(dir, rev, &entry, &[journal_history::DIR], false);
    let ours = match &ours_at {
        Some(rev) => at(rev)?.ok_or_else(missing)?,
        None => folder_files(dir, &entry)?,
    };
    // A project both sides added since: everything in it is new.
    let Sides { base, ours, theirs, marks } = Sides::of(at(base_at)?.unwrap_or_default(), ours, at(&theirs_at)?.ok_or_else(missing)?)?;

    let found = analyse(&base, &ours, &theirs);
    let refused: Vec<&str> = found.iter().filter(|f| matches!(f.kind, Found::Change(Change::Refused(_)))).map(|f| f.file.as_str()).collect();
    // A side in a newer format or with a broken file is not read as a project: what it has gets no names then.
    let mut unread = Vec::new();
    let mut read = |side: Side, files: &Files| layout::read_files(&entry, files).map_err(|e| unread.extend(unreadable(side, files, &entry, &e, &refused))).ok();
    let projects = [read(Side::Ours, &ours), read(Side::Theirs, &theirs)];
    let maps = projects.each_ref().map(|prj| prj.as_ref().map(names).unwrap_or_default());
    let mut findings: Vec<Value> = found.iter().map(|f| finding(f, &maps, |tag| marks.each_ref().map(|side| side.contains(tag)))).collect();
    findings.extend(unread);
    // git takes over a file that only one side changed without the merge driver, which alone refuses it.
    let both = |file: &str| {
        let at = [&base, &ours, &theirs].map(|side| side.get(file));
        at[0] != at[1] && at[0] != at[2] && at[1] != at[2]
    };
    for (f, out) in found.iter().zip(&mut findings).filter(|(f, _)| matches!(f.kind, Found::Change(Change::Refused(_)))) {
        out["conflict"] = both(&f.file).into();
    }
    if let Some(text) = several_bases(&bases) {
        findings.push(json!({ "kind": "merge_bases", "bases": bases, "conflict": false, "text": text }));
    }
    let mut compared = false;
    if let ([Some(ours_project), Some(theirs_project)], true) = (&projects, refused.is_empty()) {
        if let Ok(merged) = layout::read_files(&entry, &merge_files(&base, &ours, &theirs).0) {
            compared = true;
            findings.extend(merge_check::wires(&merged, ours_project, theirs_project).iter().map(|c| number("wire_number", &c.clash, Some(c.automatic), &maps)));
            findings.extend(merge_check::pages(&merged, ours_project, theirs_project).iter().map(|c| number("page_number", c, None, &maps)));
        }
    }
    let conflicts = findings.iter().filter(|f| f["conflict"] == json!(true)).count();
    Ok(json!({ "base": base_at, "ours": ours_at, "theirs": theirs_at, "conflicts": conflicts, "numbers_compared": compared, "findings": findings }))
}

/// That git made one merge base of several, while the sides are compared with the first of `bases` only.
pub(super) fn several_bases(bases: &[String]) -> Option<String> {
    let first = bases.first().filter(|_| bases.len() > 1)?;
    Some(tr_fmt!("The two sides have {} merge bases: git merges with all of them made into one, this check compares with {} only, so the merge can differ from what is listed", bases.len(), first))
}

/// The findings for the side `side` that cannot be read as a project (`error`): each file of it that does not parse, but
/// not those the analysis `refused`; the manifest or index `entry` when nothing else names the cause. The merge driver
/// does not see a file only one side changed, so they are no conflicts.
fn unreadable(side: Side, files: &Files, entry: &str, error: &str, refused: &[&str]) -> Vec<Value> {
    let mut broken: Vec<(String, String)> = file_check::check(files, || None).into_iter().filter(|f| f.problem == file_check::Problem::Parse).map(|f| (f.file, f.message)).collect();
    if broken.is_empty() && refused.is_empty() {
        broken.push((entry.to_string(), error.to_string()));
    }
    let finding = |(file, message): (String, String)| {
        let (name, text) = match side {
            Side::Ours => ("ours", tr_fmt!("{} cannot be read on our side, so no numbers are compared: {}", file, message)),
            Side::Theirs => ("theirs", tr_fmt!("{} cannot be read on the other side, so no numbers are compared: {}", file, message)),
        };
        json!({ "kind": "refused", "file": file, "place": "/", "side": name, "conflict": false, "text": text })
    };
    broken.into_iter().filter(|(file, _)| !refused.contains(&file.as_str())).map(finding).collect()
}

/// The files of the project of the manifest or index `entry` in the folder `dir`, those [`files_at`] gives of a
/// revision with the history.
pub(super) fn folder_files(dir: &Path, entry: &str) -> Result<Files, String> {
    let fs = fsys::Native;
    let cannot = |path: &Path, e: &std::io::Error| tr_fmt!("Cannot read {}: {}", fsys::display_path(path), openecraft_i18n::io_error(e));
    let mut files = Files::new();
    let mut todo: Vec<String> = project_paths(entry).into_iter().chain([journal_history::DIR.to_string()]).collect();
    while let Some(rel) = todo.pop() {
        let path = dir.join(&rel);
        match fs.stat(&path) {
            Ok(stat) if stat.is_dir => {
                // Not through a link: it may lead out of the project.
                let listed = fs.list(&path).map_err(|e| cannot(&path, &e))?;
                todo.extend(listed.into_iter().filter(|e| !e.stat.is_link && !e.name.starts_with('.')).map(|e| format!("{rel}/{}", e.name)));
            }
            Ok(_) => {
                let content = if reads_content(entry, &rel) { fs.read(&path).map_err(|e| cannot(&path, &e))? } else { Vec::new() };
                files.insert(rel, content);
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(cannot(&path, &e)),
        }
    }
    Ok(files)
}

/// Takes the files of the history out of `files` and reads their segments.
pub(super) fn take_history(files: &mut Files) -> Result<Vec<Segment>, String> {
    let memory = fsys::MemoryFs::shared();
    let root = Path::new("/folder");
    let in_history = |name: &str| name.strip_prefix(journal_history::DIR).is_some_and(|rest| rest.starts_with('/'));
    for (name, content) in files.iter().filter(|(name, _)| in_history(name)) {
        let path = root.join(name);
        path.parent().map_or(Ok(()), |dir| memory.create_dir_all(dir)).and_then(|()| memory.write(&path, content)).map_err(|e| openecraft_i18n::io_error(&e))?;
    }
    files.retain(|name, _| !in_history(name));
    Ok(journal_history::read(&*memory, root))
}

/// A finding of the analysis as the answer gives it. `automatic`: whether each side gave a tag automatically.
pub(super) fn finding(f: &Finding, names: &[Names], automatic: impl Fn(&str) -> [bool; 2]) -> Value {
    let object = object_at(&f.file, &f.place, names);
    let place = match (&object, f.place.as_str()) {
        (Some(name), "/") => format!("{name} ({})", f.file),
        (Some(name), place) => format!("{name} ({}: {place})", f.file),
        (None, "/") => f.file.clone(),
        (None, place) => format!("{}: {place}", f.file),
    };
    let mut out = json!({ "file": f.file, "place": f.place, "conflict": false });
    if let Some(name) = object {
        out["object"] = name.into();
    }
    let (kind, text) = match &f.kind {
        Found::Change(change) => {
            out["conflict"] = (change.is_conflict() || matches!(change, Change::Refused(_))).into();
            match change {
                Change::Value => ("value", tr_fmt!("{}: both sides changed it differently, the merge keeps our value", place)),
                Change::SameId => ("same_id", tr_fmt!("{}: both sides added a different object under this ID, the merge keeps ours", place)),
                Change::Deleted(Side::Ours) => ("deleted_by_ours", tr_fmt!("{}: our side deleted it, the other side changed it", place)),
                Change::Deleted(Side::Theirs) => ("deleted_by_theirs", tr_fmt!("{}: the other side deleted it, our side changed it", place)),
                Change::Object => ("object", tr_fmt!("{}: both sides changed different properties of it, the merge takes both", place)),
                Change::Refused(message) => ("refused", tr_fmt!("{} cannot be merged: {}", place, message)),
            }
        }
        Found::Client { number, ours, theirs } => {
            out["conflict"] = true.into();
            ("client_number", tr_fmt!("Client number {} was taken by two working copies, of the computers {} and {}: run resolve_client_clash before the merge", number, ours, theirs))
        }
        Found::Format { ours, theirs } => ("format", tr_fmt!("Our side is in file format {}, the other side in {}: the merged project has the newer one", ours.shown(), theirs.shown())),
        Found::Tag { kind, tag, ours, theirs } => {
            let marks = automatic(tag);
            out["tag"] = tag.as_str().into();
            out["of"] = json!(kind);
            sides(&mut out, [ours, theirs], Some(marks), names);
            let text = match marks {
                [true, true] => tr_fmt!("Tag {} is on different objects of the two sides, given automatically on both", tag),
                [true, false] => tr_fmt!("Tag {} is on different objects of the two sides, given automatically on ours and typed on the other", tag),
                [false, true] => tr_fmt!("Tag {} is on different objects of the two sides, typed on ours and given automatically on the other", tag),
                [false, false] => tr_fmt!("Tag {} is on different objects of the two sides, typed on both", tag),
            };
            ("tag", text)
        }
    };
    out["kind"] = kind.into();
    out["text"] = text.into();
    out
}

/// A clash of wire numbers or page numbers as the answer gives it.
pub(super) fn number(kind: &str, clash: &Clash, automatic: Option<[bool; 2]>, names: &[Names]) -> Value {
    let number = &clash.number;
    let mut out = json!({ "kind": kind, "number": number, "conflict": false });
    sides(&mut out, [&clash.ours, &clash.theirs], automatic, names);
    let text = match automatic {
        None => tr_fmt!("Page number {} is on different pages of the two sides", number),
        Some([true, true]) => tr_fmt!("Wire number {} is on different connections of the two sides, given automatically on both", number),
        Some([true, false]) => tr_fmt!("Wire number {} is on different connections of the two sides, given automatically on ours and typed on the other", number),
        Some([false, true]) => tr_fmt!("Wire number {} is on different connections of the two sides, typed on ours and given automatically on the other", number),
        Some([false, false]) => tr_fmt!("Wire number {} is on different connections of the two sides, typed on both", number),
    };
    out["text"] = text.into();
    out
}

/// Puts the objects of each side with their names there into `out`, and whether that side gave the value automatically.
fn sides(out: &mut Value, ids: [&Vec<u64>; 2], automatic: Option<[bool; 2]>, names: &[Names]) {
    for (i, side) in ["ours", "theirs"].into_iter().enumerate() {
        let objects: Vec<Value> = ids[i].iter().map(|id| json!({ "id": id, "name": names.get(i).and_then(|n| n.get(id)) })).collect();
        out[side] = json!({ "objects": objects });
        if let Some(automatic) = automatic {
            out[side]["automatic"] = automatic[i].into();
        }
    }
}

/// The name of the innermost object the place of a file is in, on the first side that has it: the records of the place
/// (`symbols[12]`, the `0.12` a group file starts with, the object of a property row), else the one the file is named by.
fn object_at(file: &str, place: &str, names: &[Names]) -> Option<String> {
    let id = |text: &str| text.parse::<u64>().ok().or_else(|| parse_id_key(text)).or_else(|| text.strip_prefix("row:")?.split('.').next()?.parse().ok());
    let mut keys: Vec<&str> = place.split('[').skip(1).filter_map(|rest| rest.split(']').next()).collect();
    keys.reverse();
    let head = place.split('[').next().unwrap_or_default();
    keys.push(head.match_indices('.').nth(1).map_or(head, |(at, _)| &head[..at]));
    // Part files are named by the number of the part, which is no ID.
    if file.starts_with("pages/") || (file.starts_with("data/") && !file.starts_with("data/parts/")) {
        let stem = file.rsplit('/').next().unwrap_or_default().trim_end_matches(".json");
        keys.push(stem.trim_end_matches(".graphics"));
    }
    keys.into_iter().filter_map(id).find_map(|id| names.iter().find_map(|side| side.get(&id)).cloned())
}

#[cfg(test)]
mod tests;
