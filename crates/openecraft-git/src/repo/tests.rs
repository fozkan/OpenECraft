use super::*;

#[test]
fn only_the_files_the_project_reader_needs_are_read_from_git() {
    assert_eq!(project_paths("P.oecproj"), ["P.oecproj", "project.json", "pages", "data", "library", "documents", "models"]);
    assert_eq!(project_paths("plant.oecp"), ["plant.oecp", "pages", "data", "files"]);
    assert!(reads_content("P.oecproj", "p.OECPROJ") && reads_content("P.oecproj", "pages/1.json"));
    assert!(!reads_content("P.oecproj", "documents/sheet.pdf") && !reads_content("plant.oecp", "files/ab12.step"));
}

#[test]
fn the_manifest_is_found_in_a_revision_whatever_its_case() {
    let names = ["Plant.oecproj".to_string(), "pages".to_string()];
    assert_eq!(entry_in(&names, "plant.oecproj"), "Plant.oecproj");
    assert_eq!(entry_in(&names, "Plant.oecproj"), "Plant.oecproj");
    assert_eq!(entry_in(&names, "other.oecproj"), "other.oecproj", "missing: named as asked");
}

#[test]
fn the_git_of_macos_without_the_developer_tools_is_not_started() {
    let path = |folders: &[&str]| std::env::join_paths(folders).unwrap();
    let (system, other) = (path(&["/opt/none", "/usr/bin"]), path(&["/opt/bin", "/usr/bin"]));
    let there = |file: &Path| file == Path::new("/usr/bin/git") || file == Path::new("/opt/bin/git");
    assert!(is_stand_in(&system, there, || false));
    assert!(!is_stand_in(&system, there, || true));
    assert!(!is_stand_in(&other, there, || false), "another git comes first");
    assert!(!is_stand_in(&system, |_| false, || false), "no git at all");
}

#[test]
fn content_a_filter_changed_is_told() {
    let pointer = |oid: &str, more: &str| format!("version https://git-lfs.github.com/spec/v1\n{more}oid {oid}\nsize 3\n");
    let hash = sha256(b"one");
    let named = format!("documents/{hash}.pdf");
    assert_eq!(filtered(&named, b"one"), None);
    assert_eq!(filtered(&named, b"encrypted"), Some(hash.clone()), "whatever the filter");
    assert_eq!(filtered("models/a.step", pointer(&format!("sha256:{hash}"), "").as_bytes()), Some(hash.clone()));
    assert_eq!(filtered("models/a.step", b"one"), None);
    // The hash is that of what the extension made of the file.
    let extended = pointer(&format!("sha256:{hash}"), &format!("ext-0-pack sha256:{hash}\n"));
    assert_eq!(filtered("models/a.step", extended.as_bytes()), Some(String::new()));
}
