use super::*;
use crate::panel_ui::{PanelUi, Tool};
use egui::{pos2, Event, Key};
use openecraft_core::analysis::Analysis;
use openecraft_core::panel::{Enclosure, ItemKind, PanelItem};
use openecraft_core::parts::PartsDb;

/// The front view of a plate with a rail and a device, a millimetre a point.
struct View {
    ctx: egui::Context,
    ui: PanelUi,
    prj: Project,
    an: Analysis,
    t: f64,
}

impl View {
    fn new() -> View {
        let rail = PanelItem { id: 1, kind: ItemKind::Rail, x: 100.0, y: 100.0, w: 200.0, h: 35.0, ..Default::default() };
        let device = PanelItem { id: 2, kind: ItemKind::Device, tag: "-K1".into(), x: 400.0, y: 300.0, w: 40.0, h: 80.0, ..Default::default() };
        let mut prj = Project { next_id: 10, ..Default::default() };
        prj.layout.enclosures.push(Enclosure { items: vec![rail, device], mounting_origin: Some([0.0; 3]), ..Default::default() });
        let an = Analysis::build(&prj);
        let ui = PanelUi { offset: egui::Vec2::ZERO, zoom: 1.0, fit_pending: false, ..Default::default() };
        View { ctx: egui::Context::default(), ui, prj, an, t: 0.0 }
    }

    fn step(&mut self, events: Vec<Event>) {
        self.t += 0.5;
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))), time: Some(self.t), events, ..Default::default() };
        let (ui, prj, an) = (&mut self.ui, &mut self.prj, &self.an);
        self.ctx.run_ui(input, |ui_| ui.front_view(ui_, &mut CopyOnWrite::direct(prj), 0, an, &PartsDb::default())).textures_delta.clear();
    }

    fn button(&mut self, at: Pos2, button: PointerButton, pressed: bool) {
        self.step(vec![Event::PointerButton { pos: at, button, pressed, modifiers: Default::default() }]);
    }

    fn click(&mut self, x: f32, y: f32) {
        self.step(vec![Event::PointerMoved(pos2(x, y))]);
        self.button(pos2(x, y), PointerButton::Primary, true);
        self.button(pos2(x, y), PointerButton::Primary, false);
    }

    fn drag(&mut self, from: [f32; 2], to: [f32; 2]) {
        let [from, to] = [from, to].map(|[x, y]| pos2(x, y));
        self.step(vec![Event::PointerMoved(from)]);
        self.button(from, PointerButton::Primary, true);
        self.step(vec![Event::PointerMoved(from + (to - from) * 0.5)]);
        self.step(vec![Event::PointerMoved(to)]);
        self.button(to, PointerButton::Primary, false);
    }

    fn key(&mut self, key: Key) {
        self.step(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
    }

    fn dimensions(&self) -> &[LayoutDimension] {
        &self.prj.layout.enclosures[0].face_dimensions
    }

    fn text(&self) -> String {
        dimensions::drawn(&self.prj, &self.prj.layout.enclosures[0], &self.dimensions()[0]).text
    }

    /// With the horizontal dimension from the rail to the device, its line 40 mm above the rail.
    fn dimensioned() -> View {
        let mut v = View::new();
        v.ui.choose_tool(Tool::Dimension(DimKind::Horizontal));
        v.click(102.0, 98.0);
        v.click(398.0, 303.0);
        v.click(250.0, 60.0);
        v
    }
}

#[test]
fn two_points_and_the_place_of_the_line_make_a_dimension_that_follows_the_items() {
    let mut v = View::dimensioned();
    let [d] = v.dimensions() else { panic!("{:?}", v.dimensions()) };
    let on = |end: &DimensionEnd| end.on.as_ref().map(|on| (on.item, on.point.clone()));
    assert_eq!((on(&d.a), on(&d.b)), (Some((1, "top_left".into())), Some((2, "top_left".into()))));
    assert_eq!((d.kind, d.offset, d.id >= 10), (DimKind::Horizontal, 40.0, true));
    assert_eq!(v.text(), "300");
    assert_eq!(v.ui.tool, Tool::Dimension(DimKind::Horizontal), "the tool stays for the next one");
    v.prj.layout.enclosures[0].items[1].x += 25.0;
    v.prj.layout.units = LayoutUnits::FractionalInches;
    assert_eq!(v.text(), "12 13/16\"");
}

#[test]
fn a_second_point_without_a_distance_is_not_taken_and_escape_steps_back() {
    let mut v = View::new();
    v.ui.choose_tool(Tool::Dimension(DimKind::Vertical));
    v.click(100.0, 100.0);
    v.click(300.0, 100.0);
    assert_eq!(v.ui.dimension_ends.len(), 1, "both at the same height");
    v.key(Key::Escape);
    assert!(v.ui.dimension_ends.is_empty() && v.ui.tool == Tool::Dimension(DimKind::Vertical));
    v.click(100.0, 100.0);
    v.button(pos2(500.0, 500.0), PointerButton::Secondary, true);
    v.button(pos2(500.0, 500.0), PointerButton::Secondary, false);
    assert!(v.ui.dimension_ends.is_empty() && v.ui.tool == Tool::Dimension(DimKind::Vertical));
    v.key(Key::Escape);
    assert_eq!(v.ui.tool, Tool::Select);
    assert!(v.dimensions().is_empty());
}

#[test]
fn a_dimension_is_selected_moved_and_deleted_and_the_items_stay() {
    let mut v = View::dimensioned();
    v.key(Key::Escape);
    let items = v.prj.layout.enclosures[0].items.clone();
    v.click(180.0, 60.0);
    assert_eq!(v.ui.selected_dimension, Some(v.dimensions()[0].id));
    // By its line, anywhere on it, and by the grip in its middle.
    v.drag([180.0, 60.0], [180.0, 40.0]);
    assert_eq!(v.dimensions()[0].offset, 60.0);
    v.drag([250.0, 40.0], [250.0, 70.0]);
    assert_eq!(v.dimensions()[0].offset, 30.0);
    // The end to the right end of the rail; the line stays when the first end moves.
    v.drag([400.0, 300.0], [301.0, 101.0]);
    assert_eq!(v.text(), "200");
    v.drag([100.0, 100.0], [101.0, 134.0]);
    assert_eq!((v.dimensions()[0].a.on.as_ref().unwrap().point.as_str(), v.dimensions()[0].offset), ("bottom_left", 65.0));
    // Selecting an item gives the dimension up, Delete then takes the item.
    v.click(420.0, 340.0);
    assert_eq!((v.ui.selected_dimension, v.ui.selection.contains(&2)), (None, true));
    v.click(180.0, 70.0);
    assert!(v.ui.selected_dimension.is_some() && v.ui.selection.is_empty());
    v.key(Key::Delete);
    assert!(v.dimensions().is_empty() && v.ui.selected_dimension.is_none());
    assert_eq!(v.prj.layout.enclosures[0].items, items);
}

#[test]
fn a_dimension_let_go_while_the_pointer_moves_stays_there() {
    let mut v = View::dimensioned();
    v.key(Key::Escape);
    v.click(180.0, 60.0);
    v.step(vec![Event::PointerMoved(pos2(180.0, 60.0))]);
    v.button(pos2(180.0, 60.0), PointerButton::Primary, true);
    v.step(vec![Event::PointerMoved(pos2(180.0, 50.0))]);
    let up = Event::PointerButton { pos: pos2(180.0, 40.0), button: PointerButton::Primary, pressed: false, modifiers: Default::default() };
    v.step(vec![Event::PointerMoved(pos2(180.0, 40.0)), up]);
    v.step(vec![Event::PointerMoved(pos2(180.0, 20.0))]);
    assert_eq!(v.dimensions()[0].offset, 60.0);
}

#[test]
fn a_kept_layout_selects_a_dimension_and_does_not_move_it() {
    let mut v = View::dimensioned();
    v.key(Key::Escape);
    v.ui.shut = Some("kept by a branch".into());
    let before = v.prj.clone();
    v.click(180.0, 60.0);
    assert!(v.ui.selected_dimension.is_some());
    v.drag([180.0, 60.0], [180.0, 40.0]);
    assert!(before.layout == v.prj.layout);
}
