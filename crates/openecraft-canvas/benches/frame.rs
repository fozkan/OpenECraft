//! Frame budgets of `docs/architecture.md` ("Benchmarks", roadmap 1.4): a frame of the page
//! editor as the window draws it, `Editor::ui` in a headless `egui::Context` of 1920 × 1080
//! points and egui's tessellation, on a schematic page of the benchmark projects of
//! `sample::bench_project` and on the page of 100,000 entities of `sample::big_page_project`.
//!
//!     cargo bench -p openecraft-canvas --bench frame               # 1,000 pages
//!     cargo bench -p openecraft-canvas --bench frame -- 5000       # one size: 1000, 5000, big
//!     cargo bench -p openecraft-canvas --bench frame -- all        # all three, and the hit tests
//!     cargo bench -p openecraft-canvas --bench frame -- hit        # hit tests and object snaps only
//!     cargo bench -p openecraft-canvas --bench frame -- big drag   # one scenario of one size
//!
//! Scenarios: 120 frames panning, 60 zooming, 120 dragging a symbol one grid step each (the
//! session's refresh after each, measured apart as the app runs it) and 60 alternating
//! between 1.0 and 1.5 pixels per point (two windows of different scale); on the big page,
//! whose frames take seconds with the painter, a twelfth of these. Per frame: the
//! processor time of the canvas (UI pass and tessellation; median and 95th percentile), the
//! bytes uploaded (vertices, indices and texture updates) and the draw calls (meshes) the
//! glow painter would make of the tessellated output. The time of the graphics card itself
//! is not measured here: no runner has one; the frame statistics of the editor
//! (`frame_stats`) are to gain it for a run by hand.
//!
//! `hit` (also run by `all` and without a size): 2,000 hit tests of the pointer (`Editor::hit`) and 2,000 object snaps of all
//! kinds on a page of 50,000 objects, each timed on its own (roadmap 1.5: under 1 ms).
//!
//! The page is drawn from the retained scene (`scene2d`), as the editor does by default: the bytes and
//! draw calls of its `SceneStats` are added to those of the painter's meshes. `OEC_GPU_PAGES=0` measures
//! the painter, for which the limits are too low. `pages` turns through 120 pages (of the big project: its
//! one) and back, with the memory of the pages kept.

use egui::epaint::{Primitive, Vertex};
use egui::{pos2, vec2, Event, Pos2, RawInput, Rect, Vec2, ViewportId, ViewportInfo};
use openecraft_api::Plugins;
use openecraft_canvas::editor::Editor;
use openecraft_core::geom::{p, P};
use openecraft_core::sample::{bench_project, big_page_project, BENCH_SEED, BENCH_SIZES};
use openecraft_core::spatial::{PageIndex, SnapKind, SnapKinds};
use openecraft_session::session::{HeldCopy, Session};
use std::time::Instant;

const SCREEN: Vec2 = vec2(1920.0, 1080.0);
/// The scenarios a second word on the command line may name.
const SCENARIOS: [&str; 5] = ["pan", "zoom", "scale", "drag", "pages"];

/// `target`: the budget (60 fps: 16 ms per frame), only reported. `limit`: what CI enforces per
/// size (1,000 pages, 5,000 pages, the big page), with the retained scene: a few times what a
/// desktop measured, as CI runs on slower machines, and in milliseconds a page that is recorded in
/// a pan or a zoom again still exceeds. The drag records the page in every frame, and its limits are
/// still those of the painter.
struct Budget {
    name: &'static str,
    unit: &'static str,
    target: Option<f64>,
    limit: [f64; 3],
}

/// The 95th percentile of the processor time of a frame of the canvas.
const PAN: Budget = Budget { name: "pan, canvas", unit: "ms", target: Some(16.0), limit: [5.0, 5.0, 16.0] };
const ZOOM: Budget = Budget { name: "zoom, canvas", unit: "ms", target: Some(16.0), limit: [5.0, 5.0, 30.0] };
const DRAG: Budget = Budget { name: "drag, canvas", unit: "ms", target: Some(16.0), limit: [35.0, 35.0, 5_000.0] };
/// The session's commit and refresh of a drag frame; on 5,000 pages its history and analysis
/// grow with the project (plan question 1), so that limit stays wide until measured nightly.
const DRAG_SESSION: Budget = Budget { name: "drag, session", unit: "ms", target: None, limit: [60.0, 10_000.0, 100.0] };
const SCALE: Budget = Budget { name: "scale 1/1.5, canvas", unit: "ms", target: Some(16.0), limit: [10.0, 10.0, 1_500.0] };
/// The median of the bytes a pan frame uploads: the target of the retained scene is none of geometry.
const PAN_BYTES: Budget = Budget { name: "pan, upload per frame,", unit: "KB", target: Some(0.0), limit: [2_000.0, 2_000.0, 100.0] };
const PAN_CALLS: Budget = Budget { name: "pan, draw calls,", unit: "", target: None, limit: [10.0, 10.0, 10.0] };

/// The 95th percentile of one hit test and of one object snap: the promise of roadmap 1.5 is the limit too.
const HIT: Budget = Budget { name: "hit test", unit: "µs", target: Some(1000.0), limit: [1000.0; 3] };
const SNAP: Budget = Budget { name: "object snap", unit: "µs", target: Some(1000.0), limit: [1000.0; 3] };

/// What the frames of a scenario measured.
#[derive(Default)]
struct Frames {
    canvas: Vec<f64>,
    session: Vec<f64>,
    bytes: Vec<f64>,
    calls: Vec<f64>,
    /// Font textures uploaded whole after the first frame: atlas rebuilds.
    atlas: usize,
    /// Of the bytes, those of the retained scene; the texts it laid out, all frames together.
    scene: Vec<f64>,
    texts: usize,
    /// The frames in which the scene was recorded.
    recorded: usize,
}

fn percentile(v: &[f64], p: f64) -> f64 {
    let mut t = v.to_vec();
    t.sort_by(f64::total_cmp);
    t[(((t.len() as f64) * p).ceil() as usize).clamp(1, t.len()) - 1]
}

fn median(v: &[f64]) -> f64 {
    percentile(v, 0.5)
}

/// The statistic a time budget is checked with and its name: the 95th percentile, or the median
/// when there are too few frames for a percentile below the slowest one (the big page).
fn stat(v: &[f64]) -> (f64, &'static str) {
    if v.len() >= 20 { (percentile(v, 0.95), "p95") } else { (median(v), "median") }
}

/// The page editor in its own context, on one page of a session.
struct Harness {
    ctx: egui::Context,
    ed: Editor,
    session: Session,
    held: HeldCopy,
    plugins: Plugins,
    page: usize,
    time: f64,
    first: bool,
}

impl Harness {
    fn new(prj: openecraft_core::model::Project, page: usize) -> Harness {
        Harness::drawn(prj, page, openecraft_canvas::scene2d::gpu::wanted(true))
    }

    /// [`Harness::new`] with the retained scene (`gpu_pages`) or the painter.
    fn drawn(prj: openecraft_core::model::Project, page: usize, gpu_pages: bool) -> Harness {
        let plugins = Plugins::new(Vec::<String>::new());
        let mut session = Session::new(prj, None);
        session.wait_opened(&plugins);
        let ctx = egui::Context::default();
        openecraft_ui::fonts::install(&ctx, &[]);
        let mut h = Harness { ctx, ed: Editor::default(), session, held: HeldCopy::default(), plugins, page, time: 0.0, first: true };
        h.ed.gpu_pages = gpu_pages;
        // The view fits the page; the font atlas is filled.
        for _ in 0..3 {
            h.frame(Vec::new(), 1.0, None, None);
        }
        h
    }

    /// One frame of the window: the canvas (UI pass and tessellation), then, with `editing`
    /// given, the session's part as the app runs it around the panes (`project_windows_ui.rs`):
    /// the commit of finished edits (none while the mouse is down) and the refresh.
    fn frame(&mut self, events: Vec<Event>, ppp: f32, editing: Option<bool>, f: Option<&mut Frames>) {
        self.time += 1.0 / 60.0;
        let viewports = std::iter::once((ViewportId::ROOT, ViewportInfo { native_pixels_per_point: Some(ppp), ..Default::default() })).collect();
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)), viewports, events, time: Some(self.time), ..Default::default() };
        let at = Instant::now();
        let idx = std::mem::take(&mut self.session.index);
        let (ed, session, held, page) = (&mut self.ed, &mut self.session, &mut self.held, self.page);
        // As the app draws the page: read in place, a frame that writes gives its change as ops.
        let mut out = self.ctx.run_ui(input, |ui| {
            let mut prj = openecraft_core::engine::CopyOnWrite::with_copy(&session.prj, held.take(&session.prj));
            ed.shown_state = Some(session.shown_state());
            ed.ui(ui, &mut prj, page, &idx, &session.analysis);
            let ops = prj.ops();
            let copy = prj.into_copy().filter(|_| ed.busy());
            session.apply_typed(ops).expect("the ops of a frame fit the project");
            held.keep(&session.prj, copy);
        });
        let prims = self.ctx.tessellate(out.shapes, out.pixels_per_point);
        let canvas = at.elapsed().as_secs_f64() * 1000.0;
        self.session.index = idx;
        let at = Instant::now();
        if let Some(editing) = editing {
            self.session.commit(!editing);
            self.session.refresh(&self.plugins, editing);
        }
        let session = at.elapsed().as_secs_f64() * 1000.0;
        let (mut bytes, mut calls, mut atlas) = (0, 0, 0);
        let scene = self.ed.scene_stats.unwrap_or_default();
        for p in &prims {
            if let Primitive::Mesh(m) = &p.primitive {
                bytes += m.vertices.len() * std::mem::size_of::<Vertex>() + m.indices.len() * 4;
                calls += 1;
            }
        }
        bytes += scene.bytes;
        calls += scene.draw_calls;
        for (id, deltas) in &out.textures_delta.set {
            for d in deltas {
                bytes += d.image.width() * d.image.height() * 4;
                atlas += usize::from(*id == egui::TextureId::default() && d.pos.is_none() && !self.first);
            }
        }
        out.textures_delta.clear();
        self.first = false;
        if let Some(f) = f {
            f.canvas.push(canvas);
            f.session.push(session);
            f.bytes.push(bytes as f64 / 1024.0);
            f.calls.push(calls as f64);
            f.scene.push(scene.bytes as f64 / 1024.0);
            f.texts += scene.texts.texts;
            f.recorded += usize::from(scene.recorded);
            f.atlas += atlas;
        }
    }

    /// Back to the whole page in view.
    fn fit(&mut self) {
        self.ed.fit_pending = true;
        self.frame(Vec::new(), 1.0, None, None);
    }

    /// Where a page point is on the screen.
    fn screen(&self, q: openecraft_core::geom::P) -> Pos2 {
        pos2(self.ed.offset.x + q.x * self.ed.zoom, self.ed.offset.y + q.y * self.ed.zoom)
    }
}

/// `n` frames (120), each moving the view by a few points, back and forth.
fn pan(h: &mut Harness, n: usize) -> Frames {
    h.fit();
    let mut f = Frames::default();
    for k in 0..n {
        let dir = if k / 30 % 2 == 0 { 1.0 } else { -1.0 };
        h.ed.offset += vec2(8.0, 4.0) * dir;
        h.frame(Vec::new(), 1.0, None, Some(&mut f));
    }
    f
}

/// `n` frames (60), the first half zooming in about the middle of the window by 5 % each, the
/// second half zooming out.
fn zoom(h: &mut Harness, n: usize) -> Frames {
    h.fit();
    let mut f = Frames::default();
    let middle = SCREEN / 2.0;
    for k in 0..n {
        let factor = if k < n / 2 { 1.05 } else { 1.0 / 1.05 };
        let at = (middle - h.ed.offset) / h.ed.zoom;
        h.ed.zoom *= factor;
        h.ed.offset = middle - at * h.ed.zoom;
        h.frame(Vec::new(), 1.0, None, Some(&mut f));
    }
    f
}

/// `n` frames (60) of one page, alternating between 1.0 and 1.5 pixels per point.
fn scale(h: &mut Harness, n: usize) -> Frames {
    h.fit();
    let mut f = Frames::default();
    for k in 0..n {
        h.frame(Vec::new(), if k % 2 == 0 { 1.0 } else { 1.5 }, None, Some(&mut f));
    }
    f
}

/// A symbol dragged with the mouse, one grid step per frame for `n` frames (120): 30 steps one
/// way and 30 back; the session refreshes after every frame as the app does while the mouse is down.
fn drag(h: &mut Harness, n: usize) -> Frames {
    h.fit();
    let sym = h.session.prj.pages[h.page].symbols[3].clone();
    // On a dense page fitted to the window the press finds a neighbour of the symbol first:
    // zoom in about the symbol, as a user would, until a grid step is 16 points.
    if h.ed.grid * h.ed.zoom < 16.0 {
        h.ed.zoom = 16.0 / h.ed.grid;
        h.ed.offset = SCREEN / 2.0 - vec2(sym.pos.x, sym.pos.y) * h.ed.zoom;
        h.frame(Vec::new(), 1.0, None, None);
    }
    let from = h.screen(sym.pos);
    let button = |pos, pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.frame(vec![Event::PointerMoved(from)], 1.0, Some(false), None);
    h.frame(vec![button(from, true)], 1.0, Some(true), None);
    let step = h.ed.grid * h.ed.zoom;
    let (mut f, mut x, mut moved) = (Frames::default(), 0.0, false);
    for k in 0..n {
        x += if k / 30 % 2 == 0 { step } else { -step };
        h.frame(vec![Event::PointerMoved(from + vec2(x, 0.0))], 1.0, Some(true), Some(&mut f));
        moved |= h.session.prj.pages[h.page].symbols.iter().any(|s| s.id == sym.id && s.pos != sym.pos);
    }
    // The release commits the drag as one undo step and the analysis follows: part of the
    // scenario's session time.
    h.frame(vec![button(from + vec2(x, 0.0), false)], 1.0, Some(false), Some(&mut f));
    assert!(moved, "the drag did not move symbol {} at {:?} (zoom {}, grid {}, selection {:?})", sym.id, sym.pos, h.ed.zoom, h.ed.grid, h.ed.selection);
    f
}

/// The pages from the middle of the project on, 120 at most, turned through and back to the first; prints
/// the bytes of a page and of all that are kept (none without the retained scene).
fn pages(h: &mut Harness, what: &str) {
    let first = h.page;
    let shown: Vec<usize> = (first..h.session.prj.pages.len()).take(120).collect();
    let mut f = Frames::default();
    let mut bytes = Vec::new();
    for page in shown.iter().chain(shown.iter().rev()) {
        h.page = *page;
        h.frame(Vec::new(), 1.0, None, Some(&mut f));
        bytes.push(h.ed.scene_stats.unwrap_or_default().page_bytes as f64 / 1024.0);
    }
    h.page = first;
    let kept = h.ed.scene_stats.unwrap_or_default();
    let there = &f.canvas[..shown.len()];
    let back = &f.canvas[shown.len()..];
    println!(
        "{what:<10} {} pages turned through: median {:.1} ms, back {:.1} ms; {} of {} frames recorded; {:.0} KB per page (largest {:.0}), {} pages kept with {:.1} MB",
        shown.len(), median(there), median(back), f.recorded, f.canvas.len(), median(&bytes), percentile(&bytes, 1.0), kept.kept_pages, kept.kept_bytes as f64 / f64::from(1 << 20)
    );
}

/// The page of 50,000 objects of the hit tests: 10,000 symbols, 30,000 wires and 10,000 texts of the big page.
fn page_of_50_000() -> openecraft_core::model::Project {
    let mut prj = big_page_project(BENCH_SEED);
    let page = &mut prj.pages[0];
    page.wires.truncate(30_000);
    page.texts.truncate(10_000);
    page.graphics_mut().ref_drawings_mut().clear();
    assert_eq!(page.symbols.len() + page.wires.len() + page.texts.len(), 50_000);
    prj
}

/// Hit tests of the editor and object snaps at 2,000 places of the page of 50,000 objects, half of them on a wire.
fn hits() -> bool {
    // The retained scene: the painter takes seconds for a frame of this page, and no frame is measured.
    let h = Harness::drawn(page_of_50_000(), 0, true);
    let prj = &h.session.prj;
    let page = &prj.pages[0];
    let at = |i: usize| -> P {
        let w = &page.wires[i * 7919 % page.wires.len()];
        if i.is_multiple_of(2) { w.a + (w.b - w.a) * 0.5 } else { w.a + p(3.1, 2.3) }
    };
    let on = [SnapKind::Endpoint, SnapKind::Midpoint, SnapKind::Intersection, SnapKind::Centre, SnapKind::Perpendicular, SnapKind::Tangent].into_iter().fold(SnapKinds::default(), SnapKinds::toggled);
    let index = PageIndex::of_page(prj, 0);
    let (mut hit, mut snap, mut found) = (Vec::new(), Vec::new(), [0, 0]);
    // The first call builds the index of the page, as the first move of the pointer after an edit does.
    let started = Instant::now();
    std::hint::black_box(h.ed.hit(prj, 0, at(0)));
    let first = started.elapsed().as_secs_f64() * 1000.0;
    for i in 0..2000 {
        let q = at(i);
        let t = Instant::now();
        found[0] += usize::from(std::hint::black_box(h.ed.hit(prj, 0, q)).is_some());
        hit.push(t.elapsed().as_secs_f64() * 1e6);
        let t = Instant::now();
        found[1] += usize::from(std::hint::black_box(index.snap(q, 2.0, Some(p(400.0, 400.0)), on)).is_some());
        snap.push(t.elapsed().as_secs_f64() * 1e6);
    }
    assert!(found[0] >= 1000 && found[1] >= 1000, "found {found:?} of 2000");
    let extra = |v: &[f64]| format!("   (median {:.1} µs, slowest {:.1} µs)", median(v), percentile(v, 1.0));
    let hit_ok = report("50,000 obj", 0, &HIT, stat(&hit), &format!("{}   first with the index: {first:.1} ms", extra(&hit)));
    report("50,000 obj", 0, &SNAP, stat(&snap), &extra(&snap)) && hit_ok
}

/// Prints one result, `stat` naming its statistic, and returns whether it is within its CI limit.
fn report(what: &str, size: usize, b: &Budget, (value, stat): (f64, &str), extra: &str) -> bool {
    let limit = b.limit[size];
    let target = b.target.map_or("-".to_string(), |t| format!("{t:.0}"));
    let note = if value > limit { "OVER LIMIT" } else if b.target.is_some_and(|t| value > t) { "over target" } else { "ok" };
    let name = format!("{} {stat}", b.name);
    println!("{what:<10} {name:<34} {value:>10.1} {:<2}   target {target:>5}   CI limit {limit:>8.0}   {note}{extra}", b.unit);
    value <= limit
}

/// The extra text of a scenario's line: median canvas time, upload and draw calls per frame, and
/// the atlas rebuilds, and the scene's part of the upload and the texts it laid out.
fn times(f: &Frames) -> String {
    format!("   (median {:.1} ms, upload {:.0} KB, {:.0} draw calls, {} atlas rebuilds; scene: upload {:.0} KB, {} texts laid out, {} of {} frames recorded)", median(&f.canvas), median(&f.bytes), median(&f.calls), f.atlas, median(&f.scene), f.texts, f.recorded, f.canvas.len())
}

fn main() {
    let mut args = std::env::args().skip(1).filter(|a| !a.starts_with('-'));
    let arg = args.next().unwrap_or_default();
    // An optional second word runs one scenario only: pan, zoom, scale or drag.
    let only = args.next();
    let run = |name: &str| only.as_deref().is_none_or(|o| o == name);
    // The sizes in the order of the limits: the benchmark projects, then the big page.
    let names: Vec<String> = BENCH_SIZES.iter().map(|n| n.to_string()).chain(["big".to_string()]).collect();
    let sizes: Vec<usize> = (0..names.len()).filter(|&i| arg == "all" || arg.is_empty() && i == 0 || arg == names[i]).collect();
    let hit = arg.is_empty() || arg == "all" || arg == "hit";
    if sizes.is_empty() && !hit {
        eprintln!("unknown size '{arg}': all, hit, {}", names.join(", "));
        std::process::exit(2);
    }
    if let Some(o) = only.as_deref().filter(|o| !SCENARIOS.contains(o)) {
        eprintln!("unknown scenario '{o}': {}", SCENARIOS.join(", "));
        std::process::exit(2);
    }
    let mut ok = !hit || hits();
    for size in sizes {
        let big = size == BENCH_SIZES.len();
        let (prj, page, what) = if big {
            (big_page_project(BENCH_SEED), 0, "big page".to_string())
        } else {
            (bench_project(BENCH_SIZES[size], BENCH_SEED), BENCH_SIZES[size] / 2, format!("{} pages", BENCH_SIZES[size]))
        };
        let mut h = Harness::new(prj, page);
        // A frame of the big page takes seconds with the painter: a twelfth of the frames.
        let n = |frames: usize| if big { frames / 12 } else { frames };
        if run("pan") {
            let f = pan(&mut h, n(120));
            ok &= report(&what, size, &PAN, stat(&f.canvas), &times(&f));
            ok &= report(&what, size, &PAN_BYTES, (median(&f.bytes), "median"), "");
            ok &= report(&what, size, &PAN_CALLS, (median(&f.calls), "median"), "");
        }
        if run("zoom") {
            let f = zoom(&mut h, n(60));
            ok &= report(&what, size, &ZOOM, stat(&f.canvas), &times(&f));
        }
        if run("scale") {
            let f = scale(&mut h, n(60));
            ok &= report(&what, size, &SCALE, stat(&f.canvas), &times(&f));
        }
        if run("pages") {
            pages(&mut h, &what);
        }
        if run("drag") {
            let f = drag(&mut h, n(120));
            ok &= report(&what, size, &DRAG, stat(&f.canvas), &times(&f));
            ok &= report(&what, size, &DRAG_SESSION, stat(&f.session), &format!("   (median {:.1} ms)", median(&f.session)));
        }
    }
    if !ok {
        eprintln!("frame budget exceeded");
        std::process::exit(1);
    }
}
