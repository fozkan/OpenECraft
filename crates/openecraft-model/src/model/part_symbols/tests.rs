use super::*;
use openecraft_parts::PartsDb;

fn function(symbol: &str) -> FunctionTemplate {
    FunctionTemplate { pins: "1 2".into(), symbol: symbol.into(), ..Default::default() }
}

#[test]
fn the_parts_that_name_a_symbol_are_found_by_function_and_field() {
    let part = |number: &str| Part { number: number.into(), ..Default::default() };
    let mut prj = Project::default();
    prj.parts.push(Part { functions: vec![function("user:a"), function("user:b"), function("user:a@0.5")], ..part("F") });
    prj.parts.push(Part { symbol: "user:a".into(), ..part("S") });
    prj.parts.push(Part { plan_symbol: " user:a ".into(), ..part("P") });
    prj.parts.push(Part { functions: vec![function("user:ab"), function("")], ..part("other") });
    let user = |part: &str, functions: &[usize], symbol, plan_symbol| SymbolUser { part: part.into(), functions: functions.into(), symbol, plan_symbol };
    assert_eq!(symbol_users(&prj, "user:a"), [user("F", &[1, 3], false, false), user("S", &[], true, false), user("P", &[], false, true)]);
    assert_eq!(symbol_users(&prj, "user:b"), [user("F", &[2], false, false)]);
    assert!(symbol_users(&prj, "user:c").is_empty());
}

#[test]
fn a_symbol_variant_of_the_part_itself_is_no_link_to_the_project() {
    let variant = serde_json::json!({ "symbol": { "key": "user:ema:x", "pins": [{ "label": "1" }, { "label": "2" }] } });
    let mut part = Part { number: "V".into(), functions: vec![function("user:ema:x")], ..Default::default() };
    let mut prj = Project::default();
    prj.parts.push(part.clone());
    assert_eq!(symbol_users(&prj, "user:ema:x").len(), 1);
    part.eplan_variants.push(variant.into());
    prj.parts[0] = part;
    assert!(symbol_users(&prj, "user:ema:x").is_empty(), "the part brings it");
}

fn drawn(key: &str, length: f32) -> UserSymbol {
    let pins = [("1", 0.0), ("2", 8.0)].map(|(label, y)| crate::symlib::UserPin { label: label.into(), pos: crate::geom::p(0.0, y), ..Default::default() }).to_vec();
    let prims = vec![crate::symbols::Prim::Line { a: crate::geom::p(0.0, 0.0), b: crate::geom::p(length, 0.1), dashed: Default::default(), color: None, width: 0.0 }];
    UserSymbol { key: key.into(), name: "Valve".into(), prims, pins, ..Default::default() }
}

/// A project with a symbol of the length and a part that names it, and the part as it leaves the project.
fn source(length: f32) -> (Project, Part) {
    let mut prj = Project::default();
    prj.symbols.push(UserSymbol { number: "S1".into(), sort_key: "a".into(), ..drawn("user:valve", length) });
    prj.parts.push(Part { number: "P".into(), functions: vec![function("user:valve")], ..Default::default() });
    let mut part = prj.parts[0].clone();
    copy_symbols(&prj, &mut part, "2026-12-29");
    (prj, part)
}

fn with_symbol(length: f32) -> Project {
    let mut prj = Project::default();
    prj.symbols.push(drawn("user:valve", length));
    prj
}

fn held(prj: &Project) -> Vec<(String, UserSymbol)> {
    prj.symbols.iter().map(|u| (u.key.clone(), UserSymbol { key: "user:valve".into(), ..u.clone() })).collect()
}

#[test]
fn a_part_takes_a_copy_with_its_origin_along_which_later_changes_leave_alone() {
    let (mut prj, mut part) = source(3.0);
    let copied = |p: &Part| symbols::list(p).iter().map(|c| (c.from_key.to_string(), c.from_name.to_string(), c.date.to_string())).collect::<Vec<_>>();
    assert_eq!(copied(&part), [("user:valve".to_string(), "Valve".to_string(), "2026-12-29".to_string())]);
    assert_eq!(drawing(&part.symbols[0]), Some(drawn("user:valve", 3.0)), "without the place and number of the project");
    // The same drawing keeps its origin.
    let before = part.clone();
    copy_symbols(&prj, &mut part, "2027-01-01");
    assert_eq!(part, before);
    prj.parts[0] = part.clone();
    prj.symbols[0].prims = drawn("", 9.0).prims;
    assert_eq!(prj.parts[0], before, "the copy is no link");
    // What leaves the project then is what it places.
    copy_symbols(&prj, &mut part, "2027-01-01");
    assert_eq!((copied(&part)[0].2.as_str(), drawing(&part.symbols[0]).unwrap().prims), ("2027-01-01", drawn("", 9.0).prims));
    part.functions[0].symbol.clear();
    copy_symbols(&prj, &mut part, "");
    assert!(part.symbols.is_empty(), "nothing names it any more");
}

#[test]
fn a_project_without_the_symbol_gets_that_of_the_part() {
    let (_, part) = source(3.0);
    let mut prj = Project::default();
    assert_eq!(check_function_symbol(&prj, &part, &part.functions[0]), Ok(()));
    add_part(&mut prj, part.clone());
    assert_eq!((held(&prj), &prj.parts[0]), (vec![("user:valve".into(), drawn("user:valve", 3.0))], &part));
    assert!(symbol_users(&prj, "user:valve").is_empty(), "the part brings it");
    let mut without = part;
    without.symbols.clear();
    assert_eq!(check_function_symbol(&Project::default(), &without, &without.functions[0]), Err(Mismatch::Unknown));
}

#[test]
fn the_part_is_placed_with_its_own_symbol() {
    use crate::symlib::ema::{part_symbol, part_symbol_ready, Ready};
    let (_, part) = source(3.0);
    for (mut prj, key) in [(Project::default(), "user:valve"), (with_symbol(3.0), "user:valve"), (with_symbol(5.0), "user:valve_import_1")] {
        let has = prj.symbols.iter().any(|u| u.key == key);
        assert_eq!(part_symbol_ready(&prj, &part, None) == Ready::NeedsInstall, !has);
        let placed = part_symbol(&mut prj, &part, None).unwrap();
        assert_eq!(placed, (key, vec!["1".to_string(), "2".to_string()]));
        assert_eq!(prj.symbols.iter().find(|u| u.key == key).unwrap().prims, drawn("", 3.0).prims);
        // The part that then comes into the project names the same one.
        add_part(&mut prj, part.clone());
        assert_eq!(prj.parts[0].functions[0].symbol, key);
        assert_eq!(part_symbol_ready(&prj, &part, None), Ready::Symbol(Some(placed)));
    }
}

#[test]
fn the_same_drawing_is_no_clash() {
    let (_, part) = source(3.0);
    let mut prj = with_symbol(3.0);
    prj.symbols[0].number = "S7".into();
    prj.symbols[0].retired = true;
    let before = prj.symbols.clone();
    add_part(&mut prj, part.clone());
    assert_eq!((&prj.symbols, &prj.parts[0]), (&before, &part));
}

#[test]
fn another_drawing_is_kept_replaced_or_joined_by_the_copy() {
    let (_, part) = source(3.0);
    let (own, copy) = (drawn("user:valve", 5.0), drawn("user:valve", 3.0));
    let after = |clash| {
        let (mut prj, mut part) = (with_symbol(5.0), part.clone());
        take_symbols(&mut prj, &mut part, clash).unwrap();
        (held(&prj), part.functions[0].symbol.clone())
    };
    let both = (vec![("user:valve".to_string(), own.clone()), ("user:valve_import_1".to_string(), copy.clone())], "user:valve_import_1".to_string());
    assert_eq!(after(None), both, "without an answer nothing of the project changes");
    assert_eq!(after(Some(Clash::Rename)), both);
    assert_eq!(after(Some(Clash::Keep)), (vec![("user:valve".into(), own)], "user:valve".into()));
    assert_eq!(after(Some(Clash::Replace)), (vec![("user:valve".into(), copy)], "user:valve".into()));

    // A second part with the same copy adds no third symbol, also when the project numbered its symbols.
    let mut prj = with_symbol(5.0);
    add_part(&mut prj, part.clone());
    prj.symbols[1].number = "S2".into();
    add_part(&mut prj, Part { number: "Q".into(), ..part.clone() });
    assert_eq!((prj.symbols.len(), prj.parts[1].functions[0].symbol.as_str()), (2, "user:valve_import_1"));
}

#[test]
fn the_answer_can_be_given_afterwards() {
    let (_, part) = source(3.0);
    let mut prj = with_symbol(5.0);
    add_part(&mut prj, part);
    let named = |prj: &Project| (prj.parts[0].functions[0].symbol.clone(), symbols::key(&prj.parts[0].symbols[0]).unwrap().to_string());
    let both = |key: &str| (key.to_string(), key.to_string());
    assert_eq!(named(&prj), both("user:valve_import_1"));
    use_symbols(&mut prj, "P", Clash::Keep).unwrap();
    assert_eq!((named(&prj), prj.symbols[0].prims.clone()), (both("user:valve"), drawn("", 5.0).prims));
    use_symbols(&mut prj, "P", Clash::Rename).unwrap();
    assert_eq!((named(&prj), prj.symbols.len()), (both("user:valve_import_1"), 2));
    use_symbols(&mut prj, "P", Clash::Replace).unwrap();
    assert_eq!((named(&prj), prj.symbols[0].prims.clone()), (both("user:valve"), drawn("", 3.0).prims));
}

#[test]
fn a_placed_symbol_is_not_replaced_by_one_with_other_connection_points() {
    let (_, mut part) = source(3.0);
    let mut prj = with_symbol(5.0);
    prj.symbols[0].pins[1].pos.y = 12.0;
    prj.pages[0].symbols.push(crate::model::SymbolInst { id: 1, sym: "user:valve".into(), ..Default::default() });
    let before = prj.clone();
    let err = take_symbols(&mut prj, &mut part, Some(Clash::Replace)).unwrap_err();
    assert!(err.contains("user:valve") && prj == before, "{err}");
    prj.pages[0].symbols.clear();
    take_symbols(&mut prj, &mut part, Some(Clash::Replace)).unwrap();
    assert_eq!(prj.symbols[0].pins, drawn("", 3.0).pins);
}

#[test]
fn a_refused_replacement_leaves_the_other_symbols_of_the_part_alone() {
    let (mut from, _) = source(3.0);
    from.symbols.push(drawn("user:a_first", 3.0));
    from.parts[0].functions.insert(0, function("user:a_first"));
    let mut part = from.parts[0].clone();
    copy_symbols(&from, &mut part, "");
    let mut prj = with_symbol(5.0);
    prj.symbols[0].pins[1].pos.y = 12.0;
    prj.symbols.push(drawn("user:a_first", 5.0));
    prj.pages[0].symbols.push(crate::model::SymbolInst { id: 1, sym: "user:valve".into(), ..Default::default() });
    prj.parts.push(part);
    let before = prj.clone();
    assert!(use_symbols(&mut prj, "P", Clash::Replace).is_err() && prj == before);
}

#[test]
fn a_part_of_the_project_updated_from_the_database_keeps_the_symbol_it_has_there() {
    let (_, part) = source(3.0);
    let db = PartsDb::new(vec![part.clone()]);
    // The one it names by the user's choice, edited since.
    let mut prj = with_symbol(5.0);
    prj.parts.push(Part { symbols: Vec::new(), ..part.clone() });
    crate::parts::sync_with_db(&mut prj, &db, |_, _| true);
    assert_eq!((prj.symbols.len(), &prj.parts[0]), (1, &part));
    // The one it came with under a new key, edited since.
    let mut prj = with_symbol(5.0);
    add_part(&mut prj, part);
    prj.symbols[1].prims = drawn("", 7.0).prims;
    assert_eq!(crate::parts::sync_with_db(&mut prj, &db, |_, _| true).len(), 0);
    assert_eq!((prj.symbols.len(), prj.parts[0].functions[0].symbol.as_str()), (2, "user:valve_import_1"));
}

#[test]
fn a_part_that_takes_another_field_only_brings_no_symbol() {
    let (_, part) = source(3.0);
    let db = PartsDb::new(vec![Part { description: "New".into(), ..part.clone() }]);
    let mut prj = Project { parts: vec![Part { number: part.number.clone(), ..Default::default() }], ..Default::default() };
    let fields = |prj: &Project| crate::parts::compare_with_db(prj, &db).changes.into_iter().flat_map(|c| c.fields).map(|f| f.field).collect::<Vec<_>>();
    assert!(["description", "functions", "symbols"].iter().all(|f| fields(&prj).iter().any(|g| g == f)), "{:?}", fields(&prj));
    assert!(prj.symbols.is_empty(), "comparing brings none");
    crate::parts::sync_with_db(&mut prj, &db, |_, field| field == "description");
    assert_eq!((prj.symbols.len(), prj.parts[0].description.as_str()), (0, "New"));
    crate::parts::sync_with_db(&mut prj, &db, |_, _| true);
    assert_eq!((prj.symbols.len(), fields(&prj)), (1, Vec::new()));
}

#[test]
fn broken_and_huge_copies_are_left_out() {
    let (_, part) = source(3.0);
    let line = |x: f64| json!({ "Line": { "a": { "x": 0.0, "y": 0.0 }, "b": { "x": x, "y": 0.0 }, "dashed": false } });
    assert!(drawing(&json!({ "symbol": { "key": "user:valve", "prims": [line(3.0)] } })).is_some(), "the form of a line");
    let symbol = |change: &dyn Fn(&mut Value)| {
        let mut entry = part.symbols[0].as_ref().clone();
        change(&mut entry["symbol"]);
        entry
    };
    let faulty = [
        json!(null),
        json!({ "symbol": { "key": "user:valve" } }),
        json!({ "symbol": { "key": "user:valve" }, "stored": 7 }),
        symbol(&|s| s["pins"] = json!("many")),
        symbol(&|s| s["prims"] = json!([{ "Unknown": 1 }])),
        symbol(&|s| s["prims"] = json!([line(1e300)])),
        symbol(&|s| s["pins"][0]["pos"]["x"] = json!(1e9)),
        symbol(&|s| s["prims"] = Value::Array(vec![line(1.0); 200_000])),
        // Not a key of a symbol a user drew, and one that is a placed key.
        symbol(&|s| s["key"] = json!("coil")),
        symbol(&|s| s["key"] = json!("user:valve@0.5")),
    ];
    for entry in faulty {
        let shown = entry.to_string().chars().take(120).collect::<String>();
        let key = symbols::key(&entry).unwrap_or("user:valve").to_string();
        let part = Part { functions: vec![function(&key)], symbols: vec![entry.into()], ..part.clone() };
        let mut prj = Project::default();
        add_part(&mut prj, part.clone());
        assert!(prj.symbols.is_empty() && prj.parts == [part], "{shown}");
    }
}
