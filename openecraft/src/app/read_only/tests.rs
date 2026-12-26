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
