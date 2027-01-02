//! The settings of the import of BMEcat catalogs, kept as schemes (roadmap F13.14): which catalogs they are for, the
//! part number a product gets, where its features go, and the product group of its class. The scheme that names the
//! supplier of a catalog is taken by itself, so the next catalog of that supplier is read as the one before.

use crate::classes::{code_key, ClassTree, PartClass, MAX_TEXT};
use crate::{kilograms, length_mm, Part};
use serde::{Deserialize, Serialize};

/// Most rules of a list of a scheme.
pub const MAX_RULES: usize = 2_000;

/// What the pattern of a part number and the one of a value can name in braces.
pub const NUMBER_PLACES: [&str; 4] = ["prefix", "type", "order", "class"];
pub const VALUE_PLACES: [&str; 3] = ["value", "unit", "feature"];

/// How the products of a catalog become parts. The default reads a catalog as without a scheme.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PartsImportScheme {
    pub name: String,
    /// The suppliers whose catalogs take the scheme by themselves, with `*` and `?`; none: every catalog that no
    /// other scheme names.
    pub suppliers: Vec<String>,
    /// The classification system the class is taken from, by the beginning of its name; empty: ECLASS, else the first
    /// the product has.
    pub system: String,
    /// The class of the products without one of that system.
    pub class: String,
    /// The first part of the part numbers; empty: the one made of the name of the manufacturer.
    pub prefix: String,
    /// The pattern of the part numbers ([`NUMBER_PLACES`]); empty: `{prefix}.{type}`.
    pub number: String,
    pub features: Vec<FeatureRule>,
    pub groups: Vec<GroupRule>,
}

/// Where a feature of a product goes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FeatureRule {
    /// The code or the description of the feature, without regard to case.
    pub feature: String,
    /// A property of the part (`part.width`) or the name of a line of its technical data.
    pub property: String,
    /// What is written ([`VALUE_PLACES`]); empty: `{value} {unit}`.
    pub pattern: String,
}

/// The product group of the parts of a class and the classes below it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupRule {
    /// The code of the class, with `*` and `?`.
    pub class: String,
    pub group: String,
    /// Empty: the subgroup stays.
    pub subgroup: String,
}

/// Why a scheme cannot be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SchemeProblem {
    NoName,
    /// The rule (from 1) without a feature or a property.
    Feature(usize),
    /// The rule (from 1) without a class or a group.
    Group(usize),
    Property(String),
    Placeholder(String),
    TooLarge,
}

type TextField = fn(&mut Part) -> &mut String;
type NumberField = fn(&mut Part) -> &mut f32;
type ReadNumber = fn(&str) -> Option<f32>;

/// The texts of a part a feature can fill. The numbers of a product are left out: the references between the products
/// of a catalog go by them.
const TEXTS: [(&str, TextField); 15] = [
    ("description", |p| &mut p.description),
    ("note", |p| &mut p.note),
    ("identifier", |p| &mut p.identifier),
    ("group", |p| &mut p.group),
    ("subgroup", |p| &mut p.subgroup),
    ("erp_number", |p| &mut p.erp_number),
    ("pdm_number", |p| &mut p.pdm_number),
    ("voltage", |p| &mut p.voltage),
    ("current", |p| &mut p.current),
    ("power", |p| &mut p.power),
    ("certificates", |p| &mut p.certificates),
    ("datasheet", |p| &mut p.datasheet),
    ("mounting", |p| &mut p.mounting),
    ("licence", |p| &mut p.licence),
    ("drive_device_type", |p| &mut p.drive_device_type),
];

/// Its numbers, each with how a value is read: lengths in mm, the weight in kg.
const NUMBERS: [(&str, NumberField, ReadNumber); 4] = [
    ("width", |p| &mut p.width, length_mm),
    ("height", |p| &mut p.height, length_mm),
    ("depth", |p| &mut p.depth, length_mm),
    ("weight", |p| &mut p.weight, kilograms),
];

/// The properties a feature can go to, beside the lines of the technical data.
pub fn properties() -> impl Iterator<Item = &'static str> {
    TEXTS.iter().map(|t| t.0).chain(NUMBERS.iter().map(|n| n.0))
}

/// The field a rule names and whether it names one for sure (`part.`), not perhaps a line of the technical data.
fn field(property: &str) -> (&str, bool) {
    let property = property.trim();
    property.strip_prefix("part.").map_or((property, false), |p| (p, true))
}

/// `pattern` with each `{name}` replaced by what `value` has for it; one it does not know stays as it is.
fn fill<'a>(pattern: &str, value: impl Fn(&str) -> Option<&'a str>) -> String {
    let (mut out, mut rest) = (String::new(), pattern);
    while let Some((before, after)) = rest.split_once('{') {
        out.push_str(before);
        match after.split_once('}').and_then(|(name, after)| Some((value(name)?, after))) {
            Some((text, after)) => {
                out.push_str(text);
                rest = after;
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out + rest
}

/// The first `{name}` of `pattern` that is not in `known`.
fn unknown_place(pattern: &str, known: &[&str]) -> Option<String> {
    pattern.split('{').skip(1).map(|t| t.split_once('}').map_or(t, |(name, _)| name)).find(|name| !known.contains(name)).map(str::to_string)
}

impl PartsImportScheme {
    pub fn problem(&self) -> Option<SchemeProblem> {
        if self.name.trim().is_empty() {
            return Some(SchemeProblem::NoName);
        }
        let features = self.features.iter().flat_map(|f| [&f.feature, &f.property, &f.pattern]);
        let groups = self.groups.iter().flat_map(|g| [&g.class, &g.group, &g.subgroup]);
        let own = [&self.name, &self.system, &self.class, &self.prefix, &self.number];
        let lists = [self.suppliers.len(), self.features.len(), self.groups.len()];
        if lists.iter().any(|n| *n > MAX_RULES) || features.chain(groups).chain(own).chain(&self.suppliers).any(|t| t.len() > MAX_TEXT) {
            return Some(SchemeProblem::TooLarge);
        }
        if let Some(name) = unknown_place(&self.number, &NUMBER_PLACES) {
            return Some(SchemeProblem::Placeholder(name));
        }
        for (i, rule) in self.features.iter().enumerate() {
            let (name, sure) = field(&rule.property);
            if rule.feature.trim().is_empty() || name.is_empty() {
                return Some(SchemeProblem::Feature(i + 1));
            }
            // A line of the technical data is `name: value`.
            if name.contains([':', '\n']) || sure && !properties().any(|p| p == name) {
                return Some(SchemeProblem::Property(rule.property.clone()));
            }
            if let Some(name) = unknown_place(&rule.pattern, &VALUE_PLACES) {
                return Some(SchemeProblem::Placeholder(name));
            }
        }
        self.groups.iter().position(|g| g.class.trim().is_empty() || g.group.trim().is_empty()).map(|i| SchemeProblem::Group(i + 1))
    }

    /// Whether the scheme names the supplier of a catalog.
    fn names(&self, supplier: &str) -> bool {
        let supplier = supplier.trim().to_lowercase();
        self.suppliers.iter().any(|s| crate::wildcard(&s.trim().to_lowercase(), &supplier))
    }

    /// The scheme of `schemes` a catalog of `supplier` is read with: the first that names it, else the first for every catalog.
    pub fn for_supplier<'a>(schemes: &'a [PartsImportScheme], supplier: &str) -> Option<&'a PartsImportScheme> {
        schemes.iter().find(|s| s.names(supplier)).or_else(|| schemes.iter().find(|s| s.suppliers.is_empty()))
    }

    /// The part number of a product: `prefix` is the one made of its manufacturer, `kind` its type number.
    pub(crate) fn part_number(&self, prefix: &str, kind: &str, order: &str, class: &str) -> String {
        let prefix = if self.prefix.trim().is_empty() { prefix } else { self.prefix.trim() };
        let filled = fill(&self.number, |name| match name {
            "prefix" => Some(prefix),
            "type" => Some(kind),
            "order" => Some(order),
            "class" => Some(class),
            _ => None,
        });
        match filled.trim() {
            "" if prefix.is_empty() => kind.to_string(),
            "" => format!("{prefix}.{kind}"),
            number => number.to_string(),
        }
    }

    /// The rules for a feature of a product.
    pub(crate) fn rules<'a>(&'a self, code: &'a str, description: &'a str) -> impl Iterator<Item = &'a FeatureRule> {
        let same = |rule: &str, name: &str| rule.trim().to_lowercase() == name.trim().to_lowercase();
        self.features.iter().filter(move |r| !r.feature.trim().is_empty() && (same(&r.feature, code) || same(&r.feature, description)))
    }

    /// Gives a part the product group of its class: the first rule for the class, else for the one above it in
    /// `tree`, and so on up. Without a rule the part keeps its groups.
    pub fn group_by_class(&self, part: &mut Part, tree: Option<&ClassTree>) {
        if part.class.code.is_empty() {
            return;
        }
        let mut codes: Vec<&str> = tree.and_then(|t| Some(t.path(t.find(&part.class.code)?))).unwrap_or_default().into_iter().map(|c| c.code.as_str()).collect();
        if codes.is_empty() {
            codes.push(&part.class.code);
        }
        // A pattern is compared like a code, with its wildcards.
        let pattern = |class: &str| class.chars().filter(|c| c.is_alphanumeric() || matches!(c, '*' | '?')).flat_map(char::to_uppercase).collect::<String>();
        let rule = codes.iter().rev().map(|code| code_key(code)).find_map(|code| self.groups.iter().find(|g| crate::wildcard(&pattern(&g.class), &code)));
        if let Some(rule) = rule {
            part.group.clone_from(&rule.group);
            if !rule.subgroup.is_empty() {
                part.subgroup.clone_from(&rule.subgroup);
            }
        }
    }
}

impl FeatureRule {
    /// Writes the value of a feature to the part. What is no value of the field, or names no field, is the line of the
    /// technical data that comes back.
    pub(crate) fn put(&self, part: &mut Part, feature: &str, value: &str, unit: &str) -> Option<String> {
        let pattern = if self.pattern.trim().is_empty() { "{value} {unit}" } else { &self.pattern };
        let text = fill(pattern, |name| match name {
            "value" => Some(value),
            "unit" => Some(unit),
            "feature" => Some(feature),
            _ => None,
        });
        // A line of the technical data stays one line.
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let (name, _) = field(&self.property);
        if let Some((_, at)) = TEXTS.iter().find(|t| t.0 == name) {
            *at(part) = text;
            return None;
        }
        if let Some((_, at, read)) = NUMBERS.iter().find(|n| n.0 == name) {
            if let Some(number) = read(&text).filter(|n| n.is_finite() && *n >= 0.0) {
                *at(part) = number;
                return None;
            }
        }
        Some(format!("{name}: {text}"))
    }
}

/// Gives a part the class `class` and, by the scheme, its product group.
pub fn assign_class(part: &mut Part, class: PartClass, tree: Option<&ClassTree>, scheme: Option<&PartsImportScheme>) {
    part.class = class;
    if let Some(scheme) = scheme {
        scheme.group_by_class(part, tree);
    }
}

#[cfg(test)]
mod tests;
