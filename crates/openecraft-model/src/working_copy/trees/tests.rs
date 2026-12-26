use super::super::{Store, MAX_NUMBER, NAME, SHARED};
use super::*;
use crate::model::Project;
use crate::objectid::{client_of, counter_of, Client};
use std::sync::{Arc, Mutex};

type File = Arc<Mutex<Option<Vec<u8>>>>;

/// A program of the computer whose record is in `file`.
fn program(file: &File) -> Installed {
    let (read, write) = (file.clone(), file.clone());
    let store = Store {
        read: Box::new(move || read.lock().unwrap().clone()),
        write: Box::new(move |c| {
            let mut file = write.lock().unwrap();
            *file = Some(c.merged(file.as_deref()));
            Ok(())
        }),
    };
    Installed::new(Computer::new(|| 7), Some(store))
}

/// The project `at` opened under `key`.
fn open(at: &Project, record: &mut Installed, key: &str) -> Project {
    let mut prj = at.clone();
    prj.work_with(record, key);
    prj
}

const THERE: fn(&str) -> bool = |_| false;

#[test]
fn two_work_trees_take_different_client_numbers() {
    let file = File::default();
    let (mut editor, mut agent) = (program(&file), program(&file));
    let base = Project::default();
    // Neither has written anything when the other is opened.
    let main = open(&base, &mut editor, "p");
    let (one, two) = (agent.tree_key("p", "git/one", THERE), editor.tree_key("p", "git/two", THERE));
    let (mut a, mut b) = (open(&base, &mut agent, &one), open(&base, &mut editor, &two));
    let numbers = BTreeSet::from([main.client, a.client, b.client]);
    assert!(numbers.len() == 3 && !numbers.contains(&0), "{numbers:?}");
    assert_ne!(a.new_id(), b.new_id());
    // Each with a registration of its own, which the other sees as another working copy.
    assert_ne!(a.clients.get(a.client).unwrap().computer, b.clients.get(b.client).unwrap().computer);
    // The computer without work trees is as before.
    assert_eq!(open(&base, &mut program(&File::default()), "p").client, main.client);
    // Opened again, each is the same, also in another program, and goes on after its own ids.
    agent.keep(&a, &one).unwrap();
    assert_eq!(editor.tree_key("p", "git/one", THERE), one);
    let mut again = open(&base, &mut editor, &one);
    let id = again.new_id();
    assert_eq!((client_of(id), counter_of(id)), (a.client, 1));
}

#[test]
fn the_number_of_a_removed_work_tree_is_taken_up_again() {
    let file = File::default();
    let mut record = program(&file);
    let base = Project::default();
    let one = record.tree_key("p", "git/one", THERE);
    let mut a = open(&base, &mut record, &one);
    for _ in 0..5 {
        a.new_id();
    }
    record.keep(&a, &one).unwrap();
    // While its folder is there another one is not given it; of another project it is none.
    let two = record.tree_key("p", "git/two", THERE);
    assert_ne!(two, one);
    assert_ne!(project_in(&record.tree_key("q", "git/two", |_| true)), "p");
    let next = record.tree_key("p", "git/three", |tree| tree == "git/one");
    assert_eq!(next, one);
    let mut b = open(&base, &mut record, &next);
    assert_eq!(b.client, a.client);
    assert_eq!(counter_of(b.new_id()), 5, "no id is given twice");
    // The one that was taken for removed gets another.
    assert_ne!(record.tree_key("p", "git/one", THERE), one);
}

/// Two programs take the slot of the same removed work tree at the same time.
#[test]
fn one_slot_is_never_given_to_two_work_trees() {
    let file = File::default();
    let mut first = program(&file);
    let old = first.tree_key("p", "git/old", THERE);
    let mut second = program(&file);
    let gone = |tree: &str| {
        // Before the first writes its claim the second makes its own.
        if tree == "git/old" && file.lock().unwrap().as_ref().is_some_and(|f| !String::from_utf8_lossy(f).contains("git/fast")) {
            second_takes(&file);
        }
        tree == "git/old"
    };
    fn second_takes(file: &File) {
        program(file).tree_key("p", "git/fast", |tree| tree == "git/old");
    }
    let slow = first.tree_key("p", "git/slow", gone);
    assert_ne!(slow, old);
    assert_eq!(second.tree_key("p", "git/fast", THERE), old);
    assert_eq!(second.tree_key("p", "git/slow", THERE), slow);
}

#[test]
fn numbers_given_up_and_the_shared_key_go_by_work_tree() {
    let file = File::default();
    let mut record = program(&file);
    let base = Project::default();
    let one = record.tree_key("p", "git/one", THERE);
    let a = open(&base, &mut record, &one);
    record.retire(&one, &[a.client]).unwrap();
    assert!(record.keep(&a, &one).is_err());
    assert_ne!(open(&base, &mut record, &one).client, a.client);
    // Split projects share a key, in a work tree too.
    let split = record.tree_key(SHARED, "git/one", THERE);
    let s = open(&base, &mut record, &split);
    record.retire(&split, &[s.client]).unwrap();
    record.keep(&s, &split).unwrap();
}

#[test]
fn records_of_before_and_of_one_run_know_no_work_trees() {
    let old = Computer::parse(Some(br#"{ "id": "abc", "counters": { "p": { "5": 9 } } }"#)).unwrap();
    assert!(old.trees.is_empty() && !String::from_utf8(old.to_json()).unwrap().contains("trees"));
    assert_eq!(old.next("p", 5), 9);
    let mut run = Installed::new(Computer::new(|| 1), None);
    assert_eq!(run.tree_key("p", "git/one", THERE), "p");
}

#[test]
fn no_number_is_left_for_a_work_tree_when_all_are_taken() {
    let mut record = program(&File::default());
    let mut full = Project::default();
    for number in 1..=MAX_NUMBER {
        full.clients.add(Client { number, name: NAME.into(), computer: "other".into() });
    }
    let key = record.tree_key("p", "git/one", THERE);
    assert_eq!(open(&full, &mut record, &key).client, 0);
}
