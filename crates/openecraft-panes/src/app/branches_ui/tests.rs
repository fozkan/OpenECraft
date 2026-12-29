use super::*;
use openecraft_core::model::Project;
use openecraft_core::sample::demo_project;
use openecraft_core::store::{layout, ProjectFolder};

/// A session on a demo project folder made for the test `tag`.
fn folder(tag: &str) -> Session {
    let dir = std::env::temp_dir().join(format!("openecraft-branches-pane-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut plant = demo_project();
    plant.info.id = Project::new_with_id().info.id;
    ProjectFolder::create(&dir.join("plant"), &plant).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let mut s = Session::new(Project::default(), None);
    let loaded = ProjectFolder::open(&manifest).unwrap().load().unwrap();
    s.replace(loaded.project, Some(manifest.display().to_string()), None);
    s
}

fn write(s: &mut Session, page: usize, text: &str) {
    s.edit_typed(openecraft_core::engine::Origin::Editor, "test", |prj| {
        let mut next = prj.clone();
        next.pages[page].description = text.into();
        Ok(openecraft_core::engine::diff(prj, &next))
    })
    .unwrap();
}

#[test]
fn questions_about_the_branches_of_a_project_do_not_go_to_another() {
    let mut st = BranchesUi { open: true, ..Default::default() };
    st.follow(Some("a/a.oecproj".into()));
    st.discard = Some("agent".into());
    st.conflicts = Some(("agent".into(), Vec::new(), BTreeMap::new()));
    st.follow(Some("a/a.oecproj".into()));
    assert!(st.discard.is_some() && st.conflicts.is_some(), "the same project");
    st.follow(Some("b/b.oecproj".into()));
    assert!(st.open && st.discard.is_none() && st.conflicts.is_none());
}

#[test]
fn a_conflict_that_came_after_the_list_is_shown_before_the_merge() {
    let mut s = folder("later");
    s.create_branch("b").unwrap();
    s.enter_branch("b").unwrap();
    write(&mut s, 0, "Branch");
    write(&mut s, 1, "Branch");
    s.leave_branch().unwrap();
    write(&mut s, 0, "Main");
    let (mut st, mut out) = (BranchesUi::default(), BranchesOut::default());
    merge(&mut s, &mut st, "b", BTreeMap::new(), &mut out);
    let (_, list, _) = st.conflicts.clone().unwrap();
    assert_eq!(list.len(), 1, "{list:?}");
    let take = BTreeMap::from([(list[0].file.clone(), Side::Theirs)]);
    write(&mut s, 1, "Main");
    merge_listed(&mut s, &mut st, "b", &list, take, &mut out);
    let (_, list, mut take) = st.conflicts.clone().unwrap();
    assert_eq!(list.len(), 2, "{list:?}");
    assert_eq!(s.prj.pages[0].description, "Main", "nothing merged yet");
    list.iter().for_each(|c| _ = take.entry(c.file.clone()).or_insert(Side::Ours));
    merge_listed(&mut s, &mut st, "b", &list, take, &mut out);
    assert!(st.conflicts.is_none() && out.errors.is_empty(), "{:?}", out.errors);
    assert_eq!((s.prj.pages[0].description.as_str(), s.prj.pages[1].description.as_str()), ("Branch", "Main"));
}

fn description(s: &Session) -> &str {
    &s.prj.pages[0].description
}

/// The branch `b` with the description "Branch", the project shown.
fn branched(tag: &str) -> Session {
    let mut s = folder(tag);
    s.create_branch("b").unwrap();
    s.enter_branch("b").unwrap();
    write(&mut s, 0, "Branch");
    s.leave_branch().unwrap();
    s
}

/// The middles of the texts `text` drawn in `shape`.
fn find(shape: &egui::Shape, text: &str, at: &mut Vec<egui::Pos2>) {
    match shape {
        egui::Shape::Text(t) if t.galley.text() == text => at.push(t.pos + t.galley.rect.center().to_vec2()),
        egui::Shape::Vec(v) => v.iter().for_each(|s| find(s, text, at)),
        _ => {}
    }
}

/// The pane, drawn and clicked.
struct Pane {
    ctx: egui::Context,
    s: Session,
    st: BranchesUi,
}

impl Pane {
    fn frame(&mut self, events: Vec<egui::Event>, text: &str) -> (BranchesOut, Vec<egui::Pos2>) {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000., 700.))), events, ..Default::default() };
        let mut out = BranchesOut::default();
        let mut full = self.ctx.clone().run_ui(input, |ui| out = branches_pane(&mut self.s, &mut self.st, ui));
        let mut at = Vec::new();
        full.shapes.iter().for_each(|c| find(&c.shape, text, &mut at));
        full.textures_delta.clear();
        (out, at)
    }

    /// Clicks the last text `text` of the pane.
    fn click(&mut self, text: &str) -> BranchesOut {
        for _ in 0..2 {
            self.frame(Vec::new(), text);
        }
        let pos = *self.frame(Vec::new(), text).1.last().unwrap_or_else(|| panic!("{text} is in the pane"));
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![egui::Event::PointerMoved(pos), button(true)], text);
        self.frame(vec![button(false)], text).0
    }
}

fn pane(s: Session) -> Pane {
    Pane { ctx: egui::Context::default(), s, st: BranchesUi::default() }
}

#[test]
fn a_merge_with_conflicts_takes_the_side_chosen_per_file() {
    let mut s = branched("sides");
    write(&mut s, 0, "Main");
    let mut p = pane(s);
    assert!(p.click("Merge").errors.is_empty());
    let (name, list, _) = p.st.conflicts.as_ref().expect("the conflicts are listed");
    assert_eq!((name.as_str(), list.len()), ("b", 1), "{list:?}");
    assert_eq!(description(&p.s), "Main");
    p.click("Take the branch's");
    let out = p.click("Merge");
    assert!(out.errors.is_empty() && out.notes.len() == 1, "{:?}", out.errors);
    assert_eq!(description(&p.s), "Branch");
    assert!(p.st.conflicts.is_none());
}

#[test]
fn a_branch_merged_before_is_merged_again_only_after_a_question() {
    let mut s = branched("again");
    let main = description(&s).to_string();
    s.merge_branch("b", &BTreeMap::new(), false).unwrap();
    write(&mut s, 0, &main);
    let mut p = pane(s);
    p.click("Merge");
    assert_eq!(p.st.again.as_deref(), Some("b"));
    assert_eq!(description(&p.s), main, "the project keeps what it took back");
    p.click("Cancel");
    assert!(p.st.again.is_none());
    p.click("Merge");
    p.click("Merge again");
    assert_eq!(description(&p.s), "Branch");
}

#[test]
fn a_branch_is_discarded_after_a_question() {
    let mut p = pane(branched("discard"));
    p.click("Discard");
    assert_eq!((p.st.discard.as_deref(), p.s.branch_names()), (Some("b"), vec!["b".to_string()]));
    assert_eq!(p.click("Discard").notes.len(), 1);
    assert!(p.st.discard.is_none() && p.s.branch_names().is_empty());
}

#[test]
fn a_branch_another_program_merged_while_its_conflicts_were_listed_is_asked_about() {
    let mut s = branched("meanwhile");
    write(&mut s, 0, "Main");
    let mut p = pane(s);
    p.click("Merge");
    let branches = openecraft_core::branch::Branches::new(openecraft_core::fsys::native(), p.s.branches_manifest().unwrap().parent().unwrap());
    branches.mark_merged(&branches.open("b").unwrap().branch, true).unwrap();
    p.click("Take the branch's");
    p.click("Merge");
    assert_eq!((p.st.again.as_deref(), description(&p.s)), (Some("b"), "Main"));
    // Confirmed once, the conflicts are decided without another question.
    p.click("Merge again");
    p.click("Take the branch's");
    let out = p.click("Merge");
    assert!(out.errors.is_empty() && p.st.again.is_none(), "{:?}", out.errors);
    assert_eq!(description(&p.s), "Branch");
}

#[test]
fn a_new_branch_is_limited_to_the_section_chosen_and_the_section_is_released() {
    let mut s = folder("section");
    s.edit_typed(openecraft_core::engine::Origin::Editor, "test", |prj| {
        let mut next = prj.clone();
        next.forms.view_defs.push(openecraft_core::forms::ViewDef { name: "front".into(), working_section: true, ..Default::default() });
        Ok(openecraft_core::engine::diff(prj, &next))
    })
    .unwrap();
    let mut p = pane(s);
    p.frame(Vec::new(), "");
    // A section that is gone is no choice any more.
    p.st.new_section = Some("gone".into());
    p.frame(Vec::new(), "");
    assert_eq!(p.st.new_section, None);
    (p.st.new_name, p.st.new_section) = ("sub".into(), Some("front".into()));
    assert!(p.click("New branch").errors.is_empty());
    assert_eq!(p.s.prj.held_sections().map(|h| (h.branch.as_str(), h.section.as_str())).collect::<Vec<_>>(), [("sub", "front")]);
    assert!(p.click("Release section").errors.is_empty());
    assert_eq!(p.s.prj.held_sections().count(), 0);
}

#[test]
fn the_branch_shown_takes_the_changes_of_the_project() {
    let mut s = branched("update");
    write(&mut s, 0, "Main");
    write(&mut s, 1, "Main");
    s.enter_branch("b").unwrap();
    let mut p = pane(s);
    p.click("Take project changes");
    assert_eq!((p.st.conflicts.as_ref().map(|(_, list, _)| list.len()), description(&p.s)), (Some(1), "Branch"));
    // The list waits while the project is shown: a merge would not decide it.
    p.s.leave_branch().unwrap();
    assert!(p.frame(Vec::new(), "Take with these sides").1.is_empty());
    p.s.enter_branch("b").unwrap();
    p.click("Take the branch's");
    let out = p.click("Take with these sides");
    assert!(out.errors.is_empty() && out.notes.len() == 1 && p.st.conflicts.is_none(), "{:?}", out.errors);
    assert_eq!((description(&p.s), p.s.prj.pages[1].description.as_str()), ("Branch", "Main"));
    assert!(p.click("Take project changes").notes[0].contains("no changes"));
}

/// Before the merge, not after it: who merges sees what the branch signs and by whom, and may leave it.
#[test]
fn the_sign_offs_of_a_branch_are_listed_before_the_merge() {
    let mut s = branched("brings");
    s.enter_branch("b").unwrap();
    s.prj.test_edit().inspection.header.signed_by = "Anna".into();
    s.prj.test_edit().check_settings.accepted.push(openecraft_core::model::checks::Accepted { id: "safety.1a:2:3".into(), message: "PL".into(), user: "Bob".into(), date: "2026-12-24".into(), ..Default::default() });
    s.commit(true);
    s.leave_branch().unwrap();
    let main = description(&s).to_string();
    let mut p = pane(s);
    p.click("Merge");
    let (_, _, list) = p.st.brings.as_ref().expect("they are listed");
    assert!(list.iter().any(|l| l.contains("Anna")) && list.iter().any(|l| l.contains("Bob 2026-12-24")), "{list:?}");
    assert_eq!(description(&p.s), main, "nothing is merged yet");
    p.click("Cancel");
    assert!(p.st.brings.is_none() && p.s.prj.inspection.header.signed_by.is_empty());
    p.click("Merge");
    assert!(p.click("Merge with these sign-offs").errors.is_empty());
    assert_eq!((description(&p.s), p.s.prj.inspection.header.signed_by.as_str()), ("Branch", "Anna"));
}

#[test]
fn the_menu_of_a_branch_is_about_that_branch() {
    use crate::test_steps::{choose, row_menu};
    let mut s = branched("menu");
    s.create_branch("c").unwrap();
    let (mut st, ctx) = (BranchesUi::default(), egui::Context::default());
    let mut pane = |ui: &mut egui::Ui| branches_pane(&mut s, &mut st, ui);
    let menu = row_menu(&ctx, "c", 0, &mut pane);
    assert!(["Show", "Review changes", "Merge", "Discard"].iter().all(|e| menu.iter().any(|t| t == e)), "{menu:?}");
    let shown: Vec<_> = choose(&ctx, "Show", &mut pane).into_iter().filter_map(|out| out.switch).collect();
    assert_eq!(shown, [Some("c".to_string())]);
    row_menu(&ctx, "b", 0, &mut pane);
    let reviewed: Vec<_> = choose(&ctx, "Review changes", &mut pane).into_iter().filter_map(|out| out.review).collect();
    assert_eq!(reviewed, ["b"]);
    row_menu(&ctx, "c", 0, &mut pane);
    choose(&ctx, "Discard", &mut pane);
    assert_eq!(st.discard.as_deref(), Some("c"), "asked about, not done yet");
    assert_eq!(s.branch_names().len(), 2);
}

#[test]
fn the_menu_of_a_held_section_releases_it() {
    use crate::test_steps::{choose, row_menu};
    let mut s = folder("held-menu");
    let filter = format!("page.name = \"{}\"", s.prj.pages[0].name);
    s.edit_typed(openecraft_core::engine::Origin::Editor, "test", |prj| {
        let mut next = prj.clone();
        next.forms.view_defs.push(openecraft_core::forms::ViewDef { name: "front".into(), filter: filter.clone(), working_section: true, ..Default::default() });
        Ok(openecraft_core::engine::diff(prj, &next))
    })
    .unwrap();
    s.create_subproject("sub", "front").unwrap();
    assert_eq!(s.prj.held_sections().count(), 1);
    let (mut st, ctx) = (BranchesUi::default(), egui::Context::default());
    let mut pane = |ui: &mut egui::Ui| branches_pane(&mut s, &mut st, ui);
    assert!(row_menu(&ctx, "The branch sub holds the working section front", 0, &mut pane).iter().any(|t| t == "Release section"));
    assert!(choose(&ctx, "Release section", &mut pane).iter().all(|out| out.errors.is_empty()));
    assert_eq!(s.prj.held_sections().count(), 0);
}
