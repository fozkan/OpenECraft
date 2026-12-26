use super::*;

#[test]
fn the_sign_in_of_an_address_is_not_shown() {
    assert_eq!(without_sign_in("fatal: 'https://me:p@ss@example.com/a/b@c.git/' and ssh://git@example.com:22/x"), "fatal: 'https://example.com/a/b@c.git/' and ssh://example.com:22/x");
    assert_eq!(without_sign_in("no address, me@example.com:a/b, http://example.com"), "no address, me@example.com:a/b, http://example.com");
}
