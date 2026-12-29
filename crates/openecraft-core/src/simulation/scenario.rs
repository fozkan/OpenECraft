//! Scenarios: steps written as text, played on a circuit, and what they found.
//!
//! A step per line or separated by `;`:
//!
//! ```text
//! press -S1                  set -S1 on
//! release -S1                set -S1 off
//! wait 0.5                   seconds; also `wait 500 ms`
//! expect -K1 on              on, off, works (lit, running, energised) or idle
//! expect -M1 current > 1.5   voltage in V, current in A or power in W, `>` or `<`
//! set Start on               a variable of the PLC, by name or address: forced
//! set Level 13824            … to a number
//! free Start                 lets a forced input or output go
//! expect Motor on            a variable of the PLC: on, off
//! expect Count = 3           … or its number, also `>` and `<`
//! fault -M1 short            a fault in a device: short, open or earth
//! repair -M1                 … and its end
//! expect -M1 forward         the direction of a motor: forward or reverse
//! ```
//!
//! A scenario, and one call that plays steps, simulates at most [`MAX_TIME`].

use super::circuit::Circuit;
use super::plc::{PlcError, ScanRequest, Variable};
use super::run::{Advance, Run};
use super::st::Value;
use crate::issue::{Issue, Severity};
use crate::model::simulation::{Expected, Fault, Quantity, Step};
use openecraft_i18n::tr_fmt;

/// The time one call or scenario may simulate, s: all its waits together. As long as the
/// slowest motion a project may have.
pub const MAX_TIME: f64 = 3600.0;
/// What one call or scenario may compute ([`Run::allow`]): about ten seconds. The PLC of a
/// project of 5,000 pages runs for more than a minute of simulated time with it, that of the
/// examples for the whole [`MAX_TIME`] even in cycles of 1 ms.
const MAX_WORK: u64 = 1_000_000_000;
/// The largest number of a step: what a REAL of a PLC holds.
const MAX_NUMBER: f64 = f32::MAX as f64;

/// Why a step failed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Failure {
    /// No device of the circuit has the tag.
    Unknown,
    /// Only its coil moves the device.
    Fixed,
    /// The device is not in the expected state.
    State,
    /// The value found instead of the expected one.
    Value(f64),
    /// The simulated time goes beyond [`MAX_TIME`] with it: it and the steps after it are
    /// not played.
    TooLong,
    /// The circuit and the program of the PLC computed too much: the time stopped within
    /// it, the steps after it are not played.
    TooMuch,
}

impl Failure {
    /// The simulation ends with the step instead of playing on.
    pub fn ends(self) -> bool {
        matches!(self, Failure::TooLong | Failure::TooMuch)
    }
}

/// A step that was played.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Played {
    /// The time after the step, s.
    pub time: f64,
    pub failure: Option<Failure>,
}

pub struct Outcome {
    /// Per step; fewer when one ended the simulation ([`Failure::ends`]).
    pub steps: Vec<Played>,
    /// The circuit after the last step.
    pub run: Run,
}

impl Outcome {
    pub fn passed(&self) -> bool {
        self.steps.iter().all(|s| s.failure.is_none())
    }
}

/// What is measured at a device.
pub fn measured(run: &Run, device: usize, quantity: Quantity) -> f64 {
    match quantity {
        Quantity::Voltage => run.device_voltage(device),
        Quantity::Current => run.device_current(device),
        Quantity::Power => run.device_power(device),
    }
}

fn expect(run: &Run, device: usize, state: Expected) -> Option<Failure> {
    let met = match state {
        Expected::On => run.is_on(device),
        Expected::Off => !run.is_on(device),
        Expected::Works => run.device_works(device),
        Expected::Idle => !run.device_works(device),
        Expected::Forward => run.device_rotation(device) == Some(true),
        Expected::Reverse => run.device_rotation(device) == Some(false),
        Expected::Above(q, limit) => {
            let found = measured(run, device, q);
            return (found <= limit).then_some(Failure::Value(found));
        }
        Expected::Below(q, limit) => {
            let found = measured(run, device, q);
            return (found >= limit).then_some(Failure::Value(found));
        }
        // As a number a device is 1 while it is on.
        Expected::Is(_) | Expected::More(_) | Expected::Less(_) => return expect_number(f64::from(u8::from(run.is_on(device))), state),
    };
    (!met).then_some(Failure::State)
}

fn expect_number(found: f64, state: Expected) -> Option<Failure> {
    let met = match state {
        Expected::Is(wanted) => (found - wanted).abs() < 1e-6,
        Expected::More(limit) | Expected::Above(_, limit) => found > limit,
        Expected::Less(limit) | Expected::Below(_, limit) => found < limit,
        _ => true,
    };
    (!met).then_some(Failure::Value(found))
}

/// What a variable of the PLC is expected to be.
fn expect_variable(run: &Run, variable: Variable, state: Expected) -> Option<Failure> {
    let value = run.variable_value(variable);
    match state {
        Expected::On | Expected::Works => (!value.truth()).then_some(Failure::State),
        Expected::Off | Expected::Idle => value.truth().then_some(Failure::State),
        _ => expect_number(value.number(), state),
    }
}

/// What a motion is expected to be: on at the end of its way, off at its start, a
/// number the percent of the way.
fn expect_motion(run: &Run, motion: usize, state: Expected) -> Option<Failure> {
    let percent = run.position(motion) * 100.0;
    let met = match state {
        Expected::On | Expected::Works => percent >= 100.0 - 1e-6,
        Expected::Off | Expected::Idle => percent <= 1e-6,
        Expected::Forward => run.direction(motion) == 1,
        Expected::Reverse => run.direction(motion) == -1,
        _ => return expect_number(percent, state),
    };
    (!met).then_some(Failure::State)
}

/// Sets a variable of the PLC by hand.
fn set_variable(run: &mut Run, name: &str, value: Value) -> Option<Failure> {
    match run.variable(name) {
        Some(v) => {
            run.set_variable(v, value);
            None
        }
        None => Some(Failure::Unknown),
    }
}

/// Plays one step that takes no time on a running simulation.
fn apply(run: &mut Run, step: &Step) -> Option<Failure> {
    match step {
        // `play_more` lets the time pass.
        Step::Wait(_) => None,
        Step::Set { device, on } => match (run.circuit().find_device(device), run.circuit().motion(device)) {
            (Some(d), _) => (!run.operate(d, *on)).then_some(Failure::Fixed),
            (None, Some(m)) => {
                run.set_position(m, f64::from(u8::from(*on)));
                None
            }
            (None, None) => set_variable(run, device, Value::Bool(*on)),
        },
        Step::Expect { device, state } => match (run.circuit().find_device(device), run.circuit().motion(device), run.variable(device)) {
            (Some(d), _, _) => expect(run, d, *state),
            (None, Some(m), _) => expect_motion(run, m, *state),
            (None, None, Some(v)) => expect_variable(run, v, *state),
            (None, None, None) => Some(Failure::Unknown),
        },
        Step::Value { variable, value } => match run.circuit().motion(variable) {
            Some(m) => {
                run.set_position(m, value / 100.0);
                None
            }
            None => set_variable(run, variable, Value::Real(*value)),
        },
        Step::Fault { device, fault } => match run.circuit().find_device(device) {
            Some(d) => {
                run.set_fault(d, *fault);
                None
            }
            None => Some(Failure::Unknown),
        },
        Step::Free(variable) => match run.variable(variable) {
            Some(Variable::Point(point)) => {
                run.force(point, None);
                None
            }
            Some(Variable::Slot(_)) => None,
            None => Some(Failure::Unknown),
        },
    }
}

/// Plays the steps on the circuit at rest.
pub fn play(circuit: Circuit, steps: &[Step]) -> Outcome {
    play_with(circuit, steps, &mut |_| {})
}

/// Plays the steps and shows `seen` the circuit at rest, after every change while
/// time passes and after every step: what a recorder needs.
pub fn play_with(circuit: Circuit, steps: &[Step], seen: &mut dyn FnMut(&Run)) -> Outcome {
    play_on(Run::new(circuit), steps, &mut |_| Err(PlcError::new(openecraft_i18n::tr("No PLC is linked to the simulation"))), seen)
}

/// Answers a cycle of a PLC outside the simulation: its outputs for what it reads.
pub type Scan<'a> = dyn FnMut(&ScanRequest) -> Result<Vec<Value>, PlcError> + 'a;

/// [`play_with`] on a run made beforehand: `scan` answers the cycles of a PLC outside
/// the simulation ([`Run::linked`]).
pub fn play_on(mut run: Run, steps: &[Step], scan: &mut Scan, seen: &mut dyn FnMut(&Run)) -> Outcome {
    seen(&run);
    let steps = play_more(&mut run, steps, scan, seen);
    Outcome { steps, run }
}

/// Plays the steps on a simulation from where it is, within [`MAX_TIME`] and what one call
/// may compute; a step beyond them is the last one played ([`Failure::ends`]).
pub fn play_more(run: &mut Run, steps: &[Step], scan: &mut Scan, seen: &mut dyn FnMut(&Run)) -> Vec<Played> {
    play_within(run, steps, MAX_WORK, scan, seen)
}

fn play_within(run: &mut Run, steps: &[Step], work: u64, scan: &mut Scan, seen: &mut dyn FnMut(&Run)) -> Vec<Played> {
    let mut played = Vec::new();
    let mut waited = 0.0;
    run.allow(work);
    for step in steps {
        let failure = match step {
            Step::Wait(seconds) => {
                waited += seconds.max(0.0);
                if within(waited) {
                    let end = run.time() + seconds.max(0.0);
                    while let Advance::Scan(request) = run.advance_until_scan(end, seen) {
                        let outputs = scan(&request);
                        run.complete_scan(outputs, seen);
                    }
                    run.exhausted().then_some(Failure::TooMuch)
                } else {
                    Some(Failure::TooLong)
                }
            }
            _ => apply(run, step),
        };
        seen(run);
        played.push(Played { time: run.time(), failure });
        if failure.is_some_and(Failure::ends) {
            break;
        }
    }
    run.allow_all();
    played
}

/// The waits of a call or scenario together may take this long.
fn within(waited: f64) -> bool {
    waited <= MAX_TIME + 1e-6
}

/// Why the steps were not played to the end, naming the step that ended them.
pub fn ended(steps: &[Step], played: &[Played]) -> Option<String> {
    let last = played.last()?;
    let text = step_text(steps.get(played.len() - 1)?);
    match last.failure? {
        Failure::TooLong => Some(too_long(&text)),
        Failure::TooMuch => Some(tr_fmt!("The simulation stopped at {} s in the step {}: the circuit and the program of the PLC have too much to compute. Wait for a shorter time or give the PLC a longer cycle", rounded(last.time), text)),
        _ => None,
    }
}

fn too_long(step: &str) -> String {
    tr_fmt!("With the step {} the simulated time is longer than the {} s one call or scenario may take", step, MAX_TIME)
}

const QUANTITIES: [(&str, Quantity); 3] = [("voltage", Quantity::Voltage), ("current", Quantity::Current), ("power", Quantity::Power)];

const FAULTS: [(&str, Fault); 4] = [("short", Fault::Short), ("open", Fault::Open), ("earth", Fault::Earth), ("blocked", Fault::Blocked)];

/// The word of a fault in the steps.
pub fn fault_name(fault: Fault) -> &'static str {
    FAULTS.iter().find(|(_, x)| *x == fault).map_or("", |(name, _)| name)
}

fn quantity_name(q: Quantity) -> &'static str {
    QUANTITIES.iter().find(|(_, x)| *x == q).map_or("", |(name, _)| name)
}

/// A number of a step as text; a very large one with its power of ten.
struct Amount<'a>(&'a f64);

impl std::fmt::Display for Amount<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        if self.0.abs() >= 1e15 { write!(f, "{:e}", self.0) } else { write!(f, "{}", self.0) }
    }
}

/// A step as text.
pub fn step_text(step: &Step) -> String {
    match step {
        Step::Set { device, on } => format!("set {device} {}", if *on { "on" } else { "off" }),
        Step::Wait(seconds) => format!("wait {}", Amount(seconds)),
        Step::Expect { device, state } => match state {
            Expected::On => format!("expect {device} on"),
            Expected::Off => format!("expect {device} off"),
            Expected::Works => format!("expect {device} works"),
            Expected::Idle => format!("expect {device} idle"),
            Expected::Forward => format!("expect {device} forward"),
            Expected::Reverse => format!("expect {device} reverse"),
            Expected::Above(q, v) => format!("expect {device} {} > {}", quantity_name(*q), Amount(v)),
            Expected::Below(q, v) => format!("expect {device} {} < {}", quantity_name(*q), Amount(v)),
            Expected::Is(v) => format!("expect {device} = {}", Amount(v)),
            Expected::More(v) => format!("expect {device} > {}", Amount(v)),
            Expected::Less(v) => format!("expect {device} < {}", Amount(v)),
        },
        Step::Value { variable, value } => format!("set {variable} {}", Amount(value)),
        Step::Free(variable) => format!("free {variable}"),
        Step::Fault { device, fault: Some(fault) } => format!("fault {device} {}", fault_name(*fault)),
        Step::Fault { device, fault: None } => format!("repair {device}"),
    }
}

/// The steps as text, one per line.
pub fn format(steps: &[Step]) -> String {
    steps.iter().map(step_text).collect::<Vec<_>>().join("\n")
}

fn number(text: &str) -> Option<f64> {
    text.replace(',', ".").parse().ok().filter(|v: &f64| !v.is_nan())
}

/// A time in seconds: `0.5`, `0.5s`, `500ms`.
fn seconds(text: &str) -> Option<f64> {
    let (value, per_second) = match text.strip_suffix("ms") {
        Some(v) => (v, 1000.0),
        None => (text.strip_suffix('s').unwrap_or(text), 1.0),
    };
    number(value).filter(|v| *v >= 0.0).map(|v| v / per_second)
}

fn expected(words: &[&str]) -> Option<Expected> {
    Some(match words {
        ["on"] => Expected::On,
        ["off"] => Expected::Off,
        ["=", value] => Expected::Is(number(value)?),
        [">" | ">=", value] => Expected::More(number(value)?),
        ["<" | "<=", value] => Expected::Less(number(value)?),
        ["works"] => Expected::Works,
        ["idle"] => Expected::Idle,
        ["forward"] => Expected::Forward,
        ["reverse"] => Expected::Reverse,
        [quantity, op, value] => {
            let q = QUANTITIES.iter().find(|(name, _)| name == quantity)?.1;
            let v = number(value)?;
            match *op {
                ">" | ">=" => Expected::Above(q, v),
                "<" | "<=" => Expected::Below(q, v),
                _ => return None,
            }
        }
        _ => return None,
    })
}

fn parse_step(line: &str) -> Option<Step> {
    let lower = line.to_lowercase();
    let words: Vec<&str> = line.split_whitespace().collect();
    // The words of the language in lower case, the tags as written.
    let keys: Vec<&str> = lower.split_whitespace().collect();
    let device = || words.get(1).map(|w| w.to_string());
    let tag = || words.get(1).map(|w| crate::model::device_ref::DeviceText::from(*w));
    Some(match keys[..] {
        ["press", _] => Step::Set { device: tag()?, on: true },
        ["release", _] => Step::Set { device: tag()?, on: false },
        ["set", _, "on"] => Step::Set { device: tag()?, on: true },
        ["set", _, "off"] => Step::Set { device: tag()?, on: false },
        ["set", _, value] => Step::Value { variable: device()?, value: number(value)? },
        ["free", _] => Step::Free(device()?),
        ["fault", _, kind] => Step::Fault { device: tag()?, fault: Some(FAULTS.iter().find(|(name, _)| *name == kind)?.1) },
        ["repair", _] => Step::Fault { device: tag()?, fault: None },
        ["wait", time] => Step::Wait(seconds(time)?),
        ["wait", value, unit @ ("s" | "ms")] => Step::Wait(seconds(&format!("{value}{unit}"))?),
        ["expect", _, ..] => Step::Expect { device: tag()?, state: expected(&keys[2..])? },
        _ => return None,
    })
}

/// The number a step sets a variable to or compares with.
fn number_of(step: &Step) -> Option<f64> {
    match step {
        Step::Value { value, .. } => Some(*value),
        Step::Expect { state: Expected::Above(_, v) | Expected::Below(_, v) | Expected::Is(v) | Expected::More(v) | Expected::Less(v), .. } => Some(*v),
        _ => None,
    }
}

/// The steps of a text: one per line or separated by `;`; lines starting with `#`
/// are comments. Refused with the step: one that cannot be read, a number no PLC holds
/// and waits that together take longer than [`MAX_TIME`].
pub fn parse(text: &str) -> Result<Vec<Step>, String> {
    let mut waited = 0.0;
    let mut read = |line: &str| {
        let step = parse_step(line).ok_or_else(|| tr_fmt!("Cannot read the simulation step: {}", line))?;
        if number_of(&step).is_some_and(|v| v.abs() > MAX_NUMBER) {
            return Err(tr_fmt!("The number of the simulation step is too large: {}", line));
        }
        if let Step::Wait(seconds) = &step {
            waited += seconds;
            if !within(waited) {
                return Err(too_long(line));
            }
        }
        Ok(step)
    };
    text.split([';', '\n']).map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(&mut read).collect()
}

/// A number with three significant digits.
pub fn rounded(v: f64) -> String {
    let digits = match v.abs() {
        a if a >= 100.0 => 0,
        a if a >= 10.0 => 1,
        a if a >= 1.0 => 2,
        _ => 3,
    };
    let text = format!("{v:.digits$}");
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text }
}

/// The device a step names.
pub fn device_of(step: &Step) -> Option<&str> {
    match step {
        Step::Set { device, .. } | Step::Expect { device, .. } | Step::Fault { device, .. } => Some(device),
        Step::Value { variable, .. } | Step::Free(variable) => Some(variable),
        Step::Wait(_) => None,
    }
}

/// The failure of a step of the scenario `name` as an issue of the project check;
/// `n` counts the steps from one.
pub fn failure_issue(name: &str, n: usize, step: &Step, failure: Failure, target: Option<(usize, u64)>) -> Issue {
    let w = Severity::Warning;
    let device = device_of(step).unwrap_or_default();
    let state = match step {
        Step::Expect { state, .. } => Some(*state),
        _ => None,
    };
    let found = match failure {
        Failure::Value(v) => rounded(v),
        _ => String::new(),
    };
    match (failure, state) {
        (Failure::TooLong, _) => crate::issue!(w, target, "Simulation {}, step {}: {} goes beyond the {} s a scenario may take; the steps from here on are not played", name, n, step_text(step), MAX_TIME),
        (Failure::TooMuch, _) => crate::issue!(w, target, "Simulation {}, step {}: stopped within {}, the circuit and the program of the PLC have too much to compute; the steps after it are not played", name, n, step_text(step)),
        (Failure::Unknown, _) => crate::issue!(w, target, "Simulation {}, step {}: {} is not a device of the circuit", name, n, device),
        (Failure::Fixed, _) | (_, None) => crate::issue!(w, target, "Simulation {}, step {}: {} cannot be operated by hand", name, n, device),
        (_, Some(Expected::On)) => crate::issue!(w, target, "Simulation {}, step {}: {} is off, expected on", name, n, device),
        (_, Some(Expected::Off)) => crate::issue!(w, target, "Simulation {}, step {}: {} is on, expected off", name, n, device),
        (_, Some(Expected::Works)) => crate::issue!(w, target, "Simulation {}, step {}: {} does not work, expected to work", name, n, device),
        (_, Some(Expected::Idle)) => crate::issue!(w, target, "Simulation {}, step {}: {} works, expected not to work", name, n, device),
        (_, Some(Expected::Forward)) => crate::issue!(w, target, "Simulation {}, step {}: {} does not turn forward", name, n, device),
        (_, Some(Expected::Reverse)) => crate::issue!(w, target, "Simulation {}, step {}: {} does not turn in reverse", name, n, device),
        (_, Some(Expected::Is(v))) => crate::issue!(w, target, "Simulation {}, step {}: {} is {}, expected {}", name, n, device, found, rounded(v)),
        (_, Some(Expected::More(v))) => crate::issue!(w, target, "Simulation {}, step {}: {} is {}, expected more than {}", name, n, device, found, rounded(v)),
        (_, Some(Expected::Less(v))) => crate::issue!(w, target, "Simulation {}, step {}: {} is {}, expected less than {}", name, n, device, found, rounded(v)),
        (_, Some(Expected::Above(Quantity::Voltage, v))) => crate::issue!(w, target, "Simulation {}, step {}: the voltage of {} is {} V, expected more than {} V", name, n, device, found, rounded(v)),
        (_, Some(Expected::Below(Quantity::Voltage, v))) => crate::issue!(w, target, "Simulation {}, step {}: the voltage of {} is {} V, expected less than {} V", name, n, device, found, rounded(v)),
        (_, Some(Expected::Above(Quantity::Current, v))) => crate::issue!(w, target, "Simulation {}, step {}: the current of {} is {} A, expected more than {} A", name, n, device, found, rounded(v)),
        (_, Some(Expected::Below(Quantity::Current, v))) => crate::issue!(w, target, "Simulation {}, step {}: the current of {} is {} A, expected less than {} A", name, n, device, found, rounded(v)),
        (_, Some(Expected::Above(Quantity::Power, v))) => crate::issue!(w, target, "Simulation {}, step {}: the power of {} is {} W, expected more than {} W", name, n, device, found, rounded(v)),
        (_, Some(Expected::Below(Quantity::Power, v))) => crate::issue!(w, target, "Simulation {}, step {}: the power of {} is {} W, expected less than {} W", name, n, device, found, rounded(v)),
    }
}

#[cfg(test)]
mod tests;
