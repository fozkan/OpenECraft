//! Everything derived from the project that the front ends, reports, checks and
//! exports share: device index, netlists, connections, panel wiring, 3D routing and
//! field plan, the report tables of the registered reports (generated on demand) and
//! the issues the host's checks found.

use crate::ext::{cancel::uncancelled, Report};
use crate::harness::queries::HarnessQueries;
use crate::harness::{topology::Topology, Harness, HarnessWire};
use crate::index::Index;
pub use crate::issue::{Issue, Severity};
pub use crate::parallel::{join, par_map, par_map_n, threads};
use crate::model::{Project, ReportId};
use crate::netlist::{Connection, NetQueries, Netlist};
use crate::panel::{self, OpenWire, RoutedWire};
use crate::report_queries::{Area, Reader, ReportDb};
use crate::table::Table;
pub use queries::PanelQueries;
use openecraft_i18n::tr;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// A wire, its cable and its core.
type OwnCore = (u64, String, String);
/// The cores of the wires of each page, once a page was drawn.
type PageCores = Arc<OnceLock<HashMap<usize, Vec<OwnCore>>>>;
/// The queries of the harnesses, shared by the analyses built one after the other.
type HarnessDb = Arc<Mutex<HarnessQueries>>;

/// Everything derived from the project that is expensive enough to cache. The report
/// tables are generated when they are first asked for ([`Analysis::report`]).
#[derive(Default)]
pub struct Analysis {
    /// Tells this analysis from every other one built before (caches of the front ends
    /// that follow the analysis); 0 for an empty one.
    pub id: u64,
    /// Device / cross-reference index.
    pub index: Index,
    /// Netlist with the terminal sides bridged: like [`Analysis::open`] and [`Analysis::ends`] the same `Arc` from
    /// analysis to analysis of one [`QueryDb`] while it stays equal, as [`Analysis::connections`].
    pub netlist: Arc<Netlist>,
    /// Netlist with the terminal sides apart: one net per physical connection
    /// (wire numbers, cables).
    pub open: Arc<Netlist>,
    pub issues: Vec<Issue>,
    /// Virtual wiring of the panel layout.
    pub wiring: Vec<RoutedWire>,
    /// Connections the panel layout could not route: the same `Arc` while they stay equal, as the connections.
    pub open_wires: Arc<Vec<OpenWire>>,
    /// Changes since the last revision (revision marks).
    pub changes: Vec<crate::revision::PageChanges>,
    /// Point-to-point connections: the same `Arc` from analysis to analysis of one [`QueryDb`] while they stay
    /// equal.
    pub connections: Arc<Vec<Connection>>,
    /// The cable and core of the wires of each page as the connections read them, read out of them at the first
    /// page drawn ([`Analysis::wire_cores`]); shared by the analyses of one [`QueryDb`] with the same connections.
    cores: PageCores,
    /// The nets with the terminals drawn open, where there are any ([`Analysis::drawn`]).
    drawn: OnceLock<Option<Box<Netlist>>>,
    /// The wires at each connection point, for the termination of their ends (twin
    /// ferrules).
    pub ends: Arc<crate::production::Ends>,
    /// Fill levels of the cable ducts the wiring runs through.
    pub duct_fill: Vec<panel::DuctFill>,
    /// The weight of each enclosure, by index ([`panel::enclosure_weight`] with its wires and cables).
    pub weights: Vec<panel::Weight>,
    /// 3D routing of wires, cables and tubes.
    pub routing: crate::routing3d::Routing,
    /// `routing` is what is left of the routing of an earlier state until the routing
    /// of this one is ready ([`QueryDb::analyse_kept`]).
    pub routes_pending: bool,
    /// Cables planned through the route network of the plant.
    pub field: crate::field::Plan,
    /// Reports the tables come from: the built-in ones until the host sets the
    /// reports of its registry ([`Analysis::set_reports`]).
    reports: Vec<Report>,
    /// The report tables as queries, kept with the [`QueryDb`] from analysis to analysis.
    report_db: ReportDb,
    /// The wires and topologies of the harnesses as queries, kept likewise.
    harnesses: HarnessDb,
    /// The tables [`Analysis::make_report`] made, given before the queries, which hold those of later analyses.
    made: Vec<(String, Arc<Table>)>,
    /// The project has changed since the analysis was built: its page and symbol numbers do not fit it any more, so
    /// [`Analysis::report`] computes no table and gives the last one. Set by a window while it draws.
    pub behind: bool,
    /// The reports whose tables are still being made beside the window: [`Analysis::report`] gives the last one of these,
    /// as when it is [`Analysis::behind`]. Set by a window while it draws.
    pub late: Vec<ReportId>,
    /// The tables of [`Analysis::hold_report`].
    held: Vec<Held>,
    /// Findings of the layout checks per enclosure.
    layout: Mutex<HashMap<usize, Arc<Vec<panel::Finding>>>>,
    /// The connections and nets as external plugins get them, made when first asked for.
    pub(crate) sent: crate::report_queries::sent::Made,
}

/// A table of [`Analysis::compute_report`].
pub struct MadeReport {
    id: ReportId,
    table: Arc<Table>,
    /// It read an area the report did not declare, so it depends on every analysis.
    every: bool,
    /// The language and the [`Report::stamp`] it was made with.
    with: (openecraft_i18n::Lang, Option<u64>),
}

impl MadeReport {
    /// The report it is of.
    pub fn id(&self) -> ReportId {
        self.id
    }

    pub fn table(&self) -> &Arc<Table> {
        &self.table
    }
}

/// A table of [`Analysis::hold_report`]: given while the language and the number `stamp` gives are those it was taken with.
struct Held {
    name: String,
    table: Arc<Table>,
    stamp: fn() -> u64,
    with: (openecraft_i18n::Lang, u64),
}

/// Id of the next analysis built.
static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// The steps of building an analysis, in their order, and the checks the host runs
/// on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Netlists,
    Connections,
    Wiring,
    Routing,
    Ducts,
    Checks,
}

impl Step {
    pub const ALL: [Step; 6] = [Step::Netlists, Step::Connections, Step::Wiring, Step::Routing, Step::Ducts, Step::Checks];

    pub fn title(self) -> &'static str {
        match self {
            Step::Netlists => tr("Building the netlists"),
            Step::Connections => tr("Collecting the connections"),
            Step::Wiring => tr("Wiring the panels"),
            Step::Routing => tr("Routing cables and pipes in 3D"),
            Step::Ducts => tr("Filling the cable ducts"),
            Step::Checks => tr("Checking the project"),
        }
    }
}

/// Where a build of the analysis is: its step and, in a step of many items (the 3D
/// routing), how many of `total` are done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub step: Step,
    pub done: usize,
    pub total: usize,
}

/// What an analysis keeps for the next one of the same project: the queries of the
/// netlists and connections (a page is scanned again only when it or the symbol
/// library changed) and the 3D routing while nothing it depends on changed are
/// reused (see [`QueryDb::analyse`]). A clone is a snapshot of the query databases (it
/// keeps their results and goes on on its own), except the report tables and the harnesses, which the clone shares
/// (a table computed by an analysis of either is kept for both).
#[derive(Clone, Default)]
pub struct QueryDb {
    queries: NetQueries,
    routing: crate::routing3d::Cache,
    index: crate::index::IndexDb,
    panels: PanelQueries,
    reports: ReportDb,
    harnesses: HarnessDb,
    checks: crate::ext::CheckQueries,
    /// The connections of the last analysis and its [`Analysis::cores`], for the next one with the same `Arc`.
    cores: Option<(Arc<Vec<Connection>>, PageCores)>,
    /// What changed in the project since the build before, for the next build only.
    changes: Option<crate::changes::ChangeSet>,
}

impl QueryDb {
    /// The results of the checks that declare what they read, kept from build to build.
    pub fn checks_mut(&mut self) -> &mut crate::ext::CheckQueries {
        &mut self.checks
    }

    /// The queries of the netlists: their page scans are kept in the project folder
    /// (`store::results`).
    pub fn net_queries_mut(&mut self) -> &mut NetQueries {
        &mut self.queries
    }

    /// How often the query of this name ran its function since the first build (the
    /// queries of the index, the netlists, the panels, the 3D routing and the harnesses; names are unique), for tests
    /// and the profile of the session.
    pub fn recomputed(&self, name: &str) -> usize {
        self.queries.recomputed(name) + self.index.recomputed(name) + self.panels.recomputed(name) + self.routing.recomputed(name) + self.harnesses.lock().map_or(0, |h| h.recomputed(name))
    }

    /// Another project comes: a report page of it does not show the last table of the one before ([`Analysis::behind`]).
    pub fn forget_last_tables(&mut self) {
        self.reports.forget_last();
    }

    /// How many report tables were computed (not counting kept ones).
    pub fn reports_recomputed(&self) -> usize {
        self.reports.recomputed()
    }

    /// Tells the cache what changed in the project since its last build
    /// ([`crate::history::History::changes_since`]): the next build compares only the pages
    /// and enclosures the change set names with the ones it holds, instead of all of them.
    /// Only for a project that differs from the last one built by these changes alone.
    pub fn set_changes(&mut self, changes: crate::changes::ChangeSet) {
        self.changes = Some(changes);
    }

    /// Pages and enclosures the last build compared with the ones the queries hold
    /// (all of them without [`QueryDb::set_changes`]).
    pub fn compared(&self) -> usize {
        self.queries.compared() + self.index.compared() + self.panels.compared()
    }

    /// Pages scanned again by the last build (both netlists).
    pub fn scanned(&self) -> usize {
        self.queries.scanned()
    }

    /// The 3D routing kept here as text, for [`QueryDb::adopt_routing`] of a build of
    /// the same project where it cannot be handed over otherwise (another process,
    /// the worker of a web page); none before the first build.
    pub fn routing_searched(&self) -> Option<String> {
        self.routing.searched()
    }

    /// Takes a 3D routing searched elsewhere ([`QueryDb::routing_searched`]): the next
    /// build takes it instead of searching, if it is of the same wiring and language.
    pub fn adopt_routing(&mut self, searched: &str) -> Result<(), String> {
        self.routing.adopt(searched)
    }

    /// A routing ([`QueryDb::routing_searched`]) as one of any language, for a routing
    /// known to have no translated text (the same in several languages).
    pub fn routing_for_any_language(searched: &str) -> Result<String, String> {
        crate::routing3d::Cache::for_any_language(searched)
    }

    /// Takes the 3D routing kept by `other` (a build of the same project elsewhere,
    /// e.g. in the background).
    pub fn keep_routing(&mut self, other: QueryDb) {
        self.routing = other.routing;
    }
}

impl Analysis {
    /// The analysis of a project on query databases of its own: nothing kept, for one
    /// use (tests, exports, commands that change the project). A front end that analyses
    /// again and again keeps a [`QueryDb`] and asks it ([`QueryDb::analyse`]).
    pub fn build(prj: &Project) -> Analysis {
        QueryDb::default().analyse(prj)
    }

    /// The connection of a key ([`crate::netlist::connection_key`]), if the drawing has it: the first of several, as
    /// the parallel cores of a cable, or two cables with the same source and target, join the same connection points.
    pub fn connection(&self, key: &crate::netlist::ConnectionKey) -> Option<&Connection> {
        self.connections.iter().find(|c| c.key == *key)
    }
}

impl QueryDb {
    /// The analysis of `prj`, taking from the databases what did not change since the
    /// last one. On machines with several cores the two netlists are built at the same time.
    pub fn analyse(&mut self, prj: &Project) -> Analysis {
        self.analyse_progress(prj, &|_| {})
    }

    /// Like [`QueryDb::analyse`], telling `progress` each step it begins and, in the 3D
    /// routing, each route.
    pub fn analyse_progress(&mut self, prj: &Project, progress: &(dyn Fn(Progress) + Sync)) -> Analysis {
        Analysis::build_inner(prj, self, progress, None)
    }

    /// Like [`QueryDb::analyse`], but the 3D routing is not searched: it is taken from
    /// the databases where nothing it depends on changed, otherwise what still fits of
    /// `before` (the routing of an earlier state) stands in for it, and
    /// [`Analysis::routes_pending`] is set. Fast enough after every edit; the routing is
    /// searched by an analysis elsewhere and handed over with [`QueryDb::keep_routing`].
    pub fn analyse_kept(&mut self, prj: &Project, before: &crate::routing3d::Routing) -> Analysis {
        self.analyse_kept_progress(prj, before, &|_| {})
    }

    /// Like [`QueryDb::analyse_kept`], telling `progress` each step it begins.
    pub fn analyse_kept_progress(&mut self, prj: &Project, before: &crate::routing3d::Routing, progress: &(dyn Fn(Progress) + Sync)) -> Analysis {
        Analysis::build_inner(prj, self, progress, Some(before))
    }
}

impl Analysis {
    fn build_inner(prj: &Project, cache: &mut QueryDb, progress: &(dyn Fn(Progress) + Sync), before: Option<&crate::routing3d::Routing>) -> Analysis {
        let step = |step| progress(Progress { step, done: 0, total: 0 });
        step(Step::Netlists);
        // Old files keep page id 0 (or repeated ids): a change set names no page there.
        let changes = cache.changes.take().filter(|_| {
            let ids: std::collections::BTreeSet<u64> = prj.pages.iter().map(|p| p.id).collect();
            ids.len() == prj.pages.len() && !ids.contains(&0)
        });
        let QueryDb { queries, routing: kept, index: queried, panels, reports: kept_reports, harnesses, cores: kept_cores, .. } = cache;
        queries.sync_changed(prj, changes.as_ref());
        let (netlist, open) = queries.netlists(prj);
        let idx = queried.build_changed(prj, changes.as_ref());
        step(Step::Connections);
        let conns = queries.connections(prj, &netlist, &open);
        let cores = match kept_cores {
            Some((of, cores)) if Arc::ptr_eq(of, &conns) => cores.clone(),
            _ => kept_cores.insert((conns.clone(), PageCores::default())).1.clone(),
        };
        step(Step::Wiring);
        panels.sync_changed(prj, &conns, changes.as_ref());
        let (mut wiring, open_wires) = panels.wiring(prj, &conns);
        crate::routing3d::over_door::wires_beside_cables(prj, &mut wiring, &conns, &open);
        // The queries are not shared between threads: these run before the routing.
        let (field, changes, mut weights) = (panels.field(prj, &conns), panels.changes(prj), panels.weights(prj));
        step(Step::Routing);
        let (routing, routes_pending) = match before {
            None => (crate::routing3d::analyse_cached(prj, &mut wiring, &conns, &open, kept, &|done, total| progress(Progress { step: Step::Routing, done, total })), false),
            Some(before) => match crate::routing3d::kept(prj, &mut wiring, &conns, &open, kept) {
                Some(routing) => (routing, false),
                // Only control points changed: the routes they lead searched again now,
                // among the others where they lie, until the whole routing is done.
                None => (crate::routing3d::rerouted(prj, &mut wiring, &conns, &open, kept).unwrap_or_else(|| before.interim(prj.layout.enclosures.len())), true),
            },
        };
        crate::routing3d::weight::add(prj, &wiring, &open_wires, &routing, &mut weights);
        step(Step::Ducts);
        let fill = panels.duct_fill(prj, &wiring, &crate::routing3d::duct_contents(prj, &routing));
        Analysis {
            id: NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            index: idx,
            netlist,
            open,
            issues: Vec::new(),
            wiring,
            open_wires,
            changes,
            cores,
            drawn: OnceLock::new(),
            ends: panels.ends(prj, &conns),
            connections: conns,
            duct_fill: fill,
            weights,
            routing,
            routes_pending,
            field,
            reports: Vec::new(),
            report_db: kept_reports.share(),
            harnesses: harnesses.clone(),
            made: Vec::new(),
            behind: false,
            late: Vec::new(),
            held: Vec::new(),
            layout: Mutex::default(),
            sent: Default::default(),
        }
    }

    /// This analysis once more on the same report queries: to make its tables on another thread while a window shows it.
    /// Without the tables made so far. It has an `id` of its own: the queries compare what a report reads once for each
    /// `id`, and the window may ask with a project that holds an edit still open.
    pub fn copy(&self) -> Analysis {
        Analysis {
            id: NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            index: self.index.clone(),
            netlist: self.netlist.clone(),
            open: self.open.clone(),
            issues: self.issues.clone(),
            wiring: self.wiring.clone(),
            open_wires: self.open_wires.clone(),
            changes: self.changes.clone(),
            connections: self.connections.clone(),
            cores: self.cores.clone(),
            drawn: OnceLock::new(),
            ends: self.ends.clone(),
            duct_fill: self.duct_fill.clone(),
            weights: self.weights.clone(),
            routing: self.routing.clone(),
            routes_pending: self.routes_pending,
            field: self.field.clone(),
            reports: self.reports.clone(),
            report_db: self.report_db.share(),
            harnesses: self.harnesses.clone(),
            made: Vec::new(),
            behind: false,
            late: Vec::new(),
            held: Vec::new(),
            layout: Mutex::default(),
            sent: Default::default(),
        }
    }

    /// This analysis with the revision marks `changes` of a copy of its project that marks them otherwise (an export
    /// with a revision marking of its own): the rest as it is, the report tables made again from the copy.
    pub fn with_changes(&self, changes: Vec<crate::revision::PageChanges>) -> Analysis {
        Analysis { changes, report_db: ReportDb::default(), harnesses: HarnessDb::default(), ..self.copy() }
    }

    /// The nets as they are drawn, for what shows them ([`crate::netlist::as_drawn`]); `prj` is the project of the analysis.
    /// [`Analysis::netlist`] has every terminal closed, as the calculations take it.
    pub fn drawn(&self, prj: &Project) -> &Netlist {
        let drawn = self.drawn.get_or_init(|| match crate::netlist::as_drawn(prj, &self.netlist) {
            std::borrow::Cow::Borrowed(_) => None,
            std::borrow::Cow::Owned(nl) => Some(Box::new(nl)),
        });
        drawn.as_deref().unwrap_or(&self.netlist)
    }

    /// The cable and core of the wires of the page of index `page` ([`crate::netlist::wire_cores_on_page`]); the
    /// connections are walked once for all pages, and not again for the next analysis with the same ones.
    pub fn wire_cores(&self, page: usize) -> crate::netlist::WireCores<'_> {
        let cores = self.cores.get_or_init(|| {
            let mut on: HashMap<usize, Vec<OwnCore>> = HashMap::new();
            for ((page, wire), (cable, core)) in crate::netlist::wire_cores(&self.connections) {
                on.entry(page).or_default().push((wire, cable.into(), core.into()));
            }
            on
        });
        cores.get(&page).into_iter().flatten().map(|(wire, cable, core)| ((page, *wire), (cable.as_str(), core.as_str()))).collect()
    }

    /// What the reports keep for their next tables ([`Reader::keep`]).
    pub(crate) fn report_parts(&self) -> &crate::report_queries::Parts {
        self.report_db.parts()
    }

    /// The reports the tables come from.
    pub fn reports(&self) -> &[Report] {
        &self.reports
    }

    /// Takes the reports of the host's registry (built-in and of plugins).
    pub fn set_reports(&mut self, reports: impl IntoIterator<Item = Report>) {
        self.reports = reports.into_iter().collect();
        self.made.clear();
        self.held.clear();
        self.report_db.register(&self.reports);
    }

    /// The table of a report: generated on the first call (from the project the
    /// analysis was built from) and kept, also for the analyses built next with the
    /// same [`QueryDb`] while what the report reads stays as it is ([`crate::report_queries`]).
    /// `None` for a report that is not registered, or that has no table yet while the analysis [waits for it](Analysis::awaits).
    pub fn report(&self, prj: &Project, id: impl Into<ReportId>) -> Option<Arc<Table>> {
        let id = id.into();
        let r = self.reports.iter().find(|r| r.name == id.as_str())?;
        if let Some((_, table)) = self.made.iter().find(|(name, _)| *name == r.name) {
            return Some(table.clone());
        }
        if let Some(h) = self.held.iter().find(|h| h.name == r.name && h.with == (openecraft_i18n::lang(), (h.stamp)())) {
            self.report_db.keep_last(id, &h.table);
            return Some(h.table.clone());
        }
        if self.awaits(id) {
            return self.report_db.last(id);
        }
        // Kept beyond the check that may have asked for it: whole, also when its run is cancelled.
        let table = uncancelled(|| crate::frame::with_column_offsets(prj, || self.report_db.table(prj, self, r).unwrap_or_else(|| Arc::new((r.run)(prj, self).unwrap_or_default()))));
        self.report_db.keep_last(id, &table);
        Some(table)
    }

    /// [`Analysis::report`] computes no table of report `id` now, as a new one is on its way: the analysis is
    /// [`Analysis::behind`], or the table is [`Analysis::late`].
    pub fn awaits(&self, id: ReportId) -> bool {
        self.behind || self.late.contains(&id)
    }

    /// Takes `table` as the one of report `id` for as long as this analysis is shown: made beside the window from
    /// the project the analysis was built from. It is no longer given once the language or `stamp`, a number for the
    /// settings of this computer, changed.
    pub fn hold_report(&mut self, id: impl Into<ReportId>, table: Arc<Table>, stamp: fn() -> u64) {
        let id = id.into();
        self.held.retain(|h| h.name != id.as_str());
        self.held.push(Held { name: id.as_str().to_string(), table, stamp, with: (openecraft_i18n::lang(), stamp()) });
    }

    /// Makes the table of report `id` for a window that is to find it: outside the queries, which stay free for other
    /// tables while a plugin takes its time. A report with a [`Report::key`], or one that does not declare its reads, then
    /// gives this table for as long as the analysis is shown, also after the language or a setting changed: it is
    /// not computed on the thread of the window, the next analysis has the new one.
    pub fn make_report(&mut self, prj: &Project, id: impl Into<ReportId>) {
        if let Some(made) = self.compute_report(prj, id) {
            self.put_report(made);
        }
    }

    /// The first half of [`Analysis::make_report`]: the table, which [`Analysis::put_report`] then puts into this analysis or
    /// the one it is a [`Analysis::copy`] of. Several may be made at the same time. `None` for a report that is not
    /// registered.
    pub fn compute_report(&self, prj: &Project, id: impl Into<ReportId>) -> Option<MadeReport> {
        let id = id.into();
        let r = self.reports.iter().find(|r| r.name == id.as_str())?;
        let (table, every) = uncancelled(|| crate::frame::with_column_offsets(prj, || self.report_db.table_apart(prj, self, r)));
        Some(MadeReport { id, table, every, with: (openecraft_i18n::lang(), r.stamp.as_ref().map(|s| s())) })
    }

    /// The tables of all reports `ids`, in their order, when the report queries still hold every one from an analysis
    /// before; `None` when one has to be made. Nothing is made here, and where the netlists, the connections or their ends
    /// are others than those a report was last compared with, it says no without comparing anything: cheap enough for the
    /// time before an edit is shown. Asked with the project this analysis was built from, before the analysis is shown: it
    /// gets another `id`, as a window may ask with a project that holds an edit still open ([`Analysis::copy`]).
    pub fn kept_reports(&mut self, prj: &Project, ids: &[ReportId]) -> Option<Vec<MadeReport>> {
        let kept = self.held_by_queries(prj, ids);
        if self.id != 0 {
            self.id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        kept
    }

    fn held_by_queries(&self, prj: &Project, ids: &[ReportId]) -> Option<Vec<MadeReport>> {
        let reports: Vec<&Report> = ids.iter().map(|id| self.reports.iter().find(|r| r.name == id.as_str())).collect::<Option<_>>()?;
        let tables = self.report_db.kept(prj, self, &reports)?;
        let made = |((id, r), table): ((&ReportId, &&Report), Arc<Table>)| MadeReport { id: *id, table, every: false, with: (openecraft_i18n::lang(), r.stamp.as_ref().map(|s| s())) };
        Some(ids.iter().zip(&reports).zip(tables).map(made).collect())
    }

    /// Takes a table made by [`Analysis::compute_report`] of this analysis or a copy of it.
    pub fn put_report(&mut self, made: MadeReport) {
        let MadeReport { id, table, every, with: then } = made;
        self.report_db.keep_last(id, &table);
        let Some(at) = self.reports.iter().position(|r| r.name == id.as_str()) else { return };
        let r = &mut self.reports[at];
        // The queries hold the table of a report they tell by its functions, but one that failed or depends on every analysis
        // only for the analysis that made it, which may be a copy: asked for again it would be made on the thread of the window.
        let held = r.reads.is_some() && r.key.is_none();
        if r.reads.is_some() && self.id == 0 || held && !table.failed && !every {
            return;
        }
        self.made.retain(|(name, _)| *name != id.as_str());
        self.made.push((id.as_str().to_string(), table.clone()));
        if held {
            return;
        }
        let given = table.clone();
        r.run = Arc::new(move |_: &Project, _: &Analysis| Ok(Table::clone(&given)));
        if r.reads.is_none() {
            return;
        }
        let stamp = r.stamp.clone();
        let now = move || (openecraft_i18n::lang(), stamp.as_ref().map(|s| s()));
        let areas = r.areas.clone();
        r.reads = Some(Arc::new(move |rd: &Reader| {
            // What the table was made from, so that the queries compute it again for a later analysis.
            rd.project(&areas);
            if every || now() != then {
                rd.each_analysis();
            }
            Ok(Table::clone(&table))
        }));
    }

    /// How many report tables the queries computed so far, for tests.
    pub fn reports_computed(&self) -> usize {
        self.report_db.recomputed()
    }

    /// The reports that read an area of the project or the analysis they did not declare, each once, for
    /// tests: every entry is a bug of the report, the list must be empty.
    pub fn reports_undeclared(&self) -> Vec<(String, crate::report_queries::Area)> {
        self.report_db.undeclared()
    }

    /// The findings of the layout checks of enclosure `ei` ([`panel::validate`]),
    /// made on the first call (from the project the analysis was built from) and kept.
    pub fn layout_findings(&self, prj: &Project, ei: usize) -> Arc<Vec<panel::Finding>> {
        if let Some(f) = self.layout.lock().ok().and_then(|m| m.get(&ei).cloned()) {
            return f;
        }
        let Some(e) = prj.layout.enclosures.get(ei) else { return Arc::default() };
        let found = Arc::new(panel::validate(prj, e));
        if let Ok(mut m) = self.layout.lock() {
            m.insert(ei, found.clone());
        }
        found
    }

}

pub mod given;
mod queries;
impl crate::harness::Wired for Analysis {
    fn connections(&self) -> &[Connection] {
        &self.connections
    }

    fn open(&self) -> &Netlist {
        &self.open
    }

    fn wiring(&self) -> &[RoutedWire] {
        &self.wiring
    }

    fn routing(&self) -> &crate::routing3d::Routing {
        &self.routing
    }

    fn harness_wires(&self, prj: &Project, h: &Harness) -> Arc<Vec<HarnessWire>> {
        let kept = self.harnesses.lock().ok().and_then(|mut q| q.wires(prj, self, self.id, h));
        kept.unwrap_or_else(|| Arc::new(crate::harness::wires(prj, self, &h.tag)))
    }

    fn harness_topology(&self, prj: &Project, h: &Harness) -> Arc<Topology> {
        let kept = self.harnesses.lock().ok().and_then(|mut q| q.topology(prj, self, self.id, h));
        kept.unwrap_or_else(|| Arc::new(crate::harness::topology::build(prj, self, h, &crate::harness::wires(prj, self, &h.tag))))
    }
}

/// The harness functions run in a report or a check that declares its reads: what they take is recorded.
impl crate::harness::Wired for Reader<'_> {
    fn connections(&self) -> &[Connection] {
        Reader::connections(self)
    }

    fn open(&self) -> &Netlist {
        Reader::open(self)
    }

    fn wiring(&self) -> &[RoutedWire] {
        Reader::wiring(self)
    }

    fn routing(&self) -> &crate::routing3d::Routing {
        Reader::routing(self)
    }

    fn harness_wires(&self, _: &Project, h: &Harness) -> Arc<Vec<HarnessWire>> {
        let prj = self.project(&[self.pages_area(), Area::Rest, Area::Connections, Area::Wiring]);
        self.analysis().harness_wires(prj, h)
    }

    fn harness_topology(&self, _: &Project, h: &Harness) -> Arc<Topology> {
        let prj = self.project(&[self.pages_area(), Area::Rest, Area::Connections, Area::Wiring]);
        if h.nodes.is_empty() {
            self.project(&[Area::Routing]);
        }
        self.analysis().harness_topology(prj, h)
    }
}

#[cfg(test)]
mod tests;
