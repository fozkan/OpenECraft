//! The missing-word list (`openecraft_core::translation`) as a file for a translator (roadmap F22.5): a row for each open
//! text with where it is used and a column for each target language, as CSV or Excel workbook, and the filled file read
//! back as a [`Proposal`]. The pages it is limited to are those of the exports ([`super::selected_pages`]).

use crate::interchange::{Action, FieldChange, Kind, Matched, Proposal, Row, OWN};
use crate::model::Project;
use crate::params::{optional, Args, Kind as ParamKind, Param};
use crate::translation::{self, normalize_code, placeholders, Dictionary, Place, Scope};
use crate::xlsx::{self, Cell};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use std::collections::{BTreeMap, BTreeSet};

pub const TARGET: Param = optional("target", ParamKind::Str, tr_const!("Target language code (default: a column for each target language)"));

/// The column with the places of a text; an import does not read it.
const USED_IN: &str = "used_in";

/// Most places of a text the file names; the rest is a number.
const PLACES: usize = 10;

/// The scope of the arguments `pages` and `working_section`; none when neither is given: the whole project.
pub fn scope(prj: &Project, a: &Args) -> Result<Option<Scope>, String> {
    // A host puts the ids of its pages in place of the name of the section.
    let given = |name: &str| a.value(name).is_some_and(|v| v.as_str().map_or(!v.is_null(), |s| !s.trim().is_empty()));
    if !given("pages") && !given("working_section") {
        return Ok(None);
    }
    Ok(Some(Scope::of_pages(prj, &super::selected_pages(prj, a)?)))
}

/// The list as rows, the header first: the source language, the places, each target language.
pub fn rows(prj: &Project, a: &Args) -> Result<Vec<Vec<String>>, String> {
    let langs = &prj.languages;
    let targets = match a.str("target").map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => vec![normalize_code(t).filter(|c| langs.targets.contains(c)).ok_or_else(|| tr_fmt!("{} is not a target language of the project", t))?],
        None => langs.targets.clone(),
    };
    let scope = scope(prj, a)?;
    let mut words: BTreeMap<String, Vec<Place>> = BTreeMap::new();
    for lang in &targets {
        for m in translation::missing_words_in(prj, lang, scope.as_ref()) {
            let places = words.entry(m.text).or_default();
            places.extend(m.places);
            places.sort();
            places.dedup();
        }
    }
    let mut out = vec![[langs.source.clone(), USED_IN.to_string()].into_iter().chain(targets.iter().cloned()).collect::<Vec<_>>()];
    let names = names(prj);
    for (text, places) in words {
        let translations: Vec<String> = targets.iter().map(|l| langs.lookup(&text, l).unwrap_or_default().into_owned()).collect();
        out.push([text, used_in(&names, &places)].into_iter().chain(translations).collect());
    }
    Ok(out)
}

/// The names of the pages, their symbols and the cables by id.
fn names(prj: &Project) -> BTreeMap<u64, String> {
    let pages = prj.pages.iter().flat_map(|p| p.symbols.iter().map(|s| (s.id, s.tag.clone())).chain([(p.id, crate::structure::page_full_name(p))]));
    pages.chain(prj.cables.iter().map(|c| (c.id, c.tag.clone()))).collect()
}

/// The places of a text for a person: the pages with the device there, the devices and cables, each once.
fn used_in(names: &BTreeMap<u64, String>, places: &[Place]) -> String {
    let name = |id: u64| names.get(&id).map(String::as_str).unwrap_or_default();
    let mut told = Vec::new();
    for at in places {
        let object = match at.kind {
            "symbol" | "cable" => at.object.parse().map(name).unwrap_or_default(),
            "page" | "text" => "",
            "project" => tr("Project"),
            _ => &at.object,
        };
        let page = at.page.map(name).unwrap_or_default();
        let text = [page, object].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
        if !text.is_empty() && !told.contains(&text) {
            told.push(text);
        }
    }
    let more = told.len().saturating_sub(PLACES);
    told.truncate(PLACES);
    let all = told.join(", ");
    if more > 0 { format!("{all} (+{more})") } else { all }
}

/// Whether a spreadsheet takes a CSV cell for a formula, or takes the mark of [`guarded`] off it.
fn is_formula(cell: &str) -> bool {
    cell.trim_start_matches('\'').starts_with(['=', '+', '-', '@', '\t', '\r'])
}

/// A cell of a CSV that no spreadsheet runs as a formula: `=A1` gets a `'` before it, which [`unguarded`] takes off.
fn guarded(cell: &str) -> String {
    if is_formula(cell) { format!("'{cell}") } else { cell.to_string() }
}

fn unguarded(cell: &str) -> &str {
    cell.strip_prefix('\'').filter(|c| is_formula(c)).unwrap_or(cell)
}

/// The rows as CSV for spreadsheets, with a byte order mark.
pub fn csv(rows: &[Vec<String>]) -> String {
    let cell = |c: &String| {
        let c = guarded(c);
        if c.contains([';', ',', '"', '\n', '\r']) { format!("\"{}\"", c.replace('"', "\"\"")) } else { c }
    };
    let lines = rows.iter().map(|r| r.iter().map(cell).collect::<Vec<_>>().join(";") + "\n").collect::<String>();
    format!("\u{feff}{lines}")
}

/// The rows as an Excel workbook. Its cells are texts, which Excel never runs.
pub fn workbook(rows: Vec<Vec<String>>) -> Vec<u8> {
    xlsx::write_exact(&[("Missing words".into(), rows)])
}

/// The cells of the CSV or the first sheet of the workbook `bytes`.
fn read(bytes: &[u8]) -> Result<Vec<Vec<Cell>>, String> {
    if bytes.starts_with(b"PK") {
        return Ok(xlsx::read_cells(bytes)?.into_iter().next().map(|(_, rows)| rows).unwrap_or_default());
    }
    // Excel writes a CSV in the code page of the computer unless told otherwise.
    let text = std::str::from_utf8(bytes).map_or_else(|_| crate::charset::windows_1252(bytes), String::from);
    Ok(xlsx::rows_of_csv(&text).into_iter().map(|r| r.into_iter().map(|c| Cell::Text(unguarded(&c).to_string())).collect()).collect())
}

/// What importing the filled list `bytes` would change: a row for each text of the file with the translations that are new
/// or other than the project's. A translation a person set in the project since stays unless the conflict is overwritten,
/// a machine-made one is replaced. A text the project does not use (any more) or does not translate is listed, and so is a
/// cell that cannot be taken; an empty cell changes nothing.
pub fn propose(prj: &Project, bytes: &[u8]) -> Result<Proposal, String> {
    let langs = &prj.languages;
    let mut table = read(bytes)?.into_iter().filter(|r| r.iter().any(|c| *c != Cell::Text(String::new())));
    let header: Vec<String> = table.next().ok_or_else(|| tr("The file is empty").to_string())?.into_iter().map(|c| if let Cell::Text(t) = c { t.trim().to_string() } else { String::new() }).collect();
    let source = header.first().map(String::as_str).unwrap_or_default();
    if normalize_code(source).as_ref() != Some(&langs.source) {
        return Err(tr_fmt!("The first column has to be the source language of the project, {}; it is \"{}\"", langs.source, source));
    }
    let mut out = Proposal { system: OWN.into(), ..Default::default() };
    let mut columns: Vec<(usize, String)> = Vec::new();
    for (i, h) in header.iter().enumerate().skip(1).filter(|(_, h)| !h.is_empty() && *h != USED_IN) {
        match normalize_code(h) {
            Some(c) if columns.iter().any(|(_, l)| *l == c) => return Err(tr_fmt!("The file has more than one column {}", c)),
            Some(c) if langs.targets.contains(&c) => columns.push((i, c)),
            Some(c) => out.left_out.push(tr_fmt!("{} is not a target language of the project", c)),
            None => _ = out.ignored.insert(h.clone()),
        }
    }
    let rows: Vec<(String, Vec<Cell>)> = table.map(|r| (if let Some(Cell::Text(t)) = r.first() { t.trim().to_string() } else { String::new() }, r)).filter(|(t, _)| !t.is_empty()).collect();
    let texts: Dictionary = rows.iter().map(|(t, _)| (t.clone(), BTreeMap::new())).collect();
    let used = translation::entries_in_use(prj, &texts);
    let mut seen = BTreeSet::new();
    for (text, cells) in &rows {
        let mut row = Row { kind: Kind::Text, key: text.clone(), foreign: String::new(), action: Action::Ambiguous, object: None, matched: None, changes: Vec::new(), reason: String::new(), records_key: false };
        if !seen.insert(text) {
            row.reason = tr("The file has this text more than once; the first row counts").into();
        } else if !used.contains(text) {
            row.reason = tr("No text of the project reads like this; it was changed or deleted since the export").into();
        } else if langs.keeps(text) {
            row.reason = tr("The text is on the list of the texts that are not translated").into();
        } else {
            row.matched = Some(Matched::Key);
            for (i, lang) in &columns {
                match translated(text, cells.get(*i)) {
                    Ok(None) => {}
                    Ok(Some(new)) => {
                        let old = langs.lookup(text, lang).unwrap_or_default().into_owned();
                        if old != new {
                            row.changes.push(FieldChange { field: lang.clone(), conflict: !old.is_empty() && !langs.is_machine(text, lang), old, new });
                        }
                    }
                    Err(why) => out.left_out.push(format!("{lang}: {why}")),
                }
            }
            row.action = if row.changes.is_empty() { Action::Unchanged } else { Action::Change };
        }
        out.rows.push(row);
    }
    Ok(out)
}

/// The translation of `text` in a cell as one line, none for an empty one; or why it cannot be taken.
fn translated(text: &str, cell: Option<&Cell>) -> Result<Option<String>, String> {
    let t = match cell {
        None => return Ok(None),
        Some(Cell::Text(t)) => t.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" "),
        Some(Cell::Formula(c) | Cell::Error(c)) => return Err(tr_fmt!("The cell of \"{}\" is a formula without a text: {}", text, c)),
    };
    if t.is_empty() {
        return Ok(None);
    }
    placeholders::check(text, &t)?;
    if !translation::usable(text, &t) {
        return Err(tr_fmt!("The translation \"{}\" lacks a placeholder of \"{}\"", t, text));
    }
    Ok(Some(t))
}

/// Writes the chosen rows of a [`propose`]d import into the dictionary as translations of a person; a conflict stays.
pub fn apply(prj: &mut Project, proposal: &Proposal) {
    for row in proposal.rows.iter().filter(|r| r.action == Action::Change) {
        for c in row.changes.iter().filter(|c| !c.conflict) {
            translation::set(prj, &row.key, &c.field, &c.new);
        }
    }
}

#[cfg(test)]
mod tests;
