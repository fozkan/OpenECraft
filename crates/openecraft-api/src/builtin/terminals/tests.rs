use super::*;
use crate::builtin::testing::*;

#[test]
fn a_new_strip_takes_spare_terminals_and_is_saved() {
    let mut s = new_session();
    assert_eq!(run(&mut s, "add_strip", json!({ "strip": " -X1 " })).unwrap()["strip"], "-X1");
    assert_eq!(run(&mut s, "list_strips", json!({})).unwrap()[0]["strip"], "-X1");
    for label in ["1", "2"] {
        let added = run(&mut s, "add_spare_terminal", json!({ "strip": "-X1" })).unwrap();
        assert_eq!(added["terminal"], label);
    }
    let strip = run(&mut s, "get_strip", json!({ "strip": "-X1" })).unwrap();
    let terminals = strip["terminals"].as_array().unwrap();
    assert_eq!(terminals.len(), 2);
    assert!(terminals.iter().all(|t| t["spare"] == true));
    let (saved, _) = openecraft_core::storage::join(&openecraft_core::storage::split(s.project().unwrap()).unwrap()).unwrap();
    assert_eq!(strips::strip_tags(&saved), ["-X1"]);
    assert_eq!(saved.strips["-X1"].spares, 2);
    // An empty strip is kept too.
    run(&mut s, "add_strip", json!({ "strip": "-X2" })).unwrap();
    let (saved, _) = openecraft_core::storage::join(&openecraft_core::storage::split(s.project().unwrap()).unwrap()).unwrap();
    assert_eq!(strips::strip_tags(&saved), ["-X1", "-X2"]);
}

#[test]
fn strips_are_added_only_with_free_tags() {
    let mut s = demo_session();
    let before = serde_json::to_value(s.project().unwrap()).unwrap();
    for tag in ["", "X2", "-X 2", "-X1", "-K1"] {
        assert!(run(&mut s, "add_strip", json!({ "strip": tag })).is_err(), "{tag}");
    }
    assert!(run(&mut s, "add_spare_terminal", json!({ "strip": "-X404" })).is_err());
    assert_eq!(serde_json::to_value(s.project().unwrap()).unwrap(), before);
    assert!(run(&mut s, "set_strip", json!({ "strip": "-X1", "spares": strips::MAX_SPARES + 1 })).is_err());
}

#[test]
fn strips_levels_jumpers_and_order() {
    let mut s = demo_session();
    let list = run(&mut s, "list_strips", json!({})).unwrap();
    assert_eq!(list[0]["strip"], "-X1");
    assert_eq!(list[0]["terminals"], 4);
    assert!(run(&mut s, "get_strip", json!({ "strip": "-X9" })).is_err());

    let strip = run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "2", "level": 2 })).unwrap();
    let blocks: Vec<Value> = strip["rail"].as_array().unwrap().iter().filter(|e| e["kind"] == "terminal").map(|e| e["terminals"].clone()).collect();
    assert_eq!(blocks[0], json!(["1", "2"]));
    assert_eq!(strip["terminals"][1]["level"], 2);
    assert!(run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "77", "level": 2 })).is_err());

    run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "1", "jumper": 5 })).unwrap();
    let strip = run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "2", "jumper": 5 })).unwrap();
    assert!(strip["jumpers"][0]["problem"].as_str().unwrap().contains("different levels"));
    // The jumper is shown as 1, the first in strip order.
    assert_eq!(strip["jumpers"][0]["number"], 1);
    let strip = run(&mut s, "set_jumper_kind", json!({ "strip": "-X1", "jumper": 1, "kind": "wire" })).unwrap();
    assert_eq!(strip["jumpers"][0]["kind"], "wire");
    assert!(strip["jumpers"][0]["problem"].is_null());
    assert!(run(&mut s, "set_jumper_kind", json!({ "strip": "-X1", "jumper": 1, "kind": "glue" })).is_err());
    assert!(run(&mut s, "set_jumper_kind", json!({ "strip": "-X1", "jumper": 5, "kind": "wire" })).is_err(), "no jumper 5");

    let strip = run(&mut s, "set_strip", json!({ "strip": "-X1", "spares": 2, "order": "3,1,2,PE" })).unwrap();
    let order: Vec<&str> = strip["terminals"].as_array().unwrap().iter().map(|t| t["terminal"].as_str().unwrap()).collect();
    assert_eq!(&order[..4], ["3", "1", "2", "PE"]);
    assert_eq!(strip["terminals"].as_array().unwrap().len(), 6);
    assert!(run(&mut s, "set_strip", json!({ "strip": "-X1", "order": "9" })).is_err());
    assert_eq!(strip["external_side"], "top");
    let strip = run(&mut s, "set_strip", json!({ "strip": "-X1", "external_side": "bottom" })).unwrap();
    assert_eq!(strip["external_side"], "bottom");
    assert!(run(&mut s, "set_strip", json!({ "strip": "-X1", "external_side": "left" })).is_err());
    let strip = run(&mut s, "renumber_strip", json!({ "strip": "-X1" })).unwrap();
    assert_eq!(strip["renumbered"], 3);
}

#[test]
fn terminals_with_one_designation_get_their_level_by_symbol() {
    let mut prj = openecraft_core::sample::demo_project();
    let first = strips::terminals(&prj, "-X1")[0].clone();
    for dx in [200.0, 240.0] {
        let id = prj.new_id();
        let mut sym = prj.pages[first.page].symbols[first.sym].clone();
        sym.id = id;
        sym.pos.x += dx;
        prj.pages[first.page].symbols.push(sym);
    }
    let mut s = with_project(prj);
    let strip = run(&mut s, "get_strip", json!({ "strip": "-X1" })).unwrap();
    let ones: Vec<&Value> = strip["terminals"].as_array().unwrap().iter().filter(|t| t["terminal"] == "1").collect();
    assert_eq!(ones.len(), 3);
    let (second, third) = (ones[1]["id"].as_u64().unwrap(), ones[2]["id"].as_u64().unwrap());

    run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "1", "id": second, "level": 2 })).unwrap();
    let strip = run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "1", "id": third, "level": 3 })).unwrap();
    let seen: Vec<(u64, String)> = strip["terminals"].as_array().unwrap().iter().filter(|t| t["terminal"] == "1").map(|t| (t["level"].as_u64().unwrap(), t["key"].as_str().unwrap().to_string())).collect();
    assert_eq!(seen, [(1, "1".to_string()), (2, "1@2".to_string()), (3, "1@3".to_string())]);
    let blocks: Vec<Value> = strip["rail"].as_array().unwrap().iter().filter(|e| e["kind"] == "terminal").map(|e| e["terminals"].clone()).collect();
    assert_eq!(blocks[0], json!(["1", "1@2", "1@3"]));

    // The jumper belongs to the symbol, not to the designation.
    let strip = run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "1", "id": second, "jumper": 4 })).unwrap();
    let jumpers: Vec<u64> = strip["terminals"].as_array().unwrap().iter().filter(|t| t["terminal"] == "1").map(|t| t["jumper"].as_u64().unwrap()).collect();
    assert_eq!(jumpers, [0, 1, 0]);

    // The symbol must carry the designation given; back to level 1 drops the level.
    assert!(run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "2", "id": second, "level": 2 })).is_err());
    let prj = s.project().unwrap().clone();
    assert_eq!(prj.pages[first.page].symbols.iter().find(|x| x.id == second).unwrap().level, Some(2));
}

#[test]
fn a_placed_strip_follows_the_blocks_of_its_levels() {
    // Terminal 1 drawn three times, the placed strip as long as its six blocks.
    let mut prj = openecraft_core::sample::demo_project();
    let first = strips::terminals(&prj, "-X1")[0].clone();
    for dx in [200.0, 240.0] {
        let id = prj.new_id();
        let mut sym = prj.pages[first.page].symbols[first.sym].clone();
        sym.id = id;
        sym.pos.x += dx;
        prj.pages[first.page].symbols.push(sym);
    }
    let six = strips::strip_length(&prj, "-X1");
    let (ei, item) = prj.layout.find_device("-X1").map(|(e, it)| (e, it.id)).unwrap();
    prj.layout.enclosures[ei].items.iter_mut().find(|i| i.id == item).unwrap().w = six;
    let ones: Vec<u64> = strips::terminals(&prj, "-X1").into_iter().filter(|t| t.label == "1").map(|t| t.id).collect();
    let mut s = with_project(prj);

    // Levels 2 and 3 for the copies: four blocks, and the strip two terminals shorter.
    run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "1", "id": ones[1], "level": 2 })).unwrap();
    run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "1", "id": ones[2], "level": 3 })).unwrap();
    let four = strips::strip_length(s.project().unwrap(), "-X1");
    assert!((six - four - 2.0 * 5.2).abs() < 0.01, "{six} {four}");
    let placed = run(&mut s, "get_panel_points", json!({ "id": item })).unwrap();
    let points = placed[0]["points"].as_array().unwrap();
    let x = |t: &str| points.iter().find(|p| p["terminal"] == t && p["pin"] == "1").and_then(|p| p["pos"][0].as_f64()).unwrap();
    // Each block keeps the width of its part.
    assert!((x("2") - x("1") - 5.2).abs() < 0.01, "{} {}", x("1"), x("2"));
    let prj = s.project().unwrap();
    assert!((prj.layout.enclosures[ei].item(item).unwrap().w - four).abs() < 0.01);
}

/// The demo with terminal 1 of -X1 drawn three times; returns the session and the ids
/// of the three symbols.
fn three_ones(prepare: impl FnOnce(&mut Project)) -> (Session, Vec<u64>) {
    let mut prj = openecraft_core::sample::demo_project();
    let first = strips::terminals(&prj, "-X1")[0].clone();
    for dx in [200.0, 240.0] {
        let id = prj.new_id();
        let mut sym = prj.pages[first.page].symbols[first.sym].clone();
        sym.id = id;
        sym.pos.x += dx;
        prj.pages[first.page].symbols.push(sym);
    }
    prepare(&mut prj);
    let ids = strips::terminals(&prj, "-X1").into_iter().filter(|t| t.label == "1").map(|t| t.id).collect();
    (with_project(prj), ids)
}

#[test]
fn a_jumper_follows_its_terminal_to_another_level() {
    let (mut s, ones) = three_ones(|_| {});
    run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "1", "id": ones[1], "level": 2, "jumper": 4 })).unwrap();
    run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "1", "id": ones[1], "level": 3 })).unwrap();
    let numbers = |p: &Project| strips::jumper_numbers(p, "-X1").into_iter().collect::<Vec<_>>();
    assert_eq!(numbers(s.project().unwrap()), [("1@3".to_string(), 1)]);
    let an = openecraft_analysis::checked_analysis(s.project().unwrap());
    assert!(!an.issues.iter().any(|i| i.message().contains("not on the strip")));

    // A level another symbol has already is refused.
    assert!(run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "1", "id": ones[2], "level": 3 })).is_err());

    // Terminal 1@2 drawn twice: the jumper is on the first symbol and stays with it; the one
    // moved to level 3 gets none, so no jumper bridges two levels.
    let (mut s, ones) = three_ones(|prj| {
        for t in strips::terminals(prj, "-X1").into_iter().filter(|t| t.label == "1").skip(1) {
            prj.pages[t.page].symbols[t.sym].level = Some(2);
        }
        strips::set_jumper(prj, "-X1", "1@2", 4);
    });
    run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "1", "id": ones[2], "level": 3 })).unwrap();
    assert_eq!(numbers(s.project().unwrap()), [("1@2".to_string(), 1)]);
}

#[test]
fn a_symbol_is_found_by_its_id_and_its_key() {
    let (mut s, ones) = three_ones(|_| {});
    run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "1", "id": ones[1], "level": 2 })).unwrap();
    let strip = run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "1@2", "id": ones[1], "level": 3 })).unwrap();
    let row = strip["terminals"].as_array().unwrap().iter().find(|t| t["id"] == ones[1]).unwrap().clone();
    assert_eq!(row["key"], "1@3");
}

#[test]
fn a_level_of_the_strip_of_an_older_file_is_one_of_its_symbol() {
    // An older project: designation 3 on level 2 by the strip, on the block of 2 once
    // loaded. Level 1 by id or by designation takes it off that block.
    let (mut s, _) = three_ones(|prj| {
        prj.strips.entry("-X1".into()).or_default().levels.insert("3".into(), 2);
        prj.normalize();
    });
    let three = strips::terminals(s.project().unwrap(), "-X1").into_iter().find(|t| t.label == "3").unwrap();
    assert_eq!((three.level, three.key.as_str()), (2, "3"));
    let strip = run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "3", "level": 1 })).unwrap();
    let row = strip["terminals"].as_array().unwrap().iter().find(|t| t["id"] == three.id).unwrap().clone();
    assert_eq!((row["level"].clone(), row["key"].clone()), (json!(1), json!("3")));
    // Without a level of the strip, level 1 leaves nothing on the symbol.
    let (mut s, _) = three_ones(|_| {});
    let two = strips::terminals(s.project().unwrap(), "-X1").into_iter().find(|t| t.label == "2").unwrap();
    run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "2", "id": two.id, "level": 2 })).unwrap();
    run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "2", "id": two.id, "level": 1 })).unwrap();
    let prj = s.project().unwrap();
    assert!(prj.pages.iter().flat_map(|p| &p.symbols).all(|x| x.level.is_none()));
}

#[test]
fn spare_terminals_refit_a_placed_strip() {
    // A strip placed at the length of its blocks takes the length of its blocks with the new
    // spares; one made longer by hand keeps its length.
    let mut s = demo_session();
    let (ei, id, length) = { let prj = s.project().unwrap(); let (ei, it) = prj.layout.find_device("-X1").unwrap(); (ei, it.id, strips::strip_length(prj, "-X1")) };
    s.project_mut().unwrap().layout.enclosures[ei].items.iter_mut().find(|i| i.id == id).unwrap().w = length;
    run(&mut s, "set_strip", json!({ "strip": "-X1", "spares": 3 })).unwrap();
    let prj = s.project().unwrap();
    let now = strips::strip_length(prj, "-X1");
    assert!(now > length + 0.01, "{length} -> {now}");
    assert!((prj.layout.enclosures[ei].item(id).unwrap().w - now).abs() < 0.01);
    let by_hand = now + 50.0;
    s.project_mut().unwrap().layout.enclosures[ei].items.iter_mut().find(|i| i.id == id).unwrap().w = by_hand;
    run(&mut s, "set_strip", json!({ "strip": "-X1", "spares": 1 })).unwrap();
    assert_eq!(s.project().unwrap().layout.enclosures[ei].item(id).unwrap().w, by_hand);
}

#[test]
fn a_level_given_by_key_goes_to_its_symbols() {
    let (mut s, ones) = three_ones(|_| {});
    run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "1", "id": ones[1], "level": 2, "jumper": 6 })).unwrap();
    let strip = run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "1@2", "level": 3 })).unwrap();
    let keys: Vec<&str> = strip["terminals"].as_array().unwrap().iter().filter(|t| t["terminal"] == "1").map(|t| t["key"].as_str().unwrap()).collect();
    assert_eq!(keys, ["1", "1", "1@3"]);
    let data = &s.project().unwrap().strips["-X1"];
    assert!(data.levels.is_empty(), "no level stored under a key: {:?}", data.levels);
    assert_eq!(strips::jumper_numbers(s.project().unwrap(), "-X1").get("1@3"), Some(&1));
}

#[test]
fn a_designation_drawn_only_on_upper_levels_is_no_key() {
    // Terminal 2 only on levels 2 and 3: "2" without id names no terminal.
    let mut prj = openecraft_core::sample::demo_project();
    let two = strips::terminals(&prj, "-X1").into_iter().find(|t| t.label == "2").unwrap();
    prj.pages[two.page].symbols[two.sym].level = Some(2);
    let mut s = with_project(prj);
    let before = s.project().unwrap().clone();
    assert!(run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "2", "level": 3 })).is_err());
    assert!(run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "2", "jumper": 4 })).is_err());
    assert_eq!(s.project().unwrap(), &before);
    // A level taken by a symbol is refused by designation too.
    let mut prj = openecraft_core::sample::demo_project();
    let three = strips::terminals(&prj, "-X1").into_iter().find(|t| t.label == "3").unwrap();
    let mut b = prj.pages[three.page].symbols[three.sym].clone();
    b.id = prj.new_id();
    b.level = Some(2);
    prj.pages[three.page].symbols.push(b);
    let mut s = with_project(prj);
    assert!(run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "3", "level": 2 })).is_err());
}

#[test]
fn a_level_by_designation_is_set_as_the_strip_window_sets_it() {
    // -X1:1 with a copy on level 2: level 3 for "1" goes to its symbol, as in the window.
    let (mut s, ones) = three_ones(|_| {});
    run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "1", "id": ones[2], "level": 2 })).unwrap();
    let mut window = s.project().unwrap().clone();
    let t = strips::terminals(&window, "-X1").into_iter().find(|t| t.id == ones[0]).unwrap();
    strips::set_level(&mut window, "-X1", &t, 3).unwrap();
    // ones[0] and ones[1] share key 1: both go, the window moves the one it shows.
    run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "1", "level": 3 })).unwrap();
    let level_of = |prj: &Project, id: u64| strips::terminals(prj, "-X1").into_iter().find(|t| t.id == id).unwrap().level;
    assert_eq!(level_of(s.project().unwrap(), ones[0]), level_of(&window, ones[0]));
    assert_eq!(level_of(s.project().unwrap(), ones[0]), 3);
}

#[test]
fn set_properties_takes_a_terminal_number_with_a_level_as_its_key() {
    let mut s = demo_session();
    let id = strips::terminals(s.project().unwrap(), "-X1")[0].id;
    run(&mut s, "set_properties", json!({ "object": format!("function:{id}"), "values": { "terminal.number": "7@2" } })).unwrap();
    let t = strips::terminals(s.project().unwrap(), "-X1").into_iter().find(|t| t.id == id).unwrap();
    assert_eq!((t.label.as_str(), t.level), ("7", 2));
}

#[test]
fn level_one_for_a_mixed_designation_is_set_as_the_window_sets_it() {
    // p2: designation 2 on level 3 by the strip and a copy of it on level 2 by its symbol
    // (a mixed project file): level 1 by its key without id sets it as the terminal strip
    // window does.
    let mut prj = openecraft_core::sample::demo_project();
    let t = strips::terminals(&prj, "-X1").into_iter().find(|t| t.label == "2").unwrap();
    let mut copy = prj.pages[t.page].symbols[t.sym].clone();
    copy.id = prj.new_id();
    copy.pos.x += 200.0;
    copy.level = Some(2);
    prj.pages[t.page].symbols.push(copy);
    prj.strips.entry("-X1".into()).or_default().levels.insert("2".into(), 3);
    prj.normalize();
    let t = strips::terminals(&prj, "-X1").into_iter().find(|x| x.id == t.id).unwrap();
    let mut window = prj.clone();
    strips::set_level(&mut window, "-X1", &t, 1).unwrap();
    let mut s = with_project(prj);
    run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": t.key, "level": 1 })).unwrap();
    let levels = |prj: &Project| strips::terminals(prj, "-X1").into_iter().map(|t| (t.id, t.level)).collect::<Vec<_>>();
    assert_eq!(levels(s.project().unwrap()), levels(&window));
    assert!(s.project().unwrap().strips["-X1"].levels.is_empty());
}

#[test]
fn a_terminal_placed_with_a_key_takes_no_jumper_left_behind() {
    // p3: a jumper left at a deleted terminal; a new terminal placed as 7@2 (first numbered
    // 4) does not take it: a link names its terminals by ID.
    let mut prj = openecraft_core::sample::demo_project();
    let one = strips::terminals(&prj, "-X1")[0].id;
    let loose = openecraft_core::model::JumperLink::new(one, 999_999, Default::default());
    prj.strips.entry("-X1".into()).or_default().links.push(loose.clone());
    let page = prj.pages[strips::terminals(&prj, "-X1")[0].page].name.clone();
    let mut s = with_project(prj);
    let out = run(&mut s, "place_symbol", json!({ "page": page, "symbol": "term", "tag": "-X1", "label": "7@2", "x": 300.0, "y": 100.0 })).unwrap();
    assert_eq!((out["label"].clone(), out["level"].clone()), (json!("7"), json!(2)));
    assert_eq!(s.project().unwrap().strips["-X1"].links, [loose]);
    assert!(strips::jumper_numbers(s.project().unwrap(), "-X1").is_empty());
}

#[test]
fn a_jumper_given_with_a_level_goes_to_the_new_key() {
    // probe a: 1, 2 and 1@3 (designation 1 has levels on its symbols). Level 2 and jumper 5
    // for "1" without id: the jumper is the one of 1@2.
    let (mut s, _) = three_ones(|prj| {
        let t = strips::terminals(prj, "-X1").into_iter().filter(|t| t.label == "1").nth(2).unwrap();
        prj.pages[t.page].symbols[t.sym].level = Some(3);
        let t = strips::terminals(prj, "-X1").into_iter().filter(|t| t.label == "1").nth(1).unwrap();
        prj.pages[t.page].symbols[t.sym].label = "2".into();
    });
    run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "1", "level": 2, "jumper": 5 })).unwrap();
    let p = s.project().unwrap();
    assert_eq!(strips::jumper_numbers(p, "-X1").into_iter().collect::<Vec<_>>(), [("1@2".to_string(), 1)]);
    let an = openecraft_analysis::checked_analysis(p);
    assert!(!an.issues.iter().any(|i| i.message().contains("not on the strip")));
}

#[test]
fn a_level_that_did_not_fit_shows_as_no_level() {
    // A symbol holding 255 (a level of a project file that did not fit) answers null.
    let mut prj = openecraft_core::sample::demo_project();
    let t = strips::terminals(&prj, "-X1")[0].clone();
    prj.pages[t.page].symbols[t.sym].level = Some(255);
    let symbols = prj.symbol_table();
    assert_eq!(crate::builtin::common::symbol_json(&prj, &symbols, &prj.pages[t.page].symbols[t.sym])["level"], json!(null));
}

#[test]
fn only_terminals_answer_a_level() {
    // A level field on a symbol that is no terminal is no level.
    let mut prj = openecraft_core::sample::demo_project();
    let symbols = prj.symbol_table();
    let (pi, si) = prj.pages.iter().enumerate().find_map(|(pi, p)| p.symbols.iter().position(|s| symbols.get(&s.sym).is_some_and(|d| d.func != openecraft_core::symbols::Func::Terminal)).map(|si| (pi, si))).unwrap();
    prj.pages[pi].symbols[si].level = Some(2);
    assert_eq!(crate::builtin::common::symbol_json(&prj, &symbols, &prj.pages[pi].symbols[si])["level"], json!(null));
}

#[test]
fn the_terminal_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    for name in ["list_strips", "get_strip", "set_terminal", "set_terminal_part", "set_jumper_kind", "set_strip", "move_terminal", "renumber_strip", "renumber_jumpers"] {
        assert!(crate::builtin::TYPED.contains(&name) && p.command(name).unwrap().ctx.is_some(), "{name}");
    }
    let jumpered = step(&p, &prj, "set_terminal", json!({ "strip": "-X1", "terminal": "1", "jumper": 5 }), true, &[]);
    step(&p, &prj, "set_terminal", json!({ "strip": "-X1", "terminal": "2", "level": 2 }), true, &[]);
    step(&p, &jumpered, "set_jumper_kind", json!({ "strip": "-X1", "jumper": 5, "kind": "wire" }), true, &[]);
    step(&p, &prj, "set_strip", json!({ "strip": "-X1", "spares": 2, "order": "3,1,2,PE", "automatic_accessories": false }), true, &[]);
    step(&p, &prj, "set_terminal_part", json!({ "strip": "-X1", "terminals": "2", "part": "GEN.TB-35" }), true, &[]);
    let mut shuffled = prj.clone();
    openecraft_core::strips::set_order(&mut shuffled, "-X1", &["3", "1", "2", "PE"].map(String::from));
    step(&p, &shuffled, "renumber_strip", json!({ "strip": "-X1" }), true, &[]);
    step(&p, &prj, "move_terminal", json!({ "strip": "-X1", "terminal": "3", "before": "1" }), true, &[]);
}

#[test]
fn a_terminal_is_moved_before_another_by_a_command() {
    let mut s = demo_session();
    let order = |strip: &Value| strip["terminals"].as_array().unwrap().iter().map(|t| t["terminal"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let strip = run(&mut s, "move_terminal", json!({ "strip": "-X1", "terminal": "3", "before": "1" })).unwrap();
    assert_eq!(order(&strip), ["3", "1", "2", "PE"]);
    // Without before: to the end; an empty before names a terminal without designation.
    let strip = run(&mut s, "move_terminal", json!({ "strip": "-X1", "terminal": "1" })).unwrap();
    assert_eq!(order(&strip), ["3", "2", "PE", "1"]);
    assert!(run(&mut s, "move_terminal", json!({ "strip": "-X1", "terminal": "2", "before": "" })).is_err());
    assert!(run(&mut s, "move_terminal", json!({ "strip": "-X1", "terminal": "9", "before": "1" })).unwrap_err().contains("No terminal 9"));
    assert!(run(&mut s, "move_terminal", json!({ "strip": "-X1", "terminal": "1", "before": "9" })).unwrap_err().contains("No terminal 9"));
    assert!(run(&mut s, "move_terminal", json!({ "strip": "-X9", "terminal": "1" })).is_err());
    // An empty order sorts the strip by designation again.
    let strip = run(&mut s, "set_strip", json!({ "strip": "-X1", "order": "" })).unwrap();
    assert_eq!(order(&strip), ["1", "2", "3", "PE"]);
}

#[test]
fn a_terminal_on_a_level_of_its_symbol_is_moved_by_its_key() {
    let mut s = demo_session();
    let id = run(&mut s, "get_strip", json!({ "strip": "-X1" })).unwrap()["terminals"][2]["id"].as_u64().unwrap();
    run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "3", "id": id, "level": 2 })).unwrap();
    let strip = run(&mut s, "move_terminal", json!({ "strip": "-X1", "terminal": "3@2", "before": "1" })).unwrap();
    assert_eq!(strip["terminals"][0]["key"], "3@2");
}

/// Adds a terminal with designation `label` to -X1 of the session.
fn add_terminal(s: &mut Session, label: &str) {
    let prj = s.project_mut().unwrap();
    let t = strips::terminals(prj, "-X1")[0].clone();
    let mut sym = prj.pages[t.page].symbols[t.sym].clone();
    sym.id = prj.new_id();
    sym.label = label.into();
    sym.pos.x += 300.0;
    prj.pages[t.page].symbols.push(sym);
}

/// #561 review: the buttons named an empty designation as `before`, which the command
/// took for the end, and lost designations with blanks around them.
#[test]
fn terminals_without_designation_or_with_blanks_are_moved_as_written() {
    let mut s = demo_session();
    add_terminal(&mut s, "");
    let order = |strip: &Value| strip["terminals"].as_array().unwrap().iter().map(|t| t["terminal"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    // 1 one place up, before the terminal without designation, as the strip window moves it.
    let (terminal, before) = strips::step(s.project().unwrap(), "-X1", 1, true).unwrap();
    assert_eq!((terminal.as_str(), before.as_deref()), ("1", Some("")));
    let strip = run(&mut s, "move_terminal", json!({ "strip": "-X1", "terminal": terminal, "before": before })).unwrap();
    assert_eq!(order(&strip), ["1", "", "2", "3", "PE"]);
    // A designation with blanks: as written, else without the blanks.
    add_terminal(&mut s, " 5");
    let strip = run(&mut s, "move_terminal", json!({ "strip": "-X1", "terminal": " 5", "before": "1" })).unwrap();
    assert_eq!(order(&strip)[0], " 5");
    let strip = run(&mut s, "move_terminal", json!({ "strip": "-X1", "terminal": "5" })).unwrap();
    assert_eq!(order(&strip).last().map(String::as_str), Some(" 5"));
}

#[test]
fn the_strip_reads_run_through_a_context_and_change_nothing() {
    use crate::builtin::step_testing::{attempt, refused, Chain};
    let c = Chain::new(openecraft_core::sample::demo_project());
    let id = strips::terminals(&c.prj, "-X1")[0].id;
    let area = json!({ "strip": "-X1", "id": id, "all": true });
    c.reads(CTX_COMMANDS, &[("list_strips", json!({})), ("get_strip", json!({ "strip": "-X1" })), ("list_area_parts", area), ("list_member_numberings", json!({}))]);
    let read = |name: &str, args| attempt(&c.plugins, &c.prj, name, args).0.unwrap();
    let list = read("list_strips", json!({}));
    assert_eq!((list[0]["strip"].as_str(), list[0]["terminals"].as_u64()), (Some("-X1"), Some(4)));
    let strip = read("get_strip", json!({ "strip": "-X1" }));
    assert_eq!((strip["strip"].as_str(), strip["terminals"].as_array().unwrap().len()), (Some("-X1"), 4));
    // A failing read changes nothing and makes no step.
    assert!(refused(&c.plugins, &c.prj, "get_strip", json!({ "strip": "-X9" })).contains("-X9"));
}

/// Roadmap 2.21: `get_strip` lists the blocks and the jumper links by the keys of their terminals,
/// the example of the connectors with its three-level terminals, its jumpers and its coupled plug.
#[test]
fn the_blocks_of_a_strip_are_listed_by_key() {
    let mut s = with_project(openecraft_core::sample::example("connector_handling").unwrap());
    let strip = run(&mut s, "get_strip", json!({ "strip": "-X1" })).unwrap();
    assert_eq!(strip["blocks"], json!([["1", "1+", "1-"], ["2", "2+", "2-"]]));
    assert!(strip["level_problems"].as_array().unwrap().is_empty());
    let levels: Vec<(String, u64)> = strip["terminals"].as_array().unwrap().iter().map(|t| (t["key"].as_str().unwrap().to_string(), t["level"].as_u64().unwrap())).collect();
    assert_eq!(levels[..3], [("1".to_string(), 1), ("1+".to_string(), 2), ("1-".to_string(), 3)]);
    assert_eq!(strip["jumper_links"], json!([{ "a": "1", "b": "2", "kind": "plug_in" }, { "a": "1-", "b": "2-", "kind": "wire" }]));
    assert_eq!(run(&mut s, "get_plug", json!({ "plug": "-X2" })).unwrap()["counterpart"]["plug"], "-X3");
}

#[test]
fn a_terminal_gets_a_part_of_its_own_by_a_command() {
    let mut s = demo_session();
    let parts = |v: &Value| v["rail"].as_array().unwrap().iter().filter(|e| e["kind"] == "terminal").map(|e| (e["part"].as_str().unwrap().to_string(), e["own_part"] == true)).collect::<Vec<_>>();
    let before = parts(&run(&mut s, "get_strip", json!({ "strip": "-X1" })).unwrap());
    let strip = run(&mut s, "set_terminal_part", json!({ "strip": "-X1", "terminals": "2, 3", "part": "GEN.TB-35" })).unwrap();
    let own = ("GEN.TB-35".to_string(), true);
    assert_eq!(parts(&strip), [before[0].clone(), own.clone(), own, before[3].clone()]);
    assert_eq!(strip["also_changed"], json!([]));
    let strip = run(&mut s, "set_terminal_part", json!({ "strip": "-X1", "terminals": "2,3" })).unwrap();
    assert_eq!(parts(&strip), before);
    let strip = run(&mut s, "set_terminal_part", json!({ "strip": "-X1", "whole_strip": true, "part": "GEN.TB-35" })).unwrap();
    assert!(parts(&strip).iter().all(|(n, _)| n == "GEN.TB-35"));
    for wrong in [json!({ "strip": "-X1", "part": "GEN.TB-35" }), json!({ "strip": "-X1", "terminals": "1", "whole_strip": true }), json!({ "strip": "-X1", "terminals": "77" }), json!({ "strip": "-X1", "terminals": "1", "part": "NONE.SUCH" }), json!({ "strip": "-X9", "whole_strip": true })] {
        assert!(run(&mut s, "set_terminal_part", wrong.clone()).is_err(), "{wrong}");
    }
}

/// #2789: `get_strip` had the parts on the rail, the bill of materials had none.
#[test]
fn the_parts_of_a_strip_of_spare_terminals_are_in_the_bill_of_materials() {
    let mut s = new_session();
    run(&mut s, "add_strip", json!({ "strip": "-X1" })).unwrap();
    for _ in 0..2 {
        run(&mut s, "add_spare_terminal", json!({ "strip": "-X1" })).unwrap();
    }
    run(&mut s, "add_device_part", json!({ "tag": "-X1", "part": "GEN.TB-2.5" })).unwrap();
    let rail = run(&mut s, "get_strip", json!({ "strip": "-X1" })).unwrap()["rail"].clone();
    let on_rail = |part: &str| rail.as_array().unwrap().iter().filter(|e| e["part"] == part).count() as f32;
    let prj = s.project().unwrap();
    let bill = openecraft_core::bill::totals(&openecraft_core::bill::bill_of_parts(prj, &openecraft_core::index::Index::build(prj), openecraft_core::bill::Scope::Project));
    assert_eq!(bill.len(), 3, "{bill:?}");
    assert!(bill.iter().all(|(part, n)| *n == on_rail(part)), "{bill:?}");
}

/// #2790: an end bracket was taken as the part of a terminal.
#[test]
fn a_part_that_is_no_terminal_is_refused_for_a_terminal() {
    let mut s = demo_session();
    let before = serde_json::to_value(s.project().unwrap()).unwrap();
    for part in ["GEN.EB-35", "GEN.TB-END", "GEN.JMP-2.5-2", "GEN.TB-BUSBAR-10X3", "GEN.MARK-TB-5"] {
        for scope in [json!({ "strip": "-X1", "terminals": "1", "part": part }), json!({ "strip": "-X1", "whole_strip": true, "part": part })] {
            let refused = run(&mut s, "set_terminal_part", scope).unwrap_err();
            assert!(refused.contains(part) && refused.contains("not a terminal part"), "{refused}");
        }
    }
    assert_eq!(serde_json::to_value(s.project().unwrap()).unwrap(), before);
}

/// Roadmap F08.7: a line between two neighbours becomes a saddle jumper, one past another terminal stays a wire.
#[test]
fn lines_between_neighbours_become_jumpers() {
    let mut s = new_session();
    for (i, x) in [100, 120, 140, 160].into_iter().enumerate() {
        run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "term", "x": x, "y": 100, "tag": "-X1", "label": (i + 1).to_string() })).unwrap();
    }
    run(&mut s, "add_wire", json!({ "page": "1", "points": [[100, 96], [100, 88], [120, 88], [120, 96]] })).unwrap();
    run(&mut s, "add_wire", json!({ "page": "1", "points": [[120, 104], [120, 112], [160, 112], [160, 104]] })).unwrap();
    let strip = run(&mut s, "jumpers_from_drawing", json!({ "strip": "-X1" })).unwrap();
    assert_eq!(strip["jumper_links"], json!([{ "a": "1", "b": "2", "kind": "saddle" }]));
    assert_eq!(strip["drawn"][0], json!({ "terminals": ["1", "2"], "jumper": true, "reason": null }));
    assert_eq!((strip["drawn"][1]["terminals"].clone(), strip["drawn"][1]["jumper"].clone()), (json!(["2", "4"]), json!(false)));
    assert!(strip["drawn"][1]["reason"].as_str().unwrap().contains('3'));
    // One step that undoes.
    let mut drawn = s.project().unwrap().clone();
    drawn.strips.get_mut("-X1").unwrap().links.clear();
    drawn.normalize();
    crate::builtin::step_testing::step(&s.plugins, &drawn, "jumpers_from_drawing", json!({ "strip": "-X1" }), true, &[]);
    // The line is that jumper now; the other one is still a wire.
    let prj = s.project().unwrap();
    let conns = openecraft_core::analysis::Analysis::build(prj).connections;
    assert_eq!(conns.iter().filter(|c| c.joint == "saddle").count(), 1);
    let again = run(&mut s, "jumpers_from_drawing", json!({ "strip": "-X1" })).unwrap();
    assert_eq!(again["drawn"].as_array().unwrap().len(), 1);
    // On different levels no saddle jumper fits.
    run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": "4", "level": 2 })).unwrap();
    let levels = run(&mut s, "jumpers_from_drawing", json!({ "strip": "-X1", "kind": "plug_in" })).unwrap();
    assert_eq!(levels["drawn"][0]["reason"], "on different levels");
}

/// Roadmap F08.2: the type of a terminal as entered, else of its symbol, else of its part, in `get_strip`.
#[test]
fn a_terminal_says_its_type() {
    use openecraft_core::forms::{ReportColumn, ReportDef, ReportRoot};
    let mut s = new_session();
    let place = |s: &mut Session, symbol: &str, x: i32| run(s, "place_symbol", json!({ "page": "1", "symbol": symbol, "x": x, "y": 100, "tag": "-X5" })).unwrap()["id"].as_u64().unwrap();
    let ids: Vec<u64> = ["term", "term_pe", "term_fuse", "term_disc"].iter().zip([40, 80, 120, 160]).map(|(symbol, x)| place(&mut s, symbol, x)).collect();
    let types = |s: &mut Session| {
        let strip = run(s, "get_strip", json!({ "strip": "-X5" })).unwrap();
        let rows = strip["terminals"].as_array().unwrap().clone();
        ids.iter().map(|id| rows.iter().find(|r| r["id"] == *id).unwrap()["type"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(types(&mut s), ["Feed-through", "PE", "Fuse", "Disconnect"]);
    // The part of the strip counts where the symbol says nothing.
    let mut prj = s.project().unwrap().clone();
    prj.devices.entry("-X5".into()).or_default().parts.push(openecraft_core::parts::PartRef { number: "GEN.TB-N-2.5".into(), ..Default::default() });
    let of = |prj: &Project, id: u64| strips::terminal_type(prj, prj.pages[0].symbols.iter().find(|x| x.id == id).unwrap());
    assert_eq!([of(&prj, ids[0]), of(&prj, ids[1])], ["N", "PE"]);
    run(&mut s, "set_properties", json!({ "object": format!("function:{}", ids[0]), "values": { "terminal.type": "Diode" } })).unwrap();
    assert_eq!(types(&mut s), ["Diode", "PE", "Fuse", "Disconnect"]);
    let prj = s.project().unwrap();
    let an = openecraft_analysis::builtin_analysis(prj);
    // The type in `column` of the row that leads to each terminal: the rows stand as the terminals do on the rail.
    let shown = |t: &openecraft_core::table::Table, column: usize| -> Vec<String> {
        ids.iter().map(|id| t.rows[t.targets.iter().position(|x| x.is_some_and(|x| x.1 == *id)).unwrap()][column].clone()).collect()
    };
    let diagram = an.report(prj, openecraft_core::model::ReportKind::TerminalDiagram).unwrap();
    let column = diagram.headers.iter().position(|h| h == "Terminal type").unwrap();
    assert_eq!(shown(&diagram, column), ["Diode", "PE", "Fuse", "Disconnect"]);
    // Report definitions over terminals have it too.
    let column = ReportColumn { header: "X".into(), format: "type".into(), width: 1.0, ..Default::default() };
    let def = ReportDef { root: ReportRoot::Terminal, columns: vec![column], ..Default::default() };
    assert_eq!(shown(&openecraft_analysis::report_def::run(prj, &an, &def).unwrap(), 0), ["Diode", "PE", "Fuse", "Disconnect"]);
}

/// Roadmap F08.2: points that a terminal connects have one potential type; missing ones are no finding.
#[test]
fn a_terminal_that_connects_different_potential_types_is_named() {
    let mut s = demo_session();
    let t = strips::terminals(s.project().unwrap(), "-X1")[0].clone();
    let page = s.project().unwrap().pages[t.page].name.clone();
    let set = |s: &mut Session, point: &str, value: &str| run(s, "set_point_property", json!({ "page": page, "id": t.id, "point": point, "attribute": "potential_type", "value": value })).unwrap();
    let found = |s: &Session| strips::level_problems(s.project().unwrap(), "-X1").into_iter().filter(|p| p.contains("potential types")).collect::<Vec<_>>();
    set(&mut s, "#1", "L");
    assert!(found(&s).is_empty());
    set(&mut s, "#2", "N");
    assert_eq!(found(&s), [format!("-X1: terminal {} connects points of different potential types: L, N", t.key)]);
    set(&mut s, "#2", "L");
    assert!(found(&s).is_empty());
}

fn unplaced_id(strip: &Value, terminal: &str) -> u64 {
    strip["terminals"].as_array().unwrap().iter().find(|t| t["terminal"] == terminal).unwrap()["unplaced_id"].as_u64().unwrap()
}

/// Roadmap F08.10: the pattern 1, 1a, 1b, 1PE for four gives 16 designations on four four-level terminals.
#[test]
fn a_pattern_generates_multi_level_terminals_to_place() {
    let mut s = new_session();
    let args = json!({ "strip": "-X5", "designations": "1, 1a, 1b, 1PE", "count": 4 });
    let mut dry = args.clone();
    dry["dry_run"] = json!(true);
    let empty = s.project().unwrap().clone();
    let planned = run(&mut s, "generate_terminals", dry).unwrap();
    assert_eq!(*s.project().unwrap(), empty);
    let strip = run(&mut s, "generate_terminals", args.clone()).unwrap();
    assert_eq!(strip["generated"], planned["generated"]);
    assert_eq!(strip["terminals"].as_array().unwrap().len(), 16);
    let blocks = json!([["1", "1a", "1b", "1PE"], ["2", "2a", "2b", "2PE"], ["3", "3a", "3b", "3PE"], ["4", "4a", "4b", "4PE"]]);
    assert_eq!((&strip["blocks"], &strip["generated"]), (&blocks, &blocks));
    assert!(strip["rail"].as_array().unwrap().iter().all(|e| e["kind"] == "spare"));
    assert!(run(&mut s, "generate_terminals", args).unwrap_err().contains("twice"));
    // The same in one line.
    let range = run(&mut s, "generate_terminals", json!({ "strip": "-X6", "designations": "1,1a,1b,1PE,2-4PE", "dry_run": true })).unwrap();
    assert_eq!(range["generated"], blocks);
    // They are saved with the project.
    let (saved, _) = openecraft_core::storage::join(&openecraft_core::storage::split(s.project().unwrap()).unwrap()).unwrap();
    assert_eq!(strips::unplaced_terminals(&saved, "-X5"), strips::unplaced_terminals(s.project().unwrap(), "-X5"));

    // An upper level placed first keeps its designation and its block; it is the same terminal.
    let (upper, pe) = (unplaced_id(&strip, "2a"), unplaced_id(&strip, "2PE"));
    for (id, x) in [(upper, 100), (pe, 140)] {
        let placed = run(&mut s, "place_unplaced_function", json!({ "id": id, "page": "1", "x": x, "y": 100 })).unwrap();
        assert_eq!(placed["id"], id);
    }
    let strip = run(&mut s, "get_strip", json!({ "strip": "-X5" })).unwrap();
    assert_eq!(strip["blocks"], blocks);
    let of = |name: &str| strip["terminals"].as_array().unwrap().iter().find(|t| t["terminal"] == name).unwrap().clone();
    assert_eq!((of("2a")["key"].clone(), of("2a")["level"].clone(), of("2a")["spare"].clone()), (json!("2a"), json!(2), json!(false)));
    assert_eq!((of("2")["spare"].clone(), of("2PE")["spare"].clone()), (json!(true), json!(false)));
    let kinds: Vec<&str> = strip["rail"].as_array().unwrap().iter().map(|e| e["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["spare", "terminal", "spare", "spare"]);
    assert_eq!(s.project().unwrap().pages[0].symbols.iter().find(|x| x.id == pe).unwrap().sym, "term_pe");
    // The next terminal drawn takes a number none of them has.
    let next = run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "term", "x": 200, "y": 100, "tag": "-X5" })).unwrap();
    assert_eq!(next["label"], "5");
}

#[test]
fn a_generated_terminal_is_deleted_and_its_block_stays() {
    let mut s = new_session();
    let strip = run(&mut s, "generate_terminals", json!({ "strip": "-X5", "designations": "1, 1a, 1b", "count": 2 })).unwrap();
    run(&mut s, "place_unplaced_function", json!({ "id": unplaced_id(&strip, "1b"), "page": "1", "x": 100, "y": 100 })).unwrap();
    run(&mut s, "delete_unplaced_function", json!({ "id": unplaced_id(&strip, "1") })).unwrap();
    let strip = run(&mut s, "get_strip", json!({ "strip": "-X5" })).unwrap();
    // The key of a terminal with nothing below it names its level, as on every block.
    assert_eq!(strip["blocks"], json!([["1a@2", "1b"], ["2", "2a", "2b"]]));
    assert!(strip["level_problems"].as_array().unwrap().iter().all(|p| !p.as_str().unwrap().contains("not in the strip")), "{}", strip["level_problems"]);
}

#[test]
fn renumbering_counts_the_terminals_not_placed_yet() {
    let mut s = new_session();
    let strip = run(&mut s, "generate_terminals", json!({ "strip": "-X5", "designations": "3", "count": 3 })).unwrap();
    run(&mut s, "place_unplaced_function", json!({ "id": unplaced_id(&strip, "4"), "page": "1", "x": 100, "y": 100 })).unwrap();
    let strip = run(&mut s, "renumber_strip", json!({ "strip": "-X5" })).unwrap();
    assert_eq!(strip["blocks"], json!([["1"], ["2"], ["3"]]));
}

/// Terminals on no page yet stand in the areas of main terminals, keep the part they have and their designations to themselves.
#[test]
fn terminals_not_placed_yet_count_in_areas_parts_and_numbering() {
    let mut s = demo_session();
    let ids: Vec<u64> = strips::terminals(s.project().unwrap(), "-X1").iter().map(|t| t.id).collect();
    let strip = run(&mut s, "generate_terminals", json!({ "strip": "-X1", "designations": "4" })).unwrap();
    let part = |strip: &Value, name: &str| strip["rail"].as_array().unwrap().iter().find(|e| e["block"] == name).unwrap()["part"].clone();
    let before = part(&strip, "4");
    let strip = run(&mut s, "set_terminal_part", json!({ "strip": "-X1", "ids": [ids[0]], "part": "GEN.TB-DISC-4" })).unwrap();
    assert_eq!((part(&strip, "1"), part(&strip, "4")), (json!("GEN.TB-DISC-4"), before));
    let strip = run(&mut s, "set_area_part", json!({ "strip": "-X1", "id": ids[2], "part": "GEN.TB-2.5" })).unwrap();
    assert_eq!((&strip["areas"][1]["terminals"], &strip["areas"][1]["without_template"]), (&json!(["3", "4", "PE"]), &json!(["4", "PE"])));
    assert_eq!(part(&strip, "4"), "");
    run(&mut s, "list_area_parts", json!({ "strip": "-X1", "id": ids[2], "all": true })).unwrap();
    // 4 is taken by the one not placed.
    let strip = run(&mut s, "number_terminals", json!({ "strip": "-X1", "start": 3 })).unwrap();
    assert_eq!(labels(&strip), ["3", "5", "6", "PE", "4"]);
}

#[test]
fn generating_and_placing_terminals_are_typed_steps_that_undo() {
    use crate::builtin::step_testing::step;
    let mut prj = openecraft_core::sample::demo_project();
    prj.normalize();
    let p = crate::Plugins::new(Vec::<String>::new());
    let args = json!({ "strip": "-X1", "designations": "21, 21PE", "count": 2 });
    step(&p, &prj, "generate_terminals", args.clone(), true, &[]);
    p.run(p.command("generate_terminals").unwrap(), &mut prj, args.as_object().unwrap()).unwrap();
    let id = strips::unplaced_terminals(&prj, "-X1")[0].id;
    let page = prj.pages.iter().find(|p| p.is_editable()).unwrap().name.clone();
    step(&p, &prj, "place_unplaced_function", json!({ "id": id, "page": page, "x": 40, "y": 40 }), true, &[]);
    step(&p, &prj, "delete_unplaced_function", json!({ "id": id }), true, &[]);
}

/// Roadmap F08.9: a terminal drawn once more on a schematic page is a piece of it; the strip has one terminal.
#[test]
fn a_terminal_drawn_once_more_is_a_piece_of_it() {
    use crate::builtin::step_testing::step;
    let (p, prj) = (crate::Plugins::new(Vec::<String>::new()), openecraft_core::sample::demo_project());
    let list = strips::terminals(&prj, "-X1");
    let page = &prj.pages[list[0].page];
    let args = json!({ "id": list[0].id, "page": page.name, "symbol": page.symbols[list[0].sym].sym, "x": 20, "y": 20 });
    let after = step(&p, &prj, "place_function", args, true, &[page.id]);
    assert_eq!(strips::terminals(&after, "-X1").len(), list.len());
    let mut s = demo_session();
    *s.project_mut().unwrap() = after;
    let out = run(&mut s, "get_strip", json!({ "strip": "-X1" })).unwrap();
    let count = |i: usize| out["terminals"][i]["pieces"].as_array().unwrap().len();
    assert_eq!((count(0), count(1)), (1, 0));
}

/// The designations of a strip in its order.
fn labels(strip: &Value) -> Vec<String> {
    strip["terminals"].as_array().unwrap().iter().map(|t| t["terminal"].as_str().unwrap().to_string()).collect()
}

/// Roadmap F08.13: 7, 8a, 9b on the levels of a block become 1, 1a, 1b; blocks and jumpers stay.
#[test]
fn the_levels_of_a_block_are_numbered_together() {
    let mut s = with_project(openecraft_core::sample::example("connector_handling").unwrap());
    let ids: Vec<u64> = run(&mut s, "get_strip", json!({ "strip": "-X1" })).unwrap()["terminals"].as_array().unwrap().iter().map(|t| t["id"].as_u64().unwrap()).collect();
    for (id, label) in ids.iter().zip(["7", "8a", "9b", "10", "11a", "12b"]) {
        let prj = s.project_mut().unwrap();
        prj.pages.iter_mut().flat_map(|p| &mut p.symbols).find(|s| s.id == *id).unwrap().label = label.into();
    }
    let strip = run(&mut s, "number_terminals", json!({ "strip": "-X1", "levels": "block", "letters": "keep" })).unwrap();
    assert_eq!(strip["blocks"], json!([["1", "1a", "1b"], ["2", "2a", "2b"]]));
    assert_eq!(strip["jumper_links"], json!([{ "a": "1", "b": "2", "kind": "plug_in" }, { "a": "1b", "b": "2b", "kind": "wire" }]));
    assert_eq!(strip["numbered"][1], json!({ "ids": [ids[1]], "from": "8a", "to": "1a" }));
    // Without the letters the levels are told apart by their keys.
    let strip = run(&mut s, "number_terminals", json!({ "strip": "-X1", "levels": "block", "letters": "replace" })).unwrap();
    assert_eq!(strip["blocks"], json!([["1", "1@2", "1@3"], ["2", "2@2", "2@3"]]));
    // Level by level, every level a number.
    let strip = run(&mut s, "number_terminals", json!({ "strip": "-X1", "sequence": "level", "levels": "each" })).unwrap();
    assert_eq!(strip["blocks"], json!([["1", "3", "5"], ["2", "4", "6"]]));
}

#[test]
fn terminals_keep_their_places_or_are_sorted_by_the_new_numbers() {
    let mut s = demo_session();
    // The strip is in the order of its designations and has no order of its own yet.
    let strip = run(&mut s, "get_strip", json!({ "strip": "-X1" })).unwrap();
    let id = strip["terminals"][0]["id"].clone();
    let strip = run(&mut s, "number_terminals", json!({ "strip": "-X1", "ids": [id], "start": 9 })).unwrap();
    assert_eq!(labels(&strip), ["9", "2", "3", "PE"]);
    let strip = run(&mut s, "number_terminals", json!({ "strip": "-X1", "ids": [id], "start": 9, "sort": true })).unwrap();
    assert_eq!(labels(&strip), ["2", "3", "9", "PE"]);
    // The PE terminal is counted at its place, by its symbol.
    run(&mut s, "move_terminal", json!({ "strip": "-X1", "terminal": "PE", "before": "3" })).unwrap();
    let strip = run(&mut s, "number_terminals", json!({ "strip": "-X1", "letters": "replace", "pe": "count" })).unwrap();
    assert_eq!(labels(&strip), ["1", "PE", "3", "4"]);
    assert!(run(&mut s, "number_terminals", json!({ "strip": "-X1", "ids": [999_999] })).is_err());
    assert!(run(&mut s, "number_terminals", json!({ "strip": "-X1", "prefix": "a@" })).is_err());
    assert!(run(&mut s, "number_terminals", json!({ "strip": "-X9" })).is_err());
}

#[test]
fn numbering_terminals_is_a_typed_step_that_undoes() {
    use crate::builtin::step_testing::step;
    let mut prj = openecraft_core::sample::demo_project();
    prj.normalize();
    let p = crate::Plugins::new(Vec::<String>::new());
    step(&p, &prj, "number_terminals", json!({ "strip": "-X1", "start": 5, "sequence": "page" }), true, &[]);
}

/// The cores of the cable at the terminals give the sequence.
#[test]
fn terminals_are_numbered_by_their_cables() {
    let mut s = demo_session();
    let prj = s.project().unwrap();
    let an = openecraft_core::analysis::Analysis::build(prj);
    let list = strips::terminals(prj, "-X1");
    let core = |t: &strips::Terminal| {
        let c = an.connections.iter().find(|c| !c.cable.is_empty() && [c.a, c.b].iter().any(|e| (e.page, e.sym) == (t.page, t.sym)))?;
        prj.cables.iter().find(|x| x.tag == c.cable)?.core_list().iter().position(|x| *x == c.core)
    };
    let mut cored: Vec<(usize, u64)> = list.iter().filter_map(|t| Some((core(t)?, t.id))).collect();
    assert!(cored.len() > 1, "the motor cable starts at the strip");
    cored.sort();
    let strip = run(&mut s, "number_terminals", json!({ "strip": "-X1", "sequence": "cable", "letters": "replace" })).unwrap();
    for (n, (_, id)) in cored.iter().enumerate() {
        let t = strip["terminals"].as_array().unwrap().iter().find(|t| t["id"] == *id).unwrap();
        assert_eq!(t["terminal"], (n + 1).to_string());
    }
}

/// Roadmap F08.13: a rule kept by its name in the library numbers strips and plugs; what is given beside it goes before it.
#[test]
fn a_numbering_scheme_of_the_library_gives_the_rule() {
    use crate::builtin::step_testing::step;
    let mut s = demo_session();
    let made = run(&mut s, "set_member_numbering", json!({ "name": "Tens", "start": 10, "step": 10, "letters": "keep" })).unwrap();
    assert_eq!((&made["schemes"][0]["name"], &made["schemes"][0]["step"], &made["schemes"][0]["standard"]), (&json!("Tens"), &json!(10), &json!("general")));
    // What is not given stays as it was.
    let changed = run(&mut s, "set_member_numbering", json!({ "name": "Tens", "letters": "skip" })).unwrap();
    assert_eq!((&changed["schemes"][0]["step"], &changed["schemes"][0]["letters"]), (&json!(10), &json!("skip")));
    let out = run(&mut s, "number_terminals", json!({ "strip": "-X1", "scheme": "Tens" })).unwrap();
    assert_eq!(labels(&out), ["10", "20", "30", "PE"]);
    let out = run(&mut s, "number_terminals", json!({ "strip": "-X1", "scheme": "Tens", "step": 1 })).unwrap();
    assert_eq!(labels(&out), ["10", "11", "12", "PE"]);
    for (name, args, why) in [
        ("number_terminals", json!({ "strip": "-X1", "scheme": "Gone" }), "no such scheme"),
        ("set_member_numbering", json!({ "name": " " }), "no name"),
        ("set_member_numbering", json!({ "name": "Bad", "prefix": "a?" }), "a sign no designation has"),
        ("set_member_numbering", json!({ "name": "Gone", "remove": true }), "no such scheme"),
    ] {
        assert!(run(&mut s, name, args).is_err(), "{why}");
    }
    // Each is one typed step that undo takes back.
    let (p, prj) = (crate::Plugins::new(Vec::<String>::new()), s.project().unwrap().clone());
    let prj = step(&p, &prj, "set_member_numbering", json!({ "name": "Tens", "sort": true }), true, &[]);
    let prj = step(&p, &prj, "set_member_numbering", json!({ "name": "Tens", "remove": true }), true, &[]);
    assert!(prj.member_numberings.is_empty());
}

/// Roadmap F08.12: marked terminals move as one step, with their gaps or together, and blocks as a whole.
#[test]
fn several_terminals_move_in_one_step() {
    let mut s = demo_session();
    let strip = run(&mut s, "get_strip", json!({ "strip": "-X1" })).unwrap();
    let id = |n: usize| strip["terminals"][n]["id"].as_u64().unwrap();
    let moved = run(&mut s, "move_terminals", json!({ "strip": "-X1", "ids": [id(1), id(3)], "steps": -1 })).unwrap();
    assert_eq!(labels(&moved), ["2", "1", "PE", "3"]);
    let moved = run(&mut s, "move_terminals", json!({ "strip": "-X1", "ids": [id(1), id(2)] })).unwrap();
    assert_eq!(labels(&moved), ["1", "PE", "2", "3"]);
    let moved = run(&mut s, "move_terminals", json!({ "strip": "-X1", "ids": [id(3), id(2)], "before": id(0) })).unwrap();
    assert_eq!(labels(&moved), ["PE", "3", "1", "2"]);
    assert!(run(&mut s, "move_terminals", json!({ "strip": "-X1", "ids": [id(3)], "before": id(0), "steps": 1 })).is_err());
    assert!(run(&mut s, "move_terminals", json!({ "strip": "-X1", "ids": [999_999] })).is_err());
    // A block goes with all its levels.
    let mut s = with_project(openecraft_core::sample::example("connector_handling").unwrap());
    let strip = run(&mut s, "get_strip", json!({ "strip": "-X1" })).unwrap();
    let moved = run(&mut s, "move_terminals", json!({ "strip": "-X1", "ids": [strip["terminals"][1]["id"]], "steps": 1 })).unwrap();
    assert_eq!(moved["blocks"], json!([["2", "2+", "2-"], ["1", "1+", "1-"]]));
    assert!(moved["level_problems"].as_array().unwrap().is_empty());
}

#[test]
fn a_strip_is_sorted_by_the_criterion_given() {
    let mut s = demo_session();
    for label in ["10", "2+"] {
        add_terminal(&mut s, label);
    }
    let by = |s: &mut Session, by: &str| labels(&run(s, "sort_strip", json!({ "strip": "-X1", "by": by })).unwrap());
    assert_eq!(by(&mut s, "numeric"), ["1", "2", "2+", "3", "10", "PE"]);
    // The terminals of a jumper side by side.
    for key in ["1", "3"] {
        run(&mut s, "set_terminal", json!({ "strip": "-X1", "terminal": key, "jumper": 5 })).unwrap();
    }
    assert_eq!(by(&mut s, "jumper"), ["1", "3", "2", "2+", "10", "PE"]);
    // Sorted by designation the strip has no order of its own any more.
    assert_eq!(by(&mut s, "designation"), ["1", "2", "2+", "3", "10", "PE"]);
    let prj = s.project().unwrap();
    assert!(prj.pages.iter().flat_map(|p| &p.symbols).filter(|x| x.tag == "-X1").all(|x| x.sort_key.is_empty()));
}

#[test]
fn moving_and_sorting_terminals_are_typed_steps_that_undo() {
    use crate::builtin::step_testing::step;
    let mut prj = openecraft_core::sample::demo_project();
    prj.normalize();
    let id = strips::terminals(&prj, "-X1")[0].id;
    let p = crate::Plugins::new(Vec::<String>::new());
    step(&p, &prj, "move_terminals", json!({ "strip": "-X1", "ids": [id] }), true, &[]);
    step(&p, &prj, "sort_strip", json!({ "strip": "-X1", "by": "cable" }), true, &[]);
}

/// Roadmap F08.6: ten terminals joined in fours give two four-level terminals and two singles.
#[test]
fn ten_terminals_joined_in_fours_give_two_blocks_and_two_singles() {
    let mut s = demo_session();
    for label in ["4", "5", "6", "7", "8", "9", "10"] {
        add_terminal(&mut s, label);
    }
    let strip = run(&mut s, "get_strip", json!({ "strip": "-X1" })).unwrap();
    let ids = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"].map(|n| strip["terminals"].as_array().unwrap().iter().find(|t| t["terminal"] == n).unwrap()["id"].as_u64().unwrap());
    let joined = run(&mut s, "join_terminals", json!({ "strip": "-X1", "ids": ids, "levels": 4 })).unwrap();
    assert_eq!(joined["joined"], 2);
    assert_eq!(joined["blocks"], json!([["1", "2", "3", "4"], ["5", "6", "7", "8"], ["9"], ["10"], ["PE"]]));
    // Blocks join with all their levels: 1 to 4 and 9 are five levels, the first on top.
    let five = run(&mut s, "join_terminals", json!({ "strip": "-X1", "ids": [ids[1], ids[8]], "falling": true })).unwrap();
    assert_eq!(five["blocks"], json!([["9", "4", "3", "2", "1"], ["5", "6", "7", "8"], ["10"], ["PE"]]));
    assert!(five["level_problems"].as_array().unwrap().iter().all(|p| !p.as_str().unwrap().contains("stand next")), "{}", five["level_problems"]);
    let split = run(&mut s, "split_terminals", json!({ "strip": "-X1", "ids": [ids[5]] })).unwrap();
    assert_eq!((split["split"].clone(), split["blocks"].clone()), (json!(1), json!([["9", "4", "3", "2", "1"], ["5"], ["6"], ["7"], ["8"], ["10"], ["PE"]])));
    // One terminal alone, no levels to split, no such terminal.
    for (command, id) in [("join_terminals", ids[9]), ("split_terminals", ids[9]), ("join_terminals", 999_999)] {
        assert!(run(&mut s, command, json!({ "strip": "-X1", "ids": [id] })).is_err());
    }
}

/// Roadmap F08.5: a main terminal joined onto the block of another terminal begins no area any more.
#[test]
fn a_main_terminal_joined_into_a_block_is_an_ordinary_one() {
    let mut s = demo_session();
    let ids: Vec<u64> = strips::terminals(s.project().unwrap(), "-X1").iter().map(|t| t.id).collect();
    run(&mut s, "set_main_terminals", json!({ "strip": "-X1", "ids": [ids[0], ids[1], ids[2]] })).unwrap();
    let joined = run(&mut s, "join_terminals", json!({ "strip": "-X1", "ids": [ids[0], ids[1]] })).unwrap();
    assert_eq!(joined["areas"].as_array().unwrap().iter().map(|a| a["terminals"].clone()).collect::<Vec<_>>(), [json!(["1", "2"]), json!(["3", "PE"])]);
    assert!(joined["level_problems"].as_array().unwrap().iter().all(|p| !p.as_str().unwrap().contains("area")), "{}", joined["level_problems"]);
}

/// The levels of a block that share a designation cannot stand side by side: they would be one terminal.
#[test]
fn levels_of_one_designation_are_not_split_into_one_terminal() {
    let mut s = with_project(openecraft_core::sample::example("connector_handling").unwrap());
    let ids = run(&mut s, "get_strip", json!({ "strip": "-X1" })).unwrap()["terminals"].as_array().unwrap().iter().map(|t| t["id"].as_u64().unwrap()).collect::<Vec<_>>();
    run(&mut s, "number_terminals", json!({ "strip": "-X1", "levels": "block", "letters": "replace" })).unwrap();
    let before = serde_json::to_value(s.project().unwrap()).unwrap();
    assert!(run(&mut s, "split_terminals", json!({ "strip": "-X1", "ids": [ids[0]] })).unwrap_err().contains("number them first"));
    assert_eq!(serde_json::to_value(s.project().unwrap()).unwrap(), before);
    // The jumpers stay on their terminals.
    run(&mut s, "number_terminals", json!({ "strip": "-X1", "levels": "each" })).unwrap();
    let split = run(&mut s, "split_terminals", json!({ "strip": "-X1", "ids": ids })).unwrap();
    assert_eq!(split["blocks"], json!([["1"], ["2"], ["3"], ["4"], ["5"], ["6"]]));
    assert_eq!(split["jumper_links"], json!([{ "a": "1", "b": "4", "kind": "plug_in" }, { "a": "3", "b": "6", "kind": "wire" }]));
}

/// Roadmap F08.5: main terminals and the parts of their areas through the commands, down to the bill of materials.
#[test]
fn an_area_has_a_part_of_its_own() {
    use crate::builtin::step_testing::step;
    let mut s = demo_session();
    let bill = |s: &mut Session| {
        let parts = strips::device_parts(s.project().unwrap(), "-X1", true, &|_| false);
        parts.iter().filter(|(number, _)| number == "GEN.TB-DISC-4").map(|(_, count)| *count as usize).sum::<usize>()
    };
    let none = bill(&mut s);
    let ids: Vec<u64> = strips::terminals(s.project().unwrap(), "-X1").iter().map(|t| t.id).collect();
    run(&mut s, "set_main_terminals", json!({ "strip": "-X1", "ids": [ids[1], ids[2]] })).unwrap();
    let out = run(&mut s, "set_area_part", json!({ "strip": "-X1", "id": ids[1], "part": "GEN.TB-DISC-4" })).unwrap();
    assert_eq!((&out["main_terminals"], &out["areas"][1]["part"], &out["areas"][1]["terminals"], &out["areas"][1]["open"]), (&json!(true), &json!("GEN.TB-DISC-4"), &json!(["2"]), &json!(0)));
    assert!(bill(&mut s) > none);
    assert!(run(&mut s, "set_area_part", json!({ "strip": "-X1", "id": 999_999, "part": "" })).is_err());
    let off = run(&mut s, "set_strip", json!({ "strip": "-X1", "main_terminals": false })).unwrap();
    assert_eq!((off["areas"].as_array().unwrap().len(), &off["main_terminals"]), (1, &json!(false)));
    assert_eq!(bill(&mut s), none);
    let (p, prj) = (crate::Plugins::new(Vec::<String>::new()), openecraft_core::sample::demo_project());
    let prj = step(&p, &prj, "set_area_part", json!({ "strip": "-X1", "id": ids[0], "part": "GEN.TB-2.5" }), true, &[]);
    step(&p, &prj, "set_main_terminals", json!({ "strip": "-X1", "ids": [ids[0]], "main": false }), true, &[]);
}

/// The type of a terminal in an area with a part of its own is that of this part, not that of the strip.
#[test]
fn a_terminal_of_an_area_has_the_type_of_its_part() {
    let mut s = new_session();
    let ids: Vec<u64> = [40, 80].map(|x| run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "term", "x": x, "y": 100, "tag": "-X5", "label": (x / 40).to_string() })).unwrap()["id"].as_u64().unwrap()).to_vec();
    run(&mut s, "set_area_part", json!({ "strip": "-X5", "id": ids[1], "part": "GEN.TB-N-2.5" })).unwrap();
    let prj = s.project().unwrap();
    let of = |id: u64| strips::terminal_type(prj, prj.pages[0].symbols.iter().find(|x| x.id == id).unwrap());
    assert_eq!([of(ids[0]), of(ids[1])], ["Feed-through", "N"]);
}

/// The designations of the function templates as a typed step, by a scheme too.
#[test]
fn terminals_are_named_by_the_templates_of_their_part() {
    use crate::builtin::step_testing::step;
    use openecraft_core::parts::{FnKind, FunctionTemplate, Part};
    let mut prj = openecraft_core::sample::demo_project();
    let functions = ["U1", "V1"].map(|d| FunctionTemplate { designation: d.into(), ..FunctionTemplate::new(FnKind::Terminal, "1 2") });
    prj.parts.push(Part { number: "ACME.MOTOR".into(), functions: functions.to_vec(), ..Default::default() });
    prj.normalize();
    let id = strips::terminals(&prj, "-X1")[0].id;
    let p = crate::Plugins::new(Vec::<String>::new());
    let prj = step(&p, &prj, "set_area_part", json!({ "strip": "-X1", "id": id, "part": "ACME.MOTOR" }), true, &[]);
    let prj = step(&p, &prj, "set_member_numbering", json!({ "name": "Motor", "by_part": true }), true, &[]);
    let prj = step(&p, &prj, "number_terminals", json!({ "strip": "-X1", "scheme": "Motor" }), true, &[]);
    assert_eq!(strips::terminals(&prj, "-X1").into_iter().map(|t| t.label).collect::<Vec<_>>(), ["U1", "V1", "3", "PE"]);
}

/// Roadmap F08.1: a strip left out of a report stays out of that one, and only there.
#[test]
fn a_strip_is_left_out_of_the_reports_named() {
    use openecraft_core::model::StripReport;
    let mut s = demo_session();
    run(&mut s, "add_strip", json!({ "strip": "-X90" })).unwrap();
    run(&mut s, "add_spare_terminal", json!({ "strip": "-X90" })).unwrap();
    let p = crate::Plugins::new(Vec::<String>::new());
    let shows = |s: &Session, report: StripReport, strip: &str| {
        let prj = s.project().unwrap();
        let an = openecraft_analysis::builtin_analysis(prj);
        let table = (p.report(report.report().name()).unwrap().run)(prj, &an).unwrap();
        table.rows.iter().any(|r| r[0] == strip)
    };
    // A strip of spares has no connections to show: the wired one is the example there.
    for left_out in StripReport::ALL {
        let strip = run(&mut s, "set_strip", json!({ "strip": "-X1", "left_out_of": left_out.report().name() })).unwrap();
        assert_eq!(strip["left_out_of"], json!([left_out.report().name()]));
        for report in StripReport::ALL {
            assert_eq!(shows(&s, report, "-X1"), report != left_out, "{report:?} without {left_out:?}");
        }
        assert!(shows(&s, StripReport::TerminalDiagram, "-X90"), "the other strip stays");
    }
    // It is still a strip with its parts, and saved with the project.
    assert!(run(&mut s, "list_strips", json!({})).unwrap().as_array().unwrap().iter().any(|x| x["strip"] == "-X1"));
    let (saved, _) = openecraft_core::storage::join(&openecraft_core::storage::split(s.project().unwrap()).unwrap()).unwrap();
    assert_eq!(saved.strips["-X1"].left_out, std::collections::BTreeSet::from([StripReport::TerminalLineup]));
    assert!(run(&mut s, "set_strip", json!({ "strip": "-X1", "left_out_of": "device_list" })).is_err());
    let strip = run(&mut s, "set_strip", json!({ "strip": "-X1", "left_out_of": "" })).unwrap();
    assert_eq!(strip["left_out_of"], json!([]));
    assert!(StripReport::ALL.into_iter().all(|r| shows(&s, r, "-X1")));
}

/// Roadmap F08.5: the parts that fit an area, and the connection points of the one chosen, in one step.
#[test]
fn the_part_of_an_area_is_chosen_from_those_that_fit() {
    use crate::builtin::step_testing::step;
    use openecraft_core::parts::{FnKind, FunctionTemplate, Part};
    let mut s = demo_session();
    let functions = ["11 12", "21 22"].map(|p| FunctionTemplate::new(FnKind::Terminal, p)).to_vec();
    s.project_mut().unwrap().parts.push(Part { number: "PAIR".into(), group: "Terminals".into(), functions, ..Default::default() });
    let ids: Vec<u64> = strips::terminals(s.project().unwrap(), "-X1").iter().map(|t| t.id).collect();
    run(&mut s, "set_main_terminals", json!({ "strip": "-X1", "ids": [ids[1], ids[3]] })).unwrap();
    let out = run(&mut s, "list_area_parts", json!({ "strip": "-X1", "id": ids[1], "all": true })).unwrap();
    assert_eq!(out["terminals"], json!(["2", "3"]));
    let numbers = |v: &Value| v.as_array().unwrap().iter().map(|p| p["part"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert!(numbers(&out["parts"]).contains(&"PAIR".to_string()) && !numbers(&out["parts"]).contains(&"GEN.TB-2.5".to_string()));
    assert!(numbers(&out["not_fitting"]).contains(&"GEN.TB-2.5".to_string()));
    let (p, prj) = (crate::Plugins::new(Vec::<String>::new()), s.project().unwrap().clone());
    let args = |on: bool| json!({ "strip": "-X1", "id": ids[1], "part": "PAIR", "designations": on });
    let points = |prj: &openecraft_core::model::Project| strips::terminals(prj, "-X1").iter().map(|t| prj.pages[t.page].symbols[t.sym].pins.join(" ")).collect::<Vec<_>>();
    // Without the option the designations stay.
    assert_eq!(points(&step(&p, &prj, "set_area_part", args(false), true, &[])), points(&prj));
    let page = prj.pages[strips::terminals(&prj, "-X1")[1].page].id;
    let after = step(&p, &prj, "set_area_part", args(true), true, &[page]);
    assert_eq!((points(&after)[1].as_str(), points(&after)[2].as_str(), &points(&after)[3]), ("11 12", "21 22", &points(&prj)[3]));
    let out = run(&mut s, "set_area_part", args(true)).unwrap();
    assert_eq!(out["replaced"].as_array().unwrap().len(), 2);
}

/// Roadmap F08.8: an opened terminal parts the nets shown, while the calculations reckon with it closed and say so.
#[test]
fn an_opened_terminal_parts_the_nets_shown_and_not_the_calculations() {
    use openecraft_core::model::ReportKind;
    use openecraft_core::netlist::as_drawn;
    let mut prj = openecraft_core::sample::demo_project();
    let t = strips::terminals(&prj, "-X1").into_iter().find(|t| t.label == "1").unwrap();
    prj.pages[t.page].symbols[t.sym].sym = "term_disc".into();
    let mut s = with_project(prj);
    let row = |strip: &Value| strip["terminals"].as_array().unwrap().iter().find(|r| r["id"] == t.id).unwrap().clone();
    let closed = s.project().unwrap().clone();
    let set = |s: &mut Session, id: u64, open: bool| run(s, "set_terminals_open", json!({ "strip": "-X1", "ids": [id], "open": open }));
    let opened = set(&mut s, t.id, true).unwrap();
    assert_eq!(row(&opened)["open"], true);
    let prj = s.project().unwrap().clone();
    let an = openecraft_analysis::builtin_analysis(&prj);
    let sides = |nl: &openecraft_core::netlist::Netlist| nl.pin_net[&(t.id, 0)] == nl.pin_net[&(t.id, 1)];
    assert!(sides(&an.netlist) && !sides(an.drawn(&prj)) && !sides(&as_drawn(&prj, &an.netlist)));
    // Every calculation has the rows it had, and one more that names the terminal.
    let before = openecraft_analysis::builtin_analysis(&closed);
    for kind in [ReportKind::ShortCircuit, ReportKind::Selectivity, ReportKind::LoadCalculation, ReportKind::PowerSupplyBudget, ReportKind::CableSizing, ReportKind::InstallationCircuits, ReportKind::BoardOverview] {
        let (old, new) = (before.report(&closed, kind).unwrap(), an.report(&prj, kind).unwrap());
        let (notes, rows): (Vec<_>, Vec<_>) = new.rows.iter().cloned().partition(|r| r[0].contains("closed: -X1:1"));
        assert_eq!((notes.len(), &rows), (1, &old.rows), "{kind:?}");
        assert_eq!(new.targets.len(), new.rows.len(), "{kind:?}");
    }
    let diagram = an.report(&prj, ReportKind::TerminalDiagram).unwrap();
    assert!(diagram.rows.iter().any(|r| r[0] == "-X1" && r[1] == "1" && r[8].ends_with("(open)")), "{:?}", diagram.rows);
    let said = |prj: &Project| openecraft_analysis::checked_analysis(prj).issues.iter().filter(|i| i.message().contains("-X1:1 is open")).count();
    assert_eq!((said(&closed), said(&prj)), (0, 1));
    // Only what can be opened is; closed again the project is as before.
    let fixed = strips::terminals(&prj, "-X1").into_iter().find(|x| x.label == "2").unwrap().id;
    assert!(set(&mut s, fixed, true).unwrap_err().contains("cannot be opened"));
    set(&mut s, t.id, false).unwrap();
    assert_eq!(*s.project().unwrap(), closed);
    let p = crate::Plugins::new(Vec::<String>::new());
    crate::builtin::step_testing::step(&p, &closed, "set_terminals_open", json!({ "strip": "-X1", "ids": [t.id], "open": true }), true, &[]);
}

/// Roadmap F08.9: the pieces of a terminal in a row, as one step; off the paper nothing is drawn.
#[test]
fn a_terminal_is_distributed_in_one_step() {
    use crate::builtin::step_testing::{refused, step};
    let (p, prj) = (crate::Plugins::new(Vec::<String>::new()), openecraft_core::sample::demo_project());
    let t = strips::terminals(&prj, "-X1").remove(0);
    let page = &prj.pages[t.page];
    let args = |count: Value, x: i32| json!({ "id": t.id, "page": page.name, "x": x, "y": 20, "count": count });
    let after = step(&p, &prj, "distribute_terminal", args(json!(3), 20), true, &[page.id]);
    assert_eq!(after.pieces()[&t.id].len(), 3);
    // The part of the demo names no connection points, so the number has to be given.
    refused(&p, &prj, "distribute_terminal", args(Value::Null, 20));
    refused(&p, &prj, "distribute_terminal", args(json!(90), 20));
}

/// Roadmap F08.3: marked terminals get their sides swapped, and a second time back.
#[test]
fn the_sides_of_marked_terminals_are_swapped() {
    use crate::builtin::step_testing::step;
    let mut s = demo_session();
    let before = s.project().unwrap().clone();
    let strip = run(&mut s, "get_strip", json!({ "strip": "-X1" })).unwrap();
    let row = |strip: &Value, name: &str| strip["terminals"].as_array().unwrap().iter().find(|t| t["terminal"] == name).unwrap().clone();
    let ids = json!([row(&strip, "1")["id"], row(&strip, "2")["id"]]);
    let swap = json!({ "strip": "-X1", "ids": ids });
    let turned = run(&mut s, "swap_terminal_sides", swap.clone()).unwrap();
    let (old, new) = (row(&strip, "1"), row(&turned, "1"));
    assert_ne!(old["external"], old["internal"]);
    assert_eq!((&new["external"], &new["internal"]), (&old["internal"], &old["external"]));
    let marked: Vec<&str> = turned["terminals"].as_array().unwrap().iter().filter(|t| t["sides_swapped"] == true).map(|t| t["terminal"].as_str().unwrap()).collect();
    assert_eq!(marked, ["1", "2"]);
    let (saved, _) = openecraft_core::storage::join(&openecraft_core::storage::split(s.project().unwrap()).unwrap()).unwrap();
    assert!(strips::terminals(&saved, "-X1").iter().all(|t| saved.pages[t.page].symbols[t.sym].sides_swapped == ["1", "2"].contains(&t.label.as_str())));
    assert!(run(&mut s, "swap_terminal_sides", json!({ "strip": "-X1", "ids": [999_999] })).is_err());
    run(&mut s, "swap_terminal_sides", swap.clone()).unwrap();
    assert_eq!(*s.project().unwrap(), before);
    step(&crate::Plugins::new(Vec::<String>::new()), &before, "swap_terminal_sides", swap, true, &[]);
}
