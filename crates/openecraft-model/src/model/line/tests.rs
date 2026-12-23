use super::*;

fn cable() -> Cable {
    Cable { id: 1, tag: "-W1".into(), cores: "BN BK GNYE".into(), ..Default::default() }
}

#[test]
fn a_row_is_made_only_for_a_core_of_the_cable() {
    let mut c = cable();
    assert!(c.core_row_mut("BU", || 9).is_none());
    assert_eq!(c.core_row_mut(" BK ", || 9).map(|r| r.id), Some(9));
    assert_eq!(c.core_row_mut("BK", || 10).map(|r| r.id), Some(9));
    assert_eq!(c.core_rows.len(), 1);
}

#[test]
fn renamed_designations_keep_their_rows() {
    let mut c = cable();
    let key: ConnectionKey = "5:0-6:1".parse().unwrap();
    c.core_row_mut("BK", || 9).unwrap().connection = Some(key);
    let old = c.core_list();
    c.cores = "1 2 GNYE".into();
    c.rename_core_rows(&old);
    assert_eq!((c.core_rows[0].id, c.core_rows[0].name.as_str()), (9, "2"));
    assert_eq!(c.core_of(key).map(|r| r.id), Some(9));
}

#[test]
fn a_copy_takes_new_ids_and_carries_no_connection() {
    let mut c = cable();
    c.core_row_mut("BN", || 9).unwrap().connection = Some("5:0-6:1".parse().unwrap());
    c.shields.push(Shield { id: 11, extent: ShieldExtent::Group, cores: vec![9], ..Default::default() });
    let mut next = 100;
    let copy = c.copied(|| {
        next += 1;
        next
    });
    assert_eq!((copy.id, copy.core_rows[0].id, copy.core_rows[0].connection, copy.shields[0].id, copy.shields[0].cores.clone()), (101, 102, None, 103, vec![102]));
}

#[test]
fn rows_and_shields_survive_a_round_trip() {
    let mut c = cable();
    c.core_row_mut("GNYE", || 9).unwrap().spare = true;
    c.core_row_mut("BN", || 10).unwrap().connection = Some("5:0-6:1".parse().unwrap());
    c.shields.push(Shield { id: 11, name: "S1".into(), extent: ShieldExtent::Group, cores: vec![10] });
    let text = serde_json::to_string(&c).unwrap();
    assert!(text.contains("\"connection\":\"5:0-6:1\"") && text.contains("\"extent\":\"group\""), "{text}");
    assert_eq!(serde_json::from_str::<Cable>(&text).unwrap(), c);
    assert!(!serde_json::to_string(&cable()).unwrap().contains("core_rows"));
}

#[test]
fn renewed_ids_keep_group_shields_and_a_core_whose_end_has_no_new_id_is_freed() {
    let mut c = cable();
    c.core_row_mut("BN", || 9).unwrap().connection = "5:0-6:1".parse().ok();
    c.core_row_mut("BK", || 10).unwrap().connection = "5:1-7:0".parse().ok();
    c.shields.push(Shield { id: 11, extent: ShieldExtent::Group, cores: vec![9, 10], ..Default::default() });
    let mut next = 100;
    c.renew_ids(|id| id != 10, || {
        next += 1;
        next
    });
    assert_eq!((c.core_rows[0].id, c.core_rows[1].id, c.shields[0].id, c.shields[0].cores.clone()), (101, 10, 102, vec![101, 10]));
    assert_eq!(c.row_ids().collect::<Vec<_>>(), [101, 10, 102]);
    c.remap_connections(|id| [(5, 50), (6, 60)].into_iter().find(|(old, _)| *old == id).map(|(_, new)| new));
    assert_eq!(c.core_rows[0].connection, "50:0-60:1".parse::<ConnectionKey>().ok());
    assert_eq!(c.core_rows[1].connection, None, "symbol 7 has no new id");
}

#[test]
fn the_carried_connections_are_those_of_the_rows_of_listed_cores() {
    let mut c = cable();
    let (k1, k2): (ConnectionKey, ConnectionKey) = ("5:0-6:1".parse().unwrap(), "7:0-8:1".parse().unwrap());
    c.core_row_mut("BK", || 9).unwrap().connection = Some(k1);
    c.core_rows.push(Core { id: 10, name: "BU".into(), connection: Some(k2), spare: false });
    let cables = [c];
    let rows = carried(&cables, |_, _, _| true);
    assert_eq!(rows.get(&k1), Some(&("-W1", "BK")));
    assert_eq!(rows.get(&k2), None);
    assert!(carried(&cables, |_, core, key| (core, key) != ("BK", k1)).is_empty(), "a row out of date is left out");
}
