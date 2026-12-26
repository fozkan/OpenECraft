use super::*;
use crate::commands::Cmd;
use openecraft_core::model::{PageKind, Project};
use openecraft_core::options;

/// The demo with a motor of the option *Heating* and the page after it, both switched off: the editor, the index of
/// the page of the motor, the ids of the motor and of the page.
fn app() -> (egui::Context, App, usize, u64, u64) {
    let mut prj = openecraft_core::sample::demo_project();
    let is_motor = |s: &openecraft_core::model::SymbolInst| s.sym.starts_with("motor");
    let (page, motor) = prj.pages.iter().enumerate().find_map(|(i, pg)| pg.symbols.iter().find(|s| is_motor(s)).map(|s| (i, s.id))).unwrap();
    let other = prj.pages[page + 1].id;
    options::define(&mut prj, "Heating", "", "").unwrap();
    options::assign(&mut prj, "Heating", &[motor, other]).unwrap();
    options::set_active(&mut prj, "Heating", false).unwrap();
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(prj, None);
    app.session.commit(true);
    app.session.page = page;
    (ctx, app, page, motor, other)
}

/// The texts painted with how opaque they are.
fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, u8)> {
    fn walk(s: &egui::Shape, out: &mut Vec<(String, u8)>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            egui::Shape::Text(t) => out.push((t.galley.text().to_string(), (f32::from(t.fallback_color.a()) * t.opacity_factor) as u8)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    shapes.iter().for_each(|s| walk(&s.shape, &mut out));
    out
}

/// A frame of the page pane with `events`: the texts painted.
fn page_frame(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) -> Vec<(String, u8)> {
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))), events, ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| {
        let idx = std::mem::take(&mut app.session.index);
        app.page_pane(ui, &idx);
        app.session.index = idx;
    });
    out.textures_delta.clear();
    texts(&out.shapes)
}

fn window_frame(app: &mut App, ctx: &egui::Context) -> Vec<String> {
    app.dialogs.begin(false, &[]);
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))), ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| app.switched_off_windows(ui.ctx()));
    out.textures_delta.clear();
    texts(&out.shapes).into_iter().map(|(t, _)| t).collect()
}

fn motor_tag(app: &App, motor: u64) -> String {
    let tag = app.session.prj.switched_off().find(|i| i.id() == motor).unwrap().symbols()[0].tag.clone();
    format!("-{}", tag.rsplit('-').next().unwrap())
}

/// The PDF of the page as the printer gets it: the drawing of the page without anything of the option.
fn printed(prj: &Project, page: usize) -> String {
    openecraft_pdf::pdf::document_pages(prj, &openecraft_core::analysis::Analysis::build(prj), &[page])
}

#[test]
fn a_motor_of_a_switched_off_option_is_faint_then_hidden_and_never_in_the_pdf() {
    let (ctx, mut app, page, motor, other) = app();
    let tag = motor_tag(&app, motor);
    page_frame(&mut app, &ctx, vec![]);
    let shown = page_frame(&mut app, &ctx, vec![]);
    let of = |list: &[(String, u8)]| list.iter().filter(|(t, _)| t.contains(&tag)).map(|(_, a)| *a).collect::<Vec<_>>();
    assert!(!of(&shown).is_empty() && of(&shown).iter().all(|a| *a < 128), "{tag} faint: {:?}", of(&shown));
    let pdf = printed(&app.session.prj, page);
    app.run(&ctx, Cmd::SwitchedOffOptions);
    assert!(of(&page_frame(&mut app, &ctx, vec![])).is_empty(), "hidden");
    assert!(printed(&app.session.prj, page) == pdf);
    // The project from which the motor was deleted prints the same.
    let mut without = Project::clone(&app.session.prj);
    options::set_active(&mut without, "Heating", true).unwrap();
    without.pages[page].symbols.retain(|s| s.id != motor);
    without.pages.retain(|p| p.id != other);
    let texts = |pdf: &str| pdf.lines().filter(|l| l.contains("Tj")).count();
    assert_eq!(texts(&printed(&without, page)), texts(&pdf));
}

#[test]
fn a_click_on_a_faint_motor_offers_its_option_and_selects_nothing() {
    let (ctx, mut app, page, motor, _) = app();
    page_frame(&mut app, &ctx, vec![]);
    let at = app.session.prj.switched_off().find(|i| i.id() == motor).unwrap().symbols()[0].pos;
    let at = app.editor.to_screen(at);
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let before = app.session.prj.clone();
    for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)]] {
        page_frame(&mut app, &ctx, events);
    }
    assert_eq!(app.switched_off_ui.offer.map(|(id, _)| id), Some(motor));
    assert!(app.editor.selection.is_empty() && app.session.prj == before);
    window_frame(&mut app, &ctx);
    let shown = window_frame(&mut app, &ctx);
    assert!(shown.iter().any(|t| t.contains("Heating")) && shown.iter().any(|t| t == tr("Switch the option on")), "{shown:?}");
    // Switched on by any way, the window goes.
    app.run_projects_step(&ctx, Step::SetActive("Heating".into(), true));
    assert!(app.session.prj.pages[page].symbols.iter().any(|s| s.id == motor));
    window_frame(&mut app, &ctx);
    assert!(app.switched_off_ui.offer.is_none());
}

#[test]
fn a_switched_off_page_opens_beside_the_page_worked_in() {
    let (ctx, mut app, page, _, other) = app();
    let (before, rev) = (app.session.prj.clone(), app.session.history.rev);
    app.open_switched_off_page(other);
    assert_eq!(app.switched_off_ui.page.as_ref().map(|v| v.id), Some(other));
    for _ in 0..2 {
        window_frame(&mut app, &ctx);
    }
    assert!(app.switched_off_ui.page.is_some());
    assert_eq!((app.session.page, app.session.history.rev), (page, rev), "commands go to the page worked in");
    assert!(app.session.prj == before && !app.session.has_open_ops());
    // A page in effect has its place in the list.
    app.open_switched_off_page(app.session.prj.pages[0].id);
    assert!(app.switched_off_ui.page.is_none());
}

#[test]
fn the_page_list_shows_switched_off_pages_until_they_are_hidden() {
    let (ctx, mut app, page, _, other) = app();
    let kind = app.session.prj.whole_pages().find(|p| p.id == other).unwrap().kind;
    assert_ne!(kind, PageKind::Cover);
    let prj = &app.session.prj;
    app.switched_off_ui.rows.follow(prj, prj.generation(), false);
    let row = app.switched_off_ui.rows.after(page).first().cloned().expect("after the page before it");
    assert_eq!(row.id, other);
    let list = |app: &App| {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            switched_off_rows(&app.session.prj, app.shell.hide_switched_off, app.switched_off_ui.rows.after(page), ui);
        });
        out.textures_delta.clear();
        texts(&out.shapes).len()
    };
    assert!(list(&app) > 0);
    app.shell.hide_switched_off = true;
    assert_eq!(list(&app), 0);
}
