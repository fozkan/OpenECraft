//! Connection symbols: directed T-junctions and corners.
//!
//! Directed T-junctions (target tracing): a plain net says which connection points
//! share a potential, a T-junction placed where three wires meet says which devices
//! the two physical wires run between. Its three ports are the stem (the direction of
//! the junction) and the two arms of the bar across it; the variant names the source
//! port and the order of its two targets, as the connection symbols of EPLAN do. The
//! wires of a connection are then source – first target and source – second target,
//! the device of a port being the first connection point along its wire, or what the
//! next T-junction on that wire hands on (its targets when the wire reaches its
//! source, its source otherwise). Connections without a T-junction keep the chaining
//! of [`super::connections`].
//!
//! A corner joins two wires at a right angle and changes no routing; like the free
//! arms of a T-junction, its arms are targets of the automatic connections
//! ([`crate::routing::autoconnect`]), so a corner placed first is wired in.
//!
//! Crossings and bridges have four arms and connect the wires passing through their
//! point (a crossing of wires without one stays unconnected, see
//! [`super::PageScan`]). A crossing is two T-junctions joined: the straight line
//! through it is the first target of both its ends, the arms across it their second
//! targets (which end gets which is the variant). A bridge is a star from the side
//! the connection comes from to the three others, the opposite side first. Every
//! symbol is a list of links between its arms ([`Junction::links`]); the device of
//! an arm is the first connection point along its wire, or what the next symbol hands
//! on: the devices of the arms linked with the one the wire comes in at.

use crate::geom::P;
use crate::issue::{Issue, Severity};
use crate::model::{Junction, JunctionKind, Page, Project, TeeDir, Wire};
use crate::netlist::{chained_pins, Connection, Net, Netlist, PinRef, Uf};
use crate::symbols::Func;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{HashMap, HashSet};

/// Source and its first and second target of a T-junction (directions).
pub fn routing(j: &Junction) -> [TeeDir; 3] {
    let links = j.links();
    [links[0].0, links[0].1, links[1].1]
}

pub const VARIANTS: [u8; 4] = [1, 2, 3, 4];

/// The routings to choose from for a symbol like `j`: the four variants of a
/// T-junction in its direction, the orientations of a corner, crossing or bridge.
pub fn choices(j: &Junction) -> Vec<Junction> {
    let keep = |c: Junction| Junction { id: j.id, pos: j.pos, dot: j.dot, ..c };
    match j.kind {
        JunctionKind::Tee => VARIANTS.into_iter().map(|variant| Junction { variant, ..j.clone() }).collect(),
        JunctionKind::Corner => {
            [(TeeDir::Down, TeeDir::Right), (TeeDir::Down, TeeDir::Left), (TeeDir::Up, TeeDir::Right), (TeeDir::Up, TeeDir::Left)].into_iter().map(|(v, h)| keep(Junction::corner(j.pos, v, h))).collect()
        }
        JunctionKind::Crossing => [(TeeDir::Up, 1), (TeeDir::Up, 2), (TeeDir::Left, 1), (TeeDir::Left, 2)].into_iter().map(|(dir, variant)| Junction { dir, variant, ..j.clone() }).collect(),
        JunctionKind::Bridge => TeeDir::ALL.into_iter().map(|dir| Junction { dir, ..j.clone() }).collect(),
        JunctionKind::Break => vec![j.clone()],
    }
}

/// The routing after the one of `j` in [`choices`], round.
pub fn next_choice(j: &Junction) -> Junction {
    let all = choices(j);
    let i = all.iter().position(|c| c.links() == j.links()).map_or(0, |i| (i + 1) % all.len());
    all[i].clone()
}

/// Name of a kind of connection symbol.
pub fn kind_name(kind: JunctionKind) -> &'static str {
    match kind {
        JunctionKind::Tee => tr("T-junction"),
        JunctionKind::Corner => tr("Corner"),
        JunctionKind::Crossing => tr("Crossing"),
        JunctionKind::Bridge => tr("Bridge"),
        JunctionKind::Break => tr("Break point"),
    }
}

/// Side of a junction a direction points to, for texts.
pub fn side(d: TeeDir) -> &'static str {
    match d {
        TeeDir::Left => tr("on the left"),
        TeeDir::Right => tr("on the right"),
        TeeDir::Up => tr("above"),
        TeeDir::Down => tr("below"),
    }
}

/// Where the connection comes from and where it goes first and second; the arms of a
/// corner; the line and the cross wires of a crossing; the source and the targets of
/// a bridge.
pub fn describe(j: &Junction) -> String {
    let links = j.links();
    match j.kind {
        JunctionKind::Corner => tr_fmt!("Arms {} and {}", side(links[0].0), side(links[0].1)),
        JunctionKind::Tee => tr_fmt!("Source {}, first target {}, second target {}", side(links[0].0), side(links[0].1), side(links[1].1)),
        JunctionKind::Crossing => tr_fmt!(
            "Straight through from {} to {}, across from {} to {} and from {} to {}",
            side(links[0].0),
            side(links[0].1),
            side(links[1].0),
            side(links[1].1),
            side(links[2].0),
            side(links[2].1)
        ),
        JunctionKind::Bridge => tr_fmt!("Source {}, targets {}, {} and {}", side(links[0].0), side(links[0].1), side(links[1].1), side(links[2].1)),
        JunctionKind::Break => tr("Automatic connections do not run across it").to_string(),
    }
}

/// Axis direction from `from` to `to`; None for a diagonal or no distance.
fn dir_of(from: P, to: P) -> Option<TeeDir> {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    if from.same(to) {
        None
    } else if dy.abs() < 0.005 {
        Some(if dx > 0.0 { TeeDir::Right } else { TeeDir::Left })
    } else if dx.abs() < 0.005 {
        Some(if dy > 0.0 { TeeDir::Down } else { TeeDir::Up })
    } else {
        None
    }
}

/// Whether wire `w` ends at `q` or runs through it.
pub fn touches(w: &Wire, q: P) -> bool {
    w.a.same(q) || w.b.same(q) || w.contact_inside(q)
}

/// Directions in which wires of the page leave `q` (a wire passing through counts
/// in both); None when a diagonal wire touches the point.
pub fn arms(page: &Page, q: P) -> Option<Vec<TeeDir>> {
    arms_of(page.wires.iter().filter(|w| touches(w, q)), q)
}

/// [`arms`] at each of the places `at`, with one look at the wires of the page.
pub fn arms_at(page: &Page, at: &[P]) -> Vec<Option<Vec<TeeDir>>> {
    /// Larger than the distance at which a wire still touches a place.
    const NEAR: f32 = 0.05;
    if at.is_empty() {
        return Vec::new();
    }
    let mut order: Vec<usize> = (0..at.len()).collect();
    order.sort_unstable_by(|a, b| at[*a].x.total_cmp(&at[*b].x));
    let mut wires: Vec<Vec<&Wire>> = vec![Vec::new(); at.len()];
    for w in &page.wires {
        let (left, right) = (w.a.x.min(w.b.x) - NEAR, w.a.x.max(w.b.x) + NEAR);
        let (top, bottom) = (w.a.y.min(w.b.y) - NEAR, w.a.y.max(w.b.y) + NEAR);
        let from = order.partition_point(|i| at[*i].x < left);
        for &i in order[from..].iter().take_while(|i| at[**i].x <= right) {
            if at[i].y >= top && at[i].y <= bottom && touches(w, at[i]) {
                wires[i].push(w);
            }
        }
    }
    wires.into_iter().zip(at).map(|(wires, q)| arms_of(wires.into_iter(), *q)).collect()
}

/// The directions in which `wires`, which all touch `q`, leave it ([`arms`]).
fn arms_of<'a>(wires: impl Iterator<Item = &'a Wire>, q: P) -> Option<Vec<TeeDir>> {
    let mut v = Vec::new();
    for w in wires {
        if w.a.same(q) {
            v.push(dir_of(q, w.leaving_towards(q, w.b))?);
        } else if w.b.same(q) {
            v.push(dir_of(q, w.leaving_towards(q, w.a))?);
        } else {
            v.push(dir_of(q, w.leaving_towards(q, w.a))?);
            v.push(dir_of(q, w.leaving_towards(q, w.b))?);
        }
    }
    v.sort();
    v.dedup();
    Some(v)
}

/// The stem of a T formed by three arms: the one with no arm opposite.
pub fn stem_of(arms: &[TeeDir]) -> Option<TeeDir> {
    if arms.len() != 3 {
        return None;
    }
    arms.iter().copied().find(|d| !arms.contains(&d.opposite()))
}

/// The (vertical, horizontal) arms of a corner formed by two arms at a right angle.
pub fn corner_of(arms: &[TeeDir]) -> Option<(TeeDir, TeeDir)> {
    if arms.len() != 2 {
        return None;
    }
    let vertical = arms.iter().copied().find(|d| matches!(d, TeeDir::Up | TeeDir::Down))?;
    let horizontal = arms.iter().copied().find(|d| matches!(d, TeeDir::Left | TeeDir::Right))?;
    Some((vertical, horizontal))
}

/// Free arms of the junctions of a page (position, direction): arms no wire leaves in
/// yet, for the automatic connections.
pub fn free_arms(page: &Page) -> Vec<(u64, P, TeeDir)> {
    let mut v = Vec::new();
    let at: Vec<P> = page.junctions.iter().map(|j| j.pos).collect();
    for (j, have) in page.junctions.iter().zip(arms_at(page, &at)) {
        let have = have.unwrap_or_default();
        v.extend(j.arms().into_iter().filter(|d| !have.contains(d)).map(|d| (j.id, j.pos, d)));
    }
    v
}

/// A connection point of a symbol lies at `q`.
fn pin_at(prj: &Project, page: &Page, q: P) -> bool {
    page.symbols.iter().any(|s| prj.symbol(&s.sym).is_some_and(|def| (0..def.pins.len()).any(|i| def.pin_world(i, s.pos, s.rot, s.mirror).same(q))))
}

/// The wires at the junction form it: a T-junction's stem and two arms across it, a
/// corner's two arms, the four arms of a crossing or a bridge, nothing else and no
/// connection point there. A break point fits where no wire runs and no two wires meet.
pub fn fits(prj: &Project, page: &Page, j: &Junction) -> bool {
    if j.is_break() {
        let ends = page.wires.iter().flat_map(|w| [w.a, w.b]).filter(|q| q.same(j.pos)).count();
        return ends < 2 && !page.wires.iter().any(|w| w.contact_inside(j.pos));
    }
    let Some(arms) = arms(page, j.pos) else { return false };
    let mut want = j.arms();
    want.sort();
    arms == want && !pin_at(prj, page, j.pos)
}

/// Where conductors run through the devices of `page` ([`crate::model::SymbolInst::passages`]): the place on either side.
pub(crate) fn passages(prj: &Project, page: &Page) -> Vec<(P, P)> {
    passed_devices(prj, page).into_iter().map(|(_, a, b)| (a, b)).collect()
}

/// [`passages`] with the tag of each device.
pub(crate) fn passed_devices<'a>(prj: &Project, page: &'a Page) -> Vec<(&'a str, P, P)> {
    let through = page.symbols.iter().filter(|s| s.may_let_through());
    let of = |s: &'a crate::model::SymbolInst| {
        let d = prj.symbol(&s.sym)?;
        let at = |pin| d.pin_world(pin, s.pos, s.rot, s.mirror);
        Some(s.passages(&d).into_iter().map(|(a, b)| (s.tag.as_str(), at(a), at(b))).collect::<Vec<_>>())
    };
    through.filter_map(of).flatten().collect()
}

/// The connection symbols of the project that route a connection (T-junctions,
/// crossings, bridges) and fit their wires, by page.
pub struct Tees<'a> {
    pages: Vec<Vec<&'a Junction>>,
}

impl<'a> Tees<'a> {
    pub fn new(prj: &'a Project) -> Tees<'a> {
        Self::of_pages(prj, &(0..prj.pages.len()).collect())
    }

    /// [`Tees::new`] with the junctions of the pages `pages` only: enough for the nets whose wires run over none else.
    pub fn of_pages(prj: &'a Project, pages: &std::collections::BTreeSet<usize>) -> Tees<'a> {
        Tees { pages: prj.pages.iter().enumerate().map(|(pi, pg)| if pages.contains(&pi) { pg.junctions.iter().filter(|j| !j.is_corner() && !j.is_break() && fits(prj, pg, j)).collect() } else { Vec::new() }).collect() }
    }

    pub fn is_empty(&self) -> bool {
        self.pages.iter().all(Vec::is_empty)
    }

    /// The fitting junctions on the wires of `net` (page, junction).
    pub fn on_net(&self, prj: &Project, net: &Net) -> Vec<(usize, &'a Junction)> {
        let mut out: Vec<(usize, &Junction)> = Vec::new();
        for &(pi, wid) in &net.wires {
            if self.pages[pi].is_empty() {
                continue;
            }
            let Some(w) = prj.pages[pi].wires.iter().find(|w| w.id == wid) else { continue };
            for &j in &self.pages[pi] {
                if touches(w, j.pos) && !out.iter().any(|(p, o)| *p == pi && o.id == j.id) {
                    out.push((pi, j));
                }
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.pos.x.total_cmp(&b.1.pos.x)).then(a.1.pos.y.total_cmp(&b.1.pos.y)));
        out
    }
}

/// The physical wires of a connection with connection symbols.
#[derive(Default, Debug)]
pub struct Traced {
    /// Source first, then the target.
    pub pairs: Vec<[PinRef; 2]>,
    /// The connection is wired in a loop: its symbols give it more wires than its
    /// devices need (e.g. the sources of two T-junctions facing each other).
    pub loop_: bool,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    Point(usize, (i64, i64)),
    Port(usize, TeeDir),
    Named(String),
}

/// Traces the connection points of `net` through its connection symbols `tees` (from
/// [`Tees::on_net`]): the pins reached from each arm are paired after the links of
/// the symbols.
pub fn trace(prj: &Project, net: &Net, tees: &[(usize, &Junction)]) -> Traced {
    let mut uf = Uf { parent: Vec::new() };
    let mut nodes: HashMap<Key, usize> = HashMap::new();
    let mut node = |uf: &mut Uf, k: Key| *nodes.entry(k).or_insert_with(|| uf.add());
    let tee_at = |pi: usize, q: P| tees.iter().position(|(p, j)| *p == pi && j.pos.same(q));
    // Connection points of the net: page, position, wire directions, side contact.
    let points: Vec<(usize, P, u8, bool)> = net.pins.iter().chain(&net.view_pins).filter_map(|pin| {
        let s = &prj.pages[pin.page].symbols[pin.sym];
        let def = prj.symbol(&s.sym)?;
        Some((pin.page, def.pin_world(pin.pin, s.pos, s.rot, s.mirror), def.pin_connection_directions(pin.pin, s.rot, s.mirror), def.pins[pin.pin].internal || !def.func.has_tag()))
    }).collect();
    // Wires, cut at the symbols, at the ends of other wires lying on them and at the
    // connection points the netlist joins between their ends.
    for &(pi, wid) in &net.wires {
        let page = &prj.pages[pi];
        let Some(w) = page.wires.iter().find(|w| w.id == wid) else { continue };
        let mut cuts: Vec<P> = vec![w.a, w.b];
        cuts.extend(tees.iter().filter(|(p, j)| *p == pi && w.contact_inside(j.pos)).map(|(_, j)| j.pos));
        cuts.extend(page.wires.iter().flat_map(|o| [o.a, o.b]).filter(|&e| w.contact_inside(e)));
        cuts.extend(points.iter().filter(|&&(p, q, mask, side)| p == pi && super::contacts::joins_inside(page, w, q, mask, side) && super::contacts::enabled(prj, page)).map(|&(_, q, _, _)| q));
        let along = |q: P| (q.x - w.a.x) * (w.b.x - w.a.x) + (q.y - w.a.y) * (w.b.y - w.a.y);
        cuts.sort_by(|x, y| along(*x).total_cmp(&along(*y)));
        cuts.dedup_by(|x, y| x.same(*y));
        for seg in cuts.windows(2) {
            let (s, e) = (seg[0], seg[1]);
            let key = |q: P, other: P| match tee_at(pi, q) {
                Some(k) => match dir_of(q, w.leaving_towards(q, other)).filter(|d| tees[k].1.arms().contains(d)) {
                    Some(d) => Key::Port(k, d),
                    None => Key::Point(pi, q.key()),
                },
                None => Key::Point(pi, q.key()),
            };
            let (ns, ne) = (node(&mut uf, key(s, e)), node(&mut uf, key(e, s)));
            uf.union(ns, ne);
        }
    }
    // Connection points: bridges inside symbols and the names of potential and
    // interruption points join them as the netlist does.
    let shown = super::shown_keys(prj, net.view_pins.iter());
    for pin in net.pins.iter().chain(&net.view_pins) {
        let s = &prj.pages[pin.page].symbols[pin.sym];
        let Some(def) = prj.symbol(&s.sym) else { continue };
        let q = def.pin_world(pin.pin, s.pos, s.rot, s.mirror);
        let n = node(&mut uf, Key::Point(pin.page, q.key()));
        let named = match def.func {
            Func::Potential if !s.label.is_empty() => Some(format!("pot:{}", s.label)),
            Func::Interruption if !s.label.is_empty() => Some(format!("int:{}", s.interruption_key())),
            _ => super::shown_name(&shown, s, pin.pin),
        };
        if let Some(name) = named {
            let m = node(&mut uf, Key::Named(name));
            uf.union(n, m);
        }
        if !def.func.is_feedthrough() {
            for &(_, y) in def.bridges.iter().filter(|(x, _)| *x == pin.pin) {
                let other = def.pin_world(y, s.pos, s.rot, s.mirror);
                let m = node(&mut uf, Key::Point(pin.page, other.key()));
                uf.union(n, m);
            }
        }
    }
    // A conductor that runs through a device goes on behind it.
    for &pi in &net.wires.iter().map(|w| w.0).collect::<std::collections::BTreeSet<_>>() {
        for (a, b) in passages(prj, &prj.pages[pi]) {
            let (na, nb) = (node(&mut uf, Key::Point(pi, a.key())), node(&mut uf, Key::Point(pi, b.key())));
            uf.union(na, nb);
        }
    }
    // Components: their device pins in schematic order and the arms leading into them.
    let mut comp_of: HashMap<usize, usize> = HashMap::new();
    let mut comp = |uf: &mut Uf, n: usize| {
        let r = uf.find(n);
        let next = comp_of.len();
        *comp_of.entry(r).or_insert(next)
    };
    let mut pins_of: HashMap<usize, Vec<PinRef>> = HashMap::new();
    let mut placed: Vec<(PinRef, usize)> = Vec::new();
    for pin in chained_pins(prj, net) {
        let s = &prj.pages[pin.page].symbols[pin.sym];
        let Some(def) = prj.symbol(&s.sym) else { continue };
        let q = def.pin_world(pin.pin, s.pos, s.rot, s.mirror);
        if let Some(&n) = nodes.get(&Key::Point(pin.page, q.key())) {
            let c = comp(&mut uf, n);
            pins_of.entry(c).or_default().push(pin);
            placed.push((pin, n));
        }
    }
    let mut port_comp: HashMap<(usize, TeeDir), usize> = HashMap::new();
    let mut ports_of: HashMap<usize, Vec<(usize, TeeDir)>> = HashMap::new();
    for (k, (_, j)) in tees.iter().enumerate() {
        for arm in j.arms() {
            if let Some(&n) = nodes.get(&Key::Port(k, arm)) {
                let c = comp(&mut uf, n);
                port_comp.insert((k, arm), c);
                ports_of.entry(c).or_default().push((k, arm));
            }
        }
    }
    let ctx = Ctx::new(tees, port_comp, ports_of, pins_of);
    let mut out = Traced::default();
    let mut seen: HashSet<(PinRef, PinRef)> = HashSet::new();
    let mut push = |found: &mut Vec<([PinRef; 2], bool)>, a: PinRef, b: PinRef, handed: bool| {
        if a != b && seen.insert(if (a.page, a.sym, a.pin) <= (b.page, b.sym, b.pin) { (a, b) } else { (b, a) }) {
            found.push(([a, b], handed));
        }
    };
    let mut found = Vec::new();
    for k in 0..tees.len() {
        for &(from, to) in &ctx.links[k] {
            let sources = ctx.beyond(k, from);
            for &(b, to_handed) in &ctx.beyond(k, to) {
                for &(a, from_handed) in &sources {
                    push(&mut found, a, b, ctx.sourceless[k] || to_handed || from_handed);
                }
            }
        }
    }
    // Several devices on one wire piece are chained in schematic order.
    let mut comps: Vec<&Vec<PinRef>> = ctx.pins_of.values().collect();
    comps.sort_by_key(|pins| (pins[0].page, pins[0].sym, pins[0].pin));
    for pins in comps {
        for pair in pins.windows(2) {
            push(&mut found, pair[0], pair[1], false);
        }
    }
    // A pair over a symbol without a source, or between the targets of two symbols
    // with a common source, is only a wire when nothing else joins its devices: two
    // groups of devices need one wire between them.
    let mut joined = Uf { parent: Vec::new() };
    let mut group: HashMap<PinRef, usize> = HashMap::new();
    let mut join = |[a, b]: [PinRef; 2]| {
        let (a, b) = (*group.entry(a).or_insert_with(|| joined.add()), *group.entry(b).or_insert_with(|| joined.add()));
        let apart = joined.find(a) != joined.find(b);
        joined.union(a, b);
        apart
    };
    for &(pair, _) in found.iter().filter(|(_, handed)| !handed) {
        join(pair);
    }
    out.pairs = found.into_iter().filter(|&(pair, handed)| !handed || join(pair)).map(|(pair, _)| pair).collect();
    // In a ring of symbols each can wait for the other to hand on a device: the devices the symbols link that are
    // still apart (#2791) are chained in schematic order.
    for (k, (_, j)) in tees.iter().enumerate() {
        for (a, b) in j.links() {
            if let (Some(&a), Some(&b)) = (nodes.get(&Key::Port(k, a)), nodes.get(&Key::Port(k, b))) {
                uf.union(a, b);
            }
        }
    }
    let mut last: HashMap<usize, PinRef> = HashMap::new();
    for (pin, n) in placed {
        if let Some(before) = last.insert(uf.find(n), pin) {
            out.pairs.extend(Some([before, pin]).filter(|&pair| join(pair)));
        }
    }
    let devices: HashSet<PinRef> = out.pairs.iter().flatten().copied().collect();
    out.loop_ = out.pairs.len() + 1 > devices.len();
    out
}

struct Ctx<'a> {
    tees: &'a [(usize, &'a Junction)],
    port_comp: HashMap<(usize, TeeDir), usize>,
    ports_of: HashMap<usize, Vec<(usize, TeeDir)>>,
    pins_of: HashMap<usize, Vec<PinRef>>,
    // Found once for the net: [`Ctx::beyond`] asks for them at every symbol of every way.
    /// The arms that lead to a device ([`Ctx::find_device`]).
    reaching: HashSet<(usize, TeeDir)>,
    /// The links of each symbol ([`Ctx::find_links`]).
    links: Vec<Vec<(TeeDir, TeeDir)>>,
    /// Whether the arm several links of a symbol meet at leads to no device.
    sourceless: Vec<bool>,
    /// The wires a symbol leads a device to ([`Ctx::find_fed`]).
    fed: HashSet<usize>,
}

impl<'a> Ctx<'a> {
    fn new(tees: &'a [(usize, &'a Junction)], port_comp: HashMap<(usize, TeeDir), usize>, ports_of: HashMap<usize, Vec<(usize, TeeDir)>>, pins_of: HashMap<usize, Vec<PinRef>>) -> Self {
        let mut ctx = Ctx { tees, port_comp, ports_of, pins_of, reaching: HashSet::new(), links: Vec::new(), sourceless: Vec::new(), fed: HashSet::new() };
        let arms = |k: usize| tees[k].1.arms().into_iter().map(move |arm| (k, arm));
        ctx.reaching = (0..tees.len()).flat_map(arms).filter(|&(k, arm)| ctx.find_device(k, arm)).collect();
        ctx.links = (0..tees.len()).map(|k| ctx.find_links(k)).collect();
        ctx.sourceless = (0..tees.len()).map(|k| arms(k).any(|(k, arm)| ctx.is_source(k, arm) && !ctx.reaches_device(k, arm))).collect();
        ctx.fed = ctx.ports_of.keys().copied().filter(|&c| ctx.find_fed(c)).collect();
        ctx
    }

    fn reaches_device(&self, k: usize, arm: TeeDir) -> bool {
        self.reaching.contains(&(k, arm))
    }

    /// The links of symbol `k` between the arms that lead to a device. An arm without
    /// one hands its place over to the first arm linked with it, so that a T-junction
    /// whose source is a wire end still joins its two targets.
    fn find_links(&self, k: usize) -> Vec<(TeeDir, TeeDir)> {
        let j = self.tees[k].1;
        let mut links = j.links();
        for arm in j.arms().into_iter().filter(|&arm| !self.reaches_device(k, arm)) {
            let ends: Vec<TeeDir> = links.iter().filter_map(|&(a, b)| if a == arm { Some(b) } else if b == arm { Some(a) } else { None }).collect();
            links.retain(|&(a, b)| a != arm && b != arm);
            if let Some((&first, others)) = ends.split_first() {
                links.extend(others.iter().map(|&end| (first, end)));
            }
        }
        links
    }

    /// Whether several links of symbol `k` meet at arm `arm`.
    fn is_source(&self, k: usize, arm: TeeDir) -> bool {
        self.tees[k].1.links().iter().filter(|&&(a, b)| a == arm || b == arm).count() > 1
    }

    /// Whether a symbol leads a device to the wires `c` through a target arm: the
    /// source of every symbol whose source arm lies on them.
    fn find_fed(&self, c: usize) -> bool {
        self.ports_of.get(&c).into_iter().flatten().any(|&(k, arm)| {
            !self.is_source(k, arm) && self.links[k].iter().any(|&(a, b)| (a == arm && self.reaches_device(k, b)) || (b == arm && self.reaches_device(k, a)))
        })
    }

    /// Whether a device lies on the wires beyond arm `arm` of symbol `k`, over any
    /// arms of the other symbols.
    fn find_device(&self, k: usize, arm: TeeDir) -> bool {
        let mut stack: Vec<usize> = self.port_comp.get(&(k, arm)).copied().into_iter().collect();
        let mut visited = HashSet::new();
        while let Some(c) = stack.pop() {
            if !visited.insert(c) {
                continue;
            }
            if self.pins_of.get(&c).is_some_and(|pins| !pins.is_empty()) {
                return true;
            }
            for &(k2, _) in self.ports_of.get(&c).into_iter().flatten().filter(|(k2, _)| *k2 != k) {
                stack.extend(self.tees[k2].1.arms().into_iter().filter_map(|a| self.port_comp.get(&(k2, a)).copied()));
            }
        }
        false
    }

    /// The devices the wire of arm `arm` of symbol `k` leads to, each once, in the order met: the
    /// first connection point on it, or what the symbols it reaches hand on: the devices of the arms
    /// linked with the arm the wire comes in at. The flag tells that the first way there
    /// leads over a symbol without a source, or from one source arm into another one
    /// beside the source both have.
    fn beyond(&self, k: usize, arm: TeeDir) -> Vec<(PinRef, bool)> {
        let mut search = Beyond { path: vec![k], whole: HashSet::new(), left: self.within_reach(k, arm), found: Vec::new(), steps: 0 };
        self.follow(k, arm, false, &mut search);
        if search.steps >= MAX_STEPS {
            // No device is left out: these get a wire where nothing else joins them.
            let mut left: Vec<PinRef> = search.left.into_iter().collect();
            left.sort_by_key(|p| (p.page, p.sym, p.pin));
            search.found.extend(left.into_iter().map(|p| (p, true)));
        }
        search.found
    }

    /// All devices a way of [`Ctx::beyond`] can lead to, and those only a way over one symbol twice does.
    fn within_reach(&self, k: usize, arm: TeeDir) -> HashSet<PinRef> {
        let (mut out, mut seen, mut stack) = (HashSet::new(), HashSet::from([(k, arm)]), vec![(k, arm)]);
        while let Some(at) = stack.pop() {
            let Some(c) = self.port_comp.get(&at) else { continue };
            if let Some(pins) = self.pins_of.get(c).filter(|p| !p.is_empty()) {
                out.insert(pins[0]);
                continue;
            }
            for &(k2, arm2) in self.ports_of.get(c).into_iter().flatten().filter(|(k2, _)| *k2 != k && *k2 != at.0) {
                stack.extend(self.linked(k2, arm2).map(|on| (k2, on)).filter(|&next| seen.insert(next)));
            }
        }
        out
    }

    /// The arms linked with arm `arm` of symbol `k`.
    fn linked(&self, k: usize, arm: TeeDir) -> impl Iterator<Item = TeeDir> + '_ {
        self.links[k].iter().filter_map(move |&(a, b)| if a == arm { Some(b) } else if b == arm { Some(a) } else { None })
    }

    /// Follows the wire of arm `arm` of symbol `k`; the lowest place in `path` of a symbol that ended a way.
    fn follow(&self, k: usize, arm: TeeDir, over: bool, search: &mut Beyond) -> usize {
        let mut lowest = usize::MAX;
        let Some(&c) = self.port_comp.get(&(k, arm)) else { return lowest };
        if let Some(pins) = self.pins_of.get(&c).filter(|p| !p.is_empty()) {
            if search.left.remove(&pins[0]) {
                search.found.push((pins[0], over));
            }
            return lowest;
        }
        for &(k2, arm2) in self.ports_of.get(&c).into_iter().flatten() {
            if search.left.is_empty() || search.steps >= MAX_STEPS {
                break;
            }
            if k2 == k || search.whole.contains(&(k2, arm2)) {
                continue;
            }
            if let Some(place) = search.path.iter().position(|&x| x == k2) {
                // The first symbol ends every way of this search alike.
                if place > 0 {
                    lowest = lowest.min(place);
                }
                continue;
            }
            search.steps += 1;
            let place = search.path.len();
            search.path.push(k2);
            let handed = self.sourceless[k2] || (self.is_source(k, arm) && self.is_source(k2, arm2) && self.fed.contains(&c));
            let ended = self.linked(k2, arm2).map(|on| self.follow(k2, on, over || handed, search)).min().unwrap_or(usize::MAX);
            search.path.pop();
            if ended >= place {
                search.whole.insert((k2, arm2));
            } else {
                lowest = lowest.min(ended);
            }
        }
        lowest
    }
}

/// The symbols one search of [`Ctx::beyond`] enters at most: in junctions meshed over many parallel ways the rings
/// keep it from settling what lies behind a symbol, and the ways double with every ring.
const MAX_STEPS: usize = 10_000;

/// One search of [`Ctx::beyond`].
struct Beyond {
    /// The symbols on the present way.
    path: Vec<usize>,
    /// The symbols, by the arm they were entered at, behind which everything was found: no way there was ended by a
    /// symbol before them. Another way to them leads to nothing new. One cut short by a ring is not kept here.
    whole: HashSet<(usize, TeeDir)>,
    /// The devices within reach that are not found yet.
    left: HashSet<PinRef>,
    found: Vec<(PinRef, bool)>,
    steps: usize,
}

/// The connections of the net a junction lies on (indices into `conns`).
pub fn connections_of(prj: &Project, open: &Netlist, conns: &[Connection], page: usize, j: &Junction) -> Vec<usize> {
    let pg = &prj.pages[page];
    let Some(w) = pg.wires.iter().find(|w| touches(w, j.pos)) else { return Vec::new() };
    let Some(net) = open.net_of_wire(w.id) else { return Vec::new() };
    (0..conns.len()).filter(|&i| net.pins.contains(&conns[i].a) && net.pins.contains(&conns[i].b)).collect()
}

/// Junctions that do not fit their wires, two on one point, and sources facing
/// each other.
pub fn problems(prj: &Project, open: &Netlist) -> Vec<Issue> {
    let mut v = Vec::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        for (i, j) in pg.junctions.iter().enumerate() {
            let target = Some((pi, j.id));
            if !fits(prj, pg, j) {
                v.push(match j.kind {
                    JunctionKind::Tee => crate::issue!(Severity::Warning, target, "T-junction on page {} does not fit its wires: it needs one wire in its direction, two across and no connection point there", pg.name),
                    JunctionKind::Corner => crate::issue!(Severity::Warning, target, "Corner on page {} does not fit its wires: it needs one wire in each of its two directions and no connection point there", pg.name),
                    JunctionKind::Crossing => crate::issue!(Severity::Warning, target, "Crossing on page {} does not fit its wires: it needs a wire in all four directions and no connection point there", pg.name),
                    JunctionKind::Bridge => crate::issue!(Severity::Warning, target, "Bridge on page {} does not fit its wires: it needs a wire in all four directions and no connection point there", pg.name),
                    JunctionKind::Break => crate::issue!(Severity::Warning, target, "Break point on page {} lies on a wire: the connection is not interrupted", pg.name),
                });
            }
            if pg.junctions[..i].iter().any(|o| o.pos.same(j.pos)) {
                v.push(crate::issue!(Severity::Warning, target, "Two connection symbols on page {} lie on the same point", pg.name));
            }
        }
    }
    let tees = Tees::new(prj);
    if tees.is_empty() {
        return v;
    }
    for net in open.nets.iter().filter(|n| !n.fluid) {
        let on = tees.on_net(prj, net);
        if on.is_empty() {
            continue;
        }
        if trace(prj, net, &on).loop_ {
            for (pi, j) in on {
                v.push(crate::issue!(Severity::Warning, Some((pi, j.id)), "Connection symbol on page {} wires its connection in a loop: the symbols of the connection give it more wires than its devices need", prj.pages[pi].name));
            }
        }
    }
    v
}

/// Check of the continuous connections of splices (`function.continuous_points`): pairs that let no conductor through.
pub fn idle_passages(prj: &Project) -> Vec<Issue> {
    let mut v = Vec::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        for s in pg.symbols.iter().filter(|s| s.may_let_through()) {
            let Some(def) = prj.symbol(&s.sym) else { continue };
            let idle = s.idle_passages(&def);
            if !idle.is_empty() {
                v.push(crate::issue!(Severity::Warning, Some((pi, s.id)), "{}: no conductor runs through at the continuous connections {}, their wires end at the device", s.tag, idle.join(" ")).discriminated(""));
            }
        }
    }
    v
}

#[cfg(test)]
mod tests;
