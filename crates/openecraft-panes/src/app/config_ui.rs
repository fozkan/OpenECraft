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
use openecraft_ui::table::{Column, Table, wrapped_cell_height};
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
                let opt_cols = [
                    Column::new("name", tr("Name")),
                    Column::new("choices", tr("Choices (separated by commas)")),
                    Column::new("value", tr("Value")),
                    Column::new("actions", "").fixed(32.0),
                ];
                let mut opt_table = Table::new(ui, "cfgoptions", &opt_cols).max_height(260.0);
                let opt_choices: Vec<String> = cfg.options.iter().map(|o| o.choices.join(", ")).collect();
                if opt_table.fit_all_requested() {
                    opt_table.fit_all_content(ui, |col| -> Vec<&str> {
                        match col {
                            0 => cfg.options.iter().take(500).map(|o| o.name.as_str()).collect(),
                            1 => opt_choices.iter().take(500).map(String::as_str).collect(),
                            2 => cfg.options.iter().take(500).map(|o| o.value.as_str()).collect(),
                            _ => Vec::new(),
                        }
                    });
                } else if let Some(col) = opt_table.auto_size_column() {
                    match col {
                        0 => opt_table.fit_content(ui, col, cfg.options.iter().map(|o| o.name.as_str())),
                        1 => opt_table.fit_content(ui, col, opt_choices.iter().map(String::as_str)),
                        2 => opt_table.fit_content(ui, col, cfg.options.iter().map(|o| o.value.as_str())),
                        _ => {}
                    }
                }
                let mut opt_order: Vec<usize> = (0..cfg.options.len()).collect();
                if let Some(sort) = opt_table.sort() {
                    opt_order.sort_by(|&a, &b| {
                        let cell = |i: usize| match sort.column {
                            0 => cfg.options[i].name.as_str(),
                            1 => opt_choices[i].as_str(),
                            2 => cfg.options[i].value.as_str(),
                            _ => "",
                        };
                        sort.compare(cell(a), cell(b))
                    });
                }
                opt_table.hold_order(ui, &mut opt_order);
                opt_table.show(ui, opt_order.len(), |_, _| {}, |row_ui, mut row| {
                    let i = opt_order[row.index()];
                    let o = &mut cfg.options[i];
                    let menu = row_menu::begin(row_ui, ("option", row_menu::content(o)));
                    row.col(|ui| {
                        ui.push_id(i, |ui| {
                            let w = ui.available_width().max(40.0);
                            ui.add(openecraft_ui::ui_kit::text_field(ui, &mut o.name, w));
                        });
                    });
                    row.col(|ui| {
                        ui.push_id(i, |ui| {
                            let mut choices = o.choices.join(", ");
                            let w = ui.available_width().max(40.0);
                            if ui.add(openecraft_ui::ui_kit::text_field(ui, &mut choices, w)).changed() {
                                o.choices = choices.split(',').map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect();
                            }
                        });
                    });
                    row.col(|ui| {
                        ui.push_id(i, |ui| {
                            let w = ui.available_width().max(40.0);
                            if o.choices.is_empty() {
                                ui.add(openecraft_ui::ui_kit::text_field(ui, &mut o.value, w));
                            } else {
                                egui::ComboBox::from_id_salt(("cfgval", i)).width(w).selected_text(o.value.clone()).show_ui(ui, |ui| {
                                    for c in &o.choices {
                                        ui.selectable_value(&mut o.value, c.clone(), c);
                                    }
                                });
                            }
                        });
                    });
                    row.col(|ui| {
                        if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                            steps.push(Step::RemoveOption(i, shown.options[i].name.clone()));
                        }
                    });
                    menu.end_at(row_ui, &[row.response().rect]);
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
                let rule_cols = [
                    Column::new("num", "").fixed(32.0),
                    Column::new("macro", tr("Macro")),
                    Column::new("variant", tr("Variant")),
                    Column::new("values", tr("Values (KEY=value; …)")),
                    Column::new("condition", tr("Condition (OPTION=value & …)")),
                    Column::new("actions", "").fixed(32.0),
                ];
                let mut rule_table = Table::new(ui, "cfgrules", &rule_cols).max_height(260.0);
                let rule_variants: Vec<String> = cfg.rules.iter().map(|r| {
                    if r.variant.is_empty() {
                        page_macros.iter().find(|m| m.0 == r.macro_name).and_then(|m| m.1.first()).cloned().unwrap_or_default()
                    } else {
                        r.variant.clone()
                    }
                }).collect();
                if rule_table.fit_all_requested() {
                    rule_table.fit_all_content(ui, |col| -> Vec<&str> {
                        match col {
                            1 => cfg.rules.iter().take(500).map(|r| r.macro_name.as_str()).collect(),
                            2 => rule_variants.iter().take(500).map(String::as_str).collect(),
                            3 => cfg.rules.iter().take(500).map(|r| r.values.as_str()).collect(),
                            4 => cfg.rules.iter().take(500).map(|r| r.condition.as_str()).collect(),
                            _ => Vec::new(),
                        }
                    });
                } else if let Some(col) = rule_table.auto_size_column() {
                    match col {
                        1 => rule_table.fit_content(ui, col, cfg.rules.iter().map(|r| r.macro_name.as_str())),
                        2 => rule_table.fit_content(ui, col, rule_variants.iter().map(String::as_str)),
                        3 => rule_table.fit_content(ui, col, cfg.rules.iter().map(|r| r.values.as_str())),
                        4 => rule_table.fit_content(ui, col, cfg.rules.iter().map(|r| r.condition.as_str())),
                        _ => {}
                    }
                }
                let mut rule_order: Vec<usize> = (0..cfg.rules.len()).collect();
                if let Some(sort) = rule_table.sort() {
                    rule_order.sort_by(|&a, &b| {
                        let cell = |i: usize| match sort.column {
                            1 => cfg.rules[i].macro_name.as_str(),
                            2 => rule_variants[i].as_str(),
                            3 => cfg.rules[i].values.as_str(),
                            4 => cfg.rules[i].condition.as_str(),
                            _ => "",
                        };
                        sort.compare(cell(a), cell(b))
                    });
                }
                let rule_wrap = rule_table.wrap();
                rule_table.hold_order(ui, &mut rule_order);
                rule_table.show_wrapped(ui, rule_order.len(), |ui, widths, base_height| {
                    let font = egui::TextStyle::Body.resolve(ui.style());
                    let pad_x = (ui.spacing().button_padding.x * 2.0 + 4.0).max(8.0);
                    let pad_y = (ui.spacing().button_padding.y * 2.0 + 4.0).max(6.0);
                    rule_order.iter().map(|&i| {
                        let r = &shown.rules[i];
                        [(3, r.values.as_str()), (4, r.condition.as_str())].into_iter().fold(base_height, |h, (c, txt)| {
                            let Some(&w) = widths.get(c) else { return h };
                            h.max(wrapped_cell_height(ui, txt, &font, (w - pad_x).max(16.0)) + pad_y)
                        })
                    }).collect()
                }, |_, _| {}, |row_ui, mut row| {
                    let i = rule_order[row.index()];
                    let r = &mut cfg.rules[i];
                    let menu = row_menu::begin(row_ui, ("rule", row_menu::content(r)));
                    row.col(|ui| {
                        ui.label(format!("{}", i + 1));
                    });
                    row.col(|ui| {
                        let w = ui.available_width().max(40.0);
                        egui::ComboBox::from_id_salt(("cfgmacro", i)).selected_text(r.macro_name.clone()).width(w).show_ui(ui, |ui| {
                            for (name, _) in &page_macros {
                                ui.selectable_value(&mut r.macro_name, name.clone(), name);
                            }
                        });
                    });
                    row.col(|ui| {
                        let w = ui.available_width().max(40.0);
                        let variants = page_macros.iter().find(|m| m.0 == r.macro_name).map(|m| m.1.clone()).unwrap_or_default();
                        egui::ComboBox::from_id_salt(("cfgvar", i)).selected_text(if r.variant.is_empty() { variants.first().cloned().unwrap_or_default() } else { r.variant.clone() }).width(w).show_ui(ui, |ui| {
                            for (vi, v) in variants.iter().enumerate() {
                                let value = if vi == 0 { String::new() } else { v.clone() };
                                ui.selectable_value(&mut r.variant, value, v);
                            }
                        });
                    });
                    row.col(|ui| {
                        ui.push_id(i, |ui| {
                            let w = ui.available_width().max(40.0);
                            if rule_wrap {
                                ui.add(egui::TextEdit::multiline(&mut r.values).hint_text(tr("e.g. NAME=Pump; POWER={POWER}")).return_key(None::<egui::KeyboardShortcut>).desired_width(w).desired_rows(1));
                            } else {
                                ui.add(egui::TextEdit::singleline(&mut r.values).hint_text(tr("e.g. NAME=Pump; POWER={POWER}")).desired_width(w));
                            }
                        });
                    });
                    row.col(|ui| {
                        ui.push_id(i, |ui| {
                            let w = ui.available_width().max(40.0);
                            if rule_wrap {
                                ui.add(egui::TextEdit::multiline(&mut r.condition).hint_text(tr("e.g. STARTER=DOL")).return_key(None::<egui::KeyboardShortcut>).desired_width(w).desired_rows(1));
                            } else {
                                ui.add(egui::TextEdit::singleline(&mut r.condition).hint_text(tr("e.g. STARTER=DOL")).desired_width(w));
                            }
                        });
                    });
                    row.col(|ui| {
                        if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                            steps.push(Step::RemoveRule(i, shown.rules[i].clone()));
                        }
                    });
                    menu.end_at(row_ui, &[row.response().rect]);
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
