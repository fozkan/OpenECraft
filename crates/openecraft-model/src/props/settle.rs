//! What the merge of a branch leaves to settle where one side changed the standards and the other what refers to their
//! items ([`settle_choices`]).

use super::{names_by_id, place_again, scheme, scheme_id, Scheme, KIND};
use crate::model::{Page, Project, SymbolInst};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The symbols of a page, also those of options that are switched off.
fn symbols_of(pg: &Page) -> impl Iterator<Item = &SymbolInst> {
    pg.symbols.iter().chain(pg.switched_off.iter().flat_map(|s| s.item.symbols()))
}

fn symbols_of_mut(pg: &mut Page) -> impl Iterator<Item = &mut SymbolInst> {
    pg.symbols.iter_mut().chain(pg.switched_off.iter_mut().flat_map(|s| s.item.symbols_mut()))
}

/// Settles `merged`, made of the two `sides`: a reference by library ID whose item is gone gets the ID of the item its key
/// is found as now, and a symbol is placed again by its arrangement where no side placed it by that one. Released
/// pages stay as they are; the check `standards` names what is left.
pub fn settle_choices(merged: &mut Project, sides: [&Project; 2]) {
    follow(merged, sides);
    place(merged, sides);
}

/// The ID of the item the key of the reference `r` is found as now, when the item with the ID `r` is gone.
fn heir(merged: &Project, sides: [&Project; 2], kind: &str, r: &str) -> Option<String> {
    if r.is_empty() || merged.key_of_id(kind, r).is_some() {
        return None;
    }
    merged.id_of_key(kind, &sides.iter().find_map(|side| side.key_of_id(kind, r))?)
}

fn follow(merged: &mut Project, sides: [&Project; 2]) {
    let of_symbols = merged.whole_pages().flat_map(symbols_of).map(|s| &s.scheme);
    let db = &merged.property_db;
    let used: BTreeSet<&String> = of_symbols.chain(db.symbol_schemes.values()).chain(db.functions.iter().map(|d| &d.scheme)).collect();
    // A built-in arrangement has an ID no library lists.
    let lost = used.into_iter().filter(|r| scheme(merged, r).is_none());
    let heirs: BTreeMap<String, String> = lost.filter_map(|r| Some((r.clone(), heir(merged, sides, KIND, r)?))).collect();
    if !heirs.is_empty() {
        let to_heir = |r: &mut String| {
            if let Some(id) = heirs.get(r) {
                *r = id.clone();
            }
        };
        let editable = merged.editable_pages();
        let uses = |pg: &Page| editable.contains(&pg.id) && symbols_of(pg).any(|s| heirs.contains_key(&s.scheme));
        merged.whole_pages_mut_if(uses).flat_map(symbols_of_mut).for_each(|s| to_heir(&mut s.scheme));
        merged.property_db.symbol_schemes.values_mut().for_each(to_heir);
        merged.property_db.functions.iter_mut().for_each(|d| to_heir(&mut d.scheme));
    }
    let check = heir(merged, sides, "check_scheme", &merged.check_settings.scheme_id);
    let style = heir(merged, sides, "revision_style", &merged.revision_marking.style);
    let index = heir(merged, sides, "revision_index_scheme", &merged.revision_marking.index_scheme);
    let comparison = heir(merged, sides, "comparison_scheme", &merged.scheme_bundles.comparison);
    let import = heir(merged, sides, "import_scheme", &merged.scheme_bundles.import);
    let (marking, used) = (&mut merged.revision_marking, &mut merged.scheme_bundles);
    for (r, id) in [(&mut merged.check_settings.scheme_id, check), (&mut marking.style, style), (&mut marking.index_scheme, index), (&mut used.comparison, comparison), (&mut used.import, import)] {
        if let Some(id) = id {
            *r = id;
        }
    }
}

/// An arrangement as it is now, the ID to refer to it by, and whether each side has the same one.
struct Now {
    scheme: Scheme,
    id: String,
    same: [bool; 2],
}

fn place(merged: &mut Project, sides: [&Project; 2]) {
    let alike = |a: &Scheme, b: &Scheme| (&a.entries, &a.pin_labels, &a.contact_image) == (&b.entries, &b.pin_labels, &b.contact_image);
    let used: BTreeSet<&String> = merged.whole_pages().filter(|pg| merged.page_editable(pg)).flat_map(symbols_of).map(|s| &s.scheme).filter(|r| !r.is_empty()).collect();
    let by_id = names_by_id(merged);
    let mut changed = BTreeMap::<String, Now>::new();
    for r in used {
        let Some(now) = scheme(merged, r) else { continue };
        // A side without the arrangement placed no symbol by it.
        let of_side = sides.map(|side| scheme(side, r).or_else(|| scheme(side, &now.name)));
        if of_side.iter().flatten().any(|was| !alike(now, was)) {
            let id = if by_id.contains_key(r) { r.clone() } else { scheme_id(merged, now) };
            changed.insert(r.clone(), Now { scheme: now.clone(), id, same: of_side.map(|was| was.is_some_and(|was| alike(now, was))) });
        }
    }
    if changed.is_empty() {
        return;
    }
    let placed = sides.map(|side| side.whole_pages().flat_map(symbols_of).filter(|s| !s.scheme.is_empty()).map(|s| (s.id, s)).collect::<HashMap<u64, &SymbolInst>>());
    let table = merged.symbol_table();
    // As a side with this arrangement has it: placed by it there, and perhaps turned since.
    let settled = |s: &SymbolInst, now: &Now| {
        let as_there = |was: &&SymbolInst| (&was.scheme, &was.props, &was.pin_text, &was.contact_text) == (&s.scheme, &s.props, &s.pin_text, &s.contact_text);
        (0..2).any(|i| now.same[i] && placed[i].get(&s.id).is_some_and(as_there))
    };
    let to_place = |s: &SymbolInst| changed.get(&s.scheme).filter(|now| !settled(s, now));
    let editable = merged.editable_pages();
    let uses = |pg: &Page| editable.contains(&pg.id) && symbols_of(pg).any(|s| to_place(s).is_some());
    for s in merged.whole_pages_mut_if(uses).flat_map(symbols_of_mut) {
        if let Some(now) = to_place(s) {
            place_again(&table, s, &now.scheme, &now.id);
        }
    }
}
