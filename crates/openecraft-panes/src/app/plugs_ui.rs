//! Plugs window: the pin-out of a plug on the mating faces of its pin and socket side,
//! the pins in plug order with both sides, the pin count of the plug parts and unused
//! pins, the definition of the plug with its pins and contacts.

use openecraft_ui::icons::{self, Icon};
use openecraft_i18n::{tr, tr_fmt};
use super::remote_ui::kept;
use crate::session::Session;
use openecraft_api::Plugins;
use crate::editor::{EguiDraw, Palette, PlacePayload};
use super::navigator::free_entry;
use openecraft_core::collab::ReadOnly;
use openecraft_core::model::Project;
use openecraft_core::pinout::{self, Pinout, Side};
use openecraft_core::plugs;
use openecraft_core::symbols::PinKind;
use egui::{pos2, vec2, RichText};
use std::sync::Arc;

#[derive(Default)]
pub struct PlugsUi {
    pub open: bool,
    pub plug: String,
    /// Pin designation under the pointer (face or table), drawn emphasised.
    pub hover: Option<String>,
    /// The tag of a plug to define.
    pub new_plug: String,
    /// The designations of pins to add to the definition.
    pub new_pins: String,
    /// The number of a housing to add.
    pub housing: String,
}

/// A command of the pane with its arguments.
type Command = (&'static str, serde_json::Value);

/// Width of a face in drawing millimetres (as in the SVG export).
pub const FACE_MM: f32 = 60.0;

pub fn kind_text(kinds: &[PinKind]) -> String {
    let mut v: Vec<&str> = Vec::new();
    for k in kinds {
        let t = match k {
            PinKind::Pair => tr("pin and socket"),
            PinKind::Male => tr("male"),
            PinKind::Female => tr("female"),
        };
        if !v.contains(&t) {
            v.push(t);
        }
    }
    v.join(", ")
}

/// Details of a pin seen from one side, for the tooltip.
pub fn pin_details(ui: &mut egui::Ui, po: &Pinout, i: usize, side: Side) {
    let fp = &po.pins[i];
    ui.label(RichText::new(tr_fmt!("{}: pin {}", po.plug, fp.label)).strong());
    if !fp.used() {
        ui.weak(tr("spare"));
        return;
    }
    let end = fp.end(side);
    egui::Grid::new("pin_details").num_columns(2).spacing([8.0, 2.0]).show(ui, |ui| {
        for (k, v) in [(tr("Potential"), &fp.potential), (side.title(), &end.targets), (tr("Wire colour"), &end.color), (tr("Cable core"), &end.core), (tr("Function text"), &fp.function_text)] {
            if !v.is_empty() {
                ui.weak(k);
                ui.label(v.as_str());
                ui.end_row();
            }
        }
    });
}

/// Draws the face of one side; returns the pin under the pointer and whether it was clicked.
pub fn face_view(ui: &mut egui::Ui, po: &Pinout, side: Side, width: f32, highlight: Option<usize>) -> (Option<usize>, bool) {
    let (fw, fh) = po.face.outline.size();
    let h_mm = (FACE_MM * fh / fw.max(1.0)).clamp(FACE_MM * 0.35, FACE_MM);
    let zoom = width / (FACE_MM + 8.0);
    let size = vec2(width, (h_mm + 8.0) * zoom);
    let (resp, painter) = ui.allocate_painter(size, egui::Sense::click());
    let pal = Palette::new(ui.visuals().dark_mode);
    painter.rect_filled(resp.rect, 4.0, pal.paper);
    let scale = pinout::fit_scale(po, FACE_MM, h_mm);
    let centre = openecraft_core::geom::p((FACE_MM + 8.0) / 2.0, (h_mm + 8.0) / 2.0);
    let mut d = EguiDraw { painter: &painter, origin: resp.rect.min, zoom, pal: &pal, force: None, mirror: None, textures: None, links: Vec::new() };
    pinout::draw_face(&mut d, po, side, centre, scale, highlight);
    let hovered = resp.hover_pos().and_then(|pos| {
        let q = pos2((pos.x - resp.rect.min.x) / zoom, (pos.y - resp.rect.min.y) / zoom);
        pinout::pin_points(po, side, centre, scale).into_iter().find(|(_, c, r)| (q.x - c.x).hypot(q.y - c.y) <= r * 1.25).map(|(i, _, _)| i)
    });
    let clicked = resp.clicked();
    if let Some(i) = hovered {
        resp.on_hover_ui(|ui| pin_details(ui, po, i, side));
    }
    (hovered, clicked)
}

/// What the pane asks of the app after drawing.
#[derive(Default, Debug, PartialEq)]
pub struct PlugsOut {
    /// Show the plug diagram report.
    pub diagram: bool,
    /// Select the item (page, id).
    pub jump: Option<(usize, u64)>,
    /// A pin of the definition without a symbol, placed with the next click into the page.
    pub place: Option<PlacePayload>,
    /// What a command of the pane refused.
    pub error: Option<String>,
}

/// A text field that hands its text over when it is left, not at every key; Escape gives it up.
fn text_field(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, current: &str, width: f32) -> Option<String> {
    let id = ui.make_persistent_id(id);
    let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| current.to_string());
    let field = ui.add(egui::TextEdit::singleline(&mut text).desired_width(width));
    if field.changed() {
        ui.data_mut(|d| d.insert_temp(id, text.clone()));
    }
    if field.has_focus() {
        return None;
    }
    ui.data_mut(|d| d.remove::<String>(id));
    let given_up = ui.input(|i| i.key_pressed(egui::Key::Escape));
    (field.lost_focus() && !given_up && text != current).then_some(text)
}

pub fn side_text(side: PinKind) -> &'static str {
    match side {
        PinKind::Pair => tr("Pins and sockets"),
        PinKind::Male => tr("Pins (male)"),
        PinKind::Female => tr("Sockets (female)"),
    }
}

/// Defines a new plug, which needs no placed pin.
fn new_plug(ui: &mut egui::Ui, st: &mut PlugsUi) -> Option<Command> {
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("New plug"));
        let field = ui.add(egui::TextEdit::singleline(&mut st.new_plug).hint_text("-X10").desired_width(90.0));
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let tag = st.new_plug.trim().to_string();
        let clicked = ui.add_enabled(!tag.is_empty(), egui::Button::new(tr("Define"))).clicked();
        (!tag.is_empty() && (clicked || entered)).then(|| ("define_plug", serde_json::json!({ "plug": tag })))
    })
    .inner
}

/// The definition of `plug`: what it is, its side, text and housing, and pins to add; without one a
/// button that makes it of the placed pins.
fn definition_card(ui: &mut egui::Ui, st: &mut PlugsUi, def: Option<&plugs::PlugDef>, plug: &str) -> Option<Command> {
    use serde_json::json;
    let mut command = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(tr("Definition")).strong());
        let Some(def) = def else {
            if ui.button(tr("Define")).on_hover_text(tr("Makes a definition of the placed pins: the plug then exists without them, and its pins can carry contacts")).clicked() {
                command = Some(("define_plug", json!({ "plug": plug })));
            }
            return;
        };
        egui::ComboBox::from_id_salt("plug_kind").selected_text(def.kind.title()).show_ui(ui, |ui| {
            for k in plugs::PlugKind::ALL {
                if ui.selectable_label(k == def.kind, k.title()).clicked() && k != def.kind {
                    command = Some(("define_plug", json!({ "plug": plug, "kind": k.code() })));
                }
            }
        });
        egui::ComboBox::from_id_salt("plug_side").selected_text(side_text(def.side)).show_ui(ui, |ui| {
            for (side, code) in [(PinKind::Pair, "both"), (PinKind::Male, "male"), (PinKind::Female, "female")] {
                if ui.selectable_label(side == def.side, side_text(side)).clicked() && side != def.side {
                    command = Some(("define_plug", json!({ "plug": plug, "side": code })));
                }
            }
        });
        ui.label(tr("Function text"));
        if let Some(text) = text_field(ui, ("plug_text", plug), &def.text, 160.0) {
            command = Some(("define_plug", json!({ "plug": plug, "function_text": text })));
        }
        ui.separator();
        if ui.button(tr("Delete")).on_hover_text(tr("Delete the plug from the whole project: its symbols on all pages, its places in the panel layout and its parts")).clicked() {
            command = Some(("delete_device", json!({ "tag": plug })));
        }
    });
    if def.is_none() {
        return command;
    }
    ui.horizontal_wrapped(|ui| {
        ui.add(egui::TextEdit::singleline(&mut st.housing).hint_text(tr("Part number")).desired_width(140.0));
        if ui.add_enabled(!st.housing.trim().is_empty(), egui::Button::new(tr("Add housing"))).clicked() {
            command = Some(("define_plug", json!({ "plug": plug, "part": st.housing.trim() })));
        }
        if ui.button(tr("Pins of the housing")).on_hover_text(tr("Adds the pins of the function definitions of the housing that the plug lacks")).clicked() {
            command = Some(("add_plug_pins", json!({ "plug": plug })));
        }
        ui.separator();
        ui.add(egui::TextEdit::singleline(&mut st.new_pins).hint_text("1, 2, PE").desired_width(110.0));
        if ui.add_enabled(!st.new_pins.trim().is_empty(), egui::Button::new(tr("Add pins"))).clicked() {
            command = Some(("add_plug_pins", json!({ "plug": plug, "pins": st.new_pins })));
        }
    });
    command
}

/// The plug of another tag `plug` mates with: another choice couples it, *none* uncouples it. Both plugs change, so
/// one that working sections keep off is not offered.
fn counterpart_box(ui: &mut egui::Ui, prj: &Project, tags: &[String], plug: &str, sections: &[Arc<ReadOnly>]) -> Option<Command> {
    let now = plugs::counterpart(prj, plug);
    let coupled = prj.plugs.get(plug).is_some_and(|d| d.mate.is_some());
    let why = |tag: &str| kept(sections, |l| l.device(tag));
    let why_pair = |tag: &str, other: Option<&str>| why(tag).or_else(|| other.and_then(why));
    let shut = why_pair(plug, now.as_deref());
    let mut command = None;
    ui.label(tr("Counterpart"));
    let shown = now.as_deref().unwrap_or(if coupled { "?" } else { tr("none") });
    let field = ui.add_enabled_ui(shut.is_none(), |ui| {
        egui::ComboBox::from_id_salt("plug_counterpart").selected_text(shown).show_ui(ui, |ui| {
            if ui.selectable_label(!coupled, tr("none")).clicked() && coupled {
                command = Some(("uncouple_plugs", serde_json::json!({ "plug": plug })));
            }
            for t in tags.iter().filter(|t| *t != plug) {
                let shut = why_pair(t, plugs::counterpart(prj, t).as_deref());
                let choice = ui.add_enabled(shut.is_none(), egui::Button::selectable(now.as_ref() == Some(t), t)).on_disabled_hover_text(shut.unwrap_or_default());
                if choice.clicked() {
                    command = Some(("couple_plugs", serde_json::json!({ "plug": plug, "counterpart": t })));
                }
            }
        });
    });
    field.response.on_hover_text(tr("The plug with another tag whose pins of the same designation mate with those of this plug")).on_disabled_hover_text(shut.unwrap_or_default());
    command
}

/// The mating faces of the plug: the pin under the pointer and the place of the one clicked.
fn pinout_card(ui: &mut egui::Ui, po: &pinout::Pinout, highlight: Option<usize>) -> (Option<String>, Option<(usize, u64)>) {
    let (mut hover, mut jump) = (None, None);
    openecraft_ui::ui_kit::card(ui, |ui| {
        egui::CollapsingHeader::new(RichText::new(tr("Pin-out")).strong()).id_salt("pinout").default_open(true).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                match &po.layout {
                    Some(l) => ui.label(tr_fmt!("Pin layout: {}", l.text())),
                    None => ui.weak(tr("No pin layout in the technical data of the part: the pins are shown in a row (Pin layout: circle 4, circle 7+1, row 8, zigzag 10, grid 2x8+PE, dsub 9).")),
                };
                if !po.coding.is_empty() {
                    ui.separator();
                    ui.label(tr_fmt!("Coding: {}", po.coding));
                }
            });
            let width = ((ui.available_width() - 12.0) / 2.0).clamp(120.0, 320.0);
            ui.horizontal_top(|ui| {
                for side in [Side::Pin, Side::Socket] {
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        let (h, clicked) = face_view(ui, po, side, width, highlight);
                        if let Some(i) = h {
                            hover = Some(po.pins[i].label.clone());
                            if clicked {
                                jump = po.pins[i].pins.first().map(|p| (p.page, p.id));
                            }
                        }
                        ui.vertical_centered(|ui| ui.label(side.title()));
                    });
                }
            });
            ui.weak(tr("Seen on the mating faces; the colours are those of the wires and cable cores at the pins."));
        });
    });
    (hover, jump)
}

/// The cells of a pin of the definition without a symbol, which can be dragged into the page.
fn open_row(ui: &mut egui::Ui, prj: &Project, plug: &str, r: &plugs::Row, kind: PinKind, shut: Option<&str>) -> (Option<Command>, Option<PlacePayload>) {
    let (mut edit, mut place) = (None, None);
    ui.label("");
    if let Some(new) = ui.add_enabled_ui(shut.is_none(), |ui| text_field(ui, ("plug_pin", plug, &r.label), &r.label, 50.0)).inner {
        edit = Some(("rename_plug_pin", serde_json::json!({ "plug": plug, "pin": r.label, "new": new })));
    }
    let payload = PlacePayload { symbol: plugs::pin_symbol(kind), tag: plug.to_string(), label: r.label.clone(), pins: Vec::new() };
    if free_entry(ui, ("plug_open", plug, &r.label), payload.clone(), tr_fmt!("Not placed: {}", kind_text(&[kind])), shut) {
        place = Some(payload);
    }
    for text in [&r.socket, &r.pin, &r.potential] {
        ui.label(text);
    }
    for _ in 0..3 {
        ui.label("");
    }
    let edit = edit.or(contact_cells(ui, prj, plug, &r.label, shut));
    (edit, place)
}

/// Why the pins of a plug, whose rows are `rows`, may not be sorted, and why each may not be moved: a new place is written on
/// the page of its symbols, and on those of pins without one. Nothing is asked without `sections`.
fn kept_order(prj: &Project, rows: &[plugs::Row], sections: &[Arc<ReadOnly>]) -> (Option<String>, Vec<Option<String>>) {
    if sections.is_empty() {
        return Default::default();
    }
    let pins: Vec<((usize, usize), usize)> = rows.iter().enumerate().flat_map(|(i, r)| r.pins.iter().map(move |p| ((p.page, p.sym), i))).collect();
    let (places, units): (Vec<_>, Vec<_>) = pins.into_iter().unzip();
    let mut moves = vec![None; rows.len()];
    for l in sections {
        for (why, i) in l.moves(prj, &places, &units).into_iter().zip(&units).filter_map(|(why, i)| Some((why?, *i))) {
            moves[i].get_or_insert_with(|| why.to_string());
        }
    }
    (kept(sections, |l| l.sorts(prj, &places)).map(str::to_string), moves)
}

/// `sections`: what working sections keep off the project, with the reason.
pub fn plugs_pane(session: &mut Session, plugins: &Plugins, st: &mut PlugsUi, sections: &[Arc<ReadOnly>], ui: &mut egui::Ui) -> PlugsOut {
    let tags = plugs::plug_tags(&session.prj);
    if !tags.contains(&st.plug) {
        st.plug = tags.first().cloned().unwrap_or_default();
    }
    let plug = st.plug.clone();
    let rows = plugs::rows(&session.prj, &plug, &session.analysis.netlist, &session.analysis.open);
    let (no_sort, no_move) = kept_order(&session.prj, &rows, sections);
    let shut = kept(sections, |l| l.device(&plug).or_else(|| l.symbols(&plug)));
    let po = pinout::pinout(&session.prj, &plug, &session.analysis.netlist, &session.analysis.open, &session.analysis.connections);
    let capacity = plugs::capacity(&session.prj, &plug);
    let used = rows.iter().filter(|r| !r.pins.is_empty()).count();
    let highlight = st.hover.as_ref().and_then(|l| po.pins.iter().position(|p| &p.label == l));
    let definition = plugs::definition(&session.prj, &plug).cloned();
    let (mut sort, mut moved, mut jump, mut diagram, mut hover, mut place) = (false, None, None, false, None, None);
    let mut edit: Option<Command> = None;
    ui.scope(|ui| {
        edit = new_plug(ui, st);
        if tags.is_empty() {
            ui.weak(tr("No plugs: define one here or place plug pins (symbol group Plugs) in a schematic."));
            return;
        }
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Plug"));
                egui::ComboBox::from_id_salt("plug").selected_text(&plug).show_ui(ui, |ui| {
                    for t in &tags {
                        ui.selectable_value(&mut st.plug, t.clone(), t);
                    }
                });
                ui.separator();
                edit = edit.take().or(counterpart_box(ui, &session.prj, &tags, &plug, sections));
                ui.separator();
                sort = ui.add_enabled(no_sort.is_none(), egui::Button::new(tr("Sort by designation"))).on_disabled_hover_text(no_sort.as_deref().unwrap_or_default()).clicked();
                diagram = icons::text_button(ui, Icon::Report, tr("Plug diagram")).clicked();
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(match capacity {
                    Some(n) => tr_fmt!("{} of {} pins used", used, n),
                    None => tr_fmt!("{} pins used", used),
                });
                ui.separator();
                if po.parts.is_empty() {
                    ui.weak(tr("No parts: assign the housings in the properties of a pin (parts with the function Plug pin give the pin count)."));
                } else {
                    ui.label(tr_fmt!("Parts: {}", po.parts.iter().map(|p| p.0.as_str()).collect::<Vec<_>>().join(", ")));
                }
            });
        });
        egui::ScrollArea::vertical().id_salt("plugs_pane").auto_shrink([false, false]).show(ui, |ui| {
            openecraft_ui::ui_kit::card(ui, |ui| {
                let card = ui.add_enabled_ui(shut.is_none(), |ui| definition_card(ui, st, definition.as_ref(), &plug));
                card.response.on_disabled_hover_text(shut.unwrap_or_default());
                edit = edit.take().or(card.inner);
            });
            ui.add_space(6.0);
            (hover, jump) = pinout_card(ui, &po, highlight);
            ui.add_space(6.0);
            openecraft_ui::ui_kit::card(ui, |ui| {
                egui::ScrollArea::horizontal().id_salt("plugpins_scroll").auto_shrink([false, true]).show(ui, |ui| {
                    egui::Grid::new("plugpins").striped(true).num_columns(if definition.is_some() { 11 } else { 9 }).spacing([10.0, 4.0]).show(ui, |ui| {
                        for h in ["", tr("Pin"), tr("Symbols"), tr("Socket side"), tr("Pin side"), tr("Potential"), tr("Cable core"), tr("Function text"), tr("Location")] {
                            ui.label(RichText::new(h).strong());
                        }
                        if definition.is_some() {
                            ui.label(RichText::new(tr("Contacts")).strong());
                        }
                        ui.end_row();
                        // The place among the placed pins, which alone are moved.
                        let order = plugs::designations(&session.prj, &plug);
                        let placed = order.len();
                        for (at, r) in rows.iter().enumerate() {
                            let i = order.iter().position(|l| *l == r.label).unwrap_or_default();
                            let defined = definition.as_ref().is_some_and(|d| d.pins.contains_key(&r.label));
                            let emphasised = st.hover.as_deref() == Some(r.label.as_str());
                            let label = if emphasised { RichText::new(&r.label).monospace().strong().underline() } else { RichText::new(&r.label).monospace() };
                            if let (true, Some(kind)) = (r.pins.is_empty(), r.open) {
                                let (command, dragged) = open_row(ui, &session.prj, &plug, r, kind, shut);
                                edit = edit.take().or(command);
                                place = place.take().or(dragged);
                                ui.end_row();
                                continue;
                            }
                            if r.pins.is_empty() {
                                ui.label("");
                                if ui.label(label.weak()).hovered() {
                                    hover = Some(r.label.clone());
                                }
                                ui.label("");
                                ui.weak(tr("spare"));
                                ui.end_row();
                                continue;
                            }
                            ui.horizontal(|ui| {
                                if let Some(why) = no_move.get(at).and_then(Option::as_ref) {
                                    ui.label(RichText::new("🔒").color(crate::style::lock())).on_hover_text(why);
                                    return;
                                }
                                if ui.add_enabled_ui(i > 0, |ui| icons::button(ui, Icon::ChevronUp, tr("Move up"))).inner.clicked() {
                                    moved = Some((i, true));
                                }
                                if ui.add_enabled_ui(i + 1 < placed, |ui| icons::button(ui, Icon::ChevronDown, tr("Move down"))).inner.clicked() {
                                    moved = Some((i, false));
                                }
                            });
                            if ui.label(label).hovered() {
                                hover = Some(r.label.clone());
                            }
                            ui.label(kind_text(&r.pins.iter().map(|p| p.kind).collect::<Vec<_>>()));
                            ui.label(&r.socket);
                            ui.label(&r.pin);
                            ui.label(&r.potential);
                            let cores: Vec<&str> = po.pins.iter().filter(|p| p.label == r.label).flat_map(|p| [p.pin.core.as_str(), p.socket.core.as_str()]).filter(|c| !c.is_empty()).collect();
                            ui.label(cores.join(", "));
                            ui.label(&r.function_text);
                            if ui.link(&r.location).clicked() {
                                jump = r.pins.first().map(|p| (p.page, p.id));
                            }
                            if defined {
                                edit = edit.take().or(contact_cells(ui, &session.prj, &plug, &r.label, shut));
                            }
                            ui.end_row();
                        }
                    });
                });
            });
        });
    });
    st.hover = hover;
    // Through the commands, so the steps are typed; the designations as they are, no
    // `before` for the end.
    let command = if let Some(edit) = edit {
        Some(edit)
    } else if sort {
        Some(("sort_plug_pins", serde_json::json!({ "plug": plug })))
    } else {
        moved
            .and_then(|(i, up)| plugs::step(&session.prj, &plug, i, up))
            .map(|(pin, before)| ("move_plug_pin", super::plugins_ui::move_args(serde_json::json!({ "plug": plug, "pin": pin }), before)))
    };
    let mut error = None;
    if let Some((name, args)) = command {
        match super::plugins_ui::run_named(session, plugins, name, args.clone()) {
            // What was typed is used up; the plug defined is shown.
            Ok(_) if name == "define_plug" => {
                st.plug = args["plug"].as_str().unwrap_or_default().to_string();
                st.new_plug.clear();
                st.housing.clear();
            }
            Ok(_) if name == "add_plug_pins" => st.new_pins.clear(),
            Ok(_) => {}
            Err(e) => error = Some(e),
        }
    }
    PlugsOut { diagram, jump, place, error }
}

/// The contacts on a defined pin, their numbers separated by commas, and a button that takes the
/// pin out of the definition.
fn contact_cells(ui: &mut egui::Ui, prj: &Project, plug: &str, label: &str, shut: Option<&str>) -> Option<Command> {
    let mut command = None;
    let contacts = plugs::contacts(prj, plug, label).join(", ");
    if let Some(parts) = ui.add_enabled_ui(shut.is_none(), |ui| text_field(ui, ("plug_contacts", plug, label), &contacts, 140.0)).inner {
        command = Some(("set_plug_contacts", serde_json::json!({ "plug": plug, "pins": label, "parts": parts })));
    }
    if ui.add_enabled_ui(shut.is_none(), |ui| icons::button(ui, Icon::Delete, tr("Remove the pin from the definition"))).inner.clicked() {
        command = Some(("remove_plug_pins", serde_json::json!({ "plug": plug, "pins": label })));
    }
    command
}

#[cfg(test)]
mod tests;
