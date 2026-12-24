//! The crossings of the door leaves ([`DoorCrossing`], roadmap 2.27): where wires, cables and
//! tubes cross from a leaf to the cabinet, over its hinge. They are stored and checked only:
//! what goes to the door still crosses where its own way on the door ends
//! ([`super::hinge_loop`]).

use super::{doors, rack, DoorLeaf, Enclosure};
use crate::issue::{Issue, Severity};
use crate::model::routing3d::DoorCrossing;
use crate::model::Project;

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

/// A warning for each crossing whose door leaf is gone or that reaches beyond it, and for
/// each two of a leaf that overlap.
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
