//! The grid of the flat views (page editor, symbol editor, floor plan, field view): how strong,
//! how large and whether as points or lines is the user's choice (Settings › Appearance › Grid),
//! the same in every view. Drawn on the screen only, never through `render::Draw`, so that prints
//! and exports stay without it.

use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};
use openecraft_i18n::tr_const;
use serde::{Deserialize, Serialize};
use std::sync::RwLock;

/// How far the grid stands out from the sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Strength {
    Light,
    #[default]
    Medium,
    Dark,
}

impl Strength {
    pub const ALL: [Strength; 3] = [Strength::Light, Strength::Medium, Strength::Dark];

    /// Shown in the settings (translate with `tr`).
    pub fn title(self) -> &'static str {
        match self {
            Strength::Light => tr_const!("Light grid"),
            Strength::Medium => tr_const!("Medium grid"),
            Strength::Dark => tr_const!("Dark grid"),
        }
    }

    /// The colour between the `ground` and the `line` colour of what is drawn on it, so that a
    /// dark grid is a bright one on a dark sheet.
    pub fn color(self, ground: Color32, line: Color32) -> Color32 {
        let t = match self {
            Strength::Light => 0.25,
            Strength::Medium => 0.4,
            Strength::Dark => 0.6,
        };
        ground.lerp_to_gamma(line, t)
    }
}

/// How large the points are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Size {
    #[default]
    Small,
    Medium,
    Large,
}

impl Size {
    pub const ALL: [Size; 3] = [Size::Small, Size::Medium, Size::Large];

    /// Shown in the settings (translate with `tr`).
    pub fn title(self) -> &'static str {
        match self {
            Size::Small => tr_const!("Small points"),
            Size::Medium => tr_const!("Medium points"),
            Size::Large => tr_const!("Large points"),
        }
    }

    /// Side of a point where the points are `step` apart.
    fn side(self, step: f32) -> f32 {
        let (near, far) = match self {
            Size::Small => (1.2, 2.0),
            Size::Medium => (2.0, 3.0),
            Size::Large => (3.0, 4.0),
        };
        if step > 20.0 { far } else { near }
    }
}

/// The look of the grid the user chose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub strength: Strength,
    pub size: Size,
    /// Thin lines instead of points.
    pub lines: bool,
}

static LOOK: RwLock<Look> = RwLock::new(Look { strength: Strength::Medium, size: Size::Small, lines: false });

/// The look of the grid in every view (kept by the editor).
pub fn look() -> Look {
    LOOK.read().map_or_else(|e| *e.into_inner(), |l| *l)
}

pub fn set_look(look: Look) {
    *LOOK.write().unwrap_or_else(|e| e.into_inner()) = look;
}

/// A line covers far more of the sheet than a row of points: it is drawn fainter.
const LINE_OPACITY: f32 = 0.6;
/// The grid between the main grid of a view.
const MINOR_OPACITY: f32 = 0.5;

/// A grid on the screen: every `step` points from `origin` within `area`; each `major`th is drawn
/// in full, those between fainter.
pub struct Grid {
    pub area: Rect,
    pub origin: Pos2,
    pub step: f32,
    pub major: i32,
}

impl Grid {
    /// Draws the grid the way the user chose, for lines of the colour `line` on `ground`.
    pub fn draw(&self, painter: &Painter, ground: Color32, line: Color32) {
        self.draw_as(painter, ground, line, look());
    }

    fn draw_as(&self, painter: &Painter, ground: Color32, line: Color32, look: Look) {
        if !(self.step >= 1.0 && self.step.is_finite()) {
            return;
        }
        let full = look.strength.color(ground, line);
        let minor = full.gamma_multiply(MINOR_OPACITY);
        // The edge of a page counts as on it, whatever the rounding.
        let range = |lo: f32, hi: f32, origin: f32| ((lo - origin) / self.step - 0.01).ceil() as i32..=((hi - origin) / self.step + 0.01).floor() as i32;
        let columns = range(self.area.left(), self.area.right(), self.origin.x);
        let rows = range(self.area.top(), self.area.bottom(), self.origin.y);
        let at = |i: i32, origin: f32| origin + i as f32 * self.step;
        if look.lines {
            let stroke = |i: i32| Stroke::new(1.0, if i % self.major == 0 { full } else { minor }.gamma_multiply(LINE_OPACITY));
            for i in columns {
                painter.vline(at(i, self.origin.x), self.area.y_range(), stroke(i));
            }
            for j in rows {
                painter.hline(self.area.x_range(), at(j, self.origin.y), stroke(j));
            }
            return;
        }
        let side = look.size.side(self.step);
        let mut mesh = egui::Mesh::default();
        for i in columns {
            for j in rows.clone() {
                let color = if i % self.major == 0 && j % self.major == 0 { full } else { minor };
                mesh.add_colored_rect(Rect::from_center_size(pos2(at(i, self.origin.x), at(j, self.origin.y)), vec2(side, side)), color);
            }
        }
        painter.add(Shape::mesh(mesh));
    }
}

#[cfg(test)]
mod tests;
