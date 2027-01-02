use openecraft_core::ops::ClipExt;
use openecraft_core::macro_boxes::*;
// uses of the module
use openecraft_core::geom::p;
use openecraft_core::macros::{Macro, MacroData, MacroExt, MacroLibrary};
use openecraft_core::model::macro_box::MacroUpdateScheme;
use openecraft_core::model::Project;
use openecraft_core::ops::{self, Clip};


use std::collections::{BTreeMap, BTreeSet};
use openecraft_core::macros::from_selection;
use openecraft_core::sample::demo_project;

/// The demo with an empty schematic page at the end and a library with a macro made of
/// the first symbol (with a wire) of page 2.
fn setup() -> (Project, MacroLibrary) {
    let mut prj = demo_project();
    let src = prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag.starts_with("-K")) && !p.wires.is_empty()).unwrap();
    let sym = prj.pages[src].symbols.iter().find(|s| s.tag.starts_with("-K")).unwrap().id;
    let sel: BTreeSet<u64> = [sym, prj.pages[src].wires[0].id].into();
    let m = from_selection(&prj.pages[src], &sel, "Unit");
    let id = prj.new_id();
    prj.pages.push(openecraft_core::model::Page::new(id, "99", "Macro test", openecraft_core::model::PageKind::Schematic));
    (prj, MacroLibrary { macros: vec![m], ..Default::default() })
}

#[test]
fn placed_macros_are_recorded_and_updated_from_the_library() {
    let (mut prj, mut lib) = setup();
    let pi = prj.pages.len() - 1;
    let m = lib.get("Unit").unwrap().clone();
    let ids = place(&mut prj, pi, &m, &BTreeMap::new(), p(100.0, 100.0)).unwrap();
    assert_eq!(ids.len(), 2);
    let b = prj.pages[pi].macro_boxes[0].clone();
    assert_eq!(b.items.len(), 2);
    assert_eq!(state(&prj, &lib, &b), State::Current);
    let area = bounds(&prj, pi, &b).unwrap();
    assert!(area.min.x > 80.0 && area.min.y > 80.0, "{area:?}");
    // The library macro changes: the box is outdated and updated in place.
    let mut changed = m.clone();
    changed.clip.texts.push(openecraft_core::model::TextItem { id: 1, pos: m.clip.bounds().min, text: "NEW".into(), size: 3.0, ..Default::default() });
    lib.upsert(changed);
    assert_eq!(state(&prj, &lib, &prj.pages[pi].macro_boxes[0]), State::Outdated);
    let res = update(&mut prj, &lib);
    assert_eq!(res.updated, 1);
    assert!(prj.pages[pi].texts.iter().any(|t| t.text == "NEW"));
    let b = &prj.pages[pi].macro_boxes[0];
    assert_eq!(b.items.len(), 3);
    assert!(ids.iter().all(|i| !b.items.contains(i)), "old items replaced");
    assert_eq!(state(&prj, &lib, b), State::Current);
    assert_eq!(update(&mut prj, &lib).updated, 0);
}

#[test]
fn boxes_edited_on_the_page_are_saved_back() {
    let (mut prj, mut lib) = setup();
    let pi = prj.pages.len() - 1;
    let m = lib.get("Unit").unwrap().clone();
    place(&mut prj, pi, &m, &BTreeMap::new(), p(50.0, 50.0)).unwrap();
    let b = prj.pages[pi].macro_boxes[0].clone();
    let sym = b.items.iter().find(|i| prj.pages[pi].symbols.iter().any(|s| s.id == **i)).copied().unwrap();
    prj.pages[pi].symbols.iter_mut().find(|s| s.id == sym).unwrap().function_text = "Edited".into();
    save_to_library(&mut prj, pi, b.id, &mut lib).unwrap();
    assert!(lib.get("Unit").unwrap().clip.symbols.iter().any(|s| s.function_text == "Edited"));
    assert_eq!(state(&prj, &lib, &prj.pages[pi].macro_boxes[0]), State::Current);
}

#[test]
fn the_layers_of_a_macro_reach_another_project_and_stay_when_its_box_is_saved_back() {
    use openecraft_core::graphics::Layer;
    let (mut prj, _) = setup();
    let pi = prj.pages.len() - 1;
    prj.layers.extend([Layer::new("PLAN"), Layer::new("Unused")]);
    prj.pages[pi].texts.push(openecraft_core::model::TextItem { id: 990_001, pos: p(40.0, 40.0), text: "Pump".into(), size: 3.0, layer: "PLAN".into(), ..Default::default() });
    let mut lib = MacroLibrary::default();
    lib.upsert(openecraft_core::macros::capture(&prj, pi, Some(&[990_001].into()), "Plan").unwrap());
    // As the file of the library holds it.
    let mut lib = MacroLibrary::from_json(&serde_json::to_string(&lib).unwrap()).unwrap();
    let names = |lib: &MacroLibrary| lib.get("Plan").unwrap().clip.layers.iter().map(|l| l.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&lib), ["PLAN"], "only the layers used");
    let (mut other, _) = setup();
    let pi = other.pages.len() - 1;
    let m = lib.get("Plan").unwrap().clone();
    place(&mut other, pi, &m, &BTreeMap::new(), p(50.0, 50.0)).unwrap();
    assert_eq!(other.layers.iter().filter(|l| l.name == "PLAN").count(), 1);
    let id = other.pages[pi].macro_boxes[0].id;
    save_to_library(&mut other, pi, id, &mut lib).unwrap();
    assert_eq!(names(&lib), ["PLAN"]);
    // Without layers the file is as before.
    assert!(!serde_json::to_string(&Clip::new()).unwrap().contains("layers"));
}

#[test]
fn the_handle_of_a_macro_places_it_and_stays_when_its_box_is_updated_or_saved_back() {
    let (mut prj, mut lib) = setup();
    let pi = prj.pages.len() - 1;
    let mut m = lib.get("Unit").unwrap().clone();
    let corner = m.clip.bounds().min;
    let handle = corner + p(20.0, 12.0);
    m.clip.anchor = Some(handle);
    lib.upsert(m.clone());
    place(&mut prj, pi, &m, &BTreeMap::new(), p(100.0, 100.0)).unwrap();
    let id = prj.pages[pi].macro_boxes[0].id;
    let drawn = |prj: &Project| {
        let items = live_items(&prj.pages[pi], &prj.pages[pi].macro_boxes[0]);
        openecraft_core::ops::copy(&prj.pages[pi], &items).bounds().min
    };
    let placed = drawn(&prj);
    assert!((p(100.0, 100.0) - placed - p(20.0, 12.0)).len() < 4.0, "{placed:?}");
    // A macro that draws nothing like before: the box stays where it was.
    let text = openecraft_core::model::TextItem { id: 1, pos: corner, text: "NEW".into(), size: 3.0, ..Default::default() };
    save_to_library(&mut prj, pi, id, &mut lib).unwrap();
    let saved = lib.get("Unit").unwrap().clip.clone();
    assert!((saved.anchor.expect("saving the box keeps the handle") - saved.bounds().min - p(20.0, 12.0)).len() < 0.01);
    m.clip = Clip { texts: vec![text], anchor: Some(handle), ..Clip::new() };
    lib.upsert(m);
    assert_eq!(update(&mut prj, &lib).updated, 1);
    assert!((drawn(&prj) - placed).len() < 4.0, "{:?}", drawn(&prj));
}

#[test]
fn missing_macros_locked_pages_and_empty_boxes() {
    let (mut prj, lib) = setup();
    let pi = prj.pages.len() - 1;
    let m = lib.get("Unit").unwrap().clone();
    let ids = place(&mut prj, pi, &m, &BTreeMap::new(), p(50.0, 50.0)).unwrap();
    let empty = MacroLibrary::default();
    assert_eq!(state(&prj, &empty, &prj.pages[pi].macro_boxes[0]), State::Missing);
    assert_eq!(update(&mut prj, &empty).missing, vec!["Unit".to_string()]);
    let mut other = lib.clone();
    let mut changed = m.clone();
    changed.clip.texts.push(openecraft_core::model::TextItem { id: 1, text: "X".into(), size: 3.0, ..Default::default() });
    other.upsert(changed);
    prj.pages[pi].locked = true;
    assert_eq!(update(&mut prj, &other).locked, 1);
    prj.pages[pi].locked = false;
    ops::delete(&mut prj.pages[pi], &ids);
    assert_eq!(remove_empty(&mut prj), 1);
    assert!(prj.pages[pi].macro_boxes.is_empty());
}

/// Boxes on pages another user of a shared project has locked are left as they are and counted.
#[test]
fn boxes_on_pages_held_by_another_user_are_left_and_counted() {
    let (mut prj, lib) = setup();
    let pi = prj.pages.len() - 1;
    let m = lib.get("Unit").unwrap().clone();
    place(&mut prj, pi, &m, &BTreeMap::new(), p(50.0, 50.0)).unwrap();
    let mut other = lib.clone();
    let mut changed = m.clone();
    changed.clip.texts.push(openecraft_core::model::TextItem { id: 1, text: "X".into(), size: 3.0, ..Default::default() });
    other.upsert(changed);
    let boxes = prj.pages[pi].macro_boxes.clone();
    let held = BTreeSet::from([prj.pages[pi].id]);
    let res = update_except(&mut prj, &other, Some("Unit"), &held);
    assert_eq!((res.updated, res.held, res.locked, res.pages.len()), (0, 1, 0, 0));
    assert_eq!(prj.pages[pi].macro_boxes, boxes);
    let res = update_except(&mut prj, &other, Some("Unit"), &BTreeSet::new());
    assert_eq!((res.updated, res.held, res.pages.clone()), (1, 0, vec![prj.pages[pi].name.clone()]));
}

#[test]
fn renamed_devices_keep_their_tags_when_updated() {
    let (mut prj, mut lib) = setup();
    let pi = prj.pages.len() - 1;
    let m = lib.get("Unit").unwrap().clone();
    place(&mut prj, pi, &m, &BTreeMap::new(), p(50.0, 50.0)).unwrap();
    // The second copy gets a new tag: the macro's tag is taken.
    let ids = place(&mut prj, pi, &m, &BTreeMap::new(), p(50.0, 150.0)).unwrap();
    let tag_of = |prj: &Project, ids: &[u64]| prj.pages[pi].symbols.iter().find(|s| ids.contains(&s.id)).map(|s| s.tag.clone()).unwrap();
    let second: Vec<u64> = ids.into_iter().collect();
    let renamed = tag_of(&prj, &second);
    assert_ne!(renamed, m.clip.symbols[0].tag, "renamed when placed");
    assert!(!renamed.is_empty());
    let mut changed = m.clone();
    changed.clip.texts.push(openecraft_core::model::TextItem { id: 1, pos: m.clip.bounds().min, text: "NEW".into(), size: 3.0, ..Default::default() });
    lib.upsert(changed);
    assert_eq!(update(&mut prj, &lib).updated, 2);
    let b = prj.pages[pi].macro_boxes[1].clone();
    assert_eq!(tag_of(&prj, &b.items), renamed, "the renamed tag stays");
}

#[test]
fn updates_keep_the_content_in_place() {
    // A box of a single symbol: its drawing reaches beyond its insertion point.
    let mut prj = demo_project();
    let src = prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag.starts_with("-K"))).unwrap();
    let sym = prj.pages[src].symbols.iter().find(|s| s.tag.starts_with("-K")).unwrap().id;
    let m = from_selection(&prj.pages[src], &[sym].into(), "Unit");
    let id = prj.new_id();
    prj.pages.push(openecraft_core::model::Page::new(id, "99", "Macro test", openecraft_core::model::PageKind::Schematic));
    let mut lib = MacroLibrary { macros: vec![m.clone()], ..Default::default() };
    let pi = prj.pages.len() - 1;
    place(&mut prj, pi, &m, &BTreeMap::new(), p(100.0, 100.0)).unwrap();
    let before = prj.pages[pi].symbols[0].pos;
    let symbol = prj.pages[pi].symbols[0].id;
    prj.pages[pi].moved_lines.push(openecraft_core::model::MovedLine { symbol, point: 1, ..Default::default() });
    for n in 0..3 {
        let mut changed = lib.get("Unit").unwrap().clone();
        changed.clip.symbols[0].function_text = format!("v{n}");
        lib.upsert(changed);
        assert_eq!(update(&mut prj, &lib).updated, 1);
        assert_eq!(prj.pages[pi].symbols[0].pos, before, "update {n}");
        assert_eq!(prj.pages[pi].moved_lines[0].symbol, prj.pages[pi].symbols[0].id, "a line left by a move names the new symbol");
    }
}

/// A macro without wires whose inserting connects two of its three pins (facing right,
/// facing left, facing right); the third faces an item of the page at (180, 140).
fn wireless() -> (Project, Macro) {
    use openecraft_core::symlib::{UserPin, UserSymbol};
    let mut prj = Project::default();
    prj.symbols.push(UserSymbol { key: "user:right".into(), pins: vec![UserPin::default()], pin_directions: [(0, 2)].into(), ..Default::default() });
    let at = |id: u64, x: f32, y: f32, mirror: bool| openecraft_core::model::SymbolInst { id, sym: "user:right".into(), pos: p(x, y), mirror, ..Default::default() };
    prj.pages[0].symbols.push(at(1, 180.0, 140.0, true));
    prj.next_id = 10;
    let mut clip = Clip::new();
    clip.symbols = vec![at(1, 0.0, 0.0, false), at(2, 40.0, 0.0, true), at(3, 0.0, 40.0, false)];
    (prj, Macro { name: "Window".into(), clip, autoconnect: true, ..Default::default() })
}

#[test]
fn automatic_connections_of_a_macro_belong_to_its_box() {
    let (mut prj, m) = wireless();
    let ids = place(&mut prj, 0, &m, &BTreeMap::new(), p(100.0, 100.0)).unwrap();
    // Only the macro's own pins are connected, not the one facing the page's item.
    let wires = prj.pages[0].wires.clone();
    assert_eq!(wires.len(), 1);
    assert_eq!((wires[0].a, wires[0].b), (p(100.0, 100.0), p(140.0, 100.0)));
    let b = prj.pages[0].macro_boxes[0].clone();
    assert!(b.items.contains(&wires[0].id) && !ids.contains(&wires[0].id));
    // With the page: the free pin is connected too, outside the box.
    let (mut prj, m) = wireless();
    let ids = ops::paste(&mut prj, 0, &m.resolve(&BTreeMap::new()), p(100.0, 100.0));
    let id = record(&mut prj, 0, &m, &BTreeMap::new(), &ids);
    assert_eq!(connect(&mut prj, 0, id, &m, &ids, true), 2);
    let outer = prj.pages[0].wires.iter().find(|w| w.a.x == 180.0 || w.b.x == 180.0).unwrap().id;
    assert!(!prj.pages[0].macro_boxes[0].items.contains(&outer));
    // A macro without automatic connections draws none.
    let mut plain = m.clone();
    plain.autoconnect = false;
    let ids = ops::paste(&mut prj, 0, &plain.resolve(&BTreeMap::new()), p(300.0, 300.0));
    assert_eq!(connect(&mut prj, 0, id, &plain, &ids, true), 0);
}

#[test]
fn boxes_with_automatic_connections_are_updated_and_saved_with_their_wires() {
    let (mut prj, m) = wireless();
    let mut lib = MacroLibrary { macros: vec![m.clone()], ..Default::default() };
    place(&mut prj, 0, &m, &BTreeMap::new(), p(100.0, 100.0)).unwrap();
    // The library moves the left facing pin: the old wire goes, the new one is the box's.
    let mut moved = m.clone();
    moved.clip.symbols[1].pos = p(60.0, 0.0);
    lib.upsert(moved);
    assert_eq!(update(&mut prj, &lib).updated, 1);
    let wires = prj.pages[0].wires.clone();
    assert_eq!(wires.len(), 1);
    assert_eq!((wires[0].a, wires[0].b), (p(100.0, 100.0), p(160.0, 100.0)));
    let b = prj.pages[0].macro_boxes[0].clone();
    assert!(b.items.contains(&wires[0].id));
    // Saved back, the macro keeps the wire and its automatic connections.
    save_to_library(&mut prj, 0, b.id, &mut lib).unwrap();
    let saved = lib.get("Window").unwrap().clone();
    assert!(saved.autoconnect);
    assert_eq!(saved.clip.wires.len(), 1);
    let id = prj.new_id();
    prj.pages.push(openecraft_core::model::Page::new(id, "2", "Copy", openecraft_core::model::PageKind::Schematic));
    place(&mut prj, 1, &saved, &BTreeMap::new(), p(100.0, 100.0)).unwrap();
    assert_eq!(prj.pages[1].wires.len(), 1, "no second wire beside the saved one");
}

/// Regression: a cable core that carries a connection of a symbol of the box follows the symbol's new id.
#[test]
fn a_cable_core_follows_the_symbols_of_an_updated_box() {
    use openecraft_core::model::connection::ConnectionKey;
    let (mut prj, mut lib) = setup();
    let pi = prj.pages.len() - 1;
    let m = lib.get("Unit").unwrap().clone();
    let ids = place(&mut prj, pi, &m, &BTreeMap::new(), p(50.0, 50.0)).unwrap();
    let sym = prj.pages[pi].symbols.iter().find(|s| ids.contains(&s.id) && !s.tag.is_empty()).unwrap().id;
    let other = prj.pages.iter().flat_map(|pg| &pg.symbols).find(|s| !ids.contains(&s.id)).unwrap().id;
    let row = prj.new_id();
    let w = prj.cables.iter_mut().find(|c| !c.core_list().is_empty()).unwrap();
    let core = w.core_list()[0].clone();
    w.core_row_mut(&core, || row).unwrap().connection = Some(ConnectionKey::new((sym, 0), (other, 1)));
    let tag = w.tag.clone();
    let mut changed = m.clone();
    changed.clip.texts.push(openecraft_core::model::TextItem { id: 1, pos: m.clip.bounds().min, text: "NEW".into(), size: 3.0, ..Default::default() });
    lib.upsert(changed);
    assert_eq!(update(&mut prj, &lib).updated, 1);
    let items = prj.pages[pi].macro_boxes[0].items.clone();
    let new = prj.pages[pi].symbols.iter().find(|s| items.contains(&s.id) && !s.tag.is_empty()).unwrap().id;
    assert_ne!(new, sym);
    assert_eq!(prj.cable(&tag).unwrap().core_row(&core).unwrap().connection, Some(ConnectionKey::new((new, 0), (other, 1))));
}

/// Regression: the devices of a box keep their ids and the properties set for them when the tags of the macro are free, and
/// what names them by id (loops, groups, a cable core, a terminal strip) still names them.
#[test]
fn the_devices_of_an_updated_box_keep_their_ids_and_what_names_them() {
    use openecraft_core::model::connection::ConnectionKey;
    use openecraft_core::model::{electrofluid, process, Cable, SymbolInst, TextItem};
    use openecraft_core::properties::{set, Object};
    let mut prj = Project { next_id: 1000, ..Default::default() };
    let sym = |id: u64, sym: &str, tag: &str, x: f32| SymbolInst { id, sym: sym.into(), tag: tag.into(), pos: p(x, 20.0), ..Default::default() };
    prj.pages[0].symbols = vec![sym(900, "coil", "-K1", 20.0), sym(901, "coil", "-K2", 60.0), sym(902, "terminal", "-X1", 100.0), sym(903, "coil", "-K9", 200.0)];
    let mut m = from_selection(&prj.pages[0], &BTreeSet::from([900, 901, 902]), "Unit");
    let mut lib = MacroLibrary { macros: vec![m.clone()], ..Default::default() };
    let ids = place(&mut prj, 0, &m, &BTreeMap::new(), p(20.0, 100.0)).unwrap();
    ops::delete(&mut prj.pages[0], &BTreeSet::from([900, 901, 902]));
    prj.sync_device_ids();
    let tags: Vec<String> = prj.pages[0].symbols.iter().filter(|s| ids.contains(&s.id)).map(|s| s.tag.clone()).collect();
    let [first, second, strip] = &tags[..] else { panic!("{tags:?}") };
    assert!(tags.iter().all(|t| !["-K1", "-K2"].contains(&t.as_str())), "{tags:?}");
    set(&mut prj, &Object::Device(first.clone()), "device.rated_power", "5.5 kW").unwrap();
    set(&mut prj, &Object::Device(second.clone()), "device.material_owner", first).unwrap();
    set(&mut prj, &Object::Device(strip.clone()), "device.material_owner", second).unwrap();
    prj.pct_loops.push(process::PctLoop { name: "101".into(), devices: vec![first.as_str().into(), strip.as_str().into()], ..Default::default() });
    prj.fluid.groups.push(electrofluid::DeviceGroup { tag: "-QM1".into(), members: vec![second.as_str().into()], ..Default::default() });
    let symbol = |prj: &Project, tag: &str| prj.pages[0].symbols.iter().find(|s| s.tag == tag).unwrap().id;
    let row = prj.new_id();
    let mut cable = Cable { id: 2000, tag: "-W1".into(), cores: "1".into(), ..Default::default() };
    cable.core_row_mut("1", || row).unwrap().connection = Some(ConnectionKey::new((symbol(&prj, second), 0), (symbol(&prj, strip), 0)));
    prj.cables.push(cable);
    prj.sync_device_ids();
    prj.format = prj.file_format();
    let stored = |prj: &Project| serde_json::from_str::<serde_json::Value>(&prj.to_json()).unwrap();
    let before = prj.clone();
    m.clip.texts.push(TextItem { id: 1, pos: m.clip.bounds().min, text: "NEW".into(), size: 3.0, ..Default::default() });
    lib.upsert(m);
    assert_eq!(update(&mut prj, &lib).updated, 1);
    for tag in &tags {
        assert_eq!((prj.device_id(tag), prj.pages[0].symbols.iter().filter(|s| s.tag == *tag).count()), (before.device_id(tag), 1), "{tag}");
        for key in ["device.rated_power", "device.material_owner"] {
            assert_eq!(prj.device_own(tag, key), before.device_own(tag, key), "{tag} {key}");
        }
        assert_eq!(prj.pages[0].symbols.iter().find(|s| s.tag == *tag).unwrap().device.0, prj.device_id(tag).unwrap());
    }
    assert!(prj.side_refs_agree() && prj.device_tables_agree() && prj.device_ids_current());
    for table in ["pct_loops", "fluid", "property_rows"] {
        assert_eq!(stored(&prj)[table], stored(&before)[table], "{table}");
    }
    assert_eq!(prj.cable("-W1").unwrap().core_row("1").unwrap().connection, Some(ConnectionKey::new((symbol(&prj, second), 0), (symbol(&prj, strip), 0))));
    let read = Project::from_json(&prj.to_json()).unwrap();
    assert!(read.names == prj.names && read.property_rows == prj.property_rows && read.side_refs_agree());
}

/// Regression: an update keeps the device of a box together and uses up no number (roadmap 2.31).
#[test]
fn an_updated_box_keeps_its_device_and_the_numbers() {
    use openecraft_core::model::SymbolInst;
    let mut prj = Project::default();
    let coil = |id: u64, at| SymbolInst { id, sym: "coil".into(), tag: "-K1".into(), pos: at, ..Default::default() };
    prj.pages[0].symbols.push(coil(900, p(20.0, 20.0)));
    let mut m = from_selection(&prj.pages[0], &BTreeSet::from([900]), "Relay");
    let mut lib = MacroLibrary { macros: vec![m.clone()], ..Default::default() };
    place(&mut prj, 0, &m, &BTreeMap::new(), p(100.0, 100.0)).unwrap();
    assert_eq!(prj.next_tag("", "K"), "-K3");
    let origin = m.clip.symbols[0].pos;
    m.clip.symbols.push(SymbolInst { id: 901, sym: "no".into(), pos: origin + p(40.0, 0.0), ..coil(901, origin) });
    lib.upsert(m);
    assert_eq!(update(&mut prj, &lib).updated, 1);
    let mut tags: Vec<&str> = prj.pages[0].symbols.iter().map(|s| s.tag.as_str()).collect();
    tags.sort_unstable();
    assert_eq!(tags, ["-K1", "-K2", "-K2"]);
    assert_eq!(prj.next_tag("", "K"), "-K3");
    assert!(prj.numbering.given.iter().all(|g| g.value != "-K3"), "{:?}", prj.numbering.given);
}

/// Regression: the data a macro brings leaves no device under the tag the paste of an update gives up (#1476).
#[test]
fn an_updated_box_with_device_data_leaves_no_device_behind() {
    use openecraft_core::model::{DeviceData, SymbolInst};
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 900, sym: "coil".into(), tag: "-K1".into(), pos: p(20.0, 20.0), ..Default::default() });
    prj.devices.insert("-K1".into(), DeviceData { description: "Relay".into(), ..Default::default() });
    let mut m = from_selection(&prj.pages[0], &BTreeSet::from([900]), "Relay");
    m.clip.include_project_data(&prj);
    let mut lib = MacroLibrary { macros: vec![m.clone()], ..Default::default() };
    place(&mut prj, 0, &m, &BTreeMap::new(), p(100.0, 100.0)).unwrap();
    prj.devices.get_mut("-K2").unwrap().description = "Mine".into();
    m.clip.texts.push(openecraft_core::model::TextItem { id: 1, pos: m.clip.bounds().min, text: "NEW".into(), size: 3.0, ..Default::default() });
    lib.upsert(m);
    assert_eq!(update(&mut prj, &lib).updated, 1);
    assert_eq!(prj.devices.keys().map(String::as_str).collect::<Vec<_>>(), ["-K1", "-K2"]);
    assert_eq!(prj.devices.get("-K2").unwrap().description, "Mine");
    assert_eq!(prj.next_tag("", "K"), "-K3");
}

#[test]
fn a_box_of_a_further_representation_type_is_updated_from_that_type() {
    use openecraft_core::macros::MacroRepresentation;
    let (mut prj, mut lib) = setup();
    let id = prj.new_id();
    prj.pages.push(openecraft_core::model::Page::new(id, "100", "Overview", openecraft_core::model::PageKind::Overview));
    let pi = prj.pages.len() - 1;
    let mut m = lib.get("Unit").unwrap().clone();
    let single = Clip { texts: vec![openecraft_core::model::TextItem { id: 1, text: "SINGLE".into(), size: 3.0, ..Default::default() }], ..Default::default() };
    assert!(!m.set_representation(MacroRepresentation { kind: "single_line".into(), clip: single.clone(), ..Default::default() }).unwrap());
    lib.upsert(m.clone());
    let placed = m.for_page(&prj.pages[pi]);
    assert_eq!(placed.representation_key(), "single_line");
    place(&mut prj, pi, &placed, &BTreeMap::new(), p(100.0, 100.0)).unwrap();
    assert_eq!(prj.pages[pi].texts.len(), 1);
    let b = prj.pages[pi].macro_boxes[0].clone();
    assert_eq!((b.representation.as_str(), state(&prj, &lib, &b)), ("single_line", State::Current));
    // A change of the multi-line drawing leaves it current; one of the single-line drawing reaches it.
    m.clip.texts.push(openecraft_core::model::TextItem { id: 2, text: "MULTI".into(), size: 3.0, ..Default::default() });
    lib.upsert(m.clone());
    assert_eq!(state(&prj, &lib, &b), State::Current);
    let mut changed = single;
    changed.texts[0].text = "SINGLE 2".into();
    m.set_representation(MacroRepresentation { kind: "single_line".into(), clip: changed, ..Default::default() }).unwrap();
    lib.upsert(m);
    assert_eq!(state(&prj, &lib, &b), State::Outdated);
    assert_eq!(update(&mut prj, &lib).updated, 1);
    assert_eq!(prj.pages[pi].texts.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["SINGLE 2"]);
}

#[test]
fn a_box_of_a_further_representation_type_is_saved_back_to_that_type() {
    use openecraft_core::macros::MacroRepresentation;
    let (mut prj, mut lib) = setup();
    let id = prj.new_id();
    prj.pages.push(openecraft_core::model::Page::new(id, "100", "Overview", openecraft_core::model::PageKind::Overview));
    let pi = prj.pages.len() - 1;
    let mut m = lib.get("Unit").unwrap().clone();
    let single = Clip { texts: vec![openecraft_core::model::TextItem { id: 1, text: "SINGLE".into(), size: 3.0, ..Default::default() }], ..Default::default() };
    m.set_representation(MacroRepresentation { kind: "single_line".into(), clip: single, ..Default::default() }).unwrap();
    lib.upsert(m.clone());
    let placed = m.for_page(&prj.pages[pi]);
    place(&mut prj, pi, &placed, &BTreeMap::new(), p(100.0, 100.0)).unwrap();
    prj.pages[pi].texts[0].text = "EDITED".into();
    let b = prj.pages[pi].macro_boxes[0].id;
    save_to_library(&mut prj, pi, b, &mut lib).unwrap();
    let saved = lib.get("Unit").unwrap();
    assert_eq!(saved.clip, m.clip);
    assert_eq!(saved.representation_keys(), ["multi_line", "single_line"]);
    assert_eq!(saved.representations[0].clip.texts[0].text, "EDITED");
    assert_eq!(state(&prj, &lib, &prj.pages[pi].macro_boxes[0]), State::Current);
    // A box of the macro's own items leaves the further type.
    place(&mut prj, pi - 1, &m, &BTreeMap::new(), p(50.0, 50.0)).unwrap();
    let b = prj.pages[pi - 1].macro_boxes[0].id;
    save_to_library(&mut prj, pi - 1, b, &mut lib).unwrap();
    assert_eq!(lib.get("Unit").unwrap().representations[0].clip.texts[0].text, "EDITED");
}

#[test]
fn the_box_of_a_generated_page_is_left_to_the_generator() {
    let mut prj = demo_project();
    let mut m = openecraft_core::macros::from_page(&prj.pages[1], "Motor page");
    let mut lib = MacroLibrary { macros: vec![m.clone()], ..Default::default() };
    prj.configuration.rules.push(openecraft_core::config::Rule { macro_name: m.name.clone(), ..Default::default() });
    openecraft_core::config::generate(&mut prj, &lib).unwrap();
    let pi = prj.pages.len() - 1;
    let id = prj.pages[pi].macro_boxes[0].id;
    // The box of the generator states nothing of the macro, also when that has a description and gets a version.
    let b = &prj.pages[pi].macro_boxes[0];
    assert!(!m.description.is_empty() && b.data.is_empty() && b.description.is_empty());
    assert!(set_data(&mut prj, pi, id, data("2"), String::new()).is_err());
    m.data = data("1");
    lib.macros = vec![m.clone()];
    let generated = prj.pages.clone();
    openecraft_core::config::generate(&mut prj, &lib).unwrap();
    assert_eq!(prj.pages, generated);
    m.clip.texts.push(openecraft_core::model::TextItem { id: 1, text: "NEW".into(), ..Default::default() });
    lib.macros = vec![m];
    let (before, library) = (prj.clone(), lib.clone());
    assert!(all(&prj).is_empty());
    assert_eq!(update(&mut prj, &lib), Updated::default());
    assert!(save_to_library(&mut prj, pi, id, &mut lib).is_err() && !remove(&mut prj, pi, id));
    assert_eq!(remove_empty(&mut prj), 0);
    assert!(prj == before && lib == library);
}

/// Version and source of a macro, the version `version`.
fn data(version: &str) -> MacroData {
    MacroData { version: version.into(), source_project: "Standards".into(), reference: "D-17".into() }
}

/// [`setup`] with the macro placed on the last page (its number) as it is before it has a version.
fn placed_unit() -> (Project, MacroLibrary, usize, Macro) {
    let (mut prj, lib) = setup();
    let pi = prj.pages.len() - 1;
    let m = lib.get("Unit").unwrap().clone();
    place(&mut prj, pi, &m, &BTreeMap::new(), p(100.0, 100.0)).unwrap();
    (prj, lib, pi, m)
}

#[test]
fn a_box_holds_the_version_and_the_source_of_its_macro() {
    let (mut prj, mut lib) = setup();
    let pi = prj.pages.len() - 1;
    let mut m = lib.get("Unit").unwrap().clone();
    (m.data, m.description) = (data("1.0"), "Contactor".into());
    lib.upsert(m.clone());
    let ids = place(&mut prj, pi, &m, &BTreeMap::new(), p(100.0, 100.0)).unwrap();
    let b = prj.pages[pi].macro_boxes[0].clone();
    assert_eq!((&b.data, b.description.as_str()), (&data("1.0"), "Contactor"));
    assert_eq!(state(&prj, &lib, &b), State::Current);
    // Another version of the same content: the update writes it and leaves the items, also one changed by hand.
    let symbol = prj.pages[pi].symbols.iter().position(|s| ids.contains(&s.id)).unwrap();
    prj.pages[pi].symbols[symbol].function_text = "By hand".into();
    (m.data, m.description) = (data("1.1"), "Contactor, new".into());
    lib.upsert(m.clone());
    assert_eq!(state(&prj, &lib, &b), State::Outdated);
    assert!(in_place(&prj, &lib, &b));
    let done = update(&mut prj, &lib);
    assert_eq!((done.updated, done.data_replaced.len()), (1, 0));
    let b = prj.pages[pi].macro_boxes[0].clone();
    assert_eq!((&b.data, b.description.as_str()), (&data("1.1"), "Contactor, new"));
    assert_eq!(b.items.iter().copied().collect::<BTreeSet<_>>(), ids);
    assert_eq!(prj.pages[pi].symbols[symbol].function_text, "By hand");
    assert_eq!(state(&prj, &lib, &b), State::Current);
    // New content comes with its version.
    m.clip.symbols[0].function_text = "New".into();
    m.data = data("2.0");
    lib.upsert(m);
    assert_eq!(update(&mut prj, &lib).updated, 1);
    assert_eq!(prj.pages[pi].macro_boxes[0].data, data("2.0"));
}

#[test]
fn a_box_placed_before_its_macro_had_a_version_is_not_reported_for_it() {
    let (mut prj, mut lib, pi, mut m) = placed_unit();
    let b = prj.pages[pi].macro_boxes[0].clone();
    // As an older program wrote it, and as it is read again.
    let text = serde_json::to_string(&b).unwrap();
    assert!(["data", "description", "data_typed"].iter().all(|k| !text.contains(&format!("\"{k}\""))), "{text}");
    assert_eq!(serde_json::from_str::<MacroBox>(&text).unwrap(), b);
    m.data = data("1.0");
    lib.upsert(m.clone());
    assert_eq!(state(&prj, &lib, &b), State::Current);
    assert_eq!(update(&mut prj, &lib), Updated::default());
    // The next update gives it the version.
    m.clip.symbols[0].function_text = "New".into();
    lib.upsert(m);
    assert_eq!(update(&mut prj, &lib).updated, 1);
    assert_eq!(prj.pages[pi].macro_boxes[0].data, data("1.0"));
}

#[test]
fn an_update_tells_what_it_replaced_of_the_data_entered_at_a_box() {
    let (mut prj, mut lib, pi, mut m) = placed_unit();
    let id = prj.pages[pi].macro_boxes[0].id;
    set_data(&mut prj, pi, id, data("1.0-x"), "Mine".into()).unwrap();
    let text = serde_json::to_string(&prj.pages[pi].macro_boxes[0]).unwrap();
    assert_eq!(serde_json::from_str::<MacroBox>(&text).unwrap(), prj.pages[pi].macro_boxes[0]);
    m.data = MacroData { version: "2.0".into(), source_project: "Library".into(), ..Default::default() };
    lib.upsert(m.clone());
    let done = update(&mut prj, &lib);
    assert_eq!(done.data_replaced, [Replaced { macro_box: id, data: data("1.0-x"), description: "Mine".into() }]);
    // What the macro does not state stays as it was entered.
    let b = &prj.pages[pi].macro_boxes[0];
    assert_eq!((b.data.version.as_str(), b.data.source_project.as_str(), b.data.reference.as_str(), b.description.as_str()), ("2.0", "Library", "D-17", "Mine"));
    m.data.version = "3.0".into();
    lib.upsert(m);
    assert!(update(&mut prj, &lib).data_replaced.is_empty(), "the version is that of the macro now");
}

#[test]
fn a_box_saved_back_gives_its_macro_what_was_entered_alone() {
    let (mut prj, mut lib, pi, mut m) = placed_unit();
    let id = prj.pages[pi].macro_boxes[0].id;
    (m.data, m.description) = (data("2.0"), "Contactor".into());
    lib.upsert(m);
    // The macro got a version after the box was placed: it keeps it.
    save_to_library(&mut prj, pi, id, &mut lib).unwrap();
    assert_eq!((&lib.get("Unit").unwrap().data, lib.get("Unit").unwrap().description.as_str()), (&data("2.0"), "Contactor"));
    assert_eq!(prj.pages[pi].macro_boxes[0].data, data("2.0"));
    set_data(&mut prj, pi, id, data("2.1"), "Contactor, new".into()).unwrap();
    save_to_library(&mut prj, pi, id, &mut lib).unwrap();
    let b = prj.pages[pi].macro_boxes[0].clone();
    assert_eq!((&lib.get("Unit").unwrap().data, lib.get("Unit").unwrap().description.as_str()), (&data("2.1"), "Contactor, new"));
    assert!(b.data == data("2.1") && b.data_typed.is_empty());
    assert_eq!(state(&prj, &lib, &b), State::Current);
    // A library without the macro gets all the box states.
    let mut other = MacroLibrary::default();
    save_to_library(&mut prj, pi, id, &mut other).unwrap();
    assert_eq!((&other.get("Unit").unwrap().data, other.get("Unit").unwrap().description.as_str()), (&data("2.1"), "Contactor, new"));
}

fn update_scheme(macros: &[&str], pages: &[&str], new_version: bool) -> MacroUpdateScheme {
    let names = |list: &[&str]| list.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    MacroUpdateScheme { name: "S".into(), macros: names(macros), pages: names(pages), new_version }
}

/// Which of the boxes of the project are current, in the order of the pages.
fn current(prj: &Project, lib: &MacroLibrary) -> Vec<bool> {
    all(prj).into_iter().map(|(_, b)| state(prj, lib, b) == State::Current).collect()
}

/// The project of [`setup`] with a page more.
fn two_pages() -> (Project, MacroLibrary) {
    let (mut prj, lib) = setup();
    let id = prj.new_id();
    prj.pages.push(openecraft_core::model::Page::new(id, "100", "Second", openecraft_core::model::PageKind::Schematic));
    (prj, lib)
}

#[test]
fn an_update_by_a_scheme_takes_only_the_chosen_boxes() {
    let (mut start, mut lib) = two_pages();
    let n = start.pages.len();
    let unit = lib.get("Unit").unwrap().clone();
    let drive = Macro { name: "Drive 5".into(), ..unit.clone() };
    lib.upsert(drive.clone());
    for (page, m) in [(n - 2, &unit), (n - 1, &unit), (n - 1, &drive)] {
        place(&mut start, page, m, &BTreeMap::new(), p(100.0, 100.0)).unwrap();
    }
    for m in &mut lib.macros {
        m.clip.symbols[0].function_text = "New".into();
    }
    lib.macros.iter_mut().find(|m| m.name == "Drive 5").unwrap().data.version = "2".into();
    assert_eq!(current(&start, &lib), [false, false, false]);
    let full = start.pages[n - 1].full_name();
    let cases = [
        (update_scheme(&[], &[], false), [true, true, true]),
        // Upper and lower case are the same.
        (update_scheme(&["drive*"], &[], false), [false, false, true]),
        (update_scheme(&["Unit"], &["100"], false), [false, true, false]),
        (update_scheme(&["Unit"], &[&full], false), [false, true, false]),
        (update_scheme(&[], &["9?"], false), [true, false, false]),
        // The other one changed without a version.
        (update_scheme(&[], &[], true), [false, false, true]),
        (update_scheme(&["Unit"], &[], true), [false, false, false]),
        // A macro and a page that are gone.
        (update_scheme(&["Gone"], &[], false), [false, false, false]),
        (update_scheme(&[], &["Gone"], false), [false, false, false]),
    ];
    for (scheme, updated) in cases {
        let mut prj = start.clone();
        let done = update_except(&mut prj, &lib, Choice { name: None, scheme: Some(&scheme) }, &BTreeSet::new());
        assert_eq!(current(&prj, &lib), updated, "{scheme:?}");
        assert_eq!((done.updated, done.held, done.refused.len()), (updated.iter().filter(|u| **u).count(), 0, 0));
        assert!(start.pages.iter().zip(&prj.pages).all(|(a, b)| a == b || done.pages.contains(&a.name)), "{scheme:?}");
    }
    // A macro and a scheme together.
    let mut prj = start.clone();
    update_except(&mut prj, &lib, Choice { name: Some("Unit"), scheme: Some(&update_scheme(&[], &["100"], false)) }, &BTreeSet::new());
    assert_eq!(current(&prj, &lib), [false, true, false]);
    let gone = update_scheme(&["Unit", "Pump*"], &["100", "7777"], false);
    assert_eq!(schemes::unmatched(&start, &gone), ["Pump*", "7777"]);
}

/// F03.1: a page is found by the name the project shows, and by the one with every aspect.
#[test]
fn a_scheme_finds_a_page_by_the_name_without_describing_aspects() {
    let mut prj = demo_project();
    let page = &mut prj.pages[0];
    (page.name, page.function, page.location) = ("777".into(), "F9".into(), "MC".into());
    page.designation.clear();
    prj.structures.describing = vec!["location".into()];
    assert_eq!(prj.page_full_name(&prj.pages[0]), "=F9/777");
    for (name, gone) in [("=F9/777", 0), ("=F9+MC/777", 0), ("+MC/777", 1)] {
        assert_eq!(schemes::unmatched(&prj, &update_scheme(&[], &[name], false)).len(), gone, "{name}");
    }
}

/// The project keeps one macro with parameters of a name, which says what was changed by hand on its boxes: a scheme that
/// would leave a box without it updates none of them.
#[test]
fn a_scheme_does_not_part_the_boxes_of_a_macro_the_project_keeps() {
    let (mut start, mut lib) = two_pages();
    let n = start.pages.len();
    let mut m = lib.get("Unit").unwrap().clone();
    m.parameters = serde_json::from_value(serde_json::json!([{ "name": "size", "default": "1" }])).unwrap();
    for page in [n - 2, n - 1] {
        place(&mut start, page, &m, &BTreeMap::new(), p(100.0, 100.0)).unwrap();
    }
    m.clip.symbols[0].function_text = "New".into();
    lib.upsert(m);
    let update = |prj: &mut Project, scheme: MacroUpdateScheme| update_except(prj, &lib, Choice { name: None, scheme: Some(&scheme) }, &BTreeSet::new());
    let mut prj = start.clone();
    let done = update(&mut prj, update_scheme(&[], &["100"], false));
    assert_eq!((done.updated, done.refused.len()), (0, 1), "{:?}", done.refused);
    assert!(prj.pages == start.pages && prj.component_classes == start.component_classes);
    assert!(all(&prj).iter().all(|(_, b)| origin(&prj, b).is_some()));
    // All of them together are updated, and the project keeps the new macro.
    let done = update(&mut prj, update_scheme(&["unit"], &[], false));
    assert_eq!((done.updated, done.refused.len()), (2, 0));
    assert_eq!(current(&prj, &lib), [true, true]);
    assert!(all(&prj).iter().all(|(_, b)| origin(&prj, b).is_some()));
    // No update asks for the box of a released page.
    let mut prj = start.clone();
    prj.pages[n - 2].locked = true;
    assert_eq!(update(&mut prj, update_scheme(&[], &["100"], false)).updated, 1);
}

#[test]
fn a_scheme_for_some_pages_leaves_the_macros_the_project_keeps() {
    let (kept, new) = (Macro { name: "Drive".into(), ..Default::default() }, Macro { name: "Drive".into(), data: data("2"), ..Default::default() });
    let takes = |scheme: MacroUpdateScheme| Choice { name: None, scheme: Some(&scheme) }.takes_macro(&kept, &new);
    assert!(takes(update_scheme(&[], &[], false)));
    assert!(takes(update_scheme(&[], &[], true)));
    assert!(!takes(update_scheme(&["Pump"], &[], false)));
    assert!(!takes(update_scheme(&[], &["1"], false)));
    // A macro without a version states no other one.
    assert!(!Choice { name: None, scheme: Some(&update_scheme(&[], &[], true)) }.takes_macro(&new, &kept));
}
