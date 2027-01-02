//! Potential definitions: kind, voltage, wire colour and cross-section of a named
//! potential (L1, N, PE, +24V …). Wires without their own colour / cross-section
//! take them from the wires drawn joined to them, else from their connection class
//! ([`ConnectionClass`]) or that of a wire joined to them, else from the potential of
//! their net, otherwise from the project default. A net without a potential of its own takes
//! the one before the poles of a device that passes it on ([`potential_partner`]: the
//! wire after a circuit breaker is still L1).

use openecraft_i18n::{tr_const, tr_fmt};
use crate::model::*;
use crate::netlist::{Net, Netlist, PinRef};
use crate::units::parse_voltage;
use std::collections::{HashMap, HashSet};
pub use crate::model::potentials::{ColorCode, ConnectionClass, PotentialDef, PotentialKind, Preset, WireDefaults, rename_counters, MAX_FREQUENCY};

/// Wire colour codes of IEC 60757 with a display colour.
pub const COLORS: [(&str, &str, [u8; 3]); 15] = [
    ("BK", tr_const!("black"), [20, 20, 20]),
    ("BN", tr_const!("brown"), [120, 70, 30]),
    ("RD", tr_const!("red"), [210, 30, 30]),
    ("OG", tr_const!("orange"), [240, 130, 0]),
    ("YE", tr_const!("yellow"), [235, 205, 0]),
    ("GN", tr_const!("green"), [30, 150, 50]),
    ("BU", tr_const!("blue"), [30, 90, 210]),
    ("VT", tr_const!("violet"), [130, 50, 170]),
    ("GY", tr_const!("grey"), [130, 130, 130]),
    ("WH", tr_const!("white"), [205, 205, 205]),
    ("PK", tr_const!("pink"), [240, 140, 180]),
    ("GD", tr_const!("gold"), [200, 160, 40]),
    ("TQ", tr_const!("turquoise"), [40, 190, 190]),
    ("SR", tr_const!("silver"), [170, 170, 185]),
    ("GNYE", tr_const!("green-yellow"), [120, 180, 20]),
];

/// Colour code without separators and in upper case: `gn/ye` → `GNYE`.
pub fn normalize_color(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_uppercase()
}

/// Display colour of a colour code of IEC 60757 ([`Palette::rgb`] with those of a project).
pub fn color_rgb(code: &str) -> Option<[u8; 3]> {
    Palette::IEC.rgb(code)
}

/// Display colours of a wire colour code of IEC 60757: one, or two for two-colour codes such
/// as `GNYE` or `WHBU` (base colour first); empty for unknown codes ([`Palette::parts`] with
/// those of a project).
pub fn color_parts(code: &str) -> Vec<[u8; 3]> {
    Palette::IEC.parts(code)
}

/// The wire colour codes of a project: those of IEC 60757 ([`COLORS`]) and its own
/// ([`WireDefaults::colors`], `LBU` light blue).
#[derive(Clone, Copy, Debug)]
pub struct Palette<'a> {
    own: &'a [ColorCode],
}

impl<'a> Palette<'a> {
    /// Only the codes of IEC 60757.
    pub const IEC: Palette<'static> = Palette { own: &[] };

    pub fn of(prj: &'a Project) -> Palette<'a> {
        Palette { own: &prj.wire_defaults.colors }
    }

    pub fn new(own: &'a [ColorCode]) -> Palette<'a> {
        Palette { own }
    }

    /// Display colour of a code with one colour (`GNYE` as one, green-yellow).
    pub fn rgb(&self, code: &str) -> Option<[u8; 3]> {
        let code = normalize_color(code);
        COLORS.iter().find(|c| c.0 == code).map(|c| c.2).or_else(|| self.own.iter().find(|c| !c.code.is_empty() && normalize_color(&c.code) == code).map(|c| c.rgb))
    }

    /// Display colours of a wire colour code: one, or two for two-colour codes such as `GNYE`,
    /// `WHBU` or `WHLBU` (base colour first); empty for unknown codes.
    pub fn parts(&self, code: &str) -> Vec<[u8; 3]> {
        let code = normalize_color(code);
        if let Some(c) = self.rgb(&code).filter(|_| code != "GNYE") {
            return vec![c];
        }
        let single = |part: &str| self.rgb(part).filter(|_| part != "GNYE");
        (1..code.len())
            .filter(|&i| code.is_char_boundary(i))
            .find_map(|i| Some(vec![single(&code[..i])?, single(&code[i..])?]))
            .unwrap_or_default()
    }

    /// The name of a wire colour code, one of IEC 60757 in the language set, one of the project as it is written there; of
    /// two codes both (`white/blue`). Empty for unknown codes and one of the project without a name.
    pub fn name(&self, code: &str) -> String {
        let code = normalize_color(code);
        let of = |code: &str| {
            let iec = COLORS.iter().find(|c| c.0 == code).map(|c| openecraft_i18n::tr(c.1).to_string());
            iec.or_else(|| self.own.iter().find(|c| !c.code.is_empty() && normalize_color(&c.code) == code).map(|c| c.name.trim().to_string()))
        };
        if let Some(name) = of(&code) {
            return name;
        }
        let single = |part: &str| of(part).filter(|n| part != "GNYE" && !n.is_empty());
        (1..code.len()).filter(|&i| code.is_char_boundary(i)).find_map(|i| Some(format!("{}/{}", single(&code[..i])?, single(&code[i..])?))).unwrap_or_default()
    }

    /// A wire colour: a code of the palette or two of them (`WH/BU`).
    pub fn knows(&self, code: &str) -> bool {
        !self.parts(code).is_empty()
    }

    /// Code, name (translated for IEC 60757) and display colour of every code: those of
    /// IEC 60757 first.
    pub fn codes(&self) -> Vec<(String, String, [u8; 3])> {
        let iec = COLORS.iter().map(|(code, name, rgb)| (code.to_string(), openecraft_i18n::tr(name).to_string(), *rgb));
        iec.chain(self.own.iter().filter(|c| !c.code.is_empty()).map(|c| (normalize_color(&c.code), c.name.clone(), c.rgb))).collect()
    }

    /// The project's own codes.
    pub fn own(&self) -> &'a [ColorCode] {
        self.own
    }
}

/// The code of a new wire colour of the project, normalized (`lbu` → `LBU`): one to six
/// letters, none of IEC 60757.
pub fn own_color_code(code: &str) -> Result<String, String> {
    let n = normalize_color(code);
    if n.is_empty() || n.chars().count() > 6 || !n.chars().all(|c| c.is_alphabetic()) {
        return Err(tr_fmt!("Not a wire colour code: {} (one to six letters, e.g. LBU)", code.trim()));
    }
    if COLORS.iter().any(|c| c.0 == n) {
        return Err(tr_fmt!("{} is a colour code of IEC 60757", n));
    }
    Ok(n)
}

/// How many wire colours of the project (wires, connection definitions, potentials and the
/// default) need its own code `code`: unknown without it.
pub fn color_code_uses(prj: &Project, code: &str) -> usize {
    let code = normalize_color(code);
    let palette = Palette::of(prj);
    let others: Vec<ColorCode> = palette.own().iter().filter(|c| normalize_color(&c.code) != code).cloned().collect();
    let without = Palette::new(&others);
    let wires = prj.pages.iter().flat_map(|p| p.wires.iter().map(|w| &w.color).chain(p.conn_defs.iter().map(|c| &c.color)));
    let defs = prj.potentials.iter().map(|d| &d.color).chain(prj.connection_classes.iter().map(|c| &c.color)).chain([&prj.wire_defaults.color]);
    wires.chain(defs).filter(|c| !c.is_empty() && palette.knows(c) && !without.knows(c)).count()
}

/// Wire colour code per wire id, for drawing wires in their colour ([`net_values`], the cores of cables as
/// [`WireSettings::core_colors`](crate::model::WireSettings::core_colors) says); of the page `page` only when given.
pub fn wire_colors(prj: &Project, nl: &Netlist, open: &Netlist, page: Option<usize>) -> HashMap<u64, String> {
    let cores = prj.wire_settings.core_colors;
    let mut passed = HashMap::new();
    let values: Vec<_> = match page {
        Some(page) => open.runs_on(page).flat_map(|(net, runs)| values_on(prj, nl, open, (net, runs), page, cores, &mut passed)).collect(),
        None => open.nets.iter().filter(|n| !n.wires.is_empty()).flat_map(|net| values_of(prj, nl, net, None, cores, &mut passed)).collect(),
    };
    values.into_iter().filter(|(_, p)| !p.color.is_empty()).map(|(id, p)| (id, p.color)).collect()
}

/// The layer each wire of the page `page` is drawn as, by wire id: the one a connection definition point gives its
/// connection ([`runs`]), else that of its potential. Empty where neither names one.
pub fn wire_layers(prj: &Project, nl: &Netlist, open: &Netlist, page: usize) -> HashMap<u64, String> {
    let given: HashSet<u64> = prj.pages.iter().flat_map(|p| &p.conn_defs).filter(|c| !c.layer.is_empty()).map(|c| c.line).collect();
    let mut out = HashMap::new();
    if given.is_empty() && prj.potentials.iter().all(|d| d.layer.is_empty()) {
        return out;
    }
    let mut passed = HashMap::new();
    for (net, on) in open.runs_on(page) {
        let name = potential_and_passed(prj, nl, net, &mut passed).0;
        if let Some(d) = prj.potential(&name).filter(|d| !d.layer.is_empty()) {
            let shown = on.iter().filter(|(on, _)| *on == page).flat_map(|(_, at)| &net.wires[at.clone()]);
            out.extend(shown.map(|w| (w.1, d.layer.clone())));
        }
        if given.is_empty() || !net.wires.iter().any(|w| given.contains(&w.1)) {
            continue;
        }
        let index = crate::model::connection::Index::new(prj, net.wires.iter().map(|w| w.0));
        let runs = runs(prj, net);
        // The whole net keeps its connection points, which tell the point nearer the source.
        for run in if runs.len() == 1 { std::slice::from_ref(net) } else { &runs } {
            let layer = crate::model::connection::values_of(&crate::wirenum::points_in(prj, &index, run)).layer.text;
            if !layer.is_empty() {
                out.extend(run.wires.iter().filter(|w| w.0 == page).map(|w| (w.1, layer.clone())));
            }
        }
    }
    out
}

/// The colour and cross-section of every wire of the connection `net` (an `open` net), the one
/// answer the page, the properties, the connection and wire lists, the reports and MCP give
/// (#1059). Strongest first: what is set on the wire; for a cable core the colour its core
/// designation names and the cross-section of its cable; the connection class of the wire;
/// what is set on another wire of its run ([`runs`]), else the class of one; the potential;
/// the project default. `passed` keeps the passed potentials looked up.
pub fn net_values(prj: &Project, nl: &Netlist, net: &Net, passed: &mut HashMap<usize, Option<String>>) -> Vec<(u64, WireProps)> {
    values_of(prj, nl, net, None, CoreColors::Cable, passed)
}

/// [`net_values`] of the wires on the page `page` only: a potential has wires on every page. While no wire of its
/// pages (`runs`, [`Netlist::runs_on`]) sets a value, its colour comes from the potential and the project, and only the
/// wires shown are read.
fn values_on(prj: &Project, nl: &Netlist, open: &Netlist, (net, runs): (&Net, &[(usize, std::ops::Range<usize>)]), page: usize, cores: CoreColors, passed: &mut HashMap<usize, Option<String>>) -> Vec<(u64, WireProps)> {
    if runs.iter().any(|(page, _)| open.may_set_values(prj, *page)) {
        return values_of(prj, nl, net, Some(page), cores, passed);
    }
    let shown: Vec<(usize, u64)> = runs.iter().filter(|(on, _)| *on == page).flat_map(|(_, at)| net.wires[at.clone()].iter().copied()).collect();
    let base = connection_props(prj, nl, net, &[], passed);
    crate::wirenum::found(prj, &shown).map(|w| (w.id, own_props(prj, w, &row_core(prj, net, w), base.clone(), cores))).collect()
}

fn values_of(prj: &Project, nl: &Netlist, net: &Net, page: Option<usize>, cores: CoreColors, passed: &mut HashMap<usize, Option<String>>) -> Vec<(u64, WireProps)> {
    let all = crate::wirenum::wires_of(prj, net);
    let runs = all.iter().any(|w| sets_values(w)).then(|| runs(prj, net));
    let mut out = Vec::new();
    for run in runs.as_deref().unwrap_or(std::slice::from_ref(net)) {
        let wires = if runs.is_some() { crate::wirenum::wires_of(prj, run) } else { all.clone() };
        let base = connection_props(prj, nl, run, &wires, passed);
        let shown: Option<HashSet<u64>> = page.map(|page| run.wires.iter().filter(|w| w.0 == page).map(|w| w.1).collect());
        out.extend(wires.into_iter().filter(|w| shown.as_ref().is_none_or(|s| s.contains(&w.id))).map(|w| (w.id, own_props(prj, w, &row_core(prj, net, w), base.clone(), cores))));
    }
    out
}

/// The core of wire `w` of cable `w.cable` in the connection `net`: its own field, else the one
/// row of that cable whose connection has both ends in `net` (plan 2.29 PR 3b-2: the load
/// migration moves the field onto the row); none where several rows of the cable carry one.
pub fn row_core(prj: &Project, net: &Net, w: &Wire) -> String {
    if w.cable.is_empty() || !w.core.is_empty() {
        return w.core.clone();
    }
    let Some(cable) = prj.cable(&w.cable) else { return String::new() };
    let pins: std::collections::HashSet<(u64, usize)> = net.pins.iter().map(|p| (prj.pages[p.page].symbols[p.sym].id, p.pin)).collect();
    let mut inside = cable.core_rows.iter().filter(|r| r.connection.is_some_and(|k| k.ends().iter().all(|e| pins.contains(e))));
    match (inside.next(), inside.next()) {
        (Some(r), None) => r.name.clone(),
        _ => String::new(),
    }
}

/// Where a wire property comes from.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Source {
    #[default]
    None,
    /// Set on a wire of the connection.
    Manual,
    /// From this connection class of a wire of the connection.
    Class(String),
    /// From the definition of this potential.
    Potential(String),
    /// From the project default.
    Default,
    /// From this cable: the colour of the core, the cross-section of the cable.
    Cable(String),
}

/// Colour and cross-section a connection is made with.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct WireProps {
    pub color: String,
    pub color_source: Source,
    pub cross_section: String,
    pub cross_section_source: Source,
    /// Potential of the connection (from the netlist with bridged terminals).
    pub potential: String,
    /// The potential is the one before the poles of a device that passes it on
    /// ([`potential_partner`]), not one of the connection itself.
    pub passed: bool,
}

impl WireProps {
    /// Hint for an empty field of the wire properties: `auto: BU (potential N)`.
    pub fn hint(value: &str, source: &Source) -> String {
        match source {
            Source::Potential(p) => tr_fmt!("auto: {} (potential {})", value, p),
            Source::Class(c) => tr_fmt!("auto: {} (connection class {})", value, c),
            Source::Default => tr_fmt!("auto: {} (project default)", value),
            Source::Cable(c) => tr_fmt!("auto: {} (cable {})", value, c),
            Source::Manual => tr_fmt!("{} (set on another wire of this connection)", value),
            Source::None => String::new(),
        }
    }
}

/// Name of the potential of a connection (`open` net) in the bridged netlist: its own,
/// else the one passed on to it through the poles of devices ([`passed_potential`]).
pub fn potential_of(prj: &Project, nl: &Netlist, net: &Net) -> String {
    potential_and_passed(prj, nl, net, &mut HashMap::new()).0
}

/// [`potential_of`] and whether the potential is passed on; `memo` keeps the passed
/// potential of each bridged net looked up.
fn potential_and_passed(prj: &Project, nl: &Netlist, net: &Net, memo: &mut HashMap<usize, Option<String>>) -> (String, bool) {
    let Some(i) = net.wires.iter().find_map(|(_, id)| nl.wire_net.get(id).copied()) else { return Default::default() };
    let net = &nl.nets[i];
    if own_potential(prj, net) {
        return (net.name.clone(), false);
    }
    match memo.entry(i).or_insert_with(|| passed_potential(prj, nl, i)) {
        Some(name) => (name.clone(), true),
        None if net.named => (net.name.clone(), false),
        None => Default::default(),
    }
}

/// The name of the net is a potential: drawn at a potential symbol, else at an interruption
/// point with the name of a potential (`L1`, `+24V`). Another name of an interruption point
/// (`3L1`) only joins the wire to its other end: the potential behind it is the one passed on.
pub(crate) fn own_potential(prj: &Project, net: &Net) -> bool {
    net.named && (net.labels.iter().any(|l| l.1) || prj.potential(&net.name).is_some() || net_kind(prj, &net.name) != PotentialKind::Other)
}

/// Two potentials at one consumer that do not go together ([`PotentialDef::counters`]).
#[derive(Clone, Debug, PartialEq)]
pub struct WrongPair {
    /// The symbol of the consumer (page index, id) and its device tag.
    pub at: (usize, u64),
    pub tag: String,
    /// The potential that states its counter potentials, and the one it does not name.
    pub potential: String,
    pub other: String,
}

/// The consumers (motors, heaters, coils, valves, brakes, lamps, sockets) between two defined potentials of which one
/// states its counter potentials and neither names the other. Only the potentials that reach the consumer by name or
/// through devices that pass them on are known; behind a control contact there is none. A protective conductor goes
/// with every potential.
pub fn wrong_pairs(prj: &Project, nl: &Netlist) -> Vec<WrongPair> {
    if prj.potentials.iter().all(|d| d.counters.is_empty()) {
        return Vec::new();
    }
    let mut names: HashMap<usize, Option<String>> = HashMap::new();
    let mut out = Vec::new();
    for (pi, pg) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)) {
        for s in pg.symbols.iter().filter(|s| crate::functions::kind_of(prj, s).is_some_and(crate::functions::consumes)) {
            let nets = (0..s.pins.len()).filter_map(|i| nl.pin_net.get(&(s.id, i)).copied());
            let mut at: Vec<String> = nets.filter_map(|n| names.entry(n).or_insert_with(|| potential_at(prj, nl, n)).clone()).collect();
            at.sort_by(|a, b| natural_cmp(a, b));
            at.dedup();
            let defs: Vec<_> = at.iter().filter(|n| !is_protective(prj, n)).filter_map(|n| prj.potential(n)).collect();
            for (i, a) in defs.iter().enumerate() {
                for b in &defs[i + 1..] {
                    let names = |x: &PotentialDef, y: &PotentialDef| x.counters.contains(&y.name);
                    if names(a, b) || names(b, a) {
                        continue;
                    }
                    let (states, other) = if a.counters.is_empty() { (b, a) } else { (a, b) };
                    if !states.counters.is_empty() {
                        out.push(WrongPair { at: (pi, s.id), tag: s.tag.clone(), potential: states.name.clone(), other: other.name.clone() });
                    }
                }
            }
        }
    }
    out
}

/// The potential of net `i` of the bridged netlist: its own, else the one passed on to it
/// ([`passed_potential`]), else the name of its interruption points; none for a net with none of them.
pub fn potential_at(prj: &Project, nl: &Netlist, i: usize) -> Option<String> {
    let net = &nl.nets[i];
    let own = net.named.then(|| net.name.clone());
    if own_potential(prj, net) { own } else { passed_potential(prj, nl, i).or(own) }
}

/// The name shown for net `i` of the bridged netlist: [`potential_at`], else the generated
/// name of the net (`N14`).
pub fn name_at(prj: &Project, nl: &Netlist, i: usize) -> String {
    potential_at(prj, nl, i).unwrap_or_else(|| nl.nets[i].name.clone())
}

/// The potential net `start` of the bridged netlist takes through the poles of devices
/// that pass it on ([`potential_partner`]), when it has none of its own: the nearest one
/// across poles, through other nets without a potential; none where two different
/// potentials are equally near. Names of interruption points that are no potential
/// ([`own_potential`]) are passed over; the nearest one is taken when there is no potential
/// and the net has no name of its own. A protective conductor is never passed on: the N after
/// the pole of a residual current device fed from a PEN is no PEN.
pub fn passed_potential(prj: &Project, nl: &Netlist, start: usize) -> Option<String> {
    let partner = |p: crate::netlist::PinRef| {
        // Gone when the symbol was deleted since the netlist was built.
        let s = prj.pages.get(p.page)?.symbols.get(p.sym)?;
        Some((s.id, potential_partner(prj, s, p.pin)?))
    };
    passed_through(prj, nl, start, &|p| Ok::<_, std::convert::Infallible>(partner(p))).unwrap_or_default()
}

/// The other side of the pole of a connection point: the ID of its symbol and the connection point there
/// ([`potential_partner`]).
pub(crate) type Partner<'a, E> = &'a dyn Fn(crate::netlist::PinRef) -> Result<Option<(u64, usize)>, E>;

/// [`passed_potential`] with the poles as `partner` gives them, for a reader that looks a page up only when it comes to it.
pub(crate) fn passed_through<E>(prj: &Project, nl: &Netlist, start: usize, partner: Partner<E>) -> Result<Option<String>, E> {
    let mut seen = HashSet::from([start]);
    let mut level = vec![start];
    // The nearest name of an interruption point; `Some(None)`: several, or not asked for.
    let mut signal: Option<Option<String>> = nl.nets[start].named.then_some(None);
    while !level.is_empty() {
        let mut next = Vec::new();
        for &n in &level {
            for p in &nl.nets[n].pins {
                let Some(other) = partner(*p)? else { continue };
                if let Some(&m) = nl.pin_net.get(&other) {
                    if seen.insert(m) {
                        next.push(m);
                    }
                }
            }
        }
        let names = |own: bool| {
            let mut names: Vec<&str> = next.iter().map(|&m| &nl.nets[m]).filter(|n| n.named && own_potential(prj, n) == own && !is_protective(prj, &n.name)).map(|n| n.name.as_str()).collect();
            names.sort_unstable();
            names.dedup();
            names
        };
        if signal.is_none() {
            signal = match names(false)[..] {
                [] => None,
                [name] => Some(Some(name.to_string())),
                _ => Some(None),
            };
        }
        match names(true)[..] {
            [] => {}
            [name] => return Ok(Some(name.to_string())),
            _ => return Ok(None),
        }
        level = next;
    }
    Ok(signal.flatten())
}

/// The connection point on the other side of the pole of `pin` that the potential continues
/// through: on a device whose function definition passes it on
/// ([`crate::functions::FunctionDef::passes_potential`]), the pair the current passes through
/// of a meter or generic function and the pairs another definition declares itself
/// ([`crate::functions::pair_partner`]), else the other end of the primary of a current
/// transformer, else the pole pairs of the built-in definitions ([`crate::functions::builtin_pole`]).
pub fn potential_partner(prj: &Project, s: &SymbolInst, pin: usize) -> Option<usize> {
    let pole = crate::functions::primary_partner(prj, s, pin).or_else(|| crate::functions::builtin_pole(prj, s, pin));
    // Most connection points are no poles: the definition is looked up only for the others.
    if pole.is_none() && s.function_def.is_empty() && !s.is_placement() {
        return None;
    }
    let d = crate::functions::of_symbol(prj, s).filter(|d| d.passes_potential())?;
    if crate::functions::passes_through(d.kind) || d.through.is_some() {
        return crate::functions::pair_partner(prj, s, d, pin);
    }
    pole
}

/// How far a connection is followed over the project ([`track`]), each extent within the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extent {
    /// The wires joined with it, over interruption points, up to the connection points of
    /// devices and terminals.
    Net,
    /// On through terminals, plugs and protective devices, up to the contacts that switch it
    /// and the loads.
    Signal,
    /// On through the poles of every device that passes its potential on, switching ones too.
    Potential,
}

impl Extent {
    pub const ALL: [Extent; 3] = [Extent::Net, Extent::Signal, Extent::Potential];

    /// Code for commands (`net`, `signal`, `potential`).
    pub fn code(self) -> &'static str {
        match self {
            Extent::Net => "net",
            Extent::Signal => "signal",
            Extent::Potential => "potential",
        }
    }

    pub fn from_code(s: &str) -> Option<Extent> {
        Extent::ALL.into_iter().find(|e| e.code() == s.trim().to_ascii_lowercase())
    }
}

/// What [`track`] finds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tracked {
    /// The wires (page index, wire id), by page.
    pub wires: Vec<(usize, u64)>,
    /// The connection points reached.
    pub pins: Vec<PinRef>,
    /// The potential of the connection: its own, else the one passed on to it.
    pub potential: String,
}

/// Follows the connection of the wire `wire` as far as `extent` says. It does not run into a
/// net that names another potential: behind a breaker, `1L1` is one of its own.
pub fn track(prj: &Project, nl: &Netlist, open: &Netlist, wire: u64, extent: Extent) -> Option<Tracked> {
    let (net, &start) = (open.net_of_wire(wire)?, nl.wire_net.get(&wire)?);
    let own = |n: usize| own_potential(prj, &nl.nets[n]).then(|| nl.nets[n].name.clone());
    // The name of an interruption point passed on is no potential.
    let passed = || passed_potential(prj, nl, start).filter(|name| (0..nl.nets.len()).any(|n| own(n).as_ref() == Some(name)));
    let potential = own(start).or_else(passed);
    let mut out = Tracked { potential: potential.clone().unwrap_or_default(), ..Default::default() };
    if extent == Extent::Net {
        (out.wires, out.pins) = (net.wires.clone(), net.pins.clone());
    } else {
        let mut seen = HashSet::from([start]);
        let mut todo = vec![start];
        while let Some(n) = todo.pop() {
            out.wires.extend(&nl.nets[n].wires);
            out.pins.extend(&nl.nets[n].pins);
            for pin in &nl.nets[n].pins {
                // Gone when the symbol was deleted since the netlist was built.
                let Some(s) = prj.pages.get(pin.page).and_then(|page| page.symbols.get(pin.sym)) else { continue };
                if extent == Extent::Signal && crate::functions::of_symbol(prj, s).is_none_or(|d| crate::functions::switches(d.kind)) {
                    continue;
                }
                let Some(&m) = potential_partner(prj, s, pin.pin).and_then(|other| nl.pin_net.get(&(s.id, other))) else { continue };
                if own(m).is_none_or(|name| potential.as_ref().is_none_or(|p| *p == name)) && seen.insert(m) {
                    todo.push(m);
                }
            }
        }
    }
    out.wires.sort_unstable();
    out.wires.dedup();
    out.pins.sort_unstable_by_key(|q| (q.page, q.sym, q.pin));
    out.pins.dedup();
    Some(out)
}

/// Colour and cross-section of a whole connection (or run), for the checks and the sizing
/// that ask about the net: set on one of its wires, else from the connection class of one of
/// its wires, else from the definition of its potential, else the project default. A
/// connection with cable cores takes only what is set on its wires (the cables define the
/// rest); potentials joined in one net (`A / B`) give no values. What a wire shows: [`net_values`].
pub fn props_of(prj: &Project, nl: &Netlist, net: &Net) -> WireProps {
    props_with(prj, nl, net, &mut HashMap::new())
}

/// [`props_of`]; `passed` keeps the passed potentials looked up.
pub(crate) fn props_with(prj: &Project, nl: &Netlist, net: &Net, passed: &mut HashMap<usize, Option<String>>) -> WireProps {
    let wires = crate::wirenum::wires_of(prj, net);
    if wires.iter().any(|w| !w.cable.is_empty()) {
        let (potential, passed) = potential_and_passed(prj, nl, net, passed);
        return WireProps { passed, ..manual_props(potential, wires.iter()) };
    }
    connection_props(prj, nl, net, &wires, passed)
}

/// The values set on the first of `wires` that has one.
fn manual_props<'a>(potential: String, wires: impl Iterator<Item = &'a &'a Wire> + Clone) -> WireProps {
    let mut props = WireProps { potential, ..Default::default() };
    if let Some(w) = wires.clone().find(|w| !w.color.is_empty()) {
        props.color = w.color.clone();
        props.color_source = Source::Manual;
    }
    if let Some(w) = wires.clone().find(|w| !w.cross_section.is_empty()) {
        props.cross_section = w.cross_section.clone();
        props.cross_section_source = Source::Manual;
    }
    props
}

/// The values of the connection class of `w` where `props` has none yet.
fn class_props(prj: &Project, w: &Wire, props: &mut WireProps) {
    let Some(c) = prj.connection_class(&w.class) else { return };
    if props.color.is_empty() && !c.color.is_empty() {
        (props.color, props.color_source) = (c.color.clone(), Source::Class(c.name.clone()));
    }
    if props.cross_section.is_empty() && !c.cross_section.is_empty() {
        (props.cross_section, props.cross_section_source) = (c.cross_section.clone(), Source::Class(c.name.clone()));
    }
}

/// Where a potential is in the drawing ([`places`]).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Places {
    pub name: String,
    /// Its potential symbols and the interruption points of its name, by page and place on it; a
    /// symbol of several connection points once.
    pub symbols: Vec<PinRef>,
    /// The wires of its nets (page index, wire id), by page.
    pub wires: Vec<(usize, u64)>,
}

impl Places {
    /// The pages (index) with one of its symbols or wires, in their order.
    pub fn pages(&self) -> Vec<usize> {
        let all: std::collections::BTreeSet<usize> = self.symbols.iter().map(|q| q.page).chain(self.wires.iter().map(|w| w.0)).collect();
        all.into_iter().collect()
    }
}

/// The places of every potential of the project in natural order of the names: those with a potential
/// symbol, also without a definition, and the defined ones, also without a place. An interruption
/// point counts where its name is that of a potential.
pub fn places(prj: &Project, nl: &Netlist) -> Vec<Places> {
    let symbols = prj.symbol_table();
    let label = |q: &PinRef| crate::netlist::name_given(prj, &symbols, *q);
    let mut found: std::collections::BTreeMap<&str, Places> = prj.potentials.iter().map(|d| (d.name.as_str(), Places::default())).collect();
    let nets = || nl.nets.iter().filter(|n| n.named);
    for (name, _) in nets().flat_map(|n| &n.pins).filter_map(label).filter(|l| l.1) {
        found.entry(name).or_default();
    }
    for net in nets() {
        let mut names: Vec<&str> = Vec::new();
        for q in &net.pins {
            let Some((name, _)) = label(q) else { continue };
            let Some(at) = found.get_mut(name) else { continue };
            at.symbols.push(PinRef { pin: 0, ..*q });
            if !names.contains(&name) {
                at.wires.extend(&net.wires);
                names.push(name);
            }
        }
    }
    let mut out: Vec<Places> = found.into_iter().map(|(name, at)| Places { name: name.to_string(), ..at }).collect();
    for at in &mut out {
        let pos = |q: &PinRef| prj.pages[q.page].symbols[q.sym].pos;
        at.symbols.sort_by(|a, b| a.page.cmp(&b.page).then(pos(a).x.total_cmp(&pos(b).x)).then(pos(a).y.total_cmp(&pos(b).y)).then(a.sym.cmp(&b.sym)));
        at.symbols.dedup();
        at.wires.sort_unstable();
        at.wires.dedup();
    }
    out.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    out
}

/// The wire type and the part of a connection with the place each comes from.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct WireData {
    pub wire_type: String,
    pub wire_type_source: Source,
    pub part: String,
    pub part_source: Source,
}

impl WireData {
    /// What is set for a connection (run) of `wires` with the definition points `points`: the wire type on one
    /// of its wires and the part on one of its points, else those of the connection class of the first wire
    /// whose class has one.
    pub fn of(prj: &Project, wires: &[&Wire], points: &[&ConnDef]) -> WireData {
        let class = |f: fn(&ConnectionClass) -> &String| wires.iter().filter_map(|w| prj.connection_class(&w.class)).find(|c| !f(c).is_empty()).map(|c| (f(c).clone(), Source::Class(c.name.clone())));
        let own_type = wires.iter().find(|w| !w.wire_type.is_empty()).map(|w| (w.wire_type.clone(), Source::Manual));
        let own_part = points.iter().find(|c| !c.part.is_empty()).map(|c| (c.part.clone(), Source::Manual));
        let (wire_type, wire_type_source) = own_type.or_else(|| class(|c| &c.wire_type)).unwrap_or_default();
        let (part, part_source) = own_part.or_else(|| class(|c| &c.part)).unwrap_or_default();
        WireData { wire_type, wire_type_source, part, part_source }
    }

    /// The values not set yet from the definition of the potential `potential`, else the project default
    /// where it reaches the connection, as colour and cross-section in [`connection_props`].
    pub fn or_defaults(mut self, prj: &Project, potential: &str) -> WireData {
        let def = prj.potential(potential);
        let default = |of: fn(&PotentialDef) -> &String, project: &String| match def {
            Some(d) if !of(d).is_empty() => (of(d).clone(), Source::Potential(d.name.clone())),
            _ if !project.is_empty() && default_reaches(prj, def) => (project.clone(), Source::Default),
            _ => Default::default(),
        };
        if self.wire_type.is_empty() {
            (self.wire_type, self.wire_type_source) = default(|d| &d.wire_type, &prj.wire_defaults.wire_type);
        }
        if self.part.is_empty() {
            (self.part, self.part_source) = default(|d| &d.part, &prj.wire_defaults.part);
        }
        self
    }
}

/// The wire type and the part of the wire `wire` (by id), as its connection has them; a cable core takes no
/// default, the cable is its material.
pub fn data_of_wire(prj: &Project, nl: &Netlist, open: &Netlist, wire: u64) -> WireData {
    let Some(net) = open.net_of_wire(wire) else { return WireData::default() };
    let wires = crate::wirenum::wires_of(prj, net);
    let index = crate::model::connection::Index::new(prj, net.wires.iter().map(|w| w.0));
    let data = WireData::of(prj, &wires, &crate::wirenum::points_in(prj, &index, net));
    if wires.iter().any(|w| w.id == wire && !w.cable.is_empty()) {
        return data;
    }
    data.or_defaults(prj, &potential_and_passed(prj, nl, net, &mut HashMap::new()).0)
}

/// Whether the project default counts for a connection whose potential has the definition `def`: without one,
/// and with one where the project passes its defaults on ([`WireDefaults::through_potentials`]).
fn default_reaches(prj: &Project, def: Option<&PotentialDef>) -> bool {
    def.is_none() || prj.wire_defaults.through_potentials
}

/// How many connections would have another colour, cross-section, wire type or part with
/// [`WireDefaults::through_potentials`] switched to `on`.
pub fn changed_by_defaults(prj: &Project, on: bool) -> usize {
    if prj.wire_defaults.through_potentials == on {
        return 0;
    }
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let values = |prj: &Project| -> Vec<[String; 4]> {
        let drawn = crate::netlist::connections(prj, &nl, &open);
        let supply = crate::netlist::supply_connections(prj, &nl, &open, &drawn);
        drawn.into_iter().chain(supply).map(|c| [c.color, c.cross_section, c.wire_type, c.part]).collect()
    };
    let mut switched = prj.clone();
    switched.wire_defaults.through_potentials = on;
    values(prj).iter().zip(&values(&switched)).filter(|(a, b)| a != b).count()
}

/// The values of a connection without its cable cores: those set on a wire that is
/// no core, else from the connection class of the first such wire that has one, else
/// from the potential, else the project default.
fn connection_props(prj: &Project, nl: &Netlist, net: &Net, wires: &[&Wire], passed: &mut HashMap<usize, Option<String>>) -> WireProps {
    let (potential, passed) = potential_and_passed(prj, nl, net, passed);
    let mut props = WireProps { passed, ..manual_props(potential.clone(), wires.iter().filter(|w| w.cable.is_empty())) };
    if let Some(w) = wires.iter().find(|w| w.cable.is_empty() && prj.connection_class(&w.class).is_some()) {
        class_props(prj, w, &mut props);
    }
    let def = prj.potential(&potential);
    if props.color.is_empty() {
        if let Some(d) = def.filter(|d| !d.color.is_empty()) {
            props.color = d.color.clone();
            props.color_source = Source::Potential(d.name.clone());
        } else if default_reaches(prj, def) && !prj.wire_defaults.color.is_empty() && !is_protective(prj, &potential) {
            props.color = prj.wire_defaults.color.clone();
            props.color_source = Source::Default;
        }
    }
    if props.cross_section.is_empty() {
        if let Some(d) = def.filter(|d| !d.cross_section.is_empty()) {
            props.cross_section = d.cross_section.clone();
            props.cross_section_source = Source::Potential(d.name.clone());
        } else if default_reaches(prj, def) && !prj.wire_defaults.cross_section.is_empty() {
            props.cross_section = prj.wire_defaults.cross_section.clone();
            props.cross_section_source = Source::Default;
        }
    }
    props
}

/// The values of wire `w` of a connection (run) with the values `props`. A cable core takes
/// what is set on it, else the colour its core designation names (`BN`, `GNYE`, a colour
/// code of the project) and the cross-section of its cable, else those of the connection.
/// Another wire takes what is set on it, else what is set on a wire of the run, else those
/// of its own connection class, else those of the connection. A value set on the run comes
/// before any class, as in [`connection_props`], so that the wire and its connection show
/// the same. With [`CoreColors::Potential`] a core keeps the colour of the connection.
fn own_props(prj: &Project, w: &Wire, core: &str, mut props: WireProps, cores: CoreColors) -> WireProps {
    if !w.cable.is_empty() {
        let (color, color_source) = (props.color.clone(), props.color_source.clone());
        props = core_props(prj, &w.cable, core, Some(w), props);
        if cores == CoreColors::Potential {
            (props.color, props.color_source) = (color, color_source);
        }
    } else {
        let mut class = WireProps::default();
        class_props(prj, w, &mut class);
        if !class.color.is_empty() && props.color_source != Source::Manual {
            (props.color, props.color_source) = (class.color, class.color_source);
        }
        if !class.cross_section.is_empty() && props.cross_section_source != Source::Manual {
            (props.cross_section, props.cross_section_source) = (class.cross_section, class.cross_section_source);
        }
    }
    if !w.color.is_empty() {
        (props.color, props.color_source) = (w.color.clone(), Source::Manual);
    }
    if !w.cross_section.is_empty() {
        (props.cross_section, props.cross_section_source) = (w.cross_section.clone(), Source::Manual);
    }
    props
}

/// What core `core` of cable `cable` gives a wire `w` of it (or a connection the core row of it
/// carries, plan 2.29 PR 3b-2: read through the rows, `w` the wire its values come from): the
/// colour of its core row, else the one its designation names (`BN`, `GNYE`, a colour code of
/// the project), and the cross-section of its core row, else the cable's, where `w` sets none.
pub fn core_props(prj: &Project, cable: &str, core: &str, w: Option<&Wire>, mut props: WireProps) -> WireProps {
    let Some(c) = prj.cable(cable) else { return props };
    let row = c.core_row(core);
    let color = row.map(|r| r.color.as_str()).filter(|v| !v.is_empty()).or_else(|| Palette::of(prj).knows(core).then_some(core));
    if let Some(color) = color.filter(|_| w.is_none_or(|w| w.color.is_empty())) {
        (props.color, props.color_source) = (normalize_color(color), Source::Cable(c.tag.clone()));
    }
    let cross_section = row.map(|r| r.cross_section.as_str()).filter(|v| !v.is_empty()).unwrap_or(&c.cross_section);
    if w.is_none_or(|w| w.cross_section.is_empty()) && !cross_section.is_empty() {
        (props.cross_section, props.cross_section_source) = (cross_section.to_string(), Source::Cable(c.tag.clone()));
    }
    props
}

/// Wire properties of a single wire (by id), as [`net_values`] gives them.
pub fn props_of_wire(prj: &Project, nl: &Netlist, open: &Netlist, wire: u64) -> WireProps {
    let Some(net) = open.net_of_wire(wire) else { return WireProps::default() };
    net_values(prj, nl, net, &mut HashMap::new()).into_iter().find(|(id, _)| *id == wire).map(|(_, p)| p).unwrap_or_default()
}

/// The wire gives its run values: a colour, a cross-section or a connection class. A
/// connection with such a wire is split into its runs ([`runs`]).
pub fn sets_values(w: &Wire) -> bool {
    w.sets_values()
}

/// The wires of a connection (`open` net) split into runs, the wires a colour or a
/// cross-section set on one of them applies to: wires on one page that meet at an end,
/// at an end on another wire or at a crossing or bridge, and wires continued through
/// interruption points. Potentials of the same name elsewhere (another branch, another
/// page) join the net but not the runs.
pub fn runs(prj: &Project, net: &Net) -> Vec<Net> {
    let wires: Vec<(usize, &Wire)> =
        net.wires.iter().filter_map(|&(pi, id)| prj.pages[pi].wires.iter().find(|w| w.id == id).map(|w| (pi, w))).collect();
    let mut parent: Vec<usize> = (0..wires.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let join = |parent: &mut Vec<usize>, of: &[usize]| {
        for w in of.windows(2) {
            let (a, b) = (root(parent, w[0]), root(parent, w[1]));
            parent[a] = b;
        }
    };
    let touches = |w: &Wire, q| w.a.same(q) || w.b.same(q) || w.contact_inside(q);
    let mut points: Vec<(usize, _)> = wires.iter().flat_map(|(pi, w)| [(*pi, w.a), (*pi, w.b)]).collect();
    for pi in wires.iter().map(|w| w.0).collect::<HashSet<_>>() {
        points.extend(prj.pages[pi].junctions.iter().filter(|j| j.connects()).map(|j| (pi, j.pos)));
    }
    let mut seen = HashSet::new();
    for (pi, q) in points {
        if seen.insert((pi, q.key())) {
            let at: Vec<usize> = (0..wires.len()).filter(|&i| wires[i].0 == pi && touches(wires[i].1, q)).collect();
            join(&mut parent, &at);
        }
    }
    let interruptions: Vec<(usize, _)> = net
        .pins
        .iter()
        .filter_map(|p| {
            let s = prj.pages.get(p.page)?.symbols.get(p.sym)?;
            prj.symbol(&s.sym).filter(|d| s.func(d).is_interruption())?;
            Some((p.page, p.world(prj)?))
        })
        .collect();
    let continued: Vec<usize> = (0..wires.len()).filter(|&i| interruptions.iter().any(|&(pi, q)| pi == wires[i].0 && touches(wires[i].1, q))).collect();
    join(&mut parent, &continued);
    let mut groups: Vec<(usize, Net)> = Vec::new();
    for (i, &(pi, w)) in wires.iter().enumerate() {
        let r = root(&mut parent, i);
        let g = match groups.iter().position(|g| g.0 == r) {
            Some(g) => g,
            None => {
                groups.push((r, Net { name: net.name.clone(), named: net.named, fluid: net.fluid, mixed: net.mixed, ..Default::default() }));
                groups.len() - 1
            }
        };
        groups[g].1.wires.push((pi, w.id));
    }
    if groups.is_empty() {
        return vec![net.clone()];
    }
    groups.into_iter().map(|g| g.1).collect()
}

fn is_pe_name(name: &str) -> bool {
    matches!(name, "PE" | "PEN")
}

/// Kind of the potential of a net: as defined, otherwise from its name (L1, N, PE …).
pub fn net_kind(prj: &Project, name: &str) -> PotentialKind {
    if let Some(d) = prj.potential(name) {
        return d.kind;
    }
    match name {
        "L" | "L1" | "L2" | "L3" | "L1'" | "L2'" | "L3'" => PotentialKind::L,
        "N" | "N'" => PotentialKind::N,
        "PE" | "PEN" => PotentialKind::Pe,
        _ => PotentialKind::Other,
    }
}

/// The potential is a protective conductor: defined as PE, or named PE / PEN.
pub fn is_protective(prj: &Project, name: &str) -> bool {
    match prj.potential(name) {
        Some(d) => d.kind == PotentialKind::Pe,
        None => is_pe_name(name),
    }
}

/// Two given direct voltages that differ by less are the same potential, V.
const SAME: f32 = 1.0;

/// What a potential is at against earth, as its definition tells it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Level {
    /// PE, N and the minus of a direct voltage: a common net of them is no short circuit.
    Zero,
    /// A direct voltage called or given as minus some volts: `-15V` is a supply beside its 0V,
    /// `-24V` may be the 0V of `+24V`.
    Minus,
    /// The plus of a direct voltage, V when given.
    Dc(Option<f32>),
    /// A phase: which one when its name tells it (`L1`, `2L1`, `L1.1`), V when given.
    Phase(Option<char>, Option<f32>),
}

/// The level of the potential `name`; none for a signal and a name without a definition or a
/// kind of its own.
pub(crate) fn level(prj: &Project, name: &str) -> Option<Level> {
    let voltage = prj.potential(name).map_or("", |d| d.voltage.as_str());
    let volts = parse_voltage(voltage);
    let kind = net_kind(prj, name);
    let direct = matches!(kind, PotentialKind::DcPlus | PotentialKind::DcMinus) || (kind == PotentialKind::L && voltage.contains("DC"));
    let below = |t: &str| t.trim_start().strip_prefix(['-', '\u{2212}']).is_some_and(|t| t.trim_start().starts_with(|c: char| c.is_ascii_digit()));
    match kind {
        _ if direct && (below(name) || below(voltage) || volts.is_some_and(|u| u < 0.0)) => Some(Level::Minus),
        PotentialKind::Pe | PotentialKind::N | PotentialKind::DcMinus => Some(Level::Zero),
        _ if direct => Some(Level::Dc(volts)),
        PotentialKind::L => Some(Level::Phase(phase_of(name), volts.map(f32::abs))),
        _ => None,
    }
}

/// The phase a name tells: `1` for `L1`, `2L1` and `L1.2`, none for `L` and `L12`.
fn phase_of(name: &str) -> Option<char> {
    name.split('L').skip(1).find_map(|rest| {
        let mut chars = rest.chars();
        let phase = chars.next().filter(|c| ('1'..='3').contains(c))?;
        (!chars.next().is_some_and(|c| c.is_ascii_digit())).then_some(phase)
    })
}

/// Joining the two levels is a short circuit; none where what is not given could tell.
fn levels_differ(a: Level, b: Level) -> Option<bool> {
    match (a, b) {
        (Level::Zero, Level::Zero) => Some(false),
        (Level::Minus, Level::Minus | Level::Zero) | (Level::Zero, Level::Minus) => None,
        (Level::Dc(a), Level::Dc(b)) => a.zip(b).map(|(a, b)| (a - b).abs() > SAME),
        (Level::Phase(p, a), Level::Phase(q, b)) => {
            let phase = p.zip(q).map(|(p, q)| p != q);
            let volts = a.zip(b).map(|(a, b)| !same_phase_voltage(a, b));
            if phase == Some(true) || volts == Some(true) { Some(true) } else { phase.and(volts) }
        }
        _ => Some(true),
    }
}

/// The two voltages of a phase are the same within a tenth (380 V, 400 V), also where one is given
/// between two phases and the other to earth (400 V, 230 V; not 690 V, 400 V).
fn same_phase_voltage(a: f32, b: f32) -> bool {
    let (low, high) = (a.min(b), a.max(b));
    let near = |u: f32| (high - u).abs() <= 0.1 * u;
    near(low) || (low <= 300.0 && near(low * 3f32.sqrt()))
}

/// The pairs of names of the net (indices into [`Net::labels`]) that are a short circuit: their
/// definitions put them at different levels, or both are potential symbols and the definitions do
/// not tell. Names of interruption points alone may be those of one signal.
fn conflicts(prj: &Project, net: &Net) -> Vec<(usize, usize)> {
    if net.labels.len() < 2 {
        return Vec::new();
    }
    let labels: Vec<(Option<Level>, bool)> = net.labels.iter().map(|(name, symbol)| (level(prj, name), *symbol)).collect();
    let short = |a: (Option<Level>, bool), b: (Option<Level>, bool)| a.0.zip(b.0).and_then(|(a, b)| levels_differ(a, b)).unwrap_or(a.1 && b.1);
    (0..labels.len()).flat_map(|i| (i + 1..labels.len()).map(move |j| (i, j))).filter(|&(i, j)| short(labels[i], labels[j])).collect()
}

/// Two potentials of different voltage that the wires of the net join: a short circuit.
pub fn short_between<'a>(prj: &Project, net: &'a Net) -> Option<(&'a str, &'a str)> {
    conflicts(prj, net).first().map(|&(a, b)| (net.labels[a].0.as_str(), net.labels[b].0.as_str()))
}

/// The potentials a net with a short circuit joins, `+24V / 0V`: its potential symbols and the
/// interruption points at another voltage. None without a short circuit.
pub fn short_name(prj: &Project, net: &Net) -> Option<String> {
    let names = short_names(prj, net);
    (!names.is_empty()).then(|| names.join(" / "))
}

/// The names of [`short_name`] one by one; empty without a short circuit.
pub fn short_names<'a>(prj: &Project, net: &'a Net) -> Vec<&'a str> {
    let pairs = conflicts(prj, net);
    if pairs.is_empty() {
        return Vec::new();
    }
    net.labels.iter().enumerate().filter(|(i, l)| l.1 || pairs.iter().any(|(a, b)| a == i || b == i)).map(|(_, l)| l.0.as_str()).collect()
}

/// Two potential symbols on a common net without a short circuit that are often joined by mistake: N with PE or with the
/// minus of a direct voltage, two neutral conductors, two direct voltage supplies. A PEN conductor on the net joins N and
/// PE on purpose, PE the minus of several supplies.
pub fn doubtful_between<'a>(prj: &Project, net: &'a Net) -> Option<(&'a str, &'a str)> {
    let symbols: Vec<&str> = net.labels.iter().filter(|l| l.1).map(|l| l.0.as_str()).collect();
    if symbols.len() < 2 || short_between(prj, net).is_some() {
        return None;
    }
    let pe = net.labels.iter().any(|l| is_protective(prj, &l.0));
    let pen = net.labels.iter().any(|l| l.0.contains("PEN") && is_protective(prj, &l.0));
    let plus = |name: &str| matches!(level(prj, name), Some(Level::Dc(_)));
    let doubtful = |a: &str, b: &str| {
        use PotentialKind::{DcMinus, Pe, N};
        match (net_kind(prj, a), net_kind(prj, b)) {
            (N, N | Pe | DcMinus) | (Pe | DcMinus, N) => !pen,
            (DcMinus, DcMinus) => !pe,
            _ => plus(a) && plus(b),
        }
    };
    symbols.iter().enumerate().find_map(|(i, a)| symbols[i + 1..].iter().find(|b| doubtful(a, b)).map(|b| (*a, *b)))
}

/// The minus of a direct voltage and the protective conductor a net joins by their potential symbols: its supply is
/// grounded, which is usual, and a mistake where it is meant not to be.
pub fn grounded_minus<'a>(prj: &Project, net: &'a Net) -> Option<(&'a str, &'a str)> {
    let symbols = || net.labels.iter().filter(|l| l.1).map(|l| l.0.as_str());
    let minus = symbols().find(|n| net_kind(prj, n) == PotentialKind::DcMinus)?;
    let pe = symbols().find(|n| is_protective(prj, n))?;
    short_between(prj, net).is_none().then_some((minus, pe))
}

/// The net of several potential symbols whose joined name is `potential` (`0V / PE`), a common
/// net or a short circuit ([`short_between`]).
pub fn joined_net<'a>(nl: &'a Netlist, potential: &str) -> Option<&'a Net> {
    if !potential.contains(" / ") {
        return None;
    }
    nl.nets.iter().find(|n| n.labels.len() > 1 && n.name == potential)
}

/// The name that stands for a common net of several potential symbols (`0V / PE`), whose joined
/// name has no definition: a protective conductor first. None for a net with one name or with a
/// short circuit.
pub fn common_name<'a>(prj: &Project, net: &'a Net) -> Option<&'a str> {
    if net.labels.iter().filter(|l| l.1).count() < 2 || short_between(prj, net).is_some() {
        return None;
    }
    let symbols = || net.labels.iter().filter(|l| l.1).map(|l| l.0.as_str());
    symbols().find(|n| is_protective(prj, n)).or_else(|| symbols().next())
}

#[cfg(test)]
mod tests;
