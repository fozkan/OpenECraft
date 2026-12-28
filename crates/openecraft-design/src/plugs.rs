//! Plugs: pin order, the two sides of each pin (socket and pin side), unused pins
//! of the plug parts, counterpart plugs (E-08-098) and placement problems (pins placed
//! twice, more pins than the parts have, couplings that do not hold); the definition of a plug
//! (F08.15): its pins with the contacts on them, made and changed without a placed pin.

use openecraft_i18n::{tr, tr_fmt};
use crate::model::*;
use crate::netlist::{pin_designation, Netlist};
use crate::parts::{self, FnKind, Part, PartRef, PartRole, PartsDb, PinSide};
use crate::symbols::{Func, PinKind};
use std::collections::HashMap;
pub use crate::model::plugs::{counterpart, coupled, definition, mating_plug, rename_defined, Pin, PlugData, PlugDef, PlugKind};

fn pin_kind(prj: &Project, s: &SymbolInst) -> Option<PinKind> {
    match prj.symbol(&s.sym).map(|d| s.func(&d)) {
        Some(Func::Plug(k)) => Some(k),
        _ => None,
    }
}

/// Tags of all plugs: those with a placed pin and those with a definition.
pub fn plug_tags(prj: &Project) -> Vec<String> {
    let mut v: Vec<String> = prj
        .pages
        .iter()
        .filter(|p| prj.analysed(p))
        .flat_map(|p| p.symbols.iter())
        .filter(|s| pin_kind(prj, s).is_some() && !s.tag.is_empty())
        .map(|s| s.tag.clone())
        .chain(prj.plugs.iter().filter(|(_, d)| d.definition.is_some()).map(|(t, _)| t.clone()))
        .collect();
    v.sort_by(|a, b| natural_cmp(a, b));
    v.dedup();
    v
}

/// Pin symbols of a plug in plug order: by the keys of their symbols ([`SymbolInst::sort_key`]),
/// a pin without one placed by designation among the keyed ones ([`terminal_order::sort`]),
/// then schematic order.
pub fn pins(prj: &Project, plug: &str) -> Vec<Pin> {
    let mut v = Vec::new();
    for (pi, pg) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)) {
        for (si, s) in pg.symbols.iter().enumerate() {
            if let (true, Some(kind)) = (s.tag == plug, pin_kind(prj, s)) {
                v.push(Pin { page: pi, sym: si, id: s.id, label: s.label.clone(), kind });
            }
        }
    }
    sort_pins(prj, &mut v);
    v
}

/// Sorts pins in plug order ([`pins`]).
fn sort_pins(prj: &Project, v: &mut Vec<Pin>) {
    terminal_order::sort(v, |p| prj.pages[p.page].symbols[p.sym].sort_key.as_str(), |p| &p.label, |a, b| natural_cmp(&a.label, &b.label).then((a.page, a.sym).cmp(&(b.page, b.sym))));
}

/// Gives the symbols of `order` (in their new order) the keys after a move of the `moved` ones.
fn store_order(prj: &mut Project, order: &[Pin], moved: &[bool]) {
    let keys: Vec<String> = order.iter().map(|p| prj.pages[p.page].symbols[p.sym].sort_key.clone()).collect();
    for (p, key) in order.iter().zip(terminal_order::keys_after_move(&keys, moved)) {
        prj.pages[p.page].symbols[p.sym].sort_key = key;
    }
}

/// Pin designations in plug order (each once).
pub fn designations(prj: &Project, plug: &str) -> Vec<String> {
    labels(&pins(prj, plug))
}

/// The designations of `pins` in their order (each once).
fn labels(pins: &[Pin]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for p in pins {
        if !v.contains(&p.label) {
            v.push(p.label.clone());
        }
    }
    v
}

/// The designation of pin `pin` among `labels`: the one written so, else the one that is
/// so without the blanks around it.
fn find_pin<'a>(labels: &'a [String], pin: &str, plug: &str) -> Result<&'a String, String> {
    labels.iter().find(|l| *l == pin).or_else(|| labels.iter().find(|l| l.trim() == pin.trim())).ok_or_else(|| tr_fmt!("No pin {} on plug {}", pin, plug))
}

/// Moves pin `pin` before pin `before`, or to the end of the plug (`None`); nothing is
/// renumbered, and only the keys of the moved pin's symbols change (and those of pins without
/// a key, which keep their places). A pin is found by its designation as written, else by the
/// one without blanks around it.
pub fn move_pin(prj: &mut Project, plug: &str, pin: &str, before: Option<&str>) -> Result<(), String> {
    let mut labels = designations(prj, plug);
    let pin = find_pin(&labels, pin, plug)?.clone();
    let before = before.map(|b| find_pin(&labels, b, plug).cloned()).transpose()?;
    let i = labels.iter().position(|x| *x == pin).unwrap_or_default();
    let at = before.and_then(|b| labels.iter().position(|x| *x == b));
    if move_in_list(&mut labels, i, at) {
        let mut order = pins(prj, plug);
        order.sort_by_key(|p| labels.iter().position(|l| *l == p.label));
        let moved: Vec<bool> = order.iter().map(|p| p.label == pin).collect();
        store_order(prj, &order, &moved);
    }
    Ok(())
}

/// Where the up and down buttons move the pin at `index` (in plug order): its designation
/// and the pin to put it before (`None`: the end); `None` when it cannot move that way.
pub fn step(prj: &Project, plug: &str, index: usize, up: bool) -> Option<(String, Option<String>)> {
    list_step(&designations(prj, plug), index, up)
}

/// Forgets the order: the pins lose their keys and are sorted by designation.
pub fn sort(prj: &mut Project, plug: &str) {
    for p in pins(prj, plug) {
        prj.pages[p.page].symbols[p.sym].sort_key.clear();
    }
}

/// Couples `plug` and `other` (E-08-098): each row holds the device id of the other, and their
/// pins of the same designation mate. A plug coupled to a third one before is uncoupled from it.
/// Refused for a tag that is no plug (a terminal strip, say) and for a plug with itself.
pub fn couple(prj: &mut Project, plug: &str, other: &str) -> Result<(), String> {
    let tags = plug_tags(prj);
    for t in [plug, other] {
        if !tags.iter().any(|x| x == t) {
            return Err(tr_fmt!("No plug {}", t));
        }
    }
    if plug == other {
        return Err(tr_fmt!("Plug {} cannot be its own counterpart", plug));
    }
    if same_side(prj, plug, other) {
        return Err(tr_fmt!("Plugs {} and {} are of the same side and cannot be coupled", plug, other));
    }
    if prj.device_id(plug).is_none() || prj.device_id(other).is_none() {
        prj.sync_device_ids();
    }
    let ids = (prj.device_id(plug), prj.device_id(other));
    let (Some(a), Some(b)) = ids else {
        return Err(tr_fmt!("No plug {}", if ids.0.is_none() { plug } else { other }));
    };
    uncouple(prj, plug);
    uncouple(prj, other);
    prj.plugs.entry(plug.to_string()).or_default().mate = Some(b);
    prj.plugs.entry(other.to_string()).or_default().mate = Some(a);
    Ok(())
}

/// Whether the definitions of both plugs say pins alone, or both sockets alone: they do not mate.
/// The defined pins count, without any the side given; a plug without a definition says nothing.
fn same_side(prj: &Project, plug: &str, other: &str) -> bool {
    match (definition(prj, plug), definition(prj, other)) {
        (Some(a), Some(b)) => side_of(a) == side_of(b) && side_of(a) != PinKind::Pair,
        _ => false,
    }
}

/// Uncouples `plug` from its counterpart, on both rows; the tag of the counterpart it had
/// (`None` also for one that is gone). Every row that names `plug` as its counterpart is
/// cleared, also that of a deleted plug.
pub fn uncouple(prj: &mut Project, plug: &str) -> Option<String> {
    let other = counterpart(prj, plug);
    let own = prj.device_id(plug);
    let tags: Vec<String> = prj.plugs.iter().filter(|(t, d)| t.as_str() == plug || (d.mate.is_some() && d.mate == own)).map(|(t, _)| t.clone()).collect();
    for tag in tags {
        if let Some(data) = prj.plugs.get_mut(&tag) {
            data.mate = None;
            if *data == PlugData::default() {
                prj.plugs.remove(&tag);
            }
        }
    }
    other
}

/// Number of pins of the plug's parts (the part with the most `Plug pin` functions,
/// as male and female housings each carry all pins); `None` without such parts. A plug with defined
/// pins has all those its housings name: inserts of a modular plug carry pins of their own.
pub fn capacity(prj: &Project, plug: &str) -> Option<usize> {
    let data = prj.devices.get(plug)?;
    let most = data
        .parts
        .iter()
        .filter(|r| r.of_device())
        .filter_map(|r| crate::parts::find_part(prj, None, &r.number))
        .map(|p| p.functions.iter().filter(|f| f.kind == FnKind::PlugPin).count())
        .filter(|n| *n > 0)
        .max()?;
    let named = definition(prj, plug).filter(|d| !d.pins.is_empty()).map_or(0, |d| part_pins(prj, plug, d.side).len());
    Some(most.max(named))
}

/// One pin designation of a plug with what is connected on both sides.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub label: String,
    /// Placed symbols of this pin; empty for unused pins of the plug parts.
    pub pins: Vec<Pin>,
    /// What no symbol shows yet of a pin of the definition.
    pub open: Option<PinKind>,
    /// Connection points wired to the socket side (female) and to the pin side (male).
    pub socket: String,
    pub pin: String,
    pub potential: String,
    pub location: String,
    pub function_text: String,
}

fn targets(prj: &Project, open: &Netlist, ends: &[(u64, usize)], own: &[(usize, usize)]) -> String {
    let mut v: Vec<String> = ends
        .iter()
        .filter_map(|e| open.pin_net.get(e))
        .flat_map(|&n| open.nets[n].pins.iter())
        .filter(|p| !own.contains(&(p.page, p.sym)))
        .map(|p| pin_designation(prj, *p))
        .collect();
    v.sort_by(|a, b| natural_cmp(a, b));
    v.dedup();
    v.join(", ")
}

/// Plug diagram rows: one per pin designation in plug order, those of the definition no symbol
/// shows among them; for a plug without defined pins then the unused pins of the plug parts. `nl`: potentials, `open`: plug sides apart.
pub fn rows(prj: &Project, plug: &str, nl: &Netlist, open: &Netlist) -> Vec<Row> {
    let mates = mating_plug(prj, plug).map(|o| pins(prj, &o)).unwrap_or_default();
    rows_of(prj, plug, &pins(prj, plug), &mates, nl, open)
}

/// The rows of every plug by tag, each as [`rows`] gives them: the pages are read once for all plugs.
pub fn all_rows(prj: &Project, nl: &Netlist, open: &Netlist) -> Vec<(String, Vec<Row>)> {
    let by_plug = pins_by_plug(prj);
    let of = |plug: &str| by_plug.get(plug).map(Vec::as_slice).unwrap_or_default();
    plug_tags(prj)
        .into_iter()
        .map(|plug| {
            let rows = rows_of(prj, &plug, of(&plug), mating_plug(prj, &plug).as_deref().map(of).unwrap_or_default(), nl, open);
            (plug, rows)
        })
        .collect()
}

/// The pins of every plug in plug order ([`pins`]) by its tag.
fn pins_by_plug(prj: &Project) -> HashMap<&str, Vec<Pin>> {
    let mut by_plug: HashMap<&str, Vec<Pin>> = HashMap::new();
    for (pi, pg) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)) {
        for (si, s) in pg.symbols.iter().enumerate() {
            if let Some(kind) = pin_kind(prj, s) {
                by_plug.entry(s.tag.as_str()).or_default().push(Pin { page: pi, sym: si, id: s.id, label: s.label.clone(), kind });
            }
        }
    }
    by_plug.values_mut().for_each(|v| sort_pins(prj, v));
    by_plug
}

/// One side of a pin of a plug (F08.17): a line of the plug window and of the list of the navigator.
#[derive(Clone, Debug, PartialEq)]
pub struct SideRow {
    pub plug: String,
    pub label: String,
    pub side: PinSide,
    /// The pin has the other side under the same tag too.
    pub both: bool,
    /// It is a pin of the definition of the plug.
    pub defined: bool,
    /// The placed symbols that show this side.
    pub pins: Vec<Pin>,
    /// What no symbol shows yet of a pin of the definition, when this side is of it.
    pub open: Option<PinKind>,
    /// The part numbers of the housings, and of the contacts on the pin.
    pub housing: Vec<String>,
    pub contacts: Vec<String>,
    /// The connection points wired to it.
    pub connected: String,
    pub potential: String,
    pub text: String,
    pub location: String,
    /// The plug coupled with its plug.
    pub counterpart: Option<String>,
}

/// The sides of the pins of the plugs `keep` takes, plug by plug in plug order, the male side of a pin
/// first; the unused pins of the plug parts among them. The pages are read once for all plugs.
pub fn sides(prj: &Project, nl: &Netlist, open: &Netlist, keep: impl Fn(&str) -> bool) -> Vec<SideRow> {
    let by_plug = pins_by_plug(prj);
    let of = |plug: &str| by_plug.get(plug).map(Vec::as_slice).unwrap_or_default();
    let mut out = Vec::new();
    for plug in plug_tags(prj).into_iter().filter(|t| keep(t)) {
        let (all, other) = (of(&plug), mating_plug(prj, &plug));
        let mates = other.as_deref().map(of).unwrap_or_default();
        let own: Vec<(usize, usize)> = all.iter().chain(mates).map(|p| (p.page, p.sym)).collect();
        let kinds = PinKinds::of(prj, &plug, all);
        let housings = housings(prj, &plug);
        for r in rows_of(prj, &plug, all, mates, nl, open) {
            let kind = kinds.get(&r.label);
            for side in PinSide::ALL.into_iter().filter(|s| kind == PinKind::Pair || kind == pin_kind_of(*s)) {
                let pins: Vec<Pin> = r.pins.iter().filter(|p| shows(p.kind, side)).cloned().collect();
                let ends: Vec<(u64, usize)> = pins.iter().map(|p| (p.id, usize::from(p.kind == PinKind::Pair && side == PinSide::Male))).collect();
                let first = pins.first().map(|p| (p.page, &prj.pages[p.page].symbols[p.sym]));
                let mut locations: Vec<String> = pins.iter().map(|p| crate::frame::reference(prj, p.page, prj.pages[p.page].symbols[p.sym].pos)).collect();
                locations.dedup();
                out.push(SideRow {
                    plug: plug.clone(),
                    side,
                    both: kind == PinKind::Pair,
                    defined: kinds.defined.is_some_and(|d| d.pins.contains_key(&r.label)),
                    open: r.open.filter(|k| shows(*k, side)),
                    housing: housings.iter().filter(|(_, g)| kind != PinKind::Pair || g.is_none_or(|g| g == side)).map(|(n, _)| n.clone()).collect(),
                    contacts: contacts_on(prj, &plug, &r.label).filter(|c| contact_side(prj, c, kind) == side).map(|c| c.number.clone()).collect(),
                    connected: targets(prj, open, &ends, &own),
                    potential: ends.first().and_then(|e| nl.pin_net.get(e)).map(|&n| crate::potentials::name_at(prj, nl, n)).unwrap_or_default(),
                    text: first.map(|(page, s)| crate::text::function_text(prj, page, s).replace('\n', " ")).unwrap_or_default(),
                    location: locations.join(", "),
                    counterpart: other.clone(),
                    label: r.label.clone(),
                    pins,
                });
            }
        }
    }
    out
}

/// The sides of the pins of `plug` and of the plug coupled with it, those of one designation together:
/// the pins of `plug` in plug order, then those only the other one has.
pub fn pair_sides(prj: &Project, nl: &Netlist, open: &Netlist, plug: &str) -> Vec<SideRow> {
    let other = mating_plug(prj, plug);
    let (mut own, others): (Vec<SideRow>, Vec<SideRow>) = sides(prj, nl, open, |t| t == plug || Some(t) == other.as_deref()).into_iter().partition(|s| s.plug == plug);
    for s in others {
        let at = own.iter().rposition(|o| o.label == s.label).map_or(own.len(), |i| i + 1);
        own.insert(at, s);
    }
    own
}

fn pin_kind_of(side: PinSide) -> PinKind {
    match side {
        PinSide::Male => PinKind::Male,
        PinSide::Female => PinKind::Female,
    }
}

/// Whether a pin or symbol of the kind `kind` has the side `side`.
fn shows(kind: PinKind, side: PinSide) -> bool {
    kind == PinKind::Pair || kind == pin_kind_of(side)
}

/// What the pins of a plug are: as the definition says and the symbols show together; an unused pin of
/// a part as its housing says, else as the others are.
struct PinKinds<'a> {
    defined: Option<&'a PlugDef>,
    kinds: HashMap<String, PinKind>,
    others: PinKind,
}

impl PinKinds<'_> {
    fn of<'a>(prj: &'a Project, plug: &str, placed: &[Pin]) -> PinKinds<'a> {
        let defined = definition(prj, plug);
        let mut kinds: HashMap<String, PinKind> = defined.map(|d| d.pins.iter().map(|(l, k)| (l.clone(), *k)).collect()).unwrap_or_default();
        for p in placed {
            kinds.entry(p.label.clone()).and_modify(|k| *k = joined(*k, p.kind)).or_insert(p.kind);
        }
        let others = placed.iter().map(|p| p.kind).reduce(joined).unwrap_or(defined.map_or(PinKind::Pair, |d| d.side));
        for (label, kind) in part_pins(prj, plug, others) {
            kinds.entry(label).or_insert(kind);
        }
        PinKinds { defined, kinds, others }
    }

    fn get(&self, label: &str) -> PinKind {
        self.kinds.get(label).copied().unwrap_or(self.others)
    }
}

/// The side a part is of (`Gender` of the technical data).
fn gender(part: &Part) -> Option<PinSide> {
    PinSide::ALL.into_iter().find(|s| part.tech_value("Gender") == Some(s.name()))
}

/// The housings of a plug, its parts but accessories and contacts, with their sides.
fn housings(prj: &Project, plug: &str) -> Vec<(String, Option<PinSide>)> {
    let rows = prj.devices.get(plug).into_iter().flat_map(|d| &d.parts).filter(|r| r.of_device() && r.role != PartRole::Accessory);
    rows.map(|r| (r.number.clone(), parts::find_part(prj, None, &r.number).and_then(|p| gender(&p)))).collect()
}

fn contacts_on<'a, 'l>(prj: &'a Project, plug: &str, label: &'l str) -> impl Iterator<Item = &'a PartRef> + use<'a, 'l> {
    prj.devices.get(plug).into_iter().flat_map(|d| &d.parts).filter(move |r| r.pins.iter().any(|p| p == label))
}

/// The side of the contact `r` on a pin of the kind `kind`: that of a pin with one side, else the one it was
/// put on, else its `Gender`. One that says none stands on one side only, since it is counted once.
fn contact_side(prj: &Project, r: &PartRef, kind: PinKind) -> PinSide {
    match kind {
        PinKind::Male => PinSide::Male,
        PinKind::Female => PinSide::Female,
        PinKind::Pair => r.side.or_else(|| gender(&*parts::find_part(prj, None, &r.number)?)).unwrap_or(PinSide::Male),
    }
}

/// [`rows`] of a plug with the pins `all` and those of its counterpart (`mates`), both in plug order.
fn rows_of(prj: &Project, plug: &str, all: &[Pin], mates: &[Pin], nl: &Netlist, open: &Netlist) -> Vec<Row> {
    let own: Vec<(usize, usize)> = all.iter().chain(mates).map(|p| (p.page, p.sym)).collect();
    let mut out = Vec::new();
    let open_pins = open_of(prj, plug, all);
    for label in labels_with(prj, all, &open_pins) {
        let pins: Vec<Pin> = all.iter().filter(|p| p.label == label).cloned().collect();
        let (mut socket, mut pin) = (Vec::new(), Vec::new());
        for p in pins.iter().chain(mates.iter().filter(|p| p.label == label)) {
            match p.kind {
                PinKind::Pair => {
                    socket.push((p.id, 0));
                    pin.push((p.id, 1));
                }
                PinKind::Female => socket.push((p.id, 0)),
                PinKind::Male => pin.push((p.id, 0)),
            }
        }
        let first = pins.first().map(|p| &prj.pages[p.page].symbols[p.sym]);
        let open_kind = open_pins.iter().find(|(l, _)| *l == label).map(|(_, k)| *k);
        let mut locations: Vec<String> = pins.iter().map(|p| crate::frame::reference(prj, p.page, prj.pages[p.page].symbols[p.sym].pos)).collect();
        locations.dedup();
        out.push(Row {
            socket: targets(prj, open, &socket, &own),
            pin: targets(prj, open, &pin, &own),
            potential: first.and_then(|s| nl.pin_net.get(&(s.id, 0))).map(|&n| crate::potentials::name_at(prj, nl, n)).unwrap_or_default(),
            location: locations.join(", "),
            function_text: match first {
                Some(s) => crate::text::function_text(prj, pins[0].page, s).replace('\n', " "),
                None => tr("Not placed").to_string(),
            },
            label,
            pins,
            open: open_kind,
        });
    }
    // A definition with pins says itself which ones the plug has.
    if let Some(n) = capacity(prj, plug).filter(|_| definition(prj, plug).is_none_or(|d| d.pins.is_empty())) {
        for i in 1..=n {
            let label = i.to_string();
            if !out.iter().any(|r| r.label == label) {
                out.push(Row { label, pins: Vec::new(), open: None, socket: String::new(), pin: String::new(), potential: String::new(), location: String::new(), function_text: "spare".into() });
            }
        }
    }
    out
}

/// Placement problems of all plugs: (message, jump target).
pub fn problems(prj: &Project) -> Vec<(String, Option<(usize, u64)>)> {
    let mut v = Vec::new();
    for plug in plug_tags(prj) {
        let all = pins(prj, &plug);
        let mut labels: Vec<&str> = Vec::new();
        for p in &all {
            if labels.contains(&p.label.as_str()) {
                continue;
            }
            labels.push(&p.label);
            let same: Vec<&Pin> = all.iter().filter(|x| x.label == p.label).collect();
            let males = same.iter().filter(|x| x.kind != PinKind::Female).count();
            let females = same.iter().filter(|x| x.kind != PinKind::Male).count();
            if males > 1 || females > 1 {
                let target = same.get(1).map(|x| (x.page, x.id));
                v.push((tr_fmt!("{}: pin {} placed {} times", plug, p.label, males.max(females)), target));
            }
        }
        let defined = definition(prj, &plug).map_or(0, |d| d.pins.keys().filter(|l| !labels.contains(&l.as_str())).count());
        if let Some(n) = capacity(prj, &plug).filter(|n| labels.len() + defined > *n) {
            let target = all.first().map(|x| (x.page, x.id));
            v.push(if defined > 0 { (tr_fmt!("{}: {} pins defined, the plug parts have {}", plug, labels.len() + defined, n), target) } else { (tr_fmt!("{}: {} pins used, the plug parts have {}", plug, labels.len(), n), target) });
        }
    }
    for (plug, other) in coupled(prj).iter().filter(|(a, b)| same_side(prj, a, b)) {
        v.push((tr_fmt!("Plugs {} and {} are of the same side and cannot be coupled", plug, other), pins(prj, plug).first().map(|x| (x.page, x.id))));
    }
    let tags = plug_tags(prj);
    // The row of a deleted plug is left out: its counterpart reports it.
    for plug in prj.plugs.iter().filter(|(t, d)| d.mate.is_some() && tags.contains(*t)).map(|(t, _)| t) {
        let target = pins(prj, plug).first().map(|x| (x.page, x.id));
        match counterpart(prj, plug) {
            Some(other) if !tags.contains(&other) => v.push((tr_fmt!("{}: counterpart {} is no plug", plug, other), target)),
            Some(other) if prj.plugs.get(&other).and_then(|d| d.mate) != prj.device_id(plug) => {
                v.push((tr_fmt!("{}: counterpart {} is not coupled back", plug, other), target))
            }
            Some(_) => {}
            None => v.push((tr_fmt!("{}: the counterpart plug no longer exists", plug), target)),
        }
    }
    v
}

/// Side `a` and side `b` together.
fn joined(a: PinKind, b: PinKind) -> PinKind {
    if a == b { a } else { PinKind::Pair }
}

/// What the symbols `placed` leave of a pin of the kind `kind`; `None` when they show all of it.
fn remaining(kind: PinKind, placed: impl Iterator<Item = PinKind>) -> Option<PinKind> {
    let (mut male, mut female) = (kind != PinKind::Female, kind != PinKind::Male);
    for k in placed {
        male &= k == PinKind::Female;
        female &= k == PinKind::Male;
    }
    match (male, female) {
        (true, true) => Some(PinKind::Pair),
        (true, false) => Some(PinKind::Male),
        (false, true) => Some(PinKind::Female),
        (false, false) => None,
    }
}

/// The pins of the definition of `plug` that the symbols `placed` do not show, by designation.
fn open_of(prj: &Project, plug: &str, placed: &[Pin]) -> Vec<(String, PinKind)> {
    let Some(def) = definition(prj, plug) else { return Vec::new() };
    let mut v: Vec<(String, PinKind)> =
        def.pins.iter().filter_map(|(l, k)| remaining(*k, placed.iter().filter(|p| p.label == *l).map(|p| p.kind)).map(|k| (l.clone(), k))).collect();
    v.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    v
}

/// The designations of the pins `placed` and `open` in plug order (each once): one no symbol shows
/// goes by its designation among the placed ones, as a pin without a key does ([`pins`]).
fn labels_with(prj: &Project, placed: &[Pin], open: &[(String, PinKind)]) -> Vec<String> {
    if open.is_empty() {
        return labels(placed);
    }
    let mut v: Vec<(&str, &str)> = placed.iter().map(|p| (prj.pages[p.page].symbols[p.sym].sort_key.as_str(), p.label.as_str())).collect();
    v.extend(open.iter().map(|(l, _)| ("", l.as_str())));
    terminal_order::sort(&mut v, |x| x.0, |x| x.1, |a, b| natural_cmp(a.1, b.1));
    let mut out: Vec<String> = Vec::new();
    for (_, label) in v {
        if !out.iter().any(|l| l == label) {
            out.push(label.to_string());
        }
    }
    out
}

/// The pins of the definition of `plug` no symbol shows yet: designation and what is missing.
pub fn open_pins(prj: &Project, plug: &str) -> Vec<(String, PinKind)> {
    if definition(prj, plug).is_none_or(|d| d.pins.is_empty()) { Vec::new() } else { open_of(prj, plug, &pins(prj, plug)) }
}

/// The symbol a pin of this kind is placed with.
pub fn pin_symbol(kind: PinKind) -> &'static str {
    match kind {
        PinKind::Pair => "plug_pair",
        PinKind::Male => "plug_m",
        PinKind::Female => "plug_f",
    }
}

/// What [`define`] sets; `None` leaves it.
#[derive(Clone, Debug, Default)]
pub struct Definition {
    pub kind: Option<PlugKind>,
    pub side: Option<PinKind>,
    pub text: Option<String>,
}

/// Defines `plug`, or changes its definition. A new one takes over the pins placed so far, and the
/// side they are of when none is given; no pin has to be placed. The pins of the side the
/// definition had get the new one with it. Refused for the tag of something else.
pub fn define(prj: &mut Project, plug: &str, set: Definition) -> Result<(), String> {
    let plug = plug.trim();
    if definition(prj, plug).is_none() {
        let placed = pins(prj, plug);
        if placed.is_empty() {
            crate::ops::check_tag(plug)?;
            let other = prj.all_tags().iter().any(|t| t == plug) || prj.strips.contains_key(plug) || prj.plc_cards.contains_key(plug);
            if other || prj.cable(plug).is_some() || prj.harnesses.iter().any(|h| h.tag == plug) {
                return Err(tr_fmt!("Device {} already exists", plug));
            }
        }
        let mut def = PlugDef::default();
        for p in placed.iter().filter(|p| !p.label.is_empty()) {
            def.pins.entry(p.label.clone()).and_modify(|k| *k = joined(*k, p.kind)).or_insert(p.kind);
        }
        def.side = side_of(&def);
        prj.plugs.entry(plug.to_string()).or_default().definition = Some(def);
        prj.sync_device_ids();
    }
    let Some(def) = prj.plugs.get_mut(plug).and_then(|d| d.definition.as_mut()) else { return Ok(()) };
    if let Some(kind) = set.kind {
        def.kind = kind;
    }
    if let Some(side) = set.side {
        let old = std::mem::replace(&mut def.side, side);
        def.pins.values_mut().filter(|k| **k == old).for_each(|k| *k = side);
    }
    if let Some(text) = set.text {
        def.text = text;
    }
    Ok(())
}

/// The side all pins of a definition are of, both when they differ; without pins the one it says.
fn side_of(def: &PlugDef) -> PinKind {
    def.pins.values().copied().reduce(joined).unwrap_or(def.side)
}

fn defined<'a>(prj: &'a mut Project, plug: &str) -> Result<&'a mut PlugDef, String> {
    prj.plugs.get_mut(plug).and_then(|d| d.definition.as_mut()).ok_or_else(|| tr_fmt!("Plug {} has no definition", plug))
}

/// Adds the pins `labels` to the definition of `plug`, of the kind `kind` (`None`: its side).
pub fn add_pins(prj: &mut Project, plug: &str, labels: &[String], kind: Option<PinKind>) -> Result<(), String> {
    let def = defined(prj, plug)?;
    if let Some(l) = labels.iter().find(|l| def.pins.contains_key(*l)) {
        return Err(tr_fmt!("Plug {} already has a pin {}", plug, l));
    }
    let kind = kind.unwrap_or(def.side);
    def.pins.extend(labels.iter().map(|l| (l.clone(), kind)));
    Ok(())
}

/// The pins the function definitions of the housings of `plug` name, each of the side its housing is
/// of (`Gender` of the technical data), else `side`; one the function definition does not name has
/// its place in the part as its number.
fn part_pins(prj: &Project, plug: &str, side: PinKind) -> Vec<(String, PinKind)> {
    let mut found: Vec<(String, PinKind)> = Vec::new();
    for r in prj.devices.get(plug).into_iter().flat_map(|d| &d.parts).filter(|r| r.of_device()) {
        let Some(part) = parts::find_part(prj, None, &r.number) else { continue };
        let kind = gender(&part).map_or(side, pin_kind_of);
        for (i, f) in part.functions.iter().filter(|f| f.kind == FnKind::PlugPin).enumerate() {
            let label = if f.pins.trim().is_empty() { (i + 1).to_string() } else { f.pins.trim().to_string() };
            match found.iter_mut().find(|(l, _)| *l == label) {
                Some((_, k)) => *k = joined(*k, kind),
                None => found.push((label, kind)),
            }
        }
    }
    found
}

/// Adds the pins the housings name ([`part_pins`]) that the definition of `plug` lacks. Gives how
/// many were added; the side of a definition that had no pins follows them.
pub fn add_part_pins(prj: &mut Project, plug: &str) -> Result<usize, String> {
    let side = defined(prj, plug)?.side;
    let found = part_pins(prj, plug, side);
    let def = defined(prj, plug)?;
    let (first, before) = (def.pins.is_empty(), def.pins.len());
    for (label, kind) in found {
        def.pins.entry(label).or_insert(kind);
    }
    if first && !def.pins.is_empty() {
        def.side = side_of(def);
    }
    Ok(def.pins.len() - before)
}

/// The pins `labels` of the definition of `plug`, or why one is none.
fn check_defined(prj: &Project, plug: &str, labels: &[String]) -> Result<(), String> {
    let def = definition(prj, plug).ok_or_else(|| tr_fmt!("Plug {} has no definition", plug))?;
    match labels.iter().find(|l| !def.pins.contains_key(*l)) {
        Some(l) => Err(tr_fmt!("Plug {} has no defined pin {}", plug, l)),
        None => Ok(()),
    }
}

/// Takes the pins `labels` out of the definition of `plug`, with the contacts on them; their
/// symbols stay.
pub fn remove_pins(prj: &mut Project, plug: &str, labels: &[String]) -> Result<(), String> {
    check_defined(prj, plug, labels)?;
    drop_contacts(prj, plug, labels, None);
    defined(prj, plug)?.pins.retain(|l, _| !labels.contains(l));
    Ok(())
}

/// Takes the contacts off the pins `labels`, those of `side` alone when one is given; a contact on no
/// pin any more goes. A row emptied must not stay: one without pins is a part of the whole plug.
fn drop_contacts(prj: &mut Project, plug: &str, labels: &[String], side: Option<PinSide>) {
    let Some(data) = prj.devices.get(plug) else { return };
    let kinds = side.map(|s| (s, PinKinds::of(prj, plug, &pins(prj, plug))));
    let on = |r: &PartRef, label: &String| labels.contains(label) && kinds.as_ref().is_none_or(|(s, k)| contact_side(prj, r, k.get(label)) == *s);
    let dropped: Vec<Vec<String>> = data.parts.iter().map(|r| r.pins.iter().filter(|p| on(r, p)).cloned().collect()).collect();
    if dropped.iter().all(Vec::is_empty) {
        return;
    }
    let Some(data) = prj.devices.get_mut(plug) else { return };
    let mut dropped = dropped.into_iter();
    data.parts.retain_mut(|r| {
        let contact = !r.of_device();
        let gone = dropped.next().unwrap_or_default();
        r.pins.retain(|p| !gone.contains(p));
        !contact || !r.pins.is_empty()
    });
}

/// Gives the pin `old` of the definition of `plug` the designation `new`, on its symbols and its
/// contacts too.
pub fn rename_pin(prj: &mut Project, plug: &str, old: &str, new: &str) -> Result<(), String> {
    check_defined(prj, plug, &[old.to_string()])?;
    let new = new.trim();
    if new == old {
        return Ok(());
    }
    if new.is_empty() {
        return Err(tr("A pin needs a designation").to_string());
    }
    let placed = pins(prj, plug);
    if definition(prj, plug).is_some_and(|d| d.pins.contains_key(new)) || placed.iter().any(|p| p.label == new) {
        return Err(tr_fmt!("Plug {} already has a pin {}", plug, new));
    }
    let own: Vec<&Pin> = placed.iter().filter(|p| p.label == old).collect();
    crate::placement_ops::released(prj, own.iter().map(|p| p.page).collect::<Vec<_>>())?;
    for p in own {
        prj.pages[p.page].symbols[p.sym].label = new.to_string();
    }
    rename_defined(prj, plug, old, new);
    Ok(())
}

/// Puts the parts `contacts` on each of the pins `labels` of the definition of `plug`, in the place
/// of those there; none takes them off. They are parts of the device with the pins they are on.
/// With `side` they are put on that side of the pins, and those of the other side stay.
pub fn set_contacts(prj: &mut Project, db: &PartsDb, plug: &str, labels: &[String], contacts: &[String], side: Option<PinSide>) -> Result<(), String> {
    check_defined(prj, plug, labels)?;
    if let Some(n) = contacts.iter().find(|n| parts::find_part(prj, Some(db), n).is_none()) {
        return Err(tr_fmt!("Unknown part: {}", n));
    }
    if let Some(side) = side {
        let kinds = PinKinds::of(prj, plug, &pins(prj, plug));
        if let Some(l) = labels.iter().find(|l| !shows(kinds.get(l), side)) {
            return Err(tr_fmt!("Pin {} of plug {} has only the other side", l, plug));
        }
    }
    drop_contacts(prj, plug, labels, side);
    for number in contacts {
        parts::ensure_in_project(prj, db, number);
        let rows = &mut prj.devices.entry(plug.to_string()).or_default().parts;
        let at = rows.iter().position(|r| r.number == *number && !r.of_device() && r.side == side).unwrap_or_else(|| {
            rows.push(PartRef { number: number.clone(), role: PartRole::Further, side, ..Default::default() });
            rows.len() - 1
        });
        let pins = &mut rows[at].pins;
        for l in labels {
            if !pins.contains(l) {
                pins.push(l.clone());
            }
        }
        pins.sort_by(|a, b| natural_cmp(a, b));
    }
    prj.settle_part_refs();
    Ok(())
}

/// The contacts on pin `label` of `plug`.
pub fn contacts<'a>(prj: &'a Project, plug: &str, label: &str) -> Vec<&'a str> {
    contacts_on(prj, plug, label).map(|r| r.number.as_str()).collect()
}

#[cfg(test)]
mod tests;
