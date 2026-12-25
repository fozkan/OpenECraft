//! Whether an edit of a page left the connections of its cables as they were, told from the page before and after it
//! without a netlist of the project ([`same_connections`]). The answer is cautious: where the page alone does not tell,
//! it is no, and the caller builds the netlists.

use super::*;
use crate::model::{DeviceBoxRole, Wire};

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
fn moved_only(a: &SymbolInst, b: &SymbolInst) -> bool {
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
    let scan = PageScan::new(prj, page, false, &BlockBases::new());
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

/// Whether every connection a cable core can be on ([`cored`]) is there on the page `was` as `now`, after an edit that
/// changed pages only (`prj`: the project after it): what changed holds no wire of a cable, none of the connection
/// points `ends` (those of the core rows and of the pre-planned points) and joins no other place. No where the page
/// alone does not tell.
pub(crate) fn same_cored(prj: &Project, was: &Page, now: &Page, ends: &HashSet<End>) -> bool {
    if was.kind != now.kind || was.type_key != now.type_key || was.values != now.values || was.junctions != now.junctions || was.conn_defs != now.conn_defs {
        return false;
    }
    if !prj.analysed(was) && !prj.analysed(now) {
        return true;
    }
    let (Some(old), Some(new)) = (groups(prj, was), groups(prj, now)) else { return false };
    let view = std::cell::OnceCell::new();
    let views = || *view.get_or_init(|| prj.pages.iter().flat_map(|pg| &pg.symbols).any(|s| s.box_role == DeviceBoxRole::View && device_boxes::is_box(s)));
    let held = |g: &Group| g.cabled() || g.open(&views) || g.points.iter().any(|e| ends.contains(e));
    // A move alone changes what is joined where the wires are traced: on the page, or for a net of more pages on any.
    let drawn = traced(prj, was) || traced(prj, now);
    let anywhere = std::cell::OnceCell::new();
    let same = |key: &GroupKey| match (old.get(key), new.get(key)) {
        (Some(a), Some(b)) => a.alike(b) && (a.untouched(b) || !drawn && !(a.open(&views) && *anywhere.get_or_init(|| prj.pages.iter().any(|pg| traced(prj, pg))))),
        _ => false,
    };
    let come = new.keys().filter(|key| !old.contains_key(*key));
    !old.keys().chain(come).filter(|&key| !same(key)).any(|key| [old.get(key), new.get(key)].into_iter().flatten().any(held))
}

#[cfg(test)]
mod tests;
