//! The symbol definitions of an EPLAN project export (PXF). Each symbol library of the
//! project's master data is an `O46` block, in the order of the `ESymLib` table at the
//! top of the file; the export of one symbol library (`.esl`, root of the type
//! `SymbolLibrary`) has one block, named by its root; its symbols are `O20` records (`A242` the number macros place them
//! by, `A241` the name), each with one `O45` per variant: connection points `S48x823`
//! (`A861` index, `A862` position, `A863` direction) and the graphics of the window
//! macros. They become the definitions `user:eplan-lib:<library>:<number>:<variant>`
//! that map the placements of window macros. Exports are large: only the `O20` records
//! asked for are parsed.
use super::{xy, Frame, Reader};
use crate::geom::{p, P};
use crate::symbols::Prim;
use crate::symlib::{UserPin, UserSymbol};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_parts::xml::{self, Element};
use std::collections::BTreeSet;

/// A symbol to read: library, number and variant (none: all variants).
pub type Wanted = (String, String, Option<usize>);

/// The root `EplanPxfRoot` of a PXF file, without its children.
fn root(text: &str) -> Option<Element> {
    let tag = text.find("<EplanPxfRoot").and_then(|at| text[at..].split('>').next())?;
    xml::parse(&format!("{}/>", tag.trim_end_matches('/'))).ok()
}

/// The text is an EPLAN project export: its root `EplanPxfRoot` is of the type `Project`
/// (a window macro's is `WindowMacro`).
pub fn is_project_export(text: &str) -> bool {
    root(text).is_some_and(|e| e.attribute("Type") == Some("Project"))
}

/// The text holds symbol definitions: a project export or the export of a symbol library
/// (`.esl`, root of the type `SymbolLibrary`).
pub fn is_definitions_export(text: &str) -> bool {
    root(text).is_some_and(|e| matches!(e.attribute("Type"), Some("Project" | "SymbolLibrary")))
}

/// The wanted symbols from a list such as `IEC_symbol/20/0,SPECIAL/70`.
pub fn wanted(list: &str) -> Result<Vec<Wanted>, String> {
    list.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let mut parts = s.split('/');
            match (parts.next(), parts.next(), parts.next(), parts.next()) {
                (Some(library), Some(number), None, None) if !library.is_empty() && !number.is_empty() => Ok((library.into(), number.into(), None)),
                (Some(library), Some(number), Some(variant), None) if !library.is_empty() && !number.is_empty() => {
                    Ok((library.into(), number.into(), Some(variant.parse().map_err(|_| s.to_string())?)))
                }
                _ => Err(s.to_string()),
            }
        })
        .collect()
}

/// The symbols a project asks for: the masters of the placements its parts' macros could
/// not map that it has no definition of; with `refresh` also those of its definitions, to
/// read them again.
pub fn needed(project: &crate::model::Project, refresh: bool) -> Vec<Wanted> {
    let defined = project.symbols.iter().filter(|_| refresh).filter_map(|s| {
        let mut key = s.key.strip_prefix("user:eplan-lib:")?.rsplitn(3, ':');
        let (variant, number, library) = (key.next()?.parse().ok()?, key.next()?, key.next()?);
        Some((library.to_string(), number.to_string(), Some(variant)))
    });
    let unresolved = unresolved(project.parts.iter().flat_map(|p| &p.eplan_variants).map(|v| &**v));
    let unresolved = unresolved.into_iter().filter(|w: &Wanted| refresh || !project.symbols.iter().any(|s| s.key == key(w)));
    let all: BTreeSet<Wanted> = defined.chain(unresolved).filter(|w| !w.0.is_empty() && !w.1.is_empty()).collect();
    all.into_iter().collect()
}

/// The masters (library, number and variant) of the placements that the decoded window
/// macro variants (as JSON, the `eplan_variants` of a part) could not map.
pub fn unresolved<'a>(variants: impl IntoIterator<Item = &'a serde_json::Value>) -> BTreeSet<Wanted> {
    variants
        .into_iter()
        .flat_map(|v| v["unresolved"].as_array().into_iter().flatten())
        .filter_map(|u| {
            let mut master = u["master"].as_str()?.rsplitn(3, '/');
            let (variant, number, library) = (master.next()?.parse().ok()?, master.next()?, master.next()?);
            Some((library.to_string(), number.to_string(), Some(variant)))
        })
        .filter(|w: &Wanted| !w.0.is_empty() && !w.1.is_empty())
        .collect()
}

/// The key of the definition of a wanted symbol variant (none: the first).
pub fn key(w: &Wanted) -> String {
    format!("user:eplan-lib:{}:{}:{}", w.0, w.1, w.2.unwrap_or_default())
}

/// The library an export of one symbol library (`.esl`) holds: the name of its root.
pub fn library_name(text: &str) -> Option<String> {
    root(text).filter(|e| e.attribute("Type") == Some("SymbolLibrary")).and_then(|e| e.attribute("Name").map(str::to_string))
}

/// The starts of the library blocks `O46` in `text`.
fn blocks(text: &str) -> impl Iterator<Item = usize> + '_ {
    text.match_indices("<O46").map(|(i, _)| i).filter(|&i| text[i + 4..].starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/'))
}

/// The definitions of the symbols `wanted` (all of them when it is empty) in the
/// project export `text`, and the wanted symbols that are not in it.
pub fn read(text: &str, wanted: &[Wanted]) -> Result<(Vec<UserSymbol>, Vec<String>), String> {
    let first = blocks(text).next().ok_or_else(|| tr("No symbol libraries in the EPLAN project export"))?;
    let library = library_name(&text[..first]);
    let libraries: Vec<String> = text[..first]
        .match_indices("<ESymLib ")
        .filter_map(|(i, _)| {
            let end = i + text[i..first].find('>')?;
            Some(xml::parse(&format!("{}/>", text[i..end].trim_end_matches('/'))).ok()?.attribute("Name")?.to_string())
        })
        .chain(library)
        .collect();
    // Each library from its `<O46` to its `</O46>` (an empty one to the end of its tag).
    let sections: Vec<(usize, usize)> = blocks(text)
        .map(|start| {
            let head = text[start..].find('>').map_or(text.len(), |h| start + h + 1);
            let end = if text[..head].ends_with("/>") { head } else { text[head..].find("</O46>").map_or(text.len(), |e| head + e) };
            (start, end)
        })
        .collect();
    // The blocks are matched to the table by position: a block too many or too few would
    // shift every later library.
    if libraries.len() != sections.len() {
        return Err(tr_fmt!("The EPLAN project export lists {} symbol libraries but has {} library blocks", libraries.len(), sections.len()));
    }
    let (mut out, mut found) = (Vec::new(), BTreeSet::new());
    let mut at = first;
    while let Some(start) = text[at..].find("<O20 ").map(|i| at + i) {
        let head = start + text[start..].find('>').ok_or_else(|| tr("Unterminated symbol record"))?;
        at = head + 1;
        let library = sections.partition_point(|s| s.0 < start).checked_sub(1).filter(|&n| start < sections[n].1);
        let Some(library) = library.and_then(|n| libraries.get(n)) else { continue };
        if text[..head].ends_with('/') {
            continue;
        }
        let number = xml::parse(&format!("{}/>", &text[start..head]))?.attribute("A242").unwrap_or_default().to_string();
        let asked: Vec<&Wanted> = wanted.iter().filter(|w| &w.0 == library && w.1 == number).collect();
        if !wanted.is_empty() && asked.is_empty() {
            continue;
        }
        let end = at + text[at..].find("</O20>").ok_or_else(|| tr("Unterminated symbol record"))? + "</O20>".len();
        let symbol = xml::parse(&text[start..end])?;
        at = end;
        let variants: Vec<&Element> = symbol.all("O45").collect();
        for (index, v) in variants.iter().enumerate() {
            if wanted.is_empty() || asked.iter().any(|w| w.2.is_none_or(|n| n == index)) {
                out.push(definition(library, &number, &symbol, index, v));
                found.insert((library.clone(), number.clone(), Some(index)));
            }
        }
        found.extend(asked.iter().filter(|w| w.2.is_none() && !variants.is_empty()).map(|w| (*w).clone()));
    }
    let missing = wanted
        .iter()
        .filter(|w| !found.contains(*w))
        .map(|(library, number, variant)| match variant {
            Some(v) => format!("{library}/{number}/{v}"),
            None => format!("{library}/{number}"),
        })
        .collect();
    Ok((out, missing))
}

/// Variant `index` of a symbol: EPLAN draws Y up, the definitions Y down.
fn definition(library: &str, number: &str, symbol: &Element, index: usize, variant: &Element) -> UserSymbol {
    let f = Frame { origin: P::default(), x: p(1., 0.), y: p(0., -1.) };
    let mut points: Vec<(u32, P, u8)> = variant
        .all("S48x823")
        .filter_map(|c| {
            let position = match c.attribute("A862") {
                Some(s) => xy(s)?,
                None => P::default(),
            };
            Some((c.attribute("A861")?.parse().ok()?, f.at(position), c.attribute("A863").and_then(|d| d.parse::<u8>().ok()).unwrap_or(0) & 15))
        })
        .collect();
    points.sort_by_key(|c| c.0);
    let mut prims = Vec::new();
    graphics(variant, f, &mut prims);
    let name = symbol.attribute("A241").unwrap_or_default();
    let description = openecraft_parts::language_text(symbol.child("P11").and_then(|p| p.attribute("P16011")).unwrap_or_default());
    let letter = u8::try_from(index).ok().filter(|i| *i < 26).map_or(index.to_string(), |i| char::from(b'A' + i).to_string());
    UserSymbol {
        key: format!("user:eplan-lib:{library}:{number}:{index}"),
        name: if description.is_empty() { format!("{name} ({letter})") } else { format!("{description} ({name}, {letter})") },
        library: library.into(),
        prims,
        pins: points.iter().map(|(i, q, _)| UserPin { pos: *q, label: (u64::from(*i) + 1).to_string(), internal: false, ..Default::default() }).collect(),
        pin_directions: points.iter().enumerate().filter(|(_, c)| c.2 != 0).map(|(k, c)| (k, c.2)).collect(),
        ..Default::default()
    }
}

/// The graphics of a variant, without its property placements (`S53x5`).
fn graphics(el: &Element, f: Frame, out: &mut Vec<Prim>) {
    for c in &el.children {
        if c.name.starts_with('P') || matches!(c.name.as_str(), "S53x5" | "S48x823") || c.attribute("A406") == Some("1") {
            continue;
        }
        match Reader::graphic(c, f) {
            Some(g) => out.push(g),
            None => graphics(c, f, out),
        }
    }
}

#[cfg(test)]
mod tests;
