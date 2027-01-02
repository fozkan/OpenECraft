//! Placing aids: symbols placed in a row at one spacing, and the rule that refuses a symbol on the
//! insertion point or the connection points of another one.

use crate::geom::{p, P, GRID, R};
use crate::model::*;
use crate::{device_boxes, ops, routing};
use crate::symbols::{Func, SymbolDef, DEVICE_BOX};
use openecraft_i18n::{tr, tr_fmt};

/// The spacing of the connection points of the shipped symbols with several poles.
const POLE: f32 = 2.0 * GRID;

/// The spacing of copies of `inst` in a row, `down` the page or across it: as wide as the symbol,
/// in steps of the pole spacing, so that a row of terminals meets the poles of a device. A symbol
/// with a tag of its own beside it has room for it, and copies in line keep room for the wire
/// between them.
pub fn pitch(def: &SymbolDef, inst: &SymbolInst, down: bool) -> f32 {
    let b = inst.bounds(def);
    let size = if down { b.max.y - b.min.y } else { b.max.x - b.min.x };
    let least = if matches!(def.func, Func::Terminal | Func::Plug(_)) { POLE } else { 2.0 * POLE };
    // The bounds of a symbol have a margin of 0.5 mm.
    let pitch = ((size - 1.01) / POLE).ceil().max(1.0) * POLE;
    let step = if down { p(0.0, pitch) } else { p(pitch, 0.0) };
    let pins: Vec<P> = (0..def.pins.len()).map(|i| def.pin_world(i, inst.pos, inst.rot, inst.mirror)).collect();
    let meet = pins.iter().any(|a| pins.iter().any(|b| b.same(*a + step)));
    (if meet { pitch + POLE } else { pitch }).max(least)
}

/// The insertion points of the row a drag from `inst` to `to` places: along the axis of the drag,
/// as far as the pointer went and the copies stay inside `area`. The first one is always there.
pub fn row(def: &SymbolDef, inst: &SymbolInst, to: P, area: R) -> Vec<P> {
    let d = to - inst.pos;
    let down = d.y.abs() > d.x.abs();
    let (pitch, along) = (pitch(def, inst, down), if down { d.y } else { d.x });
    let step = if down { p(0.0, pitch.copysign(along)) } else { p(pitch.copysign(along), 0.0) };
    let count = ((along.abs() + 0.01) / pitch) as usize;
    let at = |i: usize| inst.pos + p(step.x * i as f32, step.y * i as f32);
    let on_page = |q: &P| area.contains_rect(&SymbolInst { pos: *q, ..inst.clone() }.bounds(def));
    std::iter::once(inst.pos).chain((1..=count).map(at).take_while(on_page)).collect()
}

/// The tag the next symbol of a row, placed at `pos`, has to take: that of the `first` one, whose
/// strip or device it belongs to. `None` when it finds its own: a device, a PLC card or a channel
/// (the card may be full), a connection point or PLC point in a device box, and without a tag `given` what the
/// search direction finds.
pub fn next_tag(prj: &Project, page: usize, def: &SymbolDef, pos: P, first: &str, given: bool) -> Option<String> {
    let own = match def.func {
        Func::Main { .. } => true,
        Func::Plc => def.plc_channel.is_some() || !def.plc_channels.is_empty() || !given && device_boxes::tag_at(prj, page, pos).is_some(),
        Func::Connection if !given => device_boxes::tag_at(prj, page, pos).is_some(),
        _ => false,
    };
    let adopts = || !given && ops::adopted_tag(prj, page, def, pos, ops::SearchMode::of(prj, &ops::symbol_preview(prj, def))).flatten().is_some();
    (!first.is_empty() && !own && !adopts()).then(|| first.to_string())
}

/// Why the symbols `new` cannot be placed on page `page`: one of them would have its insertion point
/// on that of a symbol there, or a connection point on one that leads the same way. Points that
/// face each other connect their symbols and are no obstacle. Only placing asks this: what is drawn,
/// pasted or imported so stays valid.
pub fn overlap(prj: &Project, page: usize, new: &[SymbolInst]) -> Option<String> {
    let symbols = prj.symbol_table();
    let there: Vec<_> = prj.pages[page]
        .symbols
        .iter()
        .filter_map(|s| Some((s, symbols.get(&s.sym).filter(|d| d.func != Func::Graphic && d.key != DEVICE_BOX)?)))
        .map(|(s, d)| (s, routing::pins_of(&d, s), d))
        .collect();
    let name = |s: &SymbolInst, d: &SymbolDef| if s.tag.is_empty() { tr(d.name).to_string() } else { s.tag.clone() };
    for n in new {
        let Some(def) = symbols.get(&n.sym).filter(|d| d.func != Func::Graphic && d.key != DEVICE_BOX) else { continue };
        let pins = routing::pins_of(&def, n);
        for (s, taken, d) in &there {
            if s.pos.same(n.pos) {
                return Some(tr_fmt!("Nothing placed: {} has its insertion point at {} / {} mm already", name(s, d), n.pos.x, n.pos.y));
            }
            if let Some((q, _)) = pins.iter().find(|(q, dir)| taken.iter().any(|(o, to)| o.same(*q) && to == dir)) {
                return Some(tr_fmt!("Nothing placed: {} has a connection point that leads the same way at {} / {} mm already", name(s, d), q.x, q.y));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests;
