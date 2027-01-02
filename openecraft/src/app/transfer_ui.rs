use super::*;
use std::collections::BTreeSet;
use super::pane_windows_ui::viewport_id;
use openecraft_core::geom::P;
use openecraft_core::transfer::{self, Copied};
use crate::projects::{PageDrop, Projects};
use openecraft_panes::app::adapt_ui::{self, AdaptPages};
use openecraft_panes::app::copy_between_ui::{self, CopyBetween, FileSource, OpenProject, Source};

impl App {
    /// The other open projects a page or the selection can be copied into, with their names:
    /// not the main window's while its project is closed (the panes are empty then).
    pub(super) fn copy_targets(&self) -> Vec<(u32, String)> {
        let open = |n: u32| n != crate::projects::MAIN || !self.closed;
        self.projects.ids().iter().copied().filter(|n| *n != self.current && open(*n) && self.parked.iter().any(|p| p.project == *n)).map(|n| (n, self.project_label(n))).collect()
    }

    /// Whether Copy to project has something to copy: the selection, or else the current
    /// page when pages of its kind can be copied.
    pub(super) fn copy_source_ok(&self) -> bool {
        let page = self.session.page;
        let Some(pg) = self.session.prj.pages.get(page) else { return false };
        transfer::copies(pg.kind) || !self.editor.items(&self.session.prj, page).is_empty()
    }

    /// What a page dragged out of the list and held over the window of the open project
    /// `to` does there: it is copied, unless pages of its kind stay in their project or
    /// nothing may be copied into `to`.
    pub(super) fn describe_copy(&self, dragged: page_dnd::Dragged, to: u32) -> page_dnd::Outcome {
        let page_dnd::Dragged::Page(p) = dragged else { return Ok(None) };
        let pg = self.session.prj.pages.get(p).ok_or_else(|| tr("No such page").to_string())?;
        if !transfer::copies(pg.kind) {
            return Err(tr("Pages of the panel layout and of buildings stay in their project").to_string());
        }
        if let Some(e) = self.copy_refused(to, None) {
            return Err(e);
        }
        Ok(Some(tr_fmt!("Copies to {}", self.plain_name(to))))
    }

    /// The menu of Copy to project: the selection, or the current page without one, into
    /// another open project.
    pub(super) fn copy_to_project_menu(&mut self, ui: &mut egui::Ui) {
        let page = self.session.page;
        let items = if self.session.prj.pages.is_empty() { BTreeSet::new() } else { self.editor.items(&self.session.prj, page) };
        for (n, label) in self.copy_targets() {
            if ui.button(label).clicked() {
                let ctx = ui.ctx().clone();
                match (items.is_empty(), self.session.prj.pages.get(page).map(|p| p.id)) {
                    (true, Some(id)) => self.copy_pages_to(&ctx, &[id], n),
                    (false, Some(id)) => self.copy_objects_to(&ctx, id, &items, n),
                    (_, None) => {}
                }
                ui.close();
            }
        }
    }

    /// Why nothing may be copied into the open project `to`, or onto its page `page`, when
    /// `to` is the main project: it is closed, the rights of the main project on the
    /// project server, its project data or the page locked by another user.
    pub(super) fn copy_refused(&self, to: u32, page: Option<usize>) -> Option<String> {
        if to != crate::projects::MAIN {
            return None;
        }
        if self.closed {
            return Some(tr("The main project is closed: nothing can be copied into it.").to_string());
        }
        let name = self.plain_name(to);
        if self.main_view_only() {
            return Some(tr_fmt!("You may only view {}: nothing can be copied into it.", name));
        }
        let sh = self.remote.shared.as_ref()?;
        // New pages and the data of devices, parts and symbols are project data.
        if let Some(holder) = sh.holder(openecraft_core::collab::Target::Project) {
            return Some(tr_fmt!("The project data of {} is locked by {}: nothing can be copied into it.", name, sh.named(&holder.user)));
        }
        let pg = self.session_of(to)?.prj.pages.get(page?)?;
        let holder = sh.holder(openecraft_core::collab::Target::Page(pg.id))?;
        Some(tr_fmt!("Page {} is locked by {}: nothing can be copied onto it.", pg.name, sh.named(&holder.user)))
    }

    /// The pages chosen in the page list that can be copied: those marked, else the
    /// current one; not those of the panel layout and of buildings.
    pub(super) fn chosen_pages(&self) -> Vec<usize> {
        let prj = &self.session.prj;
        self.page_marks.chosen(self.session.page, prj.pages.len(), self.page_stamp()).into_iter().filter(|&i| transfer::copies(prj.pages[i].kind)).collect()
    }

    /// The state of the page list the marks hold for: the project of the window in front,
    /// its file and the order of its pages.
    pub(super) fn page_stamp(&self) -> u64 {
        // A mark on a page the filter or the list hides would be copied or moved unseen.
        navigator::PageMarks::stamp((self.current, self.session.file_name.as_deref(), self.page_filter.kept(), self.page_list.only()), &self.session.prj)
    }

    /// Copies the chosen pages as they are now (Ctrl+C in the page list); their names go
    /// to the clipboard of the system, so that Ctrl+V reaches the app.
    pub(super) fn copy_pages(&mut self, ctx: &egui::Context) {
        let pages = self.chosen_pages();
        if pages.is_empty() {
            return self.notify_error(ctx, tr("Pages of the panel layout and of buildings stay in their project"));
        }
        let names: Vec<String> = pages.iter().map(|&i| self.session.prj.page_full_name(&self.session.prj.pages[i])).collect();
        let text = names.join("\n");
        ctx.copy_text(text.clone());
        let n = pages.len();
        self.page_clip = Some(Box::new(PageClip { text, source: self.session.prj.clone(), pages, folder: project_folder(&self.session) }));
        self.notify(ctx, super::counted(n, tr("1 page copied"), tr_fmt!("{} pages copied", n)));
    }

    /// Whether a Ctrl+V with the text `text` of the clipboard pastes the copied pages: the
    /// text Copy pages put there, not one copied since (objects, text).
    pub(super) fn pastes_pages(&self, text: &str) -> bool {
        self.page_clip.as_ref().is_some_and(|c| c.text.trim() == text.replace("\r\n", "\n").trim())
    }

    /// Inserts the copied pages after the current page as one step; the copies get free
    /// page names and their devices new tags. Into a project of another folder (another
    /// open project, another file opened since) the pages are copied as by Copy to
    /// project: the paths of their reference drawings follow, and the note tells what
    /// was renamed. When they have structure aspects this project does not use, the dialog
    /// that adapts them is opened instead.
    pub(super) fn paste_pages(&mut self, ctx: &egui::Context) {
        let Some(clip) = self.page_clip.take() else { return };
        if let Some(e) = self.copy_refused(self.current, None) {
            self.page_clip = Some(clip);
            return self.notify_error(ctx, e);
        }
        let at = (self.session.page + 1).min(self.session.prj.pages.len());
        let here = project_folder(&self.session);
        if clip.folder != here && !transfer::Adapt::fitting(&clip.source, &clip.pages, &self.session.prj).is_plain() {
            self.page_clip = Some(clip);
            return self.open_adapt_pages(ctx);
        }
        let folders = (clip.folder != here).then_some(transfer::Folders { from: clip.folder.as_deref(), to: here.as_deref() });
        let foreign = folders.is_some();
        let mut copied = Copied::default();
        let result = edit_copy(&mut self.session, "paste_pages", |prj| {
            copied = transfer::copy_pages_at(&clip.source, &clip.pages, prj, at, folders)?;
            Ok(())
        });
        self.page_clip = Some(clip);
        self.pages_added(ctx, result.map(|()| copied), false, foreign);
    }

    /// Opens the dialog that changes structure, names, descriptions and device tags of the
    /// copied pages while they are pasted.
    pub(super) fn open_adapt_pages(&mut self, ctx: &egui::Context) {
        if let Some(e) = self.copy_refused(self.current, None) {
            return self.notify_error(ctx, e);
        }
        let Some(clip) = &self.page_clip else { return };
        let state = AdaptPages::new(clip.source.clone(), clip.pages.clone(), clip.folder.clone(), &self.session.prj);
        self.adapt_pages = Some((self.current, Box::new(state)));
    }

    /// The dialog of [`App::open_adapt_pages`].
    pub(super) fn adapt_pages_window(&mut self, ctx: &egui::Context) {
        // Asked in the main window for every project: a click into it puts the main project in front.
        let Some(project) = self.adapt_pages.as_ref().map(|(project, _)| *project).filter(|n| self.session_of(*n).is_some()) else { return };
        let Some((_, mut state)) = self.adapt_pages.take() else { return };
        let name = self.name_among_others(project);
        let (window, esc) = self.dialogs.window(ctx, tr("Paste pages adapted"), "adapt_pages", None);
        let (mut open, mut action) = (!esc, None);
        let Some(session) = self.session_of(project) else { return };
        window.open(&mut open).resizable(true).default_width(760.0).show(ctx, |ui| {
            super::windows::name_line(ui, name.as_deref());
            action = state.ui(ui, target_in(session), || project_folder(session));
        });
        let keep = match action {
            Some(adapt_ui::Action::Insert) => !self.with_project(project, |app| app.insert_adapted(ctx, &state)),
            Some(adapt_ui::Action::Cancel) => false,
            None => open,
        };
        if keep {
            self.adapt_pages = Some((project, state));
        }
    }

    /// Where the pages of the dialog go: after the current page.
    pub(super) fn adapt_target(&self) -> adapt_ui::Target<'_> {
        target_in(&self.session)
    }

    /// Opens the window that copies pages between two projects: into the project in front, from another open one.
    pub(super) fn open_copy_between(&mut self) {
        let source = self.copy_targets().first().map(|(n, _)| *n);
        self.copy_between = Some(Box::new(CopyBetween::new(source, self.current)));
    }

    /// The window of [`App::open_copy_between`].
    pub(super) fn copy_between_window(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.copy_between.take() else { return };
        let (window, esc) = self.dialogs.window(ctx, tr("Copy pages between projects"), "copy_between", None);
        let (mut open, mut action) = (!esc, None);
        let projects = self.open_projects();
        window.open(&mut open).resizable(true).default_width(760.0).show(ctx, |ui| action = state.ui(ui, &projects));
        match action {
            Some(copy_between_ui::Action::File) => self.io.open(ctx, io::Purpose::CopyPages),
            Some(copy_between_ui::Action::Copy) => self.adapt_copies(ctx, &state),
            Some(copy_between_ui::Action::Close) => open = false,
            None => {}
        }
        if open {
            self.copy_between = Some(state);
        }
    }

    /// The open projects pages can be copied from and to: not the main window's while its project is closed.
    fn open_projects(&self) -> Vec<OpenProject<'_>> {
        let open = self.projects.ids().iter().filter(|n| **n != crate::projects::MAIN || !self.closed);
        open.filter_map(|&id| {
            let s = self.session_of(id)?;
            Some(OpenProject { id, name: self.project_label(id), prj: &s.prj, generation: s.prj.generation(), page: s.page })
        })
        .collect()
    }

    /// The project file chosen as the source of the window of [`App::open_copy_between`].
    pub(super) fn copy_source_loaded(&mut self, ctx: &egui::Context, loaded: &io::Loaded) {
        let prj = match self.read_beside(ctx, loaded) {
            Ok(prj) => prj,
            Err(e) => return self.notify_error(ctx, e),
        };
        let folder = openecraft_core::ref_drawing::base_folder(std::path::Path::new(&loaded.name));
        if let Some(state) = &mut self.copy_between {
            state.set_file(FileSource { name: io::short_name(&loaded.name).to_string(), folder, prj });
        }
    }

    /// Hands the pages chosen in the window to the dialog that adapts them, which inserts them into the target.
    pub(super) fn adapt_copies(&mut self, ctx: &egui::Context, state: &CopyBetween) {
        if let Some(e) = self.copy_refused(state.target(), None) {
            return self.notify_error(ctx, e);
        }
        let source: Option<(&Project, _)> = match state.source() {
            Some(Source::Open(n)) => self.session_of(n).map(|s| (&*s.prj, project_folder(s))),
            Some(Source::File) => state.file().map(|f| (&f.prj, f.folder.clone())),
            None => None,
        };
        let (Some((prj, folder)), Some(target)) = (source, self.session_of(state.target())) else { return };
        let chosen = state.chosen(prj);
        if chosen.is_empty() {
            return;
        }
        let dialog = AdaptPages::new(prj.clone(), chosen, folder, &target.prj).of_another_project();
        self.adapt_pages = Some((state.target(), Box::new(dialog)));
    }

    /// Inserts the pages of the dialog as one step; true when that is done. Refused when the preview is not that of the
    /// project as it is now, and when a page to be replaced is locked by another user or kept by working sections.
    pub(super) fn insert_adapted(&mut self, ctx: &egui::Context, state: &AdaptPages) -> bool {
        let target = self.adapt_target();
        let at = target.at;
        let refused = if state.is_current(target) { self.replace_refused(state) } else { Some(tr("The project has changed since this plan was made").to_string()) };
        if let Some(why) = self.copy_refused(self.current, None).or(refused) {
            self.notify_error(ctx, why);
            return false;
        }
        let here = project_folder(&self.session);
        let folders = state.folders(here.as_deref());
        let mut copied = Copied::default();
        let result = edit_copy(&mut self.session, "paste_pages", |prj| {
            copied = transfer::copy_pages_adapted(&state.source, &state.chosen, prj, at, folders, &state.adapt())?;
            Ok(())
        });
        let done = result.is_ok();
        self.pages_added(ctx, result.map(|()| copied), false, folders.is_some());
        done
    }

    /// Why a page the copies replace may not be replaced.
    fn replace_refused(&self, state: &AdaptPages) -> Option<String> {
        state.preview().pages.iter().filter_map(|p| p.replaces).find_map(|id| {
            let page = self.session.prj.pages.iter().position(|p| p.id == id)?;
            let kept = || tr_fmt!("Page {} cannot be replaced: working sections keep something on it", self.session.prj.page_full_name(&self.session.prj.pages[page]));
            self.page_kept(page).then(|| self.page_read_only(page).unwrap_or_else(kept))
        })
    }

    /// Duplicates the chosen pages after the last of them as one step.
    pub(super) fn duplicate_pages(&mut self, ctx: &egui::Context) {
        if let Some(e) = self.copy_refused(self.current, None) {
            return self.notify_error(ctx, e);
        }
        let pages = self.chosen_pages();
        let mut copied = Copied::default();
        let result = edit_copy(&mut self.session, "duplicate_pages", |prj| {
            copied = transfer::duplicate_pages(prj, &pages, None)?;
            Ok(())
        });
        self.pages_added(ctx, result.map(|()| copied), true, false);
    }

    /// Shows the first of the pages pasted or duplicated (`duplicated`) and says how many;
    /// from another project (`foreign`) also the tags taken and the options without their
    /// condition, as Copy to project does.
    fn pages_added(&mut self, ctx: &egui::Context, result: Result<Copied, String>, duplicated: bool, foreign: bool) {
        let r = match result {
            Ok(r) => r,
            Err(e) => return self.notify_error(ctx, e),
        };
        self.page_marks = Default::default();
        if let Some(i) = r.pages.first().and_then(|id| self.session.prj.pages.iter().position(|p| p.id == *id)) {
            self.goto_page(i, 0);
        }
        let n = r.pages.len();
        let text = match duplicated {
            true => super::counted(n, tr("1 page duplicated"), tr_fmt!("{} pages duplicated", n)),
            false => super::counted(n, tr("1 page pasted"), tr_fmt!("{} pages pasted", n)),
        };
        let unlinked = match r.unlinked.len() {
            0 => None,
            1 => Some(tr("1 reference drawing lost the link to its file: link it again.").to_string()),
            n => Some(tr_fmt!("{} reference drawings lost the link to their files: link them again.", n)),
        };
        let renamed = match r.renamed.len() {
            _ if !foreign => None,
            0 => None,
            1 => Some(tr_fmt!("{} was taken there and is now {}.", r.renamed[0].0, r.renamed[0].1)),
            n => Some(tr_fmt!("{} names were taken there and were given new ones.", n)),
        };
        let unconditioned = (!r.unconditioned.is_empty()).then(|| tr_fmt!("These options came along without their configurator condition, which the target does not have or does not meet: {}", r.unconditioned.join(", ")));
        let text = std::iter::once(text).chain(renamed).chain(unconditioned).chain(unlinked).collect::<Vec<_>>().join("\n");
        self.notify(ctx, text);
    }

    /// The name of the open project `to`, without the mark of unsaved changes.
    fn plain_name(&self, to: u32) -> String {
        self.session_of(to).map(|s| s.prj.info.name.clone()).unwrap_or_default()
    }

    /// Copies pages of the project in front into the open project `to`, after its pages,
    /// and shows the first of them there.
    pub(super) fn copy_pages_to(&mut self, ctx: &egui::Context, pages: &[u64], to: u32) {
        if let Some(e) = self.copy_refused(to, None) {
            return self.notify_error(ctx, e);
        }
        let folder = project_folder;
        let source = folder(&self.session);
        let from = &self.session.prj;
        let Some(target) = self.parked.iter_mut().find(|p| p.project == to) else { return };
        let at = target.session.prj.pages.len();
        let dest = folder(&target.session);
        let folders = transfer::Folders { from: source.as_deref(), to: dest.as_deref() };
        let result = super::edit_step(&mut target.session, "copy_pages_from_project", |prj| transfer::copy_pages_between(from, pages, prj, at, folders));
        if let Ok(r) = &result {
            if let Some(i) = r.pages.first().and_then(|id| target.session.prj.pages.iter().position(|p| p.id == *id)) {
                // As a change of the page: the tool and the selection belong to the page shown.
                target.editor.leave_page();
                target.session.page = i;
                target.editor.fit_pending = true;
            }
        }
        self.copied_note(ctx, to, result);
    }

    /// Copies objects of page `page` of the project in front onto the current page of the
    /// open project `to`, where they were, and selects them there.
    pub(super) fn copy_objects_to(&mut self, ctx: &egui::Context, page: u64, items: &BTreeSet<u64>, to: u32) {
        self.copy_objects_by(ctx, page, items, to, P::default());
    }

    /// [`Self::copy_objects_to`], moved by `by`.
    fn copy_objects_by(&mut self, ctx: &egui::Context, page: u64, items: &BTreeSet<u64>, to: u32, by: P) {
        let Some(onto) = self.session_of(to).filter(|s| s.page < s.prj.pages.len()).map(|s| s.page) else {
            return self.notify_error(ctx, tr_fmt!("{} has no page to copy the objects onto.", self.plain_name(to)));
        };
        if let Some(e) = self.copy_refused(to, Some(onto)) {
            return self.notify_error(ctx, e);
        }
        let from = &self.session.prj;
        let Some(target) = self.parked.iter_mut().find(|p| p.project == to) else { return };
        let onto = target.session.prj.pages[onto].id;
        let result = super::edit_step(&mut target.session, "copy_objects_to_project", |prj| transfer::copy_objects_by(from, page, items, prj, onto, by));
        if let Ok(r) = &result {
            target.editor.cancel();
            target.editor.selection = r.objects.clone();
        }
        self.copied_note(ctx, to, result);
    }

    /// Objects moved with the mouse and held over the window of another project: the label tells what
    /// releasing them does. Released there the move is taken back and they are copied onto the page
    /// shown in that window, to the place under the pointer.
    pub(super) fn drag_objects_to_project(&mut self, ctx: &egui::Context) {
        let Some(held) = self.editor.move_held_at() else { return };
        let Some(at) = ctx.pointer_latest_pos() else { return };
        let text = match self.page_drop_project(ctx, at) {
            PageDrop::Here => return,
            PageDrop::Into(to) => self.describe_objects_copy(to).map(|t| (to, t)),
            PageDrop::Unclear => Err(tr("Several windows lie under the pointer: click the one to drop the objects into and drag them again.").to_string()),
        };
        if !ctx.input(|i| i.pointer.primary_released()) {
            if text.is_err() {
                ctx.set_cursor_icon(egui::CursorIcon::NoDrop);
            }
            drop_label(ctx, "object_drag_label", |ui| {
                match &text {
                    Ok((_, t)) => ui.label(t),
                    Err(e) => ui.colored_label(crate::style::error(), e),
                };
            });
            return;
        }
        // Refused or copied, the objects stay where they were in their own project.
        self.editor.let_go();
        self.session.give_up_gesture();
        match text {
            Err(e) => self.notify_error(ctx, e),
            Ok((to, _)) => {
                let page = self.session.page;
                let items = self.editor.items(&self.session.prj, page);
                // Beside the page view of the other window they go where they were, as by Copy to project.
                let by = self.drop_point(ctx, at, to).map_or(P::default(), |q| q - held);
                let id = self.session.prj.pages[page].id;
                self.copy_objects_by(ctx, id, &items, to, by);
            }
        }
    }

    /// What objects released over the window of the project `to` do, or why they cannot go there.
    fn describe_objects_copy(&self, to: u32) -> Result<String, String> {
        let name = self.plain_name(to);
        let target = self.session_of(to).and_then(|s| Some((s.page, &s.prj, s.prj.pages.get(s.page)?)));
        let Some((i, prj, page)) = target else { return Err(tr_fmt!("{} has no page to copy the objects onto.", name)) };
        if let Some(e) = self.copy_refused(to, Some(i)) {
            return Err(e);
        }
        transfer::takes_objects(prj, page)?;
        Ok(tr_fmt!("Copies to {}", name))
    }

    /// The point of the page of the project `to` under `at` (screen points of this window), when the
    /// window that shows the page is the one on top there.
    fn drop_point(&self, ctx: &egui::Context, at: egui::Pos2, to: u32) -> Option<P> {
        let window = self.shell.windows.find(if to == crate::projects::MAIN { Pane::Page } else { Pane::Project(to) });
        let (from, at, rects) = self.windows_on_screen(ctx, at)?;
        if self.projects.on_top(&rects, from, at) != [window] {
            return None;
        }
        let (_, on_screen) = rects.iter().find(|(w, _)| *w == window)?;
        let viewport = window.map_or(egui::ViewportId::ROOT, viewport_id);
        let size = ctx.input(|i| i.raw.viewports.get(&viewport)?.inner_rect)?.size();
        let editor = &self.parked.iter().find(|p| p.project == to)?.editor;
        editor.page_point(((at - on_screen.min) * size / on_screen.size()).to_pos2())
    }

    /// The note of a copy into the project `to`.
    fn copied_note(&mut self, ctx: &egui::Context, to: u32, result: Result<Copied, String>) {
        let name = self.plain_name(to);
        let r = match result {
            Ok(r) => r,
            Err(e) => return self.notify_error(ctx, e),
        };
        let d = r.definitions();
        let text = match (r.pages.len(), r.objects.len(), d) {
            (0, 1, 0) => tr_fmt!("1 object copied to {}", name),
            (0, n, 0) => tr_fmt!("{} objects copied to {}", n, name),
            (0, 1, 1) => tr_fmt!("1 object copied to {}, with 1 definition it lacked", name),
            (0, 1, d) => tr_fmt!("1 object copied to {}, with {} definitions it lacked", name, d),
            (0, n, 1) => tr_fmt!("{} objects copied to {}, with 1 definition it lacked", n, name),
            (0, n, d) => tr_fmt!("{} objects copied to {}, with {} definitions it lacked", n, name, d),
            (1, _, 0) => tr_fmt!("1 page copied to {}", name),
            (n, _, 0) => tr_fmt!("{} pages copied to {}", n, name),
            (1, _, 1) => tr_fmt!("1 page copied to {}, with 1 definition it lacked", name),
            (1, _, d) => tr_fmt!("1 page copied to {}, with {} definitions it lacked", name, d),
            (n, _, 1) => tr_fmt!("{} pages copied to {}, with 1 definition it lacked", n, name),
            (n, _, d) => tr_fmt!("{} pages copied to {}, with {} definitions it lacked", n, name, d),
        };
        let renamed = match r.renamed.len() {
            0 => None,
            1 => Some(tr_fmt!("{} was taken there and is now {}.", r.renamed[0].0, r.renamed[0].1)),
            n => Some(tr_fmt!("{} names were taken there and were given new ones.", n)),
        };
        let unconditioned = (!r.unconditioned.is_empty()).then(|| tr_fmt!("These options came along without their configurator condition, which the target does not have or does not meet: {}", r.unconditioned.join(", ")));
        let unlinked = match r.unlinked.len() {
            0 => None,
            1 => Some(tr("1 reference drawing lost the link to its file: link it again.").to_string()),
            n => Some(tr_fmt!("{} reference drawings lost the link to their files: link them again.", n)),
        };
        let text = std::iter::once(text).chain(renamed).chain(unconditioned).chain(unlinked).collect::<Vec<_>>().join("\n");
        self.notify(ctx, text);
    }

    /// Where a page dragged in this window and released at `at` (screen points of this
    /// window) is dropped: into the project of the window on top there, when it is
    /// another project's.
    pub(super) fn page_drop_project(&self, ctx: &egui::Context, at: egui::Pos2) -> PageDrop {
        let Some((from, at, rects)) = self.windows_on_screen(ctx, at) else { return PageDrop::Here };
        match self.projects.drop_target(&self.shell.windows, &rects, from, at) {
            PageDrop::Into(p) if p == self.current => PageDrop::Here,
            drop => drop,
        }
    }

    /// The windows on top at `at` (screen points of this window) for a drag from this
    /// window, which comes first (`None`: the main window; `Projects::on_top`).
    pub(super) fn windows_on_top(&self, ctx: &egui::Context, at: egui::Pos2) -> Option<(Option<u32>, Vec<Option<u32>>)> {
        let (from, at, rects) = self.windows_on_screen(ctx, at)?;
        Some((from, self.projects.on_top(&rects, from, at)))
    }

    /// This window (`None`: the main window), `at` (screen points of this window) and the
    /// content rectangles of the windows, both in the space the screens share.
    fn windows_on_screen(&self, ctx: &egui::Context, at: egui::Pos2) -> Option<(Option<u32>, egui::Pos2, WindowRects)> {
        let zoom = ctx.zoom_factor();
        let (here, at, rects) = ctx.input(|i| {
            let here = i.raw.viewport_id;
            let at = i.raw.viewports.get(&here).map(|v| on_screen(egui::Rect::from_min_size(at, egui::Vec2::ZERO), v, zoom).min);
            (here, at, drop_rects(&i.raw.viewports, zoom))
        });
        let window = |id: egui::ViewportId| if id == egui::ViewportId::ROOT { Some(None) } else { self.shell.windows.ids().into_iter().find(|w| viewport_id(*w) == id).map(Some) };
        let rects = rects.into_iter().filter_map(|(id, r)| window(id).map(|w| (w, r))).collect();
        Some((window(here)?, at?, rects))
    }
}

/// A label beside the pointer that tells what releasing the mouse button does.
fn drop_label(ctx: &egui::Context, id: &str, add: impl FnOnce(&mut egui::Ui)) {
    let Some(pos) = ctx.pointer_latest_pos() else { return };
    egui::Area::new(egui::Id::unique(id)).order(egui::Order::Tooltip).fixed_pos(pos + egui::vec2(16.0, 12.0)).interactable(false).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_max_width(320.0);
            add(ui);
        });
    });
}

/// The content rectangles of the windows (`None`: the main window).
type WindowRects = Vec<(Option<u32>, egui::Rect)>;

/// Pages copied in the page list: the project as it was then, the places of the pages
/// in it, the folder its reference drawings are relative to and the text put on the
/// clipboard of the system.
pub(super) struct PageClip {
    pub(super) text: String,
    source: Project,
    pages: Vec<usize>,
    folder: Option<std::path::PathBuf>,
}

/// Where adapted pages go in the project of `s`: after its current page.
fn target_in(s: &Session) -> adapt_ui::Target<'_> {
    adapt_ui::Target { prj: &s.prj, generation: s.prj.generation(), at: (s.page + 1).min(s.prj.pages.len()) }
}

/// The folder the reference drawings of the project of `s` are relative to.
fn project_folder(s: &Session) -> Option<std::path::PathBuf> {
    s.file_name.as_deref().and_then(|f| openecraft_core::ref_drawing::base_folder(std::path::Path::new(f)))
}

/// A rectangle of a window in the space the screens share.
fn on_screen(r: egui::Rect, v: &egui::ViewportInfo, zoom: f32) -> egui::Rect {
    Projects::on_screen(r, Projects::screen_scale(v.native_pixels_per_point.unwrap_or(1.0), openecraft_ui::io::screens_in_points()), zoom)
}

/// The content rectangles of the windows a page can be dropped onto, in the space the
/// screens share: not those minimized or hidden by other windows, which keep their place.
/// Only macOS tells that a window is hidden; windows of other applications and other
/// virtual desktops are not known elsewhere, so a window under them still takes the page.
fn drop_rects(viewports: &egui::ViewportIdMap<egui::ViewportInfo>, zoom: f32) -> Vec<(egui::ViewportId, egui::Rect)> {
    viewports.iter().filter(|(_, v)| v.minimized != Some(true) && v.occluded != Some(true)).filter_map(|(id, v)| Some((*id, on_screen(v.inner_rect?, v, zoom)))).collect()
}

#[cfg(test)]
mod tests;
