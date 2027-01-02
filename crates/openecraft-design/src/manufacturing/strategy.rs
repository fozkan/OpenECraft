//! Machining strategies: how the holes and openings of a face are made on a machine
//! (drilling, tapping, circular and contour milling, punching with a matching tool,
//! nibbling with a smaller one), the order of the operations (by tool, shortest path)
//! and the time estimate.

use crate::production::SheetExt;
use crate::panel::EnclosureExt;
use super::machines::{check_exceptions, Dialect, Machine, MachineKind, Tool, ToolExt, ToolKind};
use crate::geom::{p, P};
use crate::model::Project;
use crate::panel::{Face, Fastening, ItemKind, Sheet, PLATE_THICKNESS};
use crate::production::{sheet_holes, sheet_openings, CutoutShape, Opening};
use super::contour;
use super::template::{self, Template};
use openecraft_i18n::{tr, tr_const, tr_fmt};
pub use crate::model::manufacturing::{HolesFrom, Method, NextTool, OpKind, Operation, Strategy, Surface};

/// Machining of one sheet (a face or a leaf of the door) on one machine.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub enclosure: String,
    /// The enclosure in file names ([`super::program_stem`]).
    pub stem: String,
    pub face: Face,
    /// The leaf of a door of several leaves.
    pub leaf: Option<usize>,
    /// Key of the sheet in file names and programs ([`Sheet::key`]), with `_rework` in a [`Plan::rework`].
    pub sheet: String,
    /// The name of the program ([`super::program_names`]), without its extension.
    pub program: String,
    pub machine: String,
    pub width: f32,
    pub height: f32,
    pub thickness: f32,
    pub ops: Vec<Operation>,
    /// Rapid travel between the operations, mm.
    pub travel: f32,
    /// Milling path, mm.
    pub milled: f32,
    pub tool_changes: usize,
    /// Estimated machine time, s.
    pub time: f32,
    pub problems: Vec<String>,
    /// The holes made with a tool of another size, by an exception or the rule of the next tool.
    pub other_size: Vec<String>,
    /// The items without drilling data: what is made for them is assumed.
    pub assumed: Vec<String>,
    /// The items that are not machined, by their own switch or as their surface.
    pub left_out: Vec<String>,
}

/// What has to be known before a program that cuts the holding tabs runs.
pub const REWORK_WARNING: &str = tr_const!("This program cuts the holding tabs: a piece that is still in the sheet comes loose. Break out or hold the pieces first");

/// Why a machine cannot have a program that cuts the holding tabs: that program has to stop first, and to lead the tool.
fn can_rework(m: &Machine) -> Result<(), String> {
    match m.dialect {
        Dialect::Iso | Dialect::Heidenhain => Ok(()),
        Dialect::Punch | Dialect::Csv => Err(tr_fmt!("{}: no second program can cut the holding tabs, its program format names no path", m.name)),
        Dialect::Template if Template::parse(&m.template).is_ok_and(|t| t.stops()) => Ok(()),
        Dialect::Template => Err(tr_fmt!("{}: no second program can cut the holding tabs, the template has no section [rework] with a line that stops the machine", m.name)),
    }
}

impl Plan {
    /// Number of operations of a kind.
    pub fn count(&self, key: &str) -> usize {
        self.ops.iter().filter(|o| o.kind.key() == key).count()
    }

    /// Number of holding tabs that are left to be removed.
    pub fn tabs(&self) -> usize {
        self.ops.iter().map(|o| o.tabs.len()).sum()
    }

    /// The plan of the program that cuts the holding tabs this one leaves and nothing else, once the pieces are broken
    /// out; none where it leaves no tabs, an error where the machine cannot have one.
    pub fn rework(&self, prj: &Project, m: &Machine) -> Result<Option<Plan>, String> {
        let held = self.ops.iter().filter(|o| !o.tabs.is_empty() && !o.rework);
        let ops: Vec<Operation> = held.enumerate().map(|(i, o)| Operation { seq: i + 1, rework: true, ..o.clone() }).collect();
        if ops.is_empty() {
            return Ok(None);
        }
        can_rework(m)?;
        let (program, problem) = super::program_names::rework(prj, &self.program);
        let mut plan = Plan { ops, sheet: format!("{}_rework", self.sheet), program, problems: problem.into_iter().collect(), other_size: Vec::new(), assumed: Vec::new(), left_out: Vec::new(), ..self.clone() };
        estimate(&mut plan, m);
        Ok(Some(plan))
    }

    /// This is a [`Plan::rework`]: its program stops before it cuts.
    pub fn is_rework(&self) -> bool {
        self.ops.iter().any(|o| o.rework)
    }
}

/// Sheet thickness of a face: the mounting plate, a mounting plane or the enclosure's
/// walls.
pub fn thickness(e: &crate::panel::Enclosure, face: Face) -> f32 {
    match crate::panel::plane_of(e, face) {
        Some(pl) => pl.thickness,
        None if face == Face::Plate => PLATE_THICKNESS,
        None => e.wall(),
    }
}

/// Hits of a tool of size `a` along the contour of a w × h rectangle (inside).
fn rect_hits(c: P, w: f32, h: f32, a: f32, pitch: f32) -> Vec<P> {
    let (x0, y0, x1, y1) = (c.x - w / 2.0 + a / 2.0, c.y - h / 2.0 + a / 2.0, c.x + w / 2.0 - a / 2.0, c.y + h / 2.0 - a / 2.0);
    let corners = [p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)];
    let mut v = Vec::new();
    for i in 0..4 {
        let (s, t) = (corners[i], corners[(i + 1) % 4]);
        let len = s.dist(t);
        let n = (len / pitch).ceil().max(if len > 0.01 { 1.0 } else { 0.0 }) as usize;
        for k in 0..n {
            let f = k as f32 / n as f32;
            v.push(p(s.x + (t.x - s.x) * f, s.y + (t.y - s.y) * f));
        }
        if n == 0 && i == 0 {
            v.push(s);
        }
    }
    v
}

/// Hits of a round tool of size `a` along the inside of a circle of diameter `d`.
fn circle_hits(c: P, d: f32, a: f32, pitch: f32) -> Vec<P> {
    let r = (d - a) / 2.0;
    let n = ((std::f32::consts::TAU * r / pitch).ceil() as usize).max(3);
    (0..n).map(|k| {
        let t = std::f32::consts::TAU * k as f32 / n as f32;
        p(c.x + r * t.cos(), c.y + r * t.sin())
    }).collect()
}

/// What a round tool leaves in a square corner, as a part of its diameter (0.207), and a little more.
const SQUARE_CORNER: f32 = 0.22;

struct Builder<'a> {
    m: &'a Machine,
    s: &'a Strategy,
    ops: Vec<Operation>,
    problems: Vec<String>,
    other_size: Vec<String>,
    /// The program format of the machine where it is a template of its own, or why it cannot be used.
    format: Option<Result<Template, String>>,
}

/// What a round opening is.
#[derive(Clone, Copy, PartialEq)]
enum Round<'a> {
    Hole,
    /// The hole of this thread.
    Core(&'a str),
    Cutout,
}

impl Builder<'_> {
    fn push(&mut self, item: u64, tool: Option<&Tool>, pos: P, kind: OpKind) {
        self.ops.push(Operation { seq: 0, item, tool: tool.map(|t| t.number), pos, kind, tabs: Vec::new(), rework: false });
    }

    fn manual(&mut self, item: u64, pos: P, what: String, name: &str) {
        self.problems.push(tr_fmt!("{}: {} cannot be made on {}", name, what, self.m.name));
        self.push(item, None, pos, OpKind::Manual { what });
    }

    /// Leaves the holding tabs of the strategy in the milled cutouts.
    fn hold(&mut self, name: impl Fn(u64) -> String) {
        if self.s.tab_width <= 0.0 {
            return;
        }
        for o in &mut self.ops {
            let Some(t) = o.tool.and_then(|n| self.m.tool_by_number(n)) else { continue };
            let Some(path) = contour::tool_path(o, t.diameter) else { continue };
            match contour::tabs(&path, t.diameter, self.s.tab_width, self.s.tabs_from) {
                Some(tabs) => o.tabs = tabs,
                None => self.problems.push(tr_fmt!("{}: holding tabs of {} mm cannot hold the piece of this cutout, it comes loose", name(o.item), super::num(self.s.tab_width))),
            }
        }
    }

    /// Why an operation cannot be written with the template of the machine.
    fn unwritten(m: &Machine, t: &Template, o: &Operation) -> Option<String> {
        let path = o.tool.and_then(|n| m.tool_by_number(n)).and_then(|t| contour::tool_path(o, t.diameter)).unwrap_or_default();
        let hits = if let OpKind::Nibble { hits } = &o.kind { hits.as_slice() } else { &[] };
        if [o.pos].iter().chain(hits).chain(path.iter().map(|m| &m.to)).any(|q| !template::usable(q.x) || !template::usable(q.y)) {
            return Some(tr("A place, a size or the feed is no usable number").into());
        }
        t.missing(o).map(|section| tr_fmt!("The template of {} has no section [{}]", m.name, section))
    }

    /// Leaves the operations from `first` on, which make `what`, to the hand where the template of the machine cannot
    /// write them: they would be missing in the program.
    fn leave_unwritten(&mut self, first: usize, what: &str, name: &str) {
        let Some(format) = &self.format else { return };
        for i in first..self.ops.len() {
            let o = &self.ops[i];
            if o.tool.is_none() {
                continue;
            }
            // A tap in a hole that is not there breaks.
            let no_hole = matches!(o.kind, OpKind::Tap { .. }) && self.ops.iter().any(|h| h.item == o.item && h.pos == o.pos && matches!(h.kind, OpKind::Manual { .. }));
            let why = match format {
                // Said once for the machine.
                Err(_) => None,
                Ok(_) if no_hole => Some(tr("The hole of the thread is not made on the machine").to_string()),
                Ok(t) => match Self::unwritten(self.m, t, o) {
                    None => continue,
                    why => why,
                },
            };
            if let Some(why) = why {
                let text = tr_fmt!("{}: {} is left to the hand: {}", name, what, why);
                if !self.problems.contains(&text) {
                    self.problems.push(text);
                }
            }
            let o = &mut self.ops[i];
            (o.tool, o.kind) = (None, OpKind::Manual { what: what.to_string() });
        }
    }

    fn pitch(&self, a: f32) -> f32 {
        (a * (1.0 - self.s.nibble_overlap.clamp(0.0, 0.9))).max(0.5)
    }

    /// The drill or round punch of another size for a hole of diameter `d`: that of an exception, or the next one
    /// by the strategy where the hole has none of its size.
    fn other_tool(&self, d: f32, what: Round) -> Option<&Tool> {
        let kind = self.m.kind.hole_tool()?;
        let off = |size: f32| (size - d).abs();
        let exception = self.m.exceptions.iter().filter(|x| off(x.diameter) < 0.05).min_by(|a, b| off(a.diameter).total_cmp(&off(b.diameter)));
        if let Some(t) = exception.and_then(|x| self.m.tool_by_number(x.tool)).filter(|t| t.kind == kind) {
            return Some(t);
        }
        let milled = kind == ToolKind::Drill && d > self.s.drill_max + 1e-4;
        if what != Round::Hole || milled || self.m.tool(kind, d, self.s.tolerance).is_some() {
            return None;
        }
        let next = |t: &&Tool| match self.s.next_tool {
            NextTool::None => false,
            NextTool::Smaller => t.diameter < d,
            NextTool::Bigger => t.diameter > d,
        };
        self.m.tools.iter().filter(|t| t.kind == kind && off(t.diameter) <= self.s.next_limit + 1e-4).filter(next).min_by(|a, b| off(a.diameter).total_cmp(&off(b.diameter)))
    }

    /// A round hole or opening of diameter `d`.
    fn round(&mut self, item: u64, c: P, d: f32, name: &str, what: Round) {
        let tol = self.s.tolerance;
        let contour = what == Round::Cutout && self.s.cutouts == Method::Contour;
        if let Some(t) = self.other_tool(d, what).cloned() {
            if (t.diameter - d).abs() > tol + 1e-4 {
                let of = if let Round::Core(thread) = what { format!("{name} {thread}") } else { name.to_string() };
                let text = tr_fmt!("{}: Ø{} with {}", of, super::num(d), t.name());
                // Equal holes of an item are named once.
                if !self.other_size.contains(&text) {
                    self.other_size.push(text);
                }
            }
            let kind = if t.kind == ToolKind::Drill { OpKind::Drill { diameter: t.diameter } } else { OpKind::Punch { turned: false } };
            return self.push(item, Some(&t), c, kind);
        }
        match self.m.kind {
            MachineKind::Punching => {
                if let Some(t) = self.m.tool(ToolKind::PunchRound, d, tol).filter(|_| !contour).cloned() {
                    self.push(item, Some(&t), c, OpKind::Punch { turned: false });
                } else if let Some(t) = self.m.largest(ToolKind::PunchRound, d * 0.5).cloned() {
                    let hits = circle_hits(c, d, t.diameter, self.pitch(t.diameter));
                    self.push(item, Some(&t), c, OpKind::Nibble { hits });
                } else {
                    self.manual(item, c, format!("Ø{}", super::num(d)), name);
                }
            }
            _ => {
                let drill = self.m.tool(ToolKind::Drill, d, tol).filter(|_| d <= self.s.drill_max + 1e-4 && !contour).cloned();
                if let Some(t) = drill {
                    self.push(item, Some(&t), c, OpKind::Drill { diameter: t.diameter });
                } else if let Some(t) = self.m.largest(ToolKind::Mill, d - 0.5).cloned() {
                    self.push(item, Some(&t), c, OpKind::MillCircle { diameter: d });
                } else {
                    self.manual(item, c, format!("Ø{}", super::num(d)), name);
                }
            }
        }
    }

    /// The round tool of a kind, at most `max` thick, for corners of `radius` (0: sharp): the largest that gets into
    /// them, else the thinnest there is.
    fn round_tool(&self, kind: ToolKind, max: f32, radius: f32) -> Option<Tool> {
        let fits = if radius > 0.0 { self.m.largest(kind, max.min(2.0 * radius)) } else { None };
        let thinnest = || self.m.tools.iter().filter(|t| t.kind == kind && t.diameter <= max + 1e-4).min_by(|a, b| a.diameter.total_cmp(&b.diameter));
        fits.or_else(|| if radius > 0.0 { thinnest() } else { self.m.largest(kind, max) }).cloned()
    }

    /// An opening that is turned, has rounded corners or is no rectangle, along its contour.
    fn shaped(&mut self, o: &Opening, name: &str) {
        let (w, h) = (o.w, o.h);
        let punching = self.m.kind == MachineKind::Punching;
        if punching && o.shape == CutoutShape::Rect && o.angle == 0.0 && self.s.cutouts == Method::Auto && self.m.tools.iter().any(|t| t.fits_rect(w, h)) {
            // A punch of the size is made with the corners of the cutout.
            return self.rect(o.item, o.center, w, h, name);
        }
        let short = w.min(h);
        // As far as a corner can be rounded.
        let radius = o.radius.clamp(0.0, short / 2.0);
        let (kind, most) = if punching { (ToolKind::PunchRound, short * 0.5) } else { (ToolKind::Mill, short - 0.5) };
        let found = if o.shape == CutoutShape::Free {
            // The thickest that leaves no more than in a square corner, else the thinnest that gets round.
            let mut tools: Vec<&Tool> = self.m.tools.iter().filter(|t| t.kind == kind && t.diameter <= most + 1e-4).collect();
            tools.sort_by(|a, b| b.diameter.total_cmp(&a.diameter));
            let mut best: Option<(Tool, Vec<_>, f32)> = None;
            for t in tools {
                let Some(path) = contour::path(o, t.diameter) else { continue };
                let left = contour::left_over(o, &path, t.diameter);
                let done = left <= t.diameter * SQUARE_CORNER;
                best = Some((t.clone(), path, left));
                if done {
                    break;
                }
            }
            if let Some((t, _, left)) = best.as_ref().filter(|(t, _, left)| *left > t.diameter * SQUARE_CORNER) {
                self.problems.push(tr_fmt!("{}: {} leaves up to {} mm of the outline in a corner or a narrow place, to be finished by hand", name, t.name(), super::num((*left * 10.0).round() / 10.0)));
            }
            best.map(|(t, path, _)| (t, path))
        } else {
            self.round_tool(kind, most, radius).and_then(|t| contour::path(o, t.diameter).map(|path| (t, path)))
        };
        let Some((t, path)) = found else {
            return self.manual(o.item, o.center, o.size_text(), name);
        };
        if radius > 0.0 && t.diameter / 2.0 > radius + 0.01 {
            self.problems.push(tr_fmt!("{}: the corners of the cutout get a radius of {} mm instead of {} mm, {} has no thinner tool", name, super::num(t.diameter / 2.0), super::num(radius), self.m.name));
        }
        let kind = if punching { OpKind::Nibble { hits: contour::hits(&path, self.pitch(t.diameter)) } } else { OpKind::MillContour { shape: o.shape, w, h, angle: o.angle, radius, path } };
        self.push(o.item, Some(&t), o.center, kind);
    }

    fn rect(&mut self, item: u64, c: P, w: f32, h: f32, name: &str) {
        let what = || format!("{} x {}", super::num(w), super::num(h));
        match self.m.kind {
            MachineKind::Punching => {
                let exact = self.m.tools.iter().find(|t| t.fits_rect(w, h)).filter(|_| self.s.cutouts == Method::Auto).cloned();
                if let Some(t) = exact {
                    let turned = (t.diameter - w).abs() >= 0.05;
                    self.push(item, Some(&t), c, OpKind::Punch { turned });
                    return;
                }
                // The largest square punch that fits, else a round one.
                let square = self.m.tools.iter().filter(|t| t.kind == ToolKind::PunchRect && (t.diameter - t.height).abs() < 0.05 && t.diameter <= w.min(h) * 0.5 + 1e-4).max_by(|a, b| a.diameter.total_cmp(&b.diameter));
                let tool = square.or_else(|| self.m.largest(ToolKind::PunchRound, w.min(h) * 0.5)).cloned();
                match tool {
                    Some(t) => {
                        let hits = rect_hits(c, w, h, t.diameter, self.pitch(t.diameter));
                        self.push(item, Some(&t), c, OpKind::Nibble { hits });
                    }
                    None => self.manual(item, c, what(), name),
                }
            }
            _ => match self.m.largest(ToolKind::Mill, w.min(h) - 0.5).cloned() {
                Some(t) => self.push(item, Some(&t), c, OpKind::MillRect { w, h }),
                None => self.manual(item, c, what(), name),
            },
        }
    }
}

/// Plans the machining of a sheet of an enclosure (a face or a leaf of the door) on a
/// machine.
pub fn plan(prj: &Project, enc: usize, sheet: impl Into<Sheet>, m: &Machine, s: &Strategy) -> Plan {
    let sheet = sheet.into();
    let face = sheet.face;
    let e = &prj.layout.enclosures[enc];
    let (fw, fh) = sheet.size(e);
    let title = sheet.title(e);
    let t = thickness(e, face);
    let name = |id: u64| e.item(id).map(|i| if i.kind == ItemKind::Device { i.tag.clone() } else { i.kind.title().to_string() }).unwrap_or_default();
    let format = template::check(m).transpose().map(|own| {
        let usable = m.feed > 0.0 && [fw, fh, t, m.feed].into_iter().all(template::usable);
        own.and_then(|own| if usable { Ok(own) } else { Err(format!("{}: {}", m.name, tr("A place, a size or the feed is no usable number"))) })
    });
    let mut b = Builder { m, s, ops: Vec::new(), problems: Vec::new(), other_size: Vec::new(), format };
    if let Some(Err(e)) = &b.format {
        b.problems.push(tr_fmt!("{} – nothing is made on it", e));
    }
    if m.kind == MachineKind::Busbar {
        b.problems.push(tr_fmt!("{} is a busbar machine and makes no sheets", m.name));
    } else if let Err(e) = check_exceptions(m) {
        // A merge or another program can leave an exception without its tool.
        b.problems.push(e);
    }
    let fits = |a: f32, b: f32| (fw <= a + 0.01 && fh <= b + 0.01) || (fw <= b + 0.01 && fh <= a + 0.01);
    if !fits(m.area.0, m.area.1) {
        b.problems.push(tr_fmt!("{}: the {} ({} x {} mm) is larger than the working area of {}", e.name, title, super::num(fw), super::num(fh), m.name));
    }
    if t > m.max_thickness + 1e-4 {
        b.problems.push(tr_fmt!("{}: the {} is {} mm thick, {} takes at most {} mm", e.name, title, super::num(t), m.name, super::num(m.max_thickness)));
    }
    let unsure = crate::production::unsure(e, prj, sheet);
    let named = |ids: &[u64]| ids.iter().map(|id| crate::panel::item_name(e, *id)).collect::<Vec<_>>();
    let holes = sheet_holes(e, prj, sheet);
    let mut taps = Vec::new();
    for h in &holes {
        let n = name(h.item);
        if h.fastening == Fastening::Stud {
            b.push(h.item, None, h.pos, OpKind::Stud { thread: h.thread_size.clone() });
            continue;
        }
        let first = b.ops.len();
        b.round(h.item, h.pos, h.diameter, &n, if h.thread.is_empty() { Round::Hole } else { Round::Core(&h.thread) });
        b.leave_unwritten(first, &format!("Ø{}", super::num(h.diameter)), &n);
        if !h.thread.is_empty() {
            taps.push((h.item, h.pos, h.thread.clone(), n));
        }
    }
    let mut untapped = 0;
    for (item, pos, thread, n) in taps {
        let size: f32 = thread.trim_start_matches('M').parse().unwrap_or(0.0);
        // A tap in a hole that is left to the hand runs into the solid sheet; `leave_unwritten` says it for a template.
        let hole = b.format.is_some() || !b.ops.iter().any(|o| o.item == item && o.pos == pos && matches!(o.kind, OpKind::Manual { .. }));
        match m.tool(ToolKind::Tap, size, 0.01).filter(|_| s.tap && hole).cloned() {
            Some(tool) => {
                let first = b.ops.len();
                b.push(item, Some(&tool), pos, OpKind::Tap { thread: thread.clone() });
                b.leave_unwritten(first, &thread, &n);
            }
            None => untapped += 1,
        }
    }
    if untapped > 0 {
        b.problems.push(tr_fmt!("{}: {} threads on the {} are cut by hand", e.name, untapped, title));
    }
    for o in sheet_openings(e, prj, sheet) {
        let n = name(o.item);
        if crate::production::over_edge(&o, fw) {
            // Over the joint between two leaves of the door: the machine would leave the sheet.
            b.problems.push(tr_fmt!("{}: the cutout for {} reaches over the joint between the door leaves and is cut by hand", e.name, n));
            b.push(o.item, None, o.center, OpKind::Manual { what: o.size_text() });
            continue;
        }
        let first = b.ops.len();
        if o.round {
            b.round(o.item, o.center, o.w, &n, Round::Cutout);
        } else if o.angle != 0.0 || o.radius > 0.0 || !o.is_rect() {
            b.shaped(&o, &n);
        } else {
            b.rect(o.item, o.center, o.w, o.h, &n);
        }
        b.leave_unwritten(first, &o.size_text(), &n);
    }
    b.hold(name);
    if s.rework && b.ops.iter().any(|o| !o.tabs.is_empty()) {
        b.problems.extend(can_rework(m).err());
    }
    if b.format.is_some() && template::clean(&e.name) != e.name {
        b.problems.push(tr_fmt!("{}: characters of this name that could end a comment or a line are written as _ in the program", e.name));
    }
    let (program, renamed) = super::program_names::name(prj, enc, Some(sheet), m);
    b.problems.extend(renamed);
    let Builder { ops, problems, other_size, .. } = b;
    let mut out = Plan { enclosure: e.name.clone(), stem: super::program_stem(prj, enc), face, leaf: sheet.leaf, sheet: sheet.key(e), program, machine: m.id.clone(), width: fw, height: fh, thickness: t, ops: order(ops, m, s.optimize), travel: 0.0, milled: 0.0, tool_changes: 0, time: 0.0, problems, other_size, assumed: named(&unsure.assumed), left_out: named(&unsure.left_out) };
    estimate(&mut out, m);
    out
}

/// Rank of an operation in the program: drilling and punching before tapping, milling
/// last; manual work and studs after the machine.
fn rank(o: &Operation, m: &Machine) -> (u8, u32) {
    let kind = |n| m.tool_by_number(n).map(|t| t.kind);
    match (&o.kind, o.tool) {
        (OpKind::Drill { .. } | OpKind::Punch { .. } | OpKind::Nibble { .. }, Some(n)) => (if kind(n) == Some(ToolKind::PunchRect) { 1 } else { 0 }, n),
        (OpKind::Tap { .. }, Some(n)) => (2, n),
        (OpKind::MillCircle { .. } | OpKind::MillRect { .. } | OpKind::MillContour { .. }, Some(n)) => (3, n),
        (OpKind::Stud { .. }, _) => (4, 0),
        _ => (5, 0),
    }
}

/// Groups the operations by tool (drills and punches by size) and orders each group
/// by the shortest path from the end of the previous group.
pub fn order(mut ops: Vec<Operation>, m: &Machine, optimize: bool) -> Vec<Operation> {
    let size = |o: &Operation| o.tool.and_then(|n| m.tool_by_number(n)).map(|t| t.diameter).unwrap_or(0.0);
    ops.sort_by(|a, b| rank(a, m).0.cmp(&rank(b, m).0).then(size(a).total_cmp(&size(b))).then(rank(a, m).1.cmp(&rank(b, m).1)));
    let mut out: Vec<Operation> = Vec::with_capacity(ops.len());
    let mut at = p(0.0, 0.0);
    let mut i = 0;
    while i < ops.len() {
        let key = (rank(&ops[i], m), ops[i].tool);
        let j = ops[i..].iter().position(|o| (rank(o, m), o.tool) != key).map(|k| i + k).unwrap_or(ops.len());
        let mut group: Vec<Operation> = ops[i..j].to_vec();
        let mut path = Vec::with_capacity(group.len());
        while !group.is_empty() {
            let k = (0..group.len()).min_by(|&a, &b| group[a].pos.dist(at).total_cmp(&group[b].pos.dist(at))).unwrap();
            let o = group.swap_remove(k);
            at = o.pos;
            path.push(o);
        }
        if optimize {
            two_opt(&mut path, out.last().map(|o| o.pos).unwrap_or(p(0.0, 0.0)));
            at = path.last().map(|o| o.pos).unwrap_or(at);
        }
        out.extend(path);
        i = j;
    }
    for (k, o) in out.iter_mut().enumerate() {
        o.seq = k + 1;
    }
    out
}

/// 2-opt improvement of an open path starting at `start`.
fn two_opt(path: &mut [Operation], start: P) {
    let n = path.len();
    if !(3..=400).contains(&n) {
        return;
    }
    let pos = |path: &[Operation], i: usize| if i == 0 { start } else { path[i - 1].pos };
    let mut improved = true;
    let mut rounds = 0;
    while improved && rounds < 50 {
        improved = false;
        rounds += 1;
        for i in 0..n - 1 {
            for j in i + 1..n {
                let (a, b) = (pos(path, i), path[i].pos);
                let (c, next) = (path[j].pos, path.get(j + 1).map(|o| o.pos));
                let before = a.dist(b) + next.map(|d| c.dist(d)).unwrap_or(0.0);
                let after = a.dist(c) + next.map(|d| b.dist(d)).unwrap_or(0.0);
                if after + 1e-3 < before {
                    path[i..=j].reverse();
                    improved = true;
                }
            }
        }
    }
}

/// Rapid travel, milling path, tool changes and time of a plan.
pub fn estimate(plan: &mut Plan, m: &Machine) {
    let (mut travel, mut milled, mut changes, mut hits) = (0.0, 0.0, 0, 0);
    let mut at = p(0.0, 0.0);
    let mut tool = None;
    for o in plan.ops.iter().filter(|o| o.tool.is_some()) {
        if o.tool != tool {
            changes += 1;
            tool = o.tool;
        }
        if o.rework {
            // Straight from tab to tab.
            for piece in super::post::pieces(o, m, o.tool.unwrap()) {
                travel += at.dist(piece[0].to);
                milled += contour::length(&piece);
                at = piece[piece.len() - 1].to;
            }
            continue;
        }
        let first = match &o.kind {
            OpKind::Nibble { hits } => hits.first().copied().unwrap_or(o.pos),
            OpKind::MillContour { path, .. } => path.first().map_or(o.pos, |m| m.to),
            _ => o.pos,
        };
        travel += at.dist(first);
        at = first;
        hits += o.kind.hits();
        match &o.kind {
            OpKind::Nibble { hits } => {
                for w in hits.windows(2) {
                    travel += w[0].dist(w[1]);
                }
                at = hits.last().copied().unwrap_or(at);
            }
            OpKind::MillCircle { diameter } => {
                let r = m.tool_by_number(o.tool.unwrap()).map(|t| (diameter - t.diameter) / 2.0).unwrap_or(0.0);
                milled += std::f32::consts::TAU * r.max(0.0);
            }
            OpKind::MillRect { w, h } => {
                let d = m.tool_by_number(o.tool.unwrap()).map(|t| t.diameter).unwrap_or(0.0);
                milled += 2.0 * ((w - d).max(0.0) + (h - d).max(0.0));
            }
            OpKind::MillContour { path, .. } => milled += contour::length(path),
            _ => {}
        }
        // Over a tab the tool goes at rapid speed.
        let lifted: f32 = o.tabs.iter().map(|[from, to]| to - from).sum();
        milled -= lifted;
        travel += lifted;
    }
    travel += at.dist(p(0.0, 0.0));
    plan.travel = travel;
    plan.milled = milled;
    plan.tool_changes = changes;
    let secs = travel / m.rapid.max(1.0) * 60.0 + milled / m.feed.max(1.0) * 60.0 + hits as f32 * m.hit_time + changes as f32 * m.tool_change;
    plan.time = secs * m.time_factor.max(0.01);
}

/// Machining time as text (`12 min 5 s`).
pub fn duration(secs: f32) -> String {
    let s = secs.round().max(0.0) as u64;
    if s >= 60 { tr_fmt!("{} min {} s", s / 60, s % 60) } else { tr_fmt!("{} s", s) }
}
