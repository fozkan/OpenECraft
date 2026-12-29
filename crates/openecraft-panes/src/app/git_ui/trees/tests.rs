use super::super::tests::Pane;
use super::*;

/// A pane on a committed project whose programs are allowed.
fn pane(tag: &str) -> Option<Pane> {
    let mut p = Pane::new(tag);
    if !p.commit() {
        return None;
    }
    openecraft_git::foreign::foreign(&p.folder(), None).unwrap().allow(&mut p.st.answers);
    p.draw();
    p.click("Work trees for agents");
    // The list opens in steps.
    (0..60).for_each(|_| _ = p.draw());
    Some(p)
}

#[test]
fn a_work_tree_is_made_listed_and_removed() {
    let Some(mut p) = pane("trees") else { return };
    p.st.tree_act(Act::Create("agent".into()));
    p.draw();
    let folder = p.folder().with_file_name("plant-agent");
    assert!(matches!(&p.st.trees.result, Some(Ok((text, None))) if text.contains("plant-agent")), "{:?}", p.st.trees.result);
    assert!(folder.is_dir() && p.shows("Branch start") && p.shows("agent"), "the open project stays on its branch");
    p.click("Copy folder");
    std::fs::write(folder.join("notes.txt"), "1").unwrap();
    p.click("Remove");
    assert!(folder.is_dir() && matches!(&p.st.trees.result, Some(Err(e)) if e.contains("not committed (notes.txt)")), "{:?}", p.st.trees.result);
    std::fs::remove_file(folder.join("notes.txt")).unwrap();
    // A project this editor has open there: a split one has no lock.
    p.st.beside = vec![folder.join("split.oecp")];
    p.st.tree_act(Act::Remove(folder.clone()));
    p.draw();
    assert!(folder.is_dir() && matches!(&p.st.trees.result, Some(Err(e)) if e.contains("split.oecp")), "{:?}", p.st.trees.result);
    p.st.beside.clear();
    p.click("Remove");
    assert!(!folder.exists() && matches!(&p.st.trees.result, Some(Ok(_))), "{:?}", p.st.trees.result);
}

#[test]
fn programs_of_the_repository_are_asked_about_first() {
    let Some(mut p) = pane("trees-ask") else { return };
    p.st.answers.clear();
    p.st.tree_act(Act::Create("agent".into()));
    p.draw();
    let folder = p.folder().with_file_name("plant-agent");
    assert!(p.st.trees.question.is_some() && !folder.exists());
    p.click("Allow these programs");
    assert!(folder.is_dir() && p.st.trees.question.is_none());
}

#[test]
fn the_menu_of_a_work_tree_removes_it_but_not_that_of_the_repository() {
    use crate::test_steps::{choose, row_menu};
    let tree = |name: &str, main: bool| openecraft_git::worktrees::Tree { top: PathBuf::from(name), folder: Path::new(name).join("plant"), branch: Some(name.into()), main };
    let mut found = super::super::tests::nothing_found();
    found.trees = vec![tree("start", true), tree("agent", false)];
    let (mut name, ctx) = (String::new(), egui::Context::default());
    let mut pane = |ui: &mut egui::Ui| list(&found, &mut name, true, ui);
    for (row, removed) in [("agent", Some(Act::Remove("agent".into()))), ("start", None)] {
        let menu = row_menu(&ctx, row, 0, &mut pane);
        assert!(["Copy folder", "Remove"].iter().all(|e| menu.iter().any(|t| t == e)), "{menu:?}");
        assert_eq!(choose(&ctx, "Remove", &mut pane).into_iter().flatten().next(), removed);
    }
}
