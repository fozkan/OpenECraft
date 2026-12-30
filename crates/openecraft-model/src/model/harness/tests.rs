use super::*;
use serde_json::json;

/// A harness as the files before format 2026.12.28 hold it: texts as IDs.
fn older() -> Value {
    json!({
        "id": 7, "tag": "-WH1",
        "nodes": [{ "id": "N1", "connectors": ["-X1"] }, { "id": "N2" }, { "id": "N2", "bend_radius": 5.0 }],
        "segments": [{ "id": "S1", "start": "N1", "end": "N2" }, { "id": "S2", "start": "N2", "end": "N9" }],
        "protections": [{ "id": "P1", "end": 1.0 }, { "id": "P2", "segment": "S2", "end": 1.0 }, { "id": "P3", "segment": "S99", "end": 1.0 }],
        "fixings": [{ "id": "F1", "segment": "S1", "location": 0.25 }],
        "parts": [{ "part": "LABEL", "node": "N1" }, { "part": "BAG" }],
    })
}

#[test]
fn the_texts_of_an_older_file_become_names_and_what_names_them_refers_by_id() {
    let h: Harness = serde_json::from_value(older()).unwrap();
    let names = |h: &Harness| h.nodes.iter().map(|n| n.name.clone()).chain(h.segments.iter().map(|s| s.name.clone())).collect::<Vec<_>>();
    assert_eq!(names(&h), ["N1", "N2", "N2", "S1", "S2"]);
    let ids: std::collections::BTreeSet<u64> = h.record_ids().collect();
    assert_eq!(ids.len(), 9, "each has its own, those with the same name too");
    // Of two with a name the first is meant, as before.
    assert_eq!((&h.segments[0].start, &h.segments[0].end), (&Place::Id(h.nodes[0].id), &Place::Id(h.nodes[1].id)));
    assert_eq!(h.segments[1].end, "N9".into(), "no such node: it keeps the text");
    let [all, one, gone] = &h.protections[..] else { panic!() };
    assert_eq!((&all.segment, &one.segment, &gone.segment), (&Place::Unset, &Place::Id(h.segments[1].id), &"S99".into()));
    assert_eq!(h.fixings[0].segment, Place::Id(h.segments[0].id));
    assert_eq!((&h.parts[0].node, &h.parts[1].node), (&Place::Id(h.nodes[0].id), &Place::Unset));
    // Opened twice, the same IDs; those of another harness differ.
    assert_eq!(serde_json::from_value::<Harness>(older()).unwrap(), h);
    let mut other = older();
    other["id"] = 8.into();
    assert!(serde_json::from_value::<Harness>(other).unwrap().record_ids().all(|id| !ids.contains(&id)));
    // Without an ID of their own two harnesses differ by their tags.
    let untold = |tag: &str| {
        let mut h = older();
        h["id"] = 0.into();
        h["tag"] = tag.into();
        serde_json::from_value::<Harness>(h).unwrap().record_ids().collect::<std::collections::BTreeSet<u64>>()
    };
    assert!(untold("-WH1").is_disjoint(&untold("-WH2")));
    // Written and read again it is the same.
    let written = serde_json::to_value(&h).unwrap();
    assert_eq!((&written["nodes"][0]["name"], &written["segments"][0]["start"], &written["protections"][0]["segment"]), (&json!("N1"), &json!(h.nodes[0].id), &json!("")));
    assert_eq!(serde_json::from_value::<Harness>(written).unwrap(), h);
}

#[test]
fn a_place_is_found_by_its_id_or_by_a_name_nothing_stored_has() {
    let rows = || [(5, "S1"), (6, "S2")].into_iter();
    assert_eq!((Place::Id(6).find(rows()), Place::Name("S1".into()).find(rows())), (Some(1), Some(0)));
    assert_eq!((Place::Id(9).find(rows()), Place::Unset.find(rows())), (None, None));
    assert_eq!((Place::Id(6).shown(rows()), Place::Id(9).shown(rows()), Place::Name("S9".into()).shown(rows())), ("S2".into(), "#9".into(), "S9".into()));
    assert_eq!((Place::of(0, "S1"), Place::of(5, "S1"), Place::of(0, "")), ("S1".into(), Place::Id(5), Place::Unset));
}

#[test]
fn without_its_topology_a_harness_names_segments_and_nodes_by_name() {
    let mut h: Harness = serde_json::from_value(older()).unwrap();
    h.segments.remove(0);
    h.drop_topology();
    assert!(h.nodes.is_empty() && h.segments.is_empty());
    assert_eq!((&h.protections[0].segment, &h.protections[1].segment, &h.parts[0].node), (&Place::Unset, &"S2".into(), &"N1".into()));
    // The segment of the clip was removed before: nothing takes its place.
    assert!(matches!(h.fixings[0].segment, Place::Id(_)));
}
