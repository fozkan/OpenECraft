use super::*;
use openecraft_core::collab::{Opened, Session};
use openecraft_core::engine::diff;
use openecraft_core::model::{Page, PageKind};

fn shared() -> Shared {
    let mut project = Project { next_id: 5, ..Project::default() };
    project.pages = vec![Page::new(1, "1", "", PageKind::Schematic), Page::new(2, "2", "", PageKind::Schematic)].into();
    let session = Session { user: "ben".into(), session: "s1".into() };
    Shared::open("p", Opened { session, snapshot: Snapshot { revision: 1, project, ..Snapshot::default() }, first_id: 100, ..Opened::default() }).0
}

fn saved(revision: u64, user: &str, targets: Vec<Target>) -> Saved {
    Saved { revision, user: user.into(), at: 1_796_256_000, targets }
}

/// Who the client is told of for the rename of page 1 the newer state brings.
fn author(saves: Vec<Saved>, own: bool) -> Option<String> {
    let shared = shared();
    let mut project = shared.base.clone();
    project.pages.iter_mut().filter(|p| p.id == 1).for_each(|p| p.name = "x".into());
    let ops = diff(&shared.base, &project);
    let others = OthersSaves::of(&shared, &Snapshot { revision: 3, project, saves, ..Snapshot::default() }, own);
    assert_eq!(others.who(&ops[0].inverse()).is_some(), others.who(&ops[0]).is_some());
    others.who(&ops[0]).map(|(_, who)| who.author)
}

#[test]
fn the_users_who_saved_the_page_since_are_named() {
    let page = |id| vec![Target::Page(id)];
    assert_eq!(author(vec![saved(1, "eve", page(1)), saved(2, "anna", page(1)), saved(3, "tom", page(2))], false).as_deref(), Some("anna"));
    assert_eq!(author(vec![saved(2, "anna", page(1)), saved(3, "tom", page(1))], false).as_deref(), Some("anna / tom"));
    // The save this state answers is no change of others.
    assert_eq!(author(vec![saved(2, "anna", page(1)), saved(3, "ben", page(1))], true).as_deref(), Some("anna"));
    assert_eq!(author(vec![saved(2, "anna", page(2)), saved(3, "ben", page(1))], true), None);
    // A save the server did not tell of: nobody is named.
    assert_eq!(author(vec![saved(3, "tom", page(1))], false).as_deref(), Some(""));
}

#[test]
fn a_value_the_server_did_not_change_was_changed_by_nobody() {
    let shared = shared();
    let others = OthersSaves::of(&shared, &Snapshot { revision: 2, project: shared.base.clone(), saves: vec![saved(2, "anna", vec![Target::Page(1)])], ..Snapshot::default() }, false);
    let mut mine = shared.base.clone();
    mine.pages.iter_mut().filter(|p| p.id == 1).for_each(|p| p.name = "mine".into());
    assert!(diff(&mine, &shared.base).iter().all(|op| others.who(op).is_none()));
}

#[test]
fn a_sync_changes_in_the_states_of_the_steps_only_what_it_changes_in_the_project() {
    let before = shared().base;
    let mut now = before.clone();
    now.pages.iter_mut().filter(|p| p.id == 1).for_each(|p| p.name = "mine".into());
    let theirs = |p: &Project| {
        let mut p = p.clone();
        p.pages.iter_mut().filter(|p| p.id == 1).for_each(|p| (p.name, p.description) = ("mine".into(), "theirs".into()));
        p
    };
    let state = over_steps(&now, theirs)(&before);
    assert_eq!((state.pages[0].name.as_str(), state.pages[0].description.as_str()), ("1", "theirs"));
}

#[test]
fn a_field_of_the_project_was_changed_by_those_who_saved_the_project_data() {
    let shared = shared();
    let mut project = shared.base.clone();
    project.info.name = "x".into();
    let ops = diff(&shared.base, &project);
    let saves = vec![saved(2, "anna", vec![Target::Project]), Saved { at: 1_796_299_999, ..saved(3, "tom", vec![Target::Page(2)]) }];
    let (_, who) = OthersSaves::of(&shared, &Snapshot { revision: 3, project, saves, ..Snapshot::default() }, false).who(&ops[0]).unwrap();
    assert_eq!((who.author.as_str(), who.time), ("anna", utc_time(1_796_256_000_000)));
}

#[test]
fn an_own_save_whose_answer_was_lost_is_no_change_of_others() {
    let page = || vec![Target::Page(1)];
    assert_eq!(author(vec![saved(2, "ben", page()), saved(3, "anna", page())], false).as_deref(), Some("anna"));
    // Another session of the same user.
    assert_eq!(author(vec![saved(2, "tom", vec![Target::Page(2)]), saved(3, "ben", page())], false).as_deref(), Some("ben"));
}
