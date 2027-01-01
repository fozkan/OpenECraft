use super::*;
use crate::parts::{FunctionTemplate, PartRef};
use std::cell::Cell;

thread_local! {
    /// Every wire is judged for itself, without [`Circuit::same_for_all`].
    pub(super) static ONE_BY_ONE: Cell<bool> = const { Cell::new(false) };
}

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % n
    }

    fn of<'a>(&mut self, all: &[&'a str]) -> &'a str {
        all[self.below(all.len())]
    }
}

/// Up to nine one-pole breakers, contacts and loads, wired at random: branches, rings, second feeds.
fn circuit(random: &mut Random) -> Project {
    let mut prj = Project::new_default();
    prj.electrical.standards = vec!["nfpa79".into()];
    prj.electrical.conditions.ambient = 30.0;
    prj.electrical.conditions.nfpa.insulation = [None, Some(60), Some(75)][random.below(3)];
    prj.electrical.conditions.nfpa.terminals = [None, Some(60), Some(75)][random.below(3)];
    let mut points: Vec<crate::geom::P> = Vec::new();
    for i in 0..4 + random.below(8) {
        let (key, tag, kind) = match random.below(6) {
            0..3 => ("cb1", format!("-F{i}"), FnKind::Breaker1),
            3 => ("no", format!("-K{i}"), FnKind::No),
            4 => ("lamp", format!("-P{i}"), FnKind::Signal),
            _ => ("heater", format!("-E{i}"), FnKind::Heater),
        };
        let def = prj.symbol(key).unwrap();
        let at = crate::geom::p(40.0 * i as f32, 50.0);
        let pins: Vec<String> = def.pins.iter().map(|x| x.label.to_string()).collect();
        points.extend((0..pins.len()).map(|pin| def.pin_world(pin, at, Default::default(), false)));
        let id = prj.new_id();
        prj.pages[0].symbols.push(SymbolInst { id, sym: key.into(), pos: at, tag: tag.clone(), pins, ..Default::default() });
        let current = if kind == FnKind::Breaker1 { random.of(&["2 A", "10 A", "15 A", "20 A", "30 A"]) } else { random.of(&["", "0.5 A", "8 A", "18 A"]) };
        prj.parts.push(Part { number: tag.clone(), current: current.into(), functions: vec![FunctionTemplate::new(kind, "")], ..Default::default() });
        prj.devices.entry(tag.clone()).or_default().parts.push(PartRef { number: tag, count: 1, ..Default::default() });
    }
    let sizes = [random.of(&["18 AWG", "14 AWG", "12 AWG", "10 AWG"]), random.of(&["18 AWG", "14 AWG", "12 AWG", "10 AWG", ""])];
    for _ in 0..points.len() {
        let (a, b) = (points[random.below(points.len())], points[random.below(points.len())]);
        if !a.same(b) {
            let id = prj.new_id();
            prj.pages[0].wires.push(crate::model::Wire { id, a, b, cross_section: sizes[random.below(2)].into(), ..Default::default() });
        }
    }
    prj
}

/// The protective devices something is said about.
fn told(prj: &Project, one_by_one: bool) -> BTreeSet<String> {
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    ONE_BY_ONE.set(one_by_one);
    let found = loading(prj, &nl, &open, &crate::netlist::cored(prj, &nl, &open), &[], false);
    ONE_BY_ONE.set(false);
    let texts: Vec<String> = found.unknown.iter().chain(&found.devices).map(|x| x.0.text()).collect();
    let mut out: BTreeSet<String> = found.thin.iter().map(|o| o.device.clone()).collect();
    out.extend(found.undecided.values().flat_map(|x| x.0.iter().cloned()));
    let tags = prj.pages[0].symbols.iter().map(|s| &s.tag).filter(|t| t.starts_with("-F"));
    out.extend(tags.filter(|t| texts.iter().any(|x| x.starts_with(&format!("{t}: ")) || x.contains(&format!("behind {t} ")))).cloned());
    out
}

/// Judging all wires of a size at once leaves no device without a message that has one where each wire is judged.
#[test]
fn the_fast_way_never_leaves_a_device_without_a_message() {
    let mut said = 0;
    for seed in 1..=6000u64 {
        let prj = circuit(&mut Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)));
        let (fast, slow) = (told(&prj, false), told(&prj, true));
        assert_eq!(fast, slow, "seed {seed}");
        said += fast.len();
    }
    assert!(said > 6000, "{said}");
}
