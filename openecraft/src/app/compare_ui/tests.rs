use super::*;
use super::super::test_steps::{one_step_of_any_name, project};
// uses of the module
use crate::session::Session;
use openecraft_core::compare::changes::Kind;
use openecraft_core::compare::Item;
use openecraft_core::model::Project;
use openecraft_i18n::tr_fmt;

fn frame(session: &mut Session, st: &mut CompareUi) -> CompareOut {
    let ctx = egui::Context::default();
    let mut out = CompareOut::default();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
        out = compare_pane(session, st, "tester", ui);
    })
    .drop_without_applying_deltas();
    out
}

#[test]
fn the_pane_diffs_the_session_with_its_source_without_writing() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut other = session.prj.clone();
    other.pages.pop();
    let rev = session.history.rev;
    let mut st = CompareUi::default();
    assert_eq!(frame(&mut session, &mut st), CompareOut::default());
    assert!(st.diffs.is_empty());
    st.set_source("other".into(), other);
    assert_eq!(frame(&mut session, &mut st), CompareOut::default());
    assert!(!st.diffs.is_empty());
    assert_eq!(st.diff_rev, rev);
    assert_eq!(session.history.rev, rev);
}

fn add(name: &str) -> Step {
    Step::AddCheckpoint { name: name.into(), date: "2026-12-07".into(), author: "tester".into(), description: "first".into() }
}

#[test]
fn drawing_twice_writes_nothing() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut other = session.prj.clone();
    other.pages.pop();
    let (rev, before) = (session.history.rev, project(&session));
    let mut st = CompareUi::default();
    st.set_source("other".into(), other);
    frame(&mut session, &mut st);
    st.checked.insert(st.diffs[0].item.clone());
    frame(&mut session, &mut st);
    frame(&mut session, &mut st);
    assert_eq!((session.history.rev, session.prj.writes()), (rev, 0));
    assert_eq!(project(&session), before);
}

#[test]
fn a_checkpoint_is_created_and_deleted_in_one_step_each() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut st = CompareUi::default();
    (st.checkpoint_name, st.checkpoint_description) = ("B1".into(), "first".into());
    let notice = one_step_of_any_name(&mut session, |s| compare_step(s, &mut st, add("B1"))).unwrap();
    assert_eq!(notice, Some(tr_fmt!("Checkpoint {} created", "B1")));
    let b = &session.prj.revisions[0];
    assert_eq!((b.name.as_str(), b.date.as_str(), b.author.as_str(), b.description.as_str()), ("B1", "2026-12-07", "tester", "first"));
    assert_eq!(b.state, openecraft_core::revision::State::Checkpoint);
    assert!(st.checkpoint_name.is_empty() && st.checkpoint_description.is_empty());
    one_step_of_any_name(&mut session, |s| compare_step(s, &mut st, Step::DeleteCheckpoint(0, "B1".into(), "2026-12-07".into()))).unwrap();
    assert!(session.prj.revisions.is_empty());
}

#[test]
fn a_refused_checkpoint_step_changes_nothing_and_keeps_the_fields() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut st = CompareUi::default();
    compare_step(&mut session, &mut st, add("B1")).unwrap();
    (st.checkpoint_name, st.checkpoint_description) = (" ".into(), "first".into());
    let (before, rev) = (project(&session), session.history.rev);
    for step in [add(" "), add("B1"), Step::DeleteCheckpoint(0, "other".into(), "2026-12-07".into()), Step::DeleteCheckpoint(3, "B1".into(), "2026-12-07".into())] {
        assert!(compare_step(&mut session, &mut st, step).is_err());
        assert_eq!(project(&session), before);
        assert_eq!(session.history.rev, rev, "no step recorded");
    }
    assert_eq!((st.checkpoint_name.as_str(), st.checkpoint_description.as_str()), (" ", "first"));
}

#[test]
fn taking_differences_over_is_one_step_with_the_message_of_the_take_over() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut other = session.prj.clone();
    let page = other.pages.pop().unwrap();
    let mut st = CompareUi::default();
    st.set_source("other".into(), other);
    frame(&mut session, &mut st);
    let items: Vec<Item> = st.diffs.iter().map(|d| d.item.clone()).collect();
    assert!(items.contains(&Item::Page(page.id)));
    st.checked.insert(items[0].clone());
    let n = items.len();
    let rev = st.diff_rev;
    let notice = one_step_of_any_name(&mut session, |s| compare_step(s, &mut st, Step::TakeOver(rev, items))).unwrap();
    assert_eq!(notice, Some(tr_fmt!("{} differences taken over", n)));
    assert!(st.checked.is_empty());
    assert!(session.prj.pages.iter().all(|p| p.id != page.id));
}

#[test]
fn a_take_over_of_differences_found_before_another_change_is_refused() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut other = session.prj.clone();
    other.pages.pop();
    let mut st = CompareUi::default();
    st.set_source("other".into(), other);
    frame(&mut session, &mut st);
    let item = st.diffs[0].item.clone();
    st.checked.insert(item.clone());
    let (rev, items) = (st.diff_rev, vec![item]);
    compare_step(&mut session, &mut st, add("B1")).unwrap();
    let (before, now) = (project(&session), session.history.rev);
    assert!(compare_step(&mut session, &mut st, Step::TakeOver(rev, items.clone())).is_err());
    assert_eq!((project(&session), session.history.rev), (before, now));
    assert!(st.checked.contains(&items[0]), "the ticks stay");
    st.source = None;
    let rev = st.diff_rev;
    assert!(compare_step(&mut session, &mut st, Step::TakeOver(rev, items)).is_err());
}

#[test]
fn a_tick_follows_its_difference_and_goes_when_the_difference_does() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut other = session.prj.clone();
    other.pages.pop();
    other.pages.pop();
    let mut st = CompareUi::default();
    st.set_source("other".into(), other);
    frame(&mut session, &mut st);
    let items: Vec<Item> = st.diffs.iter().map(|d| d.item.clone()).filter(|i| matches!(i, Item::Page(_))).collect();
    assert!(items.len() >= 2, "two pages only here");
    // Two rows ticked; then the project changes so that the first difference is gone and the others move up.
    let (gone, kept) = (items[0].clone(), items[1].clone());
    st.checked.insert(gone.clone());
    st.checked.insert(kept.clone());
    let Item::Page(id) = gone else { panic!("a page") };
    openecraft_panes::app::edit_copy(&mut session, "remove_page", |prj| {
        prj.pages.retain(|p| p.id != id);
        Ok(())
    })
    .unwrap();
    frame(&mut session, &mut st);
    assert!(!st.diffs.iter().any(|d| d.item == gone));
    assert_eq!(st.checked.iter().collect::<Vec<_>>(), [&kept], "the tick of the gone difference is dropped, the other stays on its own");
    // A take-over built before the change still names the gone one: refused, nothing taken over.
    let (before, rev) = (project(&session), session.history.rev);
    let rev_now = st.diff_rev;
    assert!(compare_step(&mut session, &mut st, Step::TakeOver(rev_now, vec![gone])).is_err());
    assert_eq!((project(&session), session.history.rev), (before, rev));
}

#[test]
fn a_renamed_device_is_one_changed_row_whose_tick_takes_both_names() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let other = project(&session);
    let tag = other.devices.keys().find(|t| other.device_id(t).is_some()).unwrap().clone();
    let device = other.device_id(&tag);
    openecraft_panes::app::edit_copy(&mut session, "rename_device", |prj| {
        openecraft_core::ops::rename_device(prj, &tag, "-Q99");
        Ok(())
    })
    .unwrap();
    let mut st = CompareUi::default();
    st.set_source("other".into(), other);
    frame(&mut session, &mut st);
    assert_eq!(st.diff_rev, session.history.rev);
    // Records from the source to the project: the old tag is the source's, the new one the project's.
    assert!(!st.changes.iter().any(|c| c.object == "Device" && c.kind != Kind::Changed), "{:?}", st.changes);
    let rows = st.rows();
    let renamed: Vec<&(Row, &[Item])> = rows.iter().filter(|(r, _)| matches!(r, Row::Object(c) if c[0].object == "Device" && c[0].id == device)).collect();
    assert_eq!(renamed.len(), 1, "one row for the device");
    let (Row::Object(records), items) = renamed[0] else { unreachable!() };
    assert!(records.iter().all(|c| c.kind == Kind::Changed));
    assert!(records.iter().any(|c| c.property == "Device tag" && c.old == tag && c.new == "-Q99"), "{records:?}");
    assert!(items.contains(&Item::Device(tag.clone())) && items.contains(&Item::Device("-Q99".into())), "{items:?}");
}

#[test]
fn the_comparison_runs_as_a_job_that_can_be_stopped() {
    use openecraft_jobs::{Runner, Work};
    use std::sync::{Arc, Mutex};
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut other = project(&session);
    other.pages.pop();
    let queue: Arc<Mutex<Vec<Work>>> = Arc::default();
    let q = queue.clone();
    let mut st = CompareUi::default();
    st.runner = Some(Runner::new(move |w| q.lock().unwrap().push(w), || {}));
    st.set_source("other".into(), other);
    frame(&mut session, &mut st);
    assert!(st.progress().is_some(), "running");
    assert!(st.diffs.is_empty() && st.diff_rev != session.history.rev);
    st.stop();
    let work = queue.lock().unwrap().pop().unwrap();
    work();
    frame(&mut session, &mut st);
    assert!(st.progress().is_none());
    assert_eq!(st.stopped(), Some(""));
    assert!(st.diffs.is_empty());
    assert!(queue.lock().unwrap().is_empty(), "a stopped comparison is not started again by itself");
    let rev = st.diff_rev;
    assert!(compare_step(&mut session, &mut st, Step::TakeOver(rev, Vec::new())).is_err(), "nothing to take over from a stopped comparison");
    // Started again, it runs to the end, the records one kind of object after the other.
    st.compare_again();
    frame(&mut session, &mut st);
    let work = queue.lock().unwrap().pop().unwrap();
    work();
    frame(&mut session, &mut st);
    assert_eq!((st.stopped(), st.diff_rev), (None, session.history.rev));
    assert!(!st.diffs.is_empty() && st.changes.iter().any(|c| c.object == "Page" && c.kind == Kind::Added));
}

#[test]
fn taking_a_moved_symbol_over_moves_it_back() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let other = project(&session);
    let (from, to) = (1, 2);
    let at = other.pages[from].symbols.iter().position(|s| !s.is_placement()).unwrap();
    let symbol = other.pages[from].symbols[at].id;
    openecraft_panes::app::edit_copy(&mut session, "move_symbol", |prj| {
        let sym = prj.pages[from].symbols.remove(at);
        prj.pages[to].symbols.push(sym);
        Ok(())
    })
    .unwrap();
    let mut st = CompareUi::default();
    st.set_source("other".into(), other.clone());
    frame(&mut session, &mut st);
    let rows = st.rows();
    let moved = rows.iter().find(|(r, _)| matches!(r, Row::Object(c) if c[0].kind == Kind::Moved && c[0].id == Some(symbol))).expect("a moved row");
    let items = moved.1.to_vec();
    assert!(items.contains(&Item::Page(other.pages[from].id)) && items.contains(&Item::Page(other.pages[to].id)), "{items:?}");
    let rev = st.diff_rev;
    compare_step(&mut session, &mut st, Step::TakeOver(rev, items)).unwrap();
    // The symbol is back on its page (taken over with a new id, as its page comes before the one it left).
    let count = |prj: &Project, i: usize| prj.pages[i].symbols.len();
    assert_eq!((count(&session.prj, from), count(&session.prj, to)), (count(&other, from), count(&other, to)));
}

#[test]
fn a_symbol_moved_and_changed_is_one_row_that_takes_both_pages_over() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let other = project(&session);
    let (from, to) = (1, 2);
    let at = other.pages[from].symbols.iter().position(|s| !s.is_placement()).unwrap();
    let symbol = other.pages[from].symbols[at].id;
    openecraft_panes::app::edit_copy(&mut session, "move_symbol", |prj| {
        let mut sym = prj.pages[from].symbols.remove(at);
        sym.pos.x += 10.0;
        prj.pages[to].symbols.push(sym);
        Ok(())
    })
    .unwrap();
    let mut st = CompareUi::default();
    st.set_source("other".into(), other.clone());
    frame(&mut session, &mut st);
    assert!(st.changes.iter().any(|c| c.kind == Kind::Changed && c.id == Some(symbol) && c.property == "Position"), "{:?}", st.changes);
    let rows = st.rows();
    let of_symbol: Vec<&(Row, &[Item])> = rows.iter().filter(|(r, _)| matches!(r, Row::Object(c) if c[0].id == Some(symbol))).collect();
    assert_eq!(of_symbol.len(), 1, "the move and the changed position are one row");
    let (Row::Object(records), items) = of_symbol[0] else { unreachable!() };
    assert_eq!(records[0].kind, Kind::Moved);
    assert!(records.iter().any(|c| c.property == "Position"), "{records:?}");
    assert!(items.contains(&Item::Page(other.pages[from].id)) && items.contains(&Item::Page(other.pages[to].id)), "{items:?}");
    // Taken over, the symbol is back on its page, not gone from the project.
    let items = items.to_vec();
    let rev = st.diff_rev;
    compare_step(&mut session, &mut st, Step::TakeOver(rev, items)).unwrap();
    let count = |prj: &Project, i: usize| prj.pages[i].symbols.len();
    assert_eq!((count(&session.prj, from), count(&session.prj, to)), (count(&other, from), count(&other, to)));
}

#[test]
fn the_rows_follow_the_comparison() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let mut other = project(&session);
    other.pages.pop();
    let mut st = CompareUi::default();
    st.set_source("other".into(), other);
    frame(&mut session, &mut st);
    let n = st.rows().len();
    assert!(n > 0);
    frame(&mut session, &mut st);
    assert_eq!(st.rows().len(), n, "drawn again, the same rows");
    // Rows kept from one comparison are not shown for the next.
    st.set_source("same".into(), project(&session));
    assert!(st.rows().is_empty());
    frame(&mut session, &mut st);
    assert!(st.rows().is_empty(), "no differences to the same project");
}

/// The pages of the demo copied into a project of its own, without an id in common with those copied for another client.
fn unrelated(client: u16) -> Project {
    use openecraft_core::transfer;
    let demo = openecraft_core::sample::demo_project();
    let mut prj = Project { client, ..Project::default() };
    prj.pages.clear();
    let pages: Vec<usize> = (0..demo.pages.len()).filter(|i| transfer::copies(demo.pages[*i].kind)).collect();
    transfer::copy_pages_at(&demo, &pages, &mut prj, 0, None).unwrap();
    prj
}

#[test]
fn projects_without_a_common_history_are_compared_by_a_scheme_and_nothing_is_taken_over() {
    let (mut prj, other) = (unrelated(3), unrelated(7));
    prj.pages[0].description = "Rebuilt".into();
    let (id, pages) = (prj.pages[0].id, prj.pages.len());
    let mut session = Session::new(prj, None);
    let mut st = CompareUi::default();
    st.set_source("other".into(), other.clone());
    frame(&mut session, &mut st);
    assert!(st.changes.iter().any(|c| c.object == "Page" && c.kind == Kind::Added), "by id nothing pairs");
    st.checked.insert(st.diffs[0].item.clone());
    st.set_scheme(Some("standard".into()));
    assert!(st.changes.is_empty() && st.diffs.is_empty() && st.checked.is_empty(), "what was found by id is gone");
    frame(&mut session, &mut st);
    assert_eq!((st.stopped(), st.diff_rev), (None, session.history.rev));
    assert_eq!(st.paired[0], ("Page", pages));
    let found: Vec<_> = st.changes.iter().filter(|c| c.object == "Page").map(|c| (c.kind, c.id, c.new.as_str())).collect();
    assert_eq!(found, [(Kind::Changed, Some(id), "Rebuilt")]);
    assert!(st.diffs.is_empty() && st.rows().iter().all(|(_, items)| items.is_empty()));
    let (before, rev) = (project(&session), st.diff_rev);
    assert!(compare_step(&mut session, &mut st, Step::TakeOver(rev, Vec::new())).is_err());
    assert_eq!(project(&session), before);
    // Another state of this project is compared by id again.
    st.set_kept("kept".into(), other.clone());
    assert_eq!(st.scheme(), None);
    // So is a revision, which does not open the pane.
    st.set_scheme(Some("standard".into()));
    st.open = false;
    st.set_state("Revision A".into(), other);
    assert_eq!((st.scheme(), st.open), (None, false));
}

#[test]
fn a_key_that_fails_for_a_later_kind_leaves_a_list_told_to_be_incomplete() {
    use openecraft_core::model::comparison::{Compared, ComparisonScheme};
    let (mut prj, other) = (unrelated(3), unrelated(7));
    prj.pages[0].description = "Rebuilt".into();
    let mut scheme = ComparisonScheme { name: "Fails".into(), ..ComparisonScheme::standard() };
    scheme.kinds.iter_mut().find(|r| r.kind == Compared::Device).unwrap().keys[0].format = "1 / 0".into();
    prj.comparison_schemes.push(scheme);
    let mut session = Session::new(prj, None);
    let mut st = CompareUi::default();
    st.set_source("other".into(), other);
    st.set_scheme(Some("Fails".into()));
    frame(&mut session, &mut st);
    assert!(st.stopped().is_some_and(|e| e.contains("1 / 0")), "{:?}", st.stopped());
    assert!(st.changes.iter().any(|c| c.object == "Page" && c.new == "Rebuilt"), "the pages were compared before");
    assert!(st.incomplete());
    st.set_scheme(Some("standard".into()));
    assert!(!st.incomplete());
    frame(&mut session, &mut st);
    assert_eq!((st.incomplete(), st.stopped()), (false, None));
}

#[test]
fn objects_a_scheme_cannot_tell_apart_are_shown_apart_from_the_changes() {
    let (mut prj, other) = (unrelated(3), unrelated(7));
    let id = prj.new_id();
    let mut twin = prj.pages[0].clone();
    (twin.id, twin.symbols) = (id, Default::default());
    prj.pages.push(twin);
    let mut session = Session::new(prj, None);
    let mut st = CompareUi::default();
    st.set_source("other".into(), other);
    st.set_scheme(Some("standard".into()));
    frame(&mut session, &mut st);
    let pages: Vec<_> = st.ambiguous.iter().filter(|g| g.object == "Page").map(|g| (g.a.len(), g.b.len())).collect();
    assert_eq!(pages, [(1, 2)]);
    assert!(!st.changes.iter().any(|c| c.object == "Page" && c.kind != Kind::Changed), "neither added nor removed");
}

#[test]
fn a_scheme_that_is_gone_is_told_and_the_comparison_by_id_goes_on() {
    let mut session = Session::new(unrelated(3), None);
    let mut st = CompareUi::default();
    st.set_source("other".into(), unrelated(7));
    st.set_scheme(Some("Gone".into()));
    frame(&mut session, &mut st);
    assert!(st.stopped().is_some_and(|e| e.contains("Gone")));
    st.set_scheme(None);
    frame(&mut session, &mut st);
    assert_eq!((st.stopped(), st.diff_rev), (None, session.history.rev));
}

#[test]
fn an_object_only_the_other_project_has_leads_to_no_page_by_a_scheme() {
    let (a, mut b) = (unrelated(3), unrelated(7));
    let page = b.pages[0].id;
    b.pages[0].name = "Only there".into();
    b.pages[1].description = "Rebuilt".into();
    let changes = openecraft_core::compare::matching::matched(&b, &a, &openecraft_core::model::comparison::ComparisonScheme::standard()).unwrap().changes;
    let removed = changes.iter().find(|c| c.object == "Page" && c.kind == Kind::Removed && c.id == Some(page)).unwrap();
    assert_eq!((page_of(removed, true), page_of(removed, false)), (None, Some(page)));
    let added = changes.iter().find(|c| c.object == "Page" && c.kind == Kind::Added).unwrap();
    assert_eq!((page_of(added, true), added.id), (Some(a.pages[0].id), Some(a.pages[0].id)));
    // A page both have leads to that of the open project.
    let changed = changes.iter().find(|c| c.object == "Page" && c.kind == Kind::Changed && c.old == "Rebuilt").unwrap();
    assert_eq!(page_of(changed, true), Some(a.pages[1].id));
}

/// Roadmap 2.25: the pane names who deleted an object, from the history of the project folder.
#[test]
fn a_deleted_object_is_shown_with_who_deleted_it_once_it_is_saved() {
    use openecraft_core::settings::{self, Levels};
    use openecraft_core::store::{layout, ProjectFolder};
    let dir = std::env::temp_dir().join(format!("openecraft-compare-deleted-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // With a project id, which every project of a user has and the sample does not.
    let mut plant = openecraft_core::sample::demo_project();
    plant.renew_id();
    ProjectFolder::create(&dir.join("plant"), &plant).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let mut session = Session::new(Project::default(), None);
    // The history names the identity set when the project is opened.
    let mut levels = Levels::default();
    settings::set_in(&mut levels.user, settings::IDENTITY, "Ann").unwrap();
    let plant = ProjectFolder::open(&manifest).unwrap().load().unwrap().project;
    settings::with_levels(levels, || session.replace(plant, Some(manifest.display().to_string()), None));
    assert!(!session.dirty(), "as the folder has it");
    let before = project(&session);
    assert!(!before.info.id.is_empty());
    let gone = before.pages[before.pages.len() - 1].id;

    session.edit_typed(openecraft_core::engine::Origin::Editor, "delete_page", |prj| {
        let mut next = prj.clone();
        next.pages.pop();
        Ok(openecraft_core::engine::diff(prj, &next))
    }).unwrap();
    session.commit(true);
    assert!(session.dirty(), "not saved yet");
    let mut st = CompareUi::default();
    st.set_kept("before".into(), before.clone());
    frame(&mut session, &mut st);
    let page = |st: &CompareUi| st.changes.iter().find(|c| c.object == "Page" && c.id == Some(gone)).cloned().unwrap();
    assert_eq!((page(&st).kind, st.deletion(&page(&st))), (Kind::Removed, None));

    // Saved, without another comparison.
    let rev = st.diff_rev;
    assert!(session.fold_committed() && !session.dirty());
    frame(&mut session, &mut st);
    let told = st.deletion(&page(&st)).cloned().unwrap();
    assert_eq!((told.author.as_str(), told.command.as_str(), st.diff_rev), ("Ann", "delete_page", rev));
    assert!(deletion_text(&told, false).contains("Ann") && deletion_text(&told, true).contains(&deletion_text(&told, false)));
    assert_ne!(deletion_text(&told, true), deletion_text(&told, false));
    assert!(!deletion_text(&openecraft_core::object_history::Deletion { author: String::new(), ..told }, false).contains("Ann"));
    // By a scheme the ids say nothing, and another comparison forgets what was told.
    st.set_scheme(Some("standard".into()));
    frame(&mut session, &mut st);
    assert!(st.changes.iter().all(|c| st.deletion(c).is_none()));
    st.set_scheme(None);
    // A file is one of this project by its project id; the ids of another project say nothing either.
    for (id, told) in [(before.info.id.clone(), true), (Project::new_with_id().info.id, false)] {
        let mut file = before.clone();
        file.info.id = id;
        st.set_file("plant.oec", file);
        frame(&mut session, &mut st);
        assert_eq!((page(&st).kind, st.deletion(&page(&st)).is_some()), (Kind::Removed, told));
    }
    drop(session);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Roadmap 2.25: the project of a file is checked with the open project as its reference, and neither changes.
#[test]
fn the_project_of_a_file_is_checked_against_the_open_one() {
    use openecraft_core::issue::Severity;
    use openecraft_core::model::{DeviceData, TextItem};
    let prj = openecraft_core::sample::demo_project();
    let mut file = prj.clone();
    // Data without a device, an id used twice and a page name used twice.
    let id = file.pages[1].symbols[0].id;
    file.devices.insert("-Q99".into(), DeviceData { description: "gone".into(), ..Default::default() });
    file.pages[2].texts.push(TextItem { id, text: "dup".into(), ..Default::default() });
    let name = file.pages[1].name.clone();
    file.pages[2].name = name;
    let mut session = Session::new(prj, None);
    let (before, rev) = (project(&session), session.history.rev);
    let mut st = CompareUi::default();
    st.set_file("sound.oec", before.clone());
    frame(&mut session, &mut st);
    assert!(st.incoming.report.is_none(), "only when it is asked for");
    let check = |st: &mut CompareUi, session: &Session| {
        let source = st.source.clone().unwrap().1;
        st.incoming.start(&source, &session.prj, session.history.rev, &openecraft_jobs::Runner::inline());
        st.incoming.report.clone().unwrap()
    };
    let (of, sound) = check(&mut st, &session);
    assert!(of == rev && sound.passed && sound.compared && sound.findings.is_empty(), "{sound:?}");

    st.set_file("broken.oec", file.clone());
    assert!(st.incoming.report.is_none(), "another file, nothing checked yet");
    check(&mut st, &session);
    st.project_replaced(true);
    assert!(st.incoming.report.is_none() && st.source.is_some(), "checked against the project before");
    let (_, broken) = check(&mut st, &session);
    assert!(!broken.passed && broken.data.iter().any(|l| l.severity == Severity::Error), "{broken:?}");
    assert!(broken.data.iter().any(|l| l.text.contains("-Q99")), "{:?}", broken.data);
    assert!(!broken.findings.is_empty());
    frame(&mut session, &mut st);
    assert_eq!((project(&session), session.history.rev, &*st.source.as_ref().unwrap().1), (before.clone(), rev, &file));

    // The faults are those of the file: with the broken project open, a sound file passes.
    let mut session = Session::new(file, None);
    st.set_file("sound.oec", before);
    frame(&mut session, &mut st);
    assert!(check(&mut st, &session).1.passed);

    // Without an id in common no finding could be recognised: all are listed, and the report says so.
    let (a, b) = (unrelated(3), unrelated(7));
    let all = openecraft_analysis::checked_analysis(&b).issues.len();
    let mut session = Session::new(a, None);
    st.set_file("unrelated.oec", b);
    frame(&mut session, &mut st);
    let (_, report) = check(&mut st, &session);
    assert_eq!((report.compared, report.findings.len()), (false, all));
    frame(&mut session, &mut st);
}

/// Another project is compared by the comparison scheme the project uses, until the ids are chosen; a state of the same
/// project goes by the ids.
#[test]
fn another_project_is_compared_by_the_scheme_the_project_uses() {
    let mut prj = unrelated(3);
    prj.info.id = "own".into();
    prj.comparison_schemes.push(openecraft_core::model::comparison::ComparisonScheme { name: "By tag".into(), ..openecraft_core::model::comparison::ComparisonScheme::standard() });
    prj.scheme_bundles.comparison = prj.scheme_named("comparison_scheme", "By tag").unwrap().id;
    let state = prj.clone();
    let mut session = Session::new(prj, None);
    let mut st = CompareUi::default();
    let mut other = unrelated(7);
    other.info.id = "another".into();
    st.set_source("other".into(), other);
    frame(&mut session, &mut st);
    assert!(!st.paired.is_empty(), "by the scheme");
    st.set_scheme(None);
    frame(&mut session, &mut st);
    assert!(st.paired.is_empty(), "by the ids, as chosen");
    st.set_source("copy".into(), state);
    frame(&mut session, &mut st);
    assert!(st.paired.is_empty(), "the same project");
}
