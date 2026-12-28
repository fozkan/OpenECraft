use super::*;
use openecraft_core::geom::p;
use openecraft_core::macro_boxes;
use serde_json::{from_value, json};

fn socket() -> Macro {
    let mut m: Macro = from_value(json!({
        "name": "Socket",
        "clip": {
            "symbols": [{"id": 1, "sym": "inst_socket_outlet", "tag": "-X1", "pos": {"x": 10, "y": 10}, "pins": ["1"]}],
            "texts": [{"id": 1, "pos": {"x": 20, "y": 10}, "text": "Note", "size": 2.5}]
        },
        "parameters": [{"name": "outlets", "kind": "number", "default": "1"}],
        "bindings": [{"child": "x1", "property": "input.usb", "value": "outlets > 1"}]
    }))
    .unwrap();
    m.name_children();
    m
}

#[test]
fn a_selection_inside_a_placed_macro_shows_its_values() {
    let mut prj = Project::default();
    let ids = macro_boxes::place(&mut prj, 0, &socket(), &Values::new(), p(50.0, 50.0)).unwrap();
    let name = |prj: &Project, ids: &BTreeSet<u64>| placed_macro(prj, 0, ids).map(|(b, _)| b.name.clone());
    assert_eq!(name(&prj, &ids).as_deref(), Some("Socket"));
    for id in &ids {
        assert!(name(&prj, &[*id].into()).is_some());
    }
    let more = ids.iter().copied().chain([999]).collect();
    assert_eq!((name(&prj, &more), name(&prj, &BTreeSet::new())), (None, None));
    // Its inputs are given by the parameter of their name and by the binding.
    let symbol = prj.pages[0].symbols[0].id;
    assert_eq!(["outlets", "usb", "ip44"].map(|input| giver(&prj, 0, symbol, input)), [Some("Socket"), Some("Socket"), None]);
    // Without parameters there is nothing to choose.
    let plain = Macro { name: "Plain".into(), clip: socket().clip, ..Default::default() };
    let ids = macro_boxes::place(&mut prj, 0, &plain, &Values::new(), p(90.0, 50.0)).unwrap();
    assert_eq!(name(&prj, &ids), None);
}

#[test]
fn a_page_of_a_macro_shows_its_values_without_a_selection() {
    let mut prj = Project::default();
    let m = Macro { kind: MacroKind::Page, ..socket() };
    let at = macros::insert_page(&mut prj, 0, &m, &Values::new()).unwrap();
    assert!(placed_macro(&prj, at, &BTreeSet::new()).is_some());
    // The page of a generator is changed by its rule alone.
    prj.pages[at].macro_boxes[0].made_by = Some(Default::default());
    assert!(placed_macro(&prj, at, &BTreeSet::new()).is_none());
}
