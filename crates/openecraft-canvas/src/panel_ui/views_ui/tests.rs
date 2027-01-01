use super::*;

fn close(a: Orbit, b: Orbit) -> bool {
    let near = |a: f32, b: f32| (a - b).abs() < 0.01;
    near(a.yaw, b.yaw) && near(a.pitch, b.pitch) && near(a.dist, b.dist) && (0..3).all(|k| near(a.target[k], b.target[k]))
}

/// The view of `ui` under `name`, kept as the command keeps it.
fn keep(ui: &PanelUi, prj: &mut Project, id: u64, name: &str) {
    let a = ui.layout_view_args(prj, name).unwrap();
    let n = |k: &str| a[k].as_f64().unwrap() as f32;
    let enclosure = prj.layout.enclosures.iter().find(|e| e.name == a["enclosure"]).unwrap().id;
    let shown = a["shown"].as_array().unwrap().iter().map(|k| k.as_str().unwrap().to_string()).collect();
    prj.layout.views.push(LayoutView { id, name: name.into(), enclosure, yaw: n("yaw"), pitch: n("pitch"), distance: n("distance"), target: [n("x"), n("y"), n("z")], shown, home: false, section: a["section_axis"].as_str().map(|_| ui.section.unwrap()) });
}

#[test]
fn every_setting_of_a_saved_view_is_a_view_setting_of_the_3d_view() {
    assert_eq!(settings().map(|(key, _)| key).collect::<Vec<_>>(), LayoutView::SETTINGS);
    let ui = PanelUi::default();
    for (key, cmd) in settings() {
        assert_eq!(commands::def(cmd).id, key);
        assert!(ui.view_setting(cmd).is_some(), "{key}");
    }
    assert!(FRAMES.iter().all(|f| LayoutView::SETTINGS.contains(f)));
}

#[test]
fn a_saved_view_restores_the_camera_and_what_is_shown_after_a_reload() {
    let mut prj = openecraft_core::sample::example("pump_room").unwrap();
    let cabinet = prj.layout.enclosures.iter().position(|e| !e.is_room()).unwrap();
    let mut ui = PanelUi { enclosure: cabinet, view: View::ThreeD, ..Default::default() };
    assert!(ui.layout_view_args(&prj, "A").is_none(), "not drawn yet");
    let cam = Orbit { yaw: -2.0, pitch: 0.7, dist: 812.5, target: [120.0, 340.5, 60.0] };
    ui.cam = Some(cam);
    for cmd in [Cmd::LayoutWires, Cmd::LayoutHeat, Cmd::LayoutDoorOpen] {
        ui.toggle_view_setting(cmd);
    }
    let cut = openecraft_core::model::SectionPlane { axis: openecraft_core::model::Axis3::Z, at: 120.0, flip: true };
    ui.section = Some(cut);
    let shown: Vec<_> = settings().map(|(_, c)| ui.view_setting(c)).collect();
    keep(&ui, &mut prj, 9001, "A");
    let prj = openecraft_core::archive::unpack(&openecraft_core::archive::pack(&prj)).unwrap();
    // Another view, of the room, in a new session.
    let mut ui = PanelUi { enclosure: prj.layout.enclosures.iter().position(|e| e.is_room()).unwrap(), in_room: true, view: View::Plan, ..Default::default() };
    assert!(!ui.show_layout_view(&prj, 1));
    assert!(ui.show_layout_view(&prj, 9001));
    assert!(ui.enclosure == cabinet && ui.view == View::ThreeD && !ui.in_room);
    assert_eq!(settings().map(|(_, c)| ui.view_setting(c)).collect::<Vec<_>>(), shown);
    assert_eq!(ui.section, Some(cut));
    let turned = Orbit { yaw: cam.yaw + std::f32::consts::TAU, ..cam };
    assert!(close(ui.cam.unwrap(), turned), "{:?}", ui.cam);
    // Its enclosure goes, and the view with it.
    let mut prj = prj;
    ui.remove_enclosure(&mut prj, cabinet);
    assert!(prj.layout.views.is_empty());
}

#[test]
fn home_goes_to_the_view_chosen_for_the_enclosure() {
    let mut prj = openecraft_core::sample::demo_project();
    let mut ui = PanelUi { view: View::ThreeD, ..Default::default() };
    let fitted = default_cam(&prj, &ui.shown_3d(&prj, 0));
    assert!(ui.home_view(&prj, 0, fitted).is_none(), "the usual one");
    let cam = Orbit { yaw: 1.0, pitch: -0.2, dist: 700.0, target: [1.0, 2.0, 3.0] };
    ui.cam = Some(cam);
    keep(&ui, &mut prj, 9001, "A");
    assert!(ui.home_view(&prj, 0, fitted).is_none(), "only a chosen one");
    prj.layout.views[0].home = true;
    assert!(close(ui.home_view(&prj, 0, fitted).unwrap(), cam));
    // With other enclosures shown the point looked at is elsewhere: only the direction is taken.
    ui.toggle_view_setting(Cmd::LayoutLineup);
    assert!(close(ui.home_view(&prj, 0, fitted).unwrap(), Orbit { yaw: 1.0, pitch: -0.2, ..fitted }));
    // A view without a distance fits everything shown.
    prj.layout.views[0].distance = 0.0;
    assert!(close(ui.home_view(&prj, 0, fitted).unwrap(), Orbit { yaw: 1.0, pitch: -0.2, ..fitted }));
}
