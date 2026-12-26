use super::*;
use crate::sample::demo_project;

fn section(name: &str, root: ReportRoot, filter: &str) -> ViewDef {
    ViewDef { name: name.into(), root, filter: filter.into(), working_section: true, ..Default::default() }
}

#[test]
fn a_section_selects_objects_by_its_filter_and_gives_their_pages() {
    let mut prj = demo_project();
    let every = members(&prj, &section("a", ReportRoot::Page, "")).unwrap();
    assert_eq!(every.pages(&prj), (0..prj.pages.len()).collect::<Vec<_>>());

    let k1 = members(&prj, &section("a", ReportRoot::Device, "device.tag = \"-K1\"")).unwrap();
    assert_eq!(k1, Members::Devices(BTreeSet::from(["-K1".to_string()])));
    let drawn: Vec<usize> = (0..prj.pages.len()).filter(|&i| prj.pages[i].symbols.iter().any(|s| s.tag == "-K1")).collect();
    assert!(!drawn.is_empty() && drawn.len() < prj.pages.len());
    assert_eq!(k1.pages(&prj), drawn);

    let cables = members(&prj, &section("a", ReportRoot::Cable, "")).unwrap();
    assert_eq!(cables.len(), prj.cables.len());
    assert!(!cables.pages(&prj).is_empty());

    // The section follows the data.
    let page = section("a", ReportRoot::Page, "page.description = \"Moved\"");
    assert!(members(&prj, &page).unwrap().is_empty());
    prj.pages[1].description = "Moved".into();
    assert_eq!(members(&prj, &page).unwrap().pages(&prj), [1]);
}

#[test]
fn a_filter_that_fails_or_a_kind_no_section_has_is_an_error() {
    let prj = demo_project();
    let error = members(&prj, &section("mine", ReportRoot::Device, "device.no_such_property")).unwrap_err();
    assert!(error.contains("mine") && error.contains("no_such_property"), "{error}");
    assert!(check(&section("a", ReportRoot::Device, "device.tag &")).is_err());
    assert_eq!(check(&section("a", ReportRoot::Part, "")).unwrap_err(), "A working section selects pages, devices or cables");
}

#[test]
fn sections_of_one_and_of_two_kinds_overlap_in_the_objects_both_hold() {
    let prj = demo_project();
    let of = |root, filter: &str| members(&prj, &section("a", root, filter)).unwrap();
    let (pages, k1, cables) = (of(ReportRoot::Page, ""), of(ReportRoot::Device, "device.tag = \"-K1\""), of(ReportRoot::Cable, ""));
    assert_eq!(k1.overlap(&prj, &of(ReportRoot::Device, "")), 1);
    assert_eq!((pages.overlap(&prj, &k1), k1.overlap(&prj, &pages)), (1, 1));
    assert_eq!((cables.overlap(&prj, &k1), k1.overlap(&prj, &cables)), (0, 0));
    assert_eq!(pages.overlap(&prj, &pages), prj.pages.len());
}

#[test]
fn a_grouped_report_definition_of_a_standard_gathers_objects_too() {
    let mut prj = demo_project();
    let grouped = crate::forms::ReportDef { name: "by_type".into(), root: ReportRoot::Device, groups: vec!["device.type".into()], ..Default::default() };
    let id = ReportId::new("by_type");
    prj.standards.libraries.entry("acme".into()).or_default().report_definition.push(grouped);
    assert!(!gathers(&prj, id), "a standard the project does not use");
    prj.standards.order = vec!["acme".into()];
    assert!(gathers(&prj, id));
}
