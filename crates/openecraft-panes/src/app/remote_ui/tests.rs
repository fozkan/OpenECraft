use super::*;
use std::cell::Cell;

#[test]
fn answers_are_asked_once_until_the_project_or_the_sections_change() {
    let mut session = Session::new(Project::default(), None);
    let asked = Cell::new(0);
    let mut answers = Answers::default();
    let mut frame = |session: &Session, sections: &[Arc<ReadOnly>]| {
        for key in ["-A1", "-A2"] {
            let why = answers.kept(session, sections, key, |_| {
                asked.set(asked.get() + 1);
                None
            });
            assert_eq!(why, None);
        }
        asked.get()
    };
    assert_eq!(frame(&session, &[]), 0, "nothing without sections");
    let sections = vec![Arc::new(ReadOnly::default())];
    assert_eq!((frame(&session, &sections), frame(&session, &sections)), (2, 2));
    edit_copy(&mut session, "edit", |prj| {
        prj.info.name = "Changed".into();
        Ok(())
    })
    .unwrap();
    assert_eq!((frame(&session, &sections), frame(&session, &sections)), (4, 4));
    let others = vec![Arc::new(ReadOnly::default())];
    assert_eq!((frame(&session, &others), frame(&session, &others)), (6, 6));
}

/// A pane's state with an open shared project, filled by hand: nothing is sent.
fn shared(session: &Session, locks: Vec<Target>) -> Remote {
    use openecraft_core::collab::{Lock, Opened, Snapshot};
    let me = openecraft_core::collab::Session { user: "Anna".into(), session: "1".into() };
    let locks = locks.into_iter().map(|target| Lock { target, user: me.user.clone(), session: me.session.clone() }).collect();
    let snapshot = Snapshot { revision: 4, project: Project::clone(&session.prj), locks, ..Default::default() };
    let mut remote = Remote::default();
    remote.shared = Some(Shared::open("plant", Opened { session: me, first_id: 1_000_000, snapshot, ..Default::default() }).0);
    remote
}

#[test]
fn the_menu_of_a_project_of_the_server_opens_that_project() {
    use crate::test_steps::{choose, row_menu};
    use openecraft_core::collab::ProjectSummary;
    let (mut session, ctx) = (Session::new(Project::default(), None), egui::Context::default());
    let mut remote = Remote::default();
    remote.user = "Anna".into();
    remote.projects = ["one", "two"].map(|name| ProjectSummary { name: name.into(), ..Default::default() }).to_vec();
    let mut pane = |ui: &mut egui::Ui| {
        let mut out = RemoteOut::default();
        projects_section(&mut session, &mut remote, ui, &mut out);
        out.open
    };
    let menu = row_menu(&ctx, "two", 0, &mut pane);
    assert!([tr("Open project"), tr("Properties…"), tr("Copy project…")].iter().all(|e| menu.iter().any(|t| t == e)), "{menu:?}");
    assert_eq!(choose(&ctx, tr("Open project"), &mut pane).into_iter().flatten().collect::<Vec<_>>(), ["two"]);
}

#[test]
fn the_menu_of_a_lock_saves_or_gives_up_that_lock() {
    use crate::test_steps::{choose, row_menu};
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let page = Target::Page(session.prj.pages[0].id);
    let mut remote = shared(&session, vec![Target::Project, page]);
    let row = format!("✏ {}", Remote::describe(&session.prj, page));
    let (mut autosave, ctx) = (Settings::default(), egui::Context::default());
    let mut pane = |ui: &mut egui::Ui| {
        let mut out = RemoteOut::default();
        let step = shared_section(&mut session, &mut remote, &mut autosave, None, ui, &mut out);
        (out.save, step)
    };
    let menu = row_menu(&ctx, &row, 0, &mut pane);
    assert!([tr("Save and release"), tr("Release without saving")].iter().all(|e| menu.iter().any(|t| t == e)), "{menu:?}");
    assert_eq!(choose(&ctx, tr("Save and release"), &mut pane).into_iter().filter_map(|(save, _)| save).collect::<Vec<_>>(), [vec![page]]);
    row_menu(&ctx, &row, 0, &mut pane);
    assert_eq!(choose(&ctx, tr("Release without saving"), &mut pane).into_iter().filter_map(|(_, step)| step).collect::<Vec<_>>(), [RemoteStep::RevertShared(page)]);
}

#[test]
fn the_menu_of_kept_changes_is_about_that_copy() {
    use crate::test_steps::{choose, row_menu};
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut remote = shared(&session, Vec::new());
    let page = session.prj.pages[0].id;
    let mut project = Project::clone(&session.prj);
    project.pages[0].description = "Mine".into();
    remote.kept = ["10:00", "11:00"].map(|time| Kept { server: remote.url.clone(), name: "plant".into(), revision: 3, targets: vec![Target::Page(page)], time: time.into(), project: project.clone(), ..Default::default() }).to_vec();
    let row = |i: usize| tr_fmt!("{} – revision {}, {}", tr("Not saved, locked or changed by another user"), 3, ["10:00", "11:00"][i]);
    let ctx = egui::Context::default();
    let mut pane = |ui: &mut egui::Ui| {
        let mut out = RemoteOut::default();
        let step = kept_section(&mut session, &mut remote, ui, true, &mut out);
        (out.kept.map(|(_, kept)| kept.time), step)
    };
    let menu = row_menu(&ctx, &row(0), 0, &mut pane);
    assert!([tr("Compare"), tr("Take over again"), tr("Export…"), tr("Discard")].iter().all(|e| menu.iter().any(|t| t == e)), "{menu:?}");
    assert_eq!(choose(&ctx, tr("Compare"), &mut pane).into_iter().filter_map(|(kept, _)| kept).collect::<Vec<_>>(), ["10:00"]);
    row_menu(&ctx, &row(1), 0, &mut pane);
    assert_eq!(choose(&ctx, tr("Take over again"), &mut pane).into_iter().filter_map(|(_, step)| step).collect::<Vec<_>>(), [RemoteStep::RestoreKept(1)]);
    row_menu(&ctx, &row(1), 0, &mut pane);
    choose(&ctx, tr("Discard"), &mut pane);
    assert_eq!(remote.kept.iter().map(|k| k.time.as_str()).collect::<Vec<_>>(), ["10:00"]);
}

#[test]
fn the_menu_of_a_grant_removes_that_grant() {
    use crate::test_steps::{choose, row_menu};
    use openecraft_core::collab::ProjectAccess;
    let session = Session::new(Project::default(), None);
    let mut remote = shared(&session, Vec::new());
    let grant = |name: &str| Grant::new(Subject::User(name.into()), "editor", "");
    remote.access = Some(ProjectAccess { grants: vec![grant("Anna"), grant("Bob")], roles: vec!["editor".into()] });
    let ctx = egui::Context::default();
    let mut pane = |ui: &mut egui::Ui| access_section(&mut remote, ui);
    // The role of the second row: a click into the field of the name is one of the field.
    assert!(row_menu(&ctx, "editor", 1, &mut pane).iter().any(|t| t == tr("Remove")));
    choose(&ctx, tr("Remove"), &mut pane);
    assert_eq!(remote.access.as_ref().unwrap().grants, [grant("Anna")]);
}

#[test]
fn a_page_locked_by_another_user_names_them_with_their_profile() {
    use openecraft_core::collab::{Lock, Profile};
    let session = Session::new(openecraft_core::sample::demo_project(), None);
    let id = session.prj.pages[0].id;
    let mut sh = shared(&session, Vec::new()).shared.unwrap();
    sh.locks.push(Lock { target: Target::Page(id), user: "ben".into(), session: "2".into() });
    sh.people = vec![Present { user: "ben".into(), profile: Profile { phone: "+49 30 1234".into(), ..Default::default() } }];
    assert_eq!(page_holder(&session.prj, Some(&sh), 0).as_deref(), Some("ben (+49 30 1234)"));
    let limits = PageLimits { shared: Some(&sh), sections: Vec::new() };
    assert!(limits.read_only(id).is_some_and(|why| why.contains("ben (+49 30 1234)")));
    assert_eq!(page_lock_mark(&limits, id).map(|m| m.0).as_deref(), Some("🔒 ben"), "the page list keeps the short name");
}
