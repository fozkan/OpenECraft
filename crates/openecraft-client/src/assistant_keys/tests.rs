use super::*;

#[test]
fn every_provider_has_a_target_of_its_own() {
    assert_eq!(key_target("anthropic-1"), "OpenECraft/Assistant/Key/v1/anthropic-1");
    assert_ne!(key_target("a/b"), key_target("a"));
    assert!(!key_target("a/b").contains("a/b"), "the id cannot reach another target");
    assert_eq!(available(), cfg!(any(windows, target_os = "macos")));
}
