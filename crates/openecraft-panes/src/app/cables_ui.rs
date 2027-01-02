//! Cables window (cable list with type, cores, part and usage) and the wire
//! numbering window.

use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_ui::table::{Column, Table};
use openecraft_i18n::{tr, tr_fmt};
use super::edit_copy;
use super::remote_ui::kept;
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::collab::ReadOnly;
use openecraft_core::engine::{self, FieldValue, Op, TypedOp};
use openecraft_core::model::*;
use openecraft_core::{cable_voltage, ops, parts::{self, PartsDb}, structure, wirenum};
use std::sync::Arc;

/// Example format of the wire numbering (a format, not a text to translate).
pub const FORMAT_HINT: &str = "{page}.{column}.{n}";

/// A field that keeps what is typed until it is left or Enter is pressed: then the text, if it is another one than
/// `now`. Escape takes it back.
fn typed(ui: &mut egui::Ui, key: egui::Id, now: &str, edit: impl FnOnce(&mut egui::Ui, &mut String) -> egui::Response) -> Option<String> {
    let kept = ui.data(|data| data.get_temp::<String>(key));
    let was_typed = kept.is_some();
    let mut text = kept.unwrap_or_else(|| now.to_string());
    let response = edit(ui, &mut text);
    let pressed = |key| ui.input(|input| input.key_pressed(key));
    if (response.has_focus() || response.lost_focus()) && pressed(egui::Key::Escape) {
        ui.data_mut(|data| data.remove_temp::<String>(key));
        response.surrender_focus();
        return None;
    }
    let entered = response.lost_focus() || response.has_focus() && pressed(egui::Key::Enter);
    if response.has_focus() && !entered {
        ui.data_mut(|data| data.insert_temp(key, text));
        return None;
    }
    // Typed, and the focus lost unseen: the row was scrolled out of the table.
    if entered || was_typed {
        ui.data_mut(|data| data.remove_temp::<String>(key));
        response.surrender_focus();
        return (text.trim() != now).then(|| text.trim().to_string());
    }
    None
}

/// The rated voltage entered at the cable; without one that of its part shows faintly.
fn rated_voltage(ui: &mut egui::Ui, c: &mut Cable, ratings: &cable_voltage::Ratings) {
    let mut text = c.values.get(cable_voltage::PROPERTY).cloned().unwrap_or_default();
    let of_part = if text.is_empty() { ratings.of(c).0.to_string() } else { String::new() };
    let field = egui::TextEdit::singleline(&mut text).hint_text(of_part);
    if ui.add(field.desired_width(ui.available_width().max(40.0))).on_hover_text(tr("Rated voltage of the cable where it is not that of its part, e.g. 300/500 V; empty: that of the part")).changed() {
        if text.trim().is_empty() {
            c.values.remove(cable_voltage::PROPERTY);
        } else {
            c.values.insert(cable_voltage::PROPERTY.into(), text);
        }
    }
}

pub fn cable_tag_input(ui: &mut egui::Ui, cable: &Cable) -> Option<String> {
    let key = ui.make_persistent_id(("cable_tag", cable.id, cable.tag.as_str()));
    typed(ui, key, &cable.tag, |ui, text| {
        let size = [ui.available_width().max(60.0), ui.spacing().interact_size.y];
        ui.add_sized(size, egui::TextEdit::singleline(text).id(key).font(egui::TextStyle::Monospace)).on_hover_text(tr("Cable tag, e.g. -W20"))
    })
}

/// The cores of the cable, as designations or a notation such as 4G1.5 (`cabledef::core_notation`), in a field of `width`.
pub fn cable_cores_input(ui: &mut egui::Ui, cable: &Cable, width: f32) -> Option<String> {
    let key = ui.make_persistent_id(("cable_cores", cable.id, cable.tag.as_str()));
    typed(ui, key, &cable.cores, |ui, text| {
        ui.add(egui::TextEdit::singleline(text).id(key).desired_width(width))
            .on_hover_text(tr("Core designations separated by blanks"))
            .on_hover_text(tr("Or cores and cross-section: 4x1.5, 4G1.5 (with a protective conductor), 2x2x0.5 (pairs)"))
    })
}

/// The name of the shield drawn at the line `def`, given when it was typed; `on`: its command is there.
pub fn shield_name_input(ui: &mut egui::Ui, def: &CableDef, on: bool) -> Option<String> {
    let key = ui.make_persistent_id(("shield_name", def.id));
    typed(ui, key, &def.shield_name, |ui, text| {
        ui.add_enabled(on, egui::TextEdit::singleline(text).id(key).hint_text(tr("Name of the shield")))
            .on_hover_text(tr("Lines of the cable with the same name show the same shield, on other pages too. It covers the cores these lines cross."))
            .on_disabled_hover_text(tr("The plugin of this command is switched off"))
    })
}

/// What the pane asks of the app after drawing.
#[derive(Default)]
pub struct CablesOut {
    /// Reason a cable could not be renamed.
    pub errors: Vec<String>,
    /// Show the cable overview report.
    pub overview: bool,
}

/// A click of the pane: one undo step each.
pub enum Step {
    /// A new cable in the structure given.
    Add(String),
    /// Removes the cable of the row and the id.
    Remove(usize, u64),
    /// Gives the cable of the id the tag.
    Rename(u64, String),
    /// Gives the cable of the row and the id the cores typed.
    Cores(usize, u64, String),
    /// Gives the cable of the row and the id the part (and its type, cores and cross-section).
    Pick(usize, u64, Box<Part>),
}

/// The menu "…" beside a part number with the cable parts of the project and of `parts_db`; the one chosen.
/// `no_new`: why no part may be added to the project.
pub fn part_menu(ui: &mut egui::Ui, prj: &Project, parts_db: &PartsDb, no_new: Option<&str>) -> Option<Box<Part>> {
    let mut chosen = None;
    ui.menu_button("…", |ui| {
        let choices = parts::group_choices(&prj.parts, Some(parts_db), "Cables");
        for p in &choices {
            // A part the project does not have yet comes into its parts.
            let new = no_new.filter(|_| !prj.parts.iter().any(|x| x.number == p.number));
            if ui.add_enabled(new.is_none(), egui::Button::new(format!("{}  {}", p.number, p.description))).on_disabled_hover_text(new.unwrap_or_default()).clicked() {
                chosen = Some(Box::new(Part::clone(p)));
            }
        }
        if choices.is_empty() {
            ui.weak(tr("No parts of the product group Cables in the parts database."));
        }
    });
    chosen
}

/// Draws the pane; `parts_db` offers the cable parts. `sections`: what working sections keep off the project, shown read only.
#[allow(clippy::too_many_lines)]
pub fn cables_pane(session: &mut Session, parts_db: &PartsDb, sections: &[Arc<ReadOnly>], ui: &mut egui::Ui) -> CablesOut {
    let mut out = CablesOut::default();
    let mut steps = Vec::new();
    let mut used: std::collections::HashMap<String, std::collections::BTreeSet<String>> = Default::default();
    // The cable and core of a wire as its connection reads them from the core rows.
    let cores = openecraft_core::netlist::wire_cores(&session.analysis.connections);
    let wires = session.prj.pages.iter().enumerate().flat_map(|(pi, pg)| pg.wires.iter().map(move |w| ((pi, w.id), w)));
    for (cable, core) in wires.map(|(at, w)| cores.get(&at).copied().unwrap_or((&w.cable, &w.core))).filter(|(cable, _)| !cable.is_empty()) {
        used.entry(cable.to_string()).or_default().insert(core.to_string());
    }
    let mut bus_links: std::collections::HashMap<String, usize> = Default::default();
    for l in session.prj.plc.connections.iter().filter(|l| !l.cable.is_empty()) {
        *bus_links.entry(l.cable.to_string()).or_default() += 1;
    }
    let structure = structure::page_structure(&session.prj.pages[session.page]);
    let mut cables = session.prj.cables.clone();
    ui.scope(|ui| {
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if icons::text_button(ui, Icon::Plus, tr("New cable")).on_hover_text(tr("In the structure of the current page")).clicked() {
                    steps.push(Step::Add(structure.clone()));
                }
                if icons::text_button(ui, Icon::Report, tr("Cable overview")).clicked() {
                    out.overview = true;
                }
                ui.weak(tr("Assign wires: select them in the schematic › Assign to cable."));
            });
        });
        let prj = &session.prj;
        if cables.is_empty() {
            ui.weak(tr("No cables defined."));
        } else {
            let cols = [
                Column::new("cable", tr("Cable")),
                Column::new("type", tr("Type")),
                Column::new("bus", tr("Bus")),
                Column::new("cores", tr("Cores")),
                Column::new("cross_section", tr("Cross-section")),
                Column::new("rated_voltage", tr("Rated voltage")),
                Column::new("length", tr("Length")),
                Column::new("part", tr("Part")),
                Column::new("description", tr("Description")),
                Column::new("used", tr("Used")),
                Column::new("actions", "").fixed(32.0),
            ];
            let mut table = Table::new(ui, "cables", &cols);
            let ratings = cable_voltage::Ratings::new(prj);
            let unit = prj.wire_settings.cable_length_unit;
            let suffix = format!(" {}", unit.key());
            let lengths: Vec<String> = cables.iter().map(|c| format!("{}{suffix}", unit.from_metres(c.length))).collect();
            let used_texts: Vec<String> = cables.iter().map(|c| {
                let links = bus_links.get(&c.tag).copied().unwrap_or(0);
                if links > 0 {
                    tr_fmt!("{} bus connections", links)
                } else {
                    let n = used.get(&c.tag).map(|s| s.len()).unwrap_or(0);
                    format!("{n}/{}", c.core_list().len())
                }
            }).collect();
            if table.fit_all_requested() {
                table.fit_all_content(ui, |col| -> Vec<&str> {
                    match col {
                        0 => cables.iter().take(500).map(|c| c.tag.as_str()).collect(),
                        1 => cables.iter().take(500).map(|c| c.cable_type.as_str()).collect(),
                        2 => cables.iter().take(500).map(|c| c.bus.map_or("–", |b| b.title())).collect(),
                        3 => cables.iter().take(500).map(|c| c.cores.as_str()).collect(),
                        4 => cables.iter().take(500).map(|c| c.cross_section.as_str()).collect(),
                        5 => cables.iter().take(500).map(|c| ratings.of(c).0).collect(),
                        6 => lengths.iter().take(500).map(String::as_str).collect(),
                        7 => cables.iter().take(500).map(|c| c.part.as_str()).collect(),
                        8 => cables.iter().take(500).map(|c| c.description.as_str()).collect(),
                        9 => used_texts.iter().take(500).map(String::as_str).collect(),
                        _ => Vec::new(),
                    }
                });
            } else if let Some(col) = table.auto_size_column() {
                match col {
                    0 => table.fit_content(ui, col, cables.iter().map(|c| c.tag.as_str())),
                    1 => table.fit_content(ui, col, cables.iter().map(|c| c.cable_type.as_str())),
                    2 => table.fit_content(ui, col, cables.iter().map(|c| c.bus.map_or("–", |b| b.title()))),
                    3 => table.fit_content(ui, col, cables.iter().map(|c| c.cores.as_str())),
                    4 => table.fit_content(ui, col, cables.iter().map(|c| c.cross_section.as_str())),
                    5 => table.fit_content(ui, col, cables.iter().map(|c| ratings.of(c).0)),
                    6 => table.fit_content(ui, col, lengths.iter().map(String::as_str)),
                    7 => table.fit_content(ui, col, cables.iter().map(|c| c.part.as_str())),
                    8 => table.fit_content(ui, col, cables.iter().map(|c| c.description.as_str())),
                    9 => table.fit_content(ui, col, used_texts.iter().map(String::as_str)),
                    _ => {}
                }
            }
            let mut order: Vec<usize> = (0..cables.len()).collect();
            if let Some(sort) = table.sort() {
                order.sort_by(|&a, &b| {
                    let cell = |i: usize| match sort.column {
                        0 => cables[i].tag.as_str(),
                        1 => cables[i].cable_type.as_str(),
                        2 => cables[i].bus.map_or("–", |b| b.title()),
                        3 => cables[i].cores.as_str(),
                        4 => cables[i].cross_section.as_str(),
                        5 => ratings.of(&cables[i]).0,
                        6 => lengths[i].trim_end_matches(suffix.as_str()),
                        7 => cables[i].part.as_str(),
                        8 => cables[i].description.as_str(),
                        9 => used_texts[i].as_str(),
                        _ => "",
                    };
                    sort.compare(cell(a), cell(b))
                });
            }
            table.hold_order(ui, &mut order);
            table.show(ui, order.len(), |_, _| {}, |row_ui, mut row| {
                let i = order[row.index()];
                let c = &mut cables[i];
                let menu = row_menu::begin(row_ui, c.id);
                let (locked_row, name, gone) = (kept(sections, |l| l.cable(&c.tag)), kept(sections, |l| l.cable_name(&c.tag)), kept(sections, |l| l.cable_row(&c.tag)));
                row.col(|ui| {
                    ui.horizontal(|ui| {
                        if let Some(why) = locked_row.or(name).or(gone) {
                            ui.label(egui::RichText::new("🔒").color(crate::style::lock())).on_hover_text(why);
                        }
                        if let Some(why) = name {
                            ui.monospace(&c.tag).on_hover_text(why);
                        } else if let Some(tag) = cable_tag_input(ui, c) {
                            steps.push(Step::Rename(c.id, tag));
                        }
                    });
                });
                if let Some(why) = locked_row {
                    for text in [c.cable_type.as_str(), c.bus.map_or("–", |b| b.title()), &c.cores, &c.cross_section, ratings.of(c).0, &lengths[i], &c.part, &c.description] {
                        row.col(|ui| {
                            ui.add(egui::Label::new(text).truncate()).on_hover_text(why);
                        });
                    }
                } else {
                    row.col(|ui| {
                        ui.push_id(c.id, |ui| {
                            let w = ui.available_width().max(40.0);
                            ui.add(egui::TextEdit::singleline(&mut c.cable_type).desired_width(w));
                        });
                    });
                    row.col(|ui| {
                        let w = ui.available_width().max(40.0);
                        egui::ComboBox::from_id_salt(("cablebus", i)).width(w).selected_text(c.bus.map(|b| b.title()).unwrap_or("–")).show_ui(ui, |ui| {
                            ui.selectable_value(&mut c.bus, None, "–").on_hover_text(tr("Ordinary cable"));
                            for b in openecraft_core::plc_hw::BusKind::ALL {
                                ui.selectable_value(&mut c.bus, Some(b), b.title());
                            }
                        });
                    });
                    row.col(|ui| {
                        ui.push_id(c.id, |ui| {
                            let w = ui.available_width().max(40.0);
                            if let Some(text) = cable_cores_input(ui, c, w) {
                                steps.push(Step::Cores(i, c.id, text));
                            }
                        });
                    });
                    row.col(|ui| {
                        ui.push_id(c.id, |ui| {
                            let w = ui.available_width().max(40.0);
                            ui.add(egui::TextEdit::singleline(&mut c.cross_section).desired_width(w));
                        });
                    });
                    row.col(|ui| {
                        ui.push_id(c.id, |ui| rated_voltage(ui, c, &ratings));
                    });
                    row.col(|ui| {
                        ui.push_id(c.id, |ui| {
                            let mut length = unit.from_metres(c.length);
                            if super::forms_ui::drag(ui, &mut length, |d| d.speed(0.5).range(0.0..=100000.0).clamp_existing_to_range(false).suffix(&suffix)).changed() {
                                c.length = unit.to_metres(length);
                            }
                        });
                    });
                    row.col(|ui| {
                        ui.push_id(c.id, |ui| {
                            if let Some(why) = kept(sections, |l| l.cable_part(&c.tag)) {
                                ui.add(egui::Label::new(&c.part).truncate()).on_hover_text(why);
                            } else {
                                ui.horizontal(|ui| {
                                    let w = (ui.available_width() - 28.0).max(40.0);
                                    ui.add(openecraft_ui::ui_kit::text_field(ui, &mut c.part, w));
                                    if let Some(part) = part_menu(ui, prj, parts_db, kept(sections, |l| l.parts())) {
                                        steps.push(Step::Pick(i, c.id, part));
                                    }
                                });
                            }
                        });
                    });
                    row.col(|ui| {
                        ui.push_id(c.id, |ui| {
                            let w = ui.available_width().max(40.0);
                            ui.add(egui::TextEdit::singleline(&mut c.description).desired_width(w));
                        });
                    });
                }
                row.col(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(&used_texts[i]).truncate()).on_hover_text(&used_texts[i]);
                    });
                });
                row.col(|ui| {
                    let delete = ui.add_enabled_ui(gone.is_none(), |ui| icons::button(ui, Icon::Delete, tr("Delete cable (its wires are removed from it)"))).inner;
                    if delete.refused(gone.unwrap_or_default()).clicked() {
                        steps.push(Step::Remove(i, c.id));
                    }
                });
                menu.end_at(row_ui, &[row.response().rect]);
            });
        }
    });
    if let Err(error) = open_cables(session, cables) {
        out.errors.push(error);
    }
    for step in steps {
        if let Err(error) = cables_step(session, parts_db, step) {
            out.errors.push(error);
        }
    }
    out
}

/// The cables `after` (the project's in the same order, edited) instead of the project's, as an edit that stays
/// open while the user types: one undo step at the commit after the gesture. A part typed in moves the function
/// references of the cable's old part along. Rows are paired by place: old files may repeat cable ids.
pub fn open_cables(session: &mut Session, after: Vec<Cable>) -> Result<(), String> {
    let prj: &Project = &session.prj;
    if Cable::same_list(&after, &prj.cables) {
        return Ok(());
    }
    let parts: Vec<(String, String, String)> = prj.cables.iter().zip(&after)
        .filter(|(c, now)| now.part != c.part)
        .map(|(c, now)| (c.tag.clone(), c.part.clone(), now.part.clone()))
        .collect();
    // Made from the project's own fields: the ops fit.
    let ops = if parts.is_empty() {
        vec![TypedOp::set_field(FieldValue::cables(prj.cables.clone()), FieldValue::cables(after))]
    } else {
        let mut next = prj.clone();
        next.cables = after;
        for (tag, old, new) in parts {
            ops::retarget_cable_part_references(&mut next, &tag, &old, &new);
        }
        engine::diff(prj, &next)
    };
    session.apply_ops(ops.into_iter().map(Op::Typed).collect()).map_err(|e| e.to_string())
}

/// Runs the click `step` as one undo step; a rename refused gives the reason and changes nothing.
pub fn cables_step(session: &mut Session, parts_db: &PartsDb, step: Step) -> Result<(), String> {
    // The row clicked, unless the cables changed since: then the cable of the id.
    let row = |prj: &Project, i: usize, id: u64| prj.cables.get(i).is_some_and(|c| c.id == id).then_some(i).or_else(|| prj.cables.iter().position(|c| c.id == id));
    match step {
        Step::Add(structure) => edit_copy(session, "add_cable", |prj| {
            ops::add_cable(prj, &structure);
            Ok(())
        }),
        Step::Remove(i, id) => edit_copy(session, "remove_cable", |prj| {
            if let Some(i) = row(prj, i, id) {
                ops::remove_cable(prj, i);
            }
            Ok(())
        }),
        Step::Rename(id, tag) => edit_copy(session, "rename_cable", |prj| ops::rename_project_cable(prj, id, &tag).map(|_| ())),
        Step::Cores(i, id, text) => edit_copy(session, "set_cable", |prj| match row(prj, i, id) {
            Some(i) => openecraft_core::cabledef::set_cores(prj, i, &text).map(|_| ()),
            None => Ok(()),
        }),
        Step::Pick(i, id, part) => edit_copy(session, "apply_cable_part", |prj| {
            if let Some(i) = row(prj, i, id) {
                ops::apply_project_cable_part(prj, i, &part);
                parts::ensure_in_project(prj, parts_db, &part.number);
            }
            Ok(())
        }),
    }
}

/// The numbering settings `after` instead of the project's, as an edit that stays open while the user types or
/// drags: one undo step at the commit after the gesture.
pub fn open_numbering(session: &mut Session, after: WireNumbering) -> Result<(), String> {
    if after == session.prj.wire_numbering {
        return Ok(());
    }
    // Made from the project's own field: the op fits.
    let op = TypedOp::set_field(FieldValue::wire_numbering(session.prj.wire_numbering.clone()), FieldValue::wire_numbering(after));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}

/// Numbers the wires by the command `renumber_wires` of the wiring plugin, as one undo step after an edit still
/// open: those the filter of the scheme `filter` keeps, all when it is empty. Gives how many connections or wires were numbered.
pub fn number_wires(session: &mut Session, plugins: &Plugins, overwrite: bool, filter: &str) -> Result<usize, String> {
    let answer = super::plugins_ui::run_named(session, plugins, "renumber_wires", serde_json::json!({ "overwrite_fixed": overwrite, "filter": filter }))?;
    Ok(answer["renumbered"].as_u64().unwrap_or(0) as usize)
}

/// Removes the wire numbers (with `include_fixed` those set by hand too) as one undo step. Gives how many wires lost
/// theirs. No command of the plugin removes them: like the settings, a step of the pane.
pub fn remove_numbers(session: &mut Session, include_fixed: bool) -> Result<usize, String> {
    let mut n = 0;
    edit_copy(session, "remove_wire_numbers", |prj| {
        n = wirenum::clear(prj, include_fixed);
        Ok(())
    })?;
    Ok(n)
}
