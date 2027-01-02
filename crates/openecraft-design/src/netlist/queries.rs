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
//! - `page_scans(bridge)`: the scans of all pages, equal while a netlist joins them alike ([`PageScan::joins_alike`]):
//!   another device tag leaves them equal. `pin_views(bridge)`: what the pin views join, by the tags and designations
//!   of devices ([`Views`]); without a view it reads no more than `page_scans`.
//! - `netlist(bridge)`: the scans joined ([`Netlist::assemble`]). It reads no page: an edit that leaves the scan of its
//!   page equal (a symbol moved, with its wires or without touching anything) scans that page again and joins nothing.
//! - `page_connections(page)`: the page as the connections read it, the placement of the
//!   symbols none of which connects to anything set aside, so that moving one does not
//!   change it.
//! - `device_reads`: what [`connections`] reads of the device table, the parts of each device the panel
//!   layout places part by part (the part a placed symbol selects places it); an edit of another device
//!   or one that leaves them equal (its description, its values) stops there.
//! - `page_undrawn(page)`: the page without where its symbols, wires and definition points are drawn ([`page_ends::undrawn`])
//!   and without the device tags the connections do not read (`read_tags`, [`ReadTags`]: they read those of the strips with
//!   jumpers or a PE rail, those an exchange of ends names and, with sources by tag order, all): a symbol moved with its
//!   wires or a device with another tag leaves it equal. `undrawn_project`: the project of these pages and the rest, without
//!   the device table: that is read for the places below only, so that no edit of a device row, a new or deleted one
//!   among them, reaches it. The queries over the whole project read this one. `conn_rest`: what the connections of a
//!   page read of the rest, without the cables, the terminal strips and the enclosures.
//! - `page_ends(page)`: the order of the connection points of each net on the page ([`page_ends::PageEnds`]), all that
//!   the connections of most nets read of the drawing.
//! - `page_routes(page)`: whether a net is traced for what is on the page ([`paths::PageRoutes`]); `traced`: on any page.
//! - `conn_project`: the project with its pages as drawn (`page_connections`), for the traced routes and the nets that
//!   need the whole project; empty while there are none (`drawn_read`), so that no move reaches a reader of all pages.
//! - `page_places(page)` and `owner_places(page)`: where the panel layout has the devices of the connection points
//!   ([`place_of`], the one read of the parts of a device and of every tag), those on a page and those of the nets a page
//!   owns. `place_host`: what looking them up reads of the project beside the page ([`PlaceHost`]).
//! - `scan_paths`, `assigned`, `joints`: the drawn routes, the connections assigned to a harness (all that is read of
//!   the harnesses, [`crate::harness::queries`] has their data) and the terminals joined without a wire (the jumpers of the strips, [`crate::strips::Joints`]).
//!   `planned_points`: whether a definition point names a connection not drawn yet.
//! - `net_owners`: the nets of each page that owns some, by the key of the page: the first page a net runs over ([`owner`]).
//!   The queries of the nets of a page below are keyed by it too. They read the pages these nets run over
//!   ([`pages_of`]) undrawn instead of a whole project, so that an edit of a page reaches the owners of the nets on it only,
//!   and a move with the wires none of them; the whole project only where a net needs it.
//! - `page_nets(page)`: the nets the page owns with what their connections read of both netlists ([`Nets`]), by
//!   their place among the nets of the page and without the names the netlist makes up (`N14`): those and the indexes
//!   of the nets of all later pages shift when an edit splits or joins a net. `page_paths(page)` and
//!   `page_joints(page)`: the drawn routes with the core rows and the cables ([`Routed`]), and the joints of these nets.
//! - `numbered_parts`: the nets with a number for each wire ([`Parts`]); reads the pages as drawn and the project
//!   (`numbered_host`) only where a group of the wire numbering has the extent of a wire.
//! - `page_conns(page)`: [`net_connections`] of these nets, by their place; reads the pages they run over, the
//!   places of their connection points and the queries above only, so that an edit computes again the pages
//!   owning a net it reached and no other. The pages are read undrawn with `page_ends`, and as drawn only for the nets
//!   whose connections need that ([`page_ends::chain`]), those on a page with a device a conductor runs through
//!   ([`feedthroughs`]) among them. A net that needs more ([`Nets::whole`]) reads the whole project.
//! - `connections`: those of every page in the order of the nets with the made up names, then the pre-planned ones ([`planned`]);
//!   the cable and core of each from the core row that carries it ([`by_core_rows`]), as [`connections`] does.
//!
//! [`Netlist::build`] (every page scanned, nothing kept) stays beside it as the oracle of
//! the equality tests and the answer when a query is cancelled.

use super::page_ends::PageEnds;
use super::*;
use crate::changes::ChangeSet;
use crate::harness::Harness;
use crate::model::by_device::{is_pending, ByDevice};
use crate::model::{Cable, DeviceData, NumberPer};
use crate::wirenum::Parts;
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
const SCANS: Query<u64, Scans> = Query { name: "page_scans", run: page_scans };
const VIEWS: Query<u64, Views> = Query { name: "pin_views", run: pin_views };
const NETLIST: Query<u64, Netlist> = Query { name: "netlist", run: netlist };
const PAGE_CONNECTIONS: Query<(u64, u64), Page> = Query { name: "page_connections", run: page_connections };
const PAGE_UNDRAWN: Query<u64, Page> = Query { name: "page_undrawn", run: page_undrawn };
const UNDRAWN_PROJECT: Query<(), Project> = Query { name: "undrawn_project", run: undrawn_project };
const PAGE_ENDS: Query<u64, PageEnds> = Query { name: "page_ends", run: page_ends };
const PAGE_ROUTES: Query<u64, paths::PageRoutes> = Query { name: "page_routes", run: page_routes };
const TRACED: Query<(), bool> = Query { name: "traced", run: traced };
const DRAWN_READ: Query<(), bool> = Query { name: "drawn_read", run: drawn_read };
const PLANNED_POINTS: Query<(), bool> = Query { name: "planned_points", run: planned_points };
const DEVICE_READS: Query<(), ByDevice<DeviceData>> = Query { name: "device_reads", run: device_reads };
const CONN_PROJECT: Query<(), Project> = Query { name: "conn_project", run: conn_project };
const READ_TAGS: Query<(), ReadTags> = Query { name: "read_tags", run: read_tags };
const PLACE_HOST: Query<(), PlaceHost> = Query { name: "place_host", run: place_host };
const PAGE_PLACES: Query<u64, Vec<Place>> = Query { name: "page_places", run: page_places };
const OWNER_PLACES: Query<u64, HashMap<(usize, usize), Place>> = Query { name: "owner_places", run: owner_places };
const PATHS: Query<(), paths::Paths> = Query { name: "scan_paths", run: scan_paths };
const ASSIGNED: Query<(), HashMap<ConnectionKey, String>> = Query { name: "assigned", run: assigned };
const JOINTS: Query<(), crate::strips::Joints> = Query { name: "joints", run: joints };
const RELEASED: Query<(), order::Released> = Query { name: "released_wiring", run: released };
const OWNERS: Query<(), BTreeMap<u64, Vec<usize>>> = Query { name: "net_owners", run: net_owners };
const PARTS: Query<(), Parts> = Query { name: "numbered_parts", run: numbered_parts };
const CONN_REST: Query<(), Project> = Query { name: "conn_rest", run: conn_rest };
const PAGE_NETS: Query<u64, Nets> = Query { name: "page_nets", run: page_nets };
const PAGE_PATHS: Query<u64, Routed> = Query { name: "page_paths", run: page_paths };
const PAGE_JOINTS: Query<u64, crate::strips::Joints> = Query { name: "page_joints", run: page_joints };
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
    r.scheme_bundles = Default::default();
    r.member_numberings.clear();
    r.designation_schemes.clear();
    r.parts_import_schemes.clear();
    r.component_classes.clear();
    r.macro_update_schemes.clear();
    r.bill_numbers = Default::default();
    r.collected_files.clear();
    r.monitored_parts.clear();
    r.forms = Default::default();
    r.report_blocks.clear();
    // Of the releases only the wiring order the nets on released pages keep.
    let wiring = prj.revisions.iter().rev().find(|r| r.state == crate::model::revision::State::Released && !r.wiring.is_empty()).map(|r| r.wiring.clone());
    r.revisions = wiring.map(|wiring| crate::model::revision::Revision { wiring, ..Default::default() }).into_iter().collect();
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
    Ok(PageScan::new(&host.0, &page, if bridge == 1 { Sides::Joined } else { Sides::Apart }, &bases))
}

/// The scans of the schematic pages (page index, scan), equal while a netlist joins them alike: one kept for an equal one
/// may have other tags and designations of devices.
struct Scans {
    bridge: bool,
    pages: Vec<(usize, Arc<PageScan>)>,
}

impl PartialEq for Scans {
    fn eq(&self, other: &Self) -> bool {
        let alike = |a: &Arc<PageScan>, b: &Arc<PageScan>| Arc::ptr_eq(a, b) || a.joins_alike(b, self.bridge);
        self.bridge == other.bridge && self.pages.len() == other.pages.len() && self.pages.iter().zip(&other.pages).all(|(a, b)| a.0 == b.0 && alike(&a.1, &b.1))
    }
}

fn page_scans(db: &Db, bridge: u64) -> Result<Scans, Error> {
    let list = db.input::<(), Pages>("pages", &())?;
    let mut pages = Vec::with_capacity(list.len());
    for (pi, &(key, _)) in list.iter().enumerate().filter(|(_, (_, schematic))| *schematic) {
        pages.push((pi, db.get(&SCAN, (key, bridge))?));
    }
    Ok(Scans { bridge: bridge == 1, pages })
}

fn pin_views(db: &Db, bridge: u64) -> Result<Views, Error> {
    if db.get(&SCANS, bridge)?.pages.iter().all(|(_, scan)| scan.shown.is_empty()) {
        return Ok(Views::default());
    }
    // The tags and designations of now, which the scans kept in `page_scans` may not have.
    let scans = page_scans(db, bridge)?;
    let list = db.input::<(), Pages>("pages", &())?;
    Ok(Views::new(&scans.pages, &|pi| page(db, list[pi].0).ok().map(|p| Arc::clone(&*p))))
}

fn netlist(db: &Db, bridge: u64) -> Result<Netlist, Error> {
    let (scans, views) = (db.get(&SCANS, bridge)?, db.get(&VIEWS, bridge)?);
    let jumpers = if bridge == 1 { (*db.input::<(), Jumpers>("jumpers", &())?).clone() } else { Vec::new() };
    let rails = if bridge == 1 { (*db.input::<(), Rails>("rails", &())?).clone() } else { Vec::new() };
    let mates = if bridge == 1 { (*db.input::<(), Mates>("plug_mates", &())?).clone() } else { Vec::new() };
    Ok(Netlist::assemble(bridge == 1, &scans.pages, &views, &jumpers, &rails, &mates))
}

/// Whether the terminals the jumpers and the PE rails of the strips of `prj` join ([`crate::strips::jumper_groups`],
/// [`crate::strips::rail_groups`]) are those of before, when its pages `changed` (as they were, as they are) are all that
/// changed: these pages have the symbols of such strips they had, wherever they are drawn.
fn groups_stay<'a>(prj: &Project, mut changed: impl Iterator<Item = (&'a Page, &'a Page)>) -> bool {
    let strips: HashSet<&str> = prj.strips.iter().filter(|(_, d)| d.pe_rail || !d.links.is_empty()).map(|(tag, _)| tag.as_str()).collect();
    strips.is_empty()
        || changed.all(|(was, now)| {
            let on = |page: &'a Page| page.symbols.iter().filter(|s| strips.contains(s.tag.as_str())).collect::<Vec<&SymbolInst>>();
            let (a, b) = (on(was), on(now));
            prj.analysed(was) == prj.analysed(now) && a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| page_edit::moved_only(a, b))
        })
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
        // Where a conductor runs through a device is read by the wires it runs over ([`feedthroughs`]).
        for s in page.symbols.iter_mut().filter(|s| bridged.contains(&s.id) && apart.contains(&s.id) && !s.may_let_through()) {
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


/// The pages as drawn and the rest of the project without the device table, which only [`page_places`] reads; an empty project
/// while nothing reads them ([`drawn_read`]).
fn conn_project(db: &Db, (): ()) -> Result<Project, Error> {
    if !*db.get(&DRAWN_READ, ())? {
        return Ok(Project::default());
    }
    let pages = db.input::<(), Pages>("pages", &())?;
    let mut prj = Project::clone(&*db.input::<(), Project>("rest", &())?);
    prj.pages = pages.iter().map(|&(key, schematic)| if schematic { db.get(&PAGE_CONNECTIONS, (key, 1)) } else { Ok(Arc::clone(&*page(db, key)?)) }).collect::<Result<_, Error>>()?;
    Ok(prj)
}

/// Whether a query reads all pages as drawn: a net is traced, or needs the whole project ([`Nets::whole`]).
fn drawn_read(db: &Db, (): ()) -> Result<bool, Error> {
    let mut read = *db.get(&TRACED, ())?;
    // Every page is asked, so that the database keeps the same results whichever page says so.
    for &(key, _) in db.input::<(), Pages>("pages", &())?.iter().filter(|(_, schematic)| *schematic) {
        read |= db.get(&PAGE_NETS, key)?.whole;
    }
    Ok(read)
}

/// The device tags the connections read of the pages, but for the places ([`page_places`]).
#[derive(PartialEq)]
struct ReadTags {
    /// Every tag: the source of a connection goes by the order of the tags.
    all: bool,
    /// Those of the strips whose terminals are joined without a wire ([`crate::strips::Joints`]) and those that the ends of
    /// an exchanged connection may start with ([`ends::orient`]).
    of: HashSet<String>,
}

impl ReadTags {
    fn has(&self, tag: &str) -> bool {
        self.all || self.of.contains(tag)
    }
}

fn read_tags(db: &Db, (): ()) -> Result<ReadTags, Error> {
    let rest = db.input::<(), Project>("rest", &())?;
    let mut of: HashSet<String> = rest.strips.iter().filter(|(_, d)| d.pe_rail || !d.links.is_empty()).map(|(tag, _)| tag.clone()).collect();
    for end in rest.layout.connection_sources.iter().flat_map(|c| [c.source.as_str(), c.target.as_str()]) {
        // `-X1:3:a`: the tag ends at any of the colons, or is all of it.
        of.extend(end.match_indices(':').map(|(i, _)| end[..i].to_string()).chain([end.to_string()]));
    }
    // A tag left out reads as an empty one: where that is a tag read too, none is left out.
    let all = rest.wire_settings.source_by == crate::model::SourceBy::TagOrder || of.contains("");
    Ok(ReadTags { all, of })
}

fn page_undrawn(db: &Db, key: u64) -> Result<Page, Error> {
    let mut page = page_ends::undrawn(&**page(db, key)?);
    let read = db.get(&READ_TAGS, ())?;
    for s in page.symbols.iter_mut().filter(|s| !read.has(&s.tag)) {
        s.set_tag(String::new());
    }
    Ok(page)
}

/// [`conn_project`] with the pages undrawn, always there.
fn undrawn_project(db: &Db, (): ()) -> Result<Project, Error> {
    let pages = db.input::<(), Pages>("pages", &())?;
    let mut prj = Project::clone(&*db.input::<(), Project>("rest", &())?);
    prj.pages = pages.iter().map(|&(key, _)| db.get(&PAGE_UNDRAWN, key)).collect::<Result<_, Error>>()?;
    Ok(prj)
}

fn page_ends(db: &Db, key: u64) -> Result<PageEnds, Error> {
    let (page, open, rest) = (db.get(&PAGE_CONNECTIONS, (key, 1))?, db.get(&NETLIST, 0)?, db.get(&CONN_REST, ())?);
    Ok(PageEnds::new(&rest, &page, &open))
}

fn page_routes(db: &Db, key: u64) -> Result<paths::PageRoutes, Error> {
    let (page, open, rest) = (page(db, key)?, db.get(&NETLIST, 0)?, db.get(&CONN_REST, ())?);
    Ok(paths::PageRoutes::new(&rest, &page, &open))
}

/// [`page_routes`] of every page.
fn all_routes(db: &Db) -> Result<Vec<Arc<paths::PageRoutes>>, Error> {
    db.input::<(), Pages>("pages", &())?.iter().map(|&(key, _)| db.get(&PAGE_ROUTES, key)).collect()
}

fn traced(db: &Db, (): ()) -> Result<bool, Error> {
    Ok(all_routes(db)?.iter().any(|p| p.traced))
}

/// Whether a definition point names a connection not drawn yet ([`planned`]).
fn planned_points(db: &Db, (): ()) -> Result<bool, Error> {
    Ok(db.get(&UNDRAWN_PROJECT, ())?.pages.iter().flat_map(|pg| &pg.conn_defs).any(|cd| cd.planned().is_some()))
}

/// What the [`Place`] of a symbol is looked up in: the project without pages, with the enclosures, the tags and parts of the
/// cables and the parts of the devices placed part by part.
struct PlaceHost {
    prj: Project,
    /// Both made of the enclosures of `prj`.
    pos: Vec<[f32; 3]>,
    items: crate::panel::ItemPlaces,
}

impl PartialEq for PlaceHost {
    fn eq(&self, other: &Self) -> bool {
        self.prj == other.prj
    }
}

fn place_host(db: &Db, (): ()) -> Result<PlaceHost, Error> {
    let mut prj = Project::clone(&*db.input::<(), Project>("rest", &())?);
    prj.devices = ByDevice::clone(&*db.get(&DEVICE_READS, ())?);
    prj.strips = ByDevice::new();
    prj.cables = prj.cables.iter().map(|c| Cable { tag: c.tag.clone(), part: c.part.clone(), ..Default::default() }).collect();
    prj.layout = crate::model::Layout { enclosures: prj.layout.enclosures.clone(), ..Default::default() };
    let (pos, items) = (crate::panel::positions(&prj.layout), crate::panel::ItemPlaces::new(&prj.layout));
    Ok(PlaceHost { prj, pos, items })
}

/// The [`Place`] of every symbol of a page with a device tag: what the connections read of the parts. A further placement
/// has none here: it is on no net ([`PageScan::new`]), and its function may be on another page.
fn page_places(db: &Db, key: u64) -> Result<Vec<Place>, Error> {
    let (page, host) = (page(db, key)?, db.get(&PLACE_HOST, ())?);
    let prj = &host.prj;
    // A piece stands where its terminal does, which can be on any page.
    let mut terminals: HashMap<u64, SymbolInst> = HashMap::new();
    let pieces: HashSet<u64> = page.symbols.iter().filter(|s| s.is_piece()).map(|s| s.function).collect();
    if !pieces.is_empty() {
        for &(key, _) in db.input::<(), Pages>("pages", &())?.iter() {
            for s in crate::netlist::queries::page(db, key)?.symbols.iter().filter(|s| pieces.contains(&s.id)) {
                terminals.entry(s.id).or_insert_with(|| s.clone());
            }
        }
    }
    let tagged = |s: &SymbolInst| !s.is_placement() && prj.symbol(&s.sym).is_some_and(|d| s.func(&d).has_tag());
    let at = |s: &SymbolInst| place_of(prj, &host.pos, host.items.locate(prj, s));
    let place = |s: &SymbolInst| match terminals.get(&s.function).filter(|f| s.is_piece() && !f.is_placement() && f.tag == s.tag) {
        Some(terminal) => at(terminal),
        None if s.is_piece() || tagged(s) => at(s),
        None => (usize::MAX, None),
    };
    Ok(page.symbols.iter().map(place).collect())
}

/// The indexes of the pages a net runs over, each as often as it has something there.
fn pages_on(net: &Net) -> impl Iterator<Item = usize> + '_ {
    net.pins.iter().chain(&net.view_pins).map(|p| p.page).chain(net.wires.iter().map(|w| w.0))
}

/// The pages the nets `nets` of `open` run over, by their index, undrawn. The page `owner` is read
/// with or without a net of its own, so that a removed page takes the results of its key along.
fn pages_of(db: &Db, owner: u64, open: &Netlist, nets: &[usize]) -> Result<HashMap<usize, Arc<Page>>, Error> {
    db.get(&PAGE_UNDRAWN, owner)?;
    let list = db.input::<(), Pages>("pages", &())?;
    let mut out = HashMap::new();
    for pi in nets.iter().flat_map(|&ni| pages_on(&open.nets[ni])) {
        if let std::collections::hash_map::Entry::Vacant(e) = out.entry(pi) {
            e.insert(db.get(&PAGE_UNDRAWN, list[pi].0)?);
        }
    }
    Ok(out)
}

/// The places of the connection points of the nets `owner` owns, by page and symbol.
fn owner_places(db: &Db, owner: u64) -> Result<HashMap<(usize, usize), Place>, Error> {
    // Read for the reason [`pages_of`] gives.
    db.get(&PAGE_PLACES, owner)?;
    let owners = db.get(&OWNERS, ())?;
    let Some(nets) = owners.get(&owner) else { return Ok(HashMap::new()) };
    let (open, list) = (db.get(&NETLIST, 0)?, db.input::<(), Pages>("pages", &())?);
    let mut pages: HashMap<usize, Arc<Vec<Place>>> = HashMap::new();
    let mut out = HashMap::new();
    for p in nets.iter().flat_map(|&ni| &open.nets[ni].pins) {
        let on = match pages.entry(p.page) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => e.insert(db.get(&PAGE_PLACES, list[p.page].0)?),
        };
        out.insert((p.page, p.sym), on[p.sym]);
    }
    Ok(out)
}

fn scan_paths(db: &Db, (): ()) -> Result<paths::Paths, Error> {
    // Asked for with or without a traced net, so that a project that no longer has one keeps no earlier pages.
    let prj = db.get(&CONN_PROJECT, ())?;
    if *db.get(&TRACED, ())? {
        return Ok(paths::Paths::new(&prj, &*db.get(&NETLIST, 0)?));
    }
    Ok(paths::Paths::untraced(&db.input::<(), Project>("rest", &())?.cables, &all_routes(db)?))
}

fn assigned(db: &Db, (): ()) -> Result<HashMap<ConnectionKey, String>, Error> {
    let (members, rest) = (db.input::<(), Vec<Harness>>("harness_members", &())?, db.input::<(), Project>("rest", &())?);
    Ok(crate::harness::assigned(&Project { harnesses: Vec::clone(&members), cables: rest.cables.clone(), ..Project::default() }))
}

fn joints(db: &Db, (): ()) -> Result<crate::strips::Joints, Error> {
    Ok(crate::strips::Joints::new(&*db.get(&UNDRAWN_PROJECT, ())?))
}

/// Read once for all pages: a release has the nets of the whole project.
fn released(db: &Db, (): ()) -> Result<order::Released, Error> {
    Ok(order::Released::new(&*db.input::<(), Project>("rest", &())?))
}

/// The index of the page that owns a net: the first page it runs over; none for a net over none, which has no connection.
fn owner(net: &Net) -> Option<usize> {
    net.pins.iter().map(|p| p.page).chain(net.wires.iter().map(|w| w.0)).min()
}

fn net_owners(db: &Db, (): ()) -> Result<BTreeMap<u64, Vec<usize>>, Error> {
    let (open, list) = (db.get(&NETLIST, 0)?, db.input::<(), Pages>("pages", &())?);
    let mut out: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
    for (ni, net) in open.nets.iter().enumerate().filter(|(_, n)| !n.fluid) {
        if let Some(pi) = owner(net) {
            out.entry(list[pi].0).or_default().push(ni);
        }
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
    /// The potential passed on to each net of `nl` without one of its own
    /// ([`crate::potentials::own_potential`]).
    passed: HashMap<usize, Option<String>>,
    /// The pages they run over.
    pages: BTreeSet<usize>,
    /// The cables their wires name.
    cables: BTreeSet<String>,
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
    let (owners, nl, open, rest) = (db.get(&OWNERS, ())?, db.get(&NETLIST, 1)?, db.get(&NETLIST, 0)?, db.get(&CONN_REST, ())?);
    let owned = owners.get(&owner).map_or(&[][..], Vec::as_slice);
    let pages = pages_of(db, owner, &open, owned)?;
    let symbol = |p: &PinRef| &pages[&p.page].symbols[p.sym];
    // A potential can come from a net of another page: that page is read only then.
    let list = db.input::<(), Pages>("pages", &())?;
    let looked = std::cell::RefCell::new(pages.clone());
    let partner = |p: PinRef| -> Result<Option<(u64, usize)>, Error> {
        let known = looked.borrow().get(&p.page).cloned();
        let page = match known {
            Some(page) => page,
            None => {
                let page = db.get(&PAGE_UNDRAWN, list[p.page].0)?;
                looked.borrow_mut().insert(p.page, page.clone());
                page
            }
        };
        let s = &page.symbols[p.sym];
        // Never a further placement, whose function may be on another page: none is on a net ([`PageScan::new`]).
        Ok(crate::potentials::potential_partner(&rest, s, p.pin).map(|pin| (s.id, pin)))
    };
    let mut out = Nets::default();
    let mut bridged: HashMap<usize, usize> = HashMap::new();
    for (at, &ni) in owned.iter().enumerate() {
        let net = &open.nets[ni];
        let far = net.pins.iter().chain(&net.view_pins).any(|p| on_block(symbol(p)) || symbol(p).is_piece());
        let repeated = net.wires.iter().any(|(_, id)| open.wire_net.get(id) != Some(&ni)) || net.pins.iter().any(|p| open.pin_net.get(&(symbol(p).id, p.pin)) != Some(&ni));
        if far || repeated || net.wires.iter().any(|(pi, _)| pages[pi].values.cable_per_connection()) {
            return Ok(Nets { whole: true, ..Nets::default() });
        }
        let mut local = |ni: usize| -> Result<usize, Error> {
            if let Some(&at) = bridged.get(&ni) {
                return Ok(at);
            }
            let net = &nl.nets[ni];
            out.nl.nets.push(bare(&Net { pins: Vec::new(), view_pins: Vec::new(), wires: Vec::new(), ..net.clone() }));
            let at = out.nl.nets.len() - 1;
            if !crate::potentials::own_potential(&rest, net) {
                out.passed.insert(at, crate::potentials::passed_through(&rest, &nl, ni, &partner)?);
            }
            bridged.insert(ni, at);
            Ok(at)
        };
        for (_, id) in &net.wires {
            if let Some(&ni) = nl.wire_net.get(id) {
                out.nl.wire_net.insert(*id, local(ni)?);
            }
            out.open.wire_net.insert(*id, at);
        }
        for p in &net.pins {
            let key = (symbol(p).id, p.pin);
            if let Some(&ni) = nl.pin_net.get(&key) {
                out.nl.pin_net.insert(key, local(ni)?);
            }
        }
        for w in crate::wirenum::found_on(|pi| &*pages[&pi], &net.wires).filter(|w| !w.cable.is_empty()) {
            if !out.cables.contains(&w.cable) {
                out.cables.insert(w.cable.clone());
            }
        }
        out.pages.extend(pages_on(net));
        out.open.nets.push(bare(net));
    }
    Ok(out)
}

/// The drawn routes and core rows of the nets of a page, and the cables these rows and the wires of the nets name.
#[derive(PartialEq)]
struct Routed {
    paths: paths::Paths,
    cables: Vec<Cable>,
}

fn page_paths(db: &Db, owner: u64) -> Result<Routed, Error> {
    let (owners, paths, open) = (db.get(&OWNERS, ())?, db.get(&PATHS, ())?, db.get(&NETLIST, 0)?);
    let nets = owners.get(&owner).map_or(&[][..], Vec::as_slice);
    let pages = pages_of(db, owner, &open, if paths.carries() { nets } else { &[] })?;
    let paths = paths.of_nets(|p| pages[&p.page].symbols[p.sym].id, &open, nets);
    let (nets, rest) = (db.get(&PAGE_NETS, owner)?, db.input::<(), Project>("rest", &())?);
    let tags: HashSet<&str> = paths.rows.values().map(|(cable, _)| cable.as_str()).chain(nets.cables.iter().map(String::as_str)).collect();
    let cables = rest.cables.iter().filter(|c| tags.contains(c.tag.as_str())).cloned().collect();
    Ok(Routed { paths, cables })
}

fn page_joints(db: &Db, owner: u64) -> Result<crate::strips::Joints, Error> {
    let (owners, joints, open) = (db.get(&OWNERS, ())?, db.get(&JOINTS, ())?, db.get(&NETLIST, 0)?);
    let nets = owners.get(&owner).map_or(&[][..], Vec::as_slice);
    let pages = pages_of(db, owner, &open, if joints.is_empty() { &[] } else { nets })?;
    if joints.is_empty() {
        return Ok(crate::strips::Joints::default());
    }
    let pins = || nets.iter().flat_map(|&ni| &open.nets[ni].pins).copied();
    // The key of a terminal of a block names another one, on any page.
    if pins().any(|p| pages[&p.page].symbols[p.sym].block != 0) {
        return Ok(joints.of_pins(&*db.get(&UNDRAWN_PROJECT, ())?, pins()));
    }
    let empty = Arc::new(Page::default());
    let mut prj = Project::clone(&*db.get(&CONN_REST, ())?);
    prj.pages = (0..db.input::<(), Pages>("pages", &())?.len()).map(|pi| pages.get(&pi).unwrap_or(&empty).clone()).collect();
    Ok(joints.of_pins(&prj, pins()))
}

fn conn_rest(db: &Db, (): ()) -> Result<Project, Error> {
    let mut rest = Project::clone(&*db.input::<(), Project>("rest", &())?);
    rest.cables.clear();
    rest.strips = ByDevice::new();
    rest.layout.enclosures.clear();
    rest.revisions.clear();
    Ok(rest)
}

fn numbered_parts(db: &Db, (): ()) -> Result<Parts, Error> {
    let rest = db.input::<(), Project>("rest", &())?;
    if rest.wire_numbering.per == NumberPer::Wire || !rest.wire_numbering.by_wire() {
        return Ok(Parts::new(&rest, &Netlist::default(), &Netlist::default()));
    }
    let mut prj = Project::clone(&*db.input::<(), Project>("numbered_host", &())?);
    prj.pages = db.input::<(), Pages>("pages", &())?.iter().map(|&(key, _)| Ok(Arc::clone(&*page(db, key)?))).collect::<Result<_, Error>>()?;
    Ok(Parts::new(&prj, &*db.get(&NETLIST, 0)?, &*db.get(&NETLIST, 1)?))
}

/// The connections of the nets page `owner` owns, by their place among them (those with none left out). A name the
/// netlist made up is empty in them ([`connections_query`] puts it in).
fn page_conns(db: &Db, owner: u64) -> Result<Vec<(usize, Vec<Connection>)>, Error> {
    // Read by every schematic page, owner or not, so that the database keeps the same results as one that saw this project only.
    let places = db.get(&OWNER_PLACES, owner)?;
    let (nets, routed, joints) = (db.get(&PAGE_NETS, owner)?, db.get(&PAGE_PATHS, owner)?, db.get(&PAGE_JOINTS, owner)?);
    let (paths, cables, parts) = (&routed.paths, &routed.cables, db.get(&PARTS, ())?);
    let (rest, assigned, released) = (db.get(&CONN_REST, ())?, db.get(&ASSIGNED, ())?, db.get(&RELEASED, ())?);
    db.get(&PAGE_ENDS, owner)?;
    if nets.whole {
        let owners = db.get(&OWNERS, ())?;
        let (prj, nl, open) = (db.get(&CONN_PROJECT, ())?, db.get(&NETLIST, 1)?, db.get(&NETLIST, 0)?);
        return Ok(connections_on(&prj, &nl, &open, &owners[&owner], &[], &assigned, &*db.get(&PATHS, ())?, &*db.get(&JOINTS, ())?, &released, HashMap::new(), &places, &parts));
    }
    if nets.open.nets.is_empty() {
        return Ok(Vec::new());
    }
    let mut prj = Project::clone(&*rest);
    prj.cables.clone_from(cables);
    let list = db.input::<(), Pages>("pages", &())?;
    let empty = Arc::new(Page::default());
    prj.pages = list.iter().enumerate().map(|(pi, &(key, _))| if nets.pages.contains(&pi) { db.get(&PAGE_UNDRAWN, key) } else { Ok(empty.clone()) }).collect::<Result<_, Error>>()?;
    let ends = nets.pages.iter().map(|&pi| Ok((pi, db.get(&PAGE_ENDS, list[pi].0)?))).collect::<Result<BTreeMap<usize, Arc<PageEnds>>, Error>>()?;
    // The nets whose connections need no more of the drawing than the order of their connection points, with it, and the others.
    // The pages with a device a conductor runs through: which wires run through it, and its tag.
    let through: HashSet<usize> = nets.pages.iter().copied().filter(|&pi| prj.pages[pi].symbols.iter().any(SymbolInst::may_let_through)).collect();
    let (mut plain, mut chains, mut drawn) = (Vec::new(), Vec::new(), Vec::new());
    for (at, net) in nets.open.nets.iter().enumerate() {
        match page_ends::chain(&prj, net, &ends).filter(|_| !parts.splits(net) && !paths.traced(at) && !net.wires.iter().any(|w| through.contains(&w.0))) {
            Some(chain) => {
                plain.push(at);
                chains.push(chain);
            }
            None => drawn.push(at),
        }
    }
    let on = |prj: &Project, of: &[usize], chains: &[Vec<PinRef>]| -> Vec<(usize, Vec<Connection>)> {
        let conns = connections_on(prj, &nets.nl, &nets.open, of, chains, &assigned, paths, &joints, &released, nets.passed.clone(), &places, &parts);
        conns.into_iter().map(|(at, c)| (of[at], c)).collect()
    };
    let mut out = on(&prj, &plain, &chains);
    if !drawn.is_empty() {
        let read: BTreeSet<usize> = drawn.iter().flat_map(|&at| pages_on(&nets.open.nets[at])).collect();
        prj.pages = list.iter().enumerate().map(|(pi, &(key, _))| if read.contains(&pi) { db.get(&PAGE_CONNECTIONS, (key, 1)) } else { Ok(empty.clone()) }).collect::<Result<_, Error>>()?;
        out.extend(on(&prj, &drawn, &[]));
        out.sort_unstable_by_key(|(at, _)| *at);
    }
    Ok(out)
}

/// [`net_connections`] of the nets `nets` of `open`, by their place in `nets`; `chains`: their [`chained_pins`] in the
/// same order, none where they are to be found on the pages of `prj`.
#[allow(clippy::too_many_arguments)]
fn connections_on(prj: &Project, nl: &Netlist, open: &Netlist, nets: &[usize], chains: &[Vec<PinRef>], assigned: &HashMap<ConnectionKey, String>, paths: &paths::Paths, joints: &crate::strips::Joints, released: &order::Released, mut passed: HashMap<usize, Option<String>>, places: &HashMap<(usize, usize), Place>, parts: &Parts) -> Vec<(usize, Vec<Connection>)> {
    let runs: BTreeSet<usize> = nets.iter().flat_map(|&ni| open.nets[ni].wires.iter().map(|w| w.0)).collect();
    let (tees, points) = (junctions::Tees::of_pages(prj, &runs), crate::model::connection::Index::new(prj, runs.iter().copied()));
    let place = |p: PinRef| places[&(p.page, p.sym)];
    let orders = runs.iter().any(|&pi| prj.pages[pi].conn_defs.iter().any(|c| !c.order.is_empty()));
    let cx = Ctx { prj, nl, open, assigned, tees: &tees, paths, points: &points, joints, orders, released, place: &place, rows: &paths.rows, passed: &passed_on(prj, runs.iter().copied()), parts };
    let mut out = Vec::new();
    for (at, &ni) in nets.iter().enumerate() {
        let mut conns = Vec::new();
        net_connections(&cx, &open.nets[ni], chains.get(at).map(Vec::as_slice), &mut passed, &mut conns);
        if !conns.is_empty() {
            out.push((at, conns));
        }
    }
    out
}

fn connections_query(db: &Db, (): ()) -> Result<Vec<Connection>, Error> {
    let pages = db.input::<(), Pages>("pages", &())?;
    // Only a schematic page has nets.
    let mut held = Vec::with_capacity(pages.len());
    for &(key, _) in pages.iter().filter(|(_, schematic)| *schematic) {
        held.push((key, db.get(&PAGE_CONNS, key)?));
    }
    let owners = db.get(&OWNERS, ())?;
    let mut nets: Vec<(usize, &Vec<Connection>)> = Vec::new();
    for (key, conns) in &held {
        nets.extend(conns.iter().map(|(at, c)| (owners[key][*at], c)));
    }
    nets.sort_unstable_by_key(|(ni, _)| *ni);
    let (rest, nl, joints, assigned) = (db.input::<(), Project>("rest", &())?, db.get(&NETLIST, 1)?, db.get(&JOINTS, ())?, db.get(&ASSIGNED, ())?);
    let mut out: Vec<Connection> = nets.into_iter().flat_map(|(_, c)| c.iter().cloned()).collect();
    for c in out.iter_mut().filter(|c| c.net.is_empty()) {
        // The names the netlist made up.
        let name = nl.pin_net.get(&c.key.ends()[0]).map(|&n| nl.nets[n].name.as_str()).unwrap_or_default();
        c.net.push_str(name);
        if c.potential.is_empty() {
            c.potential.push_str(name);
        }
    }
    // The pages are read for the pre-planned ones only: an edit that leaves every connection equal stops before this.
    if *db.get(&PLANNED_POINTS, ())? {
        out.extend(planned(&*db.get(&UNDRAWN_PROJECT, ())?, &nl, &joints, &assigned, &out));
    }
    by_core_rows(&rest, &mut out);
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
    /// Tag and designation of the functions on no page yet at the last sync: one can be the bottom terminal of a block.
    unplaced: BlockBases,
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
        let synced = self.devices.is_some();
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
            // and which side of a terminal is external and which reports show the strip are matters of the reports.
            rest.strips.values_mut().for_each(|d| {
                (d.spares, d.manual_accessories, d.external_below, d.no_main_terminals) = (0, false, false, false);
                d.left_out.clear();
            });
            rest.cables.iter_mut().for_each(|c| c.diameter = 0.0);
            self.db.set_input("rest", &(), rest, Durability::High);
            let members: Vec<Harness> = prj.harnesses.iter().map(|h| Harness { tag: h.tag.clone(), lines: h.lines.clone(), wires: h.wires.clone(), ..Harness::default() }).collect();
            self.db.set_input("harness_members", &(), members, Durability::High);
        }
        // Which connections a group by wire takes reads the devices, the harnesses and the values of the functions too.
        let host = if prj.wire_numbering.by_wire() { prj.without_pages() } else { Project::default() };
        self.db.set_input("numbered_host", &(), host, Durability::High);
        if changes.is_none_or(ChangeSet::beyond_pages) {
            self.db.set_input("plug_mates", &(), crate::model::plugs::coupled(prj), Durability::High);
        }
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
        // The terminals of a PE rail and the keys of jumpered terminals are on the pages: looked for on all of them unless
        // the change left those of its pages as they were.
        let same_list = self.order.len() == list.len() && self.order.iter().zip(&list).all(|(had, (key, _))| had == key);
        let pages_only = synced && same_list && changes.is_some_and(|c| !c.beyond_pages());
        if !pages_only || !groups_stay(prj, left.iter().map(|(key, was)| (&**was, &*self.pages[key]))) {
            self.db.set_input("jumpers", &(), crate::strips::jumper_groups(prj), Durability::High);
            self.db.set_input("rails", &(), crate::strips::rail_groups(prj), Durability::High);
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
        self.sync_blocks(prj, &list, &left, &fresh);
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
    fn sync_blocks(&mut self, prj: &Project, list: &Pages, left: &[(u64, Arc<Page>)], fresh: &HashSet<u64>) {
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
        let unplaced: BlockBases = prj.unplaced_functions().map(|s| (s.id, (s.tag.clone(), s.label.clone()))).collect();
        let before = std::mem::replace(&mut self.unplaced, unplaced);
        if self.blocks.is_empty() {
            // No page stands on a block: nothing to look up.
            self.holders = None;
            return;
        }
        let mut touched: HashSet<u64> = before.keys().chain(self.unplaced.keys()).filter(|id| before.get(id) != self.unplaced.get(id)).copied().collect();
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
                    let placed = || {
                        let holder = holders.get(b)?.iter().min_by_key(|k| at.get(*k).copied().unwrap_or(usize::MAX))?;
                        let s = self.pages.get(holder)?.symbols.iter().find(|s| s.id == *b)?;
                        Some((s.tag.clone(), s.label.clone()))
                    };
                    Some((*b, placed().or_else(|| self.unplaced.get(b).cloned())?))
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
    /// project last synced (`prj`; the build of the legacy path takes over if a query fails): each
    /// the same `Arc` as the call before while it stays equal, as [`NetQueries::connections`].
    pub fn netlists(&self, prj: &Project) -> (Arc<Netlist>, Arc<Netlist>) {
        let get = |bridge: u64| self.db.get(&NETLIST, bridge).unwrap_or_else(|_| Arc::new(Netlist::build(prj, bridge == 1)));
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
