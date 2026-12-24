use super::*;
use openecraft_core::engine::journal::Line;
use openecraft_core::engine::object::{Object, PROJECT};
use openecraft_core::engine::replay::{replay, Report};
use openecraft_core::engine::{ClientId, Op, Origin, PropRef, Txn, TypedOp, Value};
use openecraft_core::model::{Page, SymbolInst, TextItem};

fn line(ops: Vec<TypedOp>) -> Line {
    let txn = Txn::new(ClientId(1), Origin::Editor, "test", 0, ops.into_iter().map(Op::Typed).collect());
    Line::at(1, 1, "a1b2", &txn, 0)
}

fn named_page(id: u64, name: &str) -> Page {
    let mut page = Page::default();
    page.id = id;
    page.name = name.into();
    page
}

fn project() -> Project {
    let symbol = SymbolInst { id: 11, tag: "-K1".into(), ..Default::default() };
    let text = TextItem { id: 17, text: "Pump".into(), ..Default::default() };
    let mut page = named_page(100, "3");
    page.symbols = vec![symbol];
    page.texts = vec![text];
    Project { pages: vec![page].into(), ..Default::default() }
}

fn conflicts(p: &mut Project, ops: Vec<TypedOp>) -> Vec<Conflict> {
    let mut report = Report::default();
    replay(p, &line(ops), &mut report);
    report.conflicts
}

#[test]
fn a_row_names_the_object_its_page_and_both_values() {
    let mut p = project();
    p.pages[0].name = "Theirs".into();
    let rename = TypedOp::SetProp { object: 100, page: PROJECT, prop: PropRef::PageName, before: Value::Text("3".into()), after: Value::Text("Ours".into()) };
    let mut text = p.pages[0].texts[0].clone();
    let before = Object::Text(Box::new(text.clone()));
    text.text = "Pump 2".into();
    let update = TypedOp::Update { object: 17, page: 100, before, after: Object::Text(Box::new(text)) };
    p.pages[0].texts[0].text = "Valve".into();
    let found = conflicts(&mut p, vec![rename, update]);
    let rows = en(|| rows(&p, &found));
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].index, rows[0].subject.as_str(), rows[0].property.as_str()), (0, "Page Theirs", "PageName"));
    assert_eq!((rows[0].files.as_deref(), rows[0].journal.as_deref(), rows[0].takes), (Some("Theirs"), Some("Ours"), true));
    assert_eq!((rows[1].subject.as_str(), rows[1].property.as_str()), ("Text on page Theirs", "/text/text"));
    assert_eq!((rows[1].files.as_deref(), rows[1].journal.as_deref()), (Some("Valve"), Some("Pump 2")));
}

#[test]
fn a_row_of_an_object_that_is_gone_cannot_take_the_journals_value() {
    let mut p = project();
    let moved = TypedOp::SetProp { object: 11, page: 100, prop: PropRef::SymbolTag, before: Value::Text("-K1".into()), after: Value::Text("-K2".into()) };
    p.pages[0].symbols.clear();
    let found = conflicts(&mut p, vec![moved]);
    let rows = en(|| rows(&p, &found));
    assert_eq!((rows[0].subject.as_str(), rows[0].files.as_deref(), rows[0].journal.as_deref(), rows[0].takes), ("Object 11", None, Some("-K2"), false));
}

#[test]
fn a_device_row_is_named_by_its_tag_and_a_value_that_is_no_text_is_json() {
    let mut p = project();
    let id = TypedOp::DeviceId { tag: "-K1".into(), before: None, after: Some(7) };
    p.names.insert("-K1".into(), 9);
    let found = conflicts(&mut p, vec![id]);
    let rows = en(|| rows(&p, &found));
    assert_eq!((rows[0].subject.as_str(), rows[0].files.as_deref(), rows[0].journal.as_deref(), rows[0].takes), ("Device -K1", Some("9"), Some("7"), true));
}

fn en<R>(f: impl FnOnce() -> R) -> R {
    openecraft_i18n::with_lang(openecraft_i18n::Lang::En, f)
}

#[test]
fn a_create_that_cannot_be_put_names_its_place_and_a_move_shows_page_and_position() {
    use openecraft_core::engine::object::Place;
    let mut p = project();
    // Created on a page a pull removed.
    let symbol = Object::Symbol(Box::new(SymbolInst { id: 50, tag: "-K5".into(), ..Default::default() }));
    let create = TypedOp::Create { at: Place { parent: 200, index: 0 }, object: symbol };
    let found = conflicts(&mut p, vec![create]);
    let r = en(|| rows(&p, &found));
    assert_eq!((r[0].property.as_str(), r[0].files.as_deref(), r[0].takes), ("Place", None, false));
    // Moved to a page while a pull put it elsewhere on its own.
    let mut p = project();
    p.pages.push(named_page(200, "4"));
    p.pages[0].texts.push(TextItem { id: 18, ..Default::default() });
    let moved = TypedOp::Move { object: 17, from: Place { parent: 100, index: 0 }, to: Place { parent: 200, index: 0 } };
    let found = conflicts(&mut p, vec![TypedOp::Reorder { object: 17, parent: 100, from: 0, to: 1 }]);
    assert!(found.is_empty());
    let found = conflicts(&mut p, vec![moved]);
    let r = en(|| rows(&p, &found));
    assert_eq!((r[0].property.as_str(), r[0].files.as_deref(), r[0].journal.as_deref()), ("Place", Some("Page 3, position 2"), Some("Page 4, position 1")));
}

#[test]
fn take_ops_takes_two_conflicts_of_one_object_one_after_the_other() {
    let before = project();
    let update = |from: &TextItem, to: &TextItem| TypedOp::Update { object: 17, page: 100, before: Object::Text(Box::new(from.clone())), after: Object::Text(Box::new(to.clone())) };
    let first = TextItem { text: "A".into(), ..before.pages[0].texts[0].clone() };
    let second = TextItem { size: 4.0, ..first.clone() };
    let mut p = before.clone();
    p.pages[0].texts[0].text = "Valve".into();
    p.pages[0].texts[0].size = 5.0;
    let mut report = Report::default();
    replay(&mut p, &line(vec![update(&before.pages[0].texts[0], &first)]), &mut report);
    replay(&mut p, &line(vec![update(&first, &second)]), &mut report);
    report.settle(&p);
    assert_eq!(report.conflicts.len(), 2);
    let ops = take_ops(&p, &report.conflicts, &[1, 0, 1]).unwrap();
    for op in &ops {
        op.apply(&mut p).unwrap();
    }
    assert_eq!((p.pages[0].texts[0].text.as_str(), p.pages[0].texts[0].size), ("A", 4.0));
    assert!(en(|| take_ops(&p, &report.conflicts, &[5])).unwrap_err().contains('5'));
}

#[test]
fn take_ops_takes_a_conflict_that_needs_one_taken_before_it() {
    use openecraft_core::engine::object::Place;
    let p = project();
    let page = Object::Page(Box::new(named_page(200, "4")));
    let create = TypedOp::Create { at: Place { parent: PROJECT, index: 1 }, object: page };
    let moved = TypedOp::Move { object: 17, from: Place { parent: 100, index: 0 }, to: Place { parent: 200, index: 0 } };
    let conflict = |target: &str, property: &str, op: &TypedOp| Conflict { seq: 1, target: target.into(), property: property.into(), ours: Some(op.clone()), line: op.clone() };
    let found = vec![conflict("200", "", &create), conflict("17", "place", &moved)];
    let ops = en(|| take_ops(&p, &found, &[0, 1])).unwrap();
    let mut next = p.clone();
    for op in &ops {
        op.apply(&mut next).unwrap();
    }
    assert_eq!((next.pages.len(), next.pages[1].texts.len()), (2, 1), "the page taken first holds the text moved onto it");
}

#[test]
fn conflicts_that_wait_are_joined_by_those_found_later() {
    let rename = |after: &str| TypedOp::SetProp { object: 100, page: PROJECT, prop: PropRef::PageName, before: Value::Text("3".into()), after: Value::Text(after.into()) };
    let named = |name: &str| {
        let mut p = project();
        p.pages[0].name = name.into();
        p
    };
    let waiting = conflicts(&mut named("Theirs"), vec![rename("Ours")]);
    // The files changed the value once more: the op is built over it.
    let joined = join(waiting.clone(), Vec::new(), &named("Theirs"), &named("Again"));
    assert_eq!(joined.len(), 1);
    assert!(joined[0].ours.as_ref().unwrap().apply(&mut named("Again")).is_ok());
    // They hold the journal's value now: nothing to decide.
    assert!(join(waiting.clone(), Vec::new(), &named("Theirs"), &named("Ours")).is_empty());
    // Edited here since: it stays and does not fit.
    let edited = join(waiting.clone(), Vec::new(), &named("Edited"), &named("Edited"));
    assert_eq!(edited, waiting);
    assert!(take_ops(&named("Edited"), &edited, &[0]).is_err());
    // One found for the same property takes its place.
    let found = conflicts(&mut named("Again"), vec![rename("Ours again")]);
    let joined = join(edited, found, &named("Edited"), &named("Again"));
    assert_eq!(joined.len(), 1);
    assert_eq!(joined[0].values(&named("Again")).1, Some("Ours again".into()));
}

#[test]
fn an_edit_of_another_property_of_the_object_leaves_the_conflict_open() {
    let mut p = project();
    let before = p.pages[0].texts[0].clone();
    let after = TextItem { text: "Pump 2".into(), ..before.clone() };
    p.pages[0].texts[0].text = "Valve".into();
    let update = TypedOp::Update { object: 17, page: 100, before: Object::Text(Box::new(before)), after: Object::Text(Box::new(after)) };
    let found = conflicts(&mut p, vec![update]);
    // The size is edited since: the text can still be taken.
    p.pages[0].texts[0].size = 9.0;
    assert!(en(|| rows(&p, &found))[0].takes);
    let ops = take_ops(&p, &found, &[0]).unwrap();
    let mut taken = p.clone();
    ops[0].apply(&mut taken).unwrap();
    assert_eq!((taken.pages[0].texts[0].text.as_str(), taken.pages[0].texts[0].size), ("Pump 2", 9.0));
    // The text itself is edited since: it cannot.
    p.pages[0].texts[0].text = "Fan".into();
    assert!(!en(|| rows(&p, &found))[0].takes);
    assert!(take_ops(&p, &found, &[0]).is_err());
}

#[test]
fn a_switch_of_an_option_the_files_do_not_have_names_the_option_and_cannot_be_taken() {
    let mut p = project();
    let switch = TypedOp::SwitchOption { option: "Heating".into(), before: true, after: false };
    let found = conflicts(&mut p, vec![switch]);
    let rows = rows(&p, &found);
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].subject.as_str(), rows[0].property.as_str()), ("Option Heating", "Active"));
    assert_eq!((rows[0].files.as_deref(), rows[0].journal.as_deref(), rows[0].takes), (None, Some("false"), false));
}
