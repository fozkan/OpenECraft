use super::*;
use crate::fsys::MemoryFs;
use crate::model::symlib::UserSymbol;
use crate::sample::demo_project;
use crate::store::layout::ProjectFolderStore;
use crate::store::{Changeset, ProjectStore};
use std::sync::Arc;

fn with_symbol() -> Project {
    let mut prj = demo_project();
    prj.symbols.push(UserSymbol { key: "user:x".into(), name: "X".into(), ..Default::default() });
    prj
}

/// A project folder with the symbol `user:x` on a file system in memory, read as the editor reads it.
fn folder(at: &str) -> (Fs, PathBuf, Project) {
    let fs: Fs = Arc::new(MemoryFs::new());
    let manifest = PathBuf::from(format!("/{at}/plant.oecproj"));
    ProjectFolderStore::create_in(&fs, &manifest, &with_symbol()).unwrap();
    let prj = ProjectFolderStore::open_in(&fs, &manifest).unwrap().load().unwrap().project;
    (fs, manifest, prj)
}

/// The path of the file of the symbol `key` in the folder.
fn symbol_file(fs: &Fs, manifest: &Path, key: &str) -> PathBuf {
    let dir = manifest.parent().unwrap();
    super::super::layout::walk_listed(&**fs, &dir.join("library/general/symbol"))
        .into_iter()
        .map(|(p, _)| p)
        .find(|p| library::item_of_file(&super::super::layout::rel_path(dir, p), &fs.read(p).unwrap()).is_some_and(|i| i.key == key))
        .unwrap()
}

/// The file of `key` with its name set to `name`, as a text editor saves it.
fn rename_in_file(fs: &Fs, manifest: &Path, key: &str, name: &str) -> PathBuf {
    let path = symbol_file(fs, manifest, key);
    let mut envelope: serde_json::Value = serde_json::from_slice(&fs.read(&path).unwrap()).unwrap();
    envelope["item"]["name"] = serde_json::json!(name);
    fs.write(&path, &serde_json::to_vec_pretty(&envelope).unwrap()).unwrap();
    path
}

fn name(prj: &Project, key: &str) -> Option<String> {
    prj.symbols.iter().find(|s| s.key == key).map(|s| s.name.clone())
}

#[test]
fn a_file_changed_by_another_program_is_read_into_the_project_once() {
    let (fs, manifest, prj) = folder("changed");
    let mut watch = Watch::default();
    assert!(watch.scan(&fs, &manifest).is_empty(), "the files as read are no change");
    rename_in_file(&fs, &manifest, "user:x", "Edited");
    let changes = watch.scan(&fs, &manifest);
    assert_eq!((changes.changed.len(), changes.removed.len()), (1, 0));
    let applied = apply(&prj, &changes);
    assert!(applied.invalid.is_empty(), "{:?}", applied.invalid);
    assert_eq!(applied.items, vec!["symbol:user:x".to_string()]);
    let next = applied.project.unwrap();
    assert_eq!(name(&next, "user:x").as_deref(), Some("Edited"));
    assert_eq!(next.symbols.len(), prj.symbols.len(), "nothing else changed");
    see(&fs, &manifest, &applied.taken, false);
    assert!(watch.scan(&fs, &manifest).is_empty(), "seen once applied");
    // A new watch (another session of the process) finds nothing either.
    assert!(Watch::default().scan(&fs, &manifest).is_empty());
}

#[test]
fn a_file_whose_stamp_holds_is_not_read_again() {
    let at = std::time::UNIX_EPOCH + Duration::from_secs(1_000);
    let stat = Stat { len: 10, modified: Some(at), ..Stat::default() };
    let resolution = Duration::from_millis(1);
    let held = Stamp::new(&stat, "h".into(), Some(at + Duration::from_secs(5)));
    assert!(unchanged(None, Some(&held), &stat, resolution), "the first look after an open reads no file the open read");
    let racy = Stamp::new(&stat, "h".into(), Some(at));
    assert!(!unchanged(None, Some(&racy), &stat, resolution), "a stamp taken in the step of the file's time");
    let longer = Stat { len: 11, ..stat };
    assert!(!unchanged(None, Some(&held), &longer, resolution));
    assert!(unchanged(Some(&longer), Some(&held), &longer, resolution), "as at the last look");
    assert!(!unchanged(None, None, &stat, resolution));
}

#[test]
fn what_a_save_of_the_process_writes_is_no_change() {
    let (fs, manifest, prj) = folder("own");
    let mut watch = Watch::default();
    watch.scan(&fs, &manifest);
    let mut next = prj.clone();
    next.symbols.iter_mut().find(|s| s.key == "user:x").unwrap().name = "Saved".into();
    next.symbols.push(UserSymbol { key: "user:y".into(), name: "Y".into(), ..Default::default() });
    let mut store = ProjectFolderStore::open_in(&fs, &manifest).unwrap();
    store.load().unwrap();
    store.commit_with(&Changeset::between(Some(&prj), &next).unwrap(), None).unwrap();
    assert!(watch.scan(&fs, &manifest).is_empty());
}

#[test]
fn a_file_that_is_no_library_item_is_reported_and_not_applied() {
    let (fs, manifest, prj) = folder("invalid");
    let mut watch = Watch::default();
    watch.scan(&fs, &manifest);
    fs.write(&symbol_file(&fs, &manifest, "user:x"), b"{ \"half\": ").unwrap();
    let applied = apply(&prj, &watch.scan(&fs, &manifest));
    assert!(applied.project.is_none() && applied.items.is_empty());
    assert_eq!(applied.invalid.len(), 1);
    assert!(applied.invalid[0].contains("library/general/symbol/"), "{}", applied.invalid[0]);
    assert!(watch.scan(&fs, &manifest).is_empty(), "reported once, until it changes again");
}

#[test]
fn a_valid_file_is_applied_beside_an_invalid_one() {
    let (fs, manifest, prj) = folder("mixed");
    let path = rename_in_file(&fs, &manifest, "user:x", "Good");
    let rel = super::super::layout::rel_path(manifest.parent().unwrap(), &path);
    let mixed = Changes { changed: Files::from([(rel, fs.read(&path).unwrap()), ("library/general/symbol/broken.json".into(), b"{}".to_vec())]), ..Changes::default() };
    let applied = apply(&prj, &mixed);
    assert_eq!(applied.invalid.len(), 1, "{:?}", applied.invalid);
    assert_eq!(name(applied.project.as_ref().unwrap(), "user:x").as_deref(), Some("Good"));
    assert_eq!(applied.taken.changed.len(), 1);
}

#[test]
fn a_removed_file_removes_its_item() {
    let (fs, manifest, prj) = folder("removed");
    let mut watch = Watch::default();
    watch.scan(&fs, &manifest);
    fs.remove_file(&symbol_file(&fs, &manifest, "user:x")).unwrap();
    let changes = watch.scan(&fs, &manifest);
    assert_eq!((changes.changed.len(), changes.removed.len()), (0, 1));
    let applied = apply(&prj, &changes);
    assert_eq!(applied.items, vec!["symbol:user:x".to_string()]);
    assert_eq!(name(applied.project.as_ref().unwrap(), "user:x"), None);
    see(&fs, &manifest, &applied.taken, false);
    assert!(watch.scan(&fs, &manifest).is_empty());
}

#[test]
fn the_check_on_request_reads_every_file_and_a_refused_step_forgets_them() {
    let (fs, manifest, prj) = folder("all");
    assert!(Watch::default().scan_all(&fs, &manifest).is_empty(), "every file as read is no change");
    rename_in_file(&fs, &manifest, "user:x", "Edited");
    let changes = Watch::default().scan_all(&fs, &manifest);
    assert_eq!((changes.changed.len(), changes.removed.len()), (1, 0));
    let refused = take_changes(&fs, &manifest, &prj, &changes, |_| Err("refused".into()));
    assert_eq!(refused, LibraryFiles { invalid: vec!["refused".into()], ..Default::default() });
    assert_eq!(Watch::default().scan_all(&fs, &manifest), changes, "a refused step leaves the files unknown");
    let mut made = None;
    let looked = take_changes(&fs, &manifest, &prj, &changes, |next| {
        made = Some(next);
        Ok(true)
    });
    assert_eq!(looked, LibraryFiles { applied: vec!["symbol:user:x".into()], ..Default::default() });
    assert_eq!(name(&made.unwrap(), "user:x").as_deref(), Some("Edited"));
    assert!(Watch::default().scan_all(&fs, &manifest).is_empty(), "seen once applied");
}

/// #1736: a library file replaced by a link that leads out of the folder is named, not read.
#[test]
fn a_link_that_leads_out_of_the_folder_is_told_once_and_not_read() {
    let memory = Arc::new(MemoryFs::new());
    let fs: Fs = memory.clone();
    let manifest = PathBuf::from("/watched-link/plant/plant.oecproj");
    ProjectFolderStore::create_in(&fs, &manifest, &with_symbol()).unwrap();
    let prj = ProjectFolderStore::open_in(&fs, &manifest).unwrap().load().unwrap().project;
    let mut watch = Watch::default();
    assert!(watch.scan(&fs, &manifest).is_empty());
    let path = rename_in_file(&fs, &manifest, "user:x", "Outside");
    let outside = Path::new("/watched-link/outside.json");
    fs.rename(&path, outside).unwrap();
    memory.link(&path, outside).unwrap();
    let changes = watch.scan(&fs, &manifest);
    assert!(changes.changed.is_empty() && changes.removed.is_empty());
    let applied = apply(&prj, &changes);
    assert!(applied.project.is_none() && applied.invalid.len() == 1 && applied.invalid[0].contains("leads out"), "{:?}", applied.invalid);
    assert!(watch.scan(&fs, &manifest).is_empty(), "told once");
    assert_eq!(watch.scan_all(&fs, &manifest).refused.len(), 1, "on request again");
}

/// #1736: nor are the items below a folder of the library that is such a link taken for removed, until it goes.
#[test]
fn items_below_a_linked_folder_are_removed_only_when_the_link_is_gone() {
    for (i, folder) in ["library", "library/general", "library/general/symbol"].into_iter().enumerate() {
        for looked in [true, false] {
            let memory = Arc::new(MemoryFs::new());
            let fs: Fs = memory.clone();
            let manifest = PathBuf::from(format!("/watched-folder-{i}/plant/plant.oecproj"));
            ProjectFolderStore::create_in(&fs, &manifest, &with_symbol()).unwrap();
            ProjectFolderStore::open_in(&fs, &manifest).unwrap().load().unwrap();
            let mut watch = Watch::default();
            assert!(!looked || watch.scan(&fs, &manifest).is_empty());
            let (path, outside) = (manifest.with_file_name(folder), PathBuf::from("/watched-folder-outside"));
            fs.rename(&path, &outside).unwrap();
            memory.link(&path, &outside).unwrap();
            let changes = watch.scan(&fs, &manifest);
            assert!(changes.changed.is_empty() && changes.removed.is_empty(), "{folder}: {:?}", changes.removed);
            assert!(changes.refused.len() == 1 && changes.refused[0].contains("leads out"), "{folder}: {:?}", changes.refused);
            assert!(watch.scan(&fs, &manifest).is_empty(), "{folder}: told once");
            assert_eq!(watch.scan_all(&fs, &manifest).refused.len(), 1, "{folder}: on request again");
            fs.remove_file(&path).unwrap();
            assert!(watch.scan(&fs, &manifest).removed.iter().any(|rel| rel.contains("/symbol/")), "{folder}: gone with the link");
        }
    }
}

/// The path of the title block `key` of the standard `acme` in the folder of `manifest`.
fn acme_block(manifest: &Path, key: &str) -> PathBuf {
    manifest.with_file_name(format!("library/acme/title_block/{}.json", storage::file_stem(key)))
}

/// The library file of the title block `key` of `acme` with `text` on it.
fn acme_file(key: &str, text: &str) -> Vec<u8> {
    let item = serde_json::json!({ "name": key, "items": [{ "type": "Text", "pos": { "x": 1, "y": 2 }, "text": text, "size": 2, "anchor": "Left" }] });
    serde_json::to_vec_pretty(&serde_json::json!({ "format": 1, "id": "", "kind": "title_block", "standard": "acme", "key": key, "name": key, "item": item })).unwrap()
}

#[test]
fn a_file_of_a_standard_the_manifest_names_is_read_into_that_standard_alone() {
    let fs: Fs = Arc::new(MemoryFs::new());
    let manifest = PathBuf::from("/watched-acme/plant.oecproj");
    ProjectFolderStore::create_in(&fs, &manifest, &library::with_standards(demo_project())).unwrap();
    let prj = ProjectFolderStore::open_in(&fs, &manifest).unwrap().load().unwrap().project;
    let mut watch = Watch::default();
    assert!(watch.scan(&fs, &manifest).is_empty());
    fs.write(&acme_block(&manifest, "Client"), &acme_file("Client", "Edited")).unwrap();
    let mut made = None;
    let looked = take_changes(&fs, &manifest, &prj, &watch.scan(&fs, &manifest), |next| {
        made = Some(next);
        Ok(true)
    });
    assert_eq!(looked, LibraryFiles { applied: vec!["acme:title_block:Client".into()], ..Default::default() });
    let next = made.unwrap();
    assert_eq!(next.standards.libraries["acme"].title_block[0].items.len(), 1);
    assert_eq!(next.standards.libraries["iec"], prj.standards.libraries["iec"]);
    assert_eq!(next.forms.title_blocks, prj.forms.title_blocks);
    assert!(watch.scan(&fs, &manifest).is_empty(), "seen once applied");
    // Removed, it goes from the standard, and the key is found in the next one.
    fs.remove_file(&acme_block(&manifest, "Client")).unwrap();
    let applied = apply(&next, &watch.scan(&fs, &manifest));
    assert_eq!(applied.items, ["acme:title_block:Client"]);
    assert_eq!(applied.project.unwrap().shadowed("title_block", "Client"), Some("iec"));
}

#[test]
fn a_file_that_takes_the_place_of_an_item_of_another_standard_is_told() {
    let fs: Fs = Arc::new(MemoryFs::new());
    let manifest = PathBuf::from("/watched-shadow/plant.oecproj");
    let mut prj = library::with_standards(demo_project());
    prj.forms.title_blocks.push(crate::model::forms::Form { name: "Own".into(), ..Default::default() });
    ProjectFolderStore::create_in(&fs, &manifest, &prj).unwrap();
    let prj = ProjectFolderStore::open_in(&fs, &manifest).unwrap().load().unwrap().project;
    let mut watch = Watch::default();
    watch.scan(&fs, &manifest);
    for key in ["Own", "New"] {
        fs.write(&acme_block(&manifest, key), &acme_file(key, "Client")).unwrap();
    }
    let applied = apply(&prj, &watch.scan(&fs, &manifest));
    assert_eq!(applied.items.len(), 2);
    assert_eq!(applied.notes.len(), 1, "a new key takes no place: {:?}", applied.notes);
    assert!(applied.notes[0].contains("title_block:Own") && applied.notes[0].contains("acme"), "{:?}", applied.notes);
}

#[test]
fn a_folder_the_manifest_does_not_name_is_told_once_and_taken_on_request() {
    let (fs, manifest, prj) = folder("unnamed");
    let path = acme_block(&manifest, "Client");
    fs.create_dir_all(path.parent().unwrap()).unwrap();
    fs.write(&path, &acme_file("Client", "Placed")).unwrap();
    let mut watch = Watch::default();
    let told = apply(&prj, &watch.scan(&fs, &manifest));
    assert!(told.project.is_none() && told.invalid.len() == 1 && told.invalid[0].contains("library/acme"), "{:?}", told.invalid);
    assert!(watch.scan(&fs, &manifest).is_empty(), "told once");
    let mut made = None;
    let looked = take_changes(&fs, &manifest, &prj, &watch.scan_all(&fs, &manifest), |next| {
        made = Some(next);
        Ok(true)
    });
    assert_eq!((looked.applied, looked.invalid), (vec!["acme:title_block:Client".to_string()], vec![]));
    // The next commit names the standard, and an open reads it.
    let mut store = ProjectFolderStore::open_in(&fs, &manifest).unwrap();
    store.commit(&Changeset::between(Some(&prj), &made.unwrap()).unwrap()).unwrap();
    assert!(super::super::layout::unnamed_folders(&*fs, &manifest).is_empty());
    let read = ProjectFolderStore::open_in(&fs, &manifest).unwrap().load().unwrap().project;
    assert_eq!(read.standards.libraries["acme"].title_block[0].name, "Client");
}

#[test]
fn files_taken_from_a_folder_that_stays_unnamed_are_not_removed_by_the_commit() {
    let (fs, manifest, prj) = folder("held-back");
    let (taken, broken) = (acme_block(&manifest, "Client"), acme_block(&manifest, "Broken"));
    fs.create_dir_all(taken.parent().unwrap()).unwrap();
    fs.write(&taken, &acme_file("Client", "Placed")).unwrap();
    fs.write(&broken, b"{").unwrap();
    let mut made = None;
    let looked = take_changes(&fs, &manifest, &prj, &Watch::default().scan_all(&fs, &manifest), |next| {
        made = Some(next);
        Ok(true)
    });
    assert_eq!((looked.applied, looked.invalid.len()), (vec!["acme:title_block:Client".to_string()], 1));
    let mut store = ProjectFolderStore::open_in(&fs, &manifest).unwrap();
    store.commit(&Changeset::between(Some(&prj), &made.unwrap()).unwrap()).unwrap();
    assert_eq!(fs.read(&taken).unwrap(), acme_file("Client", "Placed"), "the file stays as it was placed");
    assert_eq!(fs.read(&broken).unwrap(), b"{");
    let read = ProjectFolderStore::open_in(&fs, &manifest).unwrap().load().unwrap().project;
    assert_eq!(read.standards.libraries["acme"].title_block[0].name, "Client");
}
