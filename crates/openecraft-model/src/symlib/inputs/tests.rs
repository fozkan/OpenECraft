use super::*;
use crate::geom::p;
use crate::model::symlib::UserPin;
use crate::symbols::{Anchor, PropertyBlock};

fn input(name: &str, kind: InputKind, default: Option<&str>, values: &[&str]) -> SymbolInput {
    SymbolInput { name: name.into(), kind, default: default.map(str::to_string), values: values.iter().map(|v| v.to_string()).collect() }
}

fn values(list: &[(&str, &str)]) -> Values {
    list.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect()
}

fn text(t: &str) -> Prim {
    Prim::Text { pos: p(0.0, 0.0), text: t.into(), size: 2.0, anchor: Anchor::Left, angle: None, color: None, width_factor: 1.0 }
}

fn when(when: &str, draw: Prim) -> Prim {
    Prim::When { when: when.into(), draw: Box::new(draw) }
}

fn pin(label: &str, when: &str) -> UserPin {
    UserPin { pos: p(label.len() as f32 * 4.0, 0.0), label: label.into(), when: when.into(), ..Default::default() }
}

/// A socket outlet: single to quadruple, with USB and IP44.
fn socket() -> UserSymbol {
    UserSymbol {
        key: "user:socket".into(),
        inputs: vec![
            input("outlets", InputKind::Number, Some("1"), &["1", "2", "3", "4"]),
            input("usb", InputKind::Bool, Some("false"), &[]),
            input("ip44", InputKind::Bool, Some("false"), &[]),
        ],
        prims: vec![text("1"), when("outlets >= 2", text("2")), when("outlets >= 3", text("3")), when("outlets >= 4", text("4")), when("usb", text("USB")), when("ip44", text("IP44"))],
        pins: vec![pin("L", ""), pin("DATA", "usb"), pin("PE", "")],
        ..Default::default()
    }
}

fn texts(u: &UserSymbol) -> Vec<String> {
    u.prims.iter().map(|x| if let Prim::Text { text, .. } = x { text.clone() } else { panic!("{x:?}") }).collect()
}

#[test]
fn one_socket_outlet_draws_all_sixteen_combinations() {
    let u = socket();
    for outlets in 1..=4 {
        for usb in [false, true] {
            for ip44 in [false, true] {
                let (drawn, pins) = resolve(&u, &values(&[("outlets", &outlets.to_string()), ("usb", &usb.to_string()), ("ip44", &ip44.to_string())]));
                let mut expected: Vec<String> = (1..=outlets).map(|i| i.to_string()).collect();
                expected.extend(usb.then(|| "USB".to_string()));
                expected.extend(ip44.then(|| "IP44".to_string()));
                assert_eq!(texts(&drawn), expected);
                assert_eq!(pins, if usb { vec![0, 1, 2] } else { vec![0, 2] });
                assert_eq!(drawn.pins.len(), pins.len());
                assert!(!is_conditional(&drawn), "nothing after it sees a condition");
            }
        }
    }
    assert_eq!(texts(&resolve(&u, &Values::new()).0), ["1"], "without values the defaults draw");
}

#[test]
fn a_symbol_without_conditions_is_the_symbol_itself() {
    let u = UserSymbol { pins: vec![pin("1", "")], prims: vec![text("a")], ..Default::default() };
    assert!(matches!(resolve(&u, &Values::new()).0, Cow::Borrowed(_)));
}

#[test]
fn whatever_names_a_connection_point_follows_it() {
    let field = |i| Prim::Field { kind: FieldKind::Pin(i), pos: p(0.0, 0.0), size: 2.0, anchor: Anchor::Left, angle: None };
    let block = Prim::PropertyBlock(PropertyBlock {
        rows: vec![BlockRow::Field(FieldKind::Pin(0)), BlockRow::Field(FieldKind::Pin(1)), BlockRow::Field(FieldKind::Pin(2)), BlockRow::Text("t".into())],
        pos: p(0.0, 0.0), step: p(0.0, 3.0), size: 2.0, anchor: Anchor::Left, angle: 0.0, align: crate::symbols::BlockAlign::Start, color: None,
    });
    let mut u = socket();
    u.prims = vec![field(0), field(1), field(2), block];
    u.bridges = vec![(0, 1), (0, 2)];
    u.fluid_ports = [(1, crate::symbols::PortKind::ALL[0]), (2, crate::symbols::PortKind::ALL[1])].into();
    u.pin_directions = [(1, 3), (2, 5)].into();
    u.pin_label_sides = [(1, crate::symbols::LabelSide::Left), (2, crate::symbols::LabelSide::Right)].into();
    u.plc_channels = vec![crate::symbols::PlcChannelDef { pins: vec![0, 1, 2], signal_pin: Some(2), ..Default::default() }, crate::symbols::PlcChannelDef { pins: vec![1], signal_pin: Some(1), ..Default::default() }];
    let (d, _) = resolve(&u, &Values::new());
    let kinds: Vec<_> = d.prims.iter().filter_map(|x| if let Prim::Field { kind, .. } = x { Some(*kind) } else { None }).collect();
    assert_eq!(kinds, [FieldKind::Pin(0), FieldKind::Pin(1)]);
    let Some(Prim::PropertyBlock(b)) = d.prims.last() else { panic!() };
    assert_eq!(b.rows, [BlockRow::Field(FieldKind::Pin(0)), BlockRow::Field(FieldKind::Pin(1)), BlockRow::Text("t".into())]);
    assert_eq!(d.bridges, [(0, 1)]);
    assert_eq!(d.fluid_ports, [(1, crate::symbols::PortKind::ALL[1])].into());
    assert_eq!(d.pin_directions, [(1, 5)].into());
    assert_eq!(d.pin_label_sides, [(1, crate::symbols::LabelSide::Right)].into());
    assert_eq!((d.plc_channels[0].pins.clone(), d.plc_channels[0].signal_pin), (vec![0, 1], Some(1)));
    assert_eq!((d.plc_channels[1].pins.clone(), d.plc_channels[1].signal_pin), (vec![], None));
}

#[test]
fn a_condition_that_cannot_be_decided_shows_its_element() {
    let mut u = socket();
    u.inputs[1].default = None;
    assert_eq!(resolve(&u, &Values::new()).1, [0, 1, 2], "no value and no default");
    assert_eq!(resolve(&u, &values(&[("usb", "maybe")])).1, [0, 1, 2], "a value the input does not take");
    for broken in ["gone", "usb and", "1 / 0 > 2"] {
        u.pins[1].when = broken.into();
        assert_eq!(resolve(&u, &values(&[("usb", "false")])).1, [0, 1, 2], "{broken}");
    }
}

#[test]
fn nested_conditions_have_to_hold_together() {
    let mut u = socket();
    u.prims = vec![when("usb", when("ip44", text("both")))];
    assert!(resolve(&u, &values(&[("usb", "true")])).0.prims.is_empty());
    assert_eq!(texts(&resolve(&u, &values(&[("usb", "true"), ("ip44", "true")])).0), ["both"]);
}

#[test]
fn keys_keep_values_and_scale() {
    let list = values(&[("outlets", "3"), ("label", "50 % & ä=ö? @2"), ("blank", "")]);
    let key = with_values("user:socket@0.5", &list);
    assert_eq!(scale_of(&key).1, 0.5, "{key}");
    assert!(!key.contains(' ') && key.contains('ä'), "{key}");
    assert_eq!((library_key(&key), values_of(&key)), ("user:socket", list.clone()));
    assert_eq!(with_values(&key, &values_of(&key)), key, "one spelling for the same values");
    assert_eq!(with_values(&key, &Values::new()), "user:socket@0.5");
    assert_eq!(placed_as("user:other", &key), key.replace("user:socket", "user:other"));
    assert_eq!(with_values("inst_socket_outlet", &values(&[("usb", "true")])), "inst_socket_outlet?usb=true", "a shipped symbol takes them too");
    // Keys that only look alike stay whole.
    for key in ["user:what?", "user:a?b", "user:a?B=1"] {
        assert_eq!((library_key(key), values_of(key)), (key, Values::new()));
    }
}

#[test]
fn values_are_checked_against_their_input() {
    let u = socket();
    assert_eq!(checked(&u.inputs, &values(&[("outlets", " 3.0 "), ("usb", "true")])), Ok(values(&[("outlets", "3"), ("usb", "true")])));
    for (name, value) in [("outlets", "5"), ("outlets", "three"), ("usb", "yes"), ("colour", "red")] {
        assert!(checked(&u.inputs, &values(&[(name, value)])).is_err(), "{name} {value}");
    }
    let current = [input("current", InputKind::Number, None, &["16 A", "32 A"])];
    assert_eq!(checked(&current, &values(&[("current", "16 A")])), Ok(values(&[("current", "16 A")])));
    assert_eq!(holds(&current, "current > 20 A", &values(&[("current", "32 A")])), Ok(true));
    assert_eq!(holds(&current, "current > 20 A", &values(&[("current", "16 A")])), Ok(false));
}

#[test]
fn problems_name_what_is_wrong_with_inputs_and_conditions() {
    assert!(problems(&socket()).is_empty());
    let mut u = socket();
    u.inputs.push(input("usb", InputKind::Bool, Some("no"), &[]));
    u.inputs.push(input("Two words", InputKind::Text, None, &[]));
    u.inputs.push(input("and", InputKind::Text, None, &[]));
    u.pins[1].when = "colour == \"red\"".into();
    u.prims.push(when("usb and", text("x")));
    let found = problems(&u);
    assert_eq!(found.len(), 6, "{found:#?}");
    assert!(found.iter().any(|m| m.contains("colour")), "{found:#?}");
}

#[test]
fn a_symbol_without_inputs_is_saved_as_before() {
    let u = UserSymbol { key: "user:a".into(), pins: vec![pin("1", "")], prims: vec![text("a")], ..Default::default() };
    let json = serde_json::to_string(&u).unwrap();
    assert!(!json.contains("inputs") && !json.contains("when"), "{json}");
    let json = serde_json::to_string(&socket()).unwrap();
    let back: UserSymbol = serde_json::from_str(&json).unwrap();
    assert_eq!(back.inputs, socket().inputs);
    assert_eq!((back.prims, back.pins[1].when.as_str()), (socket().prims, "usb"));
    assert!(json.contains(r#"{"name":"outlets","kind":"number","default":"1","values":["1","2","3","4"]}"#), "{json}");
}
