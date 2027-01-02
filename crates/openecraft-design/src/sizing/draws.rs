//! The loads a cable carries: what hangs on the side of each core the current flows to, over
//! terminals, further cables, contacts, contactors, relays and switches, with the core it was found on.
//!
//! Every connection point the walk reaches is judged ([`End`]): passed on, a load with a current, known to draw
//! nothing, or not judged ([`Open`]), which makes the cable *Not verified* and names the device. What a new kind of
//! function is has to be said in [`Search::judge`], what is behind a load in [`Onward::of`]: neither `match` has a default.

use super::*;
use super::joined::{neutral_pole, Joined};
use super::voltage::{Sources, Stated};
use std::cell::{Cell, OnceCell, RefCell};

/// A load behind a cable.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Draw<'a> {
    pub tag: &'a str,
    pub kind: FnKind,
    /// The currents of a motor after the NFPA.
    pub motor: Option<std::rc::Rc<nfpa::Motor>>,
    /// A.
    pub current: f32,
    pub voltage: Option<f32>,
    /// It is at a higher voltage than its rated one ([`Open::Above`]).
    pub above: Option<Open>,
    /// A socket outlet: the current is what it can carry, the largest of them counts, at most with what the
    /// protective device in front leaves beside the others. Everything else is added.
    pub outlet: bool,
    /// The current is not what it draws but what its contacts carry, or what a source gives at most: what flows is
    /// not known, and not more.
    pub bound: bool,
    /// It may be the source of the cable, not a load.
    pub source: bool,
    /// A protective device: the current is its rated one, the most the circuits behind it draw (IEC 60364-4-43, 433.1).
    pub limit: bool,
    /// The cable that ends at it: the cable itself, or one behind a junction box.
    pub by: &'a str,
    /// The cores of the cable that lead to it.
    pub cores: BTreeSet<Core<'a>>,
}

/// A conductor of a cable: its core, one without a name by the net it is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Core<'a> {
    Named(&'a str),
    Net(usize),
}

/// Why a device is not judged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Open {
    /// A load of the mains whose parts state no rated current.
    Unrated,
    /// What it draws is not stated.
    Unstated,
    /// The power of its coil is stated, but no voltage of the coil or of its circuit.
    Voltage,
    /// It is connected to a voltage above its rated one, V.
    Above { at: u16, rated: u16 },
    /// The phases it is on state a voltage, V, that does not fit the supply of the project.
    Supply { stated: u16 },
    /// What is behind it is not followed: a protective device, a device whose other end is not known.
    Behind,
}

/// What a connection point the walk reaches is.
#[derive(Clone)]
enum End<'a> {
    /// The current goes on, at the connection points the walk takes next.
    Passed,
    Load(Draw<'a>),
    /// A protective device with a rated current: what is behind it is not followed ([`Open::Behind`]).
    Limit(Draw<'a>),
    /// Known to draw nothing over the cable.
    Nothing,
    Open(Open),
}

/// Why nothing flows over a cable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Idle {
    /// Only its protective conductor is connected.
    Protective,
    /// It leads to inputs, sources and instruments that draw no load current.
    Signals,
    /// Nothing is connected behind it.
    End,
}

impl Idle {
    pub fn title(self) -> &'static str {
        openecraft_i18n::tr(match self {
            Idle::Protective => tr_const!("Protective conductor only"),
            Idle::Signals => tr_const!("Signals only"),
            Idle::End => tr_const!("Nothing connected"),
        })
    }

    pub fn key(self) -> &'static str {
        match self {
            Idle::Protective => "protective_conductor",
            Idle::Signals => "signals",
            Idle::End => "nothing_connected",
        }
    }
}

/// What the walk behind a cable finds.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Found<'a> {
    pub draws: Vec<Draw<'a>>,
    /// The protective devices among those not judged ([`Open::Behind`]), with what they carry.
    pub limits: Vec<Draw<'a>>,
    /// The devices that are not judged; without a name those without a designation.
    pub open: BTreeSet<(Open, &'a str)>,
    /// Loads on both sides, and the drawing does not tell which of them the cable feeds.
    pub undirected: bool,
    /// The loads of the other side of a cable whose feed side the drawing does not tell, or only the designation of a
    /// contactor or a protective device no potential feeds: the cable has to be enough for them too.
    pub against: Vec<Draw<'a>>,
    /// The feed side is assumed: no potential tells it.
    pub assumed: bool,
    /// The rated current of the protective device in front of a core, A.
    pub ahead: BTreeMap<Core<'a>, f32>,
    /// It reached something that draws nothing.
    pub signals: bool,
    /// Nothing but return conductors is connected: the currents that come back over them are not followed.
    pub returning: bool,
    /// Nothing but protective conductors is connected.
    pub protective: bool,
    /// The terminals drawn several times that are fed apart, with the loads at their other drawings; `unclear`: not all
    /// of those are judged.
    pub apart: BTreeSet<&'a str>,
    pub elsewhere: Vec<Draw<'a>>,
    pub unclear: bool,
    /// The connections of the cable, from the end that feeds it to the other.
    pub entered: HashSet<(PinRef, PinRef)>,
    /// The connections of further cables the walk went over, in its direction.
    pub crossed: HashSet<(PinRef, PinRef)>,
}

impl<'a> Found<'a> {
    /// The draws that count on the core with the highest `value(draw, current)` together, each with the current it
    /// counts with, and that value: all but the socket outlets, and the largest of those. An outlet adds no more
    /// than the protective device in front leaves beside the other loads; those are never limited.
    pub fn highest(&self, value: impl Fn(&Draw<'a>, f32) -> f32) -> (Vec<(&Draw<'a>, f32)>, f32) {
        let cores: BTreeSet<Core> = self.draws.iter().flat_map(|d| d.cores.iter().copied()).collect();
        let mut out = (Vec::new(), 0.0);
        for core in cores {
            let counted = self.counted(core, &value);
            let sum: f32 = counted.iter().map(|(d, i)| value(d, *i)).sum();
            if out.0.is_empty() || sum > out.1 {
                out = (counted, sum);
            }
        }
        out
    }

    /// What counts on one core.
    pub fn counted(&self, core: Core<'a>, value: impl Fn(&Draw<'a>, f32) -> f32) -> Vec<(&Draw<'a>, f32)> {
        let on = |outlet: bool| self.draws.iter().filter(move |d| d.outlet == outlet && !d.limit && d.cores.contains(&core));
        let mut counted: Vec<(&Draw, f32)> = on(false).map(|d| (d, d.current)).collect();
        let fixed: f32 = counted.iter().map(|x| x.1).sum();
        let left = self.ahead.get(&core).map(|rated| (rated - fixed).max(0.0));
        let limited = |d: &Draw| left.map_or(d.current, |left| d.current.min(left));
        counted.extend(on(true).map(|d| (d, limited(d))).filter(|x| x.1 > 0.0).reduce(|a, b| if value(b.0, b.1) > value(a.0, a.1) { b } else { a }));
        // The protective devices together carry no more than the one in front leaves, those that count most first.
        let mut limits: Vec<&Draw> = self.draws.iter().filter(|d| d.limit && d.cores.contains(&core)).collect();
        limits.sort_by(|a, b| value(b, 1.0).total_cmp(&value(a, 1.0)));
        for d in limits {
            let used: f32 = counted.iter().map(|x| x.1).sum();
            let i = self.ahead.get(&core).map_or(d.current, |rated| d.current.min((rated - used).max(0.0)));
            counted.extend((i > 0.0).then_some((d, i)));
        }
        counted
    }

    /// The most that may flow: the loads of both sides (`against`: those of the other one), and every protective device
    /// behind the cable with its rated current. None where something else behind it is not followed.
    pub fn at_most(&self, against: &[Draw<'a>]) -> Option<Found<'a>> {
        let limited = |tag: &str| self.limits.iter().any(|d| d.tag == tag);
        if self.limits.is_empty() || self.open.iter().any(|o| o.0 == Open::Behind && !limited(o.1)) {
            return None;
        }
        let mut draws = self.draws.clone();
        add(&mut draws, against.to_vec());
        // On the conductors of a load without another source it is the voltage of the load.
        let volts = draws.iter().filter_map(|d| d.voltage).reduce(f32::min);
        add(&mut draws, self.limits.iter().map(|d| Draw { voltage: d.voltage.or(volts), ..d.clone() }).collect());
        let open = self.open.iter().filter(|o| o.0 != Open::Behind).copied().collect();
        // Which device is in front is only taken from the designations where no potential tells it.
        let ahead = if self.assumed { BTreeMap::new() } else { self.ahead.clone() };
        Some(Found { draws, open, ahead, assumed: self.assumed, ..Default::default() })
    }

    /// The highest value of the draws of one core together.
    pub fn most(&self, of: impl Fn(&[(&Draw<'a>, f32)]) -> f32) -> f32 {
        let cores: BTreeSet<Core> = self.draws.iter().flat_map(|d| d.cores.iter().copied()).collect();
        cores.into_iter().map(|core| of(&self.counted(core, |_, i| i))).fold(0.0, f32::max)
    }

    /// The devices at a voltage above their rated one: name, rated and connected voltage.
    pub fn above(&self) -> Vec<(String, u16, u16)> {
        let of = |o: &(Open, &str)| if let Open::Above { at, rated } = o.0 { Some((o.1.to_string(), rated, at)) } else { None };
        self.open.iter().filter_map(of).collect()
    }

    /// The devices on phases whose voltage does not fit the supply of the project, with that voltage.
    pub fn against_supply(&self) -> Vec<(String, u16)> {
        self.open.iter().filter_map(|o| if let Open::Supply { stated } = o.0 { Some((o.1.to_string(), stated)) } else { None }).collect()
    }

    /// The devices not judged for a reason, by name.
    pub fn named(&self, why: Open) -> Option<String> {
        let of = || self.open.iter().filter(|o| o.0 == why).map(|o| o.1);
        let tags: Vec<&str> = of().filter(|t| !t.is_empty()).collect();
        of().next().map(|_| shortened(&tags))
    }

    fn is_empty(&self) -> bool {
        self.draws.is_empty() && self.open.is_empty()
    }

    /// Why no current flows where nothing is found; for the connected cores of a cable there is always one of the three:
    /// a load, a device not judged or this.
    pub fn idle(&self) -> Option<Idle> {
        (self.is_empty() && self.against.is_empty() && !self.returning).then_some(if self.protective {
            Idle::Protective
        } else if self.signals {
            Idle::Signals
        } else {
            Idle::End
        })
    }

    fn take(&mut self, other: Found<'a>) {
        self.open.extend(other.open);
        self.undirected |= other.undirected;
        self.assumed |= other.assumed;
        self.signals |= other.signals;
        self.unclear |= other.unclear;
        self.apart.extend(other.apart);
        add(&mut self.elsewhere, other.elsewhere);
        self.ahead.extend(other.ahead);
        self.entered.extend(other.entered);
        self.crossed.extend(other.crossed);
        add(&mut self.draws, other.draws);
        add(&mut self.limits, other.limits);
        add(&mut self.against, other.against);
    }
}

/// One device reached twice (a reversing pair, star-delta, several cores) counts once on a core.
fn add<'a>(to: &mut Vec<Draw<'a>>, draws: Vec<Draw<'a>>) {
    for d in draws {
        match to.iter_mut().find(|x| x.tag == d.tag) {
            Some(x) => x.cores.extend(d.cores),
            None => to.push(d),
        }
    }
}

/// Where the current comes from.
struct Feed {
    /// The rated current of the protective device, A.
    rated: Option<f32>,
    /// The neutral pole of a switch or a device: the conductor is the neutral one.
    neutral: bool,
    /// The drawing tells it: a potential feeds the device. Else its odd side is taken to be the line side.
    known: bool,
    /// A protective device is in front.
    protected: bool,
}

/// The walk behind a side with whether it met the neutral connection point of a load.
trait With<'a> {
    fn with(self, core: Core<'a>, rated: Option<f32>) -> Self;
}

impl<'a> With<'a> for (Found<'a>, bool) {
    fn with(mut self, core: Core<'a>, rated: Option<f32>) -> Self {
        self.0.ahead.extend(rated.map(|r| (core, r)));
        self
    }
}

/// The connection point of a load for the return conductor: "N", "ACin-N", "-", "BAT-", "M".
pub(super) fn neutral_pin(s: &SymbolInst, pin: usize) -> bool {
    let name = point_name(s, pin);
    neutral_pole(s, pin) || name == "N" || name.ends_with("-N") || name.ends_with('-') || name == "M"
}

/// The designation of a connection point, that of a terminal, plug pin or device connection point its label.
fn point_name(s: &SymbolInst, pin: usize) -> &str {
    let own = s.pins.get(pin).map_or("", |x| x.trim());
    if own.is_empty() { s.label.trim() } else { own }
}

/// The designation of a conductor that supplies a device: `L`, `L1`, `L+`, `+`, `ACin-L`, `U`.
fn supplies(name: &str) -> bool {
    (name.starts_with('L') && designated(name)) || name.ends_with("-L") || ["L+", "+", "DC+", "V+", "BAT+", "U", "V", "W", "U1", "V1", "W1"].contains(&name)
}

/// Instruments the current of the circuit passes; the others measure a voltage.
const AMMETERS: [&str; 2] = ["ammeter", "ammeter_reactive"];

/// Components with two ends the current passes, in series with a load.
const IN_SERIES: [&str; 10] = ["res", "inductor", "ntc", "ldr", "diode", "zener", "varistor", "cap", "cap_pol", "led"];

/// Those of them that carry no load current across the supply: suppressors, smoothing.
const SUPPRESSORS: [&str; 5] = ["diode", "zener", "varistor", "cap", "cap_pol"];

/// A cable between the points of one walk: where it starts, on what core, and the other end of the connection.
struct Start<'a, 'c> {
    at: PinRef,
    other: PinRef,
    cut: &'c Cut,
    tag: &'a str,
    core: Core<'a>,
    /// The drawing tells that the current comes from the other end.
    fed: bool,
}

pub(super) struct Search<'a> {
    prj: &'a Project,
    /// The connections of each cable, in their order.
    cables: HashMap<&'a str, OfCable<'a>>,
    /// The cables with a connection at each junction box.
    boxes: HashMap<&'a str, BTreeSet<&'a str>>,
    /// The first cable of each designation.
    defined: HashMap<&'a str, &'a Cable>,
    joined: &'a Joined<'a>,
    /// The connections of all cables, in both directions.
    cabled: HashSet<(PinRef, PinRef)>,
    turned: &'a FeedSides,
    /// The tables of the NFPA the motors take their current from.
    us: Option<&'static Tables>,
    nl: &'a Netlist,
    /// The connections as they are drawn, without bridges.
    open: &'a Netlist,
    /// The nets of `open` a phase or a plus is drawn on.
    supplied: HashSet<usize>,
    /// The nets of `nl` with the minus of a power supply on them, also where no potential is drawn.
    minus: HashSet<usize>,
    /// The nets of `nl` with their phase.
    mains: OnceCell<BTreeMap<usize, String>>,
    /// The nets with a potential by page.
    by_page: OnceCell<ByPage<'a>>,
    /// The points drawn several times, each with its other drawings.
    again: OnceCell<HashMap<PinRef, Vec<PinRef>>>,
    /// The drawings of a terminal that are fed apart and so not joined.
    apart: OnceCell<HashMap<PinRef, Vec<PinRef>>>,
    /// The loads at the other drawings of a terminal are looked for right now.
    aside: Cell<bool>,
    /// The walk goes on behind protective devices ([`Search::behind_devices`]).
    past: Cell<bool>,
    sources: OnceCell<Sources<'a>>,
    /// The symbols of each device.
    places: OnceCell<HashMap<&'a str, Vec<(usize, usize)>>>,
    /// The devices whose outputs are followed right now, so that two that feed each other end, and where they were
    /// entered.
    within: RefCell<Vec<(&'a str, Entry)>>,
    /// What the devices met in the present round of a walk feed, so that one that several ways lead to is followed
    /// once. Without it the time grows with the number of ways, which doubles with every two devices side by side.
    fed: RefCell<HashMap<Entry, Found<'a>>>,
    /// The outputs of a device that lead on, and whether it has a second supply: the same in every round of a walk.
    outlets: RefCell<HashMap<Entry, (Vec<PinRef>, bool)>>,
    /// What the devices draw, by connection point, kind and whether the supply reaches it: the same for every cable.
    loads: RefCell<HashMap<(u64, usize, FnKind, bool), End<'a>>>,
    /// `fed` of the round before: what a device met again behind itself feeds ([`Search::walk`]).
    last: RefCell<HashMap<Entry, Found<'a>>>,
    /// A device was met behind itself in the present round.
    ring: Cell<bool>,
}

/// The rounds of a walk over devices that feed each other: the second has all loads, the third finds no more.
const ROUNDS: usize = 8;

/// The point a device is entered at, both ends of where the walk to it began, and [`Search::aside`].
type Entry = (PinRef, PinRef, PinRef, bool);

/// What [`Search::drawn_side`] reads of the nets with a potential.
struct ByPage<'a> {
    /// By net and page.
    nets: HashMap<(usize, usize), Net>,
    /// The pages an interruption point is on, where there are several.
    links: HashMap<&'a str, BTreeSet<usize>>,
}

/// Where the current of a load goes on to.
enum Onward {
    /// Its own current is all there is: it feeds nothing, or its rating contains what it feeds.
    Ends,
    /// The current of what is behind it flows through it: its own rating is a limit, no load.
    Series,
    /// It may switch or supply further loads at other connection points, which its consumption does not contain.
    Feeds,
}

impl Onward {
    /// No default: of a new kind it has to be said here.
    fn of(kind: FnKind) -> Onward {
        match kind {
            // What they take at the input, by their rating, contains what they give at the output.
            FnKind::PowerSupply | FnKind::Transformer | FnKind::FrequencyConverter => Onward::Ends,
            FnKind::SoftStarter => Onward::Series,
            FnKind::Generic | FnKind::PlcInput | FnKind::PlcAnalogInput | FnKind::PlcOutput | FnKind::PlcAnalogOutput => Onward::Feeds,
            // The walk itself goes on through them ([`Search::judge`]).
            FnKind::MainContacts3 | FnKind::MainContacts4 | FnKind::MainContact | FnKind::Overload | FnKind::Disconnector3 | FnKind::Disconnector4 | FnKind::ResidualCurrent => Onward::Ends,
            FnKind::Breaker1 | FnKind::Breaker2 | FnKind::Breaker3 | FnKind::Breaker4 | FnKind::MotorProtection | FnKind::Fuse | FnKind::Fuse3 => Onward::Ends,
            FnKind::No | FnKind::Nc | FnKind::Changeover | FnKind::NoOnDelay | FnKind::NcOnDelay | FnKind::NoOffDelay | FnKind::NcOffDelay => Onward::Ends,
            FnKind::PushbuttonNo | FnKind::PushbuttonNc | FnKind::SwitchNo | FnKind::SwitchNc | FnKind::Sensor | FnKind::SensorNc | FnKind::Terminal | FnKind::PlugPin => Onward::Ends,
            // They have no output for a load.
            FnKind::Motor3 | FnKind::Motor1 | FnKind::MotorDc | FnKind::Heater | FnKind::SocketOutlet | FnKind::Valve | FnKind::Brake | FnKind::Actuator | FnKind::Signal | FnKind::Coil => Onward::Ends,
            FnKind::Transmitter | FnKind::Battery | FnKind::PvGenerator | FnKind::DirectionalValve | FnKind::Cylinder | FnKind::Pump | FnKind::FluidComponent => Onward::Ends,
            FnKind::SurgeProtection | FnKind::Thermistor | FnKind::CurrentTransformer | FnKind::Meter => Onward::Ends,
        }
    }
}

/// What a connection point of a device is joined with.
#[derive(PartialEq)]
enum Joint {
    /// The point the current enters the device at.
    Same,
    /// Another way to a source.
    Supply,
    Free,
}

/// What the walks ask of a cable again and again, found once.
#[derive(Default)]
struct OfCable<'a> {
    conns: Vec<&'a Connection>,
    potential: OnceCell<Option<f32>>,
    cores: OnceCell<usize>,
}

/// The symbols of a junction box: a cable goes on there with the cables that start at it.
fn is_box(prj: &Project, s: &SymbolInst) -> bool {
    matches!(prj.origin_symbol(&s.sym), "jbox" | "jbox3" | "inst_junction")
}

/// The connections of one core between the same points: the walk behind the cable does not go back over them.
type Cut = HashSet<(PinRef, PinRef)>;

impl<'a> Search<'a> {
    pub fn new(prj: &'a Project, conns: &'a [Connection], joined: &'a Joined<'a>, turned: &'a FeedSides, nl: &'a Netlist, open: &'a Netlist, us: Option<&'static Tables>) -> Search<'a> {
        let mut cables: HashMap<&'a str, OfCable<'a>> = HashMap::new();
        conns.iter().for_each(|c| cables.entry(&c.cable).or_default().conns.push(c));
        let symbol = |p: PinRef| &prj.pages[p.page].symbols[p.sym];
        let tags: HashSet<&'a str> = prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| is_box(prj, s)).map(|s| s.tag.as_str()).collect();
        let mut boxes: HashMap<&'a str, BTreeSet<&'a str>> = HashMap::new();
        for c in conns.iter().filter(|c| !tags.is_empty() && !c.cable.is_empty()) {
            for tag in [c.a, c.b].map(|p| symbol(p).tag.as_str()).into_iter().filter(|t| tags.contains(t)) {
                boxes.entry(tag).or_default().insert(&c.cable);
            }
        }
        let mut defined: HashMap<&'a str, &'a Cable> = HashMap::new();
        prj.cables.iter().for_each(|c| _ = defined.entry(&c.tag).or_insert(c));
        let of_supplies = prj.pages.iter().filter(|p| prj.analysed(p)).flat_map(|p| &p.symbols).flat_map(|s| (0..s.pins.len()).filter(|&i| supply_minus(prj, s, i)).map(|i| (s.id, i)));
        let minus = of_supplies.filter_map(|at| nl.pin_net.get(&at).copied()).collect();
        let cabled = conns.iter().filter(|c| !c.cable.is_empty()).flat_map(|c| [(c.a, c.b), (c.b, c.a)]).collect();
        let mut out = Search { prj, cables, boxes, defined, joined, cabled, turned, us, nl, open, supplied: HashSet::new(), minus, mains: OnceCell::new(), by_page: OnceCell::new(), again: OnceCell::new(), apart: OnceCell::new(), aside: Cell::new(false), past: Cell::new(false), sources: OnceCell::new(), places: OnceCell::new(), within: RefCell::default(), fed: RefCell::default(), outlets: RefCell::default(), loads: RefCell::default(), last: RefCell::default(), ring: Cell::new(false) };
        out.supplied = open.nets.iter().enumerate().filter(|(_, n)| n.pins.iter().any(|p| out.feeds(*p))).map(|x| x.0).collect();
        out
    }

    /// [`Search::behind`] with the loads behind protective devices too.
    pub fn behind_devices(&self, tag: &'a str, on: &[&'a Connection]) -> Found<'a> {
        self.past.set(true);
        let found = self.behind(tag, on);
        self.past.set(false);
        found
    }

    /// The loads behind the cable `tag` with the connections `on`.
    pub fn behind(&self, tag: &'a str, on: &[&'a Connection]) -> Found<'a> {
        let prj = self.prj;
        // What only the protective conductor reaches (a residual current device on the PE rail) draws no current.
        // A PEN conductor carries the current of the neutral too: it is a return.
        let pen = |c: &Connection| c.net.contains("PEN");
        let pen = |c: &Connection| pen(c) && ![c.a, c.b].into_iter().any(|p| self.only_earth(p, on));
        let live: Vec<&'a Connection> = on.iter().copied().filter(|c| pen(c) || !self.on_earth(c)).collect();
        // The return conductors join the loads of every circuit; the others lead to the same ones.
        let returns = |c: &Connection| {
            use crate::model::potentials::PotentialKind::{DcMinus, N};
            // The neutral of a circuit may have a name of its own (`N-F2`): both devices name it N.
            let named = [c.a, c.b].into_iter().all(|p| neutral_pin(self.symbol(p), p.pin));
            pen(c) || named || self.on_minus(c.a) || [&c.net, &c.potential].iter().any(|n| matches!(crate::potentials::net_kind(prj, n), N | DcMinus))
        };
        let mut starts: Vec<&'a Connection> = live.iter().copied().filter(|c| !returns(c)).collect();
        let (protective, returning) = (live.is_empty(), !live.is_empty() && starts.is_empty());
        if starts.is_empty() {
            starts = live;
        }
        let mut cores: Vec<(Core<'a>, Found<'a>, bool)> = Vec::new();
        for c in &starts {
            let cut: Cut = on.iter().filter(|k| [(c.a, c.b), (c.b, c.a)].contains(&(k.a, k.b))).flat_map(|k| [(k.a, k.b), (k.b, k.a)]).collect();
            let core = self.core(c);
            let side = |at: PinRef, fed: bool| {
                let other = if at == c.a { c.b } else { c.a };
                let mut found = self.walk(Start { at, other, cut: &cut, tag, core, fed });
                found.0.entered.insert((other, at));
                found
            };
            let drawn = self.drawn_side(c);
            let from = |p: PinRef| if drawn == Some(p) { Some(Feed { rated: None, neutral: false, known: true, protected: false }) } else { self.fed_from(p, &cut, c) };
            let (from_a, from_b) = (from(c.a), from(c.b));
            let neutral = [&from_a, &from_b].into_iter().flatten().any(|f| f.neutral);
            // Of two sides that seem to feed it the one the drawing tells, else the one with a protective device.
            let (from_a, from_b) = match (from_a, from_b) {
                (Some(a), Some(b)) if (a.known, a.protected) > (b.known, b.protected) => (Some(a), None),
                (Some(a), Some(b)) if (b.known, b.protected) > (a.known, a.protected) => (None, Some(b)),
                both => both,
            };
            let told = [&from_a, &from_b].into_iter().flatten().any(|f| f.known);
            let (found, of_loads) = match (from_a, from_b) {
                (Some(feed), None) => self.behind_feed(feed, core, side(c.b, true), || side(c.a, false)),
                (None, Some(feed)) => self.behind_feed(feed, core, side(c.a, true), || side(c.b, false)),
                // Where the drawing does not tell the direction, the side whose draws are known, else that draws more.
                _ => {
                    let ((a, na), (b, nb)) = (side(c.a, false), side(c.b, false));
                    let weight = |f: &Found| (f.draws.iter().any(|d| !d.bound), f.highest(|_, i| i).1);
                    let known = weight(&a).0 && weight(&b).0;
                    let (more, mut less) = if weight(&a) > weight(&b) { (a, b) } else { (b, a) };
                    let mut both = more;
                    both.against = std::mem::take(&mut less.draws);
                    // Fed from both sides it is not assumed.
                    both.assumed = !told;
                    both.undirected = known;
                    (less.entered, less.crossed) = Default::default();
                    both.take(less);
                    (both, na || nb)
                }
            };
            match cores.iter_mut().find(|x| x.0 == core) {
                Some(x) => {
                    x.1.take(found);
                    x.2 |= neutral || of_loads;
                }
                None => cores.push((core, found, neutral || of_loads)),
            }
        }
        // A neutral conductor without the name of one joins the loads of all phases; the others lead to its own.
        if cores.iter().any(|c| !c.2) {
            cores.retain(|c| !c.2);
        }
        // One that only its colour tells counts where it leads to a load no other core does.
        for at in (0..cores.len()).rev().filter(|_| cores.len() > 1).collect::<Vec<_>>() {
            let elsewhere = |tag: &str| cores.iter().enumerate().any(|(i, c)| i != at && c.1.draws.iter().any(|d| d.tag == tag));
            let judged = cores[at].1.open.iter().all(|o| elsewhere(o.1) || cores.iter().enumerate().any(|(i, c)| i != at && c.1.open.contains(o)));
            if matches!(cores[at].0, Core::Named("BU" | "N")) && judged && cores[at].1.draws.iter().all(|d| elsewhere(d.tag)) {
                cores.remove(at);
            }
        }
        let mut out = Found::default();
        cores.into_iter().for_each(|c| out.take(c.1));
        out.protective = protective;
        // What comes back from several loads (of three phases in balance nothing) is not their sum.
        if returning && out.draws.iter().chain(&out.against).map(|d| d.tag).collect::<BTreeSet<_>>().len() > 1 {
            (out.draws, out.against, out.undirected) = (Vec::new(), Vec::new(), false);
        }
        out.returning = returning && out.is_empty() && out.against.is_empty();
        out
    }

    /// Behind this end of a cable there is an earth electrode and nothing but terminals: a bonding conductor, on the net
    /// of a PEN conductor too.
    fn only_earth(&self, from: PinRef, on: &[&'a Connection]) -> bool {
        let cut: Cut = on.iter().flat_map(|k| [(k.a, k.b), (k.b, k.a)]).collect();
        let (mut seen, mut todo, mut earth) = (HashSet::new(), vec![from], false);
        while let Some(p) = todo.pop() {
            if !seen.insert(p) {
                continue;
            }
            let s = self.symbol(p);
            if matches!(self.prj.origin_symbol(&s.sym), "earth_electrode" | "ground") {
                earth = true;
            } else if !self.prj.symbol(&s.sym).is_some_and(|d| s.passes_on(&d)) {
                return false;
            }
            self.joints(p, &cut, &mut todo);
        }
        earth
    }

    /// What is behind a cable fed from one side; where only a designation tells that side, with the loads of the other.
    fn behind_feed(&self, feed: Feed, core: Core<'a>, behind: (Found<'a>, bool), other: impl FnOnce() -> (Found<'a>, bool)) -> (Found<'a>, bool) {
        let mut behind = behind;
        if !feed.known {
            let other = other();
            if behind.0.is_empty() {
                behind = other;
            } else {
                behind.0.against = other.0.draws;
            }
            behind.0.assumed = true;
        }
        behind.with(core, feed.rated)
    }

    /// The conductor of a connection of a cable.
    pub fn core(&self, c: &'a Connection) -> Core<'a> {
        let net = || c.wires.first().and_then(|w| self.open.wire_net.get(&w.1)).or_else(|| self.open.pin_net.get(&(self.symbol(c.a).id, c.a.pin)));
        if c.core.is_empty() { net().map_or(Core::Named(""), |n| Core::Net(*n)) } else { Core::Named(&c.core) }
    }

    /// The connection is a protective conductor, by its potential or, where that has the name of its circuit
    /// (`PE-F2`), by the connection points at both ends.
    fn on_earth(&self, c: &Connection) -> bool {
        crate::potentials::is_protective(self.prj, &c.net) || [c.a, c.b].into_iter().all(|p| point_name(self.symbol(p), p.pin).eq_ignore_ascii_case("PE"))
    }

    fn symbol(&self, p: PinRef) -> &'a SymbolInst {
        &self.prj.pages[p.page].symbols[p.sym]
    }

    /// The current comes from this side: a potential, or the load side of a protective device, a contactor or a
    /// switch, with the rated current of the protective device in front of it, over what else is between them.
    fn fed_from(&self, from: PinRef, cut: &Cut, c: &Connection) -> Option<Feed> {
        let own = c.wires.first().and_then(|w| self.open.wire_net.get(&w.1));
        let (mut found, mut bare): (Option<Feed>, bool) = (None, false);
        let mut seen = HashSet::new();
        let mut todo = vec![from];
        while let Some(p) = todo.pop() {
            if !seen.insert(p) {
                continue;
            }
            let s = self.symbol(p);
            #[cfg(test)]
            step(1);
            let protective = is_protective(self.prj, s) && !isolates_only(self.prj, &s.tag);
            let partner = through_partner(self.prj, s, p.pin);
            let through = passes_current(self.prj, s) || protective || conductor_partner(self.prj, s, p.pin).is_some();
            let neutral = through && neutral_pole(s, p.pin);
            let line = on_line_side(s, p.pin, self.turned);
            // The outgoing neutral pole has no number: `N'`.
            let out = through && (line == Some(false) || (neutral && s.pins[p.pin].trim().ends_with('\'')));
            // On the net of the cable itself the wires tell the side ([`Search::drawn_side`]).
            let net = self.open.pin_net.get(&(s.id, p.pin)).filter(|n| Some(*n) != own);
            let supplied = net.is_some_and(|n| self.supplied.contains(n));
            if supplied || out {
                let known = supplied || neutral || self.turned.knows(s);
                let feed = found.get_or_insert(Feed { rated: None, neutral, known, protected: false });
                feed.known |= known;
                if out && protective {
                    feed.protected = true;
                    match protective_current(self.prj, &s.tag) {
                        Some(rated) => feed.rated = Some(feed.rated.map_or(rated, |x| x.max(rated))),
                        None => bare = true,
                    }
                    continue;
                }
                bare |= supplied || partner.is_none();
                if supplied {
                    continue;
                }
                todo.extend(partner.map(|pin| PinRef { pin, ..p }));
            }
            self.joints(p, cut, &mut todo);
            if crate::ratings::is_contact(self.prj, s) {
                todo.extend(beyond(self.prj, s, p));
            } else if through && line.is_none() && !neutral {
                todo.extend(partner.map(|pin| PinRef { pin, ..p }));
            }
        }
        // One way without a protective device limits nothing.
        found.map(|f| Feed { rated: f.rated.filter(|_| !bare), ..f })
    }

    /// The symbol of a phase or a plus, a cross-reference to one, or the output of a power supply: the current comes
    /// from there.
    fn feeds(&self, p: PinRef) -> bool {
        use crate::model::potentials::PotentialKind::{DcPlus, L};
        let s = self.symbol(p);
        let func = self.prj.symbol(&s.sym).map(|d| s.func(&d));
        (matches!(func, Some(Func::Potential | Func::Interruption)) && matches!(crate::potentials::net_kind(self.prj, &s.label), L | DcPlus)) || supply_output(self.prj, s, p.pin)
    }

    /// The end of the connection on whose side of its wires the potential that feeds it is drawn.
    fn drawn_side(&self, c: &Connection) -> Option<PinRef> {
        let net = *self.open.wire_net.get(&c.wires.first()?.1).filter(|n| self.supplied.contains(n))?;
        let wire = c.wires.iter().find(|w| self.prj.pages[w.0].wires.iter().any(|x| x.id == w.1 && x.cable == c.cable)).or(c.wires.first())?;
        // The other pages are joined with this one by the names of potentials, which are on it too; only at an
        // interruption point of another name the net goes on there.
        let by_page = self.by_page.get_or_init(|| self.nets_by_page());
        let (mut pages, mut todo, mut net_here) = (BTreeSet::new(), vec![wire.0], Net::default());
        while let Some(page) = todo.pop() {
            let Some(part) = by_page.nets.get(&(net, page)).filter(|_| pages.insert(page)) else { continue };
            net_here.pins.extend(&part.pins);
            net_here.wires.extend(&part.wires);
            todo.extend(part.pins.iter().filter_map(|p| by_page.links.get(&self.link(*p)?)).flatten());
        }
        // A terminal drawn a second time may be fed there: the netlist does not join the two.
        if net_here.pins.iter().any(|p| !self.again(*p).is_empty()) {
            return None;
        }
        let net = &net_here;
        #[cfg(test)]
        step(net.pins.len() * net.wires.len());
        crate::wirenum::cut(self.prj, net, *wire)?.into_iter().flat_map(|(a, b)| [(a.clone(), b.clone()), (b, a)]).find_map(|(feeding, fed)| {
            let end = [c.a, c.b].into_iter().find(|p| feeding.contains(p) && !fed.contains(p))?;
            (feeding.iter().any(|p| self.feeds(*p)) && !fed.iter().any(|p| self.feeds(*p))).then_some(end)
        })
    }

    /// The point is on the minus of a power supply, which joins the loads of all its circuits.
    fn on_minus(&self, p: PinRef) -> bool {
        self.nl.pin_net.get(&(self.symbol(p).id, p.pin)).is_some_and(|n| self.minus.contains(n))
    }

    /// The part of each net with a potential on each page, and what else joins the pages.
    fn nets_by_page(&self) -> ByPage<'a> {
        let mut nets: HashMap<(usize, usize), Net> = HashMap::new();
        for &n in &self.supplied {
            self.open.nets[n].pins.iter().for_each(|p| nets.entry((n, p.page)).or_default().pins.push(*p));
            self.open.nets[n].wires.iter().for_each(|w| nets.entry((n, w.0)).or_default().wires.push(*w));
        }
        let mut links: HashMap<&'a str, BTreeSet<usize>> = HashMap::new();
        for p in self.supplied.iter().flat_map(|&n| &self.open.nets[n].pins) {
            if let Some(link) = self.link(*p) {
                links.entry(link).or_default().insert(p.page);
            }
        }
        links.retain(|_, pages| pages.len() > 1);
        ByPage { nets, links }
    }

    /// The name of an interruption point but a cross-reference to a potential.
    fn link(&self, p: PinRef) -> Option<&'a str> {
        let s = self.symbol(p);
        let interruption = !self.feeds(p) && self.prj.symbol(&s.sym).is_some_and(|d| s.func(&d).is_interruption());
        interruption.then(|| s.label.trim())
    }

    /// The other drawings of a terminal, a plug pin or a device connection point: one point, which the netlist does not
    /// join.
    fn again(&self, p: PinRef) -> &[PinRef] {
        let again = self.again.get_or_init(|| {
            let mates = crate::model::plugs::coupled(self.prj);
            let mut all: HashMap<(&str, &str, usize), Vec<PinRef>> = HashMap::new();
            for (page, pg) in self.prj.pages.iter().enumerate().filter(|(_, pg)| self.prj.analysed(pg)) {
                for (sym, s) in pg.symbols.iter().enumerate().filter(|(_, s)| !s.tag.is_empty()) {
                    match self.prj.symbol(&s.sym).map(|d| s.func(&d)) {
                        Some(Func::Terminal | Func::Connection) => (0..s.pins.len()).filter(|&pin| !point_name(s, pin).is_empty()).for_each(|pin| all.entry((s.tag.as_str(), point_name(s, pin), pin)).or_default().push(PinRef { page, sym, pin })),
                        // The male and the female pin of a designation mate, those of coupled plugs too, as in the netlist.
                        Some(Func::Plug(_)) if !s.pins.is_empty() => {
                            let tag = mates.iter().find(|(_, b)| *b == s.tag).map_or(s.tag.as_str(), |(a, _)| a);
                            all.entry((tag, s.label.as_str(), usize::MAX)).or_default().push(PinRef { page, sym, pin: 0 });
                        }
                        _ => {}
                    }
                }
            }
            // The protective devices in front of each net, where a terminal is drawn several times at all.
            let mut behind: HashMap<usize, BTreeSet<u64>> = HashMap::new();
            let any = all.iter().any(|((_, _, pin), on)| *pin != usize::MAX && on.len() > 1);
            for (page, pg) in self.prj.pages.iter().enumerate().filter(|(_, pg)| any && self.prj.analysed(pg)) {
                for (sym, s) in pg.symbols.iter().enumerate().filter(|(_, s)| is_protective(self.prj, s)) {
                    protected_nets(self.prj, self.nl, page, sym, self.turned).into_iter().for_each(|n| _ = behind.entry(n).or_default().insert(s.id));
                }
            }
            let one = |on: &Vec<PinRef>, plug: bool| plug || !self.sources().fed_apart(on, &behind);
            // Drawings of a terminal that are each fed by themselves are terminals of separate circuits with one label.
            let (kept, apart): (Vec<_>, Vec<_>) = all.into_iter().filter(|(_, on)| on.len() > 1).partition(|((_, _, pin), on)| one(on, *pin == usize::MAX));
            _ = self.apart.set(apart.into_iter().flat_map(|(_, on)| on.clone().into_iter().map(move |p| (p, on.iter().copied().filter(|q| *q != p).collect::<Vec<_>>()))).collect());
            let kept = kept.into_iter().map(|x| x.1);
            kept.flat_map(|on| on.clone().into_iter().map(move |p| (p, on.iter().copied().filter(|q| *q != p).collect()))).collect()
        });
        again.get(&p).map_or(&[], |on: &Vec<PinRef>| on)
    }

    /// The points joined with `p` by connections not in `cut`, in a terminal and as another drawing of it.
    fn joints(&self, p: PinRef, cut: &Cut, todo: &mut Vec<PinRef>) {
        if self.on_minus(p) {
            return;
        }
        todo.extend(self.again(p));
        todo.extend(self.joined.next(p).iter().copied().filter(|q| !cut.contains(&(p, *q))));
        todo.extend(self.joined.taps(p, |of| cut.contains(&of)));
        todo.extend(self.joined.pieces(p));
        let s = self.symbol(p);
        if self.prj.symbol(&s.sym).is_some_and(|d| s.passes_on(&d)) {
            todo.extend(others(s, p));
        }
    }

    /// What is joined with `from` over devices of every kind the current passes, whatever their feed side.
    fn flood(&self, from: PinRef, cut: &Cut) -> HashSet<PinRef> {
        let (mut seen, mut todo) = (HashSet::new(), vec![from]);
        while let Some(p) = todo.pop() {
            if !seen.insert(p) {
                continue;
            }
            #[cfg(test)]
            step(1);
            self.onward_points(self.symbol(p), p, cut, &mut todo);
        }
        seen
    }

    /// The points the point `p` of the symbol `s` is joined with, over a device the current passes too.
    fn onward_points(&self, s: &SymbolInst, p: PinRef, cut: &Cut, todo: &mut Vec<PinRef>) {
        self.joints(p, cut, todo);
        if crate::ratings::is_contact(self.prj, s) {
            todo.extend(beyond(self.prj, s, p));
        } else if passes_current(self.prj, s) || is_protective(self.prj, s) || conductor_partner(self.prj, s, p.pin).is_some() {
            todo.extend(through_partner(self.prj, s, p.pin).map(|pin| PinRef { pin, ..p }));
        }
    }

    /// The loads from one end of a cable on. Devices that feed each other are walked in rounds until nothing changes:
    /// what such a device feeds is not known yet when it is met behind itself, and nothing behind it may be left out.
    fn walk(&self, from: Start<'a, '_>) -> (Found<'a>, bool) {
        self.last.borrow_mut().clear();
        self.outlets.borrow_mut().clear();
        let first: Vec<PinRef> = [from.at].into_iter().chain(self.joined.tapped(from.at, from.other)).collect();
        for _ in 0..ROUNDS {
            self.fed.borrow_mut().clear();
            self.ring.set(false);
            let found = self.walk_on(Start { cut: from.cut, ..from }, first.clone(), HashSet::new());
            if !self.ring.get() || *self.fed.borrow() == *self.last.borrow() {
                return found;
            }
            self.last.swap(&self.fed);
        }
        // Not settled: told as not judged, never as enough.
        let (mut found, neutral) = self.walk_on(Start { cut: from.cut, ..from }, first.clone(), HashSet::new());
        found.open.insert((Open::Behind, from.tag));
        (found, neutral)
    }

    /// What the device `tag` feeds by the round before, if its outputs are followed right now.
    fn met_again(&self, tag: &str) -> Option<Found<'a>> {
        let entry = self.within.borrow().iter().find(|w| w.0 == tag)?.1;
        self.ring.set(true);
        Some(self.last.borrow().get(&entry).cloned().unwrap_or_default())
    }

    /// The walk from the points `first` without those `seen`.
    fn walk_on(&self, from: Start<'a, '_>, first: Vec<PinRef>, mut seen: HashSet<PinRef>) -> (Found<'a>, bool) {
        let (mut out, mut neutral) = (Found::default(), false);
        // The terminals another drawing of which is fed apart: what hangs there is not followed.
        let mut apart: BTreeSet<&'a str> = BTreeSet::new();
        let mut others: Vec<PinRef> = Vec::new();
        let mut todo: Vec<(PinRef, &'a str)> = first.into_iter().map(|p| (p, from.tag)).collect();
        let (mut cables, mut boxes, mut next): (Vec<&str>, Vec<&str>, Vec<PinRef>) = (vec![from.tag], Vec::new(), Vec::new());
        // What the other end of the cable is joined with: a device no potential feeds with an end there is another
        // way to the source, not one to a load.
        let before = OnceCell::new();
        while let Some((p, by)) = todo.pop() {
            if !seen.insert(p) {
                continue;
            }
            #[cfg(test)]
            step(1);
            let s = self.symbol(p);
            if is_box(self.prj, s) {
                let known = cables.len();
                if !boxes.contains(&s.tag.as_str()) && !self.junction_box(&s.tag, by, &mut cables, &mut todo) {
                    out.open.insert((Open::Behind, &s.tag));
                }
                // The cables that start there: their data tell the direction.
                out.crossed.extend(cables[known..].iter().flat_map(|t| self.conns(t)).flat_map(|c| [(c.a, c.b), (c.b, c.a)]));
                boxes.push(&s.tag);
                continue;
            }
            self.joints(p, from.cut, &mut next);
            out.crossed.extend(next.iter().map(|q| (p, *q)).filter(|(p, q)| self.cabled.contains(&(*p, *q)) && !seen.contains(q)));
            if let Some(on) = self.apart.get().and_then(|a| a.get(&p)).filter(|_| !self.aside.get()) {
                apart.insert(&s.tag);
                others.extend(on);
            }
            let end = self.judge(s, p, by, &from, &|q| before.get_or_init(|| self.flood(from.other, from.cut)).contains(&q), &mut next);
            todo.extend(next.drain(..).map(|q| (q, by)));
            if let Some(motor) = self.behind_starter(s, p, &from).filter(|_| !matches!(end, End::Passed | End::Nothing)) {
                out.take(motor);
                continue;
            }
            match end {
                End::Passed => {}
                End::Nothing => out.signals = true,
                End::Load(d) => {
                    neutral |= neutral_pin(s, p.pin);
                    out.open.extend(d.above.map(|why| (why, d.tag)));
                    out.take(self.with_onward(s, p, d, &from));
                }
                End::Limit(d) => {
                    out.open.insert((Open::Behind, d.tag));
                    add(&mut out.limits, vec![d]);
                }
                End::Open(why) => {
                    neutral |= neutral_pin(s, p.pin);
                    out.open.insert((if s.tag.is_empty() { Open::Unrated } else { why }, &s.tag));
                }
            }
        }
        if out.is_empty() {
            out.open.extend(apart.into_iter().map(|tag| (Open::Behind, tag)));
        } else if !apart.is_empty() {
            // The label does not tell whether they are one terminal: the cable has to be enough for both.
            self.aside.set(true);
            let there = self.walk_on(Start { cut: from.cut, ..from }, others, seen).0;
            self.aside.set(false);
            if !there.is_empty() {
                out.unclear |= !there.open.is_empty();
                add(&mut out.elsewhere, there.draws);
                out.apart.extend(apart);
            }
        }
        (out, neutral)
    }

    /// The draw `own` of the device of the symbol `s` entered at `p`, with what the device feeds itself.
    fn with_onward(&self, s: &'a SymbolInst, p: PinRef, own: Draw<'a>, from: &Start<'a, '_>) -> Found<'a> {
        let drawn_as_points = self.prj.symbol(&s.sym).is_some_and(|d| matches!(s.func(&d), Func::Terminal | Func::Plug(_) | Func::Connection));
        let kind = if drawn_as_points { self.inlet(s, true) } else { kind_of(self.prj, s) }.unwrap_or(FnKind::Generic);
        let alone = |own: Draw<'a>| Found { draws: vec![own], ..Default::default() };
        if neutral_pin(s, p.pin) {
            return alone(own);
        }
        if let Some(known) = self.met_again(&s.tag) {
            let mut out = alone(own);
            out.take(known);
            return out;
        }
        match Onward::of(kind) {
            Onward::Ends => alone(own),
            // The motor behind it is not known ([`Self::behind_starter`]): what it can carry at most is no load.
            Onward::Series => alone(Draw { bound: true, ..own }),
            Onward::Feeds => {
                let mut out = alone(own);
                let entry = (p, from.at, from.other, self.aside.get());
                if let Some(known) = self.fed.borrow().get(&entry) {
                    out.take(known.clone());
                    return out;
                }
                self.within.borrow_mut().push((&s.tag, entry));
                let known = self.outlets.borrow().get(&entry).cloned();
                let (outlets, second_supply) = known.unwrap_or_else(|| {
                    let found = self.find_outlets(s, p, from);
                    self.outlets.borrow_mut().insert(entry, found.clone());
                    found
                });
                let mut fed = Found::default();
                outlets.into_iter().for_each(|q| fed.take(self.behind_point(q, p, from)));
                self.within.borrow_mut().pop();
                if second_supply && !fed.is_empty() {
                    // Which of the supplies its loads draw from is not told.
                    fed = Found { open: [(Open::Behind, s.tag.as_str())].into(), ..Default::default() };
                }
                self.fed.borrow_mut().insert(entry, fed.clone());
                out.take(fed);
                out
            }
        }
    }

    /// The outputs of the device of the symbol `s` entered at `p` that lead to loads, and whether another supply reaches it.
    fn find_outlets(&self, s: &SymbolInst, p: PinRef, from: &Start) -> (Vec<PinRef>, bool) {
        let (mut outlets, mut second_supply) = (Vec::new(), false);
        let points = self.outputs(&s.tag);
        let card = points.iter().chain([&p]).any(|q| self.is_card(self.symbol(*q)));
        let connected = |q: PinRef| self.nl.pin_net.get(&(self.symbol(q).id, q.pin)).map(|&n| &self.nl.nets[n]).is_some_and(|n| !n.wires.is_empty());
        for q in points.into_iter().filter(|q| *q != p) {
            let t = self.symbol(q);
            let supply = card && connected(q) && supplies(point_name(t, q.pin).trim_start_matches(|c: char| c.is_ascii_digit()));
            match self.joint(q, p, from) {
                Joint::Same => {}
                // An input of a card with its sensor, or a supply beside the one over this cable.
                Joint::Supply => second_supply |= supply || !card,
                // What feeds this supply is not told.
                Joint::Free if supply => second_supply = true,
                Joint::Free => outlets.push(q),
            }
        }
        (outlets, second_supply)
    }

    /// The known loads behind a soft starter entered at `p`: their current flows through it, its rating is only a limit.
    fn behind_starter(&self, s: &'a SymbolInst, p: PinRef, from: &Start<'a, '_>) -> Option<Found<'a>> {
        // After the NFPA its conductors are not checked yet: it stays the load ([`nfpa::unchecked`]).
        if self.us.is_some() || kind_of(self.prj, s) != Some(FnKind::SoftStarter) {
            return None;
        }
        if let Some(known) = self.met_again(&s.tag) {
            return (!known.is_empty()).then_some(known);
        }
        let pin = through_partner(self.prj, s, p.pin)?;
        let entry = (p, from.at, from.other, self.aside.get());
        if let Some(known) = self.fed.borrow().get(&entry) {
            return (!known.is_empty()).then(|| known.clone());
        }
        self.within.borrow_mut().push((&s.tag, entry));
        let behind = self.behind_point(PinRef { pin, ..p }, p, from);
        self.within.borrow_mut().pop();
        let behind = Some(behind).filter(|b| !b.draws.is_empty() && b.open.is_empty());
        self.fed.borrow_mut().insert(entry, behind.clone().unwrap_or_default());
        behind
    }

    /// The symbol is that of a PLC card or a point of one.
    fn is_card(&self, s: &SymbolInst) -> bool {
        self.prj.origin_symbol(&s.sym).starts_with("plcbox") || matches!(kind_of(self.prj, s), Some(FnKind::PlcInput | FnKind::PlcAnalogInput | FnKind::PlcOutput | FnKind::PlcAnalogOutput))
    }

    /// The connection points of a device, over all its symbols, at which it may feed a load or take a second supply:
    /// none of its contacts, coils and inputs, no return and no protective conductor.
    fn outputs(&self, tag: &str) -> Vec<PinRef> {
        let places = self.places.get_or_init(|| {
            let mut places: HashMap<&'a str, Vec<(usize, usize)>> = HashMap::new();
            for (page, p) in self.prj.pages.iter().enumerate().filter(|(_, p)| self.prj.analysed(p)) {
                p.symbols.iter().enumerate().filter(|(_, s)| !s.tag.is_empty() && !s.is_placement()).for_each(|(sym, s)| places.entry(&s.tag).or_default().push((page, sym)));
            }
            places
        });
        let mut out = Vec::new();
        for &(page, sym) in places.get(tag).into_iter().flatten() {
            let s = &self.prj.pages[page].symbols[sym];
            let points = match self.prj.symbol(&s.sym).map(|d| s.func(&d)) {
                Some(Func::Terminal | Func::Plug(_) | Func::Connection) => true,
                Some(Func::Main { .. } | Func::Auxiliary | Func::Plc) => matches!(kind_of(self.prj, s), None | Some(FnKind::Generic | FnKind::PlcOutput | FnKind::PlcAnalogOutput)),
                Some(Func::Aux(_) | Func::Splice | Func::Junction | Func::Interruption | Func::Potential | Func::Graphic | Func::Overview) | None => false,
            };
            let input = |pin: usize| self.prj.origin_symbol(&s.sym) == "plcbox_di8" && s.pins[pin].trim().parse::<u32>().is_ok();
            let returning = |pin: usize| neutral_pin(s, pin) || point_name(s, pin).eq_ignore_ascii_case("PE") || self.returns(PinRef { page, sym, pin });
            out.extend((0..s.pins.len()).filter(|&pin| points && !input(pin) && !returning(pin)).map(|pin| PinRef { page, sym, pin }));
        }
        out
    }

    /// What the point `q` of a device is joined with, over contacts and whatever else passes the current; `p` is the
    /// point the current enters the device at. It ends at the first source.
    fn joint(&self, q: PinRef, p: PinRef, from: &Start) -> Joint {
        let net = |p: PinRef| self.open.pin_net.get(&(self.symbol(p).id, p.pin));
        if net(q).is_some() && net(q) == net(p) {
            return Joint::Same;
        }
        let (mut seen, mut todo) = (HashSet::new(), vec![q]);
        let mut supply = false;
        while let Some(at) = todo.pop() {
            if at == p {
                return Joint::Same;
            }
            if !seen.insert(at) {
                continue;
            }
            let s = self.symbol(at);
            #[cfg(test)]
            step(1);
            // Back at the end of the cable: over the same core, whose net may name the potential at its other end.
            if at == from.at {
                return Joint::Same;
            }
            if at == from.other || net(at).filter(|n| Some(*n) != net(from.at)).is_some_and(|n| self.supplied.contains(n)) {
                // The points found already may still lead to `p`; none behind the source does.
                supply = true;
                continue;
            }
            self.onward_points(s, at, from.cut, &mut todo);
        }
        if supply { Joint::Supply } else { Joint::Free }
    }

    /// The loads behind the output `q` of a device the current enters at `p`.
    fn behind_point(&self, q: PinRef, p: PinRef, from: &Start<'a, '_>) -> Found<'a> {
        let mut first = Vec::new();
        self.joints(q, from.cut, &mut first);
        self.walk_on(Start { at: q, other: p, cut: from.cut, tag: from.tag, core: from.core, fed: true }, first, HashSet::from([q])).0
    }

    /// A junction box is no load (its rating is that of its terminals): a cable ending at it carries the loads
    /// of the cables starting there, as far as the cables know their source and target (`place_installation`). Which
    /// core leads to them is not told: they count on each. Returns whether it is known which cables start there.
    fn junction_box(&self, tag: &str, by: &str, cables: &mut Vec<&'a str>, todo: &mut Vec<(PinRef, &'a str)>) -> bool {
        let end = |cable: &str, key: &str| self.defined.get(cable).and_then(|c| c.own(self.prj, key)).is_some_and(|t| t.as_ref() == tag);
        if tag.is_empty() || !end(by, "cable.target") {
            // The cable starts there: that is where it is fed.
            return !tag.is_empty() && end(by, "cable.source");
        }
        let mut known = true;
        for &t in self.boxes.get(tag).into_iter().flatten() {
            if cables.contains(&t) || end(t, "cable.target") {
                continue;
            }
            if !end(t, "cable.source") {
                known = false;
                continue;
            }
            cables.push(t);
            todo.extend(self.conns(t).iter().filter(|c| !self.on_earth(c)).flat_map(|c| [(c.a, t), (c.b, t)]));
        }
        known
    }

    /// What the connection point `p` of the symbol `s` is for the current that comes over the cable. `before`: a point
    /// is joined with the end the current comes from. The points it goes on at are added to `next`.
    fn judge(&self, s: &'a SymbolInst, p: PinRef, by: &'a str, from: &Start<'a, '_>, before: &dyn Fn(PinRef) -> bool, next: &mut Vec<PinRef>) -> End<'a> {
        let prj = self.prj;
        match prj.symbol(&s.sym).map(|d| s.func(&d)) {
            // Judged at its terminal, which [`Search::joints`] leads to.
            _ if s.is_piece() => return End::Passed,
            // Passed on by [`Search::joints`]; the netlist joins what a junction, an interruption point or a splice does.
            Some(Func::Junction | Func::Interruption | Func::Splice) => return End::Passed,
            Some(func @ (Func::Terminal | Func::Plug(_) | Func::Connection)) => match self.inlet(s, func == Func::Connection) {
                None => return End::Passed,
                Some(kind) => {
                    let name = point_name(s, p.pin);
                    return match (supplies(name) || neutral_pin(s, p.pin) || name.is_empty(), from.fed) {
                        (true, _) => self.load(s, p.pin, kind, by, from),
                        // Another point of it that the supply reaches: an input or an auxiliary supply.
                        (false, true) => End::Open(Open::Unstated),
                        // Not known which side feeds: a number does not tell what the point is for, `VE.Bus` or `PE` does.
                        (false, false) if name.chars().all(|c| c.is_ascii_digit()) && self.states_a_draw(&s.tag) => self.load(s, p.pin, kind, by, from),
                        (false, false) => End::Nothing,
                    };
                }
            },
            // Where the current comes from; a drawing without connection points of its own.
            Some(Func::Potential | Func::Graphic | Func::Overview) => return End::Nothing,
            Some(Func::Main { .. } | Func::Aux(_) | Func::Auxiliary | Func::Plc) => {}
            None => return End::Open(Open::Behind),
        }
        // The protective conductor of a device, on a PEN conductor too.
        if point_name(s, p.pin).eq_ignore_ascii_case("PE") && self.returns(p) {
            return End::Nothing;
        }
        let kind = kind_of(prj, s).unwrap_or(FnKind::Generic);
        let partner = through_partner(prj, s, p.pin).map(|pin| PinRef { pin, ..p });
        let protective = is_protective(prj, s) && !isolates_only(prj, &s.tag);
        // The current passes a contactor, an overload relay, a switch or a meter to the load behind it.
        if protective || passes_current(prj, s) || conductor_partner(prj, s, p.pin).is_some() {
            if neutral_pole(s, p.pin) {
                return End::Nothing;
            }
            let Some(q) = partner else { return End::Open(Open::Behind) };
            // Reached at its load side: another way to the source. Where no potential tells the side, only where that
            // way leads to where the current came from.
            let back = match self.turned.faces_supply(s, p.pin) {
                Some(faces) => !faces,
                None => on_line_side(s, p.pin, self.turned) == Some(false) && before(q),
            };
            if back {
                return End::Nothing;
            }
            if protective && !self.past.get() {
                return self.limit(s, p, by, from).map_or(End::Open(Open::Behind), End::Limit);
            }
            next.push(q);
            return End::Passed;
        }
        if crate::ratings::is_contact(prj, s) {
            next.extend(beyond(prj, s, p));
            // An electronic sensor takes its supply over the same conductors: three of them, or stated.
            let sensor = matches!(kind, FnKind::Sensor | FnKind::SensorNc) && s.pins.len() > 2;
            let stated = || device_parts(prj, &s.tag).iter().find_map(|p| Stated::parse(&p.voltage));
            let volts = if sensor { self.sources().of_load(s, p.pin, kind, stated(), false) } else { Err(Open::Voltage) };
            let current = crate::ratings::consumption_at(prj, &s.tag, None).or_else(|| volts.ok().and_then(|v| v.current(|u| crate::ratings::consumption_at(prj, &s.tag, Some(u)))));
            return match current.filter(|_| sensor) {
                Some(i) => {
                    let above = volts.err().filter(|why| matches!(why, Open::Above { .. } | Open::Supply { .. }));
                    End::Load(Draw { voltage: volts.ok().map(|v| v.at), above, ..self.draw(s, by, from, i, false) })
                }
                None if sensor => End::Open(Open::Unstated),
                None if s.pins.len() < 2 => End::Open(Open::Behind),
                None => End::Passed,
            };
        }
        // Reached at its output: another source, no load.
        if matches!(kind, FnKind::PowerSupply | FnKind::FrequencyConverter | FnKind::SoftStarter) && (supply_output(prj, s, p.pin) || supply_minus(prj, s, p.pin)) {
            return End::Nothing;
        }
        let key = prj.origin_symbol(&s.sym);
        let across = || others(s, p).any(|q| neutral_pin(s, q.pin) || self.returns(q));
        match kind {
            FnKind::MainContacts3 | FnKind::MainContacts4 | FnKind::MainContact | FnKind::Overload | FnKind::Disconnector3 | FnKind::Disconnector4 | FnKind::ResidualCurrent => End::Open(Open::Behind),
            FnKind::Breaker1 | FnKind::Breaker2 | FnKind::Breaker3 | FnKind::Breaker4 | FnKind::MotorProtection | FnKind::Fuse | FnKind::Fuse3 => End::Open(Open::Behind),
            FnKind::No | FnKind::Nc | FnKind::Changeover | FnKind::NoOnDelay | FnKind::NcOnDelay | FnKind::NoOffDelay | FnKind::NcOffDelay => End::Open(Open::Behind),
            FnKind::PushbuttonNo | FnKind::PushbuttonNc | FnKind::SwitchNo | FnKind::SwitchNc | FnKind::Sensor | FnKind::SensorNc => End::Open(Open::Behind),
            FnKind::Motor3 | FnKind::Motor1 | FnKind::Heater | FnKind::FrequencyConverter | FnKind::SoftStarter | FnKind::PowerSupply | FnKind::Transformer | FnKind::SocketOutlet => self.load(s, p.pin, kind, by, from),
            FnKind::MotorDc | FnKind::Valve | FnKind::Brake | FnKind::Actuator | FnKind::Signal | FnKind::Coil | FnKind::Transmitter => self.load(s, p.pin, kind, by, from),
            FnKind::Battery | FnKind::PvGenerator => self.load(s, p.pin, kind, by, from),
            // Of the fluid and process functions only what has a drive or a coil of its own is wired.
            FnKind::DirectionalValve | FnKind::Cylinder | FnKind::Pump | FnKind::FluidComponent => self.load(s, p.pin, kind, by, from),
            // An arrester conducts only an overvoltage; the current of a thermistor and of the secondary of a current
            // transformer comes from the device that measures.
            FnKind::SurgeProtection | FnKind::Thermistor | FnKind::CurrentTransformer => End::Nothing,
            // An input takes the signal of a sensor, some mA; an output is a source.
            FnKind::PlcInput | FnKind::PlcAnalogInput | FnKind::PlcOutput | FnKind::PlcAnalogOutput => End::Nothing,
            FnKind::Terminal | FnKind::PlugPin => End::Passed,
            FnKind::Meter if AMMETERS.contains(&key) => {
                next.extend(others(s, p));
                End::Passed
            }
            // Across the supply it measures the voltage.
            FnKind::Meter if across() => End::Nothing,
            FnKind::Meter => End::Open(Open::Behind),
            // The points of a card for its signals; at the others it is supplied.
            FnKind::Generic if key.starts_with("plcbox") && s.pins.get(p.pin).is_some_and(|x| x.trim().parse::<u32>().is_ok()) => End::Nothing,
            FnKind::Generic if key == "earth_electrode" || (SUPPRESSORS.contains(&key) && others(s, p).any(|q| self.returns(q))) => End::Nothing,
            FnKind::Generic if IN_SERIES.contains(&key) && s.pins.len() == 2 && !others(s, p).any(|q| self.returns(q)) => {
                next.extend(others(s, p));
                End::Passed
            }
            FnKind::Generic => self.load(s, p.pin, kind, by, from),
        }
    }

    /// A part of the device states a current, a power or a consumption.
    fn states_a_draw(&self, tag: &str) -> bool {
        device_parts(self.prj, tag).iter().any(|p| crate::ratings::stated_current(p).is_some() || !p.power.trim().is_empty() || p.tech_value("Current consumption").is_some())
    }

    /// The kind of load a device is that is drawn as its terminals, plug pins or connection points (`own`: as the
    /// latter, which are no connector). None for a connector, a terminal strip and what only switches or protects.
    fn inlet(&self, s: &SymbolInst, own: bool) -> Option<FnKind> {
        let load = |k: &FnKind| crate::ratings::draws_from_mains(*k) || crate::ratings::draws_control(*k) || matches!(k, FnKind::Battery | FnKind::PvGenerator);
        let other = |k: &FnKind| matches!(k, FnKind::Generic | FnKind::Meter | FnKind::Transmitter | FnKind::DirectionalValve | FnKind::Cylinder | FnKind::Pump | FnKind::FluidComponent);
        let parts = device_parts(self.prj, &s.tag);
        let kinds: Vec<FnKind> = parts.iter().flat_map(|p| p.functions.iter().map(|f| f.kind)).collect();
        if !own && kinds.iter().any(|k| matches!(k, FnKind::Terminal | FnKind::PlugPin)) {
            return None;
        }
        kinds.iter().find(|k| load(k)).or_else(|| kinds.iter().find(|k| other(k))).copied().or(own.then_some(FnKind::Generic))
    }

    /// The connection point is on a return conductor: the neutral, the minus, the protective conductor.
    fn returns(&self, p: PinRef) -> bool {
        use crate::model::potentials::PotentialKind::{DcMinus, Pe, N};
        self.on_minus(p) || self.nl.pin_net.get(&(self.symbol(p).id, p.pin)).map(|&n| &self.nl.nets[n]).is_some_and(|n| matches!(crate::potentials::net_kind(self.prj, crate::potentials::common_name(self.prj, n).unwrap_or(&n.name)), N | DcMinus | Pe))
    }

    /// The connections are on three phases.
    pub fn on_three_phases(&self, on: &[&Connection]) -> bool {
        let mains = self.mains.get_or_init(|| crate::electrical::mains(self.prj, self.nl));
        on.iter().filter_map(|c| mains.get(self.nl.pin_net.get(&(self.symbol(c.a).id, c.a.pin))?)).collect::<BTreeSet<_>>().len() >= 3
    }

    /// The phases a device is connected to: as the potentials tell, else three where three of its conductors are live.
    fn phases(&self, tag: &str) -> usize {
        let mains = self.mains.get_or_init(|| crate::electrical::mains(self.prj, self.nl));
        let mut live = BTreeSet::new();
        debug_assert!(crate::ratings::device_symbols_kept(self.prj), "every load goes through all symbols");
        for s in crate::ratings::placed_symbols(self.prj, tag) {
            for (i, pin) in s.pins.iter().enumerate() {
                let Some(&n) = self.nl.pin_net.get(&(s.id, i)) else { continue };
                let net = &self.nl.nets[n];
                let returning = neutral_pin(s, i) || pin.trim().eq_ignore_ascii_case("PE") || {
                    use crate::model::potentials::PotentialKind::{DcMinus, Pe, N};
                    matches!(crate::potentials::net_kind(self.prj, crate::potentials::common_name(self.prj, net).unwrap_or(&net.name)), N | DcMinus | Pe)
                };
                if !returning && (net.pins.len() > 1 || !net.wires.is_empty()) {
                    live.insert(n);
                }
            }
        }
        let known: BTreeSet<&String> = live.iter().filter_map(|n| mains.get(n)).collect();
        if known.is_empty() && live.len() == 3 { 3 } else { known.len() }
    }

    fn draw(&self, s: &'a SymbolInst, by: &'a str, from: &Start<'a, '_>, current: f32, bound: bool) -> Draw<'a> {
        Draw { tag: &s.tag, kind: kind_of(self.prj, s).unwrap_or(FnKind::Generic), motor: None, current, voltage: None, above: None, outlet: false, bound, source: false, limit: false, by, cores: BTreeSet::from([from.core]) }
    }

    /// The protective device of the symbol `s` with its rated current and the voltage at the point `p`.
    fn limit(&self, s: &'a SymbolInst, p: PinRef, by: &'a str, from: &Start<'a, '_>) -> Option<Draw<'a>> {
        let rated = rated_current(self.prj, &s.tag, Some(s)).filter(|_| !s.tag.is_empty())?;
        let kind = kind_of(self.prj, s).unwrap_or(FnKind::Generic);
        let across = self.sources().of_load(s, p.pin, kind, None, false).ok().map(|v| v.at);
        Some(Draw { limit: true, voltage: across.or_else(|| self.sources().to_return(s.id, p.pin)), ..self.draw(s, by, from, rated, false) })
    }

    /// What the device of the symbol `s` draws over the core and the cable `by` the walk is on.
    fn load(&self, s: &'a SymbolInst, pin: usize, kind: FnKind, by: &'a str, from: &Start<'a, '_>) -> End<'a> {
        let key = (s.id, pin, kind, from.fed);
        let known = self.loads.borrow().get(&key).cloned();
        let end = known.unwrap_or_else(|| {
            let end = self.find_load(s, pin, kind, by, from);
            self.loads.borrow_mut().insert(key, end.clone());
            end
        });
        match end {
            End::Load(d) => End::Load(Draw { by, cores: BTreeSet::from([from.core]), ..d }),
            end => end,
        }
    }

    /// What the device of the symbol `s` draws: as its data state it, else what it can carry at most.
    fn find_load(&self, s: &'a SymbolInst, pin: usize, kind: FnKind, by: &'a str, from: &Start<'a, '_>) -> End<'a> {
        let prj = self.prj;
        let mains = crate::ratings::draws_from_mains(kind);
        if s.tag.is_empty() {
            return End::Open(Open::Unrated);
        }
        // The parts providing the function at the cable (the motor operator on a
        // circuit breaker, not the breaker), all parts if none does.
        let parts = device_parts(prj, &s.tag);
        let provides = |p: &Part| kind != FnKind::Generic && p.functions.iter().any(|f| f.kind == kind);
        let any = parts.iter().any(|p| provides(p));
        let own = OwnRatings::of(prj, &s.tag, kind);
        // A device without parts by the ratings set for it.
        let bare = own.on(None).filter(|_| parts.is_empty());
        let chosen: Vec<Cow<Part>> = parts.into_iter().filter(|p| !any || provides(p)).filter_map(|p| own.on(Some(p))).chain(bare).collect();
        let phases = if crate::ratings::draws_control(kind) { 0 } else { self.phases(&s.tag) };
        let three = phases >= 3;
        // The voltage of a part with a coil may be that of its contacts.
        let contacts = kind == FnKind::Coil || chosen.iter().any(|p| p.functions.iter().any(|f| f.kind == FnKind::Coil));
        let coil = contacts || matches!(kind, FnKind::Valve | FnKind::Brake);
        // The rated current and the second voltage of a power supply are those of its output.
        let supply = matches!(kind, FnKind::PowerSupply | FnKind::Transformer);
        // Of one voltage alone it is not told that it is the input: `24 V DC` with `Input: 100 - 240 V AC` beside it.
        let input_of = |p: &Part| p.tech_value("Input").and_then(Stated::parse).or_else(|| p.voltage.split_once(" / ").and_then(|(input, _)| Stated::parse(input)));
        let of_part = |p: &Part| if supply { input_of(p) } else { Stated::parse(&p.voltage) };
        let stated = crate::ratings::coil_voltage(prj, &s.tag).filter(|_| coil).and_then(|v| Stated::parse(&v)).or_else(|| crate::ratings::own_voltage(prj, &s.tag).filter(|_| !contacts && !supply).map(Stated::One)).or_else(|| chosen.iter().filter(|p| !contacts || of_coil_alone(p)).find_map(|p| of_part(p)));
        let volts = self.sources().of_load(s, pin, kind, stated, three);
        // By the power set for the device; of a load that is a resistor or not known more closely also by that of its part.
        let by_power = own.power.is_some() || matches!(kind, FnKind::Heater | FnKind::Generic);
        let at = |f: &dyn Fn(f32) -> Option<f32>| volts.ok().and_then(|v| v.current(f));
        let of_power = |p: &Part| at(&|u| crate::ratings::current_of(p, kind, u, three)).filter(|_| by_power);
        let highest = chosen.iter().filter_map(|p| crate::ratings::stated_current(p).or_else(|| of_power(p))).reduce(f32::max);
        // A converter or a store on a side that is not known to be fed may be the source: it gives no more than its rating.
        let source = !from.fed && matches!(kind, FnKind::PowerSupply | FnKind::Transformer | FnKind::FrequencyConverter | FnKind::SoftStarter);
        // An inverter with the connection points of one side only: its rating is that of this side.
        let one_sided = |p: &Part| p.functions.iter().any(|f| f.kind == kind && !f.pins.is_empty() && f.pins.split_whitespace().all(|x| ["L", "L1", "L2", "L3", "N", "PE"].contains(&x)));
        let input = chosen.iter().filter(|p| supply && !source && !one_sided(p)).filter_map(|p| at(&|u| crate::ratings::input_current(p, kind, u, three).filter(|_| u > 60.0))).reduce(f32::max);
        // What a device of the control voltage draws, not what its contacts carry: a stated current, else by its power.
        let consumption = |u: Option<f32>| if mains { None } else { crate::ratings::draws_at(prj, &s.tag, kind, u).or_else(|| crate::ratings::consumption_at(prj, &s.tag, u)) };
        let drawn = consumption(None).or_else(|| at(&|u| consumption(Some(u))));
        let outlet = kind == FnKind::SocketOutlet;
        let motor = self.us.filter(|_| matches!(kind, FnKind::Motor3 | FnKind::Motor1)).map(|t| std::rc::Rc::new(nfpa::Motor::of(prj, t, &s.tag, kind, self.sources())));
        let of_table = motor.as_ref().and_then(|m| m.conductor);
        // Which current of its part holds is not known: not the highest of them.
        if of_table.is_none() && motor.as_ref().is_some_and(|m| m.unclear.is_some()) {
            return End::Open(Open::Unrated);
        }
        let (current, bound) = match (highest, of_table.or(drawn).or(input)) {
            (_, Some(i)) => (i, false),
            // A power is stated, but not the voltage it is at.
            (highest, None) if volts.is_err() && (consumption(Some(1.0)).is_some() || (highest.is_none() && by_power && chosen.iter().any(|p| crate::ratings::current_of(p, kind, 1.0, three).is_some()))) => {
                return End::Open(volts.err().unwrap_or(Open::Voltage));
            }
            (Some(i), None) => (i, !outlet && (supply || source || !mains)),
            (None, None) => return End::Open(if mains { Open::Unrated } else { Open::Unstated }),
        };
        // The rated current of a power supply is at its output, that at its input follows its voltage there.
        let above = volts.err().filter(|why| matches!(why, Open::Above { .. } | Open::Supply { .. }));
        let voltage = volts.ok().map(|v| v.at);
        End::Load(Draw { kind, motor, voltage, above, outlet, bound, source, ..self.draw(s, by, from, current, bound) })
    }

    /// The converter or soft starter that feeds the cable with the connections `on`.
    pub fn drive(&self, on: &[&'a Connection]) -> Option<(&'a str, FnKind)> {
        let nets = on.iter().flat_map(|c| [c.a, c.b]).filter_map(|p| self.nl.pin_net.get(&(self.symbol(p).id, p.pin)));
        let kinds = [FnKind::FrequencyConverter, FnKind::SoftStarter];
        nets.flat_map(|&n| self.sources().ends(n)).find_map(|tag| Some((tag, kinds.into_iter().find(|k| crate::ratings::drawn_as(self.prj, tag, *k))?)))
    }

    /// Where the nets get their voltage from.
    fn sources(&self) -> &Sources<'a> {
        self.sources.get_or_init(|| Sources::new(self.prj, self.nl, self.us.is_some()))
    }

    /// The voltage of the first potential on the cable `tag` that states one.
    pub fn potential(&self, tag: &str) -> Option<f32> {
        let of = self.cables.get(tag)?;
        *of.potential.get_or_init(|| of.conns.iter().find_map(|c| self.prj.potential(&c.net).and_then(|d| crate::units::voltage_size(&d.voltage))))
    }

    /// The connections of the cable `tag`.
    pub fn conns(&self, tag: &str) -> &[&'a Connection] {
        let on: &[&'a Connection] = self.cables.get(tag).map_or(&[], |of| &of.conns);
        #[cfg(test)]
        step(on.len());
        on
    }

    /// How many cores of the cable `tag` are connected, the protective conductor left out.
    pub fn live_cores(&self, tag: &str) -> usize {
        let count = |of: &OfCable<'a>| of.conns.iter().filter(|c| !self.on_earth(c)).map(|c| self.core(c)).collect::<BTreeSet<Core>>().len();
        self.cables.get(tag).map_or(0, |of| *of.cores.get_or_init(|| count(of)))
    }
}

/// The connection points the current goes on to in a contact: the numbered partner of a pole (1 → 2, 3 → 4), so that
/// the poles of a switch stay apart. All others for a changeover contact, a sensor (its numbers name no poles) and
/// where the designations tell none.
pub(super) fn beyond(prj: &Project, s: &SymbolInst, p: PinRef) -> Vec<PinRef> {
    let changeover = prj.symbol(&s.sym).is_some_and(|d| s.func(&d) == Func::Aux(ContactKind::Changeover));
    let joined = changeover || matches!(kind_of(prj, s), Some(FnKind::Changeover | FnKind::Sensor | FnKind::SensorNc));
    match partner_pin(prj, s, p.pin).filter(|_| !joined && s.pins.len() > 2) {
        Some(pin) => vec![PinRef { pin, ..p }],
        None => others(s, p).collect(),
    }
}

/// The voltage of a contactor that cannot be that of its contacts: main contacts are not made for 24 V.
fn of_coil_alone(p: &Part) -> bool {
    let main = |k: FnKind| matches!(k, FnKind::MainContact | FnKind::MainContacts3 | FnKind::MainContacts4);
    p.functions.iter().any(|f| main(f.kind)) && crate::units::voltage_size(&p.voltage).is_some_and(|u| [12.0, 24.0, 48.0].contains(&u))
}

/// The other connection points of the symbol of `p`.
fn others(s: &SymbolInst, p: PinRef) -> impl Iterator<Item = PinRef> {
    (0..s.pins.len()).filter(move |i| *i != p.pin).map(move |pin| PinRef { pin, ..p })
}

#[cfg(test)]
mod tests;
