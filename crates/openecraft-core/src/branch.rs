//! Branches of a project (roadmap 3.12): a named copy that starts from the project as it was and records its edits as
//! typed operations. Merging a branch into the project merges as git with the merge driver does
//! ([`crate::storage::merge::merge_files`] on the split files of the start, the project and the branch), so that both
//! kinds of branch follow one set of rules. A conflict is a value both sides changed differently; the merge is refused
//! until a side is taken for each file with conflicts. Unlike in git the start of a branch stays where it was after a
//! merge (an undo of the merge takes nothing from the branch), so a second merge brings back what the project changed
//! since the first: a branch remembers that it was merged, and the front ends ask before they merge it again. A branch
//! made of a working section (a subproject, roadmap 2.39) may change only that section, which the project holds until the
//! branch is merged or the section released ([`crate::collab::held`]). What the project changed since reaches a branch by
//! an update ([`Branch::update`]), which makes the project as it is the start of the branch.

use crate::archive;
use crate::collab::held::{self, HeldSection};
use crate::compare::changes::{changes, ObjectChange};
use crate::engine::{diff, FieldValue, TypedOp};
use crate::fsys::{self, Fs};
use crate::model::device_ref::point_tag;
use crate::model::Project;
use crate::props;
use crate::storage::{self, Files};
use crate::structure::tag_fields::{visit, Kind};
use openecraft_i18n::{io_error, tr, tr_fmt};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The folder of the branches in a project folder.
pub const DIR: &str = "branches";
/// The files of a stored branch, below `branches/<name>/` of a project folder.
pub const BASE_FILE: &str = "base.oecz";
pub const OPS_FILE: &str = "ops.jsonl";
pub const IDS_FILE: &str = "ids.json";

/// The ids a branch gives: a block of the counter of its client, far enough above the ids of the project that a
/// program that has the project open does not reach it, and below the ids the project gives from then on.
const IDS: u64 = 1 << 24;

#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    pub name: String,
    /// The project when the branch started.
    pub base: Project,
    /// What the branch changed of `base`, applied in order.
    pub ops: Vec<TypedOp>,
    /// It was merged into the project before ([`Branches::mark_merged`]).
    pub merged: bool,
    /// The first counter of the ids of the branch ([`IDS`]).
    first_id: u64,
    /// Tells the branch from another one made later under its name.
    id: u64,
}

/// The content of [`IDS_FILE`].
#[derive(Serialize, Deserialize)]
struct Ids {
    first: u64,
    /// 0 for a branch made before branches had one.
    #[serde(default)]
    id: u64,
    #[serde(default)]
    merged: bool,
    /// Which start the branch has ([`Branch::start`]): the other files are named by it.
    #[serde(default)]
    start: u32,
}

/// The name of [`BASE_FILE`] or [`OPS_FILE`] of the start `start` of a branch: that of a branch never updated is the plain one.
fn file_of(file: &str, start: u32) -> String {
    match file.split_once('.') {
        Some((name, ext)) if start > 0 => format!("{name}-{start}.{ext}"),
        _ => file.to_string(),
    }
}

/// Whether `op` is of what a working copy keeps beside the content of the project.
fn beside_content(op: &TypedOp) -> bool {
    matches!(op, TypedOp::SetField { after, .. } if matches!(after.name(), "client" | "clients" | "next_id" | "format"))
}

/// A value both the project and the branch changed differently: the place in a file of the split project.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Conflict {
    pub file: String,
    pub place: String,
}

/// Which side a merge takes in a file with conflicts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The project's values (the branch is merged into it).
    Ours,
    /// The branch's values.
    Theirs,
}

impl Branch {
    /// A new branch `name` of `prj` without changes, whose ids start after the counter `above` (of the branches there
    /// are) too. `prj` has to leave its ids free ([`Branch::leave_ids`]).
    pub fn fork(name: &str, prj: &Project, above: u64) -> Branch {
        let mut base = prj.complete().into_owned();
        // Which sections are held is told in the project alone: a record here would outlive the hold.
        base.subprojects.held.clear();
        base.subprojects.start = 0;
        Branch { name: name.to_string(), base, ops: Vec::new(), merged: false, first_id: prj.peek_id().1.max(above) + IDS, id: 0 }
    }

    /// The first counter after the ids of the branch.
    pub fn ids_end(&self) -> u64 {
        self.first_id + IDS
    }

    /// The project `prj` gives its ids after those of the branch from now on.
    pub fn leave_ids(&self, prj: &mut Project) {
        prj.id_floor.0 = prj.id_floor.0.max(self.ids_end());
    }

    /// The project of the branch: its start with its operations applied.
    pub fn project(&self) -> Result<Project, String> {
        let mut prj = self.base.clone();
        for op in &self.ops {
            op.apply(&mut prj).map_err(|e| e.to_string())?;
        }
        Ok(prj)
    }

    /// [`Branch::project`] to edit: it creates its objects as the working copy `main`, with the ids of the branch.
    pub fn head(&self, main: &Project) -> Result<Project, String> {
        let mut prj = self.project()?;
        if prj.client != main.client {
            prj.use_client(main.client);
        }
        prj.id_floor.0 = prj.id_floor.0.max(self.first_id);
        prj.id_floor.2 = main.id_floor.apart();
        Ok(prj)
    }

    /// Records `head`, the project of the branch after an edit: its operations become what turns the start into it.
    /// The client it creates objects as is no change of the project.
    pub fn record(&mut self, head: &Project) {
        self.ops = diff(&self.base, head);
        self.ops.retain(|op| !matches!(op, TypedOp::SetField { after, .. } if matches!(**after, FieldValue::client(_))));
    }

    /// The working section the branch is limited to.
    pub fn limit(&self) -> Option<&HeldSection> {
        self.base.branch_limit()
    }

    /// Which of its starts the branch has: 0 for the one it was made with, a new number after each update.
    fn start(&self) -> u32 {
        self.base.subprojects.start
    }

    /// What the branch changed of its start, object by object, for a review.
    pub fn changes(&self) -> Result<Vec<ObjectChange>, String> {
        Ok(changes(&self.base, &self.project()?))
    }

    /// Merges the branch into `main`. Conflicts refuse the merge unless `take` names a side for every file with
    /// conflicts; the files of a side taken keep that side's values where both changed, and are removed where that side
    /// removed them. A page is taken whole: its page file and its drawing come from the side that kept it.
    pub fn merge(&self, main: &Project, take: &BTreeMap<String, Side>) -> Result<Project, Vec<Conflict>> {
        let fail = |e: String| vec![Conflict { file: String::new(), place: e }];
        let mut head = self.project().map_err(fail)?;
        let mut start = self.base.clone();
        if let Some(limit) = self.limit() {
            held::admit(limit, &start, &head).map_err(fail)?;
            // The counters of the project go on past the names the merge brings.
            head.numbering = start.numbering.clone();
        }
        // Which sections are held is told in the project alone.
        for side in [&mut start, &mut head] {
            side.subprojects.held = main.subprojects.held.clone();
            side.subprojects.limit = main.subprojects.limit.clone();
            side.subprojects.start = main.subprojects.start;
        }
        let mut base = storage::split(&start).map_err(fail)?;
        let ours = storage::split(main).map_err(fail)?;
        let mut theirs = storage::split(&head).map_err(fail)?;
        // The counter of ids is a file of client 0 only, and a stored branch reads back as client 0: a project of
        // another client has no such file, which is no removal.
        if !ours.contains_key(storage::NEXT_ID_FILE) {
            base.remove(storage::NEXT_ID_FILE);
            theirs.remove(storage::NEXT_ID_FILE);
        }
        let (mut files, found) = storage::merge::merge_files(&base, &ours, &theirs);
        let mut conflicts = conflicts_of(&found);
        name_devices(&mut conflicts, [&ours, &theirs], [main, &head]);
        let open: Vec<Conflict> = conflicts.iter().filter(|c| !take.contains_key(&c.file)).cloned().collect();
        if !open.is_empty() {
            return Err(open);
        }
        for file in conflicts.iter().map(|c| &c.file).collect::<BTreeSet<_>>() {
            let side = if take[file] == Side::Ours { &ours } else { &theirs };
            let Some(kept) = side.get(file) else {
                files.remove(file);
                continue;
            };
            if ours.contains_key(file) && theirs.contains_key(file) {
                // The branch's side: merged with the sides swapped, so that the branch's values are kept.
                if take[file] == Side::Theirs {
                    let (swapped, _) = storage::merge::merge_files(&only(&base, file), &only(&theirs, file), &only(&ours, file));
                    files.extend(swapped);
                }
                continue;
            }
            files.insert(file.clone(), kept.clone());
            // The other file of a page the other side removed: its drawing, or the page of a drawing.
            for other in storage::page_files(file) {
                if let Some(content) = side.get(&other) {
                    files.entry(other).or_insert_with(|| content.clone());
                }
            }
        }
        // No drawing without its page.
        let lost: Vec<String> = files.keys().filter(|f| storage::page_files(f).first().is_some_and(|page| !files.contains_key(page))).cloned().collect();
        lost.iter().for_each(|f| _ = files.remove(f));
        let (mut merged, _) = storage::join(&files).map_err(fail)?;
        merged.go_on_as(&main.working_copy());
        self.leave_ids(&mut merged);
        check(&self.base, main, &head, &merged).map_err(fail)?;
        props::settle_choices(&mut merged, [main, &head]);
        if self.limit().is_some() {
            held::release(&mut merged.subprojects, &self.name);
        }
        Ok(merged)
    }

    /// The branch as it goes on from `main`: `main` is its start and what it changed is merged into that as [`Branch::merge`]
    /// does it, with a side of `take` per file with conflicts, so that neither a later update nor the merge meets the same
    /// changes again. Its ids start after the counter `above` of the branches there are and those of `main`. `None` when
    /// `main` did not change since the start. Refused while `main` may have what a merge brought from the branch: that would
    /// be of the start then, and an undo of the merge would take it from both.
    pub fn update(&self, main: &Project, take: &BTreeMap<String, Side>, above: u64) -> Result<Option<Branch>, Vec<Conflict>> {
        let fail = |e: String| vec![Conflict { file: String::new(), place: e }];
        let mut next = Branch::fork(&self.name, main, above);
        next.base.subprojects.limit = self.base.subprojects.limit.clone();
        next.base.subprojects.start = self.start();
        if diff(&self.base, &next.base).iter().all(beside_content) {
            return Ok(None);
        }
        if self.merged && !self.taken_back(&next.base) {
            return Err(fail(tr_fmt!("The branch {} was merged before: if it took the project changes now, an undo of that merge would lose its work. Make a new branch to go on, or undo the merge first", self.name)));
        }
        let mut head = self.merge(main, take)?;
        let carried = |limit| held::carry(limit, &self.base, &self.project()?, main);
        next.base.subprojects.limit = self.limit().map(carried).transpose().map_err(fail)?;
        // The start as it will be read, which the changes are recorded against: not in every detail the project it is made of.
        next.id = self.id;
        next = Branch::from_files(&self.name, &next.to_files().map_err(fail)?).map_err(fail)?;
        let of_branch = &next.base.subprojects;
        (head.subprojects.held, head.subprojects.limit, head.subprojects.start) = (Vec::new(), of_branch.limit.clone(), of_branch.start);
        // A branch that could not be merged any more is none: the update is refused instead.
        if let Some(limit) = next.limit() {
            held::admit(limit, &next.base, &head).map_err(fail)?;
        }
        next.record(&head);
        next.merged = self.merged;
        Ok(Some(next))
    }

    /// Whether `main` has nothing of what the branch changed: every operation finds there what it found in the start.
    fn taken_back(&self, main: &Project) -> bool {
        let mut main = main.clone();
        // The counters of the names go on by themselves.
        let counters = |op: &TypedOp| matches!(op, TypedOp::SetField { after, .. } if after.name() == "numbering");
        self.ops.iter().filter(|op| !beside_content(op) && !counters(op)).all(|op| op.apply(&mut main).is_ok())
    }

    /// Refuses to merge a branch merged before, unless the user said so.
    pub fn first_merge(&self) -> Result<(), String> {
        match self.merged {
            true => Err(merged_before(&self.name)),
            false => Ok(()),
        }
    }

    /// The operations as the lines of [`OPS_FILE`]. An error when they do not read back to the same project (a number
    /// that is not finite): the branch would be lost.
    fn ops_file(&self) -> Result<Vec<u8>, String> {
        let mut text = String::new();
        for op in &self.ops {
            text += &serde_json::to_string(op).map_err(|e| self.unwritable(e))?;
            text.push('\n');
        }
        let back = Branch { ops: read_ops(&self.name, &text)?, ..self.clone() };
        if back.project()? != self.project()? {
            return Err(self.unwritable("ops"));
        }
        Ok(text.into_bytes())
    }

    fn unwritable(&self, e: impl std::fmt::Display) -> String {
        tr_fmt!("The branch {} cannot be written: {}", self.name, e)
    }

    /// The branch as the files of `branches/<name>/`.
    pub fn to_files(&self) -> Result<Files, String> {
        let base = archive::pack(&self.base);
        // A project that cannot be packed gives the reason instead.
        if archive::not_packed(&base) {
            archive::unpack(&base)?;
        }
        Ok(Files::from([(BASE_FILE.to_string(), base.into_bytes()), (OPS_FILE.to_string(), self.ops_file()?), (IDS_FILE.to_string(), self.ids_file()?)]))
    }

    fn ids_file(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(&Ids { first: self.first_id, id: self.id, merged: self.merged, start: self.start() }).map_err(|e| self.unwritable(e))
    }

    /// Whether the branch in `folder` was merged, as another program may have marked it since it was read. An error when it
    /// was discarded and made again or updated since: its start is another one.
    fn merged_in(&self, fs: &Fs, folder: &Path) -> Result<bool, String> {
        let bytes = fs.read(&folder.join(IDS_FILE)).map_err(|e| self.unwritable(io_error(&e)))?;
        let ids: Ids = serde_json::from_slice(&bytes).map_err(|e| self.unwritable(e))?;
        match (ids.id, ids.first, ids.start) == (self.id, self.first_id, self.start()) {
            true => Ok(ids.merged),
            false => Err(self.unwritable(tr("another program changed it"))),
        }
    }

    /// Reads a branch stored by [`Branch::to_files`].
    pub fn from_files(name: &str, files: &Files) -> Result<Branch, String> {
        let file = |file: &str| files.get(file).map(|b| String::from_utf8_lossy(b)).ok_or_else(|| tr_fmt!("The branch {} cannot be read: {}", name, file));
        let base = archive::unpack(&file(BASE_FILE)?)?;
        let ids: Ids = serde_json::from_str(&file(IDS_FILE)?).map_err(|e| tr_fmt!("The branch {} cannot be read: {}", name, e))?;
        let mut branch = Branch { name: name.to_string(), base, ops: read_ops(name, &file(OPS_FILE)?)?, merged: ids.merged, first_id: ids.first, id: ids.id };
        branch.link_older_ops();
        Ok(branch)
    }

    /// The operations of a branch stored before the report blocks had IDs hold their pages and blocks without them, and
    /// do not fit the start, which got them when it was read: they are made again from the project they lead to.
    fn link_older_ops(&mut self) {
        if self.base.report_blocks.is_empty() {
            return;
        }
        let head = match self.project() {
            // Pages the branch made: they fit, but only name their block.
            Ok(head) => {
                let named = |r: &crate::model::report_blocks::ReportPart| r.block_id == 0 && !r.is_output() && head.report_blocks.iter().any(|b| b.name == r.block);
                if !head.pages.iter().filter_map(|pg| pg.report.as_ref()).any(named) {
                    return;
                }
                Ok(head)
            }
            Err(_) => {
                let mut older = self.clone();
                older.base.unlink_report_blocks();
                older.project()
            }
        };
        if let Ok(mut head) = head {
            head.settle_report_blocks();
            self.record(&head);
        }
    }
}

fn read_ops(name: &str, text: &str) -> Result<Vec<TypedOp>, String> {
    text.lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).map_err(|e| tr_fmt!("The branch {} cannot be read: {}", name, e))).collect()
}

/// Why a branch merged before is not merged again without asking.
pub fn merged_before(name: &str) -> String {
    tr_fmt!("The branch {} was merged before: merging it again brings back what the project changed or removed since. Make a new branch, or confirm that it is merged again", name)
}

/// Refuses a merged project whose data has a fault neither side has: an id used twice, two devices of one name, a device
/// renamed on one side that the other side used further under its old name.
fn check(base: &Project, main: &Project, head: &Project, merged: &Project) -> Result<(), String> {
    fn twice<T: Ord>(all: impl IntoIterator<Item = T>) -> BTreeSet<T> {
        let mut seen = BTreeSet::new();
        let mut twice = BTreeSet::new();
        for x in all {
            if seen.contains(&x) {
                twice.insert(x);
            } else {
                seen.insert(x);
            }
        }
        twice
    }
    let known: BTreeSet<u64> = [main, head].into_iter().flat_map(|p| twice(p.object_ids())).collect();
    if let Some(id) = twice(merged.object_ids()).difference(&known).next() {
        return Err(tr_fmt!("Id {} is used more than once", id));
    }
    // A name both sides gave to a device of their own: one of the two would take the data of the other. A name one side
    // alone gave to another device is that side's change: the device of the start was removed and made anew, or renamed
    // (a renumbering). What the other side did meanwhile to a renamed one under the old name would go to the wrong device.
    let mut moved: [Vec<(&str, &str)>; 2] = Default::default();
    for (tag, id) in main.names.iter() {
        let Some(theirs) = head.names.get(tag).filter(|t| *t != id) else { continue };
        let start = base.names.get(tag);
        let (gave, list) = match () {
            _ if start == Some(id) => (head, 0),
            _ if start == Some(theirs) => (main, 1),
            _ => return Err(tr_fmt!("The project and the branch each have a device {} of their own: rename one of them, then merge", tag)),
        };
        if let Some(new) = start.and_then(|s| gave.names.tag_of(*s)) {
            moved[list].push((tag, new));
        }
    }
    for (list, other) in moved.iter().zip([main, head]).filter(|(list, _)| !list.is_empty()) {
        let (before, after) = (uses(base), uses(other));
        let row = |p: &Project, tag: &str| (p.devices.get(tag).cloned(), p.strips.get(tag).cloned(), p.plugs.get(tag).cloned(), p.plc_cards.get(tag).cloned());
        if let Some((tag, new)) = list.iter().find(|(tag, _)| before.get(*tag) != after.get(*tag) || row(base, tag) != row(other, tag)) {
            return Err(used_by_old_name(tag, new));
        }
    }
    // Pages name a device by its id and follow the new name; its data and the keys of its routes are filed by its tag:
    // what one side added there under the name the other side changed would be a second device.
    let used = merged.device_tags();
    for (tag, id) in base.names.iter() {
        for (renamed, other) in [(head, main), (main, head)] {
            let Some(new) = renamed.names.tag_of(*id).filter(|new| *new != tag.as_str()) else { continue };
            let kept = other.names.get(tag) == Some(id) && !renamed.names.contains_key(tag);
            if kept && (used.contains(tag.as_str()) || merged.devices.contains_key(tag)) {
                return Err(used_by_old_name(tag, new));
            }
        }
    }
    Ok(())
}

fn used_by_old_name(tag: &str, new: &str) -> String {
    tr_fmt!("The device {} is called {} on one side and is still used by its old name on the other: rename it there too, then merge", tag, new)
}

/// What names each device of `p`, by tag: the ids of its symbols and the references to it with their pins.
fn uses(p: &Project) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut add = |tag: &str, what: String| out.entry(tag.to_string()).or_default().push(what);
    p.pages.iter().flat_map(|pg| &pg.symbols).for_each(|s| add(&s.tag, s.id.to_string()));
    visit(&mut p.clone(), &mut |kind, text| match kind {
        Kind::Device | Kind::Place | Kind::Cable => add(text, format!("{kind:?}")),
        Kind::Pin => add(point_tag(text), text.clone()),
        Kind::Route => text.trim_start_matches("hose:").split('|').for_each(|end| add(point_tag(end), text.clone())),
        Kind::Tags | Kind::Designations | Kind::Level(_) | Kind::Entry(_) | Kind::Pattern(_) => {}
    });
    out.values_mut().for_each(|v| v.sort());
    out
}

/// The conflicts of [`storage::merge::merge_files`] (`<file>: <place>`), sorted.
fn conflicts_of(found: &[String]) -> Vec<Conflict> {
    let mut out: Vec<Conflict> = found.iter().map(|c| {
        let (file, place) = c.split_once(": ").unwrap_or((c, ""));
        Conflict { file: file.to_string(), place: place.to_string() }
    }).collect();
    out.sort();
    out
}

/// Names the device of each conflict in a table by device by its tag: the file and the place name only its id.
fn name_devices(conflicts: &mut [Conflict], sides: [&Files; 2], projects: [&Project; 2]) {
    if conflicts.is_empty() {
        return;
    }
    let projects = projects.map(|prj| prj.complete());
    for c in conflicts {
        let field = c.file.strip_prefix("data/").and_then(|rest| rest.split_once('/')).map(|(field, _)| field);
        if !field.is_some_and(|field| storage::BY_DEVICE.contains(&field)) {
            continue;
        }
        let keys: Vec<String> = sides.into_iter().filter_map(|files| serde_json::from_slice::<BTreeMap<String, serde::de::IgnoredAny>>(files.get(&c.file)?).ok()).flat_map(BTreeMap::into_keys).collect();
        // A group file holds the rows of several devices (`0.17`): the one the place starts with.
        let named = keys.iter().find(|key| c.place.strip_prefix(key.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '['])));
        // A place that names no row is of one device only in the file of one.
        let one = keys.first().filter(|first| keys.iter().all(|key| key == *first));
        let Some(key) = named.or(one).cloned() else { continue };
        let Some(id) = crate::model::device_ref::key_id(&key).map(|(id, _)| id).or_else(|| storage::parse_id_key(&key)) else { continue };
        let Some(tag) = projects.iter().find_map(|prj| prj.names.tag_of(id)) else { continue };
        c.place = if c.place.contains(&key) { c.place.replacen(&key, tag, 1) } else { format!("{tag}: {}", c.place) };
    }
}

/// The file `name` of `files` alone.
fn only(files: &Files, name: &str) -> Files {
    files.get(name).map(|c| Files::from([(name.to_string(), c.clone())])).unwrap_or_default()
}

/// The branches of a project folder, `branches/<name>/`.
#[derive(Clone, Debug)]
pub struct Branches {
    fs: Fs,
    dir: PathBuf,
}

/// A branch as read, with the operations on the disk then.
#[derive(Clone, Debug)]
pub struct Stored {
    pub branch: Branch,
    /// The branch with each of its starts since it was read, once it was updated ([`Stored::update`]).
    starts: Vec<Branch>,
    folder: PathBuf,
    fs: Fs,
    seen: Vec<u8>,
    /// The branch of a write that failed, with its operations: a share may have done it and lost the answer.
    tried: Option<(Branch, Vec<u8>)>,
}

/// A name of a branch: letters, digits, `-` and `_`, as a folder name every system allows (at most 64 characters, no
/// device name of Windows).
pub fn valid_name(name: &str) -> bool {
    crate::collab::valid_name(name) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

impl Branches {
    /// The branches of the project folder `project_dir` (the folder of its manifest).
    pub fn new(fs: Fs, project_dir: &Path) -> Branches {
        Branches { fs, dir: project_dir.join(DIR) }
    }

    /// The stored branches, by name.
    pub fn names(&self) -> Vec<String> {
        let stored = |name: &String| valid_name(name) && self.fs.list(&self.dir.join(name)).unwrap_or_default().iter().any(|e| is_base(&e.name));
        let mut names: Vec<String> = self.fs.list(&self.dir).unwrap_or_default().into_iter().map(|e| e.name).filter(stored).collect();
        names.sort();
        names
    }

    /// Whether there is the branch `name`, in this letter case (not every file system tells it apart).
    pub fn exists(&self, name: &str) -> bool {
        self.names().iter().any(|n| n == name)
    }

    fn folder(&self, name: &str) -> Result<PathBuf, String> {
        match name {
            _ if !valid_name(name) => Err(tr_fmt!("Not a name of a branch: {}", name)),
            _ => Ok(self.dir.join(name)),
        }
    }

    /// The first counter after the ids of all branches. One that cannot be read is an error: its ids may be in use.
    pub fn ids_end(&self) -> Result<u64, String> {
        self.names().iter().try_fold(0, |above, name| Ok(self.open(name)?.branch.ids_end().max(above)))
    }

    /// Makes the branch `name` of `main`, which leaves its ids free from then on. With `limit` it may change that working
    /// section only; the caller has the project hold it ([`held::hold`]).
    pub fn create(&self, name: &str, main: &mut Project, limit: Option<HeldSection>) -> Result<(), String> {
        let folder = self.folder(name)?;
        // Names that differ in letter case only are one folder on Windows and macOS.
        if let Some(there) = self.names().into_iter().find(|n| n.eq_ignore_ascii_case(name)) {
            return Err(tr_fmt!("The branch {} exists already", there));
        }
        let mut branch = Branch { id: self.fs.nonce(), ..Branch::fork(name, main, self.ids_end()?) };
        branch.base.subprojects.limit = limit;
        let mut files = branch.to_files()?;
        self.fs.create_dir_all(&folder).map_err(|e| io_error(&e))?;
        // The start comes last: a branch without it is none.
        let base = files.remove(BASE_FILE).unwrap_or_default();
        for (file, bytes) in files.iter().chain([(&BASE_FILE.to_string(), &base)]) {
            fsys::write_durable(&*self.fs, &folder.join(file), bytes).map_err(|e| io_error(&e))?;
        }
        branch.leave_ids(main);
        Ok(())
    }

    /// Reads the branch `name`.
    pub fn open(&self, name: &str) -> Result<Stored, String> {
        let folder = self.folder(name)?;
        if !self.exists(name) {
            return Err(tr_fmt!("There is no branch {}", name));
        }
        let read = |file: &str| self.fs.read(&folder.join(file)).map_err(|e| tr_fmt!("The branch {} cannot be read: {}", name, format!("{file}: {}", io_error(&e))));
        let ids = read(IDS_FILE)?;
        let start = serde_json::from_slice::<Ids>(&ids).map_err(|e| tr_fmt!("The branch {} cannot be read: {}", name, e))?.start;
        let mut files = Files::from([(IDS_FILE.to_string(), ids)]);
        for file in [BASE_FILE, OPS_FILE] {
            files.insert(file.to_string(), read(&file_of(file, start))?);
        }
        let branch = Branch::from_files(name, &files)?;
        Ok(Stored { branch, starts: Vec::new(), folder, fs: self.fs.clone(), seen: files.remove(OPS_FILE).unwrap_or_default(), tried: None })
    }

    /// Records whether `branch`, as it was read, was merged into the project ([`Branch::first_merge`]).
    pub fn mark_merged(&self, branch: &Branch, merged: bool) -> Result<(), String> {
        let folder = self.folder(&branch.name)?;
        branch.merged_in(&self.fs, &folder)?;
        let ids = Branch { merged, ..branch.clone() }.ids_file()?;
        fsys::write_durable(&*self.fs, &folder.join(IDS_FILE), &ids).map_err(|e| branch.unwritable(io_error(&e)))
    }

    /// Removes the branch `name` with its changes.
    pub fn discard(&self, name: &str) -> Result<(), String> {
        let folder = self.folder(name)?;
        if !self.exists(name) {
            return Err(tr_fmt!("There is no branch {}", name));
        }
        // The start goes first: what is left after a failure is no branch.
        let mut files = self.fs.list(&folder).map_err(|e| io_error(&e))?;
        files.sort_by_key(|e| !is_base(&e.name));
        for entry in files {
            self.fs.remove_file(&entry.path).map_err(|e| io_error(&e))?;
        }
        self.fs.remove_dir(&folder).map_err(|e| io_error(&e))
    }
}

impl Stored {
    /// The branch with `head` as its project, from the start that `head` names.
    pub fn at(&self, head: &Project) -> Result<Branch, String> {
        let known = std::iter::once(&self.branch).chain(&self.starts).find(|b| b.start() == head.subprojects.start);
        let mut b = known.cloned().ok_or_else(|| self.branch.unwritable("start"))?;
        // An update taken back keeps its ids: objects may have been made with them since.
        b.first_id = b.first_id.max(self.branch.first_id);
        b.record(head);
        Ok(b)
    }

    /// Takes what `main` changed since the start of the branch into its project `head` ([`Branch::update`]) and gives the
    /// project the branch has then; `None` when there is nothing new. The branch goes on from `main` once that project is
    /// written, and from the start before when `head` is written again (an undo). `main` leaves the new ids free.
    pub fn update(&mut self, head: &Project, main: &mut Project, take: &BTreeMap<String, Side>, above: u64) -> Result<Option<Project>, Vec<Conflict>> {
        let fail = |e: String| vec![Conflict { file: String::new(), place: e }];
        let mut before = self.at(head).map_err(fail)?;
        before.merged |= self.branch.merged_in(&self.fs, &self.folder).map_err(fail)?;
        let Some(mut next) = before.update(main, take, above)? else { return Ok(None) };
        let used = std::iter::once(&self.branch).chain(&self.starts).map(Branch::start).max();
        next.base.subprojects.start = used.unwrap_or(0) + 1;
        next.leave_ids(main);
        let project = next.head(head).map_err(fail)?;
        self.starts.extend([before, next]);
        Ok(Some(project))
    }

    /// Records `head` ([`Stored::at`]) and writes the operations if they differ from those on the disk, with the start when
    /// it is another one. Refused when another program changed the branch since it was read or written here: its steps
    /// would be lost.
    pub fn write(&mut self, head: &Project) -> Result<(), String> {
        if let Some((branch, ops)) = &self.tried {
            // Written after all: the branch goes on from there, also from another start.
            let there = self.fs.read(&self.folder.join(file_of(OPS_FILE, branch.start())));
            if there.is_ok_and(|there| there == *ops) && branch.merged_in(&self.fs, &self.folder).is_ok() {
                (self.branch, self.seen) = (branch.clone(), ops.clone());
                self.tried = None;
            }
        }
        let mut next = self.at(head)?;
        let ops = next.ops_file()?;
        let (was, start) = (self.branch.start(), next.start());
        if ops == self.seen && was == start && self.tried.is_none() {
            self.branch = next;
            return Ok(());
        }
        next.merged |= self.branch.merged_in(&self.fs, &self.folder)?;
        if self.fs.read(&self.folder.join(file_of(OPS_FILE, was))).map_err(|e| self.branch.unwritable(io_error(&e)))? != self.seen {
            return Err(self.branch.unwritable(tr("another program changed it")));
        }
        let write = |file: &str, bytes: &[u8]| fsys::write_durable(&*self.fs, &self.folder.join(file), bytes).map_err(|e| self.branch.unwritable(io_error(&e)));
        let written = if was == start {
            write(&file_of(OPS_FILE, start), &ops)
        } else {
            // The ids name the start: until they are written the branch is as it was, from then on the new one.
            let files = next.to_files()?;
            [BASE_FILE, OPS_FILE, IDS_FILE].into_iter().try_for_each(|file| {
                let name = if file == IDS_FILE { file.to_string() } else { file_of(file, start) };
                write(&name, &files[file])
            })
        };
        if let Err(e) = written {
            self.tried = Some((next, ops));
            return Err(e);
        }
        if was != start {
            // What is left of the start before is read by nobody.
            for file in [BASE_FILE, OPS_FILE] {
                _ = self.fs.remove_file(&self.folder.join(file_of(file, was)));
            }
        }
        (self.branch, self.seen, self.tried) = (next, ops, None);
        Ok(())
    }
}

/// Whether `file` holds a start of a branch ([`file_of`]).
fn is_base(file: &str) -> bool {
    file.starts_with("base") && file.ends_with(".oecz")
}

#[cfg(test)]
mod tests;
