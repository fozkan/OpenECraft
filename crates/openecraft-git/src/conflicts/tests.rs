use super::*;
use crate::foreign::{foreign, Answers};
use crate::sync::take_back;
use crate::testing::Repo;
use openecraft_core::sample::demo_project;
use openecraft_core::storage::merge::Side;
use openecraft_core::store::{FolderStore, ProjectFolder, ProjectStore};
use std::time::{Duration, Instant};

/// A repository with the project in its first commit on `start`, and its manifest.
fn repo(name: &str) -> Option<(Repo, String)> {
    let repo = Repo::new(&format!("conflicts-{name}"))?;
    ProjectFolder::create(&repo.folder(), &demo_project()).unwrap();
    let manifest = std::fs::read_dir(repo.folder()).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    repo.commit("first");
    Some((repo, manifest.file_name().unwrap().to_str().unwrap().to_string()))
}

fn load(repo: &Repo, entry: &str) -> Project {
    ProjectFolder::open(&repo.folder().join(entry)).unwrap().load().unwrap().project
}

/// Merges a commit with `theirs` into one with `ours`, both made of the first one, without the merge driver: git leaves its
/// marks in the files or our side.
fn merge(repo: &Repo, entry: &str, ours: impl FnOnce(&mut Project), theirs: impl FnOnce(&mut Project)) {
    let commit = |edit: &mut dyn FnMut(&mut Project), message: &str| {
        let folder = ProjectFolder::open(&repo.folder().join(entry)).unwrap();
        let mut prj = folder.load().unwrap().project;
        edit(&mut prj);
        folder.save(&prj).unwrap();
        repo.commit(message);
    };
    let (mut ours, mut theirs) = (Some(ours), Some(theirs));
    repo.git(&["checkout", "-q", "-b", "other"]);
    commit(&mut |prj| theirs.take().unwrap()(prj), "theirs");
    repo.git(&["checkout", "-q", "start"]);
    commit(&mut |prj| ours.take().unwrap()(prj), "ours");
    assert!(git(&repo.0, &["merge", "-q", "other"], None).is_err(), "a conflict");
}

fn describe(prj: &mut Project, page: usize, text: &str) {
    let id = prj.pages[page].id;
    prj.pages.iter_mut().filter(|pg| pg.id == id).for_each(|pg| pg.description = text.into());
}

fn found(repo: &Repo, entry: &str) -> Conflicts {
    read(&repo.folder(), entry).unwrap().expect("a merge")
}

fn all(found: &Conflicts, side: Side) -> Choices {
    found.items.iter().map(|item| (item.key(), side)).collect()
}

/// [`finish`] with every program allowed.
fn finished(repo: &Repo, entry: &str, seen: &Conflicts, choices: &Choices, cancelled: &dyn Fn() -> bool) -> Result<Finished, String> {
    let (dir, mut answers) = (repo.folder(), Answers::new());
    foreign(&dir, None).unwrap().allow(&mut answers);
    match finish(&Order { dir: &dir, entry, program: None, answers: &answers }, seen, choices, &[], cancelled)? {
        Asked::Done(done) => Ok(done),
        Asked::Asks(question) => panic!("asks {:?}", question.items),
    }
}

fn done(repo: &Repo, entry: &str, seen: &Conflicts, choices: &Choices) {
    let parents = [repo.git(&["rev-parse", "HEAD"]), repo.git(&["rev-parse", "MERGE_HEAD"])];
    let Finished::Done(done) = finished(repo, entry, seen, choices, &|| false).unwrap() else { panic!("numbers") };
    assert_eq!(done, Done { commit: repo.git(&["rev-parse", "HEAD"])[..8].into(), note: None });
    assert_eq!(repo.git(&["rev-parse", "HEAD^1", "HEAD^2"]), parents.join("\n"));
    assert_eq!((repo.status().under_way, repo.files()), (None, Vec::new()));
    assert!(read(&repo.folder(), entry).unwrap().is_none());
}

fn taken_back(repo: &Repo, entry: &str) {
    let (dir, mut answers) = (repo.folder(), Answers::new());
    foreign(&dir, None).unwrap().allow(&mut answers);
    assert!(matches!(take_back(&Order { dir: &dir, entry, program: None, answers: &answers }).unwrap(), Asked::Done(())));
    assert_eq!((repo.status().under_way, repo.files()), (None, Vec::new()));
}

fn hook(repo: &Repo, name: &str, script: &str) {
    let hooks = repo.own_hooks();
    std::fs::create_dir_all(&hooks).unwrap();
    let file = hooks.join(name);
    std::fs::write(&file, format!("#!/bin/sh\n{script}\n")).unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
}

#[test]
fn a_property_in_conflict_and_an_edit_of_each_side_keep_all_three() {
    for (side, kept) in [(Side::Ours, "Ours"), (Side::Theirs, "Theirs")] {
        let Some((repo, entry)) = repo(&format!("property-{kept}")) else { return };
        let demo = demo_project();
        merge(
            &repo,
            &entry,
            |prj| {
                describe(prj, 1, "Ours");
                prj.pages.iter_mut().nth(1).unwrap().symbols[0].pos.x += 40.0;
            },
            |prj| {
                describe(prj, 1, "Theirs");
                prj.pages.iter_mut().nth(1).unwrap().symbols[1].pos.x += 80.0;
            },
        );
        let seen = found(&repo, &entry);
        assert!(seen.items.len() == 1 && !seen.is_blocked(), "{seen:?}");
        let item = &seen.items[0];
        assert!(item.object.is_some() && item.conflict.free && item.conflict.place.ends_with("description"), "{item:?}");
        assert_eq!(item.conflict.values[1..], [Some("Ours".to_string()), Some("Theirs".to_string())]);
        // The marks of git are in the file, and nothing is taken that was not chosen.
        let page = repo.folder().join(&item.conflict.file);
        assert!(std::fs::read_to_string(&page).unwrap().contains("<<<<<<<"));
        assert!(finished(&repo, &entry, &seen, &Choices::new(), &|| false).unwrap_err().contains("decided"));
        done(&repo, &entry, &seen, &all(&seen, side));
        let prj = load(&repo, &entry);
        assert_eq!(prj.pages[1].description, kept);
        let moved = [0, 1].map(|i| prj.pages[1].symbols[i].pos.x - demo.pages[1].symbols[i].pos.x);
        assert_eq!(moved, [40.0, 80.0]);
    }
}

#[test]
fn a_deleted_page_and_a_deleted_object_stay_or_go() {
    let demo = demo_project();
    // The only symbol of its device, whose name goes with it.
    let placed = |tag: &str| demo.pages.iter().flat_map(|pg| &pg.symbols).filter(|s| s.tag == *tag).count();
    let places = demo.pages.iter().enumerate().filter(|(p, _)| *p != 2).flat_map(|(p, pg)| pg.symbols.iter().enumerate().map(move |(i, s)| (p, i, s)));
    let (at, i, symbol) = places.clone().find(|(.., s)| !s.tag.is_empty() && placed(&s.tag) == 1).unwrap();
    let page = demo.pages[2].id;
    for side in [Side::Ours, Side::Theirs] {
        let Some((repo, entry)) = repo(&format!("deleted-{side:?}")) else { return };
        // Values of the page and the symbol, which are in a file only the deleting side changes.
        let prop = openecraft_core::schema::builtin_by_name("device.note").map(|d| d.id).unwrap();
        let folder = ProjectFolder::open(&repo.folder().join(&entry)).unwrap();
        let mut first = folder.load().unwrap().project;
        for id in [page, symbol.id] {
            first.property_rows.set(id, prop, 0, Some(openecraft_core::model::prop_value::PropValue::Text("Kept".into())));
        }
        folder.save(&first).unwrap();
        repo.commit("values");
        // Ours deletes, theirs changes.
        merge(
            &repo,
            &entry,
            |prj| {
                prj.pages[at].symbols.remove(i);
                prj.pages.remove(2);
                prj.normalize();
            },
            |prj| {
                prj.pages[at].symbols[i].pos.x += 40.0;
                describe(prj, 2, "Theirs");
            },
        );
        let seen = found(&repo, &entry);
        assert!(!seen.is_blocked() && seen.items.iter().all(|i| i.conflict.change == Change::Deleted(Side::Ours) && i.object.is_some()), "{seen:?}");
        done(&repo, &entry, &seen, &all(&seen, side));
        let prj = load(&repo, &entry);
        let there = (prj.pages.iter().any(|pg| pg.id == page && pg.description == "Theirs"), prj.pages.iter().flat_map(|pg| &pg.symbols).any(|s| s.id == symbol.id && s.tag == symbol.tag));
        assert_eq!(there, (side == Side::Theirs, side == Side::Theirs));
        assert_eq!([page, symbol.id].map(|id| prj.property_rows.get(id, prop, 0).is_some()), [side == Side::Theirs; 2]);
        assert_eq!(prj.pages.iter().position(|pg| pg.id == page), (side == Side::Theirs).then_some(2));
    }
}

#[test]
fn a_split_project_is_finished_too() {
    let Some(repo) = Repo::new("conflicts-split") else { return };
    let index = repo.folder().join("p.oecp");
    let first = demo_project();
    FolderStore::create(&index, &first).unwrap();
    repo.commit("first");
    let commit = |text: &str| {
        let mut prj = first.clone();
        describe(&mut prj, 1, text);
        FolderStore::open(&index).unwrap().save(&prj).unwrap();
        repo.commit(text);
    };
    repo.git(&["checkout", "-q", "-b", "other"]);
    commit("Theirs");
    repo.git(&["checkout", "-q", "start"]);
    commit("Ours");
    assert!(git(&repo.0, &["merge", "-q", "other"], None).is_err(), "a conflict");
    let seen = found(&repo, "p.oecp");
    assert!(!seen.items.is_empty() && !seen.is_blocked(), "{seen:?}");
    done(&repo, "p.oecp", &seen, &all(&seen, Side::Theirs));
    assert_eq!(FolderStore::open(&index).unwrap().load().unwrap().project.pages[1].description, "Theirs");
}

#[test]
fn a_file_that_is_not_of_the_project_is_left_to_git() {
    let Some((repo, entry)) = repo("other-file") else { return };
    repo.write("notes.txt", "1");
    repo.commit("notes");
    let dir = repo.folder();
    merge(
        &repo,
        &entry,
        |prj| {
            describe(prj, 0, "Ours");
            std::fs::write(dir.join("notes.txt"), "ours").unwrap();
        },
        |prj| {
            describe(prj, 0, "Theirs");
            std::fs::write(dir.join("notes.txt"), "theirs").unwrap();
        },
    );
    let seen = found(&repo, &entry);
    assert!(seen.is_blocked() && seen.items.len() == 1 && seen.left == ["a plant/notes.txt"], "{seen:?}");
    let choices = all(&seen, Side::Theirs);
    assert!(finished(&repo, &entry, &seen, &choices, &|| false).unwrap_err().contains("with git first"));
    repo.write("notes.txt", "both");
    repo.git(&["add", "a plant/notes.txt"]);
    // What was seen is not what is there any more.
    assert!(finished(&repo, &entry, &seen, &choices, &|| false).unwrap_err().contains("changed meanwhile"));
    let seen = found(&repo, &entry);
    assert!(!seen.is_blocked());
    done(&repo, &entry, &seen, &choices);
    assert_eq!((std::fs::read_to_string(dir.join("notes.txt")).unwrap().as_str(), load(&repo, &entry).pages[0].description.as_str()), ("both", "Theirs"));
}

#[test]
fn a_hook_is_asked_about_and_one_that_refuses_leaves_the_merge_as_it_was() {
    let Some((repo, entry)) = repo("hook") else { return };
    merge(&repo, &entry, |prj| describe(prj, 0, "Ours"), |prj| describe(prj, 0, "Theirs"));
    let ours = repo.git(&["rev-parse", "HEAD"]);
    let seen = found(&repo, &entry);
    let choices = all(&seen, Side::Theirs);
    hook(&repo, "pre-commit", "echo ran > ran\necho 'not today' >&2\nexit 1");
    let dir = repo.folder();
    let order = Order { dir: &dir, entry: &entry, program: None, answers: &Answers::new() };
    assert!(matches!(finish(&order, &seen, &choices, &[], &|| false).unwrap(), Asked::Asks(_)));
    assert!(!repo.0.join("ran").exists());
    let state = || (repo.git(&["status", "--porcelain", "-uall"]), repo.git(&["ls-files", "-s"]), std::fs::read(dir.join(&seen.items[0].conflict.file)).unwrap());
    std::fs::write(repo.0.join("ran"), "").unwrap();
    let before = state();
    let e = finished(&repo, &entry, &seen, &choices, &|| false).unwrap_err();
    assert!(e.contains("not today"), "{e}");
    assert_eq!((state(), repo.git(&["rev-parse", "HEAD"])), (before.clone(), ours.clone()));
    // One that waits is stopped.
    hook(&repo, "pre-commit", "echo started > started\nsleep 900");
    let started = repo.0.join("started");
    let start = Instant::now();
    assert!(finished(&repo, &entry, &seen, &choices, &|| started.exists()).is_err());
    assert!(start.elapsed() < openecraft_base::timing::limit(Duration::from_secs(400)));
    for left in ["ran", "started"] {
        std::fs::remove_file(repo.0.join(left)).unwrap();
    }
    assert_eq!(state().2, before.2);
    // The merge can still be taken back, after choices too.
    std::fs::remove_file(repo.own_hooks().join("pre-commit")).unwrap();
    taken_back(&repo, &entry);
    assert_eq!((repo.git(&["rev-parse", "HEAD"]), load(&repo, &entry).pages[0].description.as_str()), (ours, "Ours"));
}

/// A file that cannot be put back keeps no other from it.
#[test]
fn every_file_that_can_be_put_back_is() {
    let Some((repo, entry)) = repo("put-back") else { return };
    let both = |text: &'static str| move |prj: &mut Project| [0, 1, 2].into_iter().for_each(|page| describe(prj, page, text));
    merge(&repo, &entry, both("Ours"), both("Theirs"));
    let seen = found(&repo, &entry);
    let mut pages: Vec<_> = seen.items.iter().map(|item| repo.folder().join(&item.conflict.file)).collect();
    pages.sort();
    assert_eq!(pages.len(), 3);
    let before: Vec<_> = pages.iter().map(|page| std::fs::read(page).unwrap()).collect();
    // The hook leaves a folder in the place of the first one.
    let first = format!("a plant/{}", seen.items.iter().map(|item| item.conflict.file.clone()).min().unwrap());
    hook(&repo, "pre-commit", &format!("rm '{first}'\nmkdir '{first}'\n: > '{first}/x'\nexit 1"));
    let e = finished(&repo, &entry, &seen, &all(&seen, Side::Theirs), &|| false).unwrap_err();
    assert!(e.contains("not every file could be put back") && pages[0].is_dir(), "{e}");
    assert_eq!(pages[1..].iter().map(|page| std::fs::read(page).unwrap()).collect::<Vec<_>>(), before[1..]);
}

#[test]
fn a_file_changed_since_the_merge_stopped_is_not_written_over() {
    let Some((repo, entry)) = repo("changed") else { return };
    merge(&repo, &entry, |prj| describe(prj, 0, "Ours"), |prj| describe(prj, 0, "Theirs"));
    let seen = found(&repo, &entry);
    let page = repo.folder().join(&seen.items[0].conflict.file);
    std::fs::write(&page, "by hand").unwrap();
    let e = finished(&repo, &entry, &seen, &all(&seen, Side::Theirs), &|| false).unwrap_err();
    assert!(e.contains("changed since the merge stopped"), "{e}");
    assert_eq!(std::fs::read(&page).unwrap(), b"by hand");
}

#[test]
fn a_rebase_and_a_cherry_pick_are_not_offered() {
    let Some((repo, entry)) = repo("rebase") else { return };
    merge(&repo, &entry, |prj| describe(prj, 0, "Ours"), |prj| describe(prj, 0, "Theirs"));
    taken_back(&repo, &entry);
    for (start, abort) in [(["cherry-pick", "other"], ["cherry-pick", "--abort"]), (["rebase", "other"], ["rebase", "--abort"])] {
        assert!(git(&repo.0, &start, None).is_err());
        assert!(repo.status().under_way.is_some() && read(&repo.folder(), &entry).unwrap().is_none(), "{start:?}");
        let e = finished(&repo, &entry, &Conflicts::default(), &Choices::new(), &|| false).unwrap_err();
        assert!(e.contains("No merge"), "{e}");
        repo.git(&abort);
    }
}

#[test]
fn a_merge_is_written_after_another_program_has_written_the_folder() {
    let Some((repo, entry)) = repo("turn") else { return };
    merge(&repo, &entry, |prj| describe(prj, 0, "Ours"), |prj| describe(prj, 0, "Theirs"));
    let seen = found(&repo, &entry);
    let page = repo.folder().join(&seen.items[0].conflict.file);
    let before = std::fs::read(&page).unwrap();
    let held = fold::turn(&fsys::Native, &repo.folder()).unwrap();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_secs(2));
            assert_eq!(std::fs::read(&page).unwrap(), before, "it did not wait");
            drop(held);
        });
        done(&repo, &entry, &seen, &all(&seen, Side::Theirs));
    });
    assert_ne!(std::fs::read(&page).unwrap(), before);
}
