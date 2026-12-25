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
    c.shields.push(Shield { id: 11, name: "S1".into(), extent: ShieldExtent::Group, cores: vec![10], ..Default::default() });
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
    c.core_rows.push(Core { id: 10, name: "BU".into(), connection: Some(k2), ..Default::default() });
    let cables = [c];
    let rows = carried(&cables, |_, _, _| true);
    assert_eq!(rows.get(&k1), Some(&("-W1", "BK")));
    assert_eq!(rows.get(&k2), None);
    assert!(carried(&cables, |_, core, key| (core, key) != ("BK", k1)).is_empty(), "a row out of date is left out");
}

#[test]
fn the_overall_shield_row_decides_and_otherwise_the_type_does() {
    let mut c = Cable { cable_type: "LiYCY 4x0.5".into(), ..cable() };
    assert!(c.is_shielded());
    // A group shield is no overall one: the type still tells.
    c.shields.push(Shield { id: 11, extent: ShieldExtent::Group, ..Default::default() });
    assert!(c.is_shielded());
    c.set_shielded(false, || 12);
    assert!(!c.is_shielded());
    assert_eq!((c.shields.len(), c.shields[1].extent), (2, ShieldExtent::None));
    c.set_shielded(true, || 13);
    assert_eq!((c.shields.len(), c.shields[1].id, c.shields[1].extent), (2, 12, ShieldExtent::All));
    assert!(c.is_shielded());
}

#[test]
fn the_shield_ends_are_those_of_the_overall_shield_row() {
    let mut c = Cable { cable_type: "LiYCY 4x0.5".into(), ..cable() };
    assert_eq!(c.shield_ends(), ShieldEnds::Both);
    c.set_shield_ends(ShieldEnds::Both, || 11);
    assert!(c.shields.is_empty());
    c.set_shield_ends(ShieldEnds::First, || 11);
    assert_eq!((c.shield_ends(), c.shields[0].extent), (ShieldEnds::First, ShieldExtent::All));
    // Switched off and on, the shield keeps its ends.
    c.set_shielded(false, || 12);
    c.set_shielded(true, || 12);
    assert_eq!((c.shields.len(), c.shield_ends()), (1, ShieldEnds::First));
    // On a cable without a shield the ends keep it without one.
    let mut plain = cable();
    plain.set_shield_ends(ShieldEnds::Second, || 21);
    assert_eq!((plain.is_shielded(), plain.shield_ends()), (false, ShieldEnds::Second));
}

#[test]
fn the_shield_fields_of_an_older_file_move_onto_the_rows() {
    let read = |json: &str| serde_json::from_str::<Cable>(json).unwrap();
    let mut ids = 100..;
    let mut c = read(r#"{"id": 1, "tag": "-W1", "cable_type": "LiYCY 4x0.5", "shielded": false, "shield_ends": "First"}"#);
    assert!(c.migrate_shield(|| ids.next().unwrap()));
    assert!(c.extra.is_empty());
    assert_eq!((c.is_shielded(), c.shield_ends(), c.shields.len()), (false, ShieldEnds::First, 1));
    // Moved, the cable writes rows only and moves nothing a second time.
    let saved = serde_json::to_string(&c).unwrap();
    assert!(!saved.contains("shielded") && !saved.contains("shield_ends"), "{saved}");
    let mut again = read(&saved);
    assert!(!again.migrate_shield(|| ids.next().unwrap()));
    assert_eq!(serde_json::to_string(&again).unwrap(), saved);
    // Ends of a cable its type shields go on a row over all cores; a cable without them gets none.
    let mut typed = read(r#"{"id": 2, "tag": "-W2", "cable_type": "LiYCY", "shield_ends": "Second"}"#);
    typed.migrate_shield(|| ids.next().unwrap());
    assert_eq!((typed.is_shielded(), typed.shield_ends(), typed.shields[0].extent), (true, ShieldEnds::Second, ShieldExtent::All));
    let mut set = read(r#"{"id": 3, "tag": "-W3", "shielded": true}"#);
    set.migrate_shield(|| ids.next().unwrap());
    assert_eq!((set.is_shielded(), set.shield_ends()), (true, ShieldEnds::Both));
    let mut plain = read(r#"{"id": 4, "tag": "-W4", "values": {}}"#);
    assert!(!plain.migrate_shield(|| ids.next().unwrap()) && plain.shields.is_empty());
}

/// Plan 2.29, PR 5: a row whose designation a shorter part lacks takes a free one and keeps its
/// connection and values, which are saved only when set.
#[test]
fn a_row_whose_designation_is_gone_takes_a_free_one() {
    let mut c = cable();
    let key: ConnectionKey = "5:0-6:1".parse().unwrap();
    let row = c.core_row_mut("GNYE", || 9).unwrap();
    (row.connection, row.color, row.cross_section) = (Some(key), "GY".into(), "2.5 mm²".into());
    c.core_row_mut("BN", || 10).unwrap();
    c.cores = "BN BK".into();
    c.fit_core_rows();
    assert_eq!(c.core_of(key).map(|r| (r.id, r.name.as_str(), r.color.as_str())), Some((9, "BK", "GY")));
    let saved = serde_json::to_string(&c.core_rows[1]).unwrap();
    assert!(!saved.contains("color") && !saved.contains("cross_section"), "{saved}");
    assert_eq!(serde_json::from_str::<Core>(&serde_json::to_string(&c.core_rows[0]).unwrap()).unwrap(), c.core_rows[0]);
}

/// Plan 2.29, PR 4: the medium of a line is stored by its key and left out for a cable, so a file
/// of cables only is unchanged.
#[test]
fn the_medium_of_a_line_survives_a_round_trip_and_a_cable_writes_none() {
    let mut c = cable();
    assert!(!serde_json::to_string(&c).unwrap().contains("media"));
    c.media = LineMedia::Hose;
    let text = serde_json::to_string(&c).unwrap();
    assert!(text.contains("\"media\":\"hose\""), "{text}");
    assert_eq!(serde_json::from_str::<Cable>(&text).unwrap(), c);
    assert_eq!(LineMedia::ALL.map(|m| LineMedia::from_key(m.key())), LineMedia::ALL.map(Some));
    assert_eq!(LineMedia::ALL.map(LineMedia::is_fluid), [false, false, true, true, false]);
}
