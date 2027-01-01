use crate::builtin::step_testing::{read, refused, setup, step};
use openecraft_core::model::Project;
use serde_json::{json, Value};

/// The demo project with a page that can be drawn on first, and its name.
fn drawn() -> (crate::Plugins, Project, String) {
    let (p, mut prj) = setup();
    let i = prj.pages.iter().position(|pg| pg.symbols.iter().any(|s| s.tag == "-K1")).unwrap();
    prj.pages.swap(0, i);
    let name = prj.pages[0].name.clone();
    (p, prj, name)
}

fn listed(p: &crate::Plugins, prj: &Project, page: &str) -> Vec<Value> {
    read(p, prj, "list_dimensions", json!({"page": page})).unwrap()["dimensions"].as_array().unwrap().clone()
}

#[test]
fn each_kind_of_dimension_is_drawn_as_one_step_and_shows_what_it_measures() {
    let (p, prj, page) = drawn();
    let id = prj.pages[0].id;
    for (args, shown) in [
        (json!({"points": [[40, 40], [80, 40]], "scale": 1}), "40"),
        (json!({"kind": "vertical", "points": [[40, 40], [80, 64]], "scale": 1}), "24"),
        (json!({"kind": "radius", "points": [[40, 40], [60, 40]], "scale": 1}), "R20"),
        (json!({"kind": "diameter", "points": [[40, 40], [60, 40]], "scale": 1, "prefix": "4 x ", "suffix": " H7"}), "4 x Ø40 H7"),
        (json!({"kind": "angle", "points": [[40, 40], [80, 40], [40, 80]], "offset": 20, "unit": "mm"}), "90°"),
        (json!({"kind": "angle", "points": [[40, 40], [80, 40], [40, 80]], "offset": -20}), "270°"),
    ] {
        let mut args = args;
        args["page"] = json!(page);
        let made = step(&p, &prj, "add_dimension", args.clone(), true, &[id]);
        let list = listed(&p, &made, &page);
        assert_eq!(list.last().unwrap()["shown"], shown, "{args}");
    }
}

#[test]
fn a_continued_chain_lies_in_one_line_and_a_baseline_chain_line_above_line() {
    let (p, prj, page) = drawn();
    let id = prj.pages[0].id;
    let before = listed(&p, &prj, &page).len();
    let line = |d: &Value| d["points"][0][1].as_f64().unwrap() - d["offset"].as_f64().unwrap();
    let points = json!([[40, 40], [60, 48], [100, 44]]);
    let made = step(&p, &prj, "add_dimension", json!({"page": page, "kind": "horizontal", "points": points, "offset": 12, "scale": 1}), true, &[id]);
    let chain = listed(&p, &made, &page).split_off(before);
    assert_eq!(chain.iter().map(|d| d["shown"].as_str().unwrap()).collect::<Vec<_>>(), ["20", "40"]);
    assert!((line(&chain[0]) - 28.0).abs() < 0.01 && (line(&chain[1]) - 28.0).abs() < 0.01, "{chain:?}");
    let made = step(&p, &prj, "add_dimension", json!({"page": page, "kind": "horizontal", "points": points, "offset": 12, "scale": 1, "chain": "baseline"}), true, &[id]);
    let chain = listed(&p, &made, &page).split_off(before);
    assert_eq!(chain.iter().map(|d| d["shown"].as_str().unwrap()).collect::<Vec<_>>(), ["20", "60"]);
    assert!((line(&chain[0]) - line(&chain[1]) - 7.0).abs() < 0.01, "{chain:?}");
}

#[test]
fn a_dimension_is_changed_and_refused_what_its_kind_cannot_take() {
    let (p, prj, page) = drawn();
    let id = prj.pages[0].id;
    let prj = step(&p, &prj, "add_dimension", json!({"page": page, "kind": "radius", "points": [[40, 40], [60, 40]], "scale": 1}), true, &[id]);
    let n = listed(&p, &prj, &page).last().unwrap()["id"].as_u64().unwrap();
    let changed = step(&p, &prj, "update_dimension", json!({"page": page, "id": n, "kind": "diameter", "end": "open", "decimals": 1}), true, &[id]);
    let d = listed(&p, &changed, &page).pop().unwrap();
    assert_eq!((d["shown"].as_str(), d["end"].as_str()), (Some("Ø40.0"), Some("open")));
    for args in [
        json!({"page": page, "id": n, "kind": "horizontal"}),
        json!({"page": page, "id": n, "end": "star"}),
        json!({"page": page, "id": n, "points": [[40, 40], [40, 40]]}),
        json!({"page": page, "id": 999_999}),
    ] {
        refused(&p, &prj, "update_dimension", args);
    }
    for args in [
        json!({"page": page, "kind": "angle", "points": [[40, 40], [60, 40]]}),
        json!({"page": page, "kind": "radius", "points": [[40, 40], [60, 40]], "chain": "baseline"}),
        json!({"page": page, "points": [[40, 40], [60, 40], [60, 80]]}),
    ] {
        refused(&p, &prj, "add_dimension", args);
    }
}

#[test]
fn a_new_dimension_takes_the_settings_of_the_project_unless_it_names_its_own() {
    let (p, mut prj, page) = drawn();
    let id = prj.pages[0].id;
    for (key, value) in [("dimension_ends", "oblique"), ("dimension_decimals", "1"), ("dimension_spacing", "10")] {
        openecraft_core::settings::set(&mut prj, key, value).unwrap();
    }
    let before = listed(&p, &prj, &page).len();
    let add = json!({"page": page, "kind": "horizontal", "points": [[40, 40], [60, 40], [100, 40]], "offset": 12, "scale": 1, "chain": "baseline"});
    let made = step(&p, &prj, "add_dimension", add.clone(), true, &[id]);
    let chain = listed(&p, &made, &page).split_off(before);
    assert_eq!(chain.iter().map(|d| (d["shown"].as_str().unwrap(), d["end"].as_str().unwrap())).collect::<Vec<_>>(), [("20.0", "oblique"), ("60.0", "oblique")]);
    assert!((chain[1]["offset"].as_f64().unwrap() - chain[0]["offset"].as_f64().unwrap() - 10.0).abs() < 0.01, "{chain:?}");
    let mut own = add;
    (own["end"], own["decimals"], own["spacing"]) = (json!("dot"), json!(0), json!(5));
    let made = step(&p, &prj, "add_dimension", own, true, &[id]);
    let chain = listed(&p, &made, &page).split_off(before);
    assert_eq!((chain[1]["shown"].as_str(), chain[1]["end"].as_str()), (Some("60"), Some("dot")));
    assert!((chain[1]["offset"].as_f64().unwrap() - chain[0]["offset"].as_f64().unwrap() - 5.0).abs() < 0.01, "{chain:?}");
}
