use super::*;
use crate::model::DeviceData;
use crate::panel::{Enclosure, ItemKind, PanelItem};
use crate::parts::{FnKind, FunctionTemplate};

fn project() -> Project {
    let mut prj = Project { next_id: 100, ..Default::default() };
    let breaker = FunctionTemplate { kind: FnKind::Breaker3, ..Default::default() };
    prj.parts.push(Part { number: "VFD".into(), group: "Drives".into(), subgroup: "Frequency converter".into(), ..Default::default() });
    prj.parts.push(Part { number: "CB".into(), group: "Safety devices".into(), subgroup: "Circuit breaker".into(), functions: vec![breaker], ..Default::default() });
    prj.parts.push(Part { number: "RAIL".into(), group: "Mounting".into(), subgroup: "Mounting rail".into(), ..Default::default() });
    prj.parts.push(Part { number: "AUX".into(), group: "Relays, contactors".into(), accessory: true, ..Default::default() });
    prj.layout.enclosures.push(Enclosure { id: 2, name: "+CAB1".into(), ..Default::default() });
    prj
}

#[test]
fn a_part_becomes_a_device_with_the_letters_of_its_definition() {
    let (mut prj, db) = (project(), PartsDb::default());
    assert_eq!(create(&mut prj, &db, 0, "VFD", None).as_deref(), Ok("+CAB1-T1"));
    assert_eq!(create(&mut prj, &db, 0, "VFD", None).as_deref(), Ok("+CAB1-T2"));
    assert_eq!(create(&mut prj, &db, 0, "CB", None).as_deref(), Ok("+CAB1-Q1"));
    assert_eq!(prj.devices["+CAB1-Q1"].parts[0].number, "CB");
    // Tagged as the devices that are in the enclosure.
    prj.layout.enclosures[0].items.push(PanelItem { id: 3, kind: ItemKind::Device, tag: "=A1-U2-K7".into(), ..Default::default() });
    assert_eq!(create(&mut prj, &db, 0, "VFD", None).as_deref(), Ok("=A1-T1"));
    assert_eq!(create(&mut prj, &db, 0, "VFD", Some(" -T9 ")).as_deref(), Ok("-T9"));
}

#[test]
fn what_is_no_device_or_exists_is_refused() {
    let (mut prj, db) = (project(), PartsDb::default());
    prj.devices.insert("-T1".into(), DeviceData::default());
    let before = prj.to_json();
    for (number, tag) in [("RAIL", None), ("AUX", None), ("NONE", None), ("VFD", Some("-T1"))] {
        assert!(create(&mut prj, &db, 0, number, tag).is_err(), "{number}");
    }
    assert_eq!(prj.to_json(), before);
}
