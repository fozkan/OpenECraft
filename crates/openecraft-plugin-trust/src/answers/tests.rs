use super::*;
use crate::testing::Temp;

#[test]
fn an_answer_is_kept_and_replaced_and_a_broken_file_stays() {
    let tmp = Temp::new("answers-file");
    let path = tmp.0.join("data").join("trusted-plugins.json");
    assert_eq!(read(&path), Ok(Vec::new()));
    let answer = |digest: &str, trusted| Answer { digest: digest.into(), trusted, id: "notes".into(), version: "1.0".into() };
    keep(&path, answer("a", true)).unwrap();
    keep(&path, answer("b", true)).unwrap();
    keep(&path, answer("a", false)).unwrap();
    assert_eq!(by_digest(&read(&path).unwrap()), [("a".to_string(), false), ("b".to_string(), true)].into());
    assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 1, "nothing is left beside it");
    std::fs::write(&path, "{ broken").unwrap();
    assert!(read(&path).is_err() && keep(&path, answer("c", true)).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ broken");
}
