//! The netlists and the point-to-point connections as queries of the engine
//! (`openecraft-query`, roadmap 2.4, `docs/architecture/queries.md`).
//!
//! Inputs are the pages (by key), the list of them, the symbol library, the jumpers of the
//! terminal strips, the coupled plugs, the rows of the device table (by the id of the device) with
//! the list of their ids, the wires and lines of each harness and the rest of the project ([`rest`] without what only
//! the panel layout reads).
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
//! - `conn_project`: the project the queries of all connections read, those pages and the rest, without the device
//!   table: they read it for the places below only, so that no edit of a device row, a new or deleted one among them,
//!   reaches it. `conn_rest`: what the connections of a page read of the rest, without the cables, the terminal
//!   strips and the enclosures.
//! - `places` and `owner_places(page)`: where the panel layout has the devices of the connection points
//!   ([`place_of`], the one read of the parts of a device), all of them and those of the nets a page owns.
//! - `scan_paths`, `assigned`, `joints`: the drawn routes, the connections assigned to a harness (all that is read of
//!   the harnesses, [`crate::harness::queries`] has their data) and the terminals joined without a wire (the jumpers of the strips, [`crate::strips::Joints`]).
//! - `net_owners`: the nets of each page that owns some, the first page a net runs over ([`owner`]).
//! - `page_nets(page)`: the nets the page owns with what their connections read of both netlists ([`Nets`]), by
//!   their place among the nets of the page and without the names the netlist makes up (`N14`): those and the indexes
//!   of the nets of all later pages shift when an edit splits or joins a net. `page_paths(page)`,
//!   `page_joints(page)` and `page_cables(page)`: the drawn routes with the core rows, the joints and the cables of
//!   these nets.
//! - `page_conns(page)`: [`net_connections`] of these nets, by their place; reads the pages they run over, the
//!   places of their connection points and the queries above only, so that an edit computes again the pages
//!   owning a net it reached and no other. A net that needs more ([`Nets::whole`]) reads the whole project.
//! - `connections`: those of every page in the order of the nets with the made up names, then the pre-planned ones ([`planned`]);
//!   the cable and core of each from the core row that carries it ([`by_core_rows`]), as [`connections`] does.
//!
//! [`Netlist::build`] (every page scanned, nothing kept) stays beside it as the oracle of
//! the equality tests and the answer when a query is cancelled.

use super::*;
use crate::changes::ChangeSet;
use crate::harness::Harness;
use crate::model::by_device::{is_pending, ByDevice};
use crate::model::{Cable, DeviceData};
use std::collections::{BTreeMap, BTreeSet};
use openecraft_query::{Db, Durability, Error, Key, Query};
use std::collections::HashMap;

/// The project of a page scan: the symbols, General's and those of the standards, are all it reads besides the page.
struct Host(Project);

impl PartialEq for Host {
    fn eq(&self, other: &Self) -> bool {
        self.0.symbols == other.0.symbols && self.0.standards == other.0.standards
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
const CONN_REST: Query<(), Project> = Query { name: "conn_rest", run: conn_rest };
const PAGE_NETS: Query<u64, Nets> = Query { name: "page_nets", run: page_nets };
const PAGE_PATHS: Query<u64, paths::Paths> = Query { name: "page_paths", run: page_paths };
const PAGE_JOINTS: Query<u64, crate::strips::Joints> = Query { name: "page_joints", run: page_joints };
const PAGE_CABLES: Query<u64, Vec<Cable>> = Query { name: "page_cables", run: page_cables };
const PAGE_CONNS: Query<u64, Vec<(usize, Vec<Connection>)>> = Query { name: "page_conns", run: page_conns };
const CONNECTIONS: Query<(), Vec<Connection>> = Query { name: "connections", run: connections_query };

/// What the connections and the panel layout can read of a project beside its pages and its device table: not what only
/// presents or administers it, the harnesses, the names of the devices, the property values of the project and its devices, or the
/// length and description of a cable, so that an edit of those is no change of it.
pub fn rest(prj: &Project) -> Project {
    let mut r = prj.without_pages();
    r.devices = ByDevice::new();
    // Object 0 is the project.
    r.property_rows.remove_where(|object| object == 0 || prj.names.row(object).is_some());
    r.names = Default::default();
    r.harnesses.clear();
    r.info = Default::default();
    r.sections.clear();
    r.scripts.clear();
    r.numbering_schemes.clear();
    r.comparison_schemes.clear();
    r.component_classes.clear();
    r.collected_files.clear();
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

/// What the symbols of the pages are drawn by: General's and the standards (`Standards::of_symbols`).
type Drawn = (crate::model::symlib::SymbolList, crate::model::standards::Standards);

/// The pages in project order: (key, schematic).
type Pages = Vec<(u64, bool)>;
type Jumpers = Vec<(String, Vec<String>)>;
type Rails = Vec<Vec<(String, String)>>;
type Mates = Vec<(String, String)>;

fn host(db: &Db, (): ()) -> Result<Host, Error> {
    let input = db.input::<(), Drawn>("symbols", &())?;
    let (symbols, standards) = &*input;
    Ok(Host(Project { symbols: symbols.clone(), standards: standards.clone(), ..Project::default() }))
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
            s.outline.clear();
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
        let row = db.input::<u64, (String, Arc<DeviceData>)>("device", id)?;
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
    let (pos, items) = (crate::panel::positions(&prj.layout), crate::panel::DeviceItems::new(&prj.layout));
    let tagged = |s: &SymbolInst| prj.symbol(&s.sym).is_some_and(|d| s.func(&d).has_tag());
    Ok(prj.pages.iter().map(|pg| pg.symbols.iter().map(|s| if tagged(s) { place_of(&prj, &pos, &items, s) } else { (usize::MAX, None) }).collect()).collect())
}

/// The places of the connection points of the nets `owner` owns, by page and symbol.
fn owner_places(db: &Db, owner: u64) -> Result<HashMap<(usize, usize), Place>, Error> {
    // The places are read by every page: a removed page of any kind takes the results by page index along.
    let (owners, all) = (db.get(&OWNERS, ())?, db.get(&PLACES, ())?);
    let Some(nets) = owners.get(&owner) else { return Ok(HashMap::new()) };
    let open = db.get(&NETLIST, 0)?;
    Ok(nets.iter().flat_map(|&ni| &open.nets[ni].pins).map(|p| ((p.page, p.sym), all[p.page][p.sym])).collect())
}

fn scan_paths(db: &Db, (): ()) -> Result<paths::Paths, Error> {
    Ok(paths::Paths::new(&*db.get(&CONN_PROJECT, ())?, &*db.get(&NETLIST, 0)?))
}

fn assigned(db: &Db, (): ()) -> Result<HashMap<ConnectionKey, String>, Error> {
    let (members, rest) = (db.input::<(), Vec<Harness>>("harness_members", &())?, db.input::<(), Project>("rest", &())?);
    Ok(crate::harness::assigned(&Project { harnesses: Vec::clone(&members), cables: rest.cables.clone(), ..Project::default() }))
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

/// The nets a page owns with what [`net_connections`] reads of the two netlists for them.
#[derive(Clone, Default, PartialEq)]
struct Nets {
    /// The nets by their place among those of the page. A name the netlist made up is left out here and in `nl`.
    open: Netlist,
    /// The bridged nets of their connection points and wires, names only.
    nl: Netlist,
    /// The potential passed on to each net of `nl` without one of its own.
    passed: HashMap<usize, Option<String>>,
    /// The pages they run over.
    pages: BTreeSet<usize>,
    /// They read more of the project than those pages: a terminal on a block is keyed by the bottom
    /// terminal of it, the cables of a page with a cable per connection are looked up on
    /// every page; and an ID a page repeats (old files) names what another net has. The rest is empty then.
    whole: bool,
}

/// `net` with its connection points and wires as they are, without a name the netlist made up.
fn bare(net: &Net) -> Net {
    Net { name: if net.named { net.name.clone() } else { String::new() }, ..net.clone() }
}

fn page_nets(db: &Db, owner: u64) -> Result<Nets, Error> {
    let (prj, nl, open) = (db.get(&CONN_PROJECT, ())?, db.get(&NETLIST, 1)?, db.get(&NETLIST, 0)?);
    let owners = db.get(&OWNERS, ())?;
    let Some(owned) = owners.get(&owner) else { return Ok(Nets::default()) };
    let symbol = |p: &PinRef| &prj.pages[p.page].symbols[p.sym];
    let mut out = Nets::default();
    let mut bridged: HashMap<usize, usize> = HashMap::new();
    for (at, &ni) in owned.iter().enumerate() {
        let net = &open.nets[ni];
        let far = net.pins.iter().chain(&net.view_pins).any(|p| on_block(symbol(p)));
        let repeated = net.wires.iter().any(|(_, id)| open.wire_net.get(id) != Some(&ni)) || net.pins.iter().any(|p| open.pin_net.get(&(symbol(p).id, p.pin)) != Some(&ni));
        if far || repeated || per_connection(&prj, net) {
            return Ok(Nets { whole: true, ..Nets::default() });
        }
        let mut local = |ni: usize| {
            *bridged.entry(ni).or_insert_with(|| {
                let net = &nl.nets[ni];
                out.nl.nets.push(bare(&Net { pins: Vec::new(), view_pins: Vec::new(), wires: Vec::new(), ..net.clone() }));
                let at = out.nl.nets.len() - 1;
                if !net.named {
                    out.passed.insert(at, crate::potentials::passed_potential(&prj, &nl, ni));
                }
                at
            })
        };
        for (_, id) in &net.wires {
            if let Some(&ni) = nl.wire_net.get(id) {
                out.nl.wire_net.insert(*id, local(ni));
            }
            out.open.wire_net.insert(*id, at);
        }
        for p in &net.pins {
            let key = (symbol(p).id, p.pin);
            if let Some(&ni) = nl.pin_net.get(&key) {
                out.nl.pin_net.insert(key, local(ni));
            }
        }
        out.pages.extend(net.pins.iter().chain(&net.view_pins).map(|p| p.page).chain(net.wires.iter().map(|w| w.0)));
        out.open.nets.push(bare(net));
    }
    Ok(out)
}

fn page_paths(db: &Db, owner: u64) -> Result<paths::Paths, Error> {
    let (owners, paths) = (db.get(&OWNERS, ())?, db.get(&PATHS, ())?);
    let nets = owners.get(&owner).map_or(&[][..], Vec::as_slice);
    Ok(paths.of_nets(&*db.get(&CONN_PROJECT, ())?, &*db.get(&NETLIST, 0)?, nets))
}

fn page_joints(db: &Db, owner: u64) -> Result<crate::strips::Joints, Error> {
    let (owners, joints) = (db.get(&OWNERS, ())?, db.get(&JOINTS, ())?);
    let (prj, open) = (db.get(&CONN_PROJECT, ())?, db.get(&NETLIST, 0)?);
    let pins = owners.get(&owner).into_iter().flatten().flat_map(|&ni| open.nets[ni].pins.iter().copied());
    Ok(joints.of_pins(&prj, pins))
}

/// The cables the wires of the nets of page `owner` and the core rows on them name.
fn page_cables(db: &Db, owner: u64) -> Result<Vec<Cable>, Error> {
    let (nets, paths, prj) = (db.get(&PAGE_NETS, owner)?, db.get(&PAGE_PATHS, owner)?, db.get(&CONN_PROJECT, ())?);
    let mut tags: HashSet<&str> = paths.rows.values().map(|(cable, _)| cable.as_str()).collect();
    for net in &nets.open.nets {
        tags.extend(crate::wirenum::wires_of(&prj, net).iter().map(|w| w.cable.as_str()).filter(|tag| !tag.is_empty()));
    }
    Ok(prj.cables.iter().filter(|c| tags.contains(c.tag.as_str())).cloned().collect())
}

fn conn_rest(db: &Db, (): ()) -> Result<Project, Error> {
    let mut rest = Project::clone(&*db.input::<(), Project>("rest", &())?);
    rest.cables.clear();
    rest.strips = ByDevice::new();
    rest.layout.enclosures.clear();
    Ok(rest)
}

/// The connections of the nets page `owner` owns, by their place among them (those with none left out). A name the
/// netlist made up is empty in them ([`connections_query`] puts it in).
fn page_conns(db: &Db, owner: u64) -> Result<Vec<(usize, Vec<Connection>)>, Error> {
    // Read by every page, owner or not, so that the database keeps the same results as one that saw this project only.
    let places = db.get(&OWNER_PLACES, owner)?;
    let (nets, paths, cables, joints) = (db.get(&PAGE_NETS, owner)?, db.get(&PAGE_PATHS, owner)?, db.get(&PAGE_CABLES, owner)?, db.get(&PAGE_JOINTS, owner)?);
    let (rest, assigned) = (db.get(&CONN_REST, ())?, db.get(&ASSIGNED, ())?);
    if nets.whole {
        let owners = db.get(&OWNERS, ())?;
        let (prj, nl, open) = (db.get(&CONN_PROJECT, ())?, db.get(&NETLIST, 1)?, db.get(&NETLIST, 0)?);
        return Ok(connections_on(&prj, &nl, &open, &owners[&owner], &assigned, &*db.get(&PATHS, ())?, &*db.get(&JOINTS, ())?, HashMap::new(), &places));
    }
    if nets.open.nets.is_empty() {
        return Ok(Vec::new());
    }
    let mut prj = Project::clone(&*rest);
    prj.cables.clone_from(&cables);
    let list = db.input::<(), Pages>("pages", &())?;
    let empty = Arc::new(Page::default());
    prj.pages = list.iter().enumerate().map(|(pi, &(key, _))| if nets.pages.contains(&pi) { db.get(&PAGE_CONNECTIONS, (key, 1)) } else { Ok(empty.clone()) }).collect::<Result<_, Error>>()?;
    let all: Vec<usize> = (0..nets.open.nets.len()).collect();
    Ok(connections_on(&prj, &nets.nl, &nets.open, &all, &assigned, &paths, &joints, nets.passed.clone(), &places))
}

/// [`net_connections`] of the nets `nets` of `open`, by their place in `nets`.
#[allow(clippy::too_many_arguments)]
fn connections_on(prj: &Project, nl: &Netlist, open: &Netlist, nets: &[usize], assigned: &HashMap<ConnectionKey, String>, paths: &paths::Paths, joints: &crate::strips::Joints, mut passed: HashMap<usize, Option<String>>, places: &HashMap<(usize, usize), Place>) -> Vec<(usize, Vec<Connection>)> {
    let runs: BTreeSet<usize> = nets.iter().flat_map(|&ni| open.nets[ni].wires.iter().map(|w| w.0)).collect();
    let (tees, points) = (junctions::Tees::of_pages(prj, &runs), crate::model::connection::Index::new(prj, runs.iter().copied()));
    let place = |p: PinRef| places[&(p.page, p.sym)];
    let cx = Ctx { prj, nl, open, assigned, tees: &tees, paths, points: &points, joints, place: &place, rows: &paths.rows };
    let mut out = Vec::new();
    for (at, &ni) in nets.iter().enumerate() {
        let mut conns = Vec::new();
        net_connections(&cx, &open.nets[ni], &mut passed, &mut conns);
        if !conns.is_empty() {
            out.push((at, conns));
        }
    }
    out
}

fn connections_query(db: &Db, (): ()) -> Result<Vec<Connection>, Error> {
    let pages = db.input::<(), Pages>("pages", &())?;
    let mut held = Vec::with_capacity(pages.len());
    for pi in 0..pages.len() {
        held.push(db.get(&PAGE_CONNS, pi as u64)?);
    }
    let owners = db.get(&OWNERS, ())?;
    let mut nets: Vec<(usize, &Vec<Connection>)> = held.iter().enumerate().flat_map(|(pi, h)| h.iter().map(move |(at, c)| (pi, *at, c))).map(|(pi, at, c)| (owners[&(pi as u64)][at], c)).collect();
    nets.sort_unstable_by_key(|(ni, _)| *ni);
    let (prj, nl, joints, assigned) = (db.get(&CONN_PROJECT, ())?, db.get(&NETLIST, 1)?, db.get(&JOINTS, ())?, db.get(&ASSIGNED, ())?);
    let mut out: Vec<Connection> = nets.into_iter().flat_map(|(_, c)| c.iter().cloned()).collect();
    for c in out.iter_mut().filter(|c| c.net.is_empty()) {
        // The names the netlist made up.
        let name = nl.pin_net.get(&c.key.ends()[0]).map(|&n| nl.nets[n].name.as_str()).unwrap_or_default();
        c.net.push_str(name);
        if c.potential.is_empty() {
            c.potential.push_str(name);
        }
    }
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
    symbols: Option<Drawn>,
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
        let standards = prj.standards.of_symbols();
        if self.symbols.as_ref().is_none_or(|(symbols, by)| !symbols.same_snapshot(&prj.symbols) || *by != standards) {
            let drawn = (prj.symbols.clone(), standards);
            self.symbols = Some(drawn.clone());
            self.db.set_input("symbols", &(), drawn, Durability::High);
        }
        self.sync_devices(prj, changes);
        // The device table is an input of its own (`sync_devices`): an edit of it alone leaves the rest alone.
        if changes.is_none_or(ChangeSet::beyond_devices) {
            let mut rest = rest(prj);
            // The spare terminals and end brackets of a strip and the thickness of a cable take room in the panel only,
            // and which side of a terminal is external is a matter of the reports.
            rest.strips.values_mut().for_each(|d| (d.spares, d.manual_accessories, d.external_below) = (0, false, false));
            rest.cables.iter_mut().for_each(|c| c.diameter = 0.0);
            self.db.set_input("rest", &(), rest, Durability::High);
            let members: Vec<Harness> = prj.harnesses.iter().map(|h| Harness { tag: h.tag.clone(), lines: h.lines.clone(), wires: h.wires.clone(), ..Harness::default() }).collect();
            self.db.set_input("harness_members", &(), members, Durability::High);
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
        for tag in prj.devices.keys() {
            let (Some(id), Some(row)) = (prj.devices.id_of(tag.as_str()), prj.devices.shared(tag.as_str())) else { continue };
            ids.insert(id);
            if !held.contains(&id) || is_pending(id) || named.as_ref().is_none_or(|n| n.contains(&id)) {
                self.db.set_input("device", &id, (tag.clone(), Arc::clone(row)), Durability::High);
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
