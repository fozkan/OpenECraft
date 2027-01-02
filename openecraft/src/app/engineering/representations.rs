//! What the macros pane asks for the representation types of a macro (roadmap 4.2): a further one taken
//! from the open page or the selected pre-planning segment by the command `set_macro_representation`, and a macro
//! placed on a mounting layout by its panel layout.

use super::*;
use openecraft_core::model::PageKind;
use openecraft_core::preplanning as pp;
use openecraft_panes::app::engineering::representations::{title, Source};
use serde_json::json;
use std::collections::BTreeMap;

impl App {
    /// Where the macros pane takes a further representation type from now.
    pub(crate) fn representation_source(&self) -> Source {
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
        if m.is_page() {
            return false;
        }
        let values = match m.texts(values) {
            Ok(values) => values,
            Err(e) => {
                self.notify_warning(ctx, e);
                return true;
            }
        };
        match (m.panel(&values), self.session.prj.layout.enclosures.iter().position(|e| e.id == enclosure)) {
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
