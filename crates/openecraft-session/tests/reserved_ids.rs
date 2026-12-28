//! The object numbers of the programs of one computer (`openecraft_core::working_copy::Reserved`): none is given twice. A
//! test binary of its own: the record of the computer is put in place for the process.

use openecraft_core::model::Project;
use openecraft_core::objectid::counter_of;
use openecraft_core::working_copy::{install_file, keep_here, with_installed};
use std::collections::BTreeSet;

const KEY: &str = "0f4c2a9e";

/// A program that opens the project.
fn program() -> Project {
    let mut prj = Project::default();
    prj.work_here(KEY);
    prj
}

#[test]
fn no_two_programs_of_a_computer_give_the_same_id() {
    let dir = std::env::temp_dir().join(format!("openecraft-reserved-ids-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let record = dir.join("computer.json");
    install_file(Some(record.clone())).unwrap();
    let read = || std::fs::read(&record).unwrap();

    // One that gives no id writes nothing.
    let before = read();
    let (mut one, mut two) = (program(), program());
    keep_here(&one, KEY).unwrap();
    assert!(read() == before);
    // Both opened before either gave an id: every id is another one, also past the first block.
    let mut given = BTreeSet::new();
    for _ in 0..1000 {
        assert!(given.insert(one.new_id()) && given.insert(two.new_id()));
    }
    // The same edit tried twice gives the same ids; one beside it has its own.
    let (mut tried, mut again, mut beside) = (one.clone(), one.clone(), one.clone());
    beside.id_floor.2 = one.id_floor.apart();
    let ids: Vec<u64> = (0..500).map(|_| tried.new_id()).collect();
    assert_eq!(ids, (0..500).map(|_| again.new_id()).collect::<Vec<_>>());
    assert!((0..500).all(|_| !ids.contains(&beside.new_id())));
    // The blocks grow: a large import does not write the record for every few objects.
    let mut large = program();
    let writes: BTreeSet<Vec<u8>> = (0..100_000).filter_map(|n| { large.new_id(); (n % 50 == 0).then(&read) }).collect();
    assert!(writes.len() < 20, "{} writes", writes.len());

    // While the record cannot be written ids are given, but no file with them is written.
    let kept = read();
    let mut late = program();
    std::fs::remove_file(&record).unwrap();
    std::fs::create_dir(&record).unwrap();
    let id = late.new_id();
    assert_eq!(late.new_id(), id + 1);
    assert!(keep_here(&late, KEY).is_err());
    std::fs::remove_dir(&record).unwrap();
    std::fs::write(&record, &kept).unwrap();
    keep_here(&late, KEY).unwrap();
    assert!(program().new_id() > id + 1);
    // Another program gave them meanwhile: they are not written at all.
    let mut lost = program();
    let kept = read();
    std::fs::remove_file(&record).unwrap();
    std::fs::create_dir(&record).unwrap();
    let id = lost.new_id();
    std::fs::remove_dir(&record).unwrap();
    std::fs::write(&record, &kept).unwrap();
    assert_eq!(program().new_id(), id);
    assert!(keep_here(&lost, KEY).is_err());
    let next = with_installed(|r| r.computer().next(KEY, lost.client)).unwrap();
    assert!(next > counter_of(id));
    // Used up: an error before a file is written, never a number again from the start.
    let mut last = program();
    last.id_floor.0 = (1 << 46) - 1;
    let id = last.new_id();
    assert!(counter_of(id) == (1 << 46) - 1 && keep_here(&last, KEY).unwrap_err().contains("no object number left"));
    let _ = std::fs::remove_dir_all(&dir);
}
