use super::*;
use crate::fsys::{FileSystem, MemoryFs};
use crate::model::{Shape, SymbolInst};
use crate::sample::{demo_project, EXAMPLES};
use std::sync::Arc;

/// The demo project with a branch `b` whose head `edit` changed.
fn branched(edit: impl FnOnce(&mut Project)) -> (Project, Branch) {
    let mut main = demo_project();
    let mut b = Branch::fork("b", &main, 0);
    b.leave_ids(&mut main);
    let mut head = b.head(&main).unwrap();
    edit(&mut head);
    b.record(&head);
    (main, b)
}

fn all(conflicts: &[Conflict], side: Side) -> BTreeMap<String, Side> {
    conflicts.iter().map(|c| (c.file.clone(), side)).collect()
}

/// The first symbol of page 1 that has a tag.
fn tagged(p: &Project) -> usize {
    p.pages[1].symbols.iter().position(|s| !s.tag.is_empty()).unwrap()
}

/// A page with a symbol and a drawn shape, whose devices are on no other page.
fn drawn_page(p: &Project) -> usize {
    let tags = |i: usize| p.pages[i].symbols.iter().map(|s| s.tag.as_str()).filter(|t| !t.is_empty()).collect::<BTreeSet<_>>();
    (0..p.pages.len()).find(|i| !tags(*i).is_empty() && (0..p.pages.len()).all(|o| o == *i || tags(o).is_disjoint(&tags(*i)))).expect("a page with devices of its own")
}

#[test]
fn a_branch_changes_its_copy_and_not_the_project() {
    let (main, b) = branched(|p| p.pages[1].symbols[0].pos.x += 10.0);
    assert!(!b.ops.is_empty());
    assert_eq!(b.base, main);
    assert_eq!(b.project().unwrap().pages[1].symbols[0].pos.x, main.pages[1].symbols[0].pos.x + 10.0);
    assert!(!b.changes().unwrap().is_empty(), "the review lists the moved symbol");
}

#[test]
fn a_branch_of_an_unchanged_project_merges_as_its_own_project() {
    for e in EXAMPLES {
        let mut main = (e.build)();
        main.normalize();
        let mut b = Branch::fork("b", &main, 0);
        let same = b.merge(&main, &BTreeMap::new()).unwrap();
        let left: Vec<_> = diff(&main, &same).into_iter().filter(|op| !matches!(op, TypedOp::SetField { after, .. } if after.name() == "next_id")).collect();
        assert!(left.is_empty(), "{}: {:.600}", e.title, format!("{left:?}"));
        let mut head = b.head(&main).unwrap();
        head.pages[0].description = "Branch".into();
        b.record(&head);
        let merged = b.merge(&main, &BTreeMap::new()).unwrap();
        assert_eq!(merged.pages, head.pages, "{}", e.title);
    }
}

#[test]
fn different_objects_of_one_page_changed_on_both_sides_merge_without_conflict() {
    let (mut main, b) = branched(|p| p.pages[1].symbols[0].pos.x += 10.0);
    let x1 = main.pages[1].symbols[1].pos.x;
    main.pages[1].symbols[1].pos.x += 20.0;
    let merged = b.merge(&main, &BTreeMap::new()).unwrap();
    assert_eq!(merged.pages[1].symbols[0].pos.x, demo_project().pages[1].symbols[0].pos.x + 10.0);
    assert_eq!(merged.pages[1].symbols[1].pos.x, x1 + 20.0);
}

#[test]
fn a_value_changed_differently_on_both_sides_is_a_conflict_until_a_side_is_taken() {
    let (mut main, b) = branched(|p| p.pages[0].description = "Branch".into());
    main.pages[0].description = "Main".into();
    let conflicts = b.merge(&main, &BTreeMap::new()).unwrap_err();
    assert_eq!(conflicts.len(), 1, "{conflicts:?}");
    assert!(conflicts[0].file.starts_with("pages/"), "{conflicts:?}");
    assert_eq!(b.merge(&main, &all(&conflicts, Side::Ours)).unwrap().pages[0].description, "Main");
    assert_eq!(b.merge(&main, &all(&conflicts, Side::Theirs)).unwrap().pages[0].description, "Branch");
}

#[test]
fn the_side_taken_decides_whether_a_page_deleted_on_the_other_stays() {
    for main_deletes in [true, false] {
        let at = drawn_page(&demo_project());
        let mut start = demo_project();
        let id = start.new_id();
        start.pages[at].graphics_mut().shapes_mut().push(Shape { id, ..Default::default() });
        start.sync_device_ids();
        let mut b = Branch::fork("b", &start, 0);
        let (mut main, mut head) = (start.clone(), b.head(&start).unwrap());
        let (deletes, changes) = if main_deletes { (&mut main, &mut head) } else { (&mut head, &mut main) };
        let gone = deletes.pages.remove(at).id;
        deletes.sync_device_ids();
        changes.pages[at].description = "Changed".into();
        let kept = changes.pages[at].clone();
        b.record(&head);
        let conflicts = b.merge(&main, &BTreeMap::new()).unwrap_err();
        assert!(conflicts.iter().any(|c| c.place == "modify/delete"), "{conflicts:?}");
        let (delete, keep) = if main_deletes { (Side::Ours, Side::Theirs) } else { (Side::Theirs, Side::Ours) };
        let merged = b.merge(&main, &all(&conflicts, delete)).unwrap();
        assert!(merged.pages.iter().all(|p| p.id != gone), "deleted (by the project: {main_deletes})");
        let merged = b.merge(&main, &all(&conflicts, keep)).unwrap();
        let page = merged.pages.iter().find(|p| p.id == gone).expect("the page stays");
        assert_eq!(page.description, "Changed");
        assert_eq!(page.graphics().shapes().len(), kept.graphics().shapes().len(), "with its drawing");
        let tags = |p: &crate::model::Page| p.symbols.iter().map(|s| s.tag.clone()).collect::<Vec<_>>();
        assert_eq!(tags(page), tags(&kept), "with its devices (deleted by the project: {main_deletes})");
        assert_eq!(crate::verify::verify_data(&merged).count(crate::issue::Severity::Error), crate::verify::verify_data(&main).count(crate::issue::Severity::Error));
    }
}

/// A copy of the first symbol of page 1 of `p` as the device `tag` on page `page`, with an id of its own.
fn add(p: &mut Project, page: usize, tag: &str) -> u64 {
    let id = p.new_id();
    let s = SymbolInst { id, tag: tag.into(), device: Default::default(), ..p.pages[1].symbols[0].clone() };
    p.pages[page].symbols.push(s);
    p.sync_device_ids();
    id
}

#[test]
fn the_ids_of_the_project_and_of_its_branches_never_meet() {
    for client in [0, 7] {
        let (fs, dir) = (MemoryFs::shared(), Path::new("/plant"));
        let branches = Branches::new(fs.clone(), dir);
        let mut main = demo_project();
        if client != 0 {
            main.use_client(client);
        }
        // Another program that has the project open, with the counter as it was.
        let mut other = main.clone();
        branches.create("a", &mut main).unwrap();
        branches.create("c", &mut other).unwrap();
        let lost = add(&mut other, 0, "-K902");
        let mut ids = BTreeSet::from([add(&mut main, 0, "-K901"), lost]);
        for (n, name) in ["a", "c"].into_iter().enumerate() {
            let mut stored = branches.open(name).unwrap();
            let mut head = stored.branch.head(&main).unwrap();
            assert_eq!(head.client, client);
            ids.insert(add(&mut head, 0, &format!("-K91{n}")));
            stored.write(&head).unwrap();
            // Again after it was read back.
            let mut stored = branches.open(name).unwrap();
            let mut head = stored.branch.head(&main).unwrap();
            ids.insert(add(&mut head, 1, &format!("-K92{n}")));
            stored.write(&head).unwrap();
        }
        assert_eq!(ids.len(), 6, "client {client}: {ids:?}");
        // Both branches merge, and what the project adds after that is new too.
        for name in ["a", "c"] {
            main = branches.open(name).unwrap().branch.merge(&main, &BTreeMap::new()).unwrap();
            assert_eq!(main.client, client, "the merged project goes on as the working copy it was");
        }
        for id in &ids {
            assert_eq!(main.pages.iter().flat_map(|p| &p.symbols).filter(|s| s.id == *id).count(), usize::from(*id != lost), "client {client}: {id}");
        }
        // What the other program has not saved is in no file of the project: its ids are not known here.
        ids.remove(&lost);
        let next = main.new_id();
        let mut head = branches.open("c").unwrap().branch.head(&main).unwrap();
        assert!(!ids.contains(&next) && next != head.new_id());
    }
}

#[test]
fn a_device_of_the_same_name_on_both_sides_refuses_the_merge() {
    let (mut main, mut b) = branched(|_| {});
    let mut head = b.head(&main).unwrap();
    add(&mut head, 0, "+X-K900");
    b.record(&head);
    add(&mut main, 1, "+X-K900");
    let refused = b.merge(&main, &BTreeMap::new()).unwrap_err();
    let refused = b.merge(&main, &all(&refused, Side::Ours)).unwrap_err();
    assert!(refused[0].place.contains("+X-K900"), "{refused:?}");
}

#[test]
fn a_device_renamed_on_one_side_and_edited_on_the_other_is_both() {
    let (mut main, b) = branched(|p| {
        let tag = p.pages[1].symbols[tagged(p)].tag.clone();
        crate::ops::rename_device(p, &tag, "-K950");
        p.sync_device_ids();
    });
    let at = tagged(&main);
    let id = main.pages[1].symbols[at].id;
    main.pages[1].symbols[at].pos.x += 10.0;
    let x = main.pages[1].symbols[at].pos.x;
    let merged = b.merge(&main, &BTreeMap::new()).unwrap();
    let s = merged.pages[1].symbols.iter().find(|s| s.id == id).unwrap();
    assert_eq!((s.tag.as_str(), s.pos.x), ("-K950", x));
}

#[test]
fn a_device_made_anew_on_one_side_alone_merges() {
    let (main, b) = branched(|p| {
        let tag = p.pages[1].symbols[tagged(p)].tag.clone();
        p.names.remove(&tag);
        p.sync_device_ids();
    });
    let tag = main.pages[1].symbols[tagged(&main)].tag.clone();
    let anew = b.project().unwrap().names.get(&tag).copied();
    assert!(anew.is_some() && anew != main.names.get(&tag).copied());
    let merged = b.merge(&main, &BTreeMap::new()).unwrap();
    assert_eq!(merged.names.get(&tag).copied(), anew);
}

#[test]
fn a_device_renamed_on_one_side_and_used_further_on_the_other_refuses_the_merge() {
    let tag = demo_project().pages[1].symbols[tagged(&demo_project())].tag.clone();
    let rename = |p: &mut Project| {
        crate::ops::rename_device(p, &tag, "-K950");
        p.sync_device_ids();
    };
    for branch_renames in [true, false] {
        let (mut main, mut b) = branched(|_| {});
        let mut head = b.head(&main).unwrap();
        let id = main.names.get(&tag).copied();
        let (renames, uses) = if branch_renames { (&mut head, &mut main) } else { (&mut main, &mut head) };
        rename(renames);
        let symbol = add(uses, 0, &tag);
        b.record(&head);
        let refused = b.merge(&main, &BTreeMap::new()).unwrap_err();
        let refused = b.merge(&main, &all(&refused, Side::Ours)).unwrap_err();
        assert!(refused[0].place.contains(&tag) && refused[0].place.contains("-K950"), "{refused:?}");
        // Renamed on the other side too: one device, with the symbol added.
        rename(if branch_renames { &mut main } else { &mut head });
        b.record(&head);
        let merged = b.merge(&main, &BTreeMap::new()).unwrap();
        assert_eq!(merged.names.get("-K950").copied(), id);
        assert_eq!(merged.pages[0].symbols.iter().find(|s| s.id == symbol).unwrap().tag, "-K950");
    }
}

#[test]
fn a_stored_branch_reads_back_the_same() {
    let (_, b) = branched(|p| p.pages[0].description = "Branch".into());
    let files = b.to_files().unwrap();
    assert_eq!(Branch::from_files("b", &files).unwrap(), b);
    for missing in files.keys() {
        let rest = files.iter().filter(|(f, _)| *f != missing).map(|(f, c)| (f.clone(), c.clone())).collect();
        assert!(Branch::from_files("b", &rest).is_err(), "a branch without {missing} is not read as one without changes");
    }
}

#[test]
fn a_branch_that_would_not_read_back_is_not_written() {
    let fs: Arc<MemoryFs> = MemoryFs::shared();
    let branches = Branches::new(fs.clone(), Path::new("/plant"));
    let mut main = demo_project();
    branches.create("b", &mut main).unwrap();
    let mut stored = branches.open("b").unwrap();
    let mut head = stored.branch.head(&main).unwrap();
    head.pages[0].description = "Kept".into();
    stored.write(&head).unwrap();
    head.pages[1].symbols[0].pos.x = f32::NAN as _;
    assert!(stored.write(&head).is_err());
    assert_eq!(branches.open("b").unwrap().branch.project().unwrap().pages[0].description, "Kept");
}

#[test]
fn the_steps_another_program_wrote_to_a_branch_are_not_overwritten() {
    let branches = Branches::new(MemoryFs::shared(), Path::new("/plant"));
    let mut main = demo_project();
    branches.create("b", &mut main).unwrap();
    let (mut here, mut there) = (branches.open("b").unwrap(), branches.open("b").unwrap());
    let mut head = here.branch.head(&main).unwrap();
    here.write(&head).unwrap();
    head.pages[0].description = "There".into();
    there.write(&head).unwrap();
    head.pages[0].description = "Here".into();
    assert!(here.write(&head).is_err());
    assert_eq!(branches.open("b").unwrap().branch.project().unwrap().pages[0].description, "There");
}

#[test]
fn branches_are_made_once_listed_and_discarded() {
    let fs = MemoryFs::shared();
    let branches = Branches::new(fs.clone(), Path::new("/plant"));
    let mut main = demo_project();
    assert!(branches.names().is_empty());
    for bad in ["", "../x", "a b", "a/b", "con", "NUL", "com1", "x".repeat(65).as_str()] {
        assert!(branches.create(bad, &mut main).is_err(), "{bad}");
    }
    branches.create("b", &mut main).unwrap();
    branches.create("a", &mut main).unwrap();
    assert!(branches.create("a", &mut main).is_err());
    assert!(branches.create("A", &mut main).is_err(), "one folder on Windows and macOS");
    assert!(!branches.exists("A") && branches.open("A").is_err());
    assert_eq!(branches.names(), ["a", "b"]);
    branches.discard("a").unwrap();
    assert!(branches.discard("a").is_err() && branches.open("a").is_err());
    assert_eq!(branches.names(), ["b"]);
    assert!(fs.list(Path::new("/plant/branches")).unwrap().iter().all(|e| e.name == "b"));
}
