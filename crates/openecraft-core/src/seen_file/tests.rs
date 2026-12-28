use super::*;
use crate::error_kind::kind_of;

fn file(name: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("openecraft-seen-file-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("Plant.oec");
    std::fs::write(&file, "{\"a\":1}").unwrap();
    (dir, file)
}

fn save(file: &Path, content: &str, seen: Option<&SeenFile>, overwrite: bool) -> Result<Written, String> {
    write(file, content.as_bytes(), seen, overwrite, || Ok(()))
}

#[test]
fn a_file_another_program_changed_is_written_over_only_when_told_and_then_kept() {
    let (dir, file) = file("changed");
    let seen = SeenFile::of(&file, b"{\"a\":1}");
    let first = save(&file, "{\"a\":2}", Some(&seen), false).unwrap();
    assert!(first.kept.is_none() && first.note().is_none());
    // Of the same length and time: the content tells.
    let time = std::fs::metadata(&file).unwrap().modified().unwrap();
    std::fs::write(&file, "{\"a\":3}").unwrap();
    std::fs::File::options().write(true).open(&file).unwrap().set_modified(time).unwrap();
    let mut backed = false;
    let e = write(&file, b"{\"a\":4}", Some(&first.seen), false, || {
        backed = true;
        Ok(())
    })
    .unwrap_err();
    assert_eq!(kind_of(&e), ErrorKind::ChangedElsewhere);
    assert!(e.contains("Plant.oec") && !backed, "no backup is taken of the file either: {e}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\"a\":3}");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    let over = save(&file, "{\"a\":4}", Some(&first.seen), true).unwrap();
    let kept = over.kept.clone().unwrap();
    assert_eq!((std::fs::read_to_string(&kept).unwrap().as_str(), kept.ends_with("Plant.oec.replaced-1")), ("{\"a\":3}", true));
    assert!(over.note().unwrap().contains("Plant.oec.replaced-1"));
    assert_eq!(fsys::replaced_copies(&file), [kept]);
    // The next save knows the file.
    save(&file, "{\"a\":5}", Some(&over.seen), false).unwrap();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_changed_while_it_is_saved_is_kept_too() {
    let (dir, file) = file("race");
    let seen = SeenFile::of(&file, b"{\"a\":1}");
    let meanwhile = || std::fs::write(&file, "{\"theirs\":1}").map_err(|e| e.to_string());
    let e = write(&file, b"{\"a\":2}", Some(&seen), false, meanwhile).unwrap_err();
    assert_eq!(kind_of(&e), ErrorKind::ChangedElsewhere);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\"theirs\":1}");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing is left beside it");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_that_is_gone_or_the_same_or_another_is_written() {
    let (dir, file) = file("gone");
    let seen = SeenFile::of(&file, b"{\"a\":1}");
    // Another program made the same change.
    std::fs::write(&file, "{\"a\":2}").unwrap();
    assert!(save(&file, "{\"a\":2}", Some(&seen), false).unwrap().note().is_none());
    std::fs::remove_file(&file).unwrap();
    let again = save(&file, "{\"a\":3}", Some(&seen), false).unwrap();
    assert!(again.gone && again.note().is_some() && file.is_file());
    // Another file the user chose: what is known of the first says nothing about it.
    let other = dir.join("Other.oec");
    std::fs::write(&other, "{\"b\":1}").unwrap();
    assert_eq!(save(&other, "{\"a\":3}", Some(&seen), false).unwrap().seen, SeenFile::of(&other, b"{\"a\":3}"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_is_not_written_over_when_the_other_version_cannot_be_kept() {
    let (dir, file) = file("full");
    let seen = SeenFile::of(&file, b"{\"a\":1}");
    std::fs::write(&file, "{\"theirs\":1}").unwrap();
    for n in 1..1000 {
        std::fs::write(dir.join(format!("Plant.oec.replaced-{n}")), "").unwrap();
    }
    assert!(save(&file, "{\"a\":2}", Some(&seen), true).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\"theirs\":1}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_changed_or_removed_while_it_is_saved_is_noticed_by_its_content() {
    let (dir, file) = file("same-size");
    let seen = SeenFile::of(&file, b"{\"a\":1}");
    // As long as before and with the same time.
    let time = std::fs::metadata(&file).unwrap().modified().unwrap();
    let meanwhile = || {
        std::fs::write(&file, "{\"a\":9}").unwrap();
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(time).unwrap();
        Ok(())
    };
    let e = write(&file, b"{\"a\":2}", Some(&seen), false, meanwhile).unwrap_err();
    assert_eq!(kind_of(&e), ErrorKind::ChangedElsewhere);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\"a\":9}");
    // Removed meanwhile: written, and said.
    let seen = SeenFile::of(&file, b"{\"a\":9}");
    let written = write(&file, b"{\"a\":2}", Some(&seen), false, || std::fs::remove_file(&file).map_err(|e| e.to_string())).unwrap();
    assert!(written.gone && written.note().is_some());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{\"a\":2}");
    let _ = std::fs::remove_dir_all(dir);
}
