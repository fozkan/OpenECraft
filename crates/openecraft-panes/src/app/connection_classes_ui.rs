//! Connection classes window: classes with wire colour, cross-section and wire type that
//! wires refer to by name (Control 24 V, Safety …), the number of wires of each. Wires of a
//! class take its values unless set on the wire; the class never joins their nets.

use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu;
use openecraft_ui::table::{Column, Table};
use openecraft_i18n::{tr, tr_fmt};
use crate::session::Session;
use super::{edit_copy, keep_refusal, show_refusal, stale_list};
use super::potentials_ui::color_field;
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::model::released::{self, Refusal};
use openecraft_core::model::Project;
use openecraft_core::potentials::{ConnectionClass, Palette};
use std::collections::HashMap;

/// Where the pane keeps the reason of a refused click.
pub const ERROR_KEY: &str = "connection_classes_error";

/// A click of the pane that changes the list or the wires: one undo step each.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// A new class, named after the number of the classes.
    Add,
    /// Renames the class of the row (and its wires) from the first name to the second; refused when the row holds
    /// another name now or the new name is empty or taken.
    Rename(usize, String, String),
    /// Removes the class of the row; its wires and connection definition points lose it. Refused when the row holds
    /// another name now.
    Remove(usize, String),
}

/// A step refused because it would change released pages: the editor offers the next revision for it.
pub struct Asked {
    pub refusal: Refusal,
    pub step: Step,
}

/// Draws the pane. The fields besides the name edit a copy that becomes an edit of the session while it is typed (one
/// undo step when the typing ends); a name is taken when its field is left (Escape keeps the old one), with the wires of
/// the class, as a step of its own like the clicks that change the list. A refused one shows its reason on top of the
/// pane; one refused for released pages is given back to be asked about.
pub fn connection_classes_pane(session: &mut Session, ui: &mut egui::Ui) -> Option<Asked> {
    show_refusal(ui, ERROR_KEY);
    let mut wires: HashMap<&str, usize> = HashMap::new();
    for w in session.prj.pages.iter().flat_map(|pg| &pg.wires).filter(|w| !w.class.is_empty()) {
        *wires.entry(w.class.as_str()).or_default() += 1;
    }
    let mut steps = Vec::new();
    let mut classes = session.prj.connection_classes.clone();
    let own = session.prj.wire_defaults.colors.clone();
    let palette = Palette::new(&own);
    openecraft_ui::ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if icons::text_button(ui, Icon::Plus, tr("New connection class")).clicked() {
                steps.push(Step::Add);
            }
            ui.weak(tr("Wires of a class take its colour, cross-section and wire type unless set on the wire or its connection definition point; the class never connects them."));
        });
    });
    if classes.is_empty() {
        ui.weak(tr("(no entries)"));
    } else {
        let cols = [
            Column::new("class", tr("Class")),
            Column::new("color", tr("Colour")),
            Column::new("cross_section", tr("Cross-section")),
            Column::new("wire_type", tr("Wire type")),
            Column::new("description", tr("Description")),
            Column::new("wires", tr("Wires")),
            Column::new("actions", "").fixed(32.0),
        ];
        let mut table = Table::new(ui, "connection_classes", &cols);
        let wire_counts: Vec<String> = classes.iter().map(|c| wires.get(c.name.as_str()).copied().unwrap_or(0).to_string()).collect();
        if table.fit_all_requested() {
            table.fit_all_content(ui, |col| -> Vec<&str> {
                match col {
                    0 => classes.iter().take(500).map(|c| c.name.as_str()).collect(),
                    1 => classes.iter().take(500).map(|c| c.color.as_str()).collect(),
                    2 => classes.iter().take(500).map(|c| c.cross_section.as_str()).collect(),
                    3 => classes.iter().take(500).map(|c| c.wire_type.as_str()).collect(),
                    4 => classes.iter().take(500).map(|c| c.description.as_str()).collect(),
                    5 => wire_counts.iter().take(500).map(String::as_str).collect(),
                    _ => Vec::new(),
                }
            });
        } else if let Some(col) = table.auto_size_column() {
            match col {
                0 => table.fit_content(ui, col, classes.iter().map(|c| c.name.as_str())),
                1 => table.fit_content(ui, col, classes.iter().map(|c| c.color.as_str())),
                2 => table.fit_content(ui, col, classes.iter().map(|c| c.cross_section.as_str())),
                3 => table.fit_content(ui, col, classes.iter().map(|c| c.wire_type.as_str())),
                4 => table.fit_content(ui, col, classes.iter().map(|c| c.description.as_str())),
                5 => table.fit_content(ui, col, wire_counts.iter().map(String::as_str)),
                _ => {}
            }
        }
        let mut order: Vec<usize> = (0..classes.len()).collect();
        if let Some(sort) = table.sort() {
            order.sort_by(|&a, &b| {
                let cell = |i: usize| match sort.column {
                    0 => classes[i].name.as_str(),
                    1 => classes[i].color.as_str(),
                    2 => classes[i].cross_section.as_str(),
                    3 => classes[i].wire_type.as_str(),
                    4 => classes[i].description.as_str(),
                    5 => wire_counts[i].as_str(),
                    _ => "",
                };
                sort.compare(cell(a), cell(b))
            });
        }
        table.hold_order(ui, &mut order);
        table.show(ui, order.len(), |_, _| {}, |row_ui, mut row| {
            let i = order[row.index()];
            let c = &mut classes[i];
            let menu = row_menu::begin(row_ui, row_menu::content(c));
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    if let Some(step) = name_field(ui, i, &c.name) {
                        steps.push(step);
                    }
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        let w = (ui.available_width() - 12.0 - ui.spacing().interact_size.y - 2.0 * ui.spacing().item_spacing.x).max(32.0);
                        color_field(ui, palette, &mut c.color, "", "", w);
                    });
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    let w = ui.available_width().max(40.0);
                    ui.add(egui::TextEdit::singleline(&mut c.cross_section).hint_text(tr("e.g. 1.5 mm²")).desired_width(w));
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    let w = ui.available_width().max(40.0);
                    ui.add(egui::TextEdit::singleline(&mut c.wire_type).hint_text(tr("e.g. H07V-K")).desired_width(w));
                });
            });
            row.col(|ui| {
                ui.push_id(i, |ui| {
                    let w = ui.available_width().max(40.0);
                    ui.add(openecraft_ui::ui_kit::text_field(ui, &mut c.description, w));
                });
            });
            row.col(|ui| {
                ui.label(&wire_counts[i]);
            });
            row.col(|ui| {
                if icons::button(ui, Icon::Delete, tr("Delete")).on_hover_text(tr("Its wires take their values from the potential or the project default again")).clicked() {
                    steps.push(Step::Remove(i, c.name.clone()));
                }
            });
            menu.end_at(row_ui, &[row.response().rect]);
        });
    }
    let writes = session.prj.writes();
    let mut error = open_classes(session, classes).err();
    let acted = !steps.is_empty() || session.prj.writes() != writes;
    let mut asked = None;
    for step in steps {
        if let Err(e) = classes_step(session, step.clone()) {
            if let Some(refusal) = released::take(&e) {
                asked = Some(Asked { refusal, step });
            }
            error = Some(e);
        }
    }
    keep_refusal(ui.ctx(), ERROR_KEY, error, acted);
    asked
}

/// The name field of the class `name` in row `i`: typed into a text of its own, kept by the class's name so that it
/// stays with the class when the rows change; the rename when the field is left ([`rename_step`]).
fn name_field(ui: &mut egui::Ui, i: usize, name: &str) -> Option<Step> {
    let id = ui.scope_id().with(("connection_class_name", name));
    let typed = ui.data(|d| d.get_temp::<String>(id));
    let pending = typed.is_some();
    let mut text = typed.unwrap_or_else(|| name.to_string());
    let w = ui.available_width().max(40.0);
    let r = ui.add(openecraft_ui::ui_kit::text_field(ui, &mut text, w));
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text.clone()));
    } else {
        ui.data_mut(|d| d.remove_temp::<String>(id));
    }
    let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
    // Left, or scrolled out of the table while it was typed.
    rename_step(i, name, &text, r.lost_focus() || (pending && !r.has_focus()), escaped)
}

/// The step of a name field of the class `name` in row `i` holding `text`: a rename when the field was `left` with
/// another name, nothing when it was left with Escape (the old name stays).
pub fn rename_step(i: usize, name: &str, text: &str, left: bool, escaped: bool) -> Option<Step> {
    (left && !escaped && text.trim() != name).then(|| Step::Rename(i, name.to_string(), text.trim().to_string()))
}

/// The classes `after` instead of the project's, the names left as they are, as an edit that stays open while the
/// user types: one undo step at the commit after the gesture.
pub fn open_classes(session: &mut Session, mut after: Vec<ConnectionClass>) -> Result<(), String> {
    let prj = &session.prj;
    for (a, b) in after.iter_mut().zip(&prj.connection_classes) {
        a.name.clone_from(&b.name);
    }
    if after == prj.connection_classes {
        return Ok(());
    }
    let op = TypedOp::set_field(FieldValue::connection_classes(prj.connection_classes.clone()), FieldValue::connection_classes(after));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}

/// Runs the click `step` as one undo step (an edit still open is committed first); a refused one changes nothing.
pub fn classes_step(session: &mut Session, step: Step) -> Result<(), String> {
    edit_copy(session, "edit_connection_classes", |prj| apply_step(prj, &step))
}

/// Makes the change of `step` in `prj`: refused when the row holds another class now, a new name is empty or taken, or
/// the wires of the class lie on released pages.
pub fn apply_step(prj: &mut Project, step: &Step) -> Result<(), String> {
    let row = |prj: &Project, i: usize, name: &str| match prj.connection_classes.get(i) {
        Some(c) if c.name == name => Ok(()),
        _ => Err(stale_list().to_string()),
    };
    match step {
        Step::Add => {
            let mut n = prj.connection_classes.len() + 1;
            while prj.connection_class(&tr_fmt!("Class {}", n)).is_some() {
                n += 1;
            }
            prj.connection_classes.push(ConnectionClass { name: tr_fmt!("Class {}", n), ..Default::default() });
        }
        Step::Rename(i, name, new) => {
            row(prj, *i, name)?;
            if new.is_empty() {
                return Err(tr("A connection class needs a name").to_string());
            }
            if prj.connection_class(new).is_some() {
                return Err(tr_fmt!("Connection class {} already exists", new));
            }
            prj.move_class_references(name, new)?;
            prj.connection_classes[*i].name.clone_from(new);
        }
        Step::Remove(i, name) => {
            row(prj, *i, name)?;
            prj.move_class_references(name, "")?;
            prj.connection_classes.remove(*i);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
