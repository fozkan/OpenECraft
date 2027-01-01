use super::*;
use openecraft_core::panel::{ItemKind, MountingPlane, PanelItem};

/// The section drawn frame by frame.
#[derive(Default)]
struct Bench {
    ctx: egui::Context,
    ui: PanelUi,
    time: f64,
}

impl Bench {
    /// The texts drawn and the middle of each.
    fn frame(&mut self, prj: &mut Project, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
        fn texts(s: &egui::Shape, to: &mut Vec<(String, egui::Pos2)>) {
            match s {
                egui::Shape::Text(t) => to.push((t.galley.text().to_string(), t.pos + t.galley.rect.center().to_vec2())),
                egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, to)),
                _ => {}
            }
        }
        self.time += 0.5;
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 900.0))), time: Some(self.time), events, ..Default::default() };
        let ui = &mut self.ui;
        let mut out = self.ctx.run_ui(input, |x| ui.similar_section(x, prj, 0));
        out.textures_delta.clear();
        let mut all = Vec::new();
        out.shapes.iter().for_each(|s| texts(&s.shape, &mut all));
        all
    }

    fn shows(&mut self, prj: &mut Project, text: &str) -> bool {
        self.frame(prj, Vec::new()).iter().any(|t| t.0 == text)
    }

    fn click(&mut self, prj: &mut Project, text: &str) {
        let pos = self.frame(prj, Vec::new()).into_iter().find(|t| t.0 == text).unwrap_or_else(|| panic!("no {text}")).1;
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(prj, vec![egui::Event::PointerMoved(pos), button(true)]);
        self.frame(prj, vec![button(false)]);
        // The header opens.
        self.frame(prj, Vec::new());
        self.frame(prj, Vec::new());
    }
}

#[test]
fn a_similar_cabinet_is_found_and_taken_over_from() {
    let item = |id: u64, x: f32| PanelItem { id, kind: ItemKind::Accessory, x, y: 100.0, w: 60.0, h: 80.0, d: 70.0, ..Default::default() };
    let mut template = Enclosure { id: 8, name: "+C2".into(), items: vec![item(3, 100.0)], ..Default::default() };
    template.planes.push(MountingPlane { id: 4, name: "Upper".into(), w: 100.0, h: 100.0, distance: 50.0, thickness: 2.0, ..Default::default() });
    let mut prj = Project { next_id: 100, ..Default::default() };
    prj.layout.enclosures = vec![Enclosure { id: 9, name: "+C1".into(), items: vec![item(1, 100.0), item(2, 300.0)], ..Default::default() }, template].into();
    let before = prj.clone();
    let mut b = Bench::default();
    b.click(&mut prj, tr("Similar enclosures"));
    b.click(&mut prj, tr("Find similar enclosures"));
    assert_eq!(prj, before, "looking writes nothing");
    b.click(&mut prj, tr("Take over"));
    assert_eq!(prj.layout.enclosures[0].planes[0].name, "Upper");
    // The item without a counterpart is listed and selected by a click.
    let reason = b.ui.templates.open[0].reason.clone();
    b.click(&mut prj, &reason);
    assert_eq!(b.ui.selection, [2].into());
    prj.layout.enclosures[0].items.retain(|i| i.id != 2);
    assert!(!b.shows(&mut prj, &reason));
    // A cabinet renamed since is no longer offered.
    assert!(b.shows(&mut prj, tr("Take over")));
    prj.layout.enclosures[1].name = "+C7".into();
    assert!(!b.shows(&mut prj, tr("Take over")));
}
