//! Similar enclosures as templates (roadmap F16.4): how similar the cabinets of a project are to one of them
//! ([`rank`]), and what a cabinet takes over from another one ([`take_over`]): its mounting planes, the area of its
//! mounting plate and the settings of its items.

use super::pairs::drop_broken;
use super::{apply_anchors, is_rack, outside, part_by_number, planes, separation, Enclosure, EnclosureExt, Face, Fastening, ItemKind, MountingPlane, PanelItem, PlaneKind};
use crate::model::Project;
use openecraft_i18n::{tr, tr_fmt};
use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};

/// As many cabinets are listed at most.
pub const LISTED: usize = 10;
/// Two items less alike than this are no pair.
const PAIR: f32 = 0.5;
/// What the size of the cabinet counts; the rest is that of its items.
const CABINET: f32 = 0.25;

/// How similar a cabinet is to the one asked about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Similar {
    /// Its place in the layout.
    pub enclosure: usize,
    /// 100 where all that is compared is equal, rounded down.
    pub percent: u8,
    /// Its items with a counterpart, and all of its items.
    pub pairs: usize,
    pub items: usize,
}

/// Something left to do by hand, with the items it is about (none: it is about the cabinet).
#[derive(Clone, Debug, PartialEq)]
pub struct Open {
    pub items: Vec<u64>,
    pub reason: String,
}

/// What a cabinet took over.
#[derive(Clone, Debug, PartialEq)]
pub struct Taken {
    /// IDs of the mounting planes added.
    pub planes: Vec<u64>,
    /// The area of the mounting plate was set.
    pub plate: bool,
    /// Items whose settings changed.
    pub items: Vec<u64>,
    pub open: Vec<Open>,
}

impl Taken {
    /// Nothing was changed.
    pub fn is_empty(&self) -> bool {
        self.planes.is_empty() && !self.plate && self.items.is_empty()
    }
}

/// Only cabinets are compared: no rooms and no open assemblies.
pub fn is_cabinet(e: &Enclosure) -> bool {
    !e.is_room() && !e.is_assembly()
}

fn cabinet(prj: &Project, k: usize) -> Result<&Enclosure, String> {
    let e = prj.layout.enclosures.get(k).ok_or_else(|| tr_fmt!("No enclosure {}", k))?;
    if is_cabinet(e) { Ok(e) } else { Err(tr_fmt!("{} is no cabinet: only cabinets have mounting planes", e.name)) }
}

/// The parts of the items compared: each is looked up once, and each two are compared once.
#[derive(Default)]
struct Parts<'a> {
    numbers: HashMap<&'a str, usize>,
    /// The words of the description of each.
    words: Vec<BTreeSet<String>>,
    alike: HashMap<(usize, usize), f32>,
}

impl<'a> Parts<'a> {
    /// The place of a part in the list; none for an item without one.
    fn of(&mut self, prj: &Project, number: &'a str) -> Option<usize> {
        if number.is_empty() {
            return None;
        }
        let next = self.words.len();
        let k = *self.numbers.entry(number).or_insert(next);
        if k == next {
            let text = part_by_number(prj, number).map(|p| p.description.to_lowercase()).unwrap_or_default();
            self.words.push(text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect());
        }
        Some(k)
    }

    /// 1 for the same part, else the share of the words that both descriptions have.
    fn alike(&mut self, a: usize, b: usize) -> f32 {
        if a == b {
            return 1.0;
        }
        let (x, y) = (&self.words[a], &self.words[b]);
        *self.alike.entry((a.min(b), a.max(b))).or_insert_with(|| x.intersection(y).count() as f32 / x.union(y).count().max(1) as f32)
    }
}

/// What is compared of an item.
struct Traits {
    id: u64,
    kind: ItemKind,
    face: String,
    size: [f32; 3],
    /// Its middle as a share of its face.
    at: [f32; 2],
    part: Option<usize>,
}

/// The name of a face that is the same in another cabinet: a mounting plane by its name, not by its ID or its number.
fn face_name(e: &Enclosure, face: Face) -> String {
    match face {
        Face::Plane(id, side) => format!("{side} {}", planes::plane(e, id).map_or("", |pl| pl.name.as_str())),
        f => f.key().into(),
    }
}

fn traits<'a>(prj: &Project, e: &'a Enclosure, parts: &mut Parts<'a>) -> Vec<Traits> {
    let share = |v: f32, of: f32| if of > 0.0 { v / of } else { 0.0 };
    let mut out = Vec::with_capacity(e.items.len());
    for it in &e.items {
        let (w, h) = e.face_size(it.face);
        out.push(Traits {
            id: it.id,
            kind: it.kind,
            face: face_name(e, it.face),
            size: [it.w, it.h, it.d],
            at: [share(it.x + it.w / 2.0, w), share(it.y + it.h / 2.0, h)],
            part: parts.of(prj, &it.part),
        });
    }
    out
}

/// The smaller by the larger length, averaged: 1 for the same size.
fn same_size(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| if a[k].max(b[k]) > 0.0 { (a[k].min(b[k]) / a[k].max(b[k])).max(0.0) } else { 1.0 }).sum::<f32>() / 3.0
}

/// How alike two items are: their size, their place on the face and their part count the same. Where neither has a
/// part only the size and the place count.
fn alike(a: &Traits, b: &Traits, parts: &mut Parts<'_>) -> f32 {
    let away = (a.at[0] - b.at[0]).hypot(a.at[1] - b.at[1]);
    let (size, place) = (same_size(a.size, b.size), (1.0 - 2.0 * away).max(0.0));
    match (a.part, b.part) {
        (None, None) => (size + place) / 2.0,
        (Some(x), Some(y)) => (size + place + parts.alike(x, y)) / 3.0,
        _ => (size + place) / 3.0,
    }
}

/// The items of both that belong together (IDs) with how alike they are, the most alike first. Each item is in one
/// pair at most.
fn pair_up(a: &[Traits], b: &[Traits], parts: &mut Parts<'_>) -> Vec<(u64, u64, f32)> {
    let mut there: HashMap<(&str, ItemKind), Vec<&Traits>> = HashMap::new();
    for y in b {
        there.entry((y.face.as_str(), y.kind)).or_default().push(y);
    }
    let mut all: Vec<(u64, u64, f32)> = Vec::new();
    for x in a {
        for y in there.get(&(x.face.as_str(), x.kind)).into_iter().flatten() {
            let much = alike(x, y, parts);
            if much >= PAIR {
                all.push((x.id, y.id, much));
            }
        }
    }
    all.sort_by(|p, q| q.2.total_cmp(&p.2).then((p.0, p.1).cmp(&(q.0, q.1))));
    let (mut left, mut right) = (HashSet::new(), HashSet::new());
    all.retain(|p| !left.contains(&p.0) && !right.contains(&p.1) && left.insert(p.0) && right.insert(p.1));
    all
}

/// The other cabinets of the project, the most similar to `ei` first and [`LISTED`] at most: by the size of the
/// cabinet and by the number, size, place and part of the items. Those equally similar are in the order of the layout.
pub fn rank(prj: &Project, ei: usize) -> Result<Vec<Similar>, String> {
    let e = cabinet(prj, ei)?;
    let mut parts = Parts::default();
    let mine = traits(prj, e, &mut parts);
    let mut out: Vec<(u32, Similar)> = Vec::new();
    for (k, other) in prj.layout.enclosures.iter().enumerate().filter(|(k, o)| *k != ei && is_cabinet(o)) {
        let theirs = traits(prj, other, &mut parts);
        let pairs = pair_up(&mine, &theirs, &mut parts);
        let most = mine.len().max(theirs.len());
        let items = if most == 0 { 1.0 } else { pairs.iter().map(|p| p.2).sum::<f32>() / most as f32 };
        let size = same_size([e.width, e.height, e.depth], [other.width, other.height, other.depth]);
        // In hundredths of a percent: the order is finer than the percentage shown, but not as fine as the error of a sum.
        let score = ((CABINET * size + (1.0 - CABINET) * items) * 10_000.0).round().clamp(0.0, 10_000.0) as u32;
        out.push((score, Similar { enclosure: k, percent: (score / 100) as u8, pairs: pairs.len(), items: theirs.len() }));
    }
    out.sort_by_key(|(score, s)| (Reverse(*score), s.enclosure));
    Ok(out.into_iter().take(LISTED).map(|(_, s)| s).collect())
}

/// Gives the cabinet `ei` what the cabinet `from` has and it lacks. What it states itself stays, no item is added, and
/// an item keeps its place on its face unless it is anchored to an edge that moved. On an error nothing is changed.
pub fn take_over(prj: &mut Project, ei: usize, from: usize) -> Result<Taken, String> {
    let (mut e, t) = (cabinet(prj, ei)?.clone(), cabinet(prj, from)?.clone());
    if ei == from {
        return Err(tr("An enclosure cannot be its own template").into());
    }
    let mut open = Vec::new();
    let plate = take_plate(&mut e, &t, &mut open);
    let mut added = Vec::new();
    for pl in lacking_planes(&e, &t, &mut open) {
        let id = prj.new_id();
        e.planes.push(MountingPlane { id, ..pl });
        added.push(id);
    }
    let (items, alone) = take_settings(prj, &mut e, &t);
    if !alone.is_empty() {
        open.push(Open { reason: tr_fmt!("Items without a counterpart in {}: {}", t.name, alone.len()), items: alone });
    }
    let done = Taken { planes: added, plate, items, open };
    if !done.is_empty() {
        prj.layout.enclosures[ei] = e;
    }
    Ok(done)
}

/// Gives `e` the area of the mounting plate of `t` where it states none itself, with the same distances to the walls.
fn take_plate(e: &mut Enclosure, t: &Enclosure, open: &mut Vec<Open>) -> bool {
    let states = |x: &Enclosure| x.mounting_origin.is_some() || x.mounting_size.is_some();
    let without = |x: &Enclosure| x.no_implicit_plate || is_rack(x);
    if states(e) || !states(t) || without(e) || without(t) {
        return false;
    }
    let mut new = e.clone();
    new.mounting_origin = t.mounting_origin;
    new.mounting_size = t.mounting_size.map(|[w, h]| [w + e.width - t.width, h + e.height - t.height]);
    let ((w, h), at) = (new.plate_size(), new.face_offset(Face::Plate));
    // `plate_size` gives 10 mm for less.
    let fits = w > 10.0 && h > 10.0 && at.x + w <= new.width + 0.01 && at.y + h <= new.height + 0.01 && new.face_room(Face::Plate) > 0.0;
    if !fits {
        open.push(Open { items: Vec::new(), reason: tr_fmt!("The mounting plate of {} does not fit into {}", t.name, e.name) });
        return false;
    }
    apply_anchors(&mut new);
    let before: HashSet<u64> = outside(e).into_iter().collect();
    let off: Vec<u64> = outside(&new).into_iter().filter(|id| !before.contains(id)).collect();
    if !off.is_empty() {
        open.push(Open { reason: tr_fmt!("Items that no longer fit on their face: {}", off.len()), items: off });
    }
    *e = new;
    true
}

/// What the edges of a plane keep their distances to, as a place and a size on its base face: for a partition or a
/// barrier the walls around it, which it may have to reach, otherwise the edges of the base face.
fn bounds(e: &Enclosure, pl: &MountingPlane) -> [f32; 4] {
    if let Some(inside) = separation::inside(e).filter(|_| pl.kind.separates()) {
        let r = planes::plane_over(e, pl.kind, pl.base, inside);
        return [r.x, r.y, r.w, r.h];
    }
    let (w, h) = e.face_size(pl.base);
    [0.0, 0.0, w, h]
}

/// The mounting planes of `t` that `e` has no plane of the same name for, as they are in `e` (still with the IDs of
/// those of `t`).
fn lacking_planes(e: &Enclosure, t: &Enclosure, open: &mut Vec<Open>) -> Vec<MountingPlane> {
    let mut out: Vec<MountingPlane> = Vec::new();
    let mut by_hand = |reason: String| open.push(Open { items: Vec::new(), reason });
    // From the mounting plate to the door.
    let depth = |x: &Enclosure| x.depth - x.wall() - x.mounting_z();
    for pl in &t.planes {
        if let Some(own) = e.planes.iter().chain(&out).find(|x| x.name == pl.name) {
            if (own.kind, own.base) != (pl.kind, pl.base) {
                by_hand(tr_fmt!("{} already has a mounting plane {}", e.name, pl.name));
            }
            continue;
        }
        let (here, there) = (bounds(e, pl), bounds(t, pl));
        let mut new = pl.clone();
        new.x += here[0] - there[0];
        new.y += here[1] - there[1];
        new.w += here[2] - there[2];
        new.h += here[3] - there[3];
        if pl.kind == PlaneKind::SwingFrame {
            // It hangs behind the door.
            new.distance += depth(e) - depth(t);
        }
        let inside = planes::back_inside(e, &new).is_none() || planes::back_inside(t, pl).is_some();
        if new.w < 10.0 || new.h < 10.0 || new.distance < 0.0 || !inside {
            by_hand(tr_fmt!("Mounting plane {} does not fit into {}", pl.name, e.name));
            continue;
        }
        if !new.part.is_empty() && ((new.w - pl.w).abs() > 0.1 || (new.h - pl.h).abs() > 0.1) {
            // A sheet of another size is another part.
            new.part.clear();
            by_hand(tr_fmt!("Mounting plane {} has another size than in {}: choose its part", pl.name, t.name));
        }
        out.push(new);
    }
    out
}

/// Gives the items of `e` the settings of their counterparts in `t`: the items changed, and those without a counterpart.
fn take_settings(prj: &Project, e: &mut Enclosure, t: &Enclosure) -> (Vec<u64>, Vec<u64>) {
    let model = counterparts(prj, e, t);
    let models: HashMap<u64, &PanelItem> = t.items.iter().map(|i| (i.id, i)).collect();
    let (mut changed, mut alone) = (Vec::new(), Vec::new());
    for k in 0..e.items.len() {
        let id = e.items[k].id;
        let Some(m) = model.get(&id).and_then(|m| models.get(m)) else {
            alone.push(id);
            continue;
        };
        let mut it = e.items[k].clone();
        take_setting(prj, &mut it, m);
        if it != e.items[k] {
            // Another drilling pattern has other holes.
            drop_broken(e, &mut it, &prj.parts);
            e.items[k] = it;
            changed.push(id);
        }
    }
    (changed, alone)
}

/// The item of `t` that belongs to each item of `e`.
fn counterparts(prj: &Project, e: &Enclosure, t: &Enclosure) -> HashMap<u64, u64> {
    let mut parts = Parts::default();
    let (mine, theirs) = (traits(prj, e, &mut parts), traits(prj, t, &mut parts));
    pair_up(&mine, &theirs, &mut parts).into_iter().map(|p| (p.0, p.1)).collect()
}

/// Gives an item the settings of its counterpart `m` that neither it nor its own part states.
fn take_setting(prj: &Project, it: &mut PanelItem, m: &PanelItem) {
    let same = it.part == m.part;
    let states = |number: &str, key: &str| !same && part_by_number(prj, number).and_then(|p| p.data_value(key)).is_some_and(|v| !v.trim().is_empty());
    if it.fastening == Fastening::Auto && m.fastening != Fastening::Auto && !states(&it.part, "Fastening") {
        it.fastening = m.fastening;
    }
    if it.class.trim().is_empty() && !m.class.trim().is_empty() && !states(&it.part, "Collision class") {
        it.class.clone_from(&m.class);
    }
    if same && it.pattern.is_empty() {
        it.pattern.clone_from(&m.pattern);
    }
    // A duct is closed or preferred; one that says either says both.
    if it.kind == ItemKind::Duct && !it.closed && !it.preferred {
        (it.closed, it.preferred) = (m.closed, m.preferred);
    }
}

#[cfg(test)]
mod tests;
