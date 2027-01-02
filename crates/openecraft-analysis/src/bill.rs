//! The bill of materials as data to look at and to edit (F13.13): its lines as the report counts them
//! (`reports::bom_groups`), each with the part references of the devices behind it, grouped by the
//! manufacturer, the product group, the structure or any property of the part or the device, in several levels. Parts that
//! the panel layout and the cables need come with their [`places`].

pub mod exchange;
pub mod numbers;
pub mod places;

use crate::reports::{bom_groups, bom_groups_of, unknown_lengths};
use openecraft_core::analysis::Analysis;
use openecraft_core::bill::{bill_of_parts, Scope};
use openecraft_core::model::{natural_cmp, Project};
use openecraft_core::parts::{shown, shown_part, Part};
use openecraft_core::properties::{self, Object, ObjectClass};
use openecraft_core::structure::{self, Aspect, Dt};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};

/// What the lines are grouped by.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum GroupBy {
    #[default]
    None,
    Manufacturer,
    ProductGroup,
    /// The structure of the devices (`=A1+L1`).
    Structure,
    /// The location of the devices (`+L1`).
    Location,
    /// A property of the part or of the devices by its key (`part.supplier`).
    Property(String),
}

/// What tells a property in [`GroupBy::key`] from the names of [`GroupBy::KEYS`]: one of the user may be called `location`.
const PROPERTY: &str = "property:";

impl GroupBy {
    /// Those that are no property.
    pub const ALL: [GroupBy; 5] = [GroupBy::None, GroupBy::Manufacturer, GroupBy::ProductGroup, GroupBy::Structure, GroupBy::Location];
    /// Their names in commands, in the order of [`GroupBy::ALL`].
    pub const KEYS: [&'static str; 5] = ["none", "manufacturer", "product_group", "structure", "location"];

    /// The grouping `key` names: one of [`GroupBy::KEYS`], else a property of a part or a device `prj` knows.
    pub fn from_key(prj: &Project, key: &str) -> Option<GroupBy> {
        if let Some((by, _)) = GroupBy::ALL.into_iter().zip(GroupBy::KEYS).find(|(_, k)| *k == key) {
            return Some(by);
        }
        let key = key.strip_prefix(PROPERTY).unwrap_or(key);
        properties::valid_key(prj, key).filter(|d| matches!(d.class, ObjectClass::Part | ObjectClass::Device)).map(|_| GroupBy::Property(key.to_string()))
    }

    /// The name [`GroupBy::from_key`] reads.
    pub fn key(&self) -> String {
        match self {
            GroupBy::Property(key) => format!("{PROPERTY}{key}"),
            _ => GroupBy::ALL.iter().zip(GroupBy::KEYS).find(|(by, _)| *by == self).map_or("", |(_, k)| k).to_string(),
        }
    }

    pub fn title(&self, prj: &Project) -> String {
        tr(match self {
            GroupBy::None => tr_const!("Not grouped"),
            GroupBy::Manufacturer => tr_const!("Manufacturer"),
            GroupBy::ProductGroup => tr_const!("Product group"),
            GroupBy::Structure => tr_const!("Structure"),
            GroupBy::Location => tr_const!("Location"),
            GroupBy::Property(key) => return properties::def(prj, key).map_or_else(|| key.clone(), |d| d.title_of(key)),
        })
        .to_string()
    }

    /// Whether the devices of a part give the value, which splits its line.
    fn by_device(&self, prj: &Project) -> bool {
        match self {
            GroupBy::Structure | GroupBy::Location => true,
            GroupBy::Property(key) => properties::def(prj, key).is_none_or(|d| d.class != ObjectClass::Part),
            _ => false,
        }
    }
}

/// The levels `text` names by their keys, separated by commas and the outermost first; `none` is no level.
pub fn levels(prj: &Project, text: &str) -> Result<Vec<GroupBy>, String> {
    let mut out = Vec::new();
    for key in text.split(',').map(str::trim).filter(|k| !k.is_empty()) {
        let by = GroupBy::from_key(prj, key).ok_or_else(|| tr_fmt!("Unknown property: {}", key))?;
        if by != GroupBy::None && !out.contains(&by) {
            out.push(by);
        }
    }
    Ok(out)
}

/// A part reference of a device that a line counts.
#[derive(Clone, Debug, PartialEq)]
pub struct Use {
    pub tag: String,
    /// The id of the part reference; 0 for the material of a terminal strip without one (end brackets, jumpers), which
    /// cannot be edited.
    pub id: u64,
    /// Its place among the parts of the device, from 1 (`set_device_part_quantity`); 0 without a reference.
    pub index: usize,
    /// The quantity the line counts for it: a terminal part counts per terminal of its strip, a contact per pin.
    pub quantity: f32,
    /// The quantity the reference holds.
    pub count: u32,
}

/// A part of the project with everything that needs it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub part: String,
    /// Its position number (`Project::bill_numbers`), when one is given.
    pub position: Option<u32>,
    /// The other lines with the same position number, where it has to be a single one.
    pub same_position: Vec<String>,
    pub type_number: String,
    pub description: String,
    pub manufacturer: String,
    pub product_group: String,
    pub unit: String,
    /// Whether the part data is in the project or the shipped catalog.
    pub known: bool,
    pub quantity: f32,
    /// More is needed than `quantity`, it is not known how much: a metered cable without a length.
    pub unknown_length: bool,
    /// The part references of the devices.
    pub uses: Vec<Use>,
    /// What else needs it: cables, harnesses, the panel layout, the wiring and the markers.
    pub others: Vec<String>,
    /// Those of `others` that store the part themselves: the enclosures with their items, and the cables.
    pub places: Vec<places::Place>,
    /// The components of an assembly, with their quantity in this line.
    pub components: Vec<(String, f32)>,
    /// The part numbers of other lines that differ from this one only in case or in spaces.
    pub alike: Vec<String>,
}

impl Line {
    fn describe(&mut self, p: &Part) {
        self.type_number.clone_from(&p.type_number);
        self.description.clone_from(&p.description);
        self.manufacturer.clone_from(&p.manufacturer);
        self.product_group.clone_from(&p.group);
        self.unit.clone_from(&p.quantity_unit);
    }

    /// Whether the line has `text` in its number, type, description or manufacturer; empty matches all.
    pub fn matches(&self, text: &str) -> bool {
        let text = text.trim().to_lowercase();
        text.is_empty() || [&self.part, &self.type_number, &self.description, &self.manufacturer].iter().any(|t| t.to_lowercase().contains(&text))
    }

    /// The quantity as the report shows it: `?` for the part of it that is not known.
    pub fn quantity_text(&self) -> String {
        match (self.unknown_length, self.quantity.abs() < 1e-3) {
            (true, true) => "?".into(),
            (true, false) => format!("{} + ?", amount(self.quantity)),
            _ => amount(self.quantity),
        }
    }
}

/// A quantity as the report shows it.
pub fn amount(n: f32) -> String {
    if n.fract().abs() < 1e-3 { format!("{n:.0}") } else { format!("{n:.2}") }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// Its value at each level, the outermost first; empty where the lines have none. No value when nothing is grouped.
    pub path: Vec<String>,
    pub lines: Vec<Line>,
}

impl Group {
    /// Its value at the innermost level; empty when nothing is grouped or the lines have no value for it.
    pub fn title(&self) -> &str {
        self.path.last().map_or("", String::as_str)
    }
}

/// The parts of the bill of materials, each once. `an` is the analysis of `prj`.
pub fn parts(prj: &Project, an: &Analysis) -> Vec<String> {
    bom_groups(prj, &an.index, an, &an.ends).into_keys().collect()
}

/// The lines of the bill of materials in groups of one level ([`nested`]). `an` is the analysis of `prj`.
pub fn groups(prj: &Project, an: &Analysis, by: GroupBy) -> Vec<Group> {
    nested(prj, an, &[by])
}

/// The lines of the bill of materials in the innermost groups of the levels `by`: at each level in natural order, the
/// group without a value last, their lines in the order of the report once position numbers are given, else in natural
/// order. The quantities of a part over all groups are those of the report. `an` is the analysis of `prj`.
pub fn nested(prj: &Project, an: &Analysis, by: &[GroupBy]) -> Vec<Group> {
    let bill = bill_of_parts(prj, &an.index, Scope::Project);
    let mut uses: BTreeMap<String, Vec<Use>> = BTreeMap::new();
    for r in bill.iter().filter(|r| !r.is_component()) {
        let held = prj.devices.get(&r.tag).and_then(|d| d.parts.iter().position(|p| p.id == r.row && r.row != 0).map(|i| (i + 1, d.parts[i].count)));
        let (index, count) = held.unwrap_or_default();
        uses.entry(r.part.clone()).or_default().push(Use { tag: r.tag.clone(), id: r.row, index, quantity: r.quantity, count });
    }
    let mut places = places::by_part(prj);
    let lines = bom_groups_of(prj, bill, &an.index, an, &an.ends);
    let unknown = unknown_lengths(prj);
    let spelled = |part: &str| part.split_whitespace().collect::<String>().to_uppercase().to_lowercase();
    let mut spellings: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for part in lines.keys() {
        spellings.entry(spelled(part)).or_default().push(part.clone());
    }
    let mut same: HashMap<String, Vec<String>> = HashMap::new();
    for (_, parts) in numbers::given_twice(prj, lines.keys()) {
        for part in &parts {
            same.insert((*part).clone(), parts.iter().filter(|p| *p != part).map(|p| (*p).clone()).collect());
        }
    }
    let numbered = !prj.bill_numbers.is_empty();
    let rank: HashMap<String, usize> = if numbered { numbers::positions(prj, lines.keys()).into_iter().enumerate().map(|(i, (_, part))| (part.clone(), i)).collect() } else { HashMap::new() };
    let mut levels = Levels::new(prj, an, by);
    // The devices are asked for their properties without a walk through the pages for each.
    let _kept = levels.devices_asked().then(|| properties::keep_device_symbols(prj));
    let mut out: BTreeMap<Vec<String>, Vec<Line>> = BTreeMap::new();
    for (part, g) in lines {
        let data = shown_part(prj, &part);
        let uses = uses.remove(&part).unwrap_or_default();
        // The devices of the rows come first, each once for the rows that follow each other.
        let devices = uses.chunk_by(|a, b| a.tag == b.tag).count();
        let mut line = Line { known: data.is_some(), quantity: g.qty, unknown_length: g.open || unknown.contains(&part), uses, components: g.components, ..Default::default() };
        if let Some(p) = &data {
            line.describe(p);
        }
        line.others = g.used.into_iter().skip(devices).collect();
        line.others.sort_by(|a, b| natural_cmp(a, b));
        line.others.dedup();
        line.places = places.remove(&part).unwrap_or_default();
        line.alike = spellings[&spelled(&part)].iter().filter(|p| **p != part).cloned().collect();
        line.position = prj.bill_numbers.numbers.get(&part).copied();
        line.same_position = same.remove(&part).unwrap_or_default();
        line.part = part;
        let path = levels.of_part(&line, data.as_deref());
        if !levels.devices_asked() {
            out.entry(path).or_default().push(line);
            continue;
        }
        for (path, line) in split(&mut levels, path, line) {
            out.entry(path).or_default().push(line);
        }
    }
    let mut out: Vec<Group> = out.into_iter().map(|(path, lines)| Group { path, lines }).collect();
    let by_value = |(a, b): (&String, &String)| a.is_empty().cmp(&b.is_empty()).then_with(|| natural_cmp(a, b));
    out.sort_by(|a, b| a.path.iter().zip(&b.path).map(by_value).find(|o| o.is_ne()).unwrap_or(Ordering::Equal));
    for g in &mut out {
        g.lines.sort_by(|a, b| rank.get(&a.part).cmp(&rank.get(&b.part)).then_with(|| natural_cmp(&a.part, &b.part)));
    }
    out
}

/// The parts of the project without a device, in natural order: none of the lines `bill` counts them, alone or in an
/// assembly, and no device (its parts may be left out of the bill), nothing in the panel layout, no harness and no planned
/// device names them. The base of a variant that is used is no part to place either, nor is an accessory list.
pub fn without_device(prj: &Project, bill: &[Group]) -> Vec<Line> {
    let mut used: HashSet<&str> = HashSet::new();
    for l in bill.iter().flat_map(|g| &g.lines) {
        used.insert(&l.part);
        used.extend(l.components.iter().map(|(part, _)| part.as_str()));
    }
    used.extend(prj.devices.values().flat_map(|d| &d.parts).map(|r| r.number.as_str()));
    for e in &prj.layout.enclosures {
        used.insert(&e.part);
        used.extend(e.items.iter().map(|i| i.part.as_str()));
    }
    for h in &prj.harnesses {
        used.extend(h.protections.iter().map(|p| p.part.as_str()).chain(h.fixings.iter().map(|f| f.part.as_str())).chain(h.parts.iter().map(|p| p.part.as_str())));
        used.extend(h.ends.iter().flat_map(|e| [e.terminal.as_str(), e.seal.as_str(), e.cavity_plug.as_str()]));
    }
    used.extend(prj.preplanning.segments.iter().flat_map(|s| &s.devices).map(|d| d.part.as_str()));
    let bases: HashMap<&str, &str> = prj.parts.iter().filter(|p| p.inherits()).map(|p| (p.number.as_str(), p.variant_of.as_str())).collect();
    for part in used.iter().copied().collect::<Vec<_>>() {
        let mut at = part;
        while let Some(base) = bases.get(at).copied().filter(|b| used.insert(*b)) {
            at = base;
        }
    }
    let spare = prj.parts.iter().filter(|p| !p.is_accessory_list() && !used.contains(p.number.as_str()));
    let mut out: Vec<Line> = spare
        .map(|p| {
            let mut line = Line { part: p.number.clone(), known: true, ..Default::default() };
            // Of a variant the data of its base too.
            let data = if p.inherits() { shown_part(prj, &p.number).unwrap_or(Cow::Borrowed(p)) } else { shown(prj, Cow::Borrowed(p)) };
            line.describe(&data);
            line
        })
        .collect();
    out.sort_by(|a, b| natural_cmp(&a.part, &b.part));
    out
}

/// The levels of a grouping with the values of the devices read so far.
struct Levels<'a> {
    prj: &'a Project,
    an: &'a Analysis,
    /// Each with whether the devices give its value.
    by: Vec<(&'a GroupBy, bool)>,
    /// By tag: the values of a device, empty at the levels the part gives.
    devices: HashMap<String, Vec<String>>,
}

impl<'a> Levels<'a> {
    fn new(prj: &'a Project, an: &'a Analysis, by: &'a [GroupBy]) -> Levels<'a> {
        let by = by.iter().filter(|b| **b != GroupBy::None).map(|b| (b, b.by_device(prj))).collect();
        Levels { prj, an, by, devices: HashMap::new() }
    }

    fn devices_asked(&self) -> bool {
        self.by.iter().any(|(_, device)| *device)
    }

    /// The values of the part of `line` with the data `p`, empty at the levels its devices give.
    fn of_part(&self, line: &Line, p: Option<&Part>) -> Vec<String> {
        let value = |(by, device): &(&GroupBy, bool)| match by {
            GroupBy::Manufacturer => line.manufacturer.clone(),
            GroupBy::ProductGroup => line.product_group.clone(),
            GroupBy::Property(key) if key == "part.number" => line.part.clone(),
            GroupBy::Property(key) if !device => {
                let text = p.map(|p| properties::part_field(p, key)).unwrap_or_default();
                one_line(&properties::def(self.prj, key).map_or(text.clone(), |d| d.format(&text)))
            }
            _ => String::new(),
        };
        self.by.iter().map(value).collect()
    }

    /// The path of the group for the device `tag` with a part of the values `part`.
    fn path(&mut self, part: &[String], tag: &str) -> Vec<String> {
        if !self.devices.contains_key(tag) {
            let value = |(by, device): &(&GroupBy, bool)| match by {
                GroupBy::Structure | GroupBy::Location => place(self.prj, self.an, by, tag),
                GroupBy::Property(key) if *device => one_line(&properties::display(self.prj, &Object::Device(tag.to_string()), key)),
                _ => String::new(),
            };
            let values = self.by.iter().map(value).collect();
            self.devices.insert(tag.to_string(), values);
        }
        part.iter().zip(&self.devices[tag]).map(|(part, device)| if part.is_empty() { device.clone() } else { part.clone() }).collect()
    }
}

/// A value as the title of a group: on one line.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The line in one piece per group of its devices. `part`: the values of its part; what no device needs stays in the
/// piece with these alone.
fn split(levels: &mut Levels, part: Vec<String>, line: Line) -> BTreeMap<Vec<String>, Line> {
    let total: f32 = line.quantity;
    let mut out: BTreeMap<Vec<String>, Line> = BTreeMap::new();
    let data = Line { quantity: 0.0, unknown_length: false, uses: Vec::new(), others: Vec::new(), places: Vec::new(), components: Vec::new(), ..line.clone() };
    let mut counted = 0.0;
    for u in line.uses {
        let piece = out.entry(levels.path(&part, &u.tag)).or_insert_with(|| data.clone());
        piece.quantity += u.quantity;
        counted += u.quantity;
        piece.uses.push(u);
    }
    // Not the rounding of a sum.
    let rest = Some(total - counted).filter(|r| r.abs() > 1e-3);
    if !line.others.is_empty() || out.is_empty() || rest.is_some() {
        let piece = out.entry(part).or_insert(data);
        piece.quantity += rest.unwrap_or_default();
        piece.unknown_length = line.unknown_length;
        piece.others = line.others;
        piece.places = line.places;
    }
    for piece in out.values_mut().filter(|p| total > 0.0 && p.quantity > 0.0) {
        piece.components = line.components.iter().map(|(part, n)| (part.clone(), n * piece.quantity / total)).collect();
    }
    out
}

/// The structure or the location of a device: of its tag, completed by the structure around its first symbol.
fn place(prj: &Project, an: &Analysis, by: &GroupBy, tag: &str) -> String {
    let at = an.index.devices.get(tag).and_then(|d| d.mains.first().or_else(|| d.others.first()).or_else(|| d.auxs.first()).or_else(|| d.overviews.first()));
    let page = at.and_then(|l| Some((prj.pages.get(l.page)?, l.pos)));
    let dt = Dt::parse(&page.map_or_else(|| tag.to_string(), |(page, pos)| structure::complete_at(page, pos, tag)));
    match by {
        GroupBy::Location if dt.location.is_empty() => String::new(),
        GroupBy::Location => Aspect::Location.format(&dt.location),
        _ => dt.structure(),
    }
}

#[cfg(test)]
mod tests;
