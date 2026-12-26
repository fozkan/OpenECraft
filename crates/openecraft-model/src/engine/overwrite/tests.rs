use super::*;
use crate::engine::object::{Place, PropRef, Value};
use crate::engine::{diff, Engine, Origin};
use crate::history::History;
use crate::model::{Page, PageKind};

const ME: ClientId = ClientId(0);

fn project() -> Project {
    let mut p = Project { next_id: 3, ..Project::default() };
    p.pages = vec![Page::new(1, "1", "", PageKind::Schematic), Page::new(2, "2", "", PageKind::Schematic)].into();
    p
}

/// A step of `h` that changes `prj` by `f`.
fn step(h: &mut History, prj: &mut Project, f: impl Fn(&mut Project)) {
    let mut next = prj.clone();
    f(&mut next);
    let ops = diff(prj, &next).into_iter().map(Op::Typed).collect();
    assert!(h.track_ops(&next, ops, "edit"));
    *prj = next;
}

/// The change `f` of another client, brought by a sync.
fn sync(h: &mut History, prj: &mut Project, f: impl Fn(&mut Project)) {
    let after = |p: &Project| {
        let mut p = p.clone();
        f(&mut p);
        p
    };
    h.rebase_over(prj, &after, &after, Some(&|_| Some((ClientId(7), Who { author: "Bob".into(), time: String::new() }))));
}

fn name(p: &mut Project, id: u64, name: &str) {
    p.pages.iter_mut().filter(|p| p.id == id).for_each(|p| p.name = name.into());
}

#[test]
fn a_property_the_others_changed_keeps_its_step_from_the_undo_and_leaves_the_rest() {
    let mut prj = project();
    let mut h = History::new(&prj);
    step(&mut h, &mut prj, |p| {
        name(p, 1, "a");
        name(p, 2, "b");
    });
    sync(&mut h, &mut prj, |p| name(p, 1, "theirs"));
    let notice = h.undo(&mut prj).expect("refused");
    assert!(notice.contains("Bob changed") && notice.contains("Undo the rest"), "{notice}");
    // A rebase that is no change of others keeps the refusal.
    h.rebase(&mut prj, |p| {
        let mut p = p.clone();
        p.info.id = "x".into();
        p
    });
    assert!(h.can_undo_rest() && h.undo(&mut prj).is_some());
    assert_eq!(h.undo_rest(&mut prj), None);
    assert_eq!((prj.pages[0].name.as_str(), prj.pages[1].name.as_str()), ("theirs", "2"));
    assert!(!h.can_undo());
}

/// Told once, the next redo makes what of the step nobody else changed.
#[test]
fn a_redo_the_others_overwrote_a_part_of_is_not_refused_for_good() {
    let mut prj = project();
    let mut h = History::new(&prj);
    step(&mut h, &mut prj, |p| {
        name(p, 1, "a");
        name(p, 2, "b");
    });
    assert_eq!(h.undo(&mut prj), None);
    sync(&mut h, &mut prj, |p| name(p, 1, "theirs"));
    assert!(h.redo(&mut prj).expect("refused").contains("Bob changed"));
    assert_eq!(prj.pages[1].name, "2");
    assert_eq!(h.redo(&mut prj), None);
    assert_eq!((prj.pages[0].name.as_str(), prj.pages[1].name.as_str()), ("theirs", "b"));
    assert!(!h.can_redo());
}

#[test]
fn a_change_beside_the_step_and_the_next_id_of_others_refuse_nothing() {
    let mut prj = project();
    let mut h = History::new(&prj);
    step(&mut h, &mut prj, |p| {
        p.next_id = 4;
        p.pages.push(Page::new(3, "3", "", PageKind::Schematic));
    });
    step(&mut h, &mut prj, |p| name(p, 1, "a"));
    sync(&mut h, &mut prj, |p| {
        p.next_id = p.next_id.max(5);
        p.pages.iter_mut().filter(|p| p.id == 1).for_each(|p| p.description = "theirs".into());
    });
    assert_eq!((h.undo(&mut prj), h.undo(&mut prj)), (None, None));
    assert_eq!((prj.pages.len(), prj.pages[0].name.as_str(), prj.pages[0].description.as_str()), (2, "1", "theirs"));
}

#[test]
fn a_page_the_others_drew_on_since_is_not_taken_away() {
    let mut prj = project();
    let mut h = History::new(&prj);
    step(&mut h, &mut prj, |p| p.pages.push(Page::new(3, "3", "", PageKind::Schematic)));
    sync(&mut h, &mut prj, |p| p.pages.iter_mut().filter(|p| p.id == 3).for_each(|p| p.description = "theirs".into()));
    assert!(h.undo(&mut prj).expect("refused").contains("Bob"));
    assert_eq!(prj.pages.len(), 3);
    assert!(!h.can_undo(), "told once: nothing of the step can be taken back");
}

/// A page number given automatically is marked in its step; the mark is no rest of it.
#[test]
fn a_page_number_the_others_changed_leaves_no_step_of_its_mark_alone() {
    let mut prj = project();
    let mut h = History::new(&prj);
    step(&mut h, &mut prj, |p| name(p, 2, "b"));
    step(&mut h, &mut prj, |p| p.give_page_number(0, "7".into()));
    prj.numbering.given.clear();
    sync(&mut h, &mut prj, |p| name(p, 1, "theirs"));
    assert!(!h.can_undo_rest());
    assert!(h.undo(&mut prj).expect("refused").contains("Bob changed"));
    // Told once: the step before it can be undone.
    assert_eq!(h.undo(&mut prj), None);
    assert_eq!((prj.pages[0].name.as_str(), prj.pages[1].name.as_str()), ("theirs", "2"));
    assert!(!h.can_undo());
}

#[test]
fn a_write_of_others_in_the_session_still_refuses_after_a_rebase() {
    let mut e = Engine::new(project());
    let rename = |e: &Engine, client, page, name: &str| Txn::new(client, Origin::Editor, "rename", 0, vec![Op::Typed(TypedOp::set(e.project(), page, PropRef::PageName, Value::Text(name.into())).unwrap())]);
    e.apply(rename(&e, ME, 2, "b")).unwrap();
    e.apply(rename(&e, ME, 1, "a")).unwrap();
    e.apply(rename(&e, ClientId(7), 1, "theirs")).unwrap();
    e.rebase(ME, Origin::Editor, 0, Project::clone);
    let conflicts = e.undo_conflicts(ME);
    assert_eq!((conflicts.len(), conflicts[0].by), (1, ClientId(7)));
    assert!(e.undo(ME, 0).is_err());
    assert!(e.drop_overwritten(ME, false) && !e.drop_overwritten(ME, false));
    assert!(e.undo(ME, 0).unwrap().is_some());
    assert_eq!((e.project().pages[0].name.as_str(), e.project().pages[1].name.as_str()), ("theirs", "2"));
}

#[test]
fn ops_meet_on_one_property_or_a_whole_object() {
    let set = |object, prop, text: &str| TypedOp::SetProp { object, page: PROJECT, prop, before: Value::Text(String::new()), after: Value::Text(text.into()) };
    let page = |id| TypedOp::Delete { at: Place { parent: PROJECT, index: 0 }, object: Object::Page(Box::new(Page::new(id, "", "", PageKind::Schematic))) };
    let named = set(1, PropRef::PageName, "a");
    assert!(meet(&named, &set(1, PropRef::PageName, "b")) && meet(&named, &page(1)));
    assert!(!meet(&named, &set(1, PropRef::PageDescription, "b")) && !meet(&named, &page(2)));
}

#[test]
fn a_row_of_a_list_the_others_did_not_change_can_be_undone() {
    let mut prj = project();
    prj.cables = vec![Default::default()];
    prj.cables[0].id = 10;
    let mut h = History::new(&prj);
    let cable = |id, tag: &str| crate::model::Cable { id, tag: tag.into(), ..Default::default() };
    step(&mut h, &mut prj, |p| p.cables.push(cable(11, "-W1")));
    // Another client's cable, as the replay of its line puts it over every state.
    let mut theirs = prj.clone();
    theirs.cables.push(cable(12, "-W2"));
    let line = crate::engine::journal::Line::at(1, 7, "", &Txn::new(ClientId(7), Origin::Editor, "add", 0, diff(&prj, &theirs).into_iter().map(Op::Typed).collect()), 0);
    let after = |p: &Project| {
        let mut p = p.clone();
        crate::engine::replay::replay_theirs(&mut p, &line, &mut Default::default());
        p
    };
    h.rebase_over(&mut prj, &after, &after, Some(&|_| Some((ClientId(7), Who { author: "Bob".into(), time: String::new() }))));
    assert_eq!(h.undo(&mut prj), None);
    assert_eq!(prj.cables.iter().map(|c| c.id).collect::<Vec<_>>(), [10, 12]);
}

#[test]
fn the_notice_of_a_change_without_a_name_is_a_sentence_of_its_own() {
    use crate::engine::writes::{notice, redo_notice};
    let by = |by, author: &str| Conflict { target: Target::Parts, prop: None, by, who: Some(Who { author: author.into(), time: String::new() }) };
    let prj = Project::default();
    let unnamed = [by(super::super::UNKNOWN, "")];
    assert!(notice(&unnamed, &prj).ends_with("Not undone: another program or user changed parts since this step"));
    assert!(redo_notice(&unnamed, &prj).ends_with("Not redone: another program or user changed parts since the undo"));
    let both = notice(&[by(super::super::UNKNOWN, ""), by(ClientId(7), "Bob")], &prj);
    assert!(both.contains("Not undone: Bob changed parts since this step\nNot undone: another program"), "{both}");
}
