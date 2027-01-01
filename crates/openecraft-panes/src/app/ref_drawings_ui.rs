//! Reference drawings in the editor: a DXF or DWG of another trade put under a page or
//! a level, new revisions read from the linked file, and the section of the page
//! properties and of a level that shows and changes them. Every change runs a command of
//! the plugin Sheets.

use crate::io::RefTarget as Target;
use egui::RichText;
use openecraft_core::model::{Project, RefDrawing};
use openecraft_core::ref_drawing::{self, Owner};
use openecraft_dwg::dwg;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::table::{Column, Table};
use serde_json::{json, Value};
use std::path::Path;

/// A drawing file read on another thread.
pub struct Reading {
    pub target: Target,
    /// The file as it is stored: relative to the project folder where it can be.
    pub file: String,
    pub modified: u64,
    pub size: u64,
    pub dxf: Result<String, String>,
}

/// What the section of a page or a level asks for.
pub enum RefAction {
    /// Choose a file for a new reference drawing.
    Add(Owner),
    /// Run `set_reference_drawing` with these options.
    Set(u64, Value),
    Delete(u64),
    /// Read the linked file again.
    Reload(u64),
    /// Choose another file for a new revision.
    ReloadFrom(u64),
}

/// The options of the commands that name `owner`.
pub fn owner_args(prj: &Project, owner: Owner) -> Option<serde_json::Map<String, Value>> {
    let v = match owner {
        Owner::Page(i) => json!({ "page": openecraft_core::structure::page_full_name(prj.pages.get(i)?) }),
        Owner::Level(id) => {
            let (bi, li) = openecraft_core::panel::buildings::find_level(&prj.layout, id)?;
            json!({ "building": prj.layout.buildings[bi].name, "level": (li + 1).to_string() })
        }
    };
    v.as_object().cloned()
}

/// The reference drawings of a page or a level: placement, linked file, layers. `folder`:
/// where linked files are found relative to. Returns what the user asked for.
pub fn section(ui: &mut egui::Ui, prj: &Project, owner: Owner, folder: Option<&Path>) -> Option<RefAction> {
    let mut action = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Reference drawings")).strong());
        if icons::text_button(ui, Icon::Plus, tr("Reference drawing…")).on_hover_text(tr("A DXF or DWG of another trade under the drawing: linked to its file, kept as an embedded copy, placed by its origin")).clicked() {
            action = Some(RefAction::Add(owner));
        }
    });
    for r in ref_drawing::of(prj, owner) {
        ui.push_id(("refdrawing", r.id), |ui| {
            if let Some(a) = one(ui, r, owner, folder) {
                action = Some(a);
            }
        });
    }
    action
}

/// One reference drawing of [`section`].
pub fn one(ui: &mut egui::Ui, r: &RefDrawing, owner: Owner, folder: Option<&Path>) -> Option<RefAction> {
    let mut action = None;
    let set = |action: &mut Option<RefAction>, v: Value| *action = Some(RefAction::Set(r.id, v));
    egui::CollapsingHeader::new(r.name.as_str()).id_salt("head").default_open(true).show(ui, |ui| {
        if let Some(path) = ref_drawing::file_path(r, folder).filter(|_| openecraft_ui::io::has_file_system()) {
            let (modified, size) = dwg::file_stamp(&path);
            if (modified, size) == (0, 0) {
                ui.colored_label(crate::style::warning(), tr("The linked file is not found; the embedded copy is drawn"));
            } else if ref_drawing::changed(r, modified, size) {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(crate::style::warning(), tr("The linked file changed since it was read"));
                    if icons::text_button(ui, Icon::Download, tr("Reload")).clicked() {
                        action = Some(RefAction::Reload(r.id));
                    }
                });
            }
        }
        if let Err(e) = ref_drawing::geometry(r).as_ref() {
            ui.colored_label(crate::style::warning(), e.as_str());
        }
        egui::Grid::new("place").num_columns(2).show(ui, |ui| {
            ui.label(tr("Name"));
            let key = ui.scope_id().with("name");
            let mut name = ui.data_mut(|d| d.get_temp::<String>(key)).unwrap_or_else(|| r.name.clone());
            let resp = ui.text_edit_singleline(&mut name);
            if resp.lost_focus() && name.trim() != r.name && !name.trim().is_empty() {
                set(&mut action, json!({ "name": name.trim() }));
            }
            if resp.has_focus() {
                ui.data_mut(|d| d.insert_temp(key, name));
            } else {
                ui.data_mut(|d| d.remove::<String>(key));
            }
            ui.end_row();
            ui.label(tr("Linked file"));
            ui.label(if r.path.is_empty() { tr("(none)").to_string() } else { r.path.clone() }).on_hover_text(tr("Relative to the project folder where the file lies in it or beside it"));
            ui.end_row();
            let value = |ui: &mut egui::Ui, v: f32, suffix: &str| {
                let mut x = v;
                ui.add(egui::DragValue::new(&mut x).speed(0.0).max_decimals(3).update_while_editing(false).suffix(suffix)).changed().then_some(x)
            };
            ui.label(tr("Origin x")).on_hover_text(tr("Where the drawing's origin lies"));
            if let Some(x) = value(ui, r.at.x, " mm") {
                set(&mut action, json!({ "x": x }));
            }
            ui.end_row();
            ui.label(match owner {
                Owner::Page(_) => tr("Origin y"),
                Owner::Level(_) => tr("Origin z"),
            });
            if let Some(y) = value(ui, r.at.y, " mm") {
                set(&mut action, json!({ "y": y }));
            }
            ui.end_row();
            ui.label(tr("Scale 1 :")).on_hover_text(tr("Millimetres of the drawing per millimetre of the page"));
            if let Some(s) = value(ui, r.scale, "").filter(|s| *s > 0.0) {
                set(&mut action, json!({ "scale": s }));
            }
            ui.end_row();
            ui.label(tr("Angle"));
            if let Some(a) = value(ui, r.angle, " °") {
                set(&mut action, json!({ "angle": a.clamp(-360.0, 360.0) }));
            }
            ui.end_row();
            ui.label(tr("Faded")).on_hover_text(tr("How faint it is drawn, per cent towards the paper (0: in its own colours)"));
            if let Some(f) = value(ui, f32::from(r.fade), " %") {
                set(&mut action, json!({ "fade": f.round().clamp(0.0, 100.0) as i64 }));
            }
            ui.end_row();
        });
        if !r.layers.is_empty() {
            egui::CollapsingHeader::new(tr_fmt!("Layers ({})", r.layers.len())).id_salt("layers").show(ui, |ui| {
                let cols = [
                    Column::new("layer", tr("Layer")),
                    Column::new("shown", tr("Shown")).fixed(56.0),
                    Column::new("printed", tr("Printed")).fixed(56.0),
                ];
                let mut table = Table::new(ui, ("ref_layers", r.id), &cols).max_height(220.0);
                if table.fit_all_requested() {
                    table.fit_all_content(ui, |col| -> Vec<&str> {
                        if col == 0 { r.layers.iter().take(500).map(|l| l.name.as_str()).collect() } else { Vec::new() }
                    });
                } else if let Some(0) = table.auto_size_column() {
                    table.fit_content(ui, 0, r.layers.iter().map(|l| l.name.as_str()));
                }
                let mut order: Vec<usize> = (0..r.layers.len()).collect();
                if let Some(sort) = table.sort() {
                    order.sort_by(|&a, &b| sort.compare(&r.layers[a].name, &r.layers[b].name));
                }
                table.hold_order(ui, &mut order);
                table.show(ui, order.len(), |_, _| {}, |_, mut row| {
                    let l = &r.layers[order[row.index()]];
                    row.col(|ui| {
                        ui.add(egui::Label::new(l.name.as_str()).truncate()).on_hover_text(l.name.as_str());
                    });
                    row.col(|ui| {
                        let mut visible = l.visible;
                        if ui.checkbox(&mut visible, "").changed() {
                            set(&mut action, json!({ (if visible { "show" } else { "hide" }): l.name }));
                        }
                    });
                    row.col(|ui| {
                        let mut print = l.print;
                        if ui.checkbox(&mut print, "").changed() {
                            set(&mut action, json!({ (if print { "print" } else { "no_print" }): l.name }));
                        }
                    });
                });
            });
        }
        ui.horizontal_wrapped(|ui| {
            if openecraft_ui::io::has_file_system() && !r.path.is_empty() && icons::text_button(ui, Icon::Download, tr("Reload")).on_hover_text(tr("Reads the linked file again: placement and the layers switched stay")).clicked() {
                action = Some(RefAction::Reload(r.id));
            }
            if icons::text_button(ui, Icon::FolderOpen, tr("Reload from…")).on_hover_text(tr("Reads a new revision from another file and links that file")).clicked() {
                action = Some(RefAction::ReloadFrom(r.id));
            }
            if icons::text_button(ui, Icon::Delete, tr("Remove")).clicked() {
                action = Some(RefAction::Delete(r.id));
            }
        });
    });
    action
}
