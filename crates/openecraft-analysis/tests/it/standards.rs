//! Library items found through the standards of the project (roadmap 3.6), as the pages, the reports and the checks
//! show them.

use openecraft_core::forms::{Form, FormItem, ReportForm, ReportScheme};
use openecraft_core::geom::p;
use openecraft_core::model::standards::GENERAL;
use openecraft_core::model::report_blocks::ReportPart;
use openecraft_core::model::{Page, PageKind, Project, ReportId, ReportKind};
use openecraft_core::sample::demo_project;
use openecraft_core::symbols::Anchor;

fn block(name: &str, text: &str) -> Form {
    Form { name: name.into(), items: vec![FormItem::text(p(5.0, 9.0), text, 4.0, Anchor::Left)] }
}

fn svg(prj: &Project, page: usize) -> String {
    openecraft_analysis::page_svg(prj, page)
}

fn messages(prj: &Project) -> Vec<String> {
    let check = openecraft_analysis::checks::builtin().into_iter().find(|c| c.name == "standards").unwrap();
    (check.run)(prj, &Default::default()).unwrap().iter().map(|i| i.message()).collect()
}

#[test]
fn a_page_is_drawn_with_the_title_block_its_standards_find() {
    let mut prj = demo_project();
    prj.forms.title_blocks.push(block("Client", "OF GENERAL"));
    prj.pages[1].title_block = "Client".into();
    let general = svg(&prj, 1);
    assert!(general.contains("OF GENERAL"));

    prj.standards.libraries.entry("acme".into()).or_default().title_block.push(block("Client", "OF ACME"));
    assert_eq!(svg(&prj, 1), general, "a standard no list names changes nothing");
    prj.standards.order = vec!["acme".into()];
    let acme = svg(&prj, 1);
    assert!(acme.contains("OF ACME") && !acme.contains("OF GENERAL"));
    // Pinned to General, and with ACME off the list, the page is General's again.
    prj.standards.pins.entry("title_block".into()).or_default().insert("Client".into(), GENERAL.into());
    assert_eq!(svg(&prj, 1), general);
    prj.standards.pins.clear();
    prj.standards.order.clear();
    assert_eq!(svg(&prj, 1), general);
}

#[test]
fn a_used_title_block_of_the_second_standard_is_listed() {
    let mut prj = demo_project();
    prj.standards.libraries.entry("acme".into()).or_default().title_block.push(block("Other", "x"));
    prj.standards.libraries.entry("client".into()).or_default().title_block.extend([block("Client", "x"), block("Unused", "x")]);
    prj.standards.order = vec!["acme".into(), "client".into()];
    // The symbols keep General alone, so that only the title blocks are named.
    prj.standards.kinds.insert("symbol".into(), Vec::new());
    assert!(messages(&prj).is_empty(), "no page uses one");
    // Chosen by the frame of a page only.
    let mut frame = openecraft_core::frame::of_page(&prj, 1);
    (frame.name, frame.title_block) = ("Framed".into(), "Client".into());
    openecraft_core::frame::set(&mut prj, frame).unwrap();
    prj.pages[1].frame = "Framed".into();
    let found = messages(&prj);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(["Title block", "Client", "client", "acme"].iter().all(|w| found[0].contains(w)), "{found:?}");
    prj.standards.pins.entry("title_block".into()).or_default().insert("Client".into(), "client".into());
    assert!(messages(&prj).is_empty(), "pinned on purpose");
}

/// A form that shows the columns `columns` only.
fn columns(columns: &[&str]) -> ReportForm {
    ReportForm { columns: columns.iter().map(|c| c.to_string()).collect(), ..Default::default() }
}

/// The columns a report page shows.
fn page_columns(prj: &Project, page: usize) -> Vec<String> {
    let an = openecraft_analysis::builtin_analysis(prj);
    openecraft_core::report_blocks::page_table(prj, &an, page).unwrap().headers.iter().map(|h| h.to_string()).collect()
}

#[test]
fn report_pages_take_the_forms_and_schemes_of_the_standards_without_a_change_of_the_page() {
    let (bom, devices) = (ReportId::from(ReportKind::BillOfMaterials), ReportId::from(ReportKind::DeviceList));
    let mut prj = demo_project();
    let mut page = |kind: ReportId, scheme: &str| {
        let id = prj.new_id();
        let mut page = Page::new(id, &format!("R{id}"), "Report", PageKind::Report(kind));
        page.report = Some(ReportPart { scheme: scheme.into(), ..Default::default() });
        prj.pages.push(page);
        prj.pages.len() - 1
    };
    let (list, compact_bom, compact_devices) = (page(bom, ""), page(bom, "Compact"), page(devices, "Compact"));
    prj.standards.kinds.insert("symbol".into(), Vec::new());
    let scheme = |kind, names: &[&str]| ReportScheme { name: "Compact".into(), kind, form: columns(names) };
    prj.forms.schemes = vec![scheme(bom, &["Qty"]), scheme(devices, &["Device tag", "Main function"])];
    let general = [list, compact_bom, compact_devices].map(|i| page_columns(&prj, i));
    assert!(general[0].len() > 2);

    let acme = prj.standards.libraries.entry("acme".into()).or_default();
    acme.report_form.insert(bom, columns(&["Part number", "Qty"]));
    acme.report_scheme.push(scheme(devices, &["Device tag"]));
    prj.standards.order = vec!["acme".into()];
    let pages = prj.pages.clone();
    let of_acme = [list, compact_bom, compact_devices].map(|i| page_columns(&prj, i));
    assert_eq!(of_acme[0].len(), 2, "{of_acme:?}");
    assert_eq!(of_acme[1], general[1], "the scheme Compact of the other report is another one");
    assert_eq!((of_acme[2].len(), general[2].len()), (1, 2));
    assert_eq!(prj.pages, pages);
    assert!(messages(&prj).is_empty(), "ACME is the first of the list");

    // Behind another standard that has forms and schemes, they are listed.
    let client = prj.standards.libraries.entry("client".into()).or_default();
    client.report_form.insert(ReportId::new("cable_list"), columns(&[]));
    client.report_scheme.push(ReportScheme { name: "Other".into(), kind: bom, form: columns(&[]) });
    prj.standards.order.insert(0, "client".into());
    let found = messages(&prj);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.iter().any(|m| m.contains("bill_of_materials") && !m.contains('/')) && found.iter().any(|m| m.contains("device_list/Compact")), "{found:?}");

    prj.standards.order.clear();
    assert_eq!([list, compact_bom, compact_devices].map(|i| page_columns(&prj, i)), general);
}

#[test]
fn a_definition_of_a_standard_is_a_report_and_the_built_in_ones_keep_their_names() {
    use openecraft_core::forms::ReportDef;
    let def = |name: &str, title: &str| ReportDef { name: name.into(), title: title.into(), ..Default::default() };
    let mut prj = demo_project();
    prj.forms.report_defs.push(def("both", "General"));
    prj.standards.libraries.entry("acme".into()).or_default().report_definition.extend([def("both", "ACME"), def("acme_only", "ACME"), def("device_list", "ACME")]);
    let titles = |prj: &Project| {
        let an = openecraft_analysis::builtin_analysis(prj);
        let of = |name: &str| an.reports().iter().find(|r| r.name == name).map(|r| r.title.to_string());
        (of("both"), of("acme_only"), of("device_list"))
    };
    let device_list = titles(&prj).2;
    assert_ne!(device_list.as_deref(), Some("ACME"));
    assert_eq!(titles(&prj), (Some("General".into()), None, device_list.clone()));
    prj.standards.order = vec!["acme".into()];
    assert_eq!(titles(&prj), (Some("ACME".into()), Some("ACME".into()), device_list));
}

/// The pages, the reports and the messages of the checks.
fn shown(prj: &Project) -> (Vec<String>, Vec<String>, Vec<String>) {
    let an = openecraft_analysis::checked_analysis(prj);
    let pages = (0..prj.pages.len()).map(|i| openecraft_core::svg::page_svg_with(prj, &an, i)).collect();
    let reports = an.reports().iter().map(|r| format!("{} {:?}", r.name, an.report(prj, openecraft_core::model::ReportId::new(&r.name)))).collect();
    (pages, reports, an.issues.iter().map(|i| format!("{:?} {:?} {}", i.severity, i.target, i.message())).collect())
}

#[test]
fn a_list_changes_nothing_while_no_standard_holds_an_item() {
    let mut prj = demo_project();
    prj.forms.title_blocks.push(block("Client", "OF GENERAL"));
    prj.forms.default_title_block = "Client".into();
    let before = shown(&prj);
    prj.standards.order = vec!["acme".into()];
    prj.standards.kinds.insert("title_block".into(), vec!["client".into()]);
    prj.standards.pins.entry("title_block".into()).or_default().insert("Client".into(), "client".into());
    let text = serde_json::to_string(&prj).unwrap();
    let opened: Project = serde_json::from_str(&text).unwrap();
    assert_eq!(shown(&opened), before);
}
