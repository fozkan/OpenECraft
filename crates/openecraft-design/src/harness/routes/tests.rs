use super::*;
use crate::model::harness::{Node, Place, Segment};
use crate::model::{Page, PageKind, SymbolInst};
use crate::netlist::{connection_key, PinRef};
use crate::panel::{Enclosure, ItemKind, PanelItem, DOOR_LOOP};
use std::sync::Arc;

/// A cabinet with -S1 and -S2 on the door and -K1 on the plate, their wires `-S1 – -S2` and `-S1 – -K1` in -WH1, whose
/// branch lies `depth` deep in the cabinet.
fn cabinet(depth: f32) -> (Project, Vec<Connection>) {
    let mut prj = Project::default();
    let item = |id: u64, tag: &str, face, x| PanelItem { id, kind: ItemKind::Device, tag: tag.into(), face, x, y: 300.0, w: 40.0, h: 40.0, d: 50.0, ..Default::default() };
    let items = vec![item(11, "-S1", Face::Door, 100.0), item(12, "-S2", Face::Door, 300.0), item(13, "-K1", Face::Plate, 300.0)];
    prj.layout.enclosures = vec![Enclosure { id: 9, name: "+A".into(), width: 600.0, height: 800.0, depth: 250.0, items, ..Default::default() }].into();
    let mut page = Page::new(1, "1", "", PageKind::Schematic);
    let tags = ["-S1", "-S2", "-S1", "-K1"];
    page.symbols = tags.iter().enumerate().map(|(i, t)| SymbolInst { id: 21 + i as u64, sym: "coil".into(), tag: (*t).into(), ..Default::default() }).collect();
    prj.pages = vec![page].into();
    let node = |id: u64, tag: &str, item: u64| Node { id, name: format!("N{id}"), pos: [200.0, 300.0, depth], connectors: if tag.is_empty() { vec![] } else { vec![tag.into()] }, item, ..Default::default() };
    let segment = |id: u64, from: u64| Segment { id, name: format!("S{id}"), start: Place::Id(from), end: Place::Id(4), ..Default::default() };
    prj.harnesses.push(Harness { id: 30, tag: "-WH1".into(), space: 9, nodes: vec![node(1, "-S1", 11), node(2, "-S2", 12), node(3, "-K1", 13), node(4, "", 0)], segments: vec![segment(41, 1), segment(42, 2), segment(43, 3)], ..Default::default() });
    let at = |sym: usize| PinRef { page: 0, sym, pin: 0 };
    let conn = |a: usize, b: usize| Connection {
        key: connection_key(&prj, at(a), at(b)),
        net: String::new(),
        potential: String::new(),
        a: at(a),
        b: at(b),
        color: String::new(),
        cross_section: "1.5".into(),
        wire_type: String::new(),
        number: b.to_string(),
        cable: String::new(),
        core: String::new(),
        harness: "-WH1".into(),
        joint: "",
        wires: Arc::new([]),
        route_traced: false,
    };
    let conns = vec![conn(0, 1), conn(2, 3)];
    (prj, conns)
}

/// What the length of each wire has beyond its way.
fn beyond(prj: &Project, conns: &[Connection]) -> Vec<f32> {
    let routes = all(prj, conns);
    conns.iter().map(|c| &routes[&c.key]).map(|b| b.length - topology::polyline_length(&b.points)).collect()
}

fn assert_near(found: &[f32], want: &[f32]) {
    assert!(found.len() == want.len() && found.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.1), "{found:?} instead of {want:?}");
}

#[test]
fn a_wire_has_one_loop_where_it_leaves_the_door() {
    // The branch hangs on the door, then in the cabinet: two wires over the hinge or back to the door have a loop for each time.
    let (prj, conns) = cabinet(235.0);
    assert_near(&beyond(&prj, &conns), &[0.0, DOOR_LOOP]);
    let (prj, conns) = cabinet(60.0);
    assert_near(&beyond(&prj, &conns), &[2.0 * DOOR_LOOP, DOOR_LOOP]);
}

#[test]
fn a_set_length_holds_the_loop_already() {
    let (mut prj, conns) = cabinet(235.0);
    let before = all(&prj, &conns)[&conns[1].key].clone();
    // Its last stretch is the segment from the branch to -K1, whose node stands at the connection point.
    let own = before.points.windows(2).last().map(|s| dist(s[0], s[1])).unwrap();
    prj.harnesses[0].segments[2].length = 700.0;
    let after = all(&prj, &conns)[&conns[1].key].length;
    assert_near(&[after], &[before.length - own - DOOR_LOOP + 700.0]);
}

#[test]
fn a_wire_without_a_way_is_left_to_the_panel() {
    let (mut prj, conns) = cabinet(235.0);
    prj.harnesses[0].nodes[1].connectors.clear();
    assert!(all(&prj, &conns).keys().eq([&conns[1].key]));
    prj.harnesses[0].segments[2].closed = true;
    assert!(all(&prj, &conns).is_empty());
    let (mut prj, conns) = cabinet(235.0);
    prj.harnesses[0].space = 0;
    assert!(all(&prj, &conns).is_empty());
}
