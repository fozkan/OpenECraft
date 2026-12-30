use super::*;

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
