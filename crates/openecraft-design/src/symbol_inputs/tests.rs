use super::*;
use crate::geom::p;
use crate::model::Wire;
use crate::symbols::{Anchor, Func};
use crate::symlib::{InputKind, UserPin};

fn socket() -> UserSymbol {
    let text = |t: &str| Prim::Text { pos: p(0.0, 0.0), text: t.into(), size: 2.0, anchor: Anchor::Left, angle: None, color: None, width_factor: 1.0 };
    let pin = |x: f32, label: &str, when: &str| UserPin { pos: p(x, -8.0), label: label.into(), when: when.into(), ..Default::default() };
    UserSymbol {
        key: "user:socket".into(),
        name: "Socket outlet".into(),
        letter: "X".into(),
        func: Func::Main { mirror: false },
        inputs: vec![
            SymbolInput { name: "outlets".into(), kind: InputKind::Number, default: Some("1".into()), values: ["1", "2", "3", "4"].map(String::from).into() },
            SymbolInput { name: "usb".into(), kind: InputKind::Bool, default: Some("false".into()), values: vec![] },
        ],
        prims: vec![text("socket"), Prim::When { when: "usb".into(), draw: Box::new(text("USB")) }],
        // The neutral point has another place on a socket with USB: two points of one designation.
        pins: vec![pin(0.0, "L", ""), pin(4.0, "D", "usb"), pin(4.0, "N", "not usb"), pin(8.0, "N", "usb"), pin(12.0, "PE", "")],
        ..Default::default()
    }
}

/// A socket outlet with wires to a second one at L, N and PE.
fn project() -> Project {
    let mut prj = Project::default();
    prj.symbols.push(socket());
    for (id, y) in [(1, 180.0), (2, 100.0)] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: "user:socket".into(), tag: format!("-X{id}"), pos: p(60.0, y), pins: vec!["L".into(), "N".into(), "PE".into()], ..Default::default() });
    }
    prj.pages[0].symbols[1].rot = 2;
    for (id, pin) in [(10, 0), (11, 1), (12, 2)] {
        let (a, b) = (at(&prj, 0, pin), p(at(&prj, 0, pin).x, 150.0));
        prj.pages[0].wires.push(Wire { id, a, b, ..Default::default() });
    }
    prj.fix_next_id();
    prj
}

fn at(prj: &Project, sym: usize, pin: usize) -> P {
    PinRef { page: 0, sym, pin }.world(prj).unwrap()
}

fn set(values: &[(&str, Option<&str>)]) -> BTreeMap<String, Option<String>> {
    values.iter().map(|(n, v)| (n.to_string(), v.map(str::to_string))).collect()
}

#[test]
fn a_connection_point_appears_and_disappears_with_its_value() {
    let mut prj = project();
    prj.pages[0].symbols[0].pins = ["1", "2", "3"].map(String::from).into();
    let bold = crate::model::TextSettings { bold: Some(true), ..Default::default() };
    prj.pages[0].symbols[0].user_defined.texts = [("PIN_2".to_string(), bold.clone()), ("TAG".to_string(), bold)].into();
    set_symbol_inputs(&mut prj, 0, 1, &set(&[("usb", Some("true"))])).unwrap();
    assert_eq!(prj.pages[0].symbols[0].user_defined.texts.keys().collect::<Vec<_>>(), ["PIN_3", "TAG"], "so do the settings of their texts");
    let s = &prj.pages[0].symbols[0];
    assert_eq!((s.sym.as_str(), &s.pins[..]), ("user:socket?usb=true", &["1", "D", "2", "3"].map(String::from)[..]), "the designations stay with their points");
    assert_eq!((0..4).map(|i| s.point_id(i)).collect::<Vec<_>>(), [1, 4, 2, 3], "so do their numbers");
    assert_eq!(s.tag, "-X1");
    for (wire, pin) in [(0, 0), (1, 2), (2, 3)] {
        assert!(prj.pages[0].wires[wire].a.same(at(&prj, 0, pin)), "wire {wire} follows its point");
    }
    // Back: nothing is connected to D.
    set_symbol_inputs(&mut prj, 0, 1, &set(&[("usb", None)])).unwrap();
    let s = &prj.pages[0].symbols[0];
    assert_eq!((s.sym.as_str(), &s.pins[..]), ("user:socket", &["1", "2", "3"].map(String::from)[..]));
    assert_eq!((0..3).map(|i| s.point_id(i)).collect::<Vec<_>>(), [1, 2, 3]);
    // A point that comes again is a new one.
    set_symbol_inputs(&mut prj, 0, 1, &set(&[("usb", Some("true"))])).unwrap();
    assert_eq!(prj.pages[0].symbols[0].point_id(1), 5);
}

#[test]
fn a_wired_connection_point_does_not_disappear() {
    let mut prj = project();
    set_symbol_inputs(&mut prj, 0, 1, &set(&[("usb", Some("true"))])).unwrap();
    let (a, b) = (at(&prj, 0, 1), p(at(&prj, 0, 1).x, 150.0));
    prj.pages[0].wires.push(Wire { id: 20, a, b, ..Default::default() });
    let before = prj.clone();
    let open_end = set_symbol_inputs(&mut prj, 0, 1, &set(&[("usb", Some("false"))])).unwrap_err();
    assert!(open_end.contains("-X1:D"), "{open_end}");
    // Wired through to the other socket, the message names both ends and the number.
    let l = at(&prj, 1, 0);
    prj.pages[0].wires[3].b = l;
    crate::conndef::set_number(&mut prj, &[(0, 20)], "17", true);
    let before2 = prj.clone();
    let named = set_symbol_inputs(&mut prj, 0, 1, &set(&[("usb", None)])).unwrap_err();
    assert!(named.contains("-X1:D") && named.contains("-X2:L") && named.contains("17"), "{named}");
    let conditions = Definition { pins: [(1, "outlets > 3".to_string())].into(), ..Default::default() };
    assert_eq!(define_symbol_inputs(&mut prj, "user:socket", &conditions), Err(named));
    assert!(prj == before2 && prj != before, "nothing changed");
    // What does not touch the point goes.
    set_symbol_inputs(&mut prj, 0, 1, &set(&[("outlets", Some("3"))])).unwrap();
    assert_eq!(prj.pages[0].symbols[0].sym, "user:socket?outlets=3&usb=true");
}

#[test]
fn values_are_refused_that_the_symbol_does_not_take() {
    let mut prj = project();
    let before = prj.clone();
    for values in [[("outlets", Some("5"))], [("colour", Some("red"))], [("colour", None)], [("usb", Some("maybe"))]] {
        assert!(set_symbol_inputs(&mut prj, 0, 1, &set(&values)).is_err(), "{values:?}");
    }
    assert!(set_symbol_inputs(&mut prj, 0, 99, &set(&[("usb", Some("true"))])).is_err());
    assert!(prj == before);
    // A value left over from an input that is gone does not stay in the way.
    prj.pages[0].symbols[0].sym = "user:socket?colour=red".into();
    set_symbol_inputs(&mut prj, 0, 1, &set(&[("outlets", Some("2"))])).unwrap();
    assert_eq!(prj.pages[0].symbols[0].sym, "user:socket?outlets=2");
}

#[test]
fn a_changed_definition_reaches_every_placement() {
    let mut prj = project();
    // Only the first has USB; D is now there without USB too, N where it was.
    set_symbol_inputs(&mut prj, 0, 1, &set(&[("usb", Some("true"))])).unwrap();
    define_symbol_inputs(&mut prj, "user:socket", &Definition { pins: [(1, String::new())].into(), graphics: [(0, "outlets >= 2".to_string())].into(), ..Default::default() }).unwrap();
    assert_eq!(prj.pages[0].symbols[0].pins, ["L", "D", "N", "PE"]);
    assert_eq!(prj.pages[0].symbols[1].pins, ["L", "D", "N", "PE"]);
    assert_eq!(prj.pages[0].symbols[1].point_id(1), 4);
    assert_eq!(condition(&prj.symbols[0].prims[0]), "outlets >= 2");
    let before = prj.clone();
    for change in [
        Definition { pins: [(1, "gone".to_string())].into(), ..Default::default() },
        Definition { pins: [(9, "usb".to_string())].into(), ..Default::default() },
        Definition { graphics: [(9, "usb".to_string())].into(), ..Default::default() },
        Definition { inputs: Some(Vec::new()), ..Default::default() },
    ] {
        assert!(define_symbol_inputs(&mut prj, "user:socket", &change).is_err(), "{change:?}");
        assert!(prj == before);
    }
}

#[test]
fn a_renamed_input_keeps_its_conditions_and_values() {
    let mut prj = project();
    set_symbol_inputs(&mut prj, 0, 1, &set(&[("usb", Some("true"))])).unwrap();
    define_symbol_inputs(&mut prj, "user:socket", &Definition { rename: Some(("usb".into(), "charger".into())), ..Default::default() }).unwrap();
    let u = &prj.symbols[0];
    assert_eq!((u.inputs[1].name.as_str(), u.pins[2].when.as_str(), condition(&u.prims[1]).as_str()), ("charger", "not charger", "charger"));
    assert_eq!(prj.pages[0].symbols[0].sym, "user:socket?charger=true");
    assert_eq!(prj.pages[0].symbols[0].pins, ["L", "D", "N", "PE"]);
    for name in ["outlets", "Two words", ""] {
        assert!(define_symbol_inputs(&mut prj, "user:socket", &Definition { rename: Some(("charger".into(), name.into())), ..Default::default() }).is_err(), "{name}");
    }
}

#[test]
fn a_renamed_input_keeps_the_values_of_a_switched_off_symbol() {
    use openecraft_model::options;
    let mut prj = project();
    prj.pages[0].id = 100; // the symbol has the number 1 of the page
    set_symbol_inputs(&mut prj, 0, 1, &set(&[("usb", Some("true"))])).unwrap();
    options::define(&mut prj, "Off", "", "").unwrap();
    options::assign(&mut prj, "Off", &[1]).unwrap();
    options::set_active(&mut prj, "Off", false).unwrap();
    define_symbol_inputs(&mut prj, "user:socket", &Definition { rename: Some(("usb".into(), "charger".into())), ..Default::default() }).unwrap();
    options::set_active(&mut prj, "Off", true).unwrap();
    assert_eq!(prj.pages[0].symbols[0].sym, "user:socket?charger=true");
}

#[test]
fn a_scaled_and_turned_symbol_keeps_its_wires() {
    let mut prj = project();
    prj.pages[0].wires.clear();
    prj.pages[0].symbols[0].sym = "user:socket@0.5".into();
    prj.pages[0].symbols[0].rot = 1;
    let n = at(&prj, 0, 1);
    prj.pages[0].wires.push(Wire { id: 10, a: n, b: p(200.0, 200.0), ..Default::default() });
    set_symbol_inputs(&mut prj, 0, 1, &set(&[("usb", Some("true"))])).unwrap();
    assert_eq!(prj.pages[0].symbols[0].sym, "user:socket?usb=true@0.5");
    assert!(prj.pages[0].wires[0].a.same(at(&prj, 0, 2)) && !at(&prj, 0, 2).same(n));
}

#[test]
fn a_symbol_exchanged_for_itself_with_other_values_keeps_its_points() {
    let mut prj = project();
    assert_eq!(crate::ops::replace_symbol(&mut prj, 0, 1, "user:socket?usb=true@0.5"), Ok(vec![]));
    let s = &prj.pages[0].symbols[0];
    assert_eq!((s.sym.as_str(), &s.pins[..]), ("user:socket?usb=true@0.5", &["L", "D", "N", "PE"].map(String::from)[..]));
    assert_eq!((0..4).map(|i| s.point_id(i)).collect::<Vec<_>>(), [1, 4, 2, 3]);
    for (wire, pin) in [(0, 0), (1, 2), (2, 3)] {
        assert!(prj.pages[0].wires[wire].a.same(at(&prj, 0, pin)), "wire {wire} follows its point");
    }
    assert!(crate::ops::replace_symbol(&mut prj, 0, 1, "user:socket?outlets=9").is_err());
    let (a, b) = (at(&prj, 0, 1), p(at(&prj, 0, 1).x, 150.0));
    prj.pages[0].wires.push(Wire { id: 20, a, b, ..Default::default() });
    assert!(crate::ops::replace_symbol(&mut prj, 0, 1, "user:socket?usb=false").is_err(), "D has a wire");
    prj.pages[0].wires.pop();
    assert_eq!(crate::ops::replace_symbol(&mut prj, 0, 1, "user:socket?usb=false"), Ok(vec![(4, "D".to_string())]));
    assert_eq!(prj.pages[0].symbols[0].sym, "user:socket?usb=false@0.5");
}

#[test]
fn a_further_placement_keeps_the_points_of_its_function() {
    let mut prj = project();
    prj.pages[0].wires.clear();
    prj.pages[0].symbols[1].function = 1;
    prj.pages[0].symbols[1].tag = "-X1".into();
    assert!(set_symbol_inputs(&mut prj, 0, 2, &set(&[("usb", Some("true"))])).is_err());
    set_symbol_inputs(&mut prj, 0, 2, &set(&[("outlets", Some("2"))])).unwrap();
}

#[test]
fn the_check_reports_what_is_wrong_with_values_and_conditions() {
    let mut prj = project();
    let messages = |prj: &Project| problems(prj).iter().map(|i| i.message()).collect::<Vec<_>>();
    assert_eq!(messages(&prj), Vec::<String>::new());
    prj.symbols[0].inputs[0].default = None;
    assert_eq!(messages(&prj).len(), 2, "both placements lack a value: {:?}", messages(&prj));
    prj.pages[0].symbols[0].sym = "user:socket?outlets=2".into();
    prj.pages[0].symbols[1].sym = "user:socket?outlets=9&colour=red".into();
    let found = problems(&prj);
    assert_eq!(found.len(), 2, "{:?}", messages(&prj));
    assert!(found.iter().all(|i| i.target == Some((0, 2))));
    prj.symbols[0].pins[1].when = "colour".into();
    assert_eq!(messages(&prj).len(), 3);
}

#[test]
fn a_placed_shipped_socket_outlet_becomes_a_triple_with_usb_and_keeps_tag_and_wire() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 1, sym: "inst_socket_outlet".into(), tag: "-X1".into(), pos: p(60.0, 180.0), pins: vec!["1".into()], ..Default::default() });
    prj.pages[0].wires.push(crate::model::Wire { id: 2, a: p(60.0, 100.0), b: p(60.0, 176.0), ..Default::default() });
    prj.fix_next_id();
    let wires = prj.pages[0].wires.clone();
    assert_eq!(inputs_of(&prj, "inst_socket_outlet").iter().map(|(i, _)| i.name.as_str()).collect::<Vec<_>>(), ["outlets", "usb", "ip44"]);
    set_symbol_inputs(&mut prj, 0, 1, &set(&[("outlets", Some("3")), ("usb", Some("true"))])).unwrap();
    let s = &prj.pages[0].symbols[0];
    assert_eq!((s.sym.as_str(), s.tag.as_str(), s.pins[0].as_str()), ("inst_socket_outlet?outlets=3&usb=true", "-X1", "1"));
    assert_eq!(prj.pages[0].wires, wires);
    assert!(prj.symbols.is_empty() && problems(&prj).is_empty());
    assert!(set_symbol_inputs(&mut prj, 0, 1, &set(&[("outlets", Some("5"))])).is_err());
    prj.pages[0].symbols[0].sym = "inst_socket_outlet?outlets=5".into();
    assert_eq!(problems(&prj).len(), 1);
}
