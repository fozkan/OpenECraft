//! The flow in the pipes of a page: which way a pipe flows, from the ports its two sides lead to, and
//! how a symbol put onto the pipe is turned to follow it.

use crate::fluid::{port_kind, PortKind};
use crate::geom::{p, P, GRID};
use crate::model::*;
use crate::symbols::SymbolDef;
use crate::symlib::Symbols;

/// Points closer than this touch.
const TOUCH: f32 = 0.01;

/// What the medium does at a port, seen from the symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Port {
    In,
    Out,
    /// Flows through to the other port of the symbol, either way.
    Through,
    /// Says nothing of the direction: a cylinder, a tank, a gauge.
    Open,
}

fn port(def: &SymbolDef, i: usize) -> Port {
    let label = |i: usize| def.pins[i].label.trim();
    let single = def.pins.len() == 1;
    let pump = def.pins.len() == 2 && matches!((label(0), label(1)), ("S", "P") | ("P", "S"));
    let set = def.fluid_ports.get(&i).copied();
    if pump && set.is_none() {
        return if label(i) == "S" { Port::In } else { Port::Out };
    }
    match set.unwrap_or_else(|| port_kind(def, def.pins[i].label)) {
        PortKind::Supply => Port::Out,
        PortKind::Suction => Port::In,
        // The supply port of a valve; the one of an accumulator takes and gives.
        PortKind::Pressure if !single => Port::In,
        PortKind::Exhaust | PortKind::Return | PortKind::Leakage if !single => Port::Out,
        PortKind::Exhaust => Port::In,
        PortKind::Passage if def.pins.len() == 2 => match (matches!(def.key, "fl_check" | "pid_check_valve"), i) {
            (true, 0) => Port::In,
            (true, _) => Port::Out,
            _ => Port::Through,
        },
        _ => Port::Open,
    }
}

/// The inlet and the outlet of a symbol a pipe runs through: by its ports, else its first
/// connection point and its second one.
fn through(def: &SymbolDef) -> Option<(usize, usize)> {
    if !def.is_fluid() || def.pins.len() != 2 {
        return None;
    }
    match (port(def, 0), port(def, 1)) {
        (Port::In, Port::Out) | (Port::Through, Port::Through) => Some((0, 1)),
        (Port::Out, Port::In) => Some((1, 0)),
        _ => None,
    }
}

fn dot(a: P, b: P) -> f32 {
    a.x * b.x + a.y * b.y
}

/// The points of the straight wire `w` the inlet and the outlet of `s` belong to, when `s` lies
/// along it with one of them within `reach` of it. The other may lie one grid step beside it, as
/// the outlet of a centrifugal pump does.
pub(crate) fn fit(def: &SymbolDef, s: &SymbolInst, w: &Wire, reach: f32) -> Option<(P, P)> {
    let (inlet, outlet) = through(def)?;
    let d = w.b - w.a;
    let len = d.len();
    if w.bend.is_some() || len < TOUCH || (d.x.abs() > TOUCH && d.y.abs() > TOUCH) {
        return None;
    }
    let dir = p(d.x / len, d.y / len);
    let at = |i: usize| def.pin_world(i, s.pos, s.rot, s.mirror);
    let foot = |q: P| {
        let t = dot(q - w.a, dir);
        let f = w.a + p(dir.x * t, dir.y * t);
        (-reach..=len + reach).contains(&t).then_some((f, f.dist(q)))
    };
    let ((i, i_off), (o, o_off)) = (foot(at(inlet))?, foot(at(outlet))?);
    if i_off.min(o_off) > reach || i_off.max(o_off) > GRID + reach {
        return None;
    }
    // Both lead out of the symbol along the wire: they lie at its ends, whose bounds have a margin.
    let b = s.bounds(def);
    let (c, half) = (b.center(), p(b.max.x - b.min.x, b.max.y - b.min.y));
    let half = (half.x * dir.x.abs() + half.y * dir.y.abs()) / 2.0;
    let (from, to) = (dot(i - c, dir), dot(o - c, dir));
    (from * to < 0.0 && from.abs().min(to.abs()) > half - GRID / 2.0).then_some((i, o))
}

/// The ports the part of the pipe work reached from `start` leads to, without the wire `skip`:
/// whether one gives and whether one takes. Symbols that let the medium through are followed.
fn ends(symbols: &Symbols, page: &Page, skip: u64, start: Vec<P>) -> (bool, bool) {
    let (mut gives, mut takes) = (false, false);
    let mut seen: Vec<P> = Vec::new();
    let mut open = start;
    while let Some(q) = open.pop() {
        if seen.iter().any(|s| s.same(q)) {
            continue;
        }
        seen.push(q);
        for w in page.wires.iter().filter(|w| w.id != skip && (w.a.same(q) || w.b.same(q) || w.contact_inside(q))) {
            open.extend([w.a, w.b]);
            open.extend(page.wires.iter().filter(|o| o.id != skip).flat_map(|o| [o.a, o.b]).filter(|e| w.contact_inside(*e)));
        }
        for s in &page.symbols {
            let Some(def) = symbols.get(&s.sym).filter(|d| d.is_fluid()) else { continue };
            let at = |i: usize| def.pin_world(i, s.pos, s.rot, s.mirror);
            for i in (0..def.pins.len()).filter(|&i| at(i).same(q)) {
                match port(&def, i) {
                    Port::Out => gives = true,
                    Port::In => takes = true,
                    Port::Through => open.push(at(1 - i)),
                    Port::Open => {}
                }
            }
        }
    }
    (gives, takes)
}

/// The way the pipe `w` flows at `at`, as a unit vector. It comes from where a port gives (a pump,
/// a supply, a check valve) and goes to where one takes; `None` where the page does not tell.
pub fn direction(symbols: &Symbols, page: &Page, w: &Wire, at: P) -> Option<P> {
    let len = w.a.dist(w.b);
    let side = |end: P| {
        // What joins the pipe between its end and the point belongs to that side.
        let on = |q: &P| w.contact_inside(*q) && end.dist(*q) < end.dist(at);
        let mut start: Vec<P> = page.wires.iter().filter(|o| o.id != w.id).flat_map(|o| [o.a, o.b]).filter(on).collect();
        for s in &page.symbols {
            if let Some(def) = symbols.get(&s.sym).filter(|d| d.is_fluid()) {
                start.extend((0..def.pins.len()).map(|i| def.pin_world(i, s.pos, s.rot, s.mirror)).filter(on));
            }
        }
        start.push(end);
        ends(symbols, page, w.id, start)
    };
    let ((a_gives, a_takes), (b_gives, b_takes)) = (side(w.a), side(w.b));
    let forward = match (a_gives, b_gives) {
        (true, false) => true,
        (false, true) => false,
        (true, true) => return None,
        (false, false) if a_takes != b_takes => b_takes,
        (false, false) => return None,
    };
    let d = if forward { w.b - w.a } else { w.a - w.b };
    Some(p(d.x / len, d.y / len))
}

/// The rotation of `s` that lets it lie in the pipe it is put onto, its inlet where the flow comes
/// from: the nearest one from its own on. Where the page does not tell the flow, a symbol that lies
/// along the pipe stays as it is. `None` off every pipe and for a symbol no pipe runs through.
/// `reach`: how far from the pipe it may be.
pub fn rotation(symbols: &Symbols, page: &Page, def: &SymbolDef, s: &SymbolInst, reach: f32) -> Option<u8> {
    through(def)?;
    let turned = |k: u8| SymbolInst { rot: (s.rot + k) % 4, ..s.clone() };
    let found = (0..4).map(turned).find_map(|t| page.wires.iter().find(|w| fit(def, &t, w, reach).is_some()))?;
    let flow = direction(symbols, page, found, s.pos);
    (0..4).map(turned).find(|t| fit(def, t, found, reach).is_some_and(|(i, o)| flow.is_none_or(|f| dot(o - i, f) > 0.0))).map(|t| t.rot)
}

#[cfg(test)]
mod tests;
