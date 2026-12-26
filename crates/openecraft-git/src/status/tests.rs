use super::*;
use crate::repo::{has_work_tree, installed};
use openecraft_core::compare::changes::{changes, Kind};
use openecraft_core::document::Document;
use openecraft_core::model::PageKind;
use openecraft_core::sample::demo_project;
use openecraft_core::store::ProjectFolder;
use std::path::PathBuf;

/// A folder of its own, removed at the end.
struct Repo(PathBuf);

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Repo {
    /// A repository on the branch `start` without a commit; none on a computer without git.
    fn new(name: &str) -> Option<Repo> {
        let dir = std::env::temp_dir().join(format!("openecraft-git-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a plant")).unwrap();
        let repo = Repo(dir);
        if let Err(e) = git(&repo.0, &["init", "-q"], None) {
            // CI always has git: there the test must run.
            assert!(std::env::var_os("CI").is_none(), "git is needed: {e}");
            eprintln!("skipped: no git on this computer ({e})");
            return None;
        }
        // Nothing of the user's own settings: name, signature and hooks.
        for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false"), ("core.hooksPath", "no-hooks"), ("core.autocrlf", "false")] {
            repo.git(&["config", key, value]);
        }
        repo.git(&["checkout", "-q", "-b", "start"]);
        Some(repo)
    }

    fn git(&self, args: &[&str]) -> String {
        String::from_utf8_lossy(&git(&self.0, args, None).unwrap()).trim().to_string()
    }

    fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
        self.git(&["rev-parse", "HEAD"])
    }

    /// The folder of the tests: below the top, with a space in its name.
    fn folder(&self) -> PathBuf {
        self.0.join("a plant")
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.folder().join(name), text).unwrap();
    }

    fn status(&self) -> Status {
        status(&self.folder()).unwrap()
    }

    fn files(&self) -> Vec<(String, FileChange)> {
        self.status().files.into_iter().collect()
    }
}

#[test]
fn the_branch_and_the_files_are_told_against_head() {
    let Some(repo) = Repo::new("files") else { return };
    repo.write("new file.txt", "1");
    std::fs::write(repo.0.join("outside.txt"), "1").unwrap();
    let found = repo.status();
    assert_eq!((found.branch.as_deref(), &found.commit, &found.upstream, found.ahead_behind, found.under_way), (Some("start"), &None, &None, None, None));
    assert_eq!(repo.files(), [("new file.txt".to_string(), FileChange::Added)], "the changes of the folder only");

    for name in ["changed", "staged", "removed", "untracked"] {
        repo.write(name, "1");
    }
    let first = repo.commit("first");
    assert_eq!(repo.status(), Status { branch: Some("start".into()), commit: Some(first.clone()), ..Default::default() });

    repo.write("changed", "2");
    repo.write("staged", "2");
    repo.write("gone again", "1");
    repo.git(&["add", "a plant/staged", "a plant/gone again"]);
    std::fs::remove_file(repo.folder().join("gone again")).unwrap();
    std::fs::remove_file(repo.folder().join("removed")).unwrap();
    // Out of the index, still in the folder.
    repo.git(&["rm", "-q", "--cached", "a plant/untracked"]);
    let changed = |name: &str, change| (name.to_string(), change);
    assert_eq!(repo.files(), [changed("changed", FileChange::Changed), changed("removed", FileChange::Removed), changed("staged", FileChange::Changed), changed("untracked", FileChange::Changed)]);

    repo.commit("second");
    repo.git(&["checkout", "-q", &first]);
    let found = repo.status();
    assert_eq!((found.branch, found.commit), (None, Some(first)));

    assert!(status(&repo.0.join(".git")).is_err());
}

#[test]
fn commits_are_counted_against_the_upstream_branch() {
    let Some(repo) = Repo::new("upstream") else { return };
    repo.write("file", "1");
    repo.commit("first");
    // A branch of the same repository as the upstream one: no network.
    repo.git(&["checkout", "-q", "-b", "work"]);
    repo.git(&["branch", "-q", "--set-upstream-to=start"]);
    assert_eq!(repo.status().ahead_behind, Some((0, 0)));
    repo.write("file", "2");
    repo.commit("ours");
    repo.write("file", "3");
    repo.commit("ours again");
    repo.git(&["checkout", "-q", "start"]);
    repo.write("other", "1");
    repo.commit("theirs");
    repo.git(&["checkout", "-q", "work"]);
    let found = repo.status();
    assert_eq!((found.upstream.as_deref(), found.ahead_behind), (Some("start"), Some((2, 1))));
    // The upstream branch is gone.
    repo.git(&["branch", "-q", "-D", "start"]);
    assert_eq!(repo.status().ahead_behind, None);
}

#[test]
fn what_git_stopped_in_is_named() {
    let Some(repo) = Repo::new("under-way") else { return };
    repo.write("file", "1");
    repo.commit("first");
    repo.git(&["checkout", "-q", "-b", "other"]);
    repo.write("file", "2");
    let other = repo.commit("other");
    repo.git(&["checkout", "-q", "start"]);
    repo.write("file", "3");
    let ours = repo.commit("ours");
    repo.write("file", "4");
    repo.commit("ours again");
    for (args, what, abort) in [
        (vec!["merge", "-q", "other"], UnderWay::Merge, vec!["merge", "--abort"]),
        (vec!["cherry-pick", &other], UnderWay::CherryPick, vec!["cherry-pick", "--abort"]),
        (vec!["revert", "--no-edit", &ours], UnderWay::Revert, vec!["revert", "--abort"]),
        (vec!["rebase", "-q", "other"], UnderWay::Rebase, vec!["rebase", "--abort"]),
    ] {
        assert!(git(&repo.0, &args, None).is_err(), "{args:?} stops with a conflict");
        let found = repo.status();
        assert_eq!((found.under_way, found.files.get("file")), (Some(what), Some(&FileChange::Conflict)), "{args:?}");
        repo.git(&abort);
        assert_eq!((repo.status().under_way, repo.files()), (None, vec![]), "{abort:?}");
    }
    repo.git(&["checkout", "-q", "other"]);
    repo.git(&["checkout", "-q", "-b", "squash", "start~2"]);
    repo.git(&["merge", "-q", "--squash", "other"]);
    assert_eq!(repo.status().under_way, Some(UnderWay::SquashMerge));
}

/// The user commits the resolved first commit of several by hand: the others are still to do.
#[test]
fn a_cherry_pick_or_revert_is_under_way_between_its_commits() {
    let Some(repo) = Repo::new("sequencer") else { return };
    repo.write("file", "1");
    repo.commit("first");
    repo.git(&["checkout", "-q", "-b", "other"]);
    repo.write("file", "2");
    let a = repo.commit("a");
    repo.write("more", "1");
    let b = repo.commit("b");
    repo.git(&["checkout", "-q", "start"]);
    repo.write("file", "3");
    repo.commit("ours");
    for (command, what) in [("cherry-pick", UnderWay::CherryPick), ("revert", UnderWay::Revert)] {
        assert!(git(&repo.0, &[command, &a, &b], None).is_err(), "{command} stops with a conflict");
        repo.write("file", command);
        repo.commit("resolved");
        assert_eq!((repo.status().under_way, repo.files()), (Some(what), vec![]), "{command}");
        repo.git(&[command, "--quit"]);
        assert_eq!(repo.status().under_way, None);
    }
}

/// A repository someone else made: neither its file system monitor nor its hooks run, and nothing is written.
#[test]
fn the_state_is_read_without_running_what_the_repository_names() {
    let Some(repo) = Repo::new("foreign") else { return };
    repo.write("file", "1");
    repo.commit("first");
    let ran = repo.0.join("ran");
    let hooks = repo.0.join(".git").join("run");
    std::fs::create_dir_all(&hooks).unwrap();
    let script = hooks.join("post-index-change");
    std::fs::write(&script, "#!/bin/sh\necho ran > ran\n").unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    repo.git(&["config", "core.hooksPath", ".git/run"]);
    repo.git(&["config", "core.fsmonitor", ".git/run/post-index-change"]);
    // The same text again: git would note the new time of the file in the index.
    let index = std::fs::read(repo.0.join(".git/index")).unwrap();
    std::fs::remove_file(repo.folder().join("file")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    repo.write("file", "1");
    assert_eq!(repo.files(), []);
    assert!(!ran.exists());
    assert_eq!(std::fs::read(repo.0.join(".git/index")).unwrap(), index);
    // The hook is one git runs: the test would see it.
    repo.git(&["status"]);
    assert!(ran.exists());
}

/// The programs that filter files are told before anything runs one; those of the user are the user's.
#[test]
fn the_filters_a_repository_names_are_told() {
    let Some(repo) = Repo::new("filters") else { return };
    repo.write("file", "1");
    repo.commit("first");
    assert_eq!(programs(&repo.folder()).unwrap().iter().filter(|name| name.contains("planted")).count(), 0);
    repo.git(&["config", "filter.planted.clean", "echo ran > ran; cat"]);
    std::fs::write(repo.0.join(".git/more"), "[filter \"planted Two\"]\n\tprocess = evil\n[lfs \"extension.planted\"]\n\tclean = evil\n").unwrap();
    repo.git(&["config", "include.path", "more"]);
    let found: Vec<String> = programs(&repo.folder()).unwrap().into_iter().filter(|name| name.contains("planted")).collect();
    assert_eq!(found, ["filter.planted Two.process", "filter.planted.clean", "lfs.extension.planted.clean"]);
    assert!(!repo.0.join("ran").exists());
    // The filter is one git runs: the state would have started it.
    std::fs::write(repo.0.join(".gitattributes"), "* filter=planted\n").unwrap();
    repo.write("file", "2");
    repo.status();
    assert!(repo.0.join("ran").exists());
}

/// A partial clone names the program that gets its missing objects.
#[test]
fn a_missing_object_is_not_fetched() {
    let Some(repo) = Repo::new("partial") else { return };
    ProjectFolder::create(&repo.folder(), &demo_project()).unwrap();
    let head = repo.commit("first");
    let manifest = std::fs::read_dir(repo.folder()).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let entry = manifest.file_name().unwrap().to_str().unwrap();
    for (key, value) in [("core.repositoryformatversion", "1"), ("extensions.partialClone", "origin"), ("remote.origin.promisor", "true"), ("remote.origin.url", "ssh://host.invalid/a"), ("core.sshCommand", "echo ran > ran; false")] {
        repo.git(&["config", key, value]);
    }
    let blob = repo.git(&["rev-parse", &format!("{head}:a plant/{entry}")]);
    let object = repo.0.join(".git/objects").join(&blob[..2]).join(&blob[2..]);
    let mut writable = std::fs::metadata(&object).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    writable.set_readonly(false);
    std::fs::set_permissions(&object, writable).unwrap();
    std::fs::remove_file(object).unwrap();
    let status = repo.status();
    assert!(states(&repo.folder(), entry, &status).is_err() && committed(&repo.folder(), entry, &status).is_err());
    let ran = || std::fs::read_dir(&repo.0).unwrap().flatten().any(|e| e.file_name() == "ran") || repo.folder().join("ran").exists();
    assert!(!ran());
    // The program is one git runs: the test would see it.
    assert!(files_at(&repo.folder(), &head, entry, &[], &|_| false).is_err());
    assert!(ran());
}

#[test]
fn a_folder_in_no_repository_is_no_error() {
    let Some(repo) = Repo::new("none") else { return };
    assert!(installed());
    assert_eq!(has_work_tree(&repo.folder()), Ok(true));
    let git_dir = repo.0.join(".git");
    assert_eq!(has_work_tree(&git_dir), Ok(false));
    assert!(in_work_tree(&git_dir).is_err());
    assert!(has_work_tree(&repo.0.join("missing")).is_err());
}

#[test]
fn the_project_is_compared_with_its_commit() {
    let Some(repo) = Repo::new("project") else { return };
    let mut demo = demo_project();
    demo.pages[0].kind = PageKind::Document;
    *demo.pages[0].graphics_mut().document_mut() = Some(Document::new("datasheet.pdf", b"one"));
    ProjectFolder::create(&repo.folder(), &demo).unwrap();
    let manifest = std::fs::read_dir(repo.folder()).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let entry = manifest.file_name().unwrap().to_str().unwrap();
    let states = || states(&repo.folder(), entry, &repo.status());
    assert!(states().unwrap().before.is_none(), "in no commit yet");
    repo.commit("first");
    let States { before, after, .. } = states().unwrap();
    assert_eq!(changes(&before.unwrap(), &after), []);

    let change = |edit: &dyn Fn(&mut Project)| {
        let folder = ProjectFolder::open(&manifest).unwrap();
        let mut prj = folder.load().unwrap().project;
        edit(&mut prj);
        folder.save(&prj).unwrap();
    };
    let last = demo.pages.last().unwrap().id;
    let moved = demo.pages[1].symbols[0].id;
    change(&|p| {
        p.pages[1].symbols[0].pos.x += 10.0;
        p.pages.retain(|page| page.id != last);
    });
    let States { before, after, .. } = states().unwrap();
    let found = changes(&before.unwrap(), &after);
    let has = |kind, object: &str, id| found.iter().any(|c| c.kind == kind && c.object == object && c.id == Some(id) && !c.name.is_empty());
    assert!(has(Kind::Changed, "Symbol", moved) && has(Kind::Removed, "Page", last), "{found:?}");
    assert!(!found.iter().any(|c| c.id == Some(demo.pages[0].id)), "{found:?}");
    repo.commit("second");

    // Another file of the same name and size in a document page.
    change(&|p| *p.pages[0].graphics_mut().document_mut() = Some(Document::new("datasheet.pdf", b"two")));
    let States { before, after, .. } = states().unwrap();
    let found = changes(&before.unwrap(), &after);
    assert!(found.iter().any(|c| c.kind == Kind::Changed && c.id == Some(demo.pages[0].id)), "{found:?}");
    // The project of the commit with all it holds, also the document that did not change since the one before.
    let head = committed(&repo.folder(), entry, &repo.status()).unwrap().unwrap();
    assert_eq!(head.pages[0].graphics().document(), Some(&Document::new("datasheet.pdf", b"one")));

    // A save that was stopped.
    std::fs::create_dir_all(repo.folder().join(".save")).unwrap();
    std::fs::write(repo.folder().join(fold::JOURNAL), "{}").unwrap();
    assert!(states().err().unwrap().contains("stopped"));
}

/// Only the page file changes: both documents are in the project before and after.
#[test]
fn a_page_that_shows_another_document_of_the_project_is_changed() {
    let Some(repo) = Repo::new("document") else { return };
    let mut demo = demo_project();
    for (page, bytes) in [(0, b"one"), (1, b"two"), (2, b"one")] {
        demo.pages[page].kind = PageKind::Document;
        *demo.pages[page].graphics_mut().document_mut() = Some(Document::new("datasheet.pdf", bytes));
    }
    let folder = ProjectFolder::create(&repo.folder(), &demo).unwrap();
    repo.commit("first");
    *demo.pages[2].graphics_mut().document_mut() = Some(Document::new("datasheet.pdf", b"two"));
    folder.save(&demo).unwrap();
    let status = repo.status();
    assert!(!status.files.keys().any(|path| path.starts_with("documents/")), "{status:?}");
    let entry = std::fs::read_dir(repo.folder()).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let States { before, after, .. } = states(&repo.folder(), entry.file_name().unwrap().to_str().unwrap(), &status).unwrap();
    let found = changes(&before.unwrap(), &after);
    assert_eq!(found.iter().map(|c| (c.kind, c.id, c.property.as_str())).collect::<Vec<_>>(), [(Kind::Changed, Some(demo.pages[2].id), "Document")], "{found:?}");
}

/// The manifest or the whole folder has another name than in the commit; a copy beside its original is a new project.
#[test]
fn a_renamed_project_is_compared_with_its_old_place() {
    let Some(repo) = Repo::new("renamed") else { return };
    let demo = demo_project();
    ProjectFolder::create(&repo.folder(), &demo).unwrap();
    let manifest = std::fs::read_dir(repo.folder()).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let old = format!("a plant/{}", manifest.file_name().unwrap().to_str().unwrap());
    repo.commit("first");
    let compare = |dir: &Path, entry: &str| states(dir, entry, &status(dir).unwrap()).unwrap();

    std::fs::rename(&manifest, repo.folder().join("New.oecproj")).unwrap();
    let found = compare(&repo.folder(), "New.oecproj");
    assert_eq!((found.moved_from.as_ref(), changes(&found.before.unwrap(), &found.after)), (Some(&old), vec![]));

    let moved = repo.0.join("moved");
    std::fs::rename(repo.folder(), &moved).unwrap();
    let found = compare(&moved, "New.oecproj");
    assert_eq!((found.moved_from.as_ref(), changes(&found.before.unwrap(), &found.after)), (Some(&old), vec![]));

    repo.git(&["checkout", "-q", "--", "."]);
    let found = compare(&moved, "New.oecproj");
    assert!(found.before.is_none() && found.moved_from.is_none());
}

#[test]
fn the_files_of_a_project_are_told_from_others() {
    for path in ["p.oecproj", "project.json", "pages/0.1.json", "history/0.jsonl", "revisions/a.json", "documents/a.pdf"] {
        assert!(of_project("P.oecproj", path), "{path}");
    }
    for path in [".gitignore", "readme.md", "pages.txt", "other/pages/0.1.json"] {
        assert!(!of_project("P.oecproj", path), "{path}");
    }
}

/// git LFS commits a pointer in place of the file: what is taken over from the commit must be the file.
#[test]
fn a_document_the_commit_has_as_a_pointer_is_read_with_its_content() {
    let Some(repo) = Repo::new("pointer") else { return };
    let mut demo = demo_project();
    demo.pages[0].kind = PageKind::Document;
    *demo.pages[0].graphics_mut().document_mut() = Some(Document::new("datasheet.pdf", b"one"));
    ProjectFolder::create(&repo.folder(), &demo).unwrap();
    let manifest = std::fs::read_dir(repo.folder()).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let entry = manifest.file_name().unwrap().to_str().unwrap();
    let file = std::fs::read_dir(repo.folder().join("documents")).unwrap().next().unwrap().unwrap().path();
    let hash = file.file_stem().unwrap().to_str().unwrap().to_string();
    std::fs::write(&file, format!("version https://git-lfs.github.com/spec/v1\noid sha256:{hash}\nsize 3\n")).unwrap();
    repo.commit("first");
    let read = || committed(&repo.folder(), entry, &repo.status()).map(|p| p.unwrap().pages[0].graphics().document().cloned());

    std::fs::write(&file, b"one").unwrap();
    assert_eq!(read(), Ok(Some(Document::new("datasheet.pdf", b"one"))), "from the work tree");
    let store = repo.0.join(".git/lfs/objects").join(&hash[..2]).join(&hash[2..4]);
    std::fs::create_dir_all(&store).unwrap();
    std::fs::rename(&file, store.join(&hash)).unwrap();
    assert_eq!(read(), Ok(Some(Document::new("datasheet.pdf", b"one"))), "from the store of git LFS");
    std::fs::write(store.join(&hash), b"two").unwrap();
    assert!(read().unwrap_err().contains(&hash), "never the pointer, and nothing with another hash");
}

/// "No repository" would send the user to make a new one in a folder that has one.
#[test]
fn a_repository_git_cannot_read_is_an_error() {
    let Some(repo) = Repo::new("damaged") else { return };
    std::fs::write(repo.0.join(".git/config"), "[core\n").unwrap();
    assert!(has_work_tree(&repo.folder()).unwrap_err().contains("config"));
}
