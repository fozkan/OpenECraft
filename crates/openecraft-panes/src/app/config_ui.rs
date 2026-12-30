//! Configurator window: options with their choices, rules that insert page macros
//! (variant, placeholder values, condition) and generating the pages; above them the configurations of macros with
//! components ([`configurations`]).

use super::edit_copy;
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::config::{self, ConfigOption, Configuration, Generated, Rule};
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::macros::{available, MacroKind, MacroLibrary};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu;
use egui::RichText;
use configurations::{configuration_step, configurations_card, Act, Asked};
use serde_json::json;
use std::collections::BTreeSet;

pub mod configurations;

#[derive(Default)]
pub struct ConfigUi {
    pub open: bool,
    pub configurations: configurations::State,
}

/// A click of the pane: one undo step each.
pub enum Step {
    /// A new option with a name not taken.
    AddOption,
    /// Removes the option of the row, which must still have the name.
    RemoveOption(usize, String),
    /// A new rule that inserts the page macro.
    AddRule(String),
    /// Removes the rule of the row, which must still be the one shown.
    RemoveRule(usize, Rule),
}

/// The configuration `after` instead of the project's, as an edit that stays open while the user types: one undo step
/// at the commit after the gesture.
pub fn open_configuration(session: &mut Session, after: Configuration) -> Result<(), String> {
    if after == session.prj.configuration {
        return Ok(());
    }
    // Made from the project's own field: the op fits.
    let op = TypedOp::set_field(FieldValue::configuration(session.prj.configuration.clone()), FieldValue::configuration(after));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}

/// Runs the click `step` as one undo step, after an edit still open; a row that changed since it was drawn is
/// refused. Rules are added and removed by the commands `add_rule` and `delete_rule` of the configurator plugin
/// (with it switched off they are refused), options by steps of the pane: the command names an option, not its row.
pub fn config_step(session: &mut Session, plugins: &Plugins, step: Step) -> Result<(), String> {
    match step {
        Step::AddOption => edit_copy(session, "add_config_option", |prj| {
            let options = &mut prj.configuration.options;
            let name = (options.len() + 1..).map(|n| format!("OPTION{n}")).find(|name| options.iter().all(|o| &o.name != name)).unwrap_or_default();
            options.push(ConfigOption { name, ..Default::default() });
            Ok(())
        }),
        Step::RemoveOption(i, name) => edit_copy(session, "remove_config_option", |prj| {
            if prj.configuration.options.get(i).is_none_or(|o| o.name != name) {
                return Err(tr_fmt!("Unknown option {}", name));
            }
            prj.configuration.options.remove(i);
            Ok(())
        }),
        Step::AddRule(macro_name) => super::plugins_ui::run_named(session, plugins, "add_rule", json!({ "macro": macro_name })).map(|_| ()),
        Step::RemoveRule(i, rule) => {
            if session.prj.configuration.rules.get(i) != Some(&rule) {
                return Err(tr_fmt!("No rule {}", i + 1));
            }
            super::plugins_ui::run_named(session, plugins, "delete_rule", json!({ "number": i + 1 })).map(|_| ())
        }
    }
}

/// Generates the pages of the rules (`config::generate`) as one undo step named `generate_pages`, after an edit still
/// open. With a rule that has a problem, or a generated page released, nothing changes and the reason is given.
pub fn generate_pages(session: &mut Session, lib: &MacroLibrary) -> Result<Generated, String> {
    let mut out = Generated::default();
    edit_copy(session, "generate_pages", |prj| {
        out = config::generate(prj, lib)?;
        Ok(())
    })?;
    Ok(out)
}

/// What the window does after the Configurator pane.
#[derive(Default)]
pub struct ConfigOut {
    /// Messages of what was done, and why something was refused.
    pub told: Vec<Result<String, String>>,
    /// Generating ran: the selection on the page may be gone.
    pub generated: bool,
    /// A click of the configurations ran: items of the selection may be gone.
    pub configured: bool,
    /// A page (id) to show, with an item on it (0: none).
    pub goto: Option<(u64, u64)>,
}

/// What the card of the configurations needs beside the project.
pub struct Configurations<'a> {
    pub state: &'a mut configurations::State,
    /// The project window.
    pub window: u32,
    /// The pages other users have locked.
    pub held: &'a BTreeSet<u64>,
}

/// The Configurator pane: what was typed becomes an open edit, a click a step of its own.
#[allow(clippy::too_many_lines)]
pub fn config_pane(session: &mut Session, plugins: &Plugins, lib: &MacroLibrary, st: &mut Configurations<'_>, ui: &mut egui::Ui) -> ConfigOut {
    let mut out = ConfigOut::default();
    let page_macros: Vec<(String, Vec<String>)> =
        available(&session.prj, lib).into_iter().filter(|m| m.kind == MacroKind::Page).map(|m| (m.name.clone(), m.variant_names())).collect();
    let problems = config::problems(&session.prj, lib);
    let generated = session.prj.pages.iter().filter(|p| p.is_of_rules()).count();
    let mut generate = false;
    let mut asked = Asked::default();
    let mut steps = Vec::new();
    let rules_on = plugins.command("add_rule").is_some() && plugins.command("delete_rule").is_some();
    let mut cfg = session.prj.configuration.clone();
    let shown = cfg.clone();
    ui.scope(|ui| {
        // With the plugin switched off the whole pane is read only: its commands and its steps are one function.
        if !rules_on {
            ui.disable();
            ui.label(tr_fmt!("The plugin {} is switched off", tr("Configurator")));
        }
        egui::ScrollArea::vertical().id_salt("config_pane").auto_shrink([false, false]).show(ui, |ui| {
            asked = configurations_card(ui, session, lib, st.state, st.window, st.held);
            ui.add_space(6.0);
            ui.weak(tr("Rules insert macros when their condition holds. Generating replaces the generated pages whose rule gives something else now; option values fill {OPTION} placeholders."));
            ui.add_space(4.0);
            openecraft_ui::ui_kit::card(ui, |ui| {
                openecraft_ui::ui_kit::card_header_with(ui, tr("Options"), |ui| {
                    if icons::text_button(ui, Icon::Plus, tr("Option")).clicked() {
                        steps.push(Step::AddOption);
                    }
                });
                egui::ScrollArea::horizontal().id_salt("cfgoptions_scroll").auto_shrink([false, true]).show(ui, |ui| {
                    egui::Grid::new("cfgoptions").striped(true).num_columns(4).spacing([10.0, 4.0]).show(ui, |ui| {
                        for h in [tr("Name"), tr("Choices (separated by commas)"), tr("Value"), ""] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for (i, o) in cfg.options.iter_mut().enumerate() {
                            let menu = row_menu::begin(ui, ("option", row_menu::content(o)));
                            ui.add(openecraft_ui::ui_kit::text_field(ui, &mut o.name, 110.0));
                            let mut choices = o.choices.join(", ");
                            if ui.add(openecraft_ui::ui_kit::text_field(ui, &mut choices, 220.0)).changed() {
                                o.choices = choices.split(',').map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect();
                            }
                            if o.choices.is_empty() {
                                ui.add(openecraft_ui::ui_kit::text_field(ui, &mut o.value, 120.0));
                            } else {
                                egui::ComboBox::from_id_salt(("cfgval", i)).selected_text(o.value.clone()).show_ui(ui, |ui| {
                                    for c in &o.choices {
                                        ui.selectable_value(&mut o.value, c.clone(), c);
                                    }
                                });
                            }
                            if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                                steps.push(Step::RemoveOption(i, shown.options[i].name.clone()));
                            }
                            ui.end_row();
                            menu.end(ui);
                        }
                    });
                });
            });
            ui.add_space(6.0);
            openecraft_ui::ui_kit::card(ui, |ui| {
                openecraft_ui::ui_kit::card_header_with(ui, tr("Rules"), |ui| {
                    if ui.add_enabled_ui(!page_macros.is_empty(), |ui| icons::text_button(ui, Icon::Plus, tr("Rule"))).inner.clicked() {
                        steps.push(Step::AddRule(page_macros[0].0.clone()));
                    }
                });
                if page_macros.is_empty() {
                    ui.weak(tr("The macro library has no macro of a whole page (Macros › Save page as macro…)."));
                }
                egui::ScrollArea::horizontal().id_salt("cfgrules_scroll").auto_shrink([false, true]).show(ui, |ui| {
                    egui::Grid::new("cfgrules").striped(true).num_columns(6).spacing([10.0, 4.0]).show(ui, |ui| {
                        for h in ["", tr("Macro"), tr("Variant"), tr("Values (KEY=value; …)"), tr("Condition (OPTION=value & …)"), ""] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for (i, r) in cfg.rules.iter_mut().enumerate() {
                            let menu = row_menu::begin(ui, ("rule", row_menu::content(r)));
                            ui.label(format!("{}", i + 1));
                            egui::ComboBox::from_id_salt(("cfgmacro", i)).selected_text(r.macro_name.clone()).width(150.0).show_ui(ui, |ui| {
                                for (name, _) in &page_macros {
                                    ui.selectable_value(&mut r.macro_name, name.clone(), name);
                                }
                            });
                            let variants = page_macros.iter().find(|m| m.0 == r.macro_name).map(|m| m.1.clone()).unwrap_or_default();
                            egui::ComboBox::from_id_salt(("cfgvar", i)).selected_text(if r.variant.is_empty() { variants.first().cloned().unwrap_or_default() } else { r.variant.clone() }).width(50.0).show_ui(ui, |ui| {
                                for (vi, v) in variants.iter().enumerate() {
                                    let value = if vi == 0 { String::new() } else { v.clone() };
                                    ui.selectable_value(&mut r.variant, value, v);
                                }
                            });
                            ui.add(egui::TextEdit::singleline(&mut r.values).hint_text(tr("e.g. NAME=Pump; POWER={POWER}")).desired_width(220.0));
                            ui.add(egui::TextEdit::singleline(&mut r.condition).hint_text(tr("e.g. STARTER=DOL")).desired_width(170.0));
                            if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                                steps.push(Step::RemoveRule(i, shown.rules[i].clone()));
                            }
                            ui.end_row();
                            menu.end(ui);
                        }
                    });
                });
            });
            ui.add_space(6.0);
            openecraft_ui::ui_kit::card(ui, |ui| {
                for p in &problems {
                    ui.colored_label(crate::style::lock(), p);
                }
                ui.horizontal_wrapped(|ui| {
                    generate = ui.add_enabled_ui(problems.is_empty() && !cfg.rules.is_empty(), |ui| icons::text_button(ui, Icon::Settings, tr("Generate pages"))).inner.clicked();
                    ui.weak(tr_fmt!("{} generated pages in the project (one whose rule gives something else now is replaced, with the changes on it)", generated));
                });
                if !cfg.rules.is_empty() && icons::text_button(ui, Icon::Configurator, tr("Convert to a configuration")).on_hover_text(tr("The options become parameters and the rules components of a macro. The generated pages stay as they are, and follow the configuration from then on without losing what you changed on them")).clicked() {
                    asked.act = Some(Act::Convert);
                }
            });
        });
    });
    if let Err(e) = open_configuration(session, cfg) {
        out.told.push(Err(e));
    }
    for step in steps {
        if let Err(e) = config_step(session, plugins, step) {
            out.told.push(Err(e));
        }
    }
    if generate {
        match generate_pages(session, lib) {
            Ok(g) => out.told.push(Ok(tr_fmt!("{} pages removed, {} pages generated", g.removed, g.pages.len()))),
            Err(e) => out.told.push(Err(tr_fmt!("Generation failed: {}", e))),
        }
        session.page = session.page.min(session.prj.pages.len() - 1);
        out.generated = true;
    }
    out.goto = asked.goto;
    for act in [asked.values, asked.act].into_iter().flatten() {
        out.configured = true;
        // A click for values that are refused does nothing.
        if !configuration_act(session, plugins, lib, st, act, &mut out.told) {
            break;
        }
    }
    out
}

/// Runs a click of the configurations and stays on the page shown, wherever it is then. Whether it was done.
fn configuration_act(session: &mut Session, plugins: &Plugins, lib: &MacroLibrary, st: &mut Configurations<'_>, act: Act, told: &mut Vec<Result<String, String>>) -> bool {
    let page = session.prj.pages.get(session.page).map(|p| p.id);
    let done = configuration_step(session, plugins, lib, st.held, st.state, act);
    let ok = done.is_ok();
    told.extend(done.transpose());
    let pages = &session.prj.pages;
    let at = pages.iter().position(|p| Some(p.id) == page).unwrap_or(session.page).min(pages.len() - 1);
    session.page = at;
    ok
}
