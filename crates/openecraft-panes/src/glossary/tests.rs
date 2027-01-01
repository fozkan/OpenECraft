use super::*;

#[test]
fn the_terms_are_sorted_and_no_name_stands_for_two_of_them() {
    assert!(TERMS.windows(2).all(|t| t[0].name < t[1].name));
    for lang in openecraft_i18n::Lang::REQUIRED {
        openecraft_i18n::with_lang(lang, || {
            let mut names: Vec<(String, &str)> = TERMS.iter().flat_map(|t| t.names().into_iter().map(move |n| (n, t.name))).collect();
            names.sort();
            for pair in names.windows(2) {
                assert!(pair[0].0 != pair[1].0, "{}: {} is {} and {}", lang.code(), pair[0].0, pair[0].1, pair[1].1);
            }
            assert!(TERMS.iter().all(|t| t.others().count() >= 2), "{}", lang.code());
        });
    }
}

#[test]
fn another_name_is_replaced_by_the_term() {
    let to = |query: &str| variants(query).into_iter().map(|(v, t)| (v, t.name)).collect::<Vec<_>>();
    assert!(to("off-page connector").contains(&("interruption point".to_string(), "Interruption point")));
    assert!(to("number of a din rail").contains(&("number of a mounting rail".to_string(), "Mounting rail")));
    // The ending of a plural goes with the word, a word that only begins like the name is another one.
    assert!(to("din rails").contains(&("mounting rail".to_string(), "Mounting rail")));
    assert!(to("network").is_empty() && to("breakers").iter().any(|(v, _)| v == "circuit breaker"));
    // A name within a longer one is not meant.
    assert!(to("path function text").iter().all(|(_, t)| *t == "Path function text"));
    assert!(to("nothing of the kind").is_empty());
}

#[test]
fn a_term_is_found_in_a_text_as_a_word() {
    let jumper = TERMS.iter().find(|t| t.name == "Jumper").unwrap();
    assert!(jumper.used_in("place the jumpers of a strip"));
    assert!(!jumper.used_in("the jumperless board"));
}
