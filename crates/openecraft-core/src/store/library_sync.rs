//! The rule of a library sync (roadmap 3.13 PR 4, `docs/roadmap/plans/3-13-library-hashes.md`,
//! section 5): the items of another folder of the same layout (another project folder, or a
//! folder holding `library/<standard>/<kind>/` files) are matched with the project's by ID,
//! else by kind and key, and compared by their hashes and the chains of their histories
//! (`store::history`), so that no sync takes an older copy of an item over a newer one or
//! brings back an item the project removed.
//!
//! [`plan`] is the rule without files: the case of every item ([`Case`]); only the cases
//! [`Case::taken_by_default`] are taken without a decision ([`Row::by_default`]: unless another item
//! of the project holds the key and stays, or the histories do not show that the source's state was made
//! from the project's: [`standing`], [`Row::uncertain`]), the others are reported with both
//! dates. [`apply`] gives the project with the items taken (through the library files, as an
//! open reads them: `storage::library::with_files`) and what the save that writes the take
//! records ([`history::Synced`]): the source's revisions of each item the project's history
//! lacks, then one entry of the command `sync_library`. The sync writes no history itself; the
//! front end leaves the notes on its session's writer ([`history::Writer::note_sync`]) before it
//! makes the take one undo step. [`sync`] reads both folders and gives the answer of the tool
//! `sync_library`, the same for the command line and the editor's host.
//!
//! An item the project pinned at its revision (`Standards::revision_pins`, roadmap 3.8) is
//! never replaced or removed by a sync: its row is [`Case::Pinned`] whatever the source holds.
//! A master library the project follows has its rows [`Row::followed`] taken without asking.
//!
//! A sync is one of a single standard (roadmap 3.6 PR 4), General or another one of the project, each from its own
//! master: the items of the others, the lists and the pins stay as they are. What a standard other than General gets
//! new may take the place of an item the project uses: such a row is not taken by default ([`ask_for_used`]).

use crate::fsys::FileSystem;
use crate::model::macros::Macro;
use crate::model::ops::Clip;
use crate::model::Project;
use crate::storage::library::{self, Item};
use crate::storage::{self, Files};
use crate::store::history::{self, Entry, LibraryHistory, Line, Synced, VERSION};
use openecraft_i18n::tr_fmt;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::UNIX_EPOCH;

pub mod standing;
pub use standing::Replaced;
use standing::Standing;

/// One side of a sync: its items with their hashes, its history and its library files.
#[derive(Clone, Debug, Default)]
pub struct Side {
    /// The standard whose items these are; empty: General.
    pub standard: String,
    pub items: Vec<Item>,
    pub history: LibraryHistory,
    /// The time of the file of an item (UTC) by kind and key: the date of an item without revisions.
    pub times: BTreeMap<(String, String), String>,
    /// The library files by their path in the folder: those of the source are what a take copies.
    pub files: Files,
    /// The items kept at this side's revision ([`Case::Pinned`]), by kind and ID.
    pub pinned: BTreeSet<(String, String)>,
    /// Why a folder of the library files could not be listed: its items are missing here.
    pub unlisted: Option<String>,
}

impl Side {
    pub fn standard(&self) -> &str {
        if self.standard.is_empty() { library::STANDARD } else { &self.standard }
    }

    /// Every hash the item had or replaced in the history, its hash now included.
    fn chain(&self, item: &Item) -> BTreeSet<String> {
        let mut chain: BTreeSet<String> = self.history.chain(&item.kind, &item.id).into_iter().map(str::to_string).collect();
        chain.insert(item.hash.clone());
        chain
    }

    /// The date of the item: that of its revision with its hash now, else the time of its file.
    fn changed(&self, item: &Item) -> Option<String> {
        self.history.of(item).changed.or_else(|| self.times.get(&(item.kind.clone(), item.key.clone())).cloned())
    }

    /// The items of `kind` the history ends with a tombstone, with their last revision: removed.
    fn removed<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = (&'a str, &'a history::Revision)> + 'a {
        self.history.items.iter().filter(move |((k, _), _)| k == kind).filter_map(|((_, id), revisions)| revisions.last().filter(|r| r.hash.is_none() && r.standard == self.standard()).map(|r| (id.as_str(), r)))
    }
}

/// The case of an item in a sync, as the table of the plan names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Case {
    /// The same hash on both sides: nothing to do.
    Same,
    /// The project's hash is in the source item's chain: the source is newer.
    SourceNewer,
    /// The source's hash is in the project item's chain: the project is newer and kept.
    OlderInSource,
    /// Neither hash is in the other's chain, or each is (a revert on one side), or the project went back to its state from
    /// one the source went on to ([`Standing::Returned`]): the user decides.
    BothChanged,
    /// Changed on both sides and neither has revisions: the dates of the files, the user decides.
    NoHistory,
    /// Only in the source, and its ID or hash is in the chain of an item the project removed.
    RemovedInProject,
    /// Only in the source otherwise.
    New,
    /// In the project, and the source's history ends the item with a tombstone whose previous
    /// hash is in the project item's chain: removed only when chosen.
    RemovedInSource,
    /// Differs from the source, and the project pinned it at its revision (roadmap 3.8):
    /// never taken or removed until it is unpinned.
    Pinned,
}

impl Case {
    /// Taken (or removed) without a decision.
    pub fn taken_by_default(self) -> bool {
        matches!(self, Case::SourceNewer | Case::New)
    }

    /// A case the user decides, with a side proposed by the newer date.
    pub fn decided(self) -> bool {
        matches!(self, Case::BothChanged | Case::NoHistory)
    }

    /// Can be taken (or removed) at all, by default or by a choice.
    pub fn takeable(self) -> bool {
        !matches!(self, Case::Same | Case::Pinned)
    }
}

/// One item of a sync.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Row {
    /// The standard of the sync; left out for General.
    #[serde(skip_serializing_if = "is_general")]
    pub standard: String,
    pub kind: String,
    /// The source's key, else the project's.
    pub key: String,
    pub case: Case,
    /// The project's ID of the item, none for an item only in the source.
    pub project_id: Option<String>,
    pub source_id: Option<String>,
    /// The project's key where it differs from the source's (a rename).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_key: Option<String>,
    pub project_hash: Option<String>,
    pub source_hash: Option<String>,
    /// The date of each side's item ([`Side`]).
    pub project_changed: Option<String>,
    pub source_changed: Option<String>,
    /// For a case the user decides: the side with the newer date (`source`, `project`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposed: Option<&'static str>,
    /// The project's ID of another item that holds the source's key: the row is taken only
    /// together with a row that removes or renames that item.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held_by: Option<String>,
    /// The project's state (its date and author) is one it went back to, or the histories do not show that the source's was
    /// made from it ([`standing`]): taken only by the user. Empty for an item the project does not have, but may have removed:
    /// its history cannot be read whole.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uncertain: Option<String>,
    /// A take changes where the project finds an item it uses ([`ask_for_used`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moves: Option<Moved>,
    /// Taken without a decision: [`Case::taken_by_default`], unless it is [`Row::uncertain`], the item that holds its key stays
    /// or it [`Row::moves`] one.
    #[serde(skip)]
    pub by_default: bool,
}

/// An item the project uses that it finds in another standard after a change.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Moved {
    #[serde(skip)]
    pub kind: String,
    #[serde(skip)]
    pub key: String,
    /// The standards it is found in before and after; none: a built-in item, or none.
    pub from: Option<String>,
    pub to: Option<String>,
    /// The pages and report blocks that use it; empty: the project as a whole does.
    pub used_by: Vec<String>,
}

/// The items the project uses that it finds in another standard after a change, from the project before and after it
/// (`openecraft_api::builtin::standards::moved`; the uses of forms and tables are above this module).
pub type Uses<'a> = &'a dyn Fn(&Project, &Project) -> Vec<Moved>;

fn is_general(standard: &str) -> bool {
    standard == library::STANDARD
}

impl Row {
    /// The name `take` gives the row: `<kind>:<key>`, of a standard other than General `<standard>:<kind>:<key>`.
    pub fn name(&self) -> String {
        let name = format!("{}:{}", self.kind, self.key);
        if is_general(&self.standard) { name } else { format!("{}:{name}", self.standard) }
    }

    /// Taken without asking when the project follows the source (roadmap 3.8: a master library in
    /// the follow mode *apply*): only an item newer in the source that is taken by default, never a
    /// new one, one the user decides, a newer project copy or a pinned item.
    pub fn followed(&self) -> bool {
        self.case == Case::SourceNewer && self.by_default
    }

    /// What the user has to know before the item is taken.
    pub fn warning(&self) -> Option<String> {
        if self.case == Case::New && self.uncertain.is_some() {
            return Some(tr_fmt!("{}: the history of the project cannot be read whole, and the project may have removed the item. It is taken only when you choose it", self.name()));
        }
        self.uncertain.as_ref().map(|state| tr_fmt!("{}: the project went back to its state ({}), or the history does not show that the source's was made from it. It is replaced only when you choose the item", self.name(), state))
    }

    /// The ID the item has in the project after a take: the project's (matched by key), else the source's.
    fn id(&self) -> &str {
        self.project_id.as_deref().or(self.source_id.as_deref()).unwrap_or_default()
    }
}

/// The items of a sync with their cases, in the order of the source's items, then those removed in the source.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncPlan {
    pub rows: Vec<Row>,
}

/// The rule of a sync of the project (`ours`) from `theirs` ([`Case`]).
pub fn plan(ours: &Side, theirs: &Side) -> SyncPlan {
    plan_over(ours, theirs, Replaced::Project)
}

/// [`plan`], the items of `ours` being those of a project or, for a send, of the master.
pub(super) fn plan_over(ours: &Side, theirs: &Side, replaced: Replaced) -> SyncPlan {
    let by_id: BTreeMap<(&str, &str), &Item> = ours.items.iter().map(|i| ((i.kind.as_str(), i.id.as_str()), i)).collect();
    let by_key: BTreeMap<(&str, &str), &Item> = ours.items.iter().map(|i| ((i.kind.as_str(), i.key.as_str()), i)).collect();
    let current: BTreeSet<(&str, &str)> = by_id.keys().copied().collect();
    // What cannot be read of the project's history may be a decision for its state: nothing is replaced unasked.
    let unread = replaced == Replaced::Project && !ours.history.check(&[]).is_empty();
    // A project item the source holds by its ID is not matched by key with another.
    let source_ids: BTreeSet<(&str, &str)> = theirs.items.iter().map(|t| (t.kind.as_str(), t.id.as_str())).collect();
    let mut matched = BTreeSet::new();
    let mut rows = Vec::new();
    for t in &theirs.items {
        let o = by_id.get(&(t.kind.as_str(), t.id.as_str())).or_else(|| by_key.get(&(t.kind.as_str(), t.key.as_str())).filter(|o| !source_ids.contains(&(o.kind.as_str(), o.id.as_str())))).copied();
        let mut row = Row { standard: ours.standard().into(), uncertain: None, moves: None, kind: t.kind.clone(), key: t.key.clone(), case: Case::New, project_id: None, source_id: Some(t.id.clone()), project_key: None, project_hash: None, source_hash: Some(t.hash.clone()), project_changed: None, source_changed: theirs.changed(t), proposed: None, held_by: None, by_default: false };
        row.held_by = by_key.get(&(t.kind.as_str(), t.key.as_str())).map(|h| h.id.clone()).filter(|h| Some(h) != o.map(|o| &o.id));
        match o {
            Some(o) => {
                matched.insert((o.kind.as_str(), o.id.as_str()));
                row.project_id = Some(o.id.clone());
                row.project_key = (o.key != t.key).then(|| o.key.clone());
                row.project_hash = Some(o.hash.clone());
                row.project_changed = ours.changed(o);
                row.case = if o.hash == t.hash {
                    Case::Same
                } else {
                    // Each hash in the other's chain: the side that has every revision of the other
                    // (the copied ones of an earlier take) went on after it, such as an undo of a take.
                    let lines = |side: &Side, item: &Item| side.history.revisions(&item.kind, &item.id).iter().map(|r| (r.copy.clone(), r.seq)).collect::<BTreeSet<_>>();
                    let (ours_lines, theirs_lines) = (lines(ours, o), lines(theirs, t));
                    let case = match (theirs.chain(t).contains(&o.hash), ours.chain(o).contains(&t.hash)) {
                        (true, false) => Case::SourceNewer,
                        (false, true) => Case::OlderInSource,
                        (true, true) if theirs_lines.is_subset(&ours_lines) && !ours_lines.is_subset(&theirs_lines) => Case::OlderInSource,
                        (true, true) if ours_lines.is_subset(&theirs_lines) && !theirs_lines.is_subset(&ours_lines) => Case::SourceNewer,
                        (false, false) if ours.history.revisions(&o.kind, &o.id).is_empty() && theirs.history.revisions(&t.kind, &t.id).is_empty() => Case::NoHistory,
                        _ => Case::BothChanged,
                    };
                    let state = || {
                        let last = ours.history.revisions(&o.kind, &o.id).iter().rev().find(|r| r.hash.as_ref() == Some(&o.hash));
                        let dated = last.map(|r| format!("{} {}", r.time, r.author).trim().to_string()).or_else(|| row.project_changed.clone());
                        dated.unwrap_or_else(|| o.hash.chars().take(12).collect())
                    };
                    let (source, own) = (standing::steps(theirs, &t.kind, Some(&t.id)), standing::steps(ours, &o.kind, Some(&o.id)));
                    let (case, uncertain) = match case {
                        Case::SourceNewer if unread => (case, Some(state())),
                        Case::SourceNewer => match standing::standing(&t.hash, &o.hash, &source, &own, replaced) {
                            Standing::Builds => (case, None),
                            Standing::Returned => (Case::BothChanged, (replaced == Replaced::Project).then(state)),
                            Standing::Uncertain => (case, Some(state())),
                        },
                        // Not proposed by its date, although the user decides.
                        Case::BothChanged | Case::NoHistory if unread => (case, Some(state())),
                        Case::BothChanged if replaced == Replaced::Project && standing::went_back(&t.hash, &o.hash, &source, &own) => (case, Some(state())),
                        _ => (case, None),
                    };
                    row.uncertain = uncertain;
                    case
                };
                if row.case != Case::Same && ours.pinned.contains(&(o.kind.clone(), o.id.clone())) {
                    (row.case, row.uncertain) = (Case::Pinned, None);
                }
                if row.case.decided() {
                    let newer = |a: &Option<String>, b: &Option<String>| a.as_deref().and_then(history::parse_time) > b.as_deref().and_then(history::parse_time);
                    row.proposed = Some(if row.uncertain.is_none() && newer(&row.source_changed, &row.project_changed) { "source" } else { "project" });
                }
            }
            None => {
                let removed = ours.removed(&t.kind).any(|(id, _)| !current.contains(&(t.kind.as_str(), id)) && (id == t.id || ours.history.chain(&t.kind, id).contains(t.hash.as_str())));
                if removed {
                    let last = ours.removed(&t.kind).filter(|(id, _)| *id == t.id).map(|(_, r)| r.time.clone()).next();
                    row.case = Case::RemovedInProject;
                    row.project_changed = last;
                } else if unread {
                    row.uncertain = Some(String::new());
                }
            }
        }
        rows.push(row);
    }
    for o in ours.items.iter().filter(|o| !matched.contains(&(o.kind.as_str(), o.id.as_str()))) {
        let chain = ours.chain(o);
        let tombstone = theirs.removed(&o.kind).find(|(id, last)| (*id == o.id || last.key == o.key) && last.prev.iter().any(|p| chain.contains(p)));
        if let Some((id, last)) = tombstone {
            let case = if ours.pinned.contains(&(o.kind.clone(), o.id.clone())) { Case::Pinned } else { Case::RemovedInSource };
            rows.push(Row { standard: ours.standard().into(), uncertain: None, moves: None, kind: o.kind.clone(), key: o.key.clone(), case, project_id: Some(o.id.clone()), source_id: Some(id.to_string()), project_key: None, project_hash: Some(o.hash.clone()), source_hash: None, project_changed: ours.changed(o), source_changed: Some(last.time.clone()), proposed: None, held_by: None, by_default: false });
        }
    }
    for r in &mut rows {
        r.by_default = r.case.taken_by_default() && r.uncertain.is_none();
    }
    settle(&mut rows);
    SyncPlan { rows }
}

/// A row whose key another item holds is taken by default only when that item's row is.
fn settle(rows: &mut [Row]) {
    let mut taken: Vec<bool> = rows.iter().map(|r| r.by_default).collect();
    loop {
        let freed: BTreeSet<(String, String)> = rows.iter().zip(&taken).filter(|(_, t)| **t).filter_map(|(r, _)| Some((r.kind.clone(), r.project_id.clone()?))).collect();
        let mut changed = false;
        for (r, t) in rows.iter().zip(taken.iter_mut()) {
            if *t && r.held_by.as_ref().is_some_and(|h| !freed.contains(&(r.kind.clone(), h.clone()))) {
                *t = false;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for (r, t) in rows.iter_mut().zip(taken) {
        r.by_default = t;
    }
}

/// Leaves to the user the rows of `plan`, a sync of a standard other than General, that bring an item under a new key,
/// or rename one, so that the project finds an item it uses (`uses`) in another standard: each names the item's
/// pages ([`Row::moves`]).
pub fn ask_for_used(prj: &Project, ours: &Side, theirs: &Side, plan: &mut SyncPlan, uses: Uses) {
    // Those a dialog proposes as the newer side are asked for too.
    let new_key = |r: &Row| (r.by_default || r.case.decided() && r.proposed == Some("source") && r.held_by.is_none()) && (r.case == Case::New || r.project_key.is_some());
    if is_general(ours.standard()) || !plan.rows.iter().any(new_key) {
        return;
    }
    // A take that fails says why when it is made.
    let Ok(Some((next, _))) = apply(prj, ours, theirs, plan, new_key) else { return };
    let moved = uses(prj, &next);
    let here = Some(ours.standard());
    for r in plan.rows.iter_mut().filter(|r| new_key(r)) {
        let of_row = |m: &&Moved| {
            let (won, lost) = (m.to.as_deref() == here, m.from.as_deref() == here);
            m.kind == r.kind && won != lost && (won && m.key == r.key || lost && r.project_key.as_ref() == Some(&m.key))
        };
        if let Some(m) = moved.iter().find(of_row) {
            r.moves = Some(m.clone());
            r.by_default = false;
        }
    }
    settle(&mut plan.rows);
}

/// The rows `chosen` of `plan`, by their names, with those of the schemes a chosen workflow bundle names that the project
/// lacks (roadmap 2.53): a bundle without its schemes could not be used.
pub fn with_schemes(theirs: &Side, plan: &SyncPlan, chosen: impl Fn(&Row) -> bool) -> BTreeSet<String> {
    use crate::model::workflow_bundle::{WorkflowBundle, KIND};
    let mut out: BTreeSet<String> = plan.rows.iter().filter(|r| r.case.takeable() && chosen(r)).map(Row::name).collect();
    let taken: BTreeSet<&str> = plan.rows.iter().filter(|r| r.kind == KIND && r.source_hash.is_some() && out.contains(&r.name())).map(|r| r.key.as_str()).collect();
    if taken.is_empty() {
        return out;
    }
    for (_, content) in theirs.files.iter().filter(|(rel, c)| library::item_of_file(rel, c).is_some_and(|i| i.kind == KIND && taken.contains(i.key.as_str()))) {
        let bundle = serde_json::from_slice::<Value>(content).ok().and_then(|mut v| serde_json::from_value::<WorkflowBundle>(v["item"].take()).ok()).unwrap_or_default();
        for r in plan.rows.iter().filter(|r| r.project_id.is_none() && r.source_hash.is_some() && r.held_by.is_none()) {
            if bundle.schemes.get(&r.kind).is_some_and(|s| Some(&s.id) == r.source_id.as_ref()) {
                out.insert(r.name());
            }
        }
    }
    out
}

/// The project with the rows `chosen` of `plan` taken from `theirs` (an item replaced, added,
/// or for [`Case::RemovedInSource`] removed), and the notes for the save that writes it; none
/// when nothing is to be taken. An item matched by key keeps the project's ID.
pub fn apply(prj: &Project, ours: &Side, theirs: &Side, plan: &SyncPlan, chosen: impl Fn(&Row) -> bool) -> Result<Option<(Project, Vec<Synced>)>, String> {
    let chosen = with_schemes(theirs, plan, chosen);
    let rows: Vec<&Row> = plan.rows.iter().filter(|r| r.case.takeable() && chosen.contains(&r.name())).collect();
    if rows.is_empty() {
        return Ok(None);
    }
    // The source's files by kind and key.
    let mut source: BTreeMap<(String, String), (&String, &Vec<u8>)> = BTreeMap::new();
    for (rel, content) in &theirs.files {
        if let Some(item) = library::item_of_file(rel, content) {
            source.insert((item.kind, item.key), (rel, content));
        }
    }
    // The file of an item that holds the key of a taken one would be overwritten: only when it goes too.
    let freed: BTreeSet<(&str, &str)> = rows.iter().filter_map(|r| Some((r.kind.as_str(), r.project_id.as_deref()?))).collect();
    if let Some(row) = rows.iter().find(|r| r.case != Case::RemovedInSource && r.held_by.as_deref().is_some_and(|h| !freed.contains(&(r.kind.as_str(), h)))) {
        return Err(tr_fmt!("{} cannot be taken: another library item of the project has this key and is kept (take that item's row too, or rename it first)", row.name()));
    }
    let standard = ours.standard();
    let kinds: BTreeSet<String> = rows.iter().map(|r| library::kind_in(standard, &r.kind)).collect();
    let mut next = library::with_files(prj, &kinds, |files| {
        let mut own: BTreeMap<(String, String), String> = BTreeMap::new();
        for (rel, content) in files.iter().filter(|(rel, _)| library::standard_of(rel) == Some(standard)) {
            if let Some(item) = library::item_of_file(rel, content) {
                own.insert((item.kind, item.id), rel.clone());
            }
        }
        // Every file taken away before any is written: a removed item's path may be that of a taken one.
        for row in &rows {
            if let Some(rel) = row.project_id.as_ref().and_then(|id| own.get(&(row.kind.clone(), id.clone()))) {
                files.remove(rel);
            }
        }
        for row in rows.iter().filter(|r| r.case != Case::RemovedInSource) {
            let (rel, content) = source.get(&(row.kind.clone(), row.key.clone())).ok_or_else(|| tr_fmt!("The source has no file of the library item {}", row.name()))?;
            let content = match &row.project_id {
                Some(id) if row.source_id.as_ref() != Some(id) => {
                    let mut envelope: Value = serde_json::from_slice(content).map_err(|e| e.to_string())?;
                    envelope["id"] = json!(id);
                    serde_json::to_vec(&envelope).map_err(|e| e.to_string())?
                }
                _ => content.to_vec(),
            };
            files.insert(rel.to_string(), content);
        }
        Ok(())
    })?;
    next.languages.check_new(&prj.languages)?;
    // An ID derived from the key is no entry of `library_ids`: named there, the front end's fix-up
    // of the IDs (`Project::follow_library_ids`) keeps it instead of giving the new key a new one.
    for row in rows.iter().filter(|r| r.case != Case::RemovedInSource && !Project::ONE_ITEM_KINDS.contains(&r.kind.as_str())) {
        let ids = if is_general(standard) { &mut next.library_ids } else { next.standards.ids.entry(standard.to_string()).or_default() };
        ids.entry(row.kind.clone()).or_default().entry(row.key.clone()).or_insert_with(|| row.id().to_string());
    }
    let notes = rows.iter().map(|row| synced(ours, theirs, row)).collect();
    Ok(Some((next, notes)))
}

/// What the save that writes the take of `row` records.
pub(super) fn synced(ours: &Side, theirs: &Side, row: &Row) -> Synced {
    let id = row.id().to_string();
    let known: BTreeSet<(&str, u64)> = ours.history.revisions(&row.kind, &id).iter().map(|r| (r.copy.as_str(), r.seq)).collect();
    let copied = row.source_id.as_ref().map(|sid| theirs.history.revisions(&row.kind, sid)).unwrap_or_default();
    let copied = copied
        .iter()
        .filter(|r| !known.contains(&(r.copy.as_str(), r.seq)))
        .map(|r| Line {
            v: VERSION,
            copy: r.copy.clone(),
            seq: r.seq,
            client: r.client.clone(),
            session: r.session.clone(),
            time: r.time.clone(),
            front_end: r.front_end.clone(),
            author: r.author.clone(),
            command: r.command.clone(),
            library: vec![Entry { standard: row.standard.clone(), kind: row.kind.clone(), id: id.clone(), key: r.key.clone(), hash: r.hash.clone(), prev: r.prev.clone() }],
        })
        .collect();
    // A take over a change of the project names the source's head too: the two chains join.
    let prev = match (row.case.decided(), &row.source_hash) {
        (true, Some(head)) => vec![head.clone()],
        _ => Vec::new(),
    };
    let hash = if row.case == Case::RemovedInSource { None } else { row.source_hash.clone() };
    Synced { kind: row.kind.clone(), id, hash, prev, copied }
}

impl Side {
    /// The envelope of the item `id` of `kind` in its library file, without what a take does
    /// not change (`format`, `id`, `kind`, `standard`); none for an item kept in a record.
    pub fn envelope(&self, kind: &str, id: &str) -> Option<Value> {
        let (_, content) = self.files.iter().find(|(rel, content)| library::item_of_file(rel, content).is_some_and(|i| i.kind == kind && i.id == id))?;
        let mut envelope: Value = serde_json::from_slice(content).ok()?;
        let map = envelope.as_object_mut()?;
        for field in ["format", "id", "kind", "standard"] {
            map.remove(field);
        }
        Some(envelope)
    }
}

/// A field that differs between two items: its path (`item.lines[2].to`), and its value on
/// each side (none: the side lacks it).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Field {
    pub path: String,
    pub before: Option<Value>,
    pub after: Option<Value>,
}

/// The fields of `before` that `after` changes, adds or removes, in the order of their paths:
/// objects and lists are compared field by field and entry by entry, anything else whole.
pub fn diff(before: &Value, after: &Value) -> Vec<Field> {
    fn walk(path: String, a: Option<&Value>, b: Option<&Value>, out: &mut Vec<Field>) {
        let field = |key: &str| if path.is_empty() { key.to_string() } else { format!("{path}.{key}") };
        match (a, b) {
            (Some(Value::Object(a)), Some(Value::Object(b))) => {
                let keys: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
                for key in keys {
                    walk(field(key), a.get(key), b.get(key), out);
                }
            }
            (Some(Value::Array(a)), Some(Value::Array(b))) => {
                for i in 0..a.len().max(b.len()) {
                    walk(format!("{path}[{i}]"), a.get(i), b.get(i), out);
                }
            }
            (a, b) if a != b => out.push(Field { path, before: a.cloned(), after: b.cloned() }),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(String::new(), Some(before), Some(after), &mut out);
    out
}

/// The fields `after` changes in the macro `before` ([`diff`]), a drawing as one field: what it holds and its hash.
pub fn macro_diff(before: &Macro, after: &Macro) -> Vec<Field> {
    let drawing = |clip: &Clip| {
        let holds = Macro { clip: clip.clone(), ..Default::default() }.summary();
        json!(format!("{holds} ({})", &library::item_hash(&json!(clip))[..8]))
    };
    let shown = |m: &Macro| {
        let mut value = json!(m);
        value["clip"] = drawing(&m.clip);
        for (i, p) in m.pages.iter().enumerate() {
            value["pages"][i]["clip"] = drawing(&p.clip);
        }
        for (i, v) in m.variants.iter().enumerate() {
            value["variants"][i]["clip"] = drawing(&v.clip);
            for (j, p) in v.pages.iter().enumerate() {
                value["variants"][i]["pages"][j]["clip"] = drawing(&p.clip);
            }
        }
        for (i, r) in m.representations.iter().enumerate().filter(|(_, r)| !r.clip.is_empty()) {
            value["representations"][i]["clip"] = drawing(&r.clip);
        }
        value
    };
    diff(&shown(before), &shown(after))
}

/// The fields a take of `row` changes in the project's item ([`diff`]): every field added for a new
/// item, every field removed for one removed in the source. None when an item's content is not at hand (an
/// entry its kind keeps in a record).
pub fn item_diff(ours: &Side, theirs: &Side, row: &Row) -> Option<Vec<Field>> {
    let side = |side: &Side, id: &Option<String>| match id {
        Some(id) => side.envelope(&row.kind, id),
        None => Some(json!({})),
    };
    let before = side(ours, &row.project_id)?;
    let after = if row.case == Case::RemovedInSource { json!({}) } else { side(theirs, &row.source_id)? };
    Some(diff(&before, &after))
}

fn items_in(standard: &str, items: Vec<Item>) -> Vec<Item> {
    items.into_iter().filter(|item| item.standard == standard).collect()
}

/// The side of the library files of `standard` below the folder `dir`, with its history.
pub fn side_of(fs: &dyn FileSystem, dir: &Path, standard: &str) -> Result<Side, String> {
    side_until(fs, dir, standard, &|| false)
}

/// [`side_of`], which ends before the next file with an error nobody is told once `cancelled` says so.
fn side_until(fs: &dyn FileSystem, dir: &Path, standard: &str, cancelled: &dyn Fn() -> bool) -> Result<Side, String> {
    let going = || if cancelled() { Err(String::new()) } else { Ok(()) };
    let mut files = Files::new();
    let mut times = BTreeMap::new();
    storage::refuse_links(fs, dir, [format!("{}/{standard}", library::DIR).as_str()])?;
    // Only its own folder: a master is read once for each standard.
    let mut stack = vec![dir.join(library::DIR).join(standard)];
    let mut unlisted = None;
    while let Some(at) = stack.pop() {
        going()?;
        let entries = fs.list(&at).unwrap_or_else(|e| {
            if e.kind() != std::io::ErrorKind::NotFound {
                unlisted = Some(tr_fmt!("Cannot read {}: {}", at.display(), openecraft_i18n::io_error(&e)));
            }
            Vec::new()
        });
        for entry in entries {
            if entry.stat.is_dir {
                stack.push(entry.path);
                continue;
            }
            let rel = entry.path.strip_prefix(dir).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
            if entry.stat.is_link {
                super::layout::refuse_library_link(fs, dir, &rel, &library::Named::of([standard]))?;
            }
            if library::standard_of(&rel) != Some(standard) {
                continue;
            }
            going()?;
            let content = fs.read(&entry.path).map_err(|e| tr_fmt!("Cannot read {}: {}", entry.path.display(), openecraft_i18n::io_error(&e)))?;
            if let (Some(item), Some(ms)) = (library::item_of_file(&rel, &content), entry.stat.modified.and_then(|m| m.duration_since(UNIX_EPOCH).ok())) {
                times.insert((item.kind, item.key), crate::engine::journal::utc_time(u64::try_from(ms.as_millis()).unwrap_or(u64::MAX)));
            }
            files.insert(rel, content);
        }
    }
    let items = library::items_of(&files)?.items;
    let history = history::library_until(fs, dir, cancelled);
    // It may lack files then.
    going()?;
    Ok(Side { standard: standard.into(), items, history, times, files, pinned: BTreeSet::new(), unlisted })
}

/// The folder of a source given as a folder or as a file in it (a manifest).
pub fn folder_of(fs: &dyn FileSystem, path: &Path) -> Result<std::path::PathBuf, String> {
    let dir = match fs.stat(path) {
        Ok(stat) if stat.is_dir => path.to_path_buf(),
        Ok(_) => path.parent().map(Path::to_path_buf).unwrap_or_default(),
        Err(e) => return Err(tr_fmt!("Cannot read {}: {}", path.display(), openecraft_i18n::io_error(&e))),
    };
    if !fs.stat(&dir.join(library::DIR)).is_ok_and(|s| s.is_dir) {
        return Err(tr_fmt!("{} holds no library items (no folder library)", dir.display()));
    }
    Ok(dir)
}

/// The project of a source that is a project in one file (`.oec`), read only: its items have no
/// history. `None` for a folder, and for a file in a folder with library items.
fn project_file(fs: &dyn FileSystem, path: &Path) -> Option<Result<Project, String>> {
    let single = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("oec")) && fs.stat(path).is_ok_and(|s| !s.is_dir);
    if !single || folder_of(fs, path).is_ok() {
        return None;
    }
    let text = fs.read(path).map_err(|e| tr_fmt!("Cannot read {}: {}", path.display(), openecraft_i18n::io_error(&e)));
    Some(text.and_then(|bytes| Project::from_json(&String::from_utf8_lossy(&bytes))))
}

/// Both sides of a sync of the items of `standard` of the project `prj` (in the folder `folder`, none: not in one, no
/// history) from `source` (a folder or a file in it): the source's folder, the project's side
/// with its items as the project holds them now, and the source's side.
pub fn sides(fs: &dyn FileSystem, prj: &Project, folder: Option<&Path>, source: &Path, standard: &str) -> Result<(std::path::PathBuf, Side, Side), String> {
    let (source_dir, theirs) = source_side(fs, source, standard, &|| false)?;
    Ok((source_dir, our_side(fs, prj, folder, standard)?, theirs))
}

/// The source's folder and side of [`sides`]: all that is read of the source, which may be on a slow share. Once `cancelled`
/// says so it ends before the next file, with an error nobody is told.
pub fn source_side(fs: &dyn FileSystem, source: &Path, standard: &str, cancelled: &dyn Fn() -> bool) -> Result<(std::path::PathBuf, Side), String> {
    let (source_dir, theirs) = match project_file(fs, source) {
        Some(file) => (source.to_path_buf(), our_side(fs, &file?, None, standard)?),
        None => {
            let dir = folder_of(fs, source)?;
            let side = side_until(fs, &dir, standard, cancelled)?;
            (dir, side)
        }
    };
    // An empty side would read as if nothing were new: a wrong folder, or a project whose items are not in files yet.
    if !is_general(standard) && theirs.items.is_empty() && !theirs.history.items.values().flatten().any(|r| r.standard == standard) {
        return Err(tr_fmt!("{} holds no library items of the standard {} (no folder library/{})", source_dir.display(), standard, standard));
    }
    Ok((source_dir, theirs))
}

/// The project's side of a sync: the items as the project `prj` holds them now, not as its folder
/// was last written, with the history of the folder `folder` (none: not in one) and its pins. Made
/// again after a take without reading the source again ([`sides`]).
pub fn our_side(fs: &dyn FileSystem, prj: &Project, folder: Option<&Path>, standard: &str) -> Result<Side, String> {
    let mut ours = match folder {
        Some(dir) => side_of(fs, dir, standard)?,
        None => Side { standard: standard.into(), ..Side::default() },
    };
    let files = library::files(prj)?;
    ours.items = items_in(standard, library::items_of(&files)?.items);
    ours.files = files.into_iter().filter(|(rel, _)| library::standard_of(rel) == Some(standard)).collect();
    ours.pinned = prj.standards.revision_pins.iter().flat_map(|(kind, ids)| ids.iter().map(move |id| (kind.clone(), id.clone()))).collect();
    Ok(ours)
}

/// What a sync gives the tool: its answer and, unless it was a dry run or nothing is taken,
/// the project with the take and the notes for its save.
#[derive(Debug)]
pub struct Outcome {
    pub answer: Value,
    pub taken: Option<(Project, Vec<Synced>)>,
}

/// The tool `sync_library`: the project `prj` (in the folder `folder`, none: not in one, no
/// history) synchronized from the folder `source`; `take` names further rows to take
/// (`<kind>:<key>`, [`Row::name`]) beside those taken by default; `dry_run` takes nothing. The items of General;
/// [`sync_standard`] takes those of any standard.
pub fn sync(fs: &dyn FileSystem, prj: &Project, folder: Option<&Path>, source: &Path, dry_run: bool, take: &[String]) -> Result<Outcome, String> {
    sync_standard(fs, prj, folder, source, library::STANDARD, dry_run, take, &|_, _| Vec::new())
}

/// [`sync`] of the items of `standard`; `uses` finds the items the project uses that a take moves ([`ask_for_used`]).
#[allow(clippy::too_many_arguments)]
pub fn sync_standard(fs: &dyn FileSystem, prj: &Project, folder: Option<&Path>, source: &Path, standard: &str, dry_run: bool, take: &[String], uses: Uses) -> Result<Outcome, String> {
    let (source_dir, ours, theirs) = sides(fs, prj, folder, source, standard)?;
    let mut plan = plan(&ours, &theirs);
    ask_for_used(prj, &ours, &theirs, &mut plan, uses);
    let named: BTreeSet<&str> = take.iter().map(|t| t.trim()).filter(|t| !t.is_empty()).collect();
    if let Some(pinned) = named.iter().find(|n| plan.rows.iter().any(|r| r.name() == **n && r.case == Case::Pinned)) {
        return Err(tr_fmt!("{} is pinned at the project's revision: unpin it first (pin_library_revision with unpin)", pinned));
    }
    if let Some(unknown) = named.iter().find(|n| !plan.rows.iter().any(|r| r.name() == **n && r.case.takeable())) {
        return Err(tr_fmt!("{} is no library item of the sync that can be taken (names are <kind>:<key>, as the dry run lists them)", unknown));
    }
    let chosen = with_schemes(&theirs, &plan, |r| r.by_default || named.contains(r.name().as_str()));
    let chosen = |r: &Row| r.case.takeable() && chosen.contains(&r.name());
    let taken = if dry_run { None } else { apply(prj, &ours, &theirs, &plan, chosen)? };
    let mut answer = sync_json(&plan, &source_dir, dry_run, &chosen);
    if let Some(notes) = answer["notes"].as_array_mut() {
        // Why items are not taken unasked.
        notes.extend(ours.history.check(&[]).into_iter().map(Value::from));
    }
    Ok(Outcome { answer, taken })
}

/// The answer of the tool `sync_library` for `plan`: every row that is not the same on both
/// sides with whether it is taken (in a dry run: would be), and the counts.
pub fn sync_json(plan: &SyncPlan, source: &Path, dry_run: bool, chosen: &dyn Fn(&Row) -> bool) -> Value {
    let rows: Vec<Value> = plan
        .rows
        .iter()
        .filter(|r| r.case != Case::Same)
        .map(|r| {
            let mut v = json!(r);
            v["name"] = json!(r.name());
            v["taken"] = json!(chosen(r));
            v
        })
        .collect();
    let taken = rows.iter().filter(|r| r["taken"] == true).count();
    let mut notes = Vec::new();
    let undated = plan.rows.iter().filter(|r| r.case == Case::NoHistory).count();
    if undated > 0 {
        notes.push(tr_fmt!("{} library items were changed on both sides without a history: their dates are those of their files", undated));
    }
    notes.extend(plan.rows.iter().filter_map(Row::warning));
    json!({
        "source": crate::fsys::display_path(source),
        "dry_run": dry_run,
        "items": rows,
        "same": plan.rows.iter().filter(|r| r.case == Case::Same).count(),
        "taken": taken,
        "kept": plan.rows.iter().filter(|r| r.case != Case::Same).count() - taken,
        "notes": notes,
    })
}

/// The by-name imports of the front ends (3.13 PR 6: company forms, property libraries): the
/// items of `incoming`, the project `prj` with an imported library merged into a copy of it,
/// that the rule of a sync ([`plan`]) finds older than the project's item by the history of the
/// folder `dir` ([`Case::OlderInSource`]): older revisions of items the project holds, which the
/// import leaves out. As kind and key; an item the merge added or changed to a hash the history
/// does not know is not older.
pub fn older(fs: &dyn FileSystem, dir: &Path, prj: &Project, incoming: &Project) -> Result<BTreeSet<(String, String)>, String> {
    let history = history::library(fs, dir);
    if history.items.is_empty() {
        return Ok(BTreeSet::new());
    }
    let ours = Side { items: items_in(library::STANDARD, library::items(prj)?.items), history, ..Side::default() };
    let theirs = Side { items: items_in(library::STANDARD, library::items(incoming)?.items), ..Side::default() };
    Ok(plan(&ours, &theirs).rows.into_iter().filter(|r| r.case == Case::OlderInSource).map(|r| (r.kind, r.key)).collect())
}

/// The items of `kinds` of the company library, the master library of General
/// (`Standards::master`, a project folder or library folder), read from its library files as an
/// open reads them; none when the project has no master library. Only the folders of these kinds are
/// read.
pub fn company_items(fs: &dyn FileSystem, prj: &Project, kinds: &[&str]) -> Result<Option<Project>, String> {
    let Some(master) = prj.standards.master(crate::model::standards::GENERAL) else { return Ok(None) };
    let dir = folder_of(fs, Path::new(master))?;
    let base = dir.join(library::DIR).join(library::STANDARD);
    let mut files = Files::new();
    for kind in kinds {
        let at = format!("{}/{}", library::DIR, library::STANDARD);
        storage::refuse_links(fs, &dir, [format!("{at}/{kind}").as_str(), &format!("{at}/{kind}.order.json")])?;
        for entry in fs.list(&base.join(kind)).unwrap_or_default().into_iter().filter(|e| !e.stat.is_dir) {
            let rel = format!("{at}/{kind}/{}", entry.path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default());
            if library::is_file(&rel) {
                if entry.stat.is_link {
                    storage::refuse_link(fs, &dir, &entry.path)?;
                }
                files.insert(rel, fs.read(&entry.path).map_err(|e| tr_fmt!("Cannot read {}: {}", entry.path.display(), openecraft_i18n::io_error(&e)))?);
            }
        }
        if let Ok(order) = fs.read(&base.join(format!("{kind}.order.json"))) {
            files.insert(format!("{at}/{kind}.order.json"), order);
        }
    }
    let kinds: BTreeSet<String> = kinds.iter().map(|k| k.to_string()).collect();
    library::with_files(&Project::default(), &kinds, |library| {
        library.extend(files);
        Ok(())
    })
    .map(Some)
}

#[cfg(test)]
mod tests;
