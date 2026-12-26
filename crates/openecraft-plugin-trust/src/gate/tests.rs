use super::*;
use crate::signature::sign;
use crate::testing::{test_key, Temp};
use openecraft_api::trust::candidate;

#[derive(Debug, PartialEq)]
enum Is {
    Loaded,
    Asked { unknown_key: bool, declined: bool },
    Refused,
}

fn result(trust: &Trust, tmp: &Temp) -> Is {
    match trust.verdict(&candidate(&tmp.0).unwrap()) {
        Verdict::Load(unchanged) => {
            assert_eq!(unchanged(), Ok(()));
            Is::Loaded
        }
        Verdict::Ask(q) => {
            assert_eq!(q.digest, Files::read(&tmp.0).unwrap().digest());
            Is::Asked { unknown_key: q.unknown_key.is_some(), declined: q.declined }
        }
        Verdict::Refuse(e) => {
            assert!(!e.is_empty());
            Is::Refused
        }
    }
}

const ASKED: Is = Is::Asked { unknown_key: false, declined: false };

fn set(version: &str, digest: Option<String>) -> Vec<Entry> {
    vec![Entry { id: "other".into(), ..Default::default() }, Entry { id: "notes".into(), version: version.into(), digest }]
}

/// The plugin as version `version`, signed by `key`; its digest.
fn signed_as(tmp: &Temp, version: &str, key: u8) -> String {
    tmp.write("plugin.json", &format!(r#"{{ "id": "notes", "name": "Notes", "version": "{version}", "run": ["openecraft-no-such-program"] }}"#));
    sign(&tmp.0, &test_key(key)).unwrap()
}

#[test]
fn a_plugin_outside_the_set_loads_with_a_company_key_and_asks_otherwise() {
    let tmp = Temp::new("outside");
    let trust = Trust { keys: vec![test_key(1).public()], ..Default::default() };
    assert_eq!(result(&trust, &tmp), ASKED);
    signed_as(&tmp, "1.0", 2);
    assert_eq!(result(&trust, &tmp), Is::Asked { unknown_key: true, declined: false });
    signed_as(&tmp, "1.0", 1);
    assert_eq!(result(&trust, &tmp), Is::Loaded);
    tmp.write("lib/main.txt", "two");
    assert_eq!(result(&trust, &tmp), Is::Refused);
}

#[test]
fn an_answer_counts_for_the_files_it_was_given_for() {
    let tmp = Temp::new("answers");
    let digest = Files::read(&tmp.0).unwrap().digest().to_string();
    let mut trust = Trust { answers: [(digest.clone(), true)].into(), ..Default::default() };
    assert_eq!(result(&trust, &tmp), Is::Loaded);
    tmp.write("lib/main.txt", "two");
    assert_eq!(result(&trust, &tmp), ASKED, "an update inherits nothing");
    tmp.write("lib/main.txt", "one");
    trust.answers.insert(digest, false);
    assert_eq!(result(&trust, &tmp), Is::Asked { unknown_key: false, declined: true });
    // A yes does not cover a signature that does not match.
    signed_as(&tmp, "1.0", 1);
    tmp.write("lib/main.txt", "two");
    trust.answers.insert(Files::read(&tmp.0).unwrap().digest().to_string(), true);
    assert_eq!(result(&trust, &tmp), Is::Refused);
}

#[test]
fn an_entry_of_the_set_with_a_digest_takes_that_one_alone() {
    let tmp = Temp::new("set-digest");
    let old = signed_as(&tmp, "1.0", 1);
    let trust = |digest: &str| Trust { set: set("1.1", Some(digest.into())), keys: vec![test_key(1).public()], answers: [(old.clone(), true)].into(), ..Default::default() };
    assert_eq!(result(&trust(&old.to_uppercase()), &tmp), Is::Loaded);
    let new = signed_as(&tmp, "1.1", 1);
    assert_eq!(result(&trust(&new), &tmp), Is::Loaded);
    std::fs::remove_file(tmp.0.join(crate::signature::SIGNATURE)).unwrap();
    assert_eq!(result(&trust(&new), &tmp), Is::Loaded, "signed or not");
    // Back to the old version: the company signed it once and the user trusted it, but it is not the one chosen.
    assert_eq!(signed_as(&tmp, "1.0", 1), old);
    assert_eq!(result(&trust(&new), &tmp), Is::Refused);
}

#[test]
fn an_entry_of_the_set_without_a_digest_needs_a_company_signature_and_its_version() {
    let tmp = Temp::new("set-version");
    let trust = Trust { set: set("1.1", None), keys: vec![test_key(1).public()], ..Default::default() };
    assert_eq!(result(&trust, &tmp), Is::Refused, "not signed");
    signed_as(&tmp, "1.1", 2);
    assert_eq!(result(&trust, &tmp), Is::Refused, "signed by someone else");
    signed_as(&tmp, "1.0", 1);
    assert_eq!(result(&trust, &tmp), Is::Refused, "an older version of the company");
    signed_as(&tmp, "1.1", 1);
    assert_eq!(result(&trust, &tmp), Is::Loaded);
}

#[test]
fn without_questions_only_a_wrong_signature_or_the_set_refuses() {
    let tmp = Temp::new("open");
    let mut trust = Trust::signatures_only();
    let unsigned = trust.verdict(&candidate(&tmp.0).unwrap());
    tmp.write("lib/main.txt", "two");
    assert!(matches!(unsigned, Verdict::Load(unchanged) if unchanged().is_ok()), "a plugin being written may change");
    signed_as(&tmp, "1.0", 2);
    let Verdict::Load(unchanged) = trust.verdict(&candidate(&tmp.0).unwrap()) else { panic!("signed by any key") };
    tmp.write("lib/main.txt", "three");
    assert!(unchanged().is_err(), "a signed one may not");
    assert_eq!(result(&trust, &tmp), Is::Refused);
    std::fs::remove_file(tmp.0.join(crate::signature::SIGNATURE)).unwrap();
    trust.set = set("1.0", None);
    assert_eq!(result(&trust, &tmp), Is::Refused);
}

#[test]
fn a_signed_wasm_plugin_loads_and_a_changed_module_does_not() {
    let tmp = Temp::new("wasm");
    let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins/wasm_sample");
    for file in ["plugin.json", "wasm_sample.wasm"] {
        std::fs::copy(sample.join(file), tmp.0.join(file)).unwrap();
    }
    sign(&tmp.0, &test_key(1)).unwrap();
    let load = |trust: &Trust| {
        let mut plugins = openecraft_api::Plugins::default();
        plugins.load_dir(&tmp.0, trust);
        plugins
    };
    let trust = Trust { keys: vec![test_key(1).public()], ..Default::default() };
    let plugins = load(&trust);
    assert!(plugins.list().len() == 1 && plugins.errors.is_empty(), "{:?}", plugins.errors);

    // An empty section of its own: still a valid module, but not the signed one.
    let mut module = std::fs::read(tmp.0.join("wasm_sample.wasm")).unwrap();
    module.extend([0, 2, 1, b'x']);
    std::fs::write(tmp.0.join("wasm_sample.wasm"), module).unwrap();
    for trust in [trust, Trust::signatures_only()] {
        let plugins = load(&trust);
        assert!(plugins.list().is_empty() && plugins.errors.len() == 1, "{:?}", plugins.errors);
    }
}

/// The files of the plugin in the folder `dir` as an archive holds them, in no order.
fn zipped(dir: &std::path::Path) -> ArchiveFiles {
    let names = ["plugin.sig.json", "plugin.json", "lib/main.txt"];
    let files = names.iter().filter_map(|n| Some((n.to_string(), std::fs::read(dir.join(n)).ok()?))).collect();
    ArchiveFiles { name: "notes.zip".into(), files }
}

#[test]
fn an_archive_is_refused_only_when_its_signature_does_not_match_its_files() {
    let tmp = Temp::new("archive");
    let trust = Trust { keys: vec![test_key(1).public()], ..Default::default() };
    assert_eq!(trust.archive(&zipped(&tmp.0)).map(|j| j.signature), Ok(Signature::None));
    // Signed in the folder, it fits in the archive: one digest for both.
    crate::signature::sign(&tmp.0, &test_key(1)).unwrap();
    assert_eq!(trust.archive(&zipped(&tmp.0)).map(|j| j.signature), Ok(Signature::Trusted(test_key(1).public().text())));
    assert_eq!(Trust::default().archive(&zipped(&tmp.0)).map(|j| j.signature), Ok(Signature::Unknown(test_key(1).public().text())));

    let refused = |change: &dyn Fn(&mut ArchiveFiles)| {
        let mut archive = zipped(&tmp.0);
        change(&mut archive);
        trust.archive(&archive).is_err()
    };
    assert!(!refused(&|_| {}));
    assert!(refused(&|a| a.files[2].1 = b"two".to_vec()), "changed");
    assert!(refused(&|a| a.files.push(("new.txt".into(), Vec::new()))), "added");
    assert!(refused(&|a| drop(a.files.pop())), "removed");
    assert!(refused(&|a| a.files.push(a.files[2].clone())), "a name twice: another reader may take the other file");
    assert!(refused(&|a| a.files[0].1 = b"{}".to_vec()), "a broken signature is no missing one");
}

/// One rule for folders and archives: what the company chose comes before the signature and the user.
#[test]
fn an_archive_of_a_plugin_the_company_named_has_to_be_the_one_it_chose() {
    let tmp = Temp::new("archive-company");
    let digest = Files::read(&tmp.0).unwrap().digest().to_string();
    let judge = |set: Vec<Entry>, answer: Option<bool>| {
        let digest = Files::read(&tmp.0).unwrap().digest().to_string();
        let answers = answer.map(|a| (digest, a)).into_iter().collect();
        let trust = Trust { set, keys: vec![test_key(1).public()], answers, ..Default::default() };
        let archive = trust.archive(&zipped(&tmp.0));
        let as_in_a_folder = match result(&trust, &tmp) {
            Is::Loaded => Ok(true),
            Is::Asked { .. } => Ok(false),
            Is::Refused => Err(()),
        };
        assert_eq!(archive.as_ref().map(|j| j.loads).map_err(|_| ()), as_in_a_folder);
        archive.map(|j| j.loads).map_err(|e| assert!(e.contains("notes"), "{e}"))
    };
    let judged = |set: Vec<Entry>| judge(set, Some(true));
    assert_eq!(judged(set("", Some(digest))), Ok(true), "by its digest, unsigned");
    assert_eq!(judged(set("", Some("0".repeat(64)))), Err(()), "other files, although the user said yes");
    assert_eq!(judged(set("1.0", None)), Err(()), "not signed, although the user said yes");
    signed_as(&tmp, "1.0", 2);
    assert_eq!(judged(set("1.0", None)), Err(()), "signed by somebody else");
    signed_as(&tmp, "1.0", 1);
    assert_eq!(judged(set("1.0", None)), Ok(true));
    assert_eq!(judged(set("1.1", None)), Err(()), "another version, signed by the company, although the user said yes");
    // Not named: the key of the company is enough, any other one asks until the user says yes.
    let other = || vec![Entry { id: "other".into(), ..Default::default() }];
    assert_eq!(judge(other(), None), Ok(true));
    signed_as(&tmp, "1.0", 2);
    assert_eq!((judge(other(), None), judge(other(), Some(false)), judge(other(), Some(true))), (Ok(false), Ok(false), Ok(true)));
}
