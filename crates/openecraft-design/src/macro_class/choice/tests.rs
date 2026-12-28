use super::*;
use serde_json::{from_value, json};

fn values(list: &[(&str, &str)]) -> Values {
    list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn outlet(rows: serde_json::Value) -> Macro {
    from_value(json!({
        "name": "Socket",
        "parameters": [
            {"name": "outlets", "kind": "number", "default": "1", "values": ["1", "2", "3"]},
            {"name": "usb", "kind": "bool", "default": "false"},
            {"name": "colour", "kind": "text", "default": "white"}
        ],
        "combinations": rows
    }))
    .unwrap()
}

#[test]
fn only_values_with_a_combination_are_offered() {
    let mut m = outlet(json!([{"values": {"outlets": "3.0", "usb": "true"}}, {"values": {"outlets": "1", "usb": "false"}}, {"values": {"outlets": "1", "usb": "true"}}]));
    let of = |m: &Macro, i: usize| offered(m, &m.parameters[i]);
    assert_eq!((of(&m, 0), of(&m, 1), of(&m, 2)), (vec!["1".to_string(), "3".into()], vec!["true".to_string(), "false".into()], Vec::new()));
    // Free in a combination, or without combinations: every value.
    m.combinations[0].values.remove("outlets");
    assert_eq!(of(&m, 0), ["1", "2", "3"]);
    m.combinations.clear();
    assert_eq!((of(&m, 0).len(), of(&m, 1).len()), (3, 0));
}

#[test]
fn a_chosen_value_takes_the_place_of_those_it_has_no_combination_with() {
    let m = outlet(json!([{"values": {"outlets": "1", "usb": "false"}}, {"values": {"outlets": "3", "usb": "true"}}]));
    let single = values(&[("colour", "red"), ("outlets", "1"), ("usb", "false"), ("ROOM", "Kitchen")]);
    let triple = choose(&m, &single, "outlets", Some("3"));
    assert_eq!(triple, values(&[("colour", "red"), ("outlets", "3"), ("ROOM", "Kitchen")]));
    assert_eq!(m.complete(&triple).unwrap().values["usb"], "true");
    assert_eq!(choose(&m, &triple, "usb", Some("false")), values(&[("colour", "red"), ("usb", "false"), ("ROOM", "Kitchen")]));
    // Not given any more, and a value without a combination, which the macro refuses.
    assert_eq!(choose(&m, &triple, "outlets", None), values(&[("colour", "red"), ("ROOM", "Kitchen")]));
    assert!(m.complete(&choose(&m, &single, "outlets", Some("2"))).is_err());
}

#[test]
fn one_choice_is_always_enough() {
    // The default false has no combination with three outlets, and two are left.
    let m = outlet(json!([
        {"values": {"outlets": "1", "usb": "false", "colour": "white"}},
        {"values": {"outlets": "3", "usb": "true", "colour": "black"}},
        {"values": {"outlets": "3", "usb": "true", "colour": "red"}},
        {"values": {"outlets": "1", "usb": "true", "colour": "red"}}
    ]));
    let done = |given: &Values| m.complete(&choose(&m, given, "outlets", Some("3"))).unwrap().values["colour"].clone();
    assert_eq!(done(&Values::new()), "black", "the first one");
    assert_eq!(done(&values(&[("usb", "true"), ("outlets", "1")])), "red", "what is in effect");
}
