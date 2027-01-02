//! What lies beyond a wire: a connection drawn as a tree of wires feeds other loads over its trunk
//! than over a branch. [`Paths`] is that tree over the terminals, jumpers, mated plugs and
//! potential points that join the wires of a net; [`Paths::beyond`] collects, seen from where the
//! current comes in, a value of the connection points beyond each wire, in one pass. A wire of a
//! ring or beside a parallel one has no far side: what it feeds is not known.

use crate::model::{Project, SymbolInst};
use crate::netlist::{Net, PinRef};
use crate::symbols::Func;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The jumpers and mated plugs of a project, read once for many nets.
pub struct Joints {
    /// (strip, terminal) → number of its jumper group.
    joined: HashMap<(String, String), usize>,
    /// Plug → the plug it is coupled to.
    mates: HashMap<String, String>,
}

impl Joints {
    pub fn new(prj: &Project) -> Joints {
        let groups = crate::strips::jumper_groups(prj).into_iter().enumerate();
        Joints {
            joined: groups.flat_map(|(i, (strip, labels))| labels.into_iter().map(move |l| ((strip.clone(), l), i))).collect(),
            mates: crate::model::plugs::coupled(prj).into_iter().map(|(a, b)| (b, a)).collect(),
        }
    }
}

/// What joins connection points without a wire.
#[derive(PartialEq, Eq, Hash)]
enum Joint {
    Symbol(u64),
    Jumper(usize),
    Plug(String, String),
    Name(String),
}

/// The wires of a net and what joins them, as a graph.
pub struct Paths {
    /// The neighbours of each node with the edge to them.
    next: Vec<Vec<(usize, usize)>>,
    /// The wire (page, id) of each edge; `None`: a joint.
    edges: Vec<Option<(usize, u64)>>,
    pins: Vec<(PinRef, usize)>,
    /// Connection points of the net without a place on their page.
    lost: Vec<PinRef>,
}

impl Paths {
    /// `net`: of the netlist with bridged terminals, or of the open one.
    pub fn new(prj: &Project, joints: &Joints, net: &Net) -> Paths {
        let mut paths = Paths { next: Vec::new(), edges: Vec::new(), pins: Vec::new(), lost: Vec::new() };
        let mut points: HashMap<(usize, (i64, i64)), usize> = HashMap::new();
        let mut pages: BTreeMap<usize, (HashSet<u64>, Vec<PinRef>)> = BTreeMap::new();
        for &(page, id) in &net.wires {
            pages.entry(page).or_default().0.insert(id);
        }
        for p in &net.pins {
            pages.entry(p.page).or_default().1.push(*p);
        }
        for (page, (ids, pins)) in pages {
            let wires: Vec<_> = prj.pages[page].wires.iter().filter(|w| ids.contains(&w.id)).collect();
            let mut meets: Vec<crate::geom::P> = wires.iter().flat_map(|w| [w.a, w.b]).collect();
            meets.extend(prj.pages[page].junctions.iter().filter(|j| j.connects()).map(|j| j.pos));
            let (pins, lost): (Vec<_>, Vec<_>) = pins.into_iter().map(|p| (p, p.world(prj))).partition(|p| p.1.is_some());
            paths.lost.extend(lost.into_iter().map(|p| p.0));
            let pins: Vec<(PinRef, crate::geom::P)> = pins.into_iter().filter_map(|(p, q)| Some((p, q?))).collect();
            meets.extend(pins.iter().map(|p| p.1));
            let mut seen = HashSet::new();
            meets.retain(|q| seen.insert(q.key()));
            for w in wires {
                let mut on: Vec<_> = meets.iter().filter(|q| w.contact_inside(**q)).map(|q| (w.a.dist(*q), q.key())).collect();
                on.sort_by(|a, b| a.0.total_cmp(&b.0));
                let stops = std::iter::once(w.a.key()).chain(on.into_iter().map(|x| x.1)).chain([w.b.key()]);
                let nodes: Vec<usize> = stops.map(|q| paths.node(&mut points, (page, q))).collect();
                for two in nodes.windows(2).filter(|t| t[0] != t[1]) {
                    paths.join(two[0], two[1], Some((page, w.id)));
                }
            }
            // A conductor that runs through a device goes on behind it.
            for (a, b) in crate::netlist::junctions::passages(prj, &prj.pages[page]) {
                if let (Some(&a), Some(&b)) = (points.get(&(page, a.key())), points.get(&(page, b.key()))) {
                    paths.join(a, b, None);
                }
            }
            for (p, q) in pins {
                let node = paths.node(&mut points, (page, q.key()));
                paths.pins.push((p, node));
            }
        }
        let mut hubs: HashMap<Joint, usize> = HashMap::new();
        for (p, node) in paths.pins.clone() {
            for joint in joints_of(prj, joints, &prj.pages[p.page].symbols[p.sym]) {
                let hub = *hubs.entry(joint).or_insert_with(|| {
                    paths.next.push(Vec::new());
                    paths.next.len() - 1
                });
                // The conductor that runs through a splice uncut has no connection point of the net on it.
                let s = &prj.pages[p.page].symbols[p.sym];
                let uncut = prj.symbol(&s.sym).filter(|d| d.func == Func::Splice).map_or_else(Vec::new, |d| s.passages(&d).into_iter().map(|(a, _)| d.pin_world(a, s.pos, s.rot, s.mirror)).collect());
                for node in uncut.iter().filter_map(|q| points.get(&(p.page, q.key())).copied()).chain([node]) {
                    if !paths.next[hub].iter().any(|n| n.0 == node) {
                        paths.join(hub, node, None);
                    }
                }
            }
        }
        paths
    }

    fn node<K: std::hash::Hash + Eq>(&mut self, points: &mut HashMap<K, usize>, key: K) -> usize {
        *points.entry(key).or_insert_with(|| {
            self.next.push(Vec::new());
            self.next.len() - 1
        })
    }

    fn join(&mut self, a: usize, b: usize, wire: Option<(usize, u64)>) {
        let edge = self.edges.len();
        self.edges.push(wire);
        self.next[a].push((b, edge));
        self.next[b].push((a, edge));
    }

    /// The values `at` of the connection points beyond each wire, seen from `source`, put together
    /// by `add`. `None`: not known, the wire is part of a ring, or something of the net with a value
    /// is joined to it in a way the drawing does not show.
    pub fn beyond<T: Clone + Default + PartialEq>(&self, source: PinRef, at: impl Fn(PinRef) -> T, add: impl Fn(&mut T, &T)) -> HashMap<(usize, u64), Option<T>> {
        let mut out: HashMap<(usize, u64), Option<T>> = self.edges.iter().flatten().map(|w| (*w, None)).collect();
        if self.lost.iter().any(|p| at(*p) != T::default()) {
            return out;
        }
        let Some(root) = self.pins.iter().find(|p| p.0 == source).map(|p| p.1) else { return out };
        let mut values: Vec<T> = vec![T::default(); self.next.len()];
        for (p, node) in self.pins.iter().filter(|p| p.0 != source) {
            add(&mut values[*node], &at(*p));
        }
        // Depth first without recursion: the order of the nodes, the edge each is reached by, and
        // the lowest order reached from it past that edge (a bridge leads nowhere back).
        let mut order = vec![usize::MAX; self.next.len()];
        let mut low = order.clone();
        let mut stack = vec![(root, usize::MAX, 0)];
        (order[root], low[root]) = (0, 0);
        let mut count = 1;
        let mut reached: HashMap<(usize, u64), Option<T>> = HashMap::new();
        while let Some(&mut (node, by, ref mut k)) = stack.last_mut() {
            if let Some(&(to, edge)) = self.next[node].get(*k) {
                *k += 1;
                if edge == by {
                    continue;
                }
                if order[to] == usize::MAX {
                    (order[to], low[to]) = (count, count);
                    count += 1;
                    stack.push((to, edge, 0));
                } else {
                    low[node] = low[node].min(order[to]);
                    if let Some(wire) = self.edges[edge] {
                        reached.insert(wire, None);
                    }
                }
                continue;
            }
            stack.pop();
            let Some(&(parent, _, _)) = stack.last() else { break };
            low[parent] = low[parent].min(low[node]);
            let value = std::mem::take(&mut values[node]);
            if let Some(wire) = self.edges[by] {
                let bridge = low[node] > order[parent];
                match reached.entry(wire) {
                    std::collections::hash_map::Entry::Vacant(e) => {
                        e.insert(bridge.then(|| value.clone()));
                    }
                    std::collections::hash_map::Entry::Occupied(mut e) => match (e.get_mut(), bridge) {
                        (Some(x), true) => add(x, &value),
                        (x, _) => *x = None,
                    },
                }
            }
            add(&mut values[parent], &value);
        }
        // Something with a value was not reached: it may hang anywhere.
        if order.iter().zip(&values).any(|(o, v)| *o == usize::MAX && *v != T::default()) {
            return out;
        }
        out.extend(reached);
        out
    }
}

fn joints_of(prj: &Project, joints: &Joints, s: &SymbolInst) -> Vec<Joint> {
    let Some(def) = prj.symbol(&s.sym) else { return Vec::new() };
    let mut out = Vec::new();
    if def.func.is_feedthrough() || !def.bridges.is_empty() {
        out.push(Joint::Symbol(s.id));
    }
    match def.func {
        Func::Terminal => {
            let base = prj.pages.iter().filter(|_| s.block != 0 && s.block != s.id).find_map(|p| p.symbols.iter().find(|b| b.id == s.block && b.tag == s.tag)).map(|b| b.label.as_str());
            out.extend(joints.joined.get(&(s.tag.clone(), crate::model::terminal_blocks::key(s, base))).map(|&i| Joint::Jumper(i)));
        }
        Func::Plug(_) if !s.tag.is_empty() => {
            out.push(Joint::Plug(joints.mates.get(&s.tag).unwrap_or(&s.tag).clone(), s.label.clone()));
        }
        Func::Potential => out.push(Joint::Name(format!("pot:{}", s.label))),
        Func::Interruption => out.push(Joint::Name(format!("int:{}", s.interruption_key()))),
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests;
