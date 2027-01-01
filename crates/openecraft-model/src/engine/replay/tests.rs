use super::*;
use crate::engine::object::{Object, Place, PropRef, Value, PROJECT};
use crate::engine::{diff, ClientId, FieldValue, Origin, Txn};
use crate::geom::P;
use crate::model::{Page, SymbolInst, TextItem};

const PAGE: u64 = 100;

fn line(seq: u64, ops: Vec<TypedOp>) -> Line {
    let txn = Txn::new(ClientId(1), Origin::Editor, "test", 0, ops.into_iter().map(Op::Typed).collect());
    Line::at(seq, 1, "a1b2", &txn, 0)
}

fn symbol(id: u64, x: f32) -> SymbolInst {
    SymbolInst { id, pos: P { x, y: 0.0 }, ..Default::default() }
}

fn text(id: u64, text: &str, size: f32) -> TextItem {
    TextItem { id, text: text.into(), size, ..Default::default() }
}

/// The page `id` with the symbols `symbols`.
fn page(id: u64, symbols: Vec<SymbolInst>) -> Page {
    let mut page = Page::default();
    page.id = id;
    page.symbols = symbols;
    page
}

fn project() -> Project {
    let mut page = Page::default();
    page.id = PAGE;
    page.symbols = vec![symbol(11, 10.0), symbol(12, 20.0), symbol(13, 30.0)];
    page.texts = vec![text(17, "Pump", 3.5)];
    Project { pages: vec![page].into(), ..Default::default() }
}

/// Replays `lines` over `p` and gives the report.
fn replay_all(p: &mut Project, lines: &[Line]) -> Report {
    let mut report = Report::default();
    lines.iter().for_each(|l| replay(p, l, &mut report));
    report
}

/// The line of the ops that make `after` of `before` (as the engine records an edit).
fn line_between(seq: u64, before: &Project, after: &Project) -> Line {
    line(seq, diff(before, after))
}

#[test]
fn a_line_replayed_twice_gives_the_same_project() {
    let before = project();
    let mut after = before.clone();
    after.pages[0].symbols[1].pos = P { x: 25.0, y: 5.0 };
    after.pages[0].texts[0].text = "Pump 2".into();
    let line = line_between(1, &before, &after);
    let mut p = before.clone();
    let first = replay_all(&mut p, std::slice::from_ref(&line));
    assert_eq!(p, after);
    assert_eq!((first.applied, first.already, first.conflicts.len()), (2, 0, 0));
    let again = replay_all(&mut p, &[line]);
    assert_eq!(p, after, "the second replay changes nothing");
    assert_eq!((again.applied, again.already, again.conflicts.len()), (0, 2, 0));
    assert!(!again.changed());
}

#[test]
fn a_create_delete_and_reorder_replayed_twice_give_the_same_project() {
    let before = project();
    let created = TypedOp::Create { at: Place { parent: PAGE, index: 3 }, object: Object::Symbol(Box::new(symbol(14, 40.0))) };
    let deleted = TypedOp::Delete { at: Place { parent: PAGE, index: 0 }, object: Object::Symbol(Box::new(symbol(11, 10.0))) };
    // After the delete: 12, 13, 14; 14 to the front.
    let reordered = TypedOp::Reorder { object: 14, parent: PAGE, from: 2, to: 0 };
    let lines = [line(1, vec![created]), line(2, vec![deleted]), line(3, vec![reordered])];
    let mut p = before.clone();
    let first = replay_all(&mut p, &lines);
    let ids: Vec<u64> = p.pages[0].symbols.iter().map(|s| s.id).collect();
    assert_eq!(ids, [14, 12, 13]);
    assert_eq!(first.applied, 3);
    let once = p.clone();
    let again = replay_all(&mut p, &lines);
    assert_eq!(p, once);
    assert_eq!((again.applied, again.already, again.conflicts.len()), (0, 3, 0));
}

#[test]
fn a_page_created_with_its_objects_is_applied_once() {
    let before = Project::default();
    let mut after = before.clone();
    after.pages.push(project().pages.remove(0));
    let line = line_between(1, &before, &after);
    let mut p = before;
    replay_all(&mut p, std::slice::from_ref(&line));
    replay_all(&mut p, &[line]);
    assert_eq!(p, after);
}

#[test]
fn a_property_changed_by_both_is_a_conflict_and_keeps_the_project_value() {
    let before = project();
    let mut ours = before.clone();
    ours.pages[0].symbols[0].pos = P { x: 11.0, y: 0.0 };
    let line = line_between(1, &before, &ours);
    let mut p = before.clone();
    // Another program moved the same symbol elsewhere.
    p.pages[0].symbols[0].pos = P { x: 50.0, y: 0.0 };
    let theirs = p.clone();
    let report = replay_all(&mut p, &[line]);
    assert_eq!(p, theirs, "the files' value stays");
    assert_eq!(report.conflicts.len(), 1);
    let conflict = &report.conflicts[0];
    assert_eq!((conflict.seq, conflict.target.as_str(), conflict.property.as_str()), (1, "11", "SymbolPos"));
    // The user takes the line's value.
    conflict.ours.as_ref().unwrap().apply(&mut p).unwrap();
    assert_eq!(p.pages[0].symbols[0].pos, P { x: 11.0, y: 0.0 });
}

#[test]
fn different_properties_of_an_object_are_merged() {
    let before = project();
    let mut ours = before.clone();
    ours.pages[0].texts[0].text = "Pump 2".into();
    let line = line_between(1, &before, &ours);
    assert!(matches!(&line.ops[..], [LineOp::Typed(TypedOp::Update { .. })]), "{:?}", line.ops);
    let mut p = before.clone();
    p.pages[0].texts[0].size = 5.0;
    let report = replay_all(&mut p, std::slice::from_ref(&line));
    assert_eq!((report.merged, report.conflicts.len()), (1, 0), "{:?}", report.conflicts);
    assert_eq!(p.pages[0].texts[0], text(17, "Pump 2", 5.0));
    // Replayed again: applied already.
    let again = replay_all(&mut p, &[line]);
    assert_eq!((again.already, again.merged), (1, 0));
}

/// One side places a ladder elsewhere, the other gives it more rungs.
#[test]
fn a_ladder_moved_by_one_and_numbered_by_the_other_takes_both() {
    let rungs = |count| Some(crate::frame::Rungs { count, ..Default::default() });
    let mut before = project();
    before.pages[0].texts[0].rungs = rungs(10);
    let mut ours = before.clone();
    ours.pages[0].texts[0].pos = P { x: 40.0, y: 60.0 };
    let line = line_between(1, &before, &ours);
    let mut p = before.clone();
    p.pages[0].texts[0].rungs = rungs(12);
    let report = replay_all(&mut p, &[line]);
    assert_eq!((report.merged, report.conflicts.len()), (1, 0), "{:?}", report.conflicts);
    assert_eq!((p.pages[0].texts[0].pos, p.pages[0].texts[0].rungs), (P { x: 40.0, y: 60.0 }, rungs(12)));
}

#[test]
fn the_same_property_of_an_object_is_a_conflict_with_the_line_value_to_take() {
    let before = project();
    let mut ours = before.clone();
    ours.pages[0].texts[0].text = "Pump 2".into();
    ours.pages[0].texts[0].size = 4.0;
    let line = line_between(1, &before, &ours);
    let mut p = before.clone();
    p.pages[0].texts[0].text = "Valve".into();
    let report = replay_all(&mut p, &[line]);
    assert_eq!(p.pages[0].texts[0], text(17, "Valve", 4.0), "the size only the line changed is put");
    assert_eq!((report.merged, report.conflicts.len()), (1, 1));
    assert_eq!(report.conflicts[0].property, "/text/text", "the kind of the object, then the property");
    report.conflicts[0].ours.as_ref().unwrap().apply(&mut p).unwrap();
    assert_eq!(p.pages[0].texts[0], text(17, "Pump 2", 4.0));
}

#[test]
fn an_object_another_program_deleted_is_a_conflict_without_an_op() {
    let before = project();
    let mut ours = before.clone();
    ours.pages[0].symbols[2].pos = P { x: 31.0, y: 0.0 };
    let line = line_between(1, &before, &ours);
    let mut p = before.clone();
    p.pages[0].symbols.pop();
    let report = replay_all(&mut p, &[line]);
    assert_eq!(report.conflicts.len(), 1);
    assert!(report.conflicts[0].ours.is_none());
}

#[test]
fn an_object_placed_elsewhere_meanwhile_is_a_conflict_with_the_op_that_takes_it_to_the_lines_place() {
    // The line puts 13 first; the project moved it to the middle meanwhile.
    let mut p = project();
    let s = p.pages[0].symbols.remove(2);
    p.pages[0].symbols.insert(1, s);
    let report = replay_all(&mut p, &[line(1, vec![TypedOp::Reorder { object: 13, parent: PAGE, from: 2, to: 0 }])]);
    assert_eq!(p.pages[0].symbols.iter().map(|s| s.id).collect::<Vec<_>>(), [11, 13, 12], "the project keeps its own");
    report.conflicts[0].ours.as_ref().unwrap().apply(&mut p).unwrap();
    assert_eq!(p.pages[0].symbols.iter().map(|s| s.id).collect::<Vec<_>>(), [13, 11, 12]);
    // The line moves 11 to another page; the project moved it to a third one meanwhile.
    let mut p = project();
    p.pages.extend([page(200, Vec::new()), page(300, Vec::new())]);
    let s = p.pages[0].symbols.remove(0);
    p.pages[2].symbols.push(s);
    let moved = TypedOp::Move { object: 11, from: Place { parent: PAGE, index: 0 }, to: Place { parent: 200, index: 0 } };
    let report = replay_all(&mut p, &[line(1, vec![moved])]);
    assert_eq!(report.conflicts.len(), 1);
    report.conflicts[0].ours.as_ref().unwrap().apply(&mut p).unwrap();
    assert_eq!((p.pages[1].symbols.iter().map(|s| s.id).collect::<Vec<_>>(), p.pages[2].symbols.len()), (vec![11], 0));
}

#[test]
fn a_setting_is_merged_by_its_properties() {
    let mut before = project();
    before.pages[0].name = "1".into();
    let rename = TypedOp::SetProp { object: PAGE, page: PROJECT, prop: PropRef::PageName, before: Value::Text("1".into()), after: Value::Text("2".into()) };
    let colors = TypedOp::set_field(FieldValue::wire_colors(false), FieldValue::wire_colors(true));
    let mut p = before.clone();
    let report = replay_all(&mut p, &[line(1, vec![rename, colors])]);
    assert_eq!((report.applied, p.pages[0].name.as_str(), p.wire_colors), (2, "2", true));
}

#[test]
fn whole_fields_without_values_are_counted_lost() {
    let mut l = line(1, Vec::new());
    l.ops = vec![LineOp::Fields(vec!["pages".into()]), LineOp::ReplaceProject];
    let mut p = project();
    let report = replay_all(&mut p, &[l]);
    assert_eq!((report.lost, report.applied), (1, 0));
    assert_eq!(p, project());
}

#[test]
fn merge_takes_the_change_of_each_side() {
    let base = text(7, "a", 1.0);
    assert_eq!(merge(&base, &text(7, "b", 1.0), &text(7, "a", 2.0)), Ok(text(7, "b", 2.0)));
    assert_eq!(merge(&base, &text(7, "b", 1.0), &text(7, "b", 2.0)), Ok(text(7, "b", 2.0)), "the same change on both sides");
    let Err((paths, ours)) = merge(&base, &text(7, "b", 1.0), &text(7, "c", 2.0)) else { panic!("a conflict") };
    assert_eq!(paths, ["/text"]);
    assert_eq!(ours, Some(text(7, "b", 2.0)));
}

#[test]
fn a_move_or_reorder_to_a_place_that_is_not_there_is_a_conflict_without_an_op() {
    // The line moves 11 to the fourth place of page 200, which holds one symbol; 11 is on page 300 meanwhile.
    let mut p = project();
    p.pages.extend([page(200, vec![symbol(21, 0.0)]), page(300, Vec::new())]);
    let s = p.pages[0].symbols.remove(0);
    p.pages[2].symbols.push(s);
    let moved = TypedOp::Move { object: 11, from: Place { parent: PAGE, index: 0 }, to: Place { parent: 200, index: 3 } };
    let report = replay_all(&mut p, &[line(1, vec![moved])]);
    assert_eq!(report.conflicts.len(), 1);
    assert!(report.conflicts[0].ours.is_none(), "no op that cannot be put");
    // The line moves 11 to a page that is gone.
    let gone = TypedOp::Move { object: 11, from: Place { parent: PAGE, index: 0 }, to: Place { parent: 400, index: 0 } };
    let report = replay_all(&mut p, &[line(2, vec![gone])]);
    assert!(report.conflicts[0].ours.is_none());
    // The line reorders 13 to the fifth place of a list of three.
    let mut p = project();
    let s = p.pages[0].symbols.remove(2);
    p.pages[0].symbols.insert(1, s);
    let report = replay_all(&mut p, &[line(3, vec![TypedOp::Reorder { object: 13, parent: PAGE, from: 2, to: 4 }])]);
    assert!(report.conflicts[0].ours.is_none());
    assert_eq!(p.pages[0].symbols.iter().map(|s| s.id).collect::<Vec<_>>(), [11, 13, 12], "the project is as it was");
}

#[test]
fn a_create_past_the_end_of_a_shorter_list_is_a_conflict_with_the_create_at_its_end() {
    let mut p = project();
    let created = TypedOp::Create { at: Place { parent: PAGE, index: 5 }, object: Object::Symbol(Box::new(symbol(14, 40.0))) };
    let report = replay_all(&mut p, &[line(1, vec![created])]);
    assert_eq!(p.pages[0].symbols.len(), 3, "the project keeps its own");
    report.conflicts[0].ours.as_ref().unwrap().apply(&mut p).unwrap();
    assert_eq!(p.pages[0].symbols.iter().map(|s| s.id).collect::<Vec<_>>(), [11, 12, 13, 14]);
}

#[test]
fn replayed_as_theirs_a_conflict_takes_the_lines_value_before_the_next_op_of_the_line() {
    // The line: 13 first, then 12 second (11, 12, 13 -> 13, 11, 12 -> 13, 12, 11); the project has 11, 13, 12.
    let mut p = project();
    let s = p.pages[0].symbols.remove(2);
    p.pages[0].symbols.insert(1, s);
    let ops = vec![TypedOp::Reorder { object: 13, parent: PAGE, from: 2, to: 0 }, TypedOp::Reorder { object: 12, parent: PAGE, from: 2, to: 1 }];
    let mut report = Report::default();
    replay_theirs(&mut p, &line(1, ops), &mut report);
    assert_eq!(p.pages[0].symbols.iter().map(|s| s.id).collect::<Vec<_>>(), [13, 12, 11]);
    assert!(report.changed());
}

#[test]
fn a_conflict_gives_the_files_value_and_the_journals_value_of_its_property() {
    use serde_json::json;
    // A property of its own: the values as they are.
    let mut p = project();
    let rename = TypedOp::SetProp { object: PAGE, page: PROJECT, prop: PropRef::PageName, before: Value::Text("1".into()), after: Value::Text("Ours".into()) };
    p.pages[0].name = "Theirs".into();
    let report = replay_all(&mut p, &[line(1, vec![rename])]);
    assert_eq!(report.conflicts[0].values(&p), (Some(json!("Theirs")), Some(json!("Ours"))));
    // An object changed whole: the values of the paths that differ.
    let before = project();
    let mut ours = before.clone();
    ours.pages[0].texts[0].text = "Pump 2".into();
    ours.pages[0].texts[0].size = 4.0;
    let mut p = before.clone();
    p.pages[0].texts[0].text = "Valve".into();
    let report = replay_all(&mut p, &[line_between(1, &before, &ours)]);
    assert_eq!(report.conflicts[0].values(&p), (Some(json!("Valve")), Some(json!("Pump 2"))));
    // An object another program deleted: no value of the files, and no op to take the journal's.
    let mut ours = before.clone();
    ours.pages[0].symbols[2].pos = P { x: 31.0, y: 0.0 };
    let mut p = before.clone();
    p.pages[0].symbols.pop();
    let report = replay_all(&mut p, &[line_between(1, &before, &ours)]);
    let (files, journal) = report.conflicts[0].values(&p);
    assert!(files.is_none() && report.conflicts[0].ours.is_none());
    assert_eq!(journal.and_then(|j| j.pointer("/x").cloned()), Some(json!(31.0)));
    // A delete of an object changed meanwhile: the journal's value is none.
    let mut p = project();
    let deleted = TypedOp::delete(&p, 17).unwrap();
    p.pages[0].texts[0].text = "Valve".into();
    let report = replay_all(&mut p, &[line(1, vec![deleted])]);
    let (files, journal) = report.conflicts[0].values(&p);
    assert!(files.is_some() && journal.is_none(), "{files:?} {journal:?}");
}

#[test]
fn settled_conflicts_are_one_per_property_with_ops_over_the_project_after_the_replay() {
    // Two lines rename the page, a pull renamed it otherwise: one conflict, the last line's value.
    let mut p = project();
    let rename = |before: &str, after: &str| TypedOp::SetProp { object: PAGE, page: PROJECT, prop: PropRef::PageName, before: Value::Text(before.into()), after: Value::Text(after.into()) };
    p.pages[0].name = "T".into();
    let mut report = replay_all(&mut p, &[line(1, vec![rename("", "A")]), line(2, vec![rename("A", "B")])]);
    report.settle(&p);
    assert_eq!(report.conflicts.len(), 1, "{:?}", report.conflicts);
    assert_eq!(report.conflicts[0].seq, 2);
    report.conflicts[0].ours.as_ref().unwrap().apply(&mut p.clone()).unwrap();
    // A line conflicts on the text, a later one changes the size of the same text: the op of the first fits the project after both.
    let before = project();
    let mut first = before.clone();
    first.pages[0].texts[0].text = "A".into();
    let mut second = first.clone();
    second.pages[0].texts[0].size = 4.0;
    let mut p = before.clone();
    p.pages[0].texts[0].text = "Valve".into();
    let mut report = replay_all(&mut p, &[line_between(1, &before, &first), line_between(2, &first, &second)]);
    assert_eq!(p.pages[0].texts[0], text(17, "Valve", 4.0));
    report.settle(&p);
    assert_eq!(report.conflicts.len(), 1);
    let mut taken = p.clone();
    report.conflicts[0].ours.as_ref().unwrap().apply(&mut taken).unwrap();
    assert_eq!(taken.pages[0].texts[0], text(17, "A", 4.0));
}

#[test]
fn a_conflict_taken_after_another_of_its_object_is_built_over_the_project_then() {
    let before = project();
    let mut first = before.clone();
    first.pages[0].texts[0].text = "A".into();
    let mut second = first.clone();
    second.pages[0].texts[0].size = 4.0;
    let mut p = before.clone();
    p.pages[0].texts[0].text = "Valve".into();
    p.pages[0].texts[0].size = 5.0;
    let mut report = replay_all(&mut p, &[line_between(1, &before, &first), line_between(2, &first, &second)]);
    report.settle(&p);
    assert_eq!(report.conflicts.len(), 2, "{:?}", report.conflicts);
    let mut taken = p.clone();
    for c in &report.conflicts {
        assert!(matches!(c.take(&mut taken), Retaken::Put(_)));
    }
    assert_eq!(taken.pages[0].texts[0], text(17, "A", 4.0));
    assert!(matches!(report.conflicts[0].take(&mut taken), Retaken::Already));
}

#[test]
fn a_counter_is_raised_once_and_never_taken_back() {
    let allocate = |before, after| TypedOp::Allocate { group: "device".into(), scope: "K".into(), value: "-K3".into(), before, after };
    let counter = |p: &Project| p.numbering.counter("device", "K");
    let mut p = project();
    p.numbering.set_counter("device", "K", Some(2));
    let first = replay_all(&mut p, &[line(1, vec![allocate(Some(2), Some(3))])]);
    assert_eq!((counter(&p), first.applied), (Some(3), 1));
    let again = replay_all(&mut p, &[line(1, vec![allocate(Some(2), Some(3))])]);
    assert_eq!((counter(&p), again.already), (Some(3), 1), "replayed twice: raised once");
    // The files gave further numbers meanwhile: the counter stays where they left it.
    p.numbering.set_counter("device", "K", Some(5));
    let past = replay_all(&mut p, &[line(2, vec![allocate(Some(3), Some(4))])]);
    assert_eq!((counter(&p), past.already, past.conflicts.len()), (Some(5), 1, 0));
    // Behind the line's value: raised to it, from where the files have it.
    p.numbering.set_counter("device", "K", Some(1));
    let behind = replay_all(&mut p, &[line(3, vec![allocate(Some(3), Some(4))])]);
    assert_eq!((counter(&p), behind.merged), (Some(4), 1));
}

/// A line of version 2 names devices by id: the replay names them by the tags the project has
/// for them, after the ops before them; an id the project lacks is a conflict (roadmap 2.2b PR 5).
#[test]
fn devices_named_by_id_are_replayed_by_their_tags() {
    let mut p = project();
    p.names.insert("-K1".into(), 77);
    p.names.insert("-K2".into(), 78);
    p.pages[0].symbols[0].set_tag("-K1");
    let row = crate::model::DeviceData { description: "Pump".into(), ..Default::default() };
    let text = line(1, vec![
        TypedOp::Device { tag: "-K1".into(), id: None, before: None, after: Some(Box::new(row.clone())) },
        TypedOp::SetProp { object: 11, page: PAGE, prop: PropRef::SymbolTag, before: Value::Text("-K1".into()), after: Value::Text("-K2".into()) },
        TypedOp::Device { tag: "-K9".into(), id: None, before: None, after: Some(Box::new(row.clone())) },
    ])
    .to_json();
    let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["v"] = 2.into();
    v["ops"][0]["typed"]["device"]["tag"] = 77.into();
    v["ops"][1]["typed"]["set_prop"]["after"]["text"] = 78.into();
    v["ops"][2]["typed"]["device"]["tag"] = 99.into();
    let read: Line = serde_json::from_value(v).unwrap();
    let report = replay_all(&mut p, std::slice::from_ref(&read));
    assert_eq!(p.devices.get("-K1"), Some(&row));
    assert_eq!(p.pages[0].symbols[0].tag, "-K2");
    assert_eq!((report.applied, report.conflicts.len()), (2, 1));
    assert_eq!((report.conflicts[0].target.as_str(), report.conflicts[0].property.as_str()), ("device:?99", "id"));
    assert!(p.devices.get("?99").is_none() && p.devices.len() == 1, "no row under an id the project lacks");
    let again = replay_all(&mut p, &[read]);
    assert_eq!((again.applied, again.already), (0, 2), "replayed twice, the same project");
}

/// A project with the device -K1 (id 77) and its row.
fn with_device() -> Project {
    let mut p = project();
    p.names.insert("-K1".into(), 77);
    p.devices.insert("-K1".into(), crate::model::DeviceData { description: "Pump".into(), ..Default::default() });
    p.adopt_device_id("-K1");
    p
}

/// A line of version 1 names the device row by its tag only: it replays as before the id form.
#[test]
fn a_device_row_of_a_line_of_version_1_is_replayed_by_its_tag() {
    let mut p = with_device();
    let v1 = r#"{"v":1,"seq":1,"client":"1","session":"a1b2","time":"2026-12-03T14:05:09.120Z","front_end":"editor","command":"test","ops":[{"typed":{"device":{"tag":"-K1","before":{"description":"Pump"},"after":{"description":"Fan"}}}}]}"#;
    let read: Line = serde_json::from_str(v1).unwrap();
    assert!(matches!(&read.ops[0], LineOp::Typed(TypedOp::Device { id: None, .. })));
    let report = replay_all(&mut p, std::slice::from_ref(&read));
    assert_eq!((report.applied, report.conflicts.len()), (1, 0));
    assert_eq!(p.devices.get("-K1").unwrap().description, "Fan");
}

/// A line of version 2 carries the id of the device of a row op: a device renamed between the
/// write and the replay is still the one changed, deleted or given back by an undo, and a second
/// replay finds all done (roadmap 2.2b PR 5).
#[test]
fn a_device_row_of_version_2_follows_its_id_to_a_renamed_device() {
    let base = with_device();
    let mut changed = base.clone();
    changed.devices.get_mut("-K1").unwrap().description = "Fan".into();
    let edit = line_between(1, &base, &changed);
    assert!(edit.to_json().contains(r#""tag":"-K1","id":77"#), "{}", edit.to_json());
    let mut gone = changed.clone();
    gone.devices.remove("-K1");
    gone.names.remove("-K1");
    let delete = line_between(2, &changed, &gone);
    let undo = line(3, delete.ops.iter().rev().map(|op| match op {
        LineOp::Typed(op) => op.inverse(),
        _ => unreachable!(),
    }).collect());
    let read = |l: &Line| serde_json::from_str::<Line>(&l.to_json()).unwrap();
    let (edit, delete, undo) = (read(&edit), read(&delete), read(&undo));

    let mut p = base.clone();
    TypedOp::RenameDevice { id: 77, before: "-K1".into(), after: "-K2".into() }.apply(&mut p).unwrap();
    let report = replay_all(&mut p, std::slice::from_ref(&edit));
    assert_eq!((report.applied, report.conflicts.len()), (1, 0), "{:?}", report.conflicts);
    assert_eq!((p.devices.get("-K2").unwrap().description.as_str(), p.devices.get("-K1")), ("Fan", None));
    assert_eq!(replay_all(&mut p, std::slice::from_ref(&edit)).already, 1, "replayed twice, the same project");

    let report = replay_all(&mut p, std::slice::from_ref(&delete));
    assert_eq!((report.applied, report.conflicts.len()), (2, 0), "{:?}", report.conflicts);
    assert!(p.devices.get("-K2").is_none() && p.names.get("-K2").is_none());
    let again = replay_all(&mut p, std::slice::from_ref(&delete));
    assert_eq!((again.applied, again.already, again.conflicts.len()), (0, 2, 0), "{:?}", again.conflicts);

    // The undo gives the device back under the tag of the line: its id is free again.
    let report = replay_all(&mut p, std::slice::from_ref(&undo));
    assert_eq!((report.applied, report.conflicts.len()), (2, 0), "{:?}", report.conflicts);
    assert_eq!((p.names.get("-K1"), p.devices.get("-K1").map(|d| d.description.as_str())), (Some(&77), Some("Fan")));
}

/// A row op of version 2 whose device is gone while another device holds its tag is a conflict,
/// not a change of that other device.
#[test]
fn a_device_row_of_version_2_never_changes_another_device_of_its_tag() {
    let base = with_device();
    let mut changed = base.clone();
    changed.devices.get_mut("-K1").unwrap().description = "Fan".into();
    let edit = line_between(1, &base, &changed);
    let mut p = base.clone();
    p.names.insert("-K1".into(), 88);
    p.adopt_device_id("-K1");
    let report = replay_all(&mut p, &[edit]);
    assert_eq!((report.applied, report.conflicts.len()), (0, 1));
    assert_eq!(p.devices.get("-K1").unwrap().description, "Pump");
}

/// A row created in a step carries the id the step binds to its tag: the create line replayed again
/// after the device was renamed finds it done, rather than creating a second row under the old tag.
#[test]
fn a_created_device_row_replayed_after_a_rename_is_not_created_again() {
    let base = project();
    let create = line_between(1, &base, &with_device());
    assert!(create.to_json().contains(r#""tag":"-K1","id":77"#), "{}", create.to_json());
    let create: Line = serde_json::from_str(&create.to_json()).unwrap();
    let mut p = base.clone();
    let report = replay_all(&mut p, std::slice::from_ref(&create));
    assert_eq!((report.applied, report.conflicts.len()), (2, 0), "{:?}", report.conflicts);
    TypedOp::RenameDevice { id: 77, before: "-K1".into(), after: "-K2".into() }.apply(&mut p).unwrap();
    let again = replay_all(&mut p, std::slice::from_ref(&create));
    assert_eq!((again.applied, again.already, again.conflicts.len()), (0, 2, 0), "{:?}", again.conflicts);
    assert!(p.devices.get("-K1").is_none() && p.names.get("-K1").is_none());
    assert_eq!(p.devices.get("-K2").map(|d| d.description.as_str()), Some("Pump"));
}

/// Only the tag of a symbol may name a device by id: an id read for the text of another property
/// is a conflict, never a text with the mark of an id in the project.
#[test]
fn an_id_in_the_text_of_another_property_is_a_conflict() {
    let mut p = project();
    p.names.insert("-K1".into(), 77);
    let text = line(1, vec![TypedOp::SetProp { object: 11, page: PAGE, prop: PropRef::SymbolLabel, before: Value::Text(String::new()), after: Value::Text("-K1".into()) }]).to_json();
    let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["v"] = 2.into();
    v["ops"][0]["typed"]["set_prop"]["after"]["text"] = 77.into();
    let read: Line = serde_json::from_value(v).unwrap();
    let report = replay_all(&mut p, &[read]);
    assert_eq!((report.applied, report.conflicts.len()), (0, 1));
    assert_eq!(report.conflicts[0].target, "device:?77");
    assert_eq!(p.pages[0].symbols[0].label, "");
}

/// The conflict of a device named by its id is shown and taken under the tag the device has now,
/// also when it was renamed after the conflict was found.
#[test]
fn a_conflict_of_a_device_renamed_since_follows_its_id() {
    let base = with_device();
    let mut changed = base.clone();
    changed.devices.get_mut("-K1").unwrap().description = "Fan".into();
    let edit: Line = serde_json::from_str(&line_between(1, &base, &changed).to_json()).unwrap();
    let mut p = base.clone();
    p.devices.get_mut("-K1").unwrap().description = "Valve".into();
    let mut report = replay_all(&mut p, &[edit]);
    assert_eq!(report.conflicts.len(), 1);
    TypedOp::RenameDevice { id: 77, before: "-K1".into(), after: "-K2".into() }.apply(&mut p).unwrap();
    report.settle(&p);
    let conflict = &report.conflicts[0];
    assert_eq!(conflict.target, "device:-K2");
    assert_eq!(conflict.values(&p), (Some("Valve".into()), Some("Fan".into())));
    assert!(matches!(conflict.take(&mut p), Retaken::Put(_)));
    assert_eq!((p.devices.get("-K2").map(|d| d.description.as_str()), p.devices.get("-K1")), (Some("Fan"), None));
}

/// A conflict a later line settles is none: the files hold the last value already, or the change was taken back.
#[test]
fn a_conflict_the_later_lines_settle_is_dropped() {
    let rename = |before: &str, after: &str| TypedOp::SetProp { object: PAGE, page: PROJECT, prop: PropRef::PageName, before: Value::Text(before.into()), after: Value::Text(after.into()) };
    // A fold wrote the page but not the folded number: the files hold the value of the last line.
    let mut p = project();
    p.pages[0].name = "B".into();
    let mut report = replay_all(&mut p, &[line(1, vec![rename("", "A")]), line(2, vec![rename("A", "B")])]);
    report.settle(&p);
    assert!(report.conflicts.is_empty(), "{:?}", report.conflicts);
    assert_eq!(p.pages[0].name, "B");
    // Renamed and undone, while a pull renamed the page: the journal changed nothing.
    let mut p = project();
    p.pages[0].name = "T".into();
    let mut report = replay_all(&mut p, &[line(1, vec![rename("1", "A")]), line(2, vec![rename("A", "1")])]);
    report.settle(&p);
    assert!(report.conflicts.is_empty(), "{:?}", report.conflicts);
    // A later change of another property settles nothing.
    let before = project();
    let mut first = before.clone();
    first.pages[0].texts[0].text = "A".into();
    let mut second = first.clone();
    second.pages[0].texts[0].size = 4.0;
    let mut p = before.clone();
    p.pages[0].texts[0].text = "Valve".into();
    let mut report = replay_all(&mut p, &[line_between(1, &before, &first), line_between(2, &first, &second)]);
    report.settle(&p);
    assert_eq!((report.conflicts.len(), p.pages[0].texts[0].size), (1, 4.0));
}

#[test]
fn a_conflict_of_a_key_with_a_slash_or_a_comma_gives_its_values() {
    use serde_json::json;
    let ids = |id: &str| FieldValue::library_ids([("symbol".to_string(), [("Pump 1/2, ~left".to_string(), id.to_string())].into())].into());
    let mut p = project();
    TypedOp::set_field(FieldValue::library_ids(Default::default()), ids("theirs")).apply(&mut p).unwrap();
    let report = replay_all(&mut p, &[line(1, vec![TypedOp::set_field(ids("before"), ids("ours"))])]);
    assert_eq!(report.conflicts.len(), 1);
    assert_eq!(report.conflicts[0].values(&p), (Some(json!("theirs")), Some(json!("ours"))));
    assert_eq!(path_text(&report.conflicts[0].property), "/library_ids/symbol/Pump 1/2, ~left");
}

#[test]
fn the_values_of_a_conflict_never_show_the_mark_of_a_device_id() {
    let tag = |id: u64| Value::Text(format!("{}{id}", crate::model::structure_refs::PENDING_MARK));
    let mut p = project();
    let op = TypedOp::SetProp { object: 11, page: PAGE, prop: PropRef::SymbolTag, before: Value::Text(String::new()), after: tag(77) };
    let report = replay_all(&mut p, &[line(1, vec![op])]);
    assert_eq!(report.conflicts.len(), 1);
    assert_eq!(report.conflicts[0].values(&p).1, Some("?77".into()));
    assert!(matches!(report.conflicts[0].take(&mut p), Retaken::Not));
}

#[test]
fn the_counter_of_the_ids_never_goes_back() {
    let count = |before, after| TypedOp::set_field(FieldValue::next_id(before), FieldValue::next_id(after));
    let mut p = project();
    p.next_id = 20;
    let report = replay_all(&mut p, &[line(1, vec![count(10, 11)])]);
    assert_eq!((p.next_id, report.already, report.conflicts.len()), (20, 1, 0));
}

/// A project with a record of a plugin.
fn with_record() -> Project {
    use crate::model::records::{MergeRule, Record};
    let mut prj = Project::default();
    let fields = [("a", 1), ("b", 1), ("limit", 1)].map(|(k, v)| (k.to_string(), v.into())).into();
    prj.records.insert(500, Record { kind: "probe.point".into(), fields, merge: [("limit".to_string(), MergeRule::Max)].into() });
    prj
}

/// The op that sets `fields` of the record as `prj` holds it.
fn set_record(prj: &Project, fields: &[(&str, i64)]) -> TypedOp {
    let before = prj.records[&500].clone();
    let mut after = before.clone();
    fields.iter().for_each(|(f, v)| after.put(f, Some(&(*v).into())));
    TypedOp::Record { id: 500, before: Some(Box::new(before)), after: Some(Box::new(after)) }
}

#[test]
fn a_record_change_is_taken_back_past_a_change_of_another_field() {
    use crate::engine::writes::writes;
    let mut prj = with_record();
    let a = set_record(&prj, &[("a", 2)]);
    a.apply(&mut prj).unwrap();
    let b = set_record(&prj, &[("b", 3)]);
    b.apply(&mut prj).unwrap();
    assert!(writes(&Op::Typed(a.clone())).iter().all(|w| writes(&Op::Typed(b.clone())).iter().all(|x| x.target != w.target)));
    a.inverse().apply(&mut prj).unwrap();
    assert_eq!((&prj.records[&500].fields["a"], &prj.records[&500].fields["b"]), (&1.into(), &3.into()));
    assert!(a.inverse().apply(&mut prj).is_err(), "the field is not what the op left");
    // The difference of two projects is one op per record; a delete comes back whole.
    let mut gone = prj.clone();
    gone.records.clear();
    let ops = diff(&prj, &gone);
    assert!(matches!(ops.as_slice(), [TypedOp::Record { id: 500, after: None, .. }]), "{ops:?}");
    let before = prj.clone();
    ops[0].apply(&mut prj).unwrap();
    assert!(prj.records.is_empty());
    ops[0].inverse().apply(&mut prj).unwrap();
    assert_eq!(prj.records, before.records);
}

#[test]
fn a_record_change_is_replayed_by_the_merge_rules_of_its_fields() {
    let base = with_record();
    let mut prj = base.clone();
    set_record(&base, &[("b", 3), ("limit", 9)]).apply(&mut prj).unwrap();
    // Another field, and one whose rule takes the greater value.
    let op = set_record(&base, &[("a", 2), ("limit", 5)]);
    let read: TypedOp = serde_json::from_str(&serde_json::to_string(&op).unwrap()).unwrap();
    assert_eq!(read, op, "as the journal keeps it");
    assert!(matches!(replay_op(&mut prj, &read), Outcome::Applied(_)));
    assert_eq!(serde_json::to_value(&prj.records[&500].fields).unwrap(), serde_json::json!({ "a": 2, "b": 3, "limit": 9 }));
    // A field without a rule: a conflict whose op sets the other value and nothing else.
    match replay_op(&mut prj, &set_record(&base, &[("b", 4)])) {
        Outcome::Conflict(target, property, Some(op)) => {
            assert_eq!((target.as_str(), property.as_str()), ("record:500", "b"));
            op.apply(&mut prj).unwrap();
            assert_eq!(serde_json::to_value(&prj.records[&500].fields).unwrap(), serde_json::json!({ "a": 2, "b": 4, "limit": 9 }));
        }
        _ => panic!("no conflict"),
    }
    // Beside a conflict the rule of another field still holds.
    match replay_op(&mut prj, &set_record(&base, &[("b", 7), ("limit", 5)])) {
        Outcome::Conflict(_, property, Some(op)) => {
            assert_eq!(property, "b");
            op.apply(&mut prj).unwrap();
            assert_eq!(serde_json::to_value(&prj.records[&500].fields).unwrap(), serde_json::json!({ "a": 2, "b": 7, "limit": 9 }));
        }
        _ => panic!("no conflict"),
    }
}

#[test]
fn new_merge_rules_of_a_record_are_replayed() {
    use crate::model::records::MergeRule;
    let base = with_record();
    let mut after = base.records[&500].clone();
    after.merge.insert("a".into(), MergeRule::Min);
    let op = TypedOp::Record { id: 500, before: Some(Box::new(base.records[&500].clone())), after: Some(Box::new(after.clone())) };
    let mut prj = base.clone();
    set_record(&base, &[("b", 3)]).apply(&mut prj).unwrap();
    assert!(matches!(replay_op(&mut prj, &op), Outcome::Applied(_)));
    assert_eq!((&prj.records[&500].merge, &prj.records[&500].fields["b"]), (&after.merge, &3.into()));
}

#[test]
fn replayed_as_theirs_only_the_rows_of_a_list_the_line_changed_are_put() {
    use crate::model::structure::{Aspect, StructureSegment};
    let segment = |id, identifier: &str| StructureSegment { id, aspect: Aspect::Location, identifier: identifier.into(), description: String::new(), defined: false, sort_key: String::new() };
    let with = |segments: &[(u64, &str)]| {
        let mut p = project();
        p.structures.segments = segments.iter().map(|(id, text)| segment(*id, text)).collect();
        p
    };
    let replayed = |now: &[(u64, &str)], before: &[(u64, &str)], after: &[(u64, &str)]| {
        let mut p = with(now);
        replay_theirs(&mut p, &line_between(1, &with(before), &with(after)), &mut Report::default());
        p.structures.segments.iter().map(|s| (s.id, s.identifier.clone())).collect::<Vec<_>>()
    };
    let owned = |rows: &[(u64, &str)]| rows.iter().map(|(id, text)| (*id, text.to_string())).collect::<Vec<_>>();
    assert_eq!(replayed(&[], &[(1, "A1")], &[(1, "A1"), (2, "A2")]), owned(&[(2, "A2")]));
    assert_eq!(replayed(&[(3, "A0")], &[(1, "A1"), (3, "A0")], &[(1, "A1")]), owned(&[]));
    // A level comes with the one above it.
    assert_eq!(replayed(&[], &[(1, "A1")], &[(1, "A1"), (2, "A1.B")]), owned(&[(1, "A1"), (2, "A1.B")]));
}

#[test]
fn rows_are_merged_in_the_order_of_the_side_that_moved_them() {
    let merged = |b: &str, a: &str, n: &str| {
        let list = |ids: &str| Json::Array(ids.bytes().map(|id| serde_json::json!({ "id": id })).collect());
        let (b, a, n) = (list(b), list(a), list(n));
        let rows = merge_rows(&rows_of(Some(&b)).unwrap(), &rows_of(Some(&a)).unwrap(), &rows_of(Some(&n)).unwrap());
        String::from_utf8(rows.iter().map(|r| r["id"].as_u64().unwrap() as u8).collect()).unwrap()
    };
    assert_eq!(merged("abc", "axbc", "cab"), "caxb");
    assert_eq!(merged("abc", "cba", "abcy"), "cyba");
    assert_eq!(merged("abc", "ab", "xabc"), "xab");
}

/// Each id of an exchange is on two tags or none while the line is replayed: the tags of the line say which one gets it.
#[test]
fn ids_exchanged_between_tags_are_replayed_on_their_own_tags() {
    let names = |ids: &[(&str, u64)]| {
        let mut p = project();
        ids.iter().for_each(|(tag, id)| _ = p.names.insert((*tag).into(), *id));
        p
    };
    for (before, after) in [
        (names(&[("-K1", 77), ("-K2", 78)]), names(&[("-K1", 78), ("-K2", 77)])),
        (names(&[("-K1", 77), ("-K2", 78), ("-K3", 79)]), names(&[("-K1", 78), ("-K2", 79), ("-K3", 77)])),
        (names(&[("-K1", 77), ("-K2", 78), ("-K3", 79)]), names(&[("-K1", 79), ("-K2", 77), ("-K3", 78)])),
    ] {
        let line = line_between(1, &before, &after);
        let mut p = before.clone();
        for time in ["once", "twice"] {
            let report = replay_all(&mut p, std::slice::from_ref(&line));
            assert!(report.conflicts.is_empty(), "{time}: {report:?}");
            assert_eq!(p.names, after.names, "{time}");
        }
    }
}
