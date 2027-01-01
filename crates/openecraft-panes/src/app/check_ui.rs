//! The Messages pane (the messages of the project check as a sortable table with
//! filters, accepting, levels) and the check settings (checks switched off, changed
//! levels, accepted messages), the check scheme in use and the messages grouped by the category
//! the scheme gives their check. The messages come from the view chosen ([`PaneViews`], roadmap
//! 2.41 PR 8, [`MessagesView`]).

use openecraft_i18n::{tr, tr_fmt};
use super::pane_views::{self, PaneViews};
use super::{counted, edit_copy, plugins_ui};
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::checks;
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::forms::{LevelKey, ReportRoot, ViewDef};
use openecraft_core::issue::{Issue, Severity};
use openecraft_core::model::checks::{AgentPolicy, CheckSettings, Level};
use openecraft_core::model::natural_cmp;
use openecraft_view::{IssueRow, ViewParams};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::table::{wrapped_cell_height, Column, Table};
use egui::RichText;
use serde_json::json;
use std::collections::BTreeSet;

pub struct CheckUi {
    pub show_settings: bool,
    pub errors: bool,
    pub warnings: bool,
    pub notes: bool,
    pub accepted: bool,
    pub current_page: bool,
    pub filter: String,
    /// Column sorted by and descending.
    pub sort: (usize, bool),
    /// The reason typed for accepting a message (its context menu).
    pub reason: String,
    pub view: MessagesView,
}

impl Default for CheckUi {
    fn default() -> Self {
        CheckUi { show_settings: false, errors: true, warnings: true, notes: true, accepted: false, current_page: false, filter: String::new(), sort: (0, false), reason: String::new(), view: MessagesView::default() }
    }
}

impl CheckUi {
    /// Brings the messages up to date with the filter typed, if the pane was drawn since the last
    /// call; before the panes are drawn, while the index is in the session.
    pub fn update(&mut self, session: &mut Session, plugins: &Plugins, views: &PaneViews) {
        self.view.update(session, plugins, views, &self.filter);
    }

    /// Whether the messages were asked for with the project and the filter of the moment: if not,
    /// the pane asks for another frame.
    pub fn is_current(&self, session: &Session) -> bool {
        self.view.asked.as_ref().is_some_and(|(generation, filter)| *generation == session.prj.generation() && *filter == self.filter)
    }

    /// The messages the switches of the pane keep, by category, each group sorted by the column
    /// chosen; `page`: the page shown. Marks the pane drawn.
    pub fn shown(&mut self, page: usize) -> Vec<(&str, Vec<&IssueRow>)> {
        self.view.shown = true;
        let kept = |i: &&IssueRow| {
            let severity = match i.issue.severity {
                Severity::Error => self.errors,
                Severity::Warning => self.warnings,
                Severity::Info => self.notes,
            };
            severity && (self.accepted || !i.issue.accepted) && (!self.current_page || i.issue.target.is_some_and(|t| t.0 == page))
        };
        let mut groups: Vec<(&str, Vec<&IssueRow>)> = self.view.groups.iter().map(|(c, rows)| (c.as_str(), rows.iter().filter(kept).collect())).filter(|g: &(&str, Vec<&IssueRow>)| !g.1.is_empty()).collect();
        for (_, rows) in &mut groups {
            sort_messages(rows, self.sort);
        }
        groups
    }
}

/// The messages of the view chosen, grouped as it says (the shipped one: by the category of their check) and found
/// by the text typed. The session makes its rows once per check run, change of the project or
/// language ([`Session::view`]); the switches of the pane and the column sorted by are applied when
/// it is drawn ([`CheckUi::shown`]).
#[derive(Default)]
pub struct MessagesView {
    /// Drawn since the last [`MessagesView::update`]: a hidden pane asks for nothing.
    shown: bool,
    /// The generation of the project and the filter of the last update; none while hidden.
    asked: Option<(u64, String)>,
    /// The view last asked for.
    pub def: ViewDef,
    /// The categories (empty: none) or other groups with their messages, in the order of the view.
    groups: Vec<(String, Vec<IssueRow>)>,
    pub error: Option<String>,
}

impl MessagesView {
    fn update(&mut self, session: &mut Session, plugins: &Plugins, views: &PaneViews, filter: &str) {
        if !std::mem::take(&mut self.shown) {
            self.asked = None;
            return;
        }
        // Asked in every frame drawn: the session makes the rows again only when the messages, the
        // project or the language changed, a check run of a part changes no generation.
        self.asked = Some((session.prj.generation(), filter.to_string()));
        self.def = views.shown(plugins, &session.prj, ReportRoot::Issue);
        let params = ViewParams { inputs: pane_views::inputs(&self.def, filter), ..Default::default() };
        match session.view(plugins, &self.def.name, &params) {
            Ok((tree, rows)) => {
                let messages = |at: Vec<usize>| at.into_iter().filter_map(|i| rows.rows[i].issue().cloned()).collect();
                self.groups = pane_views::groups(&self.def, &tree, &[]).into_iter().map(|(heading, at)| (heading, messages(at))).collect();
                // The pane names the messages without a category itself.
                if matches!(self.def.levels.as_slice(), [l] if l.by == LevelKey::Format("issue.category".into())) {
                    self.groups.iter_mut().filter(|g| g.0 == tr("(none)")).for_each(|g| g.0.clear());
                }
                self.error = rows.error.clone();
            }
            Err(e) => {
                self.groups.clear();
                self.error = Some(e);
            }
        }
    }
}

/// Sorts the messages of a group by the column `sort.0` of the pane (0: severity, 1 or 5: check,
/// 2: message, 3: page, 4: object), descending when `sort.1`; equal ones keep their order.
pub fn sort_messages(rows: &mut [&IssueRow], sort: (usize, bool)) {
    rows.sort_by(|a, b| {
        let o = match sort.0 {
            1 | 5 => a.check.cmp(&b.check).then_with(|| a.issue.code().cmp(&b.issue.code())),
            2 => a.issue.message().cmp(&b.issue.message()),
            3 => natural_cmp(&a.page, &b.page),
            4 => natural_cmp(&a.object, &b.object),
            _ => (a.issue.severity as u8).cmp(&(b.issue.severity as u8)),
        };
        if sort.1 {
            o.reverse()
        } else {
            o
        }
    });
}

pub fn level_title(l: Level) -> &'static str {
    match l {
        Level::Error => tr("Error"),
        Level::Warning => tr("Warning"),
        Level::Info => tr("Note"),
        Level::Off => tr("Off"),
    }
}

pub enum Action {
    Jump(usize, u64),
    /// A message about a part of the project: the part opens in the parts management.
    Part(String),
    /// A message of the panel layout checks: the layout view comes to the front.
    ShowLayout,
    /// Accepts the message (`true`, with a reason) or takes the acceptance back: the user and the date come when it is handled.
    Accept(Issue, bool, String),
    /// A change of the check settings: one undo step ([`check_step`]).
    Edit(Step),
    /// The AI assistant explains the message.
    Ask(Issue),
}

/// A click of the Messages pane or the check settings that changes the project.
pub enum Step {
    /// Accepts the message (`true`) or takes the acceptance back, by the user on the date, with a reason (`note`).
    Accept { issue: Issue, on: bool, note: String, user: String, date: String },
    /// Takes the acceptance with the stored id back (the list of accepted messages), whatever the id is.
    Unaccept(String),
    /// Takes the changed level with the stored code back (the list of changed levels), whatever the code is.
    RemoveLevel(String),
    /// The level of a kind of message (its code); `None`: as the check defines it.
    Level(String, Option<Level>),
    /// Switches the check of the name on or off.
    Check(String, bool),
    /// Takes the acceptance of the messages (by fingerprint) back, as the check no longer reports them.
    RemoveStale(Vec<String>),
    /// Takes the checks switched off and the message levels of a check scheme file (its text).
    ApplyScheme(String),
    /// Lets the project use the check scheme of the name; empty: none.
    UseScheme(String),
    /// Accepted messages come back when their text changes (`true`) or stay accepted.
    ReopenChanged(bool),
    /// What programs and AI agents may change of the check settings.
    Agents(AgentPolicy),
    /// Confirms or dismisses the suggestion of a program with the number `id`, by the user on the date.
    Decide { id: u64, confirm: bool, user: String, date: String },
    /// Runs the quick fix of a message: the command of the plugins with its arguments.
    Fix { command: String, args: serde_json::Value, check: String },
    /// The quick fixes of the messages of one kind of `check` ([`fixes_of_kind`]), as one step.
    FixAll { fixes: Vec<(String, serde_json::Value)>, check: String },
}

/// What the hover of a message tells about its acceptance: who accepted it when and why, or that it was accepted
/// before it said what it says now (`CheckSettings::reopen_changed`, #1150); none for a message never accepted.
pub fn acceptance_text(settings: &CheckSettings, issue: &Issue) -> Option<String> {
    use openecraft_i18n::tr_fmt;
    let a = openecraft_core::checks::acceptance(settings, issue)?;
    let who = match (a.user.trim(), a.date.trim()) {
        ("", "") => tr("Accepted as checked").to_string(),
        (user, "") => tr_fmt!("Accepted as checked by {}", user),
        ("", date) => tr_fmt!("Accepted as checked on {}", date),
        (user, date) => tr_fmt!("Accepted as checked by {} on {}", user, date),
    };
    let mut text = if a.note.trim().is_empty() { who } else { tr_fmt!("{}: {}", who, a.note.trim()) };
    if !issue.accepted {
        text = tr_fmt!("{}. The message has changed since; it said: {}", text, a.message);
    }
    Some(text)
}

/// The names of the check schemes the project finds, in their order, and the one in use (empty: none).
pub fn schemes(prj: &openecraft_core::model::Project) -> (Vec<String>, String) {
    let schemes = prj.resolved_items(openecraft_core::model::checks::KIND, |s| s.check_scheme.as_slice());
    (schemes.into_iter().map(|s| s.name.clone()).collect(), prj.checks().scheme.map(|s| s.name.clone()).unwrap_or_default())
}

/// The settings `after` (the project's, with a note typed) instead of the project's, as an edit that stays open while the
/// user types: one undo step at the commit after the gesture.
pub fn open_check_settings(session: &mut Session, after: CheckSettings) -> Result<(), String> {
    if after == session.prj.check_settings {
        return Ok(());
    }
    // Made from the project's own field: the op fits.
    let op = TypedOp::set_field(FieldValue::check_settings(session.prj.check_settings.clone()), FieldValue::check_settings(after));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}

/// The choices of what programs may change of the check settings, as shown.
pub fn policy_title(policy: AgentPolicy) -> &'static str {
    match policy {
        AgentPolicy::All => tr("Change everything; each change is recorded"),
        AgentPolicy::SuggestSafety => tr("Only suggest changes of safety checks and rule sets"),
        AgentPolicy::None => tr("Change nothing, only suggest"),
    }
}

/// The section of programs and AI agents: what they may change, what they suggest and what they changed.
pub fn agents_section(ui: &mut egui::Ui, prj: &openecraft_core::model::Project, found: &[Issue], settings: &CheckSettings, commands: bool, user: &str, date: &str) -> Option<Step> {
    let mut step = None;
    egui::CollapsingHeader::new(RichText::new(tr("Programs and AI agents")).strong()).default_open(!settings.suggestions.is_empty()).show(ui, |ui| {
        for policy in AgentPolicy::ALL {
            if ui.add_enabled(commands, egui::RadioButton::new(settings.agents == policy, policy_title(policy))).on_disabled_hover_text(plugin_off()).clicked() && settings.agents != policy {
                step = Some(Step::Agents(policy));
            }
        }
        ui.weak(tr("Releases, safety findings and the signature of the inspection report are left to a person with every choice."));
        if !settings.suggestions.is_empty() {
            ui.label(RichText::new(tr_fmt!("Suggestions ({})", settings.suggestions.len())).strong());
        }
        for s in &settings.suggestions {
            // A suggested acceptance shows the finding as the checks have it, never the text of the program.
            let key = (s.command == "accept_message").then(|| s.args.get("fingerprint").and_then(|k| k.as_str()).unwrap_or_default());
            let finding = key.map(|key| found.iter().find(|i| i.finding_key() == key || i.former_key().as_deref() == Some(key)));
            ui.horizontal_wrapped(|ui| {
                for (confirm, icon, hint) in [(true, Icon::Check, tr("Confirm the suggestion")), (false, Icon::Close, tr("Dismiss the suggestion"))] {
                    let known = !confirm || finding != Some(None);
                    if ui.add_enabled_ui(commands && known, |ui| icons::button(ui, icon, hint)).inner.clicked() {
                        step = Some(Step::Decide { id: s.id, confirm, user: user.to_string(), date: date.to_string() });
                    }
                }
                let args = s.args.iter().map(|(k, v)| format!("{k}: {}", v.as_str().map_or_else(|| v.to_string(), str::to_string))).collect::<Vec<_>>().join(", ");
                match finding {
                    Some(Some(i)) => _ = ui.label(openecraft_core::signoff::finding_text(prj, i)),
                    Some(None) => _ = ui.label(tr("The finding is not among the messages shown: check the project again")),
                    None => {
                        ui.monospace(&s.command);
                        ui.label(args);
                    }
                }
                ui.label(&s.reason);
                ui.weak(format!("{} {}", s.by, s.date));
            });
        }
        if !settings.agent_changes.is_empty() {
            ui.label(RichText::new(tr_fmt!("Changes made by programs ({})", settings.agent_changes.len())).strong());
            egui::ScrollArea::vertical().id_salt("agent_log").max_height(160.0).show(ui, |ui| {
                for c in settings.agent_changes.iter().rev() {
                    ui.label(openecraft_core::signoff::change_text(c));
                }
            });
        }
    });
    step
}

/// The commands of the check settings plugin are there (the plugin is switched on).
pub fn commands_on(plugins: &Plugins) -> bool {
    ["accept_message", "set_message_level", "set_check", "use_check_scheme", "reopen_changed_messages", "set_agent_check_policy", "decide_check_suggestion"].iter().all(|c| plugins.command(c).is_some())
}

/// Why the clicks that run its commands are unavailable.
pub fn plugin_off() -> &'static str {
    tr("The plugin Check settings is switched off")
}

/// Runs the click `step` as one undo step (an edit still open, a note typed, is committed first). Accepting, the
/// message levels and switching a check on or off run the commands of the check settings plugin; with the plugin
/// switched off they give [`plugin_off`] and change nothing (the pane disables them); taking back what no check reports any more and
/// importing a check scheme have no command and are steps of the pane.
pub fn check_step(session: &mut Session, plugins: &Plugins, step: Step) -> Result<(), String> {
    let command_step = matches!(step, Step::Accept { .. } | Step::Level(..) | Step::Check(..) | Step::UseScheme(..) | Step::ReopenChanged(..) | Step::Agents(..) | Step::Decide { .. });
    if command_step && !commands_on(plugins) {
        return Err(plugin_off().to_string());
    }
    match step {
        Step::Accept { issue, on, note, user, date } => {
            let args = json!({ "fingerprint": issue.finding_key(), "accept": on, "message": issue.message(), "user": user, "date": date, "note": note, "content": issue.content_key() });
            plugins_ui::run_named(session, plugins, "accept_message", args).map(|_| ())
        }
        // The stored key as it is: the commands trim and validate, and a scheme file may hold any key.
        Step::Unaccept(id) => edit_copy(session, "remove_accepted_message", |prj| {
            prj.check_settings.accepted.retain(|a| a.id != id);
            Ok(())
        }),
        Step::RemoveLevel(code) => edit_copy(session, "remove_message_level", |prj| {
            prj.check_settings_mut()?.set_level(&code, None);
            Ok(())
        }),
        Step::Level(code, level) => {
            let level = level.map_or("default", Level::key);
            plugins_ui::run_named(session, plugins, "set_message_level", json!({ "code": code, "level": level })).map(|_| ())
        }
        Step::Check(name, enabled) => plugins_ui::run_named(session, plugins, "set_check", json!({ "name": name, "enabled": enabled })).map(|_| ()),
        Step::UseScheme(name) => plugins_ui::run_named(session, plugins, "use_check_scheme", json!({ "name": name })).map(|_| ()),
        Step::ReopenChanged(on) => plugins_ui::run_named(session, plugins, "reopen_changed_messages", json!({ "enabled": on })).map(|_| ()),
        Step::Agents(policy) => plugins_ui::run_named(session, plugins, "set_agent_check_policy", json!({ "policy": policy.key() })).map(|_| ()),
        Step::Decide { id, confirm, user, date } => plugins_ui::run_named(session, plugins, "decide_check_suggestion", json!({ "id": id, "confirm": confirm, "user": user, "date": date })).map(|_| ()),
        Step::Fix { command, args, check } => as_check(session, plugins, &check, |session| plugins_ui::run_named(session, plugins, &command, args).map(|_| ())),
        Step::FixAll { fixes, check } => as_check(session, plugins, &check, |session| fix_all(session, plugins, &fixes)),
        Step::ApplyScheme(json) => edit_copy(session, "import_check_scheme", |prj| openecraft_core::checks::apply_scheme(prj, &json)),
        Step::RemoveStale(ids) => edit_copy(session, "remove_stale_accepted", |prj| {
            prj.check_settings.accepted.retain(|a| !ids.contains(&a.id));
            Ok(())
        }),
    }
}

/// Runs a quick fix of a message of `check`. The finding of a plugin names command and values: what it completes is the
/// plugin's step, not the person's.
fn as_check(session: &mut Session, plugins: &Plugins, check: &str, run: impl FnOnce(&mut Session) -> Result<(), String>) -> Result<(), String> {
    let plugin = plugins.list().iter().find(|l| l.origin != openecraft_api::Origin::BuiltIn && l.registry.checks.iter().any(|c| c.name == check));
    session.history.cause = plugin.map(|l| openecraft_core::engine::Cause { plugin: l.info.id.clone(), ..Default::default() });
    let ran = run(session);
    session.history.cause = None;
    ran
}

/// The quick fixes of the open messages of the check and kind of `like`, each command with its arguments once.
pub fn fixes_of_kind(issues: &[Issue], like: &Issue) -> Vec<(String, serde_json::Value)> {
    let code = like.code();
    let mut out: Vec<(String, serde_json::Value)> = Vec::new();
    // The menu asks for them in every frame, and a kind may have thousands.
    let mut seen: std::collections::HashSet<(&str, String)> = std::collections::HashSet::new();
    for fix in issues.iter().filter(|i| !i.accepted && i.fix.is_some() && i.check == like.check && i.code() == code).filter_map(|i| i.fix.as_ref()) {
        if seen.insert((fix.command.as_str(), fix.args.to_string())) {
            out.push((fix.command.clone(), fix.args.clone()));
        }
    }
    out
}

/// Runs `fixes` as one undo step. One that fails (the message is gone since) leaves the others; the error tells how many.
fn fix_all(session: &mut Session, plugins: &Plugins, fixes: &[(String, serde_json::Value)]) -> Result<(), String> {
    let failed = session.with_dynamic_batch(openecraft_core::engine::Origin::Editor, openecraft_api::output::BATCH.name, |batch| {
        let mut failed = Vec::new();
        for (name, args) in fixes {
            let ran = match plugins.command(name) {
                Some(command) => batch.step_command(plugins, command, &args.as_object().cloned().unwrap_or_default()),
                None => Err(tr_fmt!("Unknown command: {}", name)),
            };
            failed.extend(ran.err());
        }
        Ok((failed, true))
    })?;
    match failed.first() {
        Some(e) => Err(tr_fmt!("{} of {} messages could not be fixed: {}", failed.len(), fixes.len(), e)),
        None => Ok(()),
    }
}

/// What the Messages pane asks of the window.
#[derive(Default)]
pub struct CheckOut {
    pub errors: Vec<String>,
    /// The page and the item of a message.
    pub jump: Option<(usize, u64)>,
    /// The number of the project part a message is about.
    pub part: Option<String>,
    /// The layout view comes to the front.
    pub show_layout: bool,
    /// The messages to save as a file.
    pub csv: Option<String>,
    /// The message the AI assistant explains.
    pub ask: Option<Issue>,
}

/// The Messages pane: the messages of the project check as a table with filters;
/// a click on a column sorts, a click on a row shows the object, right click for more.
///
/// `selected`: the items selected on the page, `user`: who accepts a message.
#[allow(clippy::too_many_lines)]
pub fn check_pane(session: &mut Session, plugins: &Plugins, st: &mut CheckUi, selected: &BTreeSet<u64>, user: &str, ui: &mut egui::Ui) -> CheckOut {
    let mut out = CheckOut::default();
    let issues = session.analysis.issues.clone();
    let open = |s| issues.iter().filter(|i| i.severity == s && !i.accepted).count();
    let accepted = issues.iter().filter(|i| i.accepted).count();
    let mut export = false;
    let mut settings = false;
    if session.issues_outdated() {
        openecraft_ui::ui_kit::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tr("Results of an earlier state: the project changed since it was last checked")).weak());
                if ui.button(tr("Check again")).on_hover_text(tr("Check the project as it is now")).clicked() {
                    session.plugins_changed();
                }
            });
        });
        ui.add_space(4.0);
    }
    // A run of a part of the project (roadmap F15.3): after the checks were cancelled or while they run, the
    // messages of the part are found in the project as it is now, the others stay as they were.
    let mut scoped = None;
    let (ne, nw, ni) = (open(Severity::Error), open(Severity::Warning), open(Severity::Info));
    let page_idx = session.page;
    let can_scoped = session.can_check_scoped();
    let outdated = session.issues_outdated();
    let (scheme_names, in_use) = schemes(&session.prj);
    let commands = commands_on(plugins);
    let mut use_scheme = None;
    openecraft_ui::ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            use crate::style::Level as StyleLevel;
            let e_text = counted(ne, tr("1 error"), tr_fmt!("{} errors", ne));
            if openecraft_ui::ui_kit::severity_chip(ui, StyleLevel::Error, &e_text, st.errors).on_hover_text(tr("Errors")).clicked() {
                st.errors = !st.errors;
            }
            let w_text = counted(nw, tr("1 warning"), tr_fmt!("{} warnings", nw));
            if openecraft_ui::ui_kit::severity_chip(ui, StyleLevel::Warning, &w_text, st.warnings).on_hover_text(tr("Warnings")).clicked() {
                st.warnings = !st.warnings;
            }
            let n_text = counted(ni, tr("1 note"), tr_fmt!("{} notes", ni));
            if openecraft_ui::ui_kit::severity_chip(ui, StyleLevel::Info, &n_text, st.notes).on_hover_text(tr("Notes")).clicked() {
                st.notes = !st.notes;
            }
            ui.toggle_value(&mut st.accepted, tr_fmt!("Accepted ({})", accepted)).on_hover_text(tr("Show the messages accepted as checked"));
            ui.toggle_value(&mut st.current_page, tr("This page")).on_hover_text(tr("Only messages of the current page"));
            ui.add_enabled(pane_views::takes_filter(&st.view.def), egui::TextEdit::singleline(&mut st.filter).hint_text(tr("Filter")).desired_width(140.0));
            let why = tr("Only while the messages are of an earlier state and the project as it is now is analysed");
            ui.menu_button(tr("Check part of the project"), |ui| {
                let run = |scope| openecraft_api::CheckRun { scope, ..Default::default() };
                if ui.add_enabled(can_scoped, egui::Button::new(tr("Check this page"))).on_disabled_hover_text(why).clicked() {
                    scoped = Some(run(openecraft_api::RunScope::Pages(vec![page_idx])));
                }
                let picked = ui.add_enabled(can_scoped && !selected.is_empty(), egui::Button::new(tr("Check the selection")));
                let picked = if can_scoped { picked.on_disabled_hover_text(tr("Select objects on the page first")) } else { picked.on_disabled_hover_text(why) };
                if picked.clicked() {
                    scoped = Some(run(openecraft_api::RunScope::Items(selected.iter().map(|id| (page_idx, *id)).collect())));
                }
                let accepted_btn = ui.add_enabled(can_scoped, egui::Button::new(tr("Check only the accepted messages")));
                if accepted_btn.on_hover_text(tr("Accepted messages that are no longer found disappear; the other messages stay as they are")).on_disabled_hover_text(why).clicked() {
                    scoped = Some(openecraft_api::CheckRun { completed_only: true, ..Default::default() });
                }
                if ui.button(tr("Check the entire project")).clicked() {
                    scoped = Some(run(openecraft_api::RunScope::Project));
                }
            });
            ui.add_enabled_ui(commands, |ui| {
                let shown = if in_use.is_empty() { tr("No check scheme").to_string() } else { in_use.clone() };
                egui::ComboBox::from_id_salt("check_scheme").selected_text(shown).show_ui(ui, |ui| {
                    if ui.selectable_label(in_use.is_empty(), tr("No check scheme")).clicked() && !in_use.is_empty() {
                        use_scheme = Some(String::new());
                    }
                    for name in &scheme_names {
                        if ui.selectable_label(*name == in_use, name.as_str()).clicked() && *name != in_use {
                            use_scheme = Some(name.clone());
                        }
                    }
                });
            })
            .response
            .on_hover_text(tr("The check scheme the project uses: which checks run, the level and the category of their messages"))
            .on_disabled_hover_text(plugin_off());
            settings = icons::button(ui, Icon::Settings, tr("Check settings: checks, message levels, accepted messages")).clicked();
            export = ui.add_enabled_ui(!outdated, |ui| icons::button(ui, Icon::Download, tr("Export the messages as CSV"))).inner.on_disabled_hover_text(tr("The messages are those of an earlier state: check the project again before exporting them")).clicked();
        });
    });
    match scoped {
        // The whole project is checked beside the window, like "Check again".
        Some(run) if run.scope == openecraft_api::RunScope::Project && !run.completed_only => session.plugins_changed(),
        Some(run) => {
            session.check_scoped(plugins, &run);
        }
        None => {}
    }
    if settings {
        st.show_settings = true;
    }
    if let Some(name) = use_scheme {
        out.errors.extend(check_step(session, plugins, Step::UseScheme(name)).err());
    }
    if export {
        out.csv = Some(checks::issues_csv(&session.prj, &issues));
    }
    let mut reason = std::mem::take(&mut st.reason);
    let page = session.page;
    if !st.is_current(session) {
        // The messages follow in the next frame (`CheckUi::update`).
        ui.ctx().request_repaint();
    }
    if let Some(e) = &st.view.error {
        ui.label(e.as_str());
    }
    let table_columns = [
        Column::new("severity", "").fixed(28.0),
        Column::new("check", tr("Check")),
        Column::new("message", tr("Message")),
        Column::new("page", tr("Page")),
        Column::new("object", tr("Object")),
    ];
    let mut table = Table::new(ui, "messages_table", &table_columns);
    st.sort = table.sort().map_or((0, false), |sort| (sort.column, sort.descending));
    let groups = st.shown(page);
    let prj = &session.prj;
    let on = commands_on(plugins);
    let fixes: std::collections::HashSet<&str> = issues.iter().filter_map(|i| i.fix.as_ref()).map(|f| f.command.as_str()).filter(|c| plugins.command(c).is_some()).collect();
    let headings = groups.len() > 1 || groups.first().is_some_and(|g| !g.0.is_empty());
    let mut action = None;
    enum Entry<'a> {
        Heading(String),
        Row(&'a IssueRow),
    }
    let mut entries = Vec::new();
    for (category, rows) in &groups {
        if headings {
            let title = if category.is_empty() { tr("No category").to_string() } else { category.to_string() };
            entries.push(Entry::Heading(tr_fmt!("{} ({})", title, rows.len())));
        }
        for m in rows {
            entries.push(Entry::Row(m));
        }
    }
    if entries.is_empty() {
        ui.label(tr("✔ No problems found."));
    } else {
        if table.fit_all_requested() {
            let sample: Vec<Vec<String>> = (0..table_columns.len()).map(|column| {
                if column == 0 {
                    Vec::new()
                } else {
                    entries.iter().take(500).filter_map(|entry| match (entry, column) {
                        (Entry::Heading(title), 1) => Some(title.clone()),
                        (Entry::Row(m), 1) => Some(m.check.clone()),
                        (Entry::Row(m), 2) => Some(m.issue.message().replace('\n', " ")),
                        (Entry::Row(m), 3) => Some(m.page.clone()),
                        (Entry::Row(m), 4) => Some(m.object.clone()),
                        _ => None,
                    }).collect()
                }
            }).collect();
            table.fit_all_content(ui, |column| sample[column].iter().map(String::as_str));
        } else if let Some(column) = table.auto_size_column().filter(|&column| column > 0) {
            let cells: Vec<String> = entries.iter().filter_map(|entry| match (entry, column) {
                (Entry::Heading(title), 1) => Some(title.clone()),
                (Entry::Row(m), 1) => Some(m.check.clone()),
                (Entry::Row(m), 2) => Some(m.issue.message().replace('\n', " ")),
                (Entry::Row(m), 3) => Some(m.page.clone()),
                (Entry::Row(m), 4) => Some(m.object.clone()),
                _ => None,
            }).collect();
            table.fit_content(ui, column, cells.iter().map(String::as_str));
        }
        let wrap = table.wrap();
        table.show_wrapped(ui, entries.len(), |ui, widths, base_height| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            entries.iter().map(|entry| match entry {
                Entry::Heading(title) => widths.get(1).map_or(base_height, |&w| base_height.max(wrapped_cell_height(ui, title, &font, w))),
                Entry::Row(m) => {
                    let message = m.issue.message();
                    [(1, m.check.as_str()), (2, message.as_str()), (3, m.page.as_str()), (4, m.object.as_str())]
                        .into_iter()
                        .fold(base_height, |max_h, (col, text)| {
                            widths.get(col).map_or(max_h, |&w| max_h.max(wrapped_cell_height(ui, text, &font, w)))
                        })
                }
            }).collect()
        }, |_, _| {}, |_, mut row| {
            match &entries[row.index()] {
                Entry::Heading(title) => {
                    row.col(|_| {});
                    row.col(|ui| {
                        let label = if wrap { egui::Label::new(RichText::new(title).strong()).wrap() } else { egui::Label::new(RichText::new(title).strong()).truncate() };
                        ui.add(label);
                    });
                    for _ in 2..5 {
                        row.col(|_| {});
                    }
                }
                Entry::Row(m) => {
                    let (issue, pg, obj, check) = (&m.issue, &m.page, &m.object, &m.check);
                    row.col(|ui| {
                        let (icon, color) = match issue.severity {
                            Severity::Error => (Icon::Error, crate::style::error()),
                            Severity::Warning => (Icon::Warning, crate::style::warning()),
                            Severity::Info => (Icon::Info, ui.visuals().weak_text_color()),
                        };
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                        icons::paint(ui.painter(), rect, if issue.accepted { Icon::Check } else { icon }, color);
                    });
                    row.col(|ui| {
                        let label = if wrap { egui::Label::new(check.as_str()).wrap() } else { egui::Label::new(check.as_str()).truncate() };
                        ui.add(label).on_hover_text(tr_fmt!("Code: {}", issue.code()));
                    });
                    row.col(|ui| {
                        let msg_text = issue.message();
                        let msg = if issue.accepted { RichText::new(&msg_text).weak() } else { RichText::new(&msg_text) };
                        let label = if wrap { egui::Label::new(msg).wrap().sense(egui::Sense::click()) } else { egui::Label::new(msg).truncate().sense(egui::Sense::click()) };
                        let r = ui.add(label);
                        // The full text too: the column may be narrower than the message.
                        let layout = issue.target.is_none() && issue.check == "panel_layout";
                        let show = match (issue.target, issue.parts.first()) {
                            (Some((pg, id)), _) => Some(Action::Jump(pg, id)),
                            (None, Some(number)) => Some(Action::Part(number.clone())),
                            (None, None) => layout.then_some(Action::ShowLayout),
                        };
                        let how = if show.is_some() { tr("Click to show, right click for more") } else { tr("Right click for more") };
                        let accepted = acceptance_text(&prj.check_settings, issue).map(|t| format!("\n\n{t}")).unwrap_or_default();
                        // Looked up under the pointer only: the list may have thousands of rows.
                        let r = r.on_hover_ui(|ui| {
                            let explained = plugins.explanation(issue).map(|t| format!("\n\n{t}")).unwrap_or_default();
                            ui.label(format!("{msg_text}{explained}{accepted}\n\n{how}"));
                        });
                        if r.clicked() {
                            action = show;
                        }
                        r.context_menu(|ui| {
                            if (issue.target.is_some() || !issue.parts.is_empty()) && ui.button(tr("Show")).clicked() {
                                action = match issue.target {
                                    Some((pg, id)) => Some(Action::Jump(pg, id)),
                                    None => issue.parts.first().cloned().map(Action::Part),
                                };
                                ui.close();
                            }
                            if let Some(fix) = issue.fix.as_ref().filter(|_| !issue.accepted) {
                                let known = fixes.contains(fix.command.as_str());
                                let fix_btn = ui.add_enabled(known, egui::Button::new(fix.title())).on_hover_text(tr("Quick fix: one undo step")).on_disabled_hover_text(tr("The plugin of the quick fix is switched off"));
                                if fix_btn.clicked() {
                                    action = Some(Action::Edit(Step::Fix { command: fix.command.clone(), args: fix.args.clone(), check: issue.check.clone() }));
                                    ui.close();
                                }
                                let all = fixes_of_kind(&issues, issue);
                                if all.len() > 1 && ui.add_enabled(known, egui::Button::new(tr_fmt!("Fix all {} of this kind", all.len()))).on_hover_text(tr("The quick fixes of all open messages of this kind in the project: one undo step")).clicked() {
                                    action = Some(Action::Edit(Step::FixAll { fixes: all, check: issue.check.clone() }));
                                    ui.close();
                                }
                            }
                            let label = if issue.accepted { tr("Take the acceptance back") } else { tr("Accept as checked") };
                            if ui.add_enabled(on, egui::Button::new(label)).on_disabled_hover_text(plugin_off()).clicked() {
                                action = Some(Action::Accept((*issue).clone(), !issue.accepted, String::new()));
                                ui.close();
                            }
                            if !issue.accepted {
                                ui.add_enabled_ui(on, |ui| ui.menu_button(tr("Accept with a reason"), |ui| {
                                    ui.add(egui::TextEdit::singleline(&mut reason).hint_text(tr("Why the message is accepted")).desired_width(240.0));
                                    if ui.add_enabled(!reason.trim().is_empty(), egui::Button::new(tr("Accept as checked"))).clicked() {
                                        action = Some(Action::Accept((*issue).clone(), true, reason.trim().to_string()));
                                        ui.close();
                                    }
                                }))
                                .response
                                .on_disabled_hover_text(plugin_off());
                            }
                            ui.add_enabled_ui(on, |ui| ui.menu_button(tr("Level of this kind of message"), |ui| {
                                for l in [Level::Error, Level::Warning, Level::Info, Level::Off] {
                                    if ui.button(level_title(l)).clicked() {
                                        action = Some(Action::Edit(Step::Level(issue.code(), Some(l))));
                                        ui.close();
                                    }
                                }
                                if ui.button(tr("As defined by the check")).clicked() {
                                    action = Some(Action::Edit(Step::Level(issue.code(), None)));
                                    ui.close();
                                }
                            }))
                            .response
                            .on_disabled_hover_text(plugin_off());
                            if !issue.check.is_empty() && ui.add_enabled(on, egui::Button::new(tr_fmt!("Switch off the check \"{}\"", check))).on_disabled_hover_text(plugin_off()).clicked() {
                                action = Some(Action::Edit(Step::Check(issue.check.clone(), false)));
                                ui.close();
                            }
                            ui.separator();
                            if icons::text_button(ui, Icon::Assistant, tr("Ask the AI assistant")).clicked() {
                                action = Some(Action::Ask((*issue).clone()));
                                ui.close();
                            }
                        });
                    });
                    row.col(|ui| {
                        let label = if wrap { egui::Label::new(pg.as_str()).wrap() } else { egui::Label::new(pg.as_str()).truncate() };
                        ui.add(label).on_hover_text(pg);
                    });
                    row.col(|ui| {
                        let text = RichText::new(obj).monospace();
                        let label = if wrap { egui::Label::new(text).wrap() } else { egui::Label::new(text).truncate() };
                        ui.add(label).on_hover_text(obj);
                    });
                }
            }
        });
    }
    st.reason = std::mem::take(&mut reason);
    match action {
        Some(Action::Jump(pg, id)) => out.jump = Some((pg, id)),
        Some(Action::Part(number)) => out.part = Some(number),
        Some(Action::ShowLayout) => out.show_layout = true,
        Some(Action::Edit(step)) => out.errors.extend(check_step(session, plugins, step).err()),
        Some(Action::Accept(issue, on, note)) => {
            let step = Step::Accept { issue, on, note, user: user.to_string(), date: openecraft_ui::io::today() };
            out.errors.extend(check_step(session, plugins, step).err());
            st.reason.clear();
        }
        Some(Action::Ask(issue)) => out.ask = Some(issue),
        None => {}
    }
    out
}

#[cfg(test)]
mod tests;
