//! How the pages of a configuration follow its values (roadmap 2.24 PR 5): a page that no longer fits changes in place
//! ([`macro_boxes::change_except`]) around the symbols and texts that were changed by hand, one whose component is gone is
//! deleted with the data only it used. A page that was changed otherwise, is released or is held by another user stays as
//! it is and is listed with the reason.

use super::*;
use crate::macro_boxes::by_hand::{self, Edits, Row};
use crate::line;
use crate::macro_boxes::Keep;
use crate::model::macro_class::{Children, Values};
use std::collections::{BTreeMap, HashMap};

/// How a run on a copy of the project ended.
pub(super) enum Attempt {
    Done(Run),
    /// The page (id) turned out not to follow after something of it was written: the run starts again without it.
    Stays(u64, String),
    /// Something named to be replaced on the page (id) cannot be: the run starts again as if it were not named.
    Refused(u64, String),
}

/// Why a page does not follow.
enum Refused {
    /// Nothing was written.
    Stays(String),
    /// Nothing was written, and another page that follows may take the reason away: a tag it still has.
    Later(String),
    /// Something was written.
    Undo(String),
    /// The component fails.
    Fails(String),
}

/// What was changed by hand on a page that is written and stays so.
#[derive(Default)]
struct ByHand {
    /// Devices and cables, by [`Row::id`].
    rows: BTreeSet<u64>,
    edits: Edits,
    items: BTreeSet<u64>,
    /// Devices and cables that have what was generated again, by [`Row::id`].
    made: BTreeSet<u64>,
    /// What was replaced.
    lost: Vec<Was>,
}

/// Something that was replaced, its name and the former values of what was other.
type Was = (Lost, String, BTreeMap<String, String>);

/// What a run goes by.
pub(super) struct Rules<'a> {
    pub id: u64,
    /// The project before the run, with the cores its wires show in their fields ([`line::show_cores`]).
    pub was: &'a Project,
    /// The cores the project itself does not have in these fields.
    pub shown: &'a HashMap<u64, (String, String)>,
    /// The pages (ids) another user has locked.
    pub held: &'a BTreeSet<u64>,
    /// Pages that are left as they are, with the reason.
    pub stays: &'a BTreeMap<u64, String>,
    /// What gets the generated state whatever was changed there by hand.
    pub replace: &'a BTreeSet<Object>,
    /// Pages (ids) on which nothing named can have it, with the reason.
    pub refused: &'a BTreeMap<u64, String>,
}

/// What is named to be replaced on a page.
#[derive(Default)]
struct Named {
    whole: bool,
    /// Those that were changed by hand, by their keys; empty: the description.
    keys: BTreeSet<String>,
}

impl Named {
    /// Whether more than the description is named.
    fn draws(&self) -> bool {
        self.whole || self.keys.iter().any(|key| !key.is_empty())
    }
}

impl Rules<'_> {
    /// Whether something on the page `id` is to be replaced.
    fn names(&self, id: u64) -> bool {
        !self.refused.contains_key(&id) && self.replace.iter().any(|o| o.page == id)
    }

    /// What of the `edits` on the page `id` is to be replaced.
    fn named(&self, id: u64, edits: &Edits) -> Named {
        if !self.names(id) {
            return Named::default();
        }
        let here = || self.replace.iter().filter(|o| o.page == id);
        let whole = here().any(|o| o.child.is_none());
        let mut keys: BTreeSet<String> = here().filter_map(|o| o.child.clone()).filter(|key| edits.has(key)).collect();
        if whole {
            keys = edits.children.clone();
            keys.extend(edits.description.then(String::new));
        }
        Named { whole, keys }
    }

    /// Why the page `id` of the project may not be changed, whatever is on it.
    fn closed(&self, prj: &Project, id: u64) -> Option<String> {
        let released = Refusal::of(prj, [id]);
        if !prj.pages.iter().any(|p| p.id == id) {
            return Some(tr("A project option switches the page off").into());
        }
        if !released.is_empty() {
            return Some(released.message());
        }
        if self.held.contains(&id) {
            return Some(tr("Another user has locked the page").into());
        }
        self.stays.get(&id).cloned()
    }

    /// The pages other than `id` that may not be changed and were.
    fn broken(&self, prj: &Project, id: u64) -> Option<String> {
        let closed: Vec<&Page> = self.was.pages.iter().filter(|p| p.id != id && (p.locked || self.held.contains(&p.id))).collect();
        let changed: Vec<u64> = closed.into_iter().filter(|p| prj.pages.iter().find(|x| x.id == p.id) != Some(*p)).map(|p| p.id).collect();
        let released = Refusal::of(prj, changed.iter().copied());
        if released.is_empty() { (!changed.is_empty()).then(|| tr("Another user has locked a page it would change too").into()) } else { Some(released.message()) }
    }
}

/// Runs the configuration of `rules` on `prj`: deletes, changes and inserts pages, in this order, so that the tags of
/// what goes are free for what comes.
pub(super) fn attempt(prj: &mut Project, rules: &Rules) -> Result<Attempt, String> {
    let id = rules.id;
    let i = prj.configuration.instance(id).cloned().unwrap_or_default();
    let tree = instances::tree(prj, &i)?;
    let mut run = Run { errors: failing(&tree), ..Default::default() };
    let (mut open, mut going) = (Vec::new(), Vec::new());
    for (made, node) in outdated(prj, &i, &tree) {
        match node.map(|n| (n, drawing(prj, n))) {
            Some((_, Err(e))) => run.errors.push((made.path, e)),
            Some((n, Ok(m))) => open.push((made, n, m)),
            None => going.push(made),
        }
    }
    let fitting = fitting(prj, rules, &tree, open.iter().map(|(made, ..)| made).chain(&going));
    let fits: BTreeSet<u64> = fitting.iter().map(|(made, _)| made.id).collect();
    for (made, node) in fitting {
        open.push((made, node, drawing(prj, node)?));
    }
    let mut stays: Vec<(Made, String)> = Vec::new();
    delete_pages(prj, rules, going, &mut run, &mut stays);
    let mut by_hand: BTreeMap<u64, ByHand> = BTreeMap::new();
    while !open.is_empty() {
        let before = open.len();
        let mut later = Vec::new();
        let mut reasons = Vec::new();
        for (made, node, m) in open {
            match follow(prj, rules, made.id, node, &m) {
                Ok(mut left) => {
                    run.replaced.extend(left.lost.drain(..).map(|(lost, name, was)| Replaced { made: made.clone(), lost, name, was }));
                    by_hand.insert(made.id, left);
                    run.changed.push(made);
                }
                Err(Refused::Stays(reason) | Refused::Undo(reason)) if rules.names(made.id) => return Ok(Attempt::Refused(made.id, reason)),
                Err(Refused::Stays(reason)) => stays.push((made, reason)),
                Err(Refused::Undo(reason)) => return Ok(Attempt::Stays(made.id, reason)),
                Err(Refused::Fails(e)) => run.errors.push((made.path, e)),
                Err(Refused::Later(reason)) => {
                    reasons.push((made.clone(), reason));
                    later.push((made, node, m));
                }
            }
        }
        if later.len() == before {
            stays.extend(reasons);
            break;
        }
        open = later;
    }
    let at: BTreeMap<&str, usize> = tree.iter().enumerate().map(|(n, node)| (node.path.as_str(), n)).collect();
    let rank = |made: &Made| at.get(made.path.as_str()).copied().unwrap_or(tree.len());
    run.changed.sort_by_key(rank);
    run.replaced.sort_by_key(|r| rank(&r.made));
    insert_missing(prj, &i, &tree, &mut run);
    leave_a_page(prj);
    prj.sync_device_ids();
    // The cores go onto the rows as in the step of an edit. The fingerprints are those of what the wires show then: they
    // are compared with that later.
    line::follow_drawn(prj, rules.was, rules.shown);
    let cores = line::show_cores(prj);
    by_hand.extend(run.inserted.iter().map(|made| (made.id, ByHand::default())));
    let mut sharing = sharing(prj, rules, &by_hand);
    // Data that was there before and that no page had as generated is the user's, also when a new page has the device.
    let generated: BTreeSet<u64> = rules.was.pages.iter().flat_map(|p| by_hand::rows(rules.was, p)).filter(|r| !r.by_hand).map(|r| r.id).collect();
    for p in &prj.pages {
        let mut none = BTreeSet::new();
        if let Some((rows, made)) = by_hand.get_mut(&p.id).map(|h| (&mut h.rows, &mut h.made)).or_else(|| Some((sharing.get_mut(&p.id)?, &mut none))) {
            rows.extend(by_hand::rows(prj, p).into_iter().filter(|r| !generated.contains(&r.id) && !made.contains(&r.id) && by_hand::has_data(rules.was, r)).map(|r| r.id));
        }
    }
    for n in 0..prj.pages.len() {
        if let Some(left) = by_hand.get(&prj.pages[n].id) {
            by_hand::note_generated(prj, n, &left.rows, &left.items, left.edits.description);
            // On a page that would not have followed the others are as they were.
            let was = rules.was.pages.iter().find(|p| p.id == prj.pages[n].id && fits.contains(&p.id)).and_then(Page::generated_box);
            if let Some(was) = was {
                by_hand::keep_prints(prj, n, was, &left.edits);
            }
        } else if let Some(rows) = sharing.get(&prj.pages[n].id) {
            by_hand::note_rows(prj, n, rows);
        }
    }
    let detached = |p: &Page| p.component_of(id).is_some_and(|path| i.pins.get(path) == Some(&Pin::Detached));
    run.edits = prj.pages.iter().filter(|p| !detached(p) && stays.iter().all(|(made, _)| made.id != p.id)).flat_map(|p| edits_of(p, id)).collect();
    run.conflicts = stays;
    list_refused(rules, &mut run);
    run.conflicts.sort_by_key(|(made, _)| rank(made));
    run.edits.sort_by_key(|e| rank(&e.made));
    line::hide_cores(prj, &cores);
    Ok(Attempt::Done(run))
}

/// The pages that fit, with their component, on which something changed by hand is to be replaced; those of `listed` do
/// not fit.
fn fitting<'t, 'm>(prj: &Project, rules: &Rules, tree: &'t [Node], listed: impl Iterator<Item = &'m Made>) -> Vec<(Made, &'t Node)> {
    let listed: BTreeSet<u64> = listed.map(|made| made.id).collect();
    prj.whole_pages()
        .filter(|p| rules.names(p.id) && !listed.contains(&p.id))
        .filter_map(|p| {
            let node = tree.iter().find(|n| Some(n.path.as_str()) == p.component_of(rules.id) && gives_page(n) && drawing(prj, n).is_ok())?;
            let edits = by_hand::edits(prj, p);
            let named = rules.named(p.id, &edits);
            let there = !named.keys.is_empty() || (named.whole && !edits.is_empty());
            there.then(|| (Made { path: node.path.clone(), id: p.id, page: p.name.clone() }, node))
        })
        .collect()
}

/// Lists what was named, was changed by hand and stays all the same, with the reason.
fn list_refused(rules: &Rules, run: &mut Run) {
    for o in rules.replace.iter().filter(|o| run.replaced.iter().all(|r| r.made.id != o.page)) {
        let Some(page) = rules.was.whole_pages().find(|p| p.id == o.page) else { continue };
        let edits = by_hand::edits(rules.was, page);
        let refused = rules.refused.get(&o.page);
        // Followed; what was replaced has nothing to show.
        if refused.is_none() && run.changed.iter().any(|made| made.id == o.page) {
            continue;
        }
        if refused.is_none() && !o.child.as_ref().map_or(!edits.is_empty(), |key| edits.page || edits.has(key)) {
            continue;
        }
        if let Some((_, reason)) = run.conflicts.iter_mut().find(|(made, _)| made.id == o.page) {
            if let Some(refused) = refused {
                reason.clone_from(refused);
            }
            continue;
        }
        let reason = refused.cloned().unwrap_or_else(|| tr("The component of the page fails").into());
        let mut listed = false;
        for e in run.edits.iter_mut().filter(|e| e.made.id == o.page && o.child.as_ref().is_none_or(|key| *key == e.child)) {
            e.refused = Some(reason.clone());
            listed = true;
        }
        if listed {
            continue;
        }
        let made = Made { path: page.component_of(rules.id).unwrap_or_default().into(), id: page.id, page: page.name.clone() };
        match &o.child {
            None => run.conflicts.push((made, reason)),
            Some(key) => run.edits.push(Edited { refused: Some(reason), ..edited(page, made, key) }),
        }
    }
}

/// The child `key` of the generated page `p` (empty: its description), which was changed by hand.
fn edited(p: &Page, made: Made, key: &str) -> Edited {
    if key.is_empty() {
        return Edited { made, child: String::new(), item: None, name: p.description.clone(), deleted: false, refused: None };
    }
    let child = p.generated_box().and_then(|b| b.children.get(key));
    let name = child.and_then(|c| name_of(p, c.item));
    let item = child.map(|c| c.item);
    Edited { made, child: key.into(), item: item.filter(|_| name.is_some()), deleted: name.is_none() && item.is_none_or(|id| by_hand::is_deleted(p, id)), name: name.unwrap_or_default(), refused: None }
}

/// The tag of the symbol or the text `id` of the page `p`, if it has one of them.
fn name_of(p: &Page, id: u64) -> Option<String> {
    p.symbols.iter().find(|s| s.id == id).map(|s| s.tag.clone()).or_else(|| p.texts.iter().find(|t| t.id == id).map(|t| t.text.clone()))
}

/// What was changed by hand on the page `p` of the configuration `id` and stayed when it followed.
fn edits_of(p: &Page, id: u64) -> Vec<Edited> {
    let Some(path) = p.component_of(id) else { return Vec::new() };
    let made = Made { path: path.into(), id: p.id, page: p.name.clone() };
    let (description, keys) = by_hand::kept(p);
    description.then_some("").into_iter().chain(keys).map(|key| edited(p, made.clone(), key)).collect()
}

/// The other generated pages with a device or cable of the pages `written`: its data may have changed with them, which is
/// no change by hand. Each with what was changed by hand before the run.
fn sharing(prj: &Project, rules: &Rules, written: &BTreeMap<u64, ByHand>) -> BTreeMap<u64, BTreeSet<u64>> {
    let of = |p: &Page| -> BTreeSet<(bool, String)> { by_hand::rows(prj, p).into_iter().map(|r| (r.cable, r.tag)).collect() };
    let tags: BTreeSet<(bool, String)> = prj.pages.iter().filter(|p| written.contains_key(&p.id)).flat_map(of).collect();
    let others = prj.pages.iter().filter(|p| p.generated_box().is_some_and(|b| b.drawn != 0 || !b.prints.is_empty()) && !written.contains_key(&p.id));
    others
        .filter_map(|p| {
            let was = rules.was.pages.iter().find(|w| w.id == p.id)?;
            if rules.closed(prj, p.id).is_some() || by_hand::edits(rules.was, was).page || of(p).is_disjoint(&tags) {
                return None;
            }
            let rows: BTreeSet<u64> = by_hand::rows(rules.was, was).into_iter().filter(|r| r.by_hand).map(|r| r.id).collect();
            by_hand::rows(prj, p).iter().any(|r| r.by_hand && !rows.contains(&r.id)).then_some((p.id, rows))
        })
        .collect()
}

/// Deletes the pages `going`, whose component is gone, and the data of the devices and cables nothing else uses.
fn delete_pages(prj: &mut Project, rules: &Rules, going: Vec<Made>, run: &mut Run, stays: &mut Vec<(Made, String)>) {
    for made in going {
        let reason = rules.closed(prj, made.id).or_else(|| {
            let page = prj.pages.iter().find(|p| p.id == made.id)?;
            let edits = by_hand::edits(prj, page);
            let named = rules.named(page.id, &edits);
            let mut lost: Vec<Lost> = named.keys.iter().map(|key| Lost::Child(key.clone(), None)).collect();
            if named.whole {
                // What is no item cannot be told, and what was taken out was decided about.
                if by_hand::has_more(prj, page) {
                    return Some(tr("The page has something that was not generated").into());
                }
                if edits.is_empty() && !by_hand::has_own(prj, page) {
                    return None;
                }
                lost.insert(0, Lost::Page);
                lost.extend(by_hand::own_items(page).into_iter().map(Lost::Item));
                run.replaced.extend(lost.into_iter().map(|lost| gone(page, &made, lost)));
                return None;
            }
            if !edits.without(&named.keys).is_empty() {
                return Some(tr("The page was changed by hand").into());
            }
            if by_hand::has_own(prj, page) {
                return Some(tr("The page has something that was not generated").into());
            }
            run.replaced.extend(lost.into_iter().map(|lost| gone(page, &made, lost)));
            None
        });
        match reason {
            Some(reason) => stays.push((made, reason)),
            None => run.deleted.push(made),
        }
    }
    let ids: BTreeSet<u64> = run.deleted.iter().map(|m| m.id).collect();
    run.kept_devices = take_pages(prj, &ids);
}

/// What is lost with the page `p`, which goes as a whole.
fn gone(p: &Page, made: &Made, lost: Lost) -> Replaced {
    let (lost, name) = match lost {
        Lost::Child(key, _) => {
            let e = edited(p, made.clone(), &key);
            (Lost::Child(key, e.item), e.name)
        }
        Lost::Item(id) => (Lost::Item(id), name_of(p, id).unwrap_or_default()),
        other => (other, p.name.clone()),
    };
    Replaced { made: made.clone(), lost, name, was: BTreeMap::new() }
}

/// Takes the pages `ids` out of the project with the data only they used, and gives the devices and cables whose data
/// was changed by hand and stays.
pub(super) fn take_pages(prj: &mut Project, ids: &BTreeSet<u64>) -> Vec<String> {
    if ids.is_empty() {
        return Vec::new();
    }
    let (gone, left): (Vec<Page>, Vec<Page>) = std::mem::take(&mut prj.pages).into_iter().partition(|p| ids.contains(&p.id));
    prj.pages = left.into();
    for p in &gone {
        prj.integration.page_links.remove(&p.id);
    }
    by_hand::drop_data(prj, &gone)
}

/// Gives the page `id` what the component `node` gives now, the drawing of `m`: the values and the macro in place, then
/// the structure identifiers nobody changed. Gives what was changed by hand and stays.
fn follow(prj: &mut Project, rules: &Rules, id: u64, node: &Node, m: &Macro) -> Result<ByHand, Refused> {
    if let Some(reason) = rules.closed(prj, id) {
        return Err(Refused::Stays(reason));
    }
    let placed = m.placed(prj, &node.given).map_err(Refused::Fails)?;
    let new = structure(prj, node, &placed).map_err(Refused::Fails)?;
    let Some(at) = prj.pages.iter().position(|p| p.id == id) else { return Err(Refused::Stays(String::new())) };
    let page = &prj.pages[at];
    let edits = by_hand::edits(prj, page);
    let named = rules.named(id, &edits);
    let Some(mut b) = page.generated_box().cloned().filter(|_| !edits.page || named.whole) else {
        return Err(Refused::Stays(tr("The page was changed by hand").into()));
    };
    if let Some(tag) = by_hand::mixed_device(page).filter(|_| named.whole && edits.page) {
        return Err(Refused::Stays(tr_fmt!("{} was given to another device by hand. Give it its own tag back first", tag)));
    }
    let mut had = former(prj, &b);
    let dt = {
        // What was generated before; the drawing alone gives what the component does not.
        let drawn = had.as_ref().and_then(|h| h.placed(prj, &b.values).ok()).unwrap_or_else(|| placed.clone());
        let was = structure_of(prj, &b.structure, &drawn).unwrap_or_default();
        let mut dt = Dt::of_page(page);
        for aspect in Aspect::ALL.into_iter().filter(|a| crate::structure::clean_aspect(was.get(*a)) == Dt::of_page(page).get(*a)) {
            *dt.get_mut(aspect) = new.get(aspect).to_string();
        }
        dt
    };
    if let Some(reason) = tags_block(prj, rules, at, &dt) {
        return Err(Refused::Later(reason));
    }
    // As it was before the run: another page of the same device can have followed already.
    let (mut rows, mut others): (Vec<Row>, Vec<Row>) = rules.was.pages.iter().filter(|p| p.id == id).flat_map(|p| by_hand::rows(rules.was, p)).partition(|r| r.by_hand);
    let now = record(node, m, rules.id);
    let mut left = ByHand { edits: if named.whole { Edits::default() } else { edits.clone().without(&named.keys) }, ..Default::default() };
    let reset = !named.keys.is_empty() || (named.whole && !edits.is_empty());
    if reset {
        // First as it was generated, then as everything else that nobody changed.
        let (of, values) = had.as_ref().map_or((m, &now.values), |h| (h, &b.values));
        let alone = generated_alone(prj, of, values, &b).map_err(Refused::Undo)?;
        left.lost = set_back(prj, at, had.as_ref(), (of, values), &alone, (&b, &named, &left.edits)).map_err(Refused::Undo)?;
        b = prj.pages[at].generated_box().cloned().unwrap_or(b);
        if named.draws() {
            had.get_or_insert_with(|| m.clone());
        }
        let made = by_hand::data_as_made(prj, &prj.pages[at], &alone);
        // The device of a symbol that is there again.
        let known: BTreeSet<u64> = rows.iter().chain(&others).map(|r| r.id).collect();
        let back = by_hand::rows(prj, &prj.pages[at]).into_iter().filter(|r| !known.contains(&r.id));
        let (generated, own): (Vec<Row>, Vec<Row>) = back.partition(|r| made.contains(&r.id));
        left.made.extend(generated.iter().map(|r| r.id));
        others.extend(generated);
        rows.extend(own);
        if named.whole {
            let (generated, own): (Vec<Row>, Vec<Row>) = rows.into_iter().partition(|r| made.contains(&r.id));
            left.made.extend(generated.iter().map(|r| r.id));
            others.extend(generated);
            rows = own;
        }
    }
    let redrawn = (&b.name, &b.variant, &b.values, b.source) != (&now.name, &now.variant, &now.values, now.source);
    if redrawn {
        redraw(prj, at, (&b, &left.edits), had.as_ref(), m, &now, &placed)?;
        for r in rows.iter().filter(|r| by_hand::data_of(prj, r) != by_hand::data_of(rules.was, r)) {
            if !named.whole {
                return Err(Refused::Undo(tr_fmt!("The data of {} was changed by hand and would change", r.tag)));
            }
            let field = |v: &serde_json::Value| -> BTreeMap<String, String> { v.as_object().into_iter().flatten().map(|(k, v)| (k.clone(), v.as_str().map_or_else(|| v.to_string(), String::from))).collect() };
            left.lost.push((Lost::Data, r.tag.clone(), others_than(&field(&by_hand::data_of(rules.was, r)), &field(&by_hand::data_of(prj, r)))));
        }
        if named.whole && !rows.is_empty() {
            let alone = generated_alone(prj, m, &now.values, &MacroBox { structure: now.structure.clone(), ..b.clone() }).map_err(Refused::Undo)?;
            let made = by_hand::data_as_made(prj, &prj.pages[at], &alone);
            rows.retain(|r| !made.contains(&r.id));
            left.made.extend(made);
        }
    }
    if redrawn || reset {
        // A core can carry a connection of another page, which nothing of the drawing tells.
        let own: Vec<u64> = rules.was.pages.iter().filter(|p| p.id == id).flat_map(|p| &p.symbols).map(|s| s.id).collect();
        let mut gone = others.iter().filter(|r| r.cable && !prj.cables.iter().any(|c| c.id == r.id)).filter_map(|r| rules.was.cables.iter().find(|c| c.id == r.id));
        if let Some(c) = gone.find(|c| by_hand::carries(prj, c, &own)) {
            return Err(Refused::Undo(tr_fmt!("The data of {} was changed by hand and would change", c.tag)));
        }
        // New devices came with the drawing.
        if let Some(reason) = tags_block(prj, rules, at, &dt) {
            return Err(Refused::Undo(reason));
        }
    }
    if dt != Dt::of_page(&prj.pages[at]) {
        ops::set_page_structure(prj, at, &dt, true);
    }
    if let Some(reason) = rules.broken(prj, id) {
        return Err(Refused::Undo(reason));
    }
    if let Some(x) = prj.pages[at].macro_boxes.iter_mut().find(|x| x.id == b.id) {
        let children = std::mem::take(&mut x.children);
        *x = MacroBox { id: b.id, items: std::mem::take(&mut x.items), detached: detached_in(&b, &children), children, ..now };
    }
    left.rows = rows.into_iter().map(|r| r.id).collect();
    left.items = left.edits.items(&b);
    Ok(left)
}

/// What was taken out of the generated set of the box `b`, by the keys the new drawing has for it.
fn detached_in(b: &MacroBox, children: &Children) -> BTreeMap<String, bool> {
    let key_now = |key: &String| {
        let item = b.children.get(key)?.item;
        let same = children.get(key).is_some_and(|c| c.item == item);
        if same { None } else { children.iter().find(|(_, c)| c.item == item && item != 0).map(|(key, _)| key.clone()) }
    };
    b.detached.keys().map(|key| (key_now(key).unwrap_or_else(|| key.clone()), true)).collect()
}

/// The page of the box `b` as `m` generates it with `values`, on a project of its own.
fn generated_alone(prj: &Project, m: &Macro, values: &Values, b: &MacroBox) -> Result<Project, String> {
    let mut alone = convert::bare(prj);
    let placed = m.placed(&alone, values)?;
    let structure = structure_of(&alone, &b.structure, &placed)?;
    let record = MacroBox { structure: b.structure.clone(), ..macro_boxes::of_page(m, values, b.made_by.clone().unwrap_or_default()) };
    insert(&mut alone, (0, 0), &placed, &structure, record, macros::page_kind(m));
    alone.sync_device_ids();
    show_all_cores(&mut alone);
    by_hand::note_generated(&mut alone, 0, &BTreeSet::new(), &BTreeSet::new(), false);
    Ok(alone)
}

/// Gives the wires of `prj` the cores they show once the cores drawn are on the rows.
pub(super) fn show_all_cores(prj: &mut Project) {
    line::sync(prj);
    line::show_cores(prj);
}

/// Gives what is `named` on the page `at` the state it was generated with: that of the page in `alone`, which `of` gives
/// with `values`. What else was changed (`edits`) stays. Gives what it was before; refused if something cannot be as it
/// was generated.
fn set_back(prj: &mut Project, at: usize, had: Option<&Macro>, (of, values): (&Macro, &Values), alone: &Project, (b, named, edits): (&MacroBox, &Named, &Edits)) -> Result<Vec<Was>, String> {
    let (page, start) = (prj.pages[at].clone(), prj.clone());
    let before = by_hand::contents(prj, &page);
    if named.draws() {
        macros::import_properties(prj, of, false);
        if named.whole {
            by_hand::drop_typed(prj, at);
        }
        let plain = |m: &Macro| Macro { autoconnect: false, ..m.clone() };
        let keep = Keep { items: edits.items(b), description: true, reset: named.keys.clone(), reset_all: named.whole };
        macro_boxes::change_except(prj, at, b.id, had.map(plain).as_ref(), &plain(of), values, &keep)?;
    }
    if named.keys.contains("") {
        prj.pages[at].description.clone_from(&alone.pages[0].description);
    }
    line::follow_drawn(prj, &start, &HashMap::new());
    line::show_cores(prj);
    if !by_hand::is_as_made(prj, &prj.pages[at], alone, &named.keys, named.whole) {
        return Err(tr("It cannot be set back to what was generated").into());
    }
    let after = by_hand::contents(prj, &prj.pages[at]);
    let was = |id: u64| before.get(&id).map(|old| others_than(old, after.get(&id).unwrap_or(&BTreeMap::new()))).unwrap_or_default();
    let mut lost = Vec::new();
    for key in &named.keys {
        let e = edited(&page, Made { path: String::new(), id: page.id, page: String::new() }, key);
        let fields = if key.is_empty() { BTreeMap::new() } else { e.item.map(was).unwrap_or_default() };
        lost.push((Lost::Child(key.clone(), e.item), e.name, fields));
    }
    if named.whole {
        let keys: BTreeMap<u64, &String> = b.children.iter().map(|(key, c)| (c.item, key)).collect();
        for id in before.keys() {
            let (key, fields) = (keys.get(id), was(*id));
            if !fields.is_empty() && key.is_none_or(|key| !named.keys.contains(*key)) {
                lost.push((key.map_or(Lost::Item(*id), |key| Lost::Child(key.to_string(), Some(*id))), name_of(&page, *id).unwrap_or_default(), fields));
            }
        }
        // What was deleted and is there again; a symbol or text is told by its key.
        let now: BTreeSet<u64> = prj.pages[at].generated_box().into_iter().flat_map(|b| b.children.values()).map(|c| c.item).collect();
        lost.extend(after.keys().filter(|id| !before.contains_key(id) && !now.contains(id)).map(|id| (Lost::Item(*id), String::new(), BTreeMap::new())));
    }
    Ok(lost)
}

/// The entries of `old` that `new` has otherwise or not at all, and those only `new` has, which were blank.
fn others_than(old: &BTreeMap<String, String>, new: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let blank = String::new();
    let keys = old.keys().chain(new.keys()).collect::<BTreeSet<_>>();
    keys.into_iter().filter(|key| old.get(*key) != new.get(*key)).map(|key| (key.clone(), old.get(key).unwrap_or(&blank).clone())).collect()
}

/// Changes the drawing of the page `at` from that of the box `b` to that of `m` with the values of `now`, but for the
/// `edits`.
fn redraw(prj: &mut Project, at: usize, (b, edits): (&MacroBox, &Edits), had: Option<&Macro>, m: &Macro, now: &MacroBox, placed: &Placed) -> Result<(), Refused> {
    let definitions = prj.property_db.clone();
    macros::import_properties(prj, m, false);
    // What the user changed or took out of the generated set.
    let own_description = edits.description || b.is_detached("");
    if b.items.is_empty() && edits.children.is_empty() && b.children.is_empty() {
        // Nothing is there to change: the drawing was empty.
        let description = prj.pages[at].description.clone();
        let own: BTreeSet<u64> = ops::all_ids(&prj.pages[at]).into_iter().collect();
        let here = Dt::of_page(&prj.pages[at]);
        macros::fill_page(prj, at, &placed.clip, &here, &placed.page_description);
        let page = &mut prj.pages[at];
        if own_description {
            page.description = description;
        }
        let items: Vec<u64> = ops::all_ids(page).into_iter().filter(|id| !own.contains(id)).collect();
        let children = macro_boxes::children_of_page(page, &items, placed);
        if let Some(x) = page.macro_boxes.iter_mut().find(|x| x.id == b.id) {
            (x.items, x.children) = (items, children);
        }
        return Ok(());
    }
    // A page of a configuration is generated without automatic connections.
    let plain = |m: &Macro| Macro { autoconnect: false, ..m.clone() };
    let keep = Keep { items: edits.items(b), description: own_description, ..Default::default() };
    if let Err(e) = macro_boxes::change_except(prj, at, b.id, had.map(plain).as_ref(), &plain(m), &now.values, &keep) {
        prj.property_db = definitions;
        return Err(Refused::Stays(e));
    }
    if !own_description {
        prj.pages[at].description.clone_from(&placed.page_description);
    }
    Ok(())
}

/// The macro the box `b` was generated from, if the project still has it as it was, in whatever standard: also when its
/// standards give another one of the name by now.
pub(super) fn former(prj: &Project, b: &MacroBox) -> Option<Macro> {
    let same = |m: &Macro| macro_boxes::of_page(m, &b.values, MadeBy::default()).source == b.source;
    macro_boxes::versions(prj, &b.name).into_iter().filter_map(|m| m.with_variant(&b.variant)).find(same)
}

/// Why the devices of the page `at` cannot move along into the structure `dt`: a tag is taken, or a released or held
/// page has a function of one of them.
fn tags_block(prj: &Project, rules: &Rules, at: usize, dt: &Dt) -> Option<String> {
    let old = Dt::of_page(&prj.pages[at]);
    if old == *dt {
        return None;
    }
    let tags: BTreeSet<&str> = prj.pages[at].symbols.iter().map(|s| s.tag.as_str()).filter(|t| !t.is_empty()).collect();
    tags.into_iter().find_map(|tag| {
        let moved = dt.complete(&old.relative(tag));
        if moved == tag {
            return None;
        }
        let held = || prj.pages.iter().any(|p| rules.held.contains(&p.id) && p.symbols.iter().any(|s| s.tag == tag));
        ops::rename_problem(prj, tag, &moved).or_else(|| held().then(|| tr("Another user has locked a page it would change too").into()))
    })
}

#[cfg(test)]
mod tests;
