//! The terminal diagram, strip by strip: after a change of device tags only the strips that show one of them are made again.

use super::diagrams::{terminal_extras, ByPin, Phases, Wired};
use super::kept::State;
use super::{address_at, addresses_by_net, Addresses, Table};
use openecraft_core::frame;
use openecraft_core::model::{natural_cmp, Project, StripReport, SymbolInst};
use openecraft_core::netlist::{as_drawn, opened_terminals, pin_designation, Connection, Netlist, PinRef};
use openecraft_core::report_queries::Reader;
use openecraft_core::strips::{self, ElementKind};
use openecraft_core::symbols::Func;
use openecraft_i18n::{tr, tr_const};
use std::collections::{BTreeSet, HashMap, HashSet};

/// The columns of the diagram.
const COLUMNS: usize = 15;

/// A row and where it leads.
type Row = (Vec<String>, Option<(usize, u64)>);

/// The rows of a strip with where each leads, and what they show beside the strip itself.
struct StripRows {
    strip: String,
    rows: Vec<Row>,
    /// The nets with the terminal sides apart whose connection points are named.
    nets: HashSet<usize>,
    /// The nets whose phase is the conductor of a terminal and whose PLC address it names.
    fed: HashSet<usize>,
    /// The symbols (page, place) at the other end of a connection.
    ends: HashSet<(usize, usize)>,
}

/// The terminal diagram with what it was made from, for the next one.
struct Diagram {
    state: State,
    by_pin: ByPin,
    phases: Phases,
    addresses: Addresses,
    strips: Vec<StripRows>,
}

/// The terminal diagram of the reader's project, from the one before where only device tags changed.
pub(super) fn terminal_diagram_kept(rd: &Reader) -> Table {
    const NAME: &str = "terminal_diagram";
    let before = rd.take_kept::<Diagram>(NAME).and_then(|mut d| d.follow(rd).then_some(d));
    let diagram = before.unwrap_or_else(|| Diagram::new(State::read(rd)));
    let table = table(&diagram.strips);
    rd.keep(NAME, diagram);
    table
}

pub(super) fn terminal_diagram(prj: &Project, nl: &Netlist, open: &Netlist, conns: &[Connection]) -> Table {
    let nl = &*as_drawn(prj, nl);
    let (by_pin, phases, addresses) = (ByPin::new(conns), Phases::new(prj, nl), addresses_by_net(prj, nl));
    table(&strip_rows(prj, (nl, open), &Wired { conns, by_pin: &by_pin }, (&phases, &addresses), strips::strip_tags(prj)))
}

impl Diagram {
    fn new(state: State) -> Diagram {
        let State { prj, netlist, open, connections, .. } = &state;
        let nl = as_drawn(prj, netlist);
        let (by_pin, phases, addresses) = (ByPin::new(connections), Phases::new(prj, netlist), addresses_by_net(prj, &nl));
        let made = || strip_rows(prj, (&nl, open), &Wired { conns: connections, by_pin: &by_pin }, (&phases, &addresses), strips::strip_tags(prj));
        let strips = frame::with_column_offsets(prj, made);
        drop(nl);
        Diagram { state, by_pin, phases, addresses, strips }
    }

    /// Goes on to the project of now; `false` when it has to be made anew.
    fn follow(&mut self, rd: &Reader) -> bool {
        let Some(changed) = self.state.follow(rd) else { return false };
        if changed.tags.is_empty() {
            return true;
        }
        let State { prj, netlist, open, connections, .. } = &self.state;
        // The nets of the state have every terminal closed.
        if opened_terminals(prj).next().is_some() {
            return false;
        }
        // A piece of a terminal brings the nets of another place, which the rows know nothing of.
        if prj.pages.iter().any(|p| p.symbols.iter().any(SymbolInst::is_piece)) {
            return false;
        }
        let (nets, mut fed) = (changed.nets(open), self.phases.follow(prj, netlist, &changed));
        // The points of a card are found by its tag.
        let addresses = addresses_by_net(prj, netlist);
        fed.extend(addresses.keys().chain(self.addresses.keys()).filter(|net| addresses.get(net) != self.addresses.get(net)));
        self.addresses = addresses;
        self.strips.retain(|s| !changed.tags.contains(&s.strip));
        let shows = |s: &StripRows| !s.nets.is_disjoint(&nets) || !s.fed.is_disjoint(&fed) || !s.ends.is_disjoint(&changed.named);
        // The strips with a changed tag that there are now, as `strips::strip_tags` finds them.
        let mut again: BTreeSet<String> = changed.tags.iter().filter(|t| prj.strips.contains_key(t.as_str())).cloned().collect();
        let symbols = changed.symbols.iter().map(|&(page, sym)| &prj.pages[page].symbols[sym]);
        again.extend(symbols.filter(|s| changed.tags.contains(&s.tag) && prj.symbol(&s.sym).is_some_and(|d| s.func(&d) == Func::Terminal)).map(|s| s.tag.clone()));
        again.extend(self.strips.iter().filter(|s| shows(s)).map(|s| s.strip.clone()));
        if again.is_empty() {
            return true;
        }
        self.strips.retain(|s| !again.contains(&s.strip));
        let wired = Wired { conns: connections, by_pin: &self.by_pin };
        let made = frame::with_column_offsets(prj, || strip_rows(prj, (netlist, open), &wired, (&self.phases, &self.addresses), again.into_iter().collect()));
        self.strips.extend(made);
        self.strips.sort_by(|a, b| natural_cmp(&a.strip, &b.strip));
        true
    }
}

fn table(strips: &[StripRows]) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Strip"), 0.8),
        (tr_const!("Terminal"), 0.7),
        (tr_const!("Level"), 0.4),
        (tr_const!("Jumper"), 0.5),
        (tr_const!("External (top)"), 3.0),
        (tr_const!("Internal (bottom)"), 3.0),
        (tr_const!("Potential"), 1.0),
        (tr_const!("Location"), 0.8),
        (tr_const!("Function text"), 1.6),
        (tr_const!("Jumper kind"), 0.8),
        (tr_const!("Conductor kind"), 0.5),
        (tr_const!("External wired"), 2.0),
        (tr_const!("Internal wired"), 2.0),
        (tr_const!("PLC address"), 0.8),
        (tr_const!("Terminal type"), 0.8),
    ]);
    t.other_tag_columns = vec![0, 4, 5, 11, 12];
    for (row, target) in strips.iter().flat_map(|s| &s.rows) {
        t.push(row.clone(), *target);
    }
    t
}

/// The function text of a terminal, with a mark where it is drawn open.
fn marked_text(text: &str, opened: bool) -> String {
    let mark = if opened { tr("(open)") } else { "" };
    [text, mark].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ")
}

/// A connection point of a terminal, wherever it is drawn.
struct Clamp {
    bottom: bool,
    /// The point of the drawing that shows it first, and its designation.
    pin: usize,
    name: String,
    ends: Vec<PinRef>,
}

/// The connection points of the terminal drawn at `terminal` with those of its `pieces` (roadmap F08.9). The point of a
/// piece is that of the same designation, one without a designation that of the terminal at its place, as the netlist
/// joins them; what no drawing before shows is a further point.
fn clamps(prj: &Project, terminal: (usize, usize), pieces: &[(usize, usize)]) -> Vec<Clamp> {
    let mut out: Vec<Clamp> = Vec::new();
    let mut last = 0;
    for &(page, sym) in std::iter::once(&terminal).chain(pieces) {
        let (s, own) = (&prj.pages[page].symbols[sym], (page, sym) == terminal);
        for bottom in [false, true] {
            for pin in prj.symbol(&s.sym).map_or_else(|| vec![usize::from(bottom)], |d| d.side_pins(bottom)) {
                let (end, name) = (PinRef { page, sym, pin }, s.pins.get(pin).cloned().unwrap_or_default());
                let known = match name.is_empty() {
                    _ if own => None,
                    true => out.iter_mut().find(|c| (c.ends[0].page, c.ends[0].sym) == terminal && c.pin == pin.min(last)),
                    false => out.iter_mut().find(|c| c.name == name),
                };
                match known {
                    Some(c) => c.ends.push(end),
                    None => out.push(Clamp { bottom, pin, name, ends: vec![end] }),
                }
                last = last.max(if own { pin } else { 0 });
            }
        }
    }
    out
}

/// The terminal diagram by connection point: a row for each pair of an external and an internal connection point, so
/// that a terminal with more than two has several. A point is named by its designation, else by its place in the
/// symbol; one without a connection has no target. Jumpers are no targets: the first row of a terminal has their number.
pub(super) fn terminal_points(prj: &Project, nl: &Netlist, open: &Netlist, conns: &[Connection]) -> Table {
    let nl = &*as_drawn(prj, nl);
    let mut t = Table::with_widths(&[
        (tr_const!("Strip"), 0.8),
        (tr_const!("Terminal"), 0.7),
        (tr_const!("Level"), 0.4),
        (tr_const!("Jumper"), 0.5),
        (tr_const!("External target"), 1.6),
        (tr_const!("External cable"), 1.0),
        (tr_const!("External point"), 0.6),
        (tr_const!("Internal point"), 0.6),
        (tr_const!("Internal cable"), 1.0),
        (tr_const!("Internal target"), 1.6),
        (tr_const!("Potential"), 1.0),
        (tr_const!("PLC address"), 0.8),
        (tr_const!("Function text"), 1.6),
        (tr_const!("Location"), 0.8),
    ]);
    t.other_tag_columns = vec![0, 4, 5, 8, 9];
    let mut tags = strips::strip_tags(prj);
    tags.retain(|strip| prj.strip_listed(strip, StripReport::TerminalDiagram));
    let _kept = strips::keep_strips(prj, &tags.iter().map(String::as_str).collect());
    let mut targets = strips::NetTargets::new(prj, open);
    let addresses = addresses_by_net(prj, nl);
    let pieces = prj.pieces();
    let mut at: HashMap<PinRef, Vec<(PinRef, &Connection)>> = HashMap::new();
    for c in conns.iter().filter(|c| c.joint.is_empty()) {
        at.entry(c.a).or_default().push((c.b, c));
        at.entry(c.b).or_default().push((c.a, c));
    }
    for strip in &tags {
        let below = prj.strips.get(strip).is_some_and(|d| d.external_below);
        for r in strips::rows_of(strip, nl, &mut targets) {
            let number = |n: u32, from: u32| if n > from { n.to_string() } else { String::new() };
            let mut row = vec![String::new(); t.headers.len()];
            (row[0], row[1], row[2], row[3]) = (strip.clone(), r.label, number(r.level.into(), 1), number(r.jumper, 0));
            (row[10], row[12], row[13]) = (r.potential, r.function_text, r.location);
            let Some(term) = &r.terminal else {
                (row[4], row[9]) = (r.external, r.internal);
                t.push(row, None);
                continue;
            };
            let s = &prj.pages[term.page].symbols[term.sym];
            row[1].clone_from(&term.key);
            row[11] = address_at(&addresses, nl, term.id);
            row[12] = marked_text(&row[12], s.opened);
            let clamps = clamps(prj, (term.page, term.sym), pieces.get(&s.id).map_or(&[], Vec::as_slice));
            let drawn = |end: &PinRef| clamps.iter().any(|c| c.ends.iter().any(|e| (e.page, e.sym) == (end.page, end.sym)));
            // Designation, targets and cables with their cores of a connection point.
            let point = |clamp: &Clamp| -> [String; 3] {
                let ends = clamp.ends.iter().flat_map(|end| at.get(end).into_iter().flatten()).filter(|(other, _)| !drawn(other));
                let (targets, cables): (Vec<String>, Vec<String>) = ends.map(|(other, c)| (pin_designation(prj, *other), format!("{} {}", c.cable, c.core).trim().to_string())).unzip();
                let name = if clamp.name.is_empty() { (clamp.pin + 1).to_string() } else { clamp.name.clone() };
                [name, targets.join(", "), cables.into_iter().filter(|c| !c.is_empty()).collect::<Vec<_>>().join(", ")]
            };
            let side = |bottom: bool| -> Vec<[String; 3]> { clamps.iter().filter(|c| c.bottom == bottom).map(point).collect() };
            let (external, internal) = (side(below), side(!below));
            for i in 0..external.len().max(internal.len()).max(1) {
                let mut row = row.clone();
                if i > 0 {
                    row[3].clear();
                }
                [row[6], row[4], row[5]] = external.get(i).cloned().unwrap_or_default();
                [row[7], row[9], row[8]] = internal.get(i).cloned().unwrap_or_default();
                t.push(row, Some((term.page, term.id)));
            }
        }
    }
    t
}

/// The rows of the strips `tags` the diagram shows, in their order. The pages, the nets and the connections are gone through once, not for
/// every strip and terminal.
fn strip_rows(prj: &Project, (nl, open): (&Netlist, &Netlist), wired: &Wired, (phases, addresses): (&Phases, &Addresses), mut tags: Vec<String>) -> Vec<StripRows> {
    tags.retain(|strip| prj.strip_listed(strip, StripReport::TerminalDiagram));
    let _kept = strips::keep_strips(prj, &tags.iter().map(String::as_str).collect());
    let mut targets = strips::NetTargets::new(prj, open);
    let mut out = Vec::with_capacity(tags.len());
    for strip in tags {
        #[cfg(test)]
        super::kept::MADE.with(|m| m.set((m.get().0 + 1, m.get().1)));
        let mut read = StripRows { rows: Vec::new(), nets: HashSet::new(), fed: HashSet::new(), ends: HashSet::new(), strip };
        read.note(prj, nl, open, wired);
        let strip = &read.strip;
        let mut push = |row: Vec<String>, target| read.rows.push((row, target));
        let mut rows = strips::rows_of(strip, nl, &mut targets);
        let strip_jumpers = strips::strip_jumpers(prj, strip);
        let of_strip = strips::strip_terminal_type(prj, strip);
        // In the order of the strip on the rail, with its end brackets and end plates.
        for e in strips::strip_layout(prj, strip) {
            let accessory = |title: &str| {
                let mut v = vec![strip.clone(), title.to_string(), String::new(), String::new(), e.part.clone()];
                v.resize(COLUMNS, String::new());
                v
            };
            match &e.kind {
                ElementKind::Terminal(_) | ElementKind::Spare(_) => {
                    // Every level of a multi-level block, the bottom level first.
                    for label in e.designations() {
                        let Some(i) = rows.iter().position(|r| r.terminal.as_ref().map_or(r.label.as_str(), |t| t.key.as_str()) == label) else { continue };
                        let r = rows.remove(i);
                        let target = r.terminal.as_ref().map(|t| (t.page, t.id));
                        let jumper = if r.jumper > 0 { r.jumper.to_string() } else { String::new() };
                        let level = if e.levels.is_empty() { String::new() } else { r.level.to_string() };
                        let name = r.terminal.as_ref().map_or(r.label.clone(), |t| t.key.clone());
                        let phase = r.terminal.as_ref().and_then(|t| nl.pin_net.get(&(t.id, 0))).and_then(|n| phases.by_net.get(n)).map(String::as_str);
                        let [kind, conductor, ext_wired, int_wired] = terminal_extras(prj, wired, strip, &r, &strip_jumpers, phase);
                        let address = r.terminal.as_ref().map(|t| address_at(addresses, nl, t.id)).unwrap_or_default();
                        let terminal_type = r.terminal.as_ref().map(|t| tr(strips::terminal_type_in(prj, &prj.pages[t.page].symbols[t.sym], || of_strip)).to_string()).unwrap_or_default();
                        let function_text = marked_text(&r.function_text, r.terminal.as_ref().is_some_and(|t| prj.pages[t.page].symbols[t.sym].opened));
                        push(vec![strip.clone(), name, level, jumper, r.external, r.internal, r.potential, r.location, function_text, kind, conductor, ext_wired, int_wired, address, terminal_type], target);
                    }
                }
                ElementKind::EndBracket => push(accessory(tr("End bracket")), None),
                ElementKind::EndPlate => push(accessory(tr("End plate")), None),
            }
        }
        // Jumpers: part, length and the teeth to break off.
        for j in strip_jumpers {
            let level = if j.level > 1 { j.level.to_string() } else { String::new() };
            let mut row = vec![strip.clone(), strips::jumper_kind_title(j.kind).into(), level, j.number.to_string(), j.part.clone(), j.length_text(), String::new(), j.broken_text(), j.span_text()];
            row.resize(COLUMNS, String::new());
            push(row, None);
        }
        out.push(read);
    }
    out
}

impl StripRows {
    /// Notes the nets and the symbols the rows of the terminals name: those at every connection point of them.
    fn note(&mut self, prj: &Project, nl: &Netlist, open: &Netlist, wired: &Wired) {
        for t in strips::terminals(prj, &self.strip) {
            let points = prj.symbol(&prj.pages[t.page].symbols[t.sym].sym).map_or(0, |d| d.pins.len()).max(2);
            let pins: Vec<PinRef> = (0..points).map(|pin| PinRef { page: t.page, sym: t.sym, pin }).collect();
            self.nets.extend(pins.iter().filter_map(|p| open.pin_net.get(&(t.id, p.pin))));
            self.fed.extend(nl.pin_net.get(&(t.id, 0)));
            self.ends.extend(wired.at(&pins).into_iter().flat_map(|c| [c.a, c.b]).map(|p| (p.page, p.sym)));
        }
    }
}
