use super::*;

/// The texts the search finds.
fn hits<'a>(query: &str, texts: &[&'a str]) -> Vec<&'a str> {
    let q = Query::parse(query);
    texts.iter().copied().filter(|t| q.matches(|term| t.to_lowercase().contains(&term.text.to_lowercase()))).collect()
}

const TEXTS: [&str; 5] = ["Contact NO", "Contact NC", "Changeover contact", "Relay coil", "Contactor and coil"];

#[test]
fn operators_find_what_they_say() {
    for (query, want) in [
        ("contact no", &["Contact NO"][..]),
        ("contact AND nc", &["Contact NC"]),
        ("contact NOT nc", &["Contact NO", "Changeover contact", "Contactor and coil"]),
        ("NOT contact", &["Relay coil"]),
        ("nc OR coil", &["Contact NC", "Relay coil", "Contactor and coil"]),
        // NOT before AND before OR.
        ("contact NOT coil NOT nc OR relay", &["Contact NO", "Changeover contact", "Relay coil"]),
        ("\"contact n\"", &["Contact NO", "Contact NC"]),
        ("\"over contact\" OR \"and coil\"", &["Changeover contact", "Contactor and coil"]),
        // Small letters are words, in quotes every operator is one.
        ("contactor and coil", &["Contactor and coil"]),
        ("\"NOT\"", &[]),
        ("\"AND\"", &["Contactor and coil"]),
    ] {
        assert_eq!(hits(query, &TEXTS), want, "{query}");
    }
}

#[test]
fn a_search_being_typed_finds_what_its_words_find() {
    for (query, same) in [("relay OR", "relay"), ("relay AND", "relay"), ("relay NOT", "relay"), ("OR relay", "relay"), ("\"relay co", "\"relay co\""), ("relay \"", "relay"), ("NOT", ""), ("  ", "")] {
        assert_eq!(hits(query, &TEXTS), hits(same, &TEXTS), "{query}");
    }
    assert!(Query::parse(" OR NOT \"\" ").is_empty());
    // An inch sign at the end of a word is a part of it.
    assert_eq!(hits("3/4\"", &["Hose 3/4\" red", "Hose 3/8\""]), ["Hose 3/4\" red"]);
}

#[test]
fn an_index_narrows_only_by_a_text_every_hit_holds() {
    for (query, want) in [("siemens 3rt", "siemens"), ("\"a b c\" xy", "a b c"), ("abb NOT contactor", "abb"), ("a OR b", ""), ("NOT a", ""), ("3rt*", ""), ("", "")] {
        assert_eq!(Query::parse(query).common(), want, "{query}");
    }
}
