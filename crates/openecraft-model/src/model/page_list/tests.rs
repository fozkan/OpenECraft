use super::*;
use crate::model::{PageKind, Project, SymbolInst};

fn pages(n: u64) -> PageList {
    (1..=n)
        .map(|i| Page { symbols: vec![SymbolInst { id: 10_000 + i, tag: format!("-K{i}"), ..Default::default() }], ..Page::new(i, &i.to_string(), "", PageKind::Schematic) })
        .collect()
}

/// The places of the pages `a` and `b` do not share.
fn copied(a: &PageList, b: &PageList) -> Vec<usize> {
    assert_eq!(a.len(), b.len());
    (0..a.len()).filter(|&i| !Arc::ptr_eq(&a.as_arcs()[i], &b.as_arcs()[i])).collect()
}

#[test]
fn a_clone_of_a_project_copies_no_page_and_an_edit_copies_one() {
    let prj = Project { pages: pages(2000), ..Project::default() };
    let mut edited = prj.clone();
    assert_eq!(copied(&prj.pages, &edited.pages), Vec::<usize>::new());
    edited.pages[700].symbols[0].tag = "-F1".into();
    edited.pages[700].description = "again".into();
    assert_eq!(copied(&prj.pages, &edited.pages), [700]);
    assert_eq!((prj.pages[700].symbols[0].tag.as_str(), prj.pages[700].description.as_str()), ("-K701", ""));
    assert!(prj != edited);
}

#[test]
fn a_walk_that_picks_its_pages_copies_those_only() {
    let list = pages(9);
    let mut now = list.clone();
    now.iter_mut().find(|pg| pg.id == 4).unwrap().scale = 2.0;
    assert_eq!(copied(&list, &now), [3]);
    now.iter_mut().filter(|pg| pg.id > 7).for_each(|pg| pg.scale = 3.0);
    assert_eq!(copied(&list, &now), [3, 7, 8]);
    now.iter_mut().nth(5).unwrap().scale = 4.0;
    assert_eq!(copied(&list, &now), [3, 5, 7, 8]);
    assert!(now.iter_mut().find(|pg| pg.id == 99).is_none());
    now.reverse();
    now.swap(0, 8);
    now.retain(|pg| pg.id < 9);
    assert_eq!(now.iter().map(|pg| pg.id).collect::<Vec<_>>(), [1, 8, 7, 6, 5, 4, 3, 2]);
    assert!(Arc::ptr_eq(&list.as_arcs()[0], &now.as_arcs()[0]), "a page moved is no copy");
}

#[test]
fn an_update_keeps_the_pages_it_leaves_equal() {
    let list = pages(5);
    let mut now = list.clone();
    now.update(|pg| pg.symbols.iter_mut().filter(|s| s.tag == "-K2").for_each(|s| s.tag = "-K9".into()));
    assert_eq!(copied(&list, &now), [1]);
    assert_eq!(now[1].symbols[0].tag, "-K9");
}

#[test]
fn shared_pages_are_equal_without_a_look_at_them() {
    let mut list = pages(2);
    list[0].scale = f32::NAN;
    assert_eq!(list, list.clone());
    let copy: PageList = list.iter().cloned().collect();
    assert!(list != copy, "a value that is not equal to itself, in a page of its own");
    assert!(list != list.iter().take(1).cloned().collect());
}

#[test]
fn the_file_holds_the_pages_as_a_list() {
    let list = pages(3);
    let json = serde_json::to_string(&list).unwrap();
    assert_eq!(json, serde_json::to_string(&list.iter().cloned().collect::<Vec<Page>>()).unwrap());
    assert_eq!(serde_json::from_str::<PageList>(&json).unwrap(), list);
}

#[test]
fn binding_the_devices_copies_only_the_pages_it_changes() {
    let mut prj = Project { pages: pages(50), ..Project::default() };
    prj.sync_device_ids();
    let before = prj.clone();
    prj.sync_device_ids();
    prj.settle_device_refs();
    prj.bind_unbound_devices();
    assert_eq!(copied(&before.pages, &prj.pages), Vec::<usize>::new());
    let id = prj.names.remove("-K7").unwrap();
    prj.names.insert("-K70".into(), id);
    prj.settle_device_refs();
    assert_eq!(copied(&before.pages, &prj.pages), [6]);
    assert_eq!((prj.pages[6].symbols[0].tag.as_str(), prj.pages[6].symbols[0].device.0), ("-K70", id));
}

/// `page_settled` leaves out no page that still has a holder to bind or to name, whichever kind of holder it is.
#[test]
fn every_kind_of_holder_is_bound_and_named_on_a_page_of_its_own() {
    use crate::model::options::{Item, SwitchedOff};
    use crate::model::{Cable, CableDef, ConnDef, Wire};
    let symbol = SymbolInst { id: 101, tag: "-K1".into(), ..Default::default() };
    let mut cable_symbol = SymbolInst { id: 102, tag: "-W1".into(), ..Default::default() };
    cable_symbol.values.set_cable("-W1");
    let wire = Wire { id: 103, cable: "-W1".into(), ..Default::default() };
    let point = ConnDef { id: 104, cable: "-W1".into(), ..Default::default() };
    let line = CableDef { id: 105, cable: "-W1".into(), ..Default::default() };
    let off = |item: Item| Page { switched_off: vec![SwitchedOff { index: 0, item }], ..Default::default() };
    let kinds = [
        Page { symbols: vec![symbol.clone()], ..Default::default() },
        Page { symbols: vec![cable_symbol.clone()], ..Default::default() },
        Page { wires: vec![wire.clone()], ..Default::default() },
        Page { conn_defs: vec![point.clone()], ..Default::default() },
        Page { cable_defs: vec![line.clone()], ..Default::default() },
        off(Item::Symbol(Box::new(symbol))),
        off(Item::Symbol(Box::new(cable_symbol))),
        off(Item::Wire(Box::new(wire))),
        off(Item::ConnDef(point)),
        off(Item::CableDef(line)),
    ];
    for (kind, page) in kinds.into_iter().enumerate() {
        let mut prj = Project { pages: vec![Page { id: 1, ..page }].into(), cables: vec![Cable { id: 7, tag: "-W1".into(), ..Default::default() }], next_id: 1000, ..Project::default() };
        prj.names.insert("-K1".into(), 8);
        prj.bind_devices();
        let ids = prj.bound_ids();
        assert!(ids.contains(&7) || ids.contains(&8), "kind {kind} is bound: {ids:?}");
        let id = prj.names.remove("-K1").unwrap();
        prj.names.insert("-K2".into(), id);
        prj.cables[0].tag = "-W2".into();
        prj.settle_device_refs();
        assert_eq!(prj.bound_ids(), ids, "kind {kind} keeps its id");
        let text = serde_json::to_string(&prj.pages).unwrap();
        assert!(!text.contains("-K1") && !text.contains("-W1"), "kind {kind} takes the new name: {text}");
    }
}
