use super::*;
use crate::{kind_of, Plugins};
use openecraft_core::zip::ZipWriter;

/// A folder of one test, deleted at its end.
struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Temp {
        let dir = std::env::temp_dir().join(format!("openecraft-install-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }

    fn installer(&self) -> Installer<'static> {
        Installer::new(self.0.join("plugins"), vec!["statistics".into()], &|url| Err(format!("no network in tests: {url}")))
    }

    /// What lies in the folder of the plugins.
    fn plugins(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.0.join("plugins")).into_iter().flatten().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `plugin.json` of a plugin whose program does not exist: starting it would fail.
fn manifest(id: &str, version: &str, more: &str) -> String {
    format!(r#"{{ "id": "{id}", "name": "Test", "version": "{version}"{more}, "run": ["openecraft-no-such-program"] }}"#)
}

fn write(dir: &Path, id: &str, version: &str, more: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(external::MANIFEST), manifest(id, version, more)).unwrap();
    std::fs::write(dir.join("main.txt"), version).unwrap();
}

fn has_git() -> bool {
    match Command::new("git").arg("--version").output() {
        Ok(_) => true,
        Err(e) => {
            assert!(std::env::var_os("CI").is_none(), "git is needed: {e}");
            eprintln!("skipped: no git on this computer ({e})");
            false
        }
    }
}

/// Runs git in the repository of a test, with nothing of the user's own settings.
fn in_repo(dir: &Path, args: &[&str]) {
    let settings = ["user.name=Test", "user.email=test@example.com", "commit.gpgsign=false", "tag.gpgsign=false", "core.hooksPath=no-hooks", "core.autocrlf=false"];
    let mut all: Vec<&str> = settings.iter().flat_map(|s| ["-c", s]).collect();
    all.extend(args);
    git(None, Some(dir), &all).unwrap();
}

fn commit(dir: &Path, tag: Option<&str>) {
    in_repo(dir, &["add", "-A"]);
    in_repo(dir, &["commit", "-q", "--allow-empty", "-m", "change"]);
    if let Some(tag) = tag {
        in_repo(dir, &["tag", "-a", tag, "-m", tag]);
    }
}

fn repository(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    in_repo(dir, &["init", "-q"]);
}

#[test]
fn a_plugin_installs_from_a_repository_updates_to_a_newer_tag_and_uninstalls() {
    if !has_git() {
        return;
    }
    let tmp = Temp::new("git");
    let (repo, installer) = (tmp.0.join("repo"), tmp.installer());
    repository(&repo);
    write(&repo, "notes", "1.9", "");
    commit(&repo, Some("v1.9"));
    let url = repo.display().to_string();
    let first = installer.install(&url, "", None).unwrap();
    assert_eq!((first.id.as_str(), first.version.as_str(), first.tag.as_deref()), ("notes", "1.9", Some("v1.9")));
    assert_eq!(tmp.plugins(), ["notes", "notes.install.json"], "nothing is left of the installation");
    assert!(!installer.plugin_dir("notes").join(".git").exists());
    // The plugin is found where it is loaded from, and was not started until now.
    let mut plugins = Plugins::default();
    plugins.load_dir(&tmp.0.join("plugins"), &|_: &crate::trust::Candidate| crate::trust::Verdict::Load(crate::trust::may_change()));
    assert!(plugins.errors.len() == 1 && plugins.errors[0].contains("openecraft-no-such-program"), "{:?}", plugins.errors);
    assert_eq!(kind_of(&installer.install(&url, "", None).unwrap_err()), ErrorKind::NameConflict);
    assert_eq!((installer.newer("notes").unwrap(), installer.update("notes", None).unwrap()), (None, None));

    // 1.10 follows 1.9; a preview is no update, nor is a commit without a tag; a branch named like the tag is not taken for it.
    write(&repo, "notes", "1.10", "");
    commit(&repo, Some("v1.10"));
    write(&repo, "notes", "2.0-beta", "");
    commit(&repo, Some("v2.0-beta"));
    write(&repo, "notes", "unreleased", "");
    commit(&repo, None);
    assert_eq!(installer.newer("notes").unwrap().as_deref(), Some("v1.10"));
    let second = installer.update("notes", None).unwrap().unwrap();
    assert_eq!((second.version.as_str(), second.tag.as_deref()), ("1.10", Some("v1.10")));
    assert_eq!(std::fs::read_to_string(installer.plugin_dir("notes").join("main.txt")).unwrap(), "1.10");
    assert_eq!(installer.installed().unwrap(), [second]);
    assert_eq!(installer.newer("notes").unwrap(), None);

    // Any tag can be chosen, also an older one; one that does not exist changes nothing.
    assert_eq!(installer.update("notes", Some("v2.0-beta")).unwrap().unwrap().version, "2.0-beta");
    assert_eq!(installer.newer("notes").unwrap(), None, "1.10 is older than the preview of 2.0");
    assert_eq!(kind_of(&installer.update("notes", Some("v9")).unwrap_err()), ErrorKind::NotFound);
    assert_eq!(installer.installed().unwrap()[0].version, "2.0-beta");

    installer.uninstall("notes").unwrap();
    assert_eq!(tmp.plugins(), Vec::<String>::new());
    assert_eq!(kind_of(&installer.uninstall("notes").unwrap_err()), ErrorKind::NotFound);
    in_repo(&repo, &["branch", "v1.10"]);
    assert!(installer.install(&url, "", Some("v1.10")).map_or(true, |i| i.version == "1.10"));
}

#[test]
fn a_repository_without_version_tags_is_followed_by_its_commits_and_a_plugin_may_lie_in_a_folder_of_it() {
    if !has_git() {
        return;
    }
    let tmp = Temp::new("folder");
    let (repo, installer) = (tmp.0.join("repo"), tmp.installer());
    repository(&repo);
    write(&repo.join("plugins").join("notes"), "notes", "1", "");
    write(&repo.join("plugins").join("other"), "other", "1", "");
    commit(&repo, None);
    let bare = tmp.0.join("bare.git");
    in_repo(&tmp.0, &["clone", "-q", "--bare", &repo.display().to_string(), &bare.display().to_string()]);
    // The folder after the path of a repository, or as its own parameter.
    let notes = installer.install(&format!("{}/plugins/notes", bare.display()), "", None).unwrap();
    assert_eq!((notes.source, notes.folder, notes.tag), (bare.display().to_string(), "plugins/notes".to_string(), None));
    let other = installer.install(&repo.display().to_string(), "plugins/other", None).unwrap();
    assert!(other.commit.is_some() && installer.newer("other").unwrap().is_none());
    commit(&repo, None);
    assert!(installer.newer("other").unwrap().is_some());
    assert_ne!(installer.update("other", None).unwrap().unwrap().commit, other.commit);
    // No plugin at the root, a folder that leaves the repository, a transport that runs a command.
    assert!(installer.install(&repo.display().to_string(), "", None).unwrap_err().contains("plugin.json"));
    for folder in ["..", "../bare.git", "plugins/../../x", "/etc", "C:/x", ".git"] {
        assert_eq!(kind_of(&installer.install(&repo.display().to_string(), folder, None).unwrap_err()), ErrorKind::Refused, "{folder}");
    }
    let marker = tmp.0.join("ran");
    let e = installer.install(&format!("ext::sh -c touch% {}", slashes(&marker)), "", None).unwrap_err();
    assert!(e.contains("not allowed") && !marker.exists(), "{e}");
    assert_eq!(kind_of(&installer.install("--upload-pack=x", "", None).unwrap_err()), ErrorKind::Refused);
}

#[test]
fn a_plugin_whose_api_range_excludes_the_host_is_refused_and_the_installed_version_stays() {
    let tmp = Temp::new("range");
    let (from, installer) = (tmp.0.join("source"), tmp.installer());
    write(&from, "notes", "1", &format!(r#", "api": 1, "api_max": {}"#, crate::API_VERSION));
    installer.install(&from.display().to_string(), "", None).unwrap();
    write(&from, "notes", "2", r#", "api": 1, "api_max": 1"#);
    let e = installer.update("notes", None).unwrap_err();
    assert!(e.contains("API 1 to 1") && e.contains(&format!("has API {}", crate::API_VERSION)), "{e}");
    assert_eq!(installer.installed().unwrap()[0].version, "1");
    assert_eq!(std::fs::read_to_string(installer.plugin_dir("notes").join("main.txt")).unwrap(), "1");
}

#[test]
fn a_wasm_plugin_is_installed_and_one_that_wants_an_unknown_capability_leaves_it() {
    let tmp = Temp::new("wasm");
    let (from, installer) = (tmp.0.join("source"), tmp.installer());
    let write = |version: &str, capability: &str| {
        std::fs::create_dir_all(&from).unwrap();
        std::fs::write(from.join(external::MANIFEST), format!(r#"{{ "id": "notes", "name": "Test", "version": "{version}", "wasm": "notes.wasm", "capabilities": ["{capability}"] }}"#)).unwrap();
    };
    write("1", "read_project");
    installer.install(&from.display().to_string(), "", None).unwrap();
    write("2", "read_files");
    let e = installer.update("notes", None).unwrap_err();
    assert!(e.contains("read_files") && kind_of(&e) == ErrorKind::NeedsUpgrade, "{e}");
    assert_eq!(installer.installed().unwrap()[0].version, "1");
}

#[test]
fn ids_that_are_no_folder_of_their_own_are_refused() {
    let tmp = Temp::new("ids");
    let (from, installer) = (tmp.0.join("source"), tmp.installer());
    for id in ["../evil", "..", "", "a/b", "Evil", "c:evil", "con", "lpt1", "statistics"] {
        write(&from, id, "1", "");
        assert!(installer.install(&from.display().to_string(), "", None).is_err(), "{id}");
        assert_eq!(tmp.plugins(), Vec::<String>::new(), "{id}");
    }
    // Nor does a name given to uninstall or update leave the folder.
    std::fs::write(tmp.0.join("evil.install.json"), r#"{ "id": "../evil", "source": "x" }"#).unwrap();
    std::fs::create_dir(tmp.0.join("evil")).unwrap();
    for id in ["../evil", "..\\evil", "."] {
        assert_eq!(kind_of(&installer.uninstall(id).unwrap_err()), ErrorKind::NotFound);
        assert_eq!(kind_of(&installer.update(id, None).unwrap_err()), ErrorKind::NotFound);
    }
    assert!(tmp.0.join("evil").is_dir() && tmp.0.join("evil.install.json").is_file());
    // A folder nobody installed is left alone.
    std::fs::create_dir_all(tmp.0.join("plugins").join("mine")).unwrap();
    assert!(installer.uninstall("mine").is_err());
    write(&from, "mine", "1", "");
    assert_eq!(kind_of(&installer.install(&from.display().to_string(), "", None).unwrap_err()), ErrorKind::NameConflict);
    assert_eq!(tmp.plugins(), ["mine"]);
}

#[test]
fn a_folder_is_copied_and_updates_when_its_version_changes_but_never_to_another_plugin() {
    let tmp = Temp::new("copy");
    let (from, installer) = (tmp.0.join("source"), tmp.installer());
    write(&from, "notes", "1", "");
    std::fs::create_dir(from.join("lib")).unwrap();
    std::fs::write(from.join("lib").join("a.txt"), "a").unwrap();
    let path = from.display().to_string();
    assert!(installer.install(&path, "", Some("v1")).is_err(), "a folder has no tags");
    installer.install(&path, "", None).unwrap();
    assert!(installer.plugin_dir("notes").join("lib").join("a.txt").is_file());
    assert_eq!(installer.newer("notes").unwrap(), None);
    std::fs::remove_dir_all(from.join("lib")).unwrap();
    write(&from, "notes", "2", "");
    assert_eq!(installer.newer("notes").unwrap().as_deref(), Some("2"));
    installer.update("notes", None).unwrap().unwrap();
    assert!(!installer.plugin_dir("notes").join("lib").exists(), "files the new version lacks are gone");
    write(&from, "other", "3", "");
    assert_eq!(kind_of(&installer.update("notes", None).unwrap_err()), ErrorKind::Refused);
    assert_eq!(tmp.plugins(), ["notes", "notes.install.json"]);
    // The folder that holds the plugins would be copied into itself.
    write(&tmp.0, "all", "1", "");
    assert_eq!(kind_of(&installer.install(&tmp.0.display().to_string(), "", None).unwrap_err()), ErrorKind::Refused);
}

/// A virus scanner reads new files: Windows moves no folder with an open file in it.
#[test]
fn a_file_another_program_holds_for_a_moment_does_not_stop_an_update() {
    let tmp = Temp::new("held");
    let (from, installer) = (tmp.0.join("source"), tmp.installer());
    write(&from, "notes", "1", "");
    installer.install(&from.display().to_string(), "", None).unwrap();
    write(&from, "notes", "2", "");
    let held = std::fs::File::open(installer.plugin_dir("notes").join("main.txt")).unwrap();
    let scanner = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        drop(held);
    });
    assert_eq!(installer.update("notes", None).unwrap().unwrap().version, "2");
    scanner.join().unwrap();
}

#[test]
fn a_symbolic_link_in_a_plugin_is_refused() {
    let tmp = Temp::new("link");
    let (from, installer) = (tmp.0.join("source"), tmp.installer());
    write(&from, "notes", "1", "");
    std::fs::write(tmp.0.join("secret"), "secret").unwrap();
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(tmp.0.join("secret"), from.join("link"));
    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_file(tmp.0.join("secret"), from.join("link"));
    if let Err(e) = linked {
        eprintln!("skipped: this user may not make symbolic links ({e})");
        return;
    }
    assert_eq!(kind_of(&installer.install(&from.display().to_string(), "", None).unwrap_err()), ErrorKind::Refused);
    assert_eq!(tmp.plugins(), Vec::<String>::new());
}

fn zip(files: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = ZipWriter::new("2026-12-23");
    for (name, text) in files {
        zip.add(name, text.as_bytes());
    }
    zip.finish()
}

#[test]
fn an_archive_is_loaded_and_unpacked_and_no_name_in_it_leaves_its_folder() {
    let tmp = Temp::new("zip");
    let version = std::sync::Mutex::new("1");
    let download = |url: &str| {
        assert_eq!(url, "https://example.com/notes.zip");
        Ok(zip(&[("notes-main/plugin.json", &manifest("notes", &version.lock().unwrap(), "")), ("notes-main/lib/a.txt", "a")]))
    };
    let installer = Installer::new(tmp.0.join("plugins"), Vec::new(), &download);
    installer.install("https://example.com/notes.zip", "", None).unwrap();
    assert!(installer.plugin_dir("notes").join("lib").join("a.txt").is_file());
    assert_eq!(installer.update("notes", None).unwrap(), None);
    *version.lock().unwrap() = "2";
    assert_eq!(installer.update("notes", None).unwrap().unwrap().version, "2");
    installer.uninstall("notes").unwrap();

    let file = tmp.0.join("evil.zip");
    for name in ["../evil.txt", "/evil.txt", "a/../../evil.txt", "..\\evil.txt", "C:\\evil.txt", "a:stream"] {
        std::fs::write(&file, zip(&[("plugin.json", &manifest("notes", "1", "")), (name, "evil")])).unwrap();
        assert_eq!(kind_of(&installer.install(&file.display().to_string(), "", None).unwrap_err()), ErrorKind::Refused, "{name}");
        assert!(tmp.plugins().is_empty() && !tmp.0.join("evil.txt").exists(), "{name}");
    }
}

#[test]
fn sources_are_told_apart() {
    let git = |url: &str, folder: &str| Ok((Source::Git(url.into()), PathBuf::from(folder)));
    assert_eq!(source_of("https://github.com/owner/repo", ""), git("https://github.com/owner/repo", ""));
    assert_eq!(source_of("https://github.com/owner/repo/notes", "sub"), git("https://github.com/owner/repo", "notes/sub"));
    assert_eq!(source_of("https://example.com/a/b/repo.git/notes/", ""), git("https://example.com/a/b/repo.git", "notes"));
    assert_eq!(source_of("https://example.com/a/b/repo", "notes"), git("https://example.com/a/b/repo", "notes"));
    assert_eq!(source_of("git@example.com:a/repo.git/notes", ""), git("git@example.com:a/repo.git", "notes"));
    assert!(matches!(source_of("https://example.com/notes.ZIP", ""), Ok((Source::Archive(_), _))));
    assert!(source_of("https://user:secret@example.com/repo.git", "").unwrap_err().contains("credential"));
    assert!(source_of("HTTPS://user:secret@example.com/repo.git", "").unwrap_err().contains("credential"), "the scheme in any case");
    assert!(source_of("http://example.com/notes.zip", "").unwrap_err().contains("https"), "an archive comes encrypted, as a repository does");
    assert_eq!(kind_of(&source_of("no/such/folder", "").unwrap_err()), ErrorKind::NotFound);
    assert!(source_of("https://github.com/owner/repo/../..", "").is_err());
}

#[test]
fn tags_are_ordered_as_versions() {
    let v = |t: &str| version_of(t).unwrap();
    assert!(v("v1.10") > v("1.9") && v("1.0.1") > v("v1") && v("2.0") > v("2.0-beta") && v("2.0-beta") > v("1.9"));
    assert_eq!(v("v1.0.0"), v("1"));
    assert!(version_of("stable").is_none() && version_of("").is_none());
    let remote = Remote::read("aa\tHEAD\nbb\trefs/tags/v1\ncc\trefs/tags/v1^{}\ndd\trefs/tags/v2-rc1\nee\trefs/tags/stable");
    assert_eq!((remote.head.as_deref(), remote.newest().as_deref(), remote.tags["v1"].as_str()), (Some("aa"), Some("v1"), "cc"));
}

#[test]
fn a_plugin_is_taken_as_it_is_committed() {
    if !has_git() {
        return;
    }
    let tmp = Temp::new("committed");
    let repo = tmp.0.join("repo");
    let dir = repo.join("plugins").join("notes");
    repository(&repo);
    write(&dir, "notes", "1.0", "");
    std::fs::write(dir.join("main.txt"), "a\nb\n").unwrap();
    std::fs::write(repo.join(".gitignore"), "*.cache\nout/\n").unwrap();
    assert!(committed(&dir, "sig").err().unwrap().contains("not committed"));
    commit(&repo, None);
    // What Git makes of it on Windows, and a file it ignores.
    std::fs::remove_file(dir.join("main.txt")).unwrap();
    in_repo(&dir, &["-c", "core.autocrlf=true", "checkout", "--", "main.txt"]);
    assert_eq!(std::fs::read_to_string(dir.join("main.txt")).unwrap(), "a\r\nb\r\n");
    std::fs::write(dir.join("x.cache"), "").unwrap();
    std::fs::write(dir.join("sig"), "").unwrap();
    std::fs::write(repo.join("elsewhere.txt"), "").unwrap();
    let files = committed(&dir, "sig").unwrap().unwrap();
    assert_eq!(std::fs::read_to_string(files.dir().join("main.txt")).unwrap(), "a\nb\n");
    assert!(!files.dir().join("x.cache").exists() && !files.dir().join("sig").exists());
    let gone = files.dir();
    drop(files);
    assert!(!gone.exists());
    std::fs::write(dir.join("main.txt"), "other").unwrap();
    assert!(committed(&dir, "sig").is_err());
    // A folder the repository ignores is a folder like any other.
    write(&repo.join("out"), "notes", "1.0", "");
    assert!(committed(&repo.join("out"), "sig").unwrap().is_none());
}

/// Accepts connections and says nothing.
fn silent() -> (std::net::TcpListener, String) {
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("https://{}", server.local_addr().unwrap());
    (server, address)
}

#[test]
fn a_source_that_does_not_answer_is_given_up_and_git_is_stopped_with_its_helper() {
    use std::io::Read;
    if !has_git() {
        return;
    }
    let tmp = Temp::new("silent");
    let installer = Installer { patience: Duration::from_secs(10), ..tmp.installer() };
    let (server, address) = silent();
    let port = server.local_addr().unwrap();
    // What git's helper sent first, and whether its connection ended.
    let heard = std::thread::spawn(move || {
        let (mut connection, _) = server.accept().unwrap();
        connection.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        let mut buf = [0; 4096];
        let first = connection.read(&mut buf).unwrap();
        let end = std::iter::repeat_with(|| connection.read(&mut buf)).find(|r| !matches!(r, Ok(1..))).unwrap();
        (first, end.map_err(|e| e.kind()))
    });
    let url = format!("{address}/notes.git");
    let begun = Instant::now();
    let e = installer.put("notes", &url, "", Some("1.0"), &|_| Ok(())).unwrap_err();
    let took = begun.elapsed();
    // Ends the wait below when git was stopped before its helper connected.
    let _ = std::net::TcpStream::connect(port);
    assert!(kind_of(&e) == ErrorKind::Cancelled && e.contains(&url) && e.contains("10 s"), "{e}");
    assert!(took < openecraft_base::timing::limit(Duration::from_secs(20)), "{took:?}");
    assert!(tmp.plugins().is_empty(), "{:?}", tmp.plugins());
    let (first, end) = heard.join().unwrap();
    assert!(first > 0 && matches!(end, Ok(0) | Err(std::io::ErrorKind::ConnectionReset)), "the helper still runs: {first} {end:?}");
}

#[test]
fn a_download_that_does_not_end_is_given_up_and_what_is_installed_stays() {
    let tmp = Temp::new("slow");
    write(&tmp.0.join("source"), "notes", "1", "");
    tmp.installer().install(&tmp.0.join("source").display().to_string(), "", None).unwrap();
    let slow = Installer::new(tmp.0.join("plugins"), Vec::new(), &|_| {
        std::thread::sleep(Duration::from_secs(8));
        Err("too late".into())
    });
    let slow = Installer { patience: Duration::from_millis(200), ..slow };
    let e = slow.put("notes", "https://example.com/notes.zip", "", None, &|_| Ok(())).unwrap_err();
    assert!(kind_of(&e) == ErrorKind::Cancelled && e.contains("https://example.com/notes.zip"), "{e}");
    assert_eq!(tmp.installer().installed().unwrap()[0].version, "1");
}
