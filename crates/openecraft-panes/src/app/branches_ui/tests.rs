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
