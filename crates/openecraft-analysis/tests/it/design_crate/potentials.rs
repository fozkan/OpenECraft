use openecraft_core::potentials::*;
// uses of the module
use openecraft_core::model::*;
use openecraft_core::netlist::Netlist;
use openecraft_core::model::potentials::{PotentialDef, PotentialKind, Preset, WireDefaults};
use openecraft_core::geom::p;
use openecraft_core::analysis::Analysis;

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

pub(crate) fn wire(prj: &mut Project, x1: f32, y1: f32, x2: f32, y2: f32) -> u64 {
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a: p(x1, y1), b: p(x2, y2), ..Default::default() });
    id
}

pub(crate) fn wire_mut(prj: &mut Project, id: u64) -> &mut Wire {
    prj.pages[0].wires.iter_mut().find(|w| w.id == id).unwrap()
}

/// `name` potential at (100, 100) with a wire down to a terminal -X1:1 and a wire
/// from the terminal on to (100, 140); returns (wire to the terminal, wire behind it).
pub(crate) fn feed(prj: &mut Project, key: &str, name: &str) -> (u64, u64) {
    sym(prj, key, 100.0, 96.0, "", name);
    let w1 = wire(prj, 100.0, 100.0, 100.0, 116.0);
    sym(prj, "term", 100.0, 120.0, "-X1", "1");
    let w2 = wire(prj, 100.0, 124.0, 100.0, 140.0);
    (w1, w2)
}

fn props(prj: &Project, wire: u64) -> WireProps {
    let nl = Netlist::build(prj, true);
    let open = Netlist::build(prj, false);
    props_of_wire(prj, &nl, &open, wire)
}

#[test]
fn new_projects_get_the_iec_60204_preset() {
    let prj = Project::new_default();
    assert_eq!(prj.potential("L2").unwrap().color, "BK");
    assert_eq!(prj.potential("PE").unwrap().kind, PotentialKind::Pe);
    assert_eq!(prj.wire_defaults.color, "BU");
    // Old project files have neither: nothing changes for them.
    let old = Project::from_json(&Project::default().to_json()).unwrap();
    assert!(old.potentials.is_empty() && old.wire_defaults.is_default());
}

#[test]
fn preset_replaces_definitions_of_the_same_name() {
    let mut prj = Project::new_default();
    prj.potentials.push(PotentialDef { name: "24V2".into(), ..Default::default() });
    prj.apply_preset(Preset::Iec60445);
    assert_eq!(prj.potential("L1").unwrap().color, "BN");
    assert_eq!(prj.potentials.iter().filter(|p| p.name == "L1").count(), 1);
    assert!(prj.potential("24V2").is_some());
}

#[test]
fn wires_take_the_potential_also_behind_a_terminal() {
    let mut prj = Project::new_default();
    let (w1, w2) = feed(&mut prj, "pot_n", "N");
    for w in [w1, w2] {
        let p = props(&prj, w);
        assert_eq!((p.color.as_str(), p.cross_section.as_str()), ("BU", "2.5 mm²"));
        assert_eq!(p.color_source, Source::Potential("N".into()));
    }
}

#[test]
fn manual_values_win_per_field_and_connection() {
    let mut prj = Project::new_default();
    let (w1, w2) = feed(&mut prj, "pot_l1", "L1");
    let w3 = wire(&mut prj, 100.0, 140.0, 120.0, 140.0);
    wire_mut(&mut prj, w2).color = "RD".into();
    let p = props(&prj, w3);
    assert_eq!((p.color.as_str(), p.color_source), ("RD", Source::Manual));
    assert_eq!((p.cross_section.as_str(), p.cross_section_source), ("2.5 mm²", Source::Potential("L1".into())));
    // The other side of the terminal is another connection.
    assert_eq!(props(&prj, w1).color, "BK");
}

#[test]
fn branches_of_one_potential_keep_their_own_values() {
    // Issue #825: two feeds of L1 are one net, but a value set on one is not the other's.
    let mut prj = Project::new_default();
    sym(&mut prj, "pot_l1", 100.0, 96.0, "", "L1");
    let w1 = wire(&mut prj, 100.0, 100.0, 100.0, 140.0);
    sym(&mut prj, "pot_l1", 200.0, 96.0, "", "L1");
    let w2 = wire(&mut prj, 200.0, 100.0, 200.0, 140.0);
    let w3 = wire(&mut prj, 200.0, 140.0, 220.0, 140.0);
    wire_mut(&mut prj, w1).cross_section = "50 mm²".into();
    wire_mut(&mut prj, w1).color = "RD".into();
    let p = props(&prj, w2);
    assert_eq!(p.potential, "L1");
    assert_eq!((p.cross_section.as_str(), p.cross_section_source), ("2.5 mm²", Source::Potential("L1".into())));
    assert_eq!(p.color, "BK");
    wire_mut(&mut prj, w3).cross_section = "6 mm²".into();
    assert_eq!((props(&prj, w2).cross_section.as_str(), props(&prj, w2).cross_section_source), ("6 mm²", Source::Manual), "joined to w3");
    assert_eq!(props(&prj, w1).cross_section, "50 mm²");
    // The wire's own value wins over the one of a wire joined to it.
    wire_mut(&mut prj, w2).cross_section = "10 mm²".into();
    assert_eq!((props(&prj, w2).cross_section.as_str(), props(&prj, w3).cross_section.as_str()), ("10 mm²", "6 mm²"));
    let colors = wire_colors(&prj, &Netlist::build(&prj, true), &Netlist::build(&prj, false), None);
    assert_eq!([w1, w2, w3].map(|w| colors.get(&w).cloned().unwrap_or_default()), ["RD", "BK", "BK"]);
}

#[test]
fn interruption_points_continue_the_wire() {
    let mut prj = Project::new_default();
    sym(&mut prj, "coil", 100.0, 100.0, "-K1", "");
    let w1 = wire(&mut prj, 100.0, 96.0, 100.0, 60.0);
    sym(&mut prj, "intr", 100.0, 60.0, "", "X");
    sym(&mut prj, "intr", 200.0, 60.0, "", "X");
    let w2 = wire(&mut prj, 200.0, 60.0, 200.0, 96.0);
    sym(&mut prj, "coil", 200.0, 100.0, "-K2", "");
    wire_mut(&mut prj, w1).cross_section = "1.5 mm²".into();
    let p = props(&prj, w2);
    assert_eq!((p.cross_section.as_str(), p.cross_section_source), ("1.5 mm²", Source::Manual));
}

#[test]
fn nets_without_potential_take_the_project_default() {
    let mut prj = Project::new_default();
    sym(&mut prj, "coil", 100.0, 100.0, "-K1", "");
    let w = wire(&mut prj, 100.0, 104.0, 100.0, 140.0);
    let p = props(&prj, w);
    assert_eq!((p.color.as_str(), p.color_source), ("BU", Source::Default));
    prj.wire_defaults = WireDefaults::default();
    assert_eq!(props(&prj, w), WireProps::default());
}

fn core(prj: &mut Project, wire: u64, cable: &str, cores: &str, core: &str) {
    if prj.cable(cable).is_none() {
        prj.cables.push(Cable { tag: cable.into(), cores: cores.into(), ..Default::default() });
    }
    let w = wire_mut(prj, wire);
    w.cable = cable.into();
    w.core = core.into();
}

#[test]
fn cable_cores_without_colours_keep_the_potential() {
    let mut prj = Project::new_default();
    let (w1, w2) = feed(&mut prj, "pot_l1", "L1");
    sym(&mut prj, "pot_l1", 200.0, 96.0, "", "L1");
    let other = wire(&mut prj, 200.0, 100.0, 200.0, 140.0);
    core(&mut prj, w1, "-W1", "1 2 3", "1");
    let p = props(&prj, w1);
    assert_eq!((p.color.as_str(), p.cross_section.as_str()), ("BK", "2.5 mm²"));
    assert_eq!(p.color_source, Source::Potential("L1".into()));
    // The other wires of the potential are no cores and keep their values.
    for w in [w2, other] {
        assert_eq!((props(&prj, w).color.as_str(), props(&prj, w).cross_section.as_str()), ("BK", "2.5 mm²"));
    }
    let colors = wire_colors(&prj, &Netlist::build(&prj, true), &Netlist::build(&prj, false), None);
    assert_eq!(colors.get(&w1).map(String::as_str), Some("BK"));
    assert_eq!(colors.get(&other).map(String::as_str), Some("BK"));
}

#[test]
fn cable_cores_take_the_colour_of_their_core_and_the_cross_section_of_their_cable() {
    let mut prj = Project::new_default();
    let (w1, _) = feed(&mut prj, "pot_l1", "L1");
    sym(&mut prj, "pot_l1", 200.0, 96.0, "", "L1");
    let other = wire(&mut prj, 200.0, 100.0, 200.0, 140.0);
    core(&mut prj, w1, "-W1", "BN BU GNYE", "BN");
    prj.cables[0].cross_section = "1.5 mm²".into();
    let p = props(&prj, w1);
    assert!(WireProps::hint(&p.color, &p.color_source).contains("-W1"));
    assert_eq!((p.color.as_str(), p.color_source), ("BN", Source::Cable("-W1".into())));
    assert_eq!((p.cross_section.as_str(), p.cross_section_source), ("1.5 mm²", Source::Cable("-W1".into())));
    // What is set on the core wins; the other wires keep the potential.
    wire_mut(&mut prj, w1).color = "BK".into();
    assert_eq!((props(&prj, w1).color.as_str(), props(&prj, w1).color_source), ("BK", Source::Manual));
    assert_eq!((props(&prj, other).color.as_str(), props(&prj, other).cross_section.as_str()), ("BK", "2.5 mm²"));
    // A colour set on a core is the core's own, not one of the other wires.
    wire_mut(&mut prj, w1).color = "RD".into();
    assert_eq!(props(&prj, other).color, "BK");
}

#[test]
fn short_circuits_get_no_potential() {
    let mut prj = Project::new_default();
    let (w1, _) = feed(&mut prj, "pot_l1", "L1");
    sym(&mut prj, "pot_l2", 120.0, 96.0, "", "L2");
    wire(&mut prj, 120.0, 100.0, 100.0, 100.0);
    let p = props(&prj, w1);
    assert_eq!(p.potential, "L1 / L2");
    assert_eq!(p.color, "BU");
    assert_eq!(p.color_source, Source::Default);
}

#[test]
fn connections_carry_the_automatic_values() {
    let mut prj = Project::new_default();
    sym(&mut prj, "pot_24", 100.0, 96.0, "", "+24V");
    wire(&mut prj, 100.0, 100.0, 100.0, 116.0);
    sym(&mut prj, "pb_no", 100.0, 120.0, "-S1", "");
    sym(&mut prj, "coil", 140.0, 120.0, "-K1", "");
    wire(&mut prj, 100.0, 100.0, 140.0, 100.0);
    wire(&mut prj, 140.0, 100.0, 140.0, 116.0);
    let an = Analysis::build(&prj);
    let c = an.connections.iter().find(|c| c.net == "+24V").unwrap();
    assert_eq!((c.color.as_str(), c.cross_section.as_str()), ("BU", "0.75 mm²"));
}

#[test]
fn connections_take_the_values_of_the_branch_at_their_ends() {
    // L1 fed twice: -K1 from a red feed, -K2 and -K3 from a feed without values.
    let mut prj = Project::new_default();
    sym(&mut prj, "pot_l1", 100.0, 96.0, "", "L1");
    let red = wire(&mut prj, 100.0, 100.0, 100.0, 116.0);
    sym(&mut prj, "coil", 100.0, 120.0, "-K1", "");
    sym(&mut prj, "pot_l1", 200.0, 96.0, "", "L1");
    wire(&mut prj, 200.0, 100.0, 200.0, 116.0);
    sym(&mut prj, "coil", 200.0, 120.0, "-K2", "");
    wire(&mut prj, 200.0, 108.0, 240.0, 108.0);
    wire(&mut prj, 240.0, 108.0, 240.0, 116.0);
    sym(&mut prj, "coil", 240.0, 120.0, "-K3", "");
    wire_mut(&mut prj, red).color = "RD".into();
    wire_mut(&mut prj, red).cross_section = "50 mm²".into();
    let an = Analysis::build(&prj);
    let ends = |c: &openecraft_core::netlist::Connection| {
        let mut v = [c.a, c.b].map(|p| openecraft_core::netlist::pin_designation(&prj, p));
        v.sort();
        v.join(" ")
    };
    let of = |e: &str| an.connections.iter().find(|c| ends(c) == e).unwrap_or_else(|| panic!("{e} in {:?}", an.connections.iter().map(ends).collect::<Vec<_>>()));
    let c = of("-K2:A1 -K3:A1");
    assert_eq!((c.color.as_str(), c.cross_section.as_str()), ("BK", "2.5 mm²"), "the potential's, not the red feed's");
    let c = an.connections.iter().find(|c| ends(c).contains("-K1:A1")).unwrap();
    assert_eq!((c.color.as_str(), c.cross_section.as_str()), ("RD", "50 mm²"));
}

#[test]
fn two_colour_codes_have_two_parts() {
    assert_eq!(color_parts("GN/YE"), vec![color_rgb("GN").unwrap(), color_rgb("YE").unwrap()]);
    assert_eq!(color_parts("WHBU").len(), 2);
    assert_eq!(color_parts("RD"), vec![color_rgb("RD").unwrap()]);
    assert!(color_parts("1").is_empty() && color_parts("XXYY").is_empty());
}

#[test]
fn wire_colors_cover_every_wire_with_a_colour() {
    let mut prj = Project::new_default();
    let (w1, w2) = feed(&mut prj, "pot_pe", "PE");
    let w3 = wire(&mut prj, 300.0, 100.0, 300.0, 140.0);
    prj.wire_defaults = WireDefaults::default();
    let colors = wire_colors(&prj, &Netlist::build(&prj, true), &Netlist::build(&prj, false), None);
    assert_eq!(colors.get(&w1).map(String::as_str), Some("GNYE"));
    assert_eq!(colors.get(&w2).map(String::as_str), Some("GNYE"));
    assert!(!colors.contains_key(&w3));
}

/// F09.1: the cores of cables are drawn in their own colour or in that of their potential; a colour set on the wire wins,
/// and what the wire is made with stays that of the core.
#[test]
fn cores_are_drawn_in_the_colour_of_their_cable_or_potential() {
    let mut prj = Project::new_default();
    let (w1, w2) = feed(&mut prj, "pot_n", "N");
    prj.cables.push(Cable { id: 900, tag: "-W1".into(), cores: "BN BK".into(), cross_section: "4 mm²".into(), ..Default::default() });
    for (w, core) in [(w1, "BN"), (w2, "BK")] {
        let w = wire_mut(&mut prj, w);
        (w.cable, w.core) = ("-W1".into(), core.into());
    }
    let drawn = |prj: &Project, page| {
        let colors = wire_colors(prj, &Netlist::build(prj, true), &Netlist::build(prj, false), page);
        [w1, w2].map(|w| colors.get(&w).cloned().unwrap_or_default())
    };
    assert_eq!(drawn(&prj, None), ["BN", "BK"]);
    prj.wire_settings.core_colors = CoreColors::Potential;
    assert_eq!((drawn(&prj, None), drawn(&prj, Some(0))), (["BU", "BU"].map(String::from), ["BU", "BU"].map(String::from)));
    let p = props(&prj, w1);
    assert_eq!((p.color.as_str(), p.color_source, p.cross_section.as_str()), ("BN", Source::Cable("-W1".into()), "4 mm²"));
    wire_mut(&mut prj, w2).color = "RD".into();
    assert_eq!((drawn(&prj, None), drawn(&prj, Some(0))), (["BU", "RD"].map(String::from), ["BU", "RD"].map(String::from)));
    // A potential without a colour gives none: the core is drawn as any wire without one.
    wire_mut(&mut prj, w2).color.clear();
    prj.potentials.iter_mut().for_each(|d| d.color.clear());
    prj.wire_defaults = WireDefaults::default();
    assert_eq!(drawn(&prj, None), ["", ""]);
}

#[test]
fn wires_are_exported_in_their_colour_when_enabled() {
    let mut prj = Project::new_default();
    feed(&mut prj, "pot_n", "N");
    sym(&mut prj, "pot_pe", 200.0, 96.0, "", "PE");
    wire(&mut prj, 200.0, 100.0, 200.0, 140.0);
    let svg = |prj: &Project| openecraft_core::svg::page_svg_with(prj, &Analysis::build(prj), 0);
    assert!(!svg(&prj).contains("#1e5ad2"));
    prj.wire_colors = true;
    let out = svg(&prj);
    assert!(out.contains("#1e5ad2"), "blue N wires");
    assert!(out.contains("#1e9632") && out.contains("#ebcd00"), "green-yellow PE wires");
    assert!(out.contains("stroke-dasharray"));
}

#[test]
fn colour_codes() {
    assert_eq!(normalize_color(" gn-ye "), "GNYE");
    assert_eq!(color_rgb("bu"), Some([30, 90, 210]));
    assert_eq!(color_rgb("XX"), None);
}

#[test]
fn hints_name_the_source() {
    assert!(WireProps::hint("BU", &Source::Potential("N".into())).contains("N"));
    assert!(WireProps::hint("BU", &Source::Manual).starts_with("BU"));
    assert!(WireProps::hint("", &Source::None).is_empty());
}

/// L1 at (100, 100), a wire down to a 1-pole circuit breaker -F3 (1 at (100, 116), 2 at
/// (100, 124)) and a wire from it on to (100, 140); returns (wire to it, wire behind it).
fn branch(prj: &mut Project, breaker: &str) -> (u64, u64) {
    sym(prj, "pot_l1", 100.0, 96.0, "", "L1");
    let w1 = wire(prj, 100.0, 100.0, 100.0, 116.0);
    sym(prj, breaker, 100.0, 120.0, "-F3", "");
    let w2 = wire(prj, 100.0, 124.0, 100.0, 140.0);
    (w1, w2)
}

#[test]
fn the_potential_continues_through_the_poles_of_protective_devices() {
    // Issue #822: the wire after the circuit breaker is still L1, BK 2.5 mm².
    for breaker in ["cb1", "fuse"] {
        let mut prj = Project::new_default();
        let (w1, w2) = branch(&mut prj, breaker);
        assert!(!props(&prj, w1).passed);
        let p = props(&prj, w2);
        assert_eq!((p.potential.as_str(), p.passed), ("L1", true), "{breaker}");
        assert_eq!((p.color.as_str(), p.color_source), ("BK", Source::Potential("L1".into())));
        assert_eq!(p.cross_section, "2.5 mm²");
        let colors = wire_colors(&prj, &Netlist::build(&prj, true), &Netlist::build(&prj, false), None);
        assert_eq!(colors.get(&w2).map(String::as_str), Some("BK"));
    }
}

#[test]
fn the_potential_continues_through_several_poles_and_main_contacts() {
    let mut prj = Project::new_default();
    for (x, name) in [(100.0, "L1"), (108.0, "L2"), (116.0, "L3")] {
        sym(&mut prj, &format!("pot_{}", name.to_lowercase()), x, 96.0, "", name);
        wire(&mut prj, x, 100.0, x, 116.0);
    }
    sym(&mut prj, "cb3", 100.0, 120.0, "-Q1", "");
    for x in [100.0, 108.0, 116.0] {
        wire(&mut prj, x, 124.0, x, 156.0);
    }
    sym(&mut prj, "main3", 100.0, 160.0, "-K1", "");
    let behind: Vec<u64> = [100.0, 108.0, 116.0].iter().map(|&x| wire(&mut prj, x, 164.0, x, 180.0)).collect();
    let names: Vec<String> = behind.iter().map(|&w| props(&prj, w).potential).collect();
    assert_eq!(names, ["L1", "L2", "L3"]);
}

#[test]
fn the_potential_continues_through_poles_with_other_designations() {
    // Issue #1058: L1 / T1 and 1/L1 / 2/T1, given to the placed breaker or drawn on a symbol of
    // the project.
    for (a, b) in [("L1", "T1"), ("1/L1", "2/T1")] {
        let mut prj = Project::new_default();
        let (_, w2) = branch(&mut prj, "cb1");
        prj.pages[0].symbols.iter_mut().find(|s| s.tag == "-F3").unwrap().pins = vec![a.into(), b.into()];
        let p = props(&prj, w2);
        assert_eq!((p.potential.as_str(), p.passed, p.color.as_str(), p.cross_section.as_str()), ("L1", true, "BK", "2.5 mm²"), "{a} {b}");
        let mut prj = Project::new_default();
        let mut own = openecraft_core::symlib::from_def(&prj.symbol("cb1").unwrap(), &prj.symbols);
        (own.pins[0].label, own.pins[1].label) = (a.into(), b.into());
        let key = own.key.clone();
        prj.symbols.push(own);
        let (_, w2) = branch(&mut prj, &key);
        assert!(!props(&prj, w2).passed, "a generic function");
        prj.pages[0].symbols.iter_mut().find(|s| s.tag == "-F3").unwrap().function_def = "fn.cb1".into();
        assert_eq!(props(&prj, w2).potential, "L1", "{a} {b}");
    }
}

#[test]
fn auxiliary_contacts_and_definitions_that_say_so_do_not_pass_the_potential() {
    let mut prj = Project::new_default();
    let (_, w2) = branch(&mut prj, "no");
    let p = props(&prj, w2);
    assert_eq!((p.potential.as_str(), p.passed, p.color_source), ("", false, Source::Default));
    // A definition of the breaker that keeps its potential.
    let mut prj = Project::new_default();
    let (_, w2) = branch(&mut prj, "cb1");
    let mut own = openecraft_core::functions::derive(&prj, openecraft_core::functions::builtin_def("fn.cb1").unwrap());
    assert!(own.passes_potential());
    own.pass_potential = Some(false);
    prj.pages[0].symbols.iter_mut().find(|s| s.tag == "-F3").unwrap().function_def = own.key.clone();
    prj.property_db.functions.push(own);
    assert_eq!((props(&prj, w2).color.as_str(), props(&prj, w2).cross_section.as_str()), ("BU", "0.75 mm²"));
}

#[test]
fn a_potential_of_its_own_wins_and_equally_near_ones_cancel() {
    // The wire behind the breaker ends at a potential of its own.
    let mut prj = Project::new_default();
    let (_, w2) = branch(&mut prj, "cb1");
    sym(&mut prj, "pot", 100.0, 136.0, "", "L1F");
    let p = props(&prj, w2);
    assert_eq!((p.potential.as_str(), p.passed), ("L1F", false));
    // A connection between the poles of two breakers, one fed by L1, the other by L2.
    let mut prj = Project::new_default();
    let (_, middle) = branch(&mut prj, "cb1");
    sym(&mut prj, "cb1", 100.0, 144.0, "-F4", "");
    wire(&mut prj, 100.0, 148.0, 100.0, 172.0);
    sym(&mut prj, "pot_l2", 100.0, 168.0, "", "L2");
    let p = props(&prj, middle);
    assert_eq!((p.potential.as_str(), p.passed), ("", false));
}

#[test]
fn an_interruption_point_with_a_number_changes_no_colour_before_or_after_it() {
    // Issue #2816: L1, breaker -Q1, residual current device -D1, then the interruption point `1` to the next page.
    let circuit = |interrupted: bool| {
        let mut prj = Project::new_default();
        sym(&mut prj, "pot_l1", 100.0, 96.0, "", "L1");
        let feed = wire(&mut prj, 100.0, 100.0, 100.0, 116.0);
        sym(&mut prj, "cb1", 100.0, 120.0, "-Q1", "");
        let between = wire(&mut prj, 100.0, 124.0, 100.0, 136.0);
        sym(&mut prj, "cb1", 100.0, 140.0, "-D1", "");
        let after = wire(&mut prj, 100.0, 144.0, 100.0, 160.0);
        let mut wires = vec![feed, between, after];
        if interrupted {
            sym(&mut prj, "intr", 100.0, 160.0, "", "1");
            sym(&mut prj, "intr", 200.0, 100.0, "", "1");
            wires.push(wire(&mut prj, 200.0, 100.0, 200.0, 116.0));
        }
        wires.into_iter().map(|w| { let p = props(&prj, w); (p.potential, p.color, p.cross_section) }).collect::<Vec<_>>()
    };
    let l1 = ("L1".to_string(), "BK".to_string(), "2.5 mm²".to_string());
    assert_eq!(circuit(false), vec![l1.clone(); 3]);
    assert_eq!(circuit(true), vec![l1; 4]);
}

#[test]
fn the_potential_continues_past_interruption_points_with_other_names() {
    // -F3 feeds the next page through the interruption point 3L1, and a second breaker there.
    let feed = |label: &str| {
        let mut prj = Project::new_default();
        let (_, w2) = branch(&mut prj, "cb1");
        sym(&mut prj, "intr", 100.0, 140.0, "", label);
        sym(&mut prj, "intr", 200.0, 100.0, "", label);
        let w3 = wire(&mut prj, 200.0, 100.0, 200.0, 116.0);
        sym(&mut prj, "cb1", 200.0, 120.0, "-F4", "");
        let w4 = wire(&mut prj, 200.0, 124.0, 200.0, 140.0);
        (prj, [w2, w3, w4])
    };
    let shown = |prj: &Project, wires: [u64; 3]| wires.map(|w| { let p = props(prj, w); (p.potential, p.passed) });
    let at = |prj: &Project, wire: u64| {
        let nl = Netlist::build(prj, true);
        openecraft_core::potentials::name_at(prj, &nl, nl.wire_net[&wire])
    };
    let is = |name: &str, passed: bool| (name.to_string(), passed);
    let (mut prj, wires) = feed("3L1");
    assert_eq!(shown(&prj, wires), [is("L1", true), is("L1", true), is("L1", true)]);
    assert_eq!(props(&prj, wires[1]).color, "BK");
    assert_eq!(wires.map(|w| at(&prj, w)), ["L1", "L1", "L1"]);
    // Without a feed the name of the interruption point is all there is.
    prj.pages[0].symbols.retain(|s| s.sym != "pot_l1");
    assert_eq!(shown(&prj, wires), [is("3L1", false), is("3L1", false), is("3L1", true)]);
    // One defined as a potential, or named as one, is a potential of its own.
    let (mut prj, wires) = feed("3L1");
    prj.potentials.push(openecraft_core::potentials::PotentialDef { name: "3L1".into(), ..Default::default() });
    assert_eq!(shown(&prj, wires), [is("3L1", false), is("3L1", false), is("3L1", true)]);
    let (prj, wires) = feed("L2");
    assert_eq!(shown(&prj, wires), [is("L2", false), is("L2", false), is("L2", true)]);
}

#[test]
fn a_protective_conductor_is_not_passed_on() {
    // The N bar bonded to the PEN feeds the N pole of a residual current device: its N'
    // is no PEN.
    let mut prj = Project::new_default();
    sym(&mut prj, "pot_pe", 124.0, 96.0, "", "PEN");
    wire(&mut prj, 124.0, 100.0, 124.0, 116.0);
    sym(&mut prj, "rcd4", 100.0, 120.0, "-F25", "");
    let behind = wire(&mut prj, 124.0, 124.0, 124.0, 140.0);
    let p = props(&prj, behind);
    assert_eq!((p.potential.as_str(), p.passed), ("", false));
    assert_eq!(p.color, "BU");
}

fn class(prj: &mut Project, name: &str, color: &str, cross_section: &str) {
    prj.connection_classes.push(ConnectionClass { name: name.into(), color: color.into(), cross_section: cross_section.into(), wire_type: "H07V-K".into(), ..Default::default() });
}

#[test]
fn a_connection_class_comes_after_the_potential_and_before_the_wire() {
    // Issue #643: project < potential < class < definition point / wire.
    let mut prj = Project::new_default();
    sym(&mut prj, "coil", 300.0, 100.0, "-K1", "");
    let free = wire(&mut prj, 300.0, 104.0, 300.0, 140.0);
    let (w1, _) = feed(&mut prj, "pot_l1", "L1");
    class(&mut prj, "Safety", "RD", "1 mm²");
    assert_eq!(props(&prj, free).color_source, Source::Default);
    assert_eq!(props(&prj, w1).color_source, Source::Potential("L1".into()));
    for w in [free, w1] {
        wire_mut(&mut prj, w).class = "Safety".into();
        let p = props(&prj, w);
        assert_eq!((p.color.as_str(), p.cross_section.as_str()), ("RD", "1 mm²"));
        assert_eq!((p.color_source, p.cross_section_source), (Source::Class("Safety".into()), Source::Class("Safety".into())));
    }
    // A value set on the wire (or given by its definition point) wins per field.
    wire_mut(&mut prj, w1).cross_section = "2.5 mm²".into();
    let p = props(&prj, w1);
    assert_eq!((p.color_source, p.cross_section_source), (Source::Class("Safety".into()), Source::Manual));
    // A field the class leaves empty comes from the potential.
    prj.connection_classes[0].color.clear();
    assert_eq!(props(&prj, w1).color_source, Source::Potential("L1".into()));
    // An unknown class gives nothing.
    wire_mut(&mut prj, free).class = "Gone".into();
    assert_eq!(props(&prj, free).color_source, Source::Default);
    assert_eq!(WireProps::hint("RD", &Source::Class("Safety".into())), "auto: RD (connection class Safety)");
}

#[test]
fn a_class_edit_reaches_all_its_wires_and_leaves_their_nets_apart() {
    let mut prj = Project::new_default();
    sym(&mut prj, "coil", 100.0, 100.0, "-K1", "");
    sym(&mut prj, "coil", 200.0, 100.0, "-K2", "");
    let a = wire(&mut prj, 100.0, 104.0, 100.0, 140.0);
    let b = wire(&mut prj, 200.0, 104.0, 200.0, 140.0);
    class(&mut prj, "Control 24 V", "BU", "0.75 mm²");
    for w in [a, b] {
        wire_mut(&mut prj, w).class = "Control 24 V".into();
    }
    prj.connection_classes[0].cross_section = "1 mm²".into();
    assert_eq!([a, b].map(|w| props(&prj, w).cross_section), ["1 mm²", "1 mm²"]);
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    assert_ne!(nl.wire_net[&a], nl.wire_net[&b]);
    assert_ne!(open.wire_net[&a], open.wire_net[&b]);
    let colors = wire_colors(&prj, &nl, &open, None);
    assert_eq!([a, b].map(|w| colors[&w].clone()), ["BU", "BU"]);
}

#[test]
fn a_class_on_one_branch_stays_on_its_branch() {
    let mut prj = Project::new_default();
    sym(&mut prj, "pot_l1", 100.0, 96.0, "", "L1");
    let w1 = wire(&mut prj, 100.0, 100.0, 100.0, 140.0);
    let joined = wire(&mut prj, 100.0, 140.0, 120.0, 140.0);
    sym(&mut prj, "pot_l1", 200.0, 96.0, "", "L1");
    let other = wire(&mut prj, 200.0, 100.0, 200.0, 140.0);
    class(&mut prj, "Power", "BN", "4 mm²");
    wire_mut(&mut prj, w1).class = "Power".into();
    assert_eq!(props(&prj, joined).color_source, Source::Class("Power".into()), "joined to w1");
    assert_eq!(props(&prj, other).color_source, Source::Potential("L1".into()));
    let colors = wire_colors(&prj, &Netlist::build(&prj, true), &Netlist::build(&prj, false), None);
    assert_eq!([w1, joined, other].map(|w| colors[&w].clone()), ["BN", "BN", "BK"]);
    // A value set on a joined wire comes before any class of the run, the same for the
    // wire (canvas, properties) and for its connection (wire list, checks).
    wire_mut(&mut prj, joined).color = "RD".into();
    assert_eq!((props(&prj, w1).color.as_str(), props(&prj, joined).color.as_str()), ("RD", "RD"));
    assert_eq!(props(&prj, w1).color_source, Source::Manual);
    assert_eq!(props(&prj, w1).cross_section_source, Source::Class("Power".into()));
}

#[test]
fn the_wire_and_its_connection_agree_on_a_run_with_a_class_and_a_set_value() {
    let mut prj = Project::new_default();
    sym(&mut prj, "coil", 100.0, 100.0, "-K1", "");
    sym(&mut prj, "coil", 200.0, 100.0, "-K2", "");
    let a = wire(&mut prj, 100.0, 104.0, 100.0, 140.0);
    let b = wire(&mut prj, 100.0, 140.0, 200.0, 140.0);
    let c = wire(&mut prj, 200.0, 140.0, 200.0, 104.0);
    class(&mut prj, "Power", "BN", "4 mm²");
    wire_mut(&mut prj, a).class = "Power".into();
    wire_mut(&mut prj, b).color = "RD".into();
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let conns = openecraft_core::netlist::connections(&prj, &nl, &open);
    let conn = conns.iter().find(|x| x.wires.iter().any(|(_, id)| *id == a)).unwrap();
    let colors = wire_colors(&prj, &nl, &open, None);
    for w in [a, b, c] {
        let p = props(&prj, w);
        assert_eq!((p.color.as_str(), p.cross_section.as_str()), (conn.color.as_str(), conn.cross_section.as_str()), "wire {w}");
        assert_eq!(colors[&w], conn.color);
    }
    assert_eq!((conn.color.as_str(), conn.cross_section.as_str()), ("RD", "4 mm²"));
}

#[test]
fn projects_without_classes_are_written_as_before() {
    let prj = openecraft_core::sample::demo_project();
    let text = prj.to_json();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(v.get("connection_classes").is_none());
    let pages = v["pages"].as_array().unwrap();
    assert!(pages.iter().flat_map(|p| p["wires"].as_array().into_iter().flatten()).all(|w| w.get("class").is_none()));
    assert!(pages.iter().flat_map(|p| p["conn_defs"].as_array().into_iter().flatten()).all(|c| c.get("class").is_none()));
    assert_eq!(Project::from_json(&text).unwrap().to_json(), text, "saved unchanged");
    // A project with a class keeps it and the references to it.
    let mut prj = Project::from_json(&text).unwrap();
    class(&mut prj, "Safety", "RD", "");
    let pi = prj.pages.iter().position(|p| !p.wires.is_empty()).unwrap();
    prj.pages[pi].wires[0].class = "Safety".into();
    let again = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!((again.connection_classes, again.pages[pi].wires[0].class.as_str()), (prj.connection_classes.clone(), "Safety"));
}

fn blues() -> Vec<ColorCode> {
    vec![
        ColorCode { code: "LBU".into(), name: "light blue".into(), rgb: [120, 190, 240] },
        ColorCode { code: "DBU".into(), name: "dark blue".into(), rgb: [20, 40, 140] },
    ]
}

#[test]
fn a_project_adds_colour_codes_beside_those_of_iec_60757() {
    // Issue #889: the neutral light blue, DC control circuits dark blue.
    let own = blues();
    let palette = Palette::new(&own);
    assert_eq!(palette.rgb("lbu"), Some([120, 190, 240]));
    assert_eq!(palette.parts("DBU"), vec![[20, 40, 140]]);
    assert_eq!(palette.parts("WH/LBU"), vec![color_rgb("WH").unwrap(), [120, 190, 240]], "two colours, one of the project");
    assert_eq!(palette.parts("LBUDBU"), vec![[120, 190, 240], [20, 40, 140]]);
    assert_eq!(palette.parts("GNYE"), color_parts("GNYE"));
    assert!(palette.knows("BU") && palette.knows("dbu") && !palette.knows("XBU"));
    assert!(!Palette::IEC.knows("LBU"), "only the project knows its codes");
    let codes = palette.codes();
    assert_eq!(codes.len(), COLORS.len() + 2);
    assert_eq!(codes.last(), Some(&("DBU".to_string(), "dark blue".to_string(), [20, 40, 140])));
}

/// F06.4: a wire colour code has a name, two codes both names.
#[test]
fn a_wire_colour_has_a_name() {
    let own = [ColorCode { code: "LBU".into(), name: "light blue".into(), rgb: [120, 190, 240] }, ColorCode { code: "XX".into(), ..Default::default() }];
    let palette = Palette::new(&own);
    for (code, name) in [("BU", "blue"), ("gn/ye", "green-yellow"), ("lbu", "light blue"), ("WH/BU", "white/blue"), ("WH/LBU", "white/light blue"), ("XX", ""), ("WHXX", ""), ("7", ""), ("", "")] {
        assert_eq!(palette.name(code), name, "{code}");
    }
    openecraft_i18n::with_lang(openecraft_i18n::Lang::De, || assert_eq!(palette.name("WH/BU"), "weiß/blau"));
}

#[test]
fn a_colour_code_of_the_project_is_letters_and_none_of_iec_60757() {
    assert_eq!(own_color_code(" lbu "), Ok("LBU".to_string()));
    assert!(own_color_code("BU").is_err(), "IEC 60757 keeps its codes");
    assert!(own_color_code("").is_err() && own_color_code("L1").is_err() && own_color_code("LIGHTBLUE").is_err());
}

#[test]
fn the_uses_of_a_colour_code_are_counted_and_presets_keep_the_codes() {
    let mut prj = Project::new_default();
    prj.wire_defaults.colors = blues();
    assert_eq!(color_code_uses(&prj, "LBU"), 0);
    prj.potentials.iter_mut().find(|d| d.name == "N").unwrap().color = "LBU".into();
    let w = wire(&mut prj, 100.0, 100.0, 100.0, 140.0);
    wire_mut(&mut prj, w).color = "WH/LBU".into();
    prj.wire_defaults.color = "DBU".into();
    assert_eq!(color_code_uses(&prj, "lbu"), 2);
    assert_eq!(color_code_uses(&prj, "DBU"), 1);
    class(&mut prj, "Signal", "DBU", "");
    assert_eq!(color_code_uses(&prj, "DBU"), 2, "a connection class uses its colour too");
    prj.connection_classes.clear();
    prj.apply_preset(Preset::Iec60445);
    assert_eq!(prj.wire_defaults.colors, blues(), "a preset keeps the codes of the project");
    // Saved with the project.
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(back.wire_defaults.colors, blues());
}

#[test]
fn wires_are_exported_in_the_colour_of_a_code_of_the_project() {
    let mut prj = Project::new_default();
    prj.wire_defaults.colors = blues();
    prj.potentials.iter_mut().find(|d| d.name == "N").unwrap().color = "LBU".into();
    feed(&mut prj, "pot_n", "N");
    prj.wire_colors = true;
    let out = openecraft_core::svg::page_svg_with(&prj, &Analysis::build(&prj), 0);
    assert!(out.contains("#78bef0"), "light blue N wires");
    assert!(!out.contains("#1e5ad2"), "not the blue of IEC 60757");
}

/// A potential arrow, the breaker -Q1 with a red wire at its connection point 5 and perhaps an
/// interruption point: the wire colours after the arrow was deleted, with the netlists from before.
fn colour_after_a_deletion(interruption: bool) -> Option<String> {
    let mut prj = Project::new_default();
    sym(&mut prj, "pot_pe", 40.0, 40.0, "", "PE");
    sym(&mut prj, "cb3", 80.0, 80.0, "-Q1", "");
    if interruption {
        sym(&mut prj, "intr", 80.0, 40.0, "", "X");
    }
    let pin = prj.symbol("cb3").unwrap().pin_world(4, p(80.0, 80.0), 0, false);
    let w = wire(&mut prj, pin.x, pin.y, pin.x, pin.y + 20.0);
    wire_mut(&mut prj, w).color = "RD".into();
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    assert!(open.nets.iter().any(|n| n.pins.iter().any(|r| (r.sym, r.pin) == (1, 4))));
    prj.pages[0].symbols.remove(0);
    wire_colors(&prj, &nl, &open, None).get(&w).cloned()
}

#[test]
fn wire_colours_skip_pins_of_symbols_removed_since_the_netlist_was_built() {
    // The reference to the fifth connection point of -Q1 names the interruption point with its only one.
    assert_eq!(colour_after_a_deletion(true).as_deref(), Some("RD"));
    // … or no symbol at all.
    assert_eq!(colour_after_a_deletion(false).as_deref(), Some("RD"));
}

/// Where the page (`wire_colors`), the properties and `get_page` (`props_of_wire`) and the
/// connection list (`connections`: wire list, connection list, reports) give a wire another
/// colour or cross-section (#1059). A connection takes the colour of the wire at its first end
/// and the cross-section of a wire at one of its ends (the thinner one set on them).
fn disagreements(prj: &Project) -> Vec<String> {
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let canvas = wire_colors(prj, &nl, &open, None);
    let mut out = Vec::new();
    for w in prj.pages.iter().flat_map(|pg| &pg.wires).filter(|w| open.net_of_wire(w.id).is_some_and(|n| !n.fluid)) {
        let own = props_of_wire(prj, &nl, &open, w.id).color;
        if own != canvas.get(&w.id).cloned().unwrap_or_default() {
            out.push(format!("wire {}: page {:?}, properties {own:?}", w.id, canvas.get(&w.id)));
        }
    }
    for c in openecraft_core::netlist::connections(prj, &nl, &open) {
        let at = |p: openecraft_core::netlist::PinRef| {
            let q = p.world(prj)?;
            c.wires.iter().find_map(|&(pi, id)| prj.pages[pi].wires.iter().find(|w| pi == p.page && w.id == id && (w.a.same(q) || w.b.same(q))))
        };
        let ends: Vec<WireProps> = [c.a, c.b].into_iter().filter_map(at).map(|w| props_of_wire(prj, &nl, &open, w.id)).collect();
        let Some(first) = ends.first() else { continue };
        if first.color != c.color || !ends.iter().any(|e| e.cross_section == c.cross_section) {
            out.push(format!("connection {:?}: list ({:?}, {:?}), properties ({:?}, {:?})", c.key, c.color, c.cross_section, first.color, first.cross_section));
        }
    }
    out
}

#[test]
fn the_page_the_properties_and_the_connection_list_agree_in_every_example() {
    let mut projects: Vec<(&str, Project)> = openecraft_core::sample::EXAMPLES.iter().map(|e| (e.key, (e.build)())).collect();
    projects.push(("demo", openecraft_core::sample::demo_project()));
    for (key, prj) in &projects {
        let found = disagreements(prj);
        assert!(found.is_empty(), "{key}: {found:#?}");
    }
}

#[test]
fn a_cable_core_shows_its_colour_and_cross_section_in_the_connection_list_too() {
    // Before #1059 the list showed nothing for a core: its net took only what was set on a wire.
    let mut prj = Project::new_default();
    sym(&mut prj, "coil", 100.0, 100.0, "-K1", "");
    sym(&mut prj, "coil", 100.0, 160.0, "-K2", "");
    let w = wire(&mut prj, 100.0, 104.0, 100.0, 156.0);
    core(&mut prj, w, "-W1", "BN BU GNYE", "BN");
    prj.cables[0].cross_section = "1.5 mm²".into();
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let list = openecraft_core::netlist::connections(&prj, &nl, &open);
    assert_eq!(list.len(), 1);
    assert_eq!((list[0].color.as_str(), list[0].cross_section.as_str(), list[0].core.as_str()), ("BN", "1.5 mm²", "BN"));
    assert!(disagreements(&prj).is_empty(), "{:?}", disagreements(&prj));
    // A colour set on the core wins everywhere.
    wire_mut(&mut prj, w).color = "BK".into();
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    assert_eq!(openecraft_core::netlist::connections(&prj, &nl, &open)[0].color, "BK");
    assert!(disagreements(&prj).is_empty(), "{:?}", disagreements(&prj));
}

#[test]
fn a_core_named_with_a_colour_code_of_the_project_takes_it() {
    let mut prj = Project::new_default();
    prj.wire_defaults.colors.push(ColorCode { code: "LBU".into(), name: "light blue".into(), rgb: [120, 170, 230] });
    let (w1, _) = feed(&mut prj, "pot_l1", "L1");
    core(&mut prj, w1, "-W1", "LBU BN", "LBU");
    assert_eq!((props(&prj, w1).color.as_str(), props(&prj, w1).color_source), ("LBU", Source::Cable("-W1".into())));
}

#[test]
fn the_wire_colours_of_a_page_are_those_of_the_project() {
    let mut prj = openecraft_core::sample::demo_project();
    prj.wire_colors = true;
    // A colour set on one wire of a potential on several pages: its runs are read, not the net as a whole.
    let (page, id) = {
        let open = Netlist::build(&prj, false);
        let net = open.nets.iter().find(|n| n.wires.windows(2).any(|w| w[0].0 != w[1].0)).expect("a net on several pages");
        net.wires[0]
    };
    prj.pages[page].wires.iter_mut().find(|w| w.id == id).unwrap().color = "VT".into();
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let all = wire_colors(&prj, &nl, &open, None);
    assert_eq!(all[&id], "VT");
    for (i, page) in prj.pages.iter().enumerate() {
        let of_page: std::collections::HashMap<u64, String> = page.wires.iter().filter_map(|w| all.get_key_value(&w.id)).map(|(id, c)| (*id, c.clone())).collect();
        assert_eq!(wire_colors(&prj, &nl, &open, Some(i)), of_page, "page {}", page.name);
    }
}

#[test]
fn the_wire_colours_of_a_page_follow_the_project_while_the_netlist_stays() {
    // As in a drag: the project changes frame by frame under the netlists of the last analysis.
    let mut prj = openecraft_core::sample::demo_project();
    prj.wire_colors = true;
    // No wire sets a value: each page is known to have none until one is set.
    for w in prj.pages.iter_mut().flat_map(|pg| &mut pg.wires) {
        (w.color, w.cross_section, w.class) = Default::default();
    }
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let of_pages = |prj: &Project, nl: &Netlist, open: &Netlist| (0..prj.pages.len()).map(|i| wire_colors(prj, nl, open, Some(i))).collect::<Vec<_>>();
    let check = |prj: &Project, what: &str| {
        assert_eq!(of_pages(prj, &nl, &open), of_pages(prj, &nl.clone(), &open.clone()), "{what}");
        let all = wire_colors(prj, &nl, &open, None);
        assert_eq!(of_pages(prj, &nl, &open).into_iter().flatten().collect::<std::collections::HashMap<_, _>>(), all, "{what}");
    };
    check(&prj, "as built");
    let net = open.nets.iter().find(|n| n.wires.windows(2).any(|w| w[0].0 != w[1].0)).expect("a net on several pages").clone();
    let wire = |prj: &mut Project, (page, id): (usize, u64), f: &dyn Fn(&mut Wire)| f(prj.pages[page].wires.iter_mut().find(|w| w.id == id).unwrap());
    let last = *net.wires.last().unwrap();
    wire(&mut prj, last, &|w| w.color = "VT".into());
    check(&prj, "a colour set on another page");
    assert_eq!(wire_colors(&prj, &nl, &open, Some(last.0))[&last.1], "VT");
    wire(&mut prj, last, &|w| w.color.clear());
    check(&prj, "and taken away");
    prj.potentials.iter_mut().for_each(|d| d.color = "OG".into());
    check(&prj, "the colours of the potentials");
    let gone = net.wires[0];
    prj.pages[gone.0].wires.retain(|w| w.id != gone.1);
    check(&prj, "a wire deleted");
}

/// F06.12: L1 through a fuse, a terminal on another page and a main contact, the net of 1L1 apart.
#[test]
fn a_connection_is_followed_as_net_signal_and_potential() {
    let mut prj = Project::new_default();
    let (supply, fused) = branch(&mut prj, "fuse");
    // Over an interruption point to a second page, through a main contact there to a load.
    let pin = prj.symbol("intr").unwrap().pin_world(0, p(0.0, 0.0), 0, false);
    sym(&mut prj, "intr", 100.0 - pin.x, 140.0 - pin.y, "", "L1.1");
    let there = prj.new_id();
    prj.pages.push(Page::new(there, "2", "", PageKind::Schematic));
    let mut at = |key: &str, y: f32, tag: &str, label: &str| {
        let id = prj.new_id();
        prj.pages[1].symbols.push(SymbolInst { id, sym: key.into(), pos: p(100.0, y), tag: tag.into(), label: label.into(), ..Default::default() });
    };
    at("intr", 60.0, "", "L1.1");
    at("main1", 100.0, "-Q1", "");
    let symbols = prj.symbol_table();
    let pins = |prj: &Project, i: usize| -> Vec<openecraft_core::geom::P> {
        let s = &prj.pages[1].symbols[i];
        let d = symbols.get(&s.sym).unwrap();
        (0..d.pins.len()).map(|k| d.pin_world(k, s.pos, s.rot, s.mirror)).collect()
    };
    let (point, poles) = (pins(&prj, 0)[0], pins(&prj, 1));
    let (before, after) = (prj.new_id(), prj.new_id());
    prj.pages[1].wires.push(Wire { id: before, a: point, b: poles[0], ..Default::default() });
    prj.pages[1].wires.push(Wire { id: after, a: poles[1], b: poles[1] + p(0.0, 20.0), ..Default::default() });
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let wires = |wire: u64, extent| -> Vec<u64> {
        let mut v: Vec<u64> = track(&prj, &nl, &open, wire, extent).unwrap().wires.into_iter().map(|w| w.1).collect();
        v.sort_unstable();
        v
    };
    assert_eq!(wires(fused, Extent::Net), [fused, before], "over the interruption point");
    assert_eq!(wires(supply, Extent::Net), [supply]);
    assert_eq!(wires(supply, Extent::Signal), [supply, fused, before], "through the fuse, up to the main contact");
    assert_eq!(wires(after, Extent::Signal), [after]);
    assert_eq!(wires(after, Extent::Potential), [supply, fused, before, after]);
    assert_eq!(track(&prj, &nl, &open, after, Extent::Net).unwrap().potential, "L1");
    assert!(track(&prj, &nl, &open, 999_999, Extent::Net).is_none());
    // A potential of its own behind the fuse is another one.
    sym(&mut prj, "pot_l1", 100.0, 136.0, "", "1L1");
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let found = track(&prj, &nl, &open, supply, Extent::Potential).unwrap();
    assert_eq!(found.wires.iter().map(|w| w.1).collect::<Vec<_>>(), [supply]);
}

/// F06.4: wire type and part come from the wire or its point, else the class, the potential, the project; each
/// level wins in turn and is named, and a project without them is stored as before.
#[test]
fn wire_type_and_part_have_a_default_on_every_level() {
    use openecraft_core::potentials::{data_of_wire, ConnectionClass, WireData};
    let mut prj = Project::new_default();
    let (_, fused) = branch(&mut prj, "fuse");
    sym(&mut prj, "lamp", 100.0, 144.0, "-P1", "");
    prj.fix_next_id();
    let before = prj.to_json();
    let data = |prj: &Project| -> WireData { data_of_wire(prj, &Netlist::build(prj, true), &Netlist::build(prj, false), fused) };
    let listed = |prj: &Project| {
        let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
        let all = openecraft_core::netlist::connections(prj, &nl, &open);
        let c = all.iter().find(|c| c.wires.iter().any(|w| w.1 == fused)).expect("from the fuse to the lamp");
        (c.wire_type.clone(), c.part.clone())
    };
    let expect = |prj: &Project, name: &str, source: Source| {
        let d = data(prj);
        assert_eq!((d.wire_type.as_str(), d.part.as_str()), (format!("T-{name}").as_str(), format!("P-{name}").as_str()));
        assert_eq!((&d.wire_type_source, &d.part_source), (&source, &source));
        assert_eq!(listed(prj), (d.wire_type, d.part));
    };
    assert_eq!(data(&prj), WireData::default());
    // The project default is for connections without a defined potential.
    (prj.wire_defaults.wire_type, prj.wire_defaults.part) = ("T-project".into(), "P-project".into());
    assert_eq!(listed(&prj), (String::new(), String::new()));
    let defs = std::mem::take(&mut prj.potentials);
    expect(&prj, "project", Source::Default);
    prj.potentials = defs;
    let l1 = prj.potentials.iter_mut().find(|d| d.name == "L1").unwrap();
    (l1.wire_type, l1.part) = ("T-potential".into(), "P-potential".into());
    expect(&prj, "potential", Source::Potential("L1".into()));
    prj.connection_classes.push(ConnectionClass { name: "Main".into(), wire_type: "T-class".into(), part: "P-class".into(), ..Default::default() });
    let wire = |prj: &mut Project, f: &dyn Fn(&mut Wire)| f(prj.pages[0].wires.iter_mut().find(|w| w.id == fused).unwrap());
    wire(&mut prj, &|w| w.class = "Main".into());
    expect(&prj, "class", Source::Class("Main".into()));
    let reloaded = Project::read_json(&prj.to_json()).unwrap();
    expect(&reloaded, "class", Source::Class("Main".into()));
    wire(&mut prj, &|w| w.wire_type = "T-own".into());
    let id = prj.new_id();
    let mut cd = openecraft_core::model::ConnDef { id, pos: p(100.0, 130.0), part: "P-own".into(), ..Default::default() };
    cd.bind(&prj.pages[0].wires);
    prj.pages[0].conn_defs.push(cd);
    expect(&prj, "own", Source::Manual);
    let clean = Project::read_json(&before).unwrap();
    assert!(!clean.to_json().contains("wire_type"), "left out while empty");
}

/// D-06-1: the project default passes on through a defined potential for each of the four values the potential
/// leaves open, in a new project; what the potential, the class or the wire sets wins.
#[test]
fn the_project_default_passes_on_through_a_defined_potential() {
    use openecraft_core::potentials::{changed_by_defaults, data_of_wire, ConnectionClass, Preset};
    assert!(Project::new_with_id().wire_defaults.through_potentials, "on in a new project");
    assert!(openecraft_core::project_templates::builtin(openecraft_core::project_templates::BUILTIN[0].0).unwrap().wire_defaults.through_potentials);
    let mut prj = Project::new_default();
    let (_, fused) = branch(&mut prj, "fuse");
    sym(&mut prj, "lamp", 100.0, 144.0, "-P1", "");
    prj.fix_next_id();
    let d = &mut prj.wire_defaults;
    (d.color, d.cross_section, d.wire_type, d.part) = ("WH".into(), "1 mm²".into(), "T-project".into(), "P-project".into());
    let l1 = |prj: &mut Project, f: &dyn Fn(&mut PotentialDef)| f(prj.potentials.iter_mut().find(|d| d.name == "L1").unwrap());
    l1(&mut prj, &|d| (d.color, d.cross_section) = Default::default());
    let values = |prj: &Project| {
        let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
        let (p, d) = (props(prj, fused), data_of_wire(prj, &nl, &open, fused));
        let c = openecraft_core::netlist::connections(prj, &nl, &open).into_iter().find(|c| c.wires.iter().any(|w| w.1 == fused)).unwrap();
        assert_eq!([&c.color, &c.cross_section, &c.wire_type, &c.part], [&p.color, &p.cross_section, &d.wire_type, &d.part], "the list shows what the wire does");
        [(p.color, p.color_source), (p.cross_section, p.cross_section_source), (d.wire_type, d.wire_type_source), (d.part, d.part_source)]
    };
    let empty = || (String::new(), Source::None);
    assert_eq!(values(&prj), [empty(), empty(), empty(), empty()], "off: as before");
    let n = changed_by_defaults(&prj, true);
    assert!(n > 0);
    prj.wire_defaults.through_potentials = true;
    assert_eq!((changed_by_defaults(&prj, true), changed_by_defaults(&prj, false)), (0, n));
    let project = ["WH", "1 mm²", "T-project", "P-project"].map(|v| (v.to_string(), Source::Default));
    assert_eq!(values(&prj), project);
    // One value at a time set at the potential: only that one changes.
    type Field = fn(&mut PotentialDef) -> &mut String;
    let fields: [(Field, &str); 4] = [(|d| &mut d.color, "BK"), (|d| &mut d.cross_section, "6 mm²"), (|d| &mut d.wire_type, "T-own"), (|d| &mut d.part, "P-own")];
    for (i, (field, value)) in fields.into_iter().enumerate() {
        let mut one = prj.clone();
        l1(&mut one, &|d| *field(d) = value.into());
        let mut expected = project.clone();
        expected[i] = (value.into(), Source::Potential("L1".into()));
        assert_eq!(values(&one), expected);
    }
    prj.connection_classes.push(ConnectionClass { name: "Main".into(), color: "RD".into(), part: "P-class".into(), ..Default::default() });
    prj.pages[0].wires.iter_mut().find(|w| w.id == fused).unwrap().class = "Main".into();
    let v = values(&prj);
    assert_eq!((v[0].0.as_str(), v[1].0.as_str(), v[2].0.as_str(), v[3].0.as_str()), ("RD", "1 mm²", "T-project", "P-class"));
    prj.apply_preset(Preset::ALL[0]);
    assert!(prj.wire_defaults.through_potentials, "a preset leaves it as it is");
}

/// D-06-1: a file from before does not know the setting: it opens with the connections it had and is stored without it.
#[test]
fn a_project_from_before_keeps_its_connections() {
    use openecraft_core::potentials::changed_by_defaults;
    let mut old = openecraft_core::sample::demo_project();
    old.potentials.iter_mut().for_each(|d| (d.color, d.cross_section) = Default::default());
    old.wire_defaults.part = "LAPP.1".into();
    let text = old.to_json();
    assert!(!text.contains("through_potentials"));
    let list = |prj: &Project| {
        let an = Analysis::build(prj);
        an.connections.iter().map(|c| (c.key, c.color.clone(), c.cross_section.clone(), c.wire_type.clone(), c.part.clone())).collect::<Vec<_>>()
    };
    let opened = Project::read_json(&text).unwrap();
    assert!(!opened.wire_defaults.through_potentials);
    assert_eq!(list(&opened), list(&old));
    assert!(changed_by_defaults(&opened, true) > 0, "the setting would change it");
    // A scheme of a new project does not switch it on.
    let mut taken = opened.clone();
    let scheme = openecraft_core::settings_scheme::export(&Project::new_with_id());
    openecraft_core::settings_scheme::apply(&mut taken, &scheme).unwrap();
    assert!(!taken.wire_defaults.through_potentials);
}

/// D-06-1: green-yellow is chosen, never taken from the default of the other wires.
#[test]
fn a_protective_conductor_takes_no_default_colour() {
    let mut prj = Project::new_default();
    sym(&mut prj, "pot_l1", 100.0, 96.0, "", "EARTH");
    let w = wire(&mut prj, 100.0, 100.0, 100.0, 116.0);
    prj.potentials.push(PotentialDef { name: "EARTH".into(), kind: PotentialKind::Pe, ..Default::default() });
    prj.wire_defaults.through_potentials = true;
    let p = props(&prj, w);
    assert_eq!((p.color.as_str(), p.cross_section.as_str()), ("", "0.75 mm²"));
}

/// F06.12: a consumer between two potentials that do not go together is reported; without stated counter potentials
/// nothing is, a protective conductor and a named one are right.
#[test]
fn a_consumer_between_wrong_potentials_is_reported() {
    use openecraft_core::potentials::wrong_pairs;
    let mut prj = Project::new_default();
    sym(&mut prj, "lamp", 100.0, 100.0, "-P1", "");
    let def = prj.symbol("lamp").unwrap();
    for (i, name) in [(0, "L1"), (1, "0V")] {
        let at = def.pin_world(i, p(100.0, 100.0), 0, false);
        let pin = prj.symbol("pot").unwrap().pin_world(0, p(0.0, 0.0), 0, false);
        sym(&mut prj, "pot", at.x - pin.x, at.y - pin.y, "", name);
    }
    let found = |prj: &Project| wrong_pairs(prj, &Netlist::build(prj, true)).into_iter().map(|w| (w.tag, w.potential, w.other)).collect::<Vec<_>>();
    let set = |prj: &mut Project, name: &str, f: &dyn Fn(&mut PotentialDef)| f(prj.potentials.iter_mut().find(|d| d.name == name).unwrap());
    let wrong = || vec![("-P1".to_string(), "L1".to_string(), "0V".to_string())];
    assert_eq!(found(&prj), [], "not stated");
    set(&mut prj, "L1", &|d| d.counters = vec!["N".into(), "L2".into()]);
    assert_eq!(found(&prj), wrong());
    let said = openecraft_analysis::checked_analysis(&prj).issues.iter().map(|i| i.message()).filter(|m| m.contains("counter potential")).collect::<Vec<_>>();
    assert_eq!(said, ["-P1 is connected to L1 and 0V, which is no counter potential of L1"]);
    set(&mut prj, "0V", &|d| d.counters = vec!["L1".into()]);
    assert_eq!(found(&prj), [], "one of the two names the other");
    set(&mut prj, "0V", &|d| d.counters.clear());
    set(&mut prj, "0V", &|d| d.kind = PotentialKind::Pe);
    assert_eq!(found(&prj), [], "a protective conductor");
    openecraft_core::potentials::rename_counters(&mut prj.potentials, "N", "N1");
    assert_eq!(prj.potential("L1").unwrap().counters, ["N1", "L2"]);
    let read = Project::read_json(&prj.to_json()).unwrap();
    assert_eq!(read.potentials, prj.potentials);
    assert!(!Project::new_default().to_json().contains("counters"));
}

/// F06.12: the places of a potential are its symbols and interruption points on every page, defined or not.
#[test]
fn a_potential_is_found_at_its_places_on_every_page() {
    use openecraft_core::potentials::places;
    let mut prj = Project::new_default();
    branch(&mut prj, "fuse");
    sym(&mut prj, "pot_l1", 40.0, 96.0, "", "X9");
    let first = wire(&mut prj, 40.0, 100.0, 40.0, 116.0);
    let pin = prj.symbol("intr").unwrap().pin_world(0, p(0.0, 0.0), 0, false);
    sym(&mut prj, "intr", 40.0 - pin.x, 116.0 - pin.y, "", "X9");
    let id = prj.new_id();
    let mut page = Page::new(id, "2", "", PageKind::Schematic);
    let far = SymbolInst { id: prj.new_id(), ..prj.pages[0].symbols.last().unwrap().clone() };
    page.symbols.push(far.clone());
    prj.pages.push(page);
    let all = places(&prj, &Netlist::build(&prj, true));
    let of = |name: &str| all.iter().find(|p| p.name == name).unwrap_or_else(|| panic!("{name} in {all:?}"));
    let ids = |name: &str| of(name).symbols.iter().map(|q| prj.pages[q.page].symbols[q.sym].id).collect::<Vec<_>>();
    assert!(prj.potential("X9").is_none(), "without a definition");
    assert_eq!((ids("X9").len(), of("X9").pages()), (3, vec![0, 1]));
    assert_eq!(*ids("X9").last().unwrap(), far.id);
    assert_eq!(of("X9").wires, [(0, first)]);
    assert_eq!((ids("L1").len(), of("L1").pages()), (1, vec![0]));
    assert!(of("N").symbols.is_empty() && of("N").wires.is_empty(), "defined, but not drawn");
}

/// F06.6: the layer of a definition point comes before that of the potential, and renaming or removing the
/// layer reaches both.
#[test]
fn a_connection_takes_the_layer_of_its_point_or_potential() {
    use openecraft_core::{graphics, potentials::wire_layers};
    let mut prj = Project::new_default();
    let (supply, fused) = branch(&mut prj, "fuse");
    let on = |prj: &Project, wire: u64| wire_layers(prj, &Netlist::build(prj, true), &Netlist::build(prj, false), 0).get(&wire).cloned().unwrap_or_default();
    assert_eq!(on(&prj, supply), "");
    prj.layers.extend(["Power", "Special"].map(graphics::Layer::new));
    prj.potentials.iter_mut().find(|d| d.name == "L1").unwrap().layer = "Power".into();
    assert_eq!((on(&prj, supply), on(&prj, fused)), ("Power".into(), "Power".into()), "passed on through the fuse");
    let id = prj.new_id();
    prj.pages[0].conn_defs.push(ConnDef { id, pos: p(100.0, 132.0), line: fused, t: 0.5, layer: "Special".into(), ..Default::default() });
    assert_eq!((on(&prj, supply), on(&prj, fused)), ("Power".into(), "Special".into()));
    assert_eq!((graphics::layer_count(&prj, "Power"), graphics::layer_count(&prj, "Special")), (1, 1));
    graphics::rename_layer(&mut prj, "Power", "Mains");
    graphics::rename_layer(&mut prj, "Special", "Extra");
    assert_eq!((on(&prj, supply), on(&prj, fused)), ("Mains".into(), "Extra".into()));
    let read = Project::read_json(&prj.to_json()).unwrap();
    assert_eq!((on(&read, supply), on(&read, fused)), ("Mains".into(), "Extra".into()));
    graphics::remove_layer(&mut prj, "Extra");
    assert_eq!(on(&prj, fused), "Mains");
    // Of two points on one connection the one nearer the source gives the layer, whatever their order.
    sym(&mut prj, "lamp", 100.0, 144.0, "-P1", "");
    prj.pages[0].conn_defs.clear();
    for (y, layer) in [(138.0, "Mains"), (126.0, "Near")] {
        let id = prj.new_id();
        prj.pages[0].conn_defs.push(ConnDef { id, pos: p(100.0, y), line: fused, t: (y - 124.0) / 16.0, layer: layer.into(), ..Default::default() });
    }
    assert_eq!(on(&prj, fused), "Near");
}
