//! The function texts of the functions of one device, to bring them into line (roadmap F04.7).

use crate::frame::PlotFrame;
use crate::model::released::Refusal;
use crate::model::{Project, SymbolInst};
use crate::{frame, functions, properties, representation, structure};
use openecraft_i18n::tr_fmt;
use std::collections::{BTreeMap, HashMap};

/// A function of the device with its function text.
#[derive(Clone, Debug, PartialEq)]
pub struct FunctionText {
    pub id: u64,
    /// The name of its function definition.
    pub definition: String,
    /// The key of its representation type.
    pub representation: &'static str,
    /// Its designation, that of a terminal or a PLC point.
    pub label: String,
    pub pins: Vec<String>,
    /// Where it is placed, as a cross reference with the whole page name.
    pub position: String,
    /// The text entered.
    pub text: String,
    /// What the page shows without a text entered: the path function text of the column.
    pub inherited: String,
    /// It, or a further placement of it, is on a released page: its text stays.
    pub released: bool,
}

fn is_function(prj: &Project, s: &SymbolInst, tag: &str) -> bool {
    s.tag == tag && !s.is_placement() && !s.is_cable_symbol() && prj.symbol(&s.sym).is_some_and(|d| d.func.has_tag())
}

/// The released pages by the functions they show, a function of a further placement too.
fn released_pages(prj: &Project) -> HashMap<u64, Vec<u64>> {
    let mut out: HashMap<u64, Vec<u64>> = HashMap::new();
    for page in prj.pages.iter().filter(|p| p.locked) {
        for s in &page.symbols {
            out.entry(if s.is_placement() { s.function } else { s.id }).or_default().push(page.id);
        }
    }
    out
}

/// The functions of the device `tag` in the order of the pages. A further placement shows
/// the text of its function and has no row.
pub fn of_device(prj: &Project, tag: &str) -> Vec<FunctionText> {
    let released = released_pages(prj);
    let row = |s: &SymbolInst, p: usize, at: &PlotFrame| {
        let text = prj.function_of(s).function_text.clone();
        FunctionText {
            id: s.id,
            definition: functions::of_symbol(prj, s).map(|d| d.title()).unwrap_or_default(),
            representation: representation::placed_type(prj, p, s).key,
            label: s.label.clone(),
            pins: s.pins.iter().filter(|p| !p.is_empty()).cloned().collect(),
            position: format!("{}{}", structure::page_designation(&prj.pages[p]), frame::cross_reference_in(prj, at, p, &prj.pages[p].name, s.pos, false)),
            inherited: if text.is_empty() { properties::shown_function_text(prj, p, s).to_string() } else { String::new() },
            text,
            released: released.contains_key(&s.id),
        }
    };
    frame::with_column_offsets(prj, || {
        let mut out = Vec::new();
        for (i, page) in prj.pages.iter().enumerate() {
            let own: Vec<&SymbolInst> = page.symbols.iter().filter(|s| is_function(prj, s, tag)).collect();
            if !own.is_empty() {
                let at = frame::page_frame(prj, i);
                out.extend(own.into_iter().map(|s| row(s, i, &at)));
            }
        }
        out
    })
}

/// Enters function texts of functions of the device `tag` and gives the ids of those changed. Refused as a whole for a
/// function that is not one of the device, and for a change of one a released page shows.
pub fn set(prj: &mut Project, tag: &str, texts: &[(u64, String)]) -> Result<Vec<u64>, String> {
    // Where each function of the device is, no further placement among them.
    let mut places: HashMap<u64, (usize, usize)> = HashMap::new();
    for (pi, page) in prj.pages.iter().enumerate() {
        places.extend(page.symbols.iter().enumerate().filter(|(_, s)| is_function(prj, s, tag)).map(|(i, s)| (s.id, (pi, i))));
    }
    let mut changes: BTreeMap<u64, ((usize, usize), &str)> = BTreeMap::new();
    for (id, text) in texts {
        let &(page, i) = places.get(id).ok_or_else(|| tr_fmt!("{} is no function of {}", id, tag))?;
        if prj.function_of(&prj.pages[page].symbols[i]).function_text == *text {
            changes.remove(id);
        } else {
            changes.insert(*id, ((page, i), text));
        }
    }
    let released = released_pages(prj);
    let shown: Vec<u64> = changes.keys().filter_map(|id| released.get(id)).flatten().copied().collect();
    if !shown.is_empty() {
        return Err(Refusal::of(prj, shown).refuse());
    }
    for &((page, i), text) in changes.values() {
        prj.pages[page].symbols.get_mut(i).expect("found above").function_text = text.to_string();
    }
    Ok(changes.into_keys().collect())
}

/// Gives every function of the device `tag` the function text `text`, apart from those a released page shows. Gives
/// the ids of the functions changed and of those left out.
pub fn set_all(prj: &mut Project, tag: &str, text: &str) -> Result<(Vec<u64>, Vec<u64>), String> {
    let (kept, open): (Vec<_>, Vec<_>) = of_device(prj, tag).into_iter().filter(|r| r.text != text).partition(|r| r.released);
    let texts: Vec<(u64, String)> = open.into_iter().map(|r| (r.id, text.to_string())).collect();
    Ok((set(prj, tag, &texts)?, kept.into_iter().map(|r| r.id).collect()))
}

#[cfg(test)]
mod tests;
