use super::*;

fn mark(request: &mut ehttp::Request) {
    request.headers.insert("X-Prepared", "1");
}

#[test]
fn every_request_is_prepared_as_the_page_set() {
    set_prepare(mark);
    let request = prepared(ehttp::Request::get("http://127.0.0.1:1/"));
    assert_eq!(request.headers.get("X-Prepared"), Some("1"));
}

#[test]
fn a_request_require_encryption_refuses_fails_without_being_sent() {
    let (tx, rx) = std::sync::mpsc::channel();
    fetch(ehttp::Request::get("http://192.0.2.1:8091/api/projects"), move |r| tx.send(r).unwrap());
    let error = rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap().unwrap_err();
    assert!(error.contains("http://192.0.2.1:8091") && error.contains("https://"), "{error}");
}
