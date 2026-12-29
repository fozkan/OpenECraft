//! The page pictures of the Git pane (roadmap 3.29): the pages that look different between two commits or branches, and
//! the one chosen before and after, side by side. Git, the comparison and the drawing run in jobs, of which a newer one
//! cancels the older, and only the page shown is drawn as a picture. The pane shows this only where it shows the state,
//! after the question about the programs of the repository.

use super::{kind_color, place, record_kind, record_title, Kind};
use egui::{ColorImage, Rect, RichText, TextureHandle};
use openecraft_api::ReportList;
use openecraft_core::compare::page_name;
use openecraft_core::model::Project;
use openecraft_core::plotstyle::OutputMode;
use openecraft_formats::page_image::{self, Format, Style};
use openecraft_git::pages::{branches, commits, compare, Commit, Drawn, Pair};
use openecraft_git::status::{at_revision, Status};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_jobs::{Ctx, Handle, Outcome, Runner};
use openecraft_ui::pictures::{decode, max_side};
use openecraft_ui::row_menu::{self, Offered};
use std::path::Path;
use std::sync::Arc;

/// Commits offered to choose from; others are typed.
const COMMITS: usize = 50;

/// Something of the state before and of the one after.
type Sides<T> = [T; 2];

#[derive(Default)]
pub(super) struct Pictures {
    pub(super) open: bool,
    /// The choices are those of the repository as the pane read it last.
    pub(super) listed: bool,
    /// The revisions to compare, as chosen or typed.
    pub(super) revisions: Sides<String>,
    choices: Option<Result<Choices, String>>,
    listing: Option<Handle<Result<Choices, String>>>,
    comparing: Option<Handle<Result<Compared, String>>>,
    pub(super) compared: Option<Result<Arc<Compared>, String>>,
    /// The row of `compared` whose page is shown.
    shown: Option<usize>,
    drawing: Option<Handle<Sides<Option<Drawing<ColorImage>>>>>,
    pub(super) pictures: Option<Sides<Option<Drawing<TextureHandle>>>>,
    /// The part of the page both pictures show.
    view: Option<Rect>,
}

/// A page as a picture, or why it has none.
type Drawing<T> = Result<T, String>;

struct Choices {
    branches: Vec<String>,
    commits: Vec<Commit>,
}

pub(super) struct Compared {
    /// The revisions as they were asked for; an empty one before a commit that has none before it.
    names: Sides<String>,
    sides: Sides<Drawn>,
    pub(super) rows: Vec<Row>,
    /// The revision without the project.
    missing: Option<String>,
}

pub(super) struct Row {
    pub(super) kind: Kind,
    pub(super) name: String,
    pair: Pair,
}

impl Drop for Pictures {
    fn drop(&mut self) {
        cancel(&mut self.listing);
        cancel(&mut self.comparing);
        cancel(&mut self.drawing);
    }
}

fn cancel<T>(job: &mut Option<Handle<T>>) {
    if let Some(job) = job.take() {
        job.cancel();
    }
}

/// What a job gave, once it is over; none also for a cancelled one.
fn ended<T>(job: &mut Option<Handle<T>>) -> Option<Result<T, String>> {
    let outcome = job.as_ref()?.take()?;
    *job = None;
    match outcome {
        Outcome::Done(given) => Some(Ok(given)),
        Outcome::Failed(e) => Some(Err(e)),
        Outcome::Cancelled => None,
    }
}

/// Reads the project of `file` at the two revisions and compares their pages.
fn compared(file: &Path, names: Sides<String>, reports: &ReportList, ctx: &Ctx) -> Result<Compared, String> {
    let (dir, entry) = place(file);
    let read = |rev: &String| match rev.as_str() {
        _ if ctx.cancelled() => Err(String::new()),
        "" => Ok(None),
        rev => at_revision(&dir, &entry, rev),
    };
    let projects = [read(&names[0])?, read(&names[1])?];
    let missing = match &projects {
        [None, None] => return Err(tr_fmt!("The project is neither in {} nor in {}", names[0], names[1])),
        [None, _] => Some(names[0].clone()),
        [_, None] => Some(names[1].clone()),
        _ => None,
    };
    let drawn = |prj: Option<Project>| {
        if ctx.cancelled() {
            return Err(String::new());
        }
        // A new project has a page.
        let prj = prj.unwrap_or_else(|| Project { pages: Default::default(), ..Default::default() });
        Ok(Drawn::new(&prj, |prj| reports.of(prj)))
    };
    let [before, after] = projects;
    let sides = [drawn(before)?, drawn(after)?];
    let pages = sides[1].project().pages.len().max(1);
    let pairs = compare(&sides[0], &sides[1], |page| {
        ctx.progress(page as f32 / pages as f32, "");
        !ctx.cancelled()
    });
    let name = |side: usize, page: usize| page_name(&sides[side].project().pages[page]);
    let row = |pair: Pair| {
        let (kind, name) = match (pair.before, pair.after) {
            (Some(_), Some(page)) => (Kind::Changed, name(1, page)),
            (None, Some(page)) => (Kind::Added, name(1, page)),
            (Some(page), None) => (Kind::Removed, name(0, page)),
            (None, None) => return None,
        };
        Some(Row { kind, name, pair })
    };
    let rows = pairs.into_iter().filter_map(row).collect();
    Ok(Compared { names, sides, rows, missing })
}

/// The page of `row` before and after, none where it is not there.
fn drawn(compared: &Compared, row: usize, max_side: usize, ctx: &Ctx) -> Sides<Option<Drawing<ColorImage>>> {
    let Pair { before, after } = compared.rows[row].pair;
    let draw = |side: usize, page: usize| {
        let style = Style::new(Format::Png, page_image::DEFAULT_WIDTH, OutputMode::Colour, None, None)?;
        let png = compared.sides[side].with(|prj, an| page_image::picture(prj, an, page, style))?;
        decode(&png, max_side).ok_or_else(|| tr("The picture cannot be read").to_string())
    };
    let side = |side: usize, page: Option<usize>| page.filter(|_| !ctx.cancelled()).map(|page| draw(side, page));
    [side(0, before), side(1, after)]
}

impl Pictures {
    /// The button of the pane that shows the pictures in place of the changes. Hidden, they keep nothing but the
    /// revisions: the two projects take memory.
    pub(super) fn toggle(&mut self, ui: &mut egui::Ui) {
        let button = ui.selectable_label(self.open, tr("Page pictures"));
        if button.on_hover_text(tr("Shows the pages that look different between two commits or branches, before and after")).clicked() {
            let open = !self.open;
            self.hide();
            self.open = open;
        }
    }

    pub(super) fn hide(&mut self) {
        let revisions = std::mem::take(&mut self.revisions);
        *self = Pictures::default();
        self.revisions = revisions;
    }

    /// Shows the pages that a commit changed: `revisions` are the one before it, empty for a first commit, and itself.
    pub(super) fn show_commit(&mut self, revisions: Sides<String>, file: &Path, runner: &Runner, reports: ReportList) {
        *self = Pictures::default();
        (self.open, self.revisions) = (true, revisions);
        self.compare(file, reports, runner);
    }

    /// Takes what the jobs gave, and reads the choices again when they are old.
    fn follow(&mut self, file: &Path, status: &Status, runner: &Runner, ctx: &egui::Context) {
        if let Some(choices) = ended(&mut self.listing) {
            let choices = choices.flatten();
            if let (Ok(choices), [before, after]) = (&choices, &mut self.revisions) {
                if before.is_empty() && after.is_empty() {
                    *after = match &status.branch {
                        None => "HEAD".into(),
                        Some(branch) if choices.branches.contains(branch) => branch.clone(),
                        // Git takes the name alone for the tag of that name.
                        Some(branch) => format!("heads/{branch}"),
                    };
                    *before = choices.commits.get(1).map(|c| c.id.clone()).unwrap_or_default();
                }
            }
            self.choices = Some(choices);
        }
        if !self.listed && self.listing.is_none() {
            self.listed = true;
            let dir = place(file).0;
            let read = move |_: &Ctx| Ok(Choices { branches: branches(&dir)?, commits: commits(&dir, COMMITS)? });
            self.listing = Some(runner.start(tr("Reading the git repository"), read));
        }
        if let Some(compared) = ended(&mut self.comparing) {
            self.compared = Some(compared.flatten().map(Arc::new));
        }
        if let Some(drawn) = ended(&mut self.drawing) {
            let texture = |drawing: Drawing<ColorImage>| drawing.map(|image| ctx.load_texture("git_page_picture", image, egui::TextureOptions::LINEAR));
            self.pictures = Some(match drawn {
                Ok(sides) => sides.map(|side| side.map(texture)),
                Err(e) => [Some(Err(e.clone())), Some(Err(e))],
            });
        }
    }

    fn compare(&mut self, file: &Path, reports: ReportList, runner: &Runner) {
        cancel(&mut self.comparing);
        cancel(&mut self.drawing);
        (self.compared, self.shown, self.pictures) = (None, None, None);
        let (file, names) = (file.to_path_buf(), self.revisions.clone().map(|name| name.trim().to_string()));
        self.comparing = Some(runner.start(tr("Comparing the pages"), move |ctx: &Ctx| compared(&file, names, &reports, ctx)));
    }

    fn draw(&mut self, row: usize, runner: &Runner, max_side: usize) {
        let Some(Ok(compared)) = &self.compared else { return };
        cancel(&mut self.drawing);
        (self.shown, self.pictures, self.view) = (Some(row), None, None);
        let compared = compared.clone();
        self.drawing = Some(runner.start(tr("Drawing the page"), move |ctx: &Ctx| drawn(&compared, row, max_side, ctx)));
    }

    /// The choice of the two revisions, the list of the pages and the page chosen. `status`: that of the repository;
    /// `reports` gives those of the program.
    pub(super) fn show(&mut self, file: &Path, status: &Status, runner: &Runner, reports: impl FnOnce() -> ReportList, ui: &mut egui::Ui) {
        self.follow(file, status, runner, ui.ctx());
        for (side, label) in [tr("Before"), tr("After")].into_iter().enumerate() {
            ui.push_id(side, |ui| ui.horizontal(|ui| self.revision(side, label, ui)));
        }
        ui.horizontal(|ui| {
            let chosen = self.revisions.iter().all(|name| !name.trim().is_empty());
            if ui.add_enabled(chosen && self.comparing.is_none(), egui::Button::new(tr("Compare"))).clicked() {
                self.compare(file, reports(), runner);
            }
            if let Some(job) = &self.comparing {
                ui.add(egui::ProgressBar::new(job.progress().fraction).desired_width(120.0));
                if ui.button(tr("Cancel")).clicked() {
                    cancel(&mut self.comparing);
                }
            }
        });
        if let Some(Err(e)) = &self.choices {
            ui.colored_label(crate::style::error(), e);
        }
        let compared = match &self.compared {
            None => return,
            Some(Err(e)) => {
                ui.colored_label(crate::style::error(), e);
                return;
            }
            Some(Ok(compared)) => compared.clone(),
        };
        if let Some(name) = &compared.missing {
            ui.label(if name.is_empty() { tr("There is no commit before this one").to_string() } else { tr_fmt!("The project is not in {}", name) });
        }
        if compared.rows.is_empty() {
            ui.label(tr("No page looks different"));
            return;
        }
        ui.label(tr_fmt!("Pages that look different, are new or were removed: {}", compared.rows.len()));
        let mut chosen = None;
        let height = ui.spacing().interact_size.y;
        egui::ScrollArea::both().id_salt("git_pages").max_height(160.0).auto_shrink([false, true]).show_rows(ui, height, compared.rows.len(), |ui, rows| {
            for row in rows {
                let Row { kind, name, pair } = &compared.rows[row];
                let menu = row_menu::begin(ui, ("page", name, pair.before, pair.after));
                ui.horizontal(|ui| {
                    ui.label(RichText::new(record_title(*kind)).color(kind_color(record_kind(*kind))));
                    if ui.selectable_label(self.shown == Some(row), name).offered(tr("Show")).clicked() {
                        chosen = Some(row);
                    }
                });
                menu.end(ui);
            }
        });
        if let Some(row) = chosen {
            self.draw(row, runner, max_side(ui.ctx()));
        }
        ui.separator();
        self.sides(&compared.names, ui);
    }

    /// The field of a revision with the branches and the last commits to choose from.
    fn revision(&mut self, side: usize, label: &str, ui: &mut egui::Ui) {
        let label = ui.label(label);
        let revision = &mut self.revisions[side];
        ui.add(egui::TextEdit::singleline(revision).desired_width(200.0)).on_hover_text(tr("A branch, a tag or a commit")).labelled_by(label.id);
        let Some(Ok(choices)) = &self.choices else { return };
        ui.menu_button(tr("Choose"), |ui| {
            egui::ScrollArea::vertical().max_height(400.0).show(ui, |ui| {
                for name in &choices.branches {
                    if ui.button(name).clicked() {
                        revision.clone_from(name);
                    }
                }
                ui.separator();
                for Commit { id, day, title } in &choices.commits {
                    let title: String = title.chars().take(80).collect();
                    if ui.button(format!("{id}  {day}  {title}")).clicked() {
                        revision.clone_from(id);
                    }
                }
            });
        });
    }

    /// The page chosen before and after; both pictures show the same part of it.
    fn sides(&mut self, names: &Sides<String>, ui: &mut egui::Ui) {
        if self.drawing.is_some() {
            ui.spinner();
        }
        let Some(pictures) = &self.pictures else { return };
        let mut view = self.view.unwrap_or(Rect::ZERO);
        let titles = [tr_fmt!("Before: {}", if names[0].is_empty() { "–" } else { &names[0] }), tr_fmt!("After: {}", names[1])];
        ui.columns(2, |columns| {
            for ((ui, picture), title) in columns.iter_mut().zip(pictures).zip(titles) {
                ui.label(RichText::new(&title).strong());
                match picture {
                    None => _ = ui.label(tr("The page is not there")),
                    Some(Err(e)) => _ = ui.colored_label(crate::style::error(), e),
                    Some(Ok(texture)) => {
                        let scene = egui::Scene::new().zoom_range(0.02..=8.0).max_inner_size(texture.resolution_vec2()).scroll_zooms(true);
                        scene.show(ui, &mut view, |ui| ui.add(egui::Image::new(texture).fit_to_exact_size(texture.resolution_vec2()).alt_text(title)));
                    }
                }
            }
        });
        self.view = Some(view);
    }
}

#[cfg(test)]
mod tests;
