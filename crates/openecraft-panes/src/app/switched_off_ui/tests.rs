use super::*;
use openecraft_core::options;

/// Pages 1 to 5, the third and the fourth switched off.
fn project() -> Project {
    let mut prj = Project::new_default();
    prj.pages = (1..=5).map(|i| Page::new(i, &i.to_string(), "", PageKind::Schematic)).collect();
    prj.fix_next_id();
    options::define(&mut prj, "Heating", "", "").unwrap();
    options::assign(&mut prj, "Heating", &[3, 4]).unwrap();
    options::set_active(&mut prj, "Heating", false).unwrap();
    prj
}

fn ids(rows: &[PageRow]) -> Vec<u64> {
    rows.iter().map(|r| r.id).collect()
}

#[test]
fn switched_off_pages_stand_at_their_place_in_the_list() {
    let mut prj = project();
    let mut rows = PageRows::default();
    rows.follow(&prj, 1, false);
    assert_eq!(ids(rows.after(1)), [3, 4], "between 2 and 5");
    assert!(rows.before(2).is_empty() && rows.after(2).is_empty());
    // The first pages of the project: before the one that is left.
    options::assign(&mut prj, "Heating", &[1, 2]).unwrap();
    rows.follow(&prj, 1, false);
    assert_eq!(ids(rows.after(1)), [3, 4], "the state it knows");
    rows.follow(&prj, 2, false);
    assert_eq!(ids(rows.before(0)), [1, 2, 3, 4]);
    options::set_active(&mut prj, "Heating", true).unwrap();
    rows.follow(&prj, 3, false);
    assert!(rows.before(0).is_empty() && prj.switched_off_places().is_empty());
}

#[test]
fn a_switched_off_page_stands_among_the_pages_of_its_section() {
    let mut prj = project();
    options::set_active(&mut prj, "Heating", true).unwrap();
    for (i, section) in [(0, 7), (2, 7), (3, 8), (4, 8)] {
        prj.pages[i].section = section;
    }
    options::set_active(&mut prj, "Heating", false).unwrap();
    let mut rows = PageRows::default();
    rows.follow(&prj, 1, false);
    assert_eq!((ids(rows.after(0)), ids(rows.before(2))), (vec![3], vec![4]));
}

#[test]
fn the_view_of_a_switched_off_page_holds_it_alone_and_goes_with_it() {
    let mut prj = project();
    let before = prj.clone();
    assert!(OffPage::open(&prj, 1, 1, &Editor::default()).is_none(), "a page in effect has its own place");
    let mut view = OffPage::open(&prj, 1, 3, &Editor::default()).unwrap();
    assert_eq!((view.page().id, view.prj.pages.len()), (3, 1));
    assert!(view.analysis.routes_pending, "the 3D routing is not searched for it");
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput::default(), |ui| view.ui(ui, true)).drop_without_applying_deltas();
    assert!(prj == before);
    options::set_active(&mut prj, "Heating", true).unwrap();
    assert!(view.follow(&prj, 2, false), "not while an edit is open");
    assert!(!view.follow(&prj, 2, true));
}
