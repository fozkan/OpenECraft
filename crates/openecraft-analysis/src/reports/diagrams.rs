//! What the terminal diagram adds to a row and the legend of the panel layout.

use openecraft_core::panel::PanelItemExt;
use super::kept::Changed;
use super::Table;
use openecraft_core::index::Index;
use openecraft_core::model::*;
use openecraft_core::netlist::{pin_designation, Connection, Netlist, PinRef};
use openecraft_core::panel::ItemKind;
use openecraft_core::sizing::{self, FeedSides};
use openecraft_i18n::tr_const;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The conductor a terminal carries: `PE` and `N` for PE and N terminals (also those of
/// the national sets and copies in the project), otherwise by
/// the kind of its potential (`L`, `N`, `PE`, `+`, `-`; empty for other potentials).
fn conductor(prj: &Project, sym: &str, potential: &str) -> &'static str {
    use openecraft_core::model::potentials::PotentialKind as K;
    match prj.origin_symbol(sym) {
        "term_pe" => "PE",
        "term_n" => "N",
        _ if potential.is_empty() => "",
        _ => match openecraft_core::electrical::net_kind(prj, potential) {
            // The phase of an outer conductor by its name (L1, L2.FI1 …), for the colours
            // of IEC 60445.
            K::L if potential.starts_with("L1") => "L1",
            K::L if potential.starts_with("L2") => "L2",
            K::L if potential.starts_with("L3") => "L3",
            K::L => "L",
            K::N => "N",
            K::Pe => "PE",
            K::DcPlus => "+",
            K::DcMinus => "-",
            _ => "",
        },
    }
}

/// The outer conductor (`L1` …) of each net leaving a pole of a protective device on its
/// load side (designation 2 on the first phase it is fed from, 4 on the second …; 1, 3 …
/// of a device fed at its even designations): an L terminal behind a circuit breaker
/// has a conductor without a named potential.
pub(super) struct Phases {
    /// The sides the devices are fed at and the phase of each net of the mains.
    turned: FeedSides,
    mains: BTreeMap<usize, String>,
    /// The symbols (page, place) of the protective devices with a tag or without, in the order of the pages.
    protective: Vec<(usize, usize)>,
    /// The protective devices fed from the mains.
    feeds: HashSet<String>,
    /// The conductor by net.
    pub(super) by_net: BTreeMap<usize, String>,
}

impl Phases {
    pub(super) fn new(prj: &Project, nl: &Netlist) -> Phases {
        let on = |(page, pg): (usize, &Page)| -> Vec<(usize, usize)> { pg.symbols.iter().enumerate().filter(|(_, s)| sizing::is_protective(prj, s)).map(|(sym, _)| (page, sym)).collect() };
        let protective = prj.pages.iter().enumerate().filter(|(_, pg)| prj.analysed(pg)).flat_map(on).collect();
        let (turned, mains) = (sizing::fed_at_even(prj, nl), openecraft_core::electrical::mains(prj, nl));
        let mut phases = Phases { turned, mains, protective, feeds: HashSet::new(), by_net: BTreeMap::new() };
        phases.join(prj, nl);
        phases
    }

    /// Puts the symbols together by their tags: the phases a device is fed from by all of its symbols, as
    /// [`openecraft_core::electrical::feeds`] does, and its poles behind them.
    fn join(&mut self, prj: &Project, nl: &Netlist) {
        let mut feeds: Vec<(&str, BTreeSet<&String>)> = Vec::new();
        let mut places: HashMap<&str, usize> = HashMap::new();
        for s in self.protective.iter().map(|&(page, sym)| &prj.pages[page].symbols[sym]).filter(|s| !s.tag.is_empty()) {
            let line = (0..s.pins.len()).filter(|&pin| sizing::on_line_side(s, pin, &self.turned) == Some(true));
            let phases: BTreeSet<&String> = line.filter_map(|pin| self.mains.get(nl.pin_net.get(&(s.id, pin))?)).collect();
            if phases.is_empty() {
                continue;
            }
            let at = *places.entry(s.tag.as_str()).or_insert_with(|| {
                feeds.push((s.tag.as_str(), BTreeSet::new()));
                feeds.len() - 1
            });
            feeds[at].1.extend(phases);
        }
        let mut by_tag: HashMap<&str, Vec<&SymbolInst>> = HashMap::new();
        for s in prj.pages.iter().filter(|p| prj.analysed(p)).flat_map(|p| p.symbols.iter()).filter(|s| places.contains_key(s.tag.as_str())) {
            by_tag.entry(s.tag.as_str()).or_default().push(s);
        }
        let mut by_net = BTreeMap::new();
        for (device, phases) in &feeds {
            let phases: Vec<&String> = phases.iter().copied().collect();
            for s in by_tag.get(device).into_iter().flatten().copied() {
                for pin in 0..s.pins.len() {
                    let load = sizing::on_line_side(s, pin, &self.turned) == Some(false);
                    let Some(d) = sizing::designation_number(s, pin).filter(|d| *d > 0 && load) else { continue };
                    if let (Some(ph), Some(&n)) = (phases.get(((d - 1) / 2) as usize), nl.pin_net.get(&(s.id, pin))) {
                        by_net.entry(n).or_insert_with(|| (*ph).clone());
                    }
                }
            }
        }
        self.feeds = feeds.iter().map(|(device, _)| device.to_string()).collect();
        self.by_net = by_net;
    }

    /// Goes on to a project where only tags changed and no symbol became another in the calculations
    /// ([`super::kept::State::follow`]): the nets with another conductor.
    pub(super) fn follow(&mut self, prj: &Project, nl: &Netlist, changed: &Changed) -> HashSet<usize> {
        let feeds = changed.tags.iter().any(|t| self.feeds.contains(t));
        if !feeds && !self.protective.iter().any(|at| changed.symbols.contains(at)) {
            return HashSet::new();
        }
        let before = std::mem::take(&mut self.by_net);
        self.join(prj, nl);
        let other = |a: &BTreeMap<usize, String>, b: &BTreeMap<usize, String>| -> Vec<usize> { a.iter().filter(|(n, phase)| b.get(*n) != Some(*phase)).map(|(n, _)| *n).collect() };
        other(&before, &self.by_net).into_iter().chain(other(&self.by_net, &before)).collect()
    }
}

/// The places in the list of the connections by the connection points they end at.
pub(super) struct ByPin(HashMap<PinRef, Vec<usize>>);

impl ByPin {
    pub(super) fn new(conns: &[Connection]) -> Self {
        let mut at: HashMap<PinRef, Vec<usize>> = HashMap::new();
        for (i, c) in conns.iter().enumerate() {
            at.entry(c.a).or_default().push(i);
            at.entry(c.b).or_default().push(i);
        }
        ByPin(at)
    }
}

/// The connections with their places by connection point.
pub(super) struct Wired<'a> {
    pub(super) conns: &'a [Connection],
    pub(super) by_pin: &'a ByPin,
}

impl<'a> Wired<'a> {
    /// The connections with an end at one of `pins`, each once, in their order.
    pub(super) fn at(&self, pins: &[PinRef]) -> Vec<&'a Connection> {
        let mut places: Vec<usize> = pins.iter().filter_map(|p| self.by_pin.0.get(p)).flatten().copied().collect();
        places.sort_unstable();
        places.dedup();
        places.into_iter().map(|i| &self.conns[i]).collect()
    }
}

/// What the terminal diagram adds to a row of a strip: the kind of its jumper (code of
/// [`JumperKind`]; [`JumperKind::RAIL`] for a PE terminal on the rail), its conductor (`L1`, `N`,
/// `PE` …) and the device and connection point wired directly to its external and
/// internal side with cable and core (`-F11:2 -W1 BN`, not every device of the
/// potential). These columns are read by the graphic, the table form leaves them out.
pub(super) fn terminal_extras(prj: &Project, conns: &Wired, strip: &str, r: &openecraft_core::strips::Row, jumpers: &[openecraft_core::strips::Jumper], phase: Option<&str>) -> [String; 4] {
    let kind = match jumpers.iter().find(|j| r.jumper > 0 && j.number == r.jumper) {
        Some(j) => j.kind.code().to_string(),
        None if r.terminal.as_ref().is_some_and(|t| openecraft_core::strips::on_rail(prj, strip, &t.key)) => JumperKind::RAIL.to_string(),
        None => String::new(),
    };
    let Some(term) = &r.terminal else { return [kind, String::new(), String::new(), String::new()] };
    let sym = prj.pages[term.page].symbols[term.sym].sym.as_str();
    // Every connection point of the side: a terminal can have two clamps on a side.
    let pins = |bottom: bool| prj.symbol(sym).map_or(vec![usize::from(bottom)], |d| d.side_pins(bottom));
    let side = |bottom: bool| -> String {
        let ats: Vec<PinRef> = pins(bottom).into_iter().map(|pin| PinRef { page: term.page, sym: term.sym, pin }).collect();
        conns
            .at(&ats)
            .into_iter()
            .filter_map(|c| if ats.contains(&c.a) { Some((c.b, c)) } else if ats.contains(&c.b) { Some((c.a, c)) } else { None })
            .filter(|(other, _)| (other.page, other.sym) != (term.page, term.sym))
            .map(|(other, c)| [pin_designation(prj, other), c.cable.clone(), c.core.clone()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" "))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let named = conductor(prj, sym, &r.potential);
    let conductor = if named.is_empty() { phase.unwrap_or("").to_string() } else { named.to_string() };
    let below = openecraft_core::strips::external_below(prj, &prj.pages[term.page].symbols[term.sym]);
    [kind, conductor, side(below), side(!below)]
}

/// Legend of the panel layout: the devices of every enclosure numbered top to bottom,
/// left to right, with description, part and position.
pub(super) fn panel_legend(prj: &Project, idx: &Index) -> Table {
    let find = |number: &str| openecraft_core::parts::find_part(prj, None, number);
    let listed = || prj.layout.enclosures.iter().flat_map(|e| &e.items).filter(|i| i.kind == ItemKind::Device || i.kind.is_profile()).filter_map(|i| find(&i.part));
    let part_cols: Vec<_> = super::PART_COLUMNS.iter().filter(|c| listed().any(|p| !(c.2)(&p).trim().is_empty())).collect();
    let mut cols = vec![(tr_const!("Enclosure"), 0.7), (tr_const!("Pos"), 0.4), (tr_const!("Device tag"), 0.9), (tr_const!("Description"), 2.0), (tr_const!("Part number"), 1.4)];
    cols.extend(part_cols.iter().map(|c| (c.0, c.1)));
    cols.extend([(tr_const!("Mounting"), 0.8), (tr_const!("Position (mm)"), 0.9), (tr_const!("Size (mm)"), 0.9), (tr_const!("Length (mm)"), 0.7)]);
    let mut t = Table::with_widths(&cols);
    t.other_tag_columns = vec![2];
    let order = |a: &&openecraft_core::panel::PanelItem, b: &&openecraft_core::panel::PanelItem| a.face.order().cmp(&b.face.order()).then(a.y.round().total_cmp(&b.y.round())).then(a.x.total_cmp(&b.x));
    for e in &prj.layout.enclosures {
        // The devices, then the rails, ducts and busbars to cut to length with their
        // cross-section (width × height) and cut length.
        let mut devices: Vec<_> = e.items.iter().filter(|i| i.kind == ItemKind::Device).collect();
        devices.sort_by(order);
        let mut profiles: Vec<_> = e.items.iter().filter(|i| i.kind.is_profile()).collect();
        profiles.sort_by(|a, b| a.kind.layer().cmp(&b.kind.layer()).then(order(a, b)));
        for (n, it) in devices.into_iter().chain(profiles).enumerate() {
            let part = find(&it.part);
            let part = part.as_deref();
            let part_text = || part.map(|p| p.description_in(&prj.languages.source).to_string()).filter(|d| !d.is_empty());
            let (description, target, size, length) = if it.kind == ItemKind::Device {
                let data = prj.devices.get(&it.tag);
                let description = data.map(|d| d.description.clone()).filter(|d| !d.is_empty()).or_else(part_text).unwrap_or_default();
                let target = idx.devices.get(&it.tag).and_then(|d| d.mains.first().or(d.others.first())).map(|l| (l.page, l.sym_id));
                (description, target, format!("{:.0} × {:.0}", it.w, it.h), String::new())
            } else {
                (part_text().unwrap_or_else(|| it.kind.title().into()), None, it.profile_section(), openecraft_core::panel::mm_text(it.length()))
            };
            let mut row = vec![e.name.clone(), (n + 1).to_string(), it.tag.clone(), description, it.part.clone()];
            row.extend(part_cols.iter().map(|c| part.map(|p| (c.2)(p).to_string()).unwrap_or_default()));
            row.extend([it.face.title().into(), format!("{:.0} / {:.0}", it.x, it.y), size, length]);
            t.push(row, target);
        }
    }
    t
}

#[cfg(test)]
mod tests;
