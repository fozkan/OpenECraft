//! What the import leaves out of an export, entry by entry, for the report
//! `import_report` ([`left_out`]): what [`super::read`] sees in the file and has no use for
//! ([`pages`], [`properties`], [`records`]), and what is missing on the pages of the finished
//! project ([`missing`]). A property the import reads belongs into [`is_read`], or the report
//! says it was lost.

use super::{description, ema, page_number, ExportPage, Project, SYSTEM};
use openecraft_core::interchange::left_out::{Entry, Kind};
use openecraft_i18n::tr_const;
use openecraft_parts::language_text;
use openecraft_parts::xml::{self, Element};
use std::collections::{BTreeMap, BTreeSet};

/// The names of the properties whose meaning the readers of EPLAN files here know from
/// exports (`ema::digital_channel`, the table of [`super`]); the others are listed by number.
const NAMES: &[(&str, &str)] = &[("20011", tr_const!("Function text")), ("31004", tr_const!("Colour or number of the connection"))];

/// Longest value an entry keeps: it shows what was lost, it does not replace the file.
const VALUE: usize = 200;

/// Whether the import reads the property `name` (`P20030`, `P20100_1`) of the block `block`
/// of the record `owner`.
fn is_read(owner: &Element, block: &str, name: &str) -> bool {
    let number = name.split('_').next().unwrap_or(name);
    match (owner.name.as_str(), block) {
        ("O4", "P11") => matches!(number, "P11011" | "P11016" | "P11048"),
        ("O17", "P11") => match number {
            "P20100" | "P20101" | "P20406" => true,
            "P20030" => owner.attribute("A1381").is_some_and(|c| c.trim() == "100"),
            "P20043" => owner.child("S31x5").is_some(),
            _ => false,
        },
        // The designation: P150, or P144 where there is none.
        (_, "P150" | "P144") if matches!(number, "P20013" | "P20014") => true,
        ("O88", "P150" | "P144") => matches!(number, "P1100" | "P1200" | "P1300" | "P1400"),
        // Points and placeholders have an entry of their own with their properties.
        ("O59" | "O93" | "O42" | "O106", "P11") => true,
        _ => false,
    }
}

/// A block of properties: `P11`, `P150` …
fn is_block(name: &str) -> bool {
    name.strip_prefix('P').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn shortened(value: &str) -> String {
    let text = language_text(value);
    let text = text.trim();
    match text.char_indices().nth(VALUE) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_string(),
    }
}

/// A page record that is not imported.
pub(super) fn page(kind: Kind, record: &Element) -> Entry {
    Entry { kind, page_name: page_number(record), item: description(record), object: record.attribute("A1").unwrap_or_default().into(), count: 1, ..Default::default() }
}

/// The properties of the records the import does not read, one entry for each property of
/// a kind of record, with its first value.
#[derive(Default)]
pub(super) struct Properties(BTreeMap<(String, String), Entry>);

impl Properties {
    /// Adds the properties of `el` and of everything in it.
    pub(super) fn add(&mut self, el: &Element) {
        for block in el.children.iter().filter(|c| is_block(&c.name)) {
            for (name, value) in block.attributes.iter().filter(|(name, value)| name.starts_with('P') && !value.trim().is_empty() && !is_read(el, &block.name, name)) {
                let entry = self.0.entry((el.name.clone(), name.clone())).or_insert_with(|| {
                    let digits = name[1..].split('_').next().unwrap_or_default();
                    Entry {
                        kind: Kind::Property,
                        item: format!("{} {}", el.name, &name[1..]),
                        name: NAMES.iter().find(|(n, _)| *n == digits).map(|(_, text)| text.to_string()).unwrap_or_default(),
                        value: shortened(value),
                        object: el.attribute("A1").unwrap_or_default().into(),
                        ..Default::default()
                    }
                });
                entry.count += 1;
            }
        }
        for child in el.children.iter().filter(|c| !is_block(&c.name)) {
            self.add(child);
        }
    }

    pub(super) fn entries(self) -> impl Iterator<Item = Entry> {
        self.0.into_values()
    }
}

/// A tag of the text from `at`: its text without the brackets and the place after it.
fn tag(text: &str, at: usize) -> Option<(&str, usize)> {
    let bytes = text.as_bytes();
    let mut quote = 0;
    let mut i = at + 1;
    while i < bytes.len() {
        match bytes[i] {
            b if b == quote => quote = 0,
            b @ (b'"' | b'\'') if quote == 0 => quote = b,
            b'>' if quote == 0 => return Some((&text[at + 1..i], i + 1)),
            _ => {}
        }
        i += 1;
    }
    None
}

/// The records of the export beside its pages the import does not read, counted by their
/// name, and the properties of the project record (`O14`). A record is passed over up to its
/// own end tag, as [`super::pages`] does it, so a damaged one hides no other and a large
/// export stays text.
pub(super) fn records(text: &str, properties: &mut Properties) -> Vec<Entry> {
    // Read, or tables the pages are drawn with.
    const READ: [&str; 6] = ["ESymLib", "O76", "O46", "O21", "O4", "O117"];
    // The XML reader ends a tag at the first `>`, also at one in an attribute.
    let element = |inner: &str| xml::parse(&format!("<{}/>", inner.trim_end_matches('/').replace('>', "&gt;"))).ok();
    let mut found: BTreeMap<String, Entry> = BTreeMap::new();
    let mut project = Element { name: "O14".into(), ..Default::default() };
    let mut at = text.find("<EplanPxfRoot").and_then(|i| tag(text, i)).map_or(text.len(), |t| t.1);
    while let Some(start) = text[at..].find('<').map(|i| at + i) {
        if text[start..].starts_with("<!--") {
            at = text[start..].find("-->").map_or(text.len(), |i| start + i + 3);
            continue;
        }
        let Some((inner, end)) = tag(text, start) else { break };
        at = end;
        let name = inner.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or_default();
        // An end tag, a declaration.
        if name.is_empty() || name.starts_with(['!', '?']) {
            continue;
        }
        // The records of the project are inside it or follow it.
        if name == "O14" {
            project.attributes = element(inner).map(|e| e.attributes).unwrap_or_default();
            continue;
        }
        if !inner.ends_with('/') {
            let close = format!("</{name}>");
            at = text[end..].find(&close).map_or(end, |i| end + i + close.len());
        }
        if is_block(name) {
            project.children.extend(xml::parse(&text[start..at]).ok());
        } else if !READ.contains(&name) {
            let entry = found.entry(name.to_string()).or_insert_with(|| {
                let object = element(inner).and_then(|e| e.attribute("A1").map(str::to_string));
                Entry { kind: Kind::Record, item: name.into(), object: object.unwrap_or_default(), ..Default::default() }
            });
            entry.count += 1;
        }
    }
    properties.add(&project);
    found.into_values().collect()
}

/// What the pages of the export hold and the pages of the project made of them do not:
/// page `i` of the project is made of `pages[i]`. `naming` are the connection definition
/// points that name a core, by page and index.
pub(super) fn missing(project: &Project, pages: &[ExportPage], naming: &BTreeSet<(usize, usize)>) -> Vec<Entry> {
    let mut out = Vec::new();
    for (at, (page, export)) in project.pages.iter().zip(pages).enumerate() {
        let v = &export.variant;
        let entry = |kind, item: &str, object: &str| Entry { kind, page: page.id, page_name: page.name.clone(), item: item.into(), object: object.into(), count: 1, ..Default::default() };
        let mut drawn: BTreeSet<&str> = v.unresolved.iter().map(|u| u.object.as_str()).collect();
        let tag_of: BTreeMap<&str, &str> = v.devices.iter().map(|d| (d.object.as_str(), d.tag.as_str())).collect();
        for u in &v.unresolved {
            out.push(Entry { value: u.master.clone(), ..entry(Kind::Symbol, tag_of.get(u.object.as_str()).copied().unwrap_or_default(), &u.object) });
        }
        for d in v.devices.iter().filter(|d| !d.object.is_empty()) {
            let symbol = project.foreign_keys.object(SYSTEM, &d.object).and_then(|id| page.symbols.iter().find(|s| s.id == id));
            match symbol {
                Some(s) if s.tag.is_empty() && !d.tag.is_empty() => out.push(entry(Kind::Tag, &d.tag, &d.object)),
                None if drawn.insert(&d.object) => out.push(entry(Kind::Function, &d.tag, &d.object)),
                _ => {}
            }
        }
        for line in v.cable_lines.iter().filter(|l| project.foreign_keys.object(SYSTEM, &l.object).is_none()) {
            out.push(entry(Kind::Cable, &line.cable, &line.object));
        }
        for (_, m) in v.connection_markers.iter().enumerate().filter(|(i, m)| m.kind != ema::BREAK_POINT && !naming.contains(&(at, *i))) {
            let kind = match m.kind.as_str() {
                "potential connection point" => Kind::PotentialPoint,
                "shield connection point" => Kind::ShieldPoint,
                "cable definition line" => Kind::Cable,
                _ => Kind::ConnectionPoint,
            };
            let value: Vec<String> = m.properties.iter().filter(|(_, v)| !v.trim().is_empty()).map(|(k, v)| format!("{} = {}", k.trim_start_matches('P'), language_text(v))).collect();
            out.push(Entry { value: shortened(&value.join("; ")), ..entry(kind, &m.designations.join(" "), &m.object) });
        }
        for p in &v.placeholders {
            out.push(Entry { value: p.selected.clone(), ..entry(Kind::Placeholder, &p.name, &p.object) });
        }
        for t in &v.transfers {
            out.push(Entry { value: format!("{} > {}", t.label, t.target), ..entry(Kind::Transfer, tag_of.get(t.object.as_str()).copied().unwrap_or_default(), &t.object) });
        }
        out.extend(v.warnings.iter().filter_map(|w| warning(w)).map(|e| Entry { page: page.id, page_name: page.name.clone(), ..e }));
    }
    out
}

/// The entry of a warning of the page decoder; none for one of an object that has an entry
/// of its own.
fn warning(text: &str) -> Option<Entry> {
    if text.starts_with("library ") || text.starts_with("placeholder ") || text.ends_with("internal connection topology unavailable") {
        return None;
    }
    if let Some(label) = text.strip_prefix("interruption point ").and_then(|t| t.strip_suffix(": no connection point in line")) {
        return Some(Entry { kind: Kind::Drawing, name: tr_const!("Interruption point without a connection point in line").into(), item: label.into(), ..Default::default() });
    }
    let known: [(&str, Kind, &str); 5] = [
        ("palette ", Kind::Drawing, tr_const!("Colour number")),
        ("property ", Kind::Drawing, tr_const!("Text of a property")),
        ("image ", Kind::Drawing, tr_const!("Picture")),
        ("drawing ", Kind::Drawing, tr_const!("Embedded drawing")),
        ("invalid transform ", Kind::Record, tr_const!("Invalid position")),
    ];
    let named = known.into_iter().find_map(|(word, kind, name)| Some(Entry { kind, name: name.into(), item: text.strip_prefix(word)?.into(), ..Default::default() }));
    Some(named.unwrap_or_else(|| Entry { item: text.into(), ..Default::default() }))
}

#[cfg(test)]
mod tests;
