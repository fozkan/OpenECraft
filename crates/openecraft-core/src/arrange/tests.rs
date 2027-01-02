use super::*;
use crate::model::{DeviceData, PartRef, SymbolInst, TextItem, Wire};

fn page_with_coils() -> (Project, BTreeSet<u64>) {
    let mut prj = Project::default();
    let mut sel = BTreeSet::new();
    for (i, (x, y)) in [(40.0, 60.0), (100.0, 80.0), (120.0, 52.0)].into_iter().enumerate() {
        let id = prj.new_id();
        prj.pages[0].symbols.push(SymbolInst { id, sym: "coil".into(), pos: p(x, y), tag: format!("-K{}", i + 1), ..Default::default() });
        sel.insert(id);
    }
    (prj, sel)
}

#[test]
fn align_moves_items_and_their_wires() {
    let (mut prj, sel) = page_with_coils();
    let symbols = prj.symbol_table();
    // A wire ending on the top connection point of -K2.
    let k2 = prj.pages[0].symbols[1].clone();
    let top = symbols.get("coil").unwrap().pin_world(0, k2.pos, 0, false);
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a: top + p(0.0, -20.0), b: top, ..Default::default() });
    assert_eq!(align(&mut prj, 0, &sel, Align::Top), 2);
    let ys: Vec<f32> = prj.pages[0].symbols.iter().map(|s| s.pos.y).collect();
    assert_eq!(ys, [52.0, 52.0, 52.0]);
    let moved = prj.pages[0].symbols[1].pos;
    let new_top = symbols.get("coil").unwrap().pin_world(0, moved, 0, false);
    assert!(prj.pages[0].wires[0].b.same(new_top), "the wire end follows");

    assert_eq!(align(&mut prj, 0, &sel, Align::Left), 2);
    assert!(prj.pages[0].symbols.iter().all(|s| s.pos.x == 40.0));
    let w = &prj.pages[0].wires[0];
    assert_eq!(w.a.x, w.b.x, "the wire stays vertical");
    assert_eq!(align(&mut prj, 0, &sel, Align::Left), 0, "nothing left to do");
    let one: BTreeSet<u64> = sel.iter().take(1).copied().collect();
    assert_eq!(align(&mut prj, 0, &one, Align::Right), 0);
    assert_eq!(Align::from_code("Middle"), Some(Align::Middle));
    assert_eq!(Align::from_code("diagonal"), None);
}

#[test]
fn distribute_spaces_items_evenly() {
    let (mut prj, sel) = page_with_coils();
    assert_eq!(distribute(&mut prj, 0, &sel, true), 1);
    let xs: Vec<f32> = prj.pages[0].symbols.iter().map(|s| s.pos.x).collect();
    assert_eq!(xs, [40.0, 80.0, 120.0]);
    // Texts are moved without snapping.
    let id = prj.new_id();
    prj.pages[0].texts.push(TextItem { id, pos: p(10.0, 10.0), text: "a".into(), ..Default::default() });
    let mut both = sel.clone();
    both.insert(id);
    assert_eq!(align(&mut prj, 0, &both, Align::Bottom), 3, "the lowest item stays");
}

#[test]
fn multiple_copies_get_new_tags() {
    let (mut prj, sel) = page_with_coils();
    let first: BTreeSet<u64> = sel.iter().take(1).copied().collect();
    let ids = multiple_copy(&mut prj, 0, &first, 3, p(0.0, 40.0));
    assert_eq!(ids.len(), 3);
    let copies: Vec<&SymbolInst> = prj.pages[0].symbols.iter().filter(|s| ids.contains(&s.id)).collect();
    let ys: Vec<f32> = copies.iter().map(|s| s.pos.y).collect();
    assert_eq!(ys, [100.0, 140.0, 180.0]);
    let tags: BTreeSet<&str> = copies.iter().map(|s| s.tag.as_str()).collect();
    assert_eq!(tags.len(), 3, "every copy is a device of its own");
    assert!(!tags.contains("-K1"));
    assert!(multiple_copy(&mut prj, 0, &BTreeSet::new(), 2, p(10.0, 0.0)).is_empty());
}

/// #850: every copy is a device with the parts of the original.
#[test]
fn multiple_copies_keep_the_parts() {
    let (mut prj, sel) = page_with_coils();
    let first: BTreeSet<u64> = sel.iter().take(1).copied().collect();
    let tag = prj.pages[0].symbols.iter().find(|s| first.contains(&s.id)).unwrap().tag.clone();
    let parts = vec![PartRef { number: "X.1".into(), count: 1, total: false, ..Default::default() }];
    prj.devices.insert(tag, DeviceData { parts: parts.clone(), ..Default::default() });
    let ids = multiple_copy(&mut prj, 0, &first, 2, p(0.0, 40.0));
    for s in prj.pages[0].symbols.iter().filter(|s| ids.contains(&s.id)) {
        assert_eq!(prj.devices.get(&s.tag).map(|d| PartRef::materials(&d.parts)), Some(PartRef::materials(&parts)), "{}", s.tag);
    }
}

/// Review of #863: copies of a contact without its coil bring no parts.
#[test]
fn multiple_copies_of_a_contact_bring_no_parts() {
    let (mut prj, _) = page_with_coils();
    let id = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id, sym: "no".into(), pos: p(200.0, 60.0), tag: "-K1".into(), ..Default::default() });
    let parts = vec![PartRef { number: "X.1".into(), count: 1, total: false, ..Default::default() }];
    prj.devices.insert("-K1".into(), DeviceData { parts: parts.clone(), ..Default::default() });
    let ids = multiple_copy(&mut prj, 0, &BTreeSet::from([id]), 2, p(0.0, 40.0));
    for s in prj.pages[0].symbols.iter().filter(|s| ids.contains(&s.id)) {
        assert_ne!(s.tag, "-K1");
        assert!(prj.devices.get(&s.tag).is_none_or(|d| d.parts.is_empty()), "{}", s.tag);
    }
    assert_eq!(PartRef::materials(&prj.devices["-K1"].parts), PartRef::materials(&parts));
}

/// Two horizontal wires of 20 to 100 mm, the third only of 20 to 40 mm, with a point on each.
fn page_with_points() -> (Project, BTreeSet<u64>) {
    let mut prj = Project::default();
    for (i, (y, to, x)) in [(40.0, 100.0, 60.0), (50.0, 100.0, 72.0), (60.0, 40.0, 30.0)].into_iter().enumerate() {
        let line = i as u64 + 1;
        prj.pages[0].wires.push(Wire { id: line, a: p(20.0, y), b: p(to, y), ..Default::default() });
        let mut c = ConnDef { id: line + 10, pos: p(x, y), ..Default::default() };
        c.bind(&prj.pages[0].wires);
        prj.pages[0].conn_defs.push(c);
    }
    (prj, [11, 12, 13].into())
}

#[test]
fn definition_points_are_aligned_along_their_wires() {
    let (mut prj, sel) = page_with_points();
    let at = |prj: &Project| prj.pages[0].conn_defs.iter().map(|c| c.pos).collect::<Vec<_>>();
    assert_eq!(align(&mut prj, 0, &sel, Align::Right), 1, "the short wire does not reach");
    assert_eq!(at(&prj), [p(72.0, 40.0), p(72.0, 50.0), p(30.0, 60.0)]);
    assert!((prj.pages[0].conn_defs[0].t - 0.65).abs() < 1e-4);
    assert_eq!(align(&mut prj, 0, &sel, Align::Left), 2);
    assert_eq!(at(&prj), [p(30.0, 40.0), p(30.0, 50.0), p(30.0, 60.0)]);
    assert_eq!(align(&mut prj, 0, &sel, Align::Top), 0, "a point does not leave its wire");
    assert_eq!(at(&prj), [p(30.0, 40.0), p(30.0, 50.0), p(30.0, 60.0)]);
}

#[test]
fn typed_points() {
    assert_eq!(parse_point("40 80", None), Some(p(40.0, 80.0)));
    assert_eq!(parse_point(" 40, 80 ", None), Some(p(40.0, 80.0)));
    assert_eq!(parse_point("@8 -4", Some(p(40.0, 80.0))), Some(p(48.0, 76.0)));
    assert_eq!(parse_point("@8 -4", None), None);
    assert_eq!(parse_point("12.5;3", None), Some(p(12.5, 3.0)));
    let near = |a: Option<P>, b: P| a.is_some_and(|a| (a.x - b.x).abs() < 1e-3 && (a.y - b.y).abs() < 1e-3);
    assert!(near(parse_point("@10<0", Some(p(5.0, 5.0))), p(15.0, 5.0)));
    assert!(near(parse_point("@10<90", Some(p(5.0, 5.0))), p(5.0, -5.0)));
    assert!(near(parse_point("20<180", None), p(-20.0, 0.0)));
    assert_eq!(parse_point("@10<x", Some(p(0.0, 0.0))), None);
    assert_eq!(parse_point("@10<30", None), None);
    assert_eq!(parse_point("12", None), None);
    assert_eq!(parse_point("a b", None), None);
    // Review of #428: `nan` and `inf` parse as numbers but give no point (a NaN point
    // would be saved as null and the project could not be read again).
    assert_eq!(parse_point("inf<0", None), None);
    assert_eq!(parse_point("@nan<30", Some(p(0.0, 0.0))), None);
    assert_eq!(parse_point("10<inf", None), None);
    assert_eq!(parse_point("nan 1", None), None);
    assert_eq!(parse_point("@1 infinity", Some(p(0.0, 0.0))), None);
    assert_eq!(parse_point("@1e38 0", Some(p(f32::MAX, 0.0))), None, "an overflow too");
}

#[test]
fn a_copy_that_keeps_the_tags_joins_the_device() {
    let mut prj = crate::sample::demo_project();
    let (page, coil) = prj.pages.iter().enumerate().find_map(|(i, pg)| Some((i, pg.symbols.iter().find(|s| s.tag == "-K1" && !s.auxiliary && crate::placements::draws_main(&prj, s))?.id))).unwrap();
    let (tags, parts) = (prj.all_tags().len(), prj.devices["-K1"].clone());
    let functions = |prj: &Project| prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| s.tag == "-K1").count();
    let before = functions(&prj);
    let to = prj.pages.len() - 1;
    let mut kept = prj.clone();
    let ids = copy_to(&mut kept, page, &BTreeSet::from([coil]), to, 2, p(5.0, 0.0), ops::PasteTags::Keep);
    assert_eq!((functions(&kept), kept.all_tags().len()), (before + 2, tags), "no new device");
    let copies: Vec<_> = kept.pages[to].symbols.iter().filter(|s| ids.contains(&s.id)).collect();
    assert!(copies.len() == 2 && copies.iter().all(|s| s.auxiliary), "the device keeps its main function");
    assert_eq!(kept.devices["-K1"].parts, parts.parts);
    // Without it the copies are devices of their own, as before.
    copy_to(&mut prj, page, &BTreeSet::from([coil]), to, 2, p(5.0, 0.0), ops::PasteTags::New);
    assert_eq!((functions(&prj), prj.all_tags().len()), (before, tags + 2));
}

#[test]
fn kept_tags_go_to_a_device_of_their_own_where_the_project_has_none() {
    let prj = crate::sample::demo_project();
    let (page, coil) = prj.pages.iter().enumerate().find_map(|(i, pg)| Some((i, pg.symbols.iter().find(|s| s.tag == "-K1" && !s.auxiliary && crate::placements::draws_main(&prj, s))?.id))).unwrap();
    let clip = ops::copy_with_data(&prj, page, &BTreeSet::from([coil]));
    let mut other = Project::default();
    let ids = ops::paste_as(&mut other, 0, &clip, p(100.0, 100.0), ops::PasteTags::Keep).items;
    let s = other.pages[0].symbols.iter().find(|s| ids.contains(&s.id)).unwrap();
    assert!(s.tag.ends_with("-K1") && !s.auxiliary);
}

#[test]
fn kept_tags_leave_functions_without_a_tag_as_they_are() {
    let mut prj = crate::sample::demo_project();
    let (page, coil) = prj.pages.iter().enumerate().find_map(|(i, pg)| Some((i, pg.symbols.iter().find(|s| s.tag == "-K1" && !s.auxiliary && crate::placements::draws_main(&prj, s))?.id))).unwrap();
    let mut clip = ops::copy_with_data(&prj, page, &BTreeSet::from([coil]));
    clip.symbols.iter_mut().for_each(|s| s.set_tag(String::new()));
    for x in [100.0, 150.0] {
        let ids = ops::paste_as(&mut prj, page, &clip, p(x, 100.0), ops::PasteTags::Keep).items;
        assert!(prj.pages[page].symbols.iter().filter(|s| ids.contains(&s.id)).all(|s| s.tag.is_empty() && !s.auxiliary), "no device to join");
    }
}

#[test]
fn a_device_pasted_to_number_later_gets_its_tag_from_a_run_that_leaves_the_others() {
    use crate::numbering::{open_tags, plan_devices, renumber_devices, DeviceNumbering};
    let mut prj = crate::sample::demo_project();
    let page = prj.pages.iter().position(|pg| pg.symbols.iter().any(|s| s.tag == "-K1")).unwrap();
    let sel: BTreeSet<u64> = prj.pages[page].symbols.iter().filter(|s| s.tag == "-K1").map(|s| s.id).collect();
    let (tags, counters) = (prj.all_tags(), prj.numbering.clone());
    // A run numbers what is drawn on schematic pages.
    let to = prj.pages.iter().rposition(|pg| pg.kind == crate::model::PageKind::Schematic).unwrap();
    let first = copy_to(&mut prj, page, &sel, to, 2, p(5.0, 0.0), ops::PasteTags::Later);
    let of = |prj: &Project, ids: &BTreeSet<u64>| prj.pages[to].symbols.iter().filter(|s| ids.contains(&s.id)).map(|s| crate::structure::Dt::parse(&s.tag).name).collect::<BTreeSet<String>>();
    assert_eq!(of(&prj, &first), BTreeSet::from(["-K1?".to_string(), "-K2?".to_string()]), "the functions of a copy are one device");
    assert_eq!(prj.numbering.counters, counters.counters, "no number is used up");
    // Copied once more they do not join the devices still to be numbered.
    let clip = ops::copy_with_data(&prj, to, &first);
    let again = ops::paste_as(&mut prj, to, &clip, p(200.0, 200.0), ops::PasteTags::Later).items;
    assert_eq!(of(&prj, &again), BTreeSet::from(["-K3?".to_string(), "-K4?".to_string()]));
    assert_eq!(open_tags(&prj).len(), 4);

    let how = DeviceNumbering { only_open: true, ..Default::default() };
    let plan = plan_devices(&prj, &how);
    assert_eq!(plan.len(), 4);
    assert!(plan.iter().all(|(old, new)| crate::structure::is_open_tag(old) && !crate::structure::is_open_tag(new) && !tags.contains(new)), "{plan:?}");
    renumber_devices(&mut prj, &how);
    let now = prj.all_tags();
    assert!(tags.iter().all(|t| now.contains(t)) && now.len() == tags.len() + 4);
    assert!(open_tags(&prj).is_empty() && plan_devices(&prj, &how).is_empty());
}

#[test]
fn a_question_mark_for_a_row_the_file_lacks_is_no_tag_to_number() {
    use crate::structure::is_open_tag;
    assert!(is_open_tag("-K1?") && is_open_tag("=A1+L1-W?"));
    assert!(!is_open_tag("-K1") && !is_open_tag("?17-K1") && !is_open_tag("?17"));
}
