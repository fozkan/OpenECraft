use openecraft_core::manufacturing::strategy::*;
// uses of the module
use openecraft_core::manufacturing::machines::{check_exceptions, exceptions_text, parse_exceptions, Machine, MachineKind, ToolKind};
use openecraft_core::model::Project;
use openecraft_core::panel::{Face, ItemKind};
use openecraft_core::model::manufacturing::{Method, OpKind, Strategy};
use openecraft_core::manufacturing::machines::{builtin, find};
use openecraft_core::panel::{Enclosure, PanelItem};
use openecraft_core::sample::demo_project;

fn project() -> Project {
    let mut prj = Project::default();
    let mut e = Enclosure::default();
    let item = |id, kind, x, y, w, h, round, face| PanelItem { id, kind, x, y, w, h, d: 30.0, round, face, ..Default::default() };
    e.items.push(item(1, ItemKind::Rail, 50.0, 100.0, 400.0, 35.0, false, Face::Plate));
    e.items.push(item(2, ItemKind::Cutout, 100.0, 300.0, 22.5, 22.5, true, Face::Door));
    e.items.push(item(3, ItemKind::Cutout, 300.0, 300.0, 92.0, 92.0, false, Face::Door));
    e.items.push(item(4, ItemKind::Cutout, 300.0, 500.0, 60.0, 40.0, false, Face::Door));
    prj.layout.enclosures.push(e);
    prj
}

fn machine(id: &str) -> Machine {
    builtin().into_iter().find(|m| m.id == id).unwrap()
}

#[test]
fn drilling_and_tapping_on_a_machining_centre() {
    let prj = project();
    let m = machine("drill_mill_iso");
    let p = plan(&prj, 0, Face::Plate, &m, &Strategy::default());
    let holes = openecraft_core::production::holes_on(&prj.layout.enclosures[0], &prj.parts, Face::Plate).len();
    assert_eq!(p.count("drill"), holes);
    assert_eq!(p.count("tap"), holes);
    assert!(p.problems.is_empty(), "{:?}", p.problems);
    // Drills first, then taps; numbered in order.
    let first_tap = p.ops.iter().position(|o| o.kind.key() == "tap").unwrap();
    assert!(p.ops[..first_tap].iter().all(|o| o.kind.key() == "drill"));
    assert!(p.ops.iter().enumerate().all(|(i, o)| o.seq == i + 1));
    assert_eq!(p.tool_changes, 2);
    assert!(p.time > 0.0 && p.travel > 0.0);
    // Without tapping the threads are reported.
    let s = Strategy { tap: false, ..Default::default() };
    let p = plan(&prj, 0, Face::Plate, &m, &s);
    assert_eq!(p.count("tap"), 0);
    assert_eq!(p.problems.len(), 1);
}

#[test]
fn openings_are_milled_or_punched() {
    let prj = project();
    let mill = plan(&prj, 0, Face::Door, &machine("drill_mill_iso"), &Strategy::default());
    assert_eq!(mill.count("mill_circle"), 1);
    assert_eq!(mill.count("mill_rect"), 2);
    assert!(mill.milled > 0.0);
    let punch = machine("punch_turret");
    let p = plan(&prj, 0, Face::Door, &punch, &Strategy::default());
    // Ø22.5 and 92 x 92 have their punch, 60 x 40 is nibbled.
    assert_eq!(p.count("punch"), 2);
    assert_eq!(p.count("nibble"), 1);
    let op = p.ops.iter().find(|o| o.item == 4).unwrap();
    let OpKind::Nibble { hits } = &op.kind else { panic!() };
    assert!(hits.len() > 4);
    assert!(hits.iter().all(|h| (h.x - op.pos.x).abs() <= 30.0 && (h.y - op.pos.y).abs() <= 20.0));
    // Contour strategy: everything nibbled.
    let s = Strategy { cutouts: Method::Contour, ..Default::default() };
    let p = plan(&prj, 0, Face::Door, &punch, &s);
    assert_eq!((p.count("punch"), p.count("nibble")), (0, 3));
}

#[test]
fn limits_of_the_machine() {
    let prj = project();
    let mut m = machine("drill_mill_iso");
    m.area = (300.0, 300.0);
    m.max_thickness = 1.0;
    m.tools.retain(|t| t.kind != ToolKind::Mill);
    let p = plan(&prj, 0, Face::Door, &m, &Strategy::default());
    assert_eq!(p.count("manual"), 3);
    assert!(p.ops.iter().all(|o| o.tool.is_none()));
    // Working area, thickness and three openings.
    assert_eq!(p.problems.len(), 5, "{:?}", p.problems);
    assert!(!plan(&prj, 0, Face::Plate, &machine("busbar_cnc"), &Strategy::default()).problems.is_empty());
}

#[test]
fn path_optimisation_shortens_the_travel() {
    let prj = demo_project();
    let m = find(&prj, "drill_mill_iso").unwrap();
    let on = plan(&prj, 0, Face::Plate, &m, &Strategy::default());
    let off = plan(&prj, 0, Face::Plate, &m, &Strategy { optimize: false, ..Default::default() });
    assert_eq!(on.ops.len(), off.ops.len());
    assert!(on.travel <= off.travel + 0.01, "{} > {}", on.travel, off.travel);
    assert_eq!(duration(65.0), "1 min 5 s");
    assert_eq!(duration(5.4), "5 s");
}

/// A door device with a cutout of its part, 60 x 40 mm, turned and with rounded corners.
fn shaped(angle: f32, radius: f32) -> Project {
    use openecraft_core::parts::{Cutout, Part, PlacedCutout};
    let mut prj = Project::default();
    let mut part = Part { number: "X.1".into(), ..Default::default() };
    part.mounting_data.door_cutouts = vec![PlacedCutout { angle, radius, ..PlacedCutout::centered(Cutout::Rect { w: 60.0, h: 40.0 }) }];
    prj.parts.push(part);
    let mut e = Enclosure::default();
    e.items.push(PanelItem { id: 7, kind: ItemKind::Device, tag: "-P1".into(), part: "X.1".into(), face: Face::Door, x: 200.0, y: 300.0, w: 80.0, h: 60.0, d: 30.0, ..Default::default() });
    prj.layout.enclosures.push(e);
    prj
}

/// The radius of the corners was dropped and a turned cutout left to the hand.
#[test]
fn turned_and_rounded_cutouts_are_made_along_their_contour() {
    let mill = machine("drill_mill_iso");
    for (angle, radius) in [(0.0, 8.0), (30.0, 0.0), (30.0, 8.0)] {
        let p = plan(&shaped(angle, radius), 0, Face::Door, &mill, &Strategy::default());
        assert_eq!((p.count("mill_contour"), p.count("mill_rect"), p.count("manual")), (1, 0, 0), "{angle} {radius}");
        assert!(p.problems.is_empty() && p.milled > 100.0, "{:?}", p.problems);
        let op = p.ops.iter().find(|o| o.kind.key() == "mill_contour").unwrap();
        let OpKind::MillContour { path, .. } = &op.kind else { panic!() };
        assert_eq!(path.iter().filter(|m| m.centre.is_some()).count(), if radius > 0.0 { 4 } else { 0 });
    }
    // Neither turned nor rounded: a rectangle as before.
    assert_eq!(plan(&shaped(0.0, 0.0), 0, Face::Door, &mill, &Strategy::default()).count("mill_rect"), 1);
    // The thickest tool that gets into the corners.
    let tool = |radius| plan(&shaped(0.0, radius), 0, Face::Door, &mill, &Strategy::default()).ops.iter().find(|o| o.kind.key() == "mill_contour").unwrap().tool;
    assert_eq!((tool(8.0), tool(4.0)), (Some(32), Some(31)));
    // None gets into them: the thinnest, and the plan says so.
    let p = plan(&shaped(0.0, 2.0), 0, Face::Door, &mill, &Strategy::default());
    assert!(p.count("mill_contour") == 1 && p.problems.len() == 1 && p.problems[0].contains("3 mm instead of 2 mm"), "{:?}", p.problems);
    // A punching machine nibbles them, each hit inside the cutout.
    let p = plan(&shaped(30.0, 8.0), 0, Face::Door, &machine("punch_turret"), &Strategy::default());
    let op = p.ops.iter().find(|o| o.item == 7).unwrap();
    let OpKind::Nibble { hits } = &op.kind else { panic!("{:?}", op.kind) };
    assert!(hits.len() > 10 && hits.iter().all(|h| h.dist(op.pos) < 36.1) && p.problems.is_empty(), "{:?}", p.problems);
}

/// A plate with one hole of 4.35 mm and one M5 thread: neither the drills nor the punches have 4.35 mm.
fn odd_holes() -> Project {
    use openecraft_core::parts::Part;
    let mut prj = Project::default();
    let mut e = Enclosure::default();
    for (id, tag, thread, x) in [(1, "-A1", "Ø4.35", 100.0), (2, "-A2", "M5", 300.0)] {
        let mut part = Part { number: format!("X.{id}"), ..Default::default() };
        part.mounting_data.hole_thread = thread.into();
        part.mounting_data.holes = vec![[10.0, 10.0]];
        prj.parts.push(part);
        e.items.push(PanelItem { id, kind: ItemKind::Device, tag: tag.into(), part: format!("X.{id}"), x, y: 200.0, w: 40.0, h: 40.0, d: 30.0, ..Default::default() });
    }
    prj.layout.enclosures.push(e);
    prj
}

/// Without the rule of the next tool and without exceptions the programs are those made before there were any: the
/// checksums are of the programs written then.
#[test]
fn default_settings_make_the_programs_of_before() {
    use openecraft_core::manufacturing::{checksum, handoff::programs};
    let sum = |mut prj: Project, machine: &str| {
        prj.layout.manufacturing.sheet_machine = machine.into();
        let list = programs(&prj, 0).unwrap();
        assert!(!list.is_empty());
        checksum(&list.iter().map(|p| format!("{}\n{}\n{:?}\n{}", p.name, p.content, p.problems, p.operations)).collect::<String>())
    };
    let sums: Vec<String> = ["drill_mill_iso", "drill_mill_heidenhain", "punch_turret"].into_iter().flat_map(|m| [sum(project(), m), sum(odd_holes(), m), sum(shaped(30.0, 8.0), m)]).collect();
    assert_eq!(sums, [
        "6c5ddd057febc335", "fe5b5477385ddbc8", "e33eb091cb06f25b",
        "3a1d011b65f02716", "a68d8205838dbb9f", "2e381a5832e59c62",
        "f84e64f1fd5cd2e4", "3ef87baeefed498e", "5a867ef57c7f401b",
    ]);
}

/// The sizes an item is drilled with, the holes of another size and the number of problems of the plan.
fn made(prj: &Project, m: &Machine, s: &Strategy, item: u64) -> (Vec<f32>, Vec<String>, usize) {
    let p = plan(prj, 0, Face::Plate, m, s);
    let sizes = p.ops.iter().filter(|o| o.item == item).filter_map(|o| if let OpKind::Drill { diameter } = o.kind { Some(diameter) } else { None }).collect();
    (sizes, p.other_size, p.problems.len())
}

fn rule(next_tool: NextTool) -> Strategy {
    Strategy { next_tool, ..Default::default() }
}

fn with_exceptions(id: &str, text: &str) -> Machine {
    Machine { exceptions: parse_exceptions(text).unwrap(), ..machine(id) }
}

/// A hole without a tool of its size takes the next one only where the strategy says so, and the plan names it.
#[test]
fn the_next_tool_makes_a_hole_that_has_none_of_its_size() {
    let prj = odd_holes();
    let mut m = machine("drill_mill_iso");
    // No mill thin enough: without the rule the hole is left to the hand.
    assert_eq!(made(&prj, &m, &rule(NextTool::None), 1), (vec![], vec![], 1));
    assert_eq!(made(&prj, &m, &rule(NextTool::Smaller), 1), (vec![4.2], vec!["-A1: Ø4.35 with D4.2".to_string()], 0));
    assert_eq!(made(&prj, &m, &rule(NextTool::Bigger), 1), (vec![4.5], vec!["-A1: Ø4.35 with D4.5".to_string()], 0));
    // The package for the workshop names it too.
    let mut handed = prj.clone();
    let named = |prj: &Project| openecraft_core::manufacturing::handoff::package_all(prj).unwrap()["programs"][0]["other_size"].clone();
    assert_eq!(named(&handed), serde_json::json!([]));
    handed.layout.manufacturing.strategy = rule(NextTool::Bigger);
    assert_eq!(named(&handed), serde_json::json!(["-A1: Ø4.35 with D4.5"]));
    // Not farther off than the limit.
    assert_eq!(made(&prj, &m, &Strategy { next_limit: 0.1, ..rule(NextTool::Smaller) }, 1), (vec![], vec![], 1));
    // A thread keeps its tap drill: without it the rule takes no other.
    m.tools.retain(|t| (t.diameter - 4.2).abs() > 0.01);
    assert_eq!(made(&prj, &m, &rule(NextTool::Bigger), 2).0, Vec::<f32>::new());
    // Its hole is left to the hand, and so is the thread: the tap would run into the solid sheet.
    let p = plan(&prj, 0, Face::Plate, &m, &Strategy::default());
    assert!(m.tools.iter().any(|t| t.kind == ToolKind::Tap && t.diameter == 5.0));
    assert_eq!(p.count("tap"), 0, "{:?}", p.ops);
    assert!(p.problems.iter().any(|t| t.contains("threads on the")), "{:?}", p.problems);
    assert_eq!(plan(&prj, 0, Face::Plate, &machine("drill_mill_iso"), &Strategy::default()).count("tap"), 1);
    // A punching machine.
    let p = plan(&prj, 0, Face::Plate, &machine("punch_turret"), &rule(NextTool::Smaller));
    assert_eq!((p.count("punch"), p.other_size.as_slice()), (2, &["-A1: Ø4.35 with R4.2".to_string()][..]));
    // A cutout keeps its size.
    let p = plan(&project(), 0, Face::Door, &machine("drill_mill_iso"), &Strategy { next_limit: 5.0, drill_max: 30.0, ..rule(NextTool::Smaller) });
    assert_eq!((p.count("mill_circle"), p.other_size.len()), (1, 0));
}

/// An exception is asked for by its diameter and holds for a thread and a cutout too.
#[test]
fn an_exception_makes_a_diameter_with_its_tool() {
    let prj = odd_holes();
    let none = rule(NextTool::None);
    let m = with_exceptions("drill_mill_iso", "4.35 T6; 4.2 T5");
    assert_eq!(made(&prj, &m, &none, 1), (vec![5.0], vec!["-A1: Ø4.35 with D5".to_string(), "-A2 M5: Ø4.2 with D4.5".to_string()], 0));
    assert_eq!(made(&prj, &m, &none, 2).0, [4.5]);
    // Of two close diameters the nearer one, whatever their order.
    for text in ["4.32 T4; 4.35 T6", "4.35 T6; 4.32 T4"] {
        assert_eq!(made(&prj, &with_exceptions("drill_mill_iso", text), &none, 1).0, [5.0], "{text}");
    }
    let p = plan(&project(), 0, Face::Door, &with_exceptions("drill_mill_iso", "22.5 T14"), &none);
    assert_eq!((p.count("drill"), p.count("mill_circle")), (1, 0));
    // An exception without its tool (a merge can leave one): the plan says so, and the rule still holds.
    let m = with_exceptions("drill_mill_iso", "4.35 T99");
    assert_eq!(made(&prj, &m, &rule(NextTool::Bigger), 1), (vec![4.5], vec!["-A1: Ø4.35 with D4.5".to_string()], 1));
}

/// Two items of a name (rails have that of their kind) with another between them are named once.
#[test]
fn equal_holes_are_named_once() {
    let mut prj = odd_holes();
    prj.parts[0].mounting_data.holes = vec![[10.0, 10.0], [20.0, 10.0], [30.0, 10.0]];
    let copy = PanelItem { id: 3, x: 500.0, ..prj.layout.enclosures[0].items[0].clone() };
    prj.layout.enclosures[0].items.push(copy);
    let m = with_exceptions("drill_mill_iso", "4.2 T5; 4.35 T5");
    assert_eq!(made(&prj, &m, &rule(NextTool::None), 1), (vec![4.5; 3], vec!["-A1: Ø4.35 with D4.5".to_string(), "-A2 M5: Ø4.2 with D4.5".to_string()], 0));
}

#[test]
fn exceptions_are_read_and_checked() {
    let mut m = with_exceptions("drill_mill_iso", "4,1 T4; Ø22 t14");
    assert_eq!(exceptions_text(&m.exceptions), "4.1 T4; 22 T14");
    check_exceptions(&m).unwrap();
    for bad in ["4.1", "x T4", "-1 T4", "0 T4", "4.1 T", "NaN T4"] {
        assert!(parse_exceptions(bad).is_err(), "{bad}");
    }
    // An end mill, no tool, and one diameter twice.
    for bad in ["8 T31", "8 T99", "4.1 T4; 4.1 T5"] {
        m.exceptions = parse_exceptions(bad).unwrap();
        assert!(check_exceptions(&m).is_err(), "{bad}");
    }
    // A drill is no tool of a punching machine, and a busbar machine makes no holes in sheets.
    m.exceptions = parse_exceptions("4.1 T4").unwrap();
    for kind in [MachineKind::Punching, MachineKind::Busbar] {
        m.kind = kind;
        assert!(check_exceptions(&m).is_err(), "{kind:?}");
    }
}

/// A project without the rule and without exceptions is written without the new fields.
#[test]
fn the_new_settings_are_written_only_where_they_are_used() {
    let text = serde_json::to_string(&(Strategy::default(), machine("drill_mill_iso"))).unwrap();
    assert!(!text.contains("next_") && !text.contains("exceptions"), "{text}");
    let used = (Strategy { next_limit: 0.3, ..rule(NextTool::Bigger) }, with_exceptions("drill_mill_iso", "4.1 T4"));
    let text = serde_json::to_string(&used).unwrap();
    assert!(text.contains("\"next_tool\":\"bigger\"") && text.contains("\"exceptions\":[{"), "{text}");
    assert_eq!(serde_json::from_str::<(Strategy, Machine)>(&text).unwrap(), used);
}

/// What a template cannot write is named and left to the hand with its size; nothing is made on a machine whose template
/// or feed cannot be used.
#[test]
fn what_a_template_cannot_write_is_left_to_the_hand() {
    use openecraft_core::manufacturing::{post::program, template::EXAMPLE, Dialect};
    let own = |template: &str| Machine { dialect: Dialect::Template, template: template.into(), ..machine("drill_mill_iso") };
    let of = |prj: &Project, face: Face, m: &Machine| plan(prj, 0, face, m, &Strategy::default());
    let by_hand = |p: &Plan| p.ops.iter().filter_map(|o| if let OpKind::Manual { what } = &o.kind { Some(what.clone()) } else { None }).collect::<Vec<_>>();
    let prj = project();
    // The example writes all, but names the template in no problem.
    let (iso, all) = (of(&prj, Face::Door, &machine("drill_mill_iso")), of(&prj, Face::Door, &own(EXAMPLE)));
    assert_eq!(iso, all);
    // Straight lines only: the round cutout is left.
    let text = "[tool]\nT{tool}\n[mill_start]\nS{x} {y}\n[line]\nL{x} {y}\n[mill_end]\nE\n[manual]\n{text}";
    let p = of(&prj, Face::Door, &own(text));
    assert_eq!((by_hand(&p), p.problems.len()), (vec!["Ø22.5".to_string()], 1));
    assert!(p.problems[0].contains("Ø22.5") && p.problems[0].contains("[arc_cw]"), "{:?}", p.problems);
    assert!(program(&p, &own(text)).contains("MANUAL D22.5"));
    // A tap does not go into a hole that is not drilled.
    let holes = of(&prj, Face::Plate, &machine("drill_mill_iso")).count("drill");
    let p = of(&prj, Face::Plate, &own("[tool]\nT{tool}\n[tap]\nX{x} Y{y} F{tap_feed}"));
    assert_eq!((p.count("tap"), by_hand(&p).len(), p.tool_changes), (0, 2 * holes, 0));
    assert!(p.problems.iter().any(|t| t.contains("The hole of the thread is not made")), "{:?}", p.problems);
    // A template that cannot be read and a feed too large for a number: nothing is made, and it is said once.
    for bad in [own("[drill]\nX{x}"), Machine { feed: f32::INFINITY, ..own(EXAMPLE) }, Machine { feed: 0.0, ..own(EXAMPLE) }] {
        let p = of(&prj, Face::Door, &bad);
        assert!(p.ops.iter().all(|o| o.tool.is_none()) && by_hand(&p).len() == 3, "{:?}", p.ops);
        assert!(p.problems.len() == 1 && p.problems[0].ends_with("nothing is made on it"), "{:?}", p.problems);
    }
    // The name of an enclosure cannot end a comment; the plan tells that it is changed.
    let mut prj = project();
    prj.layout.enclosures[0].name = "+C1) M30".into();
    let p = of(&prj, Face::Door, &own(EXAMPLE));
    assert!(p.problems.len() == 1 && p.problems[0].contains("written as _"), "{:?}", p.problems);
    assert!(program(&p, &own(EXAMPLE)).contains("(OPENECRAFT +C1_ M30 DOOR)"));
}

#[test]
fn milled_cutouts_keep_their_holding_tabs() {
    let (prj, mill) = (project(), machine("drill_mill_iso"));
    let off = plan(&prj, 0, Face::Door, &mill, &Strategy::default());
    assert_eq!(off.tabs(), 0);
    let s = Strategy { tab_width: 2.0, tabs_from: [80.0, 400.0, 800.0], ..Default::default() };
    let p = plan(&prj, 0, Face::Door, &mill, &s);
    // Only the 92 x 92 cutout has edges of that length.
    assert_eq!((p.tabs(), p.ops.iter().find(|o| o.item == 3).unwrap().tabs.len()), (4, 4));
    assert!(p.problems.is_empty() && p.milled < off.milled && p.travel > off.travel, "{:?}", p.problems);
    // Every edge is to have tabs of 20 mm: the two smaller cutouts have no room for enough of them, and the plan says so.
    let s = Strategy { tab_width: 20.0, tabs_from: [1.0; 3], ..Default::default() };
    let p = plan(&prj, 0, Face::Door, &mill, &s);
    assert!(p.problems.len() == 2 && p.problems.iter().all(|t| t.contains("holding tabs of 20 mm cannot hold the piece")), "{:?}", p.problems);
    assert!(p.ops.iter().all(|o| o.tabs.is_empty() == (o.item != 3)));
    // The second program for the tabs changes no plan, but one that cannot have it says so.
    let list = Machine { dialect: openecraft_core::manufacturing::Dialect::Csv, ..mill.clone() };
    let tabs = Strategy { tab_width: 2.0, tabs_from: [80.0, 400.0, 800.0], ..Default::default() };
    let asked = Strategy { rework: true, ..tabs.clone() };
    assert_eq!(plan(&prj, 0, Face::Door, &mill, &asked), plan(&prj, 0, Face::Door, &mill, &tabs));
    let (silent, named) = (plan(&prj, 0, Face::Door, &list, &tabs), plan(&prj, 0, Face::Door, &list, &asked));
    assert!(silent.problems.is_empty() && named.problems.len() == 1 && named.ops == silent.ops, "{:?}", named.problems);
    assert!(plan(&prj, 0, Face::Door, &list, &Strategy { rework: true, ..Default::default() }).problems.is_empty());
    // A punching machine mills nothing.
    let punch = machine("punch_turret");
    assert_eq!(plan(&prj, 0, Face::Door, &punch, &s), plan(&prj, 0, Face::Door, &punch, &Strategy::default()));
    // The edge lengths alone change nothing, and a project without tabs is written without the fields.
    let lengths = Strategy { tabs_from: [1.0; 3], ..Default::default() };
    assert_eq!(plan(&prj, 0, Face::Door, &mill, &lengths), off);
    let text = serde_json::to_string(&Strategy::default()).unwrap();
    assert!(!text.contains("tab_width") && !text.contains("tabs_from") && !text.contains("rework"), "{text}");
    let s = Strategy { rework: true, rework_suffix: "_2".into(), ..s };
    assert_eq!(serde_json::from_str::<Strategy>(&serde_json::to_string(&s).unwrap()).unwrap(), s);
}
