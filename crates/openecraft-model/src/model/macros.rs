//! A macro: a reusable part of a circuit with its variants, and what makes it a component class
//! ([`super::macro_class`]). The project keeps those with parameters it uses
//! ([`super::Project::component_classes`], roadmap 2.49); the functions on it are in `crate::macros`
//! and `crate::macro_class` of `openecraft-design`.

use super::macro_class::{Binding, Children, Combination, Component, Parameter};
use super::ops::Clip;
use super::{Page, PageKind};
use openecraft_i18n::tr_fmt;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MacroKind {
    #[default]
    Window,
    Page,
    /// Several pages ([`MacroPage`]). A kind of its own, so that a build that knows one page alone refuses the file
    /// instead of dropping the others.
    Pages,
}

/// Named values for the placeholders of a macro (e.g. "Pump 1.5 kW").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ValueSet {
    pub name: String,
    pub values: BTreeMap<String, String>,
}

/// A further page of a macro of several pages. The project data of its items (devices, cables, parts, symbol definitions,
/// strips, plugs, PLC cards) is in the drawing of the first page, as each is there only once.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MacroPage {
    pub clip: Clip,
    /// Description of the inserted page.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub page_description: String,
    /// Representation type of `clip` (empty: [`MULTI_LINE`]).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub representation: String,
}

/// A further variant of a macro.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MacroVariant {
    pub name: String,
    pub description: String,
    pub clip: Clip,
    pub page_description: String,
    /// Its pages after the first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<MacroPage>,
    /// The items its bindings and the other variants know by key ([`super::macro_class`]).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub children: Children,
}

/// Name of the variant a macro holds in its own items when none is given.
pub const FIRST_VARIANT: &str = "A";

/// The representation type of a macro's own items when it names none.
pub const MULTI_LINE: &str = "multi_line";
pub const SINGLE_LINE: &str = "single_line";
pub const PANEL_2D: &str = "panel_2d";
pub const PREPLANNING: &str = "preplanning";
/// The representation types a macro can hold (roadmap 4.2), keys of `openecraft_model::representation`.
pub const REPRESENTATIONS: [&str; 4] = [MULTI_LINE, SINGLE_LINE, PANEL_2D, PREPLANNING];

/// A further representation type of a macro (roadmap 4.2): what placing it draws on another
/// kind of page. The further types belong to the macro, for every variant.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MacroRepresentation {
    /// Key of the representation type ([`REPRESENTATIONS`]).
    pub kind: String,
    /// Items of a page: multi-line and single-line.
    #[serde(skip_serializing_if = "Clip::is_empty")]
    pub clip: Clip,
    /// Items of the panel layout.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panel: Option<super::panel::PanelMacro>,
    /// Planned devices of a pre-planning segment.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub planned: Vec<super::preplanning::PlannedDevice>,
}

impl MacroRepresentation {
    pub fn is_empty(&self) -> bool {
        self.clip.is_empty() && self.panel.as_ref().is_none_or(|p| p.items.is_empty()) && self.planned.is_empty()
    }
}

/// The representation type a macro draws on `page`: the panel layout on a mounting layout,
/// single-line on an overview page, multi-line on every other.
pub fn page_representation(page: &Page) -> &'static str {
    match page.kind {
        PageKind::Mounting(_) => PANEL_2D,
        PageKind::Overview => SINGLE_LINE,
        _ => MULTI_LINE,
    }
}

/// Which release of a macro it is and where it comes from, as entered; a macro box holds that of the macro it was placed
/// from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MacroData {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub version: String,
    /// The project the macro was made in.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub source_project: String,
    /// Where its content comes from, such as a drawing number or a data sheet.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reference: String,
}

impl MacroData {
    pub fn is_empty(&self) -> bool {
        *self == MacroData::default()
    }

    /// Its fields by the names the file and the commands have for them.
    pub fn fields_mut(&mut self) -> [(&'static str, &mut String); 3] {
        [("version", &mut self.version), ("source_project", &mut self.source_project), ("reference", &mut self.reference)]
    }

    /// Whether both state a version and not the same one.
    pub fn other_version(&self, other: &MacroData) -> bool {
        let (a, b) = (self.version.trim(), other.version.trim());
        !a.is_empty() && !b.is_empty() && a != b
    }

    /// Takes from `other` what is not stated here.
    pub fn fill(&mut self, mut other: MacroData) {
        for ((_, to), (_, from)) in self.fields_mut().into_iter().zip(other.fields_mut()) {
            if to.is_empty() {
                std::mem::swap(to, from);
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Macro {
    pub name: String,
    pub category: String,
    /// Item number of its own (roadmap 3.7); empty: the one derived from the category and the name.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub number: String,
    pub description: String,
    #[serde(skip_serializing_if = "MacroData::is_empty")]
    pub data: MacroData,
    pub kind: MacroKind,
    pub clip: Clip,
    /// Page macros: description of the inserted page.
    pub page_description: String,
    /// The pages after the first, which `clip` holds.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<MacroPage>,
    /// Named values for its placeholders and parameters: the presets of the macro.
    pub value_sets: Vec<ValueSet>,
    /// What can be chosen when it is inserted ([`super::macro_class`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<Parameter>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bindings: Vec<Binding>,
    /// The values that can be inserted together; empty: all.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub combinations: Vec<Combination>,
    /// The macros it contains, in their order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<Component>,
    /// The items of `clip` its bindings and the other variants know by key.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub children: Children,
    /// The variant asked for of a macro with parameters ([`Macro::with_variant`]).
    #[serde(skip)]
    pub wanted: String,
    /// The further representation type asked for of a macro with parameters
    /// ([`Macro::as_representation`]).
    #[serde(skip)]
    pub shown: String,
    /// Name of the variant held in `clip` (empty: [`FIRST_VARIANT`]).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub variant: String,
    /// The other variants.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<MacroVariant>,
    /// User defined property definitions the values of the clip use.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<super::properties::PropDef>,
    /// Inserting it draws the automatic connections of its items (EPLAN window macros
    /// hold no wires).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub autoconnect: bool,
    /// Representation type of `clip` (empty: [`MULTI_LINE`]).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub representation: String,
    /// Its further representation types, one per type.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub representations: Vec<MacroRepresentation>,
}

impl Macro {
    /// Whether the macro has parameters, bindings, combinations or components; one without is inserted as its items are.
    pub fn is_class(&self) -> bool {
        !self.parameters.is_empty() || !self.bindings.is_empty() || !self.combinations.is_empty() || !self.components.is_empty()
    }

    /// Whether it is inserted as pages of its own, one or several.
    pub fn is_page(&self) -> bool {
        self.kind != MacroKind::Window
    }

    /// Its kind by the name the commands have for it.
    pub fn kind_key(&self) -> &'static str {
        match self.kind {
            MacroKind::Window => "window",
            MacroKind::Page => "page",
            MacroKind::Pages => "pages",
        }
    }

    /// Refuses a macro of several pages where one drawing is needed.
    pub fn one_drawing(&self) -> Result<(), String> {
        if self.kind == MacroKind::Pages { Err(tr_fmt!("The macro {} holds several pages: it can only be inserted as pages", self.name)) } else { Ok(()) }
    }

    /// Sets the pages after the first of the variant `name`.
    pub fn set_pages(&mut self, name: &str, pages: Vec<MacroPage>) {
        if name == self.main_variant() {
            self.pages = pages;
        } else if let Some(v) = self.variants.iter_mut().find(|v| v.name == name) {
            v.pages = pages;
        }
        self.settle_kind();
    }

    /// Makes the kind say whether a variant has several pages.
    pub fn settle_kind(&mut self) {
        if !self.pages.is_empty() || self.variants.iter().any(|v| !v.pages.is_empty()) {
            self.kind = MacroKind::Pages;
        } else if self.kind == MacroKind::Pages {
            self.kind = MacroKind::Page;
        }
    }

    /// Every drawing of it: its own, those of its variants and its further representation types, each with its further pages.
    pub fn clips(&self) -> impl Iterator<Item = &Clip> {
        let variants = self.variants.iter().flat_map(|v| std::iter::once(&v.clip).chain(v.pages.iter().map(|p| &p.clip)));
        std::iter::once(&self.clip).chain(self.pages.iter().map(|p| &p.clip)).chain(variants).chain(self.representations.iter().map(|r| &r.clip))
    }

    /// [`Macro::clips`] to change.
    pub fn clips_mut(&mut self) -> impl Iterator<Item = &mut Clip> {
        let variants = self.variants.iter_mut().flat_map(|v| std::iter::once(&mut v.clip).chain(v.pages.iter_mut().map(|p| &mut p.clip)));
        std::iter::once(&mut self.clip).chain(self.pages.iter_mut().map(|p| &mut p.clip)).chain(variants).chain(self.representations.iter_mut().map(|r| &mut r.clip))
    }

    /// Key of the representation type of the macro's own items, or of the one asked for
    /// ([`Macro::as_representation`]).
    pub fn representation_key(&self) -> &str {
        if !self.shown.is_empty() { &self.shown } else if self.representation.is_empty() { MULTI_LINE } else { &self.representation }
    }

    /// The representation types the macro holds, its own first.
    pub fn representation_keys(&self) -> Vec<&str> {
        std::iter::once(self.representation_key()).chain(self.representations.iter().map(|r| r.kind.as_str())).collect()
    }

    /// The macro drawing the representation type `key` on a page: its own items or those of
    /// the further type; `None` if it holds no items of a page of that type. A macro with
    /// parameters stays whole and is placed as that type (`MacroClassExt::placed`).
    pub fn as_representation(&self, key: &str) -> Option<Macro> {
        if key == self.representation_key() {
            return Some(self.clone());
        }
        let r = self.representations.iter().find(|r| r.kind == key && !r.clip.is_empty())?;
        if self.is_class() {
            return Some(Macro { shown: key.to_string(), ..self.clone() });
        }
        Some(Macro { clip: r.clip.clone(), representation: key.to_string(), ..self.clone() })
    }

    /// The macro as it is placed on `page` ([`page_representation`]): the items of the type of
    /// the page, else its own, as a macro without further types is placed on every page.
    pub fn for_page(&self, page: &Page) -> Macro {
        self.as_representation(page_representation(page)).unwrap_or_else(|| self.clone())
    }

    /// The drawing of the further representation type asked for ([`Macro::as_representation`]).
    pub fn further(&self) -> Option<&Clip> {
        self.representations.iter().find(|r| r.kind == self.shown).map(|r| &r.clip)
    }

    /// Name of the variant held in the macro's own items.
    pub fn main_variant(&self) -> &str {
        if self.variant.is_empty() { FIRST_VARIANT } else { &self.variant }
    }

    /// All variant names, the macro's own first.
    pub fn variant_names(&self) -> Vec<String> {
        std::iter::once(self.main_variant().to_string()).chain(self.variants.iter().map(|v| v.name.clone())).collect()
    }

    /// The macro as variant `name` (its items, page and variant description); `None`
    /// if there is no such variant. An empty name is the macro's own variant. A macro with
    /// parameters stays whole and takes the variant when no value names one
    /// (`MacroClassExt::placed`); an empty name leaves it open.
    pub fn with_variant(&self, name: &str) -> Option<Macro> {
        if self.is_class() {
            let there = name.is_empty() || self.variant_names().iter().any(|v| v == name);
            return there.then(|| Macro { wanted: name.to_string(), ..self.clone() });
        }
        self.drawn(name)
    }

    /// The macro with the items, page and description of its variant `name` alone, to show or insert them.
    pub fn drawn(&self, name: &str) -> Option<Macro> {
        if name.is_empty() || name == self.main_variant() {
            return Some(Macro { variants: Vec::new(), ..self.clone() });
        }
        let v = self.variants.iter().find(|v| v.name == name)?;
        Some(Macro {
            clip: v.clip.clone(),
            page_description: v.page_description.clone(),
            pages: v.pages.clone(),
            description: if v.description.is_empty() { self.description.clone() } else { v.description.clone() },
            variant: v.name.clone(),
            children: v.children.clone(),
            variants: Vec::new(),
            ..self.clone()
        })
    }

    /// Removes a further variant (the macro's own variant stays).
    pub fn remove_variant(&mut self, name: &str) -> bool {
        let n = self.variants.len();
        self.variants.retain(|v| v.name != name);
        self.settle_kind();
        n != self.variants.len()
    }

    /// Number of symbols / wires / texts and graphics, on all its pages.
    pub fn summary(&self) -> String {
        let count = |n: fn(&Clip) -> usize| n(&self.clip) + self.pages.iter().map(|p| n(&p.clip)).sum::<usize>();
        let counts = tr_fmt!("{} symbols, {} wires, {} texts / graphics", count(|c| c.symbols.len()), count(|c| c.wires.len()), count(|c| c.texts.len() + c.shapes.len()));
        if self.pages.is_empty() { counts } else { format!("{}: {counts}", tr_fmt!("{} pages", self.pages.len() + 1)) }
    }
}
