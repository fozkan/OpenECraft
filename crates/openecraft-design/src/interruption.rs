//! The types of the interruption point: how an incoming and an outgoing one are drawn, and how a placed one changes.

use crate::geom::{p, P};
use crate::model::{Project, SymbolInst, TextSide};
use crate::properties;
use crate::references::{chain_direction, direction_value, DIRECTION_PROPERTY};
use crate::symbols::{Prim, SymbolDef};

/// The shipped symbol of an interruption point.
pub const POINT: &str = "intr";

/// The shipped interruption point as its type draws it, with a filled arrow in the direction of
/// flow: an incoming one points to its conductor, an outgoing one away from it.
pub fn point_def(outgoing: bool) -> Option<&'static SymbolDef> {
    static TYPES: std::sync::OnceLock<Option<[SymbolDef; 2]>> = std::sync::OnceLock::new();
    let types = TYPES.get_or_init(|| {
        let shipped = crate::symbols::builtin(POINT)?;
        Some([false, true].map(|outgoing| {
            let (tip, back) = if outgoing { (ARROW.0, 0.0) } else { (0.0, ARROW.0) };
            let half = ARROW.1 / 2.0;
            let mut def = shipped.clone();
            def.prims.retain(|prim| matches!(prim, Prim::Field { .. }));
            def.prims.push(Prim::Poly { pts: vec![p(-half, back), p(0.0, tip), p(half, back)], closed: true, fill: true, color: None, width: 0.0, dashed: Default::default(), paint: Default::default() });
            if !outgoing {
                def.prims.push(Prim::Line { a: p(0.0, ARROW.0), b: p(0.0, ARROW.0 + ARROW_TAIL), dashed: Default::default(), color: None, width: 0.0 });
            }
            def.bounds = crate::symbols::bounds_of(&def.prims, def.pins.iter().map(|pin| pin.pos));
            def
        }))
    });
    types.as_ref().map(|types| &types[usize::from(outgoing)])
}

/// Length and width of the filled arrow, and the line behind that of an incoming point, in mm.
const ARROW: (f32, f32) = (2.6, 1.9);
const ARROW_TAIL: f32 = 1.3;

/// The definition a placed symbol is drawn with: that of its type for the shipped interruption point.
pub fn drawn_def<'a>(prj: &Project, def: &'a SymbolDef, symbol: &SymbolInst) -> &'a SymbolDef {
    if def.key != POINT {
        return def;
    }
    chain_direction(prj, symbol).and_then(point_def).unwrap_or(def)
}

/// The side of the texts of a point with a type: behind the arrow, away from the conductor.
/// A vertical point keeps them beside its arrow.
pub fn point_side(rot: u8, mirror: bool) -> TextSide {
    let away = p(0.0, 1.0).transform(rot, mirror);
    match away.x {
        x if x > 0.5 => TextSide::Right,
        x if x < -0.5 => TextSide::Left,
        _ => TextSide::Auto,
    }
}

/// Makes the interruption point `id` of a page incoming (`Some(false)`), outgoing (`Some(true)`) or, without a
/// type, as its arrow says. The connection point stays. The shipped symbol lies on the side without a wire;
/// without any wire its arrow keeps pointing where it did.
pub fn set_direction(prj: &mut Project, page: usize, id: u64, direction: Option<bool>) {
    let Some(i) = prj.pages[page].symbols.iter().position(|s| s.id == id) else { return };
    let before = chain_direction(prj, &prj.pages[page].symbols[i]);
    if before == direction {
        return;
    }
    let value = direction.map_or("", direction_value);
    properties::put(prj, &properties::Object::Function(id), DIRECTION_PROPERTY, value);
    let page = &mut prj.pages[page];
    if page.symbols[i].sym != POINT {
        return;
    }
    let s = &page.symbols[i];
    let away = p(0.0, 1.0).transform(s.rot, s.mirror);
    let wired = |dir: P| {
        page.wires.iter().any(|w| {
            let end = if w.a.same(s.pos) { w.b } else if w.b.same(s.pos) { w.a } else { return false };
            let v = end - s.pos;
            v.x * dir.x + v.y * dir.y > 0.0
        })
    };
    let turns = match (wired(away), wired(away * -1.0)) {
        (false, false) => before.unwrap_or(true) != direction.unwrap_or(true),
        (over, free) => over && !free,
    };
    let s = &mut page.symbols[i];
    let automatic = s.label_place.is_none() && s.xref_place.is_none() && !s.text_along
        && s.text_side == if before.is_some() { point_side(s.rot, s.mirror) } else { TextSide::Auto };
    if turns {
        s.rot = (s.rot + 2) % 4;
    }
    if automatic {
        s.set_text_side(if direction.is_some() { point_side(s.rot, s.mirror) } else { TextSide::Auto });
    }
}

#[cfg(test)]
mod tests;
