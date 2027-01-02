use super::*;
use openecraft_core::symbols::Func;
use openecraft_core::geom::p;
use openecraft_core::sample::demo_project;

fn rows<'a>(t: &'a Table, first: &str) -> Vec<&'a Vec<String>> {
    t.rows.iter().filter(|r| r[0] == first).collect()
}

#[test]
fn terminal_connections_list_both_sides() {
    let prj = demo_project();
    let an = crate::checked_analysis(&prj);
    let t = &an.report(&prj, ReportKind::TerminalConnections).unwrap();
    let x1 = rows(t, "-X1");
    // Terminal 1: -K1 inside the cabinet, the motor through cable -W1 outside.
    let one: Vec<(&str, &str, &str)> = x1.iter().filter(|r| r[1] == "1").map(|r| (r[2].as_str(), r[3].as_str(), r[5].as_str())).collect();
    assert!(one.contains(&("External", "-M1:U1", "-W1")) || one.contains(&("Internal", "-M1:U1", "-W1")), "{one:?}");
    assert!(one.iter().any(|r| r.1.starts_with("-K1")), "{one:?}");
    assert!(x1.iter().all(|r| r.len() == t.headers.len()));
    assert!(t.targets.iter().all(|t| t.is_some()), "every row jumps to its terminal");
}

/// Issue #1826: the external side of a strip is the lower one by its setting, in every report of its terminals.
#[test]
fn a_strip_can_have_its_external_side_below() {
    let mut prj = demo_project();
    let sides = |prj: &Project| {
        let an = crate::checked_analysis(prj);
        let connections = an.report(prj, ReportKind::TerminalConnections).unwrap();
        let motor = rows(&connections, "-X1").into_iter().find(|r| r[1] == "1" && r[3] == "-M1:U1").unwrap()[2].clone();
        let diagram = an.report(prj, ReportKind::TerminalDiagram).unwrap();
        let one = rows(&diagram, "-X1").into_iter().find(|r| r[1] == "1").unwrap().clone();
        (motor, [one[4].clone(), one[5].clone()], [one[11].clone(), one[12].clone()])
    };
    let (motor, [external, internal], [wired_external, wired_internal]) = sides(&prj);
    prj.strips.entry("-X1".into()).or_default().external_below = true;
    let (turned, texts, wired) = sides(&prj);
    assert_ne!(motor, turned);
    assert_ne!(external, internal);
    assert_eq!(texts, [internal, external]);
    assert_eq!(wired, [wired_internal, wired_external], "the columns of the graphic");
}

/// Roadmap F08.3: a terminal with swapped sides has them the other way round than its strip in every report, the others not.
#[test]
fn a_terminal_can_have_its_sides_swapped() {
    let mut prj = demo_project();
    let list = openecraft_core::strips::terminals(&prj, "-X1");
    let id = list.iter().find(|t| t.label == "1").unwrap().id;
    let sides = |prj: &Project, label: &str| {
        let an = crate::checked_analysis(prj);
        let connections = an.report(prj, ReportKind::TerminalConnections).unwrap();
        let by_side: Vec<String> = rows(&connections, "-X1").into_iter().filter(|r| r[1] == label).map(|r| format!("{} {}", r[2], r[3])).collect();
        let diagram = an.report(prj, ReportKind::TerminalDiagram).unwrap();
        let row = rows(&diagram, "-X1").into_iter().find(|r| r[1] == label).unwrap().clone();
        (by_side, [row[4].clone(), row[5].clone()], [row[11].clone(), row[12].clone()])
    };
    let (before, other) = (sides(&prj, "1"), sides(&prj, "2"));
    openecraft_core::strips::swap_sides(&mut prj, "-X1", &[id]).unwrap();
    let swapped = sides(&prj, "1");
    assert_ne!(swapped.0, before.0);
    let turned = |[a, b]: [String; 2]| [b, a];
    assert_eq!((swapped.1, swapped.2), (turned(before.1.clone()), turned(before.2.clone())));
    assert_eq!(sides(&prj, "2"), other);
    // In a strip with its external side below it is the upper one.
    prj.strips.entry("-X1".into()).or_default().external_below = true;
    assert_eq!(sides(&prj, "1"), before);
}

/// Roadmap F08.14: a terminal with four connection points has a row for each pair, with what is connected at each point.
#[test]
fn a_terminal_with_several_points_has_a_row_for_each_pair() {
    let mut k = openecraft_core::testkit::Kit::new();
    let x = k.sym("term_4", 80.0, 80.0, "-X1", "1");
    let one = k.sym("term", 160.0, 80.0, "-X1", "2");
    let lamps: Vec<u64> = (0..3).map(|i| k.sym("lamp", 40.0 + 40.0 * i as f32, 140.0, &format!("-H{}", i + 1), "")).collect();
    let (top, bottom) = {
        let def = k.prj.symbol("term_4").unwrap();
        (def.side_pins(false), def.side_pins(true))
    };
    for (at, lamp) in [((x, bottom[0]), lamps[0]), ((x, bottom[1]), lamps[1]), ((one, 1), lamps[2])] {
        k.wire_at(at, (lamp, 0));
    }
    let s = k.prj.pages[0].symbols.iter_mut().find(|s| s.id == x).unwrap();
    s.pins = vec![String::new(); 4];
    for (pin, name) in [(top[0], "a"), (top[1], "b"), (bottom[0], "c"), (bottom[1], "d")] {
        s.pins[pin] = name.into();
    }
    // Terminal, external target and point, internal point and target.
    let points = |prj: &Project| -> Vec<[String; 5]> {
        let t = crate::checked_analysis(prj).report(prj, ReportKind::TerminalPoints).unwrap();
        assert!(t.targets.iter().all(Option::is_some));
        t.rows.iter().map(|r| [1, 4, 6, 7, 9].map(|i| r[i].clone())).collect()
    };
    let found = points(&k.prj);
    assert_eq!(found, [["1", "", "a", "c", "-H1:X1"], ["1", "", "b", "d", "-H2:X1"], ["2", "", "1", "2", "-H3:X1"]].map(|r| r.map(String::from)));
    // With the external side of the strip below the points change their columns.
    k.prj.strips.entry("-X1".into()).or_default().external_below = true;
    assert_eq!(points(&k.prj)[0], ["1", "-H1:X1", "c", "a", ""].map(String::from));
    // Of a terminal with swapped sides they are as without, those of the others not.
    openecraft_core::strips::swap_sides(&mut k.prj, "-X1", &[x]).unwrap();
    assert_eq!(points(&k.prj), [found[0].clone(), found[1].clone(), ["2", "-H3:X1", "2", "1", ""].map(String::from)]);
    openecraft_core::strips::swap_sides(&mut k.prj, "-X1", &[x]).unwrap();
    // The switch of the terminal diagram leaves the strip out here too.
    k.prj.strips.entry("-X1".into()).or_default().left_out.insert(StripReport::TerminalDiagram);
    assert!(points(&k.prj).is_empty());
}

/// Roadmap F08.9: what is connected at a piece stands at the point of the terminal it is, a further point has its own row.
#[test]
fn the_points_of_a_terminal_include_those_of_its_pieces() {
    use openecraft_core::geom::p;
    let mut k = openecraft_core::testkit::Kit::new();
    let x = k.sym("term", 80.0, 80.0, "-X1", "1");
    let piece = openecraft_core::placement_ops::place(&mut k.prj, x, 0, "term", p(160.0, 80.0), 0, false).unwrap().id;
    for (i, at) in [x, piece].into_iter().enumerate() {
        let lamp = k.sym("lamp", 80.0 + 80.0 * i as f32, 140.0, &format!("-H{}", i + 1), "");
        k.wire_at((at, 1), (lamp, 0));
    }
    let mut points = |names: [[&str; 2]; 2]| -> Vec<[String; 5]> {
        for (id, names) in [x, piece].into_iter().zip(names) {
            k.prj.pages[0].symbols.iter_mut().find(|s| s.id == id).unwrap().pins = names.map(String::from).to_vec();
        }
        let t = crate::checked_analysis(&k.prj).report(&k.prj, ReportKind::TerminalPoints).unwrap();
        t.rows.iter().map(|r| [1, 4, 6, 7, 9].map(|i| r[i].clone())).collect()
    };
    let text = |r: [&str; 5]| r.map(String::from);
    assert_eq!(points([["", ""], ["", ""]]), [text(["1", "", "1", "2", "-H1:X1, -H2:X1"])]);
    assert_eq!(points([["a", "b"], ["a", "b"]]), [text(["1", "", "a", "b", "-H1:X1, -H2:X1"])]);
    assert_eq!(points([["a", "b"], ["c", "d"]]), [text(["1", "", "a", "b", "-H1:X1"]), text(["1", "", "c", "d", "-H2:X1"])]);
    // A terminal drawn open is marked, as in the terminal diagram.
    k.prj.pages[0].symbols.iter_mut().find(|s| s.id == x).unwrap().opened = true;
    let t = crate::checked_analysis(&k.prj).report(&k.prj, ReportKind::TerminalPoints).unwrap();
    assert!(t.rows.iter().all(|r| r[12] == "(open)"), "{:?}", t.rows);
}

/// Cables stand at their point; a jumper is a number and no target.
#[test]
fn the_points_of_the_demo_name_the_cables_and_no_jumpers() {
    let mut prj = demo_project();
    let table = |prj: &Project| crate::checked_analysis(prj).report(prj, ReportKind::TerminalPoints).unwrap();
    let before = table(&prj);
    let one = rows(&before, "-X1").into_iter().find(|r| r[1] == "1").unwrap().clone();
    assert!([(4, 5), (9, 8)].into_iter().any(|(target, cable)| one[target] == "-M1:U1" && one[cable] == "-W1 BN"), "{one:?}");
    for key in ["1", "2"] {
        openecraft_core::strips::set_jumper(&mut prj, "-X1", key, 1);
    }
    let after = table(&prj);
    let one_after = rows(&after, "-X1").into_iter().find(|r| r[1] == "1").unwrap().clone();
    assert_eq!((one_after[3].as_str(), &one_after[4..10]), ("1", &one[4..10]));
}

#[test]
fn cable_connections_show_every_core() {
    let prj = demo_project();
    let an = crate::checked_analysis(&prj);
    let t = &an.report(&prj, ReportKind::CableConnections).unwrap();
    let w1 = rows(t, "-W1");
    let cores: Vec<(&str, &str, &str)> = w1.iter().map(|r| (r[3].as_str(), r[4].as_str(), r[5].as_str())).collect();
    assert_eq!(cores, vec![("-X1:1", "BN", "-M1:U1"), ("-X1:2", "BK", "-M1:V1"), ("-X1:3", "GY", "-M1:W1"), ("-X1:PE", "GNYE", "-M1:PE")]);
    assert!(w1.iter().all(|r| r[2] == "15"), "cable length");
}

/// F09.6: a changed rule table turns the cables round in the reports after the next analysis.
#[test]
fn cable_reports_follow_the_rules_for_the_ends() {
    use openecraft_core::model::cable_ends::{EndBy, EndRule, EndRules};
    let mut prj = demo_project();
    prj.wire_settings.cable_ends = EndRules(vec![EndRule::new(EndBy::Terminal, "", ConnectionEnd::Target)]);
    let an = crate::checked_analysis(&prj);
    let t = an.report(&prj, ReportKind::CableConnections).unwrap();
    assert!(rows(&t, "-W1").iter().all(|r| r[3].starts_with("-M1:") && r[5].starts_with("-X1:")), "{:?}", rows(&t, "-W1"));
    let t = an.report(&prj, ReportKind::CableOverview).unwrap();
    assert_eq!(rows(&t, "-W1")[0][5..7], ["-M1", "-X1"]);
}

#[test]
fn device_connections_list_every_connection_point() {
    let prj = demo_project();
    let an = crate::checked_analysis(&prj);
    let t = &an.report(&prj, ReportKind::DeviceConnections).unwrap();
    let k1 = rows(t, "-K1");
    for point in ["A1", "A2", "13", "14", "53", "54", "83", "84"] {
        assert!(k1.iter().any(|r| r[1] == point), "{point} missing: {k1:?}");
    }
    assert!(!t.rows.iter().any(|r| r[0] == "-X1"), "no terminals");
    // Every connection appears once at each of its device ends.
    let device_ends = an.connections.iter().flat_map(|c| [c.a, c.b]).filter(|p| {
        let s = &prj.pages[p.page].symbols[p.sym];
        !matches!(prj.symbol(&s.sym).map(|d| d.func), Some(Func::Terminal | Func::Plug(_)))
    });
    assert_eq!(t.rows.iter().filter(|r| !r[3].is_empty()).count(), device_ends.count());
    assert!(t.rows.iter().all(|r| r.len() == t.headers.len()));
}

#[test]
fn pin_connections_follow_the_plug_sides() {
    let mut prj = Project::default();
    for (key, x, y, tag, label) in [("pot_24", 100.0, 76.0, "", "+24V"), ("plug_pair", 100.0, 100.0, "-X10", "1"), ("coil", 100.0, 120.0, "-K1", "")] {
        let def = prj.symbol(key).unwrap();
        let id = prj.new_id();
        let pins = def.pins.iter().map(|x| x.label.to_string()).collect();
        prj.pages[0].symbols.push(SymbolInst { id, sym: key.into(), pos: p(x, y), tag: tag.into(), label: label.into(), pins, ..Default::default() });
    }
    for (y1, y2) in [(80.0, 96.0), (104.0, 116.0)] {
        let id = prj.new_id();
        prj.pages[0].wires.push(Wire { id, a: p(100.0, y1), b: p(100.0, y2), ..Default::default() });
    }
    let an = crate::checked_analysis(&prj);
    let t = &an.report(&prj, ReportKind::PinConnections).unwrap();
    let x10 = rows(t, "-X10");
    assert_eq!(x10.len(), 1, "{x10:?}");
    assert_eq!((x10[0][1].as_str(), x10[0][3].as_str()), ("1", "-K1:A1"));
    assert!(["Socket side", "Pin side"].contains(&x10[0][2].as_str()));
}

#[test]
fn terminal_lineup_and_strip_overview() {
    let prj = demo_project();
    let an = crate::checked_analysis(&prj);
    let lineup_table = an.report(&prj, ReportKind::TerminalLineup).unwrap();
    let lineup = rows(&lineup_table, "-X1");
    let labels: Vec<&str> = lineup.iter().filter(|r| r[2] == "Terminal").map(|r| r[3].as_str()).collect();
    assert_eq!(labels, vec!["1", "2", "3", "PE"]);
    // Positions follow one another along the rail.
    let width: f32 = lineup.iter().map(|r| r[6].parse::<f32>().unwrap()).sum();
    assert!(lineup.last().unwrap()[7].ends_with(&format!("{width:.1}")), "{lineup:?}");

    let overview_table = an.report(&prj, ReportKind::TerminalStripOverview).unwrap();
    let overview = rows(&overview_table, "-X1");
    assert_eq!(overview.len(), 1);
    assert_eq!((overview[0][3].as_str(), overview[0][5].as_str()), ("4", "4"));
    assert_eq!(overview[0][7], format!("{width:.1}"));
}

#[test]
fn panel_legend_numbers_the_devices() {
    let prj = demo_project();
    let an = crate::checked_analysis(&prj);
    let t = &an.report(&prj, ReportKind::PanelLegend).unwrap();
    let cab = rows(t, "+CAB1");
    let items = &prj.layout.enclosures[0].items;
    let placed = items.iter().filter(|i| i.kind == ItemKind::Device).count();
    let profiles = items.iter().filter(|i| i.kind.is_profile()).count();
    assert!(placed > 0 && profiles > 0);
    assert_eq!(cab.len(), placed + profiles);
    let numbers: Vec<String> = cab.iter().map(|r| r[1].clone()).collect();
    assert_eq!(numbers, (1..=placed + profiles).map(|n| n.to_string()).collect::<Vec<_>>());
    let length = t.column("Length (mm)").unwrap();
    assert!(cab.iter().any(|r| r[2] == "-K1" && !r[4].is_empty() && r[length].is_empty()));
}

#[test]
fn panel_legend_lists_profiles_with_section_and_cut_length() {
    let prj = demo_project();
    let an = crate::checked_analysis(&prj);
    let t = &an.report(&prj, ReportKind::PanelLegend).unwrap();
    let cab = rows(t, "+CAB1");
    // After the devices: rails, then ducts, each with its part, cross-section and length.
    let (size, length) = (t.column("Size (mm)").unwrap(), t.column("Length (mm)").unwrap());
    let first = cab.iter().position(|r| r[2].is_empty()).expect("profiles");
    assert!(cab[first..].iter().all(|r| r[2].is_empty() && !r[length].is_empty()));
    let duct = prj.layout.enclosures[0].items.iter().find(|i| i.kind == ItemKind::Duct).unwrap();
    let row = cab.iter().find(|r| r[4] == duct.part && r[length] == openecraft_core::panel::mm_text(duct.length())).expect("duct row");
    assert_eq!(row[size], format!("{} × {}", openecraft_core::panel::mm_text(duct.w.min(duct.h)), openecraft_core::panel::mm_text(duct.d)));
    let kinds: Vec<ItemKind> = cab[first..].iter().map(|r| prj.layout.enclosures[0].items.iter().find(|i| i.kind.is_profile() && i.part == r[4]).unwrap().kind).collect();
    assert!(kinds.windows(2).all(|w| w[0].layer() <= w[1].layer()), "{kinds:?}");
}

/// The terminal diagram names, beside every device of the potential, the devices wired
/// directly to each side with cable and core, the conductor and the kind of the jumper.
#[test]
fn terminal_diagram_names_wired_ends_conductor_and_jumper_kind() {
    let mut prj = demo_project();
    for t in ["1", "3"] {
        openecraft_core::strips::set_jumper(&mut prj, "-X1", t, 1);
    }
    let an = crate::checked_analysis(&prj);
    let t = &an.report(&prj, ReportKind::TerminalDiagram).unwrap();
    assert_eq!(t.headers.len(), 15);
    assert!(t.rows.iter().all(|r| r.len() == t.headers.len()));
    let x1 = rows(t, "-X1");
    let row = |label: &str| x1.iter().find(|r| r[1] == label).unwrap_or_else(|| panic!("{label}: {x1:?}"));
    // Terminal 1: the motor through cable -W1 on one side, -K1 on the other.
    let one = row("1");
    let wired = format!("{} | {}", one[11], one[12]);
    assert!(wired.contains("-M1:U1 -W1"), "{one:?}");
    assert!(wired.contains("-K1"), "{one:?}");
    assert!(!one[11].contains(',') && !one[12].contains(','), "one wire each: {one:?}");
    assert_eq!(one[9], "plug_in", "a code, not translated");
    assert_eq!(row("2")[9], "", "no jumper");
    assert_eq!(row("PE")[10], "PE", "the conductor of the PE terminal");
}

/// Two wires at one side of a terminal are both named, in one cell.
#[test]
fn terminal_diagram_names_several_wires_of_a_side() {
    use openecraft_core::testkit::Kit;
    let mut k = Kit::new();
    k.sym("term", 100.0, 100.0, "-X2", "1");
    for (tag, x, y) in [("-E1", 60.0, 140.0), ("-E2", 140.0, 140.0), ("-E3", 100.0, 40.0)] {
        k.sym("lamp", x, y, tag, "");
    }
    let at = |prj: &Project, tag: &str, i: usize| {
        let s = prj.pages[0].symbols.iter().find(|s| s.tag == tag).unwrap();
        prj.symbol(&s.sym).unwrap().pin_world(i, s.pos, s.rot, s.mirror)
    };
    for (a, b) in [(at(&k.prj, "-X2", 1), at(&k.prj, "-E1", 0)), (at(&k.prj, "-X2", 1), at(&k.prj, "-E2", 0)), (at(&k.prj, "-X2", 0), at(&k.prj, "-E3", 1))] {
        let id = k.prj.new_id();
        k.prj.pages[0].wires.push(Wire { id, a, b, ..Default::default() });
    }
    let an = crate::checked_analysis(&k.prj);
    let t = &an.report(&k.prj, ReportKind::TerminalDiagram).unwrap();
    let x2 = rows(t, "-X2");
    assert_eq!(x2.len(), 1, "{x2:?}");
    assert!(x2[0][12].contains("-E1") && x2[0][12].contains("-E2"), "{x2:?}");
    assert!(x2[0][11].starts_with("-E3"), "{x2:?}");
}

/// Busbars and the PE terminals on the mounting rail are named as such.
#[test]
fn terminal_diagram_names_busbars_and_the_mounting_rail() {
    use openecraft_core::testkit::Kit;
    let mut k = Kit::new();
    for (i, n) in ["N1", "N2"].iter().enumerate() {
        k.sym("term_n", 100.0 + 10.0 * i as f32, 100.0, "=B+L-XN", n);
    }
    for (i, n) in ["PE1", "PE2"].iter().enumerate() {
        k.sym("term_pe", 100.0 + 10.0 * i as f32, 150.0, "=B+L-XPE", n);
    }
    k.sym("term_pe", 200.0, 150.0, "=B+L-X1", "PE");
    for t in ["N1", "N2"] {
        openecraft_core::strips::set_jumper(&mut k.prj, "=B+L-XN", t, 1);
    }
    openecraft_core::strips::set_jumper_kind(&mut k.prj, "=B+L-XN", 1, JumperKind::Busbar).unwrap();
    for strip in ["=B+L-XPE", "=B+L-X1"] {
        k.prj.strips.entry(strip.into()).or_default().pe_rail = true;
    }
    let an = crate::checked_analysis(&k.prj);
    let t = &an.report(&k.prj, ReportKind::TerminalDiagram).unwrap();
    let cell = |strip: &str, terminal: &str, col: usize| t.rows.iter().find(|r| r[0] == strip && r[1] == terminal).map(|r| r[col].clone()).unwrap_or_else(|| panic!("{strip}:{terminal} {:?}", t.rows));
    assert_eq!(cell("=B+L-XN", "N1", 9), "busbar");
    assert_eq!(cell("=B+L-XPE", "PE1", 9), "rail");
    assert_eq!(cell("=B+L-X1", "PE", 9), "rail");
    // The rail connects the PE terminals of both strips of the board.
    let pe = |strip: &str, label: &str| {
        let s = k.prj.pages[0].symbols.iter().find(|s| s.tag == strip && s.label == label).unwrap();
        an.netlist.pin_net.get(&(s.id, 0)).copied()
    };
    assert!(pe("=B+L-XPE", "PE1").is_some());
    assert_eq!(pe("=B+L-XPE", "PE1"), pe("=B+L-X1", "PE"));
}

/// A terminal with two connection points on a side takes one wire at each: the diagram
/// names both on their side, the check wants no other terminal (M-22).
#[test]
fn a_terminal_with_four_connection_points_has_two_clamps_a_side() {
    use openecraft_core::testkit::Kit;
    let wired = |sym: &str, pins: [usize; 3], twin: bool| {
        let mut k = Kit::new();
        k.sym(sym, 100.0, 100.0, "-X2", "1");
        if twin {
            k.prj.layout.terminations.push(openecraft_core::model::panel::WireTermination { at: "-X2:1".into(), to: Default::default(), kind: openecraft_core::production::Termination::TwinFerrule, sleeve: 0.0, cut: 0.0 });
        }
        for (tag, x, y) in [("-E1", 60.0, 40.0), ("-E2", 140.0, 40.0), ("-E3", 100.0, 160.0)] {
            k.sym("lamp", x, y, tag, "");
        }
        let at = |prj: &Project, tag: &str, i: usize| {
            let s = prj.pages[0].symbols.iter().find(|s| s.tag == tag).unwrap();
            prj.symbol(&s.sym).unwrap().pin_world(i, s.pos, s.rot, s.mirror)
        };
        for (pin, (tag, i)) in pins.into_iter().zip([("-E1", 1), ("-E2", 1), ("-E3", 0)]) {
            let (a, b) = (at(&k.prj, "-X2", pin), at(&k.prj, tag, i));
            let id = k.prj.new_id();
            k.prj.pages[0].wires.push(Wire { id, a, b, ..Default::default() });
        }
        let an = crate::checked_analysis(&k.prj);
        let t = an.report(&k.prj, ReportKind::TerminalDiagram).unwrap();
        let clamps = an.issues.iter().filter(|i| i.message().contains("wires at one clamp")).count();
        // The free clamp beside a wired one is no open connection point.
        assert!(!an.issues.iter().any(|i| i.message().contains("Open connection point -X2")), "{:?}", an.issues.iter().map(|i| i.message()).collect::<Vec<_>>());
        // No wire between the two clamps of one side.
        assert!(an.connections.iter().all(|c| (c.a.page, c.a.sym) != (c.b.page, c.b.sym)), "{:?}", an.connections);
        assert_eq!(an.connections.len(), 3, "{:?}", an.connections.iter().map(|c| (openecraft_core::netlist::pin_designation(&k.prj, c.a), openecraft_core::netlist::pin_designation(&k.prj, c.b))).collect::<Vec<_>>());
        (rows(&t, "-X2").into_iter().next().unwrap().to_vec(), clamps)
    };
    let (row, clamps) = wired("term_4", [0, 1, 2], false);
    assert!(row[4].contains("-E1") && row[4].contains("-E2") && !row[4].contains("-E3"), "external: {row:?}");
    assert!(row[5].contains("-E3") && !row[5].contains("-E1"), "internal: {row:?}");
    assert!(row[11].contains("-E1") && row[11].contains("-E2"), "{row:?}");
    assert!(row[12].starts_with("-E3"), "{row:?}");
    assert_eq!(clamps, 0, "one wire at each clamp");
    assert_eq!(row[4].matches("-E1").count(), 1, "each target once: {row:?}");
    // The same wires at a terminal with one connection point a side: a hint.
    let (_, clamps) = wired("term", [0, 0, 1], false);
    assert_eq!(clamps, 1);
    // Unless the two wires share a twin ferrule, as the hint suggests.
    let (_, clamps) = wired("term", [0, 0, 1], true);
    assert_eq!(clamps, 0, "twin ferrule");
}

/// Strips without a location in their tags share a mounting rail only in the same cabinet.
#[test]
fn the_mounting_rail_joins_only_strips_of_one_cabinet() {
    use openecraft_core::panel::{Enclosure, ItemKind, PanelItem};
    use openecraft_core::testkit::Kit;
    let mut k = Kit::new();
    for (i, strip) in ["-X1", "-X2", "-X3"].iter().enumerate() {
        k.sym("term_pe", 100.0 + 40.0 * i as f32, 150.0, strip, "PE");
        k.prj.strips.entry(strip.to_string()).or_default().pe_rail = true;
    }
    for (id, name, strips) in [(901, "+A", vec!["-X1", "-X3"]), (902, "+B", vec!["-X2"])] {
        let mut e = Enclosure { id, name: name.into(), ..Default::default() };
        for (j, s) in strips.into_iter().enumerate() {
            e.items.push(PanelItem { id: id * 10 + j as u64, kind: ItemKind::Device, tag: s.into(), terminal: "PE".into(), ..Default::default() });
        }
        k.prj.layout.enclosures.push(e);
    }
    let an = crate::checked_analysis(&k.prj);
    let pe = |strip: &str| {
        let s = k.prj.pages[0].symbols.iter().find(|s| s.tag == strip).unwrap();
        an.netlist.pin_net.get(&(s.id, 0)).copied()
    };
    assert!(pe("-X1").is_some());
    assert_eq!(pe("-X1"), pe("-X3"), "one cabinet");
    assert_ne!(pe("-X1"), pe("-X2"), "another cabinet");
    // Strips in no cabinet and without a structure are boards of their own.
    k.prj.layout.enclosures.clear();
    let an = crate::checked_analysis(&k.prj);
    let pe = |strip: &str| {
        let s = k.prj.pages[0].symbols.iter().find(|s| s.tag == strip).unwrap();
        an.netlist.pin_net.get(&(s.id, 0)).copied()
    };
    assert_ne!(pe("-X1"), pe("-X3"), "no board");
}

/// The square terminals of the Swiss set carry their conductor, lie on the mounting rail
/// and connect what is wired to both sides, as the IEC terminals do.
#[test]
fn terminal_diagram_treats_swiss_terminals_like_iec_ones() {
    use openecraft_core::testkit::Kit;
    let mut k = Kit::new();
    k.sym("ch_term_n", 100.0, 100.0, "=B+L-XN", "N1");
    k.sym("ch_term_pe", 100.0, 150.0, "=B+L-XPE", "PE1");
    k.sym("term_pe", 200.0, 150.0, "=B+L-X1", "PE");
    for strip in ["=B+L-XPE", "=B+L-X1"] {
        k.prj.strips.entry(strip.into()).or_default().pe_rail = true;
    }
    k.sym("ch_term", 300.0, 100.0, "-X2", "1");
    for (tag, x, y) in [("-E1", 300.0, 140.0), ("-E2", 300.0, 40.0)] {
        k.sym("lamp", x, y, tag, "");
    }
    let at = |prj: &Project, tag: &str, i: usize| {
        let s = prj.pages[0].symbols.iter().find(|s| s.tag == tag).unwrap();
        prj.symbol(&s.sym).unwrap().pin_world(i, s.pos, s.rot, s.mirror)
    };
    for (a, b) in [(at(&k.prj, "-X2", 1), at(&k.prj, "-E1", 0)), (at(&k.prj, "-X2", 0), at(&k.prj, "-E2", 1))] {
        let id = k.prj.new_id();
        k.prj.pages[0].wires.push(Wire { id, a, b, ..Default::default() });
    }
    let an = crate::checked_analysis(&k.prj);
    let t = &an.report(&k.prj, ReportKind::TerminalDiagram).unwrap();
    let cell = |strip: &str, terminal: &str, col: usize| t.rows.iter().find(|r| r[0] == strip && r[1] == terminal).map(|r| r[col].clone()).unwrap_or_else(|| panic!("{strip}:{terminal} {:?}", t.rows));
    assert_eq!(cell("=B+L-XN", "N1", 10), "N");
    assert_eq!(cell("=B+L-XPE", "PE1", 10), "PE");
    assert_eq!(cell("=B+L-XPE", "PE1", 9), "rail");
    let pe = |strip: &str, label: &str| {
        let s = k.prj.pages[0].symbols.iter().find(|s| s.tag == strip && s.label == label).unwrap();
        an.netlist.pin_net.get(&(s.id, 0)).copied()
    };
    assert!(pe("=B+L-XPE", "PE1").is_some());
    assert_eq!(pe("=B+L-XPE", "PE1"), pe("=B+L-X1", "PE"));
    assert!(cell("-X2", "1", 12).starts_with("-E1") && cell("-X2", "1", 11).starts_with("-E2"), "{:?}", rows(t, "-X2"));
}

/// The terminal diagram as it was before issue #2342, which went through all pages for every strip, all connections for every
/// terminal and the whole net for every connection point: what the report has to go on giving.
mod before {
    use super::*;
    use openecraft_core::netlist::Netlist;
    use openecraft_core::strips::{self, ElementKind, Row};
    use std::collections::BTreeMap;

    fn targets(prj: &Project, nl: &Netlist, net: Option<usize>, exclude: (usize, usize)) -> String {
        let Some(ni) = net else { return String::new() };
        let mut v: Vec<String> = nl.nets[ni].pins.iter().filter(|p| (p.page, p.sym) != exclude).map(|p| pin_designation(prj, *p)).collect();
        v.sort_by(|a, b| natural_cmp(a, b));
        v.dedup();
        v.join(", ")
    }

    fn strip_rows(prj: &Project, strip: &str, nl: &Netlist, open: &Netlist) -> Vec<Row> {
        let data = prj.strips.get(strip).cloned().unwrap_or_default();
        let numbers = strips::jumper_numbers(prj, strip);
        let mut out = Vec::new();
        let mut max = 0u32;
        for t in strips::terminals(prj, strip) {
            let s = &prj.pages[t.page].symbols[t.sym];
            max = max.max(t.label.parse().unwrap_or(0));
            let side = |bottom: bool| {
                let pins = prj.symbol(&s.sym).map_or(vec![usize::from(bottom)], |d| d.side_pins(bottom));
                let mut all: Vec<String> = Vec::new();
                for v in pins.iter().map(|&i| targets(prj, open, open.pin_net.get(&(s.id, i)).copied(), (t.page, t.sym))) {
                    all.extend(v.split(", ").filter(|x| !x.is_empty() && !all.iter().any(|a| a == x)).map(str::to_string).collect::<Vec<_>>());
                }
                all.join(", ")
            };
            out.push(Row {
                level: t.level,
                label: t.label.clone(),
                jumper: numbers.get(&t.key).copied().unwrap_or(0),
                external: side(data.external_below),
                internal: side(!data.external_below),
                potential: nl.pin_net.get(&(s.id, 0)).map(|&n| openecraft_core::potentials::name_at(prj, nl, n)).unwrap_or_default(),
                location: openecraft_core::frame::reference(prj, t.page, s.pos),
                function_text: openecraft_core::text::function_text(prj, t.page, s).replace('\n', " "),
                terminal: Some(t),
            });
        }
        for i in 1..=data.spares {
            let empty = String::new;
            out.push(Row { terminal: None, label: (max + i).to_string(), level: 1, jumper: 0, external: empty(), internal: empty(), potential: empty(), location: empty(), function_text: "spare".into() });
        }
        out
    }

    fn phases_by_net(prj: &Project, nl: &Netlist) -> BTreeMap<usize, String> {
        let mut out = BTreeMap::new();
        let turned = openecraft_core::sizing::fed_at_even(prj, nl);
        for f in openecraft_core::electrical::feeds(prj, nl) {
            let phases: Vec<&String> = f.phases.iter().collect();
            for s in prj.pages.iter().filter(|p| prj.analysed(p)).flat_map(|p| p.symbols.iter()).filter(|s| s.tag == f.device) {
                for pin in 0..s.pins.len() {
                    let load = openecraft_core::sizing::on_line_side(s, pin, &turned) == Some(false);
                    let Some(d) = openecraft_core::sizing::designation_number(s, pin).filter(|d| *d > 0 && load) else { continue };
                    if let (Some(ph), Some(&n)) = (phases.get(((d - 1) / 2) as usize), nl.pin_net.get(&(s.id, pin))) {
                        out.entry(n).or_insert_with(|| (*ph).clone());
                    }
                }
            }
        }
        out
    }

    fn terminal_extras(prj: &Project, conns: &[Connection], strip: &str, r: &Row, jumpers: &[strips::Jumper], phase: Option<&str>) -> [String; 4] {
        let kind = match jumpers.iter().find(|j| r.jumper > 0 && j.number == r.jumper) {
            Some(j) => j.kind.code().to_string(),
            None if r.terminal.as_ref().is_some_and(|t| strips::on_rail(prj, strip, &t.key)) => JumperKind::RAIL.to_string(),
            None => String::new(),
        };
        let Some(term) = &r.terminal else { return [kind, String::new(), String::new(), String::new()] };
        let sym = prj.pages[term.page].symbols[term.sym].sym.as_str();
        let pins = |bottom: bool| prj.symbol(sym).map_or(vec![usize::from(bottom)], |d| d.side_pins(bottom));
        let side = |bottom: bool| -> String {
            let ats: Vec<PinRef> = pins(bottom).into_iter().map(|pin| PinRef { page: term.page, sym: term.sym, pin }).collect();
            conns
                .iter()
                .filter_map(|c| if ats.contains(&c.a) { Some((c.b, c)) } else if ats.contains(&c.b) { Some((c.a, c)) } else { None })
                .filter(|(other, _)| (other.page, other.sym) != (term.page, term.sym))
                .map(|(other, c)| [pin_designation(prj, other), c.cable.clone(), c.core.clone()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" "))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let named = conductor(prj, sym, &r.potential);
        let conductor = if named.is_empty() { phase.unwrap_or("").to_string() } else { named.to_string() };
        let below = prj.strips.get(strip).is_some_and(|d| d.external_below);
        [kind, conductor, side(below), side(!below)]
    }

    /// The cells of a row and where it leads (page, symbol).
    type LedRow = (Vec<String>, Option<(usize, u64)>);

    /// The rows and where each leads.
    pub fn terminal_diagram(prj: &Project, nl: &Netlist, open: &Netlist, conns: &[Connection]) -> Vec<LedRow> {
        let mut out = Vec::new();
        let phases = phases_by_net(prj, nl);
        for strip in strips::strip_tags(prj) {
            let mut rows = strip_rows(prj, &strip, nl, open);
            let strip_jumpers = strips::strip_jumpers(prj, &strip);
            for e in strips::strip_layout(prj, &strip) {
                let accessory = |title: &str| {
                    let mut v = vec![strip.clone(), title.to_string(), String::new(), String::new(), e.part.clone()];
                    v.resize(13, String::new());
                    v
                };
                match &e.kind {
                    ElementKind::Terminal(_) | ElementKind::Spare(_) => {
                        for label in e.designations() {
                            let Some(i) = rows.iter().position(|r| r.terminal.as_ref().map_or(r.label.as_str(), |t| t.key.as_str()) == label) else { continue };
                            let r = rows.remove(i);
                            let target = r.terminal.as_ref().map(|t| (t.page, t.id));
                            let jumper = if r.jumper > 0 { r.jumper.to_string() } else { String::new() };
                            let level = if e.levels.is_empty() { String::new() } else { r.level.to_string() };
                            let name = r.terminal.as_ref().map_or(r.label.clone(), |t| t.key.clone());
                            let net = r.terminal.as_ref().and_then(|t| nl.pin_net.get(&(prj.pages[t.page].symbols[t.sym].id, 0)));
                            let [kind, conductor, ext_wired, int_wired] = terminal_extras(prj, conns, &strip, &r, &strip_jumpers, net.and_then(|n| phases.get(n)).map(String::as_str));
                            out.push((vec![strip.clone(), name, level, jumper, r.external, r.internal, r.potential, r.location, r.function_text, kind, conductor, ext_wired, int_wired], target));
                        }
                    }
                    ElementKind::EndBracket => out.push((accessory(openecraft_i18n::tr("End bracket")), None)),
                    ElementKind::EndPlate => out.push((accessory(openecraft_i18n::tr("End plate")), None)),
                }
            }
            for j in strip_jumpers {
                let level = if j.level > 1 { j.level.to_string() } else { String::new() };
                let mut row = vec![strip.clone(), strips::jumper_kind_title(j.kind).into(), level, j.number.to_string(), j.part.clone(), j.length_text(), String::new(), j.broken_text(), j.span_text()];
                row.resize(13, String::new());
                out.push((row, None));
            }
        }
        out
    }
}

/// The two netlists and the connections of a project, all the terminal diagram reads of the analysis.
fn wired(prj: &Project) -> (openecraft_core::netlist::Netlist, openecraft_core::netlist::Netlist, Vec<Connection>) {
    use openecraft_core::netlist::{connections, Netlist};
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let conns = connections(prj, &nl, &open);
    (nl, open, conns)
}

/// Compares the terminal diagram of `prj` with the one before, also with the external side of every other strip changed and
/// with spare terminals. Gives the number of rows.
fn same_as_before(name: &str, mut prj: Project) -> usize {
    let (nl, open, conns) = wired(&prj);
    let mut rows = 0;
    for changed in [false, true] {
        if changed {
            for strip in openecraft_core::strips::strip_tags(&prj).into_iter().step_by(2) {
                let data = prj.strips.entry(strip).or_default();
                data.external_below = !data.external_below;
                data.spares += 1;
            }
        }
        let now = crate::reports::terminal_diagram(&prj, &nl, &open, &conns);
        let then = before::terminal_diagram(&prj, &nl, &open, &conns);
        assert_eq!((now.rows.len(), now.targets.len()), (then.len(), then.len()), "{name}: rows");
        for (i, (row, target)) in then.iter().enumerate() {
            // Without the PLC address, which it did not name.
            assert_eq!((&now.rows[i][..13], &now.targets[i]), (&row[..], target), "{name}: row {i}, changed: {changed}");
        }
        rows += then.len();
    }
    rows
}

#[test]
fn the_terminal_diagram_is_the_one_before_on_the_examples() {
    let mut with_rows = 0;
    for e in &openecraft_core::sample::EXAMPLES {
        with_rows += usize::from(same_as_before(e.key, (e.build)()) > 0);
    }
    assert!(with_rows > 3, "{with_rows} examples have terminals");
}

/// Potentials run over every copy here, so a net has the terminals of many strips.
#[test]
fn the_terminal_diagram_is_the_one_before_on_many_pages() {
    assert!(same_as_before("scale", openecraft_core::sample::scale_project(40)) > 0);
}

/// What the examples lack: two clamps on one side of a terminal on the same net, a strip name in two structures, a block of
/// two levels, a jumper and a strip that is only planned.
fn special_strips() -> Project {
    let mut k = openecraft_core::testkit::Kit::new();
    let (a, b) = ("=A+L-X1", "=B+L-X1");
    let k3 = k.sym("coil", 140.0, 76.0, "-K3", "");
    let k4 = k.sym("coil", 200.0, 76.0, "-K4", "");
    let lamp = k.sym("lamp", 140.0, 130.0, "-E1", "");
    let two = k.sym("term_4", 140.0, 100.0, a, "2");
    let one = k.sym("term", 100.0, 100.0, a, "1");
    let other = k.sym("term", 200.0, 100.0, b, "1");
    let lower = k.sym("term", 240.0, 100.0, a, "3");
    let upper = k.sym("term", 260.0, 100.0, a, "3");
    let block = k.prj.pages[0].symbols.iter_mut().find(|s| s.id == upper).unwrap();
    (block.level, block.block) = (Some(2), lower);
    let at = |prj: &Project, (id, i): (u64, usize)| {
        let s = prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap();
        prj.symbol(&s.sym).unwrap().pin_world(i, s.pos, s.rot, s.mirror)
    };
    // The points 0 and 1 of the terminal with four are the clamps of its upper side, 2 and 3 those of the lower one.
    let wires = [
        ((two, 0), (k3, 1)),
        ((two, 1), (k3, 1)),
        ((one, 0), (k3, 1)),
        ((two, 2), (lamp, 0)),
        ((one, 1), (lamp, 0)),
        ((other, 1), (lamp, 0)),
        ((other, 0), (k4, 1)),
        ((lower, 0), (k4, 1)),
        ((upper, 1), (lamp, 0)),
    ];
    for (from, to) in wires {
        let (a, b) = (at(&k.prj, from), at(&k.prj, to));
        let id = k.prj.new_id();
        k.prj.pages[0].wires.push(Wire { id, a, b, ..Default::default() });
    }
    for terminal in ["1", "2"] {
        openecraft_core::strips::set_jumper(&mut k.prj, a, terminal, 1);
    }
    k.prj.strips.entry("-X9".into()).or_default().spares = 2;
    k.prj
}

#[test]
fn the_terminal_diagram_is_the_one_before_on_special_strips() {
    let prj = special_strips();
    let (nl, open, conns) = wired(&prj);
    let t = crate::reports::terminal_diagram(&prj, &nl, &open, &conns);
    let row = |strip: &str, terminal: &str| t.rows.iter().find(|r| r[0] == strip && r[1] == terminal).unwrap_or_else(|| panic!("{strip}:{terminal} {:?}", t.rows));
    // The project has what it is made for.
    let (one, two, other) = (row("=A+L-X1", "1"), row("=A+L-X1", "2"), row("=B+L-X1", "1"));
    assert_eq!(two[4].matches("-K3").count(), 1, "both clamps lead there, named once: {two:?}");
    assert!(one[4].contains("-K3") && other[4].contains("-K4") && !other[4].contains("-K3"), "{one:?} {other:?}");
    assert_eq!((one[3].as_str(), two[3].as_str(), other[3].as_str()), ("1", "1", ""), "the jumper");
    assert!(t.rows.iter().any(|r| r[0] == "=A+L-X1" && r[2] == "2"), "the upper level: {:?}", t.rows);
    assert_eq!(rows(&t, "-X9").len(), 2, "the spare terminals of the planned strip");
    assert!(same_as_before("special strips", prj) > 0);
}

/// Issue #2342: every strip went through all pages, so the time grew with the square of the project.
#[test]
fn the_terminal_diagram_goes_through_the_pages_as_often_for_many_strips_as_for_few() {
    let walks = |pages: usize| {
        let prj = openecraft_core::sample::scale_project(pages);
        let (nl, open, conns) = wired(&prj);
        let before = openecraft_core::strips::walks();
        assert!(!crate::reports::terminal_diagram(&prj, &nl, &open, &conns).rows.is_empty());
        (openecraft_core::strips::strip_tags(&prj).len(), openecraft_core::strips::walks() - before)
    };
    let ((few, small), (many, large)) = (walks(12), walks(48));
    assert!(many > 2 * few, "{few} and {many} strips");
    assert_eq!(small, large);
    // Once for what the strips are, once for their terminals.
    assert_eq!(large, 2);
}

/// N and PE terminals drawn with a copy of the symbol in the project carry their conductor too.
#[test]
fn terminal_diagram_knows_copied_n_and_pe_terminals() {
    let mut k = openecraft_core::testkit::Kit::new();
    for (i, (of, tag, label)) in [("term_n", "-XN", "N1"), ("term_pe", "-XPE", "PE1"), ("term", "-X2", "1")].into_iter().enumerate() {
        let copy = openecraft_core::symlib::from_def(&k.prj.symbol(of).unwrap(), &k.prj.symbols);
        let key = copy.key.clone();
        k.prj.symbols.push(copy);
        k.sym(&key, 100.0 + 40.0 * i as f32, 100.0, tag, label);
    }
    let an = crate::checked_analysis(&k.prj);
    let t = an.report(&k.prj, ReportKind::TerminalDiagram).unwrap();
    let conductors: Vec<(&str, &str)> = t.rows.iter().map(|r| (r[0].as_str(), r[10].as_str())).collect();
    assert_eq!(conductors, [("-X2", ""), ("-XN", "N"), ("-XPE", "PE")]);
}
