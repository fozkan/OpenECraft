use super::*;
use crate::testing::*;

fn demo() -> Session {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    s
}

#[test]
fn tables_are_read_changed_and_round_tripped() {
    let mut s = demo();
    let t = run(&mut s, "table_get", json!({ "table": "devices", "filter": "-K1" })).unwrap();
    assert_eq!(t["rows"][0]["key"], "-K1");
    assert_eq!(t["columns"][0], json!({ "name": "Device tag", "editable": true }));
    let r = run(&mut s, "table_set", json!({ "table": "devices", "key": "-K1", "column": "description", "value": "Main contactor" })).unwrap();
    assert_eq!(r["changed"], true);
    assert!(run(&mut s, "table_set", json!({ "table": "devices", "key": "-K1", "column": "Colour", "value": "x" })).unwrap_err().contains("Unknown column"));
    assert!(run(&mut s, "table_get", json!({ "table": "rockets" })).unwrap_err().contains("Unknown table"));
    let cables = run(&mut s, "table_get", json!({ "table": "cables" })).unwrap();
    assert_eq!(cables["rows"][0]["Cable"], "-W1");
    let r = run(&mut s, "table_set", json!({ "table": "cables", "key": cables["rows"][0]["key"].as_str().unwrap(), "column": "Length", "value": "20" })).unwrap();
    assert_eq!(r["changed"], true);

    let r = run(&mut s, "table_replace", json!({ "table": "devices", "column": "Description", "find": "Main", "replace": "Motor" })).unwrap();
    assert_eq!(r["changed"], 1);
    assert_eq!(s.project().unwrap().devices["-K1"].description, "Motor contactor");

    let dir = temp_dir("tables");
    let file = dir.join("devices.csv");
    run(&mut s, "table_get", json!({ "table": "devices", "path": file.to_str().unwrap() })).unwrap();
    let csv = std::fs::read_to_string(&file).unwrap().replace("Motor contactor", "Spare contactor");
    std::fs::write(&file, csv).unwrap();
    let r = run(&mut s, "table_import", json!({ "table": "devices", "path": file.to_str().unwrap() })).unwrap();
    assert_eq!((r["changed"].as_u64(), r["problems"].as_array().map(|p| p.len())), (Some(1), Some(0)));
    assert_eq!(s.project().unwrap().devices["-K1"].description, "Spare contactor");
}

#[test]
fn table_shows_a_defined_quantity_in_the_unit_asked_and_sets_it() {
    let motor = |t: &Value| t["rows"].as_array().unwrap().iter().find(|r| r["key"] == "-M1").unwrap()["Drive power"].clone();
    let mut s = demo();
    run(&mut s, "define_property", json!({ "key": "user.drive_power", "name": "Drive power", "class": "device", "type": "quantity", "unit_group": "power", "unit": "kW" })).unwrap();
    run(&mut s, "set_properties", json!({ "object": "device:-M1", "values": { "user.drive_power": "1.5 kW" } })).unwrap();
    let t = run(&mut s, "table_get", json!({ "table": "devices", "filter": "-M1" })).unwrap();
    assert_eq!(motor(&t), "1.5 kW");
    assert_eq!(t["columns"].as_array().unwrap().last().unwrap(), &json!({ "name": "Drive power", "editable": true, "property": "user.drive_power", "unit": "kW" }));
    let t = run(&mut s, "table_get", json!({ "table": "devices", "filter": "-M1", "units": { "user.drive_power": "W" } })).unwrap();
    assert_eq!(motor(&t), "1500 W");
    let r = run(&mut s, "table_set", json!({ "table": "devices", "key": "-M1", "column": "Drive power", "value": "2 kW" })).unwrap();
    assert_eq!(r["changed"], true);
    let t = run(&mut s, "table_get", json!({ "table": "devices", "filter": "-M1" })).unwrap();
    assert_eq!(motor(&t), "2 kW");
}

#[test]
fn a_table_import_is_one_named_step() {
    let mut s = demo();
    run(&mut s, "table_set", json!({ "table": "devices", "key": "-K1", "column": "description", "value": "Main contactor" })).unwrap();
    let file = temp_dir("table-step").join("devices.csv");
    run(&mut s, "table_get", json!({ "table": "devices", "path": file.to_str().unwrap() })).unwrap();
    let csv = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, csv.replace("Main contactor", "Spare contactor")).unwrap();
    let r = one_step(&mut s, "table_import", json!({ "table": "devices", "path": file.to_str().unwrap() }), "table_import");
    assert!(r["changed"].as_u64().unwrap() >= 1);
    refused(&mut s, "table_import", json!({ "table": "rockets", "path": file.to_str().unwrap() }));
    refused(&mut s, "table_import", json!({ "table": "devices", "path": file.with_extension("none").to_str().unwrap() }));
    // The same file again changes nothing and makes no step.
    let steps = s.steps();
    assert_eq!(run(&mut s, "table_import", json!({ "table": "devices", "path": file.to_str().unwrap() })).unwrap()["changed"], 0);
    assert_eq!(s.steps(), steps);
}

#[test]
fn a_price_that_is_not_a_number_is_reported_not_stored() {
    let mut s = demo();
    let file = temp_dir("table-nan").join("parts.csv");
    run(&mut s, "table_get", json!({ "table": "parts", "path": file.to_str().unwrap() })).unwrap();
    let csv = std::fs::read_to_string(&file).unwrap();
    let mut lines: Vec<String> = csv.lines().map(String::from).collect();
    let header: Vec<&str> = lines[0].split(';').collect();
    let col = header.iter().position(|h| *h == "Price").expect("a price column");
    for bad in ["nan", "NaN", "inf"] {
        let mut cells: Vec<String> = lines[1].split(';').map(String::from).collect();
        cells[col] = bad.into();
        lines[1] = cells.join(";");
        std::fs::write(&file, lines.join("\n")).unwrap();
        let (before, steps) = (s.project().unwrap().clone(), s.steps());
        let r = run(&mut s, "table_import", json!({ "table": "parts", "path": file.to_str().unwrap() })).unwrap();
        assert_eq!(r["changed"], 0, "{bad}");
        assert!(r["problems"][0].as_str().unwrap().contains("Not a number"), "{bad}: {r}");
        assert!(*s.project().unwrap() == before && s.steps() == steps, "{bad}: nothing stored, no step");
    }
}

#[test]
fn a_table_goes_through_an_excel_workbook() {
    use openecraft_core::xlsx;
    let mut s = demo();
    let dir = temp_dir("table-xlsx");
    let file = dir.join("devices.XLSX");
    let path = file.to_str().unwrap();
    let r = run(&mut s, "table_get", json!({ "table": "devices", "filter": "-K1", "path": path })).unwrap();
    assert_eq!(r["path"], path);
    let mut sheets = xlsx::read(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(sheets[0].1.len() as u64, r["rows"].as_u64().unwrap() + 1);
    let before = s.project().unwrap().clone();
    let import = json!({ "table": "devices", "path": path });
    assert_eq!(run(&mut s, "table_import", import.clone()).unwrap(), json!({ "changed": 0, "created": [], "problems": [] }));
    assert!(*s.project().unwrap() == before);

    let k1 = sheets[0].1.iter_mut().find(|r| r[0] == "-K1").unwrap();
    k1[3] = "Main contactor".into();
    // Told apart by its content, whatever the name.
    let renamed = dir.join("devices.csv");
    std::fs::write(&renamed, xlsx::write(&sheets)).unwrap();
    let r = one_step(&mut s, "table_import", json!({ "table": "devices", "path": renamed.to_str().unwrap() }), "table_import");
    assert_eq!(r, json!({ "changed": 1, "created": [], "problems": [] }));
    assert_eq!(s.project().unwrap().devices["-K1"].description, "Main contactor");
    std::fs::write(&file, b"\xd0\xcf\x11\xe0").unwrap();
    refused(&mut s, "table_import", import);
}

#[test]
fn a_table_import_leaves_out_what_a_working_section_keeps() {
    use openecraft_core::forms::{ReportRoot, ViewDef};
    let mut s = demo();
    let mut prj = Project::clone(s.project().unwrap());
    prj.forms.view_defs.push(ViewDef { name: "Kept".into(), root: ReportRoot::Device, filter: "device.tag = \"-K1\"".into(), working_section: true, ..Default::default() });
    let limit = held::take(&prj, "sub", "Kept").unwrap();
    held::hold(&mut prj.subprojects, limit);
    s.replace(prj, None);
    let kept = s.project().unwrap().devices["-K1"].description.clone();
    let file = temp_dir("table-kept").join("devices.csv");
    std::fs::write(&file, "Key;Description\n-K1;New text\n-M1;New text\n").unwrap();
    let r = run(&mut s, "table_import", json!({ "table": "devices", "path": file.to_str().unwrap() })).unwrap();
    assert_eq!((&r["changed"], &r["kept_by_working_sections"]), (&json!(1), &json!(1)), "{r}");
    assert!(r["kept_because"].as_str().unwrap().contains("Kept (sub)"), "{r}");
    let devices = &s.project().unwrap().devices;
    assert_eq!((devices["-K1"].description.as_str(), devices["-M1"].description.as_str()), (kept.as_str(), "New text"));
}
