//! Library items found through the standards of the project (roadmap 3.6), as the pages, the reports and the checks
//! show them.

use openecraft_core::forms::{Form, FormItem};
use openecraft_core::geom::p;
use openecraft_core::model::standards::GENERAL;
use openecraft_core::model::Project;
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
