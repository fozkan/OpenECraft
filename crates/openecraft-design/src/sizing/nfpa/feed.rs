//! The loads behind a protective device and what lies beyond each wire to them.

use super::*;
use crate::beyond::{Joints, Paths};
use std::cell::RefCell;

/// A load behind a protective device.
pub(super) struct Load {
    pub tag: String,
    pub kind: Option<FnKind>,
    /// The full-load current and where it is from.
    pub current: Option<(f32, String)>,
    /// The current the protective device of a motor is chosen by.
    device: Option<f32>,
    /// The current on the nameplate of a motor.
    pub nameplate: Option<f32>,
    pub hp: Option<f32>,
    pub volts: f32,
    /// Why the current of a motor is not surely the one the standard asks for.
    pub open: Option<IssueText>,
    /// Which of the currents on its nameplate holds is not known.
    pub unclear: Option<IssueText>,
    /// A motor with both ends of its windings led out (wye-delta).
    pub open_windings: bool,
}

impl Load {
    pub fn new(prj: &Project, tables: &Tables, s: &SymbolInst, kind: Option<FnKind>, sources: &Sources) -> Load {
        let motor = kind.filter(|k| matches!(k, FnKind::Motor3 | FnKind::Motor1 | FnKind::MotorDc)).map(|k| Motor::of(prj, tables, &s.tag, k, sources));
        let windings = |name: &str| s.pins.iter().any(|x| x.eq_ignore_ascii_case(name));
        Load {
            tag: s.tag.clone(),
            kind,
            // A coil draws next to nothing; the current of its part is that of the contacts.
            current: match kind {
                _ if motor.is_some() => motor.as_ref().and_then(|m| Some((m.conductor?, m.from.clone()))),
                Some(FnKind::Coil) => Some((0.0, String::new())),
                // What a contact leads to is not followed: it counts as a load of an unknown current.
                Some(_) if crate::ratings::is_contact(prj, s) => None,
                _ => load_current(prj, &s.tag, kind),
            },
            device: motor.as_ref().and_then(|m| m.device),
            nameplate: motor.as_ref().and_then(|m| m.nameplate),
            hp: motor.as_ref().and_then(|m| m.hp),
            volts: motor.as_ref().map_or(0.0, |m| m.volts),
            open: motor.as_ref().and_then(|m| m.open.clone()),
            unclear: motor.and_then(|m| m.unclear),
            open_windings: windings("U2") && windings("W2"),
        }
    }

    pub fn motor(&self) -> bool {
        matches!(self.kind, Some(FnKind::Motor3 | FnKind::Motor1 | FnKind::MotorDc))
    }

    /// The current of its part is what it draws, all of it over its feeding wires.
    pub fn plain(&self) -> bool {
        matches!(self.kind, Some(FnKind::Heater | FnKind::Signal | FnKind::Valve | FnKind::Brake | FnKind::Actuator))
    }

    /// Its circuit is a power circuit.
    pub fn power(&self) -> bool {
        self.kind.is_some_and(crate::ratings::draws_from_mains)
    }

    pub fn amps(&self) -> Option<f32> {
        self.current.as_ref().map(|c| c.0)
    }

    /// The current its protective device is chosen by: of a motor that of the table.
    pub fn device_amps(&self) -> Option<f32> {
        if self.motor() { self.device } else { self.amps() }
    }
}

/// A contact whose circuit may be fed at both of its sides.
fn contact(kind: FnKind) -> bool {
    use FnKind as K;
    matches!(kind, K::No | K::Nc | K::Changeover | K::NoOnDelay | K::NcOnDelay | K::NoOffDelay | K::NcOffDelay | K::PushbuttonNo | K::PushbuttonNc | K::SwitchNo | K::SwitchNc)
}

/// The current of a load that is no motor and where it is from: of a transformer or power supply its input
/// current, otherwise its rated current. The ratings set for the device go before those of its part.
fn load_current(prj: &Project, tag: &str, kind: Option<FnKind>) -> Option<(f32, String)> {
    let parts = device_parts(prj, tag);
    let own = OwnRatings::of(prj, tag, kind.unwrap_or(FnKind::Generic));
    let bare = own.on(None).filter(|_| parts.is_empty());
    let provides = |p: &Part| kind.is_some_and(|k| p.functions.iter().any(|f| f.kind == k));
    let any = parts.iter().any(|p| provides(p));
    let chosen: Vec<Cow<Part>> = parts.into_iter().filter(|p| !any || provides(p)).filter_map(|p| own.on(Some(p))).chain(bare).collect();
    let input = chosen.iter().find_map(|p| p.tech_value("Input current").and_then(parse_current)).map(|i| (i, tr("input current of the part").to_string()));
    if matches!(kind, Some(FnKind::Transformer | FnKind::PowerSupply)) {
        // The current of the part is that of the output.
        let by_va = |p: &Cow<Part>| Some(crate::electrical::value_with_unit(&p.power, "VA")? / parse_voltage(&p.voltage).filter(|u| *u > 0.0)?);
        return input.or_else(|| chosen.iter().find_map(by_va).map(|i| (i, tr("power and voltage of the part").to_string())));
    }
    let from = if own.any() { tr("rated current set for the device") } else { tr("current of the part") };
    let stated = || chosen.iter().filter_map(|p| crate::ratings::stated_current(p)).reduce(f32::max).map(|i| (i, from.to_string()));
    input.or_else(stated)
}

/// A symbol: the page and its index there.
pub(super) type At = (usize, usize);

/// How a load is reached.
#[derive(Clone, Default, PartialEq)]
pub(super) struct Way {
    /// The overload relay or motor protection switch in front of it; none where a way to it has none.
    pub relay: Option<At>,
    /// The last protective device before it.
    pub device: Option<At>,
    /// The tags of the contactors and switches in front of it.
    pub switches: BTreeSet<String>,
}

/// What is fed over a wire. Whatever the walk leaves out makes it [`Fed::unknown`], never "no load".
#[derive(Clone, Default, PartialEq)]
pub(super) struct Fed {
    /// Index into the loads, with the way to each.
    pub loads: BTreeMap<usize, Way>,
    /// The protective devices the wire leads to, not those behind them.
    pub devices: BTreeSet<At>,
    /// There may be more: a second way, another feed, something that cannot be followed.
    pub unknown: bool,
}

impl Fed {
    fn open() -> Fed {
        Fed { unknown: true, ..Fed::default() }
    }

    pub fn add(&mut self, other: &Fed) {
        for (i, w) in &other.loads {
            // Reached on two ways: protected only where both are.
            self.loads.entry(*i).and_modify(|x| {
                x.relay = x.relay.filter(|_| w.relay.is_some());
                x.switches.extend(w.switches.iter().cloned());
            }).or_insert_with(|| w.clone());
        }
        self.devices.extend(&other.devices);
        self.unknown |= other.unknown;
    }

    /// Some load is not behind a protective device of its own.
    pub fn direct(&self) -> bool {
        self.loads.values().any(|w| w.device.is_none())
    }
}

/// Switches the motors behind it on and off.
fn switching(kind: Option<FnKind>) -> bool {
    matches!(kind, Some(FnKind::MainContacts3 | FnKind::MainContacts4 | FnKind::MainContact | FnKind::Disconnector3 | FnKind::Disconnector4 | FnKind::No | FnKind::Nc))
}

/// Page and id of a wire.
type WireAt = (usize, u64);

/// Whether it is known what each wire of a net feeds.
type Known = HashMap<WireAt, bool>;

/// What is fed over each wire of a net; `None`: not known.
pub(super) type Wires = HashMap<(usize, u64), Option<Fed>>;

/// The nets behind a protective device, through the protective devices after it too. Devices that feed the same
/// nets share one: each is another feed for the others.
pub(super) struct Feed {
    /// The nets without another protective device of a known rating in front of them.
    nearest: BTreeSet<usize>,
    /// [`Trees::behind_contacts`].
    switched: RefCell<Option<Rc<Vec<Switched>>>>,
    pub loads: Vec<Load>,
    /// Where the current enters each net from another one.
    entries: HashMap<usize, Vec<PinRef>>,
    /// The load sides of the protective devices that feed the first nets, with their tags.
    feeders: HashMap<PinRef, String>,
    /// The place of each device in `loads`.
    index: HashMap<String, usize>,
    /// What each connection point leads to.
    at: HashMap<PinRef, Fed>,
    /// All that each net feeds, without the feeders.
    whole: HashMap<usize, Fed>,
    /// [`Self::wires`] by net, with the device they were asked for.
    asked: RefCell<HashMap<usize, (String, Rc<Wires>)>>,
    /// Whether what each wire of a net feeds is known; the first wire of a group ([`Trees::groups`]) of which it is not.
    known: RefCell<HashMap<usize, Rc<Known>>>,
    open_groups: RefCell<HashMap<(usize, usize), Option<WireAt>>>,
}

/// A protective device and its connection points on the load side.
pub(super) struct Source<'a> {
    pub symbol: &'a SymbolInst,
    pub pins: Vec<(PinRef, usize)>,
}

impl<'a> Source<'a> {
    pub fn new(prj: &'a Project, nl: &Netlist, (page, sym): At, turned: &FeedSides) -> Source<'a> {
        let symbol = &prj.pages[page].symbols[sym];
        let pins = (0..symbol.pins.len()).filter(|&i| on_line_side(symbol, i, turned) == Some(false));
        Source { symbol, pins: pins.filter_map(|pin| Some((PinRef { page, sym, pin }, *nl.pin_net.get(&(symbol.id, pin))?))).collect() }
    }

    /// The nets it feeds.
    pub fn nets(&self) -> BTreeSet<usize> {
        self.pins.iter().map(|p| p.1).collect()
    }
}

impl Feed {
    /// Behind the nets `starts`, away from the supply. The line side of a device met behind its own load side is a
    /// second way: what is fed there is not known.
    fn new(wiring: &Wiring, starts: &BTreeSet<usize>) -> Feed {
        let Wiring { prj, nl, tables, turned, sources, .. } = *wiring;
        let mut entries: HashMap<usize, Vec<PinRef>> = HashMap::new();
        let mut feeders: HashMap<PinRef, String> = HashMap::new();
        let mut level: HashMap<usize, usize> = starts.iter().map(|n| (*n, 0)).collect();
        let mut order: Vec<usize> = level.keys().copied().collect();
        order.sort_unstable();
        let (mut loads, mut index): (Vec<Load>, HashMap<String, usize>) = (Vec::new(), HashMap::new());
        let mut at: HashMap<PinRef, Fed> = HashMap::new();
        // The passages from net to net away from the device: the point, the net after it, the way.
        let mut nearest = starts.clone();
        let mut passages: Vec<(usize, PinRef, Option<usize>, Way)> = Vec::new();
        let mut k = 0;
        while k < order.len() {
            let n = order[k];
            k += 1;
            for p in &nl.nets[n].pins {
                let other = &prj.pages[p.page].symbols[p.sym];
                // Where the current comes in by a passage already followed.
                if entries.get(&n).is_some_and(|e| e.contains(p)) {
                    continue;
                }
                let func = prj.symbol(&other.sym).map(|d| other.func(&d));
                let Some(func) = func else {
                    at.entry(*p).or_default().unknown = true;
                    continue;
                };
                if other.tag.is_empty() {
                    // Potentials and junctions feed nothing; a device nobody named may.
                    if func.has_tag() && !func.is_feedthrough() {
                        at.entry(*p).or_default().unknown = true;
                    }
                    continue;
                }
                let kind = kind_of(prj, other);
                let protective = is_protective(prj, other) && !isolates_only(prj, &other.tag);
                let side = on_line_side(other, p.pin, turned);
                if level[&n] == 0 && protective && side == Some(false) {
                    feeders.insert(*p, other.tag.clone());
                    continue;
                }
                let line = side == Some(true);
                let through = if protective {
                    // The supply reaches a protective device at its line side; its load side is another feed.
                    line.then(|| partner_pin(prj, other, p.pin)).flatten()
                } else {
                    conductor_partner(prj, other, p.pin).or_else(|| passes_current(prj, other).then(|| partner_pin(prj, other, p.pin)).flatten())
                };
                let here = (p.page, p.sym);
                let way = Way { relay: matches!(kind, Some(FnKind::Overload | FnKind::MotorProtection)).then_some(here), device: protective.then_some(here), switches: if switching(kind) { BTreeSet::from([other.tag.clone()]) } else { BTreeSet::new() } };
                if let Some((j, m)) = through.and_then(|j| Some((j, *nl.pin_net.get(&(other.id, j))?))) {
                    let next = level[&n] + 1;
                    if let std::collections::hash_map::Entry::Vacant(e) = level.entry(m) {
                        e.insert(next);
                        order.push(m);
                    }
                    // Not back towards the supply, nor across to another phase (reversing contactors).
                    if level[&m] == next {
                        if nearest.contains(&n) && !(protective && rated_current(prj, &other.tag, Some(other)).is_some()) {
                            nearest.insert(m);
                        }
                        entries.entry(m).or_default().push(PinRef { pin: j, ..*p });
                        passages.push((level[&n], *p, Some(m), way));
                    } else if m != n {
                        // A second way to a net already reached: what it feeds from here is not known.
                        at.entry(*p).or_default().add(&Fed::open());
                    }
                    continue;
                }
                if protective {
                    if line {
                        passages.push((level[&n], *p, None, way));
                    }
                    // No way on from its line side, or met at its load side: it feeds the net too, or is fed from there.
                    at.entry(*p).or_default().unknown = true;
                    continue;
                }
                let feedthrough = func.is_feedthrough() || !func.has_tag();
                let idle = matches!(kind, Some(FnKind::Terminal | FnKind::PlugPin | FnKind::SurgeProtection | FnKind::Meter | FnKind::CurrentTransformer));
                if feedthrough || idle {
                    continue;
                }
                if passes_current(prj, other) || conductor_partner(prj, other, p.pin).is_some() {
                    // The current passes, but where to is not known.
                    at.entry(*p).or_default().unknown = true;
                    continue;
                }
                let i = *index.entry(other.tag.clone()).or_insert_with(|| {
                    loads.push(Load::new(prj, tables, other, kind, sources));
                    loads.len() - 1
                });
                at.entry(*p).or_default().loads.insert(i, Way::default());
            }
        }
        // From the loads towards the device: a point leads to all of the net after it.
        let mut feed = Feed { nearest, switched: RefCell::default(), loads, entries, feeders, index, at, whole: HashMap::new(), asked: RefCell::default(), known: RefCell::default(), open_groups: RefCell::default() };
        passages.sort_by_key(|e| std::cmp::Reverse(e.0));
        for (_, p, after, way) in passages {
            let mut fed = after.map(|m| feed.all_of(nl, m).clone()).unwrap_or_default();
            for w in fed.loads.values_mut() {
                (w.relay, w.device) = (w.relay.or(way.relay), w.device.or(way.device));
                w.switches.extend(way.switches.iter().cloned());
            }
            if let Some(d) = way.device {
                fed.devices = BTreeSet::from([d]);
            }
            feed.at.entry(p).or_default().add(&fed);
        }
        for n in order {
            feed.all_of(nl, n);
        }
        feed
    }

    fn all_of(&mut self, nl: &Netlist, n: usize) -> &Fed {
        self.whole.entry(n).or_insert_with(|| {
            let mut out = Fed::default();
            nl.nets[n].pins.iter().filter_map(|p| self.at.get(p)).for_each(|f| out.add(f));
            out
        })
    }

    /// All that net `n` feeds, seen from `source`.
    pub fn net(&self, nl: &Netlist, n: usize, source: &Source) -> Fed {
        let mut out = self.whole.get(&n).cloned().unwrap_or_default();
        out = self.without(source, out);
        out.unknown |= nl.nets[n].pins.iter().any(|p| self.foreign(p, source));
        out
    }

    /// `fed` without the contacts and the coil of `source` itself.
    pub fn without(&self, source: &Source, mut fed: Fed) -> Fed {
        if let Some(i) = self.index.get(&source.symbol.tag) {
            fed.loads.remove(i);
        }
        fed
    }

    /// What is fed over each wire of net `n`, seen from `source`.
    pub fn wires(&self, n: usize, source: &Source, paths: &Paths) -> Wires {
        let at = |p: PinRef| if self.foreign(&p, source) { Fed::open() } else { self.at.get(&p).cloned().unwrap_or_default() };
        self.beyond(n, source, paths, at, Fed::add)
    }

    /// Another device that feeds the net.
    fn foreign(&self, p: &PinRef, source: &Source) -> bool {
        self.feeders.get(p).is_some_and(|tag| *tag != source.symbol.tag)
    }

    /// The values `at` beyond each wire of net `n`, over all points the current of `source` enters it at.
    fn beyond<T: Clone + Default + PartialEq>(&self, n: usize, source: &Source, paths: &Paths, at: impl Fn(PinRef) -> T, add: impl Fn(&mut T, &T)) -> HashMap<(usize, u64), Option<T>> {
        let mut out: HashMap<(usize, u64), Option<T>> = HashMap::new();
        let own: Vec<PinRef> = source.pins.iter().filter(|p| p.1 == n).map(|p| p.0).collect();
        for from in self.entries.get(&n).unwrap_or(&own) {
            for (wire, fed) in paths.beyond(*from, &at, &add) {
                match out.entry(wire) {
                    std::collections::hash_map::Entry::Vacant(e) => {
                        e.insert(fed);
                    }
                    std::collections::hash_map::Entry::Occupied(mut e) => match (e.get_mut(), fed) {
                        (Some(x), Some(fed)) => add(x, &fed),
                        (x, _) => *x = None,
                    },
                }
            }
        }
        out
    }

    /// One wire leads from the device to the net, or the net is entered from another one, the same for all devices.
    fn shares(&self, n: usize, source: &Source) -> bool {
        self.entries.contains_key(&n) || source.pins.iter().filter(|p| p.1 == n).count() == 1
    }

    /// Whether what each wire of net `n` feeds is known ([`Self::shared_wires`]).
    pub fn known(&self, n: usize, source: &Source, paths: &Paths) -> Rc<Known> {
        let find = || {
            // Whether there is something, and something not known.
            let at = |p: PinRef| {
                let foreign = self.foreign(&p, source);
                let fed = self.at.get(&p);
                (foreign || fed.is_some_and(|f| *f != Fed::default()), foreign || fed.is_some_and(|f| f.unknown))
            };
            let found = self.beyond(n, source, paths, at, |a, b| *a = (a.0 | b.0, a.1 | b.1));
            Rc::new(found.into_iter().map(|(w, v)| (w, v.is_some_and(|v| !v.1))).collect::<Known>())
        };
        if self.shares(n, source) { self.known.borrow_mut().entry(n).or_insert_with(find).clone() } else { find() }
    }

    /// The first wire of the group number `i` on net `n` of which it is not known what it feeds.
    pub fn open_in(&self, (n, i): (usize, usize), group: &Group, source: &Source, paths: &Paths) -> Option<(usize, u64)> {
        let find = || {
            let known = self.known(n, source, paths);
            group.wires.iter().find(|w| known.get(w) != Some(&true)).copied()
        };
        if self.shares(n, source) { *self.open_groups.borrow_mut().entry((n, i)).or_insert_with(find) } else { find() }
    }

    /// [`Self::wires`] as one of the devices that feed the net sees them, and whether that is `source`. A wire with a
    /// side without a feeder feeds that side, whichever of them asks; with feeders on both sides it is unknown for
    /// all of them, only the loads known of it are others.
    pub fn shared_wires(&self, n: usize, source: &Source, paths: &Paths) -> (Rc<Wires>, bool) {
        let entered = self.entries.contains_key(&n);
        if !self.shares(n, source) {
            return (Rc::new(self.wires(n, source, paths)), true);
        }
        let mut asked = self.asked.borrow_mut();
        let (tag, wires) = asked.entry(n).or_insert_with(|| (source.symbol.tag.clone(), Rc::new(self.wires(n, source, paths))));
        (wires.clone(), entered || *tag == source.symbol.tag)
    }
}

/// The wires of one size on a net, in their order.
pub(super) struct Group {
    pub size: String,
    /// The loaded cores of their cable.
    pub cores: Option<u32>,
    pub wires: Vec<(usize, u64)>,
}

/// A size of the wires behind a device the walk stops at, with one of them and that device.
pub(super) struct Switched {
    pub size: String,
    pub cores: Option<u32>,
    pub at: (usize, u64),
    pub by: String,
}

/// The current ends at a device of the kind: a load, a source, a protective device. Whatever else the walk stops at
/// passes it on to where nobody has followed it. No default: of a new kind it has to be said here.
fn ends(kind: FnKind) -> bool {
    use FnKind as K;
    match kind {
        K::Motor3 | K::Motor1 | K::MotorDc | K::Brake | K::FrequencyConverter | K::SoftStarter | K::Heater | K::SocketOutlet | K::Signal | K::Coil | K::Valve | K::Actuator => true,
        K::PowerSupply | K::Transformer | K::CurrentTransformer | K::Battery | K::PvGenerator | K::PlcInput | K::PlcAnalogInput => true,
        K::Breaker1 | K::Breaker2 | K::Breaker3 | K::Breaker4 | K::MotorProtection | K::Fuse | K::Fuse3 | K::SurgeProtection => true,
        K::DirectionalValve | K::Cylinder | K::Pump | K::FluidComponent => true,
        K::MainContacts3 | K::MainContacts4 | K::MainContact | K::Overload | K::Disconnector3 | K::Disconnector4 | K::ResidualCurrent => false,
        K::No | K::Nc | K::Changeover | K::NoOnDelay | K::NcOnDelay | K::NoOffDelay | K::NcOffDelay => false,
        K::PushbuttonNo | K::PushbuttonNc | K::SwitchNo | K::SwitchNc | K::Sensor | K::SensorNc | K::Transmitter | K::Thermistor | K::Meter => false,
        K::Terminal | K::PlugPin | K::PlcOutput | K::PlcAnalogOutput | K::Generic => false,
    }
}

/// The instruments known to be connected between two conductors, not in one.
const ACROSS: [&str; 4] = ["voltmeter", "voltmeter_diff", "freqmeter", "hour_meter"];

/// What leads on to further nets where the walk of a [`Feed`] stops.
struct Onward {
    /// The nets that lead back: neutral, minus and protective conductors.
    returns: HashSet<usize>,
    /// The nets a potential names as fed or a feed reaches. Only an instrument that lies [`ACROSS`] two of them leads
    /// nowhere: whatever else is between them may pass the current on.
    fed: HashSet<usize>,
    /// The symbols of each device whose function is not known or that is a PLC output: it may give at one what it
    /// takes at another.
    places: HashMap<String, Vec<At>>,
    /// The devices told to be of an unknown kind ([`unknown_kinds`]): that says already that nothing is followed there.
    unknown: HashSet<String>,
    /// The nets each net leads to, with the device in between.
    links: HashMap<usize, Rc<Vec<(usize, At)>>>,
}

impl Onward {
    fn new(wiring: &Wiring) -> Onward {
        use crate::model::potentials::PotentialKind as P;
        let Wiring { prj, nl, turned, .. } = *wiring;
        let named = |of: &[P]| nl.nets.iter().enumerate().filter(|(_, n)| n.named && of.contains(&crate::potentials::net_kind(prj, crate::potentials::common_name(prj, n).unwrap_or(&n.name)))).map(|x| x.0).collect::<Vec<_>>();
        let (mut back, mut feeding) = (named(&[P::N, P::Pe, P::DcMinus]), named(&[P::L, P::DcPlus]));
        let mut places: HashMap<String, Vec<At>> = HashMap::new();
        for (page, pg) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)) {
            for (sym, s) in pg.symbols.iter().enumerate().filter(|(_, s)| !s.tag.is_empty()) {
                let protective = is_protective(prj, s) && !isolates_only(prj, &s.tag);
                for pin in 0..s.pins.len() {
                    let Some(&n) = nl.pin_net.get(&(s.id, pin)) else { continue };
                    if supply_minus(prj, s, pin) {
                        back.push(n);
                    } else if supply_output(prj, s, pin) || (protective && on_line_side(s, pin, turned) == Some(false)) {
                        feeding.push(n);
                    }
                }
                if !s.is_placement() && opaque(prj, s) {
                    places.entry(s.tag.clone()).or_default().push((page, sym));
                }
            }
        }
        let returns = Self::reached(wiring, back, false, &feeding.iter().copied().collect());
        let fed = Self::reached(wiring, feeding, true, &returns);
        let unknown = unknown_kinds(prj, nl).into_iter().map(|x| x.0).collect();
        Onward { returns, fed, places, unknown, links: HashMap::new() }
    }

    /// The nets reached from those of `todo` over what passes the current, `contacts` too, up to those of `not`.
    fn reached(wiring: &Wiring, mut todo: Vec<usize>, contacts: bool, not: &HashSet<usize>) -> HashSet<usize> {
        let Wiring { prj, nl, .. } = *wiring;
        let mut out = HashSet::new();
        while let Some(n) = todo.pop() {
            if !out.insert(n) {
                continue;
            }
            for p in &nl.nets[n].pins {
                let s = &prj.pages[p.page].symbols[p.sym];
                let further: Vec<usize> = match () {
                    _ if passes_current(prj, s) || is_protective(prj, s) || conductor_partner(prj, s, p.pin).is_some() => through_partner(prj, s, p.pin).into_iter().collect(),
                    _ if contacts && kind_of(prj, s).is_some_and(contact) => draws::beyond(prj, s, *p).into_iter().map(|q| q.pin).collect(),
                    _ => continue,
                };
                todo.extend(further.into_iter().filter_map(|q| nl.pin_net.get(&(s.id, q)).copied()).filter(|m| !not.contains(m)));
            }
        }
        out
    }

    /// The nets net `n` leads to over contacts, pass-through devices and whatever else is no load, no source and no
    /// protective device.
    fn links(&mut self, wiring: &Wiring, n: usize) -> Rc<Vec<(usize, At)>> {
        if let Some(found) = self.links.get(&n) {
            return found.clone();
        }
        let (mut out, mut seen): (Vec<(usize, At)>, HashSet<usize>) = (Vec::new(), HashSet::from([n]));
        for p in &wiring.nl.nets[n].pins {
            out.extend(self.beyond(wiring, n, *p).into_iter().filter(|m| seen.insert(*m)).map(|m| (m, (p.page, p.sym))));
        }
        let out = Rc::new(out);
        self.links.insert(n, out.clone());
        out
    }

    /// The nets on the other side of the device at the point `p` of net `n`.
    fn beyond(&self, wiring: &Wiring, n: usize, p: PinRef) -> Vec<usize> {
        let Wiring { prj, nl, .. } = *wiring;
        let s = &prj.pages[p.page].symbols[p.sym];
        let net = |s: &SymbolInst, pin: usize| nl.pin_net.get(&(s.id, pin)).copied();
        if is_protective(prj, s) && !isolates_only(prj, &s.tag) {
            return Vec::new();
        }
        if passes_current(prj, s) || conductor_partner(prj, s, p.pin).is_some() {
            return through_partner(prj, s, p.pin).and_then(|q| net(s, q)).into_iter().collect();
        }
        let kind = kind_of(prj, s);
        if kind.is_some_and(contact) {
            return draws::beyond(prj, s, p).into_iter().filter_map(|q| net(s, q.pin)).collect();
        }
        let of_device = prj.symbol(&s.sym).map(|d| s.func(&d)).is_some_and(|f| f.has_tag() && !f.is_feedthrough());
        // The return of a device with more than two connection points says so.
        let returning = |s: &SymbolInst, pin: usize| s.pins.len() > 2 && (draws::neutral_pin(s, pin) || ["PE", "BU"].iter().any(|x| s.pins[pin].trim().eq_ignore_ascii_case(x)));
        if !of_device || kind.is_some_and(ends) || self.unknown.contains(&s.tag) || self.returns.contains(&n) || returning(s, p.pin) {
            return Vec::new();
        }
        let further = |s: &SymbolInst, pin: usize| net(s, pin).filter(|m| !returning(s, pin) && !self.returns.contains(m));
        if crate::ratings::is_contact(prj, s) || kind == Some(FnKind::Meter) {
            let origin = prj.origin_symbol(&s.sym);
            let measures = ACROSS.contains(&crate::symbols::iec_equivalent(origin).unwrap_or(origin));
            return draws::beyond(prj, s, p).into_iter().filter_map(|q| further(s, q.pin)).filter(|m| !measures || !self.fed.contains(m)).collect();
        }
        // Its parts may say that it is a load.
        let functions = || device_parts(prj, &s.tag).iter().flat_map(|p| p.functions.iter().map(|f| f.kind)).collect::<Vec<_>>();
        if !s.tag.is_empty() && Some(functions()).is_some_and(|f| !f.is_empty() && f.into_iter().all(ends)) {
            return Vec::new();
        }
        let own = [(p.page, p.sym)];
        let symbols = self.places.get(&s.tag).filter(|on| on.contains(&own[0])).map_or(&own[..], Vec::as_slice);
        symbols.iter().map(|&(page, sym)| &prj.pages[page].symbols[sym]).flat_map(|s| (0..s.pins.len()).filter_map(move |pin| further(s, pin))).collect()
    }
}

/// A symbol of a device of which nobody knows what it does with the current: a box, a connection point, a PLC output.
fn opaque(prj: &Project, s: &SymbolInst) -> bool {
    let func = prj.symbol(&s.sym).map(|d| s.func(&d));
    matches!(func, Some(Func::Main { .. } | Func::Auxiliary | Func::Plc | Func::Connection)) && matches!(kind_of(prj, s), None | Some(FnKind::Generic | FnKind::PlcOutput | FnKind::PlcAnalogOutput))
}

/// The trees of the nets, kept for the devices one after the other.
#[derive(Default)]
pub(in crate::sizing) struct Trees {
    joints: Option<Joints>,
    nets: HashMap<usize, Rc<Paths>>,
    feeds: HashMap<BTreeSet<usize>, Rc<Feed>>,
    groups: HashMap<usize, Rc<Vec<Group>>>,
    onward: Option<Onward>,
}

impl Trees {
    /// The nets behind a protective device.
    pub(in crate::sizing::nfpa) fn feed(&mut self, wiring: &Wiring, source: &Source) -> Rc<Feed> {
        let starts = source.nets();
        self.feeds.entry(starts.clone()).or_insert_with(|| Rc::new(Feed::new(wiring, &starts))).clone()
    }

    /// The wires behind the contacts of `feed` and the other devices it stops at, one of each size. Behind another
    /// protective device that one is judged.
    pub(in crate::sizing::nfpa) fn behind_contacts(&mut self, wiring: &Wiring, feed: &Feed, sections: &mut dyn FnMut(usize) -> Rc<Sizes>) -> Rc<Vec<Switched>> {
        if let Some(found) = &*feed.switched.borrow() {
            return found.clone();
        }
        let onward = self.onward.get_or_insert_with(|| Onward::new(wiring));
        // The nets behind them, each with the device that leads out of the feed.
        let mut nets: Vec<(usize, At)> = Vec::new();
        let mut seen: HashSet<usize> = HashSet::new();
        for n in &feed.nearest {
            let named = |at: At| !wiring.prj.pages[at.0].symbols[at.1].tag.is_empty();
            nets.extend(onward.links(wiring, *n).iter().filter(|(m, at)| named(*at) && !feed.whole.contains_key(m) && seen.insert(*m)));
        }
        let mut k = 0;
        while k < nets.len() {
            let (n, by) = nets[k];
            k += 1;
            nets.extend(onward.links(wiring, n).iter().filter(|(m, _)| !feed.whole.contains_key(m) && seen.insert(*m)).map(|(m, _)| (*m, by)));
        }
        let mut out: Vec<Switched> = Vec::new();
        let mut sizes: HashSet<(String, Option<u32>)> = HashSet::new();
        for (n, (page, sym)) in nets {
            for g in self.groups(wiring, n, sections).iter() {
                if sizes.insert((g.size.clone(), g.cores)) {
                    out.push(Switched { size: g.size.clone(), cores: g.cores, at: g.wires[0], by: wiring.prj.pages[page].symbols[sym].tag.clone() });
                }
            }
        }
        feed.switched.borrow_mut().insert(Rc::new(out)).clone()
    }

    /// The wires of net `n` by their size.
    pub(in crate::sizing::nfpa) fn groups(&mut self, wiring: &Wiring, n: usize, sections: &mut dyn FnMut(usize) -> Rc<Sizes>) -> Rc<Vec<Group>> {
        let make = || {
            let ons: BTreeSet<usize> = wiring.nl.nets[n].wires.iter().filter_map(|w| wiring.open.wire_net.get(&w.1).copied()).collect();
            let mut out: Vec<Group> = Vec::new();
            let mut places: HashMap<(String, Option<u32>), usize> = HashMap::new();
            for on in ons {
                for (wire, size) in sections(on).iter() {
                    let cores = wiring.cores.get(wire).and_then(|c| wiring.counts.get(c.0)).copied();
                    let i = *places.entry((size.clone(), cores)).or_insert_with(|| {
                        out.push(Group { size: size.clone(), cores, wires: Vec::new() });
                        out.len() - 1
                    });
                    out[i].wires.push(*wire);
                }
            }
            Rc::new(out)
        };
        self.groups.entry(n).or_insert_with(make).clone()
    }

    pub fn of(&mut self, prj: &Project, nl: &Netlist, n: usize) -> Rc<Paths> {
        let joints = self.joints.get_or_insert_with(|| Joints::new(prj));
        self.nets.entry(n).or_insert_with(|| Rc::new(Paths::new(prj, joints, &nl.nets[n]))).clone()
    }
}
