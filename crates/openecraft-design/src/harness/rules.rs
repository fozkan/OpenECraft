//! The routing rules ([`RouteRule`]) on the wires of the harnesses: a step can lead a wire through a segment of a stored
//! topology or keep it out of one ([`RouteStep::Segment`]). The rules of the cable ducts are in [`crate::panel::route_rules`].

use super::{joined, Harness, HarnessWire, Wired};
use crate::issue::{Issue, Severity};
use crate::model::harness::Segment;
use crate::model::routing3d::{same_wire, RouteKind, RouteRule, RouteStep, Take};
use crate::model::Project;
use crate::panel::network::class_of_net;
use crate::panel::route_rules::{names, object_name, some, Step};
use openecraft_i18n::tr_fmt;
use std::collections::BTreeSet;

/// The steps of the rules for one wire of a harness.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WireSteps {
    /// Those of the highest rule first; the object of a step is its segment.
    pub steps: Vec<Step>,
    /// General rules only: they do not say from which end of a wire their segments count.
    pub either_way: bool,
}

/// The segment with the ID `id` and its harness.
pub fn segment(prj: &Project, id: u64) -> Option<(&Harness, &Segment)> {
    prj.harnesses.iter().find_map(|h| h.segments.iter().find(|s| s.id == id && id != 0).map(|s| (h, s)))
}

/// The segment `id` as a message names it.
pub fn segment_text(prj: &Project, id: u64) -> Option<String> {
    segment(prj, id).map(|(h, s)| tr_fmt!("segment {} of the harness {}", s.name, h.tag))
}

fn steps_of(r: &RouteRule) -> impl DoubleEndedIterator<Item = Step> + '_ {
    r.steps.iter().enumerate().filter_map(|(index, s)| match s {
        RouteStep::Segment { take, segment } => Some(Step { rule: r.id, index, take: *take, object: *segment, at: 0.0, below: false }),
        _ => None,
    })
}

/// The key of the wire in the rules: its two ends.
fn key_of(w: &HarnessWire) -> String {
    format!("{}|{}", joined(&w.from), joined(&w.to))
}

fn applies(prj: &Project, r: &RouteRule, w: &HarnessWire) -> bool {
    match r.wire() {
        Some(key) => w.cable.is_empty() && same_wire(key.as_str(), &key_of(w)),
        None => names(r, if w.cable.is_empty() { RouteKind::Wire } else { RouteKind::Cable }, &w.potential, class_of_net(prj, &w.net)),
    }
}

/// The steps for each of the `wires` of the harness `h`, none at all when no rule names a segment of it.
pub fn steps(prj: &Project, h: &Harness, wires: &[HarnessWire]) -> Vec<WireSteps> {
    let own = |s: &Step| h.segments.iter().any(|x| x.id == s.object);
    let rules: Vec<&RouteRule> = prj.layout.route_rules.iter().filter(|r| steps_of(r).any(|s| own(&s))).collect();
    if h.nodes.is_empty() || rules.is_empty() {
        return Vec::new();
    }
    let of = |w: &HarnessWire| {
        let mut out = WireSteps { steps: Vec::new(), either_way: true };
        for r in rules.iter().filter(|r| applies(prj, r, w)) {
            out.either_way &= r.wire().is_none();
            // A rule written for the wire the other way round has its steps turned round too.
            match r.wire() {
                Some(key) if key.as_str() != key_of(w) => out.steps.extend(steps_of(r).rev().filter(own)),
                _ => out.steps.extend(steps_of(r).filter(own)),
            }
        }
        out
    };
    wires.iter().map(of).collect()
}

/// The wires that run in a harness with a stored topology, by their ends, with the tag of the harness.
pub fn bundled(prj: &Project, an: &dyn Wired) -> Vec<(String, String)> {
    let stored = prj.harnesses.iter().filter(|h| !h.nodes.is_empty());
    stored.flat_map(|h| an.harness_wires(prj, h).iter().filter(|w| w.cable.is_empty()).map(|w| (key_of(w), h.tag.clone())).collect::<Vec<_>>()).collect()
}

/// The problems of the steps that name segments, and of those that name a cable duct, routing path or door crossing for a wire that runs in a harness only
/// (`bundled`: [`bundled`]).
pub fn problems(prj: &Project, an: &dyn Wired, bundled: &[(String, String)]) -> Vec<Issue> {
    let mut out = Vec::new();
    let number = |id: u64| prj.layout.route_rules.iter().position(|r| r.id == id).map(|n| n + 1);
    for (n, r) in prj.layout.route_rules.iter().enumerate() {
        let n = n + 1;
        let mut say = |issue: Issue, step: usize, what: &str| out.push(issue.about([r.id]).discriminated(format!("step {step}{what}")));
        for s in steps_of(r) {
            let step = s.index + 1;
            let Some((h, seg)) = segment(prj, s.object) else {
                say(crate::issue!(Severity::Warning, None, "Routing rule {}: the harness segment of step {} is gone, the step is skipped", n, step), step, "");
                continue;
            };
            let wires = an.harness_wires(prj, h);
            let led: Vec<usize> = (0..wires.len()).filter(|&i| applies(prj, r, &wires[i])).collect();
            if led.is_empty() {
                say(crate::issue!(Severity::Warning, None, "Routing rule {}: nothing it applies to runs in the harness {}, step {} is skipped", n, h.tag, step), step, "");
                continue;
            }
            let name = segment_text(prj, s.object).unwrap_or_default();
            if seg.closed && s.take == Take::Through {
                say(crate::issue!(Severity::Warning, None, "Routing rule {}: the {} is closed, step {} is skipped", n, name, step), step, "");
                continue;
            }
            let t = an.harness_topology(prj, h);
            let skipped: Vec<(usize, Option<usize>)> = t.skipped.iter().filter(|(_, x, _)| (x.rule, x.index) == (r.id, s.index)).map(|(w, _, by)| (*w, by.and_then(number))).collect();
            for higher in skipped.iter().filter_map(|(_, by)| *by).collect::<BTreeSet<_>>() {
                say(crate::issue!(Severity::Info, None, "Routing rule {}: step {} is overruled by routing rule {}", n, step, higher), step, &format!(" overruled {higher}"));
            }
            let none: Vec<String> = skipped.iter().filter(|(_, by)| by.is_none()).map(|(w, _)| key_of(&wires[*w]).replace('|', " – ")).collect();
            if !none.is_empty() {
                say(crate::issue!(Severity::Warning, None, "Routing rule {}: step {} is skipped, there is no such way ({}) for {}", n, step, name, some(&none)), step, "");
            }
        }
        let Some(key) = r.wire().filter(|_| r.objects().next().is_some()) else { continue };
        let in_wiring = an.wiring().iter().any(|w| w.bundled.is_none() && same_wire(key.as_str(), &format!("{}|{}", w.from, w.to)));
        if let Some((_, tag)) = bundled.iter().find(|(k, _)| !in_wiring && same_wire(k, key.as_str())) {
            // One that is gone is reported as that.
            for (index, ..) in r.objects().filter(|(.., o)| object_name(&prj.layout, *o).is_some()) {
                let step = index + 1;
                say(crate::issue!(Severity::Warning, None, "Routing rule {}: the wire {} runs in the harness {}, step {} names a cable duct, routing path or door crossing and is skipped", n, key.as_str().replace('|', " – "), tag, step), step, " in a harness");
            }
        }
    }
    out
}
