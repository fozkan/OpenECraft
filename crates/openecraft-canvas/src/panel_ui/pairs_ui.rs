//! Handles and mounting points in the views of the panel layout (roadmap 2.26,
//! [`openecraft_core::panel::pairs`]): while one item is dragged or a device or accessory is
//! placed, the mounting points in reach of its handle are marked, a key takes its next handle
//! and the drop on a point mounts it there. The properties show the pair and change it.
//!
//! As in EPLAN the handle is the middle of the left edge until another one is chosen, an item
//! being placed hangs on the pointer by it, and only points catch it: along a rail it goes
//! wherever it is put.

use super::view3d::draw_ghost;
use super::{go_along, snap_moved, MoveDrag, PanelUi, ProfileResize, Tool};
use crate::shortcuts::Action;
use egui::{Color32, PointerButton, Pos2, Rect, Stroke};
use openecraft_core::analysis::Analysis;
use openecraft_core::engine::CopyOnWrite;
use openecraft_core::geom::{p, P};
use openecraft_core::model::panel::MountPair;
use openecraft_core::model::Project;
use openecraft_core::panel::pairs::{self, Candidate};
use openecraft_core::panel::{part_points, placing};
use openecraft_core::panel::types::{self, PointKind};
use openecraft_core::panel::{self, Enclosure, EnclosureExt, Face, ItemKind, PanelItem, PlaneKind, SitePose};
use openecraft_core::parts::vec3::{norm, sub, V3};
use openecraft_core::parts::{Part, PartsDb};
use openecraft_core::routing3d::manual;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeSet;

/// Colours of the handle and of the mounting points, those EPLAN gives the built-in ones.
const HANDLE_COLOR: Color32 = Color32::from_rgb(220, 40, 40);
const POINT_COLOR: Color32 = Color32::from_rgb(40, 110, 230);

/// How far (points on the screen) the handle is from a mounting point that catches it, and
/// from those that are marked.
const CATCH: f32 = 8.0;
const MARKED: f32 = 60.0;
/// In a view zoomed out a point catches from no farther than this, mm.
const MAX_CATCH: f32 = 30.0;

/// What the handle of an item is near to.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Aim {
    pub handle: String,
    /// The mounting points in reach, nearest first.
    pub points: Vec<V3>,
    /// The one the item goes on.
    pub caught: Option<Candidate>,
}

/// An item that hangs on the pointer by its handle until it is placed.
pub(super) struct Hung {
    /// Its top left corner where the pointer holds it.
    pub at: P,
    /// The item as it would be placed.
    pub item: PanelItem,
    /// What is placed instead with the placement options, if any is set.
    pub options: Option<Vec<PanelItem>>,
    pub aim: Aim,
}

impl Hung {
    /// What a click places.
    pub fn items(&self) -> &[PanelItem] {
        self.options.as_deref().unwrap_or(std::slice::from_ref(&self.item))
    }
}

/// The item dragged in the 3D view, and how far from its face it was taken.
pub(super) struct Drag3d {
    drag: MoveDrag,
    z: f32,
}

/// What the properties ask for: the item on the point `receiver` of `support` (0: its face)
/// by `handle`, or on no point.
pub(super) struct PairAsk {
    handle: String,
    on: Option<(u64, String)>,
}

pub(super) fn keys(item: &PanelItem, parts: &[Part]) -> Vec<String> {
    pairs::handles(item, false, parts).into_iter().map(|h| h.key.into_owned()).collect()
}

fn next_key(item: &PanelItem, parts: &[Part], now: &str) -> String {
    let keys = keys(item, parts);
    let at = keys.iter().position(|k| k == now).map_or(0, |i| (i + 1) % keys.len());
    keys.get(at).cloned().unwrap_or_else(|| now.to_string())
}

/// A handle in words.
pub(super) fn handle_title(key: &str) -> String {
    match key {
        pairs::START => tr("Rail clip, left or top edge").into(),
        pairs::CENTER => tr("Rail clip, middle").into(),
        pairs::END => tr("Rail clip, right or bottom edge").into(),
        _ => point_title(key),
    }
}

/// A mounting point in words.
fn point_title(key: &str) -> String {
    match key {
        pairs::LINE => tr("Anywhere along the rail"),
        pairs::START => tr("Left or top end"),
        pairs::END => tr("Right or bottom end"),
        pairs::CENTER | "middle" => tr("Middle"),
        "top_left" => tr("Top left corner"),
        "top" => tr("Middle of the top edge"),
        "top_right" => tr("Top right corner"),
        "left" => tr("Middle of the left edge"),
        "right" => tr("Middle of the right edge"),
        "bottom_left" => tr("Bottom left corner"),
        "bottom" => tr("Middle of the bottom edge"),
        "bottom_right" => tr("Bottom right corner"),
        key if part_points::is_key(key) => {
            return match part_points::named(key) {
                Some((name, Some(at))) => format!("{name}: {}", point_title(at)),
                Some((name, None)) => name.into(),
                None => String::new(),
            }
        }
        hole => return tr_fmt!("Drill hole {}", hole.trim_start_matches(|c: char| !c.is_ascii_digit())),
    }
    .into()
}

/// What an item is mounted on, in words.
fn support_title(e: &Enclosure, face: Face, support: u64) -> String {
    if support == 0 { e.face_title(face) } else { panel::item_name(e, support) }
}

/// What the `handle` of the item is near to in a view of `scale` points per mm: where the item
/// is, or with the handle at `at`. The items `moving` along are no support.
fn aim(e: &Enclosure, parts: &[Part], item: &PanelItem, handle: &str, at: Option<P>, scale: f32, moving: &[u64]) -> Aim {
    let on_rails = pairs::kind_of(handle) == Some(PointKind::Rail);
    let mut found: Vec<Candidate> = Vec::new();
    // The handles of a rail clip lie elsewhere on a rail that runs down.
    for vertical in [false, true].into_iter().take(if on_rails { 2 } else { 1 }) {
        let Some(h) = pairs::handles(item, vertical, parts).into_iter().find(|h| h.key == handle) else { break };
        let from = at.map_or([h.at[0], h.at[1]], |q| [q.x, q.y]);
        found.extend(pairs::candidate_receivers(e, parts, item, handle, from, MARKED / scale).into_iter().filter(|c| {
            c.offset.is_none() && !moving.contains(&c.support) && (!on_rails || e.item(c.support).is_some_and(|r| r.horizontal() != vertical))
        }));
    }
    found.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    let points = found.iter().map(|c| c.at).collect();
    // Of points that lie over each other the one in front.
    let nearest = found.first().map_or(0.0, |c| c.distance) + 0.01;
    let caught = found.into_iter().take_while(|c| c.distance <= nearest && c.distance <= (CATCH / scale).min(MAX_CATCH)).max_by(|a, b| a.at[2].total_cmp(&b.at[2]));
    Aim { handle: handle.to_string(), points, caught }
}

/// Whether snapping put the item flush to its neighbour, nearer to where it is held (`free`)
/// than the mounting point would: `grid` is where it would be without a neighbour.
fn flush_first(snapped: &PanelItem, free: f32, grid: f32, caught: &Candidate) -> bool {
    !snapped.rail_vertical && (snapped.x - grid).abs() > 0.01 && (snapped.x - free).abs() < (caught.place[0] - free).abs()
}

impl MoveDrag {
    /// Takes the items `ids` at `start`, with what is mounted on them; `held`: the single item
    /// among them moved by a handle.
    pub(super) fn of_items(e: &Enclosure, start: P, ids: &BTreeSet<u64>, held: Option<(u64, String)>) -> MoveDrag {
        let originals: Vec<(u64, f32, f32)> = e.items.iter().filter(|i| ids.contains(&i.id)).map(|i| (i.id, i.x, i.y)).collect();
        let mut supports: Vec<u64> = originals.iter().map(|o| o.0).collect();
        let mut mounted = panel::mounted_items(e, &supports);
        mounted.retain(|id| !ids.contains(id));
        let mut carried = Vec::new();
        let mut k = 0;
        while k < supports.len() && !mounted.is_empty() {
            let from = supports[k];
            k += 1;
            mounted.retain(|&id| {
                let Some((item, on)) = e.item(id).and_then(|i| Some((i, panel::support(e, i)?))).filter(|(_, on)| on.id == from) else { return true };
                carried.push((id, on.id, [item.x - on.x, item.y - on.y, item.z - on.z - on.d]));
                supports.push(id);
                false
            });
        }
        let taken = held.as_ref().and_then(|(id, _)| e.item(*id).cloned());
        MoveDrag { start, originals, carried, held, taken, ..Default::default() }
    }

    pub(super) fn of_end(start: P, resize: ProfileResize) -> MoveDrag {
        MoveDrag { start, resize: Some(resize), ..Default::default() }
    }

    /// Every item that moves.
    fn ids(&self) -> Vec<u64> {
        self.originals.iter().map(|o| o.0).chain(self.carried.iter().map(|c| c.0)).collect()
    }

    /// Those items as they stand in `e`.
    pub(super) fn items(&self, e: &Enclosure) -> Vec<PanelItem> {
        let ids: BTreeSet<u64> = self.ids().into_iter().collect();
        e.items.iter().filter(|i| ids.contains(&i.id)).cloned().collect()
    }

    /// Puts the items `raw` mm from where they were taken, on the grid, or with the handle on
    /// the mounting point that catches it. The pair itself is made by [`Self::finish`].
    pub(super) fn place(&mut self, e: &mut Enclosure, parts: &[Part], raw: (f32, f32), scale: f32) {
        // What the item was over on the way leaves nothing behind.
        if let Some(from) = &self.taken {
            if let Some(it) = e.items.iter_mut().find(|i| i.id == from.id) {
                it.z = from.z;
                it.mounted_on = from.mounted_on;
                it.mounting_explicit = from.mounting_explicit;
                it.seated_on_rail = from.seated_on_rail;
                it.rail_vertical = from.rail_vertical;
                it.pair = from.pair.clone();
            }
        }
        let put = |e: &mut Enclosure, dx: f32, dy: f32| {
            for (id, x0, y0) in &self.originals {
                if let Some(it) = e.items.iter_mut().find(|i| i.id == *id) {
                    it.x = x0 + dx;
                    it.y = y0 + dy;
                }
            }
        };
        let origin = self.held.as_ref().and_then(|(id, _)| self.originals.iter().find(|o| o.0 == *id)).map_or((0.0, 0.0), |o| (o.1, o.2));
        let mut aimed = self.held.as_ref().and_then(|(id, handle)| {
            let item = PanelItem { x: origin.0 + raw.0, y: origin.1 + raw.1, ..e.item(*id)?.clone() };
            Some(aim(e, parts, &item, handle, None, scale, &self.ids()))
        });
        let (dx, dy) = (panel::snap(raw.0), panel::snap(raw.1));
        put(e, dx, dy);
        snap_moved(e, &self.originals.iter().map(|o| o.0).collect::<Vec<u64>>());
        if let (Some(a), Some((id, _))) = (&mut aimed, &self.held) {
            a.caught = a.caught.take().filter(|c| e.item(*id).is_none_or(|it| !flush_first(it, origin.0 + raw.0, origin.0 + dx, c)));
            if let Some(c) = &a.caught {
                put(e, c.place[0] - origin.0, c.place[1] - origin.1);
            }
        }
        for (id, on, from) in &self.carried {
            let Some(on) = e.item(*on).map(|s| [s.x, s.y, s.z + s.d]) else { continue };
            if let Some(it) = e.items.iter_mut().find(|i| i.id == *id) {
                [it.x, it.y, it.z] = [0, 1, 2].map(|k| on[k] + from[k]);
            }
        }
        self.aim = aimed;
    }

    /// Ends the move: the item is mounted on the point that caught it.
    pub(super) fn finish(&self, e: &mut Enclosure, parts: &[Part]) -> Result<(), String> {
        let caught = self.aim.as_ref().and_then(|a| Some((a.handle.as_str(), a.caught.as_ref()?)));
        if let (Some(from), None) = (&self.taken, caught) {
            pairs::leave_support(e, parts, from.id, from.center());
        }
        let changed = self.resize.as_ref().map_or_else(|| self.ids(), |r| vec![r.id]);
        panel::capture_anchors(e, &changed);
        pairs::release_moved(e, &changed, parts);
        match (&self.held, caught) {
            (Some((id, _)), Some((handle, c))) => pairs::mount(e, parts, *id, Some(c.support), handle, &c.receiver, None),
            _ => Ok(()),
        }
    }
}

/// Where the ray from `eye` through `to` (points of the enclosure) meets the plane `z` mm in
/// front of a face: x and y on the face. `None` behind the eye and for a face seen edge-on.
pub(super) fn ray_on_face(e: &Enclosure, face: Face, eye: V3, to: V3, z: f32) -> Option<P> {
    let from = panel::point_on_face(e, face, eye);
    let dir = norm(sub(panel::point_on_face(e, face, to), from));
    let t = (z - from[2]) / dir[2];
    (dir[2].abs() > 0.05 && t > 0.0).then(|| p(from[0] + dir[0] * t, from[1] + dir[1] * t))
}

/// The enclosure whose items are dragged and placed in the 3D view, as it is seen there.
pub(super) struct Seen3d<'a> {
    pub pose: SitePose,
    pub eye: V3,
    /// Points on the screen per mm at a depth of 1 mm.
    pub f: f32,
    pub forward: V3,
    /// The point of the view a pointer is over, at some depth.
    pub through: &'a dyn Fn(Pos2) -> V3,
    pub screen: &'a dyn Fn(V3) -> Option<(Pos2, f32)>,
}

impl Seen3d<'_> {
    fn local(&self, e: &Enclosure, v: V3) -> V3 {
        let l = self.pose.local(v);
        [l[0], e.height - l[1], l[2]]
    }

    fn view(&self, e: &Enclosure, face: Face, v: V3) -> Option<(Pos2, f32)> {
        let q = panel::face_point(e, face, v);
        (self.screen)(self.pose.apply([q[0], e.height - q[1], q[2]]))
    }

    /// Where the pointer is on the plane `z` mm in front of a face.
    fn on(&self, e: &Enclosure, face: Face, ptr: Pos2, z: f32) -> Option<P> {
        ray_on_face(e, face, self.local(e, self.eye), self.local(e, (self.through)(ptr)), z)
    }

    /// Points on the screen per mm at a place of a face.
    fn scale(&self, e: &Enclosure, face: Face, q: P, z: f32) -> f32 {
        self.view(e, face, [q.x, q.y, z]).map_or(1.0, |(_, depth)| self.f / depth)
    }

    /// The face the pointer is over and where: `first` where that is among those there, else
    /// the nearest one seen from its front.
    fn face_at(&self, e: &Enclosure, ptr: Pos2, first: Face, usable: &dyn Fn(Face) -> bool) -> Option<Face> {
        let eye = self.local(e, self.eye);
        let mut best: Option<(f32, Face)> = None;
        for face in types::mounting_faces(e).into_iter().filter(|&f| f != Face::RoofTop && usable(f)) {
            // The door is seen from the outside: its frame points into the enclosure.
            let front = panel::point_on_face(e, face, eye)[2] > 0.0;
            let Some(q) = self.on(e, face, ptr, 0.0).filter(|_| front != (face == Face::Door)) else { continue };
            let Some((_, depth)) = self.view(e, face, [q.x, q.y, 0.0]).filter(|_| panel::mounting_area(e, face).contains(q)) else { continue };
            if face == first {
                return Some(face);
            }
            if best.is_none_or(|b| depth < b.0) {
                best = Some((depth, face));
            }
        }
        best.map(|b| b.1)
    }
}

/// Marks the mounting points in reach, the one that catches larger, and the handle at `at`.
fn draw(painter: &egui::Painter, aim: &Aim, at: V3, screen: &dyn Fn(V3) -> Option<Pos2>) {
    let square = |q: Pos2, r: f32, color: Color32| painter.rect(Rect::from_center_size(q, egui::Vec2::splat(2.0 * r)), 1.0, color, Stroke::new(1.0, Color32::WHITE), egui::StrokeKind::Outside);
    for q in aim.points.iter().filter_map(|&q| screen(q)) {
        square(q, 3.0, POINT_COLOR);
    }
    let at = aim.caught.as_ref().map_or(at, |c| c.at);
    if let Some(q) = screen(at) {
        if aim.caught.is_some() {
            square(q, 6.0, POINT_COLOR);
        }
        square(q, 3.5, HANDLE_COLOR);
    }
}

/// Where the handle of an item is, as in [`pairs::MountPoint`].
fn handle_at(item: &PanelItem, parts: &[Part], key: &str) -> Option<V3> {
    pairs::handles(item, item.rail_vertical, parts).into_iter().find(|h| h.key == key).map(|h| h.at)
}

impl PanelUi {
    /// The handle the item is moved or placed by: the one chosen last where it has that one,
    /// else the middle of its left edge. `None` for an item without handles (a cutout).
    pub(super) fn handle_of(&self, item: &PanelItem, parts: &[Part]) -> Option<String> {
        let keys = keys(item, parts);
        let default = if item.kind == ItemKind::Device { pairs::START } else { "left" };
        self.handle.iter().map(String::as_str).chain([default]).find(|k| keys.iter().any(|x| x == k)).map(str::to_string)
    }

    /// The item `id` with the handle a drag takes it by: the one of its pair first.
    pub(super) fn held(&self, e: &Enclosure, parts: &[Part], id: u64) -> Option<(u64, String)> {
        let item = e.item(id)?;
        let handle = if item.pair.is_empty() { self.handle_of(item, parts)? } else { item.pair.handle.clone() };
        Some((id, handle))
    }

    fn handle_key(&self, ui: &egui::Ui, resp: &egui::Response) -> bool {
        let sc = crate::shortcuts::get(ui.ctx());
        (self.keys_active || resp.hovered()) && !ui.ctx().egui_wants_keyboard_input() && ui.input(|i| sc.action_pressed(i, Action::NextHandle))
    }

    /// The key for the next handle while an item is dragged. True when it was changed.
    pub(super) fn turn_held(&mut self, ui: &egui::Ui, resp: &egui::Response, e: &Enclosure, parts: &[Part], three_d: bool) -> bool {
        let pressed = self.handle_key(ui, resp);
        let drag = if three_d { self.drag_3d.as_mut().map(|d| &mut d.drag) } else { self.drag.as_mut() };
        let Some((item, held)) = drag.filter(|_| pressed).and_then(|d| d.held.as_mut()).and_then(|(id, held)| Some((e.item(*id)?, held))) else { return false };
        *held = next_key(item, parts, held);
        self.handle = Some(held.clone());
        true
    }

    /// The device or accessory of the tool hanging on the pointer at `q` on a face. `None` with
    /// another tool, and in a room for what goes to a mounting height or on the floor.
    pub(super) fn hang(&self, prj: &Project, db: &PartsDb, ei: usize, face: Face, q: P, scale: f32) -> Option<Hung> {
        let e = &prj.layout.enclosures[ei];
        let (room, zero) = (e.is_room(), p(0.0, 0.0));
        let item = match &self.tool {
            Tool::PlaceDevice(tag) if !room || face != Face::Bottom => self.with_pattern(prj, panel::device_preview(prj, e, tag, zero, face)),
            Tool::Accessory(part) if !room => {
                let mut it = panel::accessory(prj, part, face, zero);
                // One of the parts management comes into the project when it is placed.
                if !prj.parts.iter().any(|x| x.number == *part) {
                    [it.w, it.h, it.d] = db.get(part).and_then(|x| x.size()).unwrap_or([it.w, it.h, it.d]);
                }
                self.with_pattern(prj, it)
            }
            _ => return None,
        };
        let mut item = PanelItem { x: 0.0, y: 0.0, z: if item.kind == ItemKind::Device { 0.0 } else { item.z }, mounted_on: 0, seated_on_rail: false, rail_vertical: false, ..item };
        let handle = self.handle_of(&item, &prj.parts)?;
        let h = handle_at(&item, &prj.parts, &handle)?;
        let at = q - p(h[0], h[1]);
        (item.x, item.y) = (at.x, at.y);
        let mut aim = aim(e, &prj.parts, &item, &handle, Some(q), scale, &[]);
        let grid = p(panel::snap(at.x), panel::snap(at.y));
        let snapped = match &self.tool {
            Tool::PlaceDevice(tag) => self.with_pattern(prj, panel::device_preview(prj, e, tag, at, face)),
            _ => PanelItem { x: grid.x, y: grid.y, ..item.clone() },
        };
        aim.caught = aim.caught.filter(|c| !flush_first(&snapped, at.x, grid.x, c));
        let item = match &aim.caught {
            Some(c) => PanelItem { x: c.place[0], y: c.place[1], z: c.place[2], ..item },
            None => snapped,
        };
        let options = self.options_here();
        let changed = options.centred || options.offset != P::default() || !options.clearances.is_empty() || (item.kind != ItemKind::Device && options.count > 1);
        let options = changed.then(|| {
            // On the point that caught it, the options go on from there.
            let mut from = item.clone();
            if let Some(s) = aim.caught.as_ref().and_then(|c| e.item(c.support)) {
                if s.kind == ItemKind::Rail {
                    from.seat_on(s);
                } else {
                    (from.mounted_on, from.mounting_explicit) = (s.id, true);
                }
            }
            placing::placed(prj, e, from, options)
        });
        Some(Hung { at, item, options, aim })
    }

    /// [`Self::hang`], after the key for the next handle.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn hang_on(&mut self, ui: &egui::Ui, resp: &egui::Response, prj: &Project, db: &PartsDb, ei: usize, face: Face, q: P, scale: f32) -> Option<Hung> {
        let hung = self.hang(prj, db, ei, face, q, scale)?;
        if !self.handle_key(ui, resp) {
            return Some(hung);
        }
        self.handle = Some(next_key(&hung.item, &prj.parts, &hung.aim.handle));
        self.hang(prj, db, ei, face, q, scale)
    }

    /// Mounts the item just placed on the point that caught it. One that went elsewhere (an
    /// accessory into its opening) stays there, and so does a panel with rails of its own.
    pub(super) fn mount_placed(&mut self, prj: &mut Project, ei: usize, id: u64, hung: &Hung) {
        let Some(c) = &hung.aim.caught else { return };
        let e = &mut prj.layout.enclosures[ei];
        let there = |it: &PanelItem| it.kind == ItemKind::Device || it.kind == ItemKind::Accessory && (it.x, it.y) == (panel::snap(hung.at.x), panel::snap(hung.at.y));
        if e.item(id).is_some_and(there) {
            if let Err(msg) = pairs::mount(e, &prj.parts, id, Some(c.support), &hung.aim.handle, &c.receiver, None) {
                self.status = msg;
            }
        }
    }

    /// Places the device of the tool with its top left corner at `at` on a face, or on the
    /// point that caught it, and goes on with the next one.
    pub(super) fn place_device(&mut self, prj: &mut Project, ei: usize, tag: &str, at: P, face: Face, hung: Option<&Hung>) {
        let id = if let Some(items) = hung.and_then(|h| h.options.clone()) {
            openecraft_core::part_macros::place_devices(prj, ei, items).0.first().copied()
        } else {
            let id = panel::place_device_on(prj, ei, tag, at, face);
            if let Some(id) = id {
                self.fit_placed(prj, ei, id);
                if let Some(hung) = hung {
                    self.mount_placed(prj, ei, id, hung);
                }
                openecraft_core::part_macros::place_panel_items(prj, ei, id);
            }
            id
        };
        if let Some(id) = id {
            self.select_item(id);
            let e = &prj.layout.enclosures[ei];
            if e.item(id).is_some_and(|it| !panel::mount_ok(prj, e, it)) {
                self.status = if self.in_room && face == Face::Bottom {
                    tr_fmt!("{} does not stand on the floor: choose a part marked for floor mounting", tag)
                } else {
                    tr_fmt!("{} is not made for wall mounting: place it on a mounting rail", tag)
                };
            }
        }
        // Continue with the next unplaced device.
        let next = panel::devices_to_place(prj).into_iter().next();
        self.set_tool(next.map(|d| Tool::PlaceDevice(d.tag)).unwrap_or(Tool::Select));
    }

    /// The handle and what it is on, for the status bar.
    fn aim_text(&self, ctx: &egui::Context, e: &Enclosure, face: Face, aim: &Aim) -> String {
        match &aim.caught {
            Some(c) => tr_fmt!("{} on {}: {}", handle_title(&aim.handle), support_title(e, face, c.support), point_title(&c.receiver)),
            None => tr_fmt!("Handle: {} · {}: next handle", handle_title(&aim.handle), crate::shortcuts::get(ctx).text(Action::NextHandle.id())),
        }
    }

    /// Marks in the front view what the item dragged or `hung` on the pointer is near to; the
    /// text for the status bar.
    pub(super) fn draw_aim_2d(&self, painter: &egui::Painter, prj: &Project, ei: usize, hung: Option<&Hung>, to_screen: &dyn Fn(P) -> Pos2) -> Option<String> {
        let e = &prj.layout.enclosures[ei];
        let dragged = || {
            let drag = self.drag.as_ref()?;
            Some((e.item(drag.held.as_ref()?.0)?, drag.aim.as_ref()?))
        };
        let (item, aim) = hung.map(|h| (&h.item, &h.aim)).or_else(dragged)?;
        draw(painter, aim, handle_at(item, &prj.parts, &aim.handle)?, &|q| Some(to_screen(p(q[0], q[1]))));
        Some(self.aim_text(painter.ctx(), e, self.face, aim))
    }

    /// Whether what is on a face is drawn where it is: not on an open door or a frame swung out.
    pub(super) fn in_place_3d(&self, e: &Enclosure, face: Face) -> bool {
        match face {
            Face::Door => self.door_angle.abs() < 1e-3,
            f => self.frame_angle.abs() < 1e-3 || panel::plane_of(e, f).is_none_or(|pl| pl.kind != PlaneKind::SwingFrame),
        }
    }

    /// Takes the selected item under `ptr` (`hit`: the item there and its depth) in the 3D view.
    pub(super) fn start_drag_3d(&mut self, prj: &Project, ei: usize, seen: &Seen3d, hit: Option<((usize, u64), f32)>, ptr: Pos2) {
        let e = &prj.layout.enclosures[ei];
        let Some((item, depth)) = hit.filter(|((k, id), _)| *k == ei && self.selection.contains(id)).and_then(|((_, id), z)| Some((e.item(id)?, z))) else { return };
        if self.tool != Tool::Select || !self.in_place_3d(e, item.face) {
            return;
        }
        // The point of the item under the pointer.
        let far = (seen.through)(ptr);
        let step = sub(far, seen.eye);
        let along = depth / openecraft_core::parts::vec3::dot(step, seen.forward);
        let on = [0, 1, 2].map(|k| seen.eye[k] + step[k] * along);
        let z = panel::point_on_face(e, item.face, seen.local(e, on))[2];
        let Some(start) = seen.on(e, item.face, ptr, z) else { return };
        // Items on another face than the one taken stay.
        let ids: BTreeSet<u64> = self.selection.iter().copied().filter(|id| e.item(*id).is_some_and(|i| i.face == item.face)).collect();
        let held = if self.selection.len() == 1 { self.held(e, &prj.parts, item.id) } else { None };
        self.links.take();
        self.drag_3d = Some(Drag3d { drag: MoveDrag { before: manual::Before::of(prj, ei), ..MoveDrag::of_items(e, start, &with_rail_devices(e, ids), held) }, z });
    }

    /// The item dragged in the 3D view: shown see-through where it goes, written when the
    /// button is released. The text for the status bar.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn drag_in_3d(&mut self, ui: &egui::Ui, resp: &egui::Response, painter: &egui::Painter, prj: &mut CopyOnWrite<'_>, an: &Analysis, ei: usize, seen: &Seen3d) -> Option<String> {
        self.drag_3d.as_ref()?;
        self.turn_held(ui, resp, &prj.layout.enclosures[ei], &prj.parts, true);
        let mut d = self.drag_3d.take()?;
        let ptr = ui.input(|i| i.pointer.hover_pos()).or_else(|| resp.interact_pointer_pos());
        let e = &prj.layout.enclosures[ei];
        let face = d.drag.originals.first().and_then(|o| e.item(o.0))?.face;
        let to = ptr.and_then(|q| seen.on(e, face, q, d.z));
        let down = ui.input(|i| i.pointer.button_down(PointerButton::Primary));
        let Some(q) = to else {
            // Beside the plane of the face: released there nothing is moved.
            self.drag_3d = down.then_some(d);
            return None;
        };
        let raw = (q.x - d.drag.start.x, q.y - d.drag.start.y);
        let scale = seen.scale(e, face, q, d.z);
        if !down {
            let project = prj.write();
            let e = &mut project.layout.enclosures[ei];
            d.drag.place(e, &project.parts, raw, scale);
            ui.ctx().request_repaint();
            let failed = d.drag.finish(e, &project.parts).err();
            go_along(prj, an, &d.drag);
            return failed;
        }
        let mut there = e.clone();
        d.drag.place(&mut there, &prj.parts, raw, scale);
        let aim = d.drag.aim.clone();
        // What cannot be mounted there after all is told when it is dropped.
        let _ = d.drag.finish(&mut there, &prj.parts);
        for item in d.drag.ids().into_iter().filter_map(|id| there.item(id)) {
            draw_ghost(painter, prj, ei, item, &seen.pose, seen.screen);
        }
        if self.show_links {
            self.draw_links_3d(painter, prj, an, ei, &there, &d.drag.items(&there), seen);
        }
        let text = aim.zip(d.drag.held.as_ref().and_then(|(id, _)| there.item(*id))).and_then(|(aim, item)| {
            draw(painter, &aim, handle_at(item, &prj.parts, &aim.handle)?, &|q| seen.view(e, face, q).map(|s| s.0));
            Some(self.aim_text(ui.ctx(), e, face, &aim))
        });
        self.drag_3d = Some(d);
        text
    }

    /// The tool that places a device, in the 3D view of a cabinet: on the face shown in the
    /// front view where the pointer is over that, else on the one it is over. The text for the
    /// status bar.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn place_in_3d(&mut self, ui: &egui::Ui, resp: &egui::Response, painter: &egui::Painter, prj: &mut CopyOnWrite<'_>, an: &Analysis, ei: usize, seen: &Seen3d, clicked: bool) -> Option<String> {
        let Tool::PlaceDevice(tag) = self.tool.clone() else { return None };
        let ptr = resp.hover_pos().or_else(|| resp.interact_pointer_pos())?;
        let e = &prj.layout.enclosures[ei];
        let face = seen.face_at(e, ptr, self.face, &|f| self.in_place_3d(e, f))?;
        let q = seen.on(e, face, ptr, 0.0)?;
        let scale = seen.scale(e, face, q, 0.0);
        let no_parts = PartsDb::default();
        let mut hung = self.hang_on(ui, resp, prj, &no_parts, ei, face, q, scale)?;
        // The point it is near to lies in front of the face: seen at an angle the pointer is
        // elsewhere there.
        if let Some(q) = hung.aim.points.first().and_then(|near| seen.on(e, face, ptr, near[2])) {
            hung = self.hang(prj, &no_parts, ei, face, q, scale)?;
        }
        if clicked {
            self.place_device(prj.write(), ei, &tag, hung.at, face, Some(&hung));
            ui.ctx().request_repaint();
            return None;
        }
        for it in hung.items() {
            draw_ghost(painter, prj, ei, it, &seen.pose, seen.screen);
        }
        self.draw_links_3d(painter, prj, an, ei, e, hung.items(), seen);
        draw(painter, &hung.aim, handle_at(&hung.item, &prj.parts, &hung.aim.handle)?, &|q| seen.view(e, face, q).map(|s| s.0));
        Some(format!("{tag} · {} · {}", e.face_title(face), self.aim_text(ui.ctx(), e, face, &hung.aim)))
    }

    /// The rows of the item's handle and mounting point in its properties; what the user asked
    /// for, to be done after the other properties are written ([`Self::pair_asked`]).
    pub(super) fn pair_rows(&mut self, ui: &mut egui::Ui, e: &Enclosure, parts: &[Part], item: &PanelItem) -> Option<PairAsk> {
        let paired = !item.pair.is_empty();
        let handle = if paired { item.pair.handle.clone() } else { self.handle_of(item, parts)? };
        let mut ask = None;
        ui.label(tr("Handle"));
        egui::ComboBox::from_id_salt("pairhandle").selected_text(handle_title(&handle)).show_ui(ui, |ui| {
            for key in keys(item, parts) {
                if ui.selectable_label(key == handle, handle_title(&key)).clicked() && key != handle {
                    let on = Some((item.mounted_on, item.pair.receiver.clone())).filter(|(_, r)| pairs::kind_of(&key).zip(pairs::kind_of(r)).is_some_and(|(h, r)| h.fits(r)));
                    if paired {
                        ask = Some(PairAsk { handle: key.clone(), on });
                    }
                    self.handle = Some(key);
                }
            }
        })
        .response
        .on_hover_text(tr("The point the item is held by when it is moved or mounted"));
        ui.end_row();
        ui.label(tr("Mounting point"));
        let shown = if paired { format!("{}: {}", support_title(e, item.face, item.mounted_on), point_title(&item.pair.receiver)) } else { tr("None").to_string() };
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("pairpoint").selected_text(shown).show_ui(ui, |ui| {
                if ui.selectable_label(!paired, tr("None")).clicked() && paired {
                    ask = Some(PairAsk { handle: handle.clone(), on: None });
                }
                for (support, key) in offered(e, parts, item, &handle) {
                    let on = paired && (support, key.as_str()) == (item.mounted_on, item.pair.receiver.as_str());
                    // Also the one it has: mounted again it is back on it.
                    if ui.selectable_label(on, format!("{}: {}", support_title(e, item.face, support), point_title(&key))).clicked() {
                        ask = Some(PairAsk { handle: handle.clone(), on: Some((support, key)) });
                    }
                }
            })
            .response
            .on_hover_text(tr("The point the handle is on; choosing one moves the item there"));
            if pairs::holds(e, item, parts) == Some(false) {
                ui.colored_label(crate::style::warning(), tr("not on it any more")).on_hover_text(tr("The item or its support was changed: choose the point again to put the item back on it"));
            }
        });
        ui.end_row();
        ask
    }

    /// Does what [`Self::pair_rows`] gave.
    pub(super) fn pair_asked(&mut self, prj: &mut Project, ei: usize, id: u64, ask: PairAsk) {
        let e = &mut prj.layout.enclosures[ei];
        match ask.on {
            Some((support, receiver)) => {
                if let Err(msg) = pairs::mount(e, &prj.parts, id, Some(support), &ask.handle, &receiver, None) {
                    self.status = msg;
                }
            }
            None => {
                if let Some(it) = e.items.iter_mut().find(|i| i.id == id) {
                    it.pair = MountPair::default();
                }
            }
        }
    }
}

/// The points the properties offer for the handle of an item: of what it is mounted on, of its
/// face and of the nearest rail.
fn offered(e: &Enclosure, parts: &[Part], item: &PanelItem, handle: &str) -> Vec<(u64, String)> {
    let Some(held) = pairs::kind_of(handle) else { return Vec::new() };
    let rail = if held == PointKind::Rail { pairs::nearest_rail(e, item) } else { None };
    let mut supports: Vec<&PanelItem> = panel::support(e, item).into_iter().chain(rail.and_then(|r| e.item(r))).collect();
    supports.dedup_by_key(|s| s.id);
    let mut out = Vec::new();
    for s in supports {
        out.extend(pairs::receivers(s, parts).into_iter().filter(|r| pairs::kind_of(&r.key).is_some_and(|on| held.fits(on) && types::carries(s, on, item))).map(|r| (s.id, r.key.into_owned())));
    }
    if held != PointKind::Rail {
        out.extend(pairs::face_points(e, item.face).into_iter().map(|r| (0, r.key.into_owned())));
    }
    out
}

/// The items with the devices on the rails among them: those move with their rail. One on a
/// point of the face behind a rail is not on that.
pub(super) fn with_rail_devices(e: &Enclosure, mut ids: BTreeSet<u64>) -> BTreeSet<u64> {
    let rails: Vec<&PanelItem> = e.items.iter().filter(|i| i.kind == ItemKind::Rail && ids.contains(&i.id)).collect();
    for rail in rails {
        ids.extend(e.items.iter().filter(|i| i.seated_on(rail) && !pairs::on_face_point(i)).map(|i| i.id));
    }
    ids
}

#[cfg(test)]
mod tests;
