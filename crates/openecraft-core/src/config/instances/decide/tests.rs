use super::super::tests::{given, library, paths, set};
use super::*;
use crate::geom::p;
use crate::macro_class::instances::{create, pin, set_values, Given};
use crate::macros::MacroLibrary;
use crate::line;
use std::collections::HashMap;
use crate::model::{ConnDef, SymbolInst, TextItem, Wire};
use crate::properties::{self, Object as Of};
use serde_json::{from_value, json};

type Change = fn(&mut Project, usize);

/// The station whose feeder is a contactor and a motor with a part, a line between them, a terminal and a frame;
/// star-delta has another motor part and a second contactor, and no terminal.
fn drives() -> MacroLibrary {
    let mut lib = library();
    let pin = |sym: &str, n: usize, at| Project::default().symbol(sym).unwrap().pin_world(n, at, 0, false);
    let (top, low) = (p(40.0, 20.0), p(40.0, 120.0));
    let drawn = |motor: &str, more: serde_json::Value| {
        let mut symbols = vec![json!({"id": 1, "sym": "lamp", "tag": "-M1", "pos": low, "pins": ["1", "2"]}), json!({"id": 5, "sym": "fuse", "tag": "-K1", "pos": top, "pins": ["1", "2"]})];
        symbols.push(more);
        json!({
            "symbols": symbols,
            "wires": [{"id": 2, "a": pin("fuse", 1, top), "b": pin("lamp", 0, low)}],
            "texts": [{"id": 3, "text": "{number}", "size": 2.5}],
            "shapes": [{"id": 4, "a": p(0.0, 0.0), "b": p(250.0, 200.0)}],
            "devices": {"-M1": {"parts": [{"number": motor}], "description": "Motor"}}
        })
    };
    let feeder = &mut lib.macros[2];
    feeder.clip = from_value(drawn("M4", json!({"id": 6, "sym": "term", "tag": "-X1", "label": "1", "pos": p(120.0, 40.0)}))).unwrap();
    feeder.variants[0].clip = from_value(drawn("M7", json!({"id": 7, "sym": "fuse", "tag": "-K2", "pos": p(200.0, 20.0), "pins": ["1", "2"]}))).unwrap();
    lib
}

/// A page drawn by hand and the station North from `lib` with the values `values`, generated.
fn north_of(lib: &MacroLibrary, values: &[(&str, &str)]) -> (Project, u64) {
    let mut prj = Project::new_default();
    prj.pages[0].texts.push(TextItem { id: 900_001, text: "Mine".into(), size: 2.5, ..Default::default() });
    let id = create(&mut prj, lib, "North", "Pump station").unwrap();
    set_values(&mut prj, id, &given(values), &given(&[("function", "PU1")])).unwrap();
    assert!(generate(&mut prj, id).unwrap().errors.is_empty());
    (prj, id)
}

fn north() -> (Project, u64) {
    north_of(&drives(), &[])
}

fn index(prj: &Project, id: u64, path: &str) -> usize {
    prj.pages.iter().position(|p| p.component_of(id) == Some(path)).unwrap()
}

fn page_of(prj: &Project, at: usize) -> BTreeSet<Object> {
    [Object { page: prj.pages[at].id, child: None }].into()
}

fn child(prj: &Project, at: usize, key: &str) -> BTreeSet<Object> {
    [Object { page: prj.pages[at].id, child: Some(key.into()) }].into()
}

/// The run with `replace`, which is what the plan says.
#[track_caller]
fn run(prj: &mut Project, id: u64, replace: &BTreeSet<Object>) -> Run {
    let before = prj.clone();
    let planned = plan(prj, id, &BTreeSet::new(), replace).unwrap();
    assert!(*prj == before && prj.next_id == before.next_id);
    let run = generate_replacing(prj, id, &BTreeSet::new(), replace).unwrap();
    assert_eq!(planned, run);
    run
}

/// What is on the generated page `at`, whatever the ids: its items, tags and the data of its devices.
fn seen(prj: &Project, at: usize) -> Vec<String> {
    let page = &prj.pages[at];
    let texts = |id: u64, map: &BTreeMap<String, String>| {
        let mut all: BTreeMap<String, String> = map.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.clone(), v.clone())).collect();
        all.extend(properties::row_texts(prj, id).into_iter().filter(|(_, v)| !v.is_empty()));
        all
    };
    let mut out: Vec<String> = page.symbols.iter().map(|s| format!("{} {:?} {} {} {} {} {:?} {} {:?}", s.sym, s.pos.key(), s.rot, s.mirror, s.tag, s.label, s.pins, s.function_text, texts(s.id, &s.values.to_map()))).collect();
    let cores: HashMap<u64, String> = prj.cables.iter().flat_map(|c| line::cores_of(prj, &c.tag)).map(|(_, id, core)| (id, core)).collect();
    out.extend(page.wires.iter().map(|w| format!("{:?} {:?} {} {}", w.a.key(), w.b.key(), w.cable, cores.get(&w.id).unwrap_or(&w.core))));
    out.extend(page.texts.iter().map(|t| format!("{:?}", TextItem { id: 0, ..t.clone() })));
    out.extend(page.graphics().shapes().iter().map(|s| format!("{:?} {:?} {:?}", s.a.key(), s.b.key(), s.pts)));
    out.extend(page.conn_defs.iter().filter(|c| c.fixed || !c.color.is_empty()).map(|c| format!("{} {}", c.number, c.color)));
    let tags: BTreeSet<&String> = page.symbols.iter().map(|s| &s.tag).collect();
    out.extend(tags.into_iter().map(|t| format!("{t}: {:?}", prj.devices.get(t).map(|d| (d.parts.iter().map(|p| p.number.clone()).collect::<Vec<_>>(), d.description.clone())))));
    out.push(page.description.clone());
    out.sort();
    out
}

#[track_caller]
fn unchanged(prj: &Project, at: usize) {
    // As a run reads the project.
    let mut prj = prj.clone();
    line::show_cores(&mut prj);
    let (prj, page) = (&prj, &prj.pages[at]);
    assert!(by_hand::edits(prj, page).is_empty() && !by_hand::is_changed(prj, page), "{:?}", by_hand::edits(prj, page));
    assert!(by_hand::rows(prj, page).iter().all(|r| !r.by_hand), "{:?}", by_hand::rows(prj, page));
}

/// Changes of one symbol, one text or the description by hand, with its key.
const EDITS: [(&str, Change); 14] = [
    ("text_3", |prj, at| prj.pages[at].texts[0].text = "By hand".into()),
    ("text_3", |prj, at| (prj.pages[at].texts[0].pos, prj.pages[at].texts[0].size) = (p(70.0, 5.0), 9.0)),
    ("text_3", |prj, at| prj.pages[at].texts.clear()),
    ("", |prj, at| prj.pages[at].description = "Mine".into()),
    ("k1", |prj, at| prj.pages[at].symbols[1].pos.x += 5.0),
    ("k1", |prj, at| prj.pages[at].symbols[1].sym = "lamp".into()),
    ("k1", |prj, at| prj.pages[at].symbols[1].tag_offset = Some(p(3.0, 4.0))),
    ("k1", |prj, at| drop(prj.pages[at].symbols.remove(1))),
    // The motor has a part, which stays in the project without it.
    ("m1", |prj, at| drop(prj.pages[at].symbols.remove(0))),
    ("x1", |prj, at| drop(prj.pages[at].symbols.remove(2))),
    ("x1", |prj, at| prj.pages[at].symbols[2].label = "PE".into()),
    ("m1", |prj, at| prj.pages[at].symbols[0].pins[0] = "U".into()),
    ("m1", |prj, at| prj.pages[at].symbols[0].function_text = "Mine".into()),
    // A field the macro leaves blank.
    ("m1", |prj, at| {
        let id = prj.pages[at].symbols[0].id;
        properties::put(prj, &Of::Function(id), "function.text", "Mine");
    }),
];

/// Changes that keep the page as a whole.
const OF_PAGE: [Change; 8] = [
    |prj, at| prj.pages[at].wires.clear(),
    |prj, at| prj.pages[at].wires[0].b.x += 5.0,
    |prj, at| prj.pages[at].graphics_mut().shapes_mut().clear(),
    |prj, at| prj.pages[at].graphics_mut().shapes_mut()[0].b.x += 7.0,
    |prj, at| {
        let id = prj.pages[at].symbols[0].id;
        prj.put_function_value(id, "function.cable", "-W77");
    },
    |prj, at| {
        prj.pages[at].texts[0].text = "By hand".into();
        prj.pages[at].symbols.remove(1);
        prj.pages[at].wires.clear();
    },
    |prj, at| typed(prj, at, |c| (c.number, c.fixed) = ("77".into(), true)),
    |prj, at| typed(prj, at, |c| c.color = "RD".into()),
];

fn typed(prj: &mut Project, at: usize, set: fn(&mut ConnDef)) {
    let line = prj.pages[at].wires[0].clone();
    let mut c = ConnDef { id: prj.new_id(), pos: line.at_share(0.5), line: line.id, t: 0.5, hidden: true, ..Default::default() };
    set(&mut c);
    prj.pages[at].conn_defs.push(c);
}

/// Each change is taken back by naming it, alone or with another value, before or after a run listed it: the page is as if
/// nobody had touched it, and nothing is listed again.
#[test]
fn what_is_named_gets_the_generated_state() {
    let (base, id) = north();
    let (at, other) = (index(&base, id, "pump[1]"), index(&base, id, "pump[2]"));
    let changes = EDITS.into_iter().map(|(key, change)| (Some(key), change)).chain(EDITS.into_iter().map(|(_, change)| (None, change))).chain(OF_PAGE.into_iter().map(|change| (None, change)));
    for (n, (key, change)) in changes.enumerate() {
        // The values when it was changed, when it is replaced, and whether a run went before.
        for (powers, listed) in [(["4", "4"], false), (["4", "7.5"], false), (["4", "4"], true)] {
            let (mut control, mut prj) = (base.clone(), base.clone());
            change(&mut prj, at);
            prj.sync_device_ids();
            if listed {
                for power in ["7.5", powers[0]] {
                    set(&mut prj, id, &[("power", power)]);
                    generate(&mut prj, id).unwrap();
                }
            }
            for prj in [&mut control, &mut prj] {
                set(prj, id, &[("power", powers[1])]);
            }
            generate(&mut control, id).unwrap();
            let what = format!("{n} {key:?} {powers:?} {listed}");
            let names = key.map_or_else(|| page_of(&prj, at), |key| child(&prj, at, key));
            let second = prj.pages[other].clone();
            let ids: BTreeMap<String, u64> = prj.pages[at].symbols.iter().map(|s| (s.tag.clone(), s.id)).collect();
            let run = run(&mut prj, id, &names);
            assert_eq!((run.conflicts.len(), run.edits.len(), run.errors.len(), run.kept_devices.len()), (0, 0, 0, 0), "{what}: {run:?}");
            assert!(!run.replaced.is_empty() && run.replaced.iter().all(|r| r.made.path == "pump[1]"), "{what}: {run:?}");
            assert!(paths(&run.changed).contains(&"pump[1]"), "{what}");
            assert_eq!(seen(&prj, at), seen(&control, at), "{what}");
            assert!(prj.pages[at].symbols.iter().all(|s| ids.get(&s.tag).is_none_or(|id| *id == s.id)), "{what}: what was there keeps its id");
            unchanged(&prj, at);
            if powers[0] == powers[1] {
                assert!(prj.pages[other] == second, "{what}: the other page is not touched");
            }
            assert_eq!(prj.pages[at].id, base.pages[at].id);
            // Nothing is left to say, also from a file and after another value.
            let mut prj = Project::from_json(&prj.to_json()).unwrap();
            assert_eq!(generate(&mut prj, id).unwrap(), Run::default(), "{what}");
            set(&mut prj, id, &[("power", "9")]);
            let next = generate(&mut prj, id).unwrap();
            assert_eq!((next.conflicts.len(), next.edits.len()), (0, 0), "{what}: {next:?}");
        }
    }
}

#[test]
fn only_what_is_named_is_replaced_and_its_former_value_is_told() {
    let (mut prj, id) = north();
    let at = index(&prj, id, "pump[1]");
    prj.pages[at].texts[0].text = "By hand".into();
    prj.pages[at].symbols[1].function_text = "Mine".into();
    let own = TextItem { id: prj.new_id(), text: "Note".into(), size: 2.5, pos: p(300.0, 200.0), ..Default::default() };
    prj.pages[at].texts.push(own.clone());
    // On a page that fits the other change is not listed, as without `replace`, and is known afterwards.
    let mut fits = prj.clone();
    let text = child(&prj, at, "text_3");
    let done = run(&mut fits, id, &text);
    assert_eq!((paths(&done.changed), done.edits.len(), done.replaced.len()), (vec!["pump[1]"], 0, 1), "{done:?}");
    let told = &done.replaced[0];
    assert_eq!((&told.lost, told.name.as_str(), told.was.get("text").map(String::as_str)), (&Lost::Child("text_3".into(), Some(prj.pages[at].texts[0].id)), "By hand", Some("By hand")));
    assert_eq!(by_hand::edits(&fits, &fits.pages[at]).children, ["k1".to_string()].into());
    assert_eq!(generate(&mut fits, id).unwrap(), Run::default());
    // Set back by hand it is as generated.
    fits.pages[at].symbols[1].function_text.clear();
    assert!(by_hand::edits(&fits, &fits.pages[at]).is_empty());
    // With another value it is listed.
    set(&mut prj, id, &[("power", "7.5")]);
    let done = run(&mut prj, id, &text);
    assert_eq!((done.edits.len(), done.edits[0].child.as_str(), done.replaced.len()), (1, "k1", 1), "{done:?}");
    assert_eq!((prj.pages[at].texts[0].text.as_str(), prj.pages[at].symbols[1].function_text.as_str()), ("1", "Mine"));
    assert!(prj.pages[at].texts.contains(&own));
    // Both, and what was drawn by hand stays.
    let page = page_of(&prj, at);
    let done = run(&mut prj, id, &page);
    assert_eq!((done.edits.len(), done.replaced.len(), prj.pages[at].symbols[1].function_text.as_str()), (0, 1, ""));
    assert!(prj.pages[at].texts.contains(&own));
    // What nobody changed needs nothing.
    assert_eq!(run(&mut prj, id, &page), Run::default());
    assert_eq!(run(&mut prj, id, &text), Run::default());
}

#[test]
fn a_newer_macro_replaces_too() {
    let (base, id) = north();
    let at = index(&base, id, "pump[1]");
    let mut lib = drives();
    lib.macros[2].clip.symbols[0].pins[1] = "9".into();
    lib.macros[2].clip.texts[0].text = "New {number}".into();
    lib.macros[2].page_description = "New".into();
    let mut control = base.clone();
    macro_boxes::update_macro(&mut control, &lib, Some("Pump feeder"));
    generate(&mut control, id).unwrap();
    for (n, (key, change)) in EDITS.into_iter().enumerate() {
        for whole in [false, true] {
            let mut prj = base.clone();
            change(&mut prj, at);
            prj.sync_device_ids();
            macro_boxes::update_macro(&mut prj, &lib, Some("Pump feeder"));
            let names = if whole { page_of(&prj, at) } else { child(&prj, at, key) };
            let run = run(&mut prj, id, &names);
            assert_eq!((run.conflicts.len(), run.edits.len()), (0, 0), "{n} {whole}: {run:?}");
            assert_eq!(seen(&prj, at), seen(&control, at), "{n} {whole}");
            unchanged(&prj, at);
        }
    }
}

/// What refuses a run is told, and the run does the rest as if nothing were named.
#[test]
fn what_cannot_be_replaced_stays_and_the_rest_goes_on() {
    let (base, id) = north();
    let at = index(&base, id, "pump[1]");
    let mut edited = base.clone();
    edited.pages[at].texts[0].text = "By hand".into();
    let text = child(&base, at, "text_3");
    for (power, names) in [("4", &text), ("7.5", &text), ("7.5", &page_of(&base, at))] {
        let mut prj = edited.clone();
        set(&mut prj, id, &[("power", power)]);
        // Held by another user.
        let mut held = prj.clone();
        let of = [prj.pages[at].id].into();
        let done = generate_replacing(&mut held, id, &of, names).unwrap();
        assert!(held.pages[at] == prj.pages[at] && done.replaced.is_empty());
        assert_eq!(done.conflicts.len() + done.edits.len(), 1, "{done:?}");
        // Released.
        prj.pages[at].locked = true;
        let done = run(&mut prj, id, names);
        assert!(prj.pages[at].texts[0].text == "By hand" && done.replaced.is_empty());
        assert_eq!(done.conflicts.len() + done.edits.len(), 1, "{done:?}");
        assert_eq!(paths(&done.changed), if power == "4" { vec![] } else { vec!["pump[2]"] });
        // Switched off by a project option.
        let mut prj = edited.clone();
        prj.model_options.options.push(crate::options::ModelOption { name: "One".into(), active: false, members: of, ..Default::default() });
        crate::options::settle(&mut prj);
        set(&mut prj, id, &[("power", power)]);
        let off = |prj: &Project| prj.whole_pages().find(|p| p.component_of(id) == Some("pump[1]")).cloned();
        let was = off(&prj);
        let done = run(&mut prj, id, names);
        assert!(off(&prj) == was && done.replaced.is_empty() && done.conflicts.len() + done.edits.len() == 1, "{done:?}");
    }
    // A component that fails.
    let mut prj = edited.clone();
    let kept = prj.component_classes.iter_mut().find(|m| m.name == "Pump station").unwrap();
    let mut m = Macro::clone(kept);
    m.components[1].count = "pumps / 0".into();
    *kept = m.into();
    let done = run(&mut prj, id, &text);
    assert_eq!((done.errors.len(), done.edits.len(), done.replaced.len()), (1, 1, 0), "{done:?}");
    assert!(prj.pages[at] == edited.pages[at]);
}

#[test]
fn a_wire_drawn_by_hand_is_not_broken() {
    let (mut prj, id) = north_of(&drives(), &[("power", "7.5")]);
    let at = index(&prj, id, "pump[1]");
    // The second contactor with a wire to a lamp of the user; direct start does not have it.
    let k2 = prj.pages[at].symbols.iter().find(|s| s.tag.ends_with("-K2")).unwrap().clone();
    let from = prj.symbol("fuse").unwrap().pin_world(1, k2.pos, k2.rot, k2.mirror);
    let lamp = SymbolInst { id: prj.new_id(), sym: "lamp".into(), tag: "-P9".into(), pos: from + p(0.0, 60.0), pins: vec!["1".into(), "2".into()], ..Default::default() };
    let own = Wire { id: prj.new_id(), a: from, b: prj.symbol("lamp").unwrap().pin_world(0, lamp.pos, 0, false), ..Default::default() };
    prj.pages[at].symbols.push(lamp);
    prj.pages[at].wires.push(own.clone());
    prj.pages[at].texts[0].text = "By hand".into();
    prj.sync_device_ids();
    // The page can have the state of now, with the wire.
    let mut now = prj.clone();
    assert_eq!(run(&mut now, id, &page_of(&prj, at)).replaced.len(), 1);
    assert!(now.pages[at].wires.contains(&own) && now.pages[at].texts[0].text == "1");
    set(&mut prj, id, &[("power", "4")]);
    let was = prj.pages[at].clone();
    for names in [page_of(&prj, at), child(&prj, at, "text_3")] {
        let mut prj = prj.clone();
        let done = run(&mut prj, id, &names);
        assert!(prj.pages[at] == was && done.replaced.is_empty());
        assert_eq!((done.conflicts.len(), paths(&done.changed)), (1, vec!["pump[2]"]), "{done:?}");
        assert!(done.conflicts[0].1.contains(&format!("{}:2", k2.tag)), "{done:?}");
    }
    // A symbol that was moved goes back with the wire.
    let (mut prj, id) = north();
    let at = index(&prj, id, "pump[1]");
    let place = prj.pages[at].symbols[1].pos;
    prj.pages[at].symbols[1].pos.x += 30.0;
    let k1 = prj.pages[at].symbols[1].clone();
    let end = |prj: &Project, pos| prj.symbol("fuse").unwrap().pin_world(0, pos, k1.rot, k1.mirror);
    let own = Wire { id: prj.new_id(), a: end(&prj, k1.pos), b: end(&prj, k1.pos) - p(0.0, 15.0), ..Default::default() };
    prj.pages[at].wires.push(own.clone());
    let names = child(&prj, at, "k1");
    run(&mut prj, id, &names);
    assert_eq!(prj.pages[at].symbols[1].pos, place);
    let wire = prj.pages[at].wires.iter().find(|w| w.id == own.id).unwrap();
    assert!(wire.a.same(end(&prj, place)), "still connected");
}

#[test]
fn a_page_whose_component_is_gone_goes_only_when_all_that_is_on_it_is_named() {
    let (mut prj, id) = north();
    let at = index(&prj, id, "pump[2]");
    prj.pages[at].texts[0].text = "By hand".into();
    prj.pages[at].symbols[0].pins[0] = "U".into();
    set(&mut prj, id, &[("pumps", "1")]);
    let text = child(&prj, at, "text_3");
    let both: BTreeSet<Object> = text.iter().cloned().chain(child(&prj, at, "m1")).collect();
    let mut one = prj.clone();
    let done = run(&mut one, id, &text);
    assert_eq!((done.conflicts.len(), done.deleted.len(), done.replaced.len()), (1, 0, 0));
    assert!(one == prj);
    let mut all = prj.clone();
    let done = run(&mut all, id, &both);
    assert_eq!((done.conflicts.len(), paths(&done.deleted), done.replaced.len()), (0, vec!["pump[2]"], 2), "{done:?}");
    // A comment, a reference drawing and something that was taken out would go unnamed: the page stays.
    let mut more = [prj.clone(), prj.clone(), prj.clone()];
    more[0].review.comments.push(crate::model::review::Comment { id: 900_020, page: prj.pages[at].id, text: "Why?".into(), ..Default::default() });
    more[1].pages[at].graphics_mut().ref_drawings_mut().push(crate::model::RefDrawing { id: 900_021, name: "Plan".into(), ..Default::default() });
    detach(&mut more[2], &text, &BTreeSet::new()).unwrap();
    for mut more in more {
        let (names, was) = (page_of(&more, at), more.clone());
        let done = run(&mut more, id, &names);
        assert_eq!((done.conflicts.len(), done.conflicts[0].1.as_str(), done.replaced.len()), (1, "The page has something that was not generated", 0));
        assert!(more == was);
    }
    // Something drawn by hand goes only with the page.
    let note = TextItem { id: prj.new_id(), text: "Note".into(), size: 2.5, ..Default::default() };
    prj.pages[at].texts.push(note.clone());
    let mut stays = prj.clone();
    assert_eq!(run(&mut stays, id, &both).conflicts[0].1, "The page has something that was not generated");
    let done = run(&mut prj, id, &page_of(&stays, at));
    assert_eq!((done.conflicts.len(), paths(&done.deleted)), (0, vec!["pump[2]"]));
    let lost: Vec<(&Lost, &str)> = done.replaced.iter().map(|r| (&r.lost, r.name.as_str())).collect();
    assert!(lost[0].0 == &Lost::Page && lost.contains(&(&Lost::Item(note.id), "Note")) && lost.len() == 4, "{lost:?}");
}

#[test]
fn data_changed_by_hand_is_written_over_only_with_the_page() {
    let (mut prj, id) = north();
    let at = index(&prj, id, "pump[1]");
    let motor = prj.pages[at].symbols[0].tag.clone();
    prj.devices.get_mut(&motor).unwrap().parts[0].number = "MINE".into();
    prj.pages[at].texts[0].text = "By hand".into();
    prj.sync_device_ids();
    // Without another value it is no matter of the page.
    let mut fits = prj.clone();
    run(&mut fits, id, &page_of(&prj, at));
    assert_eq!((fits.devices[&motor].parts[0].number.as_str(), fits.pages[at].texts[0].text.as_str()), ("MINE", "1"));
    assert!(by_hand::rows(&fits, &fits.pages[at]).iter().any(|r| r.by_hand));
    set(&mut prj, id, &[("power", "7.5")]);
    let mut text = prj.clone();
    let done = run(&mut text, id, &child(&prj, at, "text_3"));
    assert!(done.conflicts.len() == 1 && done.conflicts[0].1.contains(&motor) && done.replaced.is_empty(), "{done:?}");
    let done = run(&mut prj, id, &page_of(&text, at));
    assert_eq!((done.conflicts.len(), prj.devices[&motor].parts[0].number.as_str()), (0, "M7"));
    assert!(done.replaced.iter().any(|r| r.lost == Lost::Data && r.name == motor && r.was["parts"].contains("MINE")), "{done:?}");
    // It is what was generated now.
    unchanged(&prj, at);
    set(&mut prj, id, &[("power", "4")]);
    assert_eq!(generate(&mut prj, id).unwrap().conflicts, []);
}

#[test]
fn devices_that_were_mixed_up_are_not_guessed() {
    let (mut prj, id) = north();
    let at = index(&prj, id, "pump[1]");
    let tag = prj.pages[at].symbols[0].tag.clone();
    prj.pages[at].symbols[1].set_tag(tag.clone());
    prj.sync_device_ids();
    let was = prj.clone();
    let done = run(&mut prj, id, &page_of(&was, at));
    assert!(done.conflicts.len() == 1 && done.conflicts[0].1.contains(&tag) && done.replaced.is_empty(), "{done:?}");
    assert!(prj == was);
}

#[test]
fn only_objects_of_the_configuration_are_named() {
    let (mut prj, id) = north();
    let south = create(&mut prj, &drives(), "South", "Pump station").unwrap();
    set_values(&mut prj, south, &Given::new(), &given(&[("function", "PU2")])).unwrap();
    generate(&mut prj, south).unwrap();
    let at = index(&prj, south, "pump[1]");
    let before = prj.clone();
    let page = &before.pages[at];
    assert_eq!(object(&prj, page.id), Ok(Object { page: page.id, child: None }));
    assert_eq!(object(&prj, page.texts[0].id), Ok(Object { page: page.id, child: Some("text_3".into()) }));
    // A line has no key, the first page is drawn by hand.
    for id in [page.wires[0].id, prj.pages[0].texts[0].id, 0, 77_777] {
        assert!(object(&prj, id).is_err(), "{id}");
    }
    for names in [page_of(&prj, at), page_of(&prj, 0), child(&prj, index(&prj, id, "supply"), "m9"), [Object { page: 5, child: None }].into()] {
        assert!(generate_replacing(&mut prj, id, &BTreeSet::new(), &names).is_err(), "{names:?}");
        assert!(prj == before);
    }
    for names in [page_of(&prj, 0), child(&prj, at, "m9")] {
        assert!(detach(&mut prj, &names, &BTreeSet::new()).is_err() && prj == before);
    }
}

/// Runs the configuration there and back with other values, also through a file: the child `key` of the page is as it is,
/// and nothing is listed.
#[track_caller]
fn stays_mine(prj: &Project, id: u64, at: usize, key: &str, what: &str) {
    // A file completes the connection names.
    let mut prj = Project::from_json(&prj.to_json()).unwrap();
    let shown = |prj: &Project| {
        let b = prj.pages[at].generated_box().unwrap();
        let item = b.children.get(key).map(|c| c.item);
        let page = &prj.pages[at];
        let symbol = page.symbols.iter().find(|s| Some(s.id) == item).map(|s| format!("{} {:?} {} {:?} {}", s.sym, s.pos, s.tag, s.pins, s.function_text));
        symbol.or_else(|| page.texts.iter().find(|t| Some(t.id) == item).map(|t| format!("{t:?}"))).or_else(|| key.is_empty().then(|| page.description.clone()))
    };
    let mine = shown(&prj);
    for power in ["7.5", "4", "9", "3"] {
        set(&mut prj, id, &[("power", power)]);
        let run = generate(&mut prj, id).unwrap();
        assert_eq!((paths(&run.changed), run.conflicts.len(), run.edits.len(), run.inserted.len()), (vec!["pump[1]", "pump[2]"], 0, 0, 0), "{what} {power}: {run:?}");
        assert_eq!(shown(&prj), mine, "{what} {power}");
        let count = |name: &str| prj.pages[at].symbols.iter().filter(|s| s.tag.ends_with(name)).count();
        assert!(["-K1", "-M1", "-X1", "-K2"].into_iter().all(|name| count(name) <= 1) && prj.pages[at].texts.len() <= 1, "{what} {power}");
        assert!(prj.pages[at].generated_box().unwrap().is_detached(key), "{what} {power}");
        prj = Project::from_json(&prj.to_json()).unwrap();
        assert_eq!(generate(&mut prj, id).unwrap(), Run::default(), "{what} {power}");
    }
}

#[test]
fn what_is_taken_out_is_never_listed_or_drawn_again() {
    let (base, id) = north();
    let at = index(&base, id, "pump[1]");
    for (n, (key, change)) in EDITS.into_iter().enumerate() {
        for listed in [false, true] {
            let mut prj = base.clone();
            change(&mut prj, at);
            prj.sync_device_ids();
            if listed {
                for power in ["7.5", "4"] {
                    set(&mut prj, id, &[("power", power)]);
                    let done = generate(&mut prj, id).unwrap();
                    // Star-delta has no terminal: one that was changed keeps the page, one that was deleted is no matter.
                    assert!(done.edits.len() == 1 || (key == "x1" && done.conflicts.len() <= 1), "{n} {power}: {done:?}");
                }
            }
            let names = child(&prj, at, key);
            let page = prj.pages[at].clone();
            let out = detach(&mut prj, &names, &BTreeSet::new()).unwrap();
            assert_eq!((out.len(), out[0].0.path.as_str(), out[0].1.as_ref().unwrap().iter().next().unwrap().as_str()), (1, "pump[1]", key));
            assert_eq!((&prj.pages[at].symbols, &prj.pages[at].texts), (&page.symbols, &page.texts));
            assert!(by_hand::edits(&prj, &prj.pages[at]).is_empty(), "{n}");
            assert!(detach(&mut prj, &names, &BTreeSet::new()).is_err() && generate_replacing(&mut prj, id, &BTreeSet::new(), &names).is_err(), "it is the user's already");
            stays_mine(&prj, id, at, key, &format!("{n} {listed}"));
            stays_mine(&crate::project_copy::copy(&prj, crate::project_copy::Scope::Full), id, at, key, &format!("{n} {listed} copy"));
            // The user changes it once more, and something else, which is listed.
            if let Some(t) = prj.pages[at].texts.first_mut().filter(|_| key == "text_3") {
                t.text = "Again".into();
            }
            if key.is_empty() {
                prj.pages[at].description = "Again".into();
            }
            assert!(by_hand::edits(&prj, &prj.pages[at]).is_empty(), "{n}");
        }
    }
}

#[test]
fn what_is_taken_out_does_not_hide_other_changes_nor_go_with_the_page() {
    let (mut prj, id) = north();
    let at = index(&prj, id, "pump[1]");
    prj.pages[at].texts[0].text = "By hand".into();
    prj.pages[at].symbols[0].pins[0] = "U".into();
    let text = child(&prj, at, "text_3");
    detach(&mut prj, &text, &BTreeSet::new()).unwrap();
    assert_eq!(by_hand::edits(&prj, &prj.pages[at]).children, ["m1".to_string()].into());
    assert!(crate::config::made_by(&prj, prj.pages[at].texts[0].id).unwrap().is_none(), "the text is the user's");
    set(&mut prj, id, &[("power", "7.5")]);
    let done = generate(&mut prj, id).unwrap();
    assert_eq!(done.edits.iter().map(|e| e.child.as_str()).collect::<Vec<_>>(), ["m1"]);
    // Naming the page replaces the rest.
    let names = page_of(&prj, at);
    let done = run(&mut prj, id, &names);
    assert_eq!((done.replaced.len(), done.edits.len(), prj.pages[at].texts[0].text.as_str(), prj.pages[at].symbols[0].pins[0].as_str()), (1, 0, "By hand", "1"));
    pin(&mut prj, id, "pump[1]", Some(Pin::Off)).unwrap();
    let done = generate(&mut prj, id).unwrap();
    assert_eq!((done.deleted.len(), done.conflicts[0].1.as_str()), (0, "The page has something that was not generated"));
}

#[test]
fn a_page_of_which_all_was_taken_out_is_not_filled_again() {
    let mut lib = drives();
    let feeder = &mut lib.macros[2];
    for clip in [&mut feeder.clip, &mut feeder.variants[0].clip] {
        clip.symbols.truncate(1);
        clip.wires.clear();
        clip.shapes.clear();
    }
    lib.macros[2].clip.texts.clear();
    let (mut prj, id) = north_of(&lib, &[]);
    let at = index(&prj, id, "pump[1]");
    let motor = child(&prj, at, "m1");
    detach(&mut prj, &motor, &BTreeSet::new()).unwrap();
    // Star-delta brings a text.
    for (power, texts) in [("7.5", 1), ("4", 0), ("7.5", 1)] {
        set(&mut prj, id, &[("power", power)]);
        let done = generate(&mut prj, id).unwrap();
        assert_eq!((done.changed.len(), done.conflicts.len(), done.edits.len()), (2, 0, 0), "{done:?}");
        assert_eq!((prj.pages[at].symbols.len(), prj.pages[at].texts.len()), (1, texts), "{power}");
    }
}

#[test]
fn a_new_symbol_of_a_device_that_was_taken_out_belongs_to_it() {
    let mut lib = drives();
    let contact = json!({"id": 9, "sym": "no_contact", "tag": "-K1", "pos": p(220.0, 80.0)});
    lib.macros[2].variants[0].clip.symbols.push(from_value(contact).unwrap());
    let (mut prj, id) = north_of(&lib, &[]);
    let at = index(&prj, id, "pump[1]");
    let tag = prj.pages[at].symbols[1].tag.clone();
    let k1 = child(&prj, at, "k1");
    detach(&mut prj, &k1, &BTreeSet::new()).unwrap();
    set(&mut prj, id, &[("power", "7.5")]);
    assert_eq!(generate(&mut prj, id).unwrap().conflicts, []);
    assert_eq!(prj.pages[at].symbols.iter().filter(|s| s.tag == tag).count(), 2);
}

#[test]
fn a_page_that_is_taken_out_is_the_users_and_none_comes_for_it() {
    let (base, id) = north();
    let at = index(&base, id, "pump[2]");
    let mut prj = base.clone();
    prj.pages[at].wires.clear();
    let names: BTreeSet<Object> = page_of(&prj, at).into_iter().chain(child(&prj, at, "m1")).collect();
    // Also when its component is gone already.
    let mut less = prj.clone();
    set(&mut less, id, &[("pumps", "1")]);
    assert_eq!(generate(&mut less, id).unwrap().conflicts.len(), 1);
    for mut prj in [prj, less] {
        let page = prj.pages[at].clone();
        let out = detach(&mut prj, &names, &BTreeSet::new()).unwrap();
        assert_eq!((out.len(), out[0].0.path.as_str(), &out[0].1), (1, "pump[2]", &None));
        assert_eq!(prj.configuration.instance(id).unwrap().pins["pump[2]"], Pin::Detached);
        let mine = prj.pages[at].clone();
        assert!(!mine.generated && mine.made_by.is_none() && mine.macro_boxes.is_empty() && mine.symbols == page.symbols);
        let copy = crate::project_copy::copy(&prj, crate::project_copy::Scope::Full);
        for prj in [prj, copy] {
            let mut prj = Project::from_json(&prj.to_json()).unwrap();
            let mine = prj.pages[at].clone();
            for (pumps, power) in [("1", "4"), ("2", "7.5"), ("3", "4"), ("0", "4"), ("2", "4")] {
                set(&mut prj, id, &[("pumps", pumps), ("power", power)]);
                let run = generate(&mut prj, id).unwrap();
                assert!(run.conflicts.is_empty() && run.edits.is_empty() && run.inserted.iter().chain(&run.changed).chain(&run.deleted).all(|m| m.path != "pump[2]"), "{pumps}: {run:?}");
                assert!(prj.pages.iter().find(|p| p.id == mine.id) == Some(&mine));
                assert!(super::super::behind(&prj).is_empty());
                prj = Project::from_json(&prj.to_json()).unwrap();
            }
            let i = prj.configuration.instance(id).unwrap();
            set_values(&mut prj.clone(), id, &given(&[("pumps", "1")]), &Given::new()).unwrap();
            assert!(instances::gone_pins(&instances::tree(&prj, i).unwrap(), i).is_empty());
        }
    }
}

#[test]
fn of_two_pages_of_one_component_the_other_goes_on() {
    let (mut prj, id) = north();
    let at = index(&prj, id, "supply");
    let mut twin = prj.pages[at].clone();
    twin.id = prj.new_id();
    prj.pages.push(twin);
    let names = page_of(&prj, prj.pages.len() - 1);
    detach(&mut prj, &names, &BTreeSet::new()).unwrap();
    assert!(prj.configuration.instance(id).unwrap().pins.is_empty());
    assert_eq!(generate(&mut prj, id).unwrap(), Run::default());
}

#[test]
fn a_released_a_held_and_a_switched_off_page_is_not_taken_out() {
    let (base, id) = north();
    let at = index(&base, id, "pump[1]");
    let page = page_of(&base, at);
    for names in [&page, &child(&base, at, "text_3")] {
        let mut prj = base.clone();
        assert!(detach(&mut prj, names, &[base.pages[at].id].into()).is_err() && prj == base);
        prj.pages[at].locked = true;
        let was = prj.clone();
        assert!(detach(&mut prj, names, &BTreeSet::new()).is_err() && prj == was);
        let mut prj = base.clone();
        let members = [base.pages[at].id].into();
        prj.model_options.options.push(crate::options::ModelOption { name: "One".into(), active: false, members, ..Default::default() });
        crate::options::settle(&mut prj);
        // The page as a whole can be: nothing on it changes.
        assert_eq!(detach(&mut prj, names, &BTreeSet::new()).is_ok(), *names == page);
    }
}

#[test]
fn what_two_branches_decide_merges() {
    use crate::storage::{join, library, merge::merge_files, split, Files};
    let (mut base, id) = north();
    let (first, second) = (index(&base, id, "pump[1]"), index(&base, id, "pump[2]"));
    base.pages[first].texts[0].text = "By hand".into();
    base.pages[second].texts[0].text = "By hand".into();
    base.sync_library_ids(&Project::default());
    let files = |prj: &Project| {
        let mut files: Files = split(prj).unwrap();
        library::extract(&mut files).unwrap();
        files
    };
    // Here a text and a page are taken out, there another page changes, the user draws on this one and a value is another.
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    let names: BTreeSet<Object> = child(&base, first, "text_3").into_iter().chain(page_of(&base, second)).collect();
    detach(&mut ours, &names, &BTreeSet::new()).unwrap();
    theirs.pages[0].texts[0].text = "Theirs".into();
    theirs.pages[first].symbols[1].function_text = "Theirs".into();
    set(&mut theirs, id, &[("power", "7.5")]);
    for (a, b) in [(&ours, &theirs), (&theirs, &ours)] {
        let (mut out, conflicts) = merge_files(&files(&base), &files(a), &files(b));
        assert!(conflicts.iter().all(|c| c.contains("next_id")), "{conflicts:?}");
        let lib = out.iter().filter(|(p, _)| library::is_file(p)).map(|(p, c)| (p.clone(), c.clone())).collect();
        out.retain(|p, _| !library::is_file(p));
        library::restore(&mut out, &lib).unwrap();
        let mut merged = join(&out).unwrap().0;
        for _ in 0..2 {
            let done = generate(&mut merged, id).unwrap();
            assert_eq!((done.conflicts.len(), done.inserted.len(), done.edits.iter().map(|e| e.child.as_str()).collect::<Vec<_>>()), (0, 0, vec!["k1"]), "{done:?}");
            assert_eq!((merged.pages[first].texts[0].text.as_str(), merged.pages[second].texts[0].text.as_str()), ("By hand", "By hand"));
            assert!(merged.pages[second].made_by.is_none() && merged.pages[first].symbols.iter().any(|s| s.tag.ends_with("-K2")));
        }
    }
}

/// One branch takes something out while the other generates or takes something else of the page out.
#[test]
fn what_is_taken_out_merges_with_a_run_in_another_branch() {
    use crate::storage::{join, library, merge::merge_files, split, Files};
    let (mut base, id) = north();
    let at = index(&base, id, "pump[1]");
    base.sync_library_ids(&Project::default());
    let files = |prj: &Project| {
        let mut files: Files = split(prj).unwrap();
        library::extract(&mut files).unwrap();
        files
    };
    for (n, change) in [(0, None), (1, Some(EDITS[0].1)), (2, Some(EDITS[4].1))] {
        let mut base = base.clone();
        if let Some(change) = change {
            change(&mut base, at);
        }
        let mut ours = base.clone();
        detach(&mut ours, &child(&base, at, "text_3"), &BTreeSet::new()).unwrap();
        let mut run_there = base.clone();
        set(&mut run_there, id, &[("power", "7.5")]);
        generate(&mut run_there, id).unwrap();
        let mut other = base.clone();
        detach(&mut other, &child(&base, at, "k1"), &BTreeSet::new()).unwrap();
        for (theirs, both) in [(&run_there, false), (&other, true)] {
            for (a, b) in [(&ours, theirs), (theirs, &ours)] {
                let (mut out, conflicts) = merge_files(&files(&base), &files(a), &files(b));
                assert!(conflicts.iter().all(|c| c.contains("next_id")), "{n} {both}: {conflicts:?}");
                let lib = out.iter().filter(|(p, _)| library::is_file(p)).map(|(p, c)| (p.clone(), c.clone())).collect();
                out.retain(|p, _| !library::is_file(p));
                library::restore(&mut out, &lib).unwrap();
                let mut merged = join(&out).unwrap().0;
                let text = merged.pages[at].texts[0].clone();
                let k1 = merged.pages[at].symbols[1].pos;
                for power in ["7.5", "4", "9"] {
                    set(&mut merged, id, &[("power", power)]);
                    for _ in 0..2 {
                        let done = generate(&mut merged, id).unwrap();
                        assert_eq!((done.conflicts.len(), done.edits.iter().filter(|e| both || e.child != "k1").count()), (0, 0), "{n} {both} {power}: {done:?}");
                        assert!(merged.pages[at].texts[0] == text && (!both || merged.pages[at].symbols[1].pos == k1), "{n} {both} {power}");
                    }
                }
            }
        }
    }
}

/// Of two devices with data the other one goes on following.
#[test]
fn the_data_of_the_other_devices_follows_when_one_is_taken_out() {
    let mut lib = drives();
    let feeder = &mut lib.macros[2];
    for (clip, part) in [(&mut feeder.clip, "K4"), (&mut feeder.variants[0].clip, "K7")] {
        clip.devices.insert("-K1".into(), from_value(json!({"parts": [{"number": part}]})).unwrap());
    }
    let (mut prj, id) = north_of(&lib, &[]);
    let at = index(&prj, id, "pump[1]");
    let (m1, k1) = (prj.pages[at].symbols[0].tag.clone(), prj.pages[at].symbols[1].tag.clone());
    let motor = child(&prj, at, "m1");
    detach(&mut prj, &motor, &BTreeSet::new()).unwrap();
    for (power, part) in [("7.5", "K7"), ("4", "K4"), ("7.5", "K7")] {
        set(&mut prj, id, &[("power", power)]);
        let done = generate(&mut prj, id).unwrap();
        assert_eq!((done.changed.len(), done.conflicts.len(), done.edits.len()), (2, 0, 0), "{done:?}");
        assert_eq!((prj.devices[&k1].parts[0].number.as_str(), prj.devices[&m1].parts[0].number.as_str()), (part, "M4"));
    }
}

/// What was set back by hand is listed until somebody decides about it.
#[test]
fn an_item_that_was_set_back_by_hand_is_settled_by_naming_it() {
    let (mut prj, id) = north();
    let at = index(&prj, id, "pump[1]");
    prj.pages[at].texts[0].text = "By hand".into();
    set(&mut prj, id, &[("power", "7.5")]);
    assert_eq!(generate(&mut prj, id).unwrap().edits.len(), 1);
    prj.pages[at].texts[0].text = "1".into();
    assert_eq!(generate(&mut prj, id).unwrap().edits.len(), 1);
    let text = child(&prj, at, "text_3");
    let done = run(&mut prj, id, &text);
    assert_eq!((done.edits.len(), done.conflicts.len()), (0, 0), "{done:?}");
    unchanged(&prj, at);
    assert_eq!(generate(&mut prj, id).unwrap(), Run::default());
}

/// A page of which nothing tells what was changed, as one of an older version or a converted one of another macro.
#[test]
fn a_page_without_fingerprints_is_replaced_as_a_whole() {
    let (base, id) = north();
    let at = index(&base, id, "pump[1]");
    for power in ["4", "7.5"] {
        for change in EDITS.into_iter().map(|(_, change)| change).chain(OF_PAGE) {
            let (mut prj, mut control) = (base.clone(), base.clone());
            change(&mut prj, at);
            prj.sync_device_ids();
            let b = prj.pages[at].generated_box_mut().unwrap();
            (b.drawn, b.prints) = (0, Default::default());
            for prj in [&mut prj, &mut control] {
                set(prj, id, &[("power", power)]);
            }
            generate(&mut control, id).unwrap();
            assert!(detach(&mut prj, &child(&control, at, "text_3"), &BTreeSet::new()).is_err(), "nothing tells about the rest");
            let names = page_of(&prj, at);
            let done = run(&mut prj, id, &names);
            assert_eq!((done.conflicts.len(), done.edits.len()), (0, 0), "{done:?}");
            assert_eq!(seen(&prj, at), seen(&control, at));
            unchanged(&prj, at);
        }
    }
}

/// A device and a cable the user planned have the tags of the macro, so the page got the next ones: what is replaced has
/// its own back, and theirs stay as they are.
#[test]
fn what_is_replaced_does_not_take_a_planned_device_or_cable() {
    let mut lib = drives();
    let clip = &mut lib.macros[2].clip;
    (clip.wires[0].cable, clip.wires[0].core) = ("-W1".into(), "1".into());
    clip.cables = vec![from_value(json!({"tag": "-W1", "cores": "1 2 3"})).unwrap()];
    let (tags, _) = north_of(&lib, &[]);
    let motor = |prj: &Project, at: usize| prj.pages[at].symbols.iter().find(|s| s.sym == "lamp").unwrap().tag.clone();
    let mut prj = Project::new_default();
    // The tags the first pump gets on its own.
    let first = tags.pages.iter().position(|p| p.made_by.as_ref().is_some_and(|by| by.path == "pump[1]")).unwrap();
    let (planned, cable) = (motor(&tags, first), tags.pages[first].wires[0].cable.clone());
    prj.devices.insert(planned.clone(), from_value(json!({"parts": [{"number": "Planned"}]})).unwrap());
    prj.cables.push(from_value(json!({"id": 900_100, "tag": cable, "cores": "BN BU", "cable_type": "Planned"})).unwrap());
    let id = create(&mut prj, &lib, "North", "Pump station").unwrap();
    set_values(&mut prj, id, &Given::new(), &given(&[("function", "PU1")])).unwrap();
    generate(&mut prj, id).unwrap();
    let at = index(&prj, id, "pump[1]");
    let (own, wire) = (motor(&prj, at), prj.pages[at].wires[0].cable.clone());
    assert!(own != planned && wire != cable, "{own} {wire}");
    let changes: [Change; 2] = [|prj, at| prj.pages[at].symbols.retain(|s| s.sym != "lamp"), |prj, at| prj.pages[at].texts[0].text = "By hand".into()];
    for (n, change) in changes.into_iter().enumerate() {
        let mut now = prj.clone();
        change(&mut now, at);
        line::follow(&mut now, &prj, None);
        let names = page_of(&now, at);
        run(&mut now, id, &names);
        assert_eq!((motor(&now, at), &now.pages[at].wires[0].cable), (own.clone(), &wire), "{n}");
        assert_eq!((now.devices.get(&planned), now.cable(&cable)), (prj.devices.get(&planned), prj.cable(&cable)), "{n}");
        assert_eq!((now.devices.len(), now.cables.len()), (prj.devices.len(), prj.cables.len()), "{n}");
        assert_eq!(line::cores_of(&now, &wire)[0].2, "1", "{n}");
    }
}

/// Of two cables without a line one is gone from the project: the other one does not stand for both. A device that got
/// another number and is mounted is found again.
#[test]
fn what_is_left_over_is_taken_once() {
    let mut lib = drives();
    let clip = &mut lib.macros[2].clip;
    clip.wires[0].cable = "-W1".into();
    let second = Wire { id: 20, a: p(0.0, 150.0), b: p(50.0, 150.0), cable: "-W2".into(), ..Default::default() };
    clip.wires.push(second);
    clip.cables = vec![from_value(json!({"tag": "-W1", "cores": "1 2 3"})).unwrap(), from_value(json!({"tag": "-W2", "cores": "1 2 3"})).unwrap()];
    let (base, id) = north_of(&lib, &[]);
    let at = index(&base, id, "pump[1]");
    let own: Vec<String> = base.pages[at].wires.iter().map(|w| w.cable.clone()).collect();
    for gone in 0..2 {
        let mut prj = base.clone();
        prj.pages[at].wires.iter_mut().for_each(|w| w.cable.clear());
        prj.cables.retain(|c| c.tag != own[gone]);
        let names = page_of(&prj, at);
        run(&mut prj, id, &names);
        let now: Vec<String> = prj.pages[at].wires.iter().map(|w| w.cable.clone()).collect();
        assert_eq!((now, prj.cables.len()), (own.clone(), base.cables.len()), "{gone}");
    }

    // The page moves on to the next tag, since the user has the one of the macro.
    let mut prj = Project::new_default();
    let first = base.pages[at].symbols.iter().find(|s| s.sym == "lamp").unwrap().tag.clone();
    prj.devices.insert(first, from_value(json!({"parts": [{"number": "Planned"}]})).unwrap());
    let id = create(&mut prj, &drives(), "North", "Pump station").unwrap();
    set_values(&mut prj, id, &Given::new(), &given(&[("function", "PU1")])).unwrap();
    generate(&mut prj, id).unwrap();
    let at = index(&prj, id, "pump[1]");
    let motor = |prj: &Project| prj.pages[at].symbols.iter().find(|s| s.sym == "lamp").map(|s| s.tag.clone());
    let tag = motor(&prj).unwrap();
    prj.layout.enclosures.push(from_value(json!({"id": 900_200, "name": "A1", "items": [{"id": 900_201, "tag": tag}]})).unwrap());
    prj.pages[at].symbols.retain(|s| s.sym != "lamp");
    let names = page_of(&prj, at);
    run(&mut prj, id, &names);
    assert_eq!(motor(&prj), Some(tag));
}

/// Taking the page of a component that is switched off out of the generated set does not switch it on.
#[test]
fn a_page_taken_out_leaves_its_component_switched_off() {
    let (mut prj, id) = north();
    let at = index(&prj, id, "pump[1]");
    prj.pages[at].texts[0].text = "By hand".into();
    prj.pages[at].wires.clear();
    pin(&mut prj, id, "pump[1]", Some(Pin::Off)).unwrap();
    let run = generate(&mut prj, id).unwrap();
    assert_eq!(run.conflicts.len(), 1, "{run:?}");
    let names = page_of(&prj, at);
    detach(&mut prj, &names, &BTreeSet::new()).unwrap();
    assert_eq!(prj.configuration.instance(id).unwrap().pins.get("pump[1]"), Some(&Pin::Off));
    assert_eq!(generate(&mut prj, id).unwrap(), Run::default());
}

/// A wire that joins the net of a generated one is no change of it, whether it has a cable of its own or not.
#[test]
fn another_item_on_the_net_of_a_core_is_no_change_by_hand() {
    for cable in ["", "-W99"] {
        joined_by_a_wire_of(cable);
    }
}

fn joined_by_a_wire_of(cable: &str) {
    let mut lib = drives();
    let clip = &mut lib.macros[2].clip;
    (clip.wires[0].cable, clip.wires[0].core) = ("-W1".into(), "1".into());
    clip.cables = vec![from_value(json!({"tag": "-W1", "cores": "1 2 3"})).unwrap()];
    let (mut prj, id) = north_of(&lib, &[]);
    let at = index(&prj, id, "pump[1]");
    let before = prj.clone();
    let motor = prj.pages[at].symbols.iter().find(|s| s.sym == "lamp").unwrap().clone();
    let from = prj.symbol("lamp").unwrap().pin_world(0, motor.pos, 0, false);
    let lamp = SymbolInst { id: prj.new_id(), sym: "lamp".into(), tag: "-P9".into(), pos: motor.pos + p(80.0, 0.0), pins: motor.pins.clone(), ..Default::default() };
    let to = prj.symbol("lamp").unwrap().pin_world(0, lamp.pos, 0, false);
    prj.pages[at].symbols.push(lamp);
    let own = Wire { id: prj.new_id(), a: from, b: to, cable: cable.into(), core: if cable.is_empty() { "" } else { "1" }.into(), ..Default::default() };
    prj.pages[at].wires.push(own);
    if !cable.is_empty() {
        let own = from_value(json!({"id": prj.new_id(), "tag": cable, "cores": "1 2"})).unwrap();
        prj.cables.push(own);
    }
    prj.sync_device_ids();
    line::follow(&mut prj, &before, None);
    unchanged(&prj, at);
}

/// The cable of the drawing comes back with its page, also when it is still in the project without a line.
#[test]
fn the_cable_of_a_page_is_replaced_with_it() {
    let mut lib = drives();
    let clip = &mut lib.macros[2].clip;
    (clip.wires[0].cable, clip.wires[0].core) = ("-W1".into(), "1".into());
    clip.cables = vec![from_value(json!({"tag": "-W1", "cores": "1 2 3"})).unwrap()];
    let (base, id) = north_of(&lib, &[]);
    let at = index(&base, id, "pump[1]");
    let tag = base.pages[at].wires[0].cable.clone();
    assert!(base.cable(&tag).is_some());
    // The wire has its core on the row of the cable, which is no change by hand.
    let wire = base.pages[at].wires[0].id;
    assert_eq!((base.pages[at].wires[0].core.as_str(), line::cores_of(&base, &tag)), ("", vec![(at, wire, "1".into())]));
    unchanged(&base, at);
    let mut again = base.clone();
    line::follow(&mut again, &Project::default(), None);
    assert!(again == base, "the step of a command has nothing left to do");
    let changes: [Change; 4] = [
        |prj, at| prj.pages[at].wires.clear(),
        |prj, at| (prj.pages[at].wires[0].cable, prj.pages[at].wires[0].core) = (String::new(), String::new()),
        |prj, at| prj.pages[at].wires[0].core = "3".into(),
        // The cable is gone from the project too.
        |prj, at| {
            let tag = std::mem::take(&mut prj.pages[at].wires[0].cable);
            prj.pages[at].wires[0].core.clear();
            prj.cables.retain(|c| c.tag != tag);
        },
    ];
    for power in ["4", "7.5"] {
        for (n, change) in changes.into_iter().enumerate() {
            let (mut prj, mut control) = (base.clone(), base.clone());
            change(&mut prj, at);
            prj.sync_device_ids();
            line::follow(&mut prj, &base, None);
            for prj in [&mut prj, &mut control] {
                set(prj, id, &[("power", power)]);
            }
            let mut kept = prj.clone();
            // A page that fits is not looked at.
            assert_eq!(generate(&mut kept, id).unwrap().conflicts.len(), usize::from(power != "4"), "{n} {power}: a change by hand is seen");
            generate(&mut control, id).unwrap();
            let names = page_of(&prj, at);
            let done = run(&mut prj, id, &names);
            assert_eq!((done.conflicts.len(), done.edits.len()), (0, 0), "{n} {power}: {done:?}");
            assert!(!done.replaced.is_empty(), "{n} {power}");
            assert_eq!(seen(&prj, at), seen(&control, at), "{n} {power}");
            unchanged(&prj, at);
            let cables = |prj: &Project| prj.cables.iter().map(|c| (c.tag.clone(), c.cores.clone())).collect::<BTreeSet<_>>();
            assert_eq!(cables(&prj), cables(&control), "{n} {power}");
            assert_eq!(generate(&mut prj, id).unwrap(), Run::default(), "{n} {power}");
        }
    }
}
