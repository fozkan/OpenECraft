//! Editing aids: typed coordinates, grid size, align and distribute, move the
//! selection by a distance, multiple copy.

use std::collections::BTreeSet;
use crate::commands::Cmd;
use openecraft_api::Plugins;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_core::arrange::{self, Align};
use openecraft_core::geom::p;
use openecraft_core::{ops, render, routing};
use super::edit_copy;
use crate::session::Session;

pub struct ArrangeUi {
    pub coord: String,
    pub core_labels: Option<(u64, u64, bool, f32)>,
    pub show_move: bool,
    pub show_copy: bool,
    /// Distance of Move selection by (mm): nothing moves until one is typed.
    pub move_by: (f32, f32),
    /// Distance between the copies of Multiple copy (mm).
    pub copy_by: (f32, f32),
    pub count: usize,
}

impl Default for ArrangeUi {
    fn default() -> Self {
        ArrangeUi { core_labels: None, coord: String::new(), show_move: false, show_copy: false, move_by: (0.0, 0.0), copy_by: (0.0, 40.0), count: 3 }
    }
}

/// Move selection by and Multiple copy act only for a distance other than zero.
pub fn moves((dx, dy): (f32, f32)) -> bool {
    dx != 0.0 || dy != 0.0
}

pub fn align_title(a: Align) -> &'static str {
    match a {
        Align::Left => tr("Left edges"),
        Align::Center => tr("Horizontal centres"),
        Align::Right => tr("Right edges"),
        Align::Top => tr("Top edges"),
        Align::Middle => tr("Vertical centres"),
        Align::Bottom => tr("Bottom edges"),
    }
}

/// An action of the arrange windows: one undo step each. Every one names the page by row and id.
pub enum Step {
    /// Places the core labels of the cable definition (id), above / left of its line or below / right of it,
    /// with the clearance (mm).
    AlignCoreLabels { page: usize, page_id: u64, definition: u64, before: bool, gap: f32 },
    /// Moves the items by a distance (mm), keeping their connections or not.
    MoveSelection { page: usize, page_id: u64, items: BTreeSet<u64>, by: (f32, f32), keep: bool },
    /// Copies the items `count` times, each copy a distance (mm) further.
    MultipleCopy { page: usize, page_id: u64, items: BTreeSet<u64>, count: usize, by: (f32, f32) },
}

/// What a step did.
#[derive(Debug, PartialEq)]
pub enum Done {
    /// Nothing changed: no item of the action is left.
    Nothing,
    /// How many core labels were placed.
    Aligned(usize),
    Moved,
    /// The ids of the copies.
    Copied(BTreeSet<u64>),
}

fn finite(by: (f32, f32)) -> Result<(), String> {
    if by.0.is_finite() && by.1.is_finite() {
        Ok(())
    } else {
        Err(tr("The distance must be a finite number").to_string())
    }
}

/// The items that are still on the page of the row and the id; an error when that page is gone.
fn present(prj: &openecraft_core::model::Project, page: usize, page_id: u64, items: &BTreeSet<u64>) -> Result<BTreeSet<u64>, String> {
    let Some(pg) = prj.pages.get(page).filter(|pg| pg.id == page_id) else { return Err(tr("No such page").to_string()) };
    let ids: BTreeSet<u64> = ops::all_ids(pg).into_iter().collect();
    Ok(items.intersection(&ids).copied().collect())
}

/// Runs the action `step` as one undo step; a refusal gives the reason and changes nothing.
pub fn arrange_step(session: &mut Session, step: Step) -> Result<Done, String> {
    let mut done = Done::Nothing;
    match step {
        Step::AlignCoreLabels { page, page_id, definition, before, gap } => {
            edit_copy(session, "align_wire_core_labels", |prj| {
                present(prj, page, page_id, &BTreeSet::new())?;
                if !prj.pages[page].cable_defs.iter().any(|d| d.id == definition) {
                    return Ok(());
                }
                done = Done::Aligned(render::align_core_labels(prj, page, definition, before, gap));
                Ok(())
            })?;
        }
        Step::MoveSelection { page, page_id, items, by, keep } => {
            finite(by)?;
            edit_copy(session, "move_selection", |prj| {
                let items = present(prj, page, page_id, &items)?;
                if !items.is_empty() {
                    routing::move_selection_keeping(prj, page, &items, p(by.0, by.1), keep);
                    done = Done::Moved;
                }
                Ok(())
            })?;
        }
        Step::MultipleCopy { page, page_id, items, count, by } => {
            finite(by)?;
            edit_copy(session, "multiple_copy", |prj| {
                let items = present(prj, page, page_id, &items)?;
                if !items.is_empty() {
                    done = Done::Copied(arrange::multiple_copy(prj, page, &items, count, p(by.0, by.1)));
                }
                Ok(())
            })?;
        }
    }
    Ok(done)
}

/// The menu of Align, or of Distribute, for the `selection` on the current page; why it could not be done.
pub fn arrange_menu(session: &mut Session, plugins: &Plugins, selection: &BTreeSet<u64>, cmd: Cmd, ui: &mut egui::Ui) -> Option<String> {
    let page = session.page;
    let mut failed = None;
    if cmd == Cmd::Align {
        let runs = plugins.command("align_items").is_some();
        for a in Align::ALL {
            let button = ui.add_enabled(runs, egui::Button::new(align_title(a)));
            if (if runs { button } else { button.on_disabled_hover_text(tr_fmt!("The plugin {} is switched off", tr("Drawing"))) }).clicked() {
                if let Err(e) = super::command_search::align_selection(session, plugins, page, selection, a) {
                    failed = Some(e);
                }
                ui.close();
            }
        }
    } else {
        let runs = plugins.command("distribute_items").is_some();
        for (label, horizontal) in [(tr("Horizontally"), true), (tr("Vertically"), false)] {
            let button = ui.add_enabled(runs, egui::Button::new(label));
            if (if runs { button } else { button.on_disabled_hover_text(tr_fmt!("The plugin {} is switched off", tr("Drawing"))) }).clicked() {
                if let Err(e) = super::command_search::distribute_selection(session, plugins, page, selection, horizontal) {
                    failed = Some(e);
                }
                ui.close();
            }
        }
    }
    failed
}
