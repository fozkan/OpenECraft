//! Panel wiring, duct fill, field plan, wire ends and revision changes as queries of the
//! engine (`openecraft-query`, roadmap 2.4 PR B3, `docs/architecture/queries.md`), over
//! the connections ([`NetQueries`](crate::netlist::NetQueries)) and the layout.
//!
//! Inputs: the connections, the project without pages, enclosures and what only one query
//! or none reads (`rest`), the parts of the device table (`devices`), the terminal strips
//! (`strips`), the symbols of each page without their geometry (`symbols`) and each
//! enclosure (`enclosure`). On them:
//!
//! - `stub(enclosure)`: what the other queries need of an enclosure they do not wire
//!   (size, bay, plinth, which devices stand in it); moving an item leaves it equal.
//! - `rows_at(enclosure)`: the parts and the strips of the devices that stand in it, so that an
//!   edit of a device wires and weighs its enclosures only; `single_rows`: those of the devices
//!   placed part by part, which the symbols select from.
//! - `placed`: the enclosures of both ends of every connection; `lineups`: the enclosures
//!   standing side by side.
//! - `wiring_of(k)`: the wires of the connections whose first end stands in line-up `k`
//!   (the last one: those with an end that is not placed), the unit the code allows: wires
//!   cross enclosures through the passages of a line-up only. It reads the enclosures of
//!   the line-up and those the wires reach, so a move in another line-up does not run it.
//!   `rerouted(k)` is its second pass, only run while a duct is overfull anywhere.
//! - `rules_of(k)`: the routing rules for the wires of line-up `k`, so that a rule wires its
//!   line-up only.
//! - `wiring`: the line-ups joined in the order of the connections ([`virtual_wiring`]).
//! - `field_jobs`: the cables of the plant with their ends; `field_split`: the parts of the
//!   route network that hang together, with their cables; `field_part(node)`: one of them,
//!   by its smallest node; `field_routes(node)`: the routes and the fill in it. An edit of a
//!   part lays the cables of that part only.
//! - `field_plan`: those parts joined, with the problems ([`field::plan`]).
//! - `ends`, `pending(revision)`: [`Ends::new`] and [`revision::pending_since`]. `field_plan`
//!   and `pending` read nothing else without a field network or
//!   a released revision.
//! - `duct_fill(enclosure)`: the fill of the ducts of one enclosure from the wires and
//!   cables running through them ([`PanelQueries::duct_fill`]).
//! - `enclosure_weight(enclosure)`: [`panel::enclosure_weight`] of one enclosure from it,
//!   its devices (`rows_at`), the parts of `rest`, the symbols (terminal strips) and the stubs
//!   of the other enclosures; a part swapped in a device of it runs it again.
//!
//! The legacy functions stay beside them as the oracle of the equality tests.

use crate::changes::ChangeSet;
use crate::field::routes::{self, Job, Laid, Part, Split};
use crate::field::{self, Field, Place, Plan};
use crate::model::by_device::ByDevice;
use crate::model::panel::{Enclosure, ItemKind, PanelItem};
use crate::model::{DeviceData, Page, Project, StripData, SymbolInst};
use crate::netlist::Connection;
use crate::panel::{self, DuctContent, DuctFill, DuctRuns, OpenWire, RoutedWire, Weight, WireRules, Wired};
use crate::production::Ends;
use crate::revision::{PageChanges, Revision};
use crate::routing3d::RouteRule;
use openecraft_query::{Db, Durability, Error, Query, KEEP_TURNS};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The enclosures of both ends of a connection.
type Placed = Vec<(Option<usize>, Option<usize>)>;
/// The host project of a line-up with the indices and the connections of its wires.
type Host = Option<(Project, Vec<usize>, Vec<Connection>)>;
/// The input of the connections: the `Arc` of the analysis.
type Conns = Arc<Vec<Connection>>;
/// The rows of some devices: their parts and their terminal strips.
type Rows = (ByDevice<DeviceData>, ByDevice<StripData>);

const STUB: Query<u64, Enclosure> = Query { name: "enclosure_stub", run: stub };
const ROWS_AT: Query<u64, Rows> = Query { name: "rows_at", run: rows_at };
const SINGLE_ROWS: Query<(), Rows> = Query { name: "single_rows", run: single_rows };
const PLACED: Query<(), Placed> = Query { name: "placed", run: placed };
const LINEUPS: Query<(), Vec<Vec<usize>>> = Query { name: "lineups", run: lineups };
const RULES_OF: Query<u64, Vec<RouteRule>> = Query { name: "rules_of", run: rules_of };
const WIRING_OF: Query<u64, Raw> = Query { name: "wiring_of", run: wiring_of };
const REROUTED: Query<u64, Vec<RoutedWire>> = Query { name: "rerouted", run: rerouted };
const WIRING: Query<(), (Vec<RoutedWire>, Vec<OpenWire>)> = Query { name: "wiring", run: wiring };
const ENDS: Query<(), Ends> = Query { name: "ends", run: ends };
const FIELD_TAGS: Query<(), Vec<String>> = Query { name: "field_tags", run: field_tags };
const FIELD_JOBS: Query<(), Vec<Job>> = Query { name: "field_jobs", run: field_jobs };
const FIELD_SPLIT: Query<(), Split> = Query { name: "field_split", run: field_split };
/// Keyed by the smallest node ID of the part.
const FIELD_PART: Query<u64, Arc<Part>> = Query { name: "field_part", run: field_part };
const FIELD_ROUTES: Query<u64, Laid> = Query { name: "field_routes", run: field_routes };
const FIELD: Query<(), Plan> = Query { name: "field_plan", run: field_plan };
/// Keyed by the index of the revision.
const PENDING: Query<u64, Vec<PageChanges>> = Query { name: "pending", run: pending };
const DUCT_FILL: Query<u64, Vec<DuctFill>> = Query { name: "duct_fill", run: duct_fill };
const WEIGHT: Query<u64, Weight> = Query { name: "enclosure_weight", run: weight };

/// The first pass of the wiring of one line-up and whether a duct is overfull in it.
#[derive(Clone, Debug, PartialEq)]
struct Raw {
    wired: Wired,
    overfull: bool,
}

/// The input of an enclosure.
type Held = Arc<Enclosure>;

/// The project without what the queries read through inputs of their own.
fn bare(prj: &Project) -> Project {
    let mut rest = crate::netlist::queries::rest(prj);
    rest.layout.enclosures.clear();
    rest.layout.route_rules.clear();
    rest.strips = ByDevice::new();
    rest.field = Default::default();
    rest
}

fn count(db: &Db, name: &'static str) -> Result<usize, Error> {
    Ok(*db.input::<(), usize>(name, &())?)
}

/// The project as a query reads it: the pages of `pages` with their symbols (the others
/// empty), the enclosures of `real` as they are and the others as their stubs (`None`: no
/// enclosure at all). No device has a row: a query that reads one adds it ([`add_rows`]).
fn project(db: &Db, pages: &BTreeSet<usize>, real: Option<&dyn Fn(usize) -> bool>) -> Result<Project, Error> {
    let mut prj = Project::clone(&*db.input::<(), Project>("rest", &())?);
    let empty = Arc::new(Page::default());
    let page = |i: usize| if pages.contains(&i) { Ok(Arc::clone(&*db.input::<u64, Arc<Page>>("symbols", &(i as u64))?)) } else { Ok(empty.clone()) };
    prj.pages = (0..count(db, "pages")?).map(page).collect::<Result<_, Error>>()?;
    if let Some(real) = real {
        for ei in 0..count(db, "enclosures")? {
            prj.layout.enclosures.push(if real(ei) { Enclosure::clone(&**db.input::<u64, Held>("enclosure", &(ei as u64))?) } else { (*db.get(&STUB, ei as u64)?).clone() });
        }
    }
    Ok(prj)
}

fn add_rows(prj: &mut Project, rows: &Rows) {
    prj.devices.extend(rows.0.iter().map(|(tag, row)| (tag.clone(), row.clone())));
    prj.strips.extend(rows.1.iter().map(|(tag, row)| (tag.clone(), row.clone())));
}

/// The rows of the devices `tags`.
fn rows_of<'a>(db: &Db, tags: impl Iterator<Item = &'a str>) -> Result<Rows, Error> {
    let (devices, strips) = (db.input::<(), ByDevice<DeviceData>>("devices", &())?, db.input::<(), ByDevice<StripData>>("strips", &())?);
    let mut out = Rows::default();
    for tag in tags {
        out.0.extend(devices.get_key_value(tag).map(|(tag, row)| (tag.clone(), row.clone())));
        out.1.extend(strips.get_key_value(tag).map(|(tag, row)| (tag.clone(), row.clone())));
    }
    Ok(out)
}

fn rows_at(db: &Db, ei: u64) -> Result<Rows, Error> {
    let e = db.get(&STUB, ei)?;
    rows_of(db, e.items.iter().map(|i| i.tag.as_str()))
}

fn single_rows(db: &Db, (): ()) -> Result<Rows, Error> {
    let stubs = (0..count(db, "enclosures")?).map(|ei| db.get(&STUB, ei as u64)).collect::<Result<Vec<_>, _>>()?;
    rows_of(db, stubs.iter().flat_map(|e| &e.items).filter(|i| i.single_part).map(|i| i.tag.as_str()))
}

/// The rows of every device, for a query that reads those of any.
fn all_rows(db: &Db, prj: &mut Project) -> Result<(), Error> {
    prj.devices = ByDevice::clone(&*db.input("devices", &())?);
    prj.strips = ByDevice::clone(&*db.input("strips", &())?);
    Ok(())
}

fn stub(db: &Db, ei: u64) -> Result<Enclosure, Error> {
    let e = db.input::<u64, Held>("enclosure", &ei)?;
    let items = e.items.iter().filter(|i| i.kind == ItemKind::Device).map(|i| PanelItem { id: i.id, kind: i.kind, tag: i.tag.clone(), terminal: i.terminal.clone(), part: i.part.clone(), single_part: i.single_part, ..Default::default() }).collect();
    Ok(Enclosure { id: e.id, bayed_to: e.bayed_to, width: e.width, height: e.height, build: e.build.clone(), items, ..Default::default() })
}

fn pages_of(conns: &[Connection]) -> BTreeSet<usize> {
    conns.iter().flat_map(|c| [c.a.page, c.b.page]).collect()
}

fn placed(db: &Db, (): ()) -> Result<Placed, Error> {
    let conns = db.input::<(), Conns>("conns", &())?;
    let mut prj = project(db, &pages_of(&conns), Some(&|_| false))?;
    // Where a symbol is placed depends on its parts for a device placed part by part only (`panel::locate_symbol`).
    add_rows(&mut prj, &*db.get(&SINGLE_ROWS, ())?);
    let at = |p: crate::netlist::PinRef| panel::locate_symbol(&prj, &prj.pages[p.page].symbols[p.sym]).map(|(ei, _)| ei);
    Ok(conns.iter().map(|c| (at(c.a), at(c.b))).collect())
}

fn lineups(db: &Db, (): ()) -> Result<Vec<Vec<usize>>, Error> {
    let mut layout = crate::model::Layout::default();
    for ei in 0..count(db, "enclosures")? {
        layout.enclosures.push((*db.get(&STUB, ei as u64)?).clone());
    }
    Ok(panel::lineups(&layout))
}

/// The line-up a connection belongs to: where its first end stands; the one past the
/// last for a connection whose first end is not placed.
fn group(lineups: &[Vec<usize>], first: Option<usize>) -> usize {
    first.and_then(|e| lineups.iter().position(|l| l.contains(&e))).unwrap_or(lineups.len())
}

/// The connections of line-up `k`, by their indices.
fn conns_of(db: &Db, k: usize) -> Result<Vec<usize>, Error> {
    let (lineups, placed) = (db.get(&LINEUPS, ())?, db.get(&PLACED, ())?);
    Ok((0..placed.len()).filter(|&n| group(&lineups, placed[n].0) == k).collect())
}

fn rules_of(db: &Db, k: u64) -> Result<Vec<RouteRule>, Error> {
    let rules = db.input::<(), Vec<RouteRule>>("route_rules", &())?;
    if rules.is_empty() {
        return Ok(Vec::new());
    }
    let conns = db.input::<(), Conns>("conns", &())?;
    let sub: Vec<Connection> = conns_of(db, k as usize)?.into_iter().map(|n| conns[n].clone()).collect();
    let prj = project(db, &pages_of(&sub), None)?;
    let end = |p| crate::netlist::pin_designation(&prj, p);
    let wires: Vec<(String, String)> = sub.iter().map(|c| (end(c.a), end(c.b))).collect();
    let layout = crate::model::Layout { route_rules: (*rules).clone(), ..Default::default() };
    let by = WireRules::new(&layout);
    let applies = |n: usize| sub.iter().zip(&wires).any(|(c, (a, b))| by.applies(n, a, b, &c.potential, || panel::network::class_of_net(&prj, &c.net)));
    Ok((0..rules.len()).filter(|&n| applies(n) || rules[n].lays()).map(|n| rules[n].clone()).collect())
}

/// The project as the wiring of line-up `k` reads it and the connections of the line-up
/// (their indices); none without connections.
fn lineup_host(db: &Db, k: u64) -> Result<Host, Error> {
    let (lineups, placed) = (db.get(&LINEUPS, ())?, db.get(&PLACED, ())?);
    let conns = db.input::<(), Conns>("conns", &())?;
    let rules = db.get(&RULES_OF, k)?;
    let k = k as usize;
    let at = conns_of(db, k)?;
    if at.is_empty() {
        return Ok(None);
    }
    let sub: Vec<Connection> = at.iter().map(|&n| conns[n].clone()).collect();
    let mut real: BTreeSet<usize> = lineups.get(k).into_iter().flatten().copied().collect();
    // The unplaced group wires nothing: its result does not depend on the enclosures.
    if k < lineups.len() {
        real.extend(at.iter().flat_map(|&n| [placed[n].0, placed[n].1]).flatten());
    }
    let mut prj = project(db, &pages_of(&sub), Some(&|ei| real.contains(&ei)))?;
    // Both ends of a wire stand in these enclosures: the rows of other devices place nothing here.
    for ei in &real {
        add_rows(&mut prj, &*db.get(&ROWS_AT, *ei as u64)?);
    }
    prj.layout.route_rules = (*rules).clone();
    Ok(Some((prj, at, sub)))
}

fn wiring_of(db: &Db, k: u64) -> Result<Raw, Error> {
    let Some((prj, at, sub)) = lineup_host(db, k)? else {
        return Ok(Raw { wired: Wired { routed: Vec::new(), ends: Vec::new(), routed_at: Vec::new(), open: Vec::new(), open_at: Vec::new() }, overfull: false });
    };
    let mut wired = panel::wire_connections(&prj, &sub);
    crate::routing3d::manual::follow_doors(&prj, &sub, &mut wired);
    for n in wired.routed_at.iter_mut().chain(&mut wired.open_at) {
        *n = at[*n];
    }
    let overfull = panel::overfull(&prj, &wired.routed);
    if !overfull {
        crate::routing3d::manual::follow_ducts(&prj, &mut wired.routed, &wired.ends);
    }
    Ok(Raw { wired, overfull })
}

fn rerouted(db: &Db, k: u64) -> Result<Vec<RoutedWire>, Error> {
    let raw = db.get(&WIRING_OF, k)?;
    let mut routed = raw.wired.routed.clone();
    if let Some((prj, ..)) = lineup_host(db, k)? {
        panel::reroute(&prj, &mut routed, &raw.wired.ends);
        crate::routing3d::manual::follow_ducts(&prj, &mut routed, &raw.wired.ends);
    }
    Ok(routed)
}

fn wiring(db: &Db, (): ()) -> Result<(Vec<RoutedWire>, Vec<OpenWire>), Error> {
    let groups = db.get(&LINEUPS, ())?.len() + 1;
    let raws = (0..groups as u64).map(|k| db.get(&WIRING_OF, k)).collect::<Result<Vec<_>, _>>()?;
    // A duct overfull anywhere sends every wire through the second pass, as in the legacy build.
    let forced = raws.iter().any(|r| r.overfull);
    let (mut routed, mut open) = (Vec::new(), Vec::new());
    for (k, raw) in raws.iter().enumerate() {
        let lists = if forced && !raw.wired.routed.is_empty() { (*db.get(&REROUTED, k as u64)?).clone() } else { raw.wired.routed.clone() };
        routed.extend(raw.wired.routed_at.iter().copied().zip(lists));
        open.extend(raw.wired.open_at.iter().copied().zip(raw.wired.open.iter().cloned()));
    }
    routed.sort_by_key(|(n, _)| *n);
    open.sort_by_key(|(n, _)| *n);
    Ok((routed.into_iter().map(|(_, w)| w).collect(), open.into_iter().map(|(_, w)| w).collect()))
}

fn ends(db: &Db, (): ()) -> Result<Ends, Error> {
    let conns = db.input::<(), Conns>("conns", &())?;
    let mut prj = project(db, &pages_of(&conns), None)?;
    // The openings are those of the connection points of the parts of the devices (`panel::opening_depths`).
    if panel::has_openings(&prj) {
        all_rows(db, &mut prj)?;
    }
    Ok(Ends::new(&prj, &conns))
}

/// The tags of the places: all the cables read of the field.
fn field_tags(db: &Db, (): ()) -> Result<Vec<String>, Error> {
    Ok(db.input::<(), Field>("field", &())?.places.iter().map(|p| p.tag.clone()).collect())
}

fn field_jobs(db: &Db, (): ()) -> Result<Vec<Job>, Error> {
    let tags = db.get(&FIELD_TAGS, ())?;
    if tags.is_empty() {
        return Ok(Vec::new());
    }
    let conns = db.input::<(), Conns>("conns", &())?;
    // Where the ends are placed depends on the layout alone (`field::place_of`): no device row is read.
    let mut prj = project(db, &pages_of(&conns), Some(&|_| true))?;
    prj.field.places = tags.iter().map(|t| Place { tag: t.clone(), ..Default::default() }).collect();
    Ok(routes::jobs(&prj, &conns))
}

fn field_split(db: &Db, (): ()) -> Result<Split, Error> {
    let (f, jobs) = (db.input::<(), Field>("field", &())?, db.get(&FIELD_JOBS, ())?);
    Ok(routes::split(&f, &jobs))
}

fn field_part(db: &Db, key: u64) -> Result<Arc<Part>, Error> {
    Ok(db.get(&FIELD_SPLIT, ())?.parts.get(&key).cloned().unwrap_or_default())
}

fn field_routes(db: &Db, key: u64) -> Result<Laid, Error> {
    let part = db.get(&FIELD_PART, key)?;
    Ok(routes::lay(&part))
}

fn field_plan(db: &Db, (): ()) -> Result<Plan, Error> {
    let f = db.input::<(), Field>("field", &())?;
    // Without a network the plan reads nothing else.
    if f.is_empty() {
        return Ok(field::plan(&Project { field: (*f).clone(), ..Default::default() }, &[]));
    }
    let (jobs, split) = (db.get(&FIELD_JOBS, ())?, db.get(&FIELD_SPLIT, ())?);
    let laid = split.parts.keys().map(|key| Ok((*key, db.get(&FIELD_ROUTES, *key)?))).collect::<Result<BTreeMap<_, _>, Error>>()?;
    // The problems read no page.
    let mut prj = project(db, &BTreeSet::new(), Some(&|_| true))?;
    prj.field = (*f).clone();
    Ok(field::joined(&prj, &jobs, &split, &laid))
}

fn pending(db: &Db, i: u64) -> Result<Vec<PageChanges>, Error> {
    let revisions = db.input::<(), Vec<Revision>>("revisions", &())?;
    if revisions.get(i as usize).is_none() {
        return Ok(Vec::new());
    }
    let mut prj = Project::clone(&*db.input::<(), Project>("rest", &())?);
    prj.revisions = (*revisions).clone();
    prj.pages = (0..count(db, "pages")?).map(|i| Ok(Arc::clone(&*db.input::<u64, Arc<Page>>("page", &(i as u64))?))).collect::<Result<_, Error>>()?;
    // The cores the wires show are read from the connections, only where a row of a cable carries one.
    let carried = prj.cables.iter().flat_map(|c| &c.core_rows).any(|r| r.connection.is_some());
    if !carried {
        return Ok(crate::revision::pending_since(&prj, i as usize));
    }
    let conns = db.input::<(), Conns>("conns", &())?;
    Ok(crate::revision::pending_with(&prj, i as usize, Some(conns.as_slice())))
}

fn duct_fill(db: &Db, ei: u64) -> Result<Vec<DuctFill>, Error> {
    let ducts = db.input::<u64, Vec<PanelItem>>("ducts", &ei)?;
    let runs = db.input::<u64, Vec<DuctRuns>>("duct_runs", &ei)?;
    Ok(panel::duct_fill_of(ei as usize, &ducts, &runs))
}

fn weight(db: &Db, ei: u64) -> Result<Weight, Error> {
    // The symbols tell terminal strips and their terminals; the other enclosures their placed terminals.
    let pages = (0..count(db, "pages")?).collect();
    let mut prj = project(db, &pages, Some(&|e| e == ei as usize))?;
    add_rows(&mut prj, &*db.get(&ROWS_AT, ei)?);
    Ok(panel::enclosure_weight(&prj, &prj.layout.enclosures[ei as usize]))
}

/// The wiring, ends, field plan, revision changes, duct fill and enclosure weights of a
/// project, brought up to date by what changed since the last call of [`PanelQueries::sync`].
#[derive(Default, Clone)]
pub struct PanelQueries {
    db: Db,
    conns: Conns,
    enclosures: Vec<Held>,
    pages: Vec<Arc<Page>>,
    /// The numbers of pages and enclosures of the last sync; none before it.
    shape: Option<(usize, usize)>,
    /// Pages and enclosures the last sync read again or compared.
    compared: usize,
}

impl PanelQueries {
    /// Takes the project and its connections as the inputs of the queries; only what
    /// differs from the last call changes an input.
    pub fn sync(&mut self, prj: &Project, conns: &[Connection]) {
        self.sync_changed(prj, &Arc::new(conns.to_vec()), None);
    }

    /// Like [`PanelQueries::sync`] for a project that differs from the last one synced by
    /// `changes` only: a page or enclosure they do not name is not read again, the project
    /// beyond them only when they name more than pages. `None`: compare everything.
    pub fn sync_changed(&mut self, prj: &Project, conns: &Conns, changes: Option<&ChangeSet>) {
        let low = Durability::Low;
        // The parts of the field plan that are gone, and what only a closed pane asked for.
        self.db.turn(KEEP_TURNS);
        self.compared = 0;
        let beyond = changes.is_none_or(ChangeSet::beyond_pages);
        // A removed page or enclosure (their inputs go by position) takes its inputs and the results read from them along.
        let shape = (prj.pages.len(), prj.layout.enclosures.len());
        let held = self.shape.unwrap_or_default();
        let gone = |now: usize, held: usize| (now as u64..held as u64).collect::<Vec<u64>>();
        self.db.remove_inputs("symbols", &gone(shape.0, held.0));
        for name in ["enclosure", "ducts", "duct_runs"] {
            self.db.remove_inputs(name, &gone(shape.1, held.1));
        }
        // A database that holds nothing yet takes everything.
        let known = changes.filter(|_| self.shape == Some(shape));
        self.shape = Some(shape);
        if !Arc::ptr_eq(&self.conns, conns) {
            self.conns = conns.clone();
            self.db.set_input("conns", &(), conns.clone(), low);
        }
        if beyond {
            // The parts are all these queries read of a device (`panel::device_points`, `strips::device_parts`).
            let parts = |(tag, row): (&String, &DeviceData)| (tag.clone(), DeviceData { parts: row.parts.clone(), ..Default::default() });
            self.db.set_input("devices", &(), prj.devices.iter().map(parts).collect::<ByDevice<_>>(), low);
        }
        if changes.is_none_or(ChangeSet::beyond_devices) {
            self.db.set_input("strips", &(), prj.strips.clone(), low);
            self.db.set_input("rest", &(), bare(prj), low);
            self.db.set_input("route_rules", &(), prj.layout.route_rules.clone(), low);
            self.db.set_input("field", &(), prj.field.clone(), low);
            self.db.set_input("revisions", &(), prj.revisions.clone(), low);
        }
        self.db.set_input("pages", &(), prj.pages.len(), low);
        for (i, p) in prj.pages.iter().enumerate() {
            if known.is_some_and(|c| !c.page_may_differ(p.id)) {
                continue;
            }
            self.compared += 1;
            let symbols: Vec<SymbolInst> = p
                .symbols
                .iter()
                .map(|s| {
                    let mut s = s.clone();
                    (s.pos, s.rot, s.mirror, s.size, s.label_place, s.xref_place) = (Default::default(), 0, false, None, None, None);
                    s
                })
                .collect();
            // With what tells whether its terminals count (`Project::analysed`).
            let mut page = Page::default();
            (page.kind, page.type_key, page.symbols) = (p.kind, p.type_key.clone(), symbols);
            self.db.set_input("symbols", &(i as u64), Arc::new(page), low);
        }
        // The pages the revision changes are compared on matter with a revision to mark them since only.
        if crate::revision::marked_index(prj).is_some() {
            for (i, p) in prj.pages.as_arcs().iter().enumerate() {
                if self.pages.get(i).is_some() && known.is_some_and(|c| !c.page_may_differ(p.id)) {
                    continue;
                }
                if self.pages.get(i).is_none_or(|have| !Arc::ptr_eq(have, p) && have != p) {
                    match self.pages.get_mut(i) {
                        Some(have) => *have = p.clone(),
                        None => self.pages.push(p.clone()),
                    }
                    self.db.set_input("page", &(i as u64), p.clone(), low);
                }
            }
        } else {
            // Held copies would go stale unseen: the next release reads every page.
            self.drop_pages(0);
        }
        self.drop_pages(prj.pages.len());
        let enclosures = &prj.layout.enclosures;
        self.enclosures.truncate(enclosures.len());
        self.db.set_input("enclosures", &(), enclosures.len(), low);
        for (ei, e) in enclosures.iter().enumerate() {
            if known.is_some_and(|c| !c.enclosure_may_differ(e.id)) {
                continue;
            }
            self.compared += 1;
            if self.enclosures.get(ei).is_none_or(|have| **have != *e) {
                let new = Arc::new(e.clone());
                match self.enclosures.get_mut(ei) {
                    Some(have) => *have = new.clone(),
                    None => self.enclosures.push(new.clone()),
                }
                self.db.set_input("enclosure", &(ei as u64), new, low);
            }
        }
    }

    /// Drops the pages from position `from` on with what the changes since a revision read of them.
    fn drop_pages(&mut self, from: usize) {
        self.db.remove_inputs("page", &(from as u64..self.pages.len() as u64).collect::<Vec<_>>());
        self.pages.truncate(from);
    }

    /// The inputs and the results the database holds.
    pub fn entries(&self) -> (usize, usize) {
        (self.db.inputs(), self.db.memos())
    }

    /// Pages and enclosures the last [`PanelQueries::sync`] read again or compared.
    pub fn compared(&self) -> usize {
        self.compared
    }

    /// How often the query of this name ran since the first sync.
    pub fn recomputed(&self, name: &str) -> usize {
        self.db.recomputed(name)
    }

    /// [`panel::virtual_wiring`] of the project last synced (`prj` and `conns`: the
    /// legacy function takes over if a query fails).
    pub fn wiring(&self, prj: &Project, conns: &[Connection]) -> (Vec<RoutedWire>, Vec<OpenWire>) {
        match self.db.get(&WIRING, ()) {
            Ok(w) => (*w).clone(),
            Err(_) => crate::routing3d::manual::wiring(prj, conns),
        }
    }

    /// [`Ends::new`] of the project last synced.
    pub fn ends(&self, prj: &Project, conns: &[Connection]) -> Ends {
        match self.db.get(&ENDS, ()) {
            Ok(e) => (*e).clone(),
            Err(_) => Ends::new(prj, conns),
        }
    }

    /// [`field::plan`] of the project last synced.
    pub fn field(&self, prj: &Project, conns: &[Connection]) -> Plan {
        match self.db.get(&FIELD, ()) {
            Ok(p) => (*p).clone(),
            Err(_) => field::plan(prj, conns),
        }
    }

    /// [`crate::revision::pending`] of the project last synced.
    pub fn changes(&self, prj: &Project) -> Vec<PageChanges> {
        crate::revision::marked_index(prj).map(|i| self.changes_since(prj, i)).unwrap_or_default()
    }

    /// [`crate::revision::pending_since`] revision `i` of the project last synced.
    pub fn changes_since(&self, prj: &Project, i: usize) -> Vec<PageChanges> {
        match self.db.get(&PENDING, i as u64) {
            Ok(c) => (*c).clone(),
            Err(_) => crate::revision::pending_since(prj, i),
        }
    }

    /// [`panel::enclosure_weight`] of every enclosure of the project last synced, by index.
    pub fn weights(&self, prj: &Project) -> Vec<Weight> {
        let all = &prj.layout.enclosures;
        (0..all.len()).map(|ei| self.db.get(&WEIGHT, ei as u64).map(|w| (*w).clone()).unwrap_or_else(|_| panel::enclosure_weight(prj, &all[ei]))).collect()
    }

    /// [`panel::duct_fill`] of the project last synced for these wires and these cables
    /// and tubes (what the 3D routing made of them): the ducts of an enclosure are
    /// worked out again only when what runs through them or they themselves changed.
    pub fn duct_fill(&mut self, prj: &Project, wiring: &[RoutedWire], contents: &[DuctContent]) -> Vec<DuctFill> {
        let runs = panel::duct_runs(wiring, contents);
        for (ei, e) in prj.layout.enclosures.iter().enumerate() {
            let ducts: Vec<PanelItem> = e.items.iter().filter(|i| i.kind == ItemKind::Duct).cloned().collect();
            self.db.set_input("ducts", &(ei as u64), ducts, Durability::Low);
            self.db.set_input("duct_runs", &(ei as u64), runs.get(&ei).cloned().unwrap_or_default(), Durability::Low);
        }
        let mut out = Vec::new();
        for ei in 0..prj.layout.enclosures.len() {
            match self.db.get(&DUCT_FILL, ei as u64) {
                Ok(f) => out.extend(f.iter().cloned()),
                Err(_) => return panel::duct_fill(prj, wiring, contents),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;
