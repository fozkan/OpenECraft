use super::*;
use crate::{cells, row_title, rows_in, shipped, target, tree, ViewParams};
use openecraft_core::forms::{ReportColumn, ViewDef};
use openecraft_core::index::Index;
use openecraft_core::model::SymbolInst;
use openecraft_core::sample::demo_project;

/// A shipped view with the columns `names`.
fn view(name: &str, names: &[&str]) -> ViewDef {
    let mut def = shipped().into_iter().find(|v| v.name == name).unwrap();
    def.columns = names.iter().map(|n| ReportColumn { format: n.to_string(), ..Default::default() }).collect();
    def
}

/// The key, the title, the cells and the target of the rows of a view of `prj`.
type Line = (String, String, Vec<String>, Option<(usize, u64)>);

fn lines(prj: &Project, def: &ViewDef) -> Vec<Line> {
    let (an, idx) = (Analysis::build(prj), Index::build(prj));
    let found = rows_in(prj, &idx, Some(&an), def).unwrap();
    assert_eq!(found.error, None);
    let key = |o: &Object| if let Object::Place(k) = o { k.clone() } else { panic!("{o:?}") };
    let out: Vec<Line> = found.rows.iter().map(|r| (key(&r.object), row_title(prj, def, r, false), cells(prj, def, r), target(&idx, &crate::CableWires::new(), r))).collect();
    assert_eq!(out.iter().map(|l| &l.0).collect::<BTreeSet<_>>().len(), out.len(), "every row has a key of its own");
    assert_eq!(tree(prj, def, &found, &ViewParams::default()).unwrap().count, out.len());
    out
}

fn line<'a>(lines: &'a [Line], key: &str) -> &'a Line {
    lines.iter().find(|l| l.0 == key).unwrap_or_else(|| panic!("no {key} in {:?}", lines.iter().map(|l| &l.0).collect::<Vec<_>>()))
}

#[test]
fn a_free_channel_keeps_its_key_when_it_is_placed() {
    let mut prj = demo_project();
    let def = view("plc", &CHANNEL_NAMES);
    let before = lines(&prj, &def);
    let (_, title, cells, place) = line(&before, "plc:-A1:I0.3");
    assert_eq!((title.as_str(), cells[0].as_str(), cells[1].as_str(), *place), ("I0.3  –", "-A1", "I0.3", None));
    let page = prj.pages.iter().position(|p| !p.symbols.is_empty()).unwrap();
    let id = prj.new_id();
    prj.pages[page].symbols.push(SymbolInst { id, sym: "plc_in".into(), tag: "-A1".into(), label: "I0.3".into(), function_text: "Door".into(), ..Default::default() });
    let after = lines(&prj, &def);
    let (_, title, cells, place) = line(&after, "plc:-A1:I0.3");
    assert_eq!((title.as_str(), cells[4].as_str(), cells[5].as_str(), *place), ("I0.3  DI  Door", "DI", "Door", Some((page, id))));
    assert_ne!(cells[8], line(&before, "plc:-A1:I0.3").2[8], "placed");
    assert_eq!(after.len(), before.len());
    // The address again: a row and a key of its own.
    let id = prj.new_id();
    prj.pages[page].symbols.push(SymbolInst { id, sym: "plc_in".into(), tag: "-A1".into(), label: "I0.3".into(), ..Default::default() });
    assert_eq!(line(&lines(&prj, &def), "plc:-A1:I0.3#2").3, Some((page, id)));
}

/// The demo with two stations of a rack each: `-A1` on the first, `-A9` (no channels) on the
/// second, `-A3` (no channels) on none.
fn two_stations() -> Project {
    use openecraft_core::model::plc_hw::{Rack, Station};
    let mut prj = demo_project();
    for (n, (station, rack, card)) in [("S1", "0", "-A1"), ("S2", "1", "-A9")].into_iter().enumerate() {
        let (id, rack_id) = (prj.new_id(), prj.new_id());
        prj.plc.stations.push(Station { id, name: station.into(), racks: vec![Rack { id: rack_id, number: rack.into(), ..Default::default() }], ..Default::default() });
        let c = prj.plc_cards.entry(card.into()).or_default();
        (c.station, c.rack, c.rack_number, c.station_name) = (id, rack_id, String::new(), String::new());
        c.slot = n.to_string();
    }
    prj.plc_cards.entry("-A3".into()).or_default();
    prj
}

#[test]
fn the_channels_know_their_station_and_rack_and_a_card_without_channels_has_a_row() {
    let prj = two_stations();
    let def = view("plc", &CHANNEL_NAMES);
    let found = lines(&prj, &def);
    let at = |i: usize, v: &str| found.iter().filter(|l| l.2[i] == v).count();
    let a1 = found.iter().filter(|l| l.2[0] == "-A1").count();
    assert!(a1 > 1);
    assert_eq!((at(10, "S1"), at(11, "0")), (a1, a1), "every channel of -A1 is on S1, rack 0");
    let (_, title, cells, place) = line(&found, "plc:-A9:");
    assert_eq!((title.as_str(), &cells[10..12], *place), (tr("No channels"), &["S2".to_string(), "1".into()][..], None));
    assert_eq!(&line(&found, "plc:-A3:").2[10..12], ["", ""]);

    let (an, idx) = (Analysis::build(&prj), Index::build(&prj));
    let rows = rows_in(&prj, &idx, Some(&an), &def).unwrap();
    let count = |text: &str| tree(&prj, &def, &rows, &ViewParams { inputs: [("text".to_string(), text.to_string())].into(), ..Default::default() }).unwrap().count;
    assert_eq!(count(""), found.len());
    assert_eq!(count("s2"), 1, "by station");
    assert_eq!(count("-a3"), 1, "by card");
    assert_eq!(count("I0.3"), found.iter().filter(|l| l.2[1].contains("I0.3")).count(), "by address");
    assert!(count("I0.3") >= 1);
}

#[test]
fn a_spare_terminal_and_an_unused_pin_have_keys_of_their_own() {
    let mut prj = demo_project();
    let strip = strips::strip_tags(&prj)[0].clone();
    let label = strips::add_spare(&mut prj, &strip).unwrap();
    let found = lines(&prj, &view("terminal_strips", &TERMINAL_NAMES));
    let (_, title, cells, place) = line(&found, &format!("terminal:{strip}:{label}"));
    assert_eq!((title, &cells[..2], *place), (&tr_fmt!("{} (spare)", label), &[strip, label][..], None));
    assert!(found.iter().any(|l| l.3.is_some()), "placed ones lead to their symbols");

    let page = prj.pages.iter().position(|p| !p.symbols.is_empty()).unwrap();
    let id = prj.new_id();
    prj.pages[page].symbols.push(SymbolInst { id, sym: "plug_m".into(), tag: "-XP9".into(), label: "1".into(), ..Default::default() });
    let part = openecraft_core::parts::Part { number: "T.PLUG2".into(), functions: vec![openecraft_core::parts::FunctionTemplate::new(openecraft_core::parts::FnKind::PlugPin, ""); 2], ..Default::default() };
    prj.parts.push(part);
    prj.devices.entry("-XP9".into()).or_default().parts.push(openecraft_core::parts::PartRef { number: "T.PLUG2".into(), count: 1, ..Default::default() });
    let found = lines(&prj, &view("plugs", &CONTACT_NAMES));
    assert_eq!(line(&found, "pin:-XP9:1").3, Some((page, id)));
    let (_, title, cells, place) = line(&found, "pin:-XP9:2");
    assert_eq!((title, &cells[..3], *place), (&tr_fmt!("{} (unused)", "2"), &["-XP9".to_string(), "2".into(), String::new()][..], None));
}

#[test]
fn the_views_of_channels_and_pins_need_the_analysis() {
    let prj = demo_project();
    let idx = Index::build(&prj);
    for name in ["plc", "plugs"] {
        assert!(crate::needs_analysis(&view(name, &[])));
        assert!(rows_in(&prj, &idx, None, &view(name, &[])).is_err(), "{name}");
    }
    assert!(rows_in(&prj, &idx, None, &view("terminal_strips", &[])).is_ok());
}

#[test]
fn what_is_not_placed_leaves_its_view_when_it_is_placed() {
    let mut prj = demo_project();
    prj.potentials.push(openecraft_core::model::potentials::PotentialDef { name: "+48V".into(), ..Default::default() });
    let def = view("unplaced", &UNPLACED_NAMES);
    assert!(!crate::needs_analysis(&def));
    let before = lines(&prj, &def);
    let (_, title, cells, place) = line(&before, "potential::+48V");
    assert_eq!((title.as_str(), cells[0].as_str(), cells[1].as_str(), cells[3].as_str(), *place), ("+48V", "potential", "", "+48V", None));
    let (_, _, cells, _) = line(&before, "plc:-A1:I0.3");
    assert_eq!((cells[0].as_str(), cells[1].as_str(), cells[4].as_str()), ("plc_channel", "-A1", "plc_in"));
    let kinds: Vec<&str> = before.iter().map(|l| l.2[0].as_str()).collect();
    assert!(kinds.contains(&"function") && kinds.is_sorted_by_key(|k| ["plc_channel", "function", "potential"].iter().position(|o| o == k)));
    let page = prj.pages.iter().position(|p| !p.symbols.is_empty()).unwrap();
    let id = prj.new_id();
    prj.pages[page].symbols.push(SymbolInst { id, sym: "plc_in".into(), tag: "-A1".into(), label: "I0.3".into(), ..Default::default() });
    let after = lines(&prj, &def);
    assert!(after.iter().all(|l| l.0 != "plc:-A1:I0.3"));
    assert_eq!(after.len(), before.len() - 1);
}

#[test]
fn a_function_of_a_part_is_read_from_the_parts_database() {
    use openecraft_core::parts::{FnKind, FunctionTemplate, Part, PartRef};
    let mut prj = demo_project();
    prj.devices.entry("-K99".into()).or_default().parts.push(PartRef { number: "T.RELAY".into(), count: 1, ..Default::default() });
    let mut db = PartsDb::default();
    let has = |db: &PartsDb| unplaced_rows(&prj, Some(db)).iter().find(|u| u.item.tag == "-K99").map(|u| u.object(&mut Keys::default()));
    assert_eq!(has(&db), None);
    db.upsert(Part { number: "T.RELAY".into(), functions: vec![FunctionTemplate::new(FnKind::No, "13 14")], ..Default::default() });
    assert_eq!(has(&db), Some(Object::Place("function:-K99:no 13-14".into())));
}

/// Two pins of a plug wired on both sides, one of them open on its female side.
fn sided() -> Project {
    use openecraft_core::plugs::{add_pins, define, Definition};
    let mut prj = demo_project();
    define(&mut prj, "-XP9", Definition { side: Some(openecraft_core::symbols::PinKind::Pair), ..Default::default() }).unwrap();
    add_pins(&mut prj, "-XP9", &["1".into(), "2".into()], None).unwrap();
    let page = prj.pages.iter().position(|p| !p.symbols.is_empty()).unwrap();
    let id = prj.new_id();
    prj.pages[page].symbols.push(SymbolInst { id, sym: "plug_m".into(), tag: "-XP9".into(), label: "2".into(), function_text: "Valve".into(), ..Default::default() });
    prj.sync_device_ids();
    prj
}

#[test]
fn a_side_of_a_pin_is_a_row_with_the_columns_of_the_view() {
    let prj = sided();
    let def = shipped().into_iter().find(|v| v.name == "plug_sides").unwrap();
    assert_eq!(def.columns.len(), 10);
    let all = lines(&prj, &view("plug_sides", &SIDE_NAMES));
    let (_, title, cells, place) = line(&all, "side:-XP9:2 male");
    assert_eq!((title.as_str(), cells[0].as_str(), cells[1].as_str(), cells[2].as_str(), cells[8].as_str()), ("-XP9:2 (male)", "-XP9", "2", "male", "Valve"));
    assert!(place.is_some());
    let (_, _, open, place) = line(&all, "side:-XP9:2 female");
    assert_eq!((open[2].as_str(), open[8].as_str(), *place), ("female", "", None));
    assert_ne!(open[11], cells[11], "placed");
    // A property of the placed symbol, or of the plug for a side without one.
    let of = lines(&prj, &view("plug_sides", &["function.function_text", "device.tag"]));
    assert_eq!(line(&of, "side:-XP9:2 male").2, ["Valve", "-XP9"]);
    assert_eq!(line(&of, "side:-XP9:1 female").2, ["", "-XP9"]);
}

#[test]
fn a_property_of_a_symbol_is_empty_at_a_side_without_one() {
    use openecraft_core::forms::{LevelKey, ReportSort, ViewLevel};
    use openecraft_core::model::properties::PropDef;
    use openecraft_core::properties::{define, set_value, ObjectClass, PropValue};
    let mut prj = sided();
    define(&mut prj, PropDef { key: "user.tap".into(), name: "Tap".into(), class: ObjectClass::Function, indices: 3, ..Default::default() }).unwrap();
    let id = prj.pages.iter().flat_map(|p| p.symbols.iter()).find(|s| s.tag == "-XP9").unwrap().id;
    set_value(&mut prj, &Object::Function(id), "user.tap[2]", &PropValue::Text("T2".into())).unwrap();
    let formats = ["function.function_text", "tap[2]", "user.tap[2]", "user.tap[ 2 ] & \"/\" & device.tag", "if function.function_text = empty { \"open\" } else { \"used\" }"];
    let mut def = view("plug_sides", &formats);
    // As a level, a sort and an input too, whose failures the view reports (`lines` expects none).
    def.levels = vec![ViewLevel { by: LevelKey::Format("user.tap[2]".into()) }];
    def.sorts = vec![ReportSort { format: "function.function_text".into(), ..Default::default() }];
    def.inputs[0].of.push("function.function_text".into());
    let of = lines(&prj, &def);
    assert_eq!(line(&of, "side:-XP9:2 male").2, ["Valve", "T2", "T2", "T2/-XP9", "used"]);
    for side in ["1 male", "1 female", "2 female"] {
        assert_eq!(line(&of, &format!("side:-XP9:{side}")).2, ["", "", "", "/-XP9", "open"], "{side}");
    }
    // A name no property has stays an error.
    def.columns[0].format = "function.no_such_name".into();
    assert_eq!(line(&lines(&prj, &def), "side:-XP9:1 male").2[0], openecraft_core::block_format::ERROR_TEXT);
}

#[test]
fn the_sides_are_filtered_by_a_stored_filter_the_inputs_and_sorted() {
    let prj = sided();
    let (an, idx) = (Analysis::build(&prj), Index::build(&prj));
    let mut def = view("plug_sides", &["plug.pin", "plug.side"]);
    def.filter = "plug.side = \"female\"".into();
    def.sorts = vec![openecraft_core::forms::ReportSort { format: "plug.pin".into(), descending: true }];
    let found = rows_in(&prj, &idx, Some(&an), &def).unwrap();
    assert_eq!(found.error, None);
    let shown = tree(&prj, &def, &found, &ViewParams { inputs: [("text".to_string(), "xp9".to_string())].into(), ..Default::default() }).unwrap();
    assert_eq!(shown.rows.iter().map(|i| cells(&prj, &def, &found.rows[*i])).collect::<Vec<_>>(), [["2", "female"], ["1", "female"]]);
    // With other names and a property of the format language, as a filter of a dialog writes it.
    def.filter = "contains(lower(plug.function_text), \"valve\") and not plug.side = \"female\" and plug.placed and device.tag = \"-XP9\"".into();
    let found = rows_in(&prj, &idx, Some(&an), &def).unwrap();
    assert_eq!((found.error.as_deref(), found.rows.len()), (None, 1));
}

/// A symbolic address determined by target tracking is shown and found like one entered.
#[test]
fn a_channel_shows_the_symbolic_address_determined() {
    let mut prj = demo_project();
    let def = view("plc", &CHANNEL_NAMES);
    let symbolic = |prj: &Project| lines(prj, &def).into_iter().find(|l| l.2[1] == "I0.0").unwrap().2[9].clone();
    assert_eq!(symbolic(&prj), "");
    openecraft_core::settings::set(&mut prj, openecraft_core::settings::PLC_SYMBOLIC_AUTOMATIC, "true").unwrap();
    assert!(symbolic(&prj).ends_with("-B1"));
}

/// The terminals of a block that are on no page yet are listed one by one, each to place as itself.
#[test]
fn unplaced_terminals_of_a_block_are_listed_by_themselves() {
    let mut prj = openecraft_core::sample::demo_project();
    openecraft_core::terminal_gen::generate(&mut prj, "-X90", &openecraft_core::terminal_gen::Pattern::read("1, 1PE", 1, false).unwrap()).unwrap();
    let ids: Vec<u64> = strips::unplaced_terminals(&prj, "-X90").iter().map(|t| t.id).collect();
    let rows = |prj: &Project| strip_terminals(prj).into_iter().filter(|t| t.strip == "-X90").map(|t| (t.levels, t.stored, t.place)).collect::<Vec<_>>();
    assert_eq!(rows(&prj), [("1".to_string(), Some((ids[0], "term")), None), ("1PE".to_string(), Some((ids[1], "term_pe")), None)]);
    let placed = prj.take_unplaced(ids[1]).unwrap();
    let page = prj.pages.iter().position(|p| prj.analysed(p)).unwrap();
    prj.pages[page].symbols.push(placed);
    assert_eq!(rows(&prj), [("1PE".to_string(), None, Some((page, ids[1]))), ("1".to_string(), Some((ids[0], "term")), None)]);
}
