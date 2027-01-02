//! Automatic cable generation (roadmap F09.7): cables for the connections between two devices
//! that no cable carries, with their definition lines. What a run made is marked
//! ([`Cable::generated`], [`CableDef::generated`]), so that a further run with other settings
//! replaces it, while cables and lines made by hand are never changed.

use crate::cabledef;
pub use crate::cabledef::is_protective_core;
use crate::geom::{p, P};
use crate::model::connection::ConnectionKey;
use crate::model::*;
use crate::netlist::{Connection, PinRef};
use crate::production::cross_section_mm2;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The connections a run looks at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    /// Those between devices of different locations, in the whole project.
    #[default]
    Project,
    /// Those between devices of different locations, drawn on the pages with these ids.
    Pages(BTreeSet<u64>),
    /// Those from the devices with these tags to other devices, wherever they are.
    Devices(BTreeSet<String>),
    /// These connections.
    Connections(HashSet<ConnectionKey>),
}

/// The settings of a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub scope: Scope,
    /// A cable for each function (symbol) of a device behind the terminals, e.g. one for the
    /// motor and one for its brake; otherwise one per pair of devices.
    pub per_function: bool,
    /// Draw cable definition lines.
    pub draw: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { scope: Scope::Project, per_function: false, draw: true }
    }
}

/// A cable of a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    pub tag: String,
    pub from: String,
    pub to: String,
    /// The cores with the connections they carry, in the order of the drawing.
    pub cores: Vec<(String, ConnectionKey)>,
    pub cross_section: String,
    /// The cable is new; otherwise a generated one of an earlier run.
    pub new: bool,
    /// A new cable or one that got other connections or lines.
    pub changed: bool,
    /// Definition lines it has now.
    pub lines: usize,
}

/// What a run did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub cables: Vec<Made>,
    /// Generated cables of an earlier run that are gone.
    pub removed: Vec<String>,
    /// Generated cables left as they are: a released page shows them or a connection of theirs.
    pub released: Vec<String>,
    /// Connections without a cable left out, as they end on a released page.
    pub held: usize,
}

/// Two devices, the smaller tag first, and the function the cable is for (0: all).
type Group = (String, String, u64);

fn symbol(prj: &Project, at: PinRef) -> &SymbolInst {
    &prj.pages[at.page].symbols[at.sym]
}

/// The connection is a protective conductor: by its potential, a point named PE or the colour set on
/// its wires. The colour it has from the core it is on says nothing: the core can be the wrong one.
pub(crate) fn protective(prj: &Project, c: &Connection) -> bool {
    let named = |at: PinRef| symbol(prj, at).pins.get(at.pin).is_some_and(|l| l == "PE");
    let wire = |&(pi, id): &(usize, u64)| prj.pages.get(pi)?.wires.iter().find(|w| w.id == id);
    let colored = if c.cable.is_empty() { is_protective_core(&c.color) } else { c.wires.iter().filter_map(wire).any(|w| is_protective_core(&w.color)) };
    [&c.potential, &c.net].iter().any(|n| crate::potentials::is_protective(prj, n)) || colored || named(c.a) || named(c.b)
}

/// What a connection is, and so which cores it may be on: never on one of another kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Conductor,
    Protective,
    Shield,
}

fn is_shield(name: &str) -> bool {
    matches!(crate::potentials::normalize_color(name).as_str(), "SH" | "SHIELD" | "SCREEN")
}

/// The kind of a core designation.
pub fn core_kind(name: &str) -> Kind {
    if is_protective_core(name) {
        Kind::Protective
    } else if is_shield(name) {
        Kind::Shield
    } else {
        Kind::Conductor
    }
}

/// What the connection `c` is, by its potential, its wires and the points it joins, not by the core it is on.
pub fn kind_of(prj: &Project, c: &Connection) -> Kind {
    let label = |at: PinRef| symbol(prj, at).pins.get(at.pin).is_some_and(|l| is_shield(l));
    if protective(prj, c) {
        Kind::Protective
    } else if is_shield(&c.potential) || is_shield(&c.net) || label(c.a) || label(c.b) {
        Kind::Shield
    } else {
        Kind::Conductor
    }
}

/// The devices `c` joins, the smaller tag first.
fn pair(prj: &Project, c: &Connection) -> (String, String) {
    let (a, b) = (symbol(prj, c.a).tag.clone(), symbol(prj, c.b).tag.clone());
    if a < b { (a, b) } else { (b, a) }
}

fn qualifies(prj: &Project, c: &Connection, scope: &Scope) -> bool {
    let (from, to) = pair(prj, c);
    if from.is_empty() || to.is_empty() || from == to {
        return false;
    }
    let location = |tag: &str| crate::structure::Dt::parse(tag).location;
    let apart = || !location(&from).is_empty() && !location(&to).is_empty() && location(&from) != location(&to);
    match scope {
        Scope::Connections(keys) => keys.contains(&c.key),
        // One of a harness has its line already.
        _ if !c.harness.is_empty() => false,
        Scope::Project => apart(),
        Scope::Pages(ids) => {
            let on = |page: usize| prj.pages.get(page).is_some_and(|pg| ids.contains(&pg.id));
            apart() && (on(c.a.page) || on(c.b.page) || c.wires.iter().any(|w| on(w.0)))
        }
        Scope::Devices(tags) => tags.contains(&from) || tags.contains(&to),
    }
}

/// The function the cable of `c` is for: the symbol at the end that is no terminal, where the
/// other one is.
fn function(prj: &Project, c: &Connection) -> u64 {
    let [a, b] = [c.a, c.b].map(|at| (symbol(prj, at).id, crate::strips::is_terminal(prj, symbol(prj, at))));
    match (a, b) {
        ((_, true), (id, false)) | ((id, false), (_, true)) => id,
        _ => 0,
    }
}

/// The ids of the symbols on released pages: what core their connections are on is part of the release.
fn released_symbols(prj: &Project) -> HashSet<u64> {
    prj.pages.iter().filter(|pg| pg.locked).flat_map(|pg| &pg.symbols).map(|s| s.id).collect()
}

/// The generated cables that belong to released pages ([`crate::ops::released_cables`]).
fn released(prj: &Project) -> BTreeSet<String> {
    let released = crate::ops::released_cables(prj);
    prj.cables.iter().filter(|c| c.generated && released.contains(&c.tag)).map(|c| c.tag.clone()).collect()
}

/// Makes the cables of the connections `conns` ([`crate::netlist::connections`] of `prj`) that
/// `o` takes. The generated cables between the same two devices are replaced: they keep their
/// tag, part, length and texts as long as they carry a connection.
pub fn generate(prj: &mut Project, conns: &[Connection], o: &Options) -> Outcome {
    let released = released(prj);
    let drawn: Vec<&Connection> = conns.iter().filter(|c| c.joint.is_empty()).collect();
    let earlier: HashSet<String> = prj.cables.iter().filter(|c| c.generated && !released.contains(&c.tag)).map(|c| c.tag.clone()).collect();
    let fixed = released_symbols(prj);
    let (held, taken): (Vec<&Connection>, Vec<&Connection>) = drawn.iter().copied().filter(|c| (c.cable.is_empty() || earlier.contains(&c.cable)) && qualifies(prj, c, &o.scope))
        .partition(|c| [c.a, c.b].iter().any(|at| fixed.contains(&symbol(prj, *at).id)));
    // The other connections of the generated cables between these devices come along.
    let pairs: HashSet<(String, String)> = taken.iter().map(|c| pair(prj, c)).collect();
    let keys: HashSet<ConnectionKey> = taken.iter().map(|c| c.key).collect();
    let along = drawn.iter().copied().filter(|c| earlier.contains(&c.cable) && !keys.contains(&c.key) && pairs.contains(&pair(prj, c)));
    let mut groups: BTreeMap<Group, Vec<&Connection>> = BTreeMap::new();
    for c in taken.iter().copied().chain(along) {
        let (from, to) = pair(prj, c);
        let list = groups.entry((from, to, if o.per_function { function(prj, c) } else { 0 })).or_default();
        // shortcut: parallel connections share a key (plan 2.20, question 9), so they get one core; give each its own once the key has an occurrence.
        if !list.iter().any(|k| k.key == c.key) {
            list.push(c);
        }
    }
    let place = |c: &Connection| {
        let at = c.a.world(prj).unwrap_or_default();
        (c.a.page, (at.x * 10.0) as i64, (at.y * 10.0) as i64)
    };
    let mut groups: Vec<(Group, Vec<&Connection>)> = groups.into_iter().collect();
    for (_, list) in &mut groups {
        list.sort_by_key(|c| (protective(prj, c), place(c)));
    }
    groups.sort_by_key(|(g, list)| (list.iter().map(|c| place(c)).min(), g.clone()));
    let old = reused(&groups, &earlier, prj);
    let mut out = Outcome { released: released.into_iter().collect(), held: held.len(), ..Default::default() };
    // Replaced and not used again, or without a connection that is still drawn.
    let used: HashSet<&String> = old.iter().flatten().collect();
    let alive: HashMap<&str, bool> = drawn.iter().filter(|c| earlier.contains(&c.cable)).fold(HashMap::new(), |mut m, c| {
        *m.entry(c.cable.as_str()).or_default() |= !pairs.contains(&pair(prj, c));
        m
    });
    let gone: Vec<String> = prj.cables.iter().map(|c| &c.tag).filter(|t| earlier.contains(*t) && !used.contains(t)).filter(|t| match alive.get(t.as_str()) {
        Some(elsewhere) => !elsewhere,
        None => o.scope == Scope::Project,
    }).cloned().collect();
    let kinds: HashMap<ConnectionKey, Kind> = groups.iter().flat_map(|g| &g.1).map(|c| (c.key, kind_of(prj, c))).collect();
    for tag in gone {
        remove(prj, &tag);
        out.removed.push(tag);
    }
    let wires = Wires::of(conns);
    for ((_, list), old) in groups.iter().zip(old) {
        out.cables.push(make(prj, list, old, &kinds, &wires, o.draw));
    }
    out
}

/// The generated cable each group takes over: the one that carries most of its connections.
fn reused(groups: &[(Group, Vec<&Connection>)], earlier: &HashSet<String>, prj: &Project) -> Vec<Option<String>> {
    let mut free: Vec<&String> = prj.cables.iter().map(|c| &c.tag).filter(|t| earlier.contains(*t)).collect();
    groups.iter().map(|(_, list)| {
        let carried = |tag: &String| list.iter().filter(|c| &c.cable == tag).count();
        let best = (0..free.len()).filter(|&i| carried(free[i]) > 0).max_by_key(|&i| (carried(free[i]), std::cmp::Reverse(i)))?;
        Some(free.remove(best).clone())
    }).collect()
}

fn make(prj: &mut Project, list: &[&Connection], old: Option<String>, kinds: &HashMap<ConnectionKey, Kind>, wires: &Wires, draw: bool) -> Made {
    let new = old.is_none();
    let tag = old.unwrap_or_else(|| {
        let at = list[0].wires.first().map_or(list[0].a.page, |w| w.0);
        let tag = crate::ops::add_cable(prj, &crate::structure::Dt::of_page(&prj.pages[at]).structure());
        if let Some(c) = prj.cables.iter_mut().find(|c| c.tag == tag) {
            (c.generated, c.cores, c.cross_section) = (true, String::new(), String::new());
        }
        tag
    });
    let index = prj.cables.iter().position(|c| c.tag == tag).expect("the cable just added or found");
    let keys: Vec<(ConnectionKey, Kind)> = list.iter().map(|c| (c.key, kinds[&c.key])).collect();
    let same = !new && carries(&prj.cables[index], &keys);
    if !same {
        // A connection moved here leaves the generated cable it was on.
        for r in prj.cables.iter_mut().filter(|c| c.generated && c.tag != tag).flat_map(|c| &mut c.core_rows) {
            r.connection = r.connection.filter(|k| !keys.iter().any(|n| n.0 == *k));
        }
        assign(prj, index, &keys);
        let needed = list.iter().map(|c| c.cross_section.as_str()).filter(|t| !t.is_empty()).max_by(|a, b| mm2(a).total_cmp(&mm2(b)));
        let cable = &mut prj.cables[index];
        // Never a thinner cable than its connections need; a part has the cross-section it has.
        if let Some(cs) = needed.filter(|cs| cable.cross_section.is_empty() || cable.part.is_empty() && mm2(cs) > mm2(&cable.cross_section)) {
            cable.cross_section = cs.to_string();
        }
    }
    let before = lines_of(prj, &tag);
    if !same || !draw {
        clear_drawing(prj, &tag);
    }
    if draw {
        draw_lines(prj, &tag, list, wires);
    }
    let after = lines_of(prj, &tag);
    let cable = &prj.cables[index];
    let [from, to] = crate::cable_ends::of_connection(prj, Some(cable), list[0]).map(|at| symbol(prj, at).tag.clone());
    Made {
        from,
        to,
        cores: list.iter().filter_map(|c| cable.core_of(c.key).map(|r| (r.name.clone(), c.key))).collect(),
        cross_section: cable.cross_section.clone(),
        new,
        changed: !same || before != after,
        lines: after.len(),
        tag,
    }
}

fn mm2(text: &str) -> f64 {
    cross_section_mm2(text).map_or(0.0, f64::from)
}

fn lines_of(prj: &Project, tag: &str) -> Vec<u64> {
    prj.pages.iter().flat_map(|pg| &pg.cable_defs).filter(|d| d.cable == tag).map(|d| d.id).collect()
}

/// Whether a connection of `kind` may be on the core `core`: only a protective conductor on a protective one and
/// only a shield on a shield. A cable without a core for them carries them on its conductors.
fn may_carry(core: &str, kind: Kind) -> bool {
    matches!(core_kind(core), Kind::Conductor) || core_kind(core) == kind
}

/// The cores of `cable` carry the connections `keys` and no others, each one it may be on.
fn carries(cable: &Cable, keys: &[(ConnectionKey, Kind)]) -> bool {
    let names = cable.core_list();
    let carried: HashSet<ConnectionKey> = cable.core_rows.iter().filter(|r| names.contains(&r.name)).filter_map(|r| r.connection).collect();
    let wrong = |r: &line::Core| keys.iter().any(|k| !may_carry(&r.name, k.1) && r.connection == Some(k.0));
    carried.len() == keys.len() && keys.iter().all(|k| carried.contains(&k.0)) && !cable.core_rows.iter().any(wrong)
}

/// Puts the connections `keys` (with what each is) on the cores of the
/// cable: one that has a core keeps it, the others take the free cores in their order, the first
/// protective conductor the green-yellow one, a shield a shield core. A core missing is added.
fn assign(prj: &mut Project, index: usize, keys: &[(ConnectionKey, Kind)]) {
    for r in &mut prj.cables[index].core_rows {
        // No other conductor keeps a protective or a shield core.
        r.connection = r.connection.filter(|k| keys.iter().any(|n| n.0 == *k && may_carry(&r.name, n.1)));
    }
    let mut names = prj.cables[index].core_list();
    let part = !prj.cables[index].part.is_empty();
    for (key, kind) in keys {
        let pe = *kind == Kind::Protective;
        let cable = &prj.cables[index];
        if cable.core_of(*key).is_some_and(|r| names.contains(&r.name)) {
            continue;
        }
        let free = |n: &&String| cable.core_row(n).is_none_or(|r| r.connection.is_none() && !r.spare);
        let of = |kind: Kind| names.iter().filter(free).find(|n| core_kind(n) == kind).cloned();
        let core = of(*kind).or_else(|| (*kind == Kind::Shield).then(|| of(Kind::Conductor)).flatten());
        let core = core.unwrap_or_else(|| {
            let name = if pe && !names.iter().any(|n| is_protective_core(n)) {
                "GNYE".to_string()
            } else {
                (1..).map(|i| i.to_string()).find(|n| !names.contains(n)).expect("a number without end")
            };
            // The protective conductor stays the last one.
            let at = names.last().filter(|n| is_protective_core(n)).map_or(names.len(), |_| names.len() - 1);
            names.insert(at, name.clone());
            name
        });
        prj.cables[index].order_cores(&names);
        for r in prj.cables[index].core_rows.iter_mut().filter(|r| r.connection == Some(*key)) {
            r.connection = None;
        }
        let id = if prj.cables[index].core_row(&core).is_some() { 0 } else { prj.new_id() };
        if let Some(row) = prj.cables[index].core_row_mut(&core, || id) {
            row.connection = Some(*key);
        }
    }
    // Without a part the cable has the cores it needs.
    if !part {
        let cable = &mut prj.cables[index];
        cable.core_rows.retain(|r| r.connection.is_some() || r.spare || !r.color.is_empty() || !r.cross_section.is_empty());
        names.retain(|n| cable.core_row(n).is_some());
        cable.order_cores(&names);
    }
}

/// Removes the generated definition lines of the cable; its wires no longer name it, except
/// those a line drawn by hand crosses.
fn clear_drawing(prj: &mut Project, tag: &str) {
    let shown = |pg: &Page| pg.cable_defs.iter().any(|d| d.cable == tag) || pg.wires.iter().any(|w| w.cable == tag);
    for pg in prj.pages.iter_mut().filter(|pg| shown(pg)) {
        pg.cable_defs.retain(|d| !(d.generated && d.cable == tag));
        let kept: HashSet<u64> = pg.cable_defs.iter().filter(|d| d.cable == tag).flat_map(|d| cabledef::crossed_wires(pg, d.a, d.b)).collect();
        for w in pg.wires.iter_mut().filter(|w| w.cable == tag && w.core.is_empty() && !kept.contains(&w.id)) {
            w.set_cable("");
            (w.core_offset, w.cable_offset) = (None, None);
        }
    }
}

/// The connection each wire is on alone, `None` where it is on several of a net.
struct Wires(HashMap<(usize, u64), Option<ConnectionKey>>);

impl Wires {
    fn of(conns: &[Connection]) -> Wires {
        // The connections of a net share one list of wires, which is read once and not for each of them.
        let mut lists: HashMap<*const (usize, u64), (&Connection, bool)> = HashMap::new();
        for c in conns {
            let (first, alone) = lists.entry(c.wires.as_ptr()).or_insert((c, true));
            *alone &= first.key == c.key;
        }
        let mut out: HashMap<(usize, u64), Option<ConnectionKey>> = HashMap::new();
        for (first, alone) in lists.into_values() {
            let key = alone.then_some(first.key);
            for w in first.wires.iter() {
                let on = out.entry(*w).or_insert(key);
                *on = on.filter(|k| Some(*k) == key);
            }
        }
        Wires(out)
    }

    /// The connection of a wire that is on this one alone.
    fn only(&self, wire: (usize, u64)) -> Option<ConnectionKey> {
        self.0.get(&wire).copied().flatten()
    }
}

/// Draws definition lines of the cable over the wires of `list` that none of its lines crosses
/// yet: each over as many neighbouring wires as it can cross without one of another cable.
fn draw_lines(prj: &mut Project, tag: &str, list: &[&Connection], wires: &Wires) {
    let keys: HashSet<ConnectionKey> = list.iter().map(|c| c.key).collect();
    let mut open = keys.clone();
    for (pi, pg) in prj.pages.iter().enumerate() {
        for d in pg.cable_defs.iter().filter(|d| d.cable == tag) {
            for id in cabledef::crossed_wires(pg, d.a, d.b) {
                if let Some(k) = wires.only((pi, id)) {
                    open.remove(&k);
                }
            }
        }
    }
    let pages: BTreeSet<usize> = list.iter().flat_map(|c| c.wires.iter().map(|w| w.0)).collect();
    for pi in pages {
        while !open.is_empty() && !prj.pages[pi].locked {
            let free = |w: &Wire| wires.only((pi, w.id)).filter(|k| open.contains(k) && (w.cable.is_empty() || w.cable == tag) && w.bend.is_none());
            let Some(cut) = best_cut(&prj.pages[pi], free) else { break };
            let id = prj.new_id();
            let pg = &mut prj.pages[pi];
            for w in pg.wires.iter_mut().filter(|w| cut.wires.contains(&w.id)) {
                w.set_cable(tag);
                (w.core_offset, w.cable_offset) = (None, None);
                if let Some(k) = wires.only((pi, w.id)) {
                    open.remove(&k);
                }
            }
            pg.cable_defs.push(CableDef { id, a: cut.a, b: cut.b, cable: tag.into(), generated: true, ..Default::default() });
        }
    }
}

struct Cut {
    a: P,
    b: P,
    wires: Vec<u64>,
}

/// How far a definition line reaches beyond its first wire, in millimetres.
const REACH: f32 = 2.0;
/// And beyond its last one, where the cable's texts stand: room for the text of the last core.
const LABEL_REACH: f32 = 8.0;

/// The straight line over the most neighbouring wires that `free` gives a connection for, one
/// of each connection.
fn best_cut(page: &Page, free: impl Fn(&Wire) -> Option<ConnectionKey>) -> Option<Cut> {
    let mut best: Option<Cut> = None;
    // Across vertical wires, then across horizontal ones: `along` runs with the wires, `over` with the line.
    for vertical in [true, false] {
        let split = |q: P| if vertical { (q.y, q.x) } else { (q.x, q.y) };
        let at = |along: f32, over: f32| if vertical { p(over, along) } else { p(along, over) };
        let straight = |w: &Wire| {
            let ((a0, o0), (a1, o1)) = (split(w.a), split(w.b));
            ((o0 - o1).abs() < 0.01 && (a0 - a1).abs() > 2.0).then_some((a0.min(a1), a0.max(a1), o0))
        };
        let own: Vec<(f32, f32, f32, ConnectionKey, u64)> = page.wires.iter().filter_map(|w| straight(w).zip(free(w)).map(|((lo, hi, o), k)| (lo, hi, o, k, w.id))).collect();
        let mut places: Vec<f32> = own.iter().map(|s| (s.0 + s.1) / 2.0).collect();
        // The middle of what each wire has in common with its neighbours.
        places.extend(own.iter().flat_map(|s| own.iter().map(move |t| (s.0.max(t.0), s.1.min(t.1)))).filter(|(lo, hi)| hi - lo > 2.0).map(|(lo, hi)| (lo + hi) / 2.0));
        places.sort_by(f32::total_cmp);
        places.dedup_by(|a, b| (*a - *b).abs() < 0.1);
        for along in places {
            let (lo, hi) = own.iter().fold((f32::MAX, f32::MIN), |(lo, hi), s| (lo.min(s.2), hi.max(s.2)));
            // Everything on the way, in its order, with the connection of the wires to take.
            let whole = (at(along, lo - 2.0 * LABEL_REACH), at(along, hi + 2.0 * LABEL_REACH));
            let mut met: Vec<(f32, Option<(ConnectionKey, u64)>)> = page.wires.iter().filter_map(|w| {
                let (t, _) = cabledef::wire_crossing(w, whole.0, whole.1)?;
                let taken = own.iter().find(|s| s.4 == w.id && s.0 + 1.0 <= along && along <= s.1 - 1.0);
                Some((lo - 2.0 * LABEL_REACH + t * (hi - lo + 4.0 * LABEL_REACH), taken.map(|s| (s.3, s.4))))
            }).collect();
            met.sort_by(|a, b| a.0.total_cmp(&b.0));
            for start in 0..met.len() {
                let mut seen = HashSet::new();
                let run = met[start..].iter().take_while(|m| m.1.is_some_and(|(k, _)| seen.insert(k))).count();
                if run == 0 || best.as_ref().is_some_and(|b| b.wires.len() >= run) {
                    continue;
                }
                let end = start + run - 1;
                // Half the way to a wire beside, at most.
                let before = start.checked_sub(1).map_or(REACH, |i| REACH.min((met[start].0 - met[i].0) / 2.0));
                let after = met.get(end + 1).map_or(LABEL_REACH, |m| LABEL_REACH.min((m.0 - met[end].0) / 2.0));
                best = Some(Cut {
                    a: at(along, met[start].0 - before),
                    b: at(along, met[end].0 + after),
                    wires: met[start..=end].iter().filter_map(|m| m.1.map(|t| t.1)).collect(),
                });
            }
        }
    }
    best
}

/// Removes the cable with its generated lines; a line drawn by hand stays without a cable.
fn remove(prj: &mut Project, tag: &str) {
    clear_drawing(prj, tag);
    if let Some(i) = prj.cables.iter().position(|c| c.tag == tag) {
        crate::ops::remove_cable(prj, i);
    }
}

/// Removes the generated cables, with `tags` only these; those a released page shows stay.
/// Returns the tags removed and those that stay.
pub fn delete(prj: &mut Project, tags: Option<&BTreeSet<String>>) -> (Vec<String>, Vec<String>) {
    let released = released(prj);
    let all = prj.cables.iter().filter(|c| c.generated && tags.is_none_or(|t| t.contains(&c.tag))).map(|c| c.tag.clone());
    let (stay, gone): (Vec<String>, Vec<String>) = all.partition(|t| released.contains(t));
    for tag in &gone {
        remove(prj, tag);
    }
    (gone, stay)
}

/// Makes the generated cables manual ones, with `tags` only these: later runs leave them alone.
/// Returns their tags and those that stay generated, as a released page shows them.
pub fn keep(prj: &mut Project, tags: Option<&BTreeSet<String>>) -> (Vec<String>, Vec<String>) {
    let released = released(prj);
    let (mut kept, mut stay) = (Vec::new(), Vec::new());
    for c in prj.cables.iter_mut().filter(|c| c.generated && tags.is_none_or(|t| t.contains(&c.tag))) {
        if released.contains(&c.tag) {
            stay.push(c.tag.clone());
            continue;
        }
        c.generated = false;
        kept.push(c.tag.clone());
    }
    let own = |d: &CableDef| d.generated && kept.contains(&d.cable);
    for pg in prj.pages.iter_mut().filter(|pg| pg.cable_defs.iter().any(own)) {
        for d in pg.cable_defs.iter_mut().filter(|d| own(d)) {
            d.generated = false;
        }
    }
    (kept, stay)
}
