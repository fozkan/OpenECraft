use super::*;
use openecraft_core::document::Document;
use openecraft_core::model::PageKind;
use openecraft_core::sample::demo_project;
use openecraft_core::store::ProjectFolder;
use openecraft_git::git;
use openecraft_jobs::Work;
use std::sync::{Arc, Mutex};

/// The pane on a demo project folder in a folder of its own, removed at the end.
pub(super) struct Pane {
    top: PathBuf,
    ctx: egui::Context,
    pub(super) s: Session,
    pub(super) st: GitUi,
}

impl Drop for Pane {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.top);
    }
}

/// The middles of the texts `text` drawn in `shape`.
pub(super) fn find(shape: &egui::Shape, text: &str, at: &mut Vec<egui::Pos2>) {
    match shape {
        egui::Shape::Text(t) if t.galley.text() == text => at.push(t.pos + t.galley.rect.center().to_vec2()),
        egui::Shape::Vec(v) => v.iter().for_each(|s| find(s, text, at)),
        _ => {}
    }
}

impl Pane {
    pub(super) fn folder(&self) -> PathBuf {
        self.top.join("plant")
    }

    pub(super) fn new(tag: &str) -> Pane {
        let top = std::env::temp_dir().join(format!("openecraft-git-pane-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&top);
        let mut plant = demo_project();
        plant.info.id = Project::new_with_id().info.id;
        // A document that does not change.
        plant.pages[0].kind = PageKind::Document;
        *plant.pages[0].graphics_mut().document_mut() = Some(Document::new("datasheet.pdf", b"one"));
        ProjectFolder::create(&top.join("plant"), &plant).unwrap();
        let manifest = std::fs::read_dir(top.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
        let loaded = ProjectFolder::open(&manifest).unwrap().load().unwrap();
        let mut s = Session::new(Project::default(), None);
        s.replace(loaded.project, Some(manifest.display().to_string()), None);
        Pane { top, ctx: egui::Context::default(), s, st: GitUi::default() }
    }

    /// Makes the folder a repository with the project in its first commit; false on a computer without git.
    pub(super) fn commit(&self) -> bool {
        if !openecraft_git::installed() {
            // CI always has git: there the test must run.
            assert!(std::env::var_os("CI").is_none(), "git is needed");
            eprintln!("skipped: no git on this computer");
            return false;
        }
        for args in [
            &["init", "-q"][..],
            &["config", "user.name", "Test"],
            &["config", "user.email", "test@example.com"],
            &["config", "commit.gpgsign", "false"],
            &["config", "tag.gpgsign", "false"],
            &["config", "core.hooksPath", "no-hooks"],
            &["config", "core.autocrlf", "false"],
            &["checkout", "-q", "-b", "start"],
            &["add", "-A"],
            &["commit", "-q", "-m", "first"],
        ] {
            self.git(args);
        }
        true
    }

    pub(super) fn git(&self, args: &[&str]) {
        git(&self.top.join("plant"), args, None).unwrap();
    }

    pub(super) fn edit(&mut self, change: impl Fn(&mut Project)) {
        self.s
            .edit_typed(openecraft_core::engine::Origin::Editor, "test", |prj| {
                let mut next = prj.clone();
                change(&mut next);
                Ok(openecraft_core::engine::diff(prj, &next))
            })
            .unwrap();
        self.s.commit(true);
    }

    /// Draws the pane, with a window that has the focus or not; where `text` is.
    pub(super) fn frame(&mut self, events: Vec<egui::Event>, focused: bool, text: &str) -> (GitOut, Vec<egui::Pos2>) {
        let mut input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000., 700.))), events, ..Default::default() };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().focused = Some(focused);
        let mut out = GitOut::default();
        let mut full = self.ctx.clone().run_ui(input, |ui| out = git_pane(&mut self.s, &Plugins::default(), &mut self.st, ui));
        let mut at = Vec::new();
        full.shapes.iter().for_each(|c| find(&c.shape, text, &mut at));
        full.textures_delta.clear();
        (out, at)
    }

    pub(super) fn draw(&mut self) -> GitOut {
        self.frame(Vec::new(), true, "").0
    }

    pub(super) fn shows(&mut self, text: &str) -> bool {
        for _ in 0..3 {
            self.frame(Vec::new(), true, text);
        }
        !self.frame(Vec::new(), true, text).1.is_empty()
    }

    /// Clicks the first text `text` of the pane; what the pane asks for then or in the next frame.
    pub(super) fn click(&mut self, text: &str) -> GitOut {
        assert!(self.shows(text), "{text} is in the pane");
        let pos = self.frame(Vec::new(), true, text).1[0];
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![egui::Event::PointerMoved(pos), button(true)], true, text);
        let out = self.frame(vec![button(false)], true, text).0;
        if out.jump.is_some() || out.note.is_some() {
            return out;
        }
        self.frame(Vec::new(), true, text).0
    }

    pub(super) fn lines(&self) -> &[Line] {
        match &self.st.state {
            Some(State::Found(found)) => &found.lines,
            _ => panic!("no state"),
        }
    }
}

#[test]
fn an_edit_shows_up_as_its_object() {
    let mut p = Pane::new("edit");
    if !p.commit() {
        return;
    }
    assert!(p.shows("Branch start") && p.shows("Nothing changed since the last commit"));
    let (page, id) = (1, p.s.prj.pages[1].symbols[0].id);
    let tag = p.s.prj.pages[2].symbols.iter().find(|s| !s.tag.is_empty()).unwrap().tag.to_string();
    p.edit(|prj| {
        prj.pages[page].symbols[0].pos.x += 10.0;
        prj.devices.entry(tag.clone()).or_default().description = "Edited".into();
    });
    // The edit is folded before the pane reads: no Save is needed.
    p.click("Refresh");
    assert!(p.shows("Position"));
    let objects: Vec<(&str, Option<u64>)> = p.lines().iter().filter_map(|l| if let Line::Object(c) = l { Some((c[0].object, c[0].id)) } else { None }).collect();
    assert_eq!(objects, [("Symbol", Some(id)), ("Device", p.s.prj.device_id(&tag))]);
    let Line::Heading(heading) = &p.lines()[0] else { panic!("the page first") };
    assert_eq!(*heading, page_name(&p.s.prj.pages[page]));
    let Line::Object(symbol) = &p.lines()[1] else { panic!("the symbol") };
    let symbol = symbol[0].clone();

    assert_eq!(p.click(&symbol.name).jump, Some((page, id)));
    assert_eq!(p.click(&tag).jump, device_place(&p.s.prj, &tag));

    // The old and the new position: the project of the commit differs in nothing but the edit.
    let compare = p.click("Position").compare.expect("a comparison");
    assert_eq!(compare.object, Some(("Symbol", Some(id), symbol.name.clone())));
    let found = changes(&compare.project, &p.s.prj);
    assert_eq!(found.iter().map(|c| c.object).collect::<Vec<_>>(), ["Symbol", "Device"], "{found:?}");
    assert_eq!((&found[0].old, &found[0].new), (&symbol.old, &symbol.new));

    // An object that is gone has no place to go to.
    p.edit(|prj| _ = prj.pages[page].symbols.remove(0));
    p.click("Refresh");
    assert!(p.shows("removed"));
    assert!(p.lines().iter().any(|l| matches!(l, Line::Object(c) if c[0].id == Some(id) && !has_place(&c[0]))));
}

#[test]
fn a_folder_without_a_repository_offers_the_set_up() {
    let mut p = Pane::new("none");
    if !openecraft_git::installed() {
        assert!(p.shows("Download git"));
        return;
    }
    let button = "Set up the repository";
    // Without the command line there is nothing git could run.
    p.click(button);
    assert!(!p.top.join("plant").join(".git").exists());
    p.st.program = Some(Program::named("/opt/openecraft-cli"));
    p.click("Write a GitHub workflow that checks the project on every pull request");
    p.click(button);
    assert!(p.shows("The repository is set up") && p.shows("The project is in no commit yet"));
    assert!(!p.lines().iter().any(|l| matches!(l, Line::Object(_))), "{:?}", p.lines());
    assert!(p.top.join("plant").join(".git").is_dir() && p.top.join("plant").join(WORKFLOW_FILE).is_file());
}

#[test]
fn a_planted_hook_is_asked_about_before_the_set_up() {
    let mut p = Pane::new("planted");
    if !p.commit() {
        return;
    }
    let folder = p.top.join("plant");
    let hooks = folder.join(".git").join("hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let theirs = "#!/bin/sh\necho ran > ran\n";
    std::fs::write(hooks.join("pre-commit"), theirs).unwrap();
    p.git(&["config", "core.hooksPath", &hooks.display().to_string()]);
    p.st.program = Some(Program::named("/opt/openecraft-cli"));
    let config = || std::fs::read_to_string(folder.join(".git/config")).unwrap();
    let before = config();
    // Reading the state runs none, so it is shown; the set-up asks.
    assert!(p.shows("Branch start"));
    p.click("Set up the repository");
    assert!(p.shows("Allow these programs") && config() == before && !hooks.join("post-merge").exists());
    p.click("Cancel");
    assert!(!p.shows("Allow these programs") && config() == before && p.st.answers.is_empty());
    p.click("Set up the repository");
    p.click("Allow these programs");
    assert!(p.shows("The repository is set up") && config().contains("merge_project_file"));
    assert!(hooks.join("post-merge").is_file() && std::fs::read_to_string(hooks.join("pre-commit")).unwrap() == theirs);
    // What to add to the hook that was kept.
    assert!(p.shows("The hook pre-commit of the repository was kept. Add this line to it:"));
    assert!(!folder.join("ran").exists());
    // The answer holds, until the hook is another one.
    p.click("Set up the repository");
    assert!(!p.shows("Allow these programs"));
    std::fs::write(hooks.join("pre-commit"), "#!/bin/sh\necho other\n").unwrap();
    p.click("Set up the repository");
    assert!(p.shows("Allow these programs"));
}

#[test]
fn a_project_without_a_folder_has_no_state() {
    let mut p = Pane::new("file");
    p.s = Session::new(demo_project(), Some("demo.oec".into()));
    assert!(p.shows("Git needs a project saved as a project folder or split project"));
    assert!(p.st.job.is_none() && p.st.state.is_none());
}

#[test]
fn a_filter_the_repository_names_is_run_after_a_yes_only() {
    let mut p = Pane::new("filter");
    if !p.commit() {
        return;
    }
    p.git(&["config", "filter.planted.clean", "echo ran > ran; cat"]);
    std::fs::write(p.top.join("plant").join(".git/info/attributes"), "* filter=planted\n").unwrap();
    // Written again as it was: git compares the content, through the filter.
    let manifest = p.s.file_name.clone().unwrap();
    let content = std::fs::read(&manifest).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&manifest, content).unwrap();
    assert!(p.shows("filter.planted.clean = echo ran > ran; cat") && !p.shows("Branch start"));
    assert!(!p.top.join("plant").join("ran").exists());
    // A yes reads the state, and git runs the filter: the test would have seen it.
    p.click("Allow these programs");
    assert!(p.shows("Branch start") && p.top.join("plant").join("ran").exists());
    // Another program under the name is asked about.
    p.git(&["config", "filter.planted.clean", "echo other > other; cat"]);
    p.click("Refresh");
    assert!(p.shows("Allow these programs") && !p.top.join("plant").join("other").exists());
}

#[test]
fn the_state_is_read_after_a_fold_and_when_the_window_gets_the_focus() {
    let mut p = Pane::new("when");
    let queue: Arc<Mutex<Vec<Work>>> = Arc::default();
    let q = queue.clone();
    p.st.runner = Some(Runner::new(move |w| q.lock().unwrap().push(w), || {}));
    let read = |p: &mut Pane, focused: bool| {
        p.frame(Vec::new(), focused, "");
        let work = queue.lock().unwrap().pop();
        let started = work.is_some();
        work.into_iter().for_each(|w| w());
        p.frame(Vec::new(), focused, "");
        assert!(queue.lock().unwrap().is_empty() && p.st.job.is_none());
        started
    };
    assert!(read(&mut p, true), "the first time");
    assert!(!read(&mut p, true), "nothing happened");
    p.edit(|prj| prj.pages[1].description = "Edited".into());
    assert!(!read(&mut p, true), "the files have no edit yet");
    p.s.fold_now();
    assert!(read(&mut p, true), "the folder was written");
    assert!(!read(&mut p, false), "another program is in front");
    assert!(read(&mut p, true), "and the editor again");
    // Not drawn for a while: the pane was hidden.
    p.ctx.clone().run_ui(egui::RawInput::default(), |_| {}).drop_without_applying_deltas();
    assert!(read(&mut p, true), "shown again");
}

#[test]
fn an_error_of_a_folder_written_meanwhile_is_read_again() {
    let mut p = Pane::new("stale");
    let queue: Arc<Mutex<Vec<Work>>> = Arc::default();
    let q = queue.clone();
    p.st.runner = Some(Runner::new(move |w| q.lock().unwrap().push(w), || {}));
    p.frame(Vec::new(), true, "");
    queue.lock().unwrap().clear();
    // Stands in for a reading that met half of a save.
    p.st.job = Some(Runner::inline().start("", |_: &openecraft_jobs::Ctx| State::Failed("half".into())));
    p.edit(|prj| prj.pages[1].description = "Edited".into());
    p.s.fold_now();
    p.frame(Vec::new(), true, "");
    assert!(p.st.state.is_none() && p.st.job.is_some());
    assert_eq!(queue.lock().unwrap().len(), 1);
}

/// The folder is hosted by another window: its fold is asked for, and one of its own is noticed.
#[test]
fn a_session_that_follows_a_host_lists_what_the_host_wrote() {
    let mut p = Pane::new("guest");
    if !p.commit() {
        return;
    }
    let manifest = p.s.file_name.clone().unwrap();
    let hour = std::time::Duration::from_secs(3600);
    p.s.set_fold_times(crate::session::FoldTimes { idle: hour, longest: hour });
    let mut guest = Session::new(Project::default(), None);
    guest.replace(ProjectFolder::open(Path::new(&manifest)).unwrap().load().unwrap().project, Some(manifest), None);
    let mut host = std::mem::replace(&mut p.s, guest);
    assert!(p.s.follows_host());
    p.st.runner = Some(Runner::new(|work| _ = std::thread::spawn(work), || {}));
    let until = |p: &mut Pane, host: &mut Session, what: &str, done: &dyn Fn(&Pane) -> bool| {
        let start = std::time::Instant::now();
        while p.st.job.is_some() || p.st.state.is_none() || p.s.dirty() || !done(p) {
            assert!(start.elapsed() < std::time::Duration::from_secs(400), "waited in vain: {what}");
            host.serve_clients(true);
            p.s.serve_clients(true);
            p.frame(Vec::new(), true, "");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    let listed = |p: &Pane, id: u64| p.lines().iter().any(|l| matches!(l, Line::Object(c) if c[0].id == Some(id)));
    let note = "Changes that are not written to the project folder yet are not listed";
    until(&mut p, &mut host, "nothing changed", &|p| p.lines().is_empty() && !p.st.written.1);
    assert!(!p.shows(note));

    // Confirmed by the host, which has not folded it.
    let (first, second) = (p.s.prj.pages[1].id, p.s.prj.pages[2].id);
    p.edit(|prj| prj.pages[1].description = "Edited".into());
    until(&mut p, &mut host, "the note", &|p| p.st.written.1);
    assert!(p.shows(note) && !listed(&p, first));
    // As the click on Refresh.
    p.st.at = None;
    until(&mut p, &mut host, "the edit", &|p| listed(p, first) && !p.st.written.1);

    p.edit(|prj| prj.pages[2].description = "Edited".into());
    until(&mut p, &mut host, "the note again", &|p| p.st.written.1);
    host.fold_now();
    until(&mut p, &mut host, "the fold of the host", &|p| listed(p, second));
}

/// Each command of the editor shows its part, also when the history or the page pictures are open.
#[test]
fn the_commands_close_the_history_and_the_pictures() {
    let mut p = Pane::new("commands");
    if !p.commit() {
        return;
    }
    p.edit(|prj| prj.pages[1].description = "Edited".into());
    for show in [GitUi::show_commit, GitUi::show_sync, GitUi::show_branches, GitUi::show_pull_request] {
        p.click("History");
        assert!(p.st.history.open && !p.shows("Commit"));
        show(&mut p.st);
        assert!(!p.st.history.open && p.shows("Commit"));
        p.st.pictures.open = true;
        assert!(!p.shows("Commit"));
        show(&mut p.st);
        assert!(p.shows("Commit"));
    }
}

/// A repository read without git: nothing is in it but what a test adds.
pub(super) fn nothing_found() -> Found {
    Found { entry: "plant.oecproj".into(), status: Status::default(), in_commit: false, others: BTreeSet::new(), set_up: false, notes: Vec::new(), error: None, lines: Vec::new(), remotes: Remotes::default(), branches: Vec::new(), trees: Vec::new(), take_back: false, conflicts: None }
}

#[test]
fn the_menu_of_a_changed_object_shows_and_compares_that_object() {
    use crate::test_steps::{choose, row_menu};
    let session = Session::new(demo_project(), None);
    let line = |page: usize, name: &str| {
        let id = Some(session.prj.pages[page].id);
        Line::Object(vec![ObjectChange { kind: Kind::Changed, object: "Page", id, old_id: None, name: name.into(), page: None, property: "description".into(), old: "a".into(), new: "b".into() }])
    };
    let mut found = nothing_found();
    found.status.files.insert("pages/1.json".into(), FileChange::Changed);
    found.lines = vec![Line::Heading("Pages".into()), line(0, "First"), line(1, "Second")];
    let (mut commit, ctx) = (commit::CommitUi::default(), egui::Context::default());
    let mut pane = |ui: &mut egui::Ui| {
        let (mut out, mut compare) = (GitOut::default(), None);
        list(&found, &mut commit, &session, ui, &mut out, &mut compare);
        (out.jump, compare.flatten())
    };
    let menu = row_menu(&ctx, "Second", 0, &mut pane);
    assert!(["Show", "Compare"].iter().all(|e| menu.iter().any(|t| t == e)), "{menu:?}");
    assert_eq!(choose(&ctx, "Show", &mut pane).into_iter().filter_map(|(jump, _)| jump).collect::<Vec<_>>(), [(1, 0)]);
    row_menu(&ctx, "First", 0, &mut pane);
    let compared: Vec<Object> = choose(&ctx, "Compare", &mut pane).into_iter().filter_map(|(_, compare)| compare).collect();
    assert_eq!(compared, [("Page", Some(session.prj.pages[0].id), "First".to_string())]);
}
