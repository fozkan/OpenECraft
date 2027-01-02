use super::*;
use crate::shortcuts::Shortcut;
use openecraft_core::analysis::{Progress, Step};
pub(crate) use openecraft_panes::app::windows::*;

/// How long a request to join is on screen before its buttons answer, in seconds.
const ANSWER_AFTER: f64 = 0.5;

/// Whether the request `id` is on screen for [`ANSWER_AFTER`]; called once a frame with the one shown.
fn settled(ctx: &egui::Context, id: &str) -> bool {
    let (key, now) = (egui::Id::unique("join_request_shown"), ctx.input(|i| i.time));
    let since = ctx.data(|d| d.get_temp::<(String, f64)>(key)).filter(|(last, _)| last == id).map_or(now, |(_, since)| since);
    ctx.data_mut(|d| d.insert_temp(key, (id.to_string(), since)));
    now - since >= ANSWER_AFTER
}

/// The project `name` a question is about ([`App::name_among_others`]), above it.
pub(super) fn name_line(ui: &mut egui::Ui, name: Option<&str>) {
    if let Some(name) = name {
        ui.label(RichText::new(name).strong());
    }
}

/// Who asks to join `project` and what the keys met say of it. What the other computer says of
/// itself stands in fields of its own, each cut to one line, never in a sentence of this program:
/// a name like "Ann, known since 2024" is not taken for what the program found out.
fn request_content(ui: &mut egui::Ui, request: &openecraft_core::store::share::peer::JoinRequest, project: &str) {
    use openecraft_core::store::share::peer::{Recognition, Role};
    ui.label(match request.role {
        Role::Editor => tr_fmt!("A computer asks to join {} as editor.", project),
        Role::Reader => tr_fmt!("A computer asks to join {} as reader.", project),
    });
    for (field, claimed) in [(tr("User, as it says:"), &request.peer.user), (tr("Computer, as it says:"), &request.peer.computer)] {
        ui.horizontal(|ui| {
            ui.weak(field);
            ui.add(egui::Label::new(RichText::new(claimed).strong()).truncate());
        });
    }
    let error = crate::style::error();
    if let Some(warning) = request.recognition.request_warning() {
        ui.colored_label(error, warning);
    }
    match &request.recognition {
        Recognition::Known { since } => ui.label(tr_fmt!("Known since {}.", openecraft_parts::date_from_unix(since / 1000))),
        Recognition::New => ui.label(tr("Not met before.")),
        Recognition::NewComputer => ui.label(tr("The user is known, the computer was not met before. Compare the code if unsure.")),
        Recognition::DoubleCheck { .. } | Recognition::Renamed { .. } | Recognition::Unread => return,
    };
}

impl App {
    /// Does what the Reports pane asked.
    pub(super) fn reports_asked(&mut self, ctx: &egui::Context, out: ReportsOut) {
        if let Some((page, id)) = out.jump {
            self.goto(page, id);
        }
        if let Some(row) = out.probe_row {
            self.probe_bom_line(row);
        }
        if let Some(kind) = out.form {
            self.forms_ui.open_report(kind);
        }
        if out.blocks {
            self.report_blocks_ui.open = true;
        }
        if let Some((kind, section, excel)) = out.export {
            let filter = if excel { ("Excel", "xlsx") } else { ("CSV", "csv") };
            let key = format!("{} {} {section}", filter.1, kind.as_str());
            self.when_analysed(ctx, key, tables_to_export(kind, &section), move |app, ctx| {
                let title = report_title(&app.session, &app.plugins, kind);
                let name = format!("{}.{}", title.replace(' ', "_").to_lowercase(), filter.1);
                app.export_beside(ctx, name, filter, move |prj, an| report_file(prj, an, kind, &section, title, excel));
            });
        }
        if let Some(kind) = out.add_page {
            self.add_page(PageKind::Report(kind));
        }
    }

    /// Does what the Page properties pane asked.
    pub(super) fn page_properties_asked(&mut self, ctx: &egui::Context, out: PagePropertiesOut) {
        for e in out.errors {
            self.notify_error(ctx, e);
        }
        if let Some(a) = out.ref_action {
            self.ref_drawing_action(ctx, a);
        }
        if out.choose_document {
            self.pages_ui.replace_document = Some(self.session.page);
            self.io.open(ctx, Purpose::Document);
        }
        if out.save_document {
            self.save_document(ctx, self.session.page);
        }
        if let Some(a) = out.section {
            self.section_action(ctx, a);
        }
    }

    /// Asks what becomes of the text sizes of a project made before they were heights of the
    /// capitals (ISO 3098): the command `upgrade_text_heights`, one undoable step.
    /// Asked in the main window for the project of any window: a click there brings the main project to the front.
    fn text_heights_window(&mut self, ctx: &egui::Context) {
        let asked = self.text_heights.iter().copied().find(|n| self.session_of(*n).is_some());
        let Some(project) = asked.filter(|_| self.upgrade.pending().is_none()) else { return };
        // Only who may edit the project is asked: a viewer of a shared one, which is the main project, is not.
        if project == crate::projects::MAIN && self.view_only() {
            self.text_heights.remove(&project);
            return;
        }
        let name = self.name_among_others(project);
        let mut mode = None;
        egui::Modal::new(egui::Id::unique("text_heights")).show(ctx, |ui| {
            ui.set_width(420.0);
            name_line(ui, name.as_deref());
            ui.label(tr("This project was made before text sizes were heights of the capitals (ISO 3098): its texts now print about 11 % larger. What becomes of its text sizes?"));
            ui.add_space(8.0);
            if ui.button(tr("Scale to keep the printed height")).clicked() {
                mode = Some("scale");
            }
            if ui.button(tr("Scale and round to 0.1 mm")).clicked() {
                mode = Some("scale_round");
            }
            if ui.button(tr("Keep the values")).clicked() {
                mode = Some("keep");
            }
        });
        let Some(mode) = mode else { return };
        self.text_heights.remove(&project);
        let Some(c) = self.plugins.command("upgrade_text_heights").cloned() else { return };
        let mut args = serde_json::Map::new();
        args.insert("mode".into(), mode.into());
        self.with_project(project, |app| {
            if let Err(e) = app.session.run_command(&app.plugins, &c, openecraft_core::engine::Origin::Editor, &args) {
                app.notify_error(ctx, e);
            }
        });
    }

    /// The name of the project a question is about, where more than one is open.
    pub(super) fn name_among_others(&self, project: u32) -> Option<String> {
        self.session_of(project).filter(|_| self.projects.ids().len() > 1).map(|s| s.prj.info.name.clone())
    }

    pub(super) fn closing_window(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.remote.poll_credentials();
        let credentials_busy = self.remote.sign_in.credential_changes_pending();
        let shutdown = self.shutdown.as_mut().expect("closing job");
        let complete = shutdown.poll();
        let step = shutdown.step();
        let mut cancel = false;
        egui::CentralPanel::default().show(ui, |_| {});
        egui::Modal::new(egui::Id::unique("closing_app")).show(&ctx, |ui| {
            ui.set_width(420.0);
            ui.heading(tr("Closing OpenECraft"));
            ui.label(RichText::new(&self.session.prj.info.name).strong());
            if let Some(error) = &shutdown.error {
                ui.colored_label(crate::style::error(), tr("Could not prepare the recovery data."));
                ui.label(error);
                cancel = ui.button(tr("Cancel")).clicked();
            } else {
                if credentials_busy { ui.label(tr("Finishing the sign-in changes on this device…")); }
                ui.label(tr_fmt!("Step {} of {}: {}", step + 1, crate::shutdown::STEPS.len(), tr(crate::shutdown::STEPS[step])));
                ui.add(egui::ProgressBar::new(step as f32 / crate::shutdown::STEPS.len() as f32).animate(true));
                ui.spinner();
            }
        });
        if cancel {
            self.shutdown = None;
            self.shell.discarded = false;
            self.updater.restart = false;
        } else if complete && !credentials_busy {
            self.closing = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }

    pub(super) fn windows(&mut self, ctx: &egui::Context) {
        let asked = self.project_asked();
        self.discard_window(ctx);
        self.upgrade_window(ctx);
        self.text_heights_window(ctx);
        // One question after the other: Escape answers both otherwise.
        let other = !self.raised.is_empty() || !self.changed_files.is_empty();
        self.raised_window(ctx);
        self.changed_file_window(ctx);
        if !other {
            self.replaces_window(ctx);
        }
        // One question at a time: Escape answers one of them.
        if !asked {
            self.repair_window(ctx);
        }
        self.join_request_window(ctx);
        self.confirm_host_window(ctx);
        self.known_computers_window(ctx);
        self.reconnect_window(ctx);
        self.server_project_window(ctx);
        self.delete_page_window(ctx);
        self.import_kept_window(ctx);
        self.drawing_insert_ask(ctx);
        self.page_move_window(ctx);
        self.copy_between_window(ctx);
        self.adapt_pages_window(ctx);
        self.pick_folder_window(ctx);
        self.remove_layout_window(ctx);
        self.export_form_window(ctx);
        self.import_form_window(ctx);
        self.save_layout_window(ctx);
        self.manage_layouts_window(ctx);
        self.project_properties_window(ctx);
        self.parts_management_and_part_selection_window(ctx);
        self.page_properties_request();
        self.section_properties_window(ctx);
        self.whats_new_window(ctx);
        self.template_windows(ctx);
        self.wizard_window(ctx);
        self.library_sync_window(ctx);
    }

    /// What is done while a project opens (its analysis is built in the background):
    /// the project, the step and how far it is, instead of the panes.
    pub(super) fn opening_window(&mut self, ui: &mut egui::Ui, progress: Progress) {
        let ctx = ui.ctx().clone();
        // Not a modal: the title bar stays usable (moving, minimizing, closing).
        self.bare_title_bar(ui);
        egui::CentralPanel::default().show(ui, |_| {});
        let steps = Step::ALL;
        let i = steps.iter().position(|s| *s == progress.step).unwrap_or(0);
        let within = if progress.total > 0 { progress.done as f32 / progress.total as f32 } else { 0.0 };
        let step = if progress.total > 0 { tr_fmt!("{} ({} of {})", progress.step.title(), progress.done + 1, progress.total) } else { progress.step.title().to_string() };
        let id = egui::Id::unique("opening_project");
        egui::Area::new(id).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).order(egui::Order::Foreground).show(&ctx, |ui| egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_width(420.0);
            ui.heading(tr("Opening the project"));
            ui.label(RichText::new(&self.session.prj.info.name).strong());
            if let Some(file) = &self.session.file_name {
                ui.weak(openecraft_ui::io::short_name(file));
            }
            ui.add_space(8.0);
            ui.label(tr_fmt!("Step {} of {}: {}", i + 1, steps.len(), step));
            ui.add(egui::ProgressBar::new((i as f32 + within) / steps.len() as f32).animate(true));
        }));
        // Laid out unseen in its first frame, then faded in: this frame drew it fully
        // once the fade is over (without threads the build stops the window after it).
        let faded = egui::AreaState::load(&ctx, id).and_then(|a| a.last_became_visible_at).is_some_and(|t| ctx.input(|i| i.time) - t >= f64::from(ctx.global_style().animation_time));
        if faded {
            self.session.opening_shown();
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }

    /// Shown while the project folder `name` is read beside the window
    /// ([`App::read_folder`]): the window stays responsive. Cancel keeps the open project,
    /// as a read on a share that stopped answering may never end.
    pub(super) fn reading_window(&mut self, ui: &mut egui::Ui, name: &str) {
        let ctx = ui.ctx().clone();
        self.bare_title_bar(ui);
        egui::CentralPanel::default().show(ui, |_| {});
        let mut cancel = false;
        egui::Area::new(egui::Id::unique("reading_project_folder")).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).order(egui::Order::Foreground).show(&ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(420.0);
                ui.heading(tr("Opening the project"));
                ui.weak(openecraft_ui::io::short_name(name));
                ui.add_space(8.0);
                ui.label(tr("Reading the project folder"));
                ui.add(egui::ProgressBar::new(0.0).animate(true));
                ui.add_space(8.0);
                cancel = ui.button(tr("Cancel")).clicked();
            })
        });
        if cancel {
            self.cancel_reading(&ctx);
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }

    /// Asks before a new or opened project replaces one with unsaved changes or the
    /// window closes. After Save the action runs once the project is saved.
    fn discard_window(&mut self, ctx: &egui::Context) {
        if self.discard.pending().is_none() {
            return;
        }
        self.show_asked();
        let saving = self.discard.saving();
        let close = matches!(self.discard.pending(), Some(Replace::Close { .. }));
        let names = self.unsaved_projects(close).iter().filter_map(|n| self.session_of(*n)).map(|s| s.prj.info.name.clone()).collect::<Vec<_>>().join(", ");
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("confirm_discard")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(tr_fmt!("{} has unsaved changes. Discard them?", names));
            if saving {
                ui.weak(tr("Saving…"));
            } else if self.discard.not_saved {
                ui.colored_label(crate::style::error(), tr("The project was not saved."));
            }
            if !self.remote.kept_here().is_empty() {
                ui.label(tr("Some of your changes were not taken by the project server. Your version stays in the Project server pane, also after discarding."));
            }
            ui.add_space(8.0);
            ui.add_enabled_ui(!saving, |ui| {
                ui.horizontal(|ui| {
                    if ui.button(tr("Save")).clicked() {
                        answer = Some(Some(true));
                    }
                    if ui.button(tr("Discard changes")).clicked() {
                        answer = Some(Some(false));
                    }
                    if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        answer = Some(None);
                    }
                });
            });
        });
        match answer {
            Some(Some(true)) => self.save_asked(ctx, close),
            Some(Some(false)) => self.discard_changes(ctx, close),
            Some(None) => self.discard_cancelled(ctx),
            None => {}
        }
    }

    /// A project dropped onto a window, or opened there: the question, a save and the replace are about the project of that
    /// window, though the question is answered in the main window, which gets the focus.
    fn show_asked(&mut self) {
        if let Some(Replace::Dropped(project, ..) | Replace::Opened(project)) = self.discard.pending() {
            let project = *project;
            self.bring_to_front(project);
        }
    }

    /// Save in the question about unsaved changes; `close`: of every project.
    pub(super) fn save_asked(&mut self, ctx: &egui::Context, close: bool) {
        self.show_asked();
        self.discard.save();
        let before = self.current;
        for n in self.unsaved_projects(close) {
            self.activate(n);
            self.run(ctx, Cmd::Save);
        }
        self.activate(before);
    }

    /// The action behind that question runs once the save is made.
    pub(super) fn go_on_after_save(&mut self, ctx: &egui::Context) {
        if self.discard.saving() {
            self.show_asked();
        }
        let close = matches!(self.discard.pending(), Some(Replace::Close { .. }));
        if let Some(r) = self.discard.after_save(!self.unsaved_projects(close).is_empty(), self.saves_under_way()) {
            self.perform(ctx, r);
        }
    }

    /// Discard changes in the question about unsaved changes; `close`: of every project.
    pub(super) fn discard_changes(&mut self, ctx: &egui::Context, close: bool) {
        self.show_asked();
        for n in self.unsaved_projects(close) {
            self.with_project(n, |app| app.session.discard_unfolded());
        }
        if let Some(r) = self.discard.discard() {
            self.perform(ctx, r);
        }
    }

    /// Cancel in the question about unsaved changes.
    pub(super) fn discard_cancelled(&mut self, ctx: &egui::Context) {
        self.discard.cancel();
        self.opening = None;
        // What was read for the cancelled open belongs to no project.
        (self.opened, self.opened_file) = (None, None);
        // The start's project is not opened: its page waits no more.
        self.pending_page = None;
        // A close that stopped reading the folder of the last session again: it is read again.
        self.resume_reopen(ctx);
    }

    /// Asks before a project of an older file format is upgraded as it opens (D-R5);
    /// Cancel keeps the open project as it is. One whose original cannot be kept is offered as a copy.
    fn upgrade_window(&mut self, ctx: &egui::Context) {
        let Some(up) = self.upgrade.pending() else { return };
        let (question, copy) = (up.question.clone(), up.copy);
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("confirm_upgrade")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(question);
            ui.label(if copy {
                tr("You can open it as a copy: the original stays as it is, and Save asks where to put the project.")
            } else {
                tr("Older versions of OpenECraft, also those of colleagues, cannot open the upgraded project.")
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(if copy { tr("Open as copy") } else { tr("Upgrade") }).clicked() {
                    answer = Some(true);
                }
                if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    answer = Some(false);
                }
            });
        });
        match (answer, answer.and_then(|_| self.upgrade.discard())) {
            (Some(true), Some(up)) => self.agree_upgrade(ctx, up),
            (Some(false), Some(up)) => (up.decline)(self),
            _ => {}
        }
    }

    /// Asks before a save raises the file or folder of a project to the newest file format
    /// (D-R5); Cancel leaves the project unsaved.
    fn raised_window(&mut self, ctx: &egui::Context) {
        // Its window was closed meanwhile.
        while self.raised.first().is_some_and(|r| self.session_of(r.project).is_none()) {
            self.raised.remove(0);
        }
        let Some(question) = self.raised.first().map(|r| r.question.clone()) else { return };
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("confirm_raised")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(question);
            ui.label(tr("The project now holds data the older file format cannot keep: connection numbers, planned connections, or further placements or auxiliary functions of a device."));
            ui.label(tr("Older versions of OpenECraft, also those of colleagues, cannot open the upgraded project."));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Upgrade")).clicked() {
                    answer = Some(true);
                }
                if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    answer = Some(false);
                }
            });
        });
        match answer {
            Some(true) => {
                let r = self.raised.remove(0);
                self.agree_raised(ctx, r);
            }
            Some(false) => {
                self.raised.remove(0);
                self.notify_warning(ctx, tr("The project was not saved."));
            }
            None => {}
        }
    }

    /// Asks before Save as writes over a project the file dialog did not ask about; Cancel leaves both as they are.
    fn replaces_window(&mut self, ctx: &egui::Context) {
        // Its window was closed meanwhile.
        while self.replaces.first().is_some_and(|r| self.session_of(r.project).is_none()) {
            self.replaces.remove(0);
        }
        let Some((path, again)) = self.replaces.first().map(|r| (r.path.clone(), r.again)) else { return };
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("confirm_replaces")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(tr_fmt!("The project would be saved as {}. There is a project already, which would be replaced.", path));
            if again {
                ui.label(tr("That project was changed while this question was open."));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Replace")).clicked() {
                    answer = Some(true);
                }
                if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    answer = Some(false);
                }
            });
        });
        let Some(yes) = answer else { return };
        let r = self.replaces.remove(0);
        if yes {
            self.agree_replaces(ctx, r);
        } else {
            self.notify_warning(ctx, tr("The project was not saved."));
        }
    }

    /// Asks what a save is to do with a project file another program changed; Cancel leaves the project unsaved.
    fn changed_file_window(&mut self, ctx: &egui::Context) {
        while self.changed_files.first().is_some_and(|c| self.session_of(c.project).is_none()) {
            self.changed_files.remove(0);
        }
        let Some(changed) = self.changed_files.first() else { return };
        let (question, copy) = (changed.question.clone(), format!("{}.replaced-1", io::short_name(&changed.path)));
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("confirm_changed_file")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(question);
            ui.label(tr_fmt!("Overwrite keeps the version of the other program beside the file, as {} or with the next free number.", copy));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Save under another name…")).clicked() {
                    answer = Some(files::ChangedAnswer::SaveAs);
                }
                if ui.button(tr("Overwrite")).clicked() {
                    answer = Some(files::ChangedAnswer::Overwrite);
                }
                if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    answer = Some(files::ChangedAnswer::Cancel);
                }
            });
        });
        if let Some(answer) = answer {
            self.answer_changed(ctx, answer);
        }
    }

    /// The requests of computers to join the project this window hosts, one at a time: approve
    /// or deny. The code shows on both screens; comparing it is optional
    /// ([`openecraft_core::store::share::peer::Approvals`]). A window beside the work, which goes on:
    /// anybody who can read the share can ask.
    fn join_request_window(&mut self, ctx: &egui::Context) {
        // Of any project open here, whichever is in front.
        let first = |n: u32| self.session_of(n).and_then(|s| Some((n, s.join_requests().into_iter().next()?, s.prj.info.name.clone())));
        let Some((project, request, name)) = self.projects.ids().iter().find_map(|n| first(*n)) else { return };
        // A request goes when its guest stops asking.
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
        // A click meant for what was there before answers no request that just came.
        let ready = settled(ctx, request.id());
        let mut answer = None;
        egui::Window::new(tr("Request to join")).id(egui::Id::unique(("join_request", request.id()))).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.set_width(420.0);
            request_content(ui, &request, &name);
            ui.add_space(4.0);
            ui.label(RichText::new(&request.code).monospace().size(22.0).strong());
            ui.weak(tr("The other computer shows the same code. Comparing it is optional."));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Approve")).clicked() {
                    answer = Some(true);
                }
                if ui.button(tr("Deny")).clicked() {
                    answer = Some(false);
                }
            });
        });
        let Some(session) = self.session_of(project) else { return };
        match answer.filter(|_| ready) {
            Some(true) => _ = session.approve_join(&request),
            Some(false) => _ = session.deny_join(&request),
            None => {}
        }
    }

    /// Asks this program's user before a joined project sends anything to a host whose key the
    /// keys met warn of ([`openecraft_core::store::share::peer::Recognition::host_warning`]). Only then: a
    /// host known or new is joined without a click. Cancel keeps it waiting.
    fn confirm_host_window(&mut self, ctx: &egui::Context) {
        // Of any project open here, but those the user cancelled it for.
        let asked = self.projects.ids().iter().find_map(|n| {
            let (seen, edits) = self.session_of(*n)?.host_to_confirm()?;
            let id = egui::Id::unique(("confirm_host", &seen.0.key, *n));
            (!ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false)).then_some((*n, id, seen, edits))
        });
        let Some((project, id, (host, recognition, code), edits)) = asked else { return };
        let name = self.name_among_others(project);
        let mut answer = None;
        let modal = egui::Modal::new(id.with("modal")).show(ctx, |ui| {
            ui.set_width(420.0);
            name_line(ui, name.as_deref());
            ui.label(match (edits, code.is_empty()) {
                (true, false) => tr_fmt!("Join {} ({}) as editor? Compare the code {} first.", host.user, host.computer, code),
                (false, false) => tr_fmt!("Join {} ({}) as reader? Compare the code {} first.", host.user, host.computer, code),
                (true, true) => tr_fmt!("Join {} ({}) as editor? Compare the host's key first: {}", host.user, host.computer, host.key),
                (false, true) => tr_fmt!("Join {} ({}) as reader? Compare the host's key first: {}", host.user, host.computer, host.key),
            });
            if let Some(warning) = recognition.host_warning() {
                ui.colored_label(crate::style::error(), warning);
            }
            ui.add_space(4.0);
            if code.is_empty() {
                ui.weak(tr("The host shows its key in the window Known computers."));
            } else {
                ui.label(RichText::new(&code).monospace().size(22.0).strong());
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Join")).clicked() {
                    answer = Some(true);
                }
                if ui.button(tr("Cancel")).clicked() {
                    answer = Some(false);
                }
            });
        });
        if answer.is_none() && modal.should_close() {
            answer = Some(false);
        }
        match answer {
            Some(true) => {
                if let Some(session) = self.session_of(project) {
                    session.confirm_host(&host.key);
                }
            }
            Some(false) => ctx.data_mut(|d| {
                d.insert_temp(id, true);
            }),
            None => {}
        }
    }

    /// The users and computers met over a project folder on a share and the readers the hosted
    /// project lets in without asking, each removable ([`Cmd::KnownComputers`]).
    fn known_computers_window(&mut self, ctx: &egui::Context) {
        use openecraft_core::store::share::peer::{self, KnownPeers};
        let id = egui::Id::unique(super::commands_ui::KNOWN_COMPUTERS);
        let mut open = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        if !open {
            return;
        }
        let dir = peer::device_dir();
        let known = dir.map_or(Ok(KnownPeers::default()), KnownPeers::load);
        let (mut remove, mut forget, mut end) = (None, None, None);
        egui::Window::new(tr("Known computers")).id(id).open(&mut open).collapsible(false).show(ctx, |ui| {
            if let Ok(device) = peer::device() {
                ui.label(tr("The key of this computer, for others to compare:"));
                ui.add(egui::Label::new(RichText::new(device.public()).monospace()).selectable(true));
                if let Some(why) = peer::device_problem() {
                    ui.colored_label(crate::style::error(), tr_fmt!("The key of this computer cannot be kept, so it is another one in each run: {}", why));
                }
                ui.separator();
            }
            match &known {
                Ok(known) if known.users.is_empty() => _ = ui.weak(tr("No computer was met yet.")),
                Ok(_) => {}
                Err(e) => _ = ui.colored_label(crate::style::error(), tr_fmt!("The list of known computers cannot be read: {}", openecraft_i18n::io_error(e))),
            }
            for user in known.iter().flat_map(|known| &known.users) {
                ui.horizontal(|ui| {
                    ui.strong(&user.user);
                    if ui.small_button(tr("Remove user")).clicked() {
                        remove = Some((user.user.clone(), None));
                    }
                });
                for key in &user.keys {
                    ui.horizontal(|ui| {
                        ui.label(tr_fmt!("{}, met {} to {}", key.computer, openecraft_parts::date_from_unix(key.first / 1000), openecraft_parts::date_from_unix(key.last / 1000)));
                        ui.weak(RichText::new(key.key.get(..16).unwrap_or_default()).monospace()).on_hover_text(&key.key);
                        if ui.small_button(tr("Remove key")).clicked() {
                            remove = Some((user.user.clone(), Some(key.key.clone())));
                        }
                    });
                }
            }
            let editors = self.session.editors();
            if !editors.is_empty() {
                ui.separator();
                ui.strong(tr("Editors let in now"));
                for editor in editors {
                    ui.push_id(editor.id(), |ui| {
                        ui.horizontal(|ui| {
                            ui.label(format!("{} ({})", editor.peer.user, editor.peer.computer));
                            ui.weak(RichText::new(editor.peer.key.get(..16).unwrap_or_default()).monospace()).on_hover_text(&editor.peer.key);
                            if ui.small_button(tr("End editing")).on_hover_text(tr("The program changes the project no more until you let it in again")).clicked() {
                                end = Some(editor.clone());
                            }
                        });
                    });
                }
            }
            let readers = self.session.remembered_readers();
            if !readers.is_empty() {
                ui.separator();
                ui.strong(tr("Readers let in without asking"));
                for reader in readers {
                    ui.horizontal(|ui| {
                        ui.label(format!("{} ({})", reader.user, reader.computer));
                        if ui.small_button(tr("Forget")).clicked() {
                            forget = Some(reader.key.clone());
                        }
                    });
                }
            }
        });
        if let (Some((user, key)), Some(dir)) = (remove, dir) {
            let changed = KnownPeers::change(dir, |known| match key {
                Some(key) => known.remove_key(&key),
                None => known.remove_user(&user),
            });
            if let Err(e) = changed {
                self.notify_error(ctx, tr_fmt!("Saving failed: {}", e));
            }
        }
        if let Some(key) = forget {
            if let Err(e) = self.session.forget_reader(&key) {
                self.notify_error(ctx, tr_fmt!("Saving failed: {}", e));
            }
        }
        if let Some(editor) = end {
            self.session.end_editor(&editor);
        }
        ctx.data_mut(|d| d.insert_temp(id, open));
    }

    /// Asks for the folder of a split project whose index was picked in the browser
    /// (a picker opens only on a click).
    fn pick_folder_window(&mut self, ctx: &egui::Context) {
        let Some((index, start)) = self.pick_folder.clone() else { return };
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("pick_project_folder")).show(ctx, |ui| {
            ui.set_width(380.0);
            let manifest = openecraft_core::store::layout::is_manifest(std::path::Path::new(&index));
            ui.label(if manifest {
                tr_fmt!("{} belongs to a project folder. Choose that folder: the browser asks to read its files, keeps a copy of the project in its own file system and opens it there. The folder on your computer stays as it is.", crate::io::short_name(&index))
            } else {
                tr_fmt!("{} belongs to a split project, a folder of files. Choose that folder to open the project; the browser asks to read its files.", crate::io::short_name(&index))
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Choose folder…")).clicked() {
                    answer = Some(true);
                }
                if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    answer = Some(false);
                }
            });
        });
        if let Some(choose) = answer {
            self.pick_folder = None;
            if choose {
                let name = index.clone();
                if openecraft_core::store::layout::is_manifest(std::path::Path::new(&index)) {
                    // Every file of the project folder: it is copied whole.
                    self.io.open_folder(ctx, crate::io::Purpose::Project, &index, start, move |paths| crate::browser_projects::picked_files(crate::io::short_name(&name), paths).map(|picked| picked.into_iter().map(|(at, _)| at).collect()).unwrap_or_default());
                } else {
                    self.io.open_folder(ctx, crate::io::Purpose::Project, &index, start, move |paths| crate::io::folder_files(&name, paths));
                }
            }
            // The picker took the folder to start at already.
            self.release_handles();
        }
    }

    /// Asks before a page with contents is deleted.
    fn delete_page_window(&mut self, ctx: &egui::Context) {
        let Some((id, items)) = self.confirm_delete_page else { return };
        let Some(page) = self.session.prj.pages.iter().position(|p| p.id == id) else {
            self.confirm_delete_page = None;
            return;
        };
        let name = self.session.prj.pages[page].name.clone();
        // Counted again while the drawn fields are loaded (the page may have changed since the command,
        // by a merge or an agent); otherwise the count of the command.
        let items = self.session.page_items_ready(page).unwrap_or(items);
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("confirm_delete_page")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(if items == 1 { tr_fmt!("Delete page {}? It holds 1 item.", name) } else { tr_fmt!("Delete page {}? It holds {} items.", name, items) });
            ui.weak(tr("Undo brings the page back."));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Delete page")).clicked() {
                    answer = Some(true);
                }
                if ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    answer = Some(false);
                }
            });
        });
        if let Some(delete) = answer {
            self.confirm_delete_page = None;
            if delete && self.session.may_delete_page(page, self.page_kept(page)) {
                self.delete_page(ctx, page);
            }
        }
    }

    /// Project properties: drawn on copies of the project's fields, then what the user typed is an edit that stays
    /// open and a click or a choice is one undo step (`project_step`).
    pub(super) fn project_properties_window(&mut self, ctx: &egui::Context) {
    if self.show_project {
        let (window, esc) = self.dialogs.window(ctx, tr("Project properties"), "project_properties", None);
        let mut open = !esc;
        let prj_tb_names = openecraft_core::forms::names(&self.session.prj);
        let mut choose_logo = false;
        let cover_page = self.session.prj.pages.iter().position(|p| p.kind == PageKind::Cover).unwrap_or(0);
        let cover_place = openecraft_core::render::cover_logo_place(&self.session.prj, &openecraft_core::frame::of_page(&self.session.prj, cover_page));
        let mut info = self.session.prj.info.clone();
        let mut grid = self.session.prj.grid.clone();
        let mut steps = Vec::new();
        window.open(&mut open).default_width(520.0).min_width(360.0).show(ctx, |ui| {
            egui::Grid::new("prj").num_columns(2).show(ui, |ui| {
                info_rows(ui, &mut info);
                ui.label(tr("Logo")).on_hover_text(tr("Shown on the cover page and by the image elements of title blocks that show the project logo"));
                ui.horizontal(|ui| {
                    match &info.logo {
                        Some(logo) => ui.label(&logo.file.name),
                        None => ui.weak(tr("None")),
                    };
                    if ui.button(tr("Choose image…")).clicked() {
                        choose_logo = true;
                    }
                    if info.logo.is_some() && icons::text_button(ui, Icon::Delete, tr("Remove")).clicked() {
                        steps.push(ProjectStep::RemoveLogo);
                    }
                });
                ui.end_row();
                if info.logo.is_some() {
                    ui.label(tr("Logo on the cover page"));
                    ui.vertical(|ui| {
                        let mut own = info.cover_logo.is_some();
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut own, false, tr("Above the project name"));
                            ui.selectable_value(&mut own, true, tr("Own place"));
                        });
                        if own != info.cover_logo.is_some() {
                            steps.push(ProjectStep::CoverLogo(own.then_some(cover_place)));
                        }
                        if let Some(c) = &mut info.cover_logo {
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut c.x).speed(0.5).prefix("x ").suffix(" mm"));
                                ui.add(egui::DragValue::new(&mut c.y).speed(0.5).prefix("y ").suffix(" mm"));
                            })
                            .response
                            .on_hover_text(tr("From the top left corner of the drawing area"));
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut c.width).speed(0.5).range(1.0..=2000.0).clamp_existing_to_range(false).prefix("↔ ").suffix(" mm"));
                                ui.add(egui::DragValue::new(&mut c.height).speed(0.5).range(1.0..=2000.0).clamp_existing_to_range(false).prefix("↕ ").suffix(" mm"));
                            })
                            .response
                            .on_hover_text(tr("The logo is fitted into this area keeping its aspect ratio"));
                        }
                    });
                    ui.end_row();
                }
                ui.label(tr("Title block"));
                let forms = &self.session.prj.forms;
                let current = if forms.default_title_block.is_empty() { openecraft_core::forms::STANDARD.to_string() } else { forms.default_title_block.clone() };
                egui::ComboBox::from_id_salt("prjtb").selected_text(&current).show_ui(ui, |ui| {
                    for n in prj_tb_names.iter().cloned() {
                        let title = openecraft_canvas::with_standard(&self.session.prj, "title_block", &n, n.clone());
                        if ui.selectable_label(n == current, title).clicked() && n != current {
                            steps.push(ProjectStep::TitleBlock(n));
                        }
                    }
                });
                ui.end_row();
            });
            ui.separator();
            // A country or an operator chosen is a step; the site and the reserve are typed.
            let chosen = (grid.country.clone(), grid.operator.clone());
            super::wizard_ui::grid_connection(ui, &mut grid);
            if (grid.country.clone(), grid.operator.clone()) != chosen {
                steps.push(ProjectStep::Grid(Box::new(std::mem::replace(&mut grid, self.session.prj.grid.clone()))));
            }
            ui.separator();
            // The list fills the height the user gives the dialog (at least a few rows)
            // and scrolls; the slack below keeps the window from growing with it.
            let height = (ui.available_height() - 2.0 * ui.spacing().interact_size.y).max(PROPERTY_LIST_HEIGHT);
            steps.extend(property_list(ui, &mut info.properties, height).into_iter().map(ProjectStep::Property));
        });
        self.show_project = open;
        let opened = [open_info(&mut self.session, info), open_grid(&mut self.session, grid)];
        for e in opened.into_iter().filter_map(Result::err) {
            self.notify_error(ctx, e);
        }
        for step in steps {
            if let Err(e) = project_step(&mut self.session, step) {
                self.notify_error(ctx, e);
            }
        }
        if choose_logo {
            self.io.open(ctx, crate::io::Purpose::Logo);
        }
    }

    }

    /// The part selection and the small dialogs of the tools (they stay windows).
    pub(super) fn parts_management_and_part_selection_window(&mut self, ctx: &egui::Context) {
        // Closed, the selection draws nothing; open, it only reads the project and the chosen part is a step.
        if self.parts_ui.selector_open() {
            if let Some(c) = self.parts_ui.selector(ctx, &self.parts_db, &self.session.prj) {
                // Picked for devices that do not exist yet: the dialog takes it.
                if let Some(d) = self.new_device.as_mut().filter(|d| d.picking) {
                    d.take_part(&self.session.prj, &self.parts_db, &c.number);
                    return self.small_windows(ctx);
                }
                let done = match (c.place, &c.terminals, &c.replace) {
                    (Some(at), ..) => openecraft_panes::app::bill_ui::replace_at(&mut self.session, &self.plugins, &self.parts_db, at, &c.number),
                    _ if c.area.is_some() => c.area.map_or(Ok(()), |(id, designations)| set_area_part(&mut self.session, &self.parts_db, &c.tag, id, &c.number, designations)),
                    (None, Some(t), _) => set_terminal_part(&mut self.session, &self.parts_db, &c.tag, t.ids.as_deref(), Some(&c.number)).map(|note| {
                        if let Some(note) = note {
                            self.notify_warning(ctx, note);
                        }
                    }),
                    (None, None, Some(old)) => replace_part(&mut self.session, &self.parts_db, &c.tag, old, &c.number),
                    (None, None, None) => assign_part(&mut self.session, &self.parts_db, &c.tag, &c.number, &c.accessories),
                };
                if let Err(e) = done {
                    self.notify_error(ctx, e);
                }
            }
        }
        self.small_windows(ctx);
    }

    /// The small dialogs of the tools.
    fn small_windows(&mut self, ctx: &egui::Context) {
        if let Some(d) = &mut self.new_device {
            d.picking &= self.parts_ui.selector_open();
        }
        self.new_device_window(ctx);
        self.function_texts_window(ctx);
        self.rename_device_window(ctx);
        self.rename_cable_window(ctx);
        self.cable_generation_window(ctx);
        self.cable_numbering_window(ctx);
        self.cable_selection_window(ctx);
        self.replace_symbol_window(ctx);
        self.format_window(ctx);
        self.released_window(ctx);
        self.switched_off_windows(ctx);
        self.parts_import_window(ctx);
        self.part_classes_window(ctx);
        self.bug_report_window(ctx);
        self.numbering_windows(ctx);
        self.maintenance_window(ctx);
        self.arrange_windows(ctx);
        self.copied_folder_window(ctx);
        self.copy_project_window(ctx);
        self.rescue_window(ctx);
        self.git_clone_window(ctx);
        self.save_macro_dialog(ctx);
        self.new_strip_dialog(ctx);
        self.generate_terminals_dialog(ctx);
        self.optimize_terminals_dialog(ctx);
        self.macro_properties_dialog(ctx);
        self.poles_dialog(ctx);
        self.save_template_window(ctx);
        self.plugins_windows(ctx);
        self.properties_float_window(ctx);
        self.settings_window(ctx);
        self.command_search_window(ctx);
        self.command_menu_window(ctx);
        self.floating_panes(ctx);
    }

    /// Page properties asked for a page (navigator, page tabs, properties): that page
    /// is opened and the pane shows it.
    pub(super) fn page_properties_request(&mut self) {
        if let Some(pi) = self.page_props.take() {
            if pi != self.session.page {
                self.goto_page(pi, 0);
            }
            self.show_pane(Pane::Tool(ToolPane::PageProperties));
        }
    }

    /// Takes the next key press (with modifiers) as the shortcut of the binding being
    /// recorded; Esc cancels. Key presses do not reach the editor meanwhile.
    pub(super) fn record_shortcut(&mut self, ctx: &egui::Context) {
        let Some(id) = self.recording else { return };
        let pressed = ctx.input_mut(|i| {
            let key = i.events.iter().find_map(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                _ => None,
            });
            i.events.retain(|e| !matches!(e, egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_)));
            key
        });
        match pressed {
            Some((Key::Escape, m)) if m.is_none() => self.recording = None,
            Some((key, m)) => {
                let s = Shortcut { command: m.command, shift: m.shift, alt: m.alt, key };
                self.editor.shortcuts.set(id, vec![s]);
                self.recording = None;
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests;
