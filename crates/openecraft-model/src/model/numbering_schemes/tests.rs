use super::*;

fn segment(key: &str) -> Segment {
    Segment { key: key.into(), ..Segment::default() }
}

#[test]
fn a_scheme_is_read_back_as_it_is_written() {
    let text = r#"{"kind":"symbol","segments":[{"key":"trade"},{"key":"plant","name":"Plant","step":5}]}"#;
    let scheme: ItemScheme = serde_json::from_str(text).unwrap();
    assert_eq!(scheme.segments[0], segment("trade"));
    assert_eq!((scheme.segments[1].name.as_str(), scheme.segments[1].step), ("Plant", 5));
    assert_eq!(serde_json::to_string(&scheme).unwrap(), text);
}

#[test]
fn a_scheme_needs_segments_with_keys_of_their_own_and_a_step() {
    let of = |segments: Vec<Segment>| ItemScheme { kind: "symbol".into(), segments };
    assert!(of(vec![segment("a"), segment("b")]).is_valid());
    assert!(!of(vec![]).is_valid());
    assert!(!of(vec![segment("a"), segment("a")]).is_valid());
    assert!(!of(vec![segment("a"), segment(" a ")]).is_valid(), "blanks around a key are no part of it");
    assert!(!of(vec![segment(" ")]).is_valid());
    assert!(!of(vec![Segment { step: 0, ..segment("a") }]).is_valid());
}

#[test]
fn the_points_are_read_from_their_segment() {
    let scheme = ItemScheme { kind: "symbol".into(), segments: vec![segment(POINTS), segment("symbol")] };
    let points = |text: &str| scheme.points(&ItemNumber::parse(text).unwrap());
    assert_eq!((points("4.1"), points("n.1")), (Some(4), None));
    assert!(scheme.fits(&ItemNumber::parse("4.1").unwrap()) && !scheme.fits(&ItemNumber::parse("4").unwrap()));
    assert_eq!(ItemScheme { segments: vec![segment("symbol")], ..scheme.clone() }.points(&ItemNumber::parse("4").unwrap()), None);
}
