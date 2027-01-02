use super::*;
use crate::model::{Page, PageKind, SymbolInst};
use crate::panel::Enclosure;

fn connection(a: PinRef, b: PinRef) -> Connection {
    Connection {
        key: Default::default(),
        net: String::new(),
        potential: String::new(),
        a,
        b,
        color: String::new(),
        cross_section: String::new(),
        wire_type: String::new(),
        number: String::new(),
        cable: String::new(),
        core: String::new(),
        harness: String::new(),
        joint: "",
        wires: Vec::new().into(),
        part: String::new(),
        length: 0.0,
        description: String::new(),
        feedthroughs: Vec::new(),
        planned: false,
        route_traced: false,
    }
}

/// Four contactors, -K1 to -K3 in the cabinet and -K4 in another one, and the connections given by their numbers.
fn project(pairs: &[(usize, usize)]) -> (Project, Vec<Connection>) {
    let symbols = (1..=4).map(|n| SymbolInst { id: n, tag: format!("-K{n}"), ..Default::default() }).collect();
    let mut page = Page::new(1, "1", "", PageKind::Schematic);
    page.symbols = symbols;
    let mut prj = Project { pages: vec![page].into(), ..Default::default() };
    let item = |n: u64| PanelItem { id: 10 + n, kind: ItemKind::Device, tag: format!("-K{n}"), x: 100.0 * n as f32, y: 50.0, w: 40.0, h: 80.0, d: 60.0, ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 1, width: 600.0, height: 800.0, depth: 250.0, items: (1..=3).map(item).collect(), ..Default::default() });
    prj.layout.enclosures.push(Enclosure { id: 2, items: vec![item(4)], ..Default::default() });
    let pin = |n: usize| PinRef { page: 0, sym: n - 1, pin: 0 };
    let conns = pairs.iter().map(|&(a, b)| connection(pin(a), pin(b))).collect();
    (prj, conns)
}

fn found(prj: &Project, conns: &[Connection], moving: &[(u64, &str)]) -> Vec<(usize, f32)> {
    let moving: Vec<(u64, String)> = moving.iter().map(|(id, tag)| (*id, tag.to_string())).collect();
    partners(prj, conns, 0, &moving).iter().map(|q| (q.of, q.at.x)).collect()
}

#[test]
fn an_item_has_the_devices_it_is_connected_with_once() {
    let (prj, conns) = project(&[(1, 2), (2, 1), (3, 1), (2, 3), (1, 4), (1, 1)]);
    assert_eq!(found(&prj, &conns, &[(11, "-K1")]), [(0, 220.0), (0, 320.0)]);
    // What moves along is no partner; another enclosure is not shown.
    assert_eq!(found(&prj, &conns, &[(11, "-K1"), (12, "-K2")]), [(0, 320.0), (1, 320.0)]);
    assert!(found(&prj, &conns, &[]).is_empty());
    // A jumper is no wire, and a connection of pages that are gone is passed over.
    let (mut prj, mut conns) = project(&[(1, 2), (1, 3)]);
    conns[0].joint = "jumper";
    assert_eq!(found(&prj, &conns, &[(11, "-K1")]), [(0, 320.0)]);
    prj.pages.clear();
    assert!(found(&prj, &conns, &[(11, "-K1")]).is_empty());
}

#[test]
fn a_device_that_is_placed_has_them_by_its_tag() {
    let (mut prj, conns) = project(&[(1, 2), (1, 3), (2, 3)]);
    prj.layout.enclosures[0].items.remove(0);
    assert_eq!(found(&prj, &conns, &[(0, "-K1")]), [(0, 220.0), (0, 320.0)]);
    // Two of a row are not connected with each other before they are placed.
    prj.layout.enclosures[0].items.remove(0);
    assert_eq!(found(&prj, &conns, &[(0, "-K1"), (0, "-K2")]), [(0, 320.0), (1, 320.0)]);
}
