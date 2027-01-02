//! Runs the commands of `crate::commands` for the ribbon, the backstage, the quick
//! access row, the context menus, the command search and the shortcuts: whether a
//! command can run now, whether a toggle is on, the entries of the menus that change
//! with the project, and the global shortcuts.

use crate::commands::{self, Cmd};
use openecraft_core::collab::{FunctionRight, ProjectRight, Right, Rights};
use openecraft_i18n::tr;
use openecraft_ui::icons;

/// The right per function a command of the shell needs (roadmap 4.11).
fn function(cmd: Cmd) -> Option<FunctionRight> {
    use Cmd as C;
    Some(match cmd {
        C::SaveAs | C::SaveAsSplit | C::SaveAsProjectTemplate | C::CopyProject | C::RescueCopy | C::ShareLink | C::CheckInVault | C::ExportSettings | C::PrintAll | C::PrintPage | C::PdfInLanguage | C::LayoutNcData | C::WiringExport | C::SimulationExport => FunctionRight::Export,
        C::EditSymbol | C::CopySymbolToProject | C::SyncLibrary | C::AddPluginSymbols | C::SavePageAsTemplate | C::ImportSymbols | C::ImportPageTemplates | C::ImportPlotStyles => FunctionRight::EditLibrary,
        C::ImportParts => FunctionRight::EditParts,
        C::UpdateReportBlocks => FunctionRight::Generate,
        _ => return None,
    })
}

/// Commands that change the project data, not the items of a page; a new page is one of them.
fn changes_data(cmd: Cmd) -> bool {
    use Cmd as C;
    matches!(
        cmd,
        C::EditSymbol | C::SyncLibrary | C::AddPluginSymbols | C::SavePageAsTemplate | C::ImportSymbols | C::ImportPageTemplates | C::ImportPlotStyles | C::ImportSettings | C::ImportKicadBoard | C::ImportParts
            | C::NewSchematicPage | C::NewPage | C::NewSubPage | C::NewSection | C::NewDocumentPage | C::DuplicatePage | C::PastePages | C::PastePagesAdapted | C::NewDevice | C::NewTerminalStrip | C::UpdateReportBlocks
            | C::LayoutMountingPage | C::LayoutDrillingPage | C::LayoutModelViewPage | C::NewEnclosure | C::NewRoom
            | C::LayoutRail | C::LayoutDuct | C::LayoutBusbar | C::LayoutCutout | C::LayoutPlatePlane | C::LayoutPartition | C::LayoutBarrier | C::LayoutSwingFrame | C::LayoutRoutingPath | C::LayoutReservation
            | C::LayoutRouteByHand | C::LayoutFollowRoute | C::LayoutSlantRoute | C::LayoutRouteAutomatically
            | C::LayoutDrawWalls | C::LayoutInnerWalls | C::LayoutRoomDoor | C::LayoutRoomWindow | C::LayoutRoomPenetration | C::LayoutRoomEntry | C::LayoutPlotBoundary
            | C::LayoutDimHorizontal | C::LayoutDimVertical | C::LayoutDimAligned
    )
}

/// The right (its English title) `cmd` lacks on the open project: the command is greyed out and says so. `layout`: Cut,
/// Paste and Delete act on the panel layout, which is project data.
pub fn missing_right(cmd: Cmd, layout: bool, rights: &Rights) -> Option<&'static str> {
    if let Some(right) = function(cmd).filter(|r| !rights.may_function(*r)) {
        return Some(right.title());
    }
    let data = changes_data(cmd) || (layout && matches!(cmd, Cmd::Cut | Cmd::Paste | Cmd::Delete));
    let right = if data {
        ProjectRight::EditProject
    // It draws on another page than the current one, which may be released.
    } else if commands::changes_page(cmd) || matches!(cmd, Cmd::PlaceInAnotherRepresentation | Cmd::UnplaceFunction) {
        ProjectRight::EditPages
    } else {
        return None;
    };
    (!rights.may(right)).then(|| right.title())
}

/// A command as its buttons show it.
pub struct CommandState {
    pub cmd: Cmd,
    /// It can run now.
    pub enabled: bool,
    pub on: bool,
    /// The right the user lacks for it.
    pub refusal: Option<String>,
}

/// A command as an icon button; whether it was clicked.
pub fn command_icon(ui: &mut egui::Ui, shortcuts: &crate::shortcuts::Shortcuts, state: &CommandState) -> bool {
    let def = commands::def(state.cmd);
    let keys = shortcuts.cmd_text(state.cmd);
    let label = if keys.is_empty() { tr(def.title).to_string() } else { format!("{} ({keys})", tr(def.title)) };
    let r = ui.add_enabled_ui(state.enabled, |ui| icons::toggle_button(ui, def.icon, &label, state.on)).inner;
    let r = match &state.refusal {
        Some(why) => r.on_disabled_hover_text(why),
        None => r,
    };
    r.clicked()
}

/// Commands that change the panel layout alone. `layout`: Cut, Paste and Delete act on it.
pub fn changes_layout(cmd: Cmd, layout: bool) -> bool {
    use Cmd as C;
    let edits = matches!(cmd, C::Cut | C::Paste | C::Delete | C::DeleteCompletely);
    layout && edits
        || matches!(
            cmd,
            C::NewEnclosure | C::NewRoom
                | C::LayoutRail | C::LayoutDuct | C::LayoutBusbar | C::LayoutCutout | C::LayoutPlatePlane | C::LayoutPartition | C::LayoutBarrier | C::LayoutSwingFrame | C::LayoutRoutingPath | C::LayoutReservation
                | C::LayoutRouteByHand | C::LayoutFollowRoute | C::LayoutSlantRoute | C::LayoutRouteAutomatically
                | C::LayoutAccessory | C::Layout3dMacro | C::LayoutWallPart | C::LayoutInstallation | C::LayoutRackPart | C::LayoutFloorPart | C::LayoutPipeRun
                | C::LayoutDrawWalls | C::LayoutInnerWalls | C::LayoutRoomDoor | C::LayoutRoomWindow | C::LayoutRoomPenetration | C::LayoutRoomEntry
                | C::LayoutDimHorizontal | C::LayoutDimVertical | C::LayoutDimAligned
                | C::LayoutPlotBoundary | C::LayoutReferencePoint | C::LayoutMoveBuildings | C::LayoutEarthing | C::LayoutCoversOff
        )
}

pub fn close_command_menu(ui: &egui::Ui) {
    // The same buttons appear in Settings, where close() would collapse the window.
    if egui::containers::menu::is_in_menu(ui) {
        ui.close();
    }
}

#[cfg(test)]
mod tests;
