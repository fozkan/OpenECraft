use super::*;

#[test]
fn rule_sets_tighten_the_limits() {
    let mut prj = Project::default();
    assert_eq!(limits(&prj), Limits::default());
    prj.electrical.standards = vec!["iec60204-1".into(), "ul508a".into()];
    let l = limits(&prj);
    assert_eq!((l.voltage_drop, l.min_cross_section_power, l.min_cross_section_control), (5.0, 2.08, 0.82));
    assert!(!l.shield_analog_cables);
    prj.electrical.rule_sets.push(RuleSet {
        name: "Customer".into(),
        active: true,
        limits: LimitOverrides { voltage_drop: Some(3.0), load_reserve: Some(20.0), shield_analog_cables: Some(true), ..Default::default() },
        ..Default::default()
    });
    let l = limits(&prj);
    assert_eq!((l.voltage_drop, l.load_reserve, l.usable(), l.shield_analog_cables), (3.0, 20.0, 0.8, true));
    // Inactive rule sets do not count.
    prj.electrical.rule_sets[0].active = false;
    assert_eq!(limits(&prj).voltage_drop, 5.0);
    assert!(library().iter().all(|r| !r.id.is_empty() && !r.name.is_empty()));
}

/// The set `ul508a` of older projects still brings the rules of NFPA 79, once.
#[test]
fn ul_508a_brings_the_rules_of_nfpa_79() {
    let ids = |standards: &[&str]| {
        let mut prj = Project::default();
        prj.electrical.standards = standards.iter().map(|s| s.to_string()).collect();
        active(&prj).into_iter().map(|r| r.id).collect::<Vec<_>>()
    };
    assert_eq!(ids(&["ul508a"]), ["nfpa79", "ul508a"]);
    assert_eq!(ids(&["ul508a", "nfpa79"]), ["nfpa79", "ul508a"]);
    assert_eq!(ids(&["nfpa79"]), ["nfpa79"]);
    // Blue for the ungrounded DC conductor, white with a blue stripe for the grounded one.
    let set = library().into_iter().find(|r| r.id == "nfpa79").unwrap();
    let passes = |kind: &str, color: &str| {
        let mut it = Item::default();
        it.set("kind", kind);
        it.set("color", color);
        set.checks.iter().filter(|c| c.when.iter().all(|w| w.holds(&it))).all(|c| c.require.holds(&it))
    };
    assert!(passes("DC+", "BU") && passes("DC-", "WHBU"));
    assert!(!passes("DC+", "WHBU") && !passes("DC-", "BU") && !passes("DC+", "RD"));
}

#[test]
fn conditions() {
    let mut it = Item::default();
    it.set("color", "gnye");
    it.set("cross_section", "1.5 mm²");
    let holds = |field: &str, op: Op, value: &str| Condition::new(field, op, value).holds(&it);
    assert!(holds("color", Op::OneOf, "BK, GNYE"));
    assert!(!holds("color", Op::NoneOf, "BK, GNYE"));
    assert!(holds("color", Op::Equals, "GNYE") && holds("color", Op::StartsWith, "GN") && holds("color", Op::Contains, "ny"));
    assert!(holds("cross_section", Op::AtLeast, "1.5") && !holds("cross_section", Op::AtLeast, "2.5 mm²"));
    assert!(holds("cross_section", Op::AtMost, "2.5"));
    assert!(holds("missing", Op::Empty, "") && !holds("missing", Op::NotEmpty, ""));
    assert!(!holds("missing", Op::AtLeast, "1"));
}

#[test]
fn enclosures_are_items_with_their_size_and_grid() {
    use crate::model::panel::{Enclosure, EnclosureKind};
    let mut prj = Project::default();
    prj.grid.operator = "de-avacon".into();
    prj.layout.enclosures.push(Enclosure { name: "+F1".into(), width: 800.0, height: 1100.0, depth: 210.0, ..Default::default() });
    prj.layout.enclosures.push(Enclosure { name: "Kitchen".into(), kind: EnclosureKind::Room, ..Default::default() });
    let items = items(&prj, &[], Scope::Enclosure);
    assert_eq!(items.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(), ["+F1"]);
    let it = &items[0];
    assert_eq!([it.get("height"), it.get("meter_places"), it.get("apz"), it.get("mountings"), it.get("grid_operator")], ["1100", "0", "no", "", "de-avacon"]);
    let check = Check::new(Scope::Enclosure, &[], ("height", Op::AtLeast, "1400"), Level::Warning, "Tall enough");
    assert!(!check.require.holds(it));
}

/// The power loss rule of IEC 61439-1 sees the mounting data and the value set at the devices (#1473).
#[test]
fn power_loss_rule_reads_every_place() {
    use crate::parts::{Part, PartRef};
    use crate::properties::{set, Object};
    let mut prj = Project::default();
    for number in ["TYPED", "TECH", "NONE"] {
        prj.parts.push(Part { number: number.into(), current: "5 A".into(), ..Default::default() });
    }
    prj.parts[0].mounting_data.power_loss = 13.0;
    prj.parts[1].tech_data = "Power loss: 3 W".into();
    for (tag, number) in [("-T1", "TYPED"), ("-F1", "TECH"), ("-A1", "NONE"), ("-A2", "NONE")] {
        prj.devices.insert(tag.into(), DeviceData { parts: vec![PartRef { number: number.into(), count: 1, ..Default::default() }], ..Default::default() });
    }
    let rule = library().into_iter().find(|r| r.id == "iec61439-1").unwrap().checks.remove(0);
    let missing = |prj: &Project| items(prj, &[], Scope::Part).into_iter().filter(|i| !rule.require.holds(i)).map(|i| i.label).collect::<Vec<_>>();
    assert_eq!(missing(&prj), ["NONE"]);
    prj.property_db.project_defaults.insert("device.power_loss".into(), "5".into());
    assert_eq!(missing(&prj), ["NONE"], "a default is no data of a device");
    prj.property_db.project_defaults.clear();
    set(&mut prj, &Object::Device("-A1".into()), "device.power_loss", "10").unwrap();
    assert_eq!(missing(&prj), ["NONE"], "one of its two devices has none");
    set(&mut prj, &Object::Device("-A2".into()), "device.power_loss", "10").unwrap();
    assert!(missing(&prj).is_empty());
}

/// Roadmap F08.5: a part only an area of a terminal strip has is one of the project too.
#[test]
fn the_part_of_an_area_is_checked_with_the_others() {
    let mut prj = Project::default();
    prj.parts.push(crate::parts::Part { number: "ACME.AREA".into(), ..Default::default() });
    prj.pages[0].symbols.push(crate::model::SymbolInst { id: 1, sym: "terminal".into(), tag: "-X1".into(), area_start: true, area_part: "ACME.AREA".into(), ..Default::default() });
    assert!(items(&prj, &[], Scope::Part).iter().any(|i| i.label == "ACME.AREA"));
}
