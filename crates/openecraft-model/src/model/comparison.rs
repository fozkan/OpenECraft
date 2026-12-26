//! Comparison schemes (plan 2.25 PR 2, `docs/architecture/queries.md`, "Comparison"): how the objects of two projects
//! that share no history pair, and what of a pair is compared. Here is only the data; the pairing is
//! `openecraft_core::compare::matching`.

use serde::{Deserialize, Serialize};

/// The name of the scheme every project has.
pub const STANDARD: &str = "standard";

/// A kind of object a scheme pairs, in the order they are paired: the later ones can pair within the earlier ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Compared {
    Page,
    Device,
    /// A placed function: a symbol, also a terminal or a PLC connection point.
    Function,
    Cable,
    Part,
}

impl Compared {
    /// Whether its objects lie in one of another kind: a device on the page of its main function, a function in its
    /// device.
    pub fn has_parent(self) -> bool {
        matches!(self, Compared::Device | Compared::Function)
    }
}

/// How the objects of two projects pair and what is compared.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ComparisonScheme {
    pub name: String,
    /// One rule per kind of object; a kind without one is not compared.
    pub kinds: Vec<KindRule>,
    /// Whether the project settings are compared, by section.
    pub settings: bool,
}

/// What a scheme says about a kind of object.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KindRule {
    pub kind: Compared,
    /// The matching keys, tried in order; each pairs what the ones before left.
    pub keys: Vec<MatchKey>,
    /// The keys of the properties compared.
    #[serde(default)]
    pub properties: Vec<String>,
    /// Whether an object only one side has counts as a change.
    #[serde(default = "yes")]
    pub added_removed: bool,
}

/// A matching key: a format of the format language, evaluated for each object. An empty value pairs nothing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MatchKey {
    pub format: String,
    /// Pairs only objects whose parents ([`Compared::has_parent`]) are a pair.
    #[serde(default)]
    pub within: bool,
}

fn yes() -> bool {
    true
}

impl ComparisonScheme {
    /// The shipped scheme: pages by full name or name and their type, devices by tag, functions within their device by
    /// designation, then by symbol and pins, then by symbol, cables by tag, parts by number.
    pub fn standard() -> ComparisonScheme {
        let rule = |kind, within, keys: &[&str], properties: &[&str]| KindRule {
            kind,
            keys: keys.iter().map(|k| MatchKey { format: k.to_string(), within }).collect(),
            properties: properties.iter().map(|p| p.to_string()).collect(),
            added_removed: true,
        };
        ComparisonScheme {
            name: STANDARD.into(),
            kinds: vec![
                rule(
                    Compared::Page,
                    false,
                    &["page.full_name & \"|\" & page.type", "page.name & \"|\" & page.type"],
                    &["page.name", "page.description", "page.type", "page.designation"],
                ),
                rule(Compared::Device, false, &["device.tag"], &["device.tag", "device.description", "device.function_text", "device.parts"]),
                rule(
                    Compared::Function,
                    true,
                    &["function.label", "function.symbol_key & \"|\" & function.pins", "function.symbol_key"],
                    &["function.label", "function.function_text", "function.symbol_key", "function.pins", "function.part_number"],
                ),
                rule(Compared::Cable, false, &["cable.tag"], &["cable.type", "cable.description", "cable.core_count", "cable.cross_section", "cable.length", "cable.part"]),
                rule(Compared::Part, false, &["part.number"], &["part.description", "part.manufacturer", "part.type_number", "part.order_number"]),
            ],
            settings: true,
        }
    }
}
