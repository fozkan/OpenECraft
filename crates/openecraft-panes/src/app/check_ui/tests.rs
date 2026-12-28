use super::super::testkit::click;
use super::*;

#[test]
fn a_click_on_a_message_asks_the_window_to_show_its_object() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    session.wait_opened(&plugins);
    session.analysis.issues = vec![Issue::plain(Severity::Error, "A message of the test", Some((1, 7)))];
    let (views, mut st, rev) = (PaneViews::default(), CheckUi::default(), session.history.rev);
    let ctx = egui::Context::default();
    let out = click(&ctx, "A message of the test", egui::Modifiers::NONE, &mut |ui| {
        st.update(&mut session, &plugins, &views);
        check_pane(&mut session, &plugins, &mut st, &BTreeSet::new(), "user", ui)
    });
    assert_eq!(out.jump, Some((1, 7)));
    assert!(out.errors.is_empty() && out.csv.is_none() && !out.show_layout && out.ask.is_none());
    assert_eq!(session.history.rev, rev);
}

/// Roadmap F13.9: a run over three faulty parts lists one finding each, one marked done stays it in the next run, the
/// tree marks the others and a click names the part to open.
#[test]
fn the_findings_of_faulty_parts_are_marked_accepted_and_opened() {
    use openecraft_core::parts::{portal::Lifecycle, Part};
    let part = |number: &str| Part { number: number.into(), description: "Contactor".into(), manufacturer: "ACME".into(), ..Default::default() };
    let parts = vec![
        part("ACME.GOOD"),
        Part { erp_number: "100".into(), ..part("ACME.ERP-1") },
        Part { width: -5.0, ..part("ACME.WIDTH") },
        Part { lifecycle: Lifecycle::Discontinued, successor: "ACME.GOOD".into(), ..part("ACME.OLD") },
        Part { erp_number: "100".into(), ..part("ACME.ERP-2") },
    ];
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::model::Project { parts, ..Default::default() }, None);
    session.wait_opened(&plugins);
    session.refresh(&plugins, true);
    let found = |s: &Session| s.analysis.issues.iter().filter(|i| !i.parts.is_empty()).map(|i| (i.message(), i.accepted)).collect::<BTreeSet<_>>();
    let (erp, width, old) = ("The parts ACME.ERP-1, ACME.ERP-2 have the same ERP number 100", "Part ACME.WIDTH: the width -5 is not plausible", "Part ACME.OLD is discontinued, successor ACME.GOOD");
    assert_eq!(found(&session), [erp, width, old].map(|m| (m.to_string(), false)).into());

    // The done flag is the acceptance of the message: it holds in the next run, also when the value is another one.
    let issue = session.analysis.issues.iter().find(|i| i.message() == width).unwrap().clone();
    check_step(&mut session, &plugins, Step::Accept { issue, on: true, note: String::new(), user: "user".into(), date: "2026-12-27".into() }).unwrap();
    edit_copy(&mut session, "set_width", |prj| {
        prj.parts[2].width = -6.0;
        Ok(())
    })
    .unwrap();
    session.refresh(&plugins, true);
    let width = "Part ACME.WIDTH: the width -6 is not plausible";
    assert_eq!(found(&session), [(erp.to_string(), false), (width.to_string(), true), (old.to_string(), false)].into());

    let marks = crate::parts_ui::part_marks(&session.analysis.issues);
    assert_eq!(marks.keys().map(String::as_str).collect::<Vec<_>>(), ["ACME.ERP-1", "ACME.ERP-2", "ACME.OLD"]);
    assert_eq!(marks["ACME.OLD"], (Severity::Warning, vec![old.to_string()]));

    let (views, mut st, ctx) = (PaneViews::default(), CheckUi::default(), egui::Context::default());
    let out = click(&ctx, old, egui::Modifiers::NONE, &mut |ui| {
        st.update(&mut session, &plugins, &views);
        check_pane(&mut session, &plugins, &mut st, &BTreeSet::new(), "user", ui)
    });
    assert_eq!((out.part.as_deref(), out.jump), (Some("ACME.OLD"), None));

    // The check scheme of the project switches the check off.
    check_step(&mut session, &plugins, Step::Check("part_properties".into(), false)).unwrap();
    session.refresh(&plugins, true);
    assert!(!found(&session).iter().any(|(m, _)| m == width));
}
