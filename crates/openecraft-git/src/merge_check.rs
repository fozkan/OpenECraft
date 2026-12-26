//! The check before a git merge (roadmap 3.31 PR 2): the merge base and both sides are read from git (ours also from the
//! folder), the analysis lists what both sides touched, and each finding gets a text and the name of its object. Nothing is
//! written. `merge_check` of the command line gives the answer as it is; the Git pane shows it before a pull that merges.

use crate::repo::{commit_of, files_at, folder_files, git, half_merged, merge_bases, merging, project_at};
use openecraft_core::fsys::{self, FileSystem};
use openecraft_core::merge_check::values::{self, Again, Incoming, State};
use openecraft_core::merge_check::{self, Clash};
use openecraft_core::model::names::Texts;
use openecraft_core::model::Project;
use openecraft_core::storage::merge::analysis::{analyse, Finding, Kind as Found};
use openecraft_core::storage::merge::{merge_files, Change, Side};
use openecraft_core::storage::{file_check, parse_id_key, Files};
use openecraft_core::store::journal_history::{self, Segment};
use openecraft_core::store::{is_split_index, layout};
use openecraft_core::working_copy::{self, Computer};
use openecraft_i18n::{tr, tr_fmt};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

pub type Names = HashMap<u64, String>;

/// The files of a merge without their history, and the tags each side gave automatically since the base.
pub struct Sides {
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

/// What a merge of the commit `theirs_at` into `ours_at` (none: the files in the folder) finds for the project of the
/// manifest or index `entry` in `dir`.
pub fn check(dir: &Path, entry: &str, ours_at: Option<&str>, theirs_at: &str) -> Result<Value, String> {
    let head = ours_at.unwrap_or("HEAD");
    let bases = merge_bases(dir, head, theirs_at)?;
    let base_at = bases.first().ok_or_else(|| tr("The two sides have no common commit in this repository: fetch the whole history if it is shallow (git fetch --unshallow)"))?;
    let missing = || tr_fmt!("{} is missing at this revision", entry);
    let at = |rev: &str| files_at(dir, rev, entry, &[journal_history::DIR], &|_| false);
    let ours = match ours_at {
        Some(rev) => at(rev)?.ok_or_else(missing)?,
        None => folder_files(dir, entry, &|_| false)?,
    };
    // A project both sides added since: everything in it is new.
    let Sides { base, ours, theirs, marks } = Sides::of(at(base_at)?.unwrap_or_default(), ours, at(theirs_at)?.ok_or_else(missing)?)?;

    let found = analyse(&base, &ours, &theirs);
    let refused: Vec<&str> = found.iter().filter(|f| matches!(f.kind, Found::Change(Change::Refused(_)))).map(|f| f.file.as_str()).collect();
    // A side in a newer format or with a broken file is not read as a project: what it has gets no names then.
    let mut unread = Vec::new();
    let mut read = |side: Side, files: &Files| layout::read_files(entry, files).map_err(|e| unread.extend(unreadable(side, files, entry, &e, &refused))).ok();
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
        if let Ok(merged) = layout::read_files(entry, &merge_files(&base, &ours, &theirs).0) {
            compared = true;
            findings.extend(merge_check::wires(&merged, ours_project, theirs_project).iter().map(|c| number("wire_number", &c.clash, Some(c.automatic), &maps)));
            findings.extend(merge_check::pages(&merged, ours_project, theirs_project).iter().map(|c| number("page_number", c, None, &maps)));
        }
    }
    let conflicts = findings.iter().filter(|f| f["conflict"] == json!(true)).count();
    Ok(json!({ "base": base_at, "ours": ours_at, "theirs": theirs_at, "conflicts": conflicts, "numbers_compared": compared, "findings": findings }))
}

/// That git made one merge base of several, while the sides are compared with the first of `bases` only.
pub fn several_bases(bases: &[String]) -> Option<String> {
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

/// The values both sides gave to different objects, after a merge ([`give_again`]).
pub struct GivenAgain {
    pub tags: Vec<Again>,
    pub wires: Vec<Again>,
    /// The clashes that stay, as [`finding`] and [`number`] give them, each with its `reason`.
    pub left: Vec<Value>,
}

/// Gives the tags and wire numbers that both sides gave to different objects again on the incoming side of the merged project
/// `next`, where that side gave them automatically. `files`: those of the manifest or index `entry` it was read from,
/// without the history; `projects`: ours and theirs.
pub fn give_again(next: &mut Project, entry: &str, files: &Files, of: &Sides, projects: [&Project; 2]) -> Result<GivenAgain, String> {
    let left = |mut finding: Value, reason: &str| {
        finding["reason"] = reason.into();
        finding
    };
    let [ours_project, theirs_project] = projects;
    let maps = projects.map(names);
    let (mut incoming, mut open, mut kept) = (Vec::new(), Vec::new(), Vec::new());
    for found in analyse(&of.base, &of.ours, &of.theirs) {
        let Found::Tag { kind, tag, ours, theirs } = &found.kind else { continue };
        let listed = finding(&found, &maps, |tag| of.marks.each_ref().map(|side| side.contains(tag)));
        match values::state(files, *kind, tag, ours, theirs) {
            State::Settled => {}
            State::Joined => kept.push(left(listed, tr("Only one of the objects is left: the project was saved after the merge, which joined them, or one was deleted"))),
            State::Open if !of.marks[1].contains(tag) => kept.push(left(listed, tr("The incoming side typed it"))),
            State::Open => {
                incoming.extend(theirs.iter().map(|id| Incoming { kind: *kind, id: *id, tag: tag.clone() }));
                open.push((theirs.clone(), listed));
            }
        }
    }
    let tags = values::tags_again(next, entry, files, projects, &incoming)?;
    let fixed = tr("It is on a released or protected page, or one of the two objects is protected");
    kept.extend(open.into_iter().filter(|(ids, _)| !ids.iter().all(|id| tags.iter().any(|t| t.id == *id))).map(|(_, listed)| left(listed, fixed)));
    let wires = values::wires_again(next, ours_project, theirs_project)?;
    kept.extend(merge_check::wires(next, ours_project, theirs_project).iter().map(|c| left(number("wire_number", &c.clash, Some(c.automatic), &maps), if c.automatic[1] { fixed } else { tr("The incoming side typed it") })));
    kept.extend(merge_check::pages(next, ours_project, theirs_project).iter().map(|c| left(number("page_number", c, None, &maps), tr("Nothing tells whether a page number was given automatically: rename one of the pages"))));
    Ok(GivenAgain { tags, wires, left: kept })
}

/// Takes the files of the history out of `files` and reads their segments.
pub fn take_history(files: &mut Files) -> Result<Vec<Segment>, String> {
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
pub fn finding(f: &Finding, names: &[Names], automatic: impl Fn(&str) -> [bool; 2]) -> Value {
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
pub fn number(kind: &str, clash: &Clash, automatic: Option<[bool; 2]>, names: &[Names]) -> Value {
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
pub(crate) fn object_at(file: &str, place: &str, names: &[Names]) -> Option<String> {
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

/// The name of every object of the project by its id.
pub fn names(prj: &Project) -> HashMap<u64, String> {
    let mut names = HashMap::new();
    let numbers = openecraft_core::wirenum::wire_numbers(prj, &openecraft_core::netlist::Netlist::build(prj, false), None);
    for pg in &prj.pages {
        let page = tr_fmt!("page {}", pg.name);
        for id in openecraft_core::options::item_ids(pg) {
            names.insert(id, tr_fmt!("on page {}", pg.name));
        }
        for s in &pg.symbols {
            let name = if s.tag.is_empty() { &s.sym } else { &s.tag };
            names.insert(s.id, tr_fmt!("{} on page {}", name, pg.name));
        }
        for (w, number) in pg.wires.iter().filter_map(|w| Some((w, numbers.get(&w.id)?))) {
            names.insert(w.id, tr_fmt!("wire {} on page {}", number, pg.name));
        }
        names.insert(pg.id, page);
    }
    for s in &prj.sections {
        names.insert(s.id, tr_fmt!("section {}", s.number));
    }
    for s in prj.structures.segments.iter().filter(|s| s.id != 0) {
        names.insert(s.id, s.aspect.format(&s.identifier));
    }
    let texts = Texts::of(&prj.structures);
    for row in prj.names() {
        names.insert(row.id, row.tag(&texts));
    }
    names
}

/// The record of this computer, which tells whether a client number is its own.
pub fn this_computer() -> Result<Computer, String> {
    // A record of this run alone names no number of the files: the clash cannot be told.
    working_copy::with_installed(|record| record.keeps().then(|| record.computer().clone())).flatten().ok_or_else(|| tr("This computer keeps no record of its working copies").into())
}

/// The arguments of the command `renumber_working_copy`, which gives the working copy of `computer` with the manifest or
/// index `entry` a new client number before a merge of the revision `rev` (`resolve_client_clash` of the command line).
pub fn renumber_args(entry: &Path, rev: &str, computer: &Computer) -> Result<Value, String> {
    let key = Some(entry).filter(|p| layout::is_manifest(p) || is_split_index(p)).and_then(layout::working_key).ok_or_else(|| tr("The project is not a project folder or split project"))?;
    let dir = entry.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let name = entry.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // The files of the work tree would hold what a merge under way already brought in.
    if merging(dir)? {
        return Err(tr("A merge, rebase or cherry-pick is under way: abort it first (git merge --abort, git rebase --abort or git cherry-pick --abort), then run resolve_client_clash").into());
    }
    if half_merged(dir)? {
        return Err(tr("A squash merge, a revert or files not merged yet are under way: undo it first (git reset --merge, or git revert --abort), then run resolve_client_clash").into());
    }
    if String::from_utf8_lossy(&git(dir, &["rev-parse", "--is-shallow-repository"], None)?).trim() == "true" {
        return Err(tr("The repository is shallow, so the objects that were pushed cannot be told: fetch its history first (git fetch --unshallow)").into());
    }
    let rev = commit_of(dir, rev)?;
    let theirs = project_at(dir, &name, &rev, false)?.ok_or_else(|| tr_fmt!("{} is missing at this revision", name))?;
    // No common ancestor: nothing was shared.
    let base = merge_bases(dir, "HEAD", &rev)?.first().map(|base| project_at(dir, &name, base, false)).transpose()?.flatten();
    let json = |prj: &Project| serde_json::from_str::<Value>(&prj.checked_json()?).map_err(|e| e.to_string());
    Ok(json!({
        "theirs": json(&theirs)?,
        "base": base.as_ref().map(json).transpose()?,
        "computer": computer.id_in(&key),
        "counters": computer.counters.get(&key).cloned().unwrap_or_default(),
        "project": key,
    }))
}

#[cfg(test)]
mod tests;
