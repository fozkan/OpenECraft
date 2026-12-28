use super::*;
use crate::testing::*;
use serde_json::json;

fn demo() -> Session {
    let mut s = session();
    run(&mut s, "new_project", json!({ "name": "Demo", "demo": true })).unwrap();
    s
}

#[test]
fn export_per_language_and_csv_round_trip() {
    let mut s = demo();
    run(&mut s, "set_translation", json!({ "text": "Power supply conveyor motor", "language": "de", "translation": "Einspeisung Förderbandmotor" })).unwrap();
    let page = s.project().unwrap().pages.iter().find(|p| p.description == "Power supply conveyor motor").unwrap().name.clone();
    let svg = run(&mut s, "export", json!({ "format": "svg", "page": page, "language": "de" })).unwrap();
    assert!(svg.as_str().unwrap().contains("Einspeisung Förderbandmotor"));
    assert!(run(&mut s, "export", json!({ "format": "pdf", "language": "it" })).unwrap_err().contains("not a language of the project"));
    let csv = run(&mut s, "export", json!({ "format": "dictionary" })).unwrap();
    assert!(csv.as_str().unwrap().starts_with("en;de\n"));
    let v = run(&mut s, "import_dictionary", json!({ "csv": "en;fr\nPower supply conveyor motor;Alimentation du moteur\n" })).unwrap();
    assert_eq!(v["imported"], 1);
    assert_eq!(v["targets"].as_array().unwrap().len(), 2);
    assert!(run(&mut s, "import_dictionary", json!({})).is_err());
}

#[test]
fn a_dictionary_import_is_one_named_step() {
    let mut s = demo();
    let v = one_step(&mut s, "import_dictionary", json!({ "csv": "en;fr\nPower supply conveyor motor;Alimentation du moteur\n" }), "import_dictionary");
    assert_eq!(v["imported"], 1);
    refused(&mut s, "import_dictionary", json!({}));
    refused(&mut s, "import_dictionary", json!({ "path": "no/such/file.csv" }));
}

#[test]
fn a_dictionary_is_imported_into_a_shared_file_and_shown() {
    let file = temp_dir("system-dictionary").join("company").join("dictionary.csv");
    let file = file.to_str().unwrap();
    let mut s = session();
    let v = run(&mut s, "import_system_dictionary", json!({ "csv": "en\tde_DE\tfr_FR\nMotor\tMotor\tMoteur\nPump\tPumpe\t\n", "file": file })).unwrap();
    assert_eq!((v["imported"].as_u64(), v["entries"].as_u64()), (Some(2), Some(2)));
    let v = run(&mut s, "import_system_dictionary", json!({ "csv": "en;de-de\nPump;Kreiselpumpe\nValve;Ventil\n", "file": file })).unwrap();
    assert_eq!((v["imported"].as_u64(), v["entries"].as_u64()), (Some(2), Some(3)), "a second import adds to the file and wins");
    let v = run(&mut s, "system_dictionary", json!({ "file": file })).unwrap();
    assert_eq!(v["languages"], json!(["de-de", "en", "fr-fr"]), "the language of the lines too");
    let dict = openecraft_client::places::read_dictionary(std::path::Path::new(file)).unwrap();
    assert_eq!(dict["Pump"]["de-de"], "Kreiselpumpe");
    assert!(run(&mut s, "import_system_dictionary", json!({ "file": file })).is_err());
}

#[test]
fn an_import_that_names_a_placeholder_its_line_lacks_changes_nothing() {
    let file = temp_dir("system-placeholders").join("dictionary.csv");
    let file = file.to_str().unwrap();
    let mut s = demo();
    let bad = "en;de\nPump;Pumpe\nMotor %0;Motor %1\n";
    refused(&mut s, "import_dictionary", json!({ "csv": bad }));
    run(&mut s, "import_system_dictionary", json!({ "csv": "en;de\nMotor %0;Antrieb %0\n", "file": file })).unwrap();
    assert!(run(&mut s, "import_system_dictionary", json!({ "csv": bad, "file": file })).unwrap_err().contains("%1"));
    let dict = openecraft_client::places::read_dictionary(std::path::Path::new(file)).unwrap();
    assert_eq!((dict.len(), dict["Motor %0"]["de"].as_str()), (1, "Antrieb %0"));
}

#[test]
fn the_missing_words_of_two_pages_go_out_per_language_and_come_back_as_one_step() {
    let dir = temp_dir("missing-words");
    let mut s = demo();
    run(&mut s, "set_project_languages", json!({ "source": "en", "targets": "de fr" })).unwrap();
    let pages = s.project().unwrap().pages.iter().filter(|p| p.symbols.iter().any(|s| !s.function_text.is_empty())).take(2).map(openecraft_core::structure::page_full_name).collect::<Vec<_>>().join("; ");
    let open = |s: &mut Session, lang: &str| run(s, "missing_words", json!({ "language": lang, "pages": pages })).unwrap()[0]["words"].as_array().unwrap().len();
    let (german, french) = (open(&mut s, "de"), open(&mut s, "fr"));
    assert!(german > 0);
    let export = json!({ "format": "missing_words", "page": pages, "options": "target=de" });
    let csv = run(&mut s, "export", export.clone()).unwrap().as_str().unwrap().to_string();
    assert_eq!(csv.lines().next(), Some("\u{feff}en;used_in;de"));
    let mut in_german = export;
    in_german["language"] = "de".into();
    assert_eq!(run(&mut s, "export", in_german).unwrap().as_str(), Some(csv.as_str()), "the texts stay in the source language whatever language is asked for");
    let xlsx = dir.join("words.xlsx");
    run(&mut s, "export", json!({ "format": "missing_words_xlsx", "page": pages, "options": "target=de", "path": xlsx.to_str().unwrap() })).unwrap();
    let mut rows = openecraft_core::xlsx::read(&std::fs::read(&xlsx).unwrap()).unwrap().remove(0).1;
    assert_eq!(rows.len(), german + 1);
    for r in rows.iter_mut().skip(1) {
        let text = r[0].clone();
        r.resize(3, String::new());
        r[2] = format!("[de] {text}");
    }
    std::fs::write(&xlsx, openecraft_core::xlsx::write_exact(&[("Sheet1".into(), rows)])).unwrap();
    let before = s.project().unwrap().clone();
    let dry = run(&mut s, "import_into", json!({ "path": xlsx.to_str().unwrap() })).unwrap();
    assert_eq!((dry["merger"].as_str(), dry["applied"].as_bool(), dry["changed"].as_u64()), (Some("missing_words"), Some(false), Some(german as u64)));
    assert_eq!(s.project().unwrap(), &before);
    one_step(&mut s, "import_into", json!({ "path": xlsx.to_str().unwrap(), "dry_run": false }), "import_into");
    assert_eq!((open(&mut s, "de"), open(&mut s, "fr")), (0, french));
}
