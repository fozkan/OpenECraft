use super::*;

#[test]
fn the_sign_in_of_an_address_is_not_shown() {
    assert_eq!(without_sign_in("fatal: 'https://me:p@ss@example.com/a/b@c.git/' and ssh://git@example.com:22/x"), "fatal: 'https://example.com/a/b@c.git/' and ssh://example.com:22/x");
    assert_eq!(without_sign_in("no address, me@example.com:a/b, http://example.com"), "no address, me@example.com:a/b, http://example.com");
}

/// A stopped git holds its lock file for a moment longer on Windows.
#[test]
fn a_lock_file_still_held_is_removed_once_it_is_free() {
    let lock = std::env::temp_dir().join(format!("{}.lock", name()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
    let held = options.open(&lock).unwrap();
    let holder = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        drop(held);
    });
    remove_lock(&lock);
    assert!(!lock.exists());
    holder.join().unwrap();
    remove_lock(&lock);
}
