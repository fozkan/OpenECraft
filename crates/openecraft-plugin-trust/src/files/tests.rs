use super::*;
use crate::testing::Temp;

fn digest_of(tmp: &Temp) -> String {
    Files::read(&tmp.0).unwrap().digest().to_string()
}

#[test]
fn the_digest_is_of_names_and_contents_and_leaves_out_only_the_signature() {
    let tmp = Temp::new("digest");
    let first = digest_of(&tmp);
    assert!(first.len() == 64 && first.chars().all(|c| c.is_ascii_hexdigit()));
    tmp.write(SIGNATURE, "{}");
    assert_eq!(digest_of(&tmp), first);
    std::fs::create_dir(tmp.0.join(".git")).unwrap();
    tmp.write(".git/HEAD", "x");
    assert_eq!(digest_of(&tmp), first, "never installed");
    // Only the one beside plugin.json is the signature.
    tmp.write(&format!("lib/{SIGNATURE}"), "{}");
    assert_ne!(digest_of(&tmp), first);
    std::fs::remove_file(tmp.0.join("lib").join(SIGNATURE)).unwrap();
    tmp.write("lib/main.txt", "two");
    assert_ne!(digest_of(&tmp), first, "same size, other content");
    tmp.write("lib/main.txt", "one");
    assert_eq!(digest_of(&tmp), first, "the time of a file does not count");
    std::fs::rename(tmp.0.join("lib/main.txt"), tmp.0.join("lib/more.txt")).unwrap();
    assert_ne!(digest_of(&tmp), first, "the same content under another name");
}

/// The digest is part of the format of signatures and company sets: another value breaks all of them.
#[test]
fn the_digest_of_a_known_folder_stays() {
    let tmp = Temp::new("known");
    std::fs::remove_file(tmp.0.join("plugin.json")).unwrap();
    let mut all = FORMAT.to_vec();
    all.extend(12u64.to_be_bytes());
    all.extend(b"lib/main.txt");
    all.extend(3u64.to_be_bytes());
    all.extend(Sha256::digest(b"one"));
    let by_hand: String = Sha256::digest(&all).iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(digest_of(&tmp), by_hand);
}

#[test]
fn a_changed_an_added_and_a_removed_file_are_noticed_also_with_the_old_time() {
    let tmp = Temp::new("changes");
    let files = Files::read(&tmp.0).unwrap();
    assert_eq!(files.unchanged(), Ok(()));
    let path = tmp.0.join("lib/main.txt");
    let time = path.metadata().unwrap().modified().unwrap();
    tmp.write("lib/main.txt", "two");
    std::fs::File::options().write(true).open(&path).unwrap().set_modified(time).unwrap();
    assert!(files.unchanged().is_err());
    tmp.write("lib/main.txt", "one");
    assert_eq!(files.unchanged(), Ok(()));
    tmp.write("lib/new.txt", "");
    assert!(files.unchanged().is_err());
    std::fs::remove_file(tmp.0.join("lib/new.txt")).unwrap();
    std::fs::remove_file(path).unwrap();
    assert!(files.unchanged().is_err());
}

#[test]
fn a_large_plugin_is_compared_by_size_and_time() {
    let tmp = Temp::new("large");
    std::fs::File::create(tmp.0.join("data.bin")).unwrap().set_len(SMALL + 1).unwrap();
    let files = Files::read(&tmp.0).unwrap();
    assert_eq!(files.unchanged(), Ok(()));
    let later = SystemTime::now() + std::time::Duration::from_secs(60);
    std::fs::File::options().write(true).open(tmp.0.join("data.bin")).unwrap().set_modified(later).unwrap();
    assert!(files.unchanged().is_err());
}

#[cfg(unix)]
#[test]
fn what_has_no_place_in_the_digest_is_an_error() {
    let tmp = Temp::new("links");
    std::os::unix::fs::symlink("/etc/hosts", tmp.0.join("lib/link")).unwrap();
    assert!(Files::read(&tmp.0).unwrap_err().contains("symbolic link"));
    std::fs::remove_file(tmp.0.join("lib/link")).unwrap();
    tmp.write("a\\b", "");
    assert!(Files::read(&tmp.0).is_err());
    std::fs::remove_file(tmp.0.join("a\\b")).unwrap();
    tmp.write("Lib.txt", "");
    tmp.write("lib.txt", "");
    // A file system without upper and lower case has one file here.
    if std::fs::read_dir(&tmp.0).unwrap().count() == 4 {
        assert!(Files::read(&tmp.0).unwrap_err().contains("upper and lower case"));
    }
}
