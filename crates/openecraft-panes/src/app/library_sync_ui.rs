//! Synchronize library… (roadmap 3.13 PR 5): the library items of the project synchronized
//! from another project folder or library folder by the rule of `openecraft_core::store::library_sync`.
//! The dialog shows every item that is not the same on both sides with its case and both dates
//! and a choice per item: the items newer in the source and the new ones are chosen, an item
//! changed on both sides starts at the side with the newer date, the others are kept until
//! chosen. The take is one undo step; the save that writes it records the sync in the history
//! of the folder. The choices ([`SyncDialog`]) are kept apart from the drawing. Desktop only:
//! the browser has no folders yet. A row shows the fields the source changes in the item
//! (roadmap 3.5 PR 2: the updates of a company's master library are offered with a diff). A
//! master the project follows ([`take_followed`], roadmap 3.8) has its newer items taken before the dialog shows the rest.
//! A dialog is of one standard of the project (roadmap 3.6 PR 4), General or another, each with its own master.
//! *Send back…* shows the other way in its place (`library_send_ui`).

use super::library_items_ui::time_text;
use super::library_send_ui::{library_send_body, SendAction, SendDialog};
use crate::session::Session;
use openecraft_api::builtin::standards;
use openecraft_core::fsys::Fs;
use openecraft_core::model::standards::GENERAL;
use openecraft_core::model::Project;
use openecraft_core::store::history::Synced;
use openecraft_core::store::layout;
use openecraft_core::store::library_send::{self, Sent};
use openecraft_core::store::library_sync::{self, Case, Field, Moved, Row, Side, SyncPlan};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::table::{Column, Table, wrapped_cell_height};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

/// What was read of the folder of a sync, before it is compared with a project: it needs none, so that a job can read it
/// beside the window from a share that is slow or does not answer.
pub struct Source {
    fs: Fs,
    folder: PathBuf,
    side: Side,
}

impl Source {
    /// The items of `standard` in `source` (a folder or a file in it).
    pub fn read(fs: Fs, source: &Path, standard: &str) -> Result<Source, String> {
        Source::read_until(fs, source, standard, &|| false)
    }

    /// [`Source::read`], which ends before the next file once `cancelled` says so, with an error nobody is told.
    pub fn read_until(fs: Fs, source: &Path, standard: &str, cancelled: &dyn Fn() -> bool) -> Result<Source, String> {
        let (folder, side) = library_sync::source_side(&*fs, source, standard, cancelled)?;
        Ok(Source { fs, folder, side })
    }

    /// The same as the target of a send from the project in the folder `own`, which it cannot be itself.
    pub fn read_target(fs: Fs, own: Option<&Path>, target: &Path, standard: &str, cancelled: &dyn Fn() -> bool) -> Result<Source, String> {
        let (folder, side) = library_send::target_side(&*fs, own, target, standard, cancelled)?;
        Ok(Source { fs, folder, side })
    }

    pub(super) fn into_parts(self) -> (Fs, PathBuf, Side) {
        (self.fs, self.folder, self.side)
    }
}

/// The plan of a sync and what the user chose.
pub struct SyncDialog {
    fs: Fs,
    /// The project folder of the project; none: not in one (no history).
    folder: Option<PathBuf>,
    /// The folder synchronized from.
    pub source: PathBuf,
    pub plan: SyncPlan,
    ours: Side,
    theirs: Side,
    /// Whether the row of each name ([`Row::name`]) is taken (for a row removed in the source: removed).
    chosen: BTreeMap<String, bool>,
    /// The writes of the project the plan was made for.
    made: (u64, u64),
    /// The take updates the placements of the 3D macros it changes too.
    pub update_placements: bool,
    /// The row whose diff is shown, with its fields ([`library_sync::item_diff`]; none: not at hand).
    pub shown: Option<(String, Option<Vec<Field>>)>,
    /// Its items are taken without asking ([`take_followed`]).
    unasked: bool,
    /// The user was told that it waits: it is shown even with nothing left to take.
    promised: bool,
    /// The project changed after the folder was read, although the plan was made again since: others may have changed the
    /// folder too, so that nothing is taken before it is read again.
    old: bool,
}

impl SyncDialog {
    /// The plan of a sync of the items of `standard` of the session's project from `source` (a folder or a file in it).
    /// What the journal holds is folded into the folder first: the dates of the project's items
    /// are those of its history. The editor waits for the files before (`App::after_files`), as for all here that folds.
    pub fn read(fs: Fs, session: &mut Session, source: &Path, standard: &str) -> Result<SyncDialog, String> {
        SyncDialog::of(Source::read(fs, source, standard)?, session)
    }

    /// [`SyncDialog::read`] from a source read already.
    pub fn of(source: Source, session: &mut Session) -> Result<SyncDialog, String> {
        session.fold_settled();
        let folder = folder_of(session);
        let ours = library_sync::our_side(&*source.fs, &session.prj, folder.as_deref(), source.side.standard())?;
        Ok(SyncDialog::planned(source.fs, folder, source.folder, ours, source.side, session))
    }

    /// The dialog of the sides `ours` and `theirs` of a sync of the session's project, the rows
    /// the rule proposes chosen.
    fn planned(fs: Fs, folder: Option<PathBuf>, source: PathBuf, ours: Side, theirs: Side, session: &Session) -> SyncDialog {
        let mut plan = library_sync::plan(&ours, &theirs);
        library_sync::ask_for_used(&session.prj, &ours, &theirs, &mut plan, &standards::moved);
        let chosen = plan.rows.iter().filter(|r| r.case.takeable()).map(|r| (r.name(), proposed(r))).collect();
        let mut dialog = SyncDialog { fs, folder, source, plan, ours, theirs, chosen, made: writes(session), update_placements: true, shown: None, unasked: false, promised: false, old: false };
        let first = dialog.rows().find(|r| r.case == Case::SourceNewer).map(Row::name);
        dialog.show(first.as_deref());
        dialog
    }

    /// The plan made again for the session's project as it is now, with the source as it was
    /// read: a master on a slow share is not read a second time.
    pub fn replan(self, session: &mut Session) -> Result<SyncDialog, String> {
        SyncDialog::of(Source { fs: self.fs, folder: self.source, side: self.theirs }, session)
    }

    /// [`SyncDialog::replan`] for a dialog the user may have worked in: what the user chose stays, for the rows that are as
    /// they were. The others start as the plan proposes them now. One that was stale stays so ([`SyncDialog::is_stale`]): its
    /// folder was not read again.
    fn replan_kept(self, session: &mut Session) -> Result<SyncDialog, String> {
        let row = |r: &Row| (r.name(), r.project_hash.clone(), r.source_hash.clone(), r.uncertain.is_some());
        let own = self.plan.rows.iter().filter(|r| r.case.takeable() && self.is_chosen(r) != proposed(r));
        let own: Vec<_> = own.map(|r| (row(r), self.is_chosen(r))).collect();
        let (update_placements, promised, old) = (self.update_placements, self.promised, self.is_stale(session));
        let mut next = self.replan(session)?;
        (next.update_placements, next.promised, next.old) = (update_placements, promised, old);
        let now: BTreeSet<_> = next.plan.rows.iter().map(row).collect();
        for (r, take) in own.iter().filter(|(r, _)| now.contains(r)) {
            next.choose(&r.0, *take);
        }
        Ok(next)
    }

    /// The standard whose items are synchronized.
    pub fn standard(&self) -> &str {
        self.theirs.standard()
    }

    pub(super) fn fs(&self) -> &Fs {
        &self.fs
    }

    /// Shows the diff of the row of the name `name` (none: no diff).
    pub fn show(&mut self, name: Option<&str>) {
        let row = name.and_then(|n| self.plan.rows.iter().find(|r| r.name() == n));
        self.shown = row.map(|r| (r.name(), library_sync::item_diff(&self.ours, &self.theirs, r)));
    }

    /// What cannot be read of the project's history: nothing is proposed or followed until it can.
    pub fn gaps(&self) -> Vec<String> {
        self.ours.history.check(&[])
    }

    /// Whether the rows hold one newer in the source.
    pub fn has_newer(&self) -> bool {
        self.rows().any(|r| r.case == Case::SourceNewer)
    }

    /// The rows shown: every item that is not the same on both sides.
    pub fn rows(&self) -> impl Iterator<Item = &Row> {
        self.plan.rows.iter().filter(|r| r.case != Case::Same)
    }

    /// The number of items that are the same on both sides.
    pub fn same(&self) -> usize {
        self.plan.rows.iter().filter(|r| r.case == Case::Same).count()
    }

    /// Whether `row` is taken (removed for a row removed in the source).
    pub fn is_chosen(&self, row: &Row) -> bool {
        self.chosen.get(&row.name()).copied().unwrap_or(false)
    }

    /// Takes (or keeps) the row of the name `name`.
    pub fn choose(&mut self, name: &str, take: bool) {
        if let Some(c) = self.chosen.get_mut(name) {
            *c = take;
        }
    }

    /// The choices back at what the dialog proposed.
    pub fn reset(&mut self) {
        for r in self.plan.rows.iter().filter(|r| r.case.takeable()) {
            self.chosen.insert(r.name(), proposed(r));
        }
    }

    /// The number of rows chosen.
    pub fn taken(&self) -> usize {
        self.chosen.values().filter(|c| **c).count()
    }

    /// The project with the chosen rows taken and the notes for the save that writes it; none:
    /// nothing chosen.
    pub fn take(&self, prj: &Project) -> Result<Option<(Project, Vec<Synced>)>, String> {
        let mut taken = library_sync::apply(prj, &self.ours, &self.theirs, &self.plan, |r| self.is_chosen(r))?;
        if let Some((next, _)) = taken.as_mut().filter(|_| self.standard() != GENERAL) {
            // Refused when an item a page uses would be gone, and symbols placed again, as the commands of the standards do.
            standards::sync_changes(prj, next)?;
        }
        if let (Some((next, _)), true) = (&mut taken, self.update_placements) {
            openecraft_api::builtin::library::panel_macro_placements(prj, next, true);
        }
        Ok(taken)
    }

    /// Whether the project changed since the folder was read: [`SyncDialog::apply`] takes nothing then.
    pub fn is_stale(&self, session: &Session) -> bool {
        self.old || writes(session) != self.made || folder_of(session) != self.folder
    }

    /// The plan made again from the folder read again, keeping the choices of the rows that are as they were.
    pub fn plan_again(&mut self, source: Source, session: &mut Session) -> Result<(), String> {
        let next = SyncDialog::of(source, session)?;
        let before = std::mem::replace(self, next);
        self.update_placements = before.update_placements;
        // Made for these states: one that is another by now starts as the plan proposes it.
        let states = |r: &Row| (r.name(), r.project_hash.clone(), r.source_hash.clone(), r.uncertain.is_some());
        let now: BTreeSet<_> = self.plan.rows.iter().map(states).collect();
        for name in before.plan.rows.iter().filter(|r| now.contains(&states(r))).map(Row::name) {
            if let Some(c) = before.chosen.get(&name) {
                self.choose(&name, *c);
            }
        }
        Ok(())
    }

    /// Takes the chosen rows into the session's project as one undo step `sync_library`, the
    /// notes left on its writer for the save; gives the number of items taken. When the project
    /// changed since the plan was made, the folder is read and the plan made again ([`SyncDialog::plan_again`]), and
    /// nothing is taken. The editor looks first ([`SyncDialog::is_stale`]) and has the folder read beside the window.
    pub fn apply(&mut self, session: &mut Session) -> Result<usize, String> {
        if self.is_stale(session) {
            let source = Source::read(self.fs.clone(), &self.source, self.standard())?;
            self.plan_again(source, session)?;
            return Err(super::stale_list().to_string());
        }
        let Some((next, notes)) = self.take(&session.prj)? else { return Ok(0) };
        let n = notes.len();
        // The notes before the take: the editor writes its folder with the edit. Not in a folder:
        // no history, and no notes left for a later save (Save as a folder).
        let in_folder = self.folder.is_some();
        if in_folder {
            session.note_sync(notes);
        }
        let command = openecraft_api::builtin::library::SYNC.name;
        let taken = if self.unasked {
            // Nobody chose these items: not a person's step (`signoff::Way::Files`).
            let ops = openecraft_core::engine::diff(&session.prj, &next).into_iter().map(openecraft_core::engine::Op::Typed).collect();
            session.edit_ops(openecraft_core::engine::Origin::Import, command, ops).map_err(|e| e.to_string())
        } else {
            super::edit_copy(session, command, |prj| {
                *prj = next;
                Ok(())
            })
        };
        if let Err(e) = taken {
            if in_folder {
                session.note_sync(Vec::new());
            }
            return Err(e);
        }
        // Folded now, so that the sync's notes are written with its take: beside the window.
        session.fold_soon();
        Ok(n)
    }
}

/// The follow mode *apply* of a master library (roadmap 3.8): the rows of a sync of the session's
/// project from `source` that are [`Row::followed`] taken without asking, as one undo step; gives
/// the number taken and the plan. After a take that is made again ([`SyncDialog::replan`]) once the files have it.
pub fn take_followed(source: Source, session: &mut Session) -> Result<(usize, SyncDialog), String> {
    let mut d = SyncDialog::of(source, session)?;
    for r in &d.plan.rows {
        if let Some(c) = d.chosen.get_mut(&r.name()) {
            *c = r.followed();
        }
    }
    d.unasked = true;
    let n = d.apply(session)?;
    d.unasked = false;
    if n == 0 {
        d.reset();
    }
    Ok((n, d))
}

/// A row is first chosen when the rule takes it by default or, changed on both sides, when the source's date is newer; one
/// that would give a page another item (`Row::moves`) only by the user.
fn proposed(r: &Row) -> bool {
    r.moves.is_none() && (r.by_default || (r.case.decided() && r.proposed == Some("source") && r.held_by.is_none()))
}

pub(super) fn writes(session: &Session) -> (u64, u64) {
    (session.prj.writes(), session.prj.generation())
}

/// The project folder of the session's project; none when it is not in one.
pub fn folder_of(session: &Session) -> Option<PathBuf> {
    let manifest = session.file_name.as_deref().map(Path::new).filter(|f| layout::is_manifest(f))?;
    manifest.parent().map(Path::to_path_buf)
}

/// The case of a row as shown.
pub fn case_text(case: Case) -> &'static str {
    match case {
        Case::Same => tr("Same on both sides"),
        Case::SourceNewer => tr("Newer in the source"),
        Case::OlderInSource => tr("Older in the source"),
        Case::BothChanged => tr("Changed on both sides"),
        Case::NoHistory => tr("Changed on both sides, no history"),
        Case::RemovedInProject => tr("Removed in the project"),
        Case::New => tr("New in the source"),
        Case::RemovedInSource => tr("Removed in the source"),
        Case::Pinned => tr("Pinned at the project's revision"),
    }
}

/// What a choice of a row does, for its hover text.
pub fn choice_text(row: &Row) -> String {
    if let Some(warning) = row.warning() {
        return warning;
    }
    match row.case {
        Case::RemovedInSource => tr("Chosen: the item is removed from the project, as in the source").to_string(),
        Case::Pinned => tr("The project keeps its revision of this item: unpin it to take the source's").to_string(),
        _ => match &row.held_by {
            Some(id) => tr_fmt!("Chosen: the source's item replaces the project's; another item of the project has its key ({}) and must be taken or removed too", id),
            None => tr("Chosen: the source's item replaces the project's (or is added)").to_string(),
        },
    }
}

/// The side the dialog proposes for a row changed on both sides, as shown.
pub fn proposal_text(row: &Row) -> String {
    if let Some(moved) = &row.moves {
        return moves_text(moved);
    }
    if row.uncertain.is_some() {
        return tr("Project (stays unless chosen)").to_string();
    }
    match row.proposed {
        Some("source") => tr("Source (newer)").to_string(),
        Some(_) => tr("Project (newer)").to_string(),
        None => String::new(),
    }
}

/// What a row that is not taken by default changes in the project: where it finds an item, and who uses it.
pub fn moves_text(moved: &Moved) -> String {
    let standard = |s: &Option<String>| s.clone().unwrap_or_else(|| tr("built-in").to_string());
    let (from, to) = (standard(&moved.from), standard(&moved.to));
    if moved.used_by.is_empty() {
        return tr_fmt!("Would come from {} instead of {} in the whole project", to, from);
    }
    let mut users = moved.used_by.iter().take(10).map(String::as_str).collect::<Vec<_>>().join(", ");
    if moved.used_by.len() > 10 {
        users.push_str(", …");
    }
    tr_fmt!("Would come from {} instead of {} on {}", to, from, users)
}

/// The dialog's state in the editor.
#[derive(Default)]
pub struct LibrarySyncUi {
    /// The open project the dialogs are of.
    pub project: u32,
    pub dialog: Option<SyncDialog>,
    /// The dialogs of further standards, shown one after the other.
    pub waiting: VecDeque<SyncDialog>,
    /// Why the last take or reading failed.
    pub error: Option<String>,
    /// The items sent the other way, shown in the place of [`LibrarySyncUi::dialog`].
    pub send: Option<SendDialog>,
    /// What [`MasterTrust::asking`] holds for the project, while the dialogs of another one are shown.
    pub asking: Vec<(String, String)>,
}

impl LibrarySyncUi {
    /// Shows `dialog`, in the place of one of the same standard. While one of another standard is shown, which the user may
    /// be working in, it waits until that is closed; gives whether it is shown now.
    pub fn show(&mut self, mut dialog: SyncDialog) -> bool {
        if self.dialog.as_ref().is_some_and(|d| d.standard() != dialog.standard()) {
            dialog.promised = true;
            match self.waiting.iter_mut().find(|d| d.standard() == dialog.standard()) {
                Some(before) => *before = dialog,
                None => self.waiting.push_back(dialog),
            }
            return false;
        }
        self.waiting.retain(|d| d.standard() != dialog.standard());
        (self.dialog, self.error, self.send) = (Some(dialog), None, None);
        true
    }

    /// Shows what the project can send to the folder the dialog compares with.
    pub fn open_send(&mut self, session: &mut Session) {
        let Some(dialog) = &self.dialog else { return };
        let send = SendDialog::read(dialog, session);
        self.show_send(send);
    }

    /// [`LibrarySyncUi::open_send`] with that folder read already ([`Source::read_target`]).
    pub fn open_send_to(&mut self, target: Result<Source, String>, session: &mut Session) {
        self.show_send(target.and_then(|target| SendDialog::of(target, session)));
    }

    fn show_send(&mut self, send: Result<SendDialog, String>) {
        match send {
            Ok(send) => (self.send, self.error) = (Some(send), None),
            Err(e) => self.error = Some(e),
        }
    }

    /// Sends the chosen items and shows the sync again, compared anew with the folder; gives what was sent.
    pub fn send(&mut self, session: &mut Session) -> Option<Sent> {
        let sent = match self.send.as_ref()?.send(session) {
            Ok(sent) => sent,
            Err(e) => {
                // The plan as it is now, with what went wrong.
                self.open_send(session);
                self.error = Some(e);
                return None;
            }
        };
        self.send = None;
        if let Some(d) = &self.dialog {
            match SyncDialog::read(d.fs.clone(), session, &d.source, d.standard()) {
                Ok(dialog) => (self.dialog, self.error) = (Some(dialog), None),
                Err(e) => self.error = Some(e),
            }
        }
        Some(sent)
    }

    /// The folder of the dialog was read again, as its plan was stale: shows the new one, and says so when the user had
    /// `clicked` Synchronize. When it could not be read the dialog stays stale.
    pub fn show_again(&mut self, source: Result<Source, String>, clicked: bool, session: &mut Session) {
        let Some(dialog) = &mut self.dialog else { return };
        let made = source.and_then(|source| dialog.plan_again(source, session));
        self.error = made.err().or_else(|| clicked.then(|| super::stale_list().to_string()));
    }

    /// Closes the dialog and shows the next one that waits, made again for the project as it is now with the choices the
    /// user made in it; one with nothing left to take is passed over, unless the user was told that it comes. When the project
    /// changed while it waited it is stale: the editor has its folder read again at once.
    pub fn next(&mut self, session: &mut Session) {
        (self.dialog, self.error, self.send) = (None, None, None);
        while let Some(dialog) = self.waiting.pop_front() {
            match dialog.replan_kept(session) {
                Ok(dialog) if dialog.promised || dialog.rows().any(|r| r.case.takeable()) => {
                    self.dialog = Some(dialog);
                    return;
                }
                Ok(_) => {}
                Err(e) => self.error = Some(e),
            }
        }
    }
}

/// The key of the app settings with the master libraries this user trusts ([`MasterTrust::trusted`]).
pub const TRUSTED_KEY: &str = "trusted_library_masters";

/// Which master libraries the editor reads on its own when a project opens. A project from
/// someone else can name any folder, a UNC path to a foreign host too, where Windows would
/// sign in; so only a folder this user trusted on this computer is read without asking. The
/// trust is in the app settings, never in the project.
#[derive(Default)]
pub struct MasterTrust {
    /// The master folders trusted, exactly as the projects name them.
    pub trusted: BTreeSet<String>,
    /// The standards whose master folder is not trusted yet, with the folder: each waits for the user's Check.
    pub asking: Vec<(String, String)>,
}

impl MasterTrust {
    /// The master folder `master` of the standard `standard` of a project to read now: a trusted one; an untrusted one is
    /// not read but asked for ([`MasterTrust::asking`]).
    pub fn may_read(&mut self, standard: &str, master: Option<&str>) -> Option<String> {
        let master = master?;
        if self.trusted.contains(master) {
            return Some(master.to_string());
        }
        self.asking.retain(|(s, _)| s != standard);
        self.asking.push((standard.to_string(), master.to_string()));
        None
    }

    /// The user chose the master folder `folder` (Check, or `set_library_master` in this editor):
    /// it is read from now on.
    pub fn trust(&mut self, folder: &str) {
        let folder = folder.trim();
        if folder.is_empty() {
            return;
        }
        self.asking.retain(|(_, asked)| asked != folder);
        self.trusted.insert(folder.to_string());
    }
}

/// What a click in the dialog asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Apply,
    Close,
    /// Another source folder.
    Choose,
    /// What the project can send to the source ([`LibrarySyncUi::open_send`]).
    OpenSend,
    /// The chosen items sent ([`LibrarySyncUi::send`]).
    Send,
}

/// The body of the dialog.
#[allow(clippy::too_many_lines)]
pub fn library_sync_body(st: &mut LibrarySyncUi, ui: &mut egui::Ui) -> Option<Action> {
    let mut action = None;
    if let Some(send) = st.send.as_mut() {
        match library_send_body(send, st.error.as_deref(), ui) {
            Some(SendAction::Send) => action = Some(Action::Send),
            Some(SendAction::Back) => (st.send, st.error) = (None, None),
            None => {}
        }
        return action;
    }
    let Some(d) = st.dialog.as_mut() else { return Some(Action::Close) };
    ui.label(tr_fmt!("Source: {}", d.source.display()));
    if d.standard() != GENERAL {
        ui.label(tr_fmt!("Standard: {}", d.standard()));
    }
    if d.folder.is_none() {
        ui.weak(tr("The project is not in a project folder: its items have no history, and the sync records none."));
    }
    let gaps = d.gaps();
    if !gaps.is_empty() {
        ui.colored_label(ui.visuals().warn_fg_color, tr_fmt!("Nothing is ticked or followed until the history of the project can be read whole again: {}", gaps.join("; ")));
    }
    if let Some(e) = &st.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    ui.weak(tr_fmt!("{} library items are the same on both sides.", d.same()));
    if d.rows().any(|r| r.case == Case::NoHistory) {
        ui.colored_label(ui.visuals().warn_fg_color, tr("Items changed on both sides without a history are dated by their files: check the proposal."));
    }
    ui.separator();
    let rows: Vec<Row> = d.rows().cloned().collect();
    if rows.is_empty() {
        ui.label(tr("Nothing to synchronize: the library of the project is up to date."));
    } else {
        let height = (if d.shown.is_some() { (ui.available_height() - 40.0) * 0.5 } else { ui.available_height() - 40.0 }).max(100.0);
        let cols = [
            Column::new("take", tr("Take")).fixed(48.0),
            Column::new("kind", tr("Kind")),
            Column::new("key", tr("Key")),
            Column::new("case", tr("Case")),
            Column::new("project", tr("Project")),
            Column::new("source", tr("Source")),
            Column::new("proposed", tr("Proposed")),
        ];
        let mut table = Table::new(ui, "library_sync_grid", &cols).max_height(height);
        let proj_times: Vec<String> = rows.iter().map(|r| r.project_changed.as_deref().map(time_text).unwrap_or_default()).collect();
        let src_times: Vec<String> = rows.iter().map(|r| r.source_changed.as_deref().map(time_text).unwrap_or_default()).collect();
        let proposals: Vec<String> = rows.iter().map(proposal_text).collect();
        if table.fit_all_requested() {
            table.fit_all_content(ui, |col| -> Vec<&str> {
                match col {
                    1 => rows.iter().take(500).map(|r| r.kind.as_str()).collect(),
                    2 => rows.iter().take(500).map(|r| r.key.as_str()).collect(),
                    3 => rows.iter().take(500).map(|r| case_text(r.case)).collect(),
                    4 => proj_times.iter().take(500).map(String::as_str).collect(),
                    5 => src_times.iter().take(500).map(String::as_str).collect(),
                    6 => proposals.iter().take(500).map(String::as_str).collect(),
                    _ => Vec::new(),
                }
            });
        } else if let Some(col) = table.auto_size_column() {
            match col {
                1 => table.fit_content(ui, col, rows.iter().map(|r| r.kind.as_str())),
                2 => table.fit_content(ui, col, rows.iter().map(|r| r.key.as_str())),
                3 => table.fit_content(ui, col, rows.iter().map(|r| case_text(r.case))),
                4 => table.fit_content(ui, col, proj_times.iter().map(String::as_str)),
                5 => table.fit_content(ui, col, src_times.iter().map(String::as_str)),
                6 => table.fit_content(ui, col, proposals.iter().map(String::as_str)),
                _ => {}
            }
        }
        let mut order: Vec<usize> = (0..rows.len()).collect();
        if let Some(sort) = table.sort() {
            order.sort_by(|&a, &b| {
                let cell = |i: usize| match sort.column {
                    1 => rows[i].kind.as_str(),
                    2 => rows[i].key.as_str(),
                    3 => case_text(rows[i].case),
                    4 => proj_times[i].as_str(),
                    5 => src_times[i].as_str(),
                    6 => proposals[i].as_str(),
                    _ => "",
                };
                sort.compare(cell(a), cell(b))
            });
        }
        let wrap = table.wrap();
        table.hold_order(ui, &mut order);
        table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            order.iter().map(|&i| {
                let r = &rows[i];
                [(1, r.kind.as_str()), (2, r.key.as_str()), (3, case_text(r.case)), (4, proj_times[i].as_str()), (5, src_times[i].as_str()), (6, proposals[i].as_str())]
                    .into_iter()
                    .fold(base_height, |h, (c, txt)| {
                        let Some(&w) = widths.get(c) else { return h };
                        h.max(wrapped_cell_height(ui, txt, &font, w))
                    })
            }).collect()
        }, |_, _| {}, |_, mut row| {
            let i = order[row.index()];
            let r = &rows[i];
            let cell_label = |ui: &mut egui::Ui, txt: &str| {
                let label = if wrap { egui::Label::new(txt).wrap() } else { egui::Label::new(txt).truncate() };
                ui.add(label).on_hover_text(txt);
            };
            row.col(|ui| {
                let mut take = d.is_chosen(r);
                if ui.add_enabled(r.case.takeable(), egui::Checkbox::without_text(&mut take)).on_hover_text(choice_text(r)).on_disabled_hover_text(choice_text(r)).changed() {
                    d.choose(&r.name(), take);
                }
            });
            row.col(|ui| cell_label(ui, &r.kind));
            row.col(|ui| {
                if wrap {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                }
                let selected = d.shown.as_ref().is_some_and(|(n, _)| *n == r.name());
                let key = ui.selectable_label(selected, &r.key).on_hover_text(tr("Shows the fields the source changes in the item"));
                if key.clicked() {
                    d.show(Some(&r.name()));
                }
                if let Some(old) = &r.project_key {
                    key.on_hover_text(tr_fmt!("Named {} in the project", old));
                }
            });
            row.col(|ui| {
                let txt = case_text(r.case);
                if r.case.taken_by_default() && r.moves.is_none() {
                    cell_label(ui, txt);
                } else {
                    let rt = egui::RichText::new(txt).color(ui.visuals().warn_fg_color);
                    let label = if wrap { egui::Label::new(rt).wrap() } else { egui::Label::new(rt).truncate() };
                    ui.add(label).on_hover_text(txt);
                }
            });
            row.col(|ui| cell_label(ui, &proj_times[i]));
            row.col(|ui| cell_label(ui, &src_times[i]));
            row.col(|ui| cell_label(ui, &proposals[i]));
        });
    }
    if let Some((name, fields)) = &d.shown {
        ui.separator();
        diff_body(ui, name, fields.as_deref(), [tr("Project"), tr("Source")]);
    }
    ui.separator();
    ui.horizontal(|ui| {
        let n = d.taken();
        if ui.add_enabled(n > 0, egui::Button::new(tr("Synchronize"))).clicked() {
            action = Some(Action::Apply);
        }
        ui.weak(tr_fmt!("{} of {} items chosen", n, d.rows().count()));
        ui.checkbox(&mut d.update_placements, tr("Update placed 3D macros")).on_hover_text(tr("The assemblies inserted from a 3D macro the sync changes take its new items, in the same undo step"));
        if ui.button(tr("Proposal")).on_hover_text(tr("Sets every choice back to what the sync proposes")).clicked() {
            d.reset();
        }
        if ui.button(tr("Other folder…")).clicked() {
            action = Some(Action::Choose);
        }
        if ui.button(tr("Send back…")).on_hover_text(tr("Shows the items of the project that are newer than in this folder, to send them there")).clicked() {
            action = Some(Action::OpenSend);
        }
        if ui.button(tr("Cancel")).clicked() {
            action = Some(Action::Close);
        }
    });
    action
}

/// The fields a take or a send changes in the item of the row `name`, the value before beside the one after under the
/// names `sides`.
pub(super) fn diff_body(ui: &mut egui::Ui, name: &str, fields: Option<&[Field]>, sides: [&str; 2]) {
    let Some(fields) = fields else {
        ui.weak(tr_fmt!("{}: the fields of this item cannot be compared, its kind keeps it in a record of the project", name));
        return;
    };
    if fields.is_empty() {
        ui.weak(tr_fmt!("{}: no field differs", name));
        return;
    }
    ui.strong(tr_fmt!("{}: {} fields differ", name, fields.len()));
    diff_grid_with_height(ui, fields, sides, (ui.available_height() - 40.0).max(100.0));
}

/// The value of each field before beside the one after, under the names `sides`, for a tooltip: it does not scroll, so
/// every row is drawn and a long value is cut.
pub fn diff_grid(ui: &mut egui::Ui, fields: &[Field], sides: [&str; 2]) {
    egui::Grid::new("library_sync_diff_tip").striped(true).num_columns(3).show(ui, |ui| {
        for title in [tr("Field"), sides[0], sides[1]] {
            ui.strong(title);
        }
        ui.end_row();
        for field in fields {
            ui.monospace(&field.path);
            for value in [&field.before, &field.after] {
                let full = value.as_ref().map(|v| v.to_string()).unwrap_or_default();
                let short: String = if full.chars().count() > 80 { full.chars().take(79).chain(['…']).collect() } else { full };
                ui.monospace(short);
            }
            ui.end_row();
        }
    });
}

fn diff_grid_with_height(ui: &mut egui::Ui, fields: &[Field], sides: [&str; 2], max_height: f32) {
    let cols = [
        Column::new("field", tr("Field")),
        Column::new("before", sides[0]),
        Column::new("after", sides[1]),
    ];
    let mut table = Table::new(ui, "library_sync_diff_grid", &cols).max_height(max_height);
    let vals: Vec<[String; 2]> = fields.iter().map(|f| [
        f.before.as_ref().map(|v| v.to_string()).unwrap_or_default(),
        f.after.as_ref().map(|v| v.to_string()).unwrap_or_default(),
    ]).collect();
    if table.fit_all_requested() {
        table.fit_all_content(ui, |col| -> Vec<&str> {
            match col {
                0 => fields.iter().take(500).map(|f| f.path.as_str()).collect(),
                1 => vals.iter().take(500).map(|v| v[0].as_str()).collect(),
                _ => vals.iter().take(500).map(|v| v[1].as_str()).collect(),
            }
        });
    } else if let Some(col) = table.auto_size_column() {
        match col {
            0 => table.fit_content(ui, col, fields.iter().map(|f| f.path.as_str())),
            1 => table.fit_content(ui, col, vals.iter().map(|v| v[0].as_str())),
            _ => table.fit_content(ui, col, vals.iter().map(|v| v[1].as_str())),
        }
    }
    let mut order: Vec<usize> = (0..fields.len()).collect();
    if let Some(sort) = table.sort() {
        order.sort_by(|&a, &b| {
            let cell = |i: usize| match sort.column {
                0 => fields[i].path.as_str(),
                1 => vals[i][0].as_str(),
                _ => vals[i][1].as_str(),
            };
            sort.compare(cell(a), cell(b))
        });
    }
    let wrap = table.wrap();
    table.hold_order(ui, &mut order);
    table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        order.iter().map(|&i| {
            [fields[i].path.as_str(), vals[i][0].as_str(), vals[i][1].as_str()].iter().enumerate().fold(base_height, |h, (c, txt)| {
                let Some(&w) = widths.get(c) else { return h };
                h.max(wrapped_cell_height(ui, txt, &font, w))
            })
        }).collect()
    }, |_, _| {}, |_, mut row| {
        let i = order[row.index()];
        let mono_cell = |ui: &mut egui::Ui, txt: &str| {
            let rt = egui::RichText::new(txt).monospace();
            let label = if wrap { egui::Label::new(rt).wrap() } else { egui::Label::new(rt).truncate() };
            ui.add(label).on_hover_text(txt);
        };
        row.col(|ui| mono_cell(ui, &fields[i].path));
        row.col(|ui| mono_cell(ui, &vals[i][0]));
        row.col(|ui| mono_cell(ui, &vals[i][1]));
    });
}

#[cfg(test)]
mod tests;
