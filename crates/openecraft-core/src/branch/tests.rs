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
        branches.create("a", &mut main, None).unwrap();
        branches.create("c", &mut other, None).unwrap();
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
fn a_device_renamed_on_one_side_and_used_further_on_the_other_is_one_device() {
    let tag = demo_project().pages[1].symbols[tagged(&demo_project())].tag.clone();
    for branch_renames in [true, false] {
        let (mut main, mut b) = branched(|_| {});
        let mut head = b.head(&main).unwrap();
        let id = main.names.get(&tag).copied();
        let (renames, uses) = if branch_renames { (&mut head, &mut main) } else { (&mut main, &mut head) };
        crate::ops::rename_device(renames, &tag, "-K950");
        renames.sync_device_ids();
        let symbol = add(uses, 0, &tag);
        b.record(&head);
        // The page names the device by its id: the symbol added follows the new name.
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
    branches.create("b", &mut main, None).unwrap();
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
    branches.create("b", &mut main, None).unwrap();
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
        assert!(branches.create(bad, &mut main, None).is_err(), "{bad}");
    }
    branches.create("b", &mut main, None).unwrap();
    branches.create("a", &mut main, None).unwrap();
    assert!(branches.create("a", &mut main, None).is_err());
    assert!(branches.create("A", &mut main, None).is_err(), "one folder on Windows and macOS");
    assert!(!branches.exists("A") && branches.open("A").is_err());
    assert_eq!(branches.names(), ["a", "b"]);
    branches.discard("a").unwrap();
    assert!(branches.discard("a").is_err() && branches.open("a").is_err());
    assert_eq!(branches.names(), ["b"]);
    assert!(fs.list(Path::new("/plant/branches")).unwrap().iter().all(|e| e.name == "b"));
}

/// Renames -K901 to -Q991 and -K902 to -K901: the name -K901 moves to another device.
fn renumber(p: &mut Project) {
    for (from, to) in [("-K901", "-Q991"), ("-K902", "-K901")] {
        crate::ops::rename_device(p, from, to);
        p.sync_device_ids();
    }
}

/// -K901 and -K902 change their names.
fn swap(p: &mut Project) {
    for (from, to) in [("-K901", "-K999"), ("-K902", "-K901"), ("-K999", "-K902")] {
        crate::ops::rename_device(p, from, to);
        p.sync_device_ids();
    }
}

/// A project with the devices -K901 and -K902 (the ids of their symbols), whose parts are "First" and "Second".
fn two_devices() -> (Project, [u64; 2]) {
    let mut main = demo_project();
    let ids = ["-K901", "-K902"].map(|tag| add(&mut main, 0, tag));
    for (tag, part) in [("-K901", "First"), ("-K902", "Second")] {
        main.devices.entry(tag.to_string()).or_default().values.insert("device.part_number".into(), part.into());
    }
    main.sync_device_ids();
    (main, ids)
}

#[test]
fn a_renumbering_on_one_side_merges() {
    for (renames, tags) in [(renumber as fn(&mut Project), ["-Q991", "-K901"]), (swap, ["-K902", "-K901"])] {
        for by_branch in [true, false] {
            let (mut main, ids) = two_devices();
            let mut b = Branch::fork("b", &main, 0);
            b.leave_ids(&mut main);
            let mut head = b.head(&main).unwrap();
            // The other side changes something else, also of a symbol of the devices.
            let (side, other) = if by_branch { (&mut head, &mut main) } else { (&mut main, &mut head) };
            renames(side);
            other.pages[1].description = "Other".into();
            other.pages[0].symbols.iter_mut().find(|s| s.id == ids[0]).unwrap().pos.x += 40.0;
            let x = other.pages[0].symbols.iter().find(|s| s.id == ids[0]).unwrap().pos.x;
            b.record(&head);
            let merged = b.merge(&main, &BTreeMap::new()).unwrap_or_else(|e| panic!("by the branch {by_branch}: {e:?}"));
            let symbol = |id: u64| merged.pages[0].symbols.iter().find(|s| s.id == id).unwrap();
            assert_eq!(ids.map(|id| symbol(id).tag.as_str()), tags);
            assert_eq!((merged.pages[1].description.as_str(), symbol(ids[0]).pos.x), ("Other", x));
            let side = if by_branch { &head } else { &main };
            assert_eq!(merged.names, side.names, "every name has the device its side gave it to");
            assert_eq!(tags.map(|t| merged.devices[t].values["device.part_number"].as_str()), ["First", "Second"]);
        }
    }
}

/// What the other side did under the old name of a renumbered device would go to the device that has the name now.
#[test]
fn a_renumbered_device_changed_under_its_old_name_on_the_other_side_refuses_the_merge() {
    let symbol = |p: &mut Project| _ = add(p, 1, "-K901");
    let data = |p: &mut Project| _ = p.devices.get_mut("-K901").unwrap().values.insert("device.remark".into(), "Mine".into());
    for change in [&symbol as &dyn Fn(&mut Project), &data] {
        for by_branch in [true, false] {
            let (mut main, _) = two_devices();
            let mut b = Branch::fork("b", &main, 0);
            b.leave_ids(&mut main);
            let mut head = b.head(&main).unwrap();
            let (side, other) = if by_branch { (&mut head, &mut main) } else { (&mut main, &mut head) };
            renumber(side);
            change(other);
            b.record(&head);
            let refused = b.merge(&main, &BTreeMap::new()).unwrap_err();
            let refused = if refused[0].file.is_empty() { refused } else { b.merge(&main, &all(&refused, Side::Ours)).unwrap_err() };
            assert!(refused[0].place.contains("-K901") && refused[0].place.contains("-Q991"), "{refused:?}");
        }
    }
}

/// The folders of branches made before a branch had an id of its own hold only the first id.
#[test]
fn a_branch_stored_without_an_id_of_its_own_opens_and_is_written() {
    let fs = MemoryFs::shared();
    let branches = Branches::new(fs.clone(), Path::new("/plant"));
    let mut main = demo_project();
    branches.create("b", &mut main, None).unwrap();
    let first = branches.open("b").unwrap().branch.first_id;
    fs.write(Path::new("/plant/branches/b/ids.json"), format!("{{\"first\":{first}}}").as_bytes()).unwrap();
    let mut stored = branches.open("b").unwrap();
    assert!(!stored.branch.merged);
    let mut head = stored.branch.head(&main).unwrap();
    head.pages[0].description = "Branch".into();
    stored.write(&head).unwrap();
    branches.mark_merged(&stored.branch, true).unwrap();
    let back = branches.open("b").unwrap().branch;
    assert!(back.merged && back.first_id == first);
    assert_eq!(back.project().unwrap().pages[0].description, "Branch");
}

#[test]
fn a_branch_discarded_and_made_again_is_another_one() {
    let branches = Branches::new(MemoryFs::shared(), Path::new("/plant"));
    // Two programs with the same project: both make the branch with the same counter of ids.
    let (mut main, mut other) = (demo_project(), demo_project());
    branches.create("b", &mut main, None).unwrap();
    let mut stored = branches.open("b").unwrap();
    let mut head = stored.branch.head(&main).unwrap();
    branches.discard("b").unwrap();
    other.pages[1].symbols[0].pos.x += 30.0;
    branches.create("b", &mut other, None).unwrap();
    head.pages[1].symbols[0].pos.x += 10.0;
    assert!(stored.write(&head).is_err(), "its operations belong to the start of the branch discarded");
    assert_eq!(branches.open("b").unwrap().branch.project().unwrap().pages, other.pages);
}

/// A file system in memory that lists what it flushes and renames, and puts no ids in place while the flag is set.
#[derive(Debug, Default)]
struct Order(MemoryFs, std::sync::Mutex<Vec<String>>, std::sync::atomic::AtomicBool);

impl Order {
    fn note(&self, what: &str, path: &Path) {
        self.1.lock().unwrap().push(format!("{what} {}", path.file_name().unwrap_or_default().to_string_lossy()));
    }
}

impl FileSystem for Order {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        self.0.read(path)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        self.0.write(path, bytes)
    }
    fn create_new(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        self.0.create_new(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        self.note("rename", to);
        if self.2.load(std::sync::atomic::Ordering::Relaxed) && to.ends_with(IDS_FILE) {
            return Err(std::io::ErrorKind::PermissionDenied.into());
        }
        self.0.rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> std::io::Result<()> {
        self.0.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> std::io::Result<()> {
        self.0.remove_dir(path)
    }
    fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
        self.0.create_dir_all(path)
    }
    fn list(&self, dir: &Path) -> std::io::Result<Vec<crate::fsys::Entry>> {
        self.0.list(dir)
    }
    fn stat(&self, path: &Path) -> std::io::Result<crate::fsys::Stat> {
        self.0.stat(path)
    }
    fn flush(&self, path: &Path) -> std::io::Result<()> {
        self.note("flush", path);
        self.0.flush(path)
    }
    fn canonicalize(&self, path: &Path) -> std::io::Result<PathBuf> {
        self.0.canonicalize(path)
    }
}

#[test]
fn the_files_of_a_branch_are_flushed_before_they_take_their_place() {
    let fs = Arc::new(Order::default());
    let branches = Branches::new(fs.clone(), Path::new("/plant"));
    let mut main = demo_project();
    branches.create("b", &mut main, None).unwrap();
    let mut stored = branches.open("b").unwrap();
    let mut head = stored.branch.head(&main).unwrap();
    head.pages[0].description = "Branch".into();
    stored.write(&head).unwrap();
    let steps = std::mem::take(&mut *fs.1.lock().unwrap());
    let file = |f: &str| [format!("flush {f}.tmp"), format!("rename {f}"), "flush b".to_string()];
    assert_eq!(steps, [IDS_FILE, OPS_FILE, BASE_FILE, OPS_FILE].map(file).concat());
}

/// The start stays after a merge, so a second one brings back what the project took back since: it needs a yes.
#[test]
fn a_branch_remembers_that_it_was_merged() {
    let branches = Branches::new(MemoryFs::shared(), Path::new("/plant"));
    let mut main = demo_project();
    branches.create("b", &mut main, None).unwrap();
    // Open in another program too, whose steps are written after the merge.
    let mut stored = branches.open("b").unwrap();
    let b = branches.open("b").unwrap().branch;
    assert!(b.first_merge().is_ok());
    branches.mark_merged(&b, true).unwrap();
    let mut head = stored.branch.head(&main).unwrap();
    head.pages[0].description = "Branch".into();
    stored.write(&head).unwrap();
    let again = branches.open("b").unwrap().branch;
    assert!(again.merged && again.first_merge().is_err());
    assert_eq!(again.project().unwrap().pages[0].description, "Branch");
    branches.mark_merged(&again, false).unwrap();
    assert!(branches.open("b").unwrap().branch.first_merge().is_ok(), "a merge that failed takes the mark back");
    branches.discard("b").unwrap();
    branches.create("b", &mut main, None).unwrap();
    assert!(branches.mark_merged(&again, true).is_err(), "another branch of the name");
    assert!(!branches.open("b").unwrap().branch.merged);
}

/// The files of the tables by device are named by the id of the device: the conflict names its tag.
#[test]
fn a_conflict_in_the_data_of_a_device_names_its_tag() {
    let tag = demo_project().devices.keys().next().unwrap().clone();
    let (mut main, b) = branched(|p| p.devices.entry(tag.clone()).or_default().description = "Branch".into());
    main.devices.entry(tag.clone()).or_default().description = "Project".into();
    let conflicts = b.merge(&main, &BTreeMap::new()).unwrap_err();
    assert!(conflicts.iter().any(|c| c.file.starts_with("data/devices/") && c.place.contains(&tag) && !c.place.contains('~')), "{conflicts:?}");
}

/// A stored branch whose first page says "Branch", and the project, whose second page says "Main" since.
fn apart(branches: &Branches) -> (Project, Stored, Project) {
    let mut main = demo_project();
    branches.create("b", &mut main, None).unwrap();
    let mut stored = branches.open("b").unwrap();
    let mut head = stored.branch.head(&main).unwrap();
    head.pages[0].description = "Branch".into();
    stored.write(&head).unwrap();
    main.pages[1].description = "Main".into();
    (main, stored, head)
}

fn descriptions(p: &Project) -> [&str; 2] {
    [&p.pages[0].description, &p.pages[1].description]
}

/// A branch without a section is updated the same way. Undo and redo of the step go between the two starts, whatever is
/// written in between.
#[test]
fn an_update_makes_the_project_the_start_and_its_undo_takes_it_back() {
    let fs: Arc<MemoryFs> = MemoryFs::shared();
    let branches = Branches::new(fs.clone(), Path::new("/plant"));
    let (mut main, mut stored, before) = apart(&branches);
    let start = demo_project().pages[1].description.clone();
    let above = branches.ids_end().unwrap();
    let mut after = stored.update(&before, &mut main, &BTreeMap::new(), above).unwrap().unwrap();
    let kept = || branches.open("b").unwrap().branch;
    assert_eq!(descriptions(&kept().project().unwrap()), ["Branch", &start], "nothing is written before the step");
    stored.write(&after).unwrap();
    assert_eq!(descriptions(&kept().base), [&demo_project().pages[0].description, "Main"]);
    assert_eq!(descriptions(&kept().project().unwrap()), ["Branch", "Main"]);
    assert_eq!(kept().changes().unwrap().len(), 1);
    let files = || fs.list(Path::new("/plant/branches/b")).unwrap().len();
    assert_eq!((files(), branches.names()), (3, vec!["b".to_string()]));
    let mut other = branches.open("b").unwrap();
    assert!(stored.update(&after, &mut main, &BTreeMap::new(), above).unwrap().is_none(), "nothing new");
    // Undo, a second update in place of the one taken back, redo of neither.
    stored.write(&before).unwrap();
    assert_eq!((descriptions(&kept().project().unwrap()), kept().changes().unwrap().len(), files()), (["Branch", start.as_str()], 1, 3));
    assert!(other.write(&before).is_err(), "another program goes on from a start that is gone");
    stored.write(&after).unwrap();
    assert_eq!(descriptions(&kept().project().unwrap()), ["Branch", "Main"]);
    stored.write(&before).unwrap();
    main.pages[1].description = "Later".into();
    after = stored.update(&before, &mut main, &BTreeMap::new(), branches.ids_end().unwrap()).unwrap().unwrap();
    stored.write(&after).unwrap();
    assert_eq!(descriptions(&kept().project().unwrap()), ["Branch", "Later"]);
    // Merged, it brings its own change alone; discarded, nothing is left.
    let merged = kept().merge(&main, &BTreeMap::new()).unwrap();
    assert_eq!(descriptions(&merged), ["Branch", "Later"]);
    assert_eq!(merged.subprojects.start, 0);
    branches.discard("b").unwrap();
    assert!(branches.names().is_empty() && fs.list(Path::new("/plant/branches")).unwrap().is_empty());
}

/// The ids of the branch after an update are new to the project, which may have given ids after those it had before.
#[test]
fn the_ids_of_an_updated_branch_and_the_project_never_meet() {
    let branches = Branches::new(MemoryFs::shared(), Path::new("/plant"));
    let (mut main, mut stored, head) = apart(&branches);
    let mut ids = vec![add(&mut main, 0, "-K901")];
    let mut head = stored.update(&head, &mut main, &BTreeMap::new(), branches.ids_end().unwrap()).unwrap().unwrap();
    ids.push(add(&mut head, 0, "-K902"));
    stored.write(&head).unwrap();
    let mut head = branches.open("b").unwrap().branch.head(&main).unwrap();
    ids.extend([add(&mut head, 0, "-K903"), add(&mut main, 0, "-K904")]);
    branches.create("c", &mut main, None).unwrap();
    ids.push(branches.open("c").unwrap().branch.head(&main).unwrap().new_id());
    assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), 5, "{ids:?}");
}

#[test]
fn an_update_that_cannot_be_written_leaves_the_branch_as_it_was() {
    let fs = Arc::new(Order::default());
    let branches = Branches::new(fs.clone(), Path::new("/plant"));
    let (mut main, mut stored, head) = apart(&branches);
    let after = stored.update(&head, &mut main, &BTreeMap::new(), branches.ids_end().unwrap()).unwrap().unwrap();
    fs.2.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(stored.write(&after).is_err());
    assert_eq!(branches.open("b").unwrap().branch.project().unwrap().pages, head.pages);
    fs.2.store(false, std::sync::atomic::Ordering::Relaxed);
    stored.write(&after).unwrap();
    assert_eq!(descriptions(&branches.open("b").unwrap().branch.project().unwrap()), ["Branch", "Main"]);
}

/// What a merge brought is no start of the branch: an undo of the merge would take it from both. Once it is undone the
/// branch is updated and still has its work.
#[test]
fn a_merged_branch_is_updated_only_after_an_undo_of_the_merge() {
    let edits: [fn(&mut Project); 3] = [
        |p| p.pages[0].description = "Branch".into(),
        |p| _ = add(p, 0, "-K901"),
        |p| _ = p.pages.remove(3),
    ];
    for edit in edits {
        let (mut main, mut b) = branched(edit);
        let mut merged = b.merge(&main, &BTreeMap::new()).unwrap();
        b.merged = true;
        for description in ["Main", "Later"] {
            merged.pages[1].description = description.into();
            let refused = b.update(&merged, &BTreeMap::new(), 0).unwrap_err();
            assert!(refused[0].file.is_empty() && refused[0].place.contains("undo"), "{refused:?}");
        }
        // Undone, and the project went on.
        main.pages[1].description = "Main".into();
        let next = b.update(&main, &BTreeMap::new(), 0).unwrap().unwrap();
        assert!(next.merged, "a second merge is asked about");
        assert_eq!(next.changes().unwrap().len(), b.changes().unwrap().len());
        assert_eq!(next.merge(&main, &BTreeMap::new()).unwrap().pages, next.project().unwrap().pages);
    }
}

/// Another program merged the branch since it was read: its mark counts for an update, and stays with the new start and
/// with the old one after an undo.
#[test]
fn an_update_keeps_the_mark_of_a_merge_by_another_program() {
    // Merged before the update, or between the update and its writing.
    for before_update in [true, false] {
        let branches = Branches::new(MemoryFs::shared(), Path::new("/plant"));
        let (mut main, mut stored, head) = apart(&branches);
        let mark = || branches.mark_merged(&branches.open("b").unwrap().branch, true).unwrap();
        let mut merged = stored.branch.merge(&main, &BTreeMap::new()).unwrap();
        if before_update {
            mark();
            assert!(stored.update(&head, &mut merged, &BTreeMap::new(), 0).is_err(), "the project has the work of the branch");
        }
        let after = stored.update(&head, &mut main, &BTreeMap::new(), branches.ids_end().unwrap()).unwrap().unwrap();
        if !before_update {
            mark();
        }
        for state in [&after, &head, &after] {
            stored.write(state).unwrap();
            assert!(branches.open("b").unwrap().branch.first_merge().is_err());
        }
    }
}

/// A mark written from a start that is gone would name files that are not there.
#[test]
fn a_mark_is_refused_when_the_update_it_was_read_after_is_undone() {
    let branches = Branches::new(MemoryFs::shared(), Path::new("/plant"));
    let (mut main, mut stored, head) = apart(&branches);
    let after = stored.update(&head, &mut main, &BTreeMap::new(), branches.ids_end().unwrap()).unwrap().unwrap();
    stored.write(&after).unwrap();
    let read = branches.open("b").unwrap().branch;
    stored.write(&head).unwrap();
    assert!(branches.mark_merged(&read, true).is_err());
    assert_eq!(branches.open("b").unwrap().branch.project().unwrap().pages, head.pages);
}
