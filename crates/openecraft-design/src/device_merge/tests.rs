use super::*;
use crate::geom::p;
use crate::model::PartRef;

/// -K1 and -K2, each a coil with a part and values, -S1 with a contact only.
fn project() -> Project {
    let mut prj = Project::new_default();
    let mut add = |tag: &str, sym: &str, pins: [&str; 2], y: f32| {
        let id = prj.new_id();
        prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), tag: tag.into(), pins: pins.map(String::from).to_vec(), pos: p(60.0, y), ..Default::default() });
    };
    add("-K1", "coil", ["A1", "A2"], 40.0);
    add("-K2", "coil", ["A1", "A2"], 80.0);
    add("-S1", "no", ["13", "14"], 120.0);
    for (tag, part, description) in [("-K1", "P.1", "Pump"), ("-K2", "P.2", "Fan")] {
        let d = prj.devices.entry(tag.into()).or_default();
        d.parts.push(PartRef { number: part.into(), ..Default::default() });
        d.description = description.into();
    }
    for (tag, text) in [("-K1", "from one"), ("-K2", "from two")] {
        properties::put(&mut prj, &properties::Object::Device(tag.into()), "device.note", text);
    }
    prj
}

#[test]
fn what_both_devices_have_is_listed() {
    let prj = project();
    let found = conflicts(&prj, "-K1", "-K2");
    let values: Vec<_> = found.iter().filter_map(|c| match c { Conflict::Value { key, kept, dropped, .. } => Some((key.as_str(), kept.as_str(), dropped.as_str())), _ => None }).collect();
    assert_eq!(values, [("device.description", "Fan", "Pump"), ("device.note", "from two", "from one")]);
    assert!(found.contains(&Conflict::MainPart { kept: "P.2".into(), added: "P.1".into() }));
    assert!(found.contains(&Conflict::MainFunctions { count: 2 }));
    assert!(found.contains(&Conflict::ConnectionPoints { designations: vec!["A1".into(), "A2".into()] }));
    assert_eq!(conflicts(&prj, "-S1", "-K1"), [], "a contact joins its coil");
}

#[test]
fn a_function_kept_unplaced_joins_too() {
    let mut prj = project();
    let coil = prj.pages[0].symbols.iter().find(|s| s.tag == "-K1").unwrap().id;
    let before = conflicts(&prj, "-K1", "-K2");
    placement_ops::unplace(&mut prj, coil).unwrap();
    assert_eq!(conflicts(&prj, "-K1", "-K2"), before);
    merge(&mut prj, "-K1", "-K2", &[]).unwrap();
    assert_eq!(prj.unplaced_functions().map(|s| (s.id, s.tag.as_str())).collect::<Vec<_>>(), [(coil, "-K2")]);
}

#[test]
fn a_value_chosen_is_taken_from_the_device_that_joins() {
    let mut prj = project();
    merge(&mut prj, "-K1", "-K2", &["device.note".into()]).unwrap();
    assert_eq!((value(&prj, "-K2", DESCRIPTION).as_deref(), value(&prj, "-K2", "device.note").as_deref()), (Some("Fan"), Some("from one")));
    let mut prj = project();
    merge(&mut prj, "-K1", "-K2", &[DESCRIPTION.into()]).unwrap();
    assert_eq!((value(&prj, "-K2", DESCRIPTION).as_deref(), value(&prj, "-K2", "device.note").as_deref()), (Some("Pump"), Some("from two")));
    assert!(!prj.devices.contains_key("-K1"));
}

#[test]
fn a_property_without_a_conflict_is_refused() {
    let mut prj = project();
    let before = prj.to_json();
    assert!(merge(&mut prj, "-K1", "-K2", &["device.nothing".into()]).is_err());
    assert_eq!(prj.to_json(), before);
}
