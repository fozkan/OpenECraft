use super::*;
use openecraft_core::fsys::{Entry, FileSystem, Stat};
use openecraft_core::model::symlib::UserSymbol;
use openecraft_core::sample::demo_project;
use openecraft_core::storage::library;
use openecraft_core::store::{history, ProjectFolder};

/// A project folder with the symbols `user:x`, `user:z`, `user:w` and `user:v`, and a copy of
/// it made by hand: the manifests of both.
fn pair(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("openecraft-library-sync-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut prj = demo_project();
    for key in ["user:x", "user:z", "user:w", "user:v"] {
        prj.symbols.push(UserSymbol { key: key.into(), name: key.into(), ..Default::default() });
    }
    ProjectFolder::create(&dir.join("original"), &prj).unwrap();
    copy_tree(&dir.join("original"), &dir.join("copy"));
    let manifest = |d: &str| std::fs::read_dir(dir.join(d)).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    (manifest("original"), manifest("copy"), dir)
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn open(manifest: &Path, now: fn() -> u64) -> Session {
    let mut s = Session::new(Project::default(), None);
    let loaded = ProjectFolder::open(manifest).unwrap().load().unwrap();
    s.replace(loaded.project, Some(manifest.display().to_string()), None);
    s.writer.now_ms = now;
    s
}

fn rename(s: &mut Session, key: &str, name: &str) {
    super::super::edit_copy(s, "rename_symbol", |p| {
        p.symbols.iter_mut().find(|x| x.key == key).unwrap().name = name.into();
        Ok(())
    })
    .unwrap();
}

fn name(prj: &Project, key: &str) -> Option<String> {
    prj.symbols.iter().find(|s| s.key == key).map(|s| s.name.clone())
}

fn row<'a>(d: &'a SyncDialog, key: &str) -> &'a Row {
    d.rows().find(|r| r.key == key).unwrap_or_else(|| panic!("no row {key}: {:?}", d.plan))
}

#[test]
fn the_dialog_shows_the_cases_proposes_the_newer_date_and_takes_only_the_chosen_rows() {
    let (original, copy, dir) = pair("cases");
    // w: changed in the copy first, then in the original (the project is newer).
    let mut c = open(&copy, || 1_000_000);
    rename(&mut c, "user:w", "W theirs");
    // A revision is dated when the journal is folded into the folder.
    c.fold_now();
    let mut o = open(&original, || 2_000_000);
    rename(&mut o, "user:z", "Z ours");
    rename(&mut o, "user:w", "W ours");
    // x newer in the copy, z changed later in the copy, y new, v removed.
    c.writer.now_ms = || 3_000_000;
    rename(&mut c, "user:x", "X 2");
    rename(&mut c, "user:z", "Z theirs");
    // Two steps: in one, the edit would take the removal and the addition for a rename.
    super::super::edit_copy(&mut c, "delete_symbol", |p| {
        p.symbols.retain(|s| s.key != "user:v");
        Ok(())
    })
    .unwrap();
    super::super::edit_copy(&mut c, "add_symbol", |p| {
        p.symbols.push(UserSymbol { key: "user:y".into(), name: "Y".into(), ..Default::default() });
        Ok(())
    })
    .unwrap();
    drop(c);

    let mut d = SyncDialog::read(openecraft_core::fsys::native(), &mut o, copy.parent().unwrap(), GENERAL).unwrap();
    assert_eq!(d.source, copy.parent().unwrap());
    let cases: Vec<(&str, Case, bool)> = ["user:x", "user:y", "user:z", "user:w", "user:v"].iter().map(|k| (*k, row(&d, k).case, d.is_chosen(row(&d, k)))).collect();
    assert_eq!(
        cases,
        vec![
            ("user:x", Case::SourceNewer, true),
            ("user:y", Case::New, true),
            ("user:z", Case::BothChanged, true),
            ("user:w", Case::BothChanged, false),
            ("user:v", Case::RemovedInSource, false),
        ]
    );
    assert_eq!((row(&d, "user:z").proposed, row(&d, "user:w").proposed), (Some("source"), Some("project")));
    assert_eq!(proposal_text(row(&d, "user:z")), tr("Source (newer)"));
    assert!(row(&d, "user:z").source_changed.as_deref().and_then(history::parse_time) > row(&d, "user:z").project_changed.as_deref().and_then(history::parse_time));
    assert!(d.same() > 0 && d.rows().all(|r| r.case != Case::Same));
    assert_eq!(d.taken(), 3);

    // The user leaves y out; only x and z are taken.
    d.choose("symbol:user:y", false);
    o.writer.now_ms = || 4_000_000;
    assert_eq!(d.apply(&mut o), Ok(2));
    assert_eq!((name(&o.prj, "user:x"), name(&o.prj, "user:z"), name(&o.prj, "user:w")), (Some("X 2".into()), Some("Z theirs".into()), Some("W ours".into())));
    assert_eq!((name(&o.prj, "user:y"), name(&o.prj, "user:v")), (None, Some("user:v".into())));
    // Written to the folder with the sync's entries.
    assert_eq!(ProjectFolder::open(&original).unwrap().load().unwrap().project.symbols, o.prj.symbols);
    let h = history::library(&openecraft_core::fsys::Native, original.parent().unwrap());
    let x = library::items(&o.prj).unwrap().items.into_iter().find(|i| i.key == "user:x").unwrap();
    assert_eq!(h.revisions("symbol", &x.id).last().map(|r| r.command.as_str()), Some("sync_library"));
    assert!(o.writer.synced().is_empty());

    // One undo step.
    o.undo();
    assert_eq!((name(&o.prj, "user:x"), name(&o.prj, "user:z")), (Some("user:x".into()), Some("Z ours".into())));
    drop(o);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_plan_made_before_a_change_is_made_again_and_nothing_is_taken() {
    let (original, copy, dir) = pair("stale");
    let mut c = open(&copy, || 1_000_000);
    rename(&mut c, "user:x", "X 2");
    drop(c);
    let mut o = open(&original, || 2_000_000);
    let mut d = SyncDialog::read(openecraft_core::fsys::native(), &mut o, &copy, GENERAL).unwrap();
    assert_eq!(row(&d, "user:x").case, Case::SourceNewer);
    d.choose("symbol:user:x", false);
    rename(&mut o, "user:z", "Z ours");
    assert_eq!(d.apply(&mut o), Err(super::super::stale_list().to_string()));
    assert_eq!(name(&o.prj, "user:x"), Some("user:x".into()));
    // The choice is kept; with nothing chosen nothing is taken.
    assert!(!d.is_chosen(row(&d, "user:x")));
    assert_eq!(d.apply(&mut o), Ok(0));
    d.reset();
    assert!(d.is_chosen(row(&d, "user:x")));
    assert_eq!(d.apply(&mut o), Ok(1));
    assert_eq!(name(&o.prj, "user:x"), Some("X 2".into()));
    drop(o);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_folder_without_library_is_refused() {
    let mut o = Session::new(demo_project(), None);
    let dir = std::env::temp_dir().join(format!("openecraft-library-sync-empty-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    assert!(SyncDialog::read(openecraft_core::fsys::native(), &mut o, &dir, GENERAL).is_err());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_project_outside_a_folder_takes_the_rows_but_leaves_no_notes_for_a_later_save() {
    let (original, copy, dir) = pair("nofolder");
    let mut c = open(&copy, || 1_000_000);
    rename(&mut c, "user:x", "X 2");
    drop(c);
    // The project of the original, not in its folder (as opened from a file).
    let mut o = Session::new(ProjectFolder::open(&original).unwrap().load().unwrap().project, None);
    let mut d = SyncDialog::read(openecraft_core::fsys::native(), &mut o, &copy, GENERAL).unwrap();
    assert!(d.folder.is_none());
    assert!(d.is_chosen(row(&d, "user:x")));
    assert_eq!(d.apply(&mut o), Ok(1));
    assert_eq!(name(&o.prj, "user:x"), Some("X 2".into()));
    // Nothing left for a Save as a folder to record after an undo.
    assert!(o.writer.synced().is_empty());
    o.undo();
    assert!(o.writer.synced().is_empty());
    drop(o);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_newer_item_is_offered_with_its_diff_and_nothing_is_taken_without_apply() {
    let (original, copy, dir) = pair("diff");
    let mut c = open(&copy, || 1_000_000);
    rename(&mut c, "user:x", "X 2");
    drop(c);
    let mut o = open(&original, || 2_000_000);
    let before = o.prj.clone();
    let mut d = SyncDialog::read(openecraft_core::fsys::native(), &mut o, &copy, GENERAL).unwrap();
    assert!(d.has_newer());
    // The first row newer in the source is shown with the fields it changes.
    let (shown, fields) = d.shown.clone().unwrap();
    assert_eq!(shown, "symbol:user:x");
    let fields = fields.unwrap();
    assert!(fields.iter().any(|f| f.path == "name" && f.before == Some(serde_json::json!("user:x")) && f.after == Some(serde_json::json!("X 2"))), "{fields:?}");
    d.show(None);
    assert!(d.shown.is_none());
    d.show(Some("symbol:user:x"));
    assert!(d.shown.is_some());
    assert_eq!(o.prj, before, "the dialog takes nothing before Apply");
    drop(o);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn only_a_master_this_user_trusted_is_read_when_a_project_opens() {
    let mut trust = MasterTrust::default();
    assert_eq!(trust.may_read(GENERAL, None), None);
    assert!(trust.asking.is_empty(), "a project without a master asks for nothing");
    let foreign = r"\\foreign-host\share\library";
    assert_eq!(trust.may_read(GENERAL, Some(foreign)), None, "a master named only by the project is not read");
    assert_eq!(trust.asking, [(GENERAL.to_string(), foreign.to_string())], "it is asked for, by its folder");
    assert_eq!(trust.may_read("acme", Some(foreign)), None);
    assert_eq!(trust.asking.len(), 2, "each standard asks, one folder trusted answers both");
    trust.trust("  ");
    assert!(trust.trusted.is_empty(), "an empty folder is not trusted");
    trust.trust(foreign);
    assert!(trust.asking.is_empty());
    assert_eq!(trust.may_read(GENERAL, Some(foreign)).as_deref(), Some(foreign), "a checked master is read");
    assert_eq!(trust.may_read(GENERAL, Some(r"\\foreign-host\share")), None, "only the exact folder trusted");
    assert_eq!(trust.asking, [(GENERAL.to_string(), r"\\foreign-host\share".to_string())]);
}

#[test]
fn following_the_master_takes_its_newer_items_as_one_step_and_keeps_the_rest() {
    let (original, copy, dir) = pair("follow");
    // The master (the copy): x newer, y new; z changed in the project later; w pinned.
    let mut c = open(&copy, || 1_000_000);
    rename(&mut c, "user:x", "X master");
    rename(&mut c, "user:z", "Z master");
    rename(&mut c, "user:w", "W master");
    super::super::edit_copy(&mut c, "add_symbol", |p| {
        p.symbols.push(UserSymbol { key: "user:y".into(), name: "Y".into(), ..Default::default() });
        Ok(())
    })
    .unwrap();
    c.fold_now();
    drop(c);
    let mut o = open(&original, || 2_000_000);
    // The project takes z from the master, then changes it: its copy is newer.
    let mut d = SyncDialog::read(openecraft_core::fsys::native(), &mut o, &copy, GENERAL).unwrap();
    for r in ["symbol:user:x", "symbol:user:y", "symbol:user:w"] {
        d.choose(r, false);
    }
    assert_eq!(d.apply(&mut o), Ok(1));
    rename(&mut o, "user:z", "Z project");
    let w = library::items(&o.prj).unwrap().items.into_iter().find(|i| i.key == "user:w").unwrap();
    super::super::edit_copy(&mut o, "pin_library_revision", |p| {
        p.standards.revision_pins.entry("symbol".into()).or_default().insert(w.id.clone());
        Ok(())
    })
    .unwrap();
    let before = o.prj.clone();

    let (n, left) = follow(openecraft_core::fsys::native(), &mut o, &copy, GENERAL).unwrap();
    assert_eq!(n, 1, "only x");
    assert_eq!((name(&o.prj, "user:x"), name(&o.prj, "user:z"), name(&o.prj, "user:w"), name(&o.prj, "user:y")), (Some("X master".into()), Some("Z project".into()), Some("user:w".into()), None));
    // What is left is offered: the new item, the newer project copy and the pinned one.
    let cases: BTreeMap<&str, Case> = left.rows().map(|r| (r.key.as_str(), r.case)).collect();
    assert_eq!(cases, BTreeMap::from([("user:w", Case::Pinned), ("user:y", Case::New), ("user:z", Case::OlderInSource)]));
    assert!(!left.has_newer());
    // A second follow takes nothing; one undo takes the follow back.
    assert_eq!(follow(openecraft_core::fsys::native(), &mut o, &copy, GENERAL).unwrap().0, 0);
    o.undo();
    assert_eq!(o.prj.symbols, before.symbols);
    drop(o);
    let _ = std::fs::remove_dir_all(dir);
}

/// The native file system, counting the reads of each file below a folder named `copy` (the
/// master of these tests).
#[derive(Debug)]
struct MasterReads {
    inner: Fs,
    reads: std::sync::Mutex<BTreeMap<PathBuf, usize>>,
}

impl FileSystem for MasterReads {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        if path.components().any(|c| c.as_os_str() == "copy") {
            *self.reads.lock().unwrap().entry(path.to_path_buf()).or_default() += 1;
        }
        self.inner.read(path)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        self.inner.write(path, bytes)
    }
    fn create_new(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        self.inner.create_new(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        self.inner.rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> std::io::Result<()> {
        self.inner.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> std::io::Result<()> {
        self.inner.remove_dir(path)
    }
    fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
        self.inner.create_dir_all(path)
    }
    fn list(&self, dir: &Path) -> std::io::Result<Vec<Entry>> {
        self.inner.list(dir)
    }
    fn stat(&self, path: &Path) -> std::io::Result<Stat> {
        self.inner.stat(path)
    }
    fn flush(&self, path: &Path) -> std::io::Result<()> {
        self.inner.flush(path)
    }
    fn canonicalize(&self, path: &Path) -> std::io::Result<PathBuf> {
        self.inner.canonicalize(path)
    }
}

#[test]
fn following_reads_the_master_once() {
    let (original, copy, dir) = pair("follow-once");
    let mut c = open(&copy, || 1_000_000);
    rename(&mut c, "user:x", "X master");
    rename(&mut c, "user:z", "Z master");
    c.fold_now();
    drop(c);
    let mut o = open(&original, || 2_000_000);
    let fs = std::sync::Arc::new(MasterReads { inner: openecraft_core::fsys::native(), reads: Default::default() });
    let (n, left) = follow(fs.clone(), &mut o, &copy, GENERAL).unwrap();
    assert_eq!(n, 2);
    assert!(!left.has_newer());
    assert_eq!((name(&o.prj, "user:x"), name(&o.prj, "user:z")), (Some("X master".into()), Some("Z master".into())));
    // The plan of what is left is made again from the master as it was read.
    let reads = fs.reads.lock().unwrap().clone();
    assert!(!reads.is_empty(), "the master is read");
    assert!(reads.values().all(|n| *n == 1), "every file of the master read once: {reads:?}");
    drop(o);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_dialogs_of_two_standards_come_one_after_the_other() {
    use openecraft_core::model::forms::Form;
    let (original, _, dir) = pair("two-standards");
    let mut o = open(&original, || 1_000_000);
    let block = |name: &str, code: &str| Form { name: name.into(), ..serde_json::from_value(serde_json::json!({ "items": [{ "type": "Text", "pos": { "x": 1, "y": 2 }, "text": code, "size": 2, "anchor": "Left" }] })).unwrap() };
    super::super::edit_copy(&mut o, "set_standards", |p| {
        p.standards.order = vec!["acme".into(), "iec".into()];
        Ok(())
    })
    .unwrap();
    // The masters: a folder each, with a new title block of its standard.
    let master = |standard: &str| {
        let mut prj = demo_project();
        prj.standards.order = vec![standard.into()];
        prj.standards.libraries.entry(standard.into()).or_default().title_block.push(block("Client", standard));
        ProjectFolder::create(&dir.join(standard), &prj).unwrap();
        dir.join(standard)
    };
    let fs = openecraft_core::fsys::native;
    let mut ui = LibrarySyncUi::default();
    for standard in ["iec", "acme"] {
        ui.show(SyncDialog::read(fs(), &mut o, &master(standard), standard).unwrap());
    }
    assert_eq!((ui.dialog.as_ref().unwrap().standard(), ui.waiting.len()), ("acme", 1));
    assert_eq!(ui.dialog.as_ref().unwrap().rows().map(Row::name).collect::<Vec<_>>(), ["acme:title_block:Client"]);
    assert_eq!(ui.dialog.as_mut().unwrap().apply(&mut o), Ok(1));
    // The next is made again for the project with the take: it is not stale.
    ui.next(&mut o);
    assert_eq!(ui.dialog.as_ref().unwrap().standard(), "iec");
    assert_eq!(ui.dialog.as_mut().unwrap().apply(&mut o), Ok(1));
    ui.next(&mut o);
    assert!(ui.dialog.is_none() && ui.error.is_none());
    assert_eq!(o.prj.standards.libraries.keys().collect::<Vec<_>>(), ["acme", "iec"]);
    drop(o);
    let _ = std::fs::remove_dir_all(dir);
}
