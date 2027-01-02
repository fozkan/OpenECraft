//! Data of `crate::properties` that the project file holds (see `docs/architecture.md`).


use super::functions::FunctionDef;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Property values of an object, keyed by property key (with index).
pub type Values = BTreeMap<String, String>;

/// Whether property definitions a macro carries are taken over into a project that
/// lacks them when the macro is inserted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AcceptProperties {
    /// The editor asks; the command line and MCP take them over.
    #[default]
    Ask,
    Always,
    Never,
}

impl AcceptProperties {
    pub const ALL: [AcceptProperties; 3] = [AcceptProperties::Ask, AcceptProperties::Always, AcceptProperties::Never];

    /// Name in settings and on the command line.
    pub fn key(self) -> &'static str {
        match self {
            AcceptProperties::Ask => "ask",
            AcceptProperties::Always => "always",
            AcceptProperties::Never => "never",
        }
    }

    pub fn from_key(key: &str) -> Option<AcceptProperties> {
        AcceptProperties::ALL.into_iter().find(|a| a.key() == key.trim())
    }

    pub fn is_default(&self) -> bool {
        *self == AcceptProperties::Ask
    }
}

/// User defined properties, function definitions and placement schemes of a
/// project; also the format of a property library file shared between projects.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Library {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<PropDef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub functions: Vec<FunctionDef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub schemes: Vec<super::props::Scheme>,
    /// The scheme a symbol variant (library key) gets when it is placed without one.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub symbol_schemes: std::collections::BTreeMap<String, String>,
    /// Values set for the whole project by value key: the level of the resolution chain
    /// between the part and the definition's own default (`Origin::Project`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub project_defaults: Values,
    /// The global replacement tables of the formats (`replace(value, "name")`): the library's,
    /// so they travel with the property library file (export and import).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub replacements: Vec<ReplacementTable>,
    /// The replacement tables of this project alone, asked before the global ones; like
    /// `project_defaults` they stay out of the library file.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub project_replacements: Vec<ReplacementTable>,
}

/// A table that maps values to other texts, such as `PE` to `green-yellow`, for the
/// function `replace` of the format language (`block_format::tables`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ReplacementTable {
    pub name: String,
    pub entries: Vec<Replacement>,
    /// A value the table does not list is asked of the global table of the same name
    /// (the next level) instead of staying as it is. Only a project table has a next level.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub fallback: bool,
}

/// One entry of a replacement table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Replacement {
    /// The value that is replaced.
    pub value: String,
    /// The text that replaces it.
    pub text: String,
}

/// Definition of a property.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PropDef {
    /// Permanent identity; 0 = not assigned yet (files before format 3).
    #[serde(skip_serializing_if = "PropId::is_none")]
    pub id: PropId,
    pub key: String,
    /// English name of a built-in property, the name of a user defined one.
    pub name: String,
    pub class: ObjectClass,
    pub group: Group,
    #[serde(rename = "type")]
    pub ty: DataType,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub unit: String,
    /// Values of a selection list.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    /// Number of indices (`key[1]` … `key[n]`); 0 = a single value.
    #[serde(skip_serializing_if = "crate::model::is_zero")]
    pub indices: u16,
    /// Value while none is set.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub default: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Object classes the property applies to; empty = `class` alone.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<ObjectClass>,
    /// Unit group key of `crate::units` (`UnitGroup::key`): quantities are parsed in it and stored in SI.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub unit_group: String,
    /// Name shown instead of `name` while not empty.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub display_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<Bounds>,
    /// Regular expression a value has to match.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pattern: String,
    #[serde(skip_serializing_if = "Protection::is_none")]
    pub protection: Protection,
    /// Levels at which a value may be set, keys of `properties::OverrideLevel`
    /// (`project`, `function`, `object`); empty = every level.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub override_levels: Vec<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub deprecated: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub inherit_from_region: bool,
    /// Values are texts of the project in its source language, translated by the dictionary
    /// (`crate::translation`): in the missing-word query and in output of another language.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub translate: bool,
    #[serde(skip)]
    pub builtin: bool,
    /// The format that computes the value of a block property (roadmap 2.7); empty = a
    /// stored property.
    #[serde(skip_serializing_if = "FormatDef::is_empty")]
    pub format: FormatDef,
    /// Computed or taken from the model, cannot be changed.
    #[serde(skip)]
    pub read_only: bool,
    /// Taken from a field of the model, which is changed instead of a stored value.
    #[serde(skip)]
    pub field: bool,
    /// Property of the same object read while no value is set.
    #[serde(skip)]
    pub fallback: String,
    /// A setting of the project, resolved through the outer levels as well (`crate::settings`).
    #[serde(skip)]
    pub setting: bool,
    /// Fields this version does not know, kept as they were read.
    #[serde(flatten, skip_serializing_if = "crate::model::extra::Extra::is_empty")]
    pub extra: crate::model::extra::Extra,
}

impl PropDef {
    /// Whether its values are project texts, which the display languages translate: the built-in texts the
    /// dictionary collects and those with the Translate flag, never a designation.
    pub fn is_project_text(&self) -> bool {
        const TEXTS: [&str; 11] = [
            "project.description",
            "part.description",
            "part.note",
            "page.description",
            "device.description",
            "device.function_text",
            "device.shown_function_text",
            "function.function_text",
            "function.automatic_text",
            "function.io_description",
            "cable.description",
        ];
        self.translate || TEXTS.contains(&self.key.as_str())
    }

    /// Whether its values are texts of a part, which has them per language itself (`crate::parts::shown`).
    pub fn is_part_text(&self) -> bool {
        matches!(self.key.as_str(), "part.description" | "part.note")
    }
}

/// The format of a block property: its text in the format language and the properties
/// its names are bound to, so that renaming a property keeps the format's meaning
/// (`block_format`). Plain data: the model does not know the language.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FormatDef {
    /// Version of the language the text was written for (`format_lang::LANGUAGE_VERSION`).
    pub version: u32,
    pub text: String,
    /// The names of the text that stand for a property, by byte range.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bindings: Vec<Binding>,
}

impl FormatDef {
    /// No format: the property is stored.
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }
}

/// A name in the text of a format (`start..end`, bytes) and the property it stands for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    pub start: usize,
    pub end: usize,
    pub id: PropId,
}

/// Permanent identity of a property definition: an object id ([`crate::objectid`]),
/// written `"client.counter"`. 0 = none; the built-in properties are counters 1 to
/// [`PropId::FIRST_CUSTOM`] of client 0 (fixed, in the order of `properties::builtin`); a
/// custom one has the number of the client that defined it and a counter from
/// [`PropId::FIRST_CUSTOM`] on, the next after the highest of that client.
///
/// Files before format 2026.12.21 wrote it as a number (`u32`): the built-in ones as they
/// are, a custom one as `(client + 1) << 16` plus its place; a number is read that way
/// ([`PropId::from_legacy`]), so the same old file always gives the same ids.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PropId(pub u64);

impl PropId {
    /// The first counter of a custom property; those below are kept for the built-in ones.
    pub const FIRST_CUSTOM: u64 = 1 << 16;

    /// The id of the `counter`-th property of `client`.
    pub fn make(client: u16, counter: u64) -> PropId {
        PropId(crate::objectid::make(client, counter))
    }

    /// The id a file before format 2026.12.21 wrote as the number `n`.
    pub fn from_legacy(n: u32) -> PropId {
        match n >> 16 {
            0 => PropId(u64::from(n)),
            c => PropId::make((c - 1) as u16, Self::FIRST_CUSTOM + u64::from(n & 0xffff)),
        }
    }

    pub fn is_none(&self) -> bool {
        self.0 == 0
    }

    pub fn is_builtin(&self) -> bool {
        self.0 != 0 && self.0 < Self::FIRST_CUSTOM
    }

    /// The client that defined a custom property.
    pub fn client(&self) -> u16 {
        crate::objectid::client_of(self.0)
    }

    pub fn counter(&self) -> u64 {
        crate::objectid::counter_of(self.0)
    }

    /// The text `client.counter` in `buf`, without the formatting machinery: every value row
    /// writes one.
    fn text(self, buf: &mut [u8; 26]) -> &str {
        let mut at = buf.len();
        for (i, mut n) in [u64::from(self.client()), self.counter()].into_iter().rev().enumerate() {
            if i == 1 {
                at -= 1;
                buf[at] = b'.';
            }
            loop {
                at -= 1;
                buf[at] = b'0' + (n % 10) as u8;
                n /= 10;
                if n == 0 {
                    break;
                }
            }
        }
        std::str::from_utf8(&buf[at..]).expect("digits")
    }

    /// Reads `"client.counter"`, also an id given as its whole number ([`PropId::from_number`]).
    pub fn parse(text: &str) -> Option<PropId> {
        let text = text.trim();
        match text.split_once('.') {
            Some((client, counter)) => {
                let counter: u64 = counter.parse().ok()?;
                (counter <= crate::objectid::COUNTER_MAX).then_some(PropId::make(client.parse().ok()?, counter))
            }
            None => text.parse().ok().map(PropId::from_number),
        }
    }

    /// An id given as a whole number (the plugin API): one that fits in 32 bits as the
    /// builds of 0.1.7 numbered it ([`PropId::from_legacy`]; a built-in one and one of
    /// client 0 keep their number), a larger one as it is.
    pub fn from_number(n: u64) -> PropId {
        u32::try_from(n).map_or(PropId(n), PropId::from_legacy)
    }
}

impl std::fmt::Display for PropId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.text(&mut [0; 26]))
    }
}

impl Serialize for PropId {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.text(&mut [0; 26]))
    }
}

impl<'de> Deserialize<'de> for PropId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<PropId, D::Error> {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = PropId;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a property id")
            }
            fn visit_u64<E: serde::de::Error>(self, n: u64) -> Result<PropId, E> {
                u32::try_from(n).map(PropId::from_legacy).map_err(|_| E::custom("property id out of range"))
            }
            fn visit_i64<E: serde::de::Error>(self, n: i64) -> Result<PropId, E> {
                u64::try_from(n).map_err(|_| E::custom("negative property id")).and_then(|n| self.visit_u64(n))
            }
            fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<PropId, E> {
                text.contains('.').then(|| PropId::parse(text)).flatten().ok_or_else(|| E::custom("not a property id"))
            }
        }
        d.deserialize_any(Visitor)
    }
}

/// Limits of a number property.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bounds {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
}

/// Who may change the values of a property.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Protection {
    #[default]
    None,
    ReadOnly,
    Locked,
    #[serde(other)]
    Unknown,
}

impl Protection {
    pub fn is_none(&self) -> bool {
        *self == Protection::None
    }
}

/// Group of properties in the property editor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Group {
    #[default]
    General,
    Customer,
    Structure,
    Commercial,
    Electrical,
    Control,
    Contacts,
    Protection,
    Motor,
    Drive,
    Sensor,
    Signal,
    PowerSupply,
    Plc,
    Mechanical,
    Environment,
    Safety,
    Communication,
    Fluid,
    Process,
    Maintenance,
    Documentation,
    Supplementary,
    /// User defined properties without a group of their own.
    User,
}

/// A type this version does not know (a newer file) is read as `Text`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize)]
pub enum DataType {
    #[default]
    Text,
    MultiLine,
    Integer,
    Real,
    Bool,
    /// One of the definition's choices.
    Choice,
    /// `YYYY-MM-DD`.
    Date,
    /// File name or URL.
    Link,
    /// `YYYY-MM-DDTHH:MM`.
    DateTime,
    /// Text in several languages.
    MultiText,
    /// A number with a unit of `unit_group`.
    Quantity,
}

impl<'de> Deserialize<'de> for DataType {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let name = String::deserialize(d)?;
        Ok(match name.as_str() {
            "MultiLine" => DataType::MultiLine,
            "Integer" => DataType::Integer,
            "Real" | "Decimal" => DataType::Real,
            "Bool" => DataType::Bool,
            "Choice" => DataType::Choice,
            "Date" => DataType::Date,
            "Link" => DataType::Link,
            "DateTime" => DataType::DateTime,
            "MultiText" => DataType::MultiText,
            "Quantity" => DataType::Quantity,
            _ => DataType::Text,
        })
    }
}

/// The kind of object a property belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ObjectClass {
    Project,
    Page,
    #[default]
    Device,
    /// A single function (placed symbol) of a device.
    Function,
    /// Functions that are terminals.
    Terminal,
    /// Functions that are PLC connection points.
    PlcPoint,
    Cable,
    /// Part data (read only; shown for devices through their assigned parts).
    Part,
}

/// Reading and writing the property values of an object by key: a plain map, or the values of a
/// page or a symbol, where the built-in properties the model reads are typed fields
/// ([`PageValues`], [`SymbolValues`]).
pub trait ValueMap {
    /// The text of `key`.
    fn text(&self, key: &str) -> Option<&String>;
    /// Sets the text of `key`; "" is kept as it is, [`ValueMap::take`] removes it.
    fn put_text(&mut self, key: String, value: String);
    /// Removes `key` and gives its text.
    fn take(&mut self, key: &str) -> Option<String>;
    /// All values, sorted by key.
    fn entries(&self) -> Vec<(String, String)>;
}

impl ValueMap for Values {
    fn text(&self, key: &str) -> Option<&String> {
        self.get(key)
    }
    fn put_text(&mut self, key: String, value: String) {
        self.insert(key, value);
    }
    fn take(&mut self, key: &str) -> Option<String> {
        self.remove(key)
    }
    fn entries(&self) -> Vec<(String, String)> {
        self.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    }
}

/// The text of a yes / no field that is set.
fn yes() -> &'static String {
    static YES: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    YES.get_or_init(|| "true".into())
}

/// Writes the values of a typed map as one map sorted by key: its `rest`, with the keys of its
/// fields merged in at their place, as the map they were before.
fn write_merged<'a, S: serde::Serializer>(serializer: S, rest: &'a Values, fields: Vec<(std::borrow::Cow<'a, str>, &'a str)>) -> Result<S::Ok, S::Error> {
    if fields.is_empty() {
        return rest.serialize(serializer);
    }
    serializer.collect_map(merged(rest, fields))
}

/// The values of a typed map sorted by key: its `rest` with the keys of its fields merged in.
/// Without fields nothing is collected.
fn merged<'a>(rest: &'a Values, mut fields: Vec<(std::borrow::Cow<'a, str>, &'a str)>) -> impl Iterator<Item = (std::borrow::Cow<'a, str>, &'a str)> + 'a {
    fields.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    let mut fields = fields.into_iter().peekable();
    let mut rest = rest.iter().peekable();
    std::iter::from_fn(move || match (fields.peek(), rest.peek()) {
        (Some((f, _)), Some((r, _))) if r.as_str() < f.as_ref() => rest.next().map(|(k, v)| (std::borrow::Cow::Borrowed(k.as_str()), v.as_str())),
        (Some(_), _) => fields.next(),
        (None, _) => rest.next().map(|(k, v)| (std::borrow::Cow::Borrowed(k.as_str()), v.as_str())),
    })
}

/// The property values of a page. The wiring flags the netlist reads without the project are
/// fields; a flag is set only by the text "true", any other text stays in the map as it was.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageValues {
    explicit_wire_junctions: bool,
    use_drawn_wire_targets: bool,
    cable_per_connection: bool,
    rest: Values,
}

impl PageValues {
    /// `page.explicit_wire_junctions`
    pub fn explicit_wire_junctions(&self) -> bool {
        self.explicit_wire_junctions
    }

    /// `page.use_drawn_wire_targets`
    pub fn use_drawn_wire_targets(&self) -> bool {
        self.use_drawn_wire_targets
    }

    /// `page.cable_per_connection`
    pub fn cable_per_connection(&self) -> bool {
        self.cable_per_connection
    }

    pub fn set_explicit_wire_junctions(&mut self, on: bool) {
        self.set_flag(Self::FLAGS[0], on);
    }

    pub fn set_use_drawn_wire_targets(&mut self, on: bool) {
        self.set_flag(Self::FLAGS[1], on);
    }

    pub fn set_cable_per_connection(&mut self, on: bool) {
        self.set_flag(Self::FLAGS[2], on);
    }

    fn set_flag(&mut self, key: &str, on: bool) {
        if on {
            self.insert(key.to_string(), "true".into());
        } else {
            self.remove(key);
        }
    }

    const FLAGS: [&'static str; 3] = ["page.explicit_wire_junctions", "page.use_drawn_wire_targets", "page.cable_per_connection"];

    fn flag_mut(&mut self, key: &str) -> Option<&mut bool> {
        match key {
            "page.explicit_wire_junctions" => Some(&mut self.explicit_wire_junctions),
            "page.use_drawn_wire_targets" => Some(&mut self.use_drawn_wire_targets),
            "page.cable_per_connection" => Some(&mut self.cable_per_connection),
            _ => None,
        }
    }

    fn flags(&self) -> [bool; 3] {
        [self.explicit_wire_junctions, self.use_drawn_wire_targets, self.cable_per_connection]
    }

    pub fn get(&self, key: &str) -> Option<&String> {
        match Self::FLAGS.iter().position(|k| *k == key) {
            Some(i) if self.flags()[i] => Some(yes()),
            _ => self.rest.get(key),
        }
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn insert(&mut self, key: String, value: String) -> Option<String> {
        let before = self.remove(&key);
        match self.flag_mut(&key) {
            Some(flag) if value == "true" => *flag = true,
            _ => {
                self.rest.insert(key, value);
            }
        }
        before
    }

    pub fn remove(&mut self, key: &str) -> Option<String> {
        match self.flag_mut(key) {
            Some(flag) if *flag => {
                *flag = false;
                Some(yes().clone())
            }
            _ => self.rest.remove(key),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.rest.is_empty() && !self.flags().contains(&true)
    }

    pub fn len(&self) -> usize {
        self.rest.len() + self.flags().iter().filter(|f| **f).count()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Sets every value of `values` ([`Self::insert`]).
    pub fn extend(&mut self, values: impl IntoIterator<Item = (String, String)>) {
        values.into_iter().for_each(|(k, v)| {
            self.insert(k, v);
        });
    }

    /// Keeps the values `keep` takes.
    pub fn retain(&mut self, keep: impl FnMut(&String, &mut String) -> bool) {
        self.edit(|map| map.retain(keep));
    }

    /// Changes the values as one map ([`Self::to_map`]); the fields take their keys back after.
    pub fn edit<R>(&mut self, f: impl FnOnce(&mut Values) -> R) -> R {
        let mut map = if self.len() == self.rest.len() { std::mem::take(&mut self.rest) } else { self.to_map() };
        let r = f(&mut map);
        *self = Self::from(map);
        r
    }

    /// Sets `key` unless it has a value.
    pub fn insert_missing(&mut self, key: String, value: String) {
        if !self.contains_key(&key) {
            self.insert(key, value);
        }
    }

    /// The values of the keys that are no field.
    pub fn rest(&self) -> &Values {
        &self.rest
    }

    fn fields(&self) -> Vec<(std::borrow::Cow<'static, str>, &'static str)> {
        Self::FLAGS.iter().zip(self.flags()).filter(|(_, f)| *f).map(|(k, _)| (std::borrow::Cow::Borrowed(*k), "true")).collect()
    }

    /// All values, sorted by key.
    pub fn iter(&self) -> impl Iterator<Item = (std::borrow::Cow<'_, str>, &str)> + '_ {
        merged(&self.rest, self.fields())
    }

    /// All values as one map.
    pub fn to_map(&self) -> Values {
        self.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }
}

impl From<Values> for PageValues {
    fn from(map: Values) -> PageValues {
        let mut v = PageValues { rest: map, ..PageValues::default() };
        for (i, key) in PageValues::FLAGS.iter().enumerate() {
            if v.rest.get(*key).is_some_and(|t| t == "true") {
                v.rest.remove(*key);
                match i {
                    0 => v.explicit_wire_junctions = true,
                    1 => v.use_drawn_wire_targets = true,
                    _ => v.cable_per_connection = true,
                }
            }
        }
        v
    }
}

impl<const N: usize> From<[(String, String); N]> for PageValues {
    fn from(values: [(String, String); N]) -> PageValues {
        values.into_iter().collect()
    }
}

impl FromIterator<(String, String)> for PageValues {
    fn from_iter<I: IntoIterator<Item = (String, String)>>(iter: I) -> PageValues {
        PageValues::from(iter.into_iter().collect::<Values>())
    }
}

impl std::ops::Index<&str> for PageValues {
    type Output = String;
    fn index(&self, key: &str) -> &String {
        self.get(key).expect("no value of the key")
    }
}

impl ValueMap for PageValues {
    fn text(&self, key: &str) -> Option<&String> {
        self.get(key)
    }
    fn put_text(&mut self, key: String, value: String) {
        self.insert(key, value);
    }
    fn take(&mut self, key: &str) -> Option<String> {
        self.remove(key)
    }
    fn entries(&self) -> Vec<(String, String)> {
        self.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }
}

impl Serialize for PageValues {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        write_merged(serializer, &self.rest, self.fields())
    }
}

impl<'de> Deserialize<'de> for PageValues {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<PageValues, D::Error> {
        Values::deserialize(d).map(PageValues::from)
    }
}

/// The range of the keys of the PLC channels in a sorted map.
const PLC_KEYS: (std::ops::Bound<&str>, std::ops::Bound<&str>) = (std::ops::Bound::Included("function.plc_"), std::ops::Bound::Excluded("function.plc`"));

/// The values of a PLC channel that the views of the channel share (`plc_hw::bindings`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlcField {
    Address,
    Symbol,
    Comment,
    DataType,
}

impl PlcField {
    pub const ALL: [PlcField; 4] = [PlcField::Address, PlcField::Symbol, PlcField::Comment, PlcField::DataType];

    /// The name in the key, `address` of `function.plc_address[1]`.
    pub fn name(self) -> &'static str {
        match self {
            PlcField::Address => "address",
            PlcField::Symbol => "symbol",
            PlcField::Comment => "comment",
            PlcField::DataType => "data_type",
        }
    }

    pub fn from_name(name: &str) -> Option<PlcField> {
        PlcField::ALL.into_iter().find(|f| f.name() == name)
    }

    /// The field and the index (1 to 1024) of a key such as `function.plc_address[3]`, written as
    /// the property writes it (no leading zero).
    pub fn of_key(key: &str) -> Option<(PlcField, u16)> {
        let (field, index) = key.strip_prefix("function.plc_")?.strip_suffix(']')?.split_once('[')?;
        let field = PlcField::from_name(field)?;
        let i = index.parse::<u16>().ok().filter(|i| (1..=1024).contains(i))?;
        (i.to_string() == index).then_some((field, i))
    }

    pub fn key(self, index: u16) -> String {
        format!("function.plc_{}[{index}]", self.name())
    }
}

/// The property values of a placed function. The built-in properties the model reads without the
/// project are fields: its cable, its connection scope, the connection points left free, whether a
/// conductor runs through it in one piece and the values of its PLC channels. A field holds only text that is not empty; an empty text stays in
/// the map as it was.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SymbolValues {
    cable_tag: String,
    connection_scope: String,
    unused_pins: String,
    conductor_passes: String,
    continuous_points: String,
    /// `function.plc_<field>[<index>]` by field and index (1 to 1024).
    plc: BTreeMap<(PlcField, u16), String>,
    rest: Values,
}

impl SymbolValues {
    /// `function.cable`, "" for none.
    pub fn cable(&self) -> &str {
        &self.cable_tag
    }

    /// `function.connection_scope`, "" for none.
    pub fn connection_scope(&self) -> &str {
        &self.connection_scope
    }

    /// `function.unused_pins`, "" for none.
    pub fn unused_pins(&self) -> &str {
        &self.unused_pins
    }

    /// `function.conductor_passes`, "" for none.
    pub fn conductor_passes(&self) -> &str {
        &self.conductor_passes
    }

    /// `function.continuous_points`, "" for none.
    pub fn continuous_points(&self) -> &str {
        &self.continuous_points
    }

    /// Every text, to change in place (a field changed to "" has no value).
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut String> {
        [&mut self.cable_tag, &mut self.connection_scope, &mut self.unused_pins, &mut self.conductor_passes, &mut self.continuous_points].into_iter().filter(|v| !v.is_empty()).chain(self.plc.values_mut()).chain(self.rest.values_mut())
    }

    /// Sets `function.cable`; "" removes it.
    pub fn set_cable(&mut self, tag: &str) {
        self.set_text(Self::TEXTS[0], tag);
    }

    /// Sets `function.unused_pins` (connection point names apart by blanks); "" removes it.
    pub fn set_unused_pins(&mut self, pins: &str) {
        self.set_text(Self::TEXTS[2], pins);
    }

    fn set_text(&mut self, key: &str, text: &str) {
        if text.is_empty() {
            self.remove(key);
        } else {
            self.insert(key.to_string(), text.to_string());
        }
    }

    const TEXTS: [&'static str; 5] = ["function.cable", "function.connection_scope", "function.unused_pins", "function.conductor_passes", "function.continuous_points"];

    fn texts(&self) -> [&String; 5] {
        [&self.cable_tag, &self.connection_scope, &self.unused_pins, &self.conductor_passes, &self.continuous_points]
    }

    fn text_mut(&mut self, key: &str) -> Option<&mut String> {
        match key {
            "function.cable" => Some(&mut self.cable_tag),
            "function.connection_scope" => Some(&mut self.connection_scope),
            "function.unused_pins" => Some(&mut self.unused_pins),
            "function.conductor_passes" => Some(&mut self.conductor_passes),
            "function.continuous_points" => Some(&mut self.continuous_points),
            _ => None,
        }
    }

    /// The value of a PLC channel, `None` when it has none.
    pub fn plc_value(&self, field: PlcField, index: u16) -> Option<&String> {
        self.plc.get(&(field, index)).filter(|v| !v.is_empty())
    }

    pub fn get(&self, key: &str) -> Option<&String> {
        let field = match key {
            "function.cable" => Some(&self.cable_tag),
            "function.connection_scope" => Some(&self.connection_scope),
            "function.unused_pins" => Some(&self.unused_pins),
            "function.conductor_passes" => Some(&self.conductor_passes),
            "function.continuous_points" => Some(&self.continuous_points),
            _ => PlcField::of_key(key).and_then(|k| self.plc.get(&k)),
        };
        field.filter(|v| !v.is_empty()).or_else(|| self.rest.get(key))
    }

    /// The text of a key to change in place; a field only when it is set.
    pub fn get_mut(&mut self, key: &str) -> Option<&mut String> {
        if self.text_mut(key).is_some_and(|v| !v.is_empty()) {
            return self.text_mut(key);
        }
        if let Some(k) = PlcField::of_key(key).filter(|k| self.plc.contains_key(k)) {
            return self.plc.get_mut(&k);
        }
        self.rest.get_mut(key)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn insert(&mut self, key: String, value: String) -> Option<String> {
        let before = self.remove(&key);
        if !value.is_empty() {
            if let Some(field) = self.text_mut(&key) {
                *field = value;
                return before;
            }
            if let Some(k) = PlcField::of_key(&key) {
                self.plc.insert(k, value);
                return before;
            }
        }
        self.rest.insert(key, value);
        before
    }

    pub fn remove(&mut self, key: &str) -> Option<String> {
        if let Some(field) = self.text_mut(key).filter(|v| !v.is_empty()) {
            return Some(std::mem::take(field));
        }
        if let Some(value) = PlcField::of_key(key).and_then(|k| self.plc.remove(&k)) {
            return Some(value);
        }
        self.rest.remove(key)
    }

    pub fn is_empty(&self) -> bool {
        self.rest.is_empty() && self.plc.is_empty() && self.texts().iter().all(|t| t.is_empty())
    }

    pub fn len(&self) -> usize {
        self.rest.len() + self.plc.len() + self.texts().iter().filter(|t| !t.is_empty()).count()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Sets every value of `values` ([`Self::insert`]).
    pub fn extend(&mut self, values: impl IntoIterator<Item = (String, String)>) {
        values.into_iter().for_each(|(k, v)| {
            self.insert(k, v);
        });
    }

    /// Keeps the values `keep` takes.
    pub fn retain(&mut self, keep: impl FnMut(&String, &mut String) -> bool) {
        self.edit(|map| map.retain(keep));
    }

    /// Changes the values as one map ([`Self::to_map`]); the fields take their keys back after.
    pub fn edit<R>(&mut self, f: impl FnOnce(&mut Values) -> R) -> R {
        let mut map = if self.len() == self.rest.len() { std::mem::take(&mut self.rest) } else { self.to_map() };
        let r = f(&mut map);
        *self = Self::from(map);
        r
    }

    /// Sets `key` unless it has a value.
    pub fn insert_missing(&mut self, key: String, value: String) {
        if !self.contains_key(&key) {
            self.insert(key, value);
        }
    }

    /// The values of the keys that are no field.
    pub fn rest(&self) -> &Values {
        &self.rest
    }

    fn fields(&self) -> Vec<(std::borrow::Cow<'static, str>, &str)> {
        let texts = Self::TEXTS.iter().zip(self.texts()).filter(|(_, v)| !v.is_empty()).map(|(k, v)| (std::borrow::Cow::Borrowed(*k), v.as_str()));
        texts.chain(self.plc.iter().filter(|(_, v)| !v.is_empty()).map(|((f, i), v)| (std::borrow::Cow::Owned(f.key(*i)), v.as_str()))).collect()
    }

    /// All values, sorted by key.
    pub fn iter(&self) -> impl Iterator<Item = (std::borrow::Cow<'_, str>, &str)> + '_ {
        merged(&self.rest, self.fields())
    }

    /// All values as one map.
    pub fn to_map(&self) -> Values {
        self.iter().map(|(k, v)| (k.into_owned(), v.to_string())).collect()
    }
}

impl From<Values> for SymbolValues {
    fn from(mut map: Values) -> SymbolValues {
        let mut v = SymbolValues::default();
        for key in SymbolValues::TEXTS {
            if map.get(key).is_some_and(|t| !t.is_empty()) {
                *v.text_mut(key).expect("field") = map.remove(key).unwrap_or_default();
            }
        }
        if map.range::<str, _>(PLC_KEYS).next().is_some() {
            let plc: Vec<String> = map.range::<str, _>(PLC_KEYS).filter(|(k, t)| !t.is_empty() && PlcField::of_key(k).is_some()).map(|(k, _)| k.clone()).collect();
            for key in plc {
                let text = map.remove(&key).unwrap_or_default();
                v.plc.insert(PlcField::of_key(&key).expect("PLC key"), text);
            }
        }
        v.rest = map;
        v
    }
}

impl<const N: usize> From<[(String, String); N]> for SymbolValues {
    fn from(values: [(String, String); N]) -> SymbolValues {
        values.into_iter().collect()
    }
}

impl FromIterator<(String, String)> for SymbolValues {
    fn from_iter<I: IntoIterator<Item = (String, String)>>(iter: I) -> SymbolValues {
        SymbolValues::from(iter.into_iter().collect::<Values>())
    }
}

impl std::ops::Index<&str> for SymbolValues {
    type Output = String;
    fn index(&self, key: &str) -> &String {
        self.get(key).expect("no value of the key")
    }
}

impl ValueMap for SymbolValues {
    fn text(&self, key: &str) -> Option<&String> {
        self.get(key)
    }
    fn put_text(&mut self, key: String, value: String) {
        self.insert(key, value);
    }
    fn take(&mut self, key: &str) -> Option<String> {
        self.remove(key)
    }
    fn entries(&self) -> Vec<(String, String)> {
        self.iter().map(|(k, v)| (k.into_owned(), v.to_string())).collect()
    }
}

impl Serialize for SymbolValues {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        write_merged(serializer, &self.rest, self.fields())
    }
}

impl<'de> Deserialize<'de> for SymbolValues {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<SymbolValues, D::Error> {
        Values::deserialize(d).map(SymbolValues::from)
    }
}

#[cfg(test)]
mod tests;
