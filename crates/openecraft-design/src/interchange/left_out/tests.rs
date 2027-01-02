use super::*;
use crate::model::{Page, SymbolInst};

fn project() -> Project {
    let mut project = Project::default();
    project.pages.clear();
    let mut page = Page::default();
    (page.id, page.name) = (7, "3".into());
    page.symbols.push(SymbolInst { id: 8, ..Default::default() });
    project.pages.push(page);
    project.foreign_keys.put("eplan", "17/1", Some(8));
    project
}

#[test]
fn a_row_goes_to_its_object_else_to_its_page() {
    let mut project = project();
    let entry = |page, object: &str| Entry { kind: Kind::Tag, page, page_name: "old".into(), item: "-K1".into(), object: object.into(), count: 1, ..Default::default() };
    keep(&mut project, "eplan", vec![entry(7, "17/1"), entry(7, "17/2"), entry(0, "4/9")]);
    let t = table(&project);
    assert_eq!(t.targets, [Some((0, 8)), Some((0, 0)), None]);
    // The page has the name it has now; one left out the name of the file.
    assert_eq!(t.rows.iter().map(|r| r[0].as_str()).collect::<Vec<_>>(), ["3", "3", "old"]);
    assert_eq!(t.rows[0][1..], ["Device left without its tag", "-K1", "", "1", "17/1"]);
}

#[test]
fn the_list_is_shown_in_the_language_of_the_user() {
    let mut project = project();
    keep(&mut project, "eplan", vec![Entry { kind: Kind::Property, item: "O17 20011".into(), name: "Function text".into(), value: "Pumpe".into(), ..Default::default() }]);
    let row = |lang| openecraft_i18n::with_lang(lang, || table(&project).rows[0].clone());
    assert_eq!(row(openecraft_i18n::Lang::En)[1..5], ["Property not read", "Function text (O17 20011)", "Pumpe", ""]);
    assert_eq!(row(openecraft_i18n::Lang::De)[1..3], ["Eigenschaft nicht gelesen", "Funktionstext (O17 20011)"]);
}

#[test]
fn the_list_is_replaced_and_an_empty_one_kept_nowhere() {
    let mut project = project();
    keep(&mut project, "eplan", vec![Entry { count: 2, ..Default::default() }]);
    keep(&mut project, "eplan", vec![Entry { count: 3, ..Default::default() }]);
    assert_eq!(kept(&project), ("eplan".to_string(), vec![Entry { count: 3, ..Default::default() }]));
    keep(&mut project, "eplan", Vec::new());
    assert!(project.import_sources.is_empty());
    assert!(table(&project).rows.is_empty());
}

#[test]
fn a_kind_of_a_newer_version_is_a_record() {
    let mut project = project();
    project.import_sources.insert(SOURCE.into(), Shared::new(serde_json::json!({ "system": "eplan", "entries": [{ "kind": "hologram", "item": "O999" }] })));
    let (_, entries) = kept(&project);
    assert_eq!((entries[0].kind, entries[0].item.as_str()), (Kind::Record, "O999"));
}
