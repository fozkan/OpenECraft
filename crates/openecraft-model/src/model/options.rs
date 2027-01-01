//! Data of `crate::options` that the project file holds (see `docs/architecture.md`).

use super::*;

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The options and the content of switched-off ones that is on no page in effect: the
/// switched-off items of a page are on it ([`Page::switched_off_items`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(from = "ReadOptions")]
pub struct ModelOptions {
    pub options: Vec<ModelOption>,
    /// The pages of inactive options, with where they go back.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) switched_off_pages: Vec<Parked>,
    /// Content of options that is on no page: its page is gone (`Parked::page`), or the project
    /// holds another state of it (`Parked::page` 0). Kept and reported, never dropped.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) lost: Vec<Parked>,
    /// Read from a file that parked the content in its option ([`crate::options::settle`] puts it on its pages).
    #[serde(skip)]
    pub(crate) parked: Parks,
}

/// Whether options were read from a file of an older version that parked content in them: no
/// part of their value.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Parks(pub(crate) bool);

impl PartialEq for Parks {
    fn eq(&self, _: &Parks) -> bool {
        true
    }
}

/// [`ModelOptions`] as files hold them, those of older versions too: these parked the content of an
/// inactive option in the option.
#[derive(Default, Deserialize)]
#[serde(default)]
struct ReadOptions {
    options: Vec<ReadOption>,
    switched_off_pages: Vec<Parked>,
    lost: Vec<Parked>,
}

#[derive(Deserialize)]
#[serde(default)]
struct ReadOption {
    name: String,
    group: String,
    description: String,
    condition: String,
    active: bool,
    members: BTreeSet<u64>,
    sections: BTreeMap<String, BTreeSet<u64>>,
    parked: Vec<Parked>,
}

impl Default for ReadOption {
    fn default() -> Self {
        let ModelOption { name, group, description, condition, active, members, sections } = ModelOption::default();
        ReadOption { name, group, description, condition, active, members, sections, parked: Vec::new() }
    }
}

impl From<ReadOptions> for ModelOptions {
    fn from(read: ReadOptions) -> ModelOptions {
        let mut out = ModelOptions { lost: read.lost, ..Default::default() };
        let mut held = read.switched_off_pages;
        for ReadOption { name, group, description, condition, active, members, sections, parked } in read.options {
            out.parked.0 |= !parked.is_empty();
            held.extend(parked);
            out.options.push(ModelOption { name, group, description, condition, active, members, sections });
        }
        out.hold(held);
        out
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelOption {
    pub name: String,
    /// The group it is a choice of (roadmap F12.6): at most one option of a group is active. Empty: none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub group: String,
    pub description: String,
    /// Configurator condition (`OPTION=value & …`); empty: switched by hand.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub condition: String,
    pub active: bool,
    /// Ids of the pages and page items that belong to the option.
    pub members: BTreeSet<u64>,
    /// Named parts of the members (roadmap F12.6), each object in one at most; an empty one is not kept.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sections: BTreeMap<String, BTreeSet<u64>>,
}

/// Content of an inactive option that is on no page in effect.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Parked {
    /// Page the item was on; pages: the page before it (0 = the first page).
    pub page: u64,
    /// Position in its list.
    pub index: usize,
    pub item: Item,
    /// Pages: the order of all pages (also switched-off ones) when it was taken out, so that
    /// it goes back between the right pages whatever came back meanwhile. Empty in
    /// files of older versions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<u64>,
}

/// An item of a page that belongs to an inactive option.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SwitchedOff {
    /// Position in its list with the switched-off items in it.
    pub index: usize,
    pub item: Item,
}

/// Content of an inactive option.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Item {
    Page(#[serde(with = "super::structure_refs::pages")] Box<Page>),
    Symbol(Box<SymbolInst>),
    Wire(Box<Wire>),
    Text(TextItem),
    Shape(Shape),
    Dimension(Dimension),
    Image(ImageItem),
    ConnDef(ConnDef),
    CableDef(CableDef),
    Junction(Junction),
    StructureBox(structure::StructureBox),
    MacroBox(macro_box::MacroBox),
    RefDrawing(Box<RefDrawing>),
}

impl Project {
    /// [`crate::options::settle`] of a project just read and of the projects its revisions keep. A revision still
    /// equals the pages it was made of.
    pub(crate) fn settle_options(&mut self) {
        for r in self.revisions.iter_mut().filter(|r| r.project.0.model_options.parked.0) {
            let same = *r.pages.0 == *crate::properties::pages_with_rows(&r.project.0);
            std::sync::Arc::make_mut(&mut r.project.0).settle_options();
            if same {
                r.pages = revision::Snapshot(std::sync::Arc::new(crate::properties::pages_with_rows(&r.project.0).into_owned()));
            }
        }
        crate::options::settle(self);
    }
}
