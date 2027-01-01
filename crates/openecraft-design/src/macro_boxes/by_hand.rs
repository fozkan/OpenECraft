//! What was changed by hand on the page of a configuration since it was generated (roadmap 2.24, decision 11): its box
//! holds fingerprints of what was generated, of the drawing as a whole and of the data of each device and cable. Left
//! out are ids, device and cable tags, wire numbers, the numbers of terminals and plug pins, the addresses of PLC
//! points and whatever else numbering writes, so that numbering is no change by hand. Each symbol and text has one of
//! its own ([`Prints`]), so that a page can follow its configuration around those that were changed.

use super::change::numbered;
use super::{hash, MacroBox};
use crate::model::macro_box::{Print, Prints};
use crate::model::properties::ValueMap;
use crate::model::connection::ConnectionKey;
use crate::model::{Cable, ConnDef, Page, Project, SymbolInst};
use crate::structure::tag_fields::{self, Kind};
use crate::structure::Dt;
use crate::{ops, placements, properties};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The data of a device or a cable that the items of a generated page name.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub tag: String,
    pub cable: bool,
    /// The hidden id of the device, or that of the cable; it stays when the tag changes.
    pub id: u64,
    print: u64,
    /// Its place in the box, if that is known.
    at: Option<usize>,
    /// Whether it was changed since the page was generated.
    pub by_hand: bool,
}

/// What was changed by hand on a generated page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edits {
    /// More than single symbols and texts: a wire, a graphic, which device a symbol belongs to, or something that
    /// cannot be told because the box has no fingerprints of its parts. The page can only stay as it is.
    pub page: bool,
    pub description: bool,
    /// The symbols and texts, by the keys of the box; those that were deleted too.
    pub children: BTreeSet<String>,
}

impl Edits {
    /// The items of the box `b` that were changed or deleted.
    pub fn items(&self, b: &MacroBox) -> BTreeSet<u64> {
        self.children.iter().filter_map(|key| b.children.get(key)).map(|c| c.item).collect()
    }

    pub fn is_empty(&self) -> bool {
        !self.page && !self.description && self.children.is_empty()
    }

    /// Whether the child `key` was changed; empty: the description.
    pub fn has(&self, key: &str) -> bool {
        if key.is_empty() { self.description } else { self.children.contains(key) }
    }

    /// Without the children `keys` (empty: the description).
    pub fn without(mut self, keys: &BTreeSet<String>) -> Edits {
        self.description &= !keys.contains("");
        self.children.retain(|key| !keys.contains(key));
        self
    }
}

/// Notes in the box of the generated page `page_i` what it has now as generated. The devices and cables `by_hand`
/// (their ids, [`Row::id`]) go on being changed by hand, and so do the `items` of the page and with `description` its
/// description; an item that is gone was deleted by hand.
pub fn note_generated(prj: &mut Project, page_i: usize, by_hand: &BTreeSet<u64>, items: &BTreeSet<u64>, description: bool) {
    let Some(mut b) = prj.pages[page_i].generated_box().cloned() else { return };
    let page = &prj.pages[page_i];
    b.prints = prints(prj, page, &b);
    for (key, child) in b.children.iter().filter(|(key, _)| !b.detached.contains_key(*key)) {
        let print = b.prints.children.entry(key.clone()).or_default();
        if items.contains(&child.item) {
            print.own = 0;
        }
    }
    if description {
        b.prints.description = 0;
    }
    // As a whole it is only what was generated if nothing was changed.
    let kept = description || b.prints.children.values().any(|p| p.own == 0);
    b.drawn = if kept { 0 } else { fingerprint(prj, page, &b) };
    b.rows = named_rows(prj, page, &b).into_iter().map(|r| if by_hand.contains(&r.id) { 0 } else { r.print }).collect();
    if let Some(x) = prj.pages[page_i].macro_boxes.iter_mut().find(|x| x.id == b.id) {
        (x.drawn, x.rows, x.prints) = (b.drawn, b.rows, b.prints);
    }
}

/// Gives what was changed by hand (`edits`) on the page `page_i`, whose drawing is that of the box `was`, the fingerprints
/// it had there: it is found again as before.
pub fn keep_prints(prj: &mut Project, page_i: usize, was: &MacroBox, edits: &Edits) {
    let Some(b) = prj.pages[page_i].macro_boxes.iter_mut().find(|b| b.id == was.id) else { return };
    if edits.description {
        b.prints.description = was.prints.description;
    }
    for key in &edits.children {
        if let (Some(print), Some(old)) = (b.prints.children.get_mut(key), was.prints.children.get(key)) {
            print.clone_from(old);
        }
    }
}

/// Takes the children `keys` (empty: the description) of the box of `page` out of the generated set. What else was
/// changed by hand is told as before. Nothing but the mark is written: a run in another branch writes the rest.
pub fn detach(page: &mut Page, keys: &BTreeSet<String>) {
    if let Some(b) = page.generated_box_mut() {
        b.detached.extend(keys.iter().map(|key| (key.clone(), true)));
    }
}

/// Notes the data of the devices and cables of the generated page `page_i` as generated, but that of `by_hand` (their
/// ids); what was changed on the page goes on being changed.
pub fn note_rows(prj: &mut Project, page_i: usize, by_hand: &BTreeSet<u64>) {
    let page = &prj.pages[page_i];
    let Some(mut b) = page.generated_box().cloned() else { return };
    for row in rows(prj, page) {
        if let Some(print) = row.at.and_then(|at| b.rows.get_mut(at)) {
            *print = if by_hand.contains(&row.id) { 0 } else { row.print };
        }
    }
    if let Some(x) = prj.pages[page_i].macro_boxes.iter_mut().find(|x| x.id == b.id) {
        x.rows = b.rows;
    }
}

/// Whether something that was generated on `page` was changed or deleted since. A page without a note counts as
/// changed.
pub fn is_changed(prj: &Project, page: &Page) -> bool {
    page.generated_box().is_none_or(|b| b.drawn == 0 || b.drawn != fingerprint(prj, page, b))
}

/// What of the generated `page` was changed by hand ([`is_changed`]).
pub fn edits(prj: &Project, page: &Page) -> Edits {
    if !is_changed(prj, page) {
        return Edits::default();
    }
    let Some(b) = page.generated_box().filter(|b| !b.prints.is_empty()) else { return Edits { page: true, ..Default::default() } };
    // What a project option switches off is not deleted.
    if page.switched_off_items().iter().any(|s| b.generated_items().contains(&s.item.id())) {
        return Edits { page: true, ..Default::default() };
    }
    let now = prints(prj, page, b);
    let is = |was: u64, now: Option<u64>| was != 0 && Some(was) == now;
    let children = b.prints.children.iter().filter(|(key, _)| !b.is_detached(key)).filter(|(key, was)| !is(was.own, now.children.get(*key).map(|p| p.own))).map(|(key, _)| key.clone()).collect();
    let mut edits = Edits { page: !is(b.prints.others, Some(now.others)) || places(page, b).is_none(), description: !b.is_detached("") && !is(b.prints.description, Some(now.description)), children };
    // Changed, but nothing says where; what was taken out since is no change.
    edits.page |= b.drawn != 0 && b.detached.is_empty() && !edits.description && edits.children.is_empty();
    edits
}

/// What was changed by hand and stayed when the page followed: whether its description did, and the keys of its symbols
/// and texts.
pub fn kept(page: &Page) -> (bool, Vec<&str>) {
    let Some((b, p)) = page.generated_box().map(|b| (b, &b.prints)).filter(|(_, p)| !p.is_empty()) else { return (false, Vec::new()) };
    (p.description == 0 && !b.is_detached(""), p.children.iter().filter(|(key, p)| p.own == 0 && !b.is_detached(key)).map(|(key, _)| key.as_str()).collect())
}

/// Whether the item `id` is gone from `page`; one that a project option switches off is not.
pub fn is_deleted(page: &Page, id: u64) -> bool {
    !ops::all_ids(page).contains(&id) && page.switched_off_items().iter().all(|s| s.item.id() != id)
}

/// Whether the user put something on the generated `page`: an item, a reference drawing, a property of the page, or a
/// comment or markup of a review.
pub fn has_own(prj: &Project, page: &Page) -> bool {
    !own_items(page).is_empty() || has_more(prj, page)
}

/// Whether the generated `page` has something of the user that is no item drawn on it ([`own_items`]), or something that
/// was taken out of the generated set.
pub fn has_more(prj: &Project, page: &Page) -> bool {
    let ids = ops::all_ids(page);
    page.generated_box().is_some_and(|b| b.detached.keys().any(|key| if key.is_empty() { !page.description.is_empty() } else { b.children.get(key).is_some_and(|c| ids.contains(&c.item)) }))
        || page.conn_defs.iter().any(|c| c.planned().is_some())
        || !page.switched_off_items().is_empty()
        || !page.graphics().ref_drawings().is_empty()
        || !texts(prj, page.id, &page.values.to_map(), &[]).is_empty()
        || prj.review.comments.iter().any(|c| c.page == page.id && !c.deleted)
        || prj.review.markups.iter().any(|m| m.page == page.id && !m.deleted)
}

/// The items of the generated `page` the generator does not have: drawn by hand, or taken out of the generated set.
pub fn own_items(page: &Page) -> Vec<u64> {
    let generated = page.generated_box().map(MacroBox::generated_items).unwrap_or_default();
    ops::all_ids(page).into_iter().filter(|id| !generated.contains(id)).collect()
}

/// The tag of a device that symbols of `page` have in another way than they were generated: two devices are one now, or
/// one is two. Which was which nothing tells.
pub fn mixed_device(page: &Page) -> Option<&str> {
    let b = page.generated_box()?;
    let (mut tags, mut names) = (BTreeMap::new(), BTreeMap::new());
    b.prints.children.iter().filter(|(key, p)| (p.own != 0 || !p.device.is_empty()) && !b.is_detached(key)).find_map(|(key, p)| {
        let s = page.symbols.iter().find(|s| b.children.get(key).is_some_and(|c| c.item == s.id))?;
        let (name, tag) = (p.device.as_str(), device_of(s));
        let same = name.is_empty() == tag.is_empty() && (name.is_empty() || (*tags.entry(tag).or_insert(name) == name && *names.entry(name).or_insert(tag) == tag));
        (!same).then_some(if tag.is_empty() { s.label.as_str() } else { tag })
    })
}

/// What stands on the generated `page`, by the ids of its items: their fields without what numbering writes, those of a
/// symbol with its values, and the cables by their tags.
pub fn contents(prj: &Project, page: &Page) -> BTreeMap<u64, BTreeMap<String, String>> {
    let Some(b) = page.generated_box() else { return BTreeMap::new() };
    let items = Items::named(page, b);
    let text = |v: &Value| v.as_str().map_or_else(|| v.to_string(), String::from);
    let flat = |v: Value| {
        let mut out = BTreeMap::new();
        for (key, v) in v.as_object().into_iter().flatten().filter(|(key, _)| !["device", "function", "block"].contains(&key.as_str())) {
            match v {
                Value::Object(values) if key == "values" => out.extend(values.iter().map(|(k, v)| (k.clone(), text(v)))),
                Value::Number(n) if key == "cable" => {
                    let at = n.as_u64().and_then(|n| usize::try_from(n).ok()?.checked_sub(1));
                    out.extend(at.and_then(|n| items.cables.get(n)).map(|tag| (key.clone(), tag.to_string())));
                }
                _ => drop(out.insert(key.clone(), text(v))),
            }
        }
        out
    };
    drawing(prj, page, &items).into_iter().map(|(id, v)| (id, flat(v))).collect()
}

/// Whether the children `keys` of the generated `page` (empty: the description), and with `whole` its other items, are as on
/// `made`, the first page of `other`, where the same drawing was just generated.
pub fn is_as_made(prj: &Project, page: &Page, other: &Project, keys: &BTreeSet<String>, whole: bool) -> bool {
    let (Some(b), Some(made)) = (page.generated_box(), other.pages.first()) else { return false };
    let Some(c) = made.generated_box() else { return false };
    let (mine, theirs) = (prints(prj, page, b), prints(other, made, c));
    let own = |p: &Prints, key: &str| p.children.get(key).map(|p| p.own);
    let same = |key: &String| if key.is_empty() { page.description == made.description } else { own(&mine, key) == own(&theirs, key) && own(&mine, key).is_some() };
    let sorted = |prj, page, b| {
        let mut all: Vec<String> = others_of(prj, page, b).into_iter().map(|(text, _)| text).collect();
        all.sort();
        all
    };
    keys.iter().all(same) && (!whole || sorted(prj, page, b) == sorted(other, made, c))
}

/// The devices and cables of `page` (ids as [`Row::id`]) whose data is that of the ones on the first page of `other`,
/// where the same drawing was just generated.
pub fn data_as_made(prj: &Project, page: &Page, other: &Project) -> BTreeSet<u64> {
    let (Some(b), Some(made)) = (page.generated_box(), other.pages.first()) else { return BTreeSet::new() };
    let Some(c) = made.generated_box() else { return BTreeSet::new() };
    let find = |page: &'_ Page, id: u64| page.symbols.iter().position(|s| s.id == id);
    let mut twins: BTreeMap<(bool, String), String> = BTreeMap::new();
    let mut twin = |cable: bool, tag: &str, other: &str| {
        if !tag.is_empty() && !other.is_empty() {
            twins.entry((cable, tag.into())).or_insert_with(|| other.into());
        }
    };
    for (key, child) in b.children.iter().filter(|(key, _)| !b.is_detached(key)) {
        if let (Some(s), Some(o)) = (find(page, child.item), c.children.get(key).and_then(|c| find(made, c.item))) {
            let (s, o) = (&page.symbols[s], &made.symbols[o]);
            twin(false, device_of(s), device_of(o));
            twin(true, cable_of(s), cable_of(o));
        }
    }
    let theirs = others_of(other, made, c);
    for (text, cable) in others_of(prj, page, b) {
        if let Some((_, o)) = theirs.iter().find(|(t, _)| *t == text) {
            twin(true, &cable, o);
        }
    }
    let (mine, theirs) = (Items::named(page, b), Items::named(made, c));
    let same = |(cable, tag): &(bool, String), o: &String| data(prj, tag, *cable, Some(&mine)) == data(other, o, *cable, Some(&theirs));
    twins.iter().filter(|(row, o)| same(row, o)).filter_map(|((cable, tag), _)| if *cable { prj.cable(tag).map(|c| c.id) } else { prj.device_id(tag) }).collect()
}

/// The generated items of `page` without a key, as they are drawn, each with the tag of its cable.
fn others_of(prj: &Project, page: &Page, b: &MacroBox) -> Vec<(String, String)> {
    let items = Items::others(page, b);
    let drawn = drawing(prj, page, &items).into_iter();
    drawn
        .map(|(_, mut v)| {
            let cable = v.as_object_mut().and_then(|v| v.remove("cable")).and_then(|n| n.as_u64()).unwrap_or(0);
            let tag = usize::try_from(cable).ok().and_then(|n| items.cables.get(n.checked_sub(1)?));
            (v.to_string(), tag.map_or(String::new(), |t| t.to_string()))
        })
        .collect()
}

/// Takes the numbers and data away that were typed for the generated lines of the page `page_i` and that no item of the
/// drawing has.
pub fn drop_typed(prj: &mut Project, page_i: usize) {
    let page = &mut prj.pages[page_i];
    let own = page.generated_box().map(MacroBox::generated_items).unwrap_or_default();
    for c in page.conn_defs.iter_mut().filter(|c| c.hidden && own.contains(&c.line) && !own.contains(&c.id)) {
        // Numbering needs no more of it.
        *c = ConnDef { id: c.id, pos: c.pos, line: c.line, t: c.t, hidden: true, number: std::mem::take(&mut c.number), ..Default::default() };
    }
}

/// The devices and cables the generated items of `page` name, in the order of the items. Which of them were changed can
/// only be told while the page tells which one is which ([`Edits::page`]); otherwise all of them count as changed.
pub fn rows(prj: &Project, page: &Page) -> Vec<Row> {
    let Some(b) = page.generated_box() else { return Vec::new() };
    if !b.prints.is_empty() {
        // A device all symbols of which were taken out is the user's.
        let own = Items::of(page, b);
        return named_rows(prj, page, b).into_iter().filter(|r| if r.cable { &own.cables } else { &own.devices }.contains(&r.tag.as_str())).collect();
    }
    let items = Items::of(page, b);
    let known = b.drawn != 0 && b.drawn == fingerprint(prj, page, b);
    rows_of(prj, b, &items, |n, _| known.then_some(n))
}

/// [`rows`] of a box with the fingerprints of its parts, also of what was taken out: the others keep their places.
fn named_rows(prj: &Project, page: &Page, b: &MacroBox) -> Vec<Row> {
    let places = places(page, b).unwrap_or_default();
    rows_of(prj, b, &Items::named(page, b), |_, row| places.get(&row).copied())
}

/// The devices and cables of `items`, with `place` telling where in the box each is by its number here, and by whether
/// it is a cable and its tag.
fn rows_of(prj: &Project, b: &MacroBox, items: &Items, place: impl Fn(usize, (bool, &str)) -> Option<usize>) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    for (tag, cable) in items.devices.iter().map(|t| (*t, false)).chain(items.cables.iter().map(|t| (*t, true))) {
        let id = if cable { prj.cable(tag).map(|c| c.id) } else { prj.device_id(tag) };
        let print = hash(&data(prj, tag, cable, Some(items)).to_string());
        let at = place(out.len(), (cable, tag));
        let by_hand = at.and_then(|at| b.rows.get(at)) != Some(&print);
        out.push(Row { tag: tag.into(), cable, id: id.unwrap_or_default(), print, at, by_hand });
    }
    out
}

/// The device or cable of the box `b` that is still in the project although nothing draws it: told by its data, which is
/// as it was generated, so that one the user planned under the same tag is not taken. `tag` is the one the macro gives
/// it; it can have got another number, which is only clear when none of the `others` that are missing too is of its kind.
pub(super) fn left_over(prj: &Project, page: &Page, b: &MacroBox, cable: bool, tag: &str, others: &BTreeSet<String>) -> Option<String> {
    let items = Items::named(page, b);
    let drawn: BTreeSet<&str> = prj.whole_pages().flat_map(|p| &p.symbols).map(|s| s.tag.as_str()).collect();
    let is = |t: &str| {
        let free = if cable { !crate::ops::cable_in_use(prj, t) } else { !drawn.contains(t) };
        free && b.rows.contains(&hash(&data(prj, t, cable, Some(&items)).to_string()))
    };
    let kind = |t: &str| {
        let dt = Dt::parse(t);
        (dt.structure(), crate::structure::letters_of(&dt.name))
    };
    let all: BTreeSet<&str> = if cable { prj.cables.iter().map(|c| c.tag.as_str()).collect() } else { prj.unplaced_tags().collect() };
    if all.contains(tag) && is(tag) {
        return Some(tag.into());
    }
    if others.iter().any(|t| t != tag && kind(t) == kind(tag)) {
        return None;
    }
    let mut like = all.into_iter().filter(|t| kind(t) == kind(tag) && is(t));
    like.next().filter(|_| like.next().is_none()).map(String::from)
}

/// The places in the box `b` of the devices and cables of `page`, by whether it is a cable and the tag; `None` if an
/// item belongs to another one than it did, or one has no place.
fn places<'a>(page: &'a Page, b: &'a MacroBox) -> Option<BTreeMap<(bool, &'a str), usize>> {
    let mut tags: BTreeMap<(bool, &str), &str> = BTreeMap::new();
    let mut names: BTreeMap<&str, (bool, &str)> = BTreeMap::new();
    let mut same = |name: &'a str, cable: bool, tag: &'a str| {
        if name.is_empty() || tag.is_empty() {
            return name.is_empty() && tag.is_empty();
        }
        *tags.entry((cable, tag)).or_insert(name) == name && *names.entry(name).or_insert((cable, tag)) == (cable, tag)
    };
    for (key, print) in b.prints.children.iter().filter(|(key, _)| !b.is_detached(key)) {
        if let Some(s) = b.children.get(key).and_then(|c| page.symbols.iter().find(|s| s.id == c.item)) {
            if !same(&print.device, false, device_of(s)) || !same(&print.cable, true, cable_of(s)) {
                return None;
            }
        }
    }
    let others = Items::others(page, b).cables;
    if others.len() != b.prints.cables.len() || !b.prints.cables.iter().zip(others).all(|(name, tag)| same(name, true, tag)) {
        return None;
    }
    tags.into_iter().map(|(tag, name)| Some((tag, name.parse::<usize>().ok()?.checked_sub(1)?))).collect()
}

/// The cable `s` names itself.
fn cable_of(s: &SymbolInst) -> &str {
    s.values.cable()
}

/// The tag of the device of `s`; none for the symbol of a cable.
fn device_of(s: &SymbolInst) -> &str {
    if s.is_cable_symbol() { "" } else { &s.tag }
}

/// The data of the device or cable `row` as it is in `prj`, whatever its tag is there, to tell whether something changed
/// it.
pub fn data_of(prj: &Project, row: &Row) -> Value {
    let tag = match (row.id, row.cable) {
        (0, _) => Some(row.tag.as_str()),
        (id, true) => prj.cables.iter().find(|c| c.id == id).map(|c| c.tag.as_str()),
        (id, false) => prj.names.tag_of(id),
    };
    data(prj, tag.unwrap_or_default(), row.cable, None)
}

/// Whether the device or cable `row` had data in `prj`.
pub fn has_data(prj: &Project, row: &Row) -> bool {
    data_of(prj, row) != data(prj, "", row.cable, None)
}

/// Takes the data of the devices and cables away that were only on the pages `gone`, which are out of the project
/// already: what a page, the cabinet layout, a cable or anything else in the project still names stays, and so does what
/// was changed by hand. Gives the tags of the latter.
pub fn drop_data(prj: &mut Project, gone: &[Page]) -> Vec<String> {
    let mut open: Vec<Row> = Vec::new();
    for row in gone.iter().flat_map(|page| rows(prj, page)) {
        match open.iter_mut().find(|r| (&r.tag, r.cable) == (&row.tag, row.cable)) {
            Some(r) => r.by_hand |= row.by_hand,
            None => open.push(row),
        }
    }
    let mut kept = BTreeSet::new();
    // What goes can be the last to name another one.
    loop {
        let mut going = std::mem::take(&mut open);
        // What stays counts among those that name others.
        loop {
            let named = named_beside(prj, &going);
            let before = going.len();
            let (rest, unused): (Vec<Row>, Vec<Row>) = going.into_iter().partition(|r| named.contains(&r.tag));
            let (own, go): (Vec<Row>, Vec<Row>) = unused.into_iter().partition(|r| r.by_hand && has_data(prj, r));
            open.extend(rest);
            // The values of a device without a row of its own are kept by its name alone, which goes with the page.
            for r in own.iter().filter(|r| !r.cable) {
                prj.devices.entry(r.tag.clone()).or_default();
            }
            kept.extend(own.into_iter().map(|r| r.tag));
            going = go;
            if going.len() == before {
                break;
            }
        }
        for r in &going {
            if r.cable {
                prj.cables.retain(|c| c.tag != r.tag);
            } else {
                prj.devices.remove(&r.tag);
                prj.strips.remove(&r.tag);
                prj.plugs.remove(&r.tag);
                prj.plc_cards.remove(&r.tag);
            }
        }
        prj.sync_device_ids();
        if going.is_empty() || open.is_empty() {
            return kept.into_iter().collect();
        }
    }
}

/// Whether a core of `cable` is given to a connection that is in `prj`, apart from those between the symbols `own`: a
/// command can give a core to one whose wires do not name the cable.
pub fn carries(prj: &Project, cable: &Cable, own: &[u64]) -> bool {
    let ends = |k: ConnectionKey| k.ends().map(|(symbol, _)| symbol);
    let keys = cable.core_rows.iter().filter_map(|r| r.connection).filter(|k| !ends(*k).iter().all(|id| own.contains(id)));
    keys.into_iter().any(|k| ends(k).iter().all(|id| placements::every(prj).any(|s| s.id == *id)))
}

/// The tags the project names apart from the rows of `rows` themselves.
fn named_beside(prj: &mut Project, rows: &[Row]) -> BTreeSet<String> {
    let mut named = BTreeSet::new();
    let (cables, devices): (Vec<&Row>, Vec<&Row>) = rows.iter().partition(|r| r.cable);
    let mine = |t: &str| cables.iter().any(|r| r.tag == t);
    // The rows step aside for the walk, which passes them too.
    let all = std::mem::take(&mut prj.cables);
    prj.cables = all.iter().filter(|c| !mine(&c.tag)).cloned().collect();
    let aside: Vec<_> = devices.iter().map(|r| (&r.tag, prj.names.remove(&r.tag), prj.devices.remove_with_id(&r.tag), prj.strips.remove_with_id(&r.tag), prj.plugs.remove_with_id(&r.tag), prj.plc_cards.remove_with_id(&r.tag))).collect();
    tag_fields::visit(prj, &mut |kind, text| {
        let tag = match kind {
            Kind::Device | Kind::Cable | Kind::Place | Kind::Route => text.as_str(),
            Kind::Pin => crate::model::device_ref::point_tag(text),
            _ => return,
        };
        if rows.iter().any(|r| r.tag == tag) {
            named.insert(tag.to_string());
        }
    });
    prj.cables = all;
    let line = |c: &Cable| prj.harnesses.iter().any(|h| h.lines.contains(&c.id));
    let carrying = prj.cables.iter().filter(|c| mine(&c.tag) && (carries(prj, c, &[]) || line(c))).map(|c| c.tag.clone());
    named.extend(carrying);
    for (tag, name, device, strip, plug, card) in aside {
        name.map(|id| prj.names.insert(tag.clone(), id));
        device.map(|(id, row)| prj.devices.insert_with_id(tag.clone(), id, row));
        strip.map(|(id, row)| prj.strips.insert_with_id(tag.clone(), id, row));
        plug.map(|(id, row)| prj.plugs.insert_with_id(tag.clone(), id, row));
        card.map(|(id, row)| prj.plc_cards.insert_with_id(tag.clone(), id, row));
    }
    named
}

/// The generated items of a page by their places in it, which stand for their ids, and the tags they name in the order
/// they come.
struct Items<'a> {
    at: HashMap<u64, usize>,
    /// The keys of the symbols and texts, which stand for their ids in place of the place: another item that is deleted
    /// changes none. Also of those that are gone.
    keys: HashMap<u64, &'a str>,
    devices: Vec<&'a str>,
    cables: Vec<&'a str>,
}

impl<'a> Items<'a> {
    fn of(page: &'a Page, b: &MacroBox) -> Items<'a> {
        Items::among(page, &b.generated_items())
    }

    /// [`Items::of`] with the keys, and with what was taken out.
    fn named(page: &'a Page, b: &'a MacroBox) -> Items<'a> {
        let mut own = b.generated_items();
        own.extend(b.detached.keys().filter_map(|key| b.children.get(key)).map(|c| c.item));
        Items { keys: b.children.iter().map(|(key, c)| (c.item, key.as_str())).collect(), ..Items::among(page, &own) }
    }

    /// Those without a key alone.
    fn others(page: &'a Page, b: &MacroBox) -> Items<'a> {
        let keyed: BTreeSet<u64> = b.children.values().map(|c| c.item).collect();
        Items::among(page, &b.generated_items().into_iter().filter(|id| !keyed.contains(id)).collect())
    }

    fn among(page: &'a Page, own: &BTreeSet<u64>) -> Items<'a> {
        let at: HashMap<u64, usize> = ops::all_ids(page).into_iter().filter(|id| own.contains(id)).enumerate().map(|(i, id)| (id, i + 1)).collect();
        let mut r = Items { at, keys: HashMap::new(), devices: Vec::new(), cables: Vec::new() };
        for s in page.symbols.iter().filter(|s| own.contains(&s.id)) {
            if !s.is_cable_symbol() && !s.tag.is_empty() && !r.devices.contains(&s.tag.as_str()) {
                r.devices.push(&s.tag);
            }
        }
        let symbols = page.symbols.iter().map(|x| (x.id, x.values.cable()));
        let wires = page.wires.iter().map(|x| (x.id, x.cable.as_str()));
        let points = page.conn_defs.iter().filter(|x| !x.hidden).map(|x| (x.id, x.cable.as_str()));
        let lines = page.cable_defs.iter().map(|x| (x.id, x.cable.as_str()));
        for (id, tag) in symbols.chain(wires).chain(points).chain(lines) {
            if own.contains(&id) && !tag.is_empty() && !r.cables.contains(&tag) {
                r.cables.push(tag);
            }
        }
        r
    }

    /// What stands for the item `id`: its key, else its place, 0 for none, -1 for one that is not among them.
    fn item(&self, id: u64) -> Value {
        if let Some(key) = self.keys.get(&id).filter(|_| id != 0) {
            return json!(key);
        }
        if id == 0 { json!(0) } else { self.at.get(&id).map_or(json!(-1), |i| json!(i)) }
    }
}

/// What stands for the tag `tag`: its place in `tags`, from 1.
fn nth(tags: &[&str], tag: &str) -> Value {
    json!(tags.iter().position(|t| *t == tag).map_or(0, |i| i + 1))
}

/// The generated items of `page` without what numbering writes, and the description of the page.
fn fingerprint(prj: &Project, page: &Page, b: &MacroBox) -> u64 {
    let drawing = drawing(prj, page, &Items::of(page, b)).into_iter().map(|(_, v)| v);
    let description = (!b.is_detached("")).then_some(&page.description);
    hash(&Value::from_iter(std::iter::once(json!(description)).chain(drawing)).to_string())
}

/// The fingerprints of the parts of `page`: of the generated symbols and texts that are there, of the other items and of
/// the description.
fn prints(prj: &Project, page: &Page, b: &MacroBox) -> Prints {
    let (all, others) = (Items::named(page, b), Items::others(page, b));
    let place = |list: &[&str], before: usize, tag: &str| list.iter().position(|t| *t == tag).map_or(String::new(), |i| (before + i + 1).to_string());
    let cable = |tag: &str| place(&all.cables, all.devices.len(), tag);
    let mut children = BTreeMap::new();
    for (id, v) in drawing(prj, page, &all) {
        let (Some(key), Value::Object(mut v)) = (all.keys.get(&id), v) else { continue };
        v.retain(|k, _| !["device", "cable"].contains(&k.as_str()));
        let own = hash(&Value::from(v).to_string());
        let s = page.symbols.iter().find(|s| s.id == id);
        children.insert(key.to_string(), Print { own, device: s.map_or(String::new(), |s| place(&all.devices, 0, device_of(s))), cable: s.map_or(String::new(), |s| cable(cable_of(s))) });
    }
    let rest: Value = drawing(prj, page, &others).into_iter().map(|(_, v)| v).collect();
    Prints { description: hash(&json!(page.description).to_string()), others: hash(&rest.to_string()), cables: others.cables.iter().map(|tag| cable(tag)).collect(), children }
}

/// The `items` of `page` by their ids, without what numbering writes.
fn drawing(prj: &Project, page: &Page, items: &Items) -> Vec<(u64, Value)> {
    let on = |id: u64| items.at.contains_key(&id);
    let symbols = prj.symbol_table();
    let mut out = Vec::new();
    for s in page.symbols.iter().filter(|s| on(s.id)) {
        let mut v = fields(s, &["id", "tag", "function", "block", "auxiliary", "point_ids", "point_max", "sort_key", "template", "shield", "values"]);
        if let Some(d) = symbols.get(&s.sym) {
            if numbered(s, &d, &s.label) {
                v.remove("label");
            }
            // Opening a file writes the designations of the symbol where the macro had none.
            let own = |(i, pin): (usize, &String)| (!pin.is_empty() && d.pins.get(i).is_none_or(|x| *pin != *x.label)).then(|| json!([i, pin]));
            v.insert("pins".into(), s.pins.iter().enumerate().filter_map(own).collect());
        }
        v.insert("device".into(), if s.is_cable_symbol() { json!(0) } else { nth(&items.devices, &s.tag) });
        v.insert("cable".into(), nth(&items.cables, cable_of(s)));
        if let Some(at) = prj.cable(cable_of(s)).and_then(|c| c.shields.iter().position(|x| x.id == s.shield)) {
            v.insert("shield".into(), json!(at + 1));
        }
        v.insert("function".into(), items.item(s.function));
        v.insert("block".into(), items.item(s.block));
        v.insert("values".into(), json!(own_texts(prj, s)));
        out.push((s.id, v.into()));
    }
    for w in page.wires.iter().filter(|w| on(w.id)) {
        let mut v = fields(w, &["id", "cable", "number", "number_fixed"]);
        v.insert("cable".into(), nth(&items.cables, &w.cable));
        out.push((w.id, v.into()));
    }
    for c in &page.conn_defs {
        // A number typed for a wire is a change by hand, whatever point has it; so is anything else but a number there.
        let more = [&c.color, &c.cross_section, &c.class, &c.cable, &c.core, &c.description].iter().any(|t| !t.is_empty());
        let typed = c.hidden && (c.fixed || more) && on(c.line);
        if typed || (!c.hidden && on(c.id)) {
            // One that is drawn is told by its place, one that is not by its line.
            let mut v = fields(c, if typed { &["id", "t", "cable", "pos", "line"] } else { &["id", "t", "cable", "line"] });
            if !c.fixed {
                v.remove("number");
            }
            if typed {
                v.insert("line".into(), items.item(c.line));
            }
            v.insert("cable".into(), nth(&items.cables, &c.cable));
            out.push((c.id, v.into()));
        }
    }
    for c in page.cable_defs.iter().filter(|c| on(c.id)) {
        let mut v = fields(c, &["id", "cable"]);
        v.insert("cable".into(), nth(&items.cables, &c.cable));
        out.push((c.id, v.into()));
    }
    let mut plain = |id: u64, v: Map<String, Value>| {
        if on(id) {
            out.push((id, v.into()));
        }
    };
    let id = &["id"];
    page.texts.iter().for_each(|x| plain(x.id, fields(x, id)));
    page.junctions.iter().for_each(|x| plain(x.id, fields(x, id)));
    page.structure_boxes.iter().for_each(|x| plain(x.id, fields(x, id)));
    page.regions.iter().for_each(|x| plain(x.id, fields(x, id)));
    let g = page.graphics();
    g.shapes().iter().for_each(|x| plain(x.id, fields(x, id)));
    g.dimensions().iter().for_each(|x| plain(x.id, fields(x, id)));
    g.images().iter().for_each(|x| plain(x.id, fields(x, id)));
    out
}

/// The property values of the symbol `s` but its cable.
fn own_texts(prj: &Project, s: &SymbolInst) -> BTreeMap<String, String> {
    texts(prj, s.id, &s.values.to_map(), &["function.cable"])
}

/// The property values of an object as [`properties::own`] reads them, whether they are in its map or in rows.
fn texts(prj: &Project, id: u64, map: &BTreeMap<String, String>, skip: &[&str]) -> BTreeMap<String, String> {
    let keys: BTreeSet<String> = map.entries().into_iter().chain(properties::row_texts(prj, id)).map(|(k, _)| k).filter(|k| !skip.contains(&k.as_str())).collect();
    keys.into_iter().filter_map(|k| properties::own(prj, id, map, &k).map(|t| t.into_owned()).map(|t| (k, t))).collect()
}

/// The data of the device or cable `tag`; with `items` without what is an id or a number that numbering gives.
fn data(prj: &Project, tag: &str, cable: bool, items: Option<&Items>) -> Value {
    if cable {
        let c = prj.cable(tag).cloned().unwrap_or_default();
        // The connections of the cores follow its wires, or see [`carries`].
        let mut v = fields(&c, &["id", "tag", "core_rows", "shields", "values"]);
        let core = |id: &u64| c.core_rows.iter().find(|r| r.id == *id).map(|r| r.name.clone());
        v.insert("shields".into(), c.shields.iter().map(|s| json!([s.name, s.extent, s.ends, s.cores.iter().map(core).collect::<Vec<_>>()])).collect());
        let spare: BTreeSet<&str> = c.core_rows.iter().filter(|r| r.spare).map(|r| r.name.as_str()).collect();
        v.insert("spare".into(), json!(spare));
        let own: BTreeSet<_> = c.core_rows.iter().filter(|r| !(r.color.is_empty() && r.cross_section.is_empty())).map(|r| (&r.name, &r.color, &r.cross_section)).collect();
        v.insert("cores_own".into(), json!(own));
        v.insert("values".into(), json!(texts(prj, c.id, &c.values, &[])));
        return v.into();
    }
    let device = prj.devices.get(tag).cloned().unwrap_or_default();
    let mut v = fields(&device, &["parts", "values"]);
    let part = |p| {
        let mut part = fields(p, &["id"]);
        let of = part.remove("accessory_of").is_some();
        part.insert("accessory".into(), json!(of));
        // The plug pins it is on are designations, which numbering writes.
        let on = part.remove("pins").and_then(|p| p.as_array().map(Vec::len)).unwrap_or_default();
        part.insert("on_pins".into(), json!(on));
        Value::from(part)
    };
    v.insert("parts".into(), device.parts.iter().map(part).collect());
    v.insert("values".into(), json!(texts(prj, prj.device_id(tag).unwrap_or_default(), &device.values, &["device.material_owner"])));
    let strip = prj.strips.get(tag).cloned().unwrap_or_default();
    let mut links: Vec<String> = Vec::new();
    for l in &strip.links {
        let ends = match items {
            Some(items) if !items.at.contains_key(&l.a.symbol) && !items.at.contains_key(&l.b.symbol) => continue,
            Some(items) => [(items.item(l.a.symbol), l.a.point), (items.item(l.b.symbol), l.b.point)],
            None => [(json!(l.a.symbol), l.a.point), (json!(l.b.symbol), l.b.point)],
        };
        links.push(json!([ends, l.kind]).to_string());
    }
    links.sort();
    let mut s = fields(&strip, &["links"]);
    s.insert("links".into(), json!(links));
    v.insert("strip".into(), s.into());
    v.insert("mate".into(), json!(prj.plugs.get(tag).is_some_and(|p| p.mate.is_some())));
    // The plug as defined, with its pins by what they are.
    let defined = crate::model::plugs::definition(prj, tag).map(|d| {
        let mut plug = fields(d, &["pins"]);
        let mut pins: Vec<String> = d.pins.values().map(|k| json!(k).to_string()).collect();
        pins.sort();
        plug.insert("pins".into(), json!(pins));
        plug
    });
    v.insert("plug".into(), json!(defined));
    let card = prj.plc_cards.get(tag).cloned().unwrap_or_default();
    let mut c = fields(&card, &["start_byte", "output_byte", "areas", "rack_id", "station_id", "sort_key"]);
    c.insert("placed".into(), json!([card.rack != 0, card.station != 0]));
    v.insert("card".into(), c.into());
    v.into()
}

/// The stored fields of `x` but those of `skip`.
fn fields<T: Serialize>(x: &T, skip: &[&str]) -> Map<String, Value> {
    match serde_json::to_value(x) {
        Ok(Value::Object(mut v)) => {
            v.retain(|k, _| !skip.contains(&k.as_str()));
            v
        }
        _ => Map::new(),
    }
}
