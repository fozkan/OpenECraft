//! Connectivity analysis: builds electrical nets (potentials) from wires, connection
//! points, terminals, potential connection points and interruption points. Wires
//! between the ports of fluid power and process symbols form fluid nets (hoses,
//! pipes) that are kept apart from the electrical ones.

pub mod ends;
pub mod junctions;
pub mod paths;
pub use paths::LocalRoutes;
mod contacts;
pub mod queries;
pub use queries::NetQueries;
pub mod shorts;
pub mod landing;
pub use landing::landings;
pub mod order;
mod page_edit;
mod page_ends;
mod read_alike;
pub use read_alike::pages_read_alike;
mod supply;
pub(crate) use supply::name_given;
pub use supply::supply_connections;
pub(crate) use page_edit::{same_connections, same_cored};

use crate::geom::P;
use crate::device_boxes;
use crate::model::{MovedLine, Page, Project, SymbolInst};
pub use crate::model::connection::ConnectionKey;
use crate::model::connection::KeptPages;
use crate::symbols::{Func, SymbolDef};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::Hash;
use std::sync::{Arc, OnceLock};

/// The function property naming the connection points of a symbol left free on purpose
/// (designations separated by spaces): they are not reported as open.
pub const UNUSED_PINS: &str = "function.unused_pins";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PinRef {
    pub page: usize,
    /// Index into `page.symbols`.
    pub sym: usize,
    pub pin: usize,
}

impl PinRef {
    /// World position of the connection point in `prj`; `None` where `prj` has no such page,
    /// symbol or pin any more. Only a guard against a netlist older than `prj`: after a deletion
    /// the index can name another symbol, whose connection point is returned then.
    pub fn world(self, prj: &Project) -> Option<crate::geom::P> {
        let s = prj.pages.get(self.page)?.symbols.get(self.sym)?;
        let d = prj.symbol(&s.sym)?;
        let pin = d.pins.get(self.pin)?;
        Some(s.pos + pin.pos.transform(s.rot, s.mirror))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    pub name: String,
    /// True if the name comes from a potential or interruption point.
    pub named: bool,
    /// Every name drawn on the net, sorted; true: at a potential symbol, false: only at
    /// interruption points. [`Net::name`] keeps one of the latter; whether the names are a
    /// short circuit tells [`crate::potentials::short_between`].
    pub labels: Vec<(String, bool)>,
    pub pins: Vec<PinRef>,
    /// Connection points shown again on pin views: electrically the points they show,
    /// not connection points of the net of their own.
    pub view_pins: Vec<PinRef>,
    /// (page index, wire id)
    pub wires: Vec<(usize, u64)>,
    /// Connects ports of fluid symbols (hose / pipe).
    pub fluid: bool,
    /// Connects fluid ports with electrical connection points (an error).
    pub mixed: bool,
}

#[derive(Clone, Default, PartialEq)]
pub struct Netlist {
    pub nets: Vec<Net>,
    pub wire_net: HashMap<u64, usize>,
    /// (symbol id, pin index) -> net
    pub pin_net: HashMap<(u64, usize), usize>,
    /// All connection points on a net, including junction and internal bridge pins.
    /// These are attachment points, not additional device endpoints.
    pub connection_point_net: HashMap<(u64, usize), usize>,
    /// (symbol id, pin index) of pins that touch nothing else.
    pub unconnected: Vec<(usize, u64, usize)>,
    kept: Kept,
}

/// What drawing a page looks up in a netlist in every frame, made at the first use and dropped with the netlist. A
/// copy of the netlist starts without it, and it takes no part in `==`.
#[derive(Default)]
struct Kept {
    nets: OnceLock<NetPages>,
    pages: KeptPages,
}

/// Which nets are on which pages.
#[derive(Default)]
struct NetPages {
    /// The indices of the nets with wires on each page ([`Netlist::nets_on`]).
    on: HashMap<usize, Vec<usize>>,
    /// The wires of each net that follow each other on one page: the page and where they are in `Net::wires`.
    runs: Vec<Vec<(usize, std::ops::Range<usize>)>>,
}

impl Clone for Kept {
    fn clone(&self) -> Kept {
        Kept::default()
    }
}

impl PartialEq for Kept {
    fn eq(&self, _: &Kept) -> bool {
        true
    }
}

struct Uf {
    parent: Vec<usize>,
}

impl Uf {
    fn add(&mut self) -> usize {
        self.parent.push(self.parent.len());
        self.parent.len() - 1
    }
    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }
    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.parent[rb] = ra;
        }
    }
}

/// What one schematic page contributes to a netlist: its connection points joined by
/// wires and by the bridges inside symbols. It depends only on the page and the symbol
/// definitions, so the `page_scan` query keeps it while both stay the same.
/// A connection point on a pin view.
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct ShownPin {
    /// (device, designation)
    key: (String, String),
    sym: usize,
    id: u64,
    pin: usize,
    node: usize,
    /// A wire ends here.
    wired: bool,
}

/// (device, designation) of a connection point a pin view can show.
fn device_pin_key(def: &SymbolDef, s: &SymbolInst, pin: usize) -> Option<(String, String)> {
    if s.tag.is_empty() || !device_boxes::names_device_pins(def.func) {
        return None;
    }
    s.pins.get(pin).filter(|d| !d.is_empty()).map(|d| (s.tag.clone(), d.clone()))
}

/// What the pin views of a project join: a connection point on a view is the point it shows, on any page. All that a
/// netlist reads of the tags and designations of devices.
#[derive(Default, PartialEq)]
struct Views {
    /// The point shown and the point on the view, each by the place of its page among the scans and its node there.
    joins: Vec<((usize, usize), (usize, usize))>,
    /// (page index, symbol index, pin) of the points that touch nothing where they are drawn but have a wire at a view.
    wired: HashSet<(usize, usize, usize)>,
}

impl Views {
    /// Of the scans `pages` (page index, scan); `page_at` gives the page of an index.
    fn new(pages: &[(usize, Arc<PageScan>)], page_at: &dyn Fn(usize) -> Option<Arc<Page>>) -> Views {
        let mut out = Views::default();
        let asked: HashSet<&(String, String)> = pages.iter().flat_map(|(_, scan)| &scan.shown).map(|v| &v.key).collect();
        if asked.is_empty() {
            return out;
        }
        let mut shown: HashMap<&(String, String), (usize, usize)> = HashMap::new();
        for (at, (_, scan)) in pages.iter().enumerate() {
            for (key, n) in &scan.device_pins {
                if asked.contains(key) {
                    shown.entry(key).or_insert((at, *n));
                }
            }
        }
        let mut wired: HashSet<(&str, &str)> = HashSet::new();
        for (at, (_, scan)) in pages.iter().enumerate() {
            for v in &scan.shown {
                if let Some(&point) = shown.get(&v.key) {
                    out.joins.push((point, (at, v.node)));
                    if v.wired {
                        wired.insert((v.key.0.as_str(), v.key.1.as_str()));
                    }
                }
            }
        }
        if wired.is_empty() {
            return out;
        }
        for (pi, scan) in pages.iter().filter(|(_, scan)| scan.pins.iter().any(|p| p.5)) {
            let Some(page) = page_at(*pi) else { continue };
            for &(si, _, pin, ..) in scan.pins.iter().filter(|p| p.5) {
                let s = &page.symbols[si];
                if s.pins.get(pin).is_some_and(|d| wired.contains(&(s.tag.as_str(), d.as_str()))) {
                    out.wired.insert((*pi, si, pin));
                }
            }
        }
        out
    }
}

/// What the pin views of a net show.
fn shown_keys<'a>(prj: &Project, views: impl Iterator<Item = &'a PinRef>) -> HashSet<(String, String)> {
    views.filter_map(|v| {
        let s = &prj.pages[v.page].symbols[v.sym];
        s.pins.get(v.pin).map(|d| (s.tag.clone(), d.clone()))
    }).collect()
}

/// Name joining a connection point with the pin views showing it.
fn shown_name(shown: &HashSet<(String, String)>, s: &SymbolInst, pin: usize) -> Option<String> {
    s.pins.get(pin).filter(|d| shown.contains(&(s.tag.clone(), (*d).clone()))).map(|d| format!("pin:{}\0{}", s.tag, d))
}

/// The tag and designation of the bottom terminal of every block of the project, by its symbol ID
/// ([`SymbolInst::block`]): the key of a terminal on an upper level ([`Project::terminal_key`])
/// names it, and a page is scanned alone, without the page the bottom terminal may be on.
pub type BlockBases = std::collections::BTreeMap<u64, (String, String)>;

/// Whether `s` stands on an upper level of the block of another symbol: its key
/// ([`crate::model::terminal_blocks::key`]) reads the bottom terminal of the block.
fn on_block(s: &SymbolInst) -> bool {
    s.block != 0 && s.block != s.id && s.own_level().is_some()
}

/// The [`BlockBases`] of `prj`.
pub fn block_bases(prj: &Project) -> BlockBases {
    let symbols = || prj.pages.iter().flat_map(|pg| pg.symbols.iter());
    let blocks: std::collections::BTreeSet<u64> = symbols().filter(|s| on_block(s)).map(|s| s.block).collect();
    if blocks.is_empty() {
        return BlockBases::new();
    }
    let mut out = BlockBases::new();
    for b in symbols().chain(prj.unplaced_functions()).filter(|b| blocks.contains(&b.id)) {
        out.entry(b.id).or_insert_with(|| (b.tag.clone(), b.label.clone()));
    }
    out
}

/// How the sides of terminals and plug pins are joined.
#[derive(Clone, Copy, PartialEq)]
enum Sides {
    /// Each side is a net of its own.
    Apart,
    /// Every terminal is closed.
    Joined,
    /// As [`Sides::Joined`], but terminals drawn open ([`SymbolInst::opened`]) are open.
    AsDrawn,
}

impl Sides {
    fn joins(self, s: &SymbolInst) -> bool {
        self == Sides::Joined || self == Sides::AsDrawn && !s.opened
    }
}

#[derive(Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct PageScan {
    /// Groups of connected points on the page (local nodes `0..nodes`).
    nodes: usize,
    /// (symbol index, symbol id, pin, node, fluid port, touches nothing else)
    pins: Vec<(usize, u64, usize, usize, bool, bool)>,
    connection_points: Vec<(u64, usize, usize)>,
    /// (symbol index, symbol id, pin) where a conductor that runs through a device ([`passed`]) meets nothing, without those left
    /// free on purpose.
    passed_open: Vec<(usize, u64, usize)>,
    /// (wire id, node)
    wires: Vec<(u64, usize)>,
    /// (strip, terminal designation) -> node
    terminals: Vec<((String, String), usize)>,
    /// The connection points of the pieces of distributed terminals: (terminal, pin) -> node
    pieces: Vec<((u64, usize), usize)>,
    /// (plug, pin designation) -> node
    plug_pins: Vec<((String, String), usize)>,
    /// `pot:` / `int:` names -> node
    named: Vec<(String, usize)>,
    /// Connection points on pin views.
    shown: Vec<ShownPin>,
    /// (device, designation) -> node of the connection points a pin view can show.
    device_pins: Vec<((String, String), usize)>,
    /// (symbol index, pin) of the pins that touch nothing else and are left free on purpose ([`UNUSED_PINS`], the
    /// spare traveller of a two-way switch): they are not open.
    unused: Vec<(usize, usize)>,
}

/// The connection points a symbol joins inside: the bridges of its definition, those of a terminal or plug pin only where
/// `sides_join`, and the pairs a conductor runs through ([`crate::model::SymbolInst::passages`]).
pub(crate) fn inner_links<'a>(def: &'a crate::symbols::SymbolDef, s: &crate::model::SymbolInst, sides_join: bool) -> impl Iterator<Item = (usize, usize)> + 'a {
    let bridges = if sides_join || !def.func.is_feedthrough() { def.bridges.as_slice() } else { &[] };
    bridges.iter().copied().chain(s.passages(def))
}

/// The connection point `pin` only shows where a conductor runs through its symbol: no wire ends at it.
fn passed(passages: &[(usize, usize)], pin: usize) -> bool {
    passages.iter().any(|(a, b)| pin == *a || pin == *b)
}

impl PageScan {
    fn new(prj: &Project, page: &Page, sides: Sides, bases: &BlockBases) -> PageScan {
        let mut scan = if contacts::enabled(prj, page) { contacts::scan(prj, page, sides, bases) } else { PageScan::by_points(prj, page, sides, bases) };
        let unused = |si: usize, pin: usize| {
            let s = &page.symbols[si];
            s.pins.get(pin).is_some_and(|d| s.values.unused_pins().split_whitespace().any(|u| u == d))
        };
        scan.unused = scan.pins.iter().filter(|p| p.5 && unused(p.0, p.2)).map(|p| (p.0, p.2)).collect();
        scan.passed_open.retain(|(si, _, pin)| !unused(*si, *pin));
        scan
    }

    /// Whether a netlist joins this scan as it joins `now`: the same but for the tags and designations of devices, which
    /// only pin views join by ([`Views`]), and, with the sides of terminals apart, the terminals and plugs.
    fn joins_alike(&self, now: &PageScan, bridge_terminals: bool) -> bool {
        let PageScan { nodes, pins, connection_points, wires, terminals, pieces, plug_pins, named, shown, device_pins: _, unused, passed_open } = self;
        *nodes == now.nodes
            && *pins == now.pins
            && *connection_points == now.connection_points
            && *wires == now.wires
            && (!bridge_terminals || *terminals == now.terminals && *pieces == now.pieces && *plug_pins == now.plug_pins)
            && *named == now.named
            && shown.len() == now.shown.len()
            && shown.iter().zip(&now.shown).all(|(a, b)| (a.sym, a.id, a.pin, a.node) == (b.sym, b.id, b.pin, b.node))
            && *unused == now.unused
            && *passed_open == now.passed_open
    }

    /// The scan of a page whose wires join by the points they share; [`contacts::scan`] has the pages with rules of their own.
    fn by_points(prj: &Project, page: &Page, sides: Sides, bases: &BlockBases) -> PageScan {
        let mut uf = Uf { parent: Vec::new() };
        let mut points: HashMap<(i64, i64), usize> = HashMap::new();
        let mut point = |uf: &mut Uf, q: P| *points.entry(q.key()).or_insert_with(|| uf.add());
        // Number of things touching each point (to find unconnected pins).
        let mut degree: HashMap<usize, usize> = HashMap::new();
        let mut pins = Vec::new();
        let mut wires = Vec::new();
        let mut passed_pins = Vec::new();
        let mut scan = PageScan::default();
        let mut ends = wire_ends(page);
        // Crossings and bridges connect the wires passing through their point.
        for j in page.junctions.iter().filter(|j| j.connects()) {
            ends.entry(j.pos.key()).or_insert((j.pos, 0)).1 += 1;
        }
        // An internal attachment point joins a conductor passing through it (e.g. a
        // terminal jumper rail); other pins need a wire end.
        for s in &page.symbols {
            let Some(def) = prj.symbol(&s.sym) else { continue };
            if s.unwired(&def) {
                continue;
            }
            for i in (0..def.pins.len()).filter(|&i| def.pins[i].internal) {
                let q = def.pin_world(i, s.pos, s.rot, s.mirror);
                ends.entry(q.key()).or_insert((q, 0));
            }
        }
        let pins_only = device_points(prj, page);
        for w in &page.wires {
            let na = point(&mut uf, w.a);
            let nb = point(&mut uf, w.b);
            uf.union(na, nb);
            *degree.entry(na).or_default() += 1;
            *degree.entry(nb).or_default() += 1;
            for (q, _) in ends.values() {
                if w.contact_inside(*q) && !pins_only.contains(&q.key()) {
                    let nq = point(&mut uf, *q);
                    uf.union(na, nq);
                    *degree.entry(nq).or_default() += 2;
                }
            }
            wires.push((w.id, na));
        }
        for (si, s) in page.symbols.iter().enumerate() {
            let Some(def) = prj.symbol(&s.sym) else { continue };
            if s.unwired(&def) {
                continue;
            }
            let mut nodes = Vec::new();
            let view = device_boxes::is_view_point(prj, page, s);
            let passages = s.passages(&def);
            for i in 0..def.pins.len() {
                let q = def.pin_world(i, s.pos, s.rot, s.mirror);
                let n = point(&mut uf, q);
                *degree.entry(n).or_default() += 1;
                nodes.push(n);
                scan.connection_points.push((s.id, i, n));
                if def.func != Func::Junction && !def.pins[i].internal && !passed(&passages, i) {
                    match device_pin_key(&def, s, i) {
                        Some(key) if view => scan.shown.push(ShownPin { key, sym: si, id: s.id, pin: i, node: n, wired: false }),
                        key => {
                            scan.device_pins.extend(key.map(|key| (key, n)));
                            pins.push((si, s.id, i, n, def.is_fluid()));
                        }
                    }
                }
            }
            // A piece is joined to its terminal, which joins its sides, when the scans are joined.
            if s.is_piece() {
                scan.pieces.extend(nodes.iter().enumerate().map(|(i, &n)| ((s.function, i), n)));
                continue;
            }
            for (x, y) in inner_links(&def, s, sides.joins(s)) {
                uf.union(nodes[x], nodes[y]);
            }
            passed_pins.extend(passages.iter().flat_map(|(a, b)| [*a, *b]).map(|i| (si, s.id, i, nodes[i])));
            if def.func == Func::Terminal && !nodes.is_empty() {
                let base = bases.get(&s.block).filter(|(tag, _)| s.block != s.id && *tag == s.tag).map(|(_, label)| label.as_str());
                scan.terminals.push(((s.tag.clone(), crate::model::terminal_blocks::key(s, base)), nodes[0]));
            }
            if matches!(def.func, Func::Plug(_)) && !nodes.is_empty() && !s.tag.is_empty() {
                scan.plug_pins.push(((s.tag.clone(), s.label.clone()), nodes[0]));
            }
            // A user symbol may have no pin at all.
            match (def.func, nodes.first()) {
                (Func::Potential, Some(&n)) if !s.label.is_empty() => scan.named.push((format!("pot:{}", s.label), n)),
                (Func::Interruption, Some(&n)) if !s.label.is_empty() => scan.named.push((format!("int:{}", s.interruption_key()), n)),
                // The shield connects its points; drawn connections end at them, as at the sides of a terminal.
                (Func::Connection, Some(&n)) if sides != Sides::Apart && s.shield != 0 && s.is_shield_point() => scan.named.push((format!("shield:{}", s.shield), n)),
                _ => {}
            }
        }
        scan.passed_open = passed_pins.into_iter().filter(|(.., n)| degree.get(n).copied().unwrap_or(0) <= 1).map(|(si, id, i, _)| (si, id, i)).collect();
        // Local nodes: one per group of connected points.
        let mut local: HashMap<usize, usize> = HashMap::new();
        let mut node = |uf: &mut Uf, n: usize| {
            let r = uf.find(n);
            let next = local.len();
            *local.entry(r).or_insert(next)
        };
        scan.pins = pins.into_iter().map(|(si, id, i, n, fluid)| (si, id, i, node(&mut uf, n), fluid, degree.get(&n).copied().unwrap_or(0) <= 1)).collect();
        scan.wires = wires.into_iter().map(|(id, n)| (id, node(&mut uf, n))).collect();
        for (_, _, n) in &mut scan.connection_points {
            *n = node(&mut uf, *n);
        }
        for (_, n) in &mut scan.pieces {
            *n = node(&mut uf, *n);
        }
        for n in scan.terminals.iter_mut().chain(&mut scan.plug_pins).chain(&mut scan.device_pins).map(|(_, n)| n).chain(scan.named.iter_mut().map(|(_, n)| n)) {
            *n = node(&mut uf, *n);
        }
        for v in &mut scan.shown {
            v.wired = degree.get(&v.node).copied().unwrap_or(0) > 1;
            v.node = node(&mut uf, v.node);
        }
        scan.nodes = local.len();
        scan
    }
}

/// Joins the connection points of the pieces of distributed terminals to those of their terminals: each to the same
/// one, a further one to the last.
fn join_pieces(uf: &mut Uf, scans: &[(usize, &Arc<PageScan>, usize)]) {
    let wanted: HashSet<u64> = scans.iter().flat_map(|(_, s, _)| s.pieces.iter().map(|((terminal, _), _)| *terminal)).collect();
    if wanted.is_empty() {
        return;
    }
    let mut of: HashMap<u64, BTreeMap<usize, usize>> = HashMap::new();
    for (_, scan, first) in scans {
        for &(id, pin, node) in scan.connection_points.iter().filter(|(id, ..)| wanted.contains(id)) {
            of.entry(id).or_default().insert(pin, first + node);
        }
    }
    for (_, scan, first) in scans {
        for ((terminal, pin), node) in &scan.pieces {
            let point = of.get(terminal).and_then(|pins| pins.get(pin).or_else(|| pins.values().last()));
            if let Some(&point) = point {
                uf.union(first + node, point);
            }
        }
    }
}

/// Whether nothing can be connected to any of `points`, seen without a netlist: `false` where only one tells, as for a
/// terminal, a potential or a device point shown again.
pub(crate) fn plainly_free(prj: &Project, points: &[PinRef]) -> bool {
    let own: HashSet<(u64, usize)> = points.iter().filter_map(|x| Some((prj.pages[x.page].symbols.get(x.sym)?.id, x.pin))).collect();
    let mut tags: HashSet<&str> = HashSet::new();
    for (pi, page) in prj.pages.iter().enumerate() {
        let here: Vec<&PinRef> = points.iter().filter(|x| x.page == pi).collect();
        if here.is_empty() {
            continue;
        }
        if contacts::enabled(prj, page) {
            return false;
        }
        let mut at: HashMap<(i64, i64), usize> = HashMap::new();
        for s in &page.symbols {
            let Some(def) = prj.symbol(&s.sym) else { continue };
            for i in 0..def.pins.len() {
                *at.entry(def.pin_world(i, s.pos, s.rot, s.mirror).key()).or_default() += 1;
            }
        }
        for x in here {
            let (Some(s), Some(q)) = (page.symbols.get(x.sym), x.world(prj)) else { return false };
            let plain = prj.symbol(&s.sym).is_some_and(|d| matches!(s.func(&d), Func::Main { .. } | Func::Aux(_) | Func::Auxiliary) && !d.pins[x.pin].internal);
            let touched = page.wires.iter().any(|w| crate::geom::dist_to_segment(q, w.a, w.b) < 0.1) || page.junctions.iter().any(|j| !j.is_break() && j.pos.same(q));
            if !plain || s.is_placement() || touched || at.get(&q.key()) != Some(&1) {
                return false;
            }
            tags.insert(&s.tag);
        }
    }
    let shown = |s: &SymbolInst| tags.contains(s.tag.as_str()) && (s.is_placement() || prj.symbol(&s.sym).is_none_or(|d| s.func(&d) == Func::Connection));
    let planned = |c: &crate::model::ConnDef| c.planned().is_some_and(|(a, b)| own.contains(&(a.0, a.1)) || own.contains(&(b.0, b.1)));
    !prj.pages.iter().any(|pg| pg.symbols.iter().any(shown) || pg.conn_defs.iter().any(planned))
}

/// End points of all wires on a page plus the number of wires ending at each point.
pub fn wire_ends(page: &Page) -> HashMap<(i64, i64), (P, usize)> {
    let mut ends: HashMap<(i64, i64), (P, usize)> = HashMap::new();
    for w in &page.wires {
        for e in [w.a, w.b] {
            ends.entry(e.key()).or_insert((e, 0)).1 += 1;
        }
    }
    ends
}

/// Positions where a connection dot must be drawn (three or more connections; the
/// point of a crossing or bridge counts as one), in the order of their grid keys, so that
/// an export draws them in the same order every time.
pub fn junctions(prj: &Project, page: &Page) -> Vec<P> {
    let mut dots: Vec<((i64, i64), P)> = end_counts(prj, page).into_iter().filter(|(_, (_, n))| *n >= 3).map(|(key, (q, _))| (key, q)).collect();
    dots.sort_unstable_by_key(|(key, _)| *key);
    dots.into_iter().map(|(_, q)| q).collect()
}

/// Connection points of a page that touch nothing (symbol id, pin).
pub fn open_points(prj: &Project, page: &Page) -> HashSet<(u64, usize)> {
    PageScan::new(prj, page, Sides::Apart, &BlockBases::new()).pins.into_iter().filter(|p| p.5).map(|(_, id, pin, ..)| (id, pin)).collect()
}

/// The lines a move left ([`Page::moved_lines`]) that are not done with, each with the connection point it was at (the
/// place of its symbol on the page, and the pin). Such a line is listed until something is connected to the point again
/// or the line or the symbol is deleted, wherever its open end goes meanwhile; one without a point until it ends at something.
pub fn lines_left<'a>(prj: &Project, page: &'a Page) -> Vec<(&'a MovedLine, Option<(usize, usize)>)> {
    if page.moved_lines.is_empty() {
        return Vec::new();
    }
    let (ends, points) = (open_wire_ends(prj, page), open_points(prj, page));
    let left = |l: &'a MovedLine| {
        if l.symbol == 0 {
            return ends.iter().any(|(id, q)| *id == l.wire && q.same(l.at)).then_some((l, None));
        }
        let si = page.symbols.iter().position(|s| s.id == l.symbol)?;
        let pin = page.symbols[si].pin_of_point(l.point)?;
        (points.contains(&(l.symbol, pin)) && page.wires.iter().any(|w| w.id == l.wire)).then_some((l, Some((si, pin))))
    };
    page.moved_lines.iter().filter_map(left).collect()
}

/// Wire ends that touch nothing: no other wire, no connection point (wire id, end).
pub fn open_wire_ends(prj: &Project, page: &Page) -> Vec<(u64, P)> {
    if contacts::enabled(prj,page) {return contacts::open_wire_ends(prj,page);}
    let counts = end_counts(prj, page);
    let mut open: Vec<(u64, P)> = Vec::new();
    for w in &page.wires {
        for e in [w.a, w.b] {
            if counts.get(&e.key()).is_some_and(|(_, n)| *n == 1) {
                open.push((w.id, e));
            }
        }
    }
    open
}

/// Connection points of devices where a wire running across does not branch off: a
/// wire ending there belongs to the connection point, so a wire drawn from a terminal
/// is not joined to a wire that only passes over the terminal's point. A connection
/// symbol or an internal attachment point there still joins them.
fn device_points(prj: &Project, page: &Page) -> HashSet<(i64, i64)> {
    let mut joining: HashSet<(i64, i64)> = page.junctions.iter().filter(|j| j.connects()).map(|j| j.pos.key()).collect();
    let mut points = HashSet::new();
    for s in &page.symbols {
        let Some(def) = prj.symbol(&s.sym) else { continue };
        if s.unwired(&def) || !def.func.has_tag() {
            continue;
        }
        for (i, pin) in def.pins.iter().enumerate() {
            let q = def.pin_world(i, s.pos, s.rot, s.mirror).key();
            if pin.internal {
                joining.insert(q);
            } else {
                points.insert(q);
            }
        }
    }
    points.retain(|q| !joining.contains(q));
    points
}

/// Wire ends with the number of connections there: wires ending or passing, pins.
fn end_counts(prj: &Project, page: &Page) -> HashMap<(i64, i64), (P, usize)> {
    if contacts::enabled(prj,page) {return contacts::counts(prj,page);}
    let mut ends = wire_ends(page);
    for j in page.junctions.iter().filter(|j| j.connects()) {
        ends.entry(j.pos.key()).or_insert((j.pos, 0)).1 += 1;
    }
    let mut count: HashMap<(i64, i64), (P, usize)> = ends.clone();
    // Ends by their x and y key: a horizontal or vertical wire (the usual case) only
    // passes through ends in its own row or column (±1 key for the 0.01 mm tolerance
    // of `on_segment_interior`) and between its own ends, so only those are tested against it.
    // Each list is in the order of the other key.
    let mut by_x: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut by_y: HashMap<i64, Vec<i64>> = HashMap::new();
    for k in ends.keys() {
        by_x.entry(k.0).or_default().push(k.1);
        by_y.entry(k.1).or_default().push(k.0);
    }
    by_x.values_mut().chain(by_y.values_mut()).for_each(|line| line.sort_unstable());
    let all: Vec<(i64, i64)> = ends.keys().copied().collect();
    let pins_only = device_points(prj, page);
    let near = |by: &HashMap<i64, Vec<i64>>, c: i64, from: i64, to: i64| {
        let (from, to) = (from.min(to) - 2, from.max(to) + 2);
        let mut out = Vec::new();
        for c in c - 1..=c + 1 {
            let line = by.get(&c).map_or(&[][..], Vec::as_slice);
            out.extend(line[line.partition_point(|o| *o < from)..].iter().take_while(|o| **o <= to).map(|o| (c, *o)));
        }
        out
    };
    for w in &page.wires {
        let (a, b) = (w.a.key(), w.b.key());
        let candidates = if a.0 == b.0 {
            near(&by_x, a.0, a.1, b.1)
        } else if a.1 == b.1 {
            near(&by_y, a.1, a.0, b.0).into_iter().map(|(y, x)| (x, y)).collect()
        } else {
            all.clone()
        };
        for k in candidates {
            if w.contact_inside(ends[&k].0) && !pins_only.contains(&k) {
                count.get_mut(&k).unwrap().1 += 2;
            }
        }
    }
    for s in &page.symbols {
        if let Some(def) = prj.symbol(&s.sym) {
            for i in 0..def.pins.len() {
                let q = def.pin_world(i, s.pos, s.rot, s.mirror);
                if let Some(c) = count.get_mut(&q.key()) {
                    c.1 += 1;
                }
            }
        }
    }
    count
}

thread_local! {
    static BUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many netlists of the whole project were built on this thread ([`Netlist::build`]): what a test counts.
pub fn built() -> usize {
    BUILT.get()
}

/// The terminals drawn open ([`SymbolInst::opened`]) with their page indices.
pub fn opened_terminals(prj: &Project) -> impl Iterator<Item = (usize, &SymbolInst)> {
    let open = |s: &&SymbolInst| s.opened && prj.symbol(&s.sym).is_some_and(|d| d.func == Func::Terminal);
    prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)).flat_map(move |(pi, p)| p.symbols.iter().filter(open).map(move |s| (pi, s)))
}

/// The nets as they are drawn: `nl`, the netlist of `prj` with the terminals bridged, with those open that are drawn
/// open. The one place that decides who sees a terminal open: windows, lists of nets and potentials, terminal and
/// connection reports ask for it, pane, export and report of one thing alike. What names something does not: the numbers
/// and data of wires, the labels on the sheets and the tags of a PLC stay when a terminal is opened. The calculations of protection, cable sizing, loads and short circuit do not: they
/// reckon with every terminal closed (roadmap F08.8).
pub fn as_drawn<'a>(prj: &Project, nl: &'a Netlist) -> std::borrow::Cow<'a, Netlist> {
    match opened_terminals(prj).next() {
        None => std::borrow::Cow::Borrowed(nl),
        Some(_) => std::borrow::Cow::Owned(Netlist::build_with(prj, Sides::AsDrawn)),
    }
}

/// The connections `conns` of `prj` with the potentials of the nets [`as_drawn`]. Their numbers, colours, cross-sections
/// and parts stay: a wire is the same one when a terminal is opened.
pub fn connections_as_drawn<'a>(prj: &Project, conns: &'a [Connection]) -> std::borrow::Cow<'a, [Connection]> {
    match opened_terminals(prj).next() {
        None => std::borrow::Cow::Borrowed(conns),
        Some(_) => {
            let drawn = connections(prj, &Netlist::build_with(prj, Sides::AsDrawn), &Netlist::build(prj, false));
            let potentials: HashMap<ConnectionKey, String> = drawn.into_iter().map(|c| (c.key, c.potential)).collect();
            let shown = |c: &Connection| Connection { potential: potentials.get(&c.key).unwrap_or(&c.potential).clone(), ..c.clone() };
            std::borrow::Cow::Owned(conns.iter().map(shown).collect())
        }
    }
}

impl Netlist {
    /// Builds the netlist. With `bridge_terminals == false` the two sides of a terminal
    /// are kept as separate nets (used for terminal diagrams and wire numbers); with
    /// `true` the jumpers of terminal strips connect their terminals as well.
    ///
    /// Terminals drawn open are closed here, so that a calculation sees what is live in operation, whoever forgets
    /// about them; what shows nets takes [`as_drawn`].
    pub fn build(prj: &Project, bridge_terminals: bool) -> Netlist {
        Netlist::build_with(prj, if bridge_terminals { Sides::Joined } else { Sides::Apart })
    }

    fn build_with(prj: &Project, sides: Sides) -> Netlist {
        let bridge_terminals = sides != Sides::Apart;
        BUILT.set(BUILT.get() + 1);
        let bases = block_bases(prj);
        let pages: Vec<(usize, Arc<PageScan>)> =
            prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)).map(|(pi, p)| (pi, Arc::new(PageScan::new(prj, p, sides, &bases)))).collect();
        let jumpers = if bridge_terminals { crate::strips::jumper_groups(prj) } else { Vec::new() };
        let rails = if bridge_terminals { crate::strips::rail_groups(prj) } else { Vec::new() };
        let mates = if bridge_terminals { crate::model::plugs::coupled(prj) } else { Vec::new() };
        let views = Views::new(&pages, &|pi| prj.pages.as_arcs().get(pi).cloned());
        Netlist::assemble(bridge_terminals, &pages, &views, &jumpers, &rails, &mates)
    }

    /// Joins the scans of the schematic pages (page index, scan) into the netlist.
    /// `views` is what their pin views join, `jumpers` the terminals of each strip that
    /// are bridged (empty when the sides are kept apart), `mates` the plugs coupled to a
    /// counterpart ([`crate::model::plugs::coupled`]), whose pins of one designation mate.
    /// Of a scan it reads no more than [`PageScan::joins_alike`] compares.
    fn assemble(bridge_terminals: bool, pages: &[(usize, Arc<PageScan>)], views: &Views, jumpers: &[(String, Vec<String>)], rails: &[Vec<(String, String)>], mates: &[(String, String)]) -> Netlist {
        let mut uf = Uf { parent: Vec::new() };
        let mut named: HashMap<String, usize> = HashMap::new();
        // (page index, scan, first node of the page)
        let mut offsets = Vec::with_capacity(pages.len());
        // (strip, terminal designation) -> node, for jumpers
        let mut terminals: HashMap<(String, String), usize> = HashMap::new();
        // (plug, pin designation) -> nodes of its pins (male and female are mated)
        let mut plug_pins: HashMap<(String, String), Vec<usize>> = HashMap::new();
        for (pi, scan) in pages {
            let first = uf.parent.len();
            for _ in 0..scan.nodes {
                uf.add();
            }
            for (key, n) in &scan.terminals {
                terminals.insert(key.clone(), first + n);
            }
            for ((plug, pin), n) in &scan.plug_pins {
                // A counterpart's pins are kept under the tag of the plug it is coupled to.
                let plug = mates.iter().find(|(_, b)| b == plug).map_or(plug, |(a, _)| a);
                plug_pins.entry((plug.clone(), pin.clone())).or_default().push(first + n);
            }
            for (name, n) in &scan.named {
                let node = match named.get(name) {
                    Some(&node) => node,
                    None => {
                        let node = uf.add();
                        named.insert(name.clone(), node);
                        node
                    }
                };
                uf.union(node, first + n);
            }
            offsets.push((*pi, scan, first));
        }

        if bridge_terminals {
            for nodes in plug_pins.values() {
                for w in nodes.windows(2) {
                    uf.union(w[0], w[1]);
                }
            }
            for (strip, labels) in jumpers {
                let nodes: Vec<usize> = labels.iter().filter_map(|l| terminals.get(&(strip.clone(), l.clone())).copied()).collect();
                for w in nodes.windows(2) {
                    uf.union(w[0], w[1]);
                }
            }
            join_pieces(&mut uf, &offsets);
            // PE terminals on the mounting rail of a board.
            for group in rails {
                let nodes: Vec<usize> = group.iter().filter_map(|k| terminals.get(k).copied()).collect();
                for w in nodes.windows(2) {
                    uf.union(w[0], w[1]);
                }
            }
        }

        for &((a, m), (b, n)) in &views.joins {
            uf.union(offsets[a].2 + m, offsets[b].2 + n);
        }

        let mut nl = Netlist::default();
        let mut root_net: HashMap<usize, usize> = HashMap::new();
        let mut net_for = |uf: &mut Uf, nets: &mut Vec<Net>, node: usize| -> usize {
            let r = uf.find(node);
            *root_net.entry(r).or_insert_with(|| {
                nets.push(Net::default());
                nets.len() - 1
            })
        };
        let mut electric = vec![];
        for (pi, scan, first) in &offsets {
            for &(si, sym_id, pin, node, fluid, unconnected) in &scan.pins {
                let ni = net_for(&mut uf, &mut nl.nets, first + node);
                nl.nets[ni].pins.push(PinRef { page: *pi, sym: si, pin });
                electric.resize(nl.nets.len(), false);
                if fluid {
                    nl.nets[ni].fluid = true;
                } else {
                    electric[ni] = true;
                }
                nl.pin_net.insert((sym_id, pin), ni);
                if unconnected && !scan.unused.contains(&(si, pin)) && !views.wired.contains(&(*pi, si, pin)) {
                    nl.unconnected.push((*pi, sym_id, pin));
                }
            }
            nl.unconnected.extend(scan.passed_open.iter().map(|&(_, id, pin)| (*pi, id, pin)));
        }
        for (pi, scan, first) in &offsets {
            for v in &scan.shown {
                let ni = net_for(&mut uf, &mut nl.nets, first + v.node);
                nl.nets[ni].view_pins.push(PinRef { page: *pi, sym: v.sym, pin: v.pin });
                nl.pin_net.insert((v.id, v.pin), ni);
            }
        }
        for (pi, scan, first) in &offsets {
            for &(wid, node) in &scan.wires {
                let ni = net_for(&mut uf, &mut nl.nets, first + node);
                nl.nets[ni].wires.push((*pi, wid));
                nl.wire_net.insert(wid, ni);
            }
        }
        for (_, scan, first) in &offsets {
            for &(symbol, pin, node) in &scan.connection_points {
                if let Some(&net) = root_net.get(&uf.find(first + node)) {
                    nl.connection_point_net.insert((symbol, pin), net);
                }
            }
        }
        for (ni, net) in nl.nets.iter_mut().enumerate() {
            net.mixed = net.fluid && electric.get(ni).copied().unwrap_or(false);
        }
        // Names: potentials win over interruption points. Two different potentials in
        // one net stay visible as "A / B".
        let mut labels: HashMap<usize, BTreeMap<String, bool>> = HashMap::new();
        for (name, node) in &named {
            let r = uf.find(*node);
            if let Some(&ni) = root_net.get(&r) {
                match name.split_once(':') {
                    Some(("pot", n)) => {
                        labels.entry(ni).or_default().insert(n.to_string(), true);
                    }
                    Some(("shield", _)) => {}
                    Some((_, n)) => {
                        let label = n.strip_prefix('\0').and_then(|n| n.split_once('\0')).map_or(n, |(_, label)| label);
                        labels.entry(ni).or_default().entry(label.to_string()).or_insert(false);
                    }
                    None => {}
                }
            }
        }
        for (ni, net) in nl.nets.iter_mut().enumerate() {
            let Some(v) = labels.remove(&ni) else { continue };
            net.labels = v.into_iter().collect();
            let pots: Vec<&str> = net.labels.iter().filter(|l| l.1).map(|l| l.0.as_str()).collect();
            net.name = if pots.is_empty() { net.labels[0].0.clone() } else { pots.join(" / ") };
            net.named = true;
        }
        let (mut counter, mut fluid) = (0, 0);
        for net in &mut nl.nets {
            if net.named {
            } else if net.fluid && !net.mixed {
                fluid += 1;
                net.name = format!("F{fluid}");
            } else {
                counter += 1;
                net.name = format!("N{counter}");
            }
        }
        nl
    }

    /// The nets with a wire on the page of index `page`, in their order.
    pub fn nets_on(&self, page: usize) -> impl Iterator<Item = &Net> {
        self.runs_on(page).map(|(net, _)| net)
    }

    /// [`Netlist::nets_on`], each with its wires in runs of one page ([`NetPages::runs`]).
    pub(crate) fn runs_on(&self, page: usize) -> impl Iterator<Item = (&Net, &[(usize, std::ops::Range<usize>)])> {
        let nets = self.kept.nets.get_or_init(|| {
            let mut out = NetPages::default();
            for (i, net) in self.nets.iter().enumerate() {
                let (mut runs, mut at) = (Vec::new(), 0);
                for wires in net.wires.chunk_by(|a, b| a.0 == b.0) {
                    runs.push((wires[0].0, at..at + wires.len()));
                    at += wires.len();
                    let nets = out.on.entry(wires[0].0).or_default();
                    if nets.last() != Some(&i) {
                        nets.push(i);
                    }
                }
                out.runs.push(runs);
            }
            out
        });
        nets.on.get(&page).into_iter().flatten().map(|&i| (&self.nets[i], nets.runs[i].as_slice()))
    }

    /// The definition points on the wires of the nets on the page of index `page`, to read the numbers of
    /// these nets with ([`crate::wirenum::number_in`]).
    pub fn points_on<'a>(&self, prj: &'a Project, page: usize) -> crate::model::connection::Index<'a> {
        crate::model::connection::Index::of_wires(prj, &self.kept.pages, self.runs_on(page).flat_map(|(net, runs)| runs.iter().map(|(page, at)| (*page, &net.wires[at.clone()]))))
    }

    /// Whether the page of index `page` holds a wire that sets a colour, a cross-section or a connection class.
    pub(crate) fn may_set_values(&self, prj: &Project, page: usize) -> bool {
        self.kept.pages.of(prj, page).is_none_or(|p| p.sets_values)
    }

    pub fn net_of_wire(&self, id: u64) -> Option<&Net> {
        self.wire_net.get(&id).map(|&i| &self.nets[i])
    }
}

/// A point-to-point connection between two device connection points.
#[derive(Clone, Debug, PartialEq)]
pub struct Connection {
    /// Identity: the two connection points, whichever end is the source
    /// ([`connection_key`]). Parallel cable cores between them have the same key.
    pub key: ConnectionKey,
    /// Net (from the netlist with bridged terminals): the name of its potential, else a
    /// generated one (`N14`).
    pub net: String,
    /// Potential as shown: [`Connection::net`], or the potential passed on to it through the
    /// poles of devices ([`crate::potentials::passed_potential`]).
    pub potential: String,
    /// The source of the connection ([`ends`]).
    pub a: PinRef,
    /// The target of the connection ([`ends`]).
    pub b: PinRef,
    pub color: String,
    pub cross_section: String,
    pub wire_type: String,
    /// The devices its conductor runs through in one piece ([`crate::model::SymbolInst::conductor_passes`]), by tag; none where
    /// several connections share the wires.
    pub feedthroughs: Vec<String>,
    /// Part number of the wire, set on a definition point.
    pub part: String,
    /// Length set by hand on a definition point, in metres; 0: none.
    pub length: f32,
    /// Remark on it, set on a definition point.
    pub description: String,
    pub number: String,
    /// Cable tag and core, if the wires are a cable core.
    pub cable: String,
    pub core: String,
    /// Harness the connection belongs to.
    pub harness: String,
    /// What joins its ends instead of a wire: the code of the jumper between two terminals
    /// ([`crate::model::JumperKind::code`], [`crate::model::JumperKind::RAIL`]); empty: a wire.
    pub joint: &'static str,
    /// Native wire segments on this physical route (page index, wire ID).
    /// Shared by the connections of a net without traced routes.
    pub wires: Arc<[(usize,u64)]>,
    pub route_traced: bool,
    /// Not drawn: a definition point plans it.
    pub planned: bool,
}

impl Connection {
    /// What joins its ends, as a code: `wire`, `cable` (a core), `jumper` (plug-in), `saddle_jumper`,
    /// `wire_jumper`, `busbar` or `rail`.
    pub fn kind(&self) -> &'static str {
        use crate::model::JumperKind as K;
        match self.joint {
            j if j == K::PlugIn.code() => "jumper",
            j if j == K::Saddle.code() => "saddle_jumper",
            j if j == K::Wire.code() => "wire_jumper",
            j if j == K::Busbar.code() => "busbar",
            K::RAIL => "rail",
            _ if !self.cable.is_empty() => "cable",
            _ => "wire",
        }
    }

    /// How the project holds it, as a code: `unplaced` (planned, not drawn), `jumper` (between two
    /// terminals), `placed` (drawn with wires) or `direct` (its connection points touch).
    pub fn administration(&self) -> &'static str {
        if self.planned {
            "unplaced"
        } else if !self.joint.is_empty() {
            "jumper"
        } else if self.wires.is_empty() {
            "direct"
        } else {
            "placed"
        }
    }
}

/// Point-to-point connections: the device connection points of each connection of
/// `open` (terminal sides apart) are chained in schematic order (potentials and
/// connectors are not physical wire ends). Devices placed in the same enclosure are
/// chained first, so the wiring stays inside the cabinet and one wire leaves for the
/// devices outside, those on the same busbar system one after the other after the
/// first of the others (its bars connect them, see [`crate::panel::virtual_wiring`]); connections assigned to a harness stay as they are
/// ([`crate::harness::keep_assigned`]). A connection with directed T-junctions takes
/// its wires from them instead ([`junctions::trace`]). Potential names come from `nl`.
/// Terminals on a jumper, a busbar or the mounting rail are connected already
/// ([`crate::strips::Joints`]): a connection between two of them is that jumper
/// ([`Connection::joint`]), and a chain takes no second wire to them.
/// Fluid nets are left out (see [`crate::fluid::hoses`]). The cable and core of a connection
/// are those of the core row that carries its key ([`by_core_rows`]), else those of its wires.
pub fn connections(prj: &Project, nl: &Netlist, open: &Netlist) -> Vec<Connection> {
    read_of(prj, nl, open, |_| true)
}

/// The cable and core of each connection the core rows carry that the pairs read below the
/// funnel ([`paths::Paths::rows`]).
type Rows = HashMap<ConnectionKey, (String, String)>;

/// [`connections_of`] read through the core rows: the pairs a row carries keep their core, and
/// the cable and core of each connection are those of its row ([`by_core_rows`]).
pub(crate) fn read_of(prj: &Project, nl: &Netlist, open: &Netlist, keep: impl Fn(usize) -> bool) -> Vec<Connection> {
    let mut out = connections_with(prj, nl, open, keep, true);
    by_core_rows(prj, &mut out);
    out
}

/// The cable and core of each connection whose key a core row carries, as that row gives them
/// (plan 2.29, PR 3); the others keep those of their wires. A row of a core that wires name for
/// other connections only is out of date (a wire reconnected: [`crate::line::follow`] looks at
/// the cores of the wires, not at their ends) and is not read, unless the wires of its own name its cable and no core.
// shortcut: parallel cores share a key (plan 2.20, question 9), so connections of a key held twice keep the cores of their wires; read the rows once the key has an occurrence.
pub fn by_core_rows(prj: &Project, connections: &mut [Connection]) {
    // The connections the rows name: the others are not looked up.
    let named: HashSet<ConnectionKey> = prj.cables.iter().flat_map(|c| &c.core_rows).filter_map(|r| r.connection).collect();
    if named.is_empty() {
        return;
    }
    let rows = {
        let mut drawn: HashMap<(&str, &str), HashSet<ConnectionKey>> = HashMap::new();
        for c in connections.iter().filter(|c| !c.core.is_empty()) {
            drawn.entry((c.cable.as_str(), c.core.as_str())).or_default().insert(c.key);
        }
        // A connection whose wires name no core (their fields went onto the rows, PR 3b-2) reads its row.
        let bare: HashSet<(ConnectionKey, &str)> = connections.iter().filter(|c| c.core.is_empty() && named.contains(&c.key)).map(|c| (c.key, c.cable.as_str())).collect();
        crate::model::line::carried(&prj.cables, |cable, core, key| bare.contains(&(key, cable)) || drawn.get(&(cable, core)).is_none_or(|keys| keys.contains(&key)))
    };
    let mut keys: HashMap<ConnectionKey, usize> = HashMap::new();
    for c in connections.iter().filter(|c| named.contains(&c.key)) {
        *keys.entry(c.key).or_default() += 1;
    }
    // A connection of a key held twice whose wires name no core reads the row all the same.
    for c in connections.iter_mut().filter(|c| keys.get(&c.key).is_some_and(|n| *n == 1 || c.core.is_empty())) {
        if let Some(&(cable, core)) = rows.get(&c.key) {
            *c = Connection { cable: cable.into(), core: core.into(), ..c.clone() };
        }
    }
}

/// [`connections`] of the nets a cable core can be on: those whose wires name a cable, those of
/// the pre-planned points and those of the ends of the connections a core row carries. What
/// [`wire_cores`] needs, without the cost of the connections of the whole project.
pub fn cored(prj: &Project, nl: &Netlist, open: &Netlist) -> Vec<Connection> {
    let nets = cored_nets(prj, open);
    read_of(prj, nl, open, |i| nets.contains(&i))
}

/// [`connections`] of the nets of `open` that `keep` takes and of those a cable core can be on
/// ([`cored`]): for those nets the same as the connections of the whole project.
pub fn cored_and(prj: &Project, nl: &Netlist, open: &Netlist, keep: impl Fn(usize) -> bool) -> Vec<Connection> {
    let nets = cored_nets(prj, open);
    read_of(prj, nl, open, |i| nets.contains(&i) || keep(i))
}

/// The nets of `open` a cable core can be on ([`cored`]); the others read no cable and core.
fn cored_nets(prj: &Project, open: &Netlist) -> HashSet<usize> {
    let wires = prj.pages.iter().flat_map(|pg| &pg.wires).filter(|w| !w.cable.is_empty()).filter_map(|w| open.wire_net.get(&w.id));
    let rows = prj.cables.iter().flat_map(|c| &c.core_rows).filter_map(|r| r.connection).flat_map(|k| k.ends()).filter_map(|end| open.pin_net.get(&end));
    // A pre-planned point drawn by a net left out would be a connection of its own.
    let planned = prj.pages.iter().flat_map(|pg| &pg.conn_defs).filter_map(|cd| cd.planned()).filter_map(|(from, _)| open.pin_net.get(&(from.0, from.1)));
    wires.chain(rows).chain(planned).copied().collect()
}

/// [`cored`] for the wires of page `pi` alone: the connections of those nets with a wire there,
/// what [`wire_cores`] needs for the wires of one page. A potential without a cable runs over
/// every page and is not read on each of them.
pub fn cored_on_page(prj: &Project, nl: &Netlist, open: &Netlist, pi: usize) -> Vec<Connection> {
    let nets: HashSet<usize> = cored_nets(prj, open).into_iter().filter(|&i| open.nets[i].wires.iter().any(|w| w.0 == pi)).collect();
    // Without one there is no wire of the page to read (the pre-planned connections have none).
    if nets.is_empty() {
        return Vec::new();
    }
    read_of(prj, nl, open, |i| nets.contains(&i))
}

/// [`cored_on_page`] of one page after the other (a check of every page): the nets a cable core
/// can be on, the pages of their wires and what reading connections needs of the whole project
/// are found once, not for each page, which made a run over the pages grow with the square of
/// the project.
pub struct CoredPages<'a> {
    prj: &'a Project,
    nl: &'a Netlist,
    open: &'a Netlist,
    nets: HashMap<usize, HashSet<usize>>,
    /// Built for the first page with such a net.
    reader: std::cell::OnceCell<Reader<'a>>,
}

impl<'a> CoredPages<'a> {
    pub fn new(prj: &'a Project, nl: &'a Netlist, open: &'a Netlist) -> CoredPages<'a> {
        let mut nets: HashMap<usize, HashSet<usize>> = HashMap::new();
        for i in cored_nets(prj, open) {
            for w in &open.nets[i].wires {
                nets.entry(w.0).or_default().insert(i);
            }
        }
        CoredPages { prj, nl, open, nets, reader: std::cell::OnceCell::new() }
    }

    /// [`cored_on_page`] of page `pi`.
    pub fn on_page(&self, pi: usize) -> Vec<Connection> {
        let Some(nets) = self.nets.get(&pi).filter(|nets| !nets.is_empty()) else { return Vec::new() };
        let reader = self.reader.get_or_init(|| Reader::new(self.prj, self.nl, self.open, true));
        let mut out = reader.connections(|i| nets.contains(&i));
        by_core_rows(self.prj, &mut out);
        out
    }
}

/// The cable and core of wires (page index, wire id), as [`wire_cores`] gives them.
pub type WireCores<'a> = HashMap<(usize, u64), (&'a str, &'a str)>;

/// The cable and core of each wire (page index, wire id) as the connections that hold it read
/// them (plan 2.29, PR 3: from the core rows): where all of them name the same core. The
/// connections of a net without traced routes share its wires, so a wire of several cores, one
/// of a connection without a core and one of no connection is left out: its own fields are what
/// is known of it.
pub fn wire_cores(connections: &[Connection]) -> WireCores<'_> {
    wire_cores_where(connections, |_| true)
}

/// [`wire_cores`] of the wires of page `pi` alone: the wires of the other pages are not looked up. What draws a
/// page asks its analysis, which keeps them.
pub fn wire_cores_on_page(connections: &[Connection], pi: usize) -> WireCores<'_> {
    wire_cores_where(connections, |page| page == pi)
}

fn wire_cores_where(connections: &[Connection], on: impl Fn(usize) -> bool) -> WireCores<'_> {
    // The connections of a net share one list of its wires: each list is walked once.
    type Held<'a> = Option<(&'a str, &'a str)>;
    let mut lists: HashMap<*const [(usize, u64)], (&Connection, Held)> = HashMap::new();
    for c in connections {
        let value = Some((c.cable.as_str(), c.core.as_str()));
        let held = lists.entry(Arc::as_ptr(&c.wires)).or_insert((c, value));
        if held.1 != value {
            held.1 = None;
        }
    }
    // Few wires are cores: only these are held, and the lists of the others looked through for them.
    let (cored, bare): (Vec<_>, Vec<_>) = lists.into_values().partition(|(_, v)| v.is_some_and(|(cable, core)| !cable.is_empty() && !core.is_empty()));
    let mut out: HashMap<(usize, u64), Held> = HashMap::new();
    for (c, value) in cored {
        for w in c.wires.iter().filter(|w| on(w.0)) {
            let held = out.entry(*w).or_insert(value);
            if *held != value {
                *held = None;
            }
        }
    }
    let pages: HashSet<usize> = out.keys().map(|w| w.0).collect();
    for wires in bare.iter().flat_map(|(c, _)| c.wires.chunk_by(|a, b| a.0 == b.0)).filter(|wires| pages.contains(&wires[0].0)) {
        for w in wires {
            if let Some(held) = out.get_mut(w) {
                *held = None;
            }
        }
    }
    out.into_iter().filter_map(|(w, v)| Some((w, v?))).collect()
}

/// The cable and core of wire `w` on page `page`: those its connections read ([`wire_cores`]),
/// else its own fields.
pub fn wire_core<'a>(cores: &WireCores<'a>, page: usize, w: &'a crate::model::Wire) -> (&'a str, &'a str) {
    cores.get(&(page, w.id)).copied().unwrap_or((&w.cable, &w.core))
}

/// [`connections`] of the nets of `open` whose index `keep` takes only (and the pre-planned
/// ones), with the cable and core of their wires: what the wires say, which [`crate::line::sync`]
/// writes the rows from (load migration). The pairs of traced routes are those of the rows
/// all the same ([`paths`]).
pub fn connections_of(prj: &Project, nl: &Netlist, open: &Netlist, keep: impl Fn(usize) -> bool) -> Vec<Connection> {
    connections_with(prj, nl, open, keep, false)
}

/// [`connections_of`], with `read` the core rows read by the pairs (plan 2.29, PR 3b-2): a pair a
/// row carries is a cable core (kept beside a jumper, never a jumper); one without a wire of a
/// cable takes the colour and cross-section its core names ([`crate::potentials::core_props`]).
/// A pair with a core wire reads that ([`by_core_rows`] decides whether its row is current).
fn connections_with(prj: &Project, nl: &Netlist, open: &Netlist, keep: impl Fn(usize) -> bool, read: bool) -> Vec<Connection> {
    Reader::new(prj, nl, open, read).connections(keep)
}

/// What reading the connections of some nets needs of the whole project ([`connections_with`]),
/// built once for reads of the nets of one page after the other ([`CoredPages`]).
struct Reader<'a> {
    prj: &'a Project,
    nl: &'a Netlist,
    open: &'a Netlist,
    read: bool,
    assigned: HashMap<ConnectionKey, String>,
    tees: junctions::Tees<'a>,
    paths: paths::Paths,
    unread: Rows,
    pos: Vec<[f32; 3]>,
    items: crate::panel::DeviceItems<'a>,
    points: crate::model::connection::Index<'a>,
    joints: crate::strips::Joints,
    passed: Passed<'a>,
    parts: crate::wirenum::Parts,
    orders: bool,
    released: order::Released,
}

impl<'a> Reader<'a> {
    fn new(prj: &'a Project, nl: &'a Netlist, open: &'a Netlist, read: bool) -> Reader<'a> {
        Reader {
            prj,
            nl,
            open,
            read,
            assigned: crate::harness::assigned(prj),
            tees: junctions::Tees::new(prj),
            paths: paths::Paths::new(prj, open),
            unread: Rows::new(),
            pos: crate::panel::positions(&prj.layout),
            items: crate::panel::DeviceItems::new(&prj.layout),
            points: crate::model::connection::Index::all(prj),
            joints: crate::strips::Joints::new(prj),
            passed: passed_on(prj, 0..prj.pages.len()),
            parts: crate::wirenum::Parts::new(prj, open, nl),
            orders: prj.pages.iter().any(|p| p.conn_defs.iter().any(|c| !c.order.is_empty())),
            released: order::Released::new(prj),
        }
    }

    /// The connections of the nets of `open` that `keep` takes and the pre-planned ones.
    fn connections(&self, keep: impl Fn(usize) -> bool) -> Vec<Connection> {
        let (prj, nl, open) = (self.prj, self.nl, self.open);
        let rows = if self.read { &self.paths.rows } else { &self.unread };
        let place = |p: PinRef| place_of(prj, &self.pos, self.items.locate(prj, &prj.pages[p.page].symbols[p.sym]));
        let cx = Ctx { prj, nl, open, assigned: &self.assigned, tees: &self.tees, paths: &self.paths, points: &self.points, joints: &self.joints, orders: self.orders, released: &self.released, place: &place, rows, passed: &self.passed, parts: &self.parts };
        let (mut out, mut passed) = (Vec::new(), HashMap::new());
        for (_, net) in open.nets.iter().enumerate().filter(|(i, n)| !n.fluid && keep(*i)) {
            net_connections(&cx, net, None, &mut passed, &mut out);
        }
        out.extend(planned(prj, nl, &self.joints, &self.assigned, &out));
        out
    }
}

/// The orders a release keeps ([`crate::model::revision::Revision::wiring`]): the nets of three or more connection points whose
/// order neither drawn targets nor a definition point say, as they are wired now.
pub fn wiring_to_release(prj: &Project) -> Vec<Vec<crate::model::connection::PinKey>> {
    let open = Netlist::build(prj, false);
    let r = Reader::new(prj, &open, &open, false);
    let place = |p: PinRef| place_of(prj, &r.pos, r.items.locate(prj, &prj.pages[p.page].symbols[p.sym]));
    let free = |net: &&Net| {
        let on = r.tees.on_net(prj, net);
        !net.fluid && !net.wires.is_empty() && on.is_empty() && r.paths.trace(prj, &open, net, &on).is_none() && sourced_pairs(prj, net).is_none() && order::point_of(prj, &r.points, net).is_none()
    };
    let chain = |net: &Net| {
        let pins = chained_pins(prj, net);
        let pins = match r.released.of(prj, net) {
            Some(order) => order::ordered(prj, order, pins),
            None => chained_order(prj, &r.assigned, net, pins, &place),
        };
        shields_apart(prj, pins).0
    };
    open.nets.iter().filter(|n| n.pins.len() > 2).filter(free).map(chain).filter(|c| c.len() > 2).map(|c| c.into_iter().map(|p| order::key(prj, p)).collect()).collect()
}

/// `wires` (in their order) by the pages `inside` has them on, found without a scan of
/// the whole connection for each of its connection points.
fn wires_by_page<'a>(wires: &[&'a crate::model::Wire], inside: &HashSet<(usize, u64)>) -> HashMap<usize, Vec<&'a crate::model::Wire>> {
    let mut pages: HashMap<u64, Vec<usize>> = HashMap::new();
    for &(page, id) in inside {
        pages.entry(id).or_default().push(page);
    }
    let mut out: HashMap<usize, Vec<&crate::model::Wire>> = HashMap::new();
    for &w in wires {
        for &page in pages.get(&w.id).into_iter().flatten() {
            out.entry(page).or_default().push(w);
        }
    }
    out
}

/// Where [`chained_order`] finds a device in the panel layout: its enclosure (or the first of its joined busbar
/// system) and its busbar system; `usize::MAX` where it is not placed.
type Place = (usize, Option<u64>);

/// The [`Place`] of a symbol whose device is `found` in the panel layout ([`crate::panel::locate_symbol`], the only reader of
/// the device table in [`connections`]: the part its symbols select).
fn place_of(prj: &Project, pos: &[[f32; 3]], found: Option<(usize, &crate::model::panel::PanelItem)>) -> Place {
    match found {
        Some((e, it)) => match crate::panel::busbar_system(&prj.layout, pos, e, it) {
            Some((first, bar)) => (first, Some(bar)),
            None => (e, None),
        },
        None => (usize::MAX, None),
    }
}

/// What the connections of a net read beside the net: built once for any number of nets.
struct Ctx<'a> {
    prj: &'a Project,
    nl: &'a Netlist,
    open: &'a Netlist,
    assigned: &'a HashMap<ConnectionKey, String>,
    /// The fitting connection symbols of the pages the nets run over at least.
    tees: &'a junctions::Tees<'a>,
    paths: &'a paths::Paths,
    /// The definition points of the pages the nets run over at least.
    points: &'a crate::model::connection::Index<'a>,
    /// The jumpers, busbars and mounting rails that join terminals.
    joints: &'a crate::strips::Joints,
    /// Some definition point has a wiring order ([`order`]).
    orders: bool,
    released: &'a order::Released,
    place: &'a dyn Fn(PinRef) -> Place,
    /// The core rows the pairs read ([`connections_with`]); none for the wires' reading.
    rows: &'a Rows,
    passed: &'a Passed<'a>,
    /// Which nets have a number for each wire.
    parts: &'a crate::wirenum::Parts,
}

/// The devices conductors run through in one piece by page, those of the pages with one only: tag and both sides.
type Passed<'a> = HashMap<usize, Vec<(&'a str, P, P)>>;

fn passed_on(prj: &Project, pages: impl Iterator<Item = usize>) -> Passed<'_> {
    pages.map(|pi| (pi, junctions::passed_devices(prj, &prj.pages[pi]))).filter(|(_, v)| !v.is_empty()).collect()
}

/// The devices the wires `wires` run through, by tag; none without wires of its own.
fn feedthroughs(cx: &Ctx, wires: Option<&Vec<(usize, u64)>>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (pi, id) in wires.into_iter().flatten() {
        let Some(devices) = cx.passed.get(pi) else { continue };
        let Some(w) = cx.prj.pages[*pi].wires.iter().find(|w| w.id == *id) else { continue };
        let on = |q: P| w.a.same(q) || w.b.same(q) || w.contact_inside(q);
        out.extend(devices.iter().filter(|(_, a, b)| on(*a) || on(*b)).map(|d| d.0.to_string()));
    }
    out.sort();
    out.dedup();
    out
}

/// The connections of `net` of `open` ([`connections`]), added to `out`; `passed` keeps the passed potentials looked up,
/// `chain` are its [`chained_pins`] where they are known.
fn net_connections(cx: &Ctx, net: &Net, chain: Option<&[PinRef]>, passed: &mut HashMap<usize, Option<String>>, out: &mut Vec<Connection>) {
    let (prj, nl, open, points) = (cx.prj, cx.nl, cx.open, cx.points);
    let on = cx.tees.on_net(prj, net);
    let traced = cx.paths.trace(prj, open, net, &on);
    let sourced = if traced.is_none() && on.is_empty() { sourced_pairs(prj, net) } else { None };
    // Drawn targets win ([`order::drawn`]).
    let by_hand = if cx.orders && traced.is_none() && on.is_empty() && sourced.is_none() { order::point_of(prj, points, net) } else { None };
    let chained = || chain.map_or_else(|| chained_pins(prj, net), <[PinRef]>::to_vec);
    let pairs: Vec<[PinRef; 2]> = if let Some(point) = by_hand {
        let (pins, shields) = shields_apart(prj, chained());
        order::pairs(&order::ordered(prj, &point.order, pins), point.star).into_iter().chain(shields).collect()
    } else if let Some(traced) = &traced {
        traced.pairs.clone()
    } else if let Some((pairs, _)) = &sourced {
        pairs.clone()
    } else if on.is_empty() {
        let chain = match cx.released.of(prj, net) {
            Some(order) => order::ordered(prj, order, chained()),
            None => chained_order(prj, cx.assigned, net, chained(), cx.place),
        };
        let (pins, shields) = shields_apart(prj, chain);
        pins.windows(2).map(|w| [w[0], w[1]]).chain(shields).collect()
    } else {
        junctions::trace(prj, net, &on).pairs
    };
    if pairs.is_empty() {
        return;
    }
    let values: HashMap<u64, crate::potentials::WireProps> = crate::potentials::net_values(prj, nl, net, passed).into_iter().collect();
    // Traced routes, directed T-junctions and the cables of a page with a cable per
    // connection state the source of their pairs.
    let stated = by_hand.is_some() || traced.is_some() || sourced.is_some() || !on.is_empty();
    let first = pairs[0][0];
    let potential = nl
        .pin_net
        .get(&(prj.pages[first.page].symbols[first.sym].id, first.pin))
        .map(|&n| nl.nets[n].name.clone())
        .unwrap_or_else(|| net.name.clone());
    // What every pair on the whole net reads, found once: a net of a potential spans
    // thousands of wires and pairs.
    let net_wires = crate::wirenum::wires_of(prj, net);
    let net_set: HashSet<(usize, u64)> = net.wires.iter().copied().collect();
    let net_pages = wires_by_page(&net_wires, &net_set);
    let net_core = net_wires.iter().copied().find(|w| !w.cable.is_empty());
    let net_list: Arc<[(usize, u64)]> = net.wires.as_slice().into();
    let net_props = std::cell::OnceCell::new();
    let net_said = std::cell::OnceCell::new();
    let net_material = std::cell::OnceCell::new();
    let ways = if traced.is_none() && sourced.is_none() && net_core.is_some() { clear_ways(prj, net, &net_wires, &pairs) } else { None };
    let own = match sourced {
        Some((_, own)) => Some(own),
        None if traced.is_none() => pair_cables(prj, net, &net_wires, &pairs).or_else(|| {
            let cored = |w: &(usize, u64)| net_wires.iter().copied().find(|x| x.id == w.1 && !x.cable.is_empty());
            Some(ways.as_ref()?.iter().map(|way| way.iter().find_map(cored)).collect())
        }),
        None => None,
    };
    // Numbered per wire: the number of the wire between the pair as drawn.
    let parts = (traced.is_none() && cx.parts.splits(net)).then(|| crate::wirenum::split(prj, net));
    // A traced route takes the points of the part that carries its number, as the
    // label, the tables and renumbering read it.
    let numbered = traced.is_some().then(|| cx.parts.units_of(prj, net));
    let mut reached = (!stated && !cx.joints.is_empty()).then(|| crate::strips::Reached::new(prj, cx.joints, &pairs));
    for (i,pair) in pairs.iter().enumerate() {
        // A pair joined without a wire of its own keeps the properties of its net.
        let route = traced.as_ref().map(|t| &t.wire_routes[i]);
        let scoped = route.filter(|r| !r.is_empty()).map(|wires| Net {wires:wires.clone(),..Default::default()});
        let physical = scoped.as_ref().unwrap_or(net);
        let (scoped_wires, scoped_set, scoped_pages);
        let (wires, inside, on_page, first_core) = match &scoped {
            Some(s) => {
                scoped_wires = crate::wirenum::wires_of(prj, s);
                scoped_set = s.wires.iter().copied().collect::<HashSet<_>>();
                scoped_pages = wires_by_page(&scoped_wires, &scoped_set);
                (&scoped_wires, &scoped_set, &scoped_pages, scoped_wires.iter().copied().find(|w| !w.cable.is_empty()))
            }
            None => (&net_wires, &net_set, &net_pages, net_core),
        };
        let at_pin = |p: PinRef| -> Option<String> {
            let s = &prj.pages[p.page].symbols[p.sym];
            let q = prj.symbol(&s.sym)?.pin_world(p.pin, s.pos, s.rot, s.mirror);
            prj.pages[p.page].wires.iter().find(|w| !w.cross_section.is_empty() && (w.a.same(q) || w.b.same(q)) && inside.contains(&(p.page, w.id))).map(|w| w.cross_section.clone())
        };
        // The connection of a cable shield is no core, also where it joins the wire of one.
        let shield = pair.iter().find(|p| prj.pages[p.page].symbols[p.sym].is_shield_point());
        let core_wire=own.as_ref().map_or(first_core,|v|v[i]).filter(|_|shield.is_none() && route.is_none_or(|r|!r.is_empty()));
        // A row names the connection, not its wires: the core of a pair without a core wire.
        let row = cx.rows.get(&connection_key(prj, pair[0], pair[1])).filter(|_| core_wire.is_none() && shield.is_none());
        let cored = core_wire.is_some() || row.is_some();
        let (cable,core) = core_wire.map(|w| (w.cable.clone(),w.core.clone())).unwrap_or_default();
        // The values of the wire the pair runs on (#1059): its own core or that of its traced route, else the wire at an end, else the core of the connection.
        let at_end = |p: &PinRef| p.world(prj).and_then(|q| on_page.get(&p.page)?.iter().copied().find(|w| w.a.same(q) || w.b.same(q) || w.contact_inside(q)));
        let joint = if !cored { cx.joints.between(prj, pair[0], pair[1]).unwrap_or_default() } else { "" };
        let first_way = reached.as_mut().is_none_or(|r| r.add(pair));
        let harness = cx.assigned.get(&connection_key(prj, pair[0], pair[1])).cloned().unwrap_or_default();
        if !first_way && joint.is_empty() && !cored && harness.is_empty() {
            continue;
        }
        let from = own.as_ref().and_then(|v| v[i]).or(route.and(core_wire)).or_else(|| pair.iter().find_map(at_end)).or(core_wire);
        let props = from.and_then(|w| values.get(&w.id).cloned()).unwrap_or_else(|| if scoped.is_some() { crate::potentials::props_with(prj, nl, physical, passed) } else { net_props.get_or_init(|| crate::potentials::props_with(prj, nl, net, passed)).clone() });
        let props = match row {
            Some((cable, core)) => crate::potentials::core_props(prj, cable, core, from, props),
            None => props,
        };
        let named = if props.potential.is_empty() { potential.clone() } else { props.potential.clone() };
        let shown = if props.passed { props.potential } else { potential.clone() };
        let (color,cross_section) = if joint.is_empty() { (props.color,props.cross_section) } else { Default::default() };
        let part = parts.as_ref().and_then(|v| v.iter().find(|u| u.pins.contains(&pair[0]) && u.pins.contains(&pair[1])));
        let unit = part.unwrap_or(physical);
        let held = numbered.as_ref().zip(scoped.as_ref()).and_then(|(units, s)| units.iter().find(|u| u.wires.contains(&s.wires[0])));
        let said = || {
            let number = crate::wirenum::wire_number(prj, unit);
            let points = crate::wirenum::points_in(prj, points, held.map_or(unit, |u| &**u));
            let description = points.iter().map(|c| &c.description).find(|d| !d.is_empty()).cloned().unwrap_or_default();
            (crate::model::connection::effective(&crate::model::connection::values_of(&points).number, number).text, description)
        };
        let (number, description) = if std::ptr::eq(unit, net) && held.is_none() { net_said.get_or_init(said).clone() } else { said() };
        // A length is that of one connection: on a wire several share, or on a net whose wires are not traced
        // to its several connections, it says nothing about each of them.
        let alone = |line: u64| match &traced {
            Some(t) if scoped.is_some() => t.wire_routes.iter().filter(|r| r.iter().any(|w| w.1 == line)).count() == 1,
            _ => pairs.len() == 1,
        };
        let material = || {
            let given = if joint.is_empty() { crate::wirenum::points_in(prj, points, physical) } else { Vec::new() };
            let length = given.iter().find(|c| c.length > 0.0 && alone(c.line)).map_or(0.0, |c| c.length);
            (crate::potentials::WireData::of(prj, wires, &given), length)
        };
        let (mut data, length) = if scoped.is_some() || !joint.is_empty() { material() } else { net_material.get_or_init(material).clone() };
        if let Some(own) = core_wire.filter(|w| !w.wire_type.is_empty()) {
            data.wire_type.clone_from(&own.wire_type);
        }
        // A single wire takes the defaults of its class, potential and project; a core and a jumper are material of their own.
        if cored || !joint.is_empty() {
            data.part = if data.part_source == crate::potentials::Source::Manual { data.part } else { String::new() };
        } else {
            data = data.or_defaults(prj, &named);
        }
        let [a, b] = ends::orient(prj, *pair, stated);
        // Without a way of its own it has the wires at its point, not those of the cores of the net.
        let at_shield = shield.filter(|_| route.is_none() && ways.is_none() && net_core.is_some()).and_then(|p| Some((p.page, p.world(prj)?)));
        let at_shield = at_shield.map(|(page, q)| on_page.get(&page).into_iter().flatten().filter(|w| w.cable.is_empty() && (w.a.same(q) || w.b.same(q))).map(|w| (page, w.id)).collect::<Vec<_>>());
        out.push(Connection {
            key: connection_key(prj, a, b),
            net: potential.clone(),
            potential: shown,
            a,
            b,
            color: color.clone(),
            cross_section: [pair[0], pair[1]].into_iter().filter(|_| joint.is_empty()).filter_map(at_pin).min_by(|a, b| crate::harness::outer_diameter(a).total_cmp(&crate::harness::outer_diameter(b))).unwrap_or_else(|| cross_section.clone()),
            wire_type: data.wire_type,
            part: data.part,
            length,
            feedthroughs: feedthroughs(cx, route.or(ways.as_ref().map(|w| &w[i])).or((pairs.len() == 1).then_some(&net.wires)).filter(|_| joint.is_empty())),
            description,
            number,
            cable,
            core,
            harness,
            joint,
            wires: route.or(at_shield.as_ref()).or_else(|| ways.as_ref().map(|w| &w[i])).map_or_else(|| net_list.clone(), |r| r.as_slice().into()),
            route_traced: traced.is_some(),
            planned: false,
        });
    }
}

/// The connections not drawn yet that pre-planned definition points name (F06.8): no
/// wires, the values of the point. The first point of a connection names it.
fn planned(prj: &Project, nl: &Netlist, joints: &crate::strips::Joints, assigned: &HashMap<ConnectionKey, String>, drawn: &[Connection]) -> Vec<Connection> {
    if !prj.pages.iter().flat_map(|pg| &pg.conn_defs).any(|cd| cd.planned().is_some()) {
        return Vec::new();
    }
    let mut seen: HashSet<ConnectionKey> = drawn.iter().map(|c| c.key).collect();
    let mut out = Vec::new();
    for cd in prj.pages.iter().flat_map(|pg| &pg.conn_defs) {
        let Some((from, to)) = cd.planned() else { continue };
        let at = |e: crate::model::connection::PinKey| crate::model::connection::locate(prj, e).map(|(page, sym)| PinRef { page, sym, pin: e.1 });
        let (Some(a), Some(b)) = (at(from), at(to)) else { continue };
        let key = connection_key(prj, a, b);
        if a == b || !seen.insert(key) {
            continue;
        }
        let net = nl.pin_net.get(&(from.0, from.1)).map(|&n| nl.nets[n].name.clone()).unwrap_or_default();
        out.push(Connection {
            key,
            potential: net.clone(),
            net,
            a,
            b,
            color: cd.color.clone(),
            cross_section: cd.cross_section.clone(),
            wire_type: cd.wire_type.clone(),
            part: cd.part.clone(),
            length: cd.length,
            feedthroughs: Vec::new(),
            description: cd.description.clone(),
            number: cd.number.clone(),
            cable: cd.cable.clone(),
            core: cd.core.clone(),
            harness: assigned.get(&key).cloned().unwrap_or_default(),
            joint: joints.between(prj, a, b).unwrap_or_default(),
            wires: Arc::new([]),
            route_traced: false,
            planned: true,
        });
    }
    out
}

/// The key of the connection between two connection points, the same in either order.
pub fn connection_key(prj: &Project, from: PinRef, to: PinRef) -> ConnectionKey {
    let end = |p: PinRef| (prj.pages[p.page].symbols[p.sym].id, p.pin);
    ConnectionKey::new(end(from), end(to))
}

/// The keys of connections named by the designations of their two connection points (`-S1:13`,
/// as older files and the editor name them): two points of one net of the open netlist where
/// there are such, else the first points of those designations; `None` where a designation names
/// no connection point.
pub fn keys_of(prj: &Project, pairs: &[(String, String)]) -> Vec<Option<ConnectionKey>> {
    if pairs.is_empty() {
        return Vec::new();
    }
    let open = Netlist::build(prj, false);
    // The net of a connection point (`None`: on none) and the point.
    type Point = (Option<usize>, (u64, usize));
    let mut points: HashMap<String, Vec<Point>> = HashMap::new();
    for (page, pg) in prj.pages.iter().enumerate() {
        for (sym, s) in pg.symbols.iter().enumerate() {
            let Some(n) = prj.symbol(&s.sym).map(|d| d.pins.len()) else { continue };
            for pin in 0..n {
                let net = open.pin_net.get(&(s.id, pin)).copied();
                points.entry(pin_designation(prj, PinRef { page, sym, pin })).or_default().push((net, (s.id, pin)));
            }
        }
    }
    pairs
        .iter()
        .map(|(a, b)| {
            let (a, b) = (points.get(a.as_str())?, points.get(b.as_str())?);
            let joined = a.iter().find_map(|x| b.iter().find(|y| x.0.is_some() && x.0 == y.0 && x.1 != y.1).map(|y| (x.1, y.1)));
            let (x, y) = joined.or_else(|| a.first().zip(b.iter().find(|y| y.1 != a[0].1)).map(|(x, y)| (x.1, y.1)))?;
            Some(ConnectionKey::new(x, y))
        })
        .collect()
}

/// The cable wire of each connection `pairs` of a net whose wires belong to several
/// cables, or that runs over a page with *Cable of each connection at its connection
/// points* (`page.cable_per_connection`; a circuit looped from device to device, a cable
/// from one to the next): a wire of a cable at both its connection points, else at its
/// later one, else at its first, none if neither has one. `None` for other nets, nets of
/// one connection and nets whose cable wires end at none of its connection points: all
/// their connections take the first cable of the net.
fn pair_cables<'a>(prj: &Project, net: &Net, wires: &[&'a crate::model::Wire], pairs: &[[PinRef; 2]]) -> Option<Vec<Option<&'a crate::model::Wire>>> {
    let mut cables = wires.iter().filter(|w| !w.cable.is_empty()).map(|w| w.cable.as_str());
    let first = cables.next()?;
    let several = cables.any(|c| c != first);
    if pairs.len() < 2 || !(several || per_connection(prj, net)) {
        return None;
    }
    let at = |p: PinRef| cable_wires_at(prj, net, wires, p);
    let own: Vec<Option<&'a crate::model::Wire>> = pairs
        .iter()
        .map(|pair| {
            let (a, b) = (at(pair[0]), at(pair[1]));
            b.iter().copied().find(|w| a.iter().any(|x| x.cable == w.cable)).or(b.first().copied()).or(a.first().copied())
        })
        .collect();
    own.iter().any(Option::is_some).then_some(own)
}

/// The wires of each pair where every pair of the net is joined by a way of its own: from
/// connection point to connection point without a branch, all on one page. `None` where a
/// way is not clear or two pairs share a wire: their connections share the wires of the net.
fn clear_ways(prj: &Project, net: &Net, wires: &[&crate::model::Wire], pairs: &[[PinRef; 2]]) -> Option<Vec<Vec<(usize, u64)>>> {
    let page = net.wires.first()?.0;
    if pairs.len() < 2 || net.wires.iter().any(|w| w.0 != page) || net.pins.iter().any(|p| p.page != page) {
        return None;
    }
    let points: Vec<P> = net.pins.iter().map(|p| p.world(prj)).collect::<Option<_>>()?;
    let inside = |q: P| wires.iter().any(|w| w.contact_inside(q));
    if points.iter().any(|&q| inside(q)) || wires.iter().any(|w| inside(w.a) || inside(w.b)) {
        return None;
    }
    let mut used: HashSet<u64> = HashSet::new();
    let mut out = Vec::with_capacity(pairs.len());
    for pair in pairs {
        let (from, to) = (pair[0].world(prj)?, pair[1].world(prj)?);
        let way = wires.iter().filter(|w| w.a.same(from) || w.b.same(from)).find_map(|first| {
            let (mut at, mut last, mut way) = (from, *first, Vec::new());
            loop {
                way.push((page, last.id));
                at = if last.a.same(at) { last.b } else { last.a };
                if at.same(to) {
                    return Some(way);
                }
                let mut next = wires.iter().filter(|w| w.id != last.id && (w.a.same(at) || w.b.same(at)));
                let one = next.next()?;
                if next.next().is_some() || points.iter().any(|q| q.same(at)) || way.len() > wires.len() {
                    return None;
                }
                last = *one;
            }
        })?;
        if !way.iter().all(|w| used.insert(w.1)) {
            return None;
        }
        out.push(way);
    }
    Some(out)
}

/// The net runs over a page with *Cable of each connection at its connection points*
/// (`page.cable_per_connection`; a circuit looped from device to device, a cable from
/// one to the next).
fn per_connection(prj: &Project, net: &Net) -> bool {
    net.wires.iter().any(|(pg, _)| prj.pages[*pg].values.cable_per_connection())
}

/// The source end of the connection `net` between its two connection points `pair`
/// (sorted by page, symbol and pin), as [`connections`] orients it: the source its cable
/// names, the first end of a traced route, else the first end in schematic order.
// shortcut: T-junctions on a net of two connection points are not looked at (it has none unless a bridge or crossing sits on it); trace them here if that turns up.
pub fn source_of(prj: &Project, net: &Net, pair: [PinRef; 2]) -> PinRef {
    if let Some(first) = sourced_pairs(prj, net).and_then(|(pairs, _)| pairs.first().copied()) {
        return ends::orient(prj, first, true)[0];
    }
    let traced = net.wires.iter().any(|&(pi, id)| {
        let pg = &prj.pages[pi];
        pg.values.use_drawn_wire_targets() || pg.wires.iter().any(|w| w.id == id && w.explicit_junctions == Some(true))
    });
    if traced {
        return ends::orient(prj, pair, true)[0];
    }
    let chained = chained_pins(prj, net);
    let ordered = if chained.len() == 2 && chained.contains(&pair[1]) && chained.contains(&pair[0]) { [chained[0], chained[1]] } else { pair };
    ends::orient(prj, ordered, false)[0]
}

/// Connections of a net with the cable wire of each (see [`sourced_pairs`]).
type Sourced<'a> = (Vec<[PinRef; 2]>, Vec<Option<&'a crate::model::Wire>>);

/// The connections of a net over a page with *Cable of each connection at its
/// connection points* whose cables name their source and target devices
/// (`cable.source`, `cable.target`, as the installation writes them), with the cable
/// wire of each: a cable from the connection point of its source in the net (of the
/// source's source while the source has none, as a switch has no neutral) to that of
/// its target. The connection points no cable runs to (a device wired on another page,
/// a target whose sources have no connection point in the net) are chained in
/// schematic order first, each connection with the cable at its later connection point.
/// `None` when a cable of the net names none. The cables of the net are those its wires name and
/// those whose core rows carry a connection between two of its connection points (plan 2.29,
/// PR 3b-2: below the funnel, so read from the rows themselves), but for the row of a core a wire
/// names: that wire says where the core runs, the row may be out of date ([`by_core_rows`]).
fn sourced_pairs<'a>(prj: &'a Project, net: &Net) -> Option<Sourced<'a>> {
    if !per_connection(prj, net) {
        return None;
    }
    let wires = crate::wirenum::wires_of(prj, net);
    let ends: HashSet<(u64, usize)> = net.pins.iter().map(|p| (prj.pages[p.page].symbols[p.sym].id, p.pin)).collect();
    let drawn = |cable: &str, core: &str| prj.pages.iter().flat_map(|pg| &pg.wires).any(|w| w.cable == cable && w.core == core);
    let carried = |c: &crate::model::Cable| c.core_rows.iter().any(|r| r.connection.is_some_and(|k| k.ends().iter().all(|e| ends.contains(e))) && !drawn(&c.tag, &r.name));
    let mut tags: Vec<&str> = Vec::new();
    for tag in wires.iter().map(|w| w.cable.as_str()).filter(|t| !t.is_empty()) {
        if !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    for c in &prj.cables {
        if !tags.contains(&c.tag.as_str()) && carried(c) {
            tags.push(c.tag.as_str());
        }
    }
    if tags.is_empty() {
        return None;
    }
    let value = |c: &crate::model::Cable, k: &str| c.own(prj, k).map(|v| v.into_owned());
    let pins = chained_pins(prj, net);
    let pin_of = |tag: &str| pins.iter().copied().find(|p| prj.pages[p.page].symbols[p.sym].tag == tag);
    let (mut pairs, mut own) = (Vec::new(), Vec::new());
    for c in tags {
        let cable = prj.cables.iter().find(|x| x.tag == c)?;
        let (mut from, to) = (value(cable, "cable.source")?, value(cable, "cable.target")?);
        let Some(b) = pin_of(&to) else { continue };
        let mut a = pin_of(&from);
        for _ in 0..prj.cables.len() {
            if a.is_some() {
                break;
            }
            let Some(up) = prj.cables.iter().find(|x| value(x, "cable.target").as_ref() == Some(&from)).and_then(|x| value(x, "cable.source")) else { break };
            from = up;
            a = pin_of(&from);
        }
        let Some(a) = a.filter(|a| *a != b) else { continue };
        pairs.push([a, b]);
        own.push(wires.iter().copied().find(|w| w.cable == c));
    }
    let targets: Vec<PinRef> = pairs.iter().map(|p| p[1]).collect();
    let (rest, shields) = shields_apart(prj, pins.iter().copied().filter(|p| !targets.contains(p)).collect());
    let (mut all, mut cables): (Vec<[PinRef; 2]>, Vec<Option<&'a crate::model::Wire>>) = (Vec::new(), Vec::new());
    for w in rest.windows(2) {
        let (x, y) = (cable_wires_at(prj, net, &wires, w[0]), cable_wires_at(prj, net, &wires, w[1]));
        all.push([w[0], w[1]]);
        cables.push(y.first().or(x.first()).copied());
    }
    cables.extend(shields.iter().map(|_| None));
    all.extend(shields);
    all.extend(pairs);
    cables.extend(own);
    Some((all, cables))
}

/// The wires of a cable in `net` at connection point `p`.
fn cable_wires_at<'a>(prj: &Project, net: &Net, wires: &[&'a crate::model::Wire], p: PinRef) -> Vec<&'a crate::model::Wire> {
    let s = &prj.pages[p.page].symbols[p.sym];
    let Some(q) = prj.symbol(&s.sym).map(|d| d.pin_world(p.pin, s.pos, s.rot, s.mirror)) else { return Vec::new() };
    let on_page: Vec<u64> = net.wires.iter().filter(|(pg, _)| *pg == p.page).map(|(_, id)| *id).collect();
    wires.iter().copied().filter(|w| !w.cable.is_empty() && on_page.contains(&w.id) && (w.a.same(q) || w.b.same(q))).collect()
}

/// The device connection points of a net (`pins`, its [`chained_pins`]) in the order they are chained: schematic
/// order, devices of joined busbar systems across enclosures one after the other,
/// harness connections kept. A net over a page with a cable of each connection keeps
/// the schematic order (the cables run from device to device as drawn).
fn chained_order(prj: &Project, assigned: &HashMap<ConnectionKey, String>, net: &Net, mut pins: Vec<PinRef>, place: &dyn Fn(PinRef) -> Place) -> Vec<PinRef> {
    if per_connection(prj, net) {
        return crate::harness::keep_assigned(prj, assigned, pins);
    }
    let place = |p: &PinRef| place(*p);
    pins.sort_by_key(|p| place(p).0);
    // In an enclosure the devices on a busbar system one after the other, after the
    // first of the others.
    let mut start = 0;
    while start < pins.len() {
        let e = place(&pins[start]).0;
        let end = (start..pins.len()).find(|&j| place(&pins[j]).0 != e).unwrap_or(pins.len());
        let (mut on_bars, others): (Vec<PinRef>, Vec<PinRef>) = pins[start..end].iter().partition(|p| place(p).1.is_some());
        on_bars.sort_by_key(|p| place(p).1);
        let order: Vec<PinRef> = others.iter().take(1).chain(&on_bars).chain(others.iter().skip(1)).copied().collect();
        pins[start..end].copy_from_slice(&order);
        start = end;
    }
    crate::harness::keep_assigned(prj, assigned, pins)
}

/// The chained `pins` without the cable shields, and a connection from each of these to the nearest of the others: a
/// shield is joined to a connection, it passes none on. Shields alone are chained as they are.
fn shields_apart(prj: &Project, pins: Vec<PinRef>) -> (Vec<PinRef>, Vec<[PinRef; 2]>) {
    let (shields, others): (Vec<PinRef>, Vec<PinRef>) = pins.iter().partition(|p| prj.pages[p.page].symbols[p.sym].is_shield_point());
    if shields.is_empty() || others.is_empty() {
        return (pins, Vec::new());
    }
    let away = |a: PinRef, b: PinRef| a.world(prj).zip(b.world(prj)).filter(|_| a.page == b.page).map_or(f32::INFINITY, |(a, b)| (a - b).len());
    let nearest = |s: PinRef| others.iter().copied().min_by(|a, b| away(s, *a).total_cmp(&away(s, *b))).map(|o| [s, o]);
    let joined = shields.into_iter().filter_map(nearest).collect();
    (others, joined)
}

/// Connection points of the devices in a net in schematic order (page, then left to
/// right, top to bottom); potentials and connectors are left out.
pub fn chained_pins(prj: &Project, net: &Net) -> Vec<PinRef> {
    let mut pins: Vec<PinRef> = net
        .pins
        .iter()
        .filter(|p| {
            let s = &prj.pages[p.page].symbols[p.sym];
            prj.symbol(&s.sym).map(|d| s.func(&d).has_tag()).unwrap_or(false)
        })
        .copied()
        .collect();
    let at = |p: &PinRef| {
        let s = &prj.pages[p.page].symbols[p.sym];
        prj.symbol(&s.sym).map(|d| d.pin_world(p.pin, s.pos, s.rot, s.mirror)).unwrap_or(s.pos)
    };
    // On pages with authored connectivity, several pin records can describe one
    // physical attachment. Keep all in the electrical net, without inventing a
    // zero-length wire inside the device.
    pins.sort_by_key(|p| (p.page,p.sym,p.pin));
    let mut attachments = std::collections::HashSet::new();
    pins.retain(|p| attachments.insert((p.page,p.sym,at(p).key())) || !authored_targets(prj,&prj.pages[p.page]));
    pins.sort_by(|a, b| {
        let (qa, qb) = (at(a), at(b));
        a.page.cmp(&b.page).then(qa.x.total_cmp(&qb.x)).then(qa.y.total_cmp(&qb.y))
    });
    pins
}

/// Whether a page states its physical connections instead of leaving them to geometry.
fn authored_targets(prj: &Project, page: &Page) -> bool {
    contacts::enabled(prj,page) || page.values.use_drawn_wire_targets()
}

/// Human readable designation of a pin: `-K1:A1`, `=L1`, `-X1:3`; a terminal's connection
/// point with a designation of its own adds it (`-X1:3:a`).
pub fn pin_designation(prj: &Project, pin: PinRef) -> String {
    let s = &prj.pages[pin.page].symbols[pin.sym];
    pin_text(prj.symbol(&s.sym).as_deref(), s, pin.pin, || prj.terminal_key(s))
}

/// [`pin_designation`] for many connection points of `prj`, with the `keys` of its terminals.
pub fn pin_designation_by(prj: &Project, keys: &crate::model::terminal_blocks::Keys<'_>, pin: PinRef) -> String {
    let s = &prj.pages[pin.page].symbols[pin.sym];
    pin_text(prj.symbol(&s.sym).as_deref(), s, pin.pin, || keys.key(s))
}

/// [`pin_designation`] of connection point `pin` of the symbol `s`, drawn as `def`; `key` gives the key of a terminal
/// ([`Project::terminal_key`], which goes through all symbols for one on the block of another).
pub fn pin_text(def: Option<&SymbolDef>, s: &SymbolInst, pin: usize, key: impl FnOnce() -> String) -> String {
    let Some(def) = def else { return "?".into() };
    match def.func {
        Func::Potential => format!("={}", s.label),
        Func::Interruption => format!("»{}", s.label),
        Func::Terminal => match s.pins.get(pin).filter(|d| !d.is_empty()) {
            Some(d) => format!("{}:{}:{}", s.tag, key(), d),
            None => format!("{}:{}", s.tag, key()),
        },
        Func::Plug(_) => format!("{}:{}", s.tag, s.label),
        Func::Plc if def.plc_channel.is_none() && def.plc_channels.is_empty() => format!("{}:{}", s.tag, s.label),
        _ => {
            let pl = s.pins.get(pin).map(String::as_str).unwrap_or("");
            if pl.is_empty() {
                s.tag.clone()
            } else {
                format!("{}:{}", s.tag, pl)
            }
        }
    }
}
