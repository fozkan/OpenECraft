use super::*;

fn wires(name: &str, prefix: &str) -> DesignationScheme {
    DesignationScheme { name: name.into(), wires: Some(WireNumbering { prefix: prefix.into(), ..Default::default() }), ..Default::default() }
}

#[test]
fn a_scheme_is_kept_by_its_name_and_taken_as_a_copy() {
    let mut prj = Project::default();
    set(&mut prj, wires("Power", "W")).unwrap();
    set(&mut prj, wires("Power", "P")).unwrap();
    assert_eq!(prj.designation_schemes, [wires("Power", "P")]);
    let scheme = prj.library_designation_scheme("Power").unwrap().clone();
    assert!(!scheme.in_use(&prj));
    take(&mut prj, &scheme).unwrap();
    assert!(scheme.in_use(&prj) && prj.device_tags.is_default());
    // The project numbers by its copy.
    set(&mut prj, wires("Power", "X")).unwrap();
    assert_eq!(prj.wire_numbering.prefix, "P");
    assert!(!prj.designation_schemes[0].in_use(&prj));
    remove(&mut prj, "Power").unwrap();
    assert!(prj.designation_schemes.is_empty() && remove(&mut prj, "Power").is_err());
}

#[test]
fn a_scheme_that_cannot_number_is_refused_and_changes_nothing() {
    let mut prj = Project::default();
    let refused = |prj: &mut Project, scheme: DesignationScheme| set(prj, scheme.clone()).is_err() && take(prj, &scheme).is_err();
    assert!(refused(&mut prj, wires(" ", "W")));
    assert!(refused(&mut prj, DesignationScheme { wires: Some(WireNumbering { step: 0, ..Default::default() }), ..wires("Power", "W") }));
    let unread = DeviceTags { format: "letter &".into(), ..Default::default() };
    assert!(refused(&mut prj, DesignationScheme { devices: Some(unread), ..wires("Power", "W") }));
    // A filter alone is for runs.
    let filter = DesignationScheme { name: "Control".into(), filter: Some(ConnectionFilter::default()), ..Default::default() };
    set(&mut prj, filter.clone()).unwrap();
    assert!(take(&mut prj, &filter).is_err());
    assert_eq!((&prj.wire_numbering, prj.device_tags.is_default()), (&WireNumbering::default(), true));
}

#[test]
fn a_scheme_of_devices_keeps_the_wires_and_has_a_format_per_identifying_letter() {
    let mut prj = Project::default();
    prj.wire_numbering.prefix = "W".into();
    let tags = DeviceTags { by_format: true, letters: [("Q".to_string(), "letter & page & column".to_string())].into(), ..Default::default() };
    take(&mut prj, &DesignationScheme { name: "Tags".into(), devices: Some(tags.clone()), ..Default::default() }).unwrap();
    assert_eq!((prj.device_tags.format_of("Q"), &prj.device_tags), ("letter & page & column", &tags));
    assert_eq!(prj.wire_numbering.prefix, "W");
}

#[test]
fn a_run_by_name_takes_the_filter_of_the_scheme_or_that_of_its_wires() {
    let skip = ConnectionFilter { skip_kinds: vec![PotentialKind::Pe], ..Default::default() };
    let mut scheme = wires("Power", "W");
    scheme.wires.as_mut().unwrap().filter = skip.clone();
    assert_eq!(scheme.run_filter(), Some(&skip));
    scheme.filter = Some(ConnectionFilter::default());
    assert_eq!(scheme.run_filter(), Some(&ConnectionFilter::default()));
    assert_eq!(DesignationScheme::default().run_filter(), None);
}

/// The kinds left out stay where files written before have them, and a numbering without a filter is written as before.
#[test]
fn the_filter_is_written_beside_the_settings() {
    let old = serde_json::json!({ "scheme": "Sequential", "prefix": "W", "start": 5, "skip_kinds": ["Pe"] });
    let read: WireNumbering = serde_json::from_value(old.clone()).unwrap();
    assert_eq!((read.start, &read.filter), (5, &ConnectionFilter { skip_kinds: vec![PotentialKind::Pe], ..Default::default() }));
    assert_eq!(serde_json::to_value(&read).unwrap(), old);
    assert_eq!(serde_json::to_value(WireNumbering::default()).unwrap(), serde_json::json!({ "scheme": "Sequential", "prefix": "", "start": 1 }));
    let filter = ConnectionFilter { trades: Trade::ALL.into(), conductors: ConductorType::ALL.into(), ..Default::default() };
    let value = serde_json::to_value(&filter).unwrap();
    assert_eq!(value["trades"], serde_json::json!(Trade::ALL.map(Trade::key)));
    assert_eq!(value["conductors"], serde_json::json!(ConductorType::ALL.map(ConductorType::key)));
}

fn grouped(group: NumberGroup) -> WireNumbering {
    WireNumbering { groups: vec![group], ..Default::default() }
}

#[test]
fn a_group_is_written_with_what_it_has_and_read_again() {
    let plain = serde_json::to_value(grouped(NumberGroup::default())).unwrap();
    let group = serde_json::json!({ "by": "general", "extent": "connection", "scheme": "Sequential", "prefix": "", "start": 1 });
    assert_eq!(plain, serde_json::json!({ "scheme": "Sequential", "prefix": "", "start": 1, "groups": [group] }));
    let full = grouped(NumberGroup {
        name: "Inputs".into(),
        by: GroupBy::Device,
        device: Some(GroupDevice { id: 7, project: "p".into() }),
        group: "Safety".into(),
        filter: ConnectionFilter { trades: vec![Trade::Electrical], ..Default::default() },
        extent: Extent::Potential,
        sub: Some(SubCounter { scope: SubScope::Page, separator: "-".into() }),
        ..Default::default()
    });
    assert_eq!(serde_json::from_value::<WireNumbering>(serde_json::to_value(&full).unwrap()).unwrap(), full);
    assert_eq!(serde_json::to_value(GroupBy::ALL).unwrap(), serde_json::json!(GroupBy::ALL.map(GroupBy::key)));
    assert_eq!(serde_json::to_value(Extent::ALL).unwrap(), serde_json::json!(Extent::ALL.map(Extent::key)));
    assert_eq!(serde_json::to_value(SubScope::ALL).unwrap(), serde_json::json!(SubScope::ALL.map(SubScope::key)));
}

#[test]
fn a_group_that_cannot_number_is_refused() {
    let refused = |group: NumberGroup| grouped(group).check().is_err();
    assert!(!refused(NumberGroup::default()));
    assert!(refused(NumberGroup { step: 0, ..Default::default() }) && refused(NumberGroup { digits: 10, ..Default::default() }));
    assert!(refused(NumberGroup { by: GroupBy::Device, ..Default::default() }));
    assert!(refused(NumberGroup { by: GroupBy::Property, group: " ".into(), ..Default::default() }));
}

/// The devices of every project are counted from 1, so the same ID can be another device elsewhere.
#[test]
fn the_device_of_a_group_holds_in_its_project_only_and_goes_along_with_a_new_id() {
    let mut prj = Project::default();
    prj.names.insert("-A1".into(), 7);
    assert!(GroupDevice::of(&prj, "-A1").is_err(), "no project ID to tell it by");
    prj.info.id = "one".into();
    assert!(GroupDevice::of(&prj, "-A2").is_err());
    let device = GroupDevice::of(&prj, "-A1").unwrap();
    prj.wire_numbering = grouped(NumberGroup { by: GroupBy::Device, device: Some(device.clone()), ..Default::default() });
    let wires = Some(prj.wire_numbering.clone());
    set(&mut prj, DesignationScheme { name: "Cards".into(), wires, ..Default::default() }).unwrap();
    prj.names.rename("-A1", "-A5");
    assert_eq!(device.tag(&prj), Some("-A5"));

    let mut other = prj.clone();
    other.info.id = "two".into();
    assert_eq!((device.tag(&other), other.wire_numbering.without_device(&other).len()), (None, 1));

    // Saved as another project it keeps its devices.
    prj.set_id("three".into());
    let scheme = prj.designation_schemes[0].wires.clone().unwrap();
    assert!(prj.wire_numbering.without_device(&prj).is_empty() && scheme.without_device(&prj).is_empty());
}
