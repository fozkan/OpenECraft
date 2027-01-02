//! The bundles of the harnesses with a topology of their own in the 3D view: their segments as tubes with what is on them
//! ([`openecraft_core::harness::shapes`]), and the properties of the segment selected.

use super::routing_ui::RouteRef;
use super::scene3d::{layout_to_view, lit, Looks, Piece, RoundTube, Scene3d, SceneFace, SceneLine, Top, WayOf, EQUIPMENT, NO_TINT};
use super::{door_swing, frame_hinge, frame_swing, PanelUi};
use egui::{Color32, RichText};
use openecraft_core::analysis::Analysis;
use openecraft_core::harness::shapes::{self, Form, Of};
use openecraft_core::harness::{joined, space, HarnessWire, Wired};
use openecraft_core::model::Project;
use openecraft_core::panel::{self, Face, SitePose};
use openecraft_core::parts::vec3::{add, cross, norm, scale, sub, V3};
use openecraft_i18n::tr;
use openecraft_ui::table::{Column, Table};
use std::collections::HashMap;

/// How many sides the tube of a bundle has.
const BUNDLE_SIDES: usize = 12;

/// A segment of a harness: the tag of the harness and the name of the segment.
pub type SegmentRef = (String, String);

impl PanelUi {
    /// Puts the bundles of the harnesses in the enclosures `shown` into the scene, their lines into `lines`. A harness whose
    /// topology is only derived from the routes has none: the wires themselves show it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn harness_scene(&self, prj: &Project, an: &Analysis, shown: &[(usize, SitePose)], pos: &[V3], ei: usize, s: &mut Scene3d, lines: &mut Vec<SceneLine>) {
        if self.hide_harnesses {
            return;
        }
        for h in prj.harnesses.iter().filter(|h| !h.nodes.is_empty()) {
            let t = an.harness_topology(prj, h);
            let room = space::space_of(&prj.layout, h).filter(|k| prj.layout.enclosures[*k].is_room());
            let here = |q: &V3| match room {
                Some(r) => shown.iter().any(|(k, _)| *k == r),
                None => shown.iter().any(|(k, _)| q[0] >= pos[*k][0] && q[0] <= pos[*k][0] + prj.layout.enclosures[*k].width),
            };
            let to_view = |q: V3| layout_to_view(prj, shown, pos, ei, room, q);
            // Where the nodes on an open door or a frame swung out are drawn.
            let swung: Vec<Option<V3>> = t.nodes.iter().map(|n| h.nodes.iter().find(|m| m.id == n.id && m.item != 0).and_then(|m| self.swung(prj, shown, pos, m.item, n.pos))).collect();
            for shape in shapes::of(h, &t) {
                let segment = match shape.of {
                    Of::Segment(i) => Some(i),
                    // The devices themselves are where the connectors are.
                    Of::Node(i) if !t.nodes[i].connectors.is_empty() => continue,
                    _ => None,
                };
                let [r, g, b] = shape.color;
                let color = Color32::from_rgb(r, g, b);
                match shape.form {
                    Form::Cube(at, edge) => {
                        if here(&at) {
                            cube(s, &to_view, at, edge, color);
                        }
                    }
                    Form::Tubes(tubes) => {
                        for (points, radius) in tubes.into_iter().filter(|(p, _)| p.iter().any(here)) {
                            let mut path: Vec<V3> = points.iter().map(|q| to_view(*q)).collect();
                            // The ends of every tube that stands on a node go with it.
                            for (k, n) in t.nodes.iter().enumerate() {
                                let Some(q) = swung[k] else { continue };
                                for (point, end) in points.iter().zip(&mut path) {
                                    if openecraft_core::parts::vec3::dist(*point, n.pos) < 0.01 {
                                        *end = q;
                                    }
                                }
                            }
                            tube(s, lines, path, radius, color, segment.map(|i| (h.tag.clone(), t.segments[i].name.clone())));
                        }
                    }
                }
            }
        }
    }

    /// Where the point `q` (layout coordinates) of the item `id` on a door or a swing frame is in the view, as far as that
    /// is open; `None` for another item.
    fn swung(&self, prj: &Project, shown: &[(usize, SitePose)], pos: &[V3], id: u64, q: V3) -> Option<V3> {
        let (k, pose) = shown.iter().copied().find(|(k, _)| prj.layout.enclosures[*k].item(id).is_some())?;
        let e = &prj.layout.enclosures[k];
        let it = e.item(id)?;
        let at = [q[0] - pos[k][0], e.height - (q[1] - pos[k][1]), q[2] - pos[k][2]];
        let at = match it.face {
            Face::Door => door_swing(e, panel::doors::leaves(e).get(panel::doors::leaf_of(e, it))?, self.door_angle, at),
            Face::Plane(plane, _) => {
                let plane = panel::plane(e, plane).filter(|p| p.kind == panel::PlaneKind::SwingFrame)?;
                frame_swing(frame_hinge(e, plane), self.frame_angle, at)
            }
            _ => return None,
        };
        Some(pose.apply(at))
    }

    /// The segments the wire `wi` runs through in the bundle of its harness, highlighted with it.
    pub(super) fn segments_of_wire(&self, prj: &Project, an: &Analysis, wi: usize) -> Vec<WayOf> {
        let (from, to) = an.wiring[wi].key();
        let Some(h) = prj.harnesses.iter().filter(|h| !self.hide_harnesses && !h.nodes.is_empty()).find(|h| wire_of(&an.harness_wires(prj, h), &from, &to).is_some()) else { return Vec::new() };
        let t = an.harness_topology(prj, h);
        let route = wire_of(&an.harness_wires(prj, h), &from, &to).and_then(|i| t.routes.get(i).cloned().flatten()).unwrap_or_default();
        route.into_iter().map(|i| WayOf::Segment((h.tag.clone(), t.segments[i].name.clone()))).collect()
    }

    /// Selects a segment of a harness: the properties show its wires.
    pub(super) fn select_segment(&mut self, segment: SegmentRef) {
        self.deselect();
        self.selected_segment = Some(segment);
    }

    /// Properties of the segment selected: its length and diameter, what is on it and its wires, each to be selected.
    /// False when it is gone.
    pub(super) fn segment_properties(&mut self, ui: &mut egui::Ui, prj: &Project, an: &Analysis) -> bool {
        let Some((tag, name)) = self.selected_segment.clone() else { return false };
        let Some(h) = prj.harnesses.iter().find(|h| h.tag == tag) else { return false };
        let (wires, t) = (an.harness_wires(prj, h), an.harness_topology(prj, h));
        let Some(i) = t.segments.iter().position(|s| s.name == name) else { return false };
        let segment = &t.segments[i];
        ui.label(RichText::new(tr("Segment")).strong());
        egui::Grid::new("psegment").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
            let mut row = |title: &str, value: String| {
                ui.label(title);
                ui.label(value);
                ui.end_row();
            };
            row(tr("Name"), name);
            row(tr("Harness"), tag);
            row(tr("Length"), format!("{:.0} mm", segment.length));
            row(tr("Diameter"), format!("{:.1} mm", segment.diameter));
            for p in h.protections.iter().filter(|p| t.covered(&p.segment).contains(&i)) {
                row(p.kind.title(), if p.part.is_empty() { p.name.clone() } else { format!("{} ({})", p.name, p.part) });
            }
            for f in h.fixings.iter().filter(|f| t.segment_index(&f.segment) == Some(i)) {
                row(f.kind.title(), if f.part.is_empty() { f.name.clone() } else { format!("{} ({})", f.name, f.part) });
            }
        });
        ui.separator();
        ui.label(RichText::new(tr("Wires")).strong());
        if let Some(key) = segment_wires_table(ui, &segment.wires, &wires, an) {
            self.select_wire(key);
        }
        true
    }
}

fn segment_wires_table(ui: &mut egui::Ui, segment_wires: &[usize], wires: &[HarnessWire], an: &Analysis) -> Option<(String, String)> {
    let wired: HashMap<(&str, &str), _> = an.wiring.iter().map(|r| ((r.from.as_str(), r.to.as_str()), r)).collect();
    let rows: Vec<_> = segment_wires
        .iter()
        .filter_map(|k| wires.get(*k))
        .map(|w| {
            let (from, to) = (joined(&w.from), joined(&w.to));
            let key = wired.get(&(from.as_str(), to.as_str())).or_else(|| wired.get(&(to.as_str(), from.as_str()))).map(|r| r.key());
            let ends = format!("{from} – {to}");
            let spec = format!("{} {}", w.color, w.cross_section);
            let length = if w.length > 0.0 { format!("{:.0} mm", w.length) } else { "–".into() };
            (w.number.as_str(), ends, spec, length, key)
        })
        .collect();
    let cols = [
        Column::new("wire", tr("Wire")),
        Column::new("route", tr("Connection")),
        Column::new("color", tr("Colour")),
        Column::new("length", tr("Length")),
    ];
    let mut table = Table::new(ui, "psegment_wires", &cols).max_height(220.0).scrolled();
    if table.fit_all_requested() {
        table.fit_all_content(ui, |col| -> Vec<&str> {
            match col {
                0 => rows.iter().take(500).map(|r| r.0).collect(),
                1 => rows.iter().take(500).map(|r| r.1.as_str()).collect(),
                2 => rows.iter().take(500).map(|r| r.2.as_str()).collect(),
                _ => rows.iter().take(500).map(|r| r.3.as_str()).collect(),
            }
        });
    } else if let Some(col) = table.auto_size_column() {
        match col {
            0 => table.fit_content(ui, col, rows.iter().map(|r| r.0)),
            1 => table.fit_content(ui, col, rows.iter().map(|r| r.1.as_str())),
            2 => table.fit_content(ui, col, rows.iter().map(|r| r.2.as_str())),
            _ => table.fit_content(ui, col, rows.iter().map(|r| r.3.as_str())),
        }
    }
    let mut order: Vec<usize> = (0..rows.len()).collect();
    if let Some(sort) = table.sort() {
        order.sort_by(|&a, &b| {
            let cell = |i: usize| match sort.column {
                0 => rows[i].0,
                1 => rows[i].1.as_str(),
                2 => rows[i].2.as_str(),
                _ => rows[i].3.as_str(),
            };
            sort.compare(cell(a), cell(b))
        });
    }
    let mut pick = None;
    table.show(ui, order.len(), |_, _| {}, |_, mut row| {
        let r = &rows[order[row.index()]];
        row.col(|ui| {
            ui.label(r.0);
        });
        row.col(|ui| {
            if ui.add_enabled(r.4.is_some(), egui::Button::selectable(false, &r.1)).clicked() {
                pick = r.4.clone();
            }
        });
        row.col(|ui| {
            ui.label(&r.2);
        });
        row.col(|ui| {
            ui.label(&r.3);
        });
    });
    pick
}

/// The wire of a harness between two connection points.
fn wire_of(wires: &[HarnessWire], from: &str, to: &str) -> Option<usize> {
    wires.iter().position(|w| {
        let (a, b) = (joined(&w.from), joined(&w.to));
        (a == from && b == to) || (a == to && b == from)
    })
}

/// A tube of a bundle, or of a protection over it (`of` none), along `path` (view coordinates).
fn tube(s: &mut Scene3d, lines: &mut Vec<SceneLine>, path: Vec<V3>, radius: f32, color: Color32, of: Option<SegmentRef>) {
    let diameter = 2.0 * radius;
    let (mut way, mut tint) = (None, NO_TINT);
    if let Some(of) = of {
        let target = RouteRef::Segment(of.clone());
        s.picks.extend(path.windows(2).map(|seg| (seg[0], seg[1], target.clone())));
        s.tube_paths.push((path.clone(), radius, target));
        s.straight_ends.push([0.0; 2]);
        let looks = Looks { least: [4.0, 2.0], dimmed: (color, None) };
        let top = Top::Tube { path: s.tube_paths.len() - 1, diameter, ends: Default::default(), up: [0.0, 0.0, 1.0] };
        let index = s.add_way(WayOf::Segment(of), looks, Some(top));
        (way, tint) = (Some(index), s.way_tint(index, Piece::Color));
    }
    lines.extend(path.windows(2).map(|seg| {
        let line = SceneLine { a: seg[0], b: seg[1], color, least: 2.0, diameter, tube: true, ..Default::default() };
        way.map_or(line.clone(), |way| SceneLine { way, ..line })
    }));
    s.round_tubes.push(RoundTube { tints: [tint, NO_TINT], ..RoundTube::new(path, diameter, color, None, BUNDLE_SIDES) });
}

/// A cube round `at` (layout coordinates).
fn cube(s: &mut Scene3d, to_view: &dyn Fn(V3) -> V3, at: V3, edge: f32, color: Color32) {
    let middle = to_view(at);
    // Turned with the enclosure: the three directions to its faces.
    let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|d: V3| scale(norm(sub(to_view(add(at, d)), middle)), edge / 2.0));
    for k in 0..3 {
        for side in [1.0f32, -1.0] {
            let (out, u, v) = (scale(axes[k], side), axes[(k + 1) % 3], axes[(k + 2) % 3]);
            let corner = |a: f32, b: f32| add(add(middle, out), add(scale(u, a), scale(v, b)));
            let mut pts = [corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)];
            if openecraft_core::parts::vec3::dot(cross(sub(pts[1], pts[0]), sub(pts[2], pts[0])), out) < 0.0 {
                pts.reverse();
            }
            let normal = norm(out);
            s.faces.push(SceneFace::new(pts, 4, normal, lit(color, normal), EQUIPMENT));
        }
    }
}

#[cfg(test)]
mod tests;
