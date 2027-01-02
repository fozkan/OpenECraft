//! Optimising terminals drawn in pieces (roadmap F08.9): the drawings of a strip that are connected with one another are
//! collected into complete terminals, each with as many wired connection points as its part has, and get the designations of
//! these points. No potential is parted: where one terminal becomes several, a jumper takes the place of the piece. The nets
//! before and after are compared; a run that would change them is refused.

use crate::member_numbers;
use crate::model::jumper_links;
use crate::model::member_numbering::Numbering;
use crate::model::*;
use crate::netlist::{Connection, Netlist};
use crate::parts::{self, PartsDb};
use crate::strips::{self, distributed, Terminal};
use crate::{placement_ops, placements};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// What the terminals of one kind get: normal, N, PE and shield terminals can have a part each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Class {
    Normal,
    N,
    Pe,
    Shield,
}

/// How [`optimize`] collects the drawings.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// The part the terminals of a class get; without one they keep theirs.
    pub parts: BTreeMap<Class, String>,
    /// How many connection points a terminal has whose part names none.
    pub points: Option<usize>,
    /// Only terminals of one designation are put together and none is taken apart; else all that are connected are
    /// collected anew and numbered by `rule`.
    pub keep_designations: bool,
    /// Connection points keep their designations and only those without one get one.
    pub keep_points: bool,
    /// Terminals connected with one another stand side by side on the strip.
    pub unite: bool,
    /// With `unite` the PE terminals too.
    pub unite_pe: bool,
    pub rule: Numbering,
}

/// What a user has entered stays unless they ask otherwise: the designations, those of the connection points and the order
/// of the strip.
impl Default for Options {
    fn default() -> Options {
        Options { parts: BTreeMap::new(), points: None, keep_designations: true, keep_points: true, unite: false, unite_pe: false, rule: Numbering::default() }
    }
}

/// A terminal [`optimize`] left as it is, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Left {
    pub id: u64,
    pub key: String,
    pub why: String,
}

/// A terminal as [`optimize`] made it.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub id: u64,
    pub key: String,
    /// The designations its drawings had, each once.
    pub was: Vec<String>,
    /// How often it is drawn.
    pub drawings: usize,
    /// The designations of its connection points, drawing by drawing.
    pub points: Vec<String>,
    pub part: String,
    /// Whether anything of it is different from before.
    pub changed: bool,
}

/// What [`optimize`] did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Optimized {
    /// The optimised terminals, in strip order.
    pub made: Vec<Made>,
    /// Whether the order of the terminals on the strip changed.
    pub sorted: bool,
    /// The jumpers made where a terminal was taken apart.
    pub new_jumpers: usize,
    pub left: Vec<Left>,
}

/// Terminals with the same key can be put together.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    net: usize,
    class: Class,
    /// Connection points of the symbol.
    pins: usize,
    /// The most wired connection points of one terminal.
    limit: usize,
    names: Vec<String>,
    /// The part each has of its own, where the class gets none.
    part: String,
    /// The main terminal of the area with a part it stands in.
    area: Option<u64>,
    /// With kept designations.
    label: Option<String>,
    /// The safety circuits it is wired to ([`Circuits`]).
    circuits: BTreeSet<String>,
}

/// A drawing of a terminal: its page and the id of its symbol.
type Drawing = (usize, u64);

/// The connection points (symbol, point) nothing is connected to.
type Loose = HashSet<(u64, usize)>;

/// The drawings of one terminal, the terminal itself first.
type Drawings = Vec<Drawing>;

/// Drawings that stay together: a whole terminal with its pieces, or one of them.
struct Unit {
    drawings: Drawings,
    wired: usize,
    /// The terminal it was of.
    of: u64,
}

fn class_of(prj: &Project, s: &SymbolInst) -> Class {
    match strips::terminal_type(prj, s) {
        "PE" => Class::Pe,
        "N" => Class::N,
        "Shield" => Class::Shield,
        _ => Class::Normal,
    }
}

fn symbol(prj: &Project, (page, id): Drawing) -> &SymbolInst {
    prj.pages[page].symbols.iter().find(|s| s.id == id).expect("a drawing of this project")
}

fn symbol_mut(prj: &mut Project, (page, id): Drawing) -> &mut SymbolInst {
    prj.pages[page].symbols.iter_mut().find(|s| s.id == id).expect("a drawing of this project")
}

/// The connection points of a drawing something is connected to.
fn wired_pins(prj: &Project, loose: &Loose, at: Drawing) -> Vec<usize> {
    let s = symbol(prj, at);
    let count = prj.symbol(&s.sym).map_or(0, |d| d.pins.len());
    let left_free = |pin: usize| s.pins.get(pin).is_some_and(|d| s.values.unused_pins().split_whitespace().any(|u| u == d));
    (0..count).filter(|&pin| !loose.contains(&(s.id, pin)) && !left_free(pin)).collect()
}

/// The channels of the safety functions the devices are in, to keep the terminals of different ones apart.
struct Circuits<'a> {
    of_device: HashMap<String, BTreeSet<String>>,
    /// The symbols wired to each symbol.
    wired: HashMap<u64, Vec<&'a SymbolInst>>,
}

impl<'a> Circuits<'a> {
    fn new(prj: &'a Project, conns: &[Connection]) -> Circuits<'a> {
        let mut of_device: HashMap<String, BTreeSet<String>> = HashMap::new();
        for f in &prj.electrical.safety {
            for (n, s) in f.subsystems.iter().enumerate() {
                for (channel, devices) in [(1, &s.devices), (2, &s.channel2)] {
                    for d in devices {
                        of_device.entry(d.to_string()).or_default().insert(format!("{}|{n}|{channel}", f.name));
                    }
                }
            }
        }
        let mut wired: HashMap<u64, Vec<&SymbolInst>> = HashMap::new();
        for c in conns {
            let (a, b) = (&prj.pages[c.a.page].symbols[c.a.sym], &prj.pages[c.b.page].symbols[c.b.sym]);
            wired.entry(a.id).or_default().push(b);
            wired.entry(b.id).or_default().push(a);
        }
        Circuits { of_device, wired }
    }

    /// The circuits of the devices wired to the drawing `id`, through other terminals too; `stop`: the drawings collected,
    /// which have circuits of their own.
    fn of(&self, prj: &Project, id: u64, stop: &HashSet<u64>) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let (mut seen, mut next) = (HashSet::from([id]), vec![id]);
        while let Some(at) = next.pop() {
            for s in self.wired.get(&at).into_iter().flatten().filter(|s| !stop.contains(&s.id)) {
                if !seen.insert(s.id) {
                    continue;
                }
                let own = prj.device_own(&s.tag, "device.safety_function").map(|f| f.trim().to_string()).filter(|f| !f.is_empty());
                let known = self.of_device.get(&s.tag);
                out.extend(known.into_iter().flatten().cloned());
                // A function only named at the device says nothing of the channel.
                out.extend(own.filter(|_| known.is_none()));
                if s.is_piece() || strips::is_terminal(prj, s) {
                    next.push(s.id);
                }
            }
        }
        out
    }
}

/// Why terminal `t` with the drawings `drawings` cannot take part.
fn refusal(prj: &Project, strip: &str, list: &[Terminal], t: &Terminal, drawings: &[Drawing]) -> Option<String> {
    let s = &prj.pages[t.page].symbols[t.sym];
    // The levels above it can be on no page yet.
    let above = |s: &SymbolInst| s.id != t.id && s.block == t.id;
    if t.level > 1 || list.iter().any(|o| above(&prj.pages[o.page].symbols[o.sym])) || prj.unplaced_functions().any(above) {
        return Some(tr("it is a level of a multi-level terminal").into());
    }
    if s.opened {
        return Some(tr("it is open").into());
    }
    if strips::placed_in(prj, strip, &t.key).is_some() {
        return Some(tr("it is placed by itself in the panel layout").into());
    }
    let shown = (0..prj.pages.len()).filter(|&i| prj.pages[i].symbols.iter().any(|s| s.function == t.id));
    placement_ops::released(prj, drawings.iter().map(|d| d.0).chain(shown)).err()
}

/// Optimises the terminals `only` of `strip` (ids of terminals or pieces), or all that are drawn in pieces when it is empty.
/// `nl`: the nets with the terminals closed; `conns`: the connections, for the numbering. After an error the
/// project may be half changed: run it on a copy.
pub fn optimize(prj: &mut Project, db: &PartsDb, (nl, conns): (&Netlist, &[Connection]), strip: &str, only: &[u64], o: &Options) -> Result<Optimized, String> {
    for number in o.parts.values() {
        let part = parts::find_part(prj, Some(db), number).ok_or_else(|| tr_fmt!("Unknown part: {}", number))?;
        if !strips::is_terminal_part(&part) {
            return Err(tr_fmt!("{} is not a terminal part", number));
        }
        if part.functions.iter().any(|f| !f.designation.trim().is_empty()) {
            return Err(tr_fmt!("Part {} names the designation of its terminal; all terminals that get it would be one", number));
        }
        if distributed::points_of(prj, db, number).is_empty() {
            return Err(tr_fmt!("Part {} names no connection points of a single terminal", number));
        }
    }
    let list = strips::terminals(prj, strip);
    let pieces = prj.pieces();
    let mut chosen: HashSet<u64> = HashSet::new();
    for &id in only {
        let terminal = prj.function_id(id).unwrap_or(id);
        if !list.iter().any(|t| t.id == terminal) {
            return Err(tr_fmt!("No terminal {} on strip {}", id, strip));
        }
        chosen.insert(terminal);
    }
    let loose: Loose = nl.unconnected.iter().map(|&(_, id, pin)| (id, pin)).collect();
    let takes_part = |t: &Terminal| if only.is_empty() { pieces.contains_key(&t.id) } else { chosen.contains(&t.id) };
    let taking: Vec<&Terminal> = list.iter().filter(|t| takes_part(t)).collect();
    let (groups, left) = grouped(prj, db, (nl, conns, &loose), strip, &list, &taking, o);
    let before = Before::of(prj, &groups, &list);
    let mut out = Optimized { left, ..Optimized::default() };
    // The order is on the symbols: on a released page it stays, and so does that of the strip.
    let released = |t: &Terminal| placement_ops::released(prj, [t.page]).is_err();
    let fixed = list.iter().any(released);
    let mut order: Vec<u64> = list.iter().map(|t| t.id).collect();
    let made: Vec<Vec<Drawings>> = groups.iter().map(|(key, units)| collected(units, key.limit)).collect();
    let gone = regroup(prj, &made, &mut order)?;
    follow(prj, strip, &gone);
    for ((key, _), terminals) in groups.iter().zip(&made) {
        for drawings in terminals {
            name_points(prj, &loose, drawings, &key.names, o.keep_points);
            if let Some(number) = o.parts.get(&key.class) {
                give_part(prj, db, strip, drawings[0], number);
            }
        }
    }
    let heads: Vec<Vec<u64>> = made.iter().map(|terminals| terminals.iter().map(|d| d[0].1).collect()).collect();
    if o.unite && !fixed && !strips::areas::any_part(prj, strip) {
        unite(&mut order, &groups, &heads, o.unite_pe);
    }
    if !fixed {
        put_in_order(prj, strip, &order);
    }
    let all: HashSet<u64> = heads.iter().flatten().copied().collect();
    if !o.keep_designations && !all.is_empty() {
        let ids: Vec<u64> = order.iter().copied().filter(|id| all.contains(id)).collect();
        let changes = member_numbers::plan_terminals(prj, nl, conns, strip, &ids, &o.rule)?;
        if fixed {
            for c in &changes {
                c.symbols.iter().for_each(|&(page, _, id)| symbol_mut(prj, (page, id)).label = c.new.clone());
            }
        } else {
            member_numbers::put_terminals(prj, strip, &changes, o.rule.sort);
        }
    }
    // Those of one net, whatever else keeps them apart.
    let mut nets: BTreeMap<usize, Vec<u64>> = BTreeMap::new();
    for ((key, _), ids) in groups.iter().zip(&heads) {
        nets.entry(key.net).or_default().extend(ids);
    }
    out.new_jumpers = rejoin(prj, strip, nets.values());
    same_nets(strip, nl, &Netlist::build(prj, true))?;
    (out.made, out.sorted) = before.compared(prj, strip, &all);
    Ok(out)
}

/// Refuses the run on `strip` where the connection points are not on the same nets after it as before.
fn same_nets(strip: &str, before: &Netlist, after: &Netlist) -> Result<(), String> {
    let (mut new, mut old) = (HashMap::new(), HashMap::new());
    for (point, &net) in &before.pin_net {
        let Some(&now) = after.pin_net.get(point) else {
            return Err(tr_fmt!("{}: not optimized, nothing is changed: a potential would be parted", strip));
        };
        if *new.entry(net).or_insert(now) != now {
            return Err(tr_fmt!("{}: not optimized, nothing is changed: a potential would be parted", strip));
        }
        if *old.entry(now).or_insert(net) != net {
            return Err(tr_fmt!("{}: not optimized, nothing is changed: two potentials would be connected", strip));
        }
    }
    Ok(())
}

/// What the drawings were, to say what changed.
struct Before {
    order: Vec<u64>,
    /// By the id of the drawing: the terminal it was of, its designation, its connection points and the part.
    drawings: HashMap<u64, (u64, String, Vec<String>, String)>,
}

impl Before {
    fn of(prj: &Project, groups: &[(Key, Vec<Unit>)], list: &[Terminal]) -> Before {
        let units = groups.iter().flat_map(|(_, units)| units);
        let drawings = units.flat_map(|u| &u.drawings).map(|&d| (d.1, shown(prj, d))).collect();
        Before { order: list.iter().map(|t| t.id).collect(), drawings }
    }

    fn compared(&self, prj: &Project, strip: &str, all: &HashSet<u64>) -> (Vec<Made>, bool) {
        let list = strips::terminals(prj, strip);
        let pieces = prj.pieces();
        let made = list.iter().filter(|t| all.contains(&t.id)).map(|t| {
            let further = pieces.get(&t.id).into_iter().flatten().map(|&(page, sym)| (page, prj.pages[page].symbols[sym].id));
            let drawings: Drawings = std::iter::once((t.page, t.id)).chain(further).collect();
            let mut was: Vec<String> = Vec::new();
            let mut changed = false;
            for d in &drawings {
                let old = self.drawings.get(&d.1);
                changed |= old != Some(&shown(prj, *d));
                was.extend(old.map(|o| o.1.clone()).filter(|o| !was.contains(o)));
            }
            // One drawing fewer than before.
            changed |= self.drawings.values().filter(|o| o.0 == t.id).count() != drawings.len();
            let points = drawings.iter().flat_map(|d| symbol(prj, *d).pins.clone()).filter(|p| !p.is_empty()).collect();
            Made { id: t.id, key: t.key.clone(), was, drawings: drawings.len(), points, part: shown(prj, drawings[0]).3, changed }
        });
        // New terminals have a place of their own; those that were there and are still may have changed theirs.
        let now: Vec<u64> = list.iter().map(|t| t.id).filter(|id| self.order.contains(id)).collect();
        let sorted = self.order.iter().filter(|id| now.contains(id)).ne(now.iter());
        (made.collect(), sorted)
    }
}

/// The terminal a drawing is of, its designation, its connection points and its part.
fn shown(prj: &Project, d: Drawing) -> (u64, String, Vec<String>, String) {
    let s = symbol(prj, d);
    let f = prj.function_of(s);
    let part = strips::part_of_terminal(prj, f).map(|p| p.number.clone()).unwrap_or_default();
    (f.id, f.label.clone(), s.pins.clone(), part)
}

/// The terminals `taking` of the strip `list` as the drawings to be collected, by what can be put together, and those that
/// stay as they are.
fn grouped(prj: &Project, db: &PartsDb, (nl, conns, loose): (&Netlist, &[Connection], &Loose), strip: &str, list: &[Terminal], taking: &[&Terminal], o: &Options) -> (Vec<(Key, Vec<Unit>)>, Vec<Left>) {
    let pieces = prj.pieces();
    let circuits = Circuits::new(prj, conns);
    let collecting: HashSet<u64> = taking.iter().flat_map(|t| std::iter::once(t.id).chain(pieces.get(&t.id).into_iter().flatten().map(|&(page, sym)| prj.pages[page].symbols[sym].id))).collect();
    let mut left = Vec::new();
    let mut groups: Vec<(Key, Vec<Unit>)> = Vec::new();
    for &t in taking {
        let mut leave = |why: String| left.push(Left { id: t.id, key: t.key.clone(), why });
        let further = pieces.get(&t.id).into_iter().flatten().map(|&(page, sym)| (page, prj.pages[page].symbols[sym].id));
        let drawings: Drawings = std::iter::once((t.page, t.id)).chain(further).collect();
        if let Some(why) = refusal(prj, strip, list, t, &drawings) {
            leave(why);
            continue;
        }
        let key = match key_of(prj, db, nl, t, o) {
            Ok(key) => key,
            Err(why) => {
                leave(why);
                continue;
            }
        };
        let wired = |d: &Drawing| wired_pins(prj, loose, *d).len();
        let most = if o.keep_designations { drawings.iter().map(wired).sum::<usize>() } else { drawings.iter().map(wired).max().unwrap_or_default() };
        if most > key.limit {
            leave(if o.keep_designations {
                tr_fmt!("{} connection points are connected, the part has {}; it is only taken apart when the designations are given anew", most, key.limit)
            } else {
                tr_fmt!("one drawing has {} connected connection points, the part has {}", most, key.limit)
            });
            continue;
        }
        let units: Vec<Unit> = if o.keep_designations {
            vec![Unit { wired: most, drawings, of: t.id }]
        } else {
            drawings.iter().map(|d| Unit { wired: wired(d), drawings: vec![*d], of: t.id }).collect()
        };
        for unit in units {
            let circuits = unit.drawings.iter().flat_map(|d| circuits.of(prj, d.1, &collecting)).collect();
            let key = Key { circuits, ..key.clone() };
            match groups.iter_mut().find(|(k, _)| *k == key) {
                Some((_, all)) => all.push(unit),
                None => groups.push((key, vec![unit])),
            }
        }
    }
    (groups, left)
}

/// What terminal `t` can be put together with.
fn key_of(prj: &Project, db: &PartsDb, nl: &Netlist, t: &Terminal, o: &Options) -> Result<Key, String> {
    let s = &prj.pages[t.page].symbols[t.sym];
    let class = class_of(prj, s);
    let net = *nl.pin_net.get(&(t.id, 0)).ok_or_else(|| tr("its page is not evaluated").to_string())?;
    let pins = prj.symbol(&s.sym).map_or(0, |d| d.pins.len());
    let area = strips::areas::areas(prj, &s.tag).into_iter().find(|a| !a.part.is_empty() && a.terminals.iter().any(|x| x.id == t.id)).and_then(|a| a.main);
    let given = o.parts.get(&class);
    if given.is_some() && area.is_some() {
        return Err(tr("it has the part of its area").into());
    }
    let names = given.map_or_else(|| distributed::part_points(prj, t), |number| distributed::points_of(prj, db, number));
    let limit = match (names.len(), o.points) {
        (0, Some(points)) => points,
        // One designation is one terminal, whatever its part.
        (0, None) if o.keep_designations => usize::MAX,
        (0, None) => return Err(tr("its part names no connection points; give a part or their number").into()),
        (n, _) => n,
    };
    let part = if given.is_some() { None } else { strips::part_of_terminal(prj, s).map(|p| p.number.clone()) };
    Ok(Key { net, class, pins, limit, names, part: part.unwrap_or_default(), area, label: o.keep_designations.then(|| t.label.clone()), circuits: BTreeSet::new() })
}

/// The drawings of `units` in terminals of at most `limit` wired connection points, one after the other; in each the first
/// that is a terminal already comes first.
fn collected(units: &[Unit], limit: usize) -> Vec<Drawings> {
    let mut out: Vec<(usize, Drawings)> = Vec::new();
    for u in units {
        match out.last_mut().filter(|(wired, _)| wired.saturating_add(u.wired) <= limit) {
            Some((wired, drawings)) => {
                *wired += u.wired;
                drawings.extend(&u.drawings);
            }
            None => out.push((u.wired, u.drawings.clone())),
        }
    }
    let terminals: HashSet<u64> = units.iter().map(|u| u.of).collect();
    let mut out: Vec<Drawings> = out.into_iter().map(|(_, d)| d).collect();
    for drawings in &mut out {
        if let Some(i) = drawings.iter().position(|d| terminals.contains(&d.1)) {
            drawings[..=i].rotate_right(1);
        }
    }
    out
}

/// Makes the first drawing of each of the terminals `made` the terminal and the others its pieces; a new terminal stands
/// in `order` after the one before it. Gives the terminals that are pieces now, each with the terminal it is of.
fn regroup(prj: &mut Project, made: &[Vec<Drawings>], order: &mut Vec<u64>) -> Result<HashMap<u64, u64>, String> {
    // First the new ones: each takes the data of the terminal it was a piece of, which may be a piece itself afterwards.
    for terminals in made {
        for (i, drawings) in terminals.iter().enumerate() {
            let head = drawings[0];
            if !symbol(prj, head).is_piece() {
                continue;
            }
            let old = prj.function_of(symbol(prj, head));
            let old = old.id;
            placements::link(prj, head.1, 0)?;
            symbol_mut(prj, head).label = "?".into();
            let after = i.checked_sub(1).map_or(old, |i| terminals[i][0].1);
            let before = order.iter().position(|id| *id == after);
            order.insert(before.map_or(order.len(), |i| i + 1), head.1);
        }
    }
    let mut gone = HashMap::new();
    for drawings in made.iter().flatten() {
        let head = drawings[0].1;
        for &d in &drawings[1..] {
            let s = symbol(prj, d);
            if s.is_piece() {
                symbol_mut(prj, d).function = head;
                continue;
            }
            gone.insert(d.1, head);
        }
    }
    for (i, id) in order.iter().enumerate() {
        let Some(&head) = gone.get(id) else { continue };
        let (starts, text) = placed(prj, *id).map(|(_, s)| (s.area_start, prj.function_of(s).function_text.clone())).unwrap_or_default();
        // The area it began goes on with the terminal after it.
        if let Some(&next) = order[i + 1..].iter().find(|n| !gone.contains_key(n)).filter(|_| starts) {
            change(prj, next, |s| s.area_start = true);
        }
        // What the terminal that stays does not say.
        if placed(prj, head).is_some_and(|(_, s)| prj.function_of(s).function_text.is_empty()) {
            change(prj, head, |s| s.function_text = text);
        }
        placements::into_piece(prj, *id, head);
    }
    order.retain(|id| !gone.contains_key(id));
    Ok(gone)
}

/// The symbol `id` and its page.
fn placed(prj: &Project, id: u64) -> Option<(usize, &SymbolInst)> {
    prj.pages.iter().enumerate().find_map(|(page, p)| Some((page, p.symbols.iter().find(|s| s.id == id)?)))
}

/// Changes the symbol `id` on its page.
fn change(prj: &mut Project, id: u64, with: impl FnOnce(&mut SymbolInst)) {
    if let Some(page) = placed(prj, id).map(|(page, _)| page) {
        with(symbol_mut(prj, (page, id)));
    }
}

/// The jumpers of the terminals that are pieces now go to their terminals.
fn follow(prj: &mut Project, strip: &str, gone: &HashMap<u64, u64>) {
    let Some(data) = prj.strips.get_mut(strip).filter(|_| !gone.is_empty()) else { return };
    let new = |id: u64| Some(gone.get(&id).copied().unwrap_or(id));
    let lone: Vec<bool> = data.links.iter().map(JumperLink::is_lone).collect();
    let links = jumper_links::remapped(&data.links, new);
    data.links = links.into_iter().zip(lone).filter(|(l, lone)| *lone || !l.is_lone()).map(|(l, _)| l).collect();
    jumper_links::dedup(&mut data.links);
}

/// Gives the wired connection points of a terminal the next of the designations `names`; with `keep` only those without one.
fn name_points(prj: &mut Project, loose: &Loose, drawings: &[Drawing], names: &[String], keep: bool) {
    if names.is_empty() {
        return;
    }
    let shown: HashSet<String> = if keep { drawings.iter().flat_map(|d| symbol(prj, *d).pins.clone()).collect() } else { HashSet::new() };
    let mut free = names.iter().filter(|n| !shown.contains(*n)).cloned();
    for &d in drawings {
        let wired = wired_pins(prj, loose, d);
        let count = prj.symbol(&symbol(prj, d).sym).map_or(0, |def| def.pins.len());
        let mut pins = symbol(prj, d).pins.clone();
        pins.resize(count.max(pins.len()), String::new());
        if !keep {
            pins.iter_mut().for_each(String::clear);
        }
        for pin in wired {
            if pins[pin].is_empty() {
                pins[pin] = free.next().unwrap_or_default();
            }
        }
        if symbol(prj, d).pins != pins {
            symbol_mut(prj, d).pins = pins;
        }
    }
}

/// Gives the terminal the part `number`, which the strip lists once however many terminals have it.
fn give_part(prj: &mut Project, db: &PartsDb, strip: &str, at: Drawing, number: &str) {
    if parts::main_row(prj, strip, number).is_none() {
        parts::add_to_device(prj, db, strip, number, 1);
    }
    symbol_mut(prj, at).values.insert("function.part_number".into(), number.into());
}

/// Puts the terminals `heads` of the groups that are on one net side by side in `order`, at the place of the first.
fn unite(order: &mut Vec<u64>, groups: &[(Key, Vec<Unit>)], heads: &[Vec<u64>], pe: bool) {
    let mut nets: Vec<(usize, HashSet<u64>)> = Vec::new();
    for ((key, _), ids) in groups.iter().zip(heads).filter(|((key, _), _)| pe || key.class != Class::Pe) {
        match nets.iter_mut().find(|(net, _)| *net == key.net) {
            Some((_, all)) => all.extend(ids),
            None => nets.push((key.net, ids.iter().copied().collect())),
        }
    }
    for (_, ids) in nets {
        let Some(at) = order.iter().position(|id| ids.contains(id)) else { continue };
        let together: Vec<u64> = order.iter().copied().filter(|id| ids.contains(id)).collect();
        order.retain(|id| !ids.contains(id));
        order.splice(at..at, together);
    }
}

/// Puts the terminals of `strip` in the order of the ids `order`.
fn put_in_order(prj: &mut Project, strip: &str, order: &[u64]) {
    let mut list = strips::terminals(prj, strip);
    if list.iter().map(|t| t.id).eq(order.iter().copied()) {
        return;
    }
    let rank: HashMap<u64, usize> = order.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let before: Vec<u64> = list.iter().map(|t| t.id).collect();
    list.sort_by_key(|t| rank.get(&t.id));
    let moved: Vec<bool> = list.iter().zip(&before).map(|(t, old)| t.id != *old).collect();
    let places: Vec<(usize, usize)> = list.iter().map(|t| (t.page, t.sym)).collect();
    strips::store_order(prj, &places, &moved);
}

/// Joins the terminals `heads` of each net again that were connected through one another's pieces only. Gives the number of
/// jumper links made.
fn rejoin<'a>(prj: &mut Project, strip: &str, heads: impl Iterator<Item = &'a Vec<u64>> + Clone) -> usize {
    if heads.clone().all(|h| h.len() < 2) {
        return 0;
    }
    let nl = Netlist::build(prj, true);
    let mut made = 0;
    for ids in heads {
        let mut joined: Vec<usize> = ids.first().and_then(|id| nl.pin_net.get(&(*id, 0))).copied().into_iter().collect();
        for pair in ids.windows(2) {
            let Some(&net) = nl.pin_net.get(&(pair[1], 0)) else { continue };
            if joined.contains(&net) {
                continue;
            }
            joined.push(net);
            prj.strips.entry(strip.to_string()).or_default().links.push(JumperLink::new(pair[0], pair[1], JumperKind::default()));
            made += 1;
        }
    }
    made
}
