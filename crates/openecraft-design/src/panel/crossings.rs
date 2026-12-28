//! The crossings of the door leaves ([`DoorCrossing`], roadmap 2.27): where wires, cables and
//! tubes cross from a leaf to the cabinet, over its hinge. What goes to the door takes the one a
//! routing rule names or the one meant for it ([`taken`]); without one it crosses where its own way on the door ends
//! ([`super::hinge_loop`]).

use super::route_rules::{Ruled, Step};
use super::{doors, rack, Carried, DoorHinge, DoorLeaf, Enclosure, HINGE_RADIUS};
use crate::issue::{Issue, Severity};
use crate::model::routing3d::{Class, DoorCrossing, PathKind, Take};
use crate::model::Project;
use crate::netlist::Connection;
use crate::parts::vec3::V3;
use std::collections::{BTreeMap, BTreeSet};

/// Edges closer than this touch, mm.
const TOUCH: f32 = 0.01;

/// The number of door leaves of an enclosure; a room, an open assembly and
/// a rack have none.
pub fn leaf_count(e: &Enclosure) -> usize {
    if e.is_room() || e.is_assembly() || rack::is_rack(e) { 0 } else { doors::leaves(e).len() }
}

/// The door had the leaves `old` and has others now: each crossing goes to the leaf that has its
/// hinge, also where the joint between the leaves moved. One whose hinge is gone, or that had no
/// leaf before, gets a place past the last leaf, so that it is reported and never taken for one
/// of another hinge.
pub(super) fn carry(e: &mut Enclosure, old: &[DoorLeaf]) {
    let new = doors::leaves(e);
    for c in &mut e.door_crossings {
        let to = old.get(c.leaf).and_then(|was| {
            let kept = new.len() == old.len() && new[c.leaf].hinge == was.hinge;
            let same = |l: &DoorLeaf| l.hinge == was.hinge && (l.hinge_x() - was.hinge_x()).abs() < 1.0;
            if kept { Some(c.leaf) } else { new.iter().position(same) }
        });
        c.leaf = to.unwrap_or(c.leaf.max(new.len()));
    }
}

/// Where the crossing lies along the hinge, from and to (from the top edge of the door).
pub fn span(c: &DoorCrossing) -> (f32, f32) {
    (c.y - c.width / 2.0, c.y + c.width / 2.0)
}

/// How thick a crossing is drawn on the inside of the door leaf, mm.
const DRAWN: f32 = 12.0;

/// Where the crossing is drawn (enclosure coordinates, door closed), from and to: on the inside of its door leaf, from
/// the hinge as far as wires cross at most. `None`: its leaf is gone, or it lies all beyond it.
pub fn place(e: &Enclosure, c: &DoorCrossing) -> Option<(V3, V3)> {
    let leaf = doors::leaves(e).get(c.leaf).copied().filter(|_| c.leaf < leaf_count(e))?;
    let (from, to) = within(e, c)?;
    let hinge = leaf.hinge_x();
    let inner = hinge + if leaf.hinge == DoorHinge::Right { -1.0 } else { 1.0 } * HINGE_RADIUS.min(leaf.w);
    Some(([hinge.min(inner), from, e.depth - DRAWN], [hinge.max(inner), to, e.depth]))
}

/// [`span`] on the door: what reaches beyond it ends at its edge. `None`: all of it does.
fn within(e: &Enclosure, c: &DoorCrossing) -> Option<(f32, f32)> {
    let (from, to) = span(c);
    let (from, to) = (from.max(0.0), to.min(e.height));
    (from <= to).then_some((from, to))
}

/// The class of each cable and the potential all its cores carry: the cores of a cable cross a hinge where the cable
/// does in 3D, whatever net each is on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CableClasses(BTreeMap<String, (Class, String)>);

impl CableClasses {
    /// By all connections of the project, `conns`: the cores of a cable may start in several line-ups. Empty where
    /// no enclosure of `prj` has a crossing: nothing asks for them.
    pub fn of(prj: &Project, conns: &[Connection]) -> CableClasses {
        if prj.layout.enclosures.iter().all(|e| e.door_crossings.is_empty()) {
            return CableClasses::default();
        }
        CableClasses::of_cables(prj, conns, &conns.iter().map(|c| c.cable.as_str()).filter(|t| !t.is_empty()).collect())
    }

    /// Those of the cables `tags`, by all connections of the project. Reads its potentials and cables.
    pub fn of_cables(prj: &Project, conns: &[Connection], tags: &BTreeSet<&str>) -> CableClasses {
        let mut cores: BTreeMap<&str, Vec<&Connection>> = BTreeMap::new();
        conns.iter().filter(|c| tags.contains(c.cable.as_str())).for_each(|c| cores.entry(c.cable.as_str()).or_default().push(c));
        let class = |(tag, cores): (&str, Vec<&Connection>)| Some((tag.to_string(), (super::network::class_of_cable(prj, prj.cable(tag)?, &cores), super::network::potential_of_cable(&cores).to_string())));
        CableClasses(cores.into_iter().filter_map(class).collect())
    }

    /// What is `carried` as a core of `cable` (empty: a wire of its own), with the class of the cable.
    pub(super) fn carried(&self, carried: Carried, cable: &str) -> Carried {
        Carried { class: self.0.get(cable).map_or(carried.class, |c| c.0), ..carried }
    }

    /// The potential all cores of `cable` carry; empty for several.
    pub(super) fn potential(&self, cable: &str) -> &str {
        self.0.get(cable).map_or("", |c| c.1.as_str())
    }
}

/// What crosses a hinge, with the steps of the routing rules for it that name crossings, those of the highest rule first
/// ([`super::WireRules::crossing_steps`]).
#[derive(Clone, Copy, Debug)]
pub struct Crosser<'a> {
    pub carried: Carried,
    pub steps: &'a [Step],
}

impl From<Carried> for Crosser<'_> {
    /// Without rules.
    fn from(carried: Carried) -> Self {
        Crosser { carried, steps: &[] }
    }
}

/// The shortest loop round the hinge of `leaf` that lets the door turn right round: a lower limit, of a wire in the
/// cable ducts of the door and one in the bundle behind it the one that needs less.
fn needed(e: &Enclosure, leaf: &DoorLeaf) -> f32 {
    let inward = if leaf.hinge == DoorHinge::Right { -1.0 } else { 1.0 };
    let x = leaf.hinge_x() + inward * super::HINGE_RADIUS;
    [false, true].map(|ducts| super::hinge_loop_length(e, leaf, [x, 0.0, super::door_bundle(e, ducts)])).into_iter().fold(f32::INFINITY, f32::min)
}

/// The crossing that takes `who` over the hinge from the door device at `x`, and the height
/// it crosses at: as near to `y`, where it would cross without one, as the width of the crossing lets it.
/// One for its kind or its class goes before one open to all, then the nearest one counts. `led`: it is
/// laid by hand up to `y` and crosses there, in the crossing it comes to, if any. The routing rules choose among those
/// that admit it before all this ([`by_rules`]): what they made of it.
pub(super) fn taken<'e>(e: &'e Enclosure, x: f32, y: f32, who: Crosser, led: bool) -> (Option<(&'e DoorCrossing, f32)>, Ruled) {
    if e.door_crossings.is_empty() || leaf_count(e) == 0 {
        return (None, Ruled::default());
    }
    let carried = who.carried;
    let leaf = doors::leaf_index(e, x);
    let admits = |c: &DoorCrossing| c.kind.accepts(carried.kind) && (c.classes.is_empty() || c.classes.contains(&carried.class));
    let meant = |c: &DoorCrossing| usize::from(c.kind != PathKind::Any) + usize::from(!c.classes.is_empty());
    let place = |c: &DoorCrossing| within(e, c).map(|(from, to)| y.clamp(from, to));
    let mut found: Vec<(&DoorCrossing, f32)> = e.door_crossings.iter().filter(|c| c.leaf == leaf && admits(c)).filter_map(|c| Some((c, place(c)?))).collect();
    found.retain(|(_, at)| !led || (at - y).abs() < TOUCH);
    let on_leaf: Vec<Step> = who.steps.iter().filter(|s| e.door_crossings.iter().any(|c| c.id == s.object && c.leaf == leaf)).copied().collect();
    let open: Vec<u64> = found.iter().map(|(c, _)| c.id).collect();
    let skipped = by_rules(&on_leaf, &mut found, led);
    let taken = found.into_iter().min_by(|(a, at), (b, bt)| meant(b).cmp(&meant(a)).then((at - y).abs().total_cmp(&(bt - y).abs())));
    // The steps that decided it: of several crossings to take the one taken, of those to avoid the ones that admit it.
    let holds = |s: &Step| skipped.iter().all(|(x, _)| x != s) && (s.take == Take::Avoid && open.contains(&s.object) || taken.is_some_and(|(c, _)| c.id == s.object));
    let crossings = on_leaf.iter().filter(|s| holds(s)).copied().collect();
    (taken, Ruled { crossings, skipped, ..Default::default() })
}

/// Leaves of the crossings `found` those the `steps` (all for crossings of this leaf) ask for, the highest rule first: of
/// the ones a rule takes any that is left, none that one avoids. `led`: it is laid by hand to where it crosses, no
/// crossing it comes to can be avoided. The steps that do not hold, with the rule above that overrules them (`None`: the
/// crossing does not admit it, or it is laid elsewhere by hand).
fn by_rules(steps: &[Step], found: &mut Vec<(&DoorCrossing, f32)>, led: bool) -> Vec<(Step, Option<u64>)> {
    let open: Vec<u64> = found.iter().map(|(c, _)| c.id).collect();
    let mut skipped = Vec::new();
    // The rule that chose those left, and the ones that avoid a crossing.
    let mut chosen: Option<u64> = None;
    let mut avoided: Vec<(u64, u64)> = Vec::new();
    for of_rule in steps.chunk_by(|a, b| a.rule == b.rule) {
        let through = || of_rule.iter().filter(|s| s.take == Take::Through);
        let left: Vec<_> = found.iter().filter(|(c, _)| through().any(|s| s.object == c.id)).copied().collect();
        if left.is_empty() {
            let above = |id: u64| avoided.iter().find(|a| a.0 == id).map(|a| a.1).or(chosen).filter(|_| open.contains(&id));
            skipped.extend(through().map(|s| (*s, above(s.object))));
        } else {
            (*found, chosen) = (left, Some(of_rule[0].rule));
        }
        for s in of_rule.iter().filter(|s| s.take == Take::Avoid) {
            let here = found.iter().any(|(c, _)| c.id == s.object);
            if here && led {
                skipped.push((*s, None));
            } else if here && chosen.is_some() && found.len() == 1 {
                skipped.push((*s, chosen));
            } else {
                found.retain(|(c, _)| c.id != s.object);
                avoided.push((s.object, s.rule));
            }
        }
    }
    skipped
}

/// A warning for each crossing whose door leaf is gone, that reaches beyond it or whose loop is too short for the
/// hinge, and for each two of a leaf that overlap.
pub fn problems(prj: &Project) -> Vec<Issue> {
    let mut v = Vec::new();
    for e in &prj.layout.enclosures {
        let leaves = leaf_count(e);
        for (n, c) in e.door_crossings.iter().enumerate() {
            let mut say = |issue: Issue, about: Vec<u64>, what: &str| v.push(issue.about(about).discriminated(what));
            if c.leaf >= leaves {
                say(crate::issue!(Severity::Warning, None, "{}: the door crossing {} is on door leaf {}, which does not exist", e.name, c.name, c.leaf + 1), vec![c.id], "leaf");
                continue;
            }
            let (from, to) = span(c);
            if from < -TOUCH || to > e.height + TOUCH {
                say(crate::issue!(Severity::Warning, None, "{}: the door crossing {} reaches beyond door leaf {}", e.name, c.name, c.leaf + 1), vec![c.id], "outside");
            }
            let needs = needed(e, &doors::leaves(e)[c.leaf]);
            if c.length > 0.0 && c.length + 0.5 < needs {
                say(crate::issue!(Severity::Warning, None, "{}: the door crossing {} has a loop of {} mm, the hinge needs {} mm", e.name, c.name, format!("{:.0}", c.length), format!("{:.0}", needs.ceil())), vec![c.id], "loop");
            }
            for other in e.door_crossings[n + 1..].iter().filter(|o| o.leaf == c.leaf) {
                let (start, end) = span(other);
                if start < to - TOUCH && from < end - TOUCH {
                    say(crate::issue!(Severity::Warning, None, "{}: the door crossings {} and {} of door leaf {} overlap", e.name, c.name, other.name, c.leaf + 1), vec![c.id, other.id], "overlap");
                }
            }
        }
    }
    v
}

#[cfg(test)]
mod tests;
