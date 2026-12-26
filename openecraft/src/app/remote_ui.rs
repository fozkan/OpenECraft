use openecraft_ui::icons::{self, Icon};
use super::App;
use crate::server_save::{Facts, State};
use crate::remote::{Blocked, Link, NameError, Remote, Reply, Sent};
use egui::{Color32, RichText};
use openecraft_core::collab::{Failure, KeptReason, Opened, ProjectRight, Shared, Snapshot, Target};
use openecraft_i18n::{tr, tr_fmt};
use crate::startup::ReconnectState;
pub(crate) use openecraft_panes::app::remote_ui::*;

impl App {
    /// The project `name` the server opened becomes the open project (one of a newer
    /// format came as a refusal: `Reply::refuse_newer`).
    fn take_opened(&mut self, ctx: &egui::Context, name: &str, opened: Opened) {
        // The server project reopened at the start shows the page of the last session; another
        // one opened while the start waits does not.
        let page = self.take_pending_page(&crate::startup::Target::Server(crate::startup::ServerProject { url: self.remote.url.clone(), name: name.into() }));
        let (shared, prj) = Shared::open(name, opened);
        let next_id = prj.next_id;
        self.replace_project(prj, None);
        // The server's id counter, which opening moved on (`normalize`): no change of the user.
        self.session.sync(|p| openecraft_core::model::Project { next_id, ..p.clone() });
        // Undo must not go back to the project opened before.
        self.session.restart_history("open_remote");
        let rev = self.session.history.rev;
        self.session.mark_saved();
        self.remote.checked_rev = rev;
        self.remote.shared = Some(shared);
        self.remote.window = false;
        self.reconnect = None;
        if let Some(page) = page {
            self.show_last_page(page);
        }
        self.notify(ctx, self.remote.status.clone());
    }

    /// Handles the answers of the project server.
    pub(super) fn poll_remote(&mut self, ctx: &egui::Context) {
        let link = self.remote.link;
        let replies = self.remote.poll(ctx);
        if self.remote.link != link {
            self.link_changed(ctx, link);
        }
        for reply in replies {
            match reply {
                Reply::Opened(name, Ok(opened)) => self.take_opened(ctx, &name, *opened),
                // The project of the start: the dialog offers retry, another project, the local copy.
                Reply::Opened(name, Err(e)) if self.reconnect.as_ref().is_some_and(|r| r.project.name == name) => {
                    if let Some(r) = &mut self.reconnect {
                        r.state = ReconnectState::Failed(e);
                    }
                }
                Reply::Login(Ok(_)) if self.remote.shared.is_none() => {
                    let open = self.remote.take_authenticated_open().or_else(|| {
                        self.reconnect.as_ref().filter(|r| r.state == ReconnectState::SignIn && r.project.url == self.remote.url).map(|r| r.project.name.clone())
                    });
                    if let Some(name) = open {
                        if let Some(r) = &mut self.reconnect { r.state = ReconnectState::Connecting; }
                        self.request_replace(ctx, super::Replace::Shared(name));
                    }
                }
                Reply::Login(Ok(_)) => {}
                Reply::Saved(sent, Ok(snapshot)) => {
                    // Changes the server left out: locked or changed by another user.
                    let ignored: Vec<String> = snapshot.ignored.iter().map(|t| Remote::describe(&self.session.prj, *t)).collect();
                    let revision = snapshot.revision;
                    let status = self.remote.status.clone();
                    self.take_snapshot(ctx, *snapshot, Some(&sent));
                    if ignored.is_empty() {
                        // The automatic save shows in the state of the save only.
                        if !sent.auto {
                            self.notify_ok(ctx, status);
                        }
                    } else {
                        self.notify_warning(
                            ctx,
                            tr_fmt!("Partly saved (revision {}). Not saved, locked or changed by another user: {}. Your version is kept in the Project server pane.", revision, ignored.join(", ")),
                        );
                    }
                }
                Reply::Reopened(_, Ok(opened)) => {
                    let taken = self.remote.take_reopened(&mut self.session, *opened, openecraft_ui::io::now_text());
                    if taken.kept.is_empty() {
                        self.notify_ok(ctx, tr("The project is open on the project server again (a new session). Your changes are kept and lock again as needed."));
                    } else {
                        self.notify_warning(
                            ctx,
                            tr_fmt!("The project is open on the project server again. Changed by another user meanwhile: {}. Your version is kept in the Project server pane.", taken.kept.join(", ")),
                        );
                    }
                }
                Reply::Snapshot(_, Ok(snapshot)) => self.take_snapshot(ctx, *snapshot, None),
                Reply::Status(_, Ok(status)) => self.remote.take_status(status, &[]),
                Reply::Locked(_, targets, Ok(status)) => self.remote.take_status(status, &targets),
                // No answer, or the session ended: the change waits for the lock until
                // the connection is back.
                Reply::Locked(_, targets, Err(e)) if e.why != Failure::Refused => {
                    if let Some(sh) = &mut self.remote.shared {
                        sh.denied(&targets);
                    }
                }
                Reply::Locked(_, targets, Err(_)) => {
                    self.notify(ctx, self.remote.status.clone());
                    if let Some(sh) = &mut self.remote.shared {
                        sh.denied(&targets);
                    }
                    let kept = self.remote.revert(&mut self.session, &targets, KeptReason::Refused, openecraft_ui::io::now_text());
                    if !kept.is_empty() {
                        self.notify_warning(ctx, tr_fmt!("Not changed, the lock was refused: {}. Your version is kept in the Project server pane.", kept.join(", ")));
                    }
                }
                Reply::Saved(sent, Err(e)) => {
                    // The automatic save tells its first failure; a lost connection
                    // or session is told once, with its state. It tries again.
                    if !sent.auto || (e.why == Failure::Refused && self.remote.save_failures == 1) {
                        self.notify_error(ctx, self.remote.status.clone());
                    }
                    self.write_recovery();
                }
                Reply::Opened(_, Err(_)) | Reply::Access(_, Err(_)) => {
                    self.notify_error(ctx, self.remote.status.clone());
                }
                Reply::Login(Err(_)) => {
                    if let Some(r) = self.reconnect.as_mut().filter(|r| r.state == ReconnectState::Connecting) {
                        r.state = ReconnectState::Failed(self.remote.status.clone());
                    }
                }
                // Failures of the connection are told once, when its state changes.
                // Why (a newer format, say): the change of the link only says that it was refused.
                Reply::Snapshot(_, Err(e)) | Reply::Reopened(_, Err(e)) if e.why == Failure::Refused => self.notify_error(ctx, self.remote.status.clone()),
                Reply::Snapshot(_, Err(_)) | Reply::Status(_, Err(_)) | Reply::Reopened(_, Err(_)) => {}
                Reply::List(_) | Reply::Info(_) | Reply::SignedOut(_) | Reply::Restored(..) | Reply::Access(_, Ok(_)) | Reply::Closed(_) => {}
                // Taken by the draft (`Remote::take_draft`).
                Reply::Properties(..) | Reply::PropertiesSaved(..) | Reply::Copied(..) | Reply::Folders(_) | Reply::Organized(Ok(_)) => {}
                Reply::Organized(Err(_)) => self.notify_error(ctx, self.remote.status.clone()),
            }
        }
        self.remote.release_cancelled(&self.session.prj);
        self.remote.flush(&self.session);
    }

    /// Tells once what a change of the connection's state means for the open project.
    fn link_changed(&mut self, ctx: &egui::Context, before: Link) {
        if self.remote.link != Link::Online {
            self.write_recovery();
        }
        match self.remote.link {
            // A reopened project is told with its new session; after signing in again
            // the session is checked first.
            Link::Online if before == Link::Ended => {}
            Link::Offline if before == Link::SignedOut => {}
            Link::Online => self.notify_ok(ctx, self.remote.status.clone()),
            Link::Offline => self.notify_error(ctx, tr("Connection lost: the server does not answer. It is tried again every 15 s; your changes stay here.")),
            Link::Ended => self.notify(ctx, tr("The project session has ended (it expired or the server restarted). The project is opened again with your sign-in; your changes are kept.")),
            Link::SignedOut => self.notify_error(ctx, tr("Your sign-in to the project server is no longer valid. Sign in again in the Project server pane; your changes are kept.")),
            Link::Refused => self.notify_error(ctx, tr("The project server does not open this project again. Try again, or keep working on a local copy.")),
        }
    }

    /// The server project of the start could not be opened: try again, sign in, choose
    /// another project or go on with the local copy (never shown as the shared project).
    /// Without a user name (a browser opening a link for the first time) it asks for the
    /// name the session opens with; the server refuses a session without one.
    pub(super) fn reconnect_window(&mut self, ctx: &egui::Context) {
        let Some(r) = &self.reconnect else { return };
        let ReconnectState::Failed(error) = &r.state else { return };
        let copy = self.recovery.as_ref() == Some(&r.project) && self.remote.shared.is_none();
        let title = tr_fmt!("The project server {} could not open {}.", r.project.url, r.project.name);
        let error = error.clone();
        if !self.remote.named() {
            if let Some(r) = &mut self.reconnect {
                r.ask_name = true;
            }
        }
        let ask_name = self.reconnect.as_ref().is_some_and(|r| r.ask_name);
        let previous = (self.remote.url.clone(), self.remote.user.clone(), self.remote.token.clone());
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("reconnect_project")).show(ctx, |ui| {
            ui.set_width(440.0);
            ui.label(RichText::new(title).strong());
            ui.weak(error);
            if copy {
                ui.add_space(4.0);
                ui.label(tr("The open project is a local recovery copy. Its changes are not saved on the project server; before the shared project opens, you decide whether to save them locally or discard them."));
            }
            if ask_name {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let label = ui.label(tr("User name"));
                    ui.text_edit_singleline(&mut self.remote.user).labelled_by(label.id);
                });
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let named = self.remote.named();
                if ui.add_enabled_ui(named, |ui| icons::text_button(ui, Icon::Rotate, tr("Retry connection"))).inner.clicked() {
                    answer = Some(0);
                }
                if ui.button(tr("Sign in…")).on_hover_text(tr("Sign in in the Project server pane; the project opens afterwards")).clicked() {
                    answer = Some(1);
                }
                if ui.button(tr("Choose another project")).clicked() {
                    answer = Some(2);
                }
                if copy && ui.button(tr("Open local recovery copy")).on_hover_text(tr("Go on working locally; Save saves to a local file")).clicked() {
                    answer = Some(3);
                }
            });
        });
        // As the pane does after its fields: a new user name is a new identity.
        self.remote.credentials_edited(&previous.0, &previous.1, &previous.2);
        if let Some(answer) = answer {
            self.reconnect_answer(answer);
        }
    }

    /// An answer of the reconnect dialog: 0 retry, 1 sign in, 2 another project, 3 the
    /// local copy. Retry waits for a user name.
    pub(super) fn reconnect_answer(&mut self, answer: u8) {
        let Some(r) = &mut self.reconnect else { return };
        match answer {
            0 => {
                if !self.remote.named() {
                    return;
                }
                // The unsaved changes were decided on before the first attempt.
                r.state = ReconnectState::Connecting;
                let name = r.project.name.clone();
                self.remote.open(&name);
            }
            1 => {
                r.state = ReconnectState::SignIn;
                self.show_pane(crate::dock::Pane::Tool(crate::dock::ToolPane::ProjectServer));
            }
            2 => {
                self.reconnect = None;
                self.show_pane(crate::dock::Pane::Tool(crate::dock::ToolPane::ProjectServer));
                self.remote.list_again();
            }
            _ => self.reconnect = None,
        }
    }

    /// Takes a newer state of the server (`Remote::take_snapshot`) and tells what of
    /// the local changes it replaced; a save that left changes out is reported by the caller.
    fn take_snapshot(&mut self, ctx: &egui::Context, snapshot: Snapshot, sent: Option<&Sent>) {
        let left_out = sent.is_some() && !snapshot.ignored.is_empty();
        let taken = self.remote.take_snapshot(&mut self.session, snapshot, sent, openecraft_ui::io::now_text());
        if taken.kept.is_empty() || left_out {
            return;
        }
        if taken.lost {
            self.notify_warning(ctx, tr_fmt!("Changed by another user in the meantime: {}. Your version is kept in the Project server pane.", taken.kept.join(", ")));
        } else {
            self.notify_warning(ctx, tr_fmt!("Replaced by the version on the project server: {}. Your version is kept in the Project server pane.", taken.kept.join(", ")));
        }
    }

    /// Requests the locks for new changes; changes of what others have locked are
    /// taken back. Call after the history has committed the frame's changes.
    pub(super) fn check_locks(&mut self, ctx: &egui::Context) {
        // The server belongs to the main project, not to one in a window of its own.
        if self.current != crate::projects::MAIN || self.remote.checked_rev == self.session.history.rev {
            return;
        }
        self.remote.checked_rev = self.session.history.rev;
        let Some(sh) = &self.remote.shared else { return };
        let (held, free): (Vec<Target>, Vec<Target>) = sh.unlocked_changes(&self.session.prj).into_iter().partition(|t| sh.holder(*t).is_some());
        if !held.is_empty() {
            let who: Vec<String> = held
                .iter()
                .map(|t| tr_fmt!("{} (locked by {})", Remote::describe(&self.session.prj, *t), sh.holder(*t).map(|l| l.user.as_str()).unwrap_or_default()))
                .collect();
            let kept = self.remote.revert(&mut self.session, &held, KeptReason::Refused, openecraft_ui::io::now_text());
            // The revert is a new revision with nothing left to lock.
            self.remote.checked_rev = self.session.history.rev;
            if kept.is_empty() {
                self.notify_warning(ctx, tr_fmt!("Not changed: {}", who.join(", ")));
            } else {
                self.notify_warning(ctx, tr_fmt!("Not changed: {}. Your version is kept in the Project server pane.", who.join(", ")));
            }
        }
        // What went back with the refused changes needs no lock.
        let free: Vec<Target> = match &self.remote.shared {
            Some(sh) if !held.is_empty() => sh.unlocked_changes(&self.session.prj).into_iter().filter(|t| free.contains(t)).collect(),
            _ => free,
        };
        if !free.is_empty() {
            self.remote.lock(free);
        }
    }

    /// Saves to the project server; `release` locks are released afterwards. Returns
    /// false without a session to save with (`Remote::status` tells why).
    pub(super) fn save_remote(&mut self, release: Vec<Target>) -> bool {
        self.with_main(|app| app.remote.save(&app.session.prj, release))
    }

    /// Writes the local recovery copy now (it is written every 30 s otherwise): the
    /// changes cannot go to the server for the time being.
    fn write_recovery(&mut self) {
        if self.session.dirty() {
            self.autosave.save(&self.session, &self.parts_db);
        }
    }

    /// The automatic save of the shared project: sends the finished changes when they
    /// are due (`committed`: no drag or text input is under way). Call after the
    /// frame's edits were committed and their locks checked.
    pub(super) fn autosave_remote(&mut self, ctx: &egui::Context, committed: bool) {
        if self.current != crate::projects::MAIN || self.remote.shared.is_none() {
            self.server_auto = crate::server_save::Auto::default();
            return;
        }
        let now = ctx.input(|i| i.time);
        let facts = Facts {
            // Changes a save left out wait for the user, not for the next save.
            // A viewer has nothing the server takes.
            changed: self.session.dirty()
                && self.remote.unconfirmed != Some(self.session.history.state())
                && (!self.remote.viewer() || self.remote.may(ProjectRight::Review)),
            committed,
            saving: self.remote.saving(),
            link: self.remote.link,
        };
        let settings = self.shell.server_autosave;
        if self.server_auto.due(now, &settings, &facts) {
            self.remote.autosave(&self.session.prj);
        }
        if let Some(wait) = self.server_auto.wait(now, &settings).filter(|w| *w > 0.0) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
        }
    }

    /// Whether the changes of the shared project are on the server.
    pub(super) fn save_state(&self) -> State {
        save_state(&self.session, &self.remote)
    }

    /// The state of the save as a sentence, with what the automatic save does about it.
    pub(super) fn save_state_text(&self) -> String {
        save_state_text(&self.session, &self.remote, &self.shell.server_autosave)
    }

    /// Ends the shared session; the project stays open as a local recovery copy.
    fn work_locally(&mut self) {
        self.recovery = self.remote.project();
        self.remote.close();
    }

    /// The shared project, when it is the project in front: the locks are about the
    /// pages of the main project only.
    pub(super) fn front_shared(&self) -> Option<&Shared> {
        self.remote.shared.as_ref().filter(|_| self.current == crate::projects::MAIN)
    }

    /// Text and colour of a page's lock in the page list; a page working sections keep is marked as a locked one.
    pub(super) fn page_lock_mark(&self, id: u64) -> Option<(String, Color32)> {
        if let Some(l) = self.front_shared().and_then(|sh| sh.holder(Target::Page(id))) {
            return Some((format!("🔒 {}", l.user), crate::style::lock()));
        }
        if self.is_page_outside(id) {
            return Some(("🔒".to_string(), crate::style::lock()));
        }
        self.front_shared()?.owns(Target::Page(id)).then(|| ("✏".to_string(), crate::style::ok()))
    }

    /// Page `page` is locked by another user of the shared project.
    pub(super) fn page_held_by_other(&self, page: usize) -> bool {
        let Some(id) = self.session.prj.pages.get(page).map(|p| p.id) else { return false };
        self.front_shared().is_some_and(|sh| sh.holder(Target::Page(id)).is_some())
    }

    /// Ids of the pages another user of the shared project has locked.
    pub(super) fn pages_held_by_others(&self) -> std::collections::BTreeSet<u64> {
        let Some(sh) = self.front_shared() else { return Default::default() };
        self.session.prj.pages.iter().map(|p| p.id).filter(|&id| sh.holder(Target::Page(id)).is_some()).collect()
    }

    /// The user holding the lock of the current page (another session).
    pub(super) fn page_locked_by(&self) -> Option<String> {
        self.page_holder(self.session.page)
    }

    /// The other user holding the lock of page `page`.
    pub(super) fn page_holder(&self, page: usize) -> Option<String> {
        let id = self.session.prj.pages.get(page)?.id;
        Some(self.front_shared()?.holder(Target::Page(id))?.user.clone())
    }

    /// Context menu entries of a page in the page list: the target to lock, or to
    /// save and release (true).
    pub(super) fn page_lock_menu(&self, ui: &mut egui::Ui, id: u64) -> Option<(Target, bool)> {
        let sh = self.front_shared()?;
        let target = Target::Page(id);
        if sh.owns(target) {
            ui.button(tr("Save and release page")).clicked().then_some((target, true))
        } else if sh.holder(target).is_none() {
            ui.button(tr("Lock page")).clicked().then_some((target, false))
        } else {
            None
        }
    }

    /// Does what the Project server pane asked.
    pub(super) fn remote_asked(&mut self, ctx: &egui::Context, out: RemoteOut) {
        if out.server_changed {
            self.reconnect = None;
        }
        if let Some(change_user) = out.sign_out {
            self.sign_out_remote(change_user);
        }
        if let Some(name) = out.open {
            self.request_replace(ctx, super::Replace::Shared(name));
        }
        if let Some(release) = out.save {
            self.save_remote(release);
        }
        match out.kept {
            Some((KeptAction::Compare, k)) => self.compare_ui.set_kept(tr_fmt!("Your version of {}", k.time), k.project),
            Some((KeptAction::Export, k)) => {
                let name = format!("{} r{}.{}", k.name, k.revision, crate::io::PROJECT_EXT);
                match k.project.checked_json().and_then(|json| self.io.save_as(&name, (tr("OpenECraft project"), crate::io::PROJECT_EXT), &json)) {
                    Ok(Some(path)) => self.notify_ok(ctx, tr_fmt!("Saved {}", crate::io::short_name(&path))),
                    Ok(None) => {}
                    Err(e) => self.notify_error(ctx, e),
                }
            }
            Some((KeptAction::TakeOver | KeptAction::Discard, _)) | None => {}
        }
        if out.show_project {
            self.show_project = true;
        }
        if out.work_locally {
            self.work_locally();
        }
        if let Some(n) = out.notice {
            self.notify(ctx, n);
        }
        if let Some(e) = out.error {
            self.notify_error(ctx, e);
        }
    }

    /// The local recovery copy the pane tells of, asked for only while the changes cannot be saved.
    pub(super) fn remote_backup(&mut self) -> Option<(u64, String)> {
        matches!(self.save_state(), State::Offline | State::Failed).then(|| self.autosave.backup().cloned()).flatten()
    }

    /// Authentication never discards the open work or its undo history.
    fn sign_out_remote(&mut self, change_user: bool) {
        self.session.commit(true);
        if let Some(project) = self.remote.project() { self.recovery = Some(project); }
        self.reconnect = None;
        if change_user { self.remote.change_user(); }
        else { self.remote.sign_out(); }
    }

    /// The properties of a project of the server (`Remote::draft`), loaded from it:
    /// those of an existing project to change, or of a copy to create and open. The
    /// copy exists only in this dialog until it is confirmed.
    pub(super) fn server_project_window(&mut self, ctx: &egui::Context) {
        let Some(d) = &self.remote.draft else { return };
        let (copy, source) = (d.copy, d.source.clone());
        // What the open project has to do with the source of the copy.
        let connected = self.remote.shared.as_ref().is_some_and(|sh| sh.name == source);
        let unsaved = copy && connected && self.session.dirty();
        let recovery = copy && self.remote.shared.is_none() && self.recovery.as_ref().is_some_and(|r| r.url == self.remote.url && r.name == source);
        let has_user = self.remote.named();
        let (title, id_source) = if copy { (tr("Copy project"), "server_project_copy") } else { (tr("Server project properties"), "server_project_properties") };
        let (window, esc) = self.dialogs.window(ctx, title, id_source, None);
        let mut open = !esc;
        let mut action = None;
        window.open(&mut open).default_width(520.0).min_width(380.0).show(ctx, |ui| {
            let Remote { draft: Some(d), projects, .. } = &mut self.remote else { return };
            let c = crate::style::colors(ui.visuals().dark_mode);
            if !d.loaded {
                if d.busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(tr_fmt!("Loading the properties of {}…", d.source));
                    });
                } else {
                    ui.colored_label(c.error, tr_fmt!("Project server: {}", d.error));
                }
                ui.horizontal(|ui| {
                    if !d.busy && icons::text_button(ui, Icon::Rotate, tr("Try again")).clicked() {
                        action = Some(DraftAction::Reload);
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        action = Some(DraftAction::Close);
                    }
                });
                return;
            }
            let blocked = d.blocked();
            egui::Grid::new("server_project").num_columns(2).show(ui, |ui| {
                if d.copy {
                    ui.label(tr("Copy of"));
                    if d.revision > 0 {
                        ui.label(tr_fmt!("{} (revision {})", d.source, d.revision));
                    } else {
                        ui.label(&d.source);
                    }
                    ui.end_row();
                    ui.label(tr("Name on the server"));
                    ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(f32::INFINITY)).on_hover_text(tr("Letters, digits, space, - _ . (up to 64 characters)"));
                    ui.end_row();
                } else {
                    ui.label(tr("Name on the server"));
                    ui.label(tr_fmt!("{} (revision {})", d.source, d.revision));
                    ui.end_row();
                    ui.label(tr("Created on the server")).on_hover_text(tr("Who created the project on the project server and when; not the drawing author below"));
                    match created_text(&d.meta, d.copied_from.as_ref()) {
                        Some(text) => ui.label(text),
                        None => ui.weak(tr("Unknown")),
                    };
                    ui.end_row();
                }
                if blocked.is_some() {
                    ui.disable();
                }
                super::windows::info_rows(ui, &mut d.info);
            });
            ui.separator();
            let actions = ui.add_enabled_ui(blocked.is_none(), |ui| super::windows::property_list(ui, &mut d.info.properties, 140.0)).inner;
            // A draft: a rename onto a name that is taken keeps the old name, as the field shows.
            for a in actions {
                _ = a.apply(&mut d.info.properties);
            }
            ui.separator();
            match &blocked {
                Some(Blocked::Rights) => {
                    ui.colored_label(crate::style::lock(), tr("You may only view this project."));
                }
                Some(Blocked::Locked(user)) => {
                    ui.colored_label(crate::style::lock(), tr_fmt!("The project data is locked by {}: the properties cannot be changed now.", user));
                }
                None => {}
            }
            if d.copy {
                match d.name_error(projects) {
                    Some(NameError::Invalid) => {
                        ui.colored_label(c.error, tr("The name on the server needs letters, digits, space, - _ . (up to 64 characters)."));
                    }
                    Some(NameError::Taken(name)) => {
                        ui.colored_label(c.error, tr_fmt!("{} already exists on the project server.", name));
                    }
                    None => {}
                }
                ui.checkbox(&mut d.records, tr("Also copy revisions, checkpoints and review records"))
                    .on_hover_text(tr("Released revisions, checkpoints, comments, markup, approvals and change requests of the source. Without them the copy starts as a new project."));
                ui.weak(tr("The copy is created from the state saved on the project server. Changes other users have not saved yet are not part of it. Sessions, locks and access rights are not copied; the original stays as it is."));
                if unsaved {
                    ui.colored_label(c.warning, tr("The open project has changes that are not saved on the project server yet. You are asked whether to save them first; only saved changes are part of the copy."));
                }
                if recovery {
                    ui.colored_label(c.warning, tr("The open project is a local recovery copy of this project. Its changes are not on the project server and not part of the copy."));
                }
                if d.changed {
                    ui.colored_label(c.warning, tr_fmt!("{} was changed on the project server meanwhile. Your entries are kept; create the copy again to copy the current saved state.", d.source));
                }
                if !has_user {
                    ui.colored_label(crate::style::lock(), tr("Enter a user name: other users see it on your locks."));
                }
            } else if d.changed {
                ui.colored_label(c.warning, tr("The properties were changed on the project server meanwhile. Reload shows them; your entries are replaced."));
            }
            if !d.error.is_empty() {
                ui.colored_label(c.error, tr_fmt!("Project server: {}", d.error));
            }
            ui.horizontal(|ui| {
                if d.copy {
                    if ui.add_enabled(has_user && d.ready(projects), egui::Button::new(tr("Create and open"))).clicked() {
                        action = Some(DraftAction::Confirm);
                    }
                } else {
                    if blocked.is_none() && ui.add_enabled(d.ready(projects), egui::Button::new(tr("Save"))).clicked() {
                        action = Some(DraftAction::Confirm);
                    }
                    if ui.add_enabled_ui(!d.busy, |ui| icons::text_button(ui, Icon::Rotate, tr("Reload"))).inner.clicked() {
                        action = Some(DraftAction::Reload);
                    }
                }
                // A copy being created is opened when the server answers.
                if ui.add_enabled(!d.creating, egui::Button::new(tr("Cancel"))).clicked() {
                    action = Some(DraftAction::Close);
                }
                if d.busy {
                    ui.spinner();
                }
            });
        });
        if !open && action.is_none() {
            action = Some(DraftAction::Close);
        }
        match action {
            Some(DraftAction::Close) => {
                if self.remote.draft.as_ref().is_some_and(|d| !d.creating) {
                    self.remote.draft = None;
                }
            }
            Some(DraftAction::Reload) => self.remote.load_properties(),
            Some(DraftAction::Confirm) if copy => {
                // What is saved first is decided by the question about the unsaved changes.
                if let Some(d) = self.remote.draft.as_mut().filter(|_| unsaved) {
                    d.revision = 0;
                }
                self.request_replace(ctx, super::Replace::Copy);
            }
            Some(DraftAction::Confirm) => self.remote.save_properties(),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests;
