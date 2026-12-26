use super::*;
use crate::fsys::MemoryFs;
use crate::sample::demo_project;
use crate::store::layout::with_open_cache;
use crate::store::{ProjectFolderStore, ProjectStore};
use std::sync::Arc;

const MANIFEST: &str = "/mem/results/plant/Plant.oecproj";

fn ctx(secret: &str, build: &str) -> Context {
    Context::new(secret.as_bytes(), build)
}

/// The place of the user `secret` and the build `build` in the folder of [`MANIFEST`], opened to edit.
fn place(fs: &Fs, secret: &str, build: &str) -> Place {
    with_open_cache(ctx(secret, build), || {
        let store = ProjectFolderStore::open_in(fs, Path::new(MANIFEST)).unwrap();
        store.load().unwrap();
        store.results().unwrap()
    })
}

fn folder() -> Fs {
    let fs: Fs = Arc::new(MemoryFs::default());
    ProjectFolderStore::create_in(&fs, Path::new(MANIFEST), &demo_project()).unwrap();
    fs
}

fn results() -> Results {
    Results::from([("a".to_string(), b"one".to_vec()), ("b".to_string(), Vec::new())])
}

fn path(place: &Place) -> PathBuf {
    Path::new(MANIFEST).parent().unwrap().join(place.file())
}

#[test]
fn results_are_read_back_by_the_user_and_the_build_that_wrote_them_only() {
    let fs = folder();
    let mine = place(&fs, "me", "build 1");
    assert_eq!(mine.read(), Results::new(), "no cache yet");
    assert_eq!(mine.write(|| Some(results())).run(&|| false), Ok(true));
    assert_eq!(mine.read(), results());
    assert_eq!(place(&fs, "me", "build 1").read(), results());
    assert_eq!(place(&fs, "me", "build 2").read(), Results::new(), "another build");
    let other = place(&fs, "other", "build 1");
    assert_ne!(other.file(), mine.file());
    assert_eq!(other.read(), Results::new());
    // The file of another user under the own name: its hash has another key.
    assert_eq!(other.write(|| Some(Results::new())).run(&|| false), Ok(true));
    fs.write(&path(&mine), &fs.read(&path(&other)).unwrap()).unwrap();
    assert_eq!(mine.read(), Results::new());
}

#[test]
fn a_damaged_or_foreign_cache_is_a_miss() {
    let fs = folder();
    let place = place(&fs, "me", "build");
    place.write(|| Some(results())).run(&|| false).unwrap();
    let good = fs.read(&path(&place)).unwrap();
    let mut flipped = good.clone();
    *flipped.last_mut().unwrap() ^= 1;
    let open = fs.read(&Path::new(MANIFEST).parent().unwrap().join(ctx("me", "build").file())).unwrap();
    // One bit changed, cut short, longer, empty, and the open cache of the same user.
    for bytes in [flipped, good[..good.len() - 1].to_vec(), [good.as_slice(), b"x"].concat(), Vec::new(), open] {
        fs.write(&path(&place), &bytes).unwrap();
        assert_eq!(place.read(), Results::new());
    }
    place.write(|| Some(results())).run(&|| false).unwrap();
    assert_eq!(place.read(), results(), "written anew");
}

/// The write of the results and that of the open cache of one folder do not stop each other; a
/// newer write of the results stops the one before.
#[test]
fn the_newest_write_of_the_results_wins_beside_the_open_cache() {
    let fs = folder();
    let place = place(&fs, "me", "build");
    let open = Write::new(&*fs, Path::new(MANIFEST).parent().unwrap(), |stop| Ok(!stop()));
    let old = place.write(|| Some(Results::new()));
    let new = place.write(|| Some(results()));
    assert_eq!(open.run(&|| false), Ok(true));
    assert_eq!(new.run(&|| false), Ok(true));
    assert_eq!(old.run(&|| false), Err(cache::STOPPED.into()));
    assert_eq!(place.read(), results());
}

/// A reader never writes a cache, and one without a build ID has none.
#[test]
fn a_folder_not_opened_to_edit_has_no_results() {
    let fs = folder();
    let open = || ProjectFolderStore::open_in(&fs, Path::new(MANIFEST)).unwrap();
    let copy: Fs = Arc::new(MemoryFs::default());
    ProjectFolderStore::create_in(&copy, Path::new(MANIFEST), &demo_project()).unwrap();
    assert!(open().results().is_none(), "no context");
    assert!(with_open_cache(ctx("me", "build"), || open().without_copies().results()).is_none());
}

#[test]
fn the_keys_name_everything_the_project_holds() {
    let prj = demo_project();
    let keys = Keys::of(&prj, "en").unwrap();
    assert_eq!(Keys::of(&prj.clone(), "en").unwrap(), keys);
    let changed = |edit: fn(&mut Project)| {
        let mut other = prj.clone();
        edit(&mut other);
        let other = Keys::of(&other, "en").unwrap();
        assert_ne!(other.project, keys.project);
        (0..keys.pages.len()).filter(|i| other.pages[*i] != keys.pages[*i]).collect::<Vec<_>>()
    };
    let all: Vec<usize> = (0..prj.pages.len()).collect();
    assert_eq!(changed(|p| p.pages[1].name.push('x')), [1]);
    assert_eq!(changed(|p| p.pages[1].graphics_mut().shapes_mut().push(Default::default())), [1], "its drawing");
    assert!(changed(|p| p.parts[0].description.push('x')).is_empty(), "a part is not of a page");
    assert!(changed(|p| p.revisions.push(crate::model::revision::Revision { pages: crate::model::revision::Snapshot(Arc::new(vec![p.pages[0].clone()].into())), ..Default::default() })).is_empty());
    let other = Keys::of(&prj, "de").unwrap();
    assert!(other.project != keys.project && all.iter().all(|i| other.pages[*i] != keys.pages[*i]));
}
