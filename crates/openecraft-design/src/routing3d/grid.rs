//! The space of a line-up (or a room, see `super::room`) as a grid of cubic cells, and
//! the obstacle-aware shortest way through it (A* with turn costs). Cells are free
//! inside the enclosures (in front of the mounting plate, behind the door), blocked by
//! the walls, by devices, rails, busbars and accessories (with a clearance) and by
//! keep-out reservations. Cable ducts and routing paths are channels: the way through
//! them is cheaper than through free air, through a preferred one cheaper still. A closed
//! duct blocks the way of every new route. A path with a set length counts with that length
//! ([`Space::set_lengths`]); a cable too thick for a duct keeps out of it,
//! one that fits enters and leaves the ducts of a cabinet through the slots of their
//! walls (never through their base or cover) and keeps off their walls outside them.
//! A stretch of a duct it would fill above the fill limit costs more.
//! The room around every cell is measured from what blocks the space (its boxes and
//! walls themselves, not the cells they block): a route keeps half its thickness from
//! all of it but the items at its ends (near its ends the clearance round the items
//! does not count, the items do). It turns only where its bend, rounded with the bend
//! radius, keeps clear too. A route leaves each of its ends straight on, as far as its
//! bend radius and what does not bend at the end (the ferrule or terminal of a wire,
//! [`Request::straight`]; through the box of its own device where the connection point
//! lies inside it), and between two of its bends it runs straight for two radii (the arcs
//! of both fit between them); a lane change with an S-bend is free of that. Where there
//! is no way like that, there is no route.
//! Routes keep apart from the ones routed before them by their thicknesses: none runs
//! inside another in free air (in a duct or routing path they lie side by side, but
//! where they come up to their ends), and none crosses the straight way out of an end
//! of another that is still to be searched. A route keeps apart from itself too: its
//! way never comes back across or alongside itself closer than it is thick
//! ([`meets_itself`]). Walls between bayed enclosures are crossed at cable passages
//! only.
//! Where an enclosure has no cable duct to lay them in ([`Space::mark_loose`]), thin
//! wires and cables are tied into bundles instead of keeping apart: a route runs
//! through the cells of the ones laid before it, along them ([`Space::joins`]: with
//! the room of the whole bundle around it), which costs little more than a cable duct,
//! and joins and leaves them along them, never through them ([`Space::through`]); in a
//! cabinet a way along its back and its sides costs less than one through the air in
//! front of the devices.

use crate::panel::EnclosureExt;
use super::{Class, PathKind, ReserveMode, RouteKind, RoutingRules};
use crate::model::Project;
use crate::panel::{self, Enclosure, ItemKind, PanelItem, PLATE_Z};
use crate::parts::vec3::{add, dist, dot, norm, path_length, scale, segment_in_box, sub, V3};
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// How far (mm) a route may reach into the walls of a cable duct at most.
pub(super) const INTO_WALL: f32 = 0.3;
/// Cell blocked by a wall, the outside or a keep-out reservation.
const WALL: u8 = 2;
/// Cell blocked by an item (see `owner`): its clearance around it.
const ITEM: u8 = 1;
/// Cell blocked by the item itself (see `owner`).
const BODY: u8 = 3;
/// Cell in a closed cable duct: only a frozen route stays in it ([`Space::still_free`]).
const CLOSED: u8 = 4;
/// Cost factor of a channel that is already full.
const FULL: f32 = 10.0;
/// Upper limit of cells; a larger line-up gets coarser cells.
const MAX_CELLS: usize = 1_500_000;
/// Cost factor of a horizontal step in the open space of a room (see
/// [`Space::mark_open`]).
const OPEN: f32 = 10.0;
/// How far (mm, at least [`ROOM_CELLS`] cells) the room around the cells is measured
/// (see [`Space::measure`]): farther from everything a cell has room for anything.
const ROOM_CAP: f32 = 300.0;
const ROOM_CELLS: f32 = 8.0;
/// Most cells whose costs to the goal a search keeps for searching again.
const KEEP_COSTS: usize = 400_000;
/// Cells looked at along the way out of an end for the cell the route leaves it in.
const LEAD_CELLS: usize = 4;
/// How far a route may lean (aside per length) from the direction it leaves an end in,
/// on its way from the end point onto the line of cells it runs along from there.
pub const LEAN: f32 = 0.3;
/// What a step across another route costs where a route may cross one, in cells.
const CROSSING: f32 = 4.0;
/// Chords a bend is checked with where a way is held apart from itself
/// ([`meets_itself`]).
const BEND_CHORDS: usize = 3;
/// What a step along the routes of a bundle costs a route that is tied to them
/// ([`Space::joins`]), and one along the back or a side of a cabinet without cable
/// ducts ([`Space::mark_loose`]): this share of what a step through free air costs
/// more than one through a cable duct (along a bundle at the back: both shares of it).
const TIED: f32 = 0.3;
const AT_WALL: f32 = 0.2;
/// How thick a bundle of routes tied together gets at most ([`Space::joins`]): half of
/// it this many cells, so that bundles in cells that only meet at a corner keep apart.
const BUNDLE: f32 = 0.68;
/// How thick a wire or cable is at most (in cells) to be tied to others
/// ([`Space::lay_strand`]): a thicker one is too stiff to come over to a lane of a
/// bundle within the stretches of its way, it is laid on a way of its own.
const TIED_THICKNESS: f32 = 0.25;

/// How thick (mm) a wire or cable is at most to be tied to others where the cells of
/// the routing are `cell` mm wide ([`TIED_THICKNESS`]).
pub fn tied_thickness(cell: f32) -> f32 {
    cell * TIED_THICKNESS
}

/// Half the room across a bundle of `n` routes, the thickest `d` mm thick: laid on
/// lanes side by side in a square a millimetre apart, as the 3D view lays them
/// ([`super::bundles::spread_ways`]), whichever way the square is turned.
pub fn bundle_half(n: usize, d: f32) -> f32 {
    if n <= 1 {
        return d / 2.0;
    }
    let cols = (n as f32).sqrt().ceil();
    let rows = (n as f32 / cols).ceil();
    let half = |lanes: f32| ((lanes - 1.0) * (d + 1.0) + d) / 2.0;
    half(cols).hypot(half(rows))
}

/// How far a route of bend radius `radius` runs along the direction it leaves an end
/// in to come onto a line `aside` mm beside it: an S-bend of two arcs of the radius
/// (two quarter turns where the line lies further aside than they reach).
pub fn onto_line(aside: f32, radius: f32) -> f32 {
    if aside >= 2.0 * radius {
        2.0 * radius
    } else {
        (aside * (4.0 * radius - aside)).max(0.0).sqrt()
    }
}
/// Edge (mm) of the coarse cells the solids are listed by ([`Space::point_clear`]), and
/// how far (mm) round a solid it is listed: the thickest route that is checked exactly.
const SOLID_CELL: f32 = 100.0;
const SOLID_REACH: f32 = 64.0;

/// How a cell can be passed: not at all, or freely (with half the thickness of room).
const NO: u8 = 0;
const FREE: u8 = 2;

/// The costs to the goal a search worked out (the cells known with their costs, the
/// highest), to search the same way again (the same channels full) without working
/// them out: to a goal nearby as well, less the cost from it to this one.
#[derive(Clone, Debug, PartialEq)]
pub struct GoalCosts {
    goal: usize,
    cells: Vec<(u32, f32)>,
    reach: f32,
}

/// A routing path in the grid and what runs through it.
#[derive(Clone, Debug, PartialEq)]
pub struct PathCells {
    pub enclosure: usize,
    pub id: u64,
    pub kind: PathKind,
    /// Allowed classes as bits; 0: all.
    pub classes: u8,
    /// Usable cross-section in mm² (without the reserve).
    pub capacity: f32,
    pub used: f32,
    pub items: usize,
    /// Not a routing path of the layout: the cable way of a 19-inch rack beside its
    /// mounting rails.
    pub implied: bool,
    /// A step along it counts half, once if its duct is preferred too.
    pub preferred: bool,
    /// Its set length as a multiple of the one drawn.
    pub stretch: f32,
    /// How far from its middle line its cells lie, and that line (none for a closed path).
    pub reach: f32,
    pub line: Vec<V3>,
}

impl PathCells {
    /// The request may use it as a channel.
    fn takes(&self, req: &Request) -> bool {
        self.kind.accepts(req.kind) && (self.classes == 0 || self.classes & req.class.bit() != 0) && (self.implied || !req.avoid.contains(&self.id))
    }
}

/// A stretch of a cable duct one cell long: the cross-section the fill limit allows in
/// it and what runs through it, mm².
#[derive(Clone, Copy, Debug, PartialEq)]
struct Section {
    duct: u64,
    capacity: f32,
    used: f32,
}

/// Where wires may cross from one enclosure into the next: the boundary `x` and the
/// opening's `y` and `z` ranges.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Crossing {
    x: f32,
    y: [f32; 2],
    z: [f32; 2],
}

/// What blocks the space, to measure the room around the cells: a box (an item with
/// its clearance, a keep-out, a wall, a cabinet standing in a room) with the item it is
/// (0 for none), or the walls, the ceiling and the floor of a room (its floor plan at
/// an origin, the room's height).
#[derive(Clone, Debug, PartialEq)]
enum Solid {
    Box { lo: V3, hi: V3, owner: u64 },
    Room { plan: Vec<[f32; 2]>, origin: V3, height: f32 },
}

/// A cable duct of a cabinet: its box, the axis it runs along, and the heights above
/// its base of the closed rim of its slotted walls and of their top (its cover lies on
/// them). A route outside it keeps off it, one enters and leaves it through its walls
/// between the rim and the top, never through its base or its cover.
#[derive(Clone, Debug, PartialEq)]
struct DuctBox {
    id: u64,
    lo: V3,
    hi: V3,
    axis: usize,
    /// The axis its base and its cover are across (z on the mounting plate; on a
    /// mounting plane the axis its side faces along), and whether its base is at the
    /// high end of the box along it (the duct opens towards the low end).
    depth: usize,
    down: bool,
    /// Heights above the bottom of the box: of the top of its base, of the rim of its
    /// walls and of the underside of its cover.
    base: f32,
    rim: f32,
    top: f32,
}

impl DuctBox {
    /// The point lies in the box, `by` inside of its faces.
    fn holds(&self, q: V3, by: f32) -> bool {
        (0..3).all(|k| q[k] >= self.lo[k] + by && q[k] <= self.hi[k] - by)
    }

    /// Height of a point above the bottom of the duct (the outside of its base).
    fn height(&self, q: V3) -> f32 {
        if self.down { self.hi[self.depth] - q[self.depth] } else { q[self.depth] - self.lo[self.depth] }
    }
}

/// An end of a request ([`Request::at`]) that is a control point the route passes
/// through, not an end of it: none of the allowances near an end apply there.
pub const PASSED: V3 = [f32::NAN; 3];

/// What is routed.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    pub kind: RouteKind,
    pub class: Class,
    /// Items the ends are at: their cells are passable and the room they take does not
    /// count, those of the items themselves only near the start and the end `at` (a
    /// route leaves a device, not runs through it).
    pub ignore: &'a [u64],
    pub at: [V3; 2],
    /// The direction the route leaves each end in (a unit vector along an axis; zero
    /// where it may leave any way): it runs straight out of the end, as far as half its
    /// bend radius where it can, before it bends.
    pub leave: [V3; 2],
    /// How far the route runs straight already before each end point (out of the
    /// nozzle of a device), mm.
    pub out: [f32; 2],
    /// How far it runs straight out of each end point before its bend there may begin
    /// (the ferrule or terminal of a wire, which does not bend), mm.
    pub straight: [f32; 2],
    /// Cross-section in mm² (capacity of the paths).
    pub area: f32,
    /// Extra cost of a turn (mm), from the bend radius.
    pub turn: f32,
    /// Half the outer diameter: the room the route keeps from what blocks the cells.
    pub half: f32,
    /// Cable ducts and routing paths a routing rule keeps the route out of, by id.
    pub avoid: &'a [u64],
}

/// The room of a route taken for now ([`Space::hold`]): the cells and what they held.
pub struct Held(Vec<(usize, f32, bool, u8, u64)>);

/// How many routes [`Space::route_in_way`] tries the way without.
const IN_WAY_TRIED: usize = 8;

/// A route laid in a space ([`Space::lay`]).
#[derive(Clone, Debug)]
pub struct Laid {
    pub label: String,
    pub points: Vec<V3>,
    pub diameter: f32,
    pub reach: f32,
    pub ends: [(V3, f32); 2],
    pub items: Vec<u64>,
    /// Later ones may be tied to it ([`Space::lay_strand`]).
    pub tied: bool,
}

/// The route in the way of another ([`Space::route_in_way`]).
#[derive(Clone, Debug, PartialEq)]
pub struct InWay {
    pub label: String,
    /// Where it is in the way, in layout coordinates.
    pub at: V3,
    /// There is a way without it alone; else it is the first of several.
    pub alone: bool,
}

/// What the routes laid in a space took of it, cell by cell ([`Space::swap_taken`]): `taken`, `taken_end`,
/// `taken_along`, `taken_item`, `strand`, `strand_n` and `strand_d`.
type Taken = (Vec<f32>, Vec<bool>, Vec<u8>, Vec<u64>, Vec<u8>, Vec<u8>, Vec<f32>);

/// Why a route finds no way ([`Space::why_none`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NoWay {
    /// The bend radius a way exists with, mm.
    pub radius: Option<f32>,
    /// The item that leaves too little room.
    pub item: Option<u64>,
    /// Where the way is narrowest, in layout coordinates.
    pub at: Option<V3>,
}

/// A way through the grid.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    /// Corner points in layout coordinates, from the start to the end point.
    pub points: Vec<V3>,
    pub cells: Vec<usize>,
    /// Length outside cable ducts and routing paths.
    pub free: f32,
}

/// Where a run ends and what its cells cost, `None` where it is blocked.
type RunEnd = Option<(usize, f32)>;

/// Where a search begins and ends: the cells from the one the route leaves its start
/// in to the one the search begins at (straight out of the start), the direction it
/// heads there (6: none), the cells from the one the search ends at to the one the
/// route arrives at its end in (straight into the end) and the direction it heads
/// along them (6: none).
struct Ends {
    lead_in: Vec<usize>,
    dir: usize,
    lead_out: Vec<usize>,
    arrive: usize,
}

pub struct Space {
    pub origin: V3,
    pub cell: f32,
    pub n: [usize; 3],
    /// The clearance the items were grown by ([`RoutingRules::clearance`]).
    clearance: f32,
    block: Vec<u8>,
    owner: Vec<u64>,
    /// Inner size (mm) of the cable duct a cell lies in, 0 for none.
    duct: Vec<f32>,
    /// The cable duct of a cabinet a cell lies in (index + 1 into `ducts`, 0 for none).
    duct_of: Vec<u16>,
    ducts: Vec<DuctBox>,
    /// The cells of preferred cable ducts.
    preferred: std::collections::HashSet<usize>,
    /// Room (mm) from the centre of each cell outside the cable ducts of the cabinets
    /// to the nearest of them (index + 1, 0 for none within reach); empty until
    /// [`Space::measure`].
    duct_room: Vec<(f32, u16)>,
    /// Stretch of a cable duct a cell lies in: index + 1 into `sections`, 0 for none.
    section: Vec<u32>,
    sections: Vec<Section>,
    /// What blocks the space, until [`Space::measure`].
    solids: Vec<Solid>,
    /// The boxes of `solids` (indices) within [`SOLID_REACH`] of each coarse cell of
    /// [`SOLID_CELL`] mm, for the room at points between the centres of the cells;
    /// filled by [`Space::measure`].
    solid_cells: HashMap<[i32; 3], Vec<u32>>,
    /// Room (mm) from the centre of each cell to the nearest solid, which item that is
    /// (index + 1 into `owners`, 0 for none) and the room to the nearest solid of
    /// another item; empty until [`Space::measure`]: room everywhere.
    room: Vec<f32>,
    room_owner: Vec<u32>,
    room_other: Vec<f32>,
    owners: Vec<u64>,
    /// How far the cables and tubes routed through the space reach into each cell: the
    /// largest half thickness less the distance from its middle line (see
    /// [`Space::take`]).
    taken: Vec<f32>,
    /// Every route that took the cell was near one of its own ends there: routes
    /// converge there with the routes to the same end ([`Space::apart`]).
    taken_end: Vec<bool>,
    /// The axes (a bit each) the routes that took the cell run along there.
    taken_along: Vec<u8>,
    /// The item at the end the routes that took the cell were near there (0: none,
    /// `u64::MAX`: more than one).
    taken_item: Vec<u64>,
    /// The cores of a cable part there from its end to their connection points
    /// ([`Space::take_cores`]): no route runs straight out of its end through them.
    fanned: Vec<bool>,
    /// The cell lies on the straight way out of an end of a route ([`Space::keep_ways_out`]):
    /// only routes near one of their own ends pass it.
    way_out: Vec<bool>,
    /// The axes (a bit each) the wires and cables laid freely through the middle of the
    /// cell run along ([`Space::lay_strand`]): later ones are tied to them there
    /// ([`Space::joins`]). How many they are, and how thick the thickest (mm).
    strand: Vec<u8>,
    strand_n: Vec<u8>,
    strand_d: Vec<f32>,
    /// The routes laid, in their order ([`Space::lay`]).
    laid: Vec<Laid>,
    /// Wires and cables run freely through the cell: its enclosure has no cable duct
    /// and no routing path to lay them in ([`Space::mark_loose`]); 2: at the back or
    /// at a side of the cabinet. Empty: nowhere.
    loose: Vec<u8>,
    /// Routing path of a cell: index + 1 into `paths`, 0 for none.
    path: Vec<u16>,
    /// Classes a reservation keeps the cell for (bits); 0: any.
    reserved: Vec<u8>,
    /// Classes routed through the cell.
    occ: Vec<u8>,
    /// Classes routed within the segregation distance.
    zone: Vec<u8>,
    pub paths: Vec<PathCells>,
    crossings: Vec<Crossing>,
    /// Enclosure of each cell column along x (index into the layout), `usize::MAX`
    /// outside.
    column: Vec<usize>,
    /// How far (in cells) each cell of a room lies from its surfaces, `open_cells` + 1
    /// at most (see [`Space::mark_open`]); empty in a line-up.
    open: Vec<u8>,
    open_cells: u32,
}

thread_local! {
    /// The arrays of the searches on this thread, kept from one search to the next
    /// until [`release_search`].
    static SEARCH: RefCell<Search> = RefCell::default();
}

/// Frees the arrays the searches on this thread kept.
pub fn release_search() {
    SEARCH.with_borrow_mut(|s| *s = Search::default());
}

/// The arrays of the search over all states (cell × direction) and, for the costs to
/// the goal, over all cells; they grow to the largest space searched. An entry belongs
/// to the current search only when its stamp is the search's.
#[derive(Default)]
struct Search {
    best: Vec<f32>,
    prev: Vec<u32>,
    /// The state each state's way last turned at (where the stretch it lies on begins;
    /// `u32::MAX`: on the way out of the start), kept with `prev`.
    corner: Vec<u32>,
    /// The states expanded (a bit each), for a search that does not take them up again.
    closed: Vec<u64>,
    stamp: Vec<u32>,
    /// Cost from the cell to the goal without turns, final where `settled`.
    to_goal: Vec<f32>,
    reached: Vec<u32>,
    settled: Vec<u32>,
    /// The run out of each cell in each direction (cell × 6): where it ends
    /// (`u32::MAX`: blocked) and what it costs, where `run_stamp` is the search's.
    runs: Vec<(u32, f32)>,
    run_stamp: Vec<u32>,
    /// What a step into each cell costs for the request along each axis, and how it
    /// can be passed ([`NO`]: not at all), where `pass_stamp` is the search's.
    pass: Vec<([f32; 3], u8)>,
    pass_stamp: Vec<u32>,
    /// Which turns at each cell are known (bit from × 6 + to) and which of them have
    /// room for their bend, where `turn_stamp` is the search's.
    turn_known: Vec<u64>,
    turn_ok: Vec<u64>,
    turn_stamp: Vec<u32>,
    /// Which lane changes (cell, direction come in, direction aside, cells aside) have
    /// room for their S-bend.
    jogs: HashMap<(u32, u8, u8, u8), bool>,
    run: u32,
}

/// The memos of a search: what the steps into the cells cost, the runs out of them and
/// the turns in them.
struct Memo<'a> {
    pass: &'a mut [([f32; 3], u8)],
    pass_stamp: &'a mut [u32],
    runs: &'a mut [(u32, f32)],
    run_stamp: &'a mut [u32],
    turn_known: &'a mut [u64],
    turn_ok: &'a mut [u64],
    turn_stamp: &'a mut [u32],
    jogs: &'a mut HashMap<(u32, u8, u8, u8), bool>,
    run: u32,
}

/// The way of a search to the state it goes on from ([`Space::way_to`]): its corner
/// points and the boxes round its stretches and bends that a way on from it may come
/// back to.
#[derive(Default)]
struct OwnWay {
    points: Vec<V3>,
    boxes: Vec<(V3, V3)>,
    known: bool,
}

impl Search {
    /// Starts a search over `cells` cells.
    fn start(&mut self, cells: usize) -> u32 {
        if self.reached.len() < cells {
            *self = Search {
                best: vec![f32::INFINITY; cells * 7],
                prev: vec![u32::MAX; cells * 7],
                corner: vec![u32::MAX; cells * 7],
                closed: vec![0; (cells * 7).div_ceil(64)],
                stamp: vec![0; cells * 7],
                to_goal: vec![f32::INFINITY; cells],
                reached: vec![0; cells],
                settled: vec![0; cells],
                runs: vec![(u32::MAX, 0.0); cells * 6],
                run_stamp: vec![0; cells * 6],
                pass: vec![([-1.0; 3], NO); cells],
                pass_stamp: vec![0; cells],
                turn_known: vec![0; cells],
                turn_ok: vec![0; cells],
                turn_stamp: vec![0; cells],
                jogs: HashMap::new(),
                run: 0,
            };
        }
        self.jogs.clear();
        self.run = self.run.wrapping_add(1);
        if self.run == 0 {
            for v in [&mut self.stamp, &mut self.reached, &mut self.settled, &mut self.run_stamp, &mut self.pass_stamp, &mut self.turn_stamp] {
                v.fill(0);
            }
            self.run = 1;
        }
        self.run
    }
}

impl Space {
    /// A grid over the box from `min` to `max` with every cell blocked, with cells of
    /// `cell` mm (coarser for large boxes); its columns belong to no enclosure.
    pub(super) fn empty(min: V3, max: V3, cell: f32) -> Space {
        let size = [0, 1, 2].map(|i| (max[i] - min[i]).max(1.0));
        let mut cell = cell.max(5.0);
        while size.iter().map(|s| (s / cell).ceil() as usize).product::<usize>() > MAX_CELLS {
            cell *= 1.25;
        }
        let n = size.map(|s| (s / cell).ceil().max(1.0) as usize);
        let total = n[0] * n[1] * n[2];
        Space {
            origin: min,
            cell,
            n,
            clearance: 0.0,
            block: vec![WALL; total],
            owner: vec![0; total],
            duct: vec![0.0; total],
            duct_of: vec![0; total],
            ducts: Vec::new(),
            preferred: Default::default(),
            duct_room: Vec::new(),
            solids: Vec::new(),
            solid_cells: HashMap::new(),
            section: vec![0; total],
            sections: Vec::new(),
            room: Vec::new(),
            room_owner: Vec::new(),
            room_other: Vec::new(),
            owners: Vec::new(),
            taken: vec![f32::NEG_INFINITY; total],
            taken_end: vec![true; total],
            taken_along: vec![0; total],
            taken_item: vec![0; total],
            fanned: vec![false; total],
            way_out: vec![false; total],
            laid: Vec::new(),
            strand: vec![0; total],
            strand_n: vec![0; total],
            strand_d: vec![0.0; total],
            loose: Vec::new(),
            path: vec![0; total],
            reserved: vec![0; total],
            occ: vec![0; total],
            zone: vec![0; total],
            paths: Vec::new(),
            crossings: Vec::new(),
            column: vec![usize::MAX; n[0]],
            open: Vec::new(),
            open_cells: 0,
        }
    }

    /// Measures how far (in cells) the free cells lie from the walls, the ceiling (the
    /// top of the grid) and the items standing or hanging in the room, up to `distance`:
    /// running through the room horizontally costs the more the farther from them (see
    /// [`Space::open_factor`]), so pipes and cables keep to the walls and the ceiling
    /// and drop straight to a device standing in the room.
    pub(super) fn mark_open(&mut self, distance: f32) {
        let k = ((distance / self.cell).ceil() as u32).clamp(1, 200);
        let total = self.block.len();
        let mut dist = vec![u32::MAX; total];
        let mut queue = std::collections::VecDeque::new();
        for (idx, d) in dist.iter_mut().enumerate() {
            if self.block[idx] != 0 || self.coords(idx)[1] == 0 {
                *d = 0;
                queue.push_back(idx);
            }
        }
        while let Some(idx) = queue.pop_front() {
            let d = dist[idx];
            if d >= k {
                continue;
            }
            for nd in 0..6 {
                let Some(ni) = self.step(idx, nd) else { continue };
                if dist[ni] == u32::MAX {
                    dist[ni] = d + 1;
                    queue.push_back(ni);
                }
            }
        }
        self.open = dist.into_iter().map(|d| d.min(k + 1) as u8).collect();
        self.open_cells = k;
    }

    /// The grid of a line-up (`pos`: [`panel::positions`]).
    pub fn build(prj: &Project, lineup: &[usize], pos: &[V3], rules: &RoutingRules) -> Space {
        let encs = &prj.layout.enclosures;
        let (mut min, mut max) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for &k in lineup {
            let e = &encs[k];
            let far = [pos[k][0] + e.width, pos[k][1] + e.height, pos[k][2] + e.depth];
            for i in 0..3 {
                min[i] = min[i].min(pos[k][i]);
                max[i] = max[i].max(far[i]);
            }
        }
        if lineup.is_empty() {
            (min, max) = ([0.0; 3], [1.0; 3]);
        }
        let mut s = Space::empty(min, max, rules.grid);
        s.clearance = rules.clearance.max(0.0);
        let (n, total, cell) = (s.n, s.block.len(), s.cell);
        for i in 0..n[0] {
            let x = s.origin[0] + (i as f32 + 0.5) * cell;
            s.column[i] = lineup.iter().copied().find(|&k| x >= pos[k][0] && x < pos[k][0] + encs[k].width).unwrap_or(usize::MAX);
        }
        // Inside the enclosures: in front of the mounting plate, behind the door.
        for idx in 0..total {
            let c = s.centre(idx);
            let k = s.column[s.coords(idx)[0]];
            if k == usize::MAX {
                continue;
            }
            let e = &encs[k];
            let l = [c[0] - pos[k][0], c[1] - pos[k][1], c[2] - pos[k][2]];
            let t = if e.is_assembly() {0.} else {e.wall()};
            let back=if e.no_implicit_plate {t} else {e.mounting_z().max(t)};
            if l[0] > t && l[0] < e.width - t && l[1] > t && l[1] < e.height - t && l[2] > back && l[2] < e.depth - t {
                s.block[idx] = 0;
            }
        }
        for &k in lineup {
            s.add_enclosure(&encs[k], k, pos[k], rules, prj.layout.duct_fill_limit, &item_parts(prj, &encs[k]));
            if panel::is_rack(&encs[k]) {
                s.add_rack_ways(&encs[k], k, pos[k]);
            }
            s.mark_loose(&encs[k], k, pos[k]);
        }
        let mut passages: Vec<panel::Passage> = Vec::new();
        for w in lineup.windows(2) {
            for x in panel::passages(&prj.layout, pos, w[0]) {
                let (y, z) = ([x.at[1] - x.half[0], x.at[1] + x.half[0]], [x.at[2] - x.half[1], x.at[2] + x.half[1]]);
                s.crossings.push(Crossing { x: x.at[0], y, z });
                passages.push(x);
            }
        }
        for &k in lineup {
            s.add_walls(&encs[k], pos[k], &passages);
        }
        s.measure();
        s
    }

    /// Adds what is in enclosure `k` (at `o`, enclosure coordinates + `o` = grid
    /// coordinates) to the free space: its items (those of `parts` as their parts,
    /// each a solid of its own: [`item_parts`]), reservations and routing paths.
    /// Cable ducts are channels on the mounting plate, the mounting planes and the walls
    /// of a cabinet, in a room on every face, filled up to `limit` percent of their inside. The sheets of
    /// the mounting planes and their stand-offs block the way; a cutout in a sheet is a
    /// way through it.
    pub(super) fn add_enclosure(&mut self, e: &Enclosure, k: usize, o: V3, rules: &RoutingRules, limit: f32, parts: &HashMap<u64, Vec<PanelItem>>) {
        let shift = |(a, b): (V3, V3), m: f32| ([a[0] + o[0] - m, a[1] + o[1] - m, a[2] + o[2] - m], [b[0] + o[0] + m, b[1] + o[1] + m, b[2] + o[2] + m]);
        for it in &e.items {
            let bx = shift(panel::item_box(e, it), 0.0);
            match it.kind {
                ItemKind::Device | ItemKind::Rail | ItemKind::Busbar | ItemKind::Accessory => {
                    let pieces: Vec<(u64, (V3, V3))> = match parts.get(&it.id) {
                        Some(subs) => subs.iter().enumerate().map(|(n, sub)| (super::part_id(it.id, n), panel::item_box(e, sub))).collect(),
                        None => vec![(it.id, panel::item_box(e, it))],
                    };
                    for (owner, piece) in pieces {
                        let (bx, around) = (shift(piece, 0.0), shift(piece, rules.clearance));
                        for idx in self.cells_in(self.widened(around)) {
                            if self.block[idx] == 0 {
                                self.block[idx] = ITEM;
                                self.owner[idx] = owner;
                            }
                        }
                        for idx in self.cells_in(bx) {
                            if self.block[idx] == ITEM && self.owner[idx] == owner {
                                self.block[idx] = BODY;
                            }
                        }
                        self.solids.push(Solid::Box { lo: around.0, hi: around.1, owner });
                    }
                }
                ItemKind::Duct if e.routes_in_ducts_of(it.face) && !it.closed => self.add_duct(e, it, bx, limit),
                _ => {}
            }
        }
        // The closed ducts where nothing else is: an open one that crosses them leads on.
        for it in e.items.iter().filter(|i| i.kind == ItemKind::Duct && i.closed && e.routes_in_ducts_of(i.face)) {
            self.add_duct(e, it, shift(panel::item_box(e, it), 0.0), limit);
        }
        for pl in &e.planes {
            for piece in panel::planes::sheet_pieces(e, pl) {
                self.block_box(shift(piece, 0.0));
            }
            for post in panel::standoff_boxes(e, pl) {
                self.block_box(shift(post, 0.0));
            }
        }
        for r in &e.reservations {
            let bx = shift((r.min, r.max), 0.0);
            match r.mode {
                ReserveMode::Keepout => self.block_box(bx),
                ReserveMode::For(class) => {
                    for idx in self.cells_in(bx) {
                        self.reserved[idx] |= class.bit();
                    }
                }
            }
        }
        for p in &e.paths {
            let pts: Vec<V3> = p.points.iter().map(|q| [q[0] + o[0], q[1] + o[1], q[2] + o[2]]).collect();
            if pts.len() < 2 {
                continue;
            }
            // At least the cells around the centre line.
            let r = (p.width / 2.0).max(self.cell * 0.75);
            let drawn = path_length(&p.points);
            let stretch = if p.length > 0.0 && drawn > 0.0 { p.length / drawn } else { 1.0 };
            self.paths.push(PathCells {
                enclosure: k,
                id: p.id,
                kind: p.kind,
                classes: p.classes.iter().fold(0, |m, c| m | c.bit()),
                capacity: p.capacity(),
                used: 0.0,
                items: 0,
                implied: false,
                preferred: p.preferred,
                stretch,
                reach: r,
                line: if p.closed { Vec::new() } else { pts.clone() },
            });
            // Listed, but no way.
            if p.closed {
                continue;
            }
            let mark = self.paths.len() as u16;
            for idx in self.cells_near(&pts, r) {
                if self.path[idx] == 0 {
                    self.path[idx] = mark;
                }
            }
        }
    }

    /// A cable duct of [`Space::add_enclosure`] with the box `bx`, filled up to `limit`
    /// percent of its inside.
    fn add_duct(&mut self, e: &Enclosure, it: &PanelItem, bx: (V3, V3), limit: f32) {
        // Its inside: across and as deep as it is, less its walls.
        let size = (it.w.min(it.h).min(it.d) - 4.0).max(1.0);
        let mut cells = self.cells_in(self.widened(bx));
        if it.closed {
            cells.retain(|&idx| self.block[idx] == 0 && self.duct[idx] == 0.0);
            cells.iter().for_each(|&idx| self.block[idx] = CLOSED);
        } else if it.preferred {
            self.preferred.extend(&cells);
        }
        cells.iter().for_each(|&idx| self.duct[idx] = size);
        // Its stretches along it, one cell long, for the fill limit (the cells
        // inside it, not those beside it that reach into it).
        let mut inner = self.cells_in(bx);
        if it.closed {
            inner.retain(|&idx| self.block[idx] == CLOSED);
        }
        // Along the duct: its longer side on its face.
        let frame = panel::face_frame(e, it.face);
        let across = |v: V3| (0..3).find(|&k| v[k].abs() > 0.5).unwrap_or(0);
        let axis = if e.is_room() { (0..3).max_by(|&a, &b| (bx.1[a] - bx.0[a]).total_cmp(&(bx.1[b] - bx.0[b]))).unwrap_or(0) } else { across(frame[if it.w < it.h { 2 } else { 1 }]) };
        let first = inner.iter().map(|&i| self.coords(i)[axis]).min().unwrap_or(0);
        let last = inner.iter().map(|&i| self.coords(i)[axis]).max().unwrap_or(0);
        let base = self.sections.len();
        let capacity = panel::duct_capacity(it) * limit / 100.0;
        self.sections.extend((first..=last).map(|_| Section { duct: it.id, capacity, used: 0.0 }));
        for idx in inner {
            self.section[idx] = (base + self.coords(idx)[axis] - first) as u32 + 1;
        }
        // In a cabinet its walls bound the routes outside it and the ways
        // into it (a tray in a room is open).
        if !e.is_room() {
            let (rim, top, base) = panel::duct_walls(it);
            let depth = across(frame[3]);
            self.ducts.push(DuctBox { id: it.id, lo: bx.0, hi: bx.1, axis, depth, down: frame[3][depth] < 0.0, base, rim, top });
            let mark = self.ducts.len() as u16;
            cells.iter().for_each(|&idx| self.duct_of[idx] = mark);
        }
    }

    /// The cable ways of a 19-inch rack `e` (at `o`): the space beside its mounting
    /// rails from its front to its rear is a channel the routes run along, leaving it
    /// for the devices in the rack; the rails themselves block the space.
    fn add_rack_ways(&mut self, e: &Enclosure, k: usize, o: V3) {
        let rails = panel::rack::rail_boxes(e);
        let (l, r) = (rails.iter().map(|b| b.0[0]).fold(f32::INFINITY, f32::min), rails.iter().map(|b| b.1[0]).fold(f32::NEG_INFINITY, f32::max));
        for (lo, hi) in rails {
            self.block_box((add(lo, o), add(hi, o)));
        }
        let t = e.wall();
        for (x0, x1) in [(t, l), (r, e.width - t)] {
            if x1 <= x0 {
                continue;
            }
            self.paths.push(PathCells { enclosure: k, id: 0, kind: PathKind::Any, classes: 0, capacity: 0.0, used: 0.0, items: 0, implied: true, preferred: false, stretch: 1.0, reach: 0.0, line: Vec::new() });
            let mark = self.paths.len() as u16;
            for idx in self.cells_in((add(o, [x0, t, PLATE_Z]), add(o, [x1, e.height - t, e.depth - t]))) {
                if self.path[idx] == 0 {
                    self.path[idx] = mark;
                }
            }
        }
    }

    /// The walls of enclosure `e` (at `o`): its sides, roof and bottom, the mounting
    /// plate with the rear wall and the door, the sides open at the cable `passages` to
    /// the bayed neighbours.
    fn add_walls(&mut self, e: &Enclosure, o: V3, passages: &[panel::Passage]) {
        if e.is_assembly() {return;}
        let (w, h, d, t) = (e.width, e.height, e.depth, e.wall());
        let far = add(o, [w, h, d]);
        let sides = [((o, [o[0] + t, far[1], far[2]]), o[0]), (([far[0] - t, o[1], o[2]], far), far[0])];
        for (bx, x) in sides {
            let openings: Vec<([f32; 2], [f32; 2])> = passages
                .iter()
                .filter(|p| (p.at[0] - x).abs() < 1.0)
                .map(|p| ([p.at[1] - p.half[0], p.at[1] + p.half[0]], [p.at[2] - p.half[1], p.at[2] + p.half[1]]))
                .collect();
            for (lo, hi) in cut_openings(bx, &openings) {
                self.solids.push(Solid::Box { lo, hi, owner: 0 });
            }
        }
        let back=if e.no_implicit_plate {t} else {e.mounting_z().max(t)};
        for (lo, hi) in [(o, [far[0], o[1] + t, far[2]]), ([o[0], far[1] - t, o[2]], far), (o, [far[0], far[1], o[2] + back]), ([o[0], o[1], far[2] - t], far)] {
            self.solids.push(Solid::Box { lo, hi, owner: 0 });
        }
    }

    /// Frees the cells whose centre passes the test, and lets their columns belong to
    /// enclosure `k`.
    pub(super) fn free_where(&mut self, k: usize, inside: impl Fn(V3) -> bool) {
        for idx in 0..self.block.len() {
            if inside(self.centre(idx)) {
                self.block[idx] = 0;
                let x = self.coords(idx)[0];
                self.column[x] = k;
            }
        }
    }

    /// The walls of a room with the floor `plan` (at `origin`, `height` high, y down
    /// from the ceiling), its ceiling and its floor, to measure the room from.
    pub(super) fn add_room(&mut self, plan: Vec<[f32; 2]>, origin: V3, height: f32) {
        self.solids.push(Solid::Room { plan, origin, height });
    }

    /// How far the room around the cells is measured.
    fn cap(&self) -> f32 {
        ROOM_CAP.max(ROOM_CELLS * self.cell)
    }

    /// Measures the room around the cells (once the space is complete): from the
    /// centre of each cell that is not a wall to the nearest of the solids, up to
    /// [`Space::cap`], and to the nearest one of another item.
    pub(super) fn measure(&mut self) {
        let total = self.block.len();
        let cap = self.cap();
        self.room = vec![cap; total];
        self.room_owner = vec![0; total];
        self.room_other = vec![cap; total];
        let solids = std::mem::take(&mut self.solids);
        for solid in &solids {
            match solid {
                Solid::Box { lo, hi, owner } => {
                    let key = match *owner {
                        0 => 0,
                        id => match self.owners.iter().position(|&o| o == id) {
                            Some(i) => i as u32 + 1,
                            None => {
                                self.owners.push(id);
                                self.owners.len() as u32
                            }
                        },
                    };
                    for idx in self.cells_in((lo.map(|v| v - cap), hi.map(|v| v + cap))) {
                        if self.block[idx] != WALL {
                            let d = box_distance(self.centre(idx), *lo, *hi);
                            self.note_room(idx, d, key);
                        }
                    }
                }
                Solid::Room { plan, origin, height } => {
                    for idx in 0..total {
                        if self.block[idx] == WALL {
                            continue;
                        }
                        let c = sub(self.centre(idx), *origin);
                        let d = c[1].min(height - c[1]).min(plan_distance(plan, [c[0], c[2]]));
                        self.note_room(idx, d.max(0.0), 0);
                    }
                }
            }
        }
        self.solids = solids;
        self.solid_cells.clear();
        for (i, solid) in self.solids.iter().enumerate() {
            if let Solid::Box { lo, hi, .. } = solid {
                let key = |v: f32| (v / SOLID_CELL).floor() as i32;
                let (a, b) = (lo.map(|v| key(v - SOLID_REACH)), hi.map(|v| key(v + SOLID_REACH)));
                for x in a[0]..=b[0] {
                    for y in a[1]..=b[1] {
                        for z in a[2]..=b[2] {
                            self.solid_cells.entry([x, y, z]).or_default().push(i as u32);
                        }
                    }
                }
            }
        }
        self.duct_room = vec![(cap, 0); total];
        for k in 0..self.ducts.len() {
            let (lo, hi) = (self.ducts[k].lo, self.ducts[k].hi);
            for idx in self.cells_in((lo.map(|v| v - cap), hi.map(|v| v + cap))) {
                let d = box_distance(self.centre(idx), lo, hi);
                if self.block[idx] != WALL && self.duct_of[idx] == 0 && d < self.duct_room[idx].0 {
                    self.duct_room[idx] = (d, k as u16 + 1);
                }
            }
        }
    }

    /// A solid of the item `key` lies `d` mm from the centre of a cell.
    fn note_room(&mut self, idx: usize, d: f32, key: u32) {
        if d < self.room[idx] {
            if key != self.room_owner[idx] {
                self.room_other[idx] = self.room[idx];
            }
            self.room[idx] = d;
            self.room_owner[idx] = key;
        } else if key != self.room_owner[idx] && d < self.room_other[idx] {
            self.room_other[idx] = d;
        }
    }

    /// Room (mm) from the centre of a cell to the nearest solid but those of the items
    /// `ignore`.
    fn room_for(&self, idx: usize, ignore: &[u64]) -> f32 {
        let Some(&room) = self.room.get(idx) else { return f32::INFINITY };
        match self.room_owner[idx] {
            0 => room,
            k if ignore.contains(&self.owners[k as usize - 1]) => self.room_other[idx],
            _ => room,
        }
    }

    /// The cell lies near an end of the request: within a few cells of it, or as far as
    /// the route runs straight out of it (its bend radius) and changes lanes into that
    /// (another radius, a cell to spare) at least: there routes to one end converge.
    fn near_end(&self, idx: usize, req: &Request) -> bool {
        self.near_point(self.centre(idx), req)
    }

    fn near_point(&self, p: V3, req: &Request) -> bool {
        let zone = self.end_zone(req);
        req.at.iter().any(|q| dist(p, *q) <= zone)
    }

    /// How far from its ends a request converges with the routes to the same end (and
    /// the clearance round the items there does not count): the straight way out and
    /// a bend, at least three cells.
    pub fn end_zone(&self, req: &Request) -> f32 {
        (3.0 * self.cell).max(2.0 * req.turn + self.cell) + req.half
    }

    /// The point `p` (between the centres of the cells) has half the request's thickness
    /// of room from every solid (but the items it ignores; near an end the clearance
    /// round an item does not count), worked out exactly from the solids near it; `None`
    /// for a request thicker than they are listed for.
    fn point_clear(&self, p: V3, req: &Request) -> Option<bool> {
        if req.half > SOLID_REACH {
            return None;
        }
        let near_end = self.near_point(p, req);
        let key = p.map(|v| (v / SOLID_CELL).floor() as i32);
        for &i in self.solid_cells.get(&key).map(Vec::as_slice).unwrap_or(&[]) {
            let Solid::Box { lo, hi, owner } = &self.solids[i as usize] else { continue };
            if *owner != 0 && req.ignore.contains(owner) {
                continue;
            }
            let need = if *owner != 0 && near_end { req.half - self.clearance } else { req.half };
            if box_distance(p, *lo, *hi) < need {
                return Some(false);
            }
        }
        for solid in &self.solids {
            if let Solid::Room { plan, origin, height } = solid {
                let c = sub(p, *origin);
                if c[1].min(height - c[1]).min(plan_distance(plan, [c[0], c[2]])) < req.half {
                    return Some(false);
                }
            }
        }
        Some(true)
    }

    /// The cell has room for the request: half its thickness from the nearest solid
    /// (but the items it ignores), less `off`, how far the route runs from the cell's
    /// centre. Near an end the clearance round an item does not count (the route comes
    /// up to the terminals there), the item itself does.
    fn clear(&self, idx: usize, off: f32, req: &Request) -> bool {
        let room = self.room_for(idx, req.ignore) - off;
        room >= req.half || (self.room_owner.get(idx).is_some_and(|&o| o != 0) && self.near_end(idx, req) && room + self.clearance >= req.half)
    }

    /// The request keeps apart from the routes before it in the cell (in a cable duct
    /// or routing path they lie side by side, as far as it holds them; where it comes
    /// up to its ends it need not, where those routes were near their ends too: they
    /// converge on one gland or terminal) and off the ways out of the ends of the other
    /// routes ([`Space::keep_ways_out`]), which only a route out of an end beside them
    /// shares (in the wide cells of a room: any route near one of its ends).
    fn apart(&self, idx: usize, req: &Request) -> bool {
        if self.channel(idx, req) {
            return true;
        }
        let near = self.near_end(idx, req);
        if self.way_out[idx] && !self.way_out_of(idx, req) && (!near || self.cell < super::room::ROOM_GRID) {
            return false;
        }
        self.taken[idx] + req.half + 0.5 <= 0.0 || (near && self.taken_end[idx]) || self.joins(idx, req)
    }

    /// Wires and cables are tied into bundles somewhere in the space
    /// ([`Space::mark_loose`]): each is searched among the ones laid before it.
    pub fn ties(&self) -> bool {
        !self.loose.is_empty()
    }

    /// Two or more wires and cables laid freely through the cell of the point `q` are
    /// tied into a bundle there ([`Space::lay_strand`]).
    pub fn tied_at(&self, q: V3) -> bool {
        self.cell_of(q).is_some_and(|i| self.strand_n[i] > 1)
    }

    /// The request is tied to the wires and cables laid freely through the middle of
    /// the cell ([`Space::lay_strand`]), where there is no cable duct to lay them in
    /// ([`Space::mark_loose`]): they run as one bundle (not a tube, and none of a
    /// class it keeps apart from). The bundle with it ([`bundle_half`]) keeps clear of
    /// what blocks the space as a route does, is no thicker than [`BUNDLE`] says and
    /// keeps apart from the routes laid through the cells around it (but those along
    /// its own routes: they are the bundle's).
    fn joins(&self, idx: usize, req: &Request) -> bool {
        let n = self.strand_n[idx] as usize;
        if n == 0 || req.kind == RouteKind::Tube || 2.0 * req.half > tied_thickness(self.cell) || self.occ[idx] & req.class.apart_bits() != 0 {
            return false;
        }
        let half = bundle_half(n + 1, self.strand_d[idx].max(2.0 * req.half));
        if half > self.cell * BUNDLE || self.room_for(idx, req.ignore) < half {
            return false;
        }
        let c = self.coords(idx);
        (0..27).all(|k| {
            let d = [k % 3, k / 3 % 3, k / 9];
            let aside = d.iter().filter(|v| **v != 1).count();
            let along = (0..3).find(|&i| d[i] != 1).filter(|_| aside == 1).is_some_and(|i| self.strand[idx] & (1 << i) != 0);
            if aside == 0 || along || (0..3).any(|i| c[i] + d[i] < 1 || c[i] + d[i] > self.n[i]) {
                return true;
            }
            let b = self.index([0, 1, 2].map(|i| c[i] + d[i] - 1));
            self.strand_n[b] == 0 || half + bundle_half(self.strand_n[b] as usize, self.strand_d[b]) + 0.5 <= self.cell * (aside as f32).sqrt()
        })
    }

    /// What it costs the request more to leave the cell in direction `out`, come into
    /// it in direction `dir`: nothing, but straight or round a corner through the
    /// wires and cables laid through its middle, neither with them the way it came nor
    /// the way it goes on (it joins a bundle along it and leaves it along it). There no
    /// way leads (`None`), but where it may cross them ([`Space::across`]), at the
    /// price of that.
    fn through(&self, idx: usize, dir: usize, out: usize, req: &Request) -> Option<f32> {
        let along = self.strand[idx];
        if along == 0 || dir >= 6 || along & (1 << (dir / 2)) != 0 || along & (1 << (out / 2)) != 0 || self.taken[idx] + req.half + 0.5 <= 0.0 || self.channel(idx, req) {
            return Some(0.0);
        }
        let may_cross = self.near_end(idx, req) && self.taken_end[idx] && (self.cell >= super::room::ROOM_GRID || req.ignore.contains(&self.taken_item[idx]) || self.way_out_of(idx, req));
        may_cross.then(|| if self.joins(idx, req) { CROSSING * self.cell } else { 0.0 })
    }

    /// Wires and cables run freely through enclosure `e` (index `k`, at `o`), where it
    /// has no cable duct (a cabinet: on its mounting plate) and no routing path to lay
    /// them in, and is no rack with cable ways of its own: there later routes are tied
    /// to the ones before them ([`Space::joins`]), and in a cabinet they keep to its
    /// back and its sides (the cells next to the mounting plate and the side walls),
    /// where a step costs less.
    pub(super) fn mark_loose(&mut self, e: &Enclosure, k: usize, o: V3) {
        if !super::runs_freely(e) {
            return;
        }
        if self.loose.is_empty() {
            self.loose = vec![0; self.block.len()];
        }
        let t = if e.is_assembly() { 0.0 } else { e.wall() };
        let back = if e.no_implicit_plate { t } else { e.mounting_z().max(t) };
        for idx in 0..self.block.len() {
            if self.column[self.coords(idx)[0]] != k {
                continue;
            }
            let l = sub(self.centre(idx), o);
            let at_wall = !e.is_room() && (l[2] - back <= self.cell || (!e.is_assembly() && (l[0] - t <= self.cell || e.width - t - l[0] <= self.cell)));
            self.loose[idx] = if at_wall { 2 } else { 1 };
        }
    }

    /// A wire or cable `diameter` mm thick was laid along `points`: where it runs
    /// along an axis through the middles of cells in which wires and cables run freely
    /// ([`Space::mark_loose`]), later ones may be tied to it ([`Space::joins`]), if it
    /// is thin enough for that ([`TIED_THICKNESS`]). Tied to the ones laid there before
    /// it, the bundle they form takes its room.
    pub fn lay_strand(&mut self, points: &[V3], diameter: f32) {
        if self.loose.is_empty() || diameter > tied_thickness(self.cell) {
            return;
        }
        let mut cells: Vec<(usize, u8)> = Vec::new();
        for s in points.windows(2) {
            let Some((axis, _)) = Space::axis_of(sub(s[1], s[0])).filter(|(axis, _)| (0..3).all(|k| k == *axis || (s[0][k] - s[1][k]).abs() < 1e-3)) else { continue };
            for idx in self.cells_along(s) {
                if self.loose[idx] != 0 && dist_to_segment(self.centre(idx), s[0], s[1]) < 0.5 {
                    cells.push((idx, 1 << axis));
                }
            }
        }
        cells.sort_unstable();
        cells.dedup_by(|b, a| {
            let same = a.0 == b.0;
            if same {
                a.1 |= b.1;
            }
            same
        });
        for &(idx, axes) in &cells {
            self.strand[idx] |= axes;
            self.strand_n[idx] = self.strand_n[idx].saturating_add(1);
            self.strand_d[idx] = self.strand_d[idx].max(diameter);
        }
        for (idx, _) in cells {
            if self.strand_n[idx] < 2 {
                continue;
            }
            let (c, half, end) = (self.centre(idx), bundle_half(self.strand_n[idx] as usize, self.strand_d[idx]), self.taken_end[idx]);
            let reach = self.cell * 1.01;
            for b in self.cells_in((c.map(|v| v - reach), c.map(|v| v + reach))) {
                let taken = half - dist(self.centre(b), c);
                if taken > self.taken[b] {
                    self.taken[b] = taken;
                    self.taken_end[b] &= end;
                }
            }
        }
    }

    /// The cell lies on the way out of an end of the request (a cell beside it at most:
    /// the terminals of a row lie closer than the cells); round an end without a
    /// direction within two cells.
    fn way_out_of(&self, idx: usize, req: &Request) -> bool {
        let c = self.centre(idx);
        (0..2).any(|i| {
            let q = req.at[i];
            match Space::axis_of(req.leave[i]) {
                Some((axis, sign)) => (c[axis] - q[axis]) * sign > -self.cell && (0..3).filter(|&k| k != axis).all(|k| (c[k] - q[k]).abs() <= self.cell),
                None => dist(c, q) <= 2.0 * self.cell,
            }
        })
    }

    /// Stepping into the cell in direction `dir`, the request would run across the
    /// routes that took it (along an axis none of them runs along there): routes that
    /// converge on a device lie side by side, they do not run through each other; only
    /// on its own way out of an end, or where it comes up to the device another route
    /// ends at, it may cross ([`Space::crosses`], at a price). (Not in the wide cells
    /// of a room: two routes lie side by side in one of them.)
    fn across(&self, idx: usize, dir: usize, req: &Request) -> bool {
        self.crosses(idx, dir, req) && !req.ignore.contains(&self.taken_item[idx]) && !self.way_out_of(idx, req) && !self.joins(idx, req)
    }

    /// Stepping into the cell in direction `dir`, the request runs across the routes
    /// that took it.
    fn crosses(&self, idx: usize, dir: usize, req: &Request) -> bool {
        self.cell < super::room::ROOM_GRID && self.taken_along[idx] != 0 && self.taken_along[idx] & (1 << (dir / 2)) == 0 && self.taken[idx] + req.half + 0.5 > 0.0 && !self.channel(idx, req)
    }

    /// Keeps the straight ways out of the ends `a` and `b` of a route still to be
    /// searched (the cells it leaves them through, as far as its bend radius) free for
    /// the routes that end there: no other one runs across the terminal of a device or
    /// in front of a cable gland before the route to it is laid.
    pub fn keep_ways_out(&mut self, a: V3, b: V3, req: &Request) {
        let far = req.turn;
        let cells = (far / self.cell).ceil() as usize;
        for (i, (q, other)) in [(a, b), (b, a)].into_iter().enumerate() {
            let limit = self.lead_limit(q, req.leave[i], other, req.leave[1 - i]);
            if let Some((way, ..)) = self.lead(q, req.leave[i], limit, req.out[i], far, req, cells) {
                for idx in way {
                    self.way_out[idx] = true;
                }
            }
        }
    }

    /// The cores of half thickness `half` of a cable, from the end of its route at `end`
    /// to their connection points `cores`, where they part (and a cell round them).
    pub fn take_cores(&mut self, end: V3, cores: &[V3], half: f32) {
        for q in cores {
            for idx in self.cells_near(&[end, *q], half + self.cell) {
                self.fanned[idx] = true;
            }
        }
    }

    /// A route of half thickness `half` along `points`: the routes after it keep apart
    /// from it, up to `reach` mm beyond its surface (half the thickness of the thickest
    /// of them), but near their ends where it was near one of its own
    /// (`ends`: the end points and how far from them, [`Space::end_zone`]; `items`: the
    /// items at its ends).
    pub fn take(&mut self, points: &[V3], half: f32, reach: f32, ends: &[(V3, f32)], items: &[u64]) {
        for idx in self.cells_near(points, half + reach) {
            let c = self.centre(idx);
            let d = points.windows(2).map(|s| dist_to_segment(c, s[0], s[1])).fold(f32::INFINITY, f32::min);
            self.taken[idx] = self.taken[idx].max(half - d);
            if ends.iter().any(|(q, zone)| dist(c, *q) <= *zone) {
                let item = items.first().copied().unwrap_or(u64::MAX);
                self.taken_item[idx] = match self.taken_item[idx] {
                    0 => item,
                    was if items.contains(&was) => was,
                    _ => u64::MAX,
                };
            } else {
                self.taken_end[idx] = false;
            }
            // The axes of the stretches it lies nearest to.
            for s in points.windows(2).filter(|s| dist_to_segment(c, s[0], s[1]) <= d + 0.5 * self.cell) {
                if let Some((axis, _)) = Space::axis_of(sub(s[1], s[0])) {
                    self.taken_along[idx] |= 1 << axis;
                }
            }
        }
    }

    /// [`Space::take`] until the room is given back ([`Space::give_back`]): what the
    /// cells near `points` held before.
    pub fn hold(&mut self, points: &[V3], half: f32, reach: f32, ends: &[(V3, f32)]) -> Held {
        let held = self.cells_near(points, half + reach).into_iter().map(|i| (i, self.taken[i], self.taken_end[i], self.taken_along[i], self.taken_item[i])).collect();
        self.take(points, half, reach, ends, &[]);
        Held(held)
    }

    /// Gives back the room taken by [`Space::hold`].
    pub fn give_back(&mut self, held: Held) {
        for (i, taken, end, along, item) in held.0.into_iter().rev() {
            (self.taken[i], self.taken_end[i], self.taken_along[i], self.taken_item[i]) = (taken, end, along, item);
        }
    }

    /// The cells of a way found before other routes took their room are still apart from
    /// them.
    pub fn still_apart(&self, cells: &[usize], req: &Request) -> bool {
        cells.iter().all(|&i| self.apart(i, req))
    }

    /// A bend of radius `radius` rounding the corner at `corner` from the direction
    /// `from` into `to` keeps half the request's thickness from what blocks the space
    /// (but the items it ignores): every cell its arc runs through is passable with that
    /// much room (less how far the arc runs from the cell's centre), and where the arc
    /// passes the wall of a cable duct it does so as a route may ([`Space::duct_pass`]).
    fn bend_room(&self, corner: V3, from: V3, to: V3, radius: f32, req: &Request) -> bool {
        self.arc_room(corner, from, to, radius, std::f32::consts::FRAC_PI_2, req)
    }

    /// [`Space::bend_room`] for the first `turn` (radians) of the bend.
    fn arc_room(&self, corner: V3, from: V3, to: V3, radius: f32, turn: f32, req: &Request) -> bool {
        let n = ((radius * turn) / (self.cell * 0.5)).ceil().max(2.0) as usize;
        let mut last: Option<(usize, V3)> = None;
        (0..=n).all(|k| {
            let phi = turn * k as f32 / n as f32;
            let p = add(corner, add(scale(from, radius * (phi.sin() - 1.0)), scale(to, radius * (1.0 - phi.cos()))));
            self.point_room(p, &mut last, req)
        })
    }

    /// A lane change from the cell `idx`, come to in direction `dir`: `cells` cells
    /// across in direction `aside` and back into `dir`, drawn as an S-bend of two arcs
    /// of the bend radius (two quarter turns where it is wide enough for them), keeps
    /// half the request's thickness from what blocks the space, like [`Space::bend_room`].
    fn jog_room(&self, idx: usize, dir: usize, aside: usize, cells: usize, req: &Request) -> bool {
        let (u, v) = (unit(dir), unit(aside));
        let (c1, r) = (self.centre(idx), req.turn);
        let lb = cells as f32 * self.cell;
        if lb >= 2.0 * r {
            return self.bend_room(c1, u, v, r, req) && self.bend_room(add(c1, scale(v, lb)), v, u, r, req);
        }
        // Arcs of angle θ: across 2 r (1 − cos θ) = lb, along r sin θ on each side; the
        // second arc is the first turned round the middle of the jog.
        let theta = (1.0 - lb / (2.0 * r)).acos();
        let start = sub(c1, scale(u, r * theta.sin()));
        let centre = add(start, scale(v, r));
        let middle = add(c1, scale(v, lb / 2.0));
        let n = ((r * theta) / (self.cell * 0.5)).ceil().max(2.0) as usize;
        let first: Vec<V3> = (0..=n).map(|k| theta * k as f32 / n as f32).map(|phi| add(centre, add(scale(v, -r * phi.cos()), scale(u, r * phi.sin())))).collect();
        let second: Vec<V3> = first.iter().rev().skip(1).map(|q| sub(scale(middle, 2.0), *q)).collect();
        let mut last: Option<(usize, V3)> = None;
        first.into_iter().chain(second).all(|p| self.point_room(p, &mut last, req))
    }

    /// A point of a bend (after the one in `last`, which it becomes) has half the
    /// request's thickness of room from what blocks the space: its cell is passable
    /// (but for the item boxes the room is measured from), the room at the point itself
    /// where it can be worked out, otherwise that of its cell less how far the point
    /// lies from the cell's centre, and from the cell before it the bend passes the walls
    /// of the ducts as a route may.
    fn point_room(&self, p: V3, last: &mut Option<(usize, V3)>, req: &Request) -> bool {
        let Some(m) = self.cell_of(p) else { return false };
        let barred = self.block[m] == WALL || self.block[m] == CLOSED || (self.reserved[m] != 0 && self.reserved[m] & req.class.bit() == 0) || (req.kind != RouteKind::Wire && self.duct[m] > 0.0 && self.duct[m] < 2.0 * req.half) || !self.apart(m, req);
        if barred {
            return false;
        }
        let room = match self.point_clear(p, req) {
            Some(ok) => ok,
            None => self.passable(m, req) && self.clear(m, dist(p, self.centre(m)), req),
        };
        if !room {
            return false;
        }
        if let Some((l, q)) = last.filter(|(l, _)| *l != m) {
            if !self.duct_pass(l, q, m, p, req) {
                return false;
            }
        }
        *last = Some((m, p));
        true
    }

    /// A route may pass from the point `p` in cell `a` to the point `q` in cell `b` as
    /// far as the walls of the cable ducts go: not into or out of a duct through its base
    /// or its cover (the point outside lies over or under the duct), through a wall only
    /// with half its thickness between the wall's rim and its top.
    fn duct_pass(&self, a: usize, p: V3, b: usize, q: V3, req: &Request) -> bool {
        let (da, db) = (self.duct_of[a], self.duct_of[b]);
        if da == db || (da != 0 && db != 0) {
            return true;
        }
        let d = &self.ducts[da.max(db) as usize - 1];
        let outside = if da == 0 { p } else { q };
        let over = (0..3).filter(|k| *k != d.depth).all(|k| outside[k] > d.lo[k] + 1e-3 && outside[k] < d.hi[k] - 1e-3);
        !over && self.in_band(d.height(outside), d.rim, d.top, req.half)
    }

    /// Blocks the cells whose centre lies in a box (walls, cabinets, door swings,
    /// keep-outs), which the room is measured from as well.
    pub(super) fn block_box(&mut self, bx: (V3, V3)) {
        for idx in self.cells_in(self.widened(bx)) {
            self.block[idx] = WALL;
        }
        self.solids.push(Solid::Box { lo: bx.0, hi: bx.1, owner: 0 });
    }

    /// The box widened to at least a cell along every axis (about its middle), so that
    /// it covers the centre of a cell along each: a way between the centres of cells it
    /// does not cover never crosses it.
    fn widened(&self, (mut lo, mut hi): (V3, V3)) -> (V3, V3) {
        for k in 0..3 {
            let lack = self.cell - (hi[k] - lo[k]);
            if lack > 0.0 {
                lo[k] -= lack / 2.0;
                hi[k] += lack / 2.0;
            }
        }
        (lo, hi)
    }

    /// The cell a point lies in is blocked by a wall or an item (or outside the grid).
    pub fn blocked(&self, q: V3) -> bool {
        self.cell_of(q).is_none_or(|i| self.block[i] != 0)
    }

    pub fn coords(&self, idx: usize) -> [usize; 3] {
        [idx % self.n[0], (idx / self.n[0]) % self.n[1], idx / (self.n[0] * self.n[1])]
    }

    fn index(&self, c: [usize; 3]) -> usize {
        c[0] + self.n[0] * (c[1] + self.n[1] * c[2])
    }

    pub fn centre(&self, idx: usize) -> V3 {
        let c = self.coords(idx);
        [0, 1, 2].map(|i| self.origin[i] + (c[i] as f32 + 0.5) * self.cell)
    }

    /// The cell `cells` steps from `idx` in direction `dir`, if inside the grid.
    fn beyond(&self, idx: usize, dir: usize, cells: usize) -> Option<usize> {
        let (axis, up) = (dir / 2, dir % 2 == 1);
        let stride = [1, self.n[0], self.n[0] * self.n[1]][axis];
        let c = (idx / stride) % self.n[axis];
        if up {
            (c + cells < self.n[axis]).then(|| idx + cells * stride)
        } else {
            (c >= cells).then(|| idx - cells * stride)
        }
    }

    /// The cell `other` lies beside `idx`, across the axis of `dir` along one other axis,
    /// within `cells` steps: the direction towards it and how many steps.
    fn beside(&self, idx: usize, dir: usize, other: usize, cells: usize) -> Option<(usize, usize)> {
        let (c, o) = (self.coords(idx), self.coords(other));
        let mut found = None;
        for axis in (0..3).filter(|&k| k != dir / 2) {
            if c[axis] != o[axis] {
                if found.is_some() {
                    return None;
                }
                found = Some((axis * 2 + usize::from(o[axis] > c[axis]), c[axis].abs_diff(o[axis])));
            }
        }
        found.filter(|&(_, k)| c[dir / 2] == o[dir / 2] && k >= 1 && k <= cells)
    }

    /// The cell `other` lies ahead of `idx` in direction `dir`, within `cells` steps.
    fn on_line(&self, idx: usize, dir: usize, other: usize, cells: usize) -> bool {
        let (axis, up) = (dir / 2, dir % 2 == 1);
        let stride = [1, self.n[0], self.n[0] * self.n[1]][axis] as i64;
        let diff = other as i64 - idx as i64;
        let steps = diff / stride;
        let c = ((idx / stride as usize) % self.n[axis]) as i64;
        diff % stride == 0 && steps != 0 && (up == (steps > 0)) && steps.unsigned_abs() as usize <= cells && c + steps >= 0 && ((c + steps) as usize) < self.n[axis]
    }

    /// The neighbour of a cell in direction `dir` (axis × 2 + 1 for up), if any.
    fn step(&self, idx: usize, dir: usize) -> Option<usize> {
        let (axis, up) = (dir / 2, dir % 2 == 1);
        let mut c = self.coords(idx);
        if up {
            if c[axis] + 1 >= self.n[axis] {
                return None;
            }
            c[axis] += 1;
        } else {
            if c[axis] == 0 {
                return None;
            }
            c[axis] -= 1;
        }
        Some(self.index(c))
    }

    /// The cell a point lies in.
    pub fn cell_of(&self, q: V3) -> Option<usize> {
        let mut c = [0usize; 3];
        for i in 0..3 {
            let v = ((q[i] - self.origin[i]) / self.cell).floor();
            if v < 0.0 || v as usize >= self.n[i] {
                return None;
            }
            c[i] = v as usize;
        }
        Some(self.index(c))
    }

    /// Cells whose centre lies in a box.
    fn cells_in(&self, (a, b): (V3, V3)) -> Vec<usize> {
        let range = |i: usize| {
            let lo = ((a[i] - self.origin[i]) / self.cell - 0.5).ceil().max(0.0) as usize;
            let hi = ((b[i] - self.origin[i]) / self.cell - 0.5).floor();
            (lo, if hi < 0.0 { None } else { Some((hi as usize).min(self.n[i] - 1)) })
        };
        let ([x0, y0, z0], [x1, y1, z1]) = ([0, 1, 2].map(|i| range(i).0), [0, 1, 2].map(|i| range(i).1));
        let (Some(x1), Some(y1), Some(z1)) = (x1, y1, z1) else { return Vec::new() };
        let mut v = Vec::new();
        for z in z0..=z1 {
            for y in y0..=y1 {
                for x in x0..=x1 {
                    v.push(self.index([x, y, z]));
                }
            }
        }
        v
    }

    /// Cells whose centre lies within `r` of a polyline.
    fn cells_near(&self, pts: &[V3], r: f32) -> Vec<usize> {
        let mut v = Vec::new();
        for s in pts.windows(2) {
            let lo = [0, 1, 2].map(|i| s[0][i].min(s[1][i]) - r);
            let hi = [0, 1, 2].map(|i| s[0][i].max(s[1][i]) + r);
            for idx in self.cells_in((lo, hi)) {
                if dist_to_segment(self.centre(idx), s[0], s[1]) <= r + 1e-3 {
                    v.push(idx);
                }
            }
        }
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Cells along a polyline, in order, without repeats.
    pub fn cells_along(&self, pts: &[V3]) -> Vec<usize> {
        let mut v: Vec<usize> = Vec::new();
        for s in pts.windows(2) {
            let len = dist(s[0], s[1]);
            let steps = (len / (self.cell * 0.5)).ceil().max(1.0) as usize;
            for k in 0..=steps {
                let t = k as f32 / steps as f32;
                let q = [0, 1, 2].map(|i| s[0][i] + (s[1][i] - s[0][i]) * t);
                if let Some(idx) = self.cell_of(q) {
                    if v.last() != Some(&idx) {
                        v.push(idx);
                    }
                }
            }
        }
        v
    }

    /// How the request can pass the cell (see [`NO`], [`SQUEEZED`], [`FREE`]), keeping
    /// apart from the other routes where `apart`.
    fn level(&self, idx: usize, req: &Request, apart: bool) -> u8 {
        self.level_as(self.block[idx], idx, req, apart)
    }

    /// [`Space::level`] of a cell blocked by `block`.
    fn level_as(&self, block: u8, idx: usize, req: &Request, apart: bool) -> u8 {
        let free = match block {
            0 => true,
            ITEM => req.ignore.contains(&self.owner[idx]),
            BODY => req.ignore.contains(&self.owner[idx]) && (req.at.iter().any(|q| dist(self.centre(idx), *q) <= 2.0 * self.cell) || self.out_of_end(idx, req)),
            _ => false,
        };
        // A cable only through ducts it fits into, in a cabinet's duct between its base
        // and its cover; only classes a reservation is for.
        if !req.avoid.is_empty() && self.ducts_at(idx).any(|d| req.avoid.contains(&d)) {
            return NO;
        }
        if !free || (req.kind != RouteKind::Wire && self.duct[idx] > 0.0 && self.duct[idx] < 2.0 * req.half) || (self.reserved[idx] != 0 && self.reserved[idx] & req.class.bit() == 0) || (apart && !self.apart(idx, req)) {
            return NO;
        }
        if req.kind != RouteKind::Wire && self.duct_of[idx] != 0 {
            let d = &self.ducts[self.duct_of[idx] as usize - 1];
            if !self.in_band(d.height(self.centre(idx)), d.base, d.top, req.half) {
                return NO;
            }
        }
        // As thick as it is: half its thickness of room around it.
        if self.clear(idx, 0.0, req) {
            FREE
        } else {
            NO
        }
    }

    fn passable(&self, idx: usize, req: &Request) -> bool {
        self.level(idx, req, true) != NO
    }

    /// The cell of an item lies straight out of an end of the request at that item, in
    /// the direction the route leaves it (a cell aside at most): the way out of a
    /// connection point inside the box of its device (terminals behind a shroud, a
    /// switch on its module) is open as far as the box reaches.
    fn out_of_end(&self, idx: usize, req: &Request) -> bool {
        let c = self.centre(idx);
        (0..2).any(|i| {
            let Some((axis, sign)) = Space::axis_of(req.leave[i]) else { return false };
            let q = req.at[i];
            (c[axis] - q[axis]) * sign > 0.0 && (0..3).filter(|&k| k != axis).all(|k| (c[k] - q[k]).abs() <= self.cell) && self.cell_of(q).is_some_and(|at| self.owner[at] == self.owner[idx])
        })
    }

    /// The cell is passable for the request but for the other routes in it.
    fn open_for(&self, idx: usize, req: &Request) -> bool {
        self.level(idx, req, false) != NO
    }

    /// A route coming in direction `from` may turn at the cell into direction `to`: its
    /// bend, rounded with the bend radius, keeps half its thickness from what blocks
    /// the space.
    fn turn_room(&self, idx: usize, from: usize, to: usize, req: &Request) -> bool {
        self.bend_room(self.centre(idx), unit(from), unit(to), req.turn, req)
    }

    /// The path a cell belongs to, if the request may use it as a channel.
    fn path_for(&self, idx: usize, req: &Request) -> Option<&PathCells> {
        self.paths.get((self.path[idx] as usize).checked_sub(1)?).filter(|p| p.takes(req))
    }

    /// The cable ducts a cell lies in: of its stretch, and of the cabinet's duct that reaches into it.
    fn ducts_at(&self, idx: usize) -> impl Iterator<Item = u64> + '_ {
        let of_box = (self.duct_of[idx] as usize).checked_sub(1).map(|d| self.ducts[d].id);
        self.section_of(idx).map(|s| s.duct).into_iter().chain(of_box)
    }

    /// The way `points` touches none of the cable ducts the request avoids.
    pub fn keeps_out(&self, points: &[V3], req: &Request) -> bool {
        req.avoid.is_empty() || !self.cells_along(points).into_iter().any(|idx| self.ducts_at(idx).any(|d| req.avoid.contains(&d)))
    }

    /// The point lies in the cable duct or routing path `id`, which the request may run along.
    pub fn holds(&self, q: V3, id: u64, req: &Request) -> bool {
        self.cell_of(q).is_some_and(|idx| (req.kind != RouteKind::Tube && self.ducts_at(idx).any(|d| d == id)) || self.path_for(idx, req).is_some_and(|p| !p.implied && p.id == id))
    }

    /// How far the way `points` runs in the cable duct or routing path `id` along its middle line `line`, mm.
    pub fn runs_along(&self, points: &[V3], id: u64, line: &[V3], req: &Request) -> f32 {
        let axis = |a: V3, b: V3| (0..3).max_by(|&i, &j| (b[i] - a[i]).abs().total_cmp(&(b[j] - a[j]).abs()));
        let mut along = 0.0;
        for s in points.windows(2) {
            let (far, own) = (dist(s[0], s[1]), axis(s[0], s[1]));
            let n = (2.0 * far / self.cell).ceil().max(1.0) as usize;
            for k in 0..n {
                let q = add(s[0], scale(sub(s[1], s[0]), (k as f32 + 0.5) / n as f32));
                let near = line.windows(2).min_by(|x, y| dist_to_segment(q, x[0], x[1]).total_cmp(&dist_to_segment(q, y[0], y[1])));
                if near.is_some_and(|l| axis(l[0], l[1]) == own) && self.holds(q, id, req) {
                    along += far / n as f32;
                }
            }
        }
        along
    }

    /// The stretch of a cable duct a cell lies in.
    fn section_of(&self, idx: usize) -> Option<&Section> {
        self.sections.get((self.section[idx] as usize).checked_sub(1)?)
    }

    /// The cell is a channel for the request: a cable duct (not for tubes) or one of
    /// its routing paths.
    /// The point lies in a cell of a cable duct or routing path the request runs along
    /// with others ([`Space::channel`]).
    pub fn in_channel(&self, q: V3, req: &Request) -> bool {
        self.cell_of(q).is_some_and(|i| self.channel(i, req))
    }

    /// [`Space::in_channel`], and in the cable duct itself: not beside it in a cell that reaches
    /// into it.
    fn inside_channel(&self, q: V3, req: &Request) -> bool {
        const TOLERANCE: f32 = 0.5;
        let Some(idx) = self.cell_of(q).filter(|i| self.channel(*i, req)) else { return false };
        let inside = |d: &DuctBox| {
            let (lo, hi) = self.widened((d.lo, d.hi));
            (0..3).all(|k| q[k] >= lo[k] - TOLERANCE && q[k] <= hi[k] + TOLERANCE)
        };
        self.duct_of[idx] == 0 || self.path_for(idx, req).is_some() || self.ducts.iter().any(inside)
    }

    fn channel(&self, idx: usize, req: &Request) -> bool {
        (self.duct[idx] > 0.0 && req.kind != RouteKind::Tube) || self.path_for(idx, req).is_some()
    }

    /// Cost factor of a step into the cell along `axis` (1: up or down). Where wires
    /// and cables run freely ([`Space::mark_loose`]) a step along the routes of a
    /// bundle the request is tied to costs little more than one through a cable duct
    /// ([`TIED`]), one along the back or a side of the cabinet less than one through
    /// the air in front of the devices ([`AT_WALL`]).
    fn factor(&self, idx: usize, axis: usize, req: &Request, rules: &RoutingRules) -> f32 {
        let channel = self.channel(idx, req);
        let mut f = if channel { 1.0 } else { rules.free_factor.max(1.0) };
        let path = self.path_for(idx, req);
        if (req.kind != RouteKind::Tube && self.preferred.contains(&idx)) || path.is_some_and(|p| p.preferred) {
            f *= panel::PREFERRED;
        }
        if !channel && axis != 1 {
            f *= self.open_factor(idx);
        }
        if let Some(&loose) = self.loose.get(idx).filter(|l| !channel && **l != 0 && req.kind != RouteKind::Tube) {
            if loose == 2 {
                f = 1.0 + (f - 1.0) * AT_WALL;
            }
            if self.strand[idx] & (1 << axis) != 0 && self.joins(idx, req) {
                f = 1.0 + (f - 1.0) * TIED;
            }
        }
        if let Some(p) = path {
            f *= p.stretch;
            if p.capacity > 0.0 && p.used + req.area > p.capacity {
                f *= FULL;
            }
        }
        if self.section_of(idx).is_some_and(|s| s.capacity > 0.0 && s.used + req.area > s.capacity) {
            f *= FULL;
        }
        if self.zone[idx] & req.class.apart_bits() != 0 {
            f *= rules.segregation_factor.max(1.0);
        }
        f
    }

    /// The least a step into any cell costs, in cells: under 1 only with a preferred duct or
    /// path or a path set shorter than drawn.
    fn least_step(&self) -> f32 {
        let preferred = !self.preferred.is_empty() || self.paths.iter().any(|p| p.preferred);
        let counted = if preferred { panel::PREFERRED } else { 1.0 };
        counted * self.paths.iter().map(|p| p.stretch).fold(1.0, f32::min)
    }

    /// Cost factor of a horizontal step into a cell of a room by how far it lies from
    /// the room's surfaces: none next to them, [`OPEN`] from the distance of
    /// [`Space::mark_open`] on, in between as far as it is.
    fn open_factor(&self, idx: usize) -> f32 {
        match self.open.get(idx) {
            Some(&d) if d > 1 => 1.0 + (OPEN - 1.0) * ((d - 1) as f32 / (self.open_cells.max(2) - 1) as f32).min(1.0),
            _ => 1.0,
        }
    }

    /// A route of half thickness `half` through a cell whose centre lies `z` above the
    /// bottom of a duct's box may lie between the heights `lo` and `hi` of the duct
    /// (its base and its cover, the rim and the top of its walls): the band meets the
    /// cell's extent; drawn, the route is laid at a height within both.
    fn in_band(&self, z: f32, lo: f32, hi: f32, half: f32) -> bool {
        (z - self.cell * 0.5).max(lo + half) <= (z + self.cell * 0.5).min(hi - half) + 1e-3
    }

    /// The walls of the cabinets' cable ducts let the step from cell `a` into its
    /// neighbour `b` in direction `dir` pass: not through the base or the cover of a
    /// duct, through its walls only with half the thickness between their rim and their
    /// top ([`Space::in_band`]), and outside a duct no nearer to it than half the
    /// thickness, unless heading into or out of it through its wall.
    fn duct_step(&self, a: usize, b: usize, dir: usize, req: &Request) -> bool {
        let (da, db) = (self.duct_of[a], self.duct_of[b]);
        if da != db && (da == 0 || db == 0) {
            let d = &self.ducts[da.max(db) as usize - 1];
            if dir / 2 == d.depth {
                return false;
            }
            let z = d.height(self.centre(if da != 0 { a } else { b }));
            return self.in_band(z, d.rim, d.top, req.half);
        }
        let Some(&(room, k)) = self.duct_room.get(b).filter(|_| db == 0) else { return true };
        if k == 0 || room >= req.half {
            return true;
        }
        // Beside the duct (not over its cover) heading at its wall or away from it.
        let d = &self.ducts[k as usize - 1];
        let z = self.centre(b)[d.depth];
        dir / 2 != d.axis && dir / 2 != d.depth && z >= d.lo[d.depth] && z <= d.hi[d.depth]
    }

    /// Crossing between the cells `a` and `b` (neighbours along x) is allowed: in the
    /// same enclosure, or through a cable passage with `half` the thickness inside it.
    fn crossing_ok(&self, a: usize, b: usize, half: f32) -> bool {
        let (ca, cb) = (self.coords(a), self.coords(b));
        if self.column[ca[0]] == self.column[cb[0]] {
            return true;
        }
        let (pa, pb) = (self.centre(a), self.centre(b));
        self.crossings.iter().any(|c| {
            c.x >= pa[0].min(pb[0]) - 1e-3 && c.x <= pa[0].max(pb[0]) + 1e-3 && pa[1] >= c.y[0] + half - 1e-3 && pa[1] <= c.y[1] - half + 1e-3 && pa[2] >= c.z[0] + half - 1e-3 && pa[2] <= c.z[1] - half + 1e-3
        })
    }

    /// The step from cell `a` into its neighbour `b` in direction `dir` is open for
    /// the request.
    fn step_ok(&self, a: usize, b: usize, dir: usize, req: &Request) -> bool {
        self.passable(b, req) && !self.across(b, dir, req) && (dir / 2 != 0 || self.crossing_ok(a, b, req.half)) && self.duct_step(a, b, dir, req)
    }

    /// The cost of the step from cell `a` into its neighbour `b` in direction `dir`,
    /// `None` where it is not open; what the steps into the cells cost is remembered
    /// for the search.
    fn step_cost(&self, memo: &mut Memo, a: usize, b: usize, dir: usize, req: &Request, rules: &RoutingRules) -> Option<f32> {
        if memo.pass_stamp[b] != memo.run {
            memo.pass[b] = match self.level(b, req, true) {
                NO => ([-1.0; 3], NO),
                level => ([0, 1, 2].map(|axis| self.cell * self.factor(b, axis, req, rules)), level),
            };
            memo.pass_stamp[b] = memo.run;
        }
        let (cost, level) = memo.pass[b];
        if level == NO || self.across(b, dir, req) || (dir / 2 == 0 && !self.crossing_ok(a, b, req.half)) || !self.duct_step(a, b, dir, req) {
            return None;
        }
        // Where it may cross another route it still goes round it where that costs
        // little: a lane further out, not across the way down to the next terminal.
        // (Into the routes of a bundle it is tied to it comes for nothing: the price
        // is paid where it leaves them across, [`Space::through`].)
        let cross = if self.crosses(b, dir, req) && !self.joins(b, req) { CROSSING * self.cell } else { 0.0 };
        Some(cross + cost[dir / 2])
    }

    /// [`Space::step_cost`] of a step on from `a`, which the way came into in the
    /// direction `from`, with what leaving it that way costs ([`Space::through`]).
    #[allow(clippy::too_many_arguments)]
    fn step_on(&self, memo: &mut Memo, from: usize, a: usize, b: usize, dir: usize, req: &Request, rules: &RoutingRules) -> Option<f32> {
        let through = self.through(a, from, dir, req)?;
        self.step_cost(memo, a, b, dir, req, rules).map(|c| c + through)
    }

    /// The nearest passable cell to a point (searching a few cells around it).
    fn nearest_passable(&self, q: V3, req: &Request) -> Option<usize> {
        let r = self.cell * LEAD_CELLS as f32;
        let lo = [q[0] - r, q[1] - r, q[2] - r];
        let hi = [q[0] + r, q[1] + r, q[2] + r];
        if let Some(idx) = self.cell_of(q).filter(|&i| self.passable(i, req)) {
            return Some(idx);
        }
        self.cells_in((lo, hi)).into_iter().filter(|&i| self.passable(i, req)).min_by(|&a, &b| dist(self.centre(a), q).total_cmp(&dist(self.centre(b), q)).then(a.cmp(&b)))
    }

    /// The axis a direction runs along and which way (±1); `None` for one along no axis.
    pub fn axis_of(leave: V3) -> Option<(usize, f32)> {
        let axis = (0..3).max_by(|&i, &j| leave[i].abs().total_cmp(&leave[j].abs()))?;
        let along = leave[axis].abs();
        (along >= 1e-3 && along >= 0.9 * dist(leave, [0.0; 3])).then(|| (axis, leave[axis].signum()))
    }

    /// How far along its axis the way out of an end at `q` in the direction `leave` may
    /// go at most, so that it does not pass the way out of the `other` end (leaving it
    /// in `other_leave`) when that lies ahead: to the middle between the two where they
    /// face each other, before the other end where it would run into it; `None` for no
    /// limit.
    fn lead_limit(&self, q: V3, leave: V3, other: V3, other_leave: V3) -> Option<f32> {
        let (axis, sign) = Space::axis_of(leave)?;
        if (other[axis] - q[axis]) * sign <= 0.0 {
            return None;
        }
        if Space::axis_of(other_leave).is_some_and(|(oa, os)| oa == axis && os == -sign) {
            return Some((q[axis] + other[axis]) / 2.0);
        }
        let lateral = (0..3).filter(|&i| i != axis).map(|i| (q[i] - other[i]).abs()).fold(0.0, f32::max);
        (lateral <= 2.0 * self.cell).then_some(other[axis])
    }

    /// The way out of an end at `q` in the direction `leave`: the cells from the first
    /// passable one along it (its centre ahead of `q`, no other item before it) straight
    /// on, until the route is (and has come onto the line of these cells, see [`LEAN`]
    /// and [`onto_line`], where `q` lies beside them)
    /// `far` mm (with the `out` it runs straight already) out of the end, as far as
    /// `cells` cells at most and never beyond `limit` along the axis, the direction, and
    /// whether it got that far (or to the limit). `None` where `leave` runs along no
    /// axis or none of the first cells along it is passable.
    #[allow(clippy::too_many_arguments)]
    fn lead(&self, q: V3, leave: V3, limit: Option<f32>, out: f32, far: f32, req: &Request, cells: usize) -> Option<(Vec<usize>, usize, bool)> {
        let (axis, sign) = Space::axis_of(leave)?;
        let dir = axis * 2 + usize::from(sign > 0.0);
        let within = |idx: usize| limit.is_none_or(|l| (self.centre(idx)[axis] - l) * sign <= 0.0);
        let ahead = |idx: usize| (self.centre(idx)[axis] - q[axis]) * sign + out;
        // The cells straight out of `from`, and whether they run far enough.
        let from = |from: V3| -> Option<(Vec<usize>, bool)> {
            let mut first = None;
            for k in 0..LEAD_CELLS {
                let mut p = from;
                p[axis] += sign * (k as f32 + 0.5) * self.cell;
                let Some(idx) = self.cell_of(p) else { break };
                if !within(idx) {
                    break;
                }
                if self.passable(idx, req) && !self.across(idx, dir, req) {
                    first = Some(idx);
                    break;
                }
                // Never through another item to a cell behind it.
                if self.block[idx] == CLOSED || self.block[idx] == BODY && !req.ignore.contains(&self.owner[idx]) {
                    break;
                }
            }
            let mut way = vec![first?];
            // Onto the line of its cells, where the end does not lie in them (the way
            // straight out of it is barred): leaning towards it all the way, or with an
            // S-bend before its first bend.
            let c = self.centre(way[0]);
            let aside = (0..3).filter(|&k| k != axis).map(|k| (c[k] - q[k]).powi(2)).sum::<f32>().sqrt();
            let beside = (0..3).any(|k| k != axis && (c[k] - q[k]).abs() > self.cell / 2.0 + 0.01);
            let far = if beside { far.max((aside / LEAN).min(onto_line(aside, far) + far) - 1.0) } else { far };
            let mut cut = false;
            for _ in 0..cells + (2.0 * far / self.cell) as usize {
                let last = way[way.len() - 1];
                if ahead(last) >= far {
                    break;
                }
                match self.step(last, dir) {
                    Some(next) if !within(next) => {
                        cut = true;
                        break;
                    }
                    Some(next) if self.step_ok(last, next, dir, req) && self.through(last, dir, dir, req).is_some() => way.push(next),
                    _ => break,
                }
            }
            let full = cut || ahead(way[way.len() - 1]) >= far;
            Some((way, full))
        };
        // Barred before it ran `far` straight out of the end, the way may leave it from
        // the cell beside (a cell aside at most), where it runs farther.
        let mut best = from(q);
        if best.as_ref().is_none_or(|c| !c.1) {
            for other in (0..3).filter(|&k| k != axis) {
                for side in [-1.0, 1.0] {
                    let mut p = q;
                    p[other] += side * self.cell;
                    if let Some(cells) = from(p).filter(|c| best.as_ref().is_none_or(|b| c.0.len() > b.0.len())) {
                        best = Some(cells);
                    }
                }
            }
        }
        let (way, full) = best?;
        Some((way, dir, full))
    }

    /// Why there is no way from `a` to `b`: whether one with tighter bends exists, else where a
    /// thin line would pass and what stands nearest to its narrowest place.
    pub fn why_none(&self, a: V3, b: V3, req: &Request, rules: &RoutingRules) -> NoWay {
        let least = self.cell * 0.5;
        for turn in [(req.turn * 0.5).max(least), least] {
            if turn < req.turn && self.route(a, b, &Request { turn, ..*req }, rules).is_some() {
                return NoWay { radius: Some(turn), ..Default::default() };
            }
        }
        let thin = Request { turn: least, half: 0.0, straight: [0.0; 2], ..*req };
        let Some(way) = self.route(a, b, &thin, rules) else { return NoWay::default() };
        let Some(cell) = way.cells.iter().copied().min_by(|x, y| self.room_for(*x, req.ignore).total_cmp(&self.room_for(*y, req.ignore))) else { return NoWay::default() };
        let near = self.room_owner.get(cell).filter(|&&k| k > 0).map(|&k| self.owners[k as usize - 1]);
        let item = near.filter(|id| self.room_for(cell, req.ignore) < req.half && !req.ignore.contains(id));
        NoWay { item, at: Some(self.centre(cell)), ..Default::default() }
    }

    /// Lays a route: the routes after it keep apart from it ([`Space::take`]) or are tied to it.
    pub fn lay(&mut self, route: Laid) {
        self.take_for(&route);
        self.laid.push(route);
    }

    fn take_for(&mut self, route: &Laid) {
        self.take(&route.points, route.diameter / 2.0, route.reach, &route.ends, &route.items);
        if route.tied {
            self.lay_strand(&route.points, route.diameter);
        }
    }

    /// The route laid before that is in the way from `a` to `b`: the first one along the way there would be
    /// without any of them that leaves a way when it alone is gone, else the first of them. `None` where there is no
    /// way without them either.
    pub fn route_in_way(&mut self, a: V3, b: V3, req: &Request, rules: &RoutingRules) -> Option<InWay> {
        let laid = std::mem::take(&mut self.laid);
        let mut kept = self.nothing_taken();
        self.swap_taken(&mut kept);
        let found = self.in_way(&laid, a, b, req, rules);
        self.swap_taken(&mut kept);
        self.laid = laid;
        found
    }

    /// [`Space::route_in_way`] in the space without the routes `laid`.
    fn in_way(&mut self, laid: &[Laid], a: V3, b: V3, req: &Request, rules: &RoutingRules) -> Option<InWay> {
        let way: Vec<V3> = self.route(a, b, req, rules)?.cells.iter().map(|&idx| self.centre(idx)).collect();
        let far = |r: &Laid, q: V3| r.points.windows(2).map(|s| dist_to_segment(q, s[0], s[1])).fold(f32::INFINITY, f32::min);
        // Those that take room of the way, by the first place they do.
        let mut near: Vec<(usize, &Laid)> = laid.iter().filter_map(|r| way.iter().position(|&q| far(r, q) < r.diameter / 2.0 + req.half + self.cell).map(|k| (k, r))).collect();
        near.sort_by_key(|(k, _)| *k);
        let found = |(k, r): (usize, &Laid), alone: bool| InWay { label: r.label.clone(), at: way[k], alone };
        for &(k, r) in near.iter().take(IN_WAY_TRIED) {
            let mut others = self.nothing_taken();
            self.swap_taken(&mut others);
            laid.iter().filter(|o| !std::ptr::eq(*o, r)).for_each(|o| self.take_for(o));
            let free = self.route(a, b, req, rules).is_some();
            self.swap_taken(&mut others);
            if free {
                return Some(found((k, r), true));
            }
        }
        near.first().map(|&n| found(n, false))
    }

    fn nothing_taken(&self) -> Taken {
        let n = self.taken.len();
        (vec![f32::NEG_INFINITY; n], vec![true; n], vec![0; n], vec![0; n], vec![0; n], vec![0; n], vec![0.0; n])
    }

    /// Exchanges what the routes laid in the space took of it with `other`.
    fn swap_taken(&mut self, other: &mut Taken) {
        std::mem::swap(&mut self.taken, &mut other.0);
        std::mem::swap(&mut self.taken_end, &mut other.1);
        std::mem::swap(&mut self.taken_along, &mut other.2);
        std::mem::swap(&mut self.taken_item, &mut other.3);
        std::mem::swap(&mut self.strand, &mut other.4);
        std::mem::swap(&mut self.strand_n, &mut other.5);
        std::mem::swap(&mut self.strand_d, &mut other.6);
    }

    /// The cheapest way from `a` to `b`, or `None` if there is none.
    pub fn route(&self, a: V3, b: V3, req: &Request, rules: &RoutingRules) -> Option<Way> {
        self.route_with(a, b, req, rules, None).0
    }

    /// [`Space::route`] with the costs to the goal of a search of the same request before
    /// (where they still hold), and the costs it used. Where there is no way straight out
    /// of its ends as far as [`Request::straight`] says, the way out of them as far as its
    /// bend radius.
    pub fn route_with(&self, a: V3, b: V3, req: &Request, rules: &RoutingRules, known: Option<&GoalCosts>) -> (Option<Way>, Option<GoalCosts>) {
        let found = self.route_once(a, b, req, rules, known);
        if found.0.is_some() || req.straight == [0.0; 2] {
            return found;
        }
        self.route_once(a, b, &Request { straight: [0.0; 2], ..*req }, rules, known)
    }

    fn route_once(&self, a: V3, b: V3, req: &Request, rules: &RoutingRules, known: Option<&GoalCosts>) -> (Option<Way>, Option<GoalCosts>) {
        // Ends closer than a cell that face each other (the nozzles of two fittings in
        // line): straight from one to the other.
        let facing = Space::axis_of(req.leave[0]).zip(Space::axis_of(req.leave[1])).is_some_and(|(x, y)| x.0 == y.0 && x.1 == -y.1);
        if facing && dist(a, b) <= self.cell {
            let mut cells: Vec<usize> = [self.cell_of(a), self.cell_of(b)].into_iter().flatten().filter(|&i| self.passable(i, req)).collect();
            cells.dedup();
            return (Some(Way { points: vec![a, b], cells, free: 0.0 }), known.cloned());
        }
        // The route runs straight out of its ends for its bend radius (and the length of
        // what does not bend there, where it can: through cells no other route took) and
        // on between its bends for two of them (the arcs of both fit between), a cell to
        // spare.
        let straight = (2.0 * req.turn / self.cell).ceil() as usize + 1;
        let lead = |q: V3, i: usize, other: V3| {
            let limit = self.lead_limit(q, req.leave[i], other, req.leave[1 - i]);
            let run = |far: f32| self.lead(q, req.leave[i], limit, req.out[i], far, req, (far / self.cell).ceil() as usize);
            let free = |cells: &[usize]| cells.iter().all(|&idx| self.channel(idx, req) || (self.taken[idx] + req.half + 0.5 <= 0.0 && !self.fanned[idx]));
            match run(req.turn + req.straight[i]) {
                Some((cells, _, full)) if req.straight[i] > 0.0 && !(full && free(&cells)) => run(req.turn),
                way => way,
            }
        };
        let (lead_in, lead_out) = (lead(a, 0, b), lead(b, 1, a));
        // An end without a direction is left from the nearest passable cell; one the
        // route cannot leave straight on for its bend radius cannot be left at all.
        let mut ends = Ends { lead_in: Vec::new(), dir: 6, lead_out: Vec::new(), arrive: 6 };
        match lead_in {
            Some((cells, dir, true)) => (ends.lead_in, ends.dir) = (cells, dir),
            Some(_) => return (None, None),
            None if Space::axis_of(req.leave[0]).is_some() => return (None, None),
            None => match self.nearest_passable(a, req) {
                Some(idx) => ends.lead_in = vec![idx],
                None => return (None, None),
            },
        }
        match lead_out {
            Some((mut cells, dir, true)) => {
                cells.reverse();
                ends.arrive = dir ^ 1;
                ends.lead_out = cells;
            }
            Some(_) => return (None, None),
            None if Space::axis_of(req.leave[1]).is_some() => return (None, None),
            None => match self.nearest_passable(b, req) {
                Some(idx) => ends.lead_out = vec![idx],
                None => return (None, None),
            },
        }
        let mut costs = known.cloned();
        SEARCH.with_borrow_mut(|search| {
            // A way that came back to itself through a state taken up again (its way
            // there changed after the search went on from it): once more, taking up none.
            let way = match self.search(search, a, b, &ends, req, rules, straight, &mut costs, false) {
                Some(way) if self.way_meets_itself(&way.points, req) => self.search(search, a, b, &ends, req, rules, straight, &mut costs, true).filter(|w| !self.way_meets_itself(&w.points, req)),
                way => way,
            };
            (way, costs)
        })
    }

    /// The way a search took to `state`, into `own`: from the start `a` (out of the
    /// nozzle of its device, where the route comes out of one) along the way out of it
    /// and round the turns before the state (`corner`).
    fn way_to(&self, own: &mut OwnWay, corner: &[u32], state: usize, ends: &Ends, a: V3, req: &Request) {
        let points = &mut own.points;
        points.clear();
        points.push(self.centre(state / 7));
        let mut s = state;
        while corner[s] != u32::MAX {
            let from = corner[s] as usize;
            let (cf, cs) = (self.coords(from / 7), self.coords(s / 7));
            // A lane change: aside first, then on in the direction of the state.
            let along = (s % 7) / 2;
            if let Some(k) = (0..3).find(|&k| k != along && cf[k] != cs[k]) {
                let mut c = cf;
                c[k] = cs[k];
                points.push(self.centre(self.index(c)));
            }
            points.push(self.centre(from / 7));
            s = from;
        }
        points.push(self.centre(ends.lead_in[0]));
        points.push(a);
        if req.out[0] > 0.0 {
            points.push(sub(a, scale(req.leave[0], req.out[0])));
        }
        points.reverse();
        simplify_in_place(points);
        // The boxes round its stretches but the last, and round the bends at its corners
        // (between the corner and where the bend begins and ends).
        let n = points.len();
        own.boxes.clear();
        let bounds = |p: V3, q: V3| ([0, 1, 2].map(|k| p[k].min(q[k])), [0, 1, 2].map(|k| p[k].max(q[k])));
        for i in 0..n.saturating_sub(2) {
            own.boxes.push(bounds(points[i], points[i + 1]));
        }
        for i in 1..n.saturating_sub(1) {
            let (c, lu, lv) = (points[i], dist(points[i - 1], points[i]), dist(points[i], points[i + 1]));
            let r = req.turn.min(lu).min(lv);
            own.boxes.push(bounds(add(c, scale(sub(points[i - 1], c), r / lu)), add(c, scale(sub(points[i + 1], c), r / lv))));
        }
        own.known = true;
    }

    /// The way of a search so far (`own`, [`Space::way_to`]) going on through `new`,
    /// and, where that brings it to its goal, along the way into the end `b`, comes
    /// back to itself ([`meets_itself`]).
    fn meets_own_way(&self, own: &OwnWay, new: &[V3], end: Option<(&Ends, V3)>, req: &Request) -> bool {
        let way = &own.points;
        let n = way.len();
        if n < 2 || n + new.len() + end.map_or(0, |(e, _)| e.lead_out.len()) < 4 {
            return false;
        }
        // Only where the way on (with the bend into it) comes near one of the stretches
        // or bends before the last stretch: next to that one it lies anyway.
        let apart = own_room(req);
        let last = way[n - 1];
        let (mut lo, mut hi) = (last, last);
        let mut grow = |q: V3| {
            for k in 0..3 {
                (lo[k], hi[k]) = (lo[k].min(q[k]), hi[k].max(q[k]));
            }
        };
        let back = sub(way[n - 2], last);
        let turns = new.first().is_none_or(|q| {
            let on = sub(*q, last);
            (0..3).any(|k| (back[(k + 1) % 3] * on[(k + 2) % 3] - back[(k + 2) % 3] * on[(k + 1) % 3]).abs() > 1e-3)
        });
        if turns {
            let l = dist(way[n - 2], last);
            grow(add(last, scale(back, req.turn.min(l) / l)));
        }
        for q in new {
            grow(*q);
        }
        if let Some((ends, b)) = end {
            for &i in &ends.lead_out[1..] {
                grow(self.centre(i));
            }
            grow(b);
        }
        // (Into its end the way may come back beside the stretch it just ran: an end
        // point beside the cell the way reaches it in, behind the stretch into that.)
        if end.is_none() && !own.boxes.iter().any(|(blo, bhi)| (0..3).all(|k| blo[k] <= hi[k] + apart && bhi[k] >= lo[k] - apart)) {
            return false;
        }
        let mut points = way.clone();
        points.extend_from_slice(new);
        if let Some((ends, b)) = end {
            points.extend(ends.lead_out[1..].iter().map(|&i| self.centre(i)));
            points.push(b);
            if req.out[1] > 0.0 {
                points.push(sub(b, scale(req.leave[1], req.out[1])));
            }
        }
        simplify_in_place(&mut points);
        meets_itself(&points, req.turn, apart, n.saturating_sub(2)).is_some()
    }

    /// The way along `points` from end to end of a request, out of the nozzles of the
    /// devices at its ends where it comes out of them, comes back to itself.
    fn way_meets_itself(&self, points: &[V3], req: &Request) -> bool {
        let mut all = Vec::with_capacity(points.len() + 2);
        for (i, q) in [points.first(), points.last()].into_iter().enumerate() {
            if i == 1 {
                all.extend_from_slice(points);
            }
            if let Some(q) = q.filter(|_| req.out[i] > 0.0) {
                all.push(sub(*q, scale(req.leave[i], req.out[i])));
            }
        }
        simplify_in_place(&mut all);
        meets_itself(&all, req.turn, own_room(req), 0).is_some()
    }

    /// The A* search of [`Space::route`] with the arrays of `search`, from the start to
    /// the goal of `ends`: a turn is made only where its bend has room, and followed by
    /// `straight` cells straight on (one at least), unless the way changes lanes with an
    /// S-bend (a turn back into the direction it came within fewer cells, then straight
    /// on); the way out of the start and into the goal is given by `ends`, the goal
    /// reached heading along the way into the end. The way keeps apart from itself as
    /// from the other routes: no state is reached along a way that comes back to itself
    /// there ([`meets_itself`]); `strict`: a state the search went on from is not taken
    /// up again more cheaply (the ways through it stay as they were checked). It takes
    /// the costs to the goal from `costs` where known, otherwise works them out and
    /// keeps them there.
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    fn search(&self, search: &mut Search, a: V3, b: V3, ends: &Ends, req: &Request, rules: &RoutingRules, straight: usize, costs: &mut Option<GoalCosts>, strict: bool) -> Option<Way> {
        let (start, goal) = (ends.lead_in[ends.lead_in.len() - 1], ends.lead_out[0]);
        // States: cell × direction it was entered in (6: none).
        let run = search.start(self.block.len());
        // The costs known lead to their own goal: from this one they are less by the
        // cost from here to there (at least `reach` where it is not known).
        let (reach, offset) = match costs {
            Some(known) => {
                for &(idx, c) in &known.cells {
                    (search.to_goal[idx as usize], search.settled[idx as usize]) = (c, run);
                }
                let offset = if known.goal == goal { 0.0 } else if search.settled[goal] == run { search.to_goal[goal] } else { known.reach };
                (known.reach, offset)
            }
            None => {
                let (reach, cells) = self.costs_to_goal(search, run, start, goal, req, rules);
                // The start not reached even without turns: there is no way.
                let reached = search.settled[start] == run;
                if cells.len() <= KEEP_COSTS {
                    *costs = Some(GoalCosts { goal, cells: cells.into_iter().map(|i| (i as u32, search.to_goal[i])).collect(), reach });
                }
                if !reached {
                    return None;
                }
                (reach, 0.0)
            }
        };
        let Search { best, prev, corner, closed, stamp, to_goal, settled, runs, run_stamp, pass, pass_stamp, turn_known, turn_ok, turn_stamp, jogs, .. } = search;
        if strict {
            closed.fill(0);
        }
        let mut memo = Memo { pass, pass_stamp, runs, run_stamp, turn_known, turn_ok, turn_stamp, jogs, run };
        let mut heap = BinaryHeap::new();
        let gc = self.coords(goal);
        let least = self.least_step();
        // Lower bound of the rest: the cost of the cells to the goal (at least `reach`
        // where it is not known) and the turns, one fewer than the axes it still lies
        // apart on when heading towards it along one of them.
        let h = |state: usize| {
            let (idx, dir) = (state / 7, state % 7);
            let c = self.coords(idx);
            let apart = (0..3).filter(|&i| c[i] != gc[i]).count();
            let towards = dir < 6 && {
                let axis = dir / 2;
                if dir % 2 == 1 { c[axis] < gc[axis] } else { c[axis] > gc[axis] }
            };
            let turns = if apart == 0 { 0 } else if dir == 6 || towards { apart - 1 } else { apart };
            let known = if settled[idx] == run { to_goal[idx] } else { reach } - offset;
            let cells = known.max((0..3).map(|i| c[i].abs_diff(gc[i])).sum::<usize>() as f32 * self.cell * least);
            cells + turns as f32 * req.turn
        };
        let key = |g: f32, state: usize| Reverse(((g + h(state)).to_bits(), state));
        // The way out of the start costs its cells.
        let first = start * 7 + ends.dir;
        let g0 = ends.lead_in.windows(2).map(|w| self.step_cost(&mut memo, w[0], w[1], ends.dir, req, rules).unwrap_or(0.0)).sum::<f32>();
        (best[first], prev[first], corner[first], stamp[first]) = (g0, u32::MAX, u32::MAX, run);
        heap.push(key(g0, first));
        let jump = straight.max(1);
        let mut found = None;
        let mut own = OwnWay::default();
        while let Some(Reverse(popped)) = heap.pop() {
            let state = popped.1;
            let (idx, dir) = (state / 7, state % 7);
            let g = best[state];
            // A state reached again more cheaply was expanded with its better cost.
            if key(g, state).0 != popped {
                continue;
            }
            // (Straight on into the end from there, not through a bundle across its way.)
            if idx == goal && (ends.arrive == 6 || dir == ends.arrive) && (ends.lead_out.len() < 2 || self.through(idx, dir, dir, req).is_some()) {
                found = Some(state);
                break;
            }
            if strict {
                closed[state / 64] |= 1 << (state % 64);
            }
            // The way to this state is worked out when a way on from it is first checked.
            own.known = false;
            // A state reached more cheaply than before, from this one: on through the
            // points `$new` (the corners of the way on and where it ends), its last turn
            // at the state `$corner`; not where the way would come back to itself.
            macro_rules! relax {
                ($ns:expr, $ng:expr, $corner:expr, $new:expr) => {{
                    let (ns, ng): (usize, f32) = ($ns, $ng);
                    if (stamp[ns] != run || ng < best[ns]) && !(strict && closed[ns / 64] >> (ns % 64) & 1 == 1) {
                        if !own.known {
                            self.way_to(&mut own, corner, state, ends, a, req);
                        }
                        let done = ns / 7 == goal && (ends.arrive == 6 || ns % 7 == ends.arrive);
                        if !self.meets_own_way(&own, $new, done.then_some((ends, b)), req) {
                            (best[ns], prev[ns], corner[ns], stamp[ns]) = (ng, state as u32, $corner, run);
                            heap.push(key(ng, ns));
                        }
                    }
                }};
            }
            // The state is known already at no more than this cost: no way through
            // here, which costs at least that, improves it.
            macro_rules! settled_under {
                ($ns:expr, $floor:expr) => {{
                    let (ns, floor): (usize, f32) = ($ns, $floor);
                    stamp[ns] == run && best[ns] <= floor
                }};
            }
            for nd in 0..6 {
                if nd == dir {
                    // Straight on, one cell.
                    if let Some((ni, cost)) = self.step(idx, nd).and_then(|ni| self.step_on(&mut memo, dir, idx, ni, nd, req, rules).map(|c| (ni, c))) {
                        relax!(ni * 7 + nd, g + cost, corner[state], &[self.centre(ni)]);
                    }
                    continue;
                }
                if dir < 6 && nd == dir ^ 1 {
                    continue; // no way back
                }
                // A turn (none at a start without direction), then straight on for
                // `jump` cells (or to the goal, heading into its end), where all of them
                // are open: where its bend has room, otherwise only as the first half of
                // a lane change, whose S-bend is checked as a whole.
                let turn_ok = dir == 6 || self.turn_memo(&mut memo, idx, dir, nd, req);
                // At the goal a turn into the way into the end: the last corner lies where
                // that way begins, as the first one may where the way out of the start ends.
                // (The second half of its bend runs along that way, which is open.)
                if idx == goal && nd == ends.arrive && dir < 6 {
                    if let Some(through) = self.through(idx, dir, nd, req).filter(|_| turn_ok || self.arc_room(self.centre(idx), unit(dir), unit(nd), req.turn, std::f32::consts::FRAC_PI_4, req)) {
                        relax!(goal * 7 + nd, g + req.turn + through, state as u32, &[]);
                    }
                    continue;
                }
                let run_cells = if dir < 6 { jump } else { 1 };
                let (mut at, mut ng) = (idx, g + if dir < 6 { req.turn } else { 0.0 });
                for k in 1..=run_cells {
                    // (Round the corner at the state's cell, then straight on.)
                    let from = if k == 1 { dir } else { nd };
                    let Some((ni, cost)) = self.step(at, nd).and_then(|ni| self.step_on(&mut memo, from, at, ni, nd, req, rules).map(|c| (ni, c))) else {
                        at = usize::MAX;
                        break;
                    };
                    ng += cost;
                    at = ni;
                    if at == goal {
                        // Heading into the end the run ends here; across it, it runs on.
                        if ends.arrive == 6 || nd == ends.arrive {
                            break;
                        }
                        continue;
                    }
                    // The goal beside the run, fewer cells aside than a run, back in the
                    // direction it came (the way into the end running on): a lane change
                    // with an S-bend into it.
                    if let Some((sd, k2)) = (straight > 1 && dir < 6).then(|| self.beside(at, nd, goal, straight - 1)).flatten() {
                        if sd == dir && (ends.arrive == 6 || sd == ends.arrive) && self.jog_memo(&mut memo, idx, dir, nd, k, req) {
                            let (mut c, mut cost) = (at, ng + req.turn);
                            for j in 0..k2 {
                                let from = if j == 0 { nd } else { sd };
                                match self.step(c, sd).and_then(|ni| self.step_on(&mut memo, from, c, ni, sd, req, rules).map(|x| (ni, x))) {
                                    Some((ni, x)) => (c, cost) = (ni, cost + x),
                                    None => break,
                                }
                            }
                            if c == goal {
                                relax!(goal * 7 + sd, cost, state as u32, &[self.centre(at), self.centre(goal)]);
                            }
                        }
                    }
                    if dir < 6 && k < straight && self.jog_memo(&mut memo, idx, dir, nd, k, req) {
                        // Fewer cells aside than a run, then back into the direction it
                        // came and a run: a lane change with an S-bend.
                        // The run lands `jump` cells on (unless it ends at the goal
                        // before): known cheaper already, it is not looked at.
                        let floor = ng + req.turn + jump as f32 * self.cell * least;
                        if self.beyond(at, dir, jump).is_some_and(|end| settled_under!(end * 7 + dir, floor)) && !self.on_line(at, dir, goal, jump) {
                            continue;
                        }
                        if let Some((fwd, fg)) = self.through(at, nd, dir, req).and_then(|through| self.run_memo(&mut memo, at, dir, jump, goal, ends.arrive, req, rules).map(|(fwd, fg)| (fwd, fg + through))) {
                            relax!(fwd * 7 + dir, ng + req.turn + fg, state as u32, &[self.centre(at), self.centre(fwd)]);
                        }
                    }
                }
                if at != usize::MAX && turn_ok {
                    relax!(at * 7 + nd, ng, state as u32, &[self.centre(at)]);
                }
            }
        }
        let mut state = found?;
        // The cells of the way: the runs between the states filled in (a step aside
        // first, then the run in the direction the state was entered in).
        let mut cells: Vec<usize> = vec![state / 7];
        while prev[state] != u32::MAX {
            let from = prev[state] as usize;
            let (ca, cb) = (self.coords(from / 7), self.coords(state / 7));
            let along = (state % 7) / 2;
            let aside = (0..3).find(|&k| k != along && ca[k] != cb[k]);
            let mut c = cb;
            for axis in [Some(along), aside].into_iter().flatten() {
                while c[axis] != ca[axis] {
                    c[axis] = if ca[axis] < cb[axis] { c[axis] - 1 } else { c[axis] + 1 };
                    cells.push(self.index(c));
                }
            }
            state = from;
        }
        cells.reverse();
        let mut all: Vec<usize> = ends.lead_in[..ends.lead_in.len() - 1].to_vec();
        all.extend(cells);
        all.extend_from_slice(&ends.lead_out[1..]);
        let mut points = vec![a];
        points.extend(all.iter().map(|&i| self.centre(i)));
        points.push(b);
        let points = simplify(points);
        let free = all.iter().filter(|&&i| !self.channel(i, req)).count() as f32 * self.cell;
        Some(Way { points, cells: all, free })
    }

    /// [`Space::jog_room`], remembered for the search.
    fn jog_memo(&self, memo: &mut Memo, idx: usize, dir: usize, aside: usize, cells: usize, req: &Request) -> bool {
        let key = (idx as u32, dir as u8, aside as u8, cells as u8);
        if let Some(&ok) = memo.jogs.get(&key) {
            return ok;
        }
        let ok = self.jog_room(idx, dir, aside, cells, req);
        memo.jogs.insert(key, ok);
        ok
    }

    /// [`Space::turn_room`], remembered for the search.
    fn turn_memo(&self, memo: &mut Memo, idx: usize, from: usize, to: usize, req: &Request) -> bool {
        if memo.turn_stamp[idx] != memo.run {
            (memo.turn_known[idx], memo.turn_ok[idx], memo.turn_stamp[idx]) = (0, 0, memo.run);
        }
        let bit = 1u64 << (from * 6 + to);
        if memo.turn_known[idx] & bit == 0 {
            memo.turn_known[idx] |= bit;
            if self.turn_room(idx, from, to, req) {
                memo.turn_ok[idx] |= bit;
            }
        }
        memo.turn_ok[idx] & bit != 0
    }

    /// A run of `cells` cells from `at` in direction `dir` (fewer up to the `goal` where
    /// it heads into its end, `arrive`), where all of them are open: the cell it ends
    /// at and what its cells cost (remembered for the search).
    #[allow(clippy::too_many_arguments)]
    fn run_memo(&self, memo: &mut Memo, at: usize, dir: usize, cells: usize, goal: usize, arrive: usize, req: &Request, rules: &RoutingRules) -> RunEnd {
        let key = at * 6 + dir;
        if memo.run_stamp[key] != memo.run {
            let (mut end, mut g) = (at, 0.0);
            let mut open = true;
            for k in 0..cells {
                // (Out of `at` round a corner, which the search looks at; then straight on.)
                let from = if k == 0 { 6 } else { dir };
                let Some((ni, cost)) = self.step(end, dir).and_then(|ni| self.step_on(memo, from, end, ni, dir, req, rules).map(|c| (ni, c))) else {
                    open = false;
                    break;
                };
                g += cost;
                end = ni;
                if end == goal && (arrive == 6 || dir == arrive) {
                    break;
                }
            }
            memo.runs[key] = if open { (end as u32, g) } else { (u32::MAX, 0.0) };
            memo.run_stamp[key] = memo.run;
        }
        let (e, c) = memo.runs[key];
        (e != u32::MAX).then_some((e as usize, c))
    }

    /// The costs from the cells to `goal` without turns and without the other routes
    /// (Dijkstra backwards: they only make the way longer), until the one of `start` is
    /// known. Gives the
    /// highest known cost (the other cells cost at least as much) and the cells known.
    fn costs_to_goal(&self, search: &mut Search, run: u32, start: usize, goal: usize, req: &Request, rules: &RoutingRules) -> (f32, Vec<usize>) {
        let Search { to_goal, reached, settled, .. } = search;
        let mut heap = BinaryHeap::new();
        (to_goal[goal], reached[goal]) = (0.0, run);
        heap.push(Reverse((0.0f32.to_bits(), goal)));
        let mut reach = 0.0;
        let mut known = Vec::new();
        while let Some(Reverse((d, idx))) = heap.pop() {
            if settled[idx] == run {
                continue;
            }
            settled[idx] = run;
            known.push(idx);
            reach = f32::from_bits(d);
            if idx == start {
                break;
            }
            // Entering this cell from a neighbour costs its factor.
            for nd in 0..6 {
                let Some(ni) = self.step(idx, nd) else { continue };
                if settled[ni] == run || !self.open_for(ni, req) || (nd / 2 == 0 && !self.crossing_ok(ni, idx, req.half)) {
                    continue;
                }
                let nd = reach + self.cell * self.factor(idx, nd / 2, req, rules);
                if reached[ni] != run || nd < to_goal[ni] {
                    (to_goal[ni], reached[ni]) = (nd, run);
                    heap.push(Reverse((nd.to_bits(), ni)));
                }
            }
        }
        (reach, known)
    }

    /// The cross-sections in the routing paths and in the stretches of the cable ducts,
    /// for [`Space::full_as`].
    pub fn loads(&self) -> Vec<f32> {
        self.paths.iter().map(|p| p.used).chain(self.sections.iter().map(|s| s.used)).collect()
    }

    /// For a route of cross-section `area`, the routing paths and the stretches of the
    /// cable ducts are full or not as they were with the cross-sections `before` in them
    /// ([`Space::loads`]).
    pub fn full_as(&self, before: &[f32], area: f32) -> bool {
        let full = |used: f32, capacity: f32| capacity > 0.0 && used + area > capacity;
        let now = self.paths.iter().map(|p| (p.used, p.capacity)).chain(self.sections.iter().map(|s| (s.used, s.capacity)));
        before.len() == self.paths.len() + self.sections.len() && now.zip(before).all(|((used, capacity), &old)| full(old, capacity) == full(used, capacity))
    }

    /// Where a route passes its control point `q`: the centre of the cell of `q`, where
    /// that cell lies in the space and has room for the request (apart from the routes
    /// before it); `None` where it does not.
    pub fn control_cell(&self, q: V3, req: &Request) -> Option<V3> {
        self.cell_of(q).filter(|&i| self.passable(i, req)).map(|i| self.centre(i))
    }

    /// A way that was routed before (frozen) is still possible: its cells are passable
    /// (also those of a duct closed since) and it does not cross a wall outside the passages.
    pub fn still_free(&self, points: &[V3], req: &Request) -> bool {
        let cells = self.cells_along(points);
        // The ends may lie in the walls (cable glands) or in their devices.
        let inner = if cells.len() > 2 { &cells[1..cells.len() - 1] } else { &[][..] };
        let passable = |i: usize| self.level_as(if self.block[i] == CLOSED { 0 } else { self.block[i] }, i, req, true) != NO;
        inner.iter().all(|&i| passable(i)) && cells.windows(2).all(|w| self.coords(w[0])[0] == self.coords(w[1])[0] || self.crossing_ok(w[0], w[1], req.half))
    }

    /// What the set lengths of the routing paths add to the length of a route along
    /// `points` (negative where a path is set shorter than drawn), and at which of its
    /// corners it stays in one such path: its set length holds the bends there. The way
    /// along a path counts, not the way across it.
    pub fn set_lengths(&self, points: &[V3], req: &Request) -> (f32, Vec<usize>) {
        let (mut more, mut corners) = (0.0, Vec::new());
        if self.paths.iter().all(|p| p.stretch == 1.0) {
            return (more, corners);
        }
        // The path the stretch before ran into its end in.
        let mut before = None;
        for (i, s) in points.windows(2).enumerate() {
            let (d, len) = (sub(s[1], s[0]), dist(s[0], s[1]));
            if len < 1e-3 {
                continue;
            }
            // The shares of the stretch in the paths, the first path where they overlap (as
            // with their cells).
            let mut taken: Vec<(f32, f32)> = Vec::new();
            let (mut first, mut last) = (None, None);
            for (pi, path) in self.paths.iter().enumerate() {
                let set = path.stretch != 1.0 && path.takes(req);
                for l in path.line.windows(2) {
                    let Some((t0, t1)) = beside_segment(s[0], d, l[0], l[1], path.reach + 1e-3) else { continue };
                    let on = sub(l[1], l[0]);
                    let along = (dot(d, on) / (len * dist(l[0], l[1]))).abs();
                    if along < 0.05 {
                        continue;
                    }
                    for (a, b) in left_of((t0, t1), &taken) {
                        if set {
                            more += (b - a) * len * (along * path.stretch - 1.0);
                            first = first.or((a * len < self.cell).then_some(pi));
                            last = last.or(((1.0 - b) * len < self.cell).then_some(pi));
                        }
                    }
                    taken.push((t0, t1));
                }
            }
            if before.is_some() && before == first {
                corners.push(i);
            }
            before = last;
        }
        (more, corners)
    }

    /// A route laid by hand along the polyline `points` (at any angle, not along the
    /// cells) keeps half its thickness clear of what blocks the space: worked out from the
    /// solids themselves. Near an end of the route the clearance round an item does not
    /// count; the items the route ends at block it only farther from its ends. `lead`: the
    /// first and the last stretch come out of an end of the route (through the wall at a
    /// cable gland, out of the box of the device).
    pub(super) fn line_clear(&self, points: &[V3], lead: [bool; 2], req: &Request) -> bool {
        let inside = |q: V3| self.cell_of(q).is_some_and(|i| self.column[self.coords(i)[0]] != usize::MAX);
        if points.len() < 2 || !points.iter().all(|q| inside(*q)) {
            return false;
        }
        let cells = self.cells_along(points);
        if cells.iter().any(|&i| self.reserved[i] != 0 && self.reserved[i] & req.class.bit() == 0) {
            return false;
        }
        // Not through a closed duct, but where the route ends beside one.
        if cells.iter().any(|&i| self.block[i] == CLOSED && !self.near_point(self.centre(i), req)) {
            return false;
        }
        let grown = |lo: V3, hi: V3, by: f32| (lo.map(|v| v - by), hi.map(|v| v + by));
        let last = points.len() - 2;
        points.windows(2).enumerate().all(|(k, s)| {
            let (a, b) = (s[0], s[1]);
            let length = dist(a, b);
            if length < 1e-3 {
                return true;
            }
            let at = |t: f32| add(a, scale(sub(b, a), t));
            let first = lead[0] && k == 0;
            let end = lead[1] && k == last;
            let solid = |x: &Solid| match x {
                Solid::Box { lo, hi, owner } => {
                    let own = *owner != 0 && req.ignore.contains(owner);
                    let Some((t0, t1)) = segment_in_box(a, b, grown(*lo, *hi, req.half - 0.05)) else { return true };
                    // Out of the box of the device it begins or ends at.
                    if own && ((first && t0 <= 0.0) || (end && t1 >= 1.0)) {
                        return true;
                    }
                    if *owner == 0 {
                        // Through the wall it comes in by, no farther.
                        let wall = req.half + self.cell;
                        return (first && t0 <= 0.0 && t1 * length <= wall) || (end && t1 >= 1.0 && (1.0 - t0) * length <= wall);
                    }
                    if !(self.near_point(at(t0), req) && self.near_point(at(t1), req)) {
                        return false;
                    }
                    own || segment_in_box(a, b, grown(*lo, *hi, (req.half - self.clearance - 0.05).min(-0.05))).is_none()
                }
                Solid::Room { plan, origin, height } => {
                    let n = (length / (self.cell * 0.5)).ceil().max(1.0) as usize;
                    (0..=n).all(|i| {
                        let q = at(i as f32 / n as f32);
                        let c = sub(q, *origin);
                        ((first || end) && self.near_point(q, req)) || c[1].min(height - c[1]).min(plan_distance(plan, [c[0], c[2]])) >= req.half - 0.05
                    })
                }
            };
            self.solids.iter().all(solid) && self.ducts.iter().enumerate().all(|(i, d)| self.duct_line(i, d, a, b, req))
        })
    }

    /// The bend radii of the corners of a way laid with `least` where it has no room for `radius` somewhere: at each
    /// corner as much of `radius` as it has room for, clear of everything and no farther out of the cable ducts.
    pub(super) fn bend_radii(&self, points: &[V3], least: f32, radius: f32, req: &Request) -> Vec<f32> {
        let mut radii = corner_radii(points, least);
        let last = points.len().saturating_sub(1);
        // How much of the stretches beside it a bend takes for each mm of its radius.
        let turns: Vec<f32> = (0..=last).map(|i| if i == 0 || i >= last { 0.0 } else { (dot(norm(sub(points[i], points[i - 1])), norm(sub(points[i + 1], points[i]))).clamp(-1.0, 1.0).acos() / 2.0).tan() }).collect();
        for share in [0.5, 0.75, 1.0] {
            let wide = share * radius;
            for i in 1..last {
                let room = |j: usize| {
                    let straight = if j == 0 { req.straight[0] } else if j == last { req.straight[1] } else { radii[j] * turns[j] };
                    dist(points[i], points[j]) - straight
                };
                let off = wide * turns[i];
                if wide <= radii[i] || turns[i] < 1e-3 || turns[i] > 5.0 || off > room(i - 1).min(room(i + 1)) {
                    continue;
                }
                let [a, b] = [i - 1, i + 1].map(|j| add(points[i], scale(norm(sub(points[j], points[i])), off)));
                let arc = |n: f32| (0..=6).map(|k| k as f32 / 6.0).map(|s| add(add(scale(a, (1.0 - s).powf(n)), scale(points[i], 1.0 - (1.0 - s).powf(n) - s.powf(n))), scale(b, s.powf(n)))).collect::<Vec<V3>>();
                // (Nearly a circle.)
                let arc = arc(1.75);
                let bare = |way: &[V3]| length(way) - self.in_ducts(way);
                if bare(&arc) <= bare(&[a, points[i], b]) + 1.0 && self.line_clear(&arc, [false; 2], req) {
                    radii[i] = wide;
                }
            }
        }
        radii
    }

    /// Where a route (half thickness `half`) from `a` to `b` may pass what stands between
    /// them along `axis`: in front of it or behind it, and in a cable duct over the rim of
    /// its walls. Nearest to them first.
    pub(super) fn levels(&self, a: V3, b: V3, axis: usize, half: f32) -> Vec<f32> {
        let touches = |lo: V3, hi: V3| (0..3).all(|k| k == axis || (a[k].min(b[k]) <= hi[k] + half && a[k].max(b[k]) >= lo[k] - half));
        let mut out = Vec::new();
        for x in &self.solids {
            if let Solid::Box { lo, hi, owner } = x {
                if *owner != 0 && touches(*lo, *hi) {
                    out.extend([lo[axis] - half - 0.1, hi[axis] + half + 0.1]);
                }
            }
        }
        for d in self.ducts.iter().filter(|d| touches(d.lo, d.hi)) {
            if d.depth == axis {
                let at = |height: f32| if d.down { d.hi[axis] - height } else { d.lo[axis] + height };
                out.extend([at(d.rim + half + 0.5), at((d.rim + d.top) / 2.0)]);
            } else if d.axis != axis {
                // Along it between its walls.
                out.push((d.lo[axis] + d.hi[axis]) / 2.0);
            }
            out.extend([d.lo[axis] - half - 0.1, d.hi[axis] + half + 0.1]);
        }
        // Between two points in the same duct it stays in that, whatever stands beside it: past
        // both of them up to its wall for the room of a bend.
        let around: Vec<&DuctBox> = self.ducts.iter().filter(|d| d.holds(a, -0.1) && d.holds(b, -0.1)).collect();
        out.retain(|v| around.is_empty() || around.iter().any(|d| *v >= d.lo[axis] && *v <= d.hi[axis]));
        let past = |v: &f32| *v < a[axis].min(b[axis]) || *v > a[axis].max(b[axis]);
        out.extend(around.iter().filter(|d| axis == 3 - d.axis - d.depth).flat_map(|d| [d.lo[axis] + half + 0.1, d.hi[axis] - half - 0.1]).filter(past));
        let off = |v: &f32| (v - a[axis]).abs().min((v - b[axis]).abs());
        out.sort_by(|x, y| off(x).total_cmp(&off(y)));
        out.dedup_by(|x, y| (*x - *y).abs() < 0.5);
        out.truncate(8);
        out
    }

    /// The cable duct `q` lies in between its walls (not in a slot of one) and `other` does not.
    fn duct_of_point(&self, q: V3, other: V3) -> Option<&DuctBox> {
        self.ducts.iter().find(|d| d.holds(q, 1.0) && !d.holds(other, -0.1))
    }

    /// Both points lie in the same cable duct.
    pub(super) fn in_one_duct(&self, a: V3, b: V3) -> bool {
        self.ducts.iter().any(|d| d.holds(a, -0.1) && d.holds(b, -0.1))
    }

    /// How far a route along `points` runs in cable ducts.
    pub(super) fn in_ducts(&self, points: &[V3]) -> f32 {
        let inside = |s: &[V3]| {
            let n = (dist(s[0], s[1]) / self.cell).ceil().max(1.0) as usize;
            let within = |i: &usize| { let q = add(s[0], scale(sub(s[1], s[0]), (*i as f32 + 0.5) / n as f32)); self.ducts.iter().any(|d| d.holds(q, 0.0)) };
            dist(s[0], s[1]) * (0..n).filter(within).count() as f32 / n as f32
        };
        points.windows(2).map(inside).sum()
    }

    /// Where a route (half thickness `half`) from `from` goes into the cable duct its point `q`
    /// lies in: before the slot next to where it comes from, and behind that between the walls;
    /// level with the point (true), or along one of the walls for the room of a bend at it.
    pub(super) fn duct_entries(&self, from: V3, q: V3, half: f32) -> Vec<([V3; 2], bool)> {
        let Some(d) = self.duct_of_point(q, from) else { return Vec::new() };
        let side = 3 - d.axis - d.depth;
        let len = d.hi[d.axis] - d.lo[d.axis];
        let along = d.lo[d.axis] + super::manual::slot_near(len, from[d.axis] - d.lo[d.axis]);
        let height = d.height(q).max(d.rim + half + 0.5).min(d.top - half);
        let place = |across: f32| {
            let mut v = q;
            v[d.axis] = along;
            v[side] = across;
            v[d.depth] = if d.down { d.hi[d.depth] - height } else { d.lo[d.depth] + height };
            v
        };
        let walls = [(d.lo[side], -1.0, from[side] <= q[side]), (d.hi[side], 1.0, from[side] >= q[side])];
        let within = [(q[side], true), (d.lo[side] + half + 0.1, false), (d.hi[side] - half - 0.1, false)];
        walls.into_iter().filter(|w| w.2).flat_map(|(wall, out, _)| within.map(|(to, level)| ([place(wall + out * (half + 0.1)), place(to)], level))).collect()
    }

    /// How far a route along `points` runs close beside the cable duct one of its ends lies in,
    /// along it instead of in it.
    pub(super) fn along_duct(&self, points: &[V3]) -> f32 {
        let (a, b) = (points[0], points[points.len() - 1]);
        let Some(d) = self.duct_of_point(b, a).or_else(|| self.duct_of_point(a, b)) else { return 0.0 };
        let beside = |s: &[V3]| {
            // The part of it between the ends of the duct: before them it is not beside it.
            let run = s[1][d.axis] - s[0][d.axis];
            if run.abs() <= 0.9 * dist(s[0], s[1]) {
                return 0.0;
            }
            let at = |v: f32| ((v - s[0][d.axis]) / run).clamp(0.0, 1.0);
            let (t0, t1) = (at(d.lo[d.axis]), at(d.hi[d.axis]));
            let middle = add(s[0], scale(sub(s[1], s[0]), 0.5 * (t0 + t1)));
            if d.holds(middle, -self.cell) && !d.holds(middle, 0.0) { (t1 - t0).abs() * dist(s[0], s[1]) } else { 0.0 }
        };
        points.windows(2).map(beside).sum()
    }

    /// The stretch from `a` to `b` keeps off the cable duct `d` (number `i`), or runs in
    /// it between its base and its cover, coming in and out through the slots of its walls,
    /// its ends or another duct that opens into it.
    fn duct_line(&self, i: usize, d: &DuctBox, a: V3, b: V3, req: &Request) -> bool {
        let (half, dir) = (req.half, norm(sub(b, a)));
        let Some((o0, o1)) = segment_in_box(a, b, (d.lo.map(|v| v - half + INTO_WALL), d.hi.map(|v| v + half - INTO_WALL))) else { return true };
        let at = |t: f32| add(a, scale(sub(b, a), t));
        let side = 3 - d.axis - d.depth;
        let in_other = |q: V3| self.ducts.iter().enumerate().any(|(j, o)| j != i && (0..3).all(|k| q[k] >= o.lo[k] - 1.0 && q[k] <= o.hi[k] + 1.0));
        let within = |q: V3, floor: f32| d.height(q) >= floor + half - INTO_WALL && d.height(q) <= d.top - half + INTO_WALL;
        let Some((u0, u1)) = segment_in_box(a, b, (d.lo.map(|v| v - 1e-3), d.hi.map(|v| v + 1e-3))) else {
            // Away from it, out of a slot in whose mouth it begins or ends.
            let mouth = |q: V3| {
                let on_wall = (q[side] - d.lo[side]).abs().min((q[side] - d.hi[side]).abs()) < 0.01;
                on_wall && q[d.axis] >= d.lo[d.axis] && q[d.axis] <= d.hi[d.axis] && within(q, d.rim) && dir[side].abs() >= 0.25
            };
            // Past it: only where the route comes up to its ends, or in another duct.
            return mouth(a) || mouth(b) || [o0, o1].iter().all(|t| self.near_point(at(*t), req) || in_other(at(*t)));
        };
        if req.kind != RouteKind::Wire && 2.0 * half > (d.hi[side] - d.lo[side]).min(d.top - d.base) {
            return false;
        }
        [u0, u1].iter().all(|&t| {
            let q = at(t);
            let in_wall = (q[side] - d.lo[side]).min(d.hi[side] - q[side]) < 0.5;
            let at_end = (q[d.axis] - d.lo[d.axis]).min(d.hi[d.axis] - q[d.axis]) < 0.5;
            if in_wall && !in_other(q) && !at_end {
                // Through a wall: over its rim and across it.
                return within(q, d.rim) && dir[side].abs() >= 0.25;
            }
            within(q, d.base)
        })
    }

    /// The insides of the cable ducts, as the 3D view lays the ways out in them.
    pub(super) fn channels(&self) -> Vec<super::bundles::Channel> {
        let inside = |d: &DuctBox| {
            let (mut lo, mut hi, side) = (d.lo, d.hi, 3 - d.axis - d.depth);
            (lo[side], hi[side]) = (lo[side] + d.base, hi[side] - d.base);
            (lo[d.depth], hi[d.depth]) = if d.down { (d.hi[d.depth] - d.top, d.hi[d.depth] - d.base) } else { (d.lo[d.depth] + d.base, d.lo[d.depth] + d.top) };
            let mut floor = [0.0; 3];
            floor[d.depth] = if d.down { -1.0 } else { 1.0 };
            super::bundles::Channel { inside: (lo, hi), floor, rim: d.rim - d.base, wall: d.base, from_floor: false }
        };
        self.ducts.iter().map(inside).collect()
    }

    /// Where a route along `points` runs through the walls of the cable ducts (not where another duct opens into the duct
    /// there, nor over its ends): the duct, which face of its walls (the outer ones first), and how far along the duct.
    fn through_walls(&self, points: &[V3]) -> Vec<(usize, usize, f32)> {
        let mut out = Vec::new();
        for (i, d) in self.ducts.iter().enumerate() {
            let side = 3 - d.axis - d.depth;
            let in_other = |q: V3| self.ducts.iter().enumerate().any(|(j, o)| j != i && (0..3).all(|k| q[k] >= o.lo[k] - 1.0 && q[k] <= o.hi[k] + 1.0));
            for s in points.windows(2) {
                for (face, wall) in [d.lo[side], d.hi[side], d.lo[side] + d.base, d.hi[side] - d.base].into_iter().enumerate() {
                    let (a, b) = (s[0][side] - wall, s[1][side] - wall);
                    if a * b >= 0.0 {
                        continue;
                    }
                    let q = add(s[0], scale(sub(s[1], s[0]), a / (a - b)));
                    let along = q[d.axis] > d.lo[d.axis] + 0.5 && q[d.axis] < d.hi[d.axis] - 0.5;
                    if along && d.height(q) > d.base && d.height(q) < d.top && !in_other(q) {
                        out.push((i, face, q[d.axis] - d.lo[d.axis]));
                    }
                }
            }
        }
        out
    }

    /// The width of the narrowest slot of a duct wall the route along `points` runs through.
    pub(super) fn narrowest_slot(&self, points: &[V3]) -> Option<f32> {
        let outer = self.through_walls(points).into_iter().filter(|w| w.1 < 2);
        outer.map(|(i, ..)| self.fingers(i)).filter(|(_, step)| *step > 0.0).map(|(finger, step)| step - finger).reduce(f32::min)
    }

    /// The fingers of the walls of the cable duct number `i` ([`panel::duct_fingers`]).
    fn fingers(&self, i: usize) -> (f32, f32) {
        let d = &self.ducts[i];
        panel::duct_fingers(d.hi[d.axis] - d.lo[d.axis])
    }

    /// A piece `way` of a route, moved aside from the way along `points`, runs no deeper into the fingers of the duct walls
    /// than that does where it goes through them, and stays in the slot one of the control points `at` lies in.
    pub(super) fn keeps_to_slots(&self, way: &[V3], points: &[V3], at: &[V3], half: f32) -> bool {
        let into = |i: usize, along: f32| {
            let (d, (finger, step)) = (&self.ducts[i], self.fingers(i));
            if step > 0.0 { ((along - super::manual::slot_near(d.hi[d.axis] - d.lo[d.axis], along)).abs() + half - (step - finger) / 2.0).max(0.0) } else { 0.0 }
        };
        // The control point lies in this wall, at the place `along`.
        let set = |i: usize, face: usize, along: f32| {
            let (d, (_, step)) = (&self.ducts[i], self.fingers(i));
            let side = 3 - d.axis - d.depth;
            let deep = |q: V3| if face.is_multiple_of(2) { q[side] - d.lo[side] } else { d.hi[side] - q[side] };
            at.iter().any(|q| (-1.0..=d.base + 1.0).contains(&deep(*q)) && (q[d.axis] - d.lo[d.axis] - along).abs() < step / 2.0)
        };
        let was = self.through_walls(points);
        self.through_walls(way).into_iter().all(|(i, face, along)| {
            let there = was.iter().filter(|w| (w.0, w.1) == (i, face)).min_by(|a, b| (a.2 - along).abs().total_cmp(&(b.2 - along).abs()));
            let same = |w: f32| (along - w).abs() < self.fingers(i).1 / 2.0;
            there.is_none_or(|w| into(i, along) <= into(i, w.2) + INTO_WALL && (same(w.2) || !set(i, face, w.2)))
        })
    }

    /// The point is the middle of a cell.
    pub(super) fn is_centre(&self, q: V3) -> bool {
        self.cell_of(q).is_some_and(|i| dist(self.centre(i), q) < 0.01)
    }

    /// Cells of the straight ways out of the ends of other routes ([`Space::keep_ways_out`])
    /// a route along `points` runs through.
    pub(super) fn in_ways_out(&self, points: &[V3], req: &Request) -> usize {
        self.cells_along(points).iter().filter(|&&i| self.way_out[i] && !self.channel(i, req) && !self.way_out_of(i, req)).count()
    }

    /// The way along `points` found by hand, with its cells and its length outside the
    /// channels.
    pub(super) fn way_along(&self, points: Vec<V3>, req: &Request) -> Way {
        let mut free = 0.0;
        for s in points.windows(2) {
            let length = dist(s[0], s[1]);
            let n = (length / (self.cell * 0.5)).ceil().max(1.0) as usize;
            let out = (0..n).filter(|i| !self.inside_channel(add(s[0], scale(sub(s[1], s[0]), (*i as f32 + 0.5) / n as f32)), req)).count();
            free += length * out as f32 / n as f32;
        }
        Way { cells: self.cells_along(&points), points, free }
    }

    /// Registers what runs through the cells: its class (segregation) and its
    /// cross-section in the routing paths it uses.
    pub fn occupy(&mut self, cells: &[usize], class: Class, area: f32) {
        let mut used: Vec<u16> = Vec::new();
        for &i in cells {
            self.occ[i] |= class.bit();
            if self.path[i] != 0 && !used.contains(&self.path[i]) {
                used.push(self.path[i]);
            }
        }
        for p in used {
            let pc = &mut self.paths[p as usize - 1];
            pc.used += area;
            pc.items += 1;
        }
    }

    /// Registers the cross-section of a route through the cells in the stretches of the
    /// cable ducts it runs through (once in each).
    pub fn load_ducts(&mut self, cells: &[usize], area: f32) {
        let mut seen: Vec<u32> = cells.iter().map(|&i| self.section[i]).filter(|&s| s != 0).collect();
        seen.sort_unstable();
        seen.dedup();
        for s in seen {
            self.sections[s as usize - 1].used += area;
        }
    }

    /// Recomputes the segregation zones: every cell within `distance` of a cell that
    /// classes run through.
    pub fn update_zones(&mut self, distance: f32) {
        let k = (distance / self.cell).ceil().max(0.0) as usize;
        let mut zone = self.occ.clone();
        for axis in 0..3 {
            let src = zone.clone();
            for (idx, &bits) in src.iter().enumerate() {
                if bits == 0 {
                    continue;
                }
                let c = self.coords(idx);
                let lo = c[axis].saturating_sub(k);
                let hi = (c[axis] + k).min(self.n[axis] - 1);
                for v in lo..=hi {
                    let mut nc = c;
                    nc[axis] = v;
                    let ni = self.index(nc);
                    zone[ni] |= bits;
                }
            }
        }
        self.zone = zone;
    }

    /// Classes routed through the cells (for checks).
    pub fn classes_at(&self, cells: &[usize]) -> u8 {
        cells.iter().fold(0, |m, &i| m | self.occ[i])
    }
}

/// A slab with rectangular `openings` ([y range], [z range]) cut out of it, as boxes.
fn cut_openings(slab: (V3, V3), openings: &[([f32; 2], [f32; 2])]) -> Vec<(V3, V3)> {
    let mut boxes = vec![slab];
    for &(y, z) in openings {
        let mut next = Vec::new();
        for (lo, hi) in boxes {
            if y[0] >= hi[1] || y[1] <= lo[1] || z[0] >= hi[2] || z[1] <= lo[2] {
                next.push((lo, hi));
                continue;
            }
            // Above and below the opening across the whole slab, beside it between.
            if y[0] > lo[1] {
                next.push((lo, [hi[0], y[0], hi[2]]));
            }
            if y[1] < hi[1] {
                next.push(([lo[0], y[1], lo[2]], hi));
            }
            let (ya, yb) = (y[0].max(lo[1]), y[1].min(hi[1]));
            if z[0] > lo[2] {
                next.push(([lo[0], ya, lo[2]], [hi[0], yb, z[0]]));
            }
            if z[1] < hi[2] {
                next.push(([lo[0], ya, z[1]], [hi[0], yb, hi[2]]));
            }
        }
        boxes = next;
    }
    boxes
}

/// Distance of a point from a box (0 inside).
fn box_distance(q: V3, lo: V3, hi: V3) -> f32 {
    let d = [0, 1, 2].map(|i| (lo[i] - q[i]).max(q[i] - hi[i]).max(0.0));
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// Distance of a point of a floor plan from its outline.
fn plan_distance(plan: &[[f32; 2]], q: [f32; 2]) -> f32 {
    let mut best = f32::INFINITY;
    for i in 0..plan.len() {
        let (a, b) = (plan[i], plan[(i + 1) % plan.len()]);
        let ab = [b[0] - a[0], b[1] - a[1]];
        let l2 = ab[0] * ab[0] + ab[1] * ab[1];
        let t = if l2 <= f32::EPSILON { 0.0 } else { (((q[0] - a[0]) * ab[0] + (q[1] - a[1]) * ab[1]) / l2).clamp(0.0, 1.0) };
        let p = [a[0] + ab[0] * t, a[1] + ab[1] * t];
        best = best.min((q[0] - p[0]).hypot(q[1] - p[1]));
    }
    best
}

/// The part `t0 .. t1` of the segment from `a` along `d` that lies beside the segment
/// `p`–`q` (not beyond its ends), within `r` of it, if any.
pub(super) fn beside_segment(a: V3, d: V3, p: V3, q: V3, r: f32) -> Option<(f32, f32)> {
    let (on, l) = (sub(q, p), dist(p, q));
    if l < 1e-3 {
        return None;
    }
    let on = scale(on, 1.0 / l);
    let w = sub(a, p);
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    // Between its ends: 0 <= (w + t d) · on <= l.
    let (at, step) = (dot(w, on), dot(d, on));
    if step.abs() > 1e-6 {
        let (u, v) = (-at / step, (l - at) / step);
        (t0, t1) = (t0.max(u.min(v)), t1.min(u.max(v)));
    } else if at < 0.0 || at > l {
        return None;
    }
    // Within r of its line: |w' + t d'| <= r, both across it.
    let (w, d) = (sub(w, scale(on, at)), sub(d, scale(on, step)));
    let (dd, wd, rest) = (dot(d, d), dot(w, d), dot(w, w) - r * r);
    if dd > 1e-6 {
        let root = wd * wd - dd * rest;
        if root < 0.0 {
            return None;
        }
        (t0, t1) = (t0.max((-wd - root.sqrt()) / dd), t1.min((-wd + root.sqrt()) / dd));
    } else if rest > 0.0 {
        return None;
    }
    (t1 - t0 > 1e-6).then_some((t0, t1))
}

/// What of the span `(a, b)` lies in none of the `taken` ones.
fn left_of((a, b): (f32, f32), taken: &[(f32, f32)]) -> Vec<(f32, f32)> {
    taken.iter().fold(vec![(a, b)], |left, &(t0, t1)| left.into_iter().flat_map(|(a, b)| [(a, b.min(t0)), (a.max(t1), b)]).filter(|(a, b)| b - a > 1e-6).collect())
}

/// Unit vector of a direction (axis × 2 + 1 for up).
fn unit(dir: usize) -> V3 {
    let mut v = [0.0; 3];
    v[dir / 2] = if dir % 2 == 1 { 1.0 } else { -1.0 };
    v
}

pub fn dist_to_segment(q: V3, a: V3, b: V3) -> f32 {
    let ab = sub(b, a);
    let l2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    let t = if l2 <= f32::EPSILON { 0.0 } else { (((q[0] - a[0]) * ab[0] + (q[1] - a[1]) * ab[1] + (q[2] - a[2]) * ab[2]) / l2).clamp(0.0, 1.0) };
    dist(q, add(a, scale(ab, t)))
}

/// The least distance between the segments `a`–`b` and `c`–`d`, and where along each
/// of them (0 to 1) they come that near.
pub(super) fn segment_gap(a: V3, b: V3, c: V3, d: V3) -> (f32, f32, f32) {
    let (u, v, w) = (sub(b, a), sub(d, c), sub(a, c));
    let (uu, uv, vv, uw, vw) = (dot(u, u), dot(u, v), dot(v, v), dot(u, w), dot(v, w));
    let den = uu * vv - uv * uv;
    let mut s = if den <= 1e-6 * uu * vv { 0.0 } else { ((uv * vw - vv * uw) / den).clamp(0.0, 1.0) };
    let t = if vv > 1e-9 { ((uv * s + vw) / vv).clamp(0.0, 1.0) } else { 0.0 };
    s = if uu > 1e-9 { ((uv * t - uw) / uu).clamp(0.0, 1.0) } else { 0.0 };
    (dist(add(a, scale(u, s)), add(c, scale(v, t))), s, t)
}

/// Where the way along `points` (its corner points), bent round its right-angled
/// corners with `radius` (less where a stretch beside the corner is shorter), comes
/// back to itself: a place on one of its stretches from the stretch `from` on, or on
/// the bend into one of them, that lies nearer than `apart` to a place more than twice
/// that far back along the way (round a corner or along a lane change the way lies
/// that near to itself, no further along it than that); `None` where it keeps apart
/// from itself.
pub fn meets_itself(points: &[V3], radius: f32, apart: f32, from: usize) -> Option<V3> {
    meets_itself_where(points, radius, apart, from, &|_| true)
}

/// [`meets_itself`] at a place `counts` says it counts at only (not in a cable duct,
/// where wires lie across each other).
pub fn meets_itself_where(points: &[V3], radius: f32, apart: f32, from: usize, counts: &dyn Fn(V3) -> bool) -> Option<V3> {
    let n = points.len();
    if n < 4 {
        return None;
    }
    // How far along the way each corner lies.
    let mut along = Vec::with_capacity(n);
    along.push(0.0);
    for s in points.windows(2) {
        along.push(along[along.len() - 1] + dist(s[0], s[1]));
    }
    if along[n - 1] <= 2.0 * apart {
        return None;
    }
    // The pieces: the stretches and the chords of the bends, each from how far to how
    // far along the way it runs.
    let mut pieces: Vec<(V3, V3, f32, f32)> = Vec::with_capacity((BEND_CHORDS + 1) * n);
    let mut first_new = 0;
    for i in 0..n - 1 {
        if i == from {
            first_new = pieces.len();
        }
        if i > 0 {
            let (lu, lv) = (along[i] - along[i - 1], along[i + 1] - along[i]);
            let (u, v) = (sub(points[i], points[i - 1]), sub(points[i + 1], points[i]));
            let r = radius.min(lu).min(lv);
            if r > 1e-3 && dot(u, v).abs() <= 1e-3 * lu * lv {
                let (u, v) = (scale(u, 1.0 / lu), scale(v, 1.0 / lv));
                let at = |k: usize| {
                    let phi = std::f32::consts::FRAC_PI_2 * k as f32 / BEND_CHORDS as f32;
                    add(points[i], add(scale(u, r * (phi.sin() - 1.0)), scale(v, r * (1.0 - phi.cos()))))
                };
                let step = 2.0 * r / BEND_CHORDS as f32;
                for k in 0..BEND_CHORDS {
                    pieces.push((at(k), at(k + 1), along[i] - r + step * k as f32, along[i] - r + step * (k + 1) as f32));
                }
            }
        }
        pieces.push((points[i], points[i + 1], along[i], along[i + 1]));
    }
    let far = 2.0 * apart;
    for (k, p) in pieces.iter().enumerate().skip(first_new) {
        let (plo, phi) = ([0, 1, 2].map(|i| p.0[i].min(p.1[i]) - apart), [0, 1, 2].map(|i| p.0[i].max(p.1[i]) + apart));
        for o in &pieces[..k] {
            // Too near along the way, or their boxes apart.
            if p.3 - o.2 <= far || (0..3).any(|i| o.0[i].max(o.1[i]) < plo[i] || o.0[i].min(o.1[i]) > phi[i]) {
                continue;
            }
            // Where the two come nearest, and from the ends of each to the other.
            let (gap, s, t) = segment_gap(p.0, p.1, o.0, o.1);
            let ends = [(0.0, segment_gap(p.0, p.0, o.0, o.1)), (1.0, segment_gap(p.1, p.1, o.0, o.1))];
            let back = [(segment_gap(p.0, p.1, o.0, o.0), 0.0), (segment_gap(p.0, p.1, o.1, o.1), 1.0)];
            let pairs = [(gap, s, t), (ends[0].1 .0, ends[0].0, ends[0].1 .2), (ends[1].1 .0, ends[1].0, ends[1].1 .2), (back[0].0 .0, back[0].0 .1, back[0].1), (back[1].0 .0, back[1].0 .1, back[1].1)];
            for (gap, s, t) in pairs {
                let at = add(p.0, scale(sub(p.1, p.0), s));
                if gap < apart && (p.2 + (p.3 - p.2) * s) - (o.2 + (o.3 - o.2) * t) > far && counts(at) {
                    return Some(at);
                }
            }
        }
    }
    None
}

/// How far a route keeps from itself, centre to centre: its thickness, as from another
/// route of its kind.
fn own_room(req: &Request) -> f32 {
    2.0 * req.half + 0.5
}

/// The items of an enclosure that are solids part by part in the routing space (by
/// id, with their parts as items): a terminal strip across the bars, each terminal a
/// part of its own, so that a route to one of them does not pass through the others.
pub(super) fn item_parts(prj: &Project, e: &Enclosure) -> HashMap<u64, Vec<PanelItem>> {
    e.items.iter().filter_map(|it| panel::busbars::terminals_on_bars(prj, it).map(|places| (it.id, places.into_iter().map(|(sub, ..)| sub).collect()))).collect()
}

/// Removes repeated points and points in the middle of straight stretches.
pub fn simplify(mut points: Vec<V3>) -> Vec<V3> {
    simplify_in_place(&mut points);
    points
}

/// [`simplify`] of the points where they are.
fn simplify_in_place(v: &mut Vec<V3>) {
    let mut n = 0;
    for i in 0..v.len() {
        let q = v[i];
        if n > 0 && dist(v[n - 1], q) < 1e-3 {
            continue;
        }
        if n >= 2 {
            let (a, b) = (v[n - 2], v[n - 1]);
            let (d1, d2) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [q[0] - b[0], q[1] - b[1], q[2] - b[2]]);
            let cross = [d1[1] * d2[2] - d1[2] * d2[1], d1[2] * d2[0] - d1[0] * d2[2], d1[0] * d2[1] - d1[1] * d2[0]];
            let dot = d1[0] * d2[0] + d1[1] * d2[1] + d1[2] * d2[2];
            if cross.iter().all(|c| c.abs() < 1e-3) && dot > 0.0 {
                n -= 1;
            }
        }
        v[n] = q;
        n += 1;
    }
    v.truncate(n);
}

/// Length of a polyline.
pub fn length(points: &[V3]) -> f32 {
    points.windows(2).map(|s| dist(s[0], s[1])).sum()
}

/// Corners of a polyline (direction changes) and the length of the shortest stretch
/// between two of them.
pub fn bends(points: &[V3]) -> (usize, f32) {
    let n = points.len().saturating_sub(2);
    let inner = points.windows(2).skip(1).take(points.len().saturating_sub(3)).map(|s| dist(s[0], s[1])).fold(f32::INFINITY, f32::min);
    (n, inner)
}

/// The bend radius of each corner of a way: `radius`, the least the route may bend
/// with, at every corner (the 3D view bends corners too close for separate arcs as one
/// curve of it), none at the ends.
pub fn corner_radii(points: &[V3], radius: f32) -> Vec<f32> {
    let n = points.len();
    (0..n).map(|i| if i == 0 || i + 1 == n { 0.0 } else { radius }).collect()
}

/// Stretches of a polyline between two bends shorter than `least`: between corners
/// of the grid (the short ways from the ends onto it and out of the nozzles are no
/// bends), not counting the lane changes with an S-bend (a stretch between two bends
/// that turn it back into the direction it came). A stretch that goes straight on out of a
/// nozzle has one bend only: it needs half of `least`.
pub fn close_bends(points: &[V3], least: f32) -> usize {
    let sign = |v: f32| if v > 1e-3 { 1 } else if v < -1e-3 { -1 } else { 0 };
    let heading = |a: V3, b: V3| [0, 1, 2].map(|i| sign(b[i] - a[i]));
    let along_axis = |h: [i8; 3]| h.iter().filter(|v| **v != 0).count() == 1;
    let n = points.len();
    if n < 4 {
        return 0;
    }
    (1..n - 2)
        .filter(|&i| {
            // The stretch from corner i to corner i + 1.
            let (before, along, after) = (heading(points[i - 1], points[i]), heading(points[i], points[i + 1]), heading(points[i + 1], points[i + 2]));
            let bends = usize::from(before != along) + usize::from(along != after);
            along_axis(before) && along_axis(along) && along_axis(after) && before != after && dist(points[i], points[i + 1]) < least * bends as f32 / 2.0
        })
        .count()
}

#[cfg(test)]
mod tests;
