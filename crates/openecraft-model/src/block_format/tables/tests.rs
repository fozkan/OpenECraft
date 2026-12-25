use super::*;
use crate::model::properties::{DataType, FormatDef, Group, ObjectClass, PropDef, Replacement};
use crate::model::{DeviceData, Project};
use crate::properties::{self, define, get, set, Object};

fn table(name: &str, entries: &[(&str, &str)], fallback: bool) -> ReplacementTable {
    ReplacementTable { name: name.into(), entries: entries.iter().map(|(f, t)| Replacement { value: (*f).into(), text: (*t).into() }).collect(), fallback }
}

fn project() -> Project {
    let mut prj = Project::default();
    prj.devices.insert("-M1".into(), DeviceData::default());
    prj
}

fn dev() -> Object {
    Object::Device("-M1".into())
}

fn user(key: &str) -> PropDef {
    PropDef { key: key.into(), name: key.into(), class: ObjectClass::Device, group: Group::User, ty: DataType::Text, ..Default::default() }
}

fn block(key: &str, text: &str) -> PropDef {
    PropDef { override_levels: vec!["library".into()], format: FormatDef { text: text.into(), ..Default::default() }, ..user(key) }
}

/// A project with the colours at both levels and a property that shows the colour of `user.core`.
fn coloured() -> Project {
    let mut prj = project();
    define(&mut prj, user("user.core")).unwrap();
    define_table(&mut prj, Level::Global, table("colours", &[("PE", "green-yellow"), ("N", "blue"), ("L1", "black")], false));
    define_table(&mut prj, Level::Project, table("colours", &[("PE", "gn-ye")], false));
    define(&mut prj, block("user.colour", "replace(user.core, \"colours\")")).unwrap();
    prj
}

fn define_table(prj: &mut Project, level: Level, t: ReplacementTable) {
    define_in(&mut prj.property_db, level, t);
}

fn define_in(db: &mut Library, level: Level, t: ReplacementTable) {
    super::define(db, level, t).unwrap();
}

fn colour(prj: &mut Project, core: &str) -> String {
    set(prj, &dev(), "user.core", core).unwrap();
    get(prj, &dev(), "user.colour")
}

#[test]
fn the_project_table_wins_over_the_global_one_of_the_same_name() {
    let mut prj = coloured();
    assert_eq!(colour(&mut prj, "PE"), "gn-ye");
}

#[test]
fn a_project_table_without_a_fallback_does_not_ask_the_global_one() {
    let mut prj = coloured();
    assert_eq!(colour(&mut prj, "N"), "N");
}

#[test]
fn a_project_table_with_a_fallback_asks_the_global_one_for_what_it_lacks() {
    let mut prj = coloured();
    define_table(&mut prj, Level::Project, table("colours", &[("PE", "gn-ye")], true));
    assert_eq!(colour(&mut prj, "PE"), "gn-ye");
    assert_eq!(colour(&mut prj, "N"), "blue");
    assert_eq!(colour(&mut prj, "L2"), "L2", "listed nowhere: unchanged");
}

#[test]
fn the_global_table_is_used_where_the_project_has_none() {
    let mut prj = coloured();
    prj.property_db.project_replacements.clear();
    assert_eq!(colour(&mut prj, "N"), "blue");
}

#[test]
fn the_local_table_wins_and_falls_through_to_the_project_and_the_global_one() {
    let mut prj = coloured();
    define_table(&mut prj, Level::Project, table("colours", &[("PE", "gn-ye")], true));
    define(&mut prj, block("user.local", "replace(user.core, [[\"PE\", \"local\"]], \"colours\")")).unwrap();
    let local = |prj: &mut Project, core: &str| {
        set(prj, &dev(), "user.core", core).unwrap();
        get(prj, &dev(), "user.local")
    };
    assert_eq!(local(&mut prj, "PE"), "local", "local first");
    assert_eq!(local(&mut prj, "N"), "blue", "then the project's table, which falls back to the global one");
    assert_eq!(local(&mut prj, "X"), "X");
}

#[test]
fn lookup_gives_nothing_for_a_table_no_level_has() {
    let prj = coloured();
    assert_eq!(lookup(&prj, "nothing", "PE"), Err(NoTable));
    assert_eq!(lookup(&prj, "colours", "PE"), Ok(Some("gn-ye".to_string())));
    assert_eq!(lookup(&prj, "colours", "X"), Ok(None));
}

#[test]
fn a_format_naming_a_table_nobody_has_is_found_by_the_check_and_gives_an_error_value() {
    let mut prj = project();
    define(&mut prj, user("user.core")).unwrap();
    let text = "replace(user.core, \"colours\")";
    // As for a property defined later, the format is saved; the check says what is missing.
    define(&mut prj, block("user.colour", text)).unwrap();
    let checked = crate::block_format::check(&prj, ObjectClass::Device, text);
    assert_eq!(checked.errors.len(), 1);
    assert!(checked.errors[0].contains("colours"), "{:?}", checked.errors);
    set(&mut prj, &dev(), "user.core", "PE").unwrap();
    assert_eq!(get(&prj, &dev(), "user.colour"), crate::block_format::ERROR_TEXT);
    assert!(crate::block_format::error(&prj, &dev(), "user.colour").unwrap().contains("No replacement table colours"));
    // With the table at either level the check is clean and the value is there.
    define_table(&mut prj, Level::Global, table("colours", &[("PE", "green-yellow")], false));
    assert!(crate::block_format::check(&prj, ObjectClass::Device, text).errors.is_empty());
    assert_eq!(get(&prj, &dev(), "user.colour"), "green-yellow");
}

#[test]
fn a_table_a_format_names_cannot_be_removed_while_it_is_the_last_of_its_name() {
    let mut prj = coloured();
    // The project's table goes: the global one of the name stays.
    assert_eq!(remove(&mut prj, Level::Project, "colours"), Ok(1));
    // The global one is the last now.
    let e = remove(&mut prj, Level::Global, "colours").unwrap_err();
    assert!(e.contains("colours") && e.contains("user.colour"), "{e}");
    assert_eq!(prj.property_db.replacements.len(), 1, "kept");
    // Without the format it goes.
    properties::undefine(&mut prj, "user.colour").unwrap();
    assert_eq!(remove(&mut prj, Level::Global, "colours"), Ok(3));
    assert!(prj.property_db.replacements.is_empty());
}

#[test]
fn a_table_a_format_names_in_the_third_value_is_in_use_too() {
    let mut prj = project();
    define(&mut prj, user("user.core")).unwrap();
    define_table(&mut prj, Level::Global, table("colours", &[("PE", "green")], false));
    define(&mut prj, block("user.colour", "replace(user.core, [[\"N\", \"blue\"]], \"colours\")")).unwrap();
    assert_eq!(used(&prj), [("colours".to_string(), "user.colour".to_string())]);
    assert!(remove(&mut prj, Level::Global, "colours").is_err());
}

#[test]
fn removing_a_table_that_does_not_exist_is_an_error() {
    let mut prj = project();
    let e = remove(&mut prj, Level::Project, "none").unwrap_err();
    assert!(e.contains("none"), "{e}");
}

#[test]
fn defining_a_table_replaces_the_one_of_its_name_at_that_level_only() {
    let mut db = Library::default();
    define_in(&mut db, Level::Global, table("a", &[("x", "1")], false));
    define_in(&mut db, Level::Project, table("a", &[("x", "2")], false));
    define_in(&mut db, Level::Global, table("a", &[("x", "3")], false));
    assert_eq!(db.replacements.len(), 1);
    assert_eq!(db.replacements[0].entries[0].text, "3");
    assert_eq!(db.project_replacements[0].entries[0].text, "2");
}

#[test]
fn a_table_must_have_a_name_unique_values_and_no_fallback_at_the_global_level() {
    let mut db = Library::default();
    assert!(super::define(&mut db, Level::Project, table(" ", &[], false)).is_err());
    assert!(super::define(&mut db, Level::Project, table(" a", &[], false)).is_err());
    assert!(super::define(&mut db, Level::Project, table("a", &[("x", "1"), ("x", "2")], false)).unwrap_err().contains("twice"));
    assert!(super::define(&mut db, Level::Global, table("a", &[], true)).is_err());
    assert!(db.replacements.is_empty() && db.project_replacements.is_empty());
}

#[test]
fn the_levels_have_keys() {
    for l in Level::ALL {
        assert_eq!(Level::from_key(l.key()), Some(l));
    }
    assert_eq!(Level::from_key(" global "), Some(Level::Global));
    assert_eq!(Level::from_key("local"), None);
}

#[test]
fn old_files_load_and_tables_are_saved_only_when_there_are_some() {
    let old = r#"{"properties":[{"id":65536,"key":"user.note","name":"Note","class":"Device","group":"User","type":"Text"}]}"#;
    let lib = Library::from_json(old).unwrap();
    assert!(lib.replacements.is_empty() && lib.project_replacements.is_empty());
    let saved = lib.to_json();
    assert!(!saved.contains("replacements"), "{saved}");
    let mut prj = project();
    assert!(!prj.to_json().contains("replacements"));
    define_table(&mut prj, Level::Project, table("p", &[("a", "b")], true));
    define_table(&mut prj, Level::Global, table("g", &[("c", "d")], false));
    // A project with tables and nothing else keeps them in its file.
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(back.property_db, prj.property_db);
    assert!(back.property_db.project_replacements[0].fallback);
}

#[test]
fn the_library_file_has_the_global_tables_and_not_the_projects() {
    let prj = coloured();
    let file = prj.property_db.for_export();
    assert_eq!(file.replacements, prj.property_db.replacements);
    assert!(file.project_replacements.is_empty());
    let json = file.to_json();
    assert!(json.contains("green-yellow") && !json.contains("gn-ye"), "{json}");

    // Importing it into another project brings the global tables and the format that uses them.
    let mut other = project();
    let n = properties::merge_library(&mut other, Library::from_json(&json).unwrap());
    assert_eq!(n, 3);
    assert_eq!(other.property_db.replacements, prj.property_db.replacements);
    assert!(other.property_db.project_replacements.is_empty());
    set(&mut other, &dev(), "user.core", "N").unwrap();
    assert_eq!(get(&other, &dev(), "user.colour"), "blue");
    // The same table imported again replaces it, it is not doubled.
    properties::merge_library(&mut other, Library::from_json(&json).unwrap());
    assert_eq!(other.property_db.replacements.len(), 1);
}

/// Puts a table into the library of `standard`.
fn in_standard(prj: &mut Project, standard: &str, t: ReplacementTable) {
    prj.standards.libraries.entry(standard.into()).or_default().table.push(t);
}

#[test]
fn a_format_reads_the_table_of_a_standard_and_the_projects_own_level_still_wins() {
    let mut prj = coloured();
    in_standard(&mut prj, "acme", table("colours", &[("PE", "GNYE"), ("N", "BU")], false));
    prj.property_db.project_replacements.clear();
    assert_eq!(colour(&mut prj, "N"), "blue", "acme is not in the list");
    prj.standards.order = vec!["acme".into()];
    assert_eq!(colour(&mut prj, "N"), "BU");
    assert_eq!(colour(&mut prj, "L1"), "L1", "acme's table is taken whole, not mixed with General's");
    define_table(&mut prj, Level::Project, table("colours", &[("PE", "gn-ye")], false));
    assert_eq!(colour(&mut prj, "PE"), "gn-ye");
    define_table(&mut prj, Level::Project, table("colours", &[("PE", "gn-ye")], true));
    assert_eq!(colour(&mut prj, "PE"), "gn-ye");
    assert_eq!(colour(&mut prj, "N"), "BU", "the fallback asks the standards");
}

#[test]
fn a_format_may_name_a_table_only_a_standard_has() {
    let mut prj = project();
    define(&mut prj, user("user.core")).unwrap();
    let text = "replace(user.core, \"colours\")";
    define(&mut prj, block("user.colour", text)).unwrap();
    let errors = |prj: &Project| crate::block_format::check(prj, ObjectClass::Device, text).errors;
    assert_eq!(errors(&prj).len(), 1);
    in_standard(&mut prj, "acme", table("colours", &[("PE", "GNYE")], false));
    prj.standards.order = vec!["acme".into()];
    assert!(errors(&prj).is_empty());
    assert_eq!(colour(&mut prj, "PE"), "GNYE");
}

#[test]
fn a_shadowed_global_table_is_not_removed_and_a_project_table_may_go_while_a_standard_has_it() {
    let mut prj = coloured();
    prj.property_db.replacements.clear();
    in_standard(&mut prj, "acme", table("colours", &[("PE", "GNYE")], false));
    prj.standards.order = vec!["acme".into()];
    assert_eq!(remove(&mut prj, Level::Project, "colours"), Ok(1));
    define_table(&mut prj, Level::Global, table("colours", &[("PE", "green-yellow")], false));
    assert!(remove(&mut prj, Level::Global, "colours").unwrap_err().contains("acme"));
}

#[test]
fn tables_named_by_report_and_view_definitions_are_in_use() {
    let mut prj = project();
    define_table(&mut prj, Level::Global, table("colours", &[("PE", "green-yellow")], false));
    let format = "replace(core, \"colours\")";
    prj.forms.report_defs.push(serde_json::from_value(serde_json::json!({ "name": "cores", "columns": [{ "title": "Colour", "format": format }, { "title": "Again", "format": format }] })).unwrap());
    prj.forms.view_defs.push(serde_json::from_value(serde_json::json!({ "name": "tree", "filter": format })).unwrap());
    let used_by = |by: &str| ("colours".to_string(), by.to_string());
    assert_eq!(used(&prj), [used_by("cores"), used_by("tree")]);
    assert!(remove(&mut prj, Level::Global, "colours").unwrap_err().contains("cores"));
    // The project's own table hides the global one whole unless it falls back.
    define_table(&mut prj, Level::Project, table("colours", &[], false));
    assert!(used_global(&prj).is_empty());
    define_table(&mut prj, Level::Project, table("colours", &[], true));
    assert_eq!(used_global(&prj).len(), 1);
}

#[test]
fn a_loaded_property_library_leaves_out_the_tables_a_standard_shadows() {
    let mut prj = project();
    in_standard(&mut prj, "acme", table("colours", &[("PE", "GNYE")], false));
    prj.standards.order = vec!["acme".into()];
    let mut lib = Library::default();
    define_in(&mut lib, Level::Global, table("colours", &[("PE", "green-yellow")], false));
    define_in(&mut lib, Level::Global, table("other", &[("a", "b")], false));
    properties::merge_library(&mut prj, lib);
    assert_eq!(prj.property_db.replacements.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["other"]);
}
