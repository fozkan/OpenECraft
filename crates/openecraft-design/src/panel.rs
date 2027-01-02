//! Panel layout (in the spirit of EPLAN Pro Panel): enclosures with a mounting
//! plate, mounting rails, cable ducts and devices placed with their real dimensions
//! from the parts data, collision checks and virtual wiring through the duct network.
//!
//! Coordinates on the mounting plate are millimetres, origin at the top left corner
//! of the plate, x to the right, y downwards (like schematic pages). `z` is the height
//! above the plate surface. Items on the door (door devices, door cutouts) use the
//! door's front view: origin at the top left corner of the enclosure front, `z` is the
//! distance behind the door. Items on the walls (sides, rear, roof, bottom) use the
//! wall seen from the outside, `z` is the distance from the wall's inside surface
//! into the enclosure (negative: sticking out).

use crate::panel::fastening::FasteningExt;
use openecraft_i18n::{tr, tr_fmt};
use crate::geom::{p, P, R};
use crate::model::Project;
use crate::harness::routes::{Bundled, Routes};
use crate::netlist::Connection;
use crate::parts::vec3::{box_triangles, surfaces_intersect, Tri, V3};
use crate::parts::{Exit, FnKind};
use std::collections::{BTreeSet, HashMap, HashSet};

pub mod assembly;
pub mod buildings;
pub mod copper;
pub mod busbars;
pub mod doors;
pub mod clipboard;
pub mod checks;
pub mod drives;
pub mod fastening;
pub mod fill;
pub mod lineup;
pub mod macros;
mod manufacturing;
pub mod mounting;
pub mod placement;
pub mod earthing;
pub mod fit;
pub mod floorplan;
pub mod lightning;
pub mod modules;
pub mod network;
pub mod order;
pub mod constraints;
pub mod dimensions;
pub mod pairs;
pub mod partners;
pub mod part_points;
pub mod placing;
pub mod poses;
pub mod planes;
pub mod plot;
pub mod points;
pub mod rack;
pub mod route_rules;
pub mod crossings;
pub mod separation;
pub mod shorten;
pub mod similar;
pub mod roofs;
pub mod solar;
pub mod rooms;
pub mod row;
pub mod stairs;
pub mod system;
pub mod thermal;
pub mod types;
pub mod weight;
pub use assembly::{assembly, mounted, Assembly, Piece};
pub use clipboard::{copy_items, paste_items, PanelClip};
pub use manufacturing::drilling_problems;
pub use mounting::{can_mount, carry_mounts, mounted_items, mounting_height, remove_items, support};
pub use checks::{box_gap, class_collisions, class_title, clearances, data_number, device_class, device_kinds, floor_height, heights, item_class, item_clearances, item_name, validate, CheckKind, ClassRule, Clearances, Finding, PanelRules, CLASSES};
pub use drives::{drives, Drive, DriveKind, DRIVE, DRIVEN_BY};
pub use fastening::{fastening_material, Fastening};
pub use fill::{duct_capacity, duct_fill, duct_fill_of, duct_runs, DuctRuns, duct_inside, duct_lanes, duct_lanes_in_layers, duct_lanes_in_order, wire_area, DuctContent, DuctFill, DuctLoads, LANE_GAP, OVERFILL_COST};
pub use lineup::{add_facing_cutout, add_passage, bay_left_of, bay_right_of, ensure_id, has_place, lineup_of, lineups, neighbours, next_passage_place, passages, positions, route_across, set_site, site_poses, unbay, Leg, Passage, SitePlace, SitePose, LINEUP_GAP, PASSAGE_DIAMETER};
pub use macros::{all_macros, builtin_macros, changed_with_placements, group_members, insert_macro, macro_from_items, placements, remove_macro, save_macro, update_placements, ItemGroup, PanelMacro};
pub use placement::{align, apply_anchors, apply_one_anchor, arrange_on_rail, capture_anchors, distribute, pattern_copy, Align, AlignTo, Anchor};
pub use crossings::Crosser;
pub use network::{Carried, Drawn, Network, Networks, PREFERRED};
pub use route_rules::{Ruled, RuledWire, WireRules};
pub use planes::{base_at, drag_plane, plane_over, plane_at, plane_grips, PlaneGrip, swing_blockers, add_plane, default_plane, find_plane, normalize_plane, plane, plane_face_from_key, plane_face_key, plane_face_title, plane_faces, plane_normal, plane_of, remove_plane, sheet_box, standoff_boxes, standoff_part, standoff_points, MountingPlane, PlaneKind, PLANE_BASES};
pub use points::{clamps, device_points, has_clamps, nearest_exit, nozzles, point_of, Clamp, PlacedPoint};
pub use rack::{is_rack, mount_in_rack, mount_in_rack_on, rack_units, RACK_FACES, RACK_SYSTEM, RACK_UNIT, RACK_WIDTH};
pub use rooms::{
    add_inner_wall, add_opening, add_pipe_run, add_wall_profile, pipe_run_offset, pipe_run_on_face, PIPE_RUN_WIDTH, inner_sides, moved_corner, moved_inner_end, moved_inner_wall, remove_inner_wall, side, INNER_WALL, door_zone, opening_sill, set_opening, SLIDE_DEPTH, entries, entry_direction, entry_point, ENTRY_SILL, ENTRY_SIZE, DOOR_SIZE, WINDOW_SILL, WINDOW_SIZE, bounds, cabinet_problems, cabinets_in, check_outline, floor_cells, floor_footprint, floor_problems, footprint, inside_outline, mount_ok, mount_on_wall, moved_wall, new_room, normalize_outline, outline, room_face_from_key, room_face_key, room_face_title, room_faces,
    room_of, room_place, rooms, set_outline, turned_place, set_room, stand_on_floor, at_mounting_height, stands_inside, wall_length_set, walls, Wall, MIN_WALL, ROOM_WALL,
    penetration_link, wall_links, WallLink, Via, MAX_WALL_THICKNESS, PENETRATION_SIZE, PENETRATION_TOP, is_outside, outside_building, through_wall,
};
pub use rooms::inner_footprint;
pub use weight::{enclosure_weight, pieces, Weight};
pub use system::{apply_system, body_follows, components, maker_model, outward, sync_part, system_of_part, unused_model_size, wall_box, Build, Component, Role, System, SYSTEMS};
pub use crate::model::panel::{AirRod, Building, DoorHinge, DoorLeaf, Sheet, Electrode, ElectrodeKind, FloorPlan, Lightning, Material, RodBase, Enclosure, EnclosureKind, Face, GeoReference, InnerWall, ItemKind, ItemLabel, Layout, LayoutDimension, LayoutUnits, Level, LinkKind, Opening, OwnClearances, PanelItem, PanelRotation, Plot, PvArray, PvDesign, PvMounting, PvString, Roof, RoofShape, RoofWindow, Shaft, SiteLink, Stair, StairKind, Swing, Turn};

/// Distance between enclosure wall and mounting plate edge.
pub const PLATE_MARGIN: f32 = 25.0;
/// Distance of the plate surface from the rear wall.
pub const PLATE_Z: f32 = 20.0;
pub const PLATE_THICKNESS: f32 = 3.0;
/// Snap grid on the mounting plate.
pub const SNAP: f32 = 5.0;
/// Mounting rail profile (width × height) if the part has no data.
pub const RAIL_PROFILE: (f32, f32) = (35.0, 7.5);
/// Cable duct profile (width × depth) if the part has no data.
pub const DUCT_PROFILE: (f32, f32) = (40.0, 60.0);
/// Busbar system profile (width × height) if the part has no data.
pub const BUSBAR_PROFILE: (f32, f32) = (75.0, 40.0);
/// Device size if the part has no mounting data.
pub const DEFAULT_DEVICE: (f32, f32, f32) = (40.0, 40.0, 40.0);

pub const RAIL_PART: &str = "GEN.RAIL-TS35-1M";
pub const DUCT_PART: &str = "GEN.DUCT-40X60";
/// Smaller cable duct for doors.
pub const DOOR_DUCT_PART: &str = "GEN.DUCT-25X30";
pub const ENCLOSURE_PART: &str = "GEN.ENC-600X800";
pub const BUSBAR_PART: &str = "GEN.BB-3X12X5";
/// Door frame: door devices keep this distance from the door edges.
pub const DOOR_FRAME: f32 = 20.0;
/// Wire loop across the door hinge where it is not worked out ([`RoutingRules::hinge_loop`]).
///
/// [`RoutingRules::hinge_loop`]: crate::model::routing3d::RoutingRules::hinge_loop
pub const DOOR_LOOP: f32 = 150.0;
/// How far from the hinge of a door its wires cross over to the cabinet.
pub const HINGE_RADIUS: f32 = 32.0;
/// How far a stretch in right angles may lean (aside per length) to make up for an offset
/// too small for two bends.
pub(crate) const MOST_LEAN: f32 = 0.6;

/// Sheet thickness of enclosures without a system.
pub const WALL: f32 = 2.0;

/// Frame of a face in enclosure coordinates: origin (face coordinates 0, 0 on the
/// mounting surface), direction of face x, of face y and of `z` (into the enclosure).
pub fn face_frame(e: &Enclosure, face: Face) -> [V3; 4] {
    if e.is_room() {
        return rooms::frame(e, face);
    }
    let (w, h, d, t) = (e.width, e.height, e.depth, e.wall());
    match face {
        Face::Plate => {let offset=e.face_offset(face);[[offset.x,offset.y,e.mounting_z()],[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]]},
        Face::Door => [[0.0, 0.0, d], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]],
        Face::Left => [[t, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]],
        Face::Right => [[w - t, 0.0, d], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]],
        Face::Rear => [[w, 0.0, t], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        Face::Roof | Face::RoofTop => [[0.0, t, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]],
        Face::Bottom => [[0.0, h - t, d], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, -1.0, 0.0]],
        Face::Wall(_) | Face::Inner(..) | Face::Outside(_) => [[w, 0.0, t], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        Face::Plane(..) => planes::frame(e, face),
    }
}

/// A point of a face (face x, face y, distance into the enclosure) in enclosure
/// coordinates.
pub fn face_point(e: &Enclosure, face: Face, v: V3) -> V3 {
    in_frame(&face_frame(e, face), v)
}

/// Where a point in enclosure coordinates lies on a face: face x, face y and the
/// distance into the enclosure (the inverse of [`face_point`]).
pub fn point_on_face(e: &Enclosure, face: Face, q: V3) -> V3 {
    let [o, u, w, n] = face_frame(e, face);
    let d = [q[0] - o[0], q[1] - o[1], q[2] - o[2]];
    let dot = |a: V3| d[0] * a[0] + d[1] * a[1] + d[2] * a[2];
    [dot(u), dot(w), dot(n)]
}

/// A point of a face in enclosure coordinates, given the face's [`face_frame`]: for
/// many points of one face (the frame of a room's face takes its outline).
fn in_frame([o, u, w, n]: &[V3; 4], v: V3) -> V3 {
    [0, 1, 2].map(|k| o[k] + v[0] * u[k] + v[1] * w[k] + v[2] * n[k])
}

/// The face's frame turns models inside out (left-handed): triangles are flipped.
pub fn mirrors([_, u, w, n]: &[V3; 4]) -> bool {
    crate::parts::vec3::dot(crate::parts::vec3::cross(*u, *w), *n) < 0.0
}

/// 3D box of an item in enclosure coordinates: x to the right and y downwards from
/// the top left corner of the enclosure front, z from the rear wall towards the door.
pub fn item_box(e: &Enclosure, it: &PanelItem) -> (V3, V3) {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    let frame = face_frame(e, it.face);
    for c in 0..8 {
        let v = [
            if c & 1 == 0 { it.x } else { it.x + it.w },
            if c & 2 == 0 { it.y } else { it.y + it.h },
            if c & 4 == 0 { it.z } else { it.z + it.d },
        ];
        let q = in_frame(&frame, v);
        for k in 0..3 {
            min[k] = min[k].min(q[k]);
            max[k] = max[k].max(q[k]);
        }
    }
    (min, max)
}

/// Point of a placed model ([`place_mesh`] coordinates) in enclosure coordinates.
/// Door devices face outwards: their front is at the door; on the plate and the walls
/// devices face into the enclosure.
pub fn to_enclosure(e: &Enclosure, it: &PanelItem, v: V3) -> V3 {
    match it.face {
        Face::Door => [v[0], v[1], e.depth - 2.0 * it.z - it.d + v[2]],
        f => face_point(e, f, v),
    }
}

/// Triangles of a placed model ([`place_mesh`] coordinates) in enclosure coordinates,
/// keeping their outside.
pub fn place_triangles(e: &Enclosure, it: &PanelItem, tris: Vec<Tri>) -> Vec<Tri> {
    // As `to_enclosure`, with the face's frame made once.
    let frame = face_frame(e, it.face);
    let flip = it.face != Face::Door && mirrors(&frame);
    let door_z = e.depth - 2.0 * it.z - it.d;
    let place = |v: V3| if it.face == Face::Door { [v[0], v[1], door_z + v[2]] } else { in_frame(&frame, v) };
    tris.into_iter()
        .map(|t| {
            let t = t.map(place);
            if flip { [t[0], t[2], t[1]] } else { t }
        })
        .collect()
}

/// The box between `min` and `max` in plate coordinates, wound like a placed model
/// ([`place_mesh`]): inside out, as the plate's y points down. The 3D view and the
/// exports turn such meshes right side out with their y; a box wound outward there
/// (`box_triangles`) comes out inside out, its far faces drawn instead of its near
/// ones.
pub fn plate_box(min: V3, max: V3) -> Vec<Tri> {
    box_triangles(min, max).into_iter().map(|t| [t[0], t[2], t[1]]).collect()
}

/// Surface of an item in enclosure coordinates: the part's 3D model, or its box.
pub fn item_surface(e: &Enclosure, it: &PanelItem, parts: &[crate::parts::Part]) -> Vec<Tri> {
    let part = (it.kind == ItemKind::Device).then(|| crate::parts::part_in(parts, &it.part)).flatten();
    let mesh = part.as_deref().and_then(|p| p.model_3d.as_ref());
    match mesh.map(|m| place_mesh(m, it)).filter(|t| !t.is_empty()) {
        Some(tris) => place_triangles(e, it, tris),
        None => {
            let (min, max) = item_box(e, it);
            plate_box(min, max)
        }
    }
}

/// Snaps a value to the plate grid.
pub fn snap(v: f32) -> f32 {
    (v / SNAP).round() * SNAP
}

// ---------------------------------------------------------------------- creation

/// The first name `prefix` + number (`+CAB3`) no enclosure or room of the layout has.
pub fn free_name(layout: &Layout, prefix: &str) -> String {
    (1..).map(|n| format!("{prefix}{n}")).find(|name| layout.enclosures.iter().all(|e| &e.name != name)).unwrap_or_default()
}

/// Creates an enclosure, taking the dimensions from a part if it has them.
pub fn new_enclosure(prj: &mut Project, part: &str, name: &str) -> Enclosure {
    let mut e = Enclosure { id: prj.new_id(), name: name.into(), part: part.into(), ..Default::default() };
    if let Some(pd) = part_by_number(prj, part) {
        if pd.width > 0.0 && pd.height > 0.0 {
            e.width = pd.width;
            e.height = pd.height;
            e.depth = if pd.depth > 0.0 { pd.depth } else { e.depth };
        }
        if let Some(s) = system_of_part(&pd) {
            apply_system(&mut e, s.id(), None);
        }
        // An enclosure delivered with its plinth (part data `Plinth: 200`).
        if let Some(h) = pd.tech_value("Plinth").and_then(|v| v.trim().trim_end_matches("mm").trim().parse::<f32>().ok()).filter(|h| *h > 0.0) {
            e.build.plinth = h;
            e.build.plinth_included = true;
        }
        // The mounting plate of the maker's enclosure (part data `Mounting origin:
        // 25/12.5/20`: its top left front corner from the left, top and rear, mm).
        // The door of the maker's enclosure hinged on the right (`Door hinge: right`).
        if let Some(hinge) = pd.tech_value("Door hinge").and_then(DoorHinge::from_key) {
            e.door_hinge = hinge;
        }
        // A double door (`Door leaves: 275 + 525`: the widths of its leaves from the left).
        if let Some(leaves) = pd.tech_value("Door leaves").and_then(|v| doors::parse(v, e.width)) {
            e.door_leaves = leaves;
        }
        // A terminal box without a mounting plate (`Mounting plate: no`).
        if pd.tech_value("Mounting plate").is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "no" | "false" | "0")) {
            e.no_implicit_plate = true;
        }
        // Its size (`Mounting size: 550 x 575`); without its place it is centred.
        let size = pd.tech_value("Mounting size").and_then(mounting_size);
        if let Some(origin) = pd.tech_value("Mounting origin").and_then(mounting_origin) {
            e.mounting_origin = Some(origin);
            e.mounting_size = size;
        } else if let Some([w, h]) = size.filter(|[w, h]| *w <= e.width && *h <= e.height) {
            e.mounting_origin = Some([(e.width - w) / 2.0, (e.height - h) / 2.0, PLATE_Z]);
            e.mounting_size = Some([w, h]);
        }
    }
    e
}

/// The restricted areas of `kind` of the enclosure's part on a face (its maker's
/// data), in face coordinates.
pub fn restricted_areas(prj: &Project, e: &Enclosure, face: Face, kind: crate::parts::Restriction) -> Vec<R> {
    let Some(part) = part_by_number(prj, &e.part) else { return Vec::new() };
    part.mounting_data
        .restricted
        .iter()
        .filter(|a| a.kind == kind && a.face == face.key())
        .map(|a| R::from_points(p(a.x, a.y), p(a.x + a.w, a.y + a.h)))
        .collect()
}

/// The restricted areas of the enclosure's part as quadrilaterals on their faces'
/// mounting surfaces, in enclosure coordinates, with their kind and face.
pub fn restricted_quads(prj: &Project, e: &Enclosure) -> Vec<(crate::parts::Restriction, Face, [V3; 4])> {
    let mut out = Vec::new();
    for face in Face::ALL {
        for kind in [crate::parts::Restriction::Placing, crate::parts::Restriction::Cutout] {
            for r in restricted_areas(prj, e, face, kind) {
                let corners = [(r.min.x, r.min.y), (r.max.x, r.min.y), (r.max.x, r.max.y), (r.min.x, r.max.y)].map(|(x, y)| face_point(e, face, [x, y, 0.0]));
                out.push((kind, face, corners));
            }
        }
    }
    out
}

/// `width x height` in mm, both positive.
pub fn mounting_size(text: &str) -> Option<[f32; 2]> {
    let (w, h) = text.trim().trim_end_matches("mm").split_once(['x', 'X'])?;
    let n = |v: &str| v.trim().parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0);
    Some([n(w)?, n(h)?])
}

/// `x/y/z` in mm.
pub fn mounting_origin(text: &str) -> Option<[f32; 3]> {
    let mut it = text.trim().trim_end_matches("mm").split('/').map(|v| v.trim().parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0));
    let origin = [it.next()??, it.next()??, it.next()??];
    it.next().is_none().then_some(origin)
}

/// Rail or duct between two points (orientation by the dominant direction).
pub fn new_profile(prj: &mut Project, kind: ItemKind, part: &str, a: P, b: P) -> PanelItem {
    let size = profile(prj, kind, part);
    PanelItem { id: prj.new_id(), ..profile_between(kind, part, size, a, b) }
}

/// [`new_profile`] without an id, of a part with this profile ([`part_profile`]).
pub fn profile_between(kind: ItemKind, part: &str, (pw, pd): (f32, f32), a: P, b: P) -> PanelItem {
    let horizontal = (b.x - a.x).abs() >= (b.y - a.y).abs();
    let (x, y, w, h) = if horizontal {
        (a.x.min(b.x), a.y - pw / 2.0, (b.x - a.x).abs(), pw)
    } else {
        (a.x - pw / 2.0, a.y.min(b.y), pw, (b.y - a.y).abs())
    };
    PanelItem { kind, part: part.into(), x, y, w: w.max(SNAP), h: h.max(SNAP), d: pd, ..Default::default() }
}

/// The bars of the busbar system `bar` run along x: a system as wide across its bars
/// as its part lies the way that fits, however short it is (a section of a 185 mm
/// system shorter than the system is wide); otherwise along its longer side.
pub fn bars_along_x(parts: &[crate::parts::Part], bar: &PanelItem) -> bool {
    let (wide, _) = part_profile(ItemKind::Busbar, crate::parts::part_in(parts, &bar.part).as_deref());
    let (across_y, across_x) = ((bar.h - wide).abs() < 0.5, (bar.w - wide).abs() < 0.5);
    if across_y != across_x {
        across_y
    } else {
        bar.w >= bar.h
    }
}

/// Rails, ducts and busbars: the longest stretch along the item (start and end in face
/// coordinates) that no item drawn over it covers, the place of its label.
pub fn free_stretch(e: &Enclosure, it: &PanelItem) -> (f32, f32) {
    free_stretch_between(e, it, if it.horizontal() { (it.x, it.x + it.w) } else { (it.y, it.y + it.h) })
}

/// As [`free_stretch`], of the part of the item from `start` to `end`.
pub fn free_stretch_between(e: &Enclosure, it: &PanelItem, (start, end): (f32, f32)) -> (f32, f32) {
    let along = it.horizontal();
    let r = it.rect();
    let mut covered: Vec<(f32, f32)> = e
        .items
        .iter()
        .filter(|o| o.id != it.id && o.face == it.face && o.kind.layer() > it.kind.layer())
        .map(PanelItem::rect)
        .filter(|o| o.min.x < r.max.x && o.max.x > r.min.x && o.min.y < r.max.y && o.max.y > r.min.y)
        .map(|o| if along { (o.min.x, o.max.x) } else { (o.min.y, o.max.y) })
        .collect();
    covered.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut best, mut at) = ((start, start), start);
    for (a, b) in covered.into_iter().chain([(end, end)]) {
        let a = a.clamp(start, end);
        if a - at > best.1 - best.0 {
            best = (at, a);
        }
        at = at.max(b);
    }
    best
}

/// Rails, ducts and busbars: the free stretches in line with the item beyond its end
/// and before its start, up to the next item or the edge of `bounds` (face
/// coordinates), the place of its label where the item itself is full.
pub fn end_room(e: &Enclosure, it: &PanelItem, bounds: R) -> [(f32, f32); 2] {
    let along = it.horizontal();
    let (start, end) = if along { (it.x, it.x + it.w) } else { (it.y, it.y + it.h) };
    let (lo, hi) = if along { (bounds.min.x, bounds.max.x) } else { (bounds.min.y, bounds.max.y) };
    let (mut before, mut after) = (lo.min(start), hi.max(end));
    let r = it.rect();
    for o in e.items.iter().filter(|o| o.id != it.id && o.face == it.face && o.kind != ItemKind::MountingPlate) {
        let q = o.rect();
        let in_line = if along { q.min.y < r.max.y && q.max.y > r.min.y } else { q.min.x < r.max.x && q.max.x > r.min.x };
        if !in_line {
            continue;
        }
        let (a, b) = if along { (q.min.x, q.max.x) } else { (q.min.y, q.max.y) };
        if a >= end {
            after = after.min(a);
        } else if b <= start {
            before = before.max(b);
        } else {
            if b > end {
                after = end;
            }
            if a < start {
                before = start;
            }
        }
    }
    [(end, after), (before, start)]
}

/// Millimetres on drawings and in lists: whole numbers, one decimal where needed.
pub fn mm_text(v: f32) -> String {
    let s = format!("{v:.1}");
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

/// Profile width and height of rails / ducts (from the part or the defaults).
pub fn profile(prj: &Project, kind: ItemKind, part: &str) -> (f32, f32) {
    part_profile(kind, project_part(prj, part).as_deref())
}

/// Profile width and height of a rail / duct part (the defaults without data).
pub fn part_profile(kind: ItemKind, part: Option<&crate::parts::Part>) -> (f32, f32) {
    match part {
        Some(pd) if pd.height > 0.0 && pd.depth > 0.0 => (pd.height, pd.depth),
        _ => match kind {
            ItemKind::Rail => RAIL_PROFILE,
            ItemKind::Busbar => BUSBAR_PROFILE,
            _ => DUCT_PROFILE,
        },
    }
}

/// Product subgroup of the parts placed as profiles of this kind.
pub fn profile_subgroup(kind: ItemKind) -> Option<&'static str> {
    match kind {
        ItemKind::Rail => Some("Mounting rail"),
        ItemKind::Duct => Some("Cable duct"),
        ItemKind::Busbar => Some("Busbar system"),
        _ => None,
    }
}

/// A part that can be placed as a rail, duct or busbar system.
#[derive(Clone, Debug, PartialEq)]
pub struct ProfileChoice {
    pub number: String,
    pub description: String,
    /// Generic part of the built-in catalog (otherwise from the parts store or the
    /// project).
    pub generic: bool,
}

/// Parts for profiles of this kind: the generic ones of the built-in catalog and those
/// in `sources` (parts store, project parts) of the matching subgroup, each once,
/// generic ones first, then by part number.
pub fn profile_choices<'a>(kind: ItemKind, sources: impl IntoIterator<Item = &'a crate::parts::Part>) -> Vec<ProfileChoice> {
    let Some(sub) = profile_subgroup(kind) else { return Vec::new() };
    let catalog = crate::parts::catalog();
    let mut v: Vec<ProfileChoice> = Vec::new();
    for pt in catalog.iter().chain(sources) {
        if pt.subgroup == sub && !v.iter().any(|c| c.number == pt.number) {
            let generic = catalog.iter().any(|c| c.number == pt.number);
            v.push(ProfileChoice { number: pt.number.clone(), description: pt.description.clone(), generic });
        }
    }
    v.sort_by(|a, b| b.generic.cmp(&a.generic).then(crate::model::natural_cmp(&a.number, &b.number)));
    v
}

/// Gives a rail, duct or busbar system of enclosure `ei` another part (from the project
/// parts): width across and height from the part data, centre line and length stay;
/// devices on a rail follow its new height.
pub fn change_profile(prj: &mut Project, ei: usize, id: u64, part: &str) -> bool {
    let Some(old) = prj.layout.enclosures.get(ei).and_then(|e| e.item(id)).filter(|i| i.kind.is_profile()).cloned() else { return false };
    let (pw, pd) = profile(prj, old.kind, part);
    let e = &mut prj.layout.enclosures[ei];
    let Some(it) = e.items.iter_mut().find(|i| i.id == id) else { return false };
    let c = it.center();
    if it.horizontal() {
        it.y = c.y - pw / 2.0;
        it.h = pw;
    } else {
        it.x = c.x - pw / 2.0;
        it.w = pw;
    }
    it.d = pd;
    it.part = part.into();
    if old.kind == ItemKind::Rail {
        let on_rail: Vec<usize> = (0..e.items.len()).filter(|&j| e.items[j].seated_on(&old)).collect();
        for j in on_rail {
            let mut dev = e.items[j].clone();
            snap_to_rail(e, &mut dev);
            e.items[j] = dev;
        }
    }
    // Its edges moved: one of them is no longer on the point it was mounted on.
    pairs::release_moved(e, &[id], &prj.parts);
    crate::parts::replace_device_part(prj,&old.tag,&old.part,part);
    true
}

/// A device that can be placed: tag, size and whether the size came from part data.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceSize {
    pub tag: String,
    pub part: String,
    pub w: f32,
    pub h: f32,
    pub d: f32,
    pub from_part: bool,
}

/// The most copies of a model side by side in one item, 50 m of 5 mm terminals: one stretched model stands for more.
const MAX_TILES: f32 = 10_000.0;

/// Number of copies of a model of width `model_w` side by side in an item of width
/// `item_w` (terminal strips show one model per terminal).
pub fn tiles(item_w: f32, model_w: f32) -> usize {
    if model_w <= 0.0 {
        return 1;
    }
    let n = (item_w / model_w).round();
    if (2.0..=MAX_TILES).contains(&n) && (n * model_w - item_w).abs() < 0.5 {
        n as usize
    } else {
        1
    }
}

/// The item is turned by a quarter turn against a part of height `part_h`: the
/// part's height lies along x.
pub fn item_rotated(it: &PanelItem, part_h: f32) -> bool {
    item_rotation(it,part_h).is_quarter()
}

/// Turns selected items about their centres, keeping room openings fixed.
pub fn rotate_items(e:&mut Enclosure,ids:&[u64]) {
    for i in 0..e.items.len() {
        if ids.contains(&e.items[i].id) && e.items[i].opening.is_cutout() {
            let mut item=e.items[i].clone();
            item.rotate();
            pairs::drop_hole(&mut item);
            snap_to_rail(e,&mut item);
            e.items[i]=item;
        }
    }
}

pub fn item_rotation(it:&PanelItem,part_h:f32)->PanelRotation {
    if let Some(rotation)=it.rotation {return rotation}
    let same = |a: f32, b: f32| (a - b).abs() < 0.5;
    if !same(it.h, part_h) && same(it.w, part_h) {PanelRotation::Deg90} else {PanelRotation::Deg0}
}

pub fn device_rotation(prj:&Project,it:&PanelItem)->PanelRotation {
    if let Some(rotation)=it.rotation {return rotation}
    let assembled=(!it.single_part && it.terminal.is_empty()).then(||assembly(prj,&it.tag)).flatten().map(|a|a.h);
    let height=assembled.or_else(||part_by_number(prj,&it.part).and_then(|part|part.size()).map(|size|size[1])).unwrap_or(it.h);
    item_rotation(it,height)
}

/// Places a coordinate of one part cell into an oriented item's face footprint.
pub fn front_point(it:&PanelItem,rotation:PanelRotation,at:f32,len:f32,[u,v]:[f32;2])->P {
    match rotation {
        PanelRotation::Deg0=>p(it.x+at+u*len,it.y+v*it.h),
        PanelRotation::Deg90=>p(it.x+(1.-v)*it.w,it.y+at+u*len),
        PanelRotation::Deg180=>p(it.x+it.w-at-u*len,it.y+(1.-v)*it.h),
        PanelRotation::Deg270=>p(it.x+v*it.w,it.y+it.h-at-u*len),
    }
}

pub fn front_cell(it:&PanelItem,rotation:PanelRotation,at:f32,len:f32)->R {
    R::from_points(front_point(it,rotation,at,len,[0.,0.]),front_point(it,rotation,at,len,[1.,1.]))
}

/// Triangles of a part's 3D model placed into a device on the plate, in plate
/// coordinates (x right, y down, z = height above the plate). The model is fitted
/// into the device box; rotated devices turn the model by 90° about the front axis,
/// a strip of equal models repeats it. On the floor the model stands up. The
/// winding turns inside out with the model's y (up) becoming the plate's (down):
/// placed meshes are wound like [`plate_box`], the 3D view and the exports turn them
/// right side out again with their y.
pub fn place_mesh(mesh: &crate::parts::Mesh3d, it: &PanelItem) -> Vec<[[f32; 3]; 3]> {
    let [mw, mh, md] = mesh.size();
    if it.face == Face::Bottom {
        return place_mesh_in(mesh, it, 0.0, if item_rotated(it, md) { it.h } else { it.w });
    }
    let rotated = item_rotated(it, mh);
    let n = if rotated { 1 } else { tiles(it.w, mw) };
    let cell = (if rotated { it.h } else { it.w }) / n as f32;
    (0..n).flat_map(|k| place_mesh_in(mesh, it, k as f32 * cell, cell)).collect()
}

/// A part's 3D model fitted into the stretch `at .. at + len` along a device (along
/// x, or along y for rotated devices) and the full height and depth.
pub fn place_mesh_in(mesh: &crate::parts::Mesh3d, it: &PanelItem, at: f32, len: f32) -> Vec<[[f32; 3]; 3]> {
    let [mw, mh, md] = mesh.size();
    if mw <= 0.0 || mh <= 0.0 || md <= 0.0 {
        return Vec::new();
    }
    let (min, _) = mesh.bounds();
    let tf = |v: [f32; 3]| place_vertex(it, min, [mw, mh, md], at, len, v);
    mesh.triangles.iter().map(|t| [tf(mesh.vertices[t[0] as usize]), tf(mesh.vertices[t[1] as usize]), tf(mesh.vertices[t[2] as usize])]).collect()
}

/// A point of a part's 3D model placed like [`place_mesh`] places the model.
pub fn place_point(mesh: &crate::parts::Mesh3d, it: &PanelItem, v: V3) -> V3 {
    let [mw, mh, md] = mesh.size();
    let natural_height=if it.face==Face::Bottom {md} else {mh};
    let len = if item_rotated(it,natural_height) { it.h } else { it.w };
    place_vertex(it, mesh.bounds().0, [mw, mh, md].map(|s| s.max(1e-3)), 0.0, len, v)
}

/// A vertex of a model with the bounds `min` and the size `[mw, mh, md]` placed into
/// the stretch `at .. at + len` along the item (see [`place_mesh_in`]).
fn place_vertex(it: &PanelItem, min: V3, [mw, mh, md]: [f32; 3], at: f32, len: f32, v: V3) -> V3 {
    // On the floor the model stands up out of it with its front (z) towards the
    // larger y of the floor plan; turned, its depth lies along x.
    let floor = it.face == Face::Bottom;
    let (x, y_up, z) = (v[0] - min[0], v[1] - min[1], v[2] - min[2]);
    if floor {
        let inferred=item_rotation(it,md);
        let rotation=if it.rotation.is_none() && inferred==PanelRotation::Deg90 {PanelRotation::Deg270} else {inferred};
        let q=front_point(it,rotation,at,len,[x/mw,z/md]);
        [q.x,q.y,it.z+y_up*(it.d/mh)]
    } else {
        let q=front_point(it,item_rotation(it,mh),at,len,[x/mw,(mh-y_up)/mh]);
        [q.x,q.y,it.z+z*(it.d/md)]
    }
}

/// A place along a device for one part: offset and length along the device (along
/// x, or along y for rotated devices).
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub at: f32,
    pub len: f32,
    pub part: String,
}

/// A part of the project or the built-in catalog, a variant with the fields of its base filled in
/// (roadmap 2.22); a part that is no variant is borrowed as it is stored.
pub fn part_by_number<'a>(prj: &'a Project, number: &str) -> Option<std::borrow::Cow<'a, crate::parts::Part>> {
    crate::parts::find_part(prj, None, number)
}

/// Part `number` of the project (not the catalog), resolved like [`part_by_number`].
pub fn project_part<'a>(prj: &'a Project, number: &str) -> Option<std::borrow::Cow<'a, crate::parts::Part>> {
    crate::parts::project_part(prj, number)
}

/// Terminal strips: one cell per element of the strip layout (terminals, end plates,
/// end brackets), scaled to the item. Empty for other items.
pub fn strip_cells(prj: &Project, it: &PanelItem) -> Vec<Cell> {
    let Some(main) = part_by_number(prj, &it.part).filter(|_| it.kind == ItemKind::Device) else { return Vec::new() };
    if !crate::strips::is_terminal_part(&main) {
        return Vec::new();
    }
    if it.single_part || !it.terminal.is_empty() {
        let rotated=device_rotation(prj,it).is_quarter();
        return vec![Cell {at:0.,len:if rotated {it.h} else {it.w},part:it.part.clone()}];
    }
    let layout = crate::strips::strip_layout(prj, &it.tag);
    let total: f32 = layout.iter().map(|e| e.width).sum();
    if total <= 0.0 {
        return Vec::new();
    }
    let rotated = device_rotation(prj,it).is_quarter();
    let scale = (if rotated { it.h } else { it.w }) / total;
    let mut at = 0.0;
    layout
        .into_iter()
        .map(|e| {
            let cell = Cell { at, len: e.width * scale, part: e.part };
            at += cell.len;
            cell
        })
        .collect()
}

/// Colours of a slotted cable duct and its cover.
pub const DUCT_COLORS: ([u8; 3], [u8; 3]) = ([150, 153, 150], [166, 169, 166]);

/// The walls of a slotted cable duct: the heights above its base of their closed rim
/// and of their top (the cover lies on it), and their thickness.
pub fn duct_walls(it: &PanelItem) -> (f32, f32, f32) {
    let t = 2.0f32.min(it.w.min(it.h) / 4.0).min(it.d / 4.0);
    ((it.d * 0.25).max(t), it.d - 2.5f32.min(it.d / 4.0), t)
}

/// The fingers of the walls of a slotted cable duct `len` mm long: their width and how far
/// apart they begin, about every 12.5 mm with the slots between them, one at each end (0:
/// there is one only).
pub fn duct_fingers(len: f32) -> (f32, f32) {
    let finger = 6.0f32.min(len);
    let n = ((len - finger) / 12.5).floor().max(0.0) as usize + 1;
    (finger, if n > 1 { (len - finger) / (n - 1) as f32 } else { 0.0 })
}

/// The parts of a slotted cable duct (enclosure coordinates, colour, whether it is a
/// finger): the base, the side walls slotted into fingers above a closed rim, and the
/// `cover` on top. Where another duct of the face joins it, its wall there is cut out
/// (the ducts open into each other).
pub fn duct_boxes(e: &Enclosure, it: &PanelItem, cover: bool) -> Vec<((V3, V3), [u8; 3], bool)> {
    let (wall, cover_color) = DUCT_COLORS;
    let frame = face_frame(e, it.face);
    let along_x = it.w >= it.h;
    let (len, width) = if along_x { (it.w, it.h) } else { (it.h, it.w) };
    let (rim, top, t) = duct_walls(it);
    let mut out = Vec::new();
    // A box from ranges along, across and above the face.
    let mut add = |a: (f32, f32), c: (f32, f32), z: (f32, f32), color: [u8; 3], finger: bool| {
        let (x, y) = if along_x { (a, c) } else { (c, a) };
        let p = in_frame(&frame, [it.x + x.0, it.y + y.0, it.z + z.0]);
        let q = in_frame(&frame, [it.x + x.1, it.y + y.1, it.z + z.1]);
        out.push((([0, 1, 2].map(|k| p[k].min(q[k])), [0, 1, 2].map(|k| p[k].max(q[k]))), color, finger));
    };
    // Where other ducts join: the stretch along the duct and which of its walls (the
    // one at across 0, the one at `width`) they open.
    let (a0, c0) = if along_x { (it.x, it.y) } else { (it.y, it.x) };
    let mut joins: Vec<(f32, f32, [bool; 2])> = Vec::new();
    for o in e.items.iter().filter(|o| o.id != it.id && o.kind == ItemKind::Duct && o.face == it.face) {
        let (lo, hi) = ([it.x.max(o.x - 1.0), it.y.max(o.y - 1.0)], [(it.x + it.w).min(o.x + o.w + 1.0), (it.y + it.h).min(o.y + o.h + 1.0)]);
        if lo[0] >= hi[0] || lo[1] >= hi[1] {
            continue;
        }
        let (along, across) = if along_x { ((lo[0], hi[0]), (lo[1], hi[1])) } else { ((lo[1], hi[1]), (lo[0], hi[0])) };
        joins.push((along.0 - a0, along.1 - a0, [across.0 - c0 <= t + 0.5, across.1 - c0 >= width - t - 0.5]));
    }
    add((0.0, len), (0.0, width), (0.0, t), wall, false);
    let (finger, step) = duct_fingers(len);
    let n = if step > 0.0 { ((len - finger) / step).round() as usize + 1 } else { 1 };
    for (side, c) in [(0.0, t), (width - t, width)].into_iter().enumerate() {
        let cuts: Vec<(f32, f32)> = joins.iter().filter(|j| j.2[side]).map(|j| (j.0, j.1)).collect();
        // The closed rim, in pieces between the joins.
        let mut pieces: Vec<(f32, f32)> = vec![(0.0, len)];
        for &(s0, s1) in &cuts {
            pieces = pieces.into_iter().flat_map(|(a, b)| [(a, b.min(s0)), (a.max(s1), b)]).filter(|(a, b)| b - a > 0.01).collect();
        }
        for (a, b) in pieces {
            add((a, b), c, (t, rim), wall, false);
        }
        for i in 0..n {
            let a = i as f32 * step;
            if cuts.iter().any(|&(s0, s1)| a + finger > s0 && a < s1) {
                continue;
            }
            add((a, a + finger), c, (rim, top), wall, true);
        }
    }
    if cover {
        add((0.0, len), (0.0, width), (top, it.d), cover_color, false);
    }
    out
}

/// A mounting rail in plate coordinates: the profile of its part
/// ([`crate::parts::mechanics::RailProfile`], a perforated top-hat rail without one)
/// along the item, its slots where it really has them along its length.
pub fn rail_mesh(prj: &Project, it: &PanelItem) -> Vec<(Tri, Option<[u8; 3]>)> {
    use crate::parts::mechanics::{rail_boxes, rail_web, RailProfile};
    let part = part_by_number(prj, &it.part);
    let part = part.as_deref();
    let profile = part.map_or(RailProfile::TopHat { perforated: true }, RailProfile::of);
    let along_x = it.horizontal();
    let (len, width) = if along_x { (it.w, it.h) } else { (it.h, it.w) };
    // Built along the rail (x), across it (y) and out of the plate (z), its own colour
    // left open; then laid onto the plate.
    let mut m = crate::parts::Mesh3d::default();
    for (lo, hi) in rail_boxes(profile, len, width, it.d) {
        m.add_box(lo, hi);
    }
    let plain = m.triangles.len();
    // The screws or blind rivets at its fixing points, on the web between its walls.
    let (c0, c1, t) = rail_web(profile, width, it.d);
    let fastening = Fastening::resolve(it, part);
    let r = (4.75f32).min((c1 - c0) / 2.0 - 0.2).max(1.0);
    let room = (it.d - t - 0.3).max(0.5);
    let c = (c0 + c1) / 2.0;
    for a in crate::production::rail_fixings(it, prj) {
        match fastening {
            Fastening::Rivet => {
                // The dome head with the broken mandrel in its middle.
                let k = (0.35 * r).min(room);
                m.add_frustum([a, c, t], 2, r, 0.55 * r, k, 16, RIVET);
                m.add_cylinder([a, c, t + k], 2, 0.28 * r, 0.05 * k, 8, MANDREL);
            }
            Fastening::Stud => {
                // The nut on the welded stud, the end of the stud out of it.
                let k = (0.8 * r).min(room);
                m.add_cylinder([a, c, t], 2, 0.95 * r, 0.85 * k, 6, STEEL_ZINC);
                m.add_cylinder([a, c, t + 0.85 * k], 2, 0.5 * r, 0.15 * k, 12, STEEL_ZINC);
            }
            _ => {
                // The pan head of the combination screw on its washer, the cross recess.
                let k = (0.75 * r).min(room);
                m.add_cylinder([a, c, t], 2, r, 0.18 * k, 16, STEEL_ZINC);
                m.add_frustum([a, c, t + 0.18 * k], 2, 0.85 * r, 0.7 * r, 0.82 * k, 16, STEEL_ZINC);
                for (da, dc) in [(0.45, 0.08), (0.08, 0.45)] {
                    m.add_painted_box([a - da * r, c - dc * r, t + 0.95 * k], [a + da * r, c + dc * r, t + k + 0.01], MANDREL);
                }
            }
        }
    }
    // Laid along x the axes stay right-handed only with the plate's y down turned
    // round (as `plate_box`); along y, x and y swapped, they already are.
    let at = |v: [f32; 3]| if along_x { [it.x + v[0], it.y + v[1], it.z + v[2]] } else { [it.x + v[1], it.y + v[0], it.z + v[2]] };
    m.triangles
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let [p, q, s] = t.map(|k| at(m.vertices[k as usize]));
            ((if along_x { [p, s, q] } else { [p, q, s] }), (i >= plain).then(|| m.color(i)).flatten())
        })
        .collect()
}

/// Zinc-plated steel of screws and nuts, aluminium of blind rivets and the dark of
/// their recesses and mandrels.
pub(crate) const STEEL_ZINC: [u8; 3] = [176, 181, 188];
const RIVET: [u8; 3] = [196, 200, 204];
const MANDREL: [u8; 3] = [70, 72, 78];

/// The 3D model of a device in plate coordinates: the part's model, for terminal
/// strips the model of every element in its cell (a box where a part has none).
/// `None` for items without a model.
pub fn device_mesh(prj: &Project, it: &PanelItem) -> Option<Vec<[[f32; 3]; 3]>> {
    device_mesh_painted(prj, it).map(|v| v.into_iter().map(|t| t.0).collect())
}

/// Like [`device_mesh`], with the colour of each triangle where its model has one.
pub fn device_mesh_painted(prj: &Project, it: &PanelItem) -> Option<Vec<(Tri, Option<[u8; 3]>)>> {
    device_mesh_placed(prj, it).map(|tris| through_door(prj, it, tris))
}

/// A device in the door whose part says how far it stands out of the door (`Outside`,
/// mm: the bezel, lens or button of a command or signal device, the front frame of a
/// meter): that much of its front out of the outer surface of the door, the rest of its
/// model behind the door over the whole depth of the item. Other items as they are.
fn through_door(prj: &Project, it: &PanelItem, tris: Vec<(Tri, Option<[u8; 3]>)>) -> Vec<(Tri, Option<[u8; 3]>)> {
    if it.face != Face::Door || it.kind != ItemKind::Device {
        return tris;
    }
    let Some(out) = part_by_number(prj, &it.part).and_then(|p| tech_number(&p, "Outside")).filter(|o| *o > 0.0 && *o < it.d) else { return tris };
    let door = prj.layout.enclosures.iter().find(|e| e.item(it.id).is_some()).map_or(WALL, Enclosure::wall);
    let behind = it.d - out;
    let z = |v: f32| {
        let local = v - it.z;
        it.z + if local <= behind + 1e-4 { local * it.d / behind } else { it.d + door + (local - behind) }
    };
    tris.into_iter().map(|(t, c)| (t.map(|v| [v[0], v[1], z(v[2])]), c)).collect()
}

fn device_mesh_placed(prj: &Project, it: &PanelItem) -> Option<Vec<(Tri, Option<[u8; 3]>)>> {
    if it.kind == ItemKind::Busbar {
        return Some(busbars::mesh(prj, it));
    }
    if it.kind == ItemKind::Rail {
        return Some(rail_mesh(prj, it));
    }
    // The panels of a cabinet's field grid: frame, brackets and cover.
    if let Some(tris) = fit::insert_mesh(prj, it) {
        return Some(tris);
    }
    // A frame joining two enclosures in its opening: flange, collar and busbars.
    if let Some(tris) = fit::frame_mesh(prj, it) {
        return Some(tris);
    }
    // A placed model repeats the model's triangles in their order.
    let painted = |mesh: &crate::parts::Mesh3d, tris: Vec<Tri>| -> Vec<(Tri, Option<[u8; 3]>)> {
        let n = mesh.triangles.len().max(1);
        tris.into_iter().enumerate().map(|(i, t)| (t, mesh.color(i % n))).collect()
    };
    // A cable gland with its model, along the face (on the bottom of a cabinet as on its
    // roof): the part outside from its outer end down onto the outer surface of the
    // wall it sits in, the locknut and the end of the thread from the inner surface on
    // into the enclosure ([`crate::parts::GLAND_GAP`]), whatever the wall's thickness.
    if it.kind == ItemKind::Accessory {
        let part = part_by_number(prj, &it.part)?;
        let mesh = part.model_3d.as_ref()?;
        // Outlets, switches, manifolds and the other parts of a room with their models in
        // their boxes.
        if part.subgroup != "Cable gland" {
            if !prj.layout.enclosures.iter().any(|e| e.is_room() && e.item(it.id).is_some()) {
                return None;
            }
            let tris = painted(mesh, place_mesh(mesh, it));
            return (!tris.is_empty()).then_some(tris);
        }
        let wall = prj.layout.enclosures.iter().find(|e| e.item(it.id).is_some()).map_or(0.0, |e| e.wall());
        let (min, size) = (mesh.bounds().0, mesh.size());
        let out = tech_number(&part, "Outside").filter(|o| *o > 0.0).unwrap_or(size[2]).min(size[2]);
        let through = (-wall - it.z).max(0.1) / out;
        // Placed with its depth as it is: the depth along the axis is worked out here.
        let along = PanelItem { face: if it.face == Face::Bottom { Face::Roof } else { it.face }, z: 0.0, d: size[2], ..it.clone() };
        let len = if item_rotated(&along, size[1]) { it.h } else { it.w };
        let depth = |z: f32| if z <= out + 1e-3 { it.z + z * through } else { z - out - crate::parts::GLAND_GAP };
        let tris: Vec<Tri> = mesh.triangles.iter().map(|t| t.map(|k| {
            let mut v = mesh.vertices[k as usize];
            v[2] = min[2] + depth(v[2] - min[2]);
            place_vertex(&along, min, size, 0.0, len, v)
        })).collect();
        let tris = painted(mesh, tris);
        return (!tris.is_empty()).then_some(tris);
    }
    if it.kind != ItemKind::Device {
        return None;
    }
    // Accessories mounted on the main part: every piece in its box.
    if let Some(a) = mounted(prj, it) {
        let mut out = Vec::new();
        for piece in a.pieces() {
            let sub = a.piece_item(it, piece);
            match piece.part.model_3d.as_ref() {
                Some(mesh) => out.extend(painted(mesh, place_mesh(mesh, &sub))),
                None => out.extend(plate_box([sub.x, sub.y, sub.z], [sub.x + sub.w, sub.y + sub.h, sub.z + sub.d]).into_iter().map(|t| (t, None))),
            }
        }
        return Some(out);
    }
    // Busbar terminals across the bars: each upright on its bar.
    if let Some(places) = busbars::terminals_on_bars(prj, it) {
        let mut out = Vec::new();
        for (sub, number, _) in places {
            match part_by_number(prj, &number).as_deref().and_then(|p| p.model_3d.as_ref()) {
                Some(mesh) => out.extend(painted(mesh, place_mesh(mesh, &sub))),
                None => out.extend(plate_box([sub.x, sub.y, sub.z], [sub.x + sub.w, sub.y + sub.h, sub.z + sub.d]).into_iter().map(|t| (t, None))),
            }
        }
        return Some(out);
    }
    let cells = strip_cells(prj, it);
    if cells.is_empty() {
        let part = part_by_number(prj, &it.part)?;
        let mesh = part.model_3d.as_ref()?;
        let mut tris = place_mesh(mesh, it);
        // A motor turned end for end by its drive (its shaft towards the machine).
        if let Some((k, c)) = drives::turned_motor(prj, it) {
            tris = tris.into_iter().map(|t| t.map(|mut v| {
                v[k] = 2.0 * c - v[k];
                v
            })).map(|t| [t[0], t[2], t[1]]).collect();
        }
        let tris = painted(mesh, tris);
        return (!tris.is_empty()).then_some(tris);
    }
    let rotation = device_rotation(prj,it);
    let mut out = Vec::new();
    for c in cells {
        match part_by_number(prj, &c.part).as_deref().and_then(|p| p.model_3d.as_ref()) {
            Some(mesh) => out.extend(painted(mesh, place_mesh_in(mesh, it, c.at, c.len))),
            None => {
                let cell=front_cell(it,rotation,c.at,c.len);
                let (min,max)=([cell.min.x,cell.min.y,it.z],[cell.max.x,cell.max.y,it.z+it.d]);
                out.extend(plate_box(min, max).into_iter().map(|t| (t, None)));
            }
        }
    }
    Some(out)
}

/// Footprint of a device from its parts (see [`assembly`]): the main part gives the
/// height, accessories in front add their depth, accessories beside it their width.
/// Terminal strips are as long as their strip layout (terminals and spare terminals)
/// and as deep as their deepest part.
pub fn device_size(prj: &Project, tag: &str) -> Option<DeviceSize> {
    let Some(data) = prj.devices.get(tag) else { return group_size(prj, tag) };
    if let Some(a) = assembly(prj, tag) {
        return Some(DeviceSize { tag: tag.into(), part: a.main.part.number.clone(), w: a.w, h: a.h, d: a.d, from_part: true });
    }
    let parts: Vec<_> = data
        .parts
        .iter()
        .filter(|r| r.of_device())
        .filter_map(|r| project_part(prj, &r.number).map(|pd| (pd, r.quantity())))
        .collect();
    let parts: Vec<(&crate::parts::Part, u32)> = parts.iter().map(|(pd, n)| (&**pd, *n)).collect();
    let (main, [mw, mh, _]) = main_part(&parts)?;
    let length: f32 = crate::strips::strip_layout(prj, tag).iter().map(|e| e.width).sum();
    let w = if length > 0.0 { length } else { mw };
    Some(DeviceSize { tag: tag.into(), part: main.number.clone(), w, h: mh, d: strip_depth(&parts), from_part: true })
}

/// The items of terminal strip `tag` placed whole with the length `length` of its blocks: enclosure, index, and
/// whether it stands on end.
fn fitted(prj: &Project, tag: &str, length: f32) -> Vec<(usize, usize, bool)> {
    let mut fits = Vec::new();
    for (ei, e) in prj.layout.enclosures.iter().enumerate() {
        for (k, it) in e.items.iter().enumerate() {
            let whole = it.kind == ItemKind::Device && it.tag == tag && !it.single_part && it.terminal.is_empty();
            if !whole || part_by_number(prj, &it.part).is_none_or(|p| !is_strip_part(&p)) {
                continue;
            }
            let rotated = device_rotation(prj, it).is_quarter();
            if ((if rotated { it.h } else { it.w }) - length).abs() < 0.05 {
                fits.push((ei, k, rotated));
            }
        }
    }
    fits
}

/// Whether terminal strip `tag` is placed with the length of its blocks, which a new number of them changes
/// ([`refit_strip`]).
pub fn follows_blocks(prj: &Project, tag: &str) -> bool {
    !fitted(prj, tag, crate::strips::strip_length(prj, tag)).is_empty()
}

/// Terminal strips placed whole whose length along the rail is `old` (mm, the length
/// of their strip layout before a change) take the length of the layout now, so that
/// the blocks keep their width when levels, spare terminals or the order change the
/// number of blocks. The start of the strip stays (or its anchor, if it has one);
/// strips made longer or shorter by hand keep their length. Returns how many changed.
pub fn refit_strip(prj: &mut Project, tag: &str, old: f32) -> usize {
    let new = crate::strips::strip_length(prj, tag);
    if new <= 0.0 || (new - old).abs() < 0.01 {
        return 0;
    }
    let fits = fitted(prj, tag, old);
    for &(ei, k, rotated) in &fits {
        let e = &mut prj.layout.enclosures[ei];
        let mut it = e.items[k].clone();
        if rotated {
            it.h = new;
        } else {
            it.w = new;
        }
        apply_one_anchor(e, &mut it);
        e.items[k] = it;
    }
    fits.len()
}

/// Runs `change` and fits terminal strip `tag`, if placed whole, to the length of its
/// blocks after it ([`refit_strip`]): the changes of levels, designations, order and
/// numbering go through here in every front end.
pub fn refitting<R>(prj: &mut Project, tag: &str, change: impl FnOnce(&mut Project) -> R) -> R {
    let length = crate::strips::strip_length(prj, tag);
    let out = change(prj);
    refit_strip(prj, tag, length);
    out
}

/// Gives terminal symbol `id` of strip `tag` the key `key` ([`crate::strips::set_key`]),
/// the one way the front ends change the number of a terminal symbol; the strip, if placed
/// whole, takes the length of its blocks after it. Every change of the key can change the
/// blocks, also a bare designation: it can join the block of another terminal or leave it.
pub fn set_terminal_key(prj: &mut Project, tag: &str, id: u64, key: &str) -> Result<bool, String> {
    refitting(prj, tag, |prj| crate::strips::set_key(prj, tag, id, key))
}

/// Gives terminals of strip `tag` a part ([`crate::strips::own_parts::set_part`]); the strip, if placed whole, takes
/// the length of its blocks after it.
pub fn set_terminal_part(prj: &mut Project, db: &crate::parts::PartsDb, tag: &str, ids: Option<&[u64]>, number: Option<&str>) -> Result<Vec<String>, String> {
    refitting(prj, tag, |prj| crate::strips::own_parts::set_part(prj, db, tag, ids, number))
}

/// Gives terminal symbol `(page, sym)` of strip `tag` the designation `new` as the terminal
/// strip window does ([`crate::strips::relabel`]); the strip, if placed whole, takes the
/// length of its blocks after it.
pub fn relabel_terminal(prj: &mut Project, tag: &str, page: usize, sym: usize, new: &str) -> Result<(), String> {
    refitting(prj, tag, |prj| crate::strips::relabel(prj, tag, page, sym, new))
}

/// The main part of a terminal strip: all its functions are terminals.
pub(crate) fn is_strip_part(main: &crate::parts::Part) -> bool {
    !main.functions.is_empty() && main.functions.iter().all(|f| f.kind == FnKind::Terminal)
}

/// The main part of a device among its parts, with its size: for a terminal strip (a
/// terminal part among them, and every part with functions one) its first terminal
/// part, wherever end brackets, end plates and other parts without functions stand in
/// the list; otherwise the first part with a size.
pub(crate) fn main_part<'p>(parts: &[(&'p crate::parts::Part, u32)]) -> Option<(&'p crate::parts::Part, [f32; 3])> {
    let sized = || parts.iter().filter_map(|(p, _)| p.size().map(|s| (*p, s)));
    let strip = parts.iter().all(|(p, _)| p.functions.is_empty() || is_strip_part(p));
    strip.then(|| sized().find(|(p, _)| is_strip_part(p))).flatten().or_else(|| sized().next())
}

/// Depth of a terminal strip: its parts stand side by side on the rail, the deepest
/// counts.
pub(crate) fn strip_depth(parts: &[(&crate::parts::Part, u32)]) -> f32 {
    parts.iter().filter_map(|(p, _)| p.size()).map(|s| s[2]).fold(0.0, f32::max)
}

/// Footprint of a fluid device group (valve terminal, service unit) placed as one
/// item: its base part if that has mounting data, otherwise its members side by side.
pub fn group_size(prj: &Project, tag: &str) -> Option<DeviceSize> {
    let g = prj.fluid.groups.iter().find(|g| g.tag == tag)?;
    if let Some([w, h, d]) = part_by_number(prj, &g.part).and_then(|p| p.size()) {
        return Some(DeviceSize { tag: tag.into(), part: g.part.clone(), w, h, d, from_part: true });
    }
    let members: Vec<DeviceSize> = g.members.iter().filter_map(|m| device_size(prj, m)).collect();
    if members.is_empty() {
        return None;
    }
    let w = members.iter().map(|m| m.w).sum();
    let h = members.iter().map(|m| m.h).fold(0.0, f32::max);
    let d = members.iter().map(|m| m.d).fold(0.0, f32::max);
    Some(DeviceSize { tag: tag.into(), part: g.part.clone(), w, h, d, from_part: true })
}

/// Where a device is in the panel layout: placed itself, as a member of a placed
/// fluid device group (valve terminal, service unit), or – for an electrical device
/// linked to a fluid device (solenoid coil) – where that fluid device is.
pub fn locate<'a>(prj: &'a Project, tag: &str) -> Option<(usize, &'a PanelItem)> {
    locate_by(prj, tag, &|t| prj.layout.find_device(t))
}

fn locate_by<'a>(prj: &'a Project, tag: &str, find: &dyn Fn(&str) -> Option<(usize, &'a PanelItem)>) -> Option<(usize, &'a PanelItem)> {
    let direct = |t: &str| find(t).or_else(|| prj.fluid.groups.iter().find(|g| g.members.iter().any(|m| m == t)).and_then(|g| find(&g.tag)));
    direct(tag).or_else(|| crate::electrofluid::fluid_devices_of(prj, tag).into_iter().find_map(direct))
}

/// Resolve a terminal by its designation, with legacy whole-strip placement as a
/// fallback. Ambiguous terminal positions never choose an arbitrary footprint; a strip
/// placed whole more than once resolves to its first placement. A further placement is
/// where its function is. For many symbols: [`DeviceItems::locate`].
pub fn locate_symbol<'a>(prj:&'a Project,s:&crate::model::SymbolInst)->Option<(usize,&'a PanelItem)> {
    locate_symbol_by(prj,s,&|tag| device_items(&prj.layout).filter(|(_,it)|it.tag==tag).collect())
}

/// The symbol without where and how large it is drawn: all of it the panel layout, the wiring and the routing read.
pub fn undrawn(s: &crate::model::SymbolInst) -> crate::model::SymbolInst {
    let mut s = s.clone();
    undraw(&mut s);
    s
}

/// Makes `s` [`undrawn`].
pub(crate) fn undraw(s: &mut crate::model::SymbolInst) {
    (s.pos, s.rot, s.mirror, s.size, s.label_place, s.xref_place) = (Default::default(), 0, false, None, None, None);
    s.outline.clear();
}

/// Whether two states of a page are the same to the panel layout: their symbols but for where they are drawn, and what
/// tells whether its terminals count ([`Project::analysed`]).
pub fn same_devices(a: &crate::model::Page, b: &crate::model::Page) -> bool {
    a.kind == b.kind && a.type_key == b.type_key && a.symbols.len() == b.symbols.len() && a.symbols.iter().zip(&b.symbols).all(|(a, b)| a == b || undrawn(a) == undrawn(b))
}

/// The device items of a layout with their enclosure, in their order.
fn device_items(layout:&Layout)->impl Iterator<Item=(usize,&PanelItem)> {
    layout.enclosures.iter().enumerate().flat_map(|(ei,e)|e.items.iter().map(move |it|(ei,it))).filter(|(_,it)|it.kind==ItemKind::Device)
}

/// The device items of a layout by their tag: finds the places of many symbols without a walk of the layout for each.
pub struct DeviceItems<'a>(HashMap<&'a str,Vec<(usize,&'a PanelItem)>>);

impl<'a> DeviceItems<'a> {
    pub fn new(layout:&'a Layout)->Self {
        let mut by_tag:HashMap<&str,Vec<(usize,&PanelItem)>>=HashMap::new();
        for (ei,it) in device_items(layout) {by_tag.entry(it.tag.as_str()).or_default().push((ei,it));}
        Self(by_tag)
    }

    /// [`locate_symbol`] in the layout of `prj`, the one these are the items of.
    pub fn locate(&self,prj:&'a Project,s:&crate::model::SymbolInst)->Option<(usize,&'a PanelItem)> {
        locate_symbol_by(prj,s,&|tag| self.0.get(tag).cloned().unwrap_or_default())
    }

    /// The enclosures the device `tag` has items in, else the one [`locate`] finds it in; an enclosure may come twice.
    pub fn enclosures(&self,prj:&'a Project,tag:&str)->Vec<usize> {
        let own:Vec<usize>=self.0.get(tag).into_iter().flatten().map(|(ei,_)|*ei).collect();
        if !own.is_empty() {return own;}
        locate_by(prj,tag,&|t|self.0.get(t).and_then(|v|v.first().copied())).map(|(ei,_)|ei).into_iter().collect()
    }
}

/// [`DeviceItems`] that borrow nothing, to be kept beside the project they are of.
#[derive(Clone,Debug,Default,PartialEq)]
pub struct ItemPlaces(HashMap<String,Vec<(usize,usize)>>);

impl ItemPlaces {
    pub fn new(layout:&Layout)->Self {
        let mut by_tag:HashMap<String,Vec<(usize,usize)>>=HashMap::new();
        for (ei,e) in layout.enclosures.iter().enumerate() {
            for (i,it) in e.items.iter().enumerate().filter(|(_,it)|it.kind==ItemKind::Device) {by_tag.entry(it.tag.clone()).or_default().push((ei,i));}
        }
        Self(by_tag)
    }

    /// [`locate_symbol`] in the layout of `prj`, the one these are the items of.
    pub fn locate<'a>(&self,prj:&'a Project,s:&crate::model::SymbolInst)->Option<(usize,&'a PanelItem)> {
        locate_symbol_by(prj,s,&|tag| self.0.get(tag).into_iter().flatten().map(|&(ei,i)|(ei,&prj.layout.enclosures[ei].items[i])).collect())
    }
}

fn locate_symbol_by<'a>(prj:&'a Project,s:&crate::model::SymbolInst,items:&dyn Fn(&str)->Vec<(usize,&'a PanelItem)>)->Option<(usize,&'a PanelItem)> {
    let s = prj.function_of(s);
    let all=items(&s.tag);
    if prj.symbol(&s.sym).is_none_or(|d|s.func(&d)!=crate::symbols::Func::Terminal) {
        if !all.iter().any(|(_,it)|it.single_part) {return locate_by(prj,&s.tag,&|t|items(t).first().copied());}
        let selected=s.selected_part_number(prj);
        let matching:Vec<_>=all.iter().copied().filter(|(_,it)|selected.is_none_or(|part|part==it.part)).collect();
        return if matching.len()==1 {Some(matching[0])} else if all.len()==1 {Some(all[0])} else {None};
    }
    // Under its own designation, else, on an upper level of a block, under the one of its base. The base is a search of the
    // project: only for a strip whose terminals are placed one by one.
    let named=|label:&str| {
        let mut exact=all.iter().copied().filter(|(_,it)|it.terminal==label);
        (exact.next(),exact.next().is_some())
    };
    let mut found=named(&s.label);
    if found.0.is_none() && all.iter().any(|(_,it)|!it.terminal.is_empty()) {
        if let Some(base)=crate::model::terminal_blocks::base(prj,s).filter(|b|!b.label.is_empty()) {found=named(&base.label);}
    }
    match found {
        (_,true) => return None,
        (Some(first),_) => return Some(first),
        _ => {}
    }
    all.iter().copied().find(|(_,it)|it.terminal.is_empty())
}

/// Devices with parts that are not placed in any enclosure yet, and fluid device
/// groups whose members are not placed. Devices whose parts have no mounting data
/// (e.g. motors in the field) are not listed, nor members of a placed group and coils
/// on a placed valve.
pub fn devices_to_place(prj: &Project) -> Vec<DeviceSize> {
    let groups = prj.fluid.groups.iter().map(|g| g.tag.as_str()).filter(|t| !t.is_empty() && !prj.devices.contains_key(*t));
    let mut v: Vec<DeviceSize> = prj
        .devices
        .keys()
        .map(String::as_str)
        .chain(groups)
        .filter(|t| locate(prj, t).is_none())
        .filter(|t| !prj.fluid.groups.iter().any(|g| g.tag == **t && g.members.iter().any(|m| prj.layout.find_device(m).is_some())))
        .filter_map(|t| device_size(prj, t))
        .collect();
    v.sort_by(|a, b| crate::model::natural_cmp(&a.tag, &b.tag));
    v.dedup_by(|a, b| a.tag == b.tag);
    v
}

/// Places a device on the mounting plate with its top left corner at `at` (snapped,
/// rail aware).
pub fn place_device(prj: &mut Project, enc: usize, tag: &str, at: P) -> Option<u64> {
    place_device_on(prj, enc, tag, at, Face::Plate)
}

/// Places a device on the mounting plate or the door.
pub fn place_device_on(prj: &mut Project, enc: usize, tag: &str, at: P, face: Face) -> Option<u64> {
    let e = prj.layout.enclosures.get(enc)?;
    let mut item = device_preview(prj, e, tag, at, face);
    let id = prj.new_id();
    item.id = id;
    prj.layout.enclosures[enc].items.push(item);
    Some(id)
}

/// The mounted position and dimensions used both for the placement ghost and the final drop.
pub fn device_preview(prj: &Project, e: &Enclosure, tag: &str, at: P, face: Face) -> PanelItem {
    let size = device_size(prj, tag).unwrap_or(DeviceSize {
        tag: tag.into(),
        part: String::new(),
        w: DEFAULT_DEVICE.0,
        h: DEFAULT_DEVICE.1,
        d: DEFAULT_DEVICE.2,
        from_part: false,
    });
    let rail_mount = part_by_number(prj, &size.part).map(|p| p.effective_rail_mount()).unwrap_or_default();
    // Placed again it keeps the drilling pattern chosen for it and the clearances given by hand.
    let was = prj.layout.find_device(tag).map(|(_, was)| was).filter(|was| !tag.is_empty() && was.part == size.part);
    let mut item = PanelItem {
        rail_mount,
        pattern: was.map(|was| was.pattern.clone()).unwrap_or_default(),
        clearances: was.map(|was| was.clearances).unwrap_or_default(),
        kind: ItemKind::Device,
        tag: tag.into(),
        part: size.part,
        x: snap(at.x),
        y: snap(at.y),
        w: size.w,
        h: size.h,
        d: size.d,
        face,
        ..Default::default()
    };
    stand_on_floor(e, &mut item);
    snap_device(e, &mut item);
    item
}

/// The width, height and depth a device or accessory has from its part, as it is turned; `None` where the part has none.
pub fn size_from_part(prj: &Project, it: &PanelItem) -> Option<[f32; 3]> {
    if !matches!(it.kind, ItemKind::Device | ItemKind::Accessory) {
        return None;
    }
    let whole = it.kind == ItemKind::Device && it.terminal.is_empty() && !it.single_part;
    let device = whole.then(|| device_size(prj, &it.tag)).flatten().filter(|s| s.from_part && s.part == it.part).map(|s| [s.w, s.h, s.d]);
    let [w, h, d] = device.or_else(|| part_by_number(prj, &it.part)?.size())?;
    Some(if device_rotation(prj, it).is_quarter() { [h, w, d] } else { [w, h, d] })
}

/// Gives an item the size of its part again ([`size_from_part`]); one on a rail stays in the middle of it. False where the
/// part has no size.
pub fn take_part_size(prj: &Project, e: &Enclosure, it: &mut PanelItem) -> bool {
    let Some(size) = size_from_part(prj, it) else { return false };
    [it.w, it.h, it.d] = size;
    if it.seated_on_rail {
        snap_to_rail(e, it);
    }
    true
}

/// Technical value of a part as a number ("Outside: 25" → 25).
pub fn tech_number(part: &crate::parts::Part, name: &str) -> Option<f32> {
    part.dimension_mm(name)
}

/// Clamping range of a cable gland part in mm (technical data "Clamping range min" /
/// "max"), from the project's parts or the catalog.
pub fn clamping_range(prj: &Project, part: &str) -> Option<(f32, f32)> {
    let p = part_by_number(prj, part)?;
    Some((tech_number(&p, "Clamping range min")?, tech_number(&p, "Clamping range max")?))
}

/// Faces an accessory can be mounted on (part data `Faces: Left, Right`); all faces
/// without data.
pub fn allowed_faces(part: &crate::parts::Part) -> Vec<Face> {
    match part.data_value("Faces").as_deref() {
        Some(list) => list.split([',', ';']).filter_map(Face::from_key).collect(),
        None => Face::ALL.to_vec(),
    }
}

/// A cutout item over `area` of a face, through its sheet.
pub fn new_cutout(prj: &mut Project, ei: usize, face: Face, area: R) -> PanelItem {
    let e = &prj.layout.enclosures[ei];
    let (z, d) = match face {
        Face::Plate => (-PLATE_THICKNESS, PLATE_THICKNESS),
        Face::Door => (0.0, 2.0),
        // Through the sheet of a mounting plane.
        Face::Plane(..) => {
            let sheet = plane_of(e, face).map_or(PLATE_THICKNESS, |pl| pl.thickness);
            (-sheet, sheet)
        }
        _ => (-e.wall(), e.wall()),
    };
    PanelItem { id: prj.new_id(), kind: ItemKind::Cutout, x: area.min.x, y: area.min.y, w: area.width(), h: area.height(), z, d, face, ..Default::default() }
}

/// An accessory (fan, gland, light, …) of a part with its top left corner at `at` on
/// a face: its size from the part, sticking out of the face as far as the part data
/// `Outside` says.
pub fn new_accessory(prj: &mut Project, part: &str, face: Face, at: P) -> PanelItem {
    PanelItem { id: prj.new_id(), ..accessory(prj, part, face, at) }
}

/// [`new_accessory`] without an id.
pub fn accessory(prj: &Project, part: &str, face: Face, at: P) -> PanelItem {
    let pd = part_by_number(prj, part).map(std::borrow::Cow::into_owned);
    let [w, h, d] = pd.as_ref().and_then(|p| p.size()).unwrap_or([DEFAULT_DEVICE.0, DEFAULT_DEVICE.1, DEFAULT_DEVICE.2]);
    let outside = pd.as_ref().and_then(|p| tech_number(p, "Outside")).unwrap_or(0.0);
    PanelItem { kind: ItemKind::Accessory, part: part.into(), x: snap(at.x), y: snap(at.y), w, h, d, z: -outside, face, ..Default::default() }
}

/// Places an accessory on a face of an enclosure; on the wall of a room a part with a
/// mounting height (technical data) goes at that height, a frame that joins two
/// enclosures into the nearest opening of the side wall made for it.
pub fn place_accessory(prj: &mut Project, enc: usize, part: &str, face: Face, at: P) -> Option<u64> {
    prj.layout.enclosures.get(enc)?;
    let mut item = new_accessory(prj, part, face, at);
    if fit::into_opening(prj, enc, &mut item) {
        return Some(fit::add_panel(prj, enc, item));
    }
    stand_on_floor(&prj.layout.enclosures[enc], &mut item);
    // Outlets and switches go on the walls of a room at their usual height.
    if let Some(height) = part_by_number(prj, part).and_then(|p| tech_number(&p, "Mounting height")) {
        at_mounting_height(&prj.layout.enclosures[enc], &mut item, height);
    }
    Some(fit::add_panel(prj, enc, item))
}

/// Devices whose centre lies on a horizontal rail are centred on it and mounted on
/// top of it; otherwise they sit directly on the plate (or a wall of a room).
pub fn snap_to_rail(e: &Enclosure, item: &mut PanelItem) {
    if pairs::on_surface_point(e, item) {
        return;
    }
    seat_or_free(e, item);
    pairs::drop_moved(e, item);
}

fn seat_or_free(e: &Enclosure, item: &mut PanelItem) {
    item.seated_on_rail = false;
    let left=e.item(item.mounted_on).filter(|i|i.kind==ItemKind::Rail).map(|rail|rail.mounted_on);
    if let Some(on)=left {item.mounted_on=on;}
    if rack::snap_into_rack(e, item) {
        return;
    }
    if item.kind != ItemKind::Device || (!e.is_plate_face(item.face) && !e.is_room()) {
        return;
    }
    let distance=|rail:&PanelItem| {
        let anchor=item.rail_anchor_for(!rail.horizontal());
        if rail.horizontal() {(anchor.y-rail.center().y).abs()} else {(anchor.x-rail.center().x).abs()}
    };
    let rail = e
        .items
        .iter()
        .filter(|r| {
            r.kind == ItemKind::Rail
                && r.face == item.face
                && if r.horizontal() {
                    let c=item.rail_anchor_for(false);r.spans(c.x) && distance(r)<=item.h/2.
                } else {
                    let c=item.rail_anchor_for(true);r.spans(c.y) && distance(r)<=item.w/2.
                }
        })
        .min_by(|a,b|distance(a).total_cmp(&distance(b)));
    match rail {
        Some(r) => item.seat_on(r),
        // Over a busbar system: mounted onto its bars.
        None => {
            item.rail_vertical=false;
            // Off a rail of the face: on the face, not at the height it had on the rail.
            if left==Some(0) {item.mounting_explicit=false;}
            let support=e.item(item.mounted_on).filter(|i|i.kind==ItemKind::MountingPlate).map(|i|i.z+i.d)
                .unwrap_or(if item.mounting_explicit {item.z} else {0.});
            let on = busbars(e, item).next().map_or(support, |b| b.z + b.d);
            item.z = on;
        }
    }
}

/// Snap a single device to its support and to a nearby free side of another
/// device in the same row. Use the same result for the ghost, placement and drag.
pub fn snap_device(e: &Enclosure, item: &mut PanelItem) {
    snap_to_rail(e, item);
    if item.kind != ItemKind::Device || !e.is_plate_face(item.face) || (is_rack(e) && item.face == Face::Plate) || e.is_room() || item.rail_vertical {
        return;
    }
    const REACH: f32 = 4.0;
    let mut best = None;
    let mut distance = f32::INFINITY;
    let area = mounting_area(e, item.face);
    let support_z = item.z + item.rail_mount.clip_on;
    let neighbors = || {
        e.items
            .iter()
            .filter(|n| n.kind == ItemKind::Device && n.id != item.id && n.face == item.face && (n.z + n.rail_mount.clip_on - support_z).abs() < 0.01)
    };
    for n in neighbors() {
        let y = n.rail_anchor().y - item.h / 2. - item.rail_mount.center_offset;
        if (y - item.y).abs() > REACH {
            continue;
        }
        for x in [n.x - item.w, n.x + n.w] {
            let dx = x - item.x;
            let dy = y - item.y;
            let d = dx * dx + dy * dy;
            if dx.abs() > REACH || d >= distance {
                continue;
            }
            let mut candidate = item.clone();
            candidate.x = x;
            candidate.y = y;
            snap_to_rail(e, &mut candidate);
            let rect = candidate.rect();
            if (candidate.y - y).abs() > 0.01 || (candidate.z - item.z).abs() > 0.01 || !area.contains_rect(&rect) {
                continue;
            }
            if neighbors().any(|other| {
                let r = other.rect();
                rect.min.x < r.max.x - 0.01 && r.min.x < rect.max.x - 0.01 && rect.min.y < r.max.y - 0.01 && r.min.y < rect.max.y - 0.01
            }) {
                continue;
            }
            best = Some(candidate);
            distance = d;
        }
    }
    if let Some(candidate) = best {
        *item = candidate;
    }
}

/// The busbar systems of the item's face it lies over.
fn busbars<'a>(e: &'a Enclosure, item: &'a PanelItem) -> impl Iterator<Item = &'a PanelItem> {
    let r = item.rect();
    e.items.iter().filter(move |b| {
        let rb = b.rect();
        b.kind == ItemKind::Busbar && b.face == item.face && b.id != item.id && r.min.x < rb.max.x && rb.min.x < r.max.x && r.min.y < rb.max.y && rb.min.y < r.max.y
    })
}

/// The busbar system a device is mounted on (by id): one it lies over, the device in
/// front of its bars. Devices on the same busbar system are connected by its bars.
pub fn busbar_of(e: &Enclosure, item: &PanelItem) -> Option<u64> {
    if item.kind != ItemKind::Device {
        return None;
    }
    busbars(e, item).find(|b| item.z >= b.z + b.d - 0.5).map(|b| b.id)
}

/// How far apart (mm) the busbar systems of two bayed enclosures may end at their common
/// side to be joined through it.
pub const BUSBAR_JOINT: f32 = 100.0;

/// The busbar system a device is mounted on, across a line-up: the enclosure and the
/// busbar item it begins with on the left. The busbar systems of bayed enclosures that
/// meet at their common side (the same part at the same height, their ends no more
/// than [`BUSBAR_JOINT`] mm apart) are one system, joined through the side; the devices
/// on it are connected by its bars in whichever of the enclosures they are (`pos`:
/// [`positions`]).
pub fn busbar_system(layout: &Layout, pos: &[V3], ei: usize, item: &PanelItem) -> Option<(usize, u64)> {
    let mut at = (ei, busbar_of(layout.enclosures.get(ei)?, item)?);
    while let Some(left) = joined_on_the_left(layout, pos, at) {
        at = left;
    }
    Some(at)
}

/// The busbar system in the enclosure bayed on the left that the busbar item `bar` of
/// an enclosure is joined with.
fn joined_on_the_left(layout: &Layout, pos: &[V3], (ei, bar): (usize, u64)) -> Option<(usize, u64)> {
    let left = neighbours(layout, ei).0?;
    let (e, l) = (&layout.enclosures[ei], &layout.enclosures[left]);
    let b = e.items.iter().find(|i| i.id == bar)?;
    let height = |k: usize, it: &PanelItem| pos[k][1] + it.y;
    let other = l.items.iter().find(|o| {
        let gap = (b.x + e.face_offset(b.face).x) + (l.width - (o.x + o.w + l.face_offset(o.face).x));
        o.kind == ItemKind::Busbar && o.face == b.face && o.part == b.part && (height(left, o) - height(ei, b)).abs() < 1.0 && (o.h - b.h).abs() < 1.0 && gap <= BUSBAR_JOINT
    })?;
    Some((left, other.id))
}

// ---------------------------------------------------------------------- checks

/// Pairs of items that occupy the same space (or are mounted over a cutout). Boxes
/// are checked first; where a device with a 3D model is involved, the models
/// themselves must penetrate each other (also door devices against the equipment
/// of the mounting plate).
pub fn collisions(e: &Enclosure, parts: &[crate::parts::Part]) -> Vec<(u64, u64)> {
    let mut v = Vec::new();
    for (i, a) in e.items.iter().enumerate() {
        for b in &e.items[i + 1..] {
            // A turned cutout reaches over its width and height.
            let area = |i: &PanelItem| if i.kind == ItemKind::Cutout && i.cutout.angle != 0.0 { crate::production::item_opening(i).bounds() } else { i.rect() };
            let (ra, rb) = (area(a), area(b));
            let eps = 0.01;
            let xy = ra.min.x < rb.max.x - eps && rb.min.x < ra.max.x - eps && ra.min.y < rb.max.y - eps && rb.min.y < ra.max.y - eps;
            if a.kind == ItemKind::Cutout || b.kind == ItemKind::Cutout {
                // Anything fastened to the plate / door must not sit over an opening;
                // accessories (fans, glands) are mounted into theirs.
                let other = if a.kind == ItemKind::Cutout { b } else { a };
                if a.face == b.face && xy && !matches!(other.kind, ItemKind::Cutout | ItemKind::Accessory | ItemKind::MountingPlate) && other.z <= eps {
                    v.push((a.id, b.id));
                }
                continue;
            }
            let (ba, bb) = (item_box(e, a), item_box(e, b));
            if !(0..3).all(|k| ba.0[k] < bb.1[k] - eps && bb.0[k] < ba.1[k] - eps) {
                continue;
            }
            // Crossing rails / ducts of the same kind are joined, not colliding.
            let joint = a.face == b.face && a.kind == b.kind && a.kind != ItemKind::Device && a.horizontal() != b.horizontal();
            if joint {
                continue;
            }
            let modelled = |it: &PanelItem| it.kind == ItemKind::Device && crate::parts::part_in(parts, &it.part).is_some_and(|p| p.model_3d.is_some());
            if (modelled(a) || modelled(b)) && !surfaces_intersect(&item_surface(e, a, parts), &item_surface(e, b, parts)) {
                continue;
            }
            v.push((a.id, b.id));
        }
    }
    v
}

/// Area of a face where items can be mounted: the plate, the door and the walls
/// within their flanges.
pub fn mounting_area(e: &Enclosure, face: Face) -> R {
    let (w, h) = e.face_size(face);
    let f = if e.is_plate_face(face) { 0.0 } else { e.flange().min(w / 3.0).min(h / 3.0) };
    R::from_points(p(f, f), p(w - f, h - f))
}

/// Items that leave the mounting plate (door and walls: their area inside the flanges)
/// or reach further into the enclosure than it allows (door devices: the mounting
/// plate), and items on a side that is open (bayed).
pub fn outside(e: &Enclosure) -> Vec<u64> {
    let room = |f: Face| e.face_room(f);
    e.items
        .iter()
        .filter(|i| {
            let area = mounting_area(e, i.face).expand(0.01);
            let open = (i.face == Face::Left && e.build.left_open) || (i.face == Face::Right && e.build.right_open);
            !area.contains_rect(&i.rect())
                || open
                || match i.face {
                    Face::Door => item_box(e, i).0[2] < PLATE_Z,
                    f => i.z + i.d > room(f),
                }
        })
        .map(|i| i.id)
        .collect()
}

// ---------------------------------------------------------------------- routing

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Route {
    /// Path on the plate (plate coordinates).
    pub points: Vec<P>,
    /// Length along the plate (without the vertical parts and reserve).
    pub plate_length: f32,
    pub via_ducts: bool,
    /// Stretches of the ducts the wire runs through.
    pub runs: Vec<DuctRun>,
    /// The path in space, with the height above the plate, of a wire that leaves the ducts
    /// along a routing path; otherwise empty: it keeps one height.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub space: Vec<V3>,
    /// On the door: it runs straight out of its connection points and in a loop round the
    /// hinge ([`crate::model::routing3d::RoutingRules::hinge_loop`], or laid by hand).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub looped: bool,
    /// On the door: how far (mm) it runs over the middle of the cable ducts there ([`door_depth`]).
    #[serde(default, skip_serializing_if = "flat")]
    pub lift: f32,
    /// On the door: its lanes beside the routes it follows there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lanes: Vec<crate::model::routing3d::DoorLane>,
}

impl Route {
    /// No path at all.
    fn none() -> Route {
        Route { points: Vec::new(), plate_length: 0.0, via_ducts: false, runs: Vec::new(), space: Vec::new(), looped: false, lift: 0.0, lanes: Vec::new() }
    }

    /// The path with its heights above the plate, `height` where it keeps one.
    pub fn in_space(&self, height: f32) -> Vec<V3> {
        if self.space.is_empty() { self.points.iter().map(|q| [q.x, q.y, height]).collect() } else { self.space.clone() }
    }
}

fn flat(lift: &f32) -> bool {
    *lift == 0.0
}

/// Stretch of a duct a wire runs through: from / to along the duct's axis (x of
/// horizontal, y of vertical ducts), `from <= to`.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DuctRun {
    pub duct: u64,
    pub from: f32,
    pub to: f32,
}

/// Where a wire starts on the plate and in which direction it leaves its connection
/// point (`None`: no direction, e.g. the device centre).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WireEnd {
    pub pos: P,
    pub exit: Option<Exit>,
}

impl WireEnd {
    pub fn at(pos: P) -> WireEnd {
        WireEnd { pos, exit: None }
    }

    /// `q` lies in the direction the wire leaves in.
    fn ahead(&self, q: P) -> bool {
        let a = self.pos;
        match self.exit {
            Some(Exit::Up) => q.y < a.y - 0.5,
            Some(Exit::Down) => q.y > a.y + 0.5,
            Some(Exit::Left) => q.x < a.x - 0.5,
            Some(Exit::Right) => q.x > a.x + 0.5,
            Some(Exit::Front) | None => true,
        }
    }
}

/// Manhattan length of a polyline.
fn manhattan(a: P, b: P) -> f32 {
    (a.x - b.x).abs() + (a.y - b.y).abs()
}

fn closest_on_segment(q: P, a: P, b: P) -> P {
    let ab = b - a;
    let l2 = ab.x * ab.x + ab.y * ab.y;
    if l2 <= f32::EPSILON {
        return a;
    }
    let t = (((q.x - a.x) * ab.x + (q.y - a.y) * ab.y) / l2).clamp(0.0, 1.0);
    a + ab * t
}

/// How far past the devices a wire without cable ducts runs (mm, see [`direct_route`]).
const DIRECT_CLEAR: f32 = 25.0;

/// The way of a wire in an enclosure without cable ducts: out of each connection point
/// in the direction it leaves it, past the devices there (the row on its rail), then
/// across (below a row both leave downwards, above one both leave upwards).
fn direct_route(e: &Enclosure, from: WireEnd, to: WireEnd) -> Route {
    let devices: Vec<R> = e.items.iter().filter(|i| i.kind == ItemKind::Device && i.face == Face::Plate).map(|i| i.rect()).collect();
    let out = |end: WireEnd| -> P {
        let mut q = end.pos;
        for _ in 0..devices.len() {
            // On its outline too (the connection points of most devices).
            let on = |r: &&R| q.x >= r.min.x - 0.5 && q.x <= r.max.x + 0.5 && q.y >= r.min.y - 0.5 && q.y <= r.max.y + 0.5;
            let Some(r) = devices.iter().find(on) else { break };
            q = match end.exit {
                Some(Exit::Up) => p(q.x, r.min.y - DIRECT_CLEAR),
                Some(Exit::Down) => p(q.x, r.max.y + DIRECT_CLEAR),
                Some(Exit::Left) => p(r.min.x - DIRECT_CLEAR, q.y),
                Some(Exit::Right) => p(r.max.x + DIRECT_CLEAR, q.y),
                Some(Exit::Front) | None => break,
            };
        }
        q
    };
    let (a, b) = (from.pos, to.pos);
    let (a1, b1) = (out(from), out(to));
    let vertical = |x: Option<Exit>| matches!(x, Some(Exit::Up | Exit::Down));
    // Moved on (`more`: downwards or to the right) past every device the run across at
    // `at` from `s` to `t` (along x when `along_x`) passes through.
    let past = |mut at: f32, s: f32, t: f32, along_x: bool, more: bool| {
        for _ in 0..devices.len() {
            let (lo, hi) = (s.min(t), s.max(t));
            let hit = devices.iter().find(|r| match along_x {
                true => at > r.min.y && at < r.max.y && r.max.x > lo && r.min.x < hi,
                false => at > r.min.x && at < r.max.x && r.max.y > lo && r.min.y < hi,
            });
            let Some(r) = hit else { break };
            at = match (along_x, more) {
                (true, true) => r.max.y + DIRECT_CLEAR,
                (true, false) => r.min.y - DIRECT_CLEAR,
                (false, true) => r.max.x + DIRECT_CLEAR,
                (false, false) => r.min.x - DIRECT_CLEAR,
            };
        }
        at
    };
    let mut points = vec![a, a1];
    match (from.exit, to.exit) {
        (Some(Exit::Down), Some(Exit::Down)) | (Some(Exit::Up), Some(Exit::Up)) => {
            let down = from.exit == Some(Exit::Down);
            let y = past(if down { a1.y.max(b1.y) } else { a1.y.min(b1.y) }, a1.x, b1.x, true, down);
            points.extend([p(a1.x, y), p(b1.x, y)]);
        }
        (Some(Exit::Left), Some(Exit::Left)) | (Some(Exit::Right), Some(Exit::Right)) => {
            let right = from.exit == Some(Exit::Right);
            let x = past(if right { a1.x.max(b1.x) } else { a1.x.min(b1.x) }, a1.y, b1.y, false, right);
            points.extend([p(x, a1.y), p(x, b1.y)]);
        }
        // Opposite: round the devices between at the nearer side.
        (Some(Exit::Up), Some(Exit::Down)) | (Some(Exit::Down), Some(Exit::Up)) => {
            let (left, right) = (past(a1.x, a1.y, b1.y, false, false), past(a1.x, a1.y, b1.y, false, true));
            let x = if (a1.x - left).abs() + (b1.x - left).abs() <= (right - a1.x).abs() + (right - b1.x).abs() { left } else { right };
            points.extend([p(x, a1.y), p(x, b1.y)]);
        }
        (Some(Exit::Left), Some(Exit::Right)) | (Some(Exit::Right), Some(Exit::Left)) => {
            let (up, down) = (past(a1.y, a1.x, b1.x, true, false), past(a1.y, a1.x, b1.x, true, true));
            let y = if (a1.y - up).abs() + (b1.y - up).abs() <= (down - a1.y).abs() + (down - b1.y).abs() { up } else { down };
            points.extend([p(a1.x, y), p(b1.x, y)]);
        }
        (x, _) if vertical(x) => points.push(p(a1.x, b1.y)),
        _ => points.push(p(b1.x, a1.y)),
    }
    points.extend([b1, b]);
    points.dedup_by(|q, r| q.same(*r));
    let plate_length = points.windows(2).map(|s| manhattan(s[0], s[1])).sum();
    Route { points, plate_length, via_ducts: false, runs: Vec::new(), space: Vec::new(), looped: false, lift: 0.0, lanes: Vec::new() }
}

/// Routes a wire from `a` to `b` through the cable duct network (shortest path).
/// Without ducts the wire runs directly (orthogonally, see [`direct_route`]).
pub fn route(e: &Enclosure, a: P, b: P) -> Route {
    route_ends(e, WireEnd::at(a), WireEnd::at(b))
}

/// Like [`route`]; each end enters the nearest duct in the direction it leaves its
/// connection point (a terminal at the top goes into the duct above), or the nearest
/// duct if there is none in that direction.
pub fn route_ends(e: &Enclosure, from: WireEnd, to: WireEnd) -> Route {
    route_weighted(e, from, to, &|_, _, _| 1.0)
}

/// Route on the door (door coordinates) through the cable ducts on the door. Routing paths
/// are left out, as with [`route_weighted`].
pub fn route_door(e: &Enclosure, from: P, to: P) -> Route {
    Network::of_face(e, Face::Door).route(WireEnd::at(from), WireEnd::at(to), None, &|_, _, _| 1.0)
}

/// A point on the door a route is led through by hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DoorStep {
    pub to: P,
    /// The stretch to it runs straight at any angle.
    pub slant: bool,
    /// The stretch to it is laid automatically, through the cable ducts on the door.
    pub auto: bool,
}

/// How a route is led along the door by hand ([`led_on_door`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DoorLead {
    steps: Vec<DoorStep>,
    /// The stretch from the last of them on over the hinge is laid automatically.
    over_auto: bool,
    /// They are those of the route it follows, with the bend to the hinge.
    follows: bool,
    /// [`Route::lift`].
    lift: f32,
    lanes: Vec<crate::model::routing3d::DoorLane>,
}

/// Route on the door (door coordinates) through the points it is led through by hand: a stretch
/// neither slanted nor automatic runs in right angles,
/// first up or down where it leaves `from` like that (`upright`), then on as it came. Where
/// that turns back on the spot or leaves no room for bends of `radius`, a stretch turns the
/// other way round or, over an offset too small for two bends, leans as in the cabinet
/// (`routing3d::manual`). It turns the other way round too where it would run through a device.
pub fn route_door_through(e: &Enclosure, from: P, upright: bool, through: &[DoorStep], radius: f32) -> Route {
    let small = |d: [f32; 2]| d[0].min(d[1]) < 2.0 * radius + 1.0 && d[0].max(d[1]) * MOST_LEAN >= d[0].min(d[1]);
    // How many devices a stretch runs through, without those it begins or ends at.
    let devices: Vec<R> = e.items.iter().filter(|i| i.kind == ItemKind::Device && i.face == Face::Door).map(|i| i.rect()).collect();
    let met = |a: P, over: &[P], b: P| {
        let line: Vec<P> = std::iter::once(a).chain(over.iter().copied()).chain([b]).collect();
        let at = |r: &R, q: P| q.x >= r.min.x && q.x <= r.max.x && q.y >= r.min.y && q.y <= r.max.y;
        let within = |r: &R, a: P, b: P| a.x.min(b.x) < r.max.x && a.x.max(b.x) > r.min.x && a.y.min(b.y) < r.max.y && a.y.max(b.y) > r.min.y;
        devices.iter().filter(|r| !at(r, a) && !at(r, b) && line.windows(2).any(|s| within(r, s[0], s[1]))).copied().collect::<Vec<R>>()
    };
    let ducts: Vec<R> = e.items.iter().filter(|i| i.is_open_duct() && i.face == Face::Door).map(|i| i.rect()).collect();
    // The ways from `a` to `b` on either side past the device `r` between them: aside in the
    // cable duct before it, or halfway to it.
    let past = |a: P, b: P, r: &R| -> Vec<Vec<P>> {
        let aside = radius + 5.0;
        let upright = (b.y - a.y).abs() >= (b.x - a.x).abs();
        let turned = |q: P| if upright { q } else { p(q.y, q.x) };
        let (a, b, lo, hi) = (turned(a), turned(b), turned(r.min), turned(r.max));
        let edge = if b.y > a.y { lo.y } else { hi.y };
        let between = |y: f32| (y - a.y) * (edge - y) > 0.0;
        let duct = ducts.iter().map(|d| (turned(d.min), turned(d.max))).filter(|(lo, hi)| hi.x - lo.x > hi.y - lo.y).map(|(lo, hi)| (lo.y + hi.y) / 2.0).find(|y| between(*y));
        let over = duct.unwrap_or((a.y + edge) / 2.0);
        // Level with the end that lies beside the device already.
        let beside = |out: &dyn Fn(f32) -> bool, x: f32| [b.x, a.x].into_iter().find(|v| out(*v)).unwrap_or(x);
        let sides = [beside(&|v| v < lo.x, lo.x - aside), beside(&|v| v > hi.x, hi.x + aside)];
        let line = |x: f32| {
            let mut line = vec![a, p(a.x, over), p(x, over), p(x, b.y), b];
            line.dedup_by(|q, r| (q.x - r.x).hypot(q.y - r.y) < 0.5);
            line.into_iter().filter(|q| *q != a && *q != b).map(turned).collect::<Vec<P>>()
        };
        sides.map(line).to_vec()
    };
    // The best way so far for each way the last stretch may run: what speaks against it (bends
    // without room and stretches not through the cable ducts, devices in the way, stretches
    // that lean, turns other than it came, those not through the ducts, the length with that
    // outside of the ducts counted several times), its points, whether it arrives up or down.
    let steps = through.len();
    let mut best = vec![([0; 6], vec![from], upright)];
    for (i, &DoorStep { to: q, slant, auto }) in through.iter().enumerate() {
        let mut next: Vec<([usize; 6], Vec<P>, bool)> = Vec::new();
        for (cost, line, upright) in &best {
            let at = line[line.len() - 1];
            let d = [(q.x - at.x).abs(), (q.y - at.y).abs()];
            if d[0].max(d[1]) <= 1e-3 {
                next.push((*cost, line.clone(), *upright));
                continue;
            }
            let square = !slant && d[0].min(d[1]) > 0.5;
            let corner = |up: bool| Some(if up { p(at.x, q.y) } else { p(q.x, at.y) });
            // As it came, unless that turns back at once.
            let back = |over: Option<P>| line.len() > 1 && over.is_some_and(|c| tight_turns(&[line[line.len() - 2], at, c], 0.0) > 0);
            let first = *upright ^ back(corner(*upright));
            let laid = auto.then(|| route_door(e, at, q)).filter(|r| r.points.len() > 1);
            let laid = laid.map(|r| in_line(r.points, 2.0 * radius + 1.0)).map(|line| (line[1..line.len() - 1].to_vec(), [0; 3]));
            let ways = if square { vec![(corner(first), [0, 0, 0]), (corner(!first), [0, 0, 1])] } else { vec![(None, [0; 3])] };
            let ways = ways.into_iter().chain((square && small(d)).then_some((None, [0, 1, 0]))).map(|(over, against)| (over.into_iter().collect::<Vec<P>>(), against));
            let mut ways: Vec<(Vec<P>, [usize; 3])> = laid.into_iter().chain(ways).collect();
            let mut lengths = Vec::new();
            if auto && square {
                // Through the other cable ducts across the door, too, not only those next to its ends.
                let level = ducts.iter().filter(|r| r.max.x - r.min.x > r.max.y - r.min.y && [at.x, q.x].iter().any(|x| (r.min.x..=r.max.x).contains(x)));
                ways.extend(level.map(|r| (r.min.y + r.max.y) / 2.0).map(|y| (vec![p(at.x, y), p(q.x, y)], [0; 3])));
            }
            if auto {
                // Past the devices, where there is a way.
                if let Some(r) = ways.iter().skip(1).find_map(|(over, _)| met(at, over, q).first().copied()) {
                    ways.extend(past(at, q, &r).into_iter().map(|over| (over, [0; 3])));
                }
                // Where one turns back on the spot: in a bow beside the way it came.
                let bows: Vec<_> = ways.iter().flat_map(|(over, _)| bows(line, over, q, 2.0 * radius + 2.0)).collect();
                let round = bows.len();
                // (As bad as one that leans, twice where it comes back to the way it came on.)
                ways.extend(bows.into_iter().map(|over| {
                    let met = meets(line, &over, q);
                    (over, [0, 1 + usize::from(met), 0])
                }));
                let through: Vec<usize> = ways.iter().map(|(over, _)| met(at, over, q).len()).collect();
                let fewest = through.iter().copied().min().unwrap_or(0);
                // Through the cable ducts, unless that is a long way round: from one point to the
                // next, as they were clicked, sooner than from and to the ends of the route.
                let bare = if i > 0 && i + 1 < steps { BESIDE_DUCTS } else { DOOR_DUCTS };
                let costs: Vec<f32> = ways.iter().map(|(over, _)| door_cost(e, bare, std::iter::once(at).chain(over.iter().copied()).chain([q]))).collect();
                let least = costs.iter().zip(&through).filter(|(_, n)| **n == fewest).map(|(c, _)| *c).fold(f32::INFINITY, f32::min);
                // (The bow itself may lie outside of them.)
                let bow = |i: usize, over: &[P]| if i + round >= costs.len() { bare * manhattan(at, over[0]) } else { 0.0 };
                let outside: Vec<bool> = ways.iter().enumerate().map(|(i, (over, _))| costs[i] - bow(i, over) > 1.05 * least).collect();
                ways.iter_mut().zip(outside.iter().zip(&through)).for_each(|(w, (outside, n))| w.1[0] = usize::from(*outside) + if *n > fewest { 2 } else { 0 });
                lengths = costs;
            }
            for (n, (over, against)) in ways.into_iter().enumerate() {
                let through = cost[1] + if auto || !over.is_empty() { met(at, &over, q).len() } else { 0 };
                let came = line;
                let line: Vec<P> = came.iter().copied().chain(over).chain([q]).collect();
                let [a, b] = [line[line.len() - 2], q];
                // A stretch that leaves the ducts is worse than one that turns back beside the way it came.
                let leaves = cost[4] + 3 * against[0] + usize::from(auto && runs_back(came, &line[came.len() - 1..], 2.0 * radius + 1.0));
                let way = ([tight_turns(&line, radius) + leaves, through, cost[2] + against[1], cost[3] + against[2], leaves, cost[5] + lengths.get(n).map_or(0, |c| *c as usize)], line, (b.y - a.y).abs() > (b.x - a.x).abs());
                match next.get_mut(n) {
                    Some(w) if w.0 <= way.0 => {}
                    Some(w) => *w = way,
                    None => next.push(way),
                }
            }
        }
        best = next;
    }
    let points = best.into_iter().min_by_key(|w| w.0).map_or_else(|| vec![from], |w| w.1);
    let mut runs = Vec::new();
    for d in e.items.iter().filter(|i| i.kind == ItemKind::Duct && i.face == Face::Door) {
        let (r, along_x) = (d.rect(), d.w >= d.h);
        for s in points.windows(2) {
            let (a, b) = (s[0], s[1]);
            let off = [(a.x - b.x).abs(), (a.y - b.y).abs()];
            // (A stretch that leans over a small offset runs along the duct as well.)
            let level = |aside: f32, along: f32| aside < 0.5 || along > aside && small(off);
            let (across, level, lo, hi, from, to) = if along_x { ((a.y + b.y) / 2.0, level(off[1], off[0]), r.min.y, r.max.y, a.x.min(b.x).max(r.min.x), a.x.max(b.x).min(r.max.x)) } else { ((a.x + b.x) / 2.0, level(off[0], off[1]), r.min.x, r.max.x, a.y.min(b.y).max(r.min.y), a.y.max(b.y).min(r.max.y)) };
            if level && across > lo && across < hi && to > from {
                runs.push(DuctRun { duct: d.id, from, to });
            }
        }
    }
    let plate_length = points.windows(2).map(|s| (s[1].x - s[0].x).hypot(s[1].y - s[0].y)).sum();
    Route { points, plate_length, via_ducts: !runs.is_empty(), runs, space: Vec::new(), looped: true, lift: 0.0, lanes: Vec::new() }
}

/// What a way outside of the cable ducts costs against one in them where they are to be taken
/// wherever they lead.
pub const THROUGH_DUCTS: f32 = 8.0;

/// The same from one control point to the next.
const BESIDE_DUCTS: f32 = 2.0;
/// The same from and to the ends of the route on the door.
const DOOR_DUCTS: f32 = THROUGH_DUCTS;

/// The length of a way on the door, outside of its cable ducts `bare` times.
fn door_cost(e: &Enclosure, bare: f32, line: impl Iterator<Item = P>) -> f32 {
    let line: Vec<P> = line.collect();
    let ducts: Vec<R> = e.items.iter().filter(|i| i.is_open_duct() && i.face == Face::Door).map(|i| i.rect()).collect();
    let within = |q: P| ducts.iter().any(|r| q.x >= r.min.x - 0.5 && q.x <= r.max.x + 0.5 && q.y >= r.min.y - 0.5 && q.y <= r.max.y + 0.5);
    line.windows(2)
        .map(|s| {
            let length = (s[1].x - s[0].x).hypot(s[1].y - s[0].y);
            let n = (length / 5.0).ceil().max(1.0) as usize;
            let inside = (0..n).map(|i| (i as f32 + 0.5) / n as f32).map(|t| p(s[0].x + (s[1].x - s[0].x) * t, s[0].y + (s[1].y - s[0].y) * t)).filter(|q| within(*q)).count();
            length * (bare - (bare - 1.0) * inside as f32 / n as f32)
        })
        .sum()
}

/// The way `line` through the cable ducts on the door without a step shorter than `room` at its
/// ends: it runs in the duct in line with them, not in the middle of it.
fn in_line(mut line: Vec<P>, room: f32) -> Vec<P> {
    // (Without the places where other ducts meet the one it runs in, or past which it turns back at once.)
    let along = |a: P, b: P, c: P| (b.x - a.x) * (c.y - b.y) == (b.y - a.y) * (c.x - b.x);
    let mut i = 1;
    while i + 1 < line.len() {
        if along(line[i - 1], line[i], line[i + 1]) {
            line.remove(i);
        } else {
            i += 1;
        }
    }
    for _ in 0..2 {
        line.reverse();
        let [q, b, a, c, ..] = line[..] else { continue };
        let level = |s: P, t: P| (s.y - t.y).abs() < 0.5;
        let upright = |s: P, t: P| (s.x - t.x).abs() < 0.5;
        if level(q, b) && upright(b, a) && level(a, c) && (q.x - b.x).abs() < room {
            line[2].x = q.x;
        } else if upright(q, b) && level(b, a) && upright(a, c) && (q.y - b.y).abs() < room {
            line[2].y = q.y;
        } else {
            continue;
        }
        line.remove(1);
    }
    line
}

/// The ways to `q` that leave the end of the line `came` in a bow `room` wide to either side, where the one over the
/// points `over` turns back there on the spot. (As wide as to the next bend where that is little farther.)
fn bows(came: &[P], over: &[P], q: P, room: f32) -> Vec<Vec<P>> {
    let [.., before, at] = came else { return Vec::new() };
    let on: Vec<P> = over.iter().copied().chain([q]).collect();
    if tight_turns(&[*before, *at, on[0]], 0.0) == 0 {
        return Vec::new();
    }
    let long = (on[0].x - at.x).hypot(on[0].y - at.y).max(1e-3);
    let aside = p(-(on[0].y - at.y) / long, (on[0].x - at.x) / long);
    let bow = |side: f32| {
        let next = on.get(1).map_or(0.0, |v| side * ((v.x - on[0].x) * aside.x + (v.y - on[0].y) * aside.y));
        let wide = side * if (room..2.0 * room).contains(&next) { next } else { room };
        let mut line: Vec<P> = [*at, on[0]].iter().map(|v| p(v.x + aside.x * wide, v.y + aside.y * wide)).chain(on[1..].iter().copied()).collect();
        // (Without its end, which is `q`, but where it comes to that from beside it.)
        if on.len() > 1 {
            line.pop();
        }
        line.dedup_by(|a, b| a.dist(*b) < 0.5);
        line
    };
    vec![bow(1.0), bow(-1.0)]
}

/// Whether the way on from the end of the line `came` over the points `over` to `q` meets that line again.
fn meets(came: &[P], over: &[P], q: P) -> bool {
    let on: Vec<P> = came.last().into_iter().chain(over).copied().chain([q]).collect();
    let side = |a: P, b: P, c: P| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    let near = |q: P, s: &[P]| closest_on_segment(q, s[0], s[1]).dist(q) < 0.5;
    let cross = |s: &[P], t: &[P]| side(s[0], s[1], t[0]) * side(s[0], s[1], t[1]) < 0.0 && side(t[0], t[1], s[0]) * side(t[0], t[1], s[1]) < 0.0;
    let touch = |s: &[P], t: &[P]| cross(s, t) || s.iter().any(|q| near(*q, t)) || t.iter().any(|q| near(*q, s));
    let last = came.len().saturating_sub(2);
    came.windows(2).enumerate().any(|(i, s)| on.windows(2).skip(usize::from(i == last)).any(|t| touch(s, t)))
}

/// Whether the line `on` runs back beside the line `came` it goes on from, further than `near`.
fn runs_back(came: &[P], on: &[P], near: f32) -> bool {
    let beside = |q: P| came.windows(2).any(|s| {
        let d = p(s[1].x - s[0].x, s[1].y - s[0].y);
        let t = (((q.x - s[0].x) * d.x + (q.y - s[0].y) * d.y) / (d.x * d.x + d.y * d.y).max(1e-6)).clamp(0.0, 1.0);
        (s[0].x + d.x * t - q.x).hypot(s[0].y + d.y * t - q.y) <= near
    });
    let mut run = 0.0;
    for s in on.windows(2) {
        let length = (s[1].x - s[0].x).hypot(s[1].y - s[0].y);
        let n = (length / 5.0).ceil().max(1.0);
        for i in 1..=n as usize {
            let t = i as f32 / n;
            if !beside(p(s[0].x + (s[1].x - s[0].x) * t, s[0].y + (s[1].y - s[0].y) * t)) {
                return run > 2.0 * near;
            }
            run += length / n;
        }
    }
    run > 2.0 * near
}

/// How many bends of `radius` have no room on the line, or turn back on the spot.
fn tight_turns(line: &[P], radius: f32) -> usize {
    let mut n = 0;
    // Of the last bend: how long the stretch out of it has to be for it.
    let mut taken = 0.0;
    for w in line.windows(3) {
        let (u, v) = (p(w[1].x - w[0].x, w[1].y - w[0].y), p(w[2].x - w[1].x, w[2].y - w[1].y));
        let turn = (u.x * v.y - u.y * v.x).atan2(u.x * v.x + u.y * v.y).abs();
        let back = turn > 3.0;
        let needs = if back { 0.0 } else { radius * (turn / 2.0).tan() };
        n += usize::from(back) + usize::from(taken > 0.0 && needs > 0.0 && taken + needs > u.x.hypot(u.y) + 0.5);
        taken = needs;
    }
    n
}

/// The way along the door between two connection points on it (each with the axis it is left
/// in), through the points the record leads it through there; without such points the way
/// `on_door` gives.
pub fn route_along_door(e: &Enclosure, ends: [(V3, Option<V3>); 2], control: Option<&crate::model::routing3d::RouteControl>, looped: bool, radius: f32, on_door: &dyn Fn(P, P) -> Route) -> Route {
    let [from, to] = ends.map(|(q, axis)| door_way_out(q, axis).filter(|_| looped).unwrap_or(q)).map(|q| p(q[0], q[1]));
    let lead = led_on_door(e, ends[0].0[0], control, false);
    let mut through = lead.steps;
    if through.is_empty() {
        return Route { looped, lift: lead.lift, lanes: lead.lanes.clone(), ..on_door(from, to) };
    }
    through.push(DoorStep { to, slant: control.is_some_and(|c| c.slant_end), auto: control.is_some_and(|c| c.auto_end) });
    Route { lift: lead.lift, lanes: lead.lanes.clone(), ..route_door_through(e, from, is_upright(ends[0].1), &through, radius) }
}

/// A wire that leaves a connection point along this axis runs up or down there.
fn is_upright(axis: Option<V3>) -> bool {
    axis.is_some_and(|x| x[1].abs() > x[0].abs())
}

/// The way along the door from the connection point `at` (enclosure coordinates; `axis`: it is
/// left in) to the hinge of its leaf, through the points `hand` it is led through there: it
/// crosses to the cabinet at the height of the last one, or a bend further on where it comes
/// to that up or down. Without such points the way `on_door` gives, to the crossing of the leaf
/// for `who` ([`crossings::taken`]). `looped`: [`Route::looped`]. With the length of the loop,
/// where the crossing sets it, and what the routing rules made of the crossing.
fn route_to_hinge(e: &Enclosure, at: V3, axis: Option<V3>, (hand, who): (&DoorLead, Option<Crosser>), looped: bool, radius: f32, on_door: &dyn Fn(P, P) -> Route) -> (Route, Option<f32>, Ruled) {
    let leaf = doors::leaf_at(e, at[0]);
    let inward = if leaf.hinge == DoorHinge::Right { -1.0 } else { 1.0 };
    let crossing = |y: f32, led: bool| {
        let (taken, ruled) = who.map_or_else(Default::default, |w| crossings::taken(e, at[0], y, w, led));
        let (y, round) = taken.map_or((y, None), |(c, y)| (y, Some(c.length).filter(|l| *l > 0.0)));
        (y, round, ruled)
    };
    if !looped {
        let (y, round, ruled) = crossing(at[1], false);
        return (on_door(p(at[0], at[1]), p(leaf.hinge_x() + inward * DOOR_FRAME / 2.0, y)), round, ruled);
    }
    let from = door_way_out(at, axis).map_or(p(at[0], at[1]), |q| p(q[0], q[1]));
    // As far from the axis of the hinge as its wires cross over, nearer where the
    // wire is nearer already.
    let last = hand.steps.last().map_or(from, |h| h.to);
    let near = HINGE_RADIUS.min((last.x - leaf.hinge_x()).abs());
    let over = |y: f32| p(leaf.hinge_x() + inward * near, y);
    if hand.steps.is_empty() {
        let (y, round, ruled) = crossing(last.y, false);
        return (Route { looped, lift: hand.lift, lanes: hand.lanes.clone(), ..on_door(from, over(y)) }, round, ruled);
    }
    let mut through = hand.steps.clone();
    // The automatic goes on from the last point as the way came to it: the bend to the hinge has its room behind it.
    let on: Vec<DoorStep> = through.iter().copied().chain([DoorStep { to: over(last.y), slant: false, auto: hand.over_auto }]).collect();
    let led = route_door_through(e, from, is_upright(axis), &on, radius).points;
    let came = led.iter().rposition(|q| q.dist(last) < 1e-3).filter(|n| *n > 0);
    if let Some((a, b)) = came.map(|n| (led[n - 1], led[n])).filter(|_| hand.over_auto && !hand.follows).filter(|(a, b)| (b.y - a.y).abs() > (b.x - a.x).abs()) {
        let on = p(last.x, (last.y + (radius + 5.0).copysign(b.y - a.y)).clamp(DOOR_FRAME, (e.height - DOOR_FRAME).max(DOOR_FRAME)));
        if (on.y - last.y) * (b.y - a.y) > 0.0 {
            through.push(DoorStep { to: on, slant: false, auto: false });
        }
    }
    let (y, round, ruled) = crossing(through.last().map_or(last.y, |h| h.to.y), true);
    through.push(DoorStep { to: over(y), slant: false, auto: hand.over_auto });
    (Route { lift: hand.lift, lanes: hand.lanes.clone(), ..route_door_through(e, from, is_upright(axis), &through, radius) }, round, ruled)
}

/// A cable that ends at `at` on the door (enclosure coordinates; `axis`: the direction it
/// leaves in) runs along the door to the hinge of the leaf like a wire: its way there, where
/// it goes on in the cabinet behind the hinge, and how long it is up to there. `last`: `at` is
/// the second end of the cable. `who`: the cable. `on_door`: the ways along the door where no points lead it.
/// With what the routing rules made of the crossing it takes.
pub fn cable_over_door(e: &Enclosure, at: V3, axis: Option<V3>, (control, last, who): (Option<&crate::model::routing3d::RouteControl>, bool, Crosser), looped: bool, radius: f32, on_door: &dyn Fn(P, P) -> Route) -> (Route, V3, f32, Ruled) {
    let (mut r, set, ruled) = route_to_hinge(e, at, axis, (&led_on_door(e, at[0], control, last), Some(who)), looped, radius, on_door);
    // Not back into the cable duct it came out of on its way to the hinge.
    if r.points.len() > 2 && tight_turns(&r.points[..3], 0.0) > 0 && r.points[0].dist(r.points[1]) < r.points[1].dist(r.points[2]) {
        r.points.remove(1);
        r.plate_length = r.points.windows(2).map(|s| s[0].dist(s[1])).sum();
    }
    let bundle = door_depth(e, &r);
    let hinge = r.points.last().map_or([at[0], at[1], bundle], |q| [q.x, q.y, bundle]);
    let leaf = doors::leaf_at(e, at[0]);
    let (inside, round) = if looped { (hinge_loop(e, &leaf, hinge), hinge_loop_length(e, &leaf, hinge)) } else { (behind_hinge(e, hinge), DOOR_LOOP) };
    let round = set.unwrap_or(round);
    let out = door_way_out(at, axis).filter(|_| looped).map_or(0.0, |_| DOOR_OUT);
    let length = r.plate_length + out + (at[2] - bundle).abs() + round;
    (r, inside, length, ruled)
}

/// Where what crosses the hinge of a door at `hinge` without a loop ([`Route::looped`]) comes
/// into the cabinet: straight behind the door.
fn behind_hinge(e: &Enclosure, hinge: V3) -> V3 {
    [hinge[0], hinge[1], e.depth - 3.0 * DOOR_BUNDLE]
}

/// The control point lies on the leaf of the door of `e` that has its hinge where the one
/// at `x` has it: a wire of a device there can be led through it.
pub fn on_leaf(e: &Enclosure, x: f32, c: &crate::model::routing3d::ControlPoint) -> bool {
    c.on_door() && c.enclosure == e.id && (0.0..=e.width).contains(&c.at[0]) && (0.0..=e.height).contains(&c.at[1]) && doors::leaf_index(e, c.at[0]) == doors::leaf_index(e, x)
}

/// The points on the door of `e` the wire with this record is led through from its device
/// at `x` on; `last`: the device is at the second end of the wire.
fn led_on_door(e: &Enclosure, x: f32, c: Option<&crate::model::routing3d::RouteControl>, last: bool) -> DoorLead {
    let Some(c) = c else { return DoorLead::default() };
    let on: Vec<_> = c.points.iter().filter(|q| on_leaf(e, x, q)).collect();
    let next = c.points.iter().rposition(|q| on_leaf(e, x, q)).map_or(0, |n| n + 1);
    let over_auto = if last { on.first().is_some_and(|q| q.auto) } else { c.points.get(next).map_or(c.auto_end, |q| q.auto) };
    let mut v: Vec<DoorStep> = on.iter().map(|q| DoorStep { to: p(q.at[0], q.at[1]), slant: q.slant, auto: q.auto }).collect();
    if last {
        // The other way round: a stretch belongs to the point it now leads to.
        let runs: Vec<(bool, bool)> = on.iter().skip(1).map(|q| (q.slant, q.auto)).chain([(c.slant_end, c.auto_end)]).collect();
        v.iter_mut().zip(runs).for_each(|(q, run)| (q.slant, q.auto) = run);
        v.reverse();
    }
    DoorLead { steps: v, over_auto, follows: c.follow.is_some(), lift: c.lift, lanes: c.lanes.clone() }
}

/// Like [`route_ends`], but the way along a duct counts `cost(duct id, from, to)`
/// times its length (`from <= to` along the duct's axis), so that the shortest path
/// avoids expensive stretches and seeks out cheap ones. The route's length stays the real length. Routing paths
/// are left out: they are taken with [`Network::route`] for what is [`Carried`].
pub fn route_weighted(e: &Enclosure, from: WireEnd, to: WireEnd, cost: &dyn Fn(u64, f32, f32) -> f32) -> Route {
    Network::new(e).route(from, to, None, cost)
}

/// A routed wire of the virtual wiring.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RoutedWire {
    pub enclosure: usize,
    pub from: String,
    pub to: String,
    pub net: String,
    /// Potential as shown ([`Connection::potential`]).
    pub potential: String,
    pub color: String,
    pub cross_section: String,
    /// Wire number of the connection.
    pub number: String,
    /// Cable the wire is a core of; empty for a single wire.
    pub cable: String,
    pub route: Route,
    /// Total length including the way down to the plate and the reserve.
    pub length: f32,
    /// (from device item, to device item)
    pub items: (u64, u64),
    /// How exactly the two ends are known.
    pub ends: (EndKind, EndKind),
    /// Connection point of an end on the door (enclosure coordinates, door closed);
    /// the wire runs from there along the door to the hinge and over the hinge loop.
    pub door: (Option<V3>, Option<V3>),
    /// Routes on the door (door coordinates) of the two ends: from the connection point
    /// to the hinge; between two door devices the whole wire is the first one. The
    /// second end is in the last enclosure of the wire.
    pub door_routes: (Option<Route>, Option<Route>),
    /// Connection point of an end on the plate or a wall (enclosure coordinates; the
    /// middle of the device front without one): the wire runs from there to the plate.
    pub terminals: (Option<V3>, Option<V3>),
    /// The axis of the opening of a connection point in `terminals` (enclosure
    /// coordinates, a unit vector out of the device): the wire goes into it along it.
    pub axes: (Option<V3>, Option<V3>),
    /// Further stretches through cable passages into neighbouring enclosures of the
    /// line-up; empty if the wire stays in `enclosure`.
    pub legs: Vec<Leg>,
    /// The wire links two connection points of one device placed as one item (two
    /// contacts of a contactor).
    #[serde(default)]
    pub link: bool,
    /// What the routing rules made of it.
    #[serde(default, skip_serializing_if = "Ruled::is_empty")]
    pub ruled: Ruled,
    /// The way along the bundle of a harness laid out in an enclosure: the wire takes it and its length, `route`, the
    /// routes on the doors and those of `legs` are empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundled: Option<Bundled>,
}

/// Where a routed wire end comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EndKind {
    /// The device centre: no connection point of its parts matches.
    Centre,
    /// A connection point generated from the function templates.
    Generated,
    /// A connection point from the part data.
    Exact,
}

impl RoutedWire {
    /// The wire links two connection points of one device: it is in the wiring with its
    /// length from one to the other at the device, not laid through the ducts (unless a routing
    /// rule of its own or [`RoutingRules::jumpers_in_ducts`] says so) nor in 3D, and drawn there
    /// only when selected.
    ///
    /// [`RoutingRules::jumpers_in_ducts`]: crate::model::routing3d::RoutingRules::jumpers_in_ducts
    pub fn links_one_device(&self) -> bool {
        self.link
    }

    /// How the wire is laid, for lists.
    pub fn routing(&self) -> &'static str {
        if self.bundled.is_some() {
            return tr("in the bundle of its harness");
        }
        if !self.legs.is_empty() {
            return tr("through cable passages into the neighbouring enclosure");
        }
        match (self.on_door(), self.door.0.is_some() || self.door.1.is_some(), self.route.via_ducts) {
            (true, _, _) => tr("on the door"),
            (_, true, true) => tr("over the door hinge, via cable ducts"),
            (_, true, false) => tr("over the door hinge, direct"),
            (_, _, true) => tr("via cable ducts"),
            _ => tr("direct (no ducts)"),
        }
    }

    /// The routes on the mounting plates: (enclosure, route) of the first enclosure and
    /// of the legs.
    pub fn stretches(&self) -> impl Iterator<Item = (usize, &Route)> {
        std::iter::once((self.enclosure, &self.route)).chain(self.legs.iter().map(|l| (l.enclosure, &l.route)))
    }

    /// Like [`RoutedWire::stretches`], with the cable passages (line-up coordinates)
    /// each stretch comes in through and leaves through; none of a wire in a bundle.
    pub fn stretch_passages(&self) -> Vec<(usize, &Route, Option<V3>, Option<V3>)> {
        if self.bundled.is_some() {
            return Vec::new();
        }
        let entries = std::iter::once(None).chain(self.legs.iter().map(|l| Some(l.passage)));
        let exits = self.legs.iter().map(|l| Some(l.passage)).chain(std::iter::once(None));
        self.stretches().zip(entries.zip(exits)).map(|((e, r), (a, b))| (e, r, a, b)).collect()
    }

    /// Names of the enclosures the wire runs through ("+CAB1 / +CAB2").
    pub fn enclosure_names(&self, layout: &Layout) -> String {
        self.stretches().filter_map(|(e, _)| layout.enclosures.get(e)).map(|e| e.name.as_str()).collect::<Vec<_>>().join(" / ")
    }

    /// Enclosure of the second end.
    pub fn last_enclosure(&self) -> usize {
        self.legs.last().map(|l| l.enclosure).unwrap_or(self.enclosure)
    }

    /// The wire runs through the enclosure.
    pub fn in_enclosure(&self, ei: usize) -> bool {
        self.stretches().any(|(e, _)| e == ei)
    }

    /// Length on the mounting plates and through the cable passages.
    pub fn plate_length(&self) -> f32 {
        self.route.plate_length + self.legs.iter().map(|l| l.route.plate_length + l.passage_length).sum::<f32>()
    }

    /// Polylines of the wire on a face of an enclosure (plate or door coordinates; none
    /// on the walls).
    pub fn paths_in(&self, ei: usize, face: Face) -> Vec<&[P]> {
        match face {
            Face::Plate => self.stretches().filter(|(e, _)| *e == ei).map(|(_, r)| r.points.as_slice()).collect(),
            Face::Door => {
                let first = self.door_routes.0.as_ref().filter(|_| self.enclosure == ei);
                let last = self.door_routes.1.as_ref().filter(|_| self.last_enclosure() == ei);
                [first, last].into_iter().flatten().map(|r| r.points.as_slice()).collect()
            }
            _ => Vec::new(),
        }
        .into_iter()
        .filter(|p| p.len() > 1)
        .collect()
    }

    /// Both ends are on one leaf of the door: the wire stays there (one to another leaf or door
    /// runs over both hinges and through the cabinet, with a way on each).
    pub fn on_door(&self) -> bool {
        self.door.0.is_some() && self.door.1.is_some() && self.door_routes.1.is_none()
    }

    /// Stable identification of a wire across re-analysis (its two ends).
    pub fn key(&self) -> (String, String) {
        (self.from.clone(), self.to.clone())
    }
}

/// Distance from `q` to a route polyline.
pub fn route_distance(points: &[P], q: P) -> f32 {
    points.windows(2).map(|s| crate::geom::dist_to_segment(q, s[0], s[1])).fold(f32::INFINITY, f32::min)
}

/// Indices of the wires of an enclosure whose route on `face` passes within `tol` of
/// `q`, nearest first.
pub fn wires_at(wiring: &[RoutedWire], enclosure: usize, face: Face, q: P, tol: f32) -> Vec<usize> {
    let mut v: Vec<(usize, f32)> = wiring
        .iter()
        .enumerate()
        .filter(|(_, w)| w.in_enclosure(enclosure))
        .map(|(i, w)| (i, w.paths_in(enclosure, face).into_iter().map(|pts| route_distance(pts, q)).fold(f32::INFINITY, f32::min)))
        .filter(|(_, d)| *d <= tol)
        .collect();
    v.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    v.into_iter().map(|(i, _)| i).collect()
}

/// Clicking repeatedly on overlapping wires steps through them: the candidate after
/// the current one, or the first.
pub fn next_candidate(candidates: &[usize], current: Option<usize>) -> Option<usize> {
    match current.and_then(|c| candidates.iter().position(|x| *x == c)) {
        Some(pos) => Some(candidates[(pos + 1) % candidates.len()]),
        None => candidates.first().copied(),
    }
}

/// Unrouted connection (at least one device not placed or in different enclosures).
#[derive(Clone, Debug, PartialEq)]
pub struct OpenWire {
    pub from: String,
    pub to: String,
    pub net: String,
    /// Potential as shown ([`Connection::potential`]).
    pub potential: String,
    /// Wire number of the connection.
    pub number: String,
    /// Cable the wire is a core of; empty for a single wire.
    pub cable: String,
    pub reason: &'static str,
}

/// The reason of an [`OpenWire`] with an end that stands in no enclosure.
pub const NOT_PLACED: &str = "device not placed";

/// Whether a connection takes a wire of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Links {
    Always,
    /// It links two points of one device (contacts of a contactor): once for these two points, a schematic may run
    /// through the device twice.
    Once,
    /// Both ends are the same connection point, or two bridged inside the symbol.
    Never,
}

/// Whether the connection `c` between the symbols `sa` and `sb` takes a wire; `same`: its ends have one designation.
pub fn links(table: &crate::symlib::Symbols, c: &Connection, sa: &crate::model::SymbolInst, sb: &crate::model::SymbolInst, same: bool) -> Links {
    if sa.tag != sb.tag {
        return Links::Always;
    }
    let bridged = c.a.page == c.b.page && c.a.sym == c.b.sym
        && table.get(&sa.sym).is_some_and(|d| d.bridges.iter().any(|&(x, y)| (x, y) == (c.a.pin, c.b.pin) || (y, x) == (c.a.pin, c.b.pin)));
    if same || bridged {
        return Links::Never;
    }
    let terminal = |s: &crate::model::SymbolInst| s.is_piece() || table.get(&s.sym).is_some_and(|d| s.func(&d) == crate::symbols::Func::Terminal);
    if terminal(sa) && terminal(sb) { Links::Always } else { Links::Once }
}

/// Virtual wiring: routes the point-to-point connections of the schematic (see
/// [`connections`]) between placed devices through the cable ducts. Devices mounted
/// on the same busbar system are connected by its bars, not by a wire.
pub fn virtual_wiring(prj: &Project, conns: &[Connection]) -> (Vec<RoutedWire>, Vec<OpenWire>) {
    let mut wired = wire_connections(prj, conns);
    reroute_overfull(prj, &mut wired.routed, &wired.ends);
    (wired.routed, wired.open)
}

/// The routes of the first pass of [`virtual_wiring`] for `conns`, with the index in
/// `conns` of each routed wire and each open one.
#[derive(Clone, Debug, PartialEq)]
pub struct Wired {
    pub routed: Vec<RoutedWire>,
    /// Where each routed wire starts and ends on the plate, for [`reroute`].
    pub ends: Vec<(WireEnd, WireEnd)>,
    pub routed_at: Vec<usize>,
    pub open: Vec<OpenWire>,
    pub open_at: Vec<usize>,
}

/// First pass of [`virtual_wiring`]: every connection routed on its own, shortest way.
pub fn wire_connections(prj: &Project, conns: &[Connection]) -> Wired {
    wire_connections_of(prj, conns, &crossings::CableClasses::of(prj, conns), &crate::harness::routes::all(prj, conns))
}

/// [`wire_connections`] for some of the connections of the project, with the classes of all its cables and the
/// ways of the wires in bundles ([`crate::harness::routes`]).
pub fn wire_connections_of(prj: &Project, conns: &[Connection], cables: &crossings::CableClasses, bundles: &Routes) -> Wired {
    wire_with(prj, conns, None, cables, bundles)
}

/// [`wire_connections`] for one connection, its wire led along the door by `control`.
pub fn wire_led(prj: &Project, conn: &Connection, control: &crate::model::routing3d::RouteControl, cables: &crossings::CableClasses) -> Wired {
    wire_with(prj, std::slice::from_ref(conn), Some(control), cables, &Routes::new())
}

fn wire_with(prj: &Project, conns: &[Connection], led: Option<&crate::model::routing3d::RouteControl>, cables: &crossings::CableClasses, bundles: &Routes) -> Wired {
    let mut routed = Vec::new();
    let mut ends = Vec::new();
    let mut open = Vec::new();
    let (mut routed_at, mut open_at) = (Vec::new(), Vec::new());
    let mut points: HashMap<u64, Vec<PlacedPoint>> = HashMap::new();
    let pos = positions(&prj.layout);
    let networks = Networks::new(&prj.layout);
    let rules = WireRules::new(&prj.layout);
    let items = DeviceItems::new(&prj.layout);
    let by_hand = prj.layout.lays_by_hand();
    let table = prj.symbol_table();
    let keys = crate::model::terminal_blocks::Keys::new(prj);
    // The links of one device made already (a schematic may run through one twice).
    let mut linked: HashSet<(String, String)> = HashSet::new();
    // Terminals joined by a jumper or the mounting rail take no wire.
    for (n, c) in conns.iter().enumerate().filter(|(_, c)| c.joint.is_empty()) {
        let sa = &prj.pages[c.a.page].symbols[c.a.sym];
        let sb = &prj.pages[c.b.page].symbols[c.b.sym];
        let from = crate::netlist::pin_designation_by(prj, &keys, c.a);
        let to = crate::netlist::pin_designation_by(prj, &keys, c.b);
        let pair = || if from < to { (from.clone(), to.clone()) } else { (to.clone(), from.clone()) };
        match links(&table, c, sa, sb, from == to) {
            Links::Never => continue,
            Links::Once if !linked.insert(pair()) => continue,
            _ => {}
        }
        let (Some((ea, ia)), Some((eb, ib))) = (items.locate(prj, sa), items.locate(prj, sb)) else {
            open.push(OpenWire { from, to, net: c.net.clone(), potential: c.potential.clone(), number: c.number.clone(), cable: c.cable.clone(), reason: NOT_PLACED });
            open_at.push(n);
            continue;
        };
        if busbar_system(&prj.layout, &pos, ea, ia).is_some_and(|system| busbar_system(&prj.layout, &pos, eb, ib) == Some(system)) {
            continue; // connected by the bars of the busbar system both are mounted on
        }
        let carried = Some(Carried::laid(prj, &c.cable, &c.net));
        let on_door = |ei: usize, s: P, t: P| networks.along_door(ei, s, t, carried);
        let key = format!("{from}|{to}");
        let own = if led.is_none() && by_hand { prj.layout.control(&key) } else { None };
        let control = led.or(own.as_ref());
        let looped = prj.layout.routing.hinge_loop || control.is_some_and(|c| !c.points.is_empty() || c.follow.is_some());
        let radius = prj.layout.routing.bend_radius(crate::model::routing3d::RouteKind::Wire, crate::harness::outer_diameter(&c.cross_section));
        // The rules for the crossing of a hinge; those for a cable count for its cores too.
        let class = carried.map_or_else(Default::default, |x| cables.carried(x, &c.cable).class);
        let crossing = match c.cable.as_str() {
            "" => rules.crossing_steps(route_rules::Laying::Wire(&from, &to), &c.potential, class),
            cable => rules.crossing_steps(route_rules::Laying::Cable, cables.potential(cable), class),
        };
        let mut crossed = Ruled::default();
        let mut end = |ei: usize, it: &PanelItem, s, pin, last: bool| {
            let e = &prj.layout.enclosures[ei];
            let placed = points.entry(it.id).or_insert_with(|| device_points(prj, it));
            let point = point_of(prj, placed, s, pin);
            let kind = match point {
                None => EndKind::Centre,
                Some(pt) if pt.exact => EndKind::Exact,
                Some(_) => EndKind::Generated,
            };
            let hand = if it.face == Face::Door { led_on_door(e, it.center().x, control, last) } else { DoorLead::default() };
            let who = carried.map(|x| Crosser { carried: Carried { class, ..x }, steps: &crossing });
            let (w, extra, door_route, by) = wiring_end_by(e, it, point, (&hand, who), looped, radius, &|s, t| on_door(ei, s, t));
            crossed.add(by);
            let door = (it.face == Face::Door).then(|| door_point(e, it, point));
            let c = it.center();
            let at = point.map(|pt| pt.pos).unwrap_or([c.x, c.y, it.z + it.d]);
            let terminal = (it.face != Face::Door).then(|| face_point(e, it.face, at));
            let axis = point.map(|pt| point_axis(e, it.face, pt));
            (w, extra, kind, door, door_route, (terminal, axis))
        };
        let (pa, la, ka, da, ra, (ta, xa)) = end(ea, ia, sa, c.a.pin, false);
        let (pb, lb, kb, db, rb, (tb, xb)) = end(eb, ib, sb, c.b.pin, true);
        let link = sa.tag == sb.tag && ia.id == ib.id;
        let bundled = bundles.get(&c.key).filter(|_| !link).cloned();
        let e = &prj.layout.enclosures[ea];
        let carried = Carried::laid(prj, &c.cable, &c.net);
        let usable = !rules.is_empty() && route_rules::can_be_led(&prj.layout, &c.cable, (ea, eb), (ia.id, ib.id), (ia.face, ib.face));
        // A link stays at its device, unless a rule of its own leads it through a duct (or points lead it on the door).
        let at_device = link && c.cable.is_empty() && !prj.layout.routing.jumpers_in_ducts;
        let steps = steps_for(&rules, RuledWire { from: &from, to: &to, potential: &c.potential, class: carried.class, enclosures: (ea, eb), at: (pa.pos, pb.pos), usable }, at_device);
        let across = |a: P, b: P| link_route(prj, ia, points.get(&ia.id), [(sa, c.a.pin), (sb, c.b.pin)], vec![a, b]);
        let carried = Some(carried);
        let mut ruled = Ruled::default();
        let (r, length, door_routes, legs) = match (da, db) {
            _ if bundled.is_some() => {
                let leg = Leg { enclosure: eb, route: Route::none(), passage: [0.0; 3], passage_length: 0.0 };
                (Route::none(), bundled.as_ref().map_or(0.0, |b| b.length), (None, None), if ea == eb { Vec::new() } else { vec![leg] })
            }
            (Some(a), Some(b)) if at_device && !control.is_some_and(|c| c.leads()) => {
                let on_door = across(p(a[0], a[1]), p(b[0], b[1]));
                (Route::none(), on_door.plate_length, (Some(on_door), None), Vec::new())
            }
            // Both ends on one leaf of the door: along the door, not into the cabinet.
            (Some(a), Some(b)) if ea == eb && doors::leaf_index(e, a[0]) == doors::leaf_index(e, b[0]) => {
                let on_door = route_along_door(e, [(a, xa), (b, xb)], control, looped, radius, &|s, t| on_door(ea, s, t));
                let bundle = door_depth(e, &on_door);
                ruled = route_rules::follow_first(&steps, false, |_| None::<()>).1;
                let length = (a[2] - bundle).abs() + on_door.plate_length + (b[2] - bundle).abs();
                (Route::none(), length, (Some(on_door), None), Vec::new())
            }
            _ if ea == eb => {
                let net = networks.of(ea);
                let (led, by) = route_rules::follow_first(&steps, usable, |s| net.led(pa, pb, carried, &|_, _, _| 1.0, s));
                ruled = by;
                let direct = led.is_none() && at_device && da.is_none();
                let r = led.unwrap_or_else(|| if direct { across(pa.pos, pb.pos) } else { net.route(pa, pb, carried, &|_, _, _| 1.0) });
                // The direct way does not go down to the plate.
                let length = r.plate_length + if direct { 0.0 } else { la + lb };
                (r, length, (ra, rb), Vec::new())
            }
            // Into another enclosure of the line-up through the cable passages.
            _ => {
                let through = |s: &network::Steps| lineup::route_through(&networks, &pos, (ea, pa), (eb, pb), carried, s);
                let (led, by) = route_rules::follow_first(&steps, usable, |s| through(s).ok());
                ruled = by;
                match led.map_or_else(|| through(&network::Steps::default()), Ok) {
                    Ok((r, legs)) => {
                        let plate = r.plate_length + legs.iter().map(|l| l.route.plate_length + l.passage_length).sum::<f32>();
                        (r, plate + la + lb, (ra, rb), legs)
                    }
                    Err(reason) => {
                        open.push(OpenWire { from, to, net: c.net.clone(), potential: c.potential.clone(), number: c.number.clone(), cable: c.cable.clone(), reason });
                        open_at.push(n);
                        continue;
                    }
                }
            }
        };
        // On the door alone it crosses no hinge; what holds for a core is told of its cable.
        if bundled.is_none() && c.cable.is_empty() && (da.is_none() || db.is_none() || door_routes.1.is_some()) {
            ruled.add(crossed);
        }
        ends.push((pa, pb));
        routed_at.push(n);
        let length = length + prj.layout.wire_reserve;
        routed.push(RoutedWire {
            enclosure: ea,
            from,
            to,
            net: c.net.clone(),
            potential: c.potential.clone(),
            color: c.color.clone(),
            cross_section: c.cross_section.clone(),
            number: c.number.clone(),
            cable: c.cable.clone(),
            route: r,
            length,
            items: (ia.id, ib.id),
            ends: (ka, kb),
            door: (da, db),
            door_routes,
            terminals: (ta, tb),
            axes: (xa, xb),
            legs,
            link,
            ruled,
            bundled,
        });
    }
    Wired { routed, ends, routed_at, open, open_at }
}

/// The steps of the rules for the wire `w`. A link of one device (`at_device`) stays at it: the rules
/// for all wires do not count, and its own ones only where they lead it through a duct.
fn steps_for(rules: &WireRules, w: RuledWire, at_device: bool) -> Vec<route_rules::Step> {
    if !at_device {
        return rules.steps(&w);
    }
    let own = rules.steps(&RuledWire { usable: false, ..w });
    if own.iter().any(|s| s.take == crate::model::routing3d::Take::Through) { own } else { Vec::new() }
}

/// The way of a wire between two connection points of the device `it`: across the device from
/// one to the other, over its front where they open to opposite sides. A point that is not known
/// may be anywhere on it: its longer side counts.
fn link_route(prj: &Project, it: &PanelItem, placed: Option<&Vec<PlacedPoint>>, ends: [(&crate::model::SymbolInst, usize); 2], points: Vec<P>) -> Route {
    let plate_length = match ends.map(|(s, pin)| placed.and_then(|of| point_of(prj, of, s, pin))) {
        [Some(a), Some(b)] => {
            let across = (a.pos[0] - b.pos[0]).hypot(a.pos[1] - b.pos[1]);
            let opposite = crate::parts::vec3::dot(a.dir, b.dir) < -0.5;
            let to_front = |q: &PlacedPoint| (it.z + it.d - q.pos[2]).max(0.0);
            across + if opposite { to_front(a) + to_front(b) } else { (a.pos[2] - b.pos[2]).abs() }
        }
        _ => it.w.max(it.h),
    };
    Route { points, plate_length, ..Route::none() }
}

/// Second pass of the virtual wiring when a duct is filled above the limit: all wires
/// are routed again one by one, thickest first, and keep out of stretches they would
/// fill above the limit unless every other way is more than [`OVERFILL_COST`] times
/// longer. Without overfull ducts the shortest routes stay.
pub(crate) fn reroute_overfull(prj: &Project, routed: &mut [RoutedWire], ends: &[(WireEnd, WireEnd)]) {
    if overfull(prj, routed) {
        reroute(prj, routed, ends);
    }
}

/// A duct is filled above the limit by `routed`.
pub fn overfull(prj: &Project, routed: &[RoutedWire]) -> bool {
    let limit = prj.layout.duct_fill_limit;
    // The cables are not laid yet: here those in bundles count by their cores too, as the others do.
    let cores = routed.iter().filter(|w| !w.cable.is_empty()).filter_map(|w| w.bundled.as_ref().map(|b| (b, crate::harness::outer_diameter(&w.cross_section))));
    let cores: Vec<DuctContent> = cores.flat_map(|(b, diameter)| b.runs.iter().map(move |(enclosure, r)| DuctContent { enclosure: *enclosure, runs: vec![*r], diameter })).collect();
    duct_fill(prj, routed, &cores).iter().any(|f| f.percent > limit)
}

/// The second pass of [`virtual_wiring`], whether or not a duct is overfull.
pub fn reroute(prj: &Project, routed: &mut [RoutedWire], ends: &[(WireEnd, WireEnd)]) {
    let areas: Vec<f32> = routed.iter().map(|w| wire_area(&w.cross_section)).collect();
    let mut order: Vec<usize> = (0..routed.len()).collect();
    order.sort_by(|&a, &b| areas[b].total_cmp(&areas[a]));
    let mut loads = DuctLoads::new(prj);
    let networks = Networks::new(&prj.layout);
    let rules = WireRules::new(&prj.layout);
    // Wires into other enclosures keep their routes and load the ducts first.
    for (w, area) in routed.iter().zip(&areas).filter(|(w, _)| !w.legs.is_empty()) {
        for (_, r) in w.stretches() {
            loads.add(r, *area);
        }
    }
    for (w, area) in routed.iter().zip(&areas) {
        loads.add_runs(w.bundled.iter().flat_map(|b| &b.runs).map(|(_, r)| r), *area);
    }
    order.retain(|&i| routed[i].bundled.is_none() && !routed[i].on_door() && routed[i].legs.is_empty() && (!routed[i].link || routed[i].route.via_ducts));
    for i in order {
        let (from, to) = ends[i];
        let area = areas[i];
        let carried = Carried::laid(prj, &routed[i].cable, &routed[i].net);
        let (net, cost) = (networks.of(routed[i].enclosure), |duct: u64, s: f32, t: f32| loads.cost(duct, s, t, area));
        // The rules it follows are followed again: they come before the fill.
        let w = &routed[i];
        let ruled = RuledWire { from: &w.from, to: &w.to, potential: &w.potential, class: carried.class, enclosures: (w.enclosure, w.enclosure), at: (from.pos, to.pos), usable: !w.link || !w.cable.is_empty() || prj.layout.routing.jumpers_in_ducts };
        let steps = if w.ruled.led { rules.steps(&ruled) } else { Vec::new() };
        let led = route_rules::follow(&steps, true, |s| net.led(from, to, Some(carried), &cost, s)).0;
        let r = led.unwrap_or_else(|| net.route(from, to, Some(carried), &cost));
        loads.add(&r, area);
        let w = &mut routed[i];
        w.length += r.plate_length - w.route.plate_length;
        w.route = r;
    }
}

/// Distance of the wire bundle on the door behind the door leaf.
pub const DOOR_BUNDLE: f32 = 15.0;

/// Connection point of a door device in enclosure coordinates (door closed); without
/// a connection point the centre of the device's rear.
pub fn door_point(e: &Enclosure, it: &PanelItem, point: Option<&PlacedPoint>) -> V3 {
    match point {
        Some(pt) => [pt.pos[0], pt.pos[1], e.depth - pt.pos[2]],
        None => [it.x + it.w / 2.0, it.y + it.h / 2.0, e.depth - it.z - it.d],
    }
}

/// The direction the wire leaves a connection point on `face` in, in enclosure coordinates.
fn point_axis(e: &Enclosure, face: Face, pt: &PlacedPoint) -> V3 {
    use crate::parts::vec3::{add, norm, sub};
    if face == Face::Door {
        return [pt.dir[0], pt.dir[1], -pt.dir[2]];
    }
    norm(sub(face_point(e, face, add(pt.pos, pt.dir)), face_point(e, face, pt.pos)))
}

/// How far a wire runs straight out of a connection point of a door device that opens along
/// the door: its ferrule and its bend.
pub const DOOR_OUT: f32 = 25.0;

/// Where the wire of a door device at the connection point `at` that opens along the door
/// in the direction `axis` is straight out of it; none for one on the rear of its device.
pub fn door_way_out(at: V3, axis: Option<V3>) -> Option<V3> {
    use crate::parts::vec3::{add, scale};
    axis.filter(|x| x[2].abs() < 0.9).map(|x| add(at, scale(x, DOOR_OUT)))
}

/// Depth of the wires on the door: in the middle of the door ducts they run through,
/// otherwise a bundle just behind the door leaf.
pub fn door_bundle(e: &Enclosure, via_ducts: bool) -> f32 {
    let duct = e.items.iter().filter(|i| i.is_open_duct() && i.face == Face::Door).map(|i| i.z + i.d / 2.0).reduce(f32::min);
    match duct {
        Some(z) if via_ducts => e.depth - z,
        _ => e.depth - DOOR_BUNDLE,
    }
}

/// Depth of a route on the door: [`door_bundle`], those laid over others farther in the cabinet.
pub fn door_depth(e: &Enclosure, route: &Route) -> f32 {
    door_bundle(e, route.via_ducts) - route.lift
}

/// The way of a route on the door in enclosure coordinates: at the depth of the bundle,
/// along the routing paths at theirs.
fn along_door(e: &Enclosure, route: &Route) -> Vec<V3> {
    route.in_space(e.depth - door_depth(e, route)).into_iter().map(|q| [q[0], q[1], e.depth - q[2]]).collect()
}

/// 3D path of a wire between two door devices along its door route (all on the door);
/// `axes`: the directions it leaves their connection points in.
pub fn door_jumper_path(e: &Enclosure, a: V3, b: V3, axes: (Option<V3>, Option<V3>), route: &Route) -> Vec<V3> {
    let mut v = vec![a];
    v.extend(door_way_out(a, axes.0).filter(|_| route.looped));
    let mut along = along_door(e, route);
    round_device(e, a, axes.0, &mut along);
    along.reverse();
    round_device(e, b, axes.1, &mut along);
    along.reverse();
    v.extend(along);
    v.extend(door_way_out(b, axes.1).filter(|_| route.looped));
    v.push(b);
    v
}

/// The way `along` the door that starts at the connection point `at` on the rear of its device
/// (`axis`: the direction it leaves it in) runs behind the device up to its edge, not through it.
fn round_device(e: &Enclosure, at: V3, axis: Option<V3>, along: &mut Vec<V3>) {
    // How far past the edge of the device it turns to the door.
    const PAST: f32 = 5.0;
    if !axis.is_some_and(|x| x[2] < -0.9) {
        return;
    }
    let holds = |i: &&PanelItem| i.face == Face::Door && i.kind == ItemKind::Device && (i.x..=i.x + i.w).contains(&at[0]) && (i.y..=i.y + i.h).contains(&at[1]);
    let Some(it) = e.items.iter().find(holds) else { return };
    let (lo, hi) = ([it.x - PAST, it.y - PAST], [it.x + it.w + PAST, it.y + it.h + PAST]);
    let inside = |q: &V3| (0..2).all(|k| q[k] >= lo[k] && q[k] <= hi[k]);
    let behind = (at[2] - DOOR_OUT).max(0.0);
    let n = along.iter().take_while(|q| inside(q)).count();
    let (Some(last), Some(next)) = (n.checked_sub(1).map(|n| along[n]), along.get(n).copied()) else { return };
    if last[2] <= behind {
        return;
    }
    // Where it passes the edge.
    let share = |k: usize| {
        let d = next[k] - last[k];
        if d.abs() < 1e-3 { f32::INFINITY } else { ((if d > 0.0 { hi[k] } else { lo[k] }) - last[k]) / d }
    };
    let t = share(0).min(share(1)).clamp(0.0, 1.0);
    let edge = [last[0] + (next[0] - last[0]) * t, last[1] + (next[1] - last[1]) * t];
    along[..n].iter_mut().for_each(|q| q[2] = behind);
    along.splice(n..n, [[edge[0], edge[1], behind], [edge[0], edge[1], last[2]]]);
}

/// The wires of a door cross over to the cabinet in a loop round its hinge: from `from` on
/// the door (enclosure coordinates, door closed) as far from the axis of the hinge to as
/// near to the side wall as they are to the door. Where it ends there.
pub fn hinge_loop(e: &Enclosure, leaf: &DoorLeaf, from: V3) -> V3 {
    let ((_, angle), (_, r)) = hinge_turn(e, leaf, from);
    let inward = if leaf.hinge == DoorHinge::Right { -1.0 } else { 1.0 };
    [leaf.hinge_x() + inward * r * angle.cos(), from[1], e.depth - r * angle.sin()]
}

/// Where the loop of a wire from the connection point `at` on the door, along the door on
/// `route`, ends in the cabinet.
pub fn loop_end(e: &Enclosure, at: V3, route: &Route) -> Option<V3> {
    let hinge = route.points.last()?;
    Some(hinge_loop(e, &doors::leaf_at(e, at[0]), [hinge.x, hinge.y, door_depth(e, route)]))
}

/// Where the loop of [`hinge_loop`] starts and ends, seen along the axis of the hinge:
/// the angles from the closed door towards the side wall, and how far from the axis.
fn hinge_turn(e: &Enclosure, leaf: &DoorLeaf, from: V3) -> ((f32, f32), (f32, f32)) {
    let (along, behind) = ((from[0] - leaf.hinge_x()).abs(), e.depth - from[2]);
    let r = along.hypot(behind);
    let start = behind.atan2(along);
    ((start, (std::f32::consts::FRAC_PI_2 - start).max(start)), (r, r.min(e.depth - e.mounting_z())))
}

/// The length of the wire in the loop round the hinge: enough for the door turned right
/// round (180°).
pub fn hinge_loop_length(e: &Enclosure, leaf: &DoorLeaf, from: V3) -> f32 {
    let (turn, r) = hinge_turn(e, leaf, from);
    ((turn.1 - turn.0 + std::f32::consts::PI) * (r.0 + r.1) / 2.0).hypot(r.0 - r.1)
}

/// 3D path of a door wire end from its connection point to where it joins the wiring
/// on the plate (`plate`, enclosure coordinates): back into the door ducts (or the
/// bundle behind the door), along its door route to the hinge, in the loop round it
/// ([`hinge_loop`]) to the plate; `axis`: the direction it leaves the connection point in.
/// Each point with how far it turns with the door (1: on the door, 0: in the cabinet).
/// Without the loop ([`Route::looped`]) from the hinge straight behind the door to the plate.
pub fn door_path(e: &Enclosure, at: V3, axis: Option<V3>, route: &Route, plate: V3) -> Vec<(V3, f32)> {
    let mut pts = vec![at];
    pts.extend(door_way_out(at, axis).filter(|_| route.looped));
    let mut along = along_door(e, route);
    round_device(e, at, axis, &mut along);
    pts.extend(along);
    let hinge = pts.last().copied().unwrap_or(at);
    let mut out: Vec<(V3, f32)> = pts.into_iter().map(|q| (q, 1.0)).collect();
    if !route.looped {
        out.extend([[hinge[0], plate[1], behind_hinge(e, hinge)[2]], [hinge[0], plate[1], plate[2]], plate].map(|q| (q, 0.0)));
        return out;
    }
    let side = hinge_loop(e, &doors::leaf_at(e, at[0]), hinge);
    // Down beside the hinge, clear of the cable duct along the plate's edge, then
    // straight into the duct through its wall.
    out.extend([side, [side[0], plate[1], side[2]], [side[0], plate[1], plate[2]], plate].map(|q| (q, 0.0)));
    out
}

/// Where a wire of a device joins the wiring on the plate, and the length from its
/// connection point to there: down to the plate, or for door devices along the door
/// (through its cable ducts) to the hinge of its leaf ([`doors::leaf_at`]) and across the
/// hinge loop, joining the plate at its edge on that side; door
/// devices also return their route on the door. Without a connection point the wire
/// starts at the device centre, at its front. `looped`: with the length of the loop worked
/// out ([`Route::looped`]). The crossings of the leaf ([`crossings`]) are left out.
pub fn wiring_end(e: &Enclosure, it: &PanelItem, point: Option<&PlacedPoint>, looped: bool) -> (WireEnd, f32, Option<Route>) {
    let (end, length, route, _) = wiring_end_by(e, it, point, (&DoorLead::default(), None), looped, 0.0, &|s, t| route_door(e, s, t));
    (end, length, route)
}

/// Like [`wiring_end`], with the ways on the door from `on_door`, or on the door led through
/// the points of `hand` ([`route_door_through`]): it crosses to the cabinet at the height of
/// the last one, or without them through the crossing of the leaf for what crosses. With what the
/// routing rules made of the crossing.
pub(crate) fn wiring_end_by(e: &Enclosure, it: &PanelItem, point: Option<&PlacedPoint>, led: (&DoorLead, Option<Crosser>), looped: bool, radius: f32, on_door: &dyn Fn(P, P) -> Route) -> (WireEnd, f32, Option<Route>, Ruled) {
    let (at, height) = match point {
        Some(pt) => (p(pt.pos[0], pt.pos[1]), pt.pos[2]),
        None => (it.center(), it.z + it.d),
    };
    match it.face {
        Face::Plate => (WireEnd { pos: at, exit: point.map(|pt| pt.exit) }, height, None, Ruled::default()),
        Face::Door => {
            // Over the hinge of the leaf the device is on.
            let (pw, ph) = e.plate_size();
            let leaf = doors::leaf_at(e, at.x);
            let plate_end = |hinge: P| WireEnd::at(p(if leaf.hinge_x() > e.width / 2.0 { pw } else { 0.0 }, (hinge.y - e.face_offset(Face::Plate).y).clamp(0.0, ph)));
            let axis = point.map(|pt| point_axis(e, it.face, pt));
            let whence = door_point(e, it, point);
            let (r, set, ruled) = route_to_hinge(e, whence, axis, led, looped, radius, on_door);
            if !looped {
                let length = r.plate_length + height + set.unwrap_or(DOOR_LOOP) + (e.depth - e.mounting_z());
                return (plate_end(r.points.last().copied().unwrap_or(at)), length, Some(r), ruled);
            }
            let out = door_way_out(whence, axis);
            let hinge = r.points.last().copied().unwrap_or(at);
            let over = [hinge.x, hinge.y, door_depth(e, &r)];
            let down = hinge_loop(e, &leaf, over)[2] - e.mounting_z();
            let length = r.plate_length + out.map_or(0.0, |_| DOOR_OUT) + height + set.unwrap_or_else(|| hinge_loop_length(e, &leaf, over)) + down;
            (plate_end(hinge), length, Some(r), ruled)
        }
        wall => {
            // Devices on the walls (fans, lights): straight to the nearest plate edge.
            let (q, length) = way_to_plate(e, face_point(e, wall, [at.x, at.y, height]));
            (WireEnd::at(q), length, None, Ruled::default())
        }
    }
}

/// Where a point of the enclosure (enclosure coordinates) comes onto the mounting plate
/// the shortest way, and how long that way is: straight to the plate, and along it to
/// the plate's edge for a point beside it.
pub fn way_to_plate(e: &Enclosure, at: V3) -> (P, f32) {
    let (pw, ph) = e.plate_size();
    let (l, above) = e.over_plate(at);
    let q = p(l.x.clamp(0.0, pw), l.y.clamp(0.0, ph));
    (q, above.abs() + (l.x - q.x).abs() + (l.y - q.y).abs())
}

/// Physical device bindings remain material devices without a schematic function.
pub fn material_tags(prj:&Project)->std::collections::BTreeSet<&String> {
    prj.layout.enclosures.iter().flat_map(|e|std::iter::once(&e.device_tag)
        .chain(e.items.iter().filter(|i|i.kind==ItemKind::Device).map(|i|&i.tag)))
        .filter(|tag|!tag.is_empty()).collect()
}

/// The pieces to cut of the rails, ducts and busbars in the BOM: (part number,
/// enclosure, cut length in mm, count), by part, enclosure and length, longest first.
pub fn cut_pieces(prj: &Project) -> Vec<(String, String, f32, usize)> {
    let mut out: Vec<(String, String, f32, usize)> = Vec::new();
    for e in &prj.layout.enclosures {
        let profiles = e.items.iter().filter(|i| i.kind.is_profile() && !i.part.is_empty() && !i.bom_excluded && !crate::parts::excluded_from_bom(prj, &i.tag));
        for i in profiles {
            let length = (i.length() * 10.0).round() / 10.0;
            match out.iter_mut().find(|c| c.0 == i.part && c.1 == e.name && c.2 == length) {
                Some(c) => c.3 += 1,
                None => out.push((i.part.clone(), e.name.clone(), length, 1)),
            }
        }
    }
    let at = |name: &str| prj.layout.enclosures.iter().position(|e| e.name == name);
    out.sort_by(|a, b| a.0.cmp(&b.0).then(at(&a.1).cmp(&at(&b.1))).then(b.2.total_cmp(&a.2)));
    out
}

/// Length of the bars a rail, duct or busbar part comes in, mm: its data `Stock length`,
/// else the length of a part counted by piece (`Cable duct …, 2 m`), else the stock
/// length of the panel rules.
pub fn stock_length(prj: &Project, part: &str) -> f32 {
    let pd = part_by_number(prj, part);
    let pd = pd.as_deref();
    pd.and_then(|p| data_number(p, "Stock length"))
        .or_else(|| pd.filter(|p| p.quantity_unit != "m" && p.width > 0.0).map(|p| p.width))
        .unwrap_or(prj.layout.checks.stock_length)
}

/// Bars of `stock` mm needed for pieces of these lengths (first fit decreasing, no
/// kerf); a piece longer than the stock takes whole bars and its rest is cut like the
/// other pieces.
pub fn bars_needed(pieces: &[f32], stock: f32) -> usize {
    if stock <= 0.0 {
        return 0;
    }
    let mut whole = 0;
    let mut rests: Vec<f32> = Vec::new();
    for &len in pieces {
        let full = (len / stock + 1e-4).floor();
        whole += full as usize;
        let rest = len - full * stock;
        if rest > 0.01 {
            rests.push(rest);
        }
    }
    rests.sort_by(|a, b| b.total_cmp(a));
    let mut bars: Vec<f32> = Vec::new();
    for len in rests {
        match bars.iter_mut().find(|free| **free + 1e-3 >= len) {
            Some(free) => *free -= len,
            None => bars.push(stock - len),
        }
    }
    whole + bars.len()
}

/// Material for the BOM: (part number, quantity, where used) of the enclosures and
/// their components, rails, ducts, busbars, accessories and fastening hardware. Rails /
/// ducts are counted by cut length.
pub fn layout_material(prj: &Project) -> Vec<(String, f32, Vec<String>)> {
    let mut out: Vec<(String, f32, Vec<String>)> = Vec::new();
    let add = |out: &mut Vec<(String, f32, Vec<String>)>, part: &str, qty: f32, used: String| {
        if part.is_empty() {
            return;
        }
        match out.iter_mut().find(|x| x.0 == part) {
            Some(x) => {
                x.1 += qty;
                if !x.2.contains(&used) {
                    x.2.push(used);
                }
            }
            None => out.push((part.to_string(), qty, vec![used])),
        }
    };
    for e in &prj.layout.enclosures {
        if !e.bom_excluded && !crate::parts::excluded_from_bom(prj,&e.device_tag) {
            for c in components(e) {add(&mut out, &c.part, c.count as f32, e.name.clone());}
        }
        let billed=|i:&&PanelItem|!i.bom_excluded && !crate::parts::excluded_from_bom(prj,&i.tag);
        for a in e.items.iter().filter(|i| matches!(i.kind,ItemKind::Accessory|ItemKind::MountingPlate)).filter(billed) {
            add(&mut out, &a.part, 1.0, e.name.clone());
        }
        let standoffs: usize = e
            .items
            .iter()
            .filter(|i| i.kind == ItemKind::Rail && i.face == Face::Plate && mounting_height(e,i).is_some_and(|h|h>0.01))
            .filter(|i| prj.layout.hardware || !(i.mounting_explicit || i.mounted_on != 0))
            .map(|i| crate::production::item_holes(i, prj).len())
            .sum();
        if standoffs > 0 {
            add(&mut out, crate::parts::mechanics::RAIL_STANDOFF, standoffs as f32, e.name.clone());
        }
        let mut lengths: Vec<(String, f32)> = Vec::new();
        for i in e.items.iter().filter(|i| i.kind.is_profile()).filter(billed) {
            match lengths.iter_mut().find(|x| x.0 == i.part) {
                Some(x) => x.1 += i.length(),
                None => lengths.push((i.part.clone(), i.length())),
            }
        }
        for (part, mm) in lengths {
            let pd = project_part(prj, &part);
            let pd = pd.as_deref();
            // Parts sold per metre are counted in metres, others in pieces of their length.
            let qty = match pd {
                Some(pd) if pd.quantity_unit == "m" => (mm / 1000.0 * 100.0).ceil() / 100.0,
                Some(pd) if pd.width > 0.0 => (mm / pd.width).ceil(),
                _ => (mm / 1000.0 * 100.0).ceil() / 100.0,
            };
            add(&mut out, &part, qty, e.name.clone());
        }
        let holders = crate::production::busbar_holders(e);
        if holders > 0 {
            add(&mut out, crate::production::BUSBAR_HOLDER, holders as f32, e.name.clone());
        }
    }
    // The earth electrodes and the lightning protection of the buildings.
    let poses = site_poses(prj);
    for (bi, b) in prj.layout.buildings.iter().enumerate() {
        for (part, qty) in earthing::material(prj, &poses, bi).into_iter().chain(lightning::material(prj, &poses, bi)) {
            add(&mut out, &part, qty, b.name.clone());
        }
    }
    // The modules and the mounting of the PV arrays on the roofs and on the plot.
    for (_, s, a) in solar::all_arrays(&prj.layout) {
        let place = solar::place_name(&prj.layout, s);
        for (part, qty) in solar::material(prj, a) {
            add(&mut out, &part, qty, format!("{} {}", place, a.name));
        }
    }
    if prj.layout.hardware {
        for (part, qty, used) in fastening_material(prj) {
            for (k, name) in used.into_iter().enumerate() {
                add(&mut out, &part, if k == 0 { qty as f32 } else { 0.0 }, name);
            }
        }
    }
    out
}

/// Item ids involved in any problem of the checks (warnings, for highlighting).
pub fn problem_items(prj: &Project, e: &Enclosure) -> BTreeSet<u64> {
    problems_of(&validate(prj, e))
}

/// Item ids involved in the warnings among `findings` of the checks.
pub fn problems_of(findings: &[Finding]) -> BTreeSet<u64> {
    findings.iter().filter(|f| f.severity == crate::issue::Severity::Warning).flat_map(|f| f.items.iter().copied()).collect()
}

/// Behaviour of [`PanelItem`] that needs more than the model.
pub trait PanelItemExt {
    /// Rails, ducts and busbars: cross-section (width across × height) as written on
    /// mounting layouts, e.g. "60 × 100".
    fn profile_section(&self) -> String;

    /// Rails, ducts and busbars: cross-section and cut length for the drawing.
    fn profile_label(&self, units: LayoutUnits) -> String;

    /// [`Self::profile_label`] without the cross-section.
    fn length_label(&self, units: LayoutUnits) -> String;
}

impl PanelItemExt for PanelItem {
    fn profile_section(&self) -> String {
        format!("{} × {}", mm_text(self.w.min(self.h)), mm_text(self.d))
    }

    fn profile_label(&self, units: LayoutUnits) -> String {
        if units == LayoutUnits::Millimetres {
            return tr_fmt!("{} mm, L = {} mm", self.profile_section(), mm_text(self.length()));
        }
        tr_fmt!("{}, L = {}", units.size(&[self.w.min(self.h), self.d]), units.length(self.length()))
    }

    fn length_label(&self, units: LayoutUnits) -> String {
        if units == LayoutUnits::Millimetres {
            return tr_fmt!("L = {} mm", mm_text(self.length()));
        }
        tr_fmt!("L = {}", units.length(self.length()))
    }
}

/// Behaviour of [`Face`] that needs more than the model.
pub trait FaceExt {
    /// Distance of the face's origin from the top left corner of the enclosure (front
    /// view; walls are shown on their own).
    fn origin(self) -> f32;
}

impl FaceExt for Face {
    fn origin(self) -> f32 {
        match self {
            Face::Plate => PLATE_MARGIN,
            _ => 0.0,
        }
    }
}

/// Behaviour of [`Enclosure`] that needs more than the model.
pub trait EnclosureExt {
    /// Faces items can be mounted on: all of a cabinet and both sides of its mounting
    /// planes ([`plane_faces`]); the walls and the ceiling of a room ([`room_faces`]).
    fn faces(&self) -> Vec<Face>;

    /// Title of a face (see [`room_face_title`] for rooms, [`plane_face_title`] for
    /// mounting planes).
    fn face_title(&self, face: Face) -> String;

    /// Key of a face on the command line (see [`room_face_key`] for rooms,
    /// [`plane_face_key`] for mounting planes).
    fn face_key(&self, face: Face) -> String;

    /// A face from its key on the command line: a face of a room, a side of a mounting
    /// plane (`plane1a`) or a face of a cabinet.
    fn face_from_key(&self, key: &str) -> Option<Face>;

    fn face_offset(&self,face:Face)->P;

    fn mounting_z(&self)->f32;

    /// A point of the mounting plate (plate x and y, height above its surface) in
    /// enclosure coordinates.
    fn plate_point(&self, q: P, z: f32) -> V3;

    /// A point in enclosure coordinates over the mounting plate: its plate x and y and
    /// its height above the surface of the plate (the inverse of [`Self::plate_point`]).
    fn over_plate(&self, l: V3) -> (P, f32);

    /// Size of a face (mounting plate, door or wall).
    fn face_size(&self, face: Face) -> (f32, f32);

    /// Room in front of a face: how far items may reach into the enclosure.
    fn face_room(&self, face: Face) -> f32;

    /// Sheet thickness of walls and door.
    fn wall(&self) -> f32;

    /// Free edge of the door and the walls where nothing can be mounted (none in a
    /// room).
    fn flange(&self) -> f32;

    fn system(&self) -> Option<&'static System>;

    fn plate_size(&self) -> (f32, f32);

    /// Size of the front view of a face: the plate is shown inside the enclosure
    /// front, the walls on their own.
    fn view_size(&self, face: Face) -> (f32, f32);

    fn plate_rect(&self) -> R;
}

impl EnclosureExt for Enclosure {
    fn faces(&self) -> Vec<Face> {
        if self.is_assembly() {vec![Face::Plate]}
        else if self.is_room() {
            room_faces(self)
        } else {
            Face::ALL.into_iter().chain(plane_faces(self)).collect()
        }
    }

    fn face_title(&self, face: Face) -> String {
        if self.is_room() {
            room_face_title(self, face)
        } else if matches!(face, Face::Plane(..)) {
            plane_face_title(self, face)
        } else {
            face.title().to_string()
        }
    }

    fn face_key(&self, face: Face) -> String {
        if self.is_room() {
            room_face_key(self, face)
        } else {
            plane_face_key(self, face)
        }
    }

    fn face_from_key(&self, key: &str) -> Option<Face> {
        if self.is_room() {
            room_face_from_key(self, key)
        } else {
            Face::from_key(key).or_else(|| plane_face_from_key(self, key))
        }
    }

    fn face_offset(&self,face:Face)->P {
        if face==Face::Plate {
            if let Some(origin)=self.mounting_origin {return p(origin[0],origin[1]);}
            if self.is_assembly() {return p(0.,0.);}
        }
        p(face.origin(),face.origin())
    }

    fn mounting_z(&self)->f32 {
        self.mounting_origin.map(|o|o[2]).unwrap_or(if self.is_assembly() {0.} else {PLATE_Z})
    }

    fn plate_point(&self, q: P, z: f32) -> V3 {
        let o = self.face_offset(Face::Plate);
        [o.x + q.x, o.y + q.y, self.mounting_z() + z]
    }

    fn over_plate(&self, l: V3) -> (P, f32) {
        let o = self.face_offset(Face::Plate);
        (p(l[0] - o.x, l[1] - o.y), l[2] - self.mounting_z())
    }

    fn face_size(&self, face: Face) -> (f32, f32) {
        if self.is_room() {
            return rooms::face_size(self, face);
        }
        match face {
            Face::Plate => self.plate_size(),
            Face::Plane(..) => planes::face_size(self, face),
            Face::Door | Face::Rear | Face::Wall(_) | Face::Inner(..) | Face::Outside(_) => (self.width, self.height),
            Face::Left | Face::Right => (self.depth, self.height),
            Face::Roof | Face::Bottom | Face::RoofTop => (self.width, self.depth),
        }
    }

    fn face_room(&self, face: Face) -> f32 {
        if self.is_assembly() {return self.depth.max(0.0);}
        let t = self.wall();
        if self.is_room() {
            return rooms::face_room(self, face);
        }
        match face {
            Face::Plate => self.depth - self.mounting_z() - PLATE_THICKNESS - self.door_clearance,
            Face::Plane(..) => planes::face_room(self, face),
            Face::Door => self.depth - PLATE_Z,
            Face::Left | Face::Right => self.width - 2.0 * t,
            // A rack has no mounting plate before its rear wall: up to its door.
            Face::Rear if is_rack(self) => self.depth - 2.0 * t,
            Face::Rear | Face::Wall(_) | Face::Inner(..) | Face::Outside(_) => PLATE_Z - PLATE_THICKNESS - t,
            Face::Roof | Face::Bottom | Face::RoofTop => self.height - 2.0 * t,
        }
    }

    fn wall(&self) -> f32 {
        if self.is_room() {
            return ROOM_WALL;
        }
        self.system().map(|s| s.data.wall).unwrap_or(WALL)
    }

    fn flange(&self) -> f32 {
        if self.is_room() {
            return 0.0;
        }
        self.system().map(|s| s.data.flange).unwrap_or(DOOR_FRAME)
    }

    fn system(&self) -> Option<&'static System> {
        system::by_id(&self.build.system)
    }

    fn plate_size(&self) -> (f32, f32) {
        if let Some([w, h]) = self.mounting_size.filter(|_| !self.is_assembly()) {
            return (w.max(10.0), h.max(10.0));
        }
        let offset=self.face_offset(Face::Plate);
        ((self.width - 2.0 * offset.x).max(10.0), (self.height - 2.0 * offset.y).max(10.0))
    }

    fn view_size(&self, face: Face) -> (f32, f32) {
        match face {
            Face::Plate => (self.width, self.height),
            f => self.face_size(f),
        }
    }

    fn plate_rect(&self) -> R {
        let (w, h) = self.plate_size();
        R::from_points(p(0.0, 0.0), p(w, h))
    }
}

/// Behaviour of [`Opening`] that needs more than the model.
pub trait OpeningExt {
    /// Default width and height in a wall.
    fn size(self) -> (f32, f32);
}

impl OpeningExt for Opening {
    fn size(self) -> (f32, f32) {
        match self {
            Opening::Door => DOOR_SIZE,
            Opening::Penetration => PENETRATION_SIZE,
            Opening::Entry => ENTRY_SIZE,
            _ => WINDOW_SIZE,
        }
    }
}
