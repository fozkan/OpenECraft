//! The representation types of a macro in the macros pane (roadmap 4.2): the types it holds, a further one taken
//! from the open page or the selected pre-planning segment by the command `set_macro_representation`, and a macro
//! placed on a mounting layout by its panel layout.

use super::*;
use openecraft_core::preplanning as pp;
use serde_json::json;
use std::collections::BTreeMap;

/// The title of a representation type a macro can hold.
pub(super) fn title(key: &str) -> String {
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
pub(super) struct Source {
    page: &'static str,
    segment: bool,
}

/// Whether the card offers to take the type `key` into macro `m`: not its own type, whose items are those of its first
/// variant; saving a macro of the same name replaces them in the variant named there.
fn takes(m: &Macro, key: &str) -> bool {
    key != m.representation_key()
}

/// The representation types of macro `m` and the buttons that take a further one; gives the type clicked.
pub(super) fn card(ui: &mut egui::Ui, m: &Macro, source: &Source) -> Option<&'static str> {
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

impl App {
    /// Where the macros pane takes a further representation type from now.
    pub(super) fn representation_source(&self) -> Source {
        let prj = &self.session.prj;
        Source {
            page: prj.pages.get(self.session.page).map_or(macros::MULTI_LINE, macros::page_representation),
            segment: self.preplanning_ui.selected.is_some_and(|id| pp::segment(prj, id).is_some()),
        }
    }

    /// Macro `i` of the library with the representation type `key` taken from the open page (its selection, on a
    /// mounting layout that of the panel view, otherwise the whole page) or from the selected pre-planning segment.
    pub(super) fn add_macro_representation(&mut self, ctx: &egui::Context, i: usize, key: &str) {
        match self.macro_with_representation(i, key) {
            Ok((m, replaced)) => {
                let msg = if replaced { tr_fmt!("Representation {} of macro {} replaced", title(key), m.name) } else { tr_fmt!("Representation {} added to macro {}", title(key), m.name) };
                self.macro_lib.macros[i] = m;
                self.notify(ctx, msg);
            }
            Err(e) => self.notify_warning(ctx, e),
        }
    }

    /// The answer of `set_macro_representation` for macro `i`: the macro and whether it held the type. It changes
    /// no project.
    fn macro_with_representation(&self, i: usize, key: &str) -> Result<(Macro, bool), String> {
        let command = self.plugins.command("set_macro_representation").ok_or_else(|| tr("The plugin of this command is switched off").to_string())?;
        let prj = &self.session.prj;
        let mut args = json!({ "macro": serde_json::to_string(&self.macro_lib.macros[i]).map_err(|e| e.to_string())?, "representation": key });
        if key == macros::PREPLANNING {
            let id = self.preplanning_ui.selected.filter(|id| pp::segment(prj, *id).is_some()).ok_or_else(|| tr("Select a segment in the pre-planning pane").to_string())?;
            args["segment"] = pp::path(prj, id).into();
        } else {
            let page = &prj.pages[self.session.page];
            args["page"] = page.name.clone().into();
            let ids: Vec<u64> = match page.kind {
                PageKind::Mounting(enclosure) => {
                    let all: Vec<u64> = prj.layout.enclosures.iter().find(|e| e.id == enclosure).map(|e| e.items.iter().map(|x| x.id).collect()).unwrap_or_default();
                    let selected: Vec<u64> = all.iter().copied().filter(|id| self.panel_ui.selection.contains(id)).collect();
                    if selected.is_empty() { all } else { selected }
                }
                _ => self.editor.items(prj, self.session.page).into_iter().collect(),
            };
            if !ids.is_empty() {
                args["ids"] = json!(ids);
            }
        }
        let out = self.plugins.run_read(command, prj, args.as_object().expect("an object"))?;
        let m = serde_json::from_value(out["macro"].clone()).map_err(|e| e.to_string())?;
        Ok((m, out["replaced"] == true))
    }

    /// A window macro placed while a mounting layout is open goes in by its panel layout: the panel view of its
    /// enclosure opens with the tool that places it. Gives whether the open page is a mounting layout (then nothing
    /// else is to be placed).
    pub(crate) fn place_on_mounting(&mut self, ctx: &egui::Context, m: &Macro, values: &BTreeMap<String, String>) -> bool {
        let Some(PageKind::Mounting(enclosure)) = self.session.prj.pages.get(self.session.page).map(|p| p.kind) else { return false };
        if m.kind == MacroKind::Page {
            return false;
        }
        match (m.panel(values), self.session.prj.layout.enclosures.iter().position(|e| e.id == enclosure)) {
            (None, _) => self.notify_warning(ctx, tr_fmt!("Macro {} has no panel layout representation", m.name)),
            (_, None) => self.notify_warning(ctx, tr("The mounting layout shows no enclosure")),
            (Some(pm), Some(ei)) => {
                self.panel_ui.place_macro(&self.session.prj, ei, pm);
                self.show_pane(Pane::LayoutView);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests;
