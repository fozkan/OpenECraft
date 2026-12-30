use super::super::{PartsDb, Tool};
use super::*;
use egui::{pos2, vec2, PointerButton};
use openecraft_core::sample::demo_project;

const SIZE: egui::Vec2 = vec2(900.0, 1000.0);

/// The panel layout of the demo with its front view and its properties run frame by frame.
struct Bench {
    ctx: egui::Context,
    ui: PanelUi,
    prj: Project,
    an: Analysis,
    time: f64,
    drawn: Vec<Shape>,
}

impl Bench {
    fn new(prj: Project) -> Self {
        let an = Analysis::build(&prj);
        let ui = PanelUi { offset: vec2(20.0, 20.0), zoom: 1.0, fit_pending: false, show_wires: true, show_network: true, ..Default::default() };
        let mut b = Bench { ctx: egui::Context::default(), ui, prj, an, time: 0.0, drawn: Vec::new() };
        b.frame(vec![]);
        b
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time += 0.5;
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)), time: Some(self.time), events, ..Default::default() };
        let (ui, prj, an) = (&mut self.ui, &mut self.prj, &self.an);
        let mut out = self.ctx.run_ui(input, |ui_| ui.front_view(ui_, &mut CopyOnWrite::direct(prj), 0, an, &PartsDb::default()));
        out.textures_delta.clear();
        self.drawn = out.shapes.into_iter().map(|s| s.shape).collect();
    }

    /// The texts of the properties of what is selected.
    fn properties(&mut self) -> String {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(700.0, 6000.0))), ..Default::default() };
        let (ui, prj, an) = (&mut self.ui, &mut self.prj, &self.an);
        let mut out = egui::Context::default().run_ui(input, |ui_| ui.properties(ui_, prj, an, &PartsDb::default()));
        out.textures_delta.clear();
        fn texts(s: &Shape, to: &mut String) {
            match s {
                Shape::Text(t) => to.push_str(&format!("{}\n", t.galley.text())),
                Shape::Vec(v) => v.iter().for_each(|s| texts(s, to)),
                _ => {}
            }
        }
        let mut all = String::new();
        out.shapes.iter().for_each(|s| texts(&s.shape, &mut all));
        all
    }

    fn route(&mut self) {
        self.an = Analysis::build(&self.prj);
        self.frame(vec![]);
    }

    fn click(&mut self, x: f32, y: f32) {
        let fm = self.prj.layout.enclosures[0].face_offset(Face::Plate);
        let at = pos2(x + fm.x + 20.0, y + fm.y + 20.0);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![egui::Event::PointerMoved(at)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]);
        self.route();
    }

    fn wire(&self, from: &str, to: &str) -> &panel::RoutedWire {
        self.an.wiring.iter().find(|w| w.from == from && w.to == to).unwrap()
    }

    fn chosen(&self) -> usize {
        self.ui.network(&self.prj, &self.an, 0).0.iter().filter(|l| l.chosen).count()
    }
}

fn duct(id: u64, x: f32, y: f32, w: f32, h: f32) -> panel::PanelItem {
    panel::PanelItem { id, kind: ItemKind::Duct, x, y, w, h, d: 60.0, ..Default::default() }
}

/// "Done when" of the plan: a path is drawn between two ducts and the wire runs in it; closed, the
/// wire leaves it.
#[test]
fn a_wire_runs_in_the_path_drawn_between_two_ducts_until_it_is_closed() {
    let mut prj = demo_project();
    let w = Analysis::build(&prj).wiring.iter().find(|w| w.enclosure == 0 && w.legs.is_empty() && w.cable.is_empty() && w.door == (None, None) && w.route.runs.len() > 1).unwrap().clone();
    let key = w.key();
    // Two ducts at the devices of the wire, with nothing between them.
    let e = &mut prj.layout.enclosures[0];
    let (a, b) = (e.item(w.items.0).unwrap().center(), e.item(w.items.1).unwrap().center());
    let (top, bottom) = (a.y.min(b.y) + 45.0, a.y.max(b.y) - 85.0);
    assert!(bottom - top > 60.0, "{top} {bottom}");
    e.items.retain(|i| i.kind != ItemKind::Duct);
    e.items.extend([duct(9001, 20.0, top, 500.0, 40.0), duct(9002, 20.0, bottom, 500.0, 40.0)]);
    let mut b = Bench::new(prj);
    b.ui.selected_wire = Some(key.clone());
    b.frame(vec![]);
    let on_path = |b: &Bench| {
        let w = b.wire(&key.0, &key.1);
        let net = Network::new(&b.prj.layout.enclosures[0]);
        net.drawn().0.iter().any(|s| s.path && net.carries(s, &w.route))
    };
    assert!(!on_path(&b));
    // Drawn with the tool, click by click.
    b.ui.choose_tool(Tool::RoutingPath);
    b.ui.path_height = 30.0;
    b.click(300.0, top + 20.0);
    b.click(300.0, bottom + 20.0);
    b.frame(vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
    assert_eq!(b.prj.layout.enclosures[0].paths.len(), 1);
    b.ui.choose_tool(Tool::Select);
    b.ui.selected_wire = Some(key.clone());
    b.route();
    assert!(on_path(&b), "{:?}", b.wire(&key.0, &key.1).route);
    assert!(b.chosen() > 0, "its way is marked in the network");
    let dashes = |b: &Bench| b.drawn.iter().filter(|s| matches!(s, Shape::LineSegment { stroke, .. } if stroke.color == crate::style::error())).count();
    assert_eq!(dashes(&b), 0);
    b.prj.layout.enclosures[0].paths[0].closed = true;
    b.route();
    assert!(!on_path(&b));
    assert!(dashes(&b) > 3, "the closed path is dashed");
}

#[test]
fn a_wire_is_put_onto_another_way_by_a_click_on_a_duct() {
    let mut b = Bench::new(demo_project());
    // A wire and a duct of its way it can keep out of.
    let avoids = |id: u64, key: &str| {
        let mut prj = b.prj.clone();
        route_rules::lead_wire(&mut prj, key, ("", Class::Control), Take::Avoid, id);
        Analysis::build(&prj).wiring.iter().any(|w| routing3d::wire_key(w) == key && w.ruled.led)
    };
    let mut led = b.an.wiring.iter().filter(|w| w.enclosure == 0 && w.cable.is_empty() && w.legs.is_empty()).flat_map(|w| w.route.runs.iter().map(move |r| (w.key(), routing3d::wire_key(w), r.duct)));
    let (wire, key, id) = led.find(|(_, key, id)| avoids(*id, key)).expect("a wire with another way");
    drop(led);
    b.ui.selected_wire = Some(wire.clone());
    b.ui.pick_step(RulePick { of: Led::Wire(key.clone(), String::new(), Class::Control), take: Take::Avoid });
    // Beside the ducts nothing happens, and it still waits.
    let spot = b.prj.layout.enclosures[0].items.iter().find(|i| i.kind == ItemKind::Device && i.face == Face::Plate).unwrap().center();
    b.click(spot.x, spot.y);
    assert!(b.prj.layout.route_rules.is_empty() && b.ui.rule_pick.is_some());
    let c = b.prj.layout.enclosures[0].item(id).unwrap().center();
    let marked = |b: &Bench| b.drawn.iter().rposition(|s| matches!(s, Shape::Rect(r) if r.stroke.width == 2.5 && r.stroke.color == wire_highlight() && r.stroke_kind == egui::StrokeKind::Inside));
    assert!(marked(&b).is_none());
    let fm = b.prj.layout.enclosures[0].face_offset(Face::Plate);
    b.frame(vec![egui::Event::PointerMoved(pos2(c.x + fm.x + 20.0, c.y + fm.y + 20.0))]);
    assert!(marked(&b).is_some_and(|n| n > b.drawn.len() / 2), "the duct under the pointer is marked, over what is drawn");
    b.click(c.x, c.y);
    assert!(b.ui.rule_pick.is_none());
    assert_eq!(b.prj.layout.route_rules[0].wire().map(|k| k.as_str().to_string()), Some(key));
    assert_eq!(b.ui.selected_wire, Some(wire.clone()), "it stays selected");
    let w = b.wire(&wire.0, &wire.1);
    assert!(w.ruled.led && w.route.runs.iter().all(|r| r.duct != id), "{:?}", w.route.runs);
    let said = b.properties();
    assert!(said.contains("Led by routing rule 1, not through: cable duct at"), "{said}");
}

#[test]
fn the_rules_are_listed_moved_and_removed() {
    let mut b = Bench::new(demo_project());
    b.ui.change_rules(&mut b.prj, Some(Asked::Add(RuleTarget::Wires)));
    b.ui.change_rules(&mut b.prj, Some(Asked::Add(RuleTarget::Cables)));
    let duct = b.prj.layout.enclosures[0].items.iter().find(|i| i.kind == ItemKind::Duct && i.face == Face::Plate).unwrap().id;
    let ids: Vec<u64> = b.prj.layout.route_rules.iter().map(|r| r.id).collect();
    lead(&mut b.prj, &RulePick { of: Led::Rule(ids[0]), take: Take::Avoid }, duct);
    b.route();
    let said = b.properties();
    assert!(said.contains("1  all wires") && said.contains("2  all cables") && said.contains("not through: cable duct at"), "{said}");
    b.ui.change_rules(&mut b.prj, Some(Asked::Move(1, 0)));
    assert_eq!(b.prj.layout.route_rules.iter().map(|r| r.id).collect::<Vec<_>>(), [ids[1], ids[0]]);
    b.ui.change_rules(&mut b.prj, Some(Asked::RemoveStep(1, 0)));
    assert_eq!(b.prj.layout.route_rules.len(), 2, "a general rule waits for its next step");
    // A rule removed while a step for it is chosen: nothing waits any more.
    b.ui.pick_step(RulePick { of: Led::Rule(ids[1]), take: Take::Through });
    assert!(!b.ui.status.is_empty());
    b.ui.change_rules(&mut b.prj, Some(Asked::Remove(0)));
    assert!(b.ui.rule_pick.is_none() && b.prj.layout.route_rules.len() == 1);
    assert!(b.ui.status.is_empty(), "nor is a click asked for");
    // Nor after another tool was chosen, which leaves other messages alone.
    b.ui.pick_step(RulePick { of: Led::Rule(ids[0]), take: Take::Through });
    b.ui.set_tool(Tool::RoutingPath);
    assert!(b.ui.rule_pick.is_none() && b.ui.status.is_empty());
    b.ui.status = "Placed".into();
    b.ui.set_tool(Tool::Select);
    assert_eq!(b.ui.status, "Placed");
}

#[test]
fn the_network_is_a_part_of_the_3d_view() {
    let mut prj = demo_project();
    let e = &mut prj.layout.enclosures[0];
    let z = e.mounting_z() + 30.0;
    e.paths.push(routing3d::RoutingPath { id: 9009, points: vec![[60.0, 100.0, z], [60.0, 300.0, z]], width: 30.0, closed: true, ..Default::default() });
    let an = Analysis::build(&prj);
    let lines = |show_network: bool| {
        let ui = PanelUi { show_network, ..Default::default() };
        ui.routing_lines_3d(&prj, &an, &[0], &|_, q| q, None, None).iter().filter(|l| l.on_top).map(|l| l.color).collect::<Vec<_>>()
    };
    assert!(lines(false).is_empty());
    let shown = lines(true);
    assert!(shown.len() > 10 && shown.contains(&crate::style::error()), "{shown:?}");
}

/// 100 ducts, 500 wires and 20 rules: what a frame costs with the network and the rules shown.
#[test]
fn the_network_and_the_rules_of_a_large_cabinet_are_shown_in_time() {
    let mut prj = demo_project();
    let mut an = Analysis::build(&prj);
    let wires: Vec<_> = an.wiring.iter().filter(|w| w.enclosure == 0 && w.cable.is_empty()).cloned().collect();
    an.wiring = (0..500).map(|n| panel::RoutedWire { from: format!("-K{n}:1"), ..wires[n % wires.len()].clone() }).collect();
    let e = &mut prj.layout.enclosures[0];
    e.items.retain(|i| i.kind != ItemKind::Duct);
    e.items.extend((0..100u64).map(|n| if n < 50 { duct(9100 + n, 0.0, n as f32 * 60.0, 3000.0, 30.0) } else { duct(9100 + n, (n - 50) as f32 * 60.0, 0.0, 30.0, 3000.0) }));
    let potentials: Vec<String> = wires.iter().map(|w| w.potential.clone()).collect();
    prj.layout.route_rules = (0..20u64)
        .map(|n| {
            let applies_to = match n % 4 {
                0 => RuleTarget::Wires,
                1 => RuleTarget::Class(Class::Control),
                2 => RuleTarget::Potential(potentials[n as usize % potentials.len()].clone()),
                _ => RuleTarget::Route(format!("{}|{}", an.wiring[n as usize].from, an.wiring[n as usize].to).into()),
            };
            RouteRule { id: 9500 + n, applies_to, steps: vec![routing3d::RouteStep::Object { take: Take::Avoid, object: 9100 + n }], ..Default::default() }
        })
        .collect();
    let mut ui = PanelUi { show_network: true, ..Default::default() };
    ui.selected_wire = Some(an.wiring[0].key());
    // Kept from frame to frame, until the selection, the layout or the analysis changes.
    let (drawing, problems) = (ui.drawing(&prj, &an, 0), ui.kept.problems(&prj, &an));
    assert!(drawing.0.len() > 5000 && drawing.0.iter().any(|l| l.load.is_none()) && !problems.is_empty());
    let start = std::time::Instant::now();
    for _ in 0..20 {
        assert!(Rc::ptr_eq(&drawing, &ui.drawing(&prj, &an, 0)) && Rc::ptr_eq(&problems, &ui.kept.problems(&prj, &an)));
    }
    let took = start.elapsed();
    println!("a frame: {:.3} ms", took.as_secs_f64() * 50.0);
    assert!(took < openecraft_base::timing::limit(std::time::Duration::from_millis(100)), "{took:?}");
    ui.selected_wire = None;
    let unselected = ui.drawing(&prj, &an, 0);
    assert!(!Rc::ptr_eq(&drawing, &unselected) && Rc::ptr_eq(&problems, &ui.kept.problems(&prj, &an)));
    // A duct deleted: gone from both before the wires are laid again.
    prj.layout.enclosures[0].items.retain(|i| i.id != 9100);
    assert!(ui.drawing(&prj, &an, 0).0.len() < unselected.0.len());
    assert!(ui.kept.problems(&prj, &an).iter().any(|i| i.message().contains("is gone")));
    // An edited harness can close a segment a rule names: told anew with the same analysis.
    let told = ui.kept.problems(&prj, &an);
    prj.harnesses.push(Default::default());
    assert!(!Rc::ptr_eq(&told, &ui.kept.problems(&prj, &an)));
    let (before, id) = (ui.drawing(&prj, &an, 0), an.id);
    an.id = id + 1;
    assert!(!Rc::ptr_eq(&before, &ui.drawing(&prj, &an, 0)));
}

#[test]
fn a_rule_can_be_given_a_door_crossing_from_the_menu() {
    let mut prj = demo_project();
    let id = prj.new_id();
    prj.layout.enclosures[0].door_crossings.push(openecraft_core::routing3d::DoorCrossing { id, name: "C1".into(), y: 100.0, width: 50.0, ..Default::default() });
    let name = format!("door crossing C1 ({})", prj.layout.enclosures[0].name);
    assert!(objects(&prj, 0).contains(&(id, name.clone())));
    assert_eq!(step_text(&prj, &routing3d::RouteStep::Object { take: Take::Avoid, object: id }), Some(format!("not through: {name}")));
}
