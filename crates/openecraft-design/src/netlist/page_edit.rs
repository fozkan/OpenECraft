//! Whether an edit of a page left the connections of its cables as they were, told from the page before and after it
//! without a netlist of the project ([`same_connections`]). The answer is cautious: where the page alone does not tell,
//! it is no, and the caller builds the netlists.

use super::*;
use crate::model::{ConnDef, DeviceBoxRole, Wire};
use std::cell::RefCell;
use std::sync::Weak;

/// A connection point: symbol ID and pin.
type End = (u64, usize);
/// The lowest wire ID and the lowest connection point of a group.
type GroupKey = (u64, End);

/// What hangs together on a page with the sides of terminals apart: the part of a net of the page.
#[derive(Default)]
struct Group<'a> {
    /// Its connection points in the order they are chained in ([`chained_pins`]).
    points: Vec<End>,
    symbols: Vec<&'a SymbolInst>,
    /// By ID.
    wires: Vec<&'a Wire>,
    /// The wires that end at a connection point.
    ends: Vec<(u64, End)>,
    /// The potentials and interruption points that join it to other groups.
    names: Vec<String>,
    /// The connection points of devices its pin views show.
    shown: Vec<(String, String)>,
    /// It has a connection point a pin view can show.
    device: bool,
}

impl Group<'_> {
    fn cabled(&self) -> bool {
        self.wires.iter().any(|w| !w.cable.is_empty())
    }

    /// Whether more than this group may be on its net; `views`: the project has pin views.
    fn open(&self, views: &dyn Fn() -> bool) -> bool {
        !self.names.is_empty() || !self.shown.is_empty() || (self.device && views())
    }

    /// Nothing of it was moved or edited.
    fn untouched(&self, now: &Group) -> bool {
        self.wires == now.wires && self.symbols == now.symbols
    }

    /// The same connection points in the same order on the same wires, wherever they are drawn.
    fn alike(&self, now: &Group) -> bool {
        self.points == now.points
            && self.ends == now.ends
            && self.names == now.names
            && self.shown == now.shown
            && self.device == now.device
            && self.symbols.len() == now.symbols.len()
            && self.symbols.iter().zip(&now.symbols).all(|(a, b)| moved_only(a, b))
            && self.wires.len() == now.wires.len()
            && self.wires.iter().zip(&now.wires).all(|(a, b)| (a.id, &a.cable, &a.core) == (b.id, &b.cable, &b.core))
    }
}

/// `b` is `a`, perhaps at another place.
pub(super) fn moved_only(a: &SymbolInst, b: &SymbolInst) -> bool {
    if a == b {
        return true;
    }
    let mut moved = a.clone();
    (moved.pos, moved.rot, moved.mirror) = (b.pos, b.rot, b.mirror);
    moved == *b
}

/// The groups of `page`; `None` where an ID is there twice (old files).
fn groups<'a>(prj: &Project, page: &'a Page) -> Option<HashMap<GroupKey, Group<'a>>> {
    let symbols: HashMap<u64, &SymbolInst> = page.symbols.iter().map(|s| (s.id, s)).collect();
    let wires: HashMap<u64, &Wire> = page.wires.iter().map(|w| (w.id, w)).collect();
    if symbols.len() != page.symbols.len() || wires.len() != page.wires.len() {
        return None;
    }
    // The blocks give the keys of terminals, which join nothing while the sides are apart.
    let scan = PageScan::new(prj, page, Sides::Apart, &BlockBases::new());
    let mut all: Vec<Group> = (0..scan.nodes).map(|_| Group::default()).collect();
    let mut at: HashMap<End, P> = HashMap::new();
    for &(id, pin, node) in &scan.connection_points {
        let s = *symbols.get(&id)?;
        let q = prj.symbol(&s.sym)?.pin_world(pin, s.pos, s.rot, s.mirror);
        at.insert((id, pin), q);
        let group = &mut all[node];
        group.points.push((id, pin));
        if group.symbols.last().is_none_or(|last| last.id != id) {
            group.symbols.push(s);
        }
    }
    for (id, node) in &scan.wires {
        all[*node].wires.push(*wires.get(id)?);
    }
    for (name, node) in &scan.named {
        all[*node].names.push(name.clone());
    }
    for v in &scan.shown {
        all[v.node].shown.push(v.key.clone());
    }
    for (_, node) in &scan.device_pins {
        all[*node].device = true;
    }
    let mut out = HashMap::new();
    for mut group in all {
        group.points.sort_by(|a, b| at[a].x.total_cmp(&at[b].x).then(at[a].y.total_cmp(&at[b].y)));
        group.wires.sort_by_key(|w| w.id);
        group.names.sort();
        group.shown.sort();
        for w in &group.wires {
            group.ends.extend(group.points.iter().filter(|e| at[*e].same(w.a) || at[*e].same(w.b)).map(|e| (w.id, *e)));
        }
        let key = (group.wires.first().map_or(0, |w| w.id), group.points.iter().min().copied().unwrap_or_default());
        out.insert(key, group);
    }
    Some(out)
}

/// Whether the wires of `page` are traced by where they are drawn ([`paths`], [`junctions`]), so that a move alone may
/// change what they connect.
fn traced(prj: &Project, page: &Page) -> bool {
    super::contacts::enabled(prj, page)
        || page.values.use_drawn_wire_targets()
        || page.junctions.iter().any(|j| !j.is_corner())
        || page.symbols.iter().any(|s| prj.symbol(&s.sym).is_some_and(|d| d.directed_junction))
}

/// Whether every connection the wires of a cable on the page `was` run on is there on it as `now`, after an edit that
/// changed pages only (`prj`: the project after it). No where the page alone does not tell.
pub(crate) fn same_connections(prj: &Project, was: &Page, now: &Page) -> bool {
    if was.kind != now.kind || was.type_key != now.type_key || was.values != now.values || was.junctions != now.junctions {
        return false;
    }
    if !prj.analysed(now) {
        return true;
    }
    let (Some(old), Some(new)) = (groups(prj, was), groups(prj, now)) else { return false };
    let drawn = traced(prj, was) || traced(prj, now);
    let same = |key: &GroupKey| match (old.get(key), new.get(key)) {
        (Some(a), Some(b)) => a.alike(b) && (!drawn || a.untouched(b)),
        _ => false,
    };
    let come = new.keys().filter(|key| !old.contains_key(*key));
    let differ: Vec<&GroupKey> = old.keys().chain(come).filter(|&key| !same(key)).collect();
    if differ.iter().any(|key| old.get(*key).is_some_and(Group::cabled)) {
        return false;
    }
    let view = std::cell::OnceCell::new();
    let views = || *view.get_or_init(|| prj.pages.iter().flat_map(|pg| &pg.symbols).any(|s| s.box_role == DeviceBoxRole::View && device_boxes::is_box(s)));
    let moved: Vec<&GroupKey> = old.iter().filter(|(key, a)| new.get(*key).is_none_or(|b| !a.untouched(b))).map(|(key, _)| key).collect();
    if differ.is_empty() && moved.is_empty() {
        return true;
    }
    // A cable on a potential, an interruption point or a pin view runs on a net of more than its group.
    if !old.values().any(|g| g.cabled() && g.open(&views)) {
        return true;
    }
    if differ.iter().any(|key| [old.get(*key), new.get(*key)].into_iter().flatten().any(|g| g.open(&views))) {
        return false;
    }
    // The routes of such a net are traced over all its pages.
    !moved.iter().any(|key| old[*key].open(&views)) || !prj.pages.iter().any(|pg| traced(prj, pg))
}

/// Whether every connection a cable core can be on ([`cored`]) is there on the pages as before, after an edit that changed
/// the pages `changed` only (as they were and are; `prj`: the project after it): what changed holds no wire of a cable and
/// none of the connection points of the core rows (`rows`) and of the pre-planned points, and no potential, interruption
/// point or pin view takes it to a core elsewhere ([`cores_on_names`]). A definition point on a wire gives a number, a
/// colour or a cross-section and joins nothing: only the pre-planned ones are compared. No where that cannot be told. What it asks of the
/// other pages is kept from edit to edit ([`Known`]).
pub(crate) fn same_cored(prj: &Project, changed: &[(&Page, &Page)], rows: &dyn Fn() -> HashSet<End>) -> bool {
    KNOWN.with_borrow_mut(|known| same_cored_with(known, prj, changed, rows))
}

fn same_cored_with(known: &mut Known, prj: &Project, changed: &[(&Page, &Page)], rows: &dyn Fn() -> HashSet<End>) -> bool {
    known.follow(prj);
    let held = std::cell::OnceCell::new();
    // The pages changed have the pre-planned points they had, else it is no before one is asked for.
    let ends = || held.get_or_init(|| rows().into_iter().chain(known.pages.iter().flat_map(|k| &k.planned).copied()).collect::<HashSet<End>>());
    // What changed may be on a net of more than its group.
    let mut reaches = false;
    // Something with a connection point a pin view can show changed.
    let mut device = false;
    for &(was, now) in changed.iter().filter(|(was, now)| was != now) {
        if was.id != now.id || was.kind != now.kind || was.type_key != now.type_key || was.values != now.values || !planned(was).eq(planned(now)) {
            return false;
        }
        if !prj.analysed(was) && !prj.analysed(now) {
            continue;
        }
        let (Some(old), Some(new)) = (groups(prj, was), groups(prj, now)) else { return false };
        // A move alone changes what is joined where the wires are traced.
        let drawn = traced(prj, was) || traced(prj, now);
        // A junction is in no group: with another one each group of the page may be joined otherwise.
        let led = was.junctions != now.junctions;
        let come = new.keys().filter(|key| !old.contains_key(*key));
        for key in old.keys().chain(come) {
            let sides = [old.get(key), new.get(key)];
            let alike = match sides {
                [Some(a), Some(b)] if !led && a.untouched(b) && a.alike(b) => continue,
                [Some(a), Some(b)] => a.alike(b) && !drawn,
                _ => false,
            };
            let mut groups = sides.into_iter().flatten();
            if !alike && groups.clone().any(|g| g.cabled() || g.points.iter().any(|e| ends().contains(e))) {
                return false;
            }
            // Moved, it may be chained in another order with the other places of its net.
            reaches |= groups.clone().any(|g| !g.names.is_empty() || !g.shown.is_empty());
            device |= groups.any(|g| g.device);
        }
    }
    if (reaches || device) && (known.pages.iter().any(|k| k.view) || changed.iter().any(|(was, _)| has_view(was))) {
        return false;
    }
    if !reaches {
        return true;
    }
    let ends = ends().clone();
    // shortcut: a core on any potential sends every edit of one to the whole search; follow the names from page to page when that gets slow.
    let table = prj.symbol_table();
    !known.any_core_on_a_name(prj, &table, &ends) && !changed.iter().any(|(was, _)| cores_on_names(prj, &table, was, &ends))
}

/// The pre-planned points of the page, the only definition points the connections are read from.
fn planned(page: &Page) -> impl Iterator<Item = &ConnDef> {
    page.conn_defs.iter().filter(|cd| cd.planned().is_some())
}

fn has_view(page: &Page) -> bool {
    page.symbols.iter().any(|s| s.box_role == DeviceBoxRole::View && device_boxes::is_box(s))
}

thread_local! {
    /// Of the project asked about last on this thread.
    static KNOWN: RefCell<Known> = RefCell::default();
}

/// What [`same_cored`] asks of every page, kept while the page is the same shared one, so that an edit reads the pages it
/// changed and not the whole project.
#[derive(Default)]
struct Known {
    pages: Vec<KnownPage>,
    /// What the answers of [`cores_on_names`] were given for beside the page.
    symbols: crate::model::symlib::SymbolList,
    standards: crate::model::standards::Standards,
    page_types: Vec<crate::model::page_types::PageType>,
    ends: HashSet<End>,
}

struct KnownPage {
    /// Weak: it keeps the address from being given to another page, and a page it knows from being changed in place.
    page: Weak<Page>,
    /// It has a box that shows the connection points of a device ([`has_view`]).
    view: bool,
    /// The ends of its pre-planned points.
    planned: Vec<End>,
    /// [`cores_on_names`], once asked for.
    core_on_a_name: Option<bool>,
}

impl KnownPage {
    fn new(page: &Arc<Page>) -> KnownPage {
        let planned = page.conn_defs.iter().filter_map(|cd| cd.planned()).flat_map(|(a, b)| [(a.0, a.1), (b.0, b.1)]).collect();
        KnownPage { page: Arc::downgrade(page), view: has_view(page), planned, core_on_a_name: None }
    }
}

impl Known {
    /// Reads the pages of `prj` that are others than at the last call.
    fn follow(&mut self, prj: &Project) {
        let pages = prj.pages.as_arcs();
        self.pages.truncate(pages.len());
        for (known, page) in self.pages.iter_mut().zip(pages).filter(|(k, page)| k.page.as_ptr() != Arc::as_ptr(page)) {
            *known = KnownPage::new(page);
        }
        self.pages.extend(pages[self.pages.len()..].iter().map(KnownPage::new));
    }

    /// Whether [`cores_on_names`] holds for a page of `prj`, whose pages were just followed.
    fn any_core_on_a_name(&mut self, prj: &Project, table: &crate::symlib::Symbols, ends: &HashSet<End>) -> bool {
        if !self.symbols.same_snapshot(&prj.symbols) || self.standards != prj.standards || self.page_types != prj.page_types || self.ends != *ends {
            self.pages.iter_mut().for_each(|k| k.core_on_a_name = None);
            (self.symbols, self.standards, self.page_types, self.ends) = (prj.symbols.clone(), prj.standards.clone(), prj.page_types.clone(), ends.clone());
        }
        self.pages.iter_mut().zip(&prj.pages).any(|(k, page)| *k.core_on_a_name.get_or_insert_with(|| cores_on_names(prj, table, page, ends)))
    }
}

/// Whether a wire of a cable or one of the connection points `ends` hangs together with a potential or an interruption
/// point on `page`, so that a core may run on a net of more pages. Follows the wires from the cores alone; more than what
/// [`PageScan`] joins may be taken as joined, never less.
fn cores_on_names(prj: &Project, table: &crate::symlib::Symbols, page: &Page, ends: &HashSet<End>) -> bool {
    let cabled = page.wires.iter().any(|w| !w.cable.is_empty());
    if !cabled && (ends.is_empty() || !page.symbols.iter().any(|s| ends.iter().any(|e| e.0 == s.id))) {
        return false;
    }
    if !prj.analysed(page) {
        return false;
    }
    let named = |f: Func| matches!(f, Func::Potential | Func::Interruption);
    // The connection points of each symbol, whether it names a net and whether it joins its points.
    let symbols: Vec<(u64, Vec<P>, bool, bool)> = page.symbols.iter().filter_map(|s| {
        let def = table.get(&s.sym)?;
        let at = (0..def.pins.len()).map(|i| def.pin_world(i, s.pos, s.rot, s.mirror)).collect();
        Some((s.id, at, named(def.func), !def.bridges.is_empty() && !def.func.is_feedthrough() || !s.passages(&def).is_empty()))
    }).collect();
    if !symbols.iter().any(|s| s.2) {
        return false;
    }
    // Pages with contacts of their own rules join more than what touches.
    if contacts::enabled(prj, page) {
        return true;
    }
    let on = |w: &Wire, q: P| w.a.same(q) || w.b.same(q) || w.contact_inside(q);
    // What a core reaches: wires, and places where something else may touch them.
    let mut wires: Vec<bool> = page.wires.iter().map(|w| !w.cable.is_empty()).collect();
    let mut places: Vec<P> = symbols.iter().flat_map(|s| s.1.iter().enumerate().filter(|(i, _)| ends.contains(&(s.0, *i))).map(|(_, q)| *q)).collect();
    let mut seen = vec![false; symbols.len()];
    loop {
        let before = (wires.iter().filter(|w| **w).count(), places.len());
        for (i, w) in page.wires.iter().enumerate() {
            let touches = |(_, o): (usize, &Wire)| on(w, o.a) || on(w, o.b) || on(o, w.a) || on(o, w.b) || page.junctions.iter().any(|j| on(w, j.pos) && on(o, j.pos));
            wires[i] = wires[i] || places.iter().any(|q| on(w, *q)) || page.wires.iter().enumerate().filter(|(k, _)| wires[*k]).any(touches);
        }
        for (k, (_, at, named, joins)) in symbols.iter().enumerate().filter(|(k, _)| !seen[*k]).collect::<Vec<_>>() {
            let reached = |q: &P| places.iter().any(|o| o.same(*q)) || page.wires.iter().enumerate().any(|(i, w)| wires[i] && on(w, *q));
            let touched: Vec<P> = at.iter().copied().filter(|q| reached(q)).collect();
            if touched.is_empty() {
                continue;
            }
            if *named {
                return true;
            }
            // Its other points too when it joins them; else it is looked at again, as the core may reach another of them.
            seen[k] = *joins || touched.len() == at.len();
            for q in if *joins { at.clone() } else { touched } {
                if !places.iter().any(|o| o.same(q)) {
                    places.push(q);
                }
            }
        }
        if before == (wires.iter().filter(|w| **w).count(), places.len()) {
            return false;
        }
    }
}

#[cfg(test)]
mod tests;
