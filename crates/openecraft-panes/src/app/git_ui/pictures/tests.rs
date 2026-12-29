use crate::app::git_ui::tests::Pane;
use super::*;
use openecraft_jobs::Work;
use std::sync::Mutex;

impl Pane {
    /// An edit of page `page`, committed.
    fn commit_edit(&mut self, page: usize) {
        self.edit(|prj| prj.pages[page].symbols[0].pos.x += 10.0);
        self.s.fold_now();
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", "an edit"]);
    }

    fn names(&self) -> Vec<(Kind, String)> {
        match &self.st.pictures.compared {
            Some(Ok(compared)) => compared.rows.iter().map(|row| (row.kind, row.name.clone())).collect(),
            _ => panic!("not compared"),
        }
    }
}

#[test]
fn the_pages_of_two_commits_are_shown_side_by_side() {
    let mut p = Pane::new("pictures");
    if !p.commit() {
        return;
    }
    p.commit_edit(1);
    // Nothing is read for the pictures before they are asked for.
    assert!(p.shows("Page pictures") && p.st.pictures.choices.is_none());
    p.click("Page pictures");
    assert!(p.shows("Before") && p.st.pictures.revisions[1] == "start" && !p.st.pictures.revisions[0].is_empty());
    p.click("Compare");
    let name = page_name(&p.s.prj.pages[1]);
    assert!(p.shows(&name) && p.names().contains(&(Kind::Changed, name.clone())) && p.names().len() < p.s.prj.pages.len(), "{:?}", p.names());
    // The list alone draws no picture.
    assert!(p.st.pictures.pictures.is_none() && p.st.pictures.drawing.is_none());
    p.click(&name);
    let before = format!("Before: {}", p.st.pictures.revisions[0]);
    assert!(p.shows(&before) && p.shows("After: start"));
    let sizes = |p: &Pane| p.st.pictures.pictures.as_ref().unwrap().iter().map(|side| side.as_ref().map(|picture| picture.as_ref().unwrap().resolution()[0])).collect::<Vec<_>>();
    assert_eq!(sizes(&p), [Some(page_image::DEFAULT_WIDTH as usize); 2]);

    // The project is not there before its first commit.
    p.git(&["checkout", "-q", "--orphan", "empty"]);
    p.git(&["rm", "-q", "-r", "--cached", "."]);
    p.git(&["commit", "-q", "--allow-empty", "-m", "nothing"]);
    p.git(&["checkout", "-q", "-f", "start"]);
    p.st.pictures.revisions = ["empty".into(), "start".into()];
    p.click("Compare");
    assert!(p.shows("The project is not in empty"));
    assert!(p.names().len() == p.s.prj.pages.len() && p.names().iter().all(|(kind, _)| *kind == Kind::Added));
    p.click(&name);
    assert!(p.shows("The page is not there") && sizes(&p)[0].is_none());

    // A revision is no option of git.
    p.st.pictures.revisions = ["--all".into(), "start".into()];
    p.click("Compare");
    assert!(p.shows("Not a git revision: --all"));
    // Hidden, the projects are given back.
    p.click("Page pictures");
    assert!(!p.st.pictures.open && p.st.pictures.compared.is_none() && p.shows("Branch start"));
}

#[test]
fn a_newer_page_takes_the_place_of_the_one_being_drawn() {
    let mut p = Pane::new("superseded");
    if !p.commit() {
        return;
    }
    p.edit(|prj| prj.pages[2].symbols[0].pos.x += 10.0);
    p.commit_edit(1);
    p.click("Page pictures");
    p.click("Compare");
    assert!(p.names().len() > 1);
    let queue: Arc<Mutex<Vec<Work>>> = Arc::default();
    let q = queue.clone();
    let runner = Runner::new(move |work| q.lock().unwrap().push(work), || {});
    p.st.pictures.draw(0, &runner, 2048);
    p.st.pictures.draw(1, &runner, 2048);
    let run = |at: usize| queue.lock().unwrap().remove(at)();
    // The newer one ends first, and the older one changes nothing any more.
    run(1);
    assert!(p.shows("Before") && p.st.pictures.pictures.is_some() && p.st.pictures.shown == Some(1));
    run(0);
    assert!(p.shows("Before") && p.st.pictures.pictures.is_some());

    // A comparison that is cancelled, by the button or with the pane, leaves nothing.
    p.st.runner = Some(runner);
    p.click("Compare");
    p.click("Cancel");
    run(0);
    assert!(p.shows("Compare") && p.st.pictures.compared.is_none() && p.st.pictures.comparing.is_none());
}

#[test]
fn no_pictures_before_the_programs_of_the_repository_are_allowed() {
    let mut p = Pane::new("pictures-asks");
    if !p.commit() {
        return;
    }
    p.git(&["config", "filter.planted.clean", "echo ran > ran; cat"]);
    assert!(p.shows("Allow these programs"));
    p.st.pictures.open = true;
    assert!(!p.shows("Page pictures") && !p.shows("Compare"));
    assert!(p.st.pictures.listing.is_none() && p.st.pictures.choices.is_none());
    p.click("Allow these programs");
    assert!(p.shows("Page pictures") && p.shows("Compare") && p.st.pictures.choices.is_some());
}

#[test]
fn a_branch_without_a_commit_shows_the_changes_in_place_of_the_pictures() {
    let mut p = Pane::new("pictures-orphan");
    if !p.commit() {
        return;
    }
    p.click("Page pictures");
    assert!(p.shows("Compare"));
    p.git(&["checkout", "-q", "--orphan", "new"]);
    p.click("Refresh");
    assert!(p.shows("Branch new") && !p.shows("Page pictures") && !p.shows("Compare"));
}

#[test]
fn the_branch_suggested_is_not_the_tag_of_the_same_name() {
    let mut p = Pane::new("pictures-tag");
    if !p.commit() {
        return;
    }
    p.git(&["tag", "start"]);
    p.commit_edit(1);
    p.click("Page pictures");
    assert!(p.shows("Compare") && p.st.pictures.revisions[1] == "heads/start");
    p.click("Compare");
    assert!(p.shows(&page_name(&p.s.prj.pages[1])) && !p.names().is_empty());
}

#[test]
fn the_menu_of_a_page_draws_that_page() {
    use crate::test_steps::{choose, row_menu};
    let row = |page: usize, name: &str| Row { kind: Kind::Changed, name: name.into(), pair: Pair { before: Some(page), after: Some(page) } };
    let empty = || Drawn::new(&Project::default(), |_| Vec::new());
    let compared = Compared { names: ["a".into(), "b".into()], sides: [empty(), empty()], rows: vec![row(0, "First"), row(1, "Second")], missing: None };
    let mut st = Pictures::default();
    (st.open, st.listed, st.compared) = (true, true, Some(Ok(Arc::new(compared))));
    // Its jobs never run.
    let (runner, status, ctx) = (Runner::new(|_: Work| {}, || {}), Status::default(), egui::Context::default());
    let mut pane = |ui: &mut egui::Ui| st.show(Path::new("plant.oecproj"), &status, &runner, || panic!("nothing is compared again"), ui);
    assert!(row_menu(&ctx, "Second", 0, &mut pane).iter().any(|t| t == "Show"));
    choose(&ctx, "Show", &mut pane);
    assert_eq!((st.shown, st.drawing.is_some()), (Some(1), true));
}
