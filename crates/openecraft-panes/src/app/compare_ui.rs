//! Compare window: the changes of the project from a revision, a checkpoint or another
//! project file, one row per object with its changed properties (`compare::changes`,
//! objects paired by id, so a renamed device is changed); selected rows are taken over.
//! Projects without a common history are compared by a comparison scheme (`compare::matching`): their ids say nothing
//! about each other, so nothing can be taken over then.
//! In a project folder an object only the other state has is shown with who deleted it and when
//! (`object_history::deletions`), once the changes are saved.
//! The project of a file is checked as an incoming one on request ([`incoming`]).
//! The comparison runs as a job beside the window, one kind of object after the other,
//! and can be stopped. Checkpoints are created and deleted here.

use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_ui::table::{Column, Table, wrapped_cell_height};
use super::edit_copy;
use super::library_items_ui::time_text;
use super::library_sync_ui::folder_of;
use crate::session::Session;
use openecraft_core::compare::changes::{self as records, Kind, ObjectChange};
use openecraft_core::compare::matching::{self, Ambiguous};
use openecraft_core::compare::{self, Difference, Item};
use openecraft_core::model::Project;
use openecraft_core::object_history::{deletions, Deletion, Deletions};
use openecraft_core::revision::ChangeKind;
use egui::{Color32, RichText};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_jobs::{Ctx, Handle, Outcome, Progress, Runner};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub mod incoming;

/// The comparison running beside the window, with the change records as partial results; an error is why its scheme cannot
/// be used.
type Running = Handle<Result<Found, String>, Vec<ObjectChange>>;

/// What a comparison finds beside its change records.
#[derive(Default)]
struct Found {
    /// By id: the differences to take over.
    diffs: Vec<Difference>,
    /// By a scheme: the objects its keys could not tell apart.
    ambiguous: Vec<Ambiguous>,
    /// By a scheme: how many objects of each kind were paired.
    paired: Vec<(&'static str, usize)>,
}

/// Who deleted the objects only the source has, read from the history of the project folder after the comparison.
#[derive(Default)]
struct Deleted {
    /// It was looked up for what the comparison found.
    asked: bool,
    job: Option<Handle<Deletions>>,
    told: Deletions,
    error: Option<String>,
}

/// The state of the pane, of one open project ([`CompareUi::project_replaced`]).
#[derive(Default)]
pub struct CompareUi {
    pub open: bool,
    /// Name and project compared with.
    pub source: Option<(String, Arc<Project>)>,
    /// The source is a state of the open project, whatever its project id (Save as gives a new one).
    own: bool,
    /// The name of the comparison scheme that pairs the objects; none: by their ids ([`CompareUi::set_scheme`]).
    scheme: Option<String>,
    /// Another project was chosen: the scheme the project uses for it is still to be taken.
    first: bool,
    /// By a scheme: the objects not paired for a key several of them have, and how many of each kind were paired.
    pub ambiguous: Vec<Ambiguous>,
    pub paired: Vec<(&'static str, usize)>,
    /// The differences the ticks and the take-over are of.
    pub diffs: Vec<Difference>,
    /// The changes from the source to the project (`changes(source, project)`: added is only in
    /// the project); while a comparison runs, those it found so far.
    pub changes: Vec<ObjectChange>,
    /// History revision the differences were computed for.
    pub diff_rev: u64,
    /// Where the comparison runs (the editor gives the runner of its threads); none: here, at once.
    pub runner: Option<Runner>,
    /// The comparison running and the revision it is of.
    job: Option<(u64, Running)>,
    /// The revision whose comparison was stopped or failed, with the error: not started again by itself.
    stopped: Option<(u64, String)>,
    deleted: Deleted,
    /// The check of the project of a file.
    pub incoming: incoming::Incoming,
    /// The rows with the differences their ticks take over, built once per state of `changes` and `diffs`.
    layout: Option<Vec<(At, Vec<Item>)>>,
    /// The differences ticked, by the element: a tick follows its difference when the differences are found again.
    pub checked: BTreeSet<Item>,
    /// The object (its kind, id and name) whose row is opened and scrolled to once it is found.
    pub show: Option<(&'static str, Option<u64>, String)>,
    pub checkpoint_name: String,
    pub checkpoint_description: String,
}

impl CompareUi {
    /// Compares with a project file that finished loading.
    pub fn set_file(&mut self, name: &str, prj: Project) {
        self.set_source(tr_fmt!("File {}", name), prj);
        self.open = true;
    }

    /// Compares with a kept version of local changes of a shared project, or another state of this one: by id.
    pub fn set_kept(&mut self, name: String, prj: Project) {
        self.set_state(name, prj);
        self.open = true;
    }

    /// Compares with another state of this project, such as a revision: by id, also when a scheme was chosen for the
    /// project compared with before.
    pub fn set_state(&mut self, name: String, prj: Project) {
        self.scheme = None;
        self.set_source(name, prj);
        (self.own, self.first) = (true, false);
    }

    pub fn set_source(&mut self, name: String, prj: Project) {
        self.source = Some((name, Arc::new(prj)));
        (self.own, self.first) = (false, true);
        self.incoming = Default::default();
        self.show = None;
        self.forget();
    }

    /// Another project was opened in place of the one shown: what it was compared with goes, unless it is the `same` one
    /// read again.
    pub fn project_replaced(&mut self, same: bool) {
        self.forget();
        // A check took the project before as its reference.
        self.incoming = Default::default();
        if !same {
            (self.source, self.own, self.scheme, self.show) = (None, false, None, None);
        }
    }

    /// The comparison scheme the objects are paired by; none: by their ids.
    pub fn scheme(&self) -> Option<&str> {
        self.scheme.as_deref()
    }

    /// Pairs the objects by the comparison scheme `name` of the project from now on, or by their ids.
    pub fn set_scheme(&mut self, name: Option<String>) {
        self.first = false;
        if self.scheme != name {
            self.scheme = name;
            self.forget();
        }
    }

    /// Drops what was found: the next update compares anew.
    fn forget(&mut self) {
        self.diff_rev = 0;
        self.checked.clear();
        self.diffs.clear();
        self.changes.clear();
        self.ambiguous.clear();
        self.paired.clear();
        self.layout = None;
        self.stopped = None;
        self.forget_deleted();
        if let Some((_, job)) = self.job.take() {
            job.cancel();
        }
    }

    fn forget_deleted(&mut self) {
        if let Some(job) = std::mem::take(&mut self.deleted).job {
            job.cancel();
        }
    }

    /// Whether the history of the project folder can say who deleted the objects of the comparison: it is over, went by
    /// id, and an object is only in the source, a state of the same project `prj` (the ids of another one say nothing here).
    fn has_deleted(&self, prj: &Project) -> bool {
        let same = |other: &Project| !prj.info.id.is_empty() && other.info.id == prj.info.id;
        (self.own || self.source.as_ref().is_some_and(|(_, other)| same(other))) && self.scheme.is_none() && self.job.is_none() && self.stopped.is_none() && self.changes.iter().any(|c| deleted_id(c).is_some())
    }

    /// Looks up who deleted the objects only the source has, once per comparison and beside the window. Not before the
    /// changes are saved: the history of the folder lacks a deletion until then, and could name an earlier one.
    fn follow_deleted(&mut self, session: &Session) {
        if !self.deleted.asked && self.diff_rev == session.history.rev && self.has_deleted(&session.prj) && !session.dirty() {
            let Some(dir) = folder_of(session) else { return };
            self.deleted.asked = true;
            let removed: Vec<(u64, &'static str)> = self.changes.iter().filter_map(|c| Some((deleted_id(c)?, c.object))).collect();
            let runner = self.runner.clone().unwrap_or_else(Runner::inline);
            let fs = session.file_system();
            self.deleted.job = Some(runner.start(tr("Reading the history"), move |ctx: &Ctx<()>| deletions(&*fs, &dir, removed, &|| ctx.cancelled())));
        }
        let Some(outcome) = self.deleted.job.as_ref().and_then(Handle::take) else { return };
        self.deleted.job = None;
        match outcome {
            Outcome::Done(told) => self.deleted.told = told,
            Outcome::Failed(e) => self.deleted.error = Some(e),
            Outcome::Cancelled => {}
        }
    }

    /// Who deleted the object of `c`, and when; none when the history of the project folder does not say so.
    pub fn deletion(&self, c: &ObjectChange) -> Option<&Deletion> {
        self.deleted.told.found.get(&deleted_id(c)?)
    }

    /// The day before which a clean-up dropped the history, when that can be why an object is without its deletion.
    fn cleaned_before(&self) -> Option<String> {
        let day = self.deleted.told.cleaned.as_ref()?;
        self.changes.iter().any(|c| deleted_id(c).is_some() && self.deletion(c).is_none()).then(|| day.clone())
    }

    /// Starts the comparison of `current` at history revision `rev` when there is none of it, and takes
    /// what the running one found; the differences and their revision change only once it is done.
    pub fn update(&mut self, current: &Project, rev: u64) {
        let Some((_, other)) = &self.source else { return };
        if std::mem::take(&mut self.first) && self.scheme.is_none() {
            self.scheme = matching::in_use(current, other);
        }
        let started = self.job.as_ref().is_some_and(|(r, _)| *r == rev);
        if self.diff_rev != rev && !started && !self.stopped.as_ref().is_some_and(|(r, _)| *r == rev) {
            if let Some((_, old)) = self.job.take() {
                old.cancel();
            }
            let (current, other) = (Arc::new(current.clone()), other.clone());
            let runner = self.runner.clone().unwrap_or_else(Runner::inline);
            self.changes.clear();
            self.ambiguous.clear();
            self.paired.clear();
            self.layout = None;
            self.forget_deleted();
            let scheme = self.scheme.clone();
            let work = move |ctx: &Ctx<Vec<ObjectChange>>| match &scheme {
                None => Ok(Found { diffs: compare_job(ctx, &current, &other), ..Default::default() }),
                Some(name) => scheme_job(ctx, &current, &other, name),
            };
            self.job = Some((rev, runner.start(tr("Comparing the project"), work)));
        }
        let Some((r, job)) = &self.job else { return };
        let r = *r;
        // The outcome first: the job gave all its partials before it, so none is left behind.
        let outcome = job.take();
        let found: Vec<ObjectChange> = job.take_partials().into_iter().flatten().collect();
        if !found.is_empty() {
            self.changes.extend(found);
            self.layout = None;
        }
        match outcome {
            None => {}
            Some(Outcome::Done(Err(e))) => {
                self.job = None;
                self.stopped = Some((r, e));
            }
            Some(Outcome::Done(Ok(found))) => {
                self.job = None;
                self.layout = None;
                (self.diffs, self.ambiguous, self.paired) = (found.diffs, found.ambiguous, found.paired);
                self.diff_rev = r;
                let items: BTreeSet<&Item> = self.diffs.iter().map(|d| &d.item).collect();
                self.checked.retain(|i| items.contains(i));
            }
            Some(Outcome::Cancelled) => {
                self.job = None;
                self.stopped = Some((r, String::new()));
            }
            Some(Outcome::Failed(e)) => {
                self.job = None;
                self.stopped = Some((r, e));
            }
        }
    }

    /// How far the running comparison is; `None` when none runs.
    pub fn progress(&self) -> Option<Progress> {
        self.job.as_ref().map(|(_, job)| job.progress())
    }

    /// Stops the running comparison; it is not started again until [`CompareUi::compare_again`].
    pub fn stop(&mut self) {
        if let Some((r, job)) = self.job.take() {
            job.cancel();
            self.stopped = Some((r, String::new()));
        }
    }

    /// The comparison was stopped (empty) or failed (the error).
    pub fn stopped(&self) -> Option<&str> {
        self.stopped.as_ref().map(|(_, e)| e.as_str())
    }

    /// The comparison ended early with something found: the rows are not all there are.
    pub fn incomplete(&self) -> bool {
        self.stopped.is_some() && !(self.changes.is_empty() && self.diffs.is_empty())
    }

    /// Starts a stopped comparison again at the next update.
    pub fn compare_again(&mut self) {
        self.stopped = None;
    }

    /// The rows of the pane: the change records of one object together, each with the differences
    /// its tick takes over; then the differences no record names (the page order).
    pub fn rows(&mut self) -> Vec<(Row<'_>, &[Item])> {
        self.lay_out();
        shown(self.layout.as_deref().unwrap_or_default(), &self.changes, &self.diffs)
    }

    /// Builds the rows when the records or the differences changed since.
    fn lay_out(&mut self) {
        if self.layout.is_none() {
            self.layout = Some(layout(&self.changes, &self.diffs, self.source.as_ref().map(|s| &*s.1)));
        }
    }
}

/// Where the records of a row are: a range of the changes, or a difference no record names.
#[derive(Clone, Debug, PartialEq)]
enum At {
    Object(std::ops::Range<usize>),
    Difference(usize),
}

/// The rows of `changes` and `diffs` with the differences their ticks take over, as [`CompareUi::rows`];
/// the source's pages are read once, for the pages the moved objects were on.
fn layout(changes: &[ObjectChange], diffs: &[Difference], source: Option<&Project>) -> Vec<(At, Vec<Item>)> {
    let present: BTreeSet<&Item> = diffs.iter().map(|d| &d.item).collect();
    let moved: BTreeSet<u64> = changes.iter().filter(|c| c.kind == Kind::Moved).filter_map(|c| c.id).collect();
    let mut from: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    if let Some(source) = source.filter(|_| !moved.is_empty()) {
        for p in &source.pages {
            for id in openecraft_core::options::item_ids(p) {
                if moved.contains(&id) {
                    from.entry(id).or_default().push(p.id);
                }
            }
        }
    }
    let mut rows: Vec<(At, Vec<Item>)> = Vec::new();
    let mut start = 0;
    for end in 1..=changes.len() {
        if end == changes.len() || !same_object(&changes[start], &changes[end]) {
            let mut items: Vec<Item> = changes[start..end].iter().flat_map(|c| items_of(c, diffs, &present, &from)).collect();
            items.sort();
            items.dedup();
            rows.push((At::Object(start..end), items));
            start = end;
        }
    }
    let named: BTreeSet<&Item> = rows.iter().flat_map(|(_, items)| items).collect();
    let rest: Vec<(At, Vec<Item>)> = diffs.iter().enumerate().filter(|(_, d)| !named.contains(&d.item)).map(|(i, d)| (At::Difference(i), vec![d.item.clone()])).collect();
    rows.extend(rest);
    rows
}

/// The rows of a layout with their records and differences.
fn shown<'a>(layout: &'a [(At, Vec<Item>)], changes: &'a [ObjectChange], diffs: &'a [Difference]) -> Vec<(Row<'a>, &'a [Item])> {
    layout
        .iter()
        .map(|(at, items)| {
            let row = match at {
                At::Object(r) => Row::Object(changes[r.clone()].iter().collect()),
                At::Difference(i) => Row::Difference(&diffs[*i]),
            };
            (row, items.as_slice())
        })
        .collect()
}

/// A row of the pane.
#[derive(Debug, PartialEq)]
pub enum Row<'a> {
    /// The records of one object, one per changed property.
    Object(Vec<&'a ObjectChange>),
    /// A difference no record names.
    Difference(&'a Difference),
}

/// The records of one row: those of one object, of a moved one also its changed properties that follow
/// the move (their tick has to take the page it left over too, or the object would be gone).
pub(crate) fn same_object(a: &ObjectChange, b: &ObjectChange) -> bool {
    (a.kind == b.kind || (a.kind, b.kind) == (Kind::Moved, Kind::Changed)) && (a.object, a.id, &a.name, a.page) == (b.object, b.id, &b.name, b.page)
}

/// The comparison of the job: the change records one kind of object after the other as partial
/// results, then the differences; it stops between them once cancelled.
pub fn compare_job(ctx: &Ctx<Vec<ObjectChange>>, current: &Project, other: &Project) -> Vec<Difference> {
    let n = records::STEPS.len() as f32 + 1.0;
    for (i, label) in records::STEPS.iter().enumerate() {
        if ctx.cancelled() {
            return Vec::new();
        }
        ctx.progress(i as f32 / n, tr(label));
        ctx.partial(records::step(other, current, i));
    }
    if ctx.cancelled() {
        return Vec::new();
    }
    ctx.progress((n - 1.0) / n, tr("Differences"));
    compare::diff(current, other)
}

/// The comparison of the job by the scheme `name` of the current project: the change records one kind of object after the
/// other as partial results, then what it could not pair; it stops between the kinds once cancelled.
fn scheme_job(ctx: &Ctx<Vec<ObjectChange>>, current: &Project, other: &Project, name: &str) -> Result<Found, String> {
    let scheme = matching::scheme(current, name).ok_or_else(|| tr_fmt!("The comparison scheme {} is not there any more", name))?;
    let n = (scheme.kinds.len() + usize::from(scheme.settings)).max(1) as f32;
    let mut i = 0.0;
    let done = matching::matched_by_steps(other, current, &scheme, |label, found| {
        ctx.partial(std::mem::take(found));
        ctx.progress(i / n, tr(label));
        i += 1.0;
        !ctx.cancelled()
    })?;
    ctx.partial(done.changes);
    Ok(Found { ambiguous: done.ambiguous, paired: done.paired, ..Default::default() })
}

/// The id of an object only the source has.
fn deleted_id(c: &ObjectChange) -> Option<u64> {
    c.id.filter(|_| c.kind == Kind::Removed)
}

/// A deletion as shown beside its object; `uncertain`: a part of the history is missing ([`Deletions::incomplete`]).
pub fn deletion_text(d: &Deletion, uncertain: bool) -> String {
    let time = time_text(&d.time);
    let text = if d.author.is_empty() { tr_fmt!("Deleted on {}", time) } else { tr_fmt!("Deleted by {} on {}", d.author, time) };
    if uncertain {
        tr_fmt!("{} (uncertain)", text)
    } else {
        text
    }
}

/// The page of the project a row leads to, by id: that of its object, or the page it is itself. By a scheme an object only
/// the other project has leads nowhere: its ids are of that project, where they can be those of another page here.
pub fn page_of(c: &ObjectChange, by_scheme: bool) -> Option<u64> {
    c.page.or(c.id.filter(|_| c.object == "Page")).filter(|_| !by_scheme || c.kind != Kind::Removed)
}

/// The differences taking `c` over changes: those of its page for an object on a page (of a moved one
/// also its pages in the source, `from` by its id, so that taking it over moves it back), those of the
/// object otherwise, and of a renamed one those of its old name too; only those `present` in `diffs`.
pub fn items_of(c: &ObjectChange, diffs: &[Difference], present: &BTreeSet<&Item>, from: &BTreeMap<u64, Vec<u64>>) -> Vec<Item> {
    let renamed = (c.property == "Device tag").then(|| c.old.clone());
    let by_name = |item: fn(String) -> Item| std::iter::once(c.name.clone()).chain(renamed.clone()).map(item).collect::<Vec<_>>();
    let mut items = match (c.object, c.page, c.id) {
        (_, Some(page), _) => vec![Item::Page(page)],
        ("Page", None, Some(id)) => vec![Item::Page(id)],
        ("Device", ..) => by_name(Item::Device),
        ("Terminal strip", ..) => by_name(Item::Strip),
        ("Plug", ..) => by_name(Item::Plug),
        ("PLC card", ..) => by_name(Item::PlcCard),
        ("Part", ..) => vec![Item::Part(c.name.clone())],
        ("Potential", ..) => vec![Item::Potential(c.name.clone())],
        ("Connection class", ..) => vec![Item::ConnectionClass(c.name.clone())],
        ("Cable", _, Some(id)) => vec![Item::Cable(id)],
        ("Harness", _, Some(id)) => vec![Item::Harness(id)],
        ("Enclosure", _, Some(id)) => vec![Item::Enclosure(id)],
        ("Settings", ..) => diffs.iter().filter(|d| matches!(d.item, Item::Section(_)) && d.name == c.name).map(|d| d.item.clone()).collect(),
        _ => Vec::new(),
    };
    if let (Kind::Moved, Some(id)) = (c.kind, c.id) {
        items.extend(from.get(&id).into_iter().flatten().map(|p| Item::Page(*p)));
    }
    items.retain(|i| present.contains(i));
    items
}

/// The kind of a change record as the pane names it, with its colour and what taking it over does.
pub fn record_kind(k: Kind) -> ChangeKind {
    match k {
        Kind::Added => ChangeKind::Added,
        Kind::Removed => ChangeKind::Removed,
        Kind::Changed | Kind::Moved => ChangeKind::Modified,
    }
}

pub fn record_title(k: Kind) -> &'static str {
    match k {
        Kind::Moved => tr("moved"),
        k => record_kind(k).title(),
    }
}

pub fn kind_color(k: ChangeKind) -> Color32 {
    match k {
        ChangeKind::Added => crate::style::ok(),
        ChangeKind::Removed => crate::style::error(),
        ChangeKind::Modified => crate::style::changed(),
    }
}

/// What taking a difference over does to the current project.
pub fn take_text(k: ChangeKind) -> &'static str {
    match k {
        ChangeKind::Added => tr("only here: taking over removes it"),
        ChangeKind::Removed => tr("only there: taking over adds it"),
        ChangeKind::Modified => tr("different: taking over replaces it"),
    }
}

/// What the pane asks of the app after drawing.
#[derive(Default, Debug, PartialEq)]
pub struct CompareOut {
    /// Message about a checkpoint or a take-over.
    pub notice: Option<String>,
    /// Ask for a project file to compare with.
    pub open_file: bool,
    /// Select the page (index).
    pub jump: Option<usize>,
    /// Reasons a click could not be done.
    pub errors: Vec<String>,
}

/// A click of the pane: one undo step each.
#[derive(Debug, PartialEq)]
pub enum Step {
    /// A checkpoint of the name, the date, the author and the description.
    AddCheckpoint { name: String, date: String, author: String, description: String },
    /// Deletes the checkpoint of the revision index, the name and the date.
    DeleteCheckpoint(usize, String, String),
    /// Takes the items over from the source; the number is the revision of the history the differences were found at.
    TakeOver(u64, Vec<Item>),
}

/// Draws the pane; `user` is the author of a new checkpoint.
#[allow(clippy::too_many_lines)]
pub fn compare_pane(session: &mut Session, st: &mut CompareUi, user: &str, ui: &mut egui::Ui) -> CompareOut {
    st.update(&session.prj, session.history.rev);
    st.follow_deleted(session);
    let mut source = None;
    let mut scheme = None;
    let mut open_file = false;
    let mut steps = Vec::new();
    let mut jump = None;
    ui.scope(|ui| {
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tr("Compare with")).strong());
                let current_name = st.source.as_ref().map(|s| s.0.clone());
                let shown = current_name.clone().unwrap_or_else(|| tr("(choose)").to_string());
                let combo_w = (ui.available_width() - 180.0).clamp(140.0, 260.0);
                egui::ComboBox::from_id_salt("compare_source").selected_text(shown).width(combo_w).show_ui(ui, |ui| {
                    for (i, r) in session.prj.revisions.iter().enumerate() {
                        let label = match (r.is_revision(), r.project.is_default()) {
                            (false, _) => tr_fmt!("Checkpoint {}", r.name),
                            (true, false) => tr_fmt!("Revision {}", r.name),
                            (true, true) => tr_fmt!("Pages of revision {}", r.name),
                        };
                        if ui.selectable_label(current_name.as_deref() == Some(label.as_str()), format!("{label} {}", r.date)).clicked() {
                            source = Some((label, i));
                        }
                    }
                });
                if icons::text_button(ui, Icon::FolderOpen, tr("Project file…")).clicked() {
                    open_file = true;
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tr("Pair objects by")).strong());
                let by_id = tr("ID (states of one project)");
                let shown = st.scheme().map_or_else(|| by_id.to_string(), |s| tr_fmt!("Comparison scheme {}", s));
                let hint = tr("A comparison scheme pairs the objects of projects without a common history by their names and properties. Nothing can be taken over then.");
                egui::ComboBox::from_id_salt("compare_scheme").selected_text(shown).width((ui.available_width() - 20.0).clamp(140.0, 260.0)).show_ui(ui, |ui| {
                    if ui.selectable_label(st.scheme().is_none(), by_id).clicked() {
                        scheme = Some(None);
                    }
                    for s in matching::schemes(&session.prj) {
                        if ui.selectable_label(st.scheme() == Some(s.name.as_str()), tr_fmt!("Comparison scheme {}", s.name)).clicked() {
                            scheme = Some(Some(s.name));
                        }
                    }
                })
                .response
                .on_hover_text(hint);
            });
        });
        openecraft_ui::ui_kit::card(ui, |ui| {
            let checkpoints: Vec<(usize, &openecraft_core::revision::Revision)> = session.prj.revisions.iter().enumerate().filter(|(_, r)| !r.is_revision()).collect();
            egui::CollapsingHeader::new(RichText::new(tr_fmt!("Checkpoints ({})", checkpoints.len())).strong()).id_salt("checkpoints").show(ui, |ui| {
                ui.weak(tr("A checkpoint keeps the whole project (pages, devices, parts, settings) without releasing a revision. Releasing a revision keeps it too."));
                let cp_cols = [
                    Column::new("name", tr("Name")),
                    Column::new("date", tr("Date")),
                    Column::new("author", tr("Author")),
                    Column::new("description", tr("Description")),
                    Column::new("actions", "").fixed(32.0),
                ];
                let mut cp_table = Table::new(ui, "checkpoint_list", &cp_cols).max_height(220.0);
                if cp_table.fit_all_requested() {
                    cp_table.fit_all_content(ui, |col| -> Vec<&str> {
                        match col {
                            0 => checkpoints.iter().take(500).map(|(_, r)| r.name.as_str()).collect(),
                            1 => checkpoints.iter().take(500).map(|(_, r)| r.date.as_str()).collect(),
                            2 => checkpoints.iter().take(500).map(|(_, r)| r.author.as_str()).collect(),
                            3 => checkpoints.iter().take(500).map(|(_, r)| r.description.as_str()).collect(),
                            _ => Vec::new(),
                        }
                    });
                } else if let Some(col) = cp_table.auto_size_column() {
                    match col {
                        0 => cp_table.fit_content(ui, col, checkpoints.iter().map(|(_, r)| r.name.as_str())),
                        1 => cp_table.fit_content(ui, col, checkpoints.iter().map(|(_, r)| r.date.as_str())),
                        2 => cp_table.fit_content(ui, col, checkpoints.iter().map(|(_, r)| r.author.as_str())),
                        3 => cp_table.fit_content(ui, col, checkpoints.iter().map(|(_, r)| r.description.as_str())),
                        _ => {}
                    }
                }
                let mut cp_order: Vec<usize> = (0..checkpoints.len()).collect();
                if let Some(sort) = cp_table.sort() {
                    cp_order.sort_by(|&a, &b| {
                        let cell = |idx: usize| match sort.column {
                            0 => checkpoints[idx].1.name.as_str(),
                            1 => checkpoints[idx].1.date.as_str(),
                            2 => checkpoints[idx].1.author.as_str(),
                            3 => checkpoints[idx].1.description.as_str(),
                            _ => "",
                        };
                        sort.compare(cell(a), cell(b))
                    });
                }
                let cp_wrap = cp_table.wrap();
                cp_table.hold_order(ui, &mut cp_order);
                cp_table.show_wrapped(ui, cp_order.len(), |ui, widths, base_height| {
                    let font = egui::TextStyle::Body.resolve(ui.style());
                    cp_order.iter().map(|&idx| {
                        let r = checkpoints[idx].1;
                        [r.name.as_str(), r.date.as_str(), r.author.as_str(), r.description.as_str()].iter().enumerate().fold(base_height, |h, (c, txt)| {
                            let Some(&w) = widths.get(c) else { return h };
                            h.max(wrapped_cell_height(ui, txt, &font, w))
                        })
                    }).collect()
                }, |_, _| {}, |row_ui, mut row| {
                    let (i, r) = checkpoints[cp_order[row.index()]];
                    let menu = row_menu::begin(row_ui, ("checkpoint", &r.name, &r.date, &r.author, &r.description));
                    let cell_label = |ui: &mut egui::Ui, text: &str| {
                        let label = if cp_wrap { egui::Label::new(text).wrap() } else { egui::Label::new(text).truncate() };
                        ui.add(label).on_hover_text(text);
                    };
                    row.col(|ui| cell_label(ui, &r.name));
                    row.col(|ui| cell_label(ui, &r.date));
                    row.col(|ui| cell_label(ui, &r.author));
                    row.col(|ui| cell_label(ui, &r.description));
                    row.col(|ui| {
                        if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                            steps.push(Step::DeleteCheckpoint(i, r.name.clone(), r.date.clone()));
                        }
                    });
                    menu.end_at(row_ui, &[row.response().rect]);
                });
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut st.checkpoint_name).hint_text(tr("Name")).desired_width(120.0));
                    ui.add(egui::TextEdit::singleline(&mut st.checkpoint_description).hint_text(tr("Description")).desired_width(200.0));
                    if ui.add_enabled(!st.checkpoint_name.trim().is_empty(), egui::Button::new(tr("Create checkpoint"))).clicked() {
                        let (name, description) = (st.checkpoint_name.trim().to_string(), st.checkpoint_description.trim().to_string());
                        steps.push(Step::AddCheckpoint { name, date: openecraft_ui::io::today(), author: user.to_string(), description });
                    }
                });
            });
        });
        ui.add_space(6.0);
        let Some((name, other)) = &st.source else {
            ui.weak(tr("Choose a revision, a checkpoint or a project file to compare the project with."));
            return;
        };
        let name = name.clone();
        if !st.own {
            st.incoming.show(other, &session.prj, session.history.rev, st.runner.as_ref(), ui);
        }
        if let Some(p) = st.progress() {
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::ProgressBar::new(p.fraction).desired_width(160.0).text(p.label));
                if ui.button(tr("Cancel")).clicked() {
                    st.stop();
                }
            });
        } else if let Some(e) = st.stopped().map(str::to_string) {
            ui.horizontal_wrapped(|ui| {
                if e.is_empty() {
                    ui.label(tr("The comparison was stopped."));
                } else {
                    ui.colored_label(crate::style::error(), tr_fmt!("The comparison failed: {}", e));
                }
                if ui.button(tr("Compare again")).clicked() {
                    st.compare_again();
                }
            });
        }
        let current = st.diff_rev == session.history.rev && st.progress().is_none();
        let (by_scheme, incomplete) = (st.scheme.is_some(), st.incomplete());
        if by_scheme && current {
            let paired: Vec<String> = st.paired.iter().map(|(object, n)| format!("{} {n}", tr(object))).collect();
            ui.weak(tr_fmt!("Paired objects: {}", paired.join(", ")));
        }
        if !st.ambiguous.is_empty() {
            openecraft_ui::ui_kit::card(ui, |ui| {
                egui::CollapsingHeader::new(RichText::new(tr_fmt!("Not paired, the matching key is not unique ({})", st.ambiguous.len())).strong()).id_salt("ambiguous").show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("ambiguous_scroll").max_height(160.0).show(ui, |ui| {
                        for g in &st.ambiguous {
                            ui.label(tr_fmt!("{} {}: here {}; there {}", tr(g.object), g.key, g.b.join(", "), g.a.join(", ")));
                        }
                    });
                });
            });
        }
        let unsaved = !st.deleted.asked && st.has_deleted(&session.prj) && folder_of(session).is_some();
        let cleaned = st.cleaned_before();
        st.lay_out();
        let rows = shown(st.layout.as_deref().unwrap_or_default(), &st.changes, &st.diffs);
        if rows.is_empty() {
            if current {
                ui.label(tr_fmt!("No differences to {}.", name));
            }
            return;
        }
        let page_at: BTreeMap<u64, usize> = session.prj.pages.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
        let mut tick: Option<(Vec<Item>, bool)> = None;
        openecraft_ui::ui_kit::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                openecraft_ui::ui_kit::card_header(ui, &tr_fmt!("{} differences to {}", rows.len(), name));
                if incomplete {
                    ui.colored_label(crate::style::error(), tr("The list is not complete."));
                }
                if by_scheme {
                    return;
                }
                ui.add_enabled_ui(current, |ui| {
                    if ui.small_button(tr("All")).clicked() {
                        st.checked = st.diffs.iter().map(|d| d.item.clone()).collect();
                    }
                    if ui.small_button(tr("None")).clicked() {
                        st.checked.clear();
                    }
                    let n = st.checked.len();
                    let take = ui
                        .add_enabled(n > 0, egui::Button::new(tr_fmt!("Take over selected ({})", n)))
                        .on_hover_text(tr("Make the selected elements of this project equal to the compared ones"))
                        .clicked();
                    if take {
                        let items = st.diffs.iter().map(|d| d.item.clone()).filter(|i| st.checked.contains(i)).collect();
                        steps.push(Step::TakeOver(st.diff_rev, items));
                    }
                });
            });
            if let Some(e) = &st.deleted.error {
                ui.colored_label(crate::style::error(), tr_fmt!("The history could not be read: {}", e));
            }
            if st.deleted.job.is_some() {
                ui.weak(tr("Reading the history"));
            } else if unsaved {
                ui.weak(tr("Who deleted an object is shown once the changes are saved"));
            }
            if st.deleted.told.incomplete {
                ui.colored_label(crate::style::warning(), tr("A part of the history is damaged or cannot be read, so who deleted an object is uncertain"));
            }
            if let Some(day) = &cleaned {
                ui.weak(tr_fmt!("The changes before {} were dropped by a clean-up of the history", day));
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (i, (row, items)) in rows.iter().enumerate() {
                    let menu = row_menu::begin(ui, ("difference", row_menu::content(row)));
                    let (kind, object, name, page, title) = match row {
                        Row::Object(records) => {
                            let c = records[0];
                            (record_kind(c.kind), tr(c.object), c.name.as_str(), page_of(c, by_scheme), record_title(c.kind))
                        }
                        Row::Difference(d) => (d.kind, d.item.kind_title(), d.name.as_str(), None, d.kind.title()),
                    };
                    let deletion = match row {
                        Row::Object(records) => deleted_id(records[0]).and_then(|id| st.deleted.told.found.get(&id)),
                        Row::Difference(_) => None,
                    };
                    let found = matches!((row, &st.show), (Row::Object(records), Some((object, id, name))) if (records[0].object, records[0].id, &records[0].name) == (object, *id, name));
                    let line = ui.horizontal(|ui| {
                        if !by_scheme {
                            let mut on = !items.is_empty() && items.iter().all(|i| st.checked.contains(i));
                            let enabled = current && !items.is_empty();
                            if ui.add_enabled(enabled, egui::Checkbox::without_text(&mut on)).on_hover_text(take_text(kind)).changed() {
                                tick = Some((items.to_vec(), on));
                            }
                        }
                        ui.label(RichText::new(title).color(kind_color(kind)));
                        ui.label(RichText::new(object).weak());
                        match page.and_then(|id| page_at.get(&id).copied()) {
                            Some(pi) => {
                                if ui.link(name).offered(tr("Show")).clicked() {
                                    jump = Some(pi);
                                }
                            }
                            None => {
                                ui.label(name);
                            }
                        }
                        if let Some(d) = deletion {
                            ui.weak(deletion_text(d, st.deleted.told.incomplete)).on_hover_text(&d.command);
                        }
                    });
                    let lines: Vec<String> = match row {
                        Row::Object(records) => records.iter().filter(|c| !c.property.is_empty()).map(|c| format!("{}: {} -> {}", openecraft_i18n::translation(&c.property, openecraft_i18n::lang()).unwrap_or(&c.property), c.old, c.new)).collect(),
                        Row::Difference(d) => d.details.clone(),
                    };
                    if found {
                        line.response.scroll_to_me(Some(egui::Align::Center));
                        st.show = None;
                    }
                    if !lines.is_empty() {
                        egui::CollapsingHeader::new(tr_fmt!("{} details", lines.len())).id_salt(("diff", i)).open(found.then_some(true)).show(ui, |ui| {
                            for t in &lines {
                                ui.label(t);
                            }
                        });
                    }
                    menu.end(ui);
                }
            });
        });
        if let Some((items, on)) = tick {
            for i in items {
                if on {
                    st.checked.insert(i);
                } else {
                    st.checked.remove(&i);
                }
            }
        }
    });
    if let Some((name, i)) = source {
        // The project the revision keeps, otherwise its pages in the project of now.
        let prj = compare::at_revision(&session.prj, i).map(|p| (*p).clone()).unwrap_or_default();
        st.set_state(name, prj);
    }
    if let Some(name) = scheme {
        st.set_scheme(name);
    }
    let mut out = CompareOut { open_file, jump, ..Default::default() };
    for step in steps {
        match compare_step(session, st, step) {
            Ok(notice) => out.notice = notice.or(out.notice),
            Err(error) => out.errors.push(error),
        }
    }
    out
}

/// Runs the click `step` as one undo step (`add_checkpoint`, `delete_checkpoint`,
/// `take_over_differences`); gives the message of a checkpoint created or of a take-over. A step whose row changed
/// meanwhile is refused with the reason and changes nothing; the pane keeps its fields and ticks then.
pub fn compare_step(session: &mut Session, st: &mut CompareUi, step: Step) -> Result<Option<String>, String> {
    match step {
        Step::AddCheckpoint { name, date, author, description } => {
            edit_copy(session, "add_checkpoint", |prj| openecraft_core::revision::add_checkpoint(prj, &name, &date, &author, &description))?;
            st.checkpoint_name.clear();
            st.checkpoint_description.clear();
            Ok(Some(tr_fmt!("Checkpoint {} created", name.trim())))
        }
        Step::DeleteCheckpoint(i, name, date) => edit_copy(session, "delete_checkpoint", |prj| {
            if !prj.revisions.get(i).is_some_and(|r| !r.is_revision() && r.name == name && r.date == date) {
                return Err(tr("The checkpoints changed meanwhile").to_string());
            }
            openecraft_core::revision::discard(prj, i);
            Ok(())
        })
        .map(|()| None),
        Step::TakeOver(rev, items) => {
            let Some((_, other)) = &st.source else { return Err(tr("The differences changed meanwhile").to_string()) };
            if st.scheme.is_some() || rev != st.diff_rev || st.diff_rev != session.history.rev || !items.iter().all(|i| st.diffs.iter().any(|d| d.item == *i)) {
                return Err(tr("The differences changed meanwhile").to_string());
            }
            let mut msg = String::new();
            edit_copy(session, "take_over_differences", |prj| {
                msg = compare::take_all(prj, other, &items);
                Ok(())
            })?;
            st.checked.clear();
            session.page = session.page.min(session.prj.pages.len().saturating_sub(1));
            Ok(Some(msg))
        }
    }
}
