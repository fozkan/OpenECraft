//! Whether a report that shows where things are drawn only as a page reference (page, column, row) gives the same table
//! for two states of the pages, told from the pages that differ ([`pages_read_alike`]). The answer is cautious: whatever
//! is not known to be read alike counts as changed.

use super::{authored_targets, Netlist, PinRef};
use crate::device_boxes;
use crate::frame;
use crate::geom::P;
use crate::model::{ConnDef, Page, PageList, Project, SymbolInst, Wire};
use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

/// Whether the pages of `prj` read like `was`: each page is the same, or on it only symbols with a tag were moved, with
/// the wires at them, and
///
/// - every moved symbol has the path function text, the page reference, the column, the regions, the structure boxes and the device boxes it had;
/// - on the page the same connection points, wires and junctions touch each other;
/// - the connection points of its nets follow each other in the same order ([`super::chained_pins`]);
/// - no net with a moved wire has two definition points on the page (the one nearer the source gives the number).
///
/// `open` is the netlist of `prj` with the terminal sides apart, `prj` the project of both states but for the pages: a
/// report that reads nets or anything else of the project compares those beside this.
pub fn pages_read_alike(prj: &Project, open: &Netlist, was: &PageList) -> bool {
    let (old, new) = (was.as_arcs(), prj.pages.as_arcs());
    old.len() == new.len() && frame::with_column_offsets(prj, || old.iter().zip(new).enumerate().all(|(page, (a, b))| Arc::ptr_eq(a, b) || page_reads_alike(prj, open, page, a)))
}

/// [`pages_read_alike`] for the page `page` of `prj`, which was `was`.
fn page_reads_alike(prj: &Project, open: &Netlist, page: usize, was: &Page) -> bool {
    let now = &prj.pages[page];
    if was.symbols.len() != now.symbols.len() || was.wires.len() != now.wires.len() || was.conn_defs.len() != now.conn_defs.len() {
        return false;
    }
    let mut moved = HashSet::new();
    for (i, (a, b)) in was.symbols.iter().zip(&now.symbols).enumerate().filter(|(_, (a, b))| a != b) {
        if !same_but_place(prj, a, b) || !same_place(prj, page, a.pos, b.pos) || path_text(prj, page, a) != path_text(prj, page, b) {
            return false;
        }
        moved.insert(i);
    }
    let mut wires = HashSet::new();
    for (i, (a, b)) in was.wires.iter().zip(&now.wires).enumerate().filter(|(_, (a, b))| a != b) {
        if (Wire { a: b.a, b: b.b, bend: b.bend, ..a.clone() }) != *b {
            return false;
        }
        wires.insert(i);
    }
    // The wires with another way or another place of a definition point.
    let mut lines: BTreeSet<u64> = wires.iter().map(|&i| now.wires[i].id).collect();
    for (a, b) in was.conn_defs.iter().zip(&now.conn_defs).filter(|(a, b)| a != b) {
        if b.line == 0 || (ConnDef { pos: b.pos, t: b.t, ..a.clone() }) != *b {
            return false;
        }
        lines.insert(b.line);
    }
    // Everything else of the page is the same.
    let mut rest = was.clone();
    (rest.symbols, rest.wires, rest.conn_defs) = (now.symbols.clone(), now.wires.clone(), now.conn_defs.clone());
    if rest != *now {
        return false;
    }
    if moved.is_empty() && lines.is_empty() {
        return true;
    }
    // Where the drawn way gives the connections, places say more than what touches.
    if authored_targets(prj, now) {
        return false;
    }
    let points = Points::new(prj, was, now, &moved);
    points.touch_alike(was, now, &wires) && points.ordered_alike(open, page, now) && numbered_alike(open, now, &lines)
}

/// `b` is `a` at another place, a symbol whose place is read only as this module compares it: one with a tag, but no
/// device box (what it holds goes with it) and no cable.
fn same_but_place(prj: &Project, a: &SymbolInst, b: &SymbolInst) -> bool {
    !device_boxes::is_box(a)
        && !a.is_cable_symbol()
        && prj.symbol(&a.sym).is_some_and(|d| d.func.has_tag() && a.func(&d).has_tag())
        && (SymbolInst { pos: b.pos, ..a.clone() }) == *b
}

/// The path function text the symbol takes where it is.
fn path_text(prj: &Project, page: usize, s: &SymbolInst) -> Option<u64> {
    crate::text::path_text_of(prj, page, s, s.pos).map(|t| t.id)
}

/// Whether a symbol at `a` on the page `page` is shown at the same place as one at `b`, and takes its structure from the
/// same things.
fn same_place(prj: &Project, page: usize, a: P, b: P) -> bool {
    let (pg, frame) = (&prj.pages[page], frame::page_frame(prj, page));
    let regions = |q: P| pg.regions_at(q).into_iter().map(|r| r.id).collect::<Vec<u64>>();
    frame.column_index(a) == frame.column_index(b)
        && frame::column_at(prj, page, a) == frame::column_at(prj, page, b)
        && frame::reference(prj, page, a) == frame::reference(prj, page, b)
        && regions(a) == regions(b)
        && pg.structure_boxes.iter().all(|x| x.contains(a) == x.contains(b))
        && pg.symbols.iter().filter(|s| device_boxes::is_box(s)).all(|s| device_boxes::holds(prj, s, a) == device_boxes::holds(prj, s, b))
}

/// Where `q` touches the wire: at its ends or between them.
fn touch(w: &Wire, q: P) -> (bool, bool, bool) {
    (w.a.same(q), w.b.same(q), w.contact_inside(q))
}

/// A connection point of a page before and after.
struct Point {
    symbol: usize,
    id: u64,
    pin: usize,
    was: P,
    now: P,
    /// Its symbol was moved.
    moved: bool,
}

struct Points(Vec<Point>);

impl Points {
    fn new(prj: &Project, was: &Page, now: &Page, moved: &HashSet<usize>) -> Points {
        let table = prj.symbol_table();
        let mut all = Vec::new();
        for (symbol, (a, b)) in was.symbols.iter().zip(&now.symbols).enumerate() {
            let Some(def) = table.get(&b.sym) else { continue };
            let at = |s: &SymbolInst, pin| def.pin_world(pin, s.pos, s.rot, s.mirror);
            all.extend((0..def.pins.len()).map(|pin| Point { symbol, id: b.id, pin, was: at(a, pin), now: at(b, pin), moved: moved.contains(&symbol) }));
        }
        Points(all)
    }

    /// What touches on the page touched before, the same way. `wires`: those with another way.
    fn touch_alike(&self, was: &Page, now: &Page, wires: &HashSet<usize>) -> bool {
        let changed = |i: usize| wires.contains(&i);
        let lines = || was.wires.iter().zip(&now.wires).enumerate();
        self.0.iter().all(|p| lines().filter(|(i, _)| p.moved || changed(*i)).all(|(_, (a, b))| touch(a, p.was) == touch(b, p.now)))
            && self.0.iter().filter(|p| p.moved).all(|p| self.0.iter().all(|o| p.was.same(o.was) == p.now.same(o.now)))
            && lines().all(|(i, (a, b))| {
                let ends = |(k, (c, d)): (usize, (&Wire, &Wire))| (!changed(i) && !changed(k)) || (touch(c, a.a) == touch(d, b.a) && touch(c, a.b) == touch(d, b.b));
                lines().all(ends)
            })
            // The junctions stayed, or the page is another.
            && lines().filter(|(i, _)| changed(*i)).all(|(_, (a, b))| now.junctions.iter().all(|j| touch(a, j.pos) == touch(b, j.pos)))
    }

    /// The connection points on the page of every net with a moved one follow each other as before.
    fn ordered_alike(&self, open: &Netlist, page: usize, now: &Page) -> bool {
        let ids: HashSet<u64> = now.symbols.iter().map(|s| s.id).collect();
        if ids.len() != now.symbols.len() {
            // Found by the id below (old files).
            return false;
        }
        let nets: BTreeSet<usize> = self.0.iter().filter(|p| p.moved).filter_map(|p| open.pin_net.get(&(p.id, p.pin)).copied()).collect();
        nets.into_iter().all(|net| {
            let on: HashSet<PinRef> = open.nets[net].pins.iter().copied().filter(|p| p.page == page).collect();
            // In the order of the symbols and their pins, so that a stable sort keeps it for those at one place.
            let points: Vec<&Point> = self.0.iter().filter(|p| on.contains(&PinRef { page, sym: p.symbol, pin: p.pin })).collect();
            let order = |at: fn(&Point) -> P| {
                let mut v: Vec<usize> = (0..points.len()).collect();
                v.sort_by(|&a, &b| at(points[a]).x.total_cmp(&at(points[b]).x).then(at(points[a]).y.total_cmp(&at(points[b]).y)));
                v
            };
            order(|p| p.was) == order(|p| p.now)
        })
    }
}

/// No net of one of the wires `lines` has two definition points placed by hand on the page.
fn numbered_alike(open: &Netlist, now: &Page, lines: &BTreeSet<u64>) -> bool {
    let nets: BTreeSet<usize> = lines.iter().filter_map(|id| open.wire_net.get(id).copied()).collect();
    let mut seen = HashSet::new();
    now.conn_defs.iter().filter(|c| !c.hidden).filter_map(|c| open.wire_net.get(&c.line)).filter(|net| nets.contains(*net)).all(|net| seen.insert(*net))
}
