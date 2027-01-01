//! Dynamic input (roadmap 1.17): while a tool of the page draws, its length and angle (or its size)
//! stand beside the cursor, and a number typed over the page opens a field there. What is typed is
//! measured from the point the wire or shape goes on from, as what is shown: `50` that far towards the
//! cursor, `50<30` at an angle, `<30` at an angle as far as the cursor, `40 20` across and down (of a
//! rectangle its size, towards the cursor). `@…` and `!…` are those of the coordinate window
//! ([`Coords::parse`]), as is everything where nothing is drawn yet.

use super::{canvas_note, sweep, CanvasOutput, Editor, Palette, Tool};
use crate::coords::Coords;
use egui::{pos2, vec2, Align2, Event, Key, Modifiers, Pos2, Rect};
use openecraft_core::arrange;
use openecraft_core::geom::{p, P};
use openecraft_core::model::DimKind;
use openecraft_core::us::INCH;
use openecraft_i18n::tr;

/// The field beside the cursor and what is shown there.
#[derive(Clone, Debug, PartialEq)]
pub struct DynamicInput {
    /// Shown and typed at the cursor (Edit › Coordinates › Dynamic input).
    pub on: bool,
    /// The text typed so far, while the field is open.
    pub typing: Option<String>,
    /// The field takes the keys in this frame, its caret behind the text.
    fresh: bool,
    /// Where the tool worked in the frame before.
    at: Option<P>,
}

impl Default for DynamicInput {
    fn default() -> Self {
        DynamicInput { on: true, typing: None, fresh: false, at: None }
    }
}

/// What the next point of a tool is measured by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Measure {
    /// Nothing is drawn yet: its place on the page.
    Place,
    /// Length and angle from a point.
    Line(P),
    /// A wire: along the axis the cursor is further away on.
    Wire(P),
    /// Width and height from a corner.
    Size(P),
    /// The radius around a centre.
    Radius(P),
    /// The angle an arc runs over: its centre and its start.
    Sweep(P, P),
}

/// Text that begins an entry over the page.
fn begins(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '.' | '<' | '@' | '!'))
}

/// `d` turned to a length of one; none where it has no direction.
fn towards(d: P) -> Option<P> {
    let len = d.x.hypot(d.y);
    (len > 1e-3).then(|| p(d.x / len, d.y / len))
}

impl Measure {
    /// The point typed as `text` on page `page`, with the cursor at `at` and the last point `last`.
    pub(super) fn point(self, coords: &Coords, page: u64, text: &str, at: Option<P>, last: Option<P>) -> Option<P> {
        let t = text.trim();
        let from = match self {
            Measure::Place => return coords.parse(page, t, last),
            _ if t.starts_with(['@', '!']) => return coords.parse(page, t, last),
            Measure::Line(a) | Measure::Wire(a) | Measure::Size(a) | Measure::Radius(a) | Measure::Sweep(a, _) => a,
        };
        let unit = if coords.inches { INCH } else { 1.0 };
        let cursor = at.map(|q| q - from);
        // A size goes to the side of the cursor.
        let side = |v: f32| if v < 0.0 { -1.0 } else { 1.0 };
        let (sx, sy) = cursor.map_or((1.0, 1.0), |d| (side(d.x), side(d.y)));
        let d = if let Some(angle) = t.strip_prefix('<') {
            let dir = arrange::parse_point(&format!("1<{angle}"), None)?;
            let d = cursor?;
            towards(dir * (d.x * dir.x + d.y * dir.y))?;
            dir * (d.x * dir.x + d.y * dir.y)
        } else if let Ok(n) = t.parse::<f32>() {
            let length = n * unit;
            match self {
                Measure::Sweep(c, s) => {
                    let (r, turn) = (s - c, n.to_radians());
                    p(r.x * turn.cos() + r.y * turn.sin(), r.y * turn.cos() - r.x * turn.sin())
                }
                Measure::Size(_) => p(sx * length, sy * length),
                Measure::Wire(_) => {
                    let d = cursor?;
                    towards(if d.x.abs() >= d.y.abs() { p(d.x, 0.0) } else { p(0.0, d.y) })? * length
                }
                _ => towards(cursor?)? * length,
            }
        } else {
            let d = arrange::parse_point(t, None)? * unit;
            if matches!(self, Measure::Size(_)) && !t.contains('<') { p(sx * d.x, sy * d.y) } else { d }
        };
        let q = from + d;
        (q.x.is_finite() && q.y.is_finite() && !q.same(from)).then_some(q)
    }

    /// What stands beside the cursor at `at`; none where the status bar says it already.
    pub(super) fn readout(self, at: P, inches: bool) -> Option<String> {
        let len = |v: f32| if inches { format!("{:.2}", v.abs() / INCH) } else { format!("{:.1}", v.abs()) };
        let size = |d: P| format!("{} × {}", len(d.x), len(d.y));
        let (from, shown) = match self {
            Measure::Place => return None,
            Measure::Line(a) => {
                let d = at - a;
                // -0.04 and 359.96 are 0 as well, and never -0.
                let angle = (((-d.y).atan2(d.x).to_degrees() * 10.0).round() / 10.0).rem_euclid(360.0) + 0.0;
                (a, format!("{} < {:.1}°", len(d.x.hypot(d.y)), angle))
            }
            Measure::Wire(a) => {
                let d = at - a;
                (a, if d.x.abs() < 0.05 { len(d.y) } else if d.y.abs() < 0.05 { len(d.x) } else { size(d) })
            }
            Measure::Size(a) => (a, size(at - a)),
            Measure::Radius(a) => (a, format!("R {}", len((at - a).x.hypot((at - a).y)))),
            Measure::Sweep(c, s) => (c, format!("{:.1}°", sweep(c, s, at))),
        };
        (!at.same(from)).then_some(shown)
    }

    /// What Tab puts between the first value and the second.
    fn separator(self) -> char {
        if matches!(self, Measure::Line(_) | Measure::Radius(_)) { '<' } else { ' ' }
    }
}

impl Editor {
    /// What the next point of the tool is measured by.
    pub(super) fn measure(&self) -> Measure {
        if self.coords.picking_base {
            return Measure::Place;
        }
        match (&self.tool, self.pts.as_slice()) {
            (Tool::Wire, _) => self.wire_start.map_or(Measure::Place, Measure::Wire),
            (Tool::Rect | Tool::Ellipse | Tool::DeviceBox | Tool::StructureBox, [a]) => Measure::Size(*a),
            (Tool::Circle, [a]) => Measure::Radius(*a),
            (Tool::Arc | Tool::Sector, [c, s]) => Measure::Sweep(*c, *s),
            (Tool::Dimension(DimKind::Angle), [a, _]) => Measure::Line(*a),
            // Where the dimension line goes.
            (Tool::Dimension(_), [_, _, ..]) | (Tool::DimensionChain { .. }, [_, _]) => Measure::Place,
            (Tool::DimensionChain { .. }, [_, b, _]) => Measure::Line(*b),
            (_, [.., a]) => Measure::Line(*a),
            _ => Measure::Place,
        }
    }

    /// The point the text in the field stands for: the preview shows it.
    pub(super) fn typing_point(&self, page: u64, at: Option<P>) -> Option<P> {
        self.measure().point(&self.coords, page, self.dynamic.typing.as_deref()?, at, self.last_point)
    }

    /// A number typed over the page opens the field at the cursor with what was typed in this frame;
    /// an Enter in the same frame ends it at once. True when the keys of the frame went there. `keys`:
    /// they belong to the page and its tool waits for a point.
    pub(super) fn start_typing(&mut self, ui: &egui::Ui, page: u64, keys: bool, out: &mut CanvasOutput) -> bool {
        if !keys || !self.dynamic.on || self.dynamic.typing.is_some() {
            return false;
        }
        // A character the user gave a command stays with it.
        let bound = |t: &str| t.get(..1).and_then(Key::from_name).is_some_and(|k| self.shortcuts.uses_key(k));
        let (text, enter) = ui.input(|i| {
            let mut text = String::new();
            for e in &i.events {
                match e {
                    Event::Text(t) if !text.is_empty() || (begins(t) && !bound(t)) => text.push_str(t),
                    Event::Key { key: Key::Enter, pressed: true, .. } if !text.is_empty() => return (text, true),
                    _ => {}
                }
            }
            (text, false)
        });
        if text.is_empty() {
            return false;
        }
        self.dynamic.typing = Some(text);
        self.dynamic.fresh = true;
        if enter {
            self.apply_typing(page, self.dynamic.at, out);
        }
        true
    }

    /// Enter: the point typed goes to the tool like a click. A text that is no point stays to be
    /// corrected, and is reported.
    fn apply_typing(&mut self, page: u64, at: Option<P>, out: &mut CanvasOutput) {
        if self.dynamic.typing.as_ref().is_some_and(|t| t.trim().is_empty()) {
            self.dynamic.typing = None;
        } else if let Some(q) = self.typing_point(page, at) {
            self.typed = Some(q);
            self.dynamic.typing = None;
        } else {
            self.dynamic.fresh = true;
            out.message = Some(tr("Not a length or a point: type 50, 50<30, <30, x y, @dx dy or !x y").to_string());
        }
    }

    /// Draws the field or the readout beside the cursor at `at` on the canvas `rect`. `waits`: the
    /// tool waits for a point.
    pub(super) fn dynamic_input_ui(&mut self, ui: &mut egui::Ui, page: u64, rect: Rect, at: Option<P>, waits: bool, out: &mut CanvasOutput) {
        self.dynamic.at = at;
        if !waits || !self.dynamic.on {
            self.dynamic.typing = None;
            return;
        }
        let measure = self.measure();
        // Beside the cursor, on its other side at an edge of the canvas: never under the pointer.
        let beside = |size: egui::Vec2, q: Pos2| {
            let min = q + vec2(16.0, 18.0);
            pos2(if min.x + size.x > rect.right() { q.x - 16.0 - size.x } else { min.x }, if min.y + size.y > rect.bottom() { q.y - 18.0 - size.y } else { min.y })
        };
        let Some(mut text) = self.dynamic.typing.take() else {
            if let Some((q, shown)) = at.and_then(|q| Some((q, measure.readout(q, self.coords.inches)?))) {
                let painter = ui.painter().with_clip_rect(rect);
                canvas_note(&painter, beside(vec2(90.0, 18.0), self.w2s(rect, q)), Align2::LEFT_TOP, &shown, Palette::on_ui(ui.visuals().dark_mode).ghost);
            }
            return;
        };
        let id = egui::Id::unique("dynamic_input");
        let mut to_end = std::mem::take(&mut self.dynamic.fresh);
        let fresh = to_end;
        if ui.memory(|m| m.has_focus(id)) && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab)) {
            // In its first frame the field does not hold Tab yet: egui would go on to the next widget.
            ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            if text.trim().parse::<f32>().is_ok() {
                text.push(measure.separator());
                to_end = true;
            }
        }
        let size = vec2(120.0, 24.0);
        let place = at.or(self.last_point).map_or(rect.center(), |q| self.w2s(rect, q));
        let place = beside(size, pos2(place.x.clamp(rect.left(), rect.right()), place.y.clamp(rect.top(), rect.bottom())));
        let edit = egui::TextEdit::singleline(&mut text).id(id).desired_width(size.x - 8.0).lock_focus(true);
        let output = ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_size(place, size)), |ui| edit.show(ui)).inner;
        let field = output.response;
        if to_end {
            let mut state = output.state;
            state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(text.chars().count()))));
            state.store(ui.ctx(), id);
        }
        if fresh {
            field.request_focus();
        }
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if !(fresh || field.has_focus() || enter) {
            // Esc, or a click beside it: only the field ends, the wire or shape goes on.
            self.key_cursor.typing = false;
            return;
        }
        self.dynamic.typing = Some(text);
        if enter {
            // The keys of the next frame are new ones.
            self.key_cursor.typing = false;
            ui.ctx().request_repaint();
            self.apply_typing(page, at, out);
        }
    }
}

#[cfg(test)]
mod tests;
