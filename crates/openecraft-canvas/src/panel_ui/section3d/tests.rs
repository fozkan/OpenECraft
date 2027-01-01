use super::super::scene3d::TubeFace;
use super::super::View;
use super::*;
use egui::Pos2;
use openecraft_core::analysis::Analysis;

fn at(axis: Axis3, at: f32, flip: bool) -> SectionPlane {
    SectionPlane { axis, at, flip }
}

#[test]
fn a_face_is_cut_into_what_lies_on_the_kept_side() {
    let square = SceneFace::new([[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0], [0.0, 10.0, 0.0]], 4, [0.0, 0.0, 1.0], Color32::RED, 1);
    let area = |f: &[SceneFace]| -> f32 {
        f.iter().map(|f| (0..f.n as usize).map(|i| (f.pts[i], f.pts[(i + 1) % f.n as usize])).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f32>() / 2.0).sum()
    };
    assert_eq!(face(&at(Axis3::X, 20.0, false), &square), [square]);
    assert!(face(&at(Axis3::X, 20.0, true), &square).is_empty());
    assert_eq!(area(&face(&at(Axis3::X, 3.0, false), &square)), 30.0);
    assert_eq!(area(&face(&at(Axis3::X, 3.0, true), &square)), 70.0);
    // A plane across a corner leaves five corners: two faces.
    let turned = SceneFace { pts: [[5.0, 0.0, 0.0], [10.0, 5.0, 0.0], [5.0, 10.0, 0.0], [0.0, 5.0, 0.0]], ..square };
    let cut = face(&at(Axis3::X, 8.0, false), &turned);
    assert_eq!(cut.len(), 2);
    assert!((area(&cut) - 46.0).abs() < 1e-3, "{}", area(&cut));
    // A face in the plane stays.
    assert_eq!(face(&at(Axis3::Z, 0.0, false), &square), [square]);
}

#[test]
fn a_way_is_cut_into_the_pieces_on_the_kept_side() {
    let s = at(Axis3::Y, 5.0, false);
    let up_and_down = [[0.0, 0.0, 0.0], [0.0, 10.0, 0.0], [10.0, 10.0, 0.0], [10.0, 0.0, 0.0], [20.0, 0.0, 0.0]];
    assert_eq!(pieces(&s, &up_and_down), [vec![[0.0, 0.0, 0.0], [0.0, 5.0, 0.0]], vec![[10.0, 5.0, 0.0], [10.0, 0.0, 0.0], [20.0, 0.0, 0.0]]]);
    assert_eq!(pieces(&SectionPlane { at: 50.0, ..s }, &up_and_down), [up_and_down.to_vec()]);
    assert!(pieces(&SectionPlane { at: -1.0, ..s }, &up_and_down).is_empty());
}

#[test]
fn the_flat_pieces_kept_keep_their_tints() {
    let piece = |x: f32| TubeFace::new([[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x, 1.0, 0.0], [x, 1.0, 0.0]], 3, [0.0, 0.0, 1.0], Color32::RED);
    let mut s = Scene3d::default();
    s.add_tubes([piece(0.0), piece(50.0)], 7);
    s.add_tubes([piece(60.0)], 8);
    s.add_tubes([piece(2.0)], 9);
    s.cut_at(&at(Axis3::X, 10.0, false));
    assert_eq!(s.tube_faces().map(|(f, tint)| (f.pts[0][0], tint)).collect::<Vec<_>>(), [(0.0, 7), (2.0, 9)]);
}

#[test]
fn nothing_of_the_scene_is_left_beyond_the_plane_and_cut_items_are_open() {
    let prj = openecraft_core::sample::demo_project();
    let an = Analysis::build(&prj);
    let mut ui = PanelUi { view: View::ThreeD, ..Default::default() };
    let ctx = egui::Context::default();
    let shown = ui.shown_3d(&prj, 0);
    let whole = ui.scene_3d(&ctx, &prj, &an, 0, &shown);
    ui.toggle_section(&prj);
    assert_eq!(ui.section.unwrap().axis, Axis3::X);
    // Through the middle of the wires: that of the cabinet may lie beside them.
    let (lo, hi) = whole.picks.iter().flat_map(|(a, b, _)| [a[0], b[0]]).fold((f32::MAX, f32::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
    let s = at(Axis3::X, (lo + hi) / 2.0, false);
    ui.section = Some(s);
    let cut = ui.scene_3d(&ctx, &prj, &an, 0, &shown);
    assert_ne!(whole.id, cut.id, "built again");
    let kept = |q: &V3| depth(&s, *q) > -0.01;
    assert!(!cut.faces.is_empty() && cut.faces.iter().all(|f| f.pts[..f.n as usize].iter().all(kept)));
    assert!(!cut.wires.is_empty() && cut.wires.iter().all(|w| kept(&w.line.a) && kept(&w.line.b)));
    assert!(cut.picks.len() < whole.picks.len(), "{} of {} at {s:?}", cut.picks.len(), whole.picks.len());
    assert!(cut.picks.iter().all(|(a, b, _)| kept(a) && kept(b)));
    assert!(cut.round_tubes.iter().all(|t| t.path.iter().all(kept)));
    assert!(cut.labels.iter().all(|l| kept(&l.at)));
    assert!(cut.faces.iter().any(|f| f.color == CUT), "the inside is seen");
    // Both sides together show what the whole does.
    ui.section = Some(SectionPlane { flip: true, ..s });
    let other = ui.scene_3d(&ctx, &prj, &an, 0, &shown);
    assert!(other.picks.len() + cut.picks.len() >= whole.picks.len());
    ui.toggle_section(&prj);
    assert!(ui.section.is_none());
    assert_eq!(ui.scene_3d(&ctx, &prj, &an, 0, &shown).faces.len(), whole.faces.len());
}

#[test]
fn another_axis_cuts_through_the_middle_and_another_enclosure_ends_the_section() {
    let prj = openecraft_core::sample::demo_project();
    let mut ui = PanelUi { view: View::ThreeD, ..Default::default() };
    ui.toggle_section(&prj);
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
    let shown = ui.shown_3d(&prj, 0);
    let frame = |ui_: &mut PanelUi, events: Vec<egui::Event>| {
        let input = egui::RawInput { screen_rect: Some(rect), events, ..Default::default() };
        let out = ctx.run_ui(input, |ui| ui_.section_bar(ui, rect, &prj, &shown, &|q| Some(egui::pos2(q[0], q[1]))));
        let z = out.shapes.iter().find_map(|s| if let egui::Shape::Text(t) = &s.shape { (t.galley.text() == "z").then_some(t.pos) } else { None });
        out.drop_without_applying_deltas();
        z
    };
    frame(&mut ui, vec![]);
    let z = frame(&mut ui, vec![]).expect("a button for z") + vec2(2.0, 4.0);
    for pressed in [true, false] {
        frame(&mut ui, vec![egui::Event::PointerMoved(z), egui::Event::PointerButton { pos: z, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]);
    }
    assert_eq!(ui.section, Some(ui.middle(&prj, Axis3::Z)));
    ui.toggle_lineup();
    assert!(ui.section.is_none());
}

#[test]
fn the_section_ends_when_the_navigator_shows_something_else() {
    let prj = openecraft_core::sample::example("pump_room").unwrap();
    let cabinet = prj.layout.enclosures.iter().position(|e| !e.is_room()).unwrap();
    let room = prj.layout.enclosures.iter().position(|e| e.is_room()).unwrap();
    let mut ui = PanelUi { view: View::ThreeD, enclosure: cabinet, ..Default::default() };
    for site in [true, false] {
        ui.open_cabinet(cabinet);
        ui.keep_section(&prj, cabinet);
        ui.toggle_section(&prj);
        ui.keep_section(&prj, cabinet);
        ui.open_cabinet(cabinet);
        ui.keep_section(&prj, cabinet);
        assert!(ui.section.is_some(), "the same cabinet");
        if site {
            ui.show_site();
        } else {
            ui.open_room(room);
        }
        ui.keep_section(&prj, ui.enclosure);
        assert!(ui.section.is_none());
    }
}
