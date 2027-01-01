use super::*;
use crate::panel::{Enclosure, Face, ItemKind, PanelItem};

/// A cabinet with a rail (tapped holes) and two round cutouts, 6 and 60 mm, on the plate.
fn cabinet() -> Project {
    let mut prj = Project::default();
    prj.info.name = "Pump 7/2".into();
    let round = |id, x, d| PanelItem { id, kind: ItemKind::Cutout, x, y: 300.0, w: d, h: d, round: true, ..Default::default() };
    let rail = PanelItem { id: 3, kind: ItemKind::Rail, x: 50.0, y: 100.0, w: 300.0, h: 35.0, ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 9, name: "+CAB1".into(), width: 600.0, height: 800.0, depth: 250.0, items: vec![round(1, 100.0, 6.0), round(2, 200.0, 60.0), rail], ..Default::default() });
    prj
}

/// The circles of a file: layer and diameter.
fn circles(dxf: &str) -> Vec<(String, f32)> {
    let lines: Vec<&str> = dxf.lines().collect();
    lines
        .iter()
        .enumerate()
        .filter(|(i, l)| **l == "CIRCLE" && lines[i - 1] == "0")
        .map(|(i, _)| {
            let of = |code: &str| (i + 1..).step_by(2).find(|&j| lines[j] == code).map(|j| lines[j + 1]).unwrap();
            (of("8").to_string(), of("40").parse::<f32>().unwrap() * 2.0)
        })
        .collect()
}

/// The layers of the table with their colours.
fn table(dxf: &str) -> Vec<(String, u8)> {
    let layers = dxf.split("0\nLAYER\n2\n").skip(1);
    layers.map(|l| l.split_once('\n').unwrap()).map(|(name, rest)| (name.to_string(), rest.lines().nth(3).unwrap().parse().unwrap())).collect()
}

#[test]
fn the_default_settings_write_the_layers_there_always_were() {
    let prj = cabinet();
    assert!(prj.layout.manufacturing.is_default());
    let dxf = nc_dxf(&prj, 0, Face::Plate);
    assert_eq!(table(&dxf), [("PLATE", 7), ("CUTOUT", 1), ("THREAD", 3), ("HOLE_D4.2", 5)].map(|(n, c)| (n.to_string(), c)));
    let found = circles(&dxf);
    let count = |layer: &str, d: f32| found.iter().filter(|c| c.0 == layer && c.1 == d).count();
    assert!(count("HOLE_D4.2", 4.2) >= 2 && count("HOLE_D4.2", 4.2) == count("THREAD", 5.0), "{found:?}");
    assert_eq!((count("CUTOUT", 6.0), count("CUTOUT", 60.0)), (1, 1));
    assert_eq!(file_name(&prj, 0, Face::Plate), "plate_CAB1");
}

#[test]
fn changed_layers_colours_limit_and_circles_are_in_the_file() {
    let mut prj = cabinet();
    let s = &mut prj.layout.manufacturing.nc_dxf;
    s.outline = NcLayer { name: "SHEET_{face}".into(), color: 30 };
    s.holes = NcLayer { name: "DRILL".into(), color: 200 };
    s.threads = NcLayer { name: "TAP_{thread}_{diameter}".into(), color: 90 };
    s.limit_diameter = 10.0;
    s.thread_circle = ThreadCircle::Core;
    check(s).unwrap();
    let dxf = nc_dxf(&prj, 0, Face::Plate);
    assert_eq!(table(&dxf), [("SHEET_PLATE", 30), ("CUTOUT", 1), ("TAP_M5_4.2", 90), ("DRILL", 200)].map(|(n, c)| (n.to_string(), c)));
    let found = circles(&dxf);
    // Up to the limit a hole, over it a cutout; a tapped hole once, with its tap drill.
    assert!(found.contains(&("DRILL".into(), 6.0)) && found.contains(&("CUTOUT".into(), 60.0)), "{found:?}");
    let taps: Vec<_> = found.iter().filter(|c| c.0 == "TAP_M5_4.2").collect();
    assert!(taps.len() >= 2 && taps.iter().all(|c| c.1 == 4.2) && found.len() == taps.len() + 2, "{found:?}");
    // The nominal diameter instead; a tapped hole over the limit stays one.
    let s = &mut prj.layout.manufacturing.nc_dxf;
    (s.thread_circle, s.limit_diameter) = (ThreadCircle::Nominal, 3.0);
    let found = circles(&nc_dxf(&prj, 0, Face::Plate));
    assert_eq!(found.iter().filter(|c| **c == ("TAP_M5_4.2".to_string(), 5.0)).count(), taps.len());
    assert_eq!(found.iter().filter(|c| c.0 == "CUTOUT").count(), 2);
}

#[test]
fn kinds_on_one_layer_have_it_once_in_the_table() {
    let mut prj = cabinet();
    let s = &mut prj.layout.manufacturing.nc_dxf;
    for l in layers_mut(s) {
        *l = NcLayer { name: "ALL".into(), color: 4 };
    }
    check(s).unwrap();
    assert_eq!(table(&nc_dxf(&prj, 0, Face::Plate)), [("ALL".to_string(), 4)]);
}

#[test]
fn a_file_name_is_made_of_the_project_the_enclosure_and_the_face() {
    let mut prj = cabinet();
    prj.layout.manufacturing.nc_dxf.file_name = "{project}-{enclosure}.{face}".into();
    assert_eq!(file_name(&prj, 0, Face::Door), "Pump_7_2-_CAB1.door");
}

#[test]
fn settings_no_reader_takes_are_refused() {
    let refused = |change: &dyn Fn(&mut NcDxf)| {
        let mut s = NcDxf::default();
        change(&mut s);
        check(&s).unwrap_err()
    };
    check(&NcDxf::default()).unwrap();
    assert!(refused(&|s| s.holes.name = " ".into()).contains("no name"));
    assert!(refused(&|s| s.holes.name = "H_{thread}".into()).contains("{face}, {diameter}"));
    assert!(refused(&|s| s.holes.name = "H_{diameter".into()).contains("placeholder"));
    assert!(refused(&|s| s.holes.name = "Löcher".into()).contains("letters A to Z"));
    assert!(refused(&|s| s.holes.name = format!("{}{{diameter}}", "H".repeat(27))).contains("31"));
    assert!(refused(&|s| s.holes.color = 0).contains("1 to 255"));
    assert!(refused(&|s| s.holes.name = "cutout".into()).contains("two colours"));
    assert!(refused(&|s| s.limit_diameter = f32::NAN).contains("limit diameter"));
    assert!(refused(&|s| s.limit_diameter = -1.0).contains("limit diameter"));
    for name in ["", "a/b", "{sheet}"] {
        assert!(!refused(&|s| s.file_name = name.into()).is_empty());
    }
}

#[test]
fn a_long_thread_keeps_the_layer_within_the_limit() {
    let name = layer_name("STUD_{face}_{thread}", "door_right", 11.0, "1/4-20 UNC special");
    assert_eq!((name.as_str(), name.len()), ("STUD_DOOR_RIGHT_1_4-20_UNC_spec", MAX_LAYER));
}

#[test]
fn rounded_corners_are_arcs_and_no_chords() {
    let opening = |w, h, radius, angle| Opening { item: 1, center: p(100.0, 200.0), w, h, round: false, shape: Default::default(), angle, radius, points: Vec::new() };
    // The ends of a slot are two quarters each, a rounded rectangle has a side between them.
    assert_eq!([(92.0, 40.0, 20.0, 30.0), (92.0, 40.0, 5.0, 30.0), (40.0, 40.0, 20.0, 0.0)].map(|(w, h, r, a)| rounded(&opening(w, h, r, a)).len()), [6, 8, 4]);
    for o in [opening(92.0, 40.0, 20.0, 0.0), opening(92.0, 40.0, 5.0, 30.0), opening(40.0, 92.0, 20.0, -70.0)] {
        let points = rounded(&o);
        for (i, &(a, bulge)) in points.iter().enumerate().filter(|(_, q)| q.1 != 0.0) {
            // The middle of the arc is its bulge to the right of the chord with y up, the way from `a` to `b`.
            let b = points[(i + 1) % points.len()].0;
            let half = (b - a) * 0.5;
            let q = o.local(a + half + p(half.y, -half.x) * -bulge);
            let corner = p(o.w / 2.0 - o.radius, o.h / 2.0 - o.radius);
            assert!(((q.x.abs() - corner.x).hypot(q.y.abs() - corner.y) - o.radius).abs() < 1e-3 && q.x.abs() > corner.x && q.y.abs() > corner.y, "{o:?} {q:?}");
        }
    }
    use crate::parts::{Cutout, Part, PlacedCutout};
    let mut prj = cabinet();
    let mut part = Part { number: "T.SLOT".into(), ..Default::default() };
    part.mounting_data.door_cutouts = vec![PlacedCutout { radius: 20.0, ..PlacedCutout::centered(Cutout::Rect { w: 92.0, h: 40.0 }) }];
    prj.parts.push(part);
    prj.layout.enclosures[0].items.push(PanelItem { id: 4, kind: ItemKind::Device, tag: "-P1".into(), part: "T.SLOT".into(), face: Face::Door, x: 100.0, y: 400.0, w: 92.0, h: 40.0, ..Default::default() });
    let dxf = nc_dxf(&prj, 0, Face::Door);
    assert_eq!((dxf.matches("\n42\n-0.414214\n").count(), dxf.matches("0\nVERTEX\n").count()), (4, 4 + 6));
}
