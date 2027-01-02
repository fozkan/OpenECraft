use crate::app::{App, Cmd};
use crate::dock::LeftTab;
use openecraft_core::collab::{held, Access, Opened, ProjectRight, SectionRights, Session as ServerSession, Shared, Snapshot};
use openecraft_core::forms::{ReportRoot, ViewDef};
use openecraft_core::model::{Page, PageKind, Project, SymbolInst};
use openecraft_parts::access::Entry;

/// Page 1 in cabinet A1 with the coil of -K1 and a contact of -K9, page 2 in B1 with the coil of -K9 and a contact of
/// -K1; the section "Cabinet A" selects page 1.
fn plant() -> Project {
    let mut prj = Project::new_with_id();
    let symbol = |id: u64, sym: &str, tag: &str| SymbolInst { id, sym: sym.into(), tag: tag.into(), pos: openecraft_core::geom::p(id as f32 * 4.0, 60.0), ..Default::default() };
    prj.pages = vec![Page::new(1, "1", "", PageKind::Schematic), Page::new(2, "2", "", PageKind::Schematic)].into();
    prj.pages[0].location = "A1".into();
    prj.pages[1].location = "B1".into();
    prj.pages[0].symbols = vec![symbol(11, "coil", "-K1"), symbol(12, "no", "-K9")];
    prj.pages[1].symbols = vec![symbol(21, "coil", "-K9"), symbol(22, "no", "-K1")];
    prj.forms.view_defs.push(ViewDef { name: "Cabinet A".into(), root: ReportRoot::Page, filter: "page.location = \"A1\"".into(), working_section: true, ..Default::default() });
    prj.next_id = 100;
    prj.normalize();
    prj.sync_device_ids();
    prj
}

fn app(prj: Project) -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(prj, None);
    app.closed = false;
    app.page_tabs = vec![1, 2];
    (app, ctx)
}

/// The texts drawn of the page `page` with its tabs, and those of the page list.
fn drawn(app: &mut App, ctx: &egui::Context, page: usize) -> [Vec<String>; 2] {
    app.session.page = page;
    [false, true].map(|list| {
        let mut texts = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))), ..Default::default() };
            let out = ctx.run_ui(input, |ui| {
                let idx = std::mem::take(&mut app.session.index);
                if list { app.navigator(ui, &idx, LeftTab::Pages) } else { app.page_pane(ui, &idx) }
                app.session.index = idx;
            });
            texts = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect();
            out.drop_without_applying_deltas();
        }
        texts
    })
}

fn locks(texts: &[String]) -> usize {
    texts.iter().filter(|t| t.contains('🔒')).count()
}

/// Selects the item `id` on page `page` and tells what is kept of it.
fn select(app: &mut App, page: usize, id: u64) -> Option<(String, bool)> {
    app.session.page = page;
    app.editor.selection = [id].into();
    app.selection_outside()
}

/// The function text of a symbol as a step; whether it was accepted.
fn text(app: &mut App, page: usize, symbol: usize) -> bool {
    app.session.prj.test_edit().pages[page].symbols[symbol].function_text = "new".into();
    app.session.commit(true);
    app.session.prj.pages[page].symbols[symbol].function_text == "new"
}

#[test]
fn a_branch_shows_the_pages_outside_its_section_read_only() {
    let mut prj = plant();
    prj.subprojects.limit = Some(held::take(&prj, "sub", "Cabinet A").unwrap());
    let (mut app, ctx) = app(prj);
    let [page, list] = drawn(&mut app, &ctx, 1);
    assert!(app.editor.read_only && app.editor.read_only_reason.contains("Cabinet A"), "{}", app.editor.read_only_reason);
    assert!(page.iter().any(|t| t.contains("Cabinet A")), "the page says why: {page:?}");
    assert_eq!((locks(&page), locks(&list)), (1, 1), "its tab and its row: {page:?} {list:?}");
    assert!(!app.page_editable() && !app.cmd_enabled(Cmd::WireTool) && !app.cmd_enabled(Cmd::DeletePage));
    // Of the outside device nothing may change there, of the contact of the section's device its texts.
    assert!(select(&mut app, 1, 21).unwrap().1 && !app.cmd_enabled(Cmd::RenameDevice));
    assert!(!select(&mut app, 1, 22).unwrap().1 && app.cmd_enabled(Cmd::RenameDevice));
    assert!(app.function_held(&app.session.prj.pages[1].symbols[1]).is_none() && text(&mut app, 1, 1));
    assert!(app.function_held(&app.session.prj.pages[1].symbols[0]).is_some() && !text(&mut app, 1, 0));

    drawn(&mut app, &ctx, 0);
    // It is drawn on, but not deleted with the contact of the outside device.
    assert!(!app.editor.read_only && app.page_editable() && !app.cmd_enabled(Cmd::DeletePage));
    // A contact of the outside device on a page of the section: its device is named, its place and texts stay open.
    let (why, nothing) = select(&mut app, 0, 12).unwrap();
    assert!(why.contains("-K9") && !nothing);
    assert!(app.function_held(&app.session.prj.pages[0].symbols[1]).is_none() && text(&mut app, 0, 1));
    assert_eq!(select(&mut app, 0, 11), None);
}

#[test]
fn a_placement_outside_the_section_is_edited_in_its_function_inside() {
    let mut prj = plant();
    // Further placements outside: of the contact of -K9 on page 1, and of its coil on page 2.
    for (id, function) in [(23, 12), (24, 21)] {
        let shown = SymbolInst { id, function, pos: openecraft_core::geom::p(id as f32 * 4.0, 100.0), ..prj.pages[1].symbols[0].clone() };
        prj.pages[1].symbols.push(shown);
    }
    prj.subprojects.limit = Some(held::take(&prj, "sub", "Cabinet A").unwrap());
    let (mut app, _ctx) = app(prj);
    assert!(!select(&mut app, 1, 23).unwrap().1, "its text is that of the contact in the section");
    assert!(app.session.prj.function_place(&app.session.prj.pages[1].symbols[2]).is_some_and(|(page, f)| (page, f.id) == (0, 12)));
    assert!(text(&mut app, 0, 1), "which the branch may change");
    assert!(select(&mut app, 1, 24).unwrap().1);
}

#[test]
fn the_project_shows_a_held_section_read_only_until_it_is_released() {
    let mut prj = plant();
    let limit = held::take(&prj, "sub", "Cabinet A").unwrap();
    held::hold(&mut prj.subprojects, limit);
    let (mut app, ctx) = app(prj);
    let [page, list] = drawn(&mut app, &ctx, 0);
    assert!(app.editor.read_only && app.editor.read_only_reason.contains("Cabinet A (sub)"), "{}", app.editor.read_only_reason);
    assert_eq!((locks(&page), locks(&list)), (1, 1));
    // The other page is drawn on, but the texts of the held device on it stay, and it cannot be deleted with them.
    drawn(&mut app, &ctx, 1);
    assert!(!app.editor.read_only && app.page_editable() && !app.cmd_enabled(Cmd::DeletePage));
    assert!(app.function_held(&app.session.prj.pages[1].symbols[1]).is_some_and(|why| why.contains("sub")) && !text(&mut app, 1, 1));
    // The outside device keeps its texts on the held page too.
    assert!(!select(&mut app, 0, 12).unwrap().1 && text(&mut app, 0, 1));

    app.session.release_section("sub").unwrap();
    let [page, list] = drawn(&mut app, &ctx, 0);
    assert!(!app.editor.read_only && app.page_editable() && app.cmd_enabled(Cmd::DeletePage));
    assert_eq!((locks(&page), locks(&list), select(&mut app, 0, 11)), (0, 0, None));
    app.session.undo();
    assert!(!app.page_editable(), "the undo takes the release back");
}

#[test]
fn a_shared_project_shows_what_the_user_has_no_rights_to() {
    let prj = plant();
    let (mut app, ctx) = app(prj.clone());
    let rights = [ProjectRight::EditPages, ProjectRight::EditProject];
    let access = Access { entries: vec![Entry { scope: "plant/Cabinet A".into(), rights: rights.into(), deny: false }] };
    app.remote.rights = rights.into();
    app.remote.sections = SectionRights::of(&access, "plant");
    let opened = Opened { session: ServerSession { user: "anna".into(), session: "s1".into() }, first_id: 100, snapshot: Snapshot { project: prj, ..Default::default() }, ..Default::default() };
    app.remote.shared = Some(Shared::open("plant", opened).0);
    let [page, list] = drawn(&mut app, &ctx, 1);
    assert!(app.editor.read_only && app.editor.read_only_reason.contains("Cabinet A"), "{}", app.editor.read_only_reason);
    assert_eq!((locks(&page), locks(&list)), (1, 1));
    assert!(select(&mut app, 1, 21).unwrap().1 && !select(&mut app, 1, 22).unwrap().1);
    // The right on the pages alone renames a device that has no data yet, but selects no part for it.
    let access = Access { entries: vec![Entry { scope: "plant/Cabinet A".into(), rights: [ProjectRight::EditPages].into(), deny: false }] };
    app.remote.sections = SectionRights::of(&access, "plant");
    app.remote.rights = [ProjectRight::EditPages].into();
    // Opened again, which tells the new rights.
    app.remote.shared.as_mut().unwrap().session.session = "s2".into();
    select(&mut app, 0, 11);
    assert!(app.cmd_enabled(Cmd::RenameDevice) && !app.cmd_enabled(Cmd::PartSelection));
    select(&mut app, 0, 12);
    assert!(!app.cmd_enabled(Cmd::RenameDevice), "-K9 is not of the section");
    // A page made here is not judged before it is in the section: its location is still to be set.
    app.session.prj.test_edit().pages.push(Page::new(200, "3", "", PageKind::Schematic));
    app.session.commit(true);
    app.session.page = 2;
    assert!(app.page_editable());
    app.session.page = 0;
    assert!(app.page_editable());
    app.remote.shared = None;
    app.session.page = 1;
    assert!(app.page_editable(), "a local copy has no limit");
}

/// The texts drawn by `draw` in a few frames of a window.
fn texts(ctx: &egui::Context, mut draw: impl FnMut(&mut egui::Ui)) -> Vec<String> {
    let mut texts = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))), ..Default::default() };
        let out = ctx.run_ui(input, &mut draw);
        texts = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect();
        out.drop_without_applying_deltas();
    }
    texts
}

/// The locked lines of the Devices and the Cables pane.
fn locked_lines(app: &mut App, ctx: &egui::Context) -> [Vec<String>; 2] {
    app.session.analysis_now(&app.plugins);
    [(LeftTab::Devices, "-K9"), (LeftTab::Cables, "-W1")].map(|(tab, listed)| {
        // A pane drawn is brought up to date before the next frame.
        let all = texts(ctx, |ui| {
            app.devices_pane.update(&ui.ctx().clone(), &mut app.session, &app.plugins, &app.shell.pane_views, "");
            app.cables_pane.update(&mut app.session, &app.plugins, &app.shell.pane_views);
            let idx = std::mem::take(&mut app.session.index);
            app.navigator(ui, &idx, tab);
            app.session.index = idx;
        });
        assert!(all.iter().any(|t| t.contains(listed)), "{all:?}");
        all.into_iter().filter(|t| t.contains('🔒')).collect()
    })
}

/// The plant with the device -K5, which is placed nowhere, the cable -W1 and an enclosure with -K1 in it.
fn listed() -> Project {
    use openecraft_core::panel::{Enclosure, PanelItem};
    let mut prj = plant();
    prj.devices.entry("-K5".into()).or_default().description = "Spare".into();
    prj.cables.push(openecraft_core::model::Cable { tag: "-W1".into(), ..Default::default() });
    prj.layout.enclosures.push(Enclosure { id: 90, name: "E1".into(), items: vec![PanelItem { id: 91, tag: "-K1".into(), ..Default::default() }], ..Default::default() });
    prj.normalize();
    prj.sync_device_ids();
    prj
}

#[test]
fn the_lists_of_a_branch_mark_what_is_outside_its_section() {
    let mut prj = listed();
    prj.subprojects.limit = Some(held::take(&prj, "sub", "Cabinet A").unwrap());
    let (mut app, ctx) = app(prj);
    let [devices, cables] = locked_lines(&mut app, &ctx);
    assert!(devices.iter().any(|t| t.contains("-K9")), "{devices:?}");
    assert!(!devices.iter().any(|t| t.contains("-K1")), "{devices:?}");
    assert!(cables.iter().any(|t| t.contains("-W1")), "{cables:?}");
    // Parts and panel layout are data of the whole project; -K5 is placed nowhere, so it is in no section.
    let limits = app.sections();
    assert!(limits[0].device("-K5").is_some());
    assert!(limits[0].parts().is_some() && app.layout_outside().is_some());
    assert!(!app.cmd_enabled(Cmd::NewEnclosure) && !app.cmd_enabled(Cmd::LayoutRail));
    app.layout_frame();
    assert!(app.panel_ui.shut.as_ref().is_some_and(|why| why.contains("Cabinet A")));
}

/// Clicks the type of the cable -W1 in the Cables window and types into it, then clicks Delete in its row.
fn edit_cable_row(app: &mut App, ctx: &egui::Context) -> Vec<String> {
    let sections = app.sections();
    let mut frame = |events: Vec<egui::Event>| {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600., 900.))), events, ..Default::default() };
        let out = ctx.run_ui(input, |ui| _ = crate::app::cables_ui::cables_pane(&mut app.session, &app.parts_db, &sections, ui));
        let texts: Vec<(String, egui::Rect)> = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect())) } else { None }).collect();
        out.drop_without_applying_deltas();
        texts
    };
    (0..3).for_each(|_| _ = frame(Vec::new()));
    let texts = frame(Vec::new());
    let of = |text: &str| texts.iter().find(|t| t.0 == text).unwrap_or_else(|| panic!("{text}: {texts:?}")).1;
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    let kind = of("Old type").center();
    frame(vec![egui::Event::PointerMoved(kind), button(kind, true)]);
    frame(vec![button(kind, false)]);
    frame(vec![egui::Event::Text("X".into())]);
    // The button is the last cell of the row, right of the cores used.
    let used = of("0/0");
    for x in 0..12 {
        let at = egui::pos2(used.right() + 5. * x as f32, used.center().y);
        frame(vec![egui::Event::PointerMoved(at), button(at, true)]);
        frame(vec![button(at, false)]);
    }
    texts.into_iter().map(|t| t.0).collect()
}

#[test]
fn the_cables_window_offers_no_edit_of_a_cable_that_is_kept() {
    let mut prj = listed();
    prj.cables[0].cable_type = "Old type".into();
    let open = prj.clone();
    prj.subprojects.limit = Some(held::take(&prj, "sub", "Cabinet A").unwrap());
    let (mut kept, ctx) = app(prj);
    let texts = edit_cable_row(&mut kept, &ctx);
    assert!(texts.iter().any(|t| t == "🔒"), "{texts:?}");
    assert!(!kept.session.has_open_ops());
    assert_eq!(kept.session.prj.cables[0].cable_type, "Old type");
    // Without a section the same input edits the row and deletes it.
    let (mut free, ctx) = app(open);
    let texts = edit_cable_row(&mut free, &ctx);
    assert!(!texts.iter().any(|t| t == "🔒"), "{texts:?}");
    assert!(free.session.prj.cables.is_empty());
    free.session.undo();
    assert!(free.session.prj.cables[0].cable_type.contains('X'));
}

#[test]
fn the_lists_mark_a_held_section_until_it_is_released() {
    let mut prj = listed();
    let limit = held::take(&prj, "sub", "Cabinet A").unwrap();
    held::hold(&mut prj.subprojects, limit);
    let (mut app, ctx) = app(prj);
    let [devices, cables] = locked_lines(&mut app, &ctx);
    assert!(devices.iter().any(|t| t.contains("-K1")) && !devices.iter().any(|t| t.contains("-K9")), "{devices:?}");
    assert!(cables.is_empty(), "{cables:?}");
    // The judge accepts an edit of the item of the held device in the panel layout, so it is not blocked.
    assert!(app.layout_outside().is_none() && app.cmd_enabled(Cmd::NewEnclosure));
    app.session.prj.test_edit().layout.enclosures[0].items[0].x = 40.0;
    let rev = app.session.history.rev;
    app.session.commit(true);
    assert!(app.session.history.rev > rev && app.session.prj.layout.enclosures[0].items[0].x == 40.0);
    app.session.release_section("sub").unwrap();
    assert_eq!(locked_lines(&mut app, &ctx), [Vec::<String>::new(), Vec::new()]);
}

#[test]
fn a_project_without_sections_asks_no_judge() {
    let (mut app, ctx) = app(listed());
    assert!(app.sections().is_empty() && app.layout_outside().is_none());
    assert_eq!(locked_lines(&mut app, &ctx), [Vec::<String>::new(), Vec::new()]);
    assert!(app.pages_left_out(&app.sections()).is_empty());
}

#[test]
fn filling_many_rows_leaves_out_the_kept_ones() {
    use openecraft_core::tables::{self, TableKind, ViewUnits};
    let mut prj = listed();
    prj.subprojects.limit = Some(held::take(&prj, "sub", "Cabinet A").unwrap());
    let (mut app, ctx) = app(prj);
    app.session.analysis_now(&app.plugins);
    let rows = tables::rows_in(&app.session.prj, &app.session.analysis.netlist, &app.session.analysis.open, TableKind::Devices, &ViewUnits::new());
    let sections = app.sections();
    let fill = openecraft_panes::app::tables_ui::Step::Replace { rows: rows.clone(), column: 2, find: String::new(), replace: "Filled".into() };
    let told = openecraft_panes::app::tables_ui::kept_rows(&app.session.prj, &app.session.analysis.open, TableKind::Devices, &ViewUnits::new(), &fill, &sections).unwrap();
    // -K9 of the other cabinet and -K5, which is placed nowhere.
    assert!(rows.len() == 3 && told.starts_with("2 rows are read only") && told.contains("Cabinet A"), "{told}");
    // Filled from the pane: one step, with what stayed told.
    let mut st = openecraft_panes::app::tables_ui::TablesUi { column: 2, replace: "Filled".into(), ..Default::default() };
    let steps = app.session.history.undo_steps();
    let out = crate::app::test_steps::click(&ctx, "Fill", |ui| openecraft_panes::app::tables_ui::tables_pane(&mut app.session, &app.plugins, &mut st, &sections, ui));
    assert!(out.notices.contains(&told), "{:?}", out.notices);
    assert_eq!(app.session.history.undo_steps(), steps + 1);
    let description = |tag: &str| app.session.prj.devices.get(tag).map_or("", |d| d.description.as_str());
    assert_eq!((description("-K1"), description("-K9"), description("-K5")), ("Filled", "", "Spare"));
}

/// [`listed`] with the terminal strip `-X1` on both pages, a PLC card and a plug outside the section, and a potential.
fn engineered() -> Project {
    let mut prj = listed();
    let mut place = |page: usize, id: u64, sym: &str, tag: &str, label: &str, key: &str| {
        let pos = openecraft_core::geom::p((id % 10) as f32 * 20.0 + 20.0, 140.0 + (id / 10 % 10) as f32 * 20.0);
        prj.pages[page].symbols.push(SymbolInst { id, sym: sym.into(), tag: tag.into(), label: label.into(), sort_key: key.into(), pos, ..Default::default() });
    };
    let keys = openecraft_core::sort_key::spread(3);
    (0..3).for_each(|i| place(usize::from(i == 2), 111 + i as u64, "term", "-X1", &(i + 1).to_string(), &keys[i]));
    (0..2).for_each(|i| place(1, 121 + i as u64, "plug_f", "-XP1", &(i + 1).to_string(), &keys[i]));
    (0..2).for_each(|i| place(1, 131 + i as u64, "plc_in", "-A1", &format!("I0.{i}"), ""));
    prj.potentials.push(openecraft_core::potentials::PotentialDef { name: "L+".into(), ..Default::default() });
    prj.next_id = 1000;
    prj.normalize();
    prj.sync_device_ids();
    prj
}

/// How many locks the panes of terminal strips, plugs, PLC, PLC hardware, potentials and the navigator of the strips show.
fn pane_locks(app: &mut App, ctx: &egui::Context) -> [usize; 6] {
    use crate::app::{engineering, plc_ui, plugs_ui, potentials_ui};
    app.session.analysis_now(&app.plugins);
    let sections = app.sections();
    app.eng.card = "-A1".into();
    [
        locks(&texts(ctx, |ui| _ = engineering::strips_pane(&mut app.session, &app.plugins, &mut app.eng, true, &sections, ui))),
        locks(&texts(ctx, |ui| _ = plugs_ui::plugs_pane(&mut app.session, &app.plugins, &mut app.shell.pane_views, &mut app.plugs_ui, &sections, ui))),
        locks(&texts(ctx, |ui| _ = engineering::plc_overview_pane(&mut app.session, &app.plugins, &mut app.eng, &sections, ui))),
        locks(&texts(ctx, |ui| _ = plc_ui::plc_hw_pane(&mut app.session, &app.plugins, &mut app.plc_ui, &sections, ui))),
        locks(&texts(ctx, |ui| _ = potentials_ui::potentials_pane(&mut app.session, &sections, ui))),
        locks(&texts(ctx, |ui| {
            app.strips_pane.update(&mut app.session, &app.plugins, &app.shell.pane_views);
            let idx = std::mem::take(&mut app.session.index);
            app.navigator(ui, &idx, LeftTab::Strips);
            app.session.index = idx;
        })),
    ]
}

#[test]
fn the_engineering_panes_mark_what_is_kept() {
    let prj = engineered();
    let mut branch = prj.clone();
    branch.subprojects.limit = Some(held::take(&prj, "sub", "Cabinet A").unwrap());
    let (mut kept, ctx) = app(branch);
    // The terminal on page 2 and both pins; the card, the hardware and the potentials each on top of their pane.
    assert_eq!(pane_locks(&mut kept, &ctx)[..5], [1, 2, 1, 1, 1]);
    let (mut free, ctx) = app(prj);
    assert_eq!(pane_locks(&mut free, &ctx), [0; 6]);
}

#[test]
fn a_kept_strip_is_neither_sorted_nor_renumbered() {
    use crate::app::engineering::strips_pane;
    let prj = engineered();
    let mut branch = prj.clone();
    branch.subprojects.limit = Some(held::take(&prj, "sub", "Cabinet A").unwrap());
    for (prj, steps) in [(prj, 1), (branch, 0)] {
        let (mut app, ctx) = app(prj);
        app.session.analysis_now(&app.plugins);
        let sections = app.sections();
        let mut out = None;
        for button in ["Sort", "By designation"] {
            out = Some(crate::app::test_steps::click(&ctx, button, |ui| strips_pane(&mut app.session, &app.plugins, &mut app.eng, true, &sections, ui)));
        }
        assert_eq!(out.unwrap().steps.len(), steps);
    }
}

/// The definition of a plug with pins outside the section is shown, not changed: *Delete* does nothing there, and
/// the lines of its pins take no contact and give no pin to place.
#[test]
fn a_kept_plug_is_not_defined_or_deleted() {
    use crate::app::plugs_ui::plugs_pane;
    let mut prj = engineered();
    openecraft_core::plugs::define(&mut prj, "-XP1", Default::default()).unwrap();
    openecraft_core::plugs::add_pins(&mut prj, "-XP1", &["3".into()], None).unwrap();
    let part = "T.CONTACT".to_string();
    prj.parts.push(openecraft_core::parts::Part { number: part.clone(), ..Default::default() });
    openecraft_core::plugs::set_contacts(&mut prj, &Default::default(), "-XP1", &["3".into()], std::slice::from_ref(&part), None).unwrap();
    let mut branch = prj.clone();
    branch.subprojects.limit = Some(held::take(&prj, "sub", "Cabinet A").unwrap());
    for (prj, left) in [(prj, 0), (branch, 1)] {
        let (mut app, ctx) = app(prj);
        app.session.analysis_now(&app.plugins);
        let sections = app.sections();
        let mut draw = |events: Vec<egui::Event>, on: &str| {
            let mut pane = |ui: &mut egui::Ui| plugs_pane(&mut app.session, &app.plugins, &mut app.shell.pane_views, &mut app.plugs_ui, &sections, ui);
            let out = crate::app::test_steps::click(&ctx, on, &mut pane);
            let (input, mut typed) = (egui::RawInput { events, ..Default::default() }, None);
            ctx.run_ui(input, |ui| typed = Some(pane(ui))).drop_without_applying_deltas();
            (out, typed.unwrap())
        };
        assert_eq!(draw(Vec::new(), if left == 0 { "Not placed: female" } else { "🔒 Not placed: female" }).0.place.is_some(), left == 0);
        let enter = egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        // A number nobody knows is refused, so that the part stays either way.
        assert_eq!(draw(vec![egui::Event::Text("x".into()), enter], &part).1.error.is_some(), left == 0);
        assert_eq!(openecraft_core::plugs::contacts(&app.session.prj, "-XP1", "3"), [part.as_str()]);
        let out = crate::app::test_steps::click(&ctx, "Delete", |ui| plugs_pane(&mut app.session, &app.plugins, &mut app.shell.pane_views, &mut app.plugs_ui, &sections, ui));
        assert_eq!((out.error, openecraft_core::plugs::plug_tags(&app.session.prj).len()), (None, left));
    }
}

#[test]
fn a_file_read_into_a_table_leaves_out_the_kept_cells_after_asking() {
    use openecraft_core::tables::TableKind;
    let mut prj = listed();
    prj.subprojects.limit = Some(held::take(&prj, "sub", "Cabinet A").unwrap());
    let (mut app, ctx) = app(prj);
    let file = "Key;Description\n-K1;Pump\n-K9;Fan\n";
    let steps = app.session.history.undo_steps();
    let description = |app: &App, tag: &str| app.session.prj.devices.get(tag).map_or(String::new(), |d| d.description.clone());
    app.import_table(&ctx, TableKind::Devices, file.as_bytes());
    let told = app.import_kept.as_ref().map(|(_, _, told)| told.clone()).expect("a question");
    assert!(told.starts_with("1 cells are read only") && told.contains("Cabinet A"), "{told}");
    assert_eq!((app.session.history.undo_steps(), description(&app, "-K1")), (steps, String::new()));
    crate::app::test_steps::click(&ctx, "Import the other cells", |ui| app.import_kept_window(ui.ctx()));
    assert!(app.import_kept.is_none());
    assert_eq!((app.session.history.undo_steps(), description(&app, "-K1"), description(&app, "-K9")), (steps + 1, "Pump".into(), String::new()));
    // Nothing kept: no question.
    app.import_table(&ctx, TableKind::Devices, b"Key;Description\n-K1;Pump 2\n");
    assert!(app.import_kept.is_none());
    assert_eq!(description(&app, "-K1"), "Pump 2");
}

#[test]
fn the_answer_reads_the_file_into_the_project_it_was_asked_for() {
    use openecraft_core::tables::TableKind;
    let mut prj = listed();
    prj.subprojects.limit = Some(held::take(&prj, "sub", "Cabinet A").unwrap());
    let (mut app, ctx) = app(prj);
    let first = app.current;
    app.import_table(&ctx, TableKind::Devices, b"Key;Description\n-K1;Pump\n-K9;Fan\n");
    assert!(app.import_kept.is_some());
    app.open_project_window(listed(), None);
    let second = *app.projects.ids().last().unwrap();
    app.activate(second);
    crate::app::test_steps::click(&ctx, "Import the other cells", |ui| app.import_kept_window(ui.ctx()));
    assert!(app.import_kept.is_none() && app.current == second);
    let description = |app: &App| app.session.prj.devices.get("-K1").map_or(String::new(), |d| d.description.clone());
    assert_eq!(description(&app), "");
    app.activate(first);
    assert_eq!(description(&app), "Pump");
}

#[test]
fn copying_a_symbol_for_all_placements_leaves_out_the_held_pages() {
    let mut prj = plant();
    let limit = held::take(&prj, "sub", "Cabinet A").unwrap();
    held::hold(&mut prj.subprojects, limit);
    let (mut app, ctx) = app(prj);
    let out = openecraft_panes::app::symbol_editor::SymbolsOut { edit_builtin: Some(("coil".into(), "Mine".into())), ..Default::default() };
    app.symbols_asked(&ctx, out);
    let key = app.session.prj.symbols.last().expect("a copy").key.clone();
    let drawn = |page: usize| app.session.prj.pages[page].symbols[0].sym.clone();
    assert_eq!((drawn(0), drawn(1)), ("coil".to_string(), key));
}

#[test]
fn a_station_with_a_held_card_is_neither_removed_nor_silently_kept() {
    use crate::app::plc_ui::{plc_action, plc_hw_pane, Action, PlcOut};
    use openecraft_core::model::PlcCard;
    use openecraft_core::plc_hw::{Rack, Station};
    let mut prj = engineered();
    prj.plc.stations.push(Station { id: 500, name: "PLC1".into(), racks: vec![Rack { id: 501, number: "0".into(), ..Default::default() }], ..Default::default() });
    prj.plc_cards.insert("-A1".into(), PlcCard { station: 500, rack: 501, ..Default::default() });
    let open = prj.clone();
    prj.forms.view_defs.push(ViewDef { name: "Card".into(), root: ReportRoot::Device, filter: "device.tag = \"-A1\"".into(), working_section: true, ..Default::default() });
    let limit = held::take(&prj, "sub", "Card").unwrap();
    held::hold(&mut prj.subprojects, limit);
    for (prj, left) in [(prj, 1), (open, 0)] {
        let (mut app, ctx) = app(prj);
        app.session.analysis_now(&app.plugins);
        let sections = app.sections();
        assert!(sections.iter().all(|l| l.plc().is_none()), "the hardware itself is open");
        let shown = texts(&ctx, |ui| _ = plc_hw_pane(&mut app.session, &app.plugins, &mut app.plc_ui, &sections, ui));
        assert_eq!(shown.iter().filter(|t| *t == "🔒 -A1").count(), 2 * left, "in the rack table and in the modules");
        let out = crate::app::test_steps::click(&ctx, "Remove station", |ui| plc_hw_pane(&mut app.session, &app.plugins, &mut app.plc_ui, &sections, ui));
        assert_eq!((app.session.prj.plc.stations.len(), out.told.len()), (left, 0));
        if left == 1 {
            // Asked for all the same, the refusal is told.
            for action in [Action::RemoveStation("PLC1".into()), Action::RemoveRack("PLC1".into(), "0".into())] {
                let mut out = PlcOut::default();
                plc_action(&mut app.session, &app.plugins, &mut app.plc_ui, action, &mut out);
                assert!(matches!(&out.told[..], [Err(why)] if why.contains("Card (sub)")), "{:?}", out.told);
            }
            assert_eq!(app.session.prj.plc.stations[0].racks.len(), 1);
        }
    }
}
