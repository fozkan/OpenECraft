//! A harness laid out in an enclosure, a cabinet or a room ([`Harness::space`], roadmap 2.42): its nodes and curves are
//! coordinates of that enclosure and move with it, and a node mounted on an item of the panel layout ([`Node::item`]) stands
//! where the item stands. Everything else reads the harness in layout coordinates ([`in_layout`]).

use super::{topology, Harness, Wired};
use crate::model::harness::Node;
use crate::model::Project;
use crate::netlist::{Connection, PinRef};
use crate::panel::{self, Layout, PanelItem};
use crate::routing3d::{device_end, room_point};
use openecraft_parts::vec3::{add, dist, sub, V3};
use std::borrow::Cow;

/// The enclosure (index) the harness is laid out in; `None`: in none, or in one that is gone.
pub fn space_of(layout: &Layout, h: &Harness) -> Option<usize> {
    layout.enclosures.iter().position(|e| h.space != 0 && e.id == h.space)
}

/// Where the coordinates of the harness start in the layout.
pub fn origin(layout: &Layout, h: &Harness) -> V3 {
    space_of(layout, h).map_or([0.0; 3], |k| panel::positions(layout)[k])
}

/// A harness in the enclosure `space` can have a connector in the enclosure `ei`: in its line-up, and from a room in the
/// cabinets that stand in it.
pub(super) fn reaches(layout: &Layout, space: usize, ei: usize) -> bool {
    panel::lineup_of(layout, space).contains(&ei) || panel::room_of(layout, ei) == Some(space)
}

/// The item `id` of the layout with its enclosure.
pub(super) fn item(layout: &Layout, id: u64) -> Option<(usize, &PanelItem)> {
    layout.enclosures.iter().enumerate().filter(|_| id != 0).find_map(|(ei, e)| e.item(id).map(|it| (ei, it)))
}

/// Without the noise of the sums: a place put into a space and taken out again is the same number.
fn clean(q: V3) -> V3 {
    q.map(|v| ((f64::from(v) * 1000.0).round() / 1000.0) as f32)
}

/// Where the devices of a harness in the enclosure `space` stand.
pub(super) struct Places<'a> {
    prj: &'a Project,
    pub(super) pos: Vec<V3>,
    space: usize,
    /// The cabinets that stand in the space.
    cabinets: Vec<usize>,
    /// The connection points of the harness, each with the item it is at.
    pins: Vec<(PinRef, Option<u64>)>,
}

impl<'a> Places<'a> {
    pub(super) fn new(prj: &'a Project, conns: &[Connection], tag: &str, space: usize) -> Places<'a> {
        let items = panel::DeviceItems::new(&prj.layout);
        // The analysis may be older than the project: a symbol that is gone is left out.
        let there = |p: &PinRef| prj.pages.get(p.page).is_some_and(|page| p.sym < page.symbols.len());
        let pins = conns.iter().filter(|c| c.harness == tag).flat_map(|c| [c.a, c.b]).filter(there);
        let pins = pins.map(|p| (p, items.locate(prj, &prj.pages[p.page].symbols[p.sym]).map(|(_, it)| it.id))).collect();
        Places { prj, pos: panel::positions(&prj.layout), space, cabinets: panel::cabinets_in(&prj.layout, space), pins }
    }

    /// Where the item stands (layout coordinates, the door closed): the middle of its connection points the harness uses,
    /// without one the middle of its front.
    fn of(&self, id: u64) -> Option<V3> {
        let (ei, it) = item(&self.prj.layout, id).filter(|(ei, _)| reaches(&self.prj.layout, self.space, *ei))?;
        let pins: Vec<PinRef> = self.pins.iter().filter(|(_, at)| *at == Some(id)).map(|(p, _)| *p).collect();
        let end = if pins.is_empty() { None } else { Some(device_end(self.prj, &self.pos, &it.tag, &pins)) };
        let front = || add(panel::face_point(&self.prj.layout.enclosures[ei], it.face, [it.x + it.w / 2.0, it.y + it.h / 2.0, it.z + it.d]), self.pos[ei]);
        let q = end.filter(|e| e.item == Some(id)).and_then(|e| e.point).unwrap_or_else(front);
        Some(self.shown(ei, q))
    }

    /// The point `q` of the enclosure `ei` where the space has it: of a cabinet in a room where that stands in the room.
    fn shown(&self, ei: usize, q: V3) -> V3 {
        if self.cabinets.contains(&ei) { room_point(self.prj, &self.pos, ei, self.space, q) } else { q }
    }

    /// Where the connection point `p` of the harness is, with the item it is at; `None` where the harness cannot reach it.
    pub(super) fn pin(&self, p: PinRef) -> Option<(V3, u64)> {
        let id = self.pins.iter().find(|(q, _)| *q == p)?.1?;
        let (ei, it) = item(&self.prj.layout, id).filter(|(ei, _)| reaches(&self.prj.layout, self.space, *ei))?;
        Some((self.shown(ei, device_end(self.prj, &self.pos, &it.tag, &[p]).point?), id))
    }

    /// The harness `h` with its nodes and curves in layout coordinates, the mounted nodes where their items stand.
    pub(super) fn laid(&self, h: &Harness) -> Harness {
        let mut out = h.clone();
        for n in &mut out.nodes {
            n.pos = add(self.stands(n).unwrap_or(n.pos), self.pos[self.space]);
        }
        out.segments.iter_mut().flat_map(|s| &mut s.points).for_each(|q| *q = add(*q, self.pos[self.space]));
        out
    }

    /// The item of the connector `tag` the harness can reach.
    fn item_of(&self, tag: &str) -> Option<u64> {
        let own = |p: &PinRef| self.prj.pages[p.page].symbols[p.sym].tag == tag;
        let id = self.pins.iter().filter(|(p, _)| own(p)).find_map(|(_, at)| *at).or_else(|| panel::locate(self.prj, tag).map(|(_, it)| it.id))?;
        item(&self.prj.layout, id).filter(|(ei, _)| reaches(&self.prj.layout, self.space, *ei)).map(|_| id)
    }

    /// The point `q` (layout coordinates) in those of the space. In a room that is also where a cabinet stands in it.
    fn local(&self, q: V3) -> V3 {
        let inside = |i: &&usize| q[0] >= self.pos[**i][0] - 0.5 && q[0] <= self.pos[**i][0] + self.prj.layout.enclosures[**i].width + 0.5;
        let q = self.cabinets.iter().find(inside).map_or(q, |&i| room_point(self.prj, &self.pos, i, self.space, q));
        clean(sub(q, self.pos[self.space]))
    }

    /// Where the item of the node stands now, in coordinates of the space.
    fn stands(&self, n: &Node) -> Option<V3> {
        self.of(n.item).map(|q| clean(sub(q, self.pos[self.space])))
    }

    /// Mounts the node on the first of its devices there is, on none otherwise.
    fn mount(&self, n: &mut Node) {
        n.item = n.connectors.iter().find_map(|c| self.item_of(c)).unwrap_or(0);
        n.mounted = self.stands(n).unwrap_or_default();
    }
}

/// The harness with its nodes and curves in layout coordinates, the mounted nodes where their items stand. One whose space
/// is gone keeps its coordinates.
pub fn in_layout<'a>(prj: &Project, an: &dyn Wired, h: &'a Harness) -> Cow<'a, Harness> {
    let Some(space) = space_of(&prj.layout, h) else { return Cow::Borrowed(h) };
    Cow::Owned(Places::new(prj, an.connections(), &h.tag, space).laid(h))
}

/// Lays the harness out in the enclosure (index): its topology, the derived one where none is stored, moves with the
/// enclosure from now on, and its connector nodes are mounted on their devices. `None`: there is no such harness or
/// enclosure.
pub fn place(prj: &mut Project, an: &dyn Wired, tag: &str, enclosure: usize) -> Option<()> {
    let at = prj.harnesses.iter().position(|h| h.tag == tag)?;
    prj.layout.enclosures.get(enclosure)?;
    if prj.harnesses[at].nodes.is_empty() {
        topology::store(prj, an, tag)?;
    }
    release(prj, an, tag);
    let id = panel::ensure_id(prj, enclosure);
    let mut h = prj.harnesses[at].clone();
    let places = Places::new(prj, an.connections(), tag, enclosure);
    for n in &mut h.nodes {
        // The place it had stays stored: released, it goes back there unless the device moved.
        n.pos = places.local(n.pos);
        places.mount(n);
    }
    h.segments.iter_mut().flat_map(|s| &mut s.points).for_each(|q| *q = places.local(*q));
    h.space = id;
    prj.harnesses[at] = h;
    Some(())
}

/// Takes the harness out of its space: its topology stays where it is and is in layout coordinates again. False when it is
/// in none.
pub fn release(prj: &mut Project, an: &dyn Wired, tag: &str) -> bool {
    let Some(at) = prj.harnesses.iter().position(|h| h.tag == tag && h.space != 0) else { return false };
    let mut h = prj.harnesses[at].clone();
    if let Some(space) = space_of(&prj.layout, &h) {
        let places = Places::new(prj, an.connections(), tag, space);
        for n in &mut h.nodes {
            let moved = places.stands(n).filter(|q| dist(*q, n.mounted) > 0.05);
            n.pos = clean(add(moved.unwrap_or(n.pos), places.pos[space]));
        }
        h.segments.iter_mut().flat_map(|s| &mut s.points).for_each(|q| *q = clean(add(*q, places.pos[space])));
    }
    h.nodes.iter_mut().for_each(|n| (n.item, n.mounted) = Default::default());
    h.space = 0;
    prj.harnesses[at] = h;
    true
}

/// Mounts the nodes `ids` of a harness in a space on their devices, after their connectors changed, or (`on_device` false)
/// takes them off to be moved by hand. A node taken off stays where it stood.
pub fn mount(prj: &mut Project, an: &dyn Wired, tag: &str, ids: &[u64], on_device: bool) {
    let Some(at) = prj.harnesses.iter().position(|h| h.tag == tag) else { return };
    let Some(space) = space_of(&prj.layout, &prj.harnesses[at]) else { return };
    let mut h = prj.harnesses[at].clone();
    let places = Places::new(prj, an.connections(), tag, space);
    for n in h.nodes.iter_mut().filter(|n| ids.contains(&n.id)) {
        n.pos = places.stands(n).unwrap_or(n.pos);
        (n.item, n.mounted) = Default::default();
        if on_device {
            places.mount(n);
        }
        if n.item != 0 {
            n.pos = n.mounted;
        }
    }
    prj.harnesses[at] = h;
}
