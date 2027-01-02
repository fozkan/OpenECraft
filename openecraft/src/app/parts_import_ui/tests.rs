use super::*;
// uses of the module
use crate::style::Level;
use openecraft_edz::report::{PartFacts, Report};
use openecraft_edz::report::{Item, Kind, Problem, Source};

fn source(name: &str) -> Source {
    Source::read(name, b"number;description\nA.1;Relay\n")
}

fn facts(number: &str, problems: Vec<Problem>) -> PartFacts {
    PartFacts { number: number.into(), description: format!("Part {number}"), items: vec![Item::Picture, Item::NoModel], problems }
}

fn app() -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    (app, ctx)
}

#[test]
fn the_headline_tells_the_result_and_its_level() {
    let one = Report { source: source("parts.csv"), outcome: Ok(vec![facts("A.1", Vec::new())]), merged: 0 };
    assert_eq!(headline(&one), (Level::Ok, "Imported A.1 into the parts database".to_string()));
    let unresolved = Report { source: source("parts.csv"), outcome: Ok(vec![facts("A.1", Vec::new()), facts("A.2", vec![Problem::Unresolved(vec![Default::default(); 2])])]), merged: 1 };
    assert_eq!(headline(&unresolved), (Level::Warning, "Imported 2 parts into the database".to_string()));
    assert_eq!(headline(&Report::failed(source("parts.csv"), "no parts".into())), (Level::Error, "parts.csv could not be imported as parts.".to_string()));
    // A file without a name (from Vault).
    assert_eq!(headline(&Report::failed(source(""), "no parts".into())).1, "The file could not be imported as parts.");
}

#[test]
fn the_file_is_told_by_name_kind_and_size() {
    assert_eq!(file_line(&Report::failed(source(r"C:\parts\parts.csv"), String::new())), "parts.csv · CSV · 1 kB");
    assert_eq!(file_line(&Report::failed(source(""), String::new())), "CSV · 1 kB");
    assert_eq!(source("x").kind, Kind::Csv);
}

#[test]
fn the_message_of_an_import_lists_its_parts_or_its_reason() {
    let many = Report { source: source("parts.csv"), outcome: Ok((1..=7).map(|i| facts(&format!("A.{i}"), Vec::new())).collect()), merged: 2 };
    let m = message(&many);
    assert_eq!((m.level, m.text.as_str()), (Level::Ok, "Imported 7 parts into the database"));
    assert_eq!(m.detail, "A.1, A.2, A.3, A.4, A.5, …\nMerged with the parts already known: 2");
    let one = Report { source: source("parts.csv"), outcome: Ok(vec![facts("A.1", Vec::new())]), merged: 0 };
    assert_eq!(message(&one).detail, "Part A.1");
    let failed = message(&Report::failed(source("parts.csv"), "no parts".into()));
    assert_eq!((failed.level, failed.detail.as_str()), (Level::Error, "no parts"));
}

#[test]
fn the_dialog_opens_on_the_first_part_with_a_problem() {
    let parts = vec![facts("A.1", Vec::new()), facts("A.2", vec![Problem::Unresolved(vec![Default::default()])]), facts("A.3", vec![Problem::Unresolved(vec![Default::default()])])];
    assert_eq!(PartsImport::new(Report { source: source("x"), outcome: Ok(parts), merged: 0 }).selected, 1);
    assert_eq!(PartsImport::new(Report { source: source("x"), outcome: Ok(vec![facts("A.1", Vec::new())]), merged: 0 }).selected, 0);
    assert_eq!(PartsImport::new(Report::failed(source("x"), "no".into())).selected, 0);
}

#[test]
fn an_import_opens_its_dialog_with_the_facts_of_the_parts() {
    let (mut app, ctx) = app();
    let part = parts::Part { number: "TEST.IMPORT-1".into(), description: "Relay".into(), manufacturer: "TEST".into(), ..Default::default() };
    app.add_parts(&ctx, Ok(vec![part]), false, source("parts.csv"), None);
    assert!(app.parts_db.iter().any(|p| p.number == "TEST.IMPORT-1"));
    let import = app.parts_import.as_ref().unwrap();
    let imported = import.report.outcome.as_ref().unwrap();
    assert_eq!(imported.len(), 1);
    assert_eq!(imported[0].items, [Item::Manufacturer("TEST".into()), Item::NoFrontView, Item::NoModel]);
    assert!(!import.report.reportable());
    let last = app.messages.last().unwrap();
    assert_eq!((last.level, last.text.as_str()), (Level::Ok, "Imported TEST.IMPORT-1 into the parts database"));
    // The dialog draws, also with a part selected that is gone.
    app.parts_import.as_mut().unwrap().selected = 9;
    ctx.run_ui(egui::RawInput::default(), |ui| app.parts_import_window(ui.ctx())).drop_without_applying_deltas();
    assert_eq!(app.parts_import.as_ref().unwrap().selected, 0);
}

#[test]
fn a_failed_import_opens_its_dialog_and_fills_in_the_bug_report() {
    let (mut app, ctx) = app();
    app.add_parts(&ctx, Err("the file has no column with part numbers".into()), false, source("parts.csv"), None);
    let report = app.parts_import.as_ref().unwrap().report.clone();
    assert_eq!(report.outcome, Err("the file has no column with part numbers".to_string()));
    assert_eq!(app.messages.last().unwrap().level, Level::Error);
    // A file without parts is a failure too.
    app.add_parts(&ctx, Ok(Vec::new()), false, source("empty.csv"), None);
    assert_eq!(app.parts_import.as_ref().unwrap().report.outcome, Err("the file contains no parts".to_string()));

    // Report a bug: the form is filled in and takes the details of the import along.
    app.bug_report_about = Some(report.issue());
    app.bug_report_wanted = true;
    ctx.run_ui(egui::RawInput::default(), |ui| app.bug_report_window(ui.ctx())).drop_without_applying_deltas();
    assert!(app.bug_report_about.is_none() && !app.bug_report_wanted);
    let draft = app.bug_report.draft.as_ref().unwrap();
    assert_eq!(draft.title, "Parts import failed: the file has no column with part numbers");
    assert!(draft.what.starts_with("Importing `parts.csv` as parts failed"));
    assert!(draft.steps.contains("Choose `parts.csv`"));
    assert!(draft.details.contains("### Project") && draft.details.contains("### Parts import\n- File: `parts.csv`, 29 bytes, CSV"), "{}", draft.details);
    assert!(draft.details.trim_end().ends_with("- Result: failed: the file has no column with part numbers"), "{}", draft.details);
}

#[test]
fn an_import_takes_the_names_of_the_manufacturers_of_the_database() {
    let (mut app, ctx) = app();
    app.parts_db.manufacturers.set(Some("SE"), "SE", "Sample Cables").unwrap();
    app.import_parts(&ctx, "part.xml", br#"<partsmanagement><part P_ARTICLE_PARTNR="SE.TEST-1" P_ARTICLE_MANUFACTURER="SE"/></partsmanagement>"#);
    while !app.jobs.is_empty() {
        app.poll_jobs(&ctx);
        std::thread::yield_now();
    }
    assert_eq!(app.parts_db.get("SE.TEST-1").unwrap().manufacturer, "Sample Cables");
}

#[test]
fn the_dialog_lists_the_missing_connections_under_their_problem() {
    let placement = openecraft_core::symlib::ema::Reference { master: "LIB/7/0".into(), designations: vec!["1".into(), "2".into()], device: "-Q1".into(), ..Default::default() };
    let part = facts("A.1", vec![Problem::Unresolved(vec![openecraft_edz::report::Missing { representation: "1/0".into(), placement }])]);
    let ctx = egui::Context::default();
    let mut full = ctx.run_ui(egui::RawInput::default(), |ui| part_facts(ui, &part, egui::Color32::RED));
    let texts: Vec<String> = std::mem::take(&mut full.shapes).into_iter().filter_map(|s| if let egui::Shape::Text(t) = s.shape { Some(t.galley.text().to_string()) } else { None }).collect();
    full.drop_without_applying_deltas();
    let at = |text: &str| texts.iter().position(|t| t == text).unwrap_or_else(|| panic!("{text}: {texts:?}"));
    assert!(at("Connections of the EPLAN macro missing in its symbols: 2") < at("-Q1 · 1, 2 · LIB/7/0: the library symbol is not in the file"));
}
