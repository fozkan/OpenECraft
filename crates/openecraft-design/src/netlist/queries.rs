//! The netlists and the point-to-point connections as queries of the engine
//! (`openecraft-query`, roadmap 2.4, `docs/architecture/queries.md`).
//!
//! Inputs are the pages (by key), the list of them, the symbol library, the jumpers of the
//! terminal strips, the coupled plugs, the rows of the device table (by the id of the device) with
//! the list of their ids and the rest of the project ([`rest`] without what only the panel layout reads).
//! On them:
//!
//! - `page_scan(page, bridge)`: what [`PageScan::new`] finds on one schematic page; reads the
//!   page, the symbol library and, for a page with terminals on the block of another, the
//!   bottom terminals of those blocks (`block_bases` of the page, [`BlockBases`]) only.
//! - `netlist(bridge)`: the scans joined ([`Netlist::assemble`]). A page edit that leaves its
//!   scan equal (a symbol moved without touching anything) recomputes the scan and the
//!   netlist, and stops there when the netlist is equal too.
//! - `page_connections(page)`: the page as the connections read it, the placement of the
//!   symbols none of which connects to anything set aside, so that moving one does not
//!   change it.
//! - `device_reads`: what [`connections`] reads of the device table, the parts of each device the panel
//!   layout places part by part (the part a placed symbol selects places it); an edit of another device
//!   or one that leaves them equal (its description, its values) stops there.
//! - `conn_project`: the project the connections read, those pages and the rest, without the device table: they
//!   read it for the places below only, so that no edit of a device row, a new or deleted one among them, reaches it.
//! - `places` and `owner_places(page)`: where the panel layout has the devices of the connection points
//!   ([`place_of`], the one read of the parts of a device), all of them and those of the nets a page owns.
//! - `scan_paths`, `assigned`, `joints`: the drawn routes, the connections assigned to a harness and the terminals
//!   joined without a wire (the jumpers of the strips, [`crate::strips::Joints`]), read by every net.
//! - `net_owners`: the nets of each page that owns some, the first page a net runs over ([`owner`]).
//! - `page_conns(page)`: [`net_connections`] of the nets the page owns, by the index of the net; reads the
//!   places of their connection points only, so that a parts edit computes again the pages owning a net whose
//!   device moved in the panel layout and no other.
//! - `connections`: those of every page in the order of the nets, then the pre-planned ones ([`planned`]);
//!   the cable and core of each from the core row that carries it ([`by_core_rows`]), as [`connections`] does.
//!
//! [`Netlist::build`] (every page scanned, nothing kept) stays beside it as the oracle of
//! the equality tests and the answer when a query is cancelled.

use super::*;
use crate::changes::ChangeSet;
use crate::model::by_device::{is_pending, ByDevice};
use crate::model::DeviceData;
use std::collections::{BTreeMap, BTreeSet};
use openecraft_query::{Db, Durability, Error, Key, Query};
use std::collections::HashMap;

/// The project of a page scan: the symbol library is all it reads besides the page.
struct Host(Project);

impl PartialEq for Host {
    fn eq(&self, other: &Self) -> bool {
        self.0.symbols == other.0.symbols
    }
}

const HOST: Query<(), Host> = Query { name: "scan_host", run: host };
const SCAN: Query<(u64, u64), PageScan> = Query { name: "page_scan", run: page_scan };
const NETLIST: Query<u64, Netlist> = Query { name: "netlist", run: netlist };
const PAGE_CONNECTIONS: Query<(u64, u64), Page> = Query { name: "page_connections", run: page_connections };
const DEVICE_READS: Query<(), ByDevice<DeviceData>> = Query { name: "device_reads", run: device_reads };
const CONN_PROJECT: Query<(), Project> = Query { name: "conn_project", run: conn_project };
const PLACES: Query<(), Vec<Vec<Place>>> = Query { name: "places", run: places };
const OWNER_PLACES: Query<u64, HashMap<(usize, usize), Place>> = Query { name: "owner_places", run: owner_places };
const PATHS: Query<(), paths::Paths> = Query { name: "scan_paths", run: scan_paths };
const ASSIGNED: Query<(), HashMap<ConnectionKey, String>> = Query { name: "assigned", run: assigned };
const JOINTS: Query<(), crate::strips::Joints> = Query { name: "joints", run: joints };
const OWNERS: Query<(), BTreeMap<u64, Vec<usize>>> = Query { name: "net_owners", run: net_owners };
const PAGE_CONNS: Query<u64, Vec<(usize, Vec<Connection>)>> = Query { name: "page_conns", run: page_conns };
const CONNECTIONS: Query<(), Vec<Connection>> = Query { name: "connections", run: connections_query };

/// What the connections and the panel layout can read of a project beside its pages and its device table: not what only
/// presents or administers it, the names of the devices, the property values of the project and its devices, or the
/// length and description of a cable, so that an edit of those is no change of it.
pub fn rest(prj: &Project) -> Project {
    let mut r = prj.without_pages();
    r.devices = ByDevice::new();
    // Object 0 is the project.
    r.property_rows.remove_where(|object| object == 0 || prj.names.row(object).is_some());
    r.names = Default::default();
    r.info = Default::default();
    r.sections.clear();
    r.scripts.clear();
    r.numbering_schemes.clear();
    r.forms = Default::default();
    r.report_blocks.clear();
    r.revisions.clear();
    r.review = Default::default();
    r.workflow = Default::default();
    r.template = Default::default();
    r.page_templates.clear();
    r.layers.clear();
    r.default_layers = Default::default();
    r.plot_table = None;
    r.subprojects = Default::default();
    r.import_sources.clear();
    r.check_settings = Default::default();
    r.revision_marking = Default::default();
    r.numbering = Default::default();
    r.wire_colors = false;
    r.next_id = 0;
    for c in &mut r.cables {
        c.length = 0.0;
        c.description.clear();
    }
    r
}

/// The pages in project order: (key, schematic).
type Pages = Vec<(u64, bool)>;
type Jumpers = Vec<(String, Vec<String>)>;
type Rails = Vec<Vec<(String, String)>>;
type Mates = Vec<(String, String)>;

fn host(db: &Db, (): ()) -> Result<Host, Error> {
    let symbols = db.input::<(), crate::model::symlib::SymbolList>("symbols", &())?;
    Ok(Host(Project { symbols: (*symbols).clone(), ..Project::default() }))
}

#[allow(clippy::redundant_allocation)] // the input is an Arc kept beside the database too
fn page(db: &Db, key: u64) -> Result<Arc<Arc<Page>>, Error> {
    db.input("page", &key)
}

fn page_scan(db: &Db, (key, bridge): (u64, u64)) -> Result<PageScan, Error> {
    let page = page(db, key)?;
    let host = db.get(&HOST, ())?;
    // Only a page with terminals on the block of another reads their bottom terminals.
    let bases: Arc<BlockBases> = if page.symbols.iter().any(on_block) { db.input("block_bases", &key)? } else { Arc::default() };
    Ok(PageScan::new(&host.0, &page, bridge == 1, &bases))
}

fn netlist(db: &Db, bridge: u64) -> Result<Netlist, Error> {
    let pages = db.input::<(), Pages>("pages", &())?;
    let mut scans = Vec::new();
    let mut held: Vec<Option<Arc<Arc<Page>>>> = vec![None; pages.len()];
    for (pi, &(key, schematic)) in pages.iter().enumerate() {
        if schematic {
            scans.push((pi, db.get(&SCAN, (key, bridge))?));
            held[pi] = Some(page(db, key)?);
        }
    }
    let jumpers = if bridge == 1 { (*db.input::<(), Jumpers>("jumpers", &())?).clone() } else { Vec::new() };
    let rails = if bridge == 1 { (*db.input::<(), Rails>("rails", &())?).clone() } else { Vec::new() };
    let mates = if bridge == 1 { (*db.input::<(), Mates>("plug_mates", &())?).clone() } else { Vec::new() };
    Ok(Netlist::assemble(bridge == 1, &scans, &|pi| &***held[pi].as_ref().expect("page of a scan"), &jumpers, &rails, &mates))
}

/// Symbols whose pins touch nothing and are alone on their nets in both netlists.
fn inert(scan: &PageScan, nl: &Netlist, pi: usize) -> std::collections::HashSet<u64> {
    let mut pins: HashMap<u64, (usize, bool)> = HashMap::new();
    for &(si, id, pin, ..) in &scan.pins {
        // The net's one pin must be this very instance: ids may repeat across pages.
        let alone = nl.pin_net.get(&(id, pin)).is_some_and(|&n| nl.nets[n].pins == [PinRef { page: pi, sym: si, pin }] && nl.nets[n].wires.is_empty() && nl.nets[n].view_pins.is_empty());
        let e = pins.entry(id).or_insert((0, true));
        e.0 += 1;
        e.1 &= alone;
    }
    // A symbol with other connection points (internal, junction, on a view) is not set aside.
    for &(id, ..) in &scan.connection_points {
        if let Some(e) = pins.get_mut(&id) {
            e.0 = e.0.wrapping_sub(1);
        }
    }
    pins.into_iter().filter(|(_, (left, alone))| *left == 0 && *alone).map(|(id, _)| id).collect()
}

fn page_connections(db: &Db, (key, schematic): (u64, u64)) -> Result<Page, Error> {
    let held = page(db, key)?;
    let mut page = Page::clone(&held);
    if schematic == 1 {
        let pages = db.input::<(), Pages>("pages", &())?;
        let pi = pages.iter().position(|&(k, _)| k == key).expect("page of the list");
        let (nl, open) = (db.get(&NETLIST, 1)?, db.get(&NETLIST, 0)?);
        let (scan, scan_open) = (db.get(&SCAN, (key, 1))?, db.get(&SCAN, (key, 0))?);
        let (bridged, apart) = (inert(&scan, &nl, pi), inert(&scan_open, &open, pi));
        for s in page.symbols.iter_mut().filter(|s| bridged.contains(&s.id) && apart.contains(&s.id)) {
            (s.pos, s.rot, s.mirror, s.size) = (crate::geom::p(0.0, 0.0), 0, false, None);
        }
    }
    Ok(page)
}

/// The device table as [`connections`] reads it: the parts of each device placed part by part, through
/// [`crate::model::SymbolInst::selected_part_number`] (`panel::locate_symbol`); nothing else of a row, no other row.
fn device_reads(db: &Db, (): ()) -> Result<ByDevice<DeviceData>, Error> {
    let (ids, rest) = (db.input::<(), BTreeSet<u64>>("device_ids", &())?, db.input::<(), Project>("rest", &())?);
    let single: HashSet<&str> = rest.layout.enclosures.iter().flat_map(|e| &e.items).filter(|i| i.single_part).map(|i| i.tag.as_str()).collect();
    let mut out = ByDevice::new();
    if single.is_empty() {
        return Ok(out);
    }
    for id in ids.iter() {
        let row = db.input::<u64, (String, DeviceData)>("device", id)?;
        if !single.contains(row.0.as_str()) {
            continue;
        }
        out.insert(row.0.clone(), DeviceData { parts: row.1.parts.clone(), ..DeviceData::default() });
    }
    Ok(out)
}

/// The pages and the rest of the project without the device table, which only [`places`] reads.
fn conn_project(db: &Db, (): ()) -> Result<Project, Error> {
    let pages = db.input::<(), Pages>("pages", &())?;
    let mut prj = Project::clone(&*db.input::<(), Project>("rest", &())?);
    prj.pages = pages.iter().map(|&(key, schematic)| if schematic { db.get(&PAGE_CONNECTIONS, (key, 1)) } else { Ok(Arc::clone(&*page(db, key)?)) }).collect::<Result<_, Error>>()?;
    Ok(prj)
}

/// The [`Place`] of every symbol with a device tag, by page and symbol: what the connections read of the parts.
fn places(db: &Db, (): ()) -> Result<Vec<Vec<Place>>, Error> {
    let mut prj = Project::clone(&*db.get(&CONN_PROJECT, ())?);
    prj.devices = ByDevice::clone(&*db.get(&DEVICE_READS, ())?);
    let pos = crate::panel::positions(&prj.layout);
    let tagged = |s: &SymbolInst| prj.symbol(&s.sym).is_some_and(|d| s.func(&d).has_tag());
    Ok(prj.pages.iter().map(|pg| pg.symbols.iter().map(|s| if tagged(s) { place_of(&prj, &pos, s) } else { (usize::MAX, None) }).collect()).collect())
}

/// The places of the connection points of the nets `owner` owns, by page and symbol.
fn owner_places(db: &Db, owner: u64) -> Result<HashMap<(usize, usize), Place>, Error> {
    let owners = db.get(&OWNERS, ())?;
    let Some(nets) = owners.get(&owner) else { return Ok(HashMap::new()) };
    let (open, all) = (db.get(&NETLIST, 0)?, db.get(&PLACES, ())?);
    Ok(nets.iter().flat_map(|&ni| &open.nets[ni].pins).map(|p| ((p.page, p.sym), all[p.page][p.sym])).collect())
}

fn scan_paths(db: &Db, (): ()) -> Result<paths::Paths, Error> {
    Ok(paths::Paths::new(&*db.get(&CONN_PROJECT, ())?, &*db.get(&NETLIST, 0)?))
}

fn assigned(db: &Db, (): ()) -> Result<HashMap<ConnectionKey, String>, Error> {
    Ok(crate::harness::assigned(&*db.input::<(), Project>("rest", &())?))
}

fn joints(db: &Db, (): ()) -> Result<crate::strips::Joints, Error> {
    Ok(crate::strips::Joints::new(&*db.get(&CONN_PROJECT, ())?))
}

/// The page that owns a net: the first page it runs over (0 for a net over none).
fn owner(net: &Net) -> u64 {
    net.pins.iter().map(|p| p.page).chain(net.wires.iter().map(|w| w.0)).min().unwrap_or(0) as u64
}

fn net_owners(db: &Db, (): ()) -> Result<BTreeMap<u64, Vec<usize>>, Error> {
    let open = db.get(&NETLIST, 0)?;
    let mut out: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
    for (ni, net) in open.nets.iter().enumerate().filter(|(_, n)| !n.fluid) {
        out.entry(owner(net)).or_default().push(ni);
    }
    Ok(out)
}

/// The connections of the nets page `owner` owns, by the index of the net (those with none left out).
fn page_conns(db: &Db, owner: u64) -> Result<Vec<(usize, Vec<Connection>)>, Error> {
    // Read by every page, owner or not, so that the database keeps the same results as one that saw this project only.
    let places = db.get(&OWNER_PLACES, owner)?;
    let owners = db.get(&OWNERS, ())?;
    let Some(nets) = owners.get(&owner) else { return Ok(Vec::new()) };
    let (prj, nl, open) = (db.get(&CONN_PROJECT, ())?, db.get(&NETLIST, 1)?, db.get(&NETLIST, 0)?);
    let (paths, assigned, joints) = (db.get(&PATHS, ())?, db.get(&ASSIGNED, ())?, db.get(&JOINTS, ())?);
    let runs: BTreeSet<usize> = nets.iter().flat_map(|&ni| open.nets[ni].wires.iter().map(|w| w.0)).collect();
    let (tees, points) = (junctions::Tees::of_pages(&prj, &runs), crate::model::connection::Index::new(&prj, runs.iter().copied()));
    let place = |p: PinRef| places[&(p.page, p.sym)];
    let cx = Ctx { prj: &prj, nl: &nl, open: &open, assigned: &assigned, tees: &tees, paths: &paths, points: &points, joints: &joints, place: &place, rows: &paths.rows };
    let (mut out, mut passed) = (Vec::new(), HashMap::new());
    for &ni in nets {
        let mut conns = Vec::new();
        net_connections(&cx, &open.nets[ni], &mut passed, &mut conns);
        if !conns.is_empty() {
            out.push((ni, conns));
        }
    }
    Ok(out)
}

fn connections_query(db: &Db, (): ()) -> Result<Vec<Connection>, Error> {
    let pages = db.input::<(), Pages>("pages", &())?;
    let mut held = Vec::with_capacity(pages.len());
    for pi in 0..pages.len() {
        held.push(db.get(&PAGE_CONNS, pi as u64)?);
    }
    let mut nets: Vec<&(usize, Vec<Connection>)> = held.iter().flat_map(|h| h.iter()).collect();
    nets.sort_unstable_by_key(|(ni, _)| *ni);
    let mut out: Vec<Connection> = nets.into_iter().flat_map(|(_, c)| c.iter().cloned()).collect();
    let (prj, nl, joints, assigned) = (db.get(&CONN_PROJECT, ())?, db.get(&NETLIST, 1)?, db.get(&JOINTS, ())?, db.get(&ASSIGNED, ())?);
    out.extend(planned(&prj, &nl, &joints, &assigned, &out));
    by_core_rows(&prj, &mut out);
    Ok(out)
}

/// The scans of a page as [`NetQueries::scans`] gives them: in both netlists, with the bottom
/// terminals they were made with.
#[derive(serde::Serialize, serde::Deserialize)]
struct StoredScan {
    bases: Option<BlockBases>,
    apart: PageScan,
    bridged: PageScan,
}

/// The netlists and connections of a project, brought up to date by what changed since
/// the last call of [`NetQueries::sync`].
#[derive(Default, Clone)]
pub struct NetQueries {
    db: Db,
    pages: HashMap<u64, Arc<Page>>,
    symbols: Option<crate::model::symlib::SymbolList>,
    /// Scans run when the last sync began.
    mark: usize,
    /// Pages the last sync compared with the ones held.
    compared: usize,
    /// The keys of the pages holding a symbol, by its ID: where the bottom terminal of a block is looked up.
    /// Kept while a page has terminals on the block of another (`blocks`), none otherwise.
    holders: Option<HashMap<u64, Vec<u64>>>,
    /// The pages with terminals on the block of another, by key: the IDs of those blocks.
    blocks: HashMap<u64, std::collections::BTreeSet<u64>>,
    /// The keys of the pages in project order at the last sync.
    order: Vec<u64>,
    /// The ids of the device rows held as inputs; `None` before the first sync.
    devices: Option<BTreeSet<u64>>,
}

/// Notes the symbols of `page` (key `key`) as held there (`add`) or no longer; their IDs go to `touched`.
fn note_holders(holders: &mut HashMap<u64, Vec<u64>>, key: u64, page: &Page, add: bool, touched: &mut HashSet<u64>) {
    for s in &page.symbols {
        touched.insert(s.id);
        let keys = holders.entry(s.id).or_default();
        if add {
            if !keys.contains(&key) {
                keys.push(key);
            }
        } else {
            keys.retain(|k| *k != key);
            if keys.is_empty() {
                holders.remove(&s.id);
            }
        }
    }
}

impl NetQueries {
    /// Takes the project as the inputs of the queries; only what differs from the last
    /// call changes an input.
    pub fn sync(&mut self, prj: &Project) {
        self.sync_changed(prj, None);
    }

    /// Like [`NetQueries::sync`] for a project that differs from the last one synced by
    /// `changes` only: a page they do not name is not compared, the project beyond its
    /// pages only when they name more than pages. `None`: compare everything.
    pub fn sync_changed(&mut self, prj: &Project, changes: Option<&ChangeSet>) {
        self.mark = self.db.recomputed(SCAN.name);
        self.compared = 0;
        if self.symbols.as_ref().is_none_or(|s| !s.same_snapshot(&prj.symbols)) {
            self.symbols = Some(prj.symbols.clone());
            self.db.set_input("symbols", &(), prj.symbols.clone(), Durability::High);
        }
        self.sync_devices(prj, changes);
        // The device table is an input of its own (`sync_devices`): an edit of it alone leaves the rest alone.
        if changes.is_none_or(ChangeSet::beyond_devices) {
            let mut rest = rest(prj);
            // The spare terminals and end brackets of a strip and the thickness of a cable take room in the panel only.
            rest.strips.values_mut().for_each(|d| (d.spares, d.manual_accessories) = (0, false));
            rest.cables.iter_mut().for_each(|c| c.diameter = 0.0);
            self.db.set_input("rest", &(), rest, Durability::High);
        }
        if changes.is_none_or(ChangeSet::beyond_pages) {
            self.db.set_input("plug_mates", &(), crate::model::plugs::coupled(prj), Durability::High);
        }
        // The terminals of a PE rail and the keys of jumpered terminals are on the pages: looked at after every change
        // (equal: no new revision).
        self.db.set_input("jumpers", &(), crate::strips::jumper_groups(prj), Durability::High);
        self.db.set_input("rails", &(), crate::strips::rail_groups(prj), Durability::High);
        let mut list: Pages = Vec::with_capacity(prj.pages.len());
        let mut seen = HashSet::new();
        // The pages that changed or came, and those that changed or left as they were before.
        let mut fresh = HashSet::new();
        let mut left = Vec::new();
        for p in prj.pages.as_arcs() {
            // Ids of old files may repeat or be 0: the next free key stands in.
            let mut key = p.id;
            while !seen.insert(key) {
                key = key.wrapping_add(0x9e37_79b9_7f4a_7c15);
            }
            let kept = changes.is_some_and(|c| !c.page_may_differ(p.id)) && self.pages.contains_key(&key);
            if !kept {
                self.compared += 1;
                if self.pages.get(&key).is_none_or(|have| !Arc::ptr_eq(have, p) && have != p) {
                    if let Some(old) = self.pages.insert(key, p.clone()) {
                        left.push((key, old));
                    }
                    fresh.insert(key);
                    self.db.set_input("page", &key, p.clone(), Durability::Low);
                }
            }
            list.push((key, prj.analysed(p)));
        }
        // A removed page takes its input and the results read from it along.
        let gone: Vec<u64> = self.pages.keys().filter(|key| !seen.contains(*key)).copied().collect();
        self.db.remove_inputs("page", &gone);
        self.db.remove_inputs("block_bases", &gone);
        for key in &gone {
            if let Some(old) = self.pages.remove(key) {
                left.push((*key, old));
            }
            self.blocks.remove(key);
        }
        self.sync_blocks(&list, &left, &fresh);
        self.db.set_input("pages", &(), list, Durability::Low);
    }

    /// Sets the rows of the device table the change set names (all when there is none, a row not held
    /// yet or with a pending id) as inputs by the id of their device, and the list of the ids.
    fn sync_devices(&mut self, prj: &Project, changes: Option<&ChangeSet>) {
        let named = changes.and_then(|c| c.records("devices"));
        if self.devices.is_some() && named.as_ref().is_some_and(BTreeSet::is_empty) {
            return;
        }
        let held = self.devices.take().unwrap_or_default();
        let mut ids = BTreeSet::new();
        for (tag, row) in prj.devices.iter() {
            let Some(id) = prj.devices.id_of(tag.as_str()) else { continue };
            ids.insert(id);
            if !held.contains(&id) || is_pending(id) || named.as_ref().is_none_or(|n| n.contains(&id)) {
                self.db.set_input("device", &id, (tag.clone(), row.clone()), Durability::High);
            }
        }
        let gone: Vec<u64> = held.difference(&ids).copied().collect();
        self.db.set_input("device_ids", &(), ids.clone(), Durability::High);
        if !gone.is_empty() {
            // Brought up to date first: it no longer reads the rows that go, so they take no other result along.
            let _ = self.db.get(&DEVICE_READS, ());
            self.db.remove_inputs("device", &gone);
        }
        self.devices = Some(ids);
    }

    /// Gives every page with terminals on the block of another the bottom terminals of those blocks
    /// ([`block_bases`] restricted to them): the pages that changed or came (`fresh`) and those whose
    /// blocks name a symbol of a page that changed, came or left (`left`: as it was), all of them when
    /// the order of the pages changed.
    fn sync_blocks(&mut self, list: &Pages, left: &[(u64, Arc<Page>)], fresh: &HashSet<u64>) {
        for key in fresh {
            let refs: std::collections::BTreeSet<u64> = self.pages[key].symbols.iter().filter(|s| on_block(s)).map(|s| s.block).collect();
            if refs.is_empty() {
                if self.blocks.remove(key).is_some() {
                    self.db.remove_input("block_bases", key);
                }
            } else {
                self.blocks.insert(*key, refs);
            }
        }
        let order: Vec<u64> = list.iter().map(|&(key, _)| key).collect();
        let reordered = order != self.order;
        self.order = order;
        if self.blocks.is_empty() {
            // No page stands on a block: nothing to look up.
            self.holders = None;
            return;
        }
        let mut touched = HashSet::new();
        let all = if let Some(holders) = self.holders.as_mut() {
            for (key, old) in left {
                note_holders(holders, *key, old, false, &mut touched);
            }
            for key in fresh {
                note_holders(holders, *key, &self.pages[key], true, &mut touched);
            }
            reordered
        } else {
            // The first block of the project (or of the database): every page noted once.
            let mut holders = HashMap::new();
            for (key, page) in &self.pages {
                note_holders(&mut holders, *key, page, true, &mut touched);
            }
            self.holders = Some(holders);
            true
        };
        if !all && touched.is_empty() {
            return;
        }
        let Some(holders) = &self.holders else { return };
        let at: HashMap<u64, usize> = self.order.iter().enumerate().map(|(i, &key)| (key, i)).collect();
        for (key, refs) in &self.blocks {
            if !all && !fresh.contains(key) && !refs.iter().any(|b| touched.contains(b)) {
                continue;
            }
            // The first symbol with the ID of the block in project order, as `terminal_blocks::base` finds it.
            let bases: BlockBases = refs
                .iter()
                .filter_map(|b| {
                    let holder = holders.get(b)?.iter().min_by_key(|k| at.get(*k).copied().unwrap_or(usize::MAX))?;
                    let s = self.pages.get(holder)?.symbols.iter().find(|s| s.id == *b)?;
                    Some((*b, (s.tag.clone(), s.label.clone())))
                })
                .collect();
            self.db.set_input("block_bases", key, bases, Durability::Low);
        }
    }

    /// Takes the scans of pages kept from an earlier run ([`NetQueries::scans`]), in the order of
    /// the pages of `prj`, instead of scanning them; `prj` is synced first. The caller knows that
    /// the page and the symbol library are those the scan was made of. The third thing a scan
    /// reads, the bottom terminals of the blocks its terminals stand on, may be on other pages:
    /// it is kept with the scan and compared here. Anything that does not fit is scanned.
    pub fn adopt_scans(&mut self, prj: &Project, stored: &[Option<&[u8]>]) {
        self.sync(prj);
        if self.db.get(&HOST, ()).is_err() {
            return;
        }
        let read = crate::parallel::par_map(stored, |bytes| bytes.and_then(|b| serde_json::from_slice::<StoredScan>(b).ok()));
        for (&key, stored) in self.order.iter().zip(read) {
            let Some(StoredScan { bases, apart, bridged }) = stored else { continue };
            if bases != self.bases_of(key) {
                continue;
            }
            let mut reads = vec![Key::new("page", &key), Key::new(HOST.name, &())];
            if bases.is_some() {
                reads.push(Key::new("block_bases", &key));
            }
            self.db.seed(&SCAN, (key, 0), apart, &reads);
            self.db.seed(&SCAN, (key, 1), bridged, &reads);
        }
    }

    /// The bottom terminals the scan of the page `key` reads: none when it reads none.
    fn bases_of(&self, key: u64) -> Option<BlockBases> {
        self.blocks.get(&key)?;
        self.db.input::<_, BlockBases>("block_bases", &key).ok().map(|b| (*b).clone())
    }

    /// The scans of the pages of the project last synced, in their order, for
    /// [`NetQueries::adopt_scans`] of a later run; none for a page that is not scanned.
    pub fn scans(&self) -> Vec<Option<Vec<u8>>> {
        let Ok(pages) = self.db.input::<(), Pages>("pages", &()) else { return Vec::new() };
        let scans: Vec<Option<StoredScan>> = pages
            .iter()
            .map(|&(key, schematic)| {
                let scan = |bridge| self.db.get(&SCAN, (key, bridge)).ok().map(|s| (*s).clone());
                schematic.then(|| Some(StoredScan { bases: self.bases_of(key), apart: scan(0)?, bridged: scan(1)? })).flatten()
            })
            .collect();
        crate::parallel::par_map(&scans, |scan| scan.as_ref().and_then(|s| serde_json::to_vec(s).ok()))
    }

    /// Pages scanned again since the last [`NetQueries::sync`] (both netlists).
    pub fn scanned(&self) -> usize {
        self.recomputed(SCAN.name) - self.mark
    }

    /// Pages the last [`NetQueries::sync`] compared with the ones held.
    pub fn compared(&self) -> usize {
        self.compared
    }

    /// How often the query of this name ran since the first sync.
    pub fn recomputed(&self, name: &str) -> usize {
        self.db.recomputed(name)
    }

    /// The inputs and the results the database holds.
    pub fn entries(&self) -> (usize, usize) {
        (self.db.inputs(), self.db.memos())
    }

    /// The netlist with the terminal sides bridged and the one with them apart, of the
    /// project last synced (`prj`; the build of the legacy path takes over if a query fails).
    pub fn netlists(&self, prj: &Project) -> (Netlist, Netlist) {
        let get = |bridge: u64| match self.db.get(&NETLIST, bridge) {
            Ok(nl) => (*nl).clone(),
            Err(_) => Netlist::build(prj, bridge == 1),
        };
        (get(1), get(0))
    }

    /// The connections of the project last synced, from `nl` and `open` of [`NetQueries::netlists`]: the same
    /// `Arc` as the call before while they stay equal (the query keeps its value), so that a reader tells them
    /// unchanged by the pointer.
    pub fn connections(&self, prj: &Project, nl: &Netlist, open: &Netlist) -> Arc<Vec<Connection>> {
        match self.db.get(&CONNECTIONS, ()) {
            Ok(c) => c,
            Err(_) => Arc::new(connections(prj, nl, open)),
        }
    }
}
