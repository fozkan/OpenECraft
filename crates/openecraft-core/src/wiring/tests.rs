use super::*;
use crate::analysis::Analysis;
use crate::sample::demo_project;

#[test]
fn steps_cover_the_routed_wires_in_order() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let all = steps(&prj, &an.ends, &an.wiring, None, Order::Device);
    assert_eq!(all.len(), an.wiring.len());
    assert!(all.iter().all(|s| s.status == Status::Open));
    for pair in all.windows(2) {
        let (a, b) = (&an.wiring[pair[0].wire], &an.wiring[pair[1].wire]);
        assert_ne!(natural_cmp(&a.from, &b.from), std::cmp::Ordering::Greater);
    }
    let thick = steps(&prj, &an.ends, &an.wiring, Some(0), Order::CrossSection);
    let cs: Vec<f32> = thick.iter().map(|s| cross_section_mm2(&an.wiring[s.wire].cross_section).unwrap_or(0.0)).collect();
    assert!(cs.windows(2).all(|w| w[0] >= w[1]), "{cs:?}");
    assert!(thick.iter().all(|s| s.ends.iter().all(|e| e.is_some())));
}

#[test]
fn marks_of_removed_wires_are_stale() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let mut gone = an.wiring[0].clone();
    gone.from = "-X99:1".into();
    set_mark(&mut prj, &gone, Some(Mark::Done), "");
    set_mark(&mut prj, &an.wiring[1], Some(Mark::Done), "");
    assert_eq!(stale(&prj, &an.wiring).len(), 1);
    assert_eq!(remove_stale(&mut prj, &an.wiring), 1);
    assert_eq!(prj.wiring_marks.len(), 1);
}

#[test]
fn next_open_skips_wired_steps_and_wraps() {
    let step = |status| Step { wire: 0, status, note: String::new(), ends: [None; 2], twins: [None, None] };
    let v = vec![step(Status::Open), step(Status::Done), step(Status::Changed), step(Status::Done)];
    assert_eq!(next_open(&v, None), Some(0));
    assert_eq!(next_open(&v, Some(0)), Some(2));
    assert_eq!(next_open(&v, Some(2)), Some(0));
    assert_eq!(next_open(&[step(Status::Done)], Some(0)), None);
    assert_eq!(next_open(&[], None), None);
}

#[test]
fn csv_lists_every_wire_with_its_state() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    set_mark(&mut prj, &an.wiring[0], Some(Mark::Problem), "a;b");
    let text = csv(&prj, &an.ends, &an.wiring, Order::Number);
    assert_eq!(text.lines().count(), an.wiring.len() + 1);
    assert!(text.lines().any(|l| l.ends_with(";problem;a b")));
    assert!(text.starts_with("Enclosure;Wire no.;From;To"));
}

#[test]
fn a_wire_at_one_end_counts_half_and_the_second_end_finishes_it() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let w = &an.wiring[0];
    set_state(&mut prj, w, State::End(Side::To), "").unwrap();
    assert_eq!(status(&prj, w), Status::OneEnd(Side::To));
    let list = csv(&prj, &an.ends, &an.wiring, Order::Device);
    assert!(list.lines().any(|l| l.ends_with(&format!(";one_end ({});", w.to))), "{list}");
    // Routed the other way round it is the same end.
    let mut turned = w.clone();
    std::mem::swap(&mut turned.from, &mut turned.to);
    assert_eq!(status(&prj, &turned), Status::OneEnd(Side::From));
    let p = progress(&prj, &an.wiring, None);
    assert_eq!((p.done, p.one_end, p.length_done), (0, 1, 0.0));
    assert!((p.fraction() - 0.5 / p.total as f32).abs() < 1e-6);
    // The same end again changes nothing, the other one finishes the wire.
    set_state(&mut prj, w, State::End(Side::To), "").unwrap();
    assert_eq!(status(&prj, w), Status::OneEnd(Side::To));
    set_state(&mut prj, w, State::End(Side::From), "").unwrap();
    assert_eq!(status(&prj, w), Status::Done);
    set_state(&mut prj, w, State::End(Side::From), "").unwrap();
    assert_eq!(status(&prj, w), Status::Done);
}

#[test]
fn a_change_after_the_first_end_is_not_lost_with_the_second_one() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let w = &an.wiring[0];
    set_state(&mut prj, w, State::End(Side::From), "").unwrap();
    // Renumbered in the schematic.
    let mut changed = w.clone();
    changed.number = "W99".into();
    assert_eq!(status(&prj, &changed), Status::OneEndChanged(Side::From));
    let p = progress(&prj, std::slice::from_ref(&changed), None);
    assert_eq!((p.done, p.changed, p.one_end, p.one_end_changed), (0, 0, 0, 1), "not wired, neither changed since it was");
    assert_eq!((p.length_done, p.fraction()), (0.0, 0.0));
    let mut second = prj.clone();
    set_state(&mut second, &changed, State::End(Side::To), "").unwrap();
    assert_eq!(status(&second, &changed), Status::Changed);
    // Connected again or said to be wired, it is as the project has it.
    set_state(&mut prj, &changed, State::End(Side::From), "").unwrap();
    assert_eq!(status(&prj, &changed), Status::OneEnd(Side::From));
    set_state(&mut second, &changed, State::Wired, "").unwrap();
    assert_eq!(status(&second, &changed), Status::Done);
    // With another end it is another wire: the mark is left over.
    let mut moved = w.clone();
    moved.to = "-X99:1".into();
    assert_eq!(status(&prj, &moved), Status::Open);
    assert_eq!(stale(&prj, std::slice::from_ref(&moved)).len(), 1);
}

#[test]
fn a_locked_wire_refuses_every_state_until_it_is_unlocked() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let w = &an.wiring[0];
    set_state(&mut prj, w, State::Locked, "waits").unwrap();
    for state in [State::Open, State::Wired, State::Problem, State::End(Side::From)] {
        assert!(set_state(&mut prj, w, state, "").unwrap_err().contains("locked"));
    }
    assert_eq!((status(&prj, w), mark_of(&prj, w).unwrap().note.as_str()), (Status::Locked, "waits"));
    // It is passed over, but the cabinet is not finished.
    for other in &an.wiring[1..] {
        set_state(&mut prj, other, State::Wired, "").unwrap();
    }
    assert_eq!(next_open(&steps(&prj, &an.ends, &an.wiring, None, Order::Device), None), None);
    let p = progress(&prj, &an.wiring, None);
    assert!(p.fraction() < 1.0 && p.locked > 0);
    // Nothing was connected: no mark is left.
    set_state(&mut prj, w, State::Unlocked, "").unwrap();
    assert!(mark_of(&prj, w).is_none());
}

#[test]
fn a_lock_keeps_how_far_the_wire_was() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let w = &an.wiring[0];
    for (state, now) in [(State::End(Side::To), Status::OneEnd(Side::To)), (State::Problem, Status::Problem), (State::Wired, Status::Done)] {
        set_state(&mut prj, w, state, "").unwrap();
        set_state(&mut prj, w, State::Locked, "waits").unwrap();
        assert_eq!((status(&prj, w), status_behind_lock(&prj, w)), (Status::Locked, now));
        set_state(&mut prj, w, State::Unlocked, "").unwrap();
        assert_eq!(status(&prj, w), now);
    }
}

/// A version that knows only the mark must not take a wire at one end or a locked open one for wired.
#[test]
fn unfinished_wires_are_stored_as_a_problem_with_their_step() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    for (w, state) in an.wiring.iter().zip([State::End(Side::From), State::End(Side::To), State::Locked]) {
        set_state(&mut prj, w, state, "").unwrap();
        let m = mark_of(&prj, w).unwrap();
        assert!(m.mark == Mark::Problem && !m.step.is_whole());
        let json = serde_json::to_value(m).unwrap();
        assert_eq!(serde_json::from_value::<WiringMark>(json).unwrap(), *m);
        set_state(&mut prj, w, if state == State::Locked { State::Unlocked } else { State::Open }, "").unwrap();
    }
    let w = &an.wiring[0];
    set_state(&mut prj, w, State::Wired, "").unwrap();
    let json = serde_json::to_value(mark_of(&prj, w).unwrap()).unwrap();
    assert!(json.get("step").is_none() && json.get("locked").is_none(), "as before for a wired wire: {json}");
    // A step of a later version is a problem, not wired; one a merge left beside a wired wire says nothing.
    for (mark, now) in [("Problem", Status::Problem), ("Done", Status::Done)] {
        let text = format!(r#"{{ "mark": "{mark}", "step": "Tested" }}"#);
        let later: WiringMark = serde_json::from_str(&text).unwrap();
        assert_eq!(later.step, WireStep::Unknown);
        let m = mark_mut(&mut prj, w).unwrap();
        (m.mark, m.step) = (later.mark, later.step);
        assert_eq!(status(&prj, w), now);
    }
}
