//! The 3D scene of the panel layout: the enclosures with their components (body or frame,
//! walls, side panels, door, mounting plate, gland plate, plinth), accessories, rails,
//! ducts, busbars and devices (the parts' 3D models or boxes) with the drives of the
//! machines on the floor, as solids in millimetres (x right, y up, z towards the door).
//! The exchange files written from it (glTF, STEP, IGES, IFC, JT, Parasolid XT) are in
//! `openecraft-formats`.

use crate::model::Project;
use crate::panel::{self, Enclosure, ItemKind, Role};
use crate::parts::vec3::box_triangles;

type Tri = [[f32; 3]; 3];

/// One solid of the scene, in millimetres: x right, y up, z towards the door.
#[derive(Clone, Debug, PartialEq)]
pub struct Solid {
    /// Device tag or what it is ("Mounting plate", "Rail", …).
    pub name: String,
    pub color: [u8; 3],
    /// Shown see-through (door, walls of a room).
    pub transparent: bool,
    pub triangles: Vec<Tri>,
    /// The colour of each triangle (a part model painted in several colours); empty:
    /// all of them `color`.
    pub colors: Vec<[u8; 3]>,
}

impl Solid {
    /// The colour of triangle `i`.
    pub fn color_of(&self, i: usize) -> [u8; 3] {
        self.colors.get(i).copied().unwrap_or(self.color)
    }

    /// The triangles of the solid grouped by colour, in the order the colours first
    /// appear.
    pub fn by_color(&self) -> Vec<([u8; 3], Vec<Tri>)> {
        let mut groups: Vec<([u8; 3], Vec<Tri>)> = Vec::new();
        for (i, t) in self.triangles.iter().enumerate() {
            let c = self.color_of(i);
            match groups.iter_mut().find(|g| g.0 == c) {
                Some(g) => g.1.push(*t),
                None => groups.push((c, vec![*t])),
            }
        }
        groups
    }
}

/// Per-triangle colours of a painted mesh as kept by [`Solid::colors`]: empty when
/// all of them are `base`.
fn paint(base: [u8; 3], colors: Vec<[u8; 3]>) -> Vec<[u8; 3]> {
    if colors.iter().all(|c| *c == base) { Vec::new() } else { colors }
}

/// An enclosure with its solids and its offset (enclosures are placed side by side).
#[derive(Clone, Debug, PartialEq)]
pub struct EnclosureScene {
    pub name: String,
    pub offset: [f32; 3],
    pub solids: Vec<Solid>,
}

/// What a solid shows, by the ids of the project: files that identify every solid (IFC)
/// make its identifier of `object` and `role`, so both stay the same when the object is
/// renamed, moved or changed and when others are added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// The panel item it shows; `None`: a component of the enclosure, a copper bar or a drive.
    pub item: Option<u64>,
    /// The object it belongs to: a panel item, an enclosure, a mounting plane or an inner
    /// wall of a room; 0: the project.
    pub object: u64,
    /// Which of the solids of the object it is, empty for the one that is the object itself.
    pub role: String,
}

impl Source {
    fn of(object: u64, role: impl Into<String>) -> Source {
        Source { item: None, object, role: role.into() }
    }

    fn item(id: u64, role: &str) -> Source {
        Source { item: Some(id), object: id, role: role.into() }
    }

    fn component(e: &Enclosure, role: Role) -> Source {
        match role {
            Role::Plane(id) | Role::RoomWall(panel::Face::Inner(id, _)) => Source::of(id, ""),
            Role::Standoffs(id) => Source::of(id, kind_role(role)),
            Role::RoomWall(panel::Face::Wall(n)) => Source::of(e.id, format!("{} {n}", kind_role(role))),
            _ => Source::of(e.id, kind_role(role)),
        }
    }
}

fn color(kind: ItemKind) -> [u8; 3] {
    match kind {
        ItemKind::Rail => [205, 208, 212],
        ItemKind::Duct => [150, 154, 160],
        ItemKind::Busbar => [200, 120, 60],
        ItemKind::Cutout => [40, 40, 44],
        ItemKind::Device => [170, 186, 210],
        ItemKind::Accessory => [95, 100, 110],
        ItemKind::MountingPlate => [185, 189, 195],
    }
}

/// Colour of an enclosure component.
pub fn component_color(role: Role) -> [u8; 3] {
    match role {
        Role::MountingPlate | Role::Plane(_) => [222, 218, 205],
        Role::Standoffs(_) => [140, 144, 150],
        Role::Plinth => [60, 62, 66],
        Role::Body => [150, 155, 162],
        Role::GlandPlate => [175, 178, 184],
        _ => [200, 204, 210],
    }
}

fn kind_name(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Rail => "Mounting rail",
        ItemKind::Duct => "Cable duct",
        ItemKind::Busbar => "Busbar",
        ItemKind::Cutout => "Cutout",
        ItemKind::Device => "Device",
        ItemKind::Accessory => "Accessory",
        ItemKind::MountingPlate => "Mounting plate",
    }
}

/// The solids of an enclosure (the coordinates of the 3D view).
pub fn enclosure_solids(prj: &Project, e: &Enclosure) -> Vec<Solid> {
    enclosure_item_solids(prj, e).into_iter().map(|(_, s)| s).collect()
}

/// The solids of an enclosure, each with the id of the panel item it shows (`None`: a
/// component of the enclosure or a drive).
pub fn enclosure_item_solids(prj: &Project, e: &Enclosure) -> Vec<(Option<u64>, Solid)> {
    enclosure_sources(prj, e).into_iter().map(|(from, s)| (from.item, s)).collect()
}

/// The solids of an enclosure, each with what it shows.
fn enclosure_sources(prj: &Project, e: &Enclosure) -> Vec<(Source, Solid)> {
    let h = e.height;
    let up = |q: [f32; 3]| [q[0], h - q[1], q[2]];
    // Boxes in enclosure coordinates (y down) to y up.
    let up_box = |(a, b): ([f32; 3], [f32; 3])| box_triangles(up([a[0], b[1], a[2]]), up([b[0], a[1], b[2]]));
    let mut out = Vec::new();
    let mut solid = |from: Source, name: &str, color: [u8; 3], transparent: bool, triangles: Vec<Tri>, colors: Vec<[u8; 3]>| {
        out.push((from, Solid { name: name.to_string(), color, transparent, triangles, colors: paint(color, colors) }));
    };
    // The maker's model of the enclosure takes the place of the generic body, walls,
    // door and plates.
    let maker = panel::maker_model(prj, e);
    if let Some(model) = &maker {
        let of = |door: bool| -> Vec<Tri> { model.iter().filter(|(f, _)| (*f == Some(panel::Face::Door)) == door).map(|(_, t)| *t).collect() };
        solid(Source::component(e, Role::Body), &format!("{} {} {}", e.name, kind_role(Role::Body), e.part), component_color(Role::Body), false, of(false), Vec::new());
        solid(Source::component(e, Role::Door), &format!("{} {}", e.name, kind_role(Role::Door)), component_color(Role::Door), true, of(true), Vec::new());
    }
    let generic = |role: Role| maker.is_none() || !matches!(role, Role::Body | Role::Door | Role::Wall(_) | Role::GlandPlate | Role::MountingPlate);
    for c in panel::components(e).into_iter().filter(|c| !c.boxes.is_empty() && generic(c.role)) {
        let name = if c.part.is_empty() { format!("{} {}", e.name, kind_role(c.role)) } else { format!("{} {} {}", e.name, kind_role(c.role), c.part) };
        let tris = c.boxes.into_iter().flat_map(up_box).collect();
        solid(Source::component(e, c.role), &name, component_color(c.role), matches!(c.role, Role::Door | Role::RoomWall(_)), tris, Vec::new());
    }
    for it in e.items.iter().filter(|i| i.kind != ItemKind::Cutout) {
        // A busbar system: its copper bars and their insulating holders apart.
        if it.kind == ItemKind::Busbar {
            for (color, name, role) in [(panel::busbars::COPPER, "Busbar", ""), (panel::busbars::HOLDER, "Busbar holder", "holder")] {
                let tris: Vec<Tri> = panel::busbars::mesh(prj, it).into_iter().filter(|t| t.1 == Some(color)).map(|t| t.0).collect();
                solid(Source::item(it.id, role), name, color, false, panel::place_triangles(e, it, tris).into_iter().map(|t| t.map(up)).collect(), Vec::new());
            }
            continue;
        }
        let name = if it.tag.is_empty() { kind_name(it.kind) } else { it.tag.as_str() };
        let base = color(it.kind);
        let (tris, colors) = match panel::device_mesh_painted(prj, it) {
            Some(tris) => {
                let (tris, colors): (Vec<Tri>, Vec<[u8; 3]>) = tris.into_iter().map(|(t, c)| (t, c.unwrap_or(base))).unzip();
                (panel::place_triangles(e, it, tris).into_iter().map(|t| t.map(up)).collect(), colors)
            }
            None => {
                let (b0, b1) = panel::item_box(e, it);
                (box_triangles(up([b0[0], b1[1], b0[2]]), up([b1[0], b0[1], b1[2]])), Vec::new())
            }
        };
        solid(Source::item(it.id, ""), name, base, false, tris, colors);
    }
    // The copper bars placed in the enclosure, bent as they are made.
    let m = &prj.layout.manufacturing;
    for b in m.bars.iter().filter(|b| b.enclosure == e.name && b.place.is_some()) {
        // With a role: `Project::object_ids` leaves the bars out, so an item can have the same id.
        solid(Source::of(b.id, "copper bar"), &format!("Copper bar {}", b.name), panel::busbars::COPPER, false, panel::copper::mesh(e, b, &m.bar_rules).into_iter().map(|t| t.map(up)).collect(), Vec::new());
    }
    // The drives of the machines on the floor (shafts, couplings, belts, gear cases).
    for d in panel::drives(prj, e) {
        let name = e.items.iter().find(|i| i.id == d.machine).map_or_else(|| "Drive".to_string(), |i| format!("{} drive", i.tag));
        let (tris, colors) = d.triangles.into_iter().map(|(t, c)| (t.map(up), c)).unzip();
        solid(Source::of(d.machine, format!("drive {}", d.motor)), &name, [112, 116, 124], false, tris, colors);
    }
    out
}

/// Colour of the crossings at the hinges of a door.
pub const CROSSING: [u8; 3] = [64, 132, 214];

/// One solid of a 3D view with which enclosure and panel item it shows (`None` for
/// enclosure components, copper bars, drives and door crossings).
#[derive(Clone, Debug, PartialEq)]
pub struct ItemSolid {
    pub enclosure: u64,
    pub item: Option<u64>,
    pub kind: Option<ItemKind>,
    /// Belongs to the door (the door leaf, door crossings, or an item mounted on Face::Door).
    pub on_door: bool,
    /// The door leaf or crossing itself (not an item mounted on the door).
    pub is_door_leaf: bool,
    pub solid: Solid,
}

/// The solids of an enclosure as a 3D view shows them, with their enclosure and panel item:
/// with the crossings at the hinges of its door, which are places and no parts, so that the
/// exchange files leave them out. They go with the door: like it they are see-through solids,
/// which a view without doors leaves out.
fn shown_item_solids(prj: &Project, e: &Enclosure) -> Vec<ItemSolid> {
    let up = |y: f32| e.height - y;
    let mut out: Vec<ItemSolid> = enclosure_sources(prj, e)
        .into_iter()
        .map(|(from, solid)| {
            let item = from.item.and_then(|id| e.items.iter().find(|i| i.id == id));
            let kind = item.map(|i| i.kind);
            let is_door_leaf = from.item.is_none() && from.role == kind_role(Role::Door);
            let bar_on_door = from.role == "copper bar"
                && prj.layout.manufacturing.bars.iter().any(|b| b.id == from.object && b.place.as_ref().is_some_and(|p| p.face == panel::Face::Door));
            let on_door = is_door_leaf || item.is_some_and(|i| i.face == panel::Face::Door) || bar_on_door;
            ItemSolid { enclosure: e.id, item: from.item, kind, on_door, is_door_leaf, solid }
        })
        .collect();
    out.extend(e.door_crossings.iter().filter_map(|c| {
        let (lo, hi) = panel::crossings::place(e, c)?;
        let triangles = box_triangles([lo[0], up(hi[1]), lo[2]], [hi[0], up(lo[1]), hi[2]]);
        Some(ItemSolid {
            enclosure: e.id,
            item: None,
            kind: None,
            on_door: true,
            is_door_leaf: true,
            solid: Solid { name: format!("Door crossing {}", c.name), color: CROSSING, transparent: true, triangles, colors: Vec::new() },
        })
    }));
    out
}

/// The solids of an enclosure in the coordinates of its 3D view, each with its enclosure and
/// panel item, and with its door crossings; with `lineup` those of the enclosures bayed with
/// it beside it, as they stand in the line-up.
pub fn lineup_item_solids(prj: &Project, e: &Enclosure, lineup: bool) -> Vec<ItemSolid> {
    let layout = &prj.layout;
    let Some(ei) = layout.enclosures.iter().position(|x| x.id == e.id).filter(|_| lineup) else {
        return shown_item_solids(prj, e);
    };
    let pos = panel::positions(layout);
    let base = [pos[ei][0], e.build.plinth, pos[ei][2]];
    let mut out = Vec::new();
    for i in panel::lineup_of(layout, ei) {
        let x = &layout.enclosures[i];
        let o = [pos[i][0] - base[0], x.build.plinth - base[1], pos[i][2] - base[2]];
        for mut s in shown_item_solids(prj, x) {
            for t in &mut s.solid.triangles {
                *t = t.map(|q| [q[0] + o[0], q[1] + o[1], q[2] + o[2]]);
            }
            out.push(s);
        }
    }
    out
}

/// The solids of an enclosure in the coordinates of its 3D view, with its door crossings; with
/// `lineup` those of the enclosures bayed with it beside it, as they stand in the line-up.
pub fn lineup_solids(prj: &Project, e: &Enclosure, lineup: bool) -> Vec<Solid> {
    lineup_item_solids(prj, e, lineup).into_iter().map(|s| s.solid).collect()
}

/// Name of a component in the exported scene (machine data, not translated); part of the
/// GlobalIds of the IFC export ([`Source::role`]), which change with it.
fn kind_role(role: Role) -> &'static str {
    match role {
        Role::Body => "enclosure",
        Role::Door => "door",
        Role::Wall(panel::Face::Left) => "left side panel",
        Role::Wall(panel::Face::Right) => "right side panel",
        Role::Wall(panel::Face::Rear) => "rear wall",
        Role::Wall(panel::Face::Roof) => "roof",
        Role::Wall(_) => "bottom",
        Role::GlandPlate => "gland plate",
        Role::MountingPlate => "mounting plate",
        Role::Plinth => "plinth",
        Role::BayingKit => "baying kit",
        Role::RackRails => "19-inch mounting rails",

        Role::RoomWall(panel::Face::Roof) => "ceiling",
        Role::RoomWall(panel::Face::Inner(..)) => "inner wall",
        Role::RoomWall(_) => "wall",
        Role::Plane(_) => "mounting plane",
        Role::Standoffs(_) => "stand-offs",
    }
}

/// All enclosures of the project side by side: bayed ones in their line-up, all
/// standing on the floor (y 0).
pub fn scene(prj: &Project) -> Vec<EnclosureScene> {
    scene_items(prj).into_iter().map(|(es, _)| es).collect()
}

/// The scene with, for every solid of an enclosure, the id of the panel item it shows.
pub fn scene_items(prj: &Project) -> Vec<(EnclosureScene, Vec<Option<u64>>)> {
    scene_sources(prj).into_iter().map(|(es, from)| (es, from.into_iter().map(|s| s.item).collect())).collect()
}

/// The scene with, for every solid of an enclosure, what it shows.
pub fn scene_sources(prj: &Project) -> Vec<(EnclosureScene, Vec<Source>)> {
    let pos = panel::positions(&prj.layout);
    prj.layout
        .enclosures
        .iter()
        .zip(pos)
        .map(|(e, o)| {
            let (from, solids) = enclosure_sources(prj, e).into_iter().unzip();
            (EnclosureScene { name: e.name.clone(), offset: [o[0], e.build.plinth, o[2]], solids }, from)
        })
        .collect()
}

#[cfg(test)]
mod tests;
