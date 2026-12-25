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
