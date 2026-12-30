use super::{App, Deferred};
use crate::assistant::programs::{Asker, Program, Ran};
use crate::assistant::{refuse, External, DEFAULT_PORT};
use egui::RichText;
use openecraft_assistant::agent::{self, Allow, Mode};
use openecraft_assistant::host::{editor_effect, editor_offer, EditorHost, Host, Workspace};
use openecraft_assistant::provider::Kind;
use openecraft_assistant::{mcp, program};
use openecraft_api::output::RUN_CODE;
use openecraft_api::{Command, Effect, Plugins};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_shell::dock::{Pane, ToolPane};
use openecraft_core::model::Project;
use openecraft_ui::icons::{self, Icon};
use crate::session::Session;
use serde_json::{json, Map, Value};
pub(crate) use openecraft_panes::app::assistant_ui::*;

/// The open project for the tools of the assistant and of agents: a tool that reads writes
/// nothing, one that changes the project is one undo step named after it and made by an agent
/// (`Origin::Mcp`), one that fails changes nothing. The flag: the user is in the middle of an edit
/// (a drag, a field typed in), which `undo` and `redo` of an agent must not throw away. The end of the program
/// (`run_code`) that ran beside the window, which the call of it answers with.
pub(super) struct Tools<'a>(pub &'a mut Session, pub bool, pub Option<Ran>);

impl Workspace for Tools<'_> {
    fn project(&self) -> &Project {
        &self.0.prj
    }

    fn read(&mut self, f: &mut dyn FnMut(&mut Project) -> Result<Value, String>) -> Result<Value, String> {
        f(&mut Project::clone(&self.0.prj))
    }

    fn run_command(&mut self, plugins: &Plugins, command: &Command, args: &Map<String, Value>) -> Result<Value, String> {
        self.0.run_command(plugins, command, openecraft_core::engine::Origin::Mcp, args)
    }

    fn run_batch(&mut self, plugins: &Plugins, batch: &openecraft_api::Batch) -> Result<Vec<Value>, String> {
        self.0.run_batch(plugins, batch, openecraft_core::engine::Origin::Mcp)
    }

    fn run_code(&mut self, plugins: &Plugins, code: &str, dry_run: bool, offer: &openecraft_assistant::host::Offer, read_only: bool) -> Result<Value, String> {
        if let Some(ran) = self.2.take() {
            return self.take_program(ran);
        }
        let tools = openecraft_assistant::host::project_tools(plugins);
        let mut check = |_: &Project, name: &str, args: &mut Map<String, Value>| openecraft_assistant::host::check_program_call(name, args);
        self.0.with_dynamic_batch(openecraft_core::engine::Origin::Mcp, RUN_CODE.name, |batch| {
            openecraft_assistant::codemode::run_in_batch(code, dry_run, plugins, &tools, offer, batch, read_only, &mut check, &|| false)
        })
    }

    fn change(&mut self, name: &str, f: &mut dyn FnMut(&mut Project) -> Result<Value, String>) -> Result<Value, String> {
        let mut value = Value::Null;
        super::edit_copy_as(self.0, openecraft_core::engine::Origin::Mcp, name, |prj| {
            value = f(prj)?;
            Ok(())
        })?;
        Ok(value)
    }

    fn sender(&self) -> openecraft_core::store::history::Writer {
        let mut writer = self.0.writer.beside();
        writer.set_origin(openecraft_core::engine::Origin::Mcp);
        writer
    }

    fn folder(&self) -> Option<(openecraft_core::fsys::Fs, std::path::PathBuf)> {
        self.0.wait_folded();
        let manifest = self.0.file_name.as_deref().map(std::path::Path::new).filter(|f| openecraft_core::store::layout::is_manifest(f) && f.is_file())?;
        Some((openecraft_core::fsys::native(), manifest.parent()?.to_path_buf()))
    }

    fn fold(&mut self) -> Result<(), String> {
        self.0.fold_committed();
        if self.0.dirty() {
            return Err("The project folder lacks the last changes of the project (it could not be written, or the user has not agreed to its newer file format), so its library history is out of date: ask the user to save the project in the editor, then try again".into());
        }
        Ok(())
    }

    fn note_sync(&mut self, notes: Vec<openecraft_core::store::history::Synced>) {
        self.0.note_sync(notes);
    }

    fn library_files(&mut self) -> Result<openecraft_core::store::library_watch::LibraryFiles, String> {
        if self.1 {
            return Err("The user is editing the project in the editor right now: try apply_library_files again once the edit is done".into());
        }
        self.0.check_library(openecraft_core::engine::Origin::Mcp).ok_or_else(|| "The project is not in a project folder on this computer, or an edit is open: its library files cannot be read back now".to_string())
    }

    fn undo(&mut self, rest: bool) -> Result<Value, String> {
        self.settle()?;
        let next = self.0.history.next_undo().map(|t| (t.origin, t.command.clone()));
        let can = agents_step(next, "take back")?;
        if let Some(why) = self.0.history.next_undo().and_then(|t| openecraft_core::signoff::moved(&self.0.prj, &t.inverse().ops, true)) {
            return Err(why);
        }
        let refused = self.0.refused.len();
        if can {
            if rest && self.0.can_undo_rest() {
                self.0.undo_rest();
            } else {
                self.0.undo();
            }
        }
        self.moved("undone", can, refused)
    }

    fn redo(&mut self) -> Result<Value, String> {
        self.settle()?;
        let next = self.0.history.next_redo().map(|t| (t.origin, t.command.clone()));
        let can = agents_step(next, "bring again")?;
        if let Some(why) = self.0.history.next_redo().and_then(|t| openecraft_core::signoff::moved(&self.0.prj, &t.ops, true)) {
            return Err(why);
        }
        let refused = self.0.refused.len();
        if can {
            self.0.redo();
        }
        self.moved("redone", can, refused)
    }

    fn editing(&self) -> bool {
        self.1
    }

    fn runs_beside(&self) -> bool {
        openecraft_ui::io::threads()
    }

    fn saving(&self) -> Result<Value, String> {
        let file = self.0.file_name.as_ref().ok_or_else(|| openecraft_assistant::host::NO_FILE.to_string())?;
        Ok(json!({ "file": file, "unsaved": self.0.dirty() }))
    }

    fn about(&self) -> Map<String, Value> {
        let s = &self.0;
        [("file", json!(s.file_name)), ("unsaved", json!(s.dirty())), ("can_undo", json!(self.can_undo())), ("can_redo", json!(s.history.can_redo()))].into_iter().map(|(k, v)| (k.to_string(), v)).collect()
    }
}

/// Whether there is a step for `undo` or `redo` of an agent: only one an agent made (`Origin::Mcp`); a step of
/// the user is the user's to take back.
fn agents_step(next: Option<(openecraft_core::engine::Origin, String)>, verb: &str) -> Result<bool, String> {
    match next {
        None => Ok(false),
        Some((openecraft_core::engine::Origin::Mcp, _)) => Ok(true),
        Some((_, command)) => {
            let what = if command.is_empty() { "an edit".to_string() } else { command };
            Err(format!("The next step to {verb} was made by the user in the editor ({what}): an agent takes back and brings again only its own steps"))
        }
    }
}

impl Tools<'_> {
    /// Makes what a program changed on its copy of the project one undo step, beside the edits made meanwhile.
    fn take_program(&mut self, ran: Ran) -> Result<Value, String> {
        let (value, next) = ran.result.map_err(|(kind, e)| openecraft_api::coded(kind, e))?;
        let Some(made) = next else { return Ok(value) };
        // `App::programs_frame` merged it with the edits made meanwhile.
        if self.0.prj.generation() != ran.generation {
            return Err("The project changed while the program ran, so nothing of it was applied: run it again".into());
        }
        let next = made.next;
        self.change(RUN_CODE.name, &mut |prj| {
            *prj = next.clone();
            Ok(Value::Null)
        })?;
        Ok(value)
    }

    /// Whether there is a step to take back; not the notice of a cleaned history ([`Session::can_undo`]), which is for the user.
    fn can_undo(&self) -> bool {
        self.0.history.can_undo() || self.0.has_open_ops()
    }

    /// Before `undo` or `redo`: no edit of the user still open; a finished one becomes its own step first.
    fn settle(&mut self) -> Result<(), String> {
        if self.1 || self.0.has_open_ops() {
            return Err("The user is editing the project in the editor right now: try undo or redo again once the edit is done".into());
        }
        self.0.commit(true);
        Ok(())
    }

    /// The answer of `undo` or `redo`: whether there was a step (`done`), or why the history refused it.
    fn moved(&mut self, done: &str, can: bool, refused: usize) -> Result<Value, String> {
        if self.0.refused.len() > refused {
            // The refusal stays in the session too, which shows it as for the editor's own undo.
            return Err(self.0.refused[refused..].join("\n"));
        }
        Ok(json!({ done: can, "can_undo": self.can_undo(), "can_redo": self.0.history.can_redo() }))
    }
}

/// The code of a call of `run_code` and whether it is a dry run; `None` for a call without code, which fails at once.
fn program_of(args: &Map<String, Value>) -> Option<(String, bool)> {
    Some((args.get("code")?.as_str()?.to_string(), args.get("dry_run").and_then(Value::as_bool).unwrap_or_default()))
}

/// What the tools of a host did: changed the project, moved in its undo history.
#[derive(Clone, Copy)]
struct Changed {
    project: bool,
    undone: bool,
}

/// What the tools of the editor asked of the window: a page and items to show, page tabs to
/// close, a save of the project.
#[derive(Default)]
struct Wanted {
    show: Option<(usize, Vec<u64>)>,
    closed: Vec<u64>,
    save: bool,
}

/// What the calls on `host` did and asked of the window.
fn outcome(host: &mut EditorHost) -> (Changed, Wanted) {
    let changed = Changed { project: host.project.changed, undone: host.project.undone };
    (changed, Wanted { show: host.show.take(), closed: std::mem::take(&mut host.closed), save: std::mem::take(&mut host.save) })
}

impl App {
    /// Every frame: the answers of the model, the tool calls, the next request and the
    /// messages of agents through the endpoint.
    pub(super) fn assistant_frame(&mut self, ctx: &egui::Context) {
        let key = self.session.file_name.clone().unwrap_or_else(|| crate::assistant::UNSAVED.to_string());
        self.assistant.follow_project(ctx, &key);
        self.assistant.poll();
        self.assistant.follow_endpoint(ctx);
        let (page, selection) = self.agent_view();
        let busy = self.input_busy(ctx);
        let tabs = self.ordered_page_tabs();
        self.name_program(None);
        let a = &mut self.assistant;
        let (changed, wanted) = {
            let mut work = Tools(&mut self.session, busy, None);
            let mut host = EditorHost::new(&self.plugins, &mut work, page, selection).with_tabs(tabs);
            let offer = editor_offer();
            a.agent.advance(&mut host, &offer, &a.settings.approvals);
            if a.agent.busy() && !a.agent.streaming() && a.agent.waiting().is_none() {
                match a.settings.provider().cloned() {
                    Some(p) if p.kind.program().is_some() => {
                        let lang = openecraft_i18n::lang();
                        let instructions = agent::system(program::INSTRUCTIONS, a.agent.mode, &format!("{} ({})", lang.native_name(), lang.code()));
                        if let Some((input, session)) = a.agent.program_request(p.kind, &instructions) {
                            a.start_program(ctx, &p, input, session);
                        }
                    }
                    Some(p) => {
                        let tools = a.agent.tools(&host, &offer);
                        let lang = openecraft_i18n::lang();
                        let system = agent::system(&host.instructions(), a.agent.mode, &format!("{} ({})", lang.native_name(), lang.code()));
                        let key = a.key(&p.id).to_string();
                        if let Some(req) = a.agent.request(&p, &key, &system, &tools) {
                            a.send(ctx, req);
                        }
                    }
                    None => {
                        a.agent.stop();
                        a.agent.notice = Some(tr("Connect an AI service in the settings first.").to_string());
                    }
                }
            }
            outcome(&mut host)
        };
        // What the tools showed is applied after this frame: the next calls see it already.
        let shown = wanted.show.clone();
        self.assistant_changed(ctx, changed, wanted);
        let mut view = shown.unwrap_or_else(|| self.agent_view());
        let busy = self.assistant.agent.busy();
        if !busy && self.assistant.running {
            self.assistant.running = false;
            self.session.commit(true);
            self.assistant.keep_chat();
        }
        self.endpoint_frame(ctx, &mut view);
        self.program_frame(ctx, &mut view);
        self.programs_frame(ctx, &mut view);
    }

    /// The tools changed the project or want to show something, close page tabs or save the project.
    fn assistant_changed(&mut self, ctx: &egui::Context, changed: Changed, wanted: Wanted) {
        if changed.undone {
            // As the undo of the editor: no gesture goes on over steps taken back, no pane reads the analysis before.
            self.editor.cancel();
            self.session.refresh_analysis(&self.plugins);
        }
        if changed.project {
            self.session.commit(true);
            self.find_ui.clear_results();
            ctx.request_repaint();
        }
        if !wanted.closed.is_empty() {
            let current = self.session.prj.pages.get(self.session.page).map(|p| p.id);
            self.page_tabs.retain(|t| !wanted.closed.contains(t));
            // The page whose tab closed is left at once, before its tab would be opened again for it.
            if let (Some((page, _)), true) = (&wanted.show, current.is_some_and(|c| wanted.closed.contains(&c))) {
                self.turn_page(*page, 0);
            }
        }
        if let Some((page, ids)) = wanted.show {
            self.deferred.push(Deferred::Select(page, ids));
        }
        if wanted.save {
            self.save(ctx, false);
            // The agent may read the files next.
            self.finish_saves(ctx);
            self.session.wait_for_host(std::time::Duration::from_secs(5));
        }
    }

    /// The messages of agents through the endpoint: changes wait for the user unless
    /// they are allowed.
    fn endpoint_frame(&mut self, ctx: &egui::Context, view: &mut (usize, Vec<u64>)) {
        let incoming = self.assistant.endpoint.as_ref().map(|e| e.poll()).unwrap_or_default();
        for inc in incoming {
            let asks = mcp::called(&inc.message).and_then(|(tool, args)| {
                let effect = self.tool_effect(&tool, &args);
                let a = &self.assistant;
                let approvals = &a.settings.approvals;
                let allowed = effect == Effect::Read || a.settings.endpoint_trusted || approvals.everything || approval_names(&self.session.prj, &self.plugins, &tool, &args).iter().all(|n| approvals.always.contains(n) || a.external_allowed.contains(n));
                (!allowed).then_some((tool, args))
            });
            match asks {
                Some((tool, args)) => {
                    self.assistant.external.push_back(External { incoming: inc, tool, args });
                    self.show_pane(Pane::Tool(ToolPane::Assistant));
                    self.notify(ctx, tr("An AI agent asks to change the project: see the AI assistant."));
                }
                None => self.run_external(ctx, inc, view, Asker::Agent),
            }
        }
    }

    /// What a tool of the editor's MCP offer does: read, or change the project.
    fn tool_effect(&self, tool: &str, args: &Map<String, Value>) -> Effect {
        editor_effect(&self.plugins, &self.session.prj, tool, args).unwrap_or(Effect::Read)
    }

    /// The calls of the agent program running a request: changes as those of the
    /// assistant (never in Ask mode, otherwise once allowed).
    fn program_frame(&mut self, ctx: &egui::Context, view: &mut (usize, Vec<u64>)) {
        let incoming = self.assistant.program_endpoint.as_ref().map(|e| e.poll()).unwrap_or_default();
        for inc in incoming {
            let change = mcp::called(&inc.message).and_then(|(tool, args)| {
                (self.tool_effect(&tool, &args) != Effect::Read).then_some((tool, args))
            });
            let a = &self.assistant;
            match change {
                Some(_) if a.agent.mode == Mode::Ask => {
                    refuse(inc, openecraft_api::ErrorKind::Refused, "This tool changes the project, which the assistant may not do in Ask mode; the user can switch to Agent mode.");
                }
                Some((tool, args)) if !(a.settings.approvals.everything || approval_names(&self.session.prj, &self.plugins, &tool, &args).iter().all(|n| a.settings.approvals.always.contains(n) || a.agent.allowed(n))) => {
                    self.assistant.program_waiting.push_back(External { incoming: inc, tool, args });
                }
                _ => self.run_external(ctx, inc, view, Asker::ChatProgram),
            }
        }
    }

    /// Runs the call of an agent: a program (`run_code`) beside the window, answered when it ends, everything else at once.
    fn run_external(&mut self, ctx: &egui::Context, inc: openecraft_assistant::endpoint::Incoming, view: &mut (usize, Vec<u64>), from: fn(openecraft_assistant::endpoint::Incoming) -> Asker) {
        let program = mcp::called(&inc.message).filter(|(tool, _)| tool == RUN_CODE.name && openecraft_ui::io::threads());
        match program.and_then(|(_, args)| program_of(&args)) {
            Some((code, dry_run)) => {
                self.assistant.programs.push(Program { from: from(inc), project: self.current, code, dry_run });
                ctx.request_repaint();
            }
            None => self.answer_external(ctx, inc, view, None),
        }
    }

    /// The programs of agents: takes the one that ended and starts the next.
    fn programs_frame(&mut self, ctx: &egui::Context, view: &mut (usize, Vec<u64>)) {
        let call = self.assistant.agent.beside().and_then(|c| program_of(&c.args));
        if let Some((code, dry_run)) = call.filter(|_| !self.assistant.programs.of_chat()) {
            self.assistant.programs.push(Program { from: Asker::Chat, project: self.current, code, dry_run });
        }
        if let Some((from, ran)) = self.assistant.programs.take() {
            // Another project may be in front by now: the result goes to the one the program ran on.
            if ran.project == self.current || self.session_of(ran.project).is_none() {
                self.program_result(ctx, from, ran, view);
            } else {
                self.with_project(ran.project, |app| {
                    let mut view = app.agent_view();
                    app.program_result(ctx, from, ran, &mut view);
                });
            }
        }
        if let Some(project) = self.assistant.programs.due() {
            let approvals = self.assistant.settings.approvals.clone();
            let allowed = move |name: &str| approvals.everything || approvals.always.contains(name);
            self.with_project(project, |app| {
                app.session.commit(true);
                let (prj, generation) = (Project::clone(&app.session.prj), app.session.prj.generation());
                app.assistant.programs.start(ctx, app.plugins.clone(), prj, generation, allowed);
            });
        }
    }

    /// The program ended on the project in `session`: what it made is applied, or merged first with the edits made meanwhile.
    fn program_result(&mut self, ctx: &egui::Context, from: Asker, ran: Ran, view: &mut (usize, Vec<u64>)) {
        match ran {
            Ran { result: Ok((value, Some(made))), project, generation } => {
                // An edit still open is a step of its own before the program's.
                self.session.commit(true);
                let now = self.session.prj.generation();
                if now == generation {
                    self.program_ended(ctx, from, Ran { result: Ok((value, Some(made))), project, generation }, view);
                } else {
                    self.assistant.programs.merge(ctx, from, value, made, Project::clone(&self.session.prj), (project, now));
                }
            }
            ran => self.program_ended(ctx, from, ran, view),
        }
    }

    /// Pauses the program that runs, or lets it go on.
    pub(super) fn pause_program(&mut self, ctx: &egui::Context, pause: bool) {
        if pause {
            self.assistant.programs.pause();
        } else {
            self.assistant.programs.resume();
        }
        ctx.request_repaint();
    }

    /// Stops the program that runs; its agent is told, the next one starts.
    pub(super) fn stop_program(&mut self, ctx: &egui::Context) {
        if let Some((from, ran)) = self.assistant.programs.stop() {
            let mut view = self.agent_view();
            self.program_ended(ctx, from, ran, &mut view);
            self.notify(ctx, tr("The program of the AI agent was stopped; it changed nothing."));
            ctx.request_repaint();
        }
    }

    /// Names who makes the next steps of an agent in the record of changed check settings: the client of the endpoint that
    /// sent `message`, as far as it says its name, else the provider of the chat.
    fn name_program(&mut self, message: Option<&Value>) {
        let name = match message {
            Some(message) => mcp::client_name(message).map_or_else(|| "MCP".to_string(), |client| format!("MCP ({client})")),
            None => self.assistant.settings.provider().map_or_else(|| "AI assistant".to_string(), |p| format!("AI assistant ({})", p.name)),
        };
        self.session.history.program = openecraft_core::history::Program { name, person: String::new(), today: Some(openecraft_ui::io::today), ..Default::default() };
    }

    /// Applies what the program changed, answers its agent and tells the user.
    fn program_ended(&mut self, ctx: &egui::Context, from: Asker, ran: Ran, view: &mut (usize, Vec<u64>)) {
        let changes = ran.result.as_ref().ok().filter(|(_, next)| next.is_some()).and_then(|(value, _)| value["changes_count"].as_u64());
        let before = self.session.prj.generation();
        match from {
            Asker::Agent(inc) | Asker::ChatProgram(inc) => self.answer_external(ctx, inc, view, Some(ran)),
            Asker::Chat => {
                let busy = self.input_busy(ctx);
                self.name_program(None);
                let (changed, wanted) = {
                    let mut work = Tools(&mut self.session, busy, Some(ran));
                    let mut host = EditorHost::new(&self.plugins, &mut work, view.0, view.1.clone());
                    self.assistant.agent.finish_beside(&mut host, &editor_offer());
                    outcome(&mut host)
                };
                self.assistant_changed(ctx, changed, wanted);
                ctx.request_repaint();
            }
        }
        if let Some(changes) = changes.filter(|_| self.session.prj.generation() != before) {
            self.notify_ok(ctx, tr_fmt!("A program of the AI agent made {} changes; Undo takes them back in one step.", changes));
        }
    }

    /// Answers the call of an agent on the page and selection of `view`, which follows what the call showed. `ran`: the end
    /// of the program it asked for.
    fn answer_external(&mut self, ctx: &egui::Context, inc: openecraft_assistant::endpoint::Incoming, view: &mut (usize, Vec<u64>), ran: Option<Ran>) {
        let busy = self.input_busy(ctx);
        let page_id = self.session.prj.pages.get(view.0).map(|p| p.id);
        let tabs = self.ordered_page_tabs();
        self.name_program(Some(&inc.message));
        let (reply, changed, wanted) = {
            let mut work = Tools(&mut self.session, busy, ran);
            let mut host = EditorHost::new(&self.plugins, &mut work, view.0, view.1.clone()).with_tabs(tabs);
            let reply = mcp::handle(&mut host, &editor_offer(), &inc.message);
            let (changed, wanted) = outcome(&mut host);
            (reply, changed, wanted)
        };
        inc.answer(reply);
        let shown = wanted.show.clone();
        self.assistant_changed(ctx, changed, wanted);
        self.follow_view(view, page_id, changed, shown);
    }

    /// The page and the selection of agents after a call on `view`, whose page had the id
    /// `page_id`: what the call showed or, after a change or a step taken back, that page where
    /// it is now (also one a call of this frame opened, not shown yet) with the items still on
    /// it; the page of the panes once it is gone.
    fn follow_view(&self, view: &mut (usize, Vec<u64>), page_id: Option<u64>, changed: Changed, shown: Option<(usize, Vec<u64>)>) {
        match shown {
            Some(shown) => *view = shown,
            None if changed.project || changed.undone => {
                let prj = &self.session.prj;
                *view = match page_id.and_then(|id| prj.pages.iter().position(|p| p.id == id)) {
                    Some(page) => {
                        let on = openecraft_core::ops::all_ids(&prj.pages[page]);
                        (page, view.1.iter().copied().filter(|id| on.contains(id)).collect())
                    }
                    None => self.agent_view(),
                };
            }
            None => {}
        }
    }

    /// The page and the selection the tools of agents work on: those of the page pane worked
    /// in or, when it is frozen, those of the page pane that took its last jump (where
    /// open_page and show_items opened a page); only items still on the page.
    pub(super) fn agent_view(&self) -> (usize, Vec<u64>) {
        let jumped = self.stepped_view().filter(|_| self.page_frozen()).and_then(|n| self.views.slots.iter().find(|s| s.view == n));
        let (page, selection) = jumped
            .and_then(|s| self.session.prj.pages.iter().position(|p| p.id == s.page).map(|i| (i, &s.editor.selection)))
            .unwrap_or((self.session.page, &self.editor.selection));
        let page = page.min(self.session.prj.pages.len().saturating_sub(1));
        let on = self.session.prj.pages.get(page).map(openecraft_core::ops::all_ids).unwrap_or_default();
        (page, selection.iter().copied().filter(|id| on.contains(id)).collect())
    }

    /// Opens the assistant with a request about a message of the project check.
    pub(super) fn ask_about_issue(&mut self, issue: &openecraft_core::issue::Issue) {
        let place = issue.target.and_then(|(p, _)| self.session.prj.pages.get(p)).map(openecraft_core::structure::page_full_name);
        let text = match place {
            Some(page) => tr_fmt!("Explain this message of the project check on page {} and how to fix it: {}", page, issue.message()),
            None => tr_fmt!("Explain this message of the project check and how to fix it: {}", issue.message()),
        };
        self.ask_assistant(text);
    }

    /// Opens the assistant with a request; it is sent at once when a service is ready.
    pub(super) fn ask_assistant(&mut self, text: String) {
        self.show_pane(Pane::Tool(ToolPane::Assistant));
        let ready = self.assistant.settings.consent && self.assistant.settings.provider().is_some_and(|p| p.problem().is_none());
        if ready && !self.assistant.agent.busy() {
            send_to_assistant(&mut self.session, &self.plugins, &mut self.assistant, &self.editor.selection, text);
        } else {
            self.assistant.input = text;
        }
    }

    /// Goes back to before the request `at`: the project and the chat. When the project
    /// cannot be restored, the chat, its checkpoints and a running request stay as they are.
    pub(super) fn restore_checkpoint(&mut self, at: usize) {
        let Some(pos) = self.assistant.checkpoints.iter().position(|(i, _)| *i == at) else { return };
        let prj = self.assistant.checkpoints[pos].1.clone();
        // The restore is an undo step of its own.
        if let Err(e) = super::edit_copy(&mut self.session, "restore_checkpoint", |p| {
            *p = prj;
            Ok(())
        }) {
            self.assistant.agent.notice = Some(tr_fmt!("The project could not be restored to before this request: {}", e));
            return;
        }
        self.assistant.stop();
        let text = self.assistant.agent.messages.get(at).map(|m| m.text()).unwrap_or_default();
        self.assistant.agent.truncate(at);
        self.assistant.checkpoints.truncate(pos);
        self.assistant.running = false;
        self.find_ui.clear_results();
        self.assistant.input = text;
        self.assistant.keep_chat();
    }

    /// Does what the user chose in the pane.
    pub(super) fn assistant_asked(&mut self, ctx: &egui::Context, out: AssistantOut) {
        if out.settings {
            self.settings.open_at(super::settings_ui::Node::Assistant);
        }
        if let Some(at) = out.restore {
            self.restore_checkpoint(at);
        }
        if let Some(allow) = out.decision {
            let (page, selection) = self.agent_view();
            let busy = self.input_busy(ctx);
            let tabs = self.ordered_page_tabs();
            self.name_program(None);
            let a = &mut self.assistant;
            let (changed, wanted) = {
                let mut work = Tools(&mut self.session, busy, None);
                let mut host = EditorHost::new(&self.plugins, &mut work, page, selection).with_tabs(tabs);
                a.agent.decide(allow, &mut host, &editor_offer(), &mut a.settings.approvals);
                outcome(&mut host)
            };
            self.assistant_changed(ctx, changed, wanted);
            // A program allowed starts in the next frame.
            ctx.request_repaint();
        }
        if let Some(allow) = out.external {
            self.decide_external(ctx, allow);
        }
        if let Some(allow) = out.program {
            self.decide_program(ctx, allow);
        }
    }

    fn decide_program(&mut self, ctx: &egui::Context, allow: Allow) {
        let Some(e) = self.assistant.program_waiting.pop_front() else { return };
        match allow {
            Allow::Skip => {
                refuse(e.incoming, openecraft_api::ErrorKind::Refused, "The user did not allow this call.");
                return;
            }
            Allow::Chat => approval_names(&self.session.prj, &self.plugins, &e.tool, &e.args).iter().for_each(|n| self.assistant.agent.allow(n)),
            Allow::Always => {
                let names = approval_names(&self.session.prj, &self.plugins, &e.tool, &e.args);
                self.assistant.settings.approvals.always.extend(names);
            }
            Allow::Once => {}
        }
        let mut view = self.agent_view();
        self.run_external(ctx, e.incoming, &mut view, Asker::ChatProgram);
    }

    fn decide_external(&mut self, ctx: &egui::Context, allow: Allow) {
        let Some(e) = self.assistant.external.pop_front() else { return };
        match allow {
            Allow::Skip => {
                refuse(e.incoming, openecraft_api::ErrorKind::Refused, "The user of the editor did not allow this call.");
                return;
            }
            Allow::Chat => {
                let names = approval_names(&self.session.prj, &self.plugins, &e.tool, &e.args);
                self.assistant.external_allowed.extend(names);
            }
            Allow::Always => {
                let names = approval_names(&self.session.prj, &self.plugins, &e.tool, &e.args);
                self.assistant.settings.approvals.always.extend(names);
            }
            Allow::Once => {}
        }
        let mut view = self.agent_view();
        self.run_external(ctx, e.incoming, &mut view, Asker::Agent);
    }

    /// The settings of the assistant: services, approvals and the MCP endpoint.
    pub(super) fn assistant_settings(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.weak(tr("The assistant uses the AI service you connect, with your own key. Keys are kept in the credential store of the system (Windows, macOS) or for this session only; never in the settings or the project."));
        let programs = openecraft_ui::io::has_file_system();
        if programs {
            ui.weak(tr("With a Claude, ChatGPT or Gemini subscription, add its agent program instead of a key: Claude Code, Codex or Gemini CLI, installed on this computer and signed in there. The editor never sees your account; the program reaches the open project only through the tools of the editor, and its changes wait for you as those of the assistant."));
        }
        let mut remove = None;
        let mut load = None;
        let mut check = None;
        let mut keys = Vec::new();
        let with_key: Vec<String> = self.assistant.settings.providers.iter().filter(|p| self.assistant.has_key(&p.id)).map(|p| p.id.clone()).collect();
        for p in self.assistant.settings.providers.iter_mut() {
            openecraft_ui::ui_kit::card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.radio_value(&mut self.assistant.settings.current, p.id.clone(), "");
                    ui.add(openecraft_ui::ui_kit::text_field(ui, &mut p.name, 200.0));
                    ui.weak(tr(p.kind.title()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                            remove = Some(p.id.clone());
                        }
                    });
                });
                if p.kind.program().is_some() {
                    if program_settings(ui, p, self.assistant.checking.contains(&p.id), self.assistant.versions.get(&p.id)) {
                        check = Some(p.id.clone());
                    }
                    return;
                }
                egui::Grid::new(("assistant_provider", &p.id)).num_columns(2).min_col_width(80.0).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label(tr("Address"));
                    ui.add(egui::TextEdit::singleline(&mut p.url).desired_width(ui.available_width().min(360.0)));
                    ui.end_row();
                    ui.label(tr("Model"));
                    ui.horizontal_wrapped(|ui| {
                        egui::ComboBox::from_id_salt(("assistant_models", &p.id)).selected_text(p.model.clone()).width(190.0).show_ui(ui, |ui| {
                            for m in p.models.clone() {
                                ui.selectable_value(&mut p.model, m.clone(), m);
                            }
                        });
                        ui.add(openecraft_ui::ui_kit::text_field(ui, &mut p.model, 150.0));
                        let loading = self.assistant.models_loading.contains(&p.id);
                        if ui.add_enabled(!loading, egui::Button::new(tr("Load models"))).clicked() {
                            load = Some(p.id.clone());
                        }
                        if loading {
                            ui.spinner();
                        }
                    });
                    ui.end_row();
                    if !p.kind.local() || p.kind == Kind::Custom {
                        ui.label(tr("Key"));
                        ui.horizontal_wrapped(|ui| {
                            let has = with_key.contains(&p.id);
                            let (typed, keep) = self.assistant.key_edit.entry(p.id.clone()).or_insert_with(|| (String::new(), openecraft_client::assistant_keys::available()));
                            let hint = if has { tr("(set, type to replace)") } else { tr("API key of the service") };
                            ui.add(egui::TextEdit::singleline(typed).password(true).hint_text(hint).desired_width(210.0));
                            ui.add_enabled(openecraft_client::assistant_keys::available(), egui::Checkbox::new(keep, tr("Keep")))
                                .on_hover_text(tr("Keep the key in the credential store of the system; otherwise it lasts until the editor closes"));
                            if ui.button(tr("Use key")).clicked() {
                                keys.push((p.id.clone(), std::mem::take(typed), *keep));
                            }
                        });
                        ui.end_row();
                    }
                });
                if let Some(e) = self.assistant.models_error.get(&p.id) {
                    ui.label(RichText::new(e).color(crate::style::error()));
                }
                if let Some(problem) = p.problem() {
                    ui.weak(problem);
                }
            });
        }
        for (id, key, keep) in keys {
            self.assistant.set_key(&id, key, keep);
            load = Some(id);
        }
        if let Some(e) = &self.assistant.key_error {
            ui.label(RichText::new(e).color(crate::style::error()));
        }
        if let Some(id) = remove {
            self.assistant.forget_provider(&id);
        }
        if let Some(id) = load {
            self.assistant.load_models(&ctx, &id);
        }
        if let Some(id) = check {
            self.assistant.check_program(&ctx, &id);
        }
        ui.menu_button(tr("Add an AI service"), |ui| {
            for kind in Kind::ALL.into_iter().filter(|k| programs || k.program().is_none()) {
                if ui.button(tr(kind.title())).clicked() {
                    let id = self.assistant.settings.add(kind);
                    if kind.program().is_some() {
                        self.assistant.check_program(&ctx, &id);
                    } else if kind.local() {
                        self.assistant.load_models(&ctx, &id);
                    }
                    ui.close();
                }
            }
        });
        ui.weak(tr("In the browser only services that allow requests from web pages work (Anthropic does; for Ollama set OLLAMA_ORIGINS)."));

        openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::card_header(ui, tr("Changes"));
            let approvals = &mut self.assistant.settings.approvals;
            ui.checkbox(&mut approvals.everything, tr("Run every change of the assistant without asking"))
                .on_hover_text(tr("Each request can still be taken back with one undo or Restore"));
            if !approvals.always.is_empty() {
                ui.weak(tr("Always allowed:"));
                let mut drop = None;
                ui.horizontal_wrapped(|ui| {
                    for t in &approvals.always {
                        if ui.small_button(format!("{} ×", openecraft_api::title(t))).on_hover_text(tr("Ask again before this change")).clicked() {
                            drop = Some(t.clone());
                        }
                    }
                });
                if let Some(t) = drop {
                    approvals.always.remove(&t);
                }
            }
        });

        if openecraft_ui::io::has_file_system() {
            self.endpoint_settings(ui);
        }
    }

    /// The MCP endpoint for agents on this computer.
    fn endpoint_settings(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::card_header(ui, tr("AI agents on this computer (MCP)"));
            ui.weak(tr("Claude Code, Claude Desktop, VS Code, Cursor and other agents can use the project open in the editor through the Model Context Protocol. Only programs on this computer with the token reach it."));
            let s = &mut self.assistant.settings;
            let before = (s.endpoint, s.port);
            ui.checkbox(&mut s.endpoint, tr("Let AI agents use the open project"));
            ui.horizontal(|ui| {
                ui.label(tr("Port"));
                ui.add(egui::DragValue::new(&mut s.port).range(1024..=65535).clamp_existing_to_range(false));
                if s.port != DEFAULT_PORT && ui.small_button(tr("Default")).clicked() {
                    s.port = DEFAULT_PORT;
                }
            });
            ui.checkbox(&mut s.endpoint_trusted, tr("Changes of agents run without asking"));
            if before != (s.endpoint, s.port) {
                self.assistant.endpoint_error = None;
            }
            if let Some(e) = &self.assistant.endpoint_error {
                ui.label(RichText::new(tr_fmt!("The endpoint cannot start: {}", e)).color(crate::style::error()));
            }
            let Some(endpoint) = &self.assistant.endpoint else { return };
            let (url, token) = (endpoint.url(), self.assistant.token.clone());
            ui.label(RichText::new(tr_fmt!("Listening on {}", url)).color(crate::style::ok()));
            let snippets = [
                ("Claude Code", format!("claude mcp add --transport http openecraft {url} --header \"Authorization: Bearer {token}\"")),
                ("VS Code, Cursor (mcp.json)", format!("{{ \"servers\": {{ \"openecraft\": {{ \"type\": \"http\", \"url\": \"{url}\", \"headers\": {{ \"Authorization\": \"Bearer {token}\" }} }} }} }}")),
                (tr("Agents that start a program (Claude Desktop)"), format!("openecraft-cli mcp --attach {url} --token {token}")),
            ];
            for (title, text) in snippets {
                ui.horizontal(|ui| {
                    if icons::button(ui, Icon::Copy, tr("Copy")).clicked() {
                        ctx.copy_text(text.clone());
                    }
                    ui.label(title);
                });
            }
            if ui.button(tr("New token")).on_hover_text(tr("Agents set up with the old token lose access")).clicked() {
                self.assistant.new_token();
            }
        });
    }
}

#[cfg(test)]
mod tests;
