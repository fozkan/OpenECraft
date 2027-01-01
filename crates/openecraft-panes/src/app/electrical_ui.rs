//! Electrical calculations: supply and installation conditions, short circuit and
//! selectivity, loads and power supply budgets, safety functions (ISO 13849-1) and
//! the rule libraries / customer rule sets the project is verified against.

use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu;
use openecraft_ui::table::{wrapped_cell_height, Column, Table as UiTable};
use openecraft_i18n::{tr, tr_fmt};
use super::typed_text::{parse_tags, typed_text};
use crate::session::Session;
use openecraft_core::electrical::{ConditionsExt, Coordination, Earthing, Electrical, Insulation, Material, Transformer};
use openecraft_core::conductors::{self, Tables};
use openecraft_core::electrical::Nfpa;
use openecraft_core::issue::Verdict;
use openecraft_core::engine::{FieldValue, Op as EngineOp, Origin, TypedOp};
use openecraft_core::model::{ReportId, ReportKind};
use openecraft_core::table::Table;
use openecraft_core::rules::{self, Check, Condition, Level, LimitOverrides, Op, RuleSet, Scope};
use openecraft_core::safety::{self, Category, Pl, SafetyFunction, Subsystem};
use openecraft_core::shortcircuit::Source;
use egui::{Color32, RichText};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Supply,
    ShortCircuit,
    Loads,
    Safety,
    Rules,
}

#[derive(Default)]
pub struct ElectricalUi {
    pub open: bool,
    pub tab: Tab,
    /// Customer rule set being edited.
    pub rule_set: Option<usize>,
}

/// A report table with a jump button per row that has a target.
pub fn table_grid(ui: &mut egui::Ui, id: &str, t: &Table, jump: &mut Option<(usize, u64)>) {
    if t.rows.is_empty() {
        ui.weak(tr("Nothing to show."));
        return;
    }
    table_rows_with_height(ui, id, t, jump, Some(260.0));
}

/// The header and the rows of [`table_grid`], without a height cap.
pub fn table_rows(ui: &mut egui::Ui, id: &str, t: &Table, jump: &mut Option<(usize, u64)>) {
    table_rows_with_height(ui, id, t, jump, None);
}

fn table_rows_with_height(ui: &mut egui::Ui, id: &str, t: &Table, jump: &mut Option<(usize, u64)>, max_height: Option<f32>) {
    let headers = t.header_texts();
    let mut columns = vec![Column::new("jump", "").fixed(32.0)];
    columns.extend(headers.iter().enumerate().map(|(index, &title)| Column::new(format!("col:{index}"), title)));
    let mut ui_table = UiTable::new(ui, ("table_grid", id), &columns);
    if let Some(height) = max_height {
        ui_table = ui_table.max_height(height);
    }
    if ui_table.fit_all_requested() {
        let sample: Vec<Vec<String>> = (0..columns.len()).map(|column| {
            if column == 0 {
                Vec::new()
            } else {
                t.rows.iter().take(500).filter_map(|row| row.get(column - 1)).map(|cell| cell.replace('\n', " ")).collect()
            }
        }).collect();
        ui_table.fit_all_content(ui, |column| sample[column].iter().map(String::as_str));
    } else if let Some(column) = ui_table.auto_size_column().filter(|&column| column > 0) {
        let cells: Vec<_> = t.rows.iter().filter_map(|row| row.get(column - 1)).map(|cell| cell.replace('\n', " ")).collect();
        ui_table.fit_content(ui, column, cells.iter().map(String::as_str));
    }
    let mut order: Vec<usize> = (0..t.rows.len()).collect();
    if let Some(sort) = ui_table.sort() {
        // The total rows stay at the end.
        let data_rows = t.rows.len().saturating_sub(t.sum_rows);
        order[..data_rows].sort_by(|&left, &right| {
            sort.compare(
                t.rows[left].get(sort.column - 1).map_or("", String::as_str),
                t.rows[right].get(sort.column - 1).map_or("", String::as_str),
            )
        });
    }
    let wrap = ui_table.wrap();
    ui_table.hold_order(ui, &mut order);
    ui_table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
        let font = egui::TextStyle::Body.resolve(ui.style());
        order.iter().map(|&row_index| {
            t.rows[row_index].iter().enumerate().fold(base_height, |max_h, (column, cell)| {
                let Some(&width) = widths.get(column + 1) else { return max_h };
                max_h.max(wrapped_cell_height(ui, cell, &font, width))
            })
        }).collect()
    }, |_, _| {}, |row_ui, mut row| {
        let row_index = order[row.index()];
        let data = &t.rows[row_index];
        let target = t.targets.get(row_index).copied().flatten();
        let menu = row_menu::begin(row_ui, (target, data));
        row.col(|ui| {
            if let Some(tg) = target {
                if icons::button(ui, Icon::SchematicPage, tr("Click to show")).clicked() {
                    *jump = Some(tg);
                }
            }
        });
        for cell in data {
            row.col(|ui| {
                let label = if wrap {
                    egui::Label::new(cell.as_str()).wrap()
                } else {
                    egui::Label::new(cell.replace('\n', " ")).truncate()
                };
                ui.add(label).on_hover_text(cell);
            });
        }
        menu.end_at(row_ui, &[row.response().rect]);
    });
}

pub fn combo<T: PartialEq + Copy>(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, value: &mut T, all: &[T], title: impl Fn(T) -> String) {
    egui::ComboBox::from_id_salt(id).selected_text(title(*value)).show_ui(ui, |ui| {
        for x in all {
            ui.selectable_value(value, *x, title(*x));
        }
    });
}

/// An optional limit: checkbox and value.
pub fn limit_num(ui: &mut egui::Ui, label: &str, v: &mut Option<f32>, default: f32, suffix: &str, speed: f64) {
    let mut on = v.is_some();
    ui.checkbox(&mut on, label);
    match (on, v.as_mut()) {
        (true, Some(x)) => {
            ui.add(egui::DragValue::new(x).speed(speed).range(0.0..=100000.0).clamp_existing_to_range(false).suffix(suffix));
        }
        (true, None) => *v = Some(default),
        (false, _) => {
            *v = None;
            ui.label("");
        }
    }
    ui.end_row();
}

pub fn limit_flag(ui: &mut egui::Ui, label: &str, v: &mut Option<bool>) {
    let mut on = v.unwrap_or(false);
    // Written on a click only: a `Some(false)` of an imported rule set stays as it is while shown.
    if ui.checkbox(&mut on, label).changed() {
        *v = on.then_some(true);
    }
    ui.label("");
    ui.end_row();
}

pub fn condition_edit(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug + Copy, c: &mut Condition, scope: Scope) {
    egui::ComboBox::from_id_salt((id, "field")).selected_text(&c.field).width(110.0).show_ui(ui, |ui| {
        for f in scope.fields() {
            ui.selectable_value(&mut c.field, f.to_string(), *f);
        }
    });
    ui.add(egui::TextEdit::singleline(&mut c.field).desired_width(90.0)).on_hover_text(tr("Field; tech:<name> for tech data of parts, prop:<name> for project properties"));
    combo(ui, (id, "op"), &mut c.op, &Op::ALL, |o| o.title().into());
    if c.op.needs_value() {
        ui.add(openecraft_ui::ui_kit::text_field(ui, &mut c.value, 110.0));
    }
}

/// The rows of the sizing tables and of what only those of the NFPA ask for (`tables`: those in use).
fn sizing_tables(ui: &mut egui::Ui, n: &mut Nfpa, tables: Option<&Tables>) {
    ui.label(tr("Sizing tables"));
    let title = |id: &str| if id.is_empty() { tr("By the standard of the project").to_string() } else { conductors::by_id(id).map_or_else(|| id.to_string(), Tables::title) };
    egui::ComboBox::from_id_salt("el_tables").selected_text(title(&n.tables)).show_ui(ui, |ui| {
        for id in std::iter::once("").chain(conductors::all().iter().map(|t| t.id.as_str())) {
            ui.selectable_value(&mut n.tables, id.to_string(), title(id));
        }
    });
    ui.end_row();
    if tables.is_none_or(Tables::metric) {
        return;
    }
    let ratings = [None, Some(60), Some(75), Some(90)];
    ui.label(tr("Temperature rating of the insulation"));
    combo(ui, "el_insulation_c", &mut n.insulation, &ratings, |t| t.map_or_else(|| tr("not set").into(), |t| format!("{t} °C")));
    ui.end_row();
    ui.label(tr("Temperature rating of the terminals"));
    combo(ui, "el_terminals_c", &mut n.terminals, &ratings, |t| t.map_or_else(|| tr("By the size (NFPA 70, 110.14(C))").into(), |t| format!("{t} °C")));
    ui.end_row();
    ui.label(tr("Current-carrying conductors together"));
    let mut count = n.conductors.unwrap_or(0);
    if ui.add(egui::DragValue::new(&mut count).speed(0.1).range(0..=1000).clamp_existing_to_range(false)).on_hover_text(tr("0 = three for each bunched circuit")).changed() {
        n.conductors = (count > 0).then_some(count);
    }
    ui.end_row();
    ui.label("");
    ui.checkbox(&mut n.free_air, tr("Single conductors in free air")).on_hover_text(tr("NFPA 70, table 310.17; NFPA 79 has no table for it"));
    ui.end_row();
}

pub fn result_color(v: Verdict) -> Color32 {
    match v {
        Verdict::Pass => crate::style::ok(),
        Verdict::Fail => crate::style::error(),
        Verdict::NotVerified => crate::style::warning(),
    }
}

/// What the user did in the pane beside editing values, done after drawing as one undo step each.
/// Items are named by their index.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    AddCoordination,
    RemoveCoordination(usize),
    AddSafety,
    RemoveSafety(usize),
    /// Adds a subsystem to the safety function.
    AddSubsystem(usize),
    /// Removes the subsystem (safety function, subsystem).
    RemoveSubsystem(usize, usize),
    /// Verifies against the rule library (id) or no longer.
    Library(String, bool),
    AddRuleSet,
    RemoveRuleSet(usize),
    /// Verifies against the customer rule set (index) or no longer.
    RuleSetActive(usize, bool),
    /// Adds a check to the rule set.
    AddCheck(usize),
    /// Removes the check (rule set, check).
    RemoveCheck(usize, usize),
    /// Adds a condition to the check (rule set, check).
    AddCondition(usize, usize),
    /// Removes the condition (rule set, check, condition).
    RemoveCondition(usize, usize, usize),
}

/// The op that sets the electrical data of the project, now `before`, to `after`.
pub fn electrical_op(before: Electrical, after: Electrical) -> TypedOp {
    TypedOp::set_field(FieldValue::electrical(before), FieldValue::electrical(after))
}

/// Customer rule sets `sets` in `el`: they replace those of the same name.
pub fn merge_rule_sets(el: &mut Electrical, sets: Vec<RuleSet>) {
    for s in sets {
        match el.rule_sets.iter_mut().find(|r| r.name == s.name) {
            Some(r) => *r = s,
            None => el.rule_sets.push(s),
        }
    }
}

pub fn rule_set_editor(ui: &mut egui::Ui, ri: usize, r: &mut RuleSet, actions: &mut Vec<Action>) {
    egui::Grid::new("rs_head").num_columns(2).show(ui, |ui| {
        ui.label(tr("Name"));
        ui.add(openecraft_ui::ui_kit::text_field(ui, &mut r.name, 240.0));
        ui.end_row();
        ui.label(tr("Source"));
        ui.add(egui::TextEdit::singleline(&mut r.source).hint_text(tr("Customer, plant or standard")).desired_width(240.0));
        ui.end_row();
        ui.label(tr("Description"));
        ui.add(openecraft_ui::ui_kit::text_field(ui, &mut r.description, 400.0));
        ui.end_row();
    });
    ui.collapsing(tr("Limits"), |ui| {
        let l: &mut LimitOverrides = &mut r.limits;
        egui::Grid::new("rs_limits").num_columns(2).show(ui, |ui| {
            limit_num(ui, tr("Voltage drop"), &mut l.voltage_drop, 5.0, " %", 0.1);
            limit_num(ui, tr("Disconnection of final circuits"), &mut l.disconnect_final, 0.4, " s", 0.01);
            limit_num(ui, tr("Disconnection of distribution circuits"), &mut l.disconnect_distribution, 5.0, " s", 0.1);
            limit_num(ui, tr("Smallest cross-section of power circuits"), &mut l.min_cross_section_power, 1.5, " mm²", 0.05);
            limit_num(ui, tr("Smallest cross-section of control circuits"), &mut l.min_cross_section_control, 0.5, " mm²", 0.05);
            limit_num(ui, tr("Load reserve"), &mut l.load_reserve, 20.0, " %", 1.0);
            limit_num(ui, tr("Highest phase unbalance"), &mut l.max_unbalance, 20.0, " %", 1.0);
            limit_flag(ui, tr("Total selectivity"), &mut l.total_selectivity);
            limit_flag(ui, tr("Shielded drive cables"), &mut l.shield_drive_cables);
            limit_flag(ui, tr("Shielded analogue cables"), &mut l.shield_analog_cables);
            limit_flag(ui, tr("Surge protection"), &mut l.surge_protection);
        });
    });
    ui.label(RichText::new(tr("Checks")).strong());
    ui.weak(tr("Every item of the scope that meets the conditions must meet the requirement."));
    for (ci, c) in r.checks.iter_mut().enumerate() {
        let check = row_menu::content(c);
        let menu = row_menu::begin(ui, ("check", &r.name, check));
        ui.group(|ui| {
            ui.horizontal_wrapped(|ui| {
                combo(ui, ("ck_scope", ci), &mut c.scope, &Scope::ALL, |s| s.title().into());
                combo(ui, ("ck_level", ci), &mut c.level, &Level::ALL, |l| l.title().into());
                ui.add(egui::TextEdit::singleline(&mut c.message).hint_text(tr("Message")).desired_width(320.0));
                if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                    actions.push(Action::RemoveCheck(ri, ci));
                }
            });
            let scope = c.scope;
            for (wi, w) in c.when.iter_mut().enumerate() {
                let menu = row_menu::begin(ui, ("condition", check, row_menu::content(w)));
                ui.horizontal(|ui| {
                    ui.label(tr("if"));
                    condition_edit(ui, ("ck_when", ci, wi), w, scope);
                    if icons::button(ui, Icon::Close, tr("Remove")).clicked() {
                        actions.push(Action::RemoveCondition(ri, ci, wi));
                    }
                });
                menu.end(ui);
            }
            ui.horizontal(|ui| {
                ui.label(tr("then"));
                condition_edit(ui, ("ck_req", ci), &mut c.require, scope);
                if icons::text_button(ui, Icon::Plus, tr("Condition")).clicked() {
                    actions.push(Action::AddCondition(ri, ci));
                }
            });
        });
        menu.end(ui);
    }
    if icons::text_button(ui, Icon::Plus, tr("Check")).clicked() {
        actions.push(Action::AddCheck(ri));
    }
}

/// What the pane asks of the editor after drawing.
#[derive(Default)]
pub struct ElectricalOut {
    /// A file of rule sets is to be opened.
    pub import: bool,
    /// The customer rule sets to save as a file.
    pub export: Option<String>,
    /// The report to show.
    pub report: Option<ReportId>,
    /// The page and the object to show.
    pub jump: Option<(usize, u64)>,
}

/// Draws the pane on a copy of the electrical data, then makes what was typed or dragged an open edit and runs the
/// clicks, one undo step each.
pub fn electrical_pane(session: &mut Session, st: &mut ElectricalUi, ui: &mut egui::Ui) -> ElectricalOut {
    let mut out = ElectricalOut::default();
    let mut actions = Vec::new();
    let mut el = session.prj.electrical.clone();
    let tables = conductors::of(&session.prj);
    ui.scope(|ui| {
        openecraft_ui::ui_kit::segmented_tabs(
            ui,
            "electrical_tabs",
            &[
                (Tab::Supply, tr("Supply and conditions")),
                (Tab::ShortCircuit, tr("Short circuit and selectivity")),
                (Tab::Loads, tr("Loads")),
                (Tab::Safety, tr("Functional safety")),
                (Tab::Rules, tr("Rule sets and verification")),
            ],
            &mut st.tab,
        );
        ui.add_space(6.0);
        egui::ScrollArea::vertical().id_salt("electrical_tab").auto_shrink([false, false]).show(ui, |ui| match st.tab {
            Tab::Supply => supply_tab(session, ui, &mut el, tables),
            Tab::ShortCircuit => short_circuit_tab(session, ui, &mut el, &mut out, &mut actions),
            Tab::Loads => loads_tab(session, ui, &mut out),
            Tab::Safety => safety_tab(session, ui, &mut el, &mut out, &mut actions),
            Tab::Rules => rules_tab(session, st, ui, &mut el, &mut out, &mut actions),
        });
    });
    open_electrical(session, el);
    for a in actions {
        electrical_action(session, st, a);
    }
    out
}

/// The electrical data `after` instead of the project's, as an edit that stays open while the
/// user types or drags: one undo step at the commit after the gesture.
pub fn open_electrical(session: &mut Session, after: Electrical) {
    if after != session.prj.electrical {
        // Made from the project's own field: the op fits.
        _ = session.apply_ops(vec![EngineOp::Typed(electrical_op(session.prj.electrical.clone(), after))]);
    }
}

/// Changes the electrical data by `f` as one undo step named `command`, with no command of the
/// plugin: the pane keeps working with the plugin switched off. An edit still open is committed first.
pub fn electrical_step(session: &mut Session, command: &str, f: impl FnOnce(&mut Electrical)) {
    // Made from the project's own field: the op fits.
    _ = session.edit_typed(Origin::Editor, command, |prj| {
        let mut after = prj.electrical.clone();
        f(&mut after);
        Ok(if after == prj.electrical { Vec::new() } else { vec![electrical_op(prj.electrical.clone(), after)] })
    });
}

/// Runs the click `a` as one undo step.
pub fn electrical_action(session: &mut Session, st: &mut ElectricalUi, a: Action) {
    match a {
        Action::AddCoordination => electrical_step(session, "coordination_table", |el| el.coordination.push(Coordination::default())),
        Action::RemoveCoordination(i) => electrical_step(session, "coordination_table", |el| {
            if i < el.coordination.len() {
                el.coordination.remove(i);
            }
        }),
        Action::AddSafety => electrical_step(session, "safety_functions", |el| {
            let n = el.safety.len() + 1;
            let sub = |name: &str| Subsystem { name: name.into(), ..Default::default() };
            el.safety.push(SafetyFunction {
                name: format!("SF{n}"),
                required: Pl::D,
                subsystems: vec![sub(tr("Input")), sub(tr("Logic")), sub(tr("Output"))],
                ..Default::default()
            });
        }),
        Action::RemoveSafety(i) => electrical_step(session, "safety_functions", |el| {
            if i < el.safety.len() {
                el.safety.remove(i);
            }
        }),
        Action::AddSubsystem(fi) => electrical_step(session, "safety_functions", |el| {
            if let Some(f) = el.safety.get_mut(fi) {
                f.subsystems.push(Subsystem { name: tr_fmt!("Subsystem {}", f.subsystems.len() + 1), ..Default::default() });
            }
        }),
        Action::RemoveSubsystem(fi, si) => electrical_step(session, "safety_functions", |el| {
            if let Some(f) = el.safety.get_mut(fi).filter(|f| si < f.subsystems.len()) {
                f.subsystems.remove(si);
            }
        }),
        Action::Library(id, on) => electrical_step(session, "rule_sets", |el| {
            el.standards.retain(|s| *s != id);
            if on {
                el.standards.push(id);
            }
        }),
        Action::AddRuleSet => {
            electrical_step(session, "rule_sets", |el| {
                let name = new_rule_set_name(&el.rule_sets);
                el.rule_sets.push(RuleSet { name, active: true, ..Default::default() });
            });
            st.rule_set = session.prj.electrical.rule_sets.len().checked_sub(1);
        }
        Action::RemoveRuleSet(i) => {
            electrical_step(session, "rule_sets", |el| {
                if i < el.rule_sets.len() {
                    el.rule_sets.remove(i);
                }
            });
            st.rule_set = None;
        }
        Action::RuleSetActive(i, on) => electrical_step(session, "rule_sets", |el| {
            if let Some(r) = el.rule_sets.get_mut(i) {
                r.active = on;
            }
        }),
        Action::AddCheck(ri) => electrical_step(session, "rule_sets", |el| {
            if let Some(r) = el.rule_sets.get_mut(ri) {
                r.checks.push(Check { require: Condition { field: "description".into(), ..Default::default() }, ..Default::default() });
            }
        }),
        Action::RemoveCheck(ri, ci) => electrical_step(session, "rule_sets", |el| {
            if let Some(r) = el.rule_sets.get_mut(ri).filter(|r| ci < r.checks.len()) {
                r.checks.remove(ci);
            }
        }),
        Action::AddCondition(ri, ci) => electrical_step(session, "rule_sets", |el| {
            if let Some(c) = el.rule_sets.get_mut(ri).and_then(|r| r.checks.get_mut(ci)) {
                c.when.push(Condition { field: c.scope.fields()[0].into(), ..Default::default() });
            }
        }),
        Action::RemoveCondition(ri, ci, wi) => electrical_step(session, "rule_sets", |el| {
            if let Some(c) = el.rule_sets.get_mut(ri).and_then(|r| r.checks.get_mut(ci)).filter(|c| wi < c.when.len()) {
                c.when.remove(wi);
            }
        }),
    }
}

fn supply_tab(session: &Session, ui: &mut egui::Ui, el: &mut Electrical, tables: Option<&Tables>) {
    openecraft_ui::ui_kit::card(ui, |ui| {
        openecraft_ui::ui_kit::card_header(ui, tr("Supply"));
        egui::Grid::new("el_supply").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
            let s = &mut el.supply;
            ui.label(tr("Voltage (line to line)"));
            ui.add(egui::DragValue::new(&mut s.voltage).speed(1.0).range(1.0..=1000.0).clamp_existing_to_range(false).suffix(" V"));
            ui.end_row();
            ui.label(tr("Frequency"));
            ui.add(egui::DragValue::new(&mut s.frequency).speed(1.0).range(0.0..=400.0).clamp_existing_to_range(false).suffix(" Hz"));
            ui.end_row();
            ui.label(tr("Earthing system"));
            combo(ui, "el_earthing", &mut s.earthing, &Earthing::ALL, |e| e.title().into());
            ui.end_row();
            if s.earthing == Earthing::It {
                ui.label("");
                ui.checkbox(&mut s.neutral, tr("Distributed neutral")).on_hover_text(tr("The second fault is checked at the line-to-earth voltage"));
                ui.end_row();
            }
            if s.earthing == Earthing::Tt {
                ui.label(tr("Earth resistance RA"));
                ui.add(egui::DragValue::new(&mut s.earth_resistance).speed(0.1).range(0.0..=10000.0).clamp_existing_to_range(false).suffix(" Ω")).on_hover_text(tr("0 = not given"));
                ui.end_row();
            }
            let mut fed = s.transformer.is_some();
            ui.label(tr("Source"));
            ui.horizontal_wrapped(|ui| {
                ui.radio_value(&mut fed, false, tr("Short-circuit currents"));
                ui.radio_value(&mut fed, true, tr("Transformer"));
            });
            ui.end_row();
            if fed != s.transformer.is_some() {
                s.transformer = fed.then(Transformer::default);
            }
            match &mut s.transformer {
                Some(t) => {
                    ui.label(tr("Rated power"));
                    ui.add(egui::DragValue::new(&mut t.power).speed(10.0).range(1.0..=10000.0).clamp_existing_to_range(false).suffix(" kVA"));
                    ui.end_row();
                    ui.label(tr("Short-circuit voltage"));
                    ui.add(egui::DragValue::new(&mut t.uk).speed(0.1).range(0.5..=20.0).clamp_existing_to_range(false).suffix(" %"));
                    ui.end_row();
                    ui.label(tr("Load losses"));
                    ui.add(egui::DragValue::new(&mut t.losses).speed(10.0).range(0.0..=200000.0).clamp_existing_to_range(false).suffix(" W")).on_hover_text(tr("0 = typical value of the rated power"));
                    ui.end_row();
                    ui.label(tr("Short-circuit power of the network"));
                    ui.add(egui::DragValue::new(&mut t.network).speed(10.0).range(0.0..=100000.0).clamp_existing_to_range(false).suffix(" MVA")).on_hover_text(tr("0 = infinite"));
                    ui.end_row();
                }
                None => {
                    ui.label(tr("Highest short-circuit current"));
                    ui.add(egui::DragValue::new(&mut s.ik_max).speed(0.1).range(0.1..=200.0).clamp_existing_to_range(false).suffix(" kA")).on_hover_text(tr("Three-phase short-circuit current at the supply point"));
                    ui.end_row();
                    ui.label(tr("Lowest fault current"));
                    ui.add(egui::DragValue::new(&mut s.ik_min).speed(0.01).range(0.0..=200.0).clamp_existing_to_range(false).suffix(" kA")).on_hover_text(tr("Line to PE at the supply point; 0 = from the highest short-circuit current"));
                    ui.end_row();
                    ui.label(tr("R/X of the supply"));
                    ui.add(egui::DragValue::new(&mut s.rx).speed(0.01).range(0.0..=10.0).clamp_existing_to_range(false));
                    ui.end_row();
                }
            }
            ui.label("");
            ui.checkbox(&mut s.motors, tr("Motors feed the short circuit")).on_hover_text(tr("Asynchronous motors on the mains add to the highest short-circuit current (IEC 60909-0)"));
            ui.end_row();
            ui.label(tr("Rated current of the supply"));
            ui.add(egui::DragValue::new(&mut s.rated_current).speed(1.0).range(0.0..=10000.0).clamp_existing_to_range(false).suffix(" A")).on_hover_text(tr("0 = not limited"));
            ui.end_row();
        });
        let src = Source::of(&el.supply);
        ui.weak(tr_fmt!("At the supply point: Ik3 max {} kA, Ik1 min {} kA", format!("{:.2}", src.ik3 / 1000.0), format!("{:.2}", src.ik1 / 1000.0)));
    });
    ui.add_space(6.0);
    openecraft_ui::ui_kit::card(ui, |ui| {
        openecraft_ui::ui_kit::card_header(ui, tr("Installation conditions of the conductors"));
        egui::Grid::new("el_conditions").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
            let c = &mut el.conditions;
            ui.label(tr("Ambient temperature"));
            ui.add(egui::DragValue::new(&mut c.ambient).speed(1.0).range(-40.0..=85.0).clamp_existing_to_range(false).suffix(" °C"));
            ui.end_row();
            ui.label(tr("Loaded circuits bunched together"));
            ui.add(egui::DragValue::new(&mut c.grouped).speed(0.1).range(1..=50).clamp_existing_to_range(false));
            ui.end_row();
            ui.label(tr("Conductor material"));
            combo(ui, "el_material", &mut c.material, &Material::ALL, |m| m.title().into());
            ui.end_row();
            ui.label(tr("Insulation"));
            combo(ui, "el_insulation", &mut c.insulation, &Insulation::ALL, |m| m.title().into());
            ui.end_row();
            sizing_tables(ui, &mut c.nfpa, tables);
            ui.label(tr("Diversity factor"));
            ui.add(egui::DragValue::new(&mut el.diversity).speed(0.01).range(0.0..=1.0).clamp_existing_to_range(false)).on_hover_text(tr("0 = rated diversity factor of IEC 61439-1, table 101"));
            ui.end_row();
        });
        match tables {
            Some(t) if t.metric() => ui.weak(tr_fmt!("Current-carrying capacity: {} × IEC 60204-1, table 6; above 120 mm² IEC 60364-5-52, tables B.52.4 and B.52.5", format!("{:.2}", el.conditions.factor()))),
            Some(t) => ui.weak(tr_fmt!("Current-carrying capacity: {}. The values were read by software and not checked by a person against the standard.", t.title())),
            None => ui.weak(conductors::Gap::Tables.title()),
        };
    });
    ui.add_space(6.0);
    let l = rules::limits(&session.prj);
    openecraft_ui::ui_kit::card(ui, |ui| {
        openecraft_ui::ui_kit::card_header(ui, tr("Limits in effect"));
        let yes = |b: bool| if b { tr("yes") } else { tr("no") };
        egui::Grid::new("el_limits").num_columns(2).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
            for (label, value) in [
                (tr("Voltage drop"), format!("{} %", l.voltage_drop)),
                (tr("Disconnection of final circuits"), format!("{} s", l.disconnect_final)),
                (tr("Disconnection of distribution circuits"), format!("{} s", l.disconnect_distribution)),
                (tr("Smallest cross-section of power circuits"), format!("{} mm²", l.min_cross_section_power)),
                (tr("Smallest cross-section of control circuits"), format!("{} mm²", l.min_cross_section_control)),
                (tr("Load reserve"), format!("{} %", l.load_reserve)),
                (tr("Highest phase unbalance"), if l.max_unbalance > 0.0 { format!("{} %", l.max_unbalance) } else { "–".into() }),
                (tr("Total selectivity"), yes(l.total_selectivity).into()),
                (tr("Shielded drive cables"), yes(l.shield_drive_cables).into()),
                (tr("Shielded analogue cables"), yes(l.shield_analog_cables).into()),
                (tr("Surge protection"), yes(l.surge_protection).into()),
            ] {
                ui.label(label);
                ui.label(value);
                ui.end_row();
            }
        });
    });
}

fn short_circuit_tab(session: &Session, ui: &mut egui::Ui, el: &mut Electrical, out: &mut ElectricalOut, actions: &mut Vec<Action>) {
    ui.weak(tr("Breaking capacity against the short-circuit current at each protective device of the mains, disconnection at the lowest fault current at the end of its circuit, short-circuit withstand of the cables and selectivity with the device upstream."));
    for (k, id) in [(ReportKind::ShortCircuit, "el_sc"), (ReportKind::Selectivity, "el_sel")] {
        ui.add_space(6.0);
        openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::card_header_with(ui, k.title(), |ui| {
                if icons::text_button(ui, Icon::Report, tr("Report")).clicked() {
                    out.report = Some(k.into());
                }
            });
            if let Some(t) = session.report(k) {
                table_grid(ui, id, &t, &mut out.jump);
            }
        });
    }
    ui.add_space(6.0);
    openecraft_ui::ui_kit::card(ui, |ui| {
        openecraft_ui::ui_kit::card_header_with(ui, tr("Manufacturer's coordination tables"), |ui| {
            if icons::text_button(ui, Icon::Plus, tr("Entry")).clicked() {
                actions.push(Action::AddCoordination);
            }
        });
        ui.weak(tr("Selectivity and back-up protection of device pairs as tested by the manufacturer, by part number. They replace the estimate from the time-current curves."));
        let table = &mut el.coordination;
        if table.is_empty() {
            return;
        }
        let cols = [
            Column::new("upstream", tr("Upstream part")),
            Column::new("downstream", tr("Downstream part")),
            Column::new("selectivity", tr("Selective up to (kA)")),
            Column::new("backup", tr("Back-up up to (kA)")),
            Column::new("actions", "").fixed(32.0),
        ];
        let mut ui_table = UiTable::new(ui, "el_coordination", &cols).max_height(220.0);
        let sels: Vec<String> = table.iter().map(|c| format!("{:.2}", c.selectivity)).collect();
        let backs: Vec<String> = table.iter().map(|c| format!("{:.2}", c.backup)).collect();
        if ui_table.fit_all_requested() {
            ui_table.fit_all_content(ui, |col| -> Vec<&str> {
                match col {
                    0 => table.iter().take(500).map(|c| c.upstream.as_str()).collect(),
                    1 => table.iter().take(500).map(|c| c.downstream.as_str()).collect(),
                    2 => sels.iter().take(500).map(String::as_str).collect(),
                    3 => backs.iter().take(500).map(String::as_str).collect(),
                    _ => Vec::new(),
                }
            });
        } else if let Some(col) = ui_table.auto_size_column() {
            match col {
                0 => ui_table.fit_content(ui, col, table.iter().map(|c| c.upstream.as_str())),
                1 => ui_table.fit_content(ui, col, table.iter().map(|c| c.downstream.as_str())),
                2 => ui_table.fit_content(ui, col, sels.iter().map(String::as_str)),
                3 => ui_table.fit_content(ui, col, backs.iter().map(String::as_str)),
                _ => {}
            }
        }
        let mut order: Vec<usize> = (0..table.len()).collect();
        if let Some(sort) = ui_table.sort() {
            order.sort_by(|&a, &b| {
                let cell = |i: usize| match sort.column {
                    0 => table[i].upstream.as_str(),
                    1 => table[i].downstream.as_str(),
                    2 => sels[i].as_str(),
                    3 => backs[i].as_str(),
                    _ => "",
                };
                sort.compare(cell(a), cell(b))
            });
        }
        ui_table.hold_order(ui, &mut order);
        ui_table.show(ui, order.len(), |_, _| {}, |row_ui, mut row| {
            let i = order[row.index()];
            let c = &mut table[i];
            let menu = row_menu::begin(row_ui, ("coordination", row_menu::content(c)));
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    let w = ui.available_width().max(40.0);
                    ui.add(openecraft_ui::ui_kit::text_field(ui, &mut c.upstream, w));
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    let w = ui.available_width().max(40.0);
                    ui.add(openecraft_ui::ui_kit::text_field(ui, &mut c.downstream, w));
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    ui.add(egui::DragValue::new(&mut c.selectivity).speed(0.1).range(0.0..=200.0).clamp_existing_to_range(false)).on_hover_text(tr("0 = not given"));
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    ui.add(egui::DragValue::new(&mut c.backup).speed(0.1).range(0.0..=200.0).clamp_existing_to_range(false)).on_hover_text(tr("0 = not given"));
                });
            });
            row.col(|ui| {
                if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                    actions.push(Action::RemoveCoordination(i));
                }
            });
            menu.end_at(row_ui, &[row.response().rect]);
        });
    });
}

fn loads_tab(session: &Session, ui: &mut egui::Ui, out: &mut ElectricalOut) {
    ui.weak(tr("Power and current of the loads of the mains (motors, drives, heaters, power supplies, transformers), the load of each protective device, the demand with the diversity factor and the load budget of the power supplies."));
    for (k, id) in [(ReportKind::LoadCalculation, "el_loads"), (ReportKind::PowerSupplyBudget, "el_psu")] {
        ui.add_space(6.0);
        openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::card_header_with(ui, k.title(), |ui| {
                if icons::text_button(ui, Icon::Report, tr("Report")).clicked() {
                    out.report = Some(k.into());
                }
            });
            if let Some(t) = session.report(k) {
                table_grid(ui, id, &t, &mut out.jump);
            }
        });
    }
}

#[allow(clippy::too_many_lines)]
fn safety_tab(session: &Session, ui: &mut egui::Ui, el: &mut Electrical, out: &mut ElectricalOut, actions: &mut Vec<Action>) {
    openecraft_ui::ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if icons::text_button(ui, Icon::Plus, tr("Safety function")).clicked() {
                actions.push(Action::AddSafety);
            }
            if icons::text_button(ui, Icon::Report, tr("Report")).clicked() {
                out.report = Some(ReportKind::SafetyFunctions.into());
            }
        });
        ui.weak(tr("Safety functions of ISO 13849-1: each subsystem (input, logic, output) with the devices of a channel, its category, diagnostic coverage and operations per year. Devices count with PL / PFHd, MTTFd or B10d of their parts."));
    });
    let evaluations: Vec<safety::Evaluation> = session.prj.electrical.safety.iter().map(|f| safety::evaluate(&session.prj, f)).collect();
    for (fi, (f, e)) in el.safety.iter_mut().zip(&evaluations).enumerate() {
        let function = row_menu::content(f);
        let menu = row_menu::begin(ui, ("safety", function));
        ui.add_space(6.0);
        openecraft_ui::ui_kit::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(openecraft_ui::ui_kit::text_field(ui, &mut f.name, 160.0));
                ui.add(egui::TextEdit::singleline(&mut f.description).hint_text(tr("Description")).desired_width(240.0));
                ui.label(tr("Required"));
                combo(ui, ("sf_req", fi), &mut f.required, &Pl::ALL, |p| safety::pl_text(Some(p)));
                ui.label(RichText::new(tr_fmt!("reached: PL {}", e.pl_text())).color(result_color(e.verdict())));
                if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                    actions.push(Action::RemoveSafety(fi));
                }
            });
            let cols = [
                Column::new("subsystem", tr("Subsystem")),
                Column::new("devices", tr("Devices")),
                Column::new("channel2", tr("Second channel")),
                Column::new("identical", tr("Identical")).fixed(64.0),
                Column::new("category", tr("Category")),
                Column::new("dc", tr("DCavg (%)")),
                Column::new("ops", tr("Operations / year")),
                Column::new("mttfd", tr("MTTFd (years)")),
                Column::new("ccf", tr("CCF")).fixed(44.0),
                Column::new("pl", tr("PL")),
                Column::new("actions", "").fixed(32.0),
            ];
            let mut ui_table = UiTable::new(ui, ("sf_subs", fi), &cols).max_height(240.0);
            let sub_count = f.subsystems.len().min(e.subsystems.len());
            let devs1: Vec<String> = f.subsystems.iter().take(sub_count).map(|s| s.devices.iter().map(|t| t.as_str()).collect::<Vec<_>>().join(" ")).collect();
            let devs2: Vec<String> = f.subsystems.iter().take(sub_count).map(|s| s.channel2.iter().map(|t| t.as_str()).collect::<Vec<_>>().join(" ")).collect();
            let cats: Vec<&str> = f.subsystems.iter().take(sub_count).map(|s| s.category.map_or("–", Category::title)).collect();
            let dcs: Vec<String> = f.subsystems.iter().take(sub_count).map(|s| format!("{:.0}", s.dc)).collect();
            let ops_v: Vec<String> = f.subsystems.iter().take(sub_count).map(|s| format!("{:.0}", s.operations)).collect();
            let mttfds: Vec<String> = f.subsystems.iter().take(sub_count).map(|s| format!("{:.0}", s.mttfd)).collect();
            let pls: Vec<String> = e.subsystems.iter().take(sub_count).map(|r| r.mttfd.map(|m| format!("{} · MTTFd {m:.0}", r.pl_text())).unwrap_or_else(|| r.pl_text())).collect();
            if ui_table.fit_all_requested() {
                ui_table.fit_all_content(ui, |col| -> Vec<&str> {
                    match col {
                        0 => f.subsystems.iter().take(sub_count).take(500).map(|s| s.name.as_str()).collect(),
                        1 => devs1.iter().take(500).map(String::as_str).collect(),
                        2 => devs2.iter().take(500).map(String::as_str).collect(),
                        4 => cats.iter().take(500).copied().collect(),
                        5 => dcs.iter().take(500).map(String::as_str).collect(),
                        6 => ops_v.iter().take(500).map(String::as_str).collect(),
                        7 => mttfds.iter().take(500).map(String::as_str).collect(),
                        9 => pls.iter().take(500).map(String::as_str).collect(),
                        _ => Vec::new(),
                    }
                });
            } else if let Some(col) = ui_table.auto_size_column() {
                match col {
                    0 => ui_table.fit_content(ui, col, f.subsystems.iter().take(sub_count).map(|s| s.name.as_str())),
                    1 => ui_table.fit_content(ui, col, devs1.iter().map(String::as_str)),
                    2 => ui_table.fit_content(ui, col, devs2.iter().map(String::as_str)),
                    4 => ui_table.fit_content(ui, col, cats.iter().copied()),
                    5 => ui_table.fit_content(ui, col, dcs.iter().map(String::as_str)),
                    6 => ui_table.fit_content(ui, col, ops_v.iter().map(String::as_str)),
                    7 => ui_table.fit_content(ui, col, mttfds.iter().map(String::as_str)),
                    9 => ui_table.fit_content(ui, col, pls.iter().map(String::as_str)),
                    _ => {}
                }
            }
            let mut order: Vec<usize> = (0..sub_count).collect();
            if let Some(sort) = ui_table.sort() {
                order.sort_by(|&a, &b| {
                    let cell = |i: usize| match sort.column {
                        0 => f.subsystems[i].name.as_str(),
                        1 => devs1[i].as_str(),
                        2 => devs2[i].as_str(),
                        4 => cats[i],
                        5 => dcs[i].as_str(),
                        6 => ops_v[i].as_str(),
                        7 => mttfds[i].as_str(),
                        9 => pls[i].as_str(),
                        _ => "",
                    };
                    sort.compare(cell(a), cell(b))
                });
            }
            ui_table.hold_order(ui, &mut order);
            ui_table.show(ui, order.len(), |_, _| {}, |row_ui, mut row| {
                let si = order[row.index()];
                let s = &mut f.subsystems[si];
                let r = &e.subsystems[si];
                let menu = row_menu::begin(row_ui, ("subsystem", function, row_menu::content(s)));
                row.col(|ui| {
                    ui.push_id(si, |ui| {
                        let w = ui.available_width().max(40.0);
                        ui.add(egui::TextEdit::singleline(&mut s.name).desired_width(w));
                    });
                });
                for (k, list, hint, tip) in [(0, &mut s.devices, "-S1 -K1", tr("Devices of a channel")), (1, &mut s.channel2, "-K2", tr("Devices of the second channel"))] {
                    row.col(|ui| {
                        let shown = list.iter().map(|t| t.as_str()).collect::<Vec<_>>().join(" ");
                        let w = ui.available_width().max(40.0);
                        let (resp, typed) = typed_text(ui, ("sf_devices", fi, si, k), &shown, |t| parse_tags(t).join(" "), hint, w);
                        resp.on_hover_text(tip);
                        if let Some(text) = typed {
                            openecraft_core::model::device_ref::set_texts(list, parse_tags(&text));
                        }
                    });
                }
                row.col(|ui| {
                    ui.push_id(si, |ui| {
                        // Said of a channel of its own there is nothing to state.
                        ui.add_enabled(s.channel2.is_empty() || s.identical, egui::Checkbox::without_text(&mut s.identical)).on_hover_text(tr("The second channel is identical to the first: its devices are installed twice"));
                    });
                });
                row.col(|ui| {
                    combo(ui, ("sf_cat", fi, si), &mut s.category, &[None, Some(Category::B), Some(Category::One), Some(Category::Two), Some(Category::Three), Some(Category::Four)], |c| c.map_or("–", Category::title).into());
                });
                row.col(|ui| {
                    ui.push_id(si, |ui| {
                        ui.add(egui::DragValue::new(&mut s.dc).speed(1.0).range(0.0..=100.0).clamp_existing_to_range(false)).on_hover_text(tr_fmt!("0 = from the DC of the devices ({} %)", format!("{:.0}", r.dc)));
                    });
                });
                row.col(|ui| {
                    ui.push_id(si, |ui| {
                        ui.add(egui::DragValue::new(&mut s.operations).speed(100.0).range(0.0..=1e8).clamp_existing_to_range(false));
                    });
                });
                row.col(|ui| {
                    ui.push_id(si, |ui| {
                        ui.add(egui::DragValue::new(&mut s.mttfd).speed(1.0).range(0.0..=2500.0).clamp_existing_to_range(false)).on_hover_text(tr("0 = from the devices"));
                    });
                });
                row.col(|ui| {
                    ui.push_id(si, |ui| {
                        ui.checkbox(&mut s.ccf, "").on_hover_text(tr("Measures against common cause failure (at least 65 points)"));
                    });
                });
                row.col(|ui| {
                    let label = ui.add(egui::Label::new(RichText::new(&pls[si]).color(result_color(r.verdict()))).truncate());
                    let hints: Vec<String> = r.problems.iter().chain(&r.missing).chain(&r.notes).map(|t| t.text()).collect();
                    if !hints.is_empty() {
                        label.on_hover_text(hints.join("\n"));
                    } else {
                        label.on_hover_text(&pls[si]);
                    }
                });
                row.col(|ui| {
                    if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                        actions.push(Action::RemoveSubsystem(fi, si));
                    }
                });
                menu.end_at(row_ui, &[row.response().rect]);
            });
            if icons::text_button(ui, Icon::Plus, tr("Subsystem")).clicked() {
                actions.push(Action::AddSubsystem(fi));
            }
        });
        menu.end(ui);
    }
}

fn rules_tab(session: &Session, st: &mut ElectricalUi, ui: &mut egui::Ui, el: &mut Electrical, out: &mut ElectricalOut, actions: &mut Vec<Action>) {
    openecraft_ui::ui_kit::card(ui, |ui| {
        openecraft_ui::ui_kit::card_header(ui, tr("Rule libraries"));
        for lib in rules::library() {
            let mut on = el.standards.contains(&lib.id);
            ui.horizontal_wrapped(|ui| {
                if ui.checkbox(&mut on, RichText::new(&lib.name).strong()).changed() {
                    actions.push(Action::Library(lib.id.clone(), on));
                }
                ui.label(&lib.description);
                ui.weak(&lib.source);
            });
        }
    });
    ui.add_space(6.0);
    openecraft_ui::ui_kit::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            openecraft_ui::ui_kit::card_header(ui, tr("Customer rule sets"));
            if icons::text_button(ui, Icon::Plus, tr("Rule set")).clicked() {
                actions.push(Action::AddRuleSet);
            }
            if icons::text_button(ui, Icon::FolderOpen, tr("Import…")).clicked() {
                out.import = true;
            }
            if ui.add_enabled_ui(!session.prj.electrical.rule_sets.is_empty(), |ui| icons::text_button(ui, Icon::Save, tr("Export…"))).inner.clicked() {
                out.export = Some(rules::export(&session.prj.electrical.rule_sets));
            }
        });
        for (i, r) in el.rule_sets.iter().enumerate() {
            let menu = row_menu::begin(ui, ("rule set", row_menu::content(r)));
            ui.horizontal_wrapped(|ui| {
                let mut on = r.active;
                if ui.checkbox(&mut on, "").on_hover_text(tr("Verify the project against it")).changed() {
                    actions.push(Action::RuleSetActive(i, on));
                }
                let selected = st.rule_set == Some(i);
                if ui.selectable_label(selected, if r.name.is_empty() { "?" } else { r.name.as_str() }).clicked() {
                    st.rule_set = if selected { None } else { Some(i) };
                }
                ui.weak(tr_fmt!("{} checks", r.checks.len()));
                ui.weak(&r.source);
                if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                    actions.push(Action::RemoveRuleSet(i));
                }
            });
            menu.end(ui);
        }
        if let Some((ri, r)) = st.rule_set.and_then(|i| Some((i, el.rule_sets.get_mut(i)?))) {
            openecraft_ui::ui_kit::hairline(ui);
            rule_set_editor(ui, ri, r, actions);
        }
    });
    ui.add_space(6.0);
    openecraft_ui::ui_kit::card(ui, |ui| {
        openecraft_ui::ui_kit::card_header_with(ui, ReportKind::Verification.title(), |ui| {
            if icons::text_button(ui, Icon::Report, tr("Report")).clicked() {
                out.report = Some(ReportKind::Verification.into());
            }
        });
        if let Some(t) = session.report(ReportKind::Verification) {
            table_grid(ui, "el_verify", &t, &mut out.jump);
        }
    });
}

/// The name of a new rule set: the first `Rule set {n}` none of `sets` has, as the name is the key
/// of its library file (a repeated name keeps the rule sets in their record).
fn new_rule_set_name(sets: &[RuleSet]) -> String {
    (1..).map(|n| tr_fmt!("Rule set {}", n)).find(|name| !sets.iter().any(|r| &r.name == name)).unwrap_or_default()
}
