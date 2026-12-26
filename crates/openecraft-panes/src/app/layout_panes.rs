//! The panes of the panel layout (spaces, properties, the 2D / 3D view) and of the wiring and mounting assistants
//! (checklist, workbench). The layout panes draw on a copy of the project ([`ViewCopy`]).

use super::buildings_ui::{buildings_on, buildings_step, roof_properties, Step};
use super::*;
use crate::mounting_ui::{self, MountingUi};
use crate::panel_ui::PanelUi;
use crate::wiring_ui::{self, WiringUi};
use openecraft_api::Plugins;
use openecraft_core::parts::PartsDb;

/// Draws a view of the panel layout on the copy of the project: what it changed in a frame it `may_edit` in is an edit
/// that stays open, one undo step when the gesture ends; otherwise nothing is compared.
pub fn layout_view(session: &mut Session, copy: &mut ViewCopy, panel_ui: &mut PanelUi, db: &PartsDb, may_edit: bool, view: impl FnOnce(&mut PanelUi, &mut Project, &Analysis, &PartsDb)) {
    let prj = copy.get(session);
    view(panel_ui, prj, &session.analysis, db);
    if let Err(e) = copy.finish(session, may_edit) {
        panel_ui.status = e;
    }
}

pub fn layout_spaces_pane(session: &mut Session, plugins: &Plugins, copy: &mut ViewCopy, panel_ui: &mut PanelUi, db: &PartsDb, ui: &mut egui::Ui) {
    panel_ui.buildings_off = !buildings_on(plugins);
    let may_edit = view_may_edit(ui.ctx(), ui.max_rect());
    layout_view(session, copy, panel_ui, db, may_edit, |v, prj, _, db| v.navigator(ui, prj, db));
    // New building runs the command of the buildings plugin, as in the Buildings pane.
    if std::mem::take(&mut panel_ui.new_building) {
        match buildings_step(session, plugins, Step::AddBuilding) {
            Ok(done) => {
                if let Some(bi) = done.added.and_then(|id| session.prj.layout.buildings.iter().position(|b| b.id == id)) {
                    panel_ui.building_added(&session.prj, bi);
                }
            }
            Err(e) => panel_ui.status = e,
        }
    }
}

pub fn layout_properties_pane(session: &mut Session, plugins: &Plugins, copy: &mut ViewCopy, panel_ui: &mut PanelUi, db: &PartsDb, ui: &mut egui::Ui) {
    // The pane as shown, not the content the scroll area holds.
    let rect = ui.max_rect();
    egui::ScrollArea::vertical().id_salt("panel_props").auto_shrink([false, false]).show(ui, |ui| {
        if !roof_properties(session, plugins, panel_ui, ui) {
            let may_edit = view_may_edit(ui.ctx(), rect);
            layout_view(session, copy, panel_ui, db, may_edit, |v, prj, an, db| v.properties(ui, prj, an, db));
        }
    });
}

pub fn layout_view_pane(session: &mut Session, copy: &mut ViewCopy, panel_ui: &mut PanelUi, db: &PartsDb, ui: &mut egui::Ui) {
    // The active view takes its keys (Delete, Rotate) wherever the pointer is.
    let keys = panel_ui.keys_active && ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { .. })));
    // What the ribbon asked for is done as the view is drawn, with the pointer over the ribbon.
    let may_edit = keys || panel_ui.hand_asks() || view_may_edit(ui.ctx(), ui.max_rect());
    layout_view(session, copy, panel_ui, db, may_edit, |v, prj, an, db| v.canvas(ui, prj, an, db));
}

/// The checklist of the mounting or the wiring assistant. Gives why clicks were refused.
pub fn wiring_checklist_pane(session: &mut Session, plugins: &Plugins, mounting: &mut MountingUi, wiring: &mut WiringUi, panel_ui: &mut PanelUi, ui: &mut egui::Ui) -> Vec<String> {
    mounting.mode_switch(ui);
    if mounting.active {
        let actions = mounting.checklist(ui, &session.prj, panel_ui);
        mounting_actions(session, plugins, mounting, panel_ui, actions)
    } else {
        let actions = wiring.checklist(ui, &session.prj, &session.analysis, panel_ui);
        wiring_actions(session, wiring, panel_ui, actions)
    }
}

/// The workbench of the mounting or the wiring assistant. `details_hidden` stays hidden in both assistants and in the
/// next session. Gives why clicks were refused.
pub fn wiring_workbench_pane(session: &mut Session, plugins: &Plugins, mounting: &mut MountingUi, wiring: &mut WiringUi, panel_ui: &mut PanelUi, details_hidden: &mut bool, ui: &mut egui::Ui) -> Vec<String> {
    wiring.details_hidden = *details_hidden;
    mounting.details_hidden = *details_hidden;
    let errors = if mounting.active {
        let actions = mounting.workbench(ui, &session.prj, &session.analysis, panel_ui);
        mounting_actions(session, plugins, mounting, panel_ui, actions)
    } else {
        let actions = wiring.workbench(ui, &session.prj, &session.analysis, panel_ui);
        wiring_actions(session, wiring, panel_ui, actions)
    };
    *details_hidden = if mounting.active { mounting.details_hidden } else { wiring.details_hidden };
    errors
}

/// Runs the clicks of the mounting assistant, one undo step each; gives why some were refused.
fn mounting_actions(session: &mut Session, plugins: &Plugins, mounting: &mut MountingUi, panel_ui: &mut PanelUi, actions: Vec<mounting_ui::Action>) -> Vec<String> {
    actions.into_iter().filter_map(|a| mounting.apply(session, plugins, panel_ui, a).err()).collect()
}

/// Runs the clicks of the wiring assistant, one undo step each; gives why some were refused.
fn wiring_actions(session: &mut Session, wiring: &mut WiringUi, panel_ui: &mut PanelUi, actions: Vec<wiring_ui::Action>) -> Vec<String> {
    actions.into_iter().filter_map(|a| wiring.apply(session, panel_ui, a).err()).collect()
}
