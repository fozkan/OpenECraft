//! The installed plugins in the Plugins pane: install from a source, look for newer versions, update and uninstall,
//! beside the window (`openecraft_api::install`).

use super::trust::Asks;
use crate::jobs::Job;
use egui::RichText;
use openecraft_api::trust::candidate;
use openecraft_api::install::{Installed, Installer};
use openecraft_api::{Origin, Plugins};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_plugin_trust::company::{Company, Outcome};
use openecraft_ui::ui_kit::{card, card_header, chip, row_from_right};
use openecraft_ui::row_menu::{self, Offered};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// What the user asks for in the list of the installed plugins.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// The plugin of the source typed.
    Install,
    /// Asks the sources for newer versions.
    Check,
    Update(String),
    Uninstall(String),
    /// Starts a plugin installed in this session.
    Load(String),
    /// Installs what the company chose.
    Company(Company),
}

/// Shown in the empty field of the source.
const EXAMPLE: &str = "https://github.com/owner/repo";

/// What the sources answered, by plugin: the newer version, if any.
type Newer = BTreeMap<String, Result<Option<String>, String>>;

enum Done {
    Installed(Installed),
    Checked(Newer),
    Updated(String, Option<Installed>),
    Removed(Installed),
    Company(Outcome),
}

struct Row {
    plugin: Installed,
    /// Why it cannot be loaded, such as an API range without this version.
    error: Option<String>,
}

impl Row {
    fn origin(&self) -> String {
        let p = &self.plugin;
        if p.folder.is_empty() { p.source.clone() } else { format!("{} ({})", p.source, p.folder) }
    }
}

pub struct Installs {
    /// The folder of the installed plugins; none in the browser.
    dir: Option<PathBuf>,
    /// Read again when `None`.
    rows: Option<Result<Vec<Row>, String>>,
    pub source: String,
    newer: Newer,
    /// The plugin the user is asked about before it is uninstalled.
    asked: Option<String>,
    job: Option<Job<Result<Done, String>>>,
    message: Option<Result<String, String>>,
    /// Why plugins the company chose are not installed, until it was told.
    notes: Vec<String>,
}

impl Default for Installs {
    fn default() -> Self {
        Self::in_folder(openecraft_client::places::plugins_dir())
    }
}

fn download(url: &str) -> Result<Vec<u8>, String> {
    let answer = openecraft_ui::io::fetch_blocking(&openecraft_client::ehttp::Request::get(url)).map_err(|e| tr_fmt!("Cannot read {}: {}", url, e))?;
    if !answer.ok {
        return Err(tr_fmt!("Cannot read {}: {}", url, format!("HTTP {}", answer.status)));
    }
    Ok(answer.bytes)
}

fn run(installer: &Installer<'static>, step: Step, source: &str) -> Result<Done, String> {
    Ok(match step {
        Step::Install => Done::Installed(installer.install(source, "", None)?),
        Step::Check => Done::Checked(installer.installed()?.into_iter().map(|p| (p.id.clone(), installer.newer(&p.id))).collect()),
        Step::Update(id) => {
            let new = installer.update(&id, None)?;
            Done::Updated(id, new)
        }
        Step::Uninstall(id) => Done::Removed(installer.uninstall(&id)?),
        Step::Company(company) => Done::Company(company.install(installer)),
        Step::Load(_) => return Err(String::new()),
    })
}

impl Installs {
    /// The plugins installed in the folder `dir`.
    pub fn in_folder(dir: Option<PathBuf>) -> Self {
        Self { dir, rows: None, source: String::new(), newer: Newer::new(), asked: None, job: None, message: None, notes: Vec::new() }
    }

    /// Whether an earlier step still runs.
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// Where the installed plugin of the folder `dir` came from.
    pub fn source_of(&mut self, dir: &std::path::Path) -> Option<String> {
        self.read();
        let all = self.dir.as_ref()?;
        let row = self.rows.iter().flatten().flatten().find(|r| all.join(&r.plugin.id) == dir)?;
        Some(row.origin())
    }

    /// The answer to the last step.
    pub fn message(&self) -> Option<&Result<String, String>> {
        self.message.as_ref()
    }

    /// Why plugins the company chose are not installed, once.
    pub fn take_notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }

    fn folder_of(&self, id: &str) -> PathBuf {
        self.dir.clone().unwrap_or_default().join(id)
    }

    /// Does `step`: beside the window, except loading a plugin. [`Installs::finish`] takes the answer. True when
    /// `plugins` changed.
    pub fn start(&mut self, step: Step, plugins: &mut Plugins, asks: &mut Asks, ctx: &egui::Context) -> bool {
        let Some(dir) = self.dir.clone().filter(|_| !self.busy()) else { return false };
        (self.message, self.asked) = (None, None);
        if let Step::Load(id) = &step {
            let loaded = self.load(id, plugins, asks);
            // The user wants it: asked also after a no.
            asks.open(&self.folder_of(id), plugins);
            return loaded;
        }
        let built_in: Vec<String> = plugins.list().iter().filter(|l| l.origin == Origin::BuiltIn).map(|l| l.info.id.clone()).collect();
        let (source, lang) = (self.source.trim().to_string(), openecraft_i18n::lang());
        let work = move || openecraft_i18n::with_lang(lang, || run(&Installer::new(dir, built_in, &download), step, &source));
        self.job = Some(Job::start(tr("Installed plugins").to_string(), ctx, work));
        false
    }

    /// Loads the plugin if the user trusts it; else it is held back and `asks` asks.
    fn load(&mut self, id: &str, plugins: &mut Plugins, asks: &mut Asks) -> bool {
        let errors = plugins.errors.len();
        let loaded = asks.load(&self.folder_of(id), plugins);
        // Shown here instead of below the list of the plugins.
        let failed = plugins.errors.split_off(errors.min(plugins.errors.len()));
        if !failed.is_empty() {
            self.message = Some(Err(failed.join("\n")));
        }
        loaded
    }

    /// Takes the answer of a step that is done. A plugin uninstalled leaves `plugins`; one updated that was loaded is
    /// loaded again, switched on or off as before. True when `plugins` changed.
    pub fn finish(&mut self, plugins: &mut Plugins, asks: &mut Asks) -> bool {
        let Some(done) = self.job.as_ref().and_then(|j| j.take()) else { return false };
        self.job = None;
        let done = match done.unwrap_or_else(Err) {
            Ok(done) => done,
            Err(e) => {
                self.message = Some(Err(e));
                return false;
            }
        };
        let (mut message, mut changed) = (None, false);
        match done {
            Done::Installed(p) => {
                self.source.clear();
                message = Some(tr_fmt!("Plugin {} {} is installed. It is loaded at the next start, or now with Load plugin.", p.id, p.version));
            }
            Done::Checked(newer) => {
                if newer.values().all(|n| matches!(n, Ok(None))) {
                    message = Some(tr("All installed plugins are up to date").to_string());
                }
                self.newer = newer;
            }
            Done::Updated(id, new) => {
                self.newer.remove(&id);
                message = Some(match &new {
                    Some(p) => tr_fmt!("Plugin {} is updated to {}", id, p.version),
                    None => tr_fmt!("Plugin {} is up to date", id),
                });
                if new.is_some() {
                    self.forget_error(&id, plugins);
                    let dir = self.folder_of(&id);
                    let held = plugins.held_plugins.iter().any(|h| h.plugin.dir == dir);
                    if let Some(on) = plugins.unload(&dir) {
                        changed = true;
                        self.load(&id, plugins, asks);
                        asks.keep_switch(&id, on, plugins);
                    } else if held {
                        // The new version is another plugin: it asks also after a no to the old one.
                        changed = self.load(&id, plugins, asks);
                    }
                }
            }
            Done::Company(done) => {
                for (id, before) in done.installed {
                    // The one there before was refused at the start.
                    plugins.errors.retain(|e| Some(e) != before.as_ref());
                    changed |= self.load(&id, plugins, asks);
                }
                self.notes = done.notes;
            }
            Done::Removed(p) => {
                self.newer.remove(&p.id);
                self.forget_error(&p.id, plugins);
                changed = plugins.unload(&self.folder_of(&p.id)).is_some();
                message = Some(tr_fmt!("Plugin {} is uninstalled", p.id));
            }
        }
        // An updated plugin that does not load says why.
        self.message = self.message.take().or(message.map(Ok));
        self.rows = None;
        changed
    }

    /// Why the plugin was not loaded at the start says nothing any more.
    fn forget_error(&self, id: &str, plugins: &mut Plugins) {
        let rows = self.rows.iter().flatten().flatten();
        if let Some(old) = rows.filter(|r| r.plugin.id == id).find_map(|r| r.error.as_ref()) {
            plugins.errors.retain(|e| e != old);
        }
    }

    fn read(&mut self) {
        let Some(dir) = self.dir.clone().filter(|_| self.rows.is_none()) else { return };
        let installer = Installer::new(dir, Vec::new(), &download);
        let row = |plugin: Installed| Row { error: candidate(&installer.plugin_dir(&plugin.id)).err(), plugin };
        self.rows = Some(installer.installed().map(|all| all.into_iter().map(row).collect()));
    }
}

/// The installed plugins with the field to install one; answers what the user asks for. Nothing in the browser, which
/// starts no programs.
pub fn installed_plugins(ui: &mut egui::Ui, st: &mut Installs, plugins: &Plugins) -> Option<Step> {
    st.dir.as_ref()?;
    st.read();
    let (busy, mut step) = (st.busy(), None);
    card(ui, |ui| {
        card_header(ui, tr("Installed plugins"));
        ui.weak(tr("From a Git repository (a folder of it may follow: <repository>/folder), a folder or a ZIP archive. A plugin that is a program runs with your rights, a WASM plugin in a sandbox: install only plugins you trust."));
        row_from_right(ui, |ui| {
            if ui.add_enabled(!busy && !st.source.trim().is_empty(), egui::Button::new(tr("Install"))).clicked() {
                step = Some(Step::Install);
            }
            let w = ui.available_width().max(120.0);
            ui.add(egui::TextEdit::singleline(&mut st.source).hint_text(EXAMPLE).desired_width(w)).on_hover_text(tr("Address or path of the plugin"));
        });
        match &st.rows {
            Some(Err(e)) => _ = ui.colored_label(crate::style::error(), e),
            Some(Ok(rows)) => {
                for row in rows {
                    let menu = row_menu::begin(ui, ("installed", &row.plugin.id));
                    ui.separator();
                    ui.push_id(&row.plugin.id, |ui| step = plugin_row(ui, row, &st.newer, &mut st.asked, busy, loaded(plugins, &st.dir, &row.plugin.id)).or(step.take()));
                    menu.end(ui);
                }
                if !rows.is_empty() {
                    ui.separator();
                    if ui.add_enabled(!busy, egui::Button::new(tr("Check for updates"))).clicked() {
                        step = Some(Step::Check);
                    }
                }
            }
            None => {}
        }
        if busy {
            ui.spinner();
        }
        match &st.message {
            Some(Ok(text)) => _ = ui.label(text),
            Some(Err(e)) => _ = ui.colored_label(crate::style::error(), e),
            None => {}
        }
    });
    step
}

fn loaded(plugins: &Plugins, dir: &Option<PathBuf>, id: &str) -> bool {
    let folder = dir.as_ref().map(|d| d.join(id));
    plugins.list().iter().any(|l| matches!(&l.origin, Origin::External(d) if Some(d) == folder.as_ref()))
}

fn plugin_row(ui: &mut egui::Ui, row: &Row, newer: &Newer, asked: &mut Option<String>, busy: bool, loaded: bool) -> Option<Step> {
    let (p, mut step) = (&row.plugin, None);
    let newer = newer.get(&p.id);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(&p.id).strong());
        if !p.version.is_empty() {
            chip(ui, &p.version);
        }
        if let Some(Ok(Some(version))) = newer {
            if ui.add_enabled(!busy, egui::Button::new(tr_fmt!("Update to {}", version))).offered(&tr_fmt!("Update to {}", version)).clicked() {
                step = Some(Step::Update(p.id.clone()));
            }
        }
        if !loaded && row.error.is_none() && ui.add_enabled(!busy, egui::Button::new(tr("Load plugin"))).offered(tr("Load plugin")).clicked() {
            step = Some(Step::Load(p.id.clone()));
        }
        if asked.as_ref() != Some(&p.id) {
            if ui.add_enabled(!busy, egui::Button::new(tr("Uninstall"))).offered(tr("Uninstall")).clicked() {
                *asked = Some(p.id.clone());
            }
            return;
        }
        ui.label(tr_fmt!("Uninstall {} and delete its folder?", p.id));
        if ui.add_enabled(!busy, egui::Button::new(tr("Uninstall"))).offered(tr("Uninstall")).clicked() {
            step = Some(Step::Uninstall(p.id.clone()));
        }
        if ui.button(tr("Cancel")).clicked() {
            *asked = None;
        }
    });
    ui.weak(row.origin());
    for e in row.error.iter().chain(newer.and_then(|n| n.as_ref().err())) {
        ui.colored_label(crate::style::error(), e);
    }
    step
}

#[cfg(test)]
mod tests;
