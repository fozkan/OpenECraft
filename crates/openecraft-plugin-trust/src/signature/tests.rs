use super::*;
use crate::testing::{test_key, Temp};

fn signer_of(tmp: &Temp) -> Result<Option<PublicKey>, String> {
    signer(&tmp.0, &Files::read(&tmp.0).unwrap())
}

#[test]
fn a_signature_names_its_key_until_a_file_changes() {
    let tmp = Temp::new("signed");
    assert_eq!(signer_of(&tmp), Ok(None));
    sign(&tmp.0, &test_key(1)).unwrap();
    assert_eq!(signer_of(&tmp), Ok(Some(test_key(1).public())));
    tmp.write("lib/main.txt", "two");
    assert!(signer_of(&tmp).is_err(), "changed");
    tmp.write("lib/main.txt", "one");
    tmp.write("lib/new.txt", "");
    assert!(signer_of(&tmp).is_err(), "added");
    std::fs::remove_file(tmp.0.join("lib/new.txt")).unwrap();
    assert!(signer_of(&tmp).is_ok());
    std::fs::remove_file(tmp.0.join("lib/main.txt")).unwrap();
    assert!(signer_of(&tmp).is_err(), "removed");
}

#[test]
fn a_broken_or_borrowed_signature_is_never_taken_for_a_missing_one() {
    let tmp = Temp::new("broken");
    sign(&tmp.0, &test_key(1)).unwrap();
    let text = std::fs::read_to_string(tmp.0.join(SIGNATURE)).unwrap();
    // The signature of one key under the name of another.
    tmp.write(SIGNATURE, &text.replace(&test_key(1).public().text(), &test_key(2).public().text()));
    assert!(signer_of(&tmp).is_err());
    // The key of order one, for which some checks take any signature.
    let mut weak = [0; 32];
    weak[0] = 1;
    tmp.write(SIGNATURE, &text.replace(&test_key(1).public().text(), &BASE64_STANDARD.encode(weak)));
    assert!(signer_of(&tmp).is_err());
    for broken in ["", "{}", "not json", r#"{ "key": "AAAA", "signature": "AAAA" }"#] {
        tmp.write(SIGNATURE, broken);
        assert!(signer_of(&tmp).is_err(), "{broken}");
    }
    std::fs::remove_file(tmp.0.join(SIGNATURE)).unwrap();
    std::fs::create_dir(tmp.0.join(SIGNATURE)).unwrap();
    assert!(signer_of(&tmp).is_err(), "a folder in its place");
}

#[test]
fn keys_are_read_as_they_are_written() {
    let key = test_key(7);
    assert_eq!(SecretKey::parse(&key.text()).unwrap().public(), key.public());
    assert_eq!(PublicKey::parse(&key.public().text()), Ok(key.public()));
    assert!(SecretKey::parse(&key.public().text()).is_err(), "a public key signs nothing");
    let refused = PublicKey::parse(&key.text()).unwrap_err();
    assert!(PublicKey::parse("").is_err() && !refused.is_empty());
}

#[test]
fn a_command_line_that_leaves_the_plugin_is_not_signed() {
    let tmp = Temp::new("leaves");
    let run = |run: &str| {
        tmp.write("plugin.json", &format!(r#"{{ "id": "notes", "name": "Notes", "run": {run} }}"#));
        sign(&tmp.0, &test_key(1))
    };
    for bad in [r#"["python3", "../main.py"]"#, r#"["python3", "lib/../../main.py"]"#, r#"["python3", "--from=..\\lib"]"#, r#"["sh", "-c", "cat ../x"]"#, r#"["../tool"]"#] {
        assert!(run(bad).is_err(), "{bad}");
    }
    assert!(!is_signed(&tmp.0));
    for good in [r#"["python3", "lib/main.py", "..."]"#, r#"["lib/main.txt"]"#] {
        assert!(run(good).is_ok(), "{good}");
    }
}

/// The whole way of a plugin: signed in a working copy with the line endings of Windows, installed from its repository.
#[test]
fn a_plugin_signed_in_its_repository_fits_once_it_is_installed() {
    let git = |dir: &Path, args: &[&str]| {
        let settings = ["user.name=Test", "user.email=test@example.com", "commit.gpgsign=false", "core.hooksPath=no-hooks", "core.autocrlf=input"];
        std::process::Command::new("git").arg("-C").arg(dir).args(settings.iter().flat_map(|s| ["-c", s])).args(args).output().map(|o| assert!(o.status.success(), "{o:?}"))
    };
    let tmp = Temp::new("repository");
    if let Err(e) = git(&tmp.0, &["init", "-q"]) {
        assert!(std::env::var_os("CI").is_none(), "git is needed: {e}");
        return;
    }
    let commit = || {
        git(&tmp.0, &["add", "-A"]).unwrap();
        git(&tmp.0, &["commit", "-q", "-m", "change"]).unwrap();
    };
    tmp.write("lib/main.txt", "one\r\ntwo\r\n");
    tmp.write(".gitignore", "*.cache\n");
    tmp.write("x.cache", "");
    commit();
    let digest = sign(&tmp.0, &test_key(1)).unwrap();
    commit();
    let folder = tmp.0.with_extension("installed");
    let installer = openecraft_api::install::Installer::new(folder.clone(), Vec::new(), &|_| Err(String::new()));
    let installed = installer.install(&tmp.0.display().to_string(), "", None);
    let dir = installer.plugin_dir("notes");
    let files = Files::read(&dir);
    let key = files.as_ref().map(|f| signer(&dir, f));
    let _ = std::fs::remove_dir_all(&folder);
    assert!(installed.is_ok(), "{installed:?}");
    assert_eq!(files.as_ref().unwrap().digest(), digest);
    assert_eq!(key.unwrap(), Ok(Some(test_key(1).public())));
}
