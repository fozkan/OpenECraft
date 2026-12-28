use super::*;
use crate::model::PartRef;
use crate::parts::{Component, Part, PartRole};

fn row(number: &str, id: u64, role: PartRole, accessory_of: u64) -> PartRef {
    PartRef { number: number.into(), count: 1, total: true, id, role, accessory_of, ..Default::default() }
}

/// An accessory is a row of its own, an accessory of an accessory too, each with its own id; a
/// device left out of the bill of materials is left out of the bill of parts.
#[test]
fn accessories_are_rows_and_excluded_devices_are_left_out() {
    let mut prj = Project::default();
    prj.parts.push(Part { number: "T.K".into(), components: vec![Component { number: "T.COIL".into(), quantity: 1.0 }], ..Default::default() });
    prj.devices.entry("-K1".into()).or_default().parts = vec![row("T.K", 11, PartRole::Further, 0), row("T.AUX", 12, PartRole::Accessory, 11), row("T.SEAL", 13, PartRole::Accessory, 12)];
    prj.devices.entry("-K2".into()).or_default().parts = vec![row("T.K", 21, PartRole::Further, 0)];
    prj.devices.entry("-K2".into()).or_default().values.insert("device.exclude_from_bom".into(), "true".into());
    prj.sync_device_ids();
    let rows = bill_of_parts(&prj, &Index::build(&prj), Scope::Project);
    let got: Vec<(&str, u64, &str, usize)> = rows.iter().map(|r| (r.tag.as_str(), r.row, r.part.as_str(), r.within.len())).collect();
    assert_eq!(got, [("-K1", 11, "T.K", 0), ("-K1", 11, "T.COIL", 1), ("-K1", 12, "T.AUX", 0), ("-K1", 13, "T.SEAL", 0)]);
    assert!(bill_of_parts(&prj, &Index::build(&prj), Scope::Devices(&["-K2".to_string()])).is_empty());
}
