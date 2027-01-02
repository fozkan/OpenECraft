//! Connection definition points: placed on a wire, they define the number, colour,
//! cross-section and connection class of the whole connection (the number of the wire
//! alone when the project numbers every wire) and the cable core of that wire. The
//! number is read from the point ([`effective`]), so it holds through edits to the line;
//! numbering writes it onto points too ([`set_number`]). The other values go onto the
//! wires when a point is placed or changed, or when the points are applied again.

use crate::geom::P;
use crate::model::*;
use crate::netlist::{Connection, ConnectionKey, Net, Netlist};
use crate::issue::{Issue, Severity};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{HashMap, HashSet};
pub use crate::model::connection::{definition_points_of, effective, locate, placing_page, set_number, set_numbers, values_of, Index, PinKey, Source, Value, Values};

/// Wire of the page the point `q` lies on.
pub fn wire_at(page: &Page, q: P) -> Option<&Wire> {
    page.wires.iter().find(|w| w.distance_to(q) < ON_WIRE)
}

/// The wire of a point: its line while it lies on it, else the wire at its place.
pub fn wire_of<'a>(page: &'a Page, cd: &ConnDef) -> Option<&'a Wire> {
    page.wires.iter().find(|w| w.id == cd.line && cd.lies_on(w)).or_else(|| wire_at(page, cd.pos))
}

fn net_of<'a>(page: &Page, open: &'a Netlist, cd: &ConnDef) -> Option<&'a Net> {
    wire_of(page, cd).and_then(|w| open.net_of_wire(w.id))
}

/// Gives a point without a cable the cable core its wire has: applied without it, it would free that core ([`apply`]).
pub fn adopt_core(prj: &Project, open: &Netlist, page: usize, cd: &mut ConnDef) {
    if let Some(w) = wire_of(&prj.pages[page], cd).filter(|_| cd.cable.is_empty()) {
        cd.set_cable(w.cable.clone());
        cd.core = open.net_of_wire(w.id).map_or_else(|| w.core.clone(), |net| crate::potentials::row_core(prj, net, w));
    }
}

/// A new point at `pos` that shows the current values of the connection there; the
/// number only when set by hand, so that placing a point does not fix an automatic one.
pub fn adopt(prj: &Project, open: &Netlist, page: usize, pos: P) -> ConnDef {
    adopt_on(prj, open, page, 0, pos)
}

/// [`adopt`] on the wire `line` where several run through `pos` (0: the first one there).
pub fn adopt_on(prj: &Project, open: &Netlist, page: usize, line: u64, pos: P) -> ConnDef {
    let pg = &prj.pages[page];
    let mut cd = ConnDef { pos, line, ..Default::default() };
    cd.bind(&pg.wires);
    if let Some(w) = wire_of(pg, &cd) {
        cd.color = w.color.clone();
        cd.cross_section = w.cross_section.clone();
        cd.class = w.class.clone();
        cd.wire_type = w.wire_type.clone();
        adopt_core(prj, open, page, &mut cd);
        if let Some(unit) = crate::wirenum::unit_of_wire(prj, open, w.id) {
            let index = Index::new(prj, unit.wires.iter().map(|w| w.0));
            if crate::wirenum::fixed_in(prj, &index, &unit) {
                cd.number = crate::wirenum::number_in(prj, &index, &unit);
            }
        }
    }
    cd
}

/// Gives the connection under point `id` its values but the number, which is read from
/// the point: those of the point nearer the source where several give one
/// ([`crate::wirenum::points_in`]), the cable core of the first on the wire under it.
/// A point placed for a number or pre-planned gives the wires nothing; points placed for
/// another number ([`ConnDef::hidden`]) go. Returns the number
/// of wires changed.
pub fn apply(prj: &mut Project, open: &Netlist, page: usize, id: u64) -> usize {
    let before = prj.clone();
    let mut cores = Vec::new();
    give(prj, open, page, id, &mut cores);
    with_cores(prj, &before, &cores)
}

/// The wires changed since `before` after the wires `cores` got their cores ([`crate::line::assign`]):
/// a wire whose core went onto its row counts though its fields are as before.
fn with_cores(prj: &mut Project, before: &Project, cores: &[(usize, u64, String)]) -> usize {
    let fields = count_changed(before, prj);
    let unchanged = |prj: &Project, (pi, id): (usize, u64)| prj.pages[pi].wires.iter().find(|w| w.id == id) == before.pages[pi].wires.iter().find(|w| w.id == id);
    let rows = crate::line::assign(prj, cores);
    fields + if rows { cores.iter().filter(|c| unchanged(prj, (c.0, c.1))).count() } else { 0 }
}

/// [`apply`] but for the cores, which are added to `cores` (page index, wire id, core) for
/// [`crate::line::assign`].
fn give(prj: &mut Project, open: &Netlist, page: usize, id: u64, cores: &mut Vec<(usize, u64, String)>) {
    let Some(cd) = prj.pages[page].conn_defs.iter().find(|c| c.id == id && !c.hidden && c.planned().is_none()).cloned() else { return };
    let Some(net) = net_of(&prj.pages[page], open, &cd).cloned() else { return };
    let at = wire_of(&prj.pages[page], &cd).map(|w| w.id);
    let (win, own) = {
        let index = Index::new(prj, net.wires.iter().map(|w| w.0));
        let points: Vec<&ConnDef> = crate::wirenum::points_in(prj, &index, &net).into_iter().filter(|c| !c.hidden).collect();
        // A point not bound to its line yet gives its own values.
        let points = if points.iter().any(|c| c.id == cd.id) { points } else { vec![&cd] };
        // A point for the number only says nothing about the cable.
        let own = points.iter().copied().filter(|c| Some(c.line) == at).chain([&cd]).find(|c| !c.number_only).cloned();
        (values_of(&points), own)
    };
    let numbered = wire_of(&prj.pages[page], &cd).and_then(|w| crate::wirenum::unit_of_wire(prj, open, w.id));
    if let Some(unit) = numbered.filter(|_| !cd.number.is_empty()) {
        crate::model::connection::remove_overridden(prj, &unit.wires, &cd.number, true);
    }
    for (pi, wid) in &net.wires {
        if let Some(w) = prj.pages[*pi].wires.iter_mut().find(|w| w.id == *wid) {
            if !win.color.text.is_empty() {
                w.color = win.color.text.clone();
            }
            if !win.cross_section.text.is_empty() {
                w.cross_section = win.cross_section.text.clone();
            }
            if !win.class.text.is_empty() {
                w.class = win.class.text.clone();
            }
            if !win.wire_type.text.is_empty() {
                w.wire_type = win.wire_type.text.clone();
            }
        }
    }
    if let Some((own, w)) = own.zip(prj.pages[page].wires.iter_mut().find(|w| Some(w.id) == at)) {
        // A point without a cable frees the cores of a wire it takes the cable from only.
        if !own.cable.is_empty() || !w.cable.is_empty() {
            cores.push((page, w.id, if own.cable.is_empty() { String::new() } else { own.core.clone() }));
        }
        w.set_cable(own.cable.clone());
    }
}

/// The longest length a connection can be given, in metres.
pub const MAX_LENGTH: f32 = 100_000.0;

/// Values for several points at once: a field left out stays as each point has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Change {
    pub number: Option<String>,
    pub color: Option<String>,
    pub cross_section: Option<String>,
    pub class: Option<String>,
    pub wire_type: Option<String>,
    pub part: Option<String>,
    /// In metres; 0 takes it off.
    pub length: Option<f32>,
    pub layer: Option<String>,
    pub pair: Option<String>,
    pub description: Option<String>,
    /// The grouping property ([`ConnDef::group`]).
    pub group: Option<String>,
    /// Whether the points give the number of their connections only ([`ConnDef::number_only`]).
    pub number_only: Option<bool>,
}

impl Change {
    pub fn is_empty(&self) -> bool {
        *self == Change::default()
    }

    /// Writes the fields given onto `cd`; a point for the number only takes no other.
    pub fn put(&self, cd: &mut ConnDef) {
        for (field, value) in [
            (&mut cd.number, &self.number),
            (&mut cd.color, &self.color),
            (&mut cd.cross_section, &self.cross_section),
            (&mut cd.class, &self.class),
            (&mut cd.wire_type, &self.wire_type),
            (&mut cd.part, &self.part),
            (&mut cd.layer, &self.layer),
            (&mut cd.pair, &self.pair),
            (&mut cd.description, &self.description),
            (&mut cd.group, &self.group),
        ] {
            if let Some(v) = value {
                field.clone_from(v);
            }
        }
        if let Some(length) = self.length {
            cd.length = length;
        }
        cd.number_only = self.number_only.unwrap_or(cd.number_only);
        if cd.number_only {
            cd.keep_number_only();
        }
    }
}

/// Gives the connection of the wire `line` the values of `change`, as an edit in a list of the
/// connections does: on its points placed by hand, all of them but those for the number only, else on a new
/// one in the middle of the wire that shows its number. A value given empty is taken off the points and the wires, so
/// that the connection takes the one of its class, its potential or the project again. The
/// number, the length, the core pair, the description and the grouping are those of the numbering unit of the wire:
/// with one number per wire a net has several. Returns whether anything changed.
pub fn set_values(prj: &mut Project, open: &Netlist, line: u64, change: &Change) -> bool {
    let (Some(net), Some(unit)) = (open.net_of_wire(line).cloned(), crate::wirenum::unit_of_wire(prj, open, line)) else { return false };
    let pages: std::collections::BTreeSet<usize> = net.wires.iter().map(|w| w.0).collect();
    let drawn = |prj: &Project| pages.iter().map(|&pi| (prj.pages[pi].wires.clone(), prj.pages[pi].conn_defs.clone())).collect::<Vec<_>>();
    let before = drawn(prj);
    if let Some(number) = &change.number {
        crate::model::connection::set_number(prj, &unit.wires, number, !number.is_empty());
    }
    let change = Change { number: None, ..change.clone() };
    if !change.is_empty() {
        let (mut points, mut own): (Vec<(usize, u64)>, HashSet<u64>) = {
            let index = Index::new(prj, net.wires.iter().map(|w| w.0));
            let placed = |wires: &[(usize, u64)]| -> HashSet<u64> { definition_points_of(&index, wires).into_iter().filter(|c| !c.hidden && !c.number_only).map(|c| c.id).collect() };
            let ids = placed(&net.wires);
            let points = pages.iter().flat_map(|&pi| prj.pages[pi].conn_defs.iter().filter(|c| ids.contains(&c.id)).map(move |c| (pi, c.id))).collect();
            (points, placed(&unit.wires))
        };
        let gives = [&change.color, &change.cross_section, &change.class, &change.wire_type, &change.part, &change.layer].into_iter().flatten().any(|v| !v.is_empty());
        let says = [&change.pair, &change.description, &change.group].into_iter().flatten().any(|v| !v.is_empty()) || change.length.is_some_and(|l| l > 0.0);
        if points.is_empty() && gives || own.is_empty() && says {
            let first = unit.wires.iter().map(|w| w.0).min().unwrap_or_default();
            let at = crate::wirenum::label_wire(&prj.pages[first], first, &unit).map(|w| (w.id, w.at_share(0.5)));
            if let Some((on, pos)) = at {
                let id = prj.new_id();
                // Only what is given: the values the wires have stay theirs, the cable core too.
                let mut cd = ConnDef { id, pos, line: on, ..Default::default() };
                cd.bind(&prj.pages[first].wires);
                adopt_core(prj, open, first, &mut cd);
                prj.pages[first].conn_defs.push(cd);
                points.push((first, id));
                own.insert(id);
            }
        }
        for (value, field) in [
            (&change.color, (|w| &mut w.color) as fn(&mut Wire) -> &mut String),
            (&change.cross_section, |w| &mut w.cross_section),
            (&change.class, |w| &mut w.class),
            (&change.wire_type, |w| &mut w.wire_type),
        ] {
            if value.as_ref().is_some_and(String::is_empty) {
                for &(pi, id) in &net.wires {
                    if let Some(w) = prj.pages[pi].wires.iter_mut().find(|w| w.id == id) {
                        field(w).clear();
                    }
                }
            }
        }
        let others = Change { description: None, length: None, pair: None, group: None, ..change.clone() };
        for &(pi, id) in &points {
            if let Some(cd) = prj.pages[pi].conn_defs.iter_mut().find(|c| c.id == id) {
                let given = if own.contains(&id) { &change } else { &others };
                given.put(cd);
            }
        }
        let mut cores = Vec::new();
        if let Some(&(pi, id)) = points.first() {
            give(prj, open, pi, id, &mut cores);
        }
        crate::line::assign(prj, &cores);
    }
    drawn(prj) != before
}

/// Where the line `a`–`b` crosses the wires of the page (wire id, place on it), in order from
/// `a`: one place for each connection where several of its wires meet on the line.
pub fn crossings(page: &Page, open: &Netlist, a: P, b: P) -> Vec<(u64, P)> {
    let mut found: Vec<(f32, u64, P)> = page.wires.iter()
        .filter(|w| !w.a.same(w.b))
        .filter_map(|w| w.crossed_by(a, b).map(|(t, _)| (t, w.id, w.at_share(w.share_at(a + (b - a) * t)))))
        .collect();
    found.sort_by(|x, y| x.0.total_cmp(&y.0));
    let net = |id: u64| open.net_of_wire(id).map(std::ptr::from_ref);
    let mut out: Vec<(u64, P)> = Vec::new();
    for (_, id, pos) in found {
        if !out.iter().any(|o| o.1.same(pos) && net(o.0) == net(id)) {
            out.push((id, pos));
        }
    }
    out
}

/// Places a point with the values of `change` on every wire the line `a`–`b` crosses
/// ([`crossings`]), each else as [`adopt_on`] makes it; a wire with a point placed by hand
/// there keeps it, and it takes the values. Returns the points, in order from `a`, and the
/// number of wires changed.
pub fn place_across(prj: &mut Project, open: &Netlist, page: usize, a: P, b: P, change: &Change) -> (Vec<u64>, usize) {
    let mut ids = Vec::new();
    for (line, pos) in crossings(&prj.pages[page], open, a, b) {
        let there = prj.pages[page].conn_defs.iter().find(|c| !c.hidden && c.line == line && c.pos.dist(pos) < SAME_PLACE).map(|c| c.id);
        ids.push(there.unwrap_or_else(|| {
            let id = prj.new_id();
            let cd = ConnDef { id, ..adopt_on(prj, open, page, line, pos) };
            prj.pages[page].conn_defs.push(cd);
            id
        }));
    }
    let wires = change_points(prj, open, page, &ids, change);
    (ids, wires)
}

/// How near to each other two points on one wire stand at the same place, in millimetres.
const SAME_PLACE: f32 = 0.5;

/// Gives the points `ids` of the page the values of `change`, and their connections what the
/// points say then ([`apply`]). Returns the number of wires changed.
pub fn change_points(prj: &mut Project, open: &Netlist, page: usize, ids: &[u64], change: &Change) -> usize {
    let before = prj.clone();
    for i in 0..prj.pages[page].conn_defs.len() {
        let mut cd = prj.pages[page].conn_defs[i].clone();
        if !ids.contains(&cd.id) {
            continue;
        }
        let was = cd.number_only;
        change.put(&mut cd);
        if was && !cd.number_only {
            adopt_core(prj, open, page, &mut cd);
        }
        prj.pages[page].conn_defs[i] = cd;
    }
    let mut cores = Vec::new();
    for &id in ids {
        give(prj, open, page, id, &mut cores);
    }
    with_cores(prj, &before, &cores)
}

fn count_changed(before: &Project, after: &Project) -> usize {
    before
        .pages
        .iter()
        .zip(&after.pages)
        .map(|(a, b)| a.wires.iter().zip(&b.wires).filter(|(x, y)| x != y).count())
        .sum()
}

/// Applies all connection definition points of the project but those placed for a number,
/// which give nothing else. Returns the number of wires changed.
pub fn apply_all(prj: &mut Project) -> usize {
    let open = Netlist::build(prj, false);
    let ids: Vec<(usize, u64)> = prj.pages.iter().enumerate().flat_map(|(pi, pg)| pg.conn_defs.iter().filter(|c| !c.hidden).map(move |c| (pi, c.id))).collect();
    let before = prj.clone();
    let mut cores = Vec::new();
    for (pi, id) in ids {
        give(prj, &open, pi, id, &mut cores);
    }
    with_cores(prj, &before, &cores)
}

/// Text shown beside the point.
pub fn label(cd: &ConnDef) -> String {
    let mut parts: Vec<&str> = [&cd.number, &cd.class, &cd.color, &cd.cross_section].into_iter().map(String::as_str).filter(|s| !s.is_empty()).collect();
    let core = if cd.cable.is_empty() { String::new() } else { format!("{}:{}", cd.cable, cd.core) };
    if !core.is_empty() {
        parts.push(&core);
    }
    parts.join("  ")
}

/// Connections whose points placed by hand give different numbers, colours,
/// cross-sections, connection classes, wire types, parts, layers, groupings or, on one wire, lengths, core pairs and cable cores (check
/// `conflicting_definition_points`): the point nearer the source wins
/// ([`crate::wirenum::points_in`]), the number per part that carries one
/// ([`crate::wirenum::units`]); one issue per connection, on the first point that loses.
pub fn conflicts(prj: &Project, open: &Netlist) -> Vec<Issue> {
    let index = Index::all(prj);
    let visible = |net: &Net| -> Vec<&ConnDef> { crate::wirenum::points_in(prj, &index, net).into_iter().filter(|c| !c.hidden).collect() };
    let parts = crate::wirenum::Parts::of(prj, open);
    let mut v = Vec::new();
    for net in &open.nets {
        let points = visible(net);
        if points.len() < 2 {
            continue;
        }
        let win = values_of(&points);
        // The number that wins on each line, and the part that carries it.
        let units = parts.units_of(prj, net);
        let mut number: HashMap<u64, (String, usize)> = HashMap::new();
        for (u, unit) in units.iter().enumerate() {
            let won = values_of(&visible(unit)).number.text;
            number.extend(unit.wires.iter().map(|w| (w.1, (won.clone(), u))));
        }
        let differs = |mine: &String, won: &str| !mine.is_empty() && mine != won;
        let loses = |c: &ConnDef| {
            let line = values_of(&points.iter().copied().filter(|o| o.line == c.line).collect::<Vec<_>>());
            number.get(&c.line).is_some_and(|(won, _)| differs(&c.number, won))
                || differs(&c.color, &win.color.text)
                || differs(&c.cross_section, &win.cross_section.text)
                || differs(&c.class, &win.class.text)
                || differs(&c.wire_type, &win.wire_type.text)
                || differs(&c.part, &win.part.text)
                || crate::model::line::pair_number(&c.pair) != crate::model::line::pair_number(&line.pair.text) && !c.pair.is_empty()
                || c.length > 0.0 && points.iter().any(|o| o.line == c.line && o.length > 0.0 && o.length != c.length)
                || differs(&c.layer, &win.layer.text)
                // Numbered per wire, each part of the net can have its own.
                || units.len() == 1 && differs(&c.group, &win.group.text)
                || differs(&c.cable, &line.cable.text)
                || differs(&c.core, &line.core.text)
        };
        let Some(loser) = points.iter().find(|c| loses(c)) else { continue };
        let unit = number.get(&loser.line).map_or(net, |&(_, u)| &*units[u]);
        let page = net.wires.iter().map(|w| w.0).find(|&pi| prj.pages[pi].conn_defs.iter().any(|c| c.id == loser.id));
        v.push(crate::issue!(Severity::Warning, page.map(|pi| (pi, loser.id)), "Connection {} has contradicting connection definition points", crate::wirenum::number_in(prj, &index, unit)));
    }
    v
}

/// A connection whose definition points [`merged`] joins in one: its page and id with its values after it, and those that go.
#[derive(Clone, Debug, PartialEq)]
pub struct Merge {
    pub page: usize,
    pub point: ConnDef,
    pub gone: Vec<(usize, u64)>,
}

/// The connections with several points placed by hand, those the wires `wires` are on or all, each joined in the point that
/// counts first ([`crate::wirenum::points_in`]): it takes the values the others give and it does not, their descriptions
/// one after the other. The connection keeps its values; a point stays that says something of its own wire alone (a cable
/// core, a length or a core pair where several connections share the net) or whose going would change them. The point is for the number only
/// where all of them are.
pub fn merged(prj: &Project, open: &Netlist, wires: Option<&[u64]>) -> Vec<Merge> {
    let mut nets: Vec<&Net> = wires.map_or_else(|| open.nets.iter().collect(), |ids| ids.iter().filter_map(|w| open.net_of_wire(*w)).collect());
    let mut seen = HashSet::new();
    nets.retain(|n| n.wires.first().is_some_and(|w| seen.insert(*w)));
    let pages: std::collections::BTreeSet<usize> = nets.iter().flat_map(|n| n.wires.iter().map(|w| w.0)).collect();
    let page_of: HashMap<u64, usize> = pages.iter().flat_map(|&pi| prj.pages[pi].conn_defs.iter().map(move |c| (c.id, pi))).collect();
    let index = Index::new(prj, pages.iter().copied());
    let texts = |points: &[&ConnDef]| {
        let v = values_of(points);
        [v.number, v.color, v.cross_section, v.class, v.wire_type, v.part, v.layer, v.pair, v.group].map(|v| v.text)
    };
    let (mut out, parts) = (Vec::new(), crate::wirenum::Parts::of(prj, open));
    for net in nets {
        let counted = crate::wirenum::points_in(prj, &index, net);
        let order = counted.iter().find(|c| !c.order.is_empty()).map(|c| c.id);
        let all: Vec<&ConnDef> = counted.into_iter().filter(|c| !c.hidden).collect();
        if all.len() < 2 {
            continue;
        }
        let single = crate::netlist::chained_pins(prj, net).len() <= 2;
        // Numbered per wire, the parts of the net have their own numbers and share the other values.
        for unit in parts.units_of(prj, net) {
            let on: HashSet<u64> = unit.wires.iter().map(|w| w.1).collect();
            let own: Vec<&ConnDef> = all.iter().copied().filter(|c| on.contains(&c.line)).collect();
            let [first, rest @ ..] = &own[..] else { continue };
            let joins = |c: &&ConnDef| {
                let here = c.line == first.line;
                (here || c.cable.is_empty() && c.core.is_empty()) && (here || single || c.length == 0.0 && c.pair.is_empty()) && c.targets == first.targets
            };
            let gone: Vec<&ConnDef> = rest.iter().copied().filter(joins).collect();
            if gone.is_empty() {
                continue;
            }
            let mut point = (*first).clone();
            for c in &gone {
                point.number_only &= c.number_only;
                if point.number.is_empty() && !c.number.is_empty() {
                    point.fixed = c.fixed;
                }
                for (to, from) in [
                    (&mut point.number, &c.number), (&mut point.color, &c.color), (&mut point.cross_section, &c.cross_section), (&mut point.class, &c.class),
                    (&mut point.wire_type, &c.wire_type), (&mut point.part, &c.part), (&mut point.layer, &c.layer),
                    (&mut point.pair, &c.pair), (&mut point.group, &c.group),
                ] {
                    if to.is_empty() {
                        to.clone_from(from);
                    }
                }
                if point.cable.is_empty() && !c.cable.is_empty() {
                    point.set_cable(c.cable.clone());
                    point.core.clone_from(&c.core);
                }
                if point.length == 0.0 {
                    point.length = c.length;
                }
                if !c.description.is_empty() && !point.description.split("; ").any(|d| d == c.description) {
                    point.description = [point.description.as_str(), &c.description].into_iter().filter(|d| !d.is_empty()).collect::<Vec<_>>().join("; ");
                }
                // The order that counts, not one it overrules.
                if order == Some(c.id) {
                    (point.order, point.star, point.worked_out) = (c.order.clone(), c.star, c.worked_out);
                }
            }
            if first.number_only && !point.number_only {
                adopt_core(prj, open, page_of[&point.id], &mut point);
            }
            let left: Vec<&ConnDef> = all.iter().map(|c| if c.id == point.id { &point } else { c }).filter(|c| !gone.iter().any(|g| g.id == c.id)).collect();
            if texts(&left) == texts(&all) {
                let gone = gone.iter().map(|c| (page_of[&c.id], c.id)).collect();
                out.push(Merge { page: page_of[&point.id], point, gone });
            }
        }
    }
    out
}

/// Joins the points of `merges` ([`merged`]).
pub fn merge(prj: &mut Project, merges: &[Merge]) {
    for m in merges {
        if let Some(c) = prj.pages[m.page].conn_defs.iter_mut().find(|c| c.id == m.point.id) {
            *c = m.point.clone();
        }
        for &(pi, id) in &m.gone {
            prj.pages[pi].conn_defs.retain(|c| c.id != id);
        }
    }
}

/// Definition points whose wiring order ([`crate::netlist::order`]) names a connection point that is not on their net any more,
/// or that the drawing or another point of the net overrules.
pub fn lost_orders(prj: &Project, open: &Netlist) -> Vec<Issue> {
    let points = prj.pages.iter().enumerate().flat_map(|(pi, p)| p.conn_defs.iter().filter(|c| !c.order.is_empty()).map(move |c| (pi, c)));
    points.filter_map(|(pi, c)| {
        let at = Some((pi, c.id));
        let Some(net) = net_of(&prj.pages[pi], open, c) else {
            return Some(crate::issue!(Severity::Warning, at, "The wiring order of a connection definition point is on no connection"));
        };
        let pins = crate::netlist::order::joined(prj, net);
        let there = |k: &PinKey| pins.iter().any(|p| prj.pages[p.page].symbols[p.sym].id == k.0 && p.pin == k.1);
        let lost = c.order.iter().filter(|k| !there(k)).count();
        if lost > 0 {
            return Some(crate::issue!(Severity::Warning, at, "The wiring order of net {} names {} connection points that are no longer on it", net.name, lost));
        }
        if crate::netlist::order::drawn(prj, open, net) {
            return Some(crate::issue!(Severity::Warning, at, "The wiring order of net {} does not count: its targets are drawn", net.name));
        }
        let index = Index::new(prj, net.wires.iter().map(|w| w.0));
        let rules = crate::netlist::order::point_of(prj, &index, net).is_some_and(|o| o.id == c.id);
        (!rules).then(|| crate::issue!(Severity::Warning, at, "Net {} has more than one wiring order: this one does not count", net.name))
    }).collect()
}

/// Nets on released pages that have not the connection points any more their release wired
/// ([`crate::model::revision::Revision::wiring`]): what is left is wired in that order, others follow.
pub fn changed_released(prj: &Project, open: &Netlist) -> Vec<Issue> {
    let released = crate::netlist::order::Released::new(prj);
    open.nets.iter().filter(|n| !n.fluid).filter_map(|net| {
        let order: HashSet<PinKey> = released.of(prj, net)?.iter().copied().collect();
        let now: HashSet<PinKey> = crate::netlist::order::joined(prj, net).iter().map(|p| PinKey(prj.pages[p.page].symbols[p.sym].id, p.pin)).collect();
        let (gone, new) = (order.difference(&now).count(), now.difference(&order).count());
        let at = net.wires.first().copied();
        (gone + new > 0).then(|| crate::issue!(Severity::Warning, at, "Net {} changed since its release: {} connection points are gone, {} are new", net.name, gone, new))
    }).collect()
}

/// Sets how the net of the wire `line` (on the page `page`) is wired ([`crate::netlist::order`]): the connection points `order`,
/// at least three on the net, one after the other or with `star` all from the first; empty: as drawn again. It is kept
/// at a definition point placed by hand on the net, a new one in the middle of the wire where there is none. `worked_out`: by
/// the software, which may do it again.
pub fn set_order(prj: &mut Project, open: &Netlist, page: usize, line: u64, order: Vec<PinKey>, star: bool, worked_out: bool) -> Result<Option<u64>, String> {
    let net = open.net_of_wire(line).cloned().ok_or_else(|| tr_fmt!("No wire with id {}", line))?;
    if !order.is_empty() && crate::netlist::order::joined(prj, &net).len() < 3 {
        return Err(tr("Only a net of three or more connection points has a wiring order").to_string());
    }
    if !order.is_empty() && crate::netlist::order::drawn(prj, open, &net) {
        return Err(tr("The targets of the net are drawn: its connection symbols say how it is wired").to_string());
    }
    let holder = {
        let index = Index::new(prj, net.wires.iter().map(|w| w.0));
        let points = crate::wirenum::points_in(prj, &index, &net);
        points.iter().find(|c| !c.order.is_empty()).or_else(|| points.iter().find(|c| !c.hidden)).map(|c| c.id)
    };
    let on: HashSet<(usize, u64)> = net.wires.iter().copied().collect();
    let held: Vec<(usize, u64)> = on.iter().copied().filter(|&(pi, w)| prj.pages[pi].conn_defs.iter().any(|c| c.line == w && !c.order.is_empty())).collect();
    for (pi, w) in held {
        prj.pages[pi].conn_defs.iter_mut().filter(|c| c.line == w).for_each(|c| (c.order, c.star, c.worked_out) = (Vec::new(), false, false));
    }
    if order.is_empty() {
        return Ok(None);
    }
    let id = match holder {
        Some(id) => id,
        None => {
            let pos = prj.pages[page].wires.iter().find(|w| w.id == line).ok_or_else(|| tr_fmt!("No wire with id {}", line))?.at_share(0.5);
            let cd = ConnDef { id: prj.new_id(), ..adopt_on(prj, open, page, line, pos) };
            let id = cd.id;
            prj.pages[page].conn_defs.push(cd);
            id
        }
    };
    let at = prj.pages.iter().enumerate().find_map(|(pi, p)| p.conn_defs.iter().position(|c| c.id == id).map(|i| (pi, i)));
    if let Some((pi, i)) = at {
        let c = &mut prj.pages[pi].conn_defs[i];
        (c.order, c.star, c.worked_out) = (order, star, worked_out);
    }
    Ok(Some(id))
}

/// Pre-planned points whose connection is drawn since ([`crate::netlist::connections`]): the drawn
/// connection does not read them.
pub fn drawn_plans(prj: &Project, connections: &[Connection]) -> Vec<Issue> {
    let plans: Vec<(usize, &ConnDef, ConnectionKey)> = prj.pages.iter().enumerate()
        .flat_map(|(pi, pg)| pg.conn_defs.iter().filter_map(move |c| c.planned().map(|(a, b)| (pi, c, ConnectionKey::new(a.into(), b.into())))))
        .collect();
    if plans.is_empty() {
        return Vec::new();
    }
    let drawn: HashSet<ConnectionKey> = connections.iter().filter(|c| !c.wires.is_empty()).map(|c| c.key).collect();
    plans.into_iter().filter(|(_, _, key)| drawn.contains(key))
        .map(|(pi, c, key)| crate::issue!(Severity::Warning, Some((pi, c.id)), "Connection {} is drawn: its planned definition point on page {} is not read", key, prj.pages[pi].name))
        .collect()
}

/// Points on no line: off their line with no wire under them to bind to, as when their
/// wire was deleted (check `orphan_definition_point`). A pre-planned point (on no line,
/// `from` / `to`) is one only when an end of its connection is gone, not while its symbol
/// belongs to an inactive option.
pub fn orphans(prj: &Project) -> Vec<Issue> {
    let mut v = Vec::new();
    let off = crate::model::jumper_links::switched_off_ids(prj);
    for (pi, pg) in prj.pages.iter().enumerate() {
        let lost = |c: &ConnDef| match c.planned() {
            Some((a, b)) => [a, b].into_iter().any(|e| locate(prj, e).is_none() && !off.contains(&e.0)),
            None => wire_of(pg, c).is_none(),
        };
        for cd in pg.conn_defs.iter().filter(|c| !c.hidden && lost(c)) {
            v.push(crate::issue!(Severity::Warning, Some((pi, cd.id)), "Connection definition point on page {} is not on a wire", pg.name));
        }
    }
    v
}

/// A page [`follow`] has to change: its place, its points and, where a planned connection was
/// drawn, its wires.
struct Loose {
    page: usize,
    points: Vec<ConnDef>,
    wires: Option<Vec<Wire>>,
}

/// The pages of `prj` whose points are not bound as their wires are now, with the points as
/// they have to be ([`follow`]).
fn loose(prj: &Project, before: &Project, pages: Option<&[u64]>) -> Vec<Loose> {
    // Planned connections the change drew hand their values over first ([`adopt_plans`]).
    let adopted = draws_plans(prj, before, pages).then(|| {
        let mut next = prj.clone();
        (adopt_plans(&mut next, pages) > 0).then_some(next)
    }).flatten();
    let mut out = Vec::new();
    for (i, own) in prj.pages.iter().enumerate() {
        let pg = adopted.as_ref().map_or(own, |a| &a.pages[i]);
        if pg.conn_defs.is_empty() && own.conn_defs.is_empty() || pages.is_some_and(|ids| !ids.contains(&pg.id)) {
            continue;
        }
        let old = before.pages.get(i).filter(|o| o.id == pg.id).or_else(|| before.pages.iter().find(|o| o.id == pg.id));
        if old.is_some_and(|o| o.wires == pg.wires && o.conn_defs == pg.conn_defs) {
            continue;
        }
        let mut points = pg.conn_defs.clone();
        let by_id = |pg: &Page| pg.wires.iter().enumerate().map(|(i, w)| (w.id, i)).collect::<HashMap<u64, usize>>();
        let (lines, old_lines) = (by_id(pg), old.map(by_id).unwrap_or_default());
        let old_points: HashMap<u64, &ConnDef> = old.iter().flat_map(|o| &o.conn_defs).map(|c| (c.id, c)).collect();
        for c in points.iter_mut().filter(|c| c.from.is_none()) {
            let Some(old) = old.filter(|_| old_points.get(&c.id).is_some_and(|x| x.pos == c.pos && x.line == c.line)) else { continue };
            let (Some(&was), Some(&now)) = (old_lines.get(&c.line), lines.get(&c.line)) else { continue };
            let (was, now) = (&old.wires[was], &pg.wires[now]);
            // Its wire runs elsewhere now, not only shorter (cut, or with an end moved along it).
            let left = now.bend != was.bend || was.distance_to(now.a) >= ON_WIRE || was.distance_to(now.b) >= ON_WIRE;
            if left && c.lies_on(was) && !c.lies_on(now) {
                c.pos = now.at_share(was.share_at(c.pos));
            }
        }
        bind_points(&mut points, &pg.wires);
        let wires = (pg.wires != own.wires).then(|| pg.wires.clone());
        if points != own.conn_defs || wires.is_some() {
            out.push(Loose { page: i, points, wires });
        }
    }
    out
}

/// Whether the change since `before` may have drawn a connection planned on the pages it touched:
/// there is a plan, and wires of a page are not as they were.
fn draws_plans(prj: &Project, before: &Project, pages: Option<&[u64]>) -> bool {
    let touched = |p: &&Page| pages.is_none_or(|ids| ids.contains(&p.id));
    let planned = prj.pages.iter().filter(touched).any(|p| p.conn_defs.iter().any(|c| c.planned().is_some()));
    planned && prj.pages.iter().filter(touched).any(|p| before.pages.iter().find(|o| o.id == p.id).is_none_or(|o| o.wires != p.wires))
}

/// The planned points whose connection is drawn go onto one of its wires, with their id and values,
/// which the connection takes then ([`apply`]). A plan whose connection runs over a released
/// page, or with `pages` over another page than these, stays and is reported ([`drawn_plans`]). Returns how many went.
pub fn adopt_plans(prj: &mut Project, pages: Option<&[u64]>) -> usize {
    let may = |p: &Page| !p.locked && pages.is_none_or(|ids| ids.contains(&p.id));
    // A plan that lacks a wire at one of its points is not drawn: the netlist of a large project is not built for it.
    let wired = |e: PinKey| locate(prj, e).is_some_and(|(page, sym)| {
        let at = crate::netlist::PinRef { page, sym, pin: e.1 }.world(prj);
        at.is_some_and(|q| prj.pages[page].wires.iter().any(|w| w.a.same(q) || w.b.same(q) || w.contact_inside(q)))
    });
    let plans: Vec<(usize, u64, ConnectionKey)> = prj.pages.iter().enumerate().filter(|(_, p)| may(p))
        .flat_map(|(pi, p)| p.conn_defs.iter().filter_map(move |c| c.planned().map(|(a, b)| (pi, c.id, a, b))))
        .filter(|&(_, _, a, b)| wired(a) && wired(b))
        .map(|(pi, id, a, b)| (pi, id, ConnectionKey::new(a.into(), b.into())))
        .collect();
    if plans.is_empty() {
        return 0;
    }
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let drawn: HashMap<ConnectionKey, Vec<(usize, u64)>> = crate::netlist::connections(prj, &nl, &open).iter().rev().filter(|c| !c.wires.is_empty()).map(|c| (c.key, c.wires.to_vec())).collect();
    let mut n = 0;
    for (pi, id, key) in plans {
        let Some(wires) = drawn.get(&key).filter(|w| w.iter().all(|w| may(&prj.pages[w.0]))) else { continue };
        // The longest wire on the first page of the connection.
        let first = wires.iter().map(|w| w.0).min().unwrap_or_default();
        let on = prj.pages[first].wires.iter().filter(|w| wires.contains(&(first, w.id)) && !w.a.same(w.b)).max_by(|a, b| a.a.dist(a.b).total_cmp(&b.a.dist(b.b)).then(b.id.cmp(&a.id)));
        let Some((line, pos)) = on.map(|w| (w.id, w.at_share(0.5))) else { continue };
        let Some(at) = prj.pages[pi].conn_defs.iter().position(|c| c.id == id) else { continue };
        let mut plan = ConnDef { from: None, to: None, line, pos, t: 0.5, ..prj.pages[pi].conn_defs.remove(at) };
        // A plan that names no cable leaves the wire its core.
        adopt_core(prj, &open, first, &mut plan);
        prj.pages[first].conn_defs.push(plan);
        let mut cores = Vec::new();
        give(prj, &open, first, id, &mut cores);
        crate::line::assign(prj, &cores);
        n += 1;
    }
    n
}

/// What is set on the connection (run) `net`, not what it takes from its class or potential, as a point without a place.
fn set_on(prj: &Project, net: &Net) -> ConnDef {
    let mut points: Vec<ConnDef> = {
        let index = Index::new(prj, net.wires.iter().map(|w| w.0));
        crate::wirenum::points_in(prj, &index, net).into_iter().cloned().collect()
    };
    points.sort_by_key(|p| p.hidden);
    let given = values_of(&points.iter().collect::<Vec<_>>());
    let wires: Vec<&Wire> = crate::wirenum::wires_of(prj, net);
    let own = |point: &Value, f: fn(&Wire) -> &String| if point.text.is_empty() { wires.iter().map(|w| f(w)).find(|v| !v.is_empty()).cloned().unwrap_or_default() } else { point.text.clone() };
    ConnDef {
        number: given.number.text.clone(),
        fixed: points.iter().any(|p| p.number == given.number.text && p.fixes_number()),
        color: own(&given.color, |w| &w.color),
        cross_section: own(&given.cross_section, |w| &w.cross_section),
        class: own(&given.class, |w| &w.class),
        wire_type: own(&given.wire_type, |w| &w.wire_type),
        part: given.part.text.clone(),
        layer: given.layer.text.clone(),
        pair: given.pair.text.clone(),
        description: points.iter().map(|p| &p.description).find(|d| !d.is_empty()).cloned().unwrap_or_default(),
        group: given.group.text.clone(),
        ..Default::default()
    }
}

/// Places the connection `id` (a wire of a drawn one, or the point of a planned one) at `pos` on the wire `line`: a new
/// point there, or the one there already, gives the connection of that wire what is set on the connection. A planned one is drawn then and goes; a
/// drawn one keeps its number and its length to itself. Nothing changes on a released page. A point for the number
/// only that stands there takes the other values too then, and one that gives more keeps them when a planned one for the
/// number only is placed on it. Returns the point.
pub fn place(prj: &mut Project, open: &Netlist, id: u64, page: usize, line: u64, pos: P) -> Result<u64, String> {
    let planned = prj.pages.iter().enumerate().find_map(|(pi, p)| p.conn_defs.iter().find(|c| c.id == id && c.planned().is_some()).map(|c| (pi, c.clone())));
    let there = open.net_of_wire(line).ok_or_else(|| tr_fmt!("No wire with id {}", line))?;
    let on: std::collections::BTreeSet<usize> = there.wires.iter().map(|w| w.0).chain(planned.iter().map(|p| p.0)).chain([page]).collect();
    let locked: Vec<u64> = on.into_iter().map(|pi| &prj.pages[pi]).filter(|p| p.locked).map(|p| p.id).collect();
    if !locked.is_empty() {
        return Err(crate::model::released::Refusal::of(prj, locked).refuse());
    }
    let given = match &planned {
        Some((_, c)) => c.clone(),
        None => ConnDef { number: String::new(), ..set_on(prj, &crate::wirenum::unit_of_wire(prj, open, id).ok_or_else(|| tr_fmt!("No connection {}", id))?) },
    };
    let at = prj.pages[page].conn_defs.iter().position(|c| !c.hidden && c.planned().is_none() && c.line == line && c.pos.dist(pos) < SAME_PLACE);
    let mut cd = at.map_or_else(|| adopt_on(prj, open, page, line, pos), |i| prj.pages[page].conn_defs[i].clone());
    for (field, value) in [
        (&mut cd.number, &given.number),
        (&mut cd.color, &given.color),
        (&mut cd.cross_section, &given.cross_section),
        (&mut cd.class, &given.class),
        (&mut cd.wire_type, &given.wire_type),
        (&mut cd.part, &given.part),
        (&mut cd.layer, &given.layer),
        (&mut cd.pair, &given.pair),
        (&mut cd.description, &given.description),
        (&mut cd.group, &given.group),
    ] {
        if !value.is_empty() {
            field.clone_from(value);
        }
    }
    // A point there that gives more keeps it.
    cd.number_only = planned.as_ref().is_some_and(|(_, c)| c.number_only) && (at.is_none() || cd.number_only);
    if cd.number_only {
        cd.keep_number_only();
    } else {
        adopt_core(prj, open, page, &mut cd);
    }
    if planned.is_some() {
        // Its core goes with it: the plan is gone after this.
        if !given.cable.is_empty() {
            cd.set_cable(given.cable.clone());
            cd.core.clone_from(&given.core);
        }
        if given.length > 0.0 {
            cd.length = given.length;
        }
        cd.fixed = !cd.number.is_empty();
    }
    let new = match at {
        Some(i) => {
            let id = cd.id;
            prj.pages[page].conn_defs[i] = cd;
            id
        }
        None => {
            cd.id = prj.new_id();
            let id = cd.id;
            prj.pages[page].conn_defs.push(cd);
            id
        }
    };
    if let Some((pi, _)) = planned {
        prj.pages[pi].conn_defs.retain(|c| c.id != id);
    }
    apply(prj, open, page, new);
    Ok(new)
}

/// Where the connection of the wire `line` (on the page `page`) gets the data of another one ([`place`]): its first point
/// placed by hand that takes it, else the middle of the wire. The page, the wire and the share of its length.
pub fn data_place(prj: &Project, open: &Netlist, page: usize, line: u64) -> (usize, u64, f32) {
    let run = crate::wirenum::unit_of_wire(prj, open, line).map(|r| r.wires).unwrap_or_default();
    let point = run.iter().find_map(|&(pi, w)| prj.pages[pi].conn_defs.iter().find(|c| c.line == w && !c.hidden && !c.number_only).map(|c| (pi, w, c.t)));
    point.unwrap_or((page, line, 0.5))
}

/// How well a connection fits the one that is to take its data, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    /// Between the same two connection points.
    Both,
    /// One connection point in common.
    One,
    Unplaced,
    Other,
}

/// A connection whose data another one can take ([`existing`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Existing {
    /// For [`place`]: a wire of it, or the point of an unplaced one.
    pub id: u64,
    pub fit: Fit,
    pub planned: bool,
    /// Its two connection points.
    pub ends: [String; 2],
    pub number: String,
    pub color: String,
    pub cross_section: String,
}

/// The connections whose data the connection of the wire `line` can take, those that fit it best first and else in their
/// order; cable cores are left out, their data is that of the cable.
pub fn existing(prj: &Project, connections: &[Connection], line: u64) -> Vec<Existing> {
    let keys = crate::model::terminal_blocks::Keys::new(prj);
    let ends = |c: &Connection| [c.a, c.b].map(|p| crate::netlist::pin_designation_by(prj, &keys, p));
    // The connections of a net share the list of its wires, which is long on one that runs through the project: each list once.
    let mut lists: HashMap<*const (usize, u64), bool> = HashMap::new();
    for c in connections {
        lists.entry(c.wires.as_ptr()).or_insert_with(|| c.wires.iter().any(|w| w.1 == line));
    }
    let is_own = |c: &Connection| lists[&c.wires.as_ptr()];
    // Looked up by name: on a long net the own ones are many too.
    let own: HashSet<[String; 2]> = connections.iter().filter(|c| is_own(c)).map(ends).collect();
    let own_ends: HashSet<&String> = own.iter().flatten().collect();
    let plans: HashMap<ConnectionKey, u64> = prj.pages.iter().flat_map(|p| &p.conn_defs).filter_map(|c| c.planned().map(|(a, b)| (ConnectionKey::new(a.into(), b.into()), c.id))).collect();
    let mut out: Vec<Existing> = connections.iter().filter(|c| c.joint.is_empty() && c.cable.is_empty() && !is_own(c)).filter_map(|c| {
        let id = if c.planned { *plans.get(&c.key)? } else { c.wires.first()?.1 };
        let at = ends(c);
        let turned = [at[1].clone(), at[0].clone()];
        let fit = match at.iter().filter(|e| own_ends.contains(e)).count() {
            2 if own.contains(&at) || own.contains(&turned) => Fit::Both,
            1 | 2 => Fit::One,
            _ if c.planned => Fit::Unplaced,
            _ => Fit::Other,
        };
        Some(Existing { id, fit, planned: c.planned, ends: at, number: c.number.clone(), color: c.color.clone(), cross_section: c.cross_section.clone() })
    }).collect();
    out.sort_by_key(|e| e.fit);
    out
}

/// Takes the drawing of the connection of the wire `line` away: its wires go, and it is a planned one
/// between its two connection points with the values it had. Returns the id of its point.
pub fn unplace(prj: &mut Project, line: u64) -> Result<u64, String> {
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let Some(net) = open.net_of_wire(line).cloned() else { return Err(tr_fmt!("No wire with id {}", line)) };
    let connections = crate::netlist::connections(prj, &nl, &open);
    // All wires of a connection are on one net.
    let on: HashSet<(usize, u64)> = net.wires.iter().copied().collect();
    let mut of_net = connections.iter().filter(|c| c.wires.first().is_some_and(|w| on.contains(w)));
    let (Some(c), None) = (of_net.next(), of_net.next()) else {
        return Err(tr("Only a connection between two connection points can be made unplaced").to_string());
    };
    if !c.cable.is_empty() {
        return Err(tr_fmt!("The connection is a core of cable {}: take it off the cable first", c.cable));
    }
    let end = |q: crate::netlist::PinRef| PinKey(prj.pages[q.page].symbols[q.sym].id, q.pin);
    let plan = ConnDef { from: Some(end(c.a)), to: Some(end(c.b)), length: c.length, ..set_on(prj, &net) };
    let page = c.a.page;
    let pages: std::collections::BTreeSet<usize> = net.wires.iter().map(|w| w.0).collect();
    for pi in pages {
        prj.pages[pi].wires.retain(|w| !on.contains(&(pi, w.id)));
        prj.pages[pi].conn_defs.retain(|p| !on.contains(&(pi, p.line)));
    }
    let id = prj.new_id();
    prj.pages[page].conn_defs.push(ConnDef { id, ..plan });
    Ok(id)
}

/// The ids of the pages [`follow`] would change.
pub fn loose_pages(prj: &Project, before: &Project, pages: Option<&[u64]>) -> Vec<u64> {
    loose(prj, before, pages).into_iter().map(|l| prj.pages[l.page].id).collect()
}

/// After a change since `before` (one undo step): the points of the changed pages are bound to
/// the wires as they are now ([`bind_points`]), and a point beside its wire because that was
/// bent or stretched by an edit that places no points goes to the same share of its length. A
/// planned connection the change drew hands its values over ([`adopt_plans`]).
/// `pages`: the change touched these pages only.
pub fn follow(prj: &mut Project, before: &Project, pages: Option<&[u64]>) {
    for l in loose(prj, before, pages) {
        prj.pages[l.page].conn_defs = l.points;
        if let Some(wires) = l.wires {
            prj.pages[l.page].wires = wires;
        }
    }
}

#[cfg(test)]
mod tests;
