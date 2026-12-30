//! The pages of a configuration (roadmap 2.24): a macro with components and its values
//! ([`crate::macro_class::instances`]). Each component whose macro is a page gives one, which names the
//! configuration and the path of the component. Generating inserts the pages that are missing and changes or
//! deletes those that no longer fit ([`follow`]); the others are not touched.

use super::leave_a_page;
use crate::macro_boxes::{self, MacroBox, MadeBy};
use crate::macro_class::components::{Node, State};
use crate::macro_class::{instances, MacroClassExt, Placed, VARIANT};
use crate::macros::{self, Macro};
use crate::model::config::{ConfigInstance, Pin};
use crate::model::structure::{Aspect, Dt};
use crate::model::{released::Refusal, Page, PageKind, Project};
use crate::{ops, sections};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeMap, BTreeSet};

pub mod convert;
mod decide;
mod follow;

pub use decide::{detach, object, Detached, Lost, Object, Replaced};

/// A page with the path of its component.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    pub path: String,
    pub id: u64,
    pub page: String,
}

/// Something generated that was changed by hand and stayed when its page followed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edited {
    pub made: Made,
    /// The key of the symbol or text in the macro; empty: the description of the page.
    pub child: String,
    /// Its id; none for the description and for an item that was deleted.
    pub item: Option<u64>,
    /// The tag of the symbol, the text, or the description.
    pub name: String,
    pub deleted: bool,
    /// Why it was not replaced although it was named.
    pub refused: Option<String>,
}

impl Edited {
    pub fn reason(&self) -> &str {
        if let Some(reason) = &self.refused {
            reason
        } else if self.deleted {
            tr("Deleted by hand and not drawn again")
        } else if self.child.is_empty() {
            tr("The description of the page was changed by hand and stays")
        } else {
            tr("Changed by hand and stays")
        }
    }
}

/// Result of a run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub inserted: Vec<Made>,
    /// Pages changed in place, with their name before the run.
    pub changed: Vec<Made>,
    /// Pages whose component is gone or switched off.
    pub deleted: Vec<Made>,
    /// Pages that no longer fit and stay as they are, with the reason; the next run lists them again.
    pub conflicts: Vec<(Made, String)>,
    /// What was changed by hand on the pages that follow and stays; every run lists it until somebody decides.
    pub edits: Vec<Edited>,
    /// What was changed by hand and was named to be replaced, as it was before.
    pub replaced: Vec<Replaced>,
    /// Devices and cables only a deleted page had, whose data was changed by hand and stays.
    pub kept_devices: Vec<String>,
    /// Components that fail, by path with the reason; their pages stay as they are.
    pub errors: Vec<(String, String)>,
}

impl Run {
    /// Whether it changed the project.
    fn wrote(&self) -> bool {
        !(self.inserted.is_empty() && self.changed.is_empty() && self.deleted.is_empty())
    }
}

/// What becomes of the generated pages of a configuration that is deleted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pages {
    /// They stay as pages drawn by hand.
    Keep,
    Delete,
}

/// Makes the pages of the configuration `id` follow it: inserts those that are missing, changes those that no longer fit
/// in place and deletes those whose component is gone or switched off. A symbol, a text or a description that was changed by
/// hand stays and is listed; so does a page as a whole that was changed otherwise, is released or belongs to a project
/// option that is switched off. A component that fails is listed, its
/// pages stay and the others are generated; refused when the tree fails as a whole.
pub fn generate(prj: &mut Project, id: u64) -> Result<Run, String> {
    generate_except(prj, id, &BTreeSet::new())
}

/// [`generate`] that also leaves the pages `held` (ids: locked by another user of a shared project) as they are.
pub fn generate_except(prj: &mut Project, id: u64, held: &BTreeSet<u64>) -> Result<Run, String> {
    generate_replacing(prj, id, held, &BTreeSet::new())
}

/// [`generate_except`] that gives what `replace` names the generated state, whatever was changed there by hand. What
/// cannot have it, as on a released page or where a wire drawn by hand would lose its connection point, stays and is
/// listed with the reason. Refused for something that is not on a page of the configuration.
pub fn generate_replacing(prj: &mut Project, id: u64, held: &BTreeSet<u64>, replace: &BTreeSet<Object>) -> Result<Run, String> {
    let (next, run) = attempt_run(prj, id, held, replace)?;
    if run.wrote() {
        *prj = next;
    }
    Ok(run)
}

/// What [`generate_replacing`] would do: the same run, with the project left as it is.
pub fn plan(prj: &Project, id: u64, held: &BTreeSet<u64>, replace: &BTreeSet<Object>) -> Result<Run, String> {
    attempt_run(prj, id, held, replace).map(|(_, run)| run)
}

/// A run on a copy of the project, with the copy.
fn attempt_run(prj: &Project, id: u64, held: &BTreeSet<u64>, replace: &BTreeSet<Object>) -> Result<(Project, Run), String> {
    decide::check(prj, replace, Some(id))?;
    // The macros have the cores on the wires, the pages have them on the rows of the cables.
    let mut was = prj.clone();
    let shown = crate::line::show_cores(&mut was);
    let (mut stays, mut refused) = (BTreeMap::new(), BTreeMap::new());
    loop {
        let mut next = was.clone();
        match follow::attempt(&mut next, &follow::Rules { id, was: &was, shown: &shown, held, stays: &stays, replace, refused: &refused })? {
            follow::Attempt::Done(run) => return Ok((next, run)),
            follow::Attempt::Stays(page, reason) => {
                stays.insert(page, reason);
            }
            follow::Attempt::Refused(page, reason) => {
                refused.insert(page, reason);
            }
        }
    }
}

/// How far the pages of a configuration are behind it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Behind {
    /// The name of the configuration.
    pub name: String,
    /// How many pages are missing, no longer fit, and have no component any more.
    pub missing: usize,
    pub outdated: usize,
    pub gone: usize,
    /// Components that fail, by path with the reason; one with an empty path: the configuration as a whole.
    pub errors: Vec<(String, String)>,
}

impl Behind {
    pub fn is_outdated(&self) -> bool {
        self.missing + self.outdated + self.gone > 0
    }
}

/// The configurations whose pages a run would look at, and those with rules that fail: what a run starts from, without
/// the run.
pub fn behind(prj: &Project) -> Vec<Behind> {
    let of = |i: &ConfigInstance| {
        let name = i.name.clone();
        let tree = match instances::tree(prj, i) {
            Ok(tree) => tree,
            Err(e) => return Behind { name, errors: vec![(String::new(), e)], ..Default::default() },
        };
        let mut b = Behind { name, errors: failing(&tree), ..Default::default() };
        for (made, node) in outdated(prj, i, &tree) {
            match node.map(|n| drawing(prj, n)) {
                None => b.gone += 1,
                Some(Ok(_)) => b.outdated += 1,
                Some(Err(e)) => b.errors.push((made.path, e)),
            }
        }
        for (_, node) in missing(prj, i.id, &tree) {
            match drawing(prj, node) {
                Ok(_) => b.missing += 1,
                Err(e) => b.errors.push((node.path.clone(), e)),
            }
        }
        b
    };
    prj.configuration.instances.iter().map(of).filter(|b| b.is_outdated() || !b.errors.is_empty()).collect()
}

/// The components of `tree` that fail, by path with the reason.
fn failing(tree: &[Node]) -> Vec<(String, String)> {
    tree.iter().filter_map(|n| if let State::Failed(e) = &n.state { Some((n.path.clone(), e.clone())) } else { None }).collect()
}

/// The components of `tree` that have no page of the configuration `id`, with their places in it. A page a project
/// option switches off is not missing.
fn missing<'t>(prj: &Project, id: u64, tree: &'t [Node]) -> Vec<(usize, &'t Node)> {
    let there: BTreeSet<&str> = prj.whole_pages().filter_map(|p| p.component_of(id)).collect();
    tree.iter().enumerate().filter(|(_, node)| gives_page(node) && !there.contains(node.path.as_str())).collect()
}

/// Inserts the pages of the components of `tree` that have none, in their order: each after the page before it, in the
/// section of the configuration `i` if it has one.
fn insert_missing(prj: &mut Project, i: &ConfigInstance, tree: &[Node], run: &mut Run) {
    let id = i.id;
    let section = sections::get(prj, i.section).map_or(0, |s| s.id);
    for (n, node) in missing(prj, id, tree) {
        match drawing(prj, node).and_then(|m| {
            let placed = m.placed(prj, &node.given)?;
            Ok((structure(prj, node, &placed)?, placed, m))
        }) {
            Ok((structure, placed, m)) => {
                macros::import_properties(prj, &m, false);
                let at = place(prj, id, section, tree[..n].iter().rev(), tree[n + 1..].iter());
                run.inserted.push(insert(prj, at, &placed, &structure, record(node, &m, id), macros::page_kind(&m)));
            }
            Err(e) => run.errors.push((node.path.clone(), e)),
        }
    }
}

/// Whether the component has a page the configuration generates.
fn gives_page(n: &Node) -> bool {
    n.page && n.state == State::On && n.pin != Some(Pin::Detached)
}

/// The macro of `node` in the variant its values choose; one with parameters chooses it itself.
fn drawing(prj: &Project, node: &Node) -> Result<Macro, String> {
    let m = macros::of_project(prj, &node.macro_name).ok_or_else(|| tr_fmt!("No macro named {}", node.macro_name))?;
    if m.is_class() {
        return Ok(m.clone());
    }
    let variant = node.completed.values.get(VARIANT).map_or("", String::as_str);
    m.drawn(variant).ok_or_else(|| tr_fmt!("Macro {} has no variant {}", m.name, variant))
}

/// The structure of the page of `node`: that of its drawing with the identifiers of the component.
fn structure(prj: &Project, node: &Node, placed: &Placed) -> Result<Dt, String> {
    structure_of(prj, &node.structure, placed)
}

/// The structure of a page with the drawing `placed` whose component gives the identifiers `given`.
fn structure_of(prj: &Project, given: &BTreeMap<String, String>, placed: &Placed) -> Result<Dt, String> {
    let mut dt = placed.clip.structure();
    for aspect in Aspect::ALL {
        if let Some(text) = given.get(aspect.key()) {
            *dt.get_mut(aspect) = crate::structure::check_identifier_in(&prj.structures.notation, aspect, text)?;
        }
    }
    Ok(dt)
}

/// The box of the page of `node`, without id, items and children.
fn record(node: &Node, m: &Macro, instance: u64) -> MacroBox {
    MacroBox { structure: node.structure.clone(), ..macro_boxes::of_page(m, &node.given, MadeBy { instance, path: node.path.clone() }) }
}

/// The pages of the configuration `i` that are not what `tree` gives, with their component; none for one that is gone,
/// is switched off or has its page already. A page of a component that fails, or is below one, is not among them, nor is
/// one whose component is detached.
fn outdated<'t>(prj: &Project, i: &ConfigInstance, tree: &'t [Node]) -> Vec<(Made, Option<&'t Node>)> {
    let id = i.id;
    let fails = |path: &str| {
        tree.iter().filter(|n| matches!(n.state, State::Failed(_))).any(|n| match path.strip_prefix(n.path.as_str()) {
            // Without a number the node stands for all of its components.
            Some(rest) => n.path.is_empty() || rest.is_empty() || rest.starts_with(['/', '[']),
            None => false,
        })
    };
    let node = |path: &str| tree.iter().find(|n| n.path == path && n.page && n.state == State::On);
    let fits = |p: &Page, n: &Node| {
        drawing(prj, n).is_ok_and(|m| {
            let now = record(n, &m, id);
            p.generated_box().is_some_and(|b| *b == MacroBox { id: b.id, items: b.items.clone(), children: b.children.clone(), drawn: b.drawn, rows: b.rows.clone(), prints: b.prints.clone(), detached: b.detached.clone(), ..now })
        })
    };
    let mut seen = BTreeSet::new();
    prj.whole_pages()
        .filter_map(|p| Some((p, p.component_of(id)?)))
        .filter(|(_, path)| i.pins.get(*path) != Some(&Pin::Detached) && !fails(path))
        // Two branches that each generated it give a page twice when they are merged.
        .map(|(p, path)| (p, path, node(path).filter(|_| seen.insert(path))))
        .filter(|(p, _, node)| node.is_none_or(|n| !fits(p, n)))
        .map(|(p, path, node)| (Made { path: path.into(), id: p.id, page: p.name.clone() }, node))
        .collect()
}

/// Where the page of a component comes, with its section: after the page of the nearest component of `before`, else
/// before that of `after`. With a `section` only pages in it count, and without one of them it comes at its end.
fn place<'n>(prj: &Project, id: u64, section: u64, mut before: impl Iterator<Item = &'n Node>, mut after: impl Iterator<Item = &'n Node>) -> (usize, u64) {
    let of = |n: &Node| prj.pages.iter().position(|p| p.component_of(id) == Some(n.path.as_str())).filter(|i| section == 0 || sections::of_page(prj, *i) == section);
    let beside = before.find_map(of).map(|i| (i + 1, i)).or_else(|| after.find_map(of).map(|i| (i, i)));
    if let Some((at, i)) = beside {
        return (at, sections::of_page(prj, i));
    }
    let order: Vec<u64> = std::iter::once(0).chain(sections::tree(prj).into_iter().map(|(s, _)| s)).collect();
    let rank = |s: u64| order.iter().position(|x| *x == s);
    let last = (0..prj.pages.len()).rev().find(|i| rank(sections::of_page(prj, *i)) <= rank(section));
    (last.map_or(0, |i| i + 1), section)
}

/// Inserts the page of a component at `at` in `section`: the drawing `placed` with the box `record`.
fn insert(prj: &mut Project, (at, section): (usize, u64), placed: &Placed, structure: &Dt, record: MacroBox, kind: PageKind) -> Made {
    let mut page = Page::new(prj.new_id(), "", "", kind);
    page.section = section;
    structure.apply_to(&mut page);
    prj.pages.insert(at, page);
    prj.pages[at].name = sections::next_name_like(prj, at);
    prj.page_number_given(at);
    macros::fill_page(prj, at, &placed.clip, structure, &placed.page_description);
    let id = prj.new_id();
    let page = &mut prj.pages[at];
    let items = ops::all_ids(page);
    let children = macro_boxes::children_of_page(page, &items, placed);
    let record = MacroBox { id, items, children, ..record };
    page.generated = true;
    page.made_by.clone_from(&record.made_by);
    page.macro_boxes.push(record);
    Made { path: page.made_by.clone().unwrap_or_default().path, id: page.id, page: page.name.clone() }
}

/// Deletes the configuration `id` and gives the names of its generated pages, which `pages` keeps or deletes; those of
/// detached components are the user's and always stay. Refused without `pages` when there are generated pages, when one
/// of them is released, and for deleting one a project option switches off.
pub fn delete(prj: &mut Project, id: u64, pages: Option<Pages>) -> Result<Vec<String>, String> {
    let i = prj.configuration.instance(id).cloned().unwrap_or_default();
    let of = |p: &Page| p.component_of(id).is_some();
    let deleted = |p: &Page| p.component_of(id).is_some_and(|path| i.pins.get(path) != Some(&Pin::Detached));
    let names: Vec<String> = prj.whole_pages().filter(|p| if pages == Some(Pages::Delete) { deleted(p) } else { of(p) }).map(|p| p.name.clone()).collect();
    let locked = Refusal::of(prj, prj.pages.iter().filter(|p| of(p)).map(|p| p.id));
    match pages {
        None if names.is_empty() => {}
        None => {
            return Err(tr_fmt!("The configuration {} has generated pages ({}): choose whether to keep or delete them", i.name, names.join(", ")));
        }
        Some(_) if !locked.is_empty() => return Err(locked.refuse()),
        Some(Pages::Keep) => prj.whole_pages_mut().filter(|p| of(p)).for_each(Page::drop_provenance),
        Some(Pages::Delete) => {
            if let Some(p) = prj.whole_pages().skip(prj.pages.len()).find(|p| deleted(p)) {
                return Err(tr_fmt!("A project option switches page {} off: switch it on, or keep the pages", p.name));
            }
            let ids = prj.pages.iter().filter(|p| deleted(p)).map(|p| p.id).collect();
            // What was changed by hand is told with the cores the wires show, as it was noted.
            let shown = crate::line::show_cores(prj);
            follow::take_pages(prj, &ids);
            crate::line::hide_cores(prj, &shown);
            prj.whole_pages_mut().filter(|p| of(p)).for_each(Page::drop_provenance);
            leave_a_page(prj);
        }
    }
    prj.configuration.instances.retain(|i| i.id != id);
    Ok(names)
}

#[cfg(test)]
mod tests;
