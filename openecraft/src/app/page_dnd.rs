use super::*;
use openecraft_core::sections;
use crate::projects::PageDrop;
use openecraft_panes::app::navigator::PageAction;
pub(crate) use openecraft_panes::app::page_dnd::*;

impl App {
    /// Page `page` with the pages marked beside it, or alone when it is not marked.
    fn pages_with(&self, page: usize) -> Vec<usize> {
        if self.page_marks.is_marked(page) { self.page_marks.chosen(page, self.session.prj.pages.len(), self.page_stamp()) } else { vec![page] }
    }

    /// Opens the window that moves page `page`, with those marked beside it, to another structure; refused like other
    /// edits of them when one is released, locked by another user or outside the working sections.
    pub(super) fn ask_page_move(&mut self, ctx: &egui::Context, page: usize, to: &openecraft_panes::app::page_move_ui::Target) {
        let pages = self.pages_with(page);
        let prj = &self.session.prj;
        let refused = pages.iter().find_map(|&i| if prj.pages.get(i)?.locked { Some(tr("Released pages cannot be moved").to_string()) } else { self.page_read_only(i) });
        if let Some(why) = refused {
            return self.notify_error(ctx, why);
        }
        let ids = pages.iter().filter_map(|&i| prj.pages.get(i)).map(|pg| pg.id).collect();
        self.page_move = Some((self.current, openecraft_panes::app::page_move_ui::PageMoveUi::new(ids, to)));
    }

    /// The window of [`App::ask_page_move`].
    pub(super) fn page_move_window(&mut self, ctx: &egui::Context) {
        // With the window of another project in front it waits.
        let Some((project, mut ask)) = self.page_move.take_if(|(project, _)| *project == self.current) else { return };
        let (window, esc) = self.dialogs.window(ctx, tr("Move to structure"), "page_move", None);
        let (mut open, mut run) = (!esc, false);
        window.open(&mut open).resizable(false).show(ctx, |ui| run = ask.ui(ui, &self.session.prj));
        if run {
            match super::commands_ui::command_step(&mut self.session, &self.plugins, "move_pages", ask.args()) {
                Ok(done) => {
                    let kept: Vec<&str> = done["devices_kept"].as_array().into_iter().flatten().filter_map(|t| t.as_str()).collect();
                    if !kept.is_empty() {
                        self.notify(ctx, tr_fmt!("{} devices keep their structure, as their new tags are used already: {}", kept.len(), kept.join(", ")));
                    }
                    return;
                }
                // The window stays with what was chosen.
                Err(e) => self.notify_error(ctx, e),
            }
        }
        if open {
            self.page_move = Some((project, ask));
        }
    }

    /// What the drop does.
    pub(super) fn describe_drop(&self, dragged: Dragged, drop: Option<DropAt>) -> Outcome {
        let prj = &self.session.prj;
        match dragged {
            Dragged::Page(p) => {
                let pg = prj.pages.get(p).ok_or_else(|| tr("No such page").to_string())?;
                if pg.locked {
                    return Err(tr("Released pages cannot be moved").to_string());
                }
                let holder = self.remote.shared.as_ref().and_then(|sh| sh.holder(openecraft_core::collab::Target::Page(pg.id)).map(|l| sh.named(&l.user)));
                if let Some(user) = holder {
                    return Err(tr_fmt!("Locked by {} on the project server – read only", user));
                }
            }
            Dragged::Section(id) => {
                if sections::get(prj, id).is_none() {
                    return Err(tr("No such section").to_string());
                }
            }
        }
        let Some(drop) = drop else {
            return Ok(Some(if prj.sections.is_empty() { tr("Drop between the pages") } else { tr("Drop between the rows or onto a section") }.to_string()));
        };
        if unchanged(prj, dragged, drop) {
            return Ok(None);
        }
        match (dragged, drop) {
            (Dragged::Page(p), DropAt::Group { like, aspects }) => {
                let to = group_target(prj, like, aspects);
                let mut dt = structure::Dt::default();
                to.iter().for_each(|(a, id)| dt.get_mut(*a).clone_from(id));
                let moves = openecraft_core::ops::PageMove { pages: self.pages_with(p), to, ..Default::default() }.moving(prj);
                let name = Some(dt.structure()).filter(|s| !s.is_empty()).unwrap_or_else(|| tr("(no structure)").to_string());
                Ok((!moves.is_empty()).then(|| tr_fmt!("Moves to {}", name)))
            }
            (Dragged::Page(p), DropAt::Page { section, .. }) => Ok(Some(if sections::of_page(prj, p) == section {
                tr("Changes the page order; the name stays").to_string()
            } else if section == 0 {
                tr_fmt!("Moves to the top level as page {}", sections::moved_name(prj, p, 0))
            } else {
                tr_fmt!("Moves to {} as page {}", sections::title(prj, section), sections::moved_name(prj, p, section))
            })),
            (Dragged::Section(id), DropAt::Section { parent, before }) => {
                let number = sections::number_after_move(prj, id, parent, before).map_err(|e| tr(e).to_string())?;
                let mut text = tr_fmt!("Becomes section {}", number);
                let ids = sections::subtree(prj, id);
                if prj.pages.iter().any(|p| p.locked && ids.contains(&p.section)) {
                    text = format!("{text}\n{}", tr("Released pages in it keep their names"));
                }
                Ok(Some(text))
            }
            _ => Ok(None),
        }
    }

    /// Shows the drop of the page list (marker, label at the pointer, cursor), opens a
    /// section held over and carries out the drop when the button is released.
    pub(super) fn page_drop(&mut self, painter: &egui::Painter, probe: &Probe) -> PageAction {
        let ctx = painter.ctx().clone();
        let Some(dragged) = probe.dragged else {
            self.page_drag = DragState::default();
            return PageAction::None;
        };
        // The payload is seen by the lists of every window; the drag is held in the window
        // whose mouse button is down (the system sends the pointer to it alone).
        if !ctx.input(|i| i.pointer.any_down() || i.pointer.any_released()) {
            return PageAction::None;
        }
        let now = ctx.input(|i| i.time);
        // Opening a collapsed section the drag is held over.
        match (probe.over_section, self.page_drag.hold) {
            (Some((id, header)), Some((held, since))) if id == held => {
                let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(&ctx, header, true);
                if now - since < HOLD_OPEN {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(HOLD_OPEN - (now - since)));
                } else if !state.is_open() {
                    state.set_open(true);
                    state.store(&ctx);
                    ctx.request_repaint();
                }
            }
            (Some((id, _)), _) => self.page_drag.hold = Some((id, now)),
            (None, _) => self.page_drag.hold = None,
        }
        let drop = probe.target.map(|(d, _)| d);
        if let Some(at) = ctx.input(|i| Some(i.viewport().inner_rect?.min + i.pointer.latest_pos()?.to_vec2())) {
            self.page_drag.screen = Some(at);
        }
        // Held over the window of another project, on top where it lies, the page is
        // copied there; over a place of its own list it is moved, whatever lies behind.
        let elsewhere = match (dragged, self.page_drag.screen, drop) {
            (Dragged::Page(_), Some(at), None) => self.page_drop_project(&ctx, at),
            _ => PageDrop::Here,
        };
        let key = (self.current, dragged, drop, elsewhere);
        let text = match &self.page_drag.described {
            Some((k, text)) if *k == key => text.clone(),
            _ => {
                let text = match elsewhere {
                    PageDrop::Here => self.describe_drop(dragged, drop),
                    PageDrop::Into(to) => self.describe_copy(dragged, to),
                    PageDrop::Unclear => Err(tr("Several windows lie under the pointer: click the one to drop the page into and drag the page again.").to_string()),
                };
                self.page_drag.described = Some((key, text.clone()));
                text
            }
        };
        let here = elsewhere == PageDrop::Here;
        let valid = here && drop.is_some() && matches!(text, Ok(Some(_)));
        let selection = ctx.global_style().visuals.selection;
        let color = selection.stroke.color;
        if let (true, Some((_, mark))) = (valid, probe.target) {
            match mark {
                Mark::Line { y, left } => {
                    let right = painter.clip_rect().right() - 2.0;
                    painter.hline(left..=right, y, egui::Stroke::new(2.0, color));
                    painter.circle_stroke(egui::pos2(left, y), 3.0, egui::Stroke::new(1.5, color));
                }
                Mark::Into(rect) => {
                    painter.rect_filled(rect, 2.0, selection.bg_fill.gamma_multiply(0.4));
                    painter.rect_stroke(rect, 2.0, egui::Stroke::new(1.5, color), egui::StrokeKind::Inside);
                }
            }
        }
        let refused = probe.refused && here;
        if text.is_err() || refused {
            ctx.set_cursor_icon(egui::CursorIcon::NoDrop);
        }
        self.drag_label(&ctx, dragged, &text, refused);
        if !ctx.input(|i| i.pointer.primary_released()) {
            return PageAction::None;
        }
        egui::DragAndDrop::clear_payload(&ctx);
        let screen = std::mem::take(&mut self.page_drag).screen;
        if let Dragged::Page(p) = dragged {
            match (elsewhere, &text) {
                (PageDrop::Here, _) => {}
                (PageDrop::Into(to), Ok(_)) => {
                    if let Some(id) = self.session.prj.pages.get(p).map(|pg| pg.id) {
                        self.copy_pages_to(&ctx, &[id], to);
                    }
                    return PageAction::None;
                }
                // Refused, or unclear (always described as an error).
                (_, text) => {
                    if let Err(e) = text {
                        self.notify_error(&ctx, e.clone());
                    }
                    return PageAction::None;
                }
            }
            // Released outside the window where the system does not tell where the windows
            // are (Wayland): the way that copies without them.
            let outside = ctx.input(|i| i.pointer.latest_pos().is_some_and(|at| !i.content_rect().contains(at)));
            if screen.is_none() && outside && !self.copy_targets().is_empty() {
                self.notify(&ctx, tr("The system does not tell where the windows are: copy the page with its right-click menu › Copy to project."));
                return PageAction::None;
            }
        }
        match (valid && !probe.refused, dragged, drop) {
            (true, Dragged::Page(p), Some(DropAt::Page { section, before })) => PageAction::Section(sections_ui::SectionAction::MovePageTo(p, section, before)),
            (true, Dragged::Page(p), Some(DropAt::Group { like, aspects })) => PageAction::Structure(p, group_target(&self.session.prj, like, aspects)),
            (true, Dragged::Section(id), Some(DropAt::Section { parent, before })) => PageAction::Section(sections_ui::SectionAction::MoveSectionTo(id, parent, before)),
            _ => PageAction::None,
        }
    }

    /// The label under the pointer: what is dragged and what the drop does.
    fn drag_label(&self, ctx: &egui::Context, dragged: Dragged, text: &Outcome, refused: bool) {
        let Some(pos) = ctx.pointer_latest_pos() else { return };
        let prj = &self.session.prj;
        let title = match dragged {
            Dragged::Page(p) => prj.pages.get(p).map(|pg| format!("{}   {}", structure::page_full_name(pg), pg.description)).unwrap_or_default(),
            Dragged::Section(id) => sections::title(prj, id),
        };
        let kind = match dragged {
            Dragged::Page(p) => prj.pages.get(p).map(|pg| pg.kind),
            Dragged::Section(_) => None,
        };
        egui::Area::new(egui::Id::unique("page_drag_label")).order(egui::Order::Tooltip).fixed_pos(pos + egui::vec2(16.0, 12.0)).interactable(false).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_max_width(320.0);
                match kind {
                    Some(kind) => {
                        egui::WidgetAtom::new((super::navigator::page_icon(kind), RichText::new(title).strong())).show(ui);
                    }
                    None => {
                        ui.label(RichText::new(title).strong());
                    }
                }
                match (text, refused) {
                    (Err(e), _) => {
                        ui.colored_label(crate::style::error(), e);
                    }
                    (_, true) => {
                        ui.colored_label(crate::style::error(), tr("A section cannot be moved into itself"));
                    }
                    (Ok(Some(t)), _) => {
                        ui.label(t);
                    }
                    (Ok(None), _) => {}
                }
            });
        });
    }
}

#[cfg(test)]
mod tests;
