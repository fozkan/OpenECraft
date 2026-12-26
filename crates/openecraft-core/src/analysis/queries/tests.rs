use super::*;
use crate::analysis::Analysis;
use crate::field::{Node, Place, Segment, SegmentKind};

fn conns_of(prj: &Project) -> Vec<Connection> {
    let (nl, open) = (crate::netlist::Netlist::build(prj, true), crate::netlist::Netlist::build(prj, false));
    crate::netlist::connections(prj, &nl, &open)
}

fn all() -> Vec<(String, Project)> {
    let mut all = vec![("demo".to_string(), crate::sample::demo_project())];
    all.extend(crate::sample::EXAMPLES.iter().map(|e| (e.key.to_string(), (e.build)())));
    all
}

fn example(key: &str) -> Project {
    (crate::sample::EXAMPLES.iter().find(|e| e.key == key).unwrap().build)()
}

/// What the queries give for `prj`, against what the legacy functions give.
fn assert_same(q: &mut PanelQueries, prj: &Project, what: &str) {
    assert_queries(q, prj, what);
    assert_analysis(q, prj, what);
}

fn assert_queries(q: &mut PanelQueries, prj: &Project, what: &str) {
    assert_changed(q, prj, None, what);
}

fn assert_changed(q: &mut PanelQueries, prj: &Project, changes: Option<&ChangeSet>, what: &str) {
    let conns = conns_of(prj);
    q.sync_changed(prj, &Arc::new(conns.clone()), changes);
    let (wiring, open) = panel::virtual_wiring(prj, &conns);
    let (qw, qo) = q.wiring(prj, &conns);
    assert!(qw == wiring, "{what}: wiring");
    assert!(qo == open, "{what}: open wires");
    assert!(q.ends(prj, &conns) == Ends::new(prj, &conns), "{what}: ends");
    assert!(q.field(prj, &conns) == field::plan(prj, &conns), "{what}: field plan");
    assert!(q.changes(prj) == crate::revision::pending(prj), "{what}: revision changes");
    let weights: Vec<_> = prj.layout.enclosures.iter().map(|e| panel::enclosure_weight(prj, e)).collect();
    assert!(q.weights(prj) == weights, "{what}: weights");
}

/// The ducts as the analysis gives them, after the 3D routing changed the wires (slow).
fn assert_analysis(q: &mut PanelQueries, prj: &Project, what: &str) {
    let a = Analysis::build(prj);
    let contents = crate::routing3d::duct_contents(prj, &a.routing);
    assert!(q.duct_fill(prj, &a.wiring, &contents) == panel::duct_fill(prj, &a.wiring, &contents), "{what}: duct fill");
    assert!(a.duct_fill == panel::duct_fill(prj, &a.wiring, &contents), "{what}: analysis duct fill");
    assert!(a.ends == Ends::new(prj, &a.connections), "{what}: analysis ends");
}

#[test]
fn the_queries_give_what_the_legacy_functions_give() {
    for (key, prj) in all() {
        assert_same(&mut PanelQueries::default(), &prj, &key);
    }
}

#[test]
fn overfull_ducts_send_every_line_up_through_the_second_pass() {
    for key in ["cabinet_lineup", "electrical_room", "plant_buildings"] {
        let mut prj = example(key);
        prj.layout.duct_fill_limit = 0.001;
        let conns = conns_of(&prj);
        assert!(panel::virtual_wiring(&prj, &conns).0.iter().any(|_| true));
        let mut q = PanelQueries::default();
        assert_queries(&mut q, &prj, key);
        assert!(q.recomputed("rerouted") > 0, "{key}: the second pass ran");
    }
}

#[test]
fn a_field_network_is_planned_as_the_legacy_function_does() {
    let mut prj = crate::sample::demo_project();
    let node = |prj: &mut Project, name: &str, x: f32, z: f32| {
        let id = prj.new_id();
        prj.field.nodes.push(Node { id, name: name.into(), x, y: 0.0, z });
        id
    };
    let (cab, motor) = (node(&mut prj, "CAB", 0.0, 0.0), node(&mut prj, "M", 10.0, 2.0));
    let id = prj.new_id();
    prj.field.segments.push(Segment { id, name: "T1".into(), a: cab, b: motor, kind: SegmentKind::Tray, ..Default::default() });
    prj.field.places.push(Place { tag: "+CAB1".into(), node: cab, drop: 0.0, ..Default::default() });
    prj.field.places.push(Place { tag: "-M1".into(), node: motor, drop: 1.0, ..Default::default() });
    let mut q = PanelQueries::default();
    assert_queries(&mut q, &prj, "field");
    let conns = conns_of(&prj);
    assert!(q.field(&prj, &conns).cable("-W1").is_some_and(|c| c.routed()));
}

#[test]
fn an_edit_that_leaves_the_connections_and_symbols_alone_computes_nothing_again() {
    let mut prj = example("electrical_room");
    let mut q = PanelQueries::default();
    assert_queries(&mut q, &prj, "before");
    let names = ["wiring_of", "wiring", "ends", "field_plan", "pending", "placed"];
    let before = names.map(|n| q.recomputed(n));

    prj.pages[0].name.push_str(" (edited)");
    assert_queries(&mut q, &prj, "renamed page");
    assert_eq!(names.map(|n| q.recomputed(n)), before, "nothing computed again");

    // A symbol moved: its geometry is not an input of the wiring.
    let page = prj.pages.iter().position(|p| !p.symbols.is_empty()).unwrap();
    prj.pages[page].symbols[0].pos.x += 10.0;
    assert_queries(&mut q, &prj, "moved symbol");
    assert_eq!(names.map(|n| q.recomputed(n)), before, "nothing computed again");

    // A new object bumps `next_id` and nothing else the wiring reads.
    prj.new_id();
    assert_queries(&mut q, &prj, "new id");
    assert_eq!(names.map(|n| q.recomputed(n)), before, "nothing computed again");
}

#[test]
fn moving_an_item_runs_the_wiring_and_ducts_of_its_line_up_only() {
    let mut prj = example("building_services");
    let mut q = PanelQueries::default();
    let ducts_of = |q: &mut PanelQueries, prj: &Project| {
        assert_queries(q, prj, "ducts");
        let wiring = panel::virtual_wiring(prj, &conns_of(prj)).0;
        assert!(q.duct_fill(prj, &wiring, &[]) == panel::duct_fill(prj, &wiring, &[]));
        wiring
    };
    let routed = ducts_of(&mut q, &prj);
    let (wiring, ducts) = (q.recomputed("wiring_of"), q.recomputed("duct_fill"));
    assert!(wiring > 2 && ducts > 2, "{wiring} line-ups, {ducts} enclosures");

    let ei = routed[0].enclosure;
    let item = prj.layout.enclosures[ei].items.iter().position(|i| i.kind == ItemKind::Device).unwrap();
    prj.layout.enclosures[ei].items[item].x += 20.0;
    ducts_of(&mut q, &prj);
    let (moved_wiring, moved_ducts) = (q.recomputed("wiring_of") - wiring, q.recomputed("duct_fill") - ducts);
    assert!(moved_wiring >= 1, "the wiring of the enclosure runs again");
    assert_eq!(moved_wiring, 1, "{moved_wiring} of {wiring}: the wiring of its line-up only");
    assert!(moved_ducts <= 1, "{moved_ducts} of {ducts}: the ducts of its enclosure only");
}

#[test]
fn a_routing_path_wires_its_line_up_only() {
    use crate::panel::EnclosureExt;
    let mut prj = example("building_services");
    let mut q = PanelQueries::default();
    assert_queries(&mut q, &prj, "before");
    let first = q.wiring(&prj, &conns_of(&prj));
    let runs = q.recomputed("wiring_of");
    let ei = first.0.iter().find(|w| w.route.via_ducts).unwrap().enclosure;
    let id = prj.new_id();
    let e = &mut prj.layout.enclosures[ei];
    let points = [crate::geom::p(100.0, 0.0), crate::geom::p(100.0, e.plate_size().1)].map(|at| e.plate_point(at, 30.0)).to_vec();
    e.paths.push(crate::routing3d::RoutingPath { id, points, width: 40.0, ..Default::default() });
    for (n, closed) in [(1, false), (2, true)] {
        prj.layout.enclosures[ei].paths[0].closed = closed;
        assert_queries(&mut q, &prj, "path");
        assert_eq!(q.recomputed("wiring_of") - runs, n, "the wiring of its line-up only");
    }
    assert!(q.wiring(&prj, &conns_of(&prj)) == first, "closed it changes nothing");
}

#[test]
fn a_routing_rule_wires_its_line_up_only() {
    use crate::routing3d::{wire_key, RouteRule, RouteStep, RuleTarget, Take};
    let mut prj = example("building_services");
    let mut q = PanelQueries::default();
    assert_queries(&mut q, &prj, "before");
    let first = q.wiring(&prj, &conns_of(&prj));
    let runs = q.recomputed("wiring_of");
    let w = first.0.iter().find(|w| w.route.runs.len() > 1 && w.cable.is_empty() && w.legs.is_empty()).unwrap();
    let steps = vec![RouteStep::Object { take: Take::Through, object: w.route.runs[0].duct }];
    let id = prj.new_id();
    prj.layout.route_rules.push(RouteRule { id, applies_to: RuleTarget::Route(wire_key(w).into()), steps, ..Default::default() });
    assert_queries(&mut q, &prj, "rule");
    assert_eq!(q.recomputed("wiring_of") - runs, 1, "the wiring of its line-up only");
    let ruled = q.wiring(&prj, &conns_of(&prj));
    let now = ruled.0.iter().find(|x| x.key() == w.key()).unwrap();
    assert!(now.ruled.led && now.route.runs == w.route.runs, "through the duct it takes anyway");
    // The second pass, after a duct got overfull, follows the rules too.
    prj.layout.duct_fill_limit = 0.001;
    assert_queries(&mut q, &prj, "overfull");
    let again = q.wiring(&prj, &conns_of(&prj));
    assert!(again.0.iter().find(|x| x.key() == w.key()).unwrap().route.runs.iter().any(|r| r.duct == w.route.runs[0].duct));
}

/// The network of two halls, a cable from end to end in each: a tray and a longer ladder side by side.
fn two_halls() -> (Project, [String; 2]) {
    let mut prj = example("building_services");
    let conns = conns_of(&prj);
    let mut halls: Vec<(String, [String; 2])> = Vec::new();
    for c in &prj.cables {
        let cores: Vec<&Connection> = conns.iter().filter(|x| x.cable == c.tag).collect();
        let Some((a, b)) = crate::routing3d::cable_end_tags(&prj, c, &cores) else { continue };
        if a != b && halls.len() < 2 && halls.iter().flat_map(|h| &h.1).all(|t| *t != a && *t != b) {
            halls.push((c.tag.clone(), [a, b]));
        }
    }
    let tags = [halls[0].0.clone(), halls[1].0.clone()];
    for (k, (_, ends)) in halls.into_iter().enumerate() {
        let nodes = [0.0, 10.0].map(|x| {
            let id = prj.new_id();
            prj.field.nodes.push(Node { id, x, y: 100.0 * k as f32, ..Default::default() });
            id
        });
        for (kind, length) in [(SegmentKind::Tray, 0.0), (SegmentKind::Ladder, 30.0)] {
            let id = prj.new_id();
            prj.field.segments.push(Segment { id, a: nodes[0], b: nodes[1], kind, length, ..Default::default() });
        }
        prj.field.places.extend(ends.into_iter().zip(nodes).map(|(tag, node)| Place { tag, node, ..Default::default() }));
    }
    (prj, tags)
}

#[test]
fn an_edit_in_one_hall_lays_the_cables_of_that_hall_only() {
    let (mut prj, [near, far]) = two_halls();
    let mut q = PanelQueries::default();
    let plan = |q: &mut PanelQueries, prj: &Project, what: &str| {
        let conns = conns_of(prj);
        q.sync(prj, &conns);
        let p = q.field(prj, &conns);
        assert!(p == field::plan(prj, &conns), "{what}");
        (p, q.recomputed("field_routes"))
    };
    let (first, runs) = plan(&mut q, &prj, "before");
    let segments: Vec<u64> = prj.field.segments.iter().map(|s| s.id).collect();
    assert_eq!([&near, &far].map(|c| first.cable(c).unwrap().segments.clone()), [vec![segments[0]], vec![segments[2]]]);
    assert_eq!((runs, first.islands), (2, 2));

    // A node moved, a segment closed and the closed one opened again: one hall each time.
    let place = prj.field.nodes[0].x;
    prj.field.nodes[0].x = -5.0;
    let (moved, runs) = plan(&mut q, &prj, "moved node");
    assert_eq!((runs, moved.cable(&near).unwrap().network), (3, 15.0));
    prj.field.nodes[0].x = place;
    prj.field.segments[0].closed = true;
    let (closed, runs) = plan(&mut q, &prj, "closed segment");
    assert_eq!((runs, &closed.cable(&near).unwrap().segments), (4, &vec![segments[1]]));
    assert_eq!(closed.segment(segments[0]), None, "the fill follows");
    assert_eq!(closed.cable(&far), first.cable(&far));
    prj.field.segments[0].closed = false;
    let (opened, runs) = plan(&mut q, &prj, "opened segment");
    assert!(runs == 5 && opened == first);

    // Names, the length into a device and what is no way lay nothing again.
    prj.field.segments[0].name = "T1".into();
    prj.field.places[0].drop = 3.0;
    let (longer, runs) = plan(&mut q, &prj, "name and drop");
    assert_eq!((runs, longer.cable(&near).unwrap().length), (5, first.cable(&near).unwrap().length + 3.0));

    // The rows of the devices at the ends are not read.
    let jobs = q.recomputed("field_jobs");
    prj.devices.values_mut().for_each(|d| d.parts.push(Default::default()));
    assert_eq!((plan(&mut q, &prj, "parts of the devices").1, q.recomputed("field_jobs")), (5, jobs));

    // The diameter of a cable is.
    let i = prj.cables.iter().position(|c| c.tag == near).unwrap();
    let diameter = std::mem::replace(&mut prj.cables[i].diameter, 77.0);
    let (thick, runs) = plan(&mut q, &prj, "diameter");
    assert_eq!((runs, thick.cable(&near).unwrap().diameter), (6, 77.0));
    prj.cables[i].diameter = diameter;
    assert_eq!(plan(&mut q, &prj, "diameter back").1, 7);

    // Joined by a segment the halls are one part, laid together.
    let id = prj.new_id();
    let (a, b) = (prj.field.nodes[0].id, prj.field.nodes[2].id);
    prj.field.segments.push(Segment { id, a, b, ..Default::default() });
    let (joined, runs) = plan(&mut q, &prj, "joined halls");
    assert_eq!((runs, joined.islands), (8, 1));
}

#[test]
fn swapping_a_part_weighs_its_enclosure_again() {
    let mut prj = example("cabinet_lineup");
    let mut q = PanelQueries::default();
    assert_queries(&mut q, &prj, "before");
    let (ei, tag) = prj.layout.enclosures.iter().enumerate().find_map(|(ei, e)| e.items.iter().find(|i| i.kind == ItemKind::Device && prj.devices.get(&i.tag).is_some_and(|d| d.parts.len() == 1)).map(|i| (ei, i.tag.clone()))).unwrap();
    let before = q.weights(&prj)[ei].total();
    let runs = q.recomputed("enclosure_weight");

    prj.pages[0].name.push_str(" (edited)");
    assert_queries(&mut q, &prj, "renamed page");
    assert_eq!(q.recomputed("enclosure_weight"), runs, "nothing weighed again");

    let old = panel::part_by_number(&prj, &prj.devices[&tag].parts[0].number).map_or(0.0, |p| p.weight);
    prj.parts.push(crate::parts::Part { number: "HEAVY".into(), weight: old + 25.0, ..Default::default() });
    prj.devices.get_mut(&tag).unwrap().parts[0].number = "HEAVY".into();
    assert_queries(&mut q, &prj, "swapped part");
    assert!(q.recomputed("enclosure_weight") > runs, "weighed again");
    let after = q.weights(&prj)[ei].total();
    assert!((after - before - 25.0).abs() < 1e-3, "{before} kg, then {after} kg");
}

#[test]
fn a_released_revision_makes_the_changes_depend_on_the_pages() {
    let mut prj = example("engineering_workflow");
    let mut q = PanelQueries::default();
    assert_queries(&mut q, &prj, "workflow");
    assert!(!q.changes(&prj).is_empty());
    prj.pages[2].name.push('x');
    assert_queries(&mut q, &prj, "edited");
}

#[test]
fn changes_marked_since_a_draft_follow_the_pages_without_a_released_revision() {
    let mut prj = crate::sample::demo_project();
    crate::revision::create(&mut prj, "A", "2026-12-18", "ann", "first", false);
    let mut q = PanelQueries::default();
    assert_queries(&mut q, &prj, "released");
    // The release of A undone: no revision is released, the changes are marked since the draft A.
    prj.revisions[0].state = crate::revision::State::Draft;
    prj.revision_marking.since = "A".into();
    prj.pages[0].name.push('x');
    assert!(!crate::revision::pending(&prj).is_empty());
    assert_queries(&mut q, &prj, "since the draft");
}

#[test]
fn a_general_rule_wires_the_line_ups_with_what_it_names() {
    use crate::routing3d::{RouteRule, RouteStep, RuleTarget, Take};
    let mut prj = example("building_services");
    let mut q = PanelQueries::default();
    assert_queries(&mut q, &prj, "before");
    let first = q.wiring(&prj, &conns_of(&prj));
    let w = first.0.iter().find(|w| w.route.runs.len() > 1 && w.cable.is_empty() && w.legs.is_empty() && !w.potential.is_empty()).unwrap();
    let steps = vec![RouteStep::Object { take: Take::Avoid, object: w.route.runs[1].duct }];
    let id = prj.new_id();
    prj.layout.route_rules.push(RouteRule { id, applies_to: RuleTarget::Potential("no such potential".into()), steps, ..Default::default() });
    let runs = q.recomputed("wiring_of");
    assert_queries(&mut q, &prj, "a rule for nothing");
    assert_eq!(q.recomputed("wiring_of"), runs, "no line-up is wired again");
    for target in [RuleTarget::Potential(w.potential.clone()), RuleTarget::Class(panel::network::class_of_net(&prj, &w.net)), RuleTarget::Wires, RuleTarget::Cables] {
        prj.layout.route_rules[0].applies_to = target;
        assert_queries(&mut q, &prj, "a general rule");
    }
}

/// `prj` becomes `after`, synced with what differs between them, against the legacy functions.
fn assert_becomes(q: &mut PanelQueries, prj: &mut Project, after: Project, what: &str) {
    let changes = ChangeSet::of_patch(&crate::engine::Patch::between(prj, &after).unwrap());
    *prj = after;
    assert_changed(q, prj, Some(&changes), what);
}

/// A device that stands in one enclosure only and the index of it.
fn device_of_one_enclosure(prj: &Project) -> (usize, String) {
    let stands = |tag: &str| prj.layout.enclosures.iter().filter(|e| e.items.iter().any(|i| i.kind == ItemKind::Device && i.tag == tag)).count();
    prj.layout.enclosures.iter().enumerate().find_map(|(ei, e)| e.items.iter().find(|i| i.kind == ItemKind::Device && stands(&i.tag) == 1 && prj.devices.get(&i.tag).is_some_and(|d| !d.parts.is_empty())).map(|i| (ei, i.tag.clone()))).unwrap()
}

#[test]
fn a_device_edit_runs_the_queries_of_its_enclosure_only() {
    let mut prj = example("building_services");
    assert!(prj.layout.enclosures.len() > 2);
    let (_, tag) = device_of_one_enclosure(&prj);
    let mut q = PanelQueries::default();
    assert_queries(&mut q, &prj, "before");
    let names = ["placed", "ends", "rules_of", "field_jobs", "wiring_of", "enclosure_weight"];
    let ran = names.map(|n| q.recomputed(n));

    let mut after = prj.clone();
    after.devices.get_mut(&tag).unwrap().description.push('x');
    assert_becomes(&mut q, &mut prj, after, "description");
    assert_eq!(names.map(|n| q.recomputed(n)), ran, "no query reads the description");

    let mut after = prj.clone();
    let parts = &mut after.devices.get_mut(&tag).unwrap().parts;
    parts.push(parts[0].clone());
    assert_becomes(&mut q, &mut prj, after, "part");
    let now = names.map(|n| q.recomputed(n));
    assert_eq!(now[..4], ran[..4], "nothing of the whole project");
    assert!(now[4] - ran[4] <= 1, "its line-up at most");
    assert_eq!(now[5] - ran[5], 1, "its enclosure weighed");
}

/// An edit with what it is.
type Edit = (&'static str, fn(&mut Project));

#[test]
fn an_edit_of_what_the_panels_do_not_read_computes_nothing() {
    let mut prj = example("cabinet_lineup");
    let mut q = PanelQueries::default();
    assert_queries(&mut q, &prj, "before");
    let names = ["placed", "wiring_of", "wiring", "ends", "field_plan", "pending", "enclosure_weight"];
    let ran = names.map(|n| q.recomputed(n));
    let edits: [Edit; 3] = [("project description", |p| p.info.description.push('x')), ("wire colours shown", |p| p.wire_colors = !p.wire_colors), ("cable length", |p| p.cables.iter_mut().for_each(|c| c.length += 1.0))];
    for (what, edit) in edits {
        let mut after = prj.clone();
        edit(&mut after);
        assert_becomes(&mut q, &mut prj, after, what);
        assert_eq!(names.map(|n| q.recomputed(n)), ran, "{what}");
    }
}

/// The parts of a device placed part by part tell where its symbols are.
#[test]
fn a_part_that_places_its_symbols_wires_them() {
    let mut prj = crate::sample::demo_project();
    let (ei, base) = prj.layout.find_device("-K1").map(|(ei, it)| (ei, it.clone())).unwrap();
    let items = &mut prj.layout.enclosures[ei].items;
    items.retain(|i| i.id != base.id);
    items.push(PanelItem { single_part: true, ..base.clone() });
    let id = prj.new_id();
    prj.layout.enclosures[ei].items.push(PanelItem { id, single_part: true, x: base.x + 100.0, part: "SECOND.PART".into(), ..base.clone() });
    let part = panel::part_by_number(&prj, &base.part).unwrap().into_owned();
    prj.parts.push(crate::parts::Part { number: "SECOND.PART".into(), ..part });
    for s in prj.pages.iter_mut().flat_map(|p| &mut p.symbols).filter(|s| s.tag == "-K1") {
        s.values.insert("function.part_number".into(), "SECOND.PART".into());
    }
    let mut q = PanelQueries::default();
    assert_queries(&mut q, &prj, "part not in the row");
    let wires = |q: &PanelQueries, prj: &Project| q.wiring(prj, &[]).0.iter().filter(|w| [w.items.0, w.items.1].contains(&id)).count();
    assert_eq!(wires(&q, &prj), 0);
    let mut after = prj.clone();
    after.devices.get_mut("-K1").unwrap().parts.push(crate::parts::PartRef { number: "SECOND.PART".into(), count: 1, ..Default::default() });
    assert_becomes(&mut q, &mut prj, after, "part in the row");
    assert!(wires(&q, &prj) > 0, "wired to the second part");
}

/// The openings of the connection points are those of the parts in the rows, placed or not.
#[test]
fn the_depth_of_an_opening_follows_the_parts_of_the_device() {
    let mut prj = crate::sample::demo_project();
    let mut deep = panel::part_by_number(&prj, &prj.devices["-K1"].parts[0].number).unwrap().into_owned();
    deep.number = "DEEP".into();
    deep.connection_points = deep.connection_points_or_default().0;
    deep.connection_points.iter_mut().for_each(|c| c.depth = 11.0);
    prj.parts.push(deep);
    let mut q = PanelQueries::default();
    assert_queries(&mut q, &prj, "before");
    let before = q.ends(&prj, &[]);
    let mut after = prj.clone();
    after.devices.get_mut("-K1").unwrap().parts[0].number = "DEEP".into();
    assert_becomes(&mut q, &mut prj, after, "deep openings");
    assert!(q.ends(&prj, &[]) != before, "the depths are read");
}

/// A strip weighs its end brackets unless they are left to the parts list, and only the terminals of analysed pages.
#[test]
fn a_strip_weighs_what_its_row_and_its_pages_say() {
    let mut prj = crate::sample::demo_project();
    let on_pages = |prj: &Project, tag: &str| prj.pages.iter().flat_map(|p| &p.symbols).any(|s| s.tag == tag);
    let (ei, tag) = prj.layout.enclosures.iter().enumerate().find_map(|(ei, e)| e.items.iter().find(|i| i.kind == ItemKind::Device && i.terminal.is_empty() && on_pages(&prj, &i.tag) && crate::strips::is_strip(&prj, &i.tag)).map(|i| (ei, i.tag.clone()))).unwrap();
    for r in prj.devices[&tag].parts.clone() {
        let part = panel::part_by_number(&prj, &r.number).unwrap().into_owned();
        prj.parts.retain(|p| p.number != r.number);
        prj.parts.push(crate::parts::Part { weight: 1.0, ..part });
    }
    let mut q = PanelQueries::default();
    assert_queries(&mut q, &prj, "before");
    let before = q.weights(&prj)[ei].clone();
    let mut after = prj.clone();
    after.strips.entry(tag.clone()).or_default().spares += 3;
    assert_becomes(&mut q, &mut prj, after, "spare terminals");
    let spares = q.weights(&prj)[ei].clone();
    assert!(spares != before, "the row is read");
    let mut after = prj.clone();
    for p in after.pages.iter_mut().filter(|p| p.symbols.iter().any(|s| s.tag == tag)) {
        p.kind = crate::model::PageKind::Overview;
    }
    assert_becomes(&mut q, &mut prj, after, "overview pages");
    assert!(q.weights(&prj)[ei] != spares, "the kind of the page is read");
}

/// Of the property values the changes since a revision read those of the pages and their symbols, not those of the devices.
#[test]
fn a_value_of_a_symbol_is_a_change_of_its_page_and_one_of_a_device_is_none() {
    use crate::properties::{define, set, Object, ObjectClass, PropDef};
    let mut prj = crate::sample::demo_project();
    for (key, class) in [("user.fn", ObjectClass::Function), ("user.dev", ObjectClass::Device)] {
        define(&mut prj, PropDef { key: key.into(), name: key.into(), class, ..Default::default() }).unwrap();
    }
    prj.sync_device_ids();
    crate::revision::create(&mut prj, "A", "2026-12-24", "ann", "first", false);
    prj.revision_marking.since = "A".into();
    let mut q = PanelQueries::default();
    assert_queries(&mut q, &prj, "before");
    let (before, runs) = (q.changes(&prj), q.recomputed("pending"));
    let mut after = prj.clone();
    set(&mut after, &Object::Device("-K1".into()), "user.dev", "x").unwrap();
    assert!(after.property_rows != prj.property_rows);
    assert_becomes(&mut q, &mut prj, after, "value of a device");
    assert_eq!(q.recomputed("pending"), runs);
    let mut after = prj.clone();
    let id = after.pages.iter().flat_map(|p| &p.symbols).find(|s| s.tag == "-K1").unwrap().id;
    set(&mut after, &Object::Function(id), "user.fn", "x").unwrap();
    assert_becomes(&mut q, &mut prj, after, "value of a symbol");
    assert!(q.changes(&prj) != before, "the page changed");
}

/// Rows, strips, cables, items, enclosures and pages changed at random, some steps taken back.
#[test]
fn random_edits_give_what_the_legacy_functions_give() {
    for key in ["cabinet_lineup", "building_services", "electrical_room"] {
        let mut prj = example(key);
        // A device placed part by part, whose parts tell where its symbols are.
        let (ei, tag) = device_of_one_enclosure(&prj);
        prj.layout.enclosures[ei].items.iter_mut().filter(|i| i.tag == tag).for_each(|i| i.single_part = true);
        let mut q = PanelQueries::default();
        assert_queries(&mut q, &prj, key);
        let mut seed: u64 = 11;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n.max(1)
        };
        let mut undo = prj.clone();
        for step in 0..24 {
            let mut after = prj.clone();
            let kind = next(9);
            match kind {
                0 | 1 if !after.devices.is_empty() => {
                    let tag = if kind == 0 { tag.clone() } else { after.devices.keys().nth(next(after.devices.len())).unwrap().clone() };
                    let number = after.parts[next(after.parts.len())].number.clone();
                    let row = after.devices.entry(tag).or_default();
                    if next(2) == 0 {
                        row.parts.pop();
                    } else {
                        row.parts.push(crate::parts::PartRef { number, count: 1, ..Default::default() });
                    }
                }
                2 if !after.strips.is_empty() => {
                    let tag = after.strips.keys().nth(next(after.strips.len())).unwrap().clone();
                    after.strips.get_mut(&tag).unwrap().spares += 1;
                }
                3 if !after.cables.is_empty() => {
                    let i = next(after.cables.len());
                    after.cables[i].diameter += 1.0;
                }
                4 if after.pages.len() > 1 => {
                    after.pages.remove(next(prj.pages.len()));
                }
                5 if after.layout.enclosures.len() > 1 => {
                    after.layout.enclosures.remove(next(prj.layout.enclosures.len()));
                }
                6 | 7 => after = undo.clone(),
                _ => {
                    let ei = next(after.layout.enclosures.len());
                    if let Some(i) = after.layout.enclosures[ei].items.first_mut() {
                        i.x += 5.0;
                    }
                }
            }
            undo = prj.clone();
            assert_becomes(&mut q, &mut prj, after, &format!("{key}, step {step}, kind {kind}"));
        }
    }
}

#[test]
fn removed_pages_and_enclosures_take_their_inputs_and_results_along() {
    let mut prj = example("building_services");
    crate::revision::create(&mut prj, "A", "2026-12-24", "ann", "first", false);
    prj.revision_marking.since = "A".into();
    let run = |q: &mut PanelQueries, prj: &Project, what: &str| {
        assert_queries(q, prj, what);
        let wiring = panel::virtual_wiring(prj, &conns_of(prj)).0;
        q.duct_fill(prj, &wiring, &[]);
        q.entries()
    };
    let mut q = PanelQueries::default();
    let before = run(&mut q, &prj, "before");
    prj.pages.truncate(prj.pages.len() / 2);
    prj.layout.enclosures.truncate(2);
    let after = run(&mut q, &prj, "removed");
    assert!(after.0 < before.0 && after.1 < before.1, "{before:?}, then {after:?}");
    let fresh = run(&mut PanelQueries::default(), &prj, "fresh");
    assert_eq!(after.0, fresh.0, "inputs");
    // Without a revision to mark the changes since, no page is kept.
    prj.revision_marking.since.clear();
    prj.revisions.clear();
    let unmarked = run(&mut q, &prj, "unmarked");
    assert_eq!(unmarked.0, run(&mut PanelQueries::default(), &prj, "fresh, unmarked").0);
}

/// The weights of the enclosures are asked for by what shows them only (roadmap 2.4 E7).
#[test]
fn what_only_a_closed_pane_asked_for_is_dropped_and_comes_back_equal() {
    let mut prj = example("industrial_main_distribution");
    let conns = Arc::new(conns_of(&prj));
    let mut q = PanelQueries::default();
    let held = |q: &PanelQueries, name: &str| q.db.sizes().iter().find(|s| s.name == name).map_or(0, |s| s.results);
    q.sync_changed(&prj, &conns, None);
    let weights = q.weights(&prj);
    q.wiring(&prj, &conns);
    let (weight, wiring, runs) = (held(&q, "enclosure_weight"), held(&q, "wiring_of"), q.recomputed("wiring_of"));
    assert!(weight > 0 && wiring > 0);
    for n in 0..2 * KEEP_TURNS {
        prj.field.places = vec![Place { tag: format!("-F{n}"), ..Default::default() }];
        q.sync_changed(&prj, &conns, None);
        q.wiring(&prj, &conns);
    }
    assert_eq!((held(&q, "enclosure_weight"), held(&q, "wiring_of")), (0, wiring));
    assert_eq!(q.recomputed("wiring_of"), runs, "what stays in use is not computed again");
    assert!(q.weights(&prj) == weights);
}
