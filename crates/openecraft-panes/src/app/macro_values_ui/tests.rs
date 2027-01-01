use super::*;
use openecraft_core::geom::p;
use openecraft_core::macros;
use serde_json::{from_value, json};

const NONE: MacroLibrary = MacroLibrary { macros: Vec::new(), order: BTreeMap::new() };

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
    let name = |prj: &Project, ids: &BTreeSet<u64>| placed_macro(prj, &NONE, 0, ids).map(|(b, _)| b.name.clone());
    assert_eq!(name(&prj, &ids).as_deref(), Some("Socket"));
    for id in &ids {
        assert!(name(&prj, &[*id].into()).is_some());
    }
    let more = ids.iter().copied().chain([999]).collect();
    assert_eq!((name(&prj, &more), name(&prj, &BTreeSet::new())), (None, None));
    // Its inputs are given by the parameter of their name and by the binding.
    let symbol = prj.pages[0].symbols[0].id;
    assert_eq!(["outlets", "usb", "ip44"].map(|input| giver(&prj, 0, symbol, input)), [Some("Socket"), Some("Socket"), None]);
    // One the project does not keep is found in the library alone.
    let mut plain = Macro { name: "Plain".into(), clip: socket().clip, ..Default::default() };
    plain.clip.texts[0].text = "{ROOM}".into();
    let ids = macro_boxes::place(&mut prj, 0, &plain, &Values::new(), p(90.0, 50.0)).unwrap();
    assert_eq!(name(&prj, &ids), None);
    let mut lib = MacroLibrary { macros: vec![plain], ..Default::default() };
    assert_eq!(placed_macro(&prj, &lib, 0, &ids).map(|(b, _)| b.name.as_str()), Some("Plain"));
    // One without any value does not hide the box of another macro around it.
    lib.macros[0].clip.texts[0].text = "Note".into();
    assert!(placed_macro(&prj, &lib, 0, &ids).is_none());
    let outer = macro_boxes::MacroBox { id: 900, ..prj.pages[0].macro_boxes[0].clone() };
    prj.pages[0].macro_boxes.push(macro_boxes::MacroBox { items: ids.iter().copied().collect(), ..outer });
    assert_eq!(placed_macro(&prj, &lib, 0, &ids).map(|(b, _)| b.name.as_str()), Some("Socket"));
}

#[test]
fn a_page_of_a_macro_shows_its_values_without_a_selection() {
    let mut prj = Project::default();
    let m = Macro { kind: MacroKind::Page, ..socket() };
    let at = macros::insert_page(&mut prj, 0, &m, &Values::new()).unwrap();
    assert!(placed_macro(&prj, &NONE, at, &BTreeSet::new()).is_some());
    // The page of a generator is changed by its rule alone.
    prj.pages[at].macro_boxes[0].made_by = Some(Default::default());
    assert!(placed_macro(&prj, &NONE, at, &BTreeSet::new()).is_none());
}

/// F12.3: the placeholders and the value sets of a macro without parameters, which the project does not keep.
#[test]
fn a_value_set_chosen_in_properties_changes_the_placed_macro() {
    use crate::app::properties_panel::properties_pane;
    use crate::app::testkit::{click, frame, PropertiesKit};
    let m: Macro = from_value(json!({
        "name": "Pump",
        "clip": {
            "symbols": [{"id": 1, "sym": "lamp", "tag": "-P90", "pins": ["1", "2"], "pos": {"x": 10, "y": 10}}],
            "texts": [{"id": 2, "pos": {"x": 20, "y": 10}, "text": "{POWER}", "size": 2.5}]
        },
        "value_sets": [{"name": "Large", "values": {"POWER": "5.5 kW"}}, {"name": "Open", "values": {"POWER": ""}}]
    }))
    .unwrap();
    let mut prj = Project::default();
    let ids = macro_boxes::place(&mut prj, 0, &m, &[("POWER".to_string(), "1 kW".to_string())].into(), p(50.0, 50.0)).unwrap();
    prj.sync_device_ids();
    let mut kit = PropertiesKit::new(prj, 0);
    kit.editor.selection = ids;
    let ctx = egui::Context::default();
    let pane = |kit: &mut PropertiesKit, ui: &mut egui::Ui| {
        let idx = kit.session.index.clone();
        properties_pane(kit.state(), &idx, ui)
    };
    let shown = frame(&ctx, Vec::new(), &mut |ui| pane(&mut kit, ui)).1;
    assert!(shown.iter().all(|(t, _)| t != "{POWER}"), "nobody knows the macro");
    kit.macro_lib.macros.push(m);
    let shown = frame(&ctx, Vec::new(), &mut |ui| pane(&mut kit, ui)).1;
    assert!(shown.iter().any(|(t, _)| t == "{POWER}") && shown.iter().any(|(t, _)| t == "1 kW"), "{shown:?}");
    click(&ctx, "value set…", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    let out = click(&ctx, "Large", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    assert!(out.messages.is_empty());
    let page = &kit.session.prj.pages[0];
    assert_eq!((page.texts[0].text.as_str(), page.macro_boxes[0].values["POWER"].as_str()), ("5.5 kW", "5.5 kW"));
    kit.session.undo();
    assert_eq!(kit.session.prj.pages[0].texts[0].text, "1 kW");
}
