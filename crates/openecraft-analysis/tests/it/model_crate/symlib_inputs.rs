//! Symbols with inputs placed in a project (roadmap 2.48).
use openecraft_core::geom::p;
use openecraft_core::model::{Project, SymbolInst, Wire, NEWEST_FORMAT};
use openecraft_core::ops;
use openecraft_core::symbols::{Anchor, Func, Prim};
use openecraft_core::symlib::{inputs, InputKind, SymbolInput, UserPin, UserSymbol};

fn socket(key: &str) -> UserSymbol {
    let text = |t: &str| Prim::Text { pos: p(0.0, 0.0), text: t.into(), size: 2.0, anchor: Anchor::Left, angle: None, color: None };
    let pin = |x: f32, label: &str, when: &str| UserPin { pos: p(x, -8.0), label: label.into(), when: when.into(), ..Default::default() };
    UserSymbol {
        key: key.into(),
        name: key.into(),
        letter: "X".into(),
        func: Func::Main { mirror: false },
        inputs: vec![
            SymbolInput { name: "outlets".into(), kind: InputKind::Number, default: Some("1".into()), values: vec![] },
            SymbolInput { name: "usb".into(), kind: InputKind::Bool, default: Some("false".into()), values: vec![] },
        ],
        prims: vec![Prim::Line { a: p(0.0, -8.0), b: p(0.0, 0.0), dashed: false }, Prim::When { when: "usb".into(), draw: Box::new(text("USB")) }],
        pins: vec![pin(0.0, "L", ""), pin(4.0, "D", "usb"), pin(8.0, "N", "")],
        ..Default::default()
    }
}

const PLACED: &str = "user:socket?outlets=3&usb=true@0.5";

/// The socket outlet with USB at half its size and a wire at its point D.
fn project() -> Project {
    let mut prj = Project::default();
    prj.symbols.push(socket("user:socket"));
    prj.symbols.push(socket("user:other"));
    prj.pages[0].symbols.push(SymbolInst { id: 1, sym: PLACED.into(), tag: "-X1".into(), pos: p(60.0, 180.0), pins: vec!["L".into(), "D".into(), "N".into()], ..Default::default() });
    let at = prj.symbol(PLACED).unwrap().pin_world(1, p(60.0, 180.0), 0, false);
    prj.pages[0].wires.push(Wire { id: 2, a: p(at.x, 100.0), b: at, ..Default::default() });
    prj.fix_next_id();
    prj
}

#[test]
fn a_placed_symbol_draws_with_the_values_of_its_key() {
    let prj = project();
    let labels = |key: &str| prj.symbol(key).unwrap().pins.iter().map(|x| x.label.to_string()).collect::<Vec<_>>();
    assert_eq!(labels("user:socket"), ["L", "N"], "the defaults");
    assert_eq!(labels("user:socket?usb=true"), ["L", "D", "N"]);
    let def = prj.symbol(PLACED).unwrap();
    assert_eq!((def.key, def.pins[1].pos), (PLACED, p(2.0, -4.0)));
    assert!(def.prims.iter().all(|x| !matches!(x, Prim::When { .. })));
    assert!(prj.symbol("user:gone?usb=true").is_none());
}

#[test]
fn many_combinations_stay_in_the_table() {
    let prj = project();
    let table = prj.symbol_table();
    let first = table.get("user:socket?outlets=0").unwrap();
    for i in 1..300 {
        assert!(table.get(&format!("user:socket?outlets={i}")).is_some());
    }
    let openecraft_core::symbols::SymbolRef::User(first) = first else { panic!() };
    let Some(openecraft_core::symbols::SymbolRef::User(again)) = table.get("user:socket?outlets=0") else { panic!() };
    assert!(std::sync::Arc::ptr_eq(&first, &again), "made once");
}

#[test]
fn an_edited_condition_is_drawn_at_once() {
    let mut prj = project();
    assert_eq!(prj.symbol("user:socket?usb=true").unwrap().pins.len(), 3);
    prj.symbols[0].pins[1].when = "outlets > 5".into();
    assert_eq!(prj.symbol("user:socket?usb=true").unwrap().pins.len(), 2);
}

#[test]
fn a_saved_variant_keeps_its_points_and_needs_the_newest_format() {
    let prj = project();
    assert_eq!(prj.file_format(), NEWEST_FORMAT);
    let back = Project::from_json(&prj.to_json()).unwrap();
    let s = &back.pages[0].symbols[0];
    assert_eq!((s.sym.as_str(), &s.pins), (PLACED, &prj.pages[0].symbols[0].pins));
    assert_eq!(back.symbols[0].inputs, prj.symbols[0].inputs);
    let mut plain = Project::default();
    plain.symbols.push(UserSymbol { inputs: Vec::new(), prims: Vec::new(), pins: Vec::new(), ..socket("user:plain") });
    assert!(plain.file_format() < NEWEST_FORMAT);
}

#[test]
fn pasting_scaling_replacing_and_copying_keep_the_values() {
    let mut prj = project();
    let mut clip = ops::copy(&prj.pages[0], &[1, 2].into());
    clip.symbol_defs.push(prj.symbols[0].clone());
    // Into another project, whose symbol of this key is another one.
    let mut other = Project::default();
    other.symbols.push(UserSymbol { name: "Something else".into(), ..socket("user:socket") });
    ops::paste(&mut other, 0, &clip, p(0.0, 0.0));
    let s = &other.pages[0].symbols[0];
    assert_eq!(inputs::values_of(&s.sym), inputs::values_of(PLACED), "{}", s.sym);
    assert!(s.sym.ends_with("@0.5"));
    assert_eq!(other.symbol(&s.sym).unwrap().pins.len(), 3);

    ops::set_symbol_scale(&mut prj, 0, 1, 2.0).unwrap();
    assert_eq!(prj.pages[0].symbols[0].sym, "user:socket?outlets=3&usb=true@2");
    // The new symbol takes the values it has inputs for.
    prj.symbols[1].inputs.remove(0);
    ops::replace_symbol(&mut prj, 0, 1, "user:other").unwrap();
    assert_eq!(prj.pages[0].symbols[0].sym, "user:other?usb=true@2");
    let copy = ops::copy_symbol_to_project(&mut prj, 0, &[1]).unwrap();
    let s = &prj.pages[0].symbols[0];
    assert!(s.sym.ends_with("?usb=true@2") && s.library_key() != "user:other", "{} {copy:?}", s.sym);
    assert_eq!(prj.symbol(&s.sym).unwrap().pins.len(), 3);
    let at = prj.symbol(&s.sym).unwrap().pin_world(1, s.pos, 0, false);
    assert!(prj.pages[0].wires.iter().any(|w| w.b == at), "the wire follows");
    assert_eq!(openecraft_core::symlib::usage(&prj, s.library_key()), 1);
}

#[test]
fn one_socket_outlet_draws_every_combination() {
    let prj = Project::default();
    let mut drawings = Vec::new();
    for outlets in 1..=4 {
        for (usb, ip44, text) in [(false, false, None), (true, false, Some("USB")), (false, true, Some("IP44")), (true, true, Some("IP44 USB"))] {
            let key = format!("inst_socket_outlet?ip44={ip44}&outlets={outlets}&usb={usb}");
            let def = prj.symbol(&key).unwrap();
            assert_eq!((def.key, def.name, def.pins.len()), (key.as_str(), "Socket outlet, 1 to 4 outlets", 1));
            assert_eq!(def.prims.iter().filter(|x| matches!(x, Prim::Poly { .. })).count(), outlets, "{key}");
            let texts: Vec<&str> = def.prims.iter().filter_map(|x| if let Prim::Text { text, .. } = x { Some(text.as_str()) } else { None }).collect();
            assert_eq!(texts, text.into_iter().collect::<Vec<_>>(), "{key}");
            drawings.push(format!("{:?}", def.prims));
        }
    }
    let plain = prj.symbol("inst_socket_outlet").unwrap();
    assert_eq!(format!("{:?}", plain.prims), drawings[0], "the defaults: single without USB and IP44");
    drawings.sort();
    drawings.dedup();
    assert_eq!(drawings.len(), 16);
    // Each number of outlets is as wide as the fixed symbol of it.
    for (key, twin) in [("inst_socket_outlet", "inst_socket"), ("inst_socket_outlet?outlets=3", "inst_socket3")] {
        let (a, b) = (prj.symbol(key).unwrap().bounds, prj.symbol(twin).unwrap().bounds);
        assert!(a.min.dist(b.min) < 0.01 && a.max.dist(b.max) < 0.01, "{key}");
    }
}

#[test]
fn a_shipped_symbol_with_values_is_still_that_symbol() {
    use openecraft_core::{functions, symbols, symlib};
    let mut prj = Project::default();
    let (key, plain) = ("inst_socket_outlet?outlets=3", "inst_socket_outlet");
    assert_eq!(symbols::shipped_class(key), Some("plug"));
    assert_eq!(symbols::builtin(key).unwrap().key, plain);
    assert_eq!(functions::default_for_symbol(&prj, key).key, functions::default_for_symbol(&prj, plain).key);
    assert_eq!(prj.symbol_standard(key), prj.symbol_standard(plain));
    assert_eq!(symlib::library_symbol(&prj, key).unwrap().inputs.len(), 3);
    assert!(symlib::library_symbol(&prj, "inst_socket").is_none());
    assert!(prj.symbol("no_such_symbol?outlets=3").is_none());
    // Values of a symbol without inputs say nothing.
    assert_eq!(prj.symbol("inst_socket?outlets=3").unwrap().key, "inst_socket");
    assert_eq!(prj.symbol("inst_socket_outlet?outlets=9").unwrap().pins.len(), 1);
    // A list of standards finds the same drawing.
    prj.standards.order = vec!["nfpa".into(), "iec".into()];
    assert_eq!(prj.symbol(key).unwrap().prims.iter().filter(|x| matches!(x, Prim::Poly { .. })).count(), 3);
    // A file with such a placement is not for a version that does not know the values.
    let mut placed = Project::default();
    placed.pages[0].symbols.push(SymbolInst { id: 1, sym: plain.into(), ..Default::default() });
    assert!(placed.file_format() < NEWEST_FORMAT);
    placed.pages[0].symbols[0].sym = key.into();
    assert_eq!(placed.file_format(), NEWEST_FORMAT);
    // Nor one that keeps it beside the pages: parked, in a page template or on a page of a revision.
    use openecraft_core::model::options::{Item, ModelOption, Parked};
    let page = placed.pages[0].clone();
    let parked = |item: Item| {
        let mut prj = Project::default();
        prj.model_options.options.push(ModelOption { name: "Off".into(), parked: vec![Parked { page: page.id, index: 0, item, order: Vec::new() }], ..Default::default() });
        prj
    };
    assert_eq!(parked(Item::Page(Box::new(page.clone()))).file_format(), NEWEST_FORMAT);
    assert_eq!(parked(Item::Symbol(Box::new(page.symbols[0].clone()))).file_format(), NEWEST_FORMAT);
    let mut template = Project::default();
    template.page_templates.push(openecraft_core::page_templates::PageTemplate::default());
    template.page_templates[0].content.symbols.push(page.symbols[0].clone());
    assert_eq!(template.file_format(), NEWEST_FORMAT);
    let mut revision = Project::default();
    revision.revisions.push(openecraft_core::revision::Revision { pages: openecraft_core::revision::Snapshot(std::sync::Arc::new(vec![page])), ..Default::default() });
    assert_eq!(revision.file_format(), NEWEST_FORMAT);
}

#[test]
fn a_copy_of_the_socket_outlet_keeps_its_inputs_and_the_values_placed() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 1, sym: "inst_socket_outlet?outlets=4&usb=true".into(), tag: "-X1".into(), pos: p(60.0, 180.0), pins: vec!["1".into()], ..Default::default() });
    prj.fix_next_id();
    let before = format!("{:?}", prj.symbol(&prj.pages[0].symbols[0].sym).unwrap().prims);
    let copy = ops::copy_symbol_to_project(&mut prj, 0, &[1]).unwrap();
    assert_eq!((prj.symbols[0].inputs.len(), prj.symbols[0].based_on.as_str()), (3, "inst_socket_outlet"));
    assert_eq!(prj.pages[0].symbols[0].sym, format!("{copy}?outlets=4&usb=true"));
    assert_eq!(format!("{:?}", prj.symbol(&prj.pages[0].symbols[0].sym).unwrap().prims), before);
}

#[test]
fn a_page_template_with_such_a_symbol_needs_the_newest_format_too() {
    let mut prj = Project::default();
    prj.page_templates.push(openecraft_core::page_templates::PageTemplate::default());
    assert!(prj.file_format() < NEWEST_FORMAT);
    prj.page_templates[0].content.symbol_defs.push(socket("user:socket"));
    assert_eq!(prj.file_format(), NEWEST_FORMAT);
}

#[test]
fn a_replacement_with_a_scale_and_a_copy_of_unknown_values_keep_them() {
    let mut prj = project();
    ops::replace_symbol(&mut prj, 0, 1, "user:other@2").unwrap();
    assert_eq!(prj.pages[0].symbols[0].sym, "user:other?outlets=3&usb=true@2");
    // A value its input does not take any more: the copy draws as the symbol did.
    prj.symbols[1].inputs[0].values = vec!["1".into(), "2".into()];
    ops::copy_symbol_to_project(&mut prj, 0, &[1]).unwrap();
    let s = &prj.pages[0].symbols[0];
    assert!(s.library_key() != "user:other" && s.sym.ends_with("?outlets=3&usb=true@2"), "{}", s.sym);
}
