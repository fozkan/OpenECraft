//! Data of `crate::macro_boxes` that the project file holds (see `docs/architecture.md`).

use super::{macro_class::Children, options::Item, Page};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What generated a page: the rule of a configuration.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MadeBy {
    /// Id of the instance of a configuration; 0: the rules of the configurator.
    #[serde(skip_serializing_if = "crate::model::is_zero")]
    pub instance: u64,
    /// The place of the rule in it; of the configurator: the key of the rule ([`super::config::Rule::key`]).
    pub path: String,
}

/// A window macro placed on a page: which macro (and variant) with which placeholder
/// values, the items it placed, and the fingerprint of the macro content at that time
/// (to find boxes whose library macro changed since).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MacroBox {
    pub id: u64,
    #[serde(skip_serializing_if = "crate::model::stored_default")]
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub variant: String,
    /// The representation type of the macro it placed when the macro named one (roadmap 4.2;
    /// empty: the macro's own items).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub representation: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, String>,
    /// Ids of the items the macro placed (items deleted since are left out).
    #[serde(skip_serializing_if = "crate::model::stored_default")]
    pub items: Vec<u64>,
    /// Of a macro with parameters: the symbols and texts of the page by the key of the child of its drawing each is
    /// (one deleted since names an item that is gone).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub children: Children,
    /// Fingerprint of the macro content when it was placed or updated.
    #[serde(skip_serializing_if = "crate::model::stored_default")]
    pub source: u64,
    /// The box of a generated page: its page macro with all its items. Only the generator changes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub made_by: Option<MadeBy>,
}

impl Page {
    /// The box of what generated the page, also while an option switches it off with its items.
    pub fn generated_box(&self) -> Option<&MacroBox> {
        let off = self.switched_off_items().iter().filter_map(|s| if let Item::MacroBox(b) = &s.item { Some(b) } else { None });
        self.macro_boxes.iter().chain(off).find(|b| b.made_by.is_some())
    }

    /// Makes the page one drawn by hand: a copy, or a generated page that is to stay.
    pub fn drop_provenance(&mut self) {
        self.generated = false;
        self.made_by = None;
        self.macro_boxes.retain(|b| b.made_by.is_none());
        self.switched_off.retain(|s| !matches!(&s.item, Item::MacroBox(b) if b.made_by.is_some()));
    }
}
