use super::*;

#[test]
fn typed_entries_are_added_changed_and_removed() {
    let (mut list, mut state) = (Manufacturers::default(), State { code: "SIE".into(), name: "Acme".into(), ..Default::default() });
    state.enter(&mut list);
    assert_eq!(state.refused.as_ref().map(reason), Some(tr_fmt!("This short name is already that of {}.", "Siemens")));
    assert!(list.is_built_in() && state.name == "Acme", "what was typed stays");
    state.code = "ACME".into();
    state.enter(&mut list);
    assert!(state.refused.is_none() && state.code.is_empty() && list.name("ACME") == Some("Acme"));
    state.begin("ACME", "Acme");
    (state.code, state.name) = ("ACM".into(), "Acme Ltd".into());
    state.enter(&mut list);
    assert_eq!((list.name("ACME"), list.name("ACM"), state.old.is_none()), (None, Some("Acme Ltd"), true));
    state.begin("ACM", "Acme Ltd");
    state.remove(&mut list, "ACM");
    assert!(list.is_built_in() && state.old.is_none() && state.code.is_empty());
}
