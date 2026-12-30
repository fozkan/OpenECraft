//! Speed budgets of `docs/architecture.md` ("Benchmarks"): measures opening (also of a project
//! folder from its files and from its open cache, with the memory of the open project, and one page of a drawn copy of it shown from the cache: the page and graphics files read, the drawings loaded and memory), an edit with
//! the analysis refresh, the longest frame while the analysis, the checks and a report run beside the window, drawing and switching a page and the full checks on the benchmark projects of
//! `sample::scale_project` (the projects of the upstream `scale` example, decision 0.12) and fails when one is over its CI limit; before them an own edit on 500 pages
//! (with `all`, `2000` and `scaling` also on 2,000, which fails when its time grows with the project); and the device
//! view on the structured variant of the project (`sample::structured_bench_project`, roadmap 2.41): opened, brought
//! up to date after an edit and filtered, with the grouping of the navigator today timed beside it.
//!
//!     cargo bench -p openecraft-analysis --bench speed               # 500 pages (ci.yml, every push)
//!     cargo bench -p openecraft-analysis --bench speed -- all        # 500, 2,000 and 5,000 pages
//!     cargo bench -p openecraft-analysis --bench speed -- 2000       # one size (bench.yml, nightly: 2000, 5000)
//!     cargo bench -p openecraft-analysis --bench speed -- scaling    # the own edit on 500 and 2,000 pages only
//!     cargo bench -p openecraft-analysis --bench speed -- goal       # the goal of phase 2 only: page and open reports after an edit
//!     cargo bench -p openecraft-analysis --bench speed -- block      # the block properties only
//!     cargo bench -p openecraft-analysis --bench speed -- layout     # the panel layout only
//!
//! No benchmark crate: each measurement is the median of a few runs of a closure (one run
//! at 5,000 pages).

use openecraft_api::Plugins;
use openecraft_core::analysis::{Analysis, Progress, QueryDb, Step};
use openecraft_core::engine::{Object, Op, PropRef, TypedOp, Value};
use openecraft_core::geom::P;
use openecraft_core::history::History;
use openecraft_core::model::prop_value::PropValue;
use openecraft_core::interchange;
use openecraft_core::model::{DeviceData, Page, Project, ReportId, ReportKind, Shape, SymbolInst};
use openecraft_core::phases;
use openecraft_core::{frame, ops};
use openecraft_core::render::{draw_page, Draw, Ink, Opts, VAnchor};
use openecraft_core::symbols::Anchor;
use openecraft_jobs::Runner;
use openecraft_session::session::Session;
use openecraft_core::sample::{scale_project, structured_bench_project, BENCH_SEED};
use openecraft_core::index::Index;
use openecraft_view::{device_groups_in, structure_tree, ViewParams};
use openecraft_core::store::cache::{self, Context};
use openecraft_core::store::layout::with_open_cache;
use openecraft_core::fsys::{self, Entry, FileSystem, Fs, Stat};
use openecraft_core::storage::{graphics, stamps};
use openecraft_core::store::{ProjectFolderStore, ProjectStore};
use std::collections::BTreeSet;
use std::alloc::{GlobalAlloc, Layout, System};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// `target_ms`: the budget of `docs/architecture.md` (None: the document names none); only
/// reported, as the editor does not reach it yet. `limit_ms`: what CI enforces for the
/// [`SIZES`] (roadmap 1.1, decision D-R8). The 500-page limits are the time measured ×1.5 (at
/// least 1 ms): on a CI machine (the largest of the nightly runs of 2026-12-07 to 12-10, at 1,000
/// pages), and those of the `scale` projects lowered to the time measured on them on 2026-12-25
/// (Windows, i7-12700, release) where that is less, until the first times of CI replace them; the others the wide margins from before.
/// The 2,000- and 5,000-page limits are the time measured there on 2026-12-25 (the larger of two runs,
/// one run each at 5,000 pages) ×1.5 where that is less than the margin before, until the first times of
/// CI replace them too; the cases over their limit kept it (page drawn and switched, full checks at 5,000
/// pages), and so did the edit frame with the analysis inline at 5,000 pages, whose one run took 0.5 s
/// against 40 s at 2,000 pages.
/// Limits are only ever lowered, to the newly measured time ×1.5 as work lands, never raised to
/// make a change pass (`docs/architecture/speed.md`); a case without a measurement yet keeps its margin.
struct Budget {
    name: &'static str,
    target_ms: Option<f64>,
    limit_ms: [f64; 3],
}

/// The pages of the benchmark projects: 500 on every push (ci.yml), 2,000 (the typical size) and
/// 5,000 nightly (bench.yml).
const SIZES: [usize; 3] = [500, 2000, 5000];

const OPEN: Budget = Budget { name: "open", target_ms: Some(1000.0), limit_ms: [360.0, 2510.0, 6300.0] };
// The project folder: 2,000 and 5,000 pages had the limits measured at 5,000 (plan 3.27 PR 6: the time on 24 threads
// under Windows plus half, times 4 for the four cores of CI's runners), lowered to the `scale` projects measured on
// 2026-12-25 ×1.5 ([`Budget`]; the open from the cache under 1 s at 5,000 pages, the target of plan 3.27). The open from
// the files alone was never timed on CI: on 500 pages it has the limit of the one that writes the cache too, as it does less.
const FOLDER_MISS: Budget = Budget { name: "open folder, cache written", target_ms: None, limit_ms: [700.0, 12_800.0, 23_200.0] };
const FOLDER_FILES: Budget = Budget { name: "open folder from its files", target_ms: None, limit_ms: [700.0, 15_500.0, 23_100.0] };
const FOLDER_HIT: Budget = Budget { name: "open folder from its cache", target_ms: Some(1000.0), limit_ms: [69.0, 270.0, 620.0] };
const FOLDER_SHOW: Budget = Budget { name: "open from cache, page shown", target_ms: Some(1000.0), limit_ms: [79.0, 470.0, 750.0] };
const FOLDER_SAVE: Budget = Budget { name: "save folder, cache written", target_ms: None, limit_ms: [600.0, 16_600.0, 104_000.0] };
const EDIT: Budget = Budget { name: "edit + analysis refresh", target_ms: Some(100.0), limit_ms: [53.0, 440.0, 4900.0] };
const EDIT_PARTS: Budget = Budget { name: "parts edit + analysis refresh", target_ms: Some(100.0), limit_ms: [44.0, 340.0, 1000.0] };
const EDIT_FRAME_WORKER: Budget = Budget { name: "edit frame, analysis on worker", target_ms: Some(100.0), limit_ms: [12.0, 180.0, 180.0] };
/// The longest frame while a command (print, export, report pages) waits for the tables of [`REPORTS`]
/// (`Session::reports_ready`, roadmap 1.3), and the time the same run takes where it holds up the window.
const REPORT_FRAME_WORKER: Budget = Budget { name: "report run frame, on worker", target_ms: Some(100.0), limit_ms: [120.0, 200_000.0, 200_000.0] };
const REPORT_FRAME_INLINE: Budget = Budget { name: "report run frame, inline", target_ms: None, limit_ms: [20_000.0, 400_000.0, 400_000.0] };
const REPORTS: [ReportKind; 4] = [ReportKind::DeviceList, ReportKind::BillOfMaterials, ReportKind::TerminalDiagram, ReportKind::ConnectionList];
/// The goal of phase 2 of the roadmap: from an edit ([`GOAL_EDITS`]) until the visible page is
/// drawn from the analysis of the edited project, and until the tables of [`REPORTS`], open in panes, are of it too
/// ([`goal_ms`]). The limits are the times of 2026-12-28 on a desktop with all changes of issue #2342, and half as much
/// again; those of the wired symbol are of 2026-12-28 (28 and 168 ms), before the branches of the issue for the netlists,
/// the wiring and the copy of the queries; with them it took 9.6 and 47 ms. 5,000 pages are not timed yet and keep a wide margin.
const GOAL: [[Budget; 2]; 3] = [
    [GOAL_PAGE, Budget { name: "  and the open reports", ..GOAL_PAGE }],
    [GOAL_WIRED, Budget { name: "  and the open reports, wired", ..GOAL_WIRED }],
    [GOAL_RETAGGED, Budget { name: "  and the open reports, retagged", ..GOAL_RETAGGED }],
];
/// What the edits of [`GOAL`] are, in its order.
const GOAL_EDITS: [&str; 3] = ["symbol without wires moved (not the usual case)", "symbol moved with its wires (the usual case)", "device retagged (its symbol without wires)"];
const GOAL_PAGE: Budget = Budget { name: "free symbol moved, page drawn", target_ms: Some(100.0), limit_ms: [255.0, 1_900.0, 100_000.0] };
const GOAL_WIRED: Budget = Budget { name: "wired symbol moved, page drawn", limit_ms: [42.0, 252.0, 100_000.0], ..GOAL_PAGE };
const GOAL_RETAGGED: Budget = Budget { name: "device retagged, page drawn", limit_ms: [305.0, 2_215.0, 100_000.0], ..GOAL_PAGE };
/// How often each edit of [`GOAL`] is timed; the median counts.
const GOAL_ROUNDS: usize = 7;
/// How often the steps of each edit are timed ([`goal_steps`]); the median counts.
const GOAL_STEP_ROUNDS: usize = 3;
const EDIT_FRAME_INLINE: Budget = Budget { name: "edit frame, analysis inline", target_ms: None, limit_ms: [2_900.0, 61_000.0, 400_000.0] };
const SNAPSHOT: Budget = Budget { name: "snapshot (project + queries)", target_ms: Some(10.0), limit_ms: [2.1, 31.0, 64.0] };
const COMMIT: Budget = Budget { name: "commit one edit (tracked)", target_ms: Some(10.0), limit_ms: [1.0, 1.0, 2.6] };
const OWN_EDIT: Budget = Budget { name: "own edit (session commit)", target_ms: Some(10.0), limit_ms: [2.6, 10.0, 10.0] };
/// [`OWN_EDIT`] on a page with a wire of a cable: the limits are those of the other pages, not measured on CI yet.
const OWN_EDIT_CABLED: Budget = Budget { name: "own edit on a page with a cable", target_ms: Some(10.0), limit_ms: [3.0, 10.0, 10.0] };
/// How many times the time of an own edit may grow for four times the pages: 1 is an edit that costs what it changes, 4
/// one that walks the project.
const OWN_EDIT_GROWTH: f64 = 2.0;
/// The growth in milliseconds that is let pass however many times the time it is. Short scans are left: the search for the
/// page, and for a created object that its id is new (up to 0.8 ms for the 1,500 pages more, measured on a desktop computer on
/// 2026-12-24; three times that for slower ones). A walk that syncs the ids of the project adds 80 ms and more.
const OWN_EDIT_GROWTH_FLOOR_MS: f64 = 2.5;
/// How often each own edit is timed; the median counts.
const OWN_EDIT_ROUNDS: usize = 25;
/// A device list of [`REIMPORT_ROWS`] rows imported again by the foreign keys of its system, as `import_into` applies
/// it, and the device list written with those keys (3.22 follow-ups PR 4): the keys found by their index, not by a
/// search through the system per row. Independent of the size of the benchmark project.
const REIMPORT: Budget = Budget { name: "re-import 100,000 rows", target_ms: None, limit_ms: [20_000.0; 3] };
const EXPORT_KEYS: Budget = Budget { name: "device list with keys", target_ms: None, limit_ms: [20_000.0; 3] };
const REIMPORT_ROWS: usize = 100_000;
const BLOCK_FULL: Budget = Budget { name: "block values, all computed", target_ms: None, limit_ms: [500.0; 3] };
const BLOCK_ONE: Budget = Budget { name: "block values, one read edited", target_ms: None, limit_ms: [200.0; 3] };
const BLOCK_PAGE: Budget = Budget { name: "  a page of them, all edited", target_ms: Some(100.0), limit_ms: [50.0; 3] };
const BLOCK_ALL: Budget = Budget { name: "block values, all reads edited", target_ms: None, limit_ms: [400.0; 3] };
/// The slowest edit while the values nobody asks for any more are dropped (roadmap 2.4 E7): one edit in 200 looks through all.
const BLOCK_DROP: Budget = Budget { name: "block values, slowest edit dropping", target_ms: Some(16.0), limit_ms: [100.0; 3] };
const BLOCK_TABLE_PLAIN: Budget = Budget { name: "devices table, every value computed", target_ms: None, limit_ms: [33.0, 300.0, 300.0] };
const BLOCK_TABLE: Budget = Budget { name: "devices table, block values kept", target_ms: None, limit_ms: [23.0, 300.0, 300.0] };
const BLOCK_TABLE_EDIT: Budget = Budget { name: "  the same after an edit of one", target_ms: None, limit_ms: [37.0, 300.0, 300.0] };
const BLOCK_ROWS: usize = 10_000;
/// The block properties a page shows in [`block_budgets`].
const BLOCK_PAGE_ROWS: usize = 200;
/// The mounting points in reach of a dragged device in an enclosure of [`LAYOUT_ITEMS`] items (roadmap 2.26, `docs/architecture/layout-3d.md`).
const LAYOUT_CANDIDATES: Budget = Budget { name: "mounting points in reach", target_ms: Some(1.0), limit_ms: [1.0, 1.0, 1.0] };
const LAYOUT_ITEMS: usize = 2_000;
const COMMIT_WHOLE: Budget = Budget { name: "commit one edit (whole compare)", target_ms: None, limit_ms: [0.6, 5.3, 10.2] };
const PAGE: Budget = Budget { name: "page to Draw", target_ms: Some(16.0), limit_ms: [7.1, 100.0, 100.0] };
const SWITCH: Budget = Budget { name: "switch page (cold)", target_ms: Some(50.0), limit_ms: [6.9, 112.0, 250.0] };
const COLLAB: Budget = Budget { name: "collab changes (property rows)", target_ms: Some(100.0), limit_ms: [6.0, 50.0, 109.0] };
const SYNC: Budget = Budget { name: "sync ids (current)", target_ms: None, limit_ms: [2.9, 23.0, 75.0] };
const SYNC_STRUCTURE: Budget = Budget { name: "  of it: structure rows", target_ms: None, limit_ms: [1.0, 3.5, 8.4] };
const CHECKS: Budget = Budget { name: "full checks", target_ms: None, limit_ms: [2_400.0, 58_000.0, 120_000.0] };
const VIEW_OPEN: Budget = Budget { name: "open device tree", target_ms: Some(100.0), limit_ms: [LIMIT_VIEW_OPEN, 280.0, 710.0] };
const VIEW_OPEN_TODAY: Budget = Budget { name: "  today: grouping", target_ms: None, limit_ms: [f64::INFINITY; 3] };
const VIEW_EDIT: Budget = Budget { name: "edit, view updated", target_ms: Some(10.0), limit_ms: [LIMIT_VIEW_EDIT, 17.0, 48.0] };
const VIEW_FILTER: Budget = Budget { name: "filter keystroke", target_ms: Some(16.0), limit_ms: [LIMIT_VIEW_FILTER, 2.7, 7.5] };
const VIEW_FILTER_TODAY: Budget = Budget { name: "  today: filtered grouping", target_ms: None, limit_ms: [f64::INFINITY; 3] };
/// The limits of the device view on 500 pages (2,000 and 5,000 pages: measured, see [`Budget`]).
const LIMIT_VIEW_OPEN: f64 = 2_000.0;
const LIMIT_VIEW_EDIT: f64 = 500.0;
const LIMIT_VIEW_FILTER: f64 = 500.0;

/// The global allocator, counting the bytes allocated and freed while [`COUNTING`] is on: what
/// an open project holds is what dropping it frees (plan 3.27, done-when 5). Off, an allocation
/// only reads a flag no thread writes, so the other budgets are measured as without it.
struct Counting;

static COUNTING: AtomicBool = AtomicBool::new(false);
static LIVE: AtomicIsize = AtomicIsize::new(0);

fn counted(bytes: isize) {
    if COUNTING.load(Ordering::Relaxed) {
        LIVE.fetch_add(bytes, Ordering::Relaxed);
    }
}

// SAFETY: every call is passed on to the system allocator unchanged; only the sizes are counted.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            counted(layout.size() as isize);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        unsafe { System.dealloc(p, layout) };
        counted(-(layout.size() as isize));
    }
    unsafe fn realloc(&self, p: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, layout, size) };
        if !q.is_null() {
            counted(size as isize - layout.size() as isize);
        }
        q
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

/// The bytes `drop` frees, less those it allocates: what the values it drops held.
fn freed_by(drop: impl FnOnce()) -> isize {
    COUNTING.store(true, Ordering::SeqCst);
    let before = LIVE.load(Ordering::SeqCst);
    drop();
    let freed = before - LIVE.load(Ordering::SeqCst);
    COUNTING.store(false, Ordering::SeqCst);
    freed
}

/// The file system of the computer, counting the page files and the graphics files read.
#[derive(Debug)]
struct PagesRead {
    disk: Fs,
    pages: AtomicUsize,
    drawings: AtomicUsize,
}

impl PagesRead {
    /// The page files and the graphics files read so far.
    fn read(&self) -> (usize, usize) {
        (self.pages.load(Ordering::SeqCst), self.drawings.load(Ordering::SeqCst))
    }
}

impl FileSystem for PagesRead {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        if path.to_string_lossy().ends_with(graphics::EXT) {
            self.drawings.fetch_add(1, Ordering::SeqCst);
        } else if path.parent().and_then(Path::file_name).is_some_and(|dir| dir == "pages") {
            self.pages.fetch_add(1, Ordering::SeqCst);
        }
        self.disk.read(path)
    }
    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.disk.write(path, bytes)
    }
    fn create_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.disk.create_new(path, bytes)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.disk.rename(from, to)
    }
    fn append(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        self.disk.append(path, bytes)
    }
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        self.disk.remove_file(path)
    }
    fn remove_dir(&self, path: &Path) -> io::Result<()> {
        self.disk.remove_dir(path)
    }
    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        self.disk.create_dir_all(path)
    }
    fn list(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        self.disk.list(dir)
    }
    fn stat(&self, path: &Path) -> io::Result<Stat> {
        self.disk.stat(path)
    }
    fn flush(&self, path: &Path) -> io::Result<()> {
        self.disk.flush(path)
    }
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.disk.canonicalize(path)
    }
    fn copy(&self, from: &Path, to: &Path) -> io::Result<u64> {
        self.disk.copy(from, to)
    }
    fn link_target(&self, path: &Path) -> Option<PathBuf> {
        self.disk.link_target(path)
    }
    fn id(&self) -> u64 {
        self.disk.id()
    }
    fn hold(&self, path: &Path) -> io::Result<Box<dyn Send>> {
        self.disk.hold(path)
    }
}

/// One open of [`open_and_show`].
struct Shown {
    ms: f64,
    /// The page files and the graphics files the open read.
    read_by_open: (usize, usize),
    /// The graphics files read by the open and the page shown.
    drawings_read: usize,
    /// The pages whose drawing was loaded (`FolderGraphics::loaded`).
    loaded: usize,
    /// The pages left on disk, not loaded.
    on_disk: usize,
    /// The bytes the open project held (freed when it is dropped), without the stamps of the
    /// folder the process keeps for its saves.
    held: isize,
}

/// Opens the folder `manifest` from its open cache and shows one page (loads its drawing, as the
/// editor's canvas does): the time, the files read, the pages whose drawing was loaded and the
/// bytes the open project holds (plan 3.27 / 3.3 PR 11, done-when 1, 3 and 5 together).
fn open_and_show(manifest: &Path) -> Shown {
    let fs = Arc::new(PagesRead { disk: fsys::native(), pages: AtomicUsize::new(0), drawings: AtomicUsize::new(0) });
    let disk: Fs = fs.clone();
    let at = Instant::now();
    let store = ProjectFolderStore::open_in(&disk, manifest).expect("open");
    let prj = store.load().expect("load").project;
    let read_by_open = fs.read();
    let shown = prj.pages.iter().position(|pg| pg.graphics_on_disk().is_some()).expect("a page with a drawing on disk");
    let drawn = prj.pages[shown].graphics().is_empty();
    let ms = at.elapsed().as_secs_f64() * 1000.0;
    std::hint::black_box(drawn);
    let on_disk = prj.pages.iter().filter(|pg| pg.graphics_on_disk().is_some_and(|cell| !cell.is_loaded())).count();
    let loaded = store.graphics().loaded();
    drop(disk);
    let held = freed_by(|| drop((prj, store)));
    Shown { ms, read_by_open, drawings_read: fs.read().1, loaded, on_disk, held }
}

/// One open of [`opened`].
struct Opened {
    ms: f64,
    /// The bytes the open project held (freed when it is dropped).
    held: isize,
}

/// Opens the folder `manifest` and reads its project: the time and the bytes the project holds.
fn opened(manifest: &Path) -> Opened {
    let at = Instant::now();
    let store = ProjectFolderStore::open(manifest).expect("open");
    let prj = store.load().expect("load").project;
    let ms = at.elapsed().as_secs_f64() * 1000.0;
    Opened { ms, held: freed_by(|| drop((prj, store))) }
}

/// [`opened`] from the files of the folder `manifest`, its open cache removed, with the cache
/// write handed to a writer of the process and dropped, as the editor's open hands it to a
/// job: what the open waits for.
fn from_files(manifest: &Path) -> Opened {
    let _ = std::fs::remove_dir_all(manifest.parent().expect("folder").join(cache::DIR));
    let writer = cache::Writer::held();
    cache::write_in_background(Some(writer.clone()));
    let o = opened(manifest);
    cache::write_in_background(None);
    assert_eq!(writer.take_held().len(), 1, "an open of the files hands its cache write over");
    o
}

/// The bytes the last open project held, in MB.
fn mb(opens: &[Opened]) -> String {
    opens.last().map_or("-".into(), |o| format!("{:.1} MB", o.held as f64 / 1e6))
}

/// A Draw that only counts what it is given.
#[derive(Default)]
struct Count(usize);

impl Draw for Count {
    fn line(&mut self, _: P, _: P, _: f32, _: Ink, _: bool) {
        self.0 += 1;
    }
    fn poly(&mut self, _: &[P], _: bool, _: f32, _: Ink, _: bool) {
        self.0 += 1;
    }
    fn circle(&mut self, _: P, _: f32, _: f32, _: Ink, _: bool) {
        self.0 += 1;
    }
    fn text(&mut self, _: P, _: &str, _: f32, _: Anchor, _: VAnchor, _: Ink) {
        self.0 += 1;
    }
}

fn median_ms(runs: usize, mut f: impl FnMut()) -> f64 {
    let t = (0..runs)
        .map(|_| {
            let at = Instant::now();
            f();
            at.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    median(t)
}

fn median(mut t: Vec<f64>) -> f64 {
    t.sort_by(f64::total_cmp);
    t[t.len() / 2]
}

/// Prints one result and returns whether it is within its CI limit.
fn report(pages: usize, size: usize, b: &Budget, ms: f64) -> bool {
    report_on(&format!("{pages:>5} pages"), size, b, ms)
}

/// [`report`] of a measurement on something else than the benchmark project (`on`).
fn report_on(on: &str, size: usize, b: &Budget, ms: f64) -> bool {
    let limit = b.limit_ms[size];
    let target = b.target_ms.map_or("-".to_string(), |t| format!("{t:.0}"));
    let note = if ms > limit { "OVER LIMIT" } else if b.target_ms.is_some_and(|t| ms > t) { "over target" } else { "ok" };
    println!("{on}  {:<26} {ms:>10.1} ms   target {target:>5} ms   CI limit {limit:>8.0} ms   {note}", b.name);
    ms <= limit
}

/// The lines drawn on every page of [`drawn_folder`], on three layers: as many drawn items as a
/// page of a real project has, so that the open cache holds as many drawn IDs and layers.
const DRAWN_PER_PAGE: usize = 200;

/// A project folder in `dir` of `prj` with [`DRAWN_PER_PAGE`] lines drawn on every page, opened
/// twice: the first open writes its open cache, the second, a time step of the file system after
/// the files were written (`stamps::resolution`: 2 s on FAT or a share of whole seconds), takes
/// their stamps anew, so that the opens after it hash no file (as a person's next open). Its
/// manifest.
fn drawn_folder(dir: &Path, prj: &Project) -> PathBuf {
    let mut drawn = prj.clone();
    for i in 0..drawn.pages.len() {
        let lines: Vec<Shape> = (0..DRAWN_PER_PAGE)
            .map(|n| {
                let (x, y) = ((n % 20) as f32 * 10.0, (n / 20) as f32 * 10.0);
                Shape { id: drawn.new_id(), a: P { x, y }, b: P { x: x + 8.0, y }, layer: format!("Layer {}", n % 3), ..Default::default() }
            })
            .collect();
        drawn.pages[i].graphics_mut().shapes_mut().extend(lines);
    }
    let _ = std::fs::remove_dir_all(dir);
    let manifest = dir.join("Drawn.oecproj");
    ProjectFolderStore::create(&manifest, &drawn).expect("project folder");
    let graphics_files = dir.join(graphics::path(drawn.pages[0].id)).parent().expect("folder of the pages").to_path_buf();
    let stats: Vec<Stat> = fsys::native().list(&graphics_files).expect("graphics files").into_iter().map(|e| e.stat).collect();
    let step = stamps::resolution(&stats);
    drop(ProjectFolderStore::open(&manifest).expect("open").load().expect("load"));
    std::thread::sleep(step + std::time::Duration::from_millis(50));
    drop(ProjectFolderStore::open(&manifest).expect("open").load().expect("load"));
    manifest
}

/// A project folder of `prj` opened and saved the way the published builds do (built with a build ID: with
/// the open cache, `store::cache`): opened from its files, which writes the cache, opened from its files
/// with the write handed to a writer of the process (what the editor's open waits for), opened from the
/// cache (the memory of the open project printed for both), opened from the cache with one page shown
/// (the drawings loaded and the memory of the open project printed), and saved whole, which writes it
/// again. The files only, without the analysis.
fn folder_budgets(pages: usize, size: usize, runs: usize, prj: &Project) -> bool {
    let dir = std::env::temp_dir().join(format!("openecraft-speed-{}-{pages}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let manifest = dir.join("Bench.oecproj");
    ProjectFolderStore::create(&manifest, prj).expect("project folder");
    let cached = || std::fs::read_dir(dir.join(cache::DIR)).is_ok_and(|mut d| d.any(|e| e.is_ok_and(|e| e.file_name().to_string_lossy().ends_with(".bin"))));
    let ok = with_open_cache(Context::new(b"speed", "speed build"), || {
        let open = || drop(ProjectFolderStore::open(&manifest).expect("open").load().expect("load"));
        let mut ok = report(pages, size, &FOLDER_MISS, median_ms(runs, || {
            let _ = std::fs::remove_dir_all(dir.join(cache::DIR));
            open();
        }));
        assert!(cached(), "an open of the files writes the open cache");
        let files: Vec<Opened> = (0..runs).map(|_| from_files(&manifest)).collect();
        assert!(!cached(), "the write of an open from the files is the writer's");
        ok &= report(pages, size, &FOLDER_FILES, median(files.iter().map(|o| o.ms).collect()));
        open();
        let hits: Vec<Opened> = (0..runs).map(|_| opened(&manifest)).collect();
        ok &= report(pages, size, &FOLDER_HIT, median(hits.iter().map(|o| o.ms).collect()));
        println!("{pages:>5} pages    open project from its files {}, from its cache {}", mb(&files), mb(&hits));
        // Done-when 1, 3 and 5 together, on the project with `DRAWN_PER_PAGE` lines drawn on every
        // page (a graphics file each, whose drawn IDs and layers the cache keeps; the benchmark
        // project has none): from the cache, no page or graphics file is
        // read until a page is shown, showing one reads and loads that drawing only; the memory
        // the open project holds.
        let drawn_dir = dir.with_extension("drawn");
        let drawn = drawn_folder(&drawn_dir, prj);
        let shown: Vec<Shown> = (0..runs).map(|_| open_and_show(&drawn)).collect();
        let drawn_files = [from_files(&drawn)];
        let _ = std::fs::remove_dir_all(&drawn_dir);
        ok &= report(pages, size, &FOLDER_SHOW, median(shown.iter().map(|s| s.ms).collect()));
        let last = shown.last().expect("a run");
        println!(
            "{pages:>5} pages    read by the open: {} page, {} graphics files; drawings loaded {}, on disk {}; open project {:.1} MB (from its files {})",
            last.read_by_open.0,
            last.read_by_open.1,
            last.loaded,
            last.on_disk,
            last.held as f64 / 1e6,
            mb(&drawn_files)
        );
        for s in &shown {
            assert_eq!(s.read_by_open, (0, 0), "an open from the cache reads no page or graphics file");
            assert_eq!((s.loaded, s.drawings_read), (1, 1), "showing one page reads and loads one drawing");
        }
        open_phases(pages, &manifest);
        ok &= report(pages, size, &FOLDER_SAVE, median_ms(runs, || {
            let _ = std::fs::remove_dir_all(dir.join(cache::DIR));
            ProjectFolderStore::open(&manifest).expect("open").save(prj).expect("save");
        }));
        assert!(cached(), "a save writes the open cache");
        ok
    });
    let _ = std::fs::remove_dir_all(&dir);
    ok
}

/// Prints the phases of an open of the project folder of `manifest` from its cache as the editor opens it
/// (`openecraft_core::phases`): the store, the session (which normalises again) and the analysis.
fn open_phases(pages: usize, manifest: &std::path::Path) {
    let plugins = Plugins::new(Vec::<String>::new());
    let ((), phases) = phases::measure(|| {
        let loaded = phases::time("store", || ProjectFolderStore::open(manifest).expect("open").load().expect("load"));
        let mut session = phases::time("session", || Session::new(loaded.project, None));
        phases::time("analysis", || session.wait_opened(&plugins));
    });
    println!("{pages:>5} pages  open folder from its cache, in phases: {phases}");
}

/// Moves one symbol and refreshes the session the way a frame of the editor does after an edit (typed ops, known
/// change set), then polls frames until the analysis and the checks are done. Gives the longest time the UI
/// thread spent in one frame, the structure and the checks run apart on a worker (`checks_on_worker`) or in
/// the frame of the edit.
fn longest_frame(s: &mut Session, plugins: &Plugins, edits: usize, checks_on_worker: bool) -> f64 {
    s.set_runner(checks_on_worker.then(|| Runner::new(|work| drop(std::thread::spawn(work)), || {})));
    let (page, mut longest, mut waited) = (s.prj.pages.len() / 2, 0.0f64, 0);
    let sym = s.prj.pages[page].symbols[3].id;
    for k in 0..edits {
        let at = Instant::now();
        let x = 50.0 + 2.0 * (k as f32 + 1.0);
        let op = Op::Typed(TypedOp::set(&s.prj, sym, PropRef::SymbolPos, Value::Pos(P { x, y: 7.0 })).expect("symbol"));
        s.edit_ops(openecraft_core::engine::Origin::Editor, "move", vec![op]).expect("op");
        s.refresh(plugins, false);
        longest = longest.max(at.elapsed().as_secs_f64() * 1000.0);
        // The frames while the checks run: each one only asks whether they are done.
        while s.checking() {
            waited += 1;
            let at = Instant::now();
            s.refresh(plugins, false);
            longest = longest.max(at.elapsed().as_secs_f64() * 1000.0);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
    assert!(!checks_on_worker || waited > 0, "the analysis never ran beside the window");
    assert!(!s.checking() && s.analysis_current(), "the last frame shows the analysis of the project");
    longest
}

/// Moves one symbol and has a command wait for the tables of [`REPORTS`] of the edited project, as the editor does before
/// it prints, exports or generates report pages; on every second run another edit comes while they are made, which
/// cancels the run. Gives the longest time the UI thread spent in one frame, the reading of the tables at the end
/// included; without `on_worker` that frame builds the analysis and makes the tables.
fn longest_report_frame(s: &mut Session, plugins: &Plugins, edits: usize, on_worker: bool) -> f64 {
    s.set_runner(on_worker.then(|| Runner::new(|work| drop(std::thread::spawn(work)), || {})));
    let ids: Vec<ReportId> = REPORTS.iter().map(|k| (*k).into()).collect();
    let (page, mut longest) = (s.prj.pages.len() / 2, 0.0f64);
    let sym = s.prj.pages[page].symbols[3].id;
    let (mut x, mut tag) = (200.0, 0);
    // A new tag as well where a second edit is to come while the tables are made: a move alone may change none, and then
    // none is made.
    let mut edit = |s: &mut Session, retag: bool| {
        x += 2.0;
        let mut ops = vec![Op::Typed(TypedOp::set(&s.prj, sym, PropRef::SymbolPos, Value::Pos(P { x, y: 7.0 })).expect("symbol"))];
        if retag {
            tag += 1;
            ops.push(Op::Typed(TypedOp::set(&s.prj, sym, PropRef::SymbolTag, Value::Text(format!("-K8{tag:04}"))).expect("symbol")));
        }
        s.edit_ops(openecraft_core::engine::Origin::default(), "move", ops).expect("op");
    };
    for k in 0..edits {
        let (mut waited, mut again) = (0, on_worker && k % 2 == 1);
        let mut at = Instant::now();
        edit(s, again);
        loop {
            s.refresh(plugins, false);
            if s.reports_ready(&ids) {
                break;
            }
            waited += 1;
            // The tables are being made (the analysis is there): an edit starts over.
            let interrupt = again && s.analysis_current();
            if interrupt {
                again = false;
                edit(s, true);
            }
            longest = longest.max(at.elapsed().as_secs_f64() * 1000.0);
            std::thread::sleep(std::time::Duration::from_millis(2));
            at = Instant::now();
        }
        for id in &ids {
            assert!(!s.analysis.report(&s.prj, *id).expect("report").rows.is_empty(), "{id:?} has rows");
        }
        longest = longest.max(at.elapsed().as_secs_f64() * 1000.0);
        assert!(!on_worker || waited > 0, "the reports never ran beside the window");
        assert!(!again, "no edit came while the tables were made");
        assert!(s.analysis_current(), "the tables are of the project as it is now");
    }
    longest
}

/// The times of [`GOAL`] on the benchmark project of `pages` pages, as the editor works: a session with a runner and every
/// check, the four reports asked for in every frame as their panes do. Each edit comes when the page and the reports of the
/// one before are there; it cancels the checks that still run then, which are no part of the goal. With the times what the
/// session did in them: the phases of its frames and of its jobs.
fn goal_ms(pages: usize) -> [([f64; 2], Steps); 3] {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut s = Session::new(scale_project(pages), None);
    s.wait_opened(&plugins);
    let at = GoalSymbols::of(&s.prj, &s.index);
    s.page = at.page;
    let (done, jobs) = std::sync::mpsc::channel::<phases::Phases>();
    let done = Mutex::new(done);
    let spawn = move |work: openecraft_jobs::Work| {
        let done = done.lock().expect("jobs").clone();
        // The last jobs end after the benchmark took its times.
        drop(std::thread::spawn(move || drop(done.send(phases::measure(work).1))));
    };
    s.set_runner(Some(Runner::new(spawn, || {})));
    let mut times: [([Vec<f64>; 2], Steps); 3] = Default::default();
    // The first round warms up: it makes the tables for the first time and takes the free symbol off its wires.
    for round in 0..=GOAL_ROUNDS {
        for (edit, (times, steps)) in times.iter_mut().enumerate() {
            let ops = at.ops(&s.prj, edit, round);
            jobs.try_iter().for_each(drop);
            let (ms, frames) = phases::measure(|| page_and_reports_ms(&mut s, &plugins, at.page, ops));
            // The jobs of the analysis and of the tables after it tell their phases once they are over; the checks have none.
            // An edit that changes no report has no job of the tables.
            let mut job = phases::Phases::default();
            while ["analysis", "tables"].iter().any(|name| job.get(name).is_none()) {
                match jobs.recv_timeout(std::time::Duration::from_millis(200)) {
                    Ok(phases) => phases.iter().for_each(|(name, time)| job.add(name, time)),
                    Err(_) if job.get("analysis").is_some() => break,
                    Err(e) => assert!(e == std::sync::mpsc::RecvTimeoutError::Timeout, "the jobs"),
                }
            }
            if round > 0 {
                times.iter_mut().zip(ms).for_each(|(all, ms)| all.push(ms));
                steps.add_phases(ms[1], &frames, &job);
            }
        }
        let (devices, tag) = (s.report(ReportKind::DeviceList).expect("the device list"), goal_tag(round));
        assert!(devices.rows.iter().flatten().any(|cell| cell.contains(&tag)), "the device list shows {tag}");
    }
    times.map(|(ms, steps)| (ms.map(median), steps))
}

/// The milliseconds from the edit `ops` until `page` is drawn from the analysis of the edited project, and until the tables of
/// [`REPORTS`] are of it as well, polled frame by frame.
fn page_and_reports_ms(s: &mut Session, plugins: &Plugins, page: usize, ops: Vec<Op>) -> [f64; 2] {
    let at = Instant::now();
    phases::time("edit committed", || s.edit_ops(openecraft_core::engine::Origin::Editor, "edit", ops)).expect("ops");
    let mut drawn = None;
    loop {
        s.refresh(plugins, false);
        if drawn.is_none() && s.analysis_current() {
            let mut d = Count::default();
            phases::time("page drawn", || draw_page(&mut d, &s.prj, &s.index, &s.analysis, page, &Opts::default()));
            assert!(d.0 > 0, "the page draws something");
            drawn = Some(at.elapsed().as_secs_f64() * 1000.0);
        }
        // Every report is asked for in every frame, also when one before it is not there yet: asking starts its job.
        let current = phases::time("reports asked for", || REPORTS.iter().filter(|kind| s.report(**kind).is_some() && s.report_current(**kind)).count());
        if let (Some(drawn), true) = (drawn, current == REPORTS.len()) {
            return [drawn, at.elapsed().as_secs_f64() * 1000.0];
        }
        assert!(at.elapsed().as_secs() < 600, "{current} of {} reports came within ten minutes", REPORTS.len());
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

/// The symbols the edits of [`GOAL`] change: main functions of two devices on a page in the middle, so that their tags stand
/// in the device list.
struct GoalSymbols {
    page: usize,
    /// Moved alone: from the first round on it stands without wires.
    free: u64,
    /// Moved with its wires.
    wired: u64,
    /// The way of the wired one, there and back: it stays at its page reference.
    step: P,
}

impl GoalSymbols {
    fn of(prj: &Project, idx: &Index) -> GoalSymbols {
        let main = |x: &&SymbolInst| idx.devices.get(&x.tag).is_some_and(|d| d.mains.iter().any(|l| l.sym_id == x.id));
        let table = prj.symbol_table();
        let on = |(page, pg): (usize, &Page)| {
            let free = pg.symbols.iter().find(main)?;
            let wires = |x: &SymbolInst| ops::attached_wire_ends(&table, pg, &BTreeSet::from([x.id]));
            let shared = |x: &SymbolInst| {
                let of_free = wires(free);
                wires(x).iter().any(|w| of_free.iter().any(|f| f.0 == w.0))
            };
            let steps = [P { x: 0.0, y: 2.0 }, P { x: 0.0, y: -2.0 }, P { x: 2.0, y: 0.0 }, P { x: -2.0, y: 0.0 }];
            pg.symbols.iter().filter(main).filter(|x| x.id != free.id && x.tag != free.tag && !wires(x).is_empty() && !shared(x)).find_map(|x| {
                let step = steps.into_iter().find(|d| frame::reference(prj, page, x.pos + *d) == frame::reference(prj, page, x.pos))?;
                Some(GoalSymbols { page, free: free.id, wired: x.id, step })
            })
        };
        prj.pages.iter().enumerate().skip(prj.pages.len() / 2).find_map(on).expect("a page with two devices, one with wires of its own")
    }

    /// The edit number `edit` of [`GOAL_EDITS`], other values in each round.
    fn ops(&self, prj: &Project, edit: usize, round: usize) -> Vec<Op> {
        let set = |prop, value| vec![Op::Typed(TypedOp::set(prj, self.free, prop, value).expect("symbol"))];
        match edit {
            0 => set(PropRef::SymbolPos, Value::Pos(P { x: 50.0 + 2.0 * round as f32, y: 7.0 })),
            1 => {
                let sel = BTreeSet::from([self.wired]);
                let ends = ops::attached_wire_ends(&prj.symbol_table(), &prj.pages[self.page], &sel);
                assert!(!ends.is_empty(), "the wires follow the symbol");
                let way = if round.is_multiple_of(2) { self.step } else { P { x: -self.step.x, y: -self.step.y } };
                ops::emit::move_ops(prj, self.page, &sel, &ends, way).expect("a move")
            }
            _ => set(PropRef::SymbolTag, Value::Text(goal_tag(round))),
        }
    }
}

fn goal_tag(round: usize) -> String {
    format!("-K9{round:04}")
}

/// Named times in milliseconds, one per round, in the order the steps first ran.
#[derive(Default)]
struct Steps {
    times: Vec<(String, Vec<f64>)>,
    /// How many of [`REPORTS`] were made again in each round.
    made: Vec<usize>,
}

impl Steps {
    fn add(&mut self, name: &str, ms: f64) {
        match self.times.iter_mut().find(|(n, _)| n == name) {
            Some((_, all)) => all.push(ms),
            None => self.times.push((name.to_string(), vec![ms])),
        }
    }

    fn time<T>(&mut self, name: &str, f: impl FnOnce() -> T) -> T {
        let at = Instant::now();
        let out = f();
        self.add(name, at.elapsed().as_secs_f64() * 1000.0);
        out
    }

    /// The phases of the frames and of the job of one edit that took `all` milliseconds, and what is left.
    fn add_phases(&mut self, all: f64, frames: &phases::Phases, job: &phases::Phases) {
        let mut left = all;
        for (place, phases) in [("window", frames), ("job", job)] {
            for (name, time) in phases.iter() {
                let ms = time.as_secs_f64() * 1000.0;
                // One inside another is named `outer/inner` and is part of it.
                left -= if name.contains('/') { 0.0 } else { ms };
                self.add(&format!("{place}: {name}"), ms);
            }
        }
        self.add("not in these lines", left);
    }

    fn print(self) {
        for (name, ms) in self.times {
            println!("{:>13}{name:<44} {:>9.2} ms", "", median(ms));
        }
        if let (Some(least), Some(most)) = (self.made.iter().min(), self.made.iter().max()) {
            println!("{:>13}reports made again: {least} to {most} of {}", "", REPORTS.len());
        }
    }
}

/// Where the time of each edit of [`GOAL`] goes: the analysis with its own steps, each report and the drawing of the page, one
/// after the other on this thread with nothing beside them. The session makes the same calls in its job; what it adds (copies
/// of the project and the queries, handing the results over, waiting for a frame) tells [`goal_ms`].
fn goal_steps(pages: usize) -> [Steps; 3] {
    // It commits the edits only: never refreshed, it analyses nothing itself.
    let mut s = Session::new(scale_project(pages), None);
    let (reports, mut cache) = (openecraft_analysis::reports::builtin(), QueryDb::default());
    let mut an = cache.analyse(&s.prj);
    an.set_reports(reports.iter().cloned());
    for kind in REPORTS {
        assert!(!an.report(&s.prj, kind).expect("report").rows.is_empty(), "{kind:?} has rows");
    }
    let at = GoalSymbols::of(&s.prj, &an.index);
    let (mut warm, mut all): ([Steps; 3], [Steps; 3]) = Default::default();
    // The first round warms up: it takes the free symbol off its wires, which is another edit.
    for round in 0..=GOAL_STEP_ROUNDS {
        let of_round = if round == 0 { &mut warm } else { &mut all };
        for (edit, steps) in of_round.iter_mut().enumerate() {
            let (ops, rev) = (at.ops(&s.prj, edit, round), s.history.rev);
            s.edit_ops(openecraft_core::engine::Origin::Editor, "edit", ops).expect("ops");
            cache.set_changes(s.history.changes_since(rev));
            let (before, begun) = (an.routing.clone(), Mutex::new(Vec::<(Step, Instant)>::new()));
            // Each step tells once that it begins; the 3D routing tells its routes too.
            let progress = |p: Progress| {
                if p.total == 0 {
                    begun.lock().expect("steps").push((p.step, Instant::now()));
                }
            };
            an = steps.time("analysis", || cache.analyse_kept_progress(&s.prj, &before, &progress));
            let (end, begun) = (Instant::now(), begun.into_inner().expect("steps"));
            for (i, (step, at)) in begun.iter().enumerate() {
                let until = begun.get(i + 1).map_or(end, |next| next.1);
                steps.add(&format!("  of it {step:?}"), (until - *at).as_secs_f64() * 1000.0);
            }
            an.set_reports(reports.iter().cloned());
            let made = an.reports_computed();
            for kind in REPORTS {
                let table = steps.time(&format!("{kind:?}"), || an.report(&s.prj, kind).expect("report"));
                assert!(!table.rows.is_empty(), "{kind:?} has rows");
            }
            steps.made.push(an.reports_computed() - made);
            steps.time("page drawn", || draw_page(&mut Count::default(), &s.prj, &an.index, &an, at.page, &Opts::default()));
        }
    }
    all
}

/// The goal of phase 2 on 500 and on 2,000 pages, the typical size.
fn goal_budgets() -> bool {
    let mut ok = true;
    // The steps first, on both sizes: the checks a session started may still run after it.
    for pages in SIZES.into_iter().take(2) {
        for (edit, steps) in GOAL_EDITS.iter().zip(goal_steps(pages)) {
            println!("{pages:>5} pages  {edit}, step by step on one thread:");
            steps.print();
        }
    }
    for (size, pages) in SIZES.into_iter().enumerate().take(2) {
        for ((edit, budgets), (ms, steps)) in GOAL_EDITS.iter().zip(&GOAL).zip(goal_ms(pages)) {
            println!("{pages:>5} pages  {edit}, in the session:");
            steps.print();
            for (budget, ms) in budgets.iter().zip(ms) {
                ok &= report(pages, size, budget, ms);
            }
        }
    }
    ok
}

/// The grouping of the Devices navigator today, on every frame: the tags whose tag or further designations
/// hold `text`, grouped by structure.
fn today(prj: &Project, idx: &Index, text: &str) -> usize {
    let holds = |t: &String| t.to_lowercase().contains(text) || openecraft_core::structure::further_designations(prj, t).iter().any(|d| d.to_lowercase().contains(text));
    let groups = device_groups_in(prj, idx.sorted_tags().into_iter().filter(|t| holds(t)));
    structure_tree(prj, groups).len()
}

/// The device view of roadmap 2.41 on the structured benchmark project: opened (index, rows and tree), after an edit of
/// one symbol (the index patched and the rows of that page's devices evaluated) and on a keystroke in its filter (no
/// row evaluated), each beside the grouping of today's navigator.
fn view_budgets(pages: usize, size: usize, runs: impl Fn(usize) -> usize) -> bool {
    let prj = structured_bench_project(pages, BENCH_SEED);
    let plugins = Plugins::new(Vec::<String>::new());
    let name = "devices_by_structure";
    let def = plugins.view_of(&prj, name).expect("shipped view");
    let params = ViewParams::default();
    let mut ok = report(pages, size, &VIEW_OPEN, median_ms(runs(3), || {
        let idx = Index::build(&prj);
        let rows = openecraft_view::rows(&prj, &idx, &def).expect("rows");
        assert!(openecraft_view::tree(&prj, &def, &rows, &params).expect("tree").count > 0);
    }));
    let idx = Index::build(&prj);
    report(pages, size, &VIEW_OPEN_TODAY, median_ms(runs(3), || assert!(today(&prj, &idx, "") > 0)));

    let mut s = Session::new(prj, None);
    s.view(&plugins, name, &params).expect("view");
    let page = pages / 2;
    let sym = s.prj.pages[page].symbols[3].id;
    let on_page = s.prj.pages[page].symbols.iter().filter(|x| !x.tag.is_empty()).count();
    let mut times = Vec::new();
    for k in 0..runs(9) {
        let op = Op::Typed(TypedOp::set(&s.prj, sym, PropRef::SymbolPos, Value::Pos(P { x: 50.0 + 2.0 * k as f32, y: 7.0 })).expect("symbol"));
        s.edit_ops(openecraft_core::engine::Origin::Editor, "move", vec![op]).expect("op");
        let evaluated = s.views_evaluated();
        let at = Instant::now();
        s.view(&plugins, name, &params).expect("view");
        times.push(at.elapsed().as_secs_f64() * 1000.0);
        assert!(s.views_evaluated() - evaluated <= on_page, "an edit of one page evaluates only its devices");
    }
    ok &= report(pages, size, &VIEW_EDIT, median(times));

    let (mut k, evaluated) = (0, s.views_evaluated());
    ok &= report(pages, size, &VIEW_FILTER, median_ms(9, || {
        k += 1;
        let typed = ViewParams { inputs: [("text".to_string(), format!("-k{k}"))].into(), ..Default::default() };
        s.view(&plugins, name, &typed).expect("view");
    }));
    assert_eq!(s.views_evaluated(), evaluated, "typing evaluates no row");
    report(pages, size, &VIEW_FILTER_TODAY, median_ms(9, || {
        k += 1;
        today(&s.prj, &s.index, &format!("-k{k}"));
    }));
    ok
}

/// A project of [`REIMPORT_ROWS`] devices, each with a foreign key of the system `erp`, and its device list from that
/// system with a new description for every device and a tenth more new devices: imported again as `import_into` applies
/// it (proposed, applied to a copy, the ops of the difference applied to the project), and the device list written.
fn reimport_budgets() -> bool {
    let n = REIMPORT_ROWS;
    let mut prj = Project { pages: Default::default(), ..Default::default() };
    for i in 0..n {
        prj.devices.insert(format!("-K{i}"), DeviceData { description: format!("Contactor {i}"), ..Default::default() });
    }
    prj.sync_device_ids();
    for i in 0..n {
        let id = prj.device_id(&format!("-K{i}")).expect("id");
        prj.foreign_keys.put("erp", &format!("E{i}"), Some(id));
    }
    let csv: String = std::iter::once("tag;id;description\n".to_string()).chain((0..n + n / 10).map(|i| format!("-K{i};E{i};Changed {i}\n"))).collect();
    let ms = median_ms(3, || {
        let incoming = interchange::device_csv(&csv, "erp").expect("device list");
        let proposal = interchange::propose(&prj, &incoming).expect("proposal");
        assert_eq!((proposal.count(interchange::Action::Change), proposal.count(interchange::Action::Add)), (n, n / 10));
        let mut next = prj.clone();
        interchange::apply(&mut next, &proposal);
        let mut out = prj.clone();
        for op in openecraft_core::engine::diff(&prj, &next) {
            Op::Typed(op).apply(&mut out).expect("op");
        }
        assert_eq!(out.foreign_keys.of_system("erp").count(), n + n / 10);
    });
    let mut ok = report_on("    keys", 0, &REIMPORT, ms);
    ok &= report_on("    keys", 0, &EXPORT_KEYS, median_ms(3, || assert!(interchange::device_list_csv(&prj, "erp").len() > n)));
    ok
}

/// [`BLOCK_ROWS`] devices with a block property each that reads the device's code and a value of the project
/// (roadmap 2.7 PR 7): every value computed, then brought up to date by `BlockValues` after an edit of one code
/// (one value computed again) and after an edit of the project's value (all of them), each time all asked for; the
/// budget of speed.md is the edit of the project's value with only the values of a page asked for.
fn block_budgets() -> bool {
    use openecraft_core::block_format::queries::BlockValues;
    use openecraft_core::properties::{define, set, FormatDef, Group, Object, ObjectClass, PropDef};
    let user = |key: &str, class| PropDef { key: key.into(), name: key.into(), class, group: Group::User, ..Default::default() };
    let mut prj = Project { pages: Default::default(), ..Default::default() };
    define(&mut prj, user("user.code", ObjectClass::Device)).expect("define");
    define(&mut prj, user("user.prefix", ObjectClass::Project)).expect("define");
    let format = FormatDef { text: "project.user.prefix & \"-\" & user.code".into(), ..Default::default() };
    define(&mut prj, PropDef { format, ..user("user.label", ObjectClass::Device) }).expect("define");
    let objects: Vec<Object> = (0..BLOCK_ROWS).map(|i| Object::Device(format!("-K{i}"))).collect();
    for (i, o) in objects.iter().enumerate() {
        prj.devices.insert(format!("-K{i}"), DeviceData::default());
        set(&mut prj, o, "user.code", &format!("C{i}")).expect("code");
    }
    let mut values = BlockValues::new();
    let all = |values: &mut BlockValues, prj: &Project| objects.iter().map(|o| values.get(prj, o, "user.label").len()).sum::<usize>();
    let mut ok = report_on("    block", 0, &BLOCK_FULL, median_ms(3, || {
        let mut fresh = BlockValues::new();
        assert!(all(&mut fresh, &prj) > BLOCK_ROWS);
    }));
    values.sync(&prj);
    all(&mut values, &prj);
    let mut n = 0;
    ok &= report_on("    block", 0, &BLOCK_ONE, median_ms(5, || {
        n += 1;
        set(&mut prj, &Object::Device("-K7".into()), "user.code", &format!("N{n}")).expect("code");
        let before = values.computed();
        values.sync(&prj);
        all(&mut values, &prj);
        assert_eq!(values.computed(), before + 1);
    }));
    ok &= report_on("    block", 0, &BLOCK_PAGE, median_ms(5, || {
        n += 1;
        set(&mut prj, &Object::Project, "user.prefix", &format!("P{n}")).expect("prefix");
        let before = values.computed();
        values.sync(&prj);
        let shown: usize = objects[..BLOCK_PAGE_ROWS].iter().map(|o| values.get(&prj, o, "user.label").len()).sum();
        assert!(shown > BLOCK_PAGE_ROWS);
        assert_eq!(values.computed(), before + BLOCK_PAGE_ROWS);
    }));
    ok &= report_on("    block", 0, &BLOCK_ALL, median_ms(3, || {
        n += 1;
        set(&mut prj, &Object::Project, "user.prefix", &format!("P{n}")).expect("prefix");
        let before = values.computed();
        values.sync(&prj);
        all(&mut values, &prj);
        assert_eq!(values.computed(), before + BLOCK_ROWS);
    }));
    let mut slowest = 0.0f64;
    for _ in 0..2 * openecraft_query::KEEP_TURNS {
        let at = Instant::now();
        values.sync(&prj);
        slowest = slowest.max(at.elapsed().as_secs_f64() * 1000.0);
    }
    assert_eq!(values.sizes().iter().map(|s| s.results).sum::<usize>(), 0, "every value was dropped");
    ok &= report_on("    block", 0, &BLOCK_DROP, slowest);
    ok & block_table_budgets()
}

/// The devices table of the tables pane drawn again (roadmap 2.7 PR 7b) on the benchmark project of 500 pages with a block
/// property column that reads the device's code and a value of the project: every value computed as before
/// (`tables::rows_in`) and read through the session (`tables::rows_with`), measured in turns; then after an edit
/// of one device's code (one value computed again).
fn block_table_budgets() -> bool {
    use openecraft_core::properties::{define, set, FormatDef, Group, Object, ObjectClass, PropDef};
    use openecraft_core::tables::{self, TableKind};
    let user = |key: &str, class| PropDef { key: key.into(), name: key.into(), class, group: Group::User, ..Default::default() };
    let mut prj = scale_project(SCALING_SIZES[0]);
    define(&mut prj, user("user.code", ObjectClass::Device)).expect("define");
    define(&mut prj, user("user.prefix", ObjectClass::Project)).expect("define");
    let format = FormatDef { text: "project.user.prefix & \"-\" & user.code".into(), ..Default::default() };
    define(&mut prj, PropDef { format, ..user("user.label", ObjectClass::Device) }).expect("define");
    let tags = prj.all_tags();
    for (i, tag) in tags.iter().enumerate() {
        set(&mut prj, &Object::Device(tag.clone()), "user.code", &format!("C{i}")).expect("code");
    }
    let mut s = Session::new(prj, None);
    let units = Default::default();
    let plain = |s: &Session| tables::rows_in(&s.prj, &s.analysis.netlist, &s.analysis.open, TableKind::Devices, &units);
    let kept = |s: &Session| {
        let values = s.values();
        tables::rows_with(&s.prj, &|o, k| values.get(o, k), &s.analysis.netlist, &s.analysis.open, &s.analysis.connections, TableKind::Devices, &units)
    };
    assert_eq!(kept(&s), plain(&s));
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for _ in 0..7 {
        a.push(median_ms(1, || assert!(!plain(&s).is_empty())));
        b.push(median_ms(1, || assert!(!kept(&s).is_empty())));
    }
    println!("    devices table: {} devices", tags.len());
    let mut ok = report_on("    block", 0, &BLOCK_TABLE_PLAIN, median(a));
    ok &= report_on("    block", 0, &BLOCK_TABLE, median(b));
    let mut n = 0;
    let first = Object::Device(tags[0].clone());
    let mut drawn = Vec::new();
    for _ in 0..5 {
        n += 1;
        let mut after: Project = (*s.prj).clone();
        set(&mut after, &first, "user.code", &format!("N{n}")).expect("code");
        let ops = openecraft_core::engine::diff(&s.prj, &after).into_iter().map(Op::Typed).collect();
        s.edit_ops(openecraft_core::engine::Origin::Editor, "set_property", ops).expect("edit");
        let before = s.block_values_computed();
        drawn.push(median_ms(1, || assert!(!kept(&s).is_empty())));
        assert_eq!(s.block_values_computed(), before + 1);
    }
    ok & report_on("    block", 0, &BLOCK_TABLE_EDIT, median(drawn))
}

/// An enclosure of [`LAYOUT_ITEMS`] items, a tenth of them rails with nine devices each, over which a device is dragged by
/// handles of its rail clip and of its back, with the drill holes of 500 parts: the time of one search, the mean of a hundred.
fn layout_budgets() -> bool {
    use openecraft_core::panel::{pairs, Enclosure, ItemKind, PanelItem};
    use openecraft_core::parts::Part;
    const SEARCHES: usize = 100;
    let rails = LAYOUT_ITEMS / 10;
    let item = |id: usize, kind, x: f32, y: f32, w: f32, h: f32, z: f32| PanelItem { id: id as u64, kind, x, y, w, h, z, d: 7.5, ..Default::default() };
    let part = |n: usize| format!("P{}", n % 500);
    let parts: Vec<Part> = (0..500).map(|n| Part { number: part(n), width: 40.0, height: 90.0, tech_data: "Mounting holes: M4: 5,5; 35,85".into(), ..Default::default() }).collect();
    let mut e = Enclosure { id: 1, width: 5_000.0, height: 8_000.0, ..Default::default() };
    for r in 0..rails {
        let (x, y) = ((r % 4) as f32 * 1_000.0, (r / 4) as f32 * 150.0 + 60.0);
        e.items.push(item(10 * r + 1, ItemKind::Rail, x, y, 900.0, 35.0, 0.0));
        e.items.extend((1..10).map(|k| PanelItem { part: part(10 * r + k), ..item(10 * r + 1 + k, ItemKind::Device, x + k as f32 * 80.0, y - 27.5, 40.0, 90.0, 7.5) }));
    }
    assert_eq!(e.items.len(), LAYOUT_ITEMS);
    let dragged = e.items[LAYOUT_ITEMS / 2 + 5].clone();
    let handles = [pairs::START, "top_left", pairs::CENTER, "middle", pairs::END, "hole1"];
    let mut found = 0;
    let ms = median_ms(5, || {
        for i in 0..SEARCHES {
            let at = [(i * 37 % 3_900) as f32, (i * 71 % 7_000) as f32];
            found += pairs::candidate_receivers(&e, &parts, &dragged, handles[i % handles.len()], at, 100.0).len();
        }
    });
    assert!(found > 0);
    report_on("   panel", 0, &LAYOUT_CANDIDATES, ms / SEARCHES as f64)
}

/// The sizes of [`own_edit_budgets`]: four times the pages.
const SCALING_SIZES: [usize; 2] = [500, 2000];

/// The own edits measured: what the user does to one symbol (a move, another tag, a new one, one deleted), each committed
/// by the session with its fixups; then the same on a page with a wire of a cable, whose core row has to follow the wire
/// (`line::follow`).
const OWN_EDITS: [[Budget; 4]; 2] = [
    [
        OWN_EDIT,
        Budget { name: "  a symbol retagged", ..OWN_EDIT },
        Budget { name: "  a symbol created", ..OWN_EDIT },
        Budget { name: "  a symbol deleted", ..OWN_EDIT },
    ],
    [
        OWN_EDIT_CABLED,
        Budget { name: "  retagged beside a cable", ..OWN_EDIT_CABLED },
        Budget { name: "  created beside a cable", ..OWN_EDIT_CABLED },
        Budget { name: "  deleted beside a cable", ..OWN_EDIT_CABLED },
    ],
];

/// The time of each of [`OWN_EDITS`] as the editor makes it (typed ops committed with their fixups by the session, without
/// the analysis after them) on the benchmark project of `pages` pages; `cabled`: on a page with a wire of a cable.
fn own_edits_ms(pages: usize, cabled: bool) -> [f64; 4] {
    let mut s = Session::new(scale_project(pages), None);
    // In the middle: what looks for the page or the symbol walks half of the project.
    let page = s.prj.pages[s.prj.pages.len() / 2..].iter().find(|pg| !pg.symbols.is_empty() && cabled == pg.wires.iter().any(|w| !w.cable.is_empty())).expect("a page with symbols");
    let (page, sym) = (page.id, page.symbols[0].clone());
    let mut n = 0_u64;
    let commit = |s: &mut Session, command: &str, op: TypedOp| {
        let start = Instant::now();
        s.edit_ops(openecraft_core::engine::Origin::Editor, command, vec![Op::Typed(op)]).expect("op");
        start.elapsed().as_secs_f64() * 1000.0
    };
    let mut times: [Vec<f64>; 4] = Default::default();
    // The first round warms up what a session makes once.
    for round in 0..=OWN_EDIT_ROUNDS {
        n += 1;
        let moved = TypedOp::set(&s.prj, sym.id, PropRef::SymbolPos, Value::Pos(P { x: n as f32 * 2.0, y: 7.0 })).expect("symbol");
        let moved = commit(&mut s, "move", moved);
        let retagged = TypedOp::set(&s.prj, sym.id, PropRef::SymbolTag, Value::Text(format!("-K9{n:04}"))).expect("symbol");
        let retagged = commit(&mut s, "tag", retagged);
        let new = SymbolInst { id: 1_000_000_000 + n, tag: format!("-K8{n:04}"), ..sym.clone() };
        let id = new.id;
        let created = TypedOp::create(&s.prj, page, Object::Symbol(Box::new(new)));
        let created = commit(&mut s, "place", created);
        let deleted = TypedOp::delete(&s.prj, id).expect("symbol");
        let deleted = commit(&mut s, "delete", deleted);
        if round > 0 {
            for (all, ms) in times.iter_mut().zip([moved, retagged, created, deleted]) {
                all.push(ms);
            }
        }
    }
    times.map(|mut t| {
        t.sort_by(f64::total_cmp);
        t[t.len() / 2]
    })
}

/// The own edits on 500 pages and, with `scaling`, on 2,000 pages too: tracked changes (roadmap 1.2) make each cost the
/// same on both but for short scans ([`OWN_EDIT_GROWTH_FLOOR_MS`]); one that syncs or compares the whole project fails.
fn own_edit_budgets(scaling: bool) -> bool {
    let mut ok = true;
    for (budgets, cabled) in OWN_EDITS.iter().zip([false, true]) {
        let small = own_edits_ms(SCALING_SIZES[0], cabled);
        for (budget, ms) in budgets.iter().zip(small) {
            ok &= report(SCALING_SIZES[0], 0, budget, ms);
        }
        if !scaling {
            continue;
        }
        let large = own_edits_ms(SCALING_SIZES[1], cabled);
        for (budget, (small, large)) in budgets.iter().zip(small.into_iter().zip(large)) {
            ok &= report(SCALING_SIZES[1], 1, budget, large);
            let (times, more) = (large / small.max(1e-6), large - small);
            let grows = times > OWN_EDIT_GROWTH && more > OWN_EDIT_GROWTH_FLOOR_MS;
            ok &= !grows;
            println!("{}x the pages  {:<34} {times:.2}x the time, {more:+.3} ms   {}", SCALING_SIZES[1] / SCALING_SIZES[0], budget.name, if grows { "GROWS WITH THE PAGES" } else { "ok" });
        }
    }
    ok
}

fn main() {
    let arg = std::env::args().skip(1).find(|a| !a.starts_with('-')).unwrap_or_default();
    let sizes: Vec<(usize, usize)> = SIZES.iter().copied().enumerate().filter(|(_, n)| arg == "all" || arg.is_empty() && *n == SIZES[0] || arg == n.to_string()).collect();
    if arg == "block" {
        std::process::exit(if block_budgets() { 0 } else { 1 });
    }
    if arg == "goal" {
        std::process::exit(if goal_budgets() { 0 } else { 1 });
    }
    if arg == "layout" {
        std::process::exit(if layout_budgets() { 0 } else { 1 });
    }
    if sizes.is_empty() && arg != "scaling" {
        eprintln!("unknown size '{arg}': all, scaling, goal, block, layout, {:?}", SIZES);
        std::process::exit(2);
    }
    // The 2,000-page project runs nightly (D-R8): with `all` or `2000`, or alone with `scaling`.
    let mut ok = own_edit_budgets(arg == "all" || arg == "2000" || arg == "scaling");
    if arg == "scaling" {
        std::process::exit(if ok { 0 } else { 1 });
    }
    ok &= reimport_budgets();
    ok &= block_budgets();
    ok &= layout_budgets();
    for (size, pages) in sizes {
        // The large project takes minutes per run: one run each, the small ones a median.
        let runs = |n: usize| if pages > 2000 { 1 } else { n };
        let mut prj = scale_project(pages);
        let json = prj.to_json();
        ok &= report(pages, size, &OPEN, median_ms(runs(3), || drop(Analysis::build(&Project::from_json(&json).expect("project")))));
        ok &= folder_budgets(pages, size, runs(3), &prj);

        // After every edit the ids of the devices and of the structure levels are synced: a project that is current must cost little.
        prj.sync_device_ids();
        ok &= report(pages, size, &SYNC, median_ms(runs(5), || prj.sync_device_ids()));
        ok &= report(pages, size, &SYNC_STRUCTURE, median_ms(runs(5), || prj.sync_structure_ids()));

        let mut cache = QueryDb::default();
        let mut an = cache.analyse(&prj);
        let (page, mut moved) = (pages / 2, 0.0);
        ok &= report(pages, size, &EDIT, median_ms(runs(5), || {
            moved += 2.0;
            prj.pages[page].symbols[3].pos.x += moved;
            // The way the session refreshes after an edit: the routing of the state before stands in.
            an = cache.analyse_kept(&prj, &an.routing);
        }));

        // A device that gets one more of its part: the queries find that it moves nothing in the panel layout (this project
        // has none) and compute no connections again (2.4 E4).
        let tag = prj.devices.iter().find(|(_, d)| !d.parts.is_empty()).map(|(tag, _)| tag.clone()).expect("a device with parts");
        ok &= report(pages, size, &EDIT_PARTS, median_ms(runs(5), || {
            prj.devices.get_mut(tag.as_str()).expect("device").parts[0].count += 1;
            an = cache.analyse_kept(&prj, &an.routing);
        }));

        // The editor: the structure of an edit (netlists, wiring, index, panels) and then its checks run on a worker;
        // the frame of the edit only copies the project and the queries, the frames after it ask whether the
        // jobs are done and the frame that adopts the structure swaps it in. Without a runner `refresh` builds
        // and checks in the frame. The longest frame of either is the time the window is blocked.
        let plugins = Plugins::new(Vec::<String>::new());
        let mut session = Session::new(prj.clone(), None);
        session.wait_opened(&plugins);
        ok &= report(pages, size, &SNAPSHOT, median_ms(runs(5), || drop((session.prj.clone(), session.queries().clone(), session.analysis.routing.clone()))));
        ok &= report(pages, size, &EDIT_FRAME_WORKER, longest_frame(&mut session, &plugins, runs(5), true));
        ok &= report(pages, size, &EDIT_FRAME_INLINE, longest_frame(&mut session, &plugins, runs(3), false));
        ok &= report(pages, size, &REPORT_FRAME_WORKER, longest_report_frame(&mut session, &plugins, runs(5), true));
        ok &= report(pages, size, &REPORT_FRAME_INLINE, longest_report_frame(&mut session, &plugins, runs(3), false));
        drop(session);

        // What the history costs to commit one small edit of one symbol, apart from the analysis: the edit names its page
        // (`set_known`), or the whole project is compared as for a write that names nothing.
        let sym = prj.pages[page].symbols[3].id;
        let mut h = History::new(&prj);
        let mut commit = |known: bool| {
            moved += 2.0;
            let op = Op::Typed(TypedOp::set(&prj, sym, PropRef::SymbolPos, Value::Pos(P { x: moved, y: 7.0 })).expect("symbol"));
            op.apply(&mut prj).expect("op");
            h.set_known(known);
            assert!(h.track_ops(&prj, vec![op], "move"));
        };
        ok &= report(pages, size, &COMMIT, median_ms(runs(9), || commit(true)));
        ok &= report(pages, size, &COMMIT_WHOLE, median_ms(runs(5), || commit(false)));

        let opts = Opts::default();
        let mut n = 0;
        ok &= report(pages, size, &PAGE, median_ms(9, || {
            let mut d = Count::default();
            draw_page(&mut d, &prj, &an.index, &an, page, &opts);
            n = d.0;
        }));
        assert!(n > 100, "the page drew {n} elements");

        // Another page each run, none drawn before: what a click in the navigator costs.
        let mut next = 0;
        ok &= report(pages, size, &SWITCH, median_ms(9, || {
            next += 7;
            draw_page(&mut Count::default(), &prj, &an.index, &an, (page + next) % pages, &opts);
        }));

        // A custom value on every symbol: what the server sync compares on every change.
        let def = openecraft_core::properties::PropDef { key: "user.bench".into(), name: "Bench".into(), class: openecraft_core::properties::ObjectClass::Function, ..Default::default() };
        openecraft_core::properties::define(&mut prj, def).expect("define");
        let prop = openecraft_core::properties::all_defs(&prj).find(|d| d.key == "user.bench").expect("defined").id;
        let ids: Vec<u64> = prj.pages.iter().flat_map(|p| p.symbols.iter().map(|s| s.id)).collect();
        for id in &ids {
            prj.property_rows.set(*id, prop, 0, Some(PropValue::Text("x".into())));
        }
        let mut other = prj.clone();
        other.property_rows.set(ids[ids.len() / 2], prop, 0, Some(PropValue::Text("y".into())));
        ok &= report(pages, size, &COLLAB, median_ms(runs(5), || assert_eq!(openecraft_core::collab::changes(&prj, &other).len(), 1)));

        ok &= report(pages, size, &CHECKS, median_ms(runs(3), || drop(openecraft_analysis::checks::run_builtin(&prj, &an))));
        ok &= view_budgets(pages, size, runs);
    }
    if !ok {
        eprintln!("speed budget exceeded");
        std::process::exit(1);
    }
}
