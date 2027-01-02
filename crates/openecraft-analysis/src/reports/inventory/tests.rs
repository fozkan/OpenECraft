use super::*;
use crate::reports::{bom_groups, table, Analysis};
use openecraft_core::sample::{demo_project, EXAMPLES};

fn report(prj: &Project, kind: ReportKind) -> Table {
    table(prj, &Analysis::build(prj), kind)
}

fn cell<'a>(t: &'a Table, row: usize, header: &str) -> &'a str {
    &t.rows[row][t.column(header).unwrap()]
}

#[test]
fn the_parts_list_has_the_lines_the_bill_of_materials_sums() {
    let mut most = 0;
    for prj in EXAMPLES.iter().map(|e| (e.build)()).chain([demo_project()]) {
        let an = Analysis::build(&prj);
        let t = table(&prj, &an, ReportKind::DevicePartsList);
        let mut sums: BTreeMap<String, f32> = BTreeMap::new();
        for u in used_parts(&prj, &an.index, &an, &an.ends).into_iter().filter(|u| u.within.is_empty()) {
            *sums.entry(u.part).or_default() += u.quantity;
        }
        let groups = bom_groups(&prj, &an.index, &an, &an.ends);
        assert_eq!(sums.keys().collect::<Vec<_>>(), groups.keys().collect::<Vec<_>>());
        assert!(groups.iter().all(|(part, g)| (g.qty - sums[part]).abs() < 0.01));
        assert!(t.rows.len() >= groups.len() && t.targets.len() == t.rows.len());
        most = most.max(t.rows.len() - groups.len());
    }
    assert!(most > 10, "nothing is summed");
}

#[test]
fn the_parts_list_shows_the_components_of_an_assembly_below_it() {
    use openecraft_core::parts::{Component, PartRef};
    let mut prj = demo_project();
    prj.parts.push(Part { number: "SET".into(), supplier: "Shop".into(), components: vec![Component { number: "SCREW".into(), quantity: 4.0 }], ..Default::default() });
    let tag = prj.devices.keys().next().unwrap().clone();
    prj.devices.get_mut(&tag).unwrap().parts = vec![PartRef { number: "SET".into(), count: 2, ..Default::default() }];
    let t = report(&prj, ReportKind::DevicePartsList);
    assert_eq!(t.header_texts(), ["Device tag", "Qty", "Unit", "Part number", "Type number", "Manufacturer", "Order number", "Supplier", "Description", "Assembly"]);
    let i = t.rows.iter().position(|r| r[3] == "SET").unwrap();
    assert_eq!((cell(&t, i, "Device tag"), cell(&t, i, "Qty"), cell(&t, i, "Supplier"), cell(&t, i, "Assembly")), (tag.as_str(), "2", "Shop", ""));
    assert_eq!((cell(&t, i + 1, "Part number"), cell(&t, i + 1, "Qty"), cell(&t, i + 1, "Assembly")), ("SCREW", "8", "SET"));
    assert_eq!(cell(&t, i + 1, "Description"), "(part not in project – synchronize parts)");
}

#[test]
fn companies_come_by_role_and_parts_without_one_last() {
    use openecraft_core::parts::PartRef;
    let mut prj = Project { pages: demo_project().pages, ..Default::default() };
    let part = |number: &str, manufacturer: &str, supplier: &str| Part { number: number.into(), manufacturer: manufacturer.into(), supplier: supplier.into(), ..Default::default() };
    prj.parts = vec![part("A", "Acme", "Shop"), part("B", "Acme", ""), part("C", "", "Shop"), part("D", "Unused", "Unused")];
    let tag = Analysis::build(&prj).index.sorted_tags()[0].clone();
    prj.devices.entry(tag).or_default().parts = ["A", "B", "C"].map(|n| PartRef { number: n.into(), count: 1, ..Default::default() }).to_vec();
    let t = report(&prj, ReportKind::PartCompanies);
    assert_eq!(t.header_texts(), ["Role", "Company", "Parts", "Part numbers"]);
    // Without the marker material, which every project has.
    let rows: Vec<_> = t.rows.iter().filter(|r| !r[1].starts_with("Generic")).cloned().collect();
    assert_eq!(rows, [["Manufacturer", "Acme", "2", "A, B"], ["Manufacturer", "", "1", "C"], ["Supplier", "Shop", "2", "A, C"], ["Supplier", "", "1", "B"]]);
}

#[test]
fn the_plug_overview_counts_the_pins_of_the_plug_diagram() {
    let mut plugs = 0;
    for prj in EXAMPLES.iter().map(|e| (e.build)()) {
        let an = Analysis::build(&prj);
        let t = table(&prj, &an, ReportKind::PlugOverview);
        assert_eq!(t.header_texts(), ["Plug", "Description", "Pins", "Connected", "Unused", "Counterpart", "Parts", "Pages"]);
        let diagram = table(&prj, &an, ReportKind::PlugDiagram);
        for (i, r) in t.rows.iter().enumerate() {
            let pins: Vec<_> = diagram.rows.iter().filter(|d| d[0] == r[0]).collect();
            assert_eq!(cell(&t, i, "Pins"), pins.len().to_string());
            assert_eq!(cell(&t, i, "Connected"), pins.iter().filter(|d| !d[2].is_empty() || !d[3].is_empty()).count().to_string());
            assert!(!cell(&t, i, "Pages").is_empty());
        }
        plugs += t.rows.len();
    }
    assert!(plugs > 0);
}

#[test]
fn the_symbol_overview_counts_every_symbol() {
    let prj = demo_project();
    let t = report(&prj, ReportKind::SymbolOverview);
    assert_eq!(t.header_texts(), ["Symbol", "Key", "Category", "Library", "Count", "Pages"]);
    let count: usize = (0..t.rows.len()).map(|i| cell(&t, i, "Count").parse::<usize>().unwrap()).sum();
    assert_eq!(count, prj.pages.iter().map(|p| p.symbols.len()).sum::<usize>());
    let (page, id) = t.targets[0].unwrap();
    assert!(prj.pages[page].symbols.iter().any(|s| s.id == id && s.sym == t.rows[0][1]));
}

#[test]
fn the_forms_documentation_names_the_pages_of_each_form() {
    let mut prj = demo_project();
    prj.forms.title_blocks.push(forms::Form { name: "Ours".into(), ..Default::default() });
    let kind = ReportId::from(ReportKind::DeviceList);
    prj.forms.schemes.push(forms::ReportScheme { name: "Workshop".into(), kind, form: forms::ReportForm { title: "For the workshop".into(), ..Default::default() } });
    prj.forms.report_defs.push(forms::ReportDef { name: "mine".into(), title: "Mine".into(), ..Default::default() });
    let mut page = Page::new(prj.new_id(), "R1", "", PageKind::Report(kind));
    page.title_block = "Ours".into();
    page.report = Some(report_blocks::ReportPart { scheme: "Workshop".into(), ..Default::default() });
    prj.pages.push(page);
    let t = report(&prj, ReportKind::FormsOverview);
    assert_eq!(t.header_texts(), ["Type", "Name", "Report", "Title", "Drawn", "Pages"]);
    let row = |name: &str| t.rows.iter().find(|r| r[1] == name).unwrap_or_else(|| panic!("{name}: {:?}", t.rows));
    assert_eq!(row("Ours"), &["Title block", "Ours", "", "", "Yes", "R1"]);
    assert_eq!(row("Workshop"), &["Report scheme", "Workshop", "Device list", "For the workshop", "No", "R1"]);
    assert_eq!(row("mine"), &["Report definition", "mine", "", "Mine", "No", ""]);
}

#[test]
fn the_plot_frame_documentation_lists_the_frames_of_the_pages_and_the_project() {
    let mut prj = demo_project();
    prj.forms.frames.push(frame::PlotFrame { name: "Ours".into(), columns: 7, rows: 3, ..frame::builtin()[0].clone() });
    prj.pages[0].frame = "Ours".into();
    let t = report(&prj, ReportKind::FrameOverview);
    assert_eq!(t.header_texts(), ["Plot frame", "Format", "Columns", "Rows", "Column numbering", "Title block", "Pages"]);
    let i = t.rows.iter().position(|r| r[0] == "Ours").unwrap();
    assert_eq!((cell(&t, i, "Columns"), cell(&t, i, "Rows"), cell(&t, i, "Pages")), ("7", "3", prj.page_full_name(&prj.pages[0]).as_str()));
    let pages: usize = (0..t.rows.len()).map(|i| cell(&t, i, "Pages").split(", ").filter(|p| !p.is_empty()).count()).sum();
    assert_eq!(pages, prj.pages.len());
}

#[test]
fn the_options_overview_keeps_the_options_switched_off() {
    let mut prj = demo_project();
    options::define(&mut prj, "Heater", "Heating of the cabinet", "").unwrap();
    let (page, symbol) = (prj.pages[0].id, prj.pages[1].symbols[0].id);
    options::assign(&mut prj, "Heater", &[page, symbol]).unwrap();
    let each = |prj: &Project| prj.model_options.options.iter().map(|o| options::page_count(prj, o)).collect::<Vec<_>>();
    assert_eq!(options::page_counts(&prj), each(&prj));
    let t = report(&prj, ReportKind::OptionsOverview);
    assert_eq!(t.header_texts(), ["Option", "Description", "Condition", "Active", "Pages", "Elements"]);
    assert_eq!(t.rows, [["Heater", "Heating of the cabinet", "", "Yes", "1", "1"]]);
    options::set_active(&mut prj, "Heater", false).unwrap();
    assert_eq!((options::page_counts(&prj), each(&prj)), (vec![1], vec![1]));
    let t = report(&prj, ReportKind::OptionsOverview);
    assert_eq!(t.rows, [["Heater", "Heating of the cabinet", "", "No", "1", "1"]]);
}

#[test]
fn an_empty_project_gives_headers_only() {
    let prj = Project::default();
    for kind in [ReportKind::DevicePartsList, ReportKind::PartCompanies, ReportKind::PlugOverview, ReportKind::SymbolOverview, ReportKind::OptionsOverview] {
        let t = report(&prj, kind);
        assert!(!t.headers.is_empty() && t.rows.is_empty(), "{kind:?}: {:?}", t.rows);
    }
}

#[test]
fn the_pages_are_named_with_their_structure() {
    let mut prj = demo_project();
    prj.pages[0].function = "A7".into();
    let name = prj.page_full_name(&prj.pages[0]);
    assert_ne!(name, prj.pages[0].name);
    let t = report(&prj, ReportKind::FrameOverview);
    assert!((0..t.rows.len()).any(|i| cell(&t, i, "Pages").split(", ").any(|p| p == name)), "{name}: {:?}", t.rows);
}
