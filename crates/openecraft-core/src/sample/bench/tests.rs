use super::*;
use crate::analysis::Analysis;
use crate::issue::Severity;

#[test]
fn same_seed_same_project() {
    assert_eq!(bench_project(120, 7).to_json(), bench_project(120, 7).to_json());
    assert_ne!(bench_project(120, 7).to_json(), bench_project(120, 8).to_json());
    assert_eq!(bench_project(120, 7).pages.iter().map(|p| p.symbols.len()).sum::<usize>(), 2041);
}

#[test]
fn has_the_pages_and_a_mix_of_objects() {
    let prj = bench_project(120, 1);
    assert_eq!(prj.pages.len(), 120);
    assert_eq!(prj.pages.iter().filter(|p| matches!(p.kind, PageKind::Report(_))).count(), 2);
    assert!(!prj.cables.is_empty());
    let all: Vec<&SymbolInst> = prj.pages.iter().flat_map(|p| &p.symbols).collect();
    assert!(all.iter().any(|s| s.sym == "term") && all.iter().any(|s| s.sym == "plc_in") && all.iter().any(|s| s.sym == "coil"));
}

#[test]
fn checks_find_no_errors_or_warnings() {
    let prj = bench_project(120, 1);
    let problems: Vec<String> = Analysis::build(&prj).issues.iter().filter(|i| i.severity <= Severity::Warning).map(|i| i.message()).collect();
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn big_page_has_its_entities() {
    let prj = big_page_project(3);
    assert_eq!(prj.pages.len(), 1);
    let pg = &prj.pages[0];
    let drawn = crate::ref_drawing::geometry(&pg.graphics().ref_drawings()[0]).as_ref().as_ref().expect("drawing").items.len();
    assert_eq!((pg.symbols.len(), pg.wires.len(), pg.texts.len(), drawn), (10_000, 50_000, 20_000, 20_000));
    assert_eq!(pg.symbols.len() + pg.wires.len() + pg.texts.len() + drawn, BIG_PAGE_ENTITIES);
    assert!(crate::frame::of_page(&prj, 0).size().0 > 1000.0, "an A0 page");
}

#[test]
fn the_structured_project_has_the_same_devices_with_structure() {
    let (plain, structured) = (bench_project(120, 1), structured_bench_project(120, 1));
    assert_eq!(plain.devices.len(), structured.devices.len());
    assert!(structured.devices.keys().all(|t| t.starts_with("=P") && t.contains("+C")), "every tag has a plant and a cabinet");
    let further: Vec<Vec<String>> = structured.devices.keys().map(|t| crate::structure::further_designations(&structured, t)).filter(|f| !f.is_empty()).collect();
    assert_eq!(further.len(), 10, "pages 10, 20, … but not the reports 50 and 100");
    assert!(further.iter().flatten().all(|d| crate::structure::is_designation(d)));
    let tags: std::collections::BTreeSet<&String> = structured.pages.iter().flat_map(|p| &p.symbols).map(|s| &s.tag).filter(|t| !t.is_empty()).collect();
    assert!(tags.iter().all(|t| structured.devices.get(t.as_str()).is_some()), "the symbols name the devices");
}

#[test]
fn layout_bench_places_every_device_in_line_ups() {
    let prj = layout_bench_project(120, 1);
    let placed: Vec<&str> = prj.layout.enclosures.iter().flat_map(|e| &e.items).filter(|it| it.kind == crate::panel::ItemKind::Device).map(|it| it.tag.as_str()).collect();
    let mut unique = placed.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), placed.len(), "each device once");
    assert_eq!(placed.len(), prj.devices.len());
    assert!(prj.layout.enclosures.len() > LAYOUT_LINEUP, "{} enclosures", prj.layout.enclosures.len());
    let lineups = crate::panel::lineups(&prj.layout);
    assert_eq!(lineups.len(), prj.layout.enclosures.len().div_ceil(LAYOUT_LINEUP));
    for e in &prj.layout.enclosures {
        for it in e.items.iter().filter(|it| it.kind == crate::panel::ItemKind::Device) {
            assert!(it.x >= 0.0 && it.x + it.w <= LAYOUT_PLATE && it.y >= 0.0 && it.y + it.h <= e.height, "{} at {}, {}", it.tag, it.x, it.y);
        }
    }
    let problems: Vec<String> = Analysis::build(&prj).issues.iter().filter(|i| i.severity <= Severity::Error).map(|i| i.message()).collect();
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn scale_projects_have_the_pages_and_devices_of_each_size() {
    let demo = demo_project();
    let templates = demo.pages.iter().filter(|p| p.kind == PageKind::Schematic).count();
    assert_eq!((demo.pages.len(), templates, demo.all_tags().len()), (8, 3, 16));
    // 500, 2,000 and 5,000 pages: whole copies of the 3 schematic pages, each with 16 device tags of its own.
    for (pages, tags, symbols) in [(500, 2_640, 6_600), (2_000, 10_640, 26_600), (5_000, 26_640, 66_600)] {
        let prj = scale_project(pages);
        assert_eq!(prj.pages.len(), pages);
        assert_eq!(prj.all_tags().len(), tags, "{pages} pages");
        assert_eq!(prj.pages.iter().map(|p| p.symbols.len()).sum::<usize>(), symbols, "{pages} pages");
        let mut ids: Vec<u64> = prj.pages.iter().flat_map(|p| p.symbols.iter().map(|s| s.id).chain(p.wires.iter().map(|w| w.id))).collect();
        let all = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), all, "every copy has ids of its own");
    }
    assert_eq!(scale_project(500).to_json(), scale_project(500).to_json());
}
