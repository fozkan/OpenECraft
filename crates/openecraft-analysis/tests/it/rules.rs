use openecraft_core::rules::*;
use openecraft_core::parts::FnKind;
use openecraft_core::testkit::Kit;

use openecraft_core::model::*;
use openecraft_core::issue::Severity;

/// Two motors whose PE terminals are connected by a wire of the given colour.
fn pe_wire(color: &str) -> Kit {
    let mut k = Kit::new();
    let pe = k.sym("pot_pe", 100.0, 20.0, "", "PE");
    let m1 = k.sym("motor3", 76.0, 60.0, "-M1", "");
    let m2 = k.sym("motor3", 136.0, 90.0, "-M2", "");
    k.wire((pe, ""), (m1, "PE"));
    let w = k.wire((m1, "PE"), (m2, "PE"));
    k.prj.pages[0].wires.iter_mut().filter(|x| x.id == w || x.id == w - 1).for_each(|x| x.color = color.into());
    k.part("-M1", FnKind::Motor3, "U1 V1 W1 PE", |p| p.certificates = "CE, UL".into());
    k
}

fn verify_kit(k: &Kit) -> Vec<CheckResult> {
    let an = openecraft_analysis::checked_analysis(&k.prj);
    verify(&k.prj, &an.connections)
}

#[test]
fn customer_rule_sets() {
    let mut k = pe_wire("GNYE");
    k.prj.electrical.rule_sets.push(RuleSet {
        name: "ACME plant".into(),
        active: true,
        checks: vec![
            Check::new(Scope::Part, &[], ("manufacturer", Op::OneOf, "Siemens, Phoenix"), Level::Error, "Only approved manufacturers"),
            Check::new(Scope::Part, &[("certificates", Op::NotEmpty, "")], ("certificates", Op::Contains, "UL"), Level::Warning, "UL"),
            Check::new(Scope::Project, &[], ("prop:Plant", Op::NotEmpty, ""), Level::Info, "Plant code"),
        ],
        ..Default::default()
    });
    let r = verify_kit(&k);
    assert_eq!(r.iter().map(|r| (r.checked, r.failed.len())).collect::<Vec<_>>(), [(1, 1), (1, 0), (1, 1)]);
    k.prj.info.properties.insert("Plant".into(), "P7".into());
    assert!(verify_kit(&k)[2].failed.is_empty());
    let an = openecraft_analysis::checked_analysis(&k.prj);
    assert!(an.issues.iter().any(|i| i.severity == Severity::Error && i.message().ends_with(": Only approved manufacturers (ACME plant)")));

    // Exchange as JSON: a list or a single rule set.
    let json = export(&k.prj.electrical.rule_sets);
    assert_eq!(import(&json).unwrap(), k.prj.electrical.rule_sets);
    let single = serde_json::to_string(&k.prj.electrical.rule_sets[0]).unwrap();
    assert_eq!(import(&single).unwrap().len(), 1);
    assert!(import("{ nonsense").unwrap_err().starts_with("Not a valid rule set file"));
}

#[test]
fn minimum_cross_sections() {
    let mut k = Kit::new();
    let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
    let e1 = k.sym("heater", 100.0, 40.0, "-E1", "");
    let e2 = k.sym("heater", 140.0, 60.0, "-E2", "");
    k.wire((l1, ""), (e1, "1"));
    let w = k.wire((e1, "1"), (e2, "1"));
    k.prj.pages[0].wires.iter_mut().filter(|x| x.id == w).for_each(|x| x.cross_section = "1.5 mm²".into());
    let issues = |k: &Kit| openecraft_analysis::checked_analysis(&k.prj).issues.into_iter().map(|i| i.message()).filter(|m| m.contains("power circuits")).collect::<Vec<_>>();
    assert!(issues(&k).is_empty());
    k.prj.electrical.standards.push("ul508a".into());
    // Between two locations it is 14 AWG, within one 16 AWG may do (its load is a matter of the sizing).
    assert!(issues(&k).is_empty());
    let set = |k: &mut Kit, cs: &str| k.prj.pages[0].wires.iter_mut().filter(|x| x.id == w).for_each(|x| x.cross_section = cs.into());
    set(&mut k, "0.5 mm²");
    assert_eq!(issues(&k), ["-E1:1 – -E2:1: cross-section 0.5 mm² below the 18 AWG of power circuits (NFPA 79:2024, 12.6.1.1 to 12.6.1.2)"]);
    set(&mut k, "16 AWG");
    let tag = |k: &mut Kit, id: u64, tag: &str| k.prj.pages[0].symbols.iter_mut().find(|s| s.id == id).unwrap().tag = tag.into();
    // Without a location it decides nothing.
    let all: Vec<String> = openecraft_analysis::checked_analysis(&k.prj).issues.into_iter().map(|i| i.message()).collect();
    assert!(all.iter().any(|m| m.starts_with("Smallest size not verified for 1 conductors (-E1:1 – -E2:1 and others)")), "{all:?}");
    tag(&mut k, e1, "+A1-E1");
    tag(&mut k, e2, "+A2-E2");
    assert_eq!(issues(&k), ["+A1-E1:1 – +A2-E2:1: cross-section 16 AWG below the 14 AWG of power circuits (NFPA 79:2024, 12.6.1)"]);
    set(&mut k, "14 AWG");
    assert!(issues(&k).is_empty());
}

#[test]
fn verification_against_a_standard() {
    let mut k = pe_wire("GN");
    assert!(verify_kit(&k).is_empty());
    k.prj.electrical.standards.push("iec60204-1".into());
    let r = verify_kit(&k);
    let pe = r.iter().find(|r| r.check.message.contains("green-yellow")).unwrap();
    assert_eq!((pe.set.as_str(), pe.checked, pe.failed.len()), ("IEC 60204-1", 1, 1));
    assert_eq!(pe.failed[0].label, "-M1:PE – -M2:PE");
    // -M2 has no part.
    let parts = r.iter().find(|r| r.check.scope == Scope::Device).unwrap();
    assert_eq!(parts.failed.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(), ["-M2"]);
    let an = openecraft_analysis::checked_analysis(&k.prj);
    assert!(an.issues.iter().any(|i| i.severity == Severity::Warning && i.message() == "-M1:PE – -M2:PE: Protective conductors must be green-yellow (IEC 60204-1, 13.2.2) (IEC 60204-1)"));
    assert!(!an.report(&k.prj, ReportKind::Verification).unwrap().rows.is_empty());
    let k = {
        let mut k = pe_wire("GNYE");
        k.prj.electrical.standards.push("iec60204-1".into());
        k
    };
    assert!(verify_kit(&k).iter().find(|r| r.check.message.contains("green-yellow")).unwrap().failed.is_empty());
}

/// -F1 → a chain of position switches → an input of the PLC each: 22 AWG is right for inputs, also on the
/// wire that feeds the switches; below 26 AWG the chain is told once, not at each piece.
#[test]
fn the_feed_of_sensors_is_part_of_the_inputs() {
    let mut k = Kit::new();
    k.prj.electrical.standards.push("nfpa79".into());
    k.prj.pages[0].location = "A1".into();
    let f = k.sym("cb1", 60.0, 40.0, "-F1", "");
    let mut before = (f, "2".to_string());
    for n in 0..4 {
        let x = 100.0 + 40.0 * n as f32;
        let (b, a) = (k.sym("limit", x, 60.0, &format!("-B{n}"), ""), k.sym("plc_in", x, 100.0, &format!("-A{n}"), "I0.0"));
        let pins = |k: &Kit, id: u64| k.prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap().pins.clone();
        let (contact, input) = (pins(&k, b), pins(&k, a));
        k.wire((before.0, &before.1), (b, &contact[0]));
        k.wire((b, &contact[1]), (a, &input[0]));
        before = (b, contact[0].clone());
    }
    let below = |k: &Kit| openecraft_analysis::checked_analysis(&k.prj).issues.into_iter().map(|i| i.message()).filter(|m| m.contains("(NFPA 79:2024, 12.6")).collect::<Vec<_>>();
    k.prj.pages[0].wires.iter_mut().for_each(|w| w.cross_section = "22 AWG".into());
    assert_eq!(below(&k), [""; 0]);
    k.prj.pages[0].wires.iter_mut().for_each(|w| w.cross_section = "28 AWG".into());
    let all = below(&k);
    assert!(all.len() == 5 && all.iter().all(|m| m.contains("electronic inputs and outputs")), "the chain and four inputs: {all:?}");
}
