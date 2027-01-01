use super::*;
use crate::model::checks::CheckScheme;
use crate::model::comparison::ComparisonScheme;
use crate::model::revision_style::RevisionStyle;

fn project() -> Project {
    let mut prj = Project::default();
    prj.check_settings.schemes.push(CheckScheme { id: "c1".into(), name: "Handover".into(), ..Default::default() });
    prj.revision_marking.styles.push(RevisionStyle { name: "Red".into(), ..Default::default() });
    prj.comparison_schemes.push(ComparisonScheme { name: "By tag".into(), ..Default::default() });
    prj
}

fn bundle(prj: &Project, schemes: &[(&str, &str)]) -> WorkflowBundle {
    let schemes = schemes.iter().map(|(kind, name)| (kind.to_string(), prj.scheme_named(kind, name).unwrap())).collect();
    WorkflowBundle { name: "Supplier".into(), schemes, ..Default::default() }
}

#[test]
fn the_schemes_named_are_used_and_the_other_kinds_keep_theirs() {
    let mut prj = project();
    prj.scheme_bundles.comparison = prj.scheme_named("comparison_scheme", "By tag").unwrap().id;
    let b = bundle(&prj, &[("check_scheme", "Handover"), ("revision_style", "Red")]);
    prj.use_workflow_bundle(&b).unwrap();
    let used = |kind: &str| prj.scheme_in_use(kind);
    assert_eq!(used("check_scheme").as_deref(), Some("Handover"));
    assert_eq!(used("revision_style").as_deref(), Some("Red"));
    assert_eq!(used("comparison_scheme").as_deref(), Some("By tag"));
    assert_eq!(used("import_scheme"), None);
}

#[test]
fn a_renamed_scheme_is_found_by_its_id_and_a_missing_one_changes_nothing() {
    let mut prj = project();
    let b = bundle(&prj, &[("check_scheme", "Handover"), ("comparison_scheme", "By tag")]);
    let before = prj.clone();
    prj.comparison_schemes[0].name = "By name".into();
    prj.follow_library_ids(&before);
    prj.use_workflow_bundle(&b).unwrap();
    assert_eq!(prj.scheme_in_use("comparison_scheme").as_deref(), Some("By name"));
    let mut prj = before.clone();
    prj.comparison_schemes.clear();
    let gone = prj.clone();
    assert_eq!(prj.use_workflow_bundle(&b), Err(vec![("comparison_scheme".to_string(), "By tag".to_string())]));
    assert!(prj == gone);
}

/// A library sync that matches a scheme by its key keeps the project's ID: the bundle still finds it.
#[test]
fn a_scheme_with_another_id_is_found_by_its_name() {
    let mut prj = project();
    let mut b = bundle(&prj, &[("check_scheme", "Handover")]);
    b.schemes.get_mut("check_scheme").unwrap().id = "of the library".into();
    prj.use_workflow_bundle(&b).unwrap();
    assert_eq!(prj.check_settings.scheme_id, "c1");
    assert!(prj.scheme_named("check_scheme", "").is_none() && prj.scheme_named("rocket", "Handover").is_none());
}
