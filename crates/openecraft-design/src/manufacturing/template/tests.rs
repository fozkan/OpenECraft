use super::*;
use crate::geom::p;
use crate::manufacturing::machines::builtin;
use crate::model::manufacturing::ContourMove;
use crate::panel::Face;

fn read(text: &str) -> Template {
    Template::parse(text).unwrap()
}

/// A plan of one operation with the mill of 6 mm on a sheet of 100 x 100 x 2 mm.
fn plan(kind: OpKind, tabs: Vec<[f32; 2]>) -> Plan {
    let ops = vec![Operation { seq: 1, item: 7, tool: Some(31), pos: p(50.0, 50.0), kind, tabs, rework: false }];
    Plan { enclosure: "+C1".into(), stem: "C1".into(), face: Face::Plate, leaf: None, sheet: "plate".into(), program: "C1_plate".into(), machine: String::new(), width: 100.0, height: 100.0, thickness: 2.0, ops, travel: 0.0, milled: 0.0, tool_changes: 0, time: 0.0, problems: Vec::new(), other_size: Vec::new() }
}

fn written(template: &str, plan: &Plan) -> String {
    program(plan, &Machine { dialect: Dialect::Template, template: template.into(), ..builtin().remove(0) })
}

#[test]
fn numbers_are_written_as_the_control_reads_them() {
    let of = |settings: &str, v: f32| {
        let t = read(&format!("{settings}\n[header]"));
        (t.number(v), t.coordinate(v))
    };
    let same = |s: &str| (s.to_string(), s.to_string());
    assert_eq!((of("", 10.0), of("", 2.5), of("", -0.0001)), (same("10"), same("2.5"), same("0")));
    assert_eq!((of("whole_point = yes", 10.0), of("whole_point = yes", 2.5)), (same("10."), same("2.5")));
    assert_eq!(of("decimals = 2\ntrailing_zeros = yes", 10.0), same("10.00"));
    // Only coordinates get a sign.
    assert_eq!(of("plus_sign = yes", 10.0), ("10".into(), "+10".into()));
    assert_eq!(of("plus_sign = yes", -10.0), ("-10".into(), "-10".into()));
}

#[test]
fn a_wrong_template_names_its_line() {
    for (text, line, what) in [
        ("[drill]\nX{x} Y{q}", "line 2", "\"q\""),
        ("[header]\nX{x}", "line 2", "\"x\""),
        ("[drill]\nX{x", "line 2", "brace"),
        ("[drill]\nX{x} Yy}", "line 2", "brace"),
        ("\n[dril]", "line 2", "[dril]"),
        // No lines of a program: headings that are not written well.
        ("[header]\n [tapp]", "line 2", "[tapp]"),
        ("[header]\n[drill", "line 2", "[drill]"),
        ("[drill]\n[drill]", "line 2", "twice"),
        ("[header]\nA\rM30", "line 2", "control character"),
        ("decimals = 9", "line 1", "decimals"),
        ("decimals = 0", "line 1", "decimals"),
        ("extension = ../x", "line 1", "extension"),
        ("extension = BAT", "line 1", "extension"),
        ("speed = 9", "line 1", "speed"),
        ("G0 Z50", "line 1", "setting"),
    ] {
        let e = Template::parse(text).unwrap_err();
        assert!(e.contains(line) && e.contains(what), "{text}: {e}");
    }
    assert!(Template::parse("decimals = 2").is_err());
    assert!(Template::parse(&format!("[header]\n{}", "G4\n".repeat(LONGEST))).unwrap_err().contains("longer"));
    read(EXAMPLE);
}

#[test]
fn sections_that_would_write_a_wrong_program_are_refused() {
    for (text, what) in [
        // Nothing is written for a hole, and a move lacks its place.
        ("[drill]", "[drill]"),
        ("[drill]\nG81 X{x} Y{y}\n[drill_next]", "[drill_next]"),
        ("[line]\nG1 X{x}", "[line]"),
        // An arc as a straight line.
        ("[arc_cw]\nG1 X{x} Y{y}", "[arc_cw]"),
        ("[tool]\nM6", "{tool}"),
        // The tool stays down over a holding tab, or up behind it.
        ("[mill_lift]\nG1 X{x} Y{y}", "[mill_lift]"),
        ("[mill_lift]\nG0 X{x} Y{y}\nG1 Z-{depth}", "[mill_lift]"),
        ("[mill_lift]\nG0 Z2\nG0 X{x} Y{y}\n\n", "[mill_lift]"),
    ] {
        let e = Template::parse(text).unwrap_err();
        assert!(e.contains(what), "{text}: {e}");
    }
    read("[arc_cw]\nCC X{cx} Y{cy}\nC X{x} Y{y} DR-\n[tool]\nT{tool}\n[mill_lift]\nG0 Z2\nG0 X{x} Y{y}\nG1 Z-{depth}");
}

#[test]
fn an_operation_needs_its_sections_and_its_tool() {
    let missing = |text: &str, kind: OpKind| read(text).missing(&plan(kind, Vec::new()).ops[0]);
    let drill = || OpKind::Drill { diameter: 5.0 };
    assert_eq!(missing("[drill]\nX{x} Y{y}", drill()), Some("tool"));
    assert_eq!(missing("[drill]\nX{x} Y{y} T{tool}", drill()), None);
    assert_eq!(missing("[tool]\nT{tool}\n[drill]\nX{x} Y{y}", drill()), None);
    let mill = "[tool]\nT{tool}\n[mill_start]\nA{x} {y}\n[line]\nL{x} {y}\n";
    assert_eq!(missing(&format!("{mill}[mill_end]\n\n"), OpKind::MillRect { w: 20.0, h: 20.0 }), Some("mill_end"));
    assert_eq!(missing(&format!("{mill}[mill_end]\nE"), OpKind::MillRect { w: 20.0, h: 20.0 }), None);
    assert_eq!(missing(&format!("{mill}[mill_end]\nE"), OpKind::MillCircle { diameter: 20.0 }), Some("arc_cw"));
    assert_eq!(missing("[header]", OpKind::Punch { turned: true }), Some("punch_turned"));
}

/// A template without lines for the way over a tab ends the cut and starts again behind the tab.
#[test]
fn the_tool_is_lifted_over_a_tab_with_and_without_lines_for_it() {
    let rect = |tabs| plan(OpKind::MillRect { w: 46.0, h: 46.0 }, tabs);
    let sections = "[tool]\nT{tool}\n[mill_start]\nSTART {x} {y}\n[line]\nLINE {x} {y}\n[mill_end]\nEND\n";
    let lift = "[mill_lift]\nUP\nOVER {x} {y}\nDOWN\n";
    assert_eq!(written(sections, &rect(Vec::new())), "T31\nSTART 30 30\nLINE 70 30\nLINE 70 70\nLINE 30 70\nLINE 30 30\nEND\n");
    let tabs = vec![[10.0, 20.0], [50.0, 60.0]];
    assert_eq!(written(sections, &rect(tabs.clone())), "T31\nSTART 50 30\nLINE 70 30\nLINE 70 40\nEND\nSTART 70 50\nLINE 70 70\nLINE 30 70\nLINE 30 30\nLINE 40 30\nEND\n");
    assert_eq!(written(&format!("{sections}{lift}"), &rect(tabs)), "T31\nSTART 50 30\nLINE 70 30\nLINE 70 40\nUP\nOVER 70 50\nDOWN\nLINE 70 70\nLINE 30 70\nLINE 30 30\nLINE 40 30\nEND\n");
}

/// The pieces may come loose: without the stop there is no program at all. From tab to tab the tool is lifted as at the
/// end of a cut, not as over a tab.
#[test]
fn a_program_that_cuts_the_tabs_is_only_written_with_its_stop() {
    let stops = |section: &str| read(&format!("[header]\nA\n{section}")).stops();
    assert!(read(EXAMPLE).stops() && stops("[rework]\nM0") && stops("[rework]\n\n(WAIT) M0 ; NOW"));
    for no in ["", "[rework]", "[rework]\n(M0)", "[rework]\n; M0", "[rework]\n{program}", "[rework]\n(HOLD {enclosure} M0)"] {
        assert!(!stops(no), "{no}");
    }
    let mut plan = plan(OpKind::MillRect { w: 46.0, h: 46.0 }, vec![[10.0, 20.0], [50.0, 60.0]]);
    plan.ops[0].rework = true;
    let sections = "[header]\nHEAD\n[tool]\nT{tool}\n[mill_start]\nSTART {x} {y}\n[line]\nLINE {x} {y}\n[mill_end]\nEND\n[mill_lift]\nUP\nOVER {x} {y}\nDOWN\n";
    assert_eq!(written(sections, &plan), "");
    assert_eq!(written(&format!("{sections}[rework]\nSTOP"), &plan), "HEAD\nSTOP\nT31\nSTART 40 30\nLINE 50 30\nEND\nSTART 70 40\nLINE 70 50\nEND\n");
}

/// Two decimals make the ends of a very short arc equal: written, the control would cut a full circle.
#[test]
fn an_arc_that_is_rounded_away_is_no_full_circle() {
    let at = |x: f32, y: f32, centre| ContourMove { to: p(x, y), centre, clockwise: false };
    let path = vec![at(20.0, 20.0, None), at(40.0, 20.0, None), at(40.003, 20.001, Some(p(40.0, 15.0))), at(40.0, 60.0, None)];
    let contour = OpKind::MillContour { shape: Default::default(), w: 20.0, h: 40.0, angle: 0.0, radius: 0.0, path };
    let text = "decimals = 2\n[tool]\nT{tool}\n[mill_start]\nS{x} {y}\n[line]\nL{x} {y}\n[arc_ccw]\nA{x} {y} {i} {j}\n[mill_end]\nE";
    assert_eq!(written(text, &plan(contour, Vec::new())), "T31\nS20 80\nL40 80\nL40 40\nE\n");
}

#[test]
fn texts_of_the_project_end_no_comment_and_no_line() {
    let mut plan = plan(OpKind::Stud { thread: "M5\nM30".into() }, Vec::new());
    plan.enclosure = "+C1) M3\r\n(%".into();
    plan.ops[0].tool = None;
    assert_eq!(written("[header]\n({enclosure})\n[manual]\n({text})", &plan), "(+C1_ M3____)\n(STUD M5_M30 X50 Y50)\n");
}

#[test]
fn lines_are_numbered_and_ended_as_the_settings_say() {
    let mut plan = plan(OpKind::Punch { turned: false }, Vec::new());
    plan.ops.clear();
    assert_eq!(written("[header]\nO {program} {PROGRAM}", &plan), "O C1_plate C1_PLATE\n");
    let text = "line_numbers = 10\nline_end = crlf\n[header]\n%\nA {{{SHEET}}} {enclosure}\n\nB\n\n[footer]\nM30\n%\n";
    assert_eq!(written(text, &plan), "%\r\nN10 A {PLATE} +C1\r\n\r\nN20 B\r\nN30 M30\r\n%\r\n");
}
