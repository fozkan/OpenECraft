use super::*;
use crate::test_steps::{click, no_step, one_step, refused};
use openecraft_core::model::{Project, SymbolInst};

fn session() -> Session {
    let mut prj = Project::new_default();
    for (sym, y, text) in [("coil", 40.0, "Pump on"), ("no", 80.0, "pump"), ("nc", 120.0, "")] {
        let id = prj.new_id();
        prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), tag: "-K1".into(), function_text: text.into(), pos: openecraft_core::geom::p(40.0, y), ..Default::default() });
    }
    Session::new(prj, None)
}

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

fn texts(session: &Session) -> Vec<&str> {
    session.prj.pages[0].symbols.iter().map(|s| s.function_text.as_str()).collect()
}

#[test]
fn a_text_used_for_all_is_entered_as_one_step() {
    let mut session = session();
    let plugins = plugins();
    let mut d = Draft::new(&session, "-K1");
    assert!(!d.can_transfer(2), "an empty text is not carried over");
    no_step(&mut session, |s| d.apply(s, &plugins)).unwrap();
    // The first of the buttons, that of the coil.
    click(&egui::Context::default(), "Use for all", |ui| function_texts_form(ui, &mut d));
    assert!(d.rows.iter().all(|r| r.text == "Pump on") && !d.can_transfer(0));
    one_step(&mut session, "set_function_texts", |s| d.apply(s, &plugins)).unwrap();
    assert_eq!(texts(&session), ["Pump on"; 3]);
}

#[test]
fn a_change_of_the_project_keeps_what_was_typed() {
    let mut session = session();
    let plugins = plugins();
    let mut d = Draft::new(&session, "-K1");
    d.rows[2].text = "Lamp".into();
    let first = d.rows[0].function.id;
    super::super::plugins_ui::run_named(&mut session, &plugins, "set_function_texts", serde_json::json!({ "tag": "-K1", "texts": [{ "id": first, "text": "Motor" }] })).unwrap();
    assert!(d.refresh(&session));
    assert_eq!(d.rows.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["Motor", "pump", "Lamp"]);
    let stale = d.clone();
    super::super::plugins_ui::run_named(&mut session, &plugins, "rename_device", serde_json::json!({ "tag": "-K1", "new_tag": "-K5" })).unwrap();
    assert!(!d.refresh(&session), "the device is gone");
    refused(&mut session, |s| stale.apply(s, &plugins));
}
