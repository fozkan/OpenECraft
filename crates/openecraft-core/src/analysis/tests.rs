use super::*;
use crate::geom::p;
use crate::model::PageKind;

/// Nets as sorted lists of pin designations, independent of the net order.
fn nets(prj: &Project, nl: &Netlist) -> Vec<(String, Vec<String>, usize)> {
    let mut v: Vec<_> = nl
        .nets
        .iter()
        .map(|n| {
            let mut pins: Vec<String> = n.pins.iter().map(|&pin| crate::netlist::pin_designation(prj, pin)).collect();
            pins.sort();
            (n.name.clone(), pins, n.wires.len())
        })
        .collect();
    v.sort();
    v
}

fn schematic_pages(prj: &Project) -> usize {
    prj.pages.iter().filter(|p| p.kind == PageKind::Schematic).count()
}

/// Builds the analysis and tells whether the 3D routing was searched for it.
fn build_searching(prj: &Project, cache: &mut QueryDb) -> (Analysis, bool) {
    let searched = std::sync::atomic::AtomicBool::new(false);
    let an = cache.analyse_progress(prj, &|p| {
        if p.step == Step::Routing && p.total > 0 {
            searched.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    });
    (an, searched.into_inner())
}

#[test]
fn a_routing_searched_elsewhere_is_taken_instead_of_a_search() {
    let example = |key: &str| (crate::sample::EXAMPLES.iter().find(|e| e.key == key).unwrap().build)();
    let prj = example("conveyor");
    let mut elsewhere = QueryDb::default();
    assert!(elsewhere.routing_searched().is_none());
    let (first, searched) = build_searching(&prj, &mut elsewhere);
    assert!(searched && !first.routing.items.is_empty());
    let text = elsewhere.routing_searched().unwrap();

    // Another build of the project as it was read from its file takes it.
    let read: Project = serde_json::from_str(&serde_json::to_string(&prj).unwrap()).unwrap();
    let mut cache = QueryDb::default();
    cache.adopt_routing(&text).unwrap();
    let (taken, searched) = build_searching(&read, &mut cache);
    assert!(!searched);
    assert_eq!(taken.routing, first.routing);
    assert_eq!(taken.wiring, first.wiring);
    // It is kept like a routing searched here.
    assert!(!build_searching(&read, &mut cache).1);

    // One of another wiring or language is not taken, nor is text that is none.
    let mut other = QueryDb::default();
    other.adopt_routing(&text).unwrap();
    assert!(openecraft_i18n::with_lang(openecraft_i18n::Lang::De, || build_searching(&prj, &mut other).1));
    let mut other = QueryDb::default();
    other.adopt_routing(&text).unwrap();
    assert!(build_searching(&example("cabinet_lineup"), &mut other).1);
    assert!(QueryDb::default().adopt_routing("{}").is_err());

    // One without translated text is taken in every language, and stays right there.
    let any = QueryDb::routing_for_any_language(&text).unwrap();
    assert_ne!(any, text);
    assert!(QueryDb::routing_for_any_language("{}").is_err());
    openecraft_i18n::with_lang(openecraft_i18n::Lang::De, || {
        let mut cache = QueryDb::default();
        cache.adopt_routing(&any).unwrap();
        let (taken, searched) = build_searching(&prj, &mut cache);
        assert!(!searched);
        assert_eq!(taken.routing, Analysis::build(&prj).routing);
        assert_eq!(QueryDb::routing_for_any_language(&cache.routing_searched().unwrap()).unwrap(), any);
    });
}

/// The routing of a project the cache has the routes of already was kept for a later project of the same wiring.
#[test]
fn a_routing_searched_elsewhere_that_was_not_needed_is_not_taken_after_an_edit() {
    let mut prj = crate::sample::demo_project();
    let mut cache = QueryDb::default();
    let first = cache.analyse(&prj);
    let text = cache.routing_searched().unwrap();
    cache.adopt_routing(&text).unwrap();
    assert!(!build_searching(&prj, &mut cache).1, "the routes are there");
    prj.layout.routing.cable_reserve += 500.0;
    let edited = cache.analyse(&prj);
    assert_eq!(edited.routing, Analysis::build(&prj).routing);
    assert_ne!(edited.routing, first.routing, "the reserve shows in the lengths");
}

#[test]
fn a_second_build_scans_only_the_changed_page() {
    let mut prj = crate::sample::demo_project();
    let mut cache = QueryDb::default();
    let first = cache.analyse(&prj);
    assert_eq!(cache.scanned(), 2 * schematic_pages(&prj));
    assert_eq!(nets(&prj, &first.netlist), nets(&prj, &Analysis::build(&prj).netlist));

    let page = prj.pages.iter().position(|p| p.kind == PageKind::Schematic && !p.wires.is_empty()).unwrap();
    let wire = prj.pages[page].wires.remove(0);
    let again = cache.analyse(&prj);
    assert_eq!(cache.scanned(), 2);
    let fresh = Analysis::build(&prj);
    assert_eq!(nets(&prj, &again.netlist), nets(&prj, &fresh.netlist));
    assert_eq!(nets(&prj, &again.open), nets(&prj, &fresh.open));
    assert_eq!(again.netlist.unconnected.len(), fresh.netlist.unconnected.len());
    assert!(!again.netlist.wire_net.contains_key(&wire.id));
    assert_eq!(again.connections.len(), fresh.connections.len());

    cache.analyse(&prj);
    assert_eq!(cache.scanned(), 0);
}

#[test]
fn a_moved_symbol_or_a_new_page_is_scanned_again() {
    let mut prj = crate::sample::demo_project();
    let mut cache = QueryDb::default();
    cache.analyse(&prj);
    let page = prj.pages.iter().position(|p| p.kind == PageKind::Schematic && !p.symbols.is_empty()).unwrap();
    prj.pages[page].symbols[0].pos = prj.pages[page].symbols[0].pos + p(4.0, 0.0);
    let mut copy = prj.pages[page].clone();
    copy.id = prj.new_id();
    for s in &mut copy.symbols {
        s.id = prj.new_id();
    }
    for w in &mut copy.wires {
        w.id = prj.new_id();
    }
    prj.pages.push(copy);
    let an = cache.analyse(&prj);
    assert_eq!(cache.scanned(), 4);
    assert_eq!(nets(&prj, &an.netlist), nets(&prj, &Analysis::build(&prj).netlist));
}

#[test]
fn changed_user_symbols_scan_every_page_again() {
    let mut prj = crate::sample::demo_project();
    let mut cache = QueryDb::default();
    cache.analyse(&prj);
    prj.symbols.push(crate::model::symlib::UserSymbol { key: "user:x".into(), name: "X".into(), ..Default::default() });
    cache.analyse(&prj);
    assert_eq!(cache.scanned(), 2 * schematic_pages(&prj));
}

#[test]
fn par_map_keeps_the_order_and_the_language() {
    let items: Vec<usize> = (0..100).collect();
    assert_eq!(par_map(&items, |i| i * 2), items.iter().map(|i| i * 2).collect::<Vec<_>>());
    let langs = openecraft_i18n::with_lang(openecraft_i18n::Lang::De, || par_map(&items, |_| openecraft_i18n::lang()));
    assert!(langs.iter().all(|l| *l == openecraft_i18n::Lang::De));
    let (a, b) = openecraft_i18n::with_lang(openecraft_i18n::Lang::Fr, || join(openecraft_i18n::lang, openecraft_i18n::lang));
    assert_eq!((a, b), (openecraft_i18n::Lang::Fr, openecraft_i18n::Lang::Fr));
}

#[test]
fn a_build_tells_its_steps_and_the_routes() {
    let prj = crate::sample::example("pump_room").unwrap();
    let seen = Mutex::new(Vec::new());
    let an = QueryDb::default().analyse_progress(&prj, &|p| seen.lock().unwrap().push(p));
    let seen = seen.into_inner().unwrap();
    let mut steps: Vec<Step> = seen.iter().map(|p| p.step).collect();
    steps.dedup();
    assert_eq!(steps, Step::ALL[..5]);
    let routes: Vec<&Progress> = seen.iter().filter(|p| p.step == Step::Routing && p.total > 0).collect();
    assert!(routes.len() >= 2, "a progress entry for every route, not only for every component: {}", routes.len());
    assert!(routes.windows(2).all(|w| w[0].done < w[1].done && w[1].done < w[1].total));
    assert!(!an.routing.items.is_empty());
}

/// A report that reads the connections only and counts them.
fn counting_connections() -> Report {
    Report {
        name: "counting".into(),
        title: crate::params::Text::Borrowed("Counting"),
        keywords: Vec::new(),
        run: Arc::new(|_, an| Ok(Table { rows: vec![vec![an.connections.len().to_string()]], ..Default::default() })),
        reads: Some(Arc::new(|rd| Ok(Table { rows: vec![vec![rd.connections().len().to_string()]], ..Default::default() }))),
        areas: vec![crate::report_queries::Area::Connections],
        stamp: None,
        key: None,
    }
}

fn analysed(prj: &Project, cache: &mut QueryDb, report: &Report) -> Analysis {
    let mut an = cache.analyse(prj);
    an.set_reports([report.clone()]);
    an
}

#[test]
fn the_connections_stay_the_same_arc_while_they_are_equal_and_a_report_that_reads_them_is_kept() {
    let (mut prj, report) = (crate::sample::demo_project(), counting_connections());
    let mut cache = QueryDb::default();
    let first = analysed(&prj, &mut cache, &report);
    let table = first.report(&prj, ReportId::new("counting")).unwrap();
    assert!(!first.connections.is_empty());

    // The project unchanged: the same connections, the table kept.
    let again = analysed(&prj, &mut cache, &report);
    assert!(Arc::ptr_eq(&first.connections, &again.connections));
    assert!(Arc::ptr_eq(&table, &again.report(&prj, ReportId::new("counting")).unwrap()));
    assert_eq!(again.reports_computed(), 1);

    // A page edit the connections do not see ends at the page: they are not even collected again.
    let runs = cache.recomputed("connections");
    let page = prj.pages.iter().position(|p| p.kind == PageKind::Schematic).unwrap();
    prj.pages[page].description.push('x');
    let equal = analysed(&prj, &mut cache, &report);
    assert_eq!(cache.recomputed("connections"), runs);
    assert!(Arc::ptr_eq(&first.connections, &equal.connections));

    // A potential no net has: they are collected again, come out equal and stay the same `Arc`.
    prj.potentials.push(crate::potentials::PotentialDef { name: "UNUSED".into(), ..Default::default() });
    let equal = analysed(&prj, &mut cache, &report);
    assert!(cache.recomputed("connections") > runs, "the edit makes the query run");
    assert!(Arc::ptr_eq(&first.connections, &equal.connections));
    assert!(Arc::ptr_eq(&table, &equal.report(&prj, ReportId::new("counting")).unwrap()));
    assert_eq!(equal.reports_computed(), 1);
}

#[test]
fn a_removed_wire_changes_the_connections_and_the_report_that_reads_them() {
    let (mut prj, report) = (crate::sample::demo_project(), counting_connections());
    let mut cache = QueryDb::default();
    let first = analysed(&prj, &mut cache, &report);
    let before = first.report(&prj, ReportId::new("counting")).unwrap();
    let page = prj.pages.iter().position(|p| p.wires.len() > 1).expect("a page with wires");
    prj.pages[page].wires.pop();
    let an = analysed(&prj, &mut cache, &report);
    assert!(!Arc::ptr_eq(&first.connections, &an.connections));
    assert_eq!(*an.connections, crate::netlist::connections(&prj, &Netlist::build(&prj, true), &Netlist::build(&prj, false)));
    assert_ne!(*first.connections, *an.connections);
    let after = an.report(&prj, ReportId::new("counting")).unwrap();
    assert_eq!(an.reports_computed(), 2);
    assert_ne!(before.rows, after.rows);
}

/// A report that reads both netlists and the wire ends, and counts them.
fn counting_nets() -> Report {
    use crate::report_queries::Area;
    let count = |nl: &Netlist, open: &Netlist, ends: &crate::production::Ends| Table { rows: vec![[nl.nets.len(), open.nets.len(), ends.points().count()].map(|n| n.to_string()).to_vec()], ..Default::default() };
    Report {
        name: "nets".into(),
        run: Arc::new(move |_, an| Ok(count(&an.netlist, &an.open, &an.ends))),
        reads: Some(Arc::new(move |rd| Ok(count(rd.netlist(), rd.open(), rd.ends())))),
        areas: vec![Area::Netlist, Area::Open, Area::Ends],
        ..counting_connections()
    }
}

#[test]
fn both_netlists_and_the_wire_ends_stay_the_same_arcs_while_they_are_equal() {
    let (mut prj, report) = (crate::sample::demo_project(), counting_nets());
    let mut cache = QueryDb::default();
    let first = analysed(&prj, &mut cache, &report);
    let table = first.report(&prj, ReportId::new("nets")).unwrap();
    assert!(!first.netlist.nets.is_empty() && !first.open.nets.is_empty() && first.ends.points().next().is_some());
    let same = |an: &Analysis| [Arc::ptr_eq(&first.netlist, &an.netlist), Arc::ptr_eq(&first.open, &an.open), Arc::ptr_eq(&first.ends, &an.ends)];

    // An edit of a page that changes no net: no netlist is put together again, and both stay the same `Arc`s.
    let runs = cache.recomputed("netlist");
    let page = prj.pages.iter().position(|p| p.kind == PageKind::Schematic && p.wires.len() > 1).unwrap();
    prj.pages[page].description.push('x');
    // Also beside the window, where the next analysis is built on a copy of the queries.
    let mut beside = cache.clone();
    for cache in [&mut cache, &mut beside] {
        let an = analysed(&prj, cache, &report);
        assert_eq!(cache.recomputed("netlist"), runs, "the scans of the page came out equal");
        assert_eq!(same(&an), [true; 3]);
        assert!(Arc::ptr_eq(&table, &an.report(&prj, ReportId::new("nets")).unwrap()));
        assert_eq!(an.reports_computed(), 1);
    }

    // A wire less: other netlists, those of a build without the queries, and the report follows.
    prj.pages[page].wires.pop();
    let an = analysed(&prj, &mut cache, &report);
    assert_eq!(same(&an)[..2], [false; 2]);
    assert!(*an.netlist == Netlist::build(&prj, true) && *an.open == Netlist::build(&prj, false));
    assert!(*an.ends == crate::production::Ends::new(&prj, &an.connections));
    an.report(&prj, ReportId::new("nets")).unwrap();
    assert_eq!(an.reports_computed(), 2);
}

/// A symbol that connects to nothing touches no route: what is to be routed is not even listed again.
#[test]
fn moving_a_symbol_that_connects_to_nothing_lists_no_route() {
    let mut prj = crate::sample::demo_project();
    let page = prj.pages.iter().position(|p| p.kind == PageKind::Schematic).unwrap();
    let id = prj.new_id();
    prj.pages[page].symbols.push(crate::model::SymbolInst { id, sym: "intr".into(), pos: p(500.0, 300.0), label: "LONELY".into(), ..Default::default() });
    let mut cache = QueryDb::default();
    let first = cache.analyse(&prj);
    assert!(!first.routing.items.is_empty());
    let listed = cache.recomputed("route_jobs");
    assert_eq!(listed, 1);
    // Also beside the window, on a copy of the queries.
    let mut beside = cache.clone();
    prj.pages[page].symbols.last_mut().unwrap().pos.x += 20.0;
    for cache in [&mut cache, &mut beside] {
        let an = cache.analyse(&prj);
        assert_eq!(cache.recomputed("route_jobs"), listed);
        assert!(an.routing == first.routing && an.wiring == first.wiring);
    }
}

/// A report counting the pages, its functions made anew (as a report source makes them) with `key`.
fn counting_pages(key: u64) -> Report {
    Report {
        name: "pages".into(),
        title: crate::params::Text::Borrowed("Pages"),
        keywords: Vec::new(),
        run: Arc::new(|prj, _| Ok(Table { rows: vec![vec![prj.pages.len().to_string()]], ..Default::default() })),
        reads: Some(Arc::new(|rd| Ok(Table { rows: vec![vec![rd.view(&[crate::report_queries::Area::Pages]).pages.len().to_string()]], ..Default::default() }))),
        areas: vec![crate::report_queries::Area::Pages],
        stamp: None,
        key: Some(key),
    }
}

/// Roadmap 2.4, PR E5: neither the inputs of the queries nor the project a declared check or report gets
/// ([`crate::report_queries::Reader::view`]) copy a page, and after an edit they take the page edited alone.
#[test]
fn the_queries_and_the_view_of_a_report_share_the_pages() {
    use crate::report_queries::{Area, Reader};
    let mut prj = crate::sample::demo_project();
    // A draft the changes are marked since: the panel queries read the pages too.
    prj.revisions.push(crate::model::revision::Revision { name: "A".into(), ..Default::default() });
    prj.revision_marking.since = "A".into();
    let mut cache = QueryDb::default();
    let holders = |prj: &Project| prj.pages.as_arcs().iter().map(Arc::strong_count).min().unwrap();
    assert_eq!(holders(&prj), 1);
    // The netlists, the index and the panel queries each keep a page beside their input.
    let first = cache.analyse(&prj);
    assert!(holders(&prj) >= 7, "{}", holders(&prj));
    let view = Reader::plain(&prj, &first).view(&[Area::Pages]);
    assert!(view.pages.as_arcs().iter().zip(prj.pages.as_arcs()).all(|(a, b)| Arc::ptr_eq(a, b)));
    drop(view);
    prj.pages[1].description = "Edited".into();
    assert_eq!(Arc::strong_count(&prj.pages.as_arcs()[1]), 1);
    cache.analyse(&prj);
    assert!(holders(&prj) >= 7, "{}", holders(&prj));
}

#[test]
fn a_report_made_for_the_window_keeps_its_reads_and_leaves_the_queries_free() {
    use crate::report_queries::Area;
    let mut prj = crate::sample::demo_project();
    let mut cache = QueryDb::default();
    let shown = Arc::new(analysed(&prj, &mut cache, &Report { name: "other".into(), ..counting_pages(7) }));
    let other = shown.report(&prj, ReportId::new("other")).unwrap();
    // While the report is made the queries still give the tables they hold.
    let (from, copy, held) = (shown.clone(), prj.clone(), other.clone());
    let slow = Report {
        reads: Some(Arc::new(move |rd| {
            assert!(Arc::ptr_eq(&held, &from.report(&copy, ReportId::new("other")).unwrap()));
            Ok(Table { rows: vec![vec![rd.view(&[Area::Pages]).pages.len().to_string()]], ..Default::default() })
        })),
        ..counting_pages(1)
    };
    let id = ReportId::new("pages");
    let mut an = analysed(&prj, &mut cache, &slow);
    an.make_report(&prj, id);
    let first = an.report(&prj, id).unwrap();
    assert_eq!(first.rows, [[prj.pages.len().to_string()]]);

    // An edit it does not read keeps the table, one it reads does not, whatever was asked for in between.
    prj.revisions.push(Default::default());
    let mut kept = analysed(&prj, &mut cache, &counting_pages(1));
    let computed = kept.reports_computed();
    kept.make_report(&prj, id);
    assert_eq!((kept.report(&prj, id).unwrap(), kept.reports_computed()), (first.clone(), computed));

    // Asked for in another language, the table stays until the next analysis, which makes its own.
    openecraft_i18n::with_lang(openecraft_i18n::Lang::De, || assert_eq!(*kept.report(&prj, id).unwrap(), *first));
    prj.pages.push(Default::default());
    let mut next = analysed(&prj, &mut cache, &counting_pages(1));
    next.make_report(&prj, id);
    assert_eq!(next.report(&prj, id).unwrap().rows, [[prj.pages.len().to_string()]]);
}

#[test]
fn a_made_table_stays_with_its_analysis_when_the_next_one_made_its_own() {
    let mut prj = crate::sample::demo_project();
    let mut cache = QueryDb::default();
    let id = ReportId::new("pages");
    let mut shown = analysed(&prj, &mut cache, &counting_pages(1));
    shown.make_report(&prj, id);
    let pages = prj.pages.len();
    prj.pages.push(Default::default());
    let mut next = analysed(&prj, &mut cache, &counting_pages(1));
    next.make_report(&prj, id);
    // The window still shows the first one, with the project as it is now.
    assert_eq!(shown.report(&prj, id).unwrap().rows, [[pages.to_string()]]);
    assert_eq!(next.report(&prj, id).unwrap().rows, [[(pages + 1).to_string()]]);
}

#[test]
fn a_failed_table_and_one_with_an_undeclared_read_are_made_again_by_the_next_analysis() {
    use crate::report_queries::Area;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let prj = crate::sample::demo_project();
    let id = ReportId::new("pages");
    for (case, apart) in [("failed", false), ("failed", true), ("error", false), ("error", true), ("undeclared", true)] {
        let made = Arc::new(AtomicUsize::new(0));
        let tally = made.clone();
        let report = Report {
            reads: Some(Arc::new(move |rd| {
                let n = tally.fetch_add(1, Ordering::Relaxed);
                match case {
                    "undeclared" => _ = rd.view(&[Area::Parts]),
                    "error" if n == 0 => return Err("no answer".into()),
                    _ => _ = rd.view(&[Area::Pages]),
                }
                Ok(Table { failed: case == "failed" && n == 0, rows: vec![vec![n.to_string()]], ..Default::default() })
            })),
            ..counting_pages(1)
        };
        let mut cache = QueryDb::default();
        let mut ask = || {
            let mut an = analysed(&prj, &mut cache, &report);
            if apart {
                an.make_report(&prj, id);
            }
            let table = an.report(&prj, id).unwrap();
            assert!(Arc::ptr_eq(&table, &an.report(&prj, id).unwrap()), "{case}: once for an analysis");
            assert_eq!(an.reports_undeclared().is_empty(), case != "undeclared");
            table
        };
        ask();
        assert_eq!((ask().rows.clone(), made.load(Ordering::Relaxed)), (vec![vec!["1".to_string()]], 2), "{case}, {apart}: asked again");
        ask();
        assert_eq!(made.load(Ordering::Relaxed), if case == "undeclared" { 3 } else { 2 }, "{case}, {apart}: a good table is kept");
    }
}

#[test]
fn a_failed_table_without_a_key_made_from_a_copy_is_not_made_again_for_the_analysis_shown() {
    use crate::report_queries::Area;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let prj = crate::sample::demo_project();
    let id = ReportId::new("pages");
    for (failed, area) in [(true, Area::Pages), (false, Area::Parts)] {
        let made = Arc::new(AtomicUsize::new(0));
        let tally = made.clone();
        let report = Report {
            key: None,
            reads: Some(Arc::new(move |rd| {
                tally.fetch_add(1, Ordering::Relaxed);
                // It declares the pages only.
                rd.view(&[area]);
                Ok(Table { failed, ..Default::default() })
            })),
            ..counting_pages(1)
        };
        let mut cache = QueryDb::default();
        for analyses in 1..=2 {
            let mut shown = analysed(&prj, &mut cache, &report);
            let table = shown.copy().compute_report(&prj, id).unwrap();
            shown.put_report(table);
            for _ in 0..2 {
                assert_eq!(shown.report(&prj, id).unwrap().failed, failed);
            }
            assert_eq!(made.load(Ordering::Relaxed), analyses, "once for each analysis, failed: {failed}");
        }
    }
}

/// A report that lists the descriptions of the pages, and how often it was made.
fn descriptions() -> (Report, Arc<std::sync::atomic::AtomicUsize>) {
    use crate::report_queries::Area;
    let made = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let tally = made.clone();
    let report = Report {
        reads: Some(Arc::new(move |rd| {
            tally.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Ok(Table { rows: rd.view(&[Area::Pages]).pages.iter().map(|p| vec![p.description.clone()]).collect(), ..Default::default() })
        })),
        ..counting_pages(1)
    };
    (report, made)
}

#[test]
fn the_tables_the_queries_hold_are_given_together_and_none_is_made_for_the_question() {
    use std::sync::atomic::Ordering;
    let mut prj = crate::sample::demo_project();
    let (pages, made) = descriptions();
    let connections = counting_connections();
    let ids = [ReportId::new("pages"), ReportId::new("counting")];
    let mut cache = QueryDb::default();
    let mut analysed = |prj: &Project| {
        let mut an = cache.analyse(prj);
        an.set_reports([pages.clone(), connections.clone()]);
        an
    };
    let mut first = analysed(&prj);
    assert!(first.kept_reports(&prj, &ids).is_none() && made.load(Ordering::Relaxed) == 0, "nothing was made before");
    let tables = ids.map(|id| first.report(&prj, id).unwrap());
    let computed = first.reports_computed();
    // What neither of them reads.
    prj.info.name = "Renamed".into();
    let mut next = analysed(&prj);
    let kept = next.kept_reports(&prj, &ids).expect("both are held");
    assert!(kept.iter().zip(&ids).zip(&tables).all(|((kept, id), table)| kept.id() == *id && Arc::ptr_eq(kept.table(), table)));
    assert_eq!(next.reports_computed(), computed, "a question is not a table made");
    assert!(next.kept_reports(&prj, &[ids[0], ReportId::new("not_there")]).is_none(), "one that is not registered");
    // One of them changes: all or none.
    prj.pages[0].description.push('x');
    let mut last = analysed(&prj);
    assert!(last.kept_reports(&prj, &ids).is_none());
    assert!(last.kept_reports(&prj, &ids[1..]).is_some(), "the other one is still held");
    assert_eq!((last.reports_computed(), made.load(Ordering::Relaxed)), (computed, 1));
}

/// A window that draws a report from a project with a text still being typed after the queries were asked for the tables they
/// hold: the table with the text is not kept for the project without it.
#[test]
fn a_table_of_an_open_edit_asked_for_after_the_question_is_not_the_one_of_the_project() {
    let prj = crate::sample::demo_project();
    let (report, _) = descriptions();
    let id = ReportId::new("pages");
    let mut cache = QueryDb::default();
    let table = analysed(&prj, &mut cache, &report).report(&prj, id).unwrap();
    let mut shown = analysed(&prj, &mut cache, &report);
    assert!(shown.kept_reports(&prj, &[id]).is_some());
    let mut typed = prj.clone();
    typed.pages[0].description = "Typed".into();
    assert_eq!(shown.report(&typed, id).unwrap().rows[0], ["Typed"]);
    // The text was given up.
    assert!(*analysed(&prj, &mut cache, &report).report(&prj, id).unwrap() == *table);
}

#[test]
fn a_report_with_a_key_is_kept_although_its_functions_are_made_again() {
    let mut prj = crate::sample::demo_project();
    let mut cache = QueryDb::default();
    let first = analysed(&prj, &mut cache, &counting_pages(1));
    let table = first.report(&prj, ReportId::new("pages")).unwrap();
    assert_eq!(first.reports_computed(), 1);

    // New functions with the same key and an edit it does not read: kept.
    prj.revisions.push(Default::default());
    let again = analysed(&prj, &mut cache, &counting_pages(1));
    assert!(Arc::ptr_eq(&table, &again.report(&prj, ReportId::new("pages")).unwrap()));
    assert_eq!(again.reports_computed(), 1);

    // Another key is another function: computed again.
    let other = analysed(&prj, &mut cache, &counting_pages(2));
    assert_eq!(*other.report(&prj, ReportId::new("pages")).unwrap(), *table);
    assert_eq!(other.reports_computed(), 2);
}

/// An edit that leaves the connections as they are leaves the cores of the wires too: the next page drawn does not read
/// them out of all connections again.
#[test]
fn an_edit_that_changes_no_connection_keeps_the_cores_of_the_wires() {
    let mut prj = crate::sample::demo_project();
    let start = Analysis::build(&prj);
    let page = (0..prj.pages.len()).find(|page| !start.wire_cores(*page).is_empty()).expect("a page with cable cores");
    let id = prj.new_id();
    prj.pages[page].symbols.push(crate::model::SymbolInst { id, sym: "coil".into(), tag: "-K986".into(), pos: p(500.0, 300.0), ..Default::default() });
    let mut cache = QueryDb::default();
    let first = cache.analyse(&prj);
    assert!(first.cores.get().is_none() && !first.wire_cores(page).is_empty());
    let edits: [fn(&mut crate::model::SymbolInst); 2] = [|s| s.pos.x += 20.0, |s| s.set_tag("-K987")];
    for edit in edits {
        edit(prj.pages[page].symbols.last_mut().unwrap());
        // Also beside the window, on a copy of the queries.
        let mut beside = cache.clone();
        for cache in [&mut cache, &mut beside] {
            let an = cache.analyse(&prj);
            assert!(Arc::ptr_eq(&an.connections, &first.connections));
            assert!(an.cores.get().is_some(), "read before the page is drawn");
            assert_eq!(an.wire_cores(page), crate::netlist::wire_cores_on_page(&an.connections, page));
            assert!(an.copy().cores.get().is_some());
        }
    }

    // The wires of a cable gone: other connections, and the cores are read out of them.
    let cable = first.wire_cores(page).values().next().unwrap().0.to_string();
    let before: HashMap<_, _> = first.wire_cores(page);
    let wires: Vec<u64> = before.iter().filter(|(_, core)| core.0 == cable).map(|(wire, _)| wire.1).collect();
    prj.pages[page].wires.retain(|w| !wires.contains(&w.id));
    let an = cache.analyse(&prj);
    assert!(!Arc::ptr_eq(&an.connections, &first.connections) && an.cores.get().is_none());
    let now = an.wire_cores(page);
    assert_eq!(now, crate::netlist::wire_cores_on_page(&an.connections, page));
    assert!(now != before, "the wires of {cable} are gone");
}

#[test]
fn the_cores_of_a_page_are_those_its_connections_read() {
    let mut cores = 0;
    for example in crate::sample::EXAMPLES {
        let prj = (example.build)();
        let an = Analysis::build(&prj);
        for page in 0..=prj.pages.len() {
            let on_page = crate::netlist::wire_cores_on_page(&an.connections, page);
            assert_eq!(an.wire_cores(page), on_page, "{}: page {page}", example.key);
            cores += on_page.len();
        }
    }
    assert!(cores > 0, "an example with cable cores");
}

/// A check of a cancelled run asks for the table of a report whose loop asks for the cancel: the table is kept for the
/// analyses after it, so it has all its rows. Through the queries, from the function of the report where they cannot serve
/// it, and made for the window.
#[test]
fn a_report_asked_for_in_a_cancelled_run_has_all_its_rows() {
    use crate::ext::cancel::{cancelled, until};
    let rows = |pages: usize| Table { rows: (0..pages).take_while(|_| !cancelled()).map(|i| vec![i.to_string()]).collect(), ..Default::default() };
    let declared = Report {
        run: Arc::new(move |prj, _| Ok(rows(prj.pages.len()))),
        reads: Some(Arc::new(move |rd| Ok(rows(rd.view(&[crate::report_queries::Area::Pages]).pages.len())))),
        ..counting_pages(1)
    };
    let wrapped = Report { reads: None, areas: Vec::new(), ..declared.clone() };
    let (prj, id) = (crate::sample::demo_project(), ReportId::new("pages"));
    let all = prj.pages.len();
    assert_eq!(until(&|| true, || rows(all).rows.len()), (0, true), "its loop does ask");
    for (case, report) in [("declared", &declared), ("wrapped", &wrapped)] {
        let mut cache = QueryDb::default();
        let an = analysed(&prj, &mut cache, report);
        let (table, told) = until(&|| true, || an.report(&prj, id).unwrap());
        assert_eq!((table.rows.len(), told), (all, false), "{case}");
        assert!(Arc::ptr_eq(&table, &an.report(&prj, id).unwrap()), "{case}: the table that was kept");
        assert_eq!(analysed(&prj, &mut cache, report).report(&prj, id).unwrap().rows.len(), all, "{case}: the next analysis");
    }
    // The queries are busy: the report runs without them.
    let an = analysed(&prj, &mut QueryDb::default(), &declared);
    let direct = an.report_db.while_busy(|| until(&|| true, || an.report(&prj, id).unwrap()).0);
    assert_eq!(direct.rows.len(), all, "without the queries");
    assert_eq!(an.report_db.last(id).unwrap().rows.len(), all, "the last table");
    let mut an = analysed(&prj, &mut QueryDb::default(), &declared);
    until(&|| true, || an.make_report(&prj, id));
    assert_eq!(an.report(&prj, id).unwrap().rows.len(), all, "made for the window");
}

/// A report gets the parts it kept for its next table, whichever way the table is made, but not in another language and not
/// for another project; the rest of the project is the same `Arc` while it is equal.
#[test]
fn a_report_gets_what_it_kept_of_its_last_table() {
    use crate::report_queries::Area;
    type Seen = Arc<Mutex<Vec<(Option<usize>, Arc<Project>)>>>;
    let seen = Seen::default();
    let note = seen.clone();
    let report = Report {
        reads: Some(Arc::new(move |rd| {
            let (before, pages) = (rd.take_kept::<usize>("pages"), rd.view(&[Area::Pages]).pages.len());
            // Taken out: nobody else gets it.
            assert!(rd.take_kept::<usize>("pages").is_none());
            rd.keep("pages", pages);
            note.lock().unwrap().push((before, rd.rest()));
            Ok(Table { rows: vec![vec![pages.to_string()]], ..Default::default() })
        })),
        areas: vec![Area::Pages, Area::Rest],
        ..counting_pages(1)
    };
    let last = || seen.lock().unwrap().last().cloned().unwrap();
    let mut prj = crate::sample::demo_project();
    let (pages, id) = (prj.pages.len(), ReportId::new("pages"));
    let mut cache = QueryDb::default();
    analysed(&prj, &mut cache, &report).report(&prj, id).unwrap();
    let first = last();
    assert_eq!(first.0, None, "nothing was kept before");
    assert!(first.1.pages.is_empty() && first.1.devices == prj.devices);

    prj.pages[0].description.push('x');
    analysed(&prj, &mut cache, &report).report(&prj, id).unwrap();
    let second = last();
    assert!(second.0 == Some(pages) && Arc::ptr_eq(&first.1, &second.1), "only a page changed");

    // Outside the queries, as for a window, and with another device.
    prj.pages[0].description.push('x');
    prj.devices.entry("-Z987".into()).or_default();
    analysed(&prj, &mut cache, &report).make_report(&prj, id);
    let third = last();
    assert!(third.0 == Some(pages) && !Arc::ptr_eq(&first.1, &third.1) && third.1.devices == prj.devices);

    openecraft_i18n::with_lang(openecraft_i18n::Lang::De, || analysed(&prj, &mut cache, &report).report(&prj, id).unwrap());
    assert_eq!(last().0, None, "kept in another language");
    cache.forget_last_tables();
    prj.pages[0].description.push('x');
    analysed(&prj, &mut cache, &report).report(&prj, id).unwrap();
    assert_eq!(last().0, None, "forgotten");
    assert_eq!(seen.lock().unwrap().len(), 5);

    // Run apart from the queries nothing is kept or given.
    let an = analysed(&prj, &mut cache, &report);
    for _ in 0..2 {
        (report.reads.as_ref().unwrap())(&Reader::plain(&prj, &an)).unwrap();
        assert_eq!(last().0, None);
    }
}
