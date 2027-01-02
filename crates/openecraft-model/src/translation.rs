//! Project texts in several languages (in the spirit of EPLAN's multi-language
//! texts): the texts of the project (function texts, page descriptions, free texts,
//! device and cable descriptions …) are written in the source language; a
//! translation dictionary of the project maps each line to the target languages, an
//! entry with [`placeholders`] every line that differs from it only in its numbers.
//! Documentation is put out per language: [`with_language`] translates the project
//! texts and generates the reports, title blocks and check messages in that
//! language, too, if the UI knows it. A project with display languages shows its texts on
//! the pages in several languages at once ([`Languages::compose`]).

use openecraft_i18n::{tr, Lang};
use crate::model::prop_value::PropValue;
use crate::model::PropLanguages;
use crate::model::Project;
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::RwLock;
pub use crate::model::translation::{Kept, Languages};

pub mod extent;
pub mod placeholders;
pub mod run;

pub use run::Scope;

impl Default for Languages {
    fn default() -> Self {
        Languages { source: "en".into(), targets: Vec::new(), dictionary: BTreeMap::new(), machine: BTreeMap::new(), keep: BTreeMap::new(), skip_texts: BTreeMap::new(), skip_pages: BTreeMap::new(), display: Vec::new(), separator: String::new(), origin: BTreeMap::new(), part_texts: Vec::new() }
    }
}

impl Languages {
    pub fn is_default(&self) -> bool {
        *self == Languages::default()
    }

    /// Source and target languages.
    pub fn all(&self) -> Vec<String> {
        std::iter::once(self.source.clone()).chain(self.targets.iter().cloned()).collect()
    }

    /// Whether the translation of `line` into `lang` was made by a machine and not set by a person since.
    pub fn is_machine(&self, line: &str, lang: &str) -> bool {
        self.machine.get(line.trim()).is_some_and(|l| l.contains(lang))
    }

    /// [`set`] on the languages alone.
    pub fn set(&mut self, line: &str, lang: &str, translation: &str) {
        unmark(&mut self.machine, line, lang);
        let entry = self.dictionary.entry(line.trim().to_string()).or_default();
        if translation.trim().is_empty() {
            entry.remove(lang);
        } else {
            entry.insert(lang.to_string(), translation.trim().to_string());
        }
    }

    /// Whether `line` is a text that is not translated ([`Languages::keep`]).
    pub fn keeps(&self, line: &str) -> bool {
        !self.keep.is_empty() && !placeholders::entries(&self.keep, line.trim()).is_empty()
    }

    /// Puts the lines of `text` on the list of texts that are not translated. Returns how many are new.
    pub fn add_keep(&mut self, text: &str) -> usize {
        let before = self.keep.len();
        self.keep.extend(text.lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| (l.to_string(), Kept {})));
        self.keep.len() - before
    }

    /// Takes the lines of `text` off the list of texts that are not translated. Returns how many were on it.
    pub fn remove_keep(&mut self, text: &str) -> usize {
        text.lines().filter(|l| self.keep.remove(l.trim()).is_some()).count()
    }

    /// The translation of `line` into `lang`: the line itself if it is not translated ([`Languages::keeps`]), whatever
    /// the dictionary has, else from its own entry or one with placeholders ([`placeholders::find`]).
    pub fn lookup<'a>(&'a self, line: &'a str, lang: &str) -> Option<Cow<'a, str>> {
        if self.keeps(line) {
            return Some(Cow::Borrowed(line.trim()));
        }
        Some(placeholders::find(&self.dictionary, line, |_, tr| tr.get(lang).map(String::as_str).filter(|t| !t.trim().is_empty()))?.text)
    }

    /// Refuses a translation `before` does not have that names a placeholder its line lacks ([`placeholders::check`]).
    pub fn check_new(&self, before: &Languages) -> Result<(), String> {
        placeholders::check_new(&before.dictionary, &self.dictionary)
    }

    /// A text in `lang`: every line with a translation is replaced, the others stay.
    pub fn translate(&self, text: &str, lang: &str) -> String {
        let limited = !self.origin.is_empty() && ONLY.with_borrow(|o| o.as_ref().is_some_and(|o| o.limited));
        let source = limited.then(|| self.source_of(text));
        let text = source.as_deref().unwrap_or(text);
        if lang == self.source || !text.chars().any(char::is_alphabetic) {
            return text.to_string();
        }
        text.split('\n')
            .map(|line| match self.lookup(line, lang) {
                Some(t) if !self.keeps(line) => {
                    let indent = &line[..line.len() - line.trim_start().len()];
                    format!("{indent}{t}")
                }
                _ => line.to_string(),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// `text` with every line that is a translation replaced by its source line ([`Languages::origin`]).
    fn source_of(&self, text: &str) -> String {
        let line = |l: &str| self.origin.get(l.trim()).map_or_else(|| l.to_string(), |s| format!("{}{s}", &l[..l.len() - l.trim_start().len()]));
        text.split('\n').map(line).collect::<Vec<_>>().join("\n")
    }
}

/// The language [`Languages::versions`] makes a text in.
#[derive(Clone)]
struct Only {
    lang: String,
    /// The text is limited to this language, whatever the language of the output.
    limited: bool,
}

thread_local! {
    /// The texts a text is filled with are in its language alone.
    static ONLY: RefCell<Option<Only>> = const { RefCell::new(None) };
}

/// Runs `f` with [`ONLY`] set, and what is generated in that language.
fn only<R>(lang: &str, limited: bool, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<Only>);
    impl Drop for Restore {
        fn drop(&mut self) {
            ONLY.set(self.0.take());
        }
    }
    let _restore = Restore(ONLY.replace(Some(Only { lang: lang.to_string(), limited })));
    openecraft_i18n::with_lang(ui_language(lang), f)
}

/// The language generated texts of output in `lang` are in: English where the UI does not have it.
fn ui_language(lang: &str) -> Lang {
    Lang::from_code(lang).unwrap_or(Lang::En)
}

/// The variable language of a text limited to one ([`PropLanguages::One`]) that is the language of the user interface.
pub const DIALOG: &str = "dialog";
/// The variable languages that are the first to fifth display language of the project.
pub const DISPLAY: [&str; 5] = ["display1", "display2", "display3", "display4", "display5"];

/// The languages shown on the pages.
impl Languages {
    /// The language a text limited to `code` is in; None: a display language the project does not have. Without display
    /// languages each of them is the source language.
    fn resolve(&self, code: &str) -> Option<String> {
        if code == DIALOG {
            let ui = openecraft_i18n::chosen_lang().code();
            let primary = |c: &str| c.split('-').next().unwrap_or(c).to_string();
            let all = self.all();
            let found = all.iter().find(|c| *c == ui).or_else(|| all.iter().find(|c| primary(c) == primary(ui)));
            return Some(found.unwrap_or(&self.source).clone());
        }
        match DISPLAY.iter().position(|d| *d == code) {
            Some(_) if self.display.is_empty() => Some(self.source.clone()),
            Some(i) => self.display.get(i).cloned(),
            None => Some(code.to_string()),
        }
    }

    /// The language of the text that is being made ([`Languages::versions`]) and whether it is limited to it.
    pub fn making(&self) -> Option<(String, bool)> {
        ONLY.with_borrow(|o| o.as_ref().map(|o| (o.lang.clone(), o.limited)))
    }

    /// What `make` gives for each language `which` shows, in their order: equal texts once (as a text without a
    /// translation is the source text), empty ones not. A text made inside another has the language of that one.
    pub fn versions(&self, which: &PropLanguages, make: &dyn Fn(&str) -> String) -> Vec<String> {
        let outer = ONLY.with_borrow(Clone::clone);
        // A display language of a project made for output in one language is that one.
        let limited = match which {
            PropLanguages::One(code) => !(self.display.is_empty() && DISPLAY.contains(&code.as_str())),
            _ => outer.as_ref().map_or(*which == PropLanguages::Neutral, |o| o.limited),
        };
        let codes = match (which, outer) {
            (PropLanguages::One(code), _) => self.resolve(code).into_iter().collect(),
            (_, Some(outer)) => vec![outer.lang],
            (PropLanguages::Neutral, None) if !self.origin.is_empty() => vec![self.source.clone()],
            // As before there were display languages: generated texts stay in the language of the UI.
            (PropLanguages::Source | PropLanguages::Neutral, None) if self.display.is_empty() => return vec![make(&self.source)],
            (PropLanguages::Neutral, None) => vec![self.source.clone()],
            (_, None) if self.display.is_empty() => self.all(),
            (_, None) => self.display.clone(),
        };
        let mut out: Vec<String> = Vec::new();
        for code in &codes {
            let text = only(code, limited, || make(code));
            if !text.trim().is_empty() && !out.iter().any(|t| t.trim() == text.trim()) {
                out.push(text);
            }
        }
        out
    }

    /// [`Languages::versions`] as one text: one below the other, or on one line as the project or `which` says.
    pub fn compose(&self, which: &PropLanguages, make: &dyn Fn(&str) -> String) -> String {
        let versions = self.versions(which, make);
        match which {
            PropLanguages::SideBySide => versions.join(" / "),
            PropLanguages::Stacked => versions.join("\n"),
            _ if self.separator.is_empty() => versions.join("\n"),
            _ => side_by_side(&versions, &self.separator),
        }
    }

    /// The versions of a text in the display languages where there is room for one line only.
    pub fn one_line(&self, make: &dyn Fn(&str) -> String) -> String {
        side_by_side(&self.versions(&PropLanguages::Source, make), if self.separator.is_empty() { " / " } else { &self.separator })
    }

    /// A project text as the pages show it: in the display languages, without any as it is.
    pub fn shown(&self, text: &str) -> String {
        self.compose(&PropLanguages::Source, &|lang| self.translate(text, lang))
    }

    /// Runs `f` with what it generates in the first display language: the page around the texts shown in all of them.
    pub fn in_first<R>(&self, f: impl FnOnce() -> R) -> R {
        match self.display.first() {
            Some(lang) => openecraft_i18n::with_lang(ui_language(lang), f),
            None => f(),
        }
    }

    /// A text that is no text on the page (the data of a QR code, a condition) in the first display language alone.
    pub fn first(&self, make: &dyn Fn(&str) -> String) -> String {
        self.versions(&PropLanguages::Source, make).into_iter().next().unwrap_or_default()
    }

    /// The display languages without those that are no language of the project any more.
    pub fn retain_display(&mut self) {
        let all = self.all();
        self.display.retain(|l| all.contains(l));
    }
}

/// The versions of a text beside each other: each line with the same line of the others, equal ones once.
fn side_by_side(versions: &[String], separator: &str) -> String {
    let [first, rest @ ..] = versions else { return String::new() };
    if rest.is_empty() {
        return first.clone();
    }
    let lines: Vec<Vec<&str>> = versions.iter().map(|t| t.lines().collect()).collect();
    let line = |i: usize| {
        let mut out: Vec<&str> = Vec::new();
        for l in lines.iter().filter_map(|l| l.get(i)).map(|l| l.trim_end()) {
            if !l.trim().is_empty() && !out.iter().any(|o| o.trim() == l.trim()) {
                out.push(if out.is_empty() { l } else { l.trim_start() });
            }
        }
        out.join(separator)
    };
    (0..lines.iter().map(Vec::len).max().unwrap_or(0)).map(line).collect::<Vec<_>>().join("\n")
}

/// Normalized language code: lower case, `de_DE` → `de-de`; None if it is no code.
pub fn normalize_code(code: &str) -> Option<String> {
    let c = code.trim().to_ascii_lowercase().replace('_', "-");
    let mut parts = c.split('-');
    let primary = parts.next()?;
    // Two letters must be a language of ISO 639-1; three letters are ISO 639-2 / 3.
    let known = primary.len() == 3 || ISO_639_1.contains(&primary);
    let ok = known && (2..=3).contains(&primary.len()) && primary.chars().all(|ch| ch.is_ascii_lowercase()) && parts.all(|p| (2..=8).contains(&p.len()) && p.chars().all(|ch| ch.is_ascii_alphanumeric()));
    ok.then_some(c)
}

/// The two-letter language codes of ISO 639-1.
pub const ISO_639_1: &[&str] = &[
    "aa", "ab", "ae", "af", "ak", "am", "an", "ar", "as", "av", "ay", "az", "ba", "be", "bg", "bh", "bi", "bm", "bn", "bo", "br", "bs", "ca", "ce", "ch", "co", "cr",
    "cs", "cu", "cv", "cy", "da", "de", "dv", "dz", "ee", "el", "en", "eo", "es", "et", "eu", "fa", "ff", "fi", "fj", "fo", "fr", "fy", "ga", "gd", "gl", "gn", "gu",
    "gv", "ha", "he", "hi", "ho", "hr", "ht", "hu", "hy", "hz", "ia", "id", "ie", "ig", "ii", "ik", "io", "is", "it", "iu", "ja", "jv", "ka", "kg", "ki", "kj", "kk",
    "kl", "km", "kn", "ko", "kr", "ks", "ku", "kv", "kw", "ky", "la", "lb", "lg", "li", "ln", "lo", "lt", "lu", "lv", "mg", "mh", "mi", "mk", "ml", "mn", "mr", "ms",
    "mt", "my", "na", "nb", "nd", "ne", "ng", "nl", "nn", "no", "nr", "nv", "ny", "oc", "oj", "om", "or", "os", "pa", "pi", "pl", "ps", "pt", "qu", "rm", "rn", "ro",
    "ru", "rw", "sa", "sc", "sd", "se", "sg", "si", "sk", "sl", "sm", "sn", "so", "sq", "sr", "ss", "st", "su", "sv", "sw", "ta", "te", "tg", "th", "ti", "tk", "tl",
    "tn", "to", "tr", "ts", "tt", "tw", "ty", "ug", "uk", "ur", "uz", "ve", "vi", "vo", "wa", "wo", "xh", "yi", "yo", "za", "zh", "zu",
];

/// Name of a language for menus: the native name of the UI languages, else the code.
pub fn language_name(code: &str) -> String {
    match Lang::from_code(code) {
        Some(l) if l.code() == code => format!("{} ({code})", l.native_name()),
        _ => code.to_string(),
    }
}

/// Where a translatable text of the project is: the kind of its object (`project`, `page`, `symbol`, `text`,
/// `device`, `cable`, `plc_card`, `harness`, `potential`, `pct_loop`, `revision`, `identifier` of the structure management),
/// its page, its id or tag and the field (`description`, `supplement`, `function_text`, `text` or the key of a property with
/// the Translate flag).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    pub kind: &'static str,
    pub page: Option<u64>,
    pub object: String,
    pub field: String,
}

fn place(kind: &'static str, page: Option<u64>, object: impl ToString, field: &str) -> Place {
    Place { kind, page, object: object.to_string(), field: field.to_string() }
}

/// The definitions whose values are translated (the Translate flag): the project's own, the built-in ones have none.
fn flagged(prj: &Project) -> impl Iterator<Item = &crate::model::properties::PropDef> {
    prj.property_db.properties.iter().filter(|d| d.translate)
}

/// The key of a value without its index (`key[2]` → `key`).
fn base_key(key: &str) -> &str {
    key.split_once('[').map_or(key, |(base, _)| base)
}

/// The kind, page and name of the objects whose property rows can hold texts, by their hidden id.
fn owners(prj: &Project) -> BTreeMap<u64, (&'static str, Option<u64>, String)> {
    let mut out = BTreeMap::from([(0, ("project", None, String::new()))]);
    for pg in &prj.pages {
        out.insert(pg.id, ("page", Some(pg.id), pg.id.to_string()));
        out.extend(pg.symbols.iter().map(|s| (s.id, ("symbol", Some(pg.id), s.id.to_string()))));
    }
    out.extend(prj.devices.keys().filter_map(|tag| Some((prj.device_id(tag)?, ("device", None, tag.clone())))));
    out.extend(prj.cables.iter().map(|c| (c.id, ("cable", None, c.id.to_string()))));
    out
}

/// [`visit`] for the texts that are translated: without those that are switched off ([`extent`]).
fn visit_extent(prj: &mut Project, f: &mut dyn FnMut(&mut String, Place)) {
    match extent::Extent::of(prj) {
        None => visit(prj, f),
        Some(extent) => visit(prj, &mut |t, at| {
            if extent.holds(&at) {
                f(t, at);
            }
        }),
    }
}

/// Calls `f` for every translatable text of the project with its place, switched off or not.
fn visit(prj: &mut Project, f: &mut dyn FnMut(&mut String, Place)) {
    let keys: BTreeSet<String> = flagged(prj).map(|d| d.key.clone()).collect();
    let rows: Vec<(crate::model::properties::PropId, String)> = flagged(prj).filter(|d| !d.id.is_none()).map(|d| (d.id, d.key.clone())).collect();
    if !rows.is_empty() {
        let owners = owners(prj);
        for (prop, key) in rows {
            let texts: Vec<(u64, u16, String)> = prj.property_rows.of_prop(prop).filter_map(|(o, i, v)| match v {
                PropValue::Text(t) => Some((o, i, t.clone())),
                _ => None,
            }).collect();
            for (object, index, mut text) in texts {
                let (kind, page, name) = owners.get(&object).cloned().unwrap_or(("object", None, object.to_string()));
                let field = if index > 0 { format!("{key}[{index}]") } else { key.clone() };
                let before = text.clone();
                f(&mut text, Place { kind, page, object: name, field });
                if text != before {
                    prj.property_rows.set(object, prop, index, Some(PropValue::Text(text)));
                }
            }
        }
    }
    let values = |values: &mut crate::model::properties::Values, kind: &'static str, page: Option<u64>, object: &str, f: &mut dyn FnMut(&mut String, Place)| {
        for (k, v) in values.iter_mut().filter(|(k, _)| keys.contains(base_key(k))) {
            f(v, place(kind, page, object, k));
        }
    };
    f(&mut prj.info.description, place("project", None, "", "description"));
    values(&mut prj.info.properties, "project", None, "", f);
    prj.pages.update(|pg| {
        let page = Some(pg.id);
        f(&mut pg.description, place("page", page, pg.id, "description"));
        pg.values.edit(|v| values(v, "page", page, &pg.id.to_string(), f));
        for s in &mut pg.symbols {
            f(&mut s.function_text, place("symbol", page, s.id, "function_text"));
            s.values.edit(|v| values(v, "symbol", page, &s.id.to_string(), f));
        }
        pg.texts.iter_mut().for_each(|t| f(&mut t.text, place("text", page, t.id, "text")));
    });
    prj.devices.update(|tag, d| {
        f(&mut d.description, place("device", None, tag, "description"));
        values(&mut d.values, "device", None, tag, f);
    });
    for c in &mut prj.cables {
        f(&mut c.description, place("cable", None, c.id, "description"));
        values(&mut c.values, "cable", None, &c.id.to_string(), f);
    }
    prj.plc_cards.update(|tag, c| f(&mut c.description, place("plc_card", None, tag, "description")));
    prj.harnesses.iter_mut().for_each(|h| f(&mut h.description, place("harness", None, h.id, "description")));
    prj.potentials.iter_mut().for_each(|p| f(&mut p.description, place("potential", None, &p.name, "description")));
    prj.wire_defaults.colors.iter_mut().for_each(|c| f(&mut c.name, place("color_code", None, &c.code, "name")));
    prj.pct_loops.iter_mut().for_each(|l| f(&mut l.description, place("pct_loop", None, &l.name, "description")));
    prj.revisions.iter_mut().for_each(|r| f(&mut r.description, place("revision", None, &r.name, "description")));
    for s in prj.structures.segments.iter_mut().filter(|s| s.defined) {
        let id = s.aspect.format(&s.identifier);
        f(&mut s.description, place("identifier", None, &id, "description"));
        f(&mut s.supplement, place("identifier", None, &id, "supplement"));
    }
    for c in prj.structures.page_aspects.iter_mut().flat_map(|p| &mut p.entries) {
        f(&mut c.description, place("identifier", None, &c.id, "description"));
        f(&mut c.supplement, place("identifier", None, &c.id, "supplement"));
    }
}

/// The translated lines of a text: those with letters, trimmed.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n').map(str::trim).filter(|l| l.chars().any(char::is_alphabetic))
}

/// The lines of the project texts that are translated (with letters), sorted.
pub fn source_lines(prj: &Project) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    visit_extent(&mut prj.clone(), &mut |t, _| out.extend(lines(t).map(String::from)));
    out
}

/// [`source_lines`] with the texts that are switched off ([`extent`]): their entries of the dictionary are in use too.
pub fn lines_in_use(prj: &Project) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    visit(&mut prj.clone(), &mut |t, _| out.extend(lines(t).map(String::from)));
    out
}

/// What stands for a line of the project texts where they are to be translated: the lines that differ only in their
/// numbers are one, their entry with placeholders ([`placeholders::form`]). A line no other shares its form with stays
/// as it is, so that "24 V DC" is no pattern.
struct Forms(BTreeSet<String>);

impl Forms {
    /// The forms of at least two different lines of `lines`, which are all lines of the project texts, translated or not:
    /// a line is thus the same in every language. The texts that are not translated do not count.
    fn of<'a>(langs: &Languages, lines: impl IntoIterator<Item = &'a String>) -> Forms {
        let (mut seen, mut shared) = (BTreeSet::new(), BTreeSet::new());
        for form in lines.into_iter().filter(|l| !langs.keeps(l)).filter_map(|l| placeholders::form(l)) {
            if seen.contains(&form) {
                shared.insert(form);
            } else {
                seen.insert(form);
            }
        }
        Forms(shared)
    }

    fn word(&self, line: &str) -> String {
        placeholders::form(line).filter(|f| self.0.contains(f)).unwrap_or_else(|| line.to_string())
    }
}

/// A line of the project texts without a translation into a language, or an entry with placeholders for all that differ
/// only in their numbers, with the places it is used and the translation the system dictionary has for it.
#[derive(Clone, Debug, PartialEq)]
pub struct MissingWord {
    pub text: String,
    pub places: Vec<Place>,
    /// How many places outside the scope asked for use it too: its translation changes them as well.
    pub elsewhere: usize,
    pub system: Option<String>,
}

/// The lines of the project texts that are translated (with letters), each with its places.
fn used_lines(prj: &Project) -> BTreeMap<String, Vec<Place>> {
    let mut used: BTreeMap<String, Vec<Place>> = BTreeMap::new();
    visit_extent(&mut prj.clone(), &mut |t, at| lines(t).for_each(|l| used.entry(l.to_string()).or_default().push(at.clone())));
    used
}

/// The missing-word query: the distinct lines of the project texts that have no translation into `lang`,
/// sorted, each with its places; those that differ only in their numbers are one. Nothing for the source language.
pub fn missing_words(prj: &Project, lang: &str) -> Vec<MissingWord> {
    missing_words_in(prj, lang, None)
}

/// [`missing_words`] of the texts in `scope` alone (none: the whole project). The lines that differ only in their numbers
/// are those of the whole project, so that a word is the same in every scope.
pub fn missing_words_in(prj: &Project, lang: &str, scope: Option<&Scope>) -> Vec<MissingWord> {
    if lang == prj.languages.source {
        return Vec::new();
    }
    let used = used_lines(prj);
    let forms = Forms::of(&prj.languages, used.keys());
    let mut out: BTreeMap<String, (Vec<Place>, usize)> = BTreeMap::new();
    for (line, places) in used.into_iter().filter(|(l, _)| prj.languages.lookup(l, lang).is_none()) {
        let (within, elsewhere) = out.entry(forms.word(&line)).or_default();
        for at in places {
            if scope.is_none_or(|s| s.holds(&at)) {
                within.push(at);
            } else {
                *elsewhere += 1;
            }
        }
    }
    out.retain(|_, (within, _)| !within.is_empty());
    with_system(|dict| out.into_iter().map(|(text, (places, elsewhere))| MissingWord { system: suggestion(dict, &text, &prj.languages.source, lang), text, places, elsewhere }).collect())
}

/// The project with its texts in `lang` alone: it has no display languages. A text limited to a language keeps it.
pub fn translated(prj: &Project, lang: &str) -> Project {
    let mut out = prj.clone();
    if lang != prj.languages.source {
        let langs = prj.languages.clone();
        let mut origin = BTreeMap::new();
        visit_extent(&mut out, &mut |t, _| {
            let made = langs.translate(t, lang);
            // shortcut: of two source lines with one translation the last counts, keep the source beside each text when that matters.
            if made.split('\n').count() == t.split('\n').count() {
                origin.extend(made.split('\n').zip(t.split('\n')).filter(|(m, l)| m != l).map(|(m, l)| (m.trim().to_string(), l.trim().to_string())));
            }
            *t = made;
        });
        out.languages.origin = origin;
        let kept = |t: &&crate::model::TextItem| match &t.languages {
            PropLanguages::One(code) => !DISPLAY.contains(&code.as_str()),
            l => *l == PropLanguages::Neutral,
        };
        for (i, page) in prj.pages.iter().enumerate() {
            for t in page.texts.iter().filter(kept) {
                out.pages[i].texts.iter_mut().filter(|o| o.id == t.id).for_each(|o| o.text = t.text.clone());
            }
        }
        // A part has its own texts per language (roadmap 4.4); one without this language shows that of the source.
        if out.parts.iter().any(|p| !p.descriptions.is_empty() || !p.notes.is_empty()) {
            out.languages.part_texts = prj.parts.clone();
        }
        out.parts.iter_mut().for_each(|p| p.take_language(lang, &langs.source));
    }
    out.languages.display.clear();
    out
}

/// Generates output in `lang`: project texts from the dictionary, generated texts
/// (reports, title blocks) in that language if the UI has it, otherwise in English.
pub fn with_language<R>(prj: &Project, lang: &str, f: impl FnOnce(&Project) -> R) -> R {
    let t = translated(prj, lang);
    openecraft_i18n::with_lang(ui_language(lang), || f(&t))
}

/// Generates output of the project as it is, no language chosen: the pages in the display languages, what else is
/// generated in the source language.
pub fn with_own_languages<R>(prj: &Project, f: impl FnOnce(&Project) -> R) -> R {
    openecraft_i18n::with_lang(ui_language(&prj.languages.source), || f(prj))
}

/// The lines of `lines` without a translation into `lang`; none for the source language.
fn open<'l>(langs: &'l Languages, lines: &'l BTreeSet<String>, lang: &'l str) -> impl Iterator<Item = &'l String> {
    lines.iter().filter(move |l| lang != langs.source && langs.lookup(l, lang).is_none())
}

/// The texts of [`missing_words`].
pub fn missing(prj: &Project, lang: &str) -> Vec<String> {
    let lines = source_lines(prj);
    let forms = Forms::of(&prj.languages, &lines);
    open(&prj.languages, &lines, lang).map(|l| forms.word(l)).collect::<BTreeSet<_>>().into_iter().collect()
}

/// The texts of [`missing_words_in`].
pub fn missing_in(prj: &Project, lang: &str, scope: Option<&Scope>) -> Vec<String> {
    match scope {
        Some(_) => missing_words_in(prj, lang, scope).into_iter().map(|m| m.text).collect(),
        None => missing(prj, lang),
    }
}

/// How many [`missing_words`] each target language has.
pub fn missing_counts(prj: &Project) -> Vec<(String, usize)> {
    let lines = source_lines(prj);
    let forms = Forms::of(&prj.languages, &lines);
    let count = |lang: &String| open(&prj.languages, &lines, lang).map(|l| forms.word(l)).collect::<BTreeSet<_>>().len();
    prj.languages.targets.iter().map(|l| (l.clone(), count(l))).collect()
}

/// Source line → language code → translation.
pub type Dictionary = BTreeMap<String, BTreeMap<String, String>>;

/// The dictionary shared by all projects of this computer (roadmap 3.11): read by the front end from its file
/// (`openecraft_client::places`), consulted by [`missing_words`]. It never changes the output of a project by
/// itself; [`take_system`] copies its translations into the project.
static SYSTEM: RwLock<Dictionary> = RwLock::new(BTreeMap::new());

thread_local! {
    /// The dictionary of [`with_system_dictionary`], which wins over the installed one on this thread.
    static SYSTEM_OVERRIDE: RefCell<Option<Dictionary>> = const { RefCell::new(None) };
}

/// Puts the system dictionary in place for every project of the program.
pub fn install_system(dict: Dictionary) {
    *SYSTEM.write().unwrap_or_else(|e| e.into_inner()) = dict;
}

/// Runs `f` with the system dictionary in place.
pub fn with_system<R>(f: impl FnOnce(&Dictionary) -> R) -> R {
    SYSTEM_OVERRIDE.with(|o| match &*o.borrow() {
        Some(d) => f(d),
        None => f(&SYSTEM.read().unwrap_or_else(|e| e.into_inner())),
    })
}

/// Runs `f` with `dict` as the system dictionary on this thread alone (tests: the installed one is shared by
/// every thread).
#[doc(hidden)]
pub fn with_system_dictionary<R>(dict: Dictionary, f: impl FnOnce() -> R) -> R {
    let before = SYSTEM_OVERRIDE.with(|o| o.replace(Some(dict)));
    let out = f();
    SYSTEM_OVERRIDE.with(|o| *o.borrow_mut() = before);
    out
}

/// The translation of `line`, a text in the language `source`, into `lang` a dictionary has: of that code, else
/// of a code of the same language (`de` finds `de-de` and the reverse). An entry that has the line as a text of
/// other languages and not of `source` (the language of the first column of its CSV) has none: its line is a
/// word of another language spelt alike.
pub fn suggestion(dict: &Dictionary, line: &str, source: &str, lang: &str) -> Option<String> {
    Some(shared(dict, line, source, lang)?.text.into_owned())
}

/// [`suggestion`] with its entry; none that names a placeholder its entry lacks.
fn shared<'d>(dict: &'d Dictionary, line: &str, source: &str, lang: &str) -> Option<placeholders::Found<'d>> {
    let primary = |c: &str| c.split('-').next().unwrap_or(c).to_string();
    placeholders::find(dict, line, |line, entry| {
        let of_line: Vec<&String> = entry.iter().filter(|(_, t)| t.trim() == line).map(|(c, _)| c).collect();
        if !of_line.is_empty() && !of_line.iter().any(|c| primary(c) == primary(source)) {
            return None;
        }
        let usable = |t: &&String| !t.trim().is_empty() && placeholders::check(line, t).is_ok();
        entry.get(lang).filter(usable).or_else(|| entry.iter().find(|(c, t)| primary(c) == primary(lang) && usable(t)).map(|(_, t)| t)).map(String::as_str)
    })
}

/// A line of a dictionary offered while a text is typed, with its translations into the target languages.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub text: String,
    pub translations: BTreeMap<String, String>,
    /// From the system dictionary, not the project's.
    pub system: bool,
}

/// The lines of the project and system dictionaries that match `typed` (case ignored) and have a translation into a
/// target language: those that begin with it first, then those that contain it, each sorted. At most `limit`. A
/// line both have gets the translations of both, the project's winning. An entry with placeholders is no text for a
/// project: it is offered as the typed text itself once it fits. A text that is not translated is not offered.
pub fn suggestions(prj: &Project, typed: &str, limit: usize) -> Vec<Suggestion> {
    suggestions_within(prj, typed, limit, None).0
}

/// [`suggestions`] among the lines `within` alone when given: the lines an earlier typed text that `typed` contains
/// matched, so that a longer text does not read the whole dictionaries again. Also gives the lines of both
/// dictionaries that match `typed`, for the next call.
pub fn suggestions_within(prj: &Project, typed: &str, limit: usize, within: Option<&[String]>) -> (Vec<Suggestion>, Vec<String>) {
    let text = typed.trim();
    let typed = text.to_lowercase();
    if typed.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let matches = |l: &&String| l.to_lowercase().contains(&typed) && !placeholders::has(l);
    let langs = &prj.languages;
    with_system(|dict| {
        let mut lines: Vec<String> = match within {
            Some(w) => w.iter().filter(|l| langs.dictionary.contains_key(l.as_str()) || dict.contains_key(l.as_str())).filter(matches).cloned().collect(),
            None => langs.dictionary.keys().chain(dict.keys()).filter(matches).cloned().collect(),
        };
        lines.sort();
        lines.dedup();
        let texts: BTreeSet<&str> = lines.iter().map(|l| l.trim()).chain([text]).filter(|l| !langs.keeps(l)).collect();
        let found = texts.into_iter().filter_map(|line| {
            let mut translations: BTreeMap<String, String> = langs.targets.iter().filter_map(|t| Some((t.clone(), langs.lookup(line, t)?.into_owned()))).collect();
            let system = translations.is_empty();
            for lang in &langs.targets {
                if !translations.contains_key(lang) {
                    translations.extend(suggestion(dict, line, &langs.source, lang).map(|t| (lang.clone(), t)));
                }
            }
            (!translations.is_empty()).then(|| Suggestion { text: line.to_string(), translations, system })
        });
        let (mut out, contains): (Vec<Suggestion>, Vec<Suggestion>) = found.partition(|s| s.text.to_lowercase().starts_with(&typed));
        out.extend(contains);
        out.truncate(limit);
        (out, lines)
    })
}

/// Puts the translations of a chosen [`Suggestion`] into the project dictionary where the line has none in that
/// language, as the entries of the system dictionary they come from; a translation of the project stays. Returns how
/// many.
pub fn take(langs: &mut Languages, s: &Suggestion) -> usize {
    let mut n = 0;
    for (lang, t) in &s.translations {
        if langs.lookup(&s.text, lang).is_none() {
            let entry = with_system(|dict| shared(dict, &s.text, &langs.source, lang).map(|f| (f.entry.to_string(), f.translation.to_string())));
            let (line, t) = entry.unwrap_or_else(|| (s.text.clone(), t.clone()));
            langs.set(&line, lang, &t);
            n += 1;
        }
    }
    n
}

/// The entries of the system dictionary that translate those of `lines` without a translation into one of `langs`: entry
/// and language, with the translation.
fn system_entries(prj: &Project, lines: &BTreeSet<String>, langs: &[String]) -> BTreeMap<(String, String), String> {
    let mut found = BTreeMap::new();
    for lang in langs {
        // Each line alone: the system dictionary may have some of the numbers only.
        with_system(|dict| found.extend(open(&prj.languages, lines, lang).filter_map(|line| {
            let f = shared(dict, line, &prj.languages.source, lang)?;
            Some(((f.entry.to_string(), lang.clone()), f.translation.to_string()))
        })));
    }
    found
}

/// Copies the entries of the system dictionary that translate the lines of the project texts without a translation
/// into a target language into the project dictionary. Returns how many translations.
pub fn take_system(prj: &mut Project) -> usize {
    let lines = source_lines(prj);
    let found = system_entries(prj, &lines, &prj.languages.targets);
    for ((line, lang), t) in &found {
        set(prj, line, lang, t);
    }
    found.len()
}

/// Puts the non-empty translations of `other` into `dict` (they win). Returns the number of lines that had one. A new
/// one that names a placeholder its line lacks refuses all of them.
pub fn merge(dict: &mut Dictionary, other: Dictionary) -> Result<usize, String> {
    placeholders::check_new(dict, &other)?;
    let mut n = 0;
    for (line, tr) in other {
        let tr: Vec<(String, String)> = tr.into_iter().filter(|(_, t)| !t.trim().is_empty()).collect();
        if tr.is_empty() {
            continue;
        }
        let entry = dict.entry(line.trim().to_string()).or_default();
        for (code, t) in tr {
            entry.insert(code, t.trim().to_string());
        }
        n += 1;
    }
    Ok(n)
}

/// A dictionary read from the CSV of [`from_csv`] (the first column the source line, one column per language
/// code; semicolons or tabs): the file of the system dictionary and the dictionaries imported into it. A language
/// code heading the first column is kept as a column of every line, so that [`suggestion`] knows the language of
/// the lines.
pub fn dictionary_from_csv(text: &str) -> Result<Dictionary, String> {
    let mut prj = Project { pages: Default::default(), ..Project::default() };
    prj.languages.source = String::new();
    read_csv(&mut prj, text)?;
    let mut dict = prj.languages.dictionary;
    let first = text.lines().find(|l| !l.trim().is_empty()).and_then(|l| csv_fields(l).into_iter().next());
    if let Some(source) = first.and_then(|h| normalize_code(h.trim_start_matches('\u{feff}'))) {
        for (line, tr) in &mut dict {
            tr.entry(source.clone()).or_insert_with(|| line.clone());
        }
    }
    Ok(dict)
}

/// A dictionary as the CSV of [`to_csv`], its languages in the order of their codes; the first column is headed
/// by `source`.
pub fn dictionary_to_csv(dict: &Dictionary, source: &str) -> String {
    let codes: BTreeSet<&String> = dict.values().flat_map(|t| t.keys()).filter(|c| *c != source).collect();
    let mut prj = Project { pages: Default::default(), ..Project::default() };
    prj.languages.source = source.to_string();
    prj.languages.targets = codes.into_iter().cloned().collect();
    prj.languages.dictionary = dict.clone();
    to_csv(&prj)
}

/// Adds the lines of the project texts to the dictionary, but those that are not translated and those that entries with
/// placeholders translate into every target language. The lines that differ only in their numbers are one entry with
/// placeholders, which takes the place of their own entries without any translation. Returns how many are new.
pub fn collect(prj: &mut Project) -> usize {
    collect_in(prj, None)
}

/// [`collect`] for the texts in `scope` alone (none: the whole project).
pub fn collect_in(prj: &mut Project, scope: Option<&Scope>) -> usize {
    let mut n = 0;
    let used = used_lines(prj);
    let forms = Forms::of(&prj.languages, used.keys());
    for (line, places) in used {
        if prj.languages.keeps(&line) || !scope.is_none_or(|s| places.iter().any(|at| s.holds(at))) {
            continue;
        }
        let word = forms.word(&line);
        if word != line && prj.languages.dictionary.get(&line).is_some_and(BTreeMap::is_empty) {
            prj.languages.dictionary.remove(&line);
        }
        let mut targets = prj.languages.targets.iter().filter(|l| **l != prj.languages.source).peekable();
        if targets.peek().is_some() && targets.all(|l| prj.languages.lookup(&line, l).is_some()) {
            continue;
        }
        if let std::collections::btree_map::Entry::Vacant(e) = prj.languages.dictionary.entry(word) {
            e.insert(BTreeMap::new());
            n += 1;
        }
    }
    n
}

/// [`used_entries`] of the project with what is switched off: its texts are in use too.
pub fn entries_in_use(prj: &Project, dict: &Dictionary) -> BTreeSet<String> {
    used_entries(dict, &lines_in_use(&prj.whole_project()))
}

/// The entries of the dictionary that fit one of `lines`, also of a line that is not translated: taken off that list it
/// has its translation again.
pub fn used_entries(dict: &Dictionary, lines: &BTreeSet<String>) -> BTreeSet<String> {
    lines.iter().flat_map(|l| placeholders::entries(dict, l)).map(String::from).collect()
}

/// Removes dictionary entries the project no longer uses. Returns how many.
pub fn remove_unused(prj: &mut Project) -> usize {
    let lines = entries_in_use(prj, &prj.languages.dictionary);
    let before = prj.languages.dictionary.len();
    prj.languages.dictionary.retain(|k, _| lines.contains(k));
    prj.languages.machine.retain(|k, _| lines.contains(k));
    before - prj.languages.dictionary.len()
}

/// Sets (or with an empty text removes) the translation of a source line, made by a person: a machine-made mark of
/// it goes.
pub fn set(prj: &mut Project, line: &str, lang: &str, translation: &str) {
    prj.languages.set(line, lang, translation);
}

/// Removes the machine-made mark of the translation of `line` into `lang` from the marks of [`Languages::machine`].
pub fn unmark(machine: &mut BTreeMap<String, BTreeSet<String>>, line: &str, lang: &str) {
    if let Some(l) = machine.get_mut(line.trim()) {
        l.remove(lang);
        if l.is_empty() {
            machine.remove(line.trim());
        }
    }
}

/// Whether a translation a machine or a file has for `line` can be taken: it is not empty and has the placeholders of the
/// line, no others and none lost.
pub fn usable(line: &str, translation: &str) -> bool {
    !translation.trim().is_empty() && placeholders::check(line, translation).is_ok() && placeholders::keeps_all(line, translation)
}

/// Takes `lang` off the target and display languages and removes every translation into it, with its machine-made marks. The source
/// lines stay in the dictionary. Returns how many translations went.
pub fn remove_language(prj: &mut Project, lang: &str) -> usize {
    let langs = &mut prj.languages;
    langs.targets.retain(|l| l != lang);
    langs.retain_display();
    langs.machine.retain(|_, l| {
        l.remove(lang);
        !l.is_empty()
    });
    langs.dictionary.values_mut().filter_map(|t| t.remove(lang)).count()
}

/// Fills the lines without a translation into `lang` with the translations of a machine (source line → translation)
/// and marks them machine-made. A line that has a translation already, or an empty one, or one whose placeholders are not
/// those of the line, is skipped. Returns how many were filled and how many skipped.
pub fn fill(prj: &mut Project, lang: &str, translations: &BTreeMap<String, String>) -> (usize, usize) {
    let mut filled = 0;
    for (line, t) in translations {
        if line.trim().is_empty() || !usable(line, t) || prj.languages.lookup(line, lang).is_some() {
            continue;
        }
        set(prj, line, lang, t);
        prj.languages.machine.entry(line.trim().to_string()).or_default().insert(lang.to_string());
        filled += 1;
    }
    (filled, translations.len() - filled)
}

/// Dictionary as CSV for translators: one column per language, source first; without the texts that are not translated.
pub fn to_csv(prj: &Project) -> String {
    let langs = &prj.languages;
    // Tabs separate columns on reading too.
    let esc = |s: &str| if s.contains([';', '\t', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    let mut out = langs.all().join(";");
    out.push('\n');
    for (line, tr) in langs.dictionary.iter().filter(|(line, _)| !langs.keeps(line)) {
        let mut row = vec![esc(line)];
        row.extend(langs.targets.iter().map(|l| esc(tr.get(l).map(String::as_str).unwrap_or(""))));
        out.push_str(&row.join(";"));
        out.push('\n');
    }
    out
}

fn csv_fields(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ';' | '\t' if !quoted => out.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    out.push(cur);
    out
}

/// Reads a dictionary CSV (first column the source text, one column per language
/// code); non-empty translations are taken over, new languages are added as targets.
/// Returns the number of translations read. A new translation that names a placeholder its line lacks refuses the file.
pub fn from_csv(prj: &mut Project, text: &str) -> Result<usize, String> {
    let before = prj.languages.clone();
    let read = read_csv(prj, text).and_then(|n| prj.languages.check_new(&before).map(|()| n));
    if read.is_err() {
        prj.languages = before;
    }
    read
}

fn read_csv(prj: &mut Project, text: &str) -> Result<usize, String> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let header = csv_fields(lines.next().ok_or_else(|| tr("The file is empty").to_string())?);
    let mut codes = Vec::new();
    for h in header.iter().skip(1) {
        codes.push(normalize_code(h.trim_start_matches('\u{feff}')).ok_or_else(|| openecraft_i18n::tr_fmt!("Not a language code: {}", h))?);
    }
    for c in &codes {
        if *c != prj.languages.source && !prj.languages.targets.contains(c) {
            prj.languages.targets.push(c.clone());
        }
    }
    let mut n = 0;
    for line in lines {
        let f = csv_fields(line);
        let Some(source) = f.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else { continue };
        for (code, value) in codes.iter().zip(f.iter().skip(1)) {
            if !value.trim().is_empty() && *code != prj.languages.source {
                set(prj, source, code, value);
                n += 1;
            }
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests;
