use super::*;
use super::super::tests::opened_demo;
// uses of the module
use super::super::App;
use super::super::test_steps::{one_step, refused};
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::model::Project;
use openecraft_core::numbering::{DeviceNumbering, PageNumbering};

fn devices() -> DeviceNumbering {
    DeviceNumbering { start: 5, ..Default::default() }
}

#[test]
fn drawing_the_windows_writes_nothing() {
    let (ctx, mut app) = opened_demo();
    app.numbering_ui.show_devices = true;
    app.numbering_ui.show_pages = true;
    let (rev, writes) = (app.session.history.rev, app.session.prj.writes());
    for _ in 0..2 {
        ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), ..Default::default() }, |ui| {
            app.numbering_windows(&ui.ctx().clone());
        })
        .drop_without_applying_deltas();
    }
    assert!(app.numbering_ui.show_devices && app.numbering_ui.show_pages);
    assert_eq!((app.session.history.rev, app.session.prj.writes()), (rev, writes));
    assert!(!app.session.has_open_ops());
}

#[test]
fn numbering_the_devices_is_one_step_of_the_command() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let n = one_step(&mut session, "renumber_devices", |s| number_devices(s, &plugins, &devices())).unwrap();
    assert!(n > 0);
    // Only the devices of one page.
    let prj = openecraft_core::sample::demo_project();
    let page = (0..prj.pages.len()).find(|&i| !openecraft_core::numbering::plan_devices(&prj, &DeviceNumbering { pages: vec![i], ..devices() }).is_empty()).expect("a page with devices to number");
    let mut session = Session::new(prj, None);
    let some = one_step(&mut session, "renumber_devices", |s| number_devices(s, &plugins, &DeviceNumbering { pages: vec![page], ..devices() })).unwrap();
    assert!(some > 0 && some <= n);
}

#[test]
fn the_window_and_the_command_number_by_rows_alike() {
    let plugins = Plugins::new(Vec::<String>::new());
    let opts = DeviceNumbering { by_rows: true, ..devices() };
    let prj = openecraft_core::sample::demo_project();
    let plan = openecraft_core::numbering::plan_devices(&prj, &opts);
    assert_ne!(plan, openecraft_core::numbering::plan_devices(&prj, &devices()));
    let mut by_core = prj.clone();
    openecraft_core::numbering::renumber_devices(&mut by_core, &opts);
    let mut session = Session::new(prj, None);
    assert_eq!(number_devices(&mut session, &plugins, &opts), Ok(plan.len()));
    let tags = |prj: &Project| prj.pages.iter().flat_map(|p| p.symbols.iter().map(|s| s.tag.clone())).collect::<Vec<_>>();
    assert_eq!(tags(&session.prj), tags(&by_core));
}

#[test]
fn a_value_still_being_typed_becomes_a_step_before_the_numbering() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let rev = session.history.rev;
    let mut s = session.prj.wire_numbering.clone();
    s.prefix = "N".into();
    openecraft_panes::app::cables_ui::open_numbering(&mut session, s).unwrap();
    assert!(session.has_open_ops());
    number_devices(&mut session, &plugins, &devices()).unwrap();
    assert_eq!(session.history.rev, rev + 2);
    session.undo();
    assert_eq!(session.prj.wire_numbering.prefix, "N");
}

#[test]
fn numbering_the_pages_is_one_step_of_the_command() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let opts = PageNumbering { start: 10, step: 5, ..Default::default() };
    let n = one_step(&mut session, "renumber_pages", |s| number_pages(s, &plugins, &opts)).unwrap();
    assert!(n > 0);
    assert!(session.prj.pages.iter().any(|p| p.name.contains("10")));
}

#[test]
fn a_refused_numbering_changes_nothing_and_makes_no_step() {
    let mut plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    // A placeholder the command does not know.
    refused(&mut session, |s| number_devices(s, &plugins, &DeviceNumbering { format: "{nope}{n}".into(), ..devices() }));
    // A step of 0.
    refused(&mut session, |s| number_pages(s, &plugins, &PageNumbering { step: 0, ..Default::default() }));
    // A page the project no longer has.
    refused(&mut session, |s| number_devices(s, &plugins, &DeviceNumbering { pages: vec![99], ..devices() }));
    refused(&mut session, |s| number_pages(s, &plugins, &PageNumbering { pages: vec![99], ..Default::default() }));
    // The plugins switched off.
    plugins.set_enabled("devices", false);
    plugins.set_enabled("pages", false);
    assert!(plugins.command("renumber_devices").is_none() && plugins.command("renumber_pages").is_none());
    refused(&mut session, |s| number_devices(s, &plugins, &devices()));
    refused(&mut session, |s| number_pages(s, &plugins, &PageNumbering::default()));
}

#[test]
fn the_window_draws_with_the_plugin_switched_off_and_writes_nothing() {
    let (ctx, mut app) = opened_demo();
    app.plugins.set_enabled("devices", false);
    app.numbering_ui.show_devices = true;
    app.numbering_ui.devices = devices();
    let (rev, writes) = (app.session.history.rev, app.session.prj.writes());
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), ..Default::default() }, |ui| {
        app.numbering_windows(&ui.ctx().clone());
    })
    .drop_without_applying_deltas();
    assert!(app.numbering_ui.show_devices);
    assert_eq!(app.numbering_ui.devices.start, 5);
    assert_eq!((app.session.history.rev, app.session.prj.writes()), (rev, writes));
}

/// The page at row `i` without a designation, so that its full name is the name.
fn bare(prj: &mut Project, i: usize, name: &str) {
    let p = &mut prj.pages[i];
    p.name = name.into();
    p.function = Default::default();
    p.location = Default::default();
    p.assignment = Default::default();
    p.other = Default::default();
    p.designation = Default::default();
}

#[test]
fn pages_that_cannot_be_told_apart_by_their_name_are_refused() {
    let plugins = Plugins::new(Vec::<String>::new());
    for case in ["blank", "comma", "untrimmed", "duplicate"] {
        let mut prj = openecraft_core::sample::demo_project();
        assert!(prj.pages.len() >= 4);
        match case {
            "blank" => bare(&mut prj, 1, " "),
            "comma" => {
                bare(&mut prj, 1, "1,2");
                bare(&mut prj, 2, "1");
                bare(&mut prj, 3, "2");
            }
            "untrimmed" => bare(&mut prj, 1, "3 "),
            _ => {
                bare(&mut prj, 1, "7");
                bare(&mut prj, 2, "7");
            }
        }
        let mut session = Session::new(prj, None);
        let e = refused(&mut session, |s| number_devices(s, &plugins, &DeviceNumbering { pages: vec![1], ..devices() }));
        assert!(e.contains("rename it first"), "{case}: {e}");
        refused(&mut session, |s| number_pages(s, &plugins, &PageNumbering { pages: vec![1], ..Default::default() }));
        refused(&mut session, |s| openecraft_panes::app::command_search::align_selection(s, &plugins, 1, &Default::default(), openecraft_core::arrange::Align::Left));
        refused(&mut session, |s| openecraft_panes::app::command_search::distribute_selection(s, &plugins, 1, &Default::default(), true));
    }
}

#[test]
fn a_page_with_a_plain_name_is_numbered_alone() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = openecraft_core::sample::demo_project();
    bare(&mut prj, 1, "12");
    assert_eq!(page_name(&prj, 1).unwrap(), "12");
    assert!(page_name(&prj, 99).is_err());
    let mut session = Session::new(prj, None);
    number_devices(&mut session, &plugins, &DeviceNumbering { pages: vec![1], ..devices() }).unwrap();
}

#[test]
fn a_blank_format_is_the_default_in_the_preview_and_in_the_command() {
    let plugins = Plugins::new(Vec::<String>::new());
    let blank = DeviceNumbering { format: "  ".into(), start: 5, ..Default::default() };
    assert_eq!(effective(&blank).format, DeviceNumbering::default().format);
    assert_eq!(effective(&DeviceNumbering { format: "{n}".into(), ..blank.clone() }).format, "{n}");
    let prj = openecraft_core::sample::demo_project();
    let planned = openecraft_core::numbering::plan_devices(&prj, &effective(&blank));
    assert!(!planned.is_empty());
    let mut session = Session::new(prj, None);
    let renamed = number_devices(&mut session, &plugins, &blank).unwrap();
    assert_eq!(renamed, planned.len());
    for (old, new) in planned {
        assert!(session.prj.devices.contains_key(new.as_str()) || session.prj.pages.iter().flat_map(|p| &p.symbols).any(|s| s.tag == new), "{old} -> {new}");
    }
}

#[test]
fn the_device_tag_settings_are_written_once_they_can_be_read_and_follow_undo() {
    let (ctx, mut app) = opened_demo();
    let frame = |app: &mut App| {
        ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), ..Default::default() }, |ui| {
            app.device_tags_body(ui);
        })
        .drop_without_applying_deltas();
    };
    // Drawn as they are: nothing is written.
    frame(&mut app);
    assert!(!app.session.has_open_ops());
    let was = app.session.prj.device_tags.clone();
    // A format being typed that cannot be read yet stays in the draft.
    let t = app.numbering_ui.tags.as_mut().unwrap();
    t.draft.by_format = true;
    t.draft.format = "{letter}{page:2}.{column".into();
    frame(&mut app);
    assert_eq!(app.session.prj.device_tags, was);
    app.numbering_ui.tags.as_mut().unwrap().draft.format = "{letter}{page:2}.{column}{row}".into();
    frame(&mut app);
    assert!(app.session.prj.device_tags.by_format && app.session.has_open_ops());
    assert!(app.session.commit(true));
    // Undo takes the settings back, and the draft follows.
    app.session.undo();
    frame(&mut app);
    assert_eq!(app.session.prj.device_tags, was);
    assert_eq!(app.numbering_ui.tags.as_ref().unwrap().draft, was);
}

#[test]
fn examples_of_tag_formats() {
    assert_eq!(tag_example("{letter}{page:2}.{column}{row}").as_deref(), Ok("-K03.4B"));
    assert_eq!(tag_example("{letter}{n:3}").as_deref(), Ok("-K001"));
    assert_eq!(tag_example("letter & pad_digits(page, 2) & \".\" & column & row").as_deref(), Ok("-K03.4B"));
    assert_eq!(tag_example("letter & pad(n, 3)").as_deref(), Ok("-K001"));
    assert!(tag_example("{page}").is_err());
}

/// #2748: the scope of the window is the one the command gets, and a scope that names no devices numbers none.
#[test]
fn the_window_numbers_the_devices_of_its_scope() {
    let (_, mut app) = opened_demo();
    let page = app.session.page;
    let symbol = app.session.prj.pages.iter().enumerate().find_map(|(i, pg)| pg.symbols.iter().find(|s| s.tag == "-Q1").map(|s| (i, s.id)));
    let (at, id) = symbol.expect("the demo has -Q1");
    app.numbering_ui.devices.start = 50;
    let plan = |app: &mut App| {
        let selected = app.selected_devices();
        DevicePlan::new(&app.session.prj, &mut app.numbering_ui, app.session.page, &selected)
    };
    let all = plan(&mut app).rows.len();
    app.numbering_ui.scope = DeviceScope::Page;
    assert!(plan(&mut app).rows.len() < all && app.numbering_ui.devices.pages == [page]);
    app.numbering_ui.scope = DeviceScope::Selected;
    assert!(plan(&mut app).refused.is_some() && !plan(&mut app).is_ready(), "nothing is selected");
    app.session.page = at;
    app.editor.selection = [id].into();
    let one = plan(&mut app);
    assert_eq!((one.rows.len(), one.rows[0].old.as_str(), one.is_ready()), (1, "-Q1", true));
    let opts = app.numbering_ui.devices.clone();
    assert_eq!(one_step(&mut app.session, "renumber_devices", |s| number_devices(s, &app.plugins, &opts)), Ok(1));
    assert!(app.session.prj.all_tags().contains(&"-Q50".to_string()));
    app.numbering_ui.scope = DeviceScope::Structure;
    for (text, refused) in [("", true), ("A1", true), ("=NONE", false)] {
        app.numbering_ui.structure = text.into();
        let plan = plan(&mut app);
        assert_eq!((plan.refused.is_some(), plan.is_ready()), (refused, false), "{text}");
    }
}

/// #2748: a tag typed in the preview is given by the command; one that is taken or is none is marked and holds it back.
#[test]
fn a_tag_corrected_in_the_preview_is_checked_and_given() {
    let (ctx, mut app) = opened_demo();
    app.numbering_ui.show_devices = true;
    app.numbering_ui.devices.start = 50;
    let plan = |app: &mut App| DevicePlan::new(&app.session.prj, &mut app.numbering_ui, 0, &Default::default());
    let first = plan(&mut app).rows;
    let (a, b) = (first[0].old.clone(), first[1].new.clone());
    for wrong in [b.as_str(), "", "K7"] {
        app.numbering_ui.devices.tags = [(a.clone(), wrong.to_string())].into();
        let now = plan(&mut app);
        assert!(!now.is_ready() && now.problems > 0 && now.rows[0].problem.is_some(), "{wrong}");
        let opts = app.numbering_ui.devices.clone();
        refused(&mut app.session, |s| number_devices(s, &app.plugins, &opts));
        ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), ..Default::default() }, |ui| {
            app.numbering_windows(&ui.ctx().clone());
        })
        .drop_without_applying_deltas();
        assert_eq!(app.numbering_ui.devices.tags[&a], wrong, "drawing keeps what is typed");
    }
    // One typed for a device the scope no longer has is left out.
    app.numbering_ui.devices.tags = [(a.clone(), " -K777 ".to_string()), ("-NONE1".to_string(), "-K778".to_string())].into();
    assert!(plan(&mut app).is_ready());
    let opts = app.numbering_ui.devices.clone();
    one_step(&mut app.session, "renumber_devices", |s| number_devices(s, &app.plugins, &opts)).unwrap();
    let tags = app.session.prj.all_tags();
    assert!(tags.contains(&"-K777".to_string()) && !tags.contains(&"-K778".to_string()) && !tags.contains(&a));
}

/// F25.8: the device numbering takes the devices without a tag when the project places symbols so.
#[test]
fn the_numbering_opens_with_the_devices_without_a_tag() {
    let (_, mut app) = opened_demo();
    app.open_device_numbering();
    assert!(!app.numbering_ui.devices.untagged);
    let after = openecraft_core::allocation::DeviceTags { insertion: Insertion::Empty, ..app.session.prj.device_tags.clone() };
    open_device_tags(&mut app.session, after).unwrap();
    app.open_device_numbering();
    assert!(app.numbering_ui.devices.untagged);
}
