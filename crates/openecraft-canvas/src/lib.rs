//! The drawing views of the OpenECraft editor as a library: the page editor
//! ([`editor`]: schematics, forms, graphics; tools, selection, snapping) and the panel
//! layout ([`panel_ui`]: mounting plan, floor and site plan, the 3D view with the
//! routed wiring). A view takes the project and its analysis and draws into an
//! `egui::Ui`; the application around it (the editor, the website) owns both. Keys,
//! mouse gestures and colours come from `openecraft-shell`. [`jobs`] runs work that
//! would hold up the window on another thread. [`handles`] draws and picks the grips and
//! the turning handle of a selected item in the flat views. [`env`] reads the settings of
//! the 2D and 3D environment of the user, [`grid`] draws the grid of the flat views.
//! [`view_history`] keeps the views of the page editor for View › History › View back and View forward;
//! [`key_cursor`] the keyboard cursor the arrow keys move over a page.
//! [`text_frames`] is what text mode looks like in every flat view, [`text_host`] the text
//! mode of the flat views other than the schematic.
//! [`lighting_ui`] is the lighting view: the rooms of a level with the calculated light
//! as a map. [`scene2d`] records a page into the retained scene the graphics card is to draw
//! (roadmap 1.4) and draws it with OpenGL, unless the graphics card is switched off in the settings.

#![cfg_attr(not(test), warn(clippy::too_many_lines))]

pub mod align;
pub mod coords;
pub mod editor;
pub mod env;
pub mod grid;
pub mod handles;
pub mod jobs;
pub mod key_cursor;
pub mod lighting_ui;
pub mod page_grid;
pub mod panel_ui;
#[cfg(test)]
mod raster;
pub mod scene2d;
pub mod simulation;
pub mod text_frames;
pub mod text_host;
pub mod view_history;

use openecraft_shell::{commands, gestures, shortcuts, style};

/// `title` of the library item `key` of `kind` as a chooser shows it: with the standard it comes
/// from when that is not General (roadmap 3.6).
pub fn with_standard(prj: &openecraft_core::model::Project, kind: &str, key: &str, title: String) -> String {
    match prj.shadowed(kind, key) {
        Some(standard) => openecraft_i18n::tr_fmt!("{} (standard {})", title, standard),
        None => title,
    }
}

/// What of type `P` is dropped onto `r` this frame. Unlike `Response::dnd_release_payload`
/// it leaves a payload of another type alone: egui takes the payload before it checks
/// the type, so asking for the wrong type first would lose what was dropped.
pub fn dropped<P: std::any::Any + Send + Sync>(r: &egui::Response) -> Option<std::sync::Arc<P>> {
    egui::DragAndDrop::has_payload_of_type::<P>(&r.ctx).then(|| r.dnd_release_payload::<P>()).flatten()
}
