//! Potentials window: potential definitions with wire colour and cross-section, the
//! default of nets without a defined potential, the wire colour codes of the project,
//! presets. Fields of the wire properties that fall back to these automatic values.

use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu;
use openecraft_ui::table::{Column, Table};
use openecraft_i18n::{tr, tr_fmt};
use crate::session::Session;
use super::remote_ui::{kept, kept_note};
use super::{edit_copy, keep_refusal, show_refusal, stale_list};
use openecraft_core::collab::ReadOnly;
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::potentials::{self, ColorCode, ConnectionClass, Palette, PotentialDef, PotentialKind, Preset};
use egui::Color32;
use std::collections::HashMap;
use std::sync::Arc;

/// Small colour swatch of a colour code, two halves for two colours (nothing for unknown codes).
pub fn swatch(ui: &mut egui::Ui, palette: Palette, code: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    let rgb = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
    let parts = palette.parts(code);
    let Some(&first) = parts.first() else { return };
    ui.painter().rect_filled(rect, 2.0, rgb(first));
    if let Some(&second) = parts.get(1) {
        let half = egui::Rect::from_min_max(rect.center_top(), rect.right_bottom());
        ui.painter().rect_filled(half, 0.0, rgb(second));
    }
    ui.painter().rect_stroke(rect, 2.0, egui::Stroke::new(1.0, ui.visuals().weak_text_color()), egui::StrokeKind::Inside);
}

/// Colour code field with a menu of the codes of IEC 60757 and of the project; `auto` is
/// the colour used while the field is empty.
pub fn color_field(ui: &mut egui::Ui, palette: Palette, value: &mut String, auto: &str, hint: &str, width: f32) {
    swatch(ui, palette, if value.is_empty() { auto } else { value });
    let resp = ui.add(egui::TextEdit::singleline(value).hint_text(hint).desired_width(width));
    if value.is_empty() && !hint.is_empty() {
        resp.on_hover_text(hint);
    }
    let r = icons::button(ui, Icon::ChevronDown, tr("Colour codes"));
    egui::Popup::menu(&r).show(|ui| {
        for (code, name, _) in palette.codes() {
            ui.horizontal(|ui| {
                swatch(ui, palette, &code);
                if ui.button(format!("{code}  {name}")).clicked() {
                    *value = code.clone();
                    ui.close();
                }
            });
        }
    });
}

/// The values of a class as one line: `BU  0.75 mm²  H07V-K`.
pub fn class_values(c: &ConnectionClass) -> String {
    [&c.color, &c.cross_section, &c.wire_type].into_iter().filter(|v| !v.is_empty()).map(String::as_str).collect::<Vec<_>>().join("  ")
}

/// The fields the pane edits.
pub struct Draft {
    pub potentials: Vec<PotentialDef>,
    pub wire_colors: bool,
    pub wire_defaults: potentials::WireDefaults,
}

/// Where the pane keeps the reason of a refused click.
pub const ERROR_KEY: &str = "potentials_error";

/// A click of the pane that changes the list: one undo step each.
pub enum Step {
    /// A new potential, named after the number of the potentials.
    Add,
    /// Removes the potential of the row and the name; refused when the row holds another name now.
    Remove(usize, String),
    /// Replaces the definitions by a preset.
    Preset(Preset),
    /// A new wire colour code of the project.
    AddCode,
    /// Removes the colour code of the row and the code; refused when the row holds another code
    /// now or wires or potentials use it.
    RemoveCode(usize, String),
}

/// The colour of a new colour code: light blue.
pub const NEW_CODE_RGB: [u8; 3] = [90, 170, 230];

/// Draws the pane; true when the potential overview report is asked for. The fields edit a copy that
/// becomes an edit of the session while it is typed (one undo step when the typing ends); the clicks that
/// change the list are steps of their own, a refused one shows its reason on top of the pane. `sections`: what working
/// sections keep off the project; the potentials are data of the whole project, read only then.
#[allow(clippy::too_many_lines)]
pub fn potentials_pane(session: &mut Session, sections: &[Arc<ReadOnly>], ui: &mut egui::Ui) -> bool {
    show_refusal(ui, ERROR_KEY);
    let shut = kept(sections, |l| l.potentials());
    kept_note(ui, shut);
    let mut wires: HashMap<&str, usize> = HashMap::new();
    for net in session.analysis.netlist.nets.iter().filter(|n| n.named) {
        *wires.entry(net.name.as_str()).or_default() += net.wires.len();
    }
    let mut steps = Vec::new();
    let mut overview = false;
    let mut prj = Draft { potentials: session.prj.potentials.clone(), wire_colors: session.prj.wire_colors, wire_defaults: session.prj.wire_defaults.clone() };
    let own = prj.wire_defaults.colors.clone();
    let palette = Palette::new(&own);
    let uses: Vec<usize> = own.iter().map(|c| potentials::color_code_uses(&session.prj, &c.code)).collect();
    ui.scope(|ui| {
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(shut.is_none(), |ui| {
                    if icons::text_button(ui, Icon::Plus, tr("New potential")).clicked() {
                        steps.push(Step::Add);
                    }
                    ui.menu_button(tr("Load preset"), |ui| {
                        for p in Preset::ALL {
                            if ui.button(p.title()).clicked() {
                                steps.push(Step::Preset(p));
                                ui.close();
                            }
                        }
                    });
                });
                if icons::text_button(ui, Icon::Report, tr("Potential overview")).clicked() {
                    overview = true;
                }
                ui.separator();
                if shut.is_some() {
                    ui.disable();
                }
                ui.checkbox(&mut prj.wire_colors, tr("Wire colours"))
                    .on_hover_text(tr("Draw wires in their colour (also in PDF and SVG); saved with the project"));
            });
            ui.weak(tr("Wires without their own colour or cross-section take them from the potential of their connection; cable cores keep the values of the cable."));
        });
        egui::ScrollArea::vertical().id_salt("potentials_pane").auto_shrink([false, false]).show(ui, |ui| {
            if shut.is_some() {
                ui.disable();
            }
            openecraft_ui::ui_kit::card(ui, |ui| {
                let pot_cols = [
                    Column::new("name", tr("Potential")),
                    Column::new("kind", tr("Type")),
                    Column::new("voltage", tr("Voltage")),
                    Column::new("color", tr("Colour")),
                    Column::new("cross_section", tr("Cross-section")),
                    Column::new("description", tr("Description")),
                    Column::new("wires", tr("Wires")),
                    Column::new("actions", "").fixed(32.0),
                ];
                let mut pot_table = Table::new(ui, "potentials", &pot_cols).max_height(280.0);
                let pot_wires: Vec<String> = prj.potentials.iter().map(|d| wires.get(d.name.as_str()).copied().unwrap_or(0).to_string()).collect();
                if pot_table.fit_all_requested() {
                    pot_table.fit_all_content(ui, |col| -> Vec<&str> {
                        match col {
                            0 => prj.potentials.iter().take(500).map(|d| d.name.as_str()).collect(),
                            1 => prj.potentials.iter().take(500).map(|d| d.kind.title()).collect(),
                            2 => prj.potentials.iter().take(500).map(|d| d.voltage.as_str()).collect(),
                            3 => prj.potentials.iter().take(500).map(|d| d.color.as_str()).collect(),
                            4 => prj.potentials.iter().take(500).map(|d| d.cross_section.as_str()).collect(),
                            5 => prj.potentials.iter().take(500).map(|d| d.description.as_str()).collect(),
                            6 => pot_wires.iter().take(500).map(String::as_str).collect(),
                            _ => Vec::new(),
                        }
                    });
                } else if let Some(col) = pot_table.auto_size_column() {
                    match col {
                        0 => pot_table.fit_content(ui, col, prj.potentials.iter().map(|d| d.name.as_str())),
                        1 => pot_table.fit_content(ui, col, prj.potentials.iter().map(|d| d.kind.title())),
                        2 => pot_table.fit_content(ui, col, prj.potentials.iter().map(|d| d.voltage.as_str())),
                        3 => pot_table.fit_content(ui, col, prj.potentials.iter().map(|d| d.color.as_str())),
                        4 => pot_table.fit_content(ui, col, prj.potentials.iter().map(|d| d.cross_section.as_str())),
                        5 => pot_table.fit_content(ui, col, prj.potentials.iter().map(|d| d.description.as_str())),
                        6 => pot_table.fit_content(ui, col, pot_wires.iter().map(String::as_str)),
                        _ => {}
                    }
                }
                let mut pot_order: Vec<usize> = (0..prj.potentials.len()).collect();
                if let Some(sort) = pot_table.sort() {
                    pot_order.sort_by(|&a, &b| {
                        let cell = |i: usize| match sort.column {
                            0 => prj.potentials[i].name.as_str(),
                            1 => prj.potentials[i].kind.title(),
                            2 => prj.potentials[i].voltage.as_str(),
                            3 => prj.potentials[i].color.as_str(),
                            4 => prj.potentials[i].cross_section.as_str(),
                            5 => prj.potentials[i].description.as_str(),
                            6 => pot_wires[i].as_str(),
                            _ => "",
                        };
                        sort.compare(cell(a), cell(b))
                    });
                }
                pot_table.hold_order(ui, &mut pot_order);
                pot_table.show(ui, pot_order.len(), |_, _| {}, |row_ui, mut row| {
                    let i = pot_order[row.index()];
                    let d = &mut prj.potentials[i];
                    let menu = row_menu::begin(row_ui, ("potential", row_menu::content(d)));
                    row.col(|ui| {
                        ui.push_id(i, |ui| {
                            let w = ui.available_width().max(40.0);
                            ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(w));
                        });
                    });
                    row.col(|ui| {
                        let w = ui.available_width().max(40.0);
                        egui::ComboBox::from_id_salt(("potkind", i)).width(w).selected_text(d.kind.title()).show_ui(ui, |ui| {
                            for k in PotentialKind::ALL {
                                ui.selectable_value(&mut d.kind, k, k.title());
                            }
                        });
                    });
                    row.col(|ui| {
                        ui.push_id(i, |ui| {
                            let w = ui.available_width().max(40.0);
                            ui.add(egui::TextEdit::singleline(&mut d.voltage).hint_text(tr("e.g. 400 V AC")).desired_width(w));
                        });
                    });
                    row.col(|ui| {
                        ui.push_id(i, |ui| {
                            ui.horizontal(|ui| {
                                let w = (ui.available_width() - 12.0 - ui.spacing().interact_size.y - 2.0 * ui.spacing().item_spacing.x).max(32.0);
                                color_field(ui, palette, &mut d.color, "", "", w);
                            });
                        });
                    });
                    row.col(|ui| {
                        ui.push_id(i, |ui| {
                            let w = ui.available_width().max(40.0);
                            ui.add(egui::TextEdit::singleline(&mut d.cross_section).hint_text(tr("e.g. 1.5 mm²")).desired_width(w));
                        });
                    });
                    row.col(|ui| {
                        ui.push_id(i, |ui| {
                            let w = ui.available_width().max(40.0);
                            ui.add(openecraft_ui::ui_kit::text_field(ui, &mut d.description, w));
                        });
                    });
                    row.col(|ui| {
                        ui.label(&pot_wires[i]);
                    });
                    row.col(|ui| {
                        if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                            steps.push(Step::Remove(i, d.name.clone()));
                        }
                    });
                    menu.end_at(row_ui, &[row.response().rect]);
                });
            });
            ui.add_space(6.0);
            openecraft_ui::ui_kit::card(ui, |ui| {
                openecraft_ui::ui_kit::card_header(ui, tr("Connections without a defined potential"));
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr("Colour"));
                    color_field(ui, palette, &mut prj.wire_defaults.color, "", "", 60.0);
                    ui.label(tr("Cross-section"));
                    ui.add(egui::TextEdit::singleline(&mut prj.wire_defaults.cross_section).hint_text(tr("e.g. 1.5 mm²")).desired_width(80.0));
                });
            });
            ui.add_space(6.0);
            openecraft_ui::ui_kit::card(ui, |ui| {
                openecraft_ui::ui_kit::card_header_with(ui, tr("Colour codes of the project"), |ui| {
                    if icons::text_button(ui, Icon::Plus, tr("New colour code")).clicked() {
                        steps.push(Step::AddCode);
                    }
                });
                ui.weak(tr("Beside those of IEC 60757, e.g. LBU light blue and DBU dark blue; accepted wherever a wire colour is."));
                let code_cols = [
                    Column::new("code", tr("Code")),
                    Column::new("name", tr("Name")),
                    Column::new("color", tr("Colour")).fixed(56.0),
                    Column::new("used", tr("Used")),
                    Column::new("actions", "").fixed(32.0),
                ];
                let mut code_table = Table::new(ui, "color_codes", &code_cols).max_height(220.0);
                let code_used: Vec<(bool, String)> = prj.wire_defaults.colors.iter().enumerate().map(|(i, c)| {
                    match potentials::own_color_code(&c.code) {
                        _ if c.code.trim().is_empty() => (false, String::new()),
                        Err(e) => (true, e),
                        Ok(_) => (false, tr_fmt!("used {} times", uses.get(i).copied().unwrap_or(0))),
                    }
                }).collect();
                if code_table.fit_all_requested() {
                    code_table.fit_all_content(ui, |col| -> Vec<&str> {
                        match col {
                            0 => prj.wire_defaults.colors.iter().take(500).map(|c| c.code.as_str()).collect(),
                            1 => prj.wire_defaults.colors.iter().take(500).map(|c| c.name.as_str()).collect(),
                            3 => code_used.iter().take(500).map(|(_, s)| s.as_str()).collect(),
                            _ => Vec::new(),
                        }
                    });
                } else if let Some(col) = code_table.auto_size_column() {
                    match col {
                        0 => code_table.fit_content(ui, col, prj.wire_defaults.colors.iter().map(|c| c.code.as_str())),
                        1 => code_table.fit_content(ui, col, prj.wire_defaults.colors.iter().map(|c| c.name.as_str())),
                        3 => code_table.fit_content(ui, col, code_used.iter().map(|(_, s)| s.as_str())),
                        _ => {}
                    }
                }
                let mut code_order: Vec<usize> = (0..prj.wire_defaults.colors.len()).collect();
                if let Some(sort) = code_table.sort() {
                    code_order.sort_by(|&a, &b| {
                        let cell = |i: usize| match sort.column {
                            0 => prj.wire_defaults.colors[i].code.as_str(),
                            1 => prj.wire_defaults.colors[i].name.as_str(),
                            3 => code_used[i].1.as_str(),
                            _ => "",
                        };
                        sort.compare(cell(a), cell(b))
                    });
                }
                code_table.hold_order(ui, &mut code_order);
                code_table.show(ui, code_order.len(), |_, _| {}, |row_ui, mut row| {
                    let i = code_order[row.index()];
                    let c = &mut prj.wire_defaults.colors[i];
                    let menu = row_menu::begin(row_ui, ("colour code", row_menu::content(c)));
                    row.col(|ui| {
                        ui.push_id(i, |ui| {
                            let w = ui.available_width().max(40.0);
                            ui.add(egui::TextEdit::singleline(&mut c.code).hint_text(tr("e.g. LBU")).desired_width(w));
                        });
                    });
                    row.col(|ui| {
                        ui.push_id(i, |ui| {
                            let w = ui.available_width().max(40.0);
                            ui.add(egui::TextEdit::singleline(&mut c.name).hint_text(tr("e.g. light blue")).desired_width(w));
                        });
                    });
                    row.col(|ui| {
                        ui.push_id(i, |ui| {
                            ui.color_edit_button_srgb(&mut c.rgb);
                        });
                    });
                    row.col(|ui| {
                        let (is_err, text) = &code_used[i];
                        if *is_err {
                            ui.colored_label(ui.visuals().error_fg_color, text);
                        } else {
                            ui.label(text);
                        }
                    });
                    row.col(|ui| {
                        if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                            steps.push(Step::RemoveCode(i, c.code.clone()));
                        }
                    });
                    menu.end_at(row_ui, &[row.response().rect]);
                });
            });
        });
    });
    let writes = session.prj.writes();
    let mut error = open_potentials(session, prj).err();
    let acted = !steps.is_empty() || session.prj.writes() != writes;
    for step in steps {
        if let Err(e) = potentials_step(session, step) {
            error = Some(e);
        }
    }
    keep_refusal(ui.ctx(), ERROR_KEY, error, acted);
    overview
}

/// The fields `after` instead of the project's, as an edit that stays open while the user types: one undo step at
/// the commit after the gesture.
pub fn open_potentials(session: &mut Session, after: Draft) -> Result<(), String> {
    let prj = &session.prj;
    let mut ops = Vec::new();
    if after.potentials != prj.potentials {
        ops.push(TypedOp::set_field(FieldValue::potentials(prj.potentials.clone()), FieldValue::potentials(after.potentials)));
    }
    if after.wire_colors != prj.wire_colors {
        ops.push(TypedOp::set_field(FieldValue::wire_colors(prj.wire_colors), FieldValue::wire_colors(after.wire_colors)));
    }
    if after.wire_defaults != prj.wire_defaults {
        ops.push(TypedOp::set_field(FieldValue::wire_defaults(prj.wire_defaults.clone()), FieldValue::wire_defaults(after.wire_defaults)));
    }
    if ops.is_empty() {
        return Ok(());
    }
    session.apply_ops(ops.into_iter().map(Op::Typed).collect()).map_err(|e| e.to_string())
}

/// Runs the click `step` as one undo step (an edit still open is committed first); a refused one changes nothing.
pub fn potentials_step(session: &mut Session, step: Step) -> Result<(), String> {
    edit_copy(session, "edit_potentials", |prj| {
        match step {
            Step::Add => {
                let name = format!("P{}", prj.potentials.len() + 1);
                prj.potentials.push(PotentialDef { name, ..Default::default() });
            }
            Step::Remove(i, name) => {
                if prj.potentials.get(i).is_none_or(|d| d.name != name) {
                    return Err(stale_list().to_string());
                }
                prj.potentials.remove(i);
            }
            Step::Preset(preset) => prj.apply_preset(preset),
            Step::AddCode => prj.wire_defaults.colors.push(ColorCode { rgb: NEW_CODE_RGB, ..Default::default() }),
            Step::RemoveCode(i, code) => {
                if prj.wire_defaults.colors.get(i).is_none_or(|c| c.code != code) {
                    return Err(stale_list().to_string());
                }
                let uses = if code.trim().is_empty() { 0 } else { potentials::color_code_uses(prj, &code) };
                if uses > 0 {
                    return Err(tr_fmt!("Wire colour code {} is used {} times (wires, potentials, wire default)", potentials::normalize_color(&code), uses));
                }
                prj.wire_defaults.colors.remove(i);
            }
        }
        Ok(())
    })
}
