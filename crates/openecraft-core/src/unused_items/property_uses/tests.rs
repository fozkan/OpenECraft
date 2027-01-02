use super::*;
use crate::functions::FunctionDef;
use crate::model::comparison::{Compared, ComparisonScheme, KindRule, MatchKey};
use crate::model::forms::{ReportColumn, ReportDef, ReportRoot, ViewDef};
use crate::model::revision::{Revision, Snapshot};
use crate::model::{Cable, PlacedProp, SymbolInst, TextItem};
use crate::parts::Part;
use crate::props::Scheme;
use std::sync::Arc;

/// A project with a motor, a cable, a part and user properties of the keys.
fn with(keys: &[&str]) -> Project {
    use ObjectClass::{Cable as OfCable, Device, Function, Page, Project as OfProject};
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 10, sym: "motor3".into(), tag: "-M1".into(), ..Default::default() });
    prj.devices.insert("-M1".into(), Default::default());
    prj.cables.push(Cable { id: 20, tag: "-W1".into(), ..Default::default() });
    prj.parts.push(Part { number: "P1".into(), ..Default::default() });
    prj.sync_device_ids();
    for key in keys {
        let d = PropDef { key: (*key).into(), name: format!("Name of {key}"), class: Device, kinds: vec![OfProject, Page, Device, Function, OfCable], ..Default::default() };
        properties::define(&mut prj, d).unwrap();
    }
    prj
}

fn places_of(prj: &Project, key: &str) -> Vec<(&'static str, String)> {
    property_uses(prj).unwrap()[key].iter().map(|u| (u.kind(), u.name.clone())).collect()
}

#[test]
fn a_value_counts_once_for_every_object_that_has_it() {
    let mut prj = with(&["user.qzone", "user.spare"]);
    let page = prj.pages[0].id;
    for o in [Object::Project, Object::Page(page), Object::Function(10), Object::Device("-M1".into()), Object::Cable("-W1".into())] {
        properties::set(&mut prj, &o, "user.qzone", "A").unwrap();
    }
    // A text of it on the same object is no further use.
    prj.pages[0].symbols[0].props.push(PlacedProp { key: "user.qzone".into(), ..Default::default() });
    let uses = property_uses(&prj).unwrap();
    let found: Vec<&User> = uses["user.qzone"].iter().map(|u| &u.user).collect();
    let objects = [Object::Project, Object::Function(10), Object::Page(page), Object::Device("-M1".into()), Object::Cable("-W1".into())].map(User::Object);
    assert_eq!(found, objects.iter().collect::<Vec<_>>());
    assert_eq!(unused(&uses), ["user.spare"]);
}

/// Every place that can name a property keeps it, each by itself.
#[test]
fn what_only_names_a_property_uses_it() {
    type Change = fn(&mut Project);
    let cases: [(&str, Change); 14] = [
        ("page", |p| p.pages[0].texts.push(TextItem { text: "Zone {prop:qzone}".into(), ..Default::default() })),
        ("function", |p| p.pages[0].symbols[0].props.push(PlacedProp { key: "user.qzone".into(), ..Default::default() })),
        ("part", |p| p.parts[0].variant_rule = "qzone = \"A\"".into()),
        ("function_definition", |p| p.property_db.functions.push(FunctionDef { key: "user.f".into(), defaults: [("user.qzone".to_string(), "A".to_string())].into(), ..Default::default() })),
        ("property_scheme", |p| p.property_db.schemes.push(scheme())),
        ("property", |p| properties::define(p, PropDef { key: "user.label".into(), name: "Label".into(), format: crate::properties::FormatDef { text: "upper(qzone)".into(), ..Default::default() }, ..Default::default() }).unwrap()),
        ("report_definition", |p| p.forms.report_defs.push(ReportDef { name: "r".into(), root: ReportRoot::Device, columns: vec![ReportColumn { format: "qzone".into(), ..Default::default() }], ..Default::default() })),
        ("view_definition", |p| p.forms.view_defs.push(ViewDef { name: "v".into(), root: ReportRoot::Device, filter: "qzone = \"A\"".into(), working_section: true, ..Default::default() })),
        ("comparison_scheme", |p| {
            let rule = KindRule { kind: Compared::Device, keys: vec![MatchKey { format: "qzone".into(), within: false }], properties: Vec::new(), added_removed: true };
            p.comparison_schemes.push(ComparisonScheme { name: "c".into(), kinds: vec![rule], settings: false });
        }),
        ("standard", |p| p.standards.libraries.entry("acme".into()).or_default().property_scheme.push(scheme())),
        ("project_values", |p| properties::set_project_default(p, "user.qzone", "A").unwrap()),
        ("settings", |p| p.forms.stamp.draft = "{prop:user.qzone}".into()),
        ("page", |p| {
            let id = p.property_db.properties[0].id;
            p.pages[0].texts.push(TextItem { text: id.to_string(), ..Default::default() });
        }),
        ("revision", |p| {
            let mut page = crate::model::Page::new(7, "7", "", crate::model::PageKind::Schematic);
            page.texts.push(TextItem { text: "{prop:user.qzone}".into(), ..Default::default() });
            p.revisions.push(Revision { name: "A".into(), pages: Snapshot(Arc::new(vec![page].into())), ..Default::default() });
        }),
    ];
    for (kind, change) in cases {
        let mut prj = with(&["user.qzone"]);
        change(&mut prj);
        let places = places_of(&prj, "user.qzone");
        assert_eq!(places.iter().map(|p| p.0).collect::<Vec<_>>(), [kind], "{places:?}");
        let removed = remove_unused_properties(&mut prj).unwrap();
        assert!(!removed.contains(&"user.qzone".to_string()), "{kind}");
        if kind == "property" {
            // Its reader was unused and is gone now.
            continue;
        }
        let plan = super::super::plan(&prj, &|k| k == "property").unwrap();
        assert!(!plan.remove.get("property").is_some_and(|keys| keys.contains(&"user.qzone".to_string())), "{kind}: unused items agree");
    }
}

fn scheme() -> Scheme {
    Scheme { name: "Plate".into(), entries: vec![PlacedProp { key: "user.qzone".into(), ..Default::default() }], ..Default::default() }
}

#[test]
fn a_longer_key_and_the_definition_itself_are_no_use() {
    let mut prj = with(&["user.qzone", "user.qzone.net", "user.qzone-2", "user.qzone_3"]);
    for key in ["user.qzone.net", "user.qzone-2", "user.qzone_3"] {
        prj.pages[0].texts.push(TextItem { text: format!("{{prop:{key}}}"), ..Default::default() });
    }
    let uses = property_uses(&prj).unwrap();
    assert_eq!(unused(&uses), ["user.qzone"]);
    prj.pages[0].texts.push(TextItem { text: "{prop:user.qzone.net} {prop:user.qzone}".into(), ..Default::default() });
    assert!(unused(&property_uses(&prj).unwrap()).is_empty());
}

#[test]
fn exactly_the_unused_ones_go_and_one_they_read_goes_the_next_time() {
    let mut prj = with(&["user.kept", "user.spare", "user.read"]);
    let reader = PropDef { key: "user.reader".into(), name: "Reader".into(), format: crate::properties::FormatDef { text: "user.read".into(), ..Default::default() }, ..Default::default() };
    properties::define(&mut prj, reader).unwrap();
    properties::set(&mut prj, &Object::Device("-M1".into()), "user.kept", "A").unwrap();
    assert_eq!(remove_unused_properties(&mut prj).unwrap(), ["user.reader", "user.spare"]);
    assert_eq!(properties::get(&prj, &Object::Device("-M1".into()), "user.kept"), "A");
    assert_eq!(remove_unused_properties(&mut prj).unwrap(), ["user.read"]);
    assert!(remove_unused_properties(&mut prj).unwrap().is_empty());
}
