//! The representation types of a macro in the macros pane (roadmap 4.2): the types it holds and the buttons that take a
//! further one from the open page or the selected pre-planning segment.

use egui::RichText;
use openecraft_core::macros::{self, Macro};
use openecraft_i18n::tr;

/// The title of a representation type a macro can hold.
pub fn title(key: &str) -> String {
    match key {
        macros::SINGLE_LINE => tr("Single-line"),
        macros::PANEL_2D => tr("Panel layout"),
        macros::PREPLANNING => tr("Pre-planning"),
        _ => tr("Multi-line"),
    }
    .to_string()
}

/// The button that takes the representation type `key` into the macro.
fn take_text(key: &str) -> String {
    match key {
        macros::SINGLE_LINE => tr("Take single-line from the open page"),
        macros::PANEL_2D => tr("Take the panel layout from the open mounting layout"),
        macros::PREPLANNING => tr("Take pre-planning from the selected segment"),
        _ => tr("Take multi-line from the open page"),
    }
    .to_string()
}

/// Where a further representation type comes from: the type of the open page and whether a segment is selected in
/// the pre-planning pane.
pub struct Source {
    pub page: &'static str,
    pub segment: bool,
}

/// Whether the card offers to take the type `key` into macro `m`: not its own type, whose items are those of its first
/// variant; saving a macro of the same name replaces them in the variant named there.
pub fn takes(m: &Macro, key: &str) -> bool {
    key != m.representation_key()
}

/// The representation types of macro `m` and the buttons that take a further one; gives the type clicked.
pub fn card(ui: &mut egui::Ui, m: &Macro, source: &Source) -> Option<&'static str> {
    let mut take = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Representation types"));
        for key in m.representation_keys() {
            ui.label(RichText::new(title(key)).strong());
        }
    });
    ui.horizontal_wrapped(|ui| {
        let page = ui.add_enabled(takes(m, source.page), egui::Button::new(take_text(source.page)));
        let page = page.on_hover_text(tr("The selection, or the whole page when nothing is selected"));
        if page.on_disabled_hover_text(tr("The macro's own drawing: save the selection or the page as a macro of the same name to replace it")).clicked() {
            take = Some(source.page);
        }
        if ui.add_enabled(source.segment, egui::Button::new(take_text(macros::PREPLANNING))).on_disabled_hover_text(tr("Select a segment in the pre-planning pane")).clicked() {
            take = Some(macros::PREPLANNING);
        }
    });
    take
}
