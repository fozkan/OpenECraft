//! The settings of the 2D and 3D environment of the user (roadmap F27B.9): the size of the
//! grips, the key points of the object snap, the colours of the selection, the highlight
//! and new objects, the axis triad of the 3D view: settings of this computer
//! (`openecraft_core::settings`), read where the views draw; and the sheets of the flat views.

use egui::Color32;
use openecraft_core::settings::{self, HIGHLIGHT_COLOR, NEW_OBJECT_COLOR, SELECTION_COLOR};
use openecraft_i18n::tr_const;
use serde::{Deserialize, Serialize};
use std::cell::Cell;

fn color(key: &str) -> Option<Color32> {
    settings::color(key).map(|[r, g, b]| Color32::from_rgb(r, g, b))
}

/// The colour of what is selected: the user's, else `normal`.
pub fn selection(normal: Color32) -> Color32 {
    color(SELECTION_COLOR).unwrap_or(normal)
}

/// The colour of what is highlighted: the user's, else `normal`.
pub fn highlight(normal: Color32) -> Color32 {
    color(HIGHLIGHT_COLOR).unwrap_or(normal)
}

/// The colour of a new object being placed: the user's with the opacity of `normal`
/// (a preview stays see-through), else `normal`.
pub fn new_object(normal: Color32) -> Color32 {
    color(NEW_OBJECT_COLOR).map_or(normal, |c| Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), normal.a()))
}

/// Size of a grip, px.
pub fn grip_size() -> f32 {
    settings::handle_size()
}

/// How near the pointer has to be to take a grip, px: as far as the grip reaches and a
/// little more.
pub fn grip_hit() -> f32 {
    grip_size() / 2.0 + 1.5
}

/// How near the pointer snaps to a key point, px.
pub fn key_point_radius() -> f32 {
    settings::key_point_radius()
}

/// The key point to mark: the one `found` this frame, else the one found last (`held`:
/// it and when) while it is younger than the display time `hold` (seconds). Keeps `held`.
pub fn held_key_point<T: Copy>(found: Option<T>, held: &mut Option<(T, f64)>, now: f64, hold: f64) -> Option<T> {
    match found {
        Some(f) => {
            *held = Some((f, now));
            Some(f)
        }
        None => {
            let kept = held.filter(|(_, at)| now - at < hold).map(|(f, _)| f);
            if kept.is_none() {
                *held = None;
            }
            kept
        }
    }
}

/// Whether the 3D view shows its axis triad.
pub fn axis_triad() -> bool {
    settings::axis_triad()
}

/// The colour of the sheets on the screen (Settings › Appearance › Sheets); prints and exports
/// stay on white paper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sheet {
    #[default]
    White,
    LightGrey,
    DarkGrey,
    Black,
}

impl Sheet {
    pub const ALL: [Sheet; 4] = [Sheet::White, Sheet::LightGrey, Sheet::DarkGrey, Sheet::Black];

    /// Shown in the settings (translate with `tr`).
    pub fn title(self) -> &'static str {
        match self {
            Sheet::White => tr_const!("White"),
            Sheet::LightGrey => tr_const!("Light grey"),
            Sheet::DarkGrey => tr_const!("Dark grey"),
            Sheet::Black => tr_const!("Black"),
        }
    }

    /// Whether what is drawn on it is light.
    pub fn is_dark(self) -> bool {
        matches!(self, Sheet::DarkGrey | Sheet::Black)
    }
}

thread_local! {
    // The views are drawn on the thread of the window.
    static SHEET: Cell<Sheet> = const { Cell::new(Sheet::White) };
}

/// The sheets the views draw (kept by the editor).
pub fn sheet() -> Sheet {
    SHEET.get()
}

pub fn set_sheet(sheet: Sheet) {
    SHEET.set(sheet);
}

#[cfg(test)]
mod tests;
