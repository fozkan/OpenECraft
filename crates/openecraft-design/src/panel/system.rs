//! Enclosure systems (compact, floor-standing baying, terminal box, plastic, house
//! connection box, 19-inch rack) and the
//! components an enclosure is assembled from: body or frame, door, walls, side panels,
//! rear wall, gland plate, plinth and baying kits, each with its part and its
//! geometry for the 3D view and the export.

use crate::panel::EnclosureExt;
use super::{Enclosure, Face, ItemKind, PLATE_THICKNESS};
use crate::climate::Material;
use crate::parts::mechanics::{self, SystemData};
use crate::parts::vec3::V3;
use openecraft_i18n::tr;
pub use crate::model::panel::Build;

/// An enclosure system of the catalog.
#[derive(Debug, PartialEq)]
pub struct System {
    pub data: &'static SystemData,
}

pub static SYSTEMS: [System; 6] = [
    System { data: &mechanics::SYSTEMS[0] },
    System { data: &mechanics::SYSTEMS[1] },
    System { data: &mechanics::SYSTEMS[2] },
    System { data: &mechanics::SYSTEMS[3] },
    System { data: &mechanics::SYSTEMS[4] },
    System { data: &mechanics::SYSTEMS[5] },
];

impl System {
    pub fn id(&self) -> &'static str {
        self.data.id
    }

    pub fn title(&self) -> &'static str {
        match self.data.id {
            "compact" => tr("Compact enclosure (wall-mounted)"),
            "baying" => tr("Floor-standing baying system"),
            "terminal_box" => tr("Terminal box"),
            "plastic" => tr("Plastic enclosure"),
            mechanics::HOUSE_CONNECTION_SYSTEM => tr("House connection box"),
            mechanics::RACK_SYSTEM => tr("19-inch rack"),
            other => other,
        }
    }

    pub fn material(&self) -> Material {
        match self.data.material {
            "stainless_steel" => Material::StainlessSteel,
            "aluminium" => Material::Aluminium,
            "plastic" => Material::Plastic,
            _ => Material::SheetSteel,
        }
    }
}

pub fn by_id(id: &str) -> Option<&'static System> {
    SYSTEMS.iter().find(|s| s.data.id == id)
}

/// What a component of an enclosure is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Monobloc body or the frame of a floor-standing system.
    Body,
    Door,
    /// A wall (side panel, rear wall, roof, bottom).
    Wall(Face),
    GlandPlate,
    MountingPlate,
    Plinth,
    BayingKit,
    /// The 19-inch mounting rails of a rack.
    RackRails,
    /// A wall or the ceiling (`Roof`) of a room.
    RoomWall(Face),
    /// The sheet of the mounting plane with this id.
    Plane(u64),
    /// The stand-offs of the mounting plane with this id.
    Standoffs(u64),
}

impl Role {
    pub fn title(self) -> &'static str {
        match self {
            Role::Body => tr("Enclosure body"),
            Role::Door => tr("Door"),
            Role::Wall(Face::Left) => tr("Left side panel"),
            Role::Wall(Face::Right) => tr("Right side panel"),
            Role::Wall(Face::Rear) => tr("Rear wall"),
            Role::Wall(Face::Roof) => tr("Roof"),
            Role::Wall(_) => tr("Bottom"),
            Role::GlandPlate => tr("Gland plate"),
            Role::MountingPlate => tr("Mounting plate"),
            Role::Plinth => tr("Plinth"),
            Role::BayingKit => tr("Baying kit"),
            Role::RackRails => tr("19-inch mounting rails"),
            Role::RoomWall(Face::Roof) => tr("Ceiling"),
            Role::RoomWall(Face::Inner(..)) => tr("Inner wall"),
            Role::RoomWall(_) => tr("Wall"),
            Role::Plane(_) => tr("Mounting plane"),
            Role::Standoffs(_) => tr("Stand-offs"),
        }
    }
}

/// A component of an enclosure: its part (empty if it is part of the body), how many
/// and its boxes in enclosure coordinates (y down; the plinth is below `height`).
#[derive(Clone, Debug, PartialEq)]
pub struct Component {
    pub role: Role,
    pub part: String,
    pub count: u32,
    pub boxes: Vec<(V3, V3)>,
}

/// Box of a wall of the enclosure (sheet thickness `t`).
pub fn wall_box(e: &Enclosure, face: Face) -> (V3, V3) {
    if e.is_room() {
        return super::rooms::wall_box(e, face);
    }
    let (w, h, d, t) = (e.width, e.height, e.depth, e.wall());
    match face {
        Face::Left => ([0.0, 0.0, 0.0], [t, h, d]),
        Face::Right => ([w - t, 0.0, 0.0], [w, h, d]),
        Face::Roof | Face::RoofTop => ([0.0, 0.0, 0.0], [w, t, d]),
        Face::Bottom => ([0.0, h - t, 0.0], [w, h, d]),
        Face::Door => ([0.0, 0.0, d], [w, h, d + t]),
        Face::Rear | Face::Plate | Face::Wall(_) | Face::Inner(..) | Face::Outside(_) => ([0.0, 0.0, 0.0], [w, h, t]),
        Face::Plane(..) => super::plane_of(e, face).map_or(([0.0; 3], [0.0; 3]), |pl| super::sheet_box(e, pl)),
    }
}

/// Direction out of the enclosure (or room) through a wall, the door or the ceiling.
pub fn outward(e: &Enclosure, face: Face) -> V3 {
    super::face_frame(e, face)[3].map(|v| -v)
}

/// The frame of a floor-standing system: four posts and the rails joining them at
/// the top and the bottom.
fn frame_boxes(e: &Enclosure, f: f32) -> Vec<(V3, V3)> {
    let (w, h, d) = (e.width, e.height, e.depth);
    let mut v = Vec::new();
    for x in [0.0, w - f] {
        for z in [0.0, d - f] {
            v.push(([x, 0.0, z], [x + f, h, z + f]));
        }
    }
    for y in [0.0, h - f] {
        for z in [0.0, d - f] {
            v.push(([f, y, z], [w - f, y + f, z + f]));
        }
        for x in [0.0, w - f] {
            v.push(([x, y, f], [x + f, y + f, d - f]));
        }
    }
    v
}

/// The components of an enclosure. Monobloc enclosures are one part (body with walls,
/// door and mounting plate); floor-standing systems are a frame with door, roof and
/// mounting plate plus side panels (or baying kits on bayed sides) and a rear wall.
pub fn components(e: &Enclosure) -> Vec<Component> {
    if e.is_assembly() {return Vec::new();}
    let (w, h, d) = (e.width, e.height, e.depth);
    if e.is_room() {
        // Room walls stand on the floor of the site, the ceiling covers the floor plan.
        let mut v: Vec<Component> = super::room_faces(e)
            .into_iter()
            .filter(|f| matches!(f, Face::Wall(_) | Face::Inner(_, 0)))
            .map(|f| Component { role: Role::RoomWall(f), part: String::new(), count: 1, boxes: vec![wall_box(e, f)] })
            .collect();
        v.push(Component { role: Role::RoomWall(Face::Roof), part: String::new(), count: 1, boxes: super::rooms::floor_cells(e) });
        return v;
    }
    let sys = e.system();
    let modular = sys.is_some_and(|s| s.data.bayable);
    // A maker's enclosure stays the body whatever its system.
    let body = match sys {
        Some(s) if is_catalog_body(&e.part) => mechanics::body_number(s.data, w, h, d),
        _ => e.part.clone(),
    };
    let one = |role, part: String, boxes| Component { role, part, count: 1, boxes };
    let frame = if modular { frame_boxes(e, sys.map(|s| s.data.frame).unwrap_or(0.0)) } else { Vec::new() };
    // A sheet for each leaf of the door, 1 mm apart where two meet.
    let (door_lo, door_hi) = wall_box(e, Face::Door);
    let all = super::doors::leaves(e);
    let leaves = all.iter().enumerate().map(|(i, l)| {
        let (a, b) = (l.x + if i > 0 { 0.5 } else { 0.0 }, l.x + l.w - if i + 1 < all.len() { 0.5 } else { 0.0 });
        ([a.max(door_lo[0]), door_lo[1], door_lo[2]], [b.min(door_hi[0]), door_hi[1], door_hi[2]])
    });
    let mut v = vec![one(Role::Body, body, frame), one(Role::Door, String::new(), leaves.collect())];
    for (face, open) in [(Face::Left, e.build.left_open), (Face::Right, e.build.right_open)] {
        if !open {
            let part = sys.filter(|_| modular).map(|s| mechanics::side_number(s.data, h, d)).unwrap_or_default();
            v.push(one(Role::Wall(face), part, vec![wall_box(e, face)]));
        }
    }
    let rear = sys.filter(|_| modular).map(|s| mechanics::rear_number(s.data, w, h)).unwrap_or_default();
    v.push(one(Role::Wall(Face::Rear), rear, vec![wall_box(e, Face::Rear)]));
    v.push(one(Role::Wall(Face::Roof), String::new(), vec![wall_box(e, Face::Roof)]));
    if e.build.gland_plate {
        v.push(one(Role::GlandPlate, mechanics::gland_plate_number(w, d), vec![wall_box(e, Face::Bottom)]));
    } else {
        v.push(one(Role::Wall(Face::Bottom), String::new(), vec![wall_box(e, Face::Bottom)]));
    }
    if super::is_rack(e) {
        // Two pairs of rails instead of a mounting plate.
        let part = mechanics::rack_rail_number(super::rack_units(e));
        v.push(Component { role: Role::RackRails, part, count: 2, boxes: super::rack::rail_boxes(e) });
    } else if !e.no_implicit_plate && !e.items.iter().any(|i|i.kind==ItemKind::MountingPlate) {
        let (pw, ph) = e.plate_size();
        let offset=e.face_offset(Face::Plate);let z=e.mounting_z();
        let plate = ([offset.x,offset.y,z-PLATE_THICKNESS], [offset.x+pw,offset.y+ph,z]);
        v.push(one(Role::MountingPlate, String::new(), vec![plate]));
    }
    for pl in &e.planes {
        v.push(one(Role::Plane(pl.id), pl.part.clone(), super::planes::sheet_pieces(e, pl)));
        let boxes = super::standoff_boxes(e, pl);
        if !boxes.is_empty() {
            v.push(Component { role: Role::Standoffs(pl.id), part: super::standoff_part(pl), count: boxes.len() as u32, boxes });
        }
    }
    let p = e.build.plinth;
    if p > 0.0 {
        let s = 2.0;
        let boxes = vec![
            ([0.0, h, d - s], [w, h + p, d]),
            ([0.0, h, 0.0], [w, h + p, s]),
            ([0.0, h, s], [s, h + p, d - s]),
            ([w - s, h, s], [w, h + p, d - s]),
        ];
        let part = if e.build.plinth_included { String::new() } else { mechanics::plinth_number(w, d, p) };
        v.push(one(Role::Plinth, part, boxes));
    }
    let bayed = e.build.left_open as u32 + e.build.right_open as u32;
    if bayed > 0 {
        v.push(Component { role: Role::BayingKit, part: mechanics::BAYING_KIT.into(), count: bayed, boxes: Vec::new() });
    }
    v
}

/// Turns an enclosure into one of a system: its body part, material, plinth and (if
/// given) one of its sizes.
pub fn apply_system(e: &mut Enclosure, system: &str, size: Option<(f32, f32, f32)>) {
    let Some(s) = by_id(system) else {
        e.build.system.clear();
        return;
    };
    if let Some((w, h, d)) = size {
        (e.width, e.height, e.depth) = (w, h, d);
    }
    if e.build.system != system {
        e.build.plinth = s.data.plinth;
        if !s.data.bayable {
            e.build.left_open = false;
            e.build.right_open = false;
        }
    }
    e.build.system = system.into();
    e.climate.material = s.material();
    sync_part(e);
}

/// Keeps the part of a system enclosure in step with its size: no part or one of the
/// built-in catalog becomes the system's body of that size; a maker's enclosure (an
/// imported part declaring its system) stays.
pub fn sync_part(e: &mut Enclosure) {
    if let Some(s) = e.system() {
        if is_catalog_body(&e.part) {
            e.part = mechanics::body_number(s.data, e.width, e.height, e.depth);
        }
    }
}

/// No part or one of the built-in catalog: the body of a system enclosure follows the
/// system and size; any other part is a maker's enclosure.
fn is_catalog_body(part: &str) -> bool {
    part.is_empty() || crate::parts::catalog().iter().any(|p| p.number == part)
}

/// Whether `part` would not become the body of the enclosure: its system and size give one of the built-in catalog.
pub fn body_follows(e: &Enclosure, part: &str) -> bool {
    e.system().is_some() && is_catalog_body(part)
}

/// Depth of the front of a maker's enclosure that opens with the door when its model
/// does not mark the door ([`crate::parts::DOOR_PAINT`]), mm.
const DOOR_ZONE: f32 = 20.0;

/// The maker's model of an enclosure: the 3D model of its part (imported with the
/// enclosure packages of the Rittal configurator), when the part is no part of the
/// built-in catalog and its model has the enclosure's size, or its body has it and parts
/// stand out of it ([`model_shift`]). Triangles in
/// the 3D view's coordinates (x right, y up, z towards the door), each with the wall it
/// belongs to: [`Face::Door`] for the door (painted [`crate::parts::DOOR_PAINT`],
/// otherwise the front [`DOOR_ZONE`]), the face whose plane it lies in, `None` inside
/// (mounting plate, gland plate, flanges).
pub fn maker_model(prj: &crate::model::Project, e: &Enclosure) -> Option<Vec<(Option<Face>, crate::parts::vec3::Tri)>> {
    if e.is_room() || e.is_assembly() || is_catalog_body(&e.part) {
        return None;
    }
    let part = super::part_by_number(prj, &e.part)?;
    let mesh = part.model_3d.as_ref()?;
    let shift = model_shift(mesh, [e.width, e.height, e.depth])?;
    let (w, h, d) = (e.width, e.height, e.depth);
    let wall = e.wall() + 3.0;
    // The door as the model marks it (its bodies), otherwise the front.
    let marked = mesh.colors.len() == mesh.triangles.len() && mesh.colors.contains(&crate::parts::DOOR_PAINT);
    let face_of = |i: usize, t: &crate::parts::vec3::Tri| {
        let c: [f32; 3] = std::array::from_fn(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0);
        let flat = |k: usize, at: f32| t.iter().all(|v| (v[k] - at).abs() <= wall);
        let door = if marked { mesh.colors[i] == crate::parts::DOOR_PAINT } else { c[2] >= d - DOOR_ZONE };
        if door {
            Some(Face::Door)
        } else if flat(0, 0.0) {
            Some(Face::Left)
        } else if flat(0, w) {
            Some(Face::Right)
        } else if flat(2, 0.0) {
            Some(Face::Rear)
        } else if flat(1, 0.0) {
            Some(Face::Bottom)
        } else if flat(1, h) {
            Some(Face::Roof)
        } else {
            None
        }
    };
    Some(
        mesh.triangles
            .iter()
            .map(|t| t.map(|k| crate::parts::vec3::add(mesh.vertices[k as usize], shift)))
            .enumerate()
            .map(|(i, t)| (face_of(i, &t), t))
            .collect(),
    )
}

/// The size of the 3D model of an enclosure's maker's part when [`maker_model`] does not
/// use it (another size than the enclosure); `None` when it is used or there is none.
pub fn unused_model_size(prj: &crate::model::Project, e: &Enclosure) -> Option<V3> {
    if e.is_room() || e.is_assembly() || is_catalog_body(&e.part) {
        return None;
    }
    let part = super::part_by_number(prj, &e.part)?;
    let mesh = part.model_3d.as_ref()?;
    model_shift(mesh, [e.width, e.height, e.depth]).is_none().then(|| mesh.size())
}

/// Where the maker's model of an enclosure of `size` (width, height, depth) goes, never
/// scaled: per axis, where the model is more than 2 mm larger, the shift that puts its
/// body there, with the fixing lugs, hinges, handles or locks standing out of it
/// ([`body_start`]); otherwise, where it has the size (within 2 %, the depth within
/// 10 %), the shift that puts its start at 0. `None` for a model of another size.
fn model_shift(mesh: &crate::parts::Mesh3d, size: [f32; 3]) -> Option<V3> {
    let (min, max) = mesh.bounds();
    let mut shift = [0.0; 3];
    for k in 0..3 {
        let (extent, nominal) = (max[k] - min[k], size[k]);
        let tolerance = if k == 2 { nominal * 0.1 } else { (nominal * 0.02).max(2.0) };
        // Small lugs stay within the tolerance: the body is looked for first.
        let body = if extent - nominal > 2.0 { body_start(mesh, k, nominal, tolerance, size[(k + 1) % 3] * size[(k + 2) % 3]) } else { None };
        let start = match body {
            Some(start) => start,
            None if (extent - nominal).abs() <= tolerance => min[k],
            None => return None,
        };
        shift[k] = -start;
    }
    Some(shift)
}

/// Triangles this close to a plane across an axis lie in it, mm.
const FLAT: f32 = 0.5;

/// Where the body of a model starts along axis `k`: of the planes across the axis that
/// flat triangles cover over at least a quarter of the cross-section `section` (walls,
/// roof and floor, rear and door), the first, when the outermost two are `length` apart
/// (within `tolerance`).
fn body_start(mesh: &crate::parts::Mesh3d, k: usize, length: f32, tolerance: f32, section: f32) -> Option<f32> {
    use crate::parts::vec3::{cross, sub};
    // The area of the flat triangles by their place on the axis, in steps of 0.1 mm.
    let mut steps: std::collections::BTreeMap<i64, f32> = std::collections::BTreeMap::new();
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| mesh.vertices[i as usize]);
        if (a[k] - b[k]).abs() > FLAT || (a[k] - c[k]).abs() > FLAT {
            continue;
        }
        let area = crate::parts::vec3::length(cross(sub(b, a), sub(c, a))) / 2.0;
        *steps.entry(((a[k] + b[k] + c[k]) / 3.0 * 10.0).round() as i64).or_default() += area;
    }
    let mut planes: Vec<(f32, f32)> = Vec::new();
    for (step, area) in steps {
        let at = step as f32 / 10.0;
        match planes.last_mut() {
            Some(last) if at - last.0 <= FLAT => last.1 += area,
            _ => planes.push((at, area)),
        }
    }
    // The body's walls are the outermost ones: an inner plane (the mounting plate) is none.
    let mut walls = planes.into_iter().filter(|p| p.1 >= section / 4.0).map(|p| p.0);
    let first = walls.next()?;
    let last = walls.next_back()?;
    ((last - first - length).abs() <= tolerance).then_some(first)
}

/// The system of an enclosure part (part data `Enclosure system: baying`).
pub fn system_of_part(part: &crate::parts::Part) -> Option<&'static System> {
    by_id(part.tech_value("Enclosure system")?.trim())
}
