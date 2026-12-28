use super::*;
use crate::geom::p;
use crate::macro_boxes::{self, State};
use crate::macros::{MacroLibrary, ValueSet};
use crate::model::{TextItem, Wire};
use serde_json::{from_value, json};

fn values(list: &[(&str, &str)]) -> Values {
    list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

/// A socket outlet with a text, that is inserted as a single one or as a triple one with USB.
fn socket() -> Macro {
    let mut m: Macro = from_value(json!({
        "name": "Socket",
        "clip": {
            "symbols": [{"id": 1, "sym": "inst_socket_outlet", "tag": "-X1", "pos": {"x": 10, "y": 10}, "pins": ["1"]}],
            "texts": [{"id": 1, "pos": {"x": 20, "y": 10}, "text": "{ROOM}", "size": 2.5}],
            "parts": [{"number": "SO-1"}, {"number": "SO-3U"}, {"number": "BOX"}]
        },
        "value_sets": [{"name": "Triple with USB", "values": {"outlets": "3"}}],
        "parameters": [
            {"name": "outlets", "kind": "number", "default": "1", "values": ["1", "3"]},
            {"name": "usb", "kind": "bool", "default": "false"}
        ],
        "combinations": [
            {"values": {"outlets": "1", "usb": "false"}, "part": "SO-1"},
            {"values": {"outlets": "3", "usb": "true"}, "part": "SO-3U"}
        ]
    }))
    .unwrap();
    m.name_children();
    m
}

fn bind(child: &str, property: &str, value: &str) -> Binding {
    Binding { child: child.into(), property: property.into(), value: value.into() }
}

fn part_of(clip: &Clip) -> &str {
    &clip.devices["-X1"].parts[0].number
}

/// The socket with a second drawing `B` that shows the outlet twice.
fn with_variant() -> Macro {
    let mut m = socket();
    let mut clip = m.clip.clone();
    clip.symbols[0].id = 7;
    clip.texts.clear();
    m.set_variant("B", String::new(), clip, String::new());
    m
}

#[test]
fn a_macro_is_inserted_as_the_combination_its_values_choose() {
    let (prj, m) = (Project::default(), socket());
    assert_eq!(m.problems(&prj), [""; 0]);
    let single = m.placed(&prj, &values(&[("ROOM", "Kitchen")])).unwrap();
    assert_eq!((single.clip.symbols[0].sym.as_str(), part_of(&single.clip)), ("inst_socket_outlet?outlets=1&usb=false", "SO-1"));
    assert_eq!(single.clip.texts[0].text, "Kitchen");
    // Only the parts it uses come along.
    let parts: Vec<&str> = single.clip.parts.iter().map(|p| p.number.as_str()).collect();
    assert_eq!(parts, ["SO-1", "BOX"]);
    // The preset names the outlets, USB follows from the only combination with three.
    let triple = m.placed(&prj, &m.value_sets[0].values).unwrap();
    assert_eq!((triple.clip.symbols[0].sym.as_str(), part_of(&triple.clip)), ("inst_socket_outlet?outlets=3&usb=true", "SO-3U"));
    assert_eq!(m.placed(&prj, &values(&[("outlets", "3.0"), ("usb", " ")])).unwrap(), triple);
}

#[test]
fn a_further_representation_type_takes_the_values_and_not_the_bindings() {
    use crate::macros::{MacroRepresentation, SINGLE_LINE};
    let (mut prj, mut m) = (Project::default(), socket());
    let child = m.children.keys().next().unwrap().clone();
    m.bindings.push(bind(&child, "device.description", r#""bound""#));
    let clip: Clip = from_value(json!({
        "symbols": [{"id": 9, "sym": "inst_socket_outlet", "tag": "-X1", "pos": {"x": 10, "y": 10}, "pins": ["1"]}],
        "texts": [{"id": 10, "pos": {"x": 20, "y": 10}, "text": "{outlets} x {part} {ROOM}", "size": 2.5}]
    }))
    .unwrap();
    assert!(!m.set_representation(MacroRepresentation { kind: SINGLE_LINE.into(), clip, ..Default::default() }).unwrap());
    let given = values(&[("outlets", "3"), ("ROOM", "Kitchen")]);
    let single = m.as_representation(SINGLE_LINE).unwrap();
    let placed = single.placed(&prj, &given).unwrap();
    assert_eq!((placed.clip.symbols[0].sym.as_str(), part_of(&placed.clip)), ("inst_socket_outlet?outlets=3&usb=true", "SO-3U"));
    assert_eq!(placed.clip.texts[0].text, "3 x SO-3U Kitchen");
    // The data of the part is that of the macro's own drawing.
    assert_eq!(placed.clip.parts.iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["SO-3U"]);
    assert_eq!(m.placed(&prj, &given).unwrap().clip.devices["-X1"].description, "bound");
    // The panel layout and the planned devices fill in the same texts.
    assert_eq!(m.texts(&given).unwrap()["part"], "SO-3U");
    // Its box keeps the type and follows the library.
    macro_boxes::place(&mut prj, 0, &single, &given, p(50.0, 50.0)).unwrap();
    let mut lib = MacroLibrary::default();
    lib.upsert(m);
    let b = &prj.pages[0].macro_boxes[0];
    assert_eq!((b.representation.as_str(), macro_boxes::state(&prj, &lib, b)), (SINGLE_LINE, State::Current));
    let id = b.id;
    prj.pages[0].texts[0].text = "changed".into();
    macro_boxes::save_to_library(&mut prj, 0, id, &mut lib).unwrap();
    let m = lib.get("Socket").unwrap();
    assert_eq!((m.representations[0].clip.texts[0].text.as_str(), m.clip.texts[0].text.as_str()), ("changed", "{ROOM}"));
    assert!(m.children.contains_key(&child) && m.combinations.len() == 2);
    // So it does in a library without the macro, from the one the project keeps.
    let id = prj.pages[0].macro_boxes[0].id;
    prj.pages[0].texts[0].text = "again".into();
    let mut empty = MacroLibrary::default();
    macro_boxes::save_to_library(&mut prj, 0, id, &mut empty).unwrap();
    let m = empty.get("Socket").unwrap();
    assert_eq!((m.representations[0].clip.texts[0].text.as_str(), m.clip.texts[0].text.as_str()), ("again", "{ROOM}"));
}

#[test]
fn a_combination_without_a_part_gets_none_of_another() {
    let (prj, mut m) = (Project::default(), socket());
    m.clip = m.placed(&prj, &values(&[("outlets", "1")])).unwrap().clip;
    m.clip.symbols[0].sym = "inst_socket_outlet".into();
    m.combinations[1].part.clear();
    let main = |m: &Macro, outlets: &str| m.placed(&prj, &values(&[("outlets", outlets)])).unwrap().clip.devices["-X1"].parts.iter().map(|p| p.number.clone()).collect::<Vec<_>>();
    assert_eq!((main(&m, "1"), main(&m, "3")), (vec!["SO-1".to_string()], vec![]));
    // One no combination names was drawn for all of them.
    m.clip.devices.get_mut("-X1").unwrap().parts[0].number = "BOX".into();
    assert_eq!(main(&m, "3"), ["BOX"]);
}

#[test]
fn a_part_bound_in_one_variant_is_given_to_the_device_of_the_other() {
    let (prj, mut m) = (Project::default(), with_variant());
    let child = m.children.keys().next().unwrap().clone();
    m.bindings.push(bind(&child, "part", "part"));
    let other = &mut m.variants[0].children;
    let own = other.remove(&child).unwrap();
    other.insert("other".into(), own);
    let b = m.placed(&prj, &values(&[("variant", "B"), ("outlets", "3")])).unwrap();
    assert_eq!(part_of(&b.clip), "SO-3U");
}

#[test]
fn values_without_a_combination_are_refused() {
    let (prj, mut m) = (Project::default(), socket());
    let e = m.placed(&prj, &values(&[("outlets", "3"), ("usb", "false")])).unwrap_err();
    assert!(e.contains("outlets=3, usb=false") && e.contains("outlets=1, usb=false; outlets=3, usb=true"), "{e}");
    assert!(m.placed(&prj, &values(&[("outlets", "2")])).is_err(), "not one of its values");
    // Two combinations fit and the defaults choose none of them: the open parameter is named.
    m.parameters[1].default = None;
    m.combinations.push(Combination { values: values(&[("outlets", "1"), ("usb", "true")]), part: "SO-1U".into() });
    let e = m.complete(&Values::new()).unwrap_err();
    assert!(e.ends_with("usb"), "{e}");
    // Without combinations a value that nobody gives is missing.
    m.combinations.clear();
    assert!(m.complete(&Values::new()).unwrap_err().contains("usb"));
}

#[test]
fn bindings_write_inputs_parts_texts_and_properties() {
    let prj = Project::default();
    let mut m = socket();
    m.parameters.push(Parameter { name: "ip".into(), kind: ParameterKind::Number, default: Some("44".into()), values: vec![] });
    m.children.insert("note".into(), Child { kind: ChildKind::Text, item: 1 });
    m.bindings = vec![
        bind("x1", "input.ip44", "ip >= 44"),
        bind("x1", "part", r#"part & "/W""#),
        bind("x1", "function.function_text", r#"if(usb, "With USB", "Plain")"#),
        bind("x1", "device.description", "outlets"),
        bind("note", "text", "part"),
    ];
    assert_eq!(m.problems(&prj), [""; 0]);
    let clip = m.placed(&prj, &values(&[("outlets", "3")])).unwrap().clip;
    assert_eq!(clip.symbols[0].sym, "inst_socket_outlet?ip44=true&outlets=3&usb=true");
    assert_eq!((part_of(&clip), clip.symbols[0].function_text.as_str()), ("SO-3U/W", "With USB"));
    assert_eq!((clip.devices["-X1"].description.as_str(), clip.texts[0].text.as_str()), ("3", "SO-3U"));
}

#[test]
fn a_binding_that_cannot_be_written_is_a_problem() {
    let prj = Project::default();
    for (b, told) in [
        (bind("x9", "text", "usb"), "x9"),
        (bind("x1", "input.colour", "usb"), "colour"),
        (bind("x1", "no.such", "usb"), "no.such"),
        (bind("x1", "function.function_text", "colour"), "colour"),
        (bind("x1", "function.function_text", "(("), "(("),
        (bind("", "text", "usb"), "text"),
    ] {
        let mut m = socket();
        m.bindings = vec![b.clone()];
        assert!(m.problems(&prj).iter().any(|p| p.contains(told)), "{b:?}: {:?}", m.problems(&prj));
    }
    let mut m = socket();
    m.parameters.push(Parameter { name: "Usb".into(), ..Default::default() });
    m.parameters.push(m.parameters[0].clone());
    m.parameters[1].default = Some("maybe".into());
    m.combinations.push(Combination { values: values(&[("outlets", "3")]), part: String::new() });
    m.combinations.push(Combination { values: values(&[("colour", "red")]), part: String::new() });
    assert!(m.problems(&prj).len() >= 5, "{:?}", m.problems(&prj));
    // A further placement shows the data of its function.
    let mut m = socket();
    m.clip.symbols.push(SymbolInst { id: 2, sym: "inst_socket_outlet".into(), tag: "-X1".into(), function: 1, ..Default::default() });
    m.children.insert("again".into(), Child { kind: ChildKind::Symbol, item: 2 });
    for (property, problems) in [("function.function_text", 1), ("device.function_text", 1), ("device.description", 0)] {
        m.bindings = vec![bind("again", property, "outlets")];
        assert_eq!(m.problems(&prj).len(), problems, "{property}");
    }
    // The part of a combination needs one device to go to.
    let mut m = socket();
    m.clip.symbols.push(SymbolInst { id: 2, sym: "motor3".into(), tag: "-M1".into(), ..Default::default() });
    assert_eq!(m.problems(&prj).len(), 1);
    assert!(m.placed(&prj, &Values::new()).is_err());
}

#[test]
fn a_value_or_a_binding_chooses_the_drawing() {
    let prj = Project::default();
    let mut m = with_variant();
    assert_eq!(m.variants[0].children["x1"].item, 7, "what is drawn alike keeps its key");
    assert_eq!(m.parameter_list()[0].values, ["A", "B"]);
    assert_eq!(m.placed(&prj, &Values::new()).unwrap().variant, "A");
    let b = m.placed(&prj, &values(&[("variant", "B")])).unwrap();
    assert_eq!((b.variant.as_str(), b.clip.symbols[0].id, b.clip.texts.len()), ("B", 7, 0));
    assert_eq!(m.with_variant("B").unwrap().placed(&prj, &Values::new()).unwrap(), b);
    assert!(m.with_variant("C").is_none());
    // The text is only on the first drawing: its binding is passed over on the other.
    m.children.insert("note".into(), Child { kind: ChildKind::Text, item: 1 });
    m.bindings = vec![bind("", VARIANT, r#"if(usb, "B", "A")"#), bind("note", "text", "outlets")];
    assert_eq!(m.problems(&prj), [""; 0]);
    assert_eq!(m.placed(&prj, &values(&[("outlets", "3")])).unwrap().variant, "B");
    assert_eq!(m.placed(&prj, &Values::new()).unwrap().clip.texts[0].text, "1");
}

#[test]
fn a_connection_point_with_a_wire_does_not_go() {
    let mut prj = Project::default();
    prj.symbols.push(from_value(json!({
        "key": "user:tap", "name": "Tap", "letter": "X",
        "inputs": [{"name": "usb", "kind": "bool", "default": "true"}],
        "pins": [{"label": "1", "pos": {"x": 0, "y": 0}}, {"label": "2", "pos": {"x": 10, "y": 0}, "when": "usb"}]
    })).unwrap());
    let mut m = socket();
    m.combinations.clear();
    m.clip.symbols[0].sym = "user:tap".into();
    m.clip.symbols[0].pins = vec!["1".into(), "2".into()];
    m.clip.symbol_defs = prj.symbols.clone();
    assert_eq!(m.placed(&prj, &values(&[("usb", "false")])).unwrap().clip.symbols[0].pins, ["1"]);
    m.clip.wires.push(Wire { id: 1, a: p(20.0, 10.0), b: p(20.0, 40.0), ..Default::default() });
    assert!(m.placed(&prj, &values(&[("usb", "false")])).is_err());
    assert_eq!(m.placed(&prj, &values(&[("usb", "true")])).unwrap().clip.wires, m.clip.wires);
}

#[test]
fn a_macro_without_parameters_stays_as_it_was() {
    let mut m = with_variant();
    (m.parameters, m.combinations) = Default::default();
    (m.children, m.variants[0].children) = Default::default();
    let json = serde_json::to_string(&m).unwrap();
    for field in ["parameters", "bindings", "combinations", "children", "wanted"] {
        assert!(!json.contains(field), "{field}");
    }
    assert_eq!(serde_json::to_string(&serde_json::from_str::<Macro>(&json).unwrap()).unwrap(), json);
    let prj = Project::default();
    let given = values(&[("ROOM", "Hall"), ("outlets", "3")]);
    assert_eq!(m.placed(&prj, &given).unwrap().clip, m.resolve(&given));
    assert_eq!(m.problems(&prj), [""; 0]);
    let mut page = Project::default();
    macro_boxes::place(&mut page, 0, &m, &given, p(50.0, 50.0)).unwrap();
    let b = &page.pages[0].macro_boxes[0];
    assert_eq!((b.source, &b.values), (macro_boxes::fingerprint(&m.clip), &given));
}

#[test]
fn a_box_keeps_the_values_given_and_is_updated_with_them() {
    let mut prj = Project::default();
    let mut lib = MacroLibrary { macros: vec![with_variant()] };
    macro_boxes::place(&mut prj, 0, &lib.macros[0], &values(&[("outlets", "3"), ("usb", "")]), p(50.0, 50.0)).unwrap();
    assert_eq!(prj.pages[0].macro_boxes[0].values, values(&[("outlets", "3")]));
    // A placeholder left blank is no parameter: an update must not show its name again.
    let mut other = Project::default();
    macro_boxes::place(&mut other, 0, &lib.macros[0], &values(&[("outlets", "3"), ("ROOM", "")]), p(50.0, 50.0)).unwrap();
    assert_eq!(other.pages[0].macro_boxes[0].values, values(&[("outlets", "3"), ("ROOM", "")]));
    assert_eq!(macro_boxes::state(&prj, &lib, &prj.pages[0].macro_boxes[0]), State::Current);
    lib.macros[0].combinations[1].part = "SO-3V".into();
    assert_eq!(macro_boxes::state(&prj, &lib, &prj.pages[0].macro_boxes[0]), State::Outdated);
    assert_eq!(macro_boxes::update(&mut prj, &lib).updated, 1);
    let tag = prj.pages[0].symbols[0].tag.clone();
    let main = |prj: &Project| prj.devices[&tag].parts.iter().map(|p| p.number.clone()).collect::<Vec<_>>();
    assert_eq!(main(&prj), ["SO-3V"]);
    // Values that follow change an input and a bound property of the device: it stays the same one.
    prj.devices.get_mut(&tag).unwrap().description = "Mine".into();
    lib.macros[0].combinations[1].values.insert("usb".into(), "false".into());
    lib.macros[0].combinations[0].values.insert("usb".into(), "true".into());
    lib.macros[0].bindings.push(bind("x1", "device.function_text", "outlets"));
    macro_boxes::update(&mut prj, &lib);
    let s = &prj.pages[0].symbols[0];
    assert_eq!((&s.tag, s.sym.as_str(), prj.devices[&tag].description.as_str()), (&tag, "inst_socket_outlet?outlets=3&usb=false", "Mine"));
    lib.macros[0].bindings.push(bind("x1", "device.description", r#"outlets & " outlets""#));
    macro_boxes::update(&mut prj, &lib);
    assert_eq!((prj.devices[&tag].description.as_str(), main(&prj)), ("3 outlets", vec!["SO-3V".to_string()]));
    // A macro that does not take the values any more leaves the box and says why.
    lib.macros[0].combinations.pop();
    let before = prj.pages[0].clone();
    let done = macro_boxes::update(&mut prj, &lib);
    assert_eq!((done.updated, done.refused.len()), (0, 1));
    assert_eq!(prj.pages[0], before);
}

#[test]
fn an_update_reaches_a_bound_property_stored_as_a_row_and_leaves_released_pages() {
    let mut prj = Project::default();
    let mut lib = MacroLibrary { macros: vec![socket()] };
    lib.macros[0].bindings.push(bind("x1", "device.rated_current", "outlets"));
    macro_boxes::place(&mut prj, 0, &lib.macros[0], &values(&[("outlets", "3")]), p(50.0, 50.0)).unwrap();
    let tag = prj.pages[0].symbols[0].tag.clone();
    let device = properties::Object::Device(tag.clone());
    let current = |prj: &Project| properties::stored(prj, &device, "device.rated_current").map(|v| v.into_owned());
    // As opening a file and an edit by hand do.
    properties::put(&mut prj, &device, "device.rated_current", "7");
    assert_eq!(current(&prj).as_deref(), Some("7"));
    let mut other = prj.pages[0].clone();
    other.id = prj.new_id();
    other.macro_boxes.clear();
    other.symbols[0].id = prj.new_id();
    other.symbols[0].template = 2;
    other.locked = true;
    prj.pages.push(other);
    lib.macros[0].combinations[1].part = "SO-3V".into();
    assert_eq!(macro_boxes::update(&mut prj, &lib).updated, 1);
    assert_eq!(prj.pages[1].symbols[0].template, 2, "a released page stays");
    // The value set by hand stays until its binding gives another.
    assert_eq!(current(&prj).as_deref(), Some("7"));
    lib.macros[0].bindings.last_mut().unwrap().value = "outlets & \"0\"".into();
    assert_eq!(macro_boxes::update(&mut prj, &lib).updated, 1);
    assert_eq!(current(&prj).as_deref(), Some("30"));
}

#[test]
fn the_project_keeps_a_macro_with_parameters_and_works_without_the_library() {
    let none = MacroLibrary::default();
    let mut prj = Project::default();
    let plain = Macro { name: "Plain".into(), clip: socket().clip, ..Default::default() };
    macro_boxes::place(&mut prj, 0, &plain, &Values::new(), p(50.0, 50.0)).unwrap();
    assert!(prj.component_classes.is_empty());
    // As the library has it, whatever variant was asked for.
    let m = with_variant();
    macro_boxes::place(&mut prj, 0, &m.with_variant("").unwrap(), &values(&[("outlets", "3")]), p(90.0, 50.0)).unwrap();
    assert_eq!(prj.component_classes, [m.clone().into()]);
    let kept = prj.component_classes.clone();
    macro_boxes::place(&mut prj, 0, &m, &values(&[("outlets", "1")]), p(130.0, 50.0)).unwrap();
    assert_eq!(prj.component_classes, kept);
    let state = |prj: &Project, lib: &MacroLibrary, i: usize| macro_boxes::state(prj, lib, &prj.pages[0].macro_boxes[i]);
    assert_eq!((state(&prj, &none, 0), state(&prj, &none, 1)), (State::Missing, State::Current));
    // A newer one of the library is taken with the update.
    let mut lib = MacroLibrary { macros: vec![m] };
    lib.macros[0].combinations[1].part = "SO-3V".into();
    assert_eq!(state(&prj, &lib, 1), State::Outdated);
    assert_eq!(macro_boxes::update(&mut prj, &lib).updated, 2);
    assert_eq!((prj.component_classes.len(), &*prj.component_classes[0]), (1, &lib.macros[0]));
    assert_eq!((state(&prj, &lib, 1), state(&prj, &none, 1)), (State::Current, State::Current));
    // Also one that changes no box.
    lib.macros[0].description = "Newer".into();
    assert_eq!(macro_boxes::update(&mut prj, &lib).updated, 0);
    assert_eq!(*prj.component_classes[0], lib.macros[0]);
    // Saving a box back into a library without the macro keeps its parameters.
    let (id, mut empty) = (prj.pages[0].macro_boxes[1].id, MacroLibrary::default());
    macro_boxes::save_to_library(&mut prj, 0, id, &mut empty).unwrap();
    assert_eq!((&empty.macros[0].parameters, &empty.macros[0].combinations), (&lib.macros[0].parameters, &lib.macros[0].combinations));
    assert_eq!(*prj.component_classes[0], empty.macros[0]);
    // The page of a page macro has a box: the project keeps the macro with it, and takes the newer one.
    let mut page = Macro { name: "Page".into(), kind: crate::macros::MacroKind::Page, ..socket() };
    crate::macros::insert_page(&mut prj, 0, &page, &Values::new()).unwrap();
    assert_eq!(prj.pages[1].macro_boxes[0].children.len(), 2);
    assert_eq!(crate::macros::kept(&prj, "Page"), Some(&page));
    page.description = "Newer".into();
    macro_boxes::update(&mut prj, &MacroLibrary { macros: vec![page.clone()] });
    assert_eq!(crate::macros::kept(&prj, "Page"), Some(&page));
}

#[test]
fn saving_a_box_keeps_the_parameters_and_the_other_variants() {
    for mut m in [with_variant(), Macro { parameters: vec![], combinations: vec![], ..with_variant() }] {
        m.value_sets.push(ValueSet { name: "Hall".into(), ..Default::default() });
        let mut prj = Project::default();
        let mut lib = MacroLibrary { macros: vec![m.clone()] };
        macro_boxes::place(&mut prj, 0, &m.with_variant("").unwrap(), &Values::new(), p(50.0, 50.0)).unwrap();
        let text = prj.new_id();
        prj.pages[0].texts.push(TextItem { id: text, pos: p(60.0, 60.0), text: "New".into(), size: 2.5, ..Default::default() });
        prj.pages[0].macro_boxes[0].items.push(text);
        let id = prj.pages[0].macro_boxes[0].id;
        macro_boxes::save_to_library(&mut prj, 0, id, &mut lib).unwrap();
        let saved = &lib.macros[0];
        assert!(saved.clip.texts.iter().any(|t| t.text == "New"));
        assert_eq!((&saved.variants, &saved.parameters, &saved.combinations, &saved.value_sets), (&m.variants, &m.parameters, &m.combinations, &m.value_sets));
        let key = saved.children["x1"];
        assert!(saved.clip.symbols.iter().any(|s| s.id == key.item), "the key goes to the new item");
        assert_eq!(macro_boxes::state(&prj, &lib, &prj.pages[0].macro_boxes[0]), State::Current);
        // The parts of the combinations that are not drawn stay in the library.
        assert_eq!(saved.clip.parts.iter().any(|p| p.number == "SO-3U"), m.is_class());
    }
}
