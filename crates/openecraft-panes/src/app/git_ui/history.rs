//! The history of a page or device in the Git pane (roadmap 3.29): the lines of `history/` about it, the newest first,
//! under the commits that brought them. A click on a commit shows the page pictures of what it changed. The lines are read
//! and their commits looked up in one job, which gives the lines at once and the commits a segment at a time. Without a
//! repository the lines are listed without commits.

use super::super::library_items_ui::time_text;
use openecraft_ui::row_menu::{self, Offered};
use super::{kind_color, place, record_kind, record_title};
use egui::RichText;
use openecraft_core::compare::page_name;
use openecraft_core::fsys::Native;
use openecraft_core::model::Project;
use openecraft_core::object_history::{about, About, Change, Entry, Names, Subject, What};
use openecraft_core::store::journal_history::check;
use openecraft_core::store::layout;
use openecraft_git::history::{origins, Commit, Origin, Wanted};
use openecraft_git::status::{Status, UnderWay};
use openecraft_i18n::{lang, tr, tr_fmt, translation};
use openecraft_jobs::{Ctx, Handle, Outcome, Runner};
use openecraft_session::conflicts::kind_title;
use std::collections::HashMap;
use std::path::Path;

/// What the job gives on its way.
enum Part {
    Lines(About),
    /// The first segment that is missing or was changed.
    Broken(String),
    /// The places of lines with their origins.
    Origins(Vec<(usize, Origin)>),
}

/// The commit checked out, what is under way (a merge brings the lines of the other branch) and the state of the files
/// ([`super::GitUi::written`]) the lines were read for.
type ReadFor = (Option<String>, Option<UnderWay>, Option<u64>);

#[derive(Default)]
pub(super) struct HistoryUi {
    pub(super) open: bool,
    subject: Option<Subject>,
    /// What the list to choose from is searched for.
    search: String,
    read_for: Option<ReadFor>,
    job: Option<Handle<Result<(), String>, Part>>,
    pub(super) about: Option<About>,
    /// The origin of each line, none while it is not known.
    pub(super) origins: Vec<Option<Origin>>,
    pub(super) rows: Vec<Row>,
    /// The project is in a repository, whose commits are looked up.
    in_git: bool,
    broken: Option<String>,
    error: Option<String>,
}

/// A row of the list.
#[derive(Clone, Copy, Debug, PartialEq, Hash)]
pub(super) enum Row {
    /// The origin of the lines below it: that of this line.
    Origin(usize),
    Line(usize),
}

impl Drop for HistoryUi {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// The page or device of what the editor shows: the device of the symbol selected, else the page.
fn subject_of(prj: &Project, (page, selected): (usize, Option<u64>)) -> Option<Subject> {
    let page = prj.pages.get(page)?;
    let symbol = page.symbols.iter().find(|s| Some(s.id) == selected);
    let device = symbol.and_then(|s| prj.device_id(&s.tag));
    Some(device.map_or(Subject::Page(page.id), Subject::Device))
}

/// The name of `subject` in the project of now; none when it is gone.
fn name_of(prj: &Project, subject: Subject) -> Option<String> {
    match subject {
        Subject::Page(id) => prj.pages.iter().find(|page| page.id == id).map(page_name),
        Subject::Device(id) => prj.names.tag_of(id).map(str::to_string),
    }
}

/// The job: the lines about `subject` in the folder of `file`, then their commits where it is `in_git`.
fn read(file: &Path, names: Names, subject: Subject, in_git: bool, ctx: &Ctx<Part>) -> Result<(), String> {
    let (dir, entry) = place(file);
    let about = about(&Native, &dir, names, subject);
    let wanted: Vec<Wanted> = about.entries.iter().map(|entry| (entry.segment.clone(), entry.key)).collect();
    ctx.partial(Part::Lines(about));
    if ctx.cancelled() {
        return Ok(());
    }
    if let Some(broken) = check(&Native, &dir).first() {
        ctx.partial(Part::Broken(broken.segment().to_string()));
    }
    if !in_git {
        return Ok(());
    }
    let mut told = 0;
    let mut give = |part: Vec<(usize, Origin)>| {
        told += part.len();
        ctx.progress(told as f32 / wanted.len().max(1) as f32, "");
        ctx.partial(Part::Origins(part));
    };
    origins(&dir, &entry, &wanted, &mut give, &|| ctx.cancelled())
}

impl HistoryUi {
    fn cancel(&mut self) {
        if let Some(job) = self.job.take() {
            job.cancel();
        }
    }

    /// Reads the lines again when the pane is drawn next.
    pub(super) fn refresh(&mut self) {
        self.read_for = None;
    }

    /// The button of the pane that shows the history of what the editor shows in place of the changes. `covered`: the page
    /// pictures are shown instead of it. True: they are to go, so that the history shows, the one open under them as it was.
    pub(super) fn toggle(&mut self, prj: &Project, shown: (usize, Option<u64>), covered: bool, ui: &mut egui::Ui) -> bool {
        let button = ui.selectable_label(self.open && !covered, tr("History"));
        if button.on_hover_text(tr("Shows when the page shown in the editor or the device selected there was changed, by whom and in which commit")).clicked() {
            if covered && self.open {
                return true;
            }
            let open = !self.open;
            *self = HistoryUi::default();
            (self.open, self.subject) = (open, subject_of(prj, shown));
            return covered;
        }
        false
    }

    fn choose(&mut self, subject: Subject) {
        self.cancel();
        (self.subject, self.read_for, self.about) = (Some(subject), None, None);
        self.origins.clear();
    }

    /// Takes what the job gave, and reads the lines again when the files or the commit are others.
    fn follow(&mut self, file: &Path, status: Option<&Status>, written: Option<u64>, runner: &Runner, prj: &Project) {
        let now = (status.and_then(|status| status.commit.clone()), status.and_then(|status| status.under_way), written);
        if let Some(subject) = self.subject.filter(|_| self.read_for.as_ref() != Some(&now)) {
            self.cancel();
            (self.read_for, self.in_git, self.error) = (Some(now), status.is_some(), None);
            let (file, names, in_git) = (file.to_path_buf(), Names::of(prj), self.in_git);
            self.job = Some(runner.start(tr("Reading the history"), move |ctx: &Ctx<Part>| read(&file, names, subject, in_git, ctx)));
        }
        let Some(job) = &self.job else { return };
        // Before the parts: what it gave last is among them then.
        let outcome = job.take();
        let parts = job.take_partials();
        let news = !parts.is_empty();
        for part in parts {
            match part {
                Part::Lines(about) => {
                    // What was known before stays while it is looked up again.
                    let known: HashMap<[u8; 32], Option<Origin>> = self.about.iter().flat_map(|about| &about.entries).map(|entry| entry.key).zip(self.origins.drain(..)).collect();
                    self.origins = about.entries.iter().map(|entry| known.get(&entry.key).cloned().flatten()).collect();
                    (self.about, self.broken) = (Some(about), None);
                }
                Part::Broken(segment) => self.broken = Some(segment),
                Part::Origins(part) => part.into_iter().for_each(|(at, origin)| self.origins[at] = Some(origin)),
            }
        }
        if news {
            self.rows = rows(&self.origins, self.in_git);
        }
        match outcome {
            Some(Outcome::Done(Err(e)) | Outcome::Failed(e)) => self.error = Some(e),
            Some(_) => {}
            None => return,
        }
        self.job = None;
    }

    /// The choice of the page or device and its history. `status`: that of the repository, none without one; `shown`: what
    /// the editor shows. Gives the revisions to show pictures of: the one before a commit, empty for a first one, and it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn show(&mut self, file: &Path, status: Option<&Status>, written: Option<u64>, runner: &Runner, prj: &Project, shown: (usize, Option<u64>), ui: &mut egui::Ui) -> Option<[String; 2]> {
        if !self.open {
            return None;
        }
        if !layout::is_manifest(file) {
            ui.label(tr("Only a project folder keeps a history of its changes"));
            return None;
        }
        self.follow(file, status, written, runner, prj);
        self.choice(prj, shown, ui);
        if let Some(e) = &self.error {
            ui.colored_label(crate::style::error(), e);
        }
        if let Some(segment) = &self.broken {
            ui.colored_label(crate::style::warning(), tr_fmt!("The history segment {} fails its hash chain or cannot be read; project_history lists the details", segment));
        }
        let about = self.about.as_ref()?;
        if let Some(day) = &about.cleaned {
            ui.weak(tr_fmt!("The changes before {} were dropped by a clean-up of the history", day));
        }
        if !self.in_git {
            ui.weak(tr("The project is in no git repository: the changes are listed without commits"));
        }
        if about.entries.is_empty() {
            ui.label(tr("The history has no change of it"));
            return None;
        }
        ui.label(tr_fmt!("Changes in the history: {}", about.entries.len()));
        let mut clicked = None;
        let height = ui.spacing().interact_size.y;
        egui::ScrollArea::both().id_salt("git_history").auto_shrink([false, false]).show_rows(ui, height, self.rows.len(), |ui, rows| {
            for row in &self.rows[rows] {
                let (heads, at) = match *row {
                    Row::Origin(at) => (true, at),
                    Row::Line(at) => (false, at),
                };
                let menu = row_menu::begin(ui, (heads, &about.entries[at].segment, about.entries[at].key));
                ui.horizontal(|ui| match *row {
                    Row::Origin(at) => clicked = origin(self.origins[at].as_ref(), self.job.is_some(), ui).or(clicked.take()),
                    Row::Line(at) => line(&about.entries[at], ui),
                });
                menu.end(ui);
            }
        });
        clicked
    }

    /// What the history is about, and the pages and devices to choose from.
    fn choice(&mut self, prj: &Project, shown: (usize, Option<u64>), ui: &mut egui::Ui) {
        let mut chosen = None;
        ui.horizontal(|ui| {
            if let Some(subject) = self.subject {
                ui.weak(match subject {
                    Subject::Page(_) => tr("Page"),
                    Subject::Device(_) => tr("Device"),
                });
                match (name_of(prj, subject), self.about.iter().flat_map(|about| &about.gone).find(|(gone, _)| *gone == subject)) {
                    (Some(name), _) => _ = ui.label(RichText::new(name).strong()),
                    (None, Some((_, name))) => {
                        ui.label(RichText::new(name).strong());
                        ui.weak(tr("removed"));
                    }
                    (None, None) => _ = ui.weak(tr("removed")),
                }
            }
            let current = subject_of(prj, shown);
            if ui.add_enabled(current.is_some() && current != self.subject, egui::Button::new(tr("Take the selection"))).on_hover_text(tr("Shows the history of the device selected in the editor, or of the page shown there")).clicked() {
                chosen = current;
            }
            ui.menu_button(tr("Choose"), |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.search).hint_text(tr("Search")).desired_width(300.0));
                let found = choices(prj, self.about.as_ref(), &self.search);
                let height = ui.spacing().interact_size.y;
                egui::ScrollArea::vertical().max_height(400.0).show_rows(ui, height, found.len(), |ui, rows| {
                    for (subject, name, gone) in &found[rows] {
                        ui.horizontal(|ui| {
                            if ui.button(name).clicked() {
                                chosen = Some(*subject);
                                ui.close();
                            }
                            if *gone {
                                ui.weak(tr("removed"));
                            }
                        });
                    }
                });
            });
            if let Some(job) = &self.job {
                ui.add(egui::ProgressBar::new(job.progress().fraction).desired_width(120.0));
                if ui.button(tr("Cancel")).clicked() {
                    self.cancel();
                }
            }
        });
        if let Some(subject) = chosen {
            self.choose(subject);
            ui.ctx().request_repaint();
        }
    }
}

/// The pages, the devices and those the history saw removed whose name has `search` in it.
fn choices(prj: &Project, about: Option<&About>, search: &str) -> Vec<(Subject, String, bool)> {
    let pages = prj.pages.iter().map(|page| (Subject::Page(page.id), page_name(page), false));
    let devices = prj.names.iter().map(|(tag, id)| (Subject::Device(*id), tag.clone(), false));
    let gone = about.iter().flat_map(|about| &about.gone).map(|(subject, name)| (*subject, name.clone(), true));
    let search = search.trim().to_lowercase();
    pages.chain(devices).chain(gone).filter(|(_, name, _)| name.to_lowercase().contains(&search)).collect()
}

/// The rows of the lines with these origins: in a repository each run of one origin below it.
fn rows(origins: &[Option<Origin>], in_git: bool) -> Vec<Row> {
    let mut rows = Vec::with_capacity(origins.len());
    for (at, origin) in origins.iter().enumerate() {
        if in_git && (at == 0 || origins[at - 1] != *origin) {
            rows.push(Row::Origin(at));
        }
        rows.push(Row::Line(at));
    }
    rows
}

/// Where the lines below it come from; the revisions of its pictures when it is clicked.
fn origin(origin: Option<&Origin>, running: bool, ui: &mut egui::Ui) -> Option<[String; 2]> {
    let named = |commit: &Commit| format!("{}  {}  {}", commit.id, commit.day, commit.title.chars().take(80).collect::<String>());
    match origin {
        None => _ = ui.weak(if running { tr("Looking for the commit") } else { tr("The commit was not looked up") }),
        Some(Origin::NoCommit) => _ = ui.label(RichText::new(tr("In no commit yet")).strong()),
        Some(Origin::Unknown) => _ = ui.weak(tr("The commit cannot be told: this clone lacks files of earlier commits")),
        Some(Origin::Commit(commit) | Origin::UpTo(commit)) => {
            let text = RichText::new(named(commit)).strong();
            if commit.cut {
                ui.label(text).on_hover_text(tr("The commit before it is not on this computer, so there is nothing to compare it with"));
            } else if ui.link(text).on_hover_text(tr("Show the pages this commit changed, before and after")).offered(tr("Show")).clicked() {
                return Some([commit.before.clone().unwrap_or_default(), commit.id.clone()]);
            }
            if matches!(origin, Some(Origin::UpTo(_))) {
                ui.weak(tr("or an earlier commit that is not on this computer"));
            }
        }
    }
    None
}

/// A line: when, by whom and what of the page or device.
fn line(entry: &Entry, ui: &mut egui::Ui) {
    ui.add_space(ui.spacing().indent);
    ui.label(time_text(&entry.time)).on_hover_text(&entry.command);
    ui.label(&entry.author);
    for Change { kind, what, name, properties } in &entry.changes {
        ui.label(RichText::new(record_title(*kind)).color(kind_color(record_kind(*kind))));
        ui.weak(match what {
            What::Object(kind) => kind_title(*kind),
            What::Device => tr("Device"),
            What::Unknown => tr("Object"),
            What::Fields => tr("Project data"),
        });
        ui.label(name);
        let properties: Vec<&str> = properties.iter().map(|p| translation(p, lang()).unwrap_or(p)).collect();
        if !properties.is_empty() {
            ui.label(RichText::new(properties.join(", ")).small());
        }
    }
    if entry.more > 0 {
        ui.weak(tr_fmt!("and {} more objects", entry.more));
    }
}

#[cfg(test)]
mod tests;
