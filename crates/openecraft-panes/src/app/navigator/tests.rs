use super::*;

fn pages(n: usize) -> Project {
    let mut prj = Project::new_default();
    for k in 2..=n {
        prj.pages.push(Page::new(0, &k.to_string(), "", PageKind::Schematic));
    }
    prj
}

#[test]
fn ctrl_and_shift_mark_pages_and_a_plain_click_forgets_them() {
    let prj = pages(5);
    let stamp = PageMarks::stamp(0u32, &prj);
    let rows = [0, 1, 2, 3, 4];
    let mut m = PageMarks::default();
    assert_eq!(m.chosen(2, 5, stamp), vec![2]);
    m.click(4, 2, stamp, &rows, true, false);
    assert_eq!(m.chosen(2, 5, stamp), vec![2, 4]);
    assert!(m.is_marked(4) && !m.is_marked(3));
    m.click(2, 2, stamp, &rows, true, false);
    assert_eq!(m.chosen(2, 5, stamp), vec![4]);
    m.click(0, 3, stamp, &rows, false, true);
    assert_eq!(m.chosen(3, 5, stamp), vec![0, 1, 2, 3]);
    m.click(1, 3, stamp, &rows, false, false);
    assert_eq!(m.chosen(1, 5, stamp), vec![1]);
    assert!(m.chosen(7, 5, stamp).is_empty());
}

#[test]
fn shift_marks_the_rows_shown_between_the_clicked_ones() {
    let prj = pages(6);
    let stamp = PageMarks::stamp(0u32, &prj);
    let mut m = PageMarks::default();
    // A tree or a work area shows the rows in another order and leaves pages out.
    let rows = [5, 1, 3, 0];
    m.click(3, 5, stamp, &rows, false, true);
    assert_eq!(m.chosen(5, 6, stamp), vec![1, 3, 5]);
    // The current page not shown: only the page clicked.
    m.click(0, 2, stamp, &rows, false, true);
    assert_eq!(m.chosen(2, 6, stamp), vec![0]);
}

#[test]
fn marks_are_forgotten_when_the_pages_move_or_the_project_changes() {
    let mut prj = pages(4);
    let stamp = PageMarks::stamp(0u32, &prj);
    let mut m = PageMarks::default();
    m.click(3, 1, stamp, &[0, 1, 2, 3], true, false);
    assert_eq!(m.chosen(1, 4, stamp), vec![1, 3]);
    // Another project window, or another file in it.
    assert_eq!(m.chosen(1, 4, PageMarks::stamp(1u32, &prj)), vec![1]);
    assert_ne!(PageMarks::stamp((0u32, Some("a.oec")), &prj), PageMarks::stamp((0u32, Some("b.oec")), &prj));
    // Pages sorted, moved, renamed, added or taken away (also by undo and redo).
    prj.pages.swap(1, 3);
    let moved = PageMarks::stamp(0u32, &prj);
    assert_ne!(moved, stamp);
    assert_eq!(m.chosen(1, 4, moved), vec![1]);
    m.follow(moved);
    assert!(!m.is_marked(3));
    prj.pages.swap(1, 3);
    assert_eq!(m.chosen(1, 4, PageMarks::stamp(0u32, &prj)), vec![1], "forgotten, not back after an undo");
}

fn view(name: &str) -> openecraft_core::forms::ViewDef {
    openecraft_view::shipped().into_iter().find(|v| v.name == name).unwrap()
}

fn env() -> PagesEnv<'static> {
    PagesEnv { area: None, filter: None, scroll: false, limits: Default::default(), view_only: false, copy_targets: Vec::new(), can_paste: false, hide_switched_off: false, stamp: 1 }
}

#[test]
fn a_click_asks_for_the_page_and_ctrl_marks_it_in_the_pane() {
    let pages = (1..=4).map(|n| Page::new(n, &n.to_string(), &format!("Sheet {n}"), PageKind::Schematic)).collect::<Vec<_>>().into();
    let (ctx, plugins, mut session) = (egui::Context::default(), Plugins::new(Vec::<String>::new()), Session::new(Project { pages, ..Default::default() }, None));
    let (rev, mut marks, mut off) = (session.history.rev, PageMarks::default(), switched_off_ui::PageRows::default());
    marks.follow(1);
    let mut click = |marks: &mut PageMarks, modifiers| testkit::click(&ctx, "Sheet 3", modifiers, &mut |ui| pages_pane(&mut session, &plugins, view("pages"), marks, &mut off, &env(), ui).action);
    assert!(matches!(click(&mut marks, egui::Modifiers::COMMAND), PageAction::Mark(2, false)));
    assert!(marks.is_marked(2) && marks.is_marked(0) && !marks.is_marked(1), "the page shown is marked with the first");
    assert!(matches!(click(&mut marks, egui::Modifiers::NONE), PageAction::Goto(2)));
    assert!(!marks.is_marked(2), "a plain click forgets the marks");
    assert_eq!((session.page, session.history.rev), (0, rev), "the window turns the page");
}

#[test]
fn the_menu_of_a_group_of_the_page_tree_renames_its_identifier() {
    use openecraft_core::page_tree::Level;
    let sheet = |n: u64| {
        let mut page = Page::new(n, &n.to_string(), "", PageKind::Schematic);
        page.function = "F1".into();
        page
    };
    let pages = (1..=2).map(sheet).collect::<Vec<_>>().into();
    let (plugins, mut session) = (Plugins::new(Vec::<String>::new()), Session::new(Project { pages, ..Default::default() }, None));
    let (mut marks, mut off) = (PageMarks::default(), switched_off_ui::PageRows::default());
    let mut chosen = |view_only: bool| {
        let (ctx, env) = (egui::Context::default(), PagesEnv { view_only, ..env() });
        let mut draw = |ui: &mut egui::Ui| pages_pane(&mut session, &plugins, view("pages_by_structure"), &mut marks, &mut off, &env, ui).action;
        testkit::click_nth(&ctx, "=F1", 0, egui::PointerButton::Secondary, egui::Modifiers::NONE, &mut draw);
        testkit::click(&ctx, tr("Rename in the whole project"), egui::Modifiers::NONE, &mut draw)
    };
    assert!(matches!(chosen(true), PageAction::None), "a viewer renames nothing");
    assert!(matches!(chosen(false), PageAction::Rename(Level::Aspect(structure::Aspect::Function), id) if id == "F1"));
}

/// The menu of a page is about the pages marked with it, that of a group about its pages.
#[test]
fn the_menus_show_the_selected_pages_apart() {
    let page = |n: u64| {
        let mut page = Page::new(n, &n.to_string(), &format!("Sheet {n}"), PageKind::Schematic);
        page.section = u64::from(n > 2) * 90;
        page
    };
    let pages = (1..=4).map(page).collect::<Vec<_>>().into();
    let mut prj = Project { pages, ..Default::default() };
    prj.sections.push(openecraft_core::model::Section { id: 90, number: "7".into(), description: "Drives".into(), ..Default::default() });
    let (ctx, plugins, mut session) = (egui::Context::default(), Plugins::new(Vec::<String>::new()), Session::new(prj, None));
    let (mut marks, mut off) = (PageMarks::default(), switched_off_ui::PageRows::default());
    marks.follow(1);
    marks.click(3, 1, 1, &[0, 1, 2, 3], true, false);
    let mut choose = |row: &str, entry: &str| {
        let mut draw = |ui: &mut egui::Ui| pages_pane(&mut session, &plugins, view("pages"), &mut marks, &mut off, &env(), ui).action;
        testkit::click_nth(&ctx, row, 0, egui::PointerButton::Secondary, egui::Modifiers::NONE, &mut draw);
        testkit::click(&ctx, entry, egui::Modifiers::NONE, &mut draw)
    };
    assert!(matches!(choose("Sheet 2", "List only these pages"), PageAction::ListOnly(p) if p == [1, 3]));
    assert!(matches!(choose("Sheet 1", "Preview these pages"), PageAction::Preview(p) if p == [0]));
    assert!(matches!(choose("Drives", "List only these pages"), PageAction::ListOnly(p) if p == [2, 3]));
}

/// A `leaf` may go through all pages: the Pages pane reads it for the rows on screen only.
#[test]
fn the_titles_of_a_view_of_pages_are_read_for_the_rows_on_screen() {
    use openecraft_core::forms::{ReportRoot, ViewDef};
    let mut prj = openecraft_core::sample::bench_project(300, 1);
    let def = ViewDef { name: "my_pages".into(), root: ReportRoot::Page, leaf: "page.section_last_number".into(), ..Default::default() };
    prj.forms.view_defs = vec![def.clone()];
    let (ctx, plugins, mut session) = (egui::Context::default(), Plugins::new(Vec::<String>::new()), Session::new(prj, None));
    let (mut marks, mut off) = (PageMarks::default(), switched_off_ui::PageRows::default());
    let read = || TITLED.with(|n| n.get());
    for _ in 0..3 {
        let before = read();
        testkit::frame(&ctx, Vec::new(), &mut |ui| pages_pane(&mut session, &plugins, def.clone(), &mut marks, &mut off, &env(), ui).action);
        assert!((1..60).contains(&(read() - before)), "{} titles read", read() - before);
    }
}

/// Where a drop would not move the page to where the view shows it, nothing is dragged.
#[test]
fn pages_are_dragged_only_in_a_view_of_all_pages_by_section() {
    use openecraft_core::forms::{LevelKey, ReportSort, ViewDef, ViewLevel};
    let shipped = |name: &str| openecraft_view::shipped().into_iter().find(|v| v.name == name).unwrap();
    let drag = |def: &ViewDef| PageList::of(def).drag;
    let pages = shipped("pages");
    assert!(drag(&pages) && !drag(&shipped("pages_by_structure")));
    assert!(!drag(&ViewDef { filter: "page.name = \"1\"".into(), ..pages.clone() }));
    assert!(!drag(&ViewDef { sorts: vec![ReportSort { format: "page.name".into(), descending: true }], ..pages.clone() }));
    assert!(!drag(&ViewDef { levels: vec![ViewLevel { by: LevelKey::Section }, ViewLevel { by: LevelKey::Format("page.type".into()) }], ..pages.clone() }));
    assert!(!drag(&ViewDef { levels: Vec::new(), ..pages }));
}
