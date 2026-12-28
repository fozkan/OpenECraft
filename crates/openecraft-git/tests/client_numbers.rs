//! The client numbers of the linked work trees of a real repository. A test binary of its own: the record of the computer
//! is put in place for the process.

use openecraft_core::model::Project;
use openecraft_core::sample::demo_project;
use openecraft_core::store::{layout, ProjectFolder};
use openecraft_core::working_copy::{self, FILE};
use openecraft_git::clone::{clone, Address};
use openecraft_git::foreign::{foreign, Answers};
use openecraft_git::sync::{Asked, Order};
use openecraft_git::worktrees::{create, remove, trees, Made};
use openecraft_git::{git, installed};
use std::path::{Path, PathBuf};

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The project folder opened as the editor does: with a client number of this work tree.
fn open(dir: &Path, entry: &str) -> (String, Project) {
    let manifest = dir.join(entry);
    let mut prj = ProjectFolder::open(&manifest).unwrap().load().unwrap().project;
    let key = layout::working_key(&manifest).unwrap();
    prj.work_here(&key);
    (key, prj)
}

#[test]
fn two_work_trees_take_different_client_numbers() {
    if !installed() {
        assert!(std::env::var_os("CI").is_none(), "git is needed");
        return;
    }
    let top = Folder(std::env::temp_dir().join(format!("openecraft-git-numbers-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&top.0);
    let dir = top.0.join("repo").join("plant");
    std::fs::create_dir_all(&dir).unwrap();
    working_copy::install_file(Some(top.0.join(FILE))).unwrap();
    let mut prj = demo_project();
    prj.info.id = Project::new_with_id().info.id;
    ProjectFolder::create(&dir, &prj).unwrap();
    let entry = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap().file_name().unwrap().to_str().unwrap().to_string();
    let repo = top.0.join("repo");
    for args in [&["init", "-q"][..], &["config", "user.name", "Test"], &["config", "user.email", "test@example.com"], &["config", "commit.gpgsign", "false"], &["config", "core.hooksPath", "no-hooks"], &["add", "-A"], &["commit", "-q", "-m", "first"]] {
        git(&repo, args, None).unwrap();
    }
    let mut answers = Answers::new();
    foreign(&dir, None).unwrap().allow(&mut answers);
    let order = Order { dir: &dir, entry: &entry, program: None, answers: &answers };
    let make = |name: &str| match create(&order, name, &|| false).unwrap() {
        Asked::Done(Made { folder, note: None }) => folder,
        Asked::Done(made) => panic!("{made:?}"),
        Asked::Asks(question) => panic!("{:?}", question.items),
    };
    let (key, main) = open(&dir, &entry);
    assert_eq!(layout::project_key(&dir.join(&entry)), Some(key), "the main work tree is known by the project alone");
    let (one, two) = (make("agent/one"), make("agent/two"));
    let ((one_key, mut a), (_, mut b)) = (open(&one, &entry), open(&two, &entry));
    assert!(main.client != 0 && main.client != a.client && main.client != b.client && a.client != b.client, "{} {} {}", main.client, a.client, b.client);
    // A page in each of them, merged: no id is there twice.
    let ids = [a.new_id(), b.new_id()];
    assert_ne!(ids[0], ids[1]);
    working_copy::keep_here(&a, &one_key).unwrap();
    // A clone is no linked work tree: it goes on as the number of the computer.
    let (main_key, mut main) = open(&dir, &entry);
    let last = main.new_id();
    working_copy::keep_here(&main, &main_key).unwrap();
    let copy = |name: &str| clone(&Address::of_folder(&repo), &top.0, name, &|| false).unwrap().folder.join("plant");
    let (_, mut here) = open(&copy("clone"), &entry);
    assert_eq!(here.client, main.client);
    assert!(here.new_id() > last, "no id is given twice on this computer");
    // The number of a removed work tree is taken up by the next one, after the ids it gave.
    let tree = trees(&dir).unwrap().into_iter().find(|tree| tree.branch.as_deref() == Some("agent/one")).unwrap();
    assert!(matches!(remove(&order, &tree.top, &|| false), Ok(Asked::Done(()))));
    let (three_key, mut c) = open(&make("agent/three"), &entry);
    assert_eq!((three_key, c.client), (one_key, a.client));
    assert!(c.new_id() > ids[0]);
    // On another computer a clone takes a number the project does not know yet.
    ProjectFolder::open(&dir.join(&entry)).unwrap().save(&main).unwrap();
    // The number is in a new file, which `commit -a` would leave out.
    git(&repo, &["add", "-A"], None).unwrap();
    git(&repo, &["commit", "-q", "-m", "the number of this computer"], None).unwrap();
    working_copy::install_file(Some(top.0.join("other computer").join(FILE))).unwrap();
    let there = open(&copy("there"), &entry).1.client;
    assert!(there != 0 && there != main.client, "{there}");
}
