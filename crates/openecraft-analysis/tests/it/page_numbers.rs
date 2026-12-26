//! The page numbers the program gives are marked as given automatically (roadmap 2.31), in every place that gives one.

use openecraft_core::allocation::PAGE;
use openecraft_core::model::*;
use openecraft_core::ops;
use openecraft_core::report_blocks::{generate, output_to_project, report_pages, ReportBlock};
use openecraft_core::sample::demo_project;
use openecraft_core::sections;

/// The pages marked since the project was made, as (id, name), in their order.
pub fn marked(prj: &Project) -> Vec<(u64, String)> {
    prj.numbering.given.iter().filter(|g| g.group == PAGE).map(|g| (g.scope.parse().unwrap(), g.value.clone())).collect()
}

/// The pages `pages` as [`marked`] gives them.
pub fn named(prj: &Project, pages: &[usize]) -> Vec<(u64, String)> {
    pages.iter().map(|&i| (prj.pages[i].id, prj.pages[i].name.clone())).collect()
}

#[test]
fn new_pages_and_subpages_are_marked_with_the_name_they_end_with() {
    let mut prj = Project::default();
    let a = ops::add_page(&mut prj, PageKind::Schematic, 1);
    assert_eq!(marked(&prj), named(&prj, &[a]));
    let sub = ops::add_subpage(&mut prj, a);
    assert_eq!((marked(&prj), prj.pages[sub].name.as_str()), (named(&prj, &[a, sub]), "2.1"));
    let s = sections::add(&mut prj, 0, "Main");
    let inside = ops::add_page_in(&mut prj, PageKind::Schematic, s);
    let sub = prj.pages.iter().position(|p| p.name == "2.1").unwrap();
    assert_eq!((marked(&prj), prj.pages[inside].name.as_str()), (named(&prj, &[a, sub, inside]), "1.1"));
    assert!(prj.numbering.is_empty(), "pages have no counter");
}

#[test]
fn a_moved_page_is_marked_only_when_its_number_was_taken() {
    let mut prj = Project::default();
    let s = sections::add(&mut prj, 0, "Main");
    for name in ["2", "3"] {
        let at = ops::add_page(&mut prj, PageKind::Schematic, 0);
        prj.type_page_name(at, name.into());
    }
    let place = |prj: &Project, name: &str| prj.pages.iter().position(|p| p.name == name).unwrap();
    assert!(marked(&prj).is_empty());
    let from = place(&prj, "2");
    let moved = sections::move_page(&mut prj, from, s).unwrap();
    assert_eq!((prj.pages[moved].name.as_str(), marked(&prj)), ("1.2", vec![]), "it keeps its number");
    let at = place(&prj, "3");
    prj.type_page_name(at, "2".into());
    let moved = sections::move_page(&mut prj, at, s).unwrap();
    assert_eq!((prj.pages[moved].name.as_str(), marked(&prj)), ("1.3", named(&prj, &[moved])));
}

#[test]
fn a_page_that_takes_the_next_number_of_its_designation_is_marked() {
    use openecraft_core::structure::{set_page_aspect, PageNumbers, PAGE_ASPECTS};
    let document = PAGE_ASPECTS.iter().find(|k| k.key == "document").unwrap();
    let mut prj = Project::default();
    prj.structures.page_numbers = PageNumbers::PerDesignation;
    set_page_aspect(&mut prj, 0, document, "EFS");
    assert!(marked(&prj).is_empty(), "its number is free there");
    let at = ops::add_page(&mut prj, PageKind::Schematic, 1);
    prj.type_page_name(at, "1".into());
    set_page_aspect(&mut prj, at, document, "EFS");
    assert_eq!((prj.pages[at].name.as_str(), marked(&prj)), ("2", named(&prj, &[at])));
}

#[test]
fn the_pages_of_plans_macros_and_kept_option_content_are_marked() {
    use openecraft_core::panel::buildings::{add_building, add_room};
    let mut prj = demo_project();
    let bi = add_building(&mut prj, "+B1").unwrap();
    let ground = prj.layout.buildings[bi].levels[0].id;
    add_room(&mut prj, "+R1", Some(ground)).unwrap();
    let plans = openecraft_core::installation::add_plan_pages(&mut prj, None, None).unwrap();
    assert_eq!((plans.len(), marked(&prj)), (1, named(&prj, &plans)));

    let mut prj = demo_project();
    let m = openecraft_core::macros::from_page(&prj.pages[1], "m");
    let at = openecraft_core::macros::insert_page(&mut prj, 1, &m, &Default::default());
    assert_eq!(marked(&prj), named(&prj, &[at]));

    // A kept page comes back beside another state of itself: it gets a free name.
    use openecraft_core::model::options::{Item, Parked};
    use openecraft_core::options::{restore_lost, settle};
    let mut prj = demo_project();
    let mut other = prj.pages[1].clone();
    other.description = "Another state".into();
    prj.model_options.hold(vec![Parked { page: 0, index: 0, item: Item::Page(Box::new(other)), order: Vec::new() }]);
    settle(&mut prj);
    let first = prj.pages[0].id;
    assert_eq!(restore_lost(&mut prj, first, &[]), Ok(1));
    assert_eq!(marked(&prj), named(&prj, &[1]));
}

#[test]
fn report_pages_are_marked_when_they_are_new_and_not_when_they_keep_their_name() {
    let mut src = demo_project();
    src.info.name = "Conveyor".into();
    src.report_blocks.push(ReportBlock { name: "Terminals".into(), kind: ReportKind::TerminalDiagram.into(), ..Default::default() });
    let an = openecraft_analysis::checked_analysis(&src);
    generate(&mut src, &an, 0).unwrap();
    let pages = report_pages(&src, Some("Terminals"));
    assert!(!pages.is_empty());
    assert_eq!(marked(&src), named(&src, &pages));
    // Generated again they stay as they are.
    src.numbering.given.clear();
    generate(&mut src, &an, 0).unwrap();
    assert!(marked(&src).is_empty());

    let an = openecraft_analysis::checked_analysis(&src);
    let mut target = Project::default();
    target.info.name = "Plant".into();
    output_to_project(&src, &an, &pages, &mut target).unwrap();
    let new: Vec<usize> = (1..target.pages.len()).collect();
    assert_eq!(marked(&target), named(&target, &new));
    target.numbering.given.clear();
    output_to_project(&src, &an, &pages, &mut target).unwrap();
    assert!(marked(&target).is_empty(), "output again under the names they had");
}
