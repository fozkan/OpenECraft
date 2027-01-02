use super::super::MoveDrag;
use super::*;
use openecraft_core::panel::Face;
use openecraft_core::sample::demo_project;

/// The demo, two items of its first enclosure that a wire connects, and the analysis.
fn demo() -> (Project, Analysis, PanelItem, PanelItem) {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let e = &prj.layout.enclosures[0];
    let on_plate = |id: u64| e.item(id).filter(|i| i.face == Face::Plate).cloned();
    let pair = an.wiring.iter().filter(|w| w.enclosure == 0 && w.items.0 != w.items.1).find_map(|w| Some((on_plate(w.items.0)?, on_plate(w.items.1)?)));
    let (a, b) = pair.expect("a wire on the plate");
    (prj, an, a, b)
}

#[test]
fn what_moves_is_linked_with_the_devices_it_is_wired_to() {
    let (mut prj, an, a, b) = demo();
    let mut ui = PanelUi { show_links: true, ..Default::default() };
    let to_b = |links: &[(usize, Partner)]| links.iter().any(|(k, q)| *k == 0 && q.at == b.center());
    let held = [a.clone()];
    assert!(to_b(&ui.links(&prj, &an, 0, &held)));
    // Kept while it moves: no search in the next frame.
    let moved = [PanelItem { x: a.x + 50.0, ..a.clone() }];
    ui.links.borrow_mut().as_mut().unwrap().found.truncate(1);
    assert_eq!(ui.links(&prj, &an, 0, &moved).len(), 1);
    // Put down, the next move searches again.
    assert!(ui.links(&prj, &an, 0, &[]).is_empty() && ui.links.borrow().is_none());
    // A device that is placed has them before it is in the layout, whatever its item is like.
    prj.layout.enclosures[0].items.retain(|i| i.tag != a.tag);
    ui.set_tool(Tool::PlaceDevice(a.tag.clone()));
    assert!(to_b(&ui.links(&prj, &an, 0, &[PanelItem { id: 0, ..a }])));
}

#[test]
fn lines_are_drawn_only_when_they_are_switched_on() {
    let (prj, an, a, _) = demo();
    let drawn = |show_links: bool| {
        let e = &prj.layout.enclosures[0];
        let drag = MoveDrag::of_items(e, a.center(), &[a.id].into(), None);
        let ui = PanelUi { show_links, drag: Some(drag), ..Default::default() };
        let ctx = egui::Context::default();
        let out = ctx.run_ui(Default::default(), |ui_| {
            let painter = ui_.ctx().debug_painter();
            ui.draw_links_2d(&painter, &prj, &an, 0, Vec::new(), &|q| egui::pos2(q.x, q.y));
        });
        let lines = out.shapes.iter().filter(|s| matches!(s.shape, egui::Shape::LineSegment { .. })).count();
        out.drop_without_applying_deltas();
        let kept = ui.links.borrow().is_some();
        (lines > 0, kept)
    };
    assert_eq!(drawn(true), (true, true));
    // Nothing is searched either.
    assert_eq!(drawn(false), (false, false));
}
