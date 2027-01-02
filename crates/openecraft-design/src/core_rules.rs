//! Assigning the connections of a cable to its cores by rule (roadmap F09.4): a protective
//! conductor on a protective core, a shield on a shield, a core of the pair a definition point names, and one that states the colour and
//! cross-section a connection asks for.

pub use crate::cablegen::{core_kind, kind_of, Kind};
use crate::geom::P;
use crate::model::connection::ConnectionKey;
use crate::model::line::pair_number;
use crate::model::*;
use crate::netlist::{connections, Connection, Netlist};
use crate::parts::Part;
use crate::potentials::{normalize_color, Palette};
use crate::production::cross_section_mm2;
use crate::{cabledef, ops, structure};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Why a connection is on no core that fits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Misfit {
    /// The cable has no core of its kind.
    Kind,
    /// No core of its kind belongs to the pair a definition point names.
    Pair,
    /// No core of its kind states the colour it asks for.
    Color,
    /// No core of its kind states a cross-section that suffices.
    CrossSection,
    /// The cores that fit carry other connections.
    NoneFree,
}

/// A connection of the cable and its core before and after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub key: ConnectionKey,
    pub was: Option<String>,
    /// The core it gets; where nothing fits, the one it stays on.
    pub core: Option<String>,
    pub misfit: Option<Misfit>,
}

impl Place {
    pub fn moves(&self) -> bool {
        self.was != self.core
    }
}

/// What a connection asks of its core: only what its wires or its potential state, not what it
/// has from the core it is on.
struct Asks {
    kind: Kind,
    pair: String,
    color: String,
    cross_section: Option<f32>,
}

struct Core {
    name: String,
    kind: Kind,
    pair: String,
    color: String,
    cross_section: Option<f32>,
}

/// The pair indexes the definition points placed by hand name for the cores of their connections ([`ConnDef::pair`]).
pub struct PairsAsked<'a> {
    by_wire: HashMap<(usize, u64), &'a str>,
    /// Those of connections not drawn yet, which have no wire.
    planned: HashMap<ConnectionKey, &'a str>,
}

impl<'a> PairsAsked<'a> {
    pub fn new(prj: &'a Project) -> PairsAsked<'a> {
        let (mut by_wire, mut planned) = (HashMap::new(), HashMap::new());
        for (pi, pg) in prj.pages.iter().enumerate() {
            for d in pg.conn_defs.iter().filter(|d| !d.hidden && !d.pair.is_empty()) {
                match d.planned() {
                    Some((from, to)) => planned.entry(ConnectionKey::new(from.into(), to.into())).or_insert(d.pair.as_str()),
                    None => by_wire.entry((pi, d.line)).or_insert(d.pair.as_str()),
                };
            }
        }
        PairsAsked { by_wire, planned }
    }

    /// The pair named for the core of `c`, empty where there is none.
    pub fn of(&self, c: &Connection) -> &'a str {
        if c.planned {
            return self.planned.get(&c.key).copied().unwrap_or_default();
        }
        c.wires.iter().find_map(|w| self.by_wire.get(w)).copied().unwrap_or_default()
    }
}

fn asks(prj: &Project, pairs: &PairsAsked, c: &Connection) -> Asks {
    let wires: Vec<&Wire> = c.wires.iter().filter_map(|&(pi, id)| prj.pages.get(pi)?.wires.iter().find(|w| w.id == id)).collect();
    let set = |of: fn(&Wire) -> &String| wires.iter().map(|w| of(w).as_str()).find(|t| !t.is_empty());
    let potential = [&c.potential, &c.net].into_iter().find_map(|n| prj.potential(n));
    Asks {
        kind: kind_of(prj, c),
        pair: pairs.of(c).to_string(),
        // The colour of a potential is that of its single wires, not of a cable core.
        color: set(|w| &w.color).map(normalize_color).unwrap_or_default(),
        cross_section: set(|w| &w.cross_section).or(potential.map(|p| p.cross_section.as_str())).and_then(cross_section_mm2),
    }
}

fn cores(prj: &Project, c: &Cable) -> Vec<Core> {
    let palette = Palette::of(prj);
    c.core_list().into_iter().map(|name| {
        let row = c.core_row(&name);
        let own = |v: Option<&String>| v.filter(|t| !t.is_empty()).cloned();
        Core {
            kind: core_kind(&name),
            pair: c.pair_of(&name).to_string(),
            color: own(row.map(|r| &r.color)).or_else(|| palette.knows(&name).then(|| name.clone())).map(|t| normalize_color(&t)).unwrap_or_default(),
            cross_section: cross_section_mm2(&own(row.map(|r| &r.cross_section)).unwrap_or_else(|| c.cross_section.clone())),
            name,
        }
    }).collect()
}

/// The core states all the connection asks for. What the connection leaves open any core gives;
/// what the core leaves open is no answer to a connection that asks for it.
fn misfit(a: &Asks, c: &Core) -> Option<Misfit> {
    if a.kind != c.kind {
        return Some(Misfit::Kind);
    }
    if !a.pair.is_empty() && pair_number(&a.pair) != pair_number(&c.pair) {
        return Some(Misfit::Pair);
    }
    if !a.color.is_empty() && a.color != c.color {
        return Some(Misfit::Color);
    }
    // A hair of tolerance for values that differ only in their last digit.
    if a.cross_section.is_some_and(|need| c.cross_section.is_none_or(|own| own < need - 1e-4)) {
        return Some(Misfit::CrossSection);
    }
    None
}

/// Where the connections of the cable `tag` go, in the order of the drawing; `keep`: one on a core
/// that fits stays there. One that fits nowhere stays on its core and is named. `conns`: the
/// connections of the project.
pub fn plan(prj: &Project, conns: &[Connection], tag: &str, keep: bool) -> Vec<Place> {
    places(prj, conns, tag, keep, None)
}

/// The free cores of the cable `tag` for the connections `keys`, which are on no cable yet, by the
/// rules of [`plan`]. The connections the cable has already stay on their cores.
pub fn plan_new(prj: &Project, conns: &[Connection], tag: &str, keys: &[ConnectionKey]) -> Vec<Place> {
    let mut places = places(prj, conns, tag, true, Some(keys));
    places.retain(|p| keys.contains(&p.key));
    places
}

/// [`plan`]; with `new`, connections on no cable yet, only these get a core and the others keep theirs, or none.
fn places(prj: &Project, conns: &[Connection], tag: &str, keep: bool, new: Option<&[ConnectionKey]>) -> Vec<Place> {
    let Some(cable) = prj.cable(tag) else { return Vec::new() };
    let cores = cores(prj, cable);
    let at = |name: &str| cores.iter().position(|c| c.name == name);
    let joins = |c: &Connection| new.is_some_and(|n| n.contains(&c.key));
    let mut seen = HashSet::new();
    let mut on: Vec<&Connection> = conns.iter().filter(|c| (c.cable == tag || joins(c)) && c.joint.is_empty() && seen.insert(c.key)).collect();
    on.sort_by_key(|c| {
        let p = c.a.world(prj).unwrap_or_default();
        (c.a.page, (p.x * 10.0) as i64, (p.y * 10.0) as i64)
    });
    let was: Vec<Option<usize>> = on.iter().map(|c| at(&c.core)).collect();
    // Reserved cores, those of rows whose connection is not drawn now, and cores a wire names by
    // itself (parallel cores) are left alone.
    let rows: HashMap<ConnectionKey, &str> = cable.core_rows.iter().filter_map(|r| Some((r.connection?, r.name.as_str()))).collect();
    let fixed: Vec<bool> = on.iter().map(|c| (new.is_some() && !joins(c)) || (!c.core.is_empty() && !rows.contains_key(&c.key))).collect();
    let mut closed: HashSet<usize> = cable.core_rows.iter().filter(|r| r.spare || r.connection.is_some_and(|k| !seen.contains(&k))).filter_map(|r| at(&r.name)).collect();
    closed.extend((0..on.len()).filter(|&i| fixed[i]).filter_map(|i| was[i]));
    let pairs = PairsAsked::new(prj);
    let asks: Vec<Asks> = on.iter().map(|c| asks(prj, &pairs, c)).collect();
    let fits = |i: usize, k: usize| misfit(&asks[i], &cores[k]).is_none();
    let mut stays: Vec<bool> = fixed.clone();
    let taken = loop {
        // The connection on each core. One that has to give way moves on to another core that fits.
        let mut taken: BTreeMap<usize, usize> = BTreeMap::new();
        if keep {
            for i in (0..on.len()).filter(|&i| !stays[i]) {
                if let Some(k) = was[i].filter(|&k| !closed.contains(&k) && fits(i, k)) {
                    taken.entry(k).or_insert(i);
                }
            }
        }
        for i in (0..on.len()).filter(|&i| !stays[i]) {
            if !taken.values().any(|&t| t == i) {
                settle(i, cores.len(), &|i, k| !closed.contains(&k) && fits(i, k), &mut taken, &mut HashSet::new());
            }
        }
        // One without a core that fits keeps the one it has, which no other gets then.
        let left: Vec<usize> = (0..on.len()).filter(|&i| !stays[i] && was[i].is_some() && !taken.values().any(|&t| t == i)).collect();
        if left.is_empty() {
            break taken;
        }
        for i in left {
            stays[i] = true;
            closed.extend(was[i]);
        }
    };
    let new: HashMap<usize, usize> = taken.into_iter().map(|(k, i)| (i, k)).collect();
    on.iter().enumerate().map(|(i, c)| {
        let core = new.get(&i).copied().or(was[i]);
        let ok = core.is_some_and(|k| fits(i, k));
        let why = || {
            let all: Vec<Option<Misfit>> = cores.iter().map(|k| misfit(&asks[i], k)).collect();
            // The nearest a core comes to it.
            [None, Some(Misfit::CrossSection), Some(Misfit::Color), Some(Misfit::Pair)].into_iter().find(|m| all.contains(m)).map_or(Misfit::Kind, |m| m.unwrap_or(Misfit::NoneFree))
        };
        Place { key: c.key, was: was[i].map(|k| cores[k].name.clone()), core: core.map(|k| cores[k].name.clone()), misfit: (!ok).then(why) }
    }).collect()
}

/// Puts connection `i` on the first core that fits, moving the one there on when it has another.
fn settle(i: usize, cores: usize, fits: &dyn Fn(usize, usize) -> bool, taken: &mut BTreeMap<usize, usize>, seen: &mut HashSet<usize>) -> bool {
    let free = (0..cores).find(|k| fits(i, *k) && !taken.contains_key(k));
    if let Some(k) = free {
        taken.insert(k, i);
        return true;
    }
    for k in (0..cores).filter(|k| fits(i, *k)) {
        if !seen.insert(k) {
            continue;
        }
        let other = taken[&k];
        if settle(other, cores, fits, taken, seen) {
            taken.insert(k, i);
            return true;
        }
    }
    false
}

/// Moves the connections as [`plan`] says. Colour and cross-section stay with their cores.
pub fn apply(prj: &mut Project, tag: &str, plan: &[Place]) {
    let Some(index) = prj.cables.iter().position(|c| c.tag == tag) else { return };
    let moving: Vec<&Place> = plan.iter().filter(|p| p.moves()).collect();
    for r in &mut prj.cables[index].core_rows {
        r.connection = r.connection.filter(|k| !moving.iter().any(|p| p.key == *k));
    }
    for p in moving {
        let Some(core) = &p.core else { continue };
        let id = if prj.cables[index].core_row(core).is_some() { 0 } else { prj.new_id() };
        if let Some(r) = prj.cables[index].core_row_mut(core, || id) {
            r.connection = Some(p.key);
        }
    }
}

/// The wires of the connections `keys` that carry no other connection and do not name the cable `tag` yet
/// (page index, wire id).
fn wires_of(prj: &Project, conns: &[Connection], tag: &str, keys: &[ConnectionKey]) -> Vec<(usize, u64)> {
    let on = |c: &&Connection| keys.contains(&c.key);
    let shared: HashSet<(usize, u64)> = conns.iter().filter(|c| !on(c)).flat_map(|c| c.wires.iter().copied()).collect();
    let own: HashSet<(usize, u64)> = conns.iter().filter(on).flat_map(|c| c.wires.iter().copied()).filter(|w| !shared.contains(w)).collect();
    let wires = prj.pages.iter().enumerate().flat_map(|(i, pg)| pg.wires.iter().map(move |w| (i, w)));
    wires.filter(|(i, w)| w.cable != tag && own.contains(&(*i, w.id))).map(|(i, w)| (i, w.id)).collect()
}

/// [`apply`] for connections new on the cable ([`plan_new`]): their wires name it, as those a definition line gives
/// a core do. `conns`: the connections of the project before.
pub fn apply_new(prj: &mut Project, conns: &[Connection], tag: &str, plan: &[Place]) {
    let keys: Vec<ConnectionKey> = plan.iter().filter(|p| p.moves()).map(|p| p.key).collect();
    let wires = wires_of(prj, conns, tag, &keys);
    name(prj, tag, &wires);
    apply(prj, tag, plan);
}

fn name(prj: &mut Project, tag: &str, wires: &[(usize, u64)]) {
    for (page, id) in wires {
        prj.pages[*page].wires.iter_mut().filter(|w| w.id == *id).for_each(|w| w.set_cable(tag));
    }
}

/// The connections of the wires `crossed` of the page `page` that are on no cable, in no harness and on no released page.
fn uncabled(prj: &Project, conns: &[Connection], page: usize, crossed: &[u64]) -> Vec<ConnectionKey> {
    let single = |c: &&Connection| c.joint.is_empty() && c.cable.is_empty() && c.harness.is_empty() && c.wires.iter().any(|w| w.0 == page && crossed.contains(&w.1)) && c.wires.iter().all(|w| !prj.pages[w.0].locked) && [c.a, c.b].iter().all(|at| !prj.pages[at.page].locked);
    conns.iter().filter(single).map(|c| c.key).filter(|k| prj.cables.iter().all(|c| c.core_of(*k).is_none())).collect()
}

/// The standard cable of the project ([`WireSettings::standard_cable`]) with the cores it states.
pub fn standard_cable(prj: &Project) -> Option<std::borrow::Cow<'_, Part>> {
    let number = Some(&prj.wire_settings.standard_cable).filter(|n| !n.is_empty())?;
    let part = crate::parts::find_part(prj, None, number)?;
    part.tech_value("Cores").is_some_and(|c| !c.trim().is_empty()).then_some(part)
}

/// Draws the cable definition line from `a` to `b` by hand and gives its id. Without a standard cable, or for a
/// cable the project has, as [`cabledef::add`]. With one, wires of a cable make the line one of the first cable it
/// crosses, whose free cores the other connections get; else a new cable `tag` (empty: the next free one) gets
/// those cores of the standard cable that fit a connection ([`plan`]) with their pairs, but neither its part nor its type.
pub fn draw(prj: &mut Project, page: usize, [a, b]: [P; 2], tag: &str) -> u64 {
    let Some(part) = standard_cable(prj).filter(|_| prj.cable(tag).is_none()).map(std::borrow::Cow::into_owned) else { return cabledef::add(prj, page, a, b, tag) };
    let conns = connections(prj, &Netlist::build(prj, true), &Netlist::build(prj, false));
    let crossed = cabledef::crossed_wires(&prj.pages[page], a, b);
    let of_wire = |w: &u64| conns.iter().find(|c| !c.cable.is_empty() && prj.cable(&c.cable).is_some() && c.wires.contains(&(page, *w))).map(|c| c.cable.clone());
    let found = if tag.is_empty() { crossed.iter().find_map(of_wire) } else { None };
    let keys = uncabled(prj, &conns, page, &crossed);
    if found.is_none() && keys.is_empty() {
        // Hoses, wires of a harness or without two ends.
        return cabledef::add(prj, page, a, b, tag);
    }
    let new = found.is_none();
    let cable = match found {
        Some(cable) => cable,
        None if tag.is_empty() => ops::add_cable(prj, &structure::Dt::of_page(&prj.pages[page]).structure()),
        None => {
            ops::add_cable_as(prj, tag);
            tag.to_string()
        }
    };
    if let Some(c) = prj.cables.iter_mut().find(|c| new && c.tag == cable) {
        c.cores = part.tech_value("Cores").unwrap_or_default().to_string();
        c.set_pairs(part.tech_value("Core pairs").unwrap_or_default().split_whitespace());
        c.cross_section = part.tech_value("Cross-section").unwrap_or_default().to_string();
    }
    let places = plan_new(prj, &conns, &cable, &keys);
    let used = |core: &str| places.iter().any(|p| p.core.as_deref() == Some(core));
    if let Some(c) = prj.cables.iter_mut().find(|c| new && c.tag == cable) {
        let names: Vec<String> = c.core_list().into_iter().filter(|n| used(n)).collect();
        c.order_cores(&names);
        // A core whose pair got no other connection is twisted with none of this cable.
        let pairs: Vec<String> = names.iter().map(|n| c.pair_of(n).to_string()).collect();
        c.set_pairs(pairs.iter().map(|p| if pairs.iter().filter(|o| *o == p).count() > 1 { p.as_str() } else { "" }));
    }
    apply_new(prj, &conns, &cable, &places);
    let shield = places.iter().filter_map(|p| p.core.as_deref()).any(|n| core_kind(n) == Kind::Shield);
    let id = prj.new_id();
    prj.pages[page].cable_defs.push(CableDef { id, a, b, cable, shield, ..Default::default() });
    id
}
