//! Overload protection of motor circuits: what the relays and motor protection switches are set to,
//! the wires that rely on a relay and the motors behind each.

use super::*;

/// A device is set to the rated current of the motor behind it; up to this many times it is rounding.
const ROUNDING: f32 = 1.05;

/// Above this many times the current of its motors a device is taken not to protect them. A limit of
/// our own, not a value of a standard.
pub const SET_TOO_HIGH: f32 = 1.2;

/// The rated current, A, of the motor `tag`: the one set for the device, else that of its parts. One that
/// would only be computed from a power set for the device is not known here: a relay is set to the nameplate.
pub(super) fn motor_current(prj: &Project, tag: &str, kind: FnKind) -> Option<f32> {
    let own = OwnRatings::of(prj, tag, kind);
    let of_parts = || device_parts(prj, tag).iter().filter_map(|p| crate::ratings::stated_current(p)).reduce(f32::max);
    own.current.or_else(|| of_parts().filter(|_| own.power.is_none()))
}

/// The lowest and the highest current, A, the overload protection of the device `tag` can be set to: one value where
/// it is set by hand, else the setting range of its parts ([`crate::ratings::settle`]).
pub fn overload_setting(prj: &Project, tag: &str) -> Option<(f32, f32)> {
    let set = hand_set(prj, tag);
    let parts = overload_parts(prj, tag);
    if parts.is_empty() {
        return set.map(|s| (s, s));
    }
    let mut out: Option<(f32, f32)> = None;
    for p in parts.iter().filter(|p| !p.current.trim().is_empty() || set.is_some()) {
        let (low, high) = settle(p, FnKind::Overload, set).0?;
        out = Some(out.map_or((low, high), |x| (x.0.min(low), x.1.max(high))));
    }
    out
}

fn overload_parts<'a>(prj: &'a Project, tag: &str) -> Vec<Cow<'a, Part>> {
    let overload = |p: &Part| p.functions.is_empty() || p.functions.iter().any(|f| matches!(f.kind, FnKind::Overload | FnKind::MotorProtection));
    device_parts(prj, tag).into_iter().filter(|p| overload(p)).collect()
}

/// An overload relay or a motor protection switch and the motors it protects.
#[derive(Clone, Debug, PartialEq)]
pub struct MotorOverload {
    pub device: String,
    /// Page and id of its symbol.
    pub target: (usize, u64),
    /// An overload relay; else a motor protection switch.
    pub relay: bool,
    /// [`overload_setting`].
    pub setting: Option<(f32, f32)>,
    /// It is set by hand: `setting` is that value.
    pub set: bool,
    /// Its part states one current only, which may be the top of its setting range.
    pub top_only: bool,
    /// The motors behind it whose windings it is in, between the contactors of a star-delta starter and one end of
    /// the windings: it carries their current divided by √3 there.
    pub in_windings: Vec<String>,
    /// Those of which the drawing does not tell whether it is in the windings.
    pub unplaced: Vec<String>,
    /// The motors behind it with their rated current: of the device where the project states it, else of its parts.
    pub motors: Vec<(String, Option<f32>)>,
}

impl MotorOverload {
    /// The current of the motors behind it together, as it carries it (`None`: that of one is missing, or whether
    /// it is in its windings is not known).
    pub fn current(&self) -> Option<f32> {
        if !self.unplaced.is_empty() {
            return None;
        }
        let of = |(motor, i): &(String, Option<f32>)| i.map(|i| if self.in_windings.contains(motor) { (i / 3f32.sqrt() * 100.0).round() / 100.0 } else { i });
        self.motors.iter().map(of).sum()
    }

    /// It can be set as low as the current of its motors (`None`: no data).
    pub fn suits(&self) -> Option<bool> {
        self.not_above(ROUNDING)
    }

    /// It is not set far above the current of its motors, [`SET_TOO_HIGH`] (`None`: no data).
    pub fn protects(&self) -> Option<bool> {
        self.not_above(SET_TOO_HIGH)
    }

    fn not_above(&self, times: f32) -> Option<bool> {
        let fits = self.setting?.0 <= self.current()? * times + 0.01;
        (fits || !self.top_only).then_some(fits)
    }

    /// It can be set as high as the current of its motors, else it trips before their rated load (`None`: no data).
    pub fn reaches(&self) -> Option<bool> {
        Some(self.setting?.1 * ROUNDING + 0.01 >= self.current()?)
    }
}

/// What the walk behind an overload device finds beside the motors it can name.
#[derive(Default)]
struct Behind {
    /// A motor without a designation.
    unnamed: bool,
    /// A soft starter or a frequency converter: the motor behind it is not followed.
    drive: Option<String>,
    /// Another load of the mains, or another overload device that protects the motor.
    other: bool,
}

/// The overload protection of every motor circuit: the device nearest to the motors, over the
/// contactors between them.
pub fn motor_overloads(prj: &Project, nl: &Netlist) -> Vec<MotorOverload> {
    walk(prj, nl).into_iter().map(|o| o.0).filter(|o| !o.motors.is_empty()).collect()
}

/// [`motor_overloads`] with the devices behind which no motor is found, and what is there instead.
fn walk(prj: &Project, nl: &Netlist) -> Vec<(MotorOverload, Behind)> {
    let _kept = keep_symbols(prj);
    let turned = fed_at_even(prj, nl);
    let mut out: Vec<(MotorOverload, BTreeSet<usize>)> = Vec::new();
    let mut places: HashMap<&str, usize> = HashMap::new();
    for (pi, si, s) in devices(prj, &[FnKind::Overload, FnKind::MotorProtection]) {
        let nets = protected_nets(prj, nl, pi, si, &turned);
        match places.get(s.tag.as_str()) {
            Some(&i) => out[i].1.extend(nets),
            None => {
                let relay = kind_of(prj, s) == Some(FnKind::Overload);
                let set = hand_set(prj, &s.tag).is_some();
                let single = |p: &Cow<Part>| settle(p, FnKind::Overload, None).0.is_some_and(|(low, high)| low == high);
                let top_only = !set && overload_parts(prj, &s.tag).iter().any(single);
                let setting = overload_setting(prj, &s.tag);
                places.insert(&s.tag, out.len());
                out.push((MotorOverload { device: s.tag.clone(), target: (pi, s.id), relay, setting, set, top_only, in_windings: Vec::new(), unplaced: Vec::new(), motors: Vec::new() }, nets));
            }
        }
    }
    let relays: BTreeSet<usize> = out.iter().filter(|o| o.0.relay).flat_map(|o| o.1.iter().copied()).collect();
    let mut symbols: HashMap<&str, Vec<&SymbolInst>> = HashMap::new();
    for s in prj.pages.iter().filter(|p| prj.analysed(p)).flat_map(|p| &p.symbols) {
        symbols.entry(&s.tag).or_default().push(s);
    }
    let mut found = Vec::new();
    for (mut o, nets) in out {
        let mut behind = Behind::default();
        for &n in &nets {
            // Behind a switch with a relay after it the relay protects the motor.
            if !o.relay && relays.contains(&n) {
                behind.other = true;
                continue;
            }
            for p in &nl.nets[n].pins {
                let s = &prj.pages[p.page].symbols[p.sym];
                match kind_of(prj, s) {
                    Some(FnKind::Motor3 | FnKind::Motor1 | FnKind::MotorDc) if s.tag.is_empty() => behind.unnamed = true,
                    Some(kind @ (FnKind::Motor3 | FnKind::Motor1 | FnKind::MotorDc)) => {
                        if !o.motors.iter().any(|m| m.0 == s.tag) {
                            o.motors.push((s.tag.clone(), motor_current(prj, &s.tag, kind)));
                            match place_at(nl, symbols.get(s.tag.as_str()).map_or(&[], Vec::as_slice), &nets) {
                                Place::Line => {}
                                Place::Winding => o.in_windings.push(s.tag.clone()),
                                Place::Unknown => o.unplaced.push(s.tag.clone()),
                            }
                        }
                    }
                    Some(FnKind::SoftStarter | FnKind::FrequencyConverter) => behind.drive = Some(s.tag.clone()),
                    Some(kind) if crate::ratings::draws_from_mains(kind) => behind.other = true,
                    _ => {}
                }
            }
        }
        found.push((o, behind));
    }
    found
}

/// Where an overload device is in the circuit of a motor with both ends of its windings brought out.
enum Place {
    /// It carries the current of the line.
    Line,
    /// It carries that of a winding in delta, the current of the line divided by √3.
    Winding,
    Unknown,
}

/// The place of an overload device with the nets `nets` behind it at the motor with these `symbols`.
fn place_at(nl: &Netlist, symbols: &[&SymbolInst], nets: &BTreeSet<usize>) -> Place {
    let (mut drawn, mut ends) = (false, [BTreeSet::new(), BTreeSet::new()]);
    for s in symbols {
        #[cfg(test)]
        super::step(1);
        for (i, pin) in s.pins.iter().enumerate() {
            let end = match pin.trim() {
                "U1" | "V1" | "W1" => 0,
                "U2" | "V2" | "W2" => 1,
                _ => continue,
            };
            drawn |= end == 1;
            // A connection point nothing is connected to is a net of its own.
            ends[end].extend(nl.pin_net.get(&(s.id, i)).copied().filter(|&n| nl.nets[n].pins.len() > 1 || !nl.nets[n].wires.is_empty()));
        }
    }
    let inside = ends.each_ref().map(|e| e.iter().any(|n| nets.contains(n)));
    let other = &ends[usize::from(inside[0])];
    match inside {
        _ if !drawn => Place::Line,
        // Ahead of the contactors, or the ends joined in delta behind it.
        [true, true] => Place::Line,
        // The other ends in a star point, or not drawn (bridged in the terminal box of the motor, in star or in
        // delta): the conductor carries the current of the line.
        [true, false] | [false, true] if other.len() <= 1 => Place::Line,
        [true, false] | [false, true] => Place::Winding,
        [false, false] => Place::Unknown,
    }
}

/// The devices of one of the kinds in the schematic: page, index and symbol.
fn devices<'a>(prj: &'a Project, kinds: &'a [FnKind]) -> impl Iterator<Item = (usize, usize, &'a SymbolInst)> {
    let pages = prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p));
    let symbols = pages.flat_map(|(pi, p)| p.symbols.iter().enumerate().map(move |(si, s)| (pi, si, s)));
    symbols.filter(|(_, _, s)| !s.tag.is_empty() && kind_of(prj, s).is_some_and(|k| kinds.contains(&k)))
}

/// What the check of the overload protection of the motors finds, with the symbol it is about. `us`: the highest
/// setting and what is missing for it are told after the NFPA ([`nfpa`]).
pub(super) fn problems(prj: &Project, nl: &Netlist, us: bool) -> Vec<(Severity, IssueText, (usize, u64))> {
    let mut out = Vec::new();
    let sources = std::cell::OnceCell::new();
    for (mut o, behind) in walk(prj, nl) {
        if us {
            // Of several currents on a nameplate the one for the voltage of the circuit; what is not known is told there.
            for (tag, current) in &mut o.motors {
                let kind = |s: &&SymbolInst| kind_of(prj, s).filter(|k| matches!(k, FnKind::Motor3 | FnKind::Motor1 | FnKind::MotorDc));
                let Some(kind) = crate::ratings::placed_symbols(prj, tag).iter().find_map(kind) else { continue };
                *current = nfpa::nameplate(prj, tag, kind, &|stated| sources.get_or_init(|| voltage::Sources::new(prj, nl, true)).of_motor(tag, stated)).unwrap_or(None);
            }
        }
        let motors = o.motors.iter().map(|m| m.0.as_str()).collect::<Vec<_>>().join(", ");
        let mut say = |severity: Severity, text: IssueText| out.push((severity, text, o.target));
        if behind.unnamed {
            say(Severity::Warning, IssueText::new(tr_const!("{}: not verified, a motor behind it has no designation: its overload protection"), &[&o.device]));
        }
        if let Some(drive) = &behind.drive {
            say(Severity::Warning, IssueText::new(tr_const!("{}: not verified, the motor behind {} is not followed: its overload protection"), &[&o.device, drive]));
        }
        if o.motors.is_empty() {
            // A motor protection switch may protect another load alone, whose wires are checked.
            if !behind.unnamed && behind.drive.is_none() && (o.relay || !behind.other) {
                say(Severity::Warning, IssueText::new(tr_const!("{}: not verified, no motor found behind it: its overload protection"), &[&o.device]));
            }
            continue;
        }
        for (motor, _) in o.motors.iter().filter(|m| !us && m.1.is_none()) {
            say(Severity::Warning, IssueText::new(tr_const!("{}: not verified, rated current of the motor {} missing: its overload protection"), &[&o.device, motor]));
        }
        let Some((low, high)) = o.setting else {
            // A motor protection switch without a current is named with the wires behind it.
            if o.relay && !us {
                say(Severity::Warning, crate::ratings::unsettled(prj, &o.device).unwrap_or_else(|| {
                    IssueText::new(tr_const!("{}: not verified, setting range or current setting missing: the overload protection of {}"), &[&o.device, &motors])
                }));
            }
            continue;
        };
        for motor in o.unplaced.iter().filter(|_| !us) {
            say(Severity::Warning, IssueText::new(tr_const!("{}: not verified, the drawing does not tell whether it is ahead of the windings of {} or in them: its overload protection"), &[&o.device, motor]));
        }
        let Some(current) = o.current() else { continue };
        if !o.in_windings.is_empty() {
            say(Severity::Info, IssueText::new(tr_const!("{}: in the windings of {} (star-delta), it carries the rated current divided by 1.73: {} A"), &[&o.device, &o.in_windings.join(", "), &current]));
        }
        let too_high = !us && o.suits() != Some(true);
        if too_high && o.protects() == Some(false) {
            let text = if o.set {
                tr_const!("{}: set to {} A, {} takes {} A: no protection against overload (above {} times the current, a limit of OpenECraft, not of a standard)")
            } else {
                tr_const!("{}: set to {} A or more, {} takes {} A: no protection against overload (above {} times the current, a limit of OpenECraft, not of a standard)")
            };
            say(Severity::Error, IssueText::new(text, &[&o.device, &low, &motors, &current, &SET_TOO_HIGH]));
        } else if too_high && o.suits() == Some(false) {
            say(Severity::Warning, if o.set {
                IssueText::new(tr_const!("{}: set to {} A, above the {} A of {}"), &[&o.device, &low, &current, &motors])
            } else {
                IssueText::new(tr_const!("{}: cannot be set to the {} A of {}, its lowest setting is {} A"), &[&o.device, &current, &motors, &low])
            });
        } else if too_high {
            say(Severity::Warning, IssueText::new(tr_const!("{}: not verified, its part states {} A only and no setting range: the overload protection of {} with {} A"), &[&o.device, &high, &motors, &current]));
        } else if o.reaches() == Some(false) {
            say(Severity::Warning, if o.set {
                IssueText::new(tr_const!("{}: set to {} A, below the {} A of {}: it trips before their rated load"), &[&o.device, &high, &current, &motors])
            } else {
                IssueText::new(tr_const!("{}: cannot be set to the {} A of {}, its highest setting is {} A"), &[&o.device, &current, &motors, &high])
            });
        }
    }
    out
}

/// The nets behind an overload relay with the highest current it can be set to (`None`: not known).
/// A net behind several relays carries what the one set highest lets through.
pub(super) fn behind_relays(prj: &Project, nl: &Netlist, turned: &FeedSides) -> HashMap<usize, Option<f32>> {
    let mut out: HashMap<usize, Option<f32>> = HashMap::new();
    for (pi, si, s) in devices(prj, &[FnKind::Overload]) {
        let set = overload_setting(prj, &s.tag).map(|x| x.1);
        for n in protected_nets(prj, nl, pi, si, turned) {
            out.entry(n).and_modify(|x| *x = x.zip(set).map(|(a, b)| a.max(b))).or_insert(set);
        }
    }
    out
}

/// The connection point is on the line side of an overload relay, or of a contact or switch with
/// nothing but such relays behind it: the highest current they can be set to. The conductor to it is
/// protected against overload at its end (IEC 60364-4-43, 433.2.1); against short circuits the device
/// in front of it has to protect it ([`crate::shortcircuit`]).
pub(super) fn relay_ahead(prj: &Project, nl: &Netlist, p: PinRef, turned: &FeedSides, seen: &mut BTreeSet<usize>) -> Option<f32> {
    let s = &prj.pages[p.page].symbols[p.sym];
    if on_line_side(s, p.pin, turned) != Some(true) || is_protective(prj, s) {
        return None;
    }
    if kind_of(prj, s) == Some(FnKind::Overload) {
        return overload_setting(prj, &s.tag).map(|x| x.1);
    }
    if !passes_current(prj, s) {
        return None;
    }
    let n = *nl.pin_net.get(&(s.id, partner_pin(prj, s, p.pin)?))?;
    if !seen.insert(n) {
        return None;
    }
    let mut most: Option<f32> = None;
    for q in &nl.nets[n].pins {
        let other = &prj.pages[q.page].symbols[q.sym];
        let joint = prj.symbol(&other.sym).is_none_or(|d| other.func(&d).is_feedthrough() || !other.func(&d).has_tag());
        // Terminals, and the load side of the contacts beside it (reversing contactors).
        if joint || (passes_current(prj, other) && on_line_side(other, q.pin, turned) == Some(false)) {
            continue;
        }
        let set = relay_ahead(prj, nl, *q, turned, seen)?;
        most = Some(most.map_or(set, |x| x.max(set)));
    }
    most
}

/// The cross-sections (mm²) of the wires on `nets` that are no cable and carry less than the `rated`
/// current of the device in front of them because an overload relay protects them: the device still has
/// to protect them against short circuits. Not the taps to protective devices.
pub fn relay_wires(prj: &Project, nl: &Netlist, conns: &[Connection], nets: &BTreeSet<usize>, rated: f32) -> Vec<f32> {
    let symbol = |p: &PinRef| &prj.pages[p.page].symbols[p.sym];
    if !nets.iter().flat_map(|&n| &nl.nets[n].pins).any(|p| kind_of(prj, symbol(p)) == Some(FnKind::Overload)) {
        return Vec::new();
    }
    let turned = fed_at_even(prj, nl);
    let tap = |p: &PinRef| is_protective(prj, symbol(p)) && on_line_side(symbol(p), p.pin, &turned) == Some(true);
    let on = |p: &PinRef| nl.pin_net.get(&(symbol(p).id, p.pin)).is_some_and(|n| nets.contains(n));
    let wires = conns.iter().filter(|k| k.cable.is_empty() && k.joint.is_empty() && (on(&k.a) || on(&k.b)) && !tap(&k.a) && !tap(&k.b));
    let mut out: Vec<f32> = wires.filter_map(|k| crate::production::cross_section_mm2(&k.cross_section)).filter(|&a| carries(prj, a, rated) == Some(false)).collect();
    out.sort_by(f32::total_cmp);
    out.dedup();
    out
}
