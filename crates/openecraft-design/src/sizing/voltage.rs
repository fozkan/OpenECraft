//! The voltage a load is at: what lies between its own connection points, each traced back to its source, together
//! with the voltage its data state.

use super::*;
use crate::model::potentials::PotentialKind;
use std::cell::RefCell;

/// Traced and stated voltage agree where they differ by no more.
const AGREE: f32 = 1.1;

/// Below it a voltage is that of a control circuit, V: it says nothing about the supply of the project.
const CONTROL: f32 = 60.0;

/// Below it a phase states its voltage to the neutral or that of a control circuit, V: networks begin at 200 V.
const LOWEST_LINE: f32 = 190.0;

/// Up to this line voltage, V, a supply may have two phases with the neutral between them (120/240 V).
const SPLIT: f32 = 264.0;

fn near(a: f32, b: f32) -> bool {
    (a / b).max(b / a) <= AGREE
}

/// `n` is the voltage to the neutral of the line voltage `line`, on three phases or on two.
fn fraction(n: f32, line: f32) -> bool {
    near(n, line / 3f32.sqrt()) || near(n, line / 2.0)
}

/// Where a net gets its voltage from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Feeder<'a> {
    Phase(&'a str),
    Neutral(&'a str),
    Plus(&'a str),
    Minus(&'a str),
    /// The plus and the minus of a power supply no potential is drawn at.
    Output(&'a str),
    OutputMinus(&'a str),
    /// An end of the secondary of a transformer, a conductor from a converter or a soft starter to its motor.
    End(&'a str, usize),
}

/// What feeds each net, over terminals, contacts, protective and pass-through devices up to the next source.
pub(super) struct Sources<'a> {
    prj: &'a Project,
    nl: &'a Netlist,
    us: bool,
    all: Vec<Feeder<'a>>,
    /// Of each net the positions in `all`; several behind a changeover contact or a reversing contactor.
    of: HashMap<usize, Vec<usize>>,
    /// The phases with a potential in the project.
    phases: usize,
    /// The voltages told, by the connection point of the load and whether it is on three phases, with what they were
    /// asked for: every cable on the way to a load asks for the same.
    told: RefCell<HashMap<(u64, usize, bool), Told>>,
}

/// The kind of a load and the voltage its data state.
type Asked = (FnKind, Option<Stated>);

/// What was asked and the voltage told.
type Told = (Asked, Result<Volts, Open>);

/// What the drawing tells of the voltage at a load.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Traced {
    Volts(f32),
    /// The phases state this voltage, which does not fit the supply of the project.
    Against(f32),
    /// Not both sides, or potentials without a voltage.
    Unknown,
}

/// The voltage between two sources that belong together.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Between {
    Volts(f32),
    /// [`Traced::Against`].
    Against(f32),
}

/// What the data of a load state of its voltage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Stated {
    One(f32),
    /// A range or several voltages: the lowest and the highest.
    Within(f32, f32),
}

impl Stated {
    /// `230 V AC`, `10 - 30 V DC`, `100-240 V`, `3 x 230/400 V`.
    pub fn parse(text: &str) -> Option<Stated> {
        let mut text = text.trim();
        for phases in ["3 x ", "3x", "3~", "3 AC ", "1 x "] {
            text = text.strip_prefix(phases).unwrap_or(text).trim_start();
        }
        let volts = text.find('V')?;
        let numbers: Vec<f32> = text[..volts].split(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')).flat_map(|t| t.split("...")).filter_map(|t| t.trim_matches(['.', ',']).replace(',', ".").parse().ok()).filter(|u| *u > 0.0).collect();
        match numbers[..] {
            [] => None,
            [one] => Some(Stated::One(one)),
            _ => Some(Stated::Within(numbers.iter().copied().fold(f32::MAX, f32::min), numbers.iter().copied().fold(0.0, f32::max))),
        }
    }

    fn highest(self) -> f32 {
        match self {
            Stated::One(u) | Stated::Within(_, u) => u,
        }
    }
}

/// The voltage a load is calculated with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Volts {
    /// The one its power is divided by, and what the current is multiplied with after that.
    divide: f32,
    factor: f32,
    /// The one its voltage drop is a part of.
    pub at: f32,
}

impl Volts {
    /// The current of a power, A.
    pub fn current(&self, by: impl Fn(f32) -> Option<f32>) -> Option<f32> {
        by(self.divide).map(|i| i * self.factor)
    }
}

/// Traced and stated voltage together. A resistor (`resistor`) takes its power at the stated voltage, less at a lower
/// one; everything else the same power, more current at a lower one.
fn settle(traced: Traced, stated: Option<Stated>, resistor: bool) -> Result<Volts, Open> {
    let same = |u: f32| Volts { divide: u, factor: 1.0, at: u };
    match (traced, stated) {
        (Traced::Against(u), _) => Err(Open::Supply { stated: u.round() as u16 }),
        (Traced::Volts(t), None) => Ok(same(t)),
        (Traced::Volts(t), Some(s)) if t > s.highest() * AGREE => Err(Open::Above { at: t.round() as u16, rated: s.highest().round() as u16 }),
        (Traced::Volts(t), Some(Stated::One(s))) if resistor => Ok(Volts { divide: s, factor: (t / s).max(1.0), at: t.min(s) }),
        (Traced::Volts(t), Some(Stated::One(s))) => Ok(same(t.min(s))),
        (Traced::Volts(t), Some(Stated::Within(_, high))) => Ok(same(t.min(high))),
        (Traced::Unknown, Some(Stated::One(s) | Stated::Within(s, _))) => Ok(same(s)),
        (Traced::Unknown, None) => Err(Open::Voltage),
    }
}

impl<'a> Sources<'a> {
    /// `us`: a transformer with the secondary `2U`, `2V`, `2W` is one too.
    pub fn new(prj: &'a Project, nl: &'a Netlist, us: bool) -> Sources<'a> {
        let mut out = Sources { prj, nl, us, all: Vec::new(), of: HashMap::new(), phases: 0, told: RefCell::default() };
        // The nets a source is drawn at, which no other passes.
        let mut start: HashMap<usize, Feeder<'a>> = HashMap::new();
        for (i, n) in nl.nets.iter().enumerate().filter(|(_, n)| n.named) {
            let name = crate::potentials::common_name(prj, n).unwrap_or(&n.name);
            let source = match crate::potentials::net_kind(prj, name) {
                PotentialKind::L => Feeder::Phase(name),
                PotentialKind::N => Feeder::Neutral(name),
                PotentialKind::DcPlus => Feeder::Plus(name),
                PotentialKind::DcMinus => Feeder::Minus(name),
                PotentialKind::Pe if name.contains("PEN") => Feeder::Neutral(name),
                _ => continue,
            };
            start.insert(i, source);
        }
        out.phases = start.values().filter(|s| matches!(s, Feeder::Phase(_))).collect::<HashSet<_>>().len();
        for s in prj.pages.iter().filter(|p| prj.analysed(p)).flat_map(|p| &p.symbols).filter(|s| !s.tag.is_empty()) {
            for pin in 0..s.pins.len() {
                if let (Some(source), Some(&n)) = (out.at_output(s, pin), nl.pin_net.get(&(s.id, pin))) {
                    start.entry(n).or_insert(source);
                }
            }
        }
        let mut nets: Vec<(usize, Feeder<'a>)> = start.iter().map(|(n, s)| (*n, s.clone())).collect();
        nets.sort_by_key(|x| x.0);
        let mut by_source: HashMap<Feeder<'a>, Vec<usize>> = HashMap::new();
        for (n, source) in nets {
            let of = by_source.entry(source.clone()).or_default();
            if of.is_empty() {
                out.all.push(source);
            }
            of.push(n);
        }
        for i in 0..out.all.len() {
            let mut todo = by_source.remove(&out.all[i]).unwrap_or_default();
            let first: HashSet<usize> = todo.iter().copied().collect();
            let mut seen = HashSet::new();
            while let Some(n) = todo.pop() {
                if !seen.insert(n) {
                    continue;
                }
                out.of.entry(n).or_default().push(i);
                for p in &nl.nets[n].pins {
                    #[cfg(test)]
                    step(1);
                    let s = &prj.pages[p.page].symbols[p.sym];
                    let further = if crate::ratings::is_contact(prj, s) {
                        draws::beyond(prj, s, *p)
                    } else if passes_current(prj, s) || is_protective(prj, s) || conductor_partner(prj, s, p.pin).is_some() {
                        through_partner(prj, s, p.pin).map(|pin| PinRef { pin, ..*p }).into_iter().collect()
                    } else {
                        continue;
                    };
                    let nets = further.into_iter().filter_map(|q| nl.pin_net.get(&(s.id, q.pin)).copied());
                    todo.extend(nets.filter(|m| !start.contains_key(m) || first.contains(m)));
                }
            }
        }
        out
    }

    /// The transformers, converters and soft starters that feed a net at their output.
    pub fn ends(&self, net: usize) -> impl Iterator<Item = &'a str> + '_ {
        self.of.get(&net).into_iter().flatten().filter_map(|&i| if let Feeder::End(tag, _) = self.all[i] { Some(tag) } else { None })
    }

    /// The points are fed apart: each behind a protective device the other is not behind (`behind`: those of each net; a
    /// main breaker is in front of both), or by different sources.
    pub fn fed_apart(&self, points: &[PinRef], behind: &HashMap<usize, BTreeSet<u64>>) -> bool {
        let nets: Vec<usize> = points.iter().filter_map(|p| self.nl.pin_net.get(&(self.prj.pages[p.page].symbols[p.sym].id, p.pin)).copied()).collect();
        nets.iter().enumerate().any(|(i, a)| nets[i + 1..].iter().any(|b| {
            let devices = behind.get(a).zip(behind.get(b)).is_some_and(|(x, y)| !x.is_subset(y) && !y.is_subset(x));
            let sources = self.of.get(a).zip(self.of.get(b)).is_some_and(|(x, y)| x.iter().all(|s| !y.contains(s)));
            a != b && (devices || sources)
        }))
    }

    /// The source the connection point of a device is, which needs no potential.
    fn at_output(&self, s: &'a SymbolInst, pin: usize) -> Option<Feeder<'a>> {
        let name = s.pins[pin].trim();
        if supply_minus(self.prj, s, pin) {
            return Some(Feeder::OutputMinus(&s.tag));
        }
        if supply_output(self.prj, s, pin) {
            let direct = kind_of(self.prj, s) == Some(FnKind::PowerSupply) && name != "L";
            return Some(if direct { Feeder::Output(&s.tag) } else { Feeder::End(&s.tag, pin) });
        }
        ((name.starts_with("2.") || (self.us && matches!(name, "2U" | "2V" | "2W"))) && kind_of(self.prj, s) == Some(FnKind::Transformer)).then_some(Feeder::End(&s.tag, pin))
    }

    fn stated_at(&self, name: &str) -> Option<f32> {
        self.prj.potential(name).and_then(|d| parse_voltage(&d.voltage)).filter(|u| *u > 0.0)
    }

    /// The voltage a power supply, a transformer or a converter gives.
    fn given(&self, tag: &str) -> Option<f32> {
        let parts = device_parts(self.prj, tag);
        // A converter or a soft starter gives no more than it is fed with.
        let drive = parts.iter().any(|p| p.functions.iter().any(|f| matches!(f.kind, FnKind::FrequencyConverter | FnKind::SoftStarter)));
        if drive {
            return parts.iter().find_map(|p| Some(Stated::parse(&p.voltage)?.highest().min(self.prj.electrical.supply.voltage)));
        }
        parts.iter().find_map(|p| output_voltage(&p.voltage)).or_else(|| parts.iter().find_map(|p| Some(Stated::parse(&p.voltage)?.highest())))
    }

    /// The voltage a neutral conductor of the project states.
    fn at_neutral(&self) -> Option<f32> {
        self.prj.potentials.iter().filter(|d| d.kind == PotentialKind::N).find_map(|d| self.stated_at(&d.name))
    }

    /// Between two phases that state the voltage `u`: by the supply of the project, by the neutral conductor.
    fn line(&self, a: &str, b: &str) -> Option<Between> {
        let u = self.stated_at(a)?.min(self.stated_at(b)?);
        let supply = self.prj.electrical.supply.voltage;
        let neutral = self.at_neutral();
        // Half the line voltage on a supply of two phases; of the preset supply it says nothing.
        let half = self.phases <= 2 && near(u, supply / 2.0) && supply != crate::electrical::Supply::default().voltage;
        Some(match () {
            () if near(u, supply) || neutral.is_some_and(|n| fraction(n, u)) => Between::Volts(u),
            // 240 V on the preset 400 V and no neutral that tells: without a third phase the reading with more current.
            () if near(u, supply / 3f32.sqrt()) && self.phases == 2 && neutral.is_none() && (LOWEST_LINE..=SPLIT).contains(&u) && !half => Between::Volts(u),
            () if near(u, supply / 3f32.sqrt()) || half => Between::Volts(supply),
            // A control circuit of its own.
            () if u < CONTROL => Between::Volts(u),
            () => Between::Against(u),
        })
    }

    /// Only one phase states the voltage `l`, while others fit the supply of the project.
    fn own_circuit(&self, l: f32) -> bool {
        let supply = self.prj.electrical.supply.voltage;
        let phases = || self.prj.potentials.iter().filter(|d| d.kind == PotentialKind::L).filter_map(|d| self.stated_at(&d.name));
        phases().filter(|u| near(*u, l)).count() == 1 && phases().any(|u| near(u, supply) || near(u, supply / 3f32.sqrt()))
    }

    /// Between a phase and the neutral. `stated`: the voltage the load states.
    fn to_neutral(&self, phase: &str, neutral: &str, stated: Option<Stated>) -> Option<Between> {
        let supply = self.prj.electrical.supply.voltage;
        let n = self.stated_at(neutral);
        let Some(l) = self.stated_at(phase) else { return n.filter(|n| fraction(*n, supply)).map(Between::Volts) };
        // The part of a line voltage: the half on two phases, where it is lower than that of three.
        let part = l / if self.phases <= 2 && l <= SPLIT { 2.0 } else { 3f32.sqrt() };
        Some(match n {
            // The neutral states the part of a line voltage, or the same as the only phase.
            Some(n) if fraction(n, l) || (n == l && self.phases == 1) => Between::Volts(n),
            _ if near(l, supply) => Between::Volts(n.map_or(part, |n| n.min(part))),
            // A load for this one voltage tells which it is, a range does not.
            None if near(l, supply / 3f32.sqrt()) && self.phases == 2 && (LOWEST_LINE..=SPLIT).contains(&l) => Between::Volts(if matches!(stated, Some(Stated::One(s)) if near(s, l)) { l } else { part }),
            _ if near(l, supply / 3f32.sqrt()) || (self.phases == 2 && near(l, supply / 2.0) && supply != crate::electrical::Supply::default().voltage) => Between::Volts(n.map_or(l, |n| n.min(l))),
            // No network has a line voltage as low, or the only phase that differs: a control circuit of its own.
            _ if l < LOWEST_LINE || self.own_circuit(l) => Between::Volts(n.map_or(l, |n| n.min(l))),
            _ => Between::Against(l),
        })
    }

    /// The voltage between two sources, `None` where they do not belong together.
    fn between(&self, a: &Feeder, b: &Feeder, stated: Option<Stated>) -> Option<Between> {
        use Feeder::*;
        let supply = self.prj.electrical.supply.voltage;
        let volts = match (a, b) {
            (Phase(x), Phase(y)) if x != y => return self.line(x, y),
            (Phase(l), Neutral(n)) | (Neutral(n), Phase(l)) => return self.to_neutral(l, n, stated),
            // A control circuit of alternating voltage with `0V`, not the mains.
            (Phase(l), Minus(_)) | (Minus(_), Phase(l)) => self.stated_at(l).filter(|u| (u / supply).max(supply / u) > AGREE),
            (Plus(x), Minus(_) | OutputMinus(_)) | (Minus(_) | OutputMinus(_), Plus(x)) => self.stated_at(x),
            (Output(t), Minus(_) | OutputMinus(_)) | (Minus(_) | OutputMinus(_), Output(t)) => self.given(t),
            (End(t, x), End(o, y)) if t == o && x != y => self.given(t),
            // The other end of the secondary is drawn as a potential.
            (End(t, _), Neutral(_) | Minus(_)) | (Neutral(_) | Minus(_), End(t, _)) => self.given(t),
            _ => None,
        };
        volts.map(Between::Volts)
    }

    /// What lies between the point `at` of the device `tag`, where the current enters it, and its other points: another
    /// supply of the device (`+24V` at a start input) tells nothing about this one.
    fn traced(&self, tag: &str, at: (u64, usize), points: &[(u64, usize)], stated: Option<Stated>) -> Traced {
        let own = |s: &Feeder| matches!(s, Feeder::Output(t) | Feeder::OutputMinus(t) | Feeder::End(t, _) if *t == tag);
        let feeders = |p: &(u64, usize)| -> Vec<&Feeder<'a>> { self.nl.pin_net.get(p).and_then(|n| self.of.get(n)).into_iter().flatten().map(|&i| &self.all[i]).filter(|s| !own(s)).collect() };
        let here = feeders(&at);
        let others: Vec<Vec<&Feeder>> = points.iter().filter(|p| **p != at).map(feeders).filter(|s| !s.is_empty()).collect();
        let phases = |on: &[&Feeder]| !on.is_empty() && on.iter().all(|s| matches!(s, Feeder::Phase(_)));
        let several = |other: &Vec<&Feeder>| phases(&here) && phases(other) && here.iter().any(|x| other.iter().any(|y| x != y));
        // On several phases at once it takes the line voltage, also with a neutral beside them.
        let on_phases = others.iter().any(several);
        let mut found: Vec<Between> = Vec::new();
        for other in others.iter().filter(|o| !on_phases || several(o)) {
            found.extend(here.iter().flat_map(|x| other.iter().map(move |y| (x, y))).filter_map(|(x, y)| self.between(x, y, stated)));
        }
        if let Some(Between::Against(stated)) = found.iter().find(|b| matches!(b, Between::Against(_))) {
            return Traced::Against(*stated);
        }
        let lowest = found.iter().filter_map(|b| if let Between::Volts(u) = b { Some(*u) } else { None }).reduce(f32::min);
        // A plus states its voltage against its minus; a phase alone has two meanings.
        let alone = || {
            let volts = |s: &&Feeder| match s {
                Feeder::Plus(x) => self.stated_at(x),
                Feeder::Output(t) => self.given(t),
                _ => None,
            };
            here.iter().all(|s| matches!(s, Feeder::Plus(_) | Feeder::Output(_))).then(|| here.iter().filter_map(volts).reduce(f32::min)).flatten()
        };
        lowest.or_else(alone).map_or(Traced::Unknown, Traced::Volts)
    }

    /// The voltage of the circuit of the motor `tag`, whose part states `stated`.
    pub fn of_motor(&self, tag: &str, stated: Option<Stated>) -> Traced {
        let motor = |s: &&SymbolInst| matches!(kind_of(self.prj, s), Some(FnKind::Motor3 | FnKind::Motor1));
        let points: Vec<(u64, usize)> = crate::ratings::placed_symbols(self.prj, tag).into_iter().filter(motor).flat_map(|s| (0..s.pins.len()).filter(|&i| !s.pins[i].trim().eq_ignore_ascii_case("PE")).map(|i| (s.id, i))).collect();
        points.iter().map(|at| self.traced(tag, *at, &points, stated)).find(|t| *t != Traced::Unknown).unwrap_or(Traced::Unknown)
    }

    /// The voltage of the load `s` of the kind, by its connection points and what its data state. `three`: it is
    /// connected to three phases. The current enters it at `pin`.
    pub fn of_load(&self, s: &SymbolInst, pin: usize, kind: FnKind, stated: Option<Stated>, three: bool) -> Result<Volts, Open> {
        let (key, asked) = ((s.id, pin, three), (kind, stated));
        if let Some((_, told)) = self.told.borrow().get(&key).filter(|t| t.0 == asked) {
            return *told;
        }
        let told = self.find_of_load(s, pin, kind, stated, three);
        self.told.borrow_mut().insert(key, (asked, told));
        told
    }

    fn find_of_load(&self, s: &SymbolInst, pin: usize, kind: FnKind, stated: Option<Stated>, three: bool) -> Result<Volts, Open> {
        let prj = self.prj;
        let drawn_as_points = |s: &SymbolInst| prj.symbol(&s.sym).is_some_and(|d| matches!(s.func(&d), Func::Terminal | Func::Plug(_) | Func::Connection));
        // Of a contactor the points of the coil, not those of its contacts.
        let alike = |o: &&SymbolInst| if drawn_as_points(s) { drawn_as_points(o) } else { kind_of(prj, o) == kind_of(prj, s) };
        // What a power supply gives at its output is not what it is fed with.
        let points: Vec<(u64, usize)> = crate::ratings::placed_symbols(prj, &s.tag).into_iter().filter(alike).flat_map(|o| (0..o.pins.len()).filter(|&i| self.at_output(o, i).is_none()).map(|i| (o.id, i))).collect();
        let traced = self.traced(&s.tag, (s.id, pin), &points, stated);
        // Three elements in star state the voltage of one of them: 230 V on 400 V, its nominal voltage.
        let stated = match (traced, stated) {
            (Traced::Volts(t), Some(Stated::One(u))) if kind == FnKind::Heater && three && (u * 3f32.sqrt() / t - 1.0).abs() <= 0.1 => Some(Stated::One(t)),
            (Traced::Unknown, Some(Stated::One(u))) if kind == FnKind::Heater && three && (u - prj.electrical.supply.u0()).abs() <= 0.1 * u => Some(Stated::One(u * 3f32.sqrt())),
            (_, stated) => stated,
        };
        settle(traced, stated, matches!(kind, FnKind::Heater | FnKind::Signal))
    }
}
