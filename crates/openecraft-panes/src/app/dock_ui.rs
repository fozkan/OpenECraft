//! The docked panes (see `crate::dock`): every pane drawn by the app, its tab title,
//! the pane menu (split, float, windows, close, help), the page tabs above the page and
//! the panes floating as windows.

use super::*;
use crate::dock::{self, Pane};
use crate::editor::CanvasOutput;
use crate::page_views::Place;
use crate::session::HeldCopy;
use openecraft_core::structure;

/// What the pane menu of a tab bar asked for.
pub enum PaneRequest {
    Show(Pane),
    Float(Pane),
    Close(Pane),
    Help(Pane),
    /// A closed pane (the second) as a tab beside the pane.
    AddNew(Pane, Pane),
    /// Beside its tabs: on the right (`Horizontal`) or below.
    Split(Pane, egui_tiles::LinearDir),
    /// Into a window of its own.
    NewWindow(Pane),
    /// Dragged with Ctrl and let go: into a window of its own there (its place on the
    /// monitors), else floating in the editor.
    Undock(Pane, crate::pane_windows::Geometry),
    /// Into the window of panes with this id.
    MoveTo(Pane, u32),
    /// Out of its window into the main window.
    Back(Pane),
    /// To a tab on its edge of the dock.
    Hide(Pane),
    /// Per-document override of whether the left or right side panel auto-hides while active.
    AutoHideSide(Pane, dock::Edge, bool),
}


/// Draws a tab the way egui_tiles does (the title, the close button, dragging) with
/// the given margin beside the title.
pub struct PlainTab(pub egui::WidgetText, pub f32);

impl egui_tiles::Behavior<Pane> for PlainTab {
    fn pane_ui(&mut self, _ui: &mut egui::Ui, _tile: egui_tiles::TileId, _pane: &mut Pane) -> egui_tiles::UiResponse {
        egui_tiles::UiResponse::None
    }

    fn tab_title_for_pane(&mut self, _pane: &Pane) -> egui::WidgetText {
        self.0.clone()
    }

    fn tab_title_for_tile(&mut self, _tiles: &egui_tiles::Tiles<Pane>, _tile: egui_tiles::TileId) -> egui::WidgetText {
        self.0.clone()
    }

    fn tab_title_spacing(&self, _visuals: &egui::Visuals) -> f32 {
        self.1
    }
}

/// The icon of a pane (of the command that shows it).
pub fn pane_icon(pane: Pane) -> Icon {
    crate::commands::for_pane(pane).map(|c| crate::commands::def(c).icon).unwrap_or(Icon::File)
}



/// Changes the project by `f` on a copy of it as written so far and applies what changed as open ops
/// (`engine::diff`): they join the edit still open, the symbol the page editor has just placed, in its undo
/// step at the next commit. When the ops do not fit nothing changes and the error is given.
fn follow_placing(session: &mut Session, f: impl FnOnce(&mut Project)) -> Result<(), String> {
    let mut next = (*session.prj).clone();
    f(&mut next);
    next.follow_library_ids(&session.prj);
    let ops = openecraft_core::engine::diff(&session.prj, &next);
    if ops.is_empty() {
        return Ok(());
    }
    // Refused at the commit it would take the symbol with it.
    if let Some(why) = openecraft_core::engine::brings_not_finite(&session.prj, &ops) {
        return Err(why);
    }
    session.apply_ops(ops.into_iter().map(openecraft_core::engine::Op::Typed).collect()).map_err(|e| e.to_string())
}

/// A symbol was placed with a part chosen in the Insert center: the part goes to its device, in the undo
/// step of the placing.
pub fn assign_placed_part(session: &mut Session, db: &openecraft_core::parts::PartsDb, page: usize, id: u64, number: &str) -> Result<(), String> {
    follow_placing(session, |prj| _ = openecraft_core::parts::assign_placed_function_part(prj, db, page, id, number))
}

/// A PLC channel was placed from the symbol library: its card gets the one catalog part that owns its
/// channels, in the undo step of the placing.
pub fn link_placed_channel(session: &mut Session, db: &openecraft_core::parts::PartsDb, page: usize, id: u64) -> Result<(), String> {
    let Some(tag) = session.prj.pages.get(page).and_then(|p| p.symbols.iter().find(|s| s.id == id && s.sym.starts_with("user:ema:"))).map(|s| s.tag.clone()) else { return Ok(()) };
    follow_placing(session, |prj| openecraft_core::parts::link_unassigned_plc_parts(prj, db, Some(&tag)))
}

/// What the page tabs read of the window.
pub struct TabsEnv<'a> {
    /// The ids of the pages with a tab, in their order.
    pub tabs: &'a [u64],
    /// The project of the window.
    pub project: u32,
    /// The page shown is frozen.
    pub frozen: bool,
    /// Panes can go into windows of their own.
    pub own_windows: bool,
    /// The tabs can be closed: there are several.
    pub closable: bool,
    /// What of the pages may not be edited.
    pub limits: remote_ui::PageLimits<'a>,
}

/// What the page tabs ask of the window: pages by their index (`goto`, `properties`) or id.
#[derive(Default)]
pub struct TabsOut {
    pub new_page: bool,
    pub freeze: bool,
    pub goto: Option<usize>,
    pub properties: Option<usize>,
    pub close: Option<u64>,
    /// A page as a second page beside this one.
    pub second: Option<(Place, u64)>,
    /// The tab being dragged, and whether it was released.
    pub dragged: Option<(u64, bool)>,
}

/// Tabs of the pages opened lately, in the order of the pages; a click shows the page,
/// the cross closes the tab.
pub fn page_tabs(session: &Session, env: &TabsEnv<'_>, ui: &mut egui::Ui) -> TabsOut {
    let mut out = TabsOut::default();
    let current = session.prj.pages.get(session.page).map(|p| p.id);
    let main = env.project == crate::projects::MAIN;
    // Dragged out a page opens as a second page, which the main project alone has.
    let sense = if env.own_windows && main { egui::Sense::click_and_drag() } else { egui::Sense::click() };
    // A finger scrolls the tabs.
    let touch = ui.input(|i| i.any_touches() || i.events.iter().any(|e| matches!(e, egui::Event::Touch { .. })));
    // The tab of the page shown is scrolled into view when the page changes.
    let seen = ui.scope_id().with(("page_tab_seen", env.project));
    let turned = ui.data(|d| d.get_temp::<Option<u64>>(seen)) != Some(current);
    ui.data_mut(|d| d.insert_temp(seen, current));
    openecraft_ui::ui_kit::row_from_right(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if icons::button(ui, Icon::Plus, tr("New schematic page")).clicked() {
            out.new_page = true;
        }
        if main {
            let tip = tr("Freeze page: cross references and jumps from the navigators open their target in a second page");
            if icons::toggle_button(ui, Icon::Pin, tip, env.frozen).clicked() {
                out.freeze = true;
            }
        }
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            egui::ScrollArea::horizontal()
                .id_salt(("page_tabs_bar", env.project))
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for &id in env.tabs {
                            let Some((i, pg)) = session.prj.pages.iter().enumerate().find(|(_, p)| p.id == id) else { continue };
                            let name = structure::page_full_name(pg);
                            let full = if pg.description.is_empty() { name } else { format!("{name}  {}", pg.description) };
                            let label = dock::truncate_label(&full, 28);
                            let read_only = env.limits.read_only(id);
                            let shown = if read_only.is_some() { format!("{label} 🔒") } else { label.clone() };
                            let mut r = ui.add(egui::Button::selectable(Some(id) == current, RichText::new(shown).small()).sense(sense));
                            if label != full {
                                r = r.on_hover_text(&full);
                            }
                            if let Some(why) = read_only {
                                r = r.on_hover_text(why);
                            }
                            if turned && Some(id) == current {
                                r.scroll_to_me(None);
                            }
                            if r.clicked() {
                                out.goto = Some(i);
                            }
                            if r.middle_clicked() {
                                out.close = Some(id);
                            }
                            if touch && r.dragged() {
                                ui.scroll_with_delta_animation(egui::vec2(r.drag_delta().x, 0.0), egui::style::ScrollAnimation::none());
                            } else if !touch && (r.dragged_by(egui::PointerButton::Primary) || r.drag_stopped_by(egui::PointerButton::Primary)) {
                                out.dragged = Some((id, r.drag_stopped()));
                            }
                            r.context_menu(|ui| {
                                if ui.button(tr("Page properties…")).clicked() {
                                    out.properties = Some(i);
                                    ui.close();
                                }
                                ui.separator();
                                if icons::text_button(ui, Icon::SplitRight, tr("Second page on the right")).clicked() {
                                    out.second = Some((Place::Right, id));
                                    ui.close();
                                }
                                if icons::text_button(ui, Icon::SplitDown, tr("Second page below")).clicked() {
                                    out.second = Some((Place::Below, id));
                                    ui.close();
                                }
                                if env.own_windows && icons::text_button(ui, Icon::Float, tr("Open in new window")).on_hover_text(tr("Shows the page as a second page in a window of its own, to move to another monitor")).clicked() {
                                    out.second = Some((Place::Window, id));
                                    ui.close();
                                }
                                let mut on = env.frozen;
                                if ui.checkbox(&mut on, tr("Freeze page")).clicked() {
                                    out.freeze = true;
                                    ui.close();
                                }
                                ui.separator();
                                if env.closable && ui.button(tr("Close page tab")).clicked() {
                                    out.close = Some(id);
                                    ui.close();
                                }
                            });
                            if env.closable && Some(id) == current && icons::button(ui, Icon::Close, tr("Close page tab")).clicked() {
                                out.close = Some(id);
                            }
                        }
                    });
                });
        });
    });
    out
}

/// The page being edited. Its change of this frame becomes ops of the session; when they do not fit nothing changes and
/// the error comes with what the page editor asks.
///
/// The page is read where it lies; a frame that writes it gives its change as ops, an edit that stays open until the
/// gesture ends (the commit after it makes it one undo step). A drag keeps the copy in `held` between its frames, so
/// that a frame of it copies nothing.
pub fn page_pane(session: &mut Session, editor: &mut Editor, held: &mut HeldCopy, idx: &Index, ui: &mut egui::Ui) -> (CanvasOutput, Option<String>) {
    session.draw_analysis(true);
    let mut prj = openecraft_core::engine::CopyOnWrite::with_copy(&session.prj, held.take(&session.prj));
    editor.shown_state = Some(session.shown_state());
    let out = editor.ui(ui, &mut prj, session.page, idx, &session.analysis);
    let ops = prj.ops();
    let copy = prj.into_copy().filter(|_| editor.busy());
    session.draw_analysis(false);
    let failure = match session.apply_typed(ops) {
        Ok(()) => {
            held.keep(&session.prj, copy);
            None
        }
        Err(e) => Some(e.to_string()),
    };
    (out, failure)
}

#[cfg(test)]
mod tests;
