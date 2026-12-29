use super::*;
use crate::app::git_ui::tests::Pane;
use openecraft_jobs::Work;
use std::sync::{Arc, Mutex};

impl Pane {
    /// Everything of the editor in the files and in a commit with this title.
    fn commit_as(&mut self, title: &str) {
        self.s.fold_now();
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", title]);
    }

    /// The titles of the commits the lines are listed under, `-` for none.
    fn headings(&self) -> Vec<String> {
        let h = &self.st.history;
        let origins = h.rows.iter().filter_map(|row| if let Row::Origin(at) = row { h.origins[*at].as_ref() } else { None });
        origins.map(|origin| if let Origin::Commit(commit) = origin { commit.title.clone() } else { "-".into() }).collect()
    }

    /// The text of the link of the first commit.
    fn link(&self) -> String {
        let commit = self.st.history.origins.iter().flatten().find_map(|o| if let Origin::Commit(c) = o { Some(c) } else { None }).unwrap();
        format!("{}  {}  {}", commit.id, commit.day, commit.title)
    }

    fn move_symbol(&mut self, page: usize) {
        self.edit(|prj| prj.pages[page].symbols[0].pos.x += 10.0);
    }
}

#[test]
fn the_history_of_a_page_leads_to_the_pictures_of_a_commit() {
    let mut p = Pane::new("history");
    if !p.commit() {
        return;
    }
    p.st.shown = (1, None);
    p.move_symbol(1);
    p.commit_as("moved once");
    p.move_symbol(2);
    p.commit_as("another page");
    p.move_symbol(1);
    p.commit_as("moved again");
    p.move_symbol(1);
    p.click("Refresh");
    p.click("History");
    let name = page_name(&p.s.prj.pages[1]);
    assert!(p.shows(&name) && p.shows("In no commit yet") && p.shows("Changes in the history: 3") && p.shows("Position"));
    assert_eq!(p.headings(), ["-", "moved again", "moved once"]);

    let link = p.link();
    p.click(&link);
    assert!(p.shows("Before") && p.shows(&name) && p.shows("Pages that look different, are new or were removed: 1"));
    // Back from the pictures.
    p.click("Page pictures");
    assert_eq!(p.headings(), ["-", "moved again", "moved once"]);
    // The button of the history leads back too, to the page it was about, and from pictures opened without one.
    p.st.shown = (2, None);
    p.click(&link);
    p.click("History");
    assert!(!p.shows("Before") && p.shows("Changes in the history: 3"));
    assert_eq!(p.headings(), ["-", "moved again", "moved once"]);
    p.click("History");
    p.click("Page pictures");
    p.click("History");
    assert!(!p.shows("Before") && p.shows("Changes in the history: 1"));
    p.st.shown = (1, None);
    p.click("Take the selection");
    // A commit made since is found.
    p.commit_as("at last");
    p.click("Refresh");
    assert!(!p.shows("In no commit yet"));
    assert_eq!(p.headings(), ["at last", "moved again", "moved once"]);
    p.click("History");
    assert!(p.shows("Branch start") && p.st.history.about.is_none());
}

/// Its functions on two pages and its rename; a page deleted since is chosen from the list.
#[test]
fn a_renamed_device_and_a_deleted_page_keep_their_history() {
    let mut p = Pane::new("history-device");
    if !p.commit() {
        return;
    }
    let (page, symbol) = (1, p.s.prj.pages[1].symbols.iter().find(|s| p.s.prj.device_id(&s.tag).is_some()).unwrap().clone());
    let id = p.s.prj.device_id(&symbol.tag).unwrap();
    p.edit(|prj| {
        let mut other = symbol.clone();
        other.id = prj.new_id();
        prj.pages[2].symbols.push(other);
    });
    p.commit_as("second function");
    let copy = p.s.prj.pages[2].symbols.last().unwrap().id;
    p.edit(|prj| openecraft_core::ops::rename_device(prj, &symbol.tag, "-K987"));
    assert_eq!(p.s.prj.device_id("-K987"), Some(id));
    p.commit_as("renamed");
    p.edit(|prj| prj.pages.iter_mut().filter(|page| page.symbols.iter().any(|s| s.id == copy)).for_each(|page| page.symbols.iter_mut().filter(|s| s.id == copy).for_each(|s| s.pos.x += 10.0)));
    p.commit_as("moved the copy");
    p.st.shown = (page, Some(symbol.id));
    p.click("History");
    assert!(p.shows("-K987") && p.shows("Device tag"));
    assert_eq!(p.headings(), ["moved the copy", "renamed", "second function"]);

    let (gone, name) = (p.s.prj.pages[2].id, page_name(&p.s.prj.pages[2]));
    p.edit(|prj| _ = prj.pages.remove(2));
    p.commit_as("page deleted");
    p.click("Refresh");
    assert!(p.shows("Changes in the history: 4"));
    let found = choices(&p.s.prj, p.st.history.about.as_ref(), &name);
    assert_eq!(found, [(Subject::Page(gone), name.clone(), true)]);
    p.st.history.choose(Subject::Page(gone));
    p.st.history.search = name.clone();
    assert!(p.shows(&name) && p.shows("removed"));
    assert_eq!(p.headings()[0], "page deleted");
    p.click("Take the selection");
    assert!(p.shows("-K987"));
}

/// The first commit of a repository has none before it: all of its pages are new.
#[test]
fn the_first_commit_shows_every_page_as_new() {
    let mut p = Pane::new("history-first");
    p.move_symbol(1);
    p.s.fold_now();
    p.st.shown = (1, None);
    if !p.commit() {
        return;
    }
    p.click("History");
    assert_eq!(p.headings(), ["first"]);
    let link = p.link();
    p.click(&link);
    assert!(p.shows("There is no commit before this one"));
    assert!(p.shows(&format!("Pages that look different, are new or were removed: {}", p.s.prj.pages.len())));
}

#[test]
fn a_project_in_no_repository_has_its_history_without_commits() {
    let mut p = Pane::new("history-none");
    if !openecraft_git::installed() {
        return;
    }
    p.move_symbol(1);
    p.s.fold_now();
    p.st.shown = (1, None);
    p.click("History");
    assert!(p.shows("The project is in no git repository: the changes are listed without commits") && p.shows("Position"));
    assert_eq!(p.st.history.rows, [Row::Line(0)]);
    p.st.history.choose(Subject::Page(p.s.prj.pages[0].id));
    assert!(p.shows("The history has no change of it"));
}

#[test]
fn no_history_before_the_programs_of_the_repository_are_allowed() {
    let mut p = Pane::new("history-asks");
    if !p.commit() {
        return;
    }
    p.move_symbol(1);
    p.commit_as("an edit");
    p.st.shown = (1, None);
    p.git(&["config", "filter.planted.clean", "echo ran > ran; cat"]);
    p.draw();
    p.st.history.open = true;
    assert!(p.shows("Allow these programs") && !p.shows("History") && p.st.history.read_for.is_none());
    p.click("Allow these programs");
    p.click("Take the selection");
    assert_eq!(p.headings(), ["an edit"]);
}

/// The lines are there before their commits; a newer choice ends the older job, and *Cancel* leaves the lines.
#[test]
fn the_history_comes_in_parts_and_is_cancelled() {
    let mut p = Pane::new("history-parts");
    if !p.commit() {
        return;
    }
    p.move_symbol(1);
    p.commit_as("an edit");
    p.st.shown = (1, None);
    assert!(p.shows("Branch start"));
    let queue: Arc<Mutex<Vec<Work>>> = Arc::default();
    let q = queue.clone();
    let runner = Runner::new(move |work| q.lock().unwrap().push(work), || {});
    let (file, prj) = (std::path::PathBuf::from(p.s.file_name.clone().unwrap()), p.s.prj.clone());
    let status = Status { commit: Some("a".into()), ..Default::default() };
    let mut h = HistoryUi::default();
    let follow = |h: &mut HistoryUi| h.follow(&file, Some(&status), None, &runner, &prj);
    h.choose(Subject::Page(prj.pages[2].id));
    follow(&mut h);
    h.choose(Subject::Page(prj.pages[1].id));
    follow(&mut h);
    // The newer one ends first.
    let work: Vec<Work> = queue.lock().unwrap().drain(..).collect();
    work.into_iter().rev().for_each(|work| work());
    follow(&mut h);
    assert!(h.job.is_none() && h.origins.len() == 1 && matches!(h.origins[0], Some(Origin::Commit(_))));
    // Nothing is read again while nothing changed.
    follow(&mut h);
    assert!(queue.lock().unwrap().is_empty());
    // A merge under way brings lines without another commit checked out.
    let merging = Status { under_way: Some(UnderWay::Merge), ..status.clone() };
    h.follow(&file, Some(&merging), None, &runner, &prj);
    assert_eq!(queue.lock().unwrap().drain(..).count(), 1);

    h.choose(Subject::Page(prj.pages[1].id));
    follow(&mut h);
    h.cancel();
    let work = queue.lock().unwrap().remove(0);
    work();
    follow(&mut h);
    assert!(h.about.is_none() && h.job.is_none());
    // Lines without their commits, as a job gives them first.
    assert_eq!(rows(&[None, None], true), [Row::Origin(0), Row::Line(0), Row::Line(1)]);
}

#[test]
fn the_menu_of_a_commit_shows_the_pictures_of_that_commit() {
    use crate::test_steps::{choose, row_menu};
    let commit = |id: &str, before: Option<&str>| Some(Origin::Commit(Arc::new(Commit { id: id.into(), before: before.map(String::from), cut: false, day: "2026-12-01".into(), title: "an edit".into() })));
    let entry = |key: u8| Entry { segment: "1/a".into(), key: [key; 32], time: "2026-12-01T10:00:00Z".into(), author: "Test".into(), command: "test".into(), changes: Vec::new(), more: 0 };
    // Read by hand: without a subject no job starts.
    let mut st = HistoryUi::default();
    (st.open, st.in_git) = (true, true);
    st.about = Some(About { entries: vec![entry(1), entry(2)], ..Default::default() });
    st.origins = vec![commit("c2", Some("c1")), commit("c1", None)];
    st.rows = rows(&st.origins, true);
    let (prj, status, ctx) = (Project::default(), Status::default(), egui::Context::default());
    let mut pane = |ui: &mut egui::Ui| st.show(Path::new("plant.oecproj"), Some(&status), None, &Runner::inline(), &prj, (0, None), ui);
    for (row, revisions) in [("c1  2026-12-01  an edit", ["", "c1"]), ("c2  2026-12-01  an edit", ["c1", "c2"])] {
        assert!(row_menu(&ctx, row, 0, &mut pane).iter().any(|t| t == "Show"));
        assert_eq!(choose(&ctx, "Show", &mut pane).into_iter().flatten().collect::<Vec<_>>(), [revisions.map(String::from)]);
    }
}
