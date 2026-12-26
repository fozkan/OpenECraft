use super::*;
use crate::archive::{archive_with, FOLDER_ARCHIVE};
use crate::fsys::MemoryFs;
use crate::sample::demo_project;
use crate::store::{conformance, ProjectFolder};
use crate::zip::{read_zip, ZipWriter};

fn memory() -> (Fs, PathBuf) {
    let fs: Fs = MemoryFs::shared();
    fs.create_dir_all(Path::new("/mem")).unwrap();
    (fs, PathBuf::from("/mem/plant.oecz"))
}

fn renamed(prj: &Project, page: usize, name: &str) -> Project {
    let mut prj = prj.clone();
    prj.pages[page].name = name.into();
    prj
}

#[test]
fn the_archive_store_conforms() {
    let (fs, path) = memory();
    conformance::suite(&demo_project(), |prj| ArchiveStore::create_in(&fs, &path, prj).unwrap(), |_| ArchiveStore::open_in(&fs, &path).unwrap());
}

/// A commit writes the bytes an archive of the same project made anew has.
#[test]
fn a_saved_archive_is_the_archive_of_the_project() {
    let (fs, path) = memory();
    let prj = demo_project();
    let opts = ArchiveOptions { comment: "As built".into(), date: "2026-12-24".into(), pdf: Some(|_, _| "%PDF".into()), ..Default::default() };
    ArchiveStore::write_in(&fs, &path, &prj, &opts, Vec::new()).unwrap();
    assert_eq!(fs.read(&path).unwrap(), archive_with(&prj, &opts, Vec::new()).unwrap());
    let mut store = ArchiveStore::open_in(&fs, &path).unwrap();
    let new = renamed(&store.load().unwrap().project, 0, "Changed");
    store.save(&new).unwrap();
    // The date and the comment stay; the PDF showed the project of before.
    let made = archive_with(&new, &ArchiveOptions { pdf: None, ..opts }, Vec::new()).unwrap();
    assert!(fs.read(&path).unwrap() == made);
    assert_eq!((store.manifest().comment.as_str(), store.manifest().archived.as_str()), ("As built", "2026-12-24"));
    assert!(!store.manifest().files.iter().any(|f| f == archive::PDF_FILE));
}

#[test]
fn a_commit_never_writes_over_an_archive_another_program_changed() {
    let (fs, path) = memory();
    let prj = demo_project();
    let mut store = ArchiveStore::create_in(&fs, &path, &prj).unwrap();
    let theirs = archive_with(&renamed(&prj, 0, "Theirs"), &ArchiveOptions::default(), Vec::new()).unwrap();
    fs.write(&path, &theirs).unwrap();
    // Nothing is written, so it is no save with files kept (`Saved::foreign`) either.
    assert!(store.save_counted(&renamed(&prj, 1, "Mine")).is_err());
    assert_eq!((store.saved(), store.meta().revision), (Saved::default(), 0));
    assert!(fs.read(&path).unwrap() == theirs);
}

#[test]
fn a_failed_commit_leaves_the_archive_as_it_was() {
    let (fs, path) = memory();
    let prj = demo_project();
    let mut store = ArchiveStore::create_in(&fs, &path, &prj).unwrap();
    let (before, meta) = (fs.read(&path).unwrap(), store.meta());
    fs.create_dir_all(Path::new("/mem/plant.oecz.tmp")).unwrap();
    assert!(store.save(&renamed(&prj, 0, "Changed")).is_err());
    assert!(fs.read(&path).unwrap() == before && store.meta() == meta);
    assert_eq!(store.load().unwrap().project.pages[0].name, prj.pages[0].name);
}

#[test]
fn an_archive_of_version_1_gets_split_files_with_its_first_commit() {
    let (fs, path) = memory();
    let prj = demo_project();
    let mut zip = ZipWriter::new("");
    zip.add("project.oec", prj.to_json().as_bytes());
    fs.write(&path, &zip.finish()).unwrap();
    let mut store = ArchiveStore::open_in(&fs, &path).unwrap();
    assert!(store.load().unwrap().project == prj);
    let new = renamed(&prj, 0, "Changed");
    store.save(&new).unwrap();
    let store = ArchiveStore::open_in(&fs, &path).unwrap();
    assert_eq!(store.load().unwrap().project.pages, new.pages);
    let names: Vec<String> = read_zip(&fs.read(&path).unwrap()).unwrap().into_iter().map(|(name, _)| name).collect();
    assert!(names.iter().any(|n| n == storage::INDEX) && !names.iter().any(|n| n == "project.oec"), "{names:?}");
}

#[test]
fn the_archive_of_a_project_folder_is_read_and_never_written() {
    let (fs, path) = memory();
    let prj = demo_project();
    let folder = ProjectFolder::create_in(&fs, Path::new("/mem/Plant"), &prj).unwrap();
    let bytes = folder.archive_with(&prj, &ArchiveOptions::default(), Vec::new()).unwrap();
    fs.write(&path, &bytes).unwrap();
    let mut store = ArchiveStore::open_in(&fs, &path).unwrap();
    assert!(store.manifest().version >= FOLDER_ARCHIVE);
    let read = store.load().unwrap().project;
    assert_eq!(read.pages, prj.pages);
    assert!(store.save(&renamed(&read, 0, "Changed")).is_err());
    assert!(fs.read(&path).unwrap() == bytes);
}
