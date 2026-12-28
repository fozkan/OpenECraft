use super::*;
use super::super::test_steps::{one_step, project};
// uses of the module
use crate::session::Session;
use openecraft_core::engine::Origin;
use openecraft_core::review::{self, Record};

fn frame(session: &mut Session, st: &mut RequestsUi) -> RequestsOut {
    let mut out = RequestsOut::default();
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
        out = requests_pane(session, st, "tester", ui);
    })
    .drop_without_applying_deltas();
    out
}

#[test]
fn the_pane_shows_a_request_without_writing_or_asking_the_app() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let id = session.edit(Origin::Editor, "add_request", |prj| review::add_request(prj, "Move the pump", "tester", "2026-01-01"));
    let rev = session.history.rev;
    let mut st = RequestsUi { selected: Some(id), ..Default::default() };
    let out = frame(&mut session, &mut st);
    assert!(!out.import && out.export.is_none() && out.jump.is_none() && out.review.is_none());
    assert_eq!(session.history.rev, rev);
    assert_eq!(session.prj.review.request(id).unwrap().title, "Move the pump");
}

#[test]
fn drawing_the_pane_twice_writes_nothing() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let id = requests_step(&mut session, Step::Add("tester".into(), "2026-01-01".into())).unwrap();
    let (before, rev) = (project(&session), session.history.rev);
    let mut st = RequestsUi { selected: Some(id), ..Default::default() };
    for _ in 0..2 {
        let out = frame(&mut session, &mut st);
        assert!(out.errors.is_empty());
    }
    session.commit(true);
    assert_eq!(project(&session), before);
    assert_eq!(session.history.rev, rev);
}

#[test]
fn a_new_request_and_a_comment_are_one_named_step_each() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let n = session.prj.review.requests.len();
    let id = one_step(&mut session, "add_request", |s| requests_step(s, Step::Add("tester".into(), "2026-01-01".into()))).unwrap();
    assert_eq!(session.prj.review.requests.len(), n + 1);
    let r = session.prj.review.request(id).unwrap();
    assert_eq!((r.requester.as_str(), r.date.as_str()), ("tester", "2026-01-01"));
    let comments = session.prj.review.comments.len();
    let (row, page) = (session.page, session.prj.pages[session.page].id);
    let step = || Step::Comment { request: id, page_row: row, page, user: "tester".into(), date: "2026-01-02".into() };
    let comment = one_step(&mut session, "add_comment", |s| requests_step(s, step())).unwrap();
    assert_eq!(session.prj.review.comments.len(), comments + 1);
    let c = session.prj.review.comments.iter().find(|c| c.id == comment).unwrap();
    assert_eq!((c.request, c.page), (id, page));
}

#[test]
fn a_comment_on_a_page_that_moved_or_a_request_that_is_gone_is_refused_and_records_nothing() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let id = requests_step(&mut session, Step::Add("tester".into(), "2026-01-01".into())).unwrap();
    let page = session.prj.pages[0].id;
    let (before, rev) = (project(&session), session.history.rev);
    // The id at the row is another page.
    let moved = Step::Comment { request: id, page_row: 1, page, user: "tester".into(), date: String::new() };
    assert!(requests_step(&mut session, moved).is_err());
    let gone = Step::Comment { request: id + 1000, page_row: 0, page, user: "tester".into(), date: String::new() };
    assert!(requests_step(&mut session, gone).is_err());
    assert_eq!(project(&session), before);
    assert_eq!(session.history.rev, rev);
}

#[test]
fn typing_in_a_request_is_one_step_when_it_ends_and_a_vanished_request_is_refused() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let id = requests_step(&mut session, Step::Add("tester".into(), "2026-01-01".into())).unwrap();
    let before = project(&session);
    let rev = session.history.rev;
    for text in ["Mo", "Move the pump"] {
        let mut r = session.prj.review.request(id).unwrap().clone();
        r.title = text.into();
        r.bump();
        open_request(&mut session, r).unwrap();
    }
    assert_eq!(session.history.rev, rev, "still open");
    session.commit(true);
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    assert_eq!(session.prj.review.request(id).unwrap().title, "Move the pump");
    session.undo();
    assert_eq!(project(&session), before);
    session.redo();
    let (kept, rev) = (project(&session), session.history.rev);
    let mut r = session.prj.review.request(id).unwrap().clone();
    r.id += 1000;
    assert!(open_request(&mut session, r).is_err());
    session.commit(true);
    assert_eq!(project(&session), kept);
    assert_eq!(session.history.rev, rev);
}

#[test]
fn deleting_a_request_is_one_named_step_and_a_second_delete_is_refused() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let id = requests_step(&mut session, Step::Add("tester".into(), "2026-01-01".into())).unwrap();
    let mut r = session.prj.review.request(id).unwrap().clone();
    r.title = "Typed".into();
    open_request(&mut session, r).unwrap();
    session.commit(true);
    one_step(&mut session, "edit_request", |s| requests_step(s, Step::Delete(id))).unwrap();
    session.undo();
    session.redo();
    assert!(session.prj.review.request(id).is_none());
    let (before, rev) = (project(&session), session.history.rev);
    assert!(requests_step(&mut session, Step::Delete(id)).is_err());
    assert_eq!(project(&session), before);
    assert_eq!(session.history.rev, rev);
}

#[test]
fn a_comment_at_a_position_that_is_not_a_number_does_not_stop_the_edits() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let id = requests_step(&mut session, Step::Add("tester".into(), "2026-01-01".into())).unwrap();
    let (row, page) = (session.page, session.prj.pages[session.page].id);
    let comment = requests_step(&mut session, Step::Comment { request: id, page_row: row, page, user: "t".into(), date: String::new() }).unwrap();
    // Others brought it: an edit made here cannot.
    session.sync(|prj| {
        let mut prj = prj.clone();
        if let Some(c) = prj.review.comment_mut(comment) {
            c.pos = openecraft_core::geom::p(f32::NAN, 1.0);
        }
        prj
    });
    let rev = session.history.rev;
    let mut st = RequestsUi { selected: Some(id), ..Default::default() };
    let out = frame(&mut session, &mut st);
    session.commit(true);
    assert!(out.errors.is_empty());
    assert_eq!(session.history.rev, rev, "drawing writes nothing");
    let mut r = session.prj.review.request(id).unwrap().clone();
    r.title = "Edited".into();
    open_request(&mut session, r).unwrap();
    session.commit(true);
    assert_eq!(session.prj.review.request(id).unwrap().title, "Edited");
    assert_eq!(session.history.rev, rev + 1);
    requests_step(&mut session, Step::Add("tester".into(), "2026-01-03".into())).unwrap();
    let (page, row) = (session.prj.pages[0].id, 0);
    requests_step(&mut session, Step::Comment { request: id, page_row: row, page, user: "t".into(), date: String::new() }).unwrap();
    assert_eq!(session.history.rev, rev + 3);
    assert!(session.prj.review.comment(comment).unwrap().pos.x.is_nan());
}

#[test]
fn requests_sharing_an_id_are_told_apart_by_the_deleted_flag() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    session.edit(Origin::Editor, "test", |prj| {
        let a = review::ChangeRequest { id: 7, rev: 1, deleted: true, title: "A".into(), ..Default::default() };
        let b = review::ChangeRequest { id: 7, rev: 1, title: "B".into(), ..Default::default() };
        prj.review.requests = vec![a, b];
    });
    let mut r = session.prj.review.request(7).unwrap().clone();
    assert_eq!(r.title, "B");
    r.title = "B edited".into();
    r.bump();
    open_request(&mut session, r).unwrap();
    session.commit(true);
    assert_eq!(session.prj.review.requests.len(), 2);
    assert!(session.prj.review.requests[0].deleted);
    assert_eq!(session.prj.review.requests[0].title, "A");
    assert_eq!(session.prj.review.requests[1].title, "B edited");
}

#[test]
fn the_devices_text_follows_the_stored_list_after_an_undo() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let id = requests_step(&mut session, Step::Add("tester".into(), "2026-01-01".into())).unwrap();
    let mut st = RequestsUi { selected: Some(id), ..Default::default() };
    frame(&mut session, &mut st);
    let mut r = session.prj.review.request(id).unwrap().clone();
    r.devices = vec!["-K1".into(), "-K2".into()];
    r.bump();
    open_request(&mut session, r).unwrap();
    session.commit(true);
    frame(&mut session, &mut st);
    assert_eq!(st.devices, "-K1, -K2");
    session.undo();
    frame(&mut session, &mut st);
    assert_eq!(st.devices, "");
    assert!(st.devices_from.is_empty());
}
