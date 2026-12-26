use super::*;
// uses of the module
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::model::Project;
use openecraft_core::panel::{floorplan, FloorPlan};
use openecraft_panes::app::floor_plan_ui::{plan_edit, FloorPlanUi, Pick};

/// The office building of the examples: a building with levels, a stair, a gable roof
/// with roof windows and a PV array, earth electrodes and lightning protection.
fn office() -> Session {
    let example = openecraft_core::sample::EXAMPLES.iter().find(|e| e.key == "office_building").expect("example");
    Session::new((example.build)(), None)
}

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

fn project(session: &Session) -> Project {
    Project::clone(&session.prj)
}

/// The building with a roof and its row.
fn house(session: &Session) -> At {
    let (row, b) = session.prj.layout.buildings.iter().enumerate().find(|(_, b)| !b.roofs.is_empty() && b.lightning.is_some()).expect("house");
    At::new(row, b.id)
}

fn roof(session: &Session) -> RoofAt {
    let building = house(session);
    RoofAt { building, roof: At::new(0, session.prj.layout.buildings[building.row].roofs[0].id) }
}

fn array(session: &Session) -> ArrayAt {
    let roof = roof(session);
    let a = &session.prj.layout.buildings[roof.building.row].roofs[0].solar[0];
    ArrayAt { roof: Some(roof), array: At::new(0, a.id) }
}

/// A frame of input in which the pointer moves (nothing clicked or typed): the pane and
/// the windows compare what they drew.
fn input() -> egui::RawInput {
    egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), events: vec![egui::Event::PointerMoved(egui::pos2(1190.0, 890.0))], ..Default::default() }
}

/// Draws the pane once, the pointer moving.
fn draw(session: &mut Session, plugins: &Plugins, st: &mut BuildingsUi) {
    let ctx = egui::Context::default();
    ctx.run_ui(input(), |ui| {
        buildings_pane(session, plugins, st, ui, None);
    })
    .drop_without_applying_deltas();
}

/// Draws every tab of the pane twice and checks that it wrote nothing.
fn draw_all(session: &mut Session, plugins: &Plugins) {
    let mut st = BuildingsUi { sel: house(session).row, ..Default::default() };
    let (before, rev) = (project(session), session.history.rev);
    for tab in Tab::ALL {
        st.tab = tab;
        for _ in 0..2 {
            draw(session, plugins, &mut st);
            assert!(!session.has_open_ops(), "no open edit in {tab:?}");
            assert_eq!(session.history.rev, rev, "no step in {tab:?}");
        }
        assert!(st.status.is_empty(), "{}", st.status);
    }
    session.commit(true);
    assert_eq!(session.history.rev, rev);
    assert!(project(session).layout.same(&before.layout));
}

/// Runs `f`, checks that it wrote one undo step that takes the project back exactly, and redoes it.
fn one_step<R>(session: &mut Session, f: impl FnOnce(&mut Session) -> R) -> R {
    let before = project(session);
    let rev = session.history.rev;
    let r = f(session);
    let after = project(session);
    assert_ne!(after, before, "the step changed the project");
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    session.undo();
    assert_eq!(project(session), before);
    session.redo();
    assert_eq!(project(session), after);
    r
}

fn step(session: &mut Session, plugins: &Plugins, step: Step) -> Done {
    let name = step.command();
    let done = one_step(session, |s| {
        let done = buildings_step(s, plugins, step).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(s.history.log().entries().last().map(|e| e.txn.command.to_string()), Some(name.to_string()), "the step is named");
        done
    });
    done
}

#[test]
fn drawing_every_tab_twice_writes_nothing() {
    let mut session = office();
    draw_all(&mut session, &plugins());
}

#[test]
fn each_click_is_one_undo_step() {
    let plugins = plugins();
    let mut s = office();
    let b = house(&s);
    let levels = s.prj.layout.buildings[b.row].levels.len();
    step(&mut s, &plugins, Step::AddLevel { building: b, basement: false });
    step(&mut s, &plugins, Step::AddLevel { building: b, basement: true });
    assert_eq!(s.prj.layout.buildings[b.row].levels.len(), levels + 2);
    let level = s.prj.layout.buildings[b.row].levels[0].id;
    step(&mut s, &plugins, Step::RemoveLevel(b, level));
    let lv = level_of(&s, b);
    let room = step(&mut s, &plugins, Step::AddRoom(lv)).added.unwrap();
    let row = s.prj.layout.enclosures.iter().position(|e| e.id == room).unwrap();
    step(&mut s, &plugins, Step::TakeOutRoom(At::new(row, room)));
    let lv = level_of(&s, b);
    step(&mut s, &plugins, Step::PutRoom(At::new(row, room), lv));
    let shaft = step(&mut s, &plugins, Step::AddShaft(b)).added.unwrap();
    let k = s.prj.layout.buildings[b.row].shafts.iter().position(|x| x.id == shaft).unwrap();
    step(&mut s, &plugins, Step::RemoveShaft(b, At::new(k, shaft)));
    step(&mut s, &plugins, Step::AddStair(b, panel::StairKind::Straight));
    let r = roof(&s);
    let window = step(&mut s, &plugins, Step::AddRoofWindow(r, None)).added.unwrap();
    let w = s.prj.layout.buildings[b.row].roofs[0].windows.iter().position(|x| x.id == window).unwrap();
    let r = roof(&s);
    step(&mut s, &plugins, Step::RemoveRoofWindow(r, At::new(w, window)));
    let a = array(&s);
    let string = step(&mut s, &plugins, Step::AddPvString(a)).added.unwrap();
    let k = s.prj.layout.buildings[b.row].roofs[0].solar[0].strings.iter().position(|x| x.id == string).unwrap();
    let a = array(&s);
    step(&mut s, &plugins, Step::RemovePvString(a, At::new(k, string)));
    let r = roof(&s);
    step(&mut s, &plugins, Step::AddPvArray(Some(r), Some([3000.0, 2000.0])));
    let a = array(&s);
    step(&mut s, &plugins, Step::RemovePvArray(a));
    step(&mut s, &plugins, Step::AddPvArray(None, None));
    step(&mut s, &plugins, Step::AddElectrode(b, panel::ElectrodeKind::Rod));
    let e = s.prj.layout.buildings[b.row].electrodes[0].id;
    step(&mut s, &plugins, Step::RemoveElectrode(b, At::new(0, e)));
    let rod = step(&mut s, &plugins, Step::AddAirRod(b)).added.unwrap();
    let k = s.prj.layout.buildings[b.row].lightning.as_ref().unwrap().rods.iter().position(|r| r.id == rod).unwrap();
    step(&mut s, &plugins, Step::RemoveAirRod(b, At::new(k, rod)));
    step(&mut s, &plugins, Step::Lightning(b, false));
    step(&mut s, &plugins, Step::Lightning(b, true));
    let reference = s.prj.layout.plot.reference.is_none();
    step(&mut s, &plugins, Step::Reference(reference));
    let lv = level_of(&s, b);
    let page = step(&mut s, &plugins, Step::InstallationPage(lv));
    assert!(s.prj.pages.iter().any(|p| Some(p.id) == page.added));
    step(&mut s, &plugins, Step::AddRoof(b, panel::RoofShape::Flat));
    let r = roof(&s);
    step(&mut s, &plugins, Step::RemoveRoof(r));
    let added = step(&mut s, &plugins, Step::AddBuilding).added.unwrap();
    let row = s.prj.layout.buildings.iter().position(|x| x.id == added).unwrap();
    step(&mut s, &plugins, Step::RemoveBuilding(At::new(row, added)));
}

/// The lowest level of building `b`.
fn level_of(session: &Session, b: At) -> u64 {
    session.prj.layout.buildings[b.row].levels[0].id
}

#[test]
fn an_entry_is_found_by_its_id_when_its_row_moved() {
    let plugins = plugins();
    let mut s = office();
    let b = house(&s);
    let first = step(&mut s, &plugins, Step::AddShaft(b)).added.unwrap();
    let second = step(&mut s, &plugins, Step::AddShaft(b)).added.unwrap();
    let k = s.prj.layout.buildings[b.row].shafts.iter().position(|x| x.id == first).unwrap();
    // The row of the second shaft with the id of the first: the first goes.
    step(&mut s, &plugins, Step::RemoveShaft(b, At::new(k + 1, first)));
    let shafts: Vec<u64> = s.prj.layout.buildings[b.row].shafts.iter().map(|x| x.id).collect();
    assert!(shafts.contains(&second) && !shafts.contains(&first));
}

#[test]
fn typing_and_dragging_are_one_step_when_the_gesture_ends() {
    let mut s = office();
    let b = house(&s);
    let (before, rev) = (project(&s), s.history.rev);
    for text in ["Of", "Office"] {
        let mut site = site_of(&s.prj.layout);
        site.buildings[b.row].description = text.into();
        open_site(&mut s, site, Vec::new()).unwrap();
    }
    let top = s.prj.layout.buildings[b.row].levels.last().unwrap().clone();
    for d in [100.0, 200.0] {
        let site = site_of(&s.prj.layout);
        open_site(&mut s, site, vec![Change::Level { building: b, id: top.id, elevation: None, height: Some(top.height + d) }]).unwrap();
    }
    assert!(s.has_open_ops());
    assert_eq!(s.history.rev, rev, "still open");
    s.commit(true);
    assert_eq!(s.history.rev, rev + 1, "one undo step");
    assert_eq!(s.prj.layout.buildings[b.row].description, "Office");
    assert_eq!(s.prj.layout.buildings[b.row].levels.iter().find(|l| l.id == top.id).unwrap().height, top.height + 200.0);
    s.undo();
    assert_eq!(project(&s), before);
}

#[test]
fn a_refused_step_changes_nothing_and_keeps_the_pane() {
    let mut plugins = plugins();
    let mut s = office();
    let b = house(&s);
    let mut st = BuildingsUi { sel: b.row, tab: Tab::Building, ..Default::default() };
    let (before, rev) = (project(&s), s.history.rev);
    // A value still being typed is committed by the click, which is then refused.
    let mut site = site_of(&s.prj.layout);
    site.buildings[b.row].description = "Typed".into();
    open_site(&mut s, site, Vec::new()).unwrap();
    let only = s.prj.layout.buildings[b.row].levels.iter().map(|l| l.id).max().unwrap() + 1000;
    run_step(&mut s, &plugins, &mut st, Step::RemoveLevel(b, only));
    assert!(!st.status.is_empty());
    assert_eq!((st.sel, st.tab), (b.row, Tab::Building));
    assert_eq!(s.history.rev, rev + 1, "the typing only");
    assert_eq!(s.prj.layout.buildings[b.row].description, "Typed");
    s.undo();
    assert_eq!(project(&s), before);
    // A change that the level refuses is no open edit.
    let top = s.prj.layout.buildings[b.row].levels[0].id;
    let site = site_of(&s.prj.layout);
    assert!(open_site(&mut s, site, vec![Change::Level { building: b, id: top, elevation: None, height: Some(10.0) }]).is_err());
    assert!(!s.has_open_ops());
    // With the buildings plugin switched off a new building is refused.
    plugins.set_enabled("buildings", false);
    let rev = s.history.rev;
    assert_eq!(buildings_step(&mut s, &plugins, Step::AddBuilding), Err(plugin_off().to_string()));
    let level = level_of(&s, b);
    let plan = Some(Box::new(FloorPlan::default()));
    for step in [Step::AddLevel { building: b, basement: false }, Step::RemoveRoof(roof(&s)), Step::AddElectrode(b, panel::ElectrodeKind::Rod), Step::FloorPlan { level, plan, command: "put_floor_plan" }] {
        assert_eq!(buildings_step(&mut s, &plugins, step), Err(plugin_off().to_string()));
    }
    run_step(&mut s, &plugins, &mut st, Step::AddBuilding);
    assert_eq!(st.status, plugin_off());
    assert_eq!(st.sel, b.row);
    assert_eq!(s.history.rev, rev);
    assert_eq!(project(&s), before);
}

#[test]
fn a_floor_plan_step_refused_keeps_the_pages_of_the_file() {
    let mut st = BuildingsUi::default();
    st.floor.pending = Some((7, "plan.pdf".into(), Vec::new()));
    st.floor.done("put_floor_plan", 7, Err("refused".into()));
    assert!(st.floor.pending.is_some());
    assert_eq!(st.floor.status, "refused");
    st.floor.done("put_floor_plan", 7, Ok("put".into()));
    assert!(st.floor.pending.is_none());
}

#[test]
fn a_floor_plan_put_under_another_level_keeps_the_pages_waiting() {
    let plugins = plugins();
    let mut s = office();
    let b = house(&s);
    let levels: Vec<u64> = s.prj.layout.buildings[b.row].levels.iter().map(|l| l.id).collect();
    let mut floor = FloorPlanUi { pending: Some((levels[0], "plan.pdf".into(), Vec::new())), ..Default::default() };
    let sheet = openecraft_scan::Sheet { img: openecraft_core::raster::Gray { w: 2, h: 2, px: vec![255; 4] }, paper: 0.1 };
    let rev = s.history.rev;
    floor.read(&mut s, &plugins, levels[1], "plan.png".into(), vec![sheet]);
    assert_eq!(s.history.rev, rev + 1);
    assert!(floorplan::plan_of(&s.prj.layout, levels[1]).is_some());
    assert_eq!(floor.pending.as_ref().map(|p| p.0), Some(levels[0]));
}

#[test]
fn set_scale_with_the_same_scale_ends_the_measuring() {
    let plugins = plugins();
    let mut s = office();
    let b = house(&s);
    let level = level_of(&s, b);
    let sheet = openecraft_scan::Sheet { img: openecraft_core::raster::Gray { w: 2, h: 2, px: vec![255; 4] }, paper: 0.1 };
    let mut st = BuildingsUi::default();
    st.floor.read(&mut s, &plugins, level, "plan.png".into(), vec![sheet]);
    let fp = floorplan::plan_of(&s.prj.layout, level).unwrap().clone();
    st.floor.pick = Pick::Calibrate;
    st.floor.points = vec![[0.0, 0.0], [1.0, 0.0]];
    let (mut steps, mut changes) = (Vec::new(), Vec::new());
    plan_edit(level, &fp, &fp, Some("calibrate_floor_plan"), &mut steps, &mut changes);
    assert_eq!((steps.len(), changes.len()), (1, 0));
    let rev = s.history.rev;
    for step in steps {
        run_step(&mut s, &plugins, &mut st, step);
    }
    assert_eq!(st.floor.pick, Pick::None);
    assert!(st.floor.points.is_empty());
    assert_eq!(s.history.rev, rev, "nothing changed");
    // Typing the same value is nothing at all.
    let (mut steps, mut changes) = (Vec::new(), Vec::new());
    plan_edit(level, &fp, &fp, None, &mut steps, &mut changes);
    assert!(steps.is_empty() && changes.is_empty());
}

#[test]
fn a_value_that_is_not_a_number_stays_editable() {
    let plugins = plugins();
    let mut prj = project(&office());
    let bi = prj.layout.buildings.iter().position(|b| !b.roofs.is_empty()).unwrap();
    prj.layout.buildings[bi].roofs[0].pitch = f32::NAN;
    prj.layout.buildings[bi].site.angle = f32::NAN;
    let mut s = Session::new(prj, None);
    draw_all(&mut s, &plugins);
    let b = house(&s);
    let rev = s.history.rev;
    let mut site = site_of(&s.prj.layout);
    site.buildings[b.row].description = "Office".into();
    open_site(&mut s, site, Vec::new()).unwrap();
    s.commit(true);
    assert_eq!(s.history.rev, rev + 1);
    assert_eq!(s.prj.layout.buildings[b.row].description, "Office");
    assert!(s.prj.layout.buildings[b.row].roofs[0].pitch.is_nan());
    let r = roof(&s);
    buildings_step(&mut s, &plugins, Step::AddRoofWindow(r, None)).unwrap();
    assert_eq!(s.history.rev, rev + 2);
    draw_all(&mut s, &plugins);
}

fn app(prj: Project) -> (egui::Context, App) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(prj, None);
    (ctx, app)
}

#[test]
fn the_properties_windows_shown_with_no_change_write_nothing() {
    use openecraft_core::panel::lightning::Owner;
    for nan in [false, true] {
        let mut prj = project(&office());
        let s = Session::new(prj.clone(), None);
        let r = roof(&s);
        let bi = r.building.row;
        if nan {
            prj.layout.buildings[bi].roofs[0].pitch = f32::NAN;
        }
        let (ctx, mut app) = app(prj);
        let b = &app.session.prj.layout.buildings[bi];
        let (array, electrode, rod) = (b.roofs[0].solar[0].id, b.electrodes[0].id, b.lightning.as_ref().unwrap().rods[0].id);
        let rev = app.session.history.rev;
        for pick in 0..5 {
            app.panel_ui.selected_array = (pick == 0).then_some(array);
            app.panel_ui.selected_roof = (pick == 1).then_some(crate::panel_ui::RoofTarget { building: bi, roof: r.roof.id, at: [0.0, 0.0] });
            app.panel_ui.selected_earthing = match pick {
                2 => Some((bi, Owner::Electrode(electrode))),
                3 => Some((bi, Owner::Lightning)),
                4 => Some((bi, Owner::AirRod(rod))),
                _ => None,
            };
            for _ in 0..2 {
                ctx.run_ui(input(), |ui| {
                    let ctx = ui.ctx().clone();
                    app.pv_properties(&ctx);
                    roof_properties(&mut app.session, &app.plugins, &mut app.panel_ui, ui);
                    app.earthing_properties(&ctx);
                })
                .drop_without_applying_deltas();
                assert!(!app.session.has_open_ops(), "window {pick}, nan {nan}");
            }
            let shown = [app.panel_ui.selected_array.is_some(), app.panel_ui.selected_roof.is_some(), app.panel_ui.selected_earthing.is_some()];
            assert!(shown.iter().any(|s| *s), "window {pick} stays open");
            assert!(app.panel_ui.status.is_empty(), "{}", app.panel_ui.status);
        }
        assert_eq!(app.session.history.rev, rev, "nan {nan}");
    }
}

#[test]
fn a_room_that_is_not_a_number_wide_leaves_the_buildings_editable() {
    let plugins = plugins();
    let mut prj = project(&office());
    prj.layout.enclosures[0].width = f32::NAN;
    let mut s = Session::new(prj, None);
    let b = house(&s);
    let rev = s.history.rev;
    buildings_step(&mut s, &plugins, Step::AddLevel { building: b, basement: false }).unwrap();
    let mut site = site_of(&s.prj.layout);
    site.buildings[b.row].description = "Office".into();
    open_site(&mut s, site, Vec::new()).unwrap();
    s.commit(true);
    assert_eq!(s.history.rev, rev + 2);
    assert_eq!(s.prj.layout.buildings[b.row].description, "Office");
    draw_all(&mut s, &plugins);
}

#[test]
fn new_building_of_the_navigator_runs_the_command_of_the_plugin() {
    for on in [true, false] {
        let (ctx, mut app) = app(project(&office()));
        app.plugins.set_enabled("buildings", on);
        let (before, rev) = (project(&app.session), app.session.history.rev);
        app.panel_ui.new_building = true;
        ctx.run_ui(input(), |ui| super::super::layout_panes::layout_spaces_pane(&mut app.session, &app.plugins, &mut app.view_copy, &mut app.panel_ui, &app.parts_db, ui)).drop_without_applying_deltas();
        assert!(!app.panel_ui.new_building);
        assert!(app.panel_ui.buildings_off != on);
        if on {
            assert_eq!(app.session.history.rev, rev + 1, "one undo step");
            assert_eq!(app.session.history.log().entries().last().map(|e| e.txn.command.to_string()), Some("add_building".to_string()));
            assert_eq!(app.session.prj.layout.buildings.len(), before.layout.buildings.len() + 1);
            app.session.undo();
            assert_eq!(project(&app.session), before);
        } else {
            assert_eq!(app.panel_ui.status, plugin_off());
            assert_eq!(app.session.history.rev, rev);
            assert_eq!(project(&app.session), before);
        }
    }
}
