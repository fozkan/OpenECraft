use super::*;

fn edited() -> Project {
    let mut p = Project::default();
    p.info.name = "Plant".into();
    p.wire_colors = true;
    p.next_id += 5;
    p
}

/// A project whose first page holds a frozen report table with runtime-only row targets.
fn with_targets() -> Project {
    let mut p = Project::default();
    let table = report_blocks::PageTable { targets: vec![Some((1, 2))], ..Default::default() };
    p.pages[0].report = Some(report_blocks::ReportPart { frozen: Some(table), ..Default::default() });
    p
}

#[test]
fn between_is_none_exactly_when_equal() {
    let a = Project::default();
    assert!(Patch::between(&a, &a.clone()).is_none());
    let patch = Patch::between(&a, &edited()).unwrap();
    let fields: Vec<&str> = patch.changes.iter().map(Change::field).collect();
    assert_eq!(fields, ["info", "wire_colors", "next_id"]);
}

#[test]
fn every_field_is_covered() {
    // One edit per field would be long; the macro destructures `Project` without `..`
    // (a new field does not compile), so this checks that put / is_in / current agree
    // on every field through the whole project at once.
    let a = Project::default();
    let b = edited();
    for c in Patch::between(&a, &b).unwrap().changes {
        let mut p = a.clone();
        assert!(c.before.is_in(&p), "{}", c.field());
        c.after.put(&mut p);
        assert!(c.after.is_in(&p) && c.after.current(&p) == *c.after, "{}", c.field());
    }
    // The two fields that never compare are not patched.
    let mut q = a.clone();
    q.id_floor = Default::default();
    assert!(Patch::between(&a, &q).is_none());
}

#[test]
fn patch_op_applies_and_inverts() {
    let a = Project::default();
    let b = edited();
    let op = Op::Rebase(Box::new(Patch::between(&a, &b).unwrap()));
    let mut p = a.clone();
    op.apply(&mut p).unwrap();
    assert_eq!(p, b);
    op.inverse().apply(&mut p).unwrap();
    assert_eq!(p, a);
}

#[test]
fn stale_op_is_refused() {
    let a = Project::default();
    let op = Op::Rebase(Box::new(Patch::between(&a, &edited()).unwrap()));
    let mut other = a.clone();
    other.next_id = 99;
    assert_eq!(op.apply(&mut other), Err(EngineError::Stale("next_id".into())));
}

#[test]
fn runtime_only_data_survives_apply_and_inverse() {
    let a = Project::default();
    let b = with_targets();
    let op = Op::Rebase(Box::new(Patch::between(&a, &b).unwrap()));
    let mut p = a.clone();
    op.apply(&mut p).unwrap();
    assert_eq!(p.pages[0].report.as_ref().unwrap().frozen.as_ref().unwrap().targets, [Some((1, 2))]);
    op.inverse().apply(&mut p).unwrap();
    assert_eq!(p, a);
    // And the other way round: the targets are put back by the undo.
    let op = Op::Rebase(Box::new(Patch::between(&b, &a).unwrap()));
    let mut p = b.clone();
    op.apply(&mut p).unwrap();
    op.inverse().apply(&mut p).unwrap();
    assert_eq!(p.pages[0].report.as_ref().unwrap().frozen.as_ref().unwrap().targets, [Some((1, 2))]);
}

#[test]
fn op_serde_round_trip() {
    let op = Op::Rebase(Box::new(Patch::between(&Project::default(), &edited()).unwrap()));
    let json = serde_json::to_string(&op).unwrap();
    assert_eq!(serde_json::from_str::<Op>(&json).unwrap(), op);
}

#[test]
fn cables_with_a_length_that_is_not_a_number_are_no_change() {
    let mut a = Project::default();
    a.cables.push(Cable { id: 1, tag: "-W1".into(), length: f32::NAN, ..Default::default() });
    let b = a.clone();
    assert!(Patch::between(&a, &b).is_none());
    assert!(changed_beside_objects(&a, &b).is_empty());
    assert!(crate::engine::diff(&a, &b).is_empty());
    // A real change of the cables is still one.
    let mut c = a.clone();
    c.cables[0].description = "Feed".into();
    assert_eq!(changed_beside_objects(&a, &c).iter().map(|c| c.field()).collect::<Vec<_>>(), ["cables"]);
}

#[test]
fn buildings_with_a_value_that_is_not_a_number_are_no_change() {
    let mut a = Project::default();
    a.layout.buildings.push(crate::model::panel::Building { id: 1, name: "+B1".into(), roofs: vec![crate::model::panel::Roof { id: 2, pitch: f32::NAN, ..Default::default() }], ..Default::default() });
    let b = a.clone();
    assert!(Patch::between(&a, &b).is_none());
    assert!(changed_beside_objects(&a, &b).is_empty());
    assert!(crate::engine::diff(&a, &b).is_empty());
    assert!(FieldValue::layout(b.layout.clone()).is_in(&a));
    // A real change of the buildings or of the rest of the layout is still one.
    let mut c = a.clone();
    c.layout.buildings[0].name = "+B2".into();
    assert_eq!(changed_beside_objects(&a, &c).iter().map(|c| c.field()).collect::<Vec<_>>(), ["layout"]);
    assert!(!FieldValue::layout(c.layout.clone()).is_in(&a));
    let mut d = a.clone();
    d.layout.wire_reserve += 1.0;
    assert!(!d.layout.same(&a.layout));
}

#[test]
fn a_layout_with_a_room_that_is_not_a_number_wide_is_no_change() {
    let mut a = Project::default();
    a.layout.enclosures.push(crate::model::panel::Enclosure { width: f32::NAN, ..Default::default() });
    let b = a.clone();
    assert!(FieldValue::layout(b.layout.clone()).is_in(&a));
    assert!(crate::engine::diff(&a, &b).is_empty());
    let mut c = a.clone();
    c.layout.enclosures[0].height += 1.0;
    assert!(!c.layout.same(&a.layout));
}

#[test]
fn a_layout_compares_the_pictures_of_its_floor_plans_and_every_field_beside_a_value_that_is_not_a_number() {
    use crate::model::panel::{Building, FloorPlan, Level, Roof};
    let plan = |bytes: &[u8]| FloorPlan { image: crate::document::Document::new("plan.png", bytes), ..Default::default() };
    let mut a = Project::default();
    a.layout.buildings.push(Building { id: 1, levels: vec![Level { id: 2, plan: Some(plan(b"one")), ..Default::default() }], roofs: vec![Roof { id: 3, pitch: f32::NAN, ..Default::default() }], ..Default::default() });
    let b = a.clone();
    assert!(b.layout.same(&a.layout));
    // Another picture under the level is a change, the pitch that is not a number beside it.
    let mut c = a.clone();
    c.layout.buildings[0].levels[0].plan = Some(plan(b"two"));
    assert!(!c.layout.same(&a.layout));
    // So is a change of a field of the layout beside the buildings.
    let mut d = a.clone();
    d.layout.installation_pages.push(7);
    assert!(!d.layout.same(&a.layout));
    let mut e = a.clone();
    e.layout.enclosures.push(crate::model::panel::Enclosure::default());
    assert!(!e.layout.same(&a.layout));
}

#[test]
fn plot_frames_with_a_measure_that_is_not_a_number_are_no_change() {
    let mut a = Project::default();
    a.forms.frames.push(crate::frame::PlotFrame { name: "Odd".into(), margin: f32::NAN, ..Default::default() });
    let b = a.clone();
    assert!(Patch::between(&a, &b).is_none());
    assert!(changed_beside_objects(&a, &b).is_empty());
    assert!(crate::engine::diff(&a, &b).is_empty());
    assert!(FieldValue::forms(b.forms.clone()).is_in(&a));
    // A real change of the forms is still one.
    let mut c = a.clone();
    c.forms.frames[0].columns += 1;
    assert_eq!(changed_beside_objects(&a, &c).iter().map(|c| c.field()).collect::<Vec<_>>(), ["forms"]);
    assert!(!FieldValue::forms(c.forms.clone()).is_in(&a));
}

#[test]
fn a_placement_that_is_not_a_number_is_no_change_of_the_property_library() {
    use crate::model::props::Scheme;
    let mut a = Project::default();
    let entry = PlacedProp { key: "device.tag".into(), offset: crate::geom::p(f32::NAN, 0.0), ..Default::default() };
    a.property_db.schemes.push(Scheme { name: "Odd".into(), entries: vec![entry], ..Default::default() });
    let b = a.clone();
    assert!(Patch::between(&a, &b).is_none());
    assert!(changed_beside_objects(&a, &b).is_empty());
    assert!(crate::engine::diff(&a, &b).is_empty());
    assert!(FieldValue::property_db(b.property_db.clone()).is_in(&a));
    // A real change of the library is still one.
    let mut c = a.clone();
    c.property_db.schemes[0].description = "Odd one".into();
    assert_eq!(changed_beside_objects(&a, &c).iter().map(|c| c.field()).collect::<Vec<_>>(), ["property_db"]);
    assert!(!FieldValue::property_db(c.property_db.clone()).is_in(&a));
}

#[test]
fn a_placement_changing_between_infinity_and_not_a_number_is_a_change_of_the_property_library() {
    use crate::model::props::Scheme;
    let at = |x: f32| {
        let mut p = Project::default();
        let entry = PlacedProp { key: "device.tag".into(), offset: crate::geom::p(x, 0.0), ..Default::default() };
        p.property_db.schemes.push(Scheme { name: "Odd".into(), entries: vec![entry], ..Default::default() });
        p
    };
    let (inf, nan) = (at(f32::INFINITY), at(f32::NAN));
    assert!(!inf.property_db.same(&nan.property_db));
    assert!(!FieldValue::property_db(nan.property_db.clone()).is_in(&inf));
    assert_eq!(changed_beside_objects(&inf, &nan).iter().map(|c| c.field()).collect::<Vec<_>>(), ["property_db"]);
    assert!(nan.property_db.same(&nan.property_db.clone()));
}

#[test]
fn a_route_network_with_a_measure_that_is_not_a_number_is_no_change() {
    use crate::model::field::{Node, Outline};
    let mut a = Project::default();
    a.field.nodes.push(Node { id: 1, x: f32::NAN, ..Default::default() });
    a.field.outlines.push(Outline { id: 2, points: vec![[0.0, f32::NAN]], ..Default::default() });
    let b = a.clone();
    assert!(Patch::between(&a, &b).is_none());
    assert!(changed_beside_objects(&a, &b).is_empty());
    assert!(crate::engine::diff(&a, &b).is_empty());
    assert!(FieldValue::field(b.field.clone()).is_in(&a));
    // A real change of the field is still one.
    let mut c = a.clone();
    c.field.nodes[0].name = "N".into();
    assert_eq!(changed_beside_objects(&a, &c).iter().map(|c| c.field()).collect::<Vec<_>>(), ["field"]);
    assert!(!FieldValue::field(c.field.clone()).is_in(&a));
}

#[test]
fn a_device_made_two_leaves_what_keeps_the_tag_with_the_new_id() {
    let mut before = Project::new_default();
    for id in [1, 2] {
        before.pages[0].symbols.push(SymbolInst { id, tag: "-K5".into(), ..Default::default() });
    }
    before.layout.enclosures.push(panel::Enclosure { items: vec![panel::PanelItem { id: 3, tag: "-K5".into(), ..Default::default() }], ..Default::default() });
    before.names.insert("-K5".into(), 10);
    before.bind_devices();
    // The device 10 is -K6 now, and -K5 the device 11.
    let mut after = before.clone();
    after.names.remove("-K5");
    after.names.insert("-K6".into(), 10);
    after.names.insert("-K5".into(), 11);
    after.pages[0].symbols[1].tag = "-K6".into();
    after.bind_devices();
    let ops: Vec<Op> = crate::engine::diff(&before, &after).into_iter().map(Op::Typed).collect();
    let mut made = before.clone();
    made.apply_step(&ops).unwrap();
    assert_eq!((&made.names, &made.pages, &made.layout), (&after.names, &after.pages, &after.layout));
    assert_eq!(made.bound_ids(), after.bound_ids());
    made.apply_step(&ops.iter().rev().map(Op::inverse).collect::<Vec<_>>()).unwrap();
    assert_eq!((&made.names, &made.pages, &made.layout), (&before.names, &before.pages, &before.layout));
    assert_eq!(made.bound_ids(), before.bound_ids());
}

/// Checks that the ops from `before` to `after` bind everything as `after` has it, that their inverse binds it as
/// before, and that the line of the journal with them does the same.
fn bound_like(before: &Project, after: &Project) {
    let ops: Vec<Op> = crate::engine::diff(before, after).into_iter().map(Op::Typed).collect();
    let back: Vec<Op> = ops.iter().rev().map(Op::inverse).collect();
    let mut made = before.clone();
    for (ops, end) in [(&ops, after), (&back, before)] {
        let txn = crate::engine::Txn::new(crate::engine::ClientId(1), crate::engine::Origin::Editor, "test", 0, ops.clone());
        let line = crate::engine::journal::Line::at(1, 1, "a1b2", &txn, 0);
        let line = serde_json::from_str(&serde_json::to_string(&line).unwrap()).unwrap();
        let (mut replayed, mut report) = (made.clone(), crate::engine::replay::Report::default());
        crate::engine::replay::replay(&mut replayed, &line, &mut report);
        made.apply_step(ops).unwrap();
        for (how, prj) in [("applied", &mut made), ("replayed", &mut replayed)] {
            assert!(*prj == *end, "{how}");
            assert_eq!(prj.bound_ids(), end.clone().bound_ids(), "{how}");
        }
        assert_eq!(report.conflicts, []);
    }
}

#[test]
fn a_cable_made_two_leaves_what_keeps_the_tag_with_the_other_cable() {
    let mut before = Project::new_default();
    // Both cables have one tag, as a merge leaves them: it names the first one.
    before.cables = [10, 11].map(|id| Cable { id, tag: "-W1".into(), ..Default::default() }).into();
    let cable = || String::from("-W1");
    let pg = &mut before.pages[0];
    pg.wires = [31, 32].map(|id| Wire { id, cable: cable(), ..Default::default() }).into();
    pg.conn_defs = [33, 34].map(|id| ConnDef { id, cable: cable(), ..Default::default() }).into();
    pg.cable_defs = [35, 36].map(|id| CableDef { id, cable: cable(), ..Default::default() }).into();
    for id in [37, 38] {
        let mut s = SymbolInst { id, tag: cable(), ..Default::default() };
        s.values.set_cable("-W1");
        pg.symbols.push(s);
    }
    pg.switched_off = [21, 22].map(|id| options::SwitchedOff { index: 0, item: options::Item::Wire(Box::new(Wire { id, cable: cable(), ..Default::default() })) }).into();
    before.field.accessories = vec![field::Accessory { cable: "-W1".into(), ..Default::default() }];
    before.bind_devices();
    let mut after = before.clone();
    after.cables[0].tag = "-W2".into();
    let new = || String::from("-W2");
    let pg = &mut after.pages[0];
    (pg.wires[1].cable, pg.conn_defs[1].cable, pg.cable_defs[1].cable, pg.symbols[1].tag) = (new(), new(), new(), new());
    pg.symbols[1].values.set_cable("-W2");
    after.bind_devices();
    assert_eq!([0, 1].map(|i| after.pages[0].wires[i].cable_ref.id()), [Some(11), Some(10)]);
    bound_like(&before, &after);
}

#[test]
fn a_device_made_two_leaves_the_switched_off_content_with_the_new_id() {
    let mut before = Project::new_default();
    let symbol = |id: u64| SymbolInst { id, tag: "-K5".into(), ..Default::default() };
    before.pages[0].symbols = vec![symbol(31), symbol(32)];
    before.pages[0].switched_off = vec![options::SwitchedOff { index: 2, item: options::Item::Symbol(Box::new(symbol(33))) }];
    before.names.insert("-K5".into(), 10);
    before.bind_devices();
    let mut after = before.clone();
    after.names.remove("-K5");
    after.names.insert("-K6".into(), 10);
    after.names.insert("-K5".into(), 11);
    after.pages[0].symbols[1].tag = "-K6".into();
    after.bind_devices();
    bound_like(&before, &after);
}
