use super::*;
use openecraft_i18n::with_lang;

fn titles(query: &str, kind: Option<Kind>) -> Vec<&'static str> {
    search(query, kind).iter().map(|h| pages()[h.page].title.as_str()).collect()
}

#[test]
fn the_manual_has_the_documents_of_the_website_in_their_order() {
    let site = include_str!("../../../openecraft-site/src/docs.rs");
    let list = site.split_once("pub const DOCUMENTS").and_then(|(_, rest)| rest.split_once("];")).unwrap().0;
    let files: Vec<&str> = list.split('"').filter(|s| s.starts_with("docs/")).collect();
    assert_eq!(files, DOCUMENTS.iter().map(|d| d.file).collect::<Vec<_>>());
}

#[test]
fn every_page_has_a_title_and_a_page_has_the_same_index_in_every_language() {
    let shape = || pages().iter().map(|p| (p.doc, p.first)).collect::<Vec<_>>();
    let english = with_lang(Lang::En, shape);
    assert!(english.len() > DOCUMENTS.len() * 3);
    for lang in Lang::REQUIRED {
        with_lang(lang, || {
            assert_eq!(shape(), english, "{}", lang.code());
            assert!(pages().iter().all(|p| !p.title.is_empty()), "{}", lang.code());
        });
    }
}

#[test]
fn a_heading_in_a_code_block_is_no_page_and_a_second_one_gets_a_number() {
    let pages = split(0, "# Title\nBefore\n```bash\n# no heading\n```\n## One `two`\n### Part\n## One two\n#218 is no heading\n");
    let titles: Vec<&str> = pages.iter().map(|p| p.title.as_str()).collect();
    assert_eq!(titles, ["Title", "One two", "One two"]);
    assert_eq!((pages[1].anchor.as_str(), pages[2].anchor.as_str()), ("one-two", "one-two-1"));
    assert!(pages[0].lines.contains(&"# no heading") && pages[1].lines.contains(&"### Part") && pages[2].lines.contains(&"#218 is no heading"));
}

/// The acceptance of F23.11: an outdated term finds its page, the how-to pages can be asked for alone, a page has an address.
#[test]
fn a_page_is_found_by_an_outdated_term() {
    with_lang(Lang::En, || {
        let hits = search("off-page connector", None);
        // Only the page on the Help pane has the words themselves, as its example.
        let (direct, other): (Vec<&Hit>, Vec<&Hit>) = hits.iter().partition(|h| h.term.is_none());
        assert!(direct.iter().all(|h| DOCUMENTS[pages()[h.page].doc].file == "docs/user-interface.md"));
        assert!(!other.is_empty() && other.iter().all(|h| h.term.is_some_and(|t| t.name == "Interruption point")));
        assert!(other[0].excerpt.to_lowercase().contains("interruption point"), "{}", other[0].excerpt);
        // The pages with the words themselves come first.
        let hits = search("jumper", None);
        let other = hits.iter().position(|h| h.term.is_some()).unwrap_or(hits.len());
        assert!(other > 0 && hits[other..].iter().all(|h| h.term.is_some()));
        // Every other name of every term leads somewhere.
        for term in glossary::TERMS {
            for name in std::iter::once(term.name).chain(term.others()) {
                assert!(!search(name, None).is_empty(), "{name}");
            }
        }
    });
}

#[test]
fn the_filter_leaves_the_pages_of_a_kind() {
    with_lang(Lang::En, || {
        let (all, how_to) = (search("terminal", None), search("terminal", Some(Kind::HowTo)));
        assert!(!how_to.is_empty() && how_to.len() < all.len());
        assert!(how_to.iter().all(|h| pages()[h.page].kind() == Kind::HowTo));
        assert!(titles("  ", None).is_empty() && titles("terminal qqqq", None).is_empty());
    });
}

#[test]
fn a_page_has_its_address_on_the_website() {
    let address = |title: &str| pages().iter().find(|p| p.title == title).unwrap().address();
    with_lang(Lang::En, || {
        assert_eq!(pages()[0].address(), "https://openecraft.org/docs/tutorial/");
        assert_eq!(address("1. A new project"), "https://openecraft.org/docs/tutorial/#1-a-new-project");
    });
    with_lang(Lang::De, || {
        let file = if cfg!(feature = "manual-languages") { "de.html" } else { "" };
        assert_eq!(pages()[0].address(), format!("https://openecraft.org/docs/tutorial/{file}"));
    });
    // A language the manual is not written in shows the English one.
    with_lang(Lang::It, || assert_eq!((language(), pages()[0].address().as_str()), (Lang::En, "https://openecraft.org/docs/tutorial/")));
}

#[test]
fn the_terms_of_a_page_are_listed() {
    with_lang(Lang::En, || {
        let page = pages().iter().find(|p| p.text.contains("interruption point")).unwrap();
        assert!(page.terms().iter().any(|&t| glossary::TERMS[t].name == "Interruption point"));
    });
}
