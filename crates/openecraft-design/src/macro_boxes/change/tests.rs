use super::*;
use crate::geom::p;
use crate::macro_boxes::{self, State};
use crate::macros::{MacroExt, MacroLibrary};
use crate::netlist::Netlist;
use crate::symlib::UserSymbol;
use openecraft_base::timing::limit;
use serde_json::{from_value, json};
use std::time::{Duration, Instant};

fn values(list: &[(&str, &str)]) -> Values {
    list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn set(list: &[(&str, &str)]) -> BTreeMap<String, Option<String>> {
    list.iter().map(|(k, v)| (k.to_string(), Some(v.to_string()))).collect()
}

fn tap() -> UserSymbol {
    from_value(json!({
        "key": "user:tap", "name": "Tap", "letter": "X", "func": {"Main": {"mirror": false}},
        "inputs": [{"name": "outlets", "kind": "number", "default": "1"}, {"name": "usb", "kind": "bool", "default": "false"}],
        "pins": [{"label": "1", "pos": {"x": 0, "y": 0}}, {"label": "2", "pos": {"x": 10, "y": 0}, "when": "usb"}]
    }))
    .unwrap()
}

/// A socket outlet with a note, inserted as a single one or as a triple one with USB, whose USB has a connection
/// point of its own. The variant `B` stands apart, has no note and a lamp.
fn outlet() -> Macro {
    let mut m: Macro = from_value(json!({
        "name": "Socket",
        "clip": {
            "symbols": [{"id": 1, "sym": "user:tap", "tag": "-X1", "pos": {"x": 10, "y": 10}, "pins": ["1", "2"]}],
            "texts": [{"id": 1, "pos": {"x": 10, "y": 30}, "text": "{ROOM}", "size": 2.5}, {"id": 2, "pos": {"x": 10, "y": 40}, "text": "Note", "size": 2.5}],
            "parts": [{"number": "SO-1"}, {"number": "SO-3U"}]
        },
        "parameters": [
            {"name": "outlets", "kind": "number", "default": "1", "values": ["1", "3"]},
            {"name": "usb", "kind": "bool", "default": "false"}
        ],
        "combinations": [
            {"values": {"outlets": "1", "usb": "false"}, "part": "SO-1"},
            {"values": {"outlets": "3", "usb": "true"}, "part": "SO-3U"}
        ],
        "bindings": [{"child": "x1", "property": "device.description", "value": "outlets & \" outlets\""}, {"child": "x1", "property": "part", "value": "part"}]
    }))
    .unwrap();
    m.clip.symbol_defs.push(tap());
    let mut b = m.clip.clone();
    b.symbols[0].id = 7;
    b.symbols[0].pos = p(10.0, 60.0);
    b.symbols.push(SymbolInst { id: 8, sym: "lamp".into(), tag: "-P1".into(), pos: p(60.0, 60.0), pins: vec!["1".into(), "2".into()], ..Default::default() });
    b.texts.truncate(1);
    b.texts[0].id = 9;
    m.set_variant("B", String::new(), b, String::new());
    m.name_children();
    m
}

fn placed(m: &Macro, given: &[(&str, &str)]) -> (Project, u64) {
    let mut prj = Project::default();
    let ids = macro_boxes::place(&mut prj, 0, m, &values(given), p(50.0, 50.0));
    assert!(ids.is_ok(), "{ids:?}");
    let id = prj.pages[0].macro_boxes[0].id;
    (prj, id)
}

fn outside_wire(prj: &mut Project, a: P, b: P) -> u64 {
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a, b, ..Default::default() });
    id
}

fn part(prj: &Project, tag: &str) -> String {
    prj.devices[tag].parts.iter().map(|p| p.number.as_str()).collect::<Vec<_>>().join(",")
}

#[test]
fn a_single_outlet_becomes_a_triple_one_and_keeps_its_tag_and_wires() {
    let (mut prj, id) = placed(&outlet(), &[("ROOM", "Kitchen")]);
    let s = &mut prj.pages[0].symbols[0];
    assert_eq!((s.sym.as_str(), &s.pins[..]), ("user:tap?outlets=1&usb=false", &["1".to_string()][..]));
    let (symbol, at) = (s.id, s.pos);
    s.pins[0] = "L".into();
    let tag = s.tag.clone();
    outside_wire(&mut prj, at, p(at.x, 200.0));
    prj.pages[0].texts[1].text = "By hand".into();
    let first = prj.clone();

    let done = macro_boxes::set_values(&mut prj, 0, id, &set(&[("outlets", "3")])).unwrap();
    let s = &prj.pages[0].symbols[0];
    assert_eq!((s.id, &s.tag, s.sym.as_str(), &s.pins[..]), (symbol, &tag, "user:tap?outlets=3&usb=true", &["L".to_string(), "2".to_string()][..]));
    assert_eq!((part(&prj, &tag).as_str(), prj.devices[&tag].description.as_str()), ("SO-3U", "3 outlets"));
    assert_eq!((prj.pages[0].texts[0].text.as_str(), prj.pages[0].texts[1].text.as_str()), ("Kitchen", "By hand"));
    assert_eq!(prj.pages[0].wires, first.pages[0].wires);
    assert_eq!((done.added.len(), done.removed.len(), done.overwritten.len(), done.left.len()), (0, 0, 0, 0), "{done:?}");
    assert_eq!(prj.pages[0].macro_boxes[0].values, values(&[("ROOM", "Kitchen"), ("outlets", "3")]));

    // Back, unless a wire ends at the point that would go.
    let mut back = prj.clone();
    let none = BTreeMap::from([("outlets".to_string(), None)]);
    macro_boxes::set_values(&mut back, 0, id, &none).unwrap();
    let (now, was) = (&back.pages[0], &first.pages[0]);
    assert_eq!((&now.symbols[0].sym, &now.symbols[0].pins, &now.symbols[0].tag, &now.texts, &now.wires), (&was.symbols[0].sym, &was.symbols[0].pins, &was.symbols[0].tag, &was.texts, &was.wires));
    assert_eq!((&now.macro_boxes, part(&back, &tag).as_str()), (&was.macro_boxes, "SO-1"));
    let far = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id: far, sym: "lamp".into(), tag: "-P9".into(), pos: at + p(10.0, 60.0), pins: vec!["1".into(), "2".into()], ..Default::default() });
    outside_wire(&mut prj, at + p(10.0, 0.0), at + p(10.0, 40.0));
    let before = prj.clone();
    let e = macro_boxes::set_values(&mut prj, 0, id, &none).unwrap_err();
    assert!(e.contains(&format!("{tag}:2")), "{e}");
    assert_eq!(prj, before);
}

#[test]
fn a_value_set_by_hand_stays_until_its_binding_gives_another() {
    let (mut prj, id) = placed(&outlet(), &[]);
    let tag = prj.pages[0].symbols[0].tag.clone();
    prj.devices.get_mut(&tag).unwrap().description = "Mine".into();
    prj.pages[0].texts[0].text = "Hall".into();
    macro_boxes::set_values(&mut prj, 0, id, &set(&[("usb", "false")])).unwrap();
    assert_eq!(prj.devices[&tag].description, "Mine");
    let done = macro_boxes::set_values(&mut prj, 0, id, &set(&[("outlets", "3"), ("usb", "true"), ("ROOM", "Bath")])).unwrap();
    assert_eq!((prj.devices[&tag].description.as_str(), prj.pages[0].texts[0].text.as_str()), ("3 outlets", "Bath"));
    let list: Vec<(&str, &str, &str)> = done.overwritten.iter().map(|o| (o.device.as_str(), o.property.as_str(), o.value.as_str())).collect();
    assert_eq!(list, [("", "text", "Hall"), (tag.as_str(), "device.description", "Mine")]);
    // Nothing is written for values the macro refuses, or does not know.
    let before = prj.clone();
    assert!(macro_boxes::set_values(&mut prj, 0, id, &set(&[("usb", "false")])).is_err());
    assert!(macro_boxes::set_values(&mut prj, 0, id, &set(&[("colour", "red")])).unwrap_err().contains("colour"));
    assert_eq!(prj, before);
}

#[test]
fn another_variant_keeps_the_children_it_shares() {
    let (mut prj, id) = placed(&outlet(), &[("ROOM", "Hall")]);
    let (symbol, tag, at) = (prj.pages[0].symbols[0].id, prj.pages[0].symbols[0].tag.clone(), prj.pages[0].symbols[0].pos);
    let first = prj.clone();
    let done = macro_boxes::set_values(&mut prj, 0, id, &set(&[("variant", "B")])).unwrap();
    let pg = &prj.pages[0];
    assert_eq!((done.variant.as_str(), pg.symbols.len(), pg.texts.len()), ("B", 2, 1));
    assert_eq!((pg.symbols[0].id, &pg.symbols[0].tag, pg.symbols[0].pos), (symbol, &tag, at + p(0.0, 50.0)));
    assert_eq!(pg.symbols[1].pos, at + p(50.0, 50.0));
    assert_eq!((pg.texts[0].id, pg.texts[0].text.as_str()), (first.pages[0].texts[0].id, "Hall"));
    let b = &pg.macro_boxes[0];
    assert_eq!((b.children.len(), b.items.len(), done.added.len(), done.removed.len()), (3, 3, 1, 1));
    // The lamp goes with its device, and the first drawing is there again.
    let lamp = pg.symbols[1].tag.clone();
    let mut back = prj.clone();
    let done = macro_boxes::set_values(&mut back, 0, id, &BTreeMap::from([("variant".to_string(), None)])).unwrap();
    assert_eq!(done.removed_devices, std::slice::from_ref(&lamp));
    assert_eq!((back.pages[0].symbols.clone(), &back.devices), (first.pages[0].symbols.clone(), &first.devices));
    // Not with a wire at the lamp.
    let end = prj.pages[0].symbols[1].clone();
    let pin = prj.symbol(&end.sym).unwrap().pin_world(0, end.pos, end.rot, end.mirror);
    outside_wire(&mut prj, pin, pin + p(40.0, 0.0));
    let e = macro_boxes::set_values(&mut prj, 0, id, &BTreeMap::from([("variant".to_string(), None)])).unwrap_err();
    assert!(e.contains(&lamp), "{e}");
}

#[test]
fn a_turned_macro_changes_where_it_is() {
    let m = outlet();
    let mut prj = Project::default();
    let mut clip = m.placed(&prj, &Values::new()).unwrap().clip;
    clip.transform(1, true);
    let ids = ops::paste(&mut prj, 0, &clip, p(80.0, 80.0));
    let id = macro_boxes::record(&mut prj, 0, &m, &Values::new(), &ids);
    let symbol = prj.pages[0].symbols[0].clone();
    macro_boxes::set_values(&mut prj, 0, id, &set(&[("variant", "B")])).unwrap();
    let (now, lamp) = (&prj.pages[0].symbols[0], &prj.pages[0].symbols[1]);
    assert_eq!((now.id, now.rot, now.mirror), (symbol.id, symbol.rot, symbol.mirror));
    let mut b = m.placed(&prj, &values(&[("variant", "B")])).unwrap().clip;
    b.transform(1, true);
    assert_eq!((lamp.pos - now.pos, lamp.rot, lamp.mirror), (b.symbols[1].pos - b.symbols[0].pos, b.symbols[1].rot, b.symbols[1].mirror));
}

#[test]
fn a_child_deleted_by_hand_is_not_drawn_again_and_listed() {
    let (mut prj, id) = placed(&outlet(), &[("variant", "B")]);
    assert_eq!(macro_boxes::problems(&prj), []);
    let lamp = prj.pages[0].symbols[1].id;
    ops::delete(&mut prj.pages[0], &BTreeSet::from([lamp]));
    let told = macro_boxes::problems(&prj);
    assert!(told.len() == 1 && told[0].message().contains("p1"), "{told:?}");
    macro_boxes::set_values(&mut prj, 0, id, &set(&[("outlets", "3")])).unwrap();
    assert_eq!(prj.pages[0].symbols.len(), 1);
    assert_eq!(macro_boxes::problems(&prj).len(), 1);
    // Values the macro does not take, and a macro that is gone.
    prj.pages[0].macro_boxes[0].values.insert("outlets".into(), "2".into());
    assert!(macro_boxes::problems(&prj)[0].message().contains("outlets"));
    prj.component_classes.clear();
    assert_eq!(macro_boxes::problems(&prj).len(), 1);
}

#[test]
fn a_wire_end_that_moves_the_edge_does_not_cost_the_tag() {
    let mut m = outlet();
    m.variants.clear();
    m.clip.wires.push(Wire { id: 1, a: p(10.0, 10.0), b: p(10.0, 20.0), ..Default::default() });
    let (mut prj, id) = placed(&m, &[]);
    prj.pages[0].symbols[0].set_tag("-X77");
    let data = prj.devices.remove("-X1").unwrap();
    prj.devices.insert("-X77".into(), data);
    prj.sync_device_ids();
    let symbol = prj.pages[0].symbols[0].clone();
    prj.pages[0].wires[0].b = p(20.0, 5.0);
    let wire = prj.pages[0].wires[0].clone();
    let mut lib = MacroLibrary { macros: vec![m], ..Default::default() };
    lib.macros[0].combinations[0].part = "SO-1W".into();
    assert_eq!(macro_boxes::update(&mut prj, &lib).updated, 1);
    assert_eq!((&prj.pages[0].symbols[0], &prj.pages[0].wires[0]), (&symbol, &wire));
    assert_eq!((part(&prj, "-X77").as_str(), prj.devices.len()), ("SO-1W", 1));
    // A box of a time before the keys finds its children by symbol and place, also with an unknown former macro.
    let b = &mut prj.pages[0].macro_boxes[0];
    b.children.clear();
    b.source = 1;
    lib.macros[0].combinations[0].part = "SO-1X".into();
    assert_eq!(macro_boxes::update(&mut prj, &lib).refused, [""; 0]);
    assert_eq!((prj.pages[0].symbols[0].tag.as_str(), part(&prj, "-X77").as_str()), ("-X77", "SO-1X"));
    let b = &prj.pages[0].macro_boxes[0];
    assert_eq!((b.id, b.children.len(), macro_boxes::state(&prj, &lib, b)), (id, 3, State::Current));
}

/// Two boxes of the macro, a wire of the page at the outlet of the second.
fn two_boxes(m: &Macro) -> (Project, u64) {
    let (mut prj, _) = placed(m, &[]);
    macro_boxes::place(&mut prj, 0, m, &Values::new(), p(200.0, 50.0)).unwrap();
    let at = prj.pages[0].symbols[1].pos;
    let wire = outside_wire(&mut prj, at, at + p(0.0, 150.0));
    prj.pages[0].symbols[1].function_text = "By hand".into();
    (prj, wire)
}

#[test]
fn a_box_saved_to_the_library_brings_the_others_the_whole_drawing() {
    let mut m = outlet();
    m.variants.clear();
    let mut lib = MacroLibrary { macros: vec![m.clone()], ..Default::default() };
    let (mut prj, wire) = two_boxes(&m);
    let second = prj.pages[0].symbols[1].clone();
    let pg = &mut prj.pages[0];
    pg.symbols[0].pos = pg.symbols[0].pos + p(20.0, 0.0);
    pg.texts[1].text = "Changed".into();
    let id = pg.macro_boxes[0].id;
    macro_boxes::save_to_library(&mut prj, 0, id, &mut lib).unwrap();
    assert_eq!(macro_boxes::state(&prj, &lib, &prj.pages[0].macro_boxes[1]), State::Outdated);
    assert_eq!(macro_boxes::update(&mut prj, &lib).updated, 1);
    let pg = &prj.pages[0];
    let (a, b) = (&pg.symbols[0], &pg.symbols[1]);
    assert_eq!((b.id, &b.tag, b.function_text.as_str()), (second.id, &second.tag, "By hand"));
    assert_eq!((pg.texts[3].text.as_str(), pg.symbols.len(), pg.texts.len()), ("Changed", 2, 4));
    assert_eq!(b.pos - pg.texts[3].pos, a.pos - pg.texts[1].pos);
    assert!(pg.wires.iter().any(|w| w.id == wire && w.a.same(b.pos)), "the wire follows");
    assert_eq!(macro_boxes::state(&prj, &lib, &pg.macro_boxes[1]), State::Current);
}

#[test]
fn a_box_refused_for_a_wire_takes_the_new_drawing_later() {
    let mut m = outlet();
    m.variants.clear();
    m.clip.symbols.push(SymbolInst { id: 2, sym: "lamp".into(), tag: "-P1".into(), pos: p(60.0, 10.0), pins: vec!["1".into(), "2".into()], ..Default::default() });
    m.name_children();
    let (mut prj, _) = two_boxes(&m);
    let lamp = prj.pages[0].symbols.iter().filter(|s| s.sym == "lamp").nth(1).unwrap().clone();
    let pin = prj.symbol(&lamp.sym).unwrap().pin_world(0, lamp.pos, lamp.rot, lamp.mirror);
    let held = outside_wire(&mut prj, pin, pin + p(50.0, 0.0));
    m.clip.symbols.pop();
    m.children.retain(|_, c| c.kind == ChildKind::Text || c.item == 1);
    m.clip.texts[1].text = "Newer".into();
    m.clip.symbols[0].function_text = "Outlet".into();
    let lib = MacroLibrary { macros: vec![m], ..Default::default() };
    let done = macro_boxes::update(&mut prj, &lib);
    assert_eq!((done.updated, done.refused.len()), (1, 1));
    prj.pages[0].wires.retain(|w| w.id != held);
    assert_eq!(macro_boxes::update(&mut prj, &lib).updated, 1);
    let pg = &prj.pages[0];
    assert_eq!(pg.symbols.iter().map(|s| (s.sym.as_str(), s.function_text.as_str())).collect::<Vec<_>>(), [("user:tap?outlets=1&usb=false", "Outlet"); 2]);
    assert_eq!((pg.texts[1].text.as_str(), pg.texts[3].text.as_str(), pg.wires.len()), ("Newer", "Newer", 1));
}

#[test]
fn a_macro_with_placeholders_alone_changes_in_place_too() {
    let mut m = outlet();
    (m.parameters, m.combinations, m.bindings, m.variants, m.children) = Default::default();
    let (mut prj, id) = placed(&m, &[("ROOM", "Hall")]);
    let symbol = prj.pages[0].symbols[0].clone();
    outside_wire(&mut prj, symbol.pos, symbol.pos + p(0.0, 90.0));
    assert!(macro_boxes::set_values(&mut prj, 0, id, &set(&[("ROOM", "Bath")])).is_err(), "the project does not keep it");
    let was = m.clone();
    m.clip.texts.push(TextItem { id: 5, pos: p(10.0, 50.0), text: "New {ROOM}".into(), size: 2.5, ..Default::default() });
    macro_boxes::change(&mut prj, 0, id, Some(&was), &m, &values(&[("ROOM", "Bath")])).unwrap();
    let texts: Vec<&str> = prj.pages[0].texts.iter().map(|t| t.text.as_str()).collect();
    assert_eq!((&prj.pages[0].symbols[0], &texts[..]), (&symbol, &["Bath", "Note", "New Bath"][..]));
    assert_eq!((prj.pages[0].wires.len(), macro_boxes::problems(&prj).len()), (1, 0));
}

#[test]
fn a_page_macro_has_a_box_and_names_its_page() {
    let mut m = Macro { kind: MacroKind::Page, page_description: "Room {ROOM}".into(), ..outlet() };
    m.name = "Page".into();
    let mut prj = Project::default();
    let at = crate::macros::insert_page(&mut prj, 0, &m, &values(&[("ROOM", "Hall")])).unwrap();
    let id = prj.pages[at].macro_boxes[0].id;
    macro_boxes::set_values(&mut prj, at, id, &set(&[("ROOM", "Bath"), ("outlets", "3")])).unwrap();
    assert_eq!((prj.pages[at].description.as_str(), prj.pages[at].symbols[0].sym.as_str()), ("Room Bath", "user:tap?outlets=3&usb=true"));
}

#[test]
fn lines_and_graphics_follow_the_drawing_and_hold_what_ends_at_them() {
    let mut m = outlet();
    m.clip.wires.push(Wire { id: 1, a: p(10.0, 10.0), b: p(10.0, 25.0), cable: "-W1".into(), ..Default::default() });
    m.clip.cables.push(from_value(json!({"tag": "-W1"})).unwrap());
    m.clip.shapes = vec![Shape { id: 1, a: p(0.0, 0.0), b: p(20.0, 20.0), ..Default::default() }];
    m.variants[0].clip.shapes = vec![Shape { id: 5, a: p(0.0, 50.0), b: p(20.0, 70.0), ..Default::default() }];
    let (mut prj, id) = placed(&m, &[]);
    let (first, wire) = (prj.clone(), prj.pages[0].wires[0].clone());
    assert_eq!((prj.cables.len(), prj.pages[0].graphics().shapes().len()), (1, 1));
    let b = set(&[("variant", "B")]);
    let end = outside_wire(&mut prj, wire.b, wire.b + p(30.0, 0.0));
    let before = prj.clone();
    let e = macro_boxes::set_values(&mut prj, 0, id, &b).unwrap_err();
    assert!(e.contains(&format!("({:.0}, {:.0})", wire.b.x, wire.b.y)), "names the wire by its end: {e}");
    assert_eq!(prj, before);
    prj.pages[0].wires.retain(|w| w.id != end);
    let done = macro_boxes::set_values(&mut prj, 0, id, &b).unwrap();
    let shapes = prj.pages[0].graphics().shapes().to_vec();
    assert_eq!((prj.pages[0].wires.len(), shapes.len(), prj.cables.len(), &done.removed_devices[..]), (0, 1, 0, &[wire.cable.to_string()][..]));
    assert_eq!(shapes[0].a, first.pages[0].graphics().shapes()[0].a + p(0.0, 50.0));
    // Back again: the wire is drawn anew, in a cable of its own.
    macro_boxes::set_values(&mut prj, 0, id, &BTreeMap::from([("variant".to_string(), None)])).unwrap();
    let again = &prj.pages[0].wires[0];
    assert_eq!((again.a, again.b, prj.cables.len(), prj.cables[0].tag.as_str()), (wire.a, wire.b, 1, again.cable.as_str()));
}

#[test]
fn a_wire_between_children_goes_with_its_point() {
    let mut m = outlet();
    (m.variants, m.combinations, m.bindings) = Default::default();
    m.autoconnect = true;
    m.clip.symbols.push(SymbolInst { id: 2, sym: "user:end".into(), tag: "-X2".into(), pos: p(60.0, 10.0), pins: vec!["1".into(), "2".into()], ..Default::default() });
    m.clip.symbol_defs.push(from_value(json!({"key": "user:end", "name": "End", "letter": "X", "pins": [{"label": "1", "pos": {"x": 0, "y": 0}}, {"label": "2", "pos": {"x": 10, "y": 0}}]})).unwrap());
    m.name_children();
    let (mut prj, id) = placed(&m, &[("usb", "true")]);
    assert_eq!(prj.pages[0].wires.len(), 1);
    macro_boxes::set_values(&mut prj, 0, id, &set(&[("usb", "false")])).unwrap();
    assert_eq!(prj.pages[0].wires.len(), 0);
    macro_boxes::set_values(&mut prj, 0, id, &set(&[("usb", "true")])).unwrap();
    assert_eq!(prj.pages[0].wires.len(), 1);
    assert!(prj.pages[0].macro_boxes[0].items.contains(&prj.pages[0].wires[0].id));
}

/// A macro with parameters that has the drawing `a` and the variant `B`.
fn two_drawings(a: Clip, b: Clip) -> Macro {
    let mut m: Macro = from_value(json!({"name": "Two", "parameters": [{"name": "size", "kind": "number", "default": "1"}]})).unwrap();
    m.clip = a;
    m.set_variant("B", String::new(), b, String::new());
    m.name_children();
    m
}

/// The symbol `sym` with its first connection point at `at`.
fn drawn_at(id: u64, sym: &str, tag: &str, label: &str, at: P) -> SymbolInst {
    let def = Project::default().symbol(sym).unwrap().clone();
    SymbolInst { id, sym: sym.into(), tag: tag.into(), label: label.into(), pos: at - def.pins[0].pos, pins: def.pins.iter().map(|x| x.label.to_string()).collect(), ..Default::default() }
}

fn wire(id: u64, a: P, b: P, cable: &str, core: &str) -> Wire {
    Wire { id, a, b, cable: cable.into(), core: core.into(), ..Default::default() }
}

fn cable(json: Value) -> crate::model::Cable {
    from_value(json).unwrap()
}

fn to_b(prj: &mut Project, id: u64) -> Result<Changed, String> {
    macro_boxes::set_values(prj, 0, id, &set(&[("variant", "B")]))
}

fn back(prj: &mut Project, id: u64) -> Result<Changed, String> {
    macro_boxes::set_values(prj, 0, id, &BTreeMap::from([("variant".to_string(), None)]))
}

/// A lamp, and a drawing where a fuse is at its place and the lamp stands lower; `fed` with the wire of the macro that
/// ends at the lamp first and at the fuse then.
fn lamp_behind_a_fuse(fed: bool) -> Macro {
    let (top, low) = (p(10.0, 25.0), p(10.0, 80.0));
    let mut a = Clip { symbols: vec![drawn_at(1, "lamp", "-P1", "", top)], ..Default::default() };
    let fuse = drawn_at(2, "fuse", "-F1", "", top);
    let out = Project::default().symbol("fuse").unwrap().pin_world(1, fuse.pos, 0, false);
    let mut b = Clip { symbols: vec![drawn_at(1, "lamp", "-P1", "", low), fuse], wires: vec![wire(2, out, low, "", "")], ..Default::default() };
    if fed {
        a.wires.push(wire(1, p(10.0, 0.0), top, "", ""));
        b.wires.push(wire(1, p(10.0, 0.0), top, "", ""));
    }
    two_drawings(a, b)
}

#[test]
fn a_wire_of_the_macro_stays_where_both_drawings_have_it() {
    let (mut prj, id) = placed(&lamp_behind_a_fuse(true), &[]);
    let own = prj.pages[0].wires[0].clone();
    let point = prj.new_id();
    prj.pages[0].conn_defs.push(ConnDef { id: point, pos: own.at_share(0.5), line: own.id, t: 0.5, ..Default::default() });
    to_b(&mut prj, id).unwrap();
    let pg = &prj.pages[0];
    assert_eq!((pg.symbols.len(), pg.wires.len(), &pg.wires[0]), (2, 2, &own));
    assert!(pg.conn_defs[0].pos.same(own.at_share(0.5)), "a point on it stays too");
    // The fuse is between the supply and the lamp.
    let fuse = pg.symbols.iter().find(|s| s.sym == "fuse").unwrap().id;
    let net = Netlist::build(&prj, false);
    assert_ne!(net.pin_net[&(fuse, 0)], net.pin_net[&(fuse, 1)]);
}

#[test]
fn a_wire_that_would_bridge_a_new_device_is_refused() {
    let (mut prj, id) = placed(&lamp_behind_a_fuse(false), &[]);
    let lamp = prj.pages[0].symbols[0].clone();
    let pin = prj.symbol("lamp").unwrap().pin_world(0, lamp.pos, lamp.rot, lamp.mirror);
    outside_wire(&mut prj, pin - p(0.0, 25.0), pin);
    let before = prj.clone();
    let e = to_b(&mut prj, id).unwrap_err();
    assert!(e.contains("-F1"), "{e}");
    assert_eq!(prj, before);
}

fn labels(prj: &Project) -> Vec<&str> {
    prj.pages[0].symbols.iter().map(|s| s.label.as_str()).collect()
}

#[test]
fn numbers_the_insertion_gave_stay() {
    let mut m: Macro = from_value(json!({"name": "Strip", "parameters": [{"name": "size", "kind": "number", "default": "1"}]})).unwrap();
    m.clip.symbols = vec![drawn_at(1, "term", "-X1", "1", p(10.0, 10.0)), drawn_at(2, "term", "-X1", "2", p(20.0, 10.0)), drawn_at(3, "plc_in", "-A1", "I0.0", p(40.0, 10.0)), drawn_at(4, "term", "-X1", "PE", p(60.0, 10.0))];
    m.name_children();
    let (mut prj, _) = placed(&m, &[]);
    macro_boxes::place(&mut prj, 0, &m, &Values::new(), p(50.0, 150.0)).unwrap();
    let first: Vec<String> = labels(&prj).into_iter().map(String::from).collect();
    assert_eq!((&first[..6], first[7].as_str()), (&["1", "2", "I0.0", "PE", "3", "4"].map(String::from)[..], "PE"));
    assert_ne!(first[6], "I0.0");
    // The macro the second box was placed from is not known.
    m.clip.symbols[0].function_text = "New".into();
    m.clip.symbols[3].label = "N".into();
    prj.pages[0].macro_boxes[1].source = 1;
    let lib = MacroLibrary { macros: vec![m.clone()], ..Default::default() };
    assert_eq!(macro_boxes::update(&mut prj, &lib).updated, 2);
    assert_eq!(labels(&prj), ["1", "2", "I0.0", "N", "3", "4", first[6].as_str(), "N"]);
    assert_eq!(prj.pages[0].symbols[4].function_text, "New");
    // A known one: other numbers are only for the terminals that have those of the macro, and only when they are free.
    m.clip.symbols[1].label = "3".into();
    m.clip.symbols[2].label = "I5.0".into();
    let lib = MacroLibrary { macros: vec![m.clone()], ..Default::default() };
    assert_eq!(macro_boxes::update(&mut prj, &lib).updated, 2);
    assert_eq!(labels(&prj), ["1", "2", "I5.0", "N", "3", "4", first[6].as_str(), "N"]);
    // A strip that is numbered anew changes as a whole.
    let (mut prj, _) = placed(&m, &[]);
    prj.pages[0].symbols[1].label = "3".into();
    m.clip.symbols[0].label = "3".into();
    m.clip.symbols[1].label = "4".into();
    let lib = MacroLibrary { macros: vec![m], ..Default::default() };
    assert_eq!(macro_boxes::update(&mut prj, &lib).updated, 1);
    assert_eq!(labels(&prj), ["3", "4", "I5.0", "N"]);
}

#[test]
fn new_items_on_a_cable_that_stays_have_their_cores() {
    let (x, y) = (p(10.0, 10.0), p(60.0, 10.0));
    let down = |q: P, by: f32| q + p(0.0, by);
    let a = Clip { symbols: vec![drawn_at(1, "lamp", "-P1", "", p(10.0, 100.0))], wires: vec![wire(1, x, y, "-W1", "1")], cables: vec![cable(json!({"tag": "-W1", "cores": "1 2 3"}))], ..Default::default() };
    let mut b = a.clone();
    b.wires.extend([wire(2, down(x, 10.0), down(y, 10.0), "-W1", "2"), wire(3, down(x, 20.0), down(y, 20.0), "", "")]);
    // One placed for a number is not pasted.
    b.conn_defs = vec![ConnDef { id: 4, pos: x, hidden: true, number: "5".into(), ..Default::default() }, ConnDef { id: 5, pos: p(30.0, 30.0), cable: "-W1".into(), core: "3".into(), ..Default::default() }];
    let mut lamp = drawn_at(2, "lamp", "-P2", "", p(60.0, 100.0));
    lamp.values.set_cable("-W1");
    b.symbols.push(lamp);
    let m = two_drawings(a, b);
    let mut prj = Project::default();
    prj.cables.push(cable(json!({"id": 900, "tag": "-W1"})));
    macro_boxes::place(&mut prj, 0, &m, &Values::new(), p(50.0, 50.0)).unwrap();
    let id = prj.pages[0].macro_boxes[0].id;
    let tag = prj.pages[0].wires[0].cable.clone();
    assert_ne!(tag, "-W1");
    to_b(&mut prj, id).unwrap();
    let pg = &prj.pages[0];
    let on: Vec<(&str, &str)> = pg.wires.iter().map(|w| (w.cable.as_str(), w.core.as_str())).chain(pg.conn_defs.iter().map(|c| (c.cable.as_str(), c.core.as_str()))).collect();
    assert_eq!(on, [(tag.as_str(), "1"), (&tag, "2"), ("", ""), (&tag, "3")]);
    assert_eq!((pg.symbols[1].values.cable(), prj.cables.len()), (tag.as_str(), 2));
}

/// A wire of a placed macro shows its core from the row of the cable, its own field is empty.
#[test]
fn a_core_on_the_row_of_its_cable_is_no_change_by_hand() {
    let (top, low) = (p(10.0, 10.0), p(10.0, 60.0));
    let mut a = Clip { symbols: vec![drawn_at(1, "lamp", "-P1", "", top), drawn_at(2, "lamp", "-P2", "", low)], ..Default::default() };
    let from = Project::default().symbol("lamp").unwrap().pin_world(1, a.symbols[0].pos, 0, false);
    a.wires = vec![wire(3, from, low, "-W1", "1")];
    a.cables = vec![cable(json!({"tag": "-W1", "cores": "1 2 3"}))];
    let shown = |prj: &Project| crate::line::cores_of(prj, &prj.pages[0].wires[0].cable)[0].2.clone();
    for core in ["1", "2"] {
        let mut b = a.clone();
        b.wires[0].core = core.into();
        b.symbols.push(drawn_at(4, "lamp", "-P3", "", p(60.0, 10.0)));
        let mut prj = Project::default();
        macro_boxes::place(&mut prj, 0, &two_drawings(a.clone(), b), &Values::new(), p(50.0, 50.0)).unwrap();
        crate::line::follow(&mut prj, &Project::default(), None);
        assert_eq!((prj.pages[0].wires[0].core.as_str(), shown(&prj).as_str()), ("", "1"));
        let id = prj.pages[0].macro_boxes[0].id;
        let by_hand = prj.clone();
        let done = to_b(&mut prj, id).unwrap();
        assert_eq!((done.overwritten.len(), done.left.len()), (0, 0), "{core}: {done:?}");
        let before = by_hand.clone();
        crate::line::follow(&mut prj, &before, None);
        assert_eq!((prj.pages[0].wires[0].core.as_str(), shown(&prj).as_str()), ("", core));

        // Another core given by hand is seen, and told where the macro has a new one.
        let mut prj = by_hand;
        let wire = prj.pages[0].wires[0].id;
        assert!(crate::line::assign(&mut prj, &[(0, wire, "3".into())]));
        let done = to_b(&mut prj, id).unwrap();
        crate::line::follow(&mut prj, &before, None);
        assert_eq!((done.overwritten.len(), shown(&prj).as_str()), if core == "1" { (0, "3") } else { (1, "2") }, "{done:?}");
    }
}

/// The wires have the cores of the new drawing, whatever they connect in it, and still have them after the step of the
/// command, which looks at the same project before.
#[test]
fn the_wires_have_the_cores_of_the_new_drawing_whatever_they_connect() {
    let low = Project::default().symbol("lamp").unwrap().pin_world(1, P::default(), 0, false) - Project::default().symbol("lamp").unwrap().pin_world(0, P::default(), 0, false);
    // Symbols 1 to 3 above 4 to 6, each at the place (0 to 2) given; wires from the place above to the one below.
    let drawing = |top: [u64; 3], bottom: [u64; 3], wires: &[(u64, u64, u64, &str)]| {
        let at = |place: u64, y: f32| p(10.0 + 30.0 * place as f32, y);
        let mut clip = Clip { cables: vec![cable(json!({"tag": "-W1", "cores": "1 2 3"}))], ..Default::default() };
        for i in 0..3 {
            clip.symbols.push(drawn_at(i + 1, "lamp", &format!("-P{}", i + 1), "", at(top[i as usize], 10.0)));
            clip.symbols.push(drawn_at(i + 4, "lamp", &format!("-P{}", i + 4), "", at(bottom[i as usize], 60.0)));
        }
        clip.wires = wires.iter().map(|(id, a, b, core)| wire(*id, at(*a, 10.0) + low, at(*b, 60.0), "-W1", core)).collect();
        clip
    };
    let same = [0, 1, 2];
    let a = drawing(same, same, &[(11, 0, 0, "1"), (12, 1, 1, "2")]);
    let three = drawing(same, same, &[(11, 0, 0, "1"), (12, 1, 1, "2"), (13, 2, 2, "3")]);
    let cases = [
        ("the symbols trade places", three, drawing([2, 1, 0], [2, 1, 0], &[(11, 0, 0, "1"), (12, 1, 1, "2"), (13, 2, 2, "3")])),
        ("the symbols move by one", a.clone(), drawing([2, 0, 1], [2, 0, 1], &[(11, 0, 0, "1"), (12, 1, 1, "2")])),
        ("a wire goes and another has its core", a.clone(), drawing(same, same, &[(12, 1, 1, "2"), (14, 0, 2, "1")])),
        ("another end and another core", a.clone(), drawing(same, [1, 0, 2], &[(11, 0, 0, "3"), (12, 1, 1, "2")])),
        ("the cores trade places", a.clone(), drawing(same, same, &[(11, 0, 0, "2"), (12, 1, 1, "1")])),
        ("no core any more", a.clone(), drawing(same, same, &[(11, 0, 0, ""), (12, 1, 1, "2")])),
        ("no core any more, another wire has it", a, drawing(same, same, &[(11, 0, 0, ""), (12, 1, 1, "1")])),
    ];
    for (name, a, b) in cases {
        let mut want: Vec<(i64, String)> = b.wires.iter().map(|w| (w.a.x as i64, w.core.clone())).collect();
        want.sort();
        let mut prj = Project::default();
        macro_boxes::place(&mut prj, 0, &two_drawings(a, b), &Values::new(), p(50.0, 50.0)).unwrap();
        crate::line::follow(&mut prj, &Project::default(), None);
        assert!(prj.pages[0].wires.iter().all(|w| w.core.is_empty()), "{name}");
        let (id, before) = (prj.pages[0].macro_boxes[0].id, prj.clone());
        to_b(&mut prj, id).unwrap();
        for step in ["change", "step"] {
            let cores: HashMap<u64, String> = crate::line::cores_of(&prj, &prj.pages[0].wires[0].cable).into_iter().map(|(_, id, core)| (id, core)).collect();
            let mut is: Vec<(f32, String)> = prj.pages[0].wires.iter().map(|w| (w.a.x, cores[&w.id].clone())).collect();
            is.sort_by(|a, b| a.0.total_cmp(&b.0));
            assert_eq!(is.iter().map(|x| &x.1).collect::<Vec<_>>(), want.iter().map(|x| &x.1).collect::<Vec<_>>(), "{name}, {step}");
            crate::line::follow(&mut prj, &before, None);
        }
    }
}

#[test]
fn an_item_that_stays_gets_changes_and_loses_its_cable() {
    let (x, y) = (p(10.0, 10.0), p(60.0, 10.0));
    let mut a = Clip { symbols: vec![drawn_at(1, "lamp", "-P1", "", p(10.0, 100.0))], ..Default::default() };
    a.wires = vec![wire(1, x, y, "", ""), wire(2, x + p(0.0, 10.0), y + p(0.0, 10.0), "-W1", "1"), wire(3, x + p(0.0, 20.0), y + p(0.0, 20.0), "-W1", "2")];
    a.conn_defs = vec![ConnDef { id: 4, pos: p(30.0, 10.0), ..Default::default() }];
    a.cables = vec![cable(json!({"tag": "-W1", "cores": "1 2"}))];
    let mut b = a.clone();
    // The point gets the new cable, and a wire goes over to it.
    b.conn_defs[0].cable = "-W2".into();
    b.conn_defs[0].core = "BN".into();
    b.wires[2].cable = "-W2".into();
    b.wires[2].core = "BU".into();
    b.cables.push(cable(json!({"tag": "-W2", "cores": "BN BU"})));
    let mut prj = Project::default();
    prj.cables.push(cable(json!({"id": 900, "tag": "-W2"})));
    let m = two_drawings(a, b);
    macro_boxes::place(&mut prj, 0, &m, &Values::new(), p(50.0, 50.0)).unwrap();
    let id = prj.pages[0].macro_boxes[0].id;
    let first = prj.clone();
    let done = to_b(&mut prj, id).unwrap();
    let on = |prj: &Project| {
        let pg = &prj.pages[0];
        pg.wires.iter().map(|w| (w.cable.clone(), w.core.clone())).chain(pg.conn_defs.iter().map(|c| (c.cable.clone(), c.core.clone()))).collect::<Vec<_>>()
    };
    let new = prj.pages[0].conn_defs[0].cable.clone();
    let pair = |cable: &str, core: &str| (cable.to_string(), core.to_string());
    assert!(!["", "-W1", "-W2"].contains(&new.as_str()), "{new}");
    assert_eq!(on(&prj), [pair("", ""), pair("-W1", "1"), pair(&new, "BU"), pair(&new, "BN")]);
    assert_eq!((prj.cables.len(), prj.cables[2].cores.as_str(), prj.pages[0].texts.len()), (3, "BN BU", 0));
    assert_eq!((done.added.len(), done.removed.len(), done.overwritten.len()), (0, 0, 0), "{done:?}");
    let done = back(&mut prj, id).unwrap();
    assert_eq!((on(&prj), done.removed_devices), (on(&first), vec![new]));
    assert_eq!(prj.cables.len(), 2);
}

#[test]
fn a_cable_that_stays_takes_the_data_of_the_new_drawing() {
    let mut a = Clip { symbols: vec![drawn_at(1, "lamp", "-P1", "", p(10.0, 100.0))], wires: vec![wire(1, p(10.0, 10.0), p(60.0, 10.0), "-W1", "1")], ..Default::default() };
    a.cables = vec![cable(json!({"tag": "-W1", "part": "{CABLE}", "cable_type": "Type {CABLE}", "cores": "1 2", "description": "Drawn"}))];
    let (mut prj, id) = placed(&two_drawings(a.clone(), a), &[("CABLE", "A")]);
    assert_eq!((prj.cables[0].part.as_str(), prj.cables[0].cable_type.as_str()), ("A", "Type A"));
    (prj.cables[0].description, prj.cables[0].cable_type) = ("By hand".into(), "Mine".into());
    let done = macro_boxes::set_values(&mut prj, 0, id, &set(&[("CABLE", "B")])).unwrap();
    let c = &prj.cables[0];
    assert_eq!((c.part.as_str(), c.cable_type.as_str(), c.description.as_str(), c.cores.as_str()), ("B", "Type B", "By hand", "1 2"));
    let list: Vec<(&str, &str, &str)> = done.overwritten.iter().map(|o| (o.device.as_str(), o.property.as_str(), o.value.as_str())).collect();
    assert_eq!(list, [("-W1", "cable.cable_type", "Mine")]);
}

/// The shield is a row of the cable, whether the macro is older than these rows or not.
#[test]
fn a_cable_that_stays_takes_the_shield_of_the_new_drawing() {
    let drawing = |shield: Value| {
        let mut c = json!({"tag": "-W1", "cores": "1 2"});
        c.as_object_mut().unwrap().extend(shield.as_object().unwrap().clone());
        Clip { symbols: vec![drawn_at(1, "lamp", "-P1", "", p(10.0, 100.0))], wires: vec![wire(1, p(10.0, 10.0), p(60.0, 10.0), "-W1", "1")], cables: vec![cable(c)], ..Default::default() }
    };
    let rows = json!({"shields": [{"id": 5, "extent": "all", "ends": "First"}]});
    for new in [json!({"shielded": true, "shield_ends": "First"}), rows] {
        let (mut prj, id) = placed(&two_drawings(drawing(json!({})), drawing(new.clone())), &[]);
        let shield = |prj: &Project| prj.cables[0].overall_shield().map(|s| (s.extent, serde_json::to_value(s.ends).unwrap()));
        assert_eq!(shield(&prj), None);
        assert_eq!(to_b(&mut prj, id).unwrap().overwritten, []);
        assert_eq!(shield(&prj), Some((ShieldExtent::All, json!("First"))), "{new}");
        assert!(prj.cables[0].shields[0].id != 0 && !serde_json::to_string(&prj.cables[0]).unwrap().contains("shielded"));
        assert_eq!(back(&mut prj, id).unwrap().overwritten, []);
        assert_eq!(shield(&prj), None);
        // One given by hand is told.
        prj.cables[0].set_shielded(false, || 900_300);
        let told: Vec<(String, String)> = to_b(&mut prj, id).unwrap().overwritten.into_iter().map(|o| (o.property, o.value)).collect();
        assert_eq!(told, [("cable.shielded".to_string(), "false".to_string())]);
    }
}

/// A cable shield symbol new in a drawing connects the shield of the cable that stays, not that of its copy.
#[test]
fn a_shield_point_of_the_new_drawing_has_the_shield_of_the_cable_that_stays() {
    let mut a = Clip { symbols: vec![drawn_at(1, "lamp", "-P1", "", p(10.0, 100.0))], wires: vec![wire(1, p(10.0, 10.0), p(60.0, 10.0), "-W1", "1")], ..Default::default() };
    a.cables = vec![cable(json!({"tag": "-W1", "cores": "1 2", "shields": [{"id": 5, "extent": "all"}]}))];
    let mut b = a.clone();
    let mut point = drawn_at(2, crate::symbols::CABLE_SHIELD, "-W1", "", p(60.0, 100.0));
    point.set_shield("-W1", 5);
    b.symbols.push(point);
    let (mut prj, id) = placed(&two_drawings(a, b), &[]);
    to_b(&mut prj, id).unwrap();
    let s = prj.pages[0].symbols.iter().find(|s| s.is_shield_point()).unwrap();
    assert_eq!(prj.cables.len(), 1);
    assert_eq!((s.tag.as_str(), s.values.cable(), s.shield), ("-W1", "-W1", prj.cables[0].shields[0].id));
    assert_ne!(s.shield, 0);
    // It is no change by hand.
    assert_eq!(back(&mut prj, id).unwrap().overwritten, []);
}

#[test]
fn a_cable_that_stays_takes_the_colours_of_the_cores_of_the_new_drawing() {
    let drawing = |cores: &str, rows: Value| {
        let c = json!({"tag": "-W1", "cores": cores, "core_rows": rows});
        Clip { symbols: vec![drawn_at(1, "lamp", "-P1", "", p(10.0, 100.0))], wires: vec![wire(1, p(10.0, 10.0), p(60.0, 10.0), "-W1", "")], cables: vec![cable(c)], ..Default::default() }
    };
    let a = drawing("1 2", json!([{"id": 5, "name": "1", "color": "BN"}, {"id": 6, "name": "2", "color": "BU"}]));
    let b = drawing("1 L", json!([{"id": 5, "name": "1", "color": "BK", "cross_section": "2.5"}]));
    let (mut prj, id) = placed(&two_drawings(a, b), &[]);
    let cores = |prj: &Project| -> Vec<(String, String, String)> { prj.cables[0].core_rows.iter().map(|r| (r.name.clone(), r.color.clone(), r.cross_section.clone())).collect() };
    let row = |n: &str, c: &str, s: &str| (n.to_string(), c.to_string(), s.to_string());
    let first = cores(&prj);
    assert_eq!(first, [row("1", "BN", ""), row("2", "BU", "")]);
    assert_eq!(to_b(&mut prj, id).unwrap().overwritten, []);
    assert_eq!(cores(&prj), [row("1", "BK", "2.5"), row("L", "", "")]);
    assert_eq!(back(&mut prj, id).unwrap().overwritten, []);
    assert_eq!(cores(&prj), first);
    // One given by hand is told.
    prj.cables[0].core_rows[0].color = "RD".into();
    let told: Vec<(String, String)> = to_b(&mut prj, id).unwrap().overwritten.into_iter().map(|o| (o.property, o.value)).collect();
    assert_eq!(told, [("cable.core 1 color".to_string(), "RD".to_string())]);
}

/// A core more between those that stay is a new one, whatever was at its place.
#[test]
fn a_core_added_to_a_cable_that_stays_has_the_data_of_the_new_drawing() {
    let drawing = |cores: &str| {
        let rows: Vec<Value> = cores.split(' ').enumerate().map(|(i, n)| json!({"id": 5 + i, "name": n, "cross_section": "2.5"})).collect();
        Clip { symbols: vec![drawn_at(1, "lamp", "-P1", "", p(10.0, 100.0))], wires: vec![wire(1, p(10.0, 10.0), p(60.0, 10.0), "-W1", "")], cables: vec![cable(json!({"tag": "-W1", "cores": cores, "core_rows": rows}))], ..Default::default() }
    };
    let (mut prj, id) = placed(&two_drawings(drawing("1 2 PE"), drawing("1 2 3 PE")), &[]);
    assert_eq!(to_b(&mut prj, id).unwrap().overwritten, []);
    for core in ["1", "2", "3", "PE"] {
        assert_eq!(prj.cables[0].core_row(core).map(|r| r.cross_section.as_str()), Some("2.5"), "{core}");
    }
}

#[test]
fn jumpers_follow_the_drawing() {
    use crate::model::{JumperKind, JumperLink, StripData};
    let term = |n: u64| drawn_at(n, "term", "-X1", &n.to_string(), p(10.0 * n as f32, 10.0));
    let strip = |links: &[(u64, u64)]| BTreeMap::from([("-X1".to_string(), StripData { links: links.iter().map(|(a, b)| JumperLink::new(*a, *b, JumperKind::default())).collect(), ..Default::default() })]);
    let joined = |prj: &Project| -> Vec<(String, String)> {
        let label = |id: u64| prj.pages[0].symbols.iter().find(|s| s.id == id).map_or("gone".to_string(), |s| s.label.clone());
        prj.strips.get("-X1").map(|d| d.links.iter().map(|l| (label(l.a.symbol), label(l.b.symbol))).collect()).unwrap_or_default()
    };
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    // To new terminals, and gone again with them.
    let one = Clip { symbols: vec![term(1)], ..Default::default() };
    let three = Clip { symbols: vec![term(1), term(2), term(3)], strips: strip(&[(1, 2), (2, 3)]), ..Default::default() };
    let (mut prj, id) = placed(&two_drawings(one, three.clone()), &[]);
    to_b(&mut prj, id).unwrap();
    assert_eq!(joined(&prj), [pair("1", "2"), pair("2", "3")]);
    back(&mut prj, id).unwrap();
    assert_eq!((joined(&prj), prj.pages[0].symbols.len()), (vec![], 1));
    // Between terminals that are there: nothing is new but the jumpers, and one of the user stays.
    let open = Clip { strips: strip(&[(1, 3)]), ..three.clone() };
    let (mut prj, id) = placed(&two_drawings(open, three), &[]);
    let far = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id: far, ..drawn_at(0, "term", "-X1", "9", p(150.0, 150.0)) });
    let last = prj.pages[0].symbols[2].id;
    prj.strips.get_mut("-X1").unwrap().links.push(JumperLink::new(last, far, JumperKind::default()));
    to_b(&mut prj, id).unwrap();
    assert_eq!(joined(&prj), [pair("3", "9"), pair("1", "2"), pair("2", "3")]);
    back(&mut prj, id).unwrap();
    assert_eq!(joined(&prj), [pair("3", "9"), pair("1", "3")]);
}

#[test]
fn a_device_at_a_line_that_would_go_is_named() {
    let lamp = drawn_at(1, "lamp", "-P1", "", p(10.0, 25.0));
    let a = Clip { symbols: vec![lamp.clone()], wires: vec![wire(1, p(10.0, 25.0), p(60.0, 25.0), "", "")], ..Default::default() };
    let (mut prj, id) = placed(&two_drawings(a, Clip { symbols: vec![lamp], ..Default::default() }), &[]);
    let end = prj.pages[0].wires[0].b;
    let far = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id: far, ..drawn_at(0, "term", "-X5", "1", end) });
    let before = prj.clone();
    let e = to_b(&mut prj, id).unwrap_err();
    assert!(e.contains("-X5"), "{e}");
    assert_eq!(prj, before);
    prj.pages[0].symbols.pop();
    to_b(&mut prj, id).unwrap();
    assert_eq!(prj.pages[0].wires.len(), 0);
}

/// A pin of the macro that joined a plug defined before leaves it again: the plug exists without a placed pin.
#[test]
fn a_defined_plug_stays_when_the_pin_of_the_macro_goes() {
    use crate::plugs::{add_pins, define, definition, open_pins, Definition};
    let lamp = drawn_at(1, "lamp", "-P1", "", p(10.0, 25.0));
    let a = Clip { symbols: vec![lamp.clone(), drawn_at(2, "plug_pair", "-X10", "1", p(60.0, 25.0))], ..Default::default() };
    let m = two_drawings(a, Clip { symbols: vec![lamp], ..Default::default() });
    let mut prj = Project::default();
    define(&mut prj, "-X10", Definition::default()).unwrap();
    add_pins(&mut prj, "-X10", &["1".to_string()], None).unwrap();
    macro_boxes::place(&mut prj, 0, &m, &Values::new(), p(50.0, 50.0)).unwrap();
    assert_eq!((prj.pages[0].symbols[1].tag.as_str(), open_pins(&prj, "-X10").len()), ("-X10", 0));
    let id = prj.pages[0].macro_boxes[0].id;
    let done = to_b(&mut prj, id).unwrap();
    assert_eq!((prj.pages[0].symbols.len(), &done.removed_devices[..]), (1, &[] as &[String]));
    assert!(definition(&prj, "-X10").is_some());
    assert_eq!(open_pins(&prj, "-X10").len(), 1);
}

#[test]
fn a_blank_placeholder_stays_blank() {
    let (mut prj, id) = placed(&outlet(), &[("ROOM", "")]);
    macro_boxes::set_values(&mut prj, 0, id, &set(&[("outlets", "3"), ("usb", "")])).unwrap();
    assert_eq!(prj.pages[0].macro_boxes[0].values, values(&[("ROOM", ""), ("outlets", "3")]));
    prj.pages[0].texts.clear();
    prj.pages[0].macro_boxes[0].children.retain(|_, c| c.kind == ChildKind::Symbol);
    to_b(&mut prj, id).unwrap();
    assert!(prj.pages[0].texts.iter().all(|t| !t.text.contains("ROOM")), "{:?}", prj.pages[0].texts);
}

#[test]
fn a_big_macro_in_a_big_project_changes_at_once() {
    let mut m = outlet();
    (m.variants, m.combinations, m.bindings) = Default::default();
    let first = m.clip.symbols.remove(0);
    m.clip.symbols = (0..50u64).map(|i| SymbolInst { id: i + 1, tag: format!("-X{}", i + 1), pos: p(10.0 + 20.0 * (i % 10) as f32, 10.0 + 30.0 * (i / 10) as f32), ..first.clone() }).collect();
    m.children.clear();
    m.name_children();
    let (mut prj, id) = placed(&m, &[("usb", "true")]);
    let mut page = prj.pages[0].clone();
    page.macro_boxes.clear();
    for n in 1..1000 {
        let mut page = page.clone();
        (page.id, page.name) = (prj.new_id(), format!("P{n}"));
        for s in &mut page.symbols {
            s.id = prj.new_id();
            s.tag = format!("{}.{n}", s.tag);
        }
        prj.pages.push(page);
    }
    prj.sync_device_ids();
    for usb in ["false", "true"] {
        let start = Instant::now();
        macro_boxes::set_values(&mut prj, 0, id, &set(&[("usb", usb)])).unwrap();
        let took = start.elapsed();
        assert!(took <= limit(Duration::from_millis(200)), "usb={usb}: {took:?}");
        assert_eq!(prj.pages[0].symbols[49].pins.len(), if usb == "true" { 2 } else { 1 });
    }
    assert!(Netlist::build(&prj, false).unconnected.len() >= 1000);
}

#[test]
fn a_macro_without_parameters_keeps_its_drawing_when_a_placeholder_changes() {
    let mut m: Macro = from_value(json!({"name": "Motor"})).unwrap();
    let text = |t: &str| vec![from_value(json!({"id": 9, "pos": {"x": 10, "y": 60}, "text": t, "size": 2.5})).unwrap()];
    m.clip = Clip { symbols: vec![drawn_at(1, "lamp", "-P1", "", p(10.0, 10.0))], texts: text("{TEXT}"), ..Default::default() };
    m.set_variant("SD", String::new(), Clip { symbols: vec![drawn_at(1, "coil", "-K1", "", p(10.0, 10.0))], texts: text("{TEXT}"), ..Default::default() }, String::new());
    assert!(!m.is_class());
    let (mut prj, id) = placed(&m.with_variant("SD").unwrap(), &[("TEXT", "a")]);
    // As a configuration that can contain it keeps it.
    prj.component_classes.push(m.clone().into());
    for text in ["b", "c"] {
        macro_boxes::set_values(&mut prj, 0, id, &set(&[("TEXT", text)])).unwrap();
        let pg = &prj.pages[0];
        assert_eq!((pg.symbols[0].sym.as_str(), pg.texts[0].text.as_str(), pg.macro_boxes[0].variant.as_str()), ("coil", text, "SD"));
    }
    let before = prj.clone();
    assert!(macro_boxes::set_values(&mut prj, 0, id, &set(&[("variant", "X")])).is_err() && prj == before);
    macro_boxes::set_values(&mut prj, 0, id, &set(&[("variant", "")])).unwrap();
    assert_eq!(prj.pages[0].symbols[0].sym, "lamp");
    macro_boxes::set_values(&mut prj, 0, id, &set(&[("variant", "SD")])).unwrap();
    assert_eq!((prj.pages[0].symbols[0].sym.as_str(), prj.pages[0].macro_boxes[0].variant.as_str()), ("coil", "SD"));
}

#[test]
fn the_macro_of_a_standard_changes_in_place_without_a_copy_in_the_project() {
    let mut prj = Project::default();
    prj.standards.libraries.entry("acme".into()).or_default().component_class.push(outlet().into());
    prj.standards.order = vec!["acme".into()];
    macro_boxes::place(&mut prj, 0, &outlet(), &values(&[("ROOM", "Kitchen")]), p(50.0, 50.0)).unwrap();
    let id = prj.pages[0].macro_boxes[0].id;
    prj.pages[0].texts[1].text = "By hand".into();
    macro_boxes::set_values(&mut prj, 0, id, &set(&[("outlets", "3")])).unwrap();
    assert_eq!(prj.pages[0].symbols[0].sym, "user:tap?outlets=3&usb=true");
    assert_eq!((prj.component_classes.len(), macro_boxes::problems(&prj)), (0, vec![]));

    // Another standard before it: what the box was placed from is still known, so the text edited by hand stays.
    let mut other = outlet();
    other.clip.texts[0].text = "Room {ROOM}".into();
    prj.standards.libraries.entry("iec".into()).or_default().component_class.push(other.into());
    prj.standards.order.insert(0, "iec".into());
    assert_eq!(macro_boxes::update(&mut prj, &MacroLibrary::default()).updated, 1);
    let texts: Vec<&str> = prj.pages[0].texts.iter().map(|t| t.text.as_str()).collect();
    assert_eq!((texts, prj.component_classes.len()), (vec!["Room Kitchen", "By hand"], 0));
}

/// A macro of an older version names the symbol of a DXF block without the prefix of user symbols (#2156).
#[test]
fn a_change_to_a_dxf_symbol_of_an_older_macro_draws_the_repaired_one() {
    let mut m = outlet();
    m.variants[0].clip.symbols[0].sym = "dxf_demo".into();
    let (mut prj, id) = placed(&m, &[]);
    let mut demo = tap();
    demo.key = "user:dxf:demo".into();
    demo.inputs.clear();
    demo.pins.truncate(1);
    prj.symbols.push(demo);
    to_b(&mut prj, id).unwrap();
    let page = &prj.pages[0];
    assert!(page.symbols.iter().any(|s| s.sym == "user:dxf:demo"), "{:?}", page.symbols);
    assert!(page.symbols.iter().all(|s| prj.symbol(&s.sym).is_some()));

    // The box still knows its macro when the project has repaired the one it keeps.
    let mut repaired = m.clone();
    repaired.variants[0].clip.symbols[0].sym = "user:dxf:demo".into();
    assert_eq!(source(&m), source(&repaired));
}

#[test]
fn values_change_by_the_macro_the_box_was_placed_from_not_by_that_of_a_new_standard() {
    let (mut prj, id) = placed(&outlet(), &[]);
    let mut acme = outlet();
    acme.combinations[1].part = "SO-A".into();
    prj.standards.libraries.entry("acme".into()).or_default().component_class.push(acme.into());
    prj.standards.order = vec!["acme".into()];
    let tag = prj.pages[0].symbols[0].tag.clone();
    let state = |prj: &Project| macro_boxes::state(prj, &MacroLibrary::default(), &prj.pages[0].macro_boxes[0]);
    macro_boxes::set_values(&mut prj, 0, id, &set(&[("outlets", "3")])).unwrap();
    assert_eq!((part(&prj, &tag).as_str(), state(&prj)), ("SO-3U", State::Outdated));
    assert_eq!(macro_boxes::problems(&prj), vec![]);

    // The project has the macro of the box no more: another one would change the drawing unasked.
    prj.component_classes.clear();
    let before = prj.clone();
    let refused = macro_boxes::set_values(&mut prj, 0, id, &set(&[("outlets", "1")])).unwrap_err();
    assert!(refused.contains("draws the one of the standard acme"), "{refused}");
    assert_eq!(prj, before);

    // Where the update refuses the values of the box, only other values help.
    let mut fits = prj.clone();
    let mut single = outlet();
    single.parameters[0].values = vec!["1".into()];
    single.combinations.truncate(1);
    fits.standards.libraries.get_mut("acme").unwrap().component_class = vec![single.into()];
    assert_eq!(macro_boxes::update(&mut fits, &MacroLibrary::default()).refused.len(), 1);
    macro_boxes::set_values(&mut fits, 0, id, &set(&[("outlets", "1")])).unwrap();
    assert_eq!(state(&fits), State::Current);

    assert_eq!(macro_boxes::update(&mut prj, &MacroLibrary::default()).updated, 1);
    assert_eq!(part(&prj, &tag), "SO-A");
    macro_boxes::set_values(&mut prj, 0, id, &set(&[("outlets", "1")])).unwrap();
    assert_eq!((part(&prj, &tag).as_str(), state(&prj)), ("SO-1", State::Current));
}

#[test]
fn a_variant_the_macro_has_no_more_is_not_replaced_by_the_first_drawing() {
    let (mut prj, id) = placed(&outlet().with_variant("B").unwrap(), &[]);
    assert_eq!((prj.pages[0].macro_boxes[0].variant.as_str(), prj.pages[0].symbols.len()), ("B", 2));
    let single = Macro { variants: vec![], ..outlet() };
    let first = single.main_variant().to_string();
    prj.component_classes = vec![single.into()];
    let before = prj.clone();
    let refused = macro_boxes::set_values(&mut prj, 0, id, &set(&[("outlets", "3")])).unwrap_err();
    assert!(refused.contains("has no variant B"), "{refused}");
    assert!(macro_boxes::set_values(&mut prj, 0, id, &set(&[("variant", "C")])).is_err());
    assert_eq!(prj, before);
    // Nor for one chosen by its value, where the update would refuse the other values.
    let (mut chosen, at) = placed(&outlet(), &[("variant", "B"), ("outlets", "3")]);
    let mut less = Macro { variants: vec![], ..outlet() };
    less.parameters[0].values = vec!["1".into()];
    less.combinations.truncate(1);
    chosen.component_classes = vec![less.into()];
    let refused = macro_boxes::set_values(&mut chosen, 0, at, &set(&[("outlets", "1")])).unwrap_err();
    assert!(refused.contains("has no variant B"), "{refused}");
    // A variant given with the values says what to draw.
    macro_boxes::set_values(&mut prj, 0, id, &set(&[("outlets", "3"), ("variant", &first)])).unwrap();
    assert_eq!(prj.pages[0].symbols.len(), 1);
    assert_eq!(part(&prj, &prj.pages[0].symbols[0].tag), "SO-3U");
}

#[test]
fn a_current_box_whose_macro_the_project_replaced_is_offered_the_update() {
    let lib = MacroLibrary { macros: vec![outlet()], ..Default::default() };
    let (mut prj, id) = placed(&outlet(), &[]);
    let offered = |prj: &Project| macro_boxes::to_update(prj, &lib, &prj.pages[0].macro_boxes[0]);
    assert!(!offered(&prj));
    // Placed on another computer, whose library has another macro of the name.
    let mut other = outlet();
    other.combinations[1].part = "SO-B".into();
    prj.component_classes = vec![other.into()];
    assert_eq!(macro_boxes::state(&prj, &lib, &prj.pages[0].macro_boxes[0]), State::Current);
    assert!(offered(&prj));
    let refused = macro_boxes::set_values(&mut prj, 0, id, &set(&[("outlets", "3")])).unwrap_err();
    assert!(refused.contains("Update the box first"), "{refused}");
    macro_boxes::update(&mut prj, &lib);
    assert!(!offered(&prj));
    macro_boxes::set_values(&mut prj, 0, id, &set(&[("outlets", "3")])).unwrap();
    assert_eq!(part(&prj, &prj.pages[0].symbols[0].tag), "SO-3U");
}

#[test]
fn a_macro_the_project_does_not_keep_changes_by_that_of_the_library() {
    let mut m = outlet();
    (m.parameters, m.combinations, m.bindings, m.variants, m.children) = Default::default();
    let (mut prj, id) = placed(&m, &[("ROOM", "Hall")]);
    let (symbol, before) = (prj.pages[0].symbols[0].clone(), prj.clone());
    let mut lib = MacroLibrary { macros: vec![m], ..Default::default() };
    let bath = set(&[("ROOM", "Bath")]);
    assert!(macro_boxes::set_values(&mut prj, 0, id, &bath).unwrap_err().contains(&lib.macros[0].name));
    assert!(macro_boxes::set_values_from(&mut prj, &lib, 0, id, &set(&[("NONE", "x")])).is_err() && prj == before);
    macro_boxes::set_values_from(&mut prj, &lib, 0, id, &bath).unwrap();
    assert_eq!((&prj.pages[0].symbols[0], prj.pages[0].texts[0].text.as_str(), &prj.pages[0].macro_boxes[0].values), (&symbol, "Bath", &values(&[("ROOM", "Bath")])));
    assert!(prj.component_classes.is_empty());
    // A macro changed since is drawn only by an update of the box.
    lib.macros[0].clip.texts[0].text = "Room {ROOM}".into();
    let before = prj.clone();
    let b = prj.pages[0].macro_boxes[0].clone();
    assert!(macro_boxes::update_before(&prj, &b, &lib.macros[0]).is_some());
    assert!(macro_boxes::set_values_from(&mut prj, &lib, 0, id, &set(&[("ROOM", "Hall")])).is_err() && prj == before);
}

/// A macro without parameters, whose box has no keys: three lamps, two of them alike, and a text.
fn lamps() -> Macro {
    let mut m: Macro = from_value(json!({"name": "Lamps"})).unwrap();
    let lamp = |id: u64, tag: &str, x: f32| drawn_at(id, "lamp", tag, "", p(x, 10.0));
    let note = TextItem { id: 4, pos: p(20.0, 40.0), text: "{ROOM}".into(), ..Default::default() };
    m.clip = Clip { symbols: vec![drawn_at(1, "coil", "-K1", "", p(10.0, 10.0)), lamp(2, "-P1", 40.0), lamp(3, "-P2", 70.0)], texts: vec![note], ..Default::default() };
    m
}

#[test]
fn a_box_without_keys_finds_its_items_after_some_were_moved_or_turned() {
    let (first, id) = placed(&lamps(), &[("ROOM", "Hall")]);
    let lib = MacroLibrary { macros: vec![lamps()], ..Default::default() };
    let bath = |prj: &mut Project| macro_boxes::set_values_from(prj, &lib, 0, id, &set(&[("ROOM", "Bath")])).unwrap();
    // The item at the corner of the drawing.
    let mut prj = first.clone();
    prj.pages[0].symbols[0].pos = p(20.0, 20.0);
    let symbols = prj.pages[0].symbols.clone();
    assert!(bath(&mut prj).left.is_empty());
    assert_eq!((prj.pages[0].texts[0].text.as_str(), &prj.pages[0].symbols), ("Bath", &symbols));
    // All of it, by a quarter turn.
    let mut prj = first.clone();
    let pg = &mut prj.pages[0];
    pg.symbols.iter_mut().for_each(|s| s.rot = 1);
    for pos in pg.symbols.iter_mut().map(|s| &mut s.pos).chain(pg.texts.iter_mut().map(|t| &mut t.pos)) {
        *pos = pos.transform(1, false) + p(200.0, 100.0);
    }
    bath(&mut prj);
    assert_eq!(prj.pages[0].texts[0].text, "Bath");
}

#[test]
fn another_drawing_loses_no_symbol_that_was_moved_by_hand() {
    let mut m = lamps();
    let mut other = m.clip.clone();
    other.texts[0].text = "Other {ROOM}".into();
    m.set_variant("B", String::new(), other, String::new());
    let (mut prj, id) = placed(&m, &[("ROOM", "Hall")]);
    let lib = MacroLibrary { macros: vec![m], ..Default::default() };
    // Both lamps, each to another place.
    (prj.pages[0].symbols[1].pos, prj.pages[0].symbols[2].pos) = (p(300.0, 20.0), p(20.0, 300.0));
    macro_boxes::set_values_from(&mut prj, &lib, 0, id, &set(&[("variant", "B")])).unwrap();
    let pg = &prj.pages[0];
    assert_eq!((pg.symbols.iter().filter(|s| s.sym == "lamp").count(), pg.symbols.len(), pg.texts[0].text.as_str()), (2, 3, "Other Hall"));
    // One deleted, one moved: which one is open, so that the drawing has both again.
    let gone = pg.symbols.iter().find(|s| s.sym == "lamp").unwrap().id;
    ops::delete(&mut prj.pages[0], &BTreeSet::from([gone]));
    prj.pages[0].symbols.iter_mut().find(|s| s.sym == "lamp").unwrap().pos = p(250.0, 250.0);
    macro_boxes::set_values_from(&mut prj, &lib, 0, id, &set(&[("variant", "")])).unwrap();
    assert_eq!(prj.pages[0].symbols.iter().filter(|s| s.sym == "lamp").count(), 2);
}

#[test]
fn another_drawing_of_a_macro_of_the_library_keeps_the_device() {
    let mut m: Macro = from_value(json!({"name": "Motor"})).unwrap();
    m.clip = Clip { symbols: vec![drawn_at(1, "lamp", "-P1", "", p(10.0, 10.0))], ..Default::default() };
    m.set_variant("SD", String::new(), Clip { symbols: vec![drawn_at(1, "coil", "-K1", "", p(10.0, 10.0))], ..Default::default() }, String::new());
    let (mut prj, id) = placed(&m, &[]);
    let lib = MacroLibrary { macros: vec![m], ..Default::default() };
    macro_boxes::set_values_from(&mut prj, &lib, 0, id, &set(&[("variant", "SD")])).unwrap();
    let pg = &prj.pages[0];
    assert_eq!((pg.symbols.len(), pg.symbols[0].sym.as_str(), pg.macro_boxes[0].variant.as_str()), (1, "coil", "SD"));
}

/// The ids of the lamps of `prj`, in their order.
fn lamps_of(prj: &Project) -> Vec<u64> {
    prj.pages[0].symbols.iter().filter(|s| s.sym == "lamp").map(|s| s.id).collect()
}

#[test]
fn an_item_taken_into_a_box_stays_in_one_around_it_and_leaves_any_other() {
    let (mut prj, id) = placed(&lamps(), &[]);
    macro_boxes::place(&mut prj, 0, &lamps(), &Values::new(), p(300.0, 50.0)).unwrap();
    let other = prj.pages[0].macro_boxes[1].id;
    let items = |prj: &Project, of: u64| -> BTreeSet<u64> { prj.pages[0].macro_boxes.iter().find(|b| b.id == of).unwrap().items.iter().copied().collect() };
    let (all, lamp) = (items(&prj, id), lamps_of(&prj)[0]);
    let inner = prj.new_id();
    let first = all.iter().copied().find(|i| *i != lamp).unwrap();
    prj.pages[0].macro_boxes.push(MacroBox { id: inner, name: "Inner".into(), items: vec![first], ..Default::default() });
    let none = BTreeSet::new();
    assert_eq!(macro_boxes::set_items(&mut prj, 0, inner, &[lamp].into(), &none), Ok(1));
    assert_eq!((items(&prj, inner), items(&prj, id)), ([first, lamp].into(), all.clone()));
    // One it has already changes nothing, also elsewhere.
    let before = prj.clone();
    assert_eq!(macro_boxes::set_items(&mut prj, 0, id, &[lamp].into(), &none), Ok(0));
    assert_eq!(prj, before);
    // One of a box beside it leaves that box, which keeps something.
    let there = items(&prj, other);
    let taken = *there.first().unwrap();
    assert_eq!(macro_boxes::set_items(&mut prj, 0, id, &[taken].into(), &none), Ok(1));
    assert!(items(&prj, id).contains(&taken) && !items(&prj, other).contains(&taken));
    let before = prj.clone();
    assert!(macro_boxes::set_items(&mut prj, 0, id, &there, &none).is_err() && prj == before);
    assert!(macro_boxes::set_items(&mut prj, 0, inner, &none, &[first, lamp].into()).is_err() && prj == before);
}

#[test]
fn a_child_taken_out_of_its_box_is_no_child_of_the_macro_any_more() {
    let (mut prj, id) = placed(&outlet(), &[("variant", "B")]);
    let [tap, lamp] = [0, 1].map(|i| prj.pages[0].symbols[i].id);
    assert!(macro_boxes::feeding(&prj, 0, tap, "outlets").is_some());
    let none = BTreeSet::new();
    assert_eq!(macro_boxes::set_items(&mut prj, 0, id, &none, &[tap, lamp].into()), Ok(2));
    assert_eq!((macro_boxes::feeding(&prj, 0, tap, "outlets"), macro_boxes::problems(&prj)), (None, vec![]));
    let b = prj.pages[0].macro_boxes[0].clone();
    assert_eq!(serde_json::from_value::<MacroBox>(serde_json::to_value(&b).unwrap()).unwrap(), b);
    // Other values leave both as they are, and draw neither again.
    let symbols = prj.pages[0].symbols.clone();
    macro_boxes::set_values(&mut prj, 0, id, &set(&[("outlets", "3")])).unwrap();
    assert_eq!((&prj.pages[0].symbols, macro_boxes::problems(&prj)), (&symbols, vec![]));
    // Back in the box it is the same child.
    macro_boxes::set_items(&mut prj, 0, id, &[lamp, tap].into(), &none).unwrap();
    assert!(prj.pages[0].macro_boxes[0].detached.is_empty() && macro_boxes::feeding(&prj, 0, tap, "outlets").is_some());
}

#[test]
fn an_update_stays_in_place_after_items_were_added_or_taken_out() {
    let (mut prj, id) = placed(&lamps(), &[("ROOM", "Hall")]);
    let places = |prj: &Project| -> Vec<P> { prj.pages[0].symbols.iter().filter(|s| s.sym == "lamp").map(|s| s.pos).collect() };
    let before = places(&prj);
    // The corner of the drawing goes, and one further out comes.
    let corner = prj.pages[0].symbols[0].id;
    let fuse = prj.new_id();
    prj.pages[0].symbols.push(drawn_at(fuse, "fuse", "-F1", "", p(5.0, 5.0)));
    prj.sync_device_ids();
    macro_boxes::set_items(&mut prj, 0, id, &[fuse].into(), &[corner].into()).unwrap();
    let mut lib = MacroLibrary { macros: vec![lamps()], ..Default::default() };
    lib.macros[0].clip.texts[0].text = "Room {ROOM}".into();
    assert_eq!(macro_boxes::update(&mut prj, &lib).updated, 1);
    let pg = &prj.pages[0];
    assert_eq!((places(&prj), pg.texts[0].text.as_str()), (before, "Room Hall"));
    // What was taken out stays beside the new one, what was taken in is replaced.
    assert!(pg.symbols.iter().any(|s| s.id == corner) && pg.symbols.iter().all(|s| s.id != fuse));
}

/// F12.4: another version of a macro with parameters whose content is the same leaves the items and is the one the project keeps.
#[test]
fn another_version_of_a_macro_with_parameters_leaves_its_items() {
    let mut m = outlet();
    (m.data.version, m.description) = ("1".into(), "Outlet".into());
    let (mut prj, _) = placed(&m, &[]);
    prj.pages[0].texts[1].text = "By hand".into();
    let (symbols, texts) = (prj.pages[0].symbols.clone(), prj.pages[0].texts.clone());
    (m.data.version, m.description) = ("2".into(), "Outlet, new".into());
    let lib = MacroLibrary { macros: vec![m], ..Default::default() };
    assert_eq!(macro_boxes::state(&prj, &lib, &prj.pages[0].macro_boxes[0]), State::Outdated);
    assert_eq!(macro_boxes::update(&mut prj, &lib).updated, 1);
    let b = &prj.pages[0].macro_boxes[0];
    assert_eq!((b.data.version.as_str(), b.description.as_str()), ("2", "Outlet, new"));
    assert!(prj.pages[0].symbols == symbols && prj.pages[0].texts == texts);
    assert_eq!(crate::macros::kept(&prj, "Socket").unwrap().data.version, "2");
    assert_eq!(macro_boxes::state(&prj, &lib, b), State::Current);
}

#[test]
fn the_description_of_a_box_is_that_of_its_variant() {
    let mut m = lamps();
    m.description = "Three".into();
    let other = m.clip.clone();
    m.set_variant("B", "Other".into(), other, String::new());
    let (mut prj, id) = placed(&m, &[]);
    let lib = MacroLibrary { macros: vec![m], ..Default::default() };
    assert_eq!(prj.pages[0].macro_boxes[0].description, "Three");
    macro_boxes::set_values_from(&mut prj, &lib, 0, id, &set(&[("variant", "B")])).unwrap();
    assert_eq!(prj.pages[0].macro_boxes[0].description, "Other");
    // One entered at the box stays.
    macro_boxes::set_data(&mut prj, 0, id, Default::default(), "Mine".into()).unwrap();
    macro_boxes::set_values_from(&mut prj, &lib, 0, id, &set(&[("variant", "")])).unwrap();
    assert_eq!(prj.pages[0].macro_boxes[0].description, "Mine");
}
