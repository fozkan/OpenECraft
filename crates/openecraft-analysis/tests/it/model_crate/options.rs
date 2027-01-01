use openecraft_core::options::*;
// uses of the module
use openecraft_core::model::*;
use std::collections::BTreeSet;
use openecraft_core::model::options::{Item, ModelOptions, Parked};
use openecraft_core::config::ConfigOption;
use openecraft_core::index::Index;
use openecraft_core::sample::demo_project;

fn with_pages(n: usize) -> Project {
    let mut prj = Project::new_default();
    for i in 1..n {
        let id = prj.new_id();
        prj.pages.push(Page::new(id, &(i + 1).to_string(), "Schematic", PageKind::Schematic));
    }
    prj
}

#[test]
fn inactive_content_is_taken_out_and_put_back() {
    let mut prj = demo_project();
    let before = prj.clone();
    let (pi, tag) = prj.pages.iter().enumerate().find_map(|(i, p)| p.symbols.iter().find(|s| !s.tag.is_empty()).map(|s| (i, s.tag.clone()))).unwrap();
    let ids: Vec<u64> = prj.pages[pi].symbols.iter().filter(|s| s.tag == tag).map(|s| s.id).collect();
    let wire = prj.pages[pi].wires[0].id;
    define(&mut prj, "Heating", "Optional heater", "").unwrap();
    assert_eq!(assign(&mut prj, "Heating", &[ids.clone(), vec![wire]].concat()).unwrap(), ids.len() + 1);
    assert_eq!(prj.model_options.option_of(wire).unwrap().name, "Heating");

    assert_eq!(set_active(&mut prj, "Heating", false).unwrap(), ids.len() + 1);
    assert!(!prj.pages[pi].symbols.iter().any(|s| ids.contains(&s.id)));
    assert!(!prj.pages[pi].wires.iter().any(|w| w.id == wire));
    let count = |prj: &Project| Index::build(prj).devices.get(&tag).map_or(0, |d| d.mains.len() + d.auxs.len() + d.others.len());
    assert_eq!(count(&prj) + ids.len(), count(&before));
    assert_eq!(set_active(&mut prj, "Heating", false).unwrap(), 0);

    set_active(&mut prj, "Heating", true).unwrap();
    assert_eq!(prj.pages, before.pages);
    remove(&mut prj, "Heating").unwrap();
    assert!(prj.model_options.is_empty());
}

#[test]
fn pages_keep_their_place() {
    let mut prj = with_pages(4);
    let order: Vec<u64> = prj.pages.iter().map(|p| p.id).collect();
    define(&mut prj, "B", "", "").unwrap();
    assign(&mut prj, "B", &[order[1], order[2]]).unwrap();
    set_active(&mut prj, "B", false).unwrap();
    assert_eq!(prj.pages.iter().map(|p| p.id).collect::<Vec<_>>(), vec![order[0], order[3]]);
    set_active(&mut prj, "B", true).unwrap();
    assert_eq!(prj.pages.iter().map(|p| p.id).collect::<Vec<_>>(), order);

    // The first page, and not all pages.
    assign(&mut prj, "B", &[order[0]]).unwrap();
    set_active(&mut prj, "B", false).unwrap();
    assert_eq!(prj.pages[0].id, order[3]);
    set_active(&mut prj, "B", true).unwrap();
    assert_eq!(prj.pages.iter().map(|p| p.id).collect::<Vec<_>>(), order);
    assign(&mut prj, "B", &[order[3]]).unwrap();
    assert!(set_active(&mut prj, "B", false).is_err());
}

#[test]
fn content_of_an_inactive_option_is_switched_off_on_assignment() {
    let mut prj = demo_project();
    let s = prj.pages[0].symbols.first().map(|s| s.id).or_else(|| prj.pages[1].symbols.first().map(|s| s.id)).unwrap();
    define(&mut prj, "Off", "", "").unwrap();
    set_active(&mut prj, "Off", false).unwrap();
    assign(&mut prj, "Off", &[s]).unwrap();
    assert!(!in_pages(&prj, s));
    assert!(prj.switched_off_ids().contains(&s));
    prj.next_id = 1;
    prj.fix_next_id();
    assert!(prj.next_id > s);
    assert_eq!(unassign(&mut prj, &[s]), 1);
    assert!(in_pages(&prj, s));
    assert!(assign(&mut prj, "Off", &[999_999]).is_err());
    assert!(assign(&mut prj, "Nope", &[s]).is_err());
}

#[test]
fn options_follow_configurator_conditions() {
    let mut prj = with_pages(2);
    prj.configuration.options.push(ConfigOption { name: "HEATER".into(), choices: vec!["yes".into(), "no".into()], value: "yes".into() });
    assert!(define(&mut prj, "Heater", "", "PUMP=yes").is_err());
    define(&mut prj, "Heater", "", "HEATER=yes").unwrap();
    let page = prj.pages[1].id;
    assign(&mut prj, "Heater", &[page]).unwrap();
    assert!(by_conditions(&prj).unwrap().is_empty());
    prj.configuration.options[0].value = "no".into();
    assert_eq!(by_conditions(&prj).unwrap(), vec![("Heater".to_string(), false)]);
    set_active(&mut prj, "Heater", false).unwrap();
    assert_eq!(prj.pages.len(), 1);
    assert_eq!(page_count(&prj, prj.model_options.get("Heater").unwrap()), 1);
    let text = prj.to_json();
    let back = Project::from_json(&text).unwrap();
    assert_eq!(back.model_options, prj.model_options);
}

#[test]
fn pages_of_two_options_go_back_in_their_order() {
    let names = |prj: &Project| prj.pages.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
    for (off, on) in [(["Y", "X"], ["Y", "X"]), (["X", "Y"], ["X", "Y"]), (["X", "Y"], ["Y", "X"]), (["Y", "X"], ["X", "Y"])] {
        let mut prj = with_pages(4);
        let (b, c) = (prj.pages[1].id, prj.pages[2].id);
        define(&mut prj, "X", "", "").unwrap();
        define(&mut prj, "Y", "", "").unwrap();
        assign(&mut prj, "X", &[b]).unwrap();
        assign(&mut prj, "Y", &[c]).unwrap();
        for o in off {
            set_active(&mut prj, o, false).unwrap();
        }
        for o in on {
            set_active(&mut prj, o, true).unwrap();
        }
        assert_eq!(names(&prj), ["1", "2", "3", "4"], "off {off:?}, on {on:?}");
    }
}

#[test]
fn content_of_an_option_on_a_page_of_another_one() {
    let setup = || {
        let mut prj = demo_project();
        let (page, sym) = (prj.pages[1].id, prj.pages[1].symbols[0].id);
        define(&mut prj, "X", "", "").unwrap();
        define(&mut prj, "Y", "", "").unwrap();
        assign(&mut prj, "X", &[page]).unwrap();
        assign(&mut prj, "Y", &[sym]).unwrap();
        (prj, sym)
    };
    let visible = |prj: &Project, sym: u64| prj.pages.iter().any(|p| p.symbols.iter().any(|s| s.id == sym));
    // The page comes back without the symbol of the inactive option, which follows it.
    let (mut prj, sym) = setup();
    set_active(&mut prj, "X", false).unwrap();
    set_active(&mut prj, "Y", false).unwrap();
    set_active(&mut prj, "X", true).unwrap();
    assert!(!visible(&prj, sym));
    set_active(&mut prj, "Y", true).unwrap();
    assert!(visible(&prj, sym));
    // The symbol goes back into the page while that is parked.
    let (mut prj, sym) = setup();
    set_active(&mut prj, "Y", false).unwrap();
    set_active(&mut prj, "X", false).unwrap();
    set_active(&mut prj, "Y", true).unwrap();
    set_active(&mut prj, "X", true).unwrap();
    assert!(visible(&prj, sym));
}

#[test]
fn a_region_cannot_belong_to_an_option_but_follows_its_page() {
    let mut prj = with_pages(2);
    let id = prj.new_id();
    let poly = vec![openecraft_core::geom::p(0.0, 0.0), openecraft_core::geom::p(50.0, 0.0), openecraft_core::geom::p(50.0, 50.0)];
    prj.pages[1].regions.push(region::Region { id, polygon: poly, ..Default::default() });
    define(&mut prj, "Off", "", "").unwrap();
    set_active(&mut prj, "Off", false).unwrap();
    assert!(assign(&mut prj, "Off", &[id]).is_err());
    assert!(prj.model_options.get("Off").unwrap().members.is_empty());
    // A selection that holds a region and a symbol: the symbol is assigned, the region left out.
    let sym = prj.new_id();
    prj.pages[1].symbols.push(SymbolInst { id: sym, sym: "coil".into(), ..Default::default() });
    assert_eq!(regions_among(&prj, &[id, sym]).len(), 1);
    assert_eq!(assign(&mut prj, "Off", &[id, sym]).unwrap(), 1);
    assert!(!in_pages(&prj, sym) && in_pages(&prj, id));
    assert!(regions_left_out(1).unwrap().contains('1'));
    unassign(&mut prj, &[sym]);
    // Parked with its page and put back with it.
    let page = prj.pages[1].id;
    assign(&mut prj, "Off", &[page]).unwrap();
    assert!(!in_pages(&prj, id));
    unassign(&mut prj, &[page]);
    assert_eq!(prj.pages[1].regions[0].id, id);
}

/// Regression: the points placed for the numbers of the wires of an option are parked and put back
/// with them.
#[test]
fn the_numbers_of_the_wires_of_an_option_come_back() {
    use openecraft_core::conndef;
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a: openecraft_core::geom::p(0.0, 0.0), b: openecraft_core::geom::p(40.0, 0.0), ..Default::default() });
    conndef::set_number(&mut prj, &[(0, id)], "W7", true);
    let points = prj.pages[0].conn_defs.clone();
    define(&mut prj, "Off", "", "").unwrap();
    assign(&mut prj, "Off", &[id]).unwrap();
    let before = prj.clone();
    assert_eq!(set_active(&mut prj, "Off", false).unwrap(), 1, "the point is not counted");
    conndef::follow(&mut prj, &before, None);
    assert!(prj.pages[0].wires.is_empty() && prj.pages[0].conn_defs.is_empty());
    set_active(&mut prj, "Off", true).unwrap();
    assert_eq!(prj.pages[0].conn_defs, points);
    // Also when the wire is taken out of the option while it is off.
    set_active(&mut prj, "Off", false).unwrap();
    assert_eq!(unassign(&mut prj, &[id]), 1);
    assert_eq!((prj.pages[0].wires.len(), &prj.pages[0].conn_defs), (1, &points));
}

// ---- content switched off on its page (roadmap 2.23)

/// The demo with an option "Off" that holds an early page, and of another page the first symbol, a numbered wire,
/// a text and a shape.
fn mixed() -> (Project, u64) {
    let mut prj = demo_project();
    prj.normalize();
    let pi = (2..prj.pages.len()).find(|&i| prj.pages[i].symbols.len() > 1 && prj.pages[i].wires.len() > 1).expect("a page with symbols and wires");
    let (shape, text) = (prj.new_id(), prj.new_id());
    prj.pages[pi].graphics_mut().shapes_mut().insert(0, Shape { id: shape, ..Default::default() });
    prj.pages[pi].texts.insert(0, TextItem { id: text, text: "Off".into(), ..Default::default() });
    let wire = prj.pages[pi].wires[0].id;
    openecraft_core::conndef::set_number(&mut prj, &[(pi, wire)], "W99", true);
    let (page, on, symbol) = (prj.pages[1].id, prj.pages[pi].id, prj.pages[pi].symbols[0].id);
    define(&mut prj, "Off", "", "").unwrap();
    assign(&mut prj, "Off", &[page, symbol, wire, text, shape]).unwrap();
    prj.normalize();
    (prj, on)
}

fn page_of(prj: &Project, id: u64) -> &Page {
    prj.whole_pages().find(|pg| pg.id == id).unwrap()
}

/// `prj` as a version before roadmap 2.23 wrote it: the content of inactive options parked in them.
fn parked_form(prj: &Project) -> serde_json::Value {
    let mut v: serde_json::Value = serde_json::from_str(&prj.to_json()).unwrap();
    let mut parked = v["model_options"].as_object_mut().unwrap().remove("switched_off_pages").and_then(|p| p.as_array().cloned()).unwrap_or_default();
    for pg in v["pages"].as_array_mut().unwrap() {
        for item in pg.as_object_mut().unwrap().remove("switched_off").and_then(|s| s.as_array().cloned()).unwrap_or_default() {
            parked.push(serde_json::json!({ "page": pg["id"], "index": item["index"], "item": item["item"] }));
        }
    }
    v["model_options"]["options"][0]["parked"] = parked.into();
    v["format"] = DATED_FORMAT.number().into();
    v
}

#[test]
fn switching_leaves_the_content_on_its_page_and_back_equals_before() {
    let (on, id) = mixed();
    let mut off = on.clone();
    assert_eq!(set_active(&mut off, "Off", false).unwrap(), 5);
    let page = page_of(&off, id);
    assert_eq!(page.switched_off_items().len(), 5, "with the point of the number");
    assert_eq!(page.symbols.len() + 1, page_of(&on, id).symbols.len());
    assert_eq!(off.pages.len() + 1, on.pages.len());
    // With the format it needs now.
    off.normalize();
    let held = off.clone();
    assert_eq!(settle(&mut off), 0);
    assert!(off == held, "a second run changes nothing");
    off.normalize();
    assert!(off == held);
    assert!(Project::from_json(&off.to_json()).unwrap() == off);
    assert_eq!(set_active(&mut off, "Off", true).unwrap(), 5);
    off.normalize();
    assert!(off == on);
}

#[test]
fn items_of_two_options_go_back_to_their_places_in_any_order() {
    let mut prj = demo_project();
    let pi = prj.pages.iter().position(|p| p.symbols.len() > 3).unwrap();
    let ids: Vec<u64> = prj.pages[pi].symbols.iter().map(|s| s.id).collect();
    for (name, id) in [("X", ids[1]), ("Y", ids[2])] {
        define(&mut prj, name, "", "").unwrap();
        assign(&mut prj, name, &[id]).unwrap();
    }
    for (off, on) in [(["X", "Y"], ["X", "Y"]), (["X", "Y"], ["Y", "X"]), (["Y", "X"], ["X", "Y"]), (["Y", "X"], ["Y", "X"])] {
        off.iter().for_each(|o| assert_eq!(set_active(&mut prj, o, false).unwrap(), 1));
        on.iter().for_each(|o| assert_eq!(set_active(&mut prj, o, true).unwrap(), 1));
        assert_eq!(prj.pages[pi].symbols.iter().map(|s| s.id).collect::<Vec<_>>(), ids, "off {off:?}, on {on:?}");
    }
}

#[test]
fn a_kept_analysis_equals_a_fresh_one_after_every_switch() {
    use openecraft_core::analysis::{Analysis, QueryDb};
    use openecraft_core::changes::ChangeSet;
    use openecraft_core::engine::{diff, Op};
    let (mut prj, _) = mixed();
    let mut db = QueryDb::default();
    db.analyse(&prj);
    for active in [false, true, false] {
        let before = prj.clone();
        set_active(&mut prj, "Off", active).unwrap();
        let ops: Vec<Op> = diff(&before, &prj).into_iter().map(Op::Typed).collect();
        db.set_changes(ChangeSet::of_ops_in(&ops, &prj));
        let (kept, fresh) = (db.analyse(&prj), Analysis::build(&prj));
        assert!(kept.netlist == fresh.netlist && kept.index == fresh.index && kept.connections == fresh.connections && kept.wiring == fresh.wiring && kept.routing == fresh.routing, "active {active}");
        // The step and its inverse, as undo and redo apply them.
        let mut there = before.clone();
        there.apply_step(&ops).unwrap();
        assert!(there == prj, "redo, active {active}");
        let back: Vec<Op> = ops.iter().rev().map(Op::inverse).collect();
        there.apply_step(&back).unwrap();
        assert!(there == before, "undo, active {active}");
    }
}

#[test]
fn a_page_deleted_with_switched_off_content_comes_back_with_it() {
    use openecraft_core::engine::{diff, Op};
    let (mut prj, id) = mixed();
    set_active(&mut prj, "Off", false).unwrap();
    let mut gone = prj.clone();
    gone.pages.retain(|p| p.id != id);
    let ops: Vec<Op> = diff(&gone, &prj).into_iter().map(Op::Typed).collect();
    gone.apply_step(&ops).unwrap();
    assert!(gone == prj);
}

#[test]
fn parked_content_of_older_files_is_put_on_its_pages() {
    let (mut prj, _) = mixed();
    set_active(&mut prj, "Off", false).unwrap();
    prj.normalize();
    let old = parked_form(&prj);
    assert!(old.to_string().contains("\"parked\"") && !old.to_string().contains("switched_off"));
    let mut back = Project::from_json(&old.to_string()).unwrap();
    assert!(back == prj, "as if it had been switched off here");
    assert_eq!(back.file_format(), NEWEST_FORMAT);
    assert!(!back.to_json().contains("\"parked\""));
    set_active(&mut back, "Off", true).unwrap();
    assert!(back.pages == mixed().0.pages);
    // The project a revision keeps is read alike, and the revision still equals its pages.
    openecraft_core::revision::create(&mut prj, "A", "2026-01-01", "me", "", false);
    openecraft_core::revision::add_checkpoint(&mut prj, "B", "", "", "").unwrap();
    let i = prj.revisions.iter().position(|r| !r.project.is_default()).unwrap();
    let mut v = parked_form(&prj);
    let kept = parked_form(&prj.revisions[i].project.0);
    v["revisions"][i]["pages"] = kept["pages"].clone();
    v["revisions"][i]["project"] = kept;
    let back = Project::from_json(&v.to_string()).unwrap();
    let r = &back.revisions[i];
    assert_eq!(r.project.0.switched_off().count(), prj.switched_off().count());
    assert!(*r.pages.0 == *openecraft_core::properties::pages_with_rows(&r.project.0));
}

#[test]
fn parked_content_without_its_page_is_kept_and_reported() {
    let (mut prj, id) = mixed();
    set_active(&mut prj, "Off", false).unwrap();
    let count = prj.switched_off().count();
    let mut old = parked_form(&prj);
    old["pages"].as_array_mut().unwrap().retain(|p| p["id"] != id);
    let mut back = Project::from_json(&old.to_string()).unwrap();
    assert_eq!((back.lost_content().count(), back.switched_off().count()), (5, count));
    assert!(back.lost_content().all(|(_, page)| page == id));
    let again = Project::from_json(&back.to_json()).unwrap();
    assert!(again == back, "kept by a save");
    let found = openecraft_core::verify::verify_data(&back).findings.iter().filter(|f| f.message.contains(&format!("its page {id} no longer exists"))).count();
    assert_eq!(found, 5);
    openecraft_core::verify::repair(&mut back);
    set_active(&mut back, "Off", true).unwrap();
    assert_eq!(back.lost_content().count(), 5, "neither a repair nor the switch drops it");
    // Without the option too: the content is in the file.
    let mut bare = back.clone();
    remove(&mut bare, "Off").unwrap();
    assert!(bare.model_options.options.is_empty());
    assert_eq!(Project::from_json(&bare.to_json()).unwrap().lost_content().count(), 5);
    // The page is there again: so is its content.
    back.pages.push(Page::new(id, "99", "", PageKind::Schematic));
    settle(&mut back);
    let page = back.pages.last().unwrap();
    assert_eq!((back.lost_content().count(), page.symbols.len(), page.wires.len(), page.graphics().shapes().len()), (0, 1, 1, 1));
}

#[test]
fn parked_content_of_a_parked_page_and_pages_without_an_order_are_read() {
    let (prj, id) = mixed();
    let order: Vec<u64> = prj.pages.iter().map(|p| p.id).collect();
    let mut both = prj.clone();
    define(&mut both, "Page", "", "").unwrap();
    assign(&mut both, "Page", &[id]).unwrap();
    set_active(&mut both, "Off", false).unwrap();
    set_active(&mut both, "Page", false).unwrap();
    assert_eq!(page_of(&both, id).switched_off_items().len(), 5);
    let mut old = parked_form(&both);
    // The items of the parked page beside it, no order: a file of the first version of options.
    let parked = old["model_options"]["options"][0]["parked"].as_array_mut().unwrap();
    let mut items = Vec::new();
    for p in parked.iter_mut() {
        p.as_object_mut().unwrap().remove("order");
        if let Some(held) = p["item"]["Page"].as_object_mut().and_then(|pg| pg.remove("switched_off")) {
            items.extend(held.as_array().unwrap().iter().map(|s| serde_json::json!({ "page": id, "index": s["index"], "item": s["item"] })));
        }
    }
    parked.extend(items);
    let mut back = Project::from_json(&old.to_string()).unwrap();
    assert_eq!((back.lost_content().count(), page_of(&back, id).switched_off_items().len()), (0, 5));
    set_active(&mut back, "Page", true).unwrap();
    set_active(&mut back, "Off", true).unwrap();
    assert_eq!(back.pages.iter().map(|p| p.id).collect::<Vec<_>>(), order);
    assert!(page_of(&back, id) == page_of(&prj, id));
}

#[test]
fn another_state_of_an_object_is_kept_apart_and_an_equal_one_is_not() {
    let (on, id) = mixed();
    let mut off = on.clone();
    set_active(&mut off, "Off", false).unwrap();
    // The page of one side, the options of the other: both hold the symbol.
    let mut old = parked_form(&off);
    old["pages"] = serde_json::from_str::<serde_json::Value>(&on.to_json()).unwrap()["pages"].clone();
    let back = Project::from_json(&old.to_string()).unwrap();
    assert!(back.pages == off.pages && back.lost_content().next().is_none());
    let symbol = page_of(&on, id).symbols[0].id;
    for p in old["model_options"]["options"][0]["parked"].as_array_mut().unwrap() {
        if p["item"]["Symbol"]["id"] == symbol {
            p["item"]["Symbol"]["function_text"] = "changed".into();
        }
    }
    let back = Project::from_json(&old.to_string()).unwrap();
    let lost: Vec<_> = back.lost_content().collect();
    assert_eq!(lost.len(), 1);
    assert!(matches!(lost[0], (Item::Symbol(s), 0) if s.function_text == "changed" && s.id != symbol));
    assert!(Project::from_json(&back.to_json()).unwrap() == back, "with the id it got");
}

#[test]
fn the_first_save_of_an_older_folder_writes_the_pages_that_took_their_content_back() {
    use openecraft_core::storage::{canonical, INDEX};
    use openecraft_core::store::{FolderStore, ProjectStore};
    let (mut prj, id) = mixed();
    set_active(&mut prj, "Off", false).unwrap();
    prj.normalize();
    let dir = std::env::temp_dir().join(format!("oec-options-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let index = dir.join(INDEX);
    drop(FolderStore::create(&index, &prj).unwrap());
    let old = parked_form(&prj);
    let page = dir.join(format!("pages/{id}.json"));
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&page).unwrap()).unwrap();
    v.as_object_mut().unwrap().remove("switched_off").expect("the content is in the file of its page");
    std::fs::write(&page, canonical(&v).unwrap()).unwrap();
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    v["project"]["model_options"] = old["model_options"].clone();
    std::fs::write(&index, canonical(&v).unwrap()).unwrap();
    let mut store = FolderStore::open(&index).unwrap();
    let base = store.load().unwrap().project;
    assert!(base.switched_off().count() == prj.switched_off().count());
    assert!(store.pages_stale(&base).unwrap());
    let mut edited = base.clone();
    edited.info.name = "Edited".into();
    let changes = store.changes(Some(&base), &edited, true).unwrap();
    store.commit(&changes).unwrap();
    assert!(!store.pages_stale(&edited).unwrap());
    let read = FolderStore::open(&index).unwrap().load().unwrap().project;
    assert!(read.pages == edited.pages && read.model_options == edited.model_options);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn files_of_another_program_leave_the_switched_off_drawing_with_the_page() {
    use openecraft_core::storage::take_over;
    let (mut prj, id) = mixed();
    set_active(&mut prj, "Off", false).unwrap();
    prj.normalize();
    let mut other = prj.clone();
    let shape = other.new_id();
    let page = other.pages.iter_mut().find(|p| p.id == id).unwrap();
    page.graphics_mut().shapes_mut().push(Shape { id: shape, ..Default::default() });
    let merged = take_over(&prj, &other, &std::iter::once(format!("pages/{id}.graphics.json")).collect());
    assert_eq!(page_of(&merged, id).switched_off_items(), page_of(&prj, id).switched_off_items());
    assert!(page_of(&merged, id).graphics().shapes().iter().any(|s| s.id == shape));
}

/// A line of the journal of an older version, its values with the parked content: the options as `prj` has them,
/// `content` parked.
fn older_options(prj: &Project, content: &[Parked]) -> ModelOptions {
    let mut v = serde_json::json!({ "options": prj.model_options.options });
    v["options"][0]["parked"] = serde_json::to_value(content).unwrap();
    serde_json::from_value(v).unwrap()
}

#[test]
fn the_journal_of_an_older_version_is_replayed() {
    use openecraft_core::engine::replay::{replay, Report};
    use openecraft_core::engine::{journal::Line, ClientId, FieldValue, Object, Op, Origin, Place, Txn, TypedOp};
    let (on, id) = mixed();
    let mut off = on.clone();
    set_active(&mut off, "Off", false).unwrap();
    let symbol = page_of(&on, id).symbols[0].clone();
    let member: BTreeSet<u64> = [symbol.id].into();
    let (mut on, mut off) = (on, off);
    // One symbol alone, so that the line is short.
    on.model_options.options[0].members = member.clone();
    off.clone_from(&on);
    set_active(&mut off, "Off", false).unwrap();
    let content = [Parked { page: id, index: 0, item: Item::Symbol(Box::new(symbol.clone())), order: Vec::new() }];
    let (with, without) = (FieldValue::model_options(older_options(&off, &content)), FieldValue::model_options(on.model_options.clone()));
    let (at, object) = (Place { parent: id, index: 0 }, Object::Symbol(Box::new(symbol)));
    let line = |seq, ops: Vec<TypedOp>| Line::at(seq, 1, "a1b2", &Txn::new(ClientId(1), Origin::Editor, "test", 0, ops.into_iter().map(Op::Typed).collect()), 0);
    let hide = line(1, vec![TypedOp::Delete { at, object: object.clone() }, TypedOp::set_field(without.clone(), with.clone())]);
    let show = line(2, vec![TypedOp::Create { at, object }, TypedOp::set_field(with, without)]);
    let mut prj = on.clone();
    for _ in 0..2 {
        let mut report = Report::default();
        replay(&mut prj, &hide, &mut report);
        assert!(report.conflicts.is_empty(), "{:?}", report.conflicts);
        assert!(prj == off);
    }
    let mut report = Report::default();
    replay(&mut prj, &show, &mut report);
    assert!(report.conflicts.is_empty(), "{:?}", report.conflicts);
    assert!(prj == on);
    // The files changed the option otherwise meanwhile: they keep it, with its content once, and the line's can be taken.
    prj.model_options.options[0].description = "Theirs".into();
    let mut report = Report::default();
    replay(&mut prj, &hide, &mut report);
    report.settle(&prj);
    assert_eq!(report.conflicts.len(), 1, "{:?}", report.conflicts);
    let c = &report.conflicts[0];
    assert_eq!(c.property, "/model_options/options");
    assert_eq!(prj.model_options.options[0].description, "Theirs");
    assert_eq!(page_of(&prj, id).symbols.iter().filter(|s| member.contains(&s.id)).count(), 1);
    assert!(prj.switched_off().next().is_none());
    assert!(c.fits(&mut prj.clone()) && c.values(&prj).0 != c.values(&prj).1);
    c.ours.as_ref().unwrap().apply(&mut prj).unwrap();
    assert!(prj.model_options.options == off.model_options.options);
}

#[test]
fn a_page_taken_from_a_revision_keeps_the_switched_off_content_of_the_project() {
    use openecraft_core::compare::{take, Item as Change};
    let (mut prj, id) = mixed();
    set_active(&mut prj, "Off", false).unwrap();
    prj.normalize();
    let old = prj.clone();
    // Changed since: the content stays as the project has it.
    let mut now = prj.clone();
    now.pages.iter_mut().find(|p| p.id == id).unwrap().texts.clear();
    take(&mut now, &old, &Change::Page(id));
    assert_eq!(page_of(&now, id).switched_off_items(), page_of(&old, id).switched_off_items());
    // Deleted since: it comes back with the page.
    let mut now = prj.clone();
    now.pages.retain(|p| p.id != id);
    take(&mut now, &old, &Change::Page(id));
    assert_eq!(page_of(&now, id).switched_off_items().len(), 5);
    // A revision from when the option was on: its content stays switched off, once.
    let on = mixed().0;
    let symbol = page_of(&on, id).symbols[0].id;
    for deleted in [false, true] {
        let mut now = prj.clone();
        if deleted {
            now.pages.retain(|p| p.id != id);
        }
        take(&mut now, &on, &Change::Page(id));
        settle(&mut now);
        let page = page_of(&now, id);
        assert_eq!((page.switched_off_items().len(), page.symbols.len()), (5, page_of(&prj, id).symbols.len()), "deleted {deleted}");
        assert!(page.symbols.iter().all(|s| s.id != symbol) && now.switched_off_ids().iter().filter(|x| **x == symbol).count() == 1);
        assert!(now.lost_content().next().is_none());
    }
    // One from when it was off, taken while it is on: the content is in effect.
    let mut now = on.clone();
    take(&mut now, &old, &Change::Page(id));
    assert!(page_of(&now, id).switched_off_items().is_empty());
    assert_eq!(page_of(&now, id).symbols.iter().map(|s| s.id).collect::<Vec<_>>(), page_of(&on, id).symbols.iter().map(|s| s.id).collect::<Vec<_>>());
    // Another project gets what is in effect alone.
    let mut other = with_pages(1);
    take(&mut other, &old, &Change::Page(id));
    assert!(other.switched_off().next().is_none());
}

#[test]
fn content_of_an_option_that_is_gone_is_in_effect() {
    let (on, _) = mixed();
    let mut off = on.clone();
    set_active(&mut off, "Off", false).unwrap();
    // As a merge that takes the options of the side that removed the option.
    off.model_options.options.clear();
    settle(&mut off);
    assert!(off.pages == on.pages && off.switched_off().next().is_none());
}

#[test]
fn a_page_kept_on_the_server_comes_back_by_the_options_of_now() {
    use openecraft_core::collab::{restore, Target};
    let (on, id) = mixed();
    let mut off = on.clone();
    set_active(&mut off, "Off", false).unwrap();
    off.pages.retain(|p| p.id != id);
    let back = restore(&off, &on, &[Target::Page(id)]);
    assert_eq!(page_of(&back, id).switched_off_items().len(), 5);
}

#[test]
fn joined_projects_follow_the_options_they_get() {
    let (on, id) = mixed();
    let mut off = on.clone();
    set_active(&mut off, "Off", false).unwrap();
    // The options of one user, the page of the other.
    let owned = openecraft_core::collab::Owned { pages: Default::default(), project: true };
    let merged = openecraft_core::collab::merge(&on, &off, &owned);
    assert!(page_of(&merged, id) == page_of(&off, id));
    let merged = openecraft_core::collab::merge(&off, &on, &owned);
    assert!(page_of(&merged, id) == page_of(&on, id));
}

/// Every id of the project is there once.
fn assert_ids_once(prj: &Project, what: &str) {
    let mut seen = BTreeSet::new();
    let doubled: Vec<u64> = prj.object_ids().into_iter().filter(|id| !seen.insert(*id)).collect();
    assert!(doubled.is_empty(), "{what}: doubled {doubled:?}");
}

#[test]
fn a_page_that_is_switched_off_and_taken_from_a_revision_doubles_no_id_and_loses_nothing() {
    use openecraft_core::compare::{diff, take, Item as Change};
    // The page itself is off, and so are items on it.
    let (mut on, id) = mixed();
    define(&mut on, "Page", "", "").unwrap();
    assign(&mut on, "Page", &[id]).unwrap();
    on.normalize();
    let mut items_off = on.clone();
    set_active(&mut items_off, "Off", false).unwrap();
    for (what, old) in [("all on", &on), ("items off", &items_off)] {
        for also in [false, true] {
            let mut prj = on.clone();
            if also {
                set_active(&mut prj, "Off", false).unwrap();
            }
            set_active(&mut prj, "Page", false).unwrap();
            prj.normalize();
            let what = format!("{what}, items off now {also}");
            assert_ids_once(&prj, &what);
            let held = page_of(&prj, id).clone();
            assert!(diff(&prj, old).iter().any(|d| d.item == Change::Page(id)), "{what}: offered");
            let mut now = prj.clone();
            take(&mut now, old, &Change::Page(id));
            settle(&mut now);
            now.normalize();
            assert_eq!(now.pages.len(), prj.pages.len() + 1, "{what}: added once");
            let copy = now.pages.iter().find(|pg| !prj.pages.iter().any(|p| p.id == pg.id)).unwrap();
            let kept: BTreeSet<u64> = prj.object_ids().into_iter().collect();
            assert!(!kept.contains(&copy.id) && item_ids(copy).iter().all(|x| !kept.contains(x)), "{what}: new ids");
            let revision = page_of(old, id);
            // All of the revision's page that the options of now have in effect; what they switch off stays with the page that is off.
            let whole = revision.symbols.len() + revision.switched_off_items().iter().filter(|s| matches!(s.item, Item::Symbol(_))).count();
            let expected = whole - page_of(&prj, id).switched_off_items().iter().filter(|s| matches!(s.item, Item::Symbol(_))).count();
            assert_eq!((copy.symbols.len(), copy.switched_off_items().len()), (expected, 0), "{what}: the content of the revision");
            assert_ids_once(&now, &what);
            assert!(page_of(&now, id) == &held, "{what}: the switched-off page is as it was");
            assert!(Project::from_json(&now.to_json()).unwrap() == now, "{what}: read back");
            set_active(&mut now, "Page", true).unwrap();
            set_active(&mut now, "Off", true).unwrap();
            now.normalize();
            assert_ids_once(&now, &what);
            assert!(page_of(&now, id) == page_of(&on, id), "{what}: switched on again");
            assert!(now.lost_content().next().is_none(), "{what}");
        }
    }
}

/// [`mixed`] as an older file whose page with the options' items is gone: five objects kept without a page.
fn with_lost() -> Project {
    let (mut prj, id) = mixed();
    set_active(&mut prj, "Off", false).unwrap();
    let mut old = parked_form(&prj);
    old["pages"].as_array_mut().unwrap().retain(|p| p["id"] != id);
    Project::from_json(&old.to_string()).unwrap()
}

#[test]
fn lost_content_comes_back_on_another_page() {
    let mut prj = with_lost();
    let lost: BTreeSet<u64> = prj.lost_content().map(|(item, _)| item.id()).collect();
    let wire = prj.lost_content().find_map(|(item, _)| matches!(item, Item::Wire(_)).then(|| item.id())).unwrap();
    let before = prj.clone();
    let target = prj.pages.iter().find(|pg| pg.kind == PageKind::Schematic).unwrap().id;
    assert!(restore_lost(&mut prj, 99_999, &[]).is_err() && restore_lost(&mut prj, target, &[target]).is_err());
    let (at, cover) = (prj.pages.iter().position(|pg| pg.id == target).unwrap(), prj.pages.iter().find(|pg| !pg.kind.is_drawing()).unwrap().id);
    assert!(restore_lost(&mut prj, cover, &[]).is_err());
    prj.pages[at].locked = true;
    assert!(restore_lost(&mut prj, target, &[]).is_err(), "released");
    prj.pages[at].locked = false;
    assert!(prj == before, "a refusal changes nothing");
    // The wire with the point of its number; its option is off, so it is switched off there.
    assert_eq!(restore_lost(&mut prj, target, &[wire]), Ok(1));
    assert_eq!((prj.lost_content().count(), page_of(&prj, target).switched_off_items().len()), (3, 2));
    assert_eq!(restore_lost(&mut prj, target, &[]), Ok(3));
    assert_eq!(prj.lost_content().count(), 0);
    let held: BTreeSet<u64> = page_of(&prj, target).switched_off_items().iter().map(|s| s.item.id()).collect();
    assert_eq!(held, lost);
    assert!(Project::from_json(&prj.to_json()).unwrap() == prj);
    set_active(&mut prj, "Off", true).unwrap();
    let page = page_of(&prj, target);
    assert!(page.texts.iter().any(|t| t.text == "Off") && page.wires.iter().any(|w| w.id == wire));
    assert!(page.conn_defs.iter().any(|c| c.line == wire && c.number == "W99"), "the number came with its wire");
    assert_ids_once(&prj, "restored");
}

#[test]
fn a_kept_page_comes_back_after_the_page_named() {
    let (mut prj, id) = mixed();
    let page = page_of(&prj, id).clone();
    // Another state of the page, as a merge brings it: kept with new ids.
    let mut other = page.clone();
    other.description = "Another state".into();
    prj.model_options.hold(vec![Parked { page: 0, index: 0, item: Item::Page(Box::new(other)), order: Vec::new() }]);
    settle(&mut prj);
    let kept = prj.lost_content().next().unwrap().0.id();
    assert_ne!(kept, id);
    let first = prj.pages[0].id;
    assert_eq!(restore_lost(&mut prj, first, &[]), Ok(1), "a page goes beside any page");
    assert_eq!((prj.pages[1].id, prj.pages[1].name.clone()), (kept, format!("{}.2", page.name)));
    assert_ids_once(&prj, "a kept page");
}

#[test]
fn another_state_of_switched_off_content_comes_back_switched_off() {
    let (mut prj, id) = mixed();
    set_active(&mut prj, "Off", false).unwrap();
    let mut symbols = page_of(&prj, id).switched_off_items().iter().filter_map(|s| match &s.item {
        Item::Symbol(s) => Some(s.clone()),
        _ => None,
    });
    let mut symbol = symbols.next_back().unwrap();
    symbol.function_text = "Another state".into();
    prj.model_options.hold(vec![Parked { page: id, index: 0, item: Item::Symbol(symbol), order: Vec::new() }]);
    settle(&mut prj);
    let kept: Vec<u64> = prj.lost_content().map(|(item, _)| item.id()).collect();
    assert_eq!(kept.len(), 1);
    assert!(prj.option_content().get(&kept[0]).is_some_and(|(kind, page)| *kind == "symbol" && page.is_none()), "listed with its option");
    let symbols = page_of(&prj, id).symbols.len();
    assert_eq!(restore_lost(&mut prj, id, &[]), Ok(1));
    let page = page_of(&prj, id);
    assert_eq!((page.symbols.len(), page.switched_off_items().len()), (symbols, 6));
    assert_ids_once(&prj, "another state");
}

#[test]
fn the_content_of_options_is_listed_with_its_kind_and_page() {
    let (mut on, id) = mixed();
    let listed = |prj: &Project| prj.option_content().into_iter().map(|(id, (kind, pg))| (id, kind, pg.map(|p| p.id))).collect::<Vec<_>>();
    let all = listed(&on);
    assert_eq!(all.iter().map(|x| x.1).collect::<BTreeSet<_>>(), BTreeSet::from(["page", "shape", "symbol", "text", "wire"]));
    assert!(all.iter().all(|(own, kind, pg)| *pg == Some(if *kind == "page" { *own } else { id })));
    set_active(&mut on, "Off", false).unwrap();
    assert_eq!(listed(&on), all, "the same while it is switched off");
    assert!(listed(&with_lost()).iter().any(|x| x.2.is_none()));
}

#[test]
fn a_subproject_takes_switched_off_content_along_and_brings_it_back() {
    use openecraft_core::subproject::{extract, insert};
    let (mut whole, id) = mixed();
    // Only the switched-off symbol names its device.
    let symbol = whole.model_options.get("Off").unwrap().members.iter().copied().find(|m| page_of(&whole, id).symbols.iter().any(|s| s.id == *m)).unwrap();
    for pg in &mut whole.pages {
        pg.symbols.iter_mut().filter(|s| s.id == symbol).for_each(|s| s.tag = "-Q99".into());
    }
    whole.devices.insert("-Q99".into(), DeviceData { description: "Heater".into(), ..Default::default() });
    whole.normalize();
    let mut prj = whole.clone();
    set_active(&mut prj, "Off", false).unwrap();
    prj.normalize();
    let before = prj.clone();
    let mut sub = extract(&mut prj, "Part", "", &[id], "2026-12-22").unwrap();
    assert_eq!(page_of(&sub, id).switched_off_items().len(), 5);
    assert!(sub.devices.contains_key("-Q99") && !sub.model_options.get("Off").unwrap().active);
    assert_eq!(sub.pages.len(), 1);
    // Edited there: a new option that is off, and the content of the other one shown for the work.
    let text = sub.new_id();
    sub.pages[0].texts.push(TextItem { id: text, text: "Cooling".into(), ..Default::default() });
    define(&mut sub, "New", "", "").unwrap();
    assign(&mut sub, "New", &[text]).unwrap();
    set_active(&mut sub, "New", false).unwrap();
    set_active(&mut sub, "Off", true).unwrap();
    insert(&mut prj, &sub, "2026-12-23").unwrap();
    assert!(!prj.model_options.get("Off").unwrap().active && !prj.model_options.get("New").unwrap().active);
    let page = page_of(&prj, id);
    assert_eq!((page.switched_off_items().len(), page.symbols.len()), (6, page_of(&before, id).symbols.len()));
    assert!(prj.devices.contains_key("-Q99"));
    assert_ids_once(&prj, "inserted");
    set_active(&mut prj, "Off", true).unwrap();
    assert!(page_of(&prj, id).symbols == page_of(&whole, id).symbols && page_of(&prj, id).wires == page_of(&whole, id).wires);
}

#[test]
fn a_page_switched_off_while_its_subproject_is_out_is_replaced_too() {
    use openecraft_core::subproject::{extract, insert};
    let (mut prj, id) = mixed();
    define(&mut prj, "Page", "", "").unwrap();
    assign(&mut prj, "Page", &[id]).unwrap();
    let count = prj.whole_pages().count();
    let sub = extract(&mut prj, "Part", "", &[id], "").unwrap();
    set_active(&mut prj, "Page", false).unwrap();
    insert(&mut prj, &sub, "").unwrap();
    assert_eq!((prj.whole_pages().count(), prj.pages.iter().any(|pg| pg.id == id)), (count, false));
    assert_ids_once(&prj, "inserted");
}

#[test]
fn a_copied_page_takes_its_switched_off_content_along() {
    let (on, id) = mixed();
    let mut prj = on.clone();
    set_active(&mut prj, "Off", false).unwrap();
    prj.normalize();
    let at = prj.pages.iter().position(|pg| pg.id == id).unwrap();
    let before = page_of(&prj, id).clone();
    // Within the project.
    let mut twice = prj.clone();
    let copied = openecraft_core::transfer::duplicate_pages(&mut twice, &[at], None).unwrap();
    let copy = page_of(&twice, copied.pages[0]);
    // Without the point of the number W99, which the switched-off wire copied from keeps.
    assert_eq!((copy.symbols.len(), copy.switched_off_items().len()), (before.symbols.len(), 4));
    assert!(page_of(&twice, id) == &before);
    assert_ids_once(&twice, "duplicated");
    set_active(&mut twice, "Off", true).unwrap();
    let copy = page_of(&twice, copied.pages[0]);
    let point = copy.conn_defs.iter().filter(|c| c.hidden).all(|c| copy.wires.iter().any(|w| w.id == c.line));
    assert!(copy.switched_off_items().is_empty() && point);
    // Into another project, which gets the option as it is.
    let mut to = Project::new_default();
    let copied = openecraft_core::transfer::copy_pages_between(&prj, &[id], &mut to, 1, Default::default()).unwrap();
    assert!(!to.model_options.get("Off").unwrap().active);
    assert_eq!(page_of(&to, copied.pages[0]).switched_off_items().len(), 5);
    assert_ids_once(&to, "transferred");
}

/// A project whose option is off and holds a symbol, a wire and a text of the first page and the second page,
/// each with a name of the project nothing else uses.
fn used_while_off() -> Project {
    let mut prj = with_pages(2);
    let (symbol, wire, text) = (prj.new_id(), prj.new_id(), prj.new_id());
    prj.pages[0].symbols.push(SymbolInst { id: symbol, tag: "-K9".into(), sym: "user:own".into(), scheme: "Own".into(), function_def: "user.own".into(), function_text: "Only here".into(), ..Default::default() });
    prj.pages[0].wires.push(Wire { id: wire, class: "Own".into(), ..Default::default() });
    prj.pages[0].texts.push(TextItem { id: text, text: "A note".into(), layer: "Own".into(), ..Default::default() });
    prj.pages[1].location = "OWN".into();
    prj.pages[1].type_key = "own".into();
    let page = prj.pages[1].id;
    define(&mut prj, "Off", "", "").unwrap();
    assign(&mut prj, "Off", &[symbol, wire, text, page]).unwrap();
    set_active(&mut prj, "Off", false).unwrap();
    assert!(prj.pages.len() == 1 && prj.pages[0].symbols.is_empty() && prj.pages[0].wires.is_empty() && prj.pages[0].texts.is_empty());
    prj
}

#[test]
fn switched_off_content_follows_the_names_of_the_project() {
    use openecraft_core::{functions, graphics, props};
    let mut prj = used_while_off();
    graphics::rename_layer(&mut prj, "Own", "New");
    assert_eq!(prj.rename_class_references("Own", "New"), 1);
    prj.property_db.schemes.push(props::Scheme { name: "Own".into(), ..Default::default() });
    props::rename_scheme(&mut prj, "Own", "New").unwrap();
    assert_eq!(functions::remove(&mut prj, "user.own"), 1);
    let scheme = prj.library_id(props::KIND, "New");
    set_active(&mut prj, "Off", true).unwrap();
    let page = &prj.pages[0];
    assert_eq!((page.texts[0].layer.as_str(), page.wires[0].class.as_str()), ("New", "New"));
    assert_eq!((page.symbols[0].scheme.as_str(), page.symbols[0].function_def.as_str()), (scheme.as_str(), ""));
}

#[test]
fn what_only_switched_off_content_uses_is_in_use() {
    use openecraft_core::{maintenance, props, structure, symlib, translation};
    let mut prj = used_while_off();
    prj.structures.define(structure::Aspect::Location, "OWN", "");
    prj.structures.define(structure::Aspect::Location, "SPARE", "");
    for line in ["Only here", "Spare"] {
        prj.languages.dictionary.insert(line.into(), Default::default());
    }
    for name in ["Own", "Spare"] {
        prj.property_db.schemes.push(props::Scheme { name: name.into(), ..Default::default() });
    }
    let plan = maintenance::plan(&prj, &Default::default());
    assert_eq!(plan.remove.structure, ["+SPARE"]);
    assert_eq!(plan.remove.translations, ["Spare"]);
    assert_eq!(plan.remove.schemes, ["Spare"]);
    assert_eq!((structure::remove_unused(&mut prj), translation::remove_unused(&mut prj)), (1, 1));
    assert_eq!((symlib::usage(&prj, "user:own"), symlib::usage_counts(&prj).get("user:own")), (1, Some(&1)));
    // Nothing else of the project is read as switched on by this.
    assert!(prj.pages.len() == 1 && prj.pages[0].symbols.is_empty());
}

#[test]
fn a_dictionary_entry_with_a_placeholder_that_only_switched_off_content_fits_is_in_use() {
    use openecraft_core::{maintenance, translation};
    let mut prj = used_while_off();
    set_active(&mut prj, "Off", true).unwrap();
    prj.pages[0].texts[0].text = "Only here 7".into();
    set_active(&mut prj, "Off", false).unwrap();
    assert!(prj.pages[0].texts.is_empty());
    for line in ["Only here %0", "Spare %0"] {
        prj.languages.dictionary.insert(line.into(), Default::default());
    }
    assert_eq!(maintenance::plan(&prj, &Default::default()).remove.translations, ["Spare %0"]);
    assert_eq!(translation::remove_unused(&mut prj), 1);
    assert!(prj.languages.dictionary.contains_key("Only here %0"));
}

#[test]
fn a_deleted_device_keeps_the_data_its_switched_off_function_needs() {
    let mut prj = used_while_off();
    prj.devices.insert("-K9".into(), Default::default());
    openecraft_core::cross_select::delete_device(&mut prj, "-K9");
    assert!(prj.devices.contains_key("-K9"));
    set_active(&mut prj, "Off", true).unwrap();
    openecraft_core::cross_select::delete_device(&mut prj, "-K9");
    assert!(!prj.devices.contains_key("-K9") && prj.pages[0].symbols.is_empty());
}

/// The step that switches the option *Off* to `active`.
fn switch(active: bool) -> openecraft_core::engine::TypedOp {
    openecraft_core::engine::TypedOp::SwitchOption { option: "Off".into(), before: !active, after: active }
}

#[test]
fn a_switch_as_an_op_gives_the_project_and_the_changes_of_the_same_edit() {
    use openecraft_core::analysis::{Analysis, QueryDb};
    use openecraft_core::changes::{ChangeSet, Input, Objects};
    use openecraft_core::engine::{diff, Op};
    let (mut prj, id) = mixed();
    let page = prj.pages[1].id;
    let mut db = QueryDb::default();
    db.analyse(&prj);
    for active in [false, true, false] {
        let before = prj.clone();
        let mut edited = prj.clone();
        set_active(&mut edited, "Off", active).unwrap();
        let ops = [Op::Typed(switch(active))];
        prj.apply_step(&ops).unwrap();
        assert!(prj == edited, "active {active}");
        let set = ChangeSet::of_ops_in(&ops, &prj);
        assert_eq!(set.0, [Input::Page(page), Input::Page(id), Input::Pages, Input::Area("model_options")].into(), "active {active}");
        // The objects that came or went, as the edit names them.
        let as_edit: Vec<Op> = diff(&before, &prj).into_iter().map(Op::Typed).collect();
        assert_eq!(Objects::of_ops_in(&ops, &prj), Objects::of_ops_in(&as_edit, &prj), "active {active}");
        db.set_changes(set);
        let (kept, fresh) = (db.analyse(&prj), Analysis::build(&prj));
        assert!(kept.netlist == fresh.netlist && kept.index == fresh.index && kept.connections == fresh.connections && kept.wiring == fresh.wiring && kept.routing == fresh.routing, "active {active}");
        let mut back = prj.clone();
        back.apply_step(&[ops[0].inverse()]).unwrap();
        assert!(back == before, "undo, active {active}");
    }
    // Not what the op expects, and an option that is not there: nothing changes.
    let held = prj.clone();
    assert!(switch(false).apply(&mut prj).is_err());
    assert!(openecraft_core::engine::TypedOp::SwitchOption { option: "None".into(), before: true, after: false }.apply(&mut prj).is_err());
    assert!(prj == held);
    // Beside another op of the options what belonged to the option is not known: every page may differ.
    let other = Op::Typed(openecraft_core::engine::TypedOp::set_field(
        openecraft_core::engine::FieldValue::model_options(Default::default()),
        openecraft_core::engine::FieldValue::model_options(prj.model_options.clone()),
    ));
    let ops = [Op::Typed(switch(false)), other];
    assert!(ChangeSet::of_ops_in(&ops, &prj).contains(Input::Pages) && Objects::of_ops_in(&ops, &prj).partial);
}

#[test]
fn a_switch_in_the_journal_is_replayed_also_after_lines_of_the_builds_before_it() {
    use openecraft_core::engine::replay::{replay, Report};
    use openecraft_core::engine::{diff, journal, journal::Line, ClientId, Op, Origin, Txn, TypedOp};
    let (on, _) = mixed();
    let mut off = on.clone();
    set_active(&mut off, "Off", false).unwrap();
    let line = |seq, ops: Vec<TypedOp>| Line::at(seq, 1, "a1b2", &Txn::new(ClientId(1), Origin::Editor, "set_model_option", 0, ops.into_iter().map(Op::Typed).collect()), 0);
    // The builds before wrote the pages and the options, this one the option alone.
    let segment: String = [line(1, diff(&on, &off)), line(2, vec![switch(true)]), line(3, vec![switch(false)])].iter().map(|l| l.encode().unwrap()).collect();
    assert!(segment.lines().nth(1).unwrap().contains(r#"{"typed":{"switch_option":{"option":"Off","before":false,"after":true}}}"#), "{segment}");
    let read = journal::lines(segment.as_bytes());
    assert!(read.error.is_none() && read.lines.len() == 3);
    let run = |prj: &mut Project, lines: &[Line]| {
        let mut report = Report::default();
        lines.iter().for_each(|l| replay(prj, l, &mut report));
        report
    };
    let mut prj = on.clone();
    for (n, want) in [(1, &off), (2, &on), (3, &off)] {
        let mut prj = on.clone();
        let report = run(&mut prj, &read.lines[..n]);
        assert!(report.conflicts.is_empty() && prj == *want, "{n} lines: {:?}", report.conflicts);
    }
    // Twice, as after a kill before the fold.
    for _ in 0..2 {
        assert!(run(&mut prj, &read.lines).conflicts.is_empty());
        assert!(prj == off);
    }
    // Over files changed meanwhile: a page more, an item of the option gone, the option switched already.
    let mut other = on.clone();
    let id = other.new_id();
    other.pages.push(Page::new(id, "99", "", PageKind::Schematic));
    other.pages.iter_mut().for_each(|pg| pg.texts.retain(|t| t.text != "Off"));
    let last = &read.lines[2..];
    let report = run(&mut other, last);
    assert!(report.conflicts.is_empty() && report.applied == 1);
    assert!(!other.model_options.get("Off").unwrap().active && other.pages.iter().any(|pg| pg.id == id));
    assert_eq!(run(&mut other, last).already, 1);
    // Without the option: a conflict that names it, and no op.
    other.model_options.options.clear();
    settle(&mut other);
    let held = other.clone();
    let report = run(&mut other, last);
    assert_eq!(report.conflicts.iter().map(|c| (c.target.as_str(), c.ours.is_none())).collect::<Vec<_>>(), [("option:Off", true)]);
    assert!(other == held);
}

/// The second page with an area: a structure box, a region, a reference drawing and what a macro placed, all but the region
/// in the option *Off*; a text and the box of a second macro, half of it in the option, stay. Gives the id of the page.
fn with_area() -> (Project, u64) {
    let mut prj = with_pages(3);
    prj.next_id = 1000;
    let pg = &mut prj.pages[1];
    pg.structure_boxes = [(100, "Stays"), (101, "A1.P2")].map(|(id, function)| structure::StructureBox { id, structure: structure::Dt { function: function.into(), ..Default::default() }, ..Default::default() }).into();
    pg.regions.push(region::Region { id: 102, polygon: [(0.0, 0.0), (50.0, 0.0), (50.0, 50.0)].map(|(x, y)| openecraft_core::geom::p(x, y)).to_vec(), ..Default::default() });
    pg.texts = [103, 104, 105].map(|id| TextItem { id, text: format!("Text {id}"), ..Default::default() }).into();
    *pg.graphics_mut().ref_drawings_mut() = [106, 107].map(|id| RefDrawing { id, name: format!("Plan {id}"), ..Default::default() }).into();
    // The first macro placed the text 104, the region and an object deleted since, the second one 103 and 105.
    pg.macro_boxes = [(108, vec![104, 102, 999]), (109, vec![103, 105])].map(|(id, items)| macro_box::MacroBox { id, name: format!("Macro {id}"), items, ..Default::default() }).into();
    prj.normalize();
    define(&mut prj, "Off", "", "").unwrap();
    // As a selection of the area with all it holds: the region is left out, the box of a macro is no object to select.
    assert_eq!(assign(&mut prj, "Off", &[101, 102, 104, 105, 106]).unwrap(), 4);
    prj.normalize();
    let id = prj.pages[1].id;
    (prj, id)
}

#[test]
fn an_area_switched_off_with_all_it_holds_is_gone_except_for_its_regions() {
    use openecraft_core::changes::{ChangeSet, Input, Objects};
    use openecraft_core::engine::{diff, Op};
    let (on, id) = with_area();
    let mut off = on.clone();
    assert_eq!(set_active(&mut off, "Off", false).unwrap(), 4);
    let ids = |v: &[u64]| v.to_vec();
    let pg = page_of(&off, id);
    assert_eq!(pg.structure_boxes.iter().map(|x| x.id).collect::<Vec<_>>(), ids(&[100]));
    assert_eq!(pg.regions.len(), 1);
    assert_eq!(pg.texts.iter().map(|x| x.id).collect::<Vec<_>>(), ids(&[103]));
    assert_eq!(pg.graphics().ref_drawings().iter().map(|x| x.id).collect::<Vec<_>>(), ids(&[107]));
    assert_eq!(pg.macro_boxes.iter().map(|x| x.id).collect::<Vec<_>>(), ids(&[109]), "the macro with something in effect stays");
    assert_eq!(pg.switched_off_items().iter().map(|s| (s.item.kind(), s.item.id())).collect::<Vec<_>>(), [("text", 104), ("text", 105), ("structure_box", 101), ("macro_box", 108), ("ref_drawing", 106)]);
    assert!([101, 104, 106, 108].iter().all(|x| off.switched_off_by(*x).is_some_and(|o| o.name == "Off")));
    // Beside the page and to search in, they are on it.
    assert_eq!((pg.switched_off_alone().structure_boxes.len(), pg.switched_off_alone().macro_boxes.len(), pg.switched_off_alone().graphics().ref_drawings().len()), (1, 1, 1));
    let held = off.clone();
    assert_eq!(settle(&mut off), 0);
    assert!(off == held, "a second run changes nothing");
    off.normalize();
    assert!(Project::from_json(&off.to_json()).unwrap() == off);
    let mut back = off.clone();
    assert_eq!(set_active(&mut back, "Off", true).unwrap(), 4);
    back.normalize();
    assert!(back == on);
    // The op names what the edit changed, and is undone exactly.
    let mut prj = on.clone();
    for active in [false, true] {
        let before = prj.clone();
        let ops = [Op::Typed(switch(active))];
        prj.apply_step(&ops).unwrap();
        assert_eq!(ChangeSet::of_ops_in(&ops, &prj).0, [Input::Page(id), Input::Area("model_options")].into());
        let as_edit: Vec<Op> = diff(&before, &prj).into_iter().map(Op::Typed).collect();
        assert_eq!(Objects::of_ops_in(&ops, &prj), Objects::of_ops_in(&as_edit, &prj), "active {active}");
        let mut undone = prj.clone();
        undone.apply_step(&[ops[0].inverse()]).unwrap();
        assert!(undone == before);
    }
    // Taken out of the option, all is in effect again.
    assert_eq!(unassign(&mut off, &[101, 104, 105, 106]), 4);
    assert!(page_of(&off, id).switched_off_items().is_empty() && page_of(&off, id).macro_boxes.len() == 2);
}

#[test]
fn a_copied_page_takes_a_switched_off_macro_box_along_with_what_the_macro_placed() {
    let (mut prj, id) = with_area();
    set_active(&mut prj, "Off", false).unwrap();
    let at = prj.pages.iter().position(|pg| pg.id == id).unwrap();
    let copy = openecraft_core::transfer::duplicate_pages(&mut prj, &[at], None).unwrap().pages[0];
    let kinds = |pg: &Page| pg.switched_off_items().iter().map(|s| s.item.kind()).collect::<Vec<_>>();
    assert_eq!(kinds(page_of(&prj, copy)), kinds(page_of(&prj, id)));
    assert_eq!(page_of(&prj, copy).macro_boxes.len(), 1);
    set_active(&mut prj, "Off", true).unwrap();
    let pg = page_of(&prj, copy);
    let (texts, boxes): (BTreeSet<u64>, Vec<u64>) = (pg.texts.iter().map(|t| t.id).collect(), pg.macro_boxes.iter().map(|b| b.id).collect());
    assert_eq!((texts.len(), pg.structure_boxes.len(), pg.graphics().ref_drawings().len(), boxes.len()), (3, 2, 2, 2));
    assert!(pg.macro_boxes.iter().all(|b| b.items.iter().any(|i| texts.contains(i))), "each box names the copies");
    assert!(!page_of(&prj, id).macro_boxes.iter().any(|b| boxes.contains(&b.id)));
}

#[test]
fn the_macro_box_of_a_copied_page_knows_its_own_children() {
    use openecraft_core::model::macro_class::{Child, ChildKind};
    let (mut prj, id) = with_area();
    let at = prj.pages.iter().position(|pg| pg.id == id).unwrap();
    let text = prj.pages[at].texts[0].id;
    let child = |item| Child { kind: ChildKind::Text, item };
    prj.pages[at].macro_boxes[0].children = [("note".to_string(), child(text)), ("gone".to_string(), child(999_999))].into();
    let copy = openecraft_core::transfer::duplicate_pages(&mut prj, &[at], None).unwrap().pages[0];
    let pg = page_of(&prj, copy);
    assert_eq!(pg.macro_boxes[0].children, [("note".to_string(), child(pg.texts[0].id))].into());
}

#[test]
fn the_identifiers_of_a_switched_off_structure_box_follow_the_structure() {
    let (mut prj, id) = with_area();
    set_active(&mut prj, "Off", false).unwrap();
    prj.normalize();
    let level = |prj: &Project, text: &str| prj.structures.segments.iter().any(|s| s.identifier == text);
    assert!(level(&prj, "A1.P2"), "its row stays while it is switched off");
    // The file names the row, and reading gives the text back.
    assert!(Project::from_json(&prj.to_json()).unwrap() == prj);
    let row = prj.structures.segments.iter().find(|s| s.identifier == "A1").unwrap().id;
    let mut lost = prj.clone();
    prj.rename_level(row, "A1", "B1").unwrap();
    set_active(&mut prj, "Off", true).unwrap();
    assert_eq!(page_of(&prj, id).structure_boxes[1].structure.function, "B1.P2");
    // Also one that is kept without a page.
    let page = lost.pages.iter().position(|pg| pg.id == id).unwrap();
    let item = lost.pages[page].switched_off_items().iter().find(|s| s.item.id() == 101).unwrap().item.clone();
    lost.pages.remove(page);
    lost.model_options.hold(vec![Parked { page: id, index: 0, item, order: Vec::new() }]);
    lost.normalize();
    assert!(level(&lost, "A1.P2") && Project::from_json(&lost.to_json()).unwrap() == lost);
    let row = lost.structures.segments.iter().find(|s| s.identifier == "A1").unwrap().id;
    lost.rename_level(row, "A1", "B1").unwrap();
    let first = lost.pages[0].id;
    assert_eq!(restore_lost(&mut lost, first, &[101]).unwrap(), 1);
    set_active(&mut lost, "Off", true).unwrap();
    assert_eq!(lost.pages[0].structure_boxes[0].structure.function, "B1.P2");
}

#[test]
fn a_lost_macro_box_comes_back_with_what_the_macro_placed_and_is_not_counted() {
    let (mut prj, id) = with_area();
    set_active(&mut prj, "Off", false).unwrap();
    let page = prj.pages.iter().position(|pg| pg.id == id).unwrap();
    let held = prj.pages[page].switched_off_items().iter().filter(|s| [104, 108].contains(&s.item.id()));
    let lost: Vec<Parked> = held.map(|s| Parked { page: id, index: s.index, item: s.item.clone(), order: Vec::new() }).collect();
    assert_eq!(lost.len(), 2);
    prj.pages.remove(page);
    prj.model_options.hold(lost);
    let first = prj.pages[0].id;
    assert_eq!(restore_lost(&mut prj, first, &[104]).unwrap(), 1);
    assert_eq!(prj.pages[0].switched_off_items().iter().map(|s| s.item.id()).collect::<Vec<_>>(), [104, 108]);
    assert_eq!(prj.lost_content().count(), 0);
}

/// The options 230 V, 400 V and 690 V of the group Voltage, each with a page of its own; 230 V is active.
fn voltages() -> Project {
    let mut prj = with_pages(4);
    for (i, name) in ["230 V", "400 V", "690 V"].into_iter().enumerate() {
        define(&mut prj, name, "", "").unwrap();
        set_group(&mut prj, name, " Voltage ").unwrap();
        let page = prj.pages.iter().find(|p| p.name == (i + 2).to_string()).unwrap().id;
        assign(&mut prj, name, &[page]).unwrap();
        set_active(&mut prj, name, i == 0).unwrap();
    }
    prj
}

#[test]
fn a_group_names_the_other_active_options_and_reports_several() {
    let mut prj = voltages();
    assert_eq!(rivals(&prj, "400 V"), ["230 V"]);
    assert!(rivals(&prj, "230 V").is_empty());
    assert!(crowded_groups(&prj).is_empty());
    set_active(&mut prj, "690 V", true).unwrap();
    assert_eq!(crowded_groups(&prj), [("Voltage", vec!["230 V", "690 V"])]);
    let told = openecraft_core::verify::verify_data(&prj);
    assert!(told.findings.iter().any(|f| f.message.contains("Voltage") && f.message.contains("230 V, 690 V")));
    // Options without a group never exclude each other.
    for name in ["230 V", "690 V"] {
        set_group(&mut prj, name, "").unwrap();
    }
    assert!(crowded_groups(&prj).is_empty() && rivals(&prj, "230 V").is_empty());
    // The group is kept in the file, and an option without one names none.
    let json = serde_json::to_string(&prj.model_options).unwrap();
    assert_eq!(json.matches("\"group\"").count(), 1);
    assert_eq!(serde_json::from_str::<ModelOptions>(&json).unwrap().get("400 V").unwrap().group, "Voltage");
}

#[test]
fn a_condition_that_holds_switches_the_others_of_its_group_off() {
    let mut prj = voltages();
    prj.configuration.options.push(ConfigOption { name: "U".into(), choices: vec!["400".into(), "690".into()], value: "400".into() });
    define(&mut prj, "400 V", "", "U=400").unwrap();
    // 230 V has no condition and gives way.
    assert_eq!(by_conditions(&prj).unwrap(), [("400 V".to_string(), true), ("230 V".to_string(), false)]);
    define(&mut prj, "690 V", "", "U=400").unwrap();
    assert!(by_conditions(&prj).unwrap_err().contains("Voltage"));
    // None that holds leaves the one switched by hand.
    define(&mut prj, "400 V", "", "U=690").unwrap();
    define(&mut prj, "690 V", "", "U=690").unwrap();
    prj.configuration.options[0].value = "400".into();
    assert!(by_conditions(&prj).unwrap().is_empty());
}

#[test]
fn an_option_is_removed_with_its_content_only_while_it_is_off() {
    let (mut prj, id) = with_area();
    assert!(remove_with_content(&mut prj, "Off").unwrap_err().contains("Off"));
    set_active(&mut prj, "Off", false).unwrap();
    let off = prj.clone();
    assert_eq!(remove_with_content(&mut prj, "Off").unwrap(), 4);
    let pg = page_of(&prj, id);
    assert!(pg.switched_off_items().is_empty() && prj.model_options.is_empty());
    assert_eq!((pg.structure_boxes.len(), pg.regions.len(), pg.texts.len(), pg.graphics().ref_drawings().len()), (1, 1, 1, 1));
    // The first macro still has its region on the page, so its box stays with what is left of it.
    assert_eq!(pg.macro_boxes.iter().map(|b| (b.id, b.items.contains(&104))).collect::<Vec<_>>(), [(108, false), (109, false)]);
    // A released page keeps it all.
    let mut released = off;
    released.pages.iter_mut().find(|pg| pg.id == id).unwrap().locked = true;
    let before = released.clone();
    assert!(remove_with_content(&mut released, "Off").is_err());
    assert!(released == before);
    assert!(remove_with_content(&mut released, "None").is_err());
}

#[test]
fn a_page_deleted_with_its_option_takes_what_other_options_hold_on_it() {
    let (mut prj, id) = with_area();
    define(&mut prj, "Page", "", "").unwrap();
    assign(&mut prj, "Page", &[id]).unwrap();
    for name in ["Off", "Page"] {
        set_active(&mut prj, name, false).unwrap();
    }
    let others: Vec<u64> = prj.pages.iter().map(|pg| pg.id).collect();
    assert_eq!(remove_with_content(&mut prj, "Page").unwrap(), 1);
    assert_eq!(prj.pages.iter().map(|pg| pg.id).collect::<Vec<_>>(), others);
    assert_eq!(prj.whole_pages().count(), others.len());
    assert!(prj.model_options.get("Off").unwrap().members.is_empty());
    set_active(&mut prj, "Off", true).unwrap();
    assert_eq!((prj.pages.len(), prj.lost_content().count()), (others.len(), 0));
    // Lost content of the option goes too, that of others stays.
    let (mut prj, id) = with_area();
    set_active(&mut prj, "Off", false).unwrap();
    let page = prj.pages.iter().position(|pg| pg.id == id).unwrap();
    let lost: Vec<Parked> = prj.pages[page].switched_off_items().iter().map(|s| Parked { page: id, index: s.index, item: s.item.clone(), order: Vec::new() }).collect();
    prj.pages.remove(page);
    prj.model_options.hold(lost);
    prj.model_options.hold(vec![Parked { page: id, index: 0, item: Item::Text(TextItem { id: 900, ..Default::default() }), order: Vec::new() }]);
    remove_with_content(&mut prj, "Off").unwrap();
    assert_eq!(prj.lost_content().map(|(item, _)| item.id()).collect::<Vec<_>>(), [900]);
}

#[test]
fn the_content_of_an_option_on_a_released_switched_off_page_is_not_deleted() {
    use openecraft_core::error_kind::{kind_of, ErrorKind};
    let (mut prj, id) = with_area();
    define(&mut prj, "Page", "", "").unwrap();
    assign(&mut prj, "Page", &[id]).unwrap();
    for name in ["Off", "Page"] {
        set_active(&mut prj, name, false).unwrap();
    }
    prj.whole_pages_mut().filter(|pg| pg.id == id).for_each(|pg| pg.locked = true);
    let before = prj.clone();
    for name in ["Off", "Page"] {
        let refused = remove_with_content(&mut prj, name).unwrap_err();
        assert!(refused.contains("released") && kind_of(&refused) == ErrorKind::Locked, "{name}: {refused}");
        assert!(prj == before, "{name}");
    }
}

#[test]
fn a_section_holds_a_part_of_an_option_and_follows_its_objects() {
    let (mut prj, id) = with_area();
    let sections = |prj: &Project| prj.model_options.get("Off").map(|o| o.sections.iter().map(|(n, ids)| (n.clone(), ids.iter().copied().collect::<Vec<_>>())).collect::<Vec<_>>()).unwrap();
    let is = |found: &[(&str, &[u64])]| found.iter().map(|(n, ids)| (n.to_string(), ids.to_vec())).collect::<Vec<_>>();
    // A region is no member, so it is in no section either.
    assert_eq!(assign_to_section(&mut prj, "Off", " Left ", &[101, 102, 104]).unwrap(), 2);
    assign_to_section(&mut prj, "Off", "Right", &[104, 105]).unwrap();
    assert_eq!(sections(&prj), is(&[("Left", &[101]), ("Right", &[104, 105])]));
    assert_eq!(prj.model_options.get("Off").unwrap().section_of(105), Some("Right"));
    // Assigned again without a section they stay in theirs; the file keeps them.
    assign(&mut prj, "Off", &[101, 104]).unwrap();
    assert_eq!(sections(&prj), is(&[("Left", &[101]), ("Right", &[104, 105])]));
    assert!(Project::from_json(&prj.to_json()).unwrap() == prj);
    // Switched as a whole with the option.
    let on = prj.clone();
    set_active(&mut prj, "Off", false).unwrap();
    assert!([101, 104, 105].iter().all(|x| page_of(&prj, id).switched_off_items().iter().any(|s| s.item.id() == *x)));
    set_active(&mut prj, "Off", true).unwrap();
    assert!(sections(&prj) == sections(&on));
    // Another name, that of another section, none.
    set_section(&mut prj, "Off", "Left", Some("West")).unwrap();
    assert_eq!(sections(&prj), is(&[("Right", &[104, 105]), ("West", &[101])]));
    set_section(&mut prj, "Off", "West", Some("Right")).unwrap();
    assert_eq!(sections(&prj), is(&[("Right", &[101, 104, 105])]));
    assert!(set_section(&mut prj, "Off", "West", None).unwrap_err().contains("West"));
    // What leaves the option leaves its section, the last one takes it along.
    unassign(&mut prj, &[105]);
    define(&mut prj, "Other", "", "").unwrap();
    assign(&mut prj, "Other", &[104]).unwrap();
    assert_eq!(sections(&prj), is(&[("Right", &[101])]));
    unassign(&mut prj, &[101]);
    assert!(sections(&prj).is_empty());
    set_section(&mut on.clone(), "Off", "Right", None).unwrap();
}

#[test]
fn members_taken_over_under_new_ids_keep_their_section() {
    let (mut prj, _) = with_area();
    assign_to_section(&mut prj, "Off", "Left", &[101, 104]).unwrap();
    let from = prj.model_options.get("Off").unwrap().clone();
    let mut to = ModelOption::default();
    to.take_members(&from, |id| [101, 105].contains(&id).then_some(id + 1000));
    assert_eq!(to.members.iter().copied().collect::<Vec<_>>(), [1101, 1105]);
    assert_eq!(to.sections, [("Left".to_string(), BTreeSet::from([1101]))].into());
}

#[test]
fn a_section_without_a_name_is_refused_and_blanks_around_names_do_not_count() {
    let (mut prj, _) = with_area();
    assign_to_section(&mut prj, "Off", "Left", &[101]).unwrap();
    for empty in ["", "  "] {
        let before = prj.clone();
        assert!(set_section(&mut prj, "Off", "Left", Some(empty)).is_err());
        assert!(prj == before);
    }
    set_section(&mut prj, "Off", " Left ", Some(" Left")).unwrap();
    assert_eq!(prj.model_options.get("Off").unwrap().section_of(101), Some("Left"));
    set_section(&mut prj, "Off", "Left", None).unwrap();
    let o = prj.model_options.get("Off").unwrap();
    assert!(o.sections.is_empty() && o.members.contains(&101));
}

#[test]
fn copies_and_subprojects_keep_the_sections() {
    use openecraft_core::subproject::{extract, insert};
    let (mut prj, id) = with_area();
    assign_to_section(&mut prj, "Off", "Left", &[104]).unwrap();
    let at = prj.pages.iter().position(|pg| pg.id == id).unwrap();
    let mut twice = prj.clone();
    openecraft_core::transfer::duplicate_pages(&mut twice, &[at], None).unwrap();
    let held = &twice.model_options.get("Off").unwrap().sections["Left"];
    assert!(held.len() == 2 && held.contains(&104));
    let mut to = Project::new_default();
    openecraft_core::transfer::copy_pages_between(&prj, &[id], &mut to, 1, Default::default()).unwrap();
    assert_eq!(to.model_options.get("Off").unwrap().sections["Left"].len(), 1);
    // The section of the subproject is taken, its name too.
    let mut sub = extract(&mut prj, "Part", "", &[id], "2026-12-22").unwrap();
    assert_eq!(sub.model_options.get("Off").unwrap().section_of(104), Some("Left"));
    set_section(&mut sub, "Off", "Left", Some("West")).unwrap();
    insert(&mut prj, &sub, "2026-12-23").unwrap();
    let o = prj.model_options.get("Off").unwrap();
    assert!(o.sections.len() == 1 && o.sections["West"].len() == 1);
}

#[test]
fn deleting_an_option_with_a_page_takes_what_others_hold_there_out_of_their_sections() {
    let (mut prj, id) = with_area();
    assign_to_section(&mut prj, "Off", "Left", &[101]).unwrap();
    define(&mut prj, "Page", "", "").unwrap();
    assign(&mut prj, "Page", &[id]).unwrap();
    set_active(&mut prj, "Page", false).unwrap();
    remove_with_content(&mut prj, "Page").unwrap();
    let o = prj.model_options.get("Off").unwrap();
    assert!(o.members.is_empty() && o.sections.is_empty());
}
