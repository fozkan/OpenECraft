use openecraft_core::analysis::Analysis;
use openecraft_core::harness::*;
// uses of the module
use openecraft_core::model::Project;

use openecraft_core::netlist::pin_designation;

use std::collections::BTreeSet;

use openecraft_core::model::harness::{End, FixingKind, PartKind, ProtectionKind};
use openecraft_core::sample::demo_project;

#[test]
fn wire_diameters() {
    assert!((outer_diameter("1.5 mm²") - 2.96).abs() < 0.01);
    assert!(outer_diameter("2.5") > outer_diameter("0.75"));
}

#[test]
fn only_the_assigned_connections_belong_to_the_harness() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let door = ["-S1", "-S2", "-S3", "-S4", "-P1", "-P2"];
    let ws = wires(&prj, &an, "-WH1");
    // Every harness wire has a door device at one end ...
    assert!(ws.iter().all(|w| door.contains(&w.from.0.as_str()) || door.contains(&w.to.0.as_str())));
    // ... while other connections of the same potential sections stay outside.
    let section_mates = an
        .connections
        .iter()
        .filter(|c| c.harness.is_empty())
        .filter(|c| an.connections.iter().any(|d| d.harness == "-WH1" && (d.a == c.a || d.b == c.a || d.a == c.b || d.b == c.b)))
        .count();
    assert!(section_mates > 0, "the demo has connections next to harness wires that are not in the harness");
}

#[test]
fn assignment_by_selected_wires() {
    let mut prj = demo_project();
    for h in &mut prj.harnesses {
        h.wires.clear();
        h.lines.clear();
    }
    let an = Analysis::build(&prj);
    // The wires of one connection that lies on a single page.
    let ci = an.connections.iter().position(|c| c.a.page == c.b.page).unwrap();
    let c = an.connections[ci].clone();
    let page = c.a.page;
    let sel: BTreeSet<u64> = prj.pages[page].wires.iter().map(|w| w.id).collect();
    let found = connections_at(&prj, &an, page, &sel);
    assert!(found.contains(&ci));
    // No wires selected: no connection.
    assert!(connections_at(&prj, &an, page, &BTreeSet::new()).is_empty());
    let (a, b) = (pin_designation(&prj, c.a), pin_designation(&prj, c.b));
    assert_eq!(openecraft_core::netlist::keys_of(&prj, &[(b, a)]), vec![Some(c.key)], "found by its designations in either order");
    assign(&mut prj, c.key, "-WH1");
    assert_eq!(of(&prj, c.key), "-WH1");
    let an = Analysis::build(&prj);
    assert_eq!(an.connections.iter().filter(|c| c.harness == "-WH1").count(), 1);
    // The connections of a wire: those of its potential section.
    let wire = prj.pages[page].wires[0].id;
    assert!(!connections_of_wire(&an, wire).is_empty());
    assign(&mut prj, c.key, "");
    assert_eq!(of(&prj, c.key), "");
}

#[test]
fn wires_carry_potential_and_cable() {
    let mut prj = demo_project();
    openecraft_core::testkit::with_cable(&mut prj);
    let an = Analysis::build(&prj);
    let ws = wires(&prj, &an, "-WH1");
    assert!(ws.iter().all(|w| !w.net.is_empty()));
    let w = ws.iter().find(|w| w.cable == "-W77").unwrap();
    assert_eq!(w.core, "1");
}

#[test]
fn end_treatment_of_wire_ends() {
    let mut prj = demo_project();
    prj.layout.ferrules = true;
    let mut h = prj.harnesses[0].clone();
    // Device ends get ferrules by the cross-section, unless the harness says otherwise.
    let (terminal, seal, strip) = end_parts(&prj, &h, "-S1", "13", "1.5 mm²");
    assert_eq!((terminal.as_str(), seal.as_str(), strip), ("GEN.FER-1.5", "", 8.0));
    h.ends.push(End { device: "-S1".into(), terminal: "RING-M4".into(), ..Default::default() });
    h.ends.push(End { device: "-S1".into(), pin: "14".into(), terminal: "CRIMP".into(), seal: "SEAL".into(), strip: 4.0, ..Default::default() });
    assert_eq!(end_parts(&prj, &h, "-S1", "13", "1.5 mm²").0, "RING-M4");
    assert_eq!(end_parts(&prj, &h, "-S1", "14", "1.5 mm²"), ("CRIMP".into(), "SEAL".into(), 4.0));
    assert_eq!(end_of(&h, "-S2", "1"), None);
}

#[test]
fn kinds_have_keys() {
    for k in ProtectionKind::ALL {
        assert_eq!(ProtectionKind::from_key(k.key()), Some(k));
        assert!(!k.title().is_empty());
    }
    for k in FixingKind::ALL {
        assert_eq!(FixingKind::from_key(k.key()), Some(k));
        assert!(!k.title().is_empty());
    }
    for k in PartKind::ALL {
        assert_eq!(PartKind::from_key(k.key()), Some(k));
    }
    assert_eq!(ProtectionKind::from_key("glue"), None);
}

#[test]
fn stored_topology_gives_the_lengths_of_field_wires() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let before = wires(&prj, &an, "-WH1");
    topology::store(&mut prj, &an, "-WH1").unwrap();
    // Stretch every segment: the field wires get longer, the routed ones keep their length.
    for s in &mut prj.harnesses[0].segments {
        s.length = 5000.0;
    }
    let after = wires(&prj, &Analysis::build(&prj), "-WH1");
    assert_eq!(before.len(), after.len());
    for (a, b) in before.iter().zip(&after) {
        if b.routed {
            assert_eq!(a.length, b.length);
        }
    }
    assert!(after.iter().any(|w| !w.routed && w.length >= 5000.0), "{after:?}");
}

#[test]
fn assigned_connections_stay_when_pages_are_reordered() {
    let mut prj = demo_project();
    let pairs = |prj: &Project| {
        let an = Analysis::build(prj);
        an.connections.iter().map(|c| key(&pin_designation(prj, c.a), &pin_designation(prj, c.b))).collect::<Vec<_>>()
    };
    // While the assignments match the schematic order they change nothing.
    let mut free = prj.clone();
    free.harnesses.clear();
    assert_eq!(pairs(&prj), pairs(&free));
    let before = wires(&prj, &Analysis::build(&prj), "-WH1").len();
    // The control circuit moves behind the other pages: its points come later in the
    // schematic order, the harness wires stay.
    let at = prj.pages.len() - 1;
    openecraft_core::ops::move_page(&mut prj, 2, at);
    let an = Analysis::build(&prj);
    assert!(stale(&prj, &an).is_empty());
    assert_eq!(wires(&prj, &an, "-WH1").len(), before);
    let s = openecraft_core::sections::add(&mut prj, 0, "");
    openecraft_core::sections::move_page(&mut prj, 1, s).unwrap();
    let an = Analysis::build(&prj);
    assert!(stale(&prj, &an).is_empty() && an.issues.iter().all(|i| !i.message().starts_with("Harness")));
    // Without the harness the connections follow the new order.
    let mut free = prj.clone();
    free.harnesses.clear();
    assert_ne!(pairs(&prj), pairs(&free));
}
