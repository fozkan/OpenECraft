//! Shared cable label layout, hit areas and deliberate page-local alignment.

use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct CoreLabel {
    pub wire: u64,
    pub which: CoreText,
    pub text: String,
    pub pos: P,
    pub anchor: Anchor,
    pub v: VAnchor,
    pub bounds: R,
    /// Relative to the original annotation position, including automatic clearance.
    pub offset: P,
    pub conflict: bool,
}

fn bounds(text: &str, q: P, anchor: Anchor, v: VAnchor) -> R {
    let wd = text::annotation_width(text, SMALL_SIZE).max(SMALL_SIZE);
    let x = match anchor { Anchor::Left => q.x, Anchor::Center => q.x - wd / 2., Anchor::Right => q.x - wd };
    let y = match v { VAnchor::Top => q.y, VAnchor::Middle => q.y - SMALL_SIZE * 0.6, VAnchor::Bottom => q.y - SMALL_SIZE * 1.2 };
    R::from_points(p(x, y), p(x + wd, y + SMALL_SIZE * 1.2))
}

fn obstacles(prj: &Project, idx: &Index, pi: usize) -> Vec<R> {
    let page = &prj.pages[pi];
    let mut result: Vec<R> = page.symbols.iter().filter_map(|s| prj.symbol(&s.sym).map(|d| s.bounds(&d))).collect();
    for s in &page.symbols {
        let def = prj.symbol(&s.sym);
        result.extend(props_bounds(prj, pi, s, def.as_deref()));
        if let Some(def) = def {
            result.extend(tag_block_bounds(prj, idx, pi, &def, s));
            result.extend(pin_label_places(prj, idx, pi, &def, s).into_iter().map(|l| l.bounds));
        }
    }
    result.extend(page.texts.iter().map(|t| text_bounds(prj, pi, t)));
    result.extend(page.conn_defs.iter().filter(|c| !c.hidden && c.planned().is_none()).map(|c| R::from_points(c.pos, c.pos).expand(1.)));
    result
}

fn blocked(page: &Page, r: R, occupied: &[R]) -> bool {
    let r = r.expand(0.25);
    occupied.iter().any(|o| r.overlaps(o))
        || page.wires.iter().any(|w| w.sheet_segments().any(|(a,b)| r.expand(WIRE_W * 0.5).crosses(a,b)))
        || page.cable_defs.iter().any(|d| r.expand(SYMBOL_W * 0.5).crosses(d.a, d.b))
}

fn base(prj: &Project, page: &Page, (w, cable, core): (&Wire, &str, &str), tagged: bool, which: CoreText) -> Option<CoreLabel> {
    let text = match which { CoreText::Core => core.to_string(), CoreText::Cable if tagged => prj.structures.notation.show(&structure::relative(page, cable)), _ => String::new() };
    if cable.is_empty() || w.hide_labels || text.is_empty() { return None; }
    let (pos, anchor, v) = wire_text_place(w, crate::cabledef::core_position(page, w, cable), which == CoreText::Core);
    Some(CoreLabel { wire: w.id, which, bounds: bounds(&text, pos, anchor, v), text, pos, anchor, v, offset: P::default(), conflict: false })
}

fn shifted(mut label: CoreLabel, delta: P) -> CoreLabel {
    label.pos = label.pos + delta;
    label.offset = label.offset + delta;
    label.bounds = R::from_points(label.bounds.min + delta, label.bounds.max + delta);
    label
}

fn column_bounds(mut label: CoreLabel, width: f32) -> CoreLabel {
    let x = match label.anchor { Anchor::Left => label.pos.x, Anchor::Center => label.pos.x - width / 2., Anchor::Right => label.pos.x - width };
    label.bounds.min.x = x;
    label.bounds.max.x = x + width;
    label
}

fn actual_bounds(mut label: CoreLabel) -> CoreLabel {
    label.bounds = bounds(&label.text, label.pos, label.anchor, label.v);
    label
}

#[allow(clippy::too_many_arguments)]
fn place(page: &Page, (w, cable): (&Wire, &str), label: CoreLabel, definition: Option<&CableDef>, before: bool, gap: f32, occupied: &[R], alternate: bool, steps: usize) -> CoreLabel {
    let Some(def) = definition.or_else(|| page.cable_defs.iter().find(|d| d.cable == cable && crate::cabledef::wire_crossing(w, d.a, d.b).is_some())) else { return label; };
    let Some((_, t)) = crate::cabledef::wire_crossing(w, def.a, def.b) else { return label; };
    let cross = w.point_at(t);
    let horizontal = (def.b.x - def.a.x).abs() >= (def.b.y - def.a.y).abs();
    let mut fallback = None;
    for side in [before, !before].into_iter().take(if alternate { 2 } else { 1 }) {
        for step in 0..steps {
            let clearance = gap + SYMBOL_W * 0.5 + step as f32 * 2.;
            let r = label.bounds;
            let delta = if horizontal {
                p(0., if side { cross.y - clearance - r.max.y } else { cross.y + clearance - r.min.y })
            } else {
                p(if side { cross.x - clearance - r.max.x } else { cross.x + clearance - r.min.x }, 0.)
            };
            let mut candidate = shifted(label.clone(), delta);
            candidate.conflict = blocked(page, candidate.bounds, occupied);
            if !candidate.conflict { return candidate; }
            if fallback.is_none() { fallback = Some(candidate); }
        }
    }
    fallback.unwrap_or(label)
}

/// The cable and core shown on wire `w` of page `pi` (its core label, its place in the cables
/// pane): its own cable while it names one, with the core its connections read ([`netlist::wire_cores`])
/// on that cable (a row moved by `assign_core`), else its own; a wire without a cable shows what its
/// connections read where a definition line of that cable crosses it; a plain wire of a cabled
/// connection shows none.
// shortcut: the own cable wins while the writers still set it (plan 2.29 PR 3b-2): the cable of
// a wire its connections read can differ where pairing picks another cable's wire (a PE wire
// shared by two cables); drop it when the writers no longer do.
pub fn shown_core<'a>(page: &Page, pi: usize, cores: &netlist::WireCores<'a>, w: &'a Wire) -> (&'a str, &'a str) {
    if !w.cable.is_empty() {
        return match cores.get(&(pi, w.id)) {
            Some(&(cable, core)) if w.cable == cable => (cable, core),
            _ => (&w.cable, &w.core),
        };
    }
    let Some(&(cable, core)) = cores.get(&(pi, w.id)) else { return ("", "") };
    let crossed = page.cable_defs.iter().any(|d| d.cable == cable && crate::cabledef::wire_crossing(w, d.a, d.b).is_some());
    if crossed { (cable, core) } else { ("", "") }
}

/// The wires of each cable by tag (page index, wire id, core) as they show it ([`shown_core`]), in
/// page and wire order.
pub fn cable_wires(prj: &Project, connections: &[netlist::Connection]) -> std::collections::BTreeMap<String, Vec<(usize, u64, String)>> {
    let cores = netlist::wire_cores(connections);
    let mut out: std::collections::BTreeMap<String, Vec<_>> = Default::default();
    for (pi, pg) in prj.pages.iter().enumerate() {
        for w in &pg.wires {
            let (cable, core) = shown_core(pg, pi, &cores, w);
            if !cable.is_empty() {
                out.entry(cable.to_string()).or_default().push((pi, w.id, core.to_string()));
            }
        }
    }
    out
}

/// The cores of the wires of page `pi` as their connections read them from the core rows
/// ([`netlist::cored_on_page`]): for callers without an analysis.
pub fn page_cores(prj: &Project, pi: usize) -> Vec<netlist::Connection> {
    netlist::cored_on_page(prj, &netlist::Netlist::build(prj, true), &netlist::Netlist::build(prj, false), pi)
}

/// Stable deterministic layout. Manual offsets keep their original meaning.
pub fn core_labels(prj: &Project, pi: usize) -> Vec<CoreLabel> {
    core_labels_with_index(prj, &Index::build(prj), &netlist::wire_cores(&page_cores(prj, pi)), pi)
}

/// Reuse the caller's project index, including for every page of an export; `cores` are those of
/// the wires ([`netlist::wire_cores`]).
pub fn core_labels_with_index(prj: &Project, idx: &Index, cores: &netlist::WireCores, pi: usize) -> Vec<CoreLabel> {
    if cabled_wires(&prj.pages[pi], pi, cores).is_empty() { return Vec::new(); }
    layout(prj, pi, cores, obstacles(prj, idx, pi))
}

fn layout(prj: &Project, pi: usize, cores: &netlist::WireCores, mut occupied: Vec<R>) -> Vec<CoreLabel> {
    let page = &prj.pages[pi];
    let mut labels = Vec::new();
    let mut automatic = Vec::new();
    for (w, cable, core, tagged) in cabled_wires(page, pi, cores) {
        for which in [CoreText::Cable, CoreText::Core] {
            let Some(label) = base(prj, page, (w, cable, core), tagged, which) else { continue };
            if let Some(offset) = which.offset(w) {
                let mut label = shifted(label, offset);
                label.conflict = blocked(page, label.bounds, &occupied);
                occupied.push(label.bounds);
                labels.push(label);
            } else { automatic.push((w, cable, label)); }
        }
    }
    let mut widths = std::collections::HashMap::<&str, f32>::new();
    for (_, cable, label) in &automatic {
        if label.which == CoreText::Core {
            let width = widths.entry(*cable).or_default();
            *width = width.max(label.bounds.width());
        }
    }
    for (w, cable, mut label) in automatic {
        if label.which == CoreText::Core { label = column_bounds(label, widths[cable]); }
        let label = actual_bounds(place(page, (w, cable), label, None, true, 0.8, &occupied, true, 9));
        occupied.push(label.bounds);
        labels.push(label);
    }
    labels
}

pub fn core_text_bounds(labels: &[CoreLabel], w: &Wire, which: CoreText) -> Option<R> {
    labels.iter().find(|l| l.wire == w.id && l.which == which).map(|l| l.bounds)
}

/// A read-only preview for the core labels crossed by one definition on this page; `cores` as
/// for [`core_labels_with_index`].
pub fn preview_core_labels(prj: &Project, pi: usize, cores: &netlist::WireCores, id: u64, before: bool, gap: f32) -> Vec<CoreLabel> {
    if !gap.is_finite() || !(0.5..=10.).contains(&gap) { return Vec::new(); }
    let page = &prj.pages[pi];
    let Some(def) = page.cable_defs.iter().find(|d| d.id == id) else { return Vec::new() };
    let ids = crate::cabledef::crossed_wires(page, def.a, def.b);
    let of_cable = |w: &&Wire| shown_core(page, pi, cores, w).0 == def.cable;
    let targets = |l: &CoreLabel| l.which == CoreText::Core && ids.contains(&l.wire) && page.wires.iter().filter(of_cable).any(|w| w.id == l.wire);
    let mut occupied = obstacles(prj, &Index::build(prj), pi);
    let all = layout(prj, pi, cores, occupied.clone());
    occupied.extend(all.iter().filter(|l| !targets(l)).map(|l| l.bounds));
    let width = all.iter().filter(|l| targets(l)).map(|l| l.bounds.width()).fold(0., f32::max);
    let mut fallback = Vec::new();
    for step in 0..9 {
        let mut occupied = occupied.clone();
        let mut result = Vec::new();
        for wid in &ids {
            let Some(w) = page.wires.iter().filter(of_cable).find(|w| w.id == *wid) else { continue };
            let (cable, core) = shown_core(page, pi, cores, w);
            let Some(label) = base(prj, page, (w, cable, core), false, CoreText::Core) else { continue };
            let label = actual_bounds(place(page, (w, cable), column_bounds(label, width), Some(def), before, gap + step as f32 * 2., &occupied, false, 1));
            occupied.push(label.bounds);
            result.push(label);
        }
        if result.iter().all(|l| !l.conflict) { return result; }
        if fallback.is_empty() { fallback = result; }
    }
    fallback
}

/// One project mutation; leaves geometry, assignments, cable tags and other pages alone.
pub fn align_core_labels(prj: &mut Project, pi: usize, id: u64, before: bool, gap: f32) -> usize {
    let labels = preview_core_labels(prj, pi, &netlist::wire_cores(&page_cores(prj, pi)), id, before, gap);
    if labels.iter().any(|l| l.conflict) { return 0; }
    for label in &labels {
        if let Some(w) = prj.pages[pi].wires.iter_mut().find(|w| w.id == label.wire) { w.core_offset = Some(label.offset); }
    }
    labels.len()
}

#[cfg(test)]
mod tests;
