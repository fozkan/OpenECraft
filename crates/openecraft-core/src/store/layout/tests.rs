use super::*;
use crate::document::Document;
use crate::model::{Page, PageKind};
use crate::sample::demo_project;
use crate::zip::ZipWriter;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openecraft-layout-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn with_document() -> Project {
    let mut prj = demo_project();
    let id = prj.new_id();
    let mut doc = Page::new(id, "8", "Data sheet", PageKind::Document);
    *doc.graphics_mut().document_mut() = Some(Document::new("sheet.pdf", b"%PDF-1.4 test"));
    prj.pages.push(doc);
    let id = prj.new_id();
    prj.pages[0].texts.push(crate::model::TextItem { id, text: "{rung}".into(), rungs: Some(crate::frame::Rungs { count: 12, ..Default::default() }), ..Default::default() });
    prj
}

/// The demo as the JSON of an older format.
fn old_json(format: u32) -> String {
    let mut v: serde_json::Value = serde_json::from_str(&demo_project().to_json()).unwrap();
    v["format"] = format.into();
    serde_json::to_string(&v).unwrap()
}

#[test]
fn manifests_are_known_by_their_extension() {
    assert!(is_manifest(Path::new("plant/Plant.oecproj")) && is_manifest(Path::new("PLANT.OECPROJ")));
    assert!(!is_manifest(Path::new("plant.oecp")) && !is_manifest(Path::new("plant.oec")));
}

#[test]
fn a_project_round_trips_through_a_folder() {
    let dir = temp_dir("round-trip").join("plant");
    let prj = with_document();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    let manifest = dir.join(format!("{}.oecproj", file_stem(&prj.info.name)));
    assert!(manifest.is_file() && dir.join("models").is_dir() && dir.join("pages").is_dir());
    assert!(dir.join(".gitattributes").is_file() && dir.join("project.json").is_file());
    // The embedded file is in documents/ by its hash.
    let docs: Vec<_> = std::fs::read_dir(dir.join("documents")).unwrap().flatten().collect();
    assert_eq!(docs.len(), 1);
    assert!(docs[0].file_name().to_string_lossy().ends_with(".pdf") && !dir.join("files").exists());

    let reopened = ProjectFolder::open(&manifest).unwrap();
    assert_eq!(reopened, folder);
    assert_eq!((reopened.manifest.name.as_str(), reopened.manifest.format), (prj.info.name.as_str(), prj.file_format()));
    assert_eq!(reopened.manifest.id.len(), 32);
    assert_eq!(reopened.manifest.standards, ["general"]);
    let loaded = reopened.load().unwrap();
    assert!(loaded.project == prj && !loaded.conversion.converted());
    // The same project changes no file; an edit changes one page; a removed page loses its file.
    assert_eq!(reopened.save(&prj).unwrap().changed, 0);
    let mut edited = prj.clone();
    edited.pages[0].name.push_str(" (edited)");
    assert_eq!(reopened.save(&edited).unwrap().changed, 1);
    edited.pages.remove(1);
    assert!(reopened.save(&edited).unwrap().changed >= 1);
    assert!(reopened.load().unwrap().project == edited);
    // The standards of the project and the items of IEC come back.
    assert!(!std::fs::read_to_string(dir.join("project.json")).unwrap().contains("\"standards\""));
    // (Without the points placed for wire numbers, which need a newer format.)
    let mut standards = edited.clone();
    standards.pages.iter_mut().for_each(|pg| pg.conn_defs.clear());
    // And without part references, which need the newest format too (roadmap 2.22).
    standards.devices.values_mut().for_each(|d| d.parts.clear());
    standards.standards.libraries.entry("iec".into()).or_default().plot_frame.push(crate::frame::PlotFrame { name: "Client".into(), ..Default::default() });
    standards.standards.order = vec!["iec".into()];
    standards.format = standards.file_format();
    reopened.save(&standards).unwrap();
    let index = std::fs::read_to_string(dir.join("project.json")).unwrap();
    assert!(index.contains("\"standards\"") && index.contains(&format!("\"format\": {},", crate::model::FORMAT.number())));
    assert!(reopened.load().unwrap().project == standards);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_folder_of_others_is_not_taken() {
    let dir = temp_dir("not-empty");
    std::fs::write(dir.join("notes.txt"), "mine").unwrap();
    assert!(ProjectFolder::create(&dir, &demo_project()).is_err());
    assert_eq!(std::fs::read_to_string(dir.join("notes.txt")).unwrap(), "mine");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_newer_layout_is_refused() {
    let dir = temp_dir("newer");
    let manifest = dir.join("a.oecproj");
    std::fs::write(&manifest, format!("{{\"layout\": {}}}", FOLDER_LAYOUT + 2)).unwrap();
    let err = ProjectFolder::open(&manifest).unwrap_err();
    assert!(!err.contains("oecdb"), "a newer layout is not taken for a database folder: {err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_database_folder_of_a_develop_build_is_refused_with_its_backup() {
    let base = temp_dir("db-layout");
    let dir = base.join("plant");
    std::fs::create_dir_all(&dir).unwrap();
    let manifest = dir.join("plant.oecproj");
    std::fs::write(&manifest, format!("{{\"layout\": {DB_LAYOUT}}}")).unwrap();
    std::fs::write(dir.join("project.oecdb"), b"x").unwrap();
    let error = ProjectFolder::open(&manifest).err().unwrap();
    assert!(error.contains("project.oecdb") && error.contains(&format!("{}.split.bak", dir.display())), "{error}");
    // The layout of a folder with library files is another one: a stray database file does not matter.
    assert_ne!(FOLDER_LAYOUT, DB_LAYOUT);
    std::fs::write(&manifest, format!("{{\"layout\": {FOLDER_LAYOUT}}}")).unwrap();
    assert!(ProjectFolder::open(&manifest).is_ok());
    // Without its database the develop layout is still none this version writes.
    std::fs::write(&manifest, format!("{{\"layout\": {DB_LAYOUT}}}")).unwrap();
    std::fs::remove_file(dir.join("project.oecdb")).unwrap();
    let error = ProjectFolder::open(&manifest).err().unwrap();
    assert!(error.contains(&format!("file layout {DB_LAYOUT}")), "{error}");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn old_files_become_a_folder_with_a_backup() {
    let dir = temp_dir("import");
    let prj = with_document();
    // .oec of format 2: converted, so the original is backed up.
    let oec = dir.join("old.oec");
    std::fs::write(&oec, old_json(2)).unwrap();
    let (folder, conv, backup) = ProjectFolder::import(&oec, &dir.join("from-oec")).unwrap();
    assert!(conv.converted() && conv.from == 2);
    assert!(backup.is_some_and(|b| b.is_file()) && oec.is_file());
    assert_eq!(folder.load().unwrap().project.pages.len(), demo_project().pages.len());
    // .oec of the current format: no conversion, no backup.
    let current = dir.join("current.oec");
    std::fs::write(&current, prj.to_json()).unwrap();
    let (folder, conv, backup) = ProjectFolder::import(&current, &dir.join("from-current")).unwrap();
    assert!(!conv.converted() && backup.is_none());
    assert!(folder.load().unwrap().project == prj);
    // .oecz of this version and of version 1 (one project file, format 2).
    let oecz = dir.join("new.oecz");
    std::fs::write(&oecz, archive::archive_with(&prj, &Default::default(), Vec::new()).unwrap()).unwrap();
    let (folder, conv, _) = ProjectFolder::import(&oecz, &dir.join("from-oecz")).unwrap();
    assert!(!conv.converted() && folder.load().unwrap().project.pages.len() == prj.pages.len());
    let mut zip = ZipWriter::new("2026-01-01");
    zip.add("project.oec", old_json(2).as_bytes());
    zip.add("manifest.json", b"{\"version\": 1}");
    let v1 = dir.join("v1.oecz");
    std::fs::write(&v1, zip.finish()).unwrap();
    let (folder, conv, backup) = ProjectFolder::import(&v1, &dir.join("from-v1")).unwrap();
    assert!(conv.from == 2 && backup.is_some_and(|b| b.is_file()));
    assert_eq!(folder.load().unwrap().project.pages.len(), demo_project().pages.len());
    // .oecp split project.
    let index = dir.join("split").join("plant.oecp");
    split_folder::save(&index, &prj).unwrap();
    let (folder, conv, backup) = ProjectFolder::import(&index, &dir.join("from-split")).unwrap();
    assert!(!conv.converted() && backup.is_none());
    assert!(folder.load().unwrap().project == prj);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_folder_exports_to_an_oec_file_that_still_opens() {
    let dir = temp_dir("export");
    let prj = with_document();
    let folder = ProjectFolder::create(&dir.join("plant"), &prj).unwrap();
    let file = dir.join("out.oec");
    folder.export(&file).unwrap();
    let (back, conv) = archive::read_project(&std::fs::read(&file).unwrap()).unwrap();
    assert!(back == prj && !conv.converted());
    let _ = std::fs::remove_dir_all(&dir);
}

fn page_files(dir: &Path) -> Vec<PathBuf> {
    walk(&fsys::Native, &dir.join("pages"))
}

#[test]
fn changes_of_others_survive_a_save() {
    let dir = temp_dir("foreign").join("plant");
    let prj = demo_project();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    let mut mine = folder.load().unwrap().project;
    let files = page_files(&dir);
    // Another program (a pull) changes one page, adds one and the project is saved meanwhile.
    let changed = std::fs::read_to_string(&files[0]).unwrap().replacen("\"name\"", "\"name\": \"x\", \"name_was\"", 1);
    std::fs::write(&files[0], &changed).unwrap();
    std::fs::write(dir.join("pages").join("999999.json"), "{}").unwrap();
    mine.info.name.push_str(" (mine)");
    let saved = folder.save(&mine).unwrap();
    assert_eq!(saved.foreign, 2, "the changed and the new page");
    assert_eq!(std::fs::read_to_string(&files[0]).unwrap(), changed);
    assert!(dir.join("pages").join("999999.json").is_file());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_peek_leaves_the_files_a_load_read() {
    let dir = temp_dir("peek").join("plant");
    let folder = ProjectFolder::create(&dir, &demo_project()).unwrap();
    assert!(folder.is_current());
    let mut mine = folder.load().unwrap().project;
    let files = page_files(&dir);
    let changed = std::fs::read_to_string(&files[0]).unwrap().replacen("\"name\"", "\"name\": \"x\", \"name_was\"", 1);
    std::fs::write(&files[0], &changed).unwrap();
    // A tool that only reads the folder meanwhile: the save still finds the change of the other program.
    ProjectFolder::open(&folder.manifest_path).unwrap().peek().unwrap();
    mine.info.name.push_str(" (mine)");
    assert_eq!(folder.save(&mine).unwrap().foreign, 1);
    assert_eq!(std::fs::read_to_string(&files[0]).unwrap(), changed);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_replaced_document_is_removed_and_not_read() {
    let dir = temp_dir("documents").join("plant");
    let prj = with_document();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    let mut mine = folder.load().unwrap().project;
    let page = mine.pages.iter_mut().find(|p| p.graphics().document().is_some()).unwrap();
    *page.graphics_mut().document_mut() = Some(Document::new("sheet.pdf", b"%PDF-1.4 replaced"));
    assert!(folder.save(&mine).unwrap().changed >= 1);
    let names: Vec<_> = std::fs::read_dir(dir.join("documents")).unwrap().flatten().collect();
    assert_eq!(names.len(), 1, "the old file is gone");
    // A file nobody names is not read.
    std::fs::write(dir.join("documents").join("orphan.pdf"), b"x").unwrap();
    assert!(folder.load().unwrap().project == mine);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_converted_folder_is_backed_up_as_a_whole() {
    let dir = temp_dir("backup").join("plant");
    let folder = ProjectFolder::create(&dir, &with_document()).unwrap();
    // Make the project of the folder look like an older format.
    let index = dir.join("project.json");
    let mut json: serde_json::Value = serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    json["project"]["format"] = 2.into();
    let old = serde_json::to_string_pretty(&json).unwrap();
    std::fs::write(&index, &old).unwrap();
    let loaded = folder.load().unwrap();
    assert!(loaded.conversion.converted());
    let backup = backup_original(&dir.join("x.oecproj"), &loaded.conversion).unwrap().unwrap();
    assert_eq!(std::fs::read_to_string(backup.join("project.json")).unwrap(), old);
    assert!(backup.join("documents").is_dir());
    // Upgraded again without a change (opened, not written): the copy of the same files is kept once.
    assert_eq!(backup_original(&dir.join("x.oecproj"), &loaded.conversion).unwrap().unwrap(), backup);
    let next = backup.with_file_name("plant.format2.1.bak");
    assert!(!next.exists());
    // Another original gets a copy of its own; the earlier one stays.
    std::fs::write(dir.join("documents").join("added.txt"), b"x").unwrap();
    assert_eq!(backup_original(&dir.join("x.oecproj"), &loaded.conversion).unwrap().unwrap(), next);
    assert!(next.join("documents").join("added.txt").is_file() && !backup.join("documents").join("added.txt").exists());
    // A folder in the current format needs none.
    let current = ProjectFolder::create(&dir.parent().unwrap().join("current"), &demo_project()).unwrap();
    assert!(backup_original(&current.manifest_path, &current.load().unwrap().conversion).unwrap().is_none());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_chosen_manifest_gets_a_folder_of_its_own() {
    let dir = temp_dir("place");
    assert_eq!(place(&dir.join("a.oecproj")), dir.join("a.oecproj"));
    std::fs::write(dir.join("other.txt"), "x").unwrap();
    assert_eq!(place(&dir.join("a")), dir.join("a").join("a.oecproj"));
    let _ = std::fs::remove_dir_all(&dir);
}

fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = ZipWriter::new("2026-12-01");
    for (name, content) in entries {
        z.add(name, content);
    }
    z.finish()
}

#[test]
fn a_folder_round_trips_through_an_archive() {
    let base = temp_dir("oecz");
    let prj = with_document();
    let dir = base.join("plant");
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    // Files that belong to the folder and files that never go into an archive.
    std::fs::create_dir_all(dir.join("library")).unwrap();
    std::fs::write(dir.join("library/macro.json"), b"{}").unwrap();
    std::fs::write(dir.join("models/part.stl"), b"solid").unwrap();
    for name in [".lock", "pages/p.json.tmp", "models/x.db-journal", ".cache/c", "output/o.pdf", "history/h.json"] {
        std::fs::create_dir_all(dir.join(name).parent().unwrap()).unwrap();
        std::fs::write(dir.join(name), "x").unwrap();
    }
    let opts = ArchiveOptions { comment: "Handover".into(), date: "2026-12-01".into(), pdf: Some(|_, _| "%PDF-1.4 test".into()), ..Default::default() };
    let bytes = folder.archive_with(&prj, &opts, Vec::new()).unwrap();
    let info = archive::manifest(&bytes).unwrap();
    assert_eq!((info.version, info.name.as_str(), info.pages), (archive::ARCHIVE_VERSION, prj.info.name.as_str(), prj.pages.len()));
    for gone in [".lock", ".tmp", "journal", ".cache", "output/"] {
        assert!(!info.files.iter().any(|f| f.contains(gone)), "{gone}");
    }
    for kept in ["project.json", "library/macro.json", "models/part.stl", ".gitignore", "project.pdf", "history/h.json"] {
        assert!(info.files.iter().any(|f| f == kept), "{kept}");
    }
    assert!(info.files.iter().any(|f| f.starts_with("documents/")) && !info.files.iter().any(|f| f.starts_with("files/")));
    let names: Vec<String> = zip::read_zip(&bytes).unwrap().into_iter().map(|(n, _)| n).collect();
    assert!(!names.iter().any(|n| n.contains(".lock") || n.contains(".tmp")));

    let copy = base.join("copy");
    let (unpacked, conv) = ProjectFolder::unpack(&bytes, &copy).unwrap();
    assert!(!conv.converted());
    assert_eq!(unpacked.manifest, folder.manifest);
    assert!(unpacked.load().unwrap().project == prj);
    assert_eq!(std::fs::read(copy.join("library/macro.json")).unwrap(), b"{}");
    assert_eq!(std::fs::read(copy.join("history/h.json")).unwrap(), b"x");
    assert!(!copy.join(".lock").exists() && !copy.join("output").exists() && !copy.join("manifest.json").exists() && !copy.join("project.pdf").exists());
    // The archive is read as a project too.
    let (back, m, _) = archive::restore(&bytes).unwrap();
    assert!(back == prj && m.version == archive::ARCHIVE_VERSION);
    // An import of the archive keeps the id.
    let file = base.join("plant.oecz");
    std::fs::write(&file, &bytes).unwrap();
    let (imported, _, backup) = ProjectFolder::import(&file, &base.join("imported")).unwrap();
    assert!(backup.is_none() && imported.manifest == folder.manifest);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn unpacking_needs_an_empty_folder_and_safe_names() {
    let base = temp_dir("oecz-refuse");
    let prj = with_document();
    let folder = ProjectFolder::create(&base.join("plant"), &prj).unwrap();
    let bytes = folder.archive_with(&prj, &ArchiveOptions::default(), Vec::new()).unwrap();
    let busy = base.join("busy");
    std::fs::create_dir_all(&busy).unwrap();
    std::fs::write(busy.join("mine.txt"), "keep").unwrap();
    assert!(ProjectFolder::unpack(&bytes, &busy).unwrap_err().contains("not empty"));
    // What a Save as left that the program did not live to finish.
    std::fs::write(busy.join(format!("plant.oecproj{SAVING}")), b"{}").unwrap();
    assert!(ProjectFolder::unpack(&bytes, &busy).unwrap_err().contains("did not finish"));
    assert_eq!(std::fs::read_to_string(busy.join("mine.txt")).unwrap(), "keep");
    for name in ["../evil.txt", "pages/../../evil.txt", "/evil.txt", "C:/evil.txt", "pages\\evil.json"] {
        let evil = zip_of(&[("Plant.oecproj", b"{}"), (name, b"x")]);
        let target = base.join("evil");
        assert!(ProjectFolder::unpack(&evil, &target).unwrap_err().contains("leaves the folder"), "{name}");
        assert!(!target.exists() && !base.join("evil.txt").exists());
    }
    assert!(ProjectFolder::unpack(&zip_of(&[("a.txt", b"x")]), &base.join("none")).is_err());
    let _ = std::fs::remove_dir_all(&base);
}

/// An archive for others can leave out who changed what and when; the project in it is the same.
#[test]
fn an_archive_without_history_holds_none_and_opens() {
    let base = temp_dir("oecz-no-history");
    let prj = with_document();
    let dir = base.join("plant");
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    let segments = ["history/a/2026-12-01-s.jsonl", "history/b/2026-12-02-s.jsonl"];
    for name in segments {
        std::fs::create_dir_all(dir.join(name).parent().unwrap()).unwrap();
        std::fs::write(dir.join(name), "{}\n").unwrap();
    }
    std::fs::write(dir.join("models/part.stl"), b"solid").unwrap();
    let files = |opts: &ArchiveOptions| archive::manifest(&folder.archive_with(&prj, opts, Vec::new()).unwrap()).unwrap().files;
    assert!(segments.iter().all(|s| files(&ArchiveOptions::default()).iter().any(|f| f == s)), "all of it by default");
    let opts = ArchiveOptions { no_history: true, ..Default::default() };
    assert!(folder.beside_project(&opts).unwrap().files.iter().all(|(rel, _)| !rel.starts_with("history/")), "not even read");
    assert!(!files(&opts).iter().any(|f| f.starts_with("history/")) && files(&opts).iter().any(|f| f == "models/part.stl"));
    let copy = base.join("copy");
    let (unpacked, _) = ProjectFolder::unpack(&folder.archive_with(&prj, &opts, Vec::new()).unwrap(), &copy).unwrap();
    assert!(unpacked.load().unwrap().project == prj && !copy.join("history").join("a").exists());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn unpacking_skips_directory_entries_and_refuses_a_newer_archive() {
    let base = temp_dir("oecz-dirs");
    let prj = with_document();
    let folder = ProjectFolder::create(&base.join("plant"), &prj).unwrap();
    let bytes = folder.archive_with(&prj, &ArchiveOptions::default(), Vec::new()).unwrap();
    let entries = crate::zip::read_zip(&bytes).unwrap();
    let mut all: Vec<(&str, &[u8])> = vec![("pages/", b""), ("models/", b"")];
    all.extend(entries.iter().map(|(n, b)| (n.as_str(), b.as_slice())));
    let (opened, _) = ProjectFolder::unpack(&zip_of(&all), &base.join("copy")).unwrap();
    assert_eq!(opened.manifest, folder.manifest);
    let newer = zip_of(&[("manifest.json", br#"{"version":99}"#), ("Plant.oecproj", b"{}")]);
    let target = base.join("newer");
    assert!(ProjectFolder::unpack(&newer, &target).unwrap_err().contains("newer version"));
    assert!(!target.exists());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn older_archives_are_still_read() {
    let prj = demo_project();
    let bytes = archive::archive_with(&prj, &ArchiveOptions::default(), Vec::new()).unwrap();
    assert_eq!(archive::manifest(&bytes).unwrap().version, 2);
    assert!(archive::restore(&bytes).unwrap().0 == prj);
    let v1 = zip_of(&[("project.oec", prj.to_json().as_bytes())]);
    assert!(archive::read_project(&v1).unwrap().0 == prj);
}

/// The demo with two title blocks (not in the order of their names) and a plot frame.
fn with_items() -> Project {
    let mut prj = demo_project();
    for name in ["TB2", "TB1"] {
        prj.forms.title_blocks.push(crate::model::forms::Form { name: name.into(), ..Default::default() });
    }
    prj.forms.frames.push(serde_json::from_str(r#"{"name": "F1"}"#).unwrap());
    prj.sync_device_ids();
    prj
}

fn library_files(dir: &Path) -> Vec<String> {
    walk(&fsys::Native, &dir.join("library")).iter().map(|p| rel_path(dir, p)).collect()
}

fn disk(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    // The daily backup and the lock of the writers are no files of the project; Windows lets nobody read a lock that is held.
    let files = walk(&fsys::Native, dir);
    files.iter().map(|p| (rel_path(dir, p), p)).filter(|(rel, _)| rel != integrity::BACKUP && rel != fold::TURN).map(|(rel, p)| (rel, std::fs::read(p).unwrap())).collect()
}

/// Makes the folder look as an older version wrote it: the items in the data files.
fn without_library(dir: &Path, prj: &Project) {
    let _ = std::fs::remove_dir_all(dir.join("library"));
    for (name, content) in storage::split(prj).unwrap().into_iter().filter(|(n, _)| n.starts_with("data/")) {
        std::fs::create_dir_all(dir.join(&name).parent().unwrap()).unwrap();
        std::fs::write(dir.join(name), content).unwrap();
    }
}

#[test]
fn library_items_are_files_with_stable_bytes() {
    let dir = temp_dir("library").join("plant");
    let prj = with_items();
    assert!(!prj.parts.is_empty());
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    let files = library_files(&dir);
    for kind in ["part", "title_block", "plot_frame"] {
        assert!(files.iter().any(|f| f.starts_with(&format!("library/general/{kind}/"))), "{kind}");
    }
    assert!(files.iter().any(|f| f == "library/general/title_block.order.json"));
    // The items are out of the data files.
    assert!(!dir.join("data/parts").exists());
    let forms = std::fs::read_to_string(dir.join("data/forms.json")).unwrap();
    assert!(!forms.contains("title_blocks") && !forms.contains("TB1"));
    // The envelope: the order of the canonical writer, one value per line.
    let part = files.iter().find(|f| f.starts_with("library/general/part/")).unwrap();
    let text = std::fs::read_to_string(dir.join(part)).unwrap();
    let keys: Vec<&str> = text.lines().filter(|l| l.starts_with("  \"")).map(|l| l.trim().split('"').nth(1).unwrap()).collect();
    assert_eq!(keys, ["id", "name", "format", "kind", "standard", "key", "item"]);
    assert!(text.lines().count() > 10 && text.ends_with("}\n"));
    // Reload equal (also the order of the title blocks); a repeated save changes nothing.
    let before = disk(&dir);
    let loaded = folder.load().unwrap();
    assert!(loaded.project == prj);
    assert_eq!(loaded.project.forms.title_blocks.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["TB2", "TB1"]);
    assert_eq!(folder.save(&prj).unwrap().changed, 0);
    assert_eq!(disk(&dir), before);
    // Only the item that changed is rewritten.
    let mut edited = prj.clone();
    edited.parts[0].description.push_str(" (edited)");
    assert_eq!(folder.save(&edited).unwrap().changed, 1);
    assert!(folder.load().unwrap().project == edited);
    // A removed item loses its file.
    let removed = edited.parts.remove(0);
    edited.forms.frames.clear();
    folder.save(&edited).unwrap();
    assert!(folder.load().unwrap().project == edited);
    assert!(!library_files(&dir).iter().any(|f| f.contains("plot_frame") || f.ends_with(&format!("{}.json", storage::file_stem(&removed.number)))));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_folder_without_a_library_opens_and_migrates_on_save() {
    let dir = temp_dir("library-old").join("plant");
    let prj = with_items();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    without_library(&dir, &prj);
    assert!(dir.join("data/parts").is_dir() && !dir.join("library").exists());
    let reopened = ProjectFolder::open(&dir.join(format!("{}.oecproj", file_stem(&prj.info.name)))).unwrap();
    assert!(reopened.load().unwrap().project == prj);
    let saved = reopened.save(&prj).unwrap();
    assert!(saved.changed > 0 && saved.foreign == 0);
    assert!(walk(&fsys::Native, &dir.join("data/parts")).is_empty() && library_files(&dir).len() > 3);
    assert!(folder.load().unwrap().project == prj);
    assert_eq!(folder.save(&prj).unwrap().changed, 0);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_leftover_temporary_file_is_ignored_and_a_stray_file_kept() {
    let dir = temp_dir("library-tmp").join("plant");
    let prj = with_items();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    let part = library_files(&dir).into_iter().find(|f| f.starts_with("library/general/part/")).unwrap();
    std::fs::write(dir.join(format!("{part}.tmp")), "{ half").unwrap();
    std::fs::create_dir_all(dir.join("library/other/part")).unwrap();
    std::fs::write(dir.join("library/other/part/x.json"), "{}").unwrap();
    std::fs::write(dir.join("library/macro.json"), "{}").unwrap();
    assert!(folder.load().unwrap().project == prj);
    let mut edited = prj.clone();
    edited.parts.clear();
    assert_eq!(folder.save(&edited).unwrap().foreign, 0);
    assert!(folder.load().unwrap().project == edited);
    assert!(dir.join("library/other/part/x.json").is_file() && dir.join("library/macro.json").is_file());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn an_item_file_changed_by_another_program_survives_a_save() {
    let dir = temp_dir("library-foreign").join("plant");
    let prj = with_items();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    let mut mine = folder.load().unwrap().project;
    let part = library_files(&dir).into_iter().find(|f| f.starts_with("library/general/part/")).unwrap();
    let theirs = std::fs::read_to_string(dir.join(&part)).unwrap().replacen("\"name\": \"", "\"name\": \"theirs ", 1);
    std::fs::write(dir.join(&part), &theirs).unwrap();
    // The project changes the same item; another item is dropped.
    mine.parts[0].description.push_str(" (mine)");
    mine.forms.frames.clear();
    let saved = folder.save(&mine).unwrap();
    assert_eq!(saved.foreign, 1);
    assert_eq!(std::fs::read_to_string(dir.join(&part)).unwrap(), theirs);
    assert!(!library_files(&dir).iter().any(|f| f.contains("plot_frame")));
    // A new item file of another program is counted and kept as well.
    let added = format!("{}/zzz.json", part.rsplit_once('/').unwrap().0);
    std::fs::write(dir.join(&added), "{}").unwrap();
    assert_eq!(folder.save(&mine).unwrap().foreign, 2);
    assert!(dir.join(&added).is_file());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn commits_write_library_files_and_move_old_items() {
    let dir = temp_dir("library-commit").join("plant");
    let prj = with_items();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    let mut edited = folder.load().unwrap().project;
    edited.parts[0].description.push_str(" (edited)");
    edited.forms.title_blocks.remove(0);
    edited.forms.title_blocks[0].name = "TB3".into();
    let saved = folder.commit(&crate::store::Changeset::between(Some(&prj), &edited).unwrap()).unwrap();
    assert_eq!(saved.foreign, 0);
    assert!(!dir.join("data/parts").exists());
    assert!(folder.load().unwrap().project == edited);
    assert_eq!(library_files(&dir).iter().filter(|f| f.starts_with("library/general/title_block/")).count(), 1);
    // A folder written before: the commit of one part moves it, the others stay readable.
    let old = temp_dir("library-commit-old").join("plant");
    let again = ProjectFolder::create(&old, &prj).unwrap();
    without_library(&old, &prj);
    let mut changed = again.load().unwrap().project;
    changed.parts[0].description.push_str(" (edited)");
    again.commit(&crate::store::Changeset::between(Some(&prj), &changed).unwrap()).unwrap();
    assert!(again.load().unwrap().project == changed);
    let last = changed.clone();
    changed.parts.remove(0);
    again.commit(&crate::store::Changeset::between(Some(&last), &changed).unwrap()).unwrap();
    assert!(again.load().unwrap().project == changed);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    let _ = std::fs::remove_dir_all(old.parent().unwrap());
}

#[test]
fn a_commit_of_forms_keeps_their_other_fields_and_macros_are_files() {
    let dir = temp_dir("library-forms-fields").join("plant");
    let mut prj = with_items();
    prj.forms.default_title_block = "TB1".into();
    prj.layout.macros.push(crate::panel::PanelMacro { name: "Row".into(), ..Default::default() });
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    assert!(library_files(&dir).iter().any(|f| f.starts_with("library/general/macro/")));
    let mut edited = folder.load().unwrap().project;
    assert!(edited == prj);
    edited.forms.title_blocks[0].name = "TB3".into();
    folder.commit(&crate::store::Changeset::between(Some(&prj), &edited).unwrap()).unwrap();
    assert!(dir.join("data/forms.json").exists());
    assert!(folder.load().unwrap().project == edited);
    let last = edited.clone();
    edited.layout.macros.clear();
    folder.commit(&crate::store::Changeset::between(Some(&last), &edited).unwrap()).unwrap();
    assert!(!library_files(&dir).iter().any(|f| f.starts_with("library/general/macro/")));
    assert!(folder.load().unwrap().project == edited);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn library_items_round_trip_through_an_archive() {
    let base = temp_dir("library-oecz");
    let prj = with_items();
    let dir = base.join("plant");
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    let mut edited = prj.clone();
    edited.parts[0].description.push_str(" (unsaved)");
    // The archive holds the items of the project it is made of, not those on disk.
    let bytes = folder.archive_with(&edited, &ArchiveOptions::default(), Vec::new()).unwrap();
    let names: Vec<String> = zip::read_zip(&bytes).unwrap().into_iter().map(|(n, _)| n).collect();
    assert!(names.iter().any(|n| n.starts_with("library/general/part/")) && !names.iter().any(|n| n.starts_with("data/parts/")));
    let copy = base.join("copy");
    let (unpacked, _) = ProjectFolder::unpack(&bytes, &copy).unwrap();
    assert!(unpacked.load().unwrap().project == edited);
    assert_eq!(library_files(&copy).len(), names.iter().filter(|n| n.starts_with("library/")).count());
    assert!(archive::restore(&bytes).unwrap().0 == edited);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_failed_library_write_leaves_the_items_in_the_data_files() {
    let dir = temp_dir("library-order").join("plant");
    let prj = with_items();
    ProjectFolder::create(&dir, &prj).unwrap();
    without_library(&dir, &prj);
    let before = disk(&dir);
    // A file where the folder goes: every library write fails.
    std::fs::write(dir.join("library"), b"x").unwrap();
    let folder = ProjectFolder::open(&dir.join(format!("{}.oecproj", file_stem(&prj.info.name)))).unwrap();
    assert!(folder.save(&prj).is_err());
    let after = disk(&dir);
    for name in before.keys().filter(|n| n.starts_with("data/")) {
        assert_eq!(after.get(name), before.get(name), "{name}");
    }
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_folder_with_library_files_needs_the_newer_layout() {
    let dir = temp_dir("library-layout").join("plant");
    let prj = with_items();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    assert_eq!(folder.manifest.layout, FOLDER_LAYOUT);
    const { assert!(FOLDER_LAYOUT > storage::LAYOUT, "the library files need a version the split and archive formats do not have") };
    let path = dir.join(format!("{}.oecproj", file_stem(&prj.info.name)));
    // A folder written before the library files is still read and gets the new version with them.
    without_library(&dir, &prj);
    std::fs::write(&path, r#"{"layout": 1}"#).unwrap();
    let old = ProjectFolder::open(&path).unwrap();
    old.save(&prj).unwrap();
    assert_eq!(ProjectFolder::open(&path).unwrap().manifest.layout, FOLDER_LAYOUT);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A folder of layout 31, before the workflow bundles: it opens as it is, and the save that brings the first bundle
/// raises the layout and writes its file.
#[test]
fn a_folder_of_layout_31_opens_and_is_raised_by_the_next_save() {
    let dir = temp_dir("layout-31").join("plant");
    let prj = with_items();
    ProjectFolder::create(&dir, &prj).unwrap();
    let path = dir.join(format!("{}.oecproj", file_stem(&prj.info.name)));
    let mut manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    manifest["layout"] = 31.into();
    std::fs::write(&path, manifest.to_string()).unwrap();
    let old = ProjectFolder::open(&path).unwrap();
    let mut read = old.load().unwrap().project;
    assert!(old.manifest.layout == 31 && read == prj);
    read.scheme_bundles.bundles.push(crate::model::workflow_bundle::WorkflowBundle { name: "Supplier".into(), ..Default::default() });
    read.sync_library_ids(&prj);
    old.save(&read).unwrap();
    let new = ProjectFolder::open(&path).unwrap();
    assert_eq!(new.manifest.layout, 32);
    assert!(new.load().unwrap().project == read && library_files(&dir).iter().any(|f| f.starts_with("library/general/workflow_bundle/")));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn removing_the_only_arrangement_removes_its_library_file() {
    let dir = temp_dir("library-arrangement").join("plant");
    let mut prj = demo_project();
    prj.property_db = Default::default();
    prj.property_db.schemes.push(crate::model::props::Scheme { name: "Only".into(), pin_labels: Some(Default::default()), ..Default::default() });
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    assert!(library_files(&dir).iter().any(|f| f.starts_with("library/general/property_scheme/")));
    let mut edited = folder.load().unwrap().project;
    edited.property_db.schemes.clear();
    folder.commit(&crate::store::Changeset::between(Some(&prj), &edited).unwrap()).unwrap();
    assert!(!library_files(&dir).iter().any(|f| f.starts_with("library/general/property_scheme/")), "{:?}", library_files(&dir));
    assert!(folder.load().unwrap().project == edited);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_new_project_writes_no_database() {
    let dir = temp_dir("no-database").join("plant");
    let prj = demo_project();
    let manifest = dir.join("Plant.oecproj");
    let mut store = ProjectFolderStore::create(&manifest, &prj).unwrap();
    store.load().unwrap();
    let mut edited = prj.clone();
    edited.pages[0].name.push_str(" (edited)");
    store.commit(&Changeset::between(Some(&prj), &edited).unwrap()).unwrap();
    store.save(&edited).unwrap();
    let all: Vec<String> = walk(&fsys::Native, &dir).iter().map(|p| rel_path(&dir, p)).collect();
    assert!(all.iter().all(|f| !f.contains("oecdb") && !f.ends_with(".split.bak")), "{all:?}");
    assert!(all.contains(&"project.json".to_string()) && all.iter().any(|f| f.starts_with("pages/")) && all.iter().any(|f| f.starts_with("data/")));
    let ignore = std::fs::read_to_string(dir.join(".gitignore")).unwrap();
    let ignored: Vec<&str> = ignore.lines().filter(|l| !l.starts_with('#')).collect();
    for entry in ["/journal/", "/branches/", "/.cache/", "/.session/", "/.save/", ".lock", "/output/", "/backup.oecz", "*.tmp"] {
        assert!(ignored.contains(&entry), "{entry} is ignored");
    }
    assert!(ignored.iter().all(|l| !l.contains("history")), "history/ is committed");
    let attributes = std::fs::read_to_string(dir.join(".gitattributes")).unwrap();
    assert!(attributes.lines().any(|l| l == "history/** -text") && attributes.lines().any(|l| l == "*.jsonl -text"));
    assert!(!attributes.contains("oecdb") && !ignore.contains("oecdb"));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_store_on_a_memory_file_system_writes_nothing_to_disk() {
    let memory = fsys::MemoryFs::shared();
    let mem: Fs = memory.clone();
    let dir = std::env::temp_dir().join(format!("openecraft-layout-{}-memory-only", std::process::id())).join("plant");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    let manifest = dir.join("Plant.oecproj");
    let prj = demo_project();
    let mut store = ProjectFolderStore::create_in(&mem, &manifest, &prj).unwrap();
    store.load().unwrap();
    let mut edited = prj.clone();
    edited.pages[0].name.push_str(" (edited)");
    store.commit(&Changeset::between(Some(&prj), &edited).unwrap()).unwrap();
    let files = memory.files();
    assert!(files.contains(&manifest) && files.contains(&dir.join("project.json")), "{files:?}");
    assert!(ProjectFolderStore::open_in(&mem, &manifest).unwrap().load().unwrap().project == edited);
    assert!(!manifest.exists() && !dir.exists() && !dir.parent().unwrap().exists());
}

#[test]
fn folders_of_two_file_systems_at_one_path_keep_apart() {
    let (a, b): (Fs, Fs) = (fsys::MemoryFs::shared(), fsys::MemoryFs::shared());
    let manifest = PathBuf::from("/mem/twins/plant/Plant.oecproj");
    let prj = demo_project();
    let mut first = ProjectFolderStore::create_in(&a, &manifest, &prj).unwrap();
    let mut second = ProjectFolderStore::create_in(&b, &manifest, &prj).unwrap();
    let hashes = manifest.parent().unwrap().join(integrity::HASHES);
    assert!(a.is_file(&hashes) && b.is_file(&hashes), "each folder gets its own record");
    let mut theirs = prj.clone();
    theirs.pages[0].name.push_str(" (second)");
    second.commit(&Changeset::between(Some(&prj), &theirs).unwrap()).unwrap();
    // What the second folder read and wrote is no reason to keep a file of the first.
    let mut ours = prj.clone();
    ours.pages[0].name.push_str(" (first)");
    first.commit(&Changeset::between(Some(&prj), &ours).unwrap()).unwrap();
    assert_eq!(first.saved().foreign, 0);
    assert!(first.load().unwrap().project == ours && second.load().unwrap().project == theirs);
}

#[test]
fn folders_of_two_file_systems_at_one_path_are_not_equal() {
    let (a, b): (Fs, Fs) = (fsys::MemoryFs::shared(), fsys::MemoryFs::shared());
    let manifest = PathBuf::from("/mem/equal/plant/Plant.oecproj");
    let folder = ProjectFolder::create_at_in(&a, &manifest, &demo_project()).unwrap();
    assert_eq!(ProjectFolder::open_in(&a, &manifest).unwrap(), folder);
    let elsewhere = ProjectFolder { fs: b, ..folder.clone() };
    assert_ne!(elsewhere, folder, "the same path on another file system is another folder");
}

#[test]
fn an_import_on_a_memory_file_system_keeps_its_backup_there() {
    let memory = fsys::MemoryFs::shared();
    let mem: Fs = memory.clone();
    let oec = PathBuf::from("/mem/import/old.oec");
    mem.create_dir_all(oec.parent().unwrap()).unwrap();
    mem.write(&oec, old_json(2).as_bytes()).unwrap();
    let (folder, conv, backup) = ProjectFolder::import_in(&mem, &oec, Path::new("/mem/import/plant")).unwrap();
    assert!(conv.converted());
    let backup = backup.unwrap();
    assert!(backup.ends_with("old.oec.format2.bak") && mem.read(&backup).unwrap() == old_json(2).as_bytes());
    assert!(memory.files().contains(&backup) && !backup.exists());
    assert_eq!(folder.load().unwrap().project.pages.len(), demo_project().pages.len());
}

/// Seconds of noon on a day of December 2026.
fn december(day: u64) -> u64 {
    // 2026-12-01T12:00:00Z
    1_796_126_400 + (day - 1) * 86_400
}

#[test]
fn a_damaged_or_half_merged_file_is_named_on_open() {
    let dir = temp_dir("damaged").join("plant");
    let prj = demo_project();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    assert!(dir.join(integrity::HASHES).is_file(), "the save records the hashes");
    let page = page_files(&dir)[0].clone();
    let rel = rel_path(&dir, &page);
    let good = std::fs::read_to_string(&page).unwrap();
    // A git merge that left both versions in the page.
    let theirs = good.replacen("\"name\": \"", "\"name\": \"theirs ", 1);
    assert_ne!(theirs, good);
    std::fs::write(&page, format!("<<<<<<< HEAD
{good}
=======
{theirs}
>>>>>>> theirs
")).unwrap();
    let e = folder.load().err().unwrap();
    assert!(e.contains(&rel) && e.contains("merge conflict"), "{e}");
    // A file cut short (a full disk, a copy that broke off).
    std::fs::write(&page, &good[..good.len() / 2]).unwrap();
    let e = folder.load().err().unwrap();
    assert!(e.contains(&rel) && e.contains("damaged"), "{e}");
    // A damaged manifest is named as well.
    let manifest = dir.join(format!("{}.oecproj", file_stem(&prj.info.name)));
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(&manifest, format!("<<<<<<< HEAD\n{text}=======\n{text}>>>>>>> theirs\n")).unwrap();
    assert!(ProjectFolder::open(&manifest).unwrap_err().contains("merge conflict"));
    std::fs::write(&manifest, &text).unwrap();
    // Repaired, it opens; the backup of the day is named with a damaged file.
    std::fs::write(&page, &good).unwrap();
    assert!(folder.load().unwrap().project == prj);
    assert!(folder.backup_at(december(3)).unwrap());
    std::fs::write(&page, "{").unwrap();
    let e = folder.load().err().unwrap();
    assert!(e.contains("2026-12-03") && e.contains(integrity::BACKUP), "{e}");
    // A half-merged manifest names the backup too.
    std::fs::write(&page, &good).unwrap();
    std::fs::write(&manifest, format!("<<<<<<< HEAD\n{text}=======\n{text}>>>>>>> theirs\n")).unwrap();
    let e = ProjectFolder::open(&manifest).unwrap_err();
    assert!(e.contains("merge conflict") && e.contains("2026-12-03") && e.contains(integrity::BACKUP), "{e}");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn files_changed_since_the_last_save_are_listed_on_open() {
    let dir = temp_dir("changed").join("plant");
    let prj = demo_project();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    assert!(folder.load().unwrap().changed.is_empty());
    // A merge brings a page of another branch with an id this project uses already.
    let pages = page_files(&dir);
    let id = |text: &str| text.split(',').next().unwrap().to_string();
    let (first, second) = (std::fs::read_to_string(&pages[0]).unwrap(), std::fs::read_to_string(&pages[1]).unwrap());
    assert!(id(&first).starts_with("{\n  \"id\": "), "{first}");
    std::fs::write(&pages[1], second.replacen(&id(&second), &id(&first), 1)).unwrap();
    let loaded = folder.load().unwrap();
    assert_eq!(loaded.changed, [rel_path(&dir, &pages[1])]);
    let found = crate::verify::verify_with(&loaded.project, &crate::analysis::Analysis::default());
    assert!(!found.passed(), "the project data check finds the id used twice");
    // Listed again on every open until this app writes the folder.
    assert_eq!(folder.load().unwrap().changed, loaded.changed);
    // Saved here, the files are this app's again.
    folder.save(&loaded.project).unwrap();
    assert!(folder.load().unwrap().changed.is_empty());
    // A folder without a record (a fresh clone) lists nothing.
    std::fs::remove_file(dir.join(integrity::HASHES)).unwrap();
    assert!(folder.load().unwrap().changed.is_empty());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// The manifest of the backup of a folder.
fn backup_of(dir: &Path) -> archive::Manifest {
    archive::manifest(&std::fs::read(dir.join(integrity::BACKUP)).unwrap()).unwrap()
}

#[test]
fn one_daily_backup_is_kept_and_old_ones_are_pruned() {
    let base = temp_dir("daily-backup");
    let dir = base.join("plant");
    let prj = with_document();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    assert!(folder.backup_at(december(1)).unwrap());
    let first = backup_of(&dir);
    assert_eq!((first.archived.as_str(), first.keep_until.as_str()), ("2026-12-01", ""));
    assert!(!first.files.iter().any(|f| f.contains("journal/") || f == integrity::BACKUP));
    // The backup is the project: it unpacks to the same project.
    let (copy, _) = ProjectFolder::unpack(&std::fs::read(dir.join(integrity::BACKUP)).unwrap(), &base.join("copy")).unwrap();
    assert!(copy.load().unwrap().project == prj);
    // Once a day: the same day again writes nothing, the next day replaces it.
    assert!(!folder.backup_at(december(1) + 3_600).unwrap());
    assert!(folder.backup_at(december(2)).unwrap());
    assert_eq!(backup_of(&dir).archived, "2026-12-02");
    assert_eq!(std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".oecz")).count(), 1);
    // A backup of another version: the state before the upgrade is taken and kept a week.
    let mut old = backup_of(&dir);
    old.generator = "OpenECraft 0.0.1".into();
    std::fs::write(dir.join(integrity::BACKUP), zip_of(&[("manifest.json", serde_json::to_string(&old).unwrap().as_bytes())])).unwrap();
    assert!(folder.backup_at(december(3)).unwrap());
    let held = backup_of(&dir);
    assert_eq!((held.archived.as_str(), held.keep_until.as_str(), held.generator), ("2026-12-03", "2026-12-10", integrity::generator()));
    for day in [4, 6, 9] {
        assert!(!folder.backup_at(december(day)).unwrap(), "day {day}");
        assert_eq!(backup_of(&dir).archived, "2026-12-03");
    }
    // After the week the daily backup takes its place again.
    assert!(folder.backup_at(december(10)).unwrap());
    assert_eq!((backup_of(&dir).archived.as_str(), backup_of(&dir).keep_until.as_str()), ("2026-12-10", ""));
    // A damaged file keeps the backup there is.
    std::fs::write(page_files(&dir)[0].clone(), "{").unwrap();
    assert!(folder.backup_at(december(11)).is_err());
    assert_eq!(backup_of(&dir).archived, "2026-12-10");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_save_takes_the_backup_of_the_day_first() {
    let dir = temp_dir("backup-save").join("plant");
    let prj = demo_project();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    assert!(!dir.join(integrity::BACKUP).exists(), "a new folder has nothing to back up");
    let mut edited = prj.clone();
    edited.pages[0].name.push_str(" (edited)");
    folder.save(&edited).unwrap();
    // The backup holds the project as it was before the first save of the day.
    let (copy, _) = ProjectFolder::unpack(&std::fs::read(dir.join(integrity::BACKUP)).unwrap(), &dir.with_file_name("copy")).unwrap();
    assert!(copy.load().unwrap().project == prj);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_save_after_a_failed_open_keeps_the_half_merged_file() {
    let dir = temp_dir("failed-open").join("plant");
    let prj = demo_project();
    ProjectFolder::create(&dir, &prj).unwrap();
    let manifest = dir.join(format!("{}.oecproj", file_stem(&prj.info.name)));
    let page = page_files(&dir)[0].clone();
    let good = std::fs::read_to_string(&page).unwrap();
    let merged = format!("<<<<<<< HEAD\n{good}\n=======\n{good}\n>>>>>>> theirs\n");
    std::fs::write(&page, &merged).unwrap();
    std::fs::write(dir.join(INDEX_FILE), "{").unwrap();
    // Another process (the editor restoring its last project at start) fails to open the
    // folder, so it never read it; then the user saves the project it has in memory.
    SEEN.lock().unwrap().remove(&(0, manifest.clone()));
    let folder = ProjectFolder::open(&manifest).unwrap();
    assert!(folder.load().is_err());
    SEEN.lock().unwrap().remove(&(0, manifest.clone()));
    let mut edited = prj.clone();
    edited.info.name.push_str(" (edited)");
    let saved = ProjectFolderStore::save_to(&manifest, &edited, None).unwrap();
    assert!(saved.foreign >= 2, "{saved:?}");
    assert_eq!(std::fs::read_to_string(&page).unwrap(), merged);
    assert_eq!(std::fs::read_to_string(dir.join(INDEX_FILE)).unwrap(), "{");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_project_is_kept_in_the_computers_record_by_the_id_of_its_folder() {
    let dir = temp_dir("project-key");
    ProjectFolder::create(&dir.join("a"), &demo_project()).unwrap();
    let manifest = std::fs::read_dir(dir.join("a")).unwrap().flatten().map(|e| e.path()).find(|p| is_manifest(p)).unwrap();
    let id = ProjectFolder::open(&manifest).unwrap().manifest.id;
    assert_eq!(project_key(&manifest), Some(id));
    // Split projects and folders not readable here share one key: a counter per client.
    assert_eq!(project_key(Path::new("clone/plant.oecp")).as_deref(), Some(SHARED_KEY));
    assert_eq!(project_key(Path::new("plant.oecproj")).as_deref(), Some(SHARED_KEY));
    assert_eq!(project_key(Path::new("plant.oec")), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_the_gitignore_lists_is_volatile_and_history_is_not() {
    for line in IGNORE.lines().filter(|l| !l.starts_with('#')) {
        let sample = match line {
            "*.tmp" => "pages/p.json.tmp".to_string(),
            _ => line.trim_start_matches('/').to_string() + if line.ends_with('/') { "x" } else { "" },
        };
        assert!(volatile(&sample), "{line}");
    }
    assert!(!volatile("history/x") && in_folder("history/x"));
    assert!(!volatile("models/output/x.step") && !volatile("models/backup.oecz"));
}

#[test]
fn a_commit_writes_the_file_format_in_the_manifest_and_the_backup_too() {
    let dir = temp_dir("format-commit").join("plant");
    // Without the points placed for wire numbers, which need the newest format.
    let mut prj = demo_project();
    prj.pages.iter_mut().for_each(|pg| pg.conn_defs.clear());
    // And without part references, which need the newest format too (roadmap 2.22).
    prj.devices.values_mut().for_each(|d| d.parts.clear());
    prj.format = prj.file_format();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    let format = || ProjectFolder::open(&folder.manifest_path).unwrap().manifest.format;
    assert_eq!(format(), crate::model::FORMAT);
    let mut standards = prj.clone();
    standards.standards.libraries.entry("iec".into()).or_default().plot_frame.push(crate::frame::PlotFrame { name: "Client".into(), ..Default::default() });
    standards.standards.order = vec!["iec".into()];
    let saved = folder.commit(&crate::store::Changeset::between(Some(&prj), &standards).unwrap()).unwrap();
    assert_eq!(saved.foreign, 0);
    assert_eq!(format(), crate::model::FORMAT);
    // The backup of the folder names the format of its files, not the one it was opened with.
    let backup = folder.backup_archive("2026-12-01", String::new(), crate::zip::MAX_UNPACKED).unwrap();
    assert_eq!(archive::manifest(&backup).unwrap().format, crate::model::FORMAT);
    folder.commit(&crate::store::Changeset::between(Some(&standards), &prj).unwrap()).unwrap();
    assert_eq!(format(), crate::model::FORMAT);
    // A manifest left damaged (a merge with conflict markers) is kept and counted, the commit goes through.
    let damaged = "<<<<<<< ours\n{}\n=======\n{}\n>>>>>>> theirs\n";
    std::fs::write(&folder.manifest_path, damaged).unwrap();
    let saved = folder.commit(&crate::store::Changeset::between(Some(&prj), &standards).unwrap()).unwrap();
    assert_eq!(saved.foreign, 1);
    assert_eq!(std::fs::read_to_string(&folder.manifest_path).unwrap(), damaged);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_folder_too_large_to_read_back_gets_no_backup() {
    let dir = temp_dir("backup-large").join("plant");
    let folder = ProjectFolder::create(&dir, &demo_project()).unwrap();
    let e = folder.backup_archive("2026-12-01", String::new(), 1_000).unwrap_err();
    assert!(e.contains("too large"), "{e}");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn the_open_cache_is_in_no_backup_or_archive() {
    let memory = fsys::MemoryFs::shared();
    let fs: Fs = memory.clone();
    let manifest = PathBuf::from("/mem/cache-backup/plant/Plant.oecproj");
    let dir = manifest.parent().unwrap().to_path_buf();
    let prj = with_document();
    let mut folder = ProjectFolder::create_at_in(&fs, &manifest, &prj).unwrap();
    let ctx = Context::new(b"secret", "build");
    folder.cache = CacheFor::Given(ctx.clone());
    assert_eq!(folder.open_project(true).unwrap().1, Opened::Written);
    assert!(fs.is_file(&dir.join(ctx.file())));
    let _ = fs.remove_file(&dir.join(integrity::BACKUP));
    let backup = folder.backup_archive("2026-12-01", String::new(), zip::MAX_UNPACKED).unwrap();
    let archive = folder.archive_with(&prj, &ArchiveOptions::default(), Vec::new()).unwrap();
    for bytes in [backup, archive] {
        let names: Vec<String> = zip::read_zip(&bytes).unwrap().into_iter().map(|(n, _)| n).collect();
        assert!(names.iter().any(|n| n.starts_with("pages/")) && !names.iter().any(|n| n.contains(".cache")), "{names:?}");
    }
}

#[test]
fn the_backup_holds_only_the_files_of_the_project() {
    let base = temp_dir("backup-files");
    let dir = base.join("plant");
    let prj = with_document();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    // Files beside the project: a stale export, the gitdir pointer of a worktree, JSON
    // with comments, a copy of the manifest, a note.
    for (name, content) in [("project.oec", "{}"), (".git", "gitdir: ../.git/worktrees/plant"), ("tsconfig.json", "{ // comment\n}"), ("Copy.oecproj", "{}"), ("notes.txt", "x")] {
        std::fs::write(dir.join(name), content).unwrap();
    }
    std::fs::create_dir_all(dir.join("history")).unwrap();
    std::fs::write(dir.join("history/1.json"), "{}").unwrap();
    assert!(folder.backup_at(december(1)).unwrap());
    let info = backup_of(&dir);
    for gone in ["project.oec", ".git", "tsconfig.json", "Copy.oecproj", "notes.txt", "journal/"] {
        assert!(!info.files.iter().any(|f| f == gone || (gone.ends_with('/') && f.starts_with(gone))), "{gone}: {:?}", info.files);
    }
    for kept in ["project.json", ".gitignore", ".gitattributes", "history/1.json"] {
        assert!(info.files.iter().any(|f| f == kept), "{kept}");
    }
    // The backup opens as the project of the folder.
    let (copy, _, _) = ProjectFolder::import(&dir.join(integrity::BACKUP), &base.join("copy")).unwrap();
    assert!(copy.load().unwrap().project == prj);
    assert!(archive::restore(&std::fs::read(dir.join(integrity::BACKUP)).unwrap()).unwrap().0 == prj);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_failed_record_does_not_fail_the_commit_nor_the_next_one() {
    let dir = temp_dir("record-fails").join("plant");
    let prj = demo_project();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    let loaded = folder.load().unwrap().project;
    // `journal` is a file: the record cannot be written.
    std::fs::remove_dir_all(dir.join("journal")).unwrap();
    std::fs::write(dir.join("journal"), "x").unwrap();
    let mut edited = loaded.clone();
    edited.pages[0].name.push_str(" (1)");
    assert_eq!(folder.commit(&Changeset::between(Some(&loaded), &edited).unwrap()).unwrap().foreign, 0);
    let last = edited.clone();
    edited.pages[0].name.push_str(" (2)");
    assert_eq!(folder.commit(&Changeset::between(Some(&last), &edited).unwrap()).unwrap().foreign, 0, "the page written before is this app's");
    assert!(folder.load().unwrap().project == edited);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn an_older_gitignore_gets_the_lines_of_the_backup_and_the_record() {
    let dir = temp_dir("old-ignore").join("plant");
    let prj = demo_project();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    let loaded = folder.load().unwrap().project;
    std::fs::write(dir.join(".gitignore"), ".lock\n*.tmp\n*.oecdb-wal\n*.oecdb-shm").unwrap();
    BACKED.lock().unwrap().remove(&folder.key());
    let mut edited = loaded.clone();
    edited.pages[0].name.push_str(" (edited)");
    folder.commit(&Changeset::between(Some(&loaded), &edited).unwrap()).unwrap();
    let ignore = std::fs::read_to_string(dir.join(".gitignore")).unwrap();
    assert_eq!(ignore, ".lock\n*.tmp\n*.oecdb-wal\n*.oecdb-shm\n/journal/\n/branches/\n/backup.oecz\n");
    // Lines without the leading slash count as well; nothing is added twice.
    std::fs::write(dir.join(".gitignore"), "journal/\nbranches/\nbackup.oecz\n").unwrap();
    folder.save(&edited).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join(".gitignore")).unwrap(), "journal/\nbranches/\nbackup.oecz\n");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn an_unchanged_record_is_not_written_again() {
    let dir = temp_dir("record-same").join("plant");
    let folder = ProjectFolder::create(&dir, &demo_project()).unwrap();
    let mut seen = folder.step();
    let path = dir.join(integrity::HASHES);
    std::fs::write(&path, "kept").unwrap();
    assert!(folder.record_change(&seen).is_none());
    folder.save(&folder.load().unwrap().project).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "kept");
    seen.insert("pages/x.json".into(), Stamp { hash: "h".into(), ..Stamp::default() }, b"x");
    assert!(folder.record_change(&seen).unwrap().1.contains("pages/x.json"));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_damaged_file_is_named_in_a_folder_without_a_record() {
    let dir = temp_dir("damaged-unrecorded").join("plant");
    let folder = ProjectFolder::create(&dir, &demo_project()).unwrap();
    std::fs::remove_file(dir.join(integrity::HASHES)).unwrap();
    let page = page_files(&dir)[0].clone();
    let good = std::fs::read_to_string(&page).unwrap();
    std::fs::write(&page, &good[..good.len() / 2]).unwrap();
    let e = folder.load().err().unwrap();
    assert!(e.contains(&rel_path(&dir, &page)) && e.contains("damaged"), "{e}");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn the_first_backup_of_a_folder_without_a_record_is_held() {
    let dir = temp_dir("backup-unrecorded").join("plant");
    let folder = ProjectFolder::create(&dir, &demo_project()).unwrap();
    // Written last by a version without the record and the backup.
    std::fs::remove_file(dir.join(integrity::HASHES)).unwrap();
    assert!(folder.backup_at(december(1)).unwrap());
    assert_eq!(backup_of(&dir).keep_until, "2026-12-08");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_half_merged_manifest_is_not_written_over() {
    let dir = temp_dir("manifest-merged").join("plant");
    let prj = demo_project();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    let loaded = folder.load().unwrap().project;
    let manifest = dir.join(format!("{}.oecproj", file_stem(&prj.info.name)));
    let text = std::fs::read_to_string(&manifest).unwrap();
    let merged = format!("<<<<<<< HEAD\n{text}=======\n{text}>>>>>>> theirs\n");
    std::fs::write(&manifest, &merged).unwrap();
    let mut edited = loaded.clone();
    edited.info.name.push_str(" (edited)");
    assert!(folder.save(&edited).unwrap().foreign >= 1);
    assert_eq!(std::fs::read_to_string(&manifest).unwrap(), merged);
    assert!(folder.stamp(FOLDER_LAYOUT + 1, &[]).is_err());
    assert_eq!(std::fs::read_to_string(&manifest).unwrap(), merged);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_failed_backup_is_tried_again_the_same_day() {
    let dir = temp_dir("backup-retry").join("plant");
    let folder = ProjectFolder::create(&dir, &demo_project()).unwrap();
    let page = page_files(&dir)[0].clone();
    let good = std::fs::read(&page).unwrap();
    std::fs::write(&page, "{").unwrap();
    assert!(folder.backup_at(december(1)).is_err());
    std::fs::write(&page, &good).unwrap();
    assert!(!folder.backup_at(december(1) + 60).unwrap(), "not at every commit");
    assert!(folder.backup_at(december(1) + BACKUP_RETRY).unwrap());
    assert!(!folder.backup_at(december(1) + 2 * BACKUP_RETRY).unwrap(), "taken for the day");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn the_lines_added_to_an_older_gitignore_are_those_of_the_backup_and_the_record() {
    let lines: Vec<&str> = IGNORE.lines().collect();
    assert!(OWN_FILES.iter().all(|own| lines.contains(own)), "{OWN_FILES:?}");
    assert!(OWN_FILES.contains(&format!("/{NON_PROJECT_FILE}").as_str()));
    let journal = integrity::HASHES.split('/').next().unwrap();
    assert!(NON_PROJECT_DIRS.contains(&journal) && OWN_FILES.contains(&format!("/{journal}/").as_str()));
    // The caches (`.cache/parts-index.json`) ignore themselves: a tracked `.gitignore` is not changed for them.
    assert!(NON_PROJECT_DIRS.contains(&CACHE) && lines.contains(&format!("/{CACHE}/").as_str()) && !OWN_FILES.contains(&format!("/{CACHE}/").as_str()));
}

/// The folder of the library files of the parts.
const PART_FILES: &str = "library/general/part/";

/// Writes the files of `prj` into its folder as layout 2 wrote them: the files of the project
/// on one line with every default written out, the library files as pretty JSON with the
/// keys of the item sorted, the manifest of 2. Returns the files of this layout.
fn to_layout_2(dir: &Path, manifest: &Path, prj: &Project) -> BTreeMap<String, Vec<u8>> {
    #[derive(Serialize, Deserialize)]
    struct Envelope {
        format: u32,
        id: String,
        kind: String,
        standard: String,
        key: String,
        name: String,
        item: serde_json::Value,
    }
    let canonical = disk(dir);
    let mut old = storage::layout_2_files(prj);
    library::extract(&mut old).unwrap();
    // The records of the grouped kinds were one file each before layout 5, the part files had
    // other names before layout 6, the rows of the tables by device were named by their tags
    // before layout 9.
    let older = |rel: &str| storage::group_kind(rel).is_some() || rel.starts_with(PART_FILES) || by_device(rel);
    for rel in canonical.keys().filter(|rel| older(rel)) {
        std::fs::remove_file(dir.join(rel)).unwrap();
    }
    for (name, content) in old.iter().filter(|(name, _)| !name.starts_with(EMBEDDED)) {
        let content = if !library::is_file(name) {
            let value: serde_json::Value = serde_json::from_slice(content).unwrap();
            serde_json::to_string(&value).unwrap()
        } else if name.ends_with(".order.json") {
            serde_json::to_string_pretty(&serde_json::from_slice::<Vec<String>>(content).unwrap()).unwrap()
        } else {
            serde_json::to_string_pretty(&serde_json::from_slice::<Envelope>(content).unwrap()).unwrap()
        };
        let rel = disk_name(name);
        assert!(canonical.contains_key(&rel) || older(&rel), "{rel}");
        std::fs::create_dir_all(dir.join(&rel).parent().unwrap()).unwrap();
        std::fs::write(dir.join(rel), content + "\n").unwrap();
    }
    // The page files of layout 2 hold the whole page.
    for rel in canonical.keys().filter(|rel| rel.ends_with(storage::graphics::EXT)) {
        std::fs::remove_file(dir.join(rel)).unwrap();
    }
    std::fs::write(manifest, r#"{"layout": 2}"#).unwrap();
    canonical
}

/// Whether `rel` is a file of a table by device.
fn by_device(rel: &str) -> bool {
    storage::BY_DEVICE.iter().any(|field| rel.starts_with(&format!("data/{field}/")))
}

/// The JSON files of the project and its library in a folder.
fn json_files(files: &BTreeMap<String, Vec<u8>>) -> Vec<(&String, &Vec<u8>)> {
    files.iter().filter(|(rel, _)| rel.ends_with(".json") && (rel.starts_with("pages/") || rel.starts_with("data/") || rel.starts_with("library/") || *rel == INDEX_FILE)).collect()
}

#[test]
fn a_folder_of_one_line_files_of_layout_2_loads_and_is_written_canonically() {
    let dir = temp_dir("one-line").join("plant");
    let prj = demo_project();
    let manifest = ProjectFolder::create(&dir, &prj).unwrap().manifest_path;
    let canonical = to_layout_2(&dir, &manifest, &prj);
    let page = String::from_utf8(std::fs::read(dir.join(format!("pages/{}.json", prj.pages[1].id))).unwrap()).unwrap();
    assert!(!page.trim_end().contains('\n') && page.contains("\"rot\":0") && page.contains(".0,"), "{page}");
    let library = json_files(&disk(&dir)).into_iter().filter(|(rel, _)| rel.starts_with("library/") && !rel.ends_with(".order.json")).count();
    assert!(library > 0, "a folder with library files");
    let old = ProjectFolder::open(&manifest).unwrap();
    assert_eq!(old.manifest.layout, 2);
    assert!(old.load().unwrap().project == prj);
    // The next save writes the files of this layout and raises the folder's.
    old.save(&prj).unwrap();
    assert_eq!(ProjectFolder::open(&manifest).unwrap().manifest.layout, FOLDER_LAYOUT);
    let again = disk(&dir);
    for (rel, content) in json_files(&canonical) {
        assert!(again.get(rel) == Some(content), "{rel}");
    }
    // The rows named by their tags are gone.
    assert!(again.keys().filter(|rel| by_device(rel)).all(|rel| canonical.contains_key(rel)));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn the_first_commit_to_a_folder_of_layout_2_writes_every_file_canonically() {
    use crate::store::ProjectStore;
    let dir = temp_dir("one-line-commit").join("plant");
    let prj = demo_project();
    let manifest = ProjectFolderStore::create(&dir.join("plant.oecproj"), &prj).unwrap().folder.manifest_path;
    let canonical = to_layout_2(&dir, &manifest, &prj);
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    let stale = store.pages_stale(&base).unwrap();
    assert!(stale, "files of an older layout");
    // One change, as the editor and the command line commit it.
    let mut edited = base.clone();
    edited.pages[1].description = "Changed".into();
    let changes = store.changes(Some(&base), &edited, stale).unwrap();
    store.commit(&changes).unwrap();
    assert_eq!(ProjectFolder::open(&manifest).unwrap().manifest.layout, FOLDER_LAYOUT);
    let files = disk(&dir);
    let json = json_files(&files);
    assert!(json.len() > 10 && json.iter().any(|(rel, _)| rel.starts_with("library/")));
    for (rel, content) in json {
        let node: storage::canonical::Node = serde_json::from_slice(content).unwrap();
        assert!(storage::canonical::written(&node) == *content, "{rel}");
        // The files the change did not touch as this layout writes them.
        assert!(*rel == format!("pages/{}.json", edited.pages[1].id) || canonical.get(rel) == Some(content), "{rel}");
    }
    assert!(!store.pages_stale(&edited).unwrap());
    assert!(store.load().unwrap().project == edited);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn old_files_of_layout_3_are_converted_on_load_and_written_with_graphics_files() {
    let dir = temp_dir("layout-3").join("plant");
    let mut prj = with_document();
    let id = prj.new_id();
    prj.pages[0].graphics_mut().shapes_mut().push(crate::model::Shape { id, ..Default::default() });
    let manifest = ProjectFolder::create(&dir, &prj).unwrap().manifest_path;
    let new = disk(&dir);
    let drawn: Vec<&String> = new.keys().filter(|rel| rel.ends_with(storage::graphics::EXT)).collect();
    assert_eq!(drawn.len(), 2, "a drawn page and a document page");
    // Split layout 3: each page whole in its file, no graphics files, the folder layout 6.
    let mut old = storage::layout_3_files(&prj);
    library::extract(&mut old).unwrap();
    for rel in &drawn {
        std::fs::remove_file(dir.join(rel)).unwrap();
    }
    for (name, content) in old.iter().filter(|(name, _)| name.starts_with("pages/") || *name == storage::INDEX) {
        std::fs::write(dir.join(disk_name(name)), content).unwrap();
    }
    std::fs::write(&manifest, r#"{"layout": 6}"#).unwrap();
    let folder = ProjectFolder::open(&manifest).unwrap();
    assert_eq!(folder.manifest.layout, 6);
    assert!(folder.load().unwrap().project == prj);
    // The next save writes the files of this layout and raises the folder's.
    folder.save(&prj).unwrap();
    assert_eq!(ProjectFolder::open(&manifest).unwrap().manifest.layout, FOLDER_LAYOUT);
    let again = disk(&dir);
    assert_eq!(json_files(&again), json_files(&new));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A folder of layout 6 whose page file another program changed while it was open: the first
/// commit writes every file, but not the graphics file beside their page file of layout 3.
#[test]
fn a_page_file_of_layout_3_another_program_changed_keeps_its_drawing() {
    use crate::store::ProjectStore;
    let dir = temp_dir("layout-3-theirs").join("plant");
    let mut prj = demo_project();
    let id = prj.new_id();
    prj.pages[1].graphics_mut().shapes_mut().push(crate::model::Shape { id, ..Default::default() });
    let manifest = ProjectFolderStore::create(&dir.join("plant.oecproj"), &prj).unwrap().folder.manifest_path;
    let drawn = storage::graphics::path(prj.pages[1].id);
    let old = storage::layout_3_files(&prj);
    std::fs::remove_file(dir.join(&drawn)).unwrap();
    for (name, content) in old.iter().filter(|(name, _)| name.starts_with("pages/") || *name == storage::INDEX) {
        std::fs::write(dir.join(disk_name(name)), content).unwrap();
    }
    std::fs::write(&manifest, r#"{"layout": 6}"#).unwrap();
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    assert!(base == prj);
    let stale = store.pages_stale(&base).unwrap();
    // Another program changes the drawing of page 2, in its file of layout 3.
    let mut theirs = base.clone();
    theirs.pages[1].graphics_mut().shapes_mut()[0].dashed = true;
    let page = format!("pages/{}.json", prj.pages[1].id);
    std::fs::write(dir.join(&page), &storage::layout_3_files(&theirs)[&page]).unwrap();
    let mut edited = base.clone();
    edited.pages[2].description = "Changed".into();
    let changes = store.changes(Some(&base), &edited, stale).unwrap();
    let saved = store.commit_counted(&changes).unwrap();
    assert!(saved.foreign >= 2, "their page file and the graphics file beside it: {saved:?}");
    assert!(!dir.join(&drawn).exists());
    let now = store.load().unwrap().project;
    assert!(now.pages[1].graphics().shapes()[0].dashed && now.pages[2].description == "Changed");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_renamed_item_keeps_its_id_through_the_folder() {
    let dir = temp_dir("library-ids").join("plant");
    let mut prj = with_items();
    prj.sync_library_ids(&Project::default());
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    let id = prj.library_ids["title_block"]["TB1"].clone();
    let before = disk(&dir);
    assert_eq!(folder.save(&prj).unwrap().changed, 0);
    assert_eq!(disk(&dir), before);
    let loaded = folder.load().unwrap().project;
    assert!(loaded == prj);
    let mut edited = loaded.clone();
    edited.forms.title_blocks.iter_mut().find(|f| f.name == "TB1").unwrap().name = "TB9".into();
    edited.follow_library_ids(&loaded);
    folder.commit(&crate::store::Changeset::between(Some(&prj), &edited).unwrap()).unwrap();
    let loaded = folder.load().unwrap().project;
    assert!(loaded == edited);
    assert_eq!(loaded.library_ids["title_block"]["TB9"], id);
    let file = |name: &str| dir.join(format!("library/general/title_block/{}.json", storage::file_stem(name)));
    assert!(std::fs::read_to_string(file("TB9")).unwrap().contains(&id) && !file("TB1").exists());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A folder of an older version: its item files name ids derived from their keys.
#[test]
fn the_first_rename_in_a_folder_of_derived_ids_keeps_the_id_and_the_files_of_the_other_items() {
    let dir = temp_dir("library-derived").join("plant");
    let prj = with_items();
    assert!(prj.library_ids.is_empty());
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    let derived = Project::derived_library_id("title_block", "TB1");
    let file = |name: &str| format!("library/general/title_block/{}.json", storage::file_stem(name));
    let before = disk(&dir);
    assert!(std::str::from_utf8(&before[&file("TB1")]).unwrap().contains(&derived));
    let loaded = folder.load().unwrap().project;
    assert!(loaded == prj && loaded.library_ids.is_empty());
    let mut edited = loaded.clone();
    edited.forms.title_blocks.iter_mut().find(|f| f.name == "TB1").unwrap().name = "TB9".into();
    edited.follow_library_ids(&loaded);
    assert_eq!(edited.library_ids["title_block"]["TB9"], derived);
    folder.commit(&crate::store::Changeset::between(Some(&loaded), &edited).unwrap()).unwrap();
    let now = disk(&dir);
    assert!(std::str::from_utf8(&now[&file("TB9")]).unwrap().contains(&derived) && !now.contains_key(&file("TB1")));
    // The files of the other items are as they were.
    for rel in library_files(&dir).iter().filter(|rel| **rel != file("TB9") && !rel.ends_with(".order.json")) {
        assert_eq!(now.get(rel), before.get(rel), "{rel}");
    }
    let reloaded = folder.load().unwrap().project;
    assert!(reloaded == edited);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// Old files are converted on load: a folder of layout 5 has its page templates, layers, function and property
/// definitions and replacement tables in `project.json` and `data/`.
#[test]
fn a_folder_of_layout_5_loads_and_its_first_commit_writes_the_files_of_layout_6() {
    use crate::store::ProjectStore;
    let dir = temp_dir("layout-5").join("plant");
    let mut prj = with_items();
    prj.property_db.schemes.clear();
    prj.property_db.functions.push(crate::model::functions::FunctionDef { key: "user.fn".into(), name: "Fn".into(), ..Default::default() });
    prj.property_db.properties.push(crate::model::properties::PropDef { key: "user.p".into(), name: "P".into(), ..Default::default() });
    prj.property_db.replacements.push(crate::model::properties::ReplacementTable { name: "colours".into(), ..Default::default() });
    prj.page_templates.push(serde_json::from_str(r#"{"name": "PT"}"#).unwrap());
    prj.layers.push(serde_json::from_str(r#"{"name": "LY1"}"#).unwrap());
    let manifest = ProjectFolderStore::create(&dir.join("plant.oecproj"), &prj).unwrap().folder.manifest_path;
    // As read: the definitions have their ids.
    let prj = ProjectFolderStore::open(&manifest).unwrap().load().unwrap().project;
    let new_kinds = ["page_template", "layer", "function_definition", "property", "table"];
    let split = storage::split(&prj).unwrap();
    for kind in new_kinds {
        let _ = std::fs::remove_dir_all(dir.join(format!("library/general/{kind}")));
        let _ = std::fs::remove_file(dir.join(format!("library/general/{kind}.order.json")));
    }
    for name in [storage::INDEX, "data/property_db.json", "data/page_templates.json"] {
        std::fs::write(dir.join(disk_name(name)), &split[name]).unwrap();
    }
    std::fs::write(&manifest, r#"{"layout": 5}"#).unwrap();
    assert!(!dir.join("library/general/layer").exists() && dir.join("data/page_templates.json").exists());
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    assert!(base == prj);
    let stale = store.pages_stale(&base).unwrap();
    assert!(stale, "a folder of layout 5");
    let mut edited = base.clone();
    edited.pages[1].description = "Changed".into();
    let changes = store.changes(Some(&base), &edited, stale).unwrap();
    store.commit(&changes).unwrap();
    assert_eq!(ProjectFolder::open(&manifest).unwrap().manifest.layout, FOLDER_LAYOUT);
    assert!(!dir.join("data/page_templates.json").exists());
    for kind in new_kinds {
        assert!(library_files(&dir).iter().any(|rel| rel.starts_with(&format!("library/general/{kind}/"))), "{kind}");
    }
    let index = std::fs::read_to_string(dir.join(INDEX_FILE)).unwrap();
    assert!(!index.contains("\"LY1\""), "{index}");
    let db = std::fs::read_to_string(dir.join("data/property_db.json")).unwrap();
    assert!(!db.contains("user.p") && !db.contains("colours"), "{db}");
    assert!(store.load().unwrap().project == edited);
    assert!(!ProjectFolderStore::open(&manifest).unwrap().pages_stale(&edited).unwrap());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_folder_whose_index_became_a_newer_format_is_not_written() {
    let dir = temp_dir("index-of-a-newer-format").join("plant");
    let prj = demo_project();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    folder.load().unwrap();
    // A pull brings the project upgraded by a newer version.
    let index = dir.join(INDEX_FILE);
    let mut file: serde_json::Value = serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    file["project"]["format"] = (crate::model::NEWEST_FORMAT + 1).into();
    std::fs::write(&index, serde_json::to_vec(&file).unwrap()).unwrap();
    let page = dir.join("pages").join(format!("{}.json", prj.pages[0].id));
    let before = std::fs::read(&page).unwrap();
    let mut edited = prj.clone();
    edited.pages[0].description = "Ours".into();
    assert!(folder.save(&edited).unwrap_err().contains("newer version"));
    let changes = crate::store::Changeset::between(Some(&prj), &edited).unwrap();
    assert!(folder.commit(&changes).unwrap_err().contains("newer version"));
    assert_eq!(std::fs::read(&page).unwrap(), before);
}

/// The manifest of the project folder in `dir`.
fn manifest_in(dir: &Path) -> PathBuf {
    std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).find(|p| is_manifest(p)).unwrap()
}

/// The canonical path of a manifest as the record names it.
fn canonical(manifest: &Path) -> String {
    std::fs::canonicalize(manifest).unwrap().display().to_string()
}

#[test]
fn save_as_gives_a_new_project_id_and_starts_as_client_0() {
    let dir = temp_dir("save-as");
    let source = ProjectFolder::create(&dir.join("plant"), &demo_project()).unwrap();
    // The project as a working copy edits it: a client number and objects of its own.
    let mut prj = source.load().unwrap().project;
    prj.work_as(&working_copy::Computer::new(|| 1), &source.manifest.id, 4);
    let given = prj.new_id();
    prj.pages.push(Page::new(given, "9", "New", PageKind::Schematic));
    assert_ne!(prj.client, 0);
    let path = dir.join("copy/Plant copy.oecproj");
    ProjectFolderStore::save_to(&path, &prj, None).unwrap();
    let copy = ProjectFolder::open(&path).unwrap();
    assert!(!copy.manifest.id.is_empty());
    assert_ne!(copy.manifest.id, source.manifest.id, "never the ID of the source");
    // Written as a new project: client 0 with its counter in the files.
    assert!(dir.join("copy/data/next_id.json").is_file());
    let read = copy.load().unwrap().project;
    assert!(read.object_ids().contains(&given));
    assert_eq!(read.clients, prj.clients, "the numbers taken stay taken");
    // On this computer the new ID has no counter: the copy takes a number of its own.
    let mut again = read.clone();
    let c = working_copy::Computer::new(|| 1);
    again.work_as(&c, &copy.manifest.id, 4);
    assert_ne!(again.client, prj.client, "not the number of the working copy it was");
    assert_eq!(c.next(&copy.manifest.id, again.client), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_folder_copied_by_hand_is_recognised_and_a_moved_one_is_not() {
    let dir = temp_dir("copied");
    let mut record = working_copy::Installed::new(working_copy::Computer::new(|| 1), None);
    ProjectFolder::create(&dir.join("plant"), &demo_project()).unwrap();
    let original = manifest_in(&dir.join("plant"));
    assert_eq!(recognise_in(&mut record, &original), Place::Known, "opened for the first time");
    copy_dir(&fsys::Native, &dir.join("plant"), &dir.join("plant copy")).unwrap();
    let copy = manifest_in(&dir.join("plant copy"));
    assert_eq!(recognise_in(&mut record, &copy), Place::Copy { of: canonical(&original) });
    assert_eq!(recognise_in(&mut record, &original), Place::Known, "the original stays itself");
    // The copy is kept; then the original moves beside it: a move, not a copy of the kept one.
    keep_place_in(&mut record, &copy);
    assert_eq!(recognise_in(&mut record, &copy), Place::Known, "kept");
    std::fs::rename(dir.join("plant"), dir.join("moved")).unwrap();
    let moved = manifest_in(&dir.join("moved"));
    assert_eq!(recognise_in(&mut record, &moved), Place::Moved);
    assert_eq!(recognise_in(&mut record, &moved), Place::Known, "the record names the new place");
    assert_eq!(recognise_in(&mut record, &copy), Place::Known, "the kept copy stays kept");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A folder on a drive or share that is not there: a drive letter without a drive on
/// Windows, a mount point without its file system (an empty folder) elsewhere.
fn missing_volume(dir: &Path) -> PathBuf {
    let letter = (b'D'..=b'Z').rev().map(|l| PathBuf::from(format!("{}:\\", l as char))).find(|root| cfg!(windows) && !root.exists());
    if let Some(root) = letter {
        return root.join("projects");
    }
    let mount = dir.join("mnt");
    std::fs::create_dir_all(&mount).unwrap();
    mount
}

#[test]
fn a_place_is_gone_only_when_its_drive_or_share_is_there() {
    let dir = temp_dir("held");
    ProjectFolder::create(&dir.join("plant"), &demo_project()).unwrap();
    let manifest = canonical(&manifest_in(&dir.join("plant")));
    let id = ProjectFolder::open(Path::new(&manifest)).unwrap().manifest.id;
    assert_eq!(held(&manifest, &id), working_copy::Held::Project);
    assert_eq!(held(&manifest, "another"), working_copy::Held::Gone, "another project");
    // Damaged or half merged: kept.
    let bytes = std::fs::read(&manifest).unwrap();
    std::fs::write(&manifest, b"{ nope").unwrap();
    assert_eq!(held(&manifest, &id), working_copy::Held::Unknown);
    std::fs::write(&manifest, &bytes).unwrap();
    // Moved or deleted while the folder around it is there: gone.
    std::fs::rename(dir.join("plant"), dir.join("moved")).unwrap();
    assert_eq!(held(&manifest, &id), working_copy::Held::Gone);
    // Moved with the folder around it (a customer folder moved to the archive): gone too.
    ProjectFolder::create(&dir.join("customer/plant"), &demo_project()).unwrap();
    let deeper = canonical(&manifest_in(&dir.join("customer/plant")));
    let deeper_id = ProjectFolder::open(Path::new(&deeper)).unwrap().manifest.id;
    std::fs::rename(dir.join("customer"), dir.join("archive")).unwrap();
    assert_eq!(held(&deeper, &deeper_id), working_copy::Held::Gone);
    // A drive or share that is not there: kept.
    let offline = missing_volume(&dir).join("plant/Plant.oecproj");
    assert_eq!(held(&offline.display().to_string(), &id), working_copy::Held::Unknown);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn one_folder_under_two_spellings_is_no_copy_of_itself() {
    let dir = temp_dir("spellings");
    ProjectFolder::create(&dir.join("plant"), &demo_project()).unwrap();
    copy_dir(&fsys::Native, &dir.join("plant"), &dir.join("copy")).unwrap();
    let manifest = canonical(&manifest_in(&dir.join("plant")));
    let name = Path::new(&manifest).file_name().unwrap().to_owned();
    let other = dir.join("plant").join(".").join(&name).display().to_string();
    assert_ne!(other, manifest);
    assert!(same_folder(&manifest, &other));
    assert!(!same_folder(&manifest, &canonical(&manifest_in(&dir.join("copy")))));
    let left = std::fs::read_dir(dir.join("plant")).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains("oecprobe"));
    assert!(!left, "the probe is removed");
    // Recorded under the other spelling, the folder is known, not a copy of itself.
    let mut record = working_copy::Installed::new(working_copy::Computer::new(|| 1), None);
    let id = ProjectFolder::open(Path::new(&manifest)).unwrap().manifest.id;
    record.accept(&id, &other);
    assert_eq!(recognise_in(&mut record, Path::new(&manifest)), Place::Known);
    assert_eq!(recognise_in(&mut record, &manifest_in(&dir.join("copy"))), Place::Copy { of: other });
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_clone_in_git_goes_on_as_the_same_project() {
    let dir = temp_dir("clone");
    let mut record = working_copy::Installed::new(working_copy::Computer::new(|| 1), None);
    ProjectFolder::create(&dir.join("plant"), &demo_project()).unwrap();
    assert_eq!(recognise_in(&mut record, &manifest_in(&dir.join("plant"))), Place::Known);
    std::fs::create_dir_all(dir.join("clone/.git")).unwrap();
    copy_dir(&fsys::Native, &dir.join("plant"), &dir.join("clone/plant")).unwrap();
    assert_eq!(recognise_in(&mut record, &manifest_in(&dir.join("clone/plant"))), Place::Known);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_new_project_id_keeps_the_project_and_ends_the_copy() {
    let dir = temp_dir("new-id");
    let mut record = working_copy::Installed::new(working_copy::Computer::new(|| 1), None);
    ProjectFolder::create(&dir.join("plant"), &with_document()).unwrap();
    let original = manifest_in(&dir.join("plant"));
    recognise_in(&mut record, &original);
    copy_dir(&fsys::Native, &dir.join("plant"), &dir.join("copy")).unwrap();
    let copy = manifest_in(&dir.join("copy"));
    assert!(matches!(recognise_in(&mut record, &copy), Place::Copy { .. }));
    let before = ProjectFolder::open(&copy).unwrap();
    let id = renew_id(&copy).unwrap();
    let after = ProjectFolder::open(&copy).unwrap();
    assert_ne!(id, before.manifest.id);
    assert_eq!(after.manifest, Manifest { id, ..before.manifest.clone() }, "only the ID changed");
    assert_eq!(after.load().unwrap().project.to_json(), before.load().unwrap().project.to_json());
    assert_eq!(project_key(&copy).as_deref(), Some(after.manifest.id.as_str()));
    assert_eq!(recognise_in(&mut record, &copy), Place::Known, "a project of its own");
    assert_eq!(recognise_in(&mut record, &original), Place::Known);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn old_folders_without_a_record_open_without_a_notice() {
    let dir = temp_dir("no-record");
    ProjectFolder::create(&dir.join("plant"), &demo_project()).unwrap();
    copy_dir(&fsys::Native, &dir.join("plant"), &dir.join("copy")).unwrap();
    // A computer that recorded no place yet (a version before the places): nothing to tell.
    let mut record = working_copy::Installed::new(working_copy::Computer::new(|| 1), None);
    assert_eq!(recognise_in(&mut record, &manifest_in(&dir.join("copy"))), Place::Known);
    // A folder whose manifest names no ID tells nothing either.
    let old = dir.join("old/Old.oecproj");
    std::fs::create_dir_all(dir.join("old")).unwrap();
    std::fs::write(&old, br#"{ "name": "Old", "format": 1, "layout": 1 }"#).unwrap();
    assert_eq!(recognise_in(&mut record, &old), Place::Known);
    assert!(recognise_in(&mut record, &dir.join("missing/Missing.oecproj")) == Place::Known);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_backup_leaves_out_git_and_never_copies_into_itself() {
    let dir = temp_dir("backup-git");
    std::fs::create_dir_all(dir.join("plant/.git/objects")).unwrap();
    std::fs::write(dir.join("plant/project.json"), "{}").unwrap();
    // The target inside the source, as at the root of a drive.
    copy_dir(&fsys::Native, &dir.join("plant"), &dir.join("plant/inside.bak")).unwrap();
    assert!(dir.join("plant/inside.bak/project.json").is_file());
    assert!(!dir.join("plant/inside.bak/inside.bak").exists());
    assert!(!dir.join("plant/inside.bak/.git").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_folder_at_the_root_of_a_drive_gets_no_backup() {
    let conv = Conversion { from: 0.into(), steps: Vec::new(), notes: Vec::new() };
    let root = std::env::temp_dir().ancestors().last().unwrap().join("plant.oecp");
    let e = backup_original(&root, &conv).unwrap_err();
    assert!(e.contains("root of a drive"), "{e}");
}

/// A folder of layout 7 (split layout 4) of `prj` in `dir`: a file per cable and harness, in
/// 16 folders. Returns its manifest and the files this layout writes of `prj`.
fn layout_4_folder(dir: &Path, prj: &Project) -> (PathBuf, BTreeMap<String, Vec<u8>>) {
    let manifest = ProjectFolder::create(dir, prj).unwrap().manifest_path;
    let new = disk(dir);
    for rel in new.keys().filter(|rel| storage::group_kind(rel).is_some()) {
        std::fs::remove_file(dir.join(rel)).unwrap();
    }
    let mut old = storage::layout_4_files(prj);
    library::extract(&mut old).unwrap();
    for (name, content) in old.iter().filter(|(name, _)| storage::group_kind(name).is_some() || *name == storage::INDEX) {
        let path = dir.join(disk_name(name));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    std::fs::write(&manifest, r#"{"layout": 7}"#).unwrap();
    (manifest, new)
}

/// The record files of the grouped kinds of a layout before 5 in the folder.
fn ungrouped(files: &BTreeMap<String, Vec<u8>>) -> Vec<&String> {
    files.keys().filter(|rel| storage::group_kind(rel).is_some() && rel.matches('/').count() == 3).collect()
}

#[test]
fn old_files_of_layout_4_are_converted_on_load_and_written_as_group_files() {
    use crate::store::ProjectStore;
    let prj = demo_project();
    assert!(!prj.cables.is_empty());
    // A save writes the group files and removes the files of the records.
    let dir = temp_dir("layout-4-save").join("plant");
    let (manifest, new) = layout_4_folder(&dir, &prj);
    assert!(!ungrouped(&disk(&dir)).is_empty());
    let folder = ProjectFolder::open(&manifest).unwrap();
    assert_eq!(folder.manifest.layout, 7);
    assert!(folder.load().unwrap().project == prj);
    folder.save(&prj).unwrap();
    assert_eq!(ProjectFolder::open(&manifest).unwrap().manifest.layout, FOLDER_LAYOUT);
    assert_eq!(json_files(&disk(&dir)), json_files(&new));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    // So does the first commit, as the editor and the command line make it.
    let dir = temp_dir("layout-4-commit").join("plant");
    let (manifest, new) = layout_4_folder(&dir, &prj);
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    assert!(base == prj);
    let stale = store.pages_stale(&base).unwrap();
    assert!(stale, "files of an older layout");
    let mut edited = base.clone();
    edited.cables[0].description = "Changed".into();
    let set = store.changes(Some(&base), &edited, stale).unwrap();
    store.commit(&set).unwrap();
    assert_eq!(ProjectFolder::open(&manifest).unwrap().manifest.layout, FOLDER_LAYOUT);
    let files = disk(&dir);
    assert!(ungrouped(&files).is_empty(), "{:?}", ungrouped(&files));
    let group = storage::group_path("data/cables", edited.cables[0].id);
    for (rel, content) in json_files(&files) {
        assert!(*rel == group || *rel == "data/cables/order.json" || new.get(rel) == Some(content), "{rel}");
    }
    assert!(store.load().unwrap().project == edited);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn two_programs_changing_different_cables_of_one_group_file_both_keep_their_edit() {
    use crate::store::ProjectStore;
    let dir = temp_dir("group-merge").join("plant");
    let mut prj = demo_project();
    prj.cables.truncate(1);
    // Two new ids of one range of 16.
    let (mut first, mut id) = (prj.new_id(), prj.new_id());
    while storage::group_path("data/cables", first) != storage::group_path("data/cables", id) {
        (first, id) = (id, prj.new_id());
    }
    prj.cables[0].id = first;
    prj.cables.push(crate::model::Cable { id, tag: "-W77".into(), ..Default::default() });
    let group = storage::group_path("data/cables", id);
    assert_eq!(group, storage::group_path("data/cables", prj.cables[0].id), "both cables in one group file");
    let manifest = ProjectFolderStore::create(&dir.join("plant.oecproj"), &prj).unwrap().folder.manifest_path;
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    // The command line renames the second cable in the folder ...
    let mut theirs = base.clone();
    theirs.cables[1].tag = "-W78".into();
    std::fs::write(dir.join(&group), &storage::split(&theirs).unwrap()[&group]).unwrap();
    // ... while the editor changes the first.
    let mut ours = base.clone();
    ours.cables[0].description = "Ours".into();
    let changes = store.changes(Some(&base), &ours, false).unwrap();
    let saved = store.commit_counted(&changes).unwrap();
    assert_eq!(saved.foreign, 0, "{saved:?}");
    // (Read from the file: loading the folder in this process would take their change over.)
    let file = std::fs::read_to_string(dir.join(&group)).unwrap();
    assert!(file.contains("\"Ours\"") && file.contains("\"-W78\"") && !file.contains("\"-W77\""), "{file}");
    // The next commit of the editor, which does not know their rename, keeps it.
    let mut next = ours.clone();
    next.cables[0].length = 4.0;
    let changes = store.changes(Some(&ours), &next, false).unwrap();
    store.commit(&changes).unwrap();
    let now = ProjectFolderStore::open(&manifest).unwrap().load().unwrap().project;
    assert_eq!((now.cables[0].length, now.cables[1].tag.as_str()), (4.0, "-W78"));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn the_empty_group_files_go_with_the_last_cable() {
    use crate::store::ProjectStore;
    let dir = temp_dir("group-emptied").join("plant");
    let mut prj = demo_project();
    prj.cables.clear();
    // Two cables in two ranges of 16.
    let (first, mut id) = (prj.new_id(), prj.new_id());
    while storage::group_path("data/cables", first) == storage::group_path("data/cables", id) {
        id = prj.new_id();
    }
    for (n, id) in [first, id].into_iter().enumerate() {
        prj.cables.push(crate::model::Cable { id, tag: format!("-W{}", n + 1), ..Default::default() });
    }
    let (kept, emptied) = (storage::group_path("data/cables", first), storage::group_path("data/cables", id));
    let manifest = ProjectFolderStore::create(&dir.join("plant.oecproj"), &prj).unwrap().folder.manifest_path;
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    // The second cable goes: its group file stays, empty.
    let mut fewer = base.clone();
    fewer.cables.truncate(1);
    let changes = store.changes(Some(&base), &fewer, false).unwrap();
    store.commit(&changes).unwrap();
    assert_eq!(std::fs::read(dir.join(&emptied)).unwrap(), b"{}\n");
    // The last cable goes: every file of the kind goes.
    let mut none = fewer.clone();
    none.cables.clear();
    let changes = store.changes(Some(&fewer), &none, false).unwrap();
    store.commit(&changes).unwrap();
    for path in [kept.as_str(), emptied.as_str(), "data/cables/order.json"] {
        assert!(!dir.join(path).exists(), "{path}");
    }
    assert!(ProjectFolderStore::open(&manifest).unwrap().load().unwrap().project.cables.is_empty());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_record_file_of_layout_4_another_program_changed_holds_its_kind_back() {
    use crate::store::ProjectStore;
    let dir = temp_dir("layout-4-theirs").join("plant");
    let prj = demo_project();
    let (manifest, _) = layout_4_folder(&dir, &prj);
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    let stale = store.pages_stale(&base).unwrap();
    // An older version changes a cable in its file of its own meanwhile.
    let mut theirs = base.clone();
    theirs.cables[0].description = "Theirs".into();
    let file = storage::layout_4_files(&theirs).into_iter().find(|(name, content)| storage::ungrouped_file(name) && storage::layout_4_files(&base).get(name) != Some(content)).unwrap();
    std::fs::write(dir.join(&file.0), &file.1).unwrap();
    let mut edited = base.clone();
    edited.pages[1].description = "Changed".into();
    let changes = store.changes(Some(&base), &edited, stale).unwrap();
    let saved = store.commit_counted(&changes).unwrap();
    assert!(saved.foreign >= 1, "{saved:?}");
    // The cables stay in the files of layout 4: read once, with their change.
    let files = disk(&dir);
    assert!(files.keys().all(|rel| !rel.starts_with("data/cables/") || storage::ungrouped_file(rel) || rel.ends_with("order.json")), "{:?}", files.keys().filter(|rel| rel.starts_with("data/cables/")).collect::<Vec<_>>());
    let now = ProjectFolderStore::open(&manifest).unwrap().load().unwrap().project;
    assert_eq!(now.cables.len(), prj.cables.len());
    assert_eq!((now.cables[0].description.as_str(), now.pages[1].description.as_str()), ("Theirs", "Changed"));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A folder of layout 8 (split layout 5) of `prj` in `dir`: the library file of a part named as
/// the record file of split layout 5. Returns its manifest and the files this layout writes of `prj`.
fn layout_8_folder(dir: &Path, prj: &Project) -> (PathBuf, BTreeMap<String, Vec<u8>>) {
    let manifest = ProjectFolder::create(dir, prj).unwrap().manifest_path;
    let new = disk(dir);
    for rel in new.keys().filter(|rel| rel.starts_with(PART_FILES)) {
        std::fs::remove_file(dir.join(rel)).unwrap();
    }
    let old = library::layout_8_files(prj);
    for (name, content) in old.iter().filter(|(name, _)| name.starts_with(PART_FILES) || *name == "library/general/part.order.json" || *name == storage::INDEX) {
        let path = dir.join(disk_name(name));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    std::fs::write(&manifest, r#"{"layout": 8}"#).unwrap();
    (manifest, new)
}

/// The library files of the parts of a folder in the folders of their prefixes.
fn part_files(files: &BTreeMap<String, Vec<u8>>) -> Vec<&String> {
    files.keys().filter(|rel| rel.strip_prefix(PART_FILES).is_some_and(|rest| rest.contains('/'))).collect()
}

#[test]
fn old_part_files_of_layout_8_are_converted_on_load_and_written_by_number() {
    use crate::store::ProjectStore;
    let prj = storage::with_odd_parts(demo_project());
    // A save writes the part files by their numbers and removes those of the older names.
    let dir = temp_dir("layout-8-save").join("plant");
    let (manifest, new) = layout_8_folder(&dir, &prj);
    assert!(part_files(&disk(&dir)).is_empty());
    let folder = ProjectFolder::open(&manifest).unwrap();
    assert_eq!(folder.manifest.layout, 8);
    assert!(folder.load().unwrap().project == prj);
    folder.save(&prj).unwrap();
    assert_eq!(ProjectFolder::open(&manifest).unwrap().manifest.layout, FOLDER_LAYOUT);
    assert_eq!(json_files(&disk(&dir)), json_files(&new));
    assert!(dir.join("library/general/part/SIE/3RT2015-1BB41.json").is_file());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    // So does the first commit, as the editor and the command line make it.
    let dir = temp_dir("layout-8-commit").join("plant");
    let (manifest, new) = layout_8_folder(&dir, &prj);
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    assert!(base == prj);
    let stale = store.pages_stale(&base).unwrap();
    assert!(stale, "files of an older layout");
    let mut edited = base.clone();
    edited.pages[1].description = "Changed".into();
    let set = store.changes(Some(&base), &edited, stale).unwrap();
    store.commit(&set).unwrap();
    assert_eq!(ProjectFolder::open(&manifest).unwrap().manifest.layout, FOLDER_LAYOUT);
    let files = disk(&dir);
    assert_eq!(part_files(&files).len(), prj.parts.len());
    let page = format!("pages/{}.json", edited.pages[1].id);
    for (rel, content) in json_files(&files) {
        assert!(*rel == page || new.get(rel) == Some(content), "{rel}");
    }
    assert!(json_files(&new).iter().all(|(rel, _)| files.contains_key(*rel)));
    assert!(store.load().unwrap().project == edited);
    // A part removed takes its file along.
    let mut fewer = edited.clone();
    let gone = fewer.parts.remove(fewer.parts.len() - 7);
    let set = store.changes(Some(&edited), &fewer, false).unwrap();
    store.commit(&set).unwrap();
    assert!(!dir.join(format!("{PART_FILES}{}.json", storage::part_file::stem(&gone.number))).exists());
    assert!(store.load().unwrap().project == fewer);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// `prj` with the description of the part `number` changed.
fn with_part_description(prj: &Project, number: &str, description: &str) -> Project {
    let mut prj = prj.clone();
    prj.parts.iter_mut().find(|part| part.number == number).unwrap().description = description.into();
    prj
}

/// The library file of the part `number` of `prj` as a folder of layout 8 named it, with its content.
fn layout_8_part_file(prj: &Project, number: &str) -> (String, Vec<u8>) {
    let name = format!("{PART_FILES}{}.json", storage::file_stem(number));
    let content = library::layout_8_files(prj).remove(&name).unwrap();
    (name, content)
}

#[test]
fn an_old_part_file_another_program_changed_holds_the_parts_back() {
    use crate::store::ProjectStore;
    let prj = storage::with_odd_parts(demo_project());
    let number = "SIE.3RT2015-1BB41";
    // An older version changes a part in its file of layout 8 meanwhile (a git pull).
    let dir = temp_dir("layout-8-part-theirs").join("plant");
    let (manifest, _) = layout_8_folder(&dir, &prj);
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    let stale = store.pages_stale(&base).unwrap();
    let (name, content) = layout_8_part_file(&with_part_description(&base, number, "Theirs"), number);
    std::fs::write(dir.join(&name), &content).unwrap();
    let mut edited = base.clone();
    edited.pages[1].description = "Changed".into();
    let changes = store.changes(Some(&base), &edited, stale).unwrap();
    let saved = store.commit_counted(&changes).unwrap();
    assert!(saved.foreign >= 1, "{saved:?}");
    // The parts stay in the files of layout 8: each read once, theirs with their change.
    assert!(part_files(&disk(&dir)).is_empty());
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let now = store.load().unwrap().project;
    assert_eq!(now.parts.len(), prj.parts.len());
    assert_eq!(now.parts.iter().find(|part| part.number == number).unwrap().description, "Theirs");
    assert_eq!(now.pages[1].description, "Changed");
    // Read again, the change is ours: the next commit of the parts writes them by their numbers.
    let mut later = now.clone();
    later.parts[0].description = "Later".into();
    let changes = store.changes(Some(&now), &later, store.pages_stale(&now).unwrap()).unwrap();
    store.commit(&changes).unwrap();
    assert_eq!(part_files(&disk(&dir)).len(), prj.parts.len());
    assert!(!dir.join(&name).exists());
    assert!(store.load().unwrap().project == later);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());

    // So does a save.
    let dir = temp_dir("layout-8-part-theirs-save").join("plant");
    let (manifest, _) = layout_8_folder(&dir, &prj);
    let folder = ProjectFolder::open(&manifest).unwrap();
    let base = folder.load().unwrap().project;
    std::fs::write(dir.join(&name), &content).unwrap();
    assert!(folder.save(&edited).unwrap().foreign >= 1);
    assert!(part_files(&disk(&dir)).is_empty());
    let now = ProjectFolder::open(&manifest).unwrap().load().unwrap().project;
    assert_eq!(now.parts.len(), base.parts.len());
    assert_eq!(now.parts.iter().find(|part| part.number == number).unwrap().description, "Theirs");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());

    // Both made the same change: the old file goes as if it were known.
    let dir = temp_dir("layout-8-part-both").join("plant");
    let (manifest, _) = layout_8_folder(&dir, &prj);
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    let stale = store.pages_stale(&base).unwrap();
    let both = with_part_description(&base, number, "Both");
    let (name, content) = layout_8_part_file(&both, number);
    std::fs::write(dir.join(&name), &content).unwrap();
    let changes = store.changes(Some(&base), &both, stale).unwrap();
    assert_eq!(store.commit_counted(&changes).unwrap().foreign, 0);
    assert!(!dir.join(&name).exists());
    assert_eq!(part_files(&disk(&dir)).len(), prj.parts.len());
    assert!(ProjectFolderStore::open(&manifest).unwrap().load().unwrap().project == both);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn an_older_gitattributes_gets_the_lines_of_the_part_files() {
    use crate::store::ProjectStore;
    let prj = demo_project();
    let part_lines: String = LATER_ATTRIBUTES.iter().map(|(_, line)| format!("{line}\n")).collect();
    assert!(ATTRIBUTES.contains(&part_lines));
    // The `.gitattributes` of an earlier version, with a line of the user.
    let older = format!("{}*.pdf binary", ATTRIBUTES.replace(&part_lines, ""));
    let upgraded = format!("{older}\n{part_lines}");
    // A save adds the lines, the others stay.
    let dir = temp_dir("old-attributes").join("plant");
    let (manifest, _) = layout_8_folder(&dir, &prj);
    std::fs::write(dir.join(".gitattributes"), &older).unwrap();
    let folder = ProjectFolder::open(&manifest).unwrap();
    folder.save(&folder.load().unwrap().project).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join(".gitattributes")).unwrap(), upgraded);
    // Once: the `.gitattributes` of a folder of this layout stays as the user has it.
    std::fs::write(dir.join(".gitattributes"), &older).unwrap();
    let folder = ProjectFolder::open(&manifest).unwrap();
    folder.save(&folder.load().unwrap().project).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join(".gitattributes")).unwrap(), older);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    // So does the first commit.
    let dir = temp_dir("old-attributes-commit").join("plant");
    let (manifest, _) = layout_8_folder(&dir, &prj);
    std::fs::write(dir.join(".gitattributes"), &older).unwrap();
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    let mut edited = base.clone();
    edited.pages[1].description = "Changed".into();
    let changes = store.changes(Some(&base), &edited, store.pages_stale(&base).unwrap()).unwrap();
    store.commit(&changes).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join(".gitattributes")).unwrap(), upgraded);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// The files a build before BLAKE3 names as changed: its comparison of the SHA-256 hashes
/// of the record (all it reads of it) with those of the files.
fn changed_for_an_older_build(fs: &dyn FileSystem, dir: &Path) -> Vec<String> {
    #[derive(Deserialize)]
    struct Before {
        hashes: BTreeMap<String, String>,
    }
    let recorded: Before = serde_json::from_slice(&fs.read(&dir.join(integrity::HASHES)).unwrap()).unwrap();
    let mut read = BTreeMap::new();
    for path in std::iter::once(dir.join(INDEX_FILE)).chain(["pages", "data", LIBRARY].iter().flat_map(|top| walk(fs, &dir.join(top)))) {
        let rel = rel_path(dir, &path);
        if rel.starts_with(LIBRARY) && !library::is_file(&rel) {
            continue;
        }
        read.insert(rel, storage::sha256(&fs.read(&path).unwrap()));
    }
    integrity::changed(Some(&Folded { hashes: recorded.hashes, ..Folded::default() }), &Folded { hashes: read, ..Folded::default() })
}

/// Changes a JSON file of the folder as another program would: the same data, written
/// without its line breaks.
fn rewrite(fs: &dyn FileSystem, path: &Path) {
    let value: serde_json::Value = serde_json::from_slice(&fs.read(path).unwrap()).unwrap();
    fs.write(path, &serde_json::to_vec(&value).unwrap()).unwrap();
}

#[test]
fn a_build_before_blake3_reading_the_record_sees_only_the_files_really_changed() {
    let memory = fsys::MemoryFs::shared();
    let fs: Fs = memory.clone();
    let manifest = PathBuf::from("/mem/older-build/plant/Plant.oecproj");
    let dir = manifest.parent().unwrap().to_path_buf();
    let prj = demo_project();
    let mut store = ProjectFolderStore::create_in(&fs, &manifest, &prj).unwrap();
    let record: Folded = serde_json::from_slice(&fs.read(&dir.join(integrity::HASHES)).unwrap()).unwrap();
    assert!(!record.blake3.is_empty() && record.hashes.keys().eq(record.blake3.keys()), "both hashes of every file");
    assert!(changed_for_an_older_build(&*fs, &dir).is_empty());
    let page = |i: usize| format!("pages/{}.json", prj.pages[i].id);

    // Another program changes a page before the folder is read: both builds name it.
    rewrite(&*fs, &dir.join(page(0)));
    SEEN.lock().unwrap().remove(&(fs.id(), manifest.clone()));
    let loaded = store.load().unwrap();
    assert_eq!(loaded.changed, [page(0)]);
    assert_eq!(changed_for_an_older_build(&*fs, &dir), [page(0)]);

    // A commit of another page records the files as they are: the SHA-256 hash of the
    // page read changed, of the page written, and of the others kept from the record.
    let mut edited = loaded.project.clone();
    edited.pages[1].name.push_str(" (edited)");
    store.commit(&Changeset::between(Some(&loaded.project), &edited).unwrap()).unwrap();
    assert!(changed_for_an_older_build(&*fs, &dir).is_empty());
    assert!(store.load().unwrap().changed.is_empty());

    // A later change is the only one either build names.
    rewrite(&*fs, &dir.join(page(2)));
    assert_eq!(changed_for_an_older_build(&*fs, &dir), [page(2)]);
    assert_eq!(store.load().unwrap().changed, [page(2)]);

    // A record a build before wrote (SHA-256 only) is still compared.
    let mut old = record.clone();
    old.blake3.clear();
    fs.write(&dir.join(integrity::HASHES), serde_json::to_string(&old).unwrap().as_bytes()).unwrap();
    RECORDED.lock().unwrap().remove(&(fs.id(), dir.join(integrity::HASHES)));
    let changed = store.load().unwrap().changed;
    assert!(changed.contains(&page(0)) && changed.contains(&page(1)) && changed.contains(&page(2)), "{changed:?}");
}

#[test]
fn a_linked_library_file_whose_target_changes_is_found() {
    let memory = fsys::MemoryFs::shared();
    let fs: Fs = memory.clone();
    let manifest = PathBuf::from("/mem/linked/plant/Plant.oecproj");
    let dir = manifest.parent().unwrap().to_path_buf();
    let store = ProjectFolderStore::create_in(&fs, &manifest, &demo_project()).unwrap();
    let item = walk(&*fs, &dir.join(LIBRARY)).into_iter().find(|path| library::is_file(&rel_path(&dir, path))).unwrap();
    let rel = rel_path(&dir, &item);
    // The item is a link to a file elsewhere in the folder.
    let target = PathBuf::from("/mem/linked/plant/shared/item.json");
    fs.create_dir_all(target.parent().unwrap()).unwrap();
    fs.write(&target, &fs.read(&item).unwrap()).unwrap();
    fs.remove_file(&item).unwrap();
    memory.link(&item, &target).unwrap();
    assert!(store.load().unwrap().changed.is_empty(), "the link holds what the folder held");
    let stamp = SEEN.lock().unwrap()[&(fs.id(), manifest.clone())].stamps[&rel].clone();
    assert_eq!(stamp.len, fs.stat(&target).unwrap().len, "stamped as its target");
    // The shared file changes; the link in the folder does not.
    rewrite(&*fs, &target);
    assert_eq!(store.load().unwrap().changed, std::slice::from_ref(&rel));
    assert_ne!(SEEN.lock().unwrap()[&(fs.id(), manifest.clone())].stamps[&rel].hash, stamp.hash);
}

#[test]
fn a_project_folder_keeps_the_stamps_of_the_shared_table() {
    let memory = std::sync::Arc::new(fsys::MemoryFs::coarse());
    let fs: Fs = memory.clone();
    let manifest = PathBuf::from("/mem/stamped/plant/Plant.oecproj");
    let dir = manifest.parent().unwrap().to_path_buf();
    let store = ProjectFolderStore::create_in(&fs, &manifest, &demo_project()).unwrap();
    memory.advance(std::time::Duration::from_secs(10));
    store.load().unwrap();
    let seen = SEEN.lock().unwrap()[&(fs.id(), manifest.clone())].stamps.clone();
    // The files as a check of the shared stamps lists them: an unchanged folder reads none.
    let mut listed = vec![stamps::Listed { name: INDEX_FILE.into(), path: dir.join(INDEX_FILE), stat: fs.stat(&dir.join(INDEX_FILE)).unwrap() }];
    for top in ["pages", "data", LIBRARY] {
        listed.extend(walk_listed(&*fs, &dir.join(top)).into_iter().map(|(path, stat)| stamps::Listed { name: rel_path(&dir, &path), path, stat }).filter(|f| !f.name.starts_with(LIBRARY) || library::is_file(&f.name)));
    }
    assert_eq!(listed.len(), seen.len() - seen.values().filter(|s| s.hash.is_empty()).count());
    // A read wrote nothing, so its stamps have no time: the first check hashes every file to
    // the same hashes, the next reads none.
    assert!(seen.values().all(|s| s.taken.is_none()));
    let checked = stamps::check(&*fs, &listed, &seen, stamps::now(&*fs, &dir), &|_| true).unwrap();
    assert!(checked.iter().all(|(rel, stamp)| seen[rel].hash == stamp.hash && seen[rel].modified == stamp.modified));
    let reads = memory.reads();
    assert!(stamps::check(&*fs, &listed, &checked, stamps::now(&*fs, &dir), &|_| true).unwrap() == checked);
    assert_eq!(memory.reads(), reads, "nothing is read");
}

#[test]
fn reading_a_project_folder_writes_nothing_into_it() {
    let memory = fsys::MemoryFs::shared();
    let fs: Fs = memory.clone();
    let manifest = PathBuf::from("/mem/read-only/plant/Plant.oecproj");
    let store = ProjectFolderStore::create_in(&fs, &manifest, &demo_project()).unwrap();
    let writes = memory.writes();
    store.peek().unwrap();
    store.load().unwrap();
    hash_disk(&*fs, manifest.parent().unwrap(), &named_by(&*fs, &manifest));
    assert_eq!(memory.writes(), writes);
}

#[test]
fn a_commit_writes_a_linked_page_into_its_target() {
    let memory = fsys::MemoryFs::shared();
    let fs: Fs = memory.clone();
    let manifest = PathBuf::from("/mem/linked-page/plant/Plant.oecproj");
    let dir = manifest.parent().unwrap().to_path_buf();
    let prj = demo_project();
    let mut store = ProjectFolderStore::create_in(&fs, &manifest, &prj).unwrap();
    let path = dir.join(format!("pages/{}.json", prj.pages[0].id));
    let target = PathBuf::from("/mem/linked-page/plant/shared/page.json");
    fs.create_dir_all(target.parent().unwrap()).unwrap();
    fs.write(&target, &fs.read(&path).unwrap()).unwrap();
    fs.remove_file(&path).unwrap();
    memory.link(&path, &target).unwrap();
    let loaded = store.load().unwrap().project;
    let mut edited = loaded.clone();
    edited.pages[0].name.push_str(" (edited)");
    store.commit(&Changeset::between(Some(&loaded), &edited).unwrap()).unwrap();
    assert!(fs.list(path.parent().unwrap()).unwrap().into_iter().any(|e| e.path == path && e.stat.is_link), "the link stays");
    assert!(String::from_utf8(fs.read(&target).unwrap()).unwrap().contains("(edited)"));
    assert!(store.load().unwrap().project == edited);
}

#[test]
fn a_commit_leaves_a_linked_page_whose_target_is_gone_and_makes_no_target() {
    let memory = fsys::MemoryFs::shared();
    let fs: Fs = memory.clone();
    let manifest = PathBuf::from("/mem/gone-link/plant/Plant.oecproj");
    let dir = manifest.parent().unwrap().to_path_buf();
    let prj = demo_project();
    let mut store = ProjectFolderStore::create_in(&fs, &manifest, &prj).unwrap();
    let loaded = store.load().unwrap().project;
    // The target lies on a share that is not there now.
    let path = dir.join(format!("pages/{}.json", prj.pages[0].id));
    let target = PathBuf::from("/mem/gone-link/share/pages/page.json");
    fs.remove_file(&path).unwrap();
    memory.link(&path, &target).unwrap();
    let mut edited = loaded.clone();
    edited.pages[0].name.push_str(" (edited)");
    // The link is kept and counted as a file of another program, which refuses the commit as `ProjectStore` says.
    assert!(store.commit(&Changeset::between(Some(&loaded), &edited).unwrap()).is_err());
    assert_eq!(store.last.foreign, 1, "the linked page is kept");
    assert!(!fs.exists(Path::new("/mem/gone-link/share")), "no folder of the target is made");
    assert!(fs.list(path.parent().unwrap()).unwrap().into_iter().any(|e| e.path == path && e.stat.is_link), "the link stays");
}

#[test]
fn a_save_keeps_the_stamps_of_the_files_it_did_not_write() {
    let memory = fsys::MemoryFs::shared();
    let fs: Fs = memory.clone();
    let manifest = PathBuf::from("/mem/kept-stamps/plant/Plant.oecproj");
    let prj = demo_project();
    let store = ProjectFolderStore::create_in(&fs, &manifest, &prj).unwrap();
    let loaded = store.load().unwrap().project;
    let key = (fs.id(), manifest.clone());
    let before = SEEN.lock().unwrap()[&key].stamps.clone();
    let mut edited = loaded.clone();
    edited.pages[0].name.push_str(" (edited)");
    store.folder.save(&edited).unwrap();
    let after = SEEN.lock().unwrap()[&key].stamps.clone();
    let page = format!("pages/{}.json", prj.pages[0].id);
    assert!(after[&page].taken.is_some() && after[&page].hash != before[&page].hash, "the file written is stamped as written");
    assert!(after.iter().filter(|(rel, _)| **rel != page && before.contains_key(*rel)).all(|(rel, s)| before[rel] == *s), "the others keep theirs");
}

/// The demo with an item of each kind that a folder of layout 9 kept in its records.
fn with_further_kinds() -> Project {
    use crate::model::{forms::ReportForm, graphics, rules::RuleSet, ReportId};
    let mut prj = demo_project();
    prj.forms.reports.insert(ReportId::new("parts_list"), ReportForm { title: "Parts".into(), ..Default::default() });
    prj.electrical.rule_sets.push(RuleSet { name: "Plant rules".into(), ..Default::default() });
    prj.plot_table = Some(graphics::PlotTable { color_dependent: false, styles: vec![graphics::PlotStyle { name: "Thin".into(), color: None, weight: Some(0.18), screen: 100 }] });
    prj.languages.dictionary.insert("Motor".into(), BTreeMap::from([("de".to_string(), "Motor".to_string())]));
    prj
}

/// The library files of the kinds folder layout 10 added.
fn further_files(files: &BTreeMap<String, Vec<u8>>) -> Vec<&String> {
    files.keys().filter(|rel| ["report_form", "rule_set", "plot_style_table", "dictionary"].iter().any(|kind| rel.starts_with(&format!("library/general/{kind}")))).collect()
}

/// A folder of layout 9 of `prj` in `dir`: the forms of the report kinds, the rule sets, the plot
/// style table and the dictionary in their records. Returns its manifest and the files this layout
/// writes of `prj`.
fn layout_9_folder(dir: &Path, prj: &Project) -> (PathBuf, BTreeMap<String, Vec<u8>>) {
    let manifest = ProjectFolder::create(dir, prj).unwrap().manifest_path;
    let new = disk(dir);
    for rel in further_files(&new) {
        std::fs::remove_file(dir.join(rel)).unwrap();
    }
    let old = library::layout_9_files(prj);
    for name in ["data/forms.json", "data/electrical.json", "data/languages.json", storage::INDEX] {
        std::fs::write(dir.join(disk_name(name)), &old[name]).unwrap();
    }
    std::fs::write(&manifest, r#"{"layout": 9}"#).unwrap();
    (manifest, new)
}

#[test]
fn a_folder_of_layout_9_loads_and_its_first_save_or_commit_writes_the_library_files_of_layout_10() {
    use crate::store::ProjectStore;
    let prj = with_further_kinds();
    // A save moves the items into their library files.
    let dir = temp_dir("layout-9-save").join("plant");
    let (manifest, new) = layout_9_folder(&dir, &prj);
    assert_eq!(further_files(&new).len(), 5, "{:?}", further_files(&new));
    assert!(further_files(&disk(&dir)).is_empty());
    let folder = ProjectFolder::open(&manifest).unwrap();
    assert_eq!(folder.manifest.layout, 9);
    assert!(folder.load().unwrap().project == prj);
    folder.save(&prj).unwrap();
    assert_eq!(ProjectFolder::open(&manifest).unwrap().manifest.layout, FOLDER_LAYOUT);
    assert_eq!(json_files(&disk(&dir)), json_files(&new));
    assert!(ProjectFolder::open(&manifest).unwrap().load().unwrap().project == prj);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    // So does the first commit, as the editor and the command line make it.
    let dir = temp_dir("layout-9-commit").join("plant");
    let (manifest, new) = layout_9_folder(&dir, &prj);
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    assert!(base == prj);
    let stale = store.pages_stale(&base).unwrap();
    assert!(stale, "files of an older layout");
    let mut edited = base.clone();
    edited.pages[1].description = "Changed".into();
    let set = store.changes(Some(&base), &edited, stale).unwrap();
    store.commit(&set).unwrap();
    assert_eq!(ProjectFolder::open(&manifest).unwrap().manifest.layout, FOLDER_LAYOUT);
    let files = disk(&dir);
    let page = format!("pages/{}.json", edited.pages[1].id);
    for (rel, content) in json_files(&files) {
        assert!(*rel == page || new.get(rel) == Some(content), "{rel}");
    }
    assert!(json_files(&new).iter().all(|(rel, _)| files.contains_key(*rel)));
    assert!(store.load().unwrap().project == edited);
    // The last rule set removed takes its file and the order of the kind along.
    let mut fewer = edited.clone();
    fewer.electrical.rule_sets.clear();
    let set = store.changes(Some(&edited), &fewer, false).unwrap();
    store.commit(&set).unwrap();
    assert!(further_files(&disk(&dir)).iter().all(|rel| !rel.starts_with("library/general/rule_set")), "{:?}", further_files(&disk(&dir)));
    assert!(store.load().unwrap().project == fewer);
    // A commit of an edit elsewhere leaves the files of the items as they are.
    let before = disk(&dir);
    let mut later = fewer.clone();
    later.pages[1].description = "Later".into();
    let set = store.changes(Some(&fewer), &later, false).unwrap();
    store.commit(&set).unwrap();
    let after = disk(&dir);
    let page = format!("pages/{}.json", later.pages[1].id);
    assert!(json_files(&after).iter().filter(|(rel, _)| **rel != page).eq(json_files(&before).iter().filter(|(rel, _)| **rel != page)));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_folder_of_layout_9_whose_upgrade_stopped_reopens_after_a_commit_of_the_index_alone() {
    use crate::store::ProjectStore;
    let prj = with_further_kinds();
    let dir = temp_dir("layout-9-stopped").join("plant");
    let (manifest, _) = layout_9_folder(&dir, &prj);
    let old = library::layout_9_files(&prj);
    // The first commit after an edit of a rule set stops after the library files: the records and the index stay those of layout 9.
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    let mut edited = base.clone();
    edited.electrical.rule_sets[0].description = "Edited".into();
    let set = store.changes(Some(&base), &edited, true).unwrap();
    store.commit(&set).unwrap();
    for name in ["data/electrical.json", storage::INDEX] {
        std::fs::write(dir.join(disk_name(name)), &old[name]).unwrap();
    }
    // Reopened, the files win; the next commit writes every file.
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    assert_eq!(base.electrical.rule_sets, edited.electrical.rule_sets);
    assert!(store.pages_stale(&base).unwrap(), "an index without the version of the library files");
    // A commit of the index alone leaves the record of layout 9: the index does not claim it was written.
    let mut later = base.clone();
    later.marking.device_material = "OWN.MARK".into();
    let set = store.changes(Some(&base), &later, false).unwrap();
    assert!(!set.records.contains_key("data/electrical.json"));
    store.commit(&set).unwrap();
    assert_eq!(std::fs::read(dir.join("data/electrical.json")).unwrap(), old["data/electrical.json"]);
    let index = std::fs::read(dir.join(INDEX_FILE)).unwrap();
    assert_eq!(storage::index_library(&index).unwrap(), 0);
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let read = store.load().unwrap().project;
    assert!(read == later);
    // A commit of every file clears the record and marks the index.
    let set = store.changes(Some(&read), &read, store.pages_stale(&read).unwrap()).unwrap();
    store.commit(&set).unwrap();
    assert!(!std::str::from_utf8(&std::fs::read(dir.join("data/electrical.json")).unwrap()).unwrap().contains("rule_sets"));
    assert_eq!(storage::index_library(&std::fs::read(dir.join(INDEX_FILE)).unwrap()).unwrap(), library::INDEX_LIBRARY);
    let store = ProjectFolderStore::open(&manifest).unwrap();
    let read = store.load().unwrap().project;
    assert!(read == later);
    assert!(!store.pages_stale(&read).unwrap());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn the_gitattributes_of_a_folder_of_layout_9_gets_the_line_of_the_dictionary() {
    let prj = with_further_kinds();
    let dictionary = LATER_ATTRIBUTES.iter().find(|(layout, _)| *layout == 10).unwrap().1;
    let older = ATTRIBUTES.replace(&format!("{dictionary}\n"), "");
    assert_ne!(older, ATTRIBUTES);
    let dir = temp_dir("layout-9-attributes").join("plant");
    let (manifest, _) = layout_9_folder(&dir, &prj);
    std::fs::write(dir.join(".gitattributes"), &older).unwrap();
    let folder = ProjectFolder::open(&manifest).unwrap();
    folder.save(&folder.load().unwrap().project).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join(".gitattributes")).unwrap(), format!("{older}{dictionary}\n"));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    // So does the first commit, as the editor and the command line make it.
    use crate::store::ProjectStore;
    let dir = temp_dir("layout-9-attributes-commit").join("plant");
    let (manifest, _) = layout_9_folder(&dir, &prj);
    std::fs::write(dir.join(".gitattributes"), &older).unwrap();
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    let mut edited = base.clone();
    edited.pages[1].description = "Changed".into();
    let changes = store.changes(Some(&base), &edited, store.pages_stale(&base).unwrap()).unwrap();
    store.commit(&changes).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join(".gitattributes")).unwrap(), format!("{older}{dictionary}\n"));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn an_archive_of_a_folder_with_the_further_kinds_needs_archive_version_5() {
    // Builds of folder layout 9 read archives up to version 4, and would read this one without the items.
    const { assert!(archive::ARCHIVE_VERSION >= 5) };
    let base = temp_dir("layout-10-oecz");
    let prj = with_further_kinds();
    let folder = ProjectFolder::create(&base.join("plant"), &prj).unwrap();
    let bytes = folder.archive_with(&prj, &ArchiveOptions::default(), Vec::new()).unwrap();
    assert_eq!(archive::manifest(&bytes).unwrap().version, archive::ARCHIVE_VERSION);
    let names: Vec<String> = zip::read_zip(&bytes).unwrap().into_iter().map(|(n, _)| n).collect();
    for kind in ["report_form", "rule_set", "plot_style_table", "dictionary"] {
        assert!(names.iter().any(|n| n.starts_with(&format!("library/general/{kind}/"))), "{kind}");
    }
    assert!(archive::restore(&bytes).unwrap().0 == prj);
    let _ = std::fs::remove_dir_all(&base);
}

/// The demo with labeling schemes, which a folder of layout 10 kept in the marking settings of the index.
fn with_labeling_schemes() -> Project {
    use crate::model::marking::{Column, Scheme};
    let mut prj = demo_project();
    prj.marking.device_material = "OWN.MARK".into();
    prj.marking.schemes.push(Scheme { name: "Printer A".into(), columns: vec![Column::Text, Column::Count], ..Default::default() });
    prj.marking.schemes.push(Scheme { name: "Printer B".into(), separator: ",".into(), ..Default::default() });
    prj
}

/// The library files of the kind folder layout 11 added.
fn labeling_files(files: &BTreeMap<String, Vec<u8>>) -> Vec<&String> {
    files.keys().filter(|rel| rel.starts_with("library/general/labeling_scheme")).collect()
}

/// A folder of layout 10 of `prj` in `dir`: the labeling schemes in the marking settings of the
/// index. Returns its manifest and the files this layout writes of `prj`.
fn layout_10_folder(dir: &Path, prj: &Project) -> (PathBuf, BTreeMap<String, Vec<u8>>) {
    let manifest = ProjectFolder::create(dir, prj).unwrap().manifest_path;
    let new = disk(dir);
    for rel in labeling_files(&new) {
        std::fs::remove_file(dir.join(rel)).unwrap();
    }
    let old = library::layout_10_files(prj);
    std::fs::write(dir.join(disk_name(storage::INDEX)), &old[storage::INDEX]).unwrap();
    std::fs::write(&manifest, r#"{"layout": 10}"#).unwrap();
    (manifest, new)
}

#[test]
fn a_folder_of_layout_10_loads_and_its_first_save_or_commit_writes_the_library_files_of_layout_11() {
    use crate::store::ProjectStore;
    let prj = with_labeling_schemes();
    // A save moves the schemes into their library files.
    let dir = temp_dir("layout-10-save").join("plant");
    let (manifest, new) = layout_10_folder(&dir, &prj);
    assert_eq!(labeling_files(&new).len(), 3, "{:?}", labeling_files(&new));
    assert!(labeling_files(&disk(&dir)).is_empty());
    let folder = ProjectFolder::open(&manifest).unwrap();
    assert_eq!(folder.manifest.layout, 10);
    assert!(folder.load().unwrap().project == prj);
    folder.save(&prj).unwrap();
    assert_eq!(ProjectFolder::open(&manifest).unwrap().manifest.layout, FOLDER_LAYOUT);
    assert_eq!(json_files(&disk(&dir)), json_files(&new));
    assert!(ProjectFolder::open(&manifest).unwrap().load().unwrap().project == prj);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    // So does the first commit, as the editor and the command line make it.
    let dir = temp_dir("layout-10-commit").join("plant");
    let (manifest, new) = layout_10_folder(&dir, &prj);
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    assert!(base == prj);
    let stale = store.pages_stale(&base).unwrap();
    assert!(stale, "files of an older layout");
    let mut edited = base.clone();
    edited.pages[1].description = "Changed".into();
    let set = store.changes(Some(&base), &edited, stale).unwrap();
    store.commit(&set).unwrap();
    assert_eq!(ProjectFolder::open(&manifest).unwrap().manifest.layout, FOLDER_LAYOUT);
    let files = disk(&dir);
    let page = format!("pages/{}.json", edited.pages[1].id);
    for (rel, content) in json_files(&files) {
        assert!(*rel == page || new.get(rel) == Some(content), "{rel}");
    }
    assert!(json_files(&new).iter().all(|(rel, _)| files.contains_key(*rel)));
    assert!(store.load().unwrap().project == edited);
    // The last scheme removed takes its file and the order of the kind along.
    let mut fewer = edited.clone();
    fewer.marking.schemes.clear();
    let set = store.changes(Some(&edited), &fewer, false).unwrap();
    store.commit(&set).unwrap();
    assert!(labeling_files(&disk(&dir)).is_empty(), "{:?}", labeling_files(&disk(&dir)));
    assert!(store.load().unwrap().project == fewer);
    // A commit of an edit elsewhere leaves the files as they are.
    let before = disk(&dir);
    let mut later = fewer.clone();
    later.pages[1].description = "Later".into();
    let set = store.changes(Some(&fewer), &later, false).unwrap();
    store.commit(&set).unwrap();
    let after = disk(&dir);
    let page = format!("pages/{}.json", later.pages[1].id);
    assert!(json_files(&after).iter().filter(|(rel, _)| **rel != page).eq(json_files(&before).iter().filter(|(rel, _)| **rel != page)));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn the_gitattributes_of_a_folder_of_layout_10_gets_the_line_of_the_library_orders() {
    let prj = with_labeling_schemes();
    let orders = LATER_ATTRIBUTES.iter().find(|(layout, _)| *layout == 11).unwrap().1;
    assert_eq!(orders, "library/*/*.order.json merge=openecraft");
    let older = ATTRIBUTES.replace(&format!("{orders}\n"), "");
    assert_ne!(older, ATTRIBUTES);
    let dir = temp_dir("layout-10-attributes").join("plant");
    let (manifest, _) = layout_10_folder(&dir, &prj);
    std::fs::write(dir.join(".gitattributes"), &older).unwrap();
    let folder = ProjectFolder::open(&manifest).unwrap();
    folder.save(&folder.load().unwrap().project).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join(".gitattributes")).unwrap(), format!("{older}{orders}\n"));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    // So does the first commit, as the editor and the command line make it.
    use crate::store::ProjectStore;
    let dir = temp_dir("layout-10-attributes-commit").join("plant");
    let (manifest, _) = layout_10_folder(&dir, &prj);
    std::fs::write(dir.join(".gitattributes"), &older).unwrap();
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    let mut edited = base.clone();
    edited.pages[1].description = "Changed".into();
    let changes = store.changes(Some(&base), &edited, store.pages_stale(&base).unwrap()).unwrap();
    store.commit(&changes).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join(".gitattributes")).unwrap(), format!("{older}{orders}\n"));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_saved_folder_with_labeling_schemes_gives_the_same_files_under_a_second_save() {
    let prj = with_labeling_schemes();
    let dir = temp_dir("labeling-resave").join("plant");
    let manifest = ProjectFolder::create(&dir, &prj).unwrap().manifest_path;
    let first = disk(&dir);
    assert_eq!(labeling_files(&first).len(), 3);
    let folder = ProjectFolder::open(&manifest).unwrap();
    let read = folder.load().unwrap().project;
    assert!(read == prj);
    folder.save(&read).unwrap();
    assert_eq!(json_files(&disk(&dir)), json_files(&first));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn an_archive_of_a_folder_with_labeling_schemes_needs_archive_version_6() {
    // Builds of folder layout 10 read archives up to version 5, and would read this one without the schemes.
    const { assert!(archive::ARCHIVE_VERSION >= 6) };
    let base = temp_dir("layout-11-oecz");
    let prj = with_labeling_schemes();
    let folder = ProjectFolder::create(&base.join("plant"), &prj).unwrap();
    let bytes = folder.archive_with(&prj, &ArchiveOptions::default(), Vec::new()).unwrap();
    assert_eq!(archive::manifest(&bytes).unwrap().version, archive::ARCHIVE_VERSION);
    let names: Vec<String> = zip::read_zip(&bytes).unwrap().into_iter().map(|(n, _)| n).collect();
    assert!(names.iter().any(|n| n.starts_with("library/general/labeling_scheme/")), "{names:?}");
    assert!(archive::restore(&bytes).unwrap().0 == prj);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn page_types_need_folder_layout_12_and_archive_version_7() {
    // Builds of folder layout 11 read archives up to version 6, and would read both without the page types.
    const { assert!(FOLDER_LAYOUT >= 12 && archive::ARCHIVE_VERSION >= 7) };
    let base = temp_dir("layout-12");
    let dir = base.join("plant");
    let mut prj = demo_project();
    let manifest = ProjectFolder::create(&dir, &prj).unwrap().manifest_path;
    // A folder of layout 11 opens, and its next save raises it.
    std::fs::write(&manifest, r#"{"layout": 11}"#).unwrap();
    let folder = ProjectFolder::open(&manifest).unwrap();
    assert!(folder.load().unwrap().project == prj);
    prj.page_types.push(crate::model::page_types::PageType { key: "draft".into(), name: "Draft".into(), base: "schematic".into(), ..Default::default() });
    prj.pages[1].type_key = "draft".into();
    folder.save(&prj).unwrap();
    let folder = ProjectFolder::open(&manifest).unwrap();
    assert_eq!(folder.manifest.layout, FOLDER_LAYOUT);
    assert!(disk(&dir).keys().any(|rel| rel.starts_with("library/general/page_type/")));
    let read = folder.load().unwrap().project;
    assert_eq!((&read.page_types, read.pages[1].type_key.as_str()), (&prj.page_types, "draft"));
    let bytes = folder.archive_with(&read, &ArchiveOptions::default(), Vec::new()).unwrap();
    assert_eq!(archive::manifest(&bytes).unwrap().version, archive::ARCHIVE_VERSION);
    assert_eq!(archive::restore(&bytes).unwrap().0.page_types, prj.page_types);
    let _ = std::fs::remove_dir_all(&base);
}

/// The demo with two report definitions, which a folder of layout 12 kept in `data/forms.json`.
fn with_report_definitions() -> Project {
    use crate::model::forms::{Aggregate, ReportColumn, ReportDef, ReportRoot};
    let mut prj = demo_project();
    let col = |header: &'static str, format: &str| ReportColumn { header: header.into(), format: format.into(), ..Default::default() };
    prj.forms.report_defs.push(ReportDef { name: "page_names".into(), title: "Page names".into(), columns: vec![col("Page", "page.name")], ..Default::default() });
    prj.forms.report_defs.push(ReportDef {
        name: "parts_by_number".into(),
        root: ReportRoot::Device,
        groups: vec!["device.parts".into()],
        columns: vec![col("Part", "device.parts"), ReportColumn { aggregate: Some(Aggregate::Count), ..col("Qty", "device.parts") }],
        total: true,
        ..Default::default()
    });
    prj
}

/// The library files of the kind folder layout 13 added.
fn report_definition_files(files: &BTreeMap<String, Vec<u8>>) -> Vec<&String> {
    files.keys().filter(|rel| rel.starts_with("library/general/report_definition")).collect()
}

#[test]
fn the_check_settings_of_a_folder_of_layout_13_become_a_check_scheme_in_its_files() {
    // Builds of folder layout 13 read archives up to version 8, and would read both without the check schemes.
    const { assert!(FOLDER_LAYOUT >= 14 && archive::ARCHIVE_VERSION >= 9) };
    let base = temp_dir("layout-13-check-schemes");
    let dir = base.join("plant");
    let mut prj = demo_project();
    // The check settings as builds of layout 13 wrote them: checks switched off and message levels.
    prj.check_settings.disabled = vec!["cables".into()];
    prj.check_settings.levels.insert("devices.3f9a1c".into(), crate::model::checks::Level::Info);
    let manifest = ProjectFolder::create(&dir, &prj).unwrap().manifest_path;
    std::fs::write(&manifest, r#"{"layout": 13}"#).unwrap();
    let index = std::fs::read_to_string(dir.join(disk_name(storage::INDEX))).unwrap();
    assert!(index.contains("\"disabled\"") && !index.contains("\"schemes\""), "{index}");
    let folder = ProjectFolder::open(&manifest).unwrap();
    let read = folder.load().unwrap().project;
    let cs = &read.check_settings;
    assert_eq!((read.checks().scheme.unwrap().name.as_str(), read.checks().disabled_checks(), read.checks().level("devices.3f9a1c")), (crate::model::checks::OWN, vec!["cables".to_string()], Some(crate::model::checks::Level::Info)));
    assert!(cs.disabled.is_empty() && cs.levels.is_empty());
    assert!(!read.checks().is_enabled("cables"));
    // Its next save writes the scheme as a library file and raises the layout.
    folder.save(&read).unwrap();
    let folder = ProjectFolder::open(&manifest).unwrap();
    assert_eq!(folder.manifest.layout, FOLDER_LAYOUT);
    assert!(disk(&dir).keys().any(|rel| rel.starts_with("library/general/check_scheme/")), "{:?}", disk(&dir).keys().collect::<Vec<_>>());
    let again = folder.load().unwrap().project;
    assert_eq!(again.check_settings, read.check_settings);
    let bytes = folder.archive_with(&again, &ArchiveOptions::default(), Vec::new()).unwrap();
    assert_eq!(archive::manifest(&bytes).unwrap().version, archive::ARCHIVE_VERSION);
    assert_eq!(archive::restore(&bytes).unwrap().0.check_settings, read.check_settings);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_folder_that_named_its_check_scheme_by_its_name_opens_with_the_ids() {
    use crate::model::checks::CheckScheme;
    let base = temp_dir("check-scheme-names");
    let dir = base.join("plant");
    let mut prj = demo_project();
    let id = prj.check_settings.add(CheckScheme { name: "strict".into(), ..Default::default() });
    prj.check_settings.scheme_id = id.clone();
    prj.check_settings.set_enabled("cables", false);
    let manifest = ProjectFolder::create(&dir, &prj).unwrap().manifest_path;
    // As builds before the IDs wrote it (layouts 14 and 15): the index names the scheme, the item has no ID.
    let index = dir.join(disk_name(storage::INDEX));
    let text = std::fs::read_to_string(&index).unwrap();
    assert!(text.contains(&format!("\"scheme_id\": \"{id}\"")), "{text}");
    std::fs::write(&index, text.replace("\"scheme_id\":", "\"scheme\":").replace(&format!("\"{id}\""), "\"strict\"")).unwrap();
    let file = disk(&dir).into_keys().find(|rel| rel.starts_with("library/general/check_scheme/") && !rel.ends_with(".order.json")).unwrap();
    let mut envelope: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join(&file)).unwrap()).unwrap();
    envelope["item"].as_object_mut().unwrap().remove("id");
    std::fs::write(dir.join(&file), serde_json::to_vec_pretty(&envelope).unwrap()).unwrap();
    let read = ProjectFolder::open(&manifest).unwrap().load().unwrap().project;
    let cs = &read.check_settings;
    let active = read.checks().scheme.unwrap();
    assert_eq!((active.name.as_str(), active.id.as_str(), cs.scheme_id.as_str()), ("strict", envelope["id"].as_str().unwrap(), envelope["id"].as_str().unwrap()));
    assert!(cs.scheme_name.is_empty() && !read.checks().is_enabled("cables"), "nothing is lost");
    let _ = std::fs::remove_dir_all(&base);
}

/// A folder of layout 12 of `prj` in `dir`: the report definitions in `data/forms.json`.
/// Returns its manifest and the files this layout writes of `prj`.
fn layout_12_folder(dir: &Path, prj: &Project) -> (PathBuf, BTreeMap<String, Vec<u8>>) {
    let manifest = ProjectFolder::create(dir, prj).unwrap().manifest_path;
    let new = disk(dir);
    for rel in report_definition_files(&new) {
        std::fs::remove_file(dir.join(rel)).unwrap();
    }
    let old = library::layout_12_files(prj);
    for rel in [storage::INDEX, "data/forms.json"] {
        std::fs::write(dir.join(disk_name(rel)), &old[rel]).unwrap();
    }
    std::fs::write(&manifest, r#"{"layout": 12}"#).unwrap();
    (manifest, new)
}

#[test]
fn a_folder_of_layout_12_loads_and_its_first_save_or_commit_writes_the_files_of_the_report_definitions() {
    use crate::store::ProjectStore;
    let prj = with_report_definitions();
    // A save moves the definitions into their library files.
    let dir = temp_dir("layout-12-save").join("plant");
    let (manifest, new) = layout_12_folder(&dir, &prj);
    assert_eq!(report_definition_files(&new).len(), 3, "{:?}", report_definition_files(&new));
    assert!(report_definition_files(&disk(&dir)).is_empty());
    let folder = ProjectFolder::open(&manifest).unwrap();
    assert_eq!(folder.manifest.layout, 12);
    assert!(folder.load().unwrap().project == prj);
    folder.save(&prj).unwrap();
    assert_eq!(ProjectFolder::open(&manifest).unwrap().manifest.layout, FOLDER_LAYOUT);
    assert_eq!(json_files(&disk(&dir)), json_files(&new));
    assert!(ProjectFolder::open(&manifest).unwrap().load().unwrap().project == prj);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    // So does the first commit, as the editor and the command line make it.
    let dir = temp_dir("layout-12-commit").join("plant");
    let (manifest, new) = layout_12_folder(&dir, &prj);
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    assert!(base == prj);
    let stale = store.pages_stale(&base).unwrap();
    assert!(stale, "files of an older layout");
    let mut edited = base.clone();
    edited.pages[1].description = "Changed".into();
    let set = store.changes(Some(&base), &edited, stale).unwrap();
    store.commit(&set).unwrap();
    assert_eq!(ProjectFolder::open(&manifest).unwrap().manifest.layout, FOLDER_LAYOUT);
    let files = disk(&dir);
    let page = format!("pages/{}.json", edited.pages[1].id);
    for (rel, content) in json_files(&files) {
        assert!(*rel == page || new.get(rel) == Some(content), "{rel}");
    }
    assert!(json_files(&new).iter().all(|(rel, _)| files.contains_key(*rel)));
    assert!(store.load().unwrap().project == edited);
    // A renamed definition keeps its ID; the last one removed takes its file and the order along.
    let mut renamed = edited.clone();
    renamed.forms.report_defs[0].name = "sheet_names".into();
    renamed.sync_library_ids(&edited);
    let id = edited.library_id("report_definition", "page_names").to_string();
    let set = store.changes(Some(&edited), &renamed, false).unwrap();
    store.commit(&set).unwrap();
    let read = store.load().unwrap().project;
    assert!(read == renamed);
    assert_eq!(read.library_id("report_definition", "sheet_names"), id);
    let mut fewer = renamed.clone();
    fewer.forms.report_defs.clear();
    fewer.sync_library_ids(&renamed);
    let set = store.changes(Some(&renamed), &fewer, false).unwrap();
    store.commit(&set).unwrap();
    assert!(report_definition_files(&disk(&dir)).is_empty(), "{:?}", report_definition_files(&disk(&dir)));
    assert!(store.load().unwrap().project == fewer);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn an_index_that_is_not_complete_keeps_the_version_of_the_library_files_it_had() {
    let index = serde_json::to_vec(&serde_json::json!({ "layout": 6, "library": library::INDEX_LIBRARY, "pages": [], "project": {} })).unwrap();
    for before in [0, 1] {
        let written = index_as_written(storage::INDEX, &index, before, false).unwrap().unwrap();
        assert_eq!(storage::index_library(&written).unwrap(), before);
        assert!(index_as_written(storage::INDEX, &index, before, true).unwrap().is_none());
    }
    assert!(index_as_written(storage::INDEX, &index, library::INDEX_LIBRARY, false).unwrap().is_none());
}

#[test]
fn a_saved_folder_with_report_definitions_gives_the_same_files_under_a_second_save() {
    let prj = with_report_definitions();
    let dir = temp_dir("report-definitions-resave").join("plant");
    let manifest = ProjectFolder::create(&dir, &prj).unwrap().manifest_path;
    let first = disk(&dir);
    assert_eq!(report_definition_files(&first).len(), 3);
    let forms = String::from_utf8(first[&disk_name("data/forms.json")].clone()).unwrap_or_default();
    assert!(!forms.contains("report_defs"), "the definitions leave data/forms.json: {forms}");
    let folder = ProjectFolder::open(&manifest).unwrap();
    let read = folder.load().unwrap().project;
    assert!(read == prj);
    folder.save(&read).unwrap();
    assert_eq!(json_files(&disk(&dir)), json_files(&first));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn an_archive_of_a_folder_with_report_definitions_needs_archive_version_8() {
    // Builds of folder layout 12 read archives up to version 7, and would read this one without the definitions.
    const { assert!(archive::ARCHIVE_VERSION >= 8) };
    let base = temp_dir("layout-13-oecz");
    let prj = with_report_definitions();
    let folder = ProjectFolder::create(&base.join("plant"), &prj).unwrap();
    let bytes = folder.archive_with(&prj, &ArchiveOptions::default(), Vec::new()).unwrap();
    assert_eq!(archive::manifest(&bytes).unwrap().version, archive::ARCHIVE_VERSION);
    let names: Vec<String> = zip::read_zip(&bytes).unwrap().into_iter().map(|(n, _)| n).collect();
    assert!(names.iter().any(|n| n.starts_with("library/general/report_definition/")), "{names:?}");
    assert!(archive::restore(&bytes).unwrap().0 == prj);
    let _ = std::fs::remove_dir_all(&base);
}

/// `prj` with two view definitions, the kind folder layout 15 added.
fn with_view_definitions(mut prj: Project) -> Project {
    use crate::model::forms::{LevelKey, ReportRoot, ViewDef, ViewLevel};
    let was = prj.clone();
    prj.forms.view_defs.push(ViewDef { name: "devices_by_place".into(), title: "By place".into(), root: ReportRoot::Device, levels: vec![ViewLevel { by: LevelKey::Structure }], ..Default::default() });
    prj.forms.view_defs.push(ViewDef { name: "all_devices".into(), root: ReportRoot::Device, ..Default::default() });
    prj.sync_library_ids(&was);
    prj
}

/// The library files of the kind folder layout 15 added.
fn view_definition_files(files: &BTreeMap<String, Vec<u8>>) -> Vec<&String> {
    files.keys().filter(|rel| rel.starts_with("library/general/view_definition")).collect()
}

/// A folder of layout 14 of `prj` in `dir`, which has no view definitions: its files are those of
/// layout 15. Returns its manifest.
fn layout_14_folder(dir: &Path, prj: &Project) -> PathBuf {
    assert!(prj.forms.view_defs.is_empty());
    let manifest = ProjectFolder::create(dir, prj).unwrap().manifest_path;
    std::fs::write(&manifest, r#"{"layout": 14}"#).unwrap();
    manifest
}

#[test]
fn a_folder_of_layout_14_opens_and_its_first_save_or_commit_raises_the_layout() {
    use crate::store::ProjectStore;
    let prj = with_report_definitions();
    let with_views = with_view_definitions(prj.clone());
    let dir = temp_dir("layout-14-save").join("plant");
    let manifest = layout_14_folder(&dir, &prj);
    let before = disk(&dir);
    let folder = ProjectFolder::open(&manifest).unwrap();
    assert_eq!(folder.manifest.layout, 14);
    assert!(folder.load().unwrap().project == prj);
    folder.save(&prj).unwrap();
    assert_eq!(ProjectFolder::open(&manifest).unwrap().manifest.layout, FOLDER_LAYOUT);
    assert_eq!(json_files(&disk(&dir)), json_files(&before));
    ProjectFolder::open(&manifest).unwrap().save(&with_views).unwrap();
    assert_eq!(view_definition_files(&disk(&dir)).len(), 3, "{:?}", view_definition_files(&disk(&dir)));
    assert!(ProjectFolder::open(&manifest).unwrap().load().unwrap().project == with_views);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    // So does the first commit, here of the views themselves.
    let dir = temp_dir("layout-14-commit").join("plant");
    let manifest = layout_14_folder(&dir, &prj);
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    assert!(base == prj);
    let stale = store.pages_stale(&base).unwrap();
    assert!(stale, "files of an older layout");
    let set = store.changes(Some(&base), &with_views, stale).unwrap();
    store.commit(&set).unwrap();
    assert_eq!(ProjectFolder::open(&manifest).unwrap().manifest.layout, FOLDER_LAYOUT);
    assert_eq!(view_definition_files(&disk(&dir)).len(), 3);
    assert!(store.load().unwrap().project == with_views);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_renamed_view_definition_keeps_its_id() {
    use crate::store::ProjectStore;
    let prj = with_view_definitions(demo_project());
    let dir = temp_dir("view-definition-rename").join("plant");
    let manifest = ProjectFolder::create(&dir, &prj).unwrap().manifest_path;
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    let mut renamed = base.clone();
    renamed.forms.view_defs[0].name = "devices_by_site".into();
    renamed.sync_library_ids(&base);
    let set = store.changes(Some(&base), &renamed, false).unwrap();
    store.commit(&set).unwrap();
    let read = store.load().unwrap().project;
    assert!(read == renamed);
    let id = base.library_id("view_definition", "devices_by_place");
    assert!(crate::uuid::is_v7(&id), "{id}");
    assert_eq!(read.library_id("view_definition", "devices_by_site"), id);
    // The last one removed takes its file and the order along.
    let mut fewer = renamed.clone();
    fewer.forms.view_defs.clear();
    fewer.sync_library_ids(&renamed);
    let set = store.changes(Some(&renamed), &fewer, false).unwrap();
    store.commit(&set).unwrap();
    assert!(view_definition_files(&disk(&dir)).is_empty(), "{:?}", view_definition_files(&disk(&dir)));
    assert!(store.load().unwrap().project == fewer);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn an_archive_of_a_folder_with_view_definitions_needs_archive_version_10() {
    // Builds of folder layout 14 read archives up to version 9, and would read this one without the views.
    const { assert!(FOLDER_LAYOUT >= 15 && archive::ARCHIVE_VERSION >= 10) };
    let base = temp_dir("layout-15-oecz");
    let prj = with_view_definitions(demo_project());
    let folder = ProjectFolder::create(&base.join("plant"), &prj).unwrap();
    let bytes = folder.archive_with(&prj, &ArchiveOptions::default(), Vec::new()).unwrap();
    assert_eq!(archive::manifest(&bytes).unwrap().version, archive::ARCHIVE_VERSION);
    let names: Vec<String> = zip::read_zip(&bytes).unwrap().into_iter().map(|(n, _)| n).collect();
    assert!(names.iter().any(|n| n.starts_with("library/general/view_definition/")), "{names:?}");
    assert!(archive::restore(&bytes).unwrap().0 == prj);
    let _ = std::fs::remove_dir_all(&base);
}

/// `prj` with two revision styles, the kind folder layout 17 added, using the first by its ID.
fn with_revision_styles(mut prj: Project) -> Project {
    use crate::model::revision_style::{Change, Mark, Object, RevisionStyle};
    let was = prj.clone();
    let mut red = RevisionStyle::builtin();
    red.name = "Red wires".into();
    red.rules.get_mut(&Change::Added).unwrap().objects.insert(Object::Wire, Mark { color: Some([255, 0, 0]), ..Mark::default() });
    prj.revision_marking.styles.push(red);
    prj.revision_marking.styles.push(RevisionStyle { name: "Plain".into(), ..RevisionStyle::default() });
    prj.sync_library_ids(&was);
    let id = prj.library_id("revision_style", "Red wires");
    prj.choose_revision_style(&id).unwrap();
    prj
}

/// The library files of the kind folder layout 17 added.
fn revision_style_files(files: &BTreeMap<String, Vec<u8>>) -> Vec<&String> {
    files.keys().filter(|rel| rel.starts_with("library/general/revision_style")).collect()
}

#[test]
fn a_folder_of_layout_16_opens_and_its_first_save_or_commit_raises_the_layout() {
    use crate::store::ProjectStore;
    let prj = with_view_definitions(demo_project());
    let with_styles = with_revision_styles(prj.clone());
    for commit in [false, true] {
        let dir = temp_dir(if commit { "layout-16-commit" } else { "layout-16-save" }).join("plant");
        let manifest = ProjectFolder::create(&dir, &prj).unwrap().manifest_path;
        std::fs::write(&manifest, r#"{"layout": 16}"#).unwrap();
        let before = disk(&dir);
        assert_eq!(ProjectFolder::open(&manifest).unwrap().manifest.layout, 16);
        if commit {
            let mut store = ProjectFolderStore::open(&manifest).unwrap();
            let base = store.load().unwrap().project;
            assert!(base == prj);
            let stale = store.pages_stale(&base).unwrap();
            assert!(stale, "files of an older layout");
            let set = store.changes(Some(&base), &with_styles, stale).unwrap();
            store.commit(&set).unwrap();
        } else {
            let folder = ProjectFolder::open(&manifest).unwrap();
            assert!(folder.load().unwrap().project == prj);
            folder.save(&prj).unwrap();
            assert_eq!(json_files(&disk(&dir)), json_files(&before));
            ProjectFolder::open(&manifest).unwrap().save(&with_styles).unwrap();
        }
        assert_eq!(ProjectFolder::open(&manifest).unwrap().manifest.layout, FOLDER_LAYOUT);
        assert_eq!(revision_style_files(&disk(&dir)).len(), 3, "{:?}", revision_style_files(&disk(&dir)));
        assert!(ProjectFolder::open(&manifest).unwrap().load().unwrap().project == with_styles);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}

#[test]
fn a_revision_style_and_the_choice_of_it_survive_save_rename_and_reload() {
    use crate::store::ProjectStore;
    let prj = with_revision_styles(demo_project());
    let id = prj.library_id("revision_style", "Red wires");
    assert!(crate::uuid::is_v7(&id), "{id}");
    let dir = temp_dir("revision-style-rename").join("plant");
    let manifest = ProjectFolder::create(&dir, &prj).unwrap().manifest_path;
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    assert!(base == prj);
    assert_eq!(*base.revision_style(), prj.revision_marking.styles[0]);
    // A rename keeps the ID, and so the choice.
    let mut renamed = base.clone();
    renamed.revision_marking.styles[0].name = "Red".into();
    renamed.sync_library_ids(&base);
    let set = store.changes(Some(&base), &renamed, false).unwrap();
    store.commit(&set).unwrap();
    let read = ProjectFolderStore::open(&manifest).unwrap().load().unwrap().project;
    assert!(read == renamed);
    assert_eq!(read.library_id("revision_style", "Red"), id);
    assert_eq!(read.revision_marking.style, id);
    assert_eq!(read.revision_style().name, "Red");
    // The single project file holds them too.
    let single: Project = serde_json::from_slice(&serde_json::to_vec(&read).unwrap()).unwrap();
    assert_eq!(single.revision_marking, read.revision_marking);
    // The last one removed takes its file and the order along; the project falls back to the built-in style.
    let mut fewer = renamed.clone();
    fewer.revision_marking.styles.clear();
    fewer.sync_library_ids(&renamed);
    let set = store.changes(Some(&renamed), &fewer, false).unwrap();
    store.commit(&set).unwrap();
    assert!(revision_style_files(&disk(&dir)).is_empty(), "{:?}", revision_style_files(&disk(&dir)));
    let read = store.load().unwrap().project;
    assert!(read == fewer);
    assert_eq!(*read.revision_style(), crate::model::revision_style::RevisionStyle::builtin());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn an_archive_of_a_folder_with_revision_styles_needs_archive_version_12() {
    // Builds of folder layout 16 read archives up to version 11, and would read this one without the styles.
    const { assert!(FOLDER_LAYOUT >= 17 && archive::ARCHIVE_VERSION >= 12) };
    let base = temp_dir("layout-17-oecz");
    let prj = with_revision_styles(demo_project());
    let folder = ProjectFolder::create(&base.join("plant"), &prj).unwrap();
    let bytes = folder.archive_with(&prj, &ArchiveOptions::default(), Vec::new()).unwrap();
    assert_eq!(archive::manifest(&bytes).unwrap().version, archive::ARCHIVE_VERSION);
    let names: Vec<String> = zip::read_zip(&bytes).unwrap().into_iter().map(|(n, _)| n).collect();
    assert!(names.iter().any(|n| n.starts_with("library/general/revision_style/")), "{names:?}");
    assert!(archive::restore(&bytes).unwrap().0 == prj);
    let _ = std::fs::remove_dir_all(&base);
}

/// `prj` with an import scheme and an export profile, the kinds folder layout 20 added.
fn with_interchange(mut prj: Project) -> Project {
    use crate::model::integration::{ColumnMap, ExportProfile, ImportScheme};
    let was = prj.clone();
    prj.integration.import_schemes.push(ImportScheme { name: "ERP".into(), system: "erp".into(), key: ColumnMap { column: "Tag".into(), convert: "upper(trim(value))".into() }, ..ImportScheme::default() });
    prj.integration.export_profiles.push(ExportProfile { name: "For ERP".into(), exporter: "device_list".into(), ..ExportProfile::default() });
    prj.sync_library_ids(&was);
    prj
}

/// The library files of the kinds folder layout 20 added.
fn interchange_files(files: &BTreeMap<String, Vec<u8>>) -> Vec<&String> {
    files.keys().filter(|rel| rel.starts_with("library/general/import_scheme") || rel.starts_with("library/general/export_profile")).collect()
}

#[test]
fn a_folder_of_layout_19_with_schemes_in_its_index_opens_and_its_next_save_moves_them() {
    let prj = with_interchange(demo_project());
    let dir = temp_dir("layout-19").join("plant");
    let manifest = ProjectFolder::create(&dir, &prj).unwrap().manifest_path;
    assert_eq!(interchange_files(&disk(&dir)).len(), 4, "{:?}", interchange_files(&disk(&dir)));
    // As layout 19 wrote it: the scheme and the profile in the integration of the index, no files, no IDs.
    for rel in interchange_files(&disk(&dir)) {
        std::fs::remove_file(dir.join(rel)).unwrap();
    }
    let index_path = dir.join(INDEX_FILE);
    let mut index: serde_json::Value = serde_json::from_slice(&std::fs::read(&index_path).unwrap()).unwrap();
    index["project"]["integration"] = serde_json::to_value(&prj.integration).unwrap();
    for at in ["/project/library_ids", "/library_ids"] {
        if let Some(ids) = index.pointer_mut(at).and_then(serde_json::Value::as_object_mut) {
            ids.remove("import_scheme");
            ids.remove("export_profile");
        }
    }
    std::fs::write(&index_path, serde_json::to_vec_pretty(&index).unwrap()).unwrap();
    std::fs::write(&manifest, r#"{"layout": 19}"#).unwrap();
    let folder = ProjectFolder::open(&manifest).unwrap();
    assert_eq!(folder.manifest.layout, 19);
    let read = folder.load().unwrap().project;
    assert_eq!(read.integration, prj.integration);
    folder.save(&read).unwrap();
    assert_eq!(ProjectFolder::open(&manifest).unwrap().manifest.layout, FOLDER_LAYOUT);
    assert_eq!(interchange_files(&disk(&dir)).len(), 4, "{:?}", interchange_files(&disk(&dir)));
    let index: serde_json::Value = serde_json::from_slice(&std::fs::read(&index_path).unwrap()).unwrap();
    assert!(index["project"]["integration"].get("import_schemes").is_none(), "{}", index["project"]["integration"]);
    assert_eq!(ProjectFolder::open(&manifest).unwrap().load().unwrap().project.integration, prj.integration);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn an_archive_of_a_folder_with_import_schemes_needs_archive_version_15() {
    // Builds of folder layout 19 read archives up to version 14, and would read this one without the schemes.
    const { assert!(FOLDER_LAYOUT >= 20 && archive::ARCHIVE_VERSION >= 15) };
    let base = temp_dir("layout-20-oecz");
    let prj = with_interchange(demo_project());
    let folder = ProjectFolder::create(&base.join("plant"), &prj).unwrap();
    let bytes = folder.archive_with(&prj, &ArchiveOptions::default(), Vec::new()).unwrap();
    assert_eq!(archive::manifest(&bytes).unwrap().version, archive::ARCHIVE_VERSION);
    let names: Vec<String> = zip::read_zip(&bytes).unwrap().into_iter().map(|(n, _)| n).collect();
    assert!(names.iter().any(|n| n.starts_with("library/general/import_scheme/")), "{names:?}");
    assert!(names.iter().any(|n| n.starts_with("library/general/export_profile/")), "{names:?}");
    assert!(archive::restore(&bytes).unwrap().0 == prj);
    let _ = std::fs::remove_dir_all(&base);
}

/// The hash of the `item` of every library file of the folder at `dir`, by kind and key.
fn item_hashes(fs: &Fs, files: &[PathBuf], dir: &Path) -> BTreeMap<(String, String), (String, String)> {
    let mut out = BTreeMap::new();
    for path in files {
        let rel = rel_path(dir, path);
        if !library::is_file(&rel) || rel.ends_with(".order.json") {
            continue;
        }
        let file: serde_json::Value = serde_json::from_slice(&fs.read(path).unwrap()).unwrap();
        let key = (file["kind"].as_str().unwrap().to_string(), file["key"].as_str().unwrap().to_string());
        out.insert(key, (file["id"].as_str().unwrap().to_string(), library::item_hash(&file["item"])));
    }
    out
}

#[test]
fn the_hash_of_every_item_of_every_example_is_that_of_the_item_of_its_file_and_a_repeated_save_keeps_it() {
    for example in crate::sample::EXAMPLES {
        let memory = fsys::MemoryFs::shared();
        let mem: Fs = memory.clone();
        let dir = PathBuf::from(format!("/mem/hashes/{}", example.key));
        let prj = (example.build)();
        let folder = ProjectFolder::create_in(&mem, &dir, &prj).unwrap();
        let loaded = folder.load().unwrap().project;
        let written = item_hashes(&mem, &memory.files(), &dir);
        let all = library::items(&loaded).unwrap();
        assert!(all.skipped.is_empty(), "{}: {:?}", example.key, all.skipped);
        let listed: BTreeMap<(String, String), (String, String)> = all.items.into_iter().map(|i| ((i.kind, i.key), (i.id, i.hash))).collect();
        assert!(!listed.is_empty(), "{}", example.key);
        assert_eq!(listed, written, "{}", example.key);
        // Saved again, no file and no hash changes.
        assert_eq!(folder.save(&loaded).unwrap().changed, 0, "{}", example.key);
        assert_eq!(item_hashes(&mem, &memory.files(), &dir), written, "{}", example.key);
        let again = folder.load().unwrap().project;
        assert_eq!(library::items(&again).unwrap(), library::items(&loaded).unwrap(), "{}", example.key);
    }
}

#[test]
fn a_folder_is_read_from_its_files_as_a_commit_holds_them() {
    let dir = temp_dir("read-files");
    let prj = with_document();
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    let mut files = BTreeMap::new();
    for path in walk(&*folder.fs, &dir) {
        files.insert(rel_path(&dir, &path), std::fs::read(&path).unwrap());
    }
    let manifest = files.keys().find(|rel| rel.ends_with(".oecproj")).unwrap().clone();
    let read = read_files(&manifest, &files).unwrap();
    assert_eq!(read.pages.len(), prj.pages.len());
    assert_eq!(read.pages.last().and_then(|p| p.graphics().document()).map(|d| d.name.as_str()), Some("sheet.pdf"));
    // The manifest named as the session has it, whatever its case.
    let upper = manifest.replace(".oecproj", ".OECPROJ");
    let content = files.remove(&manifest).unwrap();
    assert!(read_files(&manifest, &files).unwrap_err().contains(&manifest), "no manifest");
    files.insert(upper.clone(), content);
    assert_eq!(read_files(&upper, &files).unwrap().pages.len(), prj.pages.len());
    // A split project, by its index.
    let index = dir.join("split").join("plant.oecp");
    split_folder::save(&index, &prj).unwrap();
    let root = index.parent().unwrap();
    let files: BTreeMap<String, Vec<u8>> = walk(&*fsys::native(), root).into_iter().map(|path| (rel_path(root, &path), std::fs::read(&path).unwrap())).collect();
    let read = read_files("plant.oecp", &files).unwrap();
    assert_eq!(read.pages.len(), prj.pages.len());
    // What a save changes in it, put over the files.
    let mut next = read.clone();
    next.pages[0].description = "Saved over".into();
    let mut now = files.clone();
    for (name, content) in saved_over("plant.oecp", &files, &next).unwrap() {
        match content {
            Some(content) => _ = now.insert(name, content),
            None => _ = now.remove(&name),
        }
    }
    let saved = read_files("plant.oecp", &now).unwrap();
    assert_eq!((saved.pages[0].description.as_str(), saved.pages.len()), ("Saved over", prj.pages.len()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A folder in memory hosted under the lease of a share by session 1, with the clock of the lease.
fn leased_folder(name: &str) -> (Fs, PathBuf, ProjectFolderStore, std::sync::Arc<std::sync::atomic::AtomicU64>) {
    leased_folder_in(fsys::MemoryFs::shared(), name)
}

/// [`leased_folder`] on the file system `fs`.
fn leased_folder_in(fs: Fs, name: &str) -> (Fs, PathBuf, ProjectFolderStore, std::sync::Arc<std::sync::atomic::AtomicU64>) {
    use super::super::lease;
    let manifest = PathBuf::from(format!("/share/{name}/plant/Plant.oecproj"));
    let mut store = ProjectFolderStore::create_in(&fs, &manifest, &demo_project()).unwrap();
    let dir = manifest.parent().unwrap().to_path_buf();
    let lease::Claim::Host(lease) = lease::claim(fs.clone(), &dir, lease::SessionFile::default(), 0, lease::Times::default()).unwrap() else { panic!("hosts") };
    let clock = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(1_000));
    let time = clock.clone();
    store.stage_under(lease::Held::with_clock(lease, move || time.load(std::sync::atomic::Ordering::Relaxed)));
    (fs, dir, store, clock)
}

fn renamed(store: &mut ProjectFolderStore, name: &str) -> Result<Saved, String> {
    let loaded = store.load().unwrap().project;
    let mut edited = loaded.clone();
    edited.pages[0].name = name.into();
    store.commit_folded(&Changeset::between(Some(&loaded), &edited).unwrap(), Some(7), &fold::Retry::default(), None).map_err(|s| s.error)
}

fn first_page_name(fs: &Fs, dir: &Path) -> String {
    let manifest = walk(&**fs, dir).into_iter().find(|p| is_manifest(p)).unwrap();
    ProjectFolder::open_in(fs, &manifest).unwrap().peek().unwrap().project.pages[0].name.clone()
}

#[test]
fn a_commit_under_a_lease_is_staged_in_its_fence_and_stops_after_a_takeover() {
    use super::super::lease;
    let (fs, dir, mut store, clock) = leased_folder("staged");
    renamed(&mut store, "Staged").unwrap();
    assert_eq!(first_page_name(&fs, &dir), "Staged");
    let fence = lease::fence(&dir, 1);
    assert!(fs.is_dir(&fence) && fs.list(&fence).unwrap().is_empty(), "staged in the fence, which stays");
    assert!(!fs.exists(&dir.join(fold::STAGED)));
    assert!(walk(&*fs, &dir).iter().all(|p| !p.to_string_lossy().ends_with(".tmp")), "nothing written beside its place");
    // Another program takes over (this host's heartbeat stopped): this one writes nothing more.
    let lease::Claim::Host(_) = lease::claim(fs.clone(), &dir, lease::SessionFile::default(), 10 * 60_000, lease::Times::default()).unwrap() else { panic!("takes over") };
    clock.store(2_000, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(renamed(&mut store, "Too late").unwrap_err(), lease::LeaseError::Lost { by: 2 }.to_string());
    assert_eq!(first_page_name(&fs, &dir), "Staged");
    assert!(!fs.exists(&fence), "no fence is made again");
}

#[test]
fn a_host_whose_renewal_is_older_than_half_the_lease_starts_no_save() {
    use super::super::lease;
    let (fs, dir, mut store, clock) = leased_folder("stale-renewal");
    let half = lease::Times::default().lease / 2;
    clock.store(half, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(renamed(&mut store, "Late").unwrap_err(), lease::LeaseError::Stale.to_string());
    assert_ne!(first_page_name(&fs, &dir), "Late");
    assert!(!fs.exists(&dir.join(fold::STAGED)) && fs.list(&lease::fence(&dir, 1)).unwrap().is_empty(), "nothing begun");
    // Renewed, it saves again.
    assert!(store.lease().unwrap().renew_if_due(0).unwrap());
    renamed(&mut store, "Renewed").unwrap();
    assert_eq!(first_page_name(&fs, &dir), "Renewed");
}

/// A memory file system that records the files it writes. While `fault` is 1 the write of a page
/// is refused, while it is 2 it panics, while it is 3 there is no write access.
#[derive(Debug)]
struct Recording {
    fs: Fs,
    written: std::sync::Mutex<Vec<PathBuf>>,
    fault: std::sync::atomic::AtomicU8,
}

impl Recording {
    fn shared() -> Arc<Recording> {
        Arc::new(Recording { fs: fsys::MemoryFs::shared(), written: Default::default(), fault: Default::default() })
    }

    /// Records the write of `path`, or fails it: a new temporary file is one too.
    fn note(&self, path: &Path) -> std::io::Result<()> {
        self.access()?;
        if path.components().any(|part| part.as_os_str() == "pages") {
            match self.fault.load(std::sync::atomic::Ordering::Relaxed) {
                0 => {}
                1 => return Err(std::io::Error::new(std::io::ErrorKind::StorageFull, "disk full")),
                _ => panic!("the write of a page panics"),
            }
        }
        self.written.lock().unwrap().push(path.to_path_buf());
        Ok(())
    }
}

impl Recording {
    fn access(&self) -> std::io::Result<()> {
        if self.fault.load(std::sync::atomic::Ordering::Relaxed) == 3 { Err(std::io::ErrorKind::PermissionDenied.into()) } else { Ok(()) }
    }
}

impl FileSystem for Recording {
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        self.fs.read(path)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        self.note(path)?;
        self.fs.write(path, bytes)
    }
    fn create_new(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        self.note(path)?;
        self.fs.create_new(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        self.fs.rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> std::io::Result<()> {
        self.fs.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> std::io::Result<()> {
        self.fs.remove_dir(path)
    }
    fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
        self.access()?;
        self.fs.create_dir_all(path)
    }
    fn list(&self, dir: &Path) -> std::io::Result<Vec<fsys::Entry>> {
        self.fs.list(dir)
    }
    fn stat(&self, path: &Path) -> std::io::Result<Stat> {
        self.fs.stat(path)
    }
    fn flush(&self, path: &Path) -> std::io::Result<()> {
        self.fs.flush(path)
    }
    fn canonicalize(&self, path: &Path) -> std::io::Result<PathBuf> {
        self.fs.canonicalize(path)
    }
    fn id(&self) -> u64 {
        self.fs.id()
    }
    fn link_target(&self, path: &Path) -> Option<PathBuf> {
        self.fs.link_target(path)
    }
}

/// The original of an older project beside which nothing can be written: the reason in plain words, no half copy, the
/// original as it was.
#[test]
fn an_original_that_cannot_be_kept_says_why_and_leaves_nothing() {
    let recording = Recording::shared();
    let mem: &dyn FileSystem = &*recording.fs;
    let (file, manifest) = (PathBuf::from("/share/old.oec"), PathBuf::from("/share/plant/Plant.oecproj"));
    let fs: Fs = recording.clone();
    ProjectFolder::create_at_in(&fs, &manifest, &demo_project()).unwrap();
    mem.write(&file, old_json(2).as_bytes()).unwrap();
    let contents = || walk(mem, Path::new("/share")).into_iter().map(|p| (mem.read(&p).unwrap_or_default(), p)).collect::<Vec<_>>();
    let before = contents();
    let conv = Conversion { from: 2.into(), steps: Vec::new(), notes: Vec::new() };
    let keep_file = || archive::backup_original_in(&*recording, &file, old_json(2).as_bytes(), &conv);
    for (fault, why) in [(3, "There is no write access to the folder"), (1, "the disk is full")] {
        recording.fault.store(fault, std::sync::atomic::Ordering::Relaxed);
        let error = keep_original_in(&*recording, &manifest, 2.into()).unwrap_err();
        assert!(error.contains(why), "{error}");
        if fault == 3 {
            assert!(keep_file().unwrap_err().contains(why));
        }
        assert_eq!(contents(), before, "{why}");
        assert!(!mem.exists(Path::new("/share/plant.format2.bak")), "{why}: no half copy");
    }
    recording.fault.store(0, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(keep_file().unwrap(), Some("/share/old.oec.format2.bak".into()));
    assert!(mem.is_file(&keep_original_in(&*recording, &manifest, 2.into()).unwrap().join(INDEX_FILE)));
}

#[test]
fn a_commit_that_renames_the_project_renames_it_in_the_manifest() {
    let fs: Fs = fsys::MemoryFs::shared();
    let manifest = PathBuf::from("/renamed/Plant.oecproj");
    let mut store = ProjectFolderStore::create_in(&fs, &manifest, &demo_project()).unwrap();
    let loaded = store.load().unwrap().project;
    let before = ProjectFolder::open_in(&fs, &manifest).unwrap().manifest;
    let mut edited = loaded.clone();
    edited.info.name = "Renamed".into();
    store.commit(&Changeset::between(Some(&loaded), &edited).unwrap()).unwrap();
    let after = ProjectFolder::open_in(&fs, &manifest).unwrap().manifest;
    assert_eq!(after, Manifest { name: "Renamed".into(), ..before });
    // Saved whole, the folder is the same.
    assert_eq!(ProjectFolder::open_in(&fs, &manifest).unwrap().save(&store.load().unwrap().project).unwrap().changed, 0);
}

#[test]
fn a_commit_under_a_lease_writes_its_backup_and_manifest_in_the_fence_only() {
    let recording = Recording::shared();
    let (fs, dir, mut store, _clock) = leased_folder_in(recording.clone(), "fenced-manifest");
    let _ = fs.remove_file(&dir.join(BACKUP));
    let loaded = store.load().unwrap().project;
    // The first commit of the day takes the backup, and a manifest of an older file format is brought up to date.
    let manifest = walk(&*fs, &dir).into_iter().find(|p| is_manifest(p)).unwrap();
    let mut old: serde_json::Value = serde_json::from_slice(&fs.read(&manifest).unwrap()).unwrap();
    old["format"] = 11.into();
    fs.write(&manifest, old.to_string().as_bytes()).unwrap();
    recording.written.lock().unwrap().clear();
    let mut standards = loaded.clone();
    standards.standards.libraries.entry("iec".into()).or_default().plot_frame.push(crate::frame::PlotFrame { name: "Client".into(), ..Default::default() });
    standards.standards.order = vec!["iec".into()];
    standards.info.name = "Renamed".into();
    store.commit_folded(&crate::store::Changeset::between(Some(&loaded), &standards).unwrap(), Some(3), &fold::Retry::default(), None).unwrap();
    assert_eq!(ProjectFolder::open_in(&fs, &manifest).unwrap().manifest.format, crate::model::FORMAT);
    assert!(fs.is_file(&dir.join(BACKUP)), "the backup of the day");
    let written = std::mem::take(&mut *recording.written.lock().unwrap());
    assert!(!written.is_empty());
    let outside: Vec<&PathBuf> = written.iter().filter(|p| !p.starts_with(dir.join(fold::DIR))).collect();
    assert!(outside.is_empty(), "written outside the fence: {outside:?}");
}

#[test]
fn a_commit_that_fails_or_panics_leaves_the_files_seen_as_they_were() {
    use std::sync::atomic::Ordering;
    for fault in [1, 2] {
        let recording = Recording::shared();
        let (fs, twin): (Fs, Fs) = (recording.clone(), fsys::MemoryFs::shared());
        let manifest = PathBuf::from("/flaky/Plant.oecproj");
        let prj = with_document();
        let open = |fs: &Fs| {
            let folder = ProjectFolder::create_at_in(fs, &manifest, &prj).unwrap();
            folder.load().unwrap();
            folder
        };
        let (folder, twin_folder) = (open(&fs), open(&twin));
        let seen = || Arc::as_ptr(&SEEN.lock().unwrap()[&folder.key()]);
        let before = (seen(), folder.step().before.folded());
        let mut edited = prj.clone();
        edited.pages[0].description = "Edited".into();
        edited.pages.remove(1);
        let changes = Changeset::between(Some(&prj), &edited).unwrap();
        assert!(!changes.removed.is_empty() && !changes.pages.is_empty());
        recording.fault.store(fault, Ordering::Relaxed);
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| folder.commit(&changes)));
        assert!(failed.map_or(fault == 2, |result| result.is_err()));
        recording.fault.store(0, Ordering::Relaxed);
        assert!((seen(), folder.step().before.folded()) == before, "{fault}: nothing of the step is seen");
        // The same commit again takes nothing for another program's and writes what a folder without the failure holds.
        let (ours, theirs) = (folder.commit(&changes).unwrap(), twin_folder.commit(&changes).unwrap());
        assert_eq!((ours.foreign, ours.changed), (0, theirs.changed), "{fault}");
        assert_eq!(seen(), before.0, "{fault}: changed in place, not copied");
        let files = |fs: &Fs| -> Vec<(PathBuf, Vec<u8>)> {
            walk(&**fs, Path::new("/flaky")).into_iter().filter(|p| !p.ends_with(BACKUP) && !is_manifest(p)).map(|p| (p.clone(), fs.read(&p).unwrap())).collect()
        };
        assert!(files(&fs) == files(&twin), "{fault}: the same files, the record of the hashes too");
    }
}

#[test]
fn a_new_host_removes_the_fences_and_sessions_of_the_hosts_before_after_its_first_commit() {
    use super::super::lease;
    let (fs, dir, _store, _clock) = leased_folder("clean");
    // Session 1 left a staged file in its fence.
    fs.write(&lease::fence(&dir, 1).join("w0"), b"left").unwrap();
    let manifest = walk(&*fs, &dir).into_iter().find(|p| is_manifest(p)).unwrap();
    let mut store = ProjectFolderStore::open_in(&fs, &manifest).unwrap();
    let lease::Claim::Host(taken) = lease::claim(fs.clone(), &dir, lease::SessionFile::default(), 10 * 60_000, lease::Times::default()).unwrap() else { panic!("takes over") };
    store.stage_under(lease::Held::with_clock(taken, || 10 * 60_000 + 1_000));
    assert!(fs.is_dir(&dir.join(".save/stale/1")));
    renamed(&mut store, "Cleaned").unwrap();
    assert_eq!(first_page_name(&fs, &dir), "Cleaned");
    assert!(!fs.exists(&dir.join(".save/stale")), "the fence of session 1 goes");
    assert_eq!(lease::numbers(&*fs, &dir).unwrap(), [2], "and its session file");
    assert!(fs.is_dir(&lease::fence(&dir, 2)));
}

/// A memory file system whose renames fail once `renames_left` is used up (a crash in the
/// middle of a step).
#[derive(Debug)]
struct Crashing {
    fs: Fs,
    renames_left: std::sync::Mutex<Option<usize>>,
    /// The files another program writes in the middle of a save: once the folder of the models is made.
    meanwhile: std::sync::Mutex<Vec<(PathBuf, Vec<u8>)>>,
    /// The files another program writes in its turn, which it has when a save asks for the turn first.
    in_turn: std::sync::Mutex<Vec<(PathBuf, Vec<u8>)>>,
}

impl FileSystem for Crashing {
    fn try_hold(&self, path: &Path) -> std::io::Result<Option<Box<dyn Send>>> {
        let theirs = if path.ends_with(fold::TURN) { std::mem::take(&mut *self.in_turn.lock().unwrap()) } else { Vec::new() };
        for (file, bytes) in &theirs {
            self.fs.write(file, bytes)?;
        }
        if theirs.is_empty() { self.fs.try_hold(path) } else { Ok(None) }
    }
    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        self.fs.read(path)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        self.fs.write(path, bytes)
    }
    fn create_new(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        self.fs.create_new(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
        if let Some(left) = self.renames_left.lock().unwrap().as_mut() {
            if *left == 0 {
                return Err(std::io::Error::other("the program was killed"));
            }
            *left -= 1;
        }
        self.fs.rename(from, to)
    }
    fn remove_file(&self, path: &Path) -> std::io::Result<()> {
        self.fs.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> std::io::Result<()> {
        self.fs.remove_dir(path)
    }
    fn create_dir_all(&self, path: &Path) -> std::io::Result<()> {
        if path.ends_with(MODELS) {
            for (file, bytes) in std::mem::take(&mut *self.meanwhile.lock().unwrap()) {
                self.fs.write(&file, &bytes)?;
            }
        }
        self.fs.create_dir_all(path)
    }
    fn list(&self, dir: &Path) -> std::io::Result<Vec<fsys::Entry>> {
        self.fs.list(dir)
    }
    fn stat(&self, path: &Path) -> std::io::Result<Stat> {
        self.fs.stat(path)
    }
    fn flush(&self, path: &Path) -> std::io::Result<()> {
        self.fs.flush(path)
    }
    fn canonicalize(&self, path: &Path) -> std::io::Result<PathBuf> {
        self.fs.canonicalize(path)
    }
    fn id(&self) -> u64 {
        self.fs.id()
    }
    fn link_target(&self, path: &Path) -> Option<PathBuf> {
        self.fs.link_target(path)
    }
}

/// A folder hosted under a lease whose commit dies once its save journal took its place.
fn crashed_commit(name: &str) -> (Fs, PathBuf, ProjectFolderStore, Project) {
    let crashing = std::sync::Arc::new(Crashing { fs: fsys::MemoryFs::shared(), renames_left: std::sync::Mutex::new(None), meanwhile: Default::default(), in_turn: Default::default() });
    let (fs, dir, mut store, _clock) = leased_folder_in(crashing.clone(), name);
    let loaded = store.load().unwrap().project;
    let mut edited = loaded.clone();
    edited.pages[0].name = "Crashed".into();
    *crashing.renames_left.lock().unwrap() = Some(1);
    assert!(store.commit_folded(&Changeset::between(Some(&loaded), &edited).unwrap(), Some(7), &fold::Retry::default(), None).is_err());
    *crashing.renames_left.lock().unwrap() = None;
    (fs, dir, store, loaded)
}

#[test]
fn a_new_host_finishes_the_step_the_host_before_left_before_it_opens_the_folder() {
    use super::super::lease;
    let (fs, dir, _store, _) = crashed_commit("takeover-repair");
    let lease::Claim::Host(_) = lease::claim(fs.clone(), &dir, lease::SessionFile::default(), 10 * 60_000, lease::Times::default()).unwrap() else { panic!("takes over") };
    assert!(!fs.exists(&dir.join(fold::STAGED)), "finished by the takeover");
    // Readers see the whole step, and the new host's open finds the files as their record has them.
    assert_eq!(first_page_name(&fs, &dir), "Crashed");
    let manifest = walk(&*fs, &dir).into_iter().find(|p| is_manifest(p)).unwrap();
    let store = ProjectFolderStore::open_in(&fs, &manifest).unwrap();
    assert_eq!(store.load().unwrap().project.pages[0].name, "Crashed");
    assert_eq!(store.changed_since_fold(), Some(Vec::new()));
}

#[test]
fn a_commit_that_finishes_a_step_of_its_own_records_the_files_the_step_put_in_place() {
    let (fs, dir, mut store, loaded) = crashed_commit("own-repair");
    // The next commit of the same host, of another page, finishes the step first.
    let mut edited = loaded.clone();
    edited.pages[1].name = "Next".into();
    let saved = store.commit_folded(&Changeset::between(Some(&loaded), &edited).unwrap(), Some(8), &fold::Retry::default(), None).unwrap();
    assert_eq!(saved.foreign, 0, "the files of its own step are no other program's");
    let manifest = walk(&*fs, &dir).into_iter().find(|p| is_manifest(p)).unwrap();
    let reopened = ProjectFolderStore::open_in(&fs, &manifest).unwrap();
    let project = reopened.load().unwrap().project;
    assert_eq!((project.pages[0].name.as_str(), project.pages[1].name.as_str()), ("Crashed", "Next"));
    assert_eq!(reopened.changed_since_fold(), Some(Vec::new()), "the record holds the files as they are");
}

#[test]
fn a_whole_save_finishes_a_staged_step_of_its_own_before_it_writes() {
    let (fs, dir, mut store, loaded) = crashed_commit("own-repair-save");
    let mut saved = loaded.clone();
    saved.pages[0].name = "Saved".into();
    assert_eq!(store.save_with(&saved, None).unwrap().foreign, 0, "the files of its own step are no other program's");
    assert!(!fs.exists(&dir.join(fold::STAGED)));
    // The next commit finds no older step to put over the save.
    let mut edited = saved.clone();
    edited.pages[1].name = "Next".into();
    store.commit_folded(&Changeset::between(Some(&saved), &edited).unwrap(), Some(8), &fold::Retry::default(), None).unwrap();
    assert_eq!(first_page_name(&fs, &dir), "Saved");
}

/// The project of the folder `dir` on `fs` as its files have it.
fn read_again(fs: &Fs, dir: &Path) -> Project {
    let manifest = walk(&**fs, dir).into_iter().find(|p| is_manifest(p)).unwrap();
    ProjectFolder::open_in(fs, &manifest).unwrap().load().unwrap().project
}

/// `prj` with changes in several files, a page more and one less.
fn changed_in_many_files(prj: &Project) -> Project {
    let mut edited = prj.clone();
    edited.info.name = "Saved over".into();
    edited.pages[0].name = "Saved over".into();
    edited.pages.remove(1);
    let id = edited.new_id();
    edited.pages.push(crate::model::Page::new(id, "99", "Added", crate::model::PageKind::Schematic));
    edited
}

#[test]
fn a_whole_save_over_a_folder_killed_at_any_step_leaves_the_old_or_the_new_project() {
    use super::super::lease;
    for leased in [false, true] {
        let (mut old, mut new) = (0, 0);
        for renames in 0.. {
            let crashing = std::sync::Arc::new(Crashing { fs: fsys::MemoryFs::shared(), renames_left: std::sync::Mutex::new(None), meanwhile: Default::default(), in_turn: Default::default() });
            let (fs, dir, mut store) = if leased {
                let (fs, dir, store, _clock) = leased_folder_in(crashing.clone(), "killed-save");
                (fs, dir, store)
            } else {
                let fs: Fs = crashing.clone();
                let manifest = PathBuf::from("/killed-save/plant/Plant.oecproj");
                let store = ProjectFolderStore::create_in(&fs, &manifest, &demo_project()).unwrap();
                (fs, manifest.parent().unwrap().to_path_buf(), store)
            };
            let before = store.load().unwrap().project;
            let edited = changed_in_many_files(&before);
            *crashing.renames_left.lock().unwrap() = Some(renames);
            let killed = store.save_with(&edited, None).is_err();
            *crashing.renames_left.lock().unwrap() = None;
            if leased && killed {
                // The next host finishes what the one before left.
                let lease::Claim::Host(_) = lease::claim(fs.clone(), &dir, lease::SessionFile::default(), 10 * 60_000, lease::Times::default()).unwrap() else { panic!("takes over") };
            }
            let read = read_again(&fs, &dir);
            let names: Vec<&str> = read.pages.iter().map(|pg| pg.name.as_str()).collect();
            let is = |prj: &Project| names == prj.pages.iter().map(|pg| pg.name.as_str()).collect::<Vec<_>>() && read.info.name == prj.info.name;
            assert!(is(&before) || is(&edited), "a mix after {renames} renames (leased: {leased}): {} {names:?}", read.info.name);
            if !killed {
                assert!(is(&edited));
                break;
            }
            if is(&edited) { new += 1 } else { old += 1 }
        }
        assert!(old > 0 && new > 3, "killed before the journal {old} times, after it {new} times (leased: {leased})");
    }
}

/// A folder whose program was killed with a step in its journal that no fold wrote.
fn folder_with_a_line_left() -> (std::sync::Arc<Crashing>, PathBuf) {
    use crate::engine::{ClientId, Op, Origin, PropRef, Txn, TypedOp, Value};
    let crashing = std::sync::Arc::new(Crashing { fs: fsys::MemoryFs::shared(), renames_left: std::sync::Mutex::new(None), meanwhile: Default::default(), in_turn: Default::default() });
    let fs: Fs = crashing.clone();
    let manifest = PathBuf::from("/replaced/plant/Plant.oecproj");
    let prj = ProjectFolderStore::create_in(&fs, &manifest, &demo_project()).unwrap().load().unwrap().project;
    let op = TypedOp::set(&prj, prj.pages[0].id, PropRef::PageName, Value::Text("Left".into())).unwrap();
    let mut journal = super::super::journal::Journal::open_inline(fs, manifest.parent().unwrap(), 1).unwrap();
    journal.record(&Txn::new(ClientId(1), Origin::Editor, "rename_page", 0, vec![Op::Typed(op)])).unwrap();
    journal.flush().unwrap();
    (crashing, manifest)
}

/// The names of the pages as a program that opens the folder shows them, and how many steps it replays.
fn opened_names(fs: &Fs, manifest: &Path) -> (Vec<String>, usize) {
    let mut prj = ProjectFolder::open_in(fs, manifest).unwrap().load().unwrap().project;
    let pending = super::super::replay::pending(&**fs, manifest.parent().unwrap()).unwrap();
    let lines = pending.seqs().count();
    pending.replay(&mut prj, false);
    (prj.pages.iter().map(|pg| pg.name.clone()).collect(), lines)
}

#[test]
fn a_project_replaced_takes_the_steps_of_its_journal_along_wherever_the_save_is_killed() {
    use super::super::journal;
    let names = |prj: &Project| prj.pages.iter().map(|pg| pg.name.clone()).collect::<Vec<_>>();
    let ours = |fs: &Fs, manifest: &Path| {
        let mut ours = ProjectFolder::open_in(fs, manifest).unwrap().load().unwrap().project;
        ours.info.name = "Ours".into();
        ours.pages[1].name = "Ours".into();
        ours
    };
    // Saved as the folder's own project the lines stay open: they may be missing in the files.
    let (crashing, manifest) = folder_with_a_line_left();
    let fs: Fs = crashing;
    let theirs = opened_names(&fs, &manifest);
    assert_eq!((theirs.0[0].as_str(), theirs.1), ("Left", 1));
    let own = ours(&fs, &manifest);
    ProjectFolder::open_in(&fs, &manifest).unwrap().save(&own).unwrap();
    assert_eq!((opened_names(&fs, &manifest).0[0].as_str(), opened_names(&fs, &manifest).1), ("Left", 1));

    let (mut old, mut new) = (0, 0);
    for renames in 0.. {
        let (crashing, manifest) = folder_with_a_line_left();
        let fs: Fs = crashing.clone();
        let ours = ours(&fs, &manifest);
        *crashing.renames_left.lock().unwrap() = Some(renames);
        let killed = ProjectFolder::open_in(&fs, &manifest).unwrap().save_over(&ours, None).is_err();
        *crashing.renames_left.lock().unwrap() = None;
        let left = opened_names(&fs, &manifest);
        assert!(left == theirs || left == (names(&ours), 0), "a mix after {renames} renames: {left:?}");
        if !killed {
            assert_eq!(left.1, 0);
            let dir = manifest.parent().unwrap();
            assert_eq!(journal::folded_seq(&*fs, dir).unwrap(), journal::last_seq(&*fs, dir).unwrap());
            break;
        }
        if left.1 == 0 { new += 1 } else { old += 1 }
    }
    assert!(old > 0 && new > 1, "killed before the journal {old} times, after it {new} times");
}

#[test]
fn a_project_another_program_edits_during_the_save_is_not_replaced() {
    use super::super::journal;
    for folded in [false, true] {
        let (crashing, manifest) = folder_with_a_line_left();
        let fs: Fs = crashing.clone();
        let dir = manifest.parent().unwrap().join(journal::DIR);
        let segment = fs.list(&dir).unwrap().into_iter().map(|e| e.path).find(|p| p.extension().is_some_and(|e| e == journal::SEGMENT_EXT)).unwrap();
        let line = fs.read(&segment).unwrap();
        // The other program writes its first line once the save has begun, and may fold it at once.
        fs.remove_file(&segment).unwrap();
        let before = opened_names(&fs, &manifest);
        assert_eq!(before.1, 0);
        let mut theirs = vec![(segment, line)];
        if folded {
            theirs.push((dir.join(journal::SEQ_FILE), journal::seq_json(1)));
        }
        *crashing.meanwhile.lock().unwrap() = theirs;
        let mut ours = demo_project();
        ours.pages[0].name = "Ours".into();
        let e = ProjectFolder::open_in(&fs, &manifest).unwrap().save_over(&ours, None).unwrap_err();
        assert!(e.contains("is open in another program"), "{e}");
        assert!(crashing.meanwhile.lock().unwrap().is_empty(), "written during the save");
        let (names, lines) = opened_names(&fs, &manifest);
        assert_eq!((names[0].as_str(), lines), if folded { (before.0[0].as_str(), 0) } else { ("Left", 1) });
    }
}

/// The save waits while another program writes the folder: its last look is at what that program left, not at what was there
/// when the save began.
#[test]
fn a_project_another_program_changes_in_its_turn_is_not_replaced() {
    fn all(fs: &Fs, dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        walk(&**fs, dir).into_iter().map(|p| (p.clone(), fs.read(&p).unwrap())).collect()
    }
    let (crashing, manifest) = folder_with_a_line_left();
    let fs: Fs = crashing.clone();
    let dir = manifest.parent().unwrap().to_path_buf();
    let mut ours = demo_project();
    ours.pages[1].name = "Ours".into();
    // As the user gave it up.
    let look = || -> LastLook {
        let (fs, dir, seen) = (fs.clone(), dir.clone(), all(&fs, &dir));
        Box::new(move || if all(&fs, &dir) == seen { Ok(()) } else { Err("changed since".into()) })
    };
    let given_up = look();
    let mut theirs = all(&fs, &dir);
    let page = theirs.iter_mut().find(|(path, _)| path.starts_with(dir.join("pages"))).unwrap();
    page.1.push(b'\n');
    *crashing.in_turn.lock().unwrap() = vec![page.clone()];
    let e = ProjectFolder::open_in(&fs, &manifest).unwrap().save_over_if(&ours, None, given_up).unwrap_err();
    assert_eq!(e, "changed since");
    assert!(crashing.in_turn.lock().unwrap().is_empty(), "written while the save waited");
    assert!(all(&fs, &dir) == theirs, "nothing is written over");
    // As it is now it may be replaced.
    ProjectFolder::open_in(&fs, &manifest).unwrap().save_over_if(&ours, None, look()).unwrap();
    let (names, lines) = opened_names(&fs, &manifest);
    assert_eq!((names[0].as_str(), names[1].as_str(), lines), (demo_project().pages[0].name.as_str(), "Ours", 0));
}

#[test]
fn a_project_whose_journal_cannot_be_read_is_not_replaced() {
    use super::super::journal;
    let (crashing, manifest) = folder_with_a_line_left();
    let fs: Fs = crashing;
    let dir = manifest.parent().unwrap();
    let seq = dir.join(journal::DIR).join(journal::SEQ_FILE);
    fs.write(&seq, b"half").unwrap();
    let all = |fs: &Fs| walk(&**fs, dir).into_iter().map(|p| (fs.read(&p).unwrap(), p)).collect::<Vec<_>>();
    let before = all(&fs);
    let mut ours = demo_project();
    ours.pages[0].name = "Ours".into();
    assert!(ProjectFolder::open_in(&fs, &manifest).unwrap().save_over(&ours, None).is_err());
    assert!(all(&fs) == before, "nothing is written");
}

#[test]
fn a_new_folder_is_on_the_disk_before_its_manifest_makes_it_a_project() {
    let prj = demo_project();
    let archive = ProjectFolder::create_in(&(fsys::MemoryFs::shared() as Fs), Path::new("/a/plant"), &prj).unwrap().archive_with(&prj, &ArchiveOptions::default(), Vec::new()).unwrap();
    for unpacked in [false, true] {
        let memory = std::sync::Arc::new(fsys::MemoryFs::logged());
        let fs: Fs = memory.clone();
        let dir = Path::new("/new/plant");
        if unpacked {
            ProjectFolder::unpack_in(&fs, &archive, dir).unwrap();
        } else {
            ProjectFolder::create_in(&fs, dir, &prj).unwrap();
        }
        let calls = memory.calls();
        let named = calls.iter().position(|call| matches!(call, fsys::Call::Rename(_, to) if is_manifest(to))).unwrap();
        // The manifest itself is flushed beside its place; its name in the folder is not yet.
        assert!(fsys::unflushed(&calls[..named]).iter().all(|open| open == dir), "unpacked: {unpacked}, {:?}", fsys::unflushed(&calls[..named]));
        assert!(!calls[..named].iter().any(|call| matches!(call, fsys::Call::Create(path) | fsys::Call::Write(path) if is_manifest(path))));
        assert!(calls[named..].contains(&fsys::Call::Flush("/new".into())), "the name of the folder");
        assert!(fsys::unflushed(&calls).is_empty(), "unpacked: {unpacked}, {:?}", fsys::unflushed(&calls));
    }
}

#[test]
fn a_save_that_ends_later_says_so() {
    let crashing = std::sync::Arc::new(Crashing { fs: fsys::MemoryFs::shared(), renames_left: std::sync::Mutex::new(None), meanwhile: Default::default(), in_turn: Default::default() });
    let fs: Fs = crashing.clone();
    let manifest = PathBuf::from("/told/plant/Plant.oecproj");
    let mut store = ProjectFolderStore::create_in(&fs, &manifest, &demo_project()).unwrap();
    let edited = changed_in_many_files(&store.load().unwrap().project);
    // Before the journal nothing is recorded, after it the save is.
    for (renames, recorded) in [(0, false), (2, true)] {
        *crashing.renames_left.lock().unwrap() = Some(renames);
        let error = store.save_with(&edited, None).unwrap_err();
        assert_eq!(error.contains("The save is recorded"), recorded, "{error}");
    }
}

#[test]
fn a_whole_save_over_a_folder_flushes_what_it_writes_before_it_takes_its_place() {
    let memory = std::sync::Arc::new(fsys::MemoryFs::logged());
    let fs: Fs = memory.clone();
    let manifest = PathBuf::from("/flushed/plant/Plant.oecproj");
    let mut store = ProjectFolderStore::create_in(&fs, &manifest, &demo_project()).unwrap().without_copies();
    let edited = changed_in_many_files(&store.load().unwrap().project);
    memory.calls();
    store.save_with(&edited, None).unwrap();
    let calls = memory.calls();
    let journal = manifest.parent().unwrap().join(fold::JOURNAL);
    let placed = calls.iter().position(|call| matches!(call, fsys::Call::Rename(_, to) if *to == journal)).expect("one step, with a journal");
    let save = journal.parent().unwrap();
    assert!(fsys::unflushed(&calls[..placed]).iter().all(|open| open == save), "the new files before the journal");
    let dropped = calls.iter().position(|call| *call == fsys::Call::Remove(journal.clone())).unwrap();
    assert!(placed < dropped && fsys::unflushed(&calls[..dropped]).is_empty(), "the folders before the journal goes");
    assert!(fsys::unflushed(&calls).is_empty());
}

/// Review of PR 9: an archive written beside the window takes the files beside the project as
/// they were when it started; a save that removes or adds one meanwhile changes nothing of it.
#[test]
fn an_archive_takes_the_files_beside_the_project_as_they_were_when_it_started() {
    let base = temp_dir("archive-beside");
    let prj = demo_project();
    let dir = base.join("plant");
    let folder = ProjectFolder::create(&dir, &prj).unwrap();
    std::fs::write(dir.join("models/part.stl"), b"solid").unwrap();
    let beside = folder.beside_project(&ArchiveOptions::default()).unwrap();
    std::fs::remove_file(dir.join("models/part.stl")).unwrap();
    std::fs::write(dir.join("models/new.stl"), b"solid").unwrap();
    let bytes = folder.archive_beside(&prj, &ArchiveOptions::default(), Vec::new(), beside).unwrap();
    let files = archive::manifest(&bytes).unwrap().files;
    assert!(files.iter().any(|f| f == "models/part.stl"), "{files:?}");
    assert!(!files.iter().any(|f| f == "models/new.stl"), "{files:?}");
}

/// In the browser std has no clock and no process (both panic there): the day of the
/// backup comes from the file system, the page's clock on its mirror.
#[test]
fn a_folder_on_the_mirror_takes_the_day_of_its_backup_from_the_page() {
    let mirror = std::sync::Arc::new(fsys::mirror::MirrorFs::new(5).with_clock(|| december(5) * 1000));
    let fs: Fs = mirror.clone();
    let manifest = PathBuf::from("/opfs/clock/plant/Plant.oecproj");
    let prj = demo_project();
    let mut store = ProjectFolderStore::create_in(&fs, &manifest, &prj).unwrap();
    store.load().unwrap();
    let mut edited = prj.clone();
    edited.pages[0].name.push_str(" (edited)");
    store.commit(&Changeset::between(Some(&prj), &edited).unwrap()).unwrap();
    let backup = archive::manifest(&fs.read(&manifest.parent().unwrap().join(integrity::BACKUP)).unwrap()).unwrap();
    assert_eq!(backup.archived, "2026-12-05");
    // Two folders made at one time by one page still get IDs of their own.
    let other = ProjectFolderStore::create_in(&fs, Path::new("/opfs/clock/twin/Plant.oecproj"), &prj).unwrap();
    let id = |m: &Path| ProjectFolder::open_in(&fs, m).unwrap().manifest.id;
    assert_ne!(id(&manifest), id(Path::new("/opfs/clock/twin/Plant.oecproj")));
    drop(other);
}

/// The demo with revision A released (and its baseline).
fn released_demo() -> Project {
    let mut prj = demo_project();
    crate::revision::create(&mut prj, "A", "2026-12-18", "ann", "First release", false);
    prj
}

/// The files of the snapshots of the folder of `manifest`, below `revisions/files/`.
fn snapshot_files(fs: &Fs, manifest: &Path) -> BTreeSet<PathBuf> {
    walk(&**fs, &manifest.parent().unwrap().join("revisions/files")).into_iter().collect()
}

/// The revisions of two projects, with their projects, are the same.
fn same_revisions(a: &Project, b: &Project) {
    assert_eq!(a.revisions.len(), b.revisions.len());
    for (a, b) in a.revisions.iter().zip(&b.revisions) {
        assert!(a.pages == b.pages && a.project == b.project && (&a.name, &a.state, &a.description) == (&b.name, &b.state, &b.description), "revision {}", a.name);
    }
    assert!(a.baselines.is_empty() && b.baselines.is_empty());
}

#[test]
fn a_second_release_stores_only_the_files_that_changed() {
    let mem: Fs = fsys::MemoryFs::shared();
    let manifest = PathBuf::from("/mem/snapshots/second/Plant.oecproj");
    let mut store = ProjectFolderStore::create_in(&mem, &manifest, &released_demo()).unwrap();
    let first = snapshot_files(&mem, &manifest);
    assert!(!first.is_empty());
    let old = store.load().unwrap().project;
    let mut next = old.clone();
    next.pages[0].name.push_str(" (changed)");
    crate::revision::create(&mut next, "B", "2026-12-19", "ann", "Second release", false);
    let changes = store.changes(Some(&old), &next, false).unwrap();
    store.commit(&changes).unwrap();
    let second = snapshot_files(&mem, &manifest);
    let new: Vec<&PathBuf> = second.difference(&first).collect();
    assert!(!new.is_empty() && new.len() <= 6, "{new:?} of {}", first.len());
    // Saved again unchanged: no snapshot is taken again.
    let again = store.load().unwrap().project;
    store.save(&again).unwrap();
    assert_eq!(snapshot_files(&mem, &manifest), second);
    same_revisions(&ProjectFolderStore::open_in(&mem, &manifest).unwrap().load().unwrap().project, &next);
}

#[test]
fn a_snapshot_read_back_equals_the_project_at_release() {
    let mem: Fs = fsys::MemoryFs::shared();
    let manifest = PathBuf::from("/mem/snapshots/read/Plant.oecproj");
    let prj = released_demo();
    ProjectFolderStore::create_in(&mem, &manifest, &prj).unwrap();
    let dir = manifest.parent().unwrap();
    let records = String::from_utf8(mem.read(&dir.join("data/revisions.json")).unwrap()).unwrap();
    assert!(records.contains("\"project_snapshot\"") && !records.contains("\"pages\""), "{records}");
    let loaded = ProjectFolderStore::open_in(&mem, &manifest).unwrap().load().unwrap();
    assert!(loaded.changed.is_empty(), "{:?}", loaded.changed);
    same_revisions(&loaded.project, &prj);
    // The snapshot of the released revision gives the files of the project at release.
    let id = &loaded.project.revisions[0].project_snapshot;
    let files = snapshots::files(id, &|name| mem.read(&dir.join(name)).ok()).unwrap();
    let read = read_files(storage::INDEX, &files).unwrap();
    assert_eq!(storage::split(&read).unwrap(), storage::split(&prj.revisions[0].project.0).unwrap());
}

#[test]
fn an_old_folder_converts_and_opens_with_the_same_revisions() {
    let mem: Fs = fsys::MemoryFs::shared();
    let manifest = PathBuf::from("/mem/snapshots/old/Plant.oecproj");
    let dir = manifest.parent().unwrap();
    let prj = released_demo();
    ProjectFolder::create_at_in(&mem, &manifest, &prj).unwrap();
    // The folder as layout 15 wrote it: the records hold the pages and the projects, no
    // snapshots; the project of the release in its baseline.
    let mut old = prj.clone();
    let whole = std::mem::take(&mut old.revisions[0].project);
    let split = storage::split(&old).unwrap();
    mem.write(&dir.join("data/revisions.json"), &split["data/revisions.json"]).unwrap();
    let r = &prj.revisions[0];
    let baseline = crate::model::compare::Baseline { name: format!("Revision {}", r.name), date: r.date.clone(), author: r.author.clone(), description: r.description.clone(), project: whole, ..Default::default() };
    let path = dir.join(storage::list_path("data/baselines", &storage::file_stem(&baseline.name), true));
    mem.create_dir_all(path.parent().unwrap()).unwrap();
    mem.write(&path, &serde_json::to_vec(&baseline).unwrap()).unwrap();
    for path in walk(&*mem, &dir.join(snapshots::DIR)) {
        mem.remove_file(&path).unwrap();
    }
    let old = Manifest { layout: 15, ..ProjectFolder::open_in(&mem, &manifest).unwrap().manifest };
    mem.write(&manifest, serde_json::to_string_pretty(&old).unwrap().as_bytes()).unwrap();
    // It opens with its revisions, and the first commit converts it.
    let mut store = ProjectFolderStore::open_in(&mem, &manifest).unwrap();
    let read = store.load().unwrap().project;
    same_revisions(&read, &prj);
    let mut next = read.clone();
    next.pages[0].name.push_str(" (changed)");
    let stale = store.pages_stale(&read).unwrap();
    assert!(stale);
    store.commit(&store.changes(Some(&read), &next, stale).unwrap()).unwrap();
    let records = String::from_utf8(mem.read(&dir.join("data/revisions.json")).unwrap()).unwrap();
    assert!(records.contains("\"project_snapshot\"") && !records.contains("\"pages\""), "{records}");
    // The baseline of the release went into its revision (#1178).
    assert!(walk(&*mem, &dir.join("data/baselines")).is_empty());
    assert_eq!(ProjectFolder::open_in(&mem, &manifest).unwrap().manifest.layout, FOLDER_LAYOUT);
    let reopened = ProjectFolderStore::open_in(&mem, &manifest).unwrap().load().unwrap().project;
    same_revisions(&reopened, &prj);
    // The pages a revision takes later go into a new snapshot.
    let mut started = reopened.clone();
    let id = started.pages[1].id;
    crate::revision::start_next(&mut started, &[id], "2026-12-20", "ann").unwrap();
    let mut store = ProjectFolderStore::open_in(&mem, &manifest).unwrap();
    store.load().unwrap();
    store.commit(&store.changes(Some(&reopened), &started, false).unwrap()).unwrap();
    same_revisions(&ProjectFolderStore::open_in(&mem, &manifest).unwrap().load().unwrap().project, &started);
}

#[test]
fn the_file_check_knows_the_snapshots() {
    let dir = temp_dir("snapshot-check");
    let manifest = dir.join("plant").join("Plant.oecproj");
    ProjectFolder::create_at(&manifest, &released_demo()).unwrap();
    let files = files_of(&manifest).unwrap();
    assert!(files.keys().any(|name| snapshots::is_list(name)));
    let found = storage::file_check::check(&files, || Some(ProjectFolder::open(&manifest).and_then(|f| f.peek()).map(|l| l.project)));
    assert!(found.is_empty(), "{found:?}");
    let mut lacking = files.clone();
    lacking.retain(|name, _| !snapshots::is_list(name));
    let found = storage::file_check::check(&lacking, || None);
    assert!(found.iter().any(|f| f.problem == storage::file_check::Problem::MissingObject && f.file == "data/revisions.json"), "{found:?}");
    let attributes = std::fs::read_to_string(manifest.parent().unwrap().join(".gitattributes")).unwrap();
    assert!(attributes.lines().any(|l| l == "revisions/** -text"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_example_opens_with_the_revisions_it_was_saved_with() {
    for example in crate::sample::EXAMPLES {
        let mem: Fs = fsys::MemoryFs::shared();
        let manifest = PathBuf::from(format!("/mem/snapshots/examples/{}/Plant.oecproj", example.key));
        let mut prj = (example.build)();
        crate::revision::create(&mut prj, "Z", "2026-12-18", "ann", "Release", false);
        crate::revision::add_checkpoint(&mut prj, "Checkpoint", "2026-12-19", "ann", "").unwrap();
        ProjectFolderStore::create_in(&mem, &manifest, &prj).unwrap();
        let loaded = ProjectFolderStore::open_in(&mem, &manifest).unwrap().load().unwrap();
        assert!(loaded.changed.is_empty(), "{}: {:?}", example.key, loaded.changed);
        same_revisions(&loaded.project, &prj);
        // The pages of a revision read from the project of its release are the pages released.
        assert_eq!(crate::revision::pending(&loaded.project), crate::revision::pending(&prj), "{}", example.key);
    }
}

#[test]
fn a_record_whose_snapshot_is_missing_keeps_its_name_through_a_save() {
    let mem: Fs = fsys::MemoryFs::shared();
    let manifest = PathBuf::from("/mem/snapshots/missing/Plant.oecproj");
    let dir = manifest.parent().unwrap();
    let prj = released_demo();
    ProjectFolderStore::create_in(&mem, &manifest, &prj).unwrap();
    // The records of the revisions.
    let records = || -> Vec<Vec<u8>> {
        let data = walk(&*mem, &dir.join("data"));
        data.iter().filter(|p| p.ends_with("revisions.json") || p.to_string_lossy().contains("baselines")).map(|p| mem.read(p).unwrap()).collect()
    };
    let before = records();
    assert_eq!(before.len(), 1);
    let kept: Vec<(PathBuf, Vec<u8>)> = walk(&*mem, &dir.join(snapshots::DIR)).into_iter().map(|p| (p.clone(), mem.read(&p).unwrap())).collect();
    for (path, _) in &kept {
        mem.remove_file(path).unwrap();
    }
    // Opened without its snapshots and saved: the records keep naming them.
    let mut store = ProjectFolderStore::open_in(&mem, &manifest).unwrap();
    let read = store.load().unwrap().project;
    assert!(read.revisions[0].pages.is_empty());
    store.save(&read).unwrap();
    assert!(records() == before);
    // With them back it opens with its revisions.
    for (path, content) in &kept {
        mem.write(path, content).unwrap();
    }
    same_revisions(&ProjectFolderStore::open_in(&mem, &manifest).unwrap().load().unwrap().project, &prj);
}

/// `prj` with a numbering scheme of the revision index, the kind folder layout 22 added, chosen by its ID.
fn with_index_scheme(mut prj: Project) -> Project {
    use crate::model::revision_index::{Element, IndexScheme};
    let was = prj.clone();
    prj.revision_marking.index_schemes.push(IndexScheme { name: "AKS".into(), elements: vec![Element::Counter { characters: "AKS".into(), width: 0, filler: String::new() }], ..IndexScheme::default() });
    prj.sync_library_ids(&was);
    let id = prj.library_id("revision_index_scheme", "AKS");
    prj.choose_revision_index_scheme(&id).unwrap();
    prj
}

#[test]
fn a_folder_of_layout_21_takes_a_numbering_scheme_of_the_revision_index_whose_choice_survives_a_rename() {
    use crate::store::ProjectStore;
    let prj = demo_project();
    let dir = temp_dir("layout-21-index-scheme").join("plant");
    let manifest = ProjectFolder::create(&dir, &prj).unwrap().manifest_path;
    std::fs::write(&manifest, r#"{"layout": 21}"#).unwrap();
    let with_scheme = with_index_scheme(prj.clone());
    ProjectFolder::open(&manifest).unwrap().save(&with_scheme).unwrap();
    assert_eq!(ProjectFolder::open(&manifest).unwrap().manifest.layout, FOLDER_LAYOUT);
    let files: Vec<String> = disk(&dir).keys().filter(|rel| rel.starts_with("library/general/revision_index_scheme")).cloned().collect();
    assert_eq!(files.len(), 2, "{files:?}");
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let base = store.load().unwrap().project;
    assert!(base == with_scheme);
    let id = base.revision_marking.index_scheme.clone();
    let mut renamed = base.clone();
    renamed.revision_marking.index_schemes[0].name = "Letters".into();
    renamed.sync_library_ids(&base);
    let set = store.changes(Some(&base), &renamed, false).unwrap();
    store.commit(&set).unwrap();
    let read = ProjectFolderStore::open(&manifest).unwrap().load().unwrap().project;
    assert!(read == renamed);
    assert_eq!(read.library_id("revision_index_scheme", "Letters"), id);
    assert_eq!(read.revision_index_scheme().unwrap().name, "Letters");
    assert_eq!(crate::revision::next_name(&read), "A");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// #1714: a folder from somebody else may hold links to any file of the user.
#[test]
fn links_beside_the_project_bring_nothing_from_elsewhere_into_archives_copies_backups_and_snapshots() {
    let memory = fsys::MemoryFs::shared();
    let fs: Fs = memory.clone();
    let dir = PathBuf::from("/mem/links/plant");
    let folder = ProjectFolder::create_in(&fs, &dir, &demo_project()).unwrap();
    for (path, content) in [("plant/models/part.stl", "solid"), ("plant/library/notes.txt", "notes"), ("plant/history/a/s.jsonl", "{}\n"), ("plant/.git/config", "secret of git"), ("plant/journal/x.txt", "secret of the journal"), ("outside/key", "secret outside")] {
        let path = Path::new("/mem/links").join(path);
        fs.create_dir_all(path.parent().unwrap()).unwrap();
        fs.write(&path, content.as_bytes()).unwrap();
    }
    let inside = [("models/again.stl", "/mem/links/plant/models/part.stl"), ("models/chain.stl", "../models/again.stl"), ("models/note.txt", "../library/notes.txt")];
    let refused = [
        ("history/a/key", "/mem/links/outside/key"),
        ("library/key", "../../outside/key"),
        ("models/chain", "../library/key"),
        ("models/folder", "/mem/links/outside"),
        ("models/git", "../.git/config"),
        ("models/gone", "/mem/links/gone"),
        ("models/journal", "/mem/links/plant/journal/x.txt"),
        ("models/loop", "loop"),
        ("models/same", "."),
    ];
    for (link, target) in inside.iter().chain(&refused) {
        memory.link(&dir.join(link), Path::new(target)).unwrap();
    }
    let sorted = |mut names: Vec<String>| {
        names.sort();
        names
    };
    let names = |tops: &[&str]| -> Vec<String> { refused.iter().map(|(link, _)| link.to_string()).filter(|link| tops.iter().any(|top| link.starts_with(top))).collect() };
    let check = |what: &str, files: &[(String, Vec<u8>)]| {
        let content = |name: &str| files.iter().find(|(n, _)| n == name).map(|(_, c)| c.as_slice());
        assert!(!files.iter().any(|(_, c)| c.windows(6).any(|w| w == b"secret")), "{what}");
        assert!(refused.iter().all(|(link, _)| content(link).is_none()), "{what}");
        assert_eq!(["models/part.stl", "models/again.stl", "models/chain.stl", "models/note.txt"].map(content), [Some(&b"solid"[..]), Some(b"solid"), Some(b"solid"), Some(b"notes")], "{what}");
    };

    let beside = folder.beside_project(&ArchiveOptions::default()).unwrap();
    assert_eq!(sorted(beside.left_out.clone()), names(&["history", "library", "models"]));
    let bytes = folder.archive_beside(&demo_project(), &ArchiveOptions::default(), Vec::new(), beside).unwrap();
    check("archive", &crate::zip::read_zip(&bytes).unwrap());
    let opts = ArchiveOptions { no_history: true, ..Default::default() };
    assert_eq!(sorted(folder.beside_project(&opts).unwrap().left_out), names(&["library", "models"]), "only what it would have taken");

    let copy = Path::new("/mem/links/copy");
    ProjectFolder::create_in(&fs, copy, &demo_project()).unwrap();
    assert_eq!(sorted(folder.copy_beside_project(&copy.join("Copy.oecproj"), true).unwrap()), names(&["history", "library", "models"]));
    let copied: Vec<(String, Vec<u8>)> = walk(&*fs, copy).into_iter().map(|p| (rel_path(copy, &p), fs.read(&p).unwrap())).collect();
    check("copy", &copied);

    let backup = folder.backup_archive("2026-12-24", String::new(), zip::MAX_UNPACKED).unwrap();
    check("backup", &crate::zip::read_zip(&backup).unwrap());
    let comment = archive::manifest(&backup).unwrap().comment;
    assert!(comment.contains("models/") && comment.ends_with('…'), "{comment}");

    // A snapshot takes `models/` alone, so nothing a link brings from `library/` either.
    assert_eq!(models_of(&*fs, &dir).into_keys().collect::<Vec<_>>(), ["models/again.stl", "models/chain.stl", "models/part.stl"]);
}

/// The files an open reads as the project stay in the daily backup when they are links (a save
/// writes through them): without them it would restore no whole project.
#[test]
fn the_backup_keeps_a_linked_page() {
    let memory = fsys::MemoryFs::shared();
    let fs: Fs = memory.clone();
    let dir = PathBuf::from("/mem/linked-backup/plant");
    let prj = demo_project();
    let folder = ProjectFolder::create_in(&fs, &dir, &prj).unwrap();
    let rel = format!("pages/{}.json", prj.pages[0].id);
    let target = Path::new("/mem/linked-backup/plant/shared/page.json");
    fs.create_dir_all(target.parent().unwrap()).unwrap();
    fs.rename(&dir.join(&rel), target).unwrap();
    memory.link(&dir.join(&rel), target).unwrap();
    let backup = || archive::manifest(&folder.backup_archive("2026-12-24", String::new(), zip::MAX_UNPACKED).unwrap()).unwrap();
    assert!(backup().files.contains(&rel) && backup().comment.is_empty(), "{:?}", backup().files);
    // What an open does not read is no reason to keep a link.
    fs.remove_file(&dir.join(".gitignore")).unwrap();
    for name in [".gitignore", "documents/key.txt", "pages/key.txt"] {
        fs.create_dir_all(dir.join(name).parent().unwrap()).unwrap();
        memory.link(&dir.join(name), target).unwrap();
        assert!(!backup().files.iter().any(|f| f == name) && backup().comment.contains(name), "{name}");
    }
}

/// #1714: a page of a folder from somebody else may name a document that is a link to any file of
/// the user; an open that took it would put it into every archive and copy.
#[test]
fn a_document_behind_a_link_is_read_only_when_it_is_the_one_its_name_says() {
    let memory = fsys::MemoryFs::shared();
    let fs: Fs = memory.clone();
    let dir = PathBuf::from("/mem/linked-document/plant");
    let prj = with_document();
    let mut folder = ProjectFolder::create_in(&fs, &dir, &prj).unwrap();
    folder.cache = CacheFor::Given(Context::new(b"secret", "build"));
    let path = walk(&*fs, &dir.join(DOCUMENTS)).remove(0);
    let rel = rel_path(&dir, &path);
    // A document moved elsewhere stays readable, and in the backup.
    let target = Path::new("/mem/linked-document/target");
    fs.rename(&path, target).unwrap();
    memory.link(&path, target).unwrap();
    assert_eq!(folder.open_project(true).unwrap().1, Opened::Written);
    assert!(folder.load().unwrap().project == prj);
    let backup = || archive::manifest(&folder.backup_archive("2026-12-24", String::new(), zip::MAX_UNPACKED).unwrap()).unwrap();
    assert!(backup().files.contains(&rel) && backup().comment.is_empty());
    let (open, opened) = folder.open_project(true).unwrap();
    assert_eq!(opened, Opened::Cache);

    fs.write(target, b"secret outside").unwrap();
    // From the files, from the open cache, and a drawing an open before left on disk.
    assert!(folder.load().is_err_and(|e| e.contains(".pdf")));
    assert!(folder.open_project(true).is_err_and(|e| e.contains(".pdf")));
    assert!(storage::split(&open.project).is_err());
    // Nor does the backup keep the link, whether a page names the document or not.
    assert!(!backup().files.contains(&rel) && backup().comment.contains(&rel), "{}", backup().comment);
}

/// Links the folder `link` to `target`: a junction on Windows, which needs no right.
fn link_folder(target: &Path, link: &Path) {
    #[cfg(windows)]
    assert!(std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(link).arg(target).output().unwrap().status.success());
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
}

/// `documents/`, `revisions/` or `revisions/files/` may be kept on another drive: the open and the
/// backup take from behind the link the files that are what their names say, and no others.
#[test]
fn folders_of_files_named_by_their_hash_are_read_behind_a_link() {
    let base = temp_dir("linked-stores");
    let mut prj = with_document();
    crate::revision::create(&mut prj, "A", "2026-12-18", "ann", "First release", false);
    for (i, folder_at) in ["documents", "revisions", "revisions/files"].into_iter().enumerate() {
        let (dir, moved) = (base.join(format!("plant{i}")), base.join(format!("moved{i}")));
        let folder = ProjectFolder::create(&dir, &prj).unwrap();
        let backup = || crate::zip::read_zip(&folder.backup_archive("2026-12-24", String::new(), zip::MAX_UNPACKED).unwrap()).unwrap();
        let comment = |entries: &[(String, Vec<u8>)]| serde_json::from_slice::<archive::Manifest>(&entries.iter().find(|(n, _)| n == MANIFEST_FILE).unwrap().1).unwrap().comment;
        let names = |entries: &[(String, Vec<u8>)]| entries.iter().map(|(n, _)| n.clone()).collect::<BTreeSet<String>>();
        let before = backup();
        assert!(names(&before).iter().any(|n| n.starts_with(folder_at)));
        std::fs::rename(dir.join(folder_at), &moved).unwrap();
        // With the separators of the platform (`mklink` takes no `/`).
        link_folder(&moved, &dir.join(folder_at).components().collect::<PathBuf>());
        let linked = backup();
        assert_eq!(names(&linked), names(&before), "{folder_at}");
        assert!(comment(&linked).is_empty(), "{folder_at}");
        let loaded = folder.load().unwrap().project;
        assert!(!loaded.revisions[0].project.is_default());

        // Files that are not what they are named.
        let own = walk(&fsys::Native, &moved).remove(0);
        std::fs::write(&own, "secret outside").unwrap();
        std::fs::write(moved.join("key.txt"), "secret outside").unwrap();
        let left = backup();
        assert!(!left.iter().any(|(_, c)| c == b"secret outside"), "{folder_at}");
        assert!(comment(&left).contains(folder_at), "{folder_at}");
        if folder_at == "documents" {
            assert!(folder.load().is_err_and(|e| e.contains(".pdf")));
        }
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A folder of the demo with a graphics file on `fs`, its project and, by their paths in it, a file of
/// each sort an open reads as the project.
fn folder_to_link(fs: &Fs, dir: &Path) -> (ProjectFolder, Project, Vec<String>) {
    let folder = ProjectFolder::create_in(fs, dir, &with_document()).unwrap();
    let project = folder.load().unwrap().project;
    let files: Vec<String> = listed_project_files(&**fs, dir, &folder.named()).unwrap().into_iter().map(|file| file.name).collect();
    let one = |wanted: &dyn Fn(&str) -> bool| files.iter().find(|name| wanted(name)).unwrap().clone();
    let page = format!("pages/{}.json", project.pages[0].id);
    let mut sorts = vec![INDEX_FILE.to_string(), page, one(&|n| n.ends_with(storage::graphics::EXT)), one(&|n| n.starts_with("data/")), one(&|n| n.starts_with("library/"))];
    sorts.push(folder.manifest_path.file_name().unwrap().to_string_lossy().into_owned());
    (folder, project, sorts)
}

/// #1736: a file outside the folder that reads as project data gets into no project, whichever file
/// of the folder is a link to it, from the files and from the open cache.
#[test]
fn a_link_to_a_file_outside_the_folder_is_refused_on_open() {
    let memory = fsys::MemoryFs::shared();
    let fs: Fs = memory.clone();
    let dir = PathBuf::from("/mem/json-links/plant");
    let (mut folder, project, sorts) = folder_to_link(&fs, &dir);
    folder.cache = CacheFor::Given(Context::new(b"secret", "build"));
    let manifest = folder.manifest_path.clone();
    let outside = Path::new("/mem/json-links/outside.json");
    let mut edited = project.clone();
    edited.pages[0].name.push_str(" (edited)");
    let edit = Changeset::between(Some(&project), &edited).unwrap();
    for rel in &sorts {
        let path = dir.join(rel);
        assert!(folder.load().unwrap().project == project);
        assert_eq!(folder.open_project(true).unwrap().1, Opened::Cache, "{rel}");
        fs.rename(&path, outside).unwrap();
        memory.link(&path, outside).unwrap();
        let refused = |what: &str, result: Result<(), String>| {
            let error = result.expect_err(what);
            assert!(error.contains(rel.rsplit('/').next().unwrap()) && error.contains("outside.json") && error.contains("leads out"), "{what}: {error}");
        };
        refused("open", ProjectFolder::open_in(&fs, &manifest).and_then(|f| f.load()).map(drop));
        refused("peek", ProjectFolder::open_in(&fs, &manifest).and_then(|f| f.peek()).map(drop));
        refused("backup", folder.backup_archive("2026-12-24", String::new(), zip::MAX_UNPACKED).map(drop));
        refused("save", folder.save(&project).map(drop));
        if *rel == sorts[5] {
            // The manifest is read when the folder is opened, not with the project; a commit does not name it.
            refused("commit", folder.commit(&edit).map(drop));
        } else {
            refused("cache", folder.open_project(true).map(drop));
        }
        fs.remove_file(&path).unwrap();
        // In the folder it is read as before.
        let inside = dir.join("kept.json");
        fs.rename(outside, &inside).unwrap();
        memory.link(&path, &inside).unwrap();
        assert!(ProjectFolder::open_in(&fs, &manifest).unwrap().load().unwrap().project == project, "{rel}");
        fs.remove_file(&path).unwrap();
        fs.rename(&inside, &path).unwrap();
    }
}

/// #1736: a link that appears after the open is neither written through nor read.
#[test]
fn a_link_made_after_the_open_is_refused_by_the_commit_and_the_drawing() {
    let memory = fsys::MemoryFs::shared();
    let fs: Fs = memory.clone();
    let dir = PathBuf::from("/mem/late-links/plant");
    let (folder, _, sorts) = folder_to_link(&fs, &dir);
    let mut store = ProjectFolderStore::open_in(&fs, &folder.manifest_path).unwrap();
    let outside = Path::new("/mem/late-links/outside.json");
    let link = |rel: &str, content: &[u8]| {
        fs.write(outside, content).unwrap();
        fs.remove_file(&dir.join(rel)).unwrap();
        memory.link(&dir.join(rel), outside).unwrap();
    };
    let page = sorts[1].clone();
    let own = fs.read(&dir.join(&page)).unwrap();
    let loaded = store.load().unwrap().project;
    // The content the project read: a commit that takes it for its own file would write or remove it.
    link(&page, &own);
    let (mut edited, mut without) = (loaded.clone(), loaded.clone());
    edited.pages[0].name.push_str(" (edited)");
    without.pages.remove(0);
    let before = fs.read(&dir.join(INDEX_FILE)).unwrap();
    for next in [&edited, &without] {
        let error = store.commit(&Changeset::between(Some(&loaded), next).unwrap()).unwrap_err();
        assert!(error.contains("leads out"), "{error}");
    }
    assert!(fs.read(outside).unwrap() == own && fs.read(&dir.join(INDEX_FILE)).unwrap() == before, "nothing is written");
    fs.remove_file(&dir.join(&page)).unwrap();
    fs.write(&dir.join(&page), &own).unwrap();
    store.commit(&Changeset::between(Some(&loaded), &edited).unwrap()).unwrap();

    // A drawing still on disk: only what the open read is taken.
    let loaded = store.load().unwrap().project;
    let drawing = &sorts[2];
    let mut other: serde_json::Value = serde_json::from_slice(&fs.read(&dir.join(drawing)).unwrap()).unwrap();
    other["shapes"] = serde_json::json!([]);
    link(drawing, serde_json::to_string(&other).unwrap().as_bytes());
    let pg = loaded.pages.iter().find(|pg| storage::graphics::path(pg.id) == *drawing).unwrap();
    pg.graphics();
    assert!(pg.graphics_on_disk().unwrap().failed().is_some_and(|e| e.contains("leads out")));
}

/// #1736, with links on the disk: folders of the project, and the project folder itself.
#[test]
fn linked_folders_of_the_project_are_refused_and_a_linked_project_folder_opens() {
    let base = temp_dir("json-links");
    let native = |path: &Path| path.components().collect::<PathBuf>();
    let dir = base.join("plant");
    let (folder, project, _) = folder_to_link(&fsys::native(), &dir);
    let name = folder.manifest_path.file_name().unwrap().to_owned();
    link_folder(&dir, &base.join("linked"));
    let opens = || {
        for at in [&dir, &base.join("linked")] {
            assert!(ProjectFolder::open(&at.join(&name)).unwrap().load().unwrap().project == project, "{}", at.display());
        }
    };
    opens();
    let data = std::fs::read_dir(dir.join("data")).unwrap().map(|e| e.unwrap()).find(|e| e.path().is_dir()).map(|e| format!("data/{}", e.file_name().to_string_lossy()));
    for rel in ["pages".to_string(), "data".into(), "library".into(), "library/general".into(), "library/general/part".into()].into_iter().chain(data) {
        let (path, moved) = (native(&dir.join(&rel)), base.join("moved"));
        std::fs::rename(&path, &moved).unwrap();
        link_folder(&moved, &path);
        let before = disk(&moved);
        for at in [&dir, &base.join("linked")] {
            let folder = ProjectFolder::open(&at.join(&name)).unwrap();
            let error = folder.load().map(drop).unwrap_err();
            assert!(error.contains(&native(&at.join(&rel)).display().to_string()) && error.contains("leads out"), "{rel}: {error}");
            assert!(folder.save(&demo_project()).is_err_and(|e| e.contains("leads out")), "{rel}");
        }
        assert!(disk(&moved) == before, "{rel}: nothing is written behind the link");
        // Removes the link alone.
        std::fs::remove_dir(&path).or_else(|_| std::fs::remove_file(&path)).unwrap();
        std::fs::rename(&moved, &path).unwrap();
        opens();
    }
    let _ = std::fs::remove_dir(base.join("linked")).or_else(|_| std::fs::remove_file(base.join("linked")));
    let _ = std::fs::remove_dir_all(&base);
}

/// #1736, with a link on the disk: a folder of library items linked away while the project is open. The
/// watch takes none of them for removed, and a commit that removes one does not remove it behind the link.
#[test]
fn a_library_folder_linked_away_after_the_open_loses_no_items() {
    let base = temp_dir("late-library-link");
    let fs = fsys::native();
    let mut prj = demo_project();
    prj.symbols.push(crate::model::symlib::UserSymbol { key: "user:x".into(), name: "X".into(), ..Default::default() });
    let folder = ProjectFolder::create_in(&fs, &base.join("plant"), &prj).unwrap();
    let mut store = ProjectFolderStore::open_in(&fs, &folder.manifest_path).unwrap();
    let loaded = store.load().unwrap().project;
    let mut watch = crate::store::library_watch::Watch::default();
    assert!(watch.scan(&fs, &folder.manifest_path).is_empty());

    let (path, moved) = (base.join("plant/library/general/symbol").components().collect::<PathBuf>(), base.join("moved"));
    std::fs::rename(&path, &moved).unwrap();
    link_folder(&moved, &path);
    let before = disk(&moved);
    let changes = watch.scan(&fs, &folder.manifest_path);
    assert!(changes.changed.is_empty() && changes.removed.is_empty(), "{:?}", changes.removed);
    assert!(changes.refused.len() == 1 && changes.refused[0].contains("leads out"), "{:?}", changes.refused);

    let mut without = loaded.clone();
    without.symbols.retain(|symbol| symbol.key != "user:x");
    let error = store.commit(&Changeset::between(Some(&loaded), &without).unwrap()).unwrap_err();
    assert!(error.contains("leads out"), "{error}");
    assert!(disk(&moved) == before, "nothing is removed behind the link");
    std::fs::remove_dir(&path).or_else(|_| std::fs::remove_file(&path)).unwrap();
    let _ = std::fs::remove_dir_all(&base);
}

/// The files of the folder `dir` in memory, without its journal, caches and daily backup.
fn memory_files(fs: &Fs, dir: &Path) -> BTreeMap<String, Vec<u8>> {
    walk(&**fs, dir).into_iter().map(|path| (rel_path(dir, &path), fs.read(&path).unwrap())).filter(|(rel, _)| !volatile(rel)).collect()
}

fn manifest_of(files: &BTreeMap<String, Vec<u8>>) -> Manifest {
    serde_json::from_slice(files.iter().find(|(rel, _)| rel.ends_with(".oecproj")).unwrap().1).unwrap()
}

/// Makes the folder `dir` of `prj`, written by this version, one of layout 28: the items of the standards in the index.
fn as_layout_28(fs: &Fs, dir: &Path, prj: &Project) -> PathBuf {
    let manifest = walk(&**fs, dir).into_iter().find(|p| is_manifest(p)).unwrap();
    for path in walk(&**fs, &dir.join(LIBRARY)) {
        if library::standard_of(&rel_path(dir, &path)).is_some_and(|s| s != library::STANDARD) {
            fs.remove_file(&path).unwrap();
        }
    }
    let mut files = storage::split(prj).unwrap();
    library::extract_with(&mut files, |_| true, &prj.standards.libraries.keys().cloned().collect()).unwrap();
    fs.write(&dir.join(INDEX_FILE), &files[storage::INDEX]).unwrap();
    let mut json: serde_json::Value = serde_json::from_slice(&fs.read(&manifest).unwrap()).unwrap();
    (json["layout"], json["standards"]) = (28.into(), serde_json::json!(["general"]));
    fs.write(&manifest, json.to_string().as_bytes()).unwrap();
    forget(fs, &manifest);
    manifest
}

#[test]
fn a_folder_with_items_in_two_standards_saves_opens_and_saves_to_the_same_bytes() {
    let fs: Fs = fsys::MemoryFs::shared();
    let dir = PathBuf::from("/mem/two-standards");
    let prj = library::with_standards(demo_project());
    let folder = ProjectFolder::create_in(&fs, &dir, &prj).unwrap();
    let written = memory_files(&fs, &dir);
    assert_eq!(manifest_of(&written).standards, ["acme", "iec", "general"]);
    assert!(written.keys().any(|rel| rel.starts_with("library/acme/title_block/")) && written.keys().any(|rel| rel.starts_with("library/iec/plot_frame/")));
    let read = folder.load().unwrap().project;
    assert_eq!(read.standards, prj.standards);
    assert_eq!(folder.save(&read).unwrap().changed, 0);
    assert_eq!(memory_files(&fs, &dir), written);
    // An archive holds them and gives the same project.
    let bytes = folder.archive_with(&read, &ArchiveOptions::default(), Vec::new()).unwrap();
    assert_eq!(archive::read_project(&bytes).unwrap().0.standards, prj.standards);
    let (unpacked, _) = ProjectFolder::unpack_in(&fs, &bytes, Path::new("/mem/two-standards-unpacked")).unwrap();
    assert_eq!(unpacked.load().unwrap().project.standards, prj.standards);
}

#[test]
fn a_commit_writes_the_items_of_a_standard_and_names_it_in_the_manifest() {
    let fs: Fs = fsys::MemoryFs::shared();
    let manifest = PathBuf::from("/mem/commit-standards/plant.oecproj");
    let dir = manifest.parent().unwrap();
    let mut store = ProjectFolderStore::create_in(&fs, &manifest, &demo_project()).unwrap();
    assert_eq!(manifest_of(&memory_files(&fs, dir)).standards, ["general"]);
    let plain = store.load().unwrap().project;
    let prj = library::with_standards(plain.clone());
    store.commit(&Changeset::between(Some(&plain), &prj).unwrap()).unwrap();
    let files = memory_files(&fs, dir);
    assert_eq!(manifest_of(&files).standards, ["acme", "iec", "general"]);
    let opened = || ProjectFolderStore::open_in(&fs, &manifest).unwrap().load().unwrap().project;
    assert_eq!(opened().standards, prj.standards);
    // One item changed: its file alone.
    let mut changed = prj.clone();
    changed.standards.libraries.get_mut("acme").unwrap().title_block[1].items.push(serde_json::from_str(r#"{"type": "Text", "pos": {"x": 1, "y": 2}, "text": "T", "size": 2, "anchor": "Left"}"#).unwrap());
    store.commit(&Changeset::between(Some(&prj), &changed).unwrap()).unwrap();
    let after = memory_files(&fs, dir);
    let differ: Vec<&String> = after.iter().filter(|(rel, content)| files.get(*rel) != Some(content)).map(|(rel, _)| rel).collect();
    assert_eq!(differ, [&format!("library/acme/title_block/{}.json", storage::file_stem("Cover"))]);
    // The standards gone, their files and names go too.
    let mut gone = changed.clone();
    gone.standards = Default::default();
    store.commit(&Changeset::between(Some(&changed), &gone).unwrap()).unwrap();
    let last = memory_files(&fs, dir);
    assert_eq!(manifest_of(&last).standards, ["general"]);
    assert!(!last.keys().any(|rel| rel.starts_with("library/acme/") || rel.starts_with("library/iec/")));
    assert!(opened().standards.is_default());
}

#[test]
fn a_commit_that_writes_the_index_leaves_the_files_of_items_it_does_not_change() {
    let fs: Fs = fsys::MemoryFs::shared();
    let manifest = PathBuf::from("/mem/commit-foreign-item/plant.oecproj");
    let mut store = ProjectFolderStore::create_in(&fs, &manifest, &library::with_standards(demo_project())).unwrap();
    let prj = store.load().unwrap().project;
    // Another program left a file of `acme` that is not taken.
    let broken = manifest.with_file_name(format!("library/acme/title_block/{}.json", storage::file_stem("Client")));
    fs.write(&broken, b"{").unwrap();
    let mut next = prj.clone();
    next.standards.libraries.get_mut("iec").unwrap().title_block[0].name = "Client 2".into();
    let saved = store.commit_counted(&Changeset::between(Some(&prj), &next).unwrap()).unwrap();
    assert_eq!((saved.foreign, fs.read(&broken).unwrap()), (0, b"{".to_vec()));
}

#[test]
fn the_first_save_of_a_folder_of_layout_28_moves_the_items_of_the_standards_into_files() {
    let fs: Fs = fsys::MemoryFs::shared();
    let dir = PathBuf::from("/mem/layout-28");
    let prj = library::with_standards(demo_project());
    let current = {
        ProjectFolder::create_in(&fs, &dir, &prj).unwrap();
        memory_files(&fs, &dir)
    };
    let manifest = as_layout_28(&fs, &dir, &prj);
    assert!(unnamed_folders(&*fs, &manifest).is_empty());
    let folder = ProjectFolder::open_in(&fs, &manifest).unwrap();
    let read = folder.load().unwrap().project;
    assert_eq!(read.standards, prj.standards);
    folder.save(&read).unwrap();
    assert_eq!(memory_files(&fs, &dir), current);
}

#[test]
fn a_foreign_folder_of_a_standard_in_an_older_folder_is_kept_told_and_not_read() {
    let fs: Fs = fsys::MemoryFs::shared();
    let dir = PathBuf::from("/mem/foreign-standard");
    // The project has items in `iec` and `acme`; somebody put a library folder `acme` beside them.
    let prj = library::with_standards(demo_project());
    ProjectFolder::create_in(&fs, &dir, &prj).unwrap();
    let foreign = format!("library/acme/title_block/{}.json", storage::file_stem("Foreign"));
    let content = br#"{"format": 1, "id": "", "kind": "title_block", "standard": "acme", "key": "Foreign", "name": "Foreign", "item": {"name": "Foreign"}}"#;
    let manifest = as_layout_28(&fs, &dir, &prj);
    fs.create_dir_all(dir.join(&foreign).parent().unwrap()).unwrap();
    fs.write(&dir.join(&foreign), content).unwrap();
    let before = memory_files(&fs, &dir);
    let folder = ProjectFolder::open_in(&fs, &manifest).unwrap();
    let read = folder.load().unwrap().project;
    assert_eq!(read.standards, prj.standards);
    assert_eq!(memory_files(&fs, &dir), before, "opening writes nothing");
    assert_eq!(unnamed_folders(&*fs, &manifest), BTreeSet::from(["library/acme".to_string()]));
    // A save names and files `iec`; the items of `acme` stay in the index, the foreign file as it is.
    assert_eq!(folder.save(&read).unwrap().foreign, 0);
    let files = memory_files(&fs, &dir);
    assert_eq!(manifest_of(&files).standards, ["iec", "general"]);
    assert_eq!(files.keys().filter(|rel| rel.starts_with("library/acme/")).collect::<Vec<_>>(), [&foreign]);
    assert_eq!(files[&foreign], content);
    let folder = ProjectFolder::open_in(&fs, &manifest).unwrap();
    let again = folder.load().unwrap().project;
    assert_eq!(again.standards, prj.standards);
    // An archive has both, and reads as the folder does.
    let bytes = folder.archive_with(&again, &ArchiveOptions::default(), Vec::new()).unwrap();
    assert_eq!(archive::read_project(&bytes).unwrap().0.standards, prj.standards);
    // The foreign file gone, the next save files `acme` too.
    fs.remove_file(&dir.join(&foreign)).unwrap();
    folder.save(&again).unwrap();
    assert_eq!(manifest_of(&memory_files(&fs, &dir)).standards, ["acme", "iec", "general"]);
    assert_eq!(ProjectFolder::open_in(&fs, &manifest).unwrap().load().unwrap().project.standards, prj.standards);
}

#[test]
fn a_standard_another_program_added_stays_named_in_the_manifest() {
    let fs: Fs = fsys::MemoryFs::shared();
    let dir = PathBuf::from("/mem/pulled-standard");
    let folder = ProjectFolder::create_in(&fs, &dir, &demo_project()).unwrap();
    let read = folder.load().unwrap().project;
    // A pull brings the files of `acme` and the manifest that names it, while the project is open.
    let manifest = walk(&*fs, &dir).into_iter().find(|p| is_manifest(p)).unwrap();
    let mut json: serde_json::Value = serde_json::from_slice(&fs.read(&manifest).unwrap()).unwrap();
    json["standards"] = serde_json::json!(["acme", "general"]);
    fs.write(&manifest, json.to_string().as_bytes()).unwrap();
    let path = dir.join(format!("library/acme/title_block/{}.json", storage::file_stem("Pulled")));
    fs.create_dir_all(path.parent().unwrap()).unwrap();
    fs.write(&path, br#"{"format": 1, "id": "", "kind": "title_block", "standard": "acme", "key": "Pulled", "name": "Pulled", "item": {"name": "Pulled"}}"#).unwrap();
    assert_eq!(folder.save(&read).unwrap().foreign, 1, "kept as another program's");
    assert_eq!(manifest_of(&memory_files(&fs, &dir)).standards, ["acme", "general"]);
    let next = ProjectFolder::open_in(&fs, &manifest).unwrap().load().unwrap().project;
    assert_eq!(next.standards.libraries["acme"].title_block[0].name, "Pulled");
}

#[test]
fn every_writer_of_a_folder_waits_until_another_program_has_written_it() {
    let dir = temp_dir("turns").join("plant");
    let prj = demo_project();
    ProjectFolder::create(&dir, &prj).unwrap();
    let manifest = manifest_in(&dir);
    let edited = |name: &str| {
        let mut next = prj.clone();
        next.info.name = name.into();
        next
    };
    let commit = || {
        let mut store = ProjectFolderStore::open(&manifest).unwrap();
        let read = store.load().unwrap().project;
        let changes = store.changes(Some(&read), &edited("Commit"), false).unwrap();
        store.commit(&changes).map(|_| ())
    };
    let save = || ProjectFolder::open(&manifest).unwrap().save(&edited("Save")).map(|_| ());
    let renew = || renew_id(&manifest).map(|_| ());
    type Write<'a> = &'a dyn Fn() -> Result<(), String>;
    let writers: [(&str, Write); 3] = [("commit", &commit), ("save", &save), ("new id", &renew)];
    for (name, write) in writers {
        let held = fold::turn(&fsys::Native, &dir).unwrap();
        let written = std::sync::atomic::AtomicBool::new(false);
        let before = disk(&dir);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(300));
                assert!(!written.load(std::sync::atomic::Ordering::SeqCst) && disk(&dir) == before, "{name} did not wait");
                drop(held);
            });
            write().unwrap();
            written.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        assert!(disk(&dir) != before, "{name}");
    }
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_commit_of_a_project_as_read_sees_every_file_another_program_changed() {
    let dir = temp_dir("as-read").join("plant");
    ProjectFolder::create(&dir, &demo_project()).unwrap();
    // A file no reader takes was there before: no change.
    std::fs::write(dir.join("pages/1.json.orig"), "left by a merge tool").unwrap();
    let manifest = manifest_in(&dir);
    let commit = |theirs: &dyn Fn()| {
        let mut store = ProjectFolderStore::open(&manifest).unwrap().whole().as_read();
        let read = store.load().unwrap().project;
        theirs();
        let mut next = read.clone();
        next.info.name.push('+');
        let changes = store.changes(Some(&read), &next, false).unwrap();
        store.commit_with(&changes, None).map(|_| next.info.name).map_err(|e| crate::error_kind::kind_of(&e))
    };
    let name = || ProjectFolder::open(&manifest).unwrap().peek().unwrap().project.info.name;
    let first = commit(&|| ()).unwrap();
    assert_eq!(name(), first);
    // Another page, which no file of this commit names.
    let other = || {
        let folder = ProjectFolder::open(&manifest).unwrap();
        let mut prj = folder.peek().unwrap().project;
        let id = prj.next_id;
        let mut page = prj.pages[0].clone();
        (page.id, page.name) = (id, "Another".into());
        prj.pages.push(page);
        for (rel, content) in storage::split(&prj).unwrap().into_iter().filter(|(rel, _)| rel.contains(&format!("{id}"))) {
            std::fs::create_dir_all(dir.join(&rel).parent().unwrap()).unwrap();
            std::fs::write(dir.join(rel), content).unwrap();
        }
    };
    let before = library_files(&dir).len();
    assert_eq!(commit(&other), Err(crate::error_kind::ErrorKind::ChangedElsewhere));
    assert_eq!((name(), library_files(&dir).len()), (first, before), "nothing is written");
    // Read again, it goes.
    commit(&|| ()).unwrap();
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn a_folder_that_was_moved_away_is_not_made_again_by_a_commit() {
    let dir = temp_dir("moved-away").join("plant");
    ProjectFolder::create(&dir, &demo_project()).unwrap();
    let manifest = manifest_in(&dir);
    let mut store = ProjectFolderStore::open(&manifest).unwrap();
    let read = store.load().unwrap().project;
    let mut next = read.clone();
    next.info.name = "Next".into();
    let changes = store.changes(Some(&read), &next, false).unwrap();
    let moved = dir.with_file_name("moved");
    std::fs::rename(&dir, &moved).unwrap();
    let e = store.commit(&changes).unwrap_err();
    assert_eq!(crate::error_kind::kind_of(&e), crate::error_kind::ErrorKind::ChangedElsewhere, "{e}");
    assert!(!dir.exists(), "{:?}", walk(&fsys::Native, &dir));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A program that opened a shared folder before the host took its lease writes without one.
#[test]
fn a_host_under_a_lease_waits_for_a_program_without_one_but_not_for_long() {
    use super::super::lease;
    let dir = temp_dir("host-turn").join("plant");
    ProjectFolder::create(&dir, &demo_project()).unwrap();
    let fs = fsys::native();
    let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let lease::Claim::Host(taken) = lease::claim(fs.clone(), &dir, lease::SessionFile::default(), now(), lease::Times::default()).unwrap() else { panic!("hosts") };
    let mut store = ProjectFolderStore::open(&manifest_in(&dir)).unwrap();
    store.stage_under(lease::Held::with_clock(taken, now));
    let name = || first_page_name(&fs, &dir);
    let before = name();
    let held = fold::turn(&*fs, &dir).unwrap();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(300));
            assert_eq!(name(), before, "it did not wait");
            drop(held);
        });
        renamed(&mut store, "Host").unwrap();
    });
    assert_eq!(name(), "Host");
    // One that hangs does not stop the host.
    let _held = fold::turn(&*fs, &dir).unwrap();
    renamed(&mut store, "Host again").unwrap();
    assert_eq!(name(), "Host again");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// A folder with a part whose front view holds a number too large for its field, as versions before wrote and opened it.
fn folder_with_a_large_number(name: &str) -> (PathBuf, PathBuf) {
    let dir = temp_dir(name).join("plant");
    let mut prj = demo_project();
    let line = openecraft_parts::Prim2d::Line { a: [0.0; 2], b: [1.0, 77.125] };
    prj.parts[0].model_2d = Some(openecraft_parts::Shared::new(openecraft_parts::Model2d { prims: vec![line], ..Default::default() }));
    prj.parts[0].number = "ODD-1".into();
    ProjectFolder::create(&dir, &prj).unwrap();
    let files = disk(&dir);
    let (file, content) = files.iter().find(|(name, content)| name.ends_with(".json") && String::from_utf8_lossy(content).contains("\"ODD-1\"") && String::from_utf8_lossy(content).contains("77.125")).unwrap();
    std::fs::write(dir.join(file), String::from_utf8_lossy(content).replace("77.125", "1e39")).unwrap();
    let _ = std::fs::remove_dir_all(dir.join(".cache"));
    (dir.clone(), dir.join(file))
}

/// Found in the review of #2154: the folder opened, and a change of something else of the part wrote `null` for the number,
/// after which the folder did not open again.
#[test]
fn a_change_beside_a_number_too_large_never_makes_a_folder_unreadable() {
    let (dir, file) = folder_with_a_large_number("large-number");
    let manifest = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).find(|p| is_manifest(p)).unwrap();
    let folder = ProjectFolder::open(&manifest).unwrap();
    let loaded = folder.load().unwrap();
    let note = loaded.conversion.message().unwrap();
    assert!(note.contains("ODD-1") && note.contains("model_2d.prims[0].b[1]"), "{note}");
    let before = disk(&dir);
    let mut prj = loaded.project.clone();
    prj.parts[0].width += 1.0;
    let saves = [folder.save(&prj).map(|_| ()), Changeset::between(Some(&loaded.project), &prj).map(|_| ())];
    for saved in saves {
        let e = saved.unwrap_err();
        assert!(e.contains("ODD-1") && e.contains("not a finite number"), "{e}");
    }
    assert_eq!(disk(&dir), before, "nothing is written");
    // What does not hold the number is saved.
    let mut other = loaded.project.clone();
    other.pages[0].name = "Edited".into();
    folder.commit(&Changeset::between(Some(&loaded.project), &other).unwrap()).unwrap();
    assert_eq!(ProjectFolder::open(&manifest).unwrap().load().unwrap().project.pages[0].name, "Edited");
    // Corrected, the part is saved too.
    prj.parts[0].model_2d = None;
    prj.pages[0].name = "Edited".into();
    folder.save(&prj).unwrap();
    let again = ProjectFolder::open(&manifest).unwrap().load().unwrap();
    assert!(again.conversion.message().is_none() && again.project.parts[0].width == prj.parts[0].width);
    // A folder that lacks the number names the file, which can be put back alone.
    let text = std::fs::read_to_string(&file).unwrap();
    let mut part: serde_json::Value = serde_json::from_str(&text).unwrap();
    *part.pointer_mut("/item/width").unwrap() = serde_json::Value::Null;
    std::fs::write(&file, part.to_string()).unwrap();
    let e = ProjectFolder::open(&manifest).unwrap().load().err().unwrap();
    let rel = file.strip_prefix(&dir).unwrap().to_string_lossy().replace('\\', "/");
    assert!(e.contains(&rel) && e.contains("ODD-1") && e.contains("width"), "{e}");
}
