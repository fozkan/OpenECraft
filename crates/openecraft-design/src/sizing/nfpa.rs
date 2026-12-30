//! The wires behind a protective device after NFPA 79 and NFPA 70. A wire has to carry the
//! rating of the device (or a rating one standard size below it), and small conductors have a
//! highest device of their own. In a motor circuit the device only protects against short
//! circuit and may be larger, up to a percentage of the motor current, where an overload relay
//! or a motor protection switch protects the motor and every current is known; the wires then
//! carry 125 % of the largest motor and the other loads. What these rules need and the project
//! does not say is not verified, and so is what is not covered here: taps to a smaller device,
//! drives, transformers, conductors inside a wye-delta connection.

use super::*;
use super::voltage::Sources;
use crate::conductors::{horsepower, Capacity, GroupProtection, MotorCurrent, Size, Tables};
use openecraft_i18n::tr;

mod feed;
mod limits;
mod motor;
mod plate;

pub(super) use feed::Trees;
pub(super) use motor::{nameplate, Motor};
use feed::{Fed, Load, Source, Way};
use limits::*;

/// What is not checked yet about a device of the kind: the conductors of a drive, the protection of
/// a transformer.
pub(super) fn unchecked(tag: &str, kind: Option<FnKind>) -> Option<IssueText> {
    match kind? {
        FnKind::FrequencyConverter | FnKind::SoftStarter => Some(IssueText::new(tr_const!("{}: not verified, conductors of drives are not checked yet (NFPA 70, 430.122)"), &[&tag])),
        FnKind::Transformer => Some(IssueText::new(tr_const!("{}: not verified, the primary and secondary protection of transformers is not checked yet (NFPA 70, 450.5)"), &[&tag])),
        _ => None,
    }
}

/// What the conductors of a cable to these loads carry at least: 125 % of the largest motor or drive and of
/// heaters, 100 % of the others.
pub(super) fn cable_need(tables: &Tables, on: &[(&Draw, f32)]) -> f32 {
    let more = tables.motor_conductor.as_ref().map_or(1.0, |m| m.percent / 100.0);
    let factor = |kind| if kind == FnKind::Heater { more } else { 1.0 };
    let driven = |kind| matches!(kind, FnKind::Motor3 | FnKind::Motor1 | FnKind::MotorDc | FnKind::FrequencyConverter | FnKind::SoftStarter);
    let largest = on.iter().filter(|(d, _)| driven(d.kind)).map(|x| x.1).fold(0.0, f32::max);
    on.iter().map(|(d, i)| i * factor(d.kind)).sum::<f32>() + largest * (more - 1.0)
}

/// The motors among the loads of a cable, the largest first.
pub(super) fn cable_motors(on: &[(&Draw, f32)]) -> Vec<(String, Rc<Motor>)> {
    let mut found: Vec<_> = on.iter().filter_map(|(d, _)| Some((d.tag.to_string(), d.motor.clone()?))).collect();
    found.sort_by(|a, b| b.1.conductor.unwrap_or(0.0).total_cmp(&a.1.conductor.unwrap_or(0.0)));
    found
}

/// What the results of a cable rest on. `impedance`: the table it is from.
pub(super) fn cable_basis(tables: &Tables, c: &Capacity, impedance: Option<&str>, motor: Option<&(String, Rc<Motor>)>) -> String {
    let drop = impedance.map(|table| tr_fmt!("impedance: {}, {}", tables.rules().title(), crate::conductors::table_name(table)));
    let motor = motor.map(|(tag, m)| {
        let from = tr_fmt!("current of {}: {}", tag, m.from);
        tables.duty().map_or_else(|| from.clone(), |duty| tr_fmt!("{}, starting duty {} assumed", from, duty))
    });
    [Some(c.basis.text()), drop, motor].into_iter().flatten().collect::<Vec<_>>().join("; ")
}

/// Power supplies whose output leads to something without a protective device in between, with the
/// text about them.
pub(super) fn bare_supply(prj: &Project, nl: &Netlist, at: (usize, usize), turned: &FeedSides) -> Option<IssueText> {
    let s = &prj.pages[at.0].symbols[at.1];
    if kind_of(prj, s) != Some(FnKind::PowerSupply) || s.tag.is_empty() {
        return None;
    }
    let named = |n: &usize| crate::electrical::net_kind(prj, &nl.nets[*n].name) == crate::potentials::PotentialKind::DcPlus;
    let plus = (0..s.pins.len()).filter_map(|i| Some((s.pins[i].trim(), nl.pin_net.get(&(s.id, i))?)));
    let plus = plus.filter(|(pin, n)| matches!(*pin, "L+" | "+" | "V+" | "24V" | "+24V") || named(n)).map(|x| x.1);
    // Behind the load side of a protective device it is the input of a converter.
    let fed = |n: &usize| nl.nets[*n].pins.iter().any(|p| {
        let other = &prj.pages[p.page].symbols[p.sym];
        is_protective(prj, other) && on_line_side(other, p.pin, turned) == Some(false)
    });
    let bare = plus.filter(|n| !fed(n)).flat_map(|&n| &nl.nets[n].pins).any(|p| {
        let other = &prj.pages[p.page].symbols[p.sym];
        let consumer = prj.symbol(&other.sym).is_none_or(|d| other.func(&d).has_tag() && !other.func(&d).is_feedthrough());
        other.id != s.id && consumer && !is_protective(prj, other)
    });
    bare.then(|| IssueText::new(tr_const!("{}: not verified, wires on its output without a protective device are not checked"), &[&s.tag]))
}

/// The conductor is protected by a device of `rated` A without the rules for motors: the device is not
/// above its capacity, or is the next standard rating (NFPA 70, 240.4(B), not for several socket
/// outlets, and not below 14 AWG, where a device has a rating far above the capacity).
pub(super) fn protected(tables: &Tables, c: &Capacity, rated: f32, fuse: bool, sockets: bool) -> bool {
    let Some(r) = tables.rules().ratings.as_ref() else { return false };
    let up = if c.current <= r.next_size_up_to && !sockets && !below_14_awg(c.basis.size) { r.at_least(c.current, fuse).min(r.next_size_up_to) } else { 0.0 };
    c.small.is_none_or(|s| rated <= s + 0.01) && rated <= c.current.max(up) + 0.01
}

pub(super) fn below_14_awg(size: Size) -> bool {
    matches!(size, Size::Awg(g) if g > 14)
}

fn names<'a>(loads: impl Iterator<Item = &'a Load>) -> String {
    let mut tags: Vec<&str> = loads.map(|l| l.tag.as_str()).collect();
    tags.sort_unstable();
    tags.join(", ")
}

/// A current as text: 17.5, 20.
pub(super) fn amps(v: f32) -> String {
    format!("{}", (v * 10.0).round() / 10.0)
}

/// What is said about a wire.
enum Finding {
    /// Nothing.
    None,
    Open(IssueText),
    /// A branch thinner than the device asks for, right only under the rules for taps.
    Tap,
    /// Too thin.
    Wrong(IssueText),
}

/// What is said of all wires of a size.
enum Same {
    Fine,
    /// A setting of the project is missing.
    Undecided(Gap),
    /// Below 14 AWG behind a larger device.
    Small(IssueText),
}

/// A protective device with what it feeds.
struct Circuit<'a> {
    prj: &'a Project,
    tables: &'a Tables,
    symbol: &'a SymbolInst,
    rated: f32,
    /// The limit of its output, of an electronic circuit breaker whose part states it. It counts for
    /// the conductors alone, not for the rules of motor circuits.
    output: Option<f32>,
    loads: &'a [Load],
    all: Fed,
    fuse: bool,
    motor_switch: bool,
    /// Several socket outlets: the next standard rating is not allowed.
    sockets: bool,
    limit: Option<Limit>,
    /// Several motors: they run together or not, and it is stated at the device, not for the project.
    together: Option<(bool, bool)>,
    /// It is stated that they do not run together, but nothing switches them apart.
    contradicted: bool,
}

impl<'a> Circuit<'a> {
    fn new(prj: &'a Project, tables: &'a Tables, symbol: &'a SymbolInst, rated: f32, loads: &'a [Load], all: Fed) -> Circuit<'a> {
        let own = kind(prj, symbol);
        let count = |f: &dyn Fn(&Load) -> bool| all.loads.keys().filter(|&&i| f(&loads[i])).count();
        let motors = count(&Load::motor);
        // Motors behind the same switches always run together, whatever is stated.
        let ways: BTreeSet<&BTreeSet<String>> = all.loads.iter().filter(|(i, _)| loads[**i].motor()).map(|(_, w)| &w.switches).collect();
        let stated = if motors > 1 { together(prj, &symbol.tag) } else { None };
        let contradicted = stated.is_some_and(|t| !t.0) && ways.len() < 2;
        let parts = device_parts(prj, &symbol.tag);
        let electronic = parts.iter().any(|p| p.tech_value("Trip type").is_some_and(|t| t.to_ascii_lowercase().contains("electronic")));
        let limited = parts.iter().filter_map(|p| p.tech_value("Current limit").and_then(parse_current)).reduce(f32::max);
        let mut circuit = Circuit {
            prj,
            tables,
            symbol,
            rated,
            output: limited.filter(|l| electronic && matches!(own, Kind::Breaker(_)) && *l < rated),
            loads,
            fuse: matches!(own, Kind::Fuse(_) | Kind::FuseSpeed(..)),
            motor_switch: matches!(own, Kind::MotorSwitch),
            sockets: count(&|l| l.kind == Some(FnKind::SocketOutlet)) > 1,
            limit: None,
            together: if contradicted { Some((true, true)) } else { stated },
            contradicted,
            all,
        };
        circuit.limit = circuit.limit_of(&circuit.all);
        circuit
    }

    fn tag(&self) -> &str {
        &self.symbol.tag
    }

    fn of<'f>(&'f self, fed: &'f Fed) -> impl Iterator<Item = &'f Load> {
        fed.loads.keys().map(|&i| &self.loads[i])
    }

    /// `fed` with the way from the device to each load: seen from a wire behind the overload relay
    /// the relay lies on the other side.
    fn with_ways(&self, mut fed: Fed) -> Fed {
        for (i, way) in &mut fed.loads {
            if let Some(whole) = self.all.loads.get(i) {
                way.clone_from(whole);
            }
        }
        fed
    }

    /// The highest device in front of the motors of `fed`.
    fn limit_of(&self, fed: &Fed) -> Option<Limit> {
        let motors = self.of(fed).filter(|l| l.motor()).count();
        // One motor with other loads: nothing is interlocked.
        let runs = if motors > 1 { self.together.map(|t| t.0) } else { Some(true) };
        if motors == 0 { None } else { device_limit(self.prj, self.tables, self.symbol, runs, self.loads, &fed.loads) }
    }

    fn need(&self, fed: &Fed) -> Option<Need> {
        let need = need(self.tables, self.loads, &fed.loads)?;
        // Two motors that do not run together, and nothing else: the larger one decides.
        let pair = self.together.is_some_and(|t| !t.0) && fed.loads.len() == 2 && self.of(fed).all(Load::motor);
        Some(if pair { Need { all: need.alone, ..need } } else { need })
    }

    fn carries(&self, c: &Capacity, fed: &Fed) -> bool {
        self.need(fed).is_none_or(|n| c.current + 0.01 >= n.all)
    }

    fn covered(&self, c: &Capacity) -> bool {
        protected(self.tables, c, self.output.unwrap_or(self.rated), self.fuse, self.sockets)
    }

    /// Why the device may not simply be larger than the wires to the motors of `fed`. The text names all such motors
    /// behind the device, so that it is told once.
    fn open_motors(&self, fed: &Fed) -> Option<IssueText> {
        let is_blind = |l: &Load, _: &Way| l.current.is_none();
        let is_bare = |l: &Load, w: &Way| l.motor() && w.relay.is_none() && !self.motor_switch;
        let is_dc = |l: &Load, _: &Way| l.kind == Some(FnKind::MotorDc);
        let any = |fed: &Fed, is: &dyn Fn(&Load, &Way) -> bool| fed.loads.iter().any(|(i, w)| is(&self.loads[*i], w));
        let all = |is: &dyn Fn(&Load, &Way) -> bool| names(self.all.loads.iter().map(|(i, w)| (&self.loads[*i], w)).filter(|(l, w)| is(l, w)).map(|x| x.0));
        let tag = self.tag();
        match () {
            _ if any(fed, &is_blind) => Some(IssueText::new(tr_const!("{}: not verified, current of {} missing"), &[&tag, &all(&is_blind)])),
            _ if any(fed, &is_bare) => Some(IssueText::new(tr_const!("{}: not verified, no overload protection found between it and {}"), &[&tag, &all(&is_bare)])),
            _ if any(fed, &is_dc) => Some(IssueText::new(tr_const!("{}: not verified, the rules for the DC motor {} are not checked"), &[&tag, &all(&is_dc)])),
            _ => None,
        }
    }

    /// The loads no other device with a rating is in front of: what they lack is told here.
    fn nearest(&self) -> Fed {
        let own = |w: &Way| w.device.is_none_or(|(p, s)| rated_current(self.prj, &self.prj.pages[p].symbols[s].tag, None).is_none());
        Fed { loads: self.all.loads.iter().filter(|(i, w)| self.loads[**i].motor() && own(w)).map(|(i, w)| (*i, w.clone())).collect(), ..Fed::default() }
    }

    /// The devices behind this one it may be the only one for short circuits in front of (NFPA 70, 430.52 for each of
    /// their motors, 430.53(A)): a motor protection switch among them needs no listing of its own.
    fn before(&self) -> BTreeSet<(usize, usize)> {
        let small = self.limit.is_some() && small_motors(self.tables, self.loads, &self.all.loads).is_some_and(|(most, stated)| stated && self.rated <= most + 0.01);
        if small || !any_motor(self) {
            return self.all.devices.clone();
        }
        let own = kind(self.prj, self.symbol);
        let right = |l: &Load| l.device_amps().and_then(|i| motor_limit(self.tables, &own, i)).is_some_and(|m| self.rated <= m.sure + 0.01);
        let motors = self.all.loads.iter().map(|(i, w)| (&self.loads[*i], w)).filter(|(l, _)| l.motor());
        let wrong: BTreeSet<(usize, usize)> = motors.filter(|(l, _)| !right(l)).filter_map(|(_, w)| w.device).collect();
        self.all.devices.difference(&wrong).copied().collect()
    }

    /// The device may be larger than the wires to `fed` carry: motors with all that needs.
    fn motor_circuit(&self, c: &Capacity, fed: &Fed) -> bool {
        !below_14_awg(c.basis.size)
            && self.of(fed).any(Load::motor)
            && self.open_motors(fed).is_none()
            && (self.motor_switch || self.limit_of(fed).is_some_and(|l| self.rated <= l.sure + 0.01))
    }

    /// A conductor carries what it feeds, and the device may be in front of it.
    fn fits(&self, c: &Capacity, fed: &Fed) -> bool {
        self.carries(c, fed) && (self.covered(c) || self.motor_circuit(c, fed))
    }

    /// The highest device for a motor group by the size of the conductors (NFPA 79).
    fn group(&self, size: Size) -> Option<f32> {
        let table = self.tables.group_protection.as_ref()?;
        table.rows.iter().find(|r| r.key == size).and_then(|r| r.values[0])
    }

    /// The wire is a branch of what the device feeds.
    fn branch(&self, fed: &Fed) -> bool {
        fed.loads.len() < self.all.loads.len() || fed.devices.len() < self.all.devices.len()
    }

    /// A thinner branch may be right under rules not checked here: to protective devices, or to motors.
    fn tap(&self, c: &Capacity, fed: &Fed) -> bool {
        let to_devices = !fed.devices.is_empty() && !fed.direct();
        let motors = fed.loads.iter().any(|(i, w)| w.device.is_none() && self.loads[*i].motor());
        (to_devices && (self.branch(fed) || fed.devices.len() == 1))
            || (motors && self.branch(fed) && self.open_motors(fed).is_none() && (self.tables.group_protection.is_none() || self.group(c.basis.size).is_some_and(|most| self.rated <= most)))
    }

    /// What is said of each wire of the size on a net that feeds `whole`, whatever part of it lies beyond the wire:
    /// without a motor, where the size carries all of it. `None`: that depends on the wire.
    fn same_for_all(&self, c: &Capacity, whole: &Fed, cores: Option<u32>, cs: &str) -> Option<Same> {
        let small = below_14_awg(c.basis.size);
        if any_motor(self) || !self.carries(c, whole) {
            return None;
        }
        if self.covered(c) {
            return (!small || !self.of(whole).any(Load::power)).then_some(Same::Fine);
        }
        match (self.tables.undecided(self.prj, c.basis.size, cores, |c| self.fits(c, whole)), self.too_far(c, whole, cs)) {
            (Some(gap), _) => whole.devices.is_empty().then_some(Same::Undecided(gap)),
            (None, Finding::Open(text)) if small => Some(Same::Small(text)),
            _ => None,
        }
    }

    /// The smallest size above `than` that is right for `fed`.
    fn size(&self, than: Size, fed: &Fed, cores: Option<u32>) -> Option<Size> {
        self.tables.smallest(self.prj, than, cores, |c| self.fits(c, fed))
    }

    /// Power conductors below 14 AWG: their highest load, the overload class, the kind of the device.
    fn small_power(&self, fed: &Fed, size: Size, cs: &str) -> Finding {
        let Some(table) = self.tables.small_power.as_ref().filter(|_| self.of(fed).any(Load::power)) else { return Finding::None };
        let Some(&[Some(other), Some(class_10), Some(class_20)]) = table.rows.iter().find(|r| r.key == size).map(|r| &r.values[..]) else { return Finding::None };
        let motor = self.of(fed).any(Load::motor);
        let most = if motor { class_10 } else { other };
        let total: Option<f32> = self.of(fed).map(Load::amps).sum();
        let (tag, source) = (self.tag(), self.tables.title());
        // The class of the relay, or of the motor protection switch the device itself is.
        let relay = |w: &Way| w.relay.map(|(p, s)| &self.prj.pages[p].symbols[s]).or(self.motor_switch.then_some(self.symbol));
        let class = |w: &Way| relay(w).and_then(|s| trip_class(self.prj, s));
        let highest = if total.is_some_and(|i| i > class_20 + 0.01) { 10 } else { 20 };
        match total {
            Some(i) if i > most + 0.01 => {
                return Finding::Wrong(IssueText::new(
                    tr_const!("Cross-section {} may feed {} A at most, {} behind {} takes {} A ({}, {})"),
                    &[&cs, &amps(most), &names(self.of(fed)), &tag, &amps(i), &source, &table.table],
                ));
            }
            Some(_) if motor && !fed.loads.iter().filter(|(i, _)| self.loads[**i].motor()).all(|(_, w)| class(w).is_some_and(|c| c <= highest)) => {
                return Finding::Open(IssueText::new(tr_const!("{}: not verified, {} on {} needs an overload relay of class {} at most ({}, {})"), &[&tag, &names(self.of(fed)), &cs, &highest, &source, &table.table]));
            }
            None if self.rated > most + 0.01 => {
                return Finding::Open(IssueText::new(tr_const!("{}: not verified, current of {} missing"), &[&tag, &names(self.of(fed).filter(|l| l.current.is_none()))]));
            }
            _ => {}
        }
        let parts = device_parts(self.prj, tag);
        let label = size.label();
        let marked = parts.iter().any(|p| p.tech_value("Marked for").is_some_and(|m| m.split(',').any(|x| x.trim() == label)));
        let class = match kind(self.prj, self.symbol) {
            Kind::Fuse(keys) | Kind::FuseSpeed(keys, _) => keys.iter().any(|k| ["_cc", "_j", "_t"].iter().any(|c| k.ends_with(c))),
            _ => false,
        };
        if marked || class {
            return Finding::None;
        }
        let text = tr_const!("{}: not verified, in front of {} it has to be marked for that size or be a fuse of class CC, J, CF or T ({}, {})");
        Finding::Open(IssueText::new(text, &[&tag, &label, &source, &table.table]))
    }

    /// The statement about the motors a result rests on, as a further part of its basis.
    fn statement(&self) -> String {
        match self.together {
            _ if self.contradicted => String::new(),
            Some((true, true)) => tr_fmt!("; the motors run together, stated at {}", self.tag()),
            Some((false, true)) => tr_fmt!("; the motors do not all run together, stated at {}", self.tag()),
            Some((_, false)) => tr("; the motors run together, stated for the project").into(),
            None => String::new(),
        }
    }

    /// What the capacity of a wire to `fed` rests on.
    fn basis(&self, c: &Capacity, fed: &Fed) -> String {
        let mut basis = c.basis.text();
        if let Some((l, (_, from))) = self.of(fed).filter(|l| l.motor()).find_map(|l| l.current.as_ref().map(|c| (l, c))) {
            basis.push_str("; ");
            basis.push_str(&tr_fmt!("current of {}: {}", l.tag, from));
        }
        basis + &self.statement()
    }

    /// A wire that does not carry what it feeds.
    fn too_weak(&self, c: &Capacity, fed: &Fed, cs: &str, need: Need) -> Finding {
        let (tag, of, basis) = (self.tag(), names(self.of(fed)), self.basis(c, fed));
        if need.motors && c.current + 0.01 >= need.alone && self.together.is_none_or(|t| !t.0) && self.of(fed).filter(|l| l.motor()).count() > 1 {
            let text = tr_const!("{}: not verified, cross-section {} carries {} A: {} need {} A if they run together ({})");
            return Finding::Open(IssueText::new(text, &[&tag, &cs, &amps(c.current), &of, &amps(need.all), &basis]));
        }
        let open_windings = names(self.of(fed).filter(|l| l.open_windings));
        if !open_windings.is_empty() {
            return Finding::Open(IssueText::new(tr_const!("{}: not verified, conductors of the wye-delta connection of {}"), &[&tag, &open_windings]));
        }
        let rule = self.tables.motor_conductor.as_ref().map_or("", |m| if fed.loads.len() > 1 || !need.motors { &m.several } else { &m.table });
        Finding::Wrong(IssueText::new(
            tr_const!("Cross-section {} carries {} A, {} behind {} needs {} A ({} {}; {})"),
            &[&cs, &amps(c.current), &of, &tag, &amps(need.all), &self.tables.standard, &rule, &basis],
        ))
    }

    /// A wire that carries what it feeds behind a device too large for it.
    fn too_far(&self, c: &Capacity, fed: &Fed, cs: &str) -> Finding {
        let (tag, title, size) = (self.tag(), self.tables.title(), c.basis.size);
        let at_most = |most: f32, title: &str, table: &str| {
            Finding::Wrong(IssueText::new(tr_const!("Cross-section {} may be protected with {} A at most, {} has {} A ({} {})"), &[&cs, &amps(most), &tag, &amps(self.rated), &title, &table]))
        };
        if below_14_awg(size) {
            let text = tr_const!("{}: not verified, {} A in front of conductors below 14 AWG, {} carries {} A: only right if its output is limited to that (electronic circuit breaker, part data: Trip type and Current limit) or as a tapped control circuit");
            return Finding::Open(IssueText::new(text, &[&tag, &amps(self.rated), &size.label(), &amps(c.current.min(c.small.unwrap_or(f32::INFINITY)))]));
        }
        let motors = self.of(fed).any(Load::motor);
        if let Some(text) = motors.then(|| self.open_motors(fed)).flatten() {
            return Finding::Open(text);
        }
        if motors && !self.branch(fed) && self.limit.is_some() {
            // The device is above the limit of the motor circuit: said once, of the device.
            return Finding::None;
        }
        if self.tap(c, fed) {
            return match &self.tables.group_protection {
                Some(g) if fed.direct() => {
                    let text = tr_const!("{}: not verified, {} A for the motor group {}: the conditions of {}, {} are not checked");
                    let of = names(self.of(&self.all).filter(|l| l.motor()));
                    Finding::Open(IssueText::new(text, &[&tag, &amps(self.rated), &of, &title, &crate::conductors::table_name(&g.table)]))
                }
                _ => Finding::Tap,
            };
        }
        if motors && fed.direct() {
            if let (Some(g), Some(most)) = (&self.tables.group_protection, self.group(size)) {
                return at_most(most, &title, &crate::conductors::table_name(&g.table));
            }
        }
        if let Some(text) = self.of(fed).find_map(|l| unchecked(&l.tag, l.kind)) {
            return Finding::Open(text);
        }
        if fed.loads.is_empty() && fed.devices.is_empty() {
            return Finding::Open(IssueText::new(tr_const!("{}: not verified, what the wires {} behind it feed is not known"), &[&tag, &cs]));
        }
        if let Some(small) = c.small.filter(|x| self.rated > *x + 0.01) {
            let rules = self.tables.rules();
            return at_most(small, &rules.title(), rules.small_conductors.as_ref().map_or("", |t| &t.table));
        }
        Finding::Wrong(IssueText::new(tr_const!("Cross-section {} carries {} A, less than the {} A of {} ({})"), &[&cs, &amps(c.current), &amps(self.rated), &tag, &self.basis(c, fed)]))
    }

    /// What is wrong with a wire of the size `cs` that feeds `fed`.
    fn judge(&self, c: &Capacity, fed: &Fed, cs: &str) -> Finding {
        match self.need(fed).filter(|n| c.current + 0.01 < n.all) {
            Some(need) => self.too_weak(c, fed, cs, need),
            None if self.fits(c, fed) => self.small_power(fed, c.basis.size, cs),
            None => self.too_far(c, fed, cs),
        }
    }

    /// The device itself against its motors: too large (`Err`), or what is not known about it.
    /// `group`: NFPA 79 allows it for a motor group by the size of the conductors.
    fn too_large(&self, group: Option<&GroupProtection>) -> Result<Option<IssueText>, IssueText> {
        let (Some(l), Some(table)) = (self.limit, self.tables.motor_protection.as_ref()) else { return Ok(None) };
        if self.rated <= l.alone + 0.01 {
            return Ok(None);
        }
        // The duty is not in the project, and the columns differ by it.
        let name = |table: &str| {
            let name = crate::conductors::table_name(table);
            let name = self.tables.duty().map_or_else(|| name.clone(), |duty| tr_fmt!("{}, starting duty {} assumed", name, duty));
            name + &self.statement()
        };
        let (of, source, rated) = (names(self.of(&self.all).filter(|l| l.motor())), self.tables.title(), amps(self.rated));
        if self.rated <= l.sure + 0.01 {
            let text = tr_const!("{}: not verified, {} A for {}: {} A are allowed if they are interlocked, {} A if they run together ({}, {})");
            Ok(Some(IssueText::new(text, &[&self.tag(), &rated, &of, &amps(l.alone), &amps(l.sure), &source, &name(&table.table)])))
        } else if let Some(g) = group {
            let text = tr_const!("{}: not verified, {} A for the motor group {}: the conditions of {}, {} are not checked");
            Ok(Some(IssueText::new(text, &[&self.tag(), &rated, &of, &source, &crate::conductors::table_name(&g.table)])))
        } else if self.rated > l.most.max(l.instantaneous.map_or(0.0, |i| i.1)) + 0.01 {
            let most = l.most.max(l.instantaneous.map_or(0.0, |i| i.1));
            Err(IssueText::new(tr_const!("{}: {} A is above the {} A allowed for {} ({}, {})"), &[&self.tag(), &rated, &amps(most), &of, &source, &name(&table.table)]))
        } else if let Some((all, some)) = l.instantaneous.filter(|_| self.rated > l.most + 0.01) {
            let text = if self.rated > all + 0.01 {
                tr_const!("{}: not verified, {} A for {}: only allowed as an instantaneous trip breaker in a listed combination controller, up to {} A for some motor designs ({}, {})")
            } else {
                tr_const!("{}: not verified, {} A for {}: only allowed as an instantaneous trip breaker in a listed combination controller, up to {} A ({}, {})")
            };
            let up_to = if self.rated > all + 0.01 { some } else { all };
            Ok(Some(IssueText::new(text, &[&self.tag(), &rated, &of, &amps(up_to), &source, &name(&table.table)])))
        } else if l.doubt == Doubt::Class {
            let text = tr_const!("{}: not verified, {} A for {}: the fuse class is missing, {} A are allowed for every class ({}, {})");
            Ok(Some(IssueText::new(text, &[&self.tag(), &rated, &of, &amps(l.sure), &source, &name(&table.table)])))
        } else if l.doubt == Doubt::Speed {
            let text = tr_const!("{}: not verified, {} A for {}: whether the fuses are time-delay ones is not stated, those may have {} A ({}, {})");
            Ok(Some(IssueText::new(text, &[&self.tag(), &rated, &of, &amps(l.sure), &source, &name(&table.table)])))
        } else {
            let text = tr_const!("{}: not verified, {} A for {}: above {} A only if the motor does not start otherwise ({}, {})");
            Ok(Some(IssueText::new(text, &[&self.tag(), &rated, &of, &amps(l.sure), &source, &(table.starting_table.clone() + &self.statement())])))
        }
    }
}

/// The capacity of a wire of the size `cs`; what is missing is told.
fn capacity_of(prj: &Project, tables: &Tables, tag: &str, cs: &str, cores: Option<u32>, wire: (usize, u64), out: &mut Loading) -> Option<Capacity> {
    if cs.trim().is_empty() {
        out.not_verified(IssueText::new(tr_const!("{}: not verified, cross-section of wires behind it missing"), &[&tag]), wire);
        return None;
    }
    match Size::parse_us(cs).and_then(|size| tables.capacity(prj, size, cores)) {
        Ok(c) => return Some(c),
        Err(gap) if gap.setting() => out.undecided(gap, tag, wire),
        Err(gap) => out.not_verified(IssueText::new(tr_const!("{}: not verified, cross-section {} behind it: {}"), &[&tag, &cs, &gap.title()]), wire),
    }
    None
}

/// What the wires are read from.
pub(super) struct Wiring<'a> {
    pub prj: &'a Project,
    pub tables: &'a Tables,
    pub nl: &'a Netlist,
    pub open: &'a Netlist,
    pub turned: &'a FeedSides,
    /// The cable each wire is a core of.
    pub cores: &'a crate::netlist::WireCores<'a>,
    /// The cores of the cables that may carry current.
    pub counts: &'a HashMap<&'a str, u32>,
    pub sources: &'a Sources<'a>,
    /// The overload relays and motor protection switches with the place of their motors.
    pub overloads: &'a HashMap<String, MotorOverload>,
}

impl Wiring<'_> {
    /// The overload device in the windings of the motor `tag`: page and index of its symbol.
    fn in_windings(&self, tag: &str) -> Option<(usize, usize)> {
        let (page, id) = self.overloads.values().filter(|o| o.in_windings.iter().any(|m| m == tag)).min_by(|a, b| a.device.cmp(&b.device))?.target;
        Some((page, self.prj.pages[page].symbols.iter().position(|s| s.id == id)?))
    }
}

/// What the wires behind a device say about it, collected one after the other.
struct Behind<'a> {
    circuit: &'a Circuit<'a>,
    /// NFPA 79 allows the device for the motor group by the sizes seen so far.
    group: Option<&'a GroupProtection>,
    first: Option<(usize, u64)>,
    /// The first trunk and the first branch the device does not protect.
    thinner: Option<(usize, u64)>,
    thin_branch: Option<(usize, u64)>,
    /// A feeder drawn without a trunk: its branches start at the device.
    trunk: bool,
    /// The thinnest branch right only as a tap, with its wire.
    tap: Option<(f32, String, (usize, u64))>,
    told: HashSet<&'static str>,
}

/// A size of the wires on a net.
struct Sized<'a> {
    cs: &'a String,
    cores: Option<u32>,
    /// As it is written at the wires: the tables may be read at a smaller one.
    of_wire: Size,
    capacity: &'a Capacity,
    /// Enough for all the net feeds: enough for the part beyond each wire.
    fits_all: bool,
}

impl Behind<'_> {
    /// All wires of a size at once ([`Circuit::same_for_all`]). `known`: of which it is known what they feed, asked for
    /// where the wires are to be enlarged.
    fn all(&mut self, same: Same, size: &Sized, wires: &[(usize, u64)], whole: &Fed, known: impl Fn(&(usize, u64)) -> bool, out: &mut Loading) {
        let (circuit, tag) = (self.circuit, self.circuit.tag());
        match same {
            Same::Fine => {}
            Same::Small(text) => {
                if self.told.insert("small") {
                    out.small.insert(tag.into());
                    out.not_verified(text, wires[0]);
                }
            }
            Same::Undecided(gap) => {
                out.undecided(gap, tag, wires[0]);
                if let Some(size) = circuit.size(size.of_wire, whole, size.cores).filter(|_| out.enlarging) {
                    out.sizes.extend(wires.iter().filter(|w| known(w)).map(|w| (*w, size)));
                }
            }
        }
    }

    /// A wire of the size on a net that feeds `whole`, itself `fed` (`None`: not known).
    fn wire(&mut self, wire: (usize, u64), size: &Sized, whole: &Fed, fed: Option<&Fed>, out: &mut Loading) {
        let (circuit, c, cs, cores, fits_all) = (self.circuit, size.capacity, size.cs, size.cores, size.fits_all);
        let Some(fed) = fed else {
            // In a ring: what the whole net feeds is the most it can be.
            if !fits_all || whole.unknown {
                out.not_verified(unknown(circuit.tag(), cs), wire);
            } else {
                match circuit.small_power(whole, c.basis.size, cs) {
                    Finding::Open(text) => out.not_verified(text, wire),
                    Finding::Wrong(_) => out.not_verified(unknown(circuit.tag(), cs), wire),
                    Finding::None | Finding::Tap => {}
                }
            }
            return;
        };
        if fed.unknown {
            // What is known may be too much already; that it is enough is not known.
            match circuit.need(fed).filter(|n| c.current + 0.01 < n.alone) {
                Some(need) if circuit.tables.undecided(circuit.prj, c.basis.size, cores, |c| circuit.carries(c, fed)).is_none() => {
                    if let Finding::Wrong(text) = circuit.too_weak(c, fed, cs, need) {
                        let (larger, basis) = (circuit.size(size.of_wire, fed, cores), circuit.basis(c, fed));
                        out.thin.push(Overload { device: circuit.symbol.tag.clone(), rated: circuit.rated, cross_section: cs.clone(), ampacity: c.current, target: wire, wires: vec![wire], size: larger, basis, text: Some(text) });
                        return;
                    }
                }
                _ => {}
            }
            out.not_verified(unknown(circuit.tag(), cs), wire);
            return;
        }
        if fed.loads.iter().any(|(i, w)| w.device.is_none() && circuit.loads[*i].motor()) {
            self.group = self.group.filter(|_| circuit.group(c.basis.size).is_some_and(|most| circuit.rated <= most));
        }
        let covered = circuit.covered(c);
        if !circuit.fits(c, fed) {
            // A setting the project lacks decides.
            if let Some(gap) = circuit.tables.undecided(circuit.prj, c.basis.size, cores, |c| circuit.fits(c, fed)) {
                out.undecided(gap, circuit.tag(), wire);
                out.sizes.extend(circuit.size(size.of_wire, fed, cores).map(|size| (wire, size)));
                return;
            }
        }
        let is_trunk = !circuit.branch(fed);
        self.trunk |= is_trunk;
        if !covered {
            if is_trunk { &mut self.thinner } else { &mut self.thin_branch }.get_or_insert(wire);
        }
        match circuit.judge(c, fed, cs) {
            Finding::None => {}
            Finding::Tap => {
                if self.tap.as_ref().is_none_or(|t| c.basis.size.mm2() < t.0) {
                    self.tap = Some((c.basis.size.mm2(), cs.clone(), wire));
                }
            }
            Finding::Open(text) => {
                if !circuit.carries(c, fed) {
                    out.sizes.extend(circuit.size(size.of_wire, fed, cores).map(|size| (wire, size)));
                }
                // Once for the device, not for each size: 24 V wiring has many.
                let again = below_14_awg(c.basis.size) && !covered && circuit.carries(c, fed) && !self.told.insert("small");
                if !again {
                    if below_14_awg(c.basis.size) && !covered {
                        out.small.insert(circuit.symbol.tag.clone());
                    }
                    out.not_verified(text, wire);
                }
            }
            Finding::Wrong(text) => match out.thin.iter_mut().find(|o| o.device == circuit.symbol.tag && o.cross_section == *cs && o.text.as_ref() == Some(&text)) {
                Some(o) => o.wires.push(wire),
                None => {
                    let (larger, basis) = (circuit.size(size.of_wire, fed, cores), circuit.basis(c, fed));
                    out.thin.push(Overload { device: circuit.symbol.tag.clone(), rated: circuit.rated, cross_section: cs.clone(), ampacity: c.current, target: wire, wires: vec![wire], size: larger, basis, text: Some(text) });
                }
            },
        }
    }
}

/// The wires behind the protective symbol `sym` of page `page` with `nets` behind it, which has a rating of `rated` A.
pub(super) fn device(
    wiring: &Wiring,
    ((page, sym), rated): ((usize, usize), f32),
    nets: BTreeSet<usize>,
    trees: &mut Trees,
    sections: &mut dyn FnMut(usize) -> Rc<Sizes>,
    out: &mut Loading,
) {
    let Wiring { prj, tables, nl, turned, .. } = *wiring;
    let s = &prj.pages[page].symbols[sym];
    let source = Source::new(prj, nl, (page, sym), turned);
    let feed = trees.feed(wiring, &source);
    let mut all = Fed::default();
    for n in source.nets() {
        all.add(&feed.net(nl, n, &source));
    }
    // A relay in the windings of a star-delta starter is on one of the two ways to the motor and protects it.
    for (i, way) in all.loads.iter_mut().filter(|(i, w)| w.relay.is_none() && feed.loads[**i].motor()) {
        way.relay = wiring.in_windings(&feed.loads[*i].tag);
    }
    let circuit = Circuit::new(prj, tables, s, rated, &feed.loads, all);
    out.behind.extend(circuit.before().into_iter().map(|(p, s)| prj.pages[p].symbols[s].id));
    let feeder = circuit.all.loads.values().any(|w| w.device.is_some());
    let motors = || circuit.of(&circuit.all).filter(|l| l.motor());
    let mut behind = Behind {
        circuit: &circuit,
        group: tables.group_protection.as_ref().filter(|_| !feeder && motors().count() > 1),
        first: None,
        thinner: None,
        thin_branch: None,
        trunk: false,
        tap: None,
        told: HashSet::new(),
    };
    for n in nets {
        let whole = circuit.with_ways(feed.net(nl, n, &source));
        let mut beyond = None;
        // What the device itself sees, where another one was asked and that matters.
        let mut own = None;
        for (i, group) in trees.groups(wiring, n, sections).iter().enumerate() {
            behind.first.get_or_insert(group.wires[0]);
            let Some(c) = &capacity_of(prj, tables, &s.tag, &group.size, group.cores, group.wires[0], out) else { continue };
            let Ok(of_wire) = Size::parse_us(&group.size) else { continue };
            let size = Sized { cs: &group.size, cores: group.cores, of_wire, capacity: c, fits_all: circuit.fits(c, &whole) };
            let mut see = |trees: &mut Trees| beyond.get_or_insert_with(|| feed.shared_wires(n, &source, &trees.of(prj, nl, n))).clone();
            let same = circuit.same_for_all(c, &whole, group.cores, &group.size);
            #[cfg(test)]
            let same = same.filter(|_| !tests::ONE_BY_ONE.get());
            if let Some(same) = same {
                let paths = whole.unknown.then(|| trees.of(prj, nl, n));
                if let Some(wire) = paths.as_ref().and_then(|paths| feed.open_in((n, i), group, &source, paths)) {
                    out.not_verified(unknown(&s.tag, &group.size), wire);
                }
                let known = paths.filter(|_| out.enlarging).map(|paths| feed.known(n, &source, &paths));
                behind.all(same, &size, &group.wires, &whole, |w| known.as_ref().is_none_or(|k| k.get(w) == Some(&true)), out);
                continue;
            }
            if size.fits_all && !whole.unknown && !below_14_awg(c.basis.size) && circuit.covered(c) {
                group.wires.iter().for_each(|w| behind.wire(*w, &size, &whole, Some(&whole), out));
                continue;
            }
            let (seen, exact) = see(trees);
            let too_much = circuit.need(&whole).is_some_and(|n| c.current + 0.01 < n.alone);
            for wire in &group.wires {
                let mut fed = seen.get(wire).and_then(Option::as_ref);
                if !exact && too_much && fed.is_some_and(|f| f.unknown) {
                    fed = own.get_or_insert_with(|| feed.wires(n, &source, &trees.of(prj, nl, n))).get(wire).and_then(Option::as_ref);
                }
                let fed = fed.map(|f| circuit.with_ways(feed.without(&source, f.clone())));
                behind.wire(*wire, &size, &whole, fed.as_ref(), out);
            }
        }
    }
    let Behind { group, first, thinner, thin_branch, trunk, tap, .. } = behind;
    let Some(first) = first else { return };
    if let Some((_, cs, wire)) = tap {
        out.not_verified(
            IssueText::new(
                tr_const!("{}: not verified, wires for less than its {} A branch off to protective devices or motors, the thinnest {}: a person has to check the rules for taps, the length, the capacity against the device, the protection from damage and the device at the end (NFPA 70, 240.4(E) and 430.53(D))"),
                &[&s.tag, &amps(circuit.rated), &cs],
            ),
            wire,
        );
    }
    // Whatever the wires carry.
    if let Some(text) = circuit.open_motors(&circuit.nearest()) {
        out.not_verified(text, first);
    }
    behind_contacts(&circuit, wiring, &feed, trees, sections, out);
    // 125 % of a motor whose current is not known is not checked, whatever the wires carry.
    let blind = names(motors().filter(|l| l.current.is_none()));
    if !blind.is_empty() {
        out.not_verified(IssueText::new(tr_const!("{}: not verified, current of {} missing"), &[&s.tag, &blind]), first);
    }
    let mut doubtful = false;
    for l in motors() {
        if let Some(text) = l.open.clone().filter(|_| l.current.is_some()) {
            doubtful = true;
            out.not_verified(text, first);
        } else if let Some(text) = l.unclear.clone() {
            out.not_verified(text, first);
        }
    }
    let mut relays = std::mem::take(&mut out.relays);
    let mut tell = |found: Result<Option<IssueText>, IssueText>, wire| match found {
        Err(text) if out.devices.iter().all(|d| d.0 != text) => out.devices.push((text, wire)),
        Ok(Some(text)) => out.not_verified(text, wire),
        _ => {}
    };
    for (i, way) in circuit.all.loads.iter().filter(|(i, _)| circuit.loads[**i].motor()) {
        let relay = way.relay.map(|(p, s)| &prj.pages[p].symbols[s]).or(circuit.motor_switch.then_some(s));
        if let Some(relay) = relay {
            relays.insert(relay.tag.clone());
            tell(overload(prj, tables, relay, &circuit.loads[*i], wiring.overloads.get(&relay.tag)), first);
        }
    }
    // The device itself, once: that of a feeder may follow the capacity of its conductors (430.62(B)).
    let thin = if trunk { thinner } else { thin_branch };
    if let Some(wire) = if feeder { thin } else { Some(first) } {
        // With loads left out the limit is not known either.
        let found = if circuit.all.unknown { circuit.too_large(group).or_else(|text| Ok(Some(text))) } else { circuit.too_large(group) };
        match found {
            // Another current of a motor may allow more.
            Err(_) if doubtful => tell(Ok(Some(IssueText::new(tr_const!("{}: not verified, whether its {} A are right for the motors: the current of one after its table is not known"), &[&s.tag, &amps(circuit.rated)]))), wire),
            Ok(Some(_)) if circuit.all.unknown => tell(Ok(Some(IssueText::new(tr_const!("{}: not verified, whether its {} A are right for the motors: not all that it feeds is known"), &[&s.tag, &amps(circuit.rated)]))), wire),
            found => tell(found, wire),
        }
    }
    out.relays = relays;
    rests_on(&circuit, first, out);
}

/// The wires behind the contacts the device feeds, and whatever else is no load, without another protective device in
/// front of them: which loads they lead to is not followed, so that they have to carry the device.
fn behind_contacts(circuit: &Circuit, wiring: &Wiring, feed: &feed::Feed, trees: &mut Trees, sections: &mut dyn FnMut(usize) -> Rc<Sizes>, out: &mut Loading) {
    let mut small = false;
    for wire in trees.behind_contacts(wiring, feed, sections).iter() {
        let Some(c) = capacity_of(circuit.prj, circuit.tables, circuit.tag(), &wire.size, wire.cores, wire.at, out) else { continue };
        if circuit.covered(&c) {
            continue;
        }
        if below_14_awg(c.basis.size) {
            if let Finding::Open(text) = circuit.too_far(&c, &Fed::default(), &wire.size) {
                if !std::mem::replace(&mut small, true) && !out.small.contains(circuit.tag()) {
                    out.not_verified(text, wire.at);
                }
            }
        } else if let Some(gap) = circuit.tables.undecided(circuit.prj, c.basis.size, wire.cores, |c| circuit.covered(c)) {
            out.undecided(gap, circuit.tag(), wire.at);
        } else {
            let text = tr_const!("{}: not verified, cross-section {} behind {} carries {} A, less than its {} A: where the current goes on to there is not followed");
            out.not_verified(IssueText::new(text, &[&circuit.tag(), &wire.size, &wire.by, &amps(c.current), &amps(circuit.rated)]), wire.at);
        }
    }
}

/// The overload devices no protective device leads to, against their motors.
pub(super) fn other_relays(prj: &Project, tables: &Tables, sources: &Sources, overloads: &HashMap<String, MotorOverload>, out: &mut Loading) {
    let mut others: Vec<&MotorOverload> = overloads.values().filter(|o| !out.relays.contains(&o.device)).collect();
    others.sort_by(|a, b| a.device.cmp(&b.device));
    for o in others {
        // Each goes through the symbols of the project.
        if crate::cancel::cancelled() {
            break;
        }
        let Some(relay) = prj.pages[o.target.0].symbols.iter().find(|s| s.id == o.target.1) else { continue };
        for (tag, _) in &o.motors {
            let symbols = prj.pages.iter().filter(|p| prj.analysed(p)).flat_map(|p| &p.symbols).filter(|s| s.tag == *tag);
            let Some(motor) = symbols.map(|s| Load::new(prj, tables, s, kind_of(prj, s), sources)).find(Load::motor) else { continue };
            match overload(prj, tables, relay, &motor, Some(o)) {
                Err(text) => out.devices.push((text, o.target)),
                Ok(Some(text)) => out.not_verified(text, o.target),
                Ok(None) => {}
            }
        }
    }
}

/// What the results of a circuit rest on that only a person can know. `first`: a wire of it.
fn rests_on(circuit: &Circuit, first: (usize, u64), out: &mut Loading) {
    if circuit.contradicted {
        out.not_verified(IssueText::new(tr_const!("{}: stated that the motors behind it do not run together, but no contactor or switch separates them: they count together"), &[&circuit.tag()]), first);
    } else if let Some((runs, at_device)) = circuit.together {
        let text = match (runs, at_device) {
            (true, true) => tr_const!("{}: the result rests on the statement at the device that the motors behind it run together"),
            (false, _) => tr_const!("{}: the result rests on the statement at the device that the motors behind it do not all run together"),
            (true, false) => tr_const!("{}: the result rests on the statement for the project that the motors behind a protective device run together"),
        };
        out.notes.push((IssueText::new(text, &[&circuit.tag()]), first));
    }
    if let Some(limit) = circuit.output {
        out.notes.push((IssueText::new(tr_const!("{}: the result for its wires rests on the output limit of {} A its part states"), &[&circuit.tag(), &amps(limit)]), first));
    }
    if circuit.motor_switch && any_motor(circuit) {
        let several = circuit.of(&circuit.all).filter(|l| l.motor()).count() > 1;
        out.switches.push((circuit.symbol.id, circuit.symbol.tag.clone(), several, first));
    }
}

/// What a wire feeds is not known.
fn unknown(tag: &str, cs: &str) -> IssueText {
    IssueText::new(
        tr_const!("{}: not verified, what wires {} behind it feed is not known: a ring, parallel wires, a second way, another feed or a protective device fed from an unknown side"),
        &[&tag, &cs],
    )
}

/// The sizes of all wires of a connection, also of those without one.
pub(super) fn all_wires(net: &Net, sized: Sizes) -> Sizes {
    let known: HashSet<(usize, u64)> = sized.iter().map(|w| w.0).collect();
    net.wires.iter().filter(|w| !known.contains(w)).map(|w| (*w, String::new())).chain(sized.iter().cloned()).collect()
}

fn any_motor(circuit: &Circuit) -> bool {
    circuit.of(&circuit.all).any(Load::motor)
}

#[cfg(test)]
mod tests;
