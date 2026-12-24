use super::*;
use openecraft_core::geom::p;

/// Coils of -K1 and -K2 and a potential on page 1, a coil of -K3 and a coil_off on page 2, a coil on a released page 3
/// and one on a page 4 held by another user (its id is the second value).
fn project() -> (Project, u64) {
    let mut prj = Project::new_default();
    let mut pages = Vec::new();
    for (name, symbols) in [("1", &[("coil", "-K1"), ("coil", "-K2"), ("pot_24", "")][..]), ("2", &[("coil", "-K3"), ("coil_off", "-K4")]), ("3", &[("coil", "-K5")]), ("4", &[("coil", "-K6")])] {
        let mut page = Page::new(prj.new_id(), name, "", PageKind::Schematic);
        for (i, (sym, tag)) in symbols.iter().enumerate() {
            let label = if tag.is_empty() { "+24V" } else { "" };
            page.symbols.push(SymbolInst { id: prj.new_id(), sym: sym.to_string(), pos: p(60.0 + 60.0 * i as f32, 100.0), tag: tag.to_string(), label: label.into(), pins: vec!["A1".into(), "A2".into()], ..Default::default() });
        }
        pages.push(page);
    }
    pages[2].locked = true;
    let held = pages[3].id;
    prj.pages = pages.into();
    (prj, held)
}

fn syms(prj: &Project) -> Vec<Vec<&str>> {
    prj.pages.iter().map(|pg| pg.symbols.iter().map(|s| s.sym.as_str()).collect()).collect()
}

#[test]
fn the_pane_lists_the_placed_symbols_and_the_placements_of_the_chosen_one() {
    let (prj, held) = project();
    let held = BTreeSet::from([held]);
    let mut st = BulkReplace::default();
    st.update(&prj, 1, &held);
    let keys: Vec<&str> = st.types().iter().map(|t| t.key.as_str()).collect();
    assert!(keys.contains(&"coil") && keys.contains(&"coil_off") && keys.contains(&"pot_24"), "{keys:?}");
    let coil = st.types().into_iter().find(|t| t.key == "coil").unwrap().clone();
    assert_eq!((coil.found.total(), coil.found.placed.len(), coil.found.released, coil.found.held), (5, 3, 1, 1));
    assert!(st.rows().is_empty() && st.shown().is_empty(), "nothing chosen yet");
    st.query = "coil_o?".into();
    assert_eq!(st.types().iter().map(|t| t.key.as_str()).collect::<Vec<_>>(), ["coil_off"]);
    st.choose(Some("coil".into()));
    st.update(&prj, 1, &held);
    let tags: Vec<(&str, &str)> = st.rows().iter().map(|r| (r.page_name.as_str(), r.tag.as_str())).collect();
    assert_eq!(tags, [("1", "-K1"), ("1", "-K2"), ("2", "-K3")]);
    assert_eq!(st.rows()[0].label(), "-K1 A1/A2", "placements of one device told apart by their connection points");
    assert_eq!(st.checked().len(), 3, "all placements checked at first");
    let shown: Vec<&str> = st.shown().iter().map(|c| c.key.as_str()).collect();
    assert!(shown.contains(&"coil_on") && !shown.contains(&"coil") && !shown.contains(&"pot_24"), "{shown:?}");
    assert!(st.shown().iter().all(|c| c.pins == 2), "as many connection points first");
    // Left out and checked again, by page.
    st.only_page(1);
    assert_eq!(st.checked().iter().map(|r| r.tag.as_str()).collect::<Vec<_>>(), ["-K3"]);
    let first_page: Vec<Row> = st.rows().iter().filter(|r| r.page == 0).cloned().collect();
    st.check(&first_page, true);
    assert_eq!(st.checked().len(), 3);
}

#[test]
fn a_symbol_no_longer_placed_is_chosen_no_longer() {
    let (mut prj, _) = project();
    let mut st = BulkReplace::default();
    st.choose(Some("coil_off".into()));
    st.update(&prj, 1, &BTreeSet::new());
    assert_eq!(st.rows().len(), 1);
    prj.pages[1].symbols.retain(|s| s.sym != "coil_off");
    st.update(&prj, 2, &BTreeSet::new());
    assert_eq!((st.source.as_deref(), st.rows().len()), (None, 0));
}

#[test]
fn the_checked_placements_are_replaced_in_one_undo_step() {
    let (prj, held) = project();
    let held = BTreeSet::from([held]);
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(prj, None);
    let mut st = BulkReplace::default();
    st.choose(Some("coil".into()));
    st.update(&session.prj, 1, &held);
    let k2: Vec<Row> = st.rows().iter().filter(|r| r.tag == "-K2").cloned().collect();
    st.check(&k2, false);
    let (before, steps) = (Project::clone(&session.prj), session.history.undo_steps());
    let done = bulk_replace_step(&mut session, &plugins, &st, "coil_on", &held).unwrap();
    assert_eq!(done, ReplacedAll { replaced: 2, released: 1, generated: 0, held: 1 });
    assert_eq!(syms(&session.prj), [vec!["coil_on", "coil", "pot_24"], vec!["coil_on", "coil_off"], vec!["coil"], vec!["coil"]]);
    assert_eq!(session.prj.pages[0].symbols[0].tag, "-K1", "the device data stays");
    assert_eq!(session.history.undo_steps(), steps + 1, "one undo step for all pages");
    let after = Project::clone(&session.prj);
    session.undo();
    assert_eq!(Project::clone(&session.prj), before);
    session.redo();
    assert_eq!(Project::clone(&session.prj), after);
}

#[test]
fn nothing_checked_or_chosen_is_refused() {
    let (prj, _) = project();
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(prj, None);
    let before = Project::clone(&session.prj);
    let mut st = BulkReplace::default();
    assert!(bulk_replace_step(&mut session, &plugins, &st, "coil_on", &BTreeSet::new()).is_err(), "no symbol chosen");
    st.choose(Some("coil".into()));
    st.update(&session.prj, 1, &BTreeSet::new());
    let rows = st.rows().to_vec();
    st.check(&rows, false);
    let err = bulk_replace_step(&mut session, &plugins, &st, "coil_on", &BTreeSet::new()).unwrap_err();
    assert!(err.contains("checked"), "{err}");
    // A symbol that does not fit a placement refuses the whole step.
    st.off.clear();
    assert!(bulk_replace_step(&mut session, &plugins, &st, "pot_24", &BTreeSet::new()).is_err());
    assert_eq!(Project::clone(&session.prj), before);
}
