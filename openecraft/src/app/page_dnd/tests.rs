use super::*;
// uses of the module
use openecraft_core::sections;

/// Cover page 1, section 1 with pages 1.1, 1.2, subsection 1.1 with page 1.1.1 and
/// section 2.
fn project() -> (Project, u64, u64, u64) {
    let mut prj = Project::default();
    let a = sections::add(&mut prj, 0, "Supply");
    let b = sections::add(&mut prj, a, "Main feed");
    let c = sections::add(&mut prj, 0, "Controls");
    for s in [a, a, b] {
        openecraft_core::ops::add_page_in(&mut prj, PageKind::Schematic, s);
    }
    (prj, a, b, c)
}

fn probe(dragged: Dragged, prj: &Project, y: f32) -> Probe {
    let blocked = match dragged {
        Dragged::Section(id) => sections::subtree(prj, id),
        Dragged::Page(_) => Vec::new(),
    };
    Probe { enabled: true, dragged: Some(dragged), pointer: Some(egui::pos2(10.0, y)), blocked, ..Probe::off() }
}

fn row(top: f32) -> egui::Rect {
    egui::Rect::from_min_max(egui::pos2(0.0, top), egui::pos2(100.0, top + 20.0))
}

#[test]
fn a_group_of_the_page_tree_stands_for_the_identifier_of_its_level() {
    use openecraft_core::page_tree::Level;
    use openecraft_core::structure::{page_aspect, Aspect};
    let mut prj = Project::default();
    prj.pages[0].function = "F1".into();
    let of = |prj: &Project, designation: &str| group_identifier(prj, 0, designation);
    let function = Some((Level::Aspect(Aspect::Function), "F1".to_string()));
    assert_eq!(of(&prj, "=F1"), function, "a whole designation of one identifier");
    prj.pages[0].designation.insert("document".into(), "EFS".into());
    assert_eq!(of(&prj, "=F1&EFS"), None, "a whole designation of two");
    prj.structures.page_tree = vec!["function".into(), "document".into()];
    assert_eq!(of(&prj, "=F1"), function);
    assert_eq!(of(&prj, "=F1&EFS"), Some((Level::Page(page_aspect("document").unwrap()), "EFS".to_string())));
    assert_eq!(of(&prj, ""), None, "the pages without structure");
}

#[test]
fn rows_are_split_into_zones() {
    assert_eq!(zone(0.0, 20.0, 4.0, false), Zone::Above);
    assert_eq!(zone(0.0, 20.0, 12.0, false), Zone::Below);
    assert_eq!(zone(0.0, 20.0, 4.0, true), Zone::Above);
    assert_eq!(zone(0.0, 20.0, 10.0, true), Zone::Into);
    assert_eq!(zone(0.0, 20.0, 18.0, true), Zone::Below);
}

#[test]
fn a_page_drops_between_pages_and_onto_sections() {
    let (prj, a, _, c) = project();
    assert_eq!(prj.pages.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["1", "1.1", "1.2", "1.1.1"]);
    // The lower half of page 1.1 is before page 1.2.
    let mut p = probe(Dragged::Page(0), &prj, 35.0);
    p.page(&prj, row(20.0), 1);
    assert_eq!(p.target, Some((DropAt::Page { section: a, before: Some(2) }, Mark::Line { y: 40.0, left: 0.0 })));
    // The lower half of page 1.2, the last of its section: after the section's pages.
    let mut p = probe(Dragged::Page(0), &prj, 55.0);
    p.page(&prj, row(40.0), 2);
    assert_eq!(p.target.map(|t| t.0), Some(DropAt::Page { section: a, before: None }));
    // A section header takes the page whole.
    let mut p = probe(Dragged::Page(0), &prj, 62.0);
    p.section_at(&prj, row(60.0), 80.0, c);
    assert_eq!(p.target, Some((DropAt::Page { section: c, before: None }, Mark::Into(row(60.0)))));
    assert_eq!(p.over_section, Some((c, egui::Id::NULL)));
    // Below the rows: the end of the top level.
    let mut p = probe(Dragged::Page(1), &prj, 120.0);
    p.page(&prj, row(0.0), 0);
    p.below(None);
    assert_eq!(p.target, Some((DropAt::Page { section: 0, before: None }, Mark::Line { y: 20.0, left: 0.0 })));
}

#[test]
fn a_section_drops_beside_or_into_a_section_but_not_into_itself() {
    let (prj, a, b, c) = project();
    let mut p = probe(Dragged::Section(c), &prj, 2.0);
    p.section_at(&prj, row(0.0), 80.0, a);
    assert_eq!(p.target, Some((DropAt::Section { parent: 0, before: Some(a) }, Mark::Line { y: 0.0, left: 0.0 })));
    let mut p = probe(Dragged::Section(c), &prj, 10.0);
    p.section_at(&prj, row(0.0), 80.0, a);
    assert_eq!(p.target.map(|t| t.0), Some(DropAt::Section { parent: a, before: None }));
    // Below an open section: after its whole block.
    let mut p = probe(Dragged::Section(b), &prj, 18.0);
    p.section_at(&prj, row(0.0), 80.0, a);
    assert_eq!(p.target, Some((DropAt::Section { parent: 0, before: Some(c) }, Mark::Line { y: 80.0, left: 0.0 })));
    // Section 1 cannot go into itself or into its subsection.
    for (id, y) in [(a, 10.0), (b, 10.0), (b, 2.0)] {
        let mut p = probe(Dragged::Section(a), &prj, y);
        p.section_at(&prj, row(0.0), 20.0, id);
        assert!(p.refused && p.target.is_none());
        p.below(None);
        assert!(p.target.is_none());
    }
}

#[test]
fn drops_that_change_nothing_are_recognised() {
    let (prj, a, b, c) = project();
    assert!(unchanged(&prj, Dragged::Page(1), DropAt::Page { section: a, before: Some(1) }));
    assert!(unchanged(&prj, Dragged::Page(1), DropAt::Page { section: a, before: Some(2) }));
    assert!(!unchanged(&prj, Dragged::Page(1), DropAt::Page { section: a, before: None }));
    assert!(unchanged(&prj, Dragged::Page(2), DropAt::Page { section: a, before: None }));
    assert!(!unchanged(&prj, Dragged::Page(2), DropAt::Page { section: b, before: None }));
    assert!(unchanged(&prj, Dragged::Section(a), DropAt::Section { parent: 0, before: Some(c) }));
    assert!(unchanged(&prj, Dragged::Section(c), DropAt::Section { parent: 0, before: None }));
    assert!(!unchanged(&prj, Dragged::Section(c), DropAt::Section { parent: 0, before: Some(a) }));
    assert!(unchanged(&prj, Dragged::Section(b), DropAt::Section { parent: a, before: None }));
}

// Pages dropped onto the page tree (#2706).

/// Pages 1 and 2 without a structure, page 1 of =A+EP and page 1 of =A.
fn tree_project() -> Project {
    let mut prj = Project::default();
    prj.structures.page_numbers = openecraft_core::structure::PageNumbers::PerDesignation;
    prj.structures.page_tree = vec!["function".into(), "location".into()];
    let page = |id, name: &str, function: &str, location: &str| {
        let mut pg = Page::new(id, name, "", PageKind::Schematic);
        (pg.function, pg.location) = (function.into(), location.into());
        pg
    };
    prj.pages = vec![page(11, "1", "", ""), page(12, "2", "", ""), page(13, "1", "A", "EP"), page(14, "1", "A", "")].into();
    prj
}

/// Where page 0 goes when it is dropped onto the header of the group `designation` with the page `like`.
fn onto(prj: &Project, like: usize, designation: &str) -> openecraft_panes::app::page_move_ui::Target {
    let mut p = Probe { by_tree: true, ..probe(Dragged::Page(0), prj, 5.0) };
    p.group(prj, row(0.0), like, designation);
    let Some((DropAt::Group { like, aspects }, Mark::Into(_))) = p.target else { panic!("{:?}", p.target) };
    group_target(prj, like, aspects)
}

#[test]
fn a_group_of_the_page_tree_gives_the_identifiers_down_to_it() {
    use openecraft_core::structure::Aspect::{Function, Location};
    let mut prj = tree_project();
    assert_eq!(onto(&prj, 2, "=A"), [(Function, "A".to_string())], "the location of the page stays");
    assert_eq!(onto(&prj, 2, "=A+EP"), [(Function, "A".to_string()), (Location, "EP".to_string())]);
    assert_eq!(onto(&prj, 0, ""), [(Function, String::new()), (Location, String::new())], "(no structure)");
    // Grouped by the whole designation.
    prj.structures.page_tree.clear();
    let all = onto(&prj, 2, "=A+EP");
    assert_eq!(all.len(), openecraft_core::structure::Aspect::ALL.len());
    assert!(all.contains(&(Location, "EP".to_string())));
}

#[test]
fn the_page_tree_takes_pages_onto_its_groups_only_and_the_list_by_section_as_before() {
    let prj = tree_project();
    let mut p = Probe { by_tree: true, ..probe(Dragged::Page(0), &prj, 5.0) };
    p.page(&prj, row(0.0), 1);
    p.section_at(&prj, row(0.0), 20.0, 1);
    assert_eq!((p.target, p.over_section), (None, None));
    let mut p = probe(Dragged::Page(0), &prj, 5.0);
    p.group(&prj, row(0.0), 2, "=A");
    assert_eq!(p.target, None);
}

#[test]
fn marked_pages_are_moved_together_in_one_step_after_the_window_asked() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(tree_project(), None);
    app.session.commit(true);
    let stamp = app.page_stamp();
    app.page_marks.click(1, 0, stamp, &[0, 1, 2, 3], true, false);
    let drop = DropAt::Group { like: 2, aspects: openecraft_core::structure::Aspect::ALL.map(|a| matches!(a, openecraft_core::structure::Aspect::Function | openecraft_core::structure::Aspect::Location)) };
    assert_eq!(app.describe_drop(Dragged::Page(1), Some(drop)), Ok(Some("Moves to =A+EP".into())));
    assert_eq!(app.describe_drop(Dragged::Page(2), Some(drop)), Ok(None), "it is there");
    let to = group_target(&app.session.prj, 2, openecraft_core::structure::Aspect::ALL.map(|_| true));
    let rev = app.session.history.rev;
    app.ask_page_move(&ctx, 1, &to);
    assert_eq!(app.session.history.rev, rev, "asked first");
    test_steps::click(&ctx, "Move", |ui| app.page_move_window(&ui.ctx().clone()));
    let names = |app: &App| app.session.prj.pages.iter().map(structure::page_full_name).collect::<Vec<_>>();
    assert_eq!(names(&app), ["=A+EP/3", "=A+EP/2", "=A+EP/1", "=A/1"]);
    assert!(app.page_move.is_none());
    assert_eq!(app.session.history.rev, rev + 1, "one step");
    app.session.undo();
    assert_eq!(names(&app), ["1", "2", "=A+EP/1", "=A/1"]);
    // A released page among them refuses all.
    app.session.prj.test_edit().pages[0].locked = true;
    assert_eq!(app.pages_with(1), [0, 1], "still marked");
    app.ask_page_move(&ctx, 1, &to);
    assert!(app.page_move.is_none());
}
