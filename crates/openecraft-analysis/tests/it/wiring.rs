use openecraft_core::wiring::*;
use openecraft_core::sample::demo_project;


#[test]
fn marks_track_progress_and_changes() {
    let mut prj = demo_project();
    let an = openecraft_analysis::checked_analysis(&prj);
    let w = an.wiring[0].clone();
    assert_eq!(progress(&prj, &an.wiring, None).done, 0);
    set_mark(&mut prj, &w, Some(Mark::Done), "");
    let p = progress(&prj, &an.wiring, None);
    assert_eq!((p.done, p.total), (1, an.wiring.len()));
    assert!((p.length_done - w.length).abs() < 0.01);
    assert!(p.fraction() > 0.0);
    assert_eq!(status(&prj, &w), Status::Done);

    // The wire gets another colour in the schematic: it has to be checked again.
    let mut changed = w.clone();
    changed.color = "VT".into();
    assert_eq!(status(&prj, &changed), Status::Changed);
    assert_eq!(progress(&prj, std::slice::from_ref(&changed), None).fraction(), 0.0);

    set_mark(&mut prj, &w, Some(Mark::Problem), "too short");
    assert_eq!(prj.wiring_marks.len(), 1);
    assert_eq!(status(&prj, &w), Status::Problem);
    let an2 = openecraft_analysis::checked_analysis(&prj);
    assert!(an2.issues.iter().any(|i| i.message().contains("too short")));

    set_mark(&mut prj, &w, None, "");
    assert!(prj.wiring_marks.is_empty());
}

#[test]
fn a_wire_changed_after_its_first_end_is_reported() {
    let mut prj = demo_project();
    let w = openecraft_analysis::checked_analysis(&prj).wiring[0].clone();
    set_state(&mut prj, &w, State::End(Side::From), "").unwrap();
    let said = |prj: &_| openecraft_analysis::checked_analysis(prj).issues.iter().filter(|i| i.message().contains("after one end of it was connected")).count();
    assert_eq!(said(&prj), 0);
    prj.wiring_marks[0].color = "other".into();
    assert_eq!(said(&prj), 1);
}
