//! The title bar of the main window drawn by the app (`openecraft_ui::io::OWN_TITLE_BAR`):
//! the main window has no frame of the system, the windows of panes keep theirs. The
//! quick access row is the title bar: dragging it moves the window, a double click
//! maximizes it, its right end has minimize, maximize and close; the edges of the
//! window resize it. Settings › Appearance gives the window the title bar of the system
//! back, for graphics drivers that draw a window without it shifted against the mouse
//! pointer (issue #339); the old Intel drivers known to do so get it without asking
//! ([`frame_needed_by_driver`]).

use egui::{CursorIcon, Rect, ResizeDirection};

/// Width of the edges that resize the window, in points; corners are twice as long.
pub const EDGE: f32 = 5.0;

/// The edges and corners of a window of `rect` that resize it: direction, where and
/// the pointer shown there. Corners come first, they take the pointer where they
/// overlap the edges.
pub fn edges(rect: Rect, edge: f32) -> [(ResizeDirection, Rect, CursorIcon); 8] {
    let (min, max) = (rect.min, rect.max);
    let corner = edge * 2.0;
    let at = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(egui::pos2(x0, y0), egui::pos2(x1, y1));
    [
        (ResizeDirection::NorthWest, at(min.x, min.y, min.x + corner, min.y + corner), CursorIcon::ResizeNorthWest),
        (ResizeDirection::NorthEast, at(max.x - corner, min.y, max.x, min.y + corner), CursorIcon::ResizeNorthEast),
        (ResizeDirection::SouthWest, at(min.x, max.y - corner, min.x + corner, max.y), CursorIcon::ResizeSouthWest),
        (ResizeDirection::SouthEast, at(max.x - corner, max.y - corner, max.x, max.y), CursorIcon::ResizeSouthEast),
        (ResizeDirection::North, at(min.x + corner, min.y, max.x - corner, min.y + edge), CursorIcon::ResizeNorth),
        (ResizeDirection::South, at(min.x + corner, max.y - edge, max.x - corner, max.y), CursorIcon::ResizeSouth),
        (ResizeDirection::West, at(min.x, min.y + corner, min.x + edge, max.y - corner), CursorIcon::ResizeWest),
        (ResizeDirection::East, at(max.x - edge, min.y + corner, max.x, max.y - corner), CursorIcon::ResizeEast),
    ]
}

/// Whether the OpenGL driver draws a window without the frame of the system where the
/// inside of a standard frame would be, shifted against the mouse pointer (#339,
/// egui #2770): Intel's Windows drivers up to build 20.19 (HD Graphics 4400, 4600, 5500
/// and the other chips of 2013 to 2015). The later drivers, from build 21.20 on, and the
/// Mesa drivers of Linux draw it in its place.
pub fn frame_needed_by_driver(vendor: &str, renderer: &str, version: &str) -> bool {
    let intel = |s: &str| s.to_ascii_lowercase().contains("intel");
    if !intel(vendor) && !intel(renderer) {
        return false;
    }
    // "4.3.0 - Build 20.19.15.4835"
    let Some((_, build)) = version.split_once("Build") else { return false };
    let major = build.trim().split('.').next().and_then(|m| m.trim().parse::<u32>().ok());
    major.is_some_and(|m| m <= 20)
}

/// Viewport commands for the title bar's maximize/restore button and double-click:
/// exits fullscreen when fullscreen (and un-maximizes if also maximized), otherwise
/// toggles maximized.
pub fn maximize_or_restore(maximized: bool, fullscreen: bool) -> Vec<egui::ViewportCommand> {
    if fullscreen {
        let mut cmds = vec![egui::ViewportCommand::Fullscreen(false)];
        if maximized {
            cmds.push(egui::ViewportCommand::Maximized(false));
        }
        cmds
    } else {
        vec![egui::ViewportCommand::Maximized(!maximized)]
    }
}

/// Vendor, graphics card and OpenGL version with the driver's version (as the driver
/// names them), for bug reports: a window drawn in the wrong place depends on them.
pub fn graphics_text(vendor: &str, renderer: &str, version: &str) -> String {
    let parts: Vec<&str> = [vendor, renderer].into_iter().map(str::trim).filter(|p| !p.is_empty()).collect();
    let mut text = parts.join(", ");
    let version = version.trim();
    if !version.is_empty() {
        if !text.is_empty() {
            text.push_str(", ");
        }
        // Desktop drivers give the bare number, WebGL and OpenGL ES name themselves.
        if !version.contains("GL") {
            text.push_str("OpenGL ");
        }
        text.push_str(version);
    }
    let mut text: String = text.chars().filter(|c| !c.is_control()).take(200).collect();
    if text.is_empty() {
        text = "unknown".into();
    }
    text
}
