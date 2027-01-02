//! The dialogs that stay windows (project and page properties, part selection, export
//! parameters, workspaces), the progress of opening a project, the Reports pane and the
//! keyboard shortcuts.

use super::*;
use openecraft_ui::row_menu::{self, Offered};
use openecraft_ui::table::{wrapped_cell_height, Column, Table};
use super::report_page_ui::ReportAction;
use openecraft_core::parts::PartsDb;
use crate::parts_ui::{PartsAction, PartsUi};
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::grid::Grid;
use openecraft_core::ops;
use openecraft_core::model::report_blocks::ReportPart;
use openecraft_core::strips;
use openecraft_core::structure::PageAspectKind;
use openecraft_api::params::text;

/// Least width of the name and value fields of a project property.
pub const PROPERTY_NAME_WIDTH: f32 = 120.0;
pub const PROPERTY_VALUE_WIDTH: f32 = 160.0;
/// Least height of the list of project properties before it scrolls.
pub const PROPERTY_LIST_HEIGHT: f32 = 200.0;

/// Widths of the name and value fields of a project property in a row `width` wide that
/// also holds a button `button` wide, `gap` between them: the name gets two fifths, the
/// value the rest, neither less than its least width. Set explicitly because egui
/// keeps a grid column as narrow as it was in the first frame.
pub fn property_widths(width: f32, button: f32, gap: f32) -> (f32, f32) {
    let rest = width - button - 2.0 * gap;
    let name = (rest * 0.4).max(PROPERTY_NAME_WIDTH);
    (name, (rest - name).max(PROPERTY_VALUE_WIDTH))
}

/// Renames the project property `old` to `new` unless `new` is empty or taken; true
/// when renamed.
pub fn rename_property(props: &mut std::collections::BTreeMap<String, String>, old: &str, new: String) -> bool {
    if new.is_empty() || props.contains_key(&new) {
        return false;
    }
    match props.remove(old) {
        Some(v) => {
            props.insert(new, v);
            true
        }
        None => false,
    }
}

/// The rows of the project info (name to revision) in a grid of two columns: of the
/// open project and of a project of the project server.
pub fn info_rows(ui: &mut egui::Ui, info: &mut openecraft_core::model::ProjectInfo) {
    let line = |ui: &mut egui::Ui, text: &mut String| ui.add(egui::TextEdit::singleline(text).desired_width(f32::INFINITY));
    ui.label(tr("Project name"));
    line(ui, &mut info.name);
    ui.end_row();
    ui.label(tr("Description"));
    ui.add(egui::TextEdit::multiline(&mut info.description).desired_width(f32::INFINITY));
    ui.end_row();
    ui.label(tr("Company"));
    line(ui, &mut info.company);
    ui.end_row();
    ui.label(tr("Created by"));
    line(ui, &mut info.creator);
    ui.end_row();
    ui.label(tr("Date"));
    line(ui, &mut info.date);
    ui.end_row();
    ui.label(tr("Revision"));
    line(ui, &mut info.revision);
    ui.end_row();
}

/// What the user did to the free project properties besides typing a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PropertyAction {
    /// A new property with a free name (`Property1`, `Property2`, ...).
    Add,
    Remove(String),
    /// Renames the property `old` (the first) to `new`.
    Rename(String, String),
}

impl PropertyAction {
    /// Makes the action on `props`. A rename onto a name that is taken and a property that is gone are refused
    /// and change nothing.
    pub fn apply(&self, props: &mut std::collections::BTreeMap<String, String>) -> Result<(), String> {
        match self {
            PropertyAction::Add => {
                let mut n = props.len() + 1;
                while props.contains_key(&format!("Property{n}")) {
                    n += 1;
                }
                props.insert(format!("Property{n}"), String::new());
            }
            PropertyAction::Remove(k) => {
                props.remove(k).ok_or_else(|| tr_fmt!("Unknown property: {}", k))?;
            }
            PropertyAction::Rename(old, new) => {
                if !props.contains_key(old) {
                    return Err(tr_fmt!("Unknown property: {}", old));
                }
                if !rename_property(props, old, new.clone()) {
                    return Err(tr_fmt!("{} exists already", new));
                }
            }
        }
        Ok(())
    }
}

/// The free project properties: a list at most `height` high that scrolls, and the
/// button that adds one. Values are typed into `props`; adding, removing and renaming
/// are given back to be made after the frame.
pub fn property_list(ui: &mut egui::Ui, props: &mut std::collections::BTreeMap<String, String>, height: f32) -> Vec<PropertyAction> {
    ui.label(RichText::new(tr("Project properties")).strong()).on_hover_text(tr("Shown in title blocks with {prop:Name}"));
    let mut actions = Vec::new();
    egui::ScrollArea::vertical().id_salt("prjprops").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
        let gap = ui.spacing().item_spacing.x;
        // A floating scroll bar is drawn over the rows: keep the remove buttons clear of it.
        let scroll = &ui.spacing().scroll;
        let bar = if scroll.floating { scroll.bar_width + scroll.bar_inner_margin } else { 0.0 };
        let (name_w, value_w) = property_widths(ui.available_width() - bar, ui.spacing().interact_size.y, gap);
        for (k, v) in props.iter_mut() {
            ui.horizontal(|ui| {
                // The name is applied when the field loses focus: renaming
                // re-sorts the rows, so a rename per key stroke would move the
                // text cursor to another property. An empty name keeps the old one.
                let id = ui.make_persistent_id(("prjprop", k.as_str()));
                let mut name = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_else(|| k.clone());
                let r = ui.add(egui::TextEdit::singleline(&mut name).id(id.with("edit")).desired_width(name_w));
                if r.lost_focus() && !ui.input(|i| i.key_pressed(egui::Key::Escape)) && !name.is_empty() && name != *k {
                    actions.push(PropertyAction::Rename(k.clone(), name.clone()));
                }
                if r.has_focus() {
                    ui.data_mut(|d| d.insert_temp(id, name));
                } else {
                    ui.data_mut(|d| d.remove::<String>(id));
                }
                ui.add(egui::TextEdit::singleline(v).desired_width(value_w));
                if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                    actions.push(PropertyAction::Remove(k.clone()));
                }
            });
        }
    });
    if icons::text_button(ui, Icon::Plus, tr("Property")).clicked() {
        actions.push(PropertyAction::Add);
    }
    actions
}

/// Width of the fields of the identifiers in the page properties.
const IDENTIFIER_WIDTH: f32 = 140.0;

/// The aspects the structure section shows: those of the project and those the page has.
fn shown_aspects(page_aspects: &[Aspect], current: &Dt) -> Vec<Aspect> {
    Aspect::ALL.into_iter().filter(|a| page_aspects.contains(a) || !current.get(*a).is_empty()).collect()
}

/// The page aspects shown below the structure: those the project uses or the page has.
fn shown_page_aspects(pg: &Page, structures: &openecraft_core::structure::Structures) -> Vec<&'static openecraft_core::structure::PageAspectKind> {
    openecraft_core::structure::PAGE_ASPECTS.iter().filter(|k| structures.page_aspect(k.key).is_some() || !k.of(pg).is_empty()).collect()
}

/// Width of the longest label of the identifiers of a page, so that the fields of the
/// structure and of the page aspects start at one line.
fn identifier_label_width(ui: &egui::Ui, pg: &Page, page_aspects: &[Aspect], structures: &openecraft_core::structure::Structures) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let aspects = shown_aspects(page_aspects, &Dt::of_page(pg)).into_iter().map(|a| format!("{}  {}", a.title(), a.prefix()));
    let kinds = shown_page_aspects(pg, structures).into_iter().map(|k| format!("{}  {}", k.title(), k.prefix));
    aspects.chain(kinds).map(|t| ui.painter().layout_no_wrap(t, font.clone(), egui::Color32::PLACEHOLDER).size().x).fold(0.0, f32::max)
}

/// The label of an identifier, as wide as `width`.
fn identifier_label(ui: &mut egui::Ui, text: String, width: f32) {
    let r = ui.label(text);
    ui.add_space((width - r.rect.width()).max(0.0));
}

/// The description behind the field of an identifier, cut where the pane ends.
fn identifier_description(ui: &mut egui::Ui, text: &str) {
    if !text.is_empty() {
        ui.add(egui::Label::new(RichText::new(text).weak()).truncate());
    }
}

/// The structure section of the page properties: the identifiers per aspect, checked
/// before they can be applied. Returns the structure to apply.
pub fn page_structure_ui(ui: &mut egui::Ui, pg: &Page, pi: usize, page_aspects: &[Aspect], structures: &openecraft_core::structure::Structures, label_width: f32) -> Option<(Dt, bool)> {
    let mut apply = None;
    ui.label(RichText::new(tr("Structure (IEC 81346)")).strong());
    let key = ui.scope_id().with(("page_structure", pi));
    let (mut dt, mut move_devices): (Dt, bool) = ui.data_mut(|d| d.get_temp(key)).unwrap_or_else(|| (Dt::of_page(pg), true));
    let current = Dt::of_page(pg);
    for a in shown_aspects(page_aspects, &current) {
        ui.horizontal(|ui| {
            identifier_label(ui, format!("{}  {}", a.title(), a.prefix()), label_width);
            let hint = match a {
                Aspect::Assignment => tr("e.g. PRD, UTIL"),
                Aspect::Function => tr("e.g. A1, PUMP.2"),
                Aspect::Installation => tr("e.g. HALL1, PLANT2"),
                Aspect::Location => tr("e.g. CAB1, FIELD"),
                Aspect::Other => tr("e.g. S1, OPT2"),
                Aspect::Product => tr("e.g. U1, U1-A2"),
            };
            ui.add(egui::TextEdit::singleline(dt.get_mut(a)).hint_text(hint).desired_width(IDENTIFIER_WIDTH));
            let defined: Vec<_> = structures.entries().filter(|e| e.aspect == a).collect();
            ui.add_enabled_ui(!defined.is_empty(), |ui| {
                let r = icons::button(ui, Icon::ChevronDown, tr("Identifiers of the structure management"));
                egui::Popup::menu(&r).show(|ui| {
                    for e in defined {
                        if ui.button(format!("{}  {}", a.format(&e.identifier), e.description)).clicked() {
                            *dt.get_mut(a) = e.identifier.clone();
                            ui.close();
                        }
                    }
                });
            });
            identifier_description(ui, structures.description(a, dt.get(a).trim()));
        });
    }
    ui.checkbox(&mut move_devices, tr("Move the devices of this page into the new structure"))
        .on_hover_text(tr("Renames the devices (all their functions, also on other pages)"));
    let mut cleaned = Page::default();
    dt.apply_to(&mut cleaned);
    let changed = Dt::of_page(&cleaned) != current;
    let problem = Aspect::ALL.into_iter().find_map(|a| openecraft_core::structure::check_identifier(a, dt.get(a)).err());
    if let Some(p) = &problem {
        ui.colored_label(crate::style::error(), p);
    }
    if ui.add_enabled(changed && problem.is_none(), egui::Button::new(tr("Apply structure"))).clicked() {
        apply = Some((dt.clone(), move_devices));
    }
    ui.weak(tr("Devices placed on the page get its structure; their tags are shown without it."));
    ui.data_mut(|d| d.insert_temp(key, (dt, move_devices)));
    apply
}

/// The page aspects of the page properties (document kind) the project uses or the
/// page has: a code typed in (taken when the field is left) or one of the defined
/// codes. Returns the code to set.
pub fn page_aspects_ui(ui: &mut egui::Ui, pg: &Page, pi: usize, structures: &openecraft_core::structure::Structures, label_width: f32) -> Option<(&'static openecraft_core::structure::PageAspectKind, String)> {
    let mut out = None;
    for kind in shown_page_aspects(pg, structures) {
        ui.horizontal(|ui| {
            identifier_label(ui, format!("{}  {}", kind.title(), kind.prefix), label_width);
            let key = ui.scope_id().with(("page_aspect", pi, kind.key));
            let mut text: String = ui.data_mut(|d| d.get_temp(key)).unwrap_or_else(|| kind.of(pg).to_string());
            let r = ui.add_enabled(!pg.locked, egui::TextEdit::singleline(&mut text).hint_text(tr("e.g. EFS")).desired_width(IDENTIFIER_WIDTH));
            if r.has_focus() {
                ui.data_mut(|d| d.insert_temp(key, text.clone()));
            } else {
                ui.data_mut(|d| d.remove::<String>(key));
            }
            if r.lost_focus() && text.trim() != kind.of(pg) {
                out = Some((kind, text.trim().to_string()));
            }
            let codes = structures.page_aspect(kind.key).map(|p| p.entries.as_slice()).unwrap_or_default();
            ui.add_enabled_ui(!codes.is_empty() && !pg.locked, |ui| {
                let r = icons::button(ui, Icon::ChevronDown, tr("Codes of the structure management"));
                egui::Popup::menu(&r).show(|ui| {
                    if ui.button(tr("(none)")).clicked() {
                        out = Some((kind, String::new()));
                        ui.close();
                    }
                    for c in codes {
                        if ui.button(format!("{}  {}", kind.format(&c.id), c.description)).clicked() {
                            out = Some((kind, c.id.clone()));
                            ui.close();
                        }
                    }
                });
            });
            identifier_description(ui, structures.code_description(kind.key, text.trim()));
        });
    }
    out
}

/// The options of a model view page: scale, line-up, the views (direction, doors, overall
/// dimensions, place), section, explosion and the hand dimensions of the first view.
pub fn model_page_options(ui: &mut egui::Ui, pg: &mut openecraft_core::model::Page, layout: &openecraft_core::model::panel::Layout) {
    use openecraft_core::model::{Axis3, HandDim, SectionPlane, ViewDir, ViewPlace};
    if !matches!(pg.kind, PageKind::Model(_)) {
        return;
    }
    let kind = pg.kind;
    ui.horizontal(|ui| {
        ui.label(tr("Scale"));
        let shown = if pg.scale <= 1.0 { tr("Fit onto the page").to_string() } else { openecraft_core::graphics::scale_text(pg.scale) };
        egui::ComboBox::from_id_salt("mvscale").selected_text(shown).show_ui(ui, |ui| {
            ui.selectable_value(&mut pg.scale, 1.0, tr("Fit onto the page"));
            for s in [2.0, 5.0, 10.0, 15.0, 20.0, 25.0, 50.0] {
                ui.selectable_value(&mut pg.scale, s, openecraft_core::graphics::scale_text(s));
            }
        });
        if pg.scale > 1.0 {
            ui.add(egui::DragValue::new(&mut pg.scale).range(2.0..=100_000.0).clamp_existing_to_range(false).speed(0.5).prefix("1 : "));
        }
    });
    let m = &mut pg.model;
    ui.checkbox(&mut m.lineup, tr("Whole line-up")).on_hover_text(tr("The enclosures bayed with this one beside it, as they stand in the line-up"));
    let axis = |ui: &mut egui::Ui, id: &str, a: &mut Axis3| {
        egui::ComboBox::from_id_salt(id).width(40.0).selected_text(a.key()).show_ui(ui, |ui| {
            for x in Axis3::ALL {
                ui.selectable_value(a, x, x.key());
            }
        });
    };
    let (mut places, mut remove_view) = (m.places(), None);
    for (i, v) in places.iter_mut().enumerate() {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr_fmt!("View {}", i + 1));
            egui::ComboBox::from_id_salt(("mvdir", i)).selected_text(tr(v.dir.title())).show_ui(ui, |ui| {
                for d in ViewDir::ALL {
                    ui.selectable_value(&mut v.dir, d, tr(d.title()));
                }
            });
            ui.checkbox(&mut v.doors, tr("Doors closed")).on_hover_text(tr("The doors shown closed (otherwise they are left out and the inside shows)"));
            ui.add_enabled(v.dir != ViewDir::Iso, egui::Checkbox::new(&mut v.overall, tr("Overall dimensions"))).on_hover_text(tr("The overall width and height dimensioned (the depth in a top view; not in an isometric view)"));
            let mut placed = v.at.is_some();
            if ui.checkbox(&mut placed, tr("Placed")).on_hover_text(tr("The middle of the view on the page in mm from the top left corner of the drawing area; otherwise beside the other views")).changed() {
                v.at = placed.then_some([150.0, 100.0]);
            }
            if let Some(at) = &mut v.at {
                ui.add(egui::DragValue::new(&mut at[0]).speed(1.0).prefix("x ").suffix(" mm"));
                ui.add(egui::DragValue::new(&mut at[1]).speed(1.0).prefix("y ").suffix(" mm"));
            }
            if i > 0 && ui.small_button(tr("Delete")).clicked() {
                remove_view = Some(i);
            }
        });
    }
    for (i, v) in places.into_iter().enumerate() {
        m.set_place(i, v);
    }
    if let Some(i) = remove_view {
        m.views.remove(i - 1);
    }
    if ui.button(tr("Add view")).on_hover_text(tr("A further view of the model beside the others, at the same scale")).clicked() {
        let dir = if m.dir == ViewDir::Iso { ViewDir::Front } else { ViewDir::Iso };
        m.views.push(ViewPlace { dir, ..ViewPlace::default() });
    }
    if ui.button(tr("Front, top and bottom")).on_hover_text(tr("The front on the left, the top above the bottom beside it; views placed by hand go back to the automatic places")).clicked() {
        m.front_top_bottom();
    }
    if !m.views.is_empty() {
        ui.weak(tr("Section, exploded view and dimensions below belong to view 1."));
    }
    ui.horizontal(|ui| {
        let mut on = m.section.is_some();
        if ui.checkbox(&mut on, tr("Section")).on_hover_text(tr("Cuts the model open at a plane: what lies beyond it is left out")).changed() {
            let enc = layout.enclosures.iter().find(|e| matches!(kind, PageKind::Model(id) if id == e.id));
            m.section = on.then(|| enc.map_or_else(SectionPlane::default, |e| SectionPlane::through_middle(Axis3::X, e)));
        }
        if let Some(s) = &mut m.section {
            axis(ui, "mvsec", &mut s.axis);
            ui.add(egui::DragValue::new(&mut s.at).speed(1.0).suffix(" mm"));
            ui.checkbox(&mut s.flip, tr("Other side"));
        }
    });
    ui.horizontal(|ui| {
        ui.label(tr("Exploded view"));
        ui.add(egui::DragValue::new(&mut m.explode).range(0.0..=10.0).clamp_existing_to_range(false).speed(0.01)).on_hover_text(tr("How far the parts move apart (0: not exploded)"));
        axis(ui, "mvexp", &mut m.explode_axis);
    });
    let mut remove = None;
    for (i, dim) in m.dimensions.iter_mut().enumerate() {
        ui.horizontal_wrapped(|ui| {
            for (prefix, v) in ["x1 ", "y1 ", "z1 ", "x2 ", "y2 ", "z2 "].into_iter().zip(dim.a.iter_mut().chain(dim.b.iter_mut())) {
                ui.add(egui::DragValue::new(v).speed(1.0).prefix(prefix));
            }
            ui.label(format!("= {:.0} mm", openecraft_core::modelview::length(dim)));
            if ui.small_button(tr("Delete")).clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        m.dimensions.remove(i);
    }
    if ui.button(tr("Add dimension")).on_hover_text(tr("A dimension between two points of the model (x, y, z in mm each)")).clicked() {
        m.dimensions.push(HandDim { a: [0.0; 3], b: [100.0, 0.0, 0.0] });
    }
}

/// The options of an installation plan page: scale, rooms, what is shown and the parts
/// of the device tags.
pub fn plan_page_options(ui: &mut egui::Ui, pg: &mut openecraft_core::model::Page, layout: &openecraft_core::model::panel::Layout, level: u64) {
    ui.horizontal(|ui| {
        ui.label(tr("Scale"));
        let shown = if pg.scale <= 1.0 { tr("Fit onto the page").to_string() } else { openecraft_core::graphics::scale_text(pg.scale) };
        egui::ComboBox::from_id_salt("plscale").selected_text(shown).show_ui(ui, |ui| {
            ui.selectable_value(&mut pg.scale, 1.0, tr("Fit onto the page"));
            for s in [10.0, 20.0, 25.0, 50.0, 75.0, 100.0, 200.0, 250.0, 500.0] {
                ui.selectable_value(&mut pg.scale, s, openecraft_core::graphics::scale_text(s));
            }
        });
        // Asked after the choice: a fitted page has no scale to type (its 1 : 1 would be
        // clamped to the least scale and the choice lost).
        if pg.scale > 1.0 {
            ui.add(egui::DragValue::new(&mut pg.scale).range(2.0..=100_000.0).clamp_existing_to_range(false).speed(0.5).prefix("1 : "));
        }
    });
    ui.horizontal(|ui| {
        ui.label(tr("Building level"));
        let name = |b: &openecraft_core::model::panel::Building, l: &openecraft_core::model::panel::Level| format!("{} {}", b.name, l.name);
        let shown = layout.buildings.iter().find_map(|b| b.levels.iter().find(|l| l.id == level).map(|l| name(b, l))).unwrap_or_else(|| tr("(none)").to_string());
        egui::ComboBox::from_id_salt("pllevel").selected_text(shown).show_ui(ui, |ui| {
            for b in &layout.buildings {
                for l in &b.levels {
                    if ui.selectable_label(l.id == level, name(b, l)).clicked() && l.id != level {
                        pg.kind = PageKind::InstallationPlan(l.id);
                        // The rooms chosen belong to the level before.
                        pg.plan.rooms.clear();
                    }
                }
            }
        });
    });
    let rooms: Vec<&str> = openecraft_core::panel::buildings::rooms_on(layout, level).into_iter().map(|ri| layout.enclosures[ri].name.as_str()).collect();
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Rooms")).on_hover_text(tr("The page is centred on the rooms ticked; what does not fit is cut off at the edge. None ticked: the whole level."));
        for r in rooms {
            let mut on = pg.plan.rooms.iter().any(|x| x == r);
            if ui.checkbox(&mut on, r).changed() {
                pg.plan.rooms.retain(|x| x != r);
                if on {
                    pg.plan.rooms.push(r.to_string());
                }
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.checkbox(&mut pg.plan.tags, tr("Device tags"));
        ui.checkbox(&mut pg.plan.circuit_colors, tr("Circuit colours"));
        ui.checkbox(&mut pg.plan.connections, tr("Connections of the circuits"));
        ui.checkbox(&mut pg.plan.room_names, tr("Room identifiers"));
        ui.checkbox(&mut pg.plan.room_descriptions, tr("Room descriptions")).on_hover_text(tr("The descriptions of the location identifiers of the rooms (structure management or the properties of the room)"));
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut pg.plan.legend, tr("Legend"));
        ui.add_enabled_ui(pg.plan.legend, |ui| {
            egui::ComboBox::from_id_salt("pllegend").selected_text(tr(pg.plan.legend_at.title())).show_ui(ui, |ui| {
                for at in openecraft_core::model::LegendAt::ALL {
                    ui.selectable_value(&mut pg.plan.legend_at, at, tr(at.title()));
                }
            });
        });
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Font sizes"));
        for (label, v) in [(tr("Device tags"), &mut pg.plan.tag_size), (tr("Rooms"), &mut pg.plan.room_size), (tr("Legend"), &mut pg.plan.legend_size)] {
            ui.label(label);
            ui.add(egui::DragValue::new(v).range(2.0..=72.0).clamp_existing_to_range(false).speed(0.1).max_decimals(1).suffix(" pt"));
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Symbol sizes"));
        for (label, v) in [(tr("Devices"), &mut pg.plan.symbol_scale), (tr("Cabinets"), &mut pg.plan.cabinet_scale)] {
            ui.label(label);
            ui.add(egui::DragValue::new(v).range(10.0..=1000.0).clamp_existing_to_range(false).speed(1.0).max_decimals(0).suffix(" %"));
        }
    });
    // A tag of the level as the example of the choice.
    let example = openecraft_core::panel::buildings::rooms_on(layout, level)
        .into_iter()
        .flat_map(|ri| layout.enclosures[ri].items.iter())
        .map(|it| it.tag.as_str())
        .find(|t| openecraft_core::structure::Dt::parse(t).tag().starts_with('='))
        .unwrap_or("=UV1+W2-X1")
        .to_string();
    ui.add_enabled_ui(pg.plan.tags, |ui| {
        ui.horizontal(|ui| {
            use openecraft_core::model::TagParts;
            ui.label(tr("Tags shown as"));
            let preset = TagParts::PRESETS.iter().find(|(_, t)| *t == pg.plan.tag_parts).map(|(n, _)| tr(n).to_string());
            let shown = format!("{}  ({})", preset.unwrap_or_else(|| tr("Custom").to_string()), pg.plan.tag_parts.apply(&example));
            egui::ComboBox::from_id_salt("pltags").selected_text(shown).show_ui(ui, |ui| {
                for (name, t) in TagParts::PRESETS {
                    ui.selectable_value(&mut pg.plan.tag_parts, t, format!("{}  ({})", tr(name), t.apply(&example)));
                }
            });
        });
        ui.collapsing(tr("Custom"), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Parts of the device tags"));
                for asp in openecraft_core::structure::Aspect::ALL {
                    ui.checkbox(pg.plan.tag_parts.get_mut(asp), format!("{} {}", asp.prefix(), asp.title()));
                }
            });
        });
    });
}

/// Whether `a` and `b` hold the same value, a number that is not a number too (`==` never finds such a value equal
/// to itself, its JSON is `null` for both).
fn same_value<T: PartialEq + serde::Serialize>(a: &T, b: &T) -> bool {
    a == b || serde_json::to_value(a).ok() == serde_json::to_value(b).ok()
}

/// Refuses an edit that stays open on a project whose fields beside the pages hold a value that is not equal to
/// itself (a number that is not a number an import left): the commit after it would find that field changed and the
/// edit would stay in the project without a step. A step is refused by its ops alone.
fn fits(session: &Session) -> Result<(), String> {
    match openecraft_core::engine::op::changed_beside_objects(&session.prj, &session.prj).first() {
        Some(c) => Err(openecraft_core::engine::EngineError::Stale(c.field().to_string()).to_string()),
        None => Ok(()),
    }
}

/// Adds the part `number` chosen in the part selection to the device `tag` as the step `assign_part` of the command
/// line, with its required accessories and the `accessories` (also lists) chosen with it; a device no longer in the
/// project is refused.
pub fn assign_part(session: &mut Session, db: &openecraft_core::parts::PartsDb, tag: &str, number: &str, accessories: &[String]) -> Result<(), String> {
    if !session.prj.all_tags().iter().any(|t| t == tag) && !session.prj.unplaced_tags().any(|t| t == tag) {
        return Err(tr_fmt!("No device {}", tag));
    }
    edit_copy(session, "assign_part", |prj| {
        let had: Vec<u64> = prj.devices.get(tag).map(|d| d.parts.iter().map(|r| r.id).collect()).unwrap_or_default();
        let number = &openecraft_core::variant_rules::by_rule(prj, Some(db), tag, number)?;
        parts::assign_part(prj, db, tag, number, 1)?;
        // Lists first: an accessory chosen that came with one is there already.
        let (lists, single): (Vec<&String>, Vec<&String>) = accessories.iter().partition(|a| parts::find_part(prj, Some(db), a).is_some_and(|p| p.is_accessory_list()));
        for a in lists.into_iter().chain(single) {
            if !prj.devices[tag].parts.iter().any(|r| r.number == *a && !had.contains(&r.id)) {
                parts::add_accessory(prj, db, tag, a, 1)?;
            }
        }
        Ok(())
    })
}

/// Gives the area of `strip` that begins at main terminal `id` the part `number` chosen in the part selection, as the step
/// `set_area_part` of the command line; the part comes into the project from the parts database. With `designations` the
/// terminals of the area take the connection point designations of the function templates.
pub fn set_area_part(session: &mut Session, db: &PartsDb, strip: &str, id: u64, number: &str, designations: bool) -> Result<(), String> {
    edit_copy(session, "set_area_part", |prj| {
        let number = &openecraft_core::variant_rules::by_rule(prj, Some(db), strip, number)?;
        parts::ensure_in_project(prj, db, number);
        openecraft_core::panel::refitting(prj, strip, |prj| strips::areas::set_part(prj, strip, id, number))?;
        if designations {
            strips::area_parts::take_points(prj, strip, id)?;
        }
        Ok(())
    })
}

/// Gives the terminals `ids` of `strip` (none: the whole strip) the part `number` chosen in the part selection, or
/// without one that of the strip again, as the step `set_terminal_part` of the command line. Gives a message when
/// others take the part too.
pub fn set_terminal_part(session: &mut Session, db: &openecraft_core::parts::PartsDb, strip: &str, ids: Option<&[u64]>, number: Option<&str>) -> Result<Option<String>, String> {
    let others = super::edit_step(session, "set_terminal_part", |prj| openecraft_core::panel::set_terminal_part(prj, db, strip, ids, number))?;
    Ok((!others.is_empty()).then(|| tr_fmt!("It is the part of the strip now: these terminals without a part of their own take it too: {}", others.join(", "))))
}

/// Puts the part `number` chosen in the part selection in place of the part `old` of the device `tag`, as the step
/// `replace_part` of the command line.
pub fn replace_part(session: &mut Session, db: &openecraft_core::parts::PartsDb, tag: &str, old: &str, number: &str) -> Result<(), String> {
    edit_copy(session, "replace_part", |prj| {
        let required = parts::adds_required_accessories(prj);
        parts::replace_part(prj, db, tag, old, number, required)
    })
}

/// The project info (name to revision, the cover logo's place, the values of the free properties) as the controls
/// leave it `after`, as an edit that stays open while the user types or drags; the editor commits it when its main
/// window sees no gesture.
pub fn open_info(session: &mut Session, after: ProjectInfo) -> Result<(), String> {
    if same_value(&session.prj.info, &after) {
        return Ok(());
    }
    fits(session)?;
    // Made from the project's own field: the op fits.
    let op = TypedOp::set_field(FieldValue::info(session.prj.info.clone()), FieldValue::info(after));
    apply_open(session, op)
}

/// Applies `op` to the edit that stays open. A number that is not finite is refused here: at its commit it would take back
/// the whole edit.
fn apply_open(session: &mut Session, op: TypedOp) -> Result<(), String> {
    match openecraft_core::engine::brings_not_finite(&session.prj, std::slice::from_ref(&op)) {
        Some(why) => Err(why),
        None => session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string()),
    }
}

/// The grid connection as the fields leave it `after` (site, reserve), as an edit that stays open like [`open_info`].
pub fn open_grid(session: &mut Session, after: Grid) -> Result<(), String> {
    if same_value(&session.prj.grid, &after) {
        return Ok(());
    }
    fits(session)?;
    let op = TypedOp::set_field(FieldValue::grid(session.prj.grid.clone()), FieldValue::grid(after));
    apply_open(session, op)
}

/// A click or a choice of the project properties, run by [`project_step`] as one undo step named by its command.
/// None runs a command of the sheets plugin (`set_cover_logo`, `set_default_title_block`): the window works with
/// that plugin switched off, as it did.
#[derive(Clone, Debug, PartialEq)]
pub enum ProjectStep {
    RemoveLogo,
    /// The logo on the cover page above the project name (none) or at a place of its own (the place it has there
    /// now).
    CoverLogo(Option<CoverLogo>),
    /// The title block of the pages that choose none (the standard one by its name).
    TitleBlock(String),
    /// A country or grid operator chosen: the grid connection as the choice leaves it.
    Grid(Box<Grid>),
    Property(PropertyAction),
}

/// Runs the click `step` as one undo step, an edit still open committed first. A step that is refused gives the
/// reason and changes nothing.
pub fn project_step(session: &mut Session, step: ProjectStep) -> Result<(), String> {
    match step {
        ProjectStep::RemoveLogo => edit_copy(session, "remove_project_logo", |prj| {
            prj.info.logo = None;
            Ok(())
        }),
        ProjectStep::CoverLogo(place) => edit_copy(session, "place_cover_logo", |prj| {
            prj.info.cover_logo = place;
            Ok(())
        }),
        ProjectStep::TitleBlock(name) => edit_copy(session, "choose_default_title_block", |prj| openecraft_core::forms::set_default_title_block(prj, &name)),
        ProjectStep::Grid(grid) => edit_copy(session, "set_grid_connection", |prj| {
            prj.grid = *grid;
            Ok(())
        }),
        ProjectStep::Property(action) => {
            let command = match action {
                PropertyAction::Add => "add_project_property",
                PropertyAction::Remove(_) => "remove_project_property",
                PropertyAction::Rename(..) => "rename_project_property",
            };
            edit_copy(session, command, |prj| action.apply(&mut prj.info.properties))
        }
    }
}

/// A page as the page properties drew it: its row and its id. Old files repeat page ids, so an edit is refused
/// where the page of the row has another id, never made on another page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageAt {
    pub index: usize,
    pub id: u64,
}

impl PageAt {
    pub fn of(prj: &Project, index: usize) -> PageAt {
        PageAt { index, id: prj.pages[index].id }
    }

    /// The row of the page in `prj`: refused when it holds another page.
    pub fn find(self, prj: &Project) -> Result<usize, String> {
        prj.pages.get(self.index).filter(|p| p.id == self.id).map(|_| self.index).ok_or_else(|| tr_fmt!("No page with id {}", self.id))
    }
}

/// The fields of a page the page properties edit by typing and dragging, and those the options of report, model
/// view, installation plan and mounting layout pages change.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct PageFields {
    pub name: String,
    pub description: String,
    pub kind: PageKind,
    pub title_block: String,
    pub frame: String,
    pub scale: f32,
    pub generated: bool,
    pub plan: PlanView,
    pub model: ModelView,
    pub report: Option<ReportPart>,
    pub hide_enclosure_info: bool,
    pub hide_scale: bool,
    pub tag_legend_at: Option<[f32; 2]>,
    pub mounting_defaults: openecraft_core::model::MountingDefaults,
    pub mounting_views: Vec<openecraft_core::model::FaceView>,
}

impl PageFields {
    pub fn of(pg: &Page) -> PageFields {
        PageFields {
            name: pg.name.clone(),
            description: pg.description.clone(),
            kind: pg.kind,
            title_block: pg.title_block.clone(),
            frame: pg.frame.clone(),
            scale: pg.scale,
            generated: pg.generated,
            plan: pg.plan.clone(),
            model: pg.model.clone(),
            report: pg.report.clone(),
            hide_enclosure_info: pg.hide_enclosure_info,
            hide_scale: pg.hide_scale,
            tag_legend_at: pg.tag_legend_at,
            mounting_defaults: pg.mounting_defaults.clone(),
            mounting_views: pg.mounting_views.clone(),
        }
    }

    /// A page to draw the controls on: these fields, and the structure, page aspects and lock of `pg` they show;
    /// nothing of its contents.
    pub fn page(&self, pg: &Page) -> Page {
        let mut out = Page::new(pg.id, &self.name, &self.description, self.kind);
        out.title_block = self.title_block.clone();
        out.frame = self.frame.clone();
        out.scale = self.scale;
        out.generated = self.generated;
        out.plan = self.plan.clone();
        out.model = self.model.clone();
        out.report = self.report.clone();
        (out.hide_enclosure_info, out.hide_scale, out.tag_legend_at) = (self.hide_enclosure_info, self.hide_scale, self.tag_legend_at);
        out.mounting_defaults = self.mounting_defaults.clone();
        out.mounting_views = self.mounting_views.clone();
        out.assignment = pg.assignment.clone();
        out.function = pg.function.clone();
        out.installation = pg.installation.clone();
        out.location = pg.location.clone();
        out.other = pg.other.clone();
        out.product = pg.product.clone();
        out.designation = pg.designation.clone();
        out.locked = pg.locked;
        out
    }

    /// Equal, a number that is not a number too.
    pub fn same(&self, other: &PageFields) -> bool {
        same_value(self, other)
    }

    /// Writes into `pg` the fields that differ between `before` and `self`: a field the user did not touch stays as
    /// the page has it.
    fn put_changed(&self, before: &PageFields, pg: &mut Page) {
        macro_rules! put {
            ($($f:ident),*) => {$(if !same_value(&self.$f, &before.$f) {
                pg.$f = self.$f.clone();
            })*};
        }
        put!(name, description, kind, title_block, frame, scale, generated, plan, model, report, hide_enclosure_info, hide_scale, tag_legend_at, mounting_defaults, mounting_views);
    }
}

/// The fields of the page as the controls leave them `after` (drawn from `before`), as an edit that stays open
/// while the user types or drags; the editor commits it when its main window sees no gesture.
pub fn open_page(session: &mut Session, page: PageAt, before: &PageFields, after: &PageFields) -> Result<(), String> {
    if after.same(before) {
        return Ok(());
    }
    let pi = page.find(&session.prj)?;
    fits(session)?;
    let was = session.prj.pages[pi].clone();
    let mut now = was.clone();
    after.put_changed(before, &mut now);
    let ops = if session.prj.pages.iter().filter(|p| p.id == page.id).count() > 1 {
        // Old files repeat page ids: an op by id would land on the first page that holds it, so the project is
        // compared, which sets the pages whole where ids repeat.
        let mut next = Project::clone(&session.prj);
        next.pages[pi] = now;
        openecraft_core::engine::diff(&session.prj, &next)
    } else {
        // The ops of the page alone, found on projects of that page: the project is not copied.
        let one = |pg: Page| Project { pages: vec![pg].into(), ..Project::default() };
        openecraft_core::engine::ctx::page_set_ops(&one(was), &one(now), &[page.id]).ok_or_else(|| tr_fmt!("No page with id {}", page.id))?
    };
    if ops.is_empty() {
        return Ok(());
    }
    session.apply_ops(ops.into_iter().map(Op::Typed).collect()).map_err(|e| e.to_string())
}

/// A click or a choice of the page properties, run by [`page_step`] as one undo step named by its command. The
/// command `set_page` addresses the page by its name, which old files repeat: these steps address it by its row and
/// id.
#[derive(Clone, Debug)]
pub enum PageStep {
    Kind(PageKind),
    /// The title block of the page (empty: the project default).
    TitleBlock(String),
    /// The plot frame of the page (empty: the project default).
    Frame(String),
    /// A scale picked from the list.
    Scale(f32),
    /// The grid size the page keeps (`Page::grid`; 0: none of its own).
    Grid(f32),
    /// Generated by the configurator or kept (off).
    Generated(bool),
    /// The structure of the page; with true the devices of the page move into it.
    Structure(Dt, bool),
    /// The code of a page aspect (checked first; empty: none).
    Aspect(&'static PageAspectKind, String),
    /// What the report page options ask for beyond the page, with the page's report part as the options left it
    /// (`after`, drawn from `before`): both are one step.
    Report { action: ReportAction, before: Box<Option<ReportPart>>, after: Box<Option<ReportPart>> },
}

/// Runs the click `step` on `page` as one undo step, an edit still open committed first (a report action takes it
/// into its step). A page that is gone or
/// another one at its row, a code that is not valid and a report action that fails are refused and change nothing.
pub fn page_step(session: &mut Session, page: PageAt, step: PageStep) -> Result<(), String> {
    let set = |session: &mut Session, command: &str, f: &dyn Fn(&mut Page)| {
        edit_copy(session, command, |prj| {
            let pi = page.find(prj)?;
            f(&mut prj.pages[pi]);
            Ok(())
        })
    };
    match step {
        // A page that becomes no drawing drops its grid size.
        PageStep::Kind(kind) => set(session, "set_page_type", &|pg| pg.set_kind(kind)),
        PageStep::TitleBlock(name) => set(session, "set_page_title_block", &|pg| pg.title_block.clone_from(&name)),
        PageStep::Frame(name) => set(session, "set_page_frame", &|pg| pg.frame.clone_from(&name)),
        PageStep::Scale(scale) => set(session, "set_page_scale", &|pg| pg.scale = scale),
        PageStep::Grid(grid) => set(session, "set_page_grid", &|pg| pg.grid = grid),
        PageStep::Generated(true) => set(session, "set_page_generated", &|pg| pg.generated = true),
        PageStep::Generated(false) => set(session, "set_page_generated", &Page::drop_provenance),
        PageStep::Structure(dt, move_devices) => edit_copy(session, "set_page_structure", |prj| {
            let pi = page.find(prj)?;
            ops::set_page_structure(prj, pi, &dt, move_devices);
            Ok(())
        }),
        PageStep::Aspect(kind, code) => edit_copy(session, "set_page_aspect", |prj| {
            let pi = page.find(prj)?;
            let code = openecraft_core::structure::check_code(kind, &code)?;
            openecraft_core::structure::set_page_aspect(prj, pi, kind, &code);
            Ok(())
        }),
        PageStep::Report { action, before, after } => {
            let command = match action {
                ReportAction::Continue(_) => "continue_report_on_pages",
                ReportAction::Block { .. } => "set_report_block_pages",
                ReportAction::Groups(_) => "set_report_block_groups",
            };
            // The analysis is read while the copy of the project is written: it is put back whatever the step does.
            let an = std::mem::take(&mut session.analysis);
            let next = (|| {
                let mut next = Project::clone(&session.prj);
                let pi = page.find(&next)?;
                if !same_value(&before, &after) {
                    next.pages[pi].report = *after;
                }
                super::report_page_ui::follow_page(&mut next, &an, pi, action)?;
                next.follow_library_ids(&session.prj);
                Ok::<_, String>(next)
            })();
            session.analysis = an;
            let ops = openecraft_core::engine::diff(&session.prj, &next?);
            if ops.is_empty() {
                return Ok(());
            }
            // Not committed first: the page's report typed before (the groups) is part of this step, so one undo takes
            // back the page and its block together.
            session.edit_ops(openecraft_core::engine::Origin::Editor, command, ops.into_iter().map(Op::Typed).collect()).map_err(|e| e.to_string())
        }
    }
}

/// The parts management (database and project parts) as a pane: what the window does, and why an edit was refused.
/// `closed`: no project is open.
pub fn parts_pane(session: &mut Session, copy: &mut ViewCopy, parts_ui: &mut PartsUi, db: &mut PartsDb, closed: bool, ui: &mut egui::Ui) -> (Vec<PartsAction>, Option<String>) {
    parts_ui.no_project = closed;
    parts_ui.marks = crate::parts_ui::part_marks(&session.analysis.issues);
    // Built only for a search, so that an edit does not read the part files.
    // Kept per state, built again when the pane edited the text of a part between commits.
    let narrowing = if parts_ui.filters_project_text() { session.parts_narrowing() } else { None };
    // Drawn on a copy of the project: what the pane changed in the project's parts is an edit that stays open.
    let may_edit = view_may_edit(ui.ctx(), ui.max_rect());
    let actions = parts_ui.manager(ui, db, copy.get(session), narrowing.as_deref());
    (actions, copy.finish(session, may_edit).err())
}

/// The data portal (parts server) as a pane, with the logos of the catalogs (`logos`).
pub fn portal_pane(parts_ui: &mut PartsUi, db: &mut PartsDb, logos: bool, ui: &mut egui::Ui) -> Vec<PartsAction> {
    parts_ui.portal.show_logos = logos;
    parts_ui.portal(ui, db)
}

/// The reports a search finds (all for an empty one), with their titles. They are those of the analysis, which took
/// them from `Plugins::reports_of` once: this is called every frame.
pub fn report_list(session: &Session, query: &str) -> Vec<(ReportId, String)> {
    session.analysis.reports().iter().map(|r| (r, text(&r.title).to_string())).filter(|(r, t)| r.matches(t, query)).map(|(r, t)| (ReportId::new(&r.name), t)).collect()
}

/// Title of a report: from the registry, otherwise of the built-in kind or the name.
pub fn report_title(session: &Session, plugins: &openecraft_api::Plugins, id: ReportId) -> String {
    session.analysis.reports().iter().find(|r| r.name == id.as_str()).or_else(|| plugins.report(id.as_str())).map(|r| text(&r.title).to_string()).unwrap_or_else(|| id.title())
}

/// What the Reports pane asks of the window.
#[derive(Default)]
pub struct ReportsOut {
    /// The page and the item of a row.
    pub jump: Option<(usize, u64)>,
    /// The line of the bill of materials clicked.
    pub probe_row: Option<usize>,
    /// The report whose form is edited.
    pub form: Option<ReportId>,
    /// The Report blocks pane.
    pub blocks: bool,
    /// The report a page is added for.
    pub add_page: Option<ReportId>,
    /// The file to make from the table of a report ([`report_file`]): the report, the working section and whether it is an
    /// Excel file.
    pub export: Option<(ReportId, String, bool)>,
}

/// The table of a report for a file, limited to the working section named `section` (empty: the entire project).
pub fn report_to_export(prj: &Project, an: &openecraft_core::analysis::Analysis, kind: ReportId, section: &str) -> Result<Option<std::sync::Arc<openecraft_core::table::Table>>, String> {
    // A section deleted meanwhile is shown as the entire project.
    let Ok(section) = openecraft_core::working_sections::find(prj, section) else { return Ok(an.report(prj, kind)) };
    openecraft_core::working_sections::limited_report(prj, an, an.reports(), kind, section).map(|t| Some(std::sync::Arc::new(t)))
}

/// The reports whose tables a file of `kind` limited to `section` is made from ([`report_to_export`] limits a table itself).
pub fn tables_to_export(kind: ReportId, section: &str) -> Vec<ReportId> {
    if section.is_empty() { vec![kind] } else { Vec::new() }
}

/// The file of report `kind` with the heading `title`, limited to `section`; it takes the title in the name.
pub fn report_file(prj: &Project, an: &openecraft_core::analysis::Analysis, kind: ReportId, section: &str, title: String, excel: bool) -> Result<Vec<u8>, String> {
    let table = report_to_export(prj, an, kind, section)?.ok_or_else(|| tr_fmt!("Unknown report: {}", kind.as_str()))?;
    Ok(if excel { openecraft_core::xlsx::write(&[(title, table.sheet_rows())]) } else { table.to_csv_bom().into_bytes() })
}

/// The Reports pane: the reports of the registry on the left, the table on the right. `section`: the working section
/// the files are limited to.
#[allow(clippy::too_many_lines)]
pub fn reports_pane(session: &mut Session, plugins: &openecraft_api::Plugins, filter: &mut String, shown: &mut ReportId, section: &mut String, ui: &mut egui::Ui) -> ReportsOut {
    let mut out = ReportsOut::default();
    let mut export = None;
    let mut export_xlsx = None;
    egui::Panel::left("report_list").resizable(true).default_size(220.0).min_size(140.0).frame(egui::Frame::NONE.inner_margin(egui::Margin { right: 6, ..Default::default() })).show(ui, |ui| {
        openecraft_ui::ui_kit::card(ui, |ui| {
            ui.add(egui::TextEdit::singleline(filter).hint_text(tr("Filter…")).desired_width(f32::INFINITY))
                .on_hover_text(tr("Title or standard, e.g. VDE 0100-600"));
            let reports = report_list(session, filter);
            egui::ScrollArea::vertical().id_salt("report_list").auto_shrink([false, false]).show(ui, |ui| {
                for (k, title) in &reports {
                    let here = *shown == *k;
                    if ui.selectable_label(here, title).opens("report", k, here).clicked() {
                        *shown = *k;
                    }
                }
            });
        });
    });
    egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(egui::Margin { left: 6, ..Default::default() })).show(ui, |ui| {
        let kind = *shown;
        let menu = row_menu::actions(ui, "report");
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                openecraft_ui::ui_kit::card_header(ui, &report_title(session, plugins, kind));
                ui.separator();
                if icons::text_button(ui, Icon::Download, tr("Export CSV")).clicked() {
                    export = Some(kind);
                }
                if icons::text_button(ui, Icon::Download, tr("Export Excel")).clicked() {
                    export_xlsx = Some(kind);
                }
                if openecraft_core::working_sections::all(&session.prj).next().is_some() {
                    ui.label(tr("Working section")).on_hover_text(tr("The CSV and Excel files hold only the rows of this working section"));
                    files::section_combo(ui, &session.prj, section);
                }
                if icons::text_button(ui, Icon::FileNew, tr("Insert as report page")).clicked() {
                    out.add_page = Some(kind);
                }
                if icons::text_button(ui, Icon::Forms, tr("Form…")).on_hover_text(tr("Columns, filter, sort order and rows of the report pages")).clicked() {
                    out.form = Some(kind);
                }
                if icons::text_button(ui, Icon::Report, tr("Report blocks…")).on_hover_text(tr("Generate report pages per strip, plug, cable or device")).clicked() {
                    out.blocks = true;
                }
            });
        });
        menu.end_actions(ui.ctx());
        let Some(table) = session.report(kind) else {
            if session.report_pending(kind) {
                ui.spinner();
            } else {
                ui.weak(tr("(no entries)"));
            }
            return;
        };
        openecraft_ui::ui_kit::card(ui, |ui| {
            let headers = table.header_texts();
            let table_columns: Vec<Column> = headers.iter().enumerate().map(|(index, &title)| Column::new(format!("col:{index}"), title)).collect();
            let mut ui_table = Table::new(ui, ("report_table", kind.as_str()), &table_columns);
            if ui_table.fit_all_requested() {
                let sample: Vec<Vec<String>> = (0..table_columns.len()).map(|column| {
                    table.rows.iter().take(500).filter_map(|row| row.get(column)).map(|cell| cell.replace('\n', " ")).collect()
                }).collect();
                ui_table.fit_all_content(ui, |column| sample[column].iter().map(String::as_str));
            } else if let Some(column) = ui_table.auto_size_column() {
                let cells: Vec<_> = table.rows.iter().filter_map(|row| row.get(column)).map(|cell| cell.replace('\n', " ")).collect();
                ui_table.fit_content(ui, column, cells.iter().map(String::as_str));
            }
            // A row is looked up in the bill of materials of the analysis shown: only a table made for it can be clicked.
            let is_bom = kind == ReportKind::BillOfMaterials.into() && session.report_current(kind);
            let bom = if is_bom { openecraft_integration::integration::bom(&session.prj, &session.analysis) } else { Vec::new() };
            let shown = session.probe.shown(&session.prj, &session.analysis, session.page, &bom, &[]);
            // `integration::bom` leaves out the rows without a part: count the lines it keeps before sorting the view.
            let mut line = 0;
            let mut view_rows: Vec<(usize, Option<usize>)> = table.rows.iter().enumerate().map(|(row_index, row)| {
                let index = (is_bom && row.len() > 7 && !row[3].is_empty()).then(|| {
                    line += 1;
                    line - 1
                });
                (row_index, index)
            }).collect();
            if let Some(sort) = ui_table.sort() {
                // The total rows stay at the end.
                let data_rows = table.rows.len().saturating_sub(table.sum_rows);
                view_rows[..data_rows].sort_by(|&(left, _), &(right, _)| {
                    sort.compare(
                        table.rows[left].get(sort.column).map_or("", String::as_str),
                        table.rows[right].get(sort.column).map_or("", String::as_str),
                    )
                });
            }
            let wrap = ui_table.wrap();
            if table.rows.is_empty() {
                ui.weak(tr("(no entries)"));
                return;
            }
            ui_table.show_wrapped(ui, view_rows.len(), |ui, widths, base_height| {
                let font = egui::TextStyle::Body.resolve(ui.style());
                view_rows.iter().map(|&(row_index, _)| {
                    table.rows[row_index].iter().enumerate().fold(base_height, |max_h, (column, cell)| {
                        let Some(&width) = widths.get(column) else { return max_h };
                        max_h.max(wrapped_cell_height(ui, cell, &font, width))
                    })
                }).collect()
            }, |_, _| {}, |row_ui, mut row| {
                let (row_index, index) = view_rows[row.index()];
                let data = &table.rows[row_index];
                let target = table.targets.get(row_index).copied().flatten();
                let menu = row_menu::begin(row_ui, (target, data));
                let here = index.is_some_and(|i| shown.bom.contains(&i));
                for (i, cell) in data.iter().enumerate() {
                    row.col(|ui| {
                        if wrap {
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        }
                        if is_bom && i == 3 {
                            let text = if here { RichText::new(cell).strong() } else { RichText::new(cell) };
                            if ui.selectable_label(here, text).clicked() {
                                out.probe_row = index;
                            }
                        } else if i == 0 && target.is_some() {
                            if ui.link(cell).on_hover_text(cell).offered(tr("Show")).clicked() {
                                out.jump = target;
                            }
                        } else {
                            let label = if wrap {
                                egui::Label::new(cell.as_str()).wrap()
                            } else {
                                egui::Label::new(cell.replace('\n', " ")).truncate()
                            };
                            ui.add(label).on_hover_text(cell);
                        }
                    });
                }
                if data.is_empty() {
                    row.col(|_| {});
                }
                menu.end_at(row_ui, &[row.response().rect]);
            });
        });
    });
    if let Some(kind) = export_xlsx {
        out.export = Some((kind, section.clone(), true));
    }
    if let Some(kind) = export {
        out.export = Some((kind, section.clone(), false));
    }
    out
}

/// What the Page properties pane asks of the window.
#[derive(Default)]
pub struct PagePropertiesOut {
    pub errors: Vec<String>,
    pub ref_action: Option<ref_drawings_ui::RefAction>,
    /// A file to embed in the document page.
    pub choose_document: bool,
    /// The embedded file saved.
    pub save_document: bool,
    /// The page moved to another section.
    pub section: Option<sections_ui::SectionAction>,
}

/// Page properties of the current page, as a tab beside the properties at the right:
/// choosing another page shows its properties. Drawn on a copy of the page's fields: what
/// the user typed or dragged is an edit that stays open (`open_page`), a click or a choice
/// one undo step (`page_step`), both refused when the row holds another page by then.
/// `ref_folder`: where the files of reference drawings are looked for; `grid_editable`: by the rule of the Grid size menu
/// and `set_page --grid`; `read_only`: why the page may not be edited; `mounting_defaults`: what new mounting
/// layout pages get.
#[allow(clippy::too_many_lines)]
pub fn page_properties_pane(session: &mut Session, ref_folder: Option<&std::path::Path>, grid_editable: bool, read_only: Option<&str>, mounting_defaults: &openecraft_core::model::MountingDefaults, ui: &mut egui::Ui) -> PagePropertiesOut {
    let pi = session.page;
    let mut out = PagePropertiesOut::default();
    let mut steps = Vec::new();
    let mut move_to = None;
    let mut edited = None;
    // As the page itself: from the table shown last while the project is analysed again.
    session.draw_analysis(true);
    let report_info = report_page_ui::report_info(&session.prj, &session.analysis, pi);
    session.draw_analysis(false);
    if pi < session.prj.pages.len() {
        let tb_names = openecraft_core::forms::names(&session.prj);
        let page_aspects = session.prj.structures.page_aspects();
        let structures = session.prj.structures.clone();
        let reports = report_list(session, "");
        let levels: Vec<(u64, String)> = session.prj.layout.buildings.iter().flat_map(|b| b.levels.iter().map(move |l| (l.id, format!("{} {}", b.name, l.name)))).collect();
        let sections = (!session.prj.sections.is_empty()).then(|| (sections_ui::section_choices(&session.prj), openecraft_core::sections::of_page(&session.prj, pi)));
        let prj = &session.prj;
        let page = PageAt::of(prj, pi);
        let real = &prj.pages[pi];
        // The copy drawn on keeps no grid size: the row shows the page's own.
        let own_grid = real.own_grid();
        let (empty, document) = (real.is_empty(), real.graphics_ready().map(|g| g.document().map(|doc| (doc.name.clone(), doc.kind().title(), openecraft_core::document::size_text(doc.size())))));
        let before = PageFields::of(real);
        let mut pg = before.page(real);
        let pg = &mut pg;
        let page_title = prj.page_full_name(pg);
        egui::ScrollArea::vertical().id_salt("page_properties").auto_shrink([false, false]).show(ui, |ui| {
            openecraft_ui::ui_kit::identity_header(ui, Icon::PageProperties, &page_title, &pg.kind.label(), None, |_| {});
            if let Some(why) = read_only {
                properties_panel::lock_note(ui, why);
            }
            ui.add_space(6.0);
            openecraft_ui::ui_kit::card(ui, |ui| {
                openecraft_ui::ui_kit::fold_group(ui, "pggeneral", tr("General"), &pg.kind.label(), false, true, |ui| egui::Grid::new("pgprops").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    ui.label(tr("Page name / number"));
                    ui.add(egui::TextEdit::singleline(&mut pg.name).desired_width(ui.available_width().max(140.0)));
                    ui.end_row();
                    move_to = sections.as_ref().and_then(|(choices, current)| sections_ui::section_row(ui, choices, *current, !pg.locked));
                    ui.label(tr("Description"));
                    ui.add(egui::TextEdit::singleline(&mut pg.description).desired_width(ui.available_width().max(140.0)));
                    ui.end_row();
                    ui.label(tr("Page type"));
                    let mut kind = pg.kind;
                    egui::ComboBox::from_id_salt("pgkind").selected_text(kind.label()).show_ui(ui, |ui| {
                        ui.selectable_value(&mut kind, PageKind::Schematic, PageKind::Schematic.label());
                        ui.selectable_value(&mut kind, PageKind::Overview, PageKind::Overview.label());
                        ui.selectable_value(&mut kind, PageKind::Graphic, PageKind::Graphic.label());
                        ui.selectable_value(&mut kind, PageKind::Document, PageKind::Document.label());
                        ui.selectable_value(&mut kind, PageKind::Cover, PageKind::Cover.label());
                        for (k, title) in &reports {
                            ui.selectable_value(&mut kind, PageKind::Report(*k), tr_fmt!("Report: {}", title));
                        }
                        for e in &prj.layout.enclosures {
                            ui.selectable_value(&mut kind, PageKind::Mounting(e.id), tr_fmt!("Mounting layout {}", e.name));
                        }
                        for e in &prj.layout.enclosures {
                            ui.selectable_value(&mut kind, PageKind::Drilling(e.id), tr_fmt!("Drilling pattern {}", e.name));
                        }
                        for e in &prj.layout.enclosures {
                            ui.selectable_value(&mut kind, PageKind::Model(e.id), tr_fmt!("Model view {}", e.name));
                        }
                        // One entry; the level is chosen below with the other options of the plan.
                        if let Some(&(first, _)) = levels.first() {
                            let plan = matches!(kind, PageKind::InstallationPlan(_));
                            if ui.selectable_label(plan, PageKind::InstallationPlan(first).label()).clicked() && !plan {
                                kind = PageKind::InstallationPlan(first);
                            }
                        }
                    });
                    if kind != pg.kind {
                        steps.push(PageStep::Kind(kind));
                    }
                    ui.end_row();
                }).inner);
                openecraft_ui::ui_kit::fold_group(ui, "pgsheet", tr("Sheet"), "", false, true, |ui| egui::Grid::new("pgsheetrows").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    ui.label(tr("Title block"));
                    let mut title_block = pg.title_block.clone();
                    let shown = if title_block.is_empty() { tr("(project default)").to_string() } else { title_block.clone() };
                    egui::ComboBox::from_id_salt("pgtb").selected_text(shown).show_ui(ui, |ui| {
                        ui.selectable_value(&mut title_block, String::new(), tr("(project default)"));
                        for n in &tb_names {
                            ui.selectable_value(&mut title_block, n.clone(), openecraft_canvas::with_standard(prj, "title_block", n, n.clone()));
                        }
                    });
                    if title_block != pg.title_block {
                        steps.push(PageStep::TitleBlock(title_block));
                    }
                    ui.end_row();
                    ui.label(tr("Plot frame"));
                    let mut frame = pg.frame.clone();
                    let shown = if frame.is_empty() { tr("(project default)").to_string() } else { openecraft_core::frame::display_name(&frame) };
                    egui::ComboBox::from_id_salt("pgframe").selected_text(shown).show_ui(ui, |ui| {
                        ui.selectable_value(&mut frame, String::new(), tr("(project default)"));
                        let label = |n: &str| openecraft_canvas::with_standard(prj, "plot_frame", n, openecraft_core::frame::display_name(n));
                        if let Some(n) = super::pages_ui::frame_choices(ui, prj, &frame, label) {
                            frame = n;
                        }
                    });
                    if frame != pg.frame {
                        steps.push(PageStep::Frame(frame));
                    }
                    ui.end_row();
                    if prj.drawn_by_hand(pg) {
                        ui.label(tr("Scale"));
                        ui.horizontal_wrapped(|ui| {
                            let mut scale = pg.scale;
                            egui::ComboBox::from_id_salt("pgscale").selected_text(openecraft_core::graphics::scale_text(scale)).show_ui(ui, |ui| {
                                for s in openecraft_core::graphics::SCALES {
                                    ui.selectable_value(&mut scale, s, openecraft_core::graphics::scale_text(s));
                                }
                            });
                            if scale.to_bits() != pg.scale.to_bits() {
                                steps.push(PageStep::Scale(scale));
                            }
                            ui.add(egui::DragValue::new(&mut pg.scale).range(0.001..=100_000.0).clamp_existing_to_range(false).speed(0.5).prefix("1 : "))
                                .on_hover_text(tr("Real length per millimetre on the page: the sizes of shapes are shown in it, new dimensions measure in it"));
                        });
                        ui.end_row();
                        ui.label(tr("Grid"));
                        if let (_, Some(grid)) = page_grid_field(ui, own_grid, grid_editable) {
                            steps.push(PageStep::Grid(grid));
                        }
                        ui.end_row();
                    }
                }).inner);
                if matches!(pg.kind, PageKind::Mounting(_)) {
                    ui.add_enabled_ui(read_only.is_none(), |ui| mounting_views_ui::page_settings(ui, prj, pg, mounting_defaults));
                } else if matches!(pg.kind, PageKind::Model(_)) {
                    ui.add_enabled_ui(read_only.is_none(), |ui| model_views_ui::page_settings(ui, prj, pg, mounting_defaults));
                }
                if matches!(pg.kind, PageKind::Overview | PageKind::Graphic) || prj.own_cover_layout(pg) {
                    openecraft_ui::ui_kit::hairline(ui);
                    ui.weak(tr("Symbols and wires on this page are drawn but not evaluated (no devices, connections or reports)."));
                } else if !pg.kind.is_drawing() && !empty {
                    openecraft_ui::ui_kit::hairline(ui);
                    ui.colored_label(crate::style::lock(), tr("This page contains schematic content which is not evaluated on non-schematic pages."));
                }
                if pg.generated {
                    openecraft_ui::ui_kit::hairline(ui);
                    let mut generated = true;
                    ui.checkbox(&mut generated, tr("Generated by the configurator"))
                        .on_hover_text(tr("Replaced when the configurator generates again and its rule gives something else; switch off to keep the page"));
                    if !generated {
                        steps.push(PageStep::Generated(false));
                    }
                }
            });
            let has_kind_card = matches!(pg.kind, PageKind::InstallationPlan(_) | PageKind::Model(_) | PageKind::Document) || report_info.is_some();
            if has_kind_card {
                ui.add_space(6.0);
                openecraft_ui::ui_kit::card(ui, |ui| {
                    if let PageKind::InstallationPlan(level) = pg.kind {
                        plan_page_options(ui, pg, &prj.layout, level);
                    }
                    model_page_options(ui, pg, &prj.layout);
                    let report_before = pg.report.clone();
                    if let Some(action) = report_info.as_ref().and_then(|info| report_page_ui::report_page_options(ui, pg, info)) {
                        // The report part goes with the action into one step, not into the edit that stays open.
                        let after = std::mem::replace(&mut pg.report, report_before.clone());
                        steps.push(PageStep::Report { action, before: Box::new(report_before), after: Box::new(after) });
                    }
                    if pg.kind == PageKind::Document {
                        ui.horizontal_wrapped(|ui| {
                            // Painted every frame: never waits for the drawn fields, shows the file once they are loaded.
                            match &document {
                                Some(Some((name, kind, size))) => {
                                    ui.label(RichText::new(name).strong());
                                    ui.weak(format!("{kind}, {size}"));
                                    if ui.button(tr("Save file…")).clicked() {
                                        out.save_document = true;
                                    }
                                }
                                Some(None) => {
                                    ui.weak(tr("No document embedded"));
                                }
                                None => {}
                            }
                            if ui.button(tr("Choose file…")).on_hover_text(tr("Embeds the file in the project (replaces the current one)")).clicked() {
                                out.choose_document = true;
                            }
                        });
                    }
                });
            }
            ui.add_space(6.0);
            openecraft_ui::ui_kit::card(ui, |ui| {
                openecraft_ui::ui_kit::fold_group(ui, "pgstructure", tr("Structure"), &page_title, false, true, |ui| {
                    let label_width = identifier_label_width(ui, pg, &page_aspects, &structures);
                    if let Some((dt, move_devices)) = page_structure_ui(ui, pg, pi, &page_aspects, &structures, label_width) {
                        steps.push(PageStep::Structure(dt, move_devices));
                    }
                    if let Some((kind, code)) = page_aspects_ui(ui, pg, pi, &structures, label_width) {
                        steps.push(PageStep::Aspect(kind, code));
                    }
                });
            });
            ui.add_space(6.0);
            openecraft_ui::ui_kit::card(ui, |ui| {
                out.ref_action = ref_drawings_ui::section(ui, prj, openecraft_core::ref_drawing::Owner::Page(pi), ref_folder);
            });
        });
        edited = Some((page, before, PageFields::of(pg)));
    }
    if let Some((page, before, after)) = edited {
        if let Err(e) = open_page(session, page, &before, &after) {
            out.errors.push(e);
        }
        for step in steps {
            if let Err(e) = page_step(session, page, step) {
                out.errors.push(e);
            }
        }
    }
    out.section = move_to.map(|id| sections_ui::SectionAction::MovePage(pi, id));
    out
}

/// The field *Grid* of the page properties: the grid size the page keeps (`own`, none: the user's applies), changed only
/// where the page may be edited (`editable`). Gives the response of its combo box and the size chosen (0: none of its
/// own), if one other than `own` was.
pub fn page_grid_field(ui: &mut egui::Ui, own: Option<f32>, editable: bool) -> (egui::Response, Option<f32>) {
    let shown = |g: f32| if g > 0.0 { format!("{g} mm") } else { tr("(your grid size)").to_string() };
    let own = own.unwrap_or(0.0);
    let mut chosen = own;
    let r = ui.add_enabled_ui(editable, |ui| {
        egui::ComboBox::from_id_salt("pggrid").selected_text(shown(own)).show_ui(ui, |ui| {
            ui.selectable_value(&mut chosen, 0.0, shown(0.0));
            for g in Page::GRIDS {
                ui.selectable_value(&mut chosen, g, shown(g));
            }
        }).response.on_hover_text(tr("A grid size the page keeps as its own; (your grid size): the page uses yours"))
    }).inner;
    (r, (chosen != own).then_some(chosen))
}

#[cfg(test)]
mod tests;
