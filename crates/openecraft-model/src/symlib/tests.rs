use super::*;
use crate::model::SymbolInst;

/// A project with the user symbol `key` and one placed symbol of it on its first page.
fn placed(key: &str, id: u64, sym: &str) -> Project {
    let mut prj = Project::default();
    prj.symbols.push(UserSymbol { key: key.into(), name: "Test symbol".into(), ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), ..Default::default() });
    prj
}

/// The ids a selection holds.
fn sel(ids: &[u64]) -> BTreeSet<u64> {
    ids.iter().copied().collect()
}

#[test]
fn selected_gives_the_key_of_the_selected_user_symbol() {
    let prj = placed("user:test", 7, "user:test");
    assert_eq!(selected(&prj, 0, &sel(&[7])).as_deref(), Some("user:test"));
    // Nothing selected, another id and another page.
    assert_eq!(selected(&prj, 0, &sel(&[])), None);
    assert_eq!(selected(&prj, 0, &sel(&[8])), None);
    assert_eq!(selected(&prj, 1, &sel(&[7])), None);
}

#[test]
fn selected_gives_the_key_without_the_scale_of_a_placed_symbol() {
    let prj = placed("user:test", 7, "user:test@0.5");
    assert_eq!(selected(&prj, 0, &sel(&[7])).as_deref(), Some("user:test"));
}

#[test]
fn selected_passes_over_builtin_and_missing_symbols() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 7, sym: "coil".into(), ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 8, sym: "user:gone".into(), ..Default::default() });
    assert_eq!(selected(&prj, 0, &sel(&[7])), None);
    assert_eq!(selected(&prj, 0, &sel(&[8])), None);
}

#[test]
fn selected_takes_the_first_symbol_of_the_page() {
    let mut prj = placed("user:test", 7, "user:test");
    prj.pages[0].symbols.push(SymbolInst { id: 8, sym: "coil".into(), ..Default::default() });
    // The page decides, not the order the selection was made in.
    assert_eq!(selected(&prj, 0, &sel(&[8, 7])).as_deref(), Some("user:test"));
    assert_eq!(selected(&prj, 0, &sel(&[7, 8])).as_deref(), Some("user:test"));
}

#[test]
fn usage_counts_count_every_symbol_at_any_scale() {
    let mut prj = placed("user:a", 1, "user:a");
    let scaled = format!("user:a{SCALE_MARK}2");
    prj.pages[0].symbols.push(SymbolInst { id: 2, sym: scaled, ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 3, sym: "heater".into(), ..Default::default() });
    let counts = usage_counts(&prj);
    assert_eq!(counts.get("user:a"), Some(&2));
    assert_eq!(counts.get("heater"), Some(&1));
    assert_eq!(counts.get("user:a").copied(), Some(usage(&prj, "user:a")));
}

#[test]
fn copies_of_a_symbol_get_names_of_their_own() {
    let def = crate::symbols::builtin("heater").unwrap();
    let mut symbols = Vec::new();
    for _ in 0..3 {
        let copy = from_def(def, &symbols);
        symbols.push(copy);
    }
    let names: Vec<&str> = symbols.iter().map(|u| u.name.as_str()).collect();
    assert_eq!(names, ["Heating element (copy)", "Heating element (copy) 2", "Heating element (copy) 3"]);
    assert_eq!(unique_name(&symbols, "User", " Lamp "), "Lamp");
    assert_eq!(unique_name(&symbols, "Plant", "Heating element (copy)"), "Heating element (copy)", "another library");
}

#[test]
fn a_window_takes_what_it_encloses_and_a_crossing_one_what_it_touches() {
    let line = |a: (f32, f32), b: (f32, f32)| Prim::Line { a: p(a.0, a.1), b: p(b.0, b.1), dashed: Default::default(), color: None, width: 0.0 };
    let u = UserSymbol {
        prims: vec![line((0.0, 0.0), (2.0, 0.0)), line((4.0, 0.0), (9.0, 0.0))],
        pins: vec![UserPin { pos: p(1.0, 1.0), ..Default::default() }, UserPin { pos: p(20.0, 20.0), ..Default::default() }],
        ..Default::default()
    };
    let w = R::from_points(p(-1.0, -1.0), p(3.0, 2.0));
    assert_eq!(within(&u, w, false), vec![Hit::Pin(0), Hit::Prim(0)]);
    assert_eq!(within(&u, w, true), vec![Hit::Pin(0), Hit::Prim(0)]);
    let w = R::from_points(p(3.0, -1.0), p(5.0, 1.0));
    assert_eq!(within(&u, w, false), vec![]);
    assert_eq!(within(&u, w, true), vec![Hit::Prim(1)]);
}

#[test]
fn align_and_distribute_move_the_group_to_its_outer_edges_and_spacing() {
    let square = |x: f32, y: f32| Prim::Poly { pts: vec![p(x, y), p(x + 2.0, y), p(x + 2.0, y + 2.0), p(x, y + 2.0)], closed: true, fill: false, color: None, width: 0.0, dashed: Default::default(), paint: Default::default() };
    let at = |u: &UserSymbol, i: usize| hit_bounds(u, Hit::Prim(i)).expect("square");
    let group = [Hit::Prim(0), Hit::Prim(1), Hit::Prim(2)];

    let mut u = UserSymbol { prims: vec![square(0.0, 0.0), square(5.0, 9.0), square(20.0, 3.0)], ..Default::default() };
    align(&mut u, &group, Align::Top);
    assert_eq!([at(&u, 0).min.y, at(&u, 1).min.y, at(&u, 2).min.y], [0.0; 3]);

    let mut u = UserSymbol { prims: vec![square(0.0, 0.0), square(5.0, 9.0), square(20.0, 3.0)], ..Default::default() };
    distribute(&mut u, &group, false);
    assert_eq!(at(&u, 0).min.x, 0.0);
    assert_eq!(at(&u, 1).min.x, 10.0, "gap of (22 - 6) / 2 = 8 between the squares");
    assert_eq!(at(&u, 2).min.x, 20.0, "the outermost square stays");
    assert_eq!(at(&u, 1).min.y, 9.0, "distribute moves along x only");
}

#[test]
fn centre_puts_the_others_on_the_middle_of_the_first_element_which_stays() {
    let square = |x: f32, y: f32| Prim::Poly { pts: vec![p(x, y), p(x + 2.0, y), p(x + 2.0, y + 2.0), p(x, y + 2.0)], closed: true, fill: false, color: None, width: 0.0, dashed: Default::default(), paint: Default::default() };
    let group = [Hit::Prim(0), Hit::Prim(1), Hit::Prim(2)];
    let mut u = UserSymbol { prims: vec![square(0.0, 0.0), square(5.0, 9.0), square(20.0, 3.0)], ..Default::default() };
    align(&mut u, &group, Align::HCentre);
    let xs: Vec<f32> = (0..3).map(|i| hit_bounds(&u, Hit::Prim(i)).map_or(f32::NAN, |b| b.min.x)).collect();
    assert_eq!(xs, vec![0.0; 3], "first square's middle is 1: the others move so that their middles are 1");
    assert_eq!(hit_bounds(&u, Hit::Prim(1)).map(|b| b.min.y), Some(9.0), "centre horizontally moves along x only");
    align(&mut u, &group, Align::VCentre);
    assert_eq!(hit_bounds(&u, Hit::Prim(1)).map(|b| b.min.y), Some(0.0), "middle y of the first square is 1");
    assert_eq!(hit_bounds(&u, Hit::Prim(0)).map(|b| b.min.x), Some(0.0), "the reference does not move");
}

#[test]
fn a_text_is_taken_by_a_window_and_by_select_all() {
    let text = crate::symbols::Prim::Text { pos: crate::geom::p(5.0, 0.0), text: "Motor".into(), size: 2.0, anchor: crate::symbols::Anchor::Left, angle: None, color: None, width_factor: 1.0 };
    let u = UserSymbol { prims: vec![text], ..Default::default() };
    let window = crate::geom::R::from_points(crate::geom::p(0.0, -5.0), crate::geom::p(20.0, 5.0));
    assert_eq!(within(&u, window, false), vec![Hit::Prim(0)]);
    assert_eq!(all(&u), vec![Hit::Prim(0)]);
    assert!(hit_bounds(&u, Hit::Prim(0)).is_some());
}

#[test]
fn a_property_block_is_taken_by_a_window() {
    use crate::symbols::{Anchor, BlockAlign, BlockRow, PropertyBlock};
    let block = PropertyBlock { rows: vec![BlockRow::Text("Motor".into())], pos: crate::geom::p(5.0, 0.0), step: crate::geom::p(0.0, -2.0), size: 2.0, anchor: Anchor::Left, angle: 0.0, align: BlockAlign::Start, color: None };
    let u = UserSymbol { prims: vec![crate::symbols::Prim::PropertyBlock(block)], ..Default::default() };
    let window = crate::geom::R::from_points(crate::geom::p(0.0, -5.0), crate::geom::p(20.0, 5.0));
    assert_eq!(within(&u, window, false), vec![Hit::Prim(0)]);
    assert_eq!(all(&u), vec![Hit::Prim(0)]);
}

#[test]
fn a_turned_text_and_one_with_a_condition_are_taken_where_they_are() {
    use crate::symbols::{Anchor, Prim};
    let up = Prim::Text { pos: crate::geom::p(0.0, 0.0), text: "Motor".into(), size: 2.0, anchor: Anchor::Left, angle: Some(90.0), color: None, width_factor: 1.0 };
    let u = UserSymbol { prims: vec![Prim::When { when: "usb".into(), draw: Box::new(up) }], ..Default::default() };
    let b = hit_bounds(&u, Hit::Prim(0)).expect("a box");
    assert!(b.height() > b.width() && b.max.y < 0.1, "it runs upwards: {b:?}");
}

/// Projects keep the revision of an imported symbol: one of lines and polygons without a colour and
/// width of their own has to stay what it was before these existed.
#[test]
fn a_colour_and_width_change_the_hash_only_where_they_are_set() {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let hash = |prim: &Prim| {
        let mut h = DefaultHasher::new();
        hash_prim(prim, &mut h);
        h.finish()
    };
    let line = |color, width| Prim::Line { a: p(1.0, 2.0), b: p(3.0, 4.0), dashed: true.into(), color, width };
    let poly = |color, width| Prim::Poly { pts: vec![p(1.0, 2.0), p(3.0, 4.0)], closed: true, fill: false, color, width, dashed: Default::default(), paint: Default::default() };
    let mut before = DefaultHasher::new();
    std::mem::discriminant(&line(None, 0.0)).hash(&mut before);
    for v in [1.0f32, 2.0, 3.0, 4.0] {
        v.to_bits().hash(&mut before);
    }
    true.hash(&mut before);
    assert_eq!(hash(&line(None, 0.0)), before.finish());
    let mut before = DefaultHasher::new();
    std::mem::discriminant(&poly(None, 0.0)).hash(&mut before);
    for v in [1.0f32, 2.0, 3.0, 4.0] {
        v.to_bits().hash(&mut before);
    }
    (true, false).hash(&mut before);
    assert_eq!(hash(&poly(None, 0.0)), before.finish());
    let red = Some([255, 0, 0]);
    for (plain, coloured, wide) in [(line(None, 0.0), line(red, 0.0), line(None, 0.5)), (poly(None, 0.0), poly(red, 0.0), poly(None, 0.5))] {
        assert!(hash(&plain) != hash(&coloured) && hash(&plain) != hash(&wide) && hash(&coloured) != hash(&wide));
    }
}

/// Projects and libraries keep their files and revisions: a shape without the new properties is written as before.
#[test]
fn a_shape_names_its_paint_only_where_it_is_set() {
    use crate::symbols::Paint;
    use std::hash::{DefaultHasher, Hasher};
    let old = r#"{"Circle":{"c":{"x":1.0,"y":2.0},"r":3.0,"fill":true}}"#;
    let plain: Prim = serde_json::from_str(old).expect("a circle of an older file");
    assert_eq!(serde_json::to_string(&plain).expect("JSON"), old);
    let hash = |prim: &Prim| {
        let mut h = DefaultHasher::new();
        hash_prim(prim, &mut h);
        h.finish()
    };
    let circle = |width, dashed: bool, paint| Prim::Circle { c: p(1.0, 2.0), r: 3.0, fill: true, color: None, width, dashed: dashed.into(), paint };
    let all = [
        plain,
        circle(0.5, false, Paint::default()),
        circle(0.0, true, Paint::default()),
        circle(0.0, false, Paint { fill_color: Some([1, 2, 3]), no_stroke: false }),
        circle(0.0, false, Paint { fill_color: None, no_stroke: true }),
    ];
    let hashes: std::collections::BTreeSet<u64> = all.iter().map(hash).collect();
    assert_eq!(hashes.len(), all.len());
    for prim in &all {
        let json = serde_json::to_string(prim).expect("JSON");
        assert_eq!(&serde_json::from_str::<Prim>(&json).expect("a circle"), prim);
    }
    let parts = all[3].one_coloured();
    assert!(matches!(parts.as_slice(), [Prim::Circle { fill: true, color: Some([1, 2, 3]), .. }, Prim::Circle { fill: false, color: None, .. }]), "{parts:?}");
}

#[test]
fn distributed_centres_have_the_same_distance() {
    let circle = |x: f32, r: f32| Prim::Circle { c: p(x, 1.0), r, fill: false, color: None, width: 0.0, dashed: Default::default(), paint: Default::default() };
    let mut u = UserSymbol { prims: vec![circle(20.0, 1.0), circle(0.0, 5.0), circle(3.0, 2.0)], ..Default::default() };
    distribute_centres(&mut u, &[Hit::Prim(0), Hit::Prim(1), Hit::Prim(2)], false);
    assert_eq!(u.prims, [circle(20.0, 1.0), circle(0.0, 5.0), circle(10.0, 2.0)]);
}

#[test]
fn graphics_move_in_the_drawing_order_and_keep_theirs() {
    // Four circles over each other and, third, one far away.
    let circle = |i: usize| Prim::Circle { c: p(if i == 2 { 90.0 } else { 0.0 }, 0.0), r: 1.0 + i as f32, fill: true, color: None, width: 0.0, dashed: Default::default(), paint: Default::default() };
    let moved = |group: &[usize], to: Order| {
        let mut u = UserSymbol { prims: (0..5).map(circle).collect(), ..Default::default() };
        let hits: Vec<Hit> = group.iter().map(|&i| Hit::Prim(i)).chain([Hit::Pin(0)]).collect();
        let new = reorder(&mut u, &hits, to);
        for (old, &at) in new.iter().enumerate() {
            assert_eq!(u.prims[at], circle(old), "the new index of graphic {old}");
        }
        let mut order = vec![0; 5];
        new.iter().enumerate().for_each(|(old, &at)| order[at] = old);
        order
    };
    assert_eq!(moved(&[2, 0], Order::Front), [1, 3, 4, 0, 2]);
    assert_eq!(moved(&[4, 1], Order::Back), [1, 4, 0, 2, 3]);
    assert_eq!(moved(&[0], Order::Forward), [1, 0, 2, 3, 4]);
    assert_eq!(moved(&[1], Order::Forward), [0, 2, 3, 1, 4], "past the graphic it does not overlap");
    assert_eq!(moved(&[3], Order::Backward), [0, 3, 1, 2, 4]);
    assert_eq!(moved(&[0, 1], Order::Forward), [2, 3, 0, 1, 4]);
    for (group, to) in [(&[4][..], Order::Forward), (&[0], Order::Backward), (&[2], Order::Forward), (&[], Order::Front), (&[0, 1, 2, 3, 4], Order::Back)] {
        assert_eq!(moved(group, to), [0, 1, 2, 3, 4], "{group:?} {to:?}");
    }
}

#[test]
fn a_width_factor_is_stored_measured_and_fingerprinted_only_when_set() {
    let with = |factor: f32| Prim::Text { pos: p(0.0, 0.0), text: "Motor".into(), size: 2.0, anchor: Anchor::Left, angle: None, color: None, width_factor: factor };
    let json = serde_json::to_string(&with(1.0)).unwrap();
    assert!(!json.contains("width_factor"), "{json}");
    assert_eq!(serde_json::from_str::<Prim>(&json).unwrap(), with(1.0));
    assert_eq!(serde_json::from_str::<Prim>(&serde_json::to_string(&with(0.5)).unwrap()).unwrap(), with(0.5));
    let (usual, narrow) = (prim_extent(&with(1.0)), prim_extent(&with(0.5)));
    assert!((narrow.width() - usual.width() / 2.0).abs() < 1e-3 && narrow.height() == usual.height());
    let end = p(usual.width() * 0.9, 0.0);
    assert_eq!(prim_distance(&with(1.0), end), 0.0);
    assert!(prim_distance(&with(0.5), end) > 0.5);
    let print = |factor: f32| fingerprint(&[UserSymbol { key: "user:w".into(), prims: vec![with(factor)], ..Default::default() }]);
    assert_ne!(print(1.0), print(0.5));
}

#[test]
fn line_types_are_stored_as_older_versions_do_where_they_know_them() {
    use crate::symbols::Dash;
    let line = |dashed| Prim::Line { a: p(0.0, 0.0), b: p(8.0, 0.0), dashed, color: None, width: 0.0 };
    let stored = Dash::ALL.map(|t| serde_json::to_value(line(t)).unwrap()["Line"]["dashed"].clone());
    assert_eq!(stored[..2], [serde_json::json!(false), serde_json::json!(true)]);
    for t in Dash::ALL {
        assert_eq!(serde_json::from_value::<Prim>(serde_json::to_value(line(t)).unwrap()).unwrap(), line(t));
        // The name of the line types every project has.
        let def = &crate::graphics::builtin_line_types()[t as usize];
        assert_eq!((def.name.as_str(), def.is_solid()), (t.name(), t.is_solid()));
        assert!(t.is_solid() || t == Dash::Dashed || stored[t as usize] == serde_json::json!(t.name()));
    }
    assert_eq!(serde_json::from_value::<Dash>(serde_json::json!("of a later version")).unwrap(), Dash::Dashed);
}

#[test]
fn origin_symbol_follows_copies_while_the_function_stays() {
    let mut prj = Project::default();
    let copy = |prj: &mut Project, of: &str| {
        let u = from_def(&prj.symbol(of).unwrap(), &prj.symbols);
        prj.symbols.push(u.clone());
        u.key
    };
    let first = copy(&mut prj, "term_pe");
    let second = copy(&mut prj, &first);
    let swiss = copy(&mut prj, "ch_term_pe");
    for key in ["term_pe", "ch_term_pe", &first, &second, &swiss] {
        assert_eq!(prj.origin_symbol(key), "term_pe", "{key}");
    }
    assert_eq!(prj.origin_symbol("no_such_symbol"), "no_such_symbol");
    // A copy made into something else is no longer the symbol it came from.
    let func = prj.symbol("lamp").unwrap().func;
    assert_ne!(func, prj.symbol("term_pe").unwrap().func);
    prj.symbols.iter_mut().find(|u| u.key == second).unwrap().func = func;
    assert_eq!(prj.origin_symbol(&second), second);
    // Copies that name each other end.
    prj.symbols.iter_mut().find(|u| u.key == first).unwrap().based_on = first.clone();
    assert_eq!(prj.origin_symbol(&first), first);
}
