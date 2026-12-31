use super::*;
use crate::engine::{FieldValue, Op, TypedOp};
use crate::fsys::FileSystem as _;
use crate::sample::{demo_project, EXAMPLES};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-store-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A new numbered folder for the next store the suite makes.
fn next(dir: &Path, count: &std::cell::Cell<usize>) -> PathBuf {
    count.set(count.get() + 1);
    let dir = dir.join(count.get().to_string());
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// One conformance suite over every store: memory, split folder and project folder (the archive:
/// `archive_store/tests.rs`).
#[test]
fn every_store_conforms() {
    let dir = temp_dir("all");
    let demo = demo_project();

    conformance::suite(&demo, |prj| MemoryStore::new(prj).unwrap(), |store| store);

    let (split, count) = (dir.join("split"), std::cell::Cell::new(0));
    conformance::suite(
        &demo,
        |prj| FolderStore::create(&next(&split, &count).join("plant.oecp"), prj).unwrap(),
        |_| FolderStore::open(&split.join(count.get().to_string()).join("plant.oecp")).unwrap(),
    );
    conformance::foreign_change(
        &demo,
        |prj| FolderStore::create(&next(&split, &count).join("plant.oecp"), prj).unwrap(),
        |_, page, theirs| std::fs::write(split.join(count.get().to_string()).join(page), theirs).unwrap(),
    );

    let (folder, count) = (dir.join("folder"), std::cell::Cell::new(0));
    let manifest = |n: usize| folder.join(n.to_string()).join("Plant.oecproj");
    conformance::suite(
        &demo,
        |prj| ProjectFolderStore::create(&next(&folder, &count).join("Plant.oecproj"), prj).unwrap(),
        |_| ProjectFolderStore::open(&manifest(count.get())).unwrap(),
    );
    // Another program changes a page file behind the folder's back.
    conformance::foreign_change(
        &demo,
        |prj| ProjectFolderStore::create(&next(&folder, &count).join("Plant.oecproj"), prj).unwrap(),
        |_, page, theirs| std::fs::write(folder.join(count.get().to_string()).join(page), theirs).unwrap(),
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The folder stores on a memory file system run the same suite as on the disk.
#[test]
fn the_folder_stores_conform_on_a_memory_file_system() {
    let demo = demo_project();
    let mem: Fs = fsys::MemoryFs::shared();

    let (root, count) = (PathBuf::from("/mem/split"), std::cell::Cell::new(0));
    let index = |n: usize| root.join(n.to_string()).join("plant.oecp");
    conformance::suite(
        &demo,
        |prj| {
            count.set(count.get() + 1);
            FolderStore::create_in(&mem, &index(count.get()), prj).unwrap()
        },
        |_| FolderStore::open_in(&mem, &index(count.get())).unwrap(),
    );

    let (root, count) = (PathBuf::from("/mem/folder"), std::cell::Cell::new(0));
    let manifest = |n: usize| root.join(n.to_string()).join("Plant.oecproj");
    conformance::suite(
        &demo,
        |prj| {
            count.set(count.get() + 1);
            ProjectFolderStore::create_in(&mem, &manifest(count.get()), prj).unwrap()
        },
        |_| ProjectFolderStore::open_in(&mem, &manifest(count.get())).unwrap(),
    );
    conformance::foreign_change(
        &demo,
        |prj| {
            count.set(count.get() + 1);
            ProjectFolderStore::create_in(&mem, &manifest(count.get()), prj).unwrap()
        },
        |_, page, theirs| mem.write(&manifest(count.get()).parent().unwrap().join(page), theirs).unwrap(),
    );
}

/// The folder stores on the mirror of the browser's private file system (`fsys::mirror`):
/// a store is reopened from what reached the disk only, the log of the mirror replayed
/// through its encoding as the worker of the page replays it and the folder of the store
/// read back alone, as the worker reads it. Runs natively only: on wasm32 the project
/// folder store still reads the clock and the process id of std (`store::layout`,
/// `new_id` and the backups), which panic there (slice 3 of the plan).
#[test]
fn the_folder_stores_conform_on_the_mirror_of_the_browser() {
    use fsys::mirror::{self, Batch, MirrorFs};
    use fsys::FileSystem;
    let demo = demo_project();
    let disk = fsys::MemoryFs::shared();
    let mirror = std::cell::RefCell::new(std::sync::Arc::new(MirrorFs::new(1)));
    // The disk takes the changes of the mirror; a new mirror reads the folder back.
    let reload = |folder: &Path| {
        let batch = Batch::decode(&mirror.borrow().take().encode().unwrap()).unwrap();
        for change in &batch.changes {
            mirror::apply(&*disk, change).unwrap();
        }
        assert!(mirror.borrow().confirm(batch.mirror, batch.last()));
        let fresh = MirrorFs::new(1);
        fresh.load_with_times(fresh.id(), 0, mirror::snapshot(&*disk, folder).unwrap(), &mirror::times(&*disk, folder).unwrap()).unwrap();
        *mirror.borrow_mut() = std::sync::Arc::new(fresh);
    };
    let fs = || -> Fs { mirror.borrow().clone() };

    let (root, count) = (PathBuf::from("/opfs/split"), std::cell::Cell::new(0));
    let index = |n: usize| root.join(n.to_string()).join("plant.oecp");
    conformance::suite(
        &demo,
        |prj| {
            count.set(count.get() + 1);
            FolderStore::create_in(&fs(), &index(count.get()), prj).unwrap()
        },
        |store| {
            drop(store);
            reload(index(count.get()).parent().unwrap());
            FolderStore::open_in(&fs(), &index(count.get())).unwrap()
        },
    );

    let (root, count) = (PathBuf::from("/opfs/folder"), std::cell::Cell::new(0));
    let manifest = |n: usize| root.join(n.to_string()).join("Plant.oecproj");
    conformance::suite(
        &demo,
        |prj| {
            count.set(count.get() + 1);
            ProjectFolderStore::create_in(&fs(), &manifest(count.get()), prj).unwrap()
        },
        |store| {
            drop(store);
            reload(manifest(count.get()).parent().unwrap());
            ProjectFolderStore::open_in(&fs(), &manifest(count.get())).unwrap()
        },
    );
    // Another store of the page writes through the same mirror. A change another tab
    // makes on the disk is not seen before the folder is read again (the plan's
    // "Several tabs": the Web Lock keeps such a tab read only).
    conformance::foreign_change(
        &demo,
        |prj| {
            count.set(count.get() + 1);
            ProjectFolderStore::create_in(&fs(), &manifest(count.get()), prj).unwrap()
        },
        |_, page, theirs| fs().write(&manifest(count.get()).parent().unwrap().join(page), theirs).unwrap(),
    );
    let dir = manifest(count.get()).parent().unwrap().to_path_buf();
    reload(&dir);
    let page = |n: usize| String::from_utf8(disk.read(&dir.join(format!("pages/{}.json", demo.pages[n].id))).unwrap()).unwrap();
    assert!(page(0).contains("(other)") && !page(0).contains("(mine)"), "the foreign change reached the disk and was kept");
    assert!(page(1).contains("(mine)"), "the other change of the commit reached the disk");
    assert_eq!(fs().read(&dir.join(format!("pages/{}.json", demo.pages[1].id))).unwrap(), page(1).into_bytes(), "the reloaded mirror reads the disk");
}

/// The mirror gives each file the time the worker read of it (`File.lastModified`), so a
/// stamp taken on it holds on the next load of the page for the file no one changed, and
/// not for a file another tab changed with the same size before that load. A snapshot of
/// an earlier worker has no times: a stamp of it never holds (every check hashes).
#[test]
fn a_stamp_taken_on_the_mirror_holds_until_the_file_changes() {
    use crate::storage::stamps::{self, Stamp};
    use fsys::mirror::{decode_snapshot, encode_timed_snapshot, snapshot, times, MirrorFs};
    use fsys::FileSystem;
    let (disk, dir) = (fsys::MemoryFs::new(), Path::new("/opfs/p"));
    disk.advance(std::time::Duration::from_secs(1_765_000_000));
    disk.create_dir_all(dir).unwrap();
    disk.write(&dir.join("page.json"), b"{\"v\":1}").unwrap();
    // The page loads the folder as the worker sends it.
    let page = |nonce| {
        let mirror = MirrorFs::new(nonce);
        let (_, entries, times) = decode_snapshot(&encode_timed_snapshot(mirror.id(), &snapshot(&disk, dir).unwrap(), &times(&disk, dir).unwrap()).unwrap()).unwrap();
        mirror.load_with_times(mirror.id(), 0, entries, &times).unwrap();
        mirror
    };
    let stat = page(1).stat(&dir.join("page.json")).unwrap();
    assert!(stat.modified.is_some(), "the time of the disk");
    // Taken long after the file changed: not racy, so only a change can make it fail.
    let taken = stat.modified.unwrap() + std::time::Duration::from_secs(10);
    let stamp = Stamp::new(&stat, stamps::hash(b"{\"v\":1}"), Some(taken));
    let step = std::time::Duration::from_millis(1);
    assert!(stamp.holds(&page(2).stat(&dir.join("page.json")).unwrap(), step), "the unchanged file on the next load");
    disk.advance(std::time::Duration::from_secs(1));
    disk.write(&dir.join("page.json"), b"{\"v\":2}").unwrap();
    let now = page(3).stat(&dir.join("page.json")).unwrap();
    assert_eq!(now.len, stat.len);
    assert!(!stamp.holds(&now, step), "the file is read and its change found");
    let old = MirrorFs::new(4);
    old.load(old.id(), 0, snapshot(&disk, dir).unwrap()).unwrap();
    let timeless = old.stat(&dir.join("page.json")).unwrap();
    assert_eq!(timeless.modified, None, "a snapshot without times");
    assert!(!Stamp::new(&timeless, stamps::hash(b"{\"v\":2}"), Some(taken)).holds(&timeless, step));
}

#[test]
fn changes_between_match_the_split_files() {
    let old = demo_project();
    let mut new = old.clone();
    new.pages[0].name.push_str(" (edited)");
    let all = Changeset::between(None, &old).unwrap();
    assert!(all.removed.is_empty());
    let mut files = Files::new();
    for set in [&all.pages, &all.records, &all.files] {
        files.extend(set.clone());
    }
    assert!(files == storage::split(&old).unwrap());
    let (changed, _) = storage::split_since(&new, Some(&old)).unwrap();
    let set = Changeset::between(Some(&old), &new).unwrap();
    let mut got = set.pages.clone();
    got.extend(set.records.clone());
    got.extend(set.files.clone());
    assert!(got == changed);
    assert!(set.pages.len() == 1 && set.removed.is_empty());
}

/// Files read again give client 0, as after a merge of git, and the session goes on with its number: the counter file of
/// client 0 is no removal of its own, which git would show as a change nobody made.
#[test]
fn a_working_copy_leaves_the_counter_file_of_client_0() {
    let files = demo_project();
    let mut own = files.clone();
    (own.client, own.next_id) = (7, 1);
    assert!(!storage::split(&own).unwrap().contains_key(storage::NEXT_ID_FILE));
    assert!(Changeset::between(Some(&files), &own).unwrap().removed.is_empty());
    let mut store = MemoryStore::new(&files).unwrap();
    store.commit(&store.changes(Some(&files), &own, false).unwrap()).unwrap();
    assert!(store.read_file(storage::NEXT_ID_FILE).unwrap().is_some());
}

#[test]
fn example_projects_commit_and_reload() {
    for example in EXAMPLES {
        let prj = (example.build)();
        let mut store = MemoryStore::default();
        store.commit(&Changeset::between(None, &prj).unwrap()).unwrap();
        assert!(store.load().unwrap().project == prj, "{}", prj.info.name);
    }
}

#[test]
fn a_failed_folder_commit_leaves_the_store_as_it_was() {
    let dir = temp_dir("failed");
    let prj = demo_project();
    let mut store = FolderStore::create(&dir.join("plant.oecp"), &prj).unwrap();
    let before = store.meta();
    // A folder where the new content of a page is written first.
    std::fs::create_dir_all(dir.join(format!("pages/{}.json.tmp/in the way", prj.pages[0].id))).unwrap();
    let mut new = prj.clone();
    new.pages[0].name.push_str(" (edited)");
    assert!(store.commit(&Changeset::between(Some(&prj), &new).unwrap()).is_err());
    assert_eq!(store.meta(), before);
    assert!(store.load().unwrap().project == prj);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A session keeps what it saw of the files between its saves (`FolderStore::save_to`): a save
/// keeps and counts what another program changed, and writes nothing over a file changed by both.
#[test]
fn a_save_of_a_session_keeps_the_changes_of_other_programs() {
    let dir = temp_dir("seen");
    let index = dir.join("plant.oecp");
    let prj = demo_project();
    drop(FolderStore::create(&index, &prj).unwrap());
    let store = FolderStore::open(&index).unwrap();
    let mut mine = store.load().unwrap().project;
    let mut seen = store.into_seen();
    let page = |i: usize| dir.join(format!("pages/{}.json", prj.pages[i].id));
    let theirs = |i: usize| {
        let mut other = prj.clone();
        other.pages[i].name.push_str(" (other)");
        let content = storage::split(&other).unwrap()[&format!("pages/{}.json", prj.pages[i].id)].clone();
        std::fs::write(page(i), &content).unwrap();
        content
    };
    let kept = theirs(0);
    mine.pages[1].name.push_str(" (mine)");
    let saved = FolderStore::save_to(&index, &mine, &mut seen).unwrap();
    assert!(saved.changed > 0 && saved.foreign == 1, "{saved:?}");
    assert_eq!(seen.as_ref().unwrap().foreign().iter().cloned().collect::<Vec<_>>(), [format!("pages/{}.json", prj.pages[0].id)]);
    assert_eq!(std::fs::read(page(0)).unwrap(), kept);
    // Changed by both: refused, and what was seen stays for the next try.
    let kept = theirs(2);
    mine.pages[2].name.push_str(" (mine)");
    mine.pages[1].name.push_str(" again");
    let before = (seen.clone(), std::fs::read(page(1)).unwrap());
    assert!(FolderStore::save_to(&index, &mine, &mut seen).is_err());
    assert_eq!(std::fs::read(page(2)).unwrap(), kept);
    assert!((seen, std::fs::read(page(1)).unwrap()) == before, "nothing was written");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An embedded file a commit is to remove stays while another program changed files: a page of theirs may use
/// it. (`Changeset::between` names none, so the test does.)
#[test]
fn a_folder_commit_keeps_embedded_files_beside_changes_of_other_programs() {
    let dir = temp_dir("embedded-kept");
    let plain = demo_project();
    let mut with = plain.clone();
    let id = with.new_id();
    let mut page = crate::model::Page::new(id, "8", "Data sheet", crate::model::PageKind::Document);
    *page.graphics_mut().document_mut() = Some(crate::document::Document::new("sheet.pdf", b"%PDF-1.4 test"));
    with.pages.push(page);
    let mut without = with.clone();
    without.pages.pop();
    let mut set = Changeset::between(Some(&with), &without).unwrap();
    let used = storage::split(&without).unwrap();
    let unused: Vec<String> = storage::split(&with).unwrap().into_keys().filter(|name| name.starts_with(storage::EMBEDDED) && !used.contains_key(name)).collect();
    assert_eq!(unused.len(), 1);
    set.removed.extend(unused.iter().cloned());
    for foreign in [false, true] {
        let folder = dir.join(foreign.to_string());
        std::fs::create_dir_all(&folder).unwrap();
        let mut store = FolderStore::create(&folder.join("plant.oecp"), &with).unwrap();
        if foreign {
            let mut other = with.clone();
            other.pages[0].name.push_str(" (other)");
            let name = format!("pages/{}.json", with.pages[0].id);
            std::fs::write(folder.join(&name), &storage::split(&other).unwrap()[&name]).unwrap();
        }
        store.commit(&set).unwrap();
        assert_eq!(folder.join(&unused[0]).exists(), foreign);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_original_is_kept_under_a_name_of_its_own() {
    let dir = temp_dir("backup-names");
    let file = dir.join("old.oec");
    let conv = Conversion { from: 0.into(), steps: Vec::new(), notes: Vec::new() };
    std::fs::write(&file, "now").unwrap();
    std::fs::write(dir.join("old.oec.format0.bak"), "another original").unwrap();
    // The bytes as they were read, not as the file is now.
    let kept = backup_original(&file, &conv, Some(b"read")).unwrap().unwrap();
    assert_eq!(kept, dir.join("old.oec.format0.1.bak"));
    assert_eq!(std::fs::read(&kept).unwrap(), b"read");
    assert_eq!(std::fs::read_to_string(dir.join("old.oec.format0.bak")).unwrap(), "another original");
    // The same original is kept once; the name the question shows is the one written.
    assert_eq!(backup_path(&file, 0.into(), b"read").unwrap(), kept);
    assert_eq!(backup_original(&file, &conv, Some(b"read")).unwrap(), Some(kept));
    // Nothing converted: nothing read or written.
    assert_eq!(backup_original(&dir.join("missing.oec"), &Conversion { from: crate::model::FORMAT, steps: Vec::new(), notes: Vec::new() }, None).unwrap(), None);
    // A file that is gone needs no copy; one that cannot be read refuses.
    assert_eq!(backup_original(&dir.join("missing.oec"), &conv, None).unwrap(), None);
    std::fs::create_dir_all(dir.join("folder.oec")).unwrap();
    assert!(backup_original(&dir.join("folder.oec"), &conv, None).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The project after `edit` and what the history found it changed.
fn edited(old: &Project, edit: impl FnOnce(&mut Project)) -> (Project, ChangeSet) {
    let mut history = crate::history::History::new(old);
    let rev = history.rev;
    let mut new = old.clone();
    edit(&mut new);
    let ops = crate::engine::diff(history.committed(), &new).into_iter().map(crate::engine::Op::Typed).collect();
    assert!(history.track_ops(&new, ops, ""), "the edit changes the project");
    (history.committed().clone(), history.changes_since(rev))
}

type Edit = Box<dyn Fn(&mut Project)>;

/// Edits of every kind a fold meets: a page, a page added, one removed, the order of the
/// pages, a field beside them, a cable in its group file, device rows changed, added, removed and renamed.
fn edits() -> Vec<(&'static str, Edit)> {
    vec![
        ("page", Box::new(|p: &mut Project| p.pages[1].name.push_str(" (edited)"))),
        (
            "added",
            Box::new(|p: &mut Project| {
                let id = p.new_id();
                p.pages.push(crate::model::Page::new(id, "99", "New", crate::model::PageKind::Schematic));
            }),
        ),
        (
            "removed",
            Box::new(|p: &mut Project| {
                p.pages.remove(2);
            }),
        ),
        ("order", Box::new(|p: &mut Project| p.pages.swap(0, 1))),
        ("field", Box::new(|p: &mut Project| p.info.name.push_str(" (renamed)"))),
        ("cable", Box::new(|p: &mut Project| p.cables[0].description = "changed".into())),
        ("device", Box::new(|p: &mut Project| p.devices.get_mut("-X150").unwrap().description = "edited".into())),
        ("device added", Box::new(|p: &mut Project| add_device(p, "-K900"))),
        (
            "device removed",
            Box::new(|p: &mut Project| {
                p.devices.remove("-X151");
                p.sync_device_ids();
            }),
        ),
        ("device renamed", Box::new(|p: &mut Project| crate::ops::rename_device(p, "-X152", "-K901"))),
    ]
}

fn with_cables() -> Project {
    let mut prj = demo_project();
    for tag in ["-W901", "-W902"] {
        let id = prj.new_id();
        prj.cables.push(crate::model::Cable { id, tag: tag.into(), ..Default::default() });
    }
    for n in 100..200 {
        prj.devices.insert(format!("-X{n}"), crate::model::DeviceData { description: format!("row {n}"), ..Default::default() });
    }
    prj.sync_device_ids();
    prj
}

/// A device row added with its id, as the session gives it.
fn add_device(p: &mut Project, tag: &str) {
    p.devices.insert(tag.into(), crate::model::DeviceData { description: format!("{tag} (new)"), ..Default::default() });
    p.sync_device_ids();
}

/// `set` without the files the store of `old` holds already: what a commit of it changes. The whole
/// comparison names every file of a field that differs.
fn effect(set: &Changeset, old: &Project) -> Changeset {
    let held = storage::split(old).unwrap();
    let mut out = set.clone();
    for files in [&mut out.pages, &mut out.records, &mut out.files] {
        files.retain(|name, content| held.get(name) != Some(content));
    }
    let records = &out.records;
    out.bases.retain(|name, _| records.contains_key(name));
    out
}

/// The device files a changeset writes or removes.
fn device_files(set: &Changeset) -> BTreeSet<String> {
    set.records.keys().chain(&set.removed).filter(|name| name.starts_with("data/devices")).cloned().collect()
}

#[test]
fn the_changes_of_the_pages_touched_are_those_of_a_whole_comparison() {
    let old = with_cables();
    for (name, edit) in edits() {
        let (new, set) = edited(&old, edit);
        assert!(touched_pages(&old, &new, &set).is_some(), "{name}: the operations name the pages");
        let touched = Changeset::touched_in(&old, &new, &set, &storage::nothing_present).unwrap();
        let whole = Changeset::between(Some(&old), &new).unwrap();
        assert!(effect(&touched, &old) == effect(&whole, &old), "{name}");
        assert!(name.starts_with("device") || touched == whole, "{name}: the same files named");
        assert!(device_files(&touched).len() <= usize::from(name.starts_with("device")), "{name}: the file of the row touched, no others");
    }
    // Without knowing what changed, the project is compared whole.
    let (new, _) = edited(&old, |p| p.pages[0].name.push('!'));
    assert_eq!(touched_pages(&old, &new, &ChangeSet::all()), None);
}

/// The files of a folder on a memory file system by their path in it, without those of the
/// app that are no project files.
fn project_files(fs: &fsys::MemoryFs, dir: &Path) -> Files {
    let own = |rel: &str| rel.starts_with("journal/") || rel.starts_with(".cache/") || rel.ends_with(".oecproj") || rel == "backup.oecz";
    fs.files()
        .into_iter()
        .filter_map(|path| Some((path.strip_prefix(dir).ok()?.to_string_lossy().replace('\\', "/"), path.clone())))
        .filter(|(rel, _)| !own(rel))
        .filter_map(|(rel, path)| Some((rel, fs.read(&path).ok()?)))
        .collect()
}

#[test]
fn a_fold_writes_only_the_files_the_operations_touched() {
    let fs = fsys::MemoryFs::shared();
    let mem: Fs = fs.clone();
    let manifest = PathBuf::from("/plant/Plant.oecproj");
    let dir = manifest.parent().unwrap();
    ProjectFolderStore::create_in(&mem, &manifest, &demo_project()).unwrap();
    let mut store = ProjectFolderStore::open_in(&mem, &manifest).unwrap();
    let old = store.load().unwrap().project;
    let before = project_files(&fs, dir);
    let id = old.pages[1].id;
    let (new, set) = edited(&old, |p| p.pages[1].name.push_str(" (edited)"));
    let changes = store.touched(&old, &new, &set).unwrap();
    let page = format!("pages/{id}.json");
    assert_eq!(changes.pages.keys().collect::<Vec<_>>(), vec![&page], "the page touched, not the others");
    assert!(changes.removed.is_empty());
    let saved = store.commit_folded(&changes, Some(7), &fold::Retry::default(), None).unwrap();
    assert_eq!(saved, Saved { changed: 1, foreign: 0 });
    let after = project_files(&fs, dir);
    let written: Vec<&String> = after.iter().filter(|(rel, content)| before.get(*rel) != Some(content)).map(|(rel, _)| rel).collect();
    assert_eq!(written, vec![&page]);
    assert_eq!(fs.read(&dir.join("journal/seq.json")).unwrap(), journal::seq_json(7), "the folded number in the same step");
    assert_eq!(journal::last_seq(&*fs, dir).unwrap(), 7);
    assert!(fs.read(&dir.join(integrity::HASHES)).is_ok());
    assert!(!fs.exists(&dir.join(fold::JOURNAL)));
    assert!(ProjectFolderStore::open_in(&mem, &manifest).unwrap().load().unwrap().project == new);
}

#[test]
fn a_fold_leaves_the_files_a_full_save_writes() {
    let fs = fsys::MemoryFs::shared();
    let mem: Fs = fs.clone();
    let old = with_cables();
    for (n, (name, edit)) in edits().into_iter().enumerate() {
        let (folded, saved) = (PathBuf::from(format!("/{n}/folded/Plant.oecproj")), PathBuf::from(format!("/{n}/saved/Plant.oecproj")));
        ProjectFolderStore::create_in(&mem, &folded, &old).unwrap();
        ProjectFolderStore::create_in(&mem, &saved, &old).unwrap();
        let mut store = ProjectFolderStore::open_in(&mem, &folded).unwrap();
        let base = store.load().unwrap().project;
        let (new, set) = edited(&base, edit);
        let changes = store.touched(&base, &new, &set).unwrap();
        store.commit_folded(&changes, Some(1), &fold::Retry::default(), None).unwrap();
        let mut full = ProjectFolderStore::open_in(&mem, &saved).unwrap();
        full.load().unwrap();
        full.save(&new).unwrap();
        let (a, b) = (project_files(&fs, folded.parent().unwrap()), project_files(&fs, saved.parent().unwrap()));
        assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>(), "{name}");
        assert!(a == b, "{name}: the same bytes");
    }
}

#[test]
fn a_file_another_program_changed_is_merged_by_a_fold_not_overwritten() {
    let fs = fsys::MemoryFs::shared();
    let mem: Fs = fs.clone();
    let manifest = PathBuf::from("/plant/Plant.oecproj");
    let dir = manifest.parent().unwrap();
    ProjectFolderStore::create_in(&mem, &manifest, &with_cables()).unwrap();
    let mut store = ProjectFolderStore::open_in(&mem, &manifest).unwrap();
    let old = store.load().unwrap().project;
    let (first, second) = (old.cables.len() - 2, old.cables.len() - 1);
    // Another program changes the second cable in the group file both share.
    let mut theirs = old.clone();
    theirs.cables[second].description = "theirs".into();
    let group = storage::group_path("data/cables", old.cables[second].id);
    assert_eq!(group, storage::group_path("data/cables", old.cables[first].id), "one group file");
    fs.write(&dir.join(&group), &storage::split(&theirs).unwrap()[&group]).unwrap();
    // The fold changes the first one.
    let (new, set) = edited(&old, |p| p.cables[first].description = "ours".into());
    let changes = store.touched(&old, &new, &set).unwrap();
    let saved = store.commit_folded(&changes, Some(3), &fold::Retry::default(), None).unwrap();
    assert_eq!(saved.foreign, 0, "merged record by record");
    let read = ProjectFolderStore::open_in(&mem, &manifest).unwrap().load().unwrap().project;
    assert_eq!(read.cables[first].description, "ours");
    assert_eq!(read.cables[second].description, "theirs", "their change is kept");
    // A page file of another program is kept as theirs and counted.
    let id = old.pages[1].id;
    fs.write(&dir.join(format!("pages/{id}.json")), b"{\"theirs\":true}").unwrap();
    let mut store = ProjectFolderStore::open_in(&mem, &manifest).unwrap();
    let (newer, set) = edited(&new, |p| p.pages[1].name.push('!'));
    let changes = store.touched(&new, &newer, &set).unwrap();
    let saved = store.commit_folded(&changes, Some(4), &fold::Retry::default(), None).unwrap();
    assert_eq!(saved.foreign, 1);
    assert_eq!(fs.read(&dir.join(format!("pages/{id}.json"))).unwrap(), b"{\"theirs\":true}");
    assert_eq!(journal::folded_seq(&*fs, dir).unwrap(), 3, "the lines whose change the files lack stay to be replayed");
}

#[test]
fn the_device_table_is_split_whole_when_its_rows_are_not_certain() {
    let old = with_cables();
    let (new, set) = edited(&old, |p| p.devices.get_mut("-X150").unwrap().description = "edited".into());
    let path = |tag: &str| storage::device_path(old.names[tag]);
    let row = BTreeSet::from([path("-X150")]);
    let table: BTreeSet<String> = new.devices.keys().map(|tag| path(tag)).collect();
    let fold = |new: &Project, set: &ChangeSet, present: storage::Present| {
        let touched = Changeset::touched_in(&old, new, set, present).unwrap();
        let whole = Changeset::between_in(Some(&old), new, false, present).unwrap();
        assert!(effect(&touched, &old) == effect(&whole, &old), "the change of the whole comparison");
        device_files(&touched)
    };
    assert_eq!(fold(&new, &set, &storage::nothing_present), row);
    // The operations did not tell the rows, or the store holds the table as one file.
    assert_eq!(fold(&new, &ChangeSet([Input::Area("devices"), Input::Record("devices", 0)].into()), &storage::nothing_present), table);
    assert_eq!(fold(&new, &set, &|path| path == "data/devices.json"), table);
    // A row they did not tell differs, beside one they did and beside none.
    let mut beside = new.clone();
    beside.devices.get_mut("-X151").unwrap().description = "beside".into();
    assert_eq!(fold(&beside, &set, &storage::nothing_present), table);
    assert_eq!(fold(&new, &ChangeSet([Input::Area("cables")].into()), &storage::nothing_present), table);
    // The file of the row by its tag, of a layout before 9, goes with the row written.
    let left = storage::record_path("data/devices", &storage::file_stem("-X150"), true);
    assert_eq!(fold(&new, &set, &|path| path == left), BTreeSet::from([path("-X150"), left.clone()]));
    // A project without the ids of its devices is compared whole.
    let (bare, set) = edited(&old, |p| _ = p.devices.insert("-K901".into(), Default::default()));
    assert!(!bare.device_ids_current());
    let touched = Changeset::touched_in(&old, &bare, &set, &storage::nothing_present).unwrap();
    assert!(touched == Changeset::between(Some(&old), &bare).unwrap());
}

/// Two folders of one project: one takes the folds of the steps of a history, the other whole saves.
struct Twins {
    fs: std::sync::Arc<fsys::MemoryFs>,
    folded: ProjectFolderStore,
    saved: ProjectFolderStore,
    history: crate::history::History,
    prj: Project,
    /// The project the folded folder holds, and the revision it was folded at.
    base: Project,
    rev: u64,
}

impl Twins {
    fn new(prj: &Project) -> Twins {
        let fs = fsys::MemoryFs::shared();
        let mem: Fs = fs.clone();
        let open = |name: &str| {
            let manifest = PathBuf::from(format!("/{name}/Plant.oecproj"));
            ProjectFolderStore::create_in(&mem, &manifest, prj).unwrap();
            ProjectFolderStore::open_in(&mem, &manifest).unwrap()
        };
        let (folded, saved) = (open("folded"), open("saved"));
        let base = folded.load().unwrap().project;
        saved.load().unwrap();
        let history = crate::history::History::new(&base);
        Twins { fs, folded, saved, prj: base.clone(), rev: history.rev, history, base }
    }

    /// One step of `ops`, applied as the session applies them.
    fn ops(&mut self, ops: Vec<TypedOp>) {
        let ops: Vec<Op> = ops.into_iter().map(Op::Typed).collect();
        self.prj.apply_step(&ops).unwrap();
        assert!(self.history.track_ops(&self.prj, ops, "ops"), "the step changes the project");
    }

    /// One step of what `edit` changes.
    fn edit(&mut self, edit: impl FnOnce(&mut Project)) {
        edit(&mut self.prj);
        let ops = crate::engine::diff(self.history.committed(), &self.prj).into_iter().map(Op::Typed).collect();
        assert!(self.history.track_ops(&self.prj, ops, "edit"), "the edit changes the project");
    }

    /// Folds the steps since the last fold and saves the project whole beside; gives the number of device files
    /// the fold named.
    fn fold(&mut self, label: &str) -> usize {
        let committed = self.history.committed().clone();
        let changes = self.folded.touched(&self.base, &committed, &self.history.changes_since(self.rev)).unwrap();
        self.folded.commit_folded(&changes, None, &fold::Retry::default(), None).unwrap();
        self.saved.save(&committed).unwrap();
        let (a, b) = (project_files(&self.fs, Path::new("/folded")), project_files(&self.fs, Path::new("/saved")));
        let differ: Vec<&String> = a.keys().chain(b.keys()).filter(|name| a.get(*name) != b.get(*name)).collect();
        assert!(differ.is_empty(), "{label}: the same files with the same bytes, not {differ:?}");
        let record = |dir: &str| self.fs.read(&Path::new(dir).join(integrity::HASHES)).unwrap();
        assert!(record("/folded") == record("/saved"), "{label}: the same record of the hashes");
        assert_eq!(self.folded.changed_since_fold(), Some(Vec::new()), "{label}: the files seen are those recorded");
        assert!(self.folded.load().unwrap().project == committed, "{label}: read back");
        (self.base, self.rev) = (committed, self.history.rev);
        device_files(&changes).len()
    }
}

fn described(text: &str) -> Option<Box<crate::model::DeviceData>> {
    Some(Box::new(crate::model::DeviceData { description: text.into(), ..Default::default() }))
}

/// Every operation on the device table, its undo and its redo: a folder folded holds the files a whole save writes.
#[test]
fn a_fold_of_every_device_op_leaves_the_files_a_whole_save_writes() {
    let mut start = with_cables();
    // A placed device without a row: its id is an op of its own.
    let on = start.pages.iter().position(|pg| !pg.symbols.is_empty()).unwrap();
    let mut placed = start.pages[on].symbols[0].clone();
    (placed.id, placed.tag) = (start.new_id(), "-P1".into());
    start.pages[on].symbols.push(placed);
    start.sync_device_ids();
    // The table split whole: every device file.
    let table = usize::MAX;
    let id = |t: &Twins, tag: &str| t.prj.names.get(tag).copied();
    let row = |t: &Twins, tag: &str| t.prj.devices.get(tag).cloned().map(Box::new);
    let device = move |t: &Twins, tag: &str, after| TypedOp::Device { tag: tag.into(), id: id(t, tag), before: row(t, tag), after };

    type Step = Box<dyn Fn(&mut Twins)>;
    // The steps, and the most device files a fold of them names (one more where it empties a group file:
    // `device_rows` writes a row that stays beside it).
    let steps: Vec<(&str, usize, Step)> = vec![
        ("changed", 1, Box::new(move |t| t.ops(vec![device(t, "-X100", described("changed"))]))),
        ("created", 1, Box::new(|t| t.edit(|p| add_device(p, "-N1")))),
        ("deleted", 1, Box::new(|t| t.edit(|p| {
            p.devices.remove("-X101");
            p.sync_device_ids();
        }))),
        ("row of a placed device", 1, Box::new(move |t| t.ops(vec![device(t, "-P1", described("placed"))]))),
        ("renamed", 1, Box::new(move |t| t.ops(vec![TypedOp::RenameDevice { id: id(t, "-X102").unwrap(), before: "-X102".into(), after: "-R1".into() }]))),
        ("renamed and changed", 1, Box::new(|t| t.edit(|p| {
            crate::ops::rename_device(p, "-X103", "-R2");
            p.devices.get_mut("-R2").unwrap().description = "renamed".into();
        }))),
        ("renamed to a tag set free", 2, Box::new(|t| t.edit(|p| {
            crate::ops::rename_device(p, "-X104", "-R3");
            crate::ops::rename_device(p, "-X105", "-X104");
        }))),
        ("swapped", 2, Box::new(|t| t.edit(|p| {
            for (from, to) in [("-X106", "-TMP"), ("-X107", "-X106"), ("-TMP", "-X107")] {
                crate::ops::rename_device(p, from, to);
            }
        }))),
        ("id of a placed device", 2, Box::new(move |t| {
            let next = t.prj.new_id();
            t.ops(vec![TypedOp::DeviceId { tag: "-P1".into(), before: id(t, "-P1"), after: Some(next) }]);
        })),
        ("no id in the op", table, Box::new(move |t| t.ops(vec![TypedOp::Device { tag: "-X108".into(), id: None, before: row(t, "-X108"), after: described("no id") }]))),
        ("table set whole", table, Box::new(|t| {
            let mut after = t.prj.devices.clone();
            after.get_mut("-X109").unwrap().description = "whole".into();
            t.ops(vec![TypedOp::set_field(FieldValue::devices(t.prj.devices.clone()), FieldValue::devices(after))]);
        })),
        ("names set whole", table, Box::new(|t| {
            let mut after = t.prj.names.clone();
            after.insert("-X110".into(), t.prj.new_id());
            t.ops(vec![TypedOp::set_field(FieldValue::names(t.prj.names.clone()), FieldValue::names(after))]);
        })),
        ("a group file emptied", 1, Box::new(|t| t.edit(|p| {
            let group = storage::device_path(p.names["-X160"]);
            let gone: Vec<String> = p.devices.keys().filter(|tag| storage::device_path(p.names[tag.as_str()]) == group).cloned().collect();
            assert!(gone.len() < p.devices.len());
            gone.iter().for_each(|tag| _ = p.devices.remove(tag));
            p.sync_device_ids();
        }))),
        ("rebased", table, Box::new(|t| {
            let theirs = |p: &Project| {
                let mut p = p.clone();
                p.devices.get_mut("-X111").unwrap().description = "theirs".into();
                p
            };
            t.history.rebase(&mut t.prj, theirs);
        })),
    ];
    let mut twins = Twins::new(&start);
    for (name, most, step) in &steps {
        let most = most.saturating_add(1);
        step(&mut twins);
        let named = twins.fold(name);
        assert!(named <= most, "{name}: {named} device files named, not {most}");
        assert!(twins.history.undo(&mut twins.prj).is_none(), "{name}");
        assert!(twins.fold(&format!("{name}, undone")) <= most, "{name}");
        twins.history.redo(&mut twins.prj);
        if twins.history.rev != twins.rev {
            assert!(twins.fold(&format!("{name}, done again")) <= most, "{name}");
        }
    }
    // The ops of all kinds went through the folds.
    let seen: BTreeSet<&str> = twins.history.log().entries().iter().flat_map(|e| &e.txn.ops).filter_map(|op| match op {
        Op::Typed(TypedOp::Device { id: None, .. }) => Some("row without id"),
        Op::Typed(TypedOp::Device { before: None, .. }) => Some("row created"),
        Op::Typed(TypedOp::Device { after: None, .. }) => Some("row deleted"),
        Op::Typed(TypedOp::Device { .. }) => Some("row changed"),
        Op::Typed(TypedOp::DeviceId { before: None, .. }) => Some("id given"),
        Op::Typed(TypedOp::DeviceId { after: None, .. }) => Some("id taken"),
        Op::Typed(TypedOp::DeviceId { .. }) => Some("id changed"),
        Op::Typed(TypedOp::RenameDevice { .. }) => Some("renamed"),
        Op::Typed(TypedOp::SetField { after, .. }) if after.name() == "devices" => Some("rows whole"),
        Op::Typed(TypedOp::SetField { after, .. }) if after.name() == "names" => Some("ids whole"),
        Op::Rebase(_) => Some("rebase"),
        _ => None,
    }).collect();
    assert_eq!(seen.len(), 11, "{seen:?}");

    // All of them again in one fold, beside symbols moved.
    let mut twins = Twins::new(&start);
    for (_, _, step) in &steps[..steps.len() - 1] {
        step(&mut twins);
    }
    twins.edit(|p| p.pages[on].symbols.iter_mut().for_each(|s| s.pos.x += 4.0));
    twins.fold("all in one");
    // A project replaced under the store: compared whole.
    let other = { let mut p = twins.prj.clone(); p.devices.remove("-X120"); p.sync_device_ids(); p };
    twins.prj = other.clone();
    twins.history.replace(&other, "open");
    twins.fold("replaced");
}

/// A device or a cable that gets another tag changes the texts bound to it at the end of the step: on pages and in
/// fields that no op names. A fold writes them all the same.
#[test]
fn a_fold_writes_the_texts_a_rename_settles_beside_its_ops() {
    let mut start = with_cables();
    let (on, tag) = start.pages.iter().enumerate().find_map(|(n, pg)| pg.symbols.iter().find(|s| !s.is_cable_symbol() && start.names.contains_key(s.tag.as_str())).map(|s| (n, s.tag.clone()))).expect("a symbol of a device");
    let ids = [start.new_id(), start.new_id()];
    let item = crate::panel::PanelItem { id: ids[0], kind: crate::panel::ItemKind::Device, tag: tag.clone(), ..Default::default() };
    start.layout.enclosures.push(crate::panel::Enclosure { id: ids[1], items: vec![item], ..Default::default() });
    let wired = start.pages.iter().position(|pg| !pg.wires.is_empty()).expect("a page with wires");
    start.pages[wired].wires[0].set_cable("-W901");
    start.bind_devices();
    let mut twins = Twins::new(&start);

    let id = twins.prj.names[tag.as_str()];
    twins.ops(vec![TypedOp::RenameDevice { id, before: tag, after: "-Z010".into() }]);
    let set = twins.history.changes_since(twins.rev);
    assert!(!set.contains(Input::Layout) && !set.contains(Input::Page(twins.prj.pages[on].id)), "no op names the layout or the page: {set:?}");
    assert_eq!(twins.prj.layout.enclosures.last().unwrap().items[0].tag, "-Z010");
    assert!(twins.prj.pages[on].symbols.iter().any(|s| s.tag == "-Z010"));
    twins.fold("device renamed");

    let mut cables = twins.prj.cables.clone();
    cables.iter_mut().find(|c| c.tag == "-W901").unwrap().tag = "-W911".into();
    twins.ops(vec![TypedOp::set_field(FieldValue::cables(twins.prj.cables.clone()), FieldValue::cables(cables))]);
    assert!(!twins.history.changes_since(twins.rev).contains(Input::Page(twins.prj.pages[wired].id)), "no op names the page");
    assert!(twins.prj.pages[wired].wires[0].cable.starts_with("-W911"));
    twins.fold("cable renamed");
}

/// A guest changes a symbol on the page it was on before another program moved it: the op names that page, the
/// fold writes the page that holds the symbol.
#[test]
fn a_fold_writes_the_page_an_object_moved_to_when_the_op_names_the_page_before() {
    use crate::engine::{find, Object, Place, PropRef, Value};
    let start = with_cables();
    let from = start.pages.iter().find(|pg| pg.symbols.iter().any(|s| !s.is_cable_symbol())).expect("a page with a symbol");
    let (page, symbol) = (from.id, from.symbols.iter().find(|s| !s.is_cable_symbol()).unwrap().id);
    let other = start.pages.iter().find(|pg| pg.id != page).unwrap().id;
    let mut twins = Twins::new(&start);
    let (at, _) = find(&twins.prj, symbol).unwrap();
    twins.ops(vec![TypedOp::Move { object: symbol, from: at, to: Place { parent: other, index: 0 } }]);
    twins.fold("moved");

    let before = PropRef::SymbolFunctionText.get(&twins.prj, symbol).unwrap();
    twins.ops(vec![TypedOp::SetProp { object: symbol, page, prop: PropRef::SymbolFunctionText, before, after: Value::Text("after the move".into()) }]);
    twins.fold("property set, the page before named");

    let (_, before) = find(&twins.prj, symbol).unwrap();
    let mut after = before.clone();
    let Object::Symbol(changed) = &mut after else { unreachable!() };
    changed.pos.x += 4.0;
    twins.ops(vec![TypedOp::Update { object: symbol, page, before, after }]);
    twins.fold("updated, the page before named");
}

/// The files of a fold that stopped right after its save journal was written: the page `id`
/// as `new` has it waits beside its place.
fn stopped_fold(fs: &fsys::MemoryFs, dir: &Path, id: u64, old: &[u8], new: &[u8]) {
    let page = format!("pages/{id}.json");
    let hash = storage::stamps::hash;
    let entry = serde_json::json!({"write": [page], "remove": [], "blake3": [hash(new)], "before": [hash(old)], "removed": []});
    fs.write(&dir.join(format!("{page}.tmp")), new).unwrap();
    fs.create_dir_all(&dir.join(fold::DIR)).unwrap();
    fs.write(&dir.join(fold::JOURNAL), &serde_json::to_vec(&entry).unwrap()).unwrap();
}

#[test]
fn a_full_save_finishes_a_stopped_fold_first() {
    let fs = fsys::MemoryFs::shared();
    let mem: Fs = fs.clone();
    let manifest = PathBuf::from("/plant/Plant.oecproj");
    let dir = manifest.parent().unwrap();
    ProjectFolderStore::create_in(&mem, &manifest, &demo_project()).unwrap();
    let mut store = ProjectFolderStore::open_in(&mem, &manifest).unwrap();
    let old = store.load().unwrap().project;
    let id = old.pages[1].id;
    let mut new = old.clone();
    new.pages[1].name.push_str(" (stopped)");
    let page = format!("pages/{id}.json");
    stopped_fold(&fs, dir, id, &fs.read(&dir.join(&page)).unwrap(), &storage::split(&new).unwrap()[&page]);
    // No file waits for the next open, which would put it over what the save wrote.
    let _ = store.save(&old);
    assert!(!fs.exists(&dir.join(fold::JOURNAL)) && !fs.exists(&dir.join(format!("{page}.tmp"))));
}

/// What a save of another project keeps first: the project files and folders of an older format alone.
#[test]
fn the_older_format_of_a_project_at_a_place_is_known() {
    let dir = temp_dir("older-at");
    let mut json: serde_json::Value = serde_json::from_str(&demo_project().to_json()).unwrap();
    let file = dir.join("plant.oec");
    let index = dir.join("plant").join("project.json");
    let manifest = dir.join("plant").join("plant.oecproj");
    std::fs::write(&file, json.to_string()).unwrap();
    ProjectFolderStore::create(&manifest, &demo_project()).unwrap();
    std::fs::write(dir.join("notes.oec"), "no project").unwrap();
    for path in [&file, &manifest, &dir.join("notes.oec"), &dir.join("missing.oec")] {
        assert_eq!(older_at(path), None, "{}", path.display());
    }
    json["format"] = 2.into();
    std::fs::write(&file, json.to_string()).unwrap();
    let mut json: serde_json::Value = serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    json["project"]["format"] = 2.into();
    std::fs::write(&index, json.to_string()).unwrap();
    assert_eq!([older_at(&file), older_at(&manifest)], [Some(2.into()); 2]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every project is written in [`FORMAT`]: no file of it is raised, an older file was asked about
/// when it was opened, a missing one is none; the original of either is kept beside it.
#[test]
fn a_project_raises_no_file_it_is_written_over() {
    let dir = temp_dir("raised");
    let plain = Project::default();
    let mut raised = plain.clone();
    raised.pages[0].symbols.push(crate::model::SymbolInst { id: 900_001, sym: "coil".into(), tag: "-K1".into(), auxiliary: true, ..Default::default() });
    let file = dir.join("plant.oec");
    std::fs::write(&file, plain.to_json()).unwrap();
    let manifest = dir.join("plant").join("plant.oecproj");
    ProjectFolderStore::create(&manifest, &plain).unwrap();
    let split = dir.join("split").join("plant.oecp");
    FolderStore::create(&split, &plain).unwrap();
    for path in [&file, &manifest, &split] {
        assert_eq!(raised_from(&fsys::Native, path, &plain), None, "{}", path.display());
        assert_eq!(raised_from(&fsys::Native, path, &raised), None, "{}", path.display());
    }
    assert_eq!(keep_original(&file, FORMAT).unwrap(), dir.join(format!("plant.oec.format{FORMAT}.bak")));
    let copy = keep_original(&manifest, FORMAT).unwrap();
    assert!(copy.ends_with(format!("plant.format{FORMAT}.bak")) && copy.join("project.json").is_file(), "{}", copy.display());
    std::fs::write(&file, raised.to_json()).unwrap();
    assert_eq!(raised_from(&fsys::Native, &file, &raised), None, "in the newest format already");
    assert_eq!(raised_from(&fsys::Native, &dir.join("missing.oec"), &raised), None);
    assert!(!raises(FORMAT - 1, &raised));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A later format that only some projects need raises the files of [`FORMAT`] that it is written
/// over, as it upgrades every older format.
#[test]
fn a_dated_newest_format_raises_the_files_of_the_format() {
    let (eleven, dated) = (crate::model::FileFormat::counted(11), crate::model::FileFormat::dated(2027, 1, 15));
    assert!(raises_to(FORMAT, dated, dated));
    assert!(!raises_to(FORMAT, FORMAT, dated), "a project without the newest data is written in the format");
    assert!(!raises_to(dated, dated, dated));
    assert!(!raises_to(FORMAT - 1, dated, dated), "asked about when it was opened");
    assert!(crate::archive::refuse_newer_than(eleven, dated).is_ok());
}

/// The device `-K1` of a page renamed and its tag given to a new device: the page shows the same texts, but its file
/// names the old device by id.
#[test]
fn a_page_whose_tag_is_another_device_now_is_written_again() {
    let mut old = with_cables().complete().into_owned();
    let tag = old.pages[1].symbols.iter().find(|s| !s.tag.is_empty() && !s.is_cable_symbol()).unwrap().tag.clone();
    old.devices.entry(tag.clone()).or_default();
    let id = old.names.get(&tag).copied().unwrap();
    let (new, set) = edited(&old, |p| {
        let id = p.names.remove(&tag).unwrap();
        p.names.insert("-K990".into(), id);
        let (symbol, device) = (p.new_id(), p.new_id());
        p.names.insert(tag.clone(), device);
        let moved = crate::model::SymbolInst { id: symbol, tag: "-K990".into(), ..p.pages[1].symbols[0].clone() };
        p.pages[0].symbols.push(moved);
    });
    let tags = |p: &Project| p.pages.iter().map(|pg| pg.symbols.iter().map(|s| s.tag.clone()).collect::<Vec<_>>()).collect::<Vec<_>>();
    assert_eq!(tags(&new)[1], tags(&old)[1]);
    let (changed, _) = storage::split_since(&new, Some(&old)).unwrap();
    let mut files = storage::split(&old).unwrap();
    files.extend(changed);
    assert_eq!(tags(&storage::join(&files).unwrap().0), tags(&new));
    let touched = Changeset::touched_in(&old, &new, &set, &storage::nothing_present).unwrap();
    assert!(effect(&touched, &old) == effect(&Changeset::between(Some(&old), &new).unwrap(), &old));
    // The row of the device is in the group file of its new id alone.
    let group = |id: u64| storage::group_path("data/devices", id);
    let holds = |id: u64| touched.records.get(&group(id)).is_some_and(|c| String::from_utf8_lossy(c).contains(&format!("\"{}\"", storage::id_key(id))));
    assert!(holds(new.names.get(&tag).copied().unwrap()) && !holds(id), "{:?}", touched.records.keys());
    assert!(touched.removed.contains(&group(id)) || touched.records.contains_key(&group(id)), "{:?}", touched.removed);
}
