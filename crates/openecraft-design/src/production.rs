//! Production data of the panel layout (in the spirit of EPLAN Pro Panel): drilling
//! pattern and cutouts of the mounting plate, the door and the walls with NC export
//! (DXF / CSV), wire end treatment (stripping length, ferrules). The clearance checks are in
//! [`crate::panel::validate`].

use crate::panel::EnclosureExt;
use crate::panel::fastening::FasteningExt;
use crate::geom::{p, P, R};
use crate::model::{natural_cmp, Project};
use crate::panel::{doors, DoorLeaf, Enclosure, Face, Fastening, ItemKind, PanelItem, PanelRotation, Sheet};
use crate::parts::vec3::{add, cross, dot, norm, scale, sub, Tri, V3};
use crate::parts::{variant::resolve, Cutout, Part, PlacedCutout};
use crate::model::manufacturing::HolesFrom;
pub use crate::model::panel::{CutoutForm, CutoutShape, FerruleCode, Termination, WireTermination};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

pub mod nc_dxf;
pub use nc_dxf::nc_dxf;

/// Rails: M5 holes 12.5 mm from the ends, at most every 200 mm.
pub const RAIL_HOLES: (f32, f32, &str) = (12.5, 200.0, "M5");
/// Cable ducts: M4 holes 20 mm from the ends, at most every 300 mm.
pub const DUCT_HOLES: (f32, f32, &str) = (20.0, 300.0, "M4");
/// Busbar holders: M6 holes 25 mm from the ends, at most every 250 mm.
pub const BUSBAR_HOLES: (f32, f32, &str) = (25.0, 250.0, "M6");
/// Devices screwed onto the plate without mounting data: two M4 holes, 5 mm from
/// two opposite corners.
pub const DEVICE_HOLE_INSET: f32 = 5.0;
pub const BUSBAR_HOLDER: &str = "GEN.BB-HOLDER-3P";

/// Tap drill diameter of a metric thread (M3 … M10), or a plain diameter ("Ø4.5",
/// "4.5").
pub fn drill_diameter(spec: &str) -> Option<f32> {
    let s = spec.trim();
    let tap = match s.to_uppercase().as_str() {
        "M3" => Some(2.5),
        "M4" => Some(3.3),
        "M5" => Some(4.2),
        "M6" => Some(5.0),
        "M8" => Some(6.8),
        "M10" => Some(8.5),
        _ => None,
    };
    tap.or_else(|| s.trim_start_matches(['Ø', 'D', 'd']).trim().replace(',', ".").parse().ok())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hole {
    pub item: u64,
    /// Face coordinates (origin top left, y down).
    pub pos: P,
    /// Drill diameter (weld studs: their nominal diameter).
    pub diameter: f32,
    /// Thread to cut ("M5"), empty for through holes.
    pub thread: String,
    /// How the item is fixed at this point.
    pub fastening: Fastening,
    /// Size of the screw ("M5", also for through holes), empty for plain diameters.
    pub thread_size: String,
}

/// Positions along a length: `end` from both ends and evenly spaced in between with
/// at most `pitch` distance.
pub fn line_positions(len: f32, end: f32, pitch: f32) -> Vec<f32> {
    if len <= 2.0 * end + 1.0 {
        return vec![len / 2.0];
    }
    let span = len - 2.0 * end;
    let n = (span / pitch).ceil().max(1.0) as usize;
    (0..=n).map(|i| end + span * i as f32 / n as f32).collect()
}

/// Positions along a length (from its start) counted from one end: `end` from it, then every `pitch`, and a last one
/// `end` from the other end, unless one is that near to it already.
fn counted_positions(len: f32, end: f32, pitch: f32, from: HolesFrom) -> Vec<f32> {
    if from == HolesFrom::Even || len <= 2.0 * end + 1.0 {
        return line_positions(len, end, pitch);
    }
    let last = len - end;
    let n = ((last - end) / pitch).floor() as usize;
    let mut v: Vec<f32> = (0..=n).map(|i| end + pitch * i as f32).collect();
    if last - v[n] > end {
        v.push(last);
    }
    if from == HolesFrom::End {
        v = v.into_iter().rev().map(|t| len - t).collect();
    }
    v
}

/// The positions of the holes along a mounting rail or a cable duct, counted from the side the project says.
fn hole_positions(it: &PanelItem, prj: &Project, end: f32, pitch: f32) -> Vec<f32> {
    let s = &prj.layout.manufacturing.strategy;
    counted_positions(it.length(), end, pitch, if it.horizontal() { s.holes_from_x } else { s.holes_from_y })
}

/// The fixing points of a mounting rail along it (mm from its start): [`RAIL_HOLES`],
/// on a perforated rail each in the slot nearest to it, so that the screw or rivet goes
/// through the slot.
pub fn rail_fixings(it: &PanelItem, prj: &Project) -> Vec<f32> {
    use crate::parts::mechanics::{rail_slots, RailProfile};
    let part = part_of(it, &prj.parts);
    let profile = part.as_deref().map_or(RailProfile::TopHat { perforated: true }, RailProfile::of);
    let len = it.length();
    let (end, pitch, _) = RAIL_HOLES;
    let at = hole_positions(it, prj, end, pitch);
    let slots = if profile == (RailProfile::TopHat { perforated: true }) { rail_slots(len) } else { Vec::new() };
    if slots.is_empty() {
        return at;
    }
    let mut out: Vec<f32> = Vec::new();
    for t in at {
        let s = slots.iter().copied().min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs())).unwrap_or(t);
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// Mounting holes from the part data: `Mounting holes: M4: 5,5; 40,85` (positions
/// relative to the top left corner of the part, front view).
pub fn part_holes(part: &Part) -> Option<(String, Vec<P>)> {
    let spec = part.data_value("Mounting holes")?;
    let (thread, list) = spec.split_once(':')?;
    let pts: Vec<P> = list
        .split(';')
        .filter_map(|xy| {
            let (x, y) = xy.split_once(',')?;
            Some(p(x.trim().parse().ok()?, y.trim().parse().ok()?))
        })
        .collect();
    (!pts.is_empty()).then(|| (thread.trim().to_string(), pts))
}

impl Hole {
    /// A hole of a plain diameter where a tapped one would be: it is only drilled.
    pub fn only_drilled(&self) -> bool {
        self.fastening == Fastening::Tapped && self.thread.is_empty()
    }
}

fn hole_with(item: u64, pos: P, thread: &str, fastening: Fastening) -> Hole {
    let size = crate::parts::mechanics::thread(thread).unwrap_or("").to_string();
    let diameter = fastening.hole_diameter(thread).or_else(|| drill_diameter(thread)).unwrap_or(4.2);
    let tapped = fastening == Fastening::Tapped && !size.is_empty();
    Hole { item, pos, diameter, thread: if tapped { size.clone() } else { String::new() }, fastening, thread_size: size }
}

fn hole(item: u64, pos: P, thread: &str) -> Hole {
    hole_with(item, pos, thread, Fastening::Tapped)
}

/// Holes of one item by its fastening (devices on rails, glued or clipped items need
/// none; weld studs are fixing points without a hole).
pub fn item_holes(it: &PanelItem, prj: &Project) -> Vec<Hole> {
    let fastening = Fastening::resolve(it, part_of(it, &prj.parts).as_deref());
    if !fastening.has_points() {
        return Vec::new();
    }
    pattern_holes(it, prj)
        .into_iter()
        .map(|h| if h.thread_size.is_empty() { Hole { fastening, ..h } } else { hole_with(h.item, h.pos, &h.thread_size, fastening) })
        .collect()
}

/// The drill holes the data of an item's part gives it: those of the drilling pattern it is
/// fitted with (which may have none), otherwise the part's own, with their thread and their
/// places on the face, turned with the item. `None` for a part without such data.
pub fn part_hole_places(it: &PanelItem, parts: &[Part]) -> Option<(String, Vec<P>)> {
    let part = &*part_of(it, parts)?;
    let (thread, places) = match part.drilling_pattern(&it.pattern) {
        Some(dp) => {
            let thread = if dp.hole_thread.is_empty() { &part.mounting_data.hole_thread } else { &dp.hole_thread };
            (thread.clone(), dp.holes.iter().map(|[x, y]| p(*x, *y)).collect())
        }
        None => part_holes(part)?,
    };
    Some((thread, places.into_iter().map(|q| turned_with(it, part, q)).collect()))
}

/// The part of an item: one of `parts`, else of the catalog, a variant with the fields of its base filled in.
pub fn part_of<'a>(it: &PanelItem, parts: &'a [Part]) -> Option<Cow<'a, Part>> {
    let find = |number: &str| parts.iter().chain(crate::parts::catalog()).find(|x| x.number == number);
    find(&it.part).map(|part| resolve(part, &find))
}

/// The place on the face of a point of the front view of the item's part, turned with the item.
pub fn turned_with(it: &PanelItem, part: &Part, q: P) -> P {
    // Turned devices (width and height swapped) turn their pattern.
    let swapped = (part.width - part.height).abs() > 0.5 && (it.w - part.height).abs() < 0.5 && (it.h - part.width).abs() < 0.5;
    let rotation = it.rotation.unwrap_or(if swapped { PanelRotation::Deg90 } else { PanelRotation::Deg0 });
    let [x, y] = rotation.map([q.x, q.y], [part.width, part.height]);
    p(it.x + x, it.y + y)
}

/// Fixing points of an item as tapped holes (the pattern, independent of the
/// fastening).
fn pattern_holes(it: &PanelItem, prj: &Project) -> Vec<Hole> {
    let along = |(end, pitch, thread): (f32, f32, &str)| {
        let (a, _) = it.center_line();
        hole_positions(it, prj, end, pitch)
            .into_iter()
            .map(|t| hole(it.id, if it.horizontal() { p(a.x + t, a.y) } else { p(a.x, a.y + t) }, thread))
            .collect::<Vec<_>>()
    };
    match it.kind {
        ItemKind::Rail => {
            let (a, _) = it.center_line();
            rail_fixings(it, prj).into_iter().map(|t| hole(it.id, if it.horizontal() { p(a.x + t, a.y) } else { p(a.x, a.y + t) }, RAIL_HOLES.2)).collect()
        }
        ItemKind::Duct => along(DUCT_HOLES),
        ItemKind::Busbar => {
            // Holders sit at the two outer bars; one hole each side of the system.
            let (a, _) = it.center_line();
            let half = if it.horizontal() { it.h / 2.0 - 6.0 } else { it.w / 2.0 - 6.0 };
            let off = if it.horizontal() { p(0.0, half) } else { p(half, 0.0) };
            let mut v = Vec::new();
            for t in line_positions(it.length(), BUSBAR_HOLES.0, BUSBAR_HOLES.1) {
                let c = if it.horizontal() { p(a.x + t, a.y) } else { p(a.x, a.y + t) };
                v.push(hole(it.id, c - off, BUSBAR_HOLES.2));
                v.push(hole(it.id, c + off, BUSBAR_HOLES.2));
            }
            v
        }
        ItemKind::Device | ItemKind::Accessory | ItemKind::MountingPlate => {
            match part_hole_places(it, &prj.parts) {
                Some((thread, places)) => places.into_iter().map(|q| hole(it.id, q, &thread)).collect(),
                None if it.kind!=ItemKind::MountingPlate && it.w > 2.0 * DEVICE_HOLE_INSET && it.h > 2.0 * DEVICE_HOLE_INSET => {
                    let i = DEVICE_HOLE_INSET;
                    vec![hole(it.id, p(it.x + i, it.y + i), "M4"), hole(it.id, p(it.x + it.w - i, it.y + it.h - i), "M4")]
                }
                None => Vec::new(),
            }
        }
        ItemKind::Cutout => Vec::new(),
    }
}

/// Drilling pattern of a mounting plate.
pub fn holes(e: &Enclosure, prj: &Project) -> Vec<Hole> {
    holes_on(e, prj, Face::Plate)
}

/// The side of a mounting plane drilled into the sheet of `face` from behind: the
/// other side of the plane whose side 0 `face` is, with the width of the sheet (what
/// is on it is mirrored onto the sheet).
fn back_of(e: &Enclosure, face: Face) -> Option<(Face, f32)> {
    match face {
        Face::Plane(id, 0) => Some((Face::Plane(id, 1), e.face_size(face).0)),
        _ => None,
    }
}

/// The holes of the stand-offs of the mounting planes in a face: in the base face of a
/// plate and in its own sheet (side 0), M6, with the id of the plane as their item.
fn standoff_holes(e: &Enclosure, face: Face) -> Vec<Hole> {
    let mut v = Vec::new();
    for pl in &e.planes {
        let own = face == Face::Plane(pl.id, 0);
        if pl.base != face && !own {
            continue;
        }
        for q in crate::panel::standoff_points(pl) {
            let pos = if own {
                let at = crate::panel::point_on_face(e, face, crate::panel::face_point(e, pl.base, [q.x, q.y, pl.distance]));
                p(at[0], at[1])
            } else {
                q
            };
            v.push(if own { hole_with(pl.id, pos, STANDOFF_THREAD, Fastening::Through) } else { hole(pl.id, pos, STANDOFF_THREAD) });
        }
    }
    v
}

/// Thread of the stand-offs of a mounting plane.
pub const STANDOFF_THREAD: &str = "M6";

/// Drilling pattern (and weld studs) of a face; of side 0 of a mounting plane the holes
/// of both of its sides (its sheet is drilled once), those of its other side mirrored.
/// What is not machined is left out ([`machined`], [`fixing_points`] has it): the holes of
/// the stand-offs, which are no items, where the surface is made by hand or only some items are made.
pub fn holes_on(e: &Enclosure, prj: &Project, face: Face) -> Vec<Hole> {
    let mf = &prj.layout.manufacturing;
    points_on(e, prj, face, &|it| machined(prj, e, it, face), mf.only.is_none() && !mf.strategy.is_by_hand(e, face))
}

/// The fixing points of all items of a face as [`holes_on`], also of those whose holes the
/// machine does not make: they are screwed on all the same.
pub fn fixing_points(e: &Enclosure, prj: &Project, face: Face) -> Vec<Hole> {
    points_on(e, prj, face, &|_| true, true)
}

/// The machine makes the holes and cutouts of an item in the sheet of `face`, which is the door
/// for the front cutout of a device on the mounting plate.
pub fn machined(prj: &Project, e: &Enclosure, it: &PanelItem, face: Face) -> bool {
    let mf = &prj.layout.manufacturing;
    mf.only.as_ref().is_none_or(|ids| ids.contains(&it.id)) && mf.strategy.machines(e, it, face)
}

fn points_on(e: &Enclosure, prj: &Project, face: Face, of: &dyn Fn(&PanelItem) -> bool, standoffs: bool) -> Vec<Hole> {
    let mut v: Vec<Hole> = e.items.iter().filter(|it| it.face == face && of(it)).flat_map(|it| item_holes(it, prj)).collect();
    if let Some((back, w)) = back_of(e, face) {
        v.extend(e.items.iter().filter(|it| it.face == back && of(it)).flat_map(|it| item_holes(it, prj)).map(|h| Hole { pos: p(w - h.pos.x, h.pos.y), ..h }));
    }
    if standoffs {
        v.extend(standoff_holes(e, face));
    }
    v.sort_by(|a, b| a.pos.y.total_cmp(&b.pos.y).then(a.pos.x.total_cmp(&b.pos.x)));
    v
}

/// Material of busbar systems besides the bars: holders (one per hole pair).
pub fn busbar_holders(e: &Enclosure) -> usize {
    e.items
        .iter()
        .filter(|i| i.kind == ItemKind::Busbar)
        .map(|i| line_positions(i.length(), BUSBAR_HOLES.0, BUSBAR_HOLES.1).len())
        .sum()
}

/// Number of parallel bars of a busbar system (part data `Bars: 3`).
pub fn bar_count(parts: &[Part], part: &str) -> usize {
    crate::parts::part_in(parts, part)
        .and_then(|x| x.tech_value("Bars").and_then(|v| v.parse().ok()))
        .unwrap_or(3)
        .clamp(1, 8)
}

/// Centres of the bars of a busbar system across its width `across` (mm from its
/// edge): at the part's centre distance (`Centre distance: 185 mm`) where the bars fit,
/// otherwise evenly spaced.
pub fn bar_centres(parts: &[Part], part: &str, across: f32) -> Vec<f32> {
    let n = bar_count(parts, part);
    let distance = crate::parts::part_in(parts, part)
        .and_then(|x| x.tech_value("Centre distance").and_then(|v| v.trim().trim_end_matches("mm").trim().parse::<f32>().ok()))
        .filter(|c| n > 1 && *c > 0.0 && (n - 1) as f32 * c < across);
    match distance {
        Some(c) => {
            let first = (across - (n - 1) as f32 * c) / 2.0;
            (0..n).map(|k| first + k as f32 * c).collect()
        }
        None => (0..n).map(|k| across / n as f32 * (k as f32 + 0.5)).collect(),
    }
}

// ---------------------------------------------------------------------- cutouts

/// Opening in the mounting plate or the door, in the coordinates of its face.
#[derive(Clone, Debug, PartialEq)]
pub struct Opening {
    /// Cutout item, or the door device the opening is for.
    pub item: u64,
    pub center: P,
    pub w: f32,
    pub h: f32,
    pub round: bool,
    /// Rectangle, hexagon or octagon; a slot is a rectangle with half its short side as the radius.
    pub shape: CutoutShape,
    /// Turn of an opening that is not round, degrees counter-clockwise (quarter turns are in
    /// `w` and `h`).
    pub angle: f32,
    /// Radius of the corners of a rectangular opening, mm.
    pub radius: f32,
    /// The corners of a free outline as [`Opening::corners`] gives them.
    pub points: Vec<[f64; 2]>,
}

impl Opening {
    fn axes(&self) -> (P, P) {
        let (s, c) = self.angle.to_radians().sin_cos();
        // Counter-clockwise on the face, whose y points down.
        (p(c, -s), p(s, c))
    }

    /// A point in the frame of the opening: from its centre along its width and height.
    pub fn local(&self, q: P) -> P {
        let (u, v) = self.axes();
        let d = q - self.center;
        p(d.x * u.x + d.y * u.y, d.x * v.x + d.y * v.y)
    }

    /// The corners from the middle on, counter-clockwise with y up and before the turn, from the lower left: of a
    /// rectangle without its radius.
    pub fn corners(&self) -> Vec<[f64; 2]> {
        let (x, y) = (f64::from(self.w) / 2.0, f64::from(self.h) / 2.0);
        match self.shape {
            CutoutShape::Free => self.points.clone(),
            CutoutShape::Rect | CutoutShape::Slot => vec![[-x, -y], [x, -y], [x, y], [-x, y]],
            CutoutShape::Hexagon => vec![[-x / 2.0, -y], [x / 2.0, -y], [x, 0.0], [x / 2.0, y], [-x / 2.0, y], [-x, 0.0]],
            CutoutShape::Octagon => {
                // Corners cut at 45 degrees; all sides are as long where it is as wide as high.
                let c = x.min(y) * (2.0 - std::f64::consts::SQRT_2);
                vec![[c - x, -y], [x - c, -y], [x, c - y], [x, y - c], [x - c, y], [c - x, y], [-x, y - c], [-x, c - y]]
            }
        }
    }

    /// The short sides are half circles.
    fn is_full(&self) -> bool {
        self.shape == CutoutShape::Rect && self.radius > 0.0 && self.radius >= self.w.min(self.h) / 2.0 - 0.01
    }

    /// A circle, also one given as a square with half its side as the radius.
    pub fn is_round(&self) -> bool {
        self.round || (self.is_full() && (self.w - self.h).abs() < 0.01)
    }

    /// Its shape, in the current language: a rectangle whose short sides are half circles is a slotted hole.
    pub fn shape_title(&self) -> &'static str {
        if self.is_round() {
            tr("Round")
        } else if self.is_full() {
            CutoutShape::Slot.title()
        } else {
            self.shape.title()
        }
    }

    /// A rectangle, also a turned one or one with rounded corners.
    pub fn is_rect(&self) -> bool {
        !self.round && matches!(self.shape, CutoutShape::Rect | CutoutShape::Slot)
    }

    /// Seen from behind the sheet, with its middle at `center`.
    fn mirrored(self, center: P) -> Opening {
        let points = self.points.iter().rev().map(|[x, y]| [-x, *y]).collect();
        Opening { center, angle: (360.0 - self.angle).rem_euclid(360.0), points, ..self }
    }

    /// Its size as text: `Ø22.5`, `92 x 92`, `45 x 92 R2`, `HEX 30`, `OCT 40`, with its turn (`60 x 20 R10 30°`).
    pub fn size_text(&self) -> String {
        let regular = |name: &str| {
            let (w, h) = self.shape.size(self.h);
            if (w - self.w).abs() < 0.05 && (h - self.h).abs() < 0.05 { format!("{name} {}", dim(self.h)) } else { format!("{name} {} x {}", dim(self.w), dim(self.h)) }
        };
        let size = match self.shape {
            _ if self.round => return format!("Ø{}", dim(self.w)),
            CutoutShape::Hexagon => regular("HEX"),
            CutoutShape::Octagon => regular("OCT"),
            CutoutShape::Free => format!("OUTLINE {} x {}", dim(self.w), dim(self.h)),
            _ if self.radius > 0.0 => format!("{} x {} R{}", dim(self.w), dim(self.h), dim(self.radius)),
            _ => format!("{} x {}", dim(self.w), dim(self.h)),
        };
        if self.angle == 0.0 { size } else { format!("{size} {}°", dim(self.angle)) }
    }

    /// The outline, round openings and rounded corners as polygons.
    pub fn outline(&self) -> Vec<P> {
        if !self.is_rect() && !self.round {
            let (u, v) = self.axes();
            return self.corners().into_iter().map(|[x, y]| self.center + p(u.x * x as f32 - v.x * y as f32, u.y * x as f32 - v.y * y as f32)).collect();
        }
        crate::parts::cutout_outline([self.center.x, self.center.y], [self.w, self.h], self.round, self.angle, self.radius).into_iter().map(|[x, y]| p(x, y)).collect()
    }

    /// The rectangle around the outline.
    pub fn bounds(&self) -> R {
        let mut r = R::nothing();
        for q in self.outline() {
            r.extend(q);
        }
        r
    }
}

/// The opening of cutout `c` of the part of item `it`: its centre moves and turns with
/// the item (the turn of the item is that of its front view, clockwise for a quarter
/// turn).
pub fn place_cutout(it: &PanelItem, part: Option<&Part>, c: &PlacedCutout) -> Opening {
    let rotation = part.and_then(|p| p.size()).map(|[_, h, _]| crate::panel::item_rotation(it, h)).unwrap_or(it.rotation.unwrap_or_default());
    let [ox, oy] = c.offset;
    let offset = match rotation {
        PanelRotation::Deg0 => p(ox, oy),
        PanelRotation::Deg90 => p(-oy, ox),
        PanelRotation::Deg180 => p(-ox, -oy),
        PanelRotation::Deg270 => p(oy, -ox),
    };
    let [w, h] = c.size();
    let (w, h, angle) = upright(w, h, c.angle - rotation.degrees() as f32);
    let round = matches!(c.shape, Cutout::Round { .. });
    Opening { item: it.id, center: it.center() + offset, w, h, round, shape: CutoutShape::Rect, angle: if round { 0.0 } else { angle }, radius: c.radius, points: Vec::new() }
}

/// A rectangle turned by quarter turns as one along the axes: width, height and the turn that is left.
fn upright(w: f32, h: f32, angle: f32) -> (f32, f32, f32) {
    let mut angle = angle.rem_euclid(360.0);
    let quarters = (angle / 90.0).round();
    let (w, h) = if (angle - quarters * 90.0).abs() < 0.01 {
        angle = 0.0;
        if quarters as i32 % 2 == 1 { (h, w) } else { (w, h) }
    } else {
        (w, h)
    };
    (w, h, angle)
}

/// The opening of a cutout item.
pub fn item_opening(it: &PanelItem) -> Opening {
    let form = if it.round { CutoutForm::default() } else { it.cutout };
    let (w, h, angle) = if form.shape == CutoutShape::Hexagon {
        // A half turn is the same hexagon, a quarter turn is not.
        (it.w, it.h, form.angle.rem_euclid(180.0))
    } else if form.shape == CutoutShape::Free {
        (it.w, it.h, form.angle.rem_euclid(360.0))
    } else {
        upright(it.w, it.h, form.angle)
    };
    let (shape, radius) = match form.shape {
        CutoutShape::Slot => (CutoutShape::Rect, w.min(h) / 2.0),
        CutoutShape::Rect => (CutoutShape::Rect, form.radius.clamp(0.0, w.min(h) / 2.0)),
        s => (s, 0.0),
    };
    let mut points: Vec<[f64; 2]> = Vec::new();
    if shape == CutoutShape::Free {
        points = it.outline.iter().map(|[x, y]| [(f64::from(*x) - 0.5) * f64::from(w), (0.5 - f64::from(*y)) * f64::from(h)]).collect();
        if signed_area(&points) < 0.0 {
            points.reverse();
        }
    }
    Opening { item: it.id, center: it.center(), w, h, round: it.round, shape, angle, radius, points }
}

/// The area of a polygon, positive counter-clockwise with y up.
fn signed_area(points: &[[f64; 2]]) -> f64 {
    let next = |i: usize| points[(i + 1) % points.len()];
    points.iter().enumerate().map(|(i, a)| a[0] * next(i)[1] - next(i)[0] * a[1]).sum::<f64>() / 2.0
}

/// Most corners of a free outline.
pub const OUTLINE_CORNERS: usize = 2000;

/// Why an outline cannot be cut: too few or too many corners, no area, or sides that cross or touch each other.
fn check_outline(it: &PanelItem) -> Result<(), String> {
    let points = item_opening(it).points;
    if !(3..=OUTLINE_CORNERS).contains(&points.len()) {
        return Err(tr_fmt!("An outline has 3 to {} corners, not {}", OUTLINE_CORNERS, points.len()));
    }
    if !points.iter().flatten().all(|v| v.is_finite()) || signed_area(&points) < 0.01 {
        return Err(tr("The outline encloses no area").to_string());
    }
    let q: Vec<P> = points.iter().map(|[x, y]| p(*x as f32, *y as f32)).collect();
    let n = q.len();
    let side = |i: usize| (q[i], q[(i + 1) % n]);
    for i in 0..n {
        for j in i + 1..n {
            let ((a, b), (c, d)) = (side(i), side(j));
            let near = |ends: &[(P, P, P)]| ends.iter().any(|(q, s, t)| crate::geom::dist_to_segment(*q, *s, *t) <= 0.001);
            // Two sides of one corner share it, but neither may run back along the other.
            let touch = if j == i + 1 {
                near(&[(a, c, d), (d, a, b)])
            } else if i == 0 && j == n - 1 {
                near(&[(b, c, d), (c, a, b)])
            } else {
                crate::geom::segment_crossing(a, b, c, d).is_some() || near(&[(a, c, d), (b, c, d), (c, a, b), (d, a, b)])
            };
            if touch {
                return Err(tr("The sides of the outline cross or touch each other").to_string());
            }
        }
    }
    Ok(())
}

/// Why a cutout cannot have its shape.
pub fn check_cutout(it: &PanelItem) -> Result<(), String> {
    let CutoutForm { shape, angle, radius } = it.cutout;
    if it.w <= 0.0 || it.h <= 0.0 {
        return Err(tr("A cutout needs a width and a height").to_string());
    }
    if it.round && !it.cutout.is_upright() {
        return Err(tr("A round cutout has no turn and no corner radius").to_string());
    }
    if !angle.is_finite() || !radius.is_finite() || radius < 0.0 {
        return Err(tr("The turn or the corner radius is not a number").to_string());
    }
    if radius > 0.0 && shape != CutoutShape::Rect {
        return Err(tr("Only a rectangular cutout has a corner radius").to_string());
    }
    if radius > it.w.min(it.h) / 2.0 + 0.001 {
        return Err(tr_fmt!("The corner radius is at most half the short side: {} mm", dim(it.w.min(it.h) / 2.0)));
    }
    if shape == CutoutShape::Free {
        check_outline(it)?;
    }
    Ok(())
}

/// The cutouts of a device in the door: the part's door cutouts or cutouts; without
/// data Ø22.5 for command and signal devices, otherwise the device outline less 2 mm
/// on each side.
pub fn door_cutouts(part: Option<&Part>, it: &PanelItem) -> Vec<PlacedCutout> {
    let own = part.map(|p| p.cutouts(true)).unwrap_or_default();
    if !own.is_empty() {
        return own;
    }
    let command = part.map(|p| p.group == "Sensors, switches, pushbuttons" || p.group == "Signal devices").unwrap_or(false);
    if command {
        return vec![PlacedCutout::centered(Cutout::Round { d: 22.5 })];
    }
    // The outline of the front view: the part's, otherwise the item's turned back.
    let quarter = it.rotation.is_some_and(|r| r.is_quarter());
    let [w, h] = part.and_then(|p| p.size()).map(|[w, h, _]| [w, h]).unwrap_or(if quarter { [it.h, it.w] } else { [it.w, it.h] });
    vec![PlacedCutout::centered(Cutout::Rect { w: (w - 4.0).max(1.0), h: (h - 4.0).max(1.0) })]
}

/// The cutouts of a device or accessory in the face it is mounted on: those of the
/// drilling pattern it is fitted with, otherwise its part's; a device in the door keeps
/// its [`door_cutouts`] unless its pattern has cutouts.
fn item_cutouts(part: Option<&Part>, it: &PanelItem) -> Vec<PlacedCutout> {
    let door = it.kind == ItemKind::Device && it.face == Face::Door;
    match part.and_then(|p| p.drilling_pattern(&it.pattern)) {
        Some(dp) if !door || !dp.cutouts.is_empty() => dp.cutouts.clone(),
        _ if door => door_cutouts(part, it),
        _ => part.map(|p| p.cutouts(false)).unwrap_or_default(),
    }
}

/// How much larger an accessory was made than its part (width, height of the front view):
/// its cutout grows and shrinks with it.
fn accessory_scale(part: Option<&Part>, it: &PanelItem) -> [f32; 2] {
    let Some([w, h, _]) = part.and_then(|p| p.size()).filter(|[w, h, _]| it.kind == ItemKind::Accessory && *w > 0.0 && *h > 0.0) else {
        return [1.0, 1.0];
    };
    let (iw, ih) = if crate::panel::item_rotation(it, h).is_quarter() { (it.h, it.w) } else { (it.w, it.h) };
    let factor = |is: f32, was: f32| if is <= 0.0 || (is - was).abs() < 0.5 { 1.0 } else { is / was };
    [factor(iw, w), factor(ih, h)]
}

/// The cutout `c` in a front `sx` times as wide and `sy` times as high; a round one stays
/// round and within the smaller of both.
fn scaled(c: &PlacedCutout, [sx, sy]: [f32; 2]) -> PlacedCutout {
    let shape = match c.shape {
        Cutout::Round { d } => Cutout::Round { d: d * sx.min(sy) },
        Cutout::Rect { w, h } => Cutout::Rect { w: w * sx, h: h * sy },
    };
    PlacedCutout { shape, offset: [c.offset[0] * sx, c.offset[1] * sy], ..*c }
}

/// The cutouts in the door in front of a device on the mounting plate: the front cutouts
/// of its part (typed, otherwise `Front cutout` of the technical data), none for most.
/// Not its door cutouts: those are its cutout when it is mounted in the door.
fn front_cutouts(part: &Part) -> Vec<PlacedCutout> {
    match &part.mounting_data.front_cutouts {
        typed if !typed.is_empty() => typed.clone(),
        _ => part.tech_value("Front cutout").and_then(crate::parts::parse_cutouts).unwrap_or_default(),
    }
}

/// Openings of a face: cutout items, one per door device on the door, the cutouts of
/// accessories and devices whose parts have one (`Cutout: 177 x 177`, fans, cable
/// glands), and in the door those of the devices on the mounting plate behind it whose
/// parts have a front cutout. Items that are not machined are left out ([`all_openings`]
/// has them).
pub fn openings(e: &Enclosure, prj: &Project, face: Face) -> Vec<Opening> {
    openings_of(e, &prj.parts, face, &|it| machined(prj, e, it, face))
}

/// The openings of all items of a face as [`openings`], also of those whose cutouts the
/// machine does not make.
pub fn all_openings(e: &Enclosure, parts: &[Part], face: Face) -> Vec<Opening> {
    openings_of(e, parts, face, &|_| true)
}

fn openings_of(e: &Enclosure, parts: &[Part], face: Face, of: &dyn Fn(&PanelItem) -> bool) -> Vec<Opening> {
    let mut v = Vec::new();
    // The sheet of a mounting plane: also what is cut into it from its other side.
    if let Some((back, w)) = back_of(e, face) {
        v.extend(openings_of(e, parts, back, of).into_iter().map(|o| {
            let center = p(w - o.center.x, o.center.y);
            o.mirrored(center)
        }));
    }
    for it in e.items.iter().filter(|i| i.face == face && of(i)) {
        if it.kind == ItemKind::Cutout {
            v.push(item_opening(it));
            continue;
        }
        if !matches!(it.kind, ItemKind::Device | ItemKind::Accessory) {
            continue;
        }
        let part = part_of(it, parts);
        let part = part.as_deref();
        let scale = accessory_scale(part, it);
        v.extend(item_cutouts(part, it).iter().map(|c| place_cutout(it, part, &scaled(c, scale))));
    }
    // An assembly has no door.
    if face == Face::Door && e.faces().contains(&Face::Door) {
        let (plate, door) = (e.face_offset(Face::Plate), e.face_offset(Face::Door));
        for it in e.items.iter().filter(|i| i.face == Face::Plate && i.kind == ItemKind::Device && of(i)) {
            let Some(part) = part_of(it, parts) else { continue };
            // Where the device is, seen in the door.
            let front = PanelItem { x: it.x + plate.x - door.x, y: it.y + plate.y - door.y, ..it.clone() };
            v.extend(front_cutouts(&part).iter().map(|c| place_cutout(&front, Some(&part), c)));
        }
    }
    v
}

// ---------------------------------------------------------------------- sheets

/// The sheets of an enclosure: its faces, a door of several leaves as one per leaf, and
/// the sheets of its mounting planes (their side 0, with what is on their other side).
pub fn sheets(e: &Enclosure) -> Vec<Sheet> {
    let leaves = e.door_leaves.len();
    Face::ALL
        .iter()
        .flat_map(|&face| {
            let n = if face == Face::Door && leaves > 1 { leaves } else { 0 };
            if n == 0 { vec![Sheet::from(face)] } else { (0..n).map(|i| Sheet { face, leaf: Some(i) }).collect() }
        })
        .chain(e.planes.iter().map(|pl| Sheet::from(Face::Plane(pl.id, 0))))
        .collect()
}

/// The sheet of a key of [`Sheet::key`] (also the face keys: `door` is the whole door).
pub fn sheet_from_key(e: &Enclosure, key: &str) -> Option<Sheet> {
    if let Some(face) = Face::from_key(key) {
        return Some(face.into());
    }
    if let Some(Face::Plane(id, _)) = crate::panel::plane_face_from_key(e, key) {
        return Some(Face::Plane(id, 0).into());
    }
    sheets(e).into_iter().find(|s| s.leaf.is_some() && s.key(e) == key)
}

/// The holes of a sheet ([`holes_on`]) in its own coordinates: a hole is on the leaf it
/// is drilled in, measured from the leaf's left edge.
pub fn sheet_holes(e: &Enclosure, prj: &Project, s: impl Into<Sheet>) -> Vec<Hole> {
    let s = s.into();
    holes_within(e, s, holes_on(e, prj, s.face))
}

/// Those of the holes of a face that are on sheet `s`, in its coordinates.
fn holes_within(e: &Enclosure, s: Sheet, all: Vec<Hole>) -> Vec<Hole> {
    let (x0, _, _) = s.area(e);
    let mut v: Vec<Hole> = all.into_iter().filter(|h| s.holds(e, h.pos.x)).collect();
    for h in &mut v {
        h.pos.x -= x0;
    }
    v
}

/// The openings of a sheet ([`openings`]) in its own coordinates, as [`sheet_holes`]. An
/// opening reaching over the joint between two leaves: a straight rectangle is cut on
/// each leaf as far as it reaches onto it; a round or turned one, a slot, a hexagon and an octagon stay on the leaf under
/// its middle, reaching over its edge ([`over_edge`]).
pub fn sheet_openings(e: &Enclosure, prj: &Project, s: impl Into<Sheet>) -> Vec<Opening> {
    let s = s.into();
    openings_within(e, s, openings(e, prj, s.face))
}

/// Those of the openings of a face that are on sheet `s`, in its coordinates.
fn openings_within(e: &Enclosure, s: Sheet, all: Vec<Opening>) -> Vec<Opening> {
    let Some((i, l)) = s.door_leaf(e) else { return all };
    let (a, z) = (l.x, l.x + l.w);
    let mut v = Vec::new();
    for mut o in all {
        let b = o.bounds();
        if b.max.x <= a + 0.01 || b.min.x >= z - 0.01 {
            continue;
        }
        let within = b.min.x >= a - 0.01 && b.max.x <= z + 0.01;
        let straight = !o.round && o.angle == 0.0 && o.shape == CutoutShape::Rect && o.radius < o.w.min(o.h) / 2.0 - 0.01;
        if !within && straight {
            let (left, right) = (b.min.x.max(a), b.max.x.min(z));
            o.center.x = (left + right) / 2.0;
            o.w = right - left;
            o.radius = o.radius.min(o.w / 2.0);
        } else if !within && doors::leaf_index(e, o.center.x) != i {
            continue;
        }
        o.center.x -= a;
        v.push(o);
    }
    v
}

/// The items of a sheet that the machine does not make as their maker says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unsure {
    /// Without drilling data: their holes are assumed in two corners, their cutout in the
    /// door by their kind or outline.
    pub assumed: Vec<u64>,
    /// Not machined, by their own switch or as their surface.
    pub left_out: Vec<u64>,
}

/// The items with a hole or cutout in a sheet that is assumed or left out.
pub fn unsure(e: &Enclosure, prj: &Project, s: impl Into<Sheet>) -> Unsure {
    let s = s.into();
    let parts = &prj.parts;
    let holes: HashSet<u64> = holes_within(e, s, fixing_points(e, prj, s.face)).iter().map(|h| h.item).collect();
    let cuts: HashSet<u64> = openings_within(e, s, all_openings(e, parts, s.face)).iter().map(|o| o.item).collect();
    let mut out = Unsure::default();
    for it in &e.items {
        let (drilled, cut) = (holes.contains(&it.id), cuts.contains(&it.id));
        if (drilled || cut) && !machined(prj, e, it, s.face) {
            out.left_out.push(it.id);
        } else if (drilled && holes_assumed(it, parts)) || (cut && cutout_assumed(it, parts)) {
            out.assumed.push(it.id);
        }
    }
    out
}

/// The holes of an item are those of [`DEVICE_HOLE_INSET`]: its part states none.
fn holes_assumed(it: &PanelItem, parts: &[Part]) -> bool {
    matches!(it.kind, ItemKind::Device | ItemKind::Accessory) && part_hole_places(it, parts).is_none()
}

/// The cutout of a device in the door is one [`door_cutouts`] assumes: neither its drilling
/// pattern nor its part states one.
fn cutout_assumed(it: &PanelItem, parts: &[Part]) -> bool {
    let part = part_of(it, parts);
    let part = part.as_deref();
    let pattern = part.and_then(|p| p.drilling_pattern(&it.pattern));
    it.kind == ItemKind::Device && it.face == Face::Door && pattern.is_none_or(|dp| dp.cutouts.is_empty()) && part.is_none_or(|p| p.cutouts(true).is_empty())
}

/// True if opening `o` of a sheet `width` mm wide reaches over its left or right edge:
/// a cutout that is no straight rectangle over the joint between two leaves of a door.
pub fn over_edge(o: &Opening, width: f32) -> bool {
    let b = o.bounds();
    b.min.x < -0.01 || b.max.x > width + 0.01
}

// ---------------------------------------------------------------------- drilling pattern

/// A kind of hole or cutout of a drilling pattern: its letter, size and how it is made.
#[derive(Clone, Debug, PartialEq)]
pub struct DrillKind {
    /// A, B, C, … in the order of the kinds on the face.
    pub label: String,
    /// The hole (`None` for a cutout).
    pub hole: Option<Hole>,
    /// The cutout (`None` for a hole).
    pub opening: Option<Opening>,
    pub count: usize,
}

impl DrillKind {
    /// Its size: `Ø4.2`, `Ø22.5`, `92 x 92`, `45 x 92 R2`.
    pub fn size(&self) -> String {
        match (&self.hole, &self.opening) {
            (Some(h), _) => format!("Ø{}", dim(h.diameter)),
            (_, Some(o)) => o.size_text(),
            _ => String::new(),
        }
    }

    /// The thread to cut or the screw it takes (`M5`, `(M5)`), empty for none.
    pub fn thread(&self) -> String {
        match &self.hole {
            Some(h) if !h.thread.is_empty() => h.thread.clone(),
            Some(h) if !h.thread_size.is_empty() => format!("({})", h.thread_size),
            _ => String::new(),
        }
    }

    /// How it is made, in the current language: the fastening of a hole (a hole of a
    /// plain diameter where a tapped one would be is only drilled: `Through hole`),
    /// `Cutout`.
    pub fn operation(&self) -> &'static str {
        match &self.hole {
            Some(h) if h.only_drilled() => tr("Through hole"),
            Some(h) => h.fastening.title(),
            None => tr("Cutout"),
        }
    }
}

/// A hole or cutout of a drilling pattern: the item it is for, its kind (index in
/// [`FaceDrilling::kinds`]), its place on the face (face coordinates, y down) and its
/// dimensions from the bottom left corner of the face (as the NC data, y up).
#[derive(Clone, Debug, PartialEq)]
pub struct DrillFeature {
    pub item: u64,
    pub kind: usize,
    pub pos: P,
    pub x: f32,
    pub y: f32,
    /// Its outline on the face (cutouts), empty for holes.
    pub outline: Vec<P>,
}

/// The drilling pattern of one sheet (a face or a leaf of the door): its size, the kinds
/// of holes and cutouts and every one of them, by kind, then from the bottom left.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceDrilling {
    pub face: Face,
    /// The leaf of a door of several leaves.
    pub leaf: Option<usize>,
    pub size: (f32, f32),
    pub kinds: Vec<DrillKind>,
    pub features: Vec<DrillFeature>,
}

/// A dimension in mm: whole millimetres without decimals, otherwise to a tenth.
pub fn dim(v: f32) -> String {
    let r = (v * 10.0).round() / 10.0;
    if (r - r.round()).abs() < 1e-3 {
        format!("{:.0}", r)
    } else {
        format!("{r:.1}")
    }
}

/// The letter of kind `i`: A … Z, then AA, AB, ….
fn kind_label(i: usize) -> String {
    let letter = |k: usize| char::from(b'A' + (k % 26) as u8);
    if i < 26 {
        letter(i).to_string()
    } else {
        format!("{}{}", letter(i / 26 - 1), letter(i))
    }
}

/// The drilling patterns of the faces of an enclosure that have holes or cutouts (the
/// mounting plate first): the holes of [`holes_on`] and the openings of [`openings`].
pub fn drilling(e: &Enclosure, prj: &Project) -> Vec<FaceDrilling> {
    let mut out = Vec::new();
    for sheet in sheets(e) {
        let (fw, fh) = sheet.size(e);
        let holes = sheet_holes(e, prj, sheet);
        let opens = sheet_openings(e, prj, sheet);
        if holes.is_empty() && opens.is_empty() {
            continue;
        }
        let mut kinds: Vec<DrillKind> = Vec::new();
        let mut features = Vec::new();
        let same_hole = |a: &Hole, b: &Hole| (a.diameter - b.diameter).abs() < 0.01 && a.thread == b.thread && a.thread_size == b.thread_size && a.fastening == b.fastening;
        let same_opening = |a: &Opening, b: &Opening| (a.round, a.shape, &a.points) == (b.round, b.shape, &b.points) && (a.w - b.w).abs() < 0.01 && (a.h - b.h).abs() < 0.01 && (a.radius - b.radius).abs() < 0.01 && (a.angle - b.angle).abs() < 0.01;
        for h in holes {
            let k = match kinds.iter().position(|k| k.hole.as_ref().is_some_and(|o| same_hole(o, &h))) {
                Some(k) => k,
                None => {
                    kinds.push(DrillKind { label: String::new(), hole: Some(h.clone()), opening: None, count: 0 });
                    kinds.len() - 1
                }
            };
            kinds[k].count += 1;
            features.push(DrillFeature { item: h.item, kind: k, pos: h.pos, x: h.pos.x, y: fh - h.pos.y, outline: Vec::new() });
        }
        for o in opens {
            let k = match kinds.iter().position(|k| k.opening.as_ref().is_some_and(|x| same_opening(x, &o))) {
                Some(k) => k,
                None => {
                    kinds.push(DrillKind { label: String::new(), hole: None, opening: Some(o.clone()), count: 0 });
                    kinds.len() - 1
                }
            };
            kinds[k].count += 1;
            features.push(DrillFeature { item: o.item, kind: k, pos: o.center, x: o.center.x, y: fh - o.center.y, outline: o.outline() });
        }
        for (i, k) in kinds.iter_mut().enumerate() {
            k.label = kind_label(i);
        }
        features.sort_by(|a, b| a.kind.cmp(&b.kind).then(a.y.total_cmp(&b.y)).then(a.x.total_cmp(&b.x)));
        out.push(FaceDrilling { face: sheet.face, leaf: sheet.leaf, size: (fw, fh), kinds, features });
    }
    out
}

// ---------------------------------------------------------------------- NC export

fn csv_num(v: f32) -> String {
    format!("{v:.1}")
}

/// Drilling and cutout list of a sheet (mounting plate, door or one of its leaves, wall)
/// for NC machines: coordinates from the bottom left corner, y up.
pub fn nc_csv(prj: &Project, enc: usize, sheet: impl Into<Sheet>) -> String {
    let sheet = sheet.into();
    let e = &prj.layout.enclosures[enc];
    let (_, fh) = sheet.size(e);
    let title = sheet.title(e);
    let name = |id: u64| e.item(id).map(|i| if i.kind == ItemKind::Device { i.tag.clone() } else { i.kind.title().to_string() }).or_else(|| crate::panel::plane(e, id).map(|pl| pl.name.clone())).unwrap_or_default();
    let mut out = String::from("Enclosure;Face;Item;Operation;X;Y;Diameter;Thread;Width;Height;Angle;Radius\n");
    for h in sheet_holes(e, prj, sheet) {
        let op = if h.only_drilled() { "Drill" } else { h.fastening.operation() };
        let thread = if h.fastening == Fastening::Tapped { &h.thread } else { &h.thread_size };
        let _ = writeln!(out, "{};{title};{};{op};{};{};{};{};;;;", e.name, name(h.item), csv_num(h.pos.x), csv_num(fh - h.pos.y), csv_num(h.diameter), thread);
    }
    for o in sheet_openings(e, prj, sheet) {
        let (op, dia) = match o.shape {
            _ if o.round => ("Cutout round", csv_num(o.w)),
            CutoutShape::Hexagon => ("Cutout hexagonal", String::new()),
            CutoutShape::Octagon => ("Cutout octagonal", String::new()),
            CutoutShape::Free => ("Cutout outline", String::new()),
            _ => ("Cutout rectangular", String::new()),
        };
        let (angle, radius) = (if o.angle != 0.0 { csv_num(o.angle) } else { String::new() }, if o.radius > 0.0 { csv_num(o.radius) } else { String::new() });
        let _ = writeln!(out, "{};{title};{};{op};{};{};{dia};;{};{};{angle};{radius}", e.name, name(o.item), csv_num(o.center.x), csv_num(fh - o.center.y), csv_num(o.w), csv_num(o.h));
    }
    out
}

// ---------------------------------------------------------------------- wire ends

/// Cross-section in mm² from texts like "1.5 mm²", "2,5" or "0.75mm2", of American
/// wire sizes too: "14 AWG", "AWG 2/0", "250 kcmil" (or MCM).
pub fn cross_section_mm2(s: &str) -> Option<f32> {
    let lower = s.trim().to_ascii_lowercase();
    if lower.contains("awg") {
        return awg(&lower).map(crate::parts::awg_mm2);
    }
    // The conductors of a cable before the cross-section of one: "5G1.5", "3x1.5 mm²", "2 x 35". Conductors of
    // different cross-sections ("3x120+70") have no single one.
    let digits = |s: &str| s.chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',').collect::<String>();
    let mut num = digits(&lower);
    let mut rest = lower[num.len()..].trim_start();
    if let Some(one) = rest.strip_prefix(['g', 'x', '×']) {
        num = digits(one.trim_start());
        rest = one.trim_start()[num.len()..].trim_start();
    }
    if rest.contains('+') || rest.starts_with(['g', 'x', '×']) {
        return None;
    }
    let v: f32 = num.replace(',', ".").parse().ok()?;
    let v = if lower.contains("kcmil") || lower.contains("mcm") { v * 0.506_707 } else { v };
    (v > 0.0).then_some(v)
}

/// The gauge of an American wire size in lower case ("14 awg", "awg14", "#14 awg"); `None` for another text.
pub(crate) fn awg(lower: &str) -> Option<f32> {
    let spaced = lower.replace("awg", " awg ");
    let words: Vec<&str> = spaced.split_whitespace().collect();
    let i = words.iter().position(|w| *w == "awg")?;
    let gauge = |w: &str| awg_gauge(w.trim_start_matches('#'));
    i.checked_sub(1).and_then(|j| gauge(words[j])).or_else(|| words.get(i + 1).and_then(|w| gauge(w)))
}

/// The number of an AWG gauge: "14" → 14, "1/0" → 0, "4/0" (or "0000") → -3.
fn awg_gauge(s: &str) -> Option<f32> {
    let g = match s.split_once('/') {
        Some((zeros, "0")) => 1.0 - zeros.parse::<f32>().ok()?,
        Some(_) => return None,
        None if s.len() > 1 && s.chars().all(|c| c == '0') => 1.0 - s.len() as f32,
        None => s.parse().ok()?,
    };
    (-3.0..=40.0).contains(&g).then_some(g)
}

/// Wire end ferrule of a colour code ([`FerruleCode`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ferrule {
    pub cross_section: f32,
    pub color: &'static str,
    /// Length of its metal sleeve = stripping length: `whole`, or what is left where it is
    /// shortened.
    pub length: f32,
    /// Length of its metal sleeve as sold.
    pub whole: f32,
    /// Part number of the ferrule of the size, of the length for an opening of unknown depth.
    pub part: &'static str,
    /// Part number of the twin ferrule of the size; empty where there is none.
    pub twin: &'static str,
}

const fn fer(cross_section: f32, color: &'static str, length: f32, part: &'static str, twin: &'static str) -> Ferrule {
    Ferrule { cross_section, color, length, whole: length, part, twin }
}

/// The ferrules of DIN 46228-4 (0.14 to 0.34 mm² not in the standard).
pub const FERRULES: [Ferrule; 15] = [
    fer(0.14, tr_const!("grey"), 8.0, "GEN.FER-0.14", ""),
    fer(0.25, tr_const!("yellow"), 8.0, "GEN.FER-0.25", ""),
    fer(0.34, tr_const!("turquoise"), 8.0, "GEN.FER-0.34", "GEN.FER2-0.34"),
    fer(0.5, tr_const!("white"), 8.0, "GEN.FER-0.5", "GEN.FER2-0.5"),
    fer(0.75, tr_const!("grey"), 8.0, "GEN.FER-0.75", "GEN.FER2-0.75"),
    fer(1.0, tr_const!("red"), 8.0, "GEN.FER-1.0", "GEN.FER2-1.0"),
    fer(1.5, tr_const!("black"), 8.0, "GEN.FER-1.5", "GEN.FER2-1.5"),
    fer(2.5, tr_const!("blue"), 8.0, "GEN.FER-2.5", "GEN.FER2-2.5"),
    fer(4.0, tr_const!("grey"), 10.0, "GEN.FER-4", "GEN.FER2-4"),
    fer(6.0, tr_const!("yellow"), 12.0, "GEN.FER-6", "GEN.FER2-6"),
    fer(10.0, tr_const!("red"), 12.0, "GEN.FER-10", "GEN.FER2-10"),
    fer(16.0, tr_const!("blue"), 12.0, "GEN.FER-16", "GEN.FER2-16"),
    fer(25.0, tr_const!("yellow"), 16.0, "GEN.FER-25", ""),
    fer(35.0, tr_const!("red"), 16.0, "GEN.FER-35", ""),
    fer(50.0, tr_const!("blue"), 20.0, "GEN.FER-50", ""),
];

/// The ferrules of the French colour code NF C 63-023.
pub const FRENCH_FERRULES: [Ferrule; 13] = [
    fer(0.34, tr_const!("green"), 8.0, "GEN.FERF-0.34", ""),
    fer(0.5, tr_const!("white"), 8.0, "GEN.FERF-0.5", "GEN.FER2F-0.5"),
    fer(0.75, tr_const!("blue"), 8.0, "GEN.FERF-0.75", "GEN.FER2F-0.75"),
    fer(1.0, tr_const!("red"), 8.0, "GEN.FERF-1.0", "GEN.FER2F-1.0"),
    fer(1.5, tr_const!("black"), 8.0, "GEN.FERF-1.5", "GEN.FER2F-1.5"),
    fer(2.5, tr_const!("grey"), 8.0, "GEN.FERF-2.5", "GEN.FER2F-2.5"),
    fer(4.0, tr_const!("orange"), 10.0, "GEN.FERF-4", "GEN.FER2F-4"),
    fer(6.0, tr_const!("green"), 12.0, "GEN.FERF-6", "GEN.FER2F-6"),
    fer(10.0, tr_const!("brown"), 12.0, "GEN.FERF-10", "GEN.FER2F-10"),
    fer(16.0, tr_const!("ivory"), 12.0, "GEN.FERF-16", "GEN.FER2F-16"),
    fer(25.0, tr_const!("black"), 16.0, "GEN.FERF-25", ""),
    fer(35.0, tr_const!("red"), 16.0, "GEN.FERF-35", ""),
    fer(50.0, tr_const!("blue"), 20.0, "GEN.FERF-50", ""),
];

/// The ferrules of the special colour series.
pub const SPECIAL_FERRULES: [Ferrule; 15] = [
    fer(0.14, tr_const!("grey"), 8.0, "GEN.FERS-0.14", ""),
    fer(0.25, tr_const!("light blue"), 8.0, "GEN.FERS-0.25", ""),
    fer(0.34, tr_const!("turquoise"), 8.0, "GEN.FERS-0.34", ""),
    fer(0.5, tr_const!("orange"), 8.0, "GEN.FERS-0.5", "GEN.FER2S-0.5"),
    fer(0.75, tr_const!("white"), 8.0, "GEN.FERS-0.75", "GEN.FER2S-0.75"),
    fer(1.0, tr_const!("yellow"), 8.0, "GEN.FERS-1.0", "GEN.FER2S-1.0"),
    fer(1.5, tr_const!("red"), 8.0, "GEN.FERS-1.5", "GEN.FER2S-1.5"),
    fer(2.5, tr_const!("blue"), 8.0, "GEN.FERS-2.5", "GEN.FER2S-2.5"),
    fer(4.0, tr_const!("grey"), 10.0, "GEN.FERS-4", "GEN.FER2S-4"),
    fer(6.0, tr_const!("black"), 12.0, "GEN.FERS-6", "GEN.FER2S-6"),
    fer(10.0, tr_const!("ivory"), 12.0, "GEN.FERS-10", "GEN.FER2S-10"),
    fer(16.0, tr_const!("green"), 12.0, "GEN.FERS-16", "GEN.FER2S-16"),
    fer(25.0, tr_const!("brown"), 16.0, "GEN.FERS-25", ""),
    fer(35.0, tr_const!("beige"), 16.0, "GEN.FERS-35", ""),
    fer(50.0, tr_const!("olive"), 20.0, "GEN.FERS-50", ""),
];

/// How much a wire may be larger than the nominal cross-section of its ferrule: AWG 18
/// (0.82 mm²) takes the ferrule of 0.75 mm², AWG 1/0 (53.5 mm²) the one of 50 mm².
const FERRULE_OVERSIZE: f32 = 1.1;

impl Ferrule {
    /// Colour of its plastic collar.
    pub fn rgb(&self) -> [u8; 3] {
        match self.color {
            "turquoise" => [64, 200, 200],
            "white" => [235, 235, 235],
            "grey" => [140, 140, 145],
            "red" => [210, 40, 40],
            "black" => [35, 35, 38],
            "blue" => [40, 90, 200],
            "light blue" => [120, 180, 230],
            "yellow" => [235, 200, 40],
            "orange" => [235, 130, 30],
            "green" => [40, 150, 60],
            "brown" => [120, 70, 35],
            "ivory" => [240, 232, 200],
            "beige" => [215, 195, 155],
            "olive" => [120, 125, 45],
            _ => [128, 128, 128],
        }
    }

    /// The lengths of metal sleeve it is sold in; a twin ferrule in one.
    pub fn lengths(&self, twin: bool) -> Vec<f32> {
        if twin { vec![self.whole] } else { crate::parts::ferrule_lengths(self.cross_section).iter().map(|l| *l as f32).collect() }
    }

    /// The length of ferrule for an opening `depth` mm deep (0: not known): the longest one
    /// that goes in, otherwise the shortest there is.
    pub fn fitting(&self, twin: bool, depth: f32) -> f32 {
        let (lengths, depth) = (self.lengths(twin), crate::parts::opening_depth(depth));
        lengths.iter().copied().filter(|l| *l <= depth + 0.05).reduce(f32::max).or_else(|| lengths.iter().copied().reduce(f32::min)).unwrap_or(self.whole)
    }

    /// It is shortened.
    pub fn cut(&self) -> bool {
        self.length < self.whole
    }

    /// Length of its plastic collar over the insulation (DIN 46228-4).
    pub fn collar(&self) -> f32 {
        if self.cross_section <= 4.0 { 6.0 } else if self.cross_section <= 6.0 { 8.0 } else if self.cross_section <= 16.0 { 10.0 } else { 12.0 }
    }
}

/// Insulation of a crimp terminal, coloured by the cross-sections it takes: red up to
/// 1 mm², blue 1.5 to 2.5 mm², yellow 4 to 6 mm²; uninsulated from 10 mm².
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Band {
    Red,
    Blue,
    Yellow,
    Uninsulated,
}

/// A crimped terminal (ring, fork, pin, flat plug or receptacle) for a cross-section.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crimp {
    pub kind: Termination,
    pub band: Band,
    pub cross_section: f32,
}

impl Crimp {
    /// The terminal of `kind` for `cross_section` (mm²); forks, flat plugs and
    /// receptacles only up to 6 mm².
    pub fn for_cross_section(kind: Termination, cross_section: f32) -> Option<Crimp> {
        let band = match cross_section {
            c if c <= 1.0 => Band::Red,
            c if c <= 2.5 => Band::Blue,
            c if c <= 6.0 => Band::Yellow,
            _ => Band::Uninsulated,
        };
        let fits = matches!(kind, Termination::Ring | Termination::Pin) || (matches!(kind, Termination::Fork | Termination::Blade | Termination::Receptacle) && band != Band::Uninsulated);
        fits.then_some(Crimp { kind, band, cross_section })
    }

    /// Colour of the insulation ("" uninsulated).
    pub fn color(&self) -> &'static str {
        match self.band {
            Band::Red => "red",
            Band::Blue => "blue",
            Band::Yellow => "yellow",
            Band::Uninsulated => "",
        }
    }

    pub fn rgb(&self) -> [u8; 3] {
        match self.band {
            Band::Red => [210, 40, 40],
            Band::Blue => [40, 90, 200],
            Band::Yellow => [235, 200, 40],
            Band::Uninsulated => SLEEVE_RGB,
        }
    }

    /// Generic part number: the kind and the colour, uninsulated ones the cross-section.
    pub fn part(&self) -> String {
        let kind = match (self.kind, self.band) {
            (Termination::Ring, Band::Uninsulated) => "LUG",
            (Termination::Ring, _) => "RING",
            (Termination::Fork, _) => "FORK",
            (Termination::Blade, _) => "TAB",
            (Termination::Receptacle, _) => "REC",
            _ => "PIN",
        };
        match self.band {
            Band::Red => format!("GEN.{kind}-R"),
            Band::Blue => format!("GEN.{kind}-B"),
            Band::Yellow => format!("GEN.{kind}-Y"),
            Band::Uninsulated => format!("GEN.{kind}-{}", self.cross_section),
        }
    }

    /// Length of the crimp barrel, mm.
    pub fn barrel(&self) -> f32 {
        match self.band {
            Band::Red => 5.0,
            Band::Blue => 6.0,
            Band::Yellow => 7.0,
            Band::Uninsulated => 8.0 + 2.0 * self.cross_section.sqrt(),
        }
    }

    /// Hole of a ring or fork terminal, mm: M4, M5, M6 or M8.
    pub fn hole(&self) -> f32 {
        match self.band {
            Band::Red | Band::Blue => 4.3,
            Band::Yellow => 5.3,
            Band::Uninsulated if self.cross_section <= 16.0 => 6.4,
            Band::Uninsulated => 8.4,
        }
    }
}

/// End treatment of a wire end: how it is terminated, its stripping length, the
/// ferrule or the crimped terminal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EndTreatment {
    pub kind: Termination,
    pub strip: f32,
    pub ferrule: Option<Ferrule>,
    pub crimp: Option<Crimp>,
    /// The twin ferrule is the one of the other wire ([`Twin::first`]): it is listed,
    /// counted and shown there.
    pub shared: bool,
}

/// The shape of an [`EndPiece`]: round along the wire, or flat (lying across the
/// direction it is seen from best, see [`EndPiece::mesh`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EndShape {
    Round,
    /// A plate (flat plug, receptacle).
    Flat { width: f32, thickness: f32 },
    /// The ring of a ring terminal round the connection point.
    Ring { outer: f32, hole: f32, thickness: f32 },
    /// The open ring of a fork terminal.
    Fork { width: f32, slot: f32, thickness: f32 },
}

/// A piece of a wire end as it is seen (3D view): length along the wire and diameter in
/// mm, colour and shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EndPiece {
    pub length: f32,
    pub diameter: f32,
    pub color: [u8; 3],
    pub shape: EndShape,
}

/// Tin-plated copper of a ferrule sleeve or a terminal.
pub const SLEEVE_RGB: [u8; 3] = [196, 198, 204];
/// Bare copper of a stripped conductor.
pub const COPPER_RGB: [u8; 3] = [196, 112, 52];

/// Diameter (mm) of the stranded conductor of a cross-section (mm²).
pub fn conductor_diameter(cross_section: f32) -> f32 {
    1.15 * 2.0 * (cross_section / std::f32::consts::PI).sqrt()
}

impl EndTreatment {
    /// Part number of the ferrule or terminal; empty for the bare conductor.
    pub fn part(&self) -> String {
        match (self.kind, self.ferrule, self.crimp) {
            (Termination::TwinFerrule, Some(f), _) => f.twin.to_string(),
            (_, Some(f), _) if f.whole == f.fitting(false, 0.0) => f.part.to_string(),
            (_, Some(f), _) => format!("{}-{}", f.part, f.whole),
            (_, _, Some(c)) => c.part(),
            _ => String::new(),
        }
    }

    /// What the end gets, translated: "Ferrule 1.5 mm² black", "Ring terminal red", …
    pub fn describe(&self) -> String {
        match (self.kind, self.ferrule, self.crimp) {
            (Termination::TwinFerrule, Some(f), _) if f.cut() => tr_fmt!("Twin ferrule {} mm² {}, {} mm, shortened to {} mm", f.cross_section, tr(f.color), f.whole, f.length),
            (_, Some(f), _) if f.cut() => tr_fmt!("Ferrule {} mm² {}, {} mm, shortened to {} mm", f.cross_section, tr(f.color), f.whole, f.length),
            (Termination::TwinFerrule, Some(f), _) => tr_fmt!("Twin ferrule {} mm² {}", f.cross_section, tr(f.color)),
            (_, Some(f), _) if f.whole != f.fitting(false, 0.0) => tr_fmt!("Ferrule {} mm² {}, {} mm", f.cross_section, tr(f.color), f.whole),
            (_, Some(f), _) => tr_fmt!("Ferrule {} mm² {}", f.cross_section, tr(f.color)),
            (_, _, Some(c)) if c.band == Band::Uninsulated => self.kind.title().to_string(),
            (_, _, Some(c)) => format!("{} {}", self.kind.title(), tr(c.color())),
            (Termination::Bare, ..) => self.kind.title().to_string(),
            _ => tr_fmt!("{}: none for this cross-section", self.kind.title()),
        }
    }

    /// With the ferrule for an opening `depth` mm deep (0: not known), or the length `chosen`
    /// for this end, shortened where that says so. The wire is stripped as long.
    fn for_opening(self, depth: f32, chosen: Option<&WireTermination>) -> EndTreatment {
        let Some(f) = self.ferrule else { return self };
        let twin = self.kind == Termination::TwinFerrule;
        let (sleeve, cut) = chosen.map_or((0.0, 0.0), |t| (t.sleeve, t.cut));
        let whole = if f.lengths(twin).contains(&sleeve) { sleeve } else { f.fitting(twin, depth) };
        let length = if cut > 0.0 { cut.min(whole) } else { whole };
        EndTreatment { strip: length, ferrule: Some(Ferrule { length, whole, ..f }), ..self }
    }

    /// How far the metal sleeve of the ferrule looks out of an opening `depth` mm deep
    /// (0: not known, [`crate::parts::opening_depth`]).
    pub fn looks_out(&self, depth: f32) -> f32 {
        self.ferrule.map_or(0.0, |f| (f.length - crate::parts::opening_depth(depth)).max(0.0))
    }

    /// It should have a ferrule or terminal but none fits its cross-section.
    pub fn missing(&self) -> bool {
        self.kind != Termination::Bare && self.ferrule.is_none() && self.crimp.is_none()
    }

    /// How far from its tip the end of a wire of `cross_section` (with the outer
    /// diameter `outer`) cannot bend: the ferrule with its collar, the terminal with its
    /// sleeve, the conductor inside the twin ferrule of the other wire ([`Self::pieces`]);
    /// nothing for a bare conductor. The wire runs straight that far out of its
    /// connection point.
    pub fn straight(&self, cross_section: &str, outer: f32) -> f32 {
        if self.ferrule.is_none() && self.crimp.is_none() {
            return 0.0;
        }
        self.pieces(cross_section, outer).iter().map(|p| p.length).sum()
    }

    /// How the end of a wire of `cross_section` (with the outer diameter `outer`) looks,
    /// from the tip inwards: the metal sleeve of a ferrule and its collar over the
    /// insulation, the ring, fork, pin or plate of a terminal and its insulated sleeve
    /// (its barrel when uninsulated), or the bare copper conductor as long as it is
    /// stripped.
    pub fn pieces(&self, cross_section: &str, outer: f32) -> Vec<EndPiece> {
        let core = conductor_diameter(cross_section_mm2(cross_section).unwrap_or(1.0)).min(outer * 0.8);
        let round = |length: f32, diameter: f32, color: [u8; 3]| EndPiece { length, diameter, color, shape: EndShape::Round };
        if self.shared {
            // Only its conductor, inside the twin ferrule of the other wire.
            return vec![round(self.strip, core, COPPER_RGB)];
        }
        if let Some(f) = self.ferrule {
            return match self.kind {
                Termination::TwinFerrule => vec![round(f.length, core * 1.5 + 0.3, SLEEVE_RGB), round(f.collar() * 1.4, outer * 1.7, f.rgb())],
                _ => vec![round(f.length, core + 0.3, SLEEVE_RGB), round(f.collar(), outer + 0.8, f.rgb())],
            };
        }
        let Some(c) = self.crimp else { return vec![round(self.strip, core, COPPER_RGB)] };
        let insulated = c.band != Band::Uninsulated;
        let thickness = if insulated { 0.8 } else { 1.5 };
        // The ring and the fork lie round the connection point at the tip.
        let eye = c.hole() * 1.9;
        let neck = 2.5;
        let tongue = match c.kind {
            Termination::Ring => EndPiece { length: eye / 2.0 + neck, diameter: eye, color: SLEEVE_RGB, shape: EndShape::Ring { outer: eye, hole: c.hole(), thickness } },
            Termination::Fork => EndPiece { length: eye / 2.0 + neck, diameter: eye, color: SLEEVE_RGB, shape: EndShape::Fork { width: eye, slot: c.hole(), thickness } },
            Termination::Blade => EndPiece { length: 8.0, diameter: 6.3, color: SLEEVE_RGB, shape: EndShape::Flat { width: 6.3, thickness: 0.8 } },
            Termination::Receptacle => EndPiece { length: 9.0, diameter: 7.4, color: SLEEVE_RGB, shape: EndShape::Flat { width: 7.4, thickness: 3.0 } },
            _ => {
                let pin = match c.band {
                    Band::Red | Band::Blue => 1.9,
                    Band::Yellow => 2.8,
                    Band::Uninsulated => core * 0.8,
                };
                round(if insulated { 10.0 } else { 16.0 }, pin, SLEEVE_RGB)
            }
        };
        let sleeve = if insulated { round(c.barrel() + 3.0, outer + 1.6, c.rgb()) } else { round(c.barrel(), core + 1.6, SLEEVE_RGB) };
        vec![tongue, sleeve]
    }
}

impl EndPiece {
    /// Triangles of a flat piece (none for a round one) with its tip at `tip`, running
    /// along `dir` (a unit vector, into the wire) and lying flat across `up` (a unit
    /// vector square to `dir`): the ring and the fork round the tip, a plate from it.
    pub fn mesh(&self, tip: V3, dir: V3, up: V3) -> Vec<Tri> {
        let side = cross(dir, up);
        let at = |along: f32, across: f32| add(add(tip, scale(dir, along)), scale(side, across));
        // A plate from `from` to `to` along the wire, `width` wide, round `across`.
        let plate = |from: f32, to: f32, across: f32, width: f32, thickness: f32| slab(at(from, across), at(to, across), side, width / 2.0, up, thickness / 2.0);
        match self.shape {
            EndShape::Round => Vec::new(),
            EndShape::Flat { width, thickness } => plate(0.0, self.length, 0.0, width, thickness),
            EndShape::Ring { outer, hole, thickness } => {
                let mut v = annulus(tip, dir, side, up, outer / 2.0, hole / 2.0, thickness / 2.0, 0.0, std::f32::consts::TAU);
                v.extend(plate(outer * 0.3, self.length, 0.0, outer * 0.45, thickness));
                v
            }
            EndShape::Fork { width, slot, thickness } => {
                // The closed half towards the wire, the prongs open away from it.
                let (r, prong) = (width / 2.0, (width - slot) / 2.0);
                let half = std::f32::consts::PI;
                let mut v = annulus(tip, dir, side, up, r, slot / 2.0, thickness / 2.0, -half / 2.0, half / 2.0);
                for s in [-1.0, 1.0] {
                    v.extend(plate(-r, 0.0, s * (slot / 2.0 + prong / 2.0), prong, thickness));
                }
                v.extend(plate(r * 0.6, self.length, 0.0, width * 0.45, thickness));
                v
            }
        }
    }
}

/// Two triangles of a quad, wound to face `out`.
fn quad(q: [V3; 4], out: V3) -> [Tri; 2] {
    let n = cross(sub(q[1], q[0]), sub(q[2], q[0]));
    if dot(n, out) >= 0.0 {
        [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]
    } else {
        [[q[0], q[2], q[1]], [q[0], q[3], q[2]]]
    }
}

/// A box from `a` to `b`, `half_w` to both sides along `side` and `half_t` along `up`.
fn slab(a: V3, b: V3, side: V3, half_w: f32, up: V3, half_t: f32) -> Vec<Tri> {
    let c = |p: V3, s: f32, u: f32| add(add(p, scale(side, s * half_w)), scale(up, u * half_t));
    let dir = norm(sub(b, a));
    let faces = [
        ([c(a, -1.0, 1.0), c(b, -1.0, 1.0), c(b, 1.0, 1.0), c(a, 1.0, 1.0)], up),
        ([c(a, -1.0, -1.0), c(b, -1.0, -1.0), c(b, 1.0, -1.0), c(a, 1.0, -1.0)], scale(up, -1.0)),
        ([c(a, 1.0, -1.0), c(b, 1.0, -1.0), c(b, 1.0, 1.0), c(a, 1.0, 1.0)], side),
        ([c(a, -1.0, -1.0), c(b, -1.0, -1.0), c(b, -1.0, 1.0), c(a, -1.0, 1.0)], scale(side, -1.0)),
        ([c(a, -1.0, -1.0), c(a, 1.0, -1.0), c(a, 1.0, 1.0), c(a, -1.0, 1.0)], scale(dir, -1.0)),
        ([c(b, -1.0, -1.0), c(b, 1.0, -1.0), c(b, 1.0, 1.0), c(b, -1.0, 1.0)], dir),
    ];
    faces.into_iter().flat_map(|(q, out)| quad(q, out)).collect()
}

/// A flat ring round `centre` (in the plane of `dir` and `side`, `half_t` thick along
/// `up`) from the angle `from` to `to`, measured from `dir` towards `side`.
#[allow(clippy::too_many_arguments)]
fn annulus(centre: V3, dir: V3, side: V3, up: V3, outer: f32, inner: f32, half_t: f32, from: f32, to: f32) -> Vec<Tri> {
    const STEPS: usize = 16;
    let radial = |a: f32| add(scale(dir, a.cos()), scale(side, a.sin()));
    let at = |a: f32, r: f32, u: f32| add(add(centre, scale(radial(a), r)), scale(up, u * half_t));
    let mut v = Vec::new();
    for k in 0..STEPS {
        let (a0, a1) = (from + (to - from) * k as f32 / STEPS as f32, from + (to - from) * (k + 1) as f32 / STEPS as f32);
        let mid = (a0 + a1) / 2.0;
        for u in [1.0, -1.0] {
            v.extend(quad([at(a0, inner, u), at(a0, outer, u), at(a1, outer, u), at(a1, inner, u)], scale(up, u)));
        }
        v.extend(quad([at(a0, outer, -1.0), at(a1, outer, -1.0), at(a1, outer, 1.0), at(a0, outer, 1.0)], radial(mid)));
        v.extend(quad([at(a0, inner, -1.0), at(a1, inner, -1.0), at(a1, inner, 1.0), at(a0, inner, 1.0)], scale(radial(mid), -1.0)));
    }
    v
}

/// End treatment for a wire cross-section (None if it is unknown): a ferrule of the
/// colour code `code` where the wire ends get them (`ferrules`), otherwise the bare
/// conductor.
pub fn end_treatment(cross_section: &str, ferrules: bool, code: FerruleCode) -> Option<EndTreatment> {
    treatment(cross_section, if ferrules { Termination::Ferrule } else { Termination::Bare }, code)
}

/// End treatment of a wire of `cross_section` terminated as `kind` with the ferrules of
/// the colour code `code` (None for an unknown cross-section); a cross-section without
/// such a ferrule or terminal is stripped bare and has none ([`EndTreatment::missing`]).
pub fn treatment(cross_section: &str, kind: Termination, code: FerruleCode) -> Option<EndTreatment> {
    let cs = cross_section_mm2(cross_section)?;
    let bare = EndTreatment { kind: Termination::Bare, strip: if cs <= 2.5 { 8.0 } else if cs <= 6.0 { 10.0 } else { 12.0 }, ferrule: None, crimp: None, shared: false };
    Some(match kind {
        Termination::Bare => bare,
        Termination::Ferrule | Termination::TwinFerrule => match code.ferrule_for(cs, kind == Termination::TwinFerrule) {
            Some(f) => EndTreatment { kind, strip: f.length, ferrule: Some(f), crimp: None, shared: false },
            None => EndTreatment { kind, ..bare },
        },
        _ => {
            let crimp = Crimp::for_cross_section(kind, cs);
            EndTreatment { kind, strip: crimp.map(|c| c.barrel() + 1.0).unwrap_or(bare.strip), ferrule: None, crimp, shared: false }
        }
    })
}

/// The termination chosen for the end `at` of the wire from `at` to `to`: for that
/// wire, for every wire at `at`, at the terminal of a point such as `-X1:3:a`, or at its device.
pub fn termination_of(prj: &Project, at: &str, to: &str) -> Option<Termination> {
    chosen_for(prj, at, to).map(|t| t.kind)
}

fn chosen_for<'a>(prj: &'a Project, at: &str, to: &str) -> Option<&'a WireTermination> {
    let chosen = &prj.layout.terminations;
    chosen
        .iter()
        .find(|t| t.at == at && !t.to.is_empty() && t.to == to)
        .or_else(|| chosen.iter().find(|t| t.at == at && t.to.is_empty()))
        .or_else(|| {
            let mut wider = std::iter::successors(at.rsplit_once(':'), |(d, _)| d.rsplit_once(':')).map(|(d, _)| d);
            wider.find_map(|d| chosen.iter().find(|t| t.at == d && t.to.is_empty()))
        })
}

/// Chooses the termination of the wire ends at `at` (a connection point or a device),
/// only of the wire to `to` where it is given; `None` goes back to the layout setting.
pub fn set_termination(prj: &mut Project, at: &str, to: &str, kind: Option<Termination>) {
    let (at, to) = (at.trim(), to.trim());
    prj.layout.terminations.retain(|t| !(t.at == at && t.to == to));
    if let Some(kind) = kind {
        prj.layout.terminations.push(WireTermination { at: at.into(), to: to.into(), kind, sleeve: 0.0, cut: 0.0 });
    }
}

/// Chooses the length of the ferrule at the end `at` of the wire of `cross_section` to `to`,
/// for both wires of a twin ferrule: `sleeve` mm of metal as sold (0: the one that fits the
/// opening), shortened to `cut` mm (0: whole).
pub fn set_sleeve(prj: &mut Project, ends: &Ends, at: &str, to: &str, cross_section: &str, sleeve: f32, cut: f32) -> Result<(), String> {
    let kind = ends.kind(prj, at, to);
    let twin = kind == Termination::TwinFerrule;
    let Some(now) = ends.end(prj, at, to, cross_section).and_then(|e| e.ferrule) else {
        return Err(tr_fmt!("{} has no ferrule", at));
    };
    let lengths = now.lengths(twin);
    if sleeve != 0.0 && !lengths.contains(&sleeve) {
        let there = lengths.iter().map(f32::to_string).collect::<Vec<_>>().join(", ");
        return Err(tr_fmt!("No ferrule of {} mm for {} mm²; there are: {}", sleeve, now.cross_section, there));
    }
    if !cut.is_finite() || (cut != 0.0 && cut < SHORTEST_SLEEVE) {
        return Err(tr_fmt!("A ferrule keeps at least {} mm of its sleeve", SHORTEST_SLEEVE));
    }
    // What is shortened is a ferrule of a certain length.
    let whole = if sleeve > 0.0 { sleeve } else { now.fitting(twin, ends.depth(at)) };
    let cut = if cut < whole { cut } else { 0.0 };
    let sleeve = if cut > 0.0 { whole } else { sleeve };
    let other = ends.twin(prj, at, to).filter(|_| twin);
    for to in [Some(to.to_string()), other.map(|t| t.with)].into_iter().flatten() {
        set_termination(prj, at, &to, None);
        if sleeve > 0.0 || ends.kind(prj, at, &to) != kind {
            prj.layout.terminations.push(WireTermination { at: at.into(), to: to.into(), kind, sleeve, cut });
        }
    }
    Ok(())
}

/// The least of its metal sleeve a shortened ferrule keeps, mm.
pub const SHORTEST_SLEEVE: f32 = 3.0;

/// A twin ferrule the wire end shares with another wire at its connection point
/// ([`Ends::twin`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Twin {
    /// The far end of the other wire.
    pub with: String,
    /// Cross-section of the other wire.
    pub cross_section: String,
    /// This end carries the ferrule (it is listed, counted and shown here); the other
    /// one shares it.
    pub first: bool,
}

/// The wires ending at each connection point, to tell which of them share a twin
/// ferrule: the termination of a wire end with all it depends on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ends {
    /// Connection point → (far end, cross-section) of each wire ending there.
    at: HashMap<String, Vec<(String, String)>>,
    /// The clamps of the connection points where their parts tell something about them ([`crate::panel::clamps`]).
    clamps: HashMap<String, crate::panel::Clamp>,
}

impl Ends {
    /// The ends of the wires (from, to, cross-section).
    pub fn of(wires: impl IntoIterator<Item = (String, String, String)>) -> Ends {
        let mut at: HashMap<String, Vec<(String, String)>> = HashMap::new();
        for (from, to, cs) in wires {
            if from == to {
                continue;
            }
            at.entry(from.clone()).or_default().push((to.clone(), cs.clone()));
            at.entry(to).or_default().push((from, cs));
        }
        for v in at.values_mut() {
            v.sort_by(|a, b| natural_cmp(&a.0, &b.0));
        }
        Ends { at, clamps: HashMap::new() }
    }

    /// The ends of the connections of a project, cable cores included.
    pub fn new(prj: &Project, conns: &[crate::netlist::Connection]) -> Ends {
        let ends = Ends::of(conns.iter().filter(|c| c.joint.is_empty()).map(|c| (crate::netlist::pin_designation(prj, c.a), crate::netlist::pin_designation(prj, c.b), c.cross_section.clone())));
        ends.with_clamps(crate::panel::clamps(prj, conns))
    }

    /// These ends with the clamps of their connection points ([`crate::panel::clamps`]).
    pub fn with_clamps(self, clamps: HashMap<String, crate::panel::Clamp>) -> Ends {
        Ends { clamps, ..self }
    }

    /// What is known of the clamp of the connection point `at`.
    pub fn clamp(&self, at: &str) -> crate::panel::Clamp {
        self.clamps.get(at).copied().unwrap_or_default()
    }

    /// Depth of the opening of the connection point `at`, mm (0: not known): where its part only tells how far a
    /// conductor is stripped for it, that goes in.
    pub fn depth(&self, at: &str) -> f32 {
        let clamp = self.clamp(at);
        if clamp.depth > 0.0 { clamp.depth } else { clamp.strip }
    }

    /// The far ends and cross-sections of the wires at the connection point `at`.
    pub fn wires_at(&self, at: &str) -> &[(String, String)] {
        self.at.get(at).map_or(&[], Vec::as_slice)
    }

    /// The connection points with wires, in no particular order.
    pub fn points(&self) -> impl Iterator<Item = &str> {
        self.at.keys().map(String::as_str)
    }

    /// Termination of the end `at` of the wire to `to` if it had none chosen for this
    /// wire: as chosen for the connection point or its device, otherwise a twin ferrule
    /// where the layout sets them and exactly two wires end at `at` (the other one
    /// without a choice), otherwise ferrules or the bare conductor as the layout sets.
    pub fn default_kind(&self, prj: &Project, at: &str, to: &str) -> Termination {
        if let Some(kind) = termination_of(prj, at, "") {
            return kind;
        }
        let wires = self.wires_at(at);
        if !prj.layout.ferrules {
            Termination::Bare
        } else if prj.layout.twin_ferrules && wires.len() == 2 && wires.iter().filter(|(o, _)| o != to).all(|(o, _)| termination_of(prj, at, o).is_none()) {
            Termination::TwinFerrule
        } else {
            Termination::Ferrule
        }
    }

    /// Termination of the end `at` of the wire to `to`: as chosen
    /// ([`termination_of`]), otherwise [`Ends::default_kind`].
    pub fn kind(&self, prj: &Project, at: &str, to: &str) -> Termination {
        termination_of(prj, at, to).unwrap_or_else(|| self.default_kind(prj, at, to))
    }

    /// The other wire sharing the twin ferrule of the end `at` of the wire to `to`: the
    /// wire ends at `at` with twin ferrules pair up in the order of their far ends.
    pub fn twin(&self, prj: &Project, at: &str, to: &str) -> Option<Twin> {
        let twins: Vec<&(String, String)> = self.wires_at(at).iter().filter(|(o, _)| self.kind(prj, at, o) == Termination::TwinFerrule).collect();
        let i = twins.iter().position(|(o, _)| o == to)?;
        let (with, cross_section) = twins.get(i ^ 1)?;
        Some(Twin { with: with.clone(), cross_section: cross_section.clone(), first: i % 2 == 0 })
    }

    /// End treatment of the end `at` of the wire of `cross_section` to `to`; a shared
    /// twin ferrule is the one for the larger of the two cross-sections.
    pub fn end(&self, prj: &Project, at: &str, to: &str, cross_section: &str) -> Option<EndTreatment> {
        let kind = self.kind(prj, at, to);
        let twin = if kind == Termination::TwinFerrule { self.twin(prj, at, to) } else { None };
        let code = prj.layout.ferrule_code;
        let clamp = self.clamp(at).strip;
        let fitted = |e: EndTreatment| {
            // A bare conductor is stripped as its clamp wants it, a ferrule or terminal says it itself.
            if clamp > 0.0 && e.kind == Termination::Bare {
                return EndTreatment { strip: clamp, ..e };
            }
            e.for_opening(self.depth(at), chosen_for(prj, at, to))
        };
        let Some(t) = twin else { return treatment(cross_section, kind, code).map(fitted) };
        let mm2 = |cs: &str| cross_section_mm2(cs).unwrap_or(0.0);
        let larger = if mm2(&t.cross_section) > mm2(cross_section) { t.cross_section.as_str() } else { cross_section };
        treatment(larger, kind, code).map(|e| EndTreatment { shared: !t.first, ..fitted(e) })
    }
}

/// Chooses the termination of the end `at` of the wire to `to` (`to` empty: of all
/// wires at `at`, see [`set_termination`]). A twin ferrule chosen for one wire is
/// chosen for the other wire at `at` too, where there is exactly one; choosing
/// something else for a wire with a twin ferrule takes it from the other one as well.
pub fn choose_termination(prj: &mut Project, ends: &Ends, at: &str, to: &str, kind: Option<Termination>) {
    let (at, to) = (at.trim(), to.trim());
    if !to.is_empty() {
        let others: Vec<String> = ends.wires_at(at).iter().filter(|(o, _)| o != to).map(|(o, _)| o.clone()).collect();
        let was_twin = ends.kind(prj, at, to) == Termination::TwinFerrule;
        if let [other] = others.as_slice() {
            if kind == Some(Termination::TwinFerrule) {
                set_termination(prj, at, other, kind);
            } else if was_twin && termination_of(prj, at, other) == Some(Termination::TwinFerrule) {
                set_termination(prj, at, other, None);
            }
        }
    }
    set_termination(prj, at, to, kind);
}

/// The wires and the twin ferrules counted elsewhere already ([`crate::harness::material`]).
#[derive(Default)]
pub struct Taken {
    /// How many wires between two connection points, the smaller one first.
    wires: HashMap<(String, String), usize>,
    /// (connection point, far ends of both wires).
    twins: HashSet<(String, String, String)>,
}

impl Taken {
    pub fn wire(&mut self, from: &str, to: &str) {
        *self.wires.entry(Self::pair(from, to)).or_default() += 1;
    }

    fn pair(a: &str, b: &str) -> (String, String) {
        (a.min(b).to_string(), a.max(b).to_string())
    }

    /// Notes the twin ferrule of the end `at` of the wire to `to`; whether it was not noted yet (or has no other wire).
    pub fn twin(&mut self, prj: &Project, ends: &Ends, at: &str, to: &str) -> bool {
        let Some(tw) = ends.twin(prj, at, to) else { return true };
        let (a, b) = if natural_cmp(to, &tw.with).is_le() { (to.to_string(), tw.with) } else { (tw.with, to.to_string()) };
        self.twins.insert((at.to_string(), a, b))
    }
}

/// Ferrules and terminals needed for the routed wires of the panel: (part, count); a
/// twin ferrule is counted once for its two wires.
pub fn terminal_material(prj: &Project, ends: &Ends, wiring: &[crate::panel::RoutedWire]) -> Vec<(String, usize)> {
    terminal_material_beside(prj, ends, wiring, Taken::default())
}

/// [`terminal_material`] of the wires not in `taken`.
pub fn terminal_material_beside(prj: &Project, ends: &Ends, wiring: &[crate::panel::RoutedWire], mut taken: Taken) -> Vec<(String, usize)> {
    let mut parts: Vec<(String, usize)> = Vec::new();
    for w in wiring {
        if !taken.wires.is_empty() {
            if let Some(n) = taken.wires.get_mut(&Taken::pair(&w.from, &w.to)).filter(|n| **n > 0) {
                *n -= 1;
                continue;
            }
        }
        for (at, to) in [(&w.from, &w.to), (&w.to, &w.from)] {
            let Some(t) = ends.end(prj, at, to, &w.cross_section) else { continue };
            let part = t.part();
            if part.is_empty() || (t.kind == Termination::TwinFerrule && !taken.twin(prj, ends, at, to)) {
                continue;
            }
            match parts.iter_mut().find(|x| x.0 == part) {
                Some(x) => x.1 += 1,
                None => parts.push((part, 1)),
            }
        }
    }
    parts
}

/// Behaviour of [`Sheet`] that needs more than the model.
pub trait SheetExt {
    /// The leaf of the door of enclosure `e` this sheet is.
    fn door_leaf(self, e: &Enclosure) -> Option<(usize, DoorLeaf)>;

    /// Its key in file names and parameters: the face's, `door_left` and `door_right` for
    /// the leaves of a double door, `door_1`, `door_2`, … for more leaves.
    fn key(self, e: &Enclosure) -> String;

    /// Its name in the current language.
    fn title(self, e: &Enclosure) -> String;

    /// The name of the mounting plane this sheet is.
    fn plane_name(self, e: &Enclosure) -> Option<String>;

    /// Its name over a drawing of its holes: the door and its leaves seen from the front.
    fn front_title(self, e: &Enclosure) -> String;

    /// True for the sheet `x` (face coordinates) is on.
    fn holds(self, e: &Enclosure, x: f32) -> bool;

    /// Where the sheet is across its face, and its size.
    fn area(self, e: &Enclosure) -> (f32, f32, f32);

    /// Its size (mm).
    fn size(self, e: &Enclosure) -> (f32, f32);
}

impl SheetExt for Sheet {
    fn door_leaf(self, e: &Enclosure) -> Option<(usize, DoorLeaf)> {
        let i = self.leaf.filter(|_| self.face == Face::Door)?;
        doors::leaves(e).get(i).map(|l| (i, *l))
    }

    fn key(self, e: &Enclosure) -> String {
        match self.door_leaf(e) {
            Some((i, _)) if doors::leaves(e).len() == 2 => if i == 0 { "door_left".into() } else { "door_right".into() },
            Some((i, _)) => format!("door_{}", i + 1),
            // The sheet of a mounting plane: `plane1`.
            None if matches!(self.face, Face::Plane(..)) => e.face_key(Face::Plane(self.plane().unwrap_or(0), 0)).trim_end_matches('a').into(),
            None => self.face.key().into(),
        }
    }

    fn title(self, e: &Enclosure) -> String {
        match self.door_leaf(e) {
            Some((i, _)) if doors::leaves(e).len() == 2 => if i == 0 { tr("Left door leaf").into() } else { tr("Right door leaf").into() },
            Some((i, _)) => tr_fmt!("Door leaf {}", i + 1),
            None => self.plane_name(e).unwrap_or_else(|| self.face.title().into()),
        }
    }

    fn plane_name(self, e: &Enclosure) -> Option<String> {
        crate::panel::plane_of(e, self.face).map(|pl| pl.name.clone())
    }

    fn front_title(self, e: &Enclosure) -> String {
        match self.door_leaf(e) {
            Some((i, _)) if doors::leaves(e).len() == 2 => if i == 0 { tr("Left door leaf (front view)").into() } else { tr("Right door leaf (front view)").into() },
            Some((i, _)) => tr_fmt!("Door leaf {} (front view)", i + 1),
            None if self.face == Face::Door => tr("Door (front view)").into(),
            None if matches!(self.face, Face::Plane(..)) => e.face_title(self.face),
            None => self.face.title().into(),
        }
    }

    fn holds(self, e: &Enclosure, x: f32) -> bool {
        self.door_leaf(e).is_none_or(|(i, _)| doors::leaf_index(e, x) == i)
    }

    fn area(self, e: &Enclosure) -> (f32, f32, f32) {
        let (fw, fh) = e.face_size(self.face);
        match self.door_leaf(e) {
            Some((_, l)) => (l.x, l.w, fh),
            None => (0.0, fw, fh),
        }
    }

    fn size(self, e: &Enclosure) -> (f32, f32) {
        let (_, w, h) = self.area(e);
        (w, h)
    }
}

/// Behaviour of [`FerruleCode`] that needs more than the model.
pub trait FerruleCodeExt {
    /// Its ferrules, smallest first.
    fn ferrules(self) -> &'static [Ferrule];

    /// The ferrule of a wire of `cross_section` mm²: the smallest that takes it, metric
    /// and AWG wires alike ([`FERRULE_OVERSIZE`]); a twin ferrule only of a size there
    /// are twin ferrules of. None for a wire larger than the largest one.
    fn ferrule_for(self, cross_section: f32, twin: bool) -> Option<Ferrule>;

    /// The colour code and ferrule of a part number (single or twin ferrule).
    fn of_part(part: &str) -> Option<(FerruleCode, Ferrule)>;
}

impl FerruleCodeExt for FerruleCode {
    fn ferrules(self) -> &'static [Ferrule] {
        match self {
            FerruleCode::Din => &FERRULES,
            FerruleCode::French => &FRENCH_FERRULES,
            FerruleCode::Special => &SPECIAL_FERRULES,
        }
    }

    fn ferrule_for(self, cross_section: f32, twin: bool) -> Option<Ferrule> {
        self.ferrules().iter().find(|f| cross_section <= f.cross_section * FERRULE_OVERSIZE + 1e-4).filter(|f| !twin || !f.twin.is_empty()).copied()
    }

    fn of_part(part: &str) -> Option<(FerruleCode, Ferrule)> {
        FerruleCode::ALL.into_iter().find_map(|c| c.ferrules().iter().find_map(|f| {
            if f.part == part || f.twin == part {
                return Some((c, *f));
            }
            let length: f32 = part.strip_prefix(f.part)?.strip_prefix('-')?.parse().ok()?;
            f.lengths(false).contains(&length).then_some((c, Ferrule { length, whole: length, ..*f }))
        }))
    }
}
