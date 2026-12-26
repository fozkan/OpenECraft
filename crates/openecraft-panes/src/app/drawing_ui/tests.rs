use super::*;
use openecraft_core::geom::p;
use openecraft_core::graphics::Layer;

/// Shows the segment table and the arc angles of `s` in two frames.
fn shown(s: &mut Shape, origin: openecraft_core::geom::P) {
    let ctx = egui::Context::default();
    for _ in 0..2 {
        ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 900.))), ..Default::default() }, |ui| {
            egui::Grid::new("g").show(ui, |ui| arc_angle_rows(ui, s));
            segment_table(ui, s, origin, 2.0);
        })
        .drop_without_applying_deltas();
    }
}

#[test]
fn the_segment_table_of_every_kind_shows_without_changing_the_shape() {
    let kinds = [
        Shape { kind: ShapeKind::Line, b: p(30.0, 10.0), ..Default::default() },
        Shape { kind: ShapeKind::Rect, b: p(30.0, 10.0), angle: 15.0, ..Default::default() },
        Shape { kind: ShapeKind::Circle, a: p(5.0, 5.0), b: p(10.0, 5.0), ..Default::default() },
        Shape { kind: ShapeKind::Ellipse, b: p(30.0, 10.0), ..Default::default() },
        Shape { kind: ShapeKind::Arc, b: p(10.0, 0.0), sweep: 90.0, ..Default::default() },
        Shape { kind: ShapeKind::Arc, b: p(10.0, 0.0), sweep: -45.0, pie: true, ..Default::default() },
        Shape { kind: ShapeKind::Polyline, pts: vec![p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0)], ..Default::default() },
        Shape { kind: ShapeKind::Polygon, spline: true, pts: vec![p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0)], ..Default::default() },
        Shape { kind: ShapeKind::Other("cloud"), ..Default::default() },
    ];
    for before in kinds {
        let mut s = before.clone();
        shown(&mut s, p(4.0, 8.0));
        assert_eq!(s, before);
    }
}

#[test]
fn the_points_of_the_table_are_named_by_their_role() {
    use graphics::segments::Role;
    let rect = Shape { kind: ShapeKind::Rect, ..Default::default() };
    let line = Shape::default();
    assert_eq!(point_title(&rect, Role::Corner(0)), "Corner 1");
    assert_eq!(point_title(&line, Role::Corner(2)), "Point 3");
    assert_eq!(point_title(&line, Role::ArcEnd), "End of the arc");
}

#[test]
fn the_layers_pane_adds_a_layer_in_one_step_and_asks_the_window_for_files() {
    use super::super::testkit::click;
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let (ctx, mut editor, rev, layers) = (egui::Context::default(), Editor::default(), session.history.rev, session.prj.layers.len());
    let out = click(&ctx, "Import…", egui::Modifiers::NONE, &mut |ui| layers_pane(&mut session, &plugins, &mut editor, ui));
    assert!(out.import && session.history.rev == rev);
    let out = click(&ctx, "Layer", egui::Modifiers::NONE, &mut |ui| layers_pane(&mut session, &plugins, &mut editor, ui));
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    assert_eq!((session.prj.layers.len(), session.history.rev), (layers + 1, rev + 1));
}

/// Runs the commands of one frame of the Layers pane on a project with layers B and A.
fn after_frame(rename: Option<(&str, &str)>, remove: Option<&str>, moved: Option<(usize, bool)>) -> Vec<String> {
    let mut prj = openecraft_core::sample::demo_project();
    prj.layers = ["B", "A"].map(Layer::new).to_vec();
    let names: Vec<String> = prj.layers.iter().map(|l| l.name.clone()).collect();
    let mut s = crate::session::Session::new(prj, None);
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    for (name, args) in layer_commands(&names, rename.map(|(a, b)| (a.into(), b.into())), remove.map(Into::into), moved) {
        run_named(&mut s, &plugins, name, args).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    s.prj.layers.iter().map(|l| l.name.clone()).collect()
}

/// #577 review: a click on a row's button also ends the editing of its name, so a rename
/// and a move or a delete come in one frame; the move and the delete took the old name.
#[test]
fn a_rename_and_a_move_or_delete_in_one_frame_both_happen() {
    assert_eq!(after_frame(Some(("A", "Walls")), None, Some((1, true))), ["Walls", "B"]);
    assert_eq!(after_frame(Some(("B", "Walls")), None, Some((1, true))), ["A", "Walls"]);
    assert_eq!(after_frame(Some(("A", "Walls")), Some("A"), None), ["B"]);
    assert_eq!(after_frame(None, None, Some((0, false))), ["A", "B"]);
}
