use openecraft_core::manufacturing::post::*;
// uses of the module
use openecraft_core::manufacturing::num;
use openecraft_core::manufacturing::strategy::{OpKind, Plan};
use openecraft_core::manufacturing::machines::builtin;
use openecraft_core::manufacturing::strategy::{plan, Strategy};
use openecraft_core::panel::Face;
use openecraft_core::sample::demo_project;

fn program_of(machine: &str, face: Face) -> (Plan, String) {
    let prj = demo_project();
    let m = builtin().into_iter().find(|m| m.id == machine).unwrap();
    let p = plan(&prj, 0, face, &m, &Strategy::default());
    let text = program(&p, &m);
    (p, text)
}

#[test]
fn iso_program() {
    let (p, text) = program_of("drill_mill_iso", Face::Plate);
    assert!(text.starts_with("%\nO0001 (OPENECRAFT +CAB1 PLATE)"), "{text}");
    assert!(text.contains("G81 X") && text.contains("G84 X") && text.contains("T4 M6 (D4.2)"), "{text}");
    assert!(text.trim_end().ends_with("M30\n%"));
    // Coordinates from the bottom left: the first hole.
    let first = &p.ops[0];
    assert!(text.contains(&format!("X{} Y{}", num(first.pos.x), num(p.height - first.pos.y))));
    let (_, door) = program_of("drill_mill_iso", Face::Door);
    assert!(door.contains("G2 X") || door.contains("G1 X"), "{door}");
    assert_eq!(text, program_of("drill_mill_iso", Face::Plate).1, "programs are deterministic");
}

#[test]
fn heidenhain_punch_and_csv() {
    let (_, h) = program_of("drill_mill_heidenhain", Face::Plate);
    assert!(h.starts_with("0 BEGIN PGM CAB1_PLATE MM\n"), "{h}");
    assert!(h.contains("CYCL DEF 200 DRILLING") && h.contains("CYCL DEF 207 RIGID TAPPING Q200=+2 Q201=-4 Q239=+0.8"), "{h}");
    assert!(h.lines().last().unwrap().ends_with("END PGM CAB1_PLATE MM"));
    let (p, punch) = program_of("punch_turret", Face::Door);
    assert!(punch.contains("G92 X"));
    let hits: usize = p
        .ops
        .iter()
        .map(|o| match &o.kind {
            OpKind::Nibble { hits } => hits.len(),
            OpKind::Punch { .. } | OpKind::Tap { .. } | OpKind::Drill { .. } => 1,
            _ => 0,
        })
        .sum();
    assert_eq!(punch.lines().filter(|l| l.starts_with('X')).count(), hits);
    let (p, csv) = program_of("busbar_cnc", Face::Door);
    assert_eq!(csv.lines().count(), p.ops.len() + 1);
    assert!(csv.starts_with("Enclosure;Face;Machine;Seq;"));
    assert_eq!(thread_pitch("M5"), 0.8);
    let m = builtin().remove(0);
    assert_eq!(file_name(&p, &m), "CAB1_door.nc");
}

/// A contour in the program: straight runs and arcs whose centres are where the start and the end of the arc have them.
#[test]
fn a_contour_is_written_with_its_arcs() {
    use openecraft_core::geom::p;
    use openecraft_core::manufacturing::contour;
    use openecraft_core::production::Opening;
    let prj = demo_project();
    let o = Opening { item: 1, center: p(200.0, 300.0), w: 80.0, h: 40.0, round: false, shape: Default::default(), angle: 0.0, radius: 10.0 };
    let written = |machine: &str| {
        let m = builtin().into_iter().find(|m| m.id == machine).unwrap();
        let mut plan = plan(&prj, 0, Face::Door, &m, &Strategy::default());
        plan.height = 1000.0;
        plan.ops.truncate(1);
        plan.ops[0].tool = Some(31);
        plan.ops[0].kind = OpKind::MillContour { shape: Default::default(), w: 80.0, h: 40.0, angle: 0.0, radius: 10.0, path: contour::path(&o, 6.0) };
        program(&plan, &m)
    };
    let iso = written("drill_mill_iso");
    let expected = "G0 X170 Y683\nG0 Z2\nG1 Z-3 F300\nG1 X230 Y683 F600\nG3 X237 Y690 I0 J7\nG1 X237 Y710\nG3 X230 Y717 I-7 J0\nG1 X170 Y717\nG3 X163 Y710 I0 J-7\nG1 X163 Y690\nG3 X170 Y683 I7 J0\nG0 Z50\n";
    assert!(iso.contains(expected), "{iso}");
    let h = written("drill_mill_heidenhain");
    assert!(h.contains("L X+230 Y+683 F600\n") && h.contains("CC X+230 Y+690\n") && h.contains("C X+237 Y+690 DR+\n"), "{h}");
}
