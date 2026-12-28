//! The values of the inputs of placed symbols and the inputs and conditions of library symbols
//! (roadmap 2.48, ADR 0017). A connection point keeps its number, its designation, its values
//! and its wires while other points appear and disappear beside it; one with a wire or a
//! connection does not disappear: the change is refused and names it.

use crate::geom::P;
use crate::issue;
use openecraft_base::format_lang;
use crate::issue::{Issue, Severity};
use crate::model::{Project, SymbolInst};
use crate::netlist::{pin_designation, Netlist, PinRef};
use crate::symbols::Prim;
use crate::symlib::inputs::{self, Values};
use crate::symlib::{library_symbol, scale_of, SymbolInput, UserSymbol, PREFIX};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeMap, HashSet};

/// The inputs of the symbol a placed key names, with the value the key gives each.
pub fn inputs_of(prj: &Project, key: &str) -> Vec<(SymbolInput, Option<String>)> {
    let mut values = inputs::values_of(key);
    library_symbol(prj, key).map(|u| u.inputs.iter().map(|i| (i.clone(), values.remove(&i.name))).collect()).unwrap_or_default()
}

/// Sets values of inputs of the placed symbol `id` of page `page`; `None` goes back to the
/// default. The others stay; values of names that are no inputs any more go. Refused when a
/// connection point with a wire or a connection would disappear.
pub fn set_symbol_inputs(prj: &mut Project, page: usize, id: u64, set: &BTreeMap<String, Option<String>>) -> Result<(), String> {
    let pg = prj.pages.get(page).ok_or_else(|| tr_fmt!("No page {}", page + 1))?;
    let s = pg.symbols.iter().find(|s| s.id == id).ok_or_else(|| tr_fmt!("No symbol with id {}", id))?;
    let u = library_symbol(prj, &s.sym).filter(|u| !u.inputs.is_empty()).ok_or_else(|| tr("The symbol has no inputs").to_string())?;
    let mut values = inputs::values_of(&s.sym);
    values.retain(|name, _| u.inputs.iter().any(|i| i.name == *name));
    let given: Values = set.iter().filter_map(|(name, value)| Some((name.clone(), value.clone()?))).collect();
    if let Some(name) = set.keys().find(|name| !u.inputs.iter().any(|i| i.name == **name)) {
        return Err(tr_fmt!("{} is no input of the symbol", name));
    }
    let given = inputs::checked(&u.inputs, &given)?;
    values.retain(|name, _| !set.contains_key(name));
    values.extend(given);
    let key = inputs::with_values(&s.sym, &values);
    if key == s.sym {
        return Ok(());
    }
    keeps_points(s, u, &values)?;
    let u = u.clone();
    redraw(prj, vec![(page, id, key)], &u, u.clone()).map(|_| ())
}

/// Draws the placed symbol `id` of page `page` as `key`, a key of the same library symbol: with its
/// values and its scale. Returns the numbers and designations of the connection points that went;
/// refused as [`set_symbol_inputs`] is.
pub(crate) fn redraw_as(prj: &mut Project, page: usize, id: u64, key: &str) -> Result<Vec<(u32, String)>, String> {
    let pg = prj.pages.get(page).ok_or_else(|| tr_fmt!("No page {}", page + 1))?;
    let s = pg.symbols.iter().find(|s| s.id == id).ok_or_else(|| tr_fmt!("No symbol with id {}", id))?;
    let u = library_symbol(prj, key).ok_or_else(|| tr_fmt!("Unknown symbol: {}", key))?;
    let values = inputs::checked(&u.inputs, &inputs::values_of(key))?;
    keeps_points(s, u, &values)?;
    let u = u.clone();
    redraw(prj, vec![(page, id, inputs::with_values(key, &values))], &u, u.clone())
}

/// Refuses values that change the connection points of a further placement.
fn keeps_points(s: &SymbolInst, u: &UserSymbol, values: &Values) -> Result<(), String> {
    if s.is_placement() && inputs::resolve(u, &inputs::values_of(&s.sym)).1 != inputs::resolve(u, values).1 {
        return Err(tr_fmt!("{}: a further placement has the connection points of its function; these values would change them", s.tag));
    }
    Ok(())
}

/// What [`define_symbol_inputs`] changes of a library symbol; what is `None` or not named stays.
#[derive(Clone, Debug, Default)]
pub struct Definition {
    pub inputs: Option<Vec<SymbolInput>>,
    /// The input of the first name gets the second, also in the conditions and for the placed symbols.
    pub rename: Option<(String, String)>,
    /// Conditions of connection points by their place in the symbol; empty: always there.
    pub pins: BTreeMap<usize, String>,
    /// Conditions of graphics by their place in the symbol; empty: always there.
    pub graphics: BTreeMap<usize, String>,
}

/// Changes the inputs and conditions of the library symbol `key` and everything drawn with it.
/// Refused for inputs and conditions with problems, and when a connection point with a wire or
/// a connection of a placed symbol would disappear.
pub fn define_symbol_inputs(prj: &mut Project, key: &str, change: &Definition) -> Result<(), String> {
    prj.refuse_shadowed("symbol", key)?;
    let old = prj.symbols.iter().find(|u| u.key == key).ok_or_else(|| tr_fmt!("Unknown user symbol: {}", key))?.clone();
    let mut new = old.clone();
    if let Some(inputs) = &change.inputs {
        new.inputs.clone_from(inputs);
    }
    if let Some((from, to)) = &change.rename {
        new.inputs.iter_mut().find(|i| i.name == *from).ok_or_else(|| tr_fmt!("{} is no input of the symbol", from))?.name.clone_from(to);
        for pin in &mut new.pins {
            pin.when = format_lang::renamed(&pin.when, from, to);
        }
        for mut prim in &mut new.prims {
            while let Prim::When { when, draw } = prim {
                *when = format_lang::renamed(when, from, to);
                prim = draw;
            }
        }
    }
    for (&i, when) in &change.pins {
        new.pins.get_mut(i).ok_or_else(|| tr_fmt!("Connection point index {} is out of range", i))?.when = when.trim().to_string();
    }
    for (&i, when) in &change.graphics {
        let prim = new.prims.get_mut(i).ok_or_else(|| tr_fmt!("Graphic index {} is out of range", i))?;
        set_condition(prim, when);
    }
    if new == old {
        return Ok(());
    }
    let had = inputs::problems(&old);
    if let Some(problem) = inputs::problems(&new).into_iter().find(|p| !had.contains(p)) {
        return Err(problem);
    }
    // Placed symbols keep the values of the inputs there are.
    let names: Vec<String> = new.inputs.iter().map(|i| i.name.clone()).collect();
    let kept = |sym: &str| {
        let mut values = inputs::values_of(sym);
        if let Some((from, to)) = &change.rename {
            if let Some(value) = values.remove(from) {
                values.insert(to.clone(), value);
            }
        }
        values.retain(|name, _| names.contains(name));
        inputs::with_values(sym, &values)
    };
    let placed = prj.pages.iter().enumerate().flat_map(|(page, pg)| pg.symbols.iter().filter(|s| s.library_key() == key).map(move |s| (page, s.id, &s.sym))).map(|(page, id, sym)| (page, id, kept(sym))).collect();
    redraw(prj, placed, &old, new)?;
    // Those of inactive options too, which nothing is connected to: a value under the old name would be lost.
    prj.each_symbol_mut(&mut |s| {
        if s.library_key() == key {
            s.sym = kept(&s.sym);
        }
    });
    Ok(())
}

/// Gives a graphic the condition `when`; none when it is empty.
pub fn set_condition(prim: &mut Prim, when: &str) {
    let draw = prim.plain().clone();
    *prim = match when.trim() {
        "" => draw,
        when => Prim::When { when: when.to_string(), draw: Box::new(draw) },
    };
}

/// The condition of a graphic; empty for one that is always there. Nested conditions hold together.
pub fn condition(prim: &Prim) -> String {
    let (mut all, mut prim) = (Vec::new(), prim);
    while let Prim::When { when, draw } = prim {
        all.push(when.as_str());
        prim = draw;
    }
    match all[..] {
        [one] => one.to_string(),
        _ => all.iter().map(|when| format!("({when})")).collect::<Vec<_>>().join(" and "),
    }
}

/// How a placed symbol changes: its key, and for each new connection point the old one it was.
struct Change {
    page: usize,
    id: u64,
    key: String,
    map: Vec<Option<usize>>,
    old: Vec<P>,
    new: Vec<P>,
    labels: Vec<String>,
}

/// Draws the placed symbols (page, id, new key) of the library symbol `old` with `new`, which has
/// its connection points at the same places of its list. Nothing changes when one is refused. Returns
/// the numbers and designations of the connection points that went.
fn redraw(prj: &mut Project, placed: Vec<(usize, u64, String)>, old: &UserSymbol, new: UserSymbol) -> Result<Vec<(u32, String)>, String> {
    let (changes, lost) = planned(prj, placed, old, &new);
    if let Some(refused) = wired(prj, &lost).into_iter().next() {
        return Err(refused);
    }
    if let Some(u) = prj.symbols.iter_mut().find(|u| u.key == new.key) {
        if *u != new {
            *u = new;
        }
    }
    Ok(apply(prj, changes))
}

/// Several placed symbols of one page drawn with other values ([`plan`]).
pub(crate) struct Plan {
    changes: Vec<Change>,
    /// The connection points that go: ask [`wired`] before [`Plan::apply`].
    pub lost: Vec<PinRef>,
}

/// How the placed symbols `keys` of page `page` are drawn with their new keys, each a key of the library symbol
/// it has.
pub(crate) fn plan(prj: &Project, page: usize, keys: &[(u64, String)]) -> Result<Plan, String> {
    let mut all = Plan { changes: Vec::new(), lost: Vec::new() };
    for (id, key) in keys {
        let s = prj.pages[page].symbols.iter().find(|s| s.id == *id).ok_or_else(|| tr_fmt!("No symbol with id {}", id))?;
        let u = library_symbol(prj, key).ok_or_else(|| tr_fmt!("Unknown symbol: {}", key))?;
        let values = inputs::checked(&u.inputs, &inputs::values_of(key))?;
        keeps_points(s, u, &values)?;
        let (changes, lost) = planned(prj, vec![(page, *id, inputs::with_values(key, &values))], u, u);
        all.changes.extend(changes);
        all.lost.extend(lost);
    }
    Ok(all)
}

impl Plan {
    pub fn apply(self, prj: &mut Project) {
        apply(prj, self.changes);
    }
}

/// What [`redraw`] changes, with the connection points that go.
fn planned(prj: &Project, placed: Vec<(usize, u64, String)>, old: &UserSymbol, new: &UserSymbol) -> (Vec<Change>, Vec<PinRef>) {
    let mut changes = Vec::new();
    let mut lost = Vec::new();
    for (page, id, key) in placed {
        let Some((sym, s)) = prj.pages[page].symbols.iter().enumerate().find(|(_, s)| s.id == id) else { continue };
        let (had, was) = inputs::resolve(old, &inputs::values_of(&s.sym));
        let (has, is) = inputs::resolve(new, &inputs::values_of(&key));
        let map = matched(old, &was, new, &is);
        lost.extend((0..was.len()).filter(|i| !map.contains(&Some(*i))).map(|pin| PinRef { page, sym, pin }));
        let at = |u: &UserSymbol, factor: f32| u.pins.iter().map(|x| s.pos + (x.pos * factor).transform(s.rot, s.mirror)).collect::<Vec<P>>();
        changes.push(Change { page, id, map, old: at(&had, scale_of(&s.sym).1), new: at(&has, scale_of(&key).1), labels: has.pins.iter().map(|x| x.label.clone()).collect(), key });
    }
    (changes, lost)
}

/// Draws the planned changes and returns the numbers and designations of the connection points that went.
fn apply(prj: &mut Project, changes: Vec<Change>) -> Vec<(u32, String)> {
    let mut gone = Vec::new();
    for c in changes {
        let moves: Vec<(P, P)> = c.map.iter().zip(&c.new).filter_map(|(from, to)| Some((c.old[(*from)?], *to))).filter(|(a, b)| !a.same(*b)).collect();
        let pg = &mut prj.pages[c.page];
        crate::ops::follow_points(pg, &moves);
        if let Some(s) = pg.symbols.iter_mut().find(|s| s.id == c.id) {
            s.sym = c.key;
            let went: Vec<String> = (0..c.old.len()).filter(|i| !c.map.contains(&Some(*i))).map(|i| s.pins.get(i).cloned().unwrap_or_default()).collect();
            gone.extend(s.map_points(c.old.len(), &c.map, &c.labels.iter().map(String::as_str).collect::<Vec<_>>()).into_iter().zip(went));
        }
        crate::ops::drop_misfits(prj, c.page, c.id);
    }
    gone
}

/// For each of the shown connection points `is` of `new` the place in `was` of the one of `old` it
/// is: the same one of the symbol, else one with its designation that would go (a point exchanged
/// for another by the condition of both).
fn matched(old: &UserSymbol, was: &[usize], new: &UserSymbol, is: &[usize]) -> Vec<Option<usize>> {
    let mut map: Vec<Option<usize>> = is.iter().map(|i| was.iter().position(|w| w == i)).collect();
    for (at, i) in is.iter().enumerate() {
        let label = &new.pins[*i].label;
        if map[at].is_none() && !label.is_empty() {
            map[at] = (0..was.len()).find(|w| !map.contains(&Some(*w)) && old.pins[was[*w]].label == *label);
        }
    }
    map
}

/// Why the connection points `lost` cannot be taken away: something is connected to them. One message for each.
pub(crate) fn wired(prj: &Project, lost: &[PinRef]) -> Vec<String> {
    if lost.is_empty() || crate::netlist::plainly_free(prj, lost) {
        return Vec::new();
    }
    let open = Netlist::build(prj, false);
    let free: HashSet<(u64, usize)> = open.unconnected.iter().map(|(_, id, pin)| (*id, *pin)).collect();
    let is_wired = |pin: &PinRef| {
        let s: &SymbolInst = &prj.pages[pin.page].symbols[pin.sym];
        let Some(at) = pin.world(prj) else { return false };
        let ends = prj.pages[pin.page].wires.iter().any(|w| w.a.same(at) || w.b.same(at));
        ends || (open.pin_net.contains_key(&(s.id, pin.pin)) && !free.contains(&(s.id, pin.pin)))
    };
    let connected: Vec<PinRef> = lost.iter().copied().filter(is_wired).collect();
    let nets: HashSet<usize> = lost.iter().filter_map(|pin| open.pin_net.get(&(prj.pages[pin.page].symbols[pin.sym].id, pin.pin))).copied().collect();
    let connections = crate::netlist::connections_of(prj, &Netlist::build(prj, true), &open, |net| nets.contains(&net));
    let message = |pin: PinRef| {
        let at = pin_designation(prj, pin);
        let c = connections.iter().find(|c| c.a == pin || c.b == pin)?;
        let (a, b) = (pin_designation(prj, c.a), pin_designation(prj, c.b));
        Some(match c.number.is_empty() {
            true => tr_fmt!("Connection point {} has a wire: {} – {}. Remove the wire first", at, a, b),
            false => tr_fmt!("Connection point {} has a wire: {} – {} (wire {}). Remove the wire first", at, a, b, c.number),
        })
    };
    if connected.is_empty() {
        return lost.iter().filter_map(|pin| message(*pin)).collect();
    }
    connected.into_iter().map(|pin| message(pin).unwrap_or_else(|| tr_fmt!("Connection point {} has a wire. Remove the wire first", pin_designation(prj, pin)))).collect()
}

/// The issues of the check `symbol_inputs`: placed symbols with an input without a value or a value
/// it does not take, and library symbols with conditions that do not work.
pub fn problems(prj: &Project) -> Vec<Issue> {
    let mut out = Vec::new();
    let own = prj.own_symbols();
    let symbols: BTreeMap<&str, &UserSymbol> = own.iter().map(|u| (u.key.as_str(), *u)).collect();
    let name = |u: &UserSymbol| if u.name.is_empty() { u.key.clone() } else { u.name.clone() };
    for u in own.iter().copied() {
        out.extend(inputs::problems(u).into_iter().map(|e| issue!(Severity::Error, None, "Symbol {}: {}", name(u), e)));
    }
    for (page, s) in prj.pages.iter().enumerate().flat_map(|(page, pg)| pg.symbols.iter().map(move |s| (page, s))) {
        // A shipped symbol without values draws with its defaults: nothing to say.
        let u = if s.sym.starts_with(PREFIX) { symbols.get(s.library_key()).copied() } else { s.sym.contains('?').then(|| library_symbol(prj, &s.sym)).flatten() };
        let Some(u) = u else { continue };
        let values = inputs::values_of(&s.sym);
        if u.inputs.is_empty() && values.is_empty() {
            continue;
        }
        let at = Some((page, s.id));
        let tag = if s.tag.is_empty() { name(u) } else { s.tag.clone() };
        for i in &u.inputs {
            match values.get(&i.name) {
                None if i.default.is_none() => out.push(issue!(Severity::Error, at, "{}: the input {} of its symbol has no value", tag, i.name)),
                Some(value) => {
                    if let Err(e) = i.check(value) {
                        out.push(issue!(Severity::Error, at, "{}: value {} of an input of its symbol: {}", tag, value, e));
                    }
                }
                None => {}
            }
        }
        for name in values.keys().filter(|n| !u.inputs.iter().any(|i| i.name == **n)) {
            out.push(issue!(Severity::Warning, at, "{}: has a value for {}, which is no input of its symbol", tag, name));
        }
    }
    out
}

#[cfg(test)]
mod tests;
