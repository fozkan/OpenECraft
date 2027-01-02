use super::*;
// uses of the module
use egui::{Rect, ResizeDirection};

#[test]
fn the_edges_resize_the_window_all_around() {
    let window = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1200.0, 800.0));
    let all = edges(window, EDGE);
    for (direction, rect, _) in &all {
        assert!(window.contains_rect(*rect), "{direction:?} outside the window");
        assert!(rect.width() >= EDGE && rect.height() >= EDGE, "{direction:?} too thin");
    }
    // Every point of the border resizes in the direction of its edge or corner.
    let at = |p: egui::Pos2| all.iter().find(|(_, r, _)| r.contains(p)).map(|(d, _, _)| *d);
    assert_eq!(at(egui::pos2(1.0, 1.0)), Some(ResizeDirection::NorthWest));
    assert_eq!(at(egui::pos2(600.0, 1.0)), Some(ResizeDirection::North));
    assert_eq!(at(egui::pos2(1199.0, 400.0)), Some(ResizeDirection::East));
    assert_eq!(at(egui::pos2(1199.0, 799.0)), Some(ResizeDirection::SouthEast));
    assert_eq!(at(egui::pos2(600.0, 799.0)), Some(ResizeDirection::South));
    assert_eq!(at(egui::pos2(1.0, 400.0)), Some(ResizeDirection::West));
    assert_eq!(at(egui::pos2(600.0, 400.0)), None, "the inside is the app's");
    for x in [0.5, 300.0, 1199.5] {
        for y in [0.5, 799.5] {
            assert!(at(egui::pos2(x, y)).is_some(), "{x} {y}");
        }
    }
    for (i, (a, ra, _)) in all.iter().enumerate() {
        for (b, rb, _) in &all[i + 1..] {
            assert!(!ra.intersects(*rb) || ra.intersect(*rb).area() == 0.0, "{a:?} and {b:?} overlap");
        }
    }
}

#[test]
fn only_the_main_window_on_the_desktop_has_the_title_bar_of_the_app() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx));
    // The browser: no windows of the system, no title bar to draw.
    app.own_windows = false;
    assert!(!app.own_title_bar());
    app.own_windows = true;
    assert_eq!(app.own_title_bar(), openecraft_ui::io::OWN_TITLE_BAR);
}

#[test]
fn the_title_bar_of_the_system_can_be_chosen() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx));
    app.own_windows = true;
    // The window opens as `main.rs` builds it: nothing to change.
    assert_eq!(app.decorations_to_send(), None);
    app.shell.system_title_bar = true;
    if openecraft_ui::io::OWN_TITLE_BAR {
        assert!(!app.own_title_bar(), "the app draws no title bar of its own");
        assert_eq!(app.decorations_to_send(), Some(true), "the window gets the frame of the system");
        assert_eq!(app.decorations_to_send(), None, "once");
        app.shell.system_title_bar = false;
        assert!(app.own_title_bar());
        assert_eq!(app.decorations_to_send(), Some(false));
    } else {
        assert_eq!(app.decorations_to_send(), None, "macOS keeps its own frame");
    }
    // The browser has no window of the system.
    app.own_windows = false;
    app.shell.system_title_bar = !app.shell.system_title_bar;
    assert_eq!(app.decorations_to_send(), None);
}

#[test]
fn the_title_bar_setting_is_kept() {
    let shell = ShellState { system_title_bar: true, ..Default::default() };
    let stored: ShellState = serde_json::from_str(&serde_json::to_string(&shell).unwrap()).unwrap();
    assert!(stored.system_title_bar);
    let old: ShellState = serde_json::from_str("{}").unwrap();
    assert!(!old.system_title_bar, "stores written before keep the title bar of the app");
}

#[test]
fn the_graphics_of_a_bug_report_name_card_and_driver() {
    assert_eq!(graphics_text("Intel", "Intel(R) HD Graphics 4600", "4.3.0 - Build 20.19.15.4531"), "Intel, Intel(R) HD Graphics 4600, OpenGL 4.3.0 - Build 20.19.15.4531");
    assert_eq!(graphics_text("WebKit", "WebKit WebGL", "WebGL 2.0 (OpenGL ES 3.0 Chromium)"), "WebKit, WebKit WebGL, WebGL 2.0 (OpenGL ES 3.0 Chromium)");
    assert_eq!(graphics_text(" ", "", "\n"), "unknown");
    assert_eq!(graphics_text("A\nB", "", "").chars().count(), 2, "one line");
    assert!(graphics_text(&"x".repeat(500), "", "").chars().count() <= 200);
}

#[test]
fn the_command_line_option_keeps_the_title_bar_of_the_system() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx));
    app.keep_system_title_bar();
    app.own_windows = true;
    assert!(app.shell.system_title_bar, "the setting is turned on and stored");
    assert!(!app.own_title_bar());
    // `main.rs` opened the window with the frame of the system: nothing to change.
    assert_eq!(app.decorations_to_send(), None);
    app.shell.system_title_bar = false;
    let expected = openecraft_ui::io::OWN_TITLE_BAR.then_some(false);
    assert_eq!(app.decorations_to_send(), expected, "turned off in the settings, the app's title bar comes back");
}

#[test]
fn old_intel_drivers_keep_the_frame_of_the_system() {
    // The PC of issue #339 and the one of egui #2770.
    assert!(frame_needed_by_driver("Intel", "Intel(R) HD Graphics 4400", "4.3.0 - Build 20.19.15.4835"));
    assert!(frame_needed_by_driver("Intel", "Intel(R) HD Graphics 4600", "4.3.0 - Build 20.19.15.4624"));
    assert!(frame_needed_by_driver("Intel", "Intel(R) HD Graphics 4000", "4.0.0 - Build 10.18.10.4358"));
    // The laptop of the same reporter, where 0.1.4 works, and other drivers.
    assert!(!frame_needed_by_driver("Intel", "Intel(R) HD Graphics 620", "4.6.0 - Build 27.20.100.8681"));
    assert!(!frame_needed_by_driver("Intel", "Intel(R) UHD Graphics 630", "4.6.0 - Build 31.0.101.2111"));
    assert!(!frame_needed_by_driver("NVIDIA Corporation", "NVIDIA GeForce RTX 3060/PCIe/SSE2", "4.6.0 NVIDIA 560.94"));
    assert!(!frame_needed_by_driver("ATI Technologies Inc.", "AMD Radeon RX 6600", "4.6.0 Compatibility Profile Context 24.10.1.240924"));
    assert!(!frame_needed_by_driver("Intel", "Mesa Intel(R) HD Graphics 4400 (HSW GT2)", "4.6 (Core Profile) Mesa 24.0.5"), "Linux");
    assert!(!frame_needed_by_driver("", "", ""));
}

#[test]
fn a_driver_that_draws_the_window_shifted_gets_the_frame_of_the_system() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx));
    app.own_windows = true;
    app.driver_frame = true;
    assert!(!app.own_title_bar(), "whatever the setting says");
    let expected = openecraft_ui::io::OWN_TITLE_BAR.then_some(true);
    assert_eq!(app.decorations_to_send(), expected);
    assert!(!app.shell.system_title_bar, "nothing is stored: another graphics card gets the app's title bar again");
    // Without a context (the tests, a renderer without OpenGL) nothing is read.
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx));
    app.read_graphics(None);
    assert_eq!(app.graphics.as_deref(), Some("none"));
    assert!(!app.driver_frame);
}

#[test]
fn the_setting_stored_for_the_3d_view_governs_the_pages_of_every_editor() {
    use std::ffi::{c_char, c_void};
    extern "system" fn get_string(_: u32) -> *const c_char {
        c"3.3.0".as_ptr()
    }
    extern "system" fn nothing() -> usize {
        0
    }
    // SAFETY: a context nothing is drawn with: only its version is read, all else does nothing.
    let gl = std::sync::Arc::new(unsafe { glow::Context::from_loader_function(|name| if name == "glGetString" { get_string as *const c_void } else { nothing as *const c_void }) });
    let mut app = App::new(&eframe::CreationContext::_new_kittest(egui::Context::default()));
    app.open_project_window(Project::new_default(), None);
    let mut drawn = |stored: &str, gl| {
        app.shell = serde_json::from_str(stored).unwrap();
        app.follow_graphics_card(gl);
        let on = app.editor.gpu_pages;
        assert_eq!((app.panel_ui.gpu_3d, app.lighting.view.gpu_3d, app.parked[0].editor.gpu_pages), (on, on, on));
        on
    };
    assert!(drawn("{}", Some(&gl)), "on without a choice");
    assert!(!drawn(r#"{"gpu_3d":false}"#, Some(&gl)), "switched off for the 3D view before");
    assert!(drawn(r#"{"gpu_3d":true}"#, Some(&gl)));
    assert!(!drawn("{}", None), "no OpenGL");
}

#[test]
fn maximize_or_restore_covers_normal_maximized_and_fullscreen() {
    assert_eq!(maximize_or_restore(false, false), vec![egui::ViewportCommand::Maximized(true)]);
    assert_eq!(maximize_or_restore(true, false), vec![egui::ViewportCommand::Maximized(false)]);
    assert_eq!(maximize_or_restore(false, true), vec![egui::ViewportCommand::Fullscreen(false)]);
    assert_eq!(maximize_or_restore(true, true), vec![egui::ViewportCommand::Fullscreen(false), egui::ViewportCommand::Maximized(false)]);
}

#[test]
fn title_bar_double_click_and_restore_button_exit_fullscreen() {
    if !openecraft_ui::io::OWN_TITLE_BAR {
        return;
    }
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.own_windows = true;
    app.shell.system_title_bar = false;

    let make_input = |time: f64, maximized: bool, fullscreen: bool, events: Vec<egui::Event>| {
        let mut input = egui::RawInput { screen_rect: Some(Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0))), time: Some(time), events, ..Default::default() };
        let root = input.viewports.entry(egui::ViewportId::ROOT).or_default();
        root.maximized = Some(maximized);
        root.fullscreen = Some(fullscreen);
        input
    };
    let run_bar = |app: &mut App, input: egui::RawInput| {
        let mut out = ctx.run_ui(input, |ui| app.bare_title_bar(ui));
        out.textures_delta.clear();
        out.viewport_output.get(&egui::ViewportId::ROOT).map(|v| v.commands.clone()).unwrap_or_default()
    };

    // Initial layout frame in fullscreen (not maximized).
    run_bar(&mut app, make_input(0.0, false, true, vec![]));

    // Double-clicking the title bar while fullscreen must exit fullscreen.
    let bar_pt = egui::pos2(300.0, 10.0);
    let click = |p: egui::Pos2, pressed: bool| egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    run_bar(&mut app, make_input(0.05, false, true, vec![egui::Event::PointerMoved(bar_pt), click(bar_pt, true)]));
    run_bar(&mut app, make_input(0.08, false, true, vec![click(bar_pt, false)]));
    run_bar(&mut app, make_input(0.12, false, true, vec![click(bar_pt, true)]));
    let cmds = run_bar(&mut app, make_input(0.15, false, true, vec![click(bar_pt, false)]));
    assert!(cmds.contains(&egui::ViewportCommand::Fullscreen(false)), "title bar double-click in fullscreen should exit fullscreen, got {cmds:?}");

    // Clicking the Restore down caption button in fullscreen must show the restore icon and exit fullscreen.
    let restore = ctx.read_response(egui::Id::unique(("caption_button", Icon::WindowRestore))).expect("fullscreen should show WindowRestore caption button");
    let btn_pt = restore.interact_rect.center();
    run_bar(&mut app, make_input(0.50, false, true, vec![egui::Event::PointerMoved(btn_pt), click(btn_pt, true)]));
    let cmds = run_bar(&mut app, make_input(0.55, false, true, vec![click(btn_pt, false)]));
    assert_eq!(cmds, vec![egui::ViewportCommand::Fullscreen(false)], "restore button in fullscreen should exit fullscreen");

    // In fullscreen while also maximized, clicking Restore down exits fullscreen and un-maximizes.
    run_bar(&mut app, make_input(1.00, true, true, vec![egui::Event::PointerMoved(btn_pt), click(btn_pt, true)]));
    let cmds = run_bar(&mut app, make_input(1.05, true, true, vec![click(btn_pt, false)]));
    assert_eq!(cmds, vec![egui::ViewportCommand::Fullscreen(false), egui::ViewportCommand::Maximized(false)], "restore button in maximized fullscreen should exit fullscreen and un-maximize");
}
