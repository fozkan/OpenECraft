use super::*;
use crate::panel::{Enclosure, PanelItem};

fn l_bar() -> CopperBar {
    CopperBar {
        id: 1,
        enclosure: "+CAB1".into(),
        name: "L1".into(),
        width: 20.0,
        thickness: 5.0,
        count: 1,
        segments: vec![100.0, 100.0],
        bends: vec![Bend { angle: 90.0, ..Default::default() }],
        ..Default::default()
    }
}

#[test]
fn developed_length_after_din_6935() {
    assert_eq!(din_factor(5.0, 5.0), 0.65);
    assert_eq!(din_factor(50.0, 5.0), 1.0);
    let (a, sb) = bend_allowance(5.0, 5.0, 90.0, 0.0);
    assert!((a - std::f32::consts::PI * (5.0 + 2.5 * 0.65) / 2.0).abs() < 1e-3);
    assert!((sb - 10.0).abs() < 1e-3);
    let f = l_bar().flat(&BarRules::default());
    assert!((f.length - (180.0 + a)).abs() < 1e-2, "{}", f.length);
    assert_eq!(f.bends.len(), 1);
    assert!((f.bends[0].at - (90.0 + a / 2.0)).abs() < 1e-2);
    assert!((f.bends[0].set_angle - 91.8).abs() < 1e-3);
    assert!(f.problems.is_empty(), "{:?}", f.problems);
    // Edgewise: the width is bent.
    let mut b = l_bar();
    b.bends[0].edgewise = true;
    let e = b.flat(&BarRules::default());
    assert!(e.bends[0].radius == 20.0 && e.length < f.length);
}

#[test]
fn holes_flanges_and_radii_are_checked() {
    let mut b = l_bar();
    b.end_holes = 9.0;
    b.holes.push(BarHole { segment: 1, at: 50.0, diameter: 9.0, ..Default::default() });
    let f = b.flat(&BarRules::default());
    assert_eq!(f.holes.len(), 3);
    assert_eq!(f.holes[0], FlatHole { at: 20.0, diameter: 9.0, ..Default::default() });
    assert!(f.problems.is_empty(), "{:?}", f.problems);
    b.holes.push(BarHole { segment: 1, at: 12.0, diameter: 9.0, ..Default::default() });
    b.holes.push(BarHole { segment: 0, at: 40.0, diameter: 25.0, ..Default::default() });
    b.segments = vec![100.0, 30.0];
    b.bends[0].radius = 2.0;
    let f = b.flat(&BarRules::default());
    let text = f.problems.join("\n");
    assert!(text.contains("too close to bend 1"), "{text}");
    assert!(text.contains("too large"), "{text}");
    assert!(text.contains("straight"), "{text}");
    assert!(text.contains("radius"), "{text}");
    b.bends.clear();
    assert!(b.flat(&BarRules::default()).problems.iter().any(|p| p.contains("segments")));
}

#[test]
fn holes_across_the_bar_and_slots() {
    // A joint of 2 × 2 holes on a 100 mm wide bar, 50 mm apart, and a slot for
    // adjustment in the second segment.
    let mut b = CopperBar { width: 100.0, thickness: 10.0, segments: vec![300.0, 400.0], ..l_bar() };
    for (at, across) in [(40.0, -25.0), (40.0, 25.0), (90.0, -25.0), (90.0, 25.0)] {
        b.holes.push(BarHole { segment: 0, at, diameter: 13.5, across, ..Default::default() });
    }
    b.holes.push(BarHole { segment: 1, at: 200.0, diameter: 11.0, slot: 30.0, ..Default::default() });
    let f = b.flat(&BarRules::default());
    assert!(f.problems.is_empty(), "{:?}", f.problems);
    let across: Vec<(f32, f32)> = f.holes.iter().take(4).map(|h| (h.at, h.across)).collect();
    assert_eq!(across, [(40.0, -25.0), (40.0, 25.0), (90.0, -25.0), (90.0, 25.0)]);
    assert_eq!((f.holes[4].slot, f.holes[4].length()), (30.0, 30.0));
    // Too near the edge, and a slot reaching into the bending zone.
    b.holes[1].across = 45.0;
    b.holes[4].at = 30.0;
    let text = b.flat(&BarRules::default()).problems.join("\n");
    assert!(text.contains("45 mm off the middle, is too close to the edge"), "{text}");
    assert!(text.contains("hole Ø11") && text.contains("too close to bend 1"), "{text}");
    // Holes of a joint too close together, and a hole too close to the end of a slot:
    // the web is half the thickness, 5 mm.
    let mut close = CopperBar { holes: Vec::new(), ..b.clone() };
    close.holes = vec![BarHole { segment: 0, at: 40.0, diameter: 13.5, across: -8.0, ..Default::default() }, BarHole { segment: 0, at: 40.0, diameter: 13.5, across: 8.0, ..Default::default() }];
    close.holes.push(BarHole { segment: 1, at: 200.0, diameter: 11.0, slot: 30.0, ..Default::default() });
    close.holes.push(BarHole { segment: 1, at: 224.0, diameter: 11.0, ..Default::default() });
    let text = close.flat(&BarRules::default()).problems.join("\n");
    assert_eq!(text.matches("are less than 5 mm apart").count(), 2, "{text}");
    close.holes[1].across = 25.0;
    close.holes[3].at = 236.0;
    assert!(close.flat(&BarRules::default()).problems.is_empty(), "webs of 5 mm and more");
    // The web to the edge too, and a rule of a larger web.
    close.holes[1].across = 40.0;
    assert!(close.flat(&BarRules::default()).problems.join("\n").contains("too close to the edge"));
    close.holes[1].across = 25.0;
    assert!(!close.flat(&BarRules { min_web: 2.5, ..BarRules::default() }).problems.is_empty());
    // The machine punches the holes where they are across the bar and the slot with
    // hits of the round punch, or with a punch of its size.
    b.holes[1].across = 25.0;
    b.holes[4].at = 200.0;
    let mut prj = Project::default();
    prj.layout.manufacturing.bars.push(b);
    let mut m = crate::manufacturing::machines::find(&prj, crate::manufacturing::machines::DEFAULT_BAR).unwrap();
    let (text, found) = program(&prj, &m, None);
    assert!(found.is_empty(), "{found:?}");
    assert!(text.starts_with("Bar;Enclosure;Profile;Count;Operation;Position;Value;Tool;Edgewise;Across\n"));
    assert!(text.contains(";punch;40;13.5;T4;;-25\n") && text.contains(";punch;40;13.5;T4;;25\n"), "{text}");
    let hits: Vec<&str> = text.lines().filter(|l| l.contains(";11;T3;")).collect();
    assert_eq!(hits.len(), 5, "{text}");
    assert!(hits.iter().all(|l| l.contains(";punch;")), "{text}");
    m.tools = crate::manufacturing::machines::parse_tools("R13.5 T4; Q11x30 T6").unwrap();
    let (text, found) = program(&prj, &m, None);
    assert!(found.is_empty() && text.lines().filter(|l| l.contains(";11x30;T6;")).count() == 1, "{text} {found:?}");
    m.tools.pop();
    assert!(program(&prj, &m, None).1.iter().any(|p| p.contains("no punch for the slot 11 x 30 mm")));
}

#[test]
fn absurd_slots_are_not_punched_hit_by_hit() {
    // Regression: a slot of 30 km (or of an infinite length) gave one row per hit.
    let mut prj = Project::default();
    let mut b = CopperBar { width: 100.0, thickness: 10.0, segments: vec![300.0], bends: Vec::new(), ..l_bar() };
    b.holes.push(BarHole { segment: 0, at: 100.0, diameter: 9.0, slot: 30_000_000.0, ..Default::default() });
    prj.layout.manufacturing.bars.push(b);
    let mut m = crate::manufacturing::machines::find(&prj, crate::manufacturing::machines::DEFAULT_BAR).unwrap();
    for slot in [30_000_000.0, f32::INFINITY] {
        prj.layout.manufacturing.bars[0].holes[0].slot = slot;
        let (text, found) = program(&prj, &m, None);
        assert_eq!(text.lines().filter(|l| l.contains(";punch;")).count(), 1, "{text}");
        assert!(found.iter().any(|p| p.contains("outside the bar")), "{found:?}");
    }
    // A slot inside the bar needing too many hits of a tiny punch is cut by hand.
    prj.layout.manufacturing.bars[0].holes[0] = BarHole { segment: 0, at: 100.0, diameter: 0.01, slot: 100.0, ..Default::default() };
    m.tools = crate::manufacturing::machines::parse_tools("R0.01 T1").unwrap();
    let (text, found) = program(&prj, &m, None);
    assert_eq!(text.lines().filter(|l| l.contains(";punch;")).count(), 1, "{text}");
    assert!(found.iter().any(|p| p.contains("cut it by hand")), "{found:?}");
}

#[test]
fn programs_without_holes_across_keep_their_columns() {
    // Programs handed off before holes had a place across the bar stay the same.
    let mut prj = Project::default();
    let mut e = Enclosure::default();
    e.items.push(PanelItem { id: 7, kind: ItemKind::Busbar, part: crate::panel::BUSBAR_PART.into(), w: 400.0, h: 75.0, ..Default::default() });
    prj.layout.enclosures.push(e);
    let mut b = l_bar();
    b.holes.push(BarHole { segment: 0, at: 40.0, diameter: 9.0, ..Default::default() });
    prj.layout.manufacturing.bars.push(b);
    let m = crate::manufacturing::machines::find(&prj, crate::manufacturing::machines::DEFAULT_BAR).unwrap();
    let text = program(&prj, &m, None).0;
    assert!(text.starts_with("Bar;Enclosure;Profile;Count;Operation;Position;Value;Tool;Edgewise\n"), "{text}");
    assert!(text.lines().all(|l| l.matches(';').count() == 8), "{text}");
    prj.layout.manufacturing.bars[0].holes[0].across = 2.0;
    let text = program(&prj, &m, None).0;
    assert!(text.starts_with("Bar;Enclosure;Profile;Count;Operation;Position;Value;Tool;Edgewise;Across\n"), "{text}");
    assert!(text.lines().all(|l| l.matches(';').count() == 9), "{text}");
    assert!(text.contains(";punch;40;9;"), "{text}");
}

#[test]
fn bends_are_made_from_the_ends_inwards() {
    let mut b = l_bar();
    b.segments = vec![50.0, 300.0, 300.0, 80.0];
    b.bends = vec![Bend { angle: 90.0, ..Default::default() }, Bend { angle: -90.0, edgewise: true, ..Default::default() }, Bend { angle: 45.0, ..Default::default() }];
    let f = b.flat(&BarRules::default());
    assert_eq!(f.sequence, vec![0, 2, 1]);
}

#[test]
fn cutting_from_stock_lengths() {
    let piece = |l: f32| Piece { label: format!("{l}"), enclosure: "+CAB1".into(), width: 20.0, thickness: 5.0, length: l, system: false };
    let mut list = vec![piece(1000.0), piece(3000.0), piece(900.0), piece(1500.0), piece(5000.0)];
    list.push(Piece { width: 30.0, ..piece(500.0) });
    let (bars, too_long) = cutting(&list, &BarRules::default());
    assert_eq!(too_long.len(), 1);
    let lengths: Vec<Vec<f32>> = bars.iter().map(|b| b.pieces.iter().map(|p| p.length).collect()).collect();
    assert_eq!(lengths, vec![vec![3000.0, 900.0], vec![1500.0, 1000.0], vec![500.0]]);
    assert!((bars[0].rest - 97.0).abs() < 1e-3);
}

#[test]
fn busbar_systems_and_programs() {
    let mut prj = Project::default();
    let mut e = Enclosure::default();
    e.items.push(PanelItem { id: 7, kind: ItemKind::Busbar, part: crate::panel::BUSBAR_PART.into(), w: 400.0, h: 75.0, ..Default::default() });
    prj.layout.enclosures.push(e);
    let mut b = l_bar();
    b.count = 3;
    b.end_holes = 11.0;
    prj.layout.manufacturing.bars.push(b);
    let ps = pieces(&prj);
    assert_eq!(ps.len(), 6);
    assert!(ps.iter().filter(|p| p.system).all(|p| p.length == 400.0 && (p.width, p.thickness) == (12.0, 5.0)));
    let m = crate::manufacturing::machines::find(&prj, crate::manufacturing::machines::DEFAULT_BAR).unwrap();
    let (text, found) = program(&prj, &m, None);
    assert!(found.is_empty(), "{found:?}");
    assert_eq!(text.lines().filter(|l| l.contains(";cut;")).count(), 4);
    assert_eq!(text.lines().filter(|l| l.contains(";punch;")).count(), 2);
    assert!(text.lines().any(|l| l.contains(";bend;") && l.contains(";91.8;R5;0")), "{text}");
    assert_eq!(program(&prj, &m, Some("+X")).0.lines().count(), 1);
    assert!(problems(&prj).is_empty());
}

/// A layout with one busbar system of `part`.
fn system_of(part: crate::parts::Part) -> Project {
    let mut prj = Project::default();
    let mut e = Enclosure { name: "+CAB1".into(), ..Default::default() };
    e.items.push(PanelItem { id: 7, kind: ItemKind::Busbar, part: part.number.clone(), w: 400.0, h: 75.0, ..Default::default() });
    prj.layout.enclosures.push(e);
    prj.parts.push(part);
    prj
}

/// #1683: sizes written with spaces were listed as 12 x 5 mm.
#[test]
fn bars_of_systems_have_the_profile_of_their_part() {
    for (description, tech_data, n, size) in [
        ("Busbars Cu 30 x 10 mm, 3-pole", "", 3, (30.0, 10.0)),
        ("Busbars Cu 30x10 mm, 3-pole", "", 3, (30.0, 10.0)),
        ("Current 630 A, Cu-ETP 30 x 10 mm, 3-pole", "", 3, (30.0, 10.0)),
        ("Busbars, Cu: 20x5 mm", "", 3, (20.0, 5.0)),
        ("Busbars", "Bars: 4\nBar size: 20 x 5", 4, (20.0, 5.0)),
        ("Busbars", "Bars: 2\nBar: Cu 2 x 40 x 10 mm", 4, (40.0, 10.0)),
    ] {
        let prj = system_of(crate::parts::Part { number: "X.BB".into(), description: description.into(), tech_data: tech_data.into(), ..Default::default() });
        let ps = pieces(&prj);
        assert_eq!(ps.len(), n, "{description} {tech_data}");
        assert!(ps.iter().all(|p| (p.width, p.thickness) == size), "{ps:?}");
        assert!(problems(&prj).is_empty());
    }
}

#[test]
fn a_system_without_a_readable_size_is_told_and_not_cut_from_another_profile() {
    let mut prj = system_of(crate::parts::Part { number: "X.BB".into(), description: "Busbar system 3-pole, 60 mm".into(), ..Default::default() });
    let ps = pieces(&prj);
    assert!(ps.len() == 3 && ps.iter().all(|p| !p.sized()));
    let (stock, too_long) = cutting(&ps, &BarRules::default());
    assert!(stock.is_empty() && too_long.is_empty());
    let told = problems(&prj);
    assert!(told.len() == 1 && told[0].contains("X.BB"), "{told:?}");
    let m = crate::manufacturing::machines::find(&prj, crate::manufacturing::machines::DEFAULT_BAR).unwrap();
    let (text, found) = program(&prj, &m, None);
    assert_eq!((text.lines().count(), found), (1, told));
    prj.layout.enclosures[0].items[0].part.clear();
    assert_eq!(problems(&prj).len(), 1);
}

/// The size a description names after `Cu`, read without the code under test.
fn described(text: &str) -> Option<Vec<f32>> {
    let (_, rest) = text.split_once("Cu ")?;
    let end = rest.find(" mm")?;
    rest[..end].split(" x ").map(|n| n.parse().ok()).collect()
}

#[test]
fn every_busbar_part_of_the_catalogs_has_the_profile_of_its_description() {
    let mut seen = 0;
    for p in crate::parts::catalog().iter().chain(crate::installation::bundled_parts()) {
        let system = p.subgroup == "Busbar system";
        let Some(size) = described(&p.description) else {
            assert!(!system || p.manufacturer != "OpENECraft" && !p.number.starts_with("GEN."), "{} describes no size", p.number);
            continue;
        };
        let s = section_of(p).unwrap_or_else(|| panic!("{}: {}", p.number, p.description));
        let want = if size.len() == 3 { (size[0] as usize, size[1], size[2]) } else { (1, size[0], size[1]) };
        assert_eq!((s.bars, s.width, s.thickness), want, "{}: {}", p.number, p.description);
        seen += usize::from(system);
    }
    assert!(seen >= 7, "{seen} busbar systems");
}

#[test]
fn standard_hole_patterns_keep_their_webs() {
    // Bars with the holes of the usual bolted joints (as in DIN 43673): no problems.
    let bar = |width: f32, thickness: f32, holes: &[(f32, f32, f32)]| CopperBar {
        width,
        thickness,
        segments: vec![300.0],
        bends: Vec::new(),
        holes: holes.iter().map(|&(at, across, diameter)| BarHole { segment: 0, at, across, diameter, ..Default::default() }).collect(),
        ..l_bar()
    };
    let rules = BarRules::default();
    for (b, name) in [
        (bar(30.0, 10.0, &[(20.0, 0.0, 11.0)]), "30 x 10, Ø11"),
        (bar(40.0, 10.0, &[(20.0, 0.0, 13.5)]), "40 x 10, Ø13.5"),
        (bar(60.0, 10.0, &[(20.0, -15.0, 13.5), (20.0, 15.0, 13.5)]), "60 x 10, 2 x Ø13.5"),
        (bar(100.0, 10.0, &[(40.0, -25.0, 13.5), (40.0, 25.0, 13.5), (90.0, -25.0, 13.5), (90.0, 25.0, 13.5)]), "100 x 10, 2 x 2 Ø13.5"),
        (bar(20.0, 5.0, &[(20.0, 0.0, 6.6)]), "20 x 5, Ø6.6"),
    ] {
        assert!(b.flat(&rules).problems.is_empty(), "{name}: {:?}", b.flat(&rules).problems);
    }
    // Holes as wide as nearly the whole bar, and two holes of a joint run into each other.
    let text = bar(20.0, 5.0, &[(20.0, 0.0, 16.0)]).flat(&rules).problems.join("\n");
    assert!(text.contains("too large"), "{text}");
    let text = bar(60.0, 10.0, &[(20.0, -6.0, 13.5), (20.0, 6.0, 13.5)]).flat(&rules).problems.join("\n");
    assert!(text.contains("are less than 5 mm apart"), "{text}");
}

#[test]
fn geometry_text_keeps_the_bar_and_its_rules() {
    let mut bar = l_bar();
    bar.holes = vec![BarHole { segment: 1, at: 40.0, diameter: 11.0, across: 5.0, slot: 20.0 }];
    let rules = BarRules { k_factor: 0.4, radius: 2.0, ..Default::default() };
    assert_eq!(from_geometry_text(&geometry_text(&bar, &rules)), Some((bar, rules)));
    assert_eq!(from_geometry_text("L1"), None);
    assert_eq!(from_geometry_text("{}"), None);
}

#[test]
fn parsing() {
    assert_eq!(parse_segments("200, 150;300").unwrap(), vec![200.0, 150.0, 300.0]);
    assert!(parse_segments("200, x").is_err());
    let b = parse_bends("90; -90 e; 45 r10").unwrap();
    assert_eq!(b[1], Bend { angle: -90.0, edgewise: true, radius: 0.0 });
    assert_eq!(b[2].radius, 10.0);
    assert!(parse_bends("180").is_err() && parse_bends("90 q").is_err());
    assert_eq!(parse_holes("0:20:9; 2:30:11").unwrap()[1], BarHole { segment: 2, at: 30.0, diameter: 11.0, ..Default::default() });
    assert!(parse_holes("0:20").is_err());
    assert_eq!(parse_holes("1:40:13 a-25 S30").unwrap(), [BarHole { segment: 1, at: 40.0, diameter: 13.0, across: -25.0, slot: 30.0 }]);
    assert!(parse_holes("0:20:9 s5").is_err(), "a slot longer than it is wide");
    assert!(parse_holes("0:20:9 x3").is_err() && parse_holes("0:20:9 a").is_err());
    for text in ["0:20:9 anan", "0:20:9 ainf", "0:20:9 a1e39", "0:20:9 sinf", "0:20:9 s1e39", "0:inf:9", "0:20:nan"] {
        assert!(parse_holes(text).is_err(), "{text}: not a finite number");
    }
    assert!(parse_segments("200, inf").is_err() && parse_bends("90 rinf").is_err());
    assert!(parse_holes("0:20:9 ø5").is_err() && parse_holes("0:20:9 é").is_err() && parse_bends("90 ø").is_err(), "a word of a letter that is not ASCII");
}
