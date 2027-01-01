//! The changes between two projects that share no history (queries.md, "Comparison"): their ids say nothing about each
//! other, so a comparison scheme ([`ComparisonScheme`]) pairs the objects, first by the foreign key both have in a
//! system, then by the matching keys of the scheme, in order and kind after kind. A key that several objects of a side
//! have pairs none of them; what stays unpaired for that reason alone is reported as ambiguous, neither added nor
//! removed. Of a pair the properties of the scheme are compared, read through `properties::get`; no id is changed.

use super::changes::{self, Kind, ObjectChange};
use crate::block_format;
use crate::format_lang::Value;
use crate::model::comparison::{Compared, ComparisonScheme, KindRule, STANDARD};
use crate::model::Project;
use crate::properties::{self, Object};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeMap, HashMap};

/// Objects of a kind that share a matching key, more than one on a side: they are not paired.
#[derive(Clone, Debug, PartialEq)]
pub struct Ambiguous {
    /// The kind of object as [`ObjectChange::object`] names it.
    pub object: &'static str,
    /// The value of the matching key.
    pub key: String,
    /// The names of the objects left in each project.
    pub a: Vec<String>,
    pub b: Vec<String>,
}

/// The result of a comparison by a scheme.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Matched {
    pub changes: Vec<ObjectChange>,
    pub ambiguous: Vec<Ambiguous>,
    /// How many objects of each kind were paired.
    pub paired: Vec<(&'static str, usize)>,
}

/// An object of one side.
struct Item {
    object: Object,
    id: Option<u64>,
    name: String,
    /// The page it is on, by id.
    page: Option<u64>,
    /// The number of the pair its parent is in.
    parent: Option<usize>,
}

/// The pairs found so far, by the parent they are for the kinds below: the number of the pair by page id and by
/// device tag, of each side.
#[derive(Default)]
struct Parents {
    pages: [HashMap<u64, usize>; 2],
    devices: [HashMap<String, usize>; 2],
}

fn title(kind: Compared) -> &'static str {
    match kind {
        Compared::Page => "Page",
        Compared::Device => "Device",
        Compared::Function => "Symbol",
        Compared::Cable => "Cable",
        Compared::Part => "Part",
    }
}

/// The changes that turn `a` into `b`, two projects without common ids, as `scheme` pairs and compares them. An error
/// names a format or a property of the scheme that does not hold.
pub fn matched(a: &Project, b: &Project, scheme: &ComparisonScheme) -> Result<Matched, String> {
    matched_by_steps(a, b, scheme, |_, _| true)
}

/// [`matched`] for a job: `next` hears before each kind what comes (its title, English) and may take the changes found so
/// far out of the list; `false` ends the comparison there.
pub fn matched_by_steps(a: &Project, b: &Project, scheme: &ComparisonScheme, mut next: impl FnMut(&'static str, &mut Vec<ObjectChange>) -> bool) -> Result<Matched, String> {
    check(a, b, scheme)?;
    let mut out = Matched::default();
    let mut parents = Parents::default();
    let mut rules: Vec<&KindRule> = scheme.kinds.iter().collect();
    rules.sort_by_key(|r| r.kind);
    for rule in rules {
        if !next(title(rule.kind), &mut out.changes) {
            return Ok(out);
        }
        let sides = [items(a, rule.kind, &parents, 0), items(b, rule.kind, &parents, 1)];
        let (pairs, ambiguous) = pair(a, b, rule, &sides)?;
        report(a, b, rule, &sides, &pairs, &ambiguous, &parents, &mut out);
        for (n, (i, j)) in pairs.iter().enumerate() {
            for (side, item) in [&sides[0][*i], &sides[1][*j]].into_iter().enumerate() {
                match &item.object {
                    Object::Page(id) => _ = parents.pages[side].insert(*id, n),
                    Object::Device(tag) => _ = parents.devices[side].insert(tag.clone(), n),
                    _ => {}
                }
            }
        }
        out.paired.push((title(rule.kind), pairs.len()));
        out.ambiguous.extend(ambiguous.into_iter().map(|g| g.shown));
    }
    let settings = changes::STEPS.len() - 1;
    if scheme.settings && next(changes::STEPS[settings], &mut out.changes) {
        out.changes.extend(changes::step(a, b, settings));
    }
    Ok(out)
}

/// The comparison scheme `prj` uses for the comparison with `other`, a project without a common history; none for
/// another state of `prj`, which is compared by ids.
pub fn in_use(prj: &Project, other: &Project) -> Option<String> {
    let same = !prj.info.id.is_empty() && prj.info.id == other.info.id;
    prj.scheme_in_use(crate::model::comparison::KIND).filter(|_| !same)
}

/// The comparison scheme `name`: that of the project or of a standard of it, else the shipped one of the name.
pub fn scheme(prj: &Project, name: &str) -> Option<ComparisonScheme> {
    prj.library_comparison_scheme(name).cloned().or_else(|| (name == STANDARD).then(ComparisonScheme::standard))
}

/// The comparison schemes [`scheme`] finds: those of the project and its standards, before them the shipped one unless one
/// of its name takes its place.
pub fn schemes(prj: &Project) -> Vec<ComparisonScheme> {
    let shipped = prj.library_comparison_scheme(STANDARD).is_none().then(ComparisonScheme::standard);
    shipped.into_iter().chain(prj.resolved_items(crate::model::comparison::KIND, |s| s.comparison_scheme).into_iter().cloned()).collect()
}

/// Why `prj` could not keep `scheme`: a comparison would refuse it.
pub fn check_scheme(prj: &Project, scheme: &ComparisonScheme) -> Result<(), String> {
    check(prj, prj, scheme)
}

/// Refuses a scheme with a kind twice, a kind without a key, a key within nothing, a format that cannot be read or that
/// neither project can compute, or a property neither project knows.
fn check(a: &Project, b: &Project, scheme: &ComparisonScheme) -> Result<(), String> {
    for (i, rule) in scheme.kinds.iter().enumerate() {
        let kind = tr(title(rule.kind));
        if scheme.kinds[..i].iter().any(|r| r.kind == rule.kind) {
            return Err(tr_fmt!("The comparison scheme {} has more than one rule for the kind {}", scheme.name, kind));
        }
        if rule.keys.is_empty() || rule.keys.iter().any(|k| k.format.trim().is_empty() || k.within && !rule.kind.has_parent()) {
            return Err(tr_fmt!("The comparison scheme {} has no usable matching key for the kind {}", scheme.name, kind));
        }
        for key in &rule.keys {
            let errors = |prj: &Project| block_format::check(prj, rule.kind.class(), &key.format).errors;
            if let Some(e) = errors(a).into_iter().next().filter(|_| !errors(b).is_empty()) {
                return Err(e);
            }
        }
        if let Some(p) = rule.properties.iter().find(|p| properties::def(a, p).is_none() && properties::def(b, p).is_none()) {
            return Err(tr_fmt!("Unknown property: {}", p));
        }
    }
    Ok(())
}

/// The objects of a kind in one project (`side`: 0 for `a`, 1 for `b`).
fn items(prj: &Project, kind: Compared, parents: &Parents, side: usize) -> Vec<Item> {
    let _kept = properties::keep_device_symbols(prj);
    match kind {
        Compared::Page => prj.pages.iter().map(|p| Item { object: Object::Page(p.id), id: Some(p.id), name: super::page_name(p), page: None, parent: None }).collect(),
        Compared::Device => {
            let place = |tag: &str| properties::device_place(prj, tag).map(|(page, _)| prj.pages[page].id);
            let of = |tag: &str| {
                let page = place(tag);
                Item { object: Object::Device(tag.into()), id: prj.device_id(tag), name: tag.into(), page, parent: page.and_then(|p| parents.pages[side].get(&p).copied()) }
            };
            prj.device_tags().into_iter().map(of).collect()
        }
        Compared::Function => {
            let placed = prj.pages.iter().flat_map(|p| p.symbols.iter().filter(|s| !s.is_placement() && !s.tag.is_empty()).map(move |s| (p.id, s)));
            placed.map(|(page, s)| Item { object: Object::Function(s.id), id: Some(s.id), name: format!("{} {}", s.tag, s.label).trim().into(), page: Some(page), parent: parents.devices[side].get(&s.tag).copied() }).collect()
        }
        Compared::Cable => prj.cables.iter().map(|c| Item { object: Object::Cable(c.tag.clone()), id: Some(c.id), name: c.tag.clone(), page: None, parent: None }).collect(),
        Compared::Part => prj.parts.iter().map(|p| Item { object: Object::Part(p.number.clone()), id: None, name: p.number.clone(), page: None, parent: None }).collect(),
    }
}

/// Objects one key could not tell apart.
struct Group {
    shown: Ambiguous,
    members: [Vec<usize>; 2],
}

/// Paired objects, by their places in the lists of the two projects.
type Pairs = Vec<(usize, usize)>;

/// The pairs of the objects of a kind and the groups that stay ambiguous.
fn pair(a: &Project, b: &Project, rule: &KindRule, sides: &[Vec<Item>; 2]) -> Result<(Pairs, Vec<Group>), String> {
    let mut pairs = Vec::new();
    let mut free = [vec![true; sides[0].len()], vec![true; sides[1].len()]];
    let mut take = |i: usize, j: usize, free: &mut [Vec<bool>; 2]| {
        (free[0][i], free[1][j]) = (false, false);
        pairs.push((i, j));
    };
    // The foreign keys: the object of the same foreign id in a system both know.
    let at: HashMap<u64, usize> = sides[1].iter().enumerate().filter_map(|(j, item)| Some((item.id?, j))).collect();
    for system in a.foreign_keys.systems() {
        for (i, item) in sides[0].iter().enumerate().filter(|(_, item)| item.id.is_some()) {
            let other = item.id.and_then(|id| a.foreign_keys.foreign(system, id)).and_then(|foreign| b.foreign_keys.object(system, foreign));
            if let Some(j) = other.and_then(|id| at.get(&id).copied()).filter(|j| free[0][i] && free[1][*j]) {
                take(i, j, &mut free);
            }
        }
    }
    let mut groups: Vec<Group> = Vec::new();
    for key in &rule.keys {
        let mut by_value: BTreeMap<(Option<usize>, String), [Vec<usize>; 2]> = BTreeMap::new();
        for (side, prj) in [a, b].into_iter().enumerate() {
            let _kept = properties::keep_device_symbols(prj);
            for (i, item) in sides[side].iter().enumerate().filter(|(i, item)| free[side][*i] && (!key.within || item.parent.is_some())) {
                let value = block_format::evaluate_text(prj, &item.object, &key.format).map_err(|e| block_format::describe(&key.format, &e))?.value;
                if let Value::Error(e) = value {
                    return Err(tr_fmt!("The matching key {} cannot be computed for {}: {}", key.format, item.name, e));
                }
                let text = value.text().trim().to_string();
                if !text.is_empty() {
                    by_value.entry((item.parent.filter(|_| key.within), text)).or_default()[side].push(i);
                }
            }
        }
        for ((_, text), members) in by_value {
            match (members[0].as_slice(), members[1].as_slice()) {
                ([], _) | (_, []) => {}
                ([i], [j]) => take(*i, *j, &mut free),
                _ => groups.push(Group { shown: Ambiguous { object: title(rule.kind), key: text, a: Vec::new(), b: Vec::new() }, members }),
            }
        }
    }
    // An object is reported once, with the last key that found it ambiguous, unless a later key paired it. With nothing
    // unpaired on one side the rest is alone, not ambiguous; one side can be empty when its objects are of a later group.
    let left = free.clone();
    for group in groups.iter_mut().rev() {
        if (0..2).any(|side| !group.members[side].iter().any(|i| left[side][*i])) {
            group.members = Default::default();
            continue;
        }
        for (members, free) in group.members.iter_mut().zip(&mut free) {
            members.retain(|i| std::mem::take(&mut free[*i]));
        }
        let names = |side: usize| group.members[side].iter().map(|i| sides[side][*i].name.clone()).collect();
        (group.shown.a, group.shown.b) = (names(0), names(1));
    }
    groups.retain(|g| g.members.iter().any(|m| !m.is_empty()));
    pairs.sort_by_key(|(_, j)| *j);
    Ok((pairs, groups))
}

/// The values of `keys` of each of `items`, objects of `prj`: of one project at a time, whose symbols are kept meanwhile.
fn values<'a>(prj: &Project, items: impl Iterator<Item = &'a Item>, keys: &[String]) -> Vec<Vec<String>> {
    let _kept = properties::keep_device_symbols(prj);
    items.map(|item| keys.iter().map(|key| properties::get(prj, &item.object, key)).collect()).collect()
}

/// The records of a kind: of each pair the page it went to and the properties that differ, then what one side has alone.
#[allow(clippy::too_many_arguments)]
fn report(a: &Project, b: &Project, rule: &KindRule, sides: &[Vec<Item>; 2], pairs: &[(usize, usize)], ambiguous: &[Group], parents: &Parents, out: &mut Matched) {
    let object = title(rule.kind);
    let page_name = |prj: &Project, id: Option<u64>| prj.pages.iter().find(|p| Some(p.id) == id).map(super::page_name).unwrap_or_default();
    let mut seen = [vec![false; sides[0].len()], vec![false; sides[1].len()]];
    let olds = values(a, pairs.iter().map(|(i, _)| &sides[0][*i]), &rule.properties);
    let news = values(b, pairs.iter().map(|(_, j)| &sides[1][*j]), &rule.properties);
    for ((i, j), (olds, news)) in pairs.iter().zip(olds.into_iter().zip(news)) {
        (seen[0][*i], seen[1][*j]) = (true, true);
        let (old, new) = (&sides[0][*i], &sides[1][*j]);
        let whole = |kind| ObjectChange { old_id: old.id, ..ObjectChange::whole(kind, object, new.id, new.name.clone(), new.page) };
        if rule.kind == Compared::Function {
            let on = |side: usize, page: Option<u64>| page.and_then(|p| parents.pages[side].get(&p).copied());
            // Moved: both pages are paired, but not with each other.
            if let (Some(x), Some(y)) = (on(0, old.page), on(1, new.page)) {
                if x != y {
                    out.changes.push(ObjectChange { property: "Page".into(), old: page_name(a, old.page), new: page_name(b, new.page), ..whole(Kind::Moved) });
                }
            }
        }
        for (key, (was, is)) in rule.properties.iter().zip(olds.into_iter().zip(news)) {
            if was != is {
                let name = properties::def(b, key).or_else(|| properties::def(a, key)).map_or(key.as_str(), |d| d.name.as_str());
                out.changes.push(ObjectChange { property: name.into(), old: was, new: is, ..whole(Kind::Changed) });
            }
        }
    }
    if !rule.added_removed {
        return;
    }
    for (side, seen) in seen.iter_mut().enumerate() {
        ambiguous.iter().flat_map(|g| &g.members[side]).for_each(|i| seen[*i] = true);
    }
    for (side, kind) in [(1, Kind::Added), (0, Kind::Removed)] {
        let alone = sides[side].iter().zip(&seen[side]).filter(|(_, seen)| !**seen);
        out.changes.extend(alone.map(|(item, _)| ObjectChange::whole(kind, object, item.id, item.name.clone(), item.page)));
    }
}

#[cfg(test)]
mod tests;
