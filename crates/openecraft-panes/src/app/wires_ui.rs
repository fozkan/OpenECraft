//! Wire crossing settings: how wires jump over the wires they cross, how T-connections
//! are marked, and whether moved items route their connections anew.

use crate::session::Session;
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_i18n::tr;
use openecraft_core::geom::{p, P};
use openecraft_core::parts::{self, PartsDb};
use openecraft_core::potentials::PotentialKind;
use openecraft_core::model::wiring_rules::{Shape, WiringRule, WiringRules};
use openecraft_core::model::{CableLengthUnit, ConnectionEnd, CoreColors, JumpStyle, JumpWire, Project, SourceBy, TeeStyle, Wire, WireSettings};
use openecraft_core::model::cable_ends::{EndBy, EndRule, EndRules};
use openecraft_core::render::jumps;
use openecraft_ui::icons::{self, Icon};

/// The wire settings `after` instead of the project's, as an edit that stays open while the user clicks: one undo
/// step at the commit after the gesture.
pub fn open_wire_settings(session: &mut Session, after: WireSettings) -> Result<(), String> {
    if after == session.prj.wire_settings {
        return Ok(());
    }
    if after.source_by != session.prj.wire_settings.source_by {
        // The connections turn round with the rule; their routes in the panel layout too.
        let mut next = Project::clone(&session.prj);
        next.wire_settings = after;
        openecraft_core::netlist::ends::align_routes(&mut next);
        let ops = openecraft_core::engine::diff(&session.prj, &next);
        return session.apply_ops(ops.into_iter().map(Op::Typed).collect()).map_err(|e| e.to_string());
    }
    // Made from the project's own field: the op fits.
    let op = TypedOp::set_field(FieldValue::wire_settings(session.prj.wire_settings.clone()), FieldValue::wire_settings(after));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}

/// The standard cable of the project and the parts to choose from; gives the part chosen (empty: none).
pub fn standard_cable(ui: &mut egui::Ui, prj: &Project, db: &PartsDb) -> Option<String> {
    let now = &prj.wire_settings.standard_cable;
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        if now.is_empty() {
            ui.label(tr("None: the cores are numbered"));
        } else {
            ui.monospace(now);
            match openecraft_core::core_rules::standard_cable(prj) {
                Some(p) => ui.label(p.tech_value("Cores").unwrap_or_default()).on_hover_text(&p.description),
                None => ui.colored_label(ui.visuals().warn_fg_color, tr("Not in the project")),
            };
            if icons::button(ui, Icon::Delete, tr("No standard cable")).clicked() {
                chosen = Some(String::new());
            }
        }
        ui.menu_button(tr("Choose a cable part…"), |ui| {
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                let parts = parts::group_choices(&prj.parts, Some(db), "Cables");
                for p in parts.iter().filter(|p| p.number != *now && p.tech_value("Cores").is_some_and(|c| !c.trim().is_empty())) {
                    if ui.button(format!("{}  {}", p.number, p.description)).clicked() {
                        chosen = Some(p.number.clone());
                        ui.close();
                    }
                }
            });
        });
    });
    ui.weak(tr("A cable definition line drawn by hand gives the connections it crosses those cores of this cable that fit them. The new cable takes neither its part nor its type. Over wires of a cable, the line continues that cable."));
    chosen
}

pub fn jump_title(s: JumpStyle) -> &'static str {
    match s {
        JumpStyle::None => tr("No jump: plain crossing, connections have dots"),
        JumpStyle::Arc => tr("Arc"),
        JumpStyle::Bridge => tr("Bridge"),
        JumpStyle::Gap => tr("Gap"),
    }
}

pub fn source_by_title(s: SourceBy) -> &'static str {
    match s {
        SourceBy::Placement => tr("By placement: the end placed first"),
        SourceBy::TagOrder => tr("By tag order: the end whose device tag comes first"),
    }
}

pub fn cable_length_unit_title(u: CableLengthUnit) -> &'static str {
    match u {
        CableLengthUnit::Metre => tr("Metres (m)"),
        CableLengthUnit::Foot => tr("Feet (ft)"),
    }
}

pub fn core_colors_title(c: CoreColors) -> &'static str {
    match c {
        CoreColors::Cable => tr("By cable: the colour of the core"),
        CoreColors::Potential => tr("By potential: as wires of no cable"),
    }
}

pub fn jump_wire_title(w: JumpWire) -> &'static str {
    match w {
        JumpWire::Vertical => tr("The vertical wire"),
        JumpWire::Horizontal => tr("The horizontal wire"),
    }
}

pub fn tee_title(s: TeeStyle) -> &'static str {
    match s {
        TeeStyle::Dot => tr("Dot"),
        TeeStyle::LargeDot => tr("Large dot"),
        TeeStyle::None => tr("No dot: plain T"),
    }
}

fn end_by_title(by: EndBy) -> &'static str {
    match by {
        EndBy::Terminal => tr("The end at a terminal or plug"),
        EndBy::Structure => tr("The end whose structure identifiers come first"),
        EndBy::Letters => tr("The end whose device has these letters"),
        EndBy::Tag => tr("The end whose device tag comes first"),
    }
}

/// The rules that say which end of a cable is its source.
pub fn cable_end_rules(ui: &mut egui::Ui, rules: &mut EndRules) {
    let mut step: Option<(usize, isize)> = None;
    openecraft_ui::ui_kit::table("cable_end_rules").num_columns(4).show(ui, |ui| {
        let last = rules.0.len().saturating_sub(1);
        for (i, r) in rules.0.iter_mut().enumerate() {
            ui.label(end_by_title(r.by));
            if r.by == EndBy::Letters {
                ui.add(egui::TextEdit::singleline(&mut r.letters).id_salt(("cable_end_letters", i)).desired_width(50.0)).on_hover_text(tr("Identifying letters separated by blanks, e.g. X M"));
            } else {
                ui.label("");
            }
            ui.horizontal(|ui| {
                ui.radio_value(&mut r.end, ConnectionEnd::Source, tr("Source"));
                ui.radio_value(&mut r.end, ConnectionEnd::Target, tr("Target"));
            });
            ui.horizontal(|ui| {
                if ui.add_enabled_ui(i > 0, |ui| icons::button(ui, Icon::ChevronUp, tr("Move up"))).inner.clicked() {
                    step = Some((i, -1));
                }
                if ui.add_enabled_ui(i < last, |ui| icons::button(ui, Icon::ChevronDown, tr("Move down"))).inner.clicked() {
                    step = Some((i, 1));
                }
                if icons::button(ui, Icon::Delete, tr("Remove from the list")).clicked() {
                    step = Some((i, 0));
                }
            });
            ui.end_row();
        }
    });
    match step {
        Some((i, 0)) => drop(rules.0.remove(i)),
        Some((i, by)) => rules.0.swap(i, i.saturating_add_signed(by)),
        None => {}
    }
    ui.horizontal(|ui| {
        ui.menu_button(tr("Add a rule…"), |ui| {
            for by in EndBy::ALL {
                if ui.button(end_by_title(by)).clicked() {
                    rules.0.push(EndRule::new(by, "", ConnectionEnd::Source));
                    ui.close();
                }
            }
        });
        if ui.add_enabled(*rules != EndRules::standard(), egui::Button::new(tr("Default rules"))).clicked() {
            *rules = EndRules::standard();
        }
    });
    ui.weak(tr("The first rule that tells the two ends apart decides; without one the source of the first connection of the cable is that of the cable. Cable reports list the source first."));
}

fn shape_title(shape: Shape) -> &'static str {
    match shape {
        Shape::Chain => tr("One after the other"),
        Shape::Star => tr("All from the first"),
        Shape::Drawn => tr("As drawn"),
    }
}

/// The rules that say how the software wires the nets whose targets are not drawn.
pub fn wiring_rules(ui: &mut egui::Ui, rules: &mut WiringRules) {
    let mut step: Option<(usize, isize)> = None;
    if !rules.is_empty() {
        openecraft_ui::ui_kit::table("wiring_rules").num_columns(6).show(ui, |ui| {
            for title in [tr("Type"), tr("Potentials"), tr("Wired"), tr("First device"), tr("By enclosure"), ""] {
                ui.weak(title);
            }
            ui.end_row();
            let last = rules.0.len() - 1;
            for (i, r) in rules.0.iter_mut().enumerate() {
                egui::ComboBox::from_id_salt(("wiring_rule_kind", i)).selected_text(r.kind.map_or(tr("All"), PotentialKind::title)).show_ui(ui, |ui| {
                    ui.selectable_value(&mut r.kind, None, tr("All"));
                    for k in PotentialKind::ALL {
                        ui.selectable_value(&mut r.kind, Some(k), k.title());
                    }
                });
                let names = tr("Names separated by commas, * stands for any characters; empty: all");
                ui.add(egui::TextEdit::singleline(&mut r.potential).id_salt(("wiring_rule_potential", i)).desired_width(80.0)).on_hover_text(names);
                egui::ComboBox::from_id_salt(("wiring_rule_shape", i)).selected_text(shape_title(r.shape)).show_ui(ui, |ui| {
                    for s in Shape::ALL {
                        ui.selectable_value(&mut r.shape, s, shape_title(s));
                    }
                });
                let first = tr("Tag of the device that comes first, e.g. -X1 or -XPE*; empty: the one with the shortest wires");
                ui.add_enabled(r.shape != Shape::Drawn, egui::TextEdit::singleline(&mut r.first).id_salt(("wiring_rule_first", i)).desired_width(80.0)).on_hover_text(first);
                ui.add_enabled(r.shape == Shape::Chain, egui::Checkbox::without_text(&mut r.by_enclosure)).on_hover_text(tr("The devices of an enclosure one after the other, so that few wires leave it"));
                ui.horizontal(|ui| {
                    if ui.add_enabled_ui(i > 0, |ui| icons::button(ui, Icon::ChevronUp, tr("Move up"))).inner.clicked() {
                        step = Some((i, -1));
                    }
                    if ui.add_enabled_ui(i < last, |ui| icons::button(ui, Icon::ChevronDown, tr("Move down"))).inner.clicked() {
                        step = Some((i, 1));
                    }
                    if icons::button(ui, Icon::Delete, tr("Remove from the list")).clicked() {
                        step = Some((i, 0));
                    }
                });
                ui.end_row();
            }
        });
    }
    match step {
        Some((i, 0)) => drop(rules.0.remove(i)),
        Some((i, by)) => rules.0.swap(i, i.saturating_add_signed(by)),
        None => {}
    }
    if ui.button(tr("Add a rule")).clicked() {
        rules.0.push(WiringRule::default());
    }
    ui.weak(tr("The first rule for a net says how its order is worked out; without one it gets the shortest wires in the panel layout. Drawn targets and an order set by hand win."));
}

/// A crossing and a T-connection drawn in the chosen styles.
pub fn preview(ui: &mut egui::Ui, s: &WireSettings) {
    const SCALE: f32 = 5.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(44.0 * SCALE, 20.0 * SCALE), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let color = ui.visuals().text_color();
    let at = |q: P| rect.min + egui::vec2((q.x + 2.0) * SCALE, (q.y + 2.0) * SCALE);
    let wire = |id: u64, a: P, b: P| Wire { id, a, b, ..Default::default() };
    let level = wire(1, p(0.0, 8.0), p(40.0, 8.0));
    let upright = wire(2, p(12.0, 0.0), p(12.0, 16.0));
    let tee = wire(3, p(28.0, 8.0), p(28.0, 16.0));
    let crossing = [p(12.0, 8.0)];
    let jumping = if s.jump_wire == JumpWire::Horizontal { level.id } else { upright.id };
    for w in [&level, &upright, &tee] {
        let at_jumps: &[P] = if w.id == jumping { &crossing } else { &[] };
        for line in jumps::strokes(w, at_jumps, s.jump) {
            painter.add(egui::Shape::line(line.into_iter().map(at).collect(), egui::Stroke::new(1.5, color)));
        }
    }
    let dot = match s.tee {
        TeeStyle::Dot => Some(jumps::DOT_R),
        TeeStyle::LargeDot => Some(jumps::LARGE_DOT_R),
        TeeStyle::None => None,
    };
    if let Some(r) = dot {
        painter.circle_filled(at(p(28.0, 8.0)), r * SCALE, color);
    }
}
