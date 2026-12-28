use openecraft_core::engine::ctx::*;
// uses of the module
use openecraft_core::model::{Page, Project};
use openecraft_core::engine::object::{Object, TypedOp, PROJECT};
use openecraft_core::engine::op::Op;
use openecraft_core::engine::PropRef;
use openecraft_core::engine::Value;
use openecraft_core::engine::{diff, stats, ClientId, Engine, Origin, Txn};
use openecraft_core::model::PageKind;
use openecraft_core::testkit::Kit;
use std::collections::BTreeSet;

/// A project of three pages, the first with two symbols.
fn project() -> Project {
    let mut k = Kit::new();
    k.sym("cb1", 20.0, 40.0, "-F1", "");
    k.sym("cb1", 60.0, 40.0, "-F2", "");
    openecraft_core::ops::add_page(&mut k.prj, PageKind::Schematic, 1);
    openecraft_core::ops::add_page(&mut k.prj, PageKind::Schematic, 1);
    k.prj
}

fn apply_all(prj: &Project, ops: &[TypedOp]) -> Project {
    let mut p = prj.clone();
    ops.iter().for_each(|o| o.apply(&mut p).unwrap());
    p
}

#[test]
fn the_ops_of_a_page_list_change_turn_before_into_after() {
    let before = project();
    let mut after = before.clone();
    after.pages.swap(0, 2);
    after.pages[1].name = "Middle".into();
    after.pages[1].section = 7;
    let gone = after.pages.remove(2);
    let ops = project_ops(&before, &after).unwrap();
    assert!(ops.iter().any(|o| matches!(o, TypedOp::Delete { object: Object::Page(p), .. } if p.id == gone.id)));
    assert!(ops.iter().any(|o| matches!(o, TypedOp::SetProp { prop: PropRef::PageName, .. })));
    assert_eq!(apply_all(&before, &ops), after);
    // The inverse ops bring everything back.
    let back: Vec<TypedOp> = ops.iter().rev().map(TypedOp::inverse).collect();
    assert_eq!(apply_all(&after, &back), before);
}

#[test]
fn a_new_page_and_a_reorder_become_creates_and_reorders() {
    let before = project();
    let mut after = before.clone();
    after.pages.reverse();
    // The counter of ids is a field besides the pages, so it stays.
    let id = before.next_id + 500;
    after.pages.insert(1, Page::new(id, "New", "", PageKind::Schematic));
    let ops = project_ops(&before, &after).unwrap();
    assert!(ops.iter().any(|o| matches!(o, TypedOp::Reorder { .. })));
    assert!(ops.iter().any(|o| matches!(o, TypedOp::Create { object: Object::Page(p), .. } if p.id == id)));
    assert_eq!(apply_all(&before, &ops), after);
}

#[test]
fn a_change_besides_the_pages_is_not_expressed_by_project_ops() {
    let before = project();
    let mut after = before.clone();
    after.next_id += 1;
    assert!(project_ops(&before, &after).is_none());
}

#[test]
fn a_page_field_without_a_property_updates_the_page_after_its_objects() {
    let before = project();
    let mut after = before.clone();
    after.pages[0].kind = PageKind::Cover;
    after.pages[0].name = "Cover".into();
    after.pages[0].symbols.swap(0, 1);
    after.pages[0].symbols[0].label = "moved".into();
    let ops = project_ops(&before, &after).unwrap();
    assert!(ops.iter().any(|o| matches!(o, TypedOp::Reorder { .. })), "{ops:?}");
    assert!(matches!(ops.last(), Some(TypedOp::Update { after: Object::Page(_), .. })), "{ops:?}");
    assert!(!ops.iter().any(|o| matches!(o, TypedOp::SetProp { prop: PropRef::PageName, .. })), "the page is set whole");
    assert_eq!(apply_all(&before, &ops), after);
    let back: Vec<TypedOp> = ops.iter().rev().map(TypedOp::inverse).collect();
    assert_eq!(apply_all(&after, &back), before);
}

#[test]
fn diff_sets_every_other_field_and_the_objects_whole_only_where_ids_repeat() {
    let before = project();
    let mut after = before.clone();
    after.format += 1;
    after.wire_colors = !after.wire_colors;
    after.pages[1].description = "d".into();
    let ops = diff(&before, &after);
    assert!(ops.iter().all(|o| !o.is_whole_objects()), "{ops:?}");
    assert_eq!(ops.iter().filter(|o| matches!(o, TypedOp::SetField { .. })).count(), 2);
    assert_eq!(apply_all(&before, &ops), after);
    assert!(diff(&before, &before).is_empty());
    // Two symbols with one id cannot be told apart: the pages are set whole.
    let mut twins = before.clone();
    let copy = twins.pages[0].symbols[0].clone();
    twins.pages[0].symbols.push(copy);
    let ops = diff(&before, &twins);
    assert!(ops.len() == 1 && ops[0].is_whole_objects(), "{ops:?}");
    assert_eq!(apply_all(&before, &ops), twins);
    let mut elsewhere = before.clone();
    let copy = elsewhere.pages[0].symbols[0].clone();
    elsewhere.pages[1].symbols.push(copy);
    let ops = diff(&before, &elsewhere);
    assert!(ops.len() == 1 && ops[0].is_whole_objects(), "{ops:?}");
    assert_eq!(apply_all(&before, &ops), elsewhere);
    // An id the project holds twice already: a change of the second one does not reach the first, on a page that stays.
    let mut after = elsewhere.clone();
    after.pages[1].symbols[0].tag = "-F9".into();
    let ops = diff(&elsewhere, &after);
    assert_eq!(apply_all(&elsewhere, &ops), after);
}

#[test]
fn edit_records_typed_ops_for_every_change() {
    let mut prj = project();
    let before = prj.clone();
    let mut ctx = Ctx::new(&mut prj);
    ctx.edit(|p| {
        p.pages[1].description = "d".into();
        Ok(())
    })
    .unwrap();
    ctx.edit(|p| {
        p.format += 1;
        Ok(())
    })
    .unwrap();
    assert!(ctx.edit(|p| -> Result<(), String> { p.pages.clear(); Err("no".into()) }).is_err());
    // Two symbols with one id: refused, nothing changes.
    assert!(ctx
        .edit(|p| {
            let twin = p.pages[0].symbols[0].clone();
            p.pages[0].symbols.push(twin);
            Ok(())
        })
        .is_err());
    let ops = ctx.into_ops();
    assert_eq!(ops.len(), 2);
    assert!(matches!(&ops[0], Op::Typed(TypedOp::SetProp { prop: PropRef::PageDescription, .. })));
    assert!(matches!(&ops[1], Op::Typed(TypedOp::SetField { .. })));
    assert_eq!(prj.pages[1].description, "d");
    assert_eq!(prj.pages.len(), before.pages.len(), "a failing edit leaves the project as it was");
    // The engine applies them to the old project and gets the new one, and undoes them.
    let mut e = Engine::new(before.clone());
    e.apply(Txn::new(ClientId::default(), Origin::Cli, "x", 0, ops)).unwrap();
    assert_eq!(*e.project(), prj);
    e.undo(ClientId::default(), 1).unwrap();
    assert_eq!(*e.project(), before);
}

#[test]
fn apply_over_adds_the_fixups_as_typed_ops() {
    let mut prj = project();
    let before = prj.clone();
    let mut ctx = Ctx::new(&mut prj);
    ctx.edit(|p| {
        p.pages[0].name = "A".into();
        Ok(())
    })
    .unwrap();
    let txn = Txn::new(ClientId::default(), Origin::Cli, "typed_one", 0, ctx.into_ops());
    // A fixup after the command, as `structure_boxes::follow` makes.
    prj.next_id += 3;
    let mut e = Engine::new(before.clone()).with_typed(&["typed_one"]);
    e.apply_over(txn, &prj).unwrap();
    assert_eq!(*e.project(), prj);
    assert!(e.log().entries().iter().flat_map(|en| &en.txn.ops).all(|o| matches!(o, Op::Typed(_))));
    e.undo(ClientId::default(), 1).unwrap();
    assert_eq!(*e.project(), before);
}

#[test]
fn apply_over_refuses_a_working_copy_with_a_value_that_is_not_equal_to_itself() {
    // What `Session::edit_typed` does with the copy a tool made: the ops of its diff, then `apply_over`.
    let before = project();
    let mut working = before.clone();
    working.parts.push(openecraft_core::model::Part { number: "X".into(), price: f32::NAN, ..Default::default() });
    let ops = diff(&before, &working).into_iter().map(Op::Typed).collect();
    let txn = Txn::new(ClientId::default(), Origin::Cli, "import", 0, ops);
    let mut e = Engine::new(before.clone());
    assert!(e.apply_over(txn, &working).is_err(), "refused, not a panic");
    assert_eq!(*e.project(), before, "the ops that ran are taken back");
    assert!(e.log().entries().is_empty());
}

#[test]
fn set_create_and_delete_apply_to_the_project_and_record_ops() {
    let mut prj = project();
    let (page, other) = (prj.pages[0].id, prj.pages[1].id);
    let mut ctx = Ctx::new(&mut prj);
    ctx.set(page, PropRef::PageName, Value::Text("N".into())).unwrap();
    // The same value again makes no op.
    ctx.set(page, PropRef::PageName, Value::Text("N".into())).unwrap();
    assert_eq!(ctx.ops().len(), 1);
    ctx.delete(other).unwrap();
    assert!(ctx.delete(other).is_err());
    assert!(ctx.set(other, PropRef::PageName, Value::Text("x".into())).is_err());
    let id = ctx.project().next_id + 1000;
    ctx.create(PROJECT, Object::Page(Box::new(Page::new(id, "1", "", PageKind::Schematic)))).unwrap();
    assert_eq!(ctx.ops().len(), 3);
    assert_eq!((prj.pages[0].name.as_str(), prj.pages.len(), prj.pages.last().unwrap().id), ("N", 3, id));
}

#[test]
fn a_field_op_sets_the_field_checks_the_old_value_and_inverts() {
    use openecraft_core::engine::FieldValue;
    use std::sync::Arc;
    let before = project();
    let mut after = before.clone();
    after.xref.prefix = "#".into();
    let op = TypedOp::SetField { before: Arc::new(FieldValue::xref(before.xref.clone())), after: Arc::new(FieldValue::xref(after.xref.clone())) };
    let mut p = before.clone();
    op.apply(&mut p).unwrap();
    assert_eq!(p, after);
    assert!(op.apply(&mut p).is_err(), "the old value is not there any more");
    op.inverse().apply(&mut p).unwrap();
    assert_eq!(p, before);
    let mismatch = TypedOp::SetField { before: Arc::new(FieldValue::xref(before.xref.clone())), after: Arc::new(FieldValue::wire_colors(true)) };
    assert!(mismatch.apply(&mut p).is_err());
}

#[test]
fn edit_turns_the_fields_into_field_ops() {
    let mut prj = project();
    let mut ctx = Ctx::new(&mut prj);
    ctx.edit(|p| {
        p.xref.prefix = "#".into();
        p.pages[0].name = "First".into();
        Ok(())
    })
    .unwrap();
    assert!(ctx.ops().iter().all(|o| matches!(o, Op::Typed(_))));
    assert!(ctx.ops().iter().any(|o| matches!(o, Op::Typed(TypedOp::SetField { .. }))));
    assert_eq!(ctx.project().xref.prefix, "#");
}

#[test]
fn redo_of_a_whole_table_keeps_the_rows_under_the_ids_of_their_devices() {
    let mut before = project();
    before.sync_device_ids();
    assert!(before.strips.is_empty() && before.names.contains_key("-F1"));
    let mut prj = before.clone();
    let mut ctx = Ctx::new(&mut prj);
    ctx.edit(|p| {
        // A row for a device that already has an id: nothing but the row changes, so no op sets an id.
        p.strips.entry("-F1".into()).or_default();
        Ok(())
    })
    .unwrap();
    let ops = ctx.into_ops();
    assert!(ops.iter().all(|o| !matches!(o, Op::Typed(TypedOp::DeviceId { .. }))), "{ops:?}");
    let mut e = Engine::new(before.clone());
    e.apply(Txn::new(ClientId::default(), Origin::Cli, "x", 0, ops)).unwrap();
    assert!(e.project().device_tables_agree());
    e.undo(ClientId::default(), 1).unwrap();
    assert_eq!(*e.project(), before);
    e.redo(ClientId::default(), 2).unwrap();
    assert_eq!(*e.project(), prj);
    assert!(e.project().device_tables_agree(), "the redone row sits under the id of its device");
    assert_eq!(e.project().strips.id_of("-F1"), e.project().names.get("-F1").copied());
}

/// A project of many pages with symbols, and the index of a page in the middle with a symbol on it.
fn large() -> (Project, usize) {
    let prj = openecraft_core::sample::bench_project(80, 1);
    let at = (prj.pages.len() / 2..).find(|&i| !prj.pages[i].symbols.is_empty()).unwrap();
    (prj, at)
}

#[test]
fn the_ops_of_named_pages_compare_those_pages_only() {
    let (before, at) = large();
    let mut after = before.clone();
    after.pages[at].symbols[0].pos.x += 5.0;
    after.pages[at].name = "Renamed".into();
    let id = after.pages[at].id;
    stats::reset();
    let ops = diff_pages(&before, &after, &[id]);
    let counts = stats::counts();
    assert_eq!((counts.pages_compared, counts.projects_cloned), (1, 0));
    assert_eq!(apply_all(&before, &ops), after);
    // Whole-project comparison finds the same change, at the cost of every page.
    stats::reset();
    assert_eq!(apply_all(&before, &diff(&before, &after)), after);
    assert!(stats::counts().pages_compared >= before.pages.len());
}

#[test]
fn a_diff_of_one_page_copies_that_page_and_no_project() {
    let (before, at) = large();
    let mut after = before.clone();
    after.pages[at].description = "Changed".into();
    stats::reset();
    let ops = diff(&before, &after);
    let counts = stats::counts();
    assert_eq!(counts.projects_cloned, 0, "{counts:?}");
    assert!(counts.pages_cloned <= 1, "{counts:?}");
    assert!(counts.pages_compared >= before.pages.len(), "{counts:?}");
    assert_eq!(apply_all(&before, &ops), after);
}

#[test]
fn named_pages_that_cannot_be_compared_alone_fall_back_to_the_whole_project() {
    let (before, at) = large();
    let mut after = before.clone();
    let gone = after.pages.remove(at).id;
    let ops = diff_pages(&before, &after, &[gone]);
    assert_eq!(apply_all(&before, &ops), after);
}

#[test]
fn a_step_on_named_pages_copies_those_pages_and_no_project() {
    let (mut prj, at) = large();
    let before = prj.clone();
    let id = prj.pages[at].id;
    stats::reset();
    let mut ctx = Ctx::new(&mut prj);
    let n = ctx
        .on_pages(&[id])
        .edit(|p| {
            p.pages[at].symbols[0].pos.x += 5.0;
            let new = p.new_id();
            p.pages[at].texts.push(openecraft_core::model::TextItem { id: new, text: "x".into(), ..Default::default() });
            Ok(2)
        })
        .unwrap();
    assert_eq!(n, 2);
    let counts = stats::counts();
    assert_eq!((counts.projects_cloned, counts.pages_compared), (0, 1));
    assert!(counts.pages_cloned <= 2, "{counts:?}");
    let ops = ctx.into_ops();
    // The ops are the step: they turn the project before into the one after, and back.
    let mut again = before.clone();
    ops.iter().for_each(|o| o.apply(&mut again).unwrap());
    assert_eq!(again, prj);
    ops.iter().rev().for_each(|o| o.inverse().apply(&mut again).unwrap());
    assert_eq!(again, before);
    // `edit` copies the project to find the same.
    stats::reset();
    let mut other = before.clone();
    let mut ctx = Ctx::new(&mut other);
    ctx.edit(|p| {
        p.pages[at].symbols[0].pos.x += 5.0;
        Ok(())
    })
    .unwrap();
    assert!(stats::counts().projects_cloned >= 1);
}

#[test]
fn a_failing_step_on_named_pages_changes_nothing() {
    let (mut prj, at) = large();
    let before = prj.clone();
    let id = prj.pages[at].id;
    let mut ctx = Ctx::new(&mut prj);
    let r: Result<(), String> = ctx.on_pages(&[id])
        .edit(|p| {
        p.pages[at].symbols[0].pos.x += 5.0;
        p.new_id();
        Err("no".into())
    });
    assert_eq!(r, Err("no".to_string()));
    assert!(ctx.ops().is_empty());
    drop(ctx);
    assert_eq!(prj, before);
}

#[test]
fn a_step_beside_the_objects_copies_no_pages() {
    let (mut prj, _) = large();
    let before = prj.clone();
    let mut ctx = Ctx::new(&mut prj);
    stats::reset();
    ctx.beside_pages().edit(|p| {
        p.info.name = "Other".into();
        Ok(())
    })
    .unwrap();
    assert_eq!((stats::counts().projects_cloned, stats::counts().pages_compared), (0, 0));
    assert_eq!(ctx.ops().len(), 1);
    let failed: Result<(), String> = ctx.beside_pages().edit(|p| {
        p.info.name = "Third".into();
        Err("no".into())
    });
    assert!(failed.is_err());
    assert_eq!(ctx.project().info.name, "Other");
    ctx.rollback();
    drop(ctx);
    assert_eq!(prj, before);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "added or removed pages")]
fn a_step_on_named_pages_that_adds_a_page_breaks_its_scope() {
    let (mut prj, at) = large();
    let id = prj.pages[at].id;
    let mut ctx = Ctx::new(&mut prj);
    let _: Result<(), String> = ctx.on_pages(&[id]).edit(|p| {
        let extra = p.pages[0].clone();
        p.pages.push(extra);
        Ok(())
    });
}

#[test]
fn a_swap_through_ctx_apply_binds_every_symbol_and_a_rollback_restores_the_bindings() {
    let mut prj = openecraft_core::sample::demo_project();
    prj.sync_device_ids();
    let before = prj.clone();
    let mut swapped = prj.clone();
    openecraft_core::ops::rename_device(&mut swapped, "-K1", "-TMP");
    openecraft_core::ops::rename_device(&mut swapped, "-F1", "-K1");
    openecraft_core::ops::rename_device(&mut swapped, "-TMP", "-F1");
    let tags = |p: &Project| p.pages.iter().flat_map(|pg| &pg.symbols).map(|s| (s.id, s.tag.clone(), s.device.0)).collect::<Vec<_>>();
    let (k1, f1) = (prj.names["-K1"], prj.names["-F1"]);
    let texts: Vec<(u64, &str)> = prj.pages.iter().flat_map(|pg| &pg.symbols).filter_map(|s| match s.tag.as_str() {
        "-K1" => Some((s.id, "-F1")),
        "-F1" => Some((s.id, "-K1")),
        _ => None,
    }).collect();
    let rename = |id: u64, b: &str, a: &str| TypedOp::RenameDevice { id, before: b.into(), after: a.into() };
    // The texts between the renames: taken back, they come back while -K1 has no device.
    let mut ctx = Ctx::new(&mut prj);
    ctx.apply(rename(k1, "-K1", "-TMP")).unwrap();
    for (id, tag) in texts {
        ctx.set(id, PropRef::SymbolTag, Value::Text(tag.into())).unwrap();
    }
    ctx.apply(rename(f1, "-F1", "-K1")).unwrap();
    ctx.apply(rename(k1, "-TMP", "-F1")).unwrap();
    assert_eq!(tags(ctx.project()), tags(&swapped));
    ctx.rollback();
    assert!(prj.refs_agree().0);
    assert_eq!(tags(&prj), tags(&before));
}

#[test]
fn foreign_keys_changed_by_an_edit_become_key_ops() {
    let mut prj = project();
    let (a, b) = (prj.pages[0].id, prj.pages[1].id);
    prj.foreign_keys.put("eplan", "P1", Some(a));
    prj.foreign_keys.put("eplan", "P2", Some(b));
    let before = prj.clone();
    let mut ctx = Ctx::new(&mut prj);
    // The two keys change hands and a key of another system is added, in one step.
    ctx.edit(|p| {
        p.foreign_keys.put("eplan", "P1", Some(b));
        p.foreign_keys.put("eplan", "P2", Some(a));
        p.foreign_keys.put("erp", "4711", Some(a));
        Ok(())
    })
    .unwrap();
    let ops: Vec<TypedOp> = ctx.into_ops().into_iter().map(|o| match o {
        Op::Typed(t) => t,
        o => panic!("{o:?}"),
    }).collect();
    assert!(ops.iter().all(|o| matches!(o, TypedOp::ForeignKey { .. })), "{ops:?}");
    assert_eq!(apply_all(&before, &ops).foreign_keys, prj.foreign_keys);
    let mut back = prj.clone();
    ops.iter().rev().for_each(|o| o.inverse().apply(&mut back).unwrap());
    assert_eq!(back, before);
}

/// `prj` with every page a copy of its own, so that a comparison has to read them all.
fn apart(prj: &Project) -> Project {
    Project { pages: prj.pages.iter().cloned().collect(), ..prj.clone() }
}

/// How many pages `a` and `b` do not share.
fn copied(a: &Project, b: &Project) -> usize {
    a.pages.as_arcs().iter().zip(b.pages.as_arcs()).filter(|(a, b)| !std::sync::Arc::ptr_eq(a, b)).count()
}

type Edit = (&'static str, fn(&mut Project));
type Change<'a> = &'a dyn Fn(&mut Project);

/// Edits of one page, of all, of the list of pages and of what lies beside it, some of which copy pages they leave as they were.
const EDITS: [Edit; 9] = [
    ("change", |p| p.pages[2].description.push('x')),
    ("change by a walk that copies every page", |p| p.pages.iter_mut().enumerate().filter(|(i, _)| *i == 3).for_each(|(_, pg)| pg.description.push('y'))),
    ("delete", |p| _ = p.pages.remove(4)),
    ("move", |p| {
        let pg = p.pages.remove(1);
        p.pages.insert(6, pg);
    }),
    ("duplicate", |p| _ = openecraft_core::transfer::duplicate_pages(p, &[5], None).unwrap()),
    ("a symbol with a tag and its device", |p| {
        let i = p.pages.iter().position(|pg| !pg.symbols.is_empty()).unwrap();
        p.pages[i].symbols[0].set_tag("-Q77");
        p.sync_device_ids();
    }),
    ("rename", |p| {
        let tag = p.pages.iter().flat_map(|pg| &pg.symbols).map(|s| s.tag.clone()).find(|t| p.names.contains_key(t.as_str()) && t != "-Q77").unwrap();
        openecraft_core::ops::rename_device(p, &tag, "-Q88");
    }),
    ("every page", |p| p.pages.iter_mut().for_each(|pg| pg.scale += 1.0)),
    ("beside the pages", |p| p.wire_colors = !p.wire_colors),
];

/// What a page shares with the state before changes how much an edit costs, never what it records or what undo gives back.
#[test]
fn shared_pages_change_no_step_and_no_undo() {
    use openecraft_core::history::History;
    // The project before every edit shared, or with pages of its own; the steps known to hold their ops, or compared whole.
    for (own, known) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut prj = openecraft_core::sample::bench_project(12, 1);
        prj.sync_device_ids();
        let mut h = History::new(&prj);
        let mut states = vec![prj.clone()];
        for round in 0..2 {
            for (name, f) in EDITS {
                if own {
                    prj = apart(&prj);
                }
                let before = prj.clone();
                let mut ctx = Ctx::new(&mut prj);
                ctx.edit(|p| {
                    f(p);
                    Ok(())
                })
                .unwrap_or_else(|e| panic!("{name}: {e}"));
                let ops = ctx.into_ops();
                let mut wanted = before.clone();
                f(&mut wanted);
                assert_eq!(prj, wanted, "{name}");
                let typed: Vec<Op> = diff(&apart(&before), &apart(&wanted)).into_iter().map(Op::Typed).collect();
                assert_eq!(ops, typed, "{name} in round {round}: the ops of a comparison that reads every page");
                h.set_known(known);
                assert!(h.track_ops(&prj, ops, name), "{name}");
                assert_eq!(h.committed(), &prj, "{name}");
                assert_eq!(h.committed().clone().bound_ids(), prj.clone().bound_ids(), "{name}");
                states.push(prj.clone());
            }
        }
        for _ in 0..2 {
            for state in states.iter().rev().skip(1) {
                assert_eq!(h.undo(&mut prj), None);
                assert_eq!(&prj, state);
                assert_eq!(prj.clone().bound_ids(), state.clone().bound_ids());
            }
            assert!(!h.can_undo());
            for state in &states[1..] {
                assert_eq!(h.redo(&mut prj), None);
                assert_eq!(&prj, state);
                assert_eq!(prj.clone().bound_ids(), state.clone().bound_ids());
            }
            assert!(!h.can_redo());
        }
    }
}

/// An edit reads the page it changed, however many the project has and however many were changed before it.
#[test]
fn an_edit_reads_the_pages_it_changed_only() {
    use openecraft_core::history::History;
    let read = |pages: usize| {
        let mut prj = openecraft_core::sample::bench_project(pages, 1);
        prj.sync_device_ids();
        let mut h = History::new(&prj);
        let mut most = 0;
        for i in 0..60 {
            stats::reset();
            let mut ctx = Ctx::new(&mut prj);
            ctx.edit(|p| {
                p.pages[i * 7 % pages].description = format!("edit {i}");
                Ok(())
            })
            .unwrap();
            let ops = ctx.into_ops();
            // Without the claim of `set_known`: the project is compared whole.
            assert!(h.track_ops(&prj, ops, "edit"));
            let counts = stats::counts();
            assert!(counts.pages_compared >= pages, "every page is looked at: {counts:?}");
            most = most.max(counts.pages_read);
            assert_eq!(copied(h.committed(), &prj), 0, "the step leaves no page apart");
        }
        most
    };
    let (small, large) = (read(20), read(200));
    assert_eq!(small, large);
    assert!((1..=6).contains(&large), "{large} pages read");
}

/// A function that walks all pages to change one copies them all: they are shared again after the edit.
#[test]
fn an_edit_that_walks_every_page_leaves_those_it_did_not_change_shared() {
    let (mut prj, at) = large();
    let before = prj.clone();
    let mut ctx = Ctx::new(&mut prj);
    ctx.edit(|p| {
        p.pages.iter_mut().enumerate().for_each(|(i, pg)| if i == at { pg.description.push('x') });
        Ok(())
    })
    .unwrap();
    assert_eq!(ctx.ops().len(), 1);
    assert_eq!(copied(&before, &prj), 1);
}

/// A project whose page `odd` has a symbol and a scale that are no numbers, with its history.
fn with_no_number() -> (Project, openecraft_core::history::History, usize, usize) {
    let (mut prj, at) = large();
    prj.sync_device_ids();
    let odd = prj.pages.iter().rposition(|pg| pg.symbols.len() > 1).unwrap();
    assert_ne!(odd, at);
    prj.pages[odd].symbols[0].pos.x = f32::NAN;
    prj.pages[odd].scale = f32::NAN;
    let h = openecraft_core::history::History::new(&prj);
    (prj, h, at, odd)
}

/// A page may hold a value that is not a number, which is not `==` to itself: it stands in the way of no edit, neither of
/// other pages nor of its own, and can be repaired; undo gives it back as it was.
#[test]
fn a_page_with_a_value_that_is_no_number_can_be_edited_and_repaired() {
    let (prj, _, at, odd) = with_no_number();
    let id = prj.pages[odd].id;
    let edits: [(&str, bool, Change); 6] = [
        ("another page and a device", false, &|p| {
            p.pages[at].symbols[0].set_tag("-Q77");
            p.sync_device_ids();
        }),
        ("the text of the page", true, &|p| p.pages[odd].description = "changed".into()),
        ("another field of the symbol", true, &|p| p.pages[odd].symbols[0].label = "changed".into()),
        ("the position set again", true, &|p| p.pages[odd].symbols[0].pos.x = 40.0),
        ("the scale set again", true, &|p| p.pages[odd].scale = 1.0),
        ("the symbol deleted", true, &|p| _ = p.pages[odd].symbols.remove(0)),
    ];
    // Compared by the text: a value that is not a number is written like itself.
    let text = |p: &Project| format!("{:?}", p.pages.iter().map(|pg| (&pg.name, &pg.description, pg.scale, pg.symbols.iter().map(|s| (s.id, s.pos, &s.tag, &s.label)).collect::<Vec<_>>())).collect::<Vec<_>>());
    for (name, own_page, f) in edits {
        for (scoped, known) in [(false, false), (false, true), (true, false), (true, true)] {
            if scoped && !own_page {
                continue;
            }
            let mut prj = prj.clone();
            let mut h = openecraft_core::history::History::new(&prj);
            let before = text(&prj);
            let mut ctx = Ctx::new(&mut prj);
            if scoped {
                ctx.on_pages(&[id]);
            }
            ctx.edit(|p| {
                f(p);
                Ok(())
            })
            .unwrap_or_else(|e| panic!("{name}: {e}"));
            let ops = ctx.into_ops();
            assert!(!ops.is_empty() && ops.iter().all(|op| matches!(op, Op::Typed(t) if !t.is_whole_objects())), "{name}: {ops:?}");
            h.set_known(known);
            assert!(h.track_ops(&prj, ops, name), "{name}");
            let after = text(&prj);
            assert_ne!(before, after, "{name}");
            for _ in 0..2 {
                h.undo(&mut prj);
                assert_eq!(text(&prj), before, "{name}");
                h.redo(&mut prj);
                assert_eq!(text(&prj), after, "{name}");
            }
        }
    }
}

/// A step that would bring a value that is not a number is refused with the page and the object it is about.
#[test]
fn an_edit_that_brings_a_value_that_is_no_number_is_refused_by_name() {
    use openecraft_core::structure::page_full_name;
    let (mut prj, mut h, at, odd) = with_no_number();
    let tagged = prj.pages[at].symbols.iter().position(|s| !s.tag.is_empty()).unwrap();
    let (page, symbol) = (page_full_name(&prj.pages[at]), prj.pages[at].symbols[tagged].clone());
    let id = prj.pages[at].id;
    let object = format!("The change gives object {} ({}) on page {page} a value that is not a finite number", symbol.tag, symbol.id);
    let twin = prj.pages[odd].symbols[0].clone();
    let fresh = prj.next_id + 1000;
    let cases: [(String, Change); 3] = [
        (object.clone(), &|p| p.pages[at].symbols[tagged].pos.y = f32::NAN),
        (format!("The change gives page {page} a value that is not a finite number"), &|p| p.pages[at].scale = f32::NAN),
        (format!("The change gives object {fresh} on page {page} a value that is not a finite number"), &|p| p.pages[at].symbols.push(openecraft_core::model::SymbolInst { id: fresh, tag: String::new(), ..twin.clone() })),
    ];
    for (message, f) in cases {
        for scoped in [false, true] {
            let mut ctx = Ctx::new(&mut prj);
            if scoped {
                ctx.on_pages(&[id]);
            }
            let refused = ctx.edit(|p| {
                f(p);
                Ok(())
            });
            assert_eq!(refused, Err(message.clone()), "scoped: {scoped}");
            assert!(ctx.ops().is_empty() && copied(h.committed(), &prj) == 0);
        }
    }
    // An op by itself is refused as well, by the command and, made past it, as a step.
    for x in [f32::NAN, f32::INFINITY] {
        let to = Value::Pos(openecraft_core::geom::p(x, 1.0));
        assert_eq!(Ctx::new(&mut prj).set(symbol.id, PropRef::SymbolPos, to.clone()), Err(object.clone()));
        let op = TypedOp::set(&prj, symbol.id, PropRef::SymbolPos, to).unwrap();
        op.apply(&mut prj).unwrap();
        assert_eq!(h.try_track_ops(&prj, vec![Op::Typed(op)], "move").map_err(|e| e.to_string()), Err(object.clone()));
        h.revert(&mut prj);
    }
    assert!(!h.can_undo() && h.committed().pages[at] == *{
        h.revert(&mut prj);
        &prj.pages[at]
    });
}

/// The references of a page are no part of `==`: a rename that binds the symbols of a page to another device, its content
/// the same, leaves the page apart from the one before and keeps the references through undo and redo.
#[test]
fn a_page_whose_references_alone_changed_is_not_taken_for_the_one_before() {
    use openecraft_core::history::History;
    // Two devices swap their ids, the tags on the pages stay: only what the symbols are bound to changes.
    let (mut prj, at) = large();
    prj.sync_device_ids();
    let one = prj.pages[at].symbols.iter().map(|s| s.tag.clone()).find(|t| prj.names.contains_key(t.as_str())).unwrap();
    let two = prj.names.iter().map(|(t, _)| t.clone()).find(|t| *t != one && prj.pages.iter().any(|pg| pg.id != prj.pages[at].id && pg.symbols.iter().any(|s| s.tag == *t))).unwrap();
    let (a, b) = (prj.names[&one], prj.names[&two]);
    let bound = |p: &Project, tag: &str| p.pages.iter().flat_map(|pg| &pg.symbols).filter(|s| s.tag == tag).map(|s| s.device.id()).collect::<BTreeSet<_>>();
    for known in [false, true] {
        let mut prj = prj.clone();
        let mut h = History::new(&prj);
        let before = prj.clone();
        let mut ctx = Ctx::new(&mut prj);
        ctx.edit(|p| {
            p.names.insert(one.clone(), b);
            p.names.insert(two.clone(), a);
            p.sync_device_ids();
            Ok(())
        })
        .unwrap();
        let ops = ctx.into_ops();
        assert_eq!(before.pages, prj.pages, "the content of the pages is the same");
        assert!(copied(&before, &prj) > 0, "and they are not the same pages");
        assert!(prj.device_ids_current(), "nothing is left to sync");
        h.set_known(known);
        assert!(h.track_ops(&prj, ops, "swap"));
        for p in [&prj, h.committed()] {
            assert_eq!((bound(p, &one), bound(p, &two)), (BTreeSet::from([Some(b)]), BTreeSet::from([Some(a)])));
            assert!(p.device_ids_current());
        }
        for _ in 0..2 {
            h.undo(&mut prj);
            assert_eq!((bound(&prj, &one), bound(&prj, &two)), (BTreeSet::from([Some(a)]), BTreeSet::from([Some(b)])));
            assert!(prj.device_ids_current() && prj == before);
            h.redo(&mut prj);
            assert_eq!((bound(&prj, &one), bound(&prj, &two)), (BTreeSet::from([Some(b)]), BTreeSet::from([Some(a)])));
            assert!(prj.device_ids_current());
        }
    }
}

/// Old projects may hold an id twice: what cannot be told apart is refused, and a step that gives it takes back whole.
#[test]
fn pages_with_one_id_are_refused_by_an_edit_and_undone_whole() {
    use openecraft_core::history::History;
    let mut prj = project();
    let before = prj.clone();
    let twin = |p: &mut Project| {
        let mut pg = p.pages[1].clone();
        pg.description = "twin".into();
        p.pages.push(pg);
    };
    let mut ctx = Ctx::new(&mut prj);
    assert!(ctx
        .edit(|p| {
            twin(p);
            Ok(())
        })
        .is_err());
    assert!(ctx.ops().is_empty());
    assert_eq!(prj, before);
    // Written by another way, the history compares it whole; a further change of either of the two is found.
    let mut h = History::new(&prj);
    twin(&mut prj);
    assert!(h.track_ops(&prj, Vec::new(), "twin"));
    let twins = prj.clone();
    prj.pages[3].description = "second".into();
    assert!(h.track_ops(&prj, Vec::new(), "second"));
    assert_eq!(h.committed(), &prj);
    let second = prj.clone();
    for _ in 0..2 {
        for state in [&twins, &before] {
            h.undo(&mut prj);
            assert_eq!(&prj, state);
        }
        for state in [&twins, &second] {
            h.redo(&mut prj);
            assert_eq!(&prj, state);
        }
    }
}
