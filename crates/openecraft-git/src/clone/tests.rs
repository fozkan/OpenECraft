use super::*;
use crate::foreign::{foreign, Answers};
use crate::setup::{is_set_up, Program};
use crate::testing::Repo;
use openecraft_core::sample::demo_project;
use openecraft_core::store::ProjectFolder;

/// A folder for clones beside the repository, removed with it.
fn place(repo: &Repo) -> PathBuf {
    let place = repo.0.join("clones");
    std::fs::create_dir_all(&place).unwrap();
    std::fs::write(repo.0.join(".git/info/exclude"), "clones/\n").unwrap();
    place
}

fn add_project(folder: &Path) {
    ProjectFolder::create(folder, &demo_project()).unwrap();
}

fn made(repo: &Repo, name: &str) -> Cloned {
    clone(&Address::of_folder(&repo.0), &place(repo), name, &|| false).unwrap()
}

#[test]
fn only_addresses_of_servers_without_a_sign_in_are_taken() {
    for good in ["https://github.com/acme/plant.git", " https://example.com:8443/plant ", "ssh://git@example.com/plant.git", "ssh://git@example.com:22/plant", "ssh://example.com/plant", "git@github.com:acme/plant.git", "me@server:~/plant.git"] {
        let address = Address::parse(good).unwrap();
        assert_eq!((address.name().as_str(), address.transports), ("plant", "https:ssh"), "{good}");
    }
    for bad in [
        "", "--upload-pack=touch ran", "-u", "ext::sh -c touch% ran", "ext::sh@a:b", "fd::17", "git://example.com/plant", "http://example.com/plant", "file:///srv/plant", "HTTPS://example.com/plant", "/srv/plant", r"C:\plant", r"\\server\plant", "../plant", "server:plant",
        "https://-oProxyCommand=ran/plant", "ssh://-oProxyCommand=ran/plant", "git@-oProxyCommand=ran:plant", "-oProxyCommand=ran@server:plant", "git@server:-plant", "https://example.com", "https://example.com/", "https://example.com:x/plant", "https://example.com/a plant", "https://example.com/plant\n--bare", r"https://example.com\@evil/plant", "https://example.com/plant?private_token=secret",
    ] {
        assert_eq!(Address::parse(bad), Err(Refused::Unknown), "{bad}");
    }
    for (secret, shown) in [("https://me:secret@example.com/plant", "https://example.com/plant"), ("https://secret@example.com/plant", "https://example.com/plant"), ("ssh://git:secret@example.com/plant", "ssh://example.com/plant"), ("git:secret@example.com:plant", "git@example.com:plant"), ("https://me:se@cret@example.com/plant", "https://example.com/plant")] {
        assert_eq!(Address::parse(secret), Err(Refused::SignIn), "{secret}");
        assert_eq!(without_sign_in(secret), shown);
        assert!(Address::parse(shown).is_ok(), "{shown}");
    }
}

#[test]
fn a_clone_has_the_projects_and_runs_nothing_it_brings() {
    let Some(repo) = Repo::new("clone") else { return };
    add_project(&repo.folder());
    let hooks = repo.0.join(".githooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let ran = repo.0.join("ran");
    std::fs::write(hooks.join("post-checkout"), format!("#!/bin/sh\necho ran > '{}'\n", ran.display().to_string().replace('\\', "/"))).unwrap();
    // A submodule that cannot be fetched, and a filter whose program only the settings of a user could name.
    std::fs::write(repo.0.join(".gitmodules"), "[submodule \"parts\"]\n\tpath = parts\n\turl = ext::sh -c touch% ran\n").unwrap();
    std::fs::write(repo.0.join(".gitattributes"), "*.txt filter=planted merge=planted\n").unwrap();
    std::fs::write(repo.0.join("notes.txt"), "1").unwrap();
    repo.git(&["update-index", "--add", "--cacheinfo", "160000,1111111111111111111111111111111111111111,parts"]);
    repo.git(&["add", "-A", "--", ".githooks", ".gitmodules", ".gitattributes", "notes.txt", "a plant"]);
    repo.git(&["commit", "-q", "-m", "first"]);
    let cloned = made(&repo, "copy");
    assert_eq!(cloned.folder, place(&repo).join("copy"));
    assert!(cloned.submodules && !ran.exists() && cloned.folder.join("notes.txt").is_file());
    assert!(std::fs::read_dir(cloned.folder.join("parts")).unwrap().next().is_none(), "the submodule is empty");
    let [project] = &cloned.projects[..] else { panic!("{:?}", cloned.projects) };
    assert!(project.starts_with(cloned.folder.join("a plant")) && ProjectFolder::open(project).unwrap().load().is_ok());
    // The settings of the clone name none of it, and the merge driver is left to the set-up.
    let dir = project.parent().unwrap();
    let config = std::fs::read_to_string(cloned.folder.join(".git/config")).unwrap();
    assert!(!config.contains("hooksPath") && !config.contains("planted") && !config.contains("longpaths"), "{config}");
    assert!(!is_set_up(dir, &Program::named("/opt/openecraft-cli")).unwrap());
    // Hooks in the work tree count from here on: they are asked about.
    git(&cloned.folder, &["config", "core.hooksPath", ".githooks"], None).unwrap();
    assert!(!foreign(dir, None).unwrap().allowed(&Answers::new()));
}

#[test]
fn a_repository_can_have_no_project_or_several() {
    let Some(repo) = Repo::new("clone-many") else { return };
    // Before its first commit.
    let empty = made(&repo, "empty");
    assert!(empty.projects.is_empty() && !empty.submodules && empty.folder.join(".git").is_dir());
    std::fs::write(repo.0.join("notes.txt"), "1").unwrap();
    repo.commit("first");
    assert!(made(&repo, "none").projects.is_empty());
    add_project(&repo.folder());
    add_project(&repo.0.join("deep/er/plant"));
    // One in the files of a git folder, whose settings git would use there.
    let planted = repo.0.join("planted");
    add_project(&planted);
    std::fs::create_dir_all(planted.join("refs")).unwrap();
    std::fs::create_dir_all(planted.join("objects")).unwrap();
    for (name, text) in [("HEAD", "ref: refs/heads/start\n"), ("config", "[core]\n\trepositoryformatversion = 0\n\tbare = false\n\tworktree = .\n"), ("refs/keep", ""), ("objects/keep", "")] {
        std::fs::write(planted.join(name), text).unwrap();
    }
    git(&repo.0, &["add", "-A"], None).unwrap();
    repo.git(&["commit", "-q", "-m", "second"]);
    let several = made(&repo, "several");
    let folders: Vec<_> = several.projects.iter().map(|project| project.parent().unwrap().strip_prefix(&several.folder).unwrap().to_path_buf()).collect();
    assert_eq!(folders, [PathBuf::from("a plant"), PathBuf::from("deep/er/plant")]);
}

#[test]
fn a_clone_that_ends_early_leaves_only_what_was_there() {
    let Some(repo) = Repo::new("clone-early") else { return };
    add_project(&repo.folder());
    repo.commit("first");
    let (place, address) = (place(&repo), Address::of_folder(&repo.0));
    // A folder that is there is not touched, also an empty one.
    std::fs::create_dir(place.join("empty")).unwrap();
    std::fs::create_dir(place.join("mine")).unwrap();
    std::fs::write(place.join("mine/notes.txt"), "mine").unwrap();
    for name in ["empty", "mine"] {
        assert!(clone(&address, &place, name, &|| false).unwrap_err().contains("is there already"));
    }
    // Cancelled once git has begun.
    let begun = place.join("copy/.git");
    assert_eq!(clone(&address, &place, "copy", &|| begun.exists()).unwrap_err(), cancelled_text());
    // No repository, and one whose files cannot all be written.
    let failed = clone(&Address::of_folder(&repo.0.join("nothing")), &place, "copy", &|| false).unwrap_err();
    assert!(failed.starts_with("git clone failed: "), "{failed}");
    // A transport git may not use for the address, whatever leads there.
    let other = Address { text: "ext::sh -c touch% ran".into(), transports: "https:ssh" };
    assert!(clone(&other, &place, "copy", &|| false).is_err());
    let left: Vec<_> = std::fs::read_dir(&place).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    assert_eq!(left.len(), 2, "{left:?}");
    assert_eq!(std::fs::read_to_string(place.join("mine/notes.txt")).unwrap(), "mine");
}

#[test]
fn the_new_folder_has_one_plain_name() {
    let place = std::env::temp_dir();
    for bad in ["", ".", "..", "a/b", r"a\b", "/a", "a/"] {
        assert!(target(&place, bad).is_err(), "{bad}");
    }
    assert!(target(Path::new("here"), "a").is_err() && target(&place.join("openecraft-no-such-folder"), "a").is_err());
}
