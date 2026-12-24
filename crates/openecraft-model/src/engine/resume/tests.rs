use super::*;
use crate::engine::writes::notice;
use crate::engine::{Op, Origin, PropRef, TypedOp, Value};
use crate::history::History;
use crate::model::{Page, PageKind, Project};

const A: ClientId = ClientId(0);
const B: ClientId = ClientId(7);

/// A project of two pages, ids 1 and 2.
fn project() -> Project {
    let mut p = Project { next_id: 3, ..Project::default() };
    p.pages = vec![Page::new(1, "1", "", PageKind::Schematic), Page::new(2, "2", "", PageKind::Schematic)].into();
    p
}

/// `prj` with page `page` named `name`, and the step of `client` that did it.
fn rename(prj: &mut Project, client: ClientId, page: u64, name: &str) -> Past {
    let op = TypedOp::set(prj, page, PropRef::PageName, Value::Text(name.into())).expect("page");
    prj.apply_step(&[Op::Typed(op.clone())]).expect("fits");
    Past::Do(Txn::new(client, Origin::Editor, "rename", 0, vec![Op::Typed(op)]), who("Ann"))
}

fn who(author: &str) -> Who {
    Who { author: author.into(), time: "2026-12-03T14:05:09.120Z".into() }
}

fn names(prj: &Project) -> (&str, &str) {
    (&prj.pages[0].name, &prj.pages[1].name)
}

#[test]
fn the_steps_of_earlier_sessions_are_undone_newest_first_without_those_undone() {
    let mut prj = project();
    let mut past = vec![rename(&mut prj, A, 1, "a"), rename(&mut prj, A, 2, "b"), rename(&mut prj, A, 1, "c")];
    // The last one was undone in its session.
    let Past::Do(last, _) = &past[2] else { unreachable!() };
    let undo = last.inverse().ops;
    prj.apply_step(&undo).unwrap();
    past.push(Past::Undo(A, undo));
    let mut h = History::new(&prj);
    assert_eq!(h.resume(past), 2);
    let mut work = prj.clone();
    assert!(h.undo(&mut work).is_none());
    assert_eq!(names(&work), ("a", "2"));
    assert!(h.undo(&mut work).is_none());
    assert_eq!(names(&work), ("1", "2"));
    assert!(!h.can_undo());
    assert!(h.redo(&mut work).is_none());
    assert_eq!(names(&work), ("a", "2"));
}

#[test]
fn an_undo_over_a_later_write_of_another_client_is_refused_naming_who_and_when() {
    let mut prj = project();
    let past = [rename(&mut prj, A, 1, "a"), rename(&mut prj, B, 1, "b")];
    let Past::Do(txn, _) = &past[1] else { unreachable!() };
    let past = [past[0].clone(), Past::Do(txn.clone(), who("Bob"))];
    let mut h = History::new(&prj);
    h.resume(past);
    let mut work = prj.clone();
    let notice = h.undo(&mut work).expect("refused");
    assert!(notice.contains("Bob (2026-12-03 14:05 UTC)") && notice.contains("#1 PageName"), "{notice}");
    assert_eq!(work, prj);
}

#[test]
fn another_property_written_later_by_another_client_lets_the_undo_through() {
    let mut prj = project();
    let past = vec![rename(&mut prj, A, 1, "a"), rename(&mut prj, B, 2, "b")];
    let mut h = History::new(&prj);
    h.resume(past);
    let mut work = prj.clone();
    assert!(h.undo(&mut work).is_none());
    assert_eq!(names(&work), ("1", "b"));
}

#[test]
fn an_undo_of_joined_steps_takes_both_off_the_stack() {
    let mut prj = project();
    let mut past = vec![rename(&mut prj, A, 1, "a"), rename(&mut prj, A, 2, "b"), rename(&mut prj, A, 1, "c")];
    // The last two were one step in their session: one undo of two ops.
    let mut undo = Vec::new();
    for step in past[1..].iter().rev() {
        let Past::Do(t, _) = step else { unreachable!() };
        undo.extend(t.inverse().ops);
    }
    prj.apply_step(&undo).unwrap();
    past.push(Past::Undo(A, undo));
    let mut e = Engine::new(prj);
    e.resume(A, past);
    assert_eq!(e.undo_steps(A), 1);
}

/// The inverse of the step `past` as an undo of its client does it to `prj`.
fn undo(prj: &mut Project, past: &Past) -> Past {
    let Past::Do(txn, _) = past else { unreachable!() };
    let ops = txn.inverse().ops;
    prj.apply_step(&ops).unwrap();
    Past::Undo(txn.client, ops)
}

#[test]
fn an_undo_of_another_program_of_the_client_takes_back_its_own_step() {
    // A step of the host, one of a guest and one of the host; the guest undoes its own.
    let mut prj = project();
    let mut past = vec![rename(&mut prj, A, 1, "a"), rename(&mut prj, A, 2, "guest"), rename(&mut prj, A, 1, "c")];
    let guest = past[1].clone();
    past.push(undo(&mut prj, &guest));
    let mut h = History::new(&prj);
    assert_eq!(h.resume(past), 2);
    let mut work = prj.clone();
    assert!(h.undo(&mut work).is_none());
    assert_eq!(names(&work), ("a", "2"));
    assert!(h.undo(&mut work).is_none());
    assert_eq!(names(&work), ("1", "2"));
}

#[test]
fn a_redo_of_another_program_of_the_client_does_its_own_step_again() {
    // The guest undoes its step, the host makes one and undoes it, the guest does its own again.
    let mut prj = project();
    let guest = rename(&mut prj, A, 2, "guest");
    let mut past = vec![guest.clone(), undo(&mut prj, &guest)];
    let host = rename(&mut prj, A, 1, "host");
    past.extend([host.clone(), undo(&mut prj, &host)]);
    let Past::Do(txn, by) = guest else { unreachable!() };
    prj.apply_step(&txn.ops).unwrap();
    past.push(Past::Redo(A, txn.ops, by));
    let mut h = History::new(&prj);
    assert_eq!(h.resume(past), 1);
    let mut work = prj.clone();
    assert!(h.undo(&mut work).is_none());
    assert_eq!(names(&work), ("1", "2"));
}

#[test]
fn an_undo_of_a_part_of_a_step_takes_the_newest_step() {
    let mut prj = project();
    let both = vec![TypedOp::set(&prj, 1, PropRef::PageName, Value::Text("a".into())).unwrap(), TypedOp::set(&prj, 2, PropRef::PageName, Value::Text("b".into())).unwrap()];
    let step = Txn::new(A, Origin::Editor, "rename", 0, both.into_iter().map(Op::Typed).collect());
    prj.apply_step(&step.ops).unwrap();
    let part = vec![step.ops[0].inverse()];
    let mut e = Engine::new(prj);
    e.resume(A, [Past::Do(step, who("Ann")), Past::Undo(A, part)]);
    assert_eq!(e.undo_steps(A), 0);
}

/// A refused undo offers the rest where another client changed only a part of the step.
#[test]
fn the_rest_of_a_step_another_client_changed_in_part_is_undone() {
    let mut prj = project();
    let (Past::Do(one, _), Past::Do(two, _)) = (rename(&mut prj, A, 1, "a"), rename(&mut prj, A, 2, "b")) else { unreachable!() };
    let step = Past::Do(Txn { ops: [one.ops, two.ops].concat(), ..one }, who("Ann"));
    let mut h = History::new(&prj);
    h.resume([step.clone()]);
    assert!(!h.can_undo_rest(), "nobody else changed it: undo takes all of it");
    let other = rename(&mut prj, B, 1, "other");
    let mut h = History::new(&prj);
    h.resume([step.clone(), other.clone()]);
    let mut work = prj.clone();
    assert!(h.can_undo_rest() && h.undo(&mut work).expect("refused").contains("Undo the rest"));
    assert_eq!(h.undo_rest(&mut work), None);
    assert_eq!((names(&work), h.can_undo(), h.can_undo_rest()), (("other", "2"), false, false));
    // All of it changed: there is no rest.
    let both = rename(&mut prj, B, 2, "too");
    let mut h = History::new(&prj);
    h.resume([step, other, both]);
    assert!(!h.can_undo_rest() && !h.undo(&mut prj.clone()).expect("refused").contains("Undo the rest"));
}

#[test]
fn a_barrier_keeps_the_steps_before_it_done() {
    let mut prj = project();
    let past = vec![rename(&mut prj, A, 1, "a"), Past::Barrier, rename(&mut prj, A, 2, "b")];
    let mut e = Engine::new(prj);
    e.resume(A, past);
    assert_eq!(e.undo_steps(A), 1);
}

#[test]
fn a_step_that_no_longer_fits_is_dropped_with_a_notice() {
    let mut prj = project();
    let past = vec![rename(&mut prj, A, 1, "a"), rename(&mut prj, A, 2, "b")];
    // The files lost the second step.
    prj.pages[1].name = "2".into();
    let mut h = History::new(&prj);
    h.resume(past);
    let mut work = prj.clone();
    let notice = h.undo(&mut work).expect("refused");
    assert!(notice.contains("no longer holds"), "{notice}");
    assert!(!h.can_undo());
    assert_eq!(work, prj);
}

/// An agent may ask for the rest where nobody else changed anything: it hears why nothing was undone, too.
#[test]
fn undo_the_rest_of_a_step_that_no_longer_fits_gives_the_notice_of_undo() {
    let mut prj = project();
    let past = vec![rename(&mut prj, A, 1, "a")];
    prj.pages[0].name = "1".into();
    let mut h = History::new(&prj);
    h.resume(past);
    let mut work = prj.clone();
    assert!(h.undo_rest(&mut work).expect("refused").contains("no longer holds"));
    assert_eq!((h.can_undo(), work), (false, prj));
}

#[test]
fn the_notice_names_the_client_of_a_write_without_an_author() {
    let conflict = crate::engine::Conflict { target: crate::engine::writes::Target::Object(1), prop: None, by: ClientId(ELSEWHERE), who: Some(Who::default()) };
    assert!(notice(&[conflict], &Project::default()).contains("local"));
}
