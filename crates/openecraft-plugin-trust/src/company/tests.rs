use super::*;
use crate::signature::sign;
use crate::testing::*;
use std::process::Command;

fn manifest(id: &str, version: &str) -> String {
    format!(r#"{{ "id": "{id}", "name": "Test", "version": "{version}", "run": ["openecraft-no-such-program"] }}"#)
}

fn installer(tmp: &Temp) -> Installer<'static> {
    Installer::new(tmp.0.join("plugins"), Vec::new(), &|url| Err(format!("no network in tests: {url}")))
}

/// The plugin `id` in the folder `at`; its digest.
fn plugin(at: &Path, id: &str, version: &str) -> String {
    std::fs::create_dir_all(at).unwrap();
    std::fs::write(at.join("plugin.json"), manifest(id, version)).unwrap();
    std::fs::write(at.join("main.txt"), version).unwrap();
    crate::files::Files::read(at).unwrap().digest().to_string()
}

fn company(tmp: &Temp, text: &str) -> Result<Company, String> {
    std::fs::create_dir_all(tmp.0.join("company")).unwrap();
    std::fs::write(tmp.0.join("company").join(FILE), text).unwrap();
    Company::read(&tmp.0.join("company").join(FILE))
}

/// Whether the gate loads the installed plugin `id` without asking.
fn loads(tmp: &Temp, company: &Company, id: &str) -> bool {
    let c = candidate(&tmp.0.join("plugins").join(id)).unwrap();
    matches!(company.with(Trust::default()).verdict(&c), Verdict::Load(_))
}

fn has_git() -> bool {
    let there = Command::new("git").arg("--version").output().is_ok();
    assert!(there || std::env::var_os("CI").is_none(), "git is needed");
    there
}

fn git(dir: &Path, args: &[&str]) {
    let settings = ["user.name=Test", "user.email=test@example.com", "commit.gpgsign=false", "tag.gpgsign=false", "core.hooksPath=no-hooks", "core.autocrlf=false"];
    let out = Command::new("git").arg("-C").arg(dir).args(settings.iter().flat_map(|s| ["-c", s])).args(args).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

fn commit(dir: &Path, tag: Option<&str>) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", "change"]);
    if let Some(tag) = tag {
        git(dir, &["tag", tag]);
    }
}

#[test]
fn a_set_from_repositories_loads_in_an_empty_folder_one_by_digest_and_one_by_signature() {
    if !has_git() {
        return;
    }
    let tmp = Temp::new("company-set");
    let (one, two, key) = (tmp.0.join("company").join("one"), tmp.0.join("two"), test_key(7));
    let digest = plugin(&one, "one", "1.0");
    plugin(&two, "two", "2.0");
    for repo in [&one, &two] {
        git(repo, &["init", "-q"]);
        commit(repo, None);
    }
    git(&one, &["tag", "v1.0"]);
    sign(&two, &key).unwrap();
    commit(&two, Some("v2.0"));
    let text = serde_json::json!({
        "plugins": [{ "id": "one", "source": "one", "digest": digest }, { "id": "two", "source": two, "version": "2.0" }],
        "keys": [{ "name": "ACME", "key": key.public().text() }],
    });
    let company = company(&tmp, &text.to_string()).unwrap();
    let out = company.install(&installer(&tmp));
    assert_eq!(out, Outcome { installed: vec![("one".into(), None), ("two".into(), None)], notes: vec![] });
    assert!(loads(&tmp, &company, "one") && loads(&tmp, &company, "two"));
    assert_eq!(company.install(&installer(&tmp)), Outcome::default(), "nothing is left to install");
    // Without the file nothing is trusted.
    assert!(!loads(&tmp, &Company::default(), "one") && !loads(&tmp, &Company::default(), "two"));

    // An older version the company signed does not load in place of the one it chose; it is replaced.
    let old = tmp.0.join("plugins").join("two");
    plugin(&old, "two", "1.0");
    std::fs::remove_file(old.join("plugin.sig.json")).unwrap();
    sign(&old, &key).unwrap();
    assert!(!loads(&tmp, &company, "two"));
    let out = company.install(&installer(&tmp));
    assert!(out.installed.len() == 1 && out.installed[0].1.is_some() && out.notes.is_empty(), "{out:?}");
    assert!(loads(&tmp, &company, "two"));
}

#[test]
fn an_entry_with_a_digest_takes_no_other_version_also_a_signed_one() {
    let tmp = Temp::new("company-digest");
    let (source, key) = (tmp.0.join("source"), test_key(7));
    let digest = plugin(&source, "one", "2.0");
    let text = serde_json::json!({ "plugins": [{ "id": "one", "source": source, "digest": digest }], "keys": [{ "key": key.public().text() }] });
    let company = company(&tmp, &text.to_string()).unwrap();
    assert_eq!(company.install(&installer(&tmp)).installed.len(), 1);

    // Its source holds an older one the company signed: what is installed stays.
    plugin(&source, "one", "1.0");
    sign(&source, &key).unwrap();
    assert_eq!(company.install(&installer(&tmp)), Outcome::default());
    std::fs::write(tmp.0.join("plugins").join("one").join("main.txt"), "changed").unwrap();
    let out = company.install(&installer(&tmp));
    assert!(out.installed.is_empty() && out.notes.len() == 1, "{out:?}");
    assert!(!loads(&tmp, &company, "one"));
    assert_eq!(std::fs::read_to_string(tmp.0.join("plugins").join("one").join("main.txt")).unwrap(), "changed", "not replaced by a wrong one");
}

#[test]
fn an_installation_replaces_no_folder_made_by_hand_and_a_failure_stops_no_other() {
    let tmp = Temp::new("company-hand");
    let digest = plugin(&tmp.0.join("source"), "one", "1.0");
    plugin(&tmp.0.join("plugins").join("one"), "one", "mine");
    let other = plugin(&tmp.0.join("other"), "other", "1.0");
    let text = serde_json::json!({ "plugins": [
        { "id": "one", "source": tmp.0.join("source"), "digest": digest },
        { "id": "gone", "source": tmp.0.join("no-such-folder"), "digest": digest },
        { "id": "wrong", "source": tmp.0.join("other"), "digest": other },
        { "id": "only_allowed", "digest": digest },
        { "id": "other", "source": tmp.0.join("other"), "digest": other },
    ] });
    let out = company(&tmp, &text.to_string()).unwrap().install(&installer(&tmp));
    assert_eq!(out.installed, [("other".to_string(), None)]);
    assert_eq!(out.notes.len(), 3, "{:?}", out.notes);
    assert_eq!(std::fs::read_to_string(tmp.0.join("plugins").join("one").join("main.txt")).unwrap(), "mine");
}

/// The company's folder is away, or its file broken: nothing is trusted, and it says so.
#[test]
fn a_file_that_cannot_be_read_trusts_nothing() {
    let tmp = Temp::new("company-unread");
    assert!(Company::read(&tmp.0.join("away").join(FILE)).is_err(), "the folder is missing");
    std::fs::create_dir_all(tmp.0.join("company")).unwrap();
    assert_eq!(Company::read(&tmp.0.join("company").join(FILE)), Ok(Company::default()), "the company chose nothing");
    std::fs::create_dir_all(tmp.0.join("folder").join(FILE)).unwrap();
    assert!(Company::read(&tmp.0.join("folder").join(FILE)).is_err());
    let digest = "a".repeat(64);
    let good = format!(r#"{{ "id": "one", "digest": "{digest}" }}"#);
    assert_eq!(company(&tmp, &format!("\u{feff}{{ \"plugins\": [{good}] }}")).unwrap().plugins.len(), 1);
    for bad in ["{", "[]", r#"{ "plugins": [GOOD, GOOD] }"#, r#"{ "plugins": [GOOD, { "id": "two" }] }"#, r#"{ "plugins": [GOOD, { "id": "two", "digest": "12" }] }"#, r#"{ "plugins": [GOOD, { "id": "../two", "version": "1" }] }"#, r#"{ "plugins": [GOOD], "keys": [{ "key": "no key" }] }"#] {
        assert!(company(&tmp, &bad.replace("GOOD", &good)).is_err(), "{bad}");
    }
}
