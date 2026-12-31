use super::*;
use super::super::PartsDb;
use egui::{pos2, vec2, PointerButton};
use openecraft_core::panel::EnclosureExt;
use openecraft_core::parts::vec3::dist;
use openecraft_core::sample::demo_project;

/// The panel layout of the demo with its front or its 3D view run frame by frame.
struct Bench {
    ctx: egui::Context,
    ui: PanelUi,
    prj: Project,
    an: Analysis,
    time: f64,
}

const SIZE: egui::Vec2 = vec2(900.0, 1000.0);

impl Bench {
    fn new(view: View) -> Self {
        let prj = demo_project();
        let an = Analysis::build(&prj);
        let ui = PanelUi { offset: vec2(20.0, 20.0), zoom: 1.0, fit_pending: false, show_wires: true, view, ..Default::default() };
        let mut b = Bench { ctx: egui::Context::default(), ui, prj, an, time: 0.0 };
        b.frame(vec![]);
        b
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time += 0.5;
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)), time: Some(self.time), events, ..Default::default() };
        let (ui, prj, an) = (&mut self.ui, &mut self.prj, &self.an);
        let mut out = self.ctx.run_ui(input, |ui_| {
            let mut prj = CopyOnWrite::direct(prj);
            match ui.view {
                View::ThreeD => ui.view_3d(ui_, &mut prj, 0, an),
                _ => ui.front_view(ui_, &mut prj, 0, an, &PartsDb::default()),
            }
        });
        out.textures_delta.clear();
    }

    /// Routes again what was changed.
    fn route(&mut self) {
        self.an = Analysis::build(&self.prj);
        self.frame(vec![]);
    }

    fn click(&mut self, at: Pos2) {
        let button = |pressed| egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![egui::Event::PointerMoved(at)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]);
        self.route();
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![egui::Event::PointerMoved(from)]);
        self.frame(vec![button(from, true)]);
        self.frame(vec![egui::Event::PointerMoved(from + (to - from) * 0.5)]);
        self.frame(vec![egui::Event::PointerMoved(to)]);
        self.frame(vec![button(to, false)]);
        self.route();
    }

    fn key(&mut self, key: Key, shift: bool) {
        let modifiers = egui::Modifiers { shift, ..Default::default() };
        self.frame(vec![egui::Event::ModifiersChanged(modifiers), egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]);
        self.frame(vec![egui::Event::ModifiersChanged(Default::default()), egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers }]);
        self.route();
    }

    /// Where the point `x`, `y` of the plate is drawn in the front view.
    fn plate(&self, x: f32, y: f32) -> Pos2 {
        let fm = self.prj.layout.enclosures[0].face_offset(Face::Plate);
        pos2(x + fm.x + 20.0, y + fm.y + 20.0)
    }

    fn points(&self, key: &str) -> Vec<ControlPoint> {
        manual::control(&self.prj.layout, key).map_or(Vec::new(), |c| c.points.clone())
    }
}

const CABLE: &str = "-W1";
const LEAD: &str = "-K1:2|-X1:1";
const OTHER: &str = "-K1:4|-X1:2";

#[test]
fn a_route_is_laid_click_by_click_on_the_plate() {
    let mut b = Bench::new(View::Front);
    b.ui.select_key(&b.an, LEAD);
    b.ui.choose_tool(Tool::RouteByHand);
    b.click(b.plate(140.0, 460.0));
    assert_eq!(b.points(LEAD).len(), 1);
    // Near the ray along x of the last point: caught by it.
    b.click(b.plate(302.0, 465.0));
    let p = b.points(LEAD);
    assert_eq!((p.len(), p[1].at), (2, [303.0, 461.0, 0.0]));
    b.click(b.plate(300.0, 560.0));
    assert_eq!(b.points(LEAD).len(), 3);
    let it = b.an.routing.item(LEAD).unwrap();
    assert!(it.controls.len() == 3 && it.automatic.is_empty() && it.missed.is_empty(), "{:?}", it.control_error);
    // The arrow keys move the last one, with Shift farther; Backspace takes it back.
    let from = b.points(LEAD)[2].at;
    b.key(Key::ArrowRight, false);
    b.key(Key::ArrowDown, true);
    assert_eq!(b.points(LEAD)[2].at, [from[0] + 2.0, from[1] + 10.0, 0.0]);
    b.key(Key::Backspace, false);
    assert_eq!((b.points(LEAD).len(), b.ui.hand.marker), (2, Some(1)));
    // The next stretch slanted.
    b.ui.slant_route();
    b.click(b.plate(400.0, 560.0));
    let p = b.points(LEAD);
    assert!(p[2].slant && !p[1].slant, "{p:?}");
    b.key(Key::Enter, false);
    assert_eq!(b.ui.tool, Tool::Select);
    // Automatic again.
    b.ui.route_automatically();
    b.frame(vec![]);
    assert!(b.prj.layout.laid().is_empty());
}

#[test]
fn a_route_is_laid_from_its_end_too() {
    let mut b = Bench::new(View::Front);
    b.ui.select_key(&b.an, LEAD);
    b.ui.choose_tool(Tool::RouteByHand);
    // -X1 is its end: the point nearer to it is the last one of the route.
    b.click(b.plate(80.0, 570.0));
    b.click(b.plate(300.0, 570.0));
    let p = b.points(LEAD);
    assert_eq!((p[0].at[0], p[1].at[0], b.ui.hand.marker), (301.0, 81.0, Some(0)));
}

#[test]
fn a_control_point_snaps_into_the_slot_of_a_duct_wall() {
    let mut b = Bench::new(View::Front);
    b.ui.select_key(&b.an, LEAD);
    b.ui.choose_tool(Tool::RouteByHand);
    b.click(b.plate(203.0, 482.0));
    let p = b.points(LEAD)[0];
    let Some(Surface::Duct(id, 0)) = p.on else { panic!("{p:?}") };
    let d = b.prj.layout.enclosures[0].item(id).unwrap();
    assert_eq!((d.x, d.y), (40.0, 480.0));
    let (finger, step) = panel::duct_fingers(d.w);
    let in_slot = (p.at[0] % step - finger) / (step - finger);
    assert!((in_slot - 0.5).abs() < 0.01, "in the middle of the slot: {in_slot}");
    // The arrow keys: to the next slot, to the other wall.
    b.key(Key::ArrowRight, false);
    b.key(Key::ArrowDown, false);
    let q = b.points(LEAD)[0];
    assert!((q.at[0] - p.at[0] - step).abs() < 0.01 && q.on == Some(Surface::Duct(id, 1)), "{q:?}");
}

#[test]
fn a_control_point_is_dragged_along_a_ray_and_off_it() {
    let mut b = Bench::new(View::Front);
    b.ui.select_key(&b.an, LEAD);
    b.ui.choose_tool(Tool::RouteByHand);
    b.click(b.plate(300.0, 450.0));
    b.key(Key::Escape, false);
    assert_eq!(b.ui.tool, Tool::Select);
    b.drag(b.plate(300.0, 450.0), b.plate(360.0, 454.0));
    assert_eq!(b.points(LEAD)[0].at, [361.0, 451.0, 0.0]);
    b.drag(b.plate(361.0, 451.0), b.plate(401.0, 331.0));
    assert_eq!(b.points(LEAD)[0].at, [401.0, 331.0, 0.0]);
    // Deleted with the key.
    b.key(Key::Delete, false);
    assert!(b.points(LEAD).is_empty());
}

#[test]
fn a_route_follows_the_one_clicked() {
    let mut b = Bench::new(View::Front);
    b.ui.select_key(&b.an, LEAD);
    b.ui.choose_tool(Tool::RouteByHand);
    for (x, y) in [(140.0, 460.0), (300.0, 460.0), (300.0, 560.0)] {
        b.click(b.plate(x, y));
    }
    b.key(Key::Enter, false);
    b.ui.select_key(&b.an, OTHER);
    b.ui.choose_tool(Tool::FollowRoute);
    // The first click only selects the one to follow, the next one sets the start.
    b.click(b.plate(150.0, 460.0));
    assert!(b.points(OTHER).is_empty() && b.ui.open_leader().as_deref() == Some(LEAD), "{}", b.ui.status);
    b.click(b.plate(230.0, 460.0));
    // The tool goes on: the next click is where it leaves it.
    assert_eq!(b.ui.tool, Tool::FollowRoute);
    b.key(Key::Enter, false);
    assert_eq!(b.ui.tool, Tool::Select);
    assert_eq!(b.an.routing.item(OTHER).unwrap().follows.as_deref(), Some(LEAD), "{}", b.ui.status);
    b.ui.select_key(&b.an, OTHER);
    // It has no control points of its own to show, only where it goes over.
    assert!(b.points(OTHER).iter().all(|p| p.joint.is_some()));
    let far = |b: &Bench, key: &str| b.an.routing.item(key).unwrap().points.iter().map(|q| q[0]).fold(0.0, f32::max);
    let beside = |b: &Bench| (far(b, OTHER) - far(b, LEAD)).abs() < 15.0;
    let before = far(&b, LEAD);
    assert!(beside(&b), "{before} {} {:?} {:?} {:?}", far(&b, OTHER), b.an.routing.item(LEAD).unwrap().points, b.an.routing.item(OTHER).unwrap().points, b.points(OTHER));
    // The one followed is moved: it goes along.
    b.prj.edit_control(LEAD, |c| c.points.iter_mut().skip(1).for_each(|p| p.at[0] = 400.0));
    b.route();
    assert!(far(&b, LEAD) > before + 50.0, "{before} {}", far(&b, LEAD));
    assert!(beside(&b), "{} {}", far(&b, LEAD), far(&b, OTHER));
}

/// A route added with Ctrl that cannot follow is left out, and what was clicked for the others stays.
#[test]
fn a_route_that_cannot_follow_too_is_left_out() {
    let mut b = Bench::new(View::Front);
    b.ui.select_key(&b.an, LEAD);
    b.ui.choose_tool(Tool::RouteByHand);
    b.click(b.plate(140.0, 460.0));
    b.click(b.plate(300.0, 460.0));
    b.key(Key::Enter, false);
    b.ui.select_key(&b.an, OTHER);
    b.ui.choose_tool(Tool::FollowRoute);
    b.click(b.plate(200.0, 460.0));
    b.click(b.plate(180.0, 460.0));
    let before = manual::control(&b.prj.layout, OTHER);
    assert!(before.is_some(), "{}", b.ui.status);
    const GONE: &str = "-X99:1|-X99:2";
    b.ui.follow_click(&mut CopyOnWrite::direct(&mut b.prj), &b.an, Some((GONE.into(), [0.0; 3])), true);
    assert!(!b.ui.follows_now(GONE) && b.ui.follows_now(OTHER));
    assert_eq!((manual::control(&b.prj.layout, OTHER), b.ui.open_leader().as_deref()), (before, Some(LEAD)));
}

/// One route, or several, beside one up to a place, further on beside another one; every click is
/// taken back by Backspace.
#[test]
fn routes_follow_one_after_the_other_click_by_click() {
    const SECOND: &str = "-K1:6|-X1:3";
    const LAST: &str = "-K1:84|-A1:I0.2";
    let mut b = Bench::new(View::Front);
    for (key, points) in [(LEAD, &[(140.0, 460.0), (300.0, 460.0), (300.0, 560.0)][..]), (SECOND, &[(420.0, 460.0), (420.0, 560.0)])] {
        b.ui.select_key(&b.an, key);
        b.ui.choose_tool(Tool::RouteByHand);
        for (x, y) in points {
            b.click(b.plate(*x, *y));
        }
        b.key(Key::Enter, false);
    }
    let control = |b: &Bench, key: &str| b.prj.layout.control(key).filter(|c| c.follow.is_some() || !c.points.is_empty());
    let leaders = |b: &Bench, key: &str| control(b, key).map_or(Vec::new(), |c| c.leaders().map(|l| l.to_string()).collect::<Vec<_>>());
    assert!(control(&b, OTHER).is_none());
    b.ui.select_key(&b.an, OTHER);
    b.ui.choose_tool(Tool::FollowRoute);
    // Each one is selected first: that changes nothing yet.
    let clicks = [(200.0, 460.0, 0, 0), (180.0, 460.0, 1, 1), (270.0, 460.0, 1, 2), (420.0, 500.0, 1, 2), (420.0, 480.0, 2, 3), (420.0, 540.0, 2, 4)];
    let mut before = vec![control(&b, OTHER)];
    for (x, y, stretches, joints) in clicks {
        b.click(b.plate(x, y));
        let Some(c) = control(&b, OTHER) else {
            assert_eq!(stretches, 0, "{x} {y}: {}", b.ui.status);
            before.push(None);
            continue;
        };
        assert_eq!((leaders(&b, OTHER).len(), c.points.iter().filter(|p| p.joint.is_some()).count()), (stretches, joints), "{x} {y}: {} {c:?}", b.ui.status);
        let it = b.an.routing.item(OTHER).unwrap();
        assert!(it.routed() && it.missed.is_empty(), "{x} {y}: {:?} {:?}", it.missed, it.control_error);
        // Out of the cable duct to the one it follows in right angles.
        assert!(!it.points.windows(2).any(|s| (0..2).all(|k| (s[1][k] - s[0][k]).abs() > 20.0)), "{x} {y}: {:?}", it.points);
        before.push(Some(c));
    }
    assert_eq!(leaders(&b, OTHER), [LEAD, SECOND]);
    while let Some(c) = before.pop() {
        assert_eq!(control(&b, OTHER), c, "{}", before.len());
        b.key(Key::Backspace, false);
    }
    // Undone in the editor, a click does not come back with the next one.
    b.click(b.plate(200.0, 460.0));
    b.click(b.plate(180.0, 460.0));
    let one = b.prj.clone();
    b.click(b.plate(270.0, 460.0));
    b.prj = one;
    b.route();
    assert_eq!(b.ui.open_leader().as_deref(), Some(LEAD), "its end is set next");
    b.click(b.plate(250.0, 460.0));
    let to = b.points(OTHER);
    assert!(to.len() == 2 && (to[1].at[0] - 250.0).abs() < 2.0, "{to:?}");
    for _ in 0..3 {
        b.key(Key::Backspace, false);
    }
    // Clicked with Ctrl another one follows too; both do so with the next click.
    b.ui.hand.following.add(&b.prj, &b.an, LAST.into());
    b.click(b.plate(200.0, 460.0));
    b.click(b.plate(180.0, 460.0));
    b.click(b.plate(270.0, 460.0));
    assert_eq!((leaders(&b, OTHER), leaders(&b, LAST)), (vec![LEAD.to_string()], vec![LEAD.to_string()]), "{}", b.ui.status);
}

#[test]
fn a_route_is_put_under_the_one_clicked() {
    let mut b = Bench::new(View::Front);
    b.ui.select_key(&b.an, LEAD);
    b.ui.choose_tool(Tool::RouteByHand);
    for (x, y) in [(140.0, 460.0), (300.0, 460.0), (300.0, 560.0)] {
        b.click(b.plate(x, y));
    }
    b.key(Key::Enter, false);
    b.ui.select_key(&b.an, OTHER);
    b.ui.choose_tool(Tool::LayUnder);
    b.click(b.plate(230.0, 460.0));
    let c = b.prj.layout.control(OTHER).unwrap();
    assert_eq!((&b.ui.tool, c.layer, c.points.len(), &c.follow), (&Tool::Select, -1, 0, &None), "{}", b.ui.status);
}

#[test]
fn control_points_are_set_on_surfaces_in_the_3d_view() {
    let mut b = Bench::new(View::ThreeD);
    b.ui.door_open = true;
    for _ in 0..12 {
        b.frame(vec![]);
    }
    b.ui.select_key(&b.an, CABLE);
    b.ui.choose_tool(Tool::RouteByHand);
    assert_eq!(b.ui.view, View::ThreeD);
    b.click(pos2(430.0, 600.0));
    let own = |b: &Bench| b.points(CABLE).into_iter().filter(|p| !b.ui.hand.kept.contains(p)).collect::<Vec<_>>();
    let p = own(&b);
    assert_eq!(p.len(), 1, "{}", b.ui.status);
    assert!(p[0].on.is_some(), "{p:?}");
    b.click(pos2(560.0, 640.0));
    assert_eq!(own(&b).len(), 2);
    b.frame(vec![egui::Event::PointerMoved(pos2(500.0, 520.0))]);
    let it = b.an.routing.item(CABLE).unwrap();
    assert!(it.routed() && it.controls.len() == b.points(CABLE).len(), "{:?} {:?}", it.control_error, b.points(CABLE));
    // On the grid of the enclosure, whatever pixel was clicked.
    for q in own(&b) {
        let at = panel::face_point(&b.prj.layout.enclosures[0], Face::Plate, q.at);
        assert_eq!(q.on, Some(Surface::Face(Face::Plate)));
        assert!((0..2).all(|k| (at[k] / 2.0 - (at[k] / 2.0).round()).abs() < 1e-2), "{at:?}");
    }
}

#[test]
fn a_ray_catches_the_pointer_near_it() {
    // Seen straight from the front, one mm a pixel.
    let to_view = |q: V3| q;
    let screen = |v: V3| Some((pos2(v[0], v[1]), 1000.0 - v[2]));
    let through = |_: Option<usize>, _: Option<usize>, q: V3| q;
    let space = |x: f32, y: f32| Space3d { to_view: &to_view, through: &through, door_angle: 0.0, shown: &[], screen: &screen, eye: [x, y, 1000.0], toward: [0.0, 0.0, -1.0] };
    let from = [100.0, 100.0, 20.0];
    assert_eq!(space(203.0, 105.0).caught(from, false, pos2(203.0, 105.0)), Some((0, [203.0, 100.0, 20.0])));
    assert_eq!(space(96.0, 300.0).caught(from, false, pos2(96.0, 300.0)), Some((1, [100.0, 300.0, 20.0])));
    assert_eq!(space(200.0, 200.0).caught(from, false, pos2(200.0, 200.0)), None);
    // At the control point itself none is chosen yet.
    assert_eq!(space(105.0, 100.0).caught(from, false, pos2(105.0, 100.0)), None);
    assert_eq!((caught_2d(pos2(0.0, 0.0), pos2(50.0, 5.0)), caught_2d(pos2(0.0, 0.0), pos2(3.0, -50.0)), caught_2d(pos2(0.0, 0.0), pos2(40.0, 40.0))), (Some(0), Some(1), None));
    // Seen aslant, the ray towards the eye is one, too, but not on the door: its points stay on it.
    let aslant = |v: V3| Some((pos2(v[0] + v[2], v[1] + v[2] / 2.0), 1000.0 - v[2]));
    let space = Space3d { screen: &aslant, eye: [320.0 - 1000.0, 210.0 - 500.0, 1000.0], toward: [2.0 / 3.0, 1.0 / 3.0, -2.0 / 3.0], ..space(0.0, 0.0) };
    let (axis, at) = space.caught(from, false, pos2(320.0, 210.0)).unwrap();
    assert!(axis == 2 && dist(at, [100.0, 100.0, 220.0]) < 0.1, "{at:?}");
    assert_eq!(space.caught(from, true, pos2(320.0, 210.0)), None);
}

#[test]
fn a_point_of_the_view_is_found_in_the_turned_enclosure_it_lies_in() {
    let b = Bench::new(View::ThreeD);
    let it = b.an.routing.item(CABLE).unwrap();
    let k = it.enclosures[0];
    let pose = SitePose { at: [3000.0, 0.0, 500.0], angle: std::f32::consts::FRAC_PI_2 };
    let shown = [(k, pose)];
    let (to_view, through, screen) = (|q: V3| q, |_: Option<usize>, _: Option<usize>, q: V3| q, |_: V3| None);
    let space = Space3d { to_view: &to_view, through: &through, door_angle: 0.0, shown: &shown, screen: &screen, eye: [0.0; 3], toward: [0.0, 0.0, -1.0] };
    let (hit, q, door) = space.hit(&b.prj, it, pose.apply([100.0, 200.0, 30.0])).unwrap();
    let at = panel::positions(&b.prj.layout)[k];
    assert!(hit == k && !door);
    assert!(dist(q, [at[0] + 100.0, at[1] + b.prj.layout.enclosures[k].height - 200.0, at[2] + 30.0]) < 0.1, "{q:?}");
    // On the open door it is where it lies there with the door closed.
    let e = &b.prj.layout.enclosures[k];
    let leaf = &panel::doors::leaves(e)[0];
    let open = Space3d { door_angle: 1.8, ..space };
    let on = [400.0, 300.0, e.depth - 20.0];
    let (hit, q, door) = open.hit(&b.prj, it, pose.apply(super::super::door_swing(e, leaf, 1.8, on))).unwrap();
    assert!(hit == k && door);
    assert!(dist(q, [at[0] + on[0], at[1] + e.height - on[1], at[2] + on[2]]) < 0.1, "{q:?}");
    // A route that stays on the door runs through no enclosure: the one of its ends counts.
    let mut stays = it.clone();
    stays.enclosures.clear();
    stays.ends[0].enclosure = Some(k);
    let (hit, _, door) = open.hit(&b.prj, &stays, pose.apply(super::super::door_swing(e, leaf, 1.8, on))).unwrap();
    assert!(hit == k && door);
    // Nothing of the route is shown: no point.
    assert!(Space3d { shown: &[], ..space }.hit(&b.prj, it, [0.0; 3]).is_none());
}

#[test]
fn the_control_point_selected_is_not_carried_over_to_another_route() {
    let mut b = Bench::new(View::Front);
    b.ui.select_route(&b.an, CABLE);
    b.ui.hand.marker = Some(1);
    b.ui.select_route(&b.an, CABLE);
    assert_eq!(b.ui.hand.marker, Some(1));
    b.ui.select_route(&b.an, "-W2");
    assert_eq!(b.ui.hand.marker, None);
}

/// The status bar says which route is laid and what comes next, as long as the tool is on.
#[test]
fn the_step_of_the_tools_that_lay_routes_is_told() {
    let mut b = Bench::new(View::Front);
    let step = |b: &Bench| b.ui.routing_step(&b.an);
    assert_eq!(step(&b), None);
    b.ui.select_key(&b.an, OTHER);
    b.ui.choose_tool(Tool::RouteByHand);
    let first = step(&b).unwrap();
    b.click(b.plate(420.0, 460.0));
    let next = step(&b).unwrap();
    assert!(first != next && next.contains("Start: "), "{first} {next}");
    b.key(Key::Enter, false);
    assert_eq!(step(&b), None);
    b.ui.choose_tool(Tool::RouteByHand);
    b.ui.select_key(&b.an, LEAD);
    b.ui.choose_tool(Tool::FollowRoute);
    // The one to follow, the start, the end, the next one.
    let mut steps = vec![step(&b).unwrap()];
    for (x, y) in [(420.0, 500.0), (420.0, 480.0), (250.0, 495.0)] {
        b.click(b.plate(x, y));
        steps.push(step(&b).unwrap());
    }
    for (step, says) in steps.iter().zip(["Select the one to follow", "Set the start point", "Set the end point", "Select the next one to follow"]) {
        assert!(step.contains(says), "{says}: {steps:?} {}", b.ui.status);
    }
    b.ui.stop_hand();
    assert_eq!(step(&b), None);
}

/// First the route, then the tool: without one selected the tools that lay routes are not offered.
#[test]
fn the_tools_that_lay_routes_need_one_selected() {
    let mut b = Bench::new(View::Front);
    assert!(!b.ui.can_lay());
    b.ui.select_key(&b.an, OTHER);
    assert!(b.ui.can_lay());
    // Switched on it can be switched off again, whatever is selected.
    b.ui.choose_tool(Tool::FollowRoute);
    (b.ui.selected_wire, b.ui.selected_route) = (None, None);
    assert!(b.ui.can_lay());
    b.ui.stop_hand();
    assert!(!b.ui.can_lay());
}

#[test]
fn a_tool_that_cannot_lay_a_route_says_so() {
    let mut b = Bench::new(View::Front);
    b.ui.face = Face::Door;
    b.ui.choose_tool(Tool::RouteByHand);
    assert!(b.ui.tool == Tool::Select && b.ui.status.contains("mounting plate"), "{}", b.ui.status);
    b.ui.face = Face::Plate;
    b.ui.choose_tool(Tool::RouteByHand);
    assert!(b.ui.tool == Tool::RouteByHand);
    // Without a route chosen it asks for one, whether it runs to the door or not.
    let asks = b.ui.hand_help(&b.an);
    for door in [true, false] {
        b.ui.select_wire(b.an.wiring.iter().find(|w| (w.door != (None, None)) == door).unwrap().key());
        assert_ne!(b.ui.hand_help(&b.an), asks);
    }
}

/// A wire to a device on the door is laid by hand on the open door as one in the cabinet.
#[test]
fn a_wire_to_the_door_is_laid_on_the_open_door() {
    const DOOR: &str = "-S3:14|-Q1:21";
    let mut b = Bench::new(View::ThreeD);
    b.ui.door_open = true;
    for _ in 0..12 {
        b.frame(vec![]);
    }
    b.ui.select_key(&b.an, DOOR);
    assert_eq!(b.ui.control_key(&b.an).as_deref(), Some(DOOR));
    // Where a point of the door is drawn: a control point there shows it.
    let on = |b: &Bench, x: f32, y: f32| ControlPoint { enclosure: b.prj.layout.enclosures[0].id, at: [x, y, 0.0], on: Some(Surface::Face(Face::Door)), ..Default::default() };
    let drawn = |b: &mut Bench, x: f32, y: f32| {
        let was = b.prj.clone();
        let p = on(b, x, y);
        manual::lay(&mut b.prj, &b.an.routing, DOOR, vec![p], false).unwrap();
        b.route();
        let at = b.ui.handles_3d[0].0;
        b.prj = was;
        b.route();
        at
    };
    let (first, second, to) = (drawn(&mut b, 250.0, 500.0), drawn(&mut b, 100.0, 500.0), drawn(&mut b, 250.0, 620.0));
    b.ui.choose_tool(Tool::RouteByHand);
    b.click(first);
    b.click(second);
    let near = |p: &ControlPoint, x: f32, y: f32| p.on_door() && (p.at[0] - x).abs() < 8.0 && (p.at[1] - y).abs() < 8.0;
    // Among the points that keep the rest of its way.
    let p = b.points(DOOR);
    let n = p.iter().position(|p| near(p, 250.0, 500.0)).unwrap_or_else(|| panic!("{} {p:?}", b.ui.status));
    assert!(near(&p[n + 1], 100.0, 500.0), "{} {p:?}", b.ui.status);
    let it = b.an.routing.item(DOOR).unwrap();
    assert!(it.controls.len() == p.len() && it.control_error.is_none(), "{:?}", it.control_error);
    // Dragged it stays on the door.
    b.key(Key::Enter, false);
    let from = b.ui.handles_3d.iter().find(|h| h.1.index == n).unwrap().0;
    b.drag(from, to);
    let q = b.points(DOOR);
    assert!(q.len() == p.len() && near(&q[n], 250.0, 620.0), "{} {q:?}", b.ui.status);
}

/// A route whose first point is on the door is laid from the device there, and its points are counted from there as they
/// were set: from the hinge on, too, and on into the cabinet. Backspace takes the last one back.
#[test]
fn backspace_restores_the_way_before_the_click() {
    const DOOR: &str = "-S3:14|-Q1:21";
    let mut b = Bench::new(View::Front);
    b.ui.select_key(&b.an, DOOR);
    b.ui.choose_tool(Tool::RouteByHand);
    // (Which of its ends -S3 on the door is.)
    let from_end = b.an.routing.item(DOOR).unwrap().ends[1].tag.starts_with("-S3");
    let e = b.prj.layout.enclosures[0].id;
    let point = |face: Face, x: f32, y: f32| ControlPoint { enclosure: e, at: [x, y, 0.0], on: Some(Surface::Face(face)), ..Default::default() };
    for p in [point(Face::Door, 100.0, 500.0), point(Face::Door, 250.0, 500.0)] {
        b.ui.set_marker(&mut b.prj, &b.an, DOOR, p);
        b.route();
    }
    let was = (b.points(DOOR), b.ui.hand.marker, b.ui.hand.back);
    let numbers = |b: &Bench| b.ui.control_handles(&b.prj, &b.an).iter().map(|h| h.number).collect::<Vec<_>>();
    assert_eq!((was.0.len(), was.2, numbers(&b)), (2, from_end, if from_end { vec![2, 1] } else { vec![1, 2] }));
    b.ui.set_marker(&mut b.prj, &b.an, DOOR, point(Face::Plate, 60.0, 400.0));
    b.route();
    assert_eq!((b.points(DOOR).len(), b.ui.hand.back, numbers(&b)), (3, from_end, if from_end { vec![3, 2, 1] } else { vec![1, 2, 3] }));
    b.key(Key::Backspace, false);
    assert_eq!((b.points(DOOR), b.ui.hand.marker, b.ui.hand.back), was);
}

/// Laid on after the tool was left, the points set before stay in the order they were set, whichever end of the route
/// is on the door.
#[test]
fn a_route_laid_on_later_keeps_the_order_of_its_points() {
    let b = Bench::new(View::Front);
    let on_door = |tag: &str| ["-S", "-P"].iter().any(|t| tag.starts_with(t));
    let over = |end: usize| b.an.routing.items.iter().find(|i| i.routed() && on_door(&i.ends[end].tag) && !on_door(&i.ends[1 - end].tag)).map(|i| i.key.clone());
    for (from_end, key) in [(false, over(0).unwrap()), (true, over(1).unwrap())] {
        let mut b = Bench::new(View::Front);
        b.ui.select_key(&b.an, &key);
        b.ui.choose_tool(Tool::RouteByHand);
        let e = b.prj.layout.enclosures[0].id;
        let point = |face: Face, x: f32, y: f32| ControlPoint { enclosure: e, at: [x, y, 0.0], on: Some(Surface::Face(face)), ..Default::default() };
        for p in [point(Face::Door, 100.0, 500.0), point(Face::Door, 100.0, 700.0)] {
            b.ui.set_marker(&mut b.prj, &b.an, &key, p);
            b.route();
        }
        let door = |b: &Bench| b.points(&key).iter().filter(|p| p.on_door()).map(|p| p.at).collect::<Vec<_>>();
        let was = door(&b);
        b.ui.stop_hand();
        b.ui.choose_tool(Tool::RouteByHand);
        b.ui.set_marker(&mut b.prj, &b.an, &key, point(Face::Plate, 60.0, 600.0));
        b.route();
        assert_eq!(door(&b), was, "{key}");
        let numbers: Vec<usize> = b.ui.control_handles(&b.prj, &b.an).iter().map(|h| h.number).collect();
        assert_eq!(numbers, if from_end { [3, 2, 1] } else { [1, 2, 3] }, "{key}");
    }
}

/// Chosen again the tool begins anew at the device nearer to the next point, the points set before stay; from a control
/// point selected before it goes on from there.
#[test]
fn a_route_laid_on_later_starts_anew_or_from_the_point_selected() {
    let b = Bench::new(View::Front);
    let on_door = |tag: &str| ["-S", "-P"].iter().any(|t| tag.starts_with(t));
    let key = b.an.routing.items.iter().find(|i| i.routed() && on_door(&i.ends[1].tag) && !on_door(&i.ends[0].tag)).unwrap().key.clone();
    let e = b.prj.layout.enclosures[0].id;
    let point = |face: Face, x: f32, y: f32| ControlPoint { enclosure: e, at: [x, y, 0.0], on: Some(Surface::Face(face)), ..Default::default() };
    let laid = |select: bool| {
        let mut b = Bench::new(View::Front);
        b.ui.select_key(&b.an, &key);
        b.ui.choose_tool(Tool::RouteByHand);
        let set = |b: &mut Bench, p: ControlPoint| {
            b.ui.set_marker(&mut b.prj, &b.an, &key, p);
            b.route();
        };
        set(&mut b, point(Face::Door, 100.0, 500.0));
        set(&mut b, point(Face::Door, 100.0, 700.0));
        b.key(Key::Enter, false);
        assert_eq!(b.ui.hand.marker, None);
        if select {
            let two = b.ui.control_handles(&b.prj, &b.an).into_iter().find(|h| h.number == 2).unwrap();
            b.ui.click_marker(Some(&two), &b.prj, &b.an);
        }
        b.ui.choose_tool(Tool::RouteByHand);
        set(&mut b, point(Face::Plate, 60.0, 640.0));
        set(&mut b, point(Face::Plate, 60.0, 560.0));
        // (In the order of the wire, from the device in the cabinet on.)
        b.points(&key).iter().map(|p| (p.on_door(), p.at[1].round())).collect::<Vec<_>>()
    };
    assert_eq!(laid(false), [(false, 640.0), (false, 560.0), (true, 700.0), (true, 500.0)]);
    assert_eq!(laid(true), [(false, 560.0), (false, 640.0), (true, 700.0), (true, 500.0)]);
}

#[test]
fn control_points_on_the_door_are_not_moved_on_the_plate() {
    let mut b = Bench::new(View::Front);
    let key = "-S3:14|-Q1:21";
    let e = b.prj.layout.enclosures[0].id;
    let points = [[300.0, 580.0, 0.0], [90.0, 580.0, 0.0]].map(|at| ControlPoint { enclosure: e, at, on: Some(Surface::Face(Face::Door)), ..Default::default() });
    manual::lay(&mut b.prj, &b.an.routing, key, points.to_vec(), false).unwrap();
    b.route();
    b.ui.select_key(&b.an, key);
    b.frame(vec![]);
    let handles = b.ui.control_handles(&b.prj, &b.an);
    assert!(handles.len() == 2 && handles.iter().all(|h| h.leaf == Some(0)) && b.ui.handles_2d(&b.prj, &b.an, 0).is_empty());
    let pos = panel::positions(&b.prj.layout);
    let q = routing_ui::face_xy(&b.prj, &pos, 0, Face::Plate, handles[0].at);
    let at = b.plate(q.x, q.y);
    b.drag(at, at + vec2(60.0, 30.0));
    assert_eq!(b.points(key), points);
    // One in the cabinet is, as before.
    b.ui.select_key(&b.an, LEAD);
    b.ui.choose_tool(Tool::RouteByHand);
    b.click(b.plate(140.0, 460.0));
    assert_eq!(b.ui.handles_2d(&b.prj, &b.an, 0).len(), 1);
}

/// While the tool `tool` is on in the 3D view a right click anywhere keeps the route it is for, and Esc closes the
/// menu only.
fn the_context_menu_leaves(tool: Tool) {
    let mut b = Bench::new(View::ThreeD);
    b.ui.select_key(&b.an, LEAD);
    b.ui.choose_tool(tool.clone());
    for (x, y) in (2..8).flat_map(|x| (2..9).map(move |y| (x as f32 * 100.0, y as f32 * 100.0))) {
        let at = pos2(x, y);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: PointerButton::Secondary, pressed, modifiers: Default::default() };
        for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![]] {
            b.frame(events);
        }
        assert!(egui::Popup::is_any_open(&b.ctx), "{at:?}");
        assert_eq!(b.ui.control_key(&b.an).as_deref(), Some(LEAD), "{at:?}");
        b.key(Key::Escape, false);
        assert!(!egui::Popup::is_any_open(&b.ctx) && b.ui.tool == tool, "{at:?}");
    }
    b.key(Key::Escape, false);
    assert!(b.ui.tool == Tool::Select);
}

#[test]
fn the_context_menu_leaves_the_route_laid_by_hand() {
    the_context_menu_leaves(Tool::RouteByHand);
}

#[test]
fn the_context_menu_leaves_the_route_that_follows() {
    the_context_menu_leaves(Tool::FollowRoute);
}
