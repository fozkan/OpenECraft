//! The manual of the Help pane (roadmap F23.11): the documents of `docs/` that the website shows, one page per chapter, with
//! their full-text search and their addresses on the website. No UI code.
//!
//! The desktop program carries them in the four languages they are written in (feature `manual-languages`), the web editor
//! in English only: each language adds 0.4 MB to its download.

use crate::glossary::{self, Term};
use openecraft_i18n::{tr, Lang};
use std::collections::HashMap;
use std::sync::OnceLock;

/// The website with the documentation.
pub const SITE: &str = "https://openecraft.org/";

/// What a document is for: the filter of the search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    HowTo,
    Functions,
    Reference,
    Servers,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::HowTo, Kind::Functions, Kind::Reference, Kind::Servers];

    pub fn title(self) -> &'static str {
        match self {
            Kind::HowTo => tr("How-to guides"),
            Kind::Functions => tr("Functions of the program"),
            Kind::Reference => tr("Commands and plugins"),
            Kind::Servers => tr("Servers and administration"),
        }
    }
}

pub struct Document {
    /// Its file in the repository.
    pub file: &'static str,
    pub kind: Kind,
    en: &'static str,
    /// German, French, Spanish.
    #[cfg(feature = "manual-languages")]
    further: [&'static str; 3],
}

macro_rules! documents {
    ($($kind:ident $file:literal),* $(,)?) => {
        &[$(Document {
            file: concat!("docs/", $file),
            kind: Kind::$kind,
            en: include_str!(concat!("../../../docs/", $file)),
            #[cfg(feature = "manual-languages")]
            further: [include_str!(concat!("../../../docs/de/", $file)), include_str!(concat!("../../../docs/fr/", $file)), include_str!(concat!("../../../docs/es/", $file))],
        }),*]
    };
}

/// The documents of the website (`DOCUMENTS` of `openecraft-site`), in its order; the tutorial is the first.
pub static DOCUMENTS: &[Document] = documents![
    HowTo "tutorial.md",
    HowTo "installation.md",
    Functions "user-interface.md",
    Functions "features/schematic.md",
    Functions "features/symbols.md",
    Functions "features/connections.md",
    Functions "features/terminals-plugs-plc.md",
    Functions "features/macros.md",
    Functions "features/parts.md",
    Functions "features/reports-and-checks.md",
    Functions "features/calculations.md",
    Functions "features/simulation.md",
    Functions "features/lighting.md",
    Functions "features/panel-layout.md",
    Functions "features/workshop.md",
    Functions "features/fluid-and-process.md",
    Functions "features/harnesses.md",
    Functions "features/data-exchange.md",
    Functions "features/revisions-and-review.md",
    Reference "command-line.md",
    Reference "plugins.md",
    Servers "parts-server.md",
    Servers "project-server.md",
    Servers "access-control.md",
    Servers "privacy.md",
];

/// The languages the manual is there in, English first.
const LANGS: &[Lang] = if cfg!(feature = "manual-languages") { &[Lang::En, Lang::De, Lang::Fr, Lang::Es] } else { &[Lang::En] };

/// The language the manual is shown in: the one of the program, else English.
pub fn language() -> Lang {
    let lang = openecraft_i18n::lang();
    if LANGS.contains(&lang) { lang } else { Lang::En }
}

impl Document {
    fn text(&self, lang: Lang) -> &'static str {
        #[cfg(feature = "manual-languages")]
        match lang {
            Lang::De => return self.further[0],
            Lang::Fr => return self.further[1],
            Lang::Es => return self.further[2],
            _ => {}
        }
        let _ = lang;
        self.en
    }

    /// Its folder below `docs/` on the website.
    fn folder(&self) -> &'static str {
        self.file.rsplit('/').next().unwrap_or(self.file).trim_end_matches(".md")
    }
}

/// A chapter of a document; the first page of each holds what stands before its first chapter.
pub struct Page {
    /// Index in [`DOCUMENTS`].
    pub doc: usize,
    /// The first page of its document, which has the name of the document.
    pub first: bool,
    pub title: String,
    pub lines: Vec<&'static str>,
    anchor: String,
    /// The title and the headings in lower case, then the whole text without the addresses of its links.
    headings: String,
    text: String,
}

/// The pages of the manual in [`language`]; a page has the same index in every language.
pub fn pages() -> &'static [Page] {
    static PAGES: [OnceLock<Vec<Page>>; 4] = [const { OnceLock::new() }; 4];
    let lang = language();
    let at = LANGS.iter().position(|l| *l == lang).unwrap_or(0);
    PAGES[at].get_or_init(|| DOCUMENTS.iter().enumerate().flat_map(|(i, d)| split(i, d.text(lang))).collect())
}

/// The anchor of a heading on the website, the one of GitHub: lower case, spaces as dashes, no punctuation.
fn anchor(heading: &str) -> String {
    heading.trim().to_lowercase().chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')).map(|c| if c == ' ' { '-' } else { c }).collect()
}

fn split(doc: usize, text: &'static str) -> Vec<Page> {
    let page = |title: String, anchor: String, first: bool| Page { doc, first, headings: title.to_lowercase(), title, lines: Vec::new(), anchor, text: String::new() };
    let mut out = vec![page(String::new(), String::new(), true)];
    let mut anchors: HashMap<String, usize> = HashMap::new();
    let mut code = false;
    for line in text.lines() {
        code ^= line.trim_start().starts_with("```");
        let heading = (!code).then(|| line.trim_start_matches('#')).filter(|rest| rest.len() < line.len() && rest.starts_with(' '));
        let Some(heading) = heading else {
            out.last_mut().expect("the first page").lines.push(line);
            continue;
        };
        let (level, heading) = (line.len() - heading.len(), crate::app::help_pane::link_texts(heading.trim()).replace(['`', '*'], ""));
        let id = anchor(&heading);
        // A second heading of the same text gets a number.
        let count = anchors.entry(id.clone()).and_modify(|n| *n += 1).or_insert(0);
        let id = if *count == 0 { id } else { format!("{id}-{count}") };
        match level {
            1 if out.len() == 1 && out[0].title.is_empty() => {
                out[0].headings = heading.to_lowercase();
                out[0].title = heading;
            }
            1 | 2 => out.push(page(heading, id, false)),
            _ => {
                let last = out.last_mut().expect("the first page");
                last.headings.push('\n');
                last.headings.push_str(&heading.to_lowercase());
                last.lines.push(line);
            }
        }
    }
    for p in &mut out {
        p.text = p.lines.iter().map(|l| crate::app::help_pane::link_texts(l).to_lowercase()).collect::<Vec<_>>().join("\n");
    }
    out
}

impl Page {
    pub fn kind(&self) -> Kind {
        DOCUMENTS[self.doc].kind
    }

    /// The name of its document.
    pub fn document_title(&self) -> &'static str {
        pages().iter().find(|p| p.doc == self.doc).map_or("", |p| &p.title)
    }

    /// Its address on the website, in the language it is shown in.
    pub fn address(&self) -> String {
        let lang = language();
        let file = if lang == Lang::En { String::new() } else { openecraft_i18n::page::file_name(lang) };
        let anchor = if self.first { String::new() } else { format!("#{}", self.anchor) };
        format!("{SITE}docs/{}/{file}{anchor}", DOCUMENTS[self.doc].folder())
    }

    /// The terms of the glossary the page uses.
    pub fn terms(&self) -> Vec<usize> {
        (0..glossary::TERMS.len()).filter(|&i| glossary::TERMS[i].used_in(&self.text) || glossary::TERMS[i].used_in(&self.headings)).collect()
    }

    /// How well the page answers `words`, all in lower case; `None` when it lacks one of them.
    fn score(&self, phrase: &str, words: &[&str]) -> Option<usize> {
        let title = self.headings.lines().next().unwrap_or_default();
        let mut score = 0;
        for w in words {
            let found = self.text.matches(w).take(10).count();
            let headings = self.headings.matches(w).count().min(3);
            if found + headings == 0 {
                return None;
            }
            score += found + 10 * headings + if title.contains(w) { 30 } else { 0 };
        }
        if words.len() > 1 {
            score += if title.contains(phrase) { 60 } else if self.headings.contains(phrase) { 40 } else if self.text.contains(phrase) { 20 } else { 0 };
        }
        Some(score)
    }

    /// The line of the page with `phrase`, else with one of `words`, around the place.
    fn excerpt(&self, phrase: &str, words: &[&str]) -> String {
        const BEFORE: usize = 40;
        const LENGTH: usize = 140;
        let lines: Vec<&str> = self.text.lines().collect();
        let Some((n, needle)) = std::iter::once(&phrase).chain(words).find_map(|w| Some((lines.iter().position(|l| l.contains(w))?, *w))) else { return String::new() };
        let shown: Vec<char> = crate::app::help_pane::link_texts(self.lines[n]).replace(['`', '*', '|', '#'], "").trim().chars().collect();
        let lower: String = shown.iter().collect::<String>().to_lowercase();
        let at = lower.find(needle).map_or(0, |b| lower[..b].chars().count()).min(shown.len());
        let start = if at > BEFORE { shown[..at - BEFORE].iter().rposition(|c| *c == ' ').map_or(0, |s| s + 1) } else { 0 };
        let end = (start + LENGTH).min(shown.len());
        let cut: String = shown[start..end].iter().collect();
        format!("{}{}{}", if start > 0 { "… " } else { "" }, cut.trim(), if end < shown.len() { " …" } else { "" })
    }
}

/// A page the search found.
pub struct Hit {
    /// Index in [`pages`].
    pub page: usize,
    pub excerpt: String,
    /// The term whose other name was asked for; `None`: the page has the words themselves.
    pub term: Option<&'static Term>,
    score: usize,
}

/// The pages of `kind` with all words of `query`, or with those of another name of a term in it, the best first: a page
/// with the words themselves before those found by another name.
pub fn search(query: &str, kind: Option<Kind>) -> Vec<Hit> {
    let query = query.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    let asked: Vec<(String, Option<&'static Term>)> = std::iter::once((query.clone(), None)).chain(glossary::variants(&query).into_iter().map(|(v, t)| (v, Some(t)))).collect();
    let mut out: Vec<Hit> = Vec::new();
    for (i, page) in pages().iter().enumerate().filter(|(_, p)| kind.is_none_or(|k| p.kind() == k)) {
        let hit = |(phrase, term): &(String, Option<&'static Term>)| {
            let words: Vec<&str> = phrase.split(' ').filter(|w| !w.is_empty()).collect();
            // The words of another name say little apart from each other.
            let whole = term.is_none() || page.headings.contains(phrase.as_str()) || page.text.contains(phrase.as_str());
            let score = page.score(phrase, &words).filter(|_| whole)?;
            Some(Hit { page: i, excerpt: page.excerpt(phrase, &words), term: *term, score })
        };
        let direct = hit(&asked[0]);
        out.extend(direct.or_else(|| asked[1..].iter().filter_map(hit).max_by_key(|h| h.score)));
    }
    out.sort_by_key(|h| (h.term.is_some(), std::cmp::Reverse(h.score)));
    out
}

#[cfg(test)]
mod tests;
