use super::*;
use openecraft_core::symlib::ema::definitions::is_definitions_export;
use openecraft_core::parts::Part;

/// The export of a made-up symbol library: lamp 5 with two variants, switch 6 with one, `y` their first point.
fn library(y: &str) -> String {
    format!(
        r#"<EplanPxfRoot Name="LAMPS" Type="SymbolLibrary"><O46 A1="46/1">
<O20 A1="20/1" A241="LMP" A242="5"><O45 A1="45/1"><S48x823 A861="0" A862="0/{y}" A863="1"/></O45><O45 A1="45/2"><S48x823 A861="0" A862="{y}/0" A863="2"/></O45></O20>
<O20 A1="20/2" A241="SW" A242="6"><O45 A1="45/3"><S48x823 A861="0" A862="0/{y}"/></O45></O20></O46></EplanPxfRoot>"#
    )
}

fn keys(prj: &Project) -> Vec<&str> {
    prj.symbols.iter().map(|d| d.key.as_str()).collect()
}

#[test]
fn a_library_is_a_list_of_its_symbols_and_the_chosen_ones_come_with_all_variants() {
    assert!(is_definitions_export(&library("4")));
    let mut prj = Project::default();
    let p = propose(&prj, library("4").as_bytes()).unwrap();
    let rows: Vec<_> = p.rows.iter().map(|r| (r.key.as_str(), r.action, r.reason.as_str())).collect();
    assert_eq!(rows, [("LAMPS/5", Action::Add, "LMP (A) – LMP (B)"), ("LAMPS/6", Action::Add, "SW (A)")]);
    assert!(p.ticked.is_empty(), "no part waits for a symbol: all are ticked");
    apply(&mut prj, &p.only(&["LAMPS/5".to_string()].into()));
    assert_eq!(keys(&prj), ["user:eplan-lib:LAMPS:5:0", "user:eplan-lib:LAMPS:5:1"]);
    // UTF-16, as some programs write XML.
    let wide: Vec<u8> = [0xff, 0xfe].into_iter().chain(library("4").encode_utf16().flat_map(u16::to_le_bytes)).collect();
    assert_eq!(propose(&Project::default(), &wide).unwrap(), p);
}

#[test]
fn a_symbol_of_the_project_stays_and_the_preview_says_so() {
    let mut prj = Project::default();
    let all = propose(&prj, library("4").as_bytes()).unwrap();
    apply(&mut prj, &all);
    let p = propose(&prj, library("4").as_bytes()).unwrap();
    assert!(!p.changes_anything() && p.notes.len() == 1, "{:?}", p.notes);
    // Drawn otherwise in the file; one variant of the lamp is missing in the project.
    prj.symbols.retain(|d| d.key != "user:eplan-lib:LAMPS:5:1");
    let before = prj.symbols.to_vec();
    let p = propose(&prj, library("6").as_bytes()).unwrap();
    assert_eq!(p.rows.iter().map(|r| r.action).collect::<Vec<_>>(), [Action::Add, Action::Unchanged]);
    assert!(p.notes.iter().any(|n| n.starts_with("2 symbols are drawn differently")), "{:?}", p.notes);
    apply(&mut prj, &p);
    assert_eq!(prj.symbols[..2], before[..]);
    assert_eq!(prj.symbols.len(), 3);
}

#[test]
fn the_symbols_the_parts_wait_for_are_ticked_first() {
    let mut prj = Project::default();
    let unresolved = serde_json::json!({ "unresolved": [{ "master": "LAMPS/6/0" }, { "master": "OTHER/1/0" }] });
    prj.parts.push(Part { number: "ACME.1".into(), eplan_variants: vec![unresolved.into()], ..Default::default() });
    let p = propose(&prj, library("4").as_bytes()).unwrap();
    assert_eq!(p.ticked, ["LAMPS/6".to_string()].into());
    assert!(p.notes.iter().any(|n| n.starts_with("1 symbol variants")), "{:?}", p.notes);
}

#[test]
fn an_export_without_symbols_says_so() {
    let empty = r#"<EplanPxfRoot Name="Plant" Type="Project"><ESymLib Name="LAMPS" ID="0"/><O46 A1="46/1"/></EplanPxfRoot>"#;
    assert!(propose(&Project::default(), empty.as_bytes()).unwrap_err().contains("no symbols"));
    assert!(propose(&Project::default(), b"no export").is_err());
}
