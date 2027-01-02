//! Automatic selection of cable parts (roadmap F09.9): the first part of the preselection list
//! ([`CableSelection`]) with enough cores for the connections of a cable and its spares.

use crate::cablegen::{core_kind, kind_of, protective, Kind};
use crate::model::cable_selection::{CableChoice, CableSelection};
use crate::model::connection::ConnectionKey;
use crate::model::*;
use crate::netlist::Connection;
use crate::parts::Part;
use crate::production::cross_section_mm2;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// What a cable needs of its part.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Need {
    /// Cores for the connections that are no protective conductors.
    pub cores: usize,
    /// Protective conductors.
    pub protective: usize,
    /// Shields: on the shield cores of the part, as far as it has some.
    pub shields: usize,
    /// Cores to leave free.
    pub spares: usize,
    pub cross_section: Option<f32>,
    /// The highest voltage of its potentials, in volts, whatever their polarity.
    pub voltage: Option<f32>,
    /// Some of its potentials have no voltage defined: `voltage` may be too low.
    pub voltage_open: bool,
}

impl Need {
    /// Cores in use.
    pub fn used(&self) -> usize {
        self.cores + self.protective + self.shields
    }
}

/// What could not be compared because the data is missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Open {
    CrossSection,
    Voltage,
}

/// The part found for a cable.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub part: Part,
    pub need: Need,
    pub open: BTreeSet<Open>,
}

/// A candidate: the part and the highest voltage it is taken for (0: not limited or not known).
struct Candidate<'a> {
    part: Cow<'a, Part>,
    voltage: f32,
    cores: Cores,
    section: Option<f32>,
}

impl<'a> Candidate<'a> {
    fn of(part: Cow<'a, Part>, max_voltage: f32) -> Self {
        let voltage = if max_voltage > 0.0 { max_voltage } else { crate::units::cable_rating(&part.voltage).unwrap_or(0.0) };
        Candidate { voltage, cores: cores(&part), section: section(&part), part }
    }

    fn has_cores(&self, need: &Need) -> bool {
        // A shield without a core of its own takes a conductor.
        let conductors = need.cores + need.shields.saturating_sub(self.cores.shields);
        // A protective or a shield core never carries another conductor.
        self.cores.conductors >= conductors && self.cores.protective >= need.protective
            && self.cores.conductors + self.cores.protective >= (conductors + need.protective + need.spares).max(1)
    }

    /// Never a thinner cable than the one planned.
    fn is_thick_enough(&self, need: &Need) -> bool {
        need.cross_section.zip(self.section).is_none_or(|(planned, own)| own >= planned)
    }

    /// Never one for a lower voltage.
    fn is_for_voltage(&self, need: &Need) -> bool {
        self.voltage <= 0.0 || need.voltage.is_none_or(|u| self.voltage >= u)
    }
}

/// What no part has for a cable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lack {
    Cores,
    /// Some have the cores, but are thinner than the cable or do not state their cross-section.
    CrossSection,
    /// Some have the cores and the cross-section, but are for a lower voltage.
    Voltage,
}

/// The cores of a part by what they may carry.
struct Cores {
    conductors: usize,
    protective: usize,
    shields: usize,
}

impl Cores {
    fn all(&self) -> usize {
        self.conductors + self.protective + self.shields
    }
}

fn cores(p: &Part) -> Cores {
    let kinds: Vec<Kind> = p.tech_value("Cores").unwrap_or_default().split_whitespace().map(core_kind).collect();
    let of = |kind: Kind| kinds.iter().filter(|k| **k == kind).count();
    Cores { conductors: of(Kind::Conductor), protective: of(Kind::Protective), shields: of(Kind::Shield) }
}

fn section(p: &Part) -> Option<f32> {
    p.tech_value("Cross-section").and_then(cross_section_mm2)
}

/// The wires of the cable `tag` (page index, wire id) that name their core by themselves.
fn named<'a>(prj: &'a Project, tag: &'a str) -> impl Iterator<Item = PlacedWire<'a>> {
    prj.pages.iter().enumerate().flat_map(|(i, pg)| pg.wires.iter().map(move |w| ((i, w.id), w))).filter(move |(_, w)| w.cable == tag && !w.core.is_empty())
}

/// A wire with its place: page index, wire id.
type PlacedWire<'a> = ((usize, u64), &'a Wire);

/// What the cables of a project carry, read once for all of them.
pub struct Carried<'a> {
    /// The connections of each cable.
    conns: HashMap<&'a str, Vec<&'a Connection>>,
    /// Its wires that name their core by themselves.
    wires: HashMap<&'a str, Vec<PlacedWire<'a>>>,
}

impl<'a> Carried<'a> {
    /// `conns`: the connections of the project.
    pub fn of(prj: &'a Project, conns: &'a [Connection]) -> Self {
        let mut out = Carried { conns: HashMap::new(), wires: HashMap::new() };
        for c in conns.iter().filter(|c| !c.cable.is_empty() && c.joint.is_empty()) {
            out.conns.entry(&c.cable).or_default().push(c);
        }
        for (i, pg) in prj.pages.iter().enumerate() {
            for w in pg.wires.iter().filter(|w| !w.cable.is_empty() && !w.core.is_empty()) {
                out.wires.entry(&w.cable).or_default().push(((i, w.id), w));
            }
        }
        out
    }
}

/// The needs of the cable `c`.
pub fn need(prj: &Project, carried: &Carried, c: &Cable, spares: u32, spares_from: u32) -> Need {
    let on = carried.conns.get(c.tag.as_str()).map_or(&[][..], Vec::as_slice);
    // A core on two connections and a connection drawn twice count once.
    let mut used: BTreeMap<(String, Option<ConnectionKey>), Kind> = BTreeMap::new();
    for k in on {
        used.insert((k.core.clone(), k.core.is_empty().then_some(k.key)), kind_of(prj, k));
    }
    // A row whose connection is not drawn now keeps its core.
    for r in c.core_rows.iter().filter(|r| r.connection.is_some()) {
        used.entry((r.name.clone(), None)).or_insert_with(|| core_kind(&r.name));
    }
    // So does a wire that names one no connection shows, e.g. one that leads nowhere.
    for (at, w) in carried.wires.get(c.tag.as_str()).into_iter().flatten() {
        let of = |k: &&&Connection| k.wires.contains(at);
        used.entry((w.core.clone(), None)).or_insert_with(|| on.iter().find(of).map_or_else(|| core_kind(&w.core), |k| kind_of(prj, k)));
    }
    let of = |kind: Kind| used.values().filter(|k| **k == kind).count();
    let mut need = Need { cores: of(Kind::Conductor), protective: of(Kind::Protective), shields: of(Kind::Shield), cross_section: cross_section_mm2(&c.cross_section), ..Default::default() };
    need.spares = if need.used() >= spares_from as usize { spares as usize } else { 0 };
    for k in on.iter().filter(|k| !protective(prj, k)) {
        let given = [&k.potential, &k.net].into_iter().find_map(|n| prj.potential(n)).and_then(|p| crate::units::voltage_size(&p.voltage));
        match given {
            Some(v) => need.voltage = Some(need.voltage.map_or(v, |u: f32| u.max(v))),
            None => need.voltage_open = true,
        }
    }
    need
}

/// The parts a run chooses from, read once for all its cables.
pub struct Choices<'a> {
    all: Vec<Candidate<'a>>,
    /// They come from a list, whose order counts.
    listed: bool,
    /// An entry of the list has a highest voltage.
    limited: bool,
}

impl<'a> Choices<'a> {
    /// The parts of `list` in their order; without a list the cable parts of the project and the catalog.
    pub fn of(prj: &'a Project, list: &[CableChoice]) -> Self {
        let mut all: Vec<Candidate> = if list.is_empty() {
            crate::parts::group_choices(&prj.parts, None, "Cables").into_iter().map(|p| Candidate::of(Cow::Borrowed(p), 0.0)).collect()
        } else {
            list.iter().filter_map(|c| Some(Candidate::of(crate::parts::find_part(prj, None, &c.part).filter(|p| p.group == "Cables")?, c.max_voltage))).collect()
        };
        if list.is_empty() {
            all.sort_by_key(|c| c.cores.all());
        }
        Choices { all, listed: !list.is_empty(), limited: list.iter().any(|c| c.max_voltage > 0.0) }
    }

    /// The part for `need`; without a list the nearest cross-section and then the fewest cores first.
    pub fn find(&self, need: &Need) -> Option<Found> {
        let mut all: Vec<&Candidate> = self.all.iter().filter(|c| c.has_cores(need) && self.has_section(c, need) && c.is_for_voltage(need)).collect();
        if !self.listed && need.cross_section.is_some() {
            all.sort_by(|p, q| p.section.unwrap_or_default().total_cmp(&q.section.unwrap_or_default()));
        }
        // Without a protective conductor a cable without one first.
        if need.protective == 0 && all.iter().any(|c| c.cores.protective == 0) {
            all.retain(|c| c.cores.protective == 0);
        }
        // Of the voltages that suffice the lowest; one without a limit comes last.
        if need.voltage.is_some() && self.limited {
            let rank = |c: &Candidate| if c.voltage > 0.0 { c.voltage } else { f32::MAX };
            all.sort_by(|a, b| rank(a).total_cmp(&rank(b)));
        }
        let c = all.first()?;
        let mut open = BTreeSet::new();
        if need.cross_section.is_none() || c.section.is_none() {
            open.insert(Open::CrossSection);
        }
        if need.voltage.is_none() || need.voltage_open || c.voltage <= 0.0 {
            open.insert(Open::Voltage);
        }
        Some(Found { part: c.part.clone().into_owned(), need: need.clone(), open })
    }

    /// Thick enough; without a list a part has to state its cross-section for a cable that does.
    fn has_section(&self, c: &Candidate, need: &Need) -> bool {
        c.is_thick_enough(need) && (self.listed || need.cross_section.is_none() || c.section.is_some())
    }

    /// Why [`Self::find`] gives no part for `need`: the first thing none has, of cores, cross-section and voltage.
    pub fn lack(&self, need: &Need) -> Lack {
        let mut with_cores = self.all.iter().filter(|c| c.has_cores(need)).peekable();
        if with_cores.peek().is_none() {
            Lack::Cores
        } else if with_cores.any(|c| self.has_section(c, need)) {
            Lack::Voltage
        } else {
            Lack::CrossSection
        }
    }
}

/// Gives the cable the part; its connections keep their cores where the part has them, a
/// protective conductor goes on a protective core, a shield on a shield and no other connection on one.
pub fn apply(prj: &mut Project, conns: &[Connection], tag: &str, part: &Part) {
    let Some(index) = prj.cables.iter().position(|c| c.tag == tag) else { return };
    if !prj.parts.iter().any(|p| p.number == part.number) {
        crate::parts::add_part(prj, part.clone());
    }
    // A connection that is not drawn, e.g. between terminals placed later, is what its core says.
    let mut kinds: HashMap<ConnectionKey, Kind> = prj.cables[index].core_rows.iter().filter_map(|r| Some((r.connection?, core_kind(&r.name)))).collect();
    let mut wires: HashMap<(usize, u64), Kind> = HashMap::new();
    for k in conns.iter().filter(|k| k.cable == tag) {
        let kind = kind_of(prj, k);
        kinds.insert(k.key, kind);
        for w in k.wires.iter() {
            both(wires.entry(*w).or_insert(kind), kind);
        }
    }
    crate::ops::apply_project_cable_part(prj, index, part);
    prj.cables[index].fit_core_rows();
    sort_by_kind(prj, index, &kinds, &wires);
}

/// Two uses of one core: a protective conductor among them makes it one.
fn both(a: &mut Kind, b: Kind) {
    if *a != Kind::Protective && b != Kind::Conductor {
        *a = b;
    }
}

/// Exchanges the cores in use, those of core rows and those wires name by themselves, so that each is of the kind of
/// what it carries, as far as the cable has cores for it.
fn sort_by_kind(prj: &mut Project, index: usize, kinds: &HashMap<ConnectionKey, Kind>, wires: &HashMap<(usize, u64), Kind>) {
    let (tag, names) = (prj.cables[index].tag.clone(), prj.cables[index].core_list());
    // Each core in use: the core it was before and what it carries.
    let mut now: BTreeMap<String, (String, Kind)> = BTreeMap::new();
    let mut carry = |core: &str, kind: Kind| both(&mut now.entry(core.to_string()).or_insert_with(|| (core.to_string(), kind)).1, kind);
    for (name, key) in prj.cables[index].core_rows.iter().filter_map(|r| Some((&r.name, r.connection?))) {
        carry(name, kinds.get(&key).copied().unwrap_or(Kind::Conductor));
    }
    for (at, w) in named(prj, &tag) {
        carry(&w.core, wires.get(&at).copied().unwrap_or_else(|| core_kind(&w.core)));
    }
    let has = |name: &str| names.iter().any(|n| n == name);
    let fits = |name: &str, kind: Kind| has(name) && core_kind(name) == kind;
    // Each step puts one more on a core of its kind.
    let step = |now: &BTreeMap<String, (String, Kind)>| {
        now.iter().filter(|(n, c)| !fits(n, c.1)).find_map(|(name, c)| {
            let side = |n: &&String| fits(n, c.1);
            // A free core of the kind, else one whose use is wrong there as well.
            let swap = || names.iter().filter(side).find(|n| has(name) && now.get(*n).is_some_and(|o| !fits(n, o.1)));
            let to = names.iter().filter(side).find(|n| !now.contains_key(*n)).or_else(swap)?;
            Some((name.clone(), to.clone()))
        })
    };
    while let Some((name, to)) = step(&now) {
        let Some(own) = now.remove(&name) else { break };
        if let Some(other) = now.insert(to, own) {
            now.insert(name, other);
        }
    }
    let moved: HashMap<String, String> = now.into_iter().filter(|(to, c)| *to != c.0).map(|(to, c)| (c.0, to)).collect();
    if moved.is_empty() {
        return;
    }
    let rows = &mut prj.cables[index].core_rows;
    let taken: Vec<(String, ConnectionKey)> = rows.iter_mut().filter_map(|r| Some((moved.get(&r.name)?.clone(), r.connection.take()?))).collect();
    for (name, key) in taken {
        let id = if prj.cables[index].core_row(&name).is_some() { 0 } else { prj.new_id() };
        if let Some(r) = prj.cables[index].core_row_mut(&name, || id) {
            r.connection = Some(key);
        }
    }
    crate::ops::rename_wire_cores(prj, &tag, &moved);
}

/// The cables a run of the project looks at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Range {
    /// Only these; empty: all.
    pub only: BTreeSet<String>,
    /// Those made by hand too, not only the generated ones.
    pub manual: bool,
}

/// What a run does with a cable.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub tag: String,
    pub need: Need,
    /// `None`: no part fits.
    pub found: Option<Found>,
}

/// The cables of `range` whose part is not chosen by hand only ([`Cable::manual_part`]).
fn in_range<'a>(prj: &'a Project, range: &'a Range) -> impl Iterator<Item = &'a Cable> {
    prj.cables.iter().filter(|c| {
        (range.only.is_empty() || range.only.contains(&c.tag)) && (range.manual || c.generated || !range.only.is_empty())
            && !c.manual_part && c.bus.is_none() && c.media.is_cable()
    })
}

/// The cables of `range` a run leaves as they are, as they belong to released pages ([`crate::ops::released_cables`]).
pub fn released(prj: &Project, range: &Range) -> Vec<String> {
    let fixed = crate::ops::released_cables(prj);
    in_range(prj, range).filter(|c| fixed.contains(&c.tag)).map(|c| c.tag.clone()).collect()
}

/// The parts for the cables of `range` that carry a connection, except the [`released`] ones.
pub fn plan(prj: &Project, conns: &[Connection], set: &CableSelection, range: &Range) -> Vec<Choice> {
    let fixed = crate::ops::released_cables(prj);
    let (carried, choices) = (Carried::of(prj, conns), Choices::of(prj, &set.list));
    in_range(prj, range).filter(|c| !fixed.contains(&c.tag)).filter_map(|c| {
        let need = need(prj, &carried, c, set.spares, set.spares_from);
        (need.used() > 0).then(|| Choice { tag: c.tag.clone(), found: choices.find(&need), need })
    }).collect()
}
