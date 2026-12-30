use super::*;

fn pt(x: f32, y: f32) -> P {
    P { x, y }
}

/// A page with a symbol and a rectangle that share the id 7 (as after a merge, before
/// Verify › Repair) and a second symbol 8.
fn page_with_a_shared_id() -> Page {
    let mut page = Page::default();
    page.symbols.push(SymbolInst { id: 7, sym: "coil".into(), pos: pt(10.0, 10.0), ..Default::default() });
    page.symbols.push(SymbolInst { id: 8, sym: "coil".into(), pos: pt(50.0, 10.0), ..Default::default() });
    page.graphics_mut().shapes_mut().push(Shape { id: 7, a: pt(0.0, 0.0), b: pt(20.0, 20.0), ..Default::default() });
    page
}

#[test]
fn a_selection_holds_drawn_items_by_the_ids_of_the_drawn_items() {
    let page = page_with_a_shared_id();
    assert!(!selects_drawn(&page, &BTreeSet::new()));
    assert!(!selects_drawn(&page, &BTreeSet::from([8])));
    assert!(selects_drawn(&page, &BTreeSet::from([7])));
    assert!(selects_drawn(&page, &BTreeSet::from([7, 8])));
    assert!(!selects_drawn(&Page::default(), &BTreeSet::from([7])));
}

#[test]
fn a_shape_sharing_its_id_with_a_symbol_is_moved_copied_and_deleted_with_it() {
    let mut page = page_with_a_shared_id();
    let sel = BTreeSet::from([7]);
    translate(&mut page, &sel, &[], pt(5.0, 0.0));
    let shape = &page.graphics().shapes()[0];
    assert_eq!((shape.a.x, shape.b.x), (5.0, 25.0));
    let clip = copy(&page, &sel);
    assert_eq!(clip.shapes.len(), 1);
    assert_eq!(clip.symbols.len(), 1);
    delete(&mut page, &sel);
    assert!(page.graphics().shapes().is_empty());
    assert_eq!(page.symbols.iter().map(|s| s.id).collect::<Vec<_>>(), vec![8]);
}

#[test]
fn moving_symbols_alone_leaves_the_drawn_items_where_they_are() {
    let mut page = page_with_a_shared_id();
    translate(&mut page, &BTreeSet::from([8]), &[], pt(5.0, 0.0));
    let shape = &page.graphics().shapes()[0];
    assert_eq!((shape.a.x, shape.b.x), (0.0, 20.0));
    let clip = copy(&page, &BTreeSet::from([8]));
    assert!(clip.shapes.is_empty());
}

#[test]
fn restack_steps_over_the_next_item_that_overlaps() {
    let symbols = Project::default().symbol_table();
    let mut page = Page::default();
    // 1, 3 and 4 lie on each other, 2 is far away.
    for (id, x) in [(1, 0.0), (2, 500.0), (3, 5.0), (4, 5.0)] {
        page.graphics_mut().shapes_mut().push(Shape { id, kind: ShapeKind::Rect, a: crate::geom::p(x, 0.0), b: crate::geom::p(x + 20.0, 20.0), ..Default::default() });
    }
    let order = |page: &Page| page.graphics().shapes().iter().map(|s| s.id).collect::<Vec<u64>>();
    assert_eq!(restack(&symbols, &mut page, &BTreeSet::from([1]), Order::Forward), 1);
    assert_eq!(order(&page), [2, 3, 1, 4], "over 3, not only over 2, which it does not touch");
    assert_eq!(restack(&symbols, &mut page, &BTreeSet::from([4]), Order::Backward), 1);
    assert_eq!(order(&page), [2, 3, 4, 1]);
    assert_eq!(restack(&symbols, &mut page, &BTreeSet::from([1]), Order::Forward), 0, "already over all it touches");
    assert_eq!(restack(&symbols, &mut page, &BTreeSet::from([2]), Order::Forward), 0, "touches nothing");
    assert_eq!(order(&page), [2, 3, 4, 1]);
}

#[test]
fn restack_brings_placements_to_the_front_or_back_of_their_kind() {
    let symbols = Project::default().symbol_table();
    let mut page = Page::default();
    for id in 1..=3 {
        page.symbols.push(SymbolInst { id, sym: "coil".into(), ..Default::default() });
    }
    page.texts.push(TextItem { id: 4, ..Default::default() });
    page.texts.push(TextItem { id: 5, ..Default::default() });
    page.graphics_mut().shapes_mut().push(Shape { id: 6, ..Default::default() });
    page.graphics_mut().shapes_mut().push(Shape { id: 7, ..Default::default() });
    let order = |page: &Page| -> (Vec<u64>, Vec<u64>, Vec<u64>) {
        (page.symbols.iter().map(|s| s.id).collect(), page.texts.iter().map(|t| t.id).collect(), page.graphics().shapes().iter().map(|s| s.id).collect())
    };
    assert_eq!(restack(&symbols, &mut page, &BTreeSet::from([1, 4, 6]), Order::Front), 3);
    assert_eq!(order(&page), (vec![2, 3, 1], vec![5, 4], vec![7, 6]));
    assert_eq!(restack(&symbols, &mut page, &BTreeSet::from([3, 6]), Order::Back), 2);
    assert_eq!(order(&page), (vec![3, 2, 1], vec![5, 4], vec![6, 7]));
    assert_eq!(restack(&symbols, &mut page, &BTreeSet::from([99]), Order::Front), 0, "no such item, nothing moves");
    assert_eq!(order(&page), (vec![3, 2, 1], vec![5, 4], vec![6, 7]));
    assert_eq!(restack(&symbols, &mut page, &BTreeSet::from([1]), Order::Front), 0, "already in front, nothing moves");
    assert_eq!(order(&page), (vec![3, 2, 1], vec![5, 4], vec![6, 7]));
}

/// Plan 2.29, PR 3c: a clip or macro written before the shield rows brings the shields of its cables onto the rows.
#[test]
fn an_older_clip_brings_the_shields_of_its_cables() {
    let mut prj = Project::default();
    let mut clip = Clip::default();
    clip.wires.push(Wire { id: 1, a: pt(0.0, 0.0), b: pt(20.0, 0.0), cable: "-W99".into(), ..Default::default() });
    clip.cables.push(serde_json::from_str(r#"{"id": 2, "tag": "-W99", "shielded": true, "shield_ends": "First"}"#).unwrap());
    paste(&mut prj, 0, &clip, pt(40.0, 40.0));
    assert_eq!(prj.cables.len(), 1);
    let cable = &prj.cables[0];
    assert_eq!((cable.is_shielded(), cable.shield_ends().key(), cable.shields.len()), (true, "first", 1));
    assert!(cable.extra.get("shielded").is_none());
}

/// A symbol `user:a` with the points 1 (left) and 2 (right), each on a wire from above, and the symbol
/// `user:b` with `pins` to exchange it for.
fn two_wired_points(pins: [(f32, &str); 2]) -> Project {
    use crate::symlib::{UserPin, UserSymbol};
    let mut prj = Project::default();
    for (key, pins) in [("user:a", [(0.0, "1"), (8.0, "2")]), ("user:b", pins)] {
        let pins = pins.map(|(x, label)| UserPin { pos: pt(x, -8.0), label: label.into(), ..Default::default() });
        prj.symbols.push(UserSymbol { key: key.into(), pins: pins.into(), ..Default::default() });
    }
    prj.pages[0].symbols.push(SymbolInst { id: 1, sym: "user:a".into(), pos: pt(100.0, 100.0), tag: "-A1".into(), pins: vec!["1".into(), "2".into()], ..Default::default() });
    for (id, x) in [(2, 100.0), (3, 108.0)] {
        prj.pages[0].wires.push(Wire { id, a: pt(x, 64.0), b: pt(x, 92.0), ..Default::default() });
    }
    prj.fix_next_id();
    prj
}

#[test]
fn a_replaced_symbol_keeps_its_wires_at_the_points_of_the_same_designation() {
    let mut prj = two_wired_points([(8.0, "2"), (0.0, "1")]);
    // Designations of its own go with the points they were given to.
    prj.pages[0].symbols[0].pins = vec!["13".into(), "14".into()];
    let wires = prj.pages[0].wires.clone();
    replace_symbol(&mut prj, 0, 1, "user:b").unwrap();
    assert_eq!(prj.pages[0].wires, wires, "the points lie where they were");
    let s = &prj.pages[0].symbols[0];
    assert_eq!((s.pins.clone(), s.point_id(0), s.point_id(1)), (vec!["14".to_string(), "13".to_string()], 2, 1));

    // Other designations: the points follow in their order.
    let mut prj = two_wired_points([(8.0, "3"), (0.0, "1")]);
    replace_symbol(&mut prj, 0, 1, "user:b").unwrap();
    assert_eq!(prj.pages[0].symbols[0].pins, ["1", "2"]);
}

/// A macro made before the keys of imported DXF symbols had their prefix names the symbol the project has (#2156).
#[test]
fn a_macro_with_the_older_key_of_a_dxf_symbol_places_the_repaired_one() {
    let mut prj = Project::default();
    prj.symbols.push(crate::symlib::UserSymbol { key: crate::symlib::dxf_keys::block_key("DEMO"), ..Default::default() });
    let mut clip = Clip::new();
    clip.symbols.push(SymbolInst { id: 1, sym: "dxf_demo".into(), ..Default::default() });
    paste(&mut prj, 0, &clip, pt(40.0, 40.0));
    assert_eq!(prj.pages[0].symbols[0].sym, "user:dxf:demo");
    assert_eq!(prj.symbols.len(), 1);
}

#[test]
fn the_offered_replacements_have_no_more_points_and_none_is_retired() {
    use crate::symlib::{UserPin, UserSymbol};
    let mut prj = Project::default();
    for (key, points, retired) in [("user:one", 1, false), ("user:two", 2, false), ("user:old", 2, true)] {
        let pins = (0..points).map(|i| UserPin { pos: pt(0.0, 8.0 * i as f32), label: format!("{}", i + 1), ..Default::default() }).collect();
        prj.symbols.push(UserSymbol { key: key.into(), func: crate::symbols::Func::Aux(crate::symbols::ContactKind::No), pins, retired, ..Default::default() });
    }
    prj.pages[0].symbols.push(SymbolInst { id: 1, sym: "no".into(), tag: "-K1".into(), pins: vec!["13".into(), "14".into()], ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 2, sym: "co".into(), tag: "-K1".into(), ..Default::default() });
    let offered = |ids: &[u64]| replacements(&prj, 0, ids);
    let keys: Vec<String> = offered(&[1]).into_iter().map(|r| r.key).collect();
    assert!(["nc", "user:one", "user:two"].iter().all(|k| keys.iter().any(|x| x == k)), "{keys:?}");
    assert!(!keys.iter().any(|k| k == "co" || k == "user:old"), "{keys:?}");
    assert!(offered(&[1]).iter().all(|r| r.pins <= 2));
    assert!(offered(&[1, 2]).iter().all(|r| r.pins <= 2), "the one with the fewest points decides");
    assert!(offered(&[2]).iter().any(|r| r.key == "no"), "fewer points are offered");
    let category = |key: &str| offered(&[1]).into_iter().find(|r| r.key == key).unwrap().same_category;
    assert!(category("nc") && category("user:two") && !category("coil"));
    // A retired symbol that is named is taken, and drawn as any other.
    replace_symbol(&mut prj, 0, 1, "user:old").unwrap();
    assert!(prj.symbol(&prj.pages[0].symbols[0].sym).is_some());
}

#[test]
fn a_pasted_definition_leaves_a_retired_symbol_retired_and_makes_no_second_one() {
    use crate::symlib::UserSymbol;
    let plain = UserSymbol { key: "user:a".into(), name: "A".into(), ..Default::default() };
    let mut prj = Project::default();
    prj.symbols.push(UserSymbol { retired: true, ..plain.clone() });
    assert_eq!(merge_symbol_definitions(&mut prj, std::slice::from_ref(&plain)), ["user:a"]);
    assert_eq!((prj.symbols.len(), prj.symbols[0].retired), (1, true));
    // One the project lacks comes as the other project has it.
    let mut other = Project::default();
    merge_symbol_definitions(&mut other, &prj.symbols);
    assert!(other.symbols[0].retired);
    // A copy to change is offered again.
    prj.pages[0].symbols.push(SymbolInst { id: 1, sym: "user:a".into(), tag: "-K1".into(), ..Default::default() });
    let copy = copy_symbol_to_project(&mut prj, 0, &[1]).unwrap();
    assert!(!prj.symbols.iter().find(|u| u.key == copy).unwrap().retired);
}

#[test]
fn a_pasted_definition_that_differs_keeps_its_own_retired_state() {
    use crate::symlib::UserSymbol;
    for retired in [true, false] {
        let mut prj = Project::default();
        prj.symbols.push(UserSymbol { key: "user:a".into(), name: "A".into(), retired, ..Default::default() });
        let changed = UserSymbol { key: "user:a".into(), name: "A, second revision".into(), retired: !retired, ..Default::default() };
        assert_eq!(merge_symbol_definitions(&mut prj, std::slice::from_ref(&changed)), ["user:a_import_1"]);
        assert_eq!((prj.symbols[0].retired, prj.symbols[1].retired), (retired, !retired));
        // Pasted again it is the one already there, retired or not since.
        prj.symbols[1].retired = retired;
        assert_eq!(merge_symbol_definitions(&mut prj, &[changed]), ["user:a_import_1"]);
        assert_eq!((prj.symbols.len(), prj.symbols[1].retired), (2, retired));
    }
}

#[test]
fn the_replacements_of_many_placements_are_found_at_once() {
    use crate::symlib::{UserPin, UserSymbol};
    let mut prj = Project::default();
    for i in 0..300 {
        let pins = (0..2).map(|p| UserPin { pos: pt(0.0, 8.0 * p as f32), label: format!("{}", p + 1), ..Default::default() }).collect();
        prj.symbols.push(UserSymbol { key: format!("user:{i}"), func: Func::Aux(ContactKind::No), pins, ..Default::default() });
    }
    prj.pages[0].symbols = (1..=2000).map(|id| SymbolInst { id, sym: "user:299".into(), tag: format!("-K{id}"), ..Default::default() }).collect();
    let placed: Vec<(usize, u64)> = (1..=2000).map(|id| (0, id)).collect();
    let started = std::time::Instant::now();
    let offered = replacements_for(&prj, &placed);
    let took = started.elapsed();
    assert_eq!(offered.iter().filter(|r| r.same_category && r.key.starts_with("user:")).count(), 299);
    assert!(took < openecraft_base::timing::limit(std::time::Duration::from_millis(500)), "{took:?}");
}

/// A page with the box `-A1`, the coil `-A1-K1` with its contact and the terminal `-A1-X1:1` in it.
fn nested_devices() -> Project {
    let mut prj = Project::default();
    crate::device_boxes::add_box(&mut prj, 0, pt(40.0, 40.0), pt(120.0, 120.0), "-A1", "").unwrap();
    for (id, sym, tag, label) in [(901, "coil", "-A1-K1", ""), (902, "no", "-A1-K1", ""), (903, "terminal", "-A1-X1", "1")] {
        let pos = pt(60.0 + 16.0 * (id - 901) as f32, 80.0);
        prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), pos, tag: tag.into(), label: label.into(), ..Default::default() });
    }
    prj.fix_next_id();
    prj
}

/// The tags of the symbols pasted from the page with the symbols `of` of it (all: none given).
fn tags_of_copy(prj: &mut Project, of: &[u64]) -> Vec<String> {
    let sel: BTreeSet<u64> = prj.pages[0].symbols.iter().map(|s| s.id).filter(|id| of.is_empty() || of.contains(id)).collect();
    let clip = copy_with_data(prj, 0, &sel);
    let ids = paste(prj, 0, &clip, pt(200.0, 40.0));
    prj.pages[0].symbols.iter().filter(|s| ids.contains(&s.id)).map(|s| s.tag.clone()).collect()
}

#[test]
fn a_copied_device_takes_the_devices_nested_in_it_along() {
    let mut prj = nested_devices();
    // Data of the nested device comes to its copy.
    prj.devices.entry("-A1-K1".into()).or_default().description = "Pump".into();
    let first = prj.pages[0].symbols.clone();
    assert_eq!(tags_of_copy(&mut prj, &[]), ["-A2", "-A2-K1", "-A2-K1", "-A2-X1"]);
    assert_eq!(prj.devices["-A2-K1"].description, "Pump");
    assert_eq!(prj.pages[0].symbols[..4], first[..], "the copied ones stay as they are");

    // A number whose nested devices are there already is left out.
    let mut prj = nested_devices();
    prj.pages[0].symbols.push(SymbolInst { id: 950, sym: "coil".into(), pos: pt(20.0, 20.0), tag: "-A2-K1".into(), ..Default::default() });
    let device_box = prj.pages[0].symbols[0].id;
    assert_eq!(tags_of_copy(&mut prj, &[device_box, 901]), ["-A3", "-A3-K1"]);
}

#[test]
fn a_nested_device_copied_alone_stays_in_its_device() {
    let mut prj = nested_devices();
    assert_eq!(tags_of_copy(&mut prj, &[901, 902]), ["-A1-K2", "-A1-K2"]);
    assert_eq!(tags_of_copy(&mut prj, &[901]), ["-A1-K3"]);
    // Into a project without them the tags stay.
    let from = nested_devices();
    let all = from.pages[0].symbols.iter().map(|s| s.id).collect();
    let mut empty = Project::default();
    let ids = paste(&mut empty, 0, &copy_with_data(&from, 0, &all), pt(40.0, 40.0));
    assert_eq!(empty.pages[0].symbols.iter().filter(|s| ids.contains(&s.id)).map(|s| s.tag.as_str()).collect::<Vec<_>>(), ["-A1", "-A1-K1", "-A1-K1", "-A1-X1"]);
}
