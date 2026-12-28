use super::*;
use openecraft_core::compare::changes::Kind;
use openecraft_core::model::{DeviceData, TextItem};
use openecraft_core::sample::demo_project;

#[test]
fn a_project_verified_against_itself_has_nothing_new() {
    let prj = demo_project();
    let v = verify_incoming(&prj, &prj);
    assert!(v.changes.is_empty() && v.new_findings.is_empty(), "{:?} {:?}", v.changes, v.new_findings);
    assert!(v.passed());
}

#[test]
fn an_incoming_project_is_verified_against_its_reference() {
    let reference = demo_project();
    let mut incoming = reference.clone();
    // An edit, data without a device and a repeated id, and a page name used twice (a check finding).
    let edited = incoming.pages[1].symbols[0].id;
    incoming.pages[1].symbols[0].function_text = "incoming".into();
    incoming.devices.insert("-Q99".into(), DeviceData { description: "gone".into(), ..Default::default() });
    incoming.pages[2].texts.push(TextItem { id: edited, text: "dup".into(), ..Default::default() });
    let name = incoming.pages[1].name.clone();
    incoming.pages[2].name = name;
    let before = incoming.clone();

    let v = verify_incoming(&incoming, &reference);
    assert_eq!(incoming, before);
    assert!(v.changes.iter().any(|c| c.id == Some(edited) && c.kind == Kind::Changed && c.new == "incoming"), "{:?}", v.changes);
    assert!(v.changes.iter().any(|c| c.object == "Device" && c.name == "-Q99" && c.kind == Kind::Added), "{:?}", v.changes);
    let data = |s: &str| v.data.findings.iter().any(|f| f.message.contains(s));
    assert!(data("more than once") && data("-Q99"), "{:?}", v.data.findings);
    assert!(!v.new_findings.is_empty());
    // Only findings the reference does not have are new.
    let known: BTreeSet<String> = crate::checked_analysis(&reference).issues.iter().map(Issue::finding_key).collect();
    assert!(!known.is_empty() && v.new_findings.iter().all(|i| !known.contains(&i.finding_key())));
    assert!(!v.passed());
}

/// Roadmap 2.25: a job can end the verification between any two steps, and without a reference nothing is known.
#[test]
fn a_verification_by_steps_can_be_ended_and_needs_no_reference() {
    let prj = demo_project();
    let asked = std::cell::Cell::new(0);
    let run = |end: usize, reference: Option<&Project>| {
        asked.set(0);
        verify_incoming_by_steps(&prj, reference, Vec::new(), &|| {
            asked.set(asked.get() + 1);
            asked.get() != end
        })
    };
    let whole = run(0, None).unwrap();
    assert_eq!(whole.new_findings.len(), crate::checked_analysis(&prj).issues.len());
    assert!(!whole.new_findings.is_empty());
    assert!(run(0, Some(&prj)).unwrap().new_findings.is_empty());
    let steps = asked.get();
    assert!(steps >= 4 && run(1, None).is_none() && asked.get() == 1 && run(steps, None).is_none());
    assert!(share_ids(&prj, &prj) && !share_ids(&prj, &Project::default()));
}
