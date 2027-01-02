use super::*;
use openecraft_core::geom::p;
use openecraft_core::model::forms::{Form, FormLayout, ReportScheme, RowFilter};
use openecraft_core::symbols::Anchor;

fn found(prj: &Project) -> Vec<String> {
    problems(&contents(prj)).iter().map(|i| i.message()).collect()
}

fn text(t: &str) -> FormItem {
    FormItem::text(p(0.0, 0.0), t, 3.0, Anchor::Left)
}

fn scheme(kind: ReportKind, form: ReportForm) -> ReportScheme {
    ReportScheme { name: "Own".into(), kind: kind.into(), form }
}

/// The demo, the examples and all built-in title blocks name nothing that is missing.
#[test]
fn the_samples_and_the_built_in_title_blocks_give_no_message() {
    let none = Vec::<String>::new();
    let mut demo = openecraft_core::sample::demo_project();
    assert_eq!(found(&demo), none);
    demo.forms.title_blocks = forms::builtin();
    assert_eq!(found(&demo), none);
    for example in openecraft_core::sample::EXAMPLES {
        assert_eq!(found(&(example.build)()), none, "{}", example.key);
    }
}

/// A column a report has with data must be known without: else a form that names it would be reported.
#[test]
fn every_column_of_the_reports_of_the_samples_is_known_without_their_data() {
    let mut samples = vec![("demo", openecraft_core::sample::demo_project())];
    samples.extend(openecraft_core::sample::EXAMPLES.iter().map(|e| (e.key, (e.build)())));
    for (key, prj) in &samples {
        let full = crate::builtin_analysis(prj);
        let bare = contents(prj).prj;
        let an = crate::builtin_analysis(&bare);
        for r in full.reports() {
            let id = ReportId::new(&r.name);
            let known = possible_columns(&bare, &an, id).unwrap_or_else(|| panic!("{key}: the columns of {} are not known", r.name));
            for h in &full.report(prj, id).unwrap().headers {
                assert!(known.contains(h), "{key}: {} has the column {h} only with data", r.name);
            }
        }
    }
}

#[test]
fn placeholders_nothing_fills_in_are_reported_once() {
    let mut prj = Project::new_default();
    let items = vec![text("{project} {projekt} {{braces}}"), text("{projekt} {rev.2.name} {page.location} {prop:customer}")];
    prj.forms.title_blocks.push(Form { name: "Ours".into(), items });
    prj.forms.stamp.draft = "{date} {nobody}".into();
    assert_eq!(found(&prj), ["Title block Ours: nothing fills in the placeholder {projekt}", "Stamp: nothing fills in the placeholder {nobody}"]);
}

#[test]
fn columns_and_placeholders_a_report_does_not_have_are_reported() {
    let mut prj = Project::new_default();
    let layout = FormLayout {
        header: vec![text("{report} {Device tag}")],
        row: vec![text("{Device tag} {Terminal}")],
        ..Default::default()
    };
    // The manufacturer is a column once a part names one; the German title means the same column.
    let columns = ["Device tag", "Manufacturer", "Artikelnummer", "Nope"].map(String::from).to_vec();
    let filters = vec![RowFilter { column: "Nowhere".into(), ..Default::default() }];
    prj.forms.schemes.push(scheme(ReportKind::DeviceList, ReportForm { columns, filters, layout: Some(layout), ..Default::default() }));
    assert_eq!(
        found(&prj),
        [
            "Scheme Own of the report Device list: the report has no column Nope",
            "Scheme Own of the report Device list: the report has no column Nowhere",
            "Scheme Own of the report Device list: nothing fills in the placeholder {Device tag}",
            "Scheme Own of the report Device list: nothing fills in the placeholder {Terminal}",
        ]
    );
    prj.forms.schemes.clear();
    prj.forms.reports.insert(ReportKind::BillOfMaterials.into(), ReportForm { columns: vec!["Weight".into(), "Nope".into()], ..Default::default() });
    assert_eq!(found(&prj), ["Form of the report Bill of materials: the report has no column Nope"]);
}

#[test]
fn a_report_of_a_plugin_is_not_judged() {
    let mut prj = Project::new_default();
    prj.forms.schemes.push(ReportScheme { name: "Own".into(), kind: ReportId::new("of_a_plugin"), form: ReportForm { columns: vec!["Nope".into()], ..Default::default() } });
    assert_eq!(found(&prj), Vec::<String>::new());
}

#[test]
fn a_scheme_of_its_own_that_no_report_has_is_reported() {
    use openecraft_core::properties::{set, Object};
    let mut prj = openecraft_core::sample::demo_project();
    prj.forms.schemes.push(scheme(ReportKind::CableConnections, ReportForm::default()));
    set(&mut prj, &Object::Cable("-W1".into()), "cable.report_scheme", "Own").unwrap();
    assert_eq!(found(&prj), Vec::<String>::new());
    set(&mut prj, &Object::Cable("-W1".into()), "cable.report_scheme", "Gone").unwrap();
    assert_eq!(found(&prj), ["-W1: no report has a scheme Gone, so its pages take that of the report block"]);
}
