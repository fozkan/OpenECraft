//! The symbol variants an EPLAN import puts on a part ([`Part::eplan_variants`]) and what the user
//! chose among them ([`EplanChoices`]): the one the part is placed with and those taken away. The
//! choices are kept beside the variants, so that another import brings new graphics and keeps them.
//! The maker's data stays as imported: a drawing of another function type that is made the default
//! is still the one the front view of the panel layout is taken from. Not to be confused with the
//! variants of a part ([`crate::variant`]), which are parts of their own.

use crate::{FunctionTemplate, Part};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::borrow::Cow;
use std::collections::BTreeSet;

/// What the user chose among the symbol variants of a part, by their keys ([`key`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EplanChoices {
    /// The variant placed when none is named; empty: the main function (function type 1).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub default: String,
    /// The variants taken away, which an import does not bring back.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub removed: BTreeSet<String>,
}

impl EplanChoices {
    pub fn is_empty(&self) -> bool {
        self.default.is_empty() && self.removed.is_empty()
    }

    /// These choices with those of an import: the own default wins, what either took away is away.
    pub fn over(&self, imported: &EplanChoices) -> EplanChoices {
        let removed: BTreeSet<String> = self.removed.union(&imported.removed).cloned().collect();
        let default = if self.default.is_empty() { &imported.default } else { &self.default };
        EplanChoices { default: if removed.contains(default) { String::new() } else { default.clone() }, removed }
    }
}

/// What names an entry of [`Part::eplan_variants`]: the key of its symbol; an entry without a symbol
/// (a macro that could not be read) is named by its whole text.
pub fn key(entry: &Value) -> Cow<'_, str> {
    entry["symbol"]["key"].as_str().map_or_else(|| entry.to_string().into(), Cow::Borrowed)
}

fn filled(list: &Value) -> bool {
    list.as_array().is_some_and(|l| !l.is_empty())
}

/// Whether the entry can be placed: a symbol with connection points or graphics, or a window with devices.
pub fn placeable(entry: &Value) -> bool {
    let symbol = &entry["symbol"];
    symbol["key"].is_string() && (filled(&symbol["pins"]) || filled(&symbol["prims"]) || filled(&entry["devices"]))
}

/// Whether the entry can be the symbol of the function `f`: one symbol, no window, with as many connection points.
pub fn fits(entry: &Value, f: &FunctionTemplate) -> bool {
    let points = f.pins.split_whitespace().count();
    placeable(entry) && !filled(&entry["devices"]) && (points == 0 || entry["symbol"]["pins"].as_array().map_or(0, Vec::len) == points)
}

/// An entry of [`Part::eplan_variants`] as the lists show it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Listed<'a> {
    pub key: Cow<'a, str>,
    pub name: &'a str,
    pub description: &'a str,
    /// The number EPLAN gives the representation: 1 multi-line, 2 single-line, 4 overview, 6 panel layout.
    pub function_type: Option<u64>,
    /// Designation of the PLC channel the symbol is.
    pub plc_channel: Option<&'a str>,
    pub default: bool,
    pub placeable: bool,
    pub warnings: Vec<&'a str>,
    /// The placements of the macro that could not be mapped.
    pub unresolved: &'a [Value],
    /// Why the macro has no symbol.
    pub error: Option<&'a str>,
}

/// The symbol variants of the part in their order.
pub fn list(part: &Part) -> Vec<Listed<'_>> {
    let default = part.default_eplan_variant().map(key);
    part.eplan_variants
        .iter()
        .map(|v| {
            let v = v.as_ref();
            let key = key(v);
            Listed {
                default: default.as_ref() == Some(&key),
                key,
                name: v["symbol"]["name"].as_str().unwrap_or_default(),
                description: v["description"].as_str().unwrap_or_default(),
                function_type: v["function_type"].as_u64(),
                plc_channel: v["symbol"]["plc_channel"]["designation"].as_str(),
                placeable: placeable(v),
                warnings: v["warnings"].as_array().into_iter().flatten().filter_map(Value::as_str).collect(),
                unresolved: v["unresolved"].as_array().map_or(&[], Vec::as_slice),
                error: v["error"].as_str(),
            }
        })
        .collect()
}

impl Part {
    /// The symbol variant with the key `key`.
    pub fn eplan_variant(&self, key: &str) -> Option<&Value> {
        self.eplan_variants.iter().map(|v| v.as_ref()).find(|v| v["symbol"]["key"].as_str() == Some(key))
    }

    /// The symbol variant the function `f` names, when it [`fits`] it.
    pub fn function_variant(&self, f: &FunctionTemplate) -> Option<&Value> {
        self.eplan_variant(&f.symbol).filter(|v| fits(v, f))
    }

    /// The function that decides how the part is placed: the marked one, else the first one when it names a
    /// symbol and no symbol variant was made the default. Without one the part is placed by its symbol variants,
    /// then by the first function that has a symbol.
    pub fn chosen_function(&self) -> Option<&FunctionTemplate> {
        let first = || self.functions.first().filter(|f| !f.symbol.is_empty() && self.eplan_variant(&self.eplan_choices.default).is_none());
        self.functions.iter().find(|f| f.default).or_else(first)
    }

    /// Marks the function `at` as the one the part is placed with; `None` takes the mark away.
    pub fn set_default_function(&mut self, at: Option<usize>) {
        self.functions.iter_mut().enumerate().for_each(|(i, f)| f.default = Some(i) == at);
    }

    /// The symbol variant the user made the default, when the part (still) has it: the one its chosen function
    /// names, if there is such a function.
    pub fn chosen_eplan_variant(&self) -> Option<&Value> {
        match self.chosen_function() {
            Some(f) => self.function_variant(f),
            None => self.eplan_variant(&self.eplan_choices.default),
        }
    }

    /// The symbol variant placed when none is named: the chosen one, else of the main functions
    /// (function type 1) the first PLC channel, the first with connection points, the first drawn or
    /// the first window with devices. None when a function is chosen that names another symbol.
    pub fn default_eplan_variant(&self) -> Option<&Value> {
        if self.chosen_function().is_some() {
            return self.chosen_eplan_variant();
        }
        let main = self.eplan_variants.iter().map(|v| v.as_ref()).filter(|v| v["function_type"].as_u64() == Some(1));
        self.chosen_eplan_variant().or_else(|| first_placed(main.clone())).or_else(|| main.clone().find(|v| placeable(v)))
    }

    /// Makes the symbol variant `variant` the one the part is placed with, in place of a marked function; false
    /// when the part has none of that key that can be placed.
    pub fn set_default_eplan_variant(&mut self, variant: &str) -> bool {
        let found = self.eplan_variants.iter().any(|v| key(v) == variant && placeable(v));
        if found {
            self.eplan_choices.default = variant.to_string();
            self.set_default_function(None);
        }
        found
    }

    /// Takes the symbol variant `variant` away for good; false when the part has none of that key.
    pub fn remove_eplan_variant(&mut self, variant: &str) -> bool {
        let found = self.eplan_variants.iter().any(|v| key(v) == variant);
        if found {
            self.eplan_choices.removed.insert(variant.to_string());
            if self.eplan_choices.default == variant {
                self.eplan_choices.default.clear();
            }
            self.drop_removed_eplan_variants();
        }
        found
    }

    /// Takes the choices of `known`, the record this part replaces, over its own ones: among the symbol
    /// variants, and the symbols and the mark of the functions both have (kind and connection points).
    pub fn keep_eplan_choices(&mut self, known: &Part) {
        self.eplan_choices = known.eplan_choices.over(&self.eplan_choices);
        self.drop_removed_eplan_variants();
        let mut marked = None;
        for (i, f) in self.functions.iter_mut().enumerate() {
            let same = |k: &&FunctionTemplate| (k.kind, &k.pins) == (f.kind, &f.pins);
            let Some(k) = known.functions.get(i).filter(same).or_else(|| known.functions.iter().find(same)) else { continue };
            if !k.symbol.is_empty() {
                f.symbol.clone_from(&k.symbol);
            }
            marked = marked.or(k.default.then_some(i));
        }
        if marked.is_some() {
            self.set_default_function(marked);
        }
    }

    /// Leaves out the symbol variants that were taken away, after others came to the part.
    pub fn drop_removed_eplan_variants(&mut self) {
        let removed = &self.eplan_choices.removed;
        if !removed.is_empty() {
            self.eplan_variants.retain(|v| !removed.contains(key(v).as_ref()));
        }
    }
}

/// Of `variants` without devices of their own the first PLC channel, else the first with connection
/// points, else the first with graphics.
pub fn first_placed<'a>(variants: impl Iterator<Item = &'a Value> + Clone) -> Option<&'a Value> {
    let mut variants = variants.filter(|v| !filled(&v["devices"]));
    variants
        .clone()
        .find(|v| !v["symbol"]["plc_channel"].is_null())
        .or_else(|| variants.clone().find(|v| filled(&v["symbol"]["pins"])))
        .or_else(|| variants.find(|v| filled(&v["symbol"]["prims"])))
}

#[cfg(test)]
mod tests;
