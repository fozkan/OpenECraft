use super::*;
use crate::model::page_types::PageType;
use crate::model::{Page, PageKind};

#[test]
fn the_view_of_a_component_keeps_which_pages_are_analysed() {
    let mut prj = Project::default();
    prj.page_types.push(PageType { key: "draft".into(), base: "schematic".into(), ..Default::default() });
    prj.pages = vec![Page::new(1, "1", "", PageKind::Schematic), Page::new(2, "2", "", PageKind::Schematic)].into();
    prj.pages[1].type_key = "draft".into();
    let v = view(&prj, 0, &[], &BTreeSet::new());
    assert_eq!(v.pages.iter().map(|p| v.analysed(p)).collect::<Vec<_>>(), [true, false]);
}

/// A route of the key `key` between two ends in the enclosure `e`.
fn job(key: &str, e: usize) -> Job {
    let end = || super::super::End { enclosure: Some(e), ..Default::default() };
    Job {
        kind: RouteKind::Wire,
        key: key.into(),
        label: key.into(),
        class: crate::model::routing3d::Class::Control,
        ends: [end(), end()],
        diameter: 2.0,
        shielded: false,
        wire: None,
        fixed: None,
        extra: 0.0,
        bend: 0.0,
        straight: [0.0; 2],
        set_length: 0.0,
        target: None,
        laying: crate::model::routing3d::Laying::Surface,
        core: None,
        steps: Vec::new(),
        crossing: Vec::new(),
        crossed: Default::default(),
    }
}

/// A route that runs beside one route and further on beside another one in another component is laid with both, and
/// the view of its component keeps how both are laid (#1688).
#[test]
fn a_route_is_laid_with_every_route_it_runs_beside() {
    use super::super::{RouteRule, RouteStep, RuleTarget};
    use crate::model::routing3d::{Beside, ControlPoint};
    let mut prj = Project::default();
    for name in ["+CAB1", "+CAB2", "+CAB3"] {
        let e = panel::new_enclosure(&mut prj, "", name);
        prj.layout.enclosures.push(e);
    }
    let (lead, first, second, other) = ("-K1:2|-X1:1", "-K1:4|-X1:2", "-K2:6|-X2:3", "-K3:1|-X3:1");
    let jobs = [job(lead, 0), job(first, 0), job(second, 1), job(other, 2)];
    let (apart, _) = components(&prj, &jobs);
    assert!(apart[1] != apart[2] && apart[2] != apart[3], "{apart:?}");
    let point = |e: usize| RouteStep::Point { point: ControlPoint { enclosure: prj.layout.enclosures[e].id, ..Default::default() } };
    let beside = |route: &str| RouteStep::Beside { beside: Beside { route: route.into(), from: None, to: None } };
    let rule = |id: u64, key: &str, steps: Vec<RouteStep>| RouteRule { id, applies_to: RuleTarget::Route(key.into()), steps, slant_end: false, auto_end: false };
    let rules = vec![rule(101, lead, vec![point(0)]), rule(102, second, vec![point(1)]), rule(103, first, vec![beside(lead), beside(second)]), rule(104, other, vec![point(2)])];
    prj.layout.route_rules = rules;
    let (of_job, of_enclosure) = components(&prj, &jobs);
    assert!(of_job[0] == of_job[1] && of_job[1] == of_job[2], "{of_job:?}");
    assert!(of_job[3] != of_job[1], "{of_job:?}");
    // The view for the follower alone holds the rules of both routes it runs beside, not that of the other one.
    let v = view(&prj, of_job[1], &of_enclosure, &BTreeSet::from([first]));
    let kept: BTreeSet<&str> = v.layout.route_rules.iter().filter_map(|r| r.route()).map(|k| k.as_str()).collect();
    assert_eq!(kept, BTreeSet::from([lead, first, second]));
}
