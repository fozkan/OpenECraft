use super::*;
use crate::engine::object::{Object, Place, PropRef, Value};
use crate::engine::{ClientId, Op, Origin, Txn, TypedOp, PROJECT};
use crate::fsys::{Entry, MemoryFs, Stat};
use crate::model::Project;
use crate::sample::demo_project;
use crate::store::{ProjectFolderStore, ProjectStore};
use std::sync::{Arc, Mutex};

const MANIFEST: &str = "/plants/north/North.oecproj";
const DAMAGED: &[u8] = b"{\"id\": 1, \"na";

/// A project folder in memory, whose next save takes the daily backup.
struct Plant {
    fs: Arc<MemoryFs>,
    prj: Project,
    seq: u64,
}

impl Plant {
    fn new() -> Plant {
        let fs = MemoryFs::shared();
        let mem: Fs = fs.clone();
        let mut demo = demo_project();
        demo.info.id = crate::uuid::v7();
        ProjectFolderStore::create_in(&mem, Path::new(MANIFEST), &demo).unwrap();
        let prj = ProjectFolderStore::open_in(&mem, Path::new(MANIFEST)).unwrap().load().unwrap().project;
        Plant { fs, prj, seq: 0 }
    }

    fn shared(&self) -> Fs {
        self.fs.clone()
    }

    fn dir(&self) -> &'static Path {
        folder_of(Path::new(MANIFEST))
    }

    /// Applies `op` and saves the project; `kept`: the history gets its line.
    fn step(&mut self, op: TypedOp, kept: bool) {
        op.apply(&mut self.prj).unwrap();
        ProjectFolderStore::open_in(&self.shared(), Path::new(MANIFEST)).unwrap().save(&self.prj).unwrap();
        self.seq += 1;
        if kept {
            let txn = Txn::new(ClientId(1), Origin::Editor, "edit", 0, vec![Op::Typed(op)]);
            journal_history::keep(&*self.fs, self.dir(), &[Line::at(self.seq, 1, "a1b2", &txn, 1_796_256_000_000 + self.seq)]).unwrap();
        }
    }

    fn rename(&mut self, page: usize, name: &str, kept: bool) {
        let pg = &self.prj.pages[page];
        let op = TypedOp::SetProp { object: pg.id, page: PROJECT, prop: PropRef::PageName, before: Value::Text(pg.name.clone()), after: Value::Text(name.into()) };
        self.step(op, kept);
    }

    /// Adds a page at the end, with a shape when `drawn`; returns its file.
    fn add_page(&mut self, kept: bool, drawn: bool) -> String {
        let index = self.prj.pages.len();
        let mut page = crate::model::Page::new(self.prj.new_id(), "Added", "", crate::model::PageKind::Schematic);
        if drawn {
            page.graphics_mut().shapes_mut().push(crate::model::Shape { id: self.prj.new_id(), ..Default::default() });
        }
        self.step(TypedOp::Create { at: Place { parent: PROJECT, index }, object: Object::Page(Box::new(page)) }, kept);
        self.page_file(index)
    }

    fn page_file(&self, page: usize) -> String {
        format!("pages/{}.json", self.prj.pages[page].id)
    }

    fn read(&self, rel: &str) -> Vec<u8> {
        self.fs.read(&self.dir().join(rel)).unwrap()
    }

    fn write(&self, rel: &str, content: &[u8]) {
        self.fs.write(&self.dir().join(rel), content).unwrap();
    }

    fn plan(&self) -> Result<Plan, String> {
        plan_in(&self.shared(), Path::new(MANIFEST))
    }

    fn load(&self) -> Result<crate::store::Loaded, String> {
        ProjectFolderStore::open_in(&self.shared(), Path::new(MANIFEST))?.load()
    }

    /// The files of the project as they are.
    fn files(&self) -> Files {
        layout::project_files(&*self.fs, Path::new(MANIFEST)).unwrap()
    }
}

fn sources(plan: &Plan) -> Vec<(&str, Source, Option<bool>)> {
    plan.files.iter().map(|f| (f.file.as_str(), f.source, f.as_saved)).collect()
}

/// A plant with a backup from before three edits: two of the first page, one of the second.
fn edited() -> Plant {
    let mut plant = Plant::new();
    plant.rename(0, "First", true);
    assert!(plant.fs.is_file(&plant.dir().join(BACKUP)), "the first save took the backup");
    plant.rename(0, "Second", true);
    plant.rename(1, "Other", true);
    plant
}

#[test]
fn a_damaged_page_comes_back_with_the_edits_after_the_backup() {
    let plant = edited();
    let (page, good) = (plant.page_file(0), plant.files());
    plant.write(&page, DAMAGED);
    assert!(plant.load().is_err());
    let plan = plant.plan().unwrap();
    assert_eq!(sources(&plan), [(page.as_str(), Source::History, Some(true))]);
    assert!(plan.notes.is_empty(), "{:?}", plan.notes);
    assert_eq!(plant.read(&page), DAMAGED, "a plan writes nothing");

    let kept = plan.apply().unwrap();
    assert!(kept.starts_with("/plants") && kept.to_string_lossy().contains("north.damaged-"), "{}", kept.display());
    assert_eq!(plant.fs.read(&kept.join(&page)).unwrap(), DAMAGED, "the damaged file is kept");
    // Byte for byte as before the damage, the second page (newer than the backup) included.
    assert!(plant.files() == good);
    let loaded = plant.load().unwrap();
    assert!(loaded.project == plant.prj && loaded.changed.is_empty(), "{:?}", loaded.changed);
    assert!(plant.plan().unwrap_err().contains("nothing to repair"));
}

#[test]
fn an_undamaged_file_newer_than_the_backup_stays_though_the_history_lacks_it() {
    let mut plant = edited();
    // Changed by a program that keeps no history.
    plant.rename(1, "By hand", false);
    let (page, good) = (plant.page_file(0), plant.files());
    plant.write(&page, DAMAGED);
    plant.plan().unwrap().apply().unwrap();
    assert!(plant.files() == good);
}

#[test]
fn a_page_and_the_index_with_both_sides_of_a_merge_are_repaired() {
    let mut plant = edited();
    let added = plant.add_page(true, false);
    let good = plant.files();
    let marked = |content: &[u8]| [&b"<<<<<<< HEAD\n"[..], content, b"=======\n", content, b">>>>>>> branch\n"].concat();
    // The page was made after the backup, which the index in the backup does not name either.
    plant.write(&added, &marked(&good[&added]));
    plant.write(INDEX_FILE, &marked(&good[INDEX_FILE]));
    let plan = plant.plan().unwrap();
    assert_eq!(sources(&plan), [(added.as_str(), Source::History, Some(true)), (INDEX_FILE, Source::History, Some(true))], "{:?}", plan.notes);
    plan.apply().unwrap();
    assert!(plant.files() == good);
    assert!(plant.load().unwrap().project == plant.prj);
}

#[test]
fn a_damaged_manifest_and_a_missing_page_come_back() {
    let plant = edited();
    let (page, good) = (plant.page_file(1), plant.files());
    plant.write("North.oecproj", b"\0\0\0\0");
    plant.fs.remove_file(&plant.dir().join(&page)).unwrap();
    let plan = plant.plan().unwrap();
    assert_eq!(plan.files.iter().map(|f| f.file.as_str()).collect::<Vec<_>>(), ["North.oecproj", page.as_str()]);
    assert!(plan.notes.is_empty(), "the index has the ID of the project: {:?}", plan.notes);
    plan.apply().unwrap();
    assert!(plant.files() == good);
    // Nothing names the project any more: told.
    plant.write("North.oecproj", DAMAGED);
    plant.write(INDEX_FILE, DAMAGED);
    let plan = plant.plan().unwrap();
    assert!(plan.notes.iter().any(|n| n.contains("cannot be checked")), "{:?}", plan.notes);
    plan.apply().unwrap();
    assert!(plant.files() == good);
}

#[test]
fn without_a_history_the_state_of_the_backup_comes_back_and_the_loss_is_named() {
    let plant = edited();
    let history = plant.dir().join("history");
    for path in plant.fs.files().into_iter().filter(|p| p.starts_with(&history)) {
        plant.fs.remove_file(&path).unwrap();
    }
    let page = plant.page_file(0);
    plant.write(&page, DAMAGED);
    let plan = plant.plan().unwrap();
    assert_eq!(sources(&plan), [(page.as_str(), Source::Backup, Some(false))]);
    assert!(plan.notes.iter().any(|n| n.contains("no change after the backup")), "{:?}", plan.notes);
    plan.apply().unwrap();
    let names: Vec<String> = plant.load().unwrap().project.pages.iter().map(|p| p.name.clone()).collect();
    assert_eq!((names[0].as_str(), names[1].as_str()), (demo_project().pages[0].name.as_str(), "Other"));
}

#[test]
fn a_page_neither_the_backup_nor_the_history_holds_is_listed_as_lost() {
    let mut plant = edited();
    let added = plant.add_page(false, true);
    let drawn = added.replace(".json", graphics::EXT);
    let drawing = plant.read(&drawn);
    let index = plant.read(INDEX_FILE);
    plant.write(&added, DAMAGED);
    let plan = plant.plan().unwrap();
    assert_eq!(sources(&plan), [(added.as_str(), Source::Lost, Some(false)), (drawn.as_str(), Source::Lost, Some(false))]);
    let kept = plan.apply().unwrap();
    assert_eq!(plant.fs.read(&kept.join(&added)).unwrap(), DAMAGED);
    assert_eq!(plant.fs.read(&kept.join(INDEX_FILE)).unwrap(), index, "the index named the page");
    assert_eq!(plant.fs.read(&kept.join(&drawn)).unwrap(), drawing, "the sound drawing is kept with its page");
    assert!(!plant.files().contains_key(&drawn));
    let loaded = plant.load().unwrap().project;
    assert_eq!(loaded.pages.len(), plant.prj.pages.len() - 1);
    assert_eq!(loaded.pages[0].name, "Second");
}

#[test]
fn a_session_that_has_the_project_open_keeps_what_another_program_wrote() {
    let mut plant = edited();
    let (page, other) = (plant.page_file(0), plant.page_file(1));
    let outside = String::from_utf8(plant.read(&other)).unwrap().replace("\"Other\"", "\"Outside\"");
    plant.write(&other, outside.as_bytes());
    plant.write(&page, DAMAGED);
    plant.plan().unwrap().apply().unwrap();
    // The project in memory is from before the change outside.
    plant.prj.pages[1].name = "Inside".into();
    let saved = ProjectFolderStore::open_in(&plant.shared(), Path::new(MANIFEST)).unwrap().save(&plant.prj);
    assert!(saved.unwrap_err().contains("another program"));
    assert_eq!(plant.read(&other), outside.as_bytes());
}

#[test]
fn an_embedded_file_only_a_snapshot_of_a_revision_names_is_not_missed() {
    let mut plant = Plant::new();
    // Released with a document on a page, which goes before the backup is taken.
    *plant.prj.pages[1].graphics_mut().document_mut() = Some(crate::document::Document::new("sheet.pdf", b"%PDF-1.4 test"));
    crate::revision::create(&mut plant.prj, "A", "2026-12-18", "ann", "Release", false);
    let save = |plant: &Plant| ProjectFolderStore::open_in(&plant.shared(), Path::new(MANIFEST)).unwrap().save(&plant.prj).unwrap();
    save(&plant);
    let documents = |plant: &Plant| plant.files().into_keys().filter(|rel| rel.starts_with("documents/")).collect::<Vec<_>>();
    let [document] = &documents(&plant)[..] else { panic!("{:?}", documents(&plant)) };
    *plant.prj.pages[1].graphics_mut().document_mut() = None;
    save(&plant);
    assert!(plant.files().iter().any(|(rel, content)| rel.starts_with("revisions/files/") && storage::named_embedded(content).iter().any(|path| disk_name(path) == *document)));
    if plant.files().contains_key(document) {
        plant.fs.remove_file(&plant.dir().join(document)).unwrap();
    }
    let (page, good) = (plant.page_file(0), plant.files());
    plant.write(&page, DAMAGED);
    let plan = plant.plan().unwrap();
    assert_eq!(plan.files.iter().map(|f| f.file.as_str()).collect::<Vec<_>>(), [page.as_str()]);
    plan.apply().unwrap();
    assert!(plant.files() == good);
}

#[test]
fn a_folder_without_a_sound_backup_of_its_own_is_refused_and_stays() {
    let plant = edited();
    plant.write(&plant.page_file(0), DAMAGED);
    let backup = plant.read(BACKUP);
    let before = plant.fs.files();
    // Damaged: cut off, and with a byte of a file changed (the checksum of the archive).
    plant.write(BACKUP, &backup[..backup.len() / 2]);
    assert!(plant.plan().unwrap_err().contains("is damaged itself"));
    let mut flipped = backup.clone();
    flipped[backup.len() / 3] ^= 0x55;
    plant.write(BACKUP, &flipped);
    assert!(plant.plan().unwrap_err().contains("is damaged itself"));
    // Of another project.
    let mut other = Plant::new();
    other.rename(0, "Elsewhere", true);
    plant.write(BACKUP, &other.read(BACKUP));
    assert!(plant.plan().unwrap_err().contains("belongs to another project"));
    plant.write("North.oecproj", DAMAGED);
    assert!(plant.plan().unwrap_err().contains("belongs to another project"), "told by the index too");
    assert_eq!(plant.fs.files(), before);
    plant.fs.remove_file(&plant.dir().join(BACKUP)).unwrap();
    assert!(plant.plan().unwrap_err().contains("has no backup"));
}

#[test]
fn a_backup_from_before_an_upgrade_is_converted_and_an_older_folder_gets_its_state() {
    let older = |plant: &Plant| {
        let mut manifest: layout::Manifest = serde_json::from_slice(&plant.read("North.oecproj")).unwrap();
        manifest.layout = layout::FOLDER_LAYOUT - 1;
        plant.write("North.oecproj", &serde_json::to_vec(&manifest).unwrap());
    };
    let mut plant = Plant::new();
    older(&plant);
    // The first save takes the backup of the older layout and raises that of the folder.
    plant.rename(0, "First", true);
    let (page, good) = (plant.page_file(0), plant.files());
    plant.write(&page, DAMAGED);
    let plan = plant.plan().unwrap();
    assert_eq!(sources(&plan), [(page.as_str(), Source::History, Some(true))]);
    // A folder of the older layout itself: the state of the backup, and the loss is named.
    older(&plant);
    let old = plant.plan().unwrap();
    assert_eq!(sources(&old), [(page.as_str(), Source::Backup, Some(false))]);
    assert!(old.notes.iter().any(|n| n.contains("older version")), "{:?}", old.notes);
    plant.write("North.oecproj", &good["North.oecproj"]);
    plan.apply().unwrap();
    assert!(plant.files() == good);
}

#[test]
fn a_client_number_two_copies_took_is_left_to_its_command() {
    let plant = edited();
    plant.fs.create_dir_all(&plant.dir().join("data/clients")).unwrap();
    plant.write("data/clients/7.json", b"<<<<<<< HEAD\n{}\n=======\n{}\n>>>>>>> branch\n");
    assert!(plant.plan().unwrap_err().contains("resolve_client_clash"));
}

#[test]
fn a_file_changed_since_the_plan_stops_the_repair() {
    let plant = edited();
    let page = plant.page_file(0);
    plant.write(&page, DAMAGED);
    let plan = plant.plan().unwrap();
    plant.write(&page, b"resolved by hand");
    assert!(plan.apply().unwrap_err().contains("plan it again"));
    assert_eq!(plant.read(&page), b"resolved by hand");
}

/// A program killed after `left` renames: no file is renamed or removed any more.
#[derive(Debug)]
struct Killed {
    fs: Arc<MemoryFs>,
    left: Mutex<usize>,
}

impl FileSystem for Killed {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.fs.read(path)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.fs.write(path, bytes)
    }
    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.fs.create_new(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        let mut left = self.left.lock().unwrap();
        *left = left.checked_sub(1).ok_or_else(|| io::Error::other("the program was killed"))?;
        self.fs.rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        if *self.left.lock().unwrap() == 0 {
            return Err(io::Error::other("the program was killed"));
        }
        self.fs.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        self.fs.remove_dir(path)
    }
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.fs.create_dir_all(path)
    }
    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        self.fs.list(dir)
    }
    fn stat(&self, path: &Path) -> io::Result<Stat> {
        self.fs.stat(path)
    }
    fn flush(&self, path: &Path) -> io::Result<()> {
        self.fs.flush(path)
    }
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.fs.canonicalize(path)
    }
    fn id(&self) -> u64 {
        self.fs.id()
    }
}

#[test]
fn a_kill_between_the_steps_leaves_the_folder_damaged_or_repaired() {
    let (mut finished, mut again) = (0, 0);
    // Two copies beside the folder, the save journal, then the two pages and the record of the hashes.
    for renames in 0..6 {
        let plant = edited();
        let pages = [plant.page_file(0), plant.page_file(1)];
        let good = plant.files();
        for page in &pages {
            plant.write(page, DAMAGED);
        }
        let mut plan = plant.plan().unwrap();
        plan.fs = Arc::new(Killed { fs: plant.fs.clone(), left: Mutex::new(renames) });
        assert!(plan.apply().is_err(), "killed after {renames} renames");
        // The next open finishes a step that has its journal; otherwise both pages are still damaged.
        if plant.load().is_err() {
            assert!(pages.iter().all(|page| plant.read(page) == DAMAGED), "after {renames} renames");
            let kept = plant.plan().unwrap().apply().unwrap();
            assert!(!kept.to_string_lossy().ends_with("-2.bak"), "the copies of the stopped repair are taken again");
            again += 1;
        } else {
            finished += 1;
        }
        assert!(plant.files() == good, "after {renames} renames");
        assert!(plant.load().unwrap().project == plant.prj);
    }
    assert_eq!((again, finished), (3, 3));
}

#[test]
fn a_conflict_nobody_decided_is_no_change_to_recover() {
    let mut plant = edited();
    let (page, good) = (plant.page_file(0), plant.files());
    let pg = &plant.prj.pages[0];
    let op = TypedOp::SetProp { object: pg.id, page: PROJECT, prop: PropRef::PageName, before: Value::Text(pg.name.clone()), after: Value::Text("Undecided".into()) };
    let txn = Txn::new(ClientId(1), Origin::Editor, open_replay::UNDECIDED, 0, vec![Op::Typed(op)]);
    plant.seq += 1;
    journal_history::keep(&*plant.fs, plant.dir(), &[Line::at(plant.seq, 1, "a1b2", &txn, 1_796_256_000_000 + plant.seq)]).unwrap();
    plant.write(&page, DAMAGED);
    plant.plan().unwrap().apply().unwrap();
    assert_eq!(plant.read(&page), good[&page]);
}

#[test]
fn a_folder_another_program_hosts_is_refused() {
    let dir = std::env::temp_dir().join(format!("openecraft-repair-hosted-{}", std::process::id()));
    let fs = fsys::native();
    fs.create_dir_all(&dir).unwrap();
    let host = fs.try_hold(&dir.join(local::LOCK_FILE)).unwrap().unwrap();
    assert_eq!(kind_of(&refuse_open_elsewhere(&*fs, &dir).unwrap_err()), ErrorKind::Locked);
    drop(host);
    refuse_open_elsewhere(&*fs, &dir).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn changes_a_clean_up_of_the_history_dropped_are_named() {
    let plant = edited();
    let page = plant.page_file(0);
    plant.write(&page, DAMAGED);
    let named = |plan: &Plan| plan.notes.iter().any(|n| n.contains("cleaned up to 2999-01-01"));
    assert!(!named(&plant.plan().unwrap()));
    journal_history::clean(&*plant.fs, plant.dir(), "2999-01-01", false).unwrap();
    let plan = plant.plan().unwrap();
    assert_eq!(sources(&plan), [(page.as_str(), Source::Backup, Some(false))]);
    assert!(named(&plan), "{:?}", plan.notes);
}

/// `backup.oecz` is in no commit: it stays when git switches to a branch without its last changes.
#[test]
fn a_backup_with_changes_the_history_of_the_folder_lacks_is_told() {
    let mut plant = Plant::new();
    // The history has a change before the first save, which takes the backup.
    let (object, before) = (plant.prj.pages[1].id, plant.prj.pages[1].name.clone());
    let op = TypedOp::SetProp { object, page: PROJECT, prop: PropRef::PageName, before: Value::Text(before), after: Value::Text("Theirs".into()) };
    let txn = Txn::new(ClientId(1), Origin::Editor, "edit", 0, vec![Op::Typed(op)]);
    journal_history::keep(&*plant.fs, plant.dir(), &[Line::at(9, 1, "a1b2", &txn, 1_796_256_000_009)]).unwrap();
    plant.rename(0, "First", false);
    plant.write(&plant.page_file(0), DAMAGED);
    let told = |plan: &Plan| plan.notes.iter().any(|n| n.contains("another git branch"));
    assert!(!told(&plant.plan().unwrap()));
    let history = plant.dir().join(journal_history::DIR);
    for file in plant.fs.files().into_iter().filter(|file| file.starts_with(&history)) {
        plant.fs.remove_file(&file).unwrap();
    }
    assert!(told(&plant.plan().unwrap()));
}

/// The repair neither reads nor writes what a link out of the folder leads to.
#[test]
fn a_damaged_file_behind_a_link_out_of_the_folder_is_not_repaired() {
    let plant = edited();
    let (page, outside) = (plant.dir().join(plant.page_file(0)), Path::new("/theirs.json"));
    plant.fs.write(outside, DAMAGED).unwrap();
    plant.fs.remove_file(&page).unwrap();
    plant.fs.link(&page, outside).unwrap();
    assert!(plant.plan().unwrap_err().contains("leads out"));
    assert_eq!(plant.fs.read(outside).unwrap(), DAMAGED);
}
