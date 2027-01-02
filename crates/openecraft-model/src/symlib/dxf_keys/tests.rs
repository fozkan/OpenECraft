use super::*;
use crate::model::compare::{Baseline, Stored};
use crate::model::functions::FunctionDef;
use crate::model::macros::{Macro, MacroVariant};
use crate::model::options::{Item, SwitchedOff};
use crate::model::page_templates::PageTemplate;
use crate::model::revision::{Revision, Snapshot};
use openecraft_parts::Part;

fn symbol(key: &str, name: &str) -> UserSymbol {
    UserSymbol { key: key.into(), name: name.into(), library: "DXF".into(), ..Default::default() }
}

fn placed(id: u64, sym: &str) -> SymbolInst {
    SymbolInst { id, sym: sym.into(), ..Default::default() }
}

/// A project as version 0.1.7 stored it after the import of a block DEMO.
fn old() -> Project {
    let mut prj = Project::default();
    prj.symbols.push(symbol("dxf_demo", "DEMO"));
    prj.pages[0].symbols.push(placed(70, "dxf_demo"));
    prj
}

fn keys(prj: &Project) -> Vec<&str> {
    prj.symbols.iter().map(|u| u.key.as_str()).collect()
}

#[test]
fn the_key_of_a_block_is_that_of_a_user_symbol() {
    assert_eq!(block_key("Motor 1/A"), "user:dxf:motor_1_a");
    // No symbol a user draws gets it.
    assert_eq!(super::super::new_key(&[], "dxf:motor"), "user:dxf_motor");
}

#[test]
fn an_older_project_is_repaired_when_it_is_read() {
    let mut prj = old();
    let id = prj.library_id("symbol", "dxf_demo");
    prj.normalize();
    assert_eq!(keys(&prj), ["user:dxf:demo"]);
    assert_eq!(prj.pages[0].symbols[0].sym, "user:dxf:demo");
    assert!(prj.symbol("user:dxf:demo").is_some());
    // Its library file keeps its ID.
    assert_eq!(prj.library_id("symbol", "user:dxf:demo"), id);
    let once = prj.clone();
    prj.repair_dxf_keys();
    assert!(prj == once, "a repaired project stays as it is");
}

#[test]
fn everything_that_names_the_symbol_is_repaired() {
    let mut prj = old();
    prj.symbols.push(UserSymbol { based_on: "dxf_demo".into(), ..symbol("user:copy", "Copy") });
    prj.pages[0].switched_off.push(SwitchedOff { index: 1, item: Item::Symbol(Box::new(placed(71, "dxf_demo"))) });
    let clip = || Clip { symbols: vec![placed(1, "dxf_demo")], parts: vec![Part { number: "A".into(), symbol: "dxf_demo".into(), ..Default::default() }], ..Default::default() };
    prj.page_templates.push(PageTemplate { name: "T".into(), content: clip(), ..Default::default() });
    prj.component_classes.push(Macro { name: "M".into(), clip: clip(), variants: vec![MacroVariant { clip: clip(), ..Default::default() }], ..Default::default() }.into());
    // A macro in which only a part names it, on installation plans.
    let on_plans = Clip { parts: vec![Part { number: "C".into(), plan_symbol: "dxf_demo".into(), ..Default::default() }], ..Default::default() };
    prj.component_classes.push(Macro { name: "P".into(), clip: on_plans, ..Default::default() }.into());
    prj.parts.push(Part { number: "B".into(), symbol: "dxf_demo".into(), plan_symbol: "dxf_demo".into(), functions: vec![openecraft_parts::FunctionTemplate { symbol: "dxf_demo".into(), ..Default::default() }], ..Default::default() });
    prj.property_db.functions.push(FunctionDef { key: "fn.x".into(), symbol: "dxf_demo".into(), ..Default::default() });
    prj.property_db.symbol_schemes.insert("dxf_demo".into(), "S".into());
    prj.standards.pins.entry("symbol".into()).or_default().insert("dxf_demo".into(), "general".into());
    prj.revisions.push(Revision { name: "A".into(), pages: Snapshot(Arc::new(prj.pages.clone())), project: Stored(Arc::new(old())), ..Default::default() });
    prj.baselines.push(Baseline { name: "B".into(), project: Stored(Arc::new(old())), ..Default::default() });
    prj.repair_dxf_keys();
    let text = serde_json::to_string(&prj).unwrap();
    assert!(!text.contains("\"dxf_demo\""), "{text}");
    assert_eq!(prj.revisions[0].pages.0[0].symbols[0].sym, "user:dxf:demo");
    assert!(prj.revisions[0].project.0.symbol("user:dxf:demo").is_some());
    assert!(prj.baselines[0].project.0.symbol("user:dxf:demo").is_some());
}

#[test]
fn a_symbol_that_has_the_key_already_is_not_overwritten() {
    let mut prj = old();
    // One the user drew, by the name that comes closest, and another import of a block of that name.
    prj.symbols.push(symbol("user:dxf_demo", "Drawn"));
    prj.symbols.push(symbol("user:dxf:demo", "Another"));
    prj.pages[0].symbols.push(placed(71, "user:dxf_demo"));
    prj.pages[0].symbols.push(placed(72, "user:dxf:demo"));
    prj.repair_dxf_keys();
    let names: Vec<&str> = prj.pages[0].symbols.iter().map(|s| prj.symbols.iter().find(|u| u.key == s.sym).unwrap().name.as_str()).collect();
    assert_eq!(names, ["DEMO", "Drawn", "Another"]);
    assert_eq!(keys(&prj), ["user:dxf:demo_2", "user:dxf_demo", "user:dxf:demo"]);
}

#[test]
fn the_same_symbol_under_both_keys_becomes_one() {
    let mut prj = old();
    prj.symbols.push(symbol("user:dxf:demo", "DEMO"));
    prj.repair_dxf_keys();
    assert_eq!(keys(&prj), ["user:dxf:demo"]);
    assert_eq!(prj.pages[0].symbols[0].sym, "user:dxf:demo");
}

#[test]
fn a_page_that_still_has_the_older_key_finds_the_repaired_symbol() {
    // As after a merge of a branch that was not opened since.
    let mut prj = old();
    prj.symbols[0].key = "user:dxf:demo".into();
    prj.repair_dxf_keys();
    assert_eq!(prj.pages[0].symbols[0].sym, "user:dxf:demo");
}

#[test]
fn a_standard_keeps_its_symbol_and_the_pin() {
    let mut prj = old();
    prj.standards.order = vec!["acme".into()];
    prj.standards.libraries.entry("acme".into()).or_default().symbol.push(symbol("dxf_demo", "Of the standard"));
    prj.standards.pins.entry("symbol".into()).or_default().insert("dxf_demo".into(), "acme".into());
    let id = prj.standard_library_id("acme", "symbol", "dxf_demo");
    prj.repair_dxf_keys();
    assert_eq!(prj.symbol("user:dxf:demo").unwrap().name, "Of the standard");
    assert_eq!(prj.standards.pin("symbol", "user:dxf:demo"), Some("acme"));
    assert_eq!(prj.standard_library_id("acme", "symbol", "user:dxf:demo"), id);
    assert_eq!(keys(&prj), ["user:dxf:demo"]);
}

#[test]
fn a_project_without_such_symbols_stays_as_it_is() {
    let mut prj = Project::default();
    prj.symbols.push(symbol("user:a", "A"));
    prj.pages[0].symbols.push(placed(70, "dxf_gone"));
    let before = prj.clone();
    prj.repair_dxf_keys();
    assert!(prj == before && prj.symbols.same_snapshot(&before.symbols));
}

/// A release keeps the project of its day: its pages name the symbol as that project does, also when the project
/// has another one of that key now or none.
#[test]
fn the_pages_of_a_release_follow_the_project_it_keeps() {
    let release = || {
        let then = old();
        Revision { name: "A".into(), pages: Snapshot(Arc::new(then.pages.clone())), project: Stored(Arc::new(then)), ..Default::default() }
    };
    let mut without = Project::default();
    without.revisions.push(release());
    let mut other = old();
    other.symbols.push(symbol("user:dxf:demo", "Another"));
    other.revisions.push(release());
    for mut prj in [without, other] {
        prj.repair_dxf_keys();
        let r = &prj.revisions[0];
        assert_eq!(r.pages.0[0].symbols[0].sym, "user:dxf:demo");
        assert!(*r.pages.0 == r.project.0.pages);
        // Repaired once: the next open leaves it shared.
        let (pages, project) = (r.pages.0.clone(), r.project.0.clone());
        prj.repair_dxf_keys();
        assert!(Arc::ptr_eq(&pages, &prj.revisions[0].pages.0) && Arc::ptr_eq(&project, &prj.revisions[0].project.0));
    }
}
