//! The rated voltage of the cables beside the voltages their connections carry (roadmap F09.10).

use crate::model::*;
use crate::netlist::Connection;
use crate::potentials::{level, Level};
use crate::units::{cable_rating, voltage_size};
use std::collections::{BTreeSet, HashMap};

/// Property of a cable: its rated voltage where it is not that of its part.
pub const PROPERTY: &str = Cable::RATED_VOLTAGE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Pass,
    Fail,
    /// Data is missing, or the voltage between two phases may be above the rated one.
    NotVerified,
}

impl Status {
    pub fn key(self) -> &'static str {
        match self {
            Status::Pass => "pass",
            Status::Fail => "fail",
            Status::NotVerified => "not_verified",
        }
    }
}

/// What the definitions of the potentials say of the voltage in a cable, in volts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Carried {
    /// The highest voltage stated.
    pub stated: Option<f32>,
    /// The highest there may be between two of its cores; not below `stated`.
    pub between: Option<f32>,
    /// Connections whose potential states none.
    pub open: usize,
    pub connections: usize,
    /// A wire on the highest voltage stated (page index, wire id).
    pub wire: Option<(usize, u64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CableVoltage {
    pub cable: u64,
    pub tag: String,
    /// The rated voltage as written; empty: none.
    pub text: String,
    /// `text` is that of the part.
    pub of_part: bool,
    pub rated: Option<f32>,
    pub carried: Carried,
}

impl CableVoltage {
    pub fn status(&self) -> Status {
        let Some(rated) = self.rated else { return Status::NotVerified };
        if self.carried.stated.is_some_and(|v| v > rated) {
            Status::Fail
        } else if self.carried.open == 0 && self.carried.between.is_some_and(|v| v <= rated) {
            Status::Pass
        } else {
            Status::NotVerified
        }
    }
}

/// The rated voltages of the parts of a project by number: the parts are gone through once for all its cables.
pub struct Ratings<'a>(HashMap<&'a str, &'a str>);

impl<'a> Ratings<'a> {
    pub fn new(prj: &'a Project) -> Self {
        let mut of = HashMap::new();
        for p in prj.parts.iter().filter(|p| !p.number.is_empty()) {
            of.entry(p.number.as_str()).or_insert(p.voltage.trim());
        }
        Ratings(of)
    }

    /// The rated voltage of a cable as written, and whether it is that of its part.
    pub fn of<'c>(&self, c: &'c Cable) -> (&'c str, bool)
    where
        'a: 'c,
    {
        match own(c) {
            Some(own) => (own, false),
            None => {
                let part = self.0.get(c.part.as_str()).copied().unwrap_or_default();
                (part, !part.is_empty())
            }
        }
    }
}

/// The rated voltage entered at the cable.
fn own(c: &Cable) -> Option<&str> {
    c.values.get(PROPERTY).map(|t| t.trim()).filter(|t| !t.is_empty())
}

/// [`Ratings::of`] for one cable.
pub fn rating<'a>(prj: &'a Project, c: &'a Cable) -> (&'a str, bool) {
    match own(c) {
        Some(own) => (own, false),
        None => {
            let part = prj.parts.iter().find(|p| !c.part.is_empty() && p.number == c.part).map_or("", |p| p.voltage.trim());
            (part, !part.is_empty())
        }
    }
}

fn carried(prj: &Project, conns: &[&Connection]) -> Carried {
    let mut out = Carried { connections: conns.len(), ..Default::default() };
    let (mut plus, mut minus) = (0.0f32, 0.0f32);
    let mut phases: BTreeSet<(Option<char>, &str)> = BTreeSet::new();
    let mut phase_volts = 0.0f32;
    for k in conns {
        let names = [k.potential.as_str(), k.net.as_str()];
        let volts = match names.iter().find_map(|n| level(prj, n).map(|l| (*n, l))) {
            // At earth: what it is to the others, they state.
            Some((_, Level::Zero)) => Some(0.0),
            Some((name, Level::Minus)) => {
                let v = prj.potential(name).and_then(|d| voltage_size(&d.voltage)).or_else(|| voltage_size(name));
                minus = minus.max(v.unwrap_or_default());
                v
            }
            Some((_, Level::Dc(v))) => {
                plus = plus.max(v.unwrap_or_default());
                v
            }
            Some((name, Level::Phase(phase, v))) => {
                phases.insert((phase, if phase.is_some() { "" } else { name }));
                phase_volts = phase_volts.max(v.unwrap_or_default());
                v
            }
            None => names.iter().find_map(|n| prj.potential(n)).and_then(|d| voltage_size(&d.voltage)),
        };
        match volts {
            None => out.open += 1,
            Some(v) if v > 0.0 && out.stated.is_none_or(|s| v > s) => (out.stated, out.wire) = (Some(v), k.wires.first().copied()),
            Some(_) => {}
        }
    }
    // 230 V of two phases may be the voltage to earth; 400 V is taken as the one between them.
    let phases = if phases.len() > 1 && phase_volts <= 300.0 { phase_volts * 3f32.sqrt() } else { 0.0 };
    out.between = out.stated.map(|v| v.max(phases).max(plus + minus));
    out
}

/// The cables with their rated voltage and what they carry, in the order of the project; `conns`:
/// the connections of the project. Pipes and hoses have none.
pub fn cables(prj: &Project, conns: &[Connection]) -> Vec<CableVoltage> {
    let mut of: HashMap<&str, Vec<&Connection>> = HashMap::new();
    for k in conns.iter().filter(|k| !k.cable.is_empty() && k.joint.is_empty()) {
        of.entry(&k.cable).or_default().push(k);
    }
    let ratings = Ratings::new(prj);
    prj.cables.iter().filter(|c| c.media.is_cable()).map(|c| {
        let (text, of_part) = ratings.of(c);
        let carried = of.get(c.tag.as_str()).map(|on| carried(prj, on)).unwrap_or_default();
        CableVoltage { cable: c.id, tag: c.tag.clone(), text: text.into(), of_part, rated: cable_rating(text), carried }
    }).collect()
}

/// Tags named in a finding about several cables.
const NAMED: usize = 10;

/// Cables on a voltage above their rated one, and those that could not be compared.
pub fn problems(prj: &Project, conns: &[Connection]) -> Vec<crate::issue::Issue> {
    use crate::issue::Severity;
    let all: Vec<CableVoltage> = cables(prj, conns).into_iter().filter(|c| c.carried.connections > 0).collect();
    let mut out = Vec::new();
    for c in all.iter().filter(|c| c.status() == Status::Fail) {
        let (rated, stated) = (c.rated.unwrap_or_default(), c.carried.stated.unwrap_or_default());
        out.push(crate::issue!(Severity::Error, c.carried.wire, "{}: rated voltage {} V, its connections carry {} V", c.tag, rated, stated).about([c.cable]).discriminated(""));
    }
    let open = |unrated: bool| {
        let of: Vec<&CableVoltage> = all.iter().filter(|c| c.status() == Status::NotVerified && c.rated.is_none() == unrated).collect();
        let mut names: Vec<&str> = of.iter().take(NAMED).map(|c| c.tag.as_str()).collect();
        if of.len() > NAMED {
            names.push("…");
        }
        (!of.is_empty()).then(|| names.join(", "))
    };
    if let Some(tags) = open(true) {
        out.push(crate::issue!(Severity::Info, None, "Rated voltage not verified, neither the cable nor its part states one: {}", tags).discriminated("rated"));
    }
    if let Some(tags) = open(false) {
        out.push(crate::issue!(Severity::Info, None, "Rated voltage not verified, the voltage of some connections or between two phases is not known: {}", tags).discriminated("carried"));
    }
    out
}
