//! Data of `crate::translation` that the project file holds (see `docs/architecture.md`).


use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Languages {
    /// Language the project texts are written in (ISO 639-1 code).
    pub source: String,
    /// Further languages of the documentation.
    pub targets: Vec<String>,
    /// Source line → language code → translation; `%0` to `%99` in a line stand for its numbers
    /// (`crate::translation::placeholders`).
    pub dictionary: BTreeMap<String, BTreeMap<String, String>>,
    /// Source line → languages whose translation a machine made and no person has set since (roadmap 4.13).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub machine: BTreeMap<String, BTreeSet<String>>,
    /// Texts that are not translated, such as product names: a line that is one of them stays as it is in every
    /// language and is no missing word. Placeholders stand for numbers as in `dictionary`. Keyed, so that two
    /// branches that add texts merge.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub keep: BTreeMap<String, Kept>,
    /// Kinds of texts that are not translated: the kind of the object and the field of their place
    /// (`symbol.function_text`, `crate::translation::extent`). Keyed like `keep`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub skip_texts: BTreeMap<String, Kept>,
    /// Types of pages (`Project::page_type`) whose texts are not translated.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub skip_pages: BTreeMap<String, Kept>,
    /// Languages the pages show the project texts in, in this order; empty: the source language alone.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub display: Vec<String>,
    /// Between the display languages of a text on one line, such as ` / `; empty: they are one below the other.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub separator: String,
    /// Translated line → the source line it stands for, in a project made for output in one language
    /// (`crate::translation::translated`): the texts limited to another language are made from the source line.
    #[serde(skip)]
    pub origin: BTreeMap<String, String>,
    /// The parts with their texts per language in such a project, whose own parts have those of the output alone.
    #[serde(skip)]
    pub part_texts: Vec<openecraft_parts::Part>,
}

/// An entry of [`Languages::keep`], [`Languages::skip_texts`] and [`Languages::skip_pages`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Kept {}
