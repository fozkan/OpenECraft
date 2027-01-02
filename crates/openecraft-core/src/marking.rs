//! Marking: the labels of devices, terminals, wires and cables to print on marker
//! material, grouped by material in the order they are applied, and the CSV export
//! for marking software.

use crate::index::Index;
use crate::model::Project;
use crate::netlist::{pin_designation, Connection, PinRef};
use crate::panel::Face;
use crate::strips::{self, ElementKind};
use crate::structure::marked_tag;
use openecraft_i18n::tr_fmt;
use std::collections::{BTreeMap, BTreeSet, HashMap};
pub use crate::model::marking::{Category, Column, Scheme, Settings, WireText};

/// A label (or several equal ones) to print.
#[derive(Clone, Debug, PartialEq)]
pub struct Marker {
    pub category: Category,
    /// Part number of the marker material.
    pub material: String,
    pub text: String,
    pub count: u32,
    /// Location designation of the enclosure the marked item is in; empty in the field.
    pub enclosure: String,
    /// What the marker belongs to: device tag, terminal strip, connection, cable.
    pub group: String,
    /// The part of what is marked; a wire has none.
    pub part: PartData,
}

/// The data of a part a label can show, in the language of the project; only the number when neither the project nor the catalog has the part.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartData {
    pub number: String,
    pub type_number: String,
    pub order_number: String,
    pub manufacturer: String,
    pub description: String,
}

impl PartData {
    fn of(prj: &Project, number: &str) -> PartData {
        if number.is_empty() {
            return PartData::default();
        }
        let part = crate::parts::shown_part(prj, number);
        let text = |f: fn(&crate::parts::Part) -> &String| part.as_deref().map(f).cloned().unwrap_or_default();
        PartData { number: number.into(), type_number: text(|p| &p.type_number), order_number: text(|p| &p.order_number), manufacturer: text(|p| &p.manufacturer), description: text(|p| &p.description) }
    }
}

/// Enclosure of a placed device (or of the valve terminal / valve it sits on) and
/// whether it sits on the door.
fn placement(prj: &Project, tag: &str) -> (String, bool) {
    match crate::panel::locate(prj, tag) {
        Some((ei, it)) => (prj.layout.enclosures[ei].name.clone(), it.face == Face::Door),
        None => (String::new(), false),
    }
}

/// All markers of a project in the order they are applied: devices, terminal strips
/// (strip marker, then the terminals in rail order), wires (two per connection; cable
/// cores are marked by their cable), cables (two each). The marker of a strip itself and of a wire has no part. `idx` and `conns`: the device index
/// and the point-to-point connections of the analysis.
pub fn markers(prj: &Project, idx: &Index, conns: &[Connection]) -> Vec<Marker> {
    let s = &prj.marking;
    let strip_tags = strips::strip_tags(prj);
    let strip_set: BTreeSet<&str> = strip_tags.iter().map(String::as_str).collect();
    // Their terminals are read from the pages once, not for every strip.
    let _kept = strips::keep_strips(prj, &strip_set);
    let mut out = Vec::new();
    // Many terminals and wires have the same part.
    let mut known: HashMap<String, PartData> = HashMap::new();
    let mut push = |category, material: &str, text: String, count, enclosure: &str, group: &str, part: &str| {
        if !text.is_empty() {
            let part = known.entry(part.to_string()).or_insert_with(|| PartData::of(prj, part)).clone();
            out.push(Marker { category, material: material.into(), text, count, enclosure: enclosure.into(), group: group.into(), part });
        }
    };
    for tag in idx.sorted_tags().into_iter().filter(|t| !strip_set.contains(t.as_str())) {
        let (enclosure, door) = placement(prj, tag);
        let material = if door { &s.door_material } else { &s.device_material };
        push(Category::Device, material, marked_tag(tag, &enclosure), 1, &enclosure, tag, crate::parts::main_part(prj, None, tag).unwrap_or_default());
    }
    for strip in &strip_tags {
        let (enclosure, _) = placement(prj, strip);
        push(Category::Terminal, &s.terminal_material, marked_tag(strip, &enclosure), 1, &enclosure, strip, "");
        for e in strips::strip_layout(prj, strip) {
            if let ElementKind::Terminal(label) | ElementKind::Spare(label) = e.kind {
                push(Category::Terminal, &s.terminal_material, label, 1, &enclosure, strip, &e.part);
            }
        }
    }
    for c in conns.iter().filter(|c| c.cable.is_empty() && c.joint.is_empty()) {
        let (from, to) = (pin_designation(prj, c.a), pin_designation(prj, c.b));
        let tag = &prj.pages[c.a.page].symbols[c.a.sym].tag;
        let (enclosure, _) = placement(prj, tag);
        match s.wire_text {
            WireText::Number => push(Category::Wire, &s.wire_material, c.number.clone(), 2, &enclosure, &c.number, ""),
            WireText::Destination => {
                let group = format!("{from} – {to}");
                push(Category::Wire, &s.wire_material, to.clone(), 1, &enclosure, &group, "");
                push(Category::Wire, &s.wire_material, from.clone(), 1, &enclosure, &group, "");
            }
        }
    }
    for c in &prj.cables {
        push(Category::Cable, &s.cable_material, c.tag.clone(), 2, "", &c.tag, &c.part);
    }
    out
}

/// Pieces of marker material per part number, in the order of first use.
pub fn material(markers: &[Marker]) -> Vec<(String, u32)> {
    let mut v: Vec<(String, u32)> = Vec::new();
    for m in markers.iter().filter(|m| !m.material.is_empty()) {
        match v.iter_mut().find(|x| x.0 == m.material) {
            Some(x) => x.1 += m.count,
            None => v.push((m.material.clone(), m.count)),
        }
    }
    v
}

/// The pieces of [`material`] of all [`markers`] per part number, counted without making the markers: the bill of
/// materials shows only how many there are.
pub fn material_counts(prj: &Project, idx: &Index, conns: &[Connection]) -> BTreeMap<String, u32> {
    let s = &prj.marking;
    let mut out: BTreeMap<String, u32> = BTreeMap::new();
    let mut add = |material: &str, count: usize| {
        if count > 0 && !material.is_empty() {
            *out.entry(material.to_string()).or_default() += count as u32;
        }
    };
    // A tag with a device name has a text whatever the enclosure takes off it.
    let labelled = |tag: &str| tag.contains('-') || !marked_tag(tag, &placement(prj, tag).0).is_empty();
    let strips = strips::marked_terminals(prj);
    let doors = if s.door_material == s.device_material { BTreeSet::new() } else { on_doors(prj) };
    let (mut on_door, mut others) = (0, 0);
    for tag in idx.devices.keys().filter(|t| !strips.contains_key(t.as_str()) && labelled(t)) {
        *(if doors.contains(tag.as_str()) { &mut on_door } else { &mut others }) += 1;
    }
    add(&s.door_material, on_door);
    add(&s.device_material, others);
    add(&s.terminal_material, strips.iter().map(|(strip, terminals)| terminals + usize::from(labelled(strip))).sum());
    let wires = conns.iter().filter(|c| c.cable.is_empty() && c.joint.is_empty());
    let designated = |p: PinRef| !prj.pages[p.page].symbols[p.sym].tag.is_empty() || !pin_designation(prj, p).is_empty();
    add(&s.wire_material, match s.wire_text {
        WireText::Number => 2 * wires.filter(|c| !c.number.is_empty()).count(),
        WireText::Destination => wires.map(|c| usize::from(designated(c.a)) + usize::from(designated(c.b))).sum(),
    });
    add(&s.cable_material, 2 * prj.cables.iter().filter(|c| !c.tag.is_empty()).count());
    out
}

/// The devices whose [`placement`] is on a door: placed there, or with their group or their fluid device.
fn on_doors(prj: &Project) -> BTreeSet<&str> {
    // The first item of a device is its place.
    let mut placed: HashMap<&str, bool> = HashMap::new();
    for it in prj.layout.enclosures.iter().flat_map(|e| &e.items).filter(|i| i.kind == crate::panel::ItemKind::Device) {
        placed.entry(it.tag.as_str()).or_insert(it.face == Face::Door);
    }
    let members = prj.fluid.groups.iter().flat_map(|g| &g.members).chain(prj.fluid.links.values().flatten());
    let through: Vec<&str> = members.map(|t| t.as_str()).filter(|t| !placed.contains_key(t) && placement(prj, t).1).collect();
    placed.into_iter().filter(|(_, door)| *door).map(|(tag, _)| tag).chain(through).collect()
}

/// Name of the standard scheme (all columns, semicolon separated).
pub const STANDARD: &str = "Standard";

/// The built-in labeling schemes: the standard layout and import tables for common
/// marking programs (one label per row; adjust a copy if a program version expects
/// another layout).
pub fn builtin_schemes() -> Vec<Scheme> {
    let per_label = |name: &str, columns: Vec<Column>, separator: &str, header: bool| Scheme {
        name: name.into(),
        columns,
        separator: separator.into(),
        header,
        bom: false,
        one_row_per_label: true,
        categories: Vec::new(),
    };
    vec![
        Scheme { name: STANDARD.into(), ..Scheme::default() },
        per_label("Phoenix Contact CLIP PROJECT", vec![Column::Material, Column::Text], ";", true),
        per_label("Weidmüller M-Print PRO", vec![Column::Text], "\t", false),
        per_label("Brady", vec![Column::Number, Column::Text, Column::Material], ",", true),
        per_label("Murrplastik", vec![Column::Material, Column::Text], ";", true),
        per_label("Partex", vec![Column::Text], "\t", false),
    ]
}

/// The schemes available in the project: the built-in ones (replaced by schemes of the project or
/// of its standards of the same name), then the others, as the standards have them.
pub fn schemes(prj: &Project) -> Vec<Scheme> {
    let mut v = builtin_schemes();
    for own in prj.resolved_items("labeling_scheme", |s| s.labeling_scheme) {
        match v.iter_mut().find(|b| b.name == own.name) {
            Some(b) => *b = own.clone(),
            None => v.push(own.clone()),
        }
    }
    v
}

pub fn is_builtin(name: &str) -> bool {
    builtin_schemes().iter().any(|s| s.name == name)
}

/// Moves `column` of the scheme before `before` (`None`: to the end); both must be columns
/// of the scheme.
pub fn move_column(s: &mut Scheme, column: Column, before: Option<Column>) -> Result<(), String> {
    let at = |v: &[Column], c: Column| v.iter().position(|x| *x == c).ok_or_else(|| tr_fmt!("{} is not a column of the scheme", c.code()));
    crate::model::move_before_by(&mut s.columns, column, before, at).map(|_| ())
}

/// The scheme of that name (the selected one with `None`; the standard scheme if none
/// is selected).
pub fn scheme(prj: &Project, name: Option<&str>) -> Option<Scheme> {
    let name = name.unwrap_or(&prj.marking.scheme);
    let all = schemes(prj);
    if name.is_empty() {
        return all.into_iter().next();
    }
    all.into_iter().find(|x| x.name == name)
}

/// Markers grouped by material in the order of first use.
fn by_material(markers: &[Marker]) -> Vec<&Marker> {
    let mut sorted: Vec<&Marker> = markers.iter().collect();
    let order: Vec<String> = material(markers).into_iter().map(|m| m.0).collect();
    sorted.sort_by_key(|m| order.iter().position(|o| *o == m.material).unwrap_or(usize::MAX));
    sorted
}

/// The rows of a scheme (with the header row if it has one).
pub fn rows(markers: &[Marker], scheme: &Scheme) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    if scheme.header {
        out.push(scheme.columns.iter().map(|c| c.code().to_string()).collect());
    }
    let mut n = 0;
    for m in by_material(markers).into_iter().filter(|m| scheme.categories.is_empty() || scheme.categories.contains(&m.category)) {
        let (repeat, count) = if scheme.one_row_per_label { (m.count, 1) } else { (1, m.count) };
        for _ in 0..repeat {
            n += 1;
            let cell = |c: &Column| match c {
                Column::Material => m.material.clone(),
                Column::Category => m.category.code().into(),
                Column::Text => m.text.clone(),
                Column::Count => count.to_string(),
                Column::Enclosure => m.enclosure.clone(),
                Column::Group => m.group.clone(),
                Column::Number => n.to_string(),
                Column::PartNumber => m.part.number.clone(),
                Column::TypeNumber => m.part.type_number.clone(),
                Column::OrderNumber => m.part.order_number.clone(),
                Column::Manufacturer => m.part.manufacturer.clone(),
                Column::Description => m.part.description.clone(),
            };
            out.push(scheme.columns.iter().map(cell).collect());
        }
    }
    out
}

/// Text export of a scheme; cells holding the separator, quotes or line breaks are quoted.
pub fn text(markers: &[Marker], scheme: &Scheme) -> String {
    let sep = if scheme.separator.is_empty() { ";" } else { scheme.separator.as_str() };
    let esc = |s: &str| if s.contains(sep) || s.contains(['"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    let mut out = String::from(if scheme.bom { "\u{feff}" } else { "" });
    for row in rows(markers, scheme) {
        out.push_str(&row.iter().map(|c| esc(c)).collect::<Vec<_>>().join(sep));
        out.push('\n');
    }
    out
}

/// Excel export of a scheme (one sheet).
pub fn xlsx(markers: &[Marker], scheme: &Scheme) -> Vec<u8> {
    crate::xlsx::write(&[("Marking".into(), rows(markers, scheme))])
}

/// CSV for marking software in the standard scheme: semicolon separated, UTF-8 with
/// byte order mark, grouped by material in the order of application. The header and the
/// category codes are not translated.
pub fn csv(markers: &[Marker]) -> String {
    text(markers, &builtin_schemes()[0])
}

#[cfg(test)]
mod tests;
