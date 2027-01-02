//! Data of `crate::manufacturing` that the project file holds (see `docs/architecture.md`).

use super::panel::{CutoutShape, Enclosure, Face, PanelItem, PlaneKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use crate::geom::P;
use openecraft_i18n::tr;

/// Manufacturing data of the panel layout ([`crate::panel::Layout::manufacturing`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Manufacturing {
    /// Machines of the project; they replace built-in machines of the same id.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub machines: Vec<Machine>,
    /// Machine for the sheet metal faces (plate, door, walls).
    pub sheet_machine: String,
    /// Machine for faces that are not made on the sheet machine, by face key.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub face_machines: BTreeMap<String, String>,
    /// Machine for copper bars.
    pub bar_machine: String,
    pub strategy: Strategy,
    /// Bent and drilled copper bars.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bars: Vec<CopperBar>,
    pub bar_rules: BarRules,
    /// How the sheets are written as DXF and DWG.
    #[serde(skip_serializing_if = "NcDxf::is_default")]
    pub nc_dxf: NcDxf,
    /// Jobs handed off to production.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub jobs: Vec<Job>,
    /// Feedback of the production, oldest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub feedback: Vec<Feedback>,
    /// The ID of the project `wire_exports` is the record of: a copy of it, which has another ID, starts without one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub wire_exports_of: String,
    /// The wires given to the wire machines, as they were then.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub wire_exports: Vec<WireExport>,
    /// Only the holes and cutouts of these items (their ids) are made. In memory only: of the copy of the project that
    /// an export of a selection works on (`crate::manufacturing::nc_files::only`).
    #[serde(skip)]
    pub only: Option<BTreeSet<u64>>,
}

/// A wire as it was given to a wire machine: a snapshot, not changed when its devices are renamed, so that the
/// workshop finds the wire it made.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WireExport {
    /// Stable ID of the wire in the exchange files.
    pub id: String,
    /// Of a cable core the ID its connection has as a single wire; empty: `id`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub connection: String,
    pub date: String,
    pub number: String,
    pub color: String,
    /// mm², as in the list.
    pub cross_section: String,
    /// mm, as in the list.
    pub cut_length: String,
    /// The harness it was in; empty: a single wire of the panel layout.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub was_in: String,
    /// The cable it was a core of, and the core; empty: a single wire.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub was_cable: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub was_core: String,
    /// What its ends were connected to.
    pub was_from: String,
    pub was_to: String,
    /// Stripping length, terminal and seal of both ends.
    pub from_end: [String; 3],
    pub to_end: [String; 3],
    /// Another state of the wire was given to a machine since: this one is scrap.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub replaced: bool,
}

/// A manufacturing job handed off to production.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Job {
    /// `CAB1-1`, `CAB1-2`, …
    pub id: String,
    pub enclosure: String,
    pub date: String,
    /// Project revision at the hand-off.
    pub revision: String,
    pub programs: Vec<ProgramRef>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProgramRef {
    pub name: String,
    pub machine: String,
    /// Face key, `bars` for the copper bars.
    pub face: String,
    pub operations: usize,
    pub time: f32,
    /// Time factor of the machine in the estimate.
    pub factor: f32,
    pub checksum: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CopperBar {
    pub id: u64,
    /// Enclosure the bar is mounted in (name).
    pub enclosure: String,
    pub name: String,
    pub width: f32,
    pub thickness: f32,
    /// Number of equal bars (e.g. one per phase).
    pub count: u32,
    /// Outer lengths of the straight segments (up to the virtual sharps), mm.
    pub segments: Vec<f32>,
    /// One bend between two segments.
    pub bends: Vec<Bend>,
    pub holes: Vec<BarHole>,
    /// Diameter of a hole at both ends (0: none).
    pub end_holes: f32,
    /// Where the bar is in its enclosure; none: not placed (only made).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<BarPlace>,
}

/// The place of a copper bar in its enclosure, in the coordinates of a face (face x,
/// face y, distance into the enclosure), mm.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BarPlace {
    pub face: Face,
    /// Centre of the start of the bar (middle of its width and thickness).
    pub at: [f32; 3],
    /// Direction of the first segment.
    pub along: [f32; 3],
    /// Direction across the width at the start, towards the edge that positive
    /// [`BarHole::across`] and edgewise bends turn to; flat-wise bends of a positive angle
    /// turn towards across × along (into the enclosure for
    /// `crate::panel::copper::default_across`).
    pub across: [f32; 3],
    /// Offset of each further bar of the count from the one before.
    pub pitch: [f32; 3],
    /// What the start of the bar is joined to: a device tag or the name of another bar
    /// of the enclosure; empty: nothing.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub start_joint: super::device_ref::DeviceText,
    /// What the end of the bar is joined to.
    #[serde(skip_serializing_if = "str::is_empty")]
    pub end_joint: super::device_ref::DeviceText,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BarHole {
    /// Straight segment of the bar (from 0).
    pub segment: usize,
    /// Distance from the start of the segment (outer dimension), mm.
    pub at: f32,
    pub diameter: f32,
    /// Distance of the centre from the middle of the bar across its width, mm: positive
    /// towards the upper edge of the flat bar drawn from its start to the right.
    #[serde(skip_serializing_if = "super::is_zero")]
    pub across: f32,
    /// Length of a slot along the bar (end to end; its width is the diameter), mm; 0 for
    /// a round hole.
    #[serde(skip_serializing_if = "super::is_zero")]
    pub slot: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bend {
    /// Bend angle in degrees (deviation from straight); negative bends the other way.
    pub angle: f32,
    /// Bent about the bar's thickness (on edge) instead of flat.
    pub edgewise: bool,
    /// Inner radius in mm, 0: from the rules.
    pub radius: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Strategy {
    pub cutouts: Method,
    /// Threads are cut on the machine; otherwise they are only drilled.
    pub tap: bool,
    /// Round holes larger than this are milled although a drill exists, mm.
    pub drill_max: f32,
    /// Largest difference between a hole and its drill or punch, mm.
    pub tolerance: f32,
    /// Overlap of neighbouring nibbling hits (0 … 0.9 of the tool size).
    pub nibble_overlap: f32,
    /// Improves the path between the hits of a tool (2-opt) after the nearest neighbour.
    pub optimize: bool,
    /// The tool of a hole that has none of its size; a tapped hole keeps its tap drill.
    #[serde(skip_serializing_if = "super::is_zero")]
    pub next_tool: NextTool,
    /// Largest difference of the next tool from the diameter of the hole, mm.
    #[serde(skip_serializing_if = "is_next_limit")]
    pub next_limit: f32,
    /// Width of the holding tabs that keep the piece of a milled cutout in the sheet, mm; 0: none.
    #[serde(skip_serializing_if = "super::is_zero")]
    pub tab_width: f32,
    /// Lengths from which an edge of a cutout gets one, two and three tabs, mm.
    #[serde(skip_serializing_if = "is_tabs_from")]
    pub tabs_from: [f32; 3],
    /// Each program that leaves holding tabs comes with a second one that cuts only them, once the pieces are broken out.
    #[serde(skip_serializing_if = "super::is_zero")]
    pub rework: bool,
    /// What the name of that second program ends with.
    #[serde(skip_serializing_if = "is_rework_suffix")]
    pub rework_suffix: String,
    /// The surfaces whose holes and cutouts the machine does not make, unless an item has a switch of its own
    /// ([`PanelItem::not_machined`]).
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub by_hand: BTreeSet<Surface>,
    /// From where the holes of the horizontal mounting rails and cable ducts are counted: the start is the left.
    #[serde(skip_serializing_if = "super::is_zero")]
    pub holes_from_x: HolesFrom,
    /// The same of the vertical ones: the start is the top.
    #[serde(skip_serializing_if = "super::is_zero")]
    pub holes_from_y: HolesFrom,
}

/// What a sheet of a cabinet is, which says whether the machine makes its holes and cutouts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    /// The mounting plate, and the further plates on stand-offs.
    MountingPlate,
    Door,
    /// The left and the right side.
    SidePanel,
    RearWall,
    Roof,
    /// The floor sheet (gland plate).
    Bottom,
    Partition,
    SwingFrame,
    Barrier,
}

/// Where the count of the holes along a mounting rail or a cable duct starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HolesFrom {
    /// At neither end: evenly spaced between both.
    #[default]
    Even,
    /// At the left or the top end.
    Start,
    /// At the right or the bottom end.
    End,
}

/// Which tool makes a hole that has none of its size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NextTool {
    /// None: it is milled or nibbled, or left to the hand.
    #[default]
    None,
    Smaller,
    Bigger,
}

/// The largest difference of the next tool in a new project, mm.
const NEXT_LIMIT: f32 = 0.5;

fn is_next_limit(v: &f32) -> bool {
    *v == NEXT_LIMIT
}

/// The edge lengths for one, two and three tabs in a new project, mm.
const TABS_FROM: [f32; 3] = [100.0, 250.0, 500.0];

fn is_tabs_from(v: &[f32; 3]) -> bool {
    *v == TABS_FROM
}

/// The end of the name of a program that cuts the holding tabs, in a new project.
pub const REWORK_SUFFIX: &str = "_rework";

fn is_rework_suffix(s: &str) -> bool {
    s == REWORK_SUFFIX
}

/// How the holes and cutouts of a sheet are written as DXF and DWG (`crate::production::nc_dxf`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NcDxf {
    pub outline: NcLayer,
    pub holes: NcLayer,
    pub threads: NcLayer,
    pub studs: NcLayer,
    pub cutouts: NcLayer,
    /// Round holes and cutouts up to this diameter are holes, larger ones cutouts, mm; 0: each as it is defined. A
    /// tapped hole is always a hole.
    pub limit_diameter: f32,
    pub thread_circle: ThreadCircle,
    /// Name of the files without extension, with the placeholders `{project}`, `{enclosure}` and `{face}`.
    pub file_name: String,
}

/// A layer of the NC data.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NcLayer {
    /// With the placeholders `{face}`, `{diameter}` and `{thread}`.
    pub name: String,
    /// AutoCAD colour index, 1 to 255.
    pub color: u8,
}

/// The circles a tapped hole gets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadCircle {
    /// The tap drill on the layer of the holes, the nominal diameter on the layer of the threads.
    #[default]
    Both,
    /// Only the tap drill, on the layer of the threads.
    Core,
    /// Only the nominal diameter, on the layer of the threads.
    Nominal,
}

/// How openings without a matching single tool are made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    /// A punch of the opening's size if there is one, else the contour (milled on
    /// machining centres, nibbled on punching machines).
    #[default]
    Auto,
    /// Always the contour, also when a punch of the size exists.
    Contour,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feedback {
    pub job: String,
    /// Program file; empty for the whole job.
    pub program: String,
    /// Operation (sequence number); 0 for the whole program.
    pub seq: usize,
    /// Device tag or item the feedback is about.
    pub item: String,
    pub status: Status,
    /// Measured deviation of the position, mm.
    pub dx: f32,
    pub dy: f32,
    /// Actual machine time, s (0: unknown).
    pub time: f32,
    pub message: String,
    pub date: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Done,
    Started,
    Failed,
    /// Made, but has to be reworked.
    Rework,
    Skipped,
}

/// A program of a job.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    /// File name.
    pub name: String,
    pub machine: String,
    /// The face; None for the copper bars.
    pub face: Option<Face>,
    /// The leaf of a door of several leaves.
    pub leaf: Option<usize>,
    /// Key of the sheet: the face's, `door_left`, `bars`, ….
    pub sheet: String,
    /// It cuts the holding tabs that the program of the same sheet before it leaves.
    pub rework: bool,
    pub operations: usize,
    /// Holding tabs it leaves, or cuts when it is a [`Program::rework`].
    pub tabs: usize,
    /// Of a sheet; 0 for the copper bars.
    pub tool_changes: usize,
    /// Estimated machine time, s.
    pub time: f32,
    /// Time factor of the machine in the estimate.
    pub factor: f32,
    pub problems: Vec<String>,
    /// Holes made with a tool of another size.
    pub other_size: Vec<String>,
    /// Items without drilling data: what is made for them is assumed.
    pub assumed: Vec<String>,
    pub content: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Operation {
    /// Sequence number in the program, from 1.
    pub seq: usize,
    pub item: u64,
    /// Tool number, None for studs and manual work.
    pub tool: Option<u32>,
    /// Face coordinates (origin top left, y down).
    pub pos: P,
    pub kind: OpKind,
    /// Where the tool is lifted over a holding tab: from and to along its path, mm, in order.
    pub tabs: Vec<[f32; 2]>,
    /// Only the holding tabs are cut, the rest is already.
    pub rework: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tool {
    /// Tool number (pocket / station).
    pub number: u32,
    pub kind: ToolKind,
    /// Diameter, width of rectangular punches, nominal diameter of taps.
    pub diameter: f32,
    /// Height of rectangular punches.
    pub height: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolKind {
    #[default]
    Drill,
    Tap,
    /// End mill: round contours and rectangular cutouts.
    Mill,
    PunchRound,
    /// Rectangular or square punch (width × height).
    PunchRect,
}

/// A move of a tool along a contour, which it follows counter-clockwise seen from the front.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContourMove {
    /// Where it ends (face coordinates).
    pub to: P,
    /// The centre of an arc; none: straight.
    pub centre: Option<P>,
    /// The arc runs clockwise: round a corner that points into the opening.
    pub clockwise: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum OpKind {
    Drill { diameter: f32 },
    Tap { thread: String },
    /// One hit of a punch (round or rectangular; `turned`: by 90°).
    Punch { turned: bool },
    /// Hits along the contour of an opening, in order.
    Nibble { hits: Vec<P> },
    /// Circular milling of a round opening (centre at the operation's position).
    MillCircle { diameter: f32 },
    /// Contour milling of a rectangular opening.
    MillRect { w: f32, h: f32 },
    /// Milling of an opening that is no straight rectangle with sharp corners along its contour: `w` × `h`, turned by `angle` degrees
    /// counter-clockwise. The path is that of the centre of the tool, its first move the start.
    MillContour { shape: CutoutShape, w: f32, h: f32, angle: f32, radius: f32, path: Vec<ContourMove> },
    /// Weld stud: set by the stud welder, not on the machine.
    Stud { thread: String },
    /// The machine cannot make it.
    Manual { what: String },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BarRules {
    /// Position of the neutral fibre (0 … 1 of the thickness); 0: DIN 6935.
    pub k_factor: f32,
    /// Inner radius of bends without one, as a multiple of the thickness.
    pub radius: f32,
    /// Smallest inner radius, multiple of the thickness.
    pub min_radius: f32,
    /// Shortest straight length next to a bend, mm.
    pub min_flange: f32,
    /// Springback of copper, percent of the angle.
    pub springback: f32,
    /// Stock length of the bars, mm.
    pub stock_length: f32,
    /// Saw cut, mm.
    pub kerf: f32,
    /// Centre of the end holes from the bar end, multiple of the width (0.5 … 2).
    pub end_distance: f32,
    /// Smallest web from a hole to the edges of the bar and between two holes, multiple
    /// of the thickness (at least 1 mm).
    pub min_web: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Machine {
    /// Unique, snake_case.
    pub id: String,
    pub name: String,
    pub kind: MachineKind,
    pub dialect: Dialect,
    /// Working area (x × y) in mm; the length of bars on busbar machines.
    pub area: (f32, f32),
    /// Thickest sheet or bar in mm.
    pub max_thickness: f32,
    pub tools: Vec<Tool>,
    /// Diameters made with a tool of another size.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exceptions: Vec<Exception>,
    /// How [`Dialect::Template`] writes a program (`crate::manufacturing::template`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub template: String,
    /// How its programs are named (`crate::manufacturing::program_names`); empty: by the enclosure and the sheet.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub program_name: String,
    /// Rapid traverse, mm/min.
    pub rapid: f32,
    /// Milling feed, mm/min.
    pub feed: f32,
    /// Time of one drilling, tapping, punching or bending operation, s.
    pub hit_time: f32,
    /// Time of a tool change, s.
    pub tool_change: f32,
    /// Correction of the time estimate, calibrated from the production feedback.
    pub time_factor: f32,
}

/// A diameter of round holes and cutouts a machine makes with this tool.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Exception {
    pub diameter: f32,
    /// Number of the drill or round punch.
    pub tool: u32,
}

/// Program format of the machine's controller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dialect {
    /// ISO G-code (DIN 66025) with drilling and tapping cycles.
    #[default]
    Iso,
    /// Heidenhain conversational (Klartext) with cycles 200 and 207.
    Heidenhain,
    /// ISO punching code: one hit per block.
    Punch,
    /// Neutral operation list (CSV), also for busbar machines.
    Csv,
    /// As the machine describes it itself ([`Machine::template`]).
    Template,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MachineKind {
    /// Drilling and milling centre for sheets.
    #[default]
    Machining,
    /// Punching machine (turret or single punch) for sheets.
    Punching,
    /// Cutting, punching and bending of copper bars.
    Busbar,
}

impl Default for BarPlace {
    fn default() -> Self {
        BarPlace { face: Face::Plate, at: [0.0; 3], along: [1.0, 0.0, 0.0], across: [0.0, -1.0, 0.0], pitch: [0.0; 3], start_joint: Default::default(), end_joint: Default::default() }
    }
}

impl Default for BarRules {
    fn default() -> Self {
        BarRules { k_factor: 0.0, radius: 1.0, min_radius: 1.0, min_flange: 25.0, springback: 2.0, stock_length: 4000.0, kerf: 3.0, end_distance: 1.0, min_web: 0.5 }
    }
}

impl Default for Machine {
    fn default() -> Self {
        Machine {
            id: String::new(),
            name: String::new(),
            kind: MachineKind::Machining,
            dialect: Dialect::Iso,
            area: (2000.0, 1500.0),
            max_thickness: 4.0,
            tools: Vec::new(),
            exceptions: Vec::new(),
            template: String::new(),
            program_name: String::new(),
            rapid: 20000.0,
            feed: 600.0,
            hit_time: 2.0,
            tool_change: 8.0,
            time_factor: 1.0,
        }
    }
}

impl Default for Manufacturing {
    fn default() -> Self {
        Manufacturing {
            machines: Vec::new(),
            sheet_machine: DEFAULT_SHEET.into(),
            face_machines: BTreeMap::new(),
            bar_machine: DEFAULT_BAR.into(),
            strategy: Strategy::default(),
            bars: Vec::new(),
            bar_rules: BarRules::default(),
            nc_dxf: NcDxf::default(),
            jobs: Vec::new(),
            feedback: Vec::new(),
            wire_exports_of: String::new(),
            wire_exports: Vec::new(),
            only: None,
        }
    }
}

impl Default for NcDxf {
    fn default() -> Self {
        let layer = |name: &str, color| NcLayer { name: name.into(), color };
        NcDxf {
            outline: layer("{face}", 7),
            holes: layer("HOLE_D{diameter}", 5),
            threads: layer("THREAD", 3),
            studs: layer("STUD_{thread}", 6),
            cutouts: layer("CUTOUT", 1),
            limit_diameter: 0.0,
            thread_circle: ThreadCircle::Both,
            file_name: "{face}{enclosure}".into(),
        }
    }
}

impl NcDxf {
    pub fn is_default(&self) -> bool {
        *self == NcDxf::default()
    }
}

impl Default for Strategy {
    fn default() -> Self {
        Strategy { cutouts: Method::Auto, tap: true, drill_max: 13.0, tolerance: 0.1, nibble_overlap: 0.2, optimize: true, next_tool: NextTool::None, next_limit: NEXT_LIMIT, tab_width: 0.0, tabs_from: TABS_FROM, rework: false, rework_suffix: REWORK_SUFFIX.into(), by_hand: BTreeSet::new(), holes_from_x: HolesFrom::Even, holes_from_y: HolesFrom::Even }
    }
}

impl Strategy {
    /// The holes and cutouts of this surface are made by hand, where no item says otherwise.
    pub fn is_by_hand(&self, e: &Enclosure, face: Face) -> bool {
        Surface::of(e, face).is_some_and(|s| self.by_hand.contains(&s))
    }

    /// The machine makes the holes and cutouts of an item in the sheet of `face`: its own switch says so, else the surface.
    pub fn machines(&self, e: &Enclosure, it: &PanelItem, face: Face) -> bool {
        it.not_machined.map_or_else(|| !self.is_by_hand(e, face), |off| !off)
    }
}

impl Surface {
    pub const ALL: [Surface; 9] =
        [Surface::MountingPlate, Surface::Door, Surface::SidePanel, Surface::RearWall, Surface::Roof, Surface::Bottom, Surface::Partition, Surface::SwingFrame, Surface::Barrier];

    /// What the sheet of a face is; none in a room, which no machine makes.
    pub fn of(e: &Enclosure, face: Face) -> Option<Surface> {
        if e.is_room() {
            return None;
        }
        Some(match face {
            Face::Plate => Surface::MountingPlate,
            Face::Door => Surface::Door,
            Face::Left | Face::Right => Surface::SidePanel,
            Face::Rear => Surface::RearWall,
            Face::Roof => Surface::Roof,
            Face::Bottom => Surface::Bottom,
            Face::Plane(id, _) => match e.planes.iter().find(|pl| pl.id == id)?.kind {
                PlaneKind::Plate => Surface::MountingPlate,
                PlaneKind::Partition => Surface::Partition,
                PlaneKind::SwingFrame => Surface::SwingFrame,
                PlaneKind::Barrier => Surface::Barrier,
            },
            _ => return None,
        })
    }

    pub fn title(self) -> &'static str {
        match self {
            Surface::MountingPlate => tr("Mounting plate"),
            Surface::Door => tr("Door"),
            Surface::SidePanel => tr("Side panel"),
            Surface::RearWall => tr("Rear wall"),
            Surface::Roof => tr("Roof"),
            Surface::Bottom => tr("Bottom"),
            Surface::Partition => tr("Partition"),
            Surface::SwingFrame => tr("Swing frame"),
            Surface::Barrier => tr("Barrier"),
        }
    }

    /// Key in files and on the command line.
    pub fn key(self) -> &'static str {
        match self {
            Surface::MountingPlate => "mounting_plate",
            Surface::Door => "door",
            Surface::SidePanel => "side_panel",
            Surface::RearWall => "rear_wall",
            Surface::Roof => "roof",
            Surface::Bottom => "bottom",
            Surface::Partition => "partition",
            Surface::SwingFrame => "swing_frame",
            Surface::Barrier => "barrier",
        }
    }

    pub fn from_key(key: &str) -> Option<Surface> {
        Surface::ALL.into_iter().find(|s| s.key() == key)
    }
}

impl HolesFrom {
    pub const ALL: [HolesFrom; 3] = [HolesFrom::Even, HolesFrom::Start, HolesFrom::End];

    /// Its name for the horizontal or the vertical items.
    pub fn title(self, vertical: bool) -> &'static str {
        match (self, vertical) {
            (HolesFrom::Even, _) => tr("Evenly spaced"),
            (HolesFrom::Start, false) => tr("Left"),
            (HolesFrom::End, false) => tr("Right"),
            (HolesFrom::Start, true) => tr("Top"),
            (HolesFrom::End, true) => tr("Bottom"),
        }
    }

    /// Its key on the command line.
    pub fn key(self, vertical: bool) -> &'static str {
        match (self, vertical) {
            (HolesFrom::Even, _) => "even",
            (HolesFrom::Start, false) => "left",
            (HolesFrom::End, false) => "right",
            (HolesFrom::Start, true) => "top",
            (HolesFrom::End, true) => "bottom",
        }
    }

    pub fn from_key(key: &str, vertical: bool) -> Option<HolesFrom> {
        HolesFrom::ALL.into_iter().find(|f| f.key(vertical) == key)
    }
}

impl Manufacturing {
    pub fn is_default(&self) -> bool {
        *self == Manufacturing::default()
    }

    /// Id of the machine a face is made on.
    pub fn machine_of(&self, face: Face) -> &str {
        self.face_machines.get(face.key()).unwrap_or(&self.sheet_machine)
    }
}

/// The machines a new project makes its sheets and bars on.
pub const DEFAULT_SHEET: &str = "drill_mill_iso";
pub const DEFAULT_BAR: &str = "busbar_cnc";

impl Feedback {
    pub fn deviation(&self) -> f32 {
        (self.dx * self.dx + self.dy * self.dy).sqrt()
    }
}

impl Status {
    pub const ALL: [Status; 5] = [Status::Done, Status::Started, Status::Failed, Status::Rework, Status::Skipped];

    pub fn key(self) -> &'static str {
        match self {
            Status::Done => "done",
            Status::Started => "started",
            Status::Failed => "failed",
            Status::Rework => "rework",
            Status::Skipped => "skipped",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Status::Done => tr("Done"),
            Status::Started => tr("Started"),
            Status::Failed => tr("Failed"),
            Status::Rework => tr("Rework"),
            Status::Skipped => tr("Skipped"),
        }
    }

    /// Status from the words of machines and MES systems.
    pub fn parse(s: &str) -> Option<Status> {
        match s.trim().to_lowercase().as_str() {
            "done" | "ok" | "finished" | "completed" | "complete" | "fertig" | "1" => Some(Status::Done),
            "started" | "running" | "in_progress" | "active" => Some(Status::Started),
            "failed" | "error" | "nok" | "nio" | "fehler" | "0" => Some(Status::Failed),
            "rework" | "repair" | "nacharbeit" => Some(Status::Rework),
            "skipped" | "skip" | "cancelled" | "canceled" => Some(Status::Skipped),
            _ => None,
        }
    }
}

impl Machine {
    /// The tool of a kind whose size is closest to `size` within `tolerance`.
    pub fn tool(&self, kind: ToolKind, size: f32, tolerance: f32) -> Option<&Tool> {
        self.tools
            .iter()
            .filter(|t| t.kind == kind && (t.diameter - size).abs() <= tolerance + 1e-4)
            .min_by(|a, b| (a.diameter - size).abs().total_cmp(&(b.diameter - size).abs()))
    }

    /// The largest tool of a kind not larger than `max`.
    pub fn largest(&self, kind: ToolKind, max: f32) -> Option<&Tool> {
        self.tools.iter().filter(|t| t.kind == kind && t.diameter <= max + 1e-4 && (kind != ToolKind::PunchRect || t.height <= max + 1e-4)).max_by(|a, b| a.diameter.total_cmp(&b.diameter))
    }

    pub fn tool_by_number(&self, number: u32) -> Option<&Tool> {
        self.tools.iter().find(|t| t.number == number)
    }
}

impl Tool {
    /// A rectangular punch fits a w × h opening (either way round).
    pub fn fits_rect(&self, w: f32, h: f32) -> bool {
        let close = |a: f32, b: f32| (a - b).abs() < 0.05;
        self.kind == ToolKind::PunchRect && ((close(self.diameter, w) && close(self.height, h)) || (close(self.diameter, h) && close(self.height, w)))
    }
}

impl ToolKind {
    pub fn title(self) -> &'static str {
        match self {
            ToolKind::Drill => tr("Drill"),
            ToolKind::Tap => tr("Tap"),
            ToolKind::Mill => tr("End mill"),
            ToolKind::PunchRound => tr("Round punch"),
            ToolKind::PunchRect => tr("Rectangular punch"),
        }
    }

    /// Letter of the tool lists (`D4.2`, `M5`, `F10`, `R22.5`, `Q92x92`).
    pub fn letter(self) -> char {
        match self {
            ToolKind::Drill => 'D',
            ToolKind::Tap => 'M',
            ToolKind::Mill => 'F',
            ToolKind::PunchRound => 'R',
            ToolKind::PunchRect => 'Q',
        }
    }
}

impl Dialect {
    pub const ALL: [Dialect; 5] = [Dialect::Iso, Dialect::Heidenhain, Dialect::Punch, Dialect::Csv, Dialect::Template];

    pub fn key(self) -> &'static str {
        match self {
            Dialect::Iso => "iso",
            Dialect::Heidenhain => "heidenhain",
            Dialect::Punch => "punch",
            Dialect::Csv => "csv",
            Dialect::Template => "template",
        }
    }

    pub fn from_key(s: &str) -> Option<Dialect> {
        Dialect::ALL.into_iter().find(|d| d.key() == s.trim())
    }

    /// File extension of the programs; a template may name its own.
    pub fn extension(self) -> &'static str {
        match self {
            Dialect::Iso | Dialect::Template => "nc",
            Dialect::Heidenhain => "h",
            Dialect::Punch => "pun",
            Dialect::Csv => "csv",
        }
    }
}

impl MachineKind {
    pub const ALL: [MachineKind; 3] = [MachineKind::Machining, MachineKind::Punching, MachineKind::Busbar];

    pub fn title(self) -> &'static str {
        match self {
            MachineKind::Machining => tr("Drilling and milling centre"),
            MachineKind::Punching => tr("Punching machine"),
            MachineKind::Busbar => tr("Busbar machine"),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            MachineKind::Machining => "machining",
            MachineKind::Punching => "punching",
            MachineKind::Busbar => "busbar",
        }
    }

    /// The tool that makes a round hole of a sheet in one stroke; none: the machine makes no sheets.
    pub fn hole_tool(self) -> Option<ToolKind> {
        match self {
            MachineKind::Machining => Some(ToolKind::Drill),
            MachineKind::Punching => Some(ToolKind::PunchRound),
            MachineKind::Busbar => None,
        }
    }

    pub fn from_key(s: &str) -> Option<MachineKind> {
        MachineKind::ALL.into_iter().find(|k| k.key() == s.trim())
    }
}

impl OpKind {
    /// Machine readable name (CSV lists, feedback).
    pub fn key(&self) -> &'static str {
        match self {
            OpKind::Drill { .. } => "drill",
            OpKind::Tap { .. } => "tap",
            OpKind::Punch { .. } => "punch",
            OpKind::Nibble { .. } => "nibble",
            OpKind::MillCircle { .. } => "mill_circle",
            OpKind::MillRect { .. } => "mill_rect",
            OpKind::MillContour { .. } => "mill_contour",
            OpKind::Stud { .. } => "stud",
            OpKind::Manual { .. } => "manual",
        }
    }

    /// Hits of drills, taps and punches (time estimate).
    pub fn hits(&self) -> usize {
        match self {
            OpKind::Drill { .. } | OpKind::Tap { .. } | OpKind::Punch { .. } => 1,
            OpKind::Nibble { hits } => hits.len(),
            _ => 0,
        }
    }
}

impl Method {
    pub fn key(self) -> &'static str {
        match self {
            Method::Auto => "auto",
            Method::Contour => "contour",
        }
    }

    pub fn from_key(s: &str) -> Option<Method> {
        [Method::Auto, Method::Contour].into_iter().find(|m| m.key() == s.trim())
    }
}

impl ThreadCircle {
    pub const ALL: [ThreadCircle; 3] = [ThreadCircle::Both, ThreadCircle::Core, ThreadCircle::Nominal];

    pub fn key(self) -> &'static str {
        match self {
            ThreadCircle::Both => "both",
            ThreadCircle::Core => "core",
            ThreadCircle::Nominal => "nominal",
        }
    }

    pub fn from_key(s: &str) -> Option<ThreadCircle> {
        ThreadCircle::ALL.into_iter().find(|t| t.key() == s.trim())
    }
}

impl NextTool {
    pub fn key(self) -> &'static str {
        match self {
            NextTool::None => "none",
            NextTool::Smaller => "smaller",
            NextTool::Bigger => "bigger",
        }
    }

    pub fn from_key(s: &str) -> Option<NextTool> {
        [NextTool::None, NextTool::Smaller, NextTool::Bigger].into_iter().find(|n| n.key() == s.trim())
    }
}
