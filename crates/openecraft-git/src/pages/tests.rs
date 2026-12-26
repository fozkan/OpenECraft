use super::*;
use crate::status::at_revision;
use crate::testing::Repo;
use openecraft_core::model::Page;
use openecraft_core::sample::demo_project;
use openecraft_core::store::{layout, ProjectFolder};

fn drawn(prj: &Project) -> Drawn {
    Drawn::new(prj, |_| Vec::new())
}

#[test]
fn changed_new_and_removed_pages_are_paired() {
    let demo = demo_project();
    let before = drawn(&demo);
    assert_eq!(compare(&before, &drawn(&demo), |_| true), []);
    let mut next = demo.clone();
    next.pages[1].symbols[0].pos.x += 10.0;
    next.pages.remove(0);
    let mut page = Page::default();
    page.id = next.new_id();
    next.pages.push(page);
    let (last, after) = (next.pages.len() - 1, drawn(&next));
    let pairs = compare(&before, &after, |_| true);
    assert!(pairs.contains(&Pair { before: Some(1), after: Some(0) }), "{pairs:?}");
    assert!(pairs.contains(&Pair { before: None, after: Some(last) }), "{pairs:?}");
    assert_eq!(pairs.last(), Some(&Pair { before: Some(0), after: None }));
    // Ended before the first page.
    assert_eq!(compare(&before, &after, |_| false), []);
}

#[test]
fn branches_and_commits_are_listed() {
    let Some(repo) = Repo::new("listed") else { return };
    assert!(commits(&repo.folder(), 5).is_err() && branches(&repo.folder()).unwrap().is_empty());
    for title in ["first", "second line of work", "third"] {
        repo.write("file", title);
        repo.commit(title);
    }
    repo.git(&["branch", "other"]);
    repo.git(&["update-ref", "refs/remotes/origin/main", "HEAD~1"]);
    repo.git(&["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"]);
    assert_eq!(branches(&repo.folder()).unwrap(), ["other", "start", "origin/main"]);
    let found = commits(&repo.folder(), 2).unwrap();
    assert_eq!(found.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["third", "second line of work"]);
    assert!(repo.git(&["rev-parse", "HEAD"]).starts_with(&found[0].id) && found[0].day.len() == 10);
}

/// A repository can have git check the signature of every commit it lists, with a program it names itself.
#[test]
fn listing_commits_checks_no_signature() {
    let Some(repo) = Repo::new("signed") else { return };
    repo.write("file", "1");
    repo.commit("first");
    let signed = repo.git(&["cat-file", "commit", "HEAD"]).replacen("\n\n", "\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n eA==\n -----END PGP SIGNATURE-----\n\n", 1);
    let commit = git(&repo.0, &["hash-object", "-t", "commit", "-w", "--stdin"], Some(signed.into_bytes())).unwrap();
    repo.git(&["reset", "-q", String::from_utf8(commit).unwrap().trim()]);
    let script = repo.0.join(".git").join("planted");
    std::fs::write(&script, "#!/bin/sh\necho ran > ran\n").unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    repo.git(&["config", "gpg.program", &script.display().to_string().replace('\\', "/")]);
    repo.git(&["config", "log.showSignature", "true"]);
    let ran = || repo.0.join("ran").exists() || repo.folder().join("ran").exists();
    assert_eq!(commits(&repo.folder(), 5).unwrap().len(), 1);
    assert!(!ran());
    // The program is one git runs: the test would see it.
    repo.git(&["log"]);
    assert!(ran());
}

/// Neither an option nor a filter, and a project renamed since is found under its old name.
#[test]
fn a_revision_is_read_as_the_commit_has_it() {
    let Some(repo) = Repo::new("revision") else { return };
    std::fs::write(repo.0.join("outside.txt"), "1").unwrap();
    repo.commit("without the project");
    ProjectFolder::create(&repo.folder(), &demo_project()).unwrap();
    let manifest = std::fs::read_dir(repo.folder()).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let entry = manifest.file_name().unwrap().to_str().unwrap();
    repo.commit("with it");
    repo.git(&["config", "filter.planted.smudge", "echo ran > ran; cat"]);
    std::fs::write(repo.0.join(".git/info/attributes"), "* filter=planted\n").unwrap();
    let read = |entry: &str, rev: &str| at_revision(&repo.folder(), entry, rev);
    assert_eq!(read(entry, "start").unwrap().unwrap().pages.len(), demo_project().pages.len());
    assert!(read(entry, "HEAD~1").unwrap().is_none());
    assert!(read(entry, "--output=ran").is_err() && read(entry, "nowhere").is_err());
    std::fs::rename(&manifest, repo.folder().join("New.oecproj")).unwrap();
    assert!(read("New.oecproj", "HEAD").unwrap().is_some());
    assert!(!repo.0.join("ran").exists() && !repo.folder().join("ran").exists());
}
