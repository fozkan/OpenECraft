//! Git pane (roadmap 3.29): the state of the git repository of the open project folder or split project, and the
//! changes not committed by page and object, read in a job beside the window: when the pane is shown, after the folder
//! was written, when a window of the editor gets the focus, and on request. It sets the repository up too
//! (`openecraft_git::setup`), commits the project ([`commit`]), fetches, pulls and pushes ([`sync`]), changes the
//! branch ([`branches`]), makes work trees for agents ([`trees`]), makes and shows the pull request at GitHub ([`pull_request`]), shows the
//! pages of two commits or branches side by side ([`pictures`]) and the history of a page or device ([`history`]). No program the
//! repository itself names is run before the user allowed it (`openecraft_git::foreign`).

mod branches;
mod clone;
mod commit;
mod history;
mod pictures;
mod pull_request;
mod sync;
mod trees;

use super::compare_ui::{kind_color, record_kind, record_title, same_object};
use openecraft_ui::row_menu::{self, Offered};
use crate::session::Session;
use egui::RichText;
use openecraft_api::Plugins;
use openecraft_core::compare::changes::{changes, unlisted, Kind, ObjectChange};
use openecraft_core::compare::page_name;
use openecraft_core::model::Project;
use openecraft_core::properties::device_place;
use openecraft_core::fsys::Native;
use openecraft_core::store::local::{Client, Join};
use openecraft_core::store::{is_split_index, layout};
use openecraft_git::branches::Branch;
use openecraft_git::foreign::{foreign, Question};
use openecraft_git::setup::{is_set_up, set_up, Done, HookState, SetUp, WorkflowState, WORKFLOW_FILE};
use openecraft_git::status::{committed, of_project, programs, states, status_with_workflow, unnamed, FileChange, Status, UnderWay};
use openecraft_git::sync::{can_take_back, remotes, Remotes};
use openecraft_git::worktrees::Tree;
use openecraft_i18n::{tr, tr_fmt, Lang};
use openecraft_jobs::{Handle, Outcome, Runner};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

pub use clone::CloneUi;
pub use openecraft_git::foreign::Answers;
pub use openecraft_git::setup::Program;
pub use pull_request::Gh;

/// The key of the app settings with the programs this user allowed ([`GitUi::answers`]).
pub const ANSWERS_KEY: &str = "git_allowed_programs";

/// How often the files are looked at for a fold of the program that hosts the folder, in seconds.
const HOST_ASKED: f64 = 1.0;

/// Kind, id and name of an object, as the Compare pane looks it up.
type Object = (&'static str, Option<u64>, String);

/// The parts of a project whose git commands can go on when another one is opened.
type Parts = (commit::CommitUi, sync::SyncUi, branches::BranchesUi, trees::TreesUi, pull_request::PullUi);

#[derive(Default)]
pub struct GitUi {
    /// Where the state is read (the editor gives the runner of its threads); none: here, at once.
    pub runner: Option<Runner>,
    /// The command line git is to run as the merge driver and in the hooks (given by the editor); none: not installed.
    pub program: Option<Program>,
    /// The command line program of GitHub (given by the editor); none: not used.
    pub gh: Option<Gh>,
    /// The programs of repositories this user allowed git to run, kept in the app settings and never in a repository.
    pub answers: Answers,
    /// The set-up is shown although it was done.
    pub set_up_open: bool,
    /// The set-up writes the GitHub workflow too.
    workflow: bool,
    setting_up: Option<Handle<Result<SetUp, String>>>,
    /// The programs to ask about before the set-up.
    question: Option<Question>,
    /// What became of the set-up.
    result: Option<Result<Done, String>>,
    /// The manifests and indexes of the other open projects (given by the editor), which nothing holds while git changes files.
    pub beside: Vec<PathBuf>,
    /// The manifest or index the rest is about.
    of: Option<PathBuf>,
    state: Option<State>,
    job: Option<Handle<State>>,
    /// The state of the files (`Session::written`) and the language the last reading was started for; none: read again.
    at: Option<(Option<u64>, Lang)>,
    /// `Session::written`, and when it was asked for.
    written: (Option<u64>, bool),
    asked: f64,
    /// The page the editor shows (its index) and the object selected on it, given by the editor: their history is offered.
    pub shown: (usize, Option<u64>),
    history: history::HistoryUi,
    /// The committed project being read for the Compare pane.
    comparing: Option<Handle<Result<Comparison, String>>>,
    pictures: pictures::Pictures,
    commit: commit::CommitUi,
    sync: sync::SyncUi,
    branches: branches::BranchesUi,
    trees: trees::TreesUi,
    pull: pull_request::PullUi,
    /// The same of the projects that were open before, by their manifest or index: one can run on.
    elsewhere: BTreeMap<PathBuf, Parts>,
    /// Whether a window of the editor had the focus, and the pass the pane was last drawn in.
    focused: bool,
    pass: u64,
}

/// What was read of the repository.
enum State {
    NoGit,
    NoRepository,
    /// The programs of the repository, of which reading its state would run some.
    Asks(Question),
    Failed(String),
    Found(Box<Found>),
}

struct Found {
    /// The manifest or index, by its name.
    entry: String,
    status: Status,
    /// The commit holds the project, so that it can be compared with it.
    in_commit: bool,
    /// The files that are not of the project.
    others: BTreeSet<String>,
    /// The merge driver and the hooks are registered.
    set_up: bool,
    notes: Vec<String>,
    /// Why the changes have no names.
    error: Option<String>,
    lines: Vec<Line>,
    remotes: Remotes,
    branches: Vec<Branch>,
    trees: Vec<Tree>,
    /// The merge under way can be taken back.
    take_back: bool,
    /// What the merge under way left to decide.
    conflicts: Option<Result<openecraft_git::conflicts::Conflicts, String>>,
}

/// A line of the list.
#[derive(Debug, PartialEq)]
enum Line {
    Heading(String),
    /// The changes of one object, one per property.
    Object(Vec<ObjectChange>),
    File(String, FileChange),
}

/// What a [`Line`] is about: its text, and of an object the IDs and the name.
type LineId<'a> = (&'a str, Option<(Option<u64>, Option<u64>, Option<u64>, &'a str)>);

impl Line {
    /// What the line is about, for the menu of its row.
    fn id(&self) -> LineId<'_> {
        match self {
            Line::Heading(text) => (text, None),
            Line::Object(records) => (records[0].object, Some((records[0].id, records[0].old_id, records[0].page, &records[0].name))),
            Line::File(path, _) => (path, None),
        }
    }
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

/// Reads the state of the repository around the project of `file`; `program` and `answers`: those of [`GitUi`].
fn read(file: &Path, program: Option<&Program>, answers: &Answers) -> State {
    let (dir, entry) = place(file);
    if !openecraft_git::installed() {
        return State::NoGit;
    }
    let found = openecraft_git::has_work_tree(&dir).and_then(|inside| {
        if !inside {
            return Ok(State::NoRepository);
        }
        // Before anything that could run them.
        if !programs(&dir)?.is_empty() {
            let question = foreign(&dir, program)?;
            if !question.allowed(answers) {
                return Ok(State::Asks(question));
            }
        }
        let mut found = found(&dir, &entry, status_with_workflow(&dir)?);
        found.remotes = remotes(&dir, found.status.branch.as_deref())?;
        found.branches = openecraft_git::branches::branches(&dir, &found.remotes.names)?;
        found.trees = openecraft_git::worktrees::trees(&dir)?;
        found.take_back = found.status.under_way == Some(UnderWay::Merge) && can_take_back(&dir)?;
        if found.status.under_way == Some(UnderWay::Merge) {
            found.conflicts = openecraft_git::conflicts::read(&dir, &entry).transpose();
        }
        found.set_up = program.map_or(Ok(false), |program| is_set_up(&dir, program))?;
        Ok(State::Found(Box::new(found)))
    });
    found.unwrap_or_else(State::Failed)
}

fn found(dir: &Path, entry: &str, status: Status) -> Found {
    let mut found = Found { entry: entry.to_string(), status, in_commit: false, others: BTreeSet::new(), set_up: false, notes: Vec::new(), error: None, lines: Vec::new(), remotes: Remotes::default(), branches: Vec::new(), trees: Vec::new(), take_back: false, conflicts: None };
    let (mut named, mut moved_from) = (false, None);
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
                moved_from = both.moved_from;
            }
            Err(e) => found.error = Some(tr_fmt!("The changes are listed as files only: {}", e)),
        }
    }
    match openecraft_git::commit::others(dir, entry, &found.status, moved_from.as_deref()) {
        Ok(others) => found.others = others.into_iter().collect(),
        Err(e) => _ = found.error.get_or_insert(e),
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
    pub fn with_answers(answers: Answers) -> GitUi {
        GitUi { answers, ..Default::default() }
    }

    /// Turns to the project of the window, with what was left of its commit; none: one git cannot have.
    fn turn_to(&mut self, file: Option<&Path>, out: &mut GitOut) {
        if self.of.as_deref() == file {
            return;
        }
        let mut elsewhere = std::mem::take(&mut self.elsewhere);
        let (focus, show, show_pull) = (self.commit.focus, self.branches.show, self.pull.show);
        if let Some(old) = self.of.take() {
            let (mut commit, mut sync, branches, trees) = (std::mem::take(&mut self.commit), std::mem::take(&mut self.sync), std::mem::take(&mut self.branches), std::mem::take(&mut self.trees));
            commit.leave(&old, out);
            sync.leave();
            elsewhere.insert(old, (commit, sync, branches, trees, std::mem::take(&mut self.pull)));
        }
        let (mut commit, sync, mut branches, trees, mut pull) = file.and_then(|file| elsewhere.remove(file)).unwrap_or_default();
        (commit.focus, branches.show, pull.show) = (focus, show, show_pull);
        *self = GitUi {
            runner: self.runner.take(),
            program: self.program.take(),
            gh: self.gh.take(),
            answers: std::mem::take(&mut self.answers),
            set_up_open: self.set_up_open,
            beside: std::mem::take(&mut self.beside),
            shown: self.shown,
            of: file.map(Path::to_path_buf),
            commit,
            sync,
            branches,
            trees,
            pull,
            elsewhere,
            ..Default::default()
        };
    }

    /// Takes what was read and starts the next reading when one is due.
    fn follow(&mut self, session: &mut Session, file: &Path, ui: &egui::Ui) {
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
                if let State::Found(found) = &state {
                    self.commit.propose(found, file);
                }
                self.state = Some(state);
                self.pictures.listed = false;
            }
        }
        if self.job.is_none() && self.at != Some(now) {
            self.at = Some(now);
            let (file, program, answers) = (file.to_path_buf(), self.program.clone(), self.answers.clone());
            self.job = Some(self.runner().start(tr("Reading the git repository"), move |_: &openecraft_jobs::Ctx| {
                if ask_host {
                    // One that does not fold leaves the note of the changes the files lack.
                    if let Ok(Join::Joined(host)) = Client::join(&Native, &place(&file).0) {
                        _ = host.fold();
                    }
                }
                read(&file, program.as_ref(), &answers)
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

    /// Shows the parts of the pane whose place the page pictures and the history take.
    fn show_parts(&mut self) {
        self.pictures.open = false;
        self.history = history::HistoryUi::default();
    }

    /// Starts the set-up of the repository.
    fn start_set_up(&mut self) {
        let (Some(file), Some(program)) = (&self.of, self.program.clone()) else { return };
        let ((dir, entry), workflow, answers) = (place(file), self.workflow, self.answers.clone());
        (self.question, self.result) = (None, None);
        self.setting_up = Some(self.runner().start(tr("Setting up the git repository"), move |_: &openecraft_jobs::Ctx| set_up(&dir, &entry, &program, workflow, &answers)));
    }

    fn follow_set_up(&mut self) {
        let Some(outcome) = self.setting_up.as_ref().and_then(Handle::take) else { return };
        self.setting_up = None;
        match outcome {
            Outcome::Done(Ok(SetUp::Asks(question))) => self.question = Some(question),
            Outcome::Done(Ok(SetUp::Done(done))) => (self.result, self.set_up_open) = (Some(Ok(done)), false),
            Outcome::Done(Err(e)) | Outcome::Failed(e) => self.result = Some(Err(e)),
            Outcome::Cancelled => {}
        }
        // Also after an error, which can come after a part of it.
        self.at = None;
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

pub fn git_pane(session: &mut Session, plugins: &Plugins, st: &mut GitUi, ui: &mut egui::Ui) -> GitOut {
    let mut out = GitOut::default();
    if !openecraft_ui::io::has_file_system() {
        ui.label(tr("Git works in the desktop editor only"));
        return out;
    }
    let file = session.file_name.as_ref().map(PathBuf::from).filter(|f| layout::is_manifest(f) || is_split_index(f));
    st.turn_to(file.as_deref(), &mut out);
    commit::elsewhere(&mut st.elsewhere, ui, &mut out);
    if let Err(e) = session.not_shown() {
        ui.label(e);
        return out;
    }
    let Some(file) = file else {
        ui.label(tr("Git needs a project saved as a project folder or split project"));
        return out;
    };
    st.follow_set_up();
    st.follow(session, &file, ui);
    st.follow_commit(session, ui);
    st.follow_sync(session, plugins, ui);
    st.follow_branch(ui);
    st.follow_tree(ui);
    st.follow_pull(ui);
    st.compared(&mut out);
    let mut compare = None;
    ui.horizontal(|ui| {
        if ui.button(tr("Refresh")).clicked() {
            (st.at, st.result) = (None, None);
            st.history.refresh();
            ui.ctx().request_repaint();
        }
        if matches!(&st.state, Some(State::Found(f)) if f.in_commit) && ui.button(tr("Compare with the last commit")).clicked() {
            compare = Some(None);
        }
        if matches!(&st.state, Some(State::Found(f)) if f.status.commit.is_some()) {
            st.pictures.toggle(ui);
        }
        if matches!(&st.state, Some(State::Found(_) | State::NoRepository | State::NoGit)) {
            let covered = st.pictures.open && matches!(&st.state, Some(State::Found(f)) if f.status.commit.is_some());
            if st.history.toggle(&session.prj, st.shown, covered, ui) {
                st.pictures.hide();
            }
        }
        if st.job.is_some() || st.comparing.is_some() || st.setting_up.is_some() || st.commit.busy() || st.sync.busy() || st.branches.busy() || st.trees.busy() || st.pull.busy() {
            ui.spinner();
        }
    });
    if st.written.1 {
        ui.weak(if session.saves_per_operation() { tr("Changes that are not written to the project folder yet are not listed") } else { tr("Changes since the last Save are not listed") });
    }
    ui.separator();
    set_up_part(st, &file, ui);
    let (mut allowed, mut act, mut sync_act, mut branch_act, mut tree_act, mut pull_act, runner) = (None, None, None, None, None, None, st.runner());
    let (mut commit_shown, written) = (None, st.written.0);
    let idle = !st.commit.busy() && st.setting_up.is_none();
    match &st.state {
        None => {}
        Some(State::NoGit) => {
            ui.label(tr("Git is not installed on this computer, or it does not start"));
            ui.hyperlink_to(tr("Download git"), "https://git-scm.com/downloads");
            st.history.show(&file, None, written, &runner, &session.prj, st.shown, ui);
        }
        // The set-up above.
        Some(State::NoRepository) => _ = st.history.show(&file, None, written, &runner, &session.prj, st.shown, ui),
        Some(State::Asks(question)) => {
            ui.label(tr("Git would run programs that this repository names itself when it reads the changes. The state is shown once you allow them:"));
            if ask(question, false, ui) == Some(true) {
                allowed = Some(question.clone());
            }
        }
        Some(State::Failed(e)) => _ = ui.colored_label(crate::style::error(), e),
        // Without a commit there is no button that hides them.
        Some(State::Found(found)) if st.pictures.open && found.status.commit.is_some() => st.pictures.show(&file, &found.status, &runner, || plugins.report_list(), ui),
        Some(State::Found(found)) if st.history.open => commit_shown = st.history.show(&file, Some(&found.status), written, &runner, &session.prj, st.shown, ui),
        Some(State::Found(found)) => {
            head(found, ui);
            branch_act = branches::part(found, &mut st.branches, idle && !st.sync.busy() && !st.trees.busy(), ui);
            tree_act = trees::part(found, &mut st.trees, idle && !st.sync.busy() && !st.branches.busy(), ui);
            sync_act = sync::part(found, &mut st.sync, session.files_held(), idle && !st.branches.busy() && !st.trees.busy(), ui);
            pull_act = pull_request::part(found, &mut st.pull, st.sync.chosen(), st.at.is_some() && st.job.is_none(), idle && !st.sync.busy() && !st.branches.busy() && !st.trees.busy(), ui);
            ui.separator();
            act = commit::part(found, &mut st.commit, st.at.is_some() && st.job.is_none(), ui);
            ui.separator();
            list(found, &mut st.commit, session, ui, &mut out, &mut compare);
        }
    }
    if let Some(question) = allowed {
        question.allow(&mut st.answers);
        (st.at, st.state) = (None, None);
        ui.ctx().request_repaint();
    }
    if let Some(revisions) = commit_shown {
        st.pictures.show_commit(revisions, &file, &runner, plugins.report_list());
        ui.ctx().request_repaint();
    }
    if let Some(object) = compare {
        st.compare(object);
    }
    if let Some(act) = act {
        st.act(act, session);
        ui.ctx().request_repaint();
    }
    if let Some(act) = sync_act {
        st.sync_act(act, session);
        ui.ctx().request_repaint();
    }
    if let Some(act) = branch_act {
        st.branch_act(act, session);
        ui.ctx().request_repaint();
    }
    if let Some(act) = tree_act {
        st.tree_act(act);
        ui.ctx().request_repaint();
    }
    if let Some(act) = pull_act {
        st.pull_act(act, session);
        ui.ctx().request_repaint();
    }
    out
}

/// The programs of `question` with the answers: a yes, or a no where the question has one (`refusable`).
fn ask(question: &Question, refusable: bool, ui: &mut egui::Ui) -> Option<bool> {
    egui::ScrollArea::both().id_salt("git_programs").max_height(200.0).auto_shrink([false, true]).show(ui, |ui| {
        for item in &question.items {
            ui.add(egui::Label::new(RichText::new(&item.text).monospace()).extend());
        }
    });
    ui.label(tr("They can come from someone else, with a folder that was sent or unpacked, and can do anything you can do. Allow them only when you know them. You are asked again when they change."));
    ui.weak(tr("The answer is kept on this computer only. Programs in your own git settings (git config --global) are used without a question"));
    let mut answer = None;
    ui.horizontal(|ui| {
        if ui.button(tr("Allow these programs")).clicked() {
            answer = Some(true);
        }
        if refusable && ui.button(tr("Cancel")).clicked() {
            answer = Some(false);
        }
    });
    answer
}

/// The set-up of the repository: offered while something of it is missing, its question, and what became of it.
fn set_up_part(st: &mut GitUi, file: &Path, ui: &mut egui::Ui) {
    if let Some(question) = &st.question {
        ui.label(tr("This repository names programs itself that git runs for later steps, such as a commit. Nothing was set up yet:"));
        match ask(question, true, ui) {
            Some(true) => {
                question.allow(&mut st.answers);
                st.start_set_up();
            }
            Some(false) => st.question = None,
            None => {}
        }
        ui.separator();
        return;
    }
    match &st.result {
        Some(Ok(done)) => {
            result(done, ui);
            ui.separator();
        }
        Some(Err(e)) => _ = ui.colored_label(crate::style::error(), e),
        None => {}
    }
    let text = match &st.state {
        Some(State::NoRepository) => tr("The project is in no git repository yet. The set-up makes one in its folder:"),
        Some(State::Found(found)) if !found.set_up => tr("The merge driver and the hooks of OpenECraft are not registered in this repository on this computer:"),
        Some(State::Found(_)) if st.set_up_open => tr("The repository is set up. The set-up can be run again, for example to add the workflow:"),
        _ => return,
    };
    ui.label(text);
    ui.weak(place(file).0.display().to_string());
    ui.checkbox(&mut st.workflow, tr("Write a GitHub workflow that checks the project on every pull request")).on_hover_text(WORKFLOW_FILE);
    let button = ui.add_enabled(st.program.is_some() && st.setting_up.is_none(), egui::Button::new(tr("Set up the repository")));
    if button.on_hover_text(tr("Registers the merge driver, long paths and the hooks post-merge and pre-commit. Nothing is committed, and a hook that is there already is kept")).clicked() {
        st.start_set_up();
    }
    if st.program.is_none() {
        ui.colored_label(crate::style::warning(), tr("The command line openecraft-cli is missing beside this program: git runs it as the merge driver and in the hooks"));
    }
    ui.separator();
}

/// What became of the set-up.
fn result(done: &Done, ui: &mut egui::Ui) {
    ui.colored_label(crate::style::ok(), tr("The repository is set up"));
    for (key, old) in &done.replaced {
        ui.label(tr_fmt!("The setting {} was {} before", key, old));
    }
    for hook in &done.hooks {
        let text = match hook.state {
            HookState::Written | HookState::Kept { calls: true } => continue,
            HookState::Kept { calls: false } => tr_fmt!("The hook {} of the repository was kept. Add this line to it:", hook.name),
            HookState::Outside => tr_fmt!("Git takes the hooks from another folder than its own (core.hooksPath), where nothing is written. Add this line to the hook {} there:", hook.name),
        };
        ui.colored_label(crate::style::warning(), text);
        ui.monospace(&hook.call);
        ui.weak(&hook.file);
    }
    match &done.workflow {
        Some((file, WorkflowState::Written)) => _ = ui.label(tr_fmt!("The workflow was written: {}", file)),
        Some((file, WorkflowState::Kept { same: false })) => _ = ui.label(tr_fmt!("The workflow there differs from the one of this version and was kept: {}", file)),
        Some((_, WorkflowState::Kept { same: true })) | None => {}
    }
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

fn list(found: &Found, commit: &mut commit::CommitUi, session: &Session, ui: &mut egui::Ui, out: &mut GitOut, compare: &mut Option<Option<Object>>) {
    if found.status.files.is_empty() {
        ui.label(tr("Nothing changed since the last commit"));
        return;
    }
    let height = ui.spacing().interact_size.y;
    egui::ScrollArea::both().auto_shrink([false, false]).show_rows(ui, height, found.lines.len(), |ui, rows| {
        for line in &found.lines[rows] {
            let menu = row_menu::begin(ui, line.id());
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
                    if found.others.contains(path) {
                        commit.tick(path, ui);
                    } else {
                        ui.label(path);
                    }
                }
            });
            menu.end(ui);
        }
    });
}

fn object_line(records: &[ObjectChange], session: &Session, ui: &mut egui::Ui, out: &mut GitOut, compare: &mut Option<Option<Object>>) {
    let c = &records[0];
    ui.label(RichText::new(record_title(c.kind)).color(kind_color(record_kind(c.kind))));
    ui.label(RichText::new(tr(c.object)).weak());
    if !has_place(c) {
        ui.label(&c.name);
    } else if ui.link(&c.name).offered(tr("Show")).clicked() {
        out.jump = place_of(&session.prj, c);
        if out.jump.is_none() {
            out.note = Some(tr_fmt!("{} is on no page", c.name));
        }
    }
    let properties: Vec<&str> = records.iter().filter(|c| !c.property.is_empty()).map(|c| openecraft_i18n::translation(&c.property, openecraft_i18n::lang()).unwrap_or(&c.property)).collect();
    if !properties.is_empty() && ui.link(RichText::new(properties.join(", ")).small()).on_hover_text(tr("Show the old and the new values in the Compare pane")).offered(tr("Compare")).clicked() {
        *compare = Some(Some((c.object, c.id, c.name.clone())));
    }
}

#[cfg(test)]
mod tests;
