use super::*;

#[test]
fn plain_http_goes_only_to_this_computer() {
    for local in ["http://localhost:8091/", "http://LOCALHOST/x", "http://127.0.0.1:8090", "http://127.5.0.1/", "http://[::1]:8091/api"] {
        assert!(!unencrypted(local), "{local}");
    }
    for other in ["http://jm2server.lan:8091/", "http://192.168.1.5:8090", "http://[fe80::1]/", "http://example.com/parts", "HTTP://[fe80::1%25eth0]:8091/", "http://a b/"] {
        assert!(unencrypted(other), "{other}");
    }
    for encrypted in ["https://example.com/", "https://192.168.1.5:8090", "not a url", ""] {
        assert!(!unencrypted(encrypted), "{encrypted}");
    }
}

#[test]
fn require_encryption_refuses_http_to_other_computers_until_switched_off() {
    assert!(required(), "on by default");
    let message = refused("http://jm2server.lan:8091/api/projects").unwrap();
    assert!(message.contains("http://jm2server.lan:8091"), "{message}");
    assert_eq!(refused("http://127.0.0.1:8091/api/projects"), None);
    assert!(message.contains("OPENECRAFT_REQUIRE_ENCRYPTION=false"), "{message}");
    assert_eq!(refused("https://jm2server.lan:8091/api/projects"), None);
    assert_eq!(refusal(false, "http://jm2server.lan:8091/api/projects"), None, "switched off");
}

#[test]
fn an_answer_a_redirect_fetched_unencrypted_is_refused() {
    let answer = |url: &str| ehttp::Response { url: url.into(), ok: true, status: 200, status_text: "OK".into(), headers: ehttp::Headers::default(), bytes: Vec::new() };
    assert!(checked(Ok(answer("http://jm2server.lan:8091/api/projects"))).is_err());
    assert!(checked(Ok(answer("https://jm2server.lan:8091/api/projects"))).is_ok());
    assert!(checked(Ok(answer("http://127.0.0.1:8091/api/projects"))).is_ok());
    assert!(checked(Err("no connection".into())).is_err_and(|e| e == "no connection"));
}
