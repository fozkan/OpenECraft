use super::*;
use crate::store::ProjectFolder;
use crate::archive::ArchiveOptions;
use crate::model::Project;
use crate::project_copy;

fn project(name: &str) -> Project {
    let mut prj = crate::sample::demo_project();
    prj.info.name = name.into();
    prj
}

/// A project folder `dir` in memory with the archive of it.
fn folder(fs: &Fs, dir: &Path, prj: &Project) -> Vec<u8> {
    ProjectFolder::create_in(fs, dir, prj).unwrap().archive_with(prj, &ArchiveOptions { date: "2027-01-01".into(), ..Default::default() }, Vec::new()).unwrap()
}

fn memory() -> Fs {
    Arc::new(MemoryFs::new())
}

fn names(fs: &Fs, dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs.list(dir).unwrap().into_iter().map(|e| e.name).collect();
    names.sort();
    names
}

#[test]
fn an_archive_goes_into_a_new_folder_with_every_file_new() {
    let fs = memory();
    let prj = project("Plant");
    let bytes = folder(&fs, Path::new("/work/plant"), &prj);
    let to = Path::new("/work/back");
    let plan = plan_in(&fs, &bytes, to).unwrap();
    assert!(plan.refused.is_none() && plan.there.is_none());
    assert_eq!((plan.count(Change::New), plan.manifest.name.as_str()), (plan.items.len(), "Plant"));
    assert!(plan.items.iter().any(|i| i.name == "project.json" && i.bytes > 0));
    assert!(!fs.exists(to), "a look writes nothing");
    let done = restore_in(&fs, &bytes, to, false).unwrap();
    assert!(done.kept.is_none() && fs.is_file(&done.path), "{done:?}");
    assert!(ProjectFolder::open_in(&fs, &done.path).unwrap().load().unwrap().project.pages.len() == prj.pages.len());
}

#[test]
fn a_project_in_the_folder_is_compared_and_kept_beside_it() {
    let fs = memory();
    let dir = Path::new("/work/plant");
    let bytes = folder(&fs, dir, &project("Plant"));
    let same = plan_in(&fs, &bytes, dir).unwrap();
    assert_eq!((same.count(Change::Replaced), same.count(Change::Removed), same.count(Change::New)), (0, 0, 0), "{:?}", same.items);
    // Changed, and a file the archive lacks.
    fs.write(&dir.join("project.json"), b"{}").unwrap();
    fs.create_dir_all(&dir.join("models")).unwrap();
    fs.write(&dir.join("models/new.stl"), b"solid").unwrap();
    let plan = plan_in(&fs, &bytes, dir).unwrap();
    assert_eq!(plan.items[0], Item { name: "project.json".into(), bytes: plan.items[0].bytes, change: Change::Replaced });
    assert_eq!(plan.items[1], Item { name: "models/new.stl".into(), bytes: 5, change: Change::Removed });
    // Only when asked for.
    assert!(restore_in(&fs, &bytes, dir, false).is_err());
    assert_eq!(fs.read(&dir.join("project.json")).unwrap(), b"{}");
    let done = restore_in(&fs, &bytes, dir, true).unwrap();
    let kept = done.kept.unwrap();
    assert_eq!(fs.read(&kept.join("models/new.stl")).unwrap(), b"solid");
    assert_eq!(fs.read(&kept.join("project.json")).unwrap(), b"{}");
    assert!(!fs.exists(&dir.join("models/new.stl")));
    assert!(ProjectFolder::open_in(&fs, &done.path).unwrap().load().is_ok());
    assert!(done.messages.iter().any(|m| m.contains(&kept.display().to_string())), "{:?}", done.messages);
    // A second one of the day keeps the first copy.
    let again = restore_in(&fs, &bytes, dir, true).unwrap().kept.unwrap();
    assert!(again != kept && fs.exists(&kept) && fs.exists(&again));
}

#[test]
fn a_folder_of_other_files_a_repository_and_a_damaged_archive_are_refused() {
    let fs = memory();
    let bytes = folder(&fs, Path::new("/work/plant"), &project("Plant"));
    let other = Path::new("/work/photos");
    fs.create_dir_all(other).unwrap();
    fs.write(&other.join("a.jpg"), b"x").unwrap();
    assert!(plan_in(&fs, &bytes, other).unwrap().refused.unwrap().contains("not empty"));
    assert!(restore_in(&fs, &bytes, other, true).is_err());
    assert_eq!(names(&fs, other), ["a.jpg"]);
    let plant = Path::new("/work/plant");
    fs.create_dir_all(&plant.join(".git")).unwrap();
    assert!(restore_in(&fs, &bytes, plant, true).unwrap_err().contains("git repository"));
    let before = names(&fs, Path::new("/work"));
    assert!(restore_in(&fs, &bytes[..bytes.len() / 2], plant, true).is_err());
    assert!(restore_in(&fs, b"no archive", Path::new("/work/new"), false).is_err());
    assert_eq!(names(&fs, Path::new("/work")), before);
}

#[test]
fn an_archive_of_a_part_says_so_and_has_a_project_id_of_its_own() {
    let fs = memory();
    let prj = project("Plant");
    let dir = Path::new("/work/plant");
    let source = ProjectFolder::create_in(&fs, dir, &prj).unwrap();
    for scope in [Scope::WithoutReports, Scope::HeaderOnly] {
        let bytes = project_copy::archive_scoped(&prj, scope, &ArchiveOptions::default(), Vec::new(), |opts, reports| source.archive_with(&prj, opts, reports)).unwrap();
        let plan = plan_in(&fs, &bytes, Path::new("/work/part")).unwrap();
        assert_eq!(plan.manifest.scope, scope.key());
        assert!(plan.notes.iter().any(|n| n.contains(scope.title())), "{:?}", plan.notes);
        // A project without a folder too.
        let bytes = project_copy::archive_scoped(&prj, scope, &ArchiveOptions::default(), Vec::new(), |opts, reports| archive::archive_with(&prj, opts, reports)).unwrap();
        assert_eq!(plan_in(&fs, &bytes, Path::new("/work/part")).unwrap().manifest.scope, scope.key());
    }
    let whole = project_copy::archive_scoped(&prj, Scope::Full, &ArchiveOptions::default(), Vec::new(), |opts, reports| source.archive_with(&prj, opts, reports)).unwrap();
    let plan = plan_in(&fs, &whole, Path::new("/work/part")).unwrap();
    assert!(plan.manifest.scope.is_empty() && plan.notes.is_empty(), "{:?}", plan.notes);
}

#[test]
fn a_project_set_aside_comes_back_whether_or_not_the_restore_wrote_something() {
    let fs = memory();
    let dir = Path::new("/work/plant");
    folder(&fs, dir, &project("Plant"));
    let before = names(&fs, dir);
    for wrote in [false, true] {
        let (whole, kept) = set_aside(&*fs, dir).unwrap();
        assert!(!fs.exists(dir) && fs.exists(&kept));
        if wrote {
            fs.create_dir_all(&dir.join("pages")).unwrap();
            fs.write(&dir.join("pages/half.json"), b"{").unwrap();
        }
        put_back(&*fs, &kept, &whole).unwrap();
        assert_eq!(names(&fs, dir), before);
        assert!(!fs.exists(&kept));
    }
}
