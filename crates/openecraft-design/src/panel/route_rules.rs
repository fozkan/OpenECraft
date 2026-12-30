//! The ordered list of routing rules ([`RouteRule`], roadmap 2.27) followed by the wires of
//! the panel wiring and the cables of the 3D routing: which steps hold for a wire or cable, by
//! their priority, the way that keeps as many of them as there is one for, and what is reported
//! of the others.
//!
//! A rule names one wire or, as a general rule, a potential, a class, all cables or all wires. A
//! step of a general rule holds where its duct or path is in the line-up (or room) the wire or
//! cable runs through; the others have nothing to do with it. A rule that lays a route by hand
//! ([`by_hand`]) stands alone: those below it add nothing, unless one above it leads the route.
//!
//! A step may also name a crossing of a door hinge ([`DoorCrossing`]). It is no part of the way through the ducts: it
//! chooses where what goes to that leaf of the door crosses ([`super::crossings::taken`]), also for what is laid by hand
//! in the cabinet.

use super::network::{class_of_net, Steps};
use super::{doors, item_box, lineup_of, lineups, positions, Enclosure, Face, ItemKind, Layout, RoutedWire};
use crate::geom::P;
use crate::issue::{Issue, Severity};
use crate::model::routing3d::{same_wire, Class, DoorCrossing, PathKind, RouteKind, RouteRule, RouteStep, RuleTarget, Take};
use crate::model::Project;
use crate::panel::EnclosureExt;
use crate::parts::vec3::{add, dist, dot, scale, sub, V3};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{HashMap, HashSet};

/// A step of a rule for one wire or cable.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Step {
    /// Id of the rule.
    pub rule: u64,
    /// Which step of the rule, from 0.
    pub index: usize,
    pub take: Take,
    pub object: u64,
    /// Where its rule comes along the way, from the start (0) to the end (1): in this order the
    /// ducts and paths of several rules are run through. 0: in the order of the list.
    #[serde(skip)]
    pub at: f32,
    /// Its rule is below the one that lays the route by hand.
    #[serde(skip)]
    pub below: bool,
}

/// How the routing rules led a wire.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Ruled {
    /// Steps of rules hold for its way: it is laid through the cable ducts.
    pub led: bool,
    /// The steps that do not, with the rule that overrules them (`None`: there is no such way).
    pub skipped: Vec<(Step, Option<u64>)>,
    /// The steps that decided which crossings of a door it takes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub crossings: Vec<Step>,
}

impl Ruled {
    pub fn is_empty(&self) -> bool {
        !self.led && self.skipped.is_empty() && self.crossings.is_empty()
    }

    /// With what the rules made of another part of its way.
    pub fn add(&mut self, other: Ruled) {
        self.led |= other.led;
        self.skipped.extend(other.skipped);
        self.crossings.extend(other.crossings);
    }
}

/// The rules by what they apply to.
pub struct WireRules<'a> {
    layout: &'a Layout,
    /// The rules for one wire by its ends, by their place in the list.
    of: HashMap<[&'a str; 2], Vec<usize>>,
    general: Vec<usize>,
    /// Where the ducts and paths are; empty without a general rule.
    places: Places,
    lineup: Vec<usize>,
    pos: Vec<V3>,
    /// The door crossings a rule names.
    crossings: HashSet<u64>,
}

/// What crosses a door hinge, for [`WireRules::crossing_steps`].
#[derive(Clone, Copy)]
pub enum Laying<'a> {
    /// A wire between these ends.
    Wire(&'a str, &'a str),
    /// A cable, or a core of one.
    Cable,
}

/// A wire the rules are asked for.
pub struct RuledWire<'a> {
    pub from: &'a str,
    pub to: &'a str,
    pub potential: &'a str,
    pub class: Class,
    pub enclosures: (usize, usize),
    /// Where it comes down to the mounting plate at its ends.
    pub at: (P, P),
    /// It can be led at all ([`can_be_led`]): a general rule has nothing to do with it otherwise.
    pub usable: bool,
}

/// The ends of a wire in one order, whichever is the source.
fn ends<'a>(a: &'a str, b: &'a str) -> [&'a str; 2] {
    if a <= b { [a, b] } else { [b, a] }
}

/// The rule applies to a wire or cable of this potential and class; never for a rule for one
/// wire. `potential` of a cable: the one all its cores carry, empty for several.
pub(crate) fn names(r: &RouteRule, kind: RouteKind, potential: &str, class: Class) -> bool {
    kind != RouteKind::Tube
        && match &r.applies_to {
            RuleTarget::Route(_) => false,
            RuleTarget::Potential(p) => !p.is_empty() && p == potential,
            RuleTarget::Class(c) => *c == class,
            RuleTarget::Cables => kind == RouteKind::Cable,
            RuleTarget::Wires => kind == RouteKind::Wire,
        }
}

/// The place in the list of the rule that lays the route `key` by hand: it has control points in the cabinet or follows
/// another one.
pub fn by_hand(layout: &Layout, key: &str) -> Option<usize> {
    layout.route_rules.iter().position(|r| r.stands_alone() && r.route().is_some_and(|k| *k == *key))
}

fn steps_of(r: &RouteRule) -> impl DoubleEndedIterator<Item = Step> + '_ {
    r.objects().map(|(index, take, object)| Step { rule: r.id, index, take, object, at: 0.0, below: false })
}

impl<'a> WireRules<'a> {
    pub fn new(layout: &'a Layout) -> WireRules<'a> {
        let mut of: HashMap<[&str; 2], Vec<usize>> = HashMap::new();
        let mut general = Vec::new();
        for (n, r) in layout.route_rules.iter().enumerate() {
            match r.wire() {
                None if r.route().is_none() => general.push(n),
                None => {}
                Some(key) => {
                    if let Some((a, b)) = key.as_str().split_once('|') {
                        of.entry(ends(a, b)).or_default().push(n);
                    }
                }
            }
        }
        let on_doors = || layout.enclosures.iter().flat_map(|e| &e.door_crossings);
        let named = |id: &u64| on_doors().any(|c| c.id == *id);
        let crossings = if on_doors().next().is_none() { HashSet::new() } else { layout.route_rules.iter().flat_map(|r| r.objects()).map(|(.., object)| object).filter(named).collect() };
        let mut rules = WireRules { layout, of, general, places: Places::default(), lineup: Vec::new(), pos: Vec::new(), crossings };
        if !rules.general.is_empty() {
            rules.places = Places::new(layout, layout.route_rules.iter().flat_map(|r| r.objects()).map(|(.., object)| object));
            rules.lineup = vec![0; layout.enclosures.len()];
            for (k, lu) in lineups(layout).iter().enumerate() {
                lu.iter().for_each(|&ei| rules.lineup[ei] = k);
            }
            rules.pos = positions(layout);
        }
        rules
    }

    pub fn is_empty(&self) -> bool {
        self.of.is_empty() && self.general.is_empty()
    }

    /// Rule `n` of the list may apply to the wire, wherever its ducts and paths are.
    pub fn applies(&self, n: usize, from: &str, to: &str, potential: &str, class: impl FnOnce() -> Class) -> bool {
        let r = &self.layout.route_rules[n];
        match &r.applies_to {
            RuleTarget::Route(_) => self.of.get(&ends(from, to)).is_some_and(|of| of.contains(&n)),
            RuleTarget::Class(_) => names(r, RouteKind::Wire, potential, class()),
            _ => names(r, RouteKind::Wire, potential, Class::default()),
        }
    }

    /// The steps that name door crossings for what is laid (`potential` of a cable: the one all its cores carry, empty
    /// for several), those of the highest rule first.
    pub fn crossing_steps(&self, what: Laying, potential: &str, class: Class) -> Vec<Step> {
        if self.crossings.is_empty() {
            return Vec::new();
        }
        let (kind, own) = match what {
            Laying::Wire(from, to) => (RouteKind::Wire, self.of.get(&ends(from, to))),
            Laying::Cable => (RouteKind::Cable, None),
        };
        let rules = &self.layout.route_rules;
        let mut list: Vec<usize> = own.into_iter().flatten().copied().collect();
        list.extend(self.general.iter().copied().filter(|&n| names(&rules[n], kind, potential, class)));
        list.sort_unstable();
        list.into_iter().flat_map(|n| steps_of(&rules[n])).filter(|s| self.crossings.contains(&s.object)).collect()
    }

    /// The steps for the wire on its way through the ducts and paths, those of the highest rule first; a rule written
    /// for the wire the other way round has its steps turned round too.
    pub fn steps(&self, w: &RuledWire) -> Vec<Step> {
        if self.is_empty() {
            return Vec::new();
        }
        let own = self.of.get(&ends(w.from, w.to));
        let mut list: Vec<usize> = own.into_iter().flatten().copied().collect();
        let rules = &self.layout.route_rules;
        if w.usable {
            list.extend(self.general.iter().copied().filter(|&n| names(&rules[n], RouteKind::Wire, w.potential, w.class)));
        }
        let mixed = list.len() > own.map_or(0, Vec::len);
        list.sort_unstable();
        let mut out: Vec<Step> = Vec::new();
        for n in list {
            let r = &rules[n];
            match r.wire().and_then(|k| k.as_str().split_once('|')) {
                Some(key) if key != (w.from, w.to) => out.extend(steps_of(r).rev()),
                _ => out.extend(steps_of(r)),
            }
        }
        out.retain(|s| !self.crossings.contains(&s.object));
        mark_below(self.layout, &format!("{}|{}", w.from, w.to), &mut out);
        if !mixed {
            return out;
        }
        let at = |ei: usize, q: P| add(self.pos[ei], self.layout.enclosures[ei].plate_point(q, 0.0));
        let own: Vec<u64> = own.into_iter().flatten().map(|&n| rules[n].id).collect();
        self.places.on_way(&out, self.lineup[w.enclosures.0], [at(w.enclosures.0, w.at.0), at(w.enclosures.1, w.at.1)], &own)
    }
}

/// Marks the steps whose rule is below the one that lays the route `key` by hand ([`Step::below`]).
fn mark_below(layout: &Layout, key: &str, steps: &mut [Step]) {
    let Some(hand) = by_hand(layout, key).filter(|_| !steps.is_empty()) else { return };
    let above: Vec<u64> = layout.route_rules[..hand].iter().map(|r| r.id).collect();
    steps.iter_mut().for_each(|s| s.below = !above.contains(&s.rule));
}

/// The steps of the general rules for the cable `tag`, those of the highest rule first, in
/// whichever line-up or room their ducts and paths are ([`Places::on_way`] takes those of one).
pub fn cable_steps(layout: &Layout, tag: &str, potential: &str, class: Class) -> Vec<Step> {
    let mut steps: Vec<Step> = layout.route_rules.iter().filter(|r| names(r, RouteKind::Cable, potential, class)).flat_map(steps_of).filter(|s| object(layout, s.object).is_some()).collect();
    // Those below its points hold only where one above them leads it.
    mark_below(layout, tag, &mut steps);
    if steps.first().is_some_and(|s| s.below) { Vec::new() } else { steps }
}

/// The ducts and paths steps name: the line-up (its place in [`lineups`]) and the middle line
/// (layout coordinates) of each.
#[derive(Clone, Debug, Default)]
pub struct Places(HashMap<u64, (usize, Vec<V3>)>);

impl Places {
    pub fn new(layout: &Layout, ids: impl Iterator<Item = u64>) -> Places {
        let (pos, lineups) = (positions(layout), lineups(layout));
        let place = |id: u64| {
            let (ei, line) = object(layout, id)?;
            let k = lineups.iter().position(|l| l.contains(&ei))?;
            Some((id, (k, line.into_iter().map(|q| add(q, pos[ei])).collect())))
        };
        Places(ids.filter_map(place).collect())
    }

    pub fn line(&self, id: u64) -> Option<&[V3]> {
        self.0.get(&id).map(|p| p.1.as_slice())
    }

    /// The steps that concern a way from `a` to `b` in `lineup`, with where each rule comes along
    /// it ([`Step::at`]). A general rule does not say from which end its steps count: they are
    /// taken in the direction in which the way comes to them. `own`: the rules for this one wire,
    /// whose steps hold in their order wherever they are.
    pub fn on_way(&self, steps: &[Step], lineup: usize, [a, b]: [V3; 2], own: &[u64]) -> Vec<Step> {
        let middle = |s: &Step| self.line(s.object).and_then(|l| Some(scale(add(*l.first()?, *l.last()?), 0.5)));
        let (ab, mut out) = (sub(b, a), Vec::new());
        for of_rule in steps.chunk_by(|x, y| x.rule == y.rule) {
            let own = own.contains(&of_rule[0].rule);
            let mut mine: Vec<Step> = of_rule.iter().filter(|s| own || self.0.get(&s.object).is_some_and(|p| p.0 == lineup)).copied().collect();
            let through: Vec<V3> = mine.iter().filter(|s| s.take == Take::Through).filter_map(middle).collect();
            if let (false, [first, .., last]) = (own, through.as_slice()) {
                if dist(a, *last) + dist(*first, b) < dist(a, *first) + dist(*last, b) {
                    mine.reverse();
                }
            }
            let along = |q: &V3| if dot(ab, ab) > 1.0 { dot(sub(*q, a), ab) / dot(ab, ab) } else { 0.0 };
            let at = through.iter().map(along).sum::<f32>() / through.len().max(1) as f32;
            mine.iter_mut().for_each(|s| s.at = at);
            out.extend(mine);
        }
        out
    }
}

fn joined(steps: &[Step]) -> Steps {
    let of = |take: Take| steps.iter().filter(move |s| s.take == take);
    let mut through: Vec<&Step> = of(Take::Through).collect();
    through.sort_by(|a, b| a.at.total_cmp(&b.at));
    Steps { through: through.iter().map(|s| s.object).collect(), avoid: of(Take::Avoid).map(|s| s.object).collect() }
}

/// The way `attempt` finds with as many of `steps` as there is one for, the first of them
/// before the later ones; `None` when no step holds. `usable`: the wire can be led at all.
pub fn follow<T>(steps: &[Step], usable: bool, mut attempt: impl FnMut(&Steps) -> Option<T>) -> (Option<T>, Ruled) {
    let mut ruled = Ruled::default();
    if steps.is_empty() {
        return (None, ruled);
    }
    if !usable {
        ruled.skipped = steps.iter().map(|s| (Step { at: 0.0, below: false, ..*s }, None)).collect();
        return (None, ruled);
    }
    let mut agreed: Vec<Step> = Vec::new();
    for s in steps {
        match agreed.iter().find(|h| h.object == s.object) {
            Some(h) if h.take != s.take => ruled.skipped.push((Step { at: 0.0, below: false, ..*s }, Some(h.rule))),
            Some(_) => {}
            None => agreed.push(*s),
        }
    }
    let mut found = attempt(&joined(&agreed));
    if found.is_none() {
        let mut kept: Vec<Step> = Vec::new();
        for s in agreed {
            kept.push(s);
            match attempt(&joined(&kept)) {
                Some(way) => found = Some(way),
                None => {
                    kept.pop();
                    ruled.skipped.push((Step { at: 0.0, below: false, ..s }, None));
                }
            }
        }
    }
    ruled.led = found.is_some();
    (found, ruled)
}

/// [`follow`] for a route that may be laid by hand: the steps below the rule that does it ([`Step::below`]) hold only
/// where one above it leads the route.
pub fn follow_first<T>(steps: &[Step], usable: bool, mut attempt: impl FnMut(&Steps) -> Option<T>) -> (Option<T>, Ruled) {
    let before = steps.iter().position(|s| s.below).unwrap_or(steps.len());
    let first = follow(&steps[..before], usable, &mut attempt);
    if before == steps.len() || !first.1.led { first } else { follow(steps, usable, attempt) }
}

/// What the rules led, to ask which of them did ([`held`]).
pub struct Laid<'a> {
    pub kind: RouteKind,
    /// Key of its route: the ends of a wire, the tag of a cable.
    pub key: &'a str,
    /// Of a cable: the one all its cores carry, empty for several.
    pub potential: &'a str,
    pub class: Class,
    pub enclosures: &'a [usize],
    pub ruled: &'a Ruled,
}

/// The steps that decided the way of a wire or cable, those of the highest rule first: of those for
/// ducts and paths all that concern it but those skipped. Empty when no rule led it.
pub fn held(layout: &Layout, laid: &Laid) -> Vec<Step> {
    if !laid.ruled.led {
        return laid.ruled.crossings.clone();
    }
    let near: Vec<usize> = laid.enclosures.iter().flat_map(|&ei| lineup_of(layout, ei)).collect();
    let mut out: Vec<Step> = Vec::new();
    for r in &layout.route_rules {
        let own = laid.kind == RouteKind::Wire && r.wire().is_some_and(|k| same_wire(k.as_str(), laid.key));
        if !own && !names(r, laid.kind, laid.potential, laid.class) {
            continue;
        }
        for s in steps_of(r) {
            let skipped = laid.ruled.skipped.iter().any(|(x, _)| x.rule == s.rule && x.index == s.index);
            let concerns = object(layout, s.object).is_some_and(|(ei, _)| own || near.contains(&ei)) || laid.ruled.crossings.contains(&s);
            if !skipped && concerns && out.iter().all(|h| h.object != s.object) {
                out.push(s);
            }
        }
    }
    out
}

/// Sets what rule `id` does with the duct, path or door crossing `object`: a further step, or the step there is.
pub fn set_step(layout: &mut Layout, id: u64, take: Take, object: u64) {
    let Some(r) = layout.route_rules.iter_mut().find(|r| r.id == id) else { return };
    match r.steps.iter_mut().find_map(|s| match s {
        RouteStep::Object { take, object: o } if *o == object => Some(take),
        _ => None,
    }) {
        Some(t) => *t = take,
        None => r.steps.push(RouteStep::Object { take, object }),
    }
}

/// Leads the wire `key` (of this potential and class) through or round the duct, path or door crossing `object`:
/// a step of its first rule, or a new one at the head of the list, before the general rules. Where
/// a rule above disagrees about the object, its rule moves to the head too. Returns the id of the rule.
pub fn lead_wire(prj: &mut Project, key: &str, (potential, class): (&str, Class), take: Take, object: u64) -> u64 {
    let own = prj.layout.route_rules.iter().position(|r| r.wire().is_some_and(|k| same_wire(k.as_str(), key)));
    let id = match own {
        Some(n) => {
            // One that lays it by hand above its rule would keep it from its ducts.
            let hand = by_hand(&prj.layout, key).is_some_and(|h| h < n);
            let rules = &mut prj.layout.route_rules;
            let against = |r: &RouteRule| names(r, RouteKind::Wire, potential, class) && r.objects().any(|(_, t, o)| o == object && t != take);
            if hand || rules[..n].iter().any(against) {
                rules[..=n].rotate_right(1);
                rules[0].id
            } else {
                rules[n].id
            }
        }
        None => {
            let id = prj.new_id();
            prj.layout.route_rules.insert(0, RouteRule { id, applies_to: RuleTarget::Route(key.to_string().into()), ..Default::default() });
            id
        }
    };
    set_step(&mut prj.layout, id, take, object);
    id
}

/// The duct or path `id`: its enclosure and its middle line (enclosure coordinates).
fn object(layout: &Layout, id: u64) -> Option<(usize, Vec<V3>)> {
    layout.enclosures.iter().enumerate().find_map(|(ei, e)| {
        if let Some(path) = e.paths.iter().find(|x| x.id == id) {
            return (path.points.len() > 1).then(|| (ei, path.points.clone()));
        }
        let duct = e.items.iter().find(|i| i.id == id && i.kind == ItemKind::Duct)?;
        Some((ei, duct_line(e, duct).to_vec()))
    })
}

/// The door crossing `id` with its enclosure.
fn crossing(layout: &Layout, id: u64) -> Option<(usize, &DoorCrossing)> {
    layout.enclosures.iter().enumerate().find_map(|(ei, e)| e.door_crossings.iter().find(|c| c.id == id).map(|c| (ei, c)))
}

/// The path or door crossing `id` does not admit what is of this kind and class.
fn refuses(layout: &Layout, id: u64, kind: RouteKind, class: Class) -> bool {
    let no = |k: PathKind, classes: &[Class]| !k.accepts(kind) || !(classes.is_empty() || classes.contains(&class));
    let path = || layout.enclosures.iter().flat_map(|e| &e.paths).find(|x| x.id == id);
    crossing(layout, id).map(|(_, c)| no(c.kind, &c.classes)).or_else(|| path().map(|x| no(x.kind, &x.classes))).unwrap_or(false)
}

/// The wire goes over the hinge the crossing `c` of the enclosure `ei` is at.
fn crosses(layout: &Layout, w: &RoutedWire, ei: usize, c: &DoorCrossing) -> bool {
    let e = &layout.enclosures[ei];
    let there = |k: usize, at: Option<V3>| k == ei && at.is_some_and(|q| doors::leaf_index(e, q[0]) == c.leaf);
    !w.on_door() && (there(w.enclosure, w.door.0) || there(w.last_enclosure(), w.door.1))
}

/// Something the rule `r` applies to runs over the hinge of this leaf (`at`: enclosure, leaf) of a door: where one does,
/// a step of the rule for a crossing there decided it or was skipped.
fn crossed(r: &RouteRule, at: (usize, usize), layout: &Layout, ruled: &[&Ruled]) -> bool {
    let there: Vec<usize> = steps_of(r).filter(|s| s.take == Take::Through && crossing(layout, s.object).is_some_and(|(ei, c)| (ei, c.leaf) == at)).map(|s| s.index).collect();
    ruled.iter().any(|x| x.crossings.iter().chain(x.skipped.iter().map(|(s, _)| s)).any(|s| s.rule == r.id && there.contains(&s.index)))
}

fn duct_line(e: &Enclosure, duct: &super::PanelItem) -> [V3; 2] {
    let (lo, hi) = item_box(e, duct);
    let middle = scale(add(lo, hi), 0.5);
    let along = (0..3).max_by(|&a, &b| (hi[a] - lo[a]).total_cmp(&(hi[b] - lo[b]))).unwrap_or(0);
    let end = |v: V3| {
        let mut q = middle;
        q[along] = v[along];
        q
    };
    [end(lo), end(hi)]
}

/// The duct, path or door crossing `id`: its enclosure and how it is named in a message.
pub fn object_name(layout: &Layout, id: u64) -> Option<(usize, String)> {
    layout.enclosures.iter().enumerate().find_map(|(ei, e)| {
        if let Some(path) = e.paths.iter().find(|x| x.id == id) {
            return Some((ei, tr_fmt!("routing path {} ({})", path.name, e.name)));
        }
        if let Some(c) = e.door_crossings.iter().find(|c| c.id == id) {
            return Some((ei, tr_fmt!("door crossing {} ({})", c.name, e.name)));
        }
        e.items.iter().find(|i| i.id == id && i.kind == ItemKind::Duct).map(|d| {
            let c = d.center();
            (ei, tr_fmt!("cable duct at {} mm ({})", format!("{:.0} / {:.0}", c.x, c.y), e.name))
        })
    })
}

/// The problems of the routing rules: a rule that applies to nothing, and each step that is
/// skipped, with the reason. Reads the project without its pages. `leads_inside`: what is
/// set by hand leads the wire in the cabinet (`routing3d::manual::rule_problems` gives it and
/// the cables). `bundled`: the wire of the key runs in a harness; what a rule does there `crate::harness::rules` reports.
pub fn problems(prj: &Project, wiring: &[RoutedWire], cables: &[RuledCable], leads_inside: &dyn Fn(&RoutedWire) -> bool, bundled: &dyn Fn(&str) -> bool) -> Vec<Issue> {
    let layout = &prj.layout;
    if layout.route_rules.is_empty() {
        return Vec::new();
    }
    let wires: HashMap<[&str; 2], &RoutedWire> = wiring.iter().map(|w| (ends(&w.from, &w.to), w)).collect();
    let number: HashMap<u64, usize> = layout.route_rules.iter().enumerate().map(|(n, r)| (r.id, n + 1)).collect();
    let mut out = Vec::new();
    for (n, r) in layout.route_rules.iter().enumerate() {
        let n = n + 1;
        // How a route is laid by hand: [`laid_problems`].
        if r.lays() {
            continue;
        }
        let Some(key) = r.wire() else {
            general_problems(prj, (n, r), &number, wiring, cables, &mut out);
            continue;
        };
        let mut say = |issue: Issue, what: String| out.push(issue.about([r.id]).discriminated(what));
        let wire = key.as_str().split_once('|').and_then(|(a, b)| wires.get(&ends(a, b)).copied());
        // The bundle of its harness leads it ([`crate::harness::rules::problems`]).
        let in_bundle = wire.is_some_and(|w| w.bundled.is_some());
        let wire = wire.filter(|_| !in_bundle);
        let label = key.as_str().replace('|', " – ");
        // It names a duct or path there is, and none of its door crossings holds.
        let inside = steps_of(r).any(|s| object(layout, s.object).is_some()) && wire.is_some_and(|w| w.ruled.crossings.iter().all(|s| s.rule != r.id));
        match wire {
            None if in_bundle || bundled(key.as_str()) => {}
            None => say(crate::issue!(Severity::Warning, None, "Routing rule {}: the wire {} is not in the panel wiring", n, label), "wire".into()),
            Some(w) if !w.cable.is_empty() => {
                say(crate::issue!(Severity::Warning, None, "Routing rule {}: the wire {} is a core of the cable {}, which the rule does not lead", n, label, w.cable), "wire".into());
                continue;
            }
            // Not laid in the ducts at all: every step is skipped for that.
            Some(w) if !w.ruled.led && inside && (w.on_door() && w.legs.is_empty() || runs_between_points(layout, (w.enclosure, w.last_enclosure()), w.items)) => {
                say(crate::issue!(Severity::Warning, None, "Routing rule {}: the wire {} is not laid through the cable ducts of the mounting plate, the rule does not lead it", n, label), "wire".into());
                continue;
            }
            Some(w) if first_led(prj, w) == Some(r.id) && leads_inside(w) => say(crate::issue!(Severity::Warning, None, "Routing rule {}: it leads the wire {}, whose control points are not used", n, label), "control points".into()),
            Some(_) => {}
        }
        for s in steps_of(r) {
            let index = s.index;
            let step = index + 1;
            let what = format!("step {step}");
            let Some((ei, name)) = object_name(layout, s.object) else {
                say(crate::issue!(Severity::Warning, None, "Routing rule {}: the cable duct, routing path or door crossing of step {} is gone, the step is skipped", n, step), what);
                continue;
            };
            let Some(w) = wire else { continue };
            if s.take == Take::Through && crossing(layout, s.object).is_some_and(|(ei, c)| !crosses(layout, w, ei, c)) {
                say(crate::issue!(Severity::Warning, None, "Routing rule {}: the wire {} does not run over the door hinge of the {}, step {} is skipped", n, label, name, step), what);
                continue;
            }
            let Some((_, by)) = w.ruled.skipped.iter().find(|(x, _)| x.rule == r.id && x.index == index) else { continue };
            let e = &layout.enclosures[ei];
            let path = e.paths.iter().find(|x| x.id == s.object);
            let closed = path.map_or_else(|| e.item(s.object).is_some_and(|i| i.closed), |x| x.closed);
            let issue = match (by.and_then(|id| number.get(&id)), s.take) {
                (Some(higher), _) => crate::issue!(Severity::Info, None, "Routing rule {}: step {} is overruled by routing rule {}", n, step, higher),
                (_, Take::Avoid) => crate::issue!(Severity::Warning, None, "Routing rule {}: the wire {} finds no way that avoids the {}, step {} is skipped", n, label, name, step),
                _ if closed => crate::issue!(Severity::Warning, None, "Routing rule {}: the {} is closed, step {} is skipped", n, name, step),
                _ if refuses(layout, s.object, RouteKind::Wire, class_of_net(prj, &w.net)) => {
                    crate::issue!(Severity::Warning, None, "Routing rule {}: the {} does not admit the wire {}, step {} is skipped", n, name, label, step)
                }
                _ => crate::issue!(Severity::Warning, None, "Routing rule {}: the wire {} finds no way through the {}, step {} is skipped", n, label, name, step),
            };
            say(issue, what);
        }
    }
    out
}

/// A routed cable the rules are asked about.
pub struct RuledCable<'a> {
    pub tag: &'a str,
    pub class: Class,
    /// The enclosures it runs through.
    pub enclosures: &'a [usize],
    pub ruled: &'a Ruled,
}

/// Why a step of a general rule is skipped.
#[derive(Clone, Copy, PartialEq)]
enum Why {
    Overruled(usize),
    Avoid,
    Closed,
    Refused,
    NoWay,
}

/// The highest rule that leads the wire through ducts or paths.
fn first_led(prj: &Project, w: &RoutedWire) -> Option<u64> {
    let (key, enclosures) = (format!("{}|{}", w.from, w.to), [w.enclosure, w.last_enclosure()]);
    held(&prj.layout, &Laid { kind: RouteKind::Wire, key: &key, potential: &w.potential, class: class_of_net(prj, &w.net), enclosures: &enclosures, ruled: &w.ruled }).iter().find(|s| object(&prj.layout, s.object).is_some()).map(|s| s.rule)
}

/// The problems of the rules that lay a route by hand: the route is gone (`exists`), or the duct a point lies in.
pub fn laid_problems(layout: &Layout, exists: &dyn Fn(&str) -> bool) -> Vec<Issue> {
    let mut out = Vec::new();
    for (n, r) in layout.route_rules.iter().enumerate().filter(|(_, r)| r.lays()) {
        let Some(key) = r.route() else { continue };
        let label = key.as_str().trim_start_matches("hose:").replace('|', " – ");
        if !exists(key) {
            out.push(crate::issue!(Severity::Info, None, "Routing rule {}: {} is no longer in the panel layout, its control points are kept", n + 1, label).about([r.id]).discriminated("route"));
            continue;
        }
        // A further route it runs beside that is gone ([`crate::routing3d::manual::hands`]); where the first one is
        // gone the routes that run beside it take over its points.
        let further = r.steps.iter().enumerate().filter_map(|(i, s)| if let RouteStep::Beside { beside } = s { Some((i, &beside.route)) } else { None }).skip(1);
        for (i, route) in further.filter(|(_, route)| !exists(route)) {
            let other = route.as_str().trim_start_matches("hose:").replace('|', " – ");
            out.push(crate::issue!(Severity::Warning, None, "Routing rule {}: step {} runs beside {}, which is no longer in the panel layout; its places lead the route as control points", n + 1, i + 1, other).about([r.id]).discriminated(format!("step {}", i + 1)));
        }
        for (i, p) in r.laid().0.iter().enumerate() {
            let Some(crate::model::routing3d::Surface::Duct(id, _)) = p.on else { continue };
            if object(layout, id).is_none() {
                out.push(crate::issue!(Severity::Warning, None, "Routing rule {}: the cable duct of control point {} of {} is gone, the point is skipped", n + 1, i + 1, label).about([r.id]).discriminated(format!("point {}", i + 1)));
            }
        }
    }
    out
}

/// The first three of `labels`, and how many more there are.
pub(crate) fn some(labels: &[String]) -> String {
    let more = labels.len().saturating_sub(3);
    let first = labels.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
    if more > 0 { format!("{first}, … (+{more})") } else { first }
}

/// What a general rule applies to, as a message names it.
pub fn target_text(r: &RouteRule) -> String {
    match &r.applies_to {
        RuleTarget::Route(key) => key.as_str().replace('|', " – "),
        RuleTarget::Potential(p) => tr_fmt!("potential {}", p),
        RuleTarget::Class(c) => tr_fmt!("class {}", c.title()),
        RuleTarget::Cables => tr("all cables").into(),
        RuleTarget::Wires => tr("all wires").into(),
    }
}

/// [`problems`] of the general rule `r`, the `n`th: one for each step and reason, whatever number
/// of wires and cables it is skipped for.
fn general_problems(prj: &Project, (n, r): (usize, &RouteRule), number: &HashMap<u64, usize>, wiring: &[RoutedWire], cables: &[RuledCable], out: &mut Vec<Issue>) {
    let layout = &prj.layout;
    let mut say = |issue: Issue, what: String| out.push(issue.about([r.id]).discriminated(what));
    // The name, the kind, the class and what the rules made of each. The cores of a cable tell its potential.
    let wires: Vec<&RoutedWire> = wiring.iter().filter(|w| w.cable.is_empty() && names(r, RouteKind::Wire, &w.potential, class_of_net(prj, &w.net))).collect();
    let known = match &r.applies_to {
        RuleTarget::Potential(p) => wiring.iter().any(|w| w.potential == *p),
        _ => !wires.is_empty() || cables.iter().any(|c| names(r, RouteKind::Cable, "", c.class)),
    };
    if !known && r.steps.iter().all(|s| !matches!(s, RouteStep::Segment { .. })) {
        say(crate::issue!(Severity::Warning, None, "Routing rule {}: it applies to nothing in the panel layout ({})", n, target_text(r)), "nothing".into());
    }
    // Only in the line-ups the ducts and paths of the rule are in: it has nothing to do with the others.
    let lineups = lineups(layout);
    let near: Vec<usize> = r.objects().filter_map(|(.., o)| object(layout, o)).filter_map(|(ei, _)| lineups.iter().find(|l| l.contains(&ei))).flatten().copied().collect();
    // Those a rule above lays by hand, and those it leads though they are laid by hand further down.
    let place = layout.route_rules.iter().position(|x| x.id == r.id).unwrap_or(0);
    let of_cables = || cables.iter().filter(|c| names(r, RouteKind::Cable, "", c.class) && c.enclosures.iter().any(|ei| near.contains(ei)));
    let above = |key: &str, ruled: &Ruled| !ruled.led && by_hand(layout, key).is_some_and(|h| h < place);
    let mut hand: Vec<String> = wires.iter().filter(|w| near.contains(&w.enclosure) && above(&format!("{}|{}", w.from, w.to), &w.ruled)).map(|w| format!("{} – {}", w.from, w.to)).collect();
    hand.extend(of_cables().filter(|c| above(c.tag, c.ruled)).map(|c| c.tag.to_string()));
    let mut unused: Vec<String> = wires.iter().filter(|w| by_hand(layout, &format!("{}|{}", w.from, w.to)).is_some() && first_led(prj, w) == Some(r.id)).map(|w| format!("{} – {}", w.from, w.to)).collect();
    let leads = |c: &RuledCable| c.ruled.led && by_hand(layout, c.tag).is_some_and(|h| h > place) && steps_of(r).filter(|s| object(layout, s.object).is_some()).any(|s| c.ruled.skipped.iter().all(|(x, _)| (x.rule, x.index) != (s.rule, s.index)));
    unused.extend(of_cables().filter(|c| leads(c)).map(|c| c.tag.to_string()));
    if !unused.is_empty() {
        say(crate::issue!(Severity::Warning, None, "Routing rule {}: it leads routes laid by hand, whose control points are not used: {}", n, some(&unused)), "control points".into());
    }
    if !hand.is_empty() {
        say(crate::issue!(Severity::Info, None, "Routing rule {}: what has control points or follows another route is not led by it: {}", n, some(&hand)), "by hand".into());
    }
    let led: Vec<(String, RouteKind, Class, &Ruled)> = wires
        .iter()
        .map(|w| (format!("{} – {}", w.from, w.to), RouteKind::Wire, class_of_net(prj, &w.net), &w.ruled))
        .chain(cables.iter().map(|c| (c.tag.to_string(), RouteKind::Cable, c.class, c.ruled)))
        .filter(|l| !l.3.skipped.is_empty())
        .collect();
    let ruled: Vec<&Ruled> = wires.iter().map(|w| &w.ruled).chain(cables.iter().map(|c| c.ruled)).collect();
    for s in steps_of(r) {
        let index = s.index;
        let step = index + 1;
        let Some((ei, name)) = object_name(layout, s.object) else {
            say(crate::issue!(Severity::Warning, None, "Routing rule {}: the cable duct, routing path or door crossing of step {} is gone, the step is skipped", n, step), format!("step {step}"));
            continue;
        };
        if known && s.take == Take::Through && crossing(layout, s.object).is_some_and(|(_, c)| !crossed(r, (ei, c.leaf), layout, &ruled)) {
            say(crate::issue!(Severity::Warning, None, "Routing rule {}: nothing it applies to runs over the door hinge of the {}, step {} is skipped", n, name, step), format!("step {step} hinge"));
            continue;
        }
        let path = layout.enclosures[ei].paths.iter().find(|x| x.id == s.object);
        let closed = path.map_or_else(|| layout.enclosures[ei].item(s.object).is_some_and(|i| i.closed), |x| x.closed);
        let mut reasons: Vec<(Why, Vec<String>)> = Vec::new();
        for (label, kind, class, ruled) in &led {
            let Some((_, by)) = ruled.skipped.iter().find(|(x, _)| x.rule == r.id && x.index == index) else { continue };
            let why = match (by.and_then(|id| number.get(&id)), s.take) {
                (Some(&higher), _) => Why::Overruled(higher),
                (_, Take::Avoid) => Why::Avoid,
                _ if closed => Why::Closed,
                _ if refuses(layout, s.object, *kind, *class) => Why::Refused,
                _ => Why::NoWay,
            };
            match reasons.iter_mut().find(|x| x.0 == why) {
                Some(x) => x.1.push(label.clone()),
                None => reasons.push((why, vec![label.clone()])),
            }
        }
        for (why, labels) in reasons {
            let labels = some(&labels);
            let (issue, what) = match why {
                Why::Overruled(higher) => (crate::issue!(Severity::Info, None, "Routing rule {}: step {} is overruled by routing rule {} for {}", n, step, higher, labels), format!("overruled {higher}")),
                Why::Avoid => (crate::issue!(Severity::Warning, None, "Routing rule {}: no way avoids the {}, step {} is skipped for {}", n, name, step, labels), "avoid".into()),
                Why::Closed => (crate::issue!(Severity::Warning, None, "Routing rule {}: the {} is closed, step {} is skipped", n, name, step), "closed".into()),
                Why::Refused => (crate::issue!(Severity::Warning, None, "Routing rule {}: the {} does not admit them, step {} is skipped for {}", n, name, step, labels), "refused".into()),
                Why::NoWay => (crate::issue!(Severity::Warning, None, "Routing rule {}: no way leads through the {}, step {} is skipped for {}", n, name, step, labels), "no way".into()),
            };
            say(issue, format!("step {step} {what}"));
        }
    }
}

/// The wire can be led through the ducts of the mounting plate: no core of a cable, not on
/// the door alone and not laid from connection point to connection point.
pub(super) fn can_be_led(layout: &Layout, cable: &str, enclosures: (usize, usize), items: (u64, u64), faces: (Face, Face)) -> bool {
    let door = faces == (Face::Door, Face::Door) && enclosures.0 == enclosures.1;
    cable.is_empty() && !door && !runs_between_points(layout, enclosures, items)
}

/// A wire between these enclosures and items is laid from connection point to connection point
/// (`routing3d::between_points`).
pub fn runs_between_points(layout: &Layout, enclosures: (usize, usize), items: (u64, u64)) -> bool {
    let open = |k: usize| layout.enclosures.get(k).is_some_and(|e| e.is_room() || !e.items.iter().any(|i| i.is_open_duct() && i.face == Face::Plate));
    open(enclosures.0) || open(enclosures.1) || on_plane(layout, items)
}

/// One of the items is on a mounting plane.
pub fn on_plane(layout: &Layout, items: (u64, u64)) -> bool {
    let plane = |id: u64| layout.enclosures.iter().filter(|e| !e.planes.is_empty()).any(|e| e.item(id).is_some_and(|i| matches!(i.face, Face::Plane(..))));
    layout.enclosures.iter().any(|e| !e.planes.is_empty()) && (plane(items.0) || plane(items.1))
}

#[cfg(test)]
mod tests;
