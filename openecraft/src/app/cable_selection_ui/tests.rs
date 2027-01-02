use super::*;
use super::super::test_steps::project;
use super::super::tests::opened_demo;
use openecraft_core::model::cable_selection::{CableChoice, CableSelection};

/// F09.9: a part only the parts library has comes into the project with the list, in one step, and a run finds it.
#[test]
fn a_part_of_the_library_comes_along_with_the_list() {
    let (_, mut app) = opened_demo();
    let part = openecraft_core::parts::Part { number: "LIB-5".into(), group: "Cables".into(), tech_data: "Cores: BN BK GY BU GNYE".into(), ..Default::default() };
    app.parts_db.push(part);
    let before = project(&app.session);
    let set = CableSelection { list: vec![CableChoice { part: "LIB-5".into(), ..Default::default() }], ..Default::default() };
    choose_from(&mut app.session, &app.parts_db, set.clone()).unwrap();
    assert_eq!(app.session.prj.wire_settings.cables, set);
    assert!(openecraft_core::parts::find_part(&app.session.prj, None, "LIB-5").is_some());
    let shown = app.plugins.command("cable_selection").unwrap();
    app.plugins.run(shown, &mut app.session.prj.clone(), json_args(&set).as_object().unwrap()).unwrap();
    app.session.undo();
    assert_eq!(project(&app.session), before);
}

/// The settings as the command takes them, which refuses a part it does not know.
fn json_args(set: &CableSelection) -> serde_json::Value {
    let list: Vec<serde_json::Value> = set.list.iter().map(|c| serde_json::json!({ "part": c.part, "max_voltage": c.max_voltage })).collect();
    serde_json::json!({ "list": list })
}
