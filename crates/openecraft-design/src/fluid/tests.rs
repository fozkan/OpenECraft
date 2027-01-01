use super::*;
use crate::issue::Severity;
use crate::geom::{p, P};
use crate::model::{DeviceData, SymbolInst, Wire};

#[test]
fn imported_fluid_roles_override_numbers_without_changing_designations() {
    use crate::symlib::{UserPin, UserSymbol};
    use crate::symbols::SymbolDomain;
    let mut prj = Project::default();
    prj.symbols.push(UserSymbol {
        key: "user:silencer".into(), domain: SymbolDomain::Fluid,
        pins: vec![UserPin { pos: p(0., 0.), label: "1".into(), internal: false, ..Default::default() }],
        fluid_ports: [(0, PortKind::Exhaust)].into_iter().collect(), ..Default::default()
    });
    prj.pages[0].symbols.push(SymbolInst { id: 1, sym: "user:silencer".into(), pins: vec!["1".into()], ..Default::default() });
    let pin = PinRef { page: 0, sym: 0, pin: 0 };
    assert_eq!(kind_of_pin(&prj, pin), Some(PortKind::Exhaust));
    let restored = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(kind_of_pin(&restored, pin), Some(PortKind::Exhaust));
    assert_eq!(restored.pages[0].symbols[0].pins, ["1"]);
    prj.symbols[0].fluid_ports.clear();
    assert_eq!(kind_of_pin(&prj, pin), Some(PortKind::Pressure));
}

fn sym(id: u64, key: &str, pos: P, tag: &str) -> SymbolInst {
    let def = crate::symbols::builtin(key).unwrap();
    SymbolInst { id, sym: key.into(), pos, tag: tag.into(), pins: def.pins.iter().map(|x| x.label.to_string()).collect(), ..Default::default() }
}

fn wire(id: u64, a: P, b: P) -> Wire {
    Wire { id, a, b, ..Default::default() }
}

/// Air supply → 5/2 valve → double-acting cylinder, and a coil with a 24 V supply.
fn pneumatics() -> Project {
    let mut prj = Project { next_id: 100, ..Default::default() };
    let pg = &mut prj.pages[0];
    pg.symbols.push(sym(1, "fl_valve52", p(100.0, 100.0), "-QM1"));
    pg.symbols.push(sym(2, "fl_source", p(104.0, 120.0), "-GQ1"));
    pg.symbols.push(sym(3, "fl_cylinder", p(104.0, 60.0), "-MM1"));
    pg.symbols.push(sym(4, "coil", p(200.0, 100.0), "-MB1"));
    pg.symbols.push(SymbolInst { label: "+24V".into(), ..sym(5, "pot_24", p(200.0, 40.0), "") });
    // Supply to port 1, port 4 to cylinder port 1, port 2 to cylinder port 2.
    pg.wires.push(wire(10, p(104.0, 108.0), p(104.0, 124.0)));
    pg.wires.push(wire(11, p(104.0, 92.0), p(104.0, 64.0)));
    pg.wires.push(wire(12, p(108.0, 92.0), p(108.0, 80.0)));
    pg.wires.push(wire(13, p(108.0, 80.0), p(120.0, 80.0)));
    pg.wires.push(wire(14, p(120.0, 80.0), p(120.0, 64.0)));
    pg.wires.push(wire(15, p(200.0, 44.0), p(200.0, 96.0)));
    prj
}

#[test]
fn hoses_form_their_own_nets() {
    let prj = pneumatics();
    let nl = Netlist::build(&prj, false);
    let fluid: Vec<&Net> = nl.nets.iter().filter(|n| n.fluid && !n.wires.is_empty()).collect();
    assert_eq!(fluid.len(), 3);
    assert!(fluid.iter().all(|n| n.name.starts_with('F') && !n.mixed));
    let coil = &nl.nets[nl.pin_net[&(4, 0)]];
    assert!(!coil.fluid);
    assert_eq!(coil.name, "+24V");
    let hoses = hoses(&prj, &nl);
    assert_eq!(hoses.len(), 3);
    assert!(hoses.iter().any(|h| h.from == "-QM1:2" && h.to == "-MM1:2" || h.from == "-MM1:2" && h.to == "-QM1:2"));
    assert!(hoses.iter().all(|h| h.medium == Medium::CompressedAir && h.size == "8 mm" && h.color == "BU"));
    // Electrical connections leave the hoses out.
    let bridged = Netlist::build(&prj, true);
    let conns = crate::netlist::connections(&prj, &bridged, &nl);
    assert!(conns.iter().all(|c| !pin_designation(&prj, c.a).starts_with("-QM1")));
}

#[test]
fn hose_properties_come_from_the_wires() {
    let mut prj = pneumatics();
    let w = prj.pages[0].wires.iter_mut().find(|w| w.id == 13).unwrap();
    w.medium = Some(Medium::Vacuum);
    w.cross_section = "6 mm".into();
    w.length = 1.25;
    let nl = Netlist::build(&prj, false);
    let h = hoses(&prj, &nl).into_iter().find(|h| h.from.contains(":2") && h.to.contains(":2")).unwrap();
    assert_eq!((h.medium, h.size.as_str(), h.length), (Medium::Vacuum, "6 mm", 1.25));
    // Hoses without length are reported, the one with a length is not.
    let msgs: Vec<String> = problems(&prj, &nl, &hoses(&prj, &nl)).into_iter().map(|x| x.1).filter(|m| m.contains("without length")).collect();
    assert_eq!(msgs.len(), 2, "{msgs:?}");
}

#[test]
fn hoses_are_numbered_apart_from_the_wires() {
    let mut prj = pneumatics();
    let open = Netlist::build(&prj, false);
    let bridged = Netlist::build(&prj, true);
    crate::wirenum::renumber(&mut prj, &open, &bridged, false);
    let numbers = |prj: &Project, ids: &[u64]| -> Vec<String> {
        let n = crate::wirenum::wire_numbers(prj, &open, None);
        ids.iter().map(|id| n.get(id).cloned().unwrap_or_default()).collect()
    };
    let mut hoses = numbers(&prj, &[10, 11, 12]);
    hoses.sort();
    assert_eq!(hoses, ["H1", "H2", "H3"]);
    // All segments of a hose carry its number.
    let h = numbers(&prj, &[12])[0].clone();
    assert_eq!(numbers(&prj, &[13, 14]), [h.clone(), h]);
    assert_eq!(numbers(&prj, &[15]), ["1"]);
}

#[test]
fn fluid_ports_on_electrical_nets_are_errors() {
    let mut prj = pneumatics();
    // Valve port 5 to the coil's A2.
    prj.pages[0].wires.push(wire(16, p(100.0, 108.0), p(200.0, 104.0)));
    let nl = Netlist::build(&prj, false);
    let mixed: Vec<&Net> = nl.nets.iter().filter(|n| n.mixed).collect();
    assert_eq!(mixed.len(), 1);
    assert!(mixed[0].name.starts_with('N'));
    assert!(problems(&prj, &nl, &hoses(&prj, &nl)).iter().any(|(sev, m, _)| *sev == Severity::Error && m.contains("-QM1:5")));
    assert!(hoses(&prj, &nl).iter().all(|h| !h.from.contains(":5") && !h.to.contains(":5")));
}

#[test]
fn media_codes_round_trip() {
    for m in Medium::ALL {
        assert_eq!(Medium::from_code(m.code()), Some(m));
    }
    assert_eq!(Medium::from_code("Hydraulic oil"), Some(Medium::HydraulicOil));
    assert_eq!(Medium::from_code("lava"), None);
}

fn wire_mut(prj: &mut Project, id: u64) -> &mut Wire {
    prj.pages[0].wires.iter_mut().find(|w| w.id == id).unwrap()
}

fn messages(prj: &Project) -> Vec<(Severity, String)> {
    let nl = Netlist::build(prj, false);
    problems(prj, &nl, &hoses(prj, &nl)).into_iter().map(|(s, m, _)| (s, m)).collect()
}

#[test]
fn the_fluid_netlist_classifies_ports_and_lines() {
    let prj = pneumatics();
    let nl = Netlist::build(&prj, false);
    let nets = fluid_nets(&prj, &nl);
    assert_eq!(nets.len(), 3);
    let supply = nets.iter().find(|n| n.ports.iter().any(|p| p.designation == "-GQ1:1")).unwrap();
    assert_eq!(supply.line, LineKind::Pressure);
    let kinds: Vec<(&str, PortKind)> = supply.ports.iter().map(|p| (p.designation.as_str(), p.kind)).collect();
    assert!(kinds.contains(&("-GQ1:1", PortKind::Supply)) && kinds.contains(&("-QM1:1", PortKind::Pressure)), "{kinds:?}");
    let working: Vec<&FluidNet> = nets.iter().filter(|n| n.line == LineKind::Working).collect();
    assert_eq!(working.len(), 2);
    assert!(working.iter().all(|n| n.branches() == 0 && n.medium == Medium::CompressedAir));
    let def = crate::symbols::builtin("fl_valve42").unwrap();
    assert_eq!([port_kind(def, "T"), port_kind(def, "X"), port_kind(def, "A")], [PortKind::Return, PortKind::Pilot, PortKind::Working]);
}

#[test]
fn pressure_lines_on_the_exhaust_are_errors() {
    let mut prj = pneumatics();
    // Valve exhaust 3 onto the supply line.
    prj.pages[0].wires.push(wire(16, p(108.0, 108.0), p(104.0, 116.0)));
    let msgs = messages(&prj);
    assert!(msgs.iter().any(|(s, m)| *s == Severity::Error && m.contains("pressure line") && m.contains("-QM1:3")), "{msgs:?}");
    let nl = Netlist::build(&prj, false);
    let supply = fluid_nets(&prj, &nl).into_iter().find(|n| n.ports.iter().any(|p| p.designation == "-QM1:3")).unwrap();
    assert_eq!(supply.branches(), 1);
}

#[test]
fn media_and_sizes_must_agree() {
    let mut prj = pneumatics();
    wire_mut(&mut prj, 12).medium = Some(Medium::Vacuum);
    wire_mut(&mut prj, 13).medium = Some(Medium::Water);
    wire_mut(&mut prj, 13).cross_section = "6 mm".into();
    wire_mut(&mut prj, 14).cross_section = "8 mm".into();
    let msgs = messages(&prj);
    assert!(msgs.iter().any(|(s, m)| *s == Severity::Warning && m.contains("different media on its wires")), "{msgs:?}");
    assert!(msgs.iter().any(|(_, m)| m.contains("different nominal sizes")));
    // The valve and the cylinder see vacuum on one port and compressed air on the others.
    assert!(msgs.iter().any(|(_, m)| m.starts_with("-QM1: ports with different media")));
    assert!(msgs.iter().any(|(_, m)| m.starts_with("-MM1: ports with different media")));
}

#[test]
fn hose_ratings_are_checked_against_the_operating_pressure() {
    let mut prj = pneumatics();
    prj.fluid.pressure = 6.0;
    wire_mut(&mut prj, 11).hose = Some(HoseConfig { pressure: 4.0, ..Default::default() });
    let rated = |prj: &Project| messages(prj).into_iter().filter(|(s, m)| *s == Severity::Error && m.contains("rated for 4 bar")).count();
    assert_eq!(rated(&prj), 1);
    prj.fluid.pressure = 0.0;
    assert_eq!(rated(&prj), 0);
}

#[test]
fn tubes_are_routed_in_the_panel_layout() {
    use crate::panel::{Enclosure, ItemKind, PanelItem};
    let mut prj = pneumatics();
    let item = |id, tag: &str, x| PanelItem { id, kind: ItemKind::Device, tag: tag.into(), x, y: 100.0, w: 40.0, h: 60.0, d: 50.0, ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 50, items: vec![item(51, "-QM1", 100.0), item(52, "-MM1", 300.0)], ..Default::default() });
    let nl = Netlist::build(&prj, false);
    let hs = hoses(&prj, &nl);
    let to_cylinder: Vec<&Hose> = hs.iter().filter(|h| h.from.starts_with("-QM1") && h.to.starts_with("-MM1") || h.to.starts_with("-QM1") && h.from.starts_with("-MM1")).collect();
    assert_eq!(to_cylinder.len(), 2);
    let r = to_cylinder[0].routed.as_ref().expect("routed");
    // 200 mm across the plate, 2 × 50 mm to the plate and 100 mm reserve.
    assert!((r.length - 0.4).abs() < 1e-4, "{r:?}");
    assert_eq!(to_cylinder[0].effective_length(), r.length);
    // The supply is not placed: not routed, reported without length.
    assert!(hs.iter().any(|h| h.from.starts_with("-GQ1") || h.to.starts_with("-GQ1")));
    assert!(hs.iter().filter(|h| h.routed.is_none()).all(|h| h.effective_length() == 0.0));
    // A set length shorter than the route is a warning.
    wire_mut(&mut prj, 11).length = 0.3;
    assert!(messages(&prj).iter().any(|(s, m)| *s == Severity::Warning && m.contains("shorter than the routed 0.40 m")));
}

/// The pneumatics with the valve in valve terminal -KH1 (its coil -MB1 linked to it)
/// in +A, the air supply in +B bayed to the right of it, the cylinder in the field.
fn pneumatics_in_line_up() -> Project {
    use crate::panel::{bay_right_of, new_enclosure, place_device_on, Face};
    let mut prj = pneumatics();
    crate::parts::ensure_in_project(&mut prj, &crate::parts::PartsDb::default(), "GEN.VLV-52-24DC");
    let part = crate::parts::PartRef { number: "GEN.VLV-52-24DC".into(), count: 1, total:false, ..Default::default() };
    prj.devices.insert("-QM1".into(), DeviceData { parts: vec![part], ..Default::default() });
    prj.fluid.groups.push(crate::electrofluid::DeviceGroup { tag: "-KH1".into(), members: vec!["-QM1".into()], ..Default::default() });
    prj.fluid.links.insert("-QM1".into(), vec!["-MB1".into()]);
    for name in ["+A", "+B"] {
        let e = new_enclosure(&mut prj, "", name);
        prj.layout.enclosures.push(e);
    }
    bay_right_of(&mut prj, 1, 0);
    place_device_on(&mut prj, 1, "-GQ1", p(100.0, 300.0), Face::Plate);
    prj
}

#[test]
fn valve_terminals_and_coils_are_placed_with_their_group() {
    use crate::panel::{device_size, devices_to_place, locate, place_device};
    let mut prj = pneumatics_in_line_up();
    // The valve has mounting data now; the terminal is as wide as its valves.
    assert_eq!(device_size(&prj, "-QM1").map(|s| (s.w, s.h)), Some((26.0, 110.0)));
    assert_eq!(device_size(&prj, "-KH1").map(|s| (s.w, s.h, s.d)), Some((26.0, 110.0, 64.0)));
    let todo = |prj: &Project| devices_to_place(prj).into_iter().map(|d| d.tag).collect::<Vec<_>>();
    assert_eq!(todo(&prj), ["-KH1", "-QM1"]);
    place_device(&mut prj, 0, "-KH1", p(200.0, 300.0)).unwrap();
    assert!(todo(&prj).is_empty(), "members of a placed terminal are placed");
    let kh1 = prj.layout.find_device("-KH1").map(|(_, i)| i.id);
    assert_eq!(locate(&prj, "-QM1").map(|(e, i)| (e, i.id)), kh1.map(|id| (0, id)));
    assert_eq!(locate(&prj, "-MB1").map(|(_, i)| i.id), kh1, "the coil sits on its valve");
    assert!(locate(&prj, "-MM1").is_none());
}

#[test]
fn tubing_adds_up_cut_lengths_and_fittings() {
    let mut prj = pneumatics();
    prj.fluid.allowance = 10.0;
    for w in &mut prj.pages[0].wires {
        w.length = 1.0;
        w.hose = Some(HoseConfig { line: LineType::Tube, part: "PUN-8".into(), fitting_a: "QS-8".into(), fitting_b: "QSL-8".into(), ..Default::default() });
    }
    let nl = Netlist::build(&prj, false);
    let hs = hoses(&prj, &nl);
    assert!((hs[0].cut_length(prj.fluid.allowance) - 1.02).abs() < 1e-5);
    let t = tubing(&prj, &hs);
    assert_eq!(t.len(), 1);
    assert_eq!((t[0].line, t[0].part.as_str(), t[0].pieces), (LineType::Tube, "PUN-8", 3));
    assert!((t[0].length - 3.06).abs() < 1e-4);
    assert_eq!(t[0].fittings.get("QS-8"), Some(&3));
    assert_eq!(t[0].fittings.get("QSL-8"), Some(&3));
    // The configuration is stored with the project.
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(back.pages[0].wires[0].hose, prj.pages[0].wires[0].hose);
    assert_eq!(LineType::from_code("pipe"), Some(LineType::Pipe));
}

#[test]
fn a_hose_on_a_core_the_line_no_longer_has_keeps_the_number_of_its_net() {
    use crate::model::line::LineMedia;
    let mut prj = pneumatics();
    let nl = Netlist::build(&prj, false);
    let keys = hose_keys(&prj, &nl);
    let plain = hoses(&prj, &nl);
    prj.cables.push(crate::model::Cable { id: 50, tag: "-H1".into(), cores: "1 2".into(), media: LineMedia::Hose, ..Default::default() });
    prj.cables[0].core_row_mut("1", || 51).unwrap().connection = Some(keys[0]);
    prj.cables[0].core_row_mut("2", || 52).unwrap().connection = Some(keys[1]);
    let numbers = |prj: &Project| -> Vec<String> { hoses(prj, &nl).into_iter().map(|h| h.number).collect() };
    assert_eq!(numbers(&prj)[..2], ["-H1:1", "-H1:2"]);
    prj.cables[0].cores = "1".into();
    assert_eq!(numbers(&prj)[..2], ["-H1".to_string(), plain[1].number.clone()]);
}

/// The pneumatic circuit with a valve with G1/4 ports and a cylinder with G1/8 ports, and fittings for them.
fn sized_pneumatics() -> Project {
    use openecraft_parts::{FnKind, FunctionTemplate, Part};
    let part = |number: &str, kind: FnKind, pins: &str, sizes: &str| Part { number: number.into(), functions: vec![FunctionTemplate { sizes: sizes.into(), ..FunctionTemplate::new(kind, pins) }], ..Default::default() };
    let mut prj = pneumatics();
    prj.parts.push(part("T.VALVE", FnKind::Valve, "1 2 3 4 5", "G 1/4"));
    prj.parts.push(part("T.CYL", FnKind::Cylinder, "1 2", "G1/8"));
    prj.parts.push(part("T.PUSH", FnKind::Cylinder, "1 2", "10 mm"));
    prj.parts.push(part("T.G14-8", FnKind::FluidComponent, "1 2", "G1/4; 8 mm"));
    prj.parts.push(part("T.G18-8", FnKind::FluidComponent, "1 2", "G1/8; 8 mm"));
    prj.parts.push(part("T.G18-6", FnKind::FluidComponent, "1 2", "G1/8; 6 mm"));
    for (tag, number) in [("-QM1", "T.VALVE"), ("-MM1", "T.CYL")] {
        let mut d = DeviceData::default();
        d.parts.push(crate::model::PartRef { number: number.into(), count: 1, ..Default::default() });
        prj.devices.insert(tag.into(), d);
    }
    prj
}

/// The messages about sizes that do not fit, with `(fitting, fitting)` on the hose between valve and cylinder, named
/// from the valve.
fn size_messages(prj: &mut Project, at_valve: &str, at_cylinder: &str) -> Vec<String> {
    let open = Netlist::build(prj, false);
    let h = hoses(prj, &open).into_iter().find(|h| h.from.contains(":4") || h.to.contains(":4")).unwrap();
    let (a, b) = if h.from.starts_with("-QM1") { (at_valve, at_cylinder) } else { (at_cylinder, at_valve) };
    let wire = prj.pages[0].wires.iter_mut().find(|w| w.id == 11).unwrap();
    wire.hose = Some(HoseConfig { fitting_a: a.into(), fitting_b: b.into(), ..Default::default() });
    let open = Netlist::build(prj, false);
    problems(prj, &open, &hoses(prj, &open)).into_iter().map(|p| p.1).filter(|m| m.contains("does not fit")).collect()
}

#[test]
fn a_fitting_has_to_fit_its_port_and_its_hose() {
    let mut prj = sized_pneumatics();
    let open = Netlist::build(&prj, false);
    let h = hoses(&prj, &open).into_iter().find(|h| h.from == "-QM1:4" || h.to == "-QM1:4").unwrap();
    let (valve, cylinder) = if h.from == "-QM1:4" { (h.a, h.b) } else { (h.b, h.a) };
    assert_eq!((port_size(&prj, valve).as_deref(), port_size(&prj, cylinder).as_deref()), (Some("G 1/4"), Some("G1/8")));
    assert_eq!(size_messages(&mut prj, "T.G14-8", "T.G18-8"), Vec::<String>::new());
    // The thread of the valve at the cylinder.
    let wrong = size_messages(&mut prj, "T.G14-8", "T.G14-8");
    assert!(wrong.len() == 1 && wrong[0].contains("T.G14-8 (G1/4) does not fit port -MM1:1 (G1/8)"), "{wrong:?}");
    // A 6 mm fitting on the 8 mm tube of the project.
    let wrong = size_messages(&mut prj, "T.G14-8", "T.G18-6");
    assert!(wrong.len() == 1 && wrong[0].contains("T.G18-6 (6 mm) does not fit its size 8 mm"), "{wrong:?}");
    // What nobody states is no finding: a fitting that is no part, none at a thread.
    assert_eq!(size_messages(&mut prj, "QS-8", ""), Vec::<String>::new());
}

#[test]
fn a_tube_has_to_fit_a_push_in_port() {
    let mut prj = sized_pneumatics();
    prj.devices.get_mut("-MM1").unwrap().parts[0].number = "T.PUSH".into();
    let wrong = size_messages(&mut prj, "T.G14-8", "");
    // Both tubes of the cylinder.
    assert!(wrong.len() == 2 && (1..=2).all(|pin| wrong.iter().any(|m| m.contains(&format!("size 8 mm does not fit port -MM1:{pin} (10 mm)")))), "{wrong:?}");
    prj.fluid.size = "10".into();
    let wrong = size_messages(&mut prj, "T.G14-8", "");
    assert!(wrong.len() == 1 && wrong[0].contains("T.G14-8 (8 mm) does not fit its size 10"), "{wrong:?}");
}

/// A source over a ball valve and a T fitting to two cylinders.
#[test]
fn a_fitting_ends_the_hoses_of_its_arms_like_a_device() {
    let mut prj = Project { next_id: 100, ..Default::default() };
    let pg = &mut prj.pages[0];
    pg.symbols.push(sym(1, "fl_tee", p(100.0, 100.0), "-XM1"));
    pg.symbols.push(sym(2, "fl_source", p(100.0, 120.0), "-GQ1"));
    pg.symbols.push(sym(3, "fl_gauge", p(100.0, 60.0), "-PG1"));
    pg.symbols.push(sym(4, "fl_elbow", p(140.0, 100.0), "-XM2"));
    let at = |prj: &Project, i: usize, pin: usize| {
        let s = &prj.pages[0].symbols[i];
        prj.symbol(&s.sym).unwrap().pin_world(pin, s.pos, s.rot, s.mirror)
    };
    let ends = [(at(&prj, 0, 1), at(&prj, 1, 0)), (at(&prj, 0, 0), at(&prj, 2, 0)), (at(&prj, 0, 2), at(&prj, 3, 0))];
    for (i, (a, b)) in ends.into_iter().enumerate() {
        prj.pages[0].wires.push(wire(10 + i as u64, a, b));
    }
    let nl = Netlist::build(&prj, false);
    let hoses = hoses(&prj, &nl);
    assert_eq!(hoses.len(), 3, "{hoses:?}");
    assert!(hoses.iter().all(|h| h.from.starts_with("-XM1:") || h.to.starts_with("-XM1:")), "{hoses:?}");
    let nets = fluid_nets(&prj, &nl);
    assert!(nets.iter().all(|n| n.branches() == 0), "the fitting is the branch");
    assert!(nets.iter().flat_map(|n| &n.ports).filter(|q| q.designation.starts_with("-XM")).all(|q| q.kind == PortKind::Passage));
}
