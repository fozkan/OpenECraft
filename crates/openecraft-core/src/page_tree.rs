//! The page tree by structure: the pages grouped level by level by the aspects and
//! page aspects the project chooses (`Structures::page_tree`, e.g. `=` → `+` → `&`),
//! or by their whole designation when it chooses none. The navigator, the project
//! server's web page, the PDF bookmarks and the sorting of the pages follow it.
//!
//! The groups come in the order their first page occurs: the tree never changes the
//! order of the pages; [`sort_pages`] does, on request.

use crate::model::{natural_cmp, Page, Project};
use crate::sections;
use crate::structure::{page_aspect, page_designation, Aspect, Dt, IdentifierOrder, PageAspectKind, Rank, Structures, PAGE_ASPECTS};
use openecraft_i18n::{tr, tr_const};
use std::cmp::Ordering;

/// A level of the page tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Aspect(Aspect),
    Page(&'static PageAspectKind),
}

impl Level {
    /// All levels in the order of a page designation.
    pub fn all() -> Vec<Level> {
        Aspect::ALL.into_iter().map(Level::Aspect).chain(PAGE_ASPECTS.iter().map(Level::Page)).collect()
    }

    /// Accepts the key or the sign (`function`, `=`, `document`, `&`).
    pub fn from_key(s: &str) -> Option<Level> {
        Aspect::from_key(s).map(Level::Aspect).or_else(|| page_aspect(s).map(Level::Page))
    }

    pub fn key(self) -> &'static str {
        match self {
            Level::Aspect(a) => a.key(),
            Level::Page(k) => k.key,
        }
    }

    pub fn title(self) -> &'static str {
        tr(self.title_key())
    }

    /// The title in English (a catalog key, for report headers).
    pub fn title_key(self) -> &'static str {
        match self {
            Level::Aspect(Aspect::Assignment) => tr_const!("Functional assignment"),
            Level::Aspect(Aspect::Function) => tr_const!("Function"),
            Level::Aspect(Aspect::Installation) => tr_const!("Installation site"),
            Level::Aspect(Aspect::Location) => tr_const!("Location"),
            Level::Aspect(Aspect::Other) => tr_const!("Other aspect"),
            Level::Aspect(Aspect::Product) => tr_const!("Product"),
            Level::Page(k) => k.title_key(),
        }
    }

    pub fn prefix(self) -> &'static str {
        match self {
            Level::Aspect(a) => a.prefix(),
            Level::Page(k) => k.prefix,
        }
    }

    /// The identifier or code of a page at this level (empty without).
    pub fn of(self, page: &Page) -> String {
        match self {
            Level::Aspect(a) => Dt::of_page(page).get(a).to_string(),
            Level::Page(k) => k.of(page).to_string(),
        }
    }

    pub fn format(self, id: &str) -> String {
        format!("{}{id}", self.prefix())
    }

    /// Description of an identifier or code in the structure management.
    pub fn description(self, s: &Structures, id: &str) -> String {
        match self {
            Level::Aspect(a) => s.entry(a, id).map(|e| e.description.clone()).unwrap_or_default(),
            Level::Page(k) => s.code_description(k.key, id).to_string(),
        }
    }

    /// Where a page stands at this level, computed once per page ([`cmp_keys`]).
    fn place_of(self, s: &Structures, order: &IdentifierOrder, page: &Page) -> Key {
        let id = self.of(page);
        match self {
            Level::Aspect(a) => Key::Aspect(!id.is_empty(), order.rank(a, &id)),
            Level::Page(k) => Key::Code(!id.is_empty(), s.code_rank(k.key, &id), id),
        }
    }
}

/// The identifier or code of a page at a level, as the pages are sorted by it.
enum Key {
    Aspect(bool, Rank),
    Code(bool, usize, String),
}

/// Order at a level: none first, then the identifiers of an aspect in the order of the
/// structure management, the defined codes of a page aspect in their order, the rest
/// naturally.
fn cmp_keys(a: &Key, b: &Key) -> Ordering {
    match (a, b) {
        (Key::Aspect(x, p), Key::Aspect(y, q)) => (x, p).cmp(&(y, q)),
        (Key::Code(x, r, s), Key::Code(y, t, u)) => (x, r).cmp(&(y, t)).then_with(|| natural_cmp(s, u)),
        _ => Ordering::Equal,
    }
}

/// The levels the project chooses (unknown keys and repeats left out); empty: the
/// pages are grouped by their whole designation.
pub fn levels(s: &Structures) -> Vec<Level> {
    let mut out: Vec<Level> = Vec::new();
    for l in s.page_tree.iter().filter_map(|k| Level::from_key(k)) {
        if !out.contains(&l) {
            out.push(l);
        }
    }
    out
}

/// A group of the page tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// None: a whole designation (no levels chosen) or the pages without any.
    pub level: Option<Level>,
    /// Identifier or code at the level; the designation without a level; empty: the
    /// pages without designation.
    pub id: String,
    /// What the group stands for: its id with those of the groups above it, e.g.
    /// `=F1&EFS`.
    pub designation: String,
    /// The pages directly in the group (indices), in project order.
    pub pages: Vec<usize>,
    pub children: Vec<Group>,
}

/// The pages `shown` (indices in project order) as a tree.
pub fn tree(prj: &Project, shown: &[usize]) -> Vec<Group> {
    let levels = levels(&prj.structures);
    if levels.is_empty() {
        let mut groups: Vec<Group> = Vec::new();
        for &i in shown {
            let d = page_designation(&prj.pages[i]);
            match groups.iter_mut().find(|g| g.id == d) {
                Some(g) => g.pages.push(i),
                None => groups.push(Group { level: None, designation: d.clone(), id: d, pages: vec![i], children: Vec::new() }),
            }
        }
        return groups;
    }
    let (pages, mut groups) = build(prj, shown, &levels, "");
    if !pages.is_empty() {
        let at = groups.iter().position(|g| first(g) > pages[0]).unwrap_or(groups.len());
        groups.insert(at, Group { level: None, id: String::new(), designation: String::new(), pages, children: Vec::new() });
    }
    groups
}

/// The pages without a value at any of `levels` and the groups of the others.
fn build(prj: &Project, pages: &[usize], levels: &[Level], above: &str) -> (Vec<usize>, Vec<Group>) {
    let Some((&level, rest)) = levels.split_first() else { return (pages.to_vec(), Vec::new()) };
    let mut groups: Vec<Group> = Vec::new();
    let mut without = Vec::new();
    for &i in pages {
        let id = level.of(&prj.pages[i]);
        if id.is_empty() {
            without.push(i);
            continue;
        }
        match groups.iter_mut().find(|g| g.id == id) {
            Some(g) => g.pages.push(i),
            None => groups.push(Group { level: Some(level), designation: format!("{above}{}", level.format(&id)), id, pages: vec![i], children: Vec::new() }),
        }
    }
    for g in &mut groups {
        let (direct, children) = build(prj, &g.pages, rest, &g.designation);
        g.pages = direct;
        g.children = children;
    }
    let (direct, more) = build(prj, &without, rest, above);
    groups.extend(more);
    groups.sort_by_key(first);
    (direct, groups)
}

/// The first page of a group or of its subgroups.
fn first(g: &Group) -> usize {
    g.pages.iter().copied().chain(g.children.iter().map(first)).min().unwrap_or(usize::MAX)
}

/// `=A1  Pump station`, `&EFS  Circuit diagrams`, `=A1+CAB1&EFS  Pump station, …`
/// (descriptions from the structure management); empty for the pages without
/// designation.
pub fn title(prj: &Project, g: &Group) -> String {
    let s = &prj.structures;
    let (text, desc) = match g.level {
        Some(level) => (level.format(&g.id), vec![level.description(s, &g.id)]),
        None => {
            let Some(&page) = g.pages.first() else { return g.designation.clone() };
            let page = &prj.pages[page];
            (g.designation.clone(), Level::all().into_iter().map(|l| l.description(s, &l.of(page))).collect())
        }
    };
    let desc: Vec<String> = desc.into_iter().filter(|d| !d.is_empty()).collect();
    if desc.is_empty() { text } else { format!("{text}  {}", desc.join(", ")) }
}

/// The groups of a tree with their depth (0: the top), parents before children.
pub fn flatten(groups: &[Group]) -> Vec<(usize, &Group)> {
    fn walk<'a>(groups: &'a [Group], depth: usize, out: &mut Vec<(usize, &'a Group)>) {
        for g in groups {
            out.push((depth, g));
            walk(&g.children, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    walk(groups, 0, &mut out);
    out
}

/// Sorts the pages by their designation within the section tree: by the levels of
/// the page tree (all aspects and page aspects without), the identifiers in the order of
/// the structure management, the codes of a page aspect in the order of their
/// definition, then by page number.
/// Pages that compare equal keep their order. Returns whether the order changed.
pub fn sort_pages(prj: &mut Project) -> bool {
    let mut levels = levels(&prj.structures);
    if levels.is_empty() {
        levels = Level::all();
    }
    let rank: std::collections::HashMap<u64, usize> = sections::tree(prj).iter().enumerate().map(|(i, (id, _))| (*id, i + 1)).collect();
    let section = |prj: &Project, i: usize| rank.get(&sections::of_page(prj, i)).copied().unwrap_or(0);
    let mut order: Vec<usize> = (0..prj.pages.len()).collect();
    let s = &prj.structures;
    let identifiers = s.identifier_order();
    let keys: Vec<Vec<Key>> = prj.pages.iter().map(|pg| levels.iter().map(|l| l.place_of(s, &identifiers, pg)).collect()).collect();
    order.sort_by(|&a, &b| {
        section(prj, a)
            .cmp(&section(prj, b))
            .then_with(|| keys[a].iter().zip(&keys[b]).map(|(x, y)| cmp_keys(x, y)).find(|o| o.is_ne()).unwrap_or(Ordering::Equal))
            .then_with(|| natural_cmp(sections::local_name(prj, a), sections::local_name(prj, b)))
    });
    if order.iter().enumerate().all(|(i, &j)| i == j) {
        return false;
    }
    prj.pages = order.into_iter().map(|i| prj.pages.as_arcs()[i].clone()).collect();
    true
}

#[cfg(test)]
mod tests;
