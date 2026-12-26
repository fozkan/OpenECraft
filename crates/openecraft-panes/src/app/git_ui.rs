//! Git pane (roadmap 3.29): the state of the git repository of the open project folder or split project, and the
//! changes not committed by page and object. Only reads, in a job beside the window: when the pane is shown, after
//! the folder was written, when a window of the editor gets the focus, and on request. No program the settings of the
//! repository itself name is run (`openecraft_git::status::programs`).

use super::compare_ui::{kind_color, record_kind, record_title, same_object};
use crate::session::Session;
use egui::RichText;
use openecraft_core::compare::changes::{changes, unlisted, Kind, ObjectChange};
use openecraft_core::compare::page_name;
use openecraft_core::model::Project;
use openecraft_core::properties::device_place;
use openecraft_core::fsys::Native;
use openecraft_core::store::local::{Client, Join};
use openecraft_core::store::{is_split_index, layout};
use openecraft_git::status::{committed, of_project, programs, states, status, unnamed, FileChange, Status, UnderWay};
use openecraft_i18n::{tr, tr_fmt, Lang};
use openecraft_jobs::{Handle, Outcome, Runner};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// How often the files are looked at for a fold of the program that hosts the folder, in seconds.
const HOST_ASKED: f64 = 1.0;

/// Kind, id and name of an object, as the Compare pane looks it up.
type Object = (&'static str, Option<u64>, String);

#[derive(Default)]
pub struct GitUi {
    /// Where the state is read (the editor gives the runner of its threads); none: here, at once.
    pub runner: Option<Runner>,
    /// The manifest or index the rest is about.
    of: Option<PathBuf>,
    state: Option<State>,
    job: Option<Handle<State>>,
    /// The state of the files (`Session::written`) and the language the last reading was started for; none: read again.
    at: Option<(Option<u64>, Lang)>,
    /// `Session::written`, and when it was asked for.
    written: (Option<u64>, bool),
    asked: f64,
    /// The committed project being read for the Compare pane.
    comparing: Option<Handle<Result<Comparison, String>>>,
    /// Whether a window of the editor had the focus, and the pass the pane was last drawn in.
    focused: bool,
    pass: u64,
}

/// What was read of the repository.
enum State {
    NoGit,
    NoRepository,
    /// The settings of the repository that name programs reading its state would run.
    Programs(Vec<String>),
    Failed(String),
    Found(Box<Found>),
}

struct Found {
    status: Status,
    /// The commit holds the project, so that it can be compared with it.
    in_commit: bool,
    notes: Vec<String>,
    /// Why the changes have no names.
    error: Option<String>,
    lines: Vec<Line>,
}

/// A line of the list.
#[derive(Debug, PartialEq)]
enum Line {
    Heading(String),
    /// The changes of one object, one per property.
    Object(Vec<ObjectChange>),
    File(String, FileChange),
}

/// The project of the last commit, for the Compare pane.
pub struct Comparison {
    pub name: String,
    pub project: Project,
    pub object: Option<Object>,
}

/// What the pane asks of the app after drawing.
#[derive(Default)]
pub struct GitOut {
    /// Select the object (page index and item, 0: the page).
    pub jump: Option<(usize, u64)>,
    /// Show the comparison in the Compare pane.
    pub compare: Option<Comparison>,
    pub note: Option<String>,
    pub error: Option<String>,
}

/// The folder and the name in it of a manifest or index.
fn place(file: &Path) -> (PathBuf, String) {
    let dir = file.parent().filter(|dir| !dir.as_os_str().is_empty()).unwrap_or(Path::new("."));
    (dir.to_path_buf(), file.file_name().unwrap_or_default().to_string_lossy().into_owned())
}

/// Reads the state of the repository around the project of `file`.
fn read(file: &Path) -> State {
    let (dir, entry) = place(file);
    if !openecraft_git::installed() {
        return State::NoGit;
    }
    let found = openecraft_git::has_work_tree(&dir).and_then(|inside| {
        if !inside {
            return Ok(State::NoRepository);
        }
        // Before anything that could run them.
        let programs = programs(&dir)?;
        if !programs.is_empty() {
            return Ok(State::Programs(programs));
        }
        Ok(State::Found(Box::new(found(&dir, &entry, status(&dir)?))))
    });
    found.unwrap_or_else(State::Failed)
}

fn found(dir: &Path, entry: &str, status: Status) -> Found {
    let mut found = Found { status, in_commit: false, notes: Vec::new(), error: None, lines: Vec::new() };
    let mut named = false;
    // Without a changed file of the project there is nothing to read.
    if found.status.files.keys().any(|path| of_project(entry, path)) {
        match states(dir, entry, &found.status) {
            Ok(both) => {
                if let Some(path) = &both.moved_from {
                    found.notes.push(tr_fmt!("The project was renamed or moved since the last commit, which has it as {}", path));
                }
                if let Some(before) = &both.before {
                    found.in_commit = true;
                    found.lines = object_lines(changes(before, &both.after), before, &both.after);
                    let other = unlisted(before, &both.after);
                    named = !found.lines.is_empty() || !other.is_empty();
                    if !other.is_empty() {
                        found.notes.push(tr_fmt!("Other data of the project changed: {}", other.join(", ").replace('_', " ")));
                    }
                } else {
                    // All of it is new: no list of every object.
                    named = true;
                    found.notes.push(tr("The project is in no commit yet").to_string());
                }
            }
            Err(e) => found.error = Some(tr_fmt!("The changes are listed as files only: {}", e)),
        }
    }
    let files: Vec<Line> = unnamed(entry, &found.status, named).map(|(path, change)| Line::File(path.to_string(), change)).collect();
    if !files.is_empty() {
        found.lines.push(Line::Heading(tr("Files").to_string()));
        found.lines.extend(files);
    }
    found
}

/// The changes by page, in the order of the pages (those removed last), then the objects on no page; one line per object.
fn object_lines(changes: Vec<ObjectChange>, before: &Project, after: &Project) -> Vec<Line> {
    let mut pages: HashMap<u64, (usize, String)> = HashMap::new();
    for (i, p) in after.pages.iter().chain(&before.pages).enumerate() {
        pages.entry(p.id).or_insert_with(|| (i, page_name(p)));
    }
    let mut objects: Vec<Vec<ObjectChange>> = Vec::new();
    for c in changes {
        match objects.last_mut().filter(|o| same_object(&o[0], &c)) {
            Some(object) => object.push(c),
            None => objects.push(vec![c]),
        }
    }
    let page = |object: &[ObjectChange]| page_of(&object[0]).and_then(|id| pages.get(&id));
    objects.sort_by_key(|o| page(o).map_or(usize::MAX, |(at, _)| *at));
    let (mut lines, mut last) = (Vec::new(), None);
    for object in objects {
        let page = page(&object);
        let at = page.map(|(at, _)| *at);
        if last != Some(at) {
            lines.push(Line::Heading(page.map_or_else(|| tr("Project").to_string(), |(_, name)| name.clone())));
            last = Some(at);
        }
        lines.push(Line::Object(object));
    }
    lines
}

/// The page a change is on, or is of.
fn page_of(c: &ObjectChange) -> Option<u64> {
    c.page.or(c.id.filter(|_| c.object == "Page"))
}

/// Whether the object can have a place in the project of now.
fn has_place(c: &ObjectChange) -> bool {
    c.kind != Kind::Removed && (page_of(c).is_some() || matches!(c.object, "Device" | "Terminal strip" | "Plug" | "PLC card" | "Cable"))
}

/// Where the object is in the project of now: the page index and the item (0: the page).
fn place_of(prj: &Project, c: &ObjectChange) -> Option<(usize, u64)> {
    match page_of(c) {
        Some(page) => prj.pages.iter().position(|p| p.id == page).map(|i| (i, c.page.and(c.id).unwrap_or(0))),
        None if c.object == "Cable" => {
            let definition = prj.pages.iter().enumerate().find_map(|(i, p)| p.cable_defs.iter().find(|d| d.cable == c.name).map(|d| (i, d.id)));
            definition.or_else(|| prj.pages.iter().enumerate().find_map(|(i, p)| p.wires.iter().find(|w| w.cable == c.name).map(|w| (i, w.id))))
        }
        None => device_place(prj, &c.name),
    }
}

impl GitUi {
    /// Takes what was read and starts the next reading when one is due.
    fn follow(&mut self, session: &mut Session, file: &Path, ui: &egui::Ui) {
        if self.of.as_deref() != Some(file) {
            *self = GitUi { runner: self.runner.take(), of: Some(file.to_path_buf()), ..Default::default() };
        }
        let pass = ui.ctx().cumulative_pass_nr();
        let focused = ui.input(|i| i.raw.viewports.values().any(|v| v.focused == Some(true)));
        let shown_again = pass != self.pass && pass != self.pass + 1;
        if shown_again || focused && !self.focused {
            self.at = None;
        }
        (self.pass, self.focused) = (pass, focused);
        // The edits of the last seconds are in the files too. Another program that hosts the folder is asked in the job.
        let ask_host = self.at.is_none() && session.follows_host();
        if self.at.is_none() {
            session.fold_committed();
        }
        let time = ui.input(|i| i.time);
        // The host tells no fold: what it wrote is looked up on the disk.
        if !session.follows_host() || self.at.is_none() || time - self.asked >= HOST_ASKED {
            (self.written, self.asked) = (session.written(), time);
        }
        if session.follows_host() {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(HOST_ASKED));
        }
        let now = (self.written.0, openecraft_i18n::lang());
        if let Some(outcome) = self.job.as_ref().and_then(Handle::take) {
            self.job = None;
            let state = match outcome {
                Outcome::Done(state) => state,
                Outcome::Cancelled => State::Failed(String::new()),
                Outcome::Failed(e) => State::Failed(e),
            };
            // The folder was written meanwhile: an error can come from half of a save, and it is read again.
            let failed = matches!(&state, State::Failed(_)) || matches!(&state, State::Found(f) if f.error.is_some());
            if self.at == Some(now) || !failed {
                self.state = Some(state);
            }
        }
        if self.job.is_none() && self.at != Some(now) {
            self.at = Some(now);
            let file = file.to_path_buf();
            self.job = Some(self.runner().start(tr("Reading the git repository"), move |_: &openecraft_jobs::Ctx| {
                if ask_host {
                    // One that does not fold leaves the note of the changes the files lack.
                    if let Ok(Join::Joined(host)) = Client::join(&Native, &place(&file).0) {
                        _ = host.fold();
                    }
                }
                read(&file)
            }));
        }
    }

    fn runner(&self) -> Runner {
        self.runner.clone().unwrap_or_else(Runner::inline)
    }

    /// Reads the project of the last commit with all it holds, to compare the open one with it.
    fn compare(&mut self, object: Option<Object>) {
        let (Some(file), Some(State::Found(found))) = (&self.of, &self.state) else { return };
        let ((dir, entry), status) = (place(file), found.status.clone());
        let name = tr_fmt!("Commit {}", short(&status));
        let read = move |_: &openecraft_jobs::Ctx| match committed(&dir, &entry, &status)? {
            Some(project) => Ok(Comparison { name, project, object }),
            None => Err(tr("The project is in no commit yet").to_string()),
        };
        self.comparing = Some(self.runner().start(tr("Reading the git repository"), read));
    }

    fn compared(&mut self, out: &mut GitOut) {
        let Some(outcome) = self.comparing.as_ref().and_then(Handle::take) else { return };
        self.comparing = None;
        match outcome {
            Outcome::Done(Ok(found)) => out.compare = Some(found),
            Outcome::Done(Err(e)) | Outcome::Failed(e) => out.error = Some(e),
            Outcome::Cancelled => {}
        }
    }
}

/// The commit of HEAD as git shortens it.
fn short(status: &Status) -> &str {
    status.commit.as_deref().map_or("", |c| c.get(..8).unwrap_or(c))
}

pub fn git_pane(session: &mut Session, st: &mut GitUi, ui: &mut egui::Ui) -> GitOut {
    let mut out = GitOut::default();
    if !openecraft_ui::io::has_file_system() {
        ui.label(tr("Git works in the desktop editor only"));
        return out;
    }
    if let Err(e) = session.not_shown() {
        ui.label(e);
        return out;
    }
    let Some(file) = session.file_name.as_ref().map(PathBuf::from).filter(|f| layout::is_manifest(f) || is_split_index(f)) else {
        ui.label(tr("Git needs a project saved as a project folder or split project"));
        return out;
    };
    st.follow(session, &file, ui);
    st.compared(&mut out);
    let mut compare = None;
    ui.horizontal(|ui| {
        if ui.button(tr("Refresh")).clicked() {
            st.at = None;
            ui.ctx().request_repaint();
        }
        if matches!(&st.state, Some(State::Found(f)) if f.in_commit) && ui.button(tr("Compare with the last commit")).clicked() {
            compare = Some(None);
        }
        if st.job.is_some() || st.comparing.is_some() {
            ui.spinner();
        }
    });
    if st.written.1 {
        ui.weak(if session.saves_per_operation() { tr("Changes that are not written to the project folder yet are not listed") } else { tr("Changes since the last Save are not listed") });
    }
    ui.separator();
    match &st.state {
        None => {}
        Some(State::NoGit) => {
            ui.label(tr("Git is not installed on this computer, or it does not start"));
            ui.hyperlink_to(tr("Download git"), "https://git-scm.com/downloads");
        }
        Some(State::NoRepository) => {
            ui.label(tr("The project is in no git repository yet. To set one up, run these two commands in its folder:"));
            // The folder is not part of them: its name could hold what a shell runs.
            ui.monospace("git init\nopenecraft-cli setup_git");
            ui.weak(place(&file).0.display().to_string());
        }
        Some(State::Programs(names)) => {
            ui.label(tr("The settings of this repository name programs that git runs when it reads the changes. They can come from someone else, so they are not run and the state is not shown:"));
            ui.monospace(names.join("\n"));
            ui.weak(tr("Programs in your own git settings (git config --global) are used"));
        }
        Some(State::Failed(e)) => _ = ui.colored_label(crate::style::error(), e),
        Some(State::Found(found)) => {
            head(found, ui);
            ui.separator();
            list(found, session, ui, &mut out, &mut compare);
        }
    }
    if let Some(object) = compare {
        st.compare(object);
    }
    out
}

/// The branch, its upstream branch and what is under way.
fn head(found: &Found, ui: &mut egui::Ui) {
    let status = &found.status;
    let branch = match &status.branch {
        Some(name) => tr_fmt!("Branch {}", name),
        None => tr_fmt!("No branch: the commit {} is checked out", short(status)),
    };
    ui.label(RichText::new(branch).strong());
    match (&status.upstream, status.ahead_behind) {
        (Some(name), Some((ahead, behind))) => {
            ui.label(tr_fmt!("{} commits ahead of {}, {} behind (as of the last fetch)", ahead, name, behind));
        }
        (Some(name), None) => _ = ui.label(tr_fmt!("The upstream branch {} is gone", name)),
        (None, _) => _ = ui.weak(tr("No upstream branch")),
    }
    if let Some(what) = status.under_way {
        let text = match what {
            UnderWay::Merge => tr("A merge is under way"),
            UnderWay::SquashMerge => tr("A squash merge waits for its commit"),
            UnderWay::Rebase => tr("A rebase is under way"),
            UnderWay::CherryPick => tr("A cherry-pick is under way"),
            UnderWay::Revert => tr("A revert is under way"),
        };
        ui.colored_label(crate::style::warning(), text);
    }
    for note in &found.notes {
        ui.label(note);
    }
    if let Some(e) = &found.error {
        ui.colored_label(crate::style::error(), e);
    }
}

fn list(found: &Found, session: &Session, ui: &mut egui::Ui, out: &mut GitOut, compare: &mut Option<Option<Object>>) {
    if found.status.files.is_empty() {
        ui.label(tr("Nothing changed since the last commit"));
        return;
    }
    let height = ui.spacing().interact_size.y;
    egui::ScrollArea::both().auto_shrink([false, false]).show_rows(ui, height, found.lines.len(), |ui, rows| {
        for line in &found.lines[rows] {
            ui.horizontal(|ui| match line {
                Line::Heading(text) => _ = ui.label(RichText::new(text).strong()),
                Line::Object(records) => object_line(records, session, ui, out, compare),
                Line::File(path, change) => {
                    let (kind, title) = match change {
                        FileChange::Added => (Kind::Added, record_title(Kind::Added)),
                        FileChange::Removed => (Kind::Removed, record_title(Kind::Removed)),
                        FileChange::Changed => (Kind::Changed, record_title(Kind::Changed)),
                        FileChange::Conflict => (Kind::Removed, tr("not merged")),
                    };
                    ui.label(RichText::new(title).color(kind_color(record_kind(kind))));
                    ui.label(path);
                }
            });
        }
    });
}

fn object_line(records: &[ObjectChange], session: &Session, ui: &mut egui::Ui, out: &mut GitOut, compare: &mut Option<Option<Object>>) {
    let c = &records[0];
    ui.label(RichText::new(record_title(c.kind)).color(kind_color(record_kind(c.kind))));
    ui.label(RichText::new(tr(c.object)).weak());
    if !has_place(c) {
        ui.label(&c.name);
    } else if ui.link(&c.name).clicked() {
        out.jump = place_of(&session.prj, c);
        if out.jump.is_none() {
            out.note = Some(tr_fmt!("{} is on no page", c.name));
        }
    }
    let properties: Vec<&str> = records.iter().filter(|c| !c.property.is_empty()).map(|c| openecraft_i18n::translation(&c.property, openecraft_i18n::lang()).unwrap_or(&c.property)).collect();
    if !properties.is_empty() && ui.link(RichText::new(properties.join(", ")).small()).on_hover_text(tr("Show the old and the new values in the Compare pane")).clicked() {
        *compare = Some(Some((c.object, c.id, c.name.clone())));
    }
}

#[cfg(test)]
mod tests;
