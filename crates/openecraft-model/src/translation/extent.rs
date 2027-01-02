//! What of a project is translated (roadmap F22.4): kinds of texts and types of pages can be switched off
//! ([`Languages::skip_texts`], [`Languages::skip_pages`]). A text that is switched off stays as it is in every language, is
//! no missing word and goes to no translator; its entries in the dictionary stay.

use super::{base_key, flagged, Languages, Place};
use crate::model::properties::ObjectClass;
use crate::model::translation::Kept;
use crate::model::page_types::{self, PageType};
use crate::model::{Page, Project, SymbolInst};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use std::collections::BTreeSet;

pub const PROJECT_DESCRIPTION: &str = "project.description";
pub const PAGE_DESCRIPTION: &str = "page.description";
pub const FUNCTION_TEXT: &str = "symbol.function_text";
pub const FREE_TEXT: &str = "text.text";
pub const DEVICE_DESCRIPTION: &str = "device.description";
pub const CABLE_DESCRIPTION: &str = "cable.description";
pub const HARNESS_DESCRIPTION: &str = "harness.description";
pub const REVISION_DESCRIPTION: &str = "revision.description";
pub const IDENTIFIER_DESCRIPTION: &str = "identifier.description";
pub const IDENTIFIER_SUPPLEMENT: &str = "identifier.supplement";

/// The kinds of texts every project has: the kind of the object and the field of their [`Place`], with their names.
pub const BUILTIN: [(&str, &str); 14] = [
    (PROJECT_DESCRIPTION, tr_const!("Project description")),
    (PAGE_DESCRIPTION, tr_const!("Page descriptions")),
    (FUNCTION_TEXT, tr_const!("Function texts")),
    (FREE_TEXT, tr_const!("Free texts")),
    (DEVICE_DESCRIPTION, tr_const!("Descriptions of devices")),
    (CABLE_DESCRIPTION, tr_const!("Descriptions of cables")),
    ("plc_card.description", tr_const!("Descriptions of PLC cards")),
    (HARNESS_DESCRIPTION, tr_const!("Descriptions of harnesses")),
    ("potential.description", tr_const!("Descriptions of potentials")),
    ("color_code.name", tr_const!("Names of wire colours")),
    ("pct_loop.description", tr_const!("Descriptions of control loops")),
    (REVISION_DESCRIPTION, tr_const!("Descriptions of revisions")),
    (IDENTIFIER_DESCRIPTION, tr_const!("Descriptions of structure identifiers")),
    (IDENTIFIER_SUPPLEMENT, tr_const!("Supplementary texts of structure identifiers")),
];

/// The kind of object whose places hold the values of a property of `class`; None: it has no texts of the project.
fn holder(class: ObjectClass) -> Option<&'static str> {
    Some(match class {
        ObjectClass::Project => "project",
        ObjectClass::Page => "page",
        ObjectClass::Device => "device",
        ObjectClass::Function | ObjectClass::Terminal | ObjectClass::PlcPoint => "symbol",
        ObjectClass::Cable => "cable",
        ObjectClass::Part => return None,
    })
}

/// A kind of text or a type of page that can be switched off.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub key: String,
    pub title: String,
    /// Whether it is translated.
    pub on: bool,
}

/// The kinds of texts of the project: the built-in ones, then the properties with the Translate flag for each kind of
/// object that has them.
pub fn text_kinds(prj: &Project) -> Vec<Choice> {
    let langs = &prj.languages;
    let mut out: Vec<Choice> = BUILTIN.iter().map(|(key, title)| Choice { key: key.to_string(), title: tr(title).to_string(), on: !langs.skip_texts.contains_key(*key) }).collect();
    for d in flagged(prj) {
        let classes = if d.kinds.is_empty() { std::slice::from_ref(&d.class) } else { &d.kinds[..] };
        for holder in classes.iter().filter_map(|c| holder(*c)).collect::<BTreeSet<_>>() {
            let object = match holder {
                "project" => ObjectClass::Project,
                "page" => ObjectClass::Page,
                "device" => ObjectClass::Device,
                "symbol" => ObjectClass::Function,
                _ => ObjectClass::Cable,
            };
            let key = format!("{holder}.{}", d.key);
            out.push(Choice { title: tr_fmt!("{}: {}", object.title(), d.title_of(&d.key)), on: !langs.skip_texts.contains_key(&key), key });
        }
    }
    out
}

/// The types of pages of the project: the built-in ones, then its own.
pub fn page_kinds(prj: &Project) -> Vec<Choice> {
    let builtin = page_types::BUILTIN.iter().filter(|(key, ..)| !prj.page_types.iter().any(|t| t.key == *key)).filter_map(|(key, ..)| page_types::builtin(key));
    let types: Vec<PageType> = builtin.chain(prj.page_types.iter().cloned()).collect();
    types.into_iter().map(|t| Choice { title: t.title(), on: !prj.languages.skip_pages.contains_key(&t.key), key: t.key }).collect()
}

impl Languages {
    /// Switches the kind of text `key` (`symbol.function_text`) on or off.
    pub fn translate_texts(&mut self, key: &str, on: bool) {
        if on {
            self.skip_texts.remove(key);
        } else {
            self.skip_texts.insert(key.to_string(), Kept {});
        }
    }

    /// Switches the texts on the pages of the type `key` on or off.
    pub fn translate_pages(&mut self, key: &str, on: bool) {
        if on {
            self.skip_pages.remove(key);
        } else {
            self.skip_pages.insert(key.to_string(), Kept {});
        }
    }
}

/// What is switched off in a project, for the places of its texts.
pub(super) struct Extent {
    texts: BTreeSet<String>,
    pages: BTreeSet<u64>,
}

impl Extent {
    /// None: everything is translated.
    pub(super) fn of(prj: &Project) -> Option<Extent> {
        let langs = &prj.languages;
        if langs.skip_texts.is_empty() && langs.skip_pages.is_empty() {
            return None;
        }
        let pages = prj.pages.iter().filter(|pg| skips_page(prj, pg)).map(|pg| pg.id).collect();
        Some(Extent { texts: langs.skip_texts.keys().cloned().collect(), pages })
    }

    pub(super) fn holds(&self, at: &Place) -> bool {
        !at.page.is_some_and(|id| self.pages.contains(&id)) && (self.texts.is_empty() || !self.texts.contains(&format!("{}.{}", at.kind, base_key(&at.field))))
    }
}

fn skips_page(prj: &Project, page: &Page) -> bool {
    !prj.languages.skip_pages.is_empty() && prj.languages.skip_pages.contains_key(&prj.page_type(page).key)
}

/// Whether a text of the kind `key` is switched off; `page`: the page it stands on, if it is a text of a page.
pub fn skips(prj: &Project, key: &str, page: Option<&Page>) -> bool {
    prj.languages.skip_texts.contains_key(key) || page.is_some_and(|pg| skips_page(prj, pg))
}

/// [`Languages::translate`] for a text of the kind `key` ([`skips`]).
pub fn translate(prj: &Project, key: &str, page: Option<&Page>, text: &str, lang: &str) -> String {
    if skips(prj, key, page) { text.to_string() } else { prj.languages.translate(text, lang) }
}

/// [`Languages::shown`] for a text of the kind `key` ([`skips`]).
pub fn shown(prj: &Project, key: &str, page: Option<&Page>, text: &str) -> String {
    if skips(prj, key, page) { text.to_string() } else { prj.languages.shown(text) }
}

/// The page of the symbol `id`, looked up only where a type of page is switched off.
pub fn page_of(prj: &Project, id: u64) -> Option<&Page> {
    if prj.languages.skip_pages.is_empty() {
        return None;
    }
    prj.pages.iter().find(|pg| pg.symbols.iter().any(|s| s.id == id))
}

/// The function text of the function of `s` as the pages show it.
pub fn function_text(prj: &Project, s: &SymbolInst) -> String {
    shown(prj, FUNCTION_TEXT, page_of(prj, prj.function_of(s).id), &prj.function_of(s).function_text)
}

#[cfg(test)]
mod tests;
