use super::*;
use crate::builtin::step_testing::{refused, step, Chain};
use crate::builtin::testing::{new_session, run};

/// Classes of an invented system.
const LIST: &str = "system;code;name;parent\nTEST-1.0;12;Gadgets;\n;12-01;Blinkers;12\n;13;Horns;\n";

const CATALOG: &str = r#"<BMECAT version="2005">
  <HEADER><SUPPLIER><SUPPLIER_NAME>Sample Parts Ltd</SUPPLIER_NAME></SUPPLIER></HEADER>
  <T_NEW_CATALOG>
    <PRODUCT>
      <SUPPLIER_PID>100</SUPPLIER_PID>
      <PRODUCT_DETAILS><DESCRIPTION_SHORT>Blinker</DESCRIPTION_SHORT></PRODUCT_DETAILS>
      <PRODUCT_FEATURES>
        <FEATURE><FNAME>T001</FNAME><FVALUE>24</FVALUE><FUNIT>VLT</FUNIT></FEATURE>
      </PRODUCT_FEATURES>
    </PRODUCT>
    <PRODUCT><SUPPLIER_PID>200</SUPPLIER_PID><PRODUCT_DETAILS><DESCRIPTION_SHORT>Horn</DESCRIPTION_SHORT></PRODUCT_DETAILS></PRODUCT>
  </T_NEW_CATALOG>
</BMECAT>"#;

fn scheme() -> Value {
    json!({
        "name": "Sample", "suppliers": ["sample*"], "prefix": "SMP", "number": "{prefix}.{order}",
        "features": [{ "feature": "T001", "property": "part.voltage" }], "groups": [{ "class": "12", "group": "Signals", "subgroup": "Lamps" }],
    })
}

#[test]
fn a_catalog_is_imported_with_a_class_of_the_tree_and_the_scheme_is_used_again() {
    let mut s = new_session();
    run(&mut s, "set_parts_import_scheme", scheme()).unwrap();
    let args = json!({ "text": CATALOG, "class": "1201", "classes": LIST, "parts": ["SMP.100"] });
    let tried = run(&mut s, "import_catalog_parts", json!({ "text": CATALOG, "dry_run": true })).unwrap();
    assert_eq!((&tried["scheme"], &tried["count"], s.project().unwrap().parts.len()), (&json!("Sample"), &json!(2), 0));
    let read = run(&mut s, "import_catalog_parts", args).unwrap();
    assert_eq!((&read["scheme"], &read["count"], &read["replaced"]), (&json!("Sample"), &json!(1), &json!(0)));
    let part = s.project().unwrap().parts[0].clone();
    assert_eq!((part.number.as_str(), part.voltage.as_str(), part.group.as_str(), part.subgroup.as_str()), ("SMP.100", "24 V", "Signals", "Lamps"));
    assert_eq!((part.class.code.as_str(), part.class.name.as_str(), part.class.system.as_str()), ("12-01", "Blinkers", "TEST-1.0"));
    // The next catalog, without naming the scheme: the values go over those of the project, what it lacks stays.
    s.project_mut().unwrap().parts[0].picture = "AAAA".into();
    let args = json!({ "text": CATALOG.replace(">24<", ">230<"), "class": "1201", "classes": LIST, "parts": ["SMP.100"] });
    let again = run(&mut s, "import_catalog_parts", args).unwrap();
    assert_eq!((&again["scheme"], &again["replaced"]), (&json!("Sample"), &json!(1)));
    let part = &s.project().unwrap().parts[0];
    assert_eq!((part.voltage.as_str(), part.picture.as_str(), part.class.code.as_str()), ("230 V", "AAAA", "12-01"));
    assert_eq!(s.project().unwrap().parts.len(), 1);
}

#[test]
fn without_a_scheme_a_part_of_the_project_keeps_what_the_user_gave_it() {
    let mut s = new_session();
    run(&mut s, "import_catalog_parts", json!({ "text": CATALOG })).unwrap();
    let count = s.project().unwrap().parts.len();
    s.project_mut().unwrap().parts[0].manufacturer = "Own name".into();
    run(&mut s, "import_catalog_parts", json!({ "text": CATALOG })).unwrap();
    let parts = &s.project().unwrap().parts;
    assert_eq!((parts.len(), parts[0].manufacturer.as_str()), (count, "Own name"));
}

#[test]
fn what_cannot_be_imported_is_refused() {
    let mut s = new_session();
    let mut refused = |name: &str, args: Value| run(&mut s, name, args).unwrap_err();
    assert!(!refused("import_catalog_parts", json!({ "text": "code;name\n1;A\n" })).is_empty());
    assert!(refused("import_catalog_parts", json!({ "text": CATALOG, "scheme": "Gone" })).contains("Gone"));
    assert!(refused("import_catalog_parts", json!({ "text": CATALOG, "parts": ["SMP.9"] })).contains("SMP.9"));
    assert!(refused("import_catalog_parts", json!({ "text": CATALOG, "class": "99", "classes": LIST })).contains("99"));
    assert!(!refused("import_catalog_parts", json!({ "text": CATALOG, "classes": "code;name;parent\n1;A;1\n" })).is_empty());
    assert!(!refused("set_parts_import_scheme", json!({ "name": " " })).is_empty());
    assert!(refused("set_parts_import_scheme", json!({ "name": "Bad", "number": "{serial}" })).contains("serial"));
    assert!(refused("set_parts_import_scheme", json!({ "name": "Bad", "features": [{ "feature": "T", "property": "part.number" }] })).contains("part.number"));
    assert!(refused("set_parts_import_scheme", json!({ "name": "Bad", "features": [{ "feature": 1 }] })).contains("features"));
    assert!(refused("set_parts_import_scheme", json!({ "name": "Gone", "remove": true })).contains("Gone"));
    assert!(refused("list_part_classes", json!({ "classes": LIST, "parent": "77" })).contains("77"));
    assert!(refused("set_part_class", json!({ "parts": ["SMP.9"], "class": "12" })).contains("SMP.9"));
}

#[test]
fn classes_are_listed_and_given_to_parts() {
    let mut s = new_session();
    let codes = |v: &Value| v["classes"].as_array().unwrap().iter().map(|c| c["code"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let top = run(&mut s, "list_part_classes", json!({ "classes": LIST })).unwrap();
    assert_eq!((&top["system"], codes(&top)), (&json!("TEST-1.0"), vec!["12".to_string(), "13".to_string()]));
    assert_eq!(codes(&run(&mut s, "list_part_classes", json!({ "classes": LIST, "parent": "12" })).unwrap()), ["12-01"]);
    let found = run(&mut s, "list_part_classes", json!({ "classes": LIST, "find": "blink" })).unwrap();
    assert_eq!((codes(&found), &found["classes"][0]["path"]), (vec!["12-01".to_string()], &json!(["12", "12-01"])));
    run(&mut s, "set_parts_import_scheme", scheme()).unwrap();
    run(&mut s, "import_catalog_parts", json!({ "text": CATALOG })).unwrap();
    let set = run(&mut s, "set_part_class", json!({ "parts": ["SMP.200"], "class": "12-01", "classes": LIST, "scheme": "Sample" })).unwrap();
    assert_eq!((&set["parts"][0]["class"]["name"], &set["parts"][0]["group"]), (&json!("Blinkers"), &json!("Signals")));
    run(&mut s, "set_part_class", json!({ "parts": ["SMP.200"], "class": "" })).unwrap();
    assert!(s.project().unwrap().parts.iter().all(|p| p.class.is_empty()));
}

#[test]
fn the_commands_are_steps_that_undo() {
    let mut c = Chain::new(openecraft_core::sample::demo_project());
    c.step("set_parts_import_scheme", scheme());
    c.step("import_catalog_parts", json!({ "text": CATALOG }));
    c.step("set_part_class", json!({ "parts": ["SMP.100"], "class": "12" }));
    c.reads(CTX_COMMANDS, &[("list_parts_import_schemes", json!({})), ("list_part_classes", json!({ "classes": LIST }))]);
    assert!(refused(&c.plugins, &c.prj, "set_part_class", json!({ "parts": ["SMP.9"], "class": "12" })).contains("SMP.9"));
    let prj = step(&c.plugins, &c.prj, "set_parts_import_scheme", json!({ "name": "Sample", "remove": true }), true, &[]);
    assert!(prj.parts_import_schemes.is_empty() && !c.prj.parts_import_schemes.is_empty());
}
