//! The symbols of the export of an EPLAN symbol library (`.esl`) or project (`.epj`) as an import into the open project
//! (#2692): a library holds thousands, so each symbol is a row to choose, with all its variants. A variant the project
//! has a definition of stays as it is there; `import_eplan_symbol_definitions` replaces one.

use openecraft_core::charset::xml_text;
use openecraft_core::interchange::{Action, Kind, Proposal, Row};
use openecraft_core::model::Project;
use openecraft_core::symlib::ema::definitions;
use openecraft_core::symlib::UserSymbol;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{HashMap, HashSet};

/// The row of a definition: its library and number (`LAMPS/5` of `user:eplan-lib:LAMPS:5:0`).
fn row_key(d: &UserSymbol) -> String {
    let symbol = d.key.rsplit_once(':').map_or(d.key.as_str(), |(symbol, _)| symbol);
    format!("{}/{}", d.library, symbol.rsplit(':').next().unwrap_or_default())
}

/// What importing the export `bytes` would add. The symbols the parts of the project wait for are ticked when the file
/// has some, else all.
pub fn propose(prj: &Project, bytes: &[u8]) -> Result<Proposal, String> {
    let (mut symbols, _) = definitions::read(&xml_text(bytes), &[])?;
    let mut seen = HashSet::new();
    symbols.retain(|d| seen.insert(d.key.clone()));
    if symbols.is_empty() {
        return Err(tr("The file holds no symbols: export the symbol library itself in EPLAN").into());
    }
    let own: HashMap<&str, &UserSymbol> = prj.symbols.iter().map(|d| (d.key.as_str(), d)).collect();
    let wanted: HashSet<String> = definitions::needed(prj, false).iter().map(definitions::key).collect();
    let mut out = Proposal { system: "EPLAN".into(), ..Default::default() };
    // The variants of each symbol, the symbols in the order of the file.
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut variants: Vec<(String, Vec<&UserSymbol>)> = Vec::new();
    for d in &symbols {
        let key = row_key(d);
        let i = *at.entry(key.clone()).or_insert_with(|| {
            variants.push((key, Vec::new()));
            variants.len() - 1
        });
        variants[i].1.push(d);
    }
    let mut other = 0;
    for (key, variants) in variants {
        let differs = |d: &&UserSymbol| own.get(d.key.as_str()).is_some_and(|o| (&o.prims, &o.pins, &o.pin_directions) != (&d.prims, &d.pins, &d.pin_directions));
        other += usize::from(variants.iter().any(differs));
        if variants.iter().any(|d| wanted.contains(&d.key)) {
            out.ticked.insert(key.clone());
        }
        let action = if variants.iter().all(|d| own.contains_key(d.key.as_str())) { Action::Unchanged } else { Action::Add };
        let reason = match variants[..] {
            [first, .., last] => format!("{} – {}", first.name, last.name),
            _ => variants[0].name.clone(),
        };
        out.rows.push(Row { kind: Kind::Symbol, key, foreign: String::new(), action, object: None, matched: None, changes: Vec::new(), reason, records_key: false });
    }
    out.notes.push(tr("A ticked symbol goes into the project with all its variants: tick only the symbols you need of a large library.").into());
    if !out.ticked.is_empty() {
        out.notes.push(tr_fmt!("{} symbols the parts of the project wait for are ticked. Import the parts again afterwards to use them.", out.ticked.len()));
    }
    let lacking = wanted.iter().filter(|key| !seen.contains(*key)).count();
    if lacking > 0 {
        out.notes.push(tr_fmt!("{} symbol variants the parts of the project wait for are not in the file", lacking));
    }
    if other > 0 {
        out.notes.push(tr_fmt!("{} symbols are drawn differently in the project and stay as they are there", other));
    }
    out.symbols = symbols;
    Ok(out)
}

/// Adds the definitions of the chosen rows that the project does not have.
pub fn apply(prj: &mut Project, proposal: &Proposal) {
    let chosen: HashSet<&str> = proposal.rows.iter().filter(|r| r.action == Action::Add).map(|r| r.key.as_str()).collect();
    let own: HashSet<&str> = prj.symbols.iter().map(|d| d.key.as_str()).collect();
    let new: Vec<UserSymbol> = proposal.symbols.iter().filter(|d| chosen.contains(row_key(d).as_str()) && !own.contains(d.key.as_str())).cloned().collect();
    prj.symbols.extend(new);
}

#[cfg(test)]
mod tests;
