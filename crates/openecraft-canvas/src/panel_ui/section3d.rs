//! The section of the 3D view (roadmap F16.6): what is shown cut open at a plane. The scene is cut when it is built, so
//! that the graphics card, the painter and picking see the same.

use super::scene3d::{RoundTube, Scene3d, SceneFace, NO_TINT};
use super::view3d::range;
use super::PanelUi;
use egui::{vec2, Color32, Rect, Stroke};
use openecraft_core::model::{Axis3, Project, SectionPlane};
use openecraft_core::panel::SitePose;
use openecraft_i18n::tr;
use openecraft_parts::vec3::V3;

/// The inside of what is cut open.
const CUT: Color32 = Color32::from_rgb(196, 96, 80);

/// How far `q` is on the kept side of the plane (negative: left out).
fn depth(s: &SectionPlane, q: V3) -> f32 {
    let d = s.at - q[s.axis.index()];
    if s.flip { -d } else { d }
}

/// The part of the segment on the kept side.
fn segment(s: &SectionPlane, a: V3, b: V3) -> Option<(V3, V3)> {
    let (da, db) = (depth(s, a), depth(s, b));
    let at = || [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * (da / (da - db)));
    match (da >= 0.0, db >= 0.0) {
        (true, true) => Some((a, b)),
        (true, false) if da > 0.0 => Some((a, at())),
        (false, true) if db > 0.0 => Some((at(), b)),
        _ => None,
    }
}

/// The part of a flat convex outline on the kept side.
fn outline(s: &SectionPlane, pts: &[V3]) -> Vec<V3> {
    let mut out = Vec::with_capacity(pts.len() + 1);
    for (i, &a) in pts.iter().enumerate() {
        let b = pts[(i + 1) % pts.len()];
        let (da, db) = (depth(s, a), depth(s, b));
        if da >= 0.0 {
            out.push(a);
        }
        if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
            out.push([0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * (da / (da - db))));
        }
    }
    out
}

/// The part of a face on the kept side: none, itself or one or two faces.
fn face(s: &SectionPlane, f: &SceneFace) -> Vec<SceneFace> {
    let pts = &f.pts[..f.n as usize];
    if pts.iter().all(|q| depth(s, *q) >= 0.0) {
        return vec![*f];
    }
    match outline(s, pts)[..] {
        [a, b, c] => vec![SceneFace { pts: [a, b, c, c], n: 3, ..*f }],
        [a, b, c, d] => vec![SceneFace { pts: [a, b, c, d], n: 4, ..*f }],
        // Without an outline: it would show the line between the two.
        [a, b, c, d, e] => vec![SceneFace { pts: [a, b, c, d], n: 4, outline: false, ..*f }, SceneFace { pts: [a, d, e, e], n: 3, outline: false, ..*f }],
        _ => Vec::new(),
    }
}

/// A way in the pieces of it on the kept side.
fn pieces(s: &SectionPlane, path: &[V3]) -> Vec<Vec<V3>> {
    let mut out: Vec<Vec<V3>> = Vec::new();
    let mut open = false;
    for w in path.windows(2) {
        let Some((a, b)) = segment(s, w[0], w[1]) else {
            open = false;
            continue;
        };
        match out.last_mut().filter(|_| open && a == w[0]) {
            Some(piece) => piece.push(b),
            None => out.push(vec![a, b]),
        }
        open = b == w[1];
    }
    out
}

impl Scene3d {
    /// Leaves out what lies beyond the plane `s`. The objects it cuts show their inside in the colour of a cut.
    pub(super) fn cut_at(&mut self, s: &SectionPlane) {
        let mut open = vec![false; self.objects.len()];
        let mut faces = Vec::with_capacity(self.faces.len());
        for f in &self.faces {
            let kept = face(s, f);
            if let Some(o) = f.obj().filter(|_| kept[..] != [*f]) {
                open[o] = true;
            }
            faces.extend(kept);
        }
        // A face seen from behind is left out: an object cut open has its faces from the inside too.
        let inside: Vec<SceneFace> = faces
            .iter()
            .filter(|f| f.obj().is_some_and(|o| open[o]) && f.side().is_none())
            .map(|f| {
                let mut pts = f.pts;
                pts[..f.n as usize].reverse();
                if f.n == 3 {
                    pts[3] = pts[2];
                }
                SceneFace { pts, normal: f.normal.map(|c| -c), color: CUT, tint: NO_TINT, decal: false, ..*f }
            })
            .collect();
        faces.extend(inside);
        self.faces = faces;
        self.lines = std::mem::take(&mut self.lines).into_iter().filter_map(|mut l| {
            (l.a, l.b) = segment(s, l.a, l.b)?;
            Some(l)
        }).collect();
        self.wires = std::mem::take(&mut self.wires).into_iter().filter_map(|mut w| {
            (w.line.a, w.line.b) = segment(s, w.line.a, w.line.b)?;
            Some(w)
        }).collect();
        self.round_tubes = self.round_tubes.iter().flat_map(|t| pieces(s, &t.path).into_iter().map(|p| RoundTube { tints: t.tints, ..RoundTube::new(p, t.diameter, t.color, t.stripe, t.sides) })).collect();
        // The small flat pieces (terminals, cable ties) stay or go as a whole.
        let (tubes, tints) = (std::mem::take(&mut self.tubes), std::mem::take(&mut self.tube_tints));
        let mut run = 0;
        for (i, t) in tubes.into_iter().enumerate() {
            while tints.get(run + 1).is_some_and(|r| r.0 as usize <= i) {
                run += 1;
            }
            if t.pts.iter().all(|q| depth(s, *q) >= 0.0) {
                let tint = tints.get(run).filter(|r| r.0 as usize <= i).map_or(NO_TINT, |r| r.1);
                self.add_tubes([t], tint);
            }
        }
        for lines in [&mut self.outlines, &mut self.plot_lines] {
            *lines = lines.iter().filter_map(|(a, b)| segment(s, *a, *b)).collect();
        }
        self.labels.retain(|l| depth(s, l.at) >= 0.0);
        self.branches.retain(|q| depth(s, *q) >= 0.0);
        self.picks = std::mem::take(&mut self.picks).into_iter().filter_map(|(a, b, t)| segment(s, a, b).map(|(a, b)| (a, b, t))).collect();
        self.earthing_picks = std::mem::take(&mut self.earthing_picks).into_iter().filter_map(|(a, b, t)| segment(s, a, b).map(|(a, b)| (a, b, t))).collect();
        self.roof_picks.retain(|r| r.pts.iter().any(|q| depth(s, *q) >= 0.0));
    }
}

impl PanelUi {
    /// Cuts the 3D view open through the middle of what it shows, or shows all of it again.
    pub fn toggle_section(&mut self, prj: &Project) {
        (self.section_at, self.section_of) = (None, None);
        self.section = match self.section {
            None if self.enclosure < prj.layout.enclosures.len() => Some(self.middle(prj, Axis3::X)),
            _ => None,
        };
    }

    /// Ends the section when something else is shown than it was made for (another enclosure, a room, a level or the
    /// site, however it was chosen): its place means nothing there.
    pub(super) fn keep_section(&mut self, prj: &Project, ei: usize) {
        let shows = (prj.layout.enclosures.get(ei).map_or(0, |e| e.id), self.whole_site(), self.level_3d());
        if self.section_of.is_some_and(|of| of != shows) {
            (self.section, self.section_at) = (None, None);
        }
        self.section_of = self.section.map(|_| shows);
    }

    fn middle(&self, prj: &Project, axis: Axis3) -> SectionPlane {
        let (lo, hi) = range(prj, &self.shown_3d(prj, self.enclosure));
        SectionPlane { axis, at: ((lo[axis.index()] + hi[axis.index()]) / 2.0).round(), flip: false }
    }

    /// The controls of the section at the bottom of `rect`; while the plane is dragged, its outline is shown (by
    /// `screen`) and the view is cut when it is let go.
    pub(super) fn section_bar(&mut self, ui: &mut egui::Ui, rect: Rect, prj: &Project, shown: &[(usize, SitePose)], screen: &dyn Fn(V3) -> Option<egui::Pos2>) {
        let Some(mut s) = self.section else { return };
        let (lo, hi) = range(prj, shown);
        if let Some(at) = self.section_at {
            let k = s.axis.index();
            let (u, v) = ((k + 1) % 3, (k + 2) % 3);
            let corners = [(lo[u], lo[v]), (hi[u], lo[v]), (hi[u], hi[v]), (lo[u], hi[v])].map(|(a, b)| {
                let mut q = [at; 3];
                (q[u], q[v]) = (a, b);
                screen(q)
            });
            for i in 0..4 {
                if let (Some(a), Some(b)) = (corners[i], corners[(i + 1) % 4]) {
                    ui.painter().with_clip_rect(rect).line_segment([a, b], Stroke::new(2.0, CUT));
                }
            }
        }
        let size = vec2(460.0_f32.min(rect.width() - 12.0), ui.spacing().interact_size.y + 14.0);
        let at = Rect::from_min_size(egui::pos2(rect.center().x - size.x / 2.0, rect.bottom() - size.y - 8.0), size);
        let visuals = ui.visuals();
        ui.painter().rect(at, 6.0, visuals.window_fill.gamma_multiply(0.9), visuals.window_stroke, egui::StrokeKind::Inside);
        let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(at.shrink2(vec2(8.0, 4.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let ui = &mut bar;
        for axis in Axis3::ALL {
            let tip = match axis {
                Axis3::X => tr("Cut from the front to the rear"),
                Axis3::Y => tr("Cut level"),
                Axis3::Z => tr("Cut along the front"),
            };
            if ui.add(egui::Button::selectable(s.axis == axis, axis.key())).on_hover_text(tip).clicked() && s.axis != axis {
                s = SectionPlane { flip: s.flip, ..self.middle(prj, axis) };
                self.section_at = None;
            }
        }
        let k = s.axis.index();
        let mut value = self.section_at.unwrap_or(s.at);
        let r = ui.add(egui::Slider::new(&mut value, lo[k].floor()..=hi[k].ceil()).suffix(" mm").step_by(1.0));
        if r.dragged() {
            self.section_at = Some(value);
        } else if r.changed() || self.section_at.is_some() {
            s.at = value;
            self.section_at = None;
        }
        ui.checkbox(&mut s.flip, tr("Other side"));
        let close = openecraft_ui::icons::button(ui, openecraft_ui::icons::Icon::Close, tr("End the section")).clicked();
        self.section = (!close).then_some(s);
        if close {
            self.section_at = None;
        }
    }
}

#[cfg(test)]
mod tests;
