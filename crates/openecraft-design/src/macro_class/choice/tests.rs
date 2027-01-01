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

#[test]
fn a_value_set_takes_the_place_of_the_values_and_tells_whether_it_fits() {
    let mut m = outlet(json!([{"values": {"outlets": "1", "usb": "false"}}, {"values": {"outlets": "3", "usb": "true"}}]));
    let set = |name: &str, list: &[(&str, &str)]| ValueSet { name: name.into(), values: values(list) };
    m.value_sets = vec![set("Single", &[("outlets", "1"), ("usb", ""), ("ROOM", "Hall")]), set("Triple", &[("outlets", "3")]), set("None", &[("outlets", "2")])];
    let given = values(&[("outlets", "1"), ("usb", "false"), ("colour", "red"), ("ROOM", "Kitchen")]);
    m.clip.texts.push(from_value(json!({"id": 1, "text": "{ROOM}"})).unwrap());
    let found: Vec<(String, Values, bool)> = value_sets(&m, &given).into_iter().map(|set| (set.name, set.values, set.refused.is_none())).collect();
    // What a set leaves open follows from its values, and a placeholder it does not name stays.
    assert_eq!(found[0], ("Single".into(), values(&[("outlets", "1"), ("ROOM", "Hall")]), true));
    assert_eq!(found[1], ("Triple".into(), values(&[("outlets", "3"), ("ROOM", "Kitchen")]), true));
    assert_eq!((found[2].0.as_str(), found[2].2), ("None", false));
    // Blank is not named, as the list of the sets writes it, and a name the macro reads no more is passed over.
    let open = set("Open", &[("outlets", "3"), ("ROOM", " "), ("FLOOR", "2")]);
    assert_eq!(with_set(&m, &given, &open), found[1].1);
}

#[test]
fn a_value_set_that_does_not_go_with_the_variant_does_not_fit() {
    let mut m = outlet(json!([{"values": {"variant": "A", "outlets": "1"}}, {"values": {"variant": "B", "outlets": "3"}}]));
    m.variants.push(crate::macros::MacroVariant { name: "B".into(), ..Default::default() });
    m.value_sets = vec![ValueSet { name: "Triple".into(), values: values(&[("outlets", "3")]) }];
    let fits = |m: &Macro, given: &Values| value_sets(m, given).iter().all(|set| set.refused.is_none());
    assert_eq!([fits(&m.with_variant("A").unwrap(), &Values::new()), fits(&m.with_variant("B").unwrap(), &Values::new())], [false, true]);
    // The variant a placed macro was given stays.
    assert!(!fits(&m, &values(&[("variant", "A")])));
}
