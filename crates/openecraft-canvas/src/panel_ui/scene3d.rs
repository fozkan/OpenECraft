//! What the 3D view of the panel layout shows, in view coordinates and independent of
//! the camera: faces with their lit colours, wires and routing lines, the boxes of the
//! equipment for the painting order, labels and outlines. It is built again only when
//! the analysis, the layout or what the view highlights changes (the selection and what
//! is linked to it only colour its tints, [`Scene3d::tints`]); each frame projects it
//! ([`super::view3d`]) or hands it to the graphics card ([`super::gpu3d`]). The wires,
//! cables and tubes are laid out side by side on another thread ([`Layouts`]); until
//! that is done the scene shows them as they were routed.

use openecraft_core::panel::EnclosureExt;
use super::open_ways::{from_ducts, joined, pieces, Part};
use super::routing_ui::RouteRef;
use super::{door_swing, door_swing_dir, Others, PanelUi, DOOR_OPEN_ANGLE, OUTER_WALLS, wire_highlight};
use openecraft_core::analysis::Analysis;
use openecraft_core::model::Project;
use openecraft_core::panel::roofs::{self, Ceiling, Lin, RoofFaceKind};
use openecraft_core::panel::lightning::{self, LpsKind};
use openecraft_core::panel::solar::{self, cabling::Lead};
use openecraft_core::panel::{self, buildings as bld, stairs, Face, ItemKind, Opening, Role, SitePose, PLATE_Z};
use openecraft_core::parts::vec3::{self, add, cross, dot, norm, sub, V3};
use openecraft_core::production::{self, EndPiece, EndShape};
use openecraft_core::routing3d::bundles::{self, Channel, Way};
use openecraft_core::routing3d::RouteKind;
use egui::Color32;
use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Layer of the equipment (ducts, busbars, devices), painted in the order of its boxes.
pub(super) const EQUIPMENT: u8 = 5;
/// Layer of what is drawn over everything (the selected wire or route).
pub(super) const ON_TOP: u8 = OUTER_WALLS + 1;
/// Sides of the round tubes of cables and tubes, and of the many thin wires.
const TUBE_SIDES: usize = 10;
const WIRE_SIDES: usize = 6;
/// Grid (mm) the wires, cables and tubes running together are found on, to be laid
/// side by side.
const LANE_CELL: f32 = 8.0;
/// Wires without cable ducts shorter than this (mm on the plate) between two connection
/// points run at their height instead of along the plate.
const JUMPER: f32 = 200.0;
/// How far a wire runs straight out of the opening of its connection point at most, mm
/// (four times its thickness and 4 mm where that is less).
const LEAD: f32 = 12.0;
/// Size of the opening drawn at a connection point of a device drawn as a box, mm.
const OPENING: f32 = 5.0;
const OPENING_COLOR: Color32 = Color32::from_rgb(34, 36, 40);
/// How long (ms) a scene waits for its layout before it is shown without it.
const LAYOUT_WAIT: u32 = 30;
/// A cable tie round a bundle: its width along the bundle and how far it stands off
/// the tubes (mm), the sides of its band, its colour, and how far (mm) from where the
/// bundle was routed its tubes may lie once laid side by side.
const TIE_WIDTH: f32 = 4.8;
const TIE_THICKNESS: f32 = 0.6;
pub(super) const TIE_SIDES: usize = 14;
const TIE_COLOR: Color32 = Color32::from_rgb(30, 30, 34);
const TIE_REACH: f32 = 30.0;

/// A wire, cable or tube drawn as a round tube, before it is laid beside the others it
/// runs with: its corners and their bend radii, how it looks and what it is.
struct TubeWay {
    points: Vec<V3>,
    bends: Vec<f32>,
    diameter: f32,
    color: Color32,
    stripe: Option<Color32>,
    width: f32,
    looks: Looks,
    target: RouteRef,
    /// Sides of the tube and points per quarter turn of its bends.
    sides: usize,
    steps: usize,
    /// The direction away from the mounting plate it runs along and how far it may come
    /// nearer to it (see [`Way`]).
    rest: V3,
    below: f32,
    /// Drawn as it is, not laid beside the others.
    as_is: bool,
    /// Its stretches that are laid beside the others all the same ([`super::open_ways`]).
    open: Vec<Vec<V3>>,
    /// Tied into bundles with the ones it runs together with (see [`Way`]).
    tied: bool,
    layer: i32,
    /// The direction it leaves its ends in (see [`Way`]).
    leave: [V3; 2],
    /// How far it goes on into the openings at its ends once it is laid ([`super::routing_ui::RouteLine`]).
    into: [f32; 2],
    /// How its first and last end look where they are connected ([`wire_end`]).
    ends: [EndLook; 2],
    /// A wire to a door: its points as routed with the door open and how far they turn
    /// with it (none for the others).
    door: Vec<DoorPoint>,
}

impl TubeWay {
    /// Its [`DoorPoint`]s; those of a way along the plate do not turn.
    fn door_points(&self) -> Vec<DoorPoint> {
        match self.door.is_empty() {
            true => self.points.iter().map(|&at| DoorPoint { at, share: 0.0, hinge: at, axis: [0.0, 1.0, 0.0], out: [0.0; 3], looped: false }).collect(),
            false => self.door.clone(),
        }
    }
}

/// A point of the way of a wire to a door as routed with the door open at
/// [`DOOR_OPEN_ANGLE`] (view coordinates), how far it turns with the door (1 on the
/// door, 0 inside the enclosure, between them over the hinge loop) and the hinge it
/// turns about (a point and the axis, view coordinates).
#[derive(Clone, Copy, Debug)]
struct DoorPoint {
    at: V3,
    share: f32,
    hinge: V3,
    axis: V3,
    /// Out of the door (a unit vector) as it is open at [`DOOR_OPEN_ANGLE`].
    out: V3,
    /// Its way runs in a loop round the hinge ([`panel::Route::looped`]).
    looped: bool,
}

/// A cable or core to a door (its points as they lie with the door closed) laid with the door
/// open at [`DOOR_OPEN_ANGLE`], and how its points turn from there; none for the others.
fn open_doors(prj: &Project, shown: &[(usize, SitePose)], line: &mut super::routing_ui::RouteLine) -> Vec<DoorPoint> {
    if line.turns.len() != line.points.len() {
        return Vec::new();
    }
    let looped = line.turns.iter().any(|t| t.share > 0.0 && t.looped);
    let hinge = |k: usize, leaf: usize| {
        let (pose, e) = (shown.iter().find(|s| s.0 == k)?.1, &prj.layout.enclosures[k]);
        let leaves = panel::doors::leaves(e);
        let leaf = leaves.get(leaf)?;
        let right = leaf.hinge == panel::DoorHinge::Right;
        Some((pose.apply([leaf.hinge_x(), 0.0, e.depth]), pose.turn([0.0, if right { 1.0 } else { -1.0 }, 0.0]), pose.turn([0.0, 0.0, 1.0])))
    };
    let mut out = Vec::with_capacity(line.points.len());
    let last = line.points.len().saturating_sub(1);
    for (i, t) in line.turns.iter().enumerate() {
        let q = line.points[i];
        let Some((at, axis, front)) = Some(t).filter(|t| t.share > 0.0).and_then(|t| hinge(t.enclosure, t.leaf)) else {
            out.push(DoorPoint { at: q, share: 0.0, hinge: q, axis: [0.0, 1.0, 0.0], out: [0.0; 3], looped });
            continue;
        };
        line.points[i] = turn_about(q, at, axis, DOOR_OPEN_ANGLE * t.share);
        for k in [(0, 0), (last, 1)].into_iter().filter(|k| k.0 == i).map(|k| k.1) {
            line.leave[k] = turn_about(line.leave[k], [0.0; 3], axis, DOOR_OPEN_ANGLE * t.share);
        }
        out.push(DoorPoint { at: line.points[i], share: t.share, hinge: at, axis, out: turn_about(front, [0.0; 3], axis, DOOR_OPEN_ANGLE), looped });
    }
    out
}

/// `q` turned by `angle` about the axis `axis` (a unit vector) through `at`.
fn turn_about(q: V3, at: V3, axis: V3, angle: f32) -> V3 {
    let v = sub(q, at);
    let (sin, cos) = angle.sin_cos();
    let r = vec3::add(vec3::add(vec3::scale(v, cos), vec3::scale(cross(axis, v), sin)), vec3::scale(axis, dot(axis, v) * (1.0 - cos)));
    vec3::add(at, r)
}

/// The way `points` of a wire to a door (its radius `half`), laid out with the door open: where
/// the others pushed it through the door leaf, back behind it, as far as it was routed there.
fn behind_door(points: &[V3], door: &[DoorPoint], half: f32) -> Vec<V3> {
    let before = |q: V3, d: &DoorPoint| dot(sub(q, d.hinge), d.out) + half;
    let flat = |q: V3, d: &DoorPoint| { let v = sub(q, d.hinge); sub(v, vec3::scale(d.axis, dot(v, d.axis))) };
    let on_door: Vec<&[DoorPoint]> = door.windows(2).filter(|w| w.iter().all(|d| d.share == 1.0)).collect();
    let nearest = |q: V3| {
        on_door.iter().map(|w| {
            let ab = sub(w[1].at, w[0].at);
            let t = (dot(sub(q, w[0].at), ab) / dot(ab, ab).max(1e-9)).clamp(0.0, 1.0);
            let at = add(w[0].at, vec3::scale(ab, t));
            (vec3::dist(q, at), at, w[0])
        }).min_by(|a, b| a.0.total_cmp(&b.0))
    };
    let mut out = points.to_vec();
    for q in &mut out {
        let Some((_, routed, d)) = nearest(*q) else { break };
        let over = before(*q, &d) - before(routed, &d).max(0.0);
        // (Not what lies in the cabinet, on the other side of the hinge.)
        if over > 0.0 && dot(flat(*q, &d), flat(routed, &d)) > 0.0 {
            *q = sub(*q, vec3::scale(d.out, over));
        }
    }
    out
}

/// The way `points` of a wire to a door, laid out with the door open, with the door
/// turned by `delta` from there: its part on the door turns with it, the part in the cabinet
/// stays, and over the hinge it runs in a curve that goes on from both in the direction they
/// have there, or, with the loop, in a circle round the hinge ([`HingeLoop`]).
fn with_door(points: &[V3], door: &[DoorPoint], delta: f32) -> Vec<V3> {
    let looped = door.iter().any(|d| d.looped);
    if door.is_empty() || (delta == 0.0 && !looped) {
        return points.to_vec();
    }
    if let Some(round) = looped.then(|| with_loops(points, door, delta)).flatten() {
        return round;
    }
    let apart = (delta.abs() / DOOR_OPEN_ANGLE).min(1.0);
    // How far along `door` each point lies.
    let along: Vec<f32> = points.iter().map(|&q| door_place(q, door)).collect();
    let turned = |q: V3, d: &DoorPoint| if d.share > 0.5 { turn_about(q, d.hinge, d.axis, delta) } else { q };
    let off_turned = |v: V3, d: &DoorPoint| if d.share > 0.5 { turn_about(v, [0.0; 3], d.axis, delta) } else { v };
    let mut out: Vec<V3> = Vec::with_capacity(points.len() + 2 * HINGE_STEPS);
    let mut next = 0;
    for (w, ends) in door.windows(2).enumerate().filter(|(_, w)| (w[0].share > 0.5) != (w[1].share > 0.5)) {
        // The last point before the hinge and the first behind it.
        let Some(v) = (next..points.len()).find(|&i| along[i] >= w as f32 + 1.0 - 1e-3) else { continue };
        let Some(u) = (next..v).rev().find(|&i| along[i] <= w as f32 + 1e-3) else { continue };
        let mut before: Vec<V3> = points[next..=u].to_vec();
        let mut behind: Vec<V3> = points[v..].iter().rev().copied().collect();
        before.push(nearest_on(points[u], points[u + 1], ends[0].at));
        behind.push(nearest_on(points[v], points[v - 1], ends[1].at));
        // How far beside the straight line over the hinge it was laid, clear of the ways beside it.
        let (first, last) = (before[before.len() - 1], behind[behind.len() - 1]);
        let mut beside: Vec<(f32, V3)> = (u + 1..v).map(|i| (along[i] - w as f32, i)).map(|(t, i)| (t, sub(points[i], add(first, vec3::scale(sub(last, first), t))))).collect();
        beside.sort_by(|a, b| a.0.total_cmp(&b.0));
        // (Of those beside one place, as in a bend, the first.)
        let mut place = 0.0;
        beside.retain(|b| {
            let on = b.0 > place + 1.0 / HINGE_STEPS as f32 && b.0 < 1.0 - 1.0 / HINGE_STEPS as f32;
            place = if on { b.0 } else { place };
            on
        });
        let (Some(laid0), Some(laid1)) = (heading(&before), heading(&behind)) else { continue };
        // As laid out (with the door open) the curve is that of the way as routed, so that ways side
        // by side stay so; the further the door turns from there, the more it is its own.
        let from_far = |end: V3, d: &DoorPoint| Some(sub(end, d.at)).filter(|v| dot(*v, *v) > 1.0).map(norm);
        let come = door[..w].iter().rev().find_map(|d| from_far(ends[0].at, d)).filter(|d| dot(*d, laid0) > 0.9);
        let go = door[w + 2..].iter().find_map(|d| from_far(ends[1].at, d)).filter(|d| dot(*d, laid1) > 0.9);
        let part = |routed: V3, own: V3| add(routed, vec3::scale(sub(own, routed), apart));
        let (mut a, mut b) = come.zip(go).map_or(((first, laid0), (last, laid1)), |(d0, d1)| ((part(ends[0].at, first), norm(part(d0, laid0))), (part(ends[1].at, last), norm(part(d1, laid1)))));
        let at = |(q, d): (V3, V3), end: &DoorPoint, delta: f32| if end.share > 0.5 { (turn_about(q, end.hinge, end.axis, delta), turn_about(d, [0.0; 3], end.axis, delta)) } else { (q, d) };
        // Room for the curve with the door closed, where both run into the corner between them.
        let shut = -DOOR_OPEN_ANGLE;
        let room = HINGE_BEND * (delta / shut).clamp(0.0, 1.0);
        if let Some((s, t)) = meeting(at(a, &ends[0], shut), at(b, &ends[1], shut)) {
            for (way, end, to_corner) in [(&mut before, &mut a, s), (&mut behind, &mut b, t)] {
                let by = (room - to_corner).clamp(0.0, room);
                cut_back(way, by);
                end.0 = sub(end.0, vec3::scale(end.1, by));
            }
        }
        let (from, to) = (before[before.len() - 1], behind[behind.len() - 1]);
        let (off0, off1) = (off_turned(sub(from, a.0), &ends[0]), off_turned(sub(to, b.0), &ends[1]));
        let (a, b) = (at(a, &ends[0], delta), at(b, &ends[1], delta));
        let ((p0, d0), (p3, d1)) = (a, b);
        // A quarter circle with the door closed; wider round the hinge the further it is open. Not
        // past the corner between the two: that lies in the cabinet, further on may be outside.
        let wide = (delta / (std::f32::consts::PI - DOOR_OPEN_ANGLE)).clamp(0.0, 1.0);
        let gap = vec3::dist(p0, p3);
        let most = gap * (0.39 + 0.25 * wide);
        let reach = |to_corner: f32| if to_corner > 0.0 && delta < 0.0 { (0.6 * to_corner).clamp(0.2 * gap, most) } else { most };
        let (s, t) = meeting(a, b).unwrap_or_default();
        let (p1, p2) = (add(p0, vec3::scale(d0, reach(s))), add(p3, vec3::scale(d1, reach(t))));
        out.extend(before.iter().map(|q| turned(*q, &ends[0])));
        let mut steps: Vec<f32> = (1..HINGE_STEPS).map(|k| k as f32 / HINGE_STEPS as f32).chain(beside.iter().map(|b| b.0)).collect();
        steps.sort_by(f32::total_cmp);
        out.extend(steps.into_iter().map(|t| {
            let u = 1.0 - t;
            let off = vec3::scale(beside_at(&beside, t), 1.0 - apart);
            let (o0, o1) = (off_turned(off, &ends[0]), off_turned(off, &ends[1]));
            [0, 1, 2].map(|k| u * u * u * p0[k] + 3.0 * u * u * t * p1[k] + 3.0 * u * t * t * p2[k] + t * t * t * p3[k] + u * (off0[k] + o0[k]) + t * (off1[k] + o1[k]))
        }));
        out.push(turned(to, &ends[1]));
        // (What was cut back behind the hinge is left out.)
        next = points.len() + 1 - behind.len();
    }
    let side = |i: usize| door[(along[i].round() as usize).min(door.len() - 1)];
    out.extend((next..points.len()).map(|i| turned(points[i], &side(i))));
    out.dedup_by(|a, b| vec3::dist(*a, *b) < 1e-3);
    out
}

/// [`with_door`] of a way that runs in a loop round each hinge it crosses.
fn with_loops(points: &[V3], door: &[DoorPoint], delta: f32) -> Option<Vec<V3>> {
    let over = (1..door.len()).filter(|&w| (door[w - 1].share > 0.5) != (door[w].share > 0.5));
    let loops: Vec<HingeLoop> = over.map(|w| HingeLoop::new(door, w - 1, delta)).collect::<Option<_>>()?;
    let place = |q: V3| {
        let along = door_place(q, door);
        match loops.iter().find(|l| along > l.along[0] && along < l.along[1]) {
            Some(l) => l.place(q).unwrap_or(q),
            None => {
                let d = &door[(along.round() as usize).min(door.len() - 1)];
                if d.share > 0.5 { turn_about(q, d.hinge, d.axis, delta) } else { q }
            }
        }
    };
    let mut out = Vec::with_capacity(points.len() + 64);
    for (i, &q) in points.iter().enumerate() {
        out.push(place(q));
        let Some(&next) = points.get(i + 1) else { break };
        let near = |l: &HingeLoop| {
            let off = |q: V3| vec3::length(cross(sub(q, l.hinge), l.axis));
            off(q).min(off(next)) < l.reach + vec3::dist(q, next)
        };
        if loops.iter().any(near) {
            let n = (vec3::dist(q, next) / 4.0).ceil() as usize;
            out.extend((1..n).map(|k| place(add(q, vec3::scale(sub(next, q), k as f32 / n as f32)))));
        }
    }
    out.dedup_by(|a, b| vec3::dist(*a, *b) < 1e-3);
    Some(out)
}

/// The loop of the ways over a hinge: along a tangent from the door onto a circle round the
/// hinge and along another one from there into the cabinet; where the door is closed so far
/// that the tangents meet before the circle, round the corner there. It is the same for all
/// ways routed alike, each keeps its place beside the others on it.
struct HingeLoop {
    hinge: V3,
    axis: V3,
    /// How far from the axis it begins and ends.
    reach: f32,
    /// Where on the way as routed ([`door_place`]) it begins and ends.
    along: [f32; 2],
    /// From the hinge, the way as routed (with the door open) and the loop.
    laid: Vec<V3>,
    round: Vec<V3>,
    /// The side of the way the inside of the cabinet is on, about the axis.
    inside: f32,
    /// The directions into the cabinet at both ends of the loop, across the way.
    across: [V3; 2],
}

impl HingeLoop {
    /// That between the points `w` and `w + 1` of `door`, the door turned by `delta`.
    fn new(door: &[DoorPoint], w: usize, delta: f32) -> Option<HingeLoop> {
        let (a, b) = (&door[w], &door[w + 1]);
        let leaf = if a.share > 0.5 { a } else { b };
        let (hinge, axis) = (leaf.hinge, leaf.axis);
        let flat = |q: V3| { let v = sub(q, hinge); sub(v, vec3::scale(axis, dot(v, axis))) };
        let (pa, pb) = (flat(a.at), flat(b.at));
        let far = (vec3::length(pa) + vec3::length(pb)) / 2.0;
        // Where the way leaves the door or the side of the cabinet for the tangent: `most` from
        // the end, or at its last corner if that is nearer. (A small step aside, up or down on
        // the way is none, the loop makes up for it.)
        let most = 1.2 * far;
        let up = |q: V3| dot(sub(q, hinge), axis);
        let leave = |from: usize, way: &mut dyn Iterator<Item = usize>| {
            let mut line = vec![sub(door[from].at, hinge)];
            let (mut place, mut run) = (from as f32, 0.0);
            let mut dir: Option<V3> = None;
            // The last place before a step the way does not go on from yet.
            let mut step: Option<(usize, f32)> = None;
            for k in way.take_while(|&k| (door[k].share > 0.5) == (door[from].share > 0.5)) {
                let at = *line.last().unwrap_or(&[0.0; 3]);
                let q = sub(door[k].at, hinge);
                let v = flat(add(hinge, sub(q, at)));
                let long = vec3::length(v);
                if long < HINGE_BEND / 2.0 {
                    if (up(add(hinge, q)) - up(add(hinge, at))).abs() > 2.0 * HINGE_BEND {
                        break;
                    }
                    step.get_or_insert((line.len(), place));
                    line.push(q);
                    place = k as f32;
                    continue;
                }
                let v = vec3::scale(v, 1.0 / long);
                if dir.is_some_and(|d| dot(d, v) < 0.99) || dot(v, norm(flat(door[from].at))) < 0.5 {
                    break;
                }
                (dir, step) = (Some(v), None);
                let on = (most - run).min(long);
                run += on;
                line.push(add(at, vec3::scale(sub(q, at), on / long)));
                if run >= most - 1e-3 {
                    return (line, place + (k as f32 - place) * on / long, dir, true);
                }
                place = k as f32;
            }
            if let Some((n, before)) = step {
                line.truncate(n);
                place = before;
            }
            (line, place, dir, false)
        };
        let (mut before, from, dir0, free0) = leave(w, &mut (0..w).rev());
        let (behind, to, dir1, free1) = leave(w + 1, &mut (w + 2..door.len()));
        let ends = [&before, &behind].map(|l| l.last().copied().unwrap_or_default());
        let ups = ends.map(|q| dot(q, axis));
        let [c, d] = ends.map(|q| flat(add(hinge, q)));
        let (off_c, off_d) = (vec3::length(c), vec3::length(d));
        let r = far.min(0.8 * off_c).min(0.8 * off_d);
        if r < 1.0 {
            return None;
        }
        // The loop itself lies between c and d, with room to bend into the tangents where it can.
        let bend = |q: V3, dir: Option<V3>, free: bool| match dir.filter(|_| free) {
            Some(v) => (sub(q, vec3::scale(v, HINGE_BEND)), 2.0 * HINGE_BEND),
            None => (q, 0.0),
        };
        let ((c1, bend0), (d1, bend1)) = (bend(c, dir0, free0), bend(d, dir1, free1));
        let turned = |v: V3, on_door: bool, angle: f32| if on_door { turn_about(v, [0.0; 3], axis, angle) } else { v };
        let (door0, door1) = (a.share > 0.5, b.share > 0.5);
        let shut = -DOOR_OPEN_ANGLE;
        let (s0, s1) = (turned(c1, door0, shut), turned(d1, door1, shut));
        let closed = dot(s1, cross(axis, norm(s0))).atan2(dot(s1, norm(s0)));
        let inside = closed.signum();
        let turn = closed.abs() + DOOR_OPEN_ANGLE + delta;
        let (n0, n1) = (turned(c1, door0, delta), turned(d1, door1, delta));
        let (x, y) = (norm(n0), cross(axis, norm(n0)));
        let at = |angle: f32, far: f32| {
            let (sin, cos) = (inside * angle).sin_cos();
            add(vec3::scale(x, far * cos), vec3::scale(y, far * sin))
        };
        let (out_of, into) = ((r / vec3::length(n0)).min(1.0).acos(), (r / vec3::length(n1)).min(1.0).acos());
        let on = turn - out_of - into;
        let (mut line, mut radii) = (vec![turned(c, door0, delta), n0], vec![0.0, bend0]);
        if on > 0.0 {
            let n = ((on / 0.12).ceil() as usize).max(1);
            line.extend((0..=n).map(|k| at(out_of + on * k as f32 / n as f32, r)));
            radii.resize(line.len(), 0.0);
        } else if -on / 2.0 < out_of.min(into) {
            line.push(at(out_of + on / 2.0, r / (on / 2.0).cos()));
            radii.push(r);
        }
        line.extend([n1, turned(d, door1, delta)]);
        radii.extend([bend1, 0.0]);
        before.reverse();
        before.extend(behind);
        before.dedup_by(|a, b| vec3::dist(*a, *b) < 1e-3);
        // (Its small steps rounded, as they are on the ways laid out.)
        let small = |i: usize| before.get(i + 1).is_some_and(|q| vec3::dist(before[i], *q) < HINGE_BEND / 2.0);
        let steps: Vec<f32> = (0..before.len()).map(|i| if small(i) || (i > 0 && small(i - 1)) { HINGE_BEND } else { 0.0 }).collect();
        let laid = vec3::fillet_each(&before, &steps, 6);
        let mut round = vec3::fillet_each(&line, &radii, 8);
        // From the height of the one end to that of the other, level at both.
        let (long, mut run) = (vec3::path_length(&round).max(1e-3), 0.0);
        for i in 0..round.len() {
            let step = round.get(i + 1).map_or(0.0, |q| vec3::dist(round[i], *q));
            let t = run / long;
            round[i] = add(round[i], vec3::scale(axis, ups[0] + (ups[1] - ups[0]) * t * t * (3.0 - 2.0 * t)));
            run += step;
        }
        let side = |v: V3| vec3::scale(cross(axis, norm(v)), inside);
        // Across the way at its ends: away from the leaf of the door and from the side of the cabinet.
        let end = |way: Option<V3>, back: V3, on_door: bool| turned(way.unwrap_or(back), on_door, delta);
        let across = [side(end(dir0.map(|v| vec3::scale(v, -1.0)), sub(pb, pa), door0)), side(end(dir1, sub(pb, pa), door1))];
        Some(HingeLoop { hinge, axis, reach: off_c.max(off_d), along: [from, to], laid, round, inside, across })
    }

    /// Where the point `q` of a way as laid out lies on the loop.
    fn place(&self, q: V3) -> Option<V3> {
        let v = sub(q, self.hinge);
        // Across the way; along the axis none.
        let side = |s: &[V3]| Some(cross(self.axis, sub(s[1], s[0]))).filter(|v| dot(*v, *v) > 0.01).map(|v| vec3::scale(norm(v), self.inside));
        // The nearest place on the way as routed, and how far beside and above it.
        let (mut best, mut run) = ((f32::INFINITY, 0.0, 0.0, 0.0), 0.0);
        let mut across = self.laid.windows(2).find_map(side)?;
        for s in self.laid.windows(2) {
            across = side(s).unwrap_or(across);
            let on = nearest_on(s[0], s[1], v);
            let off = sub(v, on);
            if vec3::length(off) < best.0 {
                // (Round the outside of a corner as far from it as beside the way.)
                let above = dot(off, self.axis);
                let beside = vec3::length(sub(off, vec3::scale(self.axis, above))).copysign(dot(off, across));
                best = (vec3::length(off), run + vec3::dist(s[0], on), beside, above);
            }
            run += vec3::dist(s[0], s[1]);
        }
        let share = best.1 / run.max(1e-3);
        let long = vec3::path_length(&self.round);
        let (to, mut run) = (share * long, 0.0);
        for (k, s) in self.round.windows(2).enumerate() {
            let len = vec3::dist(s[0], s[1]);
            if to <= run + len || k + 2 == self.round.len() {
                let mut across = side(s).unwrap_or(across);
                // At its ends as it lies beside the others there.
                for (end, by) in [(self.across[0], to), (self.across[1], long - to)] {
                    let t = (by / HINGE_BEND).clamp(0.0, 1.0);
                    across = norm(add(vec3::scale(across, t), vec3::scale(end, 1.0 - t)));
                }
                let on = add(s[0], vec3::scale(sub(s[1], s[0]), ((to - run) / len.max(1e-6)).clamp(0.0, 1.0)));
                return Some(add(add(self.hinge, on), add(vec3::scale(across, best.2), vec3::scale(self.axis, best.3))));
            }
            run += len;
        }
        None
    }
}

/// Points of the curve of a way over the hinge.
const HINGE_STEPS: usize = 16;

/// Room (mm) for the curve over the hinge on both sides of the corner there, with the door closed.
const HINGE_BEND: f32 = 20.0;

/// How far the straight lines from `a` and `b` (a point and a direction) run until they are
/// nearest to each other. `None`: they are nearly parallel.
fn meeting(a: (V3, V3), b: (V3, V3)) -> Option<(f32, f32)> {
    let (gap, along) = (sub(b.0, a.0), dot(a.1, b.1));
    let square = 1.0 - along * along;
    let (x, y) = (dot(gap, a.1), dot(gap, b.1));
    (square > 0.05).then(|| ((x - along * y) / square, (along * x - y) / square))
}

/// What `beside` (how far along, and how far off there) says at `t`, nothing at both ends (0, 1).
fn beside_at(beside: &[(f32, V3)], t: f32) -> V3 {
    let after = beside.iter().position(|b| b.0 >= t).unwrap_or(beside.len());
    let a = if after == 0 { (0.0, [0.0; 3]) } else { beside[after - 1] };
    let b = beside.get(after).copied().unwrap_or((1.0, [0.0; 3]));
    let share = ((t - a.0) / (b.0 - a.0).max(1e-6)).clamp(0.0, 1.0);
    add(a.1, vec3::scale(sub(b.1, a.1), share))
}

/// How far along the points `door` the nearest place to `q` lies (1.5: half way from the second
/// to the third).
fn door_place(q: V3, door: &[DoorPoint]) -> f32 {
    let mut best = (f32::INFINITY, 0.0);
    for (i, w) in door.windows(2).enumerate() {
        let ab = sub(w[1].at, w[0].at);
        let t = (dot(sub(q, w[0].at), ab) / dot(ab, ab).max(1e-9)).clamp(0.0, 1.0);
        let d = vec3::dist(q, add(w[0].at, vec3::scale(ab, t)));
        if d < best.0 {
            best = (d, i as f32 + t);
        }
    }
    best.1
}

/// The point between `a` and `b` nearest to `q`.
fn nearest_on(a: V3, b: V3, q: V3) -> V3 {
    let ab = sub(b, a);
    add(a, vec3::scale(ab, (dot(sub(q, a), ab) / dot(ab, ab).max(1e-9)).clamp(0.0, 1.0)))
}

/// Cuts `by` mm off the end of `way`, but leaves its first stretch.
fn cut_back(way: &mut Vec<V3>, mut by: f32) {
    while let [.., a, b] = way[..] {
        let long = vec3::dist(a, b);
        if long > by {
            let last = way.len() - 1;
            way[last] = add(b, vec3::scale(sub(a, b), by / long));
            return;
        }
        if way.len() == 2 {
            return;
        }
        by -= long;
        way.pop();
    }
}

/// The direction (a unit vector) `way` has at its end, over its last 5 mm.
fn heading(way: &[V3]) -> Option<V3> {
    let end = *way.last()?;
    let back = way.iter().rev().find(|q| vec3::dist(**q, end) > 5.0)?;
    Some(norm(sub(end, *back)))
}

/// How the end of a wire or core at its connection point looks: the pieces of the
/// ferrule, the terminal or the bare conductor from the tip inwards, each with its
/// colour; none where it is not connected. The way runs `straight` out of the point
/// first, as far as what does not bend there reaches
/// ([`production::EndTreatment::straight`]).
#[derive(Clone, Default)]
pub(super) struct EndLook {
    pieces: Vec<(EndPiece, Color32)>,
    pub straight: f32,
    /// Depth of the opening of the connection point, mm (0: not known).
    depth: f32,
    /// The end, where it has a ferrule of its own.
    ferrule: Option<super::terminations::EndOf>,
}

impl EndLook {
    /// How far the end goes into the opening of its connection point, mm: the metal sleeve
    /// of its ferrule, its pin or plate, or the conductor as long as it is stripped, as far
    /// as the opening is deep. A ring or fork lies round the connection point.
    pub fn inserted(&self) -> f32 {
        let depth = openecraft_core::parts::opening_depth(self.depth);
        match self.pieces.first() {
            None => depth,
            Some((EndPiece { shape: EndShape::Ring { .. } | EndShape::Fork { .. }, .. }, _)) => 0.0,
            Some((tip, _)) => tip.length.min(depth),
        }
    }
}

/// The way `points` going straight on at its ends as far as `into` tells for each.
fn into_openings(mut points: Vec<V3>, into: [f32; 2]) -> Vec<V3> {
    for by in into {
        if by > 0.0 && points.len() > 1 {
            points[0] = sub(points[0], vec3::scale(norm(sub(points[1], points[0])), by));
        }
        points.reverse();
    }
    points
}

impl std::ops::Deref for EndLook {
    type Target = [(EndPiece, Color32)];
    fn deref(&self) -> &Self::Target {
        &self.pieces
    }
}

/// A stretch of a wire drawn along the plate: its index, its points, how far each of
/// them turns with the door ([`DoorPoint::share`]) and with which leaf, the axes of the openings it leaves
/// (zero: none) and whether it starts and ends at a connection point.
type WireStretch = (usize, Vec<V3>, Vec<(f32, usize)>, [V3; 2], [bool; 2]);

/// [`EndLook`] of the end `at` of the wire of `cross_section` from `at` to `to` (none for
/// an unknown cross-section): its termination ([`production::Ends::end`]; a twin ferrule
/// shown at the first of its wires).
pub(super) fn wire_end(prj: &Project, ends: &production::Ends, at: &str, to: &str, cross_section: &str) -> EndLook {
    let Some(t) = ends.end(prj, at, to, cross_section) else { return EndLook::default() };
    let outer = openecraft_core::harness::outer_diameter(cross_section);
    let pieces = t
        .pieces(cross_section, outer)
        .into_iter()
        .map(|p| (p, Color32::from_rgb(p.color[0], p.color[1], p.color[2])))
        .collect();
    let ferrule = t.ferrule.filter(|_| !t.shared).map(|_| super::terminations::EndOf { at: at.into(), to: to.into(), cross_section: cross_section.into() });
    EndLook { pieces, straight: t.straight(cross_section, outer), depth: ends.depth(at), ferrule }
}

/// How a wire of `code` (mounted: `done`) looks selected and while another wire is
/// selected ([`super::wire_look`]).
pub(super) fn wire_looks(palette: super::WireColors, code: &str, done: bool) -> Looks {
    let selected = super::wire_look(palette, code, true, done, false).2;
    let (color, stripe, least) = super::wire_look(palette, code, false, done, true);
    Looks { least: [selected, least], dimmed: (color, stripe) }
}

/// What a way of `target` is to be highlighted as (none: nothing).
fn way_of(target: &RouteRef) -> Option<WayOf> {
    match target {
        RouteRef::Wire(wi) => Some(WayOf::Wire(*wi)),
        RouteRef::Item(key) => Some(WayOf::Route(key.clone())),
        RouteRef::None => None,
    }
}

/// The colour `c` of a piece of an end of a wire while another wire is selected
/// ([`super::wire_look`] dims the wire alike).
pub(super) fn dimmed_end(c: Color32) -> Color32 {
    c.gamma_multiply(0.3)
}

/// A piece of a way as it is drawn: its points (along which the processor draws it as
/// a line), diameter, colour and stripe, the triangles of a flat piece of an end (none
/// for a round tube), and whether it is a piece of an end.
pub(super) struct Drawn {
    pub path: Vec<V3>,
    pub diameter: f32,
    pub color: Color32,
    pub stripe: Option<Color32>,
    pub flat: Vec<vec3::Tri>,
    pub end: bool,
}

/// A way cut into its pieces as they are drawn: the ends ([`EndLook`]) at its first and
/// last point and the rest between them. Flat pieces lie across `up` (as far as they
/// can). A way too short for its ends is drawn without them.
pub(super) fn with_ends(points: &[V3], diameter: f32, color: Color32, stripe: Option<Color32>, ends: &[EndLook; 2], up: V3) -> Vec<Drawn> {
    let total: f32 = ends.iter().flat_map(|e| e.iter()).map(|p| p.0.length).sum();
    if total <= 0.0 || vec3::path_length(points) <= total + diameter {
        return vec![Drawn { path: points.to_vec(), diameter, color, stripe, flat: Vec::new(), end: false }];
    }
    // The pieces of an end cut off the start of `rest`, the tip first.
    let cut = |rest: &mut Vec<V3>, pieces: &EndLook| {
        let mut out = Vec::new();
        for &(piece, c) in pieces.iter() {
            let (head, tail) = vec3::split_at(rest, piece.length);
            let flat = match (head.first(), head.last()) {
                (Some(&tip), Some(&inner)) if piece.shape != EndShape::Round => {
                    let dir = norm(sub(inner, tip));
                    piece.mesh(tip, dir, flat_up(dir, up))
                }
                _ => Vec::new(),
            };
            out.push(Drawn { path: head, diameter: piece.diameter, color: c, stripe: None, flat, end: true });
            *rest = tail;
        }
        out
    };
    let mut rest = points.to_vec();
    let mut out = cut(&mut rest, &ends[0]);
    rest.reverse();
    let last = cut(&mut rest, &ends[1]);
    rest.reverse();
    out.push(Drawn { path: rest, diameter, color, stripe, flat: Vec::new(), end: false });
    out.extend(last.into_iter().rev().map(|mut d| {
        d.path.reverse();
        d
    }));
    out
}

/// The direction a flat piece running along `dir` faces: `up` square to `dir`, or any
/// direction square to it where `up` runs along it.
fn flat_up(dir: V3, up: V3) -> V3 {
    let across = sub(up, vec3::scale(dir, dot(up, dir)));
    if vec3::length(across) > 0.3 {
        return norm(across);
    }
    let other = if dir[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
    norm(cross(dir, other))
}

/// A flat face of the view: a triangle of a model or a side of a box. Kept small: a large
/// layout has millions; what it belongs to is read through its methods.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SceneFace {
    /// Corners; a triangle repeats its last one.
    pub pts: [V3; 4],
    /// Outward normal: a face seen from behind is left out.
    pub normal: V3,
    pub color: Color32,
    /// Index in [`Scene3d::tints`]: the face takes the colour of its item while the item is
    /// highlighted (selected, linked); [`NO_TINT`] for none.
    pub tint: u32,
    /// Index in [`Scene3d::sides`] for a face whose layer depends on the side it is seen
    /// from, [`NONE`] for none.
    pub(super) side: u32,
    /// Index in [`Scene3d::objects`] of the equipment it belongs to, [`NONE`] for none.
    pub(super) obj: u32,
    /// What picking it picks.
    pub(super) owner: Owner,
    /// Number of corners: 3 or 4.
    pub n: u8,
    /// Painting layer (walls and plate behind the equipment, …).
    pub layer: u8,
    /// Outlined (sides of boxes, not triangles of models).
    pub outline: bool,
    /// Lies on another face (a cutout on the plate): drawn in front of it.
    pub decal: bool,
}

/// An index of a [`SceneFace`] that points nowhere (read them through its methods).
pub(super) const NONE: u32 = u32::MAX;

/// What a face belongs to for picking: an item (enclosure and id) or a PV array (its id),
/// the ids as halves (no 8-byte alignment in the face).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Owner {
    #[default]
    None,
    Item(u32, [u32; 2]),
    Pv([u32; 2]),
}

fn halves(id: u64) -> [u32; 2] {
    [id as u32, (id >> 32) as u32]
}

fn whole([lo, hi]: [u32; 2]) -> u64 {
    lo as u64 | (hi as u64) << 32
}

fn index(i: Option<usize>) -> u32 {
    i.map_or(NONE, |i| i as u32)
}

impl SceneFace {
    /// A face of corners `pts` (`n` of them: 3 or 4) of no side, object, item or tint.
    pub(super) fn new(pts: [V3; 4], n: u8, normal: V3, color: Color32, layer: u8) -> SceneFace {
        SceneFace { pts, normal, color, tint: NO_TINT, side: NONE, obj: NONE, owner: Owner::None, n, layer, outline: false, decal: false }
    }

    /// Index in [`Scene3d::sides`] for a face whose layer depends on the side it is seen
    /// from.
    pub(super) fn side(&self) -> Option<usize> {
        (self.side != NONE).then_some(self.side as usize)
    }

    /// Index in [`Scene3d::objects`] of the equipment it belongs to.
    pub(super) fn obj(&self) -> Option<usize> {
        (self.obj != NONE).then_some(self.obj as usize)
    }

    /// Enclosure and item, for picking.
    pub(super) fn item(&self) -> Option<(usize, u64)> {
        match self.owner {
            Owner::Item(k, id) => Some((k as usize, whole(id))),
            _ => None,
        }
    }

    /// The PV array it belongs to (its id), for picking.
    pub(super) fn pv(&self) -> Option<u64> {
        match self.owner {
            Owner::Pv(id) => Some(whole(id)),
            _ => None,
        }
    }

    pub(super) fn with_side(self, side: Option<usize>) -> SceneFace {
        SceneFace { side: index(side), ..self }
    }

    pub(super) fn with_obj(self, obj: Option<usize>) -> SceneFace {
        SceneFace { obj: index(obj), ..self }
    }

    /// Belongs to `item` (none: to nothing).
    pub(super) fn with_item(self, item: Option<(usize, u64)>) -> SceneFace {
        SceneFace { owner: item.map_or(Owner::None, |(k, id)| Owner::Item(k as u32, halves(id))), ..self }
    }

    /// Belongs to the PV array `pv`.
    pub(super) fn with_pv(self, pv: u64) -> SceneFace {
        SceneFace { owner: Owner::Pv(halves(pv)), ..self }
    }
}

/// A face of the round tubes of the wires, cables and tubes or of a cable tie, which only
/// the graphics card draws: its corners (a triangle repeats its last one), how many, and
/// its normal and lit colour as the graphics card takes them ([`packed_normal`], the
/// colour with how bright it is lit in place of its alpha). Kept small: the tubes of a
/// large layout are millions of faces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TubeFace {
    pub pts: [V3; 4],
    pub normal: [i8; 3],
    pub n: u8,
    pub color: [u8; 4],
}

impl TubeFace {
    /// The face of corners `pts` (`n` of them) facing `normal`, in `base` lit from there.
    pub(super) fn new(pts: [V3; 4], n: u8, normal: V3, base: Color32) -> TubeFace {
        let [r, g, b, _] = lit(base, normal).to_array();
        TubeFace { pts, normal: packed_normal(normal), n, color: [r, g, b, (shade(normal) * 255.0).round() as u8] }
    }
}

/// A round tube of a wire, cable or tube (a two-colour one with a stripe along it), kept
/// as its way: its faces ([`vec3::tube`]) are made when the graphics card gets them,
/// instead of millions of them kept for a large layout.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct RoundTube {
    pub path: Vec<V3>,
    pub diameter: f32,
    pub color: Color32,
    pub stripe: Option<Color32>,
    pub sides: usize,
    /// How many triangles it has.
    pub count: usize,
    /// The tints ([`Scene3d::tints`]) of its colour and of its stripe; [`NO_TINT`] for none.
    pub tints: [u32; 2],
}

impl RoundTube {
    pub(super) fn new(path: Vec<V3>, diameter: f32, color: Color32, stripe: Option<Color32>, sides: usize) -> RoundTube {
        // As `vec3::tube`: the points apart, a ring at each with two triangles a side
        // between rings, and a cap of a triangle a side at both ends.
        let mut apart = path.clone();
        apart.dedup_by(|a, b| vec3::length(sub(*a, *b)) < 1e-3);
        let count = if apart.len() < 2 || diameter <= 0.0 { 0 } else { 2 * sides.max(3) * apart.len() };
        RoundTube { path, diameter, color, stripe, sides, count, tints: [NO_TINT; 2] }
    }

    /// Its faces, each with its tint.
    pub(super) fn faces(&self) -> impl Iterator<Item = (TubeFace, u32)> + '_ {
        vec3::tube(&self.path, self.diameter / 2.0, self.sides).into_iter().map(|(tri, side)| {
            let normal = norm(cross(sub(tri[1], tri[0]), sub(tri[2], tri[0])));
            let (base, tint) = match self.stripe {
                Some(stripe) if side < self.sides / 3 => (stripe, self.tints[1]),
                _ => (self.color, self.tints[0]),
            };
            (TubeFace::new([tri[0], tri[1], tri[2], tri[2]], 3, normal, base), tint)
        })
    }
}

/// A normal of length 1 as the graphics card takes it: i8 × 3.
pub(super) fn packed_normal(n: V3) -> [i8; 3] {
    n.map(|c| (c.clamp(-1.0, 1.0) * 127.0).round() as i8)
}

/// [`SceneFace::tint`] of a face that keeps its colour.
pub(super) const NO_TINT: u32 = u32::MAX;

/// What a tint of the scene is: whose faces take its colour while highlighted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Tint {
    /// An item (enclosure and id) of the scene.
    Item((usize, u64)),
    /// A drive (enclosure and its machine), which only the selection highlights.
    Drive((usize, u64)),
    /// A PV array (its id): its modules, or its mounting.
    Array(u64, bool),
    /// The tops of a roof: building and roof (its id).
    Roof(usize, u64),
    /// A piece of a wire, cable or tube (its index in [`Scene3d::ways`]).
    Way(u32, Piece),
}

/// What a [`Tint::Way`] is of its way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Piece {
    /// Its colour, or its stripe, between its ends.
    Color,
    Stripe,
    /// A piece of an end (a ferrule, a terminal) in its own colour.
    End(Color32),
}

/// A wire, cable, tube or earthing line of a scene, highlighted without a new scene
/// ([`Highlight`]): selected, it takes the colour of the highlight, wider, and is drawn on
/// top of everything ([`SceneWay::top`]); while another wire is selected a wire is dimmed.
/// Its tints, its lines and the faces of its tubes point to it.
pub(super) struct SceneWay {
    pub of: WayOf,
    pub looks: Looks,
    /// How it is drawn on top while selected; none: where it is (an earthing line).
    pub top: Option<Top>,
}

/// What a [`SceneWay`] is.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum WayOf {
    Wire(usize),
    Route(String),
    /// An earth electrode or the lightning protection: the building and what it belongs to.
    Earthing(usize, lightning::Owner),
}

/// How a way looks selected and while another wire is selected: the least width (px)
/// of its lines in each, and its colour and stripe dimmed ([`super::wire_look`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Looks {
    pub least: [f32; 2],
    pub dimmed: (Color32, Option<Color32>),
}

/// A way drawn on top of everything while it is selected.
pub(super) enum Top {
    /// A round tube: its way ([`Scene3d::tube_paths`]), diameter, ends and the direction its
    /// flat ends face ([`with_ends`]).
    Tube { path: usize, diameter: f32, ends: Box<[EndLook; 2]>, up: V3 },
    /// A line through its points of a diameter.
    Line { points: Vec<V3>, diameter: f32 },
}

/// How a way of a scene is highlighted ([`Highlight::state`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum State {
    Plain,
    Selected,
    Dimmed,
}

/// The equipment that is not the current one in the view of an assistant ([`Others`]),
/// shown see-through or not at all without a new scene.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Rest {
    pub others: Others,
    /// The items that stay solid (their ids).
    pub kept: BTreeSet<u64>,
}

impl Rest {
    /// How the item `id` is shown.
    pub(super) fn of(&self, id: u64) -> Others {
        if self.kept.contains(&id) { Others::Solid } else { self.others }
    }

    /// How a face is shown: what belongs to a wall or a door, the cutouts of the mounting
    /// plate and what is no equipment stay solid.
    pub(super) fn face(&self, f: &SceneFace) -> Others {
        let equipment = f.side().is_none() && (f.obj().is_some() || f.item().is_some() && !f.decal);
        if self.others == Others::Solid || !equipment {
            return Others::Solid;
        }
        f.item().map_or(self.others, |(_, id)| self.of(id))
    }
}

/// What the 3D view highlights without a new scene: the wire selected and the items at
/// its ends, the cable or tube and the earthing line selected.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Highlight {
    pub wire: Option<usize>,
    pub ends: Option<(u64, u64)>,
    pub route: Option<String>,
    pub earthing: Option<(usize, lightning::Owner)>,
    /// The other wires, cables and tubes that follow with the one selected ([`super::Tool::FollowRoute`]).
    pub also: Vec<WayOf>,
    /// How the equipment that is not the current one is shown.
    pub rest: Rest,
}

impl Highlight {
    pub(super) fn is_empty(&self) -> bool {
        *self == Highlight::default()
    }

    /// How a way of `of` is drawn: selected, dimmed (a wire while another one is selected)
    /// or as it is.
    pub(super) fn state(&self, of: &WayOf) -> State {
        let selected = match of {
            WayOf::Wire(wi) => self.wire == Some(*wi),
            WayOf::Route(key) => self.route.as_ref() == Some(key),
            WayOf::Earthing(b, owner) => self.earthing == Some((*b, *owner)),
        };
        match selected || self.also.contains(of) {
            true => State::Selected,
            false if matches!(of, WayOf::Wire(_)) && self.wire.is_some() => State::Dimmed,
            false => State::Plain,
        }
    }

    /// The colour of a way of `of` while it is selected.
    fn color(of: &WayOf) -> Color32 {
        match of {
            WayOf::Earthing(..) => crate::env::selection(Color32::from_rgb(255, 150, 40)),
            _ => wire_highlight(),
        }
    }
}

/// The colour of the mounting of the PV array selected.
const SELECTED_MOUNTING: Color32 = Color32::from_rgb(240, 175, 110);

/// The light of the 3D view.
const LIGHT: V3 = [0.35, 0.75, 0.55];

/// The direction the light comes from (unit length).
pub(super) fn light() -> V3 {
    norm(LIGHT)
}

/// How bright a face with the normal `n` is lit: from 0.55 (turned from the light) to 1.
pub(super) fn shade(n: V3) -> f32 {
    0.55 + 0.45 * dot(n, light()).max(0.0)
}

/// The colour of a face with the normal `n` and the colour `base`.
pub(super) fn lit(base: Color32, n: V3) -> Color32 {
    let shade = shade(n);
    Color32::from_rgb((base.r() as f32 * shade) as u8, (base.g() as f32 * shade) as u8, (base.b() as f32 * shade) as u8)
}

/// A top face of a roof for picking (see [`Scene3d::roof_picks`]): its corners in view
/// coordinates and the same corners in the building's coordinates, the building and the
/// roof (its id).
pub(super) struct RoofPick {
    pub pts: Vec<V3>,
    pub plan: Vec<V3>,
    pub building: usize,
    pub roof: u64,
}

/// A wall, door or wall cutout that is painted over the equipment (translucent) when
/// seen from the outside and behind it when seen from the inside.
pub(super) struct SceneSide {
    pub normal: V3,
    pub at: V3,
    /// Layer seen from the inside.
    pub inside: u8,
    /// Left out when seen from the outside and the walls in front are hidden.
    pub hideable: bool,
    /// A cutout lying on its wall.
    pub decal: bool,
    /// Seen through from everywhere at [`GLASS_ALPHA`]: an installation zone, or a wall
    /// or floor opened to show the flush-mounted lines in it.
    pub glass: bool,
}

/// Opacity of what is drawn as glass ([`SceneSide::glass`]).
pub(super) const GLASS_ALPHA: f32 = 0.3;

impl SceneSide {
    pub fn outside(&self, eye: V3) -> bool {
        dot(self.normal, sub(eye, self.at)) > 0.0
    }

    /// Layer of its faces seen from `eye`; `None` when they are left out.
    pub fn layer(&self, eye: V3, hide_front: bool) -> Option<u8> {
        if self.glass {
            return Some(OUTER_WALLS);
        }
        match self.outside(eye) {
            true if hide_front && self.hideable => None,
            true => Some(OUTER_WALLS),
            false => Some(self.inside),
        }
    }
}

/// A line: a wire, cable, tube or routing path segment.
#[derive(Clone)]
pub(super) struct SceneLine {
    pub a: V3,
    pub b: V3,
    pub color: Color32,
    /// Second colour of a two-colour wire, along the middle.
    pub stripe: Option<Color32>,
    /// Least width (pixels).
    pub least: f32,
    /// Outer diameter (mm), drawn in perspective; 0 for none.
    pub diameter: f32,
    /// Drawn as a round tube by the graphics card ([`Scene3d::tubes`]).
    pub tube: bool,
    /// The way ([`Scene3d::ways`]) it is of, [`NONE`] for none, and whether it is a piece
    /// of an end of it.
    pub way: u32,
    pub end: bool,
}

impl Default for SceneLine {
    fn default() -> Self {
        SceneLine { a: [0.0; 3], b: [0.0; 3], color: Color32::TRANSPARENT, stripe: None, least: 0.0, diameter: 0.0, tube: false, way: NONE, end: false }
    }
}

/// A piece of a line among the equipment, cut where it enters and leaves the ducts.
pub(super) struct SceneWire {
    pub line: SceneLine,
    /// Duct (index in [`Scene3d::objects`]) it runs in.
    pub inside: Option<usize>,
}

/// Name of a device on its front face, or a warning at a point (a cable that is not
/// drawn: it could not be routed).
pub(super) struct SceneLabel {
    pub at: V3,
    /// Direction its front faces (none for a warning: seen from everywhere).
    pub normal: V3,
    /// Smaller side of the front (mm).
    pub size: f32,
    pub tag: String,
    pub warning: bool,
    /// The item it names (its id).
    pub item: Option<u64>,
}

/// Faces in a run of [`Scene3d::face_runs`].
pub(super) const FACE_RUN: usize = 32;

/// The content of the 3D view; see the module documentation.
#[derive(Default)]
pub(super) struct Scene3d {
    /// Tells this scene from every other one (the graphics card keeps its upload).
    pub id: u64,
    /// What it was built from.
    pub(super) analysis: u64,
    pub(super) layout: panel::Layout,
    pub(super) state: u64,
    /// The layout of its wires, cables and tubes it is shown without until it is ready
    /// (its key, see [`Layouts`]).
    pub(super) waiting: Option<u64>,
    pub faces: Vec<SceneFace>,
    /// The items whose faces take a colour of their own while highlighted
    /// ([`SceneFace::tint`]): the selection and what is linked to it change their colours
    /// without a new scene ([`PanelUi::tints_3d`]).
    pub tints: Vec<Tint>,
    /// The models the graphics card draws as instances of a mesh (the faces of their tints
    /// are left out of its other faces).
    pub instances: super::instancing::Instances,
    pub sides: Vec<SceneSide>,
    /// Lines on top of everything.
    pub lines: Vec<SceneLine>,
    /// Lines among the equipment.
    pub wires: Vec<SceneWire>,
    /// The lines with a diameter as round tubes, bent round their corners, for the
    /// graphics card (the processor draws the lines): their faces are made only for it
    /// ([`RoundTube::faces`]); the flat pieces of their ends and the cable ties round them
    /// as faces.
    pub round_tubes: Vec<RoundTube>,
    pub tubes: Vec<TubeFace>,
    /// The tints of `tubes`: from the face of each (its index) on, until the next.
    pub tube_tints: Vec<(u32, u32)>,
    /// The wires, cables, tubes and earthing lines that can be highlighted ([`Highlight`]).
    pub ways: Vec<SceneWay>,
    /// Boxes (min, max) of the equipment, and which of them are ducts.
    pub objects: Vec<(V3, V3)>,
    pub ducts: Vec<bool>,
    /// The boxes of `objects` widened to the faces of their objects (a model may stick
    /// out of the box of its item, see [`reach`]); empty: the same as `objects`.
    pub reach: Vec<(V3, V3)>,
    /// A tree over `reach` that finds the objects in view (see [`super::view3d::project`]).
    pub bvh: openecraft_core::parts::bvh::Bvh,
    /// The item each of `objects` is (none: not pickable, like the drives).
    pub object_item: Vec<Option<(usize, u64)>>,
    /// The faces of each of `objects` that are an item's, for the exact hit in its box.
    pub object_faces: Vec<Vec<u32>>,
    /// Faces pickable that belong to no object (rails, cutouts, PV arrays), grouped by
    /// what they are (item or PV array), see [`Scene3d::index_picks`].
    pub loose_faces: Vec<Vec<u32>>,
    /// A tree over the boxes of the groups of `loose_faces`.
    pub loose_bvh: openecraft_core::parts::bvh::Bvh,
    /// A tree over the boxes of runs of [`FACE_RUN`] faces in their order (those of an item
    /// lie together): the solid face under the pointer without a test of every face.
    pub face_runs: openecraft_core::parts::bvh::Bvh,
    /// Front edges of the enclosures.
    pub outlines: Vec<(V3, V3)>,
    /// The boundary of the plot on the ground and the reference point.
    pub plot_lines: Vec<(V3, V3)>,
    pub labels: Vec<SceneLabel>,
    /// Branch points of the bundles.
    pub branches: Vec<V3>,
    /// Segments of the wires and routes for picking.
    pub picks: Vec<(V3, V3, RouteRef)>,
    /// A tree over the boxes of `picks`: those near the pointer without a test of each
    /// ([`Scene3d::picks_near`]).
    pub pick_tree: openecraft_core::parts::bvh::Bvh,
    /// Segments of the earth electrodes and the lightning protection for picking: the
    /// building and what they belong to.
    pub earthing_picks: Vec<(V3, V3, (usize, lightning::Owner))>,
    /// The tops of the roofs for picking.
    pub roof_picks: Vec<RoofPick>,
    /// The tubes drawn: the way of each, its radius and what it is.
    pub tube_paths: Vec<(Vec<V3>, f32, RouteRef)>,
    /// The ferrules at the ends of the wires and cores, from the tip to the end of the collar.
    pub ferrules: Vec<(super::terminations::EndOf, [V3; 2], RouteRef)>,
    /// How far each of them runs straight out of its first and its last point (its
    /// ferrules or terminals there, [`EndLook::straight`]).
    pub straight_ends: Vec<[f32; 2]>,
    /// Box around everything.
    pub bounds: (V3, V3),
}

/// What the wires, cables and tubes of a scene are laid out from ([`bundles::lay_out`]),
/// owned to go to another thread.
pub(super) struct LayoutInput {
    ways: Vec<LayoutWay>,
    obstacles: Vec<(V3, V3)>,
    channels: Vec<Channel>,
    insides: Vec<(V3, V3)>,
}

/// A [`Way`] of a [`LayoutInput`].
struct LayoutWay {
    points: Vec<V3>,
    bends: Vec<f32>,
    diameter: f32,
    rest: V3,
    below: f32,
    steps: usize,
    held: bool,
    tied: bool,
    layer: i32,
    leave: [V3; 2],
    straight: [f32; 2],
}

impl LayoutInput {
    /// Tells this input from every other one.
    fn key(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for w in &self.ways {
            (w.points.len(), w.bends.len(), w.steps, w.held, w.tied, w.layer).hash(&mut h);
            w.points.iter().chain(&w.leave).flatten().chain(&w.bends).chain(&w.rest).chain(&w.straight).chain([&w.diameter, &w.below]).for_each(|v| v.to_bits().hash(&mut h));
        }
        (self.obstacles.len(), self.insides.len(), self.channels.len()).hash(&mut h);
        for c in &self.channels {
            (c.from_floor, c.rim.to_bits(), c.wall.to_bits()).hash(&mut h);
        }
        let boxes = self.obstacles.iter().chain(&self.insides).chain(self.channels.iter().map(|c| &c.inside));
        boxes.flat_map(|(lo, hi)| lo.iter().chain(hi)).chain(self.channels.iter().flat_map(|c| &c.floor)).for_each(|v| v.to_bits().hash(&mut h));
        h.finish()
    }

    /// The ways laid out; `None` when `progress` (rounds done, of all) answers false.
    fn lay_out(&self, progress: &dyn Fn(usize, usize) -> bool) -> Option<Vec<Vec<V3>>> {
        let ways: Vec<Way> = self.ways.iter().map(|w| Way { points: &w.points, radii: &w.bends, diameter: w.diameter, rest: w.rest, below: w.below, steps: w.steps, held: w.held, tied: w.tied, layer: w.layer, leave: w.leave, straight: w.straight }).collect();
        bundles::lay_out(&ways, LANE_CELL, &self.obstacles, &self.channels, &self.insides, progress)
    }
}

/// The layouts of the 3D view: the last one worked out (by the key of its input), kept
/// while the input stays the same, and the one being worked out on another thread.
pub(super) struct Layouts {
    laid: Option<(u64, Arc<Vec<Vec<V3>>>)>,
    laying: Option<Laying>,
    /// The key of a layout that failed (is not tried again).
    failed: Option<u64>,
    /// How long (ms) a scene waits for its layout.
    pub(super) wait: u32,
}

/// A layout being worked out: its key and its job (progress and stop).
struct Laying {
    key: u64,
    job: crate::jobs::Job<Option<Vec<Vec<V3>>>>,
}

impl Default for Layouts {
    fn default() -> Self {
        // Tests wait for the layout of each scene, as without threads.
        Layouts { laid: None, laying: None, failed: None, wait: if cfg!(test) { u32::MAX } else { LAYOUT_WAIT } }
    }
}

impl Layouts {
    /// Takes the layout worked out on another thread once it is there.
    pub(super) fn collect(&mut self) {
        let Some(laying) = &self.laying else { return };
        match laying.job.take() {
            Some(Ok(Some(ways))) => self.laid = Some((laying.key, Arc::new(ways))),
            Some(Ok(None)) => {}
            Some(Err(_)) => self.failed = Some(laying.key),
            None => return,
        }
        self.laying = None;
    }

    /// The layout of `key` is being worked out.
    pub(super) fn running(&self, key: u64) -> bool {
        self.laying.as_ref().is_some_and(|l| l.key == key)
    }

    /// A scene waiting for the layout of `key` is to be built again: it is done, or it is
    /// neither being worked out nor failed.
    fn outdated(&self, key: u64) -> bool {
        self.laid.as_ref().is_some_and(|l| l.0 == key) || (!self.running(key) && self.failed != Some(key))
    }

    /// How far the layout being worked out is, 0 … 1; `None` without one.
    pub(super) fn progress(&self) -> Option<f32> {
        Some(self.laying.as_ref()?.job.progress().fraction)
    }

    /// The ways of `input` laid out: kept, or worked out on another thread (`start`; one
    /// for another input is stopped), waiting for it a moment. Otherwise the key it is
    /// waited for.
    fn get(&mut self, ctx: &egui::Context, input: LayoutInput, start: bool) -> Result<Arc<Vec<Vec<V3>>>, u64> {
        let key = input.key();
        if let Some((k, ways)) = &self.laid {
            if *k == key {
                return Ok(ways.clone());
            }
        }
        if !self.running(key) && self.failed != Some(key) {
            if let Some(old) = self.laying.take() {
                old.job.cancel();
            }
            if !start {
                return Err(key);
            }
            let job = crate::jobs::Job::start_with(String::new(), ctx, move |c| {
                input.lay_out(&|n, total| {
                    c.progress(if total > 0 { n as f32 / total as f32 } else { 0.0 }, "");
                    !c.cancelled()
                })
            });
            self.laying = Some(Laying { key, job });
        }
        let mut waited = 0;
        loop {
            self.collect();
            if !self.running(key) || waited >= self.wait {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
            waited += 1;
        }
        match &self.laid {
            Some((k, ways)) if *k == key => Ok(ways.clone()),
            _ => Err(key),
        }
    }
}

static NEXT_SCENE: AtomicU64 = AtomicU64::new(1);

impl Scene3d {
    /// A scene of nothing but `faces`, with no layout behind it (see [`super::faces3d`]).
    pub(super) fn of_faces(faces: Vec<SceneFace>) -> Scene3d {
        let pts: Vec<V3> = faces.iter().flat_map(|f| f.pts[..f.n as usize].to_vec()).collect();
        let bounds = if pts.is_empty() { ([0.0; 3], [0.0; 3]) } else { bounds(&pts) };
        Scene3d { id: NEXT_SCENE.fetch_add(1, Ordering::Relaxed), bounds, faces, ..Default::default() }
    }

    /// How the line `l` is drawn while `h` is highlighted: its colour, stripe and least
    /// width; none while it is drawn on top instead ([`Scene3d::top_lines`]).
    pub(super) fn look(&self, l: &SceneLine, h: &Highlight) -> Option<(Color32, Option<Color32>, f32)> {
        let plain = Some((l.color, l.stripe, l.least));
        let Some(way) = self.ways.get(l.way as usize).filter(|_| !h.is_empty()) else { return plain };
        match h.state(&way.of) {
            State::Plain => plain,
            State::Selected if way.top.is_some() => None,
            State::Selected => Some((if l.end { l.color } else { Highlight::color(&way.of) }, None, way.looks.least[0])),
            State::Dimmed if l.end => Some((dimmed_end(l.color), None, way.looks.least[1])),
            State::Dimmed => Some((way.looks.dimmed.0, way.looks.dimmed.1, way.looks.least[1])),
        }
    }

    /// The lines of the ways selected in `h` drawn on top of everything: in the colour of
    /// the highlight without their stripes, their ends in their own colours.
    pub(super) fn top_lines(&self, h: &Highlight) -> Vec<SceneLine> {
        let mut out = Vec::new();
        if h.wire.is_none() && h.route.is_none() {
            return out;
        }
        for (i, way) in self.ways.iter().enumerate().filter(|(_, w)| w.top.is_some() && h.state(&w.of) == State::Selected) {
            let (color, least, way_index) = (Highlight::color(&way.of), way.looks.least[0], i as u32);
            match way.top.as_ref() {
                Some(Top::Tube { path, diameter, ends, up }) => {
                    for d in with_ends(&self.tube_paths[*path].0, *diameter, color, None, ends, *up) {
                        out.extend(d.path.windows(2).map(|seg| SceneLine { a: seg[0], b: seg[1], color: d.color, stripe: None, least, diameter: d.diameter, tube: true, way: way_index, end: d.end }));
                    }
                }
                Some(Top::Line { points, diameter }) => out.extend(points.windows(2).map(|seg| SceneLine { a: seg[0], b: seg[1], color, stripe: None, least, diameter: *diameter, tube: false, way: way_index, end: false })),
                None => {}
            }
        }
        out
    }

    /// A new way of `of` looking `looks`, drawn on top as `top` while selected: its index.
    fn add_way(&mut self, of: WayOf, looks: Looks, top: Option<Top>) -> u32 {
        self.ways.push(SceneWay { of, looks, top });
        self.ways.len() as u32 - 1
    }

    /// A new tint of the way `way`.
    fn way_tint(&mut self, way: u32, piece: Piece) -> u32 {
        self.tints.push(Tint::Way(way, piece));
        self.tints.len() as u32 - 1
    }

    /// Adds the faces of a tube that take the colour of `tint`.
    pub(super) fn add_tubes(&mut self, faces: impl IntoIterator<Item = TubeFace>, tint: u32) {
        let mut faces = faces.into_iter().peekable();
        if faces.peek().is_some() && self.tube_tints.last().is_none_or(|r| r.1 != tint) {
            self.tube_tints.push((self.tubes.len() as u32, tint));
        }
        self.tubes.extend(faces);
    }

    /// The faces of the tubes the graphics card draws, each with its tint: the round tubes
    /// made here, then the flat ones.
    pub(super) fn tube_faces(&self) -> impl Iterator<Item = (TubeFace, u32)> + '_ {
        let mut run = 0;
        let flat = self.tubes.iter().enumerate().map(move |(i, f)| {
            while self.tube_tints.get(run + 1).is_some_and(|r| r.0 as usize <= i) {
                run += 1;
            }
            (*f, self.tube_tints.get(run).filter(|r| r.0 as usize <= i).map_or(NO_TINT, |r| r.1))
        });
        self.round_tubes.iter().flat_map(|t| t.faces()).chain(flat)
    }
}

/// Hash of a set whatever the order of its elements.
fn unordered<T: Hash>(items: impl Iterator<Item = T>) -> u64 {
    items
        .map(|x| {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            x.hash(&mut h);
            h.finish()
        })
        .fold(0u64, u64::wrapping_add)
}

/// A wire's way along the plate lifted over the boxes it would pass through: just
/// before one it rises in front of it (half its thickness and a little more), just
/// after it it goes down again.
fn over(points: &[V3], blockers: &[(V3, V3)], ducts: &[(V3, V3)], half: f32, bend: f32) -> Vec<V3> {
    let margin = half + 2.0;
    let mut out: Vec<V3> = points.first().copied().into_iter().collect();
    for s in points.windows(2) {
        let (a, b) = (s[0], s[1]);
        let at = |t: f32| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
        // Where the stretch runs inside the cable ducts: it goes up behind a duct and
        // comes down before one, through their walls, not their covers.
        let in_ducts: Vec<(f32, f32)> = ducts.iter().filter_map(|(lo, hi)| vec3::segment_in_box(a, b, (*lo, *hi))).collect();
        // The stretches inside the boxes (grown by the wire) and how far in front of the
        // plate their fronts are, joined where they overlap.
        // It rises and comes down a bend radius before and behind them, so that its
        // bends stay clear of their corners.
        let reach = bend / vec3::dist(a, b).max(1e-3);
        let mut hits: Vec<(f32, f32, f32)> = blockers
            .iter()
            .filter_map(|(lo, hi)| vec3::segment_in_box(a, b, (lo.map(|v| v - margin), hi.map(|v| v + margin))).map(|(t0, t1)| ((t0 - reach).max(0.0), (t1 + reach).min(1.0), hi[2] + margin)))
            .filter(|h| h.2 > a[2].max(b[2]))
            .collect();
        hits.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut joined: Vec<(f32, f32, f32)> = Vec::new();
        for h in hits {
            match joined.last_mut() {
                Some(last) if h.0 <= last.1 => *last = (last.0, last.1.max(h.1), last.2.max(h.2)),
                _ => joined.push(h),
            }
        }
        for (t0, t1, front) in joined {
            // Lifted outside the ducts only: inside them it stays under their covers.
            let mut pieces = vec![(t0, t1)];
            for &(d0, d1) in &in_ducts {
                pieces = pieces.into_iter().flat_map(|(a, b)| [(a, b.min(d0)), (a.max(d1), b)]).filter(|(a, b)| b - a > 1e-4).collect();
            }
            for (t0, t1) in pieces {
                let (p, q) = (at(t0), at(t1));
                out.extend([p, [p[0], p[1], front], [q[0], q[1], front], q]);
            }
        }
        out.push(b);
    }
    out.dedup_by(|x, y| vec3::dist(*x, *y) < 0.01);
    // No dip back down where a lifted stretch ends right where the way rises again
    // (the connection point straight above the last point along the plate).
    for i in 1..out.len().saturating_sub(1) {
        let (p, q, r) = (out[i - 1], out[i], out[i + 1]);
        if q[2] < p[2] && r[2] > q[2] && (r[0] - q[0]).abs() < 1e-3 && (r[1] - q[1]).abs() < 1e-3 {
            out[i][2] = p[2].min(r[2]);
        }
    }
    out
}

/// A wire's way along the plate from a connection point of its own device (box `own`)
/// at `height`: the points of the way inside the device (seen on the plate) left out, it
/// leaves at that height to above the first one outside, then goes down to it.
fn leave_device(along: &mut Vec<V3>, own: (V3, V3), height: f32) {
    let inside = |q: &V3| q[0] > own.0[0] && q[0] < own.1[0] && q[1] > own.0[1] && q[1] < own.1[1];
    let n = along.iter().take_while(|q| inside(q)).count();
    if n == 0 || n >= along.len() {
        return;
    }
    along.drain(..n);
    let q = along[0];
    along.insert(0, [q[0], q[1], height]);
}

/// A wire's way along the plate that starts right below its connection point `terminal`
/// (one on the outline of its device, as the generated ones): it leaves the opening at
/// its height along its `axis` (along the plate), `lead` far (half the first stretch at
/// most where that runs the same way), and comes down there, not straight back along the
/// device; on to the ducts as before.
fn out_of_terminal(along: &mut Vec<V3>, terminal: V3, axis: Option<V3>, lead: f32) {
    let Some(x) = axis.filter(|x| x[2].abs() < 0.9) else { return };
    if along.len() < 2 || (along[0][0] - terminal[0]).abs() > 0.01 || (along[0][1] - terminal[1]).abs() > 0.01 {
        return;
    }
    // (Points right below the first one are no stretch of their own.)
    let flat = |p: V3, q: V3| ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
    while along.len() > 2 && flat(along[0], along[1]) < 1.0 && (along[1][2] - along[0][2]).abs() < 1.0 {
        along.remove(1);
    }
    let (a, b) = (along[0], along[1]);
    let len = flat(a, b);
    let ahead = (b[0] - a[0]) * x[0] + (b[1] - a[1]) * x[1] > 0.5 * len;
    let lead = if ahead { lead.min(len / 2.0) } else { lead };
    let q = [a[0] + x[0] * lead, a[1] + x[1] * lead];
    along.splice(0..1, [[q[0], q[1], terminal[2] + x[2] * lead], [q[0], q[1], a[2]]]);
}

/// The tip of a wire end in the opening of the connection point `at` of a door device that
/// opens along the door (its wire comes straight out of it with the loop only,
/// [`panel::Route::looped`]) or to the rear.
fn in_door_terminal(at: V3, axis: Option<V3>, look: &EndLook, looped: bool) -> Option<V3> {
    axis.filter(|x| looped || x[2] < -0.9).map(|x| sub(at, vec3::scale(x, look.inserted())))
}

/// The openings of the connection points of a device drawn as a box (its part has no
/// 3D model of its own): a dark square on the face each opens in, around the point.
#[allow(clippy::too_many_arguments)]
fn openings(s: &mut Scene3d, prj: &Project, e: &panel::Enclosure, it: &panel::PanelItem, pose: &SitePose, obj: Option<usize>, k: usize, lit: &dyn Fn(Color32, V3) -> Color32) {
    let modelled = panel::part_by_number(prj, &it.part).is_some_and(|p| p.model_3d.is_some());
    if it.kind != ItemKind::Device || it.face == Face::Door || modelled {
        return;
    }
    let up = |q: V3| [q[0], e.height - q[1], q[2]];
    for pt in panel::device_points(prj, it) {
        let c = panel::face_point(e, it.face, pt.pos);
        let a = norm(sub(panel::face_point(e, it.face, vec3::add(pt.pos, pt.dir)), c));
        let u = norm(cross(a, if a[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
        let v = cross(a, u);
        let at = |du: f32, dv: f32| pose.apply(up(vec3::add(c, vec3::add(vec3::scale(a, 0.2), vec3::add(vec3::scale(u, du), vec3::scale(v, dv))))));
        let half = OPENING / 2.0;
        let normal = pose.turn([a[0], -a[1], a[2]]);
        let pts = [at(-half, -half), at(half, -half), at(half, half), at(-half, half)];
        s.faces.push(SceneFace { decal: true, ..SceneFace::new(pts, 4, normal, lit(OPENING_COLOR, normal), EQUIPMENT).with_obj(obj).with_item(Some((k, it.id))) });
    }
}

/// A wire's way out of its device ([`leave_device`]) that comes down less than its
/// thickness beside the connection point comes down right under it: straight out of
/// the terminal, without a kink.
fn under_terminal(along: &mut [V3], terminal: V3, diameter: f32) {
    if along.len() < 2 {
        return;
    }
    let (top, q) = (along[0], along[1]);
    if top[0] != q[0] || top[1] != q[1] {
        return;
    }
    let off = ((q[0] - terminal[0]).powi(2) + (q[1] - terminal[1]).powi(2)).sqrt();
    if off > 1e-3 && off < diameter {
        along[0] = [terminal[0], terminal[1], top[2]];
        along[1] = [terminal[0], terminal[1], q[2]];
    }
}

/// A wire's way out of its device ([`leave_device`]) whose first point outside the
/// device lies in a cable duct: it comes down from the connection point's height to
/// the duct's depth just before the duct's wall (seen on the plate), not inside the
/// duct through its cover.
fn down_before_duct(along: &mut Vec<V3>, terminal: V3, ducts: &[(V3, V3)], half: f32) {
    if along.len() < 2 {
        return;
    }
    let (top, q) = (along[0], along[1]);
    if top[0] != q[0] || top[1] != q[1] {
        return;
    }
    let inside = |p: V3, (lo, hi): &(V3, V3)| p[0] > lo[0] && p[0] < hi[0] && p[1] > lo[1] && p[1] < hi[1];
    let Some(d) = ducts.iter().find(|d| inside(q, d) && !inside(terminal, d)) else { return };
    // Where the way from the terminal to the point in the duct enters the duct.
    let (a, b) = (terminal, q);
    let mut entering: f32 = 0.0;
    for k in 0..2 {
        if (b[k] - a[k]).abs() > 1e-6 {
            let (t1, t2) = ((d.0[k] - a[k]) / (b[k] - a[k]), (d.1[k] - a[k]) / (b[k] - a[k]));
            entering = entering.max(t1.min(t2));
        }
    }
    let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
    if len < 1e-3 {
        return;
    }
    let t = (entering - (half + 2.0) / len).clamp(0.0, 1.0);
    let c = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    along.splice(0..1, [[c[0], c[1], top[2]], [c[0], c[1], q[2]]]);
}

/// The fingers (indices) a tube passes through: each of `ways` with its radius, the
/// fingers with the duct they belong to (index into `ducts`) and their box.
fn fingers_hit(fingers: &[(usize, std::ops::Range<usize>, (V3, V3))], ways: &[(Vec<V3>, f32)], ducts: &[(V3, V3)]) -> Vec<usize> {
    let grow = |(lo, hi): (V3, V3), r: f32| (lo.map(|v| v - r), hi.map(|v| v + r));
    let meet = |a: (V3, V3), b: (V3, V3)| (0..3).all(|k| a.0[k] <= b.1[k] && b.0[k] <= a.1[k]);
    let way_boxes: Vec<(V3, V3)> = ways.iter().map(|(pts, r)| grow(bounds(pts), *r)).collect();
    // The ways near each duct.
    let mut near: std::collections::HashMap<usize, Vec<usize>> = std::collections::HashMap::new();
    let mut hit = Vec::new();
    for (f, (duct, _, bx)) in fingers.iter().enumerate() {
        let close = near.entry(*duct).or_insert_with(|| (0..ways.len()).filter(|&w| meet(way_boxes[w], ducts[*duct])).collect());
        let through = close.iter().any(|&w| {
            let (pts, r) = &ways[w];
            let bx = grow(*bx, *r);
            meet(way_boxes[w], bx) && pts.windows(2).any(|s| vec3::segment_in_box(s[0], s[1], bx).is_some())
        });
        if through {
            hit.push(f);
        }
    }
    hit
}

/// Colours of the parts of a building.
const ROOF_TOP: Color32 = Color32::from_rgb(160, 82, 60);
/// The top of the roof picked in the 3D view.
pub(super) const SELECTED_ROOF: Color32 = Color32::from_rgb(232, 140, 70);
const ROOF_UNDERSIDE: Color32 = Color32::from_rgb(205, 180, 140);
const ROOF_EDGE: Color32 = Color32::from_rgb(130, 70, 52);
const GABLE: Color32 = Color32::from_rgb(222, 216, 204);
const GLASS: Color32 = Color32::from_rgb(120, 170, 215);
const WINDOW_FRAME: Color32 = Color32::from_rgb(80, 84, 90);
const PV_CELLS: Color32 = Color32::from_rgb(28, 40, 78);
const PV_FRAME: Color32 = Color32::from_rgb(58, 60, 66);
const PV_MOUNTING: Color32 = Color32::from_rgb(176, 180, 186);
const PV_EARTH: Color32 = Color32::from_rgb(70, 170, 80);
const STAIR: Color32 = Color32::from_rgb(196, 184, 160);
const SLAB: Color32 = Color32::from_rgb(168, 168, 172);

/// Colour of the installation zones of a kind: horizontal blue, vertical green, in the
/// floor and the ceiling orange.
pub(super) fn zone_color(kind: openecraft_core::routing3d::ZoneKind) -> Color32 {
    use openecraft_core::routing3d::ZoneKind as K;
    match kind {
        K::AboveFloor | K::BelowCeiling => Color32::from_rgb(70, 140, 230),
        K::BesideCorners | K::BesideDoors | K::BesideWindows => Color32::from_rgb(60, 180, 110),
        K::Floor | K::Ceiling => Color32::from_rgb(240, 150, 50),
    }
}

fn face_normal(pts: &[V3]) -> V3 {
    norm(cross(sub(pts[1], pts[0]), sub(pts[2], pts[0])))
}

/// A flat face of any number of corners (in the order of its normal) as faces of the
/// scene: itself, or the triangles of a fan.
fn add_poly(s: &mut Scene3d, pts: &[V3], normal: V3, color: Color32, layer: u8, side: Option<usize>, decal: bool) {
    let face = |q: [V3; 4], n: u8| SceneFace { outline: pts.len() <= 4, decal, ..SceneFace::new(q, n, normal, color, layer).with_side(side) };
    match pts.len() {
        0..=2 => {}
        3 => s.faces.push(face([pts[0], pts[1], pts[2], pts[2]], 3)),
        4 => s.faces.push(face([pts[0], pts[1], pts[2], pts[3]], 4)),
        _ => {
            for k in 1..pts.len() - 1 {
                s.faces.push(face([pts[0], pts[k], pts[k + 1], pts[k + 1]], 3));
            }
        }
    }
}

/// A wall (or the ceiling: `slab`) of a room as a box `(min, max)` in the room's 3D
/// coordinates (y up from the floor) cut by the sloped ceiling: the faces of its pieces,
/// each up to the ceiling there (the ceiling `t` thick on it).
fn cut_room_box(c: &Ceiling, (min, max): (V3, V3), slab: bool, t: f32) -> Vec<(Vec<V3>, V3)> {
    let (lo, hi) = ([min[0], min[2]], [max[0], max[2]]);
    let rect = [[lo[0], lo[1]], [hi[0], lo[1]], [hi[0], hi[1]], [lo[0], hi[1]]];
    // The sides of the pieces on the box's own sides.
    let on = |a: [f32; 2], b: [f32; 2]| (0..2).any(|k| ((a[k] - lo[k]).abs() < 0.5 && (b[k] - lo[k]).abs() < 0.5) || ((a[k] - hi[k]).abs() < 0.5 && (b[k] - hi[k]).abs() < 0.5));
    let mut out = Vec::new();
    for (poly, lin) in c.pieces(&rect) {
        let (bottom, top) = if slab { (lin, lin.plus(t)) } else { (Lin::constant(min[1]), lin.plus(t)) };
        // Not where the roof comes down below the bottom.
        let poly = roofs::clip(&poly, bottom.minus(top).plus(1.0));
        out.extend(roofs::prism(&poly, bottom, top, on));
    }
    out
}

impl PanelUi {
    /// The floor slabs of the rooms of the buildings shown, their stairs and roofs (with
    /// the gable walls and roof windows), seen from outside like the walls, and the PV
    /// arrays on the roofs.
    fn building_faces(&self, s: &mut Scene3d, prj: &Project, ei: usize, shown: &[(usize, SitePose)], lit: &dyn Fn(Color32, V3) -> Color32) {
        let frame = self.view_frame(prj, ei);
        let to_view = |q: V3| frame.map_or(q, |f| f.local(q));
        let turn = |n: V3| frame.map_or(n, |f| f.unturn(n));
        let layout = &prj.layout;
        let plant = panel::site_poses(prj);
        for bi in self.buildings_3d(prj, ei) {
            let b = &layout.buildings[bi];
            let bp = bld::building_pose(b);
            // The level shown alone: the stairs reaching it, no roofs.
            let level = self.level_3d().and_then(|l| bld::level_by_id(layout, l));
            let geos: Vec<stairs::StairGeometry> = b
                .stairs
                .iter()
                .filter_map(|st| stairs::geometry(b, st))
                .filter(|g| level.is_none_or(|l| g.from <= l.elevation + 0.5 && g.to >= l.elevation - 0.5))
                .collect();
            // The floor slab of each room shown, open where a stair comes up through it.
            for &(k, pose) in shown.iter().filter(|(k, _)| bld::building_of(layout, *k) == Some(bi)) {
                let e = &layout.enclosures[k];
                let Some(level) = bld::level_by_id(layout, e.level) else { continue };
                let room = plant[k];
                let holes: Vec<([f32; 2], [f32; 2])> = geos
                    .iter()
                    .filter(|g| g.from < level.elevation - 0.5 && g.to >= level.elevation - 0.5)
                    .map(|g| {
                        let pts: Vec<[f32; 2]> = g.pieces.iter().flat_map(|p| p.outline.iter()).map(|&[x, z]| {
                            let v = room.local(bp.apply([x, 0.0, z]));
                            [v[0], v[2]]
                        }).collect();
                        panel::bounds(&pts)
                    })
                    .collect();
                for cell in roofs::floor_polys(e) {
                    let mut parts = vec![cell];
                    for &(hlo, hhi) in &holes {
                        let hole = vec![[hlo[0], hlo[1]], [hhi[0], hlo[1]], [hhi[0], hhi[1]], [hlo[0], hhi[1]]];
                        parts = parts.into_iter().flat_map(|p| outside_of(&p, &hole)).collect();
                    }
                    // Opened to show the lines in the floor: seen through.
                    let side = self.open_walls.then(|| {
                        s.sides.push(SceneSide { normal: pose.turn([0.0, 1.0, 0.0]), at: pose.apply([0.0, 0.0, 0.0]), inside: 0, hideable: false, decal: false, glass: true });
                        s.sides.len() - 1
                    });
                    for p in parts {
                        for (pts, n) in roofs::prism(&p, Lin::constant(-bld::SLAB), Lin::constant(0.0), |_, _| true) {
                            let n = pose.turn(n);
                            add_poly(s, &pts.iter().map(|&q| pose.apply(q)).collect::<Vec<V3>>(), n, lit(SLAB, n), 1, side, false);
                        }
                    }
                }
            }
            // The stairs: steps, landings and newels.
            for g in &geos {
                for piece in &g.pieces {
                    for (pts, n) in roofs::prism(&piece.outline, Lin::constant(piece.bottom), Lin::constant(piece.top), |_, _| true) {
                        let n = turn(bp.turn(n));
                        add_poly(s, &pts.iter().map(|&q| to_view(bp.apply(q))).collect::<Vec<V3>>(), n, lit(STAIR, n), 1, None, false);
                    }
                }
            }
            // The earth electrodes and the lightning protection (on the roofs only with
            // them).
            if level.is_none() {
                for line in lightning::plant_lines(prj, &plant, bi) {
                    let on_roof = matches!(line.what, lightning::Line::Lps(LpsKind::AirTermination | LpsKind::Roof | LpsKind::Rod));
                    if on_roof && self.hide_ceiling {
                        continue;
                    }
                    // Selected, in the selection colour without its stripe and wider.
                    let (color, stripe, least) = earthing_look(line.what);
                    let diameter = line.diameter;
                    let way = s.add_way(WayOf::Earthing(bi, line.owner), Looks { least: [least + 1.5, least], dimmed: (color, stripe) }, None);
                    let mut pts: Vec<V3> = line.points.iter().map(|&q| to_view(q)).collect();
                    if let [q] = pts[..] {
                        // A test joint: a short thick piece of the down conductor.
                        pts = vec![[q[0], q[1] - 40.0, q[2]], [q[0], q[1] + 40.0, q[2]]];
                    }
                    for w in pts.windows(2) {
                        s.wires.push(SceneWire { line: SceneLine { a: w[0], b: w[1], color, stripe, least, diameter, way, ..Default::default() }, inside: None });
                        s.earthing_picks.push((w[0], w[1], (bi, line.owner)));
                    }
                }
            }
            if self.hide_ceiling || level.is_some() {
                continue;
            }
            // The roofs: translucent from outside like the walls, behind everything from
            // the attic. A roof window lies on its slope: drawn with it (after it), so the
            // slope seen through never covers it.
            for r in &b.roofs {
                let faces = roofs::roof_faces(b, r);
                let mut tops: Vec<(usize, Vec<[f32; 2]>)> = Vec::new();
                // Picked, its tops take a colour of their own ([`PanelUi::tints_3d`]).
                let tint = s.tints.len() as u32;
                s.tints.push(Tint::Roof(bi, r.id));
                for f in &faces {
                    let base = match f.kind {
                        RoofFaceKind::Top => ROOF_TOP,
                        RoofFaceKind::Underside => ROOF_UNDERSIDE,
                        RoofFaceKind::Edge => ROOF_EDGE,
                        RoofFaceKind::Gable => GABLE,
                        RoofFaceKind::Glass => GLASS,
                        RoofFaceKind::Frame => WINDOW_FRAME,
                        RoofFaceKind::Module => PV_CELLS,
                        RoofFaceKind::ModuleFrame => PV_FRAME,
                        RoofFaceKind::Mounting => PV_MOUNTING,
                        RoofFaceKind::Earthing => PV_EARTH,
                    };
                    let pts: Vec<V3> = f.pts.iter().map(|&q| to_view(q)).collect();
                    let n = turn(f.normal);
                    let centre = [0, 1, 2].map(|i| pts.iter().map(|q| q[i]).sum::<f32>() / pts.len() as f32);
                    let window = matches!(f.kind, RoofFaceKind::Glass | RoofFaceKind::Frame);
                    let plan = [0, 1, 2].map(|i| f.pts.iter().map(|q| q[i]).sum::<f32>() / f.pts.len() as f32);
                    let on = tops.iter().find(|(_, poly)| window && inside_plan(poly, [plan[0], plan[2]])).map(|t| t.0);
                    let side = match on {
                        Some(side) => side,
                        None => {
                            s.sides.push(SceneSide { normal: turn(f.outward), at: centre, inside: 0, hideable: true, decal: false, glass: false });
                            s.sides.len() - 1
                        }
                    };
                    if f.kind == RoofFaceKind::Top {
                        tops.push((side, f.pts.iter().map(|q| [q[0], q[2]]).collect()));
                        s.roof_picks.push(RoofPick { pts: pts.clone(), plan: f.pts.iter().map(|&q| bp.local(q)).collect(), building: bi, roof: r.id });
                    }
                    let first = s.faces.len();
                    add_poly(s, &pts, n, lit(base, n), 0, Some(side), window);
                    if f.kind == RoofFaceKind::Top {
                        s.faces[first..].iter_mut().for_each(|face| face.tint = tint);
                    }
                }
                // The PV arrays on it, solid, with their cabling.
                self.pv_arrays_3d(s, prj, &plant, solar::Support::Roof(b, r), r.solar.iter(), &to_view, &turn, lit);
            }
        }
        // The freestanding PV arrays on the plot.
        if self.whole_site() && self.level_3d().is_none() {
            self.pv_arrays_3d(s, prj, &plant, solar::Support::Ground, layout.plot.solar.iter(), &to_view, &turn, lit);
        }
        // All of the plant: the plot boundary on the ground and the reference point as a
        // post with a cross at its foot.
        if self.whole_site() && self.level_3d().is_none() {
            let plot = &layout.plot;
            let n = plot.outline.len();
            s.plot_lines.extend((0..n).map(|i| {
                let (a, b) = (plot.outline[i], plot.outline[(i + 1) % n]);
                ([a[0], 0.0, a[1]], [b[0], 0.0, b[1]])
            }));
            if let Some(r) = &plot.reference {
                let c = 500.0;
                s.plot_lines.extend([([r.x - c, r.y, r.z], [r.x + c, r.y, r.z]), ([r.x, r.y, r.z - c], [r.x, r.y, r.z + c]), ([r.x, r.y, r.z], [r.x, r.y + 2000.0, r.z])]);
            }
        }
    }
}

/// The parts of convex polygon `p` outside the rectangle `hole` (convex pieces).
fn outside_of(p: &[[f32; 2]], hole: &[[f32; 2]]) -> Vec<Vec<[f32; 2]>> {
    let (lo, hi) = panel::bounds(hole);
    let lins = [Lin { a: 1.0, b: 0.0, c: -lo[0] }, Lin { a: -1.0, b: 0.0, c: hi[0] }, Lin { a: 0.0, b: 1.0, c: -lo[1] }, Lin { a: 0.0, b: -1.0, c: hi[1] }];
    // Outside: left of lo x, right of hi x, then above and below between them.
    let mut rest = p.to_vec();
    let mut out = Vec::new();
    for l in lins {
        let piece = roofs::clip(&rest, l);
        if piece.len() >= 3 && roofs::area(&piece).abs() > 1.0 {
            out.push(piece);
        }
        rest = roofs::clip(&rest, Lin { a: -l.a, b: -l.b, c: -l.c });
        if rest.len() < 3 {
            break;
        }
    }
    out
}

/// Whether the point `q` lies in the polygon `poly` of the floor plan.
fn inside_plan(poly: &[[f32; 2]], q: [f32; 2]) -> bool {
    let mut odd = false;
    for k in 0..poly.len() {
        let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
        if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < a[0] + (q[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            odd = !odd;
        }
    }
    odd
}

/// Colour, stripe and least width (pixels) of a line of the earth electrodes and the
/// lightning protection.
fn earthing_look(what: lightning::Line) -> (Color32, Option<Color32>, f32) {
    use lightning::Line;
    use openecraft_core::panel::ElectrodeKind;
    match what {
        Line::Electrode(ElectrodeKind::Foundation) => (Color32::from_rgb(96, 100, 106), None, 2.0),
        Line::Electrode(_) => (Color32::from_rgb(60, 140, 80), None, 2.0),
        Line::Busbar => (Color32::from_rgb(40, 160, 70), Some(Color32::from_rgb(235, 205, 40)), 1.5),
        Line::Lps(LpsKind::Rod) => (Color32::from_rgb(225, 228, 232), None, 2.5),
        Line::Lps(LpsKind::Entry) => (Color32::from_rgb(150, 154, 160), None, 2.0),
        Line::Lps(_) => (Color32::from_rgb(205, 210, 216), None, 2.0),
        Line::Joint => (Color32::from_rgb(50, 50, 56), None, 5.0),
    }
}

/// Colour and stripe of a line of the cabling of a PV array.
fn lead_look(lead: Lead) -> (Color32, Option<Color32>) {
    match lead {
        Lead::Plus | Lead::MainPlus => (Color32::from_rgb(205, 40, 36), None),
        Lead::Minus | Lead::MainMinus => (Color32::from_rgb(28, 28, 32), None),
        Lead::Connector => (Color32::from_rgb(90, 94, 102), None),
        Lead::Earth => (Color32::from_rgb(40, 160, 70), Some(Color32::from_rgb(235, 205, 40))),
    }
}

impl PanelUi {
    /// The PV arrays `arrays` standing on `on` (a roof or the plot): modules (left out
    /// while they are hidden, seen through while they are see-through; the selected
    /// array's in the colour of the selection), mounting with its earthing clamps, picked
    /// as their array, and their cabling; `to_view` and `turn` take points and directions
    /// of the plant into the view.
    #[allow(clippy::too_many_arguments)]
    fn pv_arrays_3d<'a>(&self, s: &mut Scene3d, prj: &Project, plant: &[SitePose], on: solar::Support, arrays: impl Iterator<Item = &'a panel::PvArray>, to_view: &dyn Fn(V3) -> V3, turn: &dyn Fn(V3) -> V3, lit: &dyn Fn(Color32, V3) -> Color32) {
        for a in arrays {
            // Selected, its modules and its mounting take colours of their own
            // ([`PanelUi::tints_3d`]).
            let (first, tint) = (s.faces.len(), s.tints.len() as u32);
            s.tints.extend([Tint::Array(a.id, true), Tint::Array(a.id, false)]);
            // Seen through: the modules of the array as glass, the wiring under them seen.
            let glass = self.see_through_pv.then(|| {
                let c = on.geometry(a).map_or([0.0; 3], |g| {
                    let n = g.modules.len().max(1) as f32;
                    [0, 1, 2].map(|i| g.modules.iter().flatten().map(|q| q[i]).sum::<f32>() / (4.0 * n))
                });
                s.sides.push(SceneSide { normal: [0.0, 1.0, 0.0], at: to_view(on.pose().apply(c)), inside: 0, hideable: false, decal: false, glass: true });
                s.sides.len() - 1
            });
            for f in solar::faces_on(on, std::slice::from_ref(a)) {
                let (base, own) = match f.kind {
                    RoofFaceKind::Module | RoofFaceKind::ModuleFrame if self.hide_pv_modules => continue,
                    RoofFaceKind::Module => (PV_CELLS, tint),
                    RoofFaceKind::ModuleFrame => (PV_FRAME, NO_TINT),
                    RoofFaceKind::Earthing => (PV_EARTH, NO_TINT),
                    _ => (PV_MOUNTING, tint + 1),
                };
                let pts: Vec<V3> = f.pts.iter().map(|&q| to_view(q)).collect();
                let n = turn(f.normal);
                let side = glass.filter(|_| matches!(f.kind, RoofFaceKind::Module | RoofFaceKind::ModuleFrame));
                let at = s.faces.len();
                add_poly(s, &pts, n, lit(base, n), 0, side, false);
                s.faces[at..].iter_mut().for_each(|face| face.tint = own);
            }
            for face in &mut s.faces[first..] {
                *face = face.with_pv(a.id);
            }
            for line in solar::cabling::cabling(prj, plant, on, a) {
                let (color, stripe) = lead_look(line.lead);
                let diameter = match line.lead {
                    Lead::Earth => 8.0,
                    Lead::MainPlus | Lead::MainMinus => 10.0,
                    Lead::Connector => 16.0,
                    _ => 6.0,
                };
                let pts: Vec<V3> = line.points.iter().map(|&q| to_view(q)).collect();
                for w in pts.windows(2) {
                    s.wires.push(SceneWire { line: SceneLine { a: w[0], b: w[1], color, stripe, least: 1.5, diameter, ..Default::default() }, inside: None });
                }
            }
        }
    }

    /// A room under a roof shown alone: the roof windows over it seen from outside on its
    /// ceiling, and the PV arrays over it with their cabling.
    fn roof_over_room(&self, s: &mut Scene3d, prj: &Project, ei: usize, lit: &dyn Fn(Color32, V3) -> Color32) {
        let layout = &prj.layout;
        let Some(bi) = bld::building_of(layout, ei) else { return };
        let plant = panel::site_poses(prj);
        let Some(frame) = self.view_frame(prj, ei) else { return };
        let to_view = |q: V3| frame.local(q);
        let turn = |n: V3| frame.unturn(n);
        let b = &layout.buildings[bi];
        let bp = bld::building_pose(b);
        // The room's floor plan in the building's.
        let e = &layout.enclosures[ei];
        let room: Vec<[f32; 2]> = panel::outline(e)
            .into_iter()
            .map(|[x, z]| {
                let v = bp.local(plant[ei].apply([x, 0.0, z]));
                [v[0], v[2]]
            })
            .collect();
        for r in &b.roofs {
            let over: Vec<&panel::PvArray> = r.solar.iter().filter(|a| inside_plan(&room, [a.x, a.z])).collect();
            self.pv_arrays_3d(s, prj, &plant, solar::Support::Roof(b, r), over.into_iter(), &to_view, &turn, lit);
        }
    }
}

fn bounds(pts: &[V3]) -> (V3, V3) {
    let lo = [0, 1, 2].map(|k| pts.iter().map(|q| q[k]).fold(f32::INFINITY, f32::min));
    let hi = [0, 1, 2].map(|k| pts.iter().map(|q| q[k]).fold(f32::NEG_INFINITY, f32::max));
    (lo, hi)
}

impl PanelUi {
    /// The scene of the 3D view of enclosure `ei` showing `shown`: the one built before
    /// while nothing it shows changed and it does not wait for a layout that is done
    /// (always a new one during a gesture, whose layout checks are made live). Its wires,
    /// cables and tubes are laid out on another thread (not during a gesture; the wires
    /// to the doors with the doors open, so that the layout stays while they turn);
    /// `ctx` repaints when that is done.
    pub(super) fn scene_3d(&mut self, ctx: &egui::Context, prj: &Project, an: &Analysis, ei: usize, shown: &[(usize, SitePose)]) -> Arc<Scene3d> {
        self.layouts.collect();
        let state = self.scene_state(prj, an, ei, shown);
        let current = |s: &&Arc<Scene3d>| s.waiting.is_none_or(|k| !self.layouts.outdated(k));
        if let Some(s) = self.scene.as_ref().filter(|s| !self.layout_changing() && s.analysis == an.id && s.state == state && s.layout == prj.layout).filter(current) {
            return s.clone();
        }
        let settled = !self.layout_changing();
        // The old scene goes first: a large layout does not hold two of them.
        self.scene = None;
        let mut layouts = std::mem::take(&mut self.layouts);
        let s = Arc::new(self.build_scene(prj, an, ei, shown, state, &mut |input| layouts.get(ctx, input, settled)));
        self.layouts = layouts;
        self.scene = Some(s.clone());
        s
    }

    /// What the 3D view of `shown` highlights without a new scene: the wire selected (where
    /// it is in an enclosure shown) and its ends, the cable or tube and the earthing line
    /// selected.
    pub(super) fn highlight_3d(&self, an: &Analysis, shown: &[(usize, SitePose)]) -> Highlight {
        let wire = self.wire_index(an).filter(|&i| shown.iter().any(|(k, _)| an.wiring[i].in_enclosure(*k)));
        let ends = wire.map(|i| an.wiring[i].items);
        Highlight { wire, ends, route: self.selected_route.clone(), earthing: self.selected_earthing, also: self.other_followers(an), rest: self.rest_3d(ends) }
    }

    /// What the view of an assistant shows besides the items selected and those at the `ends`
    /// of the wire selected; everything is solid outside of the assistants and while nothing
    /// is the current one.
    fn rest_3d(&self, ends: Option<(u64, u64)>) -> Rest {
        let kept: BTreeSet<u64> = self.selection.iter().copied().chain(ends.into_iter().flat_map(|(a, b)| [a, b])).collect();
        if !self.look_only || self.others == Others::Solid || kept.is_empty() {
            return Rest::default();
        }
        Rest { others: self.others, kept }
    }

    /// The wire selected in `shown` when it is drawn only while it is selected: a link of
    /// one device, a core of a routed cable, or any while the wires are hidden (and it is
    /// not mounted). The scene of it is a new one.
    fn wire_drawn_selected(&self, prj: &Project, an: &Analysis, shown: &[(usize, SitePose)]) -> Option<usize> {
        let wi = self.highlight_3d(an, shown).wire?;
        let w = &an.wiring[wi];
        let shown = self.show_wires || self.done_wires.contains(&w.key());
        let in_cable = !w.cable.is_empty() && an.routing.item(&w.cable).is_some_and(|c| c.routed());
        let drawn = match openecraft_core::routing3d::wire_in_3d(&prj.layout, w) {
            true => shown,
            false => shown && !w.links_one_device() && !in_cable,
        };
        (!drawn).then_some(wi)
    }

    /// The cable or tube selected while the wires, cables and tubes are hidden: drawn only
    /// while it is selected.
    fn route_drawn_selected(&self) -> Option<&str> {
        self.selected_route.as_deref().filter(|_| !self.show_wires)
    }

    /// The colours the tints of `scene` take now (`None`: their faces keep their own): the
    /// selection in the enclosure `ei`, then what is linked to it and the ends of the wire
    /// selected (not the drives), the PV array and the roof selected, and the wires, cables
    /// and tubes as `h` highlights them.
    pub(super) fn tints_3d(&self, scene: &Scene3d, ei: usize, h: &Highlight) -> Vec<Option<Color32>> {
        if self.selection.is_empty() && self.linked.is_empty() && self.selected_array.is_none() && self.selected_roof.is_none() && h.wire.is_none() && h.route.is_none() {
            return Vec::new();
        }
        let selected = crate::env::selection(Color32::from_rgb(255, 150, 40));
        let linked = wire_highlight();
        let at_end = |id: u64| h.ends.is_some_and(|(a, b)| a == id || b == id);
        scene
            .tints
            .iter()
            .map(|t| match *t {
                Tint::Item((k, id)) | Tint::Drive((k, id)) if k == ei && self.selection.contains(&id) => Some(selected),
                Tint::Item((_, id)) if self.linked.contains(&id) || at_end(id) => Some(linked),
                Tint::Array(id, modules) if self.selected_array == Some(id) => Some(if modules { selected } else { SELECTED_MOUNTING }),
                Tint::Roof(b, r) if self.selected_roof.is_some_and(|t| t.building == b && t.roof == r) => Some(SELECTED_ROOF),
                Tint::Way(w, piece) => {
                    let way = &scene.ways[w as usize];
                    match (h.state(&way.of), piece) {
                        (State::Plain, _) | (State::Selected, Piece::End(_)) => None,
                        (State::Selected, _) => Some(Highlight::color(&way.of)),
                        (State::Dimmed, Piece::Color) => Some(way.looks.dimmed.0),
                        (State::Dimmed, Piece::Stripe) => way.looks.dimmed.1,
                        (State::Dimmed, Piece::End(c)) => Some(dimmed_end(c)),
                    }
                }
                _ => None,
            })
            .collect()
    }

    /// Hash of the state of the view the scene depends on.
    fn scene_state(&self, prj: &Project, an: &Analysis, ei: usize, shown: &[(usize, SitePose)]) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        // The enclosure shown matters only when not all of them are: with all, it is the one
        // the selection is highlighted in ([`PanelUi::tints_3d`]).
        if !self.whole_site() {
            ei.hash(&mut h);
        }
        for (k, pose) in shown {
            k.hash(&mut h);
            pose.at.map(f32::to_bits).hash(&mut h);
            pose.angle.to_bits().hash(&mut h);
        }
        // The selection, what is linked to it and the wire, cable, tube or earthing line
        // selected are not part of the scene (`tints_3d`, [`Highlight`]), but a wire, cable
        // or tube drawn only while it is selected.
        (self.wire_drawn_selected(prj, an, shown), self.route_drawn_selected()).hash(&mut h);
        (self.show_wires, self.show_network, self.hide_ceiling, self.open_ducts, self.door_angle.to_bits(), self.frame_angle.to_bits()).hash(&mut h);
        (self.whole_site(), self.level_3d(), self.show_building, self.show_zones, self.open_walls).hash(&mut h);
        // The PV array and the roof selected only colour their tints too.
        (self.hide_pv_modules, self.see_through_pv, self.selected_object).hash(&mut h);
        self.section.map(|s| (s.axis.index(), s.at.to_bits(), s.flip)).hash(&mut h);
        unordered(self.done_items.iter()).hash(&mut h);
        unordered(self.done_wires.iter()).hash(&mut h);
        h.finish()
    }

    #[allow(clippy::too_many_lines)]
    /// `lay_out`: the wires, cables and tubes laid out, or the key of the layout the scene
    /// waits for.
    fn build_scene(&self, prj: &Project, an: &Analysis, ei: usize, shown: &[(usize, SitePose)], state: u64, lay_out: &mut dyn FnMut(LayoutInput) -> Result<Arc<Vec<Vec<V3>>>, u64>) -> Scene3d {
        let mut s = Scene3d { id: NEXT_SCENE.fetch_add(1, Ordering::Relaxed), analysis: an.id, layout: prj.layout.clone(), state, ..Default::default() };
        let pos = panel::positions(&prj.layout);
        // The wires to the doors are laid out with the doors open (the layout stays while
        // they turn); the parts on a door turn with it from there.
        let delta = self.door_angle - DOOR_OPEN_ANGLE;
        // The fingers of the cable ducts (the duct, their faces, their box) and the
        // wires, cables and tubes drawn as tubes (their way and radius): fingers a tube
        // passes through are left out.
        let mut fingers: Vec<(usize, std::ops::Range<usize>, (V3, V3))> = Vec::new();
        let mut tube_ways: Vec<(Vec<V3>, f32)> = Vec::new();
        // The wires, cables and tubes drawn as tubes, laid side by side once all are known:
        // in the ducts of the cabinets (never over their covers), elsewhere inside their
        // walls.
        let mut pending: Vec<TubeWay> = Vec::new();
        // The pieces of the wires drawn as tubes in each enclosure (wire, stretch), joined
        // through the cable passages once all are known.
        let mut wire_pieces: Vec<(usize, usize, TubeWay)> = Vec::new();
        let mut channels: Vec<Channel> = Vec::new();
        let mut insides: Vec<(V3, V3)> = Vec::new();
        let mut lids: Vec<(V3, V3)> = Vec::new();
        // The solid parts of the cable ducts (base and closed rims): the wires are laid
        // out clear of them.
        let mut duct_parts: Vec<(V3, V3)> = Vec::new();
        // What stands on the mounting plates, down to the plates (no way runs behind it).
        let mut on_plates: Vec<(V3, V3)> = Vec::new();
        // Wire segments among the equipment, cut at the boxes once all of them are known.
        let mut equipment_wires: Vec<SceneLine> = Vec::new();
        // Whether a box is the object's own (not enlarged by a turn of the door or the
        // enclosure).
        let mut exact: Vec<bool> = Vec::new();
        // The wire selected where it is drawn only while it is selected; the others are
        // highlighted without a new scene ([`Highlight`]).
        let selected_wire = self.wire_drawn_selected(prj, an, shown);
        // Wires through one cable passage pass it side by side, each on a place of its
        // own in a square round the middle of the passage.
        let mut through_passages: std::collections::HashMap<[i32; 3], Vec<usize>> = std::collections::HashMap::new();
        for (wi, w) in an.wiring.iter().enumerate() {
            for (_, _, entry, exit) in w.stretch_passages() {
                for q in [entry, exit].into_iter().flatten() {
                    let list = through_passages.entry(q.map(|v| v.round() as i32)).or_default();
                    if !list.contains(&wi) {
                        list.push(wi);
                    }
                }
            }
        }
        let slot = |q: V3, wi: usize| -> V3 {
            let Some(list) = through_passages.get(&q.map(|v| v.round() as i32)) else { return [0.0; 3] };
            let Some(k) = list.iter().position(|&w| w == wi) else { return [0.0; 3] };
            let gap = list.iter().map(|&w| openecraft_core::harness::outer_diameter(&an.wiring[w].cross_section)).fold(0.0, f32::max) + 2.0;
            let cols = (list.len() as f32).sqrt().ceil() as usize;
            let rows = list.len().div_ceil(cols);
            [0.0, ((k % cols) as f32 - (cols - 1) as f32 / 2.0) * gap, ((k / cols) as f32 - (rows - 1) as f32 / 2.0) * gap]
        };
        let plant = panel::site_poses(prj);
        let mut instancer = super::instancing::Instancer::default();
        for &(k, pose) in shown {
            let e = &prj.layout.enclosures[k];
            // A room under a roof that slopes its ceiling: its walls and ceiling cut.
            let ceiling = if e.is_room() { roofs::ceiling_with(prj, &plant, k) } else { None };
            // Each leaf of the door turns about its hinge edge: the left front edge of the
            // leaf, or its right one (mirrored). What is on the door goes with the leaf
            // under its middle.
            let leaves = panel::doors::leaves(e);
            let leaf_at = |x: f32| panel::doors::leaf_index(e, x);
            // The swing frames of a cabinet turn like leaves about their own hinge edges,
            // with what is mounted on them: a frame is counted after the leaves.
            let frames: Vec<(u64, super::FrameHinge)> = e.planes.iter().filter(|pl| pl.kind == panel::PlaneKind::SwingFrame).map(|pl| (pl.id, super::frame_hinge(e, pl))).collect();
            let frame_of = |face: Face| match face {
                Face::Plane(id, _) => frames.iter().position(|f| f.0 == id).map(|i| leaves.len() + i),
                _ => None,
            };
            // The hinge line of a frame in the view (y up): x and z as in the enclosure.
            let swing_dir = |li: usize, v: V3| match li.checked_sub(leaves.len()) {
                Some(f) => super::frame_swing_dir(frames[f].1, self.frame_angle, v),
                None => door_swing_dir(&leaves[li], self.door_angle, v),
            };
            let swing = |li: usize, q: V3| match li.checked_sub(leaves.len()) {
                Some(f) => super::frame_swing(frames[f].1, self.frame_angle, q),
                None => door_swing(e, &leaves[li], self.door_angle, q),
            };
            // The wires on the door, laid out with it open: the hinges of the leaves in the
            // view.
            let open = |li: usize, q: V3| door_swing(e, &leaves[li], DOOR_OPEN_ANGLE, q);
            let hinge = |li: usize| {
                let right = leaves[li].hinge == panel::DoorHinge::Right;
                (pose.apply([leaves[li].hinge_x(), 0.0, e.depth]), pose.turn([0.0, if right { 1.0 } else { -1.0 }, 0.0]))
            };
            let problems = panel::problems_of(&self.findings(prj, an, k));
            #[allow(clippy::too_many_arguments)]
            let add_box = |s: &mut Scene3d, layer: u8, side: Option<usize>, obj: Option<usize>, min: V3, max: V3, base: Color32, item: Option<u64>, door: Option<usize>, decal: bool| {
                let c = |x: usize, y: usize, z: usize| [if x == 0 { min[0] } else { max[0] }, if y == 0 { min[1] } else { max[1] }, if z == 0 { min[2] } else { max[2] }];
                let faces: [([usize; 4], V3); 6] = [
                    ([0b000, 0b010, 0b011, 0b001], [-1.0, 0.0, 0.0]),
                    ([0b100, 0b101, 0b111, 0b110], [1.0, 0.0, 0.0]),
                    ([0b000, 0b001, 0b101, 0b100], [0.0, -1.0, 0.0]),
                    ([0b010, 0b110, 0b111, 0b011], [0.0, 1.0, 0.0]),
                    ([0b000, 0b100, 0b110, 0b010], [0.0, 0.0, -1.0]),
                    ([0b001, 0b011, 0b111, 0b101], [0.0, 0.0, 1.0]),
                ];
                for (corners, n) in faces {
                    let mut pts = corners.map(|b| c(b >> 2 & 1, b >> 1 & 1, b & 1));
                    let n = if let Some(li) = door {
                        pts = pts.map(|q| swing(li, q));
                        swing_dir(li, n)
                    } else {
                        n
                    };
                    let normal = pose.turn(n);
                    s.faces.push(SceneFace { outline: true, decal, ..SceneFace::new(pts.map(|q| pose.apply(q)), 4, normal, lit(base, normal), layer).with_side(side).with_obj(obj).with_item(item.map(|id| (k, id))) });
                }
            };
            // The enclosure's components: walls, side panels, frame, plinth, mounting
            // plate, door leaf.
            let (w, h, dpt) = (e.width, e.height, e.depth);
            let t = e.wall();
            // Enclosure coordinates (y down) to the 3D view (y up).
            let up = |q: V3| [q[0], h - q[1], q[2]];
            let up_box = |(a, b): (V3, V3)| (up([a[0], b[1], a[2]]), up([b[0], a[1], b[2]]));
            // A wall seen from the outside covers the equipment (drawn last, translucent);
            // seen from the inside it is behind everything.
            let wall_side = |s: &mut Scene3d, face: Face, b: (V3, V3), hideable: bool, decal: bool| {
                let n = panel::outward(e, face);
                let c = [0, 1, 2].map(|k| if n[k] > 0.0 { b.1[k] } else if n[k] < 0.0 { b.0[k] } else { (b.0[k] + b.1[k]) / 2.0 });
                // A room's wall opened to show the lines in it: seen through.
                let glass = self.open_walls && e.is_room() && hideable;
                s.sides.push(SceneSide { normal: pose.turn([n[0], -n[1], n[2]]), at: pose.apply(up(c)), inside: 0, hideable, decal, glass });
                Some(s.sides.len() - 1)
            };
            // Door leaf on its hinge: seen from the outside it covers the equipment
            // (translucent), seen from the inside it is behind the door devices.
            // A side of each leaf of the door.
            let mut door_sides: Vec<Option<usize>> = vec![None; leaves.len()];
            let mut door_side = |s: &mut Scene3d, li: usize| {
                *door_sides[li].get_or_insert_with(|| {
                    let l = leaves[li];
                    s.sides.push(SceneSide { normal: pose.turn(swing_dir(li, [0.0, 0.0, 1.0])), at: pose.apply(swing(li, [l.x + l.w / 2.0, h / 2.0, dpt + t])), inside: 3, hideable: false, decal: false, glass: false });
                    s.sides.len() - 1
                })
            };
            let mut ceiling_side = None;
            // The maker's model of the enclosure takes the place of the generic body,
            // walls, door and plates: its triangles go with the wall, door or inside
            // they belong to.
            let maker = panel::maker_model(prj, e);
            if let Some(model) = &maker {
                let [r, g, b] = openecraft_core::export3d::component_color(Role::Body);
                let body = Color32::from_rgb(r, g, b);
                let mut walls: Vec<(Face, Option<usize>)> = Vec::new();
                // A door in one piece cut at the joints of the leaves: each piece opens
                // with its own leaf.
                let pieces = model.iter().flat_map(|(face, tri)| match face {
                    Some(Face::Door) => panel::doors::split_triangle(e, tri).into_iter().map(|(li, t)| (face, Some(li), t)).collect::<Vec<_>>(),
                    _ => vec![(face, None, *tri)],
                });
                for (face, leaf, tri) in pieces {
                    let q = match leaf {
                        Some(li) => tri.map(|v| swing(li, v)),
                        None => tri,
                    };
                    let n = norm(cross(sub(q[1], q[0]), sub(q[2], q[0])));
                    if n == [0.0; 3] {
                        continue; // no area
                    }
                    let (layer, side, color) = match *face {
                        Some(Face::Door) => (3, Some(door_side(&mut s, leaf.unwrap_or(0))), Color32::from_rgb(190, 194, 200)),
                        Some(f) => {
                            let side = match walls.iter().find(|(g, _)| *g == f) {
                                Some((_, side)) => *side,
                                None => {
                                    let side = wall_side(&mut s, f, panel::wall_box(e, f), true, false);
                                    walls.push((f, side));
                                    side
                                }
                            };
                            (0, side, body)
                        }
                        None => (1, None, body),
                    };
                    let normal = pose.turn(n);
                    let p = q.map(|v| pose.apply(v));
                    s.faces.push(SceneFace::new([p[0], p[1], p[2], p[2]], 3, normal, lit(color, normal), layer).with_side(side));
                }
            }
            for c in panel::components(e) {
                if maker.is_some() && matches!(c.role, Role::Body | Role::Door | Role::Wall(_) | Role::GlandPlate | Role::MountingPlate) {
                    continue;
                }
                let [r, g, b] = openecraft_core::export3d::component_color(c.role);
                let color = Color32::from_rgb(r, g, b);
                for bx in c.boxes {
                    let (min, max) = up_box(bx);
                    match c.role {
                        Role::Door => {
                            let li = leaf_at((min[0] + max[0]) / 2.0);
                            let side = door_side(&mut s, li);
                            add_box(&mut s, 3, Some(side), None, min, max, Color32::from_rgb(190, 194, 200), None, Some(li), false);
                        }
                        // Left out on request: the ceiling (the walls in front go per frame).
                        Role::RoomWall(Face::Roof) if self.hide_ceiling => {}
                        Role::RoomWall(face) if ceiling.is_some() => {
                            let side = wall_side(&mut s, face, bx, true, false);
                            if face == Face::Roof {
                                ceiling_side = side;
                            }
                            let c = ceiling.as_ref().unwrap_or_else(|| unreachable!());
                            for (pts, n) in cut_room_box(c, (min, max), face == Face::Roof, t) {
                                add_poly(&mut s, &pts.iter().map(|&q| pose.apply(q)).collect::<Vec<V3>>(), pose.turn(n), lit(color, pose.turn(n)), 0, side, false);
                            }
                        }
                        Role::Wall(face) | Role::RoomWall(face) => {
                            let side = wall_side(&mut s, face, bx, true, false);
                            add_box(&mut s, 0, side, None, min, max, color, None, None, false);
                        }
                        Role::GlandPlate => {
                            let side = wall_side(&mut s, Face::Bottom, bx, false, false);
                            add_box(&mut s, 0, side, None, min, max, color, None, None, false);
                        }
                        // The sheet of a swing frame turns with it.
                        Role::Plane(id) => {
                            // A barrier in the colour of insulating material.
                            let barrier = panel::plane(e, id).is_some_and(|pl| pl.kind == panel::PlaneKind::Barrier);
                            let color = if barrier { Color32::from_rgb(214, 170, 74) } else { color };
                            add_box(&mut s, 1, None, None, min, max, color, None, frame_of(Face::Plane(id, 0)), false)
                        }
                        Role::MountingPlate | Role::Body | Role::RackRails | Role::Standoffs(_) => add_box(&mut s, 1, None, None, min, max, color, None, None, false),
                        Role::Plinth | Role::BayingKit => add_box(&mut s, 0, None, None, min, max, color, None, None, false),
                    }
                }
            }
            // The crossings at the hinges of the door, on the inside of their leaves.
            for (c, bx) in e.door_crossings.iter().filter_map(|c| Some((c, panel::crossings::place(e, c)?))) {
                let ((min, max), [r, g, b]) = (up_box(bx), openecraft_core::export3d::CROSSING);
                add_box(&mut s, EQUIPMENT, None, None, min, max, Color32::from_rgb(r, g, b), None, Some(c.leaf), false);
            }
            // The restricted areas of the enclosure (its maker's data), seen through: on
            // the walls they go with the wall, on the door with the door.
            for (kind, face, corners) in panel::restricted_quads(prj, e) {
                let [_, _, _, inward] = panel::face_frame(e, face);
                let pts: Vec<V3> = corners
                    .iter()
                    .map(|q| up([q[0] + 0.6 * inward[0], q[1] + 0.6 * inward[1], q[2] + 0.6 * inward[2]]))
                    .collect::<Vec<V3>>();
                let leaf = leaf_at(pts.iter().map(|q| q[0]).sum::<f32>() / pts.len().max(1) as f32);
                let pts: Vec<V3> = pts
                    .into_iter()
                    .map(|q| if face == Face::Door { swing(leaf, q) } else { q })
                    .map(|q| pose.apply(q))
                    .collect();
                let base = if kind == openecraft_core::parts::Restriction::Placing { Color32::from_rgb(90, 140, 220) } else { Color32::from_rgb(230, 140, 40) };
                let out = panel::outward(e, face);
                let centre = [0, 1, 2].map(|i| pts.iter().map(|q| q[i]).sum::<f32>() / 4.0);
                s.sides.push(SceneSide { normal: pose.turn([out[0], -out[1], out[2]]), at: centre, inside: 0, hideable: face != Face::Plate, decal: true, glass: true });
                let side = Some(s.sides.len() - 1);
                let n = face_normal(&pts);
                add_poly(&mut s, &pts, n, base, 0, side, true);
                let back: Vec<V3> = pts.iter().rev().copied().collect();
                add_poly(&mut s, &back, [-n[0], -n[1], -n[2]], base, 0, side, true);
            }
            // The installation zones of a room, seen through.
            if self.show_zones && e.is_room() {
                for band in openecraft_core::routing3d::flush::bands(prj, k, &prj.layout.routing) {
                    let base = zone_color(prj.layout.routing.zones[band.zone].kind);
                    let pts: Vec<V3> = band.corners.iter().map(|&q| pose.apply(up(q))).collect();
                    let centre = [0, 1, 2].map(|i| pts.iter().map(|q| q[i]).sum::<f32>() / 4.0);
                    s.sides.push(SceneSide { normal: face_normal(&pts), at: centre, inside: 0, hideable: false, decal: true, glass: true });
                    let side = Some(s.sides.len() - 1);
                    // Both ways: seen from either side.
                    let n = face_normal(&pts);
                    add_poly(&mut s, &pts, n, base, 0, side, true);
                    let back: Vec<V3> = pts.iter().rev().copied().collect();
                    add_poly(&mut s, &back, [-n[0], -n[1], -n[2]], base, 0, side, true);
                }
            }
            // The roof windows over a sloped ceiling, seen from inside; a room shown without
            // its building's roof shows them on its ceiling from outside too, with their
            // frames (drawn with the ceiling, after it).
            if ceiling.is_some() && !self.hide_ceiling {
                let outside = !self.whole_site() && !self.show_building;
                for quad in roofs::windows_in_room(prj, &plant, k) {
                    let pts: Vec<V3> = quad.iter().map(|&q| pose.apply(q)).collect();
                    let n = face_normal(&pts);
                    let pts: Vec<V3> = if n[1] > 0.0 { pts.into_iter().rev().collect() } else { pts };
                    let n = face_normal(&pts);
                    add_poly(&mut s, &pts, n, lit(GLASS, n), 1, None, true);
                    if outside {
                        let up: Vec<V3> = quad.iter().rev().map(|&q| pose.apply([q[0], q[1] + t + 10.0, q[2]])).collect();
                        let up: Vec<V3> = if face_normal(&up)[1] < 0.0 { up.into_iter().rev().collect() } else { up };
                        let n = face_normal(&up);
                        let m = [0, 1, 2].map(|i| up.iter().map(|q| q[i]).sum::<f32>() / 4.0);
                        let glass: Vec<V3> = up.iter().map(|q| [0, 1, 2].map(|i| m[i] + (q[i] - m[i]) * 0.85 + n[i] * 5.0)).collect();
                        add_poly(&mut s, &up, n, lit(WINDOW_FRAME, n), 0, ceiling_side, true);
                        add_poly(&mut s, &glass, n, lit(GLASS, n), 0, ceiling_side, true);
                    }
                }
            }
            // Plate coordinates (y down, height above the plate) in the 3D view (y up).
            let plate_z = e.mounting_z();
            let to3 = |x: f32, y: f32, z: f32| up(e.plate_point(openecraft_core::geom::p(x, y), z));
            // A box (up coordinates) as seen in the view.
            let seen = |(lo, hi): (V3, V3)| bounds(&(0..8).map(|c| pose.apply([[lo[0], hi[0]][c & 1], [lo[1], hi[1]][c >> 1 & 1], [lo[2], hi[2]][c >> 2]])).collect::<Vec<V3>>());
            if !e.is_room() {
                // The inside of the cabinet: within its walls, roof and bottom.
                insides.push(seen(up_box(([t, t, PLATE_Z], [w - t, h - t, dpt - t]))));
            } else {
                // The inside of the room: its floor plan up to its ceiling.
                let (lo, hi) = panel::bounds(&panel::outline(e));
                insides.push(seen(up_box(([lo[0] + t, t, lo[1] + t], [hi[0] - t, h - t, hi[1] - t]))));
            }
            // (not the 19-inch parts of a rack: the cables run behind their panels).
            for it in e.items.iter().filter(|i| i.face == Face::Plate && matches!(i.kind, ItemKind::Device | ItemKind::Busbar | ItemKind::Accessory | ItemKind::Rail) && !panel::rack::is_rack_part(i)) {
                let (lo, hi) = panel::item_box(e, it);
                on_plates.push(seen(up_box(([lo[0], lo[1], lo[2].min(plate_z)], hi))));
            }
            for it in &e.items {
                // With a problem or mounted: the whole item in that colour, its model's own
                // colours otherwise. Selected, of the function selected or at an end of the wire
                // selected, its faces take that colour over them ([`PanelUi::tints_3d`]).
                let (first, tint) = (s.faces.len(), s.tints.len() as u32);
                s.tints.push(Tint::Item((k, it.id)));
                let tinted = |s: &mut Scene3d| s.faces[first..].iter_mut().for_each(|f| f.tint = tint);
                let highlight = if problems.contains(&it.id) {
                    Some(Color32::from_rgb(230, 70, 70))
                } else if self.done_items.contains(&it.id) {
                    Some(Color32::from_rgb(110, 185, 125))
                } else {
                    None
                };
                let base = match highlight {
                    Some(c) => c,
                    None => match it.kind {
                        ItemKind::Rail => Color32::from_rgb(205, 208, 212),
                        ItemKind::Duct => Color32::from_rgb(150, 154, 160),
                        ItemKind::Busbar => Color32::from_rgb(200, 120, 60),
                        ItemKind::Cutout => match it.opening {
                            Opening::Door => Color32::from_rgb(150, 110, 70),
                            Opening::Window => Color32::from_rgb(160, 205, 235),
                            Opening::Cutout | Opening::Penetration | Opening::Entry => Color32::from_rgb(40, 40, 44),
                        },
                        ItemKind::Device => Color32::from_rgb(170, 186, 210),
                        ItemKind::Accessory => Color32::from_rgb(95, 100, 110),
                        ItemKind::MountingPlate => Color32::from_rgb(185,189,195),
                    },
                };
                let on_door = it.face == Face::Door;
                // What it turns with: its leaf of the door, or the swing frame it is on.
                let door_leaf = if on_door { Some(panel::doors::leaf_of(e, it)) } else { frame_of(it.face) };
                let turns = door_leaf.is_some();
                let leaf = door_leaf.unwrap_or(0);
                // A rail, duct or busbar over the joint between two leaves is cut there:
                // each piece opens with its own leaf.
                let cut = on_door && it.kind.is_profile() && panel::doors::crosses_joint(e, it);
                let leaf_of_x = |x: f32| if cut { leaf_at(x) } else { leaf };
                let pieces = |min: V3, max: V3| -> Vec<(V3, V3, Option<usize>)> {
                    if !cut {
                        return vec![(min, max, door_leaf)];
                    }
                    let mut xs = vec![min[0]];
                    xs.extend(panel::doors::joints(e).into_iter().filter(|j| *j > min[0] && *j < max[0]));
                    xs.push(max[0]);
                    xs.windows(2).map(|w| ([w[0], min[1], min[2]], [w[1], max[1], max[2]], Some(leaf_at((w[0] + w[1]) / 2.0)))).collect()
                };
                // On a frame that is swung out: the openings of its connection points are
                // left out (they are drawn where the frame is when it is in).
                let swung = turns && !on_door && self.frame_angle.abs() > 1e-4;
                let (b0, b1) = panel::item_box(e, it);
                let (min, max) = if it.kind == ItemKind::Cutout && it.face == Face::Plate {
                    // Dark patch just in front of the plate.
                    (to3(it.x, it.y + it.h, 0.0), to3(it.x + it.w, it.y, 0.3))
                } else if it.kind == ItemKind::Cutout && it.face.is_wall() {
                    // Through the wall, a little proud of both of its surfaces.
                    let n = panel::outward(e, it.face);
                    let (a, b) = ([0, 1, 2].map(|k| b0[k] - n[k].abs() * 0.5), [0, 1, 2].map(|k| b1[k] + n[k].abs() * 0.5));
                    (up([a[0], b[1], a[2]]), up([b[0], a[1], b[2]]))
                } else {
                    (up([b0[0], b1[1], b0[2]]), up([b1[0], b0[1], b1[2]]))
                };
                let obj = (!matches!(it.kind, ItemKind::Cutout | ItemKind::Rail)).then(|| {
                    let corners: Vec<V3> = (0..8)
                        .map(|c| {
                            let q = [if c & 1 == 0 { min[0] } else { max[0] }, if c & 2 == 0 { min[1] } else { max[1] }, if c & 4 == 0 { min[2] } else { max[2] }];
                            pose.apply(if turns { swing(leaf_of_x(q[0]), q) } else { q })
                        })
                        .collect();
                    s.objects.push(bounds(&corners));
                    s.ducts.push(it.kind == ItemKind::Duct);
                    // A panel of the field grid is hollow (wires run behind its cover), so
                    // is a frame joining two enclosures.
                    let hollow = panel::fit::is_insert(prj, it) || panel::fit::at_opening(prj, e, it);
                    exact.push(!turns && (pose.angle.sin() * pose.angle.cos()).abs() < 1e-4 && !hollow);
                    s.objects.len() - 1
                });
                // Devices with a 3D model in their part are drawn with it instead of a box,
                // rails with their profile (behind the devices on them).
                if let Some(painted) = panel::device_mesh_painted(prj, it) {
                    let layer = if it.kind == ItemKind::Rail { 2 } else { EQUIPMENT };
                    let (tris, colors): (Vec<_>, Vec<_>) = painted.into_iter().unzip();
                    let first = s.faces.len();
                    // The model in view coordinates, for the graphics card to draw it as an
                    // instance of another one's of the same shape (not when cut at a joint).
                    let (mut world, mut own_colors): (Vec<vec3::Tri>, Vec<Option<[u8; 3]>>) = (Vec::new(), Vec::new());
                    let item_base = base;
                    let placed = panel::place_triangles(e, it, tris).into_iter().zip(colors).flat_map(|(tri, own)| {
                        if cut {
                            panel::doors::split_triangle(e, &tri).into_iter().map(|(li, t)| (t, own, li)).collect()
                        } else {
                            vec![(tri, own, leaf)]
                        }
                    });
                    for (tri, own, leaf) in placed {
                        let base = match (highlight, own) {
                            (None, Some([r, g, b])) => Color32::from_rgb(r, g, b),
                            _ => base,
                        };
                        let w = tri.map(up).map(|q| if turns { swing(leaf, q) } else { q });
                        let n = norm(cross(sub(w[1], w[0]), sub(w[2], w[0])));
                        let w = w.map(|q| pose.apply(q));
                        if !cut {
                            world.push(w);
                            own_colors.push(own);
                        }
                        if n == [0.0; 3] {
                            continue; // no area
                        }
                        let normal = pose.turn(n);
                        s.faces.push(SceneFace::new([w[0], w[1], w[2], w[2]], 3, normal, lit(base, normal), layer).with_obj(obj).with_item(Some((k, it.id))));
                    }
                    if !cut && it.kind != ItemKind::Duct {
                        instancer.add(&world, &own_colors, item_base, highlight.is_some(), tint, obj);
                    }
                    // A model beyond the item's box (the frame and cover of a panel in
                    // front of the plate it is): its object is the model's bounds.
                    if let (Some(o), true) = (obj, s.faces.len() > first && panel::fit::is_insert(prj, it)) {
                        let pts: Vec<V3> = s.faces[first..].iter().flat_map(|f| f.pts).collect();
                        s.objects[o] = bounds(&pts);
                    }
                    tinted(&mut s);
                    if !swung {
                        openings(&mut s, prj, e, it, &pose, obj, k, &lit);
                    }
                    continue;
                }
                // Cable ducts of a cabinet: slotted walls and the cover.
                if it.kind == ItemKind::Duct && e.is_room() {
                    // A cable tray: its inside is a channel, open towards the room.
                    let (b0, b1) = panel::item_box(e, it);
                    let (width, _) = panel::duct_inside(it);
                    let side = (it.w.min(it.h) - width) / 2.0;
                    let n = vec3::sub(panel::face_point(e, it.face, [0.0, 0.0, 1.0]), panel::face_point(e, it.face, [0.0; 3]));
                    let up_axis = (0..3).max_by(|&i, &j| n[i].abs().total_cmp(&n[j].abs())).unwrap_or(1);
                    let along = (0..3).filter(|&k| k != up_axis).max_by(|&i, &j| (b1[i] - b0[i]).total_cmp(&(b1[j] - b0[j]))).unwrap_or(0);
                    let across = 3 - up_axis - along;
                    let (mut lo, mut hi) = (b0, b1);
                    (lo[across], hi[across]) = (b0[across] + side, b1[across] - side);
                    if n[up_axis] > 0.0 {
                        lo[up_axis] += side;
                    } else {
                        hi[up_axis] -= side;
                    }
                    channels.push(Channel { inside: seen(up_box((lo, hi))), floor: pose.turn([n[0], -n[1], n[2]]), rim: 0.0, wall: 0.0, from_floor: prj.layout.routing.fill_from_floor });
                }
                if it.kind == ItemKind::Duct && !e.is_room() {
                    if it.face == Face::Plate {
                        // Its inside, between the walls and from the base to the cover.
                        let (b0, b1) = panel::item_box(e, it);
                        let (width, depth) = panel::duct_inside(it);
                        let side = (it.w.min(it.h) - width) / 2.0;
                        let (mut lo, mut hi) = (b0, b1);
                        let across = if it.w >= it.h { 1 } else { 0 };
                        (lo[across], hi[across]) = (b0[across] + side, b1[across] - side);
                        (lo[2], hi[2]) = (b0[2] + side, b0[2] + side + depth);
                        channels.push(Channel { inside: seen(up_box((lo, hi))), floor: pose.turn([0.0, 0.0, 1.0]), rim: panel::duct_walls(it).0 - side, wall: side, from_floor: prj.layout.routing.fill_from_floor });
                        // Its cover and what is above it, down to the top of its walls: a way
                        // into the duct comes in under the cover, through the slots.
                        lids.push(seen(up_box(([b0[0], b0[1], b0[2] + panel::duct_walls(it).1], [b1[0], b1[1], b1[2] + dpt]))));
                        duct_parts.extend(panel::duct_boxes(e, it, false).into_iter().filter(|(_, _, finger)| !finger).map(|(bx, ..)| seen(up_box(bx))));
                    }
                    for (bx, [r, g, b], finger) in panel::duct_boxes(e, it, !self.open_ducts) {
                        let (min, max) = up_box(bx);
                        let first = s.faces.len();
                        for (min, max, door_leaf) in pieces(min, max) {
                            add_box(&mut s, EQUIPMENT, None, obj, min, max, highlight.unwrap_or(Color32::from_rgb(r, g, b)), Some(it.id), door_leaf, false);
                        }
                        if let (true, false, Some(duct)) = (finger, turns, obj) {
                            let corners: Vec<V3> = (0..8).map(|c| pose.apply([[min[0], max[0]][c & 1], [min[1], max[1]][c >> 1 & 1], [min[2], max[2]][c >> 2]])).collect();
                            fingers.push((duct, first..s.faces.len(), bounds(&corners)));
                        }
                    }
                    tinted(&mut s);
                    continue;
                }
                let (layer, side) = match it.kind {
                    ItemKind::Cutout if it.face.is_wall() => (0, wall_side(&mut s, it.face, (b0, b1), false, true)),
                    ItemKind::Cutout => (1, None),
                    ItemKind::Rail => (2, None),
                    ItemKind::MountingPlate => (1,None),
                    ItemKind::Duct | ItemKind::Busbar | ItemKind::Device | ItemKind::Accessory => (EQUIPMENT, None),
                };
                let decal = it.kind == ItemKind::Cutout && !it.face.is_wall();
                for (min, max, door_leaf) in pieces(min, max) {
                    add_box(&mut s, layer, side, obj, min, max, base, Some(it.id), door_leaf, decal);
                }
                tinted(&mut s);
                if !swung {
                    openings(&mut s, prj, e, it, &pose, obj, k, &lit);
                }
            }
            // The drives on the floor: shafts and couplings, pulleys and belts, gear
            // cases; picked as their machine.
            for d in panel::drives(prj, e).into_iter().filter(|d| !d.triangles.is_empty()) {
                let tint = s.tints.len() as u32;
                s.tints.push(Tint::Drive((k, d.machine)));
                let pts: Vec<V3> = d.triangles.iter().flat_map(|(t, _)| t.map(|q| pose.apply(up(q)))).collect();
                s.objects.push(bounds(&pts));
                s.ducts.push(false);
                exact.push(false);
                let obj = Some(s.objects.len() - 1);
                for (tri, [r, g, b]) in d.triangles {
                    let w = tri.map(up);
                    let n = norm(cross(sub(w[1], w[0]), sub(w[2], w[0])));
                    if n == [0.0; 3] {
                        continue;
                    }
                    let normal = pose.turn(n);
                    let w = w.map(|q| pose.apply(q));
                    s.faces.push(SceneFace { tint, ..SceneFace::new([w[0], w[1], w[2], w[2]], 3, normal, lit(Color32::from_rgb(r, g, b), normal), EQUIPMENT).with_obj(obj).with_item(Some((k, d.machine))) });
                }
            }
            // The copper bars placed in the enclosure, bent as they are made.
            let bar_rules = &prj.layout.manufacturing.bar_rules;
            for b in prj.layout.manufacturing.bars.iter().filter(|b| b.enclosure == e.name) {
                let tris = panel::copper::mesh(e, b, bar_rules);
                if tris.is_empty() {
                    continue;
                }
                let pts: Vec<V3> = tris.iter().flat_map(|t| t.map(|q| pose.apply(up(q)))).collect();
                s.objects.push(bounds(&pts));
                s.ducts.push(false);
                exact.push(false);
                let obj = Some(s.objects.len() - 1);
                let [r, g, bl] = panel::busbars::COPPER;
                for tri in tris {
                    let w = tri.map(up);
                    let n = norm(cross(sub(w[1], w[0]), sub(w[2], w[0])));
                    if n == [0.0; 3] {
                        continue;
                    }
                    let normal = pose.turn(n);
                    let w = w.map(|q| pose.apply(q));
                    s.faces.push(SceneFace::new([w[0], w[1], w[2], w[2]], 3, normal, lit(Color32::from_rgb(r, g, bl), normal), EQUIPMENT).with_obj(obj));
                }
            }
            // Wires inside the ducts; the selected one is drawn on top of everything.
            // Wires routed in 3D are drawn with the routing below, cores of a cable routed
            // in 3D with their cable; links of one device only when selected.
            let routed_3d = |w: &panel::RoutedWire| openecraft_core::routing3d::wire_in_3d(&prj.layout, w);
            // What stands on the plate in the way of the wires along it (by item), down to
            // the plate: no wire passes behind a device on its rail.
            let blockers: Vec<(u64, (V3, V3))> = e
                .items
                .iter()
                .filter(|i| i.face == Face::Plate && matches!(i.kind, ItemKind::Device | ItemKind::Busbar | ItemKind::Accessory | ItemKind::Rail))
                .map(|i| {
                    let (lo, hi) = up_box(panel::item_box(e, i));
                    (i.id, ([lo[0], lo[1], lo[2].min(plate_z)], hi))
                })
                .collect();
            let in_cable = |w: &panel::RoutedWire| !w.cable.is_empty() && an.routing.item(&w.cable).is_some_and(|c| c.routed());
            let duct_boxes: Vec<(V3, V3)> = e.items.iter().filter(|i| i.kind == ItemKind::Duct && i.face == Face::Plate).map(|i| up_box(panel::item_box(e, i))).collect();
            for (wi, wire) in an.wiring.iter().enumerate().filter(|(wi, wire)| wire.in_enclosure(k) && !routed_3d(wire) && (!wire.links_one_device() || Some(*wi) == selected_wire)) {
                let selected = Some(wi) == selected_wire;
                if in_cable(wire) && !selected {
                    continue;
                }
                let done = self.done_wires.contains(&wire.key());
                if !self.show_wires && !selected && !done {
                    continue;
                }
                let (color, stripe, width) = super::wire_look(super::WireColors::of(prj), &wire.color, false, done, false);
                let looks = wire_looks(super::WireColors::of(prj), &wire.color, done);
                let diameter = openecraft_core::harness::outer_diameter(&wire.cross_section);
                let end = [wire_end(prj, &an.ends, &wire.from, &wire.to, &wire.cross_section), wire_end(prj, &an.ends, &wire.to, &wire.from, &wire.cross_section)];
                // Door ends run along the door and over the hinge loop; the part on the
                // door swings with it (and how far each point turns with the door).
                let door_end = |at: V3, axis: Option<V3>, look: &EndLook, route: &Option<panel::Route>, plate: Option<&openecraft_core::geom::P>, z: f32| -> (Vec<V3>, Vec<(f32, usize)>) {
                    let (Some(q), Some(route)) = (plate, route) else { return (Vec::new(), Vec::new()) };
                    let mut path = panel::door_path(e, at, axis, route, e.plate_point(*q, z));
                    if let Some(tip) = in_door_terminal(at, axis, look, route.looped) {
                        path.insert(0, (tip, 1.0));
                    }
                    let leaf = leaf_at(at[0]);
                    path.into_iter().map(|(v, share)| (door_swing(e, &leaves[leaf], DOOR_OPEN_ANGLE * share, up(v)), (share, leaf))).unzip()
                };
                // Cable passages (line-up coordinates) in this enclosure's view: through
                // one straight on, for the bend radius on this side of its wall.
                let passage = |q: V3| vec3::add(up([q[0] - pos[k][0], q[1] - pos[k][1], q[2] - pos[k][2]]), slot(q, wi));
                let lead = prj.layout.routing.bend_radius(RouteKind::Wire, diameter) + diameter / 2.0 + 1.0;
                let through = |q: V3, inward: f32| {
                    let at = passage(q);
                    [at, [at[0] + inward * lead, at[1], at[2]]]
                };
                // From the door to a mounting plane: its way in the cabinet as it was routed
                // through the space (from where it comes onto the mounting plate).
                let in_space: Option<Vec<V3>> = openecraft_core::routing3d::door_to_plane(&prj.layout, wire)
                    .then(|| an.routing.item(&openecraft_core::routing3d::wire_key(wire)))
                    .flatten()
                    .filter(|it| it.routed() && it.points.len() >= 2)
                    .map(|it| self.swung_with_frames(prj, &pos, it, &it.points, (true, true)).iter().map(|q| up(vec3::sub(*q, pos[k]))).collect());
                // Each stretch with the axes of the openings it leaves (zero: none) and whether
                // it starts and ends at a connection point.
                let paths: Vec<WireStretch> = match wire.door {
                    (Some(a), Some(b)) if wire.on_door() => match &wire.door_routes.0 {
                        Some(r) => {
                            let leaf = leaf_at(a[0]);
                            let v: Vec<V3> = in_door_terminal(a, wire.axes.0, &end[0], r.looped)
                                .into_iter()
                                .chain(panel::door_jumper_path(e, a, b, wire.axes, r))
                                .chain(in_door_terminal(b, wire.axes.1, &end[1], r.looped))
                                .map(|v| open(leaf, up(v)))
                                .collect();
                            let shares = vec![(1.0, leaf); v.len()];
                            vec![(0, v, shares, [[0.0; 3]; 2], [true; 2])]
                        }
                        None => Vec::new(),
                    },
                    (a, b) => wire
                        .stretch_passages()
                        .into_iter()
                        .enumerate()
                        .filter(|(_, s)| s.0 == k)
                        .map(|(i, (_, route, entry, exit))| {
                            // Along the door and over its hinge to the mounting plate, then
                            // as routed to the plane (or the other way round).
                            if let Some(space) = &in_space {
                                // Led by hand it starts where its loop round the hinge ends,
                                // not on the plate (the last three points of its way there).
                                let from_loop = openecraft_core::routing3d::loop_end(&prj.layout, wire).is_some();
                                let door_end = |at, axis, look: &EndLook, route: &Option<panel::Route>, plate| {
                                    let (mut path, mut shares) = door_end(at, axis, look, route, plate, 5.0);
                                    if from_loop {
                                        path.truncate(path.len().saturating_sub(3));
                                        shares.truncate(path.len());
                                    }
                                    (path, shares)
                                };
                                let (mut v, mut shares) = match a {
                                    Some(a) => door_end(a, wire.axes.0, &end[0], &wire.door_routes.0, route.points.first()),
                                    None => (Vec::new(), Vec::new()),
                                };
                                match (a, b) {
                                    (Some(_), _) => v.extend(space.iter().skip(1).copied()),
                                    (None, Some(b)) => {
                                        // (From its device on.)
                                        let mut space = space.clone();
                                        if openecraft_core::routing3d::from_the_door(&prj.layout, wire) {
                                            space.reverse();
                                        }
                                        v.extend(space.iter().take(space.len() - 1).copied());
                                        let (end, end_shares) = door_end(b, wire.axes.1, &end[1], &wire.door_routes.1, route.points.last());
                                        shares.resize(v.len(), (0.0, 0));
                                        v.extend(end.into_iter().rev());
                                        shares.extend(end_shares.into_iter().rev());
                                    }
                                    (None, None) => {}
                                }
                                shares.resize(v.len(), (0.0, 0));
                                return (i, v, shares, [[0.0; 3]; 2], [true; 2]);
                            }
                            // In the ducts at half their depth; without them on the plate, a short
                            // jumper between two connection points at their height.
                            let jumper = match (entry, exit, a, b, wire.terminals) {
                                (None, None, None, None, (Some(s), Some(t))) if !route.via_ducts && (route.plate_length < JUMPER || wire.links_one_device() && !prj.layout.routing.jumpers_in_ducts) => Some(s[2].min(t[2]) - plate_z),
                                _ => None,
                            };
                            // A jumper on the plate runs over the rails.
                            let z = if route.via_ducts { panel::DUCT_PROFILE.1 * 0.5 } else { jumper.unwrap_or(5.0).max(panel::RAIL_PROFILE.1 + diameter) };
                            // Out of its own devices at the height of its connection points,
                            // over what stands in its way along the plate (but its own devices);
                            // from a passage down to the plate before the first duct.
                            let mut along: Vec<V3> = route.in_space(z).iter().map(|q| to3(q[0], q[1], q[2])).collect();
                            if let (Some(q), Some(first)) = (entry, along.first().copied()) {
                                let at = through(q, 1.0)[1];
                                along.insert(0, [at[0], at[1], first[2]]);
                            }
                            if let (Some(q), Some(last)) = (exit, along.last().copied()) {
                                let at = through(q, -1.0)[1];
                                along.push([at[0], at[1], last[2]]);
                            }
                            // The ways out of the connection points belong to it (they run
                            // along the fronts of the devices beside, over which they are
                            // lifted too).
                            // They start in the openings of their connection points and leave
                            // them along their axes.
                            let own = |id: u64| blockers.iter().find(|b| b.0 == id).map(|b| b.1);
                            let (mut from_terminal, mut to_terminal) = (false, false);
                            let mut leave = [[0.0; 3]; 2];
                            let axes = [wire.axes.0, wire.axes.1].map(|x| x.map(|x| [x[0], -x[1], x[2]]));
                            let out = |along: &mut Vec<V3>, t: V3, b: (V3, V3), axis: Option<V3>, look: &EndLook| {
                                // In an opening as deep as its part tells, or round the
                                // connection point, straight at least as far as its end does
                                // not bend.
                                let inserted = look.inserted();
                                let least = if look.depth > 0.0 || inserted == 0.0 { look.straight - inserted } else { 0.0 };
                                out_of_terminal(along, t, axis, (4.0 * diameter + 4.0).min(LEAD).max(least));
                                leave_device(along, b, t[2]);
                                under_terminal(along, t, diameter);
                                down_before_duct(along, t, &duct_boxes, diameter / 2.0);
                                along.insert(0, t);
                                if let Some(x) = axis.filter(|_| inserted > 0.0) {
                                    along.insert(0, vec3::sub(t, vec3::scale(x, inserted)));
                                }
                                axis.unwrap_or([0.0; 3])
                            };
                            if let (None, None, Some(t), Some(b)) = (entry, a, wire.terminals.0.map(up), own(wire.items.0)) {
                                leave[0] = out(&mut along, t, b, axes[0], &end[0]);
                                from_terminal = true;
                            }
                            if let (None, None, Some(t), Some(b)) = (exit, b, wire.terminals.1.map(up), own(wire.items.1)) {
                                along.reverse();
                                leave[1] = out(&mut along, t, b, axes[1], &end[1]);
                                along.reverse();
                                to_terminal = true;
                            }
                            let connected = [(entry, a, wire.terminals.0, &wire.door_routes.0), (exit, b, wire.terminals.1, &wire.door_routes.1)].map(|(through, door, terminal, door_route)| through.is_none() && if door.is_some() { door_route.is_some() } else { terminal.is_some() });
                            // From the connection points down to the plate.
                            let (mut v, mut shares) = match (entry, a) {
                                (None, Some(a)) => door_end(a, wire.axes.0, &end[0], &wire.door_routes.0, route.points.first(), z),
                                (None, None) if !from_terminal => (wire.terminals.0.map(up).into_iter().collect(), Vec::new()),
                                _ => (Vec::new(), Vec::new()),
                            };
                            v.extend(entry.into_iter().flat_map(|q| through(q, 1.0)));
                            let around: Vec<(V3, V3)> = blockers.iter().filter(|(id, _)| *id != wire.items.0 && *id != wire.items.1).map(|(_, b)| *b).collect();
                            v.extend(over(&along, &around, &duct_boxes, diameter / 2.0, prj.layout.routing.bend_radius(RouteKind::Wire, diameter)));
                            v.extend(exit.into_iter().flat_map(|q| through(q, -1.0).into_iter().rev()));
                            match (exit, b) {
                                (None, Some(b)) => {
                                    let (end, end_shares) = door_end(b, wire.axes.1, &end[1], &wire.door_routes.1, route.points.last(), z);
                                    shares.resize(v.len(), (0.0, 0));
                                    v.extend(end.into_iter().rev());
                                    shares.extend(end_shares.into_iter().rev());
                                }
                                (None, None) if !to_terminal => v.extend(wire.terminals.1.map(up)),
                                _ => {}
                            }
                            shares.resize(v.len(), (0.0, 0));
                            (i, v, shares, leave, connected)
                        })
                        .collect(),
                };
                // Bent round their corners as round tubes, laid beside the others in front of
                // the mounting plate.
                let bend = prj.layout.routing.bend_radius(RouteKind::Wire, diameter);
                let on_plate = !e.is_room() && wire.door == (None, None);
                for (i, path, shares, leave, connected) in &paths {
                    let looped = [&wire.door_routes.0, &wire.door_routes.1].into_iter().flatten().any(|r| r.looped);
                    let door: Vec<DoorPoint> = match shares.iter().any(|s| s.0 > 0.0) {
                        true => path.iter().zip(shares).map(|(q, &(share, leaf))| DoorPoint { at: pose.apply(*q), share, hinge: hinge(leaf).0, axis: hinge(leaf).1, out: turn_about(pose.turn([0.0, 0.0, 1.0]), [0.0; 3], hinge(leaf).1, DOOR_OPEN_ANGLE), looped }).collect(),
                        false => Vec::new(),
                    };
                    let (rest, below) = match on_plate {
                        true => (pose.turn([0.0, 0.0, 1.0]), path.iter().map(|q| q[2] - plate_z).fold(f32::INFINITY, f32::min) - diameter / 2.0 - super::routing_ui::PLATE_CLEAR),
                        false => ([0.0; 3], f32::INFINITY),
                    };
                    let ends = [0, 1].map(|k| if connected[k] { end[k].clone() } else { EndLook::default() });
                    // Out of a connection point straight as far as its ferrule or terminal
                    // reaches (`bundles::lay_out`): where the way comes down to the plate
                    // before that, it comes down behind it, as long as that keeps clear of
                    // the cable ducts and the other devices.
                    let mut path = path.clone();
                    let clear: Vec<(V3, V3)> = duct_boxes.iter().chain(blockers.iter().filter(|(id, _)| *id != wire.items.0 && *id != wire.items.1).map(|(_, b)| b)).map(|(lo, hi)| (lo.map(|v| v - diameter / 2.0), hi.map(|v| v + diameter / 2.0))).collect();
                    for (k, look) in ends.iter().enumerate().filter(|(_, e)| e.straight > 0.0) {
                        if path.len() < 3 {
                            break;
                        }
                        if k == 1 {
                            path.reverse();
                        }
                        // (In one piece out of the opening of its connection point.)
                        while path.len() > 3 && vec3::dot(vec3::norm(vec3::sub(path[1], path[0])), vec3::norm(vec3::sub(path[2], path[1]))) > 0.9999 {
                            path.remove(1);
                        }
                        // (Not up the fraction of a millimetre to the height it runs at.) Where
                        // it leaves the opening along it, that way out is planned already.
                        let mut moved = path.clone();
                        if vec3::dist(moved[0], moved[1]) < 1.0 {
                            moved.remove(1);
                        }
                        let trimmed = moved.clone();
                        bundles::straight_out(&mut moved, &mut [], look.straight, true);
                        if leave[k] == [0.0; 3] && moved.len() >= 3 && moved != trimmed && (1..3).all(|j| moved[j] == trimmed[j] || !clear.iter().any(|b| vec3::segment_in_box(moved[j - 1], moved[j], *b).is_some())) {
                            path = moved;
                        }
                        if k == 1 {
                            path.reverse();
                        }
                    }
                    let path: Vec<V3> = path.iter().map(|q| pose.apply(*q)).collect();
                    if diameter > 0.0 {
                        let bends = vec![bend; path.len()];
                        wire_pieces.push((wi, *i, TubeWay { points: path, bends, diameter, color, stripe, width, looks, target: RouteRef::Wire(wi), sides: WIRE_SIDES, steps: 2, rest, below, as_is: false, open: Vec::new(), tied: false, layer: openecraft_core::routing3d::manual::layer(&prj.layout, &openecraft_core::routing3d::wire_key(wire)), leave: leave.map(|x| pose.turn(x)), into: [0.0; 2], ends, door }));
                        continue;
                    }
                    let points = with_door(&path, &door, delta);
                    let way = s.add_way(WayOf::Wire(wi), looks, Some(Top::Line { points: points.clone(), diameter }));
                    for seg in points.windows(2) {
                        let (a, b) = (seg[0], seg[1]);
                        equipment_wires.push(SceneLine { a, b, color, stripe, least: width, diameter, way, ..Default::default() });
                        s.picks.push((a, b, RouteRef::Wire(wi)));
                    }
                }
            }
            // Enclosure outline (the front of a cabinet; rooms show their walls)
            if !e.is_room() {
                let corners = [[0.0, 0.0, dpt], [w, 0.0, dpt], [w, h, dpt], [0.0, h, dpt]];
                s.outlines.extend((0..4).map(|i| (pose.apply(corners[i]), pose.apply(corners[(i + 1) % 4]))));
            }
            // Device labels on the front faces
            for it in e.items.iter().filter(|i| i.kind == ItemKind::Device) {
                let (b0, b1) = panel::item_box(e, it);
                // Door devices show their front on the outside of the door leaf.
                let (front, normal) = if it.face == Face::Door {
                    let leaf = panel::doors::leaf_of(e, it);
                    (swing(leaf, up([(b0[0] + b1[0]) / 2.0, (b0[1] + b1[1]) / 2.0, b1[2] + 2.5])), swing_dir(leaf, [0.0, 0.0, 1.0]))
                } else {
                    // The side facing into the enclosure; on a swing frame where the frame is.
                    let n = panel::face_frame(e, it.face)[3];
                    let q = panel::face_point(e, it.face, [it.x + it.w / 2.0, it.y + it.h / 2.0, it.z + it.d]);
                    match frame_of(it.face) {
                        Some(f) => (swing(f, up(q)), swing_dir(f, [n[0], -n[1], n[2]])),
                        None => (up(q), [n[0], -n[1], n[2]]),
                    }
                };
                s.labels.push(SceneLabel { at: pose.apply(front), normal: pose.turn(normal), size: it.w.min(it.h), tag: it.tag.clone(), warning: false, item: Some(it.id) });
            }
        }
        // A wire through the cable passages between the cabinets is one tube, bent there.
        wire_pieces.sort_by_key(|p| (p.0, p.1));
        let mut last: Option<(usize, usize)> = None;
        for (wi, i, t) in wire_pieces {
            let next = last.is_some_and(|(w, j)| w == wi && j + 1 == i);
            match pending.last_mut() {
                Some(prev) if next && prev.points.last().zip(t.points.first()).is_some_and(|(a, b)| vec3::dist(*a, *b) < 0.5) => {
                    if !prev.door.is_empty() || !t.door.is_empty() {
                        prev.door = [&*prev, &t].into_iter().flat_map(TubeWay::door_points).collect();
                    }
                    prev.points.extend(t.points.into_iter().skip(1));
                    prev.bends.extend(t.bends.into_iter().skip(1));
                    prev.below = prev.below.min(t.below);
                    prev.leave[1] = t.leave[1];
                    prev.ends[1] = t.ends[1].clone();
                }
                _ => pending.push(t),
            }
            last = Some((wi, i));
        }
        // 3D routing across the enclosures shown: routing paths, reservations, cables and
        // tubes (and the wires routed in 3D), from layout to view coordinates through the
        // enclosure a point lies in (the nearest one along the line-up), points of a room
        // through the room.
        let to_view = |room: Option<usize>, q: V3| layout_to_view(prj, shown, &pos, ei, room, q);
        let keys: Vec<usize> = shown.iter().map(|s| s.0).collect();
        // What could not be routed is not drawn: a warning at each of its ends says so.
        for it in an.routing.items.iter().filter(|i| !i.routed()) {
            for end in it.ends.iter().filter(|e| e.enclosure.is_some_and(|k| keys.contains(&k))) {
                if let Some(q) = end.point {
                    let tag = format!("{} {}\n{}", it.kind.title(), it.label, it.status_text());
                    s.labels.push(SceneLabel { at: to_view(end.enclosure, q), normal: [0.0; 3], size: 60.0, tag, warning: true, item: None });
                }
            }
        }
        for mut line in self.routing_lines_3d(prj, an, &keys, &to_view, selected_wire, self.route_drawn_selected()) {
            let door = open_doors(prj, shown, &mut line);
            if line.diameter > 0.0 {
                let (sides, steps) = if matches!(line.target, RouteRef::Wire(_)) { (WIRE_SIDES, 2) } else { (TUBE_SIDES, 4) };
                pending.push(TubeWay { points: line.points, bends: line.bends, diameter: line.diameter, color: line.color, stripe: line.stripe, width: line.width, looks: line.looks, target: line.target, sides, steps, rest: line.rest, below: line.below, as_is: line.as_is, open: line.open, tied: line.tied, layer: line.layer, leave: line.leave, into: line.into, ends: line.ends, door });
                continue;
            }
            let way = way_of(&line.target).map_or(NONE, |of| s.add_way(of, line.looks, Some(Top::Line { points: line.points.clone(), diameter: 0.0 })));
            for seg in line.points.windows(2) {
                let l = SceneLine { a: seg[0], b: seg[1], color: line.color, stripe: line.stripe, least: line.width, way, ..Default::default() };
                if line.on_top {
                    s.lines.push(SceneLine { stripe: None, ..l });
                } else {
                    equipment_wires.push(l);
                }
                if !matches!(line.target, RouteRef::None) {
                    s.picks.push((seg[0], seg[1], line.target.clone()));
                }
            }
        }
        // Wires, cables and tubes that run together side by side, each on a lane of its own,
        // bent round their corners with their bend radius and pushed apart where they still
        // run inside or through each other, as round tubes (a two-colour one with a stripe
        // along it); kept out of the devices, busbars and accessories (their own boxes).
        // Until that is worked out, as they were routed; the cores where a cable parts
        // stay as they are, the others keep off them.
        let mut obstacles: Vec<(V3, V3)> = (0..s.objects.len()).filter(|&i| exact[i] && !s.ducts[i]).map(|i| s.objects[i]).collect();
        obstacles.extend(lids);
        obstacles.extend(duct_parts);
        obstacles.extend(on_plates);
        // The cable passages between bayed cabinets: what runs through one stays in it
        // (free to move within it).
        for &(k, pose) in shown.iter().filter(|s| !prj.layout.enclosures[s.0].is_room()) {
            let e = &prj.layout.enclosures[k];
            for p in panel::passages(&prj.layout, &pos, k) {
                let c = [p.at[0] - pos[k][0], p.at[1] - pos[k][1], p.at[2] - pos[k][2]];
                let t = e.wall();
                let corners: Vec<V3> = (0..8).map(|i| pose.apply([c[0] + if i & 1 == 0 { -t } else { t }, e.height - (c[1] + if i & 2 == 0 { -p.half[0] } else { p.half[0] }), c[2] + if i & 4 == 0 { -p.half[1] } else { p.half[1] }])).collect();
                insides.push(([0, 1, 2].map(|i| corners.iter().map(|q| q[i]).fold(f32::INFINITY, f32::min)), [0, 1, 2].map(|i| corners.iter().map(|q| q[i]).fold(f32::NEG_INFINITY, f32::max))));
            }
        }
        // Laid by hand, a route stays where its control points are, but over the walls of the
        // cable ducts it goes through.
        // Its stretches the automatic routing lays go among the others, where those are stacked in the duct.
        let holds = |c: &bundles::Channel, q: V3| (0..3).all(|k| (c.inside.0[k]..=c.inside.1[k]).contains(&q[k]));
        let within = |t: &TubeWay, c: &bundles::Channel| t.points.windows(2).any(|s| holds(c, vec3::scale(add(s[0], s[1]), 0.5)));
        let stacked: Vec<&bundles::Channel> = channels.iter().filter(|c| c.from_floor || pending.iter().any(|t| t.layer != 0 && within(t, c))).collect();
        let mut ways: Vec<LayoutWay> = Vec::new();
        let mut parts: Vec<usize> = Vec::new();
        for t in &pending {
            let open: Vec<Vec<V3>> = t.open.iter().map(|w| from_ducts(w, &t.points, t.rest, &|q| stacked.iter().any(|c| holds(c, q)))).collect();
            let mut pieces = if t.as_is { pieces(&t.points, &t.bends, &open) } else { vec![Part { points: t.points.clone(), bends: t.bends.clone(), held: false, ..Default::default() }] };
            for p in pieces.iter_mut().filter(|p| p.held && t.rest != [0.0; 3]) {
                (p.points, p.bends) = bundles::over_walls(&p.points, &p.bends, t.diameter / 2.0, &channels);
            }
            for k in 1..pieces.len() {
                let (a, b) = pieces.split_at_mut(k);
                let (Some(before), Some(next)) = (a.last_mut(), b.first_mut()) else { continue };
                let (n, held) = (before.points.len() - 1, before.held);
                if held {
                    next.points[0] = before.points[n];
                } else {
                    before.points[n] = next.points[0];
                }
            }
            let last = pieces.len() - 1;
            parts.push(pieces.len());
            ways.extend(pieces.into_iter().enumerate().map(|(k, p)| {
                let ends = [k == 0, k == last];
                LayoutWay { points: p.points, bends: p.bends, diameter: t.diameter, rest: t.rest, below: t.below, steps: t.steps, held: p.held, tied: t.tied, layer: t.layer, leave: [0, 1].map(|e| if ends[e] { t.leave[e] } else { p.leave[e] }), straight: [0, 1].map(|e| if ends[e] { t.ends[e].straight } else { 0.0 }) }
            }));
        }
        for t in pending.iter_mut().filter(|t| t.as_is && t.rest != [0.0; 3]) {
            (t.points, t.bends) = bundles::over_walls(&t.points, &t.bends, t.diameter / 2.0, &channels);
        }
        let laid: Vec<Vec<V3>> = match lay_out(LayoutInput { ways, obstacles, channels, insides }) {
            Ok(ways) => {
                let mut ways = ways.iter();
                parts.iter().map(|n| joined(ways.by_ref().take(*n))).collect()
            }
            Err(key) => {
                s.waiting = Some(key);
                pending.iter().map(|t| vec3::fillet_each(&t.points, &t.bends, t.steps)).collect()
            }
        };
        let mut laid = laid.iter();
        for t in &pending {
            let points = &into_openings(with_door(&behind_door(laid.next().unwrap_or(&t.points), &t.door, t.diameter / 2.0), &t.door, delta), t.into);
            tube_ways.push((points.clone(), t.diameter / 2.0));
            s.tube_paths.push((points.clone(), t.diameter / 2.0, t.target.clone()));
            s.straight_ends.push(t.ends.each_ref().map(|e| e.straight));
            for (k, look) in t.ends.iter().enumerate().filter(|_| points.len() > 1) {
                let (tip, next) = if k == 0 { (points[0], points[1]) } else { (points[points.len() - 1], points[points.len() - 2]) };
                if let Some(end) = &look.ferrule {
                    s.ferrules.push((end.clone(), [tip, add(tip, vec3::scale(norm(sub(next, tip)), look.straight))], t.target.clone()));
                }
            }
            // The ferrules, terminals or bare conductors at the connection points; flat
            // terminals face away from the plate.
            let up = if t.rest == [0.0; 3] { [0.0, 0.0, 1.0] } else { t.rest };
            // Its colour, stripe and ends take the colours of its tints while it is
            // highlighted ([`Highlight`]).
            let top = Top::Tube { path: s.tube_paths.len() - 1, diameter: t.diameter, ends: Box::new(t.ends.clone()), up };
            let way = way_of(&t.target).map(|of| s.add_way(of, t.looks, Some(top)));
            let tint = |s: &mut Scene3d, piece: Piece| way.map_or(NO_TINT, |w| s.way_tint(w, piece));
            let [color_tint, stripe_tint] = [tint(&mut s, Piece::Color), t.stripe.map_or(NO_TINT, |_| tint(&mut s, Piece::Stripe))];
            for Drawn { path, diameter, color, stripe, flat, end } in with_ends(points, t.diameter, t.color, t.stripe, &t.ends, up) {
                let tints = if end { [tint(&mut s, Piece::End(color)), NO_TINT] } else { [color_tint, stripe_tint] };
                if flat.is_empty() {
                    s.round_tubes.push(RoundTube { tints, ..RoundTube::new(path.clone(), diameter, color, stripe, t.sides) });
                }
                let faces = flat.into_iter().map(|tri| TubeFace::new([tri[0], tri[1], tri[2], tri[2]], 3, norm(cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]))), color));
                s.add_tubes(faces, tints[0]);
                let way = way.unwrap_or(NONE);
                equipment_wires.extend(path.windows(2).map(|seg| SceneLine { a: seg[0], b: seg[1], color, stripe, least: t.width, diameter, tube: true, way, end }));
            }
            if !matches!(t.target, RouteRef::None) {
                s.picks.extend(points.windows(2).map(|seg| (seg[0], seg[1], t.target.clone())));
            }
        }
        let in_view = |q: V3| keys.iter().any(|&k| q[0] >= pos[k][0] && q[0] <= pos[k][0] + prj.layout.enclosures[k].width);
        if self.show_wires {
            s.branches = an.routing.branches.iter().filter(|b| in_view(b.at)).map(|b| to_view(None, b.at)).collect();
            // The cable ties of the bundles of wires and cables that run freely: a band
            // round the tubes of its routes where they pass each.
            let cell = prj.layout.routing.grid.max(5.0);
            let mut ties = Vec::new();
            for b in an.routing.bundles.iter().filter(|b| !b.ties.is_empty()) {
                let leg = bundles::way_of(b, &an.routing.items, cell).0;
                let room = leg.filter(|&k| prj.layout.enclosures[k].is_room());
                if room.is_some_and(|k| !keys.contains(&k)) || !b.items.iter().any(|&i| an.routing.items[i].enclosures.iter().any(|k| keys.contains(k))) {
                    continue;
                }
                let of_bundle = |t: &RouteRef| {
                    b.items.iter().any(|&i| match t {
                        RouteRef::Wire(wi) => an.routing.items[i].wire == Some(*wi),
                        RouteRef::Item(key) => an.routing.items[i].wire.is_none() && an.routing.items[i].key == *key,
                        RouteRef::None => false,
                    })
                };
                let tubes: Vec<(&[V3], f32)> = s.tube_paths.iter().filter(|(_, _, t)| of_bundle(t)).map(|(p, r, _)| (p.as_slice(), *r)).collect();
                for q in b.ties.iter().filter(|q| room.is_some() || in_view(**q)) {
                    let Some((at, along, radius)) = tie_round(&tubes, to_view(leg, *q)) else { continue };
                    let ends = [sub(at, vec3::scale(along, TIE_WIDTH / 2.0)), add(at, vec3::scale(along, TIE_WIDTH / 2.0))];
                    let side = norm(cross(along, if along[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] }));
                    let up = cross(along, side);
                    let spoke = |k: usize| {
                        let a = k as f32 / TIE_SIDES as f32 * std::f32::consts::TAU;
                        add(vec3::scale(side, a.cos()), vec3::scale(up, a.sin()))
                    };
                    for k in 0..TIE_SIDES {
                        let (u, v) = (vec3::scale(spoke(k), radius), vec3::scale(spoke(k + 1), radius));
                        let out = norm(add(u, v));
                        // Its outside, and its inside seen through the gaps between the tubes.
                        let sides = [([add(ends[0], u), add(ends[0], v), add(ends[1], v), add(ends[1], u)], out), ([add(ends[1], u), add(ends[1], v), add(ends[0], v), add(ends[0], u)], vec3::scale(out, -1.0))];
                        ties.extend(sides.map(|(pts, normal)| TubeFace::new(pts, 4, normal, TIE_COLOR)));
                    }
                    equipment_wires.push(SceneLine { a: ends[0], b: ends[1], color: TIE_COLOR, least: 1.0, diameter: 2.0 * radius, tube: true, ..Default::default() });
                }
            }
            s.add_tubes(ties, NO_TINT);
        }
        // Wires, cut where they enter and leave the ducts and the devices: the parts
        // inside a device are not seen.
        let cut: Vec<usize> = (0..s.objects.len()).filter(|&i| s.ducts[i] || exact[i]).collect();
        let cut_boxes: Vec<(V3, V3)> = cut.iter().map(|&i| if s.ducts[i] { (s.objects[i].0.map(|v| v - 0.5), s.objects[i].1.map(|v| v + 0.5)) } else { s.objects[i] }).collect();
        // Each segment is cut by the boxes near it only, found through a tree of the boxes.
        let cut_tree = openecraft_core::parts::bvh::Bvh::build(&cut_boxes);
        let (mut near, mut near_boxes) = (Vec::new(), Vec::new());
        for l in equipment_wires {
            let at = |t: f32| [0, 1, 2].map(|k| l.a[k] + (l.b[k] - l.a[k]) * t);
            cut_tree.overlapping(&bounds(&[l.a, l.b]), &mut near);
            near_boxes.clear();
            near_boxes.extend(near.iter().map(|&c| cut_boxes[c]));
            for (t0, t1, inside) in vec3::split_by_boxes(l.a, l.b, &near_boxes) {
                let inside = inside.map(|c| cut[near[c]]);
                if inside.is_some_and(|i| !s.ducts[i]) {
                    continue;
                }
                s.wires.push(SceneWire { line: SceneLine { a: at(t0), b: at(t1), ..l.clone() }, inside });
            }
        }
        self.building_faces(&mut s, prj, ei, shown, &lit);
        // A room under its roof shown alone: the PV arrays over it.
        if !self.whole_site() && !self.show_building && !self.hide_ceiling && prj.layout.enclosures.get(ei).is_some_and(|e| e.is_room()) && roofs::ceiling_with(prj, &plant, ei).is_some() {
            self.roof_over_room(&mut s, prj, ei, &lit);
        }
        let hit = fingers_hit(&fingers, &tube_ways, &s.objects);
        if !hit.is_empty() {
            let mut keep = vec![true; s.faces.len()];
            for i in hit.into_iter().flat_map(|f| fingers[f].1.clone()) {
                keep[i] = false;
            }
            let mut i = 0;
            s.faces.retain(|_| {
                i += 1;
                keep[i - 1]
            });
        }
        // (Without a copy of the millions of corners of a large layout.)
        let mut pts = s.faces.iter().flat_map(|f| f.pts).chain(s.wires.iter().flat_map(|w| [w.line.a, w.line.b])).chain(s.lines.iter().flat_map(|l| [l.a, l.b])).peekable();
        s.bounds = match pts.peek() {
            None => ([0.0; 3], [0.0; 3]),
            Some(_) => pts.fold(([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]), |(lo, hi), q| (std::array::from_fn(|k| lo[k].min(q[k])), std::array::from_fn(|k| hi[k].max(q[k])))),
        };
        if let Some(section) = &self.section {
            s.cut_at(section);
        }
        s.reach = reach(&s.objects, &s.faces);
        s.bvh = openecraft_core::parts::bvh::Bvh::build(&s.reach);
        s.index_picks();
        // Cut open, a model is no longer a copy of its mesh.
        if self.section.is_none() {
            s.instances = instancer.finish();
        }
        s
    }
}

/// The boxes of the objects widened to their faces: a model may stick out of the box of
/// its item. The culling and the pairs of the paint order use them.
pub(super) fn reach(objects: &[(V3, V3)], faces: &[SceneFace]) -> Vec<(V3, V3)> {
    let mut reach = objects.to_vec();
    for f in faces {
        if let Some(o) = f.obj() {
            for q in &f.pts[..f.n as usize] {
                for (k, &c) in q.iter().enumerate() {
                    reach[o].0[k] = reach[o].0[k].min(c);
                    reach[o].1[k] = reach[o].1[k].max(c);
                }
            }
        }
    }
    reach
}

impl Scene3d {
    /// The box of object `i` widened to its faces ([`Scene3d::reach`]).
    pub fn reach_of(&self, i: usize) -> (V3, V3) {
        self.reach.get(i).copied().unwrap_or(self.objects[i])
    }

    /// Fills `object_item`, `object_faces`, `loose_faces` and the trees from the faces,
    /// for [`super::view3d::pick_face`] and [`super::view3d::solid_depth_at`], and the tree
    /// of the segments for picking.
    pub(super) fn index_picks(&mut self) {
        self.object_item = vec![None; self.objects.len()];
        self.object_faces = vec![Vec::new(); self.objects.len()];
        self.loose_faces.clear();
        let mut groups = std::collections::HashMap::new();
        let mut boxes: Vec<(V3, V3)> = Vec::new();
        for (i, f) in self.faces.iter().enumerate() {
            match f.obj() {
                Some(o) => {
                    self.object_item[o] = self.object_item[o].or(f.item());
                    if f.item().is_some() {
                        self.object_faces[o].push(i as u32);
                    }
                }
                None if f.item().is_some() || f.pv().is_some() => {
                    let face = bounds(&f.pts[..f.n as usize]);
                    let g = *groups.entry((f.item(), f.pv())).or_insert_with(|| {
                        self.loose_faces.push(Vec::new());
                        boxes.push(face);
                        boxes.len() - 1
                    });
                    self.loose_faces[g].push(i as u32);
                    boxes[g] = (std::array::from_fn(|k| boxes[g].0[k].min(face.0[k])), std::array::from_fn(|k| boxes[g].1[k].max(face.1[k])));
                }
                None => {}
            }
        }
        self.loose_bvh = openecraft_core::parts::bvh::Bvh::build(&boxes);
        let runs: Vec<(V3, V3)> = self
            .faces
            .chunks(FACE_RUN)
            .map(|run| {
                run.iter().flat_map(|f| &f.pts[..f.n as usize]).fold(([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]), |(lo, hi), q| (std::array::from_fn(|k| lo[k].min(q[k])), std::array::from_fn(|k| hi[k].max(q[k]))))
            })
            .collect();
        self.face_runs = openecraft_core::parts::bvh::Bvh::build(&runs);
        let picks: Vec<(V3, V3)> = self.picks.iter().map(|(a, b, _)| bounds(&[*a, *b])).collect();
        self.pick_tree = openecraft_core::parts::bvh::Bvh::build(&picks);
    }

    /// The segments of [`Scene3d::picks`] that may come within `reach` points of `ptr` in
    /// a view `rect` seen by `camera`, in their order: a superset of those that do (both
    /// ends in front of the eye).
    pub(super) fn picks_near(&self, camera: &super::gpu3d::Camera, rect: egui::Rect, ptr: egui::Pos2, reach: f32) -> Vec<usize> {
        let mut out = Vec::new();
        // A point more for what rounding loses.
        self.pick_tree.inside(&camera.frustum_at(ptr - rect.center(), egui::Vec2::splat(reach + 1.0)), &mut out);
        out
    }
}

/// Where a cable tie at `at` goes round the `tubes` (the way and the radius of each)
/// of its bundle: the middle of where they pass it, the direction they run in there
/// and the radius of the band round all of them. `None` where fewer than two of them
/// pass within [`TIE_REACH`].
fn tie_round(tubes: &[(&[V3], f32)], at: V3) -> Option<(V3, V3, f32)> {
    let mut passing: Vec<(V3, V3, f32)> = Vec::new();
    for (way, radius) in tubes {
        let nearest = way.windows(2).map(|s| {
            let (d, l) = (sub(s[1], s[0]), vec3::dist(s[0], s[1]).max(1e-6));
            let t = (dot(sub(at, s[0]), d) / (l * l)).clamp(0.0, 1.0);
            (add(s[0], vec3::scale(d, t)), vec3::scale(d, 1.0 / l))
        });
        if let Some((q, d)) = nearest.min_by(|a, b| vec3::dist(a.0, at).total_cmp(&vec3::dist(b.0, at))).filter(|(q, _)| vec3::dist(*q, at) <= TIE_REACH) {
            passing.push((q, d, *radius));
        }
    }
    if passing.len() < 2 {
        return None;
    }
    let along = passing[0].1;
    let middle = vec3::scale(passing.iter().fold([0.0; 3], |m, p| add(m, p.0)), 1.0 / passing.len() as f32);
    // Across the bundle: how far its tubes reach from its middle.
    let reach = |p: &(V3, V3, f32)| {
        let off = sub(p.0, middle);
        vec3::dist(off, vec3::scale(along, dot(off, along))) + p.2
    };
    let radius = passing.iter().map(reach).fold(0.0, f32::max) + TIE_THICKNESS;
    Some((middle, along, radius))
}

/// A point of the 3D routing from layout to view coordinates (`pos`: the positions of
/// the enclosures in the layout): through the enclosure shown that it lies in (the
/// nearest one along the line-up), a point of a room (`room`) through the room.
pub(super) fn layout_to_view(prj: &Project, shown: &[(usize, SitePose)], pos: &[V3], ei: usize, room: Option<usize>, q: V3) -> V3 {
    let gap = |k: usize| (pos[k][0] - q[0]).max(q[0] - pos[k][0] - prj.layout.enclosures[k].width).max(0.0);
    let in_room = room.filter(|r| prj.layout.enclosures[*r].is_room()).and_then(|r| shown.iter().find(|s| s.0 == r));
    let (k, pose) = in_room.or_else(|| shown.iter().min_by(|a, b| gap(a.0).total_cmp(&gap(b.0)))).copied().unwrap_or((ei, SitePose::default()));
    pose.apply([q[0] - pos[k][0], prj.layout.enclosures[k].height - (q[1] - pos[k][1]), q[2] - pos[k][2]])
}

#[cfg(test)]
mod tests;


