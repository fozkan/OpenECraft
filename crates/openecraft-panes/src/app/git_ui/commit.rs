//! The commit of the Git pane: a message proposed from the changes, the files ticked beside the project, the questions
//! before it and what became of it. `openecraft_git::commit` makes it, in a job beside the window.

use super::sync::SyncUi;
use super::{ask, place, Found, GitOut, GitUi, Line, Session, State};
use crate::app::compare_ui::record_title;
use egui::RichText;
use openecraft_core::compare::changes::ObjectChange;
use openecraft_core::fsys::Native;
use openecraft_core::store::local::fold_before_commit;
use openecraft_git::commit::{commit, refusal, Committed, Done, Order};
use openecraft_git::foreign::Question;
use openecraft_git::setup::WORKFLOW_FILE;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_jobs::{Handle, Outcome};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long the program that hosts the folder may take to take the last edits.
const HOST_TAKES: Duration = Duration::from_secs(10);

/// The length of a first line git shows whole in its lists.
const SUBJECT: usize = 72;

/// The objects a proposed message lists.
const LISTED: usize = 30;

#[derive(Default)]
pub(super) struct CommitUi {
    message: String,
    /// The message is the user's: no proposal takes its place.
    edited: bool,
    /// The field of the message gets the focus.
    pub(super) focus: bool,
    /// The files beside the project whose tick the user changed.
    ticks: BTreeMap<String, bool>,
    /// A commit asked for while the host of the folder lacks an edit, and since when.
    waits: Option<Instant>,
    running: Option<Running>,
    /// The programs to ask about before the commit.
    question: Option<Question>,
    /// Git knows no author: the name and the email to write.
    author: Option<(String, String)>,
    result: Option<Result<Done, String>>,
}

struct Running {
    job: Handle<Result<Committed, String>>,
    /// Stops git. Not the cancel of the job: whether a commit was made all the same is told.
    stop: Arc<AtomicBool>,
}

/// What the user asked for.
pub(super) enum Act {
    Commit,
    Allow,
    Cancel,
}

impl CommitUi {
    pub(super) fn busy(&self) -> bool {
        self.running.is_some() || self.waits.is_some()
    }

    /// Proposes the message for what was read, unless the user wrote one.
    pub(super) fn propose(&mut self, found: &Found, file: &Path) {
        if !self.edited && !self.busy() {
            self.message = proposal(found, &name(file));
        }
    }

    /// Whether the file goes into the commit. Those a project folder needs in git do from the start.
    fn is_ticked(&self, path: &str) -> bool {
        let needed = || matches!(path.trim_start_matches("../"), ".gitattributes" | ".gitignore" | WORKFLOW_FILE);
        self.ticks.get(path).copied().unwrap_or_else(needed)
    }

    /// Another project is opened: what waits for an edit of this one ends, a commit that runs goes on.
    pub(super) fn leave(&mut self, file: &Path, out: &mut GitOut) {
        if self.waits.take().is_some() {
            self.result = Some(Err(not_written()));
            out.error = Some(not_committed(file));
        }
    }

    fn cancel(&mut self) {
        self.waits = None;
        self.question = None;
        if let Some(running) = &self.running {
            running.stop.store(true, Ordering::Release);
        }
    }

    /// Takes what became of a commit; whether one ended.
    fn finish(&mut self) -> bool {
        let Some(outcome) = self.running.as_ref().and_then(|running| running.job.take()) else { return false };
        self.running = None;
        match outcome {
            Outcome::Done(Ok(Committed::Asks(question))) => self.question = Some(question),
            Outcome::Done(Ok(Committed::NoAuthor)) => self.author = Some(Default::default()),
            Outcome::Done(Ok(Committed::Done(done))) => *self = CommitUi { result: Some(Ok(done)), ..Default::default() },
            // The message and the ticks stay for the next try.
            Outcome::Done(Err(e)) | Outcome::Failed(e) => self.result = Some(Err(e)),
            Outcome::Cancelled => {}
        }
        true
    }

    /// The tick of a file beside the project.
    pub(super) fn tick(&mut self, path: &str, ui: &mut egui::Ui) {
        let mut on = self.is_ticked(path);
        let tick = ui.add_enabled(!self.busy(), egui::Checkbox::new(&mut on, path));
        if tick.on_hover_text(tr("Not a file of the project: it goes into the commit with a tick only")).changed() {
            self.ticks.insert(path.to_string(), on);
        }
    }
}

/// A message for the changes: a first line, and a line for each object below its page.
fn proposal(found: &Found, project: &str) -> String {
    if !has_own(found) {
        return String::new();
    }
    if !found.in_commit && found.error.is_none() {
        return tr_fmt!("Add the project {}", project);
    }
    let (mut objects, mut headings, mut heading) = (Vec::new(), Vec::new(), "");
    for line in &found.lines {
        match line {
            Line::Heading(text) => heading = text,
            Line::Object(records) => {
                if headings.last() != Some(&heading) {
                    headings.push(heading);
                }
                objects.push((heading, object_text(records)));
            }
            Line::File(..) => {}
        }
    }
    let n = objects.len();
    let subject = match (&objects[..], &headings[..]) {
        ([], _) => return tr("Change the project").to_string(),
        ([(_, only)], _) => return only.clone(),
        (_, [one]) => tr_fmt!("{}: {} objects changed", one, n),
        _ => tr_fmt!("{} objects changed: {}", n, headings.join(", ")),
    };
    let mut lines = vec![if subject.chars().count() > SUBJECT { tr_fmt!("{} objects changed", n) } else { subject }];
    let mut last = None;
    for (heading, text) in objects.iter().take(LISTED) {
        if last != Some(heading) {
            lines.extend([String::new(), heading.to_string()]);
            last = Some(heading);
        }
        lines.push(format!("- {text}"));
    }
    if n > LISTED {
        lines.extend([String::new(), tr_fmt!("and {} more objects", n - LISTED)]);
    }
    lines.join("\n")
}

fn object_text(records: &[ObjectChange]) -> String {
    let c = &records[0];
    let properties: Vec<&str> = records.iter().filter(|c| !c.property.is_empty()).map(|c| openecraft_i18n::translation(&c.property, openecraft_i18n::lang()).unwrap_or(&c.property)).collect();
    let what = if properties.is_empty() { String::new() } else { format!(" ({})", properties.join(", ")) };
    format!("{} {}: {}{what}", tr(c.object), c.name, record_title(c.kind))
}

/// Whether a file of the project changed.
fn has_own(found: &Found) -> bool {
    found.status.files.keys().any(|path| !path.ends_with('/') && !found.others.contains(path))
}

fn name(file: &Path) -> String {
    file.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// Told in the window of another project; the reason is kept in the pane of this one.
fn not_committed(file: &Path) -> String {
    tr_fmt!("Nothing was committed in {}: open the project to see why", name(file))
}

fn not_written() -> String {
    tr("The last changes are not in the files of the project: save it, then commit").to_string()
}

impl GitUi {
    /// Shows the commit with the focus in its message.
    pub fn show_commit(&mut self) {
        self.commit.focus = true;
        // The page pictures take the place of the commit.
        self.pictures.open = false;
    }

    /// Does what the user asked for in the part of the commit.
    pub(super) fn act(&mut self, act: Act, session: &mut Session) {
        match act {
            Act::Cancel => {
                self.commit.cancel();
                return;
            }
            Act::Allow => {
                if let Some(question) = &self.commit.question {
                    question.allow(&mut self.answers);
                }
            }
            Act::Commit => {}
        }
        (self.commit.question, self.commit.result) = (None, None);
        // A job rewrites the files a commit would take.
        if session.files_held() {
            self.commit.result = Some(Err(session.held_text().into()));
            return;
        }
        // The edits of the last seconds are to be in the files first; the program that hosts the folder writes them.
        if session.follows_host() {
            self.commit.waits = Some(Instant::now());
            return;
        }
        session.fold_committed();
        if session.written().1 {
            self.commit.result = Some(Err(not_written()));
        } else {
            self.start_commit(false);
        }
    }

    fn start_commit(&mut self, ask_host: bool) {
        let (Some(file), Some(State::Found(found))) = (&self.of, &self.state) else { return };
        let ((dir, entry), program, answers) = (place(file), self.program.clone(), self.answers.clone());
        let others: Vec<String> = found.others.iter().filter(|path| self.commit.is_ticked(path)).cloned().collect();
        let (message, author, stop) = (self.commit.message.clone(), self.commit.author.clone(), Arc::new(AtomicBool::new(false)));
        let stopped = stop.clone();
        let job = self.runner().start(tr("Committing"), move |_: &openecraft_jobs::Ctx| {
            if ask_host {
                fold_before_commit(&Native, &dir)?;
            }
            let author = author.as_ref().map(|(name, email)| (name.trim(), email.trim()));
            let order = Order { dir: &dir, entry: &entry, program: program.as_ref(), answers: &answers, message: &message, others: &others, author };
            commit(&order, &|| stopped.load(Ordering::Acquire))
        });
        self.commit.running = Some(Running { job, stop });
    }

    /// Starts a commit that waited for the host of the folder, and takes what became of one.
    pub(super) fn follow_commit(&mut self, session: &Session, ui: &egui::Ui) {
        if let Some(since) = self.commit.waits {
            if !session.dirty() {
                self.commit.waits = None;
                self.start_commit(true);
            } else if since.elapsed() > HOST_TAKES {
                self.commit.waits = None;
                self.commit.result = Some(Err(not_written()));
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            }
        }
        if self.commit.finish() {
            // Read again, also after an error, which can come after the settings were written.
            self.at = None;
            ui.ctx().request_repaint();
        }
    }
}

/// The commits of projects that were open before: each that runs with its cancel, and word of one that failed.
pub(super) fn elsewhere(left: &mut BTreeMap<PathBuf, (CommitUi, SyncUi)>, ui: &mut egui::Ui, out: &mut GitOut) {
    for (file, (commit, _)) in left {
        if commit.finish() && !matches!(commit.result, Some(Ok(_))) {
            out.error = Some(not_committed(file));
        }
        if commit.running.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr_fmt!("The commit of {} is still running", name(file)));
                if ui.button(tr("Cancel")).clicked() {
                    commit.cancel();
                }
            });
        }
    }
}

/// The part of the pane: what became of the last commit, and the next one.
pub(super) fn part(found: &Found, st: &mut CommitUi, ui: &mut egui::Ui) -> Option<Act> {
    let focus = std::mem::take(&mut st.focus);
    match &st.result {
        Some(Ok(done)) => {
            ui.colored_label(crate::style::ok(), tr_fmt!("Committed as {}", done.commit));
            if let Some(note) = &done.note {
                said(note, ui);
            }
        }
        Some(Err(e)) => {
            ui.colored_label(crate::style::error(), tr("Nothing was committed"));
            said(e, ui);
        }
        None => {}
    }
    if found.status.files.is_empty() && !st.busy() {
        return None;
    }
    if let Some(question) = &st.question {
        ui.label(tr("This repository names programs itself that git can run for a commit. Nothing was committed yet:"));
        return match ask(question, true, ui)? {
            true => Some(Act::Allow),
            false => Some(Act::Cancel),
        };
    }
    if st.busy() {
        ui.label(tr("Committing"));
        ui.weak(tr("A hook of the repository or a signature can take its time or wait for you in a window of its own"));
        return ui.button(tr("Cancel")).clicked().then_some(Act::Cancel);
    }
    if let Some(why) = refusal(&found.status) {
        ui.colored_label(crate::style::warning(), why);
        return None;
    }
    egui::ScrollArea::vertical().id_salt("git_message").max_height(140.0).show(ui, |ui| {
        let field = ui.add(egui::TextEdit::multiline(&mut st.message).hint_text(tr("What was changed, and why")).desired_rows(3).desired_width(f32::INFINITY));
        if field.changed() {
            st.edited = !st.message.trim().is_empty();
        }
        if focus {
            field.request_focus();
        }
    });
    if let Some((name, email)) = &mut st.author {
        ui.label(tr("Git does not know who you are. Every commit names its author, also to others who get it. This is kept in the settings of this repository:"));
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(name).hint_text(tr("Name")).desired_width(160.0));
            ui.add(egui::TextEdit::singleline(email).hint_text(tr("Email")).desired_width(200.0));
        });
    }
    let ticked = found.others.iter().filter(|path| st.is_ticked(path)).count();
    let known = st.author.as_ref().is_none_or(|(name, email)| !name.trim().is_empty() && !email.trim().is_empty());
    let ready = known && !st.message.trim().is_empty() && (has_own(found) || ticked > 0);
    let mut act = None;
    ui.horizontal(|ui| {
        let button = ui.add_enabled(ready, egui::Button::new(tr("Commit")));
        if button.on_hover_text(tr("Commits the changes of the project and the ticked files on this computer. The files are checked first, and nothing is sent")).clicked() {
            act = Some(Act::Commit);
        }
        ui.weak(tr_fmt!("Other files: {} of {} ticked", ticked, found.others.len()));
    });
    act
}

/// What git or a hook said, on the lines it wrote.
pub(super) fn said(text: &str, ui: &mut egui::Ui) {
    egui::ScrollArea::vertical().id_salt("git_said").max_height(160.0).show(ui, |ui| ui.label(RichText::new(text).monospace()));
}

#[cfg(test)]
mod tests;
