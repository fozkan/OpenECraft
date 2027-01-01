use super::*;

fn anna() -> Profile {
    Profile { full_name: "Anna Berg".into(), phone: "+49 30 1234".into(), ..Default::default() }
}

#[test]
fn a_name_comes_with_the_values_of_the_profile_there_are() {
    let people = [Present { user: "anna".into(), profile: anna() }, Present { user: "ben".into(), ..Default::default() }];
    assert_eq!(named(&people, "Anna"), "Anna (Anna Berg, +49 30 1234)");
    assert_eq!(named(&people, "ben"), "ben");
    assert_eq!(named(&people, "carl"), "carl");
}

#[test]
fn values_are_trimmed_and_stay_on_one_line() {
    let p = Profile { code: "  AB ".into(), ..Default::default() }.checked().unwrap();
    assert_eq!(p.code, "AB");
    assert!(Profile { email: "a\nb".into(), ..Default::default() }.checked().is_err());
    assert!(Profile { phone: "1".repeat(201), ..Default::default() }.checked().is_err());
}

#[test]
fn an_empty_profile_is_not_written() {
    assert!(Profile::default().is_empty() && !anna().is_empty());
    assert_eq!(serde_json::to_string(&Present { user: "ben".into(), ..Default::default() }).unwrap(), r#"{"user":"ben"}"#);
}
