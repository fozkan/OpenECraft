//! Plugs window: the pin-out of a plug on the mating faces of its pin and socket side,
//! the pins in plug order with a line for each side, the pin count of the plug parts and unused
//! pins, the definition of the plug with its pins and contacts.

use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::Offered;
use openecraft_i18n::{tr, tr_fmt, Lang};
use super::member_numbers_ui::{self, CardOut, NumberingUi};
use super::pane_views::{self, PaneViews};
use super::plc_pane::PlacesOut;
use super::plug_sides_ui::{can_store, columns_menu, columns_of, Lines};
use super::remote_ui::{kept, Answers};
use crate::session::Session;
use openecraft_api::Plugins;
use crate::editor::{EguiDraw, Palette, PlacePayload};
use openecraft_core::collab::ReadOnly;
use openecraft_core::forms::{ReportColumn, ReportRoot};
use openecraft_core::member_order::{Move, SortBy};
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
    /// The marked pins and their numbering.
    pub numbering: NumberingUi,
    shown: Option<Arc<Shown>>,
    answers: Answers,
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

/// The clicks of the pane that change the plug.
#[derive(Default)]
struct Clicks {
    sort: Option<SortBy>,
    /// Where the marked pins go.
    ends: Option<Move>,
    /// What the card that numbers by rule asks for.
    number: Option<CardOut>,
    /// The pin at a place among the placed ones moved by its arrows, up or down.
    moved: Option<(usize, bool)>,
}

/// The command of a click with its parameters, so that the step is typed; the designations as they
/// are, no `before` for the end.
fn command_of(session: &Session, plug: &str, st: &NumberingUi, clicks: Clicks) -> Option<Command> {
    use member_numbers_ui::{args, move_marked_args};
    if let Some(by) = clicks.sort {
        return Some(("sort_plug_pins", serde_json::json!({ "plug": plug, "by": by.key() })));
    }
    if let Some(to) = clicks.ends {
        return Some(("move_plug_pins", move_marked_args("plug", plug, &st.ids(), to)));
    }
    if let Some(number) = clicks.number {
        return Some(match number {
            CardOut::Assign => ("number_plug_pins", args("plug", plug, &st.ids(), &st.rule)),
            CardOut::Scheme(args) => ("set_member_numbering", args),
        });
    }
    let (i, up) = clicks.moved?;
    let (pin, before) = plugs::step(&session.prj, plug, i, up)?;
    Some(("move_plug_pin", super::plugins_ui::move_args(serde_json::json!({ "plug": plug, "pin": pin }), before)))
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

/// What the pane shows of a plug, made once for each state of the project ([`Shown::is_of`]).
struct Shown {
    /// The generation of the project, its analysis, the language, the plug asked for and the columns.
    of: (u64, u64, Lang, String, Vec<ReportColumn>),
    /// The tags of all plugs.
    tags: Vec<String>,
    /// The plug shown; empty without one.
    plug: String,
    rows: Vec<plugs::Row>,
    /// The sides of its pins and of those of the plug coupled with it.
    lines: Lines,
    /// The placed pins in plug order, which alone are moved.
    order: Vec<String>,
    /// A symbol of each of the placed pins, by which they are marked.
    ids: Vec<u64>,
    po: Pinout,
    capacity: Option<usize>,
    definition: Option<plugs::PlugDef>,
}

impl Shown {
    fn new(session: &Session, plug: &str, columns: &[ReportColumn]) -> Shown {
        let (prj, an) = (&session.prj, &session.analysis);
        let tags = plugs::plug_tags(prj);
        let of = (prj.generation(), an.id, openecraft_i18n::lang(), plug.to_string(), columns.to_vec());
        let plug = if tags.iter().any(|t| t == plug) { plug.to_string() } else { tags.first().cloned().unwrap_or_default() };
        let rows = plugs::rows(prj, &plug, an.drawn(prj), &an.open);
        Shown {
            of,
            ids: rows.iter().filter_map(|r| r.pins.first()).map(|p| p.id).collect(),
            rows,
            lines: Lines::new(prj, columns, &openecraft_view::side_rows(prj, an, &plug)),
            order: plugs::designations(prj, &plug),
            po: pinout::pinout(prj, &plug, an.drawn(prj), &an.open, &an.connections),
            capacity: plugs::capacity(prj, &plug),
            definition: plugs::definition(prj, &plug).cloned(),
            tags,
            plug,
        }
    }

    fn is_of(&self, session: &Session, plug: &str, columns: &[ReportColumn]) -> bool {
        (self.of.0, self.of.1, self.of.2) == (session.prj.generation(), session.analysis.id, openecraft_i18n::lang()) && self.of.3 == plug && self.of.4 == columns
    }

    /// Whether the row `r` is marked, by any of its symbols.
    fn marked(&self, st: &NumberingUi, r: &plugs::Row) -> bool {
        r.pins.iter().any(|p| st.marked.contains(&p.id))
    }

    /// Why the marked pins, which move together, stay in their places. `no_move`: why each row may not be moved.
    fn marked_kept<'a>(&self, st: &NumberingUi, no_move: &'a [Option<String>]) -> Option<&'a str> {
        self.rows.iter().zip(no_move).filter(|(r, _)| self.marked(st, r)).find_map(|(_, why)| why.as_deref())
    }

    /// Whether line `i` is the first of its pin, which holds what is asked of the whole pin.
    fn first_of_pin(&self, i: usize) -> bool {
        let of = |s: &openecraft_view::PlugSide| (s.row.plug.clone(), s.row.label.clone());
        !self.lines.sides[..i].iter().rev().take(2).any(|s| of(s) == of(&self.lines.sides[i]))
    }
}

/// Why the pins of a plug, whose rows are `rows`, may not be sorted, and why each may not be moved: a new place is written on
/// the page of its symbols, and on those of pins without one. The first answer is that of sorting.
fn kept_order(prj: &Project, rows: &[plugs::Row], sections: &[Arc<ReadOnly>]) -> Vec<Option<String>> {
    let pins: Vec<((usize, usize), usize)> = rows.iter().enumerate().flat_map(|(i, r)| r.pins.iter().map(move |p| ((p.page, p.sym), i))).collect();
    let (places, units): (Vec<_>, Vec<_>) = pins.into_iter().unzip();
    let mut moves = vec![None; rows.len() + 1];
    for l in sections {
        for (why, i) in l.moves(prj, &places, &units).into_iter().zip(&units).filter_map(|(why, i)| Some((why?, *i))) {
            moves[i + 1].get_or_insert_with(|| why.to_string());
        }
    }
    moves[0] = kept(sections, |l| l.sorts(prj, &places)).map(str::to_string);
    moves
}

/// What the lines of the pins ask for.
#[derive(Default)]
struct LinesOut {
    hover: Option<String>,
    /// The pin at a place among the placed ones, up or down.
    moved: Option<(usize, bool)>,
    edit: Option<Command>,
    places: PlacesOut,
}

/// The lines of the pins, one for each side, with the columns `columns`: pins are moved, renamed and placed and
/// their contacts set in them, and marked. `no_move`: why each row may not be moved.
fn pin_lines(ui: &mut egui::Ui, shown: &Shown, columns: &[ReportColumn], st: &mut PlugsUi, no_move: &[Option<String>], sections: &[Arc<ReadOnly>]) -> LinesOut {
    let mut out = LinesOut::default();
    let (hovered, numbering) = (st.hover.as_deref(), &mut st.numbering);
    super::plug_sides_ui::table(ui, "plugpins_scroll", columns, None, 108.0, &shown.lines.sides, &mut |ui, line, c| {
        let s = &shown.lines.sides[line].row;
        // The plug coupled with this one can be in another working section.
        let shut = kept(sections, |l| l.device(&s.plug).or_else(|| l.symbols(&s.plug)));
        let Some(c) = c else {
            if shown.first_of_pin(line) {
                order_cell(ui, shown, s, numbering, no_move, shut, &mut out);
            }
            return;
        };
        let text = &shown.lines.cells[line][c];
        match columns[c].format.trim() {
            "plug.pin" if s.defined && s.pins.is_empty() && s.open.is_some() => {
                if let Some(new) = ui.add_enabled_ui(shut.is_none(), |ui| text_field(ui, ("plug_pin", &s.plug, &s.label, s.side.name()), &s.label, 50.0)).inner {
                    out.edit = Some(("rename_plug_pin", serde_json::json!({ "plug": s.plug, "pin": s.label, "new": new })));
                }
            }
            "plug.pin" => {
                let name = RichText::new(text).monospace();
                let spare = s.pins.is_empty();
                if ui.label(if hovered == Some(s.label.as_str()) { name.strong().underline() } else if spare { name.weak() } else { name }).hovered() {
                    out.hover = Some(s.label.clone());
                }
            }
            "plug.contacts" if s.defined => {
                let width = ui.available_width();
                if let Some(parts) = ui.add_enabled_ui(shut.is_none(), |ui| text_field(ui, ("plug_contacts", &s.plug, &s.label, s.side.name()), text, width)).inner {
                    let mut args = serde_json::json!({ "plug": s.plug, "pins": s.label, "parts": parts });
                    if s.both {
                        args["side"] = s.side.name().into();
                    }
                    out.edit = Some(("set_plug_contacts", args));
                }
            }
            "plug.location" => super::plug_sides_ui::place_cell(ui, &shown.lines.sides[line], text, shut, true, &mut out.places),
            _ => super::plug_sides_ui::text_cell(ui, text),
        }
    });
    out
}

/// The buttons of a pin in front of its first line: its mark, its place in the order of the plug, and out of the definition.
fn order_cell(ui: &mut egui::Ui, shown: &Shown, s: &plugs::SideRow, st: &mut NumberingUi, no_move: &[Option<String>], shut: Option<&str>, out: &mut LinesOut) {
    ui.spacing_mut().item_spacing.x = 2.0;
    let own = s.plug == shown.plug;
    if let Some(i) = shown.order.iter().position(|l| own && *l == s.label) {
        let at = shown.rows.iter().position(|r| r.label == s.label);
        let row = at.map(|at| &shown.rows[at]);
        if let Some(pin) = row.and_then(|r| r.pins.first()) {
            st.mark(ui, &shown.ids, pin.id);
        }
        // A marked pin takes the other marked ones along.
        let why = if row.is_some_and(|r| shown.marked(st, r)) { shown.marked_kept(st, no_move) } else { at.and_then(|at| no_move.get(at)?.as_deref()) };
        if let Some(why) = why {
            ui.label(RichText::new("🔒").color(crate::style::lock())).on_hover_text(why);
        } else {
            if ui.add_enabled_ui(i > 0, |ui| icons::button(ui, Icon::ChevronUp, tr("Move up"))).inner.clicked() {
                out.moved = Some((i, true));
            }
            if ui.add_enabled_ui(i + 1 < shown.order.len(), |ui| icons::button(ui, Icon::ChevronDown, tr("Move down"))).inner.clicked() {
                out.moved = Some((i, false));
            }
        }
    }
    if s.defined && ui.add_enabled_ui(shut.is_none(), |ui| icons::button(ui, Icon::Delete, tr("Remove the pin from the definition"))).inner.refused(shut.unwrap_or_default()).clicked() {
        out.edit = Some(("remove_plug_pins", serde_json::json!({ "plug": s.plug, "pins": s.label })));
    }
}

/// The clicks of the toolbar: `mate` is the command of another counterpart.
#[derive(Default)]
struct ToolbarOut {
    sort: Option<SortBy>,
    ends: Option<Move>,
    diagram: bool,
    mate: Option<Command>,
}

/// The plug shown, its counterpart, sorting and numbering its pins, its diagram, and what is used of its parts. `orders`: why its
/// pins may not be sorted, and why each may not be moved.
fn plug_toolbar(ui: &mut egui::Ui, prj: &Project, st: &mut PlugsUi, shown: &Shown, orders: &[Option<String>], sections: &[Arc<ReadOnly>]) -> ToolbarOut {
    let mut out = ToolbarOut::default();
    let no_sort = orders.first().and_then(Option::as_deref);
    let no_move = orders.get(1..).unwrap_or_default();
    openecraft_ui::ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Plug"));
            egui::ComboBox::from_id_salt("plug").selected_text(&shown.plug).show_ui(ui, |ui| {
                for t in &shown.tags {
                    ui.selectable_value(&mut st.plug, t.clone(), t);
                }
            });
            ui.separator();
            out.mate = counterpart_box(ui, prj, &shown.tags, &shown.plug, sections);
            ui.separator();
            out.sort = member_numbers_ui::sort_menu(ui, &SortBy::PLUG, true, |by| if by == SortBy::Designation { no_sort } else { no_order(orders) });
            out.ends = member_numbers_ui::ends_buttons(ui, &st.numbering, &shown.ids, shown.marked_kept(&st.numbering, no_move));
            ui.toggle_value(&mut st.numbering.open, tr("Number by rule…")).on_hover_text(tr("Start, step, prefix, sequence and what becomes of letters, N and PE; the pins of a coupled counterpart follow"));
            out.diagram = icons::text_button(ui, Icon::Report, tr("Plug diagram")).clicked();
        });
        ui.horizontal_wrapped(|ui| {
            let used = shown.rows.iter().filter(|r| !r.pins.is_empty()).count();
            ui.label(match shown.capacity {
                Some(n) => tr_fmt!("{} of {} pins used", used, n),
                None => tr_fmt!("{} pins used", used),
            });
            ui.separator();
            if shown.po.parts.is_empty() {
                ui.weak(tr("No parts: assign the housings in the properties of a pin (parts with the function Plug pin give the pin count)."));
            } else {
                ui.label(tr_fmt!("Parts: {}", shown.po.parts.iter().map(|p| p.0.as_str()).collect::<Vec<_>>().join(", ")));
            }
        });
    });
    out
}

/// Why no order may be written on all pins.
fn no_order(orders: &[Option<String>]) -> Option<&str> {
    orders.iter().skip(1).find_map(Option::as_deref)
}

/// The card that numbers the pins by rule; what is to be done. `orders`: why the pins may not be sorted, and why each
/// may not be moved.
fn number_card(ui: &mut egui::Ui, session: &Session, plugins: &Plugins, st: &mut NumberingUi, plug: &str, orders: &[Option<String>], sections: &[Arc<ReadOnly>]) -> Option<CardOut> {
    let plan = |ids: &[u64], rule: &openecraft_core::member_numbers::Numbering| {
        if let Some(why) = orders.iter().find_map(Option::as_deref).filter(|_| rule.sort) {
            return Err(why.to_string());
        }
        let changes = openecraft_core::member_numbers::plan_pins(&session.prj, &session.analysis.netlist, &session.analysis.connections, plug, ids, rule)?;
        member_numbers_ui::open_changes(&session.prj, changes, sections)
    };
    let off = plugins.command("number_plug_pins").is_none().then(|| tr_fmt!("The plugin {} is switched off", tr("Plugs")));
    member_numbers_ui::numbering_card(ui, &session.prj, st, false, off.as_deref(), plan)
}

/// `views`: the view chosen for the sides of the plugs, whose columns the pins are listed with; its filter and sorting are for
/// the list of all plugs, here every pin stands in plug order. `sections`: what working sections keep off the project,
/// with the reason.
pub fn plugs_pane(session: &mut Session, plugins: &Plugins, views: &mut PaneViews, st: &mut PlugsUi, sections: &[Arc<ReadOnly>], ui: &mut egui::Ui) -> PlugsOut {
    let def = views.shown(plugins, &session.prj, ReportRoot::PlugSide);
    let columns = columns_of(&def);
    let shown = match st.shown.take().filter(|s| s.is_of(session, &st.plug, &columns)) {
        Some(shown) => shown,
        None => Arc::new(Shown::new(session, &st.plug, &columns)),
    };
    st.plug.clone_from(&shown.plug);
    let orders = if sections.is_empty() { Vec::new() } else { st.answers.of(session, sections, &shown.plug, || kept_order(&session.prj, &shown.rows, sections)).to_vec() };
    st.numbering.keep(&shown.ids);
    let shut = kept(sections, |l| l.device(&shown.plug).or_else(|| l.symbols(&shown.plug)));
    let highlight = st.hover.as_ref().and_then(|l| shown.po.pins.iter().position(|p| &p.label == l));
    let (mut bar, mut number, mut chosen) = (ToolbarOut::default(), None, None);
    let (mut lines, mut edit) = (LinesOut::default(), None);
    ui.scope(|ui| {
        edit = new_plug(ui, st);
        if shown.tags.is_empty() {
            ui.weak(tr("No plugs: define one here or place plug pins (symbol group Plugs) in a schematic."));
            return;
        }
        bar = plug_toolbar(ui, &session.prj, st, &shown, &orders, sections);
        edit = edit.take().or(bar.mate.take());
        if st.numbering.open {
            number = number_card(ui, session, plugins, &mut st.numbering, &shown.plug, &orders, sections);
        }
        egui::ScrollArea::vertical().id_salt("plugs_pane").auto_shrink([false, false]).show(ui, |ui| {
            openecraft_ui::ui_kit::card(ui, |ui| {
                let card = ui.add_enabled_ui(shut.is_none(), |ui| definition_card(ui, st, shown.definition.as_ref(), &shown.plug));
                card.response.on_disabled_hover_text(shut.unwrap_or_default());
                edit = edit.take().or(card.inner);
            });
            ui.add_space(6.0);
            let (hover, jump) = pinout_card(ui, &shown.po, highlight);
            ui.add_space(6.0);
            openecraft_ui::ui_kit::card(ui, |ui| {
                ui.horizontal(|ui| chosen = columns_menu(ui, &session.prj, &columns, can_store(plugins, &session.prj, &def)));
                lines = pin_lines(ui, &shown, &columns, st, orders.get(1..).unwrap_or_default(), sections);
            });
            lines.hover = lines.hover.take().or(hover);
            lines.places.jump = lines.places.jump.or(jump);
        });
    });
    st.hover = lines.hover;
    // The plug chosen in the toolbar is made in the next frame.
    st.shown = Some(shown);
    let mut error = None;
    if let Some(columns) = chosen {
        match pane_views::set_columns(session, plugins, &def, columns) {
            Ok(name) => views.choose(&def.root, &name),
            Err(e) => error = Some(e),
        }
    }
    // Through the commands, so the steps are typed; the designations as they are, no
    // `before` for the end.
    let command = st.shown.as_ref().and_then(|shown| {
        let mut clicks = Clicks { sort: bar.sort, ends: bar.ends, number, moved: lines.moved };
        // A marked row takes the other marked ones along.
        if let Some((i, up)) = clicks.moved {
            let row = shown.order.get(i).and_then(|l| shown.rows.iter().find(|r| r.label == *l));
            if row.is_some_and(|r| shown.marked(&st.numbering, r)) {
                clicks.ends = Some(Move::Steps(if up { -1 } else { 1 }));
            }
        }
        edit.or(lines.edit).or_else(|| command_of(session, &shown.plug, &st.numbering, clicks))
    });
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
    PlugsOut { diagram: bar.diagram, jump: lines.places.jump, place: lines.places.place, error }
}

#[cfg(test)]
mod tests;
