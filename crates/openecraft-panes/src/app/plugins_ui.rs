//! Plugins menu and windows: commands of the plugins with a form for their parameters,
//! plugin reports and exports, and the plugin manager (enable / disable, load errors).

use crate::jobs::Job;
use crate::plugin_commands::PluginCommands;
use crate::session::Session;
use openecraft_api::params::{text, Param};
use openecraft_api::trust::{brief, Archive, Signature};
use openecraft_api::{Command, Origin, PluginPane, Plugins, Table, PLUGIN_PATH_VAR};
use openecraft_core::model::scripts::Script;
use openecraft_core::model::Project;
use openecraft_i18n::{tr, tr_fmt, Lang};
use openecraft_plugin_trust::gate::Judged;
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::ui_kit::{card, card_header, chip, row_from_right, toolbar};
use openecraft_ui::row_menu::{self, Offered};
use egui::RichText;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};

pub mod installs;
pub mod trust;

/// Storage key of the disabled plugin ids.
pub const STORAGE_KEY: &str = "disabled_plugins";
pub const FOLDERS_KEY: &str = "plugin_folders";
/// Storage key of the stored scripts that may run by themselves on this computer (`openecraft_api::trigger_key`).
pub const TRIGGERS_KEY: &str = "script_triggers";

/// Key of the plugins loaded from files in the app's store: a ZIP of their archives, too large for the settings.
const ARCHIVES_KEY: &str = openecraft_client::places::KEPT_PLUGINS;

/// The name, no id of a plugin, under which a stored ZIP that cannot be read is kept in the next one.
const UNREADABLE: &str = "unreadable store";

/// The name, no id of a plugin, of the user's answers in that ZIP: the digests of the archives trusted, by the id of the
/// plugin. A ZIP without it is from a version that kept nothing the user had not said yes to.
const ANSWERS: &str = "trusted by the user";

/// An archive kept in the store that does not load now: it stays there until the user removes it.
pub struct NotLoaded {
    /// The id of the plugin, or [`UNREADABLE`].
    name: String,
    bytes: Vec<u8>,
    error: String,
    /// It was switched off.
    off: bool,
    /// Nobody here said yes to it, and nobody has to: the question for the user, until it is answered.
    asked: Option<AskedFile>,
}

/// What the store holds.
#[derive(Default)]
struct Kept {
    archives: Vec<KeptArchive>,
    /// The answers of the user ([`ANSWERS`]).
    trusted: BTreeMap<String, String>,
}

struct KeptArchive {
    name: String,
    bytes: Vec<u8>,
    /// The user said yes to it before answers were kept.
    trusted: bool,
}

impl Kept {
    /// Adds the files of a stored ZIP, one of them for each plugin; those added before are newer.
    fn add(&mut self, mut files: Vec<(String, Vec<u8>)>) {
        let answers = files.iter().position(|(name, _)| name == ANSWERS).map(|at| files.swap_remove(at).1);
        // Answers that cannot be read are none: their plugins ask.
        let read: Option<BTreeMap<String, String>> = answers.map(|a| serde_json::from_slice(&a).unwrap_or_default());
        let trusted = read.is_none();
        for (id, digest) in read.into_iter().flatten() {
            self.trusted.entry(id).or_insert(digest);
        }
        for (name, bytes) in files {
            if !self.archives.iter().any(|a| a.name == name) {
                self.archives.push(KeptArchive { name, bytes, trusted });
            }
        }
    }
}

/// What the stored ZIP `kept` holds, also that of one that could not be read before.
fn read_kept(kept: Vec<u8>) -> Kept {
    let mut all = Kept::default();
    let unread = match openecraft_core::zip::read_zip(&kept) {
        Ok(files) => {
            let (files, unread): (Vec<_>, Vec<_>) = files.into_iter().partition(|(name, _)| name != UNREADABLE);
            all.add(files);
            unread
        }
        Err(_) => vec![(UNREADABLE.into(), kept)],
    };
    for (name, bytes) in unread {
        match openecraft_core::zip::read_zip(&bytes) {
            Ok(files) => all.add(files),
            Err(_) => all.archives.push(KeptArchive { name, bytes, trusted: false }),
        }
    }
    all
}

/// What the user has to know of a plugin loaded from an archive: who made it, its signature and what it may do.
pub fn archive_facts(a: &Archive) -> [(&'static str, String); 3] {
    let signature = match &a.signature {
        Signature::None => tr("No signature").to_string(),
        Signature::Unknown(key) => tr_fmt!("Signed with a key that nobody here confirmed: {}", key),
        Signature::Trusted(key) => tr_fmt!("Signed with a trusted key: {}", key),
    };
    let author = if a.author.trim().is_empty() { "-".into() } else { brief(&a.author) };
    [(tr("Names as its author"), author), (tr("Signature"), signature), (tr("What it may do"), a.abilities.text().into())]
}

/// The message after the plugin `id` was loaded from an archive.
pub fn loaded_text(plugins: &openecraft_api::Plugins, id: &str) -> String {
    let Some(l) = plugins.list().iter().find(|l| l.info.id == id) else { return String::new() };
    let mut text = tr_fmt!("Plugin {} loaded", brief(openecraft_api::params::text(&l.info.name)));
    for (name, value) in l.archive.iter().flat_map(|a| archive_facts(a)) {
        text += &format!("\n{name}: {value}");
    }
    text
}

/// The plugin of a file the user chose, or of one kept that is no longer trusted, which waits for the answer whether it may load.
pub struct AskedFile {
    pub file: String,
    pub info: openecraft_api::Info,
    pub archive: Archive,
    /// Which question of this session it is.
    nr: u64,
}

#[derive(Default)]
pub struct PluginsUi {
    /// Plugin manager window.
    pub open: bool,
    pub folder: String,
    pub folders: Vec<String>,
    /// The plugins installed on this computer.
    pub installs: installs::Installs,
    /// Whether external plugins may start.
    pub trust: trust::Asks,
    /// The stored scripts the user allowed to run by themselves, and those not allowed in this session, by their key.
    pub trusted: Vec<String>,
    pub declined: Vec<String>,
    /// Command whose parameters are entered, with the text typed per parameter.
    pub command: Option<(Command, Vec<String>)>,
    /// Answer of the last command run.
    pub result: Option<Result<String, String>>,
    /// Report shown: its title and table.
    pub report: Option<(String, String, Result<Table, String>)>,
    /// Pane chosen in Plugin panes.
    pub pane: String,
    /// The cell of a record that is typed in.
    cell: crate::app::records_ui::Cell,
    /// The tables of the panes shown, and the jobs making them.
    pane_tables: HashMap<PaneKey, (MadeOf, Result<Table, String>)>,
    pane_jobs: HashMap<PaneKey, (MadeOf, Job<Result<Table, String>>)>,
    /// Where the plugins loaded from files are kept.
    store: Option<openecraft_ui::io::Store>,
    /// The plugins switched off, until the store has given those kept there.
    waiting: Option<Vec<String>>,
    /// The store could not be read: nothing is written over what it may hold.
    unread: bool,
    /// The archives of the store that do not load now.
    not_loaded: Vec<NotLoaded>,
    /// The digests of the archives the user said yes to, by the id of the plugin, as long as they are kept.
    trusted_files: BTreeMap<String, String>,
    asked_file: Option<AskedFile>,
    /// How many files were asked about.
    file_questions: u64,
}

impl PluginsUi {
    pub fn with_folders(folders: Vec<String>) -> Self {
        Self { folders, ..Default::default() }
    }

    /// With the answers of the user for external plugins.
    pub fn with_asks(self, trust: trust::Asks) -> Self {
        Self { trust, ..self }
    }

    /// With the stored scripts allowed to run by themselves in earlier sessions.
    pub fn with_trusted(self, trusted: Vec<String>) -> Self {
        Self { trusted, ..self }
    }

    /// Reads the plugins kept in `store`; `disabled`: the ids switched off in the last session.
    pub fn with_store(self, store: openecraft_ui::io::Store, ctx: &egui::Context, disabled: Vec<String>) -> Self {
        store.load(ctx, ARCHIVES_KEY);
        Self { store: Some(store), waiting: Some(disabled), ..self }
    }

    /// Loads the plugins kept in the store once they are read; true when there are any.
    pub fn load_kept(&mut self, plugins: &mut openecraft_api::Plugins) -> bool {
        if self.waiting.is_none() {
            return false;
        }
        let Some((store, (_, kept))) = self.store.as_ref().and_then(|s| Some((s, s.poll()?))) else { return false };
        if store.unread(ARCHIVES_KEY) {
            self.unread = true;
            plugins.errors.push(tr("The plugins kept from earlier sessions could not be read. They are left as they are; plugins loaded from a file now are for this session only.").to_string());
            return false;
        }
        let disabled = self.waiting.take().unwrap_or_default();
        let Some(kept) = kept else { return false };
        let kept = read_kept(kept);
        let any = !kept.archives.is_empty();
        self.trusted_files.extend(kept.trusted);
        for KeptArchive { name, bytes, trusted } in kept.archives {
            // One loaded meanwhile is newer.
            if plugins.list().iter().any(|l| l.archive.is_some() && l.info.id == name) {
                continue;
            }
            let off = disabled.contains(&name);
            // Being kept is no answer: its key may have been withdrawn, or the company may have chosen another one.
            let (error, asked) = match self.judged(&name, bytes.clone()) {
                Err(e) => (e, None),
                Ok((info, archive, judged)) if !judged.loads && !trusted => {
                    self.file_questions += 1;
                    (tr("not answered").to_string(), Some(AskedFile { file: name.clone(), info, archive, nr: self.file_questions }))
                }
                Ok((info, archive, judged)) => {
                    // From before answers were kept.
                    if trusted {
                        self.trusted_files.insert(info.id, judged.digest);
                    }
                    match self.load_judged(plugins, &name, archive.bytes) {
                        Ok(id) => {
                            plugins.set_enabled(&id, !off);
                            continue;
                        }
                        Err(e) => (e, None),
                    }
                }
            };
            self.not_loaded.push(NotLoaded { name, bytes, error, off, asked });
        }
        any
    }

    /// The gate for archives, with what the user said to those kept.
    fn gate(&self) -> openecraft_plugin_trust::Trust {
        let mut trust = self.trust.gate();
        trust.answers.extend(self.trusted_files.values().map(|digest| (digest.clone(), true)));
        trust
    }

    /// What the archive `file` says about its plugin and what the gate says to it; an error when it is refused.
    fn judged(&self, file: &str, bytes: Vec<u8>) -> Result<(openecraft_api::Info, Archive, Judged), String> {
        let (trust, judged) = (self.gate(), std::cell::RefCell::new(None));
        let (info, archive) = openecraft_api::trust::archived(file, bytes, &|a| {
            let j = trust.archive(a)?;
            let signature = j.signature.clone();
            judged.replace(Some(j));
            Ok(signature)
        })?;
        let judged = judged.into_inner().ok_or_else(|| tr("not answered").to_string())?;
        Ok((info, archive, judged))
    }

    /// Loads an archive the gate lets load; its id.
    fn load_judged(&self, plugins: &mut openecraft_api::Plugins, file: &str, bytes: Vec<u8>) -> Result<String, String> {
        let trust = self.gate();
        plugins.load_archive(file, bytes, &|a| match trust.archive(a)? {
            j if j.loads => Ok(j.signature),
            _ => Err(tr("not answered").to_string()),
        })
    }

    /// The ids of the plugins switched off, those held back and those of the store that are not loaded among them.
    pub fn disabled(&self, plugins: &openecraft_api::Plugins) -> Vec<String> {
        let mut ids = self.trust.disabled(plugins);
        let waiting = self.waiting.iter().flatten().filter(|id| !ids.contains(id) && !plugins.list().iter().any(|l| l.info.id == **id));
        ids.extend(waiting.cloned().collect::<Vec<_>>());
        ids.extend(self.not_loaded.iter().filter(|n| n.off && !ids.contains(&n.name)).map(|n| n.name.clone()).collect::<Vec<_>>());
        ids
    }

    /// Loads the WASM plugin of a file (a ZIP archive) the user chose; its id. `None`: it is unsigned, or signed with a
    /// key nobody here trusts, and waits for the answer ([`Self::asked_file`]). One the company chose is not asked about,
    /// another version of it is refused. A signature that does not match its files is refused, and a file the user said yes
    /// to is not asked about again while it is kept.
    pub fn choose_file(&mut self, plugins: &mut openecraft_api::Plugins, file: &str, bytes: Vec<u8>) -> Result<Option<String>, String> {
        self.asked_file = None;
        self.kept_first(plugins)?;
        let (info, archive, judged) = self.judged(file, bytes)?;
        if judged.loads {
            return self.load_and_keep(plugins, file, archive.bytes).map(Some);
        }
        self.file_questions += 1;
        self.asked_file = Some(AskedFile { file: file.to_string(), info, archive, nr: self.file_questions });
        Ok(None)
    }

    /// The file to ask about now: the one the user chose, then those kept.
    pub fn asked_file(&self) -> Option<&AskedFile> {
        self.asked_file.as_ref().or_else(|| self.not_loaded.iter().find_map(|n| n.asked.as_ref()))
    }

    /// The answer for [`Self::asked_file`]: the file and the id of its plugin, loaded after a yes. A no leaves everything as
    /// it was: a kept one stays kept, does not run and asks at the next start.
    pub fn answer_file(&mut self, plugins: &mut openecraft_api::Plugins, trusted: bool) -> Option<(String, Result<String, String>)> {
        if let Some(asked) = self.asked_file.take() {
            return trusted.then(|| (asked.file.clone(), self.load_file(plugins, &asked.file, asked.archive.bytes)));
        }
        let kept = self.not_loaded.iter_mut().find(|n| n.asked.is_some())?;
        let (asked, name, off) = (kept.asked.take()?, kept.name.clone(), kept.off);
        if !trusted {
            kept.error = tr("not trusted").to_string();
            return None;
        }
        let loaded = self.load_file(plugins, &asked.file, asked.archive.bytes);
        match &loaded {
            Ok(id) => plugins.set_enabled(id, !off),
            Err(e) => self.not_loaded.iter_mut().filter(|n| n.name == name).for_each(|n| n.error = e.clone()),
        }
        Some((asked.file, loaded))
    }

    /// Loads the WASM plugin of a file the user said yes to and keeps it for the next sessions with that answer; its id.
    fn load_file(&mut self, plugins: &mut openecraft_api::Plugins, file: &str, bytes: Vec<u8>) -> Result<String, String> {
        self.kept_first(plugins)?;
        let (info, archive, judged) = self.judged(file, bytes)?;
        let before = self.trusted_files.insert(info.id.clone(), judged.digest);
        let loaded = self.load_and_keep(plugins, file, archive.bytes);
        if loaded.is_err() {
            match before {
                Some(digest) => self.trusted_files.insert(info.id, digest),
                None => self.trusted_files.remove(&info.id),
            };
        }
        loaded
    }

    fn load_and_keep(&mut self, plugins: &mut openecraft_api::Plugins, file: &str, bytes: Vec<u8>) -> Result<String, String> {
        let id = self.load_judged(plugins, file, bytes)?;
        // It takes the place of the one kept under its id.
        self.not_loaded.retain(|n| n.name != id);
        self.keep(plugins);
        Ok(id)
    }

    /// Loads those kept before another one is: writing without them would lose them.
    fn kept_first(&mut self, plugins: &mut openecraft_api::Plugins) -> Result<(), String> {
        self.load_kept(plugins);
        if self.waiting.is_some() && !self.unread {
            return Err(tr("The plugins of the last session are still being read. Try again in a moment.").to_string());
        }
        Ok(())
    }

    /// Takes out an archive of the store that does not load, by its name there.
    pub fn remove_not_loaded(&mut self, plugins: &openecraft_api::Plugins, name: &str) {
        self.not_loaded.retain(|n| n.name != name);
        self.trusted_files.remove(name);
        self.keep(plugins);
    }

    /// The kept plugins that do not load, in the Plugins pane; the name of the one the user removes.
    pub fn not_loaded_card(&self, ui: &mut egui::Ui) -> Option<String> {
        if self.not_loaded.is_empty() {
            return None;
        }
        let mut removed = None;
        card(ui, |ui| {
            card_header(ui, tr("Kept plugins that do not load"));
            ui.weak(tr("They stay kept and are tried again at the next start."));
            for n in &self.not_loaded {
                let menu = row_menu::begin(ui, ("not loaded", &n.name));
                ui.horizontal_wrapped(|ui| {
                    ui.strong(if n.name == UNREADABLE { tr("Plugins of an earlier session").to_string() } else { brief(&n.name) });
                    if ui.button(tr("Remove")).offered(tr("Remove")).clicked() {
                        removed = Some(n.name.clone());
                    }
                    ui.label(&n.error);
                });
                menu.end(ui);
            }
        });
        ui.add_space(6.0);
        removed
    }

    /// Takes out the plugin `id` loaded from a file, for the next sessions too.
    pub fn remove_file(&mut self, plugins: &mut openecraft_api::Plugins, id: &str) {
        if plugins.remove_archive(id) {
            self.trusted_files.remove(id);
            self.keep(plugins);
        }
    }

    fn keep(&self, plugins: &openecraft_api::Plugins) {
        let Some(store) = self.store.as_ref().filter(|_| !self.unread) else { return };
        let mut zip = openecraft_core::zip::ZipWriter::new("2026-01-01");
        for l in plugins.list() {
            if let Some(archive) = &l.archive {
                zip.add(&l.info.id, &archive.bytes);
            }
        }
        for n in &self.not_loaded {
            zip.add(&n.name, &n.bytes);
        }
        zip.add(ANSWERS, &serde_json::to_vec(&self.trusted_files).unwrap_or_default());
        store.store(ARCHIVES_KEY, zip.finish());
    }

    /// Drops what the panes of the plugins showed of the project of a window that was closed.
    pub fn forget_project(&mut self, project: u32) {
        self.pane_tables.retain(|(p, _), _| *p != project);
        self.pane_jobs.retain(|(p, _), _| *p != project);
    }

    pub fn folders(&self) -> &[String] {
        &self.folders
    }

    pub fn load_folder(&mut self, plugins: &mut openecraft_api::Plugins) -> bool {
        let folder = self.folder.trim();
        if folder.is_empty() || self.folders.iter().any(|p| p == folder) {
            return false;
        }
        let errors = plugins.errors.len();
        let loaded = plugins.list().len();
        plugins.load_dir(std::path::Path::new(folder), &self.trust.gate());
        if plugins.errors.len() != errors && plugins.list().len() == loaded {
            return false;
        }
        self.folders.push(folder.to_string());
        true
    }
}

/// The script of `prj` that was to run by itself and that the user was not asked for yet; none that is no command any
/// more (the plugin of the scripts switched off), since nothing would run it.
pub fn trigger_to_allow(plugins: &openecraft_api::Plugins, st: &PluginsUi, prj: &Project) -> Option<Script> {
    plugins.held_back().into_iter().find(|s| {
        let key = openecraft_api::trigger_key(s);
        let offered = || plugins.command_of(prj, &s.command()).and_then(|c| c.script).is_some_and(|now| *now == *s);
        !st.trusted.contains(&key) && !st.declined.contains(&key) && offered()
    })
}

/// How long the buttons of [`trigger_ask_window`] take no click once it opened, in seconds.
pub const TRIGGER_ASK_WAIT: f64 = 1.0;

/// Whether the question `id`, drawn in this frame, is open for [`TRIGGER_ASK_WAIT`]. After a frame without it (another
/// project shown) it opens anew.
fn wait_to_answer(ctx: &egui::Context, id: impl std::hash::Hash + std::fmt::Debug) -> bool {
    let now = ctx.input(|i| i.time);
    let (id, frame) = (egui::Id::unique(id), ctx.cumulative_frame_nr());
    let opened = ctx.data_mut(|d| {
        let opened = d.get_temp::<(f64, u64)>(id).filter(|(_, seen)| seen + 1 >= frame).map_or(now, |(opened, _)| opened);
        d.insert_temp(id, (opened, frame));
        opened
    });
    let wait = opened + TRIGGER_ASK_WAIT - now;
    if wait > 0.0 {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
    }
    wait <= 0.0
}

/// The window that asks the user to let a stored script run by itself; `changes`: the commands by which it changes the
/// project. True when allowed, false when not. It opens by itself while the user draws: its buttons take a click only
/// after [`TRIGGER_ASK_WAIT`], so that one meant for the drawing answers nothing.
pub fn trigger_ask_window(script: &Script, changes: &[String], ctx: &egui::Context) -> Option<bool> {
    let mut answer = None;
    let ready = wait_to_answer(ctx, ("trigger_ask", ctx.viewport_id(), openecraft_api::trigger_key(script)));
    egui::Window::new(tr("Let a script run by itself?")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).show(ctx, |ui| {
        ui.set_max_width(460.0);
        ui.label(tr("This project has a stored script that is to run by itself after changes of the project:"));
        ui.monospace(&script.name);
        if !script.help.trim().is_empty() {
            // Text of the project, of any length: it must not push the buttons out of the window.
            egui::ScrollArea::vertical().id_salt("trigger_help").max_height(120.0).show(ui, |ui| ui.weak(&script.help));
        }
        ui.label(if changes.is_empty() { tr("It only reads the project.") } else { tr("It changes the project with these commands:") });
        if !changes.is_empty() {
            egui::ScrollArea::vertical().id_salt("trigger_commands").max_height(120.0).show(ui, |ui| ui.monospace(changes.join(", ")));
        }
        ui.label(tr("Allow it only if you trust who wrote it. It then runs from the next change on; this computer remembers it until the script is changed."));
        ui.horizontal(|ui| {
            if ui.add_enabled(ready, egui::Button::new(tr("Let it run"))).clicked() {
                answer = Some(true);
            }
            if ui.add_enabled(ready, egui::Button::new(tr("Do not allow"))).clicked() {
                answer = Some(false);
            }
        });
    });
    answer
}

/// The first texts of the form of a command opened from the page `page` (its name) with the items `selection` selected:
/// the required parameters `page`, `id` (one item selected) and `ids` are filled in with them, the others left empty.
pub fn prefill(params: &[Param], page: Option<&str>, selection: &[u64]) -> Vec<String> {
    use openecraft_api::params::Kind;
    params
        .iter()
        .map(|p| match (p.required, &*p.name, &p.kind, page, selection) {
            (true, "page", Kind::Str, Some(page), _) => page.to_string(),
            (true, "id", Kind::Int, _, [id]) => id.to_string(),
            (true, "ids", Kind::Ids, _, ids) => ids.iter().map(u64::to_string).collect::<Vec<_>>().join(","),
            _ => String::new(),
        })
        .collect()
}

/// Arguments from the texts of the form; empty fields are left out.
pub fn form_args(params: &[Param], texts: &[String]) -> Result<Map<String, Value>, String> {
    let mut out = Map::new();
    for (p, t) in params.iter().zip(texts) {
        if t.trim().is_empty() {
            continue;
        }
        let v = p.kind.parse(t).ok_or_else(|| tr_fmt!("Parameter {} has the wrong type", p.name))?;
        out.insert(p.name.to_string(), v);
    }
    Ok(out)
}

/// One parameter of an import as it is filled in (the project import and the import into
/// the open project): a checkbox for a yes or no, else a text field with its name. Gives
/// whether the value was committed: ticked, or its field left.
pub fn param_row(ui: &mut egui::Ui, p: &Param, t: &mut String) -> bool {
    use openecraft_api::params::{text, Kind};
    if p.kind == Kind::Bool {
        let mut on = t.trim() == "true";
        let changed = ui.checkbox(&mut on, text(&p.help)).changed();
        if changed {
            *t = on.to_string();
        }
        return changed;
    }
    ui.horizontal(|ui| {
        ui.label(super::ribbon_ui::humanize(&p.name)).on_hover_text(text(&p.help));
        ui.add(egui::TextEdit::singleline(t).hint_text(text(&p.help)).desired_width(320.0)).lost_focus()
    })
    .inner
}

/// Runs the command `name` of `plugins` as one undo step of the editor (an edit still open is
/// committed first, see `Session::run_command`); a command that is not there, as when its
/// plugin is switched off, is an error.
pub fn run_named(session: &mut crate::session::Session, plugins: &openecraft_api::Plugins, name: &str, args: Value) -> Result<Value, String> {
    let command = plugins.command(name).ok_or_else(|| tr_fmt!("Unknown command: {}", name))?;
    session.run_command(plugins, command, openecraft_core::engine::Origin::Editor, &args.as_object().cloned().unwrap_or_default())
}

/// The arguments `args` of a move command with the item to put it before; without one: the end.
pub fn move_args(mut args: Value, before: Option<String>) -> Value {
    if let Some(b) = before {
        args["before"] = b.into();
    }
    args
}

/// Which pane of a plugin a table is of: the project window it was asked in and the name of the pane.
type PaneKey = (u32, String);

/// What the table of a pane was made of: the state of the project (`Prj::generation`) and the language.
type MadeOf = (u64, Lang);

/// Takes the tables that are ready, and has the one of `pane` made beside the window when it is not of `made_of`: an
/// external plugin may take its time, or hang. A pane is asked once at a time, and not while the mouse is down; what
/// changed meanwhile is asked for afterwards. Answers whether the table is of the project as it is now.
fn refresh_pane(ctx: &egui::Context, st: &mut PluginsUi, pane: &PluginPane, key: &PaneKey, prj: &Project, made_of: MadeOf) -> bool {
    let tables = &mut st.pane_tables;
    st.pane_jobs.retain(|key, (made_of, job)| match job.take() {
        Some(done) => {
            tables.insert(key.clone(), (*made_of, done.unwrap_or_else(Err)));
            false
        }
        None => true,
    });
    if tables.get(key).is_some_and(|(of, _)| *of == made_of) {
        return true;
    }
    if !st.pane_jobs.contains_key(key) && !ctx.input(|i| i.pointer.any_down()) {
        let (prj, run, lang) = (prj.clone(), pane.run.clone(), made_of.1);
        let work = move || openecraft_i18n::with_lang(lang, || run(&prj));
        st.pane_jobs.insert(key.clone(), (made_of, Job::start(pane.name.clone(), ctx, work)));
    }
    false
}

/// What was clicked or typed in Plugin panes.
pub enum PaneAnswer {
    /// The page and item a row leads to.
    Goto(usize, u64),
    /// A command that changes a record, with its arguments; an error is of the value typed.
    Record(Result<(&'static str, Value), String>),
}

/// Plugin panes: the table of the chosen pane of a plugin, made again when the `generation` of the project in the
/// window `project` changes; the earlier one is shown meanwhile. The kinds of records are panes too, by their key,
/// which has a dot and so is no name of a pane.
pub fn plugin_panes(ui: &mut egui::Ui, st: &mut PluginsUi, plugins: &openecraft_api::Plugins, project: u32, prj: &Project, generation: u64) -> Option<PaneAnswer> {
    use crate::app::records_ui;
    let kinds = records_ui::kinds(plugins, prj);
    let panes: Vec<&PluginPane> = plugins.panes().collect();
    let Some(first) = panes.first().map(|p| &p.name).or_else(|| kinds.keys().next()) else {
        ui.weak(tr("No plugin adds a pane."));
        return None;
    };
    if !panes.iter().any(|p| p.name == st.pane) && !kinds.contains_key(&st.pane) {
        st.pane = first.clone();
    }
    let records_of = |key: &str, kind: &openecraft_core::model::records::RecordKind| tr_fmt!("Records: {}", records_ui::title(key, kind));
    let shown = panes.iter().find(|p| p.name == st.pane).map(|p| openecraft_api::params::text(&p.title).to_string()).or_else(|| kinds.get(&st.pane).map(|(kind, _)| records_of(&st.pane, kind)))?;
    let current = ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("plugin_pane").selected_text(shown).show_ui(ui, |ui| {
            for p in &panes {
                ui.selectable_value(&mut st.pane, p.name.clone(), openecraft_api::params::text(&p.title)).on_hover_text(openecraft_api::params::text(&p.help));
            }
            for (key, (kind, _)) in &kinds {
                ui.selectable_value(&mut st.pane, key.clone(), records_of(key, kind));
            }
        });
        let pane = panes.iter().find(|p| p.name == st.pane)?;
        let current = refresh_pane(ui.ctx(), st, pane, &(project, pane.name.clone()), prj, (generation, openecraft_i18n::lang()));
        if !current {
            ui.spinner();
        }
        Some(current)
    });
    if let Some((kind, there)) = kinds.get(&st.pane) {
        ui.separator();
        if !there {
            ui.weak(tr("The plugin of these records is missing or switched off: they can be read only."));
        }
        let may = plugins.command("set_record").is_some_and(|c| plugins.missing_right(c).is_none());
        return records_ui::table(ui, &mut st.cell, prj, &st.pane, kind, *there && may).map(PaneAnswer::Record);
    }
    let current = current.inner?;
    ui.separator();
    let mut jump = None;
    match &st.pane_tables.get(&(project, st.pane.clone()))?.1 {
        Ok(t) if t.rows.is_empty() => {
            ui.weak(tr("Nothing to show."));
        }
        Ok(t) => {
            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| crate::app::electrical_ui::table_rows(ui, "plugin_pane_grid", t, &mut jump));
        }
        Err(e) => {
            ui.label(egui::RichText::new(e).color(crate::style::error()));
        }
    }
    // The rows of an earlier state of the project may lead to other pages by now.
    jump.filter(|_| current).map(|(page, item)| PaneAnswer::Goto(page, item))
}


/// Add plugin symbols: the symbols of the enabled plugins that the project cannot draw yet go into its library, as one
/// step. Answers how many.
pub fn add_plugin_symbols(session: &mut crate::session::Session, plugins: &openecraft_api::Plugins) -> Result<usize, String> {
    let symbols = plugins.symbols_to_add(&session.prj, None);
    let n = symbols.len();
    if n > 0 {
        crate::app::edit_copy(session, "add_plugin_symbols", |prj| {
            openecraft_core::symlib::merge(&mut prj.symbols, openecraft_core::symlib::SymbolLibrary { symbols });
            Ok(())
        })?;
    }
    Ok(n)
}

/// The commands of the enabled plugins by plugin, the stored scripts of the project with those of their plugin.
pub fn plugin_groups(plugins: &Plugins, prj: &Project) -> Vec<(String, Vec<Command>)> {
    let scripts = |id: &str| (id == openecraft_api::builtin::scripts::ID).then(|| plugins.script_commands(prj)).into_iter().flatten();
    let commands = |l: &openecraft_api::Loaded| l.registry.commands.iter().cloned().chain(scripts(&l.info.id)).collect();
    plugins.list().iter().filter(|l| l.enabled && !l.registry.commands.is_empty()).map(|l| (text(&l.info.name).to_string(), commands(l))).collect()
}

/// The commands of the plugins act on the open project: without one (`closed`) they are greyed out
/// (the welcome page), except those that need none (`Command::needs_project`), which run on
/// the empty project behind the welcome page.
pub fn command_enabled(plugins: &Plugins, closed: bool, c: &Command) -> bool {
    (!closed || !c.needs_project) && plugins.missing_right(c).is_none()
}

/// Why a command of a plugin is greyed out.
pub fn command_refusal(plugins: &Plugins, closed: bool, c: &Command) -> String {
    match plugins.missing_right(c) {
        Some(right) if !closed => openecraft_core::collab::needs(right),
        _ => tr("Open or create a project first").to_string(),
    }
}

/// Manage plugins: the plugins with what they add, switched on and off. Why the trust in one could not be taken back
/// is left in `st.trust` for the window to tell. Gives whether the user wants to choose the file of a WASM plugin.
pub fn plugins_pane(session: &mut Session, plugins: &mut Plugins, st: &mut PluginsUi, ui: &mut egui::Ui) -> bool {
    let mut toggled = Vec::new();
    let mut loaded = false;
    let (mut step, mut ask, mut withdraw) = (None, None, None);
    let (mut open_file, mut removed, mut dropped) = (false, None, None);
    ui.scope(|ui| {
        card(ui, |ui| {
            ui.weak(tr_fmt!("Plugins add commands, checks, reports and exports. External plugins are loaded from the folders in the environment variable {} (one subfolder with a plugin.json per plugin).", PLUGIN_PATH_VAR));
            ui.add_space(4.0);
            ui.weak(tr("A WASM plugin runs without access to files and the network. It is loaded from a ZIP file with its plugin.json and its module, and is kept for the next sessions."));
            open_file = ui.button(tr("Load WASM plugin…")).clicked();
            // The browser has neither folders nor programs.
            if !openecraft_ui::io::has_file_system() {
                return;
            }
            ui.add_space(4.0);
            ui.label(tr("Plugin folder"));
            row_from_right(ui, |ui| {
                if ui.add_enabled(!st.folder.trim().is_empty(), egui::Button::new(tr("Load plugins"))).clicked() {
                    loaded = st.load_folder(plugins);
                }
                let w = ui.available_width().max(120.0);
                ui.add(egui::TextEdit::singleline(&mut st.folder).desired_width(w))
                    .on_hover_text(tr("Folder containing plugin subfolders with plugin.json files"));
            });
        });
        ui.add_space(6.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            step = installs::installed_plugins(ui, &mut st.installs, plugins);
            ui.add_space(6.0);
            ask = trust::held_plugins(ui, plugins);
            dropped = st.not_loaded_card(ui);
            for l in plugins.list() {
                let menu = row_menu::begin(ui, ("plugin", &l.info.id));
                card(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let mut on = l.enabled;
                        if ui.checkbox(&mut on, RichText::new(text(&l.info.name)).strong()).offered_switch(tr("Active"), &mut on).changed() {
                            toggled.push((l.info.id.clone(), on));
                        }
                        if !l.info.version.is_empty() {
                            chip(ui, &l.info.version);
                        }
                        match &l.origin {
                            Origin::BuiltIn => {
                                chip(ui, tr("built-in"));
                            }
                            Origin::External(_) if l.archive.is_some() => {
                                chip(ui, "WASM");
                                if ui.button(tr("Remove")).offered(tr("Remove")).clicked() {
                                    removed = Some(l.info.id.clone());
                                }
                            }
                            Origin::External(dir) => {
                                if ui.button(tr("Do not trust any more")).offered(tr("Do not trust any more")).clicked() {
                                    withdraw = Some(dir.clone());
                                }
                                ui.weak(dir.display().to_string());
                            }
                        }
                    });
                    if !l.info.description.is_empty() {
                        ui.label(text(&l.info.description));
                    }
                    for (name, value) in l.archive.iter().flat_map(|a| archive_facts(a)) {
                        ui.horizontal_wrapped(|ui| {
                            ui.weak(name);
                            ui.label(value);
                        });
                    }
                    let r = &l.registry;
                    ui.weak(tr_fmt!("{} commands, {} checks, {} reports, {} exports", r.commands.len(), r.checks.len(), r.reports.len(), r.exporters.len()));
                });
                ui.add_space(6.0);
                menu.end(ui);
            }
            for e in &plugins.errors {
                ui.label(RichText::new(e).color(crate::style::error()));
            }
        });
    });
    if let Some(id) = &removed {
        st.remove_file(plugins, id);
    }
    if let Some(name) = &dropped {
        st.remove_not_loaded(plugins, name);
    }
    if let Some(step) = step {
        loaded |= st.installs.start(step, plugins, &mut st.trust, ui.ctx());
    }
    if let Some(dir) = ask {
        st.trust.open(&dir, plugins);
    }
    if let Some(dir) = withdraw {
        loaded |= st.trust.withdraw(&dir, plugins);
    }
    if loaded || removed.is_some() || !toggled.is_empty() {
        for (id, on) in toggled {
            plugins.set_enabled(&id, on);
        }
        session.plugins_changed();
    }
    open_file
}

/// Plugin commands: every command of the plugins by plugin, with a search; the star
/// pins a command to the Plugins tab. Gives the command clicked. `closed`: no project is open.
pub fn plugin_commands_pane(prj: &Project, plugins: &Plugins, cmds: &mut PluginCommands, closed: bool, ui: &mut egui::Ui) -> Option<Command> {
    let mut start = None;
    let mut star = None;
    let mut moved = None;
    // The favorites as the Plugins tab shows them: of the plugins switched on.
    let groups = plugin_groups(plugins, prj);
    let all: Vec<&Command> = groups.iter().flat_map(|(_, c)| c).collect();
    let favorites: Vec<String> = crate::plugin_commands::pick(&cmds.favorites, &all, |c| &c.name).into_iter().map(|c| c.name.clone()).collect();
    toolbar(ui, |ui| {
        ui.horizontal(|ui| {
            icons::show(ui, Icon::Find, 16.0);
            ui.add(egui::TextEdit::singleline(&mut cmds.query).hint_text(tr("Search (* and ? as placeholders)…")).desired_width(f32::INFINITY));
        });
    });
    ui.add_space(6.0);
    let searching = !cmds.query.trim().is_empty();
    let mut found = 0;
    card(ui, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (plugin, commands) in &groups {
                let hits: Vec<&Command> = commands
                    .iter()
                    .filter(|c| cmds.matches(&[&super::ribbon_ui::humanize(&c.name), text(&c.help), plugin, &c.name]))
                    .collect();
                if hits.is_empty() {
                    continue;
                }
                found += hits.len();
                let header = format!("{plugin} ({})", hits.len());
                egui::CollapsingHeader::new(header).id_salt(("plugin_commands", &plugin)).open(searching.then_some(true)).show(ui, |ui| {
                    for c in hits {
                        let menu = row_menu::begin(ui, ("command", &c.name));
                        ui.horizontal(|ui| {
                            let fav = cmds.is_favorite(&c.name);
                            let tip = if fav { tr("Remove from favorites") } else { tr("Add to favorites") };
                            if icons::toggle_button(ui, if fav { Icon::StarFilled } else { Icon::Star }, tip, fav).clicked() {
                                star = Some(c.name.clone());
                            }
                            if let Some(i) = favorites.iter().position(|f| *f == c.name) {
                                for (up, icon, tip) in [(true, Icon::Upload, tr("Move up")), (false, Icon::Download, tr("Move down"))] {
                                    let step = openecraft_core::model::list_step(&favorites, i, up);
                                    if ui.add_enabled_ui(step.is_some(), |ui| icons::button(ui, icon, tip)).inner.clicked() {
                                        moved = step;
                                    }
                                }
                            }
                            let enabled = command_enabled(plugins, closed, c);
                            let r = ui.add_enabled_ui(enabled, |ui| icons::text_button(ui, Icon::Plugin, &super::ribbon_ui::humanize(&c.name))).inner;
                            if r.on_hover_text(text(&c.help)).refused(&command_refusal(plugins, closed, c)).clicked() {
                                start = Some(c.clone());
                            }
                            ui.add(egui::Label::new(RichText::new(text(&c.help)).weak()).truncate());
                        });
                        menu.end(ui);
                    }
                });
            }
            if found == 0 {
                ui.weak(tr("(no entries)"));
            }
        });
    });
    if let Some(name) = star {
        cmds.toggle_favorite(&name);
    }
    if let Some((name, before)) = moved {
        cmds.move_favorite(&name, before.as_deref());
    }
    start
}

#[cfg(test)]
mod tests;
