//! Numbering the terminals of a strip and the pins of a plug by rule (roadmap F08.13): which ones
//! are numbered ([`Numbering`]), in which sequence, and what becomes of letters, levels and the
//! terminals of N and PE. [`plan_terminals`] and [`plan_pins`] say what would change, which the
//! dialogs show; [`number_terminals`] and [`number_pins`] change it.

use openecraft_i18n::tr_fmt;
pub use crate::model::member_numbering::{Conductor, Letters, Levels, Numbering, Sequence, MAX_NUMBER};
use crate::model::potentials::PotentialKind;
use crate::model::*;
use crate::netlist::{Connection, Netlist, PinRef};
use crate::{plugs, strips};
use std::collections::{BTreeMap, HashMap, HashSet};

/// A terminal or pin that gets another designation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// The symbols, as (page, index, id); of a pin all with its designation.
    pub symbols: Vec<(usize, usize, u64)>,
    pub old: String,
    pub new: String,
}

/// What is numbered: a terminal, or a pin with all its symbols.
struct Item {
    label: String,
    level: u8,
    /// Index of the item at the bottom of its block (itself without one).
    block: usize,
    conductor: Conductor,
    /// It is among those to be numbered.
    chosen: bool,
}

/// The text before and after the number of a designation (its `?`, else its first digits) and
/// that number; a designation without one is all "after".
fn parts(label: &str) -> (&str, &str, &str) {
    let run = |is: fn(char) -> bool| {
        let from = label.find(is)?;
        let to = label[from..].find(|c| !is(c)).map_or(label.len(), |n| from + n);
        Some((&label[..from], &label[from..to], &label[to..]))
    };
    run(|c| c == '?').or_else(|| run(|c| c.is_ascii_digit())).unwrap_or(("", "", label))
}

/// The new designations of `items` in the sequence `order` (`None`: it stays). What stays keeps
/// its designation to itself, and so do the designations `taken`: their numbers are left out.
fn assign(items: &[Item], order: &[usize], taken: &[String], rule: &Numbering) -> Vec<Option<String>> {
    // The designation without the prefix and suffix an earlier numbering gave it.
    let bare = |i: usize| {
        let label = items[i].label.as_str();
        label.strip_prefix(rule.prefix.as_str()).and_then(|l| l.strip_suffix(rule.suffix.as_str())).filter(|l| !l.is_empty()).unwrap_or(label)
    };
    let split: Vec<(&str, &str, &str)> = (0..items.len()).map(|i| parts(bare(i))).collect();
    let letters = |i: usize| if rule.letters == Letters::Replace { ("", "") } else { (split[i].0, split[i].2) };
    let numbered: Vec<bool> = (0..items.len())
        .map(|i| {
            let it = &items[i];
            let open = !rule.open_only || it.label.contains('?');
            it.chosen && open && it.conductor == Conductor::Number && (rule.letters != Letters::Skip || letters(i) == ("", ""))
        })
        .collect();
    // Two terminals have one designation only as levels of a block whose bottom one has it too.
    let may_share = |a: usize, b: usize| {
        let base = items[a].block;
        items[b].block == base && items[a].level != items[b].level && numbered[base] && letters(base) == letters(a)
    };
    // The items by number; an empty group leaves a number out.
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for &i in order {
        if !numbered[i] {
            if items[i].chosen && !rule.open_only && items[i].conductor == Conductor::Count {
                groups.push(Vec::new());
            }
            continue;
        }
        let joins = |g: &Vec<usize>, last: bool| {
            let together = match rule.levels {
                Levels::Block => g.iter().any(|&m| items[m].block == items[i].block),
                Levels::Designation => g.iter().any(|&m| items[m].block == items[i].block && items[m].label == items[i].label),
                Levels::Each => false,
            };
            let run = last && rule.levels != Levels::Each && rule.letters == Letters::Keep && !split[i].1.is_empty() && !split[i].1.contains('?') && g.last().is_some_and(|&m| split[m].1 == split[i].1);
            (together || run) && g.iter().all(|&m| letters(m) != letters(i) || may_share(i, m))
        };
        let count = groups.len();
        match groups.iter().enumerate().position(|(n, g)| joins(g, n + 1 == count)) {
            Some(g) => groups[g].push(i),
            None => groups.push(vec![i]),
        }
    }
    let mut used: HashSet<String> = taken.iter().cloned().collect();
    used.extend((0..items.len()).filter(|&i| !numbered[i]).map(|i| items[i].label.clone()));
    let (step, mut number) = (u64::from(rule.step.max(1)), u64::from(rule.start));
    if !rule.fill_gaps {
        let highest = (0..items.len()).filter(|&i| !numbered[i]).filter_map(|i| split[i].1.parse::<u64>().ok()).filter(|n| *n <= u64::from(u32::MAX)).max();
        if let Some(h) = highest.filter(|h| *h >= number) {
            number += ((h - number) / step + 1) * step;
        }
    }
    let mut out = vec![None; items.len()];
    for group in &groups {
        let name = |number: u64, i: usize| rule.designation(number, letters(i).0, letters(i).1);
        while group.iter().any(|&i| used.contains(&name(number, i))) {
            number += step;
        }
        for &i in group {
            let new = name(number, i);
            used.insert(new.clone());
            out[i] = Some(new).filter(|n| *n != items[i].label);
        }
        number += step;
    }
    out
}

/// The designations `names` (`None`: none for it) for the `items` to be numbered. What stays keeps its designation to
/// itself, as in [`assign`]: a name it has already, or that comes twice, is refused.
fn by_name(items: &[Item], names: Vec<Option<String>>, taken: &[String], rule: &Numbering) -> Result<Vec<Option<String>>, String> {
    let named: Vec<Option<String>> = items
        .iter()
        .zip(names)
        .map(|(it, name)| name.filter(|_| it.chosen && it.conductor == Conductor::Number && (!rule.open_only || it.label.contains('?'))))
        .collect();
    let mut used: HashSet<&str> = taken.iter().map(String::as_str).chain(items.iter().zip(&named).filter(|(_, n)| n.is_none()).map(|(it, _)| it.label.as_str())).collect();
    for (i, name) in named.iter().enumerate() {
        let Some(name) = name else { continue };
        // The levels of a block may share one.
        let shared = (0..i).any(|k| items[k].block == items[i].block && items[k].level != items[i].level && named[k].as_ref() == Some(name));
        if !used.insert(name) && !shared {
            return Err(tr_fmt!("The parts give the designation {} more than once, or one that is not numbered has it; mark the rows to be numbered", name));
        }
    }
    Ok(named.into_iter().zip(items).map(|(n, it)| n.filter(|n| *n != it.label)).collect())
}

/// The connection points where a cable lands, each with the place of the tag among the cables and
/// of the core in its cable.
struct Cables {
    at: HashMap<PinRef, (usize, usize)>,
}

impl Cables {
    fn new(prj: &Project, conns: &[Connection]) -> Cables {
        let mut tags: Vec<&str> = conns.iter().map(|c| c.cable.as_str()).filter(|c| !c.is_empty()).collect();
        tags.sort_by(|a, b| natural_cmp(a, b));
        tags.dedup();
        let mut at = HashMap::new();
        let cores: HashMap<&str, Vec<String>> = tags.iter().map(|t| (*t, prj.cables.iter().find(|c| c.tag == *t).map(|c| c.core_list()).unwrap_or_default())).collect();
        for c in conns.iter().filter(|c| !c.cable.is_empty()) {
            let Some(tag) = tags.iter().position(|t| *t == c.cable) else { continue };
            let list = &cores[c.cable.as_str()];
            let place = (tag, list.iter().position(|x| *x == c.core).unwrap_or(list.len()));
            for end in [c.a, c.b] {
                at.entry(end).and_modify(|p: &mut (usize, usize)| *p = place.min(*p)).or_insert(place);
            }
        }
        Cables { at }
    }

    /// The cable of a symbol: at its external side, else at the other.
    fn of(&self, prj: &Project, page: usize, sym: usize) -> Option<(usize, usize)> {
        let s = &prj.pages[page].symbols[sym];
        let def = prj.symbol(&s.sym);
        let below = strips::external_below(prj, s);
        [below, !below].into_iter().find_map(|bottom| {
            let pins = def.as_ref().map_or(vec![usize::from(bottom)], |d| d.side_pins(bottom));
            pins.into_iter().filter_map(|pin| self.at.get(&PinRef { page, sym, pin }).copied()).min()
        })
    }
}

/// The indices of the members at `places` (page, symbol, level) in the sequence `of`.
pub(crate) fn sequence(prj: &Project, conns: &[Connection], places: &[(usize, usize, u8)], of: Sequence) -> Vec<usize> {
    let mut order: Vec<usize> = (0..places.len()).collect();
    match of {
        Sequence::Order => {}
        Sequence::Level => order.sort_by_key(|&i| places[i].2),
        Sequence::Page => order.sort_by(|&a, &b| {
            let at = |i: usize| (places[i].0, prj.pages[places[i].0].symbols[places[i].1].pos);
            let ((pa, a), (pb, b)) = (at(a), at(b));
            pa.cmp(&pb).then(a.x.total_cmp(&b.x)).then(a.y.total_cmp(&b.y))
        }),
        Sequence::Cable => {
            let cables = Cables::new(prj, conns);
            let place: Vec<Option<(usize, usize)>> = places.iter().map(|p| cables.of(prj, p.0, p.1)).collect();
            order.sort_by_key(|&i| (place[i].is_none(), place[i]));
        }
    }
    order
}

/// What the rule says about the conductor symbol `s` carries: a PE or N terminal, else the kind
/// of its potential in `nl`.
fn conductor(prj: &Project, nl: &Netlist, s: &SymbolInst, rule: &Numbering) -> Conductor {
    if rule.n == Conductor::Number && rule.pe == Conductor::Number {
        return Conductor::Number;
    }
    let kind = || nl.pin_net.get(&(s.id, 0)).map(|&n| crate::potentials::net_kind(prj, &crate::potentials::name_at(prj, nl, n)));
    match prj.origin_symbol(&s.sym) {
        strips::PE_SYMBOL => rule.pe,
        "term_n" => rule.n,
        _ => match kind() {
            Some(PotentialKind::Pe) => rule.pe,
            Some(PotentialKind::N) => rule.n,
            _ => Conductor::Number,
        },
    }
}

/// The terminals of `strip` that get another designation by `rule`, in strip order. `only`: the
/// ids of the terminals to be numbered, all when it is empty. `nl`: potentials; `conns`: the
/// connections with their cables. The designations of the terminals on no page yet are left out.
pub fn plan_terminals(prj: &Project, nl: &Netlist, conns: &[Connection], strip: &str, only: &[u64], rule: &Numbering) -> Result<Vec<Change>, String> {
    if let Some(problem) = rule.problem() {
        return Err(problem);
    }
    let list = strips::terminals(prj, strip);
    if let Some(id) = only.iter().find(|id| !list.iter().any(|t| t.id == **id)) {
        return Err(tr_fmt!("No terminal {} on strip {}", id, strip));
    }
    let bases = strips::block_bases(prj, &list);
    let items: Vec<Item> = list
        .iter()
        .zip(bases)
        .map(|(t, block)| Item {
            label: t.label.clone(),
            level: t.level,
            block,
            conductor: conductor(prj, nl, &prj.pages[t.page].symbols[t.sym], rule),
            chosen: only.is_empty() || only.contains(&t.id),
        })
        .collect();
    let places: Vec<(usize, usize, u8)> = list.iter().map(|t| (t.page, t.sym, t.level)).collect();
    let taken: Vec<String> = strips::unplaced_terminals(prj, strip).into_iter().map(|t| t.label).collect();
    let new = if rule.by_part { by_name(&items, strips::areas::designations(prj, strip), &taken, rule)? } else { assign(&items, &sequence(prj, conns, &places, rule.sequence), &taken, rule) };
    Ok(list.into_iter().zip(new).filter_map(|(t, new)| new.map(|new| Change { symbols: vec![(t.page, t.sym, t.id)], old: t.label, new })).collect())
}

fn relabel(prj: &mut Project, changes: &[Change]) {
    for c in changes {
        for &(page, sym, _) in &c.symbols {
            prj.pages[page].symbols[sym].label = c.new.clone();
        }
    }
}

/// Numbers the terminals of `strip` ([`plan_terminals`]) and returns what changed. Blocks and
/// jumpers stay on their terminals, and so does the order unless the rule sorts it.
pub fn number_terminals(prj: &mut Project, nl: &Netlist, conns: &[Connection], strip: &str, only: &[u64], rule: &Numbering) -> Result<Vec<Change>, String> {
    let changes = plan_terminals(prj, nl, conns, strip, only, rule)?;
    put_terminals(prj, strip, &changes, rule.sort);
    Ok(changes)
}

/// Gives the terminals of `strip` their new designations, in the order of these with `sort`, else in the order they had.
pub(crate) fn put_terminals(prj: &mut Project, strip: &str, changes: &[Change], sort: bool) {
    let before = strips::terminals(prj, strip);
    relabel(prj, changes);
    if sort {
        strips::set_order(prj, strip, &[]);
    } else if strips::terminals(prj, strip).iter().map(|t| t.id).ne(before.iter().map(|t| t.id)) {
        strips::keep_order(prj, &before);
    }
}

/// The pins of `plug` that get another designation by `rule`, in plug order, as
/// [`plan_terminals`] says for terminals; all symbols of a pin have one designation. `only`: the
/// ids of symbols of the pins to be numbered, all when it is empty. The numbers of the counterpart's pins that have no pin here to
/// mate with are left out, as the pins that mate are renamed with these ([`number_pins`]).
pub fn plan_pins(prj: &Project, nl: &Netlist, conns: &[Connection], plug: &str, only: &[u64], rule: &Numbering) -> Result<Vec<Change>, String> {
    if let Some(problem) = rule.problem() {
        return Err(problem);
    }
    // The symbols of a pin; each one with a `?` is a pin of its own.
    let mut pins: Vec<(String, Vec<plugs::Pin>)> = Vec::new();
    for p in plugs::pins(prj, plug) {
        match pins.iter_mut().find(|(label, _)| *label == p.label && !label.contains('?')) {
            Some((_, all)) => all.push(p),
            None => pins.push((p.label.clone(), vec![p])),
        }
    }
    if let Some(id) = only.iter().find(|id| !pins.iter().any(|(_, all)| all.iter().any(|p| p.id == **id))) {
        return Err(tr_fmt!("No pin {} on plug {}", id, plug));
    }
    let items: Vec<Item> = pins
        .iter()
        .enumerate()
        .map(|(i, (label, all))| Item {
            label: label.clone(),
            level: 1,
            block: i,
            conductor: conductor(prj, nl, &prj.pages[all[0].page].symbols[all[0].sym], rule),
            chosen: only.is_empty() || all.iter().any(|p| only.contains(&p.id)),
        })
        .collect();
    // Pins of a definition that no symbol shows have their designations too.
    let open = |tag: &str| plugs::open_pins(prj, tag).into_iter().map(|(label, _)| label);
    let theirs = plugs::mating_plug(prj, plug).into_iter().flat_map(|other| plugs::designations(prj, &other).into_iter().chain(open(&other)).collect::<Vec<_>>());
    let taken: Vec<String> = theirs.chain(open(plug)).filter(|l| !pins.iter().any(|(label, _)| label == l)).collect();
    let places: Vec<(usize, usize, u8)> = pins.iter().map(|(_, all)| (all[0].page, all[0].sym, 1)).collect();
    let new = if rule.by_part {
        let mut names = plugs::part_designations(prj, plug).into_iter();
        by_name(&items, items.iter().map(|_| names.next()).collect(), &taken, rule)?
    } else {
        assign(&items, &sequence(prj, conns, &places, rule.sequence), &taken, rule)
    };
    Ok(pins.into_iter().zip(new).filter_map(|((old, all), new)| new.map(|new| Change { symbols: all.iter().map(|p| (p.page, p.sym, p.id)).collect(), old, new })).collect())
}

/// The numbering schemes of the project and its standards by name.
pub fn schemes(prj: &Project) -> Vec<&crate::model::member_numbering::MemberNumbering> {
    let mut all = prj.resolved_items(crate::model::member_numbering::KIND, |s| s.member_numbering);
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

/// Numbers the pins of `plug` ([`plan_pins`]) and returns what changed. The pins of a coupled
/// counterpart that mate with them take the same designations, so that they still mate.
pub fn number_pins(prj: &mut Project, nl: &Netlist, conns: &[Connection], plug: &str, only: &[u64], rule: &Numbering) -> Result<Vec<Change>, String> {
    let changes = plan_pins(prj, nl, conns, plug, only, rule)?;
    let mate = plugs::mating_plug(prj, plug);
    let mates: Vec<Change> = mate
        .iter()
        .flat_map(|other| plugs::pins(prj, other))
        .filter_map(|p| changes.iter().find(|c| c.old == p.label && !c.old.contains('?')).map(|c| Change { symbols: vec![(p.page, p.sym, p.id)], ..c.clone() }))
        .collect();
    let before: Vec<(&str, Vec<plugs::Pin>)> = std::iter::once(plug).chain(mate.as_deref()).map(|t| (t, plugs::pins(prj, t))).collect();
    relabel(prj, &changes);
    relabel(prj, &mates);
    // The pins of the definitions and the contacts on them are renamed with their symbols.
    let renamed: BTreeMap<String, String> = changes.iter().filter(|c| !c.old.contains('?')).map(|c| (c.old.clone(), c.new.clone())).collect();
    for tag in std::iter::once(plug).chain(mate.as_deref()) {
        crate::model::plugs::rename_all_defined(prj, tag, &renamed);
    }
    for (tag, before) in before {
        if rule.sort {
            plugs::sort(prj, tag);
        } else if plugs::pins(prj, tag).iter().map(|p| p.id).ne(before.iter().map(|p| p.id)) {
            plugs::keep_order(prj, &before);
        }
    }
    Ok(changes)
}

#[cfg(test)]
mod tests;
