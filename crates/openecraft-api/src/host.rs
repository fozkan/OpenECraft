//! The loaded plugins of a front end and the access to their extensions.

use crate::params::{self, Args};
use crate::{Check, CheckRun, Command, DeviceModel, EventHandler, Exporter, Importer, LetterScheme, Merge, Merger, PlcBackend, Prompt, Registry, Report, ReportStep, ReportSteps, Translator};
use crate::trust::{self, Gate, HeldBack, Verdict};
use crate::{external, is_snake_case, Info, Plugin};
use openecraft_core::engine::{Cause, Ctx, Origin as EngineOrigin};
use openecraft_core::error_kind::{self, ErrorKind};
use openecraft_core::forms::ViewDef;
use openecraft_core::history::{BatchMark, History};
use openecraft_core::model::scripts::{Script, COMMAND_PREFIX};
use openecraft_core::model::Project;
use openecraft_core::signoff;
use openecraft_core::analysis::Analysis;
use openecraft_core::collab::{self, FunctionRight, ProjectRight, Right, Rights};
use openecraft_core::ext::{CheckQueries, ReportSourceFn};
use openecraft_core::issue::{Issue, Severity};
use openecraft_i18n::tr_fmt;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// The parameter every built-in command that changes the project takes: yes to starting the next revision when the
/// edit would change released pages (see [`Plugins::run_txn`]).
pub const START_REVISION: &str = "start_revision";

/// Environment variable with folders of external plugins (separated like `PATH`).
pub const PLUGIN_PATH_VAR: &str = "OPENECRAFT_PLUGINS";

#[derive(Clone, Debug, PartialEq)]
pub enum Origin {
    BuiltIn,
    /// Folder of an external plugin.
    External(PathBuf),
}

#[derive(Clone)]
pub struct Loaded {
    pub info: Info,
    pub origin: Origin,
    pub enabled: bool,
    pub registry: Registry,
    /// The archive the plugin was loaded from ([`Plugins::load_archive`]), to keep it and to hand it to a worker.
    pub archive: Option<std::sync::Arc<trust::Archive>>,
}

/// Looks at a command of a stored script and its arguments before it runs ([`Plugins::step_guard`]).
pub type StepGuard = std::sync::Arc<dyn Fn(&Project, &Command, &mut Map<String, Value>) -> Result<(), String> + Send + Sync>;

/// Commands with their arguments, run as one ([`Plugins::run_batch`]).
pub type Batch = Vec<(Command, Map<String, Value>)>;

/// Where the event handlers of the plugins were last told of the project ([`Plugins::change_event`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Told {
    rev: u64,
    state: u64,
    /// The last log entry told of.
    seq: u64,
}

impl Told {
    /// The project as `history` has it now.
    pub fn at(history: &History) -> Told {
        Told { rev: history.rev, state: history.state(), seq: last_seq(history) }
    }
}

fn last_seq(history: &History) -> u64 {
    history.log().entries().last().map_or(0, |e| e.seq)
}

/// The steps of the log after `told`; all it holds when it was cleared since (a project opened).
fn steps_since(history: &History, told: Told) -> Vec<crate::EventStep> {
    let from = if last_seq(history) < told.seq { 0 } else { told.seq };
    let entries = history.log().entries().iter().filter(|e| e.seq > from);
    let made_here = |e: &openecraft_core::engine::Entry| e.kind == openecraft_core::engine::Kind::Do && e.txn.client == history.client && !e.txn.told_only && !e.txn.ops.iter().any(|op| matches!(op, openecraft_core::engine::Op::Rebase(_)));
    entries.map(|e| crate::EventStep { seq: e.seq, kind: e.kind, origin: e.txn.origin, command: e.txn.command.clone(), cause: e.txn.cause.clone(), operation: e.txn.operation.clone(), made_here: made_here(e) }).collect()
}

/// The most answers of event handlers one after another, each to the step of the one before.
pub const MAX_CHAIN: u32 = 8;

/// The commands an event handler answered, to be run after it ([`Plugins::answered`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub steps: Vec<Value>,
    pub cause: Cause,
}

/// What the event handlers gave: their errors, one per handler, and the edits they ask for, in their order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Heard {
    pub errors: Vec<String>,
    pub answers: Vec<Answer>,
}

impl Heard {
    pub fn is_empty(&self) -> bool {
        self.errors.is_empty() && self.answers.is_empty()
    }
}

/// What a script is remembered by that may run by itself ([`Plugins::trust_trigger`]): all of its definition.
pub fn trigger_key(script: &Script) -> String {
    serde_json::to_string(script).unwrap_or_default()
}

/// The error `e` of the event handler of `id`: a plugin, or a stored script by its command.
pub fn handler_error(id: &str, e: impl std::fmt::Display) -> String {
    match id.strip_prefix(COMMAND_PREFIX) {
        Some(script) => tr_fmt!("Script {}: {}", script, e),
        None => tr_fmt!("Plugin {}: {}", id, e),
    }
}

/// Calls `handlers` ([`Plugins::event_handlers`]) with the part of `event` each subscribes to
/// ([`crate::ProjectEvent::only`]), on the thread of the caller. A plugin is not told of a change its handlers made
/// alone, unless it asks for it.
pub fn tell(handlers: &[(String, EventHandler)], prj: &Project, event: &crate::ProjectEvent) -> Heard {
    let mut heard = Heard::default();
    let seq = event.steps.last().map_or(0, |s| s.seq);
    for (id, h) in handlers {
        // An undo of its step, or a step of the same plugin in another program, is none of its own; that of a script
        // called by hand is, so that it does not run again after its own change.
        let own = |s: &crate::EventStep| s.made_here && s.cause.as_ref().is_some_and(|c| c.plugin == *id);
        if !h.of.own && !event.steps.is_empty() && event.steps.iter().all(own) {
            continue;
        }
        let Some(part) = event.only(&h.of) else { continue };
        // Only a step made here that it is told of for its own sake is answered. A direct edit among them starts anew:
        // someone who goes on editing does not make the chain longer.
        let answerable = event.steps.iter().filter(|s| s.made_here && (h.of.own || !own(s)));
        let depth = answerable.map(|s| 1 + s.cause.as_ref().map_or(0, |c| c.depth)).min();
        match (h.run)(prj, &part) {
            Err(e) => heard.errors.push(handler_error(id, e)),
            Ok(steps) if steps.is_empty() || depth.is_none() => {}
            Ok(_) if depth > Some(MAX_CHAIN) => heard.errors.push(handler_error(id, tr_fmt!("its edits were stopped, {} event handlers answered one another", MAX_CHAIN))),
            Ok(steps) => heard.answers.push(Answer { steps, cause: Cause { plugin: id.clone(), seq, depth: depth.unwrap_or(1) } }),
        }
    }
    heard
}

/// The reports of the enabled plugins ([`Plugins::report_list`]): a job asks them for those of its project
/// on its own thread, since a source of an external plugin gets the whole project and may take its time.
#[derive(Clone, Default)]
pub struct ReportList {
    fixed: Vec<Report>,
    sources: Vec<std::sync::Arc<ReportSourceFn>>,
    steps: ReportSteps,
}

impl ReportList {
    /// The reports for a project: the fixed ones, then those the report sources give for
    /// it ([`Registry::report_source`]). A name already listed is left out, so a
    /// project's report never hides a fixed one.
    pub fn of(&self, prj: &Project) -> Vec<Report> {
        let mut out = self.fixed.clone();
        for r in self.sources.iter().flat_map(|source| source(prj, &self.steps)) {
            if !out.iter().any(|o| o.name == r.name) {
                out.push(r);
            }
        }
        out
    }
}

/// An imperative, open-ended batch transaction on `history` and `prj` (roadmap 2.18 / 2.50):
/// callers interleave reads on the in-flight project with mutating commands, joining every
/// committed step immediately so the whole sequence becomes one undo step and one recompute.
/// Calling [`DynamicBatch::rollback`] reverts every step and restores the prior redo stack.
pub struct DynamicBatch<'a> {
    history: &'a mut History,
    prj: &'a mut Project,
    origin: EngineOrigin,
    sync_ids: bool,
    known: bool,
    mark: BatchMark,
    made: bool,
    kept: Vec<String>,
}

impl<'a> DynamicBatch<'a> {
    pub fn begin(history: &'a mut History, prj: &'a mut Project, origin: EngineOrigin, sync_ids: bool, known: bool) -> DynamicBatch<'a> {
        let mark = history.batch_mark();
        DynamicBatch { history, prj, origin, sync_ids, known, mark, made: false, kept: Vec::new() }
    }

    pub fn project(&self) -> &Project {
        self.prj
    }

    pub fn made(&self) -> bool {
        self.made
    }

    pub fn read(&mut self, f: impl FnOnce(&mut Project) -> Result<Value, String>) -> Result<Value, String> {
        f(self.prj)
    }

    /// Runs a registered plugin command inside the batch: read-only commands read the in-flight
    /// project without creating a history step; mutating commands run via [`Plugins::run_txn`]
    /// and join into the single batch transaction.
    pub fn step_command(&mut self, plugins: &Plugins, command: &Command, args: &Map<String, Value>) -> Result<Value, String> {
        if command.effect == crate::Effect::Read {
            return plugins.run_read(command, self.prj, args);
        }
        let state = self.history.state();
        self.history.set_known(self.known || self.made);
        let ran = plugins.run_txn(command, self.history, self.prj, self.origin, self.sync_ids, args);
        self.history.set_known(false);
        let (value, kept) = ran?;
        self.kept.extend(kept);
        if self.history.state() != state {
            if self.made {
                self.history.join_batch();
            }
            self.made = true;
        }
        Ok(value)
    }

    /// Runs a non-plugin host mutation (e.g. `add_page`, `assign_part`, `set_project_info`)
    /// inside the same batch transaction by diffing against the committed state and joining. The rights of `plugins`
    /// hold for it as for a command.
    pub fn step_change(&mut self, plugins: &Plugins, name: &str, f: impl FnOnce(&mut Project) -> Result<Value, String>) -> Result<Value, String> {
        plugins.may_use(name, crate::Effect::Change)?;
        self.history.program.today = self.history.program.today.or(plugins.today);
        let before = self.prj.clone();
        let state = self.history.state();
        let result = f(self.prj);
        let value = match result {
            Ok(v) => v,
            Err(e) => {
                *self.prj = before;
                return Err(e);
            }
        };
        if let Some(reason) = openecraft_core::model::protection::refused(self.history.committed(), self.prj, name)
            .or_else(|| openecraft_core::placements::refused(self.history.committed(), self.prj))
            .or_else(|| openecraft_core::collab::held::refused(self.history.committed(), self.prj, name))
            .or_else(|| plugins.rights.refused(self.history.committed(), self.prj))
            .or_else(|| crate::removal::ask(plugins.removal_checks(), self.history.committed(), self.prj).refused)
        {
            *self.prj = before;
            return Err(reason);
        }
        let mut ops: Vec<_> = openecraft_core::engine::diff(self.history.committed(), self.prj)
            .into_iter()
            .map(openecraft_core::engine::Op::Typed)
            .collect();
        if let Err(reason) = signoff::settle_step(self.history, self.prj, &mut ops, self.origin, None, plugins.ask(&|p, key| plugins.finding(p, key)), signoff::Way::Step) {
            *self.prj = before;
            return Err(reason);
        }
        if !ops.is_empty() {
            let own = std::mem::replace(&mut self.history.origin, self.origin);
            let done = self.history.track_told(self.prj, ops, name);
            self.history.origin = own;
            if let Err(e) = done {
                *self.prj = before;
                return Err(e);
            }
        }
        if self.history.state() != state {
            if self.made {
                self.history.join_batch();
            }
            self.made = true;
        }
        Ok(value)
    }

    /// Names the joined undo step `name` and returns any `structure_kept` warnings.
    pub fn commit(self, name: &str) -> Vec<String> {
        if self.made {
            self.history.name_last(name);
        }
        self.kept
    }

    /// Reverts every step made in this batch and restores the redo stack from [`DynamicBatch::begin`].
    pub fn rollback(self) {
        if self.made {
            self.history.take_back_batch(self.prj, self.mark);
        }
    }
}

/// A clone shares the lists the built-in commands read (device models, reports, translators, command names).
#[derive(Clone, Default)]
pub struct Plugins {
    loaded: Vec<Loaded>,
    /// Plugins that could not be loaded (message per plugin).
    pub errors: Vec<String>,
    /// Plugins not loaded until the user answers for them.
    pub held_plugins: Vec<HeldBack>,
    /// Command names of the front end itself, which plugins must not take.
    reserved: Vec<String>,
    /// Today's date for a revision a command starts (`start_revision`); the front end sets it, this crate reads no clock.
    pub today: Option<fn() -> String>,
    /// Asks the person at the terminal whether to complete a sign-off (`openecraft_core::signoff`): set by a command line
    /// with a terminal only.
    pub ask_sign_off: Option<fn(&str) -> bool>,
    /// The device models of the enabled plugins, for the built-in simulation.
    models: crate::builtin::simulation::Models,
    /// The reports of the enabled plugins, for the built-in report blocks.
    reports: crate::builtin::reports::Reports,
    /// The rights of the user on the open project (roadmap 4.11); the default allows everything.
    rights: Rights,
    /// The translators of the enabled plugins, for the built-in `machine_translate`.
    translators: crate::builtin::languages::Translators,
    /// The property gallery of the enabled plugins, for the built-in commands of it.
    gallery: crate::builtin::properties::Gallery,
    /// The numbering schemes the enabled plugins offer, for the built-in commands of item numbers.
    numbering: crate::builtin::numbering::Offered,
    /// The commands of the enabled plugins, for the built-in `define_script`.
    known: crate::builtin::scripts::Commands,
    /// The record kinds of the enabled plugins, for the built-in commands of records.
    record_kinds: crate::builtin::records::Kinds,
    /// The limits a front end sets each command of a stored script (roadmap 2.44): what a script calls is only known while it
    /// runs, so the front end cannot look at it before. May change the arguments or refuse the command.
    pub step_guard: Option<StepGuard>,
    /// The stored scripts that may run by themselves ([`Plugins::allow_triggers`]).
    triggers: Vec<String>,
    /// Those allowed as they are defined ([`Plugins::trust_trigger`]).
    trusted: Vec<String>,
    /// The front end asks the user for the scripts of [`Plugins::held_back`]: no message says that they did not run.
    pub asks_for_triggers: bool,
    /// Those the user was told of that they may not, once each as they are defined.
    held_back: std::sync::Arc<std::sync::Mutex<Vec<Script>>>,
}

/// The plugins of `dir`: itself, or its subfolders with a `plugin.json`.
pub fn plugin_dirs(dir: &Path) -> Result<Vec<PathBuf>, String> {
    if dir.join(external::MANIFEST).is_file() {
        return Ok(vec![dir.to_path_buf()]);
    }
    let entries = std::fs::read_dir(dir).map_err(|_| tr_fmt!("Cannot read the plugin folder {}", dir.display()))?;
    let mut dirs: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.join(external::MANIFEST).is_file()).collect();
    dirs.sort();
    Ok(dirs)
}

/// The plugin folders of [`PLUGIN_PATH_VAR`]. The browser has no variables, and `split_paths` panics there.
pub fn env_dirs() -> Vec<PathBuf> {
    let split = |var: std::ffi::OsString| std::env::split_paths(&var).filter(|d| !d.as_os_str().is_empty()).collect();
    std::env::var_os(PLUGIN_PATH_VAR).map(split).unwrap_or_default()
}

impl Plugins {
    /// The built-in plugins.
    pub fn new(reserved: impl IntoIterator<Item = impl Into<String>>) -> Plugins {
        // A format can read them before anything builds an index.
        openecraft_core::references::install();
        let mut p = Plugins { reserved: reserved.into_iter().map(Into::into).collect(), ..Default::default() };
        for plugin in crate::builtin::plugins_with(p.models.clone(), p.reports.clone(), p.translators.clone(), p.known.clone(), p.record_kinds.clone(), p.gallery.clone(), p.numbering.clone()) {
            if let Err(e) = p.add(plugin.as_ref(), Origin::BuiltIn) {
                p.errors.push(e);
            }
        }
        p
    }

    /// Registers a plugin. Fails (and adds nothing) for a duplicate id or name.
    pub fn add(&mut self, plugin: &dyn Plugin, origin: Origin) -> Result<(), String> {
        let info = plugin.info();
        if !is_snake_case(&info.id) {
            return Err(tr_fmt!("Plugin id '{}' is not snake_case", info.id));
        }
        if self.loaded.iter().any(|l| l.info.id == info.id) {
            return Err(tr_fmt!("Plugin {} is loaded twice", info.id));
        }
        let mut registry = Registry::default();
        plugin.register(&mut registry).map_err(|e| tr_fmt!("Plugin {}: {}", info.id, e))?;
        if origin == Origin::BuiltIn {
            // The built-in commands are classified in one table.
            for c in &mut registry.commands {
                c.effect = crate::builtin::effect(&c.name);
                if c.effect == crate::Effect::Change && !c.params.iter().any(|p| p.name == START_REVISION) {
                    c.params.push(params::optional(START_REVISION, params::Kind::Bool, openecraft_i18n::tr_const!("Starts the next revision when the change would edit released pages: they are unlocked and the revision keeps what they look like now")));
                }
                if c.right.is_none() {
                    c.right = crate::builtin::right(&c.name).map(|r| r.name().to_string());
                }
                if c.ctx.is_none() && crate::builtin::TYPED.contains(&c.name.as_str()) {
                    return Err(tr_fmt!("Plugin {}: command {} is listed in builtin::TYPED but has no context body", info.id, c.name));
                }
            }
        }
        if let Some((c, right)) = registry.commands.iter().find_map(|c| c.right.as_ref().filter(|r| FunctionRight::from_name(r).is_none()).map(|r| (c, r))) {
            return Err(tr_fmt!("Plugin {}: command {} needs the right {}, which does not exist", info.id, c.name, right));
        }
        // Without a project a command runs on an empty one that is thrown away: only one that
        // reads may say it needs none, so that no change is lost without a word.
        if let Some(c) = registry.commands.iter().find(|c| !c.needs_project && c.effect != crate::Effect::Read) {
            return Err(tr_fmt!("Plugin {}: command {} needs no project but may change it; only a command with the effect read can run without a project", info.id, c.name));
        }
        let mut seen: Vec<(&str, &str)> = Vec::new();
        for (kind, name) in registry.names() {
            let taken = seen.contains(&(kind, name))
                || self.loaded.iter().any(|l| l.registry.names().any(|n| n == (kind, name)))
                || (kind == "command" && self.reserved.iter().any(|r| r == name));
            if !is_snake_case(name) || taken {
                return Err(tr_fmt!("Plugin {}: the name '{}' is invalid or already taken", info.id, name));
            }
            seen.push((kind, name));
        }
        if let Some(kind) = registry.removal_checks.iter().flat_map(|c| &c.kinds).find(|k| !openecraft_core::changes::OBJECT_KINDS.contains(&k.as_str())) {
            return Err(tr_fmt!("Plugin {}: unknown kind of change or object {}", info.id, kind));
        }
        for (name, kind) in &registry.record_kinds {
            let twice = registry.record_kinds.iter().filter(|(n, _)| n == name).count() > 1;
            if let Some(bad) = std::iter::once(name).chain(kind.fields.keys()).find(|n| twice || !is_snake_case(n)) {
                return Err(tr_fmt!("Plugin {}: the name '{}' is invalid or already taken", info.id, bad));
            }
        }
        for s in &registry.numbering_schemes {
            crate::builtin::numbering::check(&s.scheme).map_err(|e| tr_fmt!("Plugin {}: {}", info.id, e))?;
        }
        for s in &registry.symbols {
            let taken = registry.symbols.iter().filter(|o| o.key == s.key).count() > 1 || self.loaded.iter().any(|l| l.registry.symbols.iter().any(|o| o.key == s.key));
            // A key like `user:lamp@2` is the symbol `user:lamp` drawn larger.
            let scaled = openecraft_core::symlib::library_key(&s.key) != s.key;
            if s.key.len() <= openecraft_core::symlib::PREFIX.len() || !s.key.starts_with(openecraft_core::symlib::PREFIX) || scaled || taken {
                return Err(tr_fmt!("Plugin {}: the symbol key '{}' must start with user: and be its own", info.id, s.key));
            }
        }
        if let Some(b) = registry.ribbon.iter().find(|b| !registry.commands.iter().any(|c| c.name == b.command)) {
            return Err(tr_fmt!("Plugin {}: the ribbon button {} starts the command {}, which the plugin does not have", info.id, crate::params::text(&b.title), b.command));
        }
        let params = registry.commands.iter().flat_map(|c| &c.params).chain(registry.prompts.iter().flat_map(|p| &p.params));
        for p in params {
            if !is_snake_case(&p.name) {
                return Err(tr_fmt!("Plugin {}: the name '{}' is invalid or already taken", info.id, p.name));
            }
        }
        // An export that read a drawing whose graphics file cannot be read fails, naming the
        // page, instead of writing the page without it (plan 3.27, section 6).
        for e in &mut registry.exporters {
            let run = e.run.clone();
            e.run = std::sync::Arc::new(move |prj: &Project, an: &Analysis, args: &Args| openecraft_core::model::page_graphics::drawings_read(|| run(prj, an, args))?);
        }
        crate::operations::declare(&info.id, &mut registry)?;
        if let Ok(mut known) = self.known.write() {
            known.extend(registry.commands.iter().map(|c| (c.name.clone(), c.params.clone())));
        }
        self.loaded.push(Loaded { info, origin, enabled: true, registry, archive: None });
        self.share();
        Ok(())
    }

    /// Hands the device models of the enabled plugins to the built-in simulation, their reports to the report blocks and
    /// their translators to `machine_translate`.
    fn share(&self) {
        if let Ok(mut models) = self.models.write() {
            models.set(self.device_models().cloned().collect());
            models.foreign = self.loaded.iter().any(|l| l.enabled && l.origin != Origin::BuiltIn && !l.registry.device_models.is_empty());
            models.plc_backends = self.plc_backends().cloned().collect();
        }
        if let Ok(mut reports) = self.reports.write() {
            *reports = self.report_list();
        }
        if let Ok(mut translators) = self.translators.write() {
            *translators = self.translators().cloned().collect();
        }
        if let Ok(mut gallery) = self.gallery.write() {
            *gallery = self.gallery().cloned().collect();
        }
        if let Ok(mut numbering) = self.numbering.write() {
            *numbering = self.numbering_schemes().cloned().collect();
        }
        if let Ok(mut kinds) = self.record_kinds.write() {
            *kinds = self.loaded.iter().filter(|l| l.enabled).flat_map(|l| l.registry.record_kinds.iter().map(|(name, kind)| (format!("{}.{name}", l.info.id), kind.clone()))).collect();
        }
    }

    /// Loads a plugin folder or the plugins in its subfolders (each with a `plugin.json`), those `gate` lets in.
    pub fn load_dir(&mut self, dir: &Path, gate: &dyn Gate) {
        match plugin_dirs(dir) {
            Ok(dirs) => dirs.iter().for_each(|d| self.load_plugin_dir(d, gate)),
            Err(e) => self.errors.push(e),
        }
    }

    fn load_plugin_dir(&mut self, dir: &Path, gate: &dyn Gate) {
        self.held_plugins.retain(|h| h.plugin.dir != dir);
        if let Err(e) = self.try_plugin_dir(dir, gate) {
            self.errors.push(e);
        }
    }

    /// Loads the WASM plugin of a ZIP archive named `name`, in place of one of the same id loaded from an archive
    /// before, which stays when the new one is refused. `judge` checks its signature. Answers its id.
    pub fn load_archive(&mut self, name: &str, bytes: Vec<u8>, judge: trust::Judge) -> Result<String, String> {
        let (plugin, archive) = external::External::from_archive(name, bytes, judge)?;
        let id = plugin.id().to_string();
        let at = self.loaded.iter().position(|l| l.info.id == id && l.archive.is_some());
        let before = at.map(|at| self.loaded.remove(at));
        let added = self.add(&plugin, Origin::External(name.into()));
        match (&added, before) {
            (Ok(()), before) => {
                let mut new = self.loaded.pop().expect("the plugin just added");
                new.archive = Some(std::sync::Arc::new(archive));
                new.enabled = before.is_none_or(|b| b.enabled);
                let at = at.unwrap_or(self.loaded.len());
                self.loaded.insert(at, new);
            }
            (Err(_), Some(before)) => self.loaded.insert(at.unwrap_or_default(), before),
            (Err(_), None) => {}
        }
        self.refresh();
        added.map(|()| id)
    }

    /// Takes out the plugin `id` that was loaded from an archive; false when there is none.
    pub fn remove_archive(&mut self, id: &str) -> bool {
        let count = self.loaded.len();
        self.loaded.retain(|l| l.info.id != id || l.archive.is_none());
        self.refresh();
        self.loaded.len() != count
    }

    fn try_plugin_dir(&mut self, dir: &Path, gate: &dyn Gate) -> Result<(), String> {
        let plugin = trust::candidate(dir)?;
        let unchanged = match gate.verdict(&plugin) {
            Verdict::Load(unchanged) => unchanged,
            Verdict::Ask(question) => {
                self.held_plugins.push(HeldBack { plugin, question });
                return Ok(());
            }
            Verdict::Refuse(e) => return Err(e),
        };
        // Read again after the gate looked at the files: what starts is what it judged.
        let external = external::External::open(dir, unchanged)?;
        if external.info() != plugin.info || external.run != plugin.run || external.abilities != plugin.abilities {
            return Err(tr_fmt!("Plugin {}: its files changed while it was loaded", plugin.info.id));
        }
        self.add(&external, Origin::External(dir.to_path_buf()))
    }

    /// Loads the plugin folders of [`PLUGIN_PATH_VAR`].
    pub fn load_env(&mut self, gate: &dyn Gate) {
        for dir in env_dirs() {
            self.load_dir(&dir, gate);
        }
    }

    pub fn list(&self) -> &[Loaded] {
        &self.loaded
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) {
        if let Some(l) = self.loaded.iter_mut().find(|l| l.info.id == id) {
            l.enabled = enabled;
        }
        self.refresh();
    }

    /// Takes the external plugin loaded from the folder `dir` out, as when it is uninstalled or replaced by a newer version;
    /// whether it was enabled, `None` when none was loaded from there.
    pub fn unload(&mut self, dir: &Path) -> Option<bool> {
        self.held_plugins.retain(|h| h.plugin.dir != dir);
        let at = self.loaded.iter().position(|l| matches!(&l.origin, Origin::External(d) if d == dir))?;
        let gone = self.loaded.remove(at);
        self.refresh();
        Some(gone.enabled)
    }

    /// Hands what the enabled plugins offer to the built-in ones that use it.
    fn refresh(&self) {
        if let Ok(mut known) = self.known.write() {
            *known = self.commands().map(|c| (c.name.clone(), c.params.clone())).collect();
        }
        self.share();
    }

    /// Ids of the disabled plugins (stored by the editor).
    pub fn disabled(&self) -> Vec<String> {
        self.loaded.iter().filter(|l| !l.enabled).map(|l| l.info.id.clone()).collect()
    }

    fn enabled(&self) -> impl Iterator<Item = &Registry> {
        self.loaded.iter().filter(|l| l.enabled).map(|l| &l.registry)
    }

    pub fn commands(&self) -> impl Iterator<Item = &Command> {
        self.enabled().flat_map(|r| &r.commands)
    }

    pub fn command(&self, name: &str) -> Option<&Command> {
        self.commands().find(|c| c.name == name)
    }

    /// The stored scripts of `prj` as commands (`script_<name>`, roadmap 2.44), beside those of [`Plugins::commands`],
    /// whose names win. A script reads when all its commands read.
    pub fn script_commands<'a>(&'a self, prj: &'a Project) -> impl Iterator<Item = Command> + 'a {
        let on = self.loaded.iter().any(|l| l.enabled && l.info.id == crate::builtin::scripts::ID);
        let named = |s: &Script| is_snake_case(&s.name) && s.name.len() <= crate::scripts::MAX_NAME && self.command(&s.command()).is_none();
        prj.scripts.iter().enumerate().filter(move |(i, s)| on && named(s) && !prj.scripts[..*i].iter().any(|o| o.name == s.name)).map(|(_, s)| {
            let reads = s.steps.iter().all(|step| self.command(&step.command).is_some_and(|c| c.effect == crate::Effect::Read));
            Command {
                name: s.command(),
                help: s.help.clone().into(),
                // A parameter with a default can be left out.
                params: s.params.iter().map(|p| params::Param { required: p.required && p.default.is_none(), ..p.clone() }).collect(),
                effect: if reads { crate::Effect::Read } else { crate::Effect::Change },
                run: std::sync::Arc::new(|_, _| Err(openecraft_i18n::tr("A stored script runs only with the plugins of the program").to_string())),
                ctx: None,
                needs_project: true,
                right: None,
                script: Some(std::sync::Arc::new(s.clone())),
                operation: None,
            }
        })
    }

    /// The command `name` of the plugins or of the stored scripts of `prj`.
    pub fn command_of(&self, prj: &Project, name: &str) -> Option<Command> {
        self.command(name).cloned().or_else(|| name.starts_with(COMMAND_PREFIX).then(|| self.script_commands(prj).find(|c| c.name == name)).flatten())
    }

    /// The commands of the stored script `name` (`script_<name>`) of `prj` that change the project, each once: what a user
    /// allows who allows the script. `None` when there is no such script.
    pub fn script_changes(&self, prj: &Project, name: &str) -> Option<Vec<String>> {
        let script = self.command_of(prj, name)?.script?;
        let mut out: Vec<String> = Vec::new();
        for step in &script.steps {
            if self.command(&step.command).is_none_or(|c| c.effect != crate::Effect::Read) && !out.contains(&step.command) {
                out.push(step.command.clone());
            }
        }
        Some(out)
    }

    /// The question of the sign-offs, where the front end has a terminal.
    pub fn ask<'a>(&self, finding: &'a dyn Fn(&Project, &str) -> Option<Issue>) -> Option<signoff::Ask<'a>> {
        self.ask_sign_off.map(|confirm| signoff::Ask { confirm, finding })
    }

    /// The finding with the key `key` in `prj` as it is: its check runs now, whatever the check settings say.
    pub fn finding(&self, prj: &Project, key: &str) -> Option<Issue> {
        finding_of(self.checks(), prj, key)
    }

    /// The external plugin `command` is of.
    fn external_of(&self, command: &Command) -> Option<&str> {
        let of = |l: &&Loaded| l.origin != Origin::BuiltIn && l.registry.commands.iter().any(|c| c.name == command.name);
        self.loaded.iter().find(of).map(|l| l.info.id.as_str())
    }

    /// Whether `command` runs the program of an external plugin, itself or in a step of its script.
    pub fn runs_external(&self, command: &Command) -> bool {
        let external = |name: &str| self.loaded.iter().any(|l| l.origin != Origin::BuiltIn && l.registry.commands.iter().any(|c| c.name == name));
        match &command.script {
            Some(s) => s.steps.iter().any(|step| external(&step.command)),
            None => external(&command.name),
        }
    }

    pub fn checks(&self) -> impl Iterator<Item = &Check> {
        self.enabled().flat_map(|r| &r.checks)
    }

    /// The explanation of an issue in the current language: that of its kind of message, else that of the
    /// check that found it, with the reason why it has no quick fix when it has none (roadmap 6.10).
    pub fn explanation(&self, issue: &Issue) -> Option<String> {
        let check = self.checks().find(|c| c.name == issue.check)?;
        let explanation = check.explanation_of(issue).map(|t| params::text(&t).to_string())?;
        Some(match check.unfixed.as_ref().filter(|_| issue.fix.is_none()) {
            Some(reason) => format!("{explanation}\n\n{}", params::text(reason)),
            None => explanation,
        })
    }

    pub fn reports(&self) -> impl Iterator<Item = &Report> {
        self.enabled().flat_map(|r| &r.reports)
    }

    pub fn report(&self, name: &str) -> Option<&Report> {
        self.reports().find(|r| r.name == name)
    }

    /// The fixed reports and the report sources, to ask for the reports of a project on another thread.
    pub fn report_list(&self) -> ReportList {
        ReportList { fixed: self.reports().cloned().collect(), sources: self.enabled().flat_map(|r| &r.report_sources).cloned().collect(), steps: self.report_step_map() }
    }

    /// The reports for a project ([`ReportList::of`]). It waits for external plugins: not for every frame or
    /// edit on the thread of a window.
    pub fn reports_of(&self, prj: &Project) -> Vec<Report> {
        self.report_list().of(prj)
    }

    /// A report of [`Plugins::reports_of`] by its name.
    pub fn report_of(&self, prj: &Project, name: &str) -> Option<Report> {
        match self.report(name) {
            Some(r) => Some(r.clone()),
            None => {
                let steps = self.report_step_map();
                self.enabled().flat_map(|r| &r.report_sources).flat_map(|source| source(prj, &steps)).find(|r| r.name == name)
            }
        }
    }

    /// The event handlers of the enabled plugins, with the id of their plugin, then the stored scripts of `prj` that run
    /// after changes, with their command.
    pub fn event_handlers(&self, prj: &Project) -> Vec<(String, EventHandler)> {
        let plugins = self.loaded.iter().filter(|l| l.enabled).flat_map(|l| l.registry.events.iter().map(|h| (l.info.id.clone(), h.clone())));
        plugins.chain(self.script_commands(prj).filter_map(|c| Some((c.name.clone(), self.trigger(c.script?)?)))).collect()
    }

    /// Lets these stored scripts (`*`: all) run by themselves after the changes their `on` names. A script comes with
    /// the project, maybe from someone else, so that none does unless the user of this computer allows it.
    pub fn allow_triggers(&mut self, names: &[&str]) {
        self.triggers = names.iter().map(|n| n.to_string()).collect();
    }

    /// Lets a script run by itself as it is defined now ([`trigger_key`]), in every project that has it: one changed
    /// since is another one.
    pub fn trust_trigger(&mut self, key: String) {
        if !self.trusted.contains(&key) {
            self.trusted.push(key);
        }
    }

    /// The scripts that were to run by themselves and may not, each once as it is defined.
    pub fn held_back(&self) -> Vec<Script> {
        self.held_back.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn trigger_allowed(&self, script: &Script) -> bool {
        self.triggers.iter().any(|t| t == "*" || *t == script.name) || (!self.trusted.is_empty() && self.trusted.contains(&trigger_key(script)))
    }

    /// The event handler of a script with a trigger: it answers its own command. One that is not allowed says so once.
    fn trigger(&self, script: std::sync::Arc<Script>) -> Option<EventHandler> {
        let on = script.on.as_ref()?;
        let of = crate::Subscription { areas: on.areas.clone(), kinds: on.kinds.clone(), objects: on.objects.clone(), own: false };
        let (allowed, held_back, asks) = (self.trigger_allowed(&script), self.held_back.clone(), self.asks_for_triggers);
        let run = move |_: &Project, event: &crate::ProjectEvent| {
            if !event.steps.iter().any(|s| s.made_here) {
                return Ok(Vec::new());
            }
            if !allowed {
                let mut told = held_back.lock().unwrap_or_else(|e| e.into_inner());
                if told.contains(&script) {
                    return Ok(Vec::new());
                }
                told.push((*script).clone());
                if asks {
                    return Ok(Vec::new());
                }
                return Err(openecraft_i18n::tr("it is to run by itself after this change, which is not allowed here (OPENECRAFT_SCRIPT_TRIGGERS of the command line)").to_string());
            }
            Ok(vec![serde_json::json!({ "command": script.command(), "args": crate::scripts::event_args(&script, event) })])
        };
        Some(EventHandler { name: "trigger".into(), of, run: std::sync::Arc::new(run) })
    }

    /// The event of what changed since `told`; none when no enabled plugin listens, and when nothing changed in the
    /// end: an edit that was refused or taken back raises the revision, but the history is at the state before.
    pub fn change_event(&self, history: &History, told: Told) -> Option<crate::ProjectEvent> {
        if history.rev == told.rev || history.state() == told.state || !(self.enabled().any(|r| !r.events.is_empty()) || history.committed().scripts.iter().any(|s| s.on.is_some())) {
            return None;
        }
        let changes = history.changes_since(told.rev);
        (!changes.is_empty()).then(|| crate::ProjectEvent { steps: steps_since(history, told), ..event_of(&changes, &history.objects_since(told.rev), history.rev) })
    }

    /// Tells the event handlers of the enabled plugins what changed since `told` ([`Plugins::change_event`]) and waits
    /// for them. Their errors never take the change back; the caller runs the edits they ask for ([`Plugins::answered`]).
    pub fn project_changed(&self, prj: &Project, history: &History, told: Told) -> Heard {
        self.change_event(history, told).map_or_else(Heard::default, |event| tell(&self.event_handlers(prj), prj, &event))
    }

    /// The commands of `answer` for the project as it is now, to be run with the origin `Plugin` and `History::cause` set.
    /// None when its plugin is off by now or something was undone, redone or opened since the event: the edit answered
    /// may be gone. They are held to the limits of a stored script, and can be stored scripts.
    pub fn answered(&self, answer: &Answer, history: &History, prj: &Project) -> Result<Option<Batch>, String> {
        let seq = answer.cause.seq;
        // An undo takes back a step made since (a batch that failed) or, without one, the edit answered.
        let since = history.log().entries().iter().filter(|e| e.seq > seq);
        let kept = since.map(|e| e.kind == openecraft_core::engine::Kind::Undo).try_fold(0usize, |made, undo| if undo { made.checked_sub(1) } else { Some(made + 1) });
        let id = &answer.cause.plugin;
        // A plugin may have an id like the command of a script. The script as it is now: one defined anew meanwhile runs
        // only when it is allowed as well.
        let script = || self.command_of(prj, id).and_then(|c| c.script).is_some_and(|s| s.on.is_some() && self.trigger_allowed(&s));
        let on = || self.loaded.iter().any(|l| l.enabled && l.info.id == *id) || (id.starts_with(COMMAND_PREFIX) && script());
        // Steps to redo: one after the edit was undone, and an answer would drop them.
        if last_seq(history) < seq || history.can_redo() || kept.is_none() || !on() {
            return Ok(None);
        }
        let named = |e: String| error_kind::coded(error_kind::kind_of(&e), handler_error(id, e));
        let mut batch = self.batch_of(Some(prj), &answer.steps).map_err(named)?;
        for (command, args) in &mut batch {
            if crate::scripts::refused(self, &command.name, args) {
                return Err(named(tr_fmt!("An event handler cannot call the command {} like this", command.name)));
            }
            if let Some(guard) = self.step_guard.as_ref().filter(|_| command.script.is_none()) {
                guard(prj, command, args).map_err(named)?;
            }
        }
        Ok(Some(batch))
    }

    /// The symbols of the enabled plugins.
    pub fn symbols(&self) -> impl Iterator<Item = &openecraft_core::model::symlib::UserSymbol> {
        self.enabled().flat_map(|r| &r.symbols)
    }

    /// The symbols of the enabled plugins that the project cannot draw yet; with `keys`, only those of them.
    pub fn symbols_to_add(&self, prj: &Project, keys: Option<&[&str]>) -> Vec<openecraft_core::model::symlib::UserSymbol> {
        self.symbols().filter(|s| keys.is_none_or(|k| k.contains(&s.key.as_str())) && prj.symbol(&s.key).is_none()).cloned().collect()
    }

    /// The symbols of plugins that `command` needs in the library of the project: the one its argument `symbol` names,
    /// also by a scaled key (`…@2`), which names the symbol it scales.
    fn symbols_named(&self, command: &Command, prj: &Project, args: &Map<String, Value>) -> Vec<openecraft_core::model::symlib::UserSymbol> {
        match args.get("symbol").and_then(Value::as_str) {
            Some(key) if command.effect == crate::Effect::Change => self.symbols_to_add(prj, Some(&[openecraft_core::symlib::library_key(key)])),
            _ => Vec::new(),
        }
    }

    /// The panes of the enabled plugins.
    pub fn panes(&self) -> impl Iterator<Item = &crate::PluginPane> {
        self.enabled().flat_map(|r| &r.panes)
    }

    pub fn pane(&self, name: &str) -> Option<&crate::PluginPane> {
        self.panes().find(|p| p.name == name)
    }

    /// The code steps report definitions can name ([`Registry::report_step`]).
    pub fn report_steps(&self) -> impl Iterator<Item = &ReportStep> {
        self.enabled().flat_map(|r| &r.report_steps)
    }

    /// The code steps by their names, as a report definition runs them.
    pub fn report_step_map(&self) -> ReportSteps {
        self.report_steps().map(|s| (s.name.clone(), s.clone())).collect()
    }

    pub fn exporters(&self) -> impl Iterator<Item = &Exporter> {
        self.enabled().flat_map(|r| &r.exporters)
    }

    pub fn exporter(&self, name: &str) -> Option<&Exporter> {
        self.exporters().find(|e| e.name == name)
    }

    pub fn importers(&self) -> impl Iterator<Item = &Importer> {
        self.enabled().flat_map(|r| &r.importers)
    }

    pub fn importer(&self, name: &str) -> Option<&Importer> {
        self.importers().find(|i| i.name == name)
    }

    /// The importer that reads files with this name.
    pub fn importer_for(&self, file: &str) -> Option<&Importer> {
        self.importers().find(|i| i.reads(file))
    }

    /// The readers of files imported into the open project.
    pub fn mergers(&self) -> impl Iterator<Item = &Merger> {
        self.enabled().flat_map(|r| &r.mergers)
    }

    pub fn merger(&self, name: &str) -> Option<&Merger> {
        self.mergers().find(|m| m.name == name)
    }

    /// The merger that reads files with this name when none is chosen: the first that reads
    /// records, else the only one. None when several others read it: which one fits the file
    /// is not guessed ([`Plugins::mergers_for`] names them).
    pub fn merger_for(&self, file: &str) -> Option<&Merger> {
        let all = self.mergers_for(file);
        all.first().copied().filter(|m| all.len() == 1 || matches!(m.run, Merge::Records(_)))
    }

    /// All mergers that read files with this name, those that read records first.
    pub fn mergers_for(&self, file: &str) -> Vec<&Merger> {
        let mut all: Vec<&Merger> = self.mergers().filter(|m| m.reads(file)).collect();
        all.sort_by_key(|m| !matches!(m.run, Merge::Records(_)));
        all
    }

    /// The schemes of letter codes the plugins offer (the built-in ones first).
    pub fn letter_schemes(&self) -> impl Iterator<Item = &LetterScheme> {
        self.enabled().flat_map(|r| &r.letter_schemes)
    }

    pub fn letter_scheme(&self, name: &str) -> Option<&LetterScheme> {
        self.letter_schemes().find(|s| s.name == name)
    }

    /// The numbering schemes of item numbers the plugins offer.
    pub fn numbering_schemes(&self) -> impl Iterator<Item = &crate::NumberingScheme> {
        self.enabled().flat_map(|r| &r.numbering_schemes)
    }

    /// The views the plugins register (the built-in ones first).
    pub fn views(&self) -> impl Iterator<Item = &ViewDef> {
        self.enabled().flat_map(|r| &r.views)
    }

    /// The views for a project: the registered ones, then its own. A name already listed is left
    /// out, so a project's view never hides a registered one; so is a view without a name.
    pub fn views_of(&self, prj: &Project) -> Vec<ViewDef> {
        let mut out: Vec<ViewDef> = self.views().cloned().collect();
        for v in &prj.forms.view_defs {
            if !v.name.is_empty() && !out.iter().any(|o| o.name == v.name) {
                out.push(v.clone());
            }
        }
        out
    }

    /// A view of [`Plugins::views_of`] by its name.
    pub fn view_of(&self, prj: &Project, name: &str) -> Option<ViewDef> {
        self.views().chain(&prj.forms.view_defs).find(|v| !v.name.is_empty() && v.name == name).cloned()
    }

    /// The device models of the simulation, the built-in ones first; the simulation
    /// asks the last one first.
    pub fn device_models(&self) -> impl Iterator<Item = &DeviceModel> {
        self.enabled().flat_map(|r| &r.device_models)
    }

    /// The PLCs the simulation can run with, the built-in program first.
    pub fn plc_backends(&self) -> impl Iterator<Item = &PlcBackend> {
        self.enabled().flat_map(|r| &r.plc_backends)
    }

    pub fn plc_backend(&self, name: &str) -> Option<&PlcBackend> {
        self.plc_backends().find(|b| b.name == name)
    }

    /// Lets the command `simulate` link these PLCs outside the simulation (`*`: all): for a
    /// command line, where waiting for one holds up nothing. The editor runs them beside its window.
    pub fn allow_plc_links(&mut self, names: &[&str]) {
        if let Ok(mut models) = self.models.write() {
            models.links = names.iter().map(|n| n.to_string()).collect();
        }
    }

    /// The record kinds of the enabled plugins by their key `<plugin>.<name>`.
    pub fn record_kinds(&self) -> std::collections::BTreeMap<String, openecraft_core::model::records::RecordKind> {
        self.record_kinds.read().map(|kinds| kinds.clone()).unwrap_or_default()
    }

    /// The checks asked before objects are deleted.
    pub fn removal_checks(&self) -> impl Iterator<Item = &crate::RemovalCheck> {
        self.enabled().flat_map(|r| &r.removal_checks)
    }

    /// The machine translations of the project texts, the built-in ones first.
    pub fn translators(&self) -> impl Iterator<Item = &Translator> {
        self.enabled().flat_map(|r| &r.translators)
    }

    /// The premade properties of the property gallery, those of the program first.
    pub fn gallery(&self) -> impl Iterator<Item = &openecraft_core::property_gallery::Entry> {
        self.enabled().flat_map(|r| &r.gallery)
    }

    pub fn prompts(&self) -> impl Iterator<Item = &Prompt> {
        self.enabled().flat_map(|r| &r.prompts)
    }

    pub fn prompt(&self, name: &str) -> Option<&Prompt> {
        self.prompts().find(|p| p.name == name)
    }

    /// The text of a prompt with its arguments checked.
    pub fn prompt_text(&self, prompt: &Prompt, prj: &Project, args: &Map<String, Value>) -> Result<String, String> {
        params::check(&prompt.params, args)?;
        (prompt.run)(prj, &Args(args))
    }

    /// The rights of the user on the open project, checked per operation (roadmap 4.11): the front end sets them when it
    /// opens a project (a shared one: from the project server), [`Rights::default`] allows everything.
    pub fn set_rights(&mut self, rights: Rights) {
        self.rights = rights;
    }

    pub fn rights(&self) -> &Rights {
        &self.rights
    }

    /// Whether the rights allow `command` before it runs: its right per function and, for a command that changes the
    /// project, a right to edit or to review it. What a step changed is checked after it ([`Rights::refused`]), so a command cannot
    /// do more than its caller may.
    pub fn allowed(&self, command: &Command) -> Result<(), String> {
        self.may_run(command.right.as_deref().and_then(FunctionRight::from_name), command.effect)
    }

    /// Like [`Plugins::allowed`] for the built-in tool `name` of a front end, which is no command of a plugin.
    pub fn may_use(&self, name: &str, effect: crate::Effect) -> Result<(), String> {
        self.may_run(crate::builtin::right(name), effect)
    }

    /// Whether the rights allow what needs the right per function `right`, else the refusal.
    pub fn may(&self, right: FunctionRight) -> Result<(), String> {
        self.rights.function(right)
    }

    /// The one check of every way out of the project (files, prints, share links, uploads): the right to export.
    pub fn may_export(&self) -> Result<(), String> {
        self.may(FunctionRight::Export)
    }

    fn may_run(&self, right: Option<FunctionRight>, effect: crate::Effect) -> Result<(), String> {
        self.lacks(right, effect).map_or(Ok(()), |title| Err(collab::refusal(title)))
    }

    /// Whether the report blocks of `prj` that are out of date are generated again at the end of a batch
    /// (`report_blocks::regenerate_outdated`): the setting asks for it, there is a block it concerns, and the user may
    /// generate them with the command.
    pub fn regenerates_after_batch(&self, prj: &Project) -> bool {
        use openecraft_core::settings;
        openecraft_core::report_blocks::regenerates(prj)
            && settings::get_bool(prj, settings::REGENERATE_REPORT_BLOCKS)
            && self.command("generate_report_blocks").is_some_and(|c| self.allowed(c).is_ok())
    }

    /// The right (its English title) missing for `command` ([`Plugins::allowed`]), for a front end that greys it out.
    pub fn missing_right(&self, command: &Command) -> Option<&'static str> {
        self.lacks(command.right.as_deref().and_then(FunctionRight::from_name), command.effect)
    }

    fn lacks(&self, right: Option<FunctionRight>, effect: crate::Effect) -> Option<&'static str> {
        // Reading needs no right per function, except exporting what is read.
        let right = right.filter(|r| effect != crate::Effect::Read || *r == FunctionRight::Export);
        if let Some(right) = right.filter(|r| !self.rights.may_function(*r)) {
            return Some(right.title());
        }
        // Who may only review runs a command that changes review records or inspection results: what it changed is checked after it.
        if effect == crate::Effect::Change && !self.rights.may_change() {
            return Some(ProjectRight::EditProject.title());
        }
        None
    }

    /// Checks the arguments (renamed parameters are also taken by their old names) and
    /// runs the command. A command that fails leaves the project as it was. The change
    /// is not recorded anywhere: front ends with a history use [`Plugins::run_txn`].
    pub fn run(&self, command: &Command, prj: &mut Project, args: &Map<String, Value>) -> Result<Value, String> {
        if command.script.is_some() {
            return self.run_txn(command, &mut History::new(prj), prj, EngineOrigin::default(), false, args).map(|(value, _)| value);
        }
        let args = crate::builtin::current_names(&command.name, args);
        error_kind::clear();
        params::check(&command.params, &args)?;
        self.allowed(command)?;
        let before = prj.clone();
        openecraft_core::model::released::clear();
        let symbols = self.symbols_named(command, prj, &args);
        add_symbols(prj, &symbols);
        let result = (command.run)(prj, &Args(&args)).and_then(|v| match self.rights.refused(&before, prj) {
            Some(reason) => Err(reason),
            // Nobody says who runs it, so it counts as a program.
            None => {
                let date = self.today.map(|today| today()).unwrap_or_default();
                // Without a history there are no ops yet: those of what it did.
                let mut ops = openecraft_core::engine::diff(&before, prj).into_iter().map(openecraft_core::engine::Op::Typed).collect();
                signoff::settle(&before, prj, &mut ops, &signoff::Maker { origin: EngineOrigin::Cli, code: self.external_of(command), name: "program", date: &date, person: "terminal", ask: self.ask(&|p, key| self.finding(p, key)), outside: &[] }, signoff::Way::Step).map(|()| v)
            }
        });
        if result.is_err() {
            *prj = before;
        }
        result.map_err(command_error)
    }

    /// Like [`Plugins::run`] for a command that only reads: it runs on one copy of `prj`,
    /// which stays as it is whatever the command does.
    pub fn run_read(&self, command: &Command, prj: &Project, args: &Map<String, Value>) -> Result<Value, String> {
        if command.script.is_some() {
            return self.run(command, &mut prj.clone(), args);
        }
        let args = crate::builtin::current_names(&command.name, args);
        error_kind::clear();
        params::check(&command.params, &args)?;
        self.allowed(command)?;
        openecraft_core::model::released::clear();
        (command.run)(&mut prj.clone(), &Args(&args)).map_err(command_error)
    }

    /// Like [`Plugins::run`], as one transaction of `history` named after the command and
    /// made by `origin`: a failing command changes neither the project nor the log, a
    /// successful one is one undo step together with the fixups that follow it (ids of new
    /// devices with `sync_ids`, structure boxes, cable glands). The answer names what they
    /// did (`structure_kept`, `glands_added`, `glands_missing`); the devices that could not
    /// follow their structure box are also returned. `prj` is the working copy: the command
    /// runs on it and a failure puts it back as it was.
    pub fn run_txn(&self, command: &Command, history: &mut History, prj: &mut Project, origin: EngineOrigin, sync_ids: bool, args: &Map<String, Value>) -> Result<(Value, Vec<String>), String> {
        let args = crate::builtin::current_names(&command.name, args);
        error_kind::clear();
        params::check(&command.params, &args)?;
        self.allowed(command)?;
        history.program.today = history.program.today.or(self.today);
        // The commands of a stored script are steps of one transaction, each run as if it were called alone.
        if command.script.is_some() {
            // An earlier step of a batch, or another change since it was chosen, may have replaced or deleted it: what runs
            // is what was looked at, and allowed, or nothing.
            let script = self.command_of(prj, &command.name).and_then(|c| c.script).ok_or_else(|| error_kind::coded(ErrorKind::NotFound, tr_fmt!("Unknown command: {}", command.name)))?;
            if command.script.as_ref() != Some(&script) {
                return Err(tr_fmt!("The script {} was changed meanwhile: call it again", script.name));
            }
            history.nest(true);
            // The log names the commands of its steps: this tells that they are the script's.
            let called = history.cause.is_none();
            if called {
                history.cause = Some(Cause { plugin: command.name.clone(), ..Default::default() });
            }
            let mut batch = DynamicBatch::begin(history, prj, origin, sync_ids, false);
            let ran = match crate::scripts::run(self, &script, &mut batch, &args) {
                Ok(value) => Ok((value, batch.commit(&command.name))),
                Err(e) => {
                    batch.rollback();
                    Err(e)
                }
            };
            history.nest(false);
            if called {
                history.cause = None;
            }
            return ran;
        }
        // A command with a context takes its ops back when it fails: its project is copied only for the run that may start the next revision.
        let again = args.get(START_REVISION).and_then(Value::as_bool).unwrap_or(false);
        // A symbol of a plugin that the command names goes into the project's library in the same step.
        let symbols = self.symbols_named(command, prj, &args);
        let before = (command.ctx.is_none() || again).then(|| {
            openecraft_core::engine::stats::cloned_project();
            prj.clone()
        });
        history.set_typed(crate::builtin::TYPED);
        openecraft_core::model::released::clear();
        let mut run = Self::attempt(command, history, prj, sync_ids, &args, &symbols, None);
        // An edit of released pages: with `start_revision` the next revision is started in the same step and the command runs again.
        if let (Err(e), true, Some(before)) = (&run.0, again, &before) {
            if let Some(refusal) = openecraft_core::model::released::take(e).filter(|r| r.can_start_revision()) {
                *prj = before.clone();
                let date = self.today.map(|f| f()).unwrap_or_default();
                run = Self::attempt(command, history, prj, sync_ids, &args, &symbols, Some((&refusal.pages, &date)));
            }
        }
        let (result, mut ops, fixups) = run;
        // A step that changes a protected object or device is taken back (roadmap 2.36).
        // A command with a context has its fixups in its ops already; a plain one is looked at after its fixups too.
        // A command with a context is also asked whether it makes a message set to prevent errors (F15.2); a plain one after its fixups.
        let prevented = || command.ctx.as_ref().and_then(|_| crate::prevent::prevented(self.checks(), history.committed(), prj));
        let mut failed = Vec::new();
        let mut ask = |prj: &Project, history: &History| {
            let asked = crate::removal::ask(self.removal_checks(), history.committed(), prj);
            failed.extend(asked.failed);
            asked.refused
        };
        let mut removal = |r: Option<String>| r.or_else(|| command.ctx.as_ref().and_then(|_| ask(prj, history)));
        let result = match result.map(|v| (v, openecraft_core::model::protection::refused(history.committed(), prj, &command.name).or_else(|| openecraft_core::placements::refused(history.committed(), prj)).or_else(|| openecraft_core::collab::held::refused(history.committed(), prj, &command.name)).or_else(|| self.rights.refused(history.committed(), prj)).or_else(prevented))).map(|(v, r)| (v, removal(r))) {
            Ok((_, Some(reason))) => {
                if before.is_none() {
                    let undo: Vec<_> = ops.iter().flatten().rev().map(openecraft_core::engine::Op::inverse).collect();
                    prj.apply_step(&undo).map_err(|e| e.to_string())?;
                }
                Err(reason)
            }
            r => r.map(|(v, _)| v),
        };
        // Releases and safety sign-offs stay with a person, whichever command it is; what a program changes of the check
        // settings is recorded in its step. A plain command has its ops at the end.
        let result = result.and_then(|v| {
            let Some(made) = &mut ops else { return Ok(v) };
            if let Err(reason) = signoff::settle_step(history, prj, made, origin, self.external_of(command), self.ask(&|p, key| self.finding(p, key)), signoff::Way::Step) {
                if before.is_none() {
                    let undo: Vec<_> = made.iter().rev().map(openecraft_core::engine::Op::inverse).collect();
                    prj.apply_step(&undo).map_err(|e| e.to_string())?;
                }
                return Err(reason);
            }
            Ok(crate::builtin::check_settings::settled(prj, v))
        });
        let mut value = match result {
            Ok(v) => v,
            Err(e) => {
                if let Some(before) = before {
                    *prj = before;
                }
                // An edit of released pages that was not started: the error names the parameter.
                return Err(command_error(e));
            }
        };
        if sync_ids {
            prj.sync_device_ids();
        } else {
            // The setters leave a holder unbound: bind it, and look up a bound one whose text disagrees, as the sync does, without adding names rows.
            prj.bind_devices();
        }
        let (kept, glands) = fixups.unwrap_or_else(|| {
            let kept = openecraft_core::structure_boxes::follow(prj, history.committed());
            openecraft_core::conndef::follow(prj, history.committed(), None);
            openecraft_core::line::follow(prj, history.committed(), None);
            openecraft_core::checks::follow(prj, history.committed(), None);
            openecraft_core::model::jumper_links::follow(prj, history.committed(), None);
            let glands = openecraft_core::routing3d::glands::follow(prj, history.committed(), None);
            if sync_ids {
                prj.sync_device_ids();
            }
            prj.follow_library_ids(history.committed());
            (kept, glands)
        });
        if let Some(map) = value.as_object_mut() {
            if !kept.is_empty() {
                map.insert("structure_kept".into(), Value::from(kept.clone()));
            }
            if !glands.added.is_empty() {
                map.insert("glands_added".into(), Value::from(glands.added));
            }
            if !glands.unplaced.is_empty() {
                map.insert("glands_missing".into(), crate::builtin::panel::unplaced_json(&glands.unplaced));
            }
        }
        // Asked only for a plain command: one with a context was asked above (the guard of prevent errors runs checks).
        let refused = || openecraft_core::model::protection::refused(history.committed(), prj, &command.name).or_else(|| openecraft_core::placements::refused(history.committed(), prj)).or_else(|| openecraft_core::collab::held::refused(history.committed(), prj, &command.name)).or_else(|| self.rights.refused(history.committed(), prj)).or_else(|| crate::prevent::prevented(self.checks(), history.committed(), prj));
        if let Some(reason) = command.ctx.is_none().then(|| refused().or_else(|| ask(prj, history))).flatten() {
            if let Some(before) = before {
                *prj = before;
            }
            return Err(reason);
        }
        if let (Some(map), false) = (value.as_object_mut(), failed.is_empty()) {
            map.insert("removal_checks_failed".into(), Value::from(failed));
        }
        // A plain command (`Registry::command`) changed the project in place: its step is the typed ops of what it did with
        // its fixups (`engine::diff`; where old files repeat ids, the pages are set whole, as on a copy).
        let ops = match ops {
            Some(ops) => ops,
            None => {
                let mut ops = openecraft_core::engine::diff(history.committed(), prj).into_iter().map(openecraft_core::engine::Op::Typed).collect();
                if let Err(reason) = signoff::settle_step(history, prj, &mut ops, origin, self.external_of(command), self.ask(&|p, key| self.finding(p, key)), signoff::Way::Step) {
                    if let Some(before) = before {
                        *prj = before;
                    }
                    return Err(reason);
                }
                ops
            }
        };
        if let (Some(map), Some(told)) = (value.as_object_mut(), signoff::signature_cleared(history.committed(), prj, &ops)) {
            map.insert("signature_cleared".into(), told.into());
        }
        let undo: Vec<_> = ops.iter().rev().map(openecraft_core::engine::Op::inverse).collect();
        let own = std::mem::replace(&mut history.origin, origin);
        history.operation = command.operation.as_ref().map(|o| openecraft_core::engine::Operation { kind: o.key.clone(), params: args.clone() });
        let done = if ops.is_empty() { Ok(()) } else { history.track_told(prj, ops, &command.name) };
        history.operation = None;
        history.origin = own;
        // The ops do not fit the committed project (an edit still pending, which the front ends commit first) or bring a number
        // no file can hold: the command is taken back, so that no change is left without a step.
        if let Err(e) = done {
            match before {
                Some(before) => *prj = before,
                None => prj.apply_step(&undo).map_err(|e| e.to_string())?,
            }
            return Err(e);
        }
        Ok((value, kept))
    }

    /// The commands of a batch as the `steps` of the tool `batch` name them (`[{"command": name, "args": {…}}]`), their
    /// arguments checked before any runs; an error names the step, counted from 0.
    pub fn batch(&self, steps: &[Value]) -> Result<Batch, String> {
        self.batch_of(None, steps)
    }

    /// Like [`Plugins::batch`]; the stored scripts of `prj` can be steps too.
    pub fn batch_of(&self, prj: Option<&Project>, steps: &[Value]) -> Result<Batch, String> {
        self.steps_of(prj, steps, |_, _| None)
    }

    /// Like [`Plugins::batch_of`]; `tool` gives the tools that can be steps besides the commands.
    pub(crate) fn steps_of(&self, prj: Option<&Project>, steps: &[Value], tool: fn(&Plugins, &str) -> Option<Command>) -> Result<Batch, String> {
        steps
            .iter()
            .enumerate()
            .map(|(i, step)| {
                let name = step.get("command").and_then(Value::as_str).ok_or_else(|| tr_fmt!("Step {} of the batch names no command", i))?;
                let command = prj.map_or_else(|| self.command(name).cloned(), |prj| self.command_of(prj, name)).or_else(|| tool(self, name)).ok_or_else(|| error_kind::coded(ErrorKind::NotFound, tr_fmt!("Step {} of the batch: unknown command {}", i, name)))?;
                let args = match step.get("args") {
                    None | Some(Value::Null) => Map::new(),
                    Some(Value::Object(args)) => crate::builtin::current_names(name, args),
                    Some(_) => return Err(tr_fmt!("Step {} of the batch: its args must be a JSON object", i)),
                };
                params::check(&command.params, &args).map_err(|e| error_kind::coded(error_kind::kind_of(&e), tr_fmt!("Step {} of the batch ({}): {}", i, name, e)))?;
                Ok((command, args))
            })
            .collect()
    }

    /// Runs the commands of `batch` one after another as one transaction of `history` (see [`Plugins::run_txn`]): one
    /// undo step named `batch`, so that whatever follows a change (the analysis, a redraw, a save) follows once. When a
    /// command fails the steps before it are taken back as well and the error names it; the project is as it was.
    /// `known`: nothing was written to `prj` beyond the last step (`History::set_known`); between the commands
    /// nothing else writes it. Gives the answer of every command and the devices that could not follow their
    /// structure box.
    pub fn run_batch(&self, batch: &Batch, history: &mut History, prj: &mut Project, origin: EngineOrigin, sync_ids: bool, known: bool) -> Result<(Vec<Value>, Vec<String>), String> {
        let (mut values, mut kept) = (Vec::with_capacity(batch.len()), Vec::new());
        let (mut made, mark) = (false, history.batch_mark());
        for (i, (command, args)) in batch.iter().enumerate() {
            let state = history.state();
            history.set_known(known || i > 0);
            let ran = self.run_txn(command, history, prj, origin, sync_ids, args);
            history.set_known(false);
            match ran {
                Ok((value, k)) => {
                    values.push(value);
                    kept.extend(k);
                }
                Err(e) => {
                    // The batch fails with the kind of the step that failed.
                    let kind = error_kind::kind_of(&e);
                    if made {
                        history.take_back_batch(prj, mark);
                    }
                    return Err(error_kind::coded(kind, tr_fmt!("Step {} of the batch ({}) failed, the batch was taken back: {}", i, command.name, e)));
                }
            }
            // Joined at once, so that a batch longer than the undo history keeps every step.
            if history.state() != state {
                if made {
                    history.join_batch();
                }
                made = true;
            }
        }
        if made {
            history.name_last(crate::output::BATCH.name);
        }
        Ok((values, kept))
    }

    /// One run of `command` on `prj`, with the next revision started for the released pages `start` first. Gives its
    /// result, the ops of a command with a context body and the fixups that followed it.
    #[allow(clippy::type_complexity)]
    fn attempt(command: &Command, history: &History, prj: &mut Project, sync_ids: bool, args: &Map<String, Value>, symbols: &[openecraft_core::model::symlib::UserSymbol], start: Option<(&[u64], &str)>) -> (Result<Value, String>, Option<Vec<openecraft_core::engine::Op>>, Option<(Vec<String>, openecraft_core::routing3d::glands::Glands)>) {
        let mut fixups = None;
        let (result, ops) = match &command.ctx {
            Some(body) => {
                let mut ctx = Ctx::new(prj);
                let start_next = |p: &mut Project, (pages, date): (&[u64], &str)| {
                    let author = openecraft_core::settings::signer(&[], &p.info.creator);
                    openecraft_core::revision::start_next(p, pages, date, &author).map(|_| ())
                };
                // A command that is no typed one (an external plugin's) starts the revision where old files repeat ids too.
                let added = match symbols {
                    [] => Ok(()),
                    _ => ctx.edit(|p| {
                        add_symbols(p, symbols);
                        Ok(())
                    }),
                };
                let mut result = added
                    .and_then(|()| match start {
                        Some(start) if crate::builtin::TYPED.contains(&command.name.as_str()) => ctx.edit(|p| start_next(p, start)),
                        Some(start) => edit_copy(&mut ctx, |p| start_next(p, start)),
                        None => Ok(()),
                    })
                    .and_then(|()| body(&mut ctx, &Args(args)));
                // Further placements follow their function (its tag, its data when it was deleted), before the ids are synced.
                if result.is_ok() && openecraft_core::placements::touched(ctx.ops()) {
                    let before = history.committed();
                    let follow = openecraft_core::placements::changes(ctx.project(), before);
                    if !follow.is_empty() {
                        result = result.and_then(|v| ctx.edit(|p| { follow.apply(p, before); Ok(()) }).map(|_| v));
                    }
                }
                // The ids of new devices are part of the step (`names`), not a leftover of it; they change the fields beside the pages only.
                if sync_ids {
                    result = result.and_then(|v| ctx.beside_pages().edit(|p| { p.sync_device_ids(); Ok(()) }).map(|_| v));
                }
                // The fixups are part of the command's ops too, so they are no breach of TYPED.
                if result.is_ok() {
                    let before = history.committed();
                    let mut done = None;
                    let mut back = Vec::new();
                    // Without structure boxes or regions that give identifiers the devices do not follow them, and the glands look at the pages the ops name only: no copy of the project.
                    let boxes = |p: &Project| p.pages.iter().any(openecraft_core::structure::has_givers);
                    let named = (!boxes(ctx.project()) && !boxes(before)).then(|| openecraft_core::changes::ChangeSet::of_ops_in(ctx.ops(), ctx.project()).only_pages()).flatten();
                    // Definition points follow their wires: an edit of their pages alone, most steps need none.
                    let loose = openecraft_core::conndef::loose_pages(ctx.project(), before, named.as_deref());
                    if !loose.is_empty() {
                        let bound = ctx.on_pages(&loose).edit(|p| {
                            openecraft_core::conndef::follow(p, before, Some(&loose));
                            Ok(())
                        });
                        // Where old files repeat ids the points are bound at the next open.
                        bound.unwrap_or_default();
                    }
                    if named.is_some() {
                        ctx.beside_pages();
                    }
                    // Where old files repeat ids the fixups cannot be typed ops: they are left to `run_txn`, which runs them on the
                    // project, and the step takes them as what differs beyond the ops.
                    let edited = ctx.edit(|p| {
                        let kept = if named.is_some() { Vec::new() } else { openecraft_core::structure_boxes::follow(p, before) };
                        let glands = openecraft_core::routing3d::glands::follow(p, before, named.as_deref());
                        // The accepted messages of what the step deleted go with it (beside the pages).
                        openecraft_core::checks::follow(p, before, named.as_deref());
                        // A deleted terminal leaves the jumpers of its strip in the same step (plan 2.21, decision B).
                        openecraft_core::model::jumper_links::follow(p, before, named.as_deref());
                        // The core rows of the cables follow the cores of the wires (plan 2.29, PR 2); the fields they
                        // take over are cleared below, in a step of the pages, where this one lies beside them.
                        if named.is_some() {
                            back = openecraft_core::line::follow_rows(p, before, named.as_deref());
                        } else {
                            openecraft_core::line::follow(p, before, None);
                        }
                        // An identifier the renamed devices no longer use is dropped in this step, not in the next one.
                        if sync_ids {
                            p.sync_device_ids();
                        }
                        // The library items lie beside the pages: a step that names pages only may still add, remove or rename one
                        // (it compares their keys, no copy).
                        p.follow_library_ids(before);
                        done = Some((kept, glands));
                        Ok(())
                    });
                    let edited = match &named {
                        Some(pages) if edited.is_ok() => ctx.on_pages(pages).edit(|p| {
                            openecraft_core::line::settle_given(p, before, Some(pages), &back);
                            Ok(())
                        }),
                        _ => edited,
                    };
                    if edited.is_ok() {
                        fixups = done;
                    }
                }
                // A command that failed takes its ops back, so that the project is as it was.
                if result.is_err() {
                    ctx.rollback();
                }
                (result, Some(ctx.into_ops()))
            }
            None => {
                add_symbols(prj, symbols);
                let started = match start {
                    Some((pages, date)) => {
                        let author = openecraft_core::settings::signer(&[], &prj.info.creator);
                        openecraft_core::revision::start_next(prj, pages, date, &author).map(|_| ())
                    }
                    None => Ok(()),
                };
                let result = started.and_then(|()| (command.run)(prj, &Args(args)));
                if result.is_ok() {
                    let before = history.committed();
                    openecraft_core::placements::changes(prj, before).apply(prj, before);
                }
                (result, None)
            }
        };
        (result, ops, fixups)
    }

    /// Issues of all checks; a failing check is reported as error.
    /// Runs the enabled checks; the project's check settings change levels, hide
    /// switched off messages and mark accepted ones.
    /// The checks run at the same time where the platform has threads.
    pub fn check(&self, prj: &Project, an: &Analysis) -> Vec<Issue> {
        run_checks(self.checks(), prj, an)
    }

    /// A check run of a scope ([`run_check`]): the issues after it, from those of the run before (`previous`).
    pub fn check_run(&self, prj: &Project, an: &Analysis, run: &CheckRun, previous: &[Issue]) -> Vec<Issue> {
        run_check(self.checks(), prj, an, run, previous)
    }

    /// Like [`Plugins::check`], keeping the results of the checks that declare what they read in `queries`.
    pub fn check_in(&self, queries: &mut CheckQueries, prj: &Project, an: &Analysis) -> Vec<Issue> {
        run_checks_in(queries, self.checks(), prj, an)
    }
}

/// [`Plugins::finding`] of these checks.
pub fn finding_of<'a>(checks: impl IntoIterator<Item = &'a Check>, prj: &Project, key: &str) -> Option<Issue> {
    let check = checks.into_iter().find(|c| c.name == accepted_check(key))?;
    let found = openecraft_core::frame::with_column_offsets(prj, || (check.run)(prj, &Analysis::build(prj))).ok()?;
    found.into_iter().map(|i| Issue { check: check.name.clone(), ..i }).find(|i| i.finding_key() == key || i.former_key().as_deref() == Some(key))
}

/// Adds symbols of plugins to the library of the project, which keeps its manual order. Without any the library stays
/// shared with the copies of the project.
fn add_symbols(prj: &mut Project, symbols: &[openecraft_core::model::symlib::UserSymbol]) {
    if !symbols.is_empty() {
        openecraft_core::symlib::merge(&mut prj.symbols, openecraft_core::symlib::SymbolLibrary { symbols: symbols.to_vec() });
    }
}

/// The error of a command as the command line and MCP show it: an edit of released pages names the parameter that
/// starts the next revision. Its kind (`locked`) stays with the new text.
fn command_error(e: String) -> String {
    match openecraft_core::model::released::take(&e) {
        Some(refusal) => error_kind::coded(ErrorKind::Locked, refusal.command_message()),
        None => e,
    }
}

/// Runs `checks` that the project enables (e.g. the checks of [`Plugins::checks`] taken
/// along to another thread) with the project's settings applied to what they find.
pub fn run_checks<'a>(checks: impl IntoIterator<Item = &'a Check>, prj: &Project, an: &Analysis) -> Vec<Issue> {
    // Nothing is kept for a run after this one: every check runs its function, no area is copied.
    checks_until(None, checks, prj, an, &|| false).unwrap_or_default()
}

/// Like [`run_checks`], with the results of `queries` from the runs before: a check that
/// declares what it reads runs again only when that changed; the others run now, at the
/// same time where the platform has threads. The issues follow the order of the checks.
pub fn run_checks_in<'a>(queries: &mut CheckQueries, checks: impl IntoIterator<Item = &'a Check>, prj: &Project, an: &Analysis) -> Vec<Issue> {
    run_checks_until(queries, checks, prj, an, &|| false).unwrap_or_default()
}

/// Like [`run_checks_in`], asking `cancelled` before each check: once it says yes no
/// further check starts and the result is `None` (what ran is dropped), so a job whose
/// project changed meanwhile stops at its next check instead of after the last one.
pub fn run_checks_until<'a>(queries: &mut CheckQueries, checks: impl IntoIterator<Item = &'a Check>, prj: &Project, an: &Analysis, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Issue>> {
    checks_until(Some(queries), checks, prj, an, cancelled)
}

/// [`run_checks_until`], with the queries or without (each check runs its function).
fn checks_until<'a>(queries: Option<&mut CheckQueries>, checks: impl IntoIterator<Item = &'a Check>, prj: &Project, an: &Analysis, cancelled: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Issue>> {
    use openecraft_core::ext::cancel;
    let checks: Vec<&Check> = checks.into_iter().filter(|c| c.runs(prj)).collect();
    if cancelled() {
        return None;
    }
    let mut queries = queries;
    if let Some(q) = &mut queries {
        q.prepare(checks.iter().copied(), prj, an);
    }
    let asked = queries.as_deref();
    // Once a check saw the cancel, the others do not ask again.
    let stopped = std::sync::atomic::AtomicBool::new(false);
    let found = openecraft_core::frame::with_column_offsets(prj, || openecraft_core::analysis::par_map(&checks, |c| {
        if stopped.load(std::sync::atomic::Ordering::Relaxed) || cancelled() {
            stopped.store(true, std::sync::atomic::Ordering::Relaxed);
            return None;
        }
        let (found, ended) = cancel::until(cancelled, || {
            let kept = asked.and_then(|q| q.ask(c, prj, an));
            // A check that was ended is not run again.
            if cancel::seen() {
                return Vec::new();
            }
            kept.unwrap_or_else(|| match (c.run)(prj, an) {
                Ok(found) => found,
                Err(e) => vec![openecraft_core::issue!(Severity::Error, None, "Check {} failed: {}", c.name, e)],
            })
        });
        if ended {
            stopped.store(true, std::sync::atomic::Ordering::Relaxed);
            return None;
        }
        Some(found)
    }));
    let found: Vec<Vec<Issue>> = found.into_iter().collect::<Option<_>>()?;
    if let Some(q) = queries {
        // One that failed is asked again at the next open.
        q.note(checks.iter().copied().zip(&found).filter(|(_, found)| !found.iter().any(is_failure)));
    }
    let labelled = checks.iter().zip(found).flat_map(|(c, issues)| {
        issues.into_iter().map(|mut i| {
            i.check = c.name.clone();
            i
        })
    });
    Some(openecraft_core::checks::apply_settings(prj, labelled.collect()))
}

/// The message of a check that failed.
const FAILED: &str = "Check {} failed: {}";

/// The issue says that its check failed: it found nothing else then.
pub(crate) fn is_failure(i: &Issue) -> bool {
    i.key() == Some(FAILED)
}

/// The name of the check that found an accepted issue, from its stored finding key
/// (`Issue::finding_key`, the code `check.template` or `check`).
pub fn accepted_check(id: &str) -> &str {
    openecraft_core::issue::key_check(id)
}

/// A check run of a scope (roadmap F15.3) with the project's settings applied: the issues
/// after it, from those of the run before (`previous`; empty on the command line).
///
/// - A local check with an entry per page ([`Check::pages`]) is asked about the pages of the
///   scope only; every other check runs whole and keeps the issues in the scope
///   ([`CheckRun::covering`]: by its target or any of its objects; an issue without either
///   lies in no scope but the project). Of a check asked about some pages only, the scope
///   holds its issues on those pages: it was not asked about the others.
/// - The issues of `previous` outside the scope stay as they are; those inside are replaced.
/// - Completed only: only the checks with an accepted issue run, and only the accepted
///   issues of the scope are replaced: those still found stay, the others are gone, and
///   every other issue of `previous` stays as it was. New issues are not added.
///
/// No query is kept: a scoped result is no result of the whole project.
pub fn run_check<'a>(checks: impl IntoIterator<Item = &'a Check>, prj: &Project, an: &Analysis, run: &CheckRun, previous: &[Issue]) -> Vec<Issue> {
    let completed: std::collections::BTreeSet<&str> = prj.check_settings.accepted.iter().map(|a| accepted_check(&a.id)).collect();
    let checks: Vec<&Check> = checks.into_iter().filter(|c| c.runs(prj)).filter(|c| !run.completed_only || completed.contains(c.name.as_str())).collect();
    let pages = run.pages().map(|p| p.into_iter().filter(|p| *p < prj.pages.len()).collect::<Vec<usize>>());
    let failed = |c: &Check, e: String| vec![openecraft_core::issue!(Severity::Error, None, "Check {} failed: {}", c.name, e)];
    let found = openecraft_core::analysis::par_map(&checks, |c| match (&c.pages, &pages) {
        (Some(some), Some(pages)) => some(prj, an, pages).unwrap_or_else(|e| failed(c, e)),
        _ => (c.run)(prj, an).unwrap_or_else(|e| failed(c, e)),
    });
    let labelled = checks.iter().zip(found).flat_map(|(c, issues)| {
        issues.into_iter().map(|mut i| {
            i.check = c.name.clone();
            i
        })
    });
    // A check that failed is reported whatever the scope, in place of its failure before.
    let ran: std::collections::BTreeSet<&str> = checks.iter().map(|c| c.name.as_str()).collect();
    let failure = is_failure;
    let covers = run.covering(prj);
    let paged: std::collections::BTreeSet<&str> = checks.iter().filter(|c| c.pages.is_some() && pages.is_some()).map(|c| c.name.as_str()).collect();
    let asked = |i: &Issue| !paged.contains(i.check.as_str()) || i.target.is_some_and(|t| pages.as_ref().is_some_and(|p| p.contains(&t.0)));
    let replaced = |i: &Issue| (failure(i) && ran.contains(i.check.as_str())) || (covers(i) && asked(i) && (!run.completed_only || i.accepted));
    let fresh = openecraft_core::checks::apply_settings(prj, labelled.collect()).into_iter().filter(|i| failure(i) || replaced(i));
    let mut issues: Vec<Issue> = previous.iter().filter(|i| !replaced(i)).cloned().chain(fresh).collect();
    issues.sort_by_key(|i| i.severity);
    issues
}

/// Changes the project of `ctx` by `f` on a copy and records what it did as typed ops (`engine::diff`), where old files
/// repeat ids with the pages, device rows or parts set whole: for the body of a command that is no typed one (an external
/// plugin's), which `Ctx::edit` would refuse there. A failing `f` changes nothing.
pub(crate) fn edit_copy<R>(ctx: &mut Ctx, f: impl FnOnce(&mut Project) -> Result<R, String>) -> Result<R, String> {
    let mut next = ctx.project().clone();
    let r = f(&mut next)?;
    for op in openecraft_core::engine::diff(ctx.project(), &next) {
        ctx.apply(op)?;
    }
    Ok(r)
}

/// The event of the changes `changes`, at `revision`.
/// The event of `changes` with the ids of `objects`; one of `everything` when the objects are not all known.
fn event_of(changes: &openecraft_core::changes::ChangeSet, objects: &openecraft_core::changes::Objects, revision: u64) -> crate::ProjectEvent {
    use openecraft_core::changes::Input;
    let mut e = crate::ProjectEvent { revision, everything: objects.partial, ..Default::default() };
    for ((change, kind), ids) in &objects.ids {
        e.objects.entry(change.name()).or_default().insert(*kind, ids.iter().copied().collect());
    }
    for input in &changes.0 {
        match input {
            Input::Page(id) => e.pages.push(*id),
            Input::Enclosure(id) => e.enclosures.push(*id),
            Input::Pages => e.areas.push("pages".into()),
            Input::Layout => e.areas.push("layout".into()),
            Input::Area(name) => e.areas.push((*name).into()),
            // Beside `Area("devices")`, which the event names.
            Input::Device(_) | Input::Record(..) => {}
            Input::All => e.everything = true,
        }
    }
    e
}

#[cfg(test)]
mod tests;
