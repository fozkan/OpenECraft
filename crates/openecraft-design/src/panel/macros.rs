//! Assemblies and 3D macros of the panel layout: items grouped into an assembly move
//! and are selected together; a 3D macro stores a group of items (on one or several
//! faces) to insert it again: items without an anchor relative to the insertion
//! point, anchored items at their place on their face. Device items of a macro take
//! an unplaced device with the same part, otherwise they become accessories.

use crate::panel::EnclosureExt;
use crate::panel::placement::AnchorExt;
use super::{apply_one_anchor, part_by_number, snap_to_rail, Align, Anchor, Face, ItemKind, PanelItem, DUCT_PART, DUCT_PROFILE, RAIL_PART, RAIL_PROFILE};
use crate::geom::P;
use crate::model::Project;
use openecraft_i18n::{tr, tr_const};
use std::collections::HashSet;
pub use crate::model::panel::{ItemGroup, PanelMacro};

/// Names of the built-in macros (English; translated where shown).
pub const BUILTIN: [&str; 5] = [
    tr_const!("Duct frame with rails"),
    tr_const!("Filter fan with outlet filter"),
    tr_const!("Cable entry 5 x M25"),
    tr_const!("Door handle and document holder"),
    tr_const!("Enclosure light"),
];

fn anchored(kind: ItemKind, part: &str, face: Face, (w, h, d): (f32, f32, f32), z: f32, x: Align, y: Align) -> PanelItem {
    PanelItem { kind, part: part.into(), w, h, d, z, face, anchor: Anchor { x, y }, ..Default::default() }
}

fn part_size(prj: &Project, part: &str) -> (f32, f32, f32, f32) {
    let pd = part_by_number(prj, part);
    let pd = pd.as_deref();
    let [w, h, d] = pd.and_then(|p| p.size()).unwrap_or([40.0, 40.0, 40.0]);
    let outside = pd.and_then(|p| super::tech_number(p, "Outside")).unwrap_or(0.0);
    (w, h, d, -outside)
}

fn accessory(prj: &Project, part: &str, face: Face, x: Align, y: Align) -> PanelItem {
    let (w, h, d, z) = part_size(prj, part);
    anchored(ItemKind::Accessory, part, face, (w, h, d), z, x, y)
}

/// The macros that come with the program.
pub fn builtin_macros(prj: &Project) -> Vec<PanelMacro> {
    use Align::*;
    let (dw, dd) = DUCT_PROFILE;
    let (rw, rd) = RAIL_PROFILE;
    let duct = |x, y, horizontal: bool| {
        let size = if horizontal { (200.0, dw, dd) } else { (dw, 200.0, dd) };
        anchored(ItemKind::Duct, DUCT_PART, Face::Plate, size, 0.0, x, y)
    };
    let rail = |y| anchored(ItemKind::Rail, RAIL_PART, Face::Plate, (200.0, rw, rd), 0.0, Stretch(dw + 20.0, dw + 20.0), y);
    let glands = (0..5)
        .map(|k| {
            let (w, h, d, z) = part_size(prj, "GEN.GLAND-M25");
            PanelItem { kind: ItemKind::Accessory, part: "GEN.GLAND-M25".into(), x: 50.0 * k as f32, w, h, d, z, face: Face::Bottom, ..Default::default() }
        })
        .collect();
    let m = |name: &str, description: &str, face, items| PanelMacro { name: name.into(), description: description.into(), face, items };
    vec![
        m(
            BUILTIN[0],
            "Cable ducts along the plate edges and across the middle, two mounting rails",
            Face::Plate,
            vec![
                duct(Stretch(0.0, 0.0), Start(0.0), true),
                duct(Stretch(0.0, 0.0), End(0.0), true),
                duct(Start(0.0), Stretch(dw, dw), false),
                duct(End(0.0), Stretch(dw, dw), false),
                duct(Stretch(dw, dw), Center(0.0), true),
                rail(Start(dw + 90.0)),
                rail(End(dw + 90.0)),
            ],
        ),
        m(
            BUILTIN[1],
            "Filter fan low on the left side, outlet filter high on the right side",
            Face::Left,
            vec![accessory(prj, "GEN.FAN-FILTER-120", Face::Left, Center(0.0), End(150.0)), accessory(prj, "GEN.FAN-OUTLET-120", Face::Right, Center(0.0), Start(150.0))],
        ),
        m(BUILTIN[2], "Five cable glands M25 in a row, 50 mm apart", Face::Bottom, glands),
        m(
            BUILTIN[3],
            "Swing handle on the opening side, document holder on the inside of the door",
            Face::Door,
            vec![accessory(prj, "GEN.HANDLE-SWING", Face::Door, End(30.0), Center(0.0)), accessory(prj, "GEN.DOC-HOLDER-A4", Face::Door, Center(0.0), End(60.0))],
        ),
        m(BUILTIN[4], "LED light centred under the roof", Face::Roof, vec![accessory(prj, "GEN.LIGHT-LED-350", Face::Roof, Center(0.0), Center(0.0))]),
    ]
}

/// All macros: the project's own and those of its standards, then the built-in ones.
pub fn all_macros(prj: &Project) -> Vec<PanelMacro> {
    let mut v: Vec<PanelMacro> = prj.resolved_items("macro", |s| s.macros).into_iter().cloned().collect();
    v.extend(builtin_macros(prj));
    v
}

/// Saves a macro of the project, replacing the one of its name; refused for one a standard
/// shadows ([`Project::refuse_shadowed`]).
pub fn save_macro(prj: &mut Project, m: PanelMacro) -> Result<(), String> {
    prj.refuse_shadowed("macro", &m.name)?;
    prj.layout.macros.retain(|x| x.name != m.name);
    prj.layout.macros.push(m);
    Ok(())
}

/// Removes the project's macro `name`; refused for one a standard shadows.
pub fn remove_macro(prj: &mut Project, name: &str) -> Result<(), String> {
    prj.refuse_shadowed("macro", name)?;
    prj.layout.macros.retain(|m| m.name != name);
    prj.drop_general_pin("macro", name);
    Ok(())
}

/// The ids of the items of a group.
pub fn group_members(e: &super::Enclosure, group: u64) -> Vec<u64> {
    if group == 0 {
        return Vec::new();
    }
    e.items.iter().filter(|i| i.group == group).map(|i| i.id).collect()
}

/// A macro from items of an enclosure: the items on the face of the first one
/// relative to their common top left corner, items on other faces anchored where
/// they are. Device items keep their part, not their tag.
pub fn macro_from_items(e: &super::Enclosure, ids: &[u64], name: &str) -> Option<PanelMacro> {
    let items: Vec<&PanelItem> = e.items.iter().filter(|i| ids.contains(&i.id)).collect();
    let face = items.first()?.face;
    let min_x = items.iter().filter(|i| i.face == face && i.anchor.x == Align::Free).map(|i| i.x).fold(f32::INFINITY, f32::min);
    let min_y = items.iter().filter(|i| i.face == face && i.anchor.y == Align::Free).map(|i| i.y).fold(f32::INFINITY, f32::min);
    let (min_x, min_y) = (if min_x.is_finite() { min_x } else { 0.0 }, if min_y.is_finite() { min_y } else { 0.0 });
    let local:std::collections::HashMap<_,_>=items.iter().enumerate().map(|(n,item)|(item.id,n as u64+1)).collect();
    let has_mounts=items.iter().any(|item|item.mounted_on!=0);
    let out = items
        .into_iter()
        .map(|i| {
            let mut it = PanelItem { id: if has_mounts {local[&i.id]} else {0}, group: 0, ..i.clone() };
            it.set_tag("");
            it.set_owner_device("");
            if it.mounted_on!=0 {it.mounted_on=local.get(&it.mounted_on).copied().unwrap_or(0);it.mounting_explicit=true;}
            it.unpair_loose();
            if it.face == face {
                it.x -= if it.anchor.x == Align::Free { min_x } else { 0.0 };
                it.y -= if it.anchor.y == Align::Free { min_y } else { 0.0 };
            } else {
                // On another face: kept where it is.
                let fix = |a: Align| if a == Align::Free { Align::Start(0.0) } else { a };
                let anchor = Anchor { x: fix(it.anchor.x), y: fix(it.anchor.y) };
                it.anchor = anchor.capture(&it, e.face_size(it.face));
            }
            it
        })
        .collect();
    Some(PanelMacro { name: name.into(), description: String::new(), face, items: out })
}

/// Inserts a macro into an enclosure with the top left corner of its relative items
/// at `at` on `face` (anchored items go to their place). The items become one group.
/// Returns the ids of the new items.
pub fn insert_macro(prj: &mut Project, enc: usize, m: &PanelMacro, face: Face, at: P) -> Vec<u64> {
    if enc >= prj.layout.enclosures.len() {
        return Vec::new();
    }
    let group = prj.new_id();
    prj.layout.enclosures[enc].groups.push(ItemGroup { id: group, name: m.title().to_string(), source: m.name.clone() });
    fill(prj, enc, m, face, at, group, &[])
}

/// Puts the items of `m` around the item `id`, which stands for the first item of `m` of the same
/// part and takes the items mounted on that; as accessories, all in one group. One the device
/// has among its parts already is not billed twice. Returns the ids of the new items.
pub fn insert_around(prj: &mut Project, enc: usize, id: u64, m: &PanelMacro) -> Vec<u64> {
    let Some(placed) = prj.layout.enclosures.get(enc).and_then(|e| e.item(id)).cloned() else { return Vec::new() };
    let Some(n) = m.items.iter().position(|i| i.part == placed.part).filter(|_| m.items.len() > 1) else { return Vec::new() };
    let mut rest = m.clone();
    let main = rest.items.remove(n);
    // What the item carries is as high above it as in the macro, also on another rail.
    let mut carried: Vec<u64> = std::iter::once(main.id).filter(|id| *id != 0).collect();
    while let Some(i) = rest.items.iter().find(|i| i.id != 0 && carried.contains(&i.mounted_on) && !carried.contains(&i.id)) {
        carried.push(i.id);
    }
    // What stood beside it on a rail or plate the macro has not goes beside it on its support.
    let beside = |i: &PanelItem| main.mounted_on != 0 && i.mounted_on == main.mounted_on && m.items.iter().all(|s| s.id != main.mounted_on);
    // How many of each part the device has besides the item placed.
    let mut own: std::collections::HashMap<String, u32> = Default::default();
    for r in prj.devices.get(&placed.tag).iter().flat_map(|d| &d.parts) {
        *own.entry(r.number.clone()).or_default() += r.count;
    }
    own.entry(placed.part.clone()).and_modify(|n| *n = n.saturating_sub(1));
    for i in &mut rest.items {
        if carried.contains(&i.mounted_on) || beside(i) {
            i.z += placed.z - main.z;
        }
        if i.kind == ItemKind::Device {
            i.kind = ItemKind::Accessory;
        }
        if let Some(n) = own.get_mut(&i.part).filter(|n| **n > 0 && !i.bom_excluded) {
            *n -= 1;
            i.bom_excluded = true;
        }
    }
    rest.face = main.face;
    let group = prj.new_id();
    prj.layout.enclosures[enc].groups.push(ItemGroup { id: group, name: m.name.clone(), source: String::new() });
    let ids = fill(prj, enc, &rest, placed.face, P { x: placed.x - main.x, y: placed.y - main.y }, group, &[]);
    for it in &mut prj.layout.enclosures[enc].items {
        if it.id == id {
            it.group = group;
        }
        let Some(src) = ids.iter().position(|k| *k == it.id).map(|k| &rest.items[k]) else { continue };
        if src.mounted_on != 0 && src.mounted_on == main.id {
            (it.mounted_on, it.pair) = (id, src.pair.clone());
        } else if beside(src) {
            it.mounted_on = placed.mounted_on;
        }
    }
    ids
}

/// The items of `m` placed into the group `group` of the enclosure `enc`; a new item that
/// matches one of `old` ([`same_item`], in order) keeps its id, tag and device.
fn fill(prj: &mut Project, enc: usize, m: &PanelMacro, face: Face, at: P, group: u64, old: &[(usize, &PanelItem)]) -> Vec<u64> {
    let mut taken: HashSet<String> = HashSet::new();
    let mut ids = Vec::new();
    let new_ids: Vec<_> = m.items.iter().enumerate().map(|(n, _)| old.iter().find(|(k, _)| *k == n).map(|(_, o)| o.id).unwrap_or_else(|| prj.new_id())).collect();
    let mapping:std::collections::HashMap<_,_>=m.items.iter().zip(&new_ids).filter(|(src,_)|src.id!=0).map(|(src,id)|(src.id,*id)).collect();
    for (n, (src, id)) in m.items.iter().zip(new_ids).enumerate() {
        let mut it = PanelItem { id, group, ..src.clone() };
        if it.mounted_on!=0 {it.mounted_on=mapping.get(&it.mounted_on).copied().unwrap_or(0);it.mounting_explicit=true;}
        it.unpair_loose();
        if it.face == m.face {
            it.face = face;
            if it.anchor.x == Align::Free {
                it.x += at.x;
            }
            if it.anchor.y == Align::Free {
                it.y += at.y;
            }
        }
        let kept = old.iter().find(|(k, _)| *k == n).map(|(_, o)| *o).filter(|o| o.kind == ItemKind::Device && !o.tag.is_empty());
        if let Some(o) = kept {
            (it.kind, it.rail_mount) = (ItemKind::Device, o.rail_mount);
            it.set_tag(o.tag.clone());
            it.set_owner_device(o.owner_device.clone());
        } else if it.kind == ItemKind::Device {
            let waiting: Vec<_> = super::devices_to_place(prj).into_iter().filter(|d| d.part == it.part && !taken.contains(&d.tag)).collect();
            // The device the item names, else the first one that no item names.
            let named = waiting.iter().position(|d| d.tag == it.tag);
            let at = named.or_else(|| waiting.iter().position(|d| m.items.iter().all(|o| o.tag != d.tag)));
            let free = at.and_then(|at| waiting.into_iter().nth(at));
            match free {
                Some(d) => {
                    taken.insert(d.tag.clone());
                    it.set_tag(d.tag);
                    if !it.rail_mount_override {it.rail_mount = part_by_number(prj, &d.part).map(|p| p.effective_rail_mount()).unwrap_or_default();}
                }
                None => {
                    it.kind = ItemKind::Accessory;
                    // The pair was the device's.
                    it.pair = Default::default();
                    it.set_tag("");
                }
            }
        }
        let e = &mut prj.layout.enclosures[enc];
        apply_one_anchor(e, &mut it);
        if !it.mounting_explicit {snap_to_rail(e, &mut it);}
        ids.push(it.id);
        e.items.push(it);
    }
    ids
}

/// An item of a placement stands for an item of its macro: the same part and kind (a device
/// of the macro may have become an accessory).
fn same_item(placed: &PanelItem, src: &PanelItem) -> bool {
    let kind = |k: ItemKind| if k == ItemKind::Device { ItemKind::Accessory } else { k };
    placed.part == src.part && kind(placed.kind) == kind(src.kind)
}

/// The number of placements of the macro `name`: the groups inserted from it.
pub fn placements(prj: &Project, name: &str) -> usize {
    prj.layout.enclosures.iter().flat_map(|e| &e.groups).filter(|g| g.source == name).count()
}

/// What [`update_placements`] changed: the number of groups and the enclosures they are
/// in, in the order of the layout.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Updated {
    pub groups: usize,
    pub enclosures: Vec<String>,
}

/// Replaces the items of every placement of `m` (a group whose source is its name) with
/// the macro's: at the top left corner of the group's items on the face it was inserted on,
/// so that a group moved by hand keeps its place. An item standing for the same item of
/// the macro ([`same_item`], in order) keeps its id and its device; the others are new,
/// items gone from the macro are removed. Group and name stay.
pub fn update_placements(prj: &mut Project, m: &PanelMacro) -> Updated {
    let mut done = Updated::default();
    for ei in 0..prj.layout.enclosures.len() {
        let groups: Vec<u64> = prj.layout.enclosures[ei].groups.iter().filter(|g| g.source == m.name).map(|g| g.id).collect();
        for group in groups {
            let old: Vec<PanelItem> = prj.layout.enclosures[ei].items.iter().filter(|i| i.group == group).cloned().collect();
            let mut used = vec![false; old.len()];
            let pairs: Vec<(usize, &PanelItem)> = m
                .items
                .iter()
                .enumerate()
                .filter_map(|(n, src)| {
                    let k = (0..old.len()).find(|k| !used[*k] && same_item(&old[*k], src))?;
                    used[k] = true;
                    Some((n, &old[k]))
                })
                .collect();
            // The face it was inserted on and the corner of its relative items there: also when
            // none of them matches an item of the macro any more, its relative items are the ones
            // with a free axis (those on other faces are anchored).
            let free = |i: &PanelItem| i.anchor.x == Align::Free || i.anchor.y == Align::Free;
            let face = pairs
                .iter()
                .find(|(n, _)| m.items[*n].face == m.face)
                .map(|(_, o)| o.face)
                .or_else(|| old.iter().find(|&i| free(i)).map(|i| i.face))
                .unwrap_or(m.face);
            let corner = |items: &mut dyn Iterator<Item = &PanelItem>, f: Face| {
                let (mut x, mut y) = (f32::INFINITY, f32::INFINITY);
                for i in items.filter(|i| i.face == f) {
                    if i.anchor.x == Align::Free {
                        x = x.min(i.x);
                    }
                    if i.anchor.y == Align::Free {
                        y = y.min(i.y);
                    }
                }
                (if x.is_finite() { x } else { 0.0 }, if y.is_finite() { y } else { 0.0 })
            };
            let (ox, oy) = corner(&mut old.iter(), face);
            let (sx, sy) = corner(&mut m.items.iter(), m.face);
            let gone: HashSet<u64> = old.iter().map(|i| i.id).filter(|id| !pairs.iter().any(|(_, o)| o.id == *id)).collect();
            let e = &mut prj.layout.enclosures[ei];
            // Outside items mounted on an item gone from the macro stay where they are.
            super::remove_items(e, &gone.into_iter().collect::<Vec<_>>());
            e.items.retain(|i| i.group != group);
            fill(prj, ei, m, face, P { x: ox - sx, y: oy - sy }, group, &pairs);
            done.groups += 1;
            let name = &prj.layout.enclosures[ei].name;
            if !done.enclosures.contains(name) {
                done.enclosures.push(name.clone());
            }
        }
    }
    done
}

/// The macros of `after` that differ from those of the same name in `before` and have
/// placements in `after`: the ones whose placements [`update_placements`] can update.
pub fn changed_with_placements(before: &Project, after: &Project) -> Vec<PanelMacro> {
    let old = all_macros(before);
    all_macros(after).into_iter().filter(|m| placements(after, &m.name) > 0 && old.iter().find(|o| o.name == m.name) != Some(m)).collect()
}

/// Behaviour of [`PanelMacro`] that needs more than the model.
pub trait PanelMacroExt {
    /// Name to show: built-in macros are translated.
    fn title(&self) -> &str;

    fn is_builtin(&self) -> bool;
}

impl PanelMacroExt for PanelMacro {
    fn title(&self) -> &str {
        BUILTIN.iter().find(|n| **n == self.name).map(|n| tr(n)).unwrap_or(&self.name)
    }

    fn is_builtin(&self) -> bool {
        BUILTIN.contains(&self.name.as_str())
    }
}
