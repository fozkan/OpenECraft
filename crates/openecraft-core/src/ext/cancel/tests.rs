use super::*;

#[test]
fn a_run_hears_of_its_own_cancel_only() {
    assert!(!cancelled());
    assert_eq!(until(&|| true, || 1), (1, false), "nobody asked");
    let (inner, seen) = until(&|| false, || {
        let inner = until(&|| true, || (cancelled(), seen()));
        assert!(!cancelled(), "the outer run goes on");
        inner
    });
    assert_eq!((inner, seen), (((true, true), true), false));
    assert!(!cancelled() && !super::seen());
}

#[test]
fn a_panic_leaves_no_cancel_behind() {
    assert!(std::panic::catch_unwind(|| until(&|| true, || panic!("check"))).is_err());
    assert!(!cancelled());
}
