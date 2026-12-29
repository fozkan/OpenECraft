//! The question whether an external plugin may start (roadmap 2.52): the window that asks, the plugins held back in the
//! Plugins pane and the answers, which the command line reads too (`openecraft_plugin_trust::answers`). Only the user
//! answers: no command and no tool of an agent leads here.

use super::{archive_facts, wait_to_answer, AskedFile};
use openecraft_api::trust::{brief, one_line, HeldBack};
use openecraft_api::{Origin, Plugins};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_plugin_trust::answers::{self, Answer};
use openecraft_plugin_trust::{files::Files, Company, Trust};
use openecraft_ui::ui_kit::{card, card_header, chip};
use openecraft_ui::row_menu::{self, Offered};
use std::path::{Path, PathBuf};

/// The answers of the user and the question that is open.
pub struct Asks {
    /// The file of the answers; none without a data folder.
    file: Option<PathBuf>,
    /// What the company chose, read when the editor started.
    company: Company,
    /// Its plugins are still to be installed.
    due: bool,
    /// The digest the user asks to be asked about, also after a no.
    opened: Option<String>,
    /// Digests whose answer could not be kept: not asked again in this session.
    put_off: Vec<String>,
    /// Ids of plugins held back that are switched off once they load.
    off: Vec<String>,
    /// Why the last answer could not be kept, or what the company chose not be read, until it was told.
    error: Option<String>,
}

impl Default for Asks {
    fn default() -> Self {
        let asks = Self::in_file(openecraft_client::places::trusted_plugins_file());
        match openecraft_client::places::company_plugins_file().map(|f| Company::read(&f)) {
            Some(Ok(company)) => asks.with_company(company),
            Some(Err(e)) => Self { error: Some(e), ..asks },
            None => asks,
        }
    }
}

impl Asks {
    pub fn in_file(file: Option<PathBuf>) -> Self {
        Self { file, company: Company::default(), due: false, opened: None, put_off: Vec::new(), off: Vec::new(), error: None }
    }

    pub fn with_company(self, company: Company) -> Self {
        Self { due: !company.plugins.is_empty(), company, ..self }
    }

    /// The plugins the company chose, once: they are installed beside the window.
    pub fn company_due(&mut self) -> Option<Company> {
        std::mem::take(&mut self.due).then(|| self.company.clone())
    }

    /// The gate with what the company chose and the answers as they are now; those of a file that cannot be read are missing, so its plugins ask.
    pub fn gate(&self) -> Trust {
        let kept = self.file.as_deref().and_then(|f| answers::read(f).ok()).unwrap_or_default();
        self.company.with(Trust { answers: answers::by_digest(&kept), ..Default::default() })
    }

    /// Switches off the plugins `ids`, those held back, or refused until the company's are installed, once they load.
    pub fn switch_off(&mut self, ids: &[String], plugins: &mut Plugins) {
        for id in ids {
            plugins.set_enabled(id, false);
            let held = plugins.held_plugins.iter().any(|h| h.plugin.info.id == *id);
            let awaited = self.company.plugins.iter().any(|p| p.id == *id) && !plugins.list().iter().any(|l| l.info.id == *id);
            if (held || awaited) && !self.off.contains(id) {
                self.off.push(id.clone());
            }
        }
    }

    /// The ids of the plugins switched off, also of those held back.
    pub fn disabled(&self, plugins: &Plugins) -> Vec<String> {
        let mut out = plugins.disabled();
        out.extend(self.off.iter().filter(|id| !out.contains(id)).cloned().collect::<Vec<_>>());
        out
    }

    /// The plugin to ask about now.
    pub fn asked<'a>(&self, plugins: &'a Plugins) -> Option<&'a HeldBack> {
        let held = &plugins.held_plugins;
        let opened = held.iter().find(|h| self.opened.as_ref() == Some(&h.question.digest));
        opened.or_else(|| held.iter().find(|h| !h.question.declined && !self.put_off.contains(&h.question.digest)))
    }

    /// Asks about the plugin held back in the folder `dir`, also after a no.
    pub fn open(&mut self, dir: &Path, plugins: &Plugins) {
        self.opened = plugins.held_plugins.iter().find(|h| h.plugin.dir == dir).map(|h| h.question.digest.clone());
    }

    /// What went wrong, once.
    pub fn take_error(&mut self) -> Option<String> {
        self.error.take()
    }

    /// Loads the plugin of the folder `dir` if the answers let it. True when `plugins` changed.
    pub fn load(&mut self, dir: &Path, plugins: &mut Plugins) -> bool {
        plugins.load_dir(dir, &self.gate());
        let Some(id) = external(plugins, dir) else { return false };
        if let Some(at) = self.off.iter().position(|o| *o == id) {
            self.off.remove(at);
            plugins.set_enabled(&id, false);
        }
        true
    }

    /// Keeps the answer for `held` and loads the plugin after a yes. The answer is for the files that were shown: when they
    /// changed since, the plugin is held back again and asks anew. True when `plugins` changed.
    pub fn answer(&mut self, held: &HeldBack, trusted: bool, plugins: &mut Plugins) -> bool {
        self.opened = None;
        let (info, digest) = (&held.plugin.info, held.question.digest.clone());
        let answer = Answer { digest: digest.clone(), trusted, id: brief(&info.id), version: brief(&info.version) };
        if let Err(e) = self.file().and_then(|f| answers::keep(f, answer)) {
            self.error = Some(e);
            self.put_off.push(digest);
            return false;
        }
        self.load(&held.plugin.dir, plugins)
    }

    /// Takes the trust in the loaded plugin of the folder `dir` back and the plugin out. True when `plugins` changed.
    pub fn withdraw(&mut self, dir: &Path, plugins: &mut Plugins) -> bool {
        let Some(l) = plugins.list().iter().find(|l| is_from(&l.origin, dir)) else { return false };
        let (id, version) = (l.info.id.clone(), brief(&l.info.version));
        if self.gate().decided_by_company(&id, dir) {
            self.error = Some(tr("Your company decides about this plugin: your answer would change nothing").to_string());
            return false;
        }
        // Its files may have changed since it was loaded: both contents are declined.
        let now = Files::read(dir).ok().map(|f| Answer { digest: f.digest().to_string(), trusted: false, id: brief(&id), version });
        if let Err(e) = self.file().and_then(|f| answers::withdraw(f, &brief(&id), now)) {
            self.error = Some(e);
            return false;
        }
        if plugins.unload(dir) == Some(false) && !self.off.contains(&id) {
            self.off.push(id);
        }
        plugins.load_dir(dir, &self.gate());
        true
    }

    /// After an update of the plugin `id`, which was switched on or off: as it was, also when it asks first.
    pub fn keep_switch(&mut self, id: &str, on: bool, plugins: &mut Plugins) {
        if !on {
            self.switch_off(&[id.to_string()], plugins);
        }
    }

    fn file(&self) -> Result<&Path, String> {
        self.file.as_deref().ok_or_else(|| tr("No data folder on this computer to keep the answer in").to_string())
    }
}

fn is_from(origin: &Origin, dir: &Path) -> bool {
    matches!(origin, Origin::External(d) if d == dir)
}

fn external(plugins: &Plugins, dir: &Path) -> Option<String> {
    plugins.list().iter().find(|l| is_from(&l.origin, dir)).map(|l| l.info.id.clone())
}

/// A command line with its arguments apart from each other.
fn command_line(run: &[String]) -> String {
    let quoted = |a: &String| if a.is_empty() || a.contains([' ', '"']) { format!("\"{}\"", a.replace('"', "\\\"")) } else { a.clone() };
    run.iter().map(|a| quoted(&one_line(a))).collect::<Vec<_>>().join(" ")
}

/// The window that asks whether the plugin `held` may start; `source`: where it was installed from. True when the user
/// trusts it, false when not. As [`super::trigger_ask_window`] it takes a click only after [`super::TRIGGER_ASK_WAIT`]. All
/// texts of the plugin are on one line and names shortened: they cannot imitate the question.
pub fn plugin_ask_window(held: &HeldBack, source: Option<&str>, ctx: &egui::Context) -> Option<bool> {
    let (p, q) = (&held.plugin, &held.question);
    let ready = wait_to_answer(ctx, ("plugin_ask", ctx.viewport_id(), &q.digest));
    let mut answer = None;
    egui::Window::new(tr("Trust this plugin?")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).show(ctx, |ui| {
        ui.set_max_width(520.0);
        ui.label(tr("This plugin is not started before you allow it. What it says about itself is not proven."));
        ui.add_space(4.0);
        egui::ScrollArea::vertical().id_salt("plugin_facts").max_height(300.0).show(ui, |ui| {
            let mut fact = |name: &str, value: String| {
                ui.horizontal_wrapped(|ui| {
                    ui.weak(name);
                    ui.label(value);
                });
            };
            fact(tr("Plugin"), format!("{} ({}) {}", brief(openecraft_api::params::text(&p.info.name)), brief(&p.info.id), brief(&p.info.version)));
            fact(tr("Names as its author"), if p.author.trim().is_empty() { "-".into() } else { brief(&p.author) });
            if let Some(source) = source {
                fact(tr("Source"), one_line(source));
            }
            fact(tr("Plugin folder"), one_line(&p.dir.display().to_string()));
            fact(tr("Signature"), q.unknown_key.as_ref().map_or_else(|| tr("No signature").to_string(), |k| tr_fmt!("Signed with a key that nobody here confirmed: {}", k)));
            // A WASM module starts no program.
            if !p.run.is_empty() {
                fact(tr("Command line"), command_line(&p.run));
            }
            fact(tr("Digest"), q.digest.clone());
        });
        ui.add_space(4.0);
        ui.strong(p.abilities.text());
        ui.label(tr("Trust it only if you know who made it. This computer remembers the answer for exactly these files: after an update it asks again."));
        ui.horizontal(|ui| {
            for (text, trusted) in [(tr("Trust and start"), true), (tr("Do not trust"), false)] {
                if ui.add_enabled(ready, egui::Button::new(text)).clicked() {
                    answer = Some(trusted);
                }
            }
        });
    });
    answer
}

/// The window that asks whether the WASM plugin of the file `asked` may load, as [`plugin_ask_window`] does for a folder.
pub fn file_ask_window(asked: &AskedFile, ctx: &egui::Context) -> Option<bool> {
    let ready = wait_to_answer(ctx, ("plugin_file_ask", ctx.viewport_id(), asked.nr));
    let info = &asked.info;
    let mut answer = None;
    egui::Window::new(tr("Trust this plugin?")).id(egui::Id::unique("plugin_file_ask")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).show(ctx, |ui| {
        ui.set_max_width(520.0);
        ui.label(tr("This plugin is not started before you allow it. What it says about itself is not proven."));
        ui.add_space(4.0);
        egui::ScrollArea::vertical().id_salt("plugin_file_facts").max_height(300.0).show(ui, |ui| {
            let plugin = format!("{} ({}) {}", brief(openecraft_api::params::text(&info.name)), brief(&info.id), brief(&info.version));
            let first = [(tr("Plugin"), plugin), (tr("File"), one_line(&asked.file))];
            for (name, value) in first.into_iter().chain(archive_facts(&asked.archive)) {
                ui.horizontal_wrapped(|ui| {
                    ui.weak(name);
                    ui.label(value);
                });
            }
        });
        ui.add_space(4.0);
        ui.label(tr("Trust it only if you know who made it. It is then kept for the next sessions; another version of it asks again."));
        ui.horizontal(|ui| {
            for (text, trusted) in [(tr("Trust and start"), true), (tr("Do not trust"), false)] {
                if ui.add_enabled(ready, egui::Button::new(text)).clicked() {
                    answer = Some(trusted);
                }
            }
        });
    });
    answer
}

/// The plugins held back in the Plugins pane; the folder of the one the user wants to answer for.
pub fn held_plugins(ui: &mut egui::Ui, plugins: &Plugins) -> Option<PathBuf> {
    if plugins.held_plugins.is_empty() {
        return None;
    }
    let mut open = None;
    card(ui, |ui| {
        card_header(ui, tr("Plugins not started"));
        for h in &plugins.held_plugins {
            let menu = row_menu::begin(ui, ("held", &h.plugin.dir));
            ui.horizontal_wrapped(|ui| {
                ui.strong(brief(&h.plugin.info.id));
                if !h.plugin.info.version.is_empty() {
                    chip(ui, &brief(&h.plugin.info.version));
                }
                chip(ui, if h.question.declined { tr("not trusted") } else { tr("not answered") });
                if ui.button(tr("Answer…")).offered(tr("Answer…")).clicked() {
                    open = Some(h.plugin.dir.clone());
                }
                ui.weak(one_line(&h.plugin.dir.display().to_string()));
            });
            menu.end(ui);
        }
    });
    ui.add_space(6.0);
    open
}

#[cfg(test)]
mod tests;
