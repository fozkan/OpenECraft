use openecraft_core::sizing::*;
// uses of the module
use openecraft_core::model::*;
use openecraft_core::units::{check_rating, parse_current, parse_voltage};
use openecraft_core::netlist::Netlist;
use openecraft_core::parts::{FnKind, Part};
use std::collections::BTreeSet;
use openecraft_core::geom::p;
use openecraft_core::parts::{FunctionTemplate, PartRef};
use openecraft_core::analysis::Analysis;
use openecraft_core::issue::Severity;
use openecraft_core::shortcircuit::rated_bars;

pub(crate) fn sym(prj: &mut Project, key: &str, x: f32, y: f32, tag: &str, label: &str) {
    let def = prj.symbol(key).unwrap();
    let id = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst {
        id,
        sym: key.into(),
        pos: p(x, y),
        tag: tag.into(),
        label: label.into(),
        pins: def.pins.iter().map(|x| x.label.to_string()).collect(),
        ..Default::default()
    });
}

pub(crate) fn wire(prj: &mut Project, x1: f32, y1: f32, x2: f32, y2: f32, cs: &str) -> u64 {
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a: p(x1, y1), b: p(x2, y2), cross_section: cs.into(), ..Default::default() });
    id
}

pub(crate) fn assign(prj: &mut Project, tag: &str, number: &str, kind: FnKind, pins: &str, current: &str, voltage: &str) {
    let part = Part {
        number: number.into(),
        current: current.into(),
        voltage: voltage.into(),
        functions: vec![FunctionTemplate::new(kind, pins)],
        ..Default::default()
    };
    prj.devices.entry(tag.into()).or_default().parts.push(PartRef { number: number.into(), count: 1, total:false, ..Default::default() });
    prj.parts.push(part);
}

/// L1 → -F1 (1/2) → -K1 main contact (1/2) → lamp -P1.
pub(crate) fn circuit(cs_feed: &str, cs_load: &str, breaker: &str) -> (Project, u64, u64) {
    let mut prj = Project::default();
    sym(&mut prj, "pot_l1", 100.0, 76.0, "", "L1");
    wire(&mut prj, 100.0, 80.0, 100.0, 96.0, "2.5 mm²");
    sym(&mut prj, "cb1", 100.0, 100.0, "-F1", "");
    let feed = wire(&mut prj, 100.0, 104.0, 100.0, 116.0, cs_feed);
    sym(&mut prj, "main1", 100.0, 120.0, "-K1", "");
    let load = wire(&mut prj, 100.0, 124.0, 100.0, 136.0, cs_load);
    sym(&mut prj, "lamp", 100.0, 140.0, "-P1", "");
    assign(&mut prj, "-F1", "ACME.MCB", FnKind::Breaker1, "1 2", breaker, "");
    (prj, feed, load)
}

#[test]
fn rated_currents_and_voltages_are_read_from_the_parts() {
    assert_eq!(parse_current("16 A"), Some(16.0));
    assert_eq!(parse_current("2.5 - 4 A"), Some(4.0));
    assert_eq!(parse_current("9 A (AC-3)"), Some(9.0));
    assert_eq!(parse_current("6,3A"), Some(6.3));
    assert_eq!(parse_current("0.75 kW"), None);
    for (text, amps) in [("800 mA", 0.8), ("800mA", 0.8), ("0,5 mA", 0.0005), ("1 500 mA", 1.5), ("0.02 kA", 20.0), ("400 - 800 mA", 0.8), ("400 mA - 800 mA", 0.8), ("0.4...1.6 kA", 1600.0)] {
        assert_eq!(parse_current(text), Some(amps), "{text}");
        assert!(check_rating("part.current", text).is_ok(), "{text}");
    }
    // A residual current or a breaking capacity beside the rated current is not taken for it.
    for (text, amps) in [("16 A, 10 kA", Some(16.0)), ("40 A / 30 mA", Some(40.0)), ("63 A - 10 kA", Some(63.0)), ("C16, 30 mA", None), ("30 mA, C16", None), ("B16 6 kA", None), ("16 / 30 mA", None)] {
        assert_eq!(parse_current(text), amps, "{text}");
    }
    // A decimal or a group of thousands: the languages differ.
    assert_eq!([parse_current("1,500 mA"), parse_current("1.500 mA"), parse_current("800 mAh"), parse_current("-800 mA")], [None; 4]);
    assert_eq!(parse_voltage("400 V AC"), Some(400.0));
    assert_eq!(parse_voltage("230 V AC / 24 V DC"), Some(230.0));
    assert_eq!(parse_voltage("0.75 kW"), None);
    for text in ["-48 V DC", "- 48 V", "\u{2212}48 V DC", "DC -48 V", "(-48 V)"] {
        assert_eq!(parse_voltage(text), Some(-48.0), "{text}");
    }
    // A hyphen or a tolerance is no sign.
    for text in ["+48 V", "DC-48 V", "DC - 48 V", "\u{b1}48 V", "+/-48 V", "+/- 48 V"] {
        assert_eq!(parse_voltage(text), Some(48.0), "{text}");
    }
    assert!(check_rating("part.voltage", "-48 V DC").is_ok());
}

#[test]
fn a_rating_typed_for_a_part_must_be_one_the_sizing_reads() {
    assert!(check_rating("part.current", "16 A").is_ok());
    assert!(check_rating("part.current", "16").is_err());
    assert!(check_rating("part.voltage", "400 V AC").is_ok());
    assert!(check_rating("part.voltage", "").is_ok());
    assert!(check_rating("part.voltage", "400").is_err());
    // Voltages written with a slash have the unit after the last number.
    for text in ["400/690 V", "230/400 V AC", "450/750 V", "230 V AC / 24 V DC"] {
        assert!(check_rating("part.voltage", text).is_ok(), "{text}");
    }
    assert!(check_rating("part.voltage", "400/690").is_err());
}

#[test]
fn ampacity_table() {
    assert_eq!(ampacity(1.5), Some(13.5));
    assert_eq!(ampacity(2.5), Some(18.3));
    assert_eq!(ampacity(3.0), Some(18.3));
    assert!((ampacity(0.5).unwrap() - 7.6 * 0.5 / 0.75).abs() < 1e-4);
    assert_eq!(ampacity(50.0), Some(117.0));
    assert_eq!(ampacity(150.0), None);
}

#[test]
fn the_supply_side_and_other_protective_devices_end_the_protected_circuit() {
    let (mut prj, _, _) = circuit("2.5 mm²", "2.5 mm²", "16 A");
    // The feed of the breaker (line side) is thin but not protected by it.
    prj.pages[0].wires[0].cross_section = "0.75 mm²".into();
    // A second, smaller breaker behind the lamp branch: its load side is its own.
    sym(&mut prj, "cb1", 140.0, 120.0, "-F2", "");
    wire(&mut prj, 100.0, 110.0, 140.0, 110.0, "2.5 mm²");
    wire(&mut prj, 140.0, 110.0, 140.0, 116.0, "2.5 mm²");
    wire(&mut prj, 140.0, 124.0, 140.0, 136.0, "0.75 mm²");
    assign(&mut prj, "-F2", "ACME.MCB2", FnKind::Breaker1, "1 2", "6 A", "");
    let o = overloads(&prj, &Netlist::build(&prj, true), &Netlist::build(&prj, false));
    assert!(o.is_empty(), "{o:?}");
}

#[test]
fn fuse_switches_protect_with_their_fuse_links() {
    // A fuse switch disconnector for 160 A with 63 A fuse links protects at 63 A.
    let (mut prj, _, _) = circuit("16 mm²", "16 mm²", "160 A");
    assert_eq!(protective_current(&prj, "-F1"), Some(160.0));
    prj.parts.push(Part { number: "ACME.NH00-63".into(), subgroup: FUSE_LINK.into(), current: "63 A".into(), ..Default::default() });
    prj.devices.get_mut("-F1").unwrap().parts.push(PartRef { number: "ACME.NH00-63".into(), count: 3, total:false, ..Default::default() });
    assert_eq!(protective_current(&prj, "-F1"), Some(63.0));
    assert_eq!(openecraft_core::protection::of_device(&prj, "-F1").map(|p| p.rated), Some(63.0));
    let o = overloads(&prj, &Netlist::build(&prj, true), &Netlist::build(&prj, false));
    assert_eq!(o.iter().map(|o| o.rated).collect::<Vec<_>>(), [63.0, 63.0], "16 mm² carry 60 A");
}

#[test]
fn wires_behind_protective_devices_are_sized() {
    let (mut prj, feed, load) = circuit("1.5 mm²", "0.75 mm²", "16 A");
    assert_eq!(cross_section_for(&prj, 16.0), Some(1.5 + 1.0));
    assert_eq!(cross_section_for(&prj, 500.0), None);
    assert_eq!(size_wires(&mut prj, rated_bars), 2);
    let cs = |id: u64| prj.pages[0].wires.iter().find(|w| w.id == id).unwrap().cross_section.clone();
    assert_eq!((cs(feed), cs(load)), ("2.5 mm²".to_string(), "2.5 mm²".to_string()));
    assert!(overloads(&prj, &Netlist::build(&prj, true), &Netlist::build(&prj, false)).is_empty());
    assert_eq!(size_wires(&mut prj, rated_bars), 0, "nothing left to change");
}

#[test]
fn meters_are_no_loads_of_their_cable() {
    let mut prj = Project::new_default();
    for (i, x) in [100.0, 108.0, 116.0].into_iter().enumerate() {
        wire(&mut prj, x, 104.0, x, 196.0, "");
        prj.pages[0].wires.last_mut().unwrap().cable = "-W1".into();
        prj.pages[0].wires.last_mut().unwrap().core = ["BN", "BK", "GY"][i].into();
    }
    sym(&mut prj, "kwh3", 100.0, 88.0, "-P1", "");
    sym(&mut prj, "motor3", 100.0, 200.0, "-M1", "");
    assign(&mut prj, "-P1", "ACME.METER", FnKind::Meter, "1 3 5 N 2 4 6 N'", "80 A", "400 V");
    assign(&mut prj, "-M1", "ACME.MOT", FnKind::Motor3, "U1 V1 W1 PE", "1.9 A", "400 V");
    prj.cables.push(Cable { id: 900, tag: "-W1".into(), cores: "BN BK GY GNYE".into(), cross_section: "1.5 mm²".into(), length: 10.0, ..Default::default() });
    let an = Analysis::build(&prj);
    let d = cable_drops(&prj, &an.connections);
    assert_eq!((d[0].load.as_str(), d[0].current), ("-M1", Some(1.9)));
}

/// L1 → -F1 (63 A) → `tap` → -F2 (`smaller`) → 1.5 mm² → lamp -P1.
fn tap(tap: &str, smaller: &str) -> Project {
    let mut prj = Project::default();
    sym(&mut prj, "pot_l1", 100.0, 76.0, "", "L1");
    wire(&mut prj, 100.0, 80.0, 100.0, 96.0, "16 mm²");
    sym(&mut prj, "cb1", 100.0, 100.0, "-F1", "");
    wire(&mut prj, 100.0, 104.0, 100.0, 116.0, tap);
    sym(&mut prj, "cb1", 100.0, 120.0, "-F2", "");
    wire(&mut prj, 100.0, 124.0, 100.0, 136.0, "1.5 mm²");
    sym(&mut prj, "lamp", 100.0, 140.0, "-P1", "");
    assign(&mut prj, "-F1", "ACME.MCB63", FnKind::Breaker1, "1 2", "63 A", "");
    assign(&mut prj, "-F2", "ACME.MCB", FnKind::Breaker1, "1 2", smaller, "");
    prj
}

fn overloaded_by(prj: &Project) -> Vec<String> {
    overloads(prj, &Netlist::build(prj, true), &Netlist::build(prj, false)).into_iter().map(|o| o.device).collect()
}

#[test]
fn a_tap_to_a_smaller_protective_device_is_protected_at_its_end() {
    // 1.5 mm² behind 63 A, ending at a breaker of 10 A (IEC 60364-4-43, 433.2.2).
    assert!(overloaded_by(&tap("1.5 mm²", "10 A")).is_empty());
    // A breaker of 16 A does not protect 13.5 A.
    assert_eq!(overloaded_by(&tap("1.5 mm²", "16 A")), ["-F1", "-F2"]);
    // A tap that feeds a contactor too is not protected by the breaker at its end.
    let mut prj = tap("1.5 mm²", "10 A");
    wire(&mut prj, 100.0, 110.0, 140.0, 110.0, "1.5 mm²");
    wire(&mut prj, 140.0, 110.0, 140.0, 116.0, "1.5 mm²");
    sym(&mut prj, "main1", 140.0, 120.0, "-K1", "");
    assert!(overloaded_by(&prj).iter().any(|d| d == "-F1"), "{:?}", overloaded_by(&prj));
}

#[test]
fn a_device_fed_at_its_even_connection_points_protects_its_odd_ones() {
    // The breaker turned over: the supply comes to 2 at the top, the tap leaves at 1.
    let mut prj = tap("1.5 mm²", "16 A");
    let f1 = prj.pages[0].symbols.iter_mut().find(|s| s.tag == "-F1").unwrap();
    f1.pins = vec!["2".into(), "1".into()];
    let id = f1.id;
    let nl = Netlist::build(&prj, true);
    let turned = fed_at_even(&prj, &nl);
    assert_eq!(turned.at_even(), &BTreeSet::from([id]));
    let (f1, f2) = (&prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap(), prj.pages[0].symbols.iter().find(|s| s.tag == "-F2").unwrap());
    assert_eq!((on_line_side(f1, 0, &turned), on_line_side(f1, 1, &turned)), (Some(true), Some(false)));
    assert_eq!((on_line_side(f2, 0, &turned), on_line_side(f2, 1, &turned)), (Some(true), Some(false)));
    // The tap behind it is protected by it and ends at the breaker of 16 A.
    let sym = prj.pages[0].symbols.iter().position(|s| s.id == id).unwrap();
    assert!(protected_nets(&prj, &nl, 0, sym, &turned).contains(&nl.pin_net[&(id, 1)]));
    assert_eq!(overloaded_by(&prj), ["-F1", "-F2"]);
    assert!(overloaded_by(&tap("1.5 mm²", "10 A")).is_empty());
    // Fed at 1 again, nothing is turned.
    let prj = tap("1.5 mm²", "16 A");
    assert!(fed_at_even(&prj, &Netlist::build(&prj, true)).at_even().is_empty());
}

#[test]
fn the_primary_of_a_current_transformer_passes_the_current() {
    let prj = Project::default();
    let ct = SymbolInst { sym: "ct".into(), pins: ["P1", "P2", "S1", "S2"].map(String::from).to_vec(), ..Default::default() };
    assert_eq!((primary_partner(&prj, &ct, 0), primary_partner(&prj, &ct, 1), primary_partner(&prj, &ct, 2)), (Some(1), Some(0), None));
    let cb = SymbolInst { sym: "cb1".into(), pins: vec!["1".into(), "2".into()], ..Default::default() };
    assert_eq!(primary_partner(&prj, &cb, 0), None);
    // A copy of the symbol passes it too, one drawn with the secondary alone does not.
    let mut own = Project::default();
    let mut copy = openecraft_core::symlib::from_def(&own.symbol("ct").unwrap(), &own.symbols);
    let placed = SymbolInst { sym: copy.key.clone(), ..ct.clone() };
    own.symbols.push(copy.clone());
    assert_eq!(primary_partner(&own, &placed, 0), Some(1));
    copy.pins.drain(..2);
    let mut own = Project::default();
    own.symbols.push(copy);
    let placed = SymbolInst { pins: vec!["S1".into(), "S2".into()], ..placed };
    assert_eq!((own.symbol_kind(&placed.sym), primary_partner(&own, &placed, 0)), (Some(FnKind::CurrentTransformer), None));
    // The conductor behind the transformer is protected by the breaker before it.
    let (mut prj, _, _) = circuit("2.5 mm²", "2.5 mm²", "16 A");
    sym(&mut prj, "ct", 160.0, 120.0, "-T1", "");
    wire(&mut prj, 100.0, 110.0, 160.0, 110.0, "2.5 mm²");
    wire(&mut prj, 160.0, 110.0, 160.0, 112.0, "2.5 mm²");
    let behind = wire(&mut prj, 160.0, 128.0, 160.0, 140.0, "1.5 mm²");
    sym(&mut prj, "lamp", 160.0, 144.0, "-P2", "");
    let o = overloads(&prj, &Netlist::build(&prj, true), &Netlist::build(&prj, false));
    assert_eq!(o.iter().map(|o| (o.device.as_str(), o.target.1)).collect::<Vec<_>>(), [("-F1", behind)]);
}

/// Plan 2.29, PR 3b-2: a wire whose connection a core row carries keeps the cross-section of its
/// cable, also where it names none.
#[test]
fn wires_of_a_core_row_keep_their_cross_section() {
    let (mut prj, _, load) = circuit("1.5 mm²", "0.75 mm²", "16 A");
    prj.cables.push(Cable { id: 900, tag: "-W1".into(), cores: "1 2".into(), ..Default::default() });
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let key = openecraft_core::netlist::connections(&prj, &nl, &open).into_iter().find(|c| c.wires.iter().any(|w| w.1 == load)).unwrap().key;
    prj.cables[0].core_row_mut("1", || 901).unwrap().connection = Some(key);
    assert_eq!(size_wires(&mut prj, rated_bars), 1);
    assert_eq!(prj.pages[0].wires.iter().find(|w| w.id == load).unwrap().cross_section, "0.75 mm²");
}

#[test]
fn a_fuse_switch_with_solid_links_only_isolates() {
    // The isolation before the transformers of a metering: solid links, no fuses.
    let (mut prj, _, _) = circuit("16 mm²", "16 mm²", "160 A");
    prj.parts.push(Part { number: "ACME.NH-LINK".into(), subgroup: SOLID_LINK.into(), ..Default::default() });
    prj.devices.get_mut("-F1").unwrap().parts.push(PartRef { number: "ACME.NH-LINK".into(), count: 3, total:false, ..Default::default() });
    assert!(isolates_only(&prj, "-F1"));
    assert_eq!(protective_current(&prj, "-F1"), None);
    assert!(openecraft_core::protection::of_device(&prj, "-F1").is_none());
    let o = overloads(&prj, &Netlist::build(&prj, true), &Netlist::build(&prj, false));
    assert!(o.is_empty(), "nothing is protected by solid links: {o:?}");
}

#[test]
fn a_part_without_function_templates_protects_by_the_symbol_of_its_device() {
    // Parts of the EPLAN Data Portal come without function templates: the breaker's part
    // still states the rated current, and the device is drawn with a breaker symbol.
    let (mut prj, feed, _) = circuit("1.5 mm²", "1.5 mm²", "16 A");
    prj.parts[0].functions.clear();
    assert_eq!(protective_current(&prj, "-F1"), Some(16.0));
    assert_eq!(openecraft_core::protection::of_device(&prj, "-F1").map(|p| p.rated), Some(16.0));
    assert_eq!(size_wires(&mut prj, rated_bars), 2);
    assert_eq!(prj.pages[0].wires.iter().find(|w| w.id == feed).unwrap().cross_section, "2.5 mm²");
    // A part whose templates name another function does not protect.
    prj.parts[0].functions = vec![FunctionTemplate::new(FnKind::No, "13 14")];
    assert_eq!(protective_current(&prj, "-F1"), None);
}

/// A device `tag` drawn with `symbol`, with `parts` as (number, current, template,
/// accessory) in this order.
fn device(symbol: &str, tag: &str, parts: &[(&str, &str, Option<FnKind>, bool)]) -> Project {
    let mut prj = Project::default();
    sym(&mut prj, symbol, 100.0, 100.0, tag, "");
    for (number, current, kind, accessory) in parts {
        let functions = kind.map(|k| vec![FunctionTemplate::new(k, "1 2")]).unwrap_or_default();
        prj.parts.push(Part { number: (*number).into(), current: (*current).into(), functions, accessory: *accessory, ..Default::default() });
        prj.devices.entry(tag.into()).or_default().parts.push(PartRef { number: (*number).into(), count: 1, total: false, ..Default::default() });
    }
    prj
}

#[test]
fn an_auxiliary_switch_without_templates_does_not_protect() {
    // A motor protection switch of the Data Portal with its auxiliary switch, neither
    // with function templates: the main part protects, at its setting range.
    let prj = device("mps3", "-Q1", &[("PORTAL.MPS", "1.6 - 2.5 A", None, false), ("PORTAL.AUX", "6 A", None, false)]);
    assert_eq!(protective_current(&prj, "-Q1"), Some(2.5));
    let p = openecraft_core::protection::of_device(&prj, "-Q1").unwrap();
    assert_eq!((p.part.as_str(), p.rated), ("PORTAL.MPS", 2.5));
    // An accessory listed first is passed over.
    let prj = device("mps3", "-Q1", &[("PORTAL.AUX", "6 A", None, true), ("PORTAL.MPS", "1.6 - 2.5 A", None, false)]);
    assert_eq!(protective_current(&prj, "-Q1"), Some(2.5));
    assert_eq!(openecraft_core::protection::of_device(&prj, "-Q1").unwrap().part, "PORTAL.MPS");
}

#[test]
fn the_part_with_the_main_role_protects_whatever_its_place() {
    // The breaker was removed and added again: it stands behind its auxiliary contact,
    // which has no rated current, and is still the main part (#1842).
    let mut prj = device("cb1", "-F1", &[("PORTAL.AUX", "", None, false), ("PORTAL.MCB", "16 A", None, false)]);
    prj.devices.get_mut("-F1").unwrap().parts[0].role = openecraft_parts::PartRole::Further;
    assert_eq!(protective_current(&prj, "-F1"), Some(16.0));
    assert_eq!(openecraft_core::protection::of_device(&prj, "-F1").unwrap().part, "PORTAL.MCB");
}

#[test]
fn a_part_with_a_protective_template_wins_over_parts_without_templates() {
    // A circuit breaker with its template and a busbar accessory of the Data Portal
    // without one, listed first: 16 A as before, not the 63 A of the accessory.
    let prj = device("cb1", "-F1", &[("PORTAL.BUSBAR", "63 A", None, false), ("ACME.MCB", "16 A", Some(FnKind::Breaker1), false)]);
    assert_eq!(protective_current(&prj, "-F1"), Some(16.0));
    let p = openecraft_core::protection::of_device(&prj, "-F1").unwrap();
    assert_eq!((p.part.as_str(), p.rated), ("ACME.MCB", 16.0));
}

#[test]
fn a_fuse_base_without_templates_is_left_to_its_links() {
    // An NH fuse base of the Data Portal with its gG links, none with templates nor with
    // the subgroups of the catalog: the links cannot be told from the base, so the device
    // gives no rating rather than the 400 A of the base; with solid links it is no
    // 630 A protective device either.
    for link in ["250 A", "630 A"] {
        let prj = device("fuse3", "-F1", &[("PORTAL.NH-BASE", "400 A", None, false), ("PORTAL.NH-LINK", link, None, false)]);
        assert_eq!(protective_current(&prj, "-F1"), None, "{link}");
        assert!(openecraft_core::protection::of_device(&prj, "-F1").is_none(), "{link}");
    }
}

#[test]
fn the_characteristic_of_a_part_without_templates_is_read() {
    let mut prj = device("cb1", "-F1", &[("PORTAL.MCB", "10 A", None, false), ("PORTAL.AUX", "6 A", None, false)]);
    prj.parts[0].tech_data = "Characteristic: B".into();
    prj.parts[1].tech_data = "Characteristic: D".into();
    assert_eq!(openecraft_core::protection::stated_characteristic(&prj, "-F1"), Some(openecraft_core::protection::Characteristic::B));
    assert_eq!(openecraft_core::protection::of_device(&prj, "-F1").map(|p| p.characteristic), Some(openecraft_core::protection::Characteristic::B));
}

/// L1 → -F1 (63 A) → 16 mm² → -K1, with a tap of `cs` to `load` off the middle of it. `first`: the
/// tap is drawn before the thick wires.
fn branch(cs: &str, load: (&str, &str), first: bool) -> (Project, u64) {
    let mut prj = Project::default();
    sym(&mut prj, "pot_l1", 100.0, 76.0, "", "L1");
    wire(&mut prj, 100.0, 80.0, 100.0, 96.0, "16 mm²");
    sym(&mut prj, "cb1", 100.0, 100.0, "-F1", "");
    let mut thin = 0;
    for tap in [first, !first] {
        if tap {
            thin = wire(&mut prj, 100.0, 110.0, 140.0, 110.0, cs);
            wire(&mut prj, 140.0, 110.0, 140.0, 116.0, cs);
        } else {
            wire(&mut prj, 100.0, 104.0, 100.0, 110.0, "16 mm²");
            wire(&mut prj, 100.0, 110.0, 100.0, 116.0, "16 mm²");
        }
    }
    sym(&mut prj, "main1", 100.0, 120.0, "-K1", "");
    sym(&mut prj, load.0, 140.0, 120.0, load.1, "");
    assign(&mut prj, "-F1", "ACME.MCB63", FnKind::Breaker1, "1 2", "63 A", "");
    prj.electrical.conditions.ambient = 35.0;
    (prj, thin)
}

fn thin_wires(prj: &Project) -> Vec<Overload> {
    overloads(prj, &Netlist::build(prj, true), &Netlist::build(prj, false))
}

#[test]
fn a_thin_tap_is_found_in_whatever_order_it_is_drawn() {
    for first in [true, false] {
        let (mut prj, thin) = branch("1.5 mm²", ("lamp", "-P1"), first);
        let o = thin_wires(&prj);
        assert_eq!(o.len(), 1, "{first}: {o:?}");
        assert_eq!((o[0].cross_section.as_str(), o[0].target.1, o[0].wires.len()), ("1.5 mm²", thin, 2), "{first}");
        // Only the wires that carry too little are changed: the thick ones stay.
        prj.pages[0].wires[0].cross_section = "50 mm²".into();
        let kept: Vec<(u64, String)> = prj.pages[0].wires.iter().filter(|w| w.cross_section != "1.5 mm²").map(|w| (w.id, w.cross_section.clone())).collect();
        assert_eq!(size_wires(&mut prj, rated_bars), 2);
        assert!(kept.iter().all(|(id, cs)| prj.pages[0].wires.iter().any(|w| w.id == *id && w.cross_section == *cs)));
        assert!(thin_wires(&prj).is_empty());
    }
}

#[test]
fn a_tap_is_protected_by_the_device_it_leads_to_not_by_that_of_another_branch() {
    for first in [true, false] {
        // To a breaker of 10 A: protected at its end, beside the contactor on the thick wire.
        let (mut prj, _) = branch("1.5 mm²", ("cb1", "-F2"), first);
        assign(&mut prj, "-F2", "ACME.MCB", FnKind::Breaker1, "1 2", "10 A", "");
        assert!(thin_wires(&prj).is_empty(), "{first}: {:?}", thin_wires(&prj));
        // A lamp on the thin tap, the breaker of 10 A on the thick wire instead of the contactor.
        let (mut prj, thin) = branch("1.5 mm²", ("lamp", "-P1"), first);
        let k1 = prj.pages[0].symbols.iter_mut().find(|s| s.tag == "-K1").unwrap();
        (k1.sym, k1.tag) = ("cb1".into(), "-F2".into());
        assign(&mut prj, "-F2", "ACME.MCB", FnKind::Breaker1, "1 2", "10 A", "");
        assert_eq!(thin_wires(&prj).iter().map(|o| o.target.1).collect::<Vec<_>>(), [thin], "{first}");
    }
}

#[test]
fn a_tap_to_a_surge_arrester_alone_carries_no_load_current() {
    for first in [true, false] {
        let (mut prj, thin) = branch("1.5 mm²", ("spd", "-F9"), first);
        assert!(thin_wires(&prj).is_empty(), "{first}: {:?}", thin_wires(&prj));
        assert_eq!(size_wires(&mut prj, rated_bars), 0);
        // A lamp on the same tap draws one.
        wire(&mut prj, 140.0, 110.0, 180.0, 110.0, "16 mm²");
        wire(&mut prj, 180.0, 110.0, 180.0, 116.0, "16 mm²");
        sym(&mut prj, "lamp", 180.0, 120.0, "-P1", "");
        assert_eq!(thin_wires(&prj).iter().map(|o| (o.target.1, o.wires.len())).collect::<Vec<_>>(), [(thin, 1)], "{first}");
    }
}

#[test]
fn the_cores_of_a_cable_count_with_their_own_cross_section() {
    // The feed is 16 mm²; the wire to the lamp is a core of 1.5 mm² in a cable of 16 mm².
    let (mut prj, _, load) = circuit("16 mm²", "", "50 A");
    prj.cables.push(Cable { id: 900, tag: "-W1".into(), cores: "1 2".into(), cross_section: "16 mm²".into(), ..Default::default() });
    let w = prj.pages[0].wires.iter_mut().find(|w| w.id == load).unwrap();
    (w.cable, w.core) = ("-W1".into(), "1".into());
    assert!(thin_wires(&prj).is_empty());
    prj.cables[0].core_row_mut("1", || 901).unwrap().cross_section = "1.5 mm²".into();
    assert_eq!(thin_wires(&prj).iter().map(|o| (o.target.1, o.cross_section.as_str())).collect::<Vec<_>>(), [(load, "1.5 mm²")]);
}

/// What the check finds of the wires and cables, without notes.
fn findings(prj: &Project) -> BTreeSet<String> {
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    problems(prj, &nl, &open, &openecraft_core::netlist::connections(prj, &nl, &open), &rated_bars(prj, &nl)).into_iter().filter(|i| i.severity != Severity::Info).map(|i| i.message()).collect()
}

/// The supply busbar 30 x 10 mm of the example behind the 315 A fuses, made of a part with the technical data.
fn on_bars(tech_data: &str) -> Project {
    let mut prj = openecraft_core::sample::example("industrial_main_distribution").unwrap();
    let nl = Netlist::build(&prj, true);
    let u = openecraft_core::panel::busbars::uses(&prj, &nl).into_iter().find(|u| u.devices.iter().any(|d| d == "=MS+HV1-F10")).unwrap();
    prj.layout.enclosures[u.enclosure].items.iter_mut().find(|i| i.id == u.busbar).unwrap().part = "ACME.BB".into();
    prj.parts.push(Part { number: "ACME.BB".into(), subgroup: "Busbar system".into(), tech_data: tech_data.into(), ..Default::default() });
    prj
}

#[test]
fn a_busbar_carries_the_rated_current_of_its_part() {
    let size = "Bars: 3\nBar: Cu 30 x 10 mm\nCentre distance: 185 mm";
    let of_fuse = |prj: &Project| findings(prj).into_iter().filter(|m| m.contains("=GRID+HAK1-F1")).collect::<Vec<_>>();
    assert_eq!(of_fuse(&on_bars(&format!("{size}\nRated current: 315 A"))), [""; 0]);
    let mut weak = on_bars(&format!("{size}\nRated current: 200 A"));
    assert_eq!(of_fuse(&weak), ["Cross-section 300 mm² carries 200.0 A, less than the 315 A of =GRID+HAK1-F1 (rated current of the busbar ACME.BB)"]);
    // No other cross-section makes the bar carry more.
    let drawn = |prj: &Project| prj.pages.iter().flat_map(|p| &p.wires).filter(|w| w.cross_section == "300 mm²").count();
    let before = drawn(&weak);
    size_wires(&mut weak, rated_bars);
    assert_eq!(drawn(&weak), before);
    // What the part does not state stays a gap.
    for data in [size, "Bars: 3\nRated current: 800 A"] {
        assert_eq!(of_fuse(&on_bars(data)).first().map(String::as_str), Some("=GRID+HAK1-F1: not verified, the part data of the busbar ACME.BB behind it lacks the rated current or the bar size"), "{data}");
    }
    // A wire type makes it a wire.
    weak.pages.iter_mut().flat_map(|p| &mut p.wires).filter(|w| w.cross_section == "300 mm²").for_each(|w| w.wire_type = "NSGAFÖU".into());
    assert_eq!(of_fuse(&weak), [""; 0]);
}

/// 240 mm² of aluminium carry 233 A at 40 °C, of copper 300 A.
#[test]
fn a_cable_of_aluminium_counts_as_aluminium() {
    let (mut prj, _, load) = circuit("300 mm²", "", "250 A");
    prj.cables.push(Cable { id: 900, tag: "-W1".into(), cores: "1 2".into(), cross_section: "240 mm²".into(), ..Default::default() });
    let w = prj.pages[0].wires.iter_mut().find(|w| w.id == load).unwrap();
    (w.cable, w.core) = ("-W1".into(), "1".into());
    assert!(thin_wires(&prj).is_empty());
    prj.cables[0].values.insert("cable.conductor_material".into(), "Aluminium".into());
    let thin = thin_wires(&prj);
    assert_eq!(thin.iter().map(|o| (o.target.1, o.ampacity.round())).collect::<Vec<_>>(), [(load, 233.0)]);
    assert_eq!(thin[0].basis, "IEC 60364-5-52, table B.52.4, installation method B1, Aluminium × 0.87");
}

#[test]
fn a_cross_section_the_table_does_not_have_is_not_verified() {
    let messages = |cs: &str, breaker: &str| -> Vec<(Severity, String)> {
        let (prj, _, _) = circuit(cs, cs, breaker);
        let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
        problems(&prj, &nl, &open, &openecraft_core::netlist::connections(&prj, &nl, &open), &[]).into_iter().filter(|i| i.severity != Severity::Info).map(|i| (i.severity, i.message())).collect::<BTreeSet<_>>().into_iter().collect()
    };
    let not = |text: &str| (Severity::Warning, format!("-F1: not verified, {text}"));
    assert!(messages("300 mm²", "160 A").is_empty());
    // Above 120 mm² the table of IEC 60364-5-52 counts, at 40 °C.
    assert!(messages("300 mm²", "320 A").is_empty());
    let source = "IEC 60364-5-52, table B.52.4, installation method B1, Copper × 0.87";
    assert_eq!(messages("300 mm²", "400 A"), [(Severity::Error, format!("Cross-section 300 mm² carries 341.2 A, less than the 400 A of -F1 ({source})"))]);
    // What no table has carries at least as much as the last cross-section.
    assert!(messages("400 mm²", "320 A").is_empty());
    assert_eq!(messages("400 mm²", "400 A"), [not("no current-carrying capacity known for the cross-section 400 mm² behind it")]);
    assert_eq!(messages("thick", "16 A"), [not("no current-carrying capacity known for the cross-section thick behind it")]);
    assert_eq!(messages("", "16 A"), [not("cross-section of wires behind it missing")]);
    assert_eq!(messages("1.5 mm²", ""), [not("rated current missing: the wires behind it are not checked")]);
}

#[test]
fn a_cable_with_a_load_names_the_data_its_checks_need() {
    let mut prj = Project::new_default();
    for (i, x) in [100.0, 108.0, 116.0].into_iter().enumerate() {
        wire(&mut prj, x, 104.0, x, 196.0, "");
        let w = prj.pages[0].wires.last_mut().unwrap();
        (w.cable, w.core) = ("-W1".into(), ["BN", "BK", "GY"][i].into());
        sym(&mut prj, "term", x, 100.0, "-X1", &(i + 1).to_string());
    }
    sym(&mut prj, "motor3", 100.0, 200.0, "-M1", "");
    assign(&mut prj, "-M1", "ACME.MOT", FnKind::Motor3, "U1 V1 W1 PE", "1.9 A", "");
    prj.cables.push(Cable { id: 900, tag: "-W1".into(), cores: "BN BK GY GNYE".into(), ..Default::default() });
    let drop = |prj: &Project| cable_drops(prj, &Analysis::build(prj).connections).remove(0);
    let d = drop(&prj);
    let missing: Vec<String> = d.missing().iter().map(|t| t.text()).collect();
    assert_eq!(missing, ["-W1: not verified, cross-section missing or unreadable", "-W1: voltage drop not verified, length missing", "-W1: voltage drop not verified, voltage of the load -M1 missing"]);
    assert_eq!(d.verdict(5.0), Some(openecraft_core::issue::Verdict::NotVerified));
    prj.parts[0].voltage = "400 V".into();
    (prj.cables[0].cross_section, prj.cables[0].length) = ("1.5 mm²".into(), 20.0);
    assert_eq!(drop(&prj).verdict(5.0), Some(openecraft_core::issue::Verdict::Pass));
    prj.cables[0].length = 5000.0;
    assert_eq!(drop(&prj).verdict(5.0), Some(openecraft_core::issue::Verdict::Fail));
    // A load without a rated current is named.
    prj.parts[0].current.clear();
    assert_eq!(drop(&prj).verdict(5.0), Some(openecraft_core::issue::Verdict::NotVerified));
}

#[test]
fn a_device_on_the_protective_conductor_alone_is_no_load_of_the_cable() {
    let mut k = openecraft_core::testkit::Kit::new();
    let (f1, pot, x1) = (k.sym("cb1", 100.0, 40.0, "-F1", ""), k.sym("pot_pe", 140.0, 20.0, "", "PE"), k.sym("term_pe", 140.0, 40.0, "-X1", "PE"));
    let (e1, p1) = (k.sym("heater", 100.0, 80.0, "-E1", ""), k.sym("lamp", 140.0, 80.0, "-P1", ""));
    k.prj.pages[0].symbols.iter_mut().find(|s| s.id == x1).unwrap().pins = vec!["in".into(), "out".into()];
    k.wire((pot, ""), (x1, "in"));
    k.core((f1, "2"), (e1, "1"), "-W1", "1");
    k.core((x1, "out"), (p1, "X1"), "-W1", "GNYE");
    k.cable("-W1", "1 GNYE", "2.5 mm²", 10.0);
    k.part("-E1", FnKind::Heater, "1 2", |p| p.current = "4 A".into());
    k.part("-P1", FnKind::Signal, "X1 X2", |p| p.current = "40 A".into());
    let d = cable_drops(&k.prj, &Analysis::build(&k.prj).connections).remove(0);
    assert_eq!((d.load.as_str(), d.current), ("-E1", Some(4.0)));
}
