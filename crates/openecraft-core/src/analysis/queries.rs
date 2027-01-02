//! Panel wiring, duct fill, field plan, wire ends and revision changes as queries of the
//! engine (`openecraft-query`, roadmap 2.4 PR B3, `docs/architecture/queries.md`), over
//! the connections ([`NetQueries`](crate::netlist::NetQueries)) and the layout.
//!
//! Inputs: the connections, the project without pages, enclosures and what only one query
//! or none reads (`rest`), the parts of the device table (`devices`), the terminal strips
//! (`strips`), the cables (`cables`), the harnesses laid out in an enclosure (`harness`, their tags and IDs `designed`), the symbols of each page without their geometry
//! (`symbols`) and each enclosure (`enclosure`). On them:
//!
//! - `stub(enclosure)`: what the other queries need of an enclosure they do not wire
//!   (size, bay, plinth, which devices stand in it); moving an item leaves it equal.
//! - `rows_at(enclosure)`: the parts and the strips of the devices that stand in it, so that an
//!   edit of a device wires and weighs its enclosures only; `single_rows`: those of the devices
//!   placed part by part, which the symbols select from.
//! - `cable_parts`: the part of each cable, which a symbol of a cable placed part by part selects.
//! - What the symbols say of the connections is read [`CHUNK`] pages at a time, by the page of the first end, so that
//!   an edit of a symbol (a tag) runs the chunks that show it and stops where they say the same as before:
//!   `chunk_conns`: the connections of each chunk; `placed_in(chunk)`: the enclosures of their ends, `place_host`: the
//!   project without pages these are looked up in; `wire_texts(chunk)`: the designations of their ends.
//! - `placed`: the enclosures of both ends of every connection, the chunks joined; `lineups`: the enclosures
//!   standing side by side; `groups`: the connections by line-up, by their first end, the last group: those whose
//!   first end is not placed.
//! - `wire_conns(k)`: what the wiring reads of the connections whose first end stands in line-up `k`,
//!   without their place among all connections and
//!   the names of nets nothing looks up (`N14`), which shift with every net an edit splits or joins.
//! - `wiring_of(k)`: the wires of these connections, the unit the code allows: wires
//!   cross enclosures through the passages of a line-up only. It reads the enclosures of
//!   the line-up and those the wires reach, so a move in another line-up does not run it.
//!   `rerouted(k)` is its second pass, only run while a duct is overfull anywhere.
//! - `tags_in(chunk)`: the pages of each device among those of the chunk; `tag_pages`: those of the devices on several
//!   pages or placed in an enclosure; `wire_pages(k)`: the pages the wiring of line-up `k` reads.
//! - `ids_in(chunk)`, `symbol_pages`: the first page of each symbol ID, only asked for where a symbol names another by its
//!   ID; `first_page(id)`: that of one ID.
//! - `cable_classes(k)`: the classes of the cables with a core in line-up `k`, by which their cores choose a door
//!   crossing; an edit of a net or a cable wires the line-up again for it only where a class changes.
//! - `harness_routes(id)`: the ways of the wires of a harness laid out in an enclosure ([`crate::harness::routes`]), which
//!   the line-ups its wires start in read; an edit of the harness runs it and wires those line-ups only.
//! - `rules_of(k)`: the routing rules for the wires of line-up `k`, so that a rule wires its
//!   line-up only.
//! - `wiring`: the line-ups joined in the order of the connections, with the names of their nets ([`virtual_wiring`]);
//!   `open_wires`: what they leave open, and the connections of the last group, from `wire_texts` alone.
//! - `field_jobs`: the cables of the plant with their ends; `field_split`: the parts of the
//!   route network that hang together, with their cables; `field_part(node)`: one of them,
//!   by its smallest node; `field_routes(node)`: the routes and the fill in it. An edit of a
//!   part lays the cables of that part only.
//! - `field_plan`: those parts joined, with the problems ([`field::plan`]) and the lengths marked as known
//!   (`known_lengths`); the length of any other cable is no input.
//! - `ends`: [`Ends::new`] from `wire_texts` and `clamps`, what the parts tell of the clamps, which read nothing else while no
//!   part of the project has one. `pending(revision)`: [`revision::pending_since`]. `field_plan` and `pending` read
//!   nothing else without a field network or a released revision.
//! - `duct_fill(enclosure)`: the fill of the ducts of one enclosure from the wires and
//!   cables running through them ([`PanelQueries::duct_fill`]).
//! - `enclosure_weight(enclosure)`: [`panel::enclosure_weight`] of one enclosure from it,
//!   its devices (`rows_at`), the parts and the copper bars of `rest`, the symbols of the pages with its devices (`weight_pages`; terminal
//!   strips) and the stubs of the other enclosures; a part swapped in a device of it runs it again.
//!
//! The legacy functions stay beside them as the oracle of the equality tests.

use crate::changes::{ChangeSet, Input};
use crate::field::routes::{self, Job, Laid, Part, Split};
use crate::field::{self, Field, Place, Plan};
use crate::harness::routes::{self as bundles, Routes};
use crate::harness::Harness;
use crate::model::by_device::ByDevice;
use crate::model::panel::{Enclosure, ItemKind, PanelItem};
use crate::model::{Cable, DeviceData, Page, Project, StripData, SymbolInst};
use crate::netlist::{Connection, PinRef};
use crate::panel::crossings::CableClasses;
use crate::panel::{self, DuctContent, DuctFill, DuctRuns, ItemPlaces, Links, OpenWire, RoutedWire, Weight, WireRules, Wired};
use crate::production::Ends;
use crate::revision::{PageChanges, Revision};
use crate::routing3d::{RouteRule, RuleTarget};
use openecraft_query::{Db, Durability, Error, Query, KEEP_TURNS};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

/// How many pages the queries that go through all connections or symbols read together: few enough that an edit of one
/// page is little work, enough of them that asking whether each chunk is up to date is little, too.
const CHUNK: usize = 32;

/// The enclosures of both ends of a connection.
type EndsAt = (Option<usize>, Option<usize>);
type Placed = Vec<EndsAt>;
/// Device tags with the pages that hold symbols of them.
type TagPages = BTreeMap<String, BTreeSet<usize>>;
/// The connections of a line-up as its wiring reads them and the enclosures of their ends.
type Wires = (Vec<Connection>, BTreeSet<usize>);
/// The input of the connections: the `Arc` of the analysis.
type Conns = Arc<Vec<Connection>>;
/// The rows of some devices: their parts and their terminal strips.
type Rows = (ByDevice<DeviceData>, ByDevice<StripData>);

const STUB: Query<u64, Enclosure> = Query { name: "enclosure_stub", run: stub };
const ROWS_AT: Query<u64, Rows> = Query { name: "rows_at", run: rows_at };
const SINGLE_ROWS: Query<(), Rows> = Query { name: "single_rows", run: single_rows };
const CHUNK_CONNS: Query<(), Vec<Vec<usize>>> = Query { name: "chunk_conns", run: chunk_conns };
const PLACE_HOST: Query<(), PlaceHost> = Query { name: "place_host", run: place_host };
const PLACED_IN: Query<u64, Vec<(usize, EndsAt)>> = Query { name: "placed_in", run: placed_in };
const PLACED: Query<(), Placed> = Query { name: "placed", run: placed };
const WIRE_TEXTS: Query<u64, Vec<WireText>> = Query { name: "wire_texts", run: wire_texts };
const CABLE_PARTS: Query<(), Vec<Cable>> = Query { name: "cable_parts", run: cable_parts };
const LINEUPS: Query<(), Vec<Vec<usize>>> = Query { name: "lineups", run: lineups };
const GROUPS: Query<(), Vec<Vec<usize>>> = Query { name: "groups", run: groups };
const WIRE_CONNS: Query<u64, Wires> = Query { name: "wire_conns", run: wire_conns };
const TAGS_IN: Query<u64, TagPages> = Query { name: "tags_in", run: tags_in };
const TAG_PAGES: Query<(), TagPages> = Query { name: "tag_pages", run: tag_pages };
const IDS_IN: Query<u64, HashMap<u64, usize>> = Query { name: "ids_in", run: ids_in };
const SYMBOL_PAGES: Query<(), HashMap<u64, usize>> = Query { name: "symbol_pages", run: symbol_pages };
const FIRST_PAGE: Query<u64, Option<usize>> = Query { name: "first_page", run: first_page };
const WIRE_PAGES: Query<u64, BTreeSet<usize>> = Query { name: "wire_pages", run: wire_pages };
const RULES_OF: Query<u64, Vec<RouteRule>> = Query { name: "rules_of", run: rules_of };
const CABLE_CLASSES: Query<u64, CableClasses> = Query { name: "cable_classes", run: cable_classes };
/// Keyed by the ID of the harness.
const HARNESS_ROUTES: Query<u64, Routes> = Query { name: "harness_routes", run: harness_routes };
const WIRING_OF: Query<u64, Raw> = Query { name: "wiring_of", run: wiring_of };
const REROUTED: Query<u64, Vec<RoutedWire>> = Query { name: "rerouted", run: rerouted };
const WIRING: Query<(), Vec<RoutedWire>> = Query { name: "wiring", run: wiring };
const OPEN_WIRES: Query<(), Vec<OpenWire>> = Query { name: "open_wires", run: open_wires };
const CLAMPS: Query<(), HashMap<String, panel::Clamp>> = Query { name: "clamps", run: clamps };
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
const WEIGHT_PAGES: Query<u64, BTreeSet<usize>> = Query { name: "weight_pages", run: weight_pages };
const WEIGHT: Query<u64, Weight> = Query { name: "enclosure_weight", run: weight };

/// The first pass of the wiring of one line-up, its wires by their place in `wire_conns`, and whether a duct is overfull in it.
#[derive(Clone, Debug, PartialEq)]
struct Raw {
    wired: Wired,
    overfull: bool,
}

/// The project without pages, with what tells where a symbol is placed, and the items of its layout.
#[derive(Clone, PartialEq)]
struct PlaceHost {
    prj: Project,
    items: ItemPlaces,
}

/// A connection that is no joint, by its place among all, with the designations of its ends.
#[derive(Clone, Debug, PartialEq)]
struct WireText {
    n: usize,
    from: String,
    to: String,
    links: Links,
}

/// The input of an enclosure.
type Held = Arc<Enclosure>;

/// The project without what the queries read through inputs of their own, but for the cables.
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
/// empty, unless a terminal stands on a block of one of them), the enclosures of `real` as they are and the others as their stubs (`None`: no
/// enclosure at all). No device has a row: a query that reads one adds it ([`add_rows`]). Of a cable
/// there is its part ([`cable_parts`]): a query that reads more adds them ([`add_cables`]).
fn project(db: &Db, pages: &BTreeSet<usize>, real: Option<&dyn Fn(usize) -> bool>) -> Result<Project, Error> {
    let mut prj = Project::clone(&*db.input::<(), Project>("rest", &())?);
    prj.cables = Vec::clone(&*db.get(&CABLE_PARTS, ())?);
    let empty = Arc::new(Page::default());
    let page = |i: usize| if pages.contains(&i) { Ok(Arc::clone(&*db.input::<u64, Arc<Page>>("symbols", &(i as u64))?)) } else { Ok(empty.clone()) };
    let mut held = (0..count(db, "pages")?).map(page).collect::<Result<Vec<_>, Error>>()?;
    // An upper level of a terminal block stands where its base does (`panel::locate_symbol`), also one on another page,
    // and a piece of a distributed terminal where its terminal does.
    let ids: BTreeSet<u64> = held.iter().flat_map(|p| &p.symbols).map(|s| s.id).collect();
    let missing = |id: u64| id != 0 && !ids.contains(&id);
    if held.iter().flat_map(|p| &p.symbols).any(|s| missing(s.block) || s.is_piece() && missing(s.function)) {
        for i in (0..held.len()).filter(|i| !pages.contains(i)) {
            held[i] = Arc::clone(&*db.input::<u64, Arc<Page>>("symbols", &(i as u64))?);
        }
    }
    prj.pages = held.into_iter().collect();
    if let Some(real) = real {
        for ei in 0..count(db, "enclosures")? {
            prj.layout.enclosures.extend([if real(ei) { Held::clone(&*db.input::<u64, Held>("enclosure", &(ei as u64))?) } else { db.get(&STUB, ei as u64)? }]);
        }
    }
    Ok(prj)
}

fn add_rows(prj: &mut Project, rows: &Rows) {
    prj.devices.put_all(&rows.0);
    prj.strips.put_all(&rows.1);
}

fn add_cables(db: &Db, prj: &mut Project) -> Result<(), Error> {
    prj.cables = Vec::clone(&*db.input("cables", &())?);
    Ok(())
}

fn cable_parts(db: &Db, (): ()) -> Result<Vec<Cable>, Error> {
    Ok(db.input::<(), Vec<Cable>>("cables", &())?.iter().map(|c| Cable { tag: c.tag.clone(), part: c.part.clone(), ..Default::default() }).collect())
}

/// The rows of the devices `tags`.
fn rows_of<'a>(db: &Db, tags: impl Iterator<Item = &'a str>) -> Result<Rows, Error> {
    let (devices, strips) = (db.input::<(), ByDevice<DeviceData>>("devices", &())?, db.input::<(), ByDevice<StripData>>("strips", &())?);
    let tags: Vec<&str> = tags.collect();
    Ok((devices.only(tags.iter().copied()), strips.only(tags)))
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

fn chunks(db: &Db) -> Result<std::ops::Range<u64>, Error> {
    Ok(0..count(db, "pages")?.div_ceil(CHUNK) as u64)
}

fn tags_in(db: &Db, chunk: u64) -> Result<TagPages, Error> {
    let first = chunk as usize * CHUNK;
    let mut out = TagPages::new();
    for i in first..count(db, "pages")?.min(first + CHUNK) {
        for s in &db.input::<u64, Arc<Page>>("symbols", &(i as u64))?.symbols {
            if let Some(pages) = out.get_mut(&s.tag) {
                pages.insert(i);
            } else {
                out.insert(s.tag.clone(), BTreeSet::from([i]));
            }
        }
    }
    Ok(out)
}

/// A device on one page only that stands in no enclosure is not listed: who asks for it has that page.
fn tag_pages(db: &Db, (): ()) -> Result<TagPages, Error> {
    let stubs = (0..count(db, "enclosures")?).map(|ei| db.get(&STUB, ei as u64)).collect::<Result<Vec<_>, _>>()?;
    let placed: HashSet<&str> = stubs.iter().flat_map(|e| &e.items).map(|i| i.tag.as_str()).collect();
    let parts = chunks(db)?.map(|chunk| db.get(&TAGS_IN, chunk)).collect::<Result<Vec<_>, _>>()?;
    let mut lists: HashMap<&str, Vec<&BTreeSet<usize>>> = HashMap::new();
    for (tag, pages) in parts.iter().flat_map(|part| part.iter()) {
        lists.entry(tag).or_default().push(pages);
    }
    let listed = |tag: &str, pages: &[&BTreeSet<usize>]| pages.len() > 1 || pages.iter().any(|p| p.len() > 1) || placed.contains(tag);
    Ok(lists.into_iter().filter(|(tag, pages)| listed(tag, pages)).map(|(tag, pages)| (tag.to_string(), pages.into_iter().flatten().copied().collect())).collect())
}

fn ids_in(db: &Db, chunk: u64) -> Result<HashMap<u64, usize>, Error> {
    let first = chunk as usize * CHUNK;
    let mut out = HashMap::new();
    for i in first..count(db, "pages")?.min(first + CHUNK) {
        for s in &db.input::<u64, Arc<Page>>("symbols", &(i as u64))?.symbols {
            out.entry(s.id).or_insert(i);
        }
    }
    Ok(out)
}

fn symbol_pages(db: &Db, (): ()) -> Result<HashMap<u64, usize>, Error> {
    let mut out = HashMap::new();
    for chunk in chunks(db)? {
        for (id, page) in db.get(&IDS_IN, chunk)?.iter() {
            out.entry(*id).or_insert(*page);
        }
    }
    Ok(out)
}

fn first_page(db: &Db, id: u64) -> Result<Option<usize>, Error> {
    Ok(db.get(&SYMBOL_PAGES, ())?.get(&id).copied())
}

/// The symbol `id` if it is of the device of `s`: the bottom terminal of its block or the function it is a further placement
/// of. The first symbol of the project with this ID counts, as in `Project::terminal_key` and `Project::function_of`: a
/// file can hold an ID twice, which opening it does not heal.
fn of_device(db: &Db, s: &SymbolInst, id: u64) -> Result<Option<SymbolInst>, Error> {
    let Some(i) = *db.get(&FIRST_PAGE, id)? else { return Ok(None) };
    let page = db.input::<u64, Arc<Page>>("symbols", &(i as u64))?;
    Ok(page.symbols.iter().find(|x| x.id == id).filter(|x| x.tag == s.tag).cloned())
}

/// The symbols of the pages of the ends of `conns`.
fn end_pages<'a>(db: &Db, conns: impl Iterator<Item = &'a Connection>) -> Result<HashMap<usize, Arc<Page>>, Error> {
    let mut out = HashMap::new();
    for page in conns.flat_map(|c| [c.a.page, c.b.page]) {
        if let std::collections::hash_map::Entry::Vacant(e) = out.entry(page) {
            e.insert(Arc::clone(&*db.input::<u64, Arc<Page>>("symbols", &(page as u64))?));
        }
    }
    Ok(out)
}

/// The pages of the ends of `conns` and every other page of their devices: the terminals of a strip on
/// any page place each other, and the bottom terminal of a block names those on it.
fn device_pages(db: &Db, conns: &[Connection]) -> Result<BTreeSet<usize>, Error> {
    let (mut pages, of) = (pages_of(conns), db.get(&TAG_PAGES, ())?);
    for p in conns.iter().flat_map(|c| [c.a, c.b]) {
        let page = db.input::<u64, Arc<Page>>("symbols", &(p.page as u64))?;
        let s = &page.symbols[p.sym];
        // Symbols without a tag are no device; one can still name another by its ID.
        if !s.tag.is_empty() || s.block != 0 || s.is_placement() {
            pages.extend(of.get(&s.tag).into_iter().flatten());
        }
        // The first symbol with the ID it names, also where that is one of another device (`of_device`).
        for id in [s.block, s.function].into_iter().filter(|id| *id != 0) {
            pages.extend(*db.get(&FIRST_PAGE, id)?);
        }
    }
    Ok(pages)
}

fn wire_pages(db: &Db, k: u64) -> Result<BTreeSet<usize>, Error> {
    device_pages(db, &db.get(&WIRE_CONNS, k)?.0)
}

/// The connections by the chunk of the page of their first end.
fn chunk_conns(db: &Db, (): ()) -> Result<Vec<Vec<usize>>, Error> {
    let conns = db.input::<(), Conns>("conns", &())?;
    let mut out = vec![Vec::new(); chunks(db)?.end as usize];
    for (n, c) in conns.iter().enumerate() {
        out[c.a.page / CHUNK].push(n);
    }
    Ok(out)
}

fn place_host(db: &Db, (): ()) -> Result<PlaceHost, Error> {
    let mut prj = project(db, &BTreeSet::new(), Some(&|_| false))?;
    prj.pages = Default::default();
    // Where a symbol is placed depends on its parts for a device placed part by part only (`panel::locate_symbol`).
    add_rows(&mut prj, &*db.get(&SINGLE_ROWS, ())?);
    let items = ItemPlaces::new(&prj.layout);
    Ok(PlaceHost { prj, items })
}

fn placed_in(db: &Db, chunk: u64) -> Result<Vec<(usize, EndsAt)>, Error> {
    let (conns, of) = (db.input::<(), Conns>("conns", &())?, db.get(&CHUNK_CONNS, ())?);
    let mine = of.get(chunk as usize).map_or(&[][..], Vec::as_slice);
    let (host, pages) = (db.get(&PLACE_HOST, ())?, end_pages(db, mine.iter().map(|&n| &conns[n]))?);
    let at = |p: PinRef| -> Result<Option<usize>, Error> {
        let s = &pages[&p.page].symbols[p.sym];
        // A further placement stands where its function does (`Project::function_of`).
        let function = if s.is_placement() { of_device(db, s, s.function)?.filter(|f| !f.is_placement()) } else { None };
        Ok(host.items.locate(&host.prj, function.as_ref().unwrap_or(s)).map(|(ei, _)| ei))
    };
    mine.iter().map(|&n| Ok((n, (at(conns[n].a)?, at(conns[n].b)?)))).collect()
}

fn placed(db: &Db, (): ()) -> Result<Placed, Error> {
    let mut out = vec![(None, None); db.input::<(), Conns>("conns", &())?.len()];
    for chunk in chunks(db)? {
        for (n, at) in db.get(&PLACED_IN, chunk)?.iter() {
            out[*n] = *at;
        }
    }
    Ok(out)
}

fn wire_texts(db: &Db, chunk: u64) -> Result<Vec<WireText>, Error> {
    let (conns, of) = (db.input::<(), Conns>("conns", &())?, db.get(&CHUNK_CONNS, ())?);
    // Terminals joined by a jumper or the mounting rail take no wire.
    let mine: Vec<(usize, &Connection)> = of.get(chunk as usize).into_iter().flatten().map(|&n| (n, &conns[n])).filter(|(_, c)| c.joint.is_empty()).collect();
    let (table, pages) = (db.input::<(), Project>("rest", &())?.symbol_table(), end_pages(db, mine.iter().map(|(_, c)| *c))?);
    let symbol = |p: PinRef| &pages[&p.page].symbols[p.sym];
    // `netlist::pin_designation`, the terminal at the bottom of a block found by its ID (`Project::terminal_key`).
    let text = |p: PinRef| -> Result<String, Error> {
        let s = symbol(p);
        // A piece has the key of its terminal.
        let terminal = if s.is_piece() { of_device(db, s, s.function)?.filter(|f| !f.is_placement()) } else { None };
        let s = terminal.as_ref().unwrap_or(s);
        let on_block = s.block != 0 && s.block != s.id && s.own_level().is_some();
        let base = if on_block { of_device(db, s, s.block)? } else { None };
        let key = || crate::model::terminal_blocks::key(s, base.as_ref().map(|b| b.label.as_str()));
        Ok(crate::netlist::pin_text(table.get(&s.sym).as_deref(), s, p.pin, key))
    };
    let wire = |(n, c): (usize, &Connection)| -> Result<WireText, Error> {
        let (from, to) = (text(c.a)?, text(c.b)?);
        let links = panel::links(&table, c, symbol(c.a), symbol(c.b), from == to);
        Ok(WireText { n, from, to, links })
    };
    mine.into_iter().map(wire).collect()
}

fn all_wire_texts(db: &Db) -> Result<Vec<Arc<Vec<WireText>>>, Error> {
    chunks(db)?.map(|chunk| db.get(&WIRE_TEXTS, chunk)).collect()
}

/// The texts of all chunks in the order of the connections.
fn in_order(chunks: &[Arc<Vec<WireText>>]) -> Vec<&WireText> {
    let mut all: Vec<&WireText> = chunks.iter().flat_map(|c| c.iter()).collect();
    all.sort_unstable_by_key(|t| t.n);
    all
}

fn lineups(db: &Db, (): ()) -> Result<Vec<Vec<usize>>, Error> {
    let mut layout = crate::model::Layout::default();
    for ei in 0..count(db, "enclosures")? {
        layout.enclosures.push((*db.get(&STUB, ei as u64)?).clone());
    }
    Ok(panel::lineups(&layout))
}

/// The connections of each line-up, by their indices: those whose first end stands there; past the
/// last line-up those whose first end is not placed.
fn groups(db: &Db, (): ()) -> Result<Vec<Vec<usize>>, Error> {
    let (lineups, placed) = (db.get(&LINEUPS, ())?, db.get(&PLACED, ())?);
    let of: BTreeMap<usize, usize> = lineups.iter().enumerate().flat_map(|(k, l)| l.iter().map(move |&ei| (ei, k))).collect();
    let mut out = vec![Vec::new(); lineups.len() + 1];
    for (n, (first, _)) in placed.iter().enumerate() {
        out[first.and_then(|ei| of.get(&ei).copied()).unwrap_or(lineups.len())].push(n);
    }
    Ok(out)
}

/// The connections of line-up `k` with what [`panel::wire_connections`] reads of them: a name of a net
/// is looked up among the potentials and those the routing rules name only, any other is left out.
fn wire_conns(db: &Db, k: u64) -> Result<Wires, Error> {
    let (groups, placed) = (db.get(&GROUPS, ())?, db.get(&PLACED, ())?);
    let (conns, rest, rules) = (db.input::<(), Conns>("conns", &())?, db.input::<(), Project>("rest", &())?, db.input::<(), Vec<RouteRule>>("route_rules", &())?);
    let ruled = rules.iter().filter_map(|r| if let RuleTarget::Potential(p) = &r.applies_to { Some(p.as_str()) } else { None });
    let known: BTreeSet<&str> = rest.potentials.iter().map(|p| p.name.as_str()).chain(ruled).collect();
    let read = |name: &String| if known.contains(name.as_str()) || known.contains("") { name.clone() } else { String::new() };
    let designed = db.input::<(), Designed>("designed", &())?;
    let at = groups.get(k as usize).map_or(&[][..], Vec::as_slice);
    let sub = at.iter().map(|&n| {
        let c = &conns[n];
        Connection {
            key: c.key,
            net: read(&c.net),
            potential: read(&c.potential),
            a: c.a,
            b: c.b,
            color: c.color.clone(),
            cross_section: c.cross_section.clone(),
            wire_type: String::new(),
            feedthroughs: Vec::new(),
            part: String::new(),
            length: 0.0,
            description: String::new(),
            number: c.number.clone(),
            cable: c.cable.clone(),
            core: String::new(),
            harness: if designed.contains_key(&c.harness) { c.harness.clone() } else { String::new() },
            joint: c.joint,
            wires: Arc::new([]),
            route_traced: false,
            planned: false,
        }
    });
    Ok((sub.collect(), at.iter().flat_map(|&n| [placed[n].0, placed[n].1]).flatten().collect()))
}

fn rules_of(db: &Db, k: u64) -> Result<Vec<RouteRule>, Error> {
    let rules = db.input::<(), Vec<RouteRule>>("route_rules", &())?;
    if rules.is_empty() {
        return Ok(Vec::new());
    }
    let wires = db.get(&WIRE_CONNS, k)?;
    let sub = &wires.0;
    let prj = project(db, &*db.get(&WIRE_PAGES, k)?, None)?;
    let keys = crate::model::terminal_blocks::Keys::new(&prj);
    let end = |p| crate::netlist::pin_designation_by(&prj, &keys, p);
    let wires: Vec<(String, String)> = sub.iter().map(|c| (end(c.a), end(c.b))).collect();
    let layout = crate::model::Layout { route_rules: (*rules).clone(), ..Default::default() };
    let by = WireRules::new(&layout);
    let applies = |n: usize| sub.iter().zip(&wires).any(|(c, (a, b))| by.applies(n, a, b, &c.potential, || panel::network::class_of_net(&prj, &c.net)));
    Ok((0..rules.len()).filter(|&n| applies(n) || rules[n].lays()).map(|n| rules[n].clone()).collect())
}

/// The classes of the cables with a core in line-up `k`, by all their cores: those may start in other line-ups.
/// Only asked where a door has crossings.
fn cable_classes(db: &Db, k: u64) -> Result<CableClasses, Error> {
    let wires = db.get(&WIRE_CONNS, k)?;
    let tags: BTreeSet<&str> = wires.0.iter().map(|c| c.cable.as_str()).filter(|t| !t.is_empty()).collect();
    if tags.is_empty() {
        return Ok(CableClasses::default());
    }
    let mut prj = Project::clone(&*db.input::<(), Project>("rest", &())?);
    add_cables(db, &mut prj)?;
    Ok(CableClasses::of_cables(&prj, &db.input::<(), Conns>("conns", &())?, &tags))
}

/// The project as the wiring of line-up `k` reads it; none without connections.
fn lineup_host(db: &Db, k: u64) -> Result<Option<Project>, Error> {
    let (lineups, wires, rules) = (db.get(&LINEUPS, ())?, db.get(&WIRE_CONNS, k)?, db.get(&RULES_OF, k)?);
    let (sub, ends) = &*wires;
    if sub.is_empty() {
        return Ok(None);
    }
    let pages = db.get(&WIRE_PAGES, k)?;
    let k = k as usize;
    let real: BTreeSet<usize> = lineups.get(k).into_iter().flatten().chain(ends).copied().collect();
    let mut prj = project(db, &pages, Some(&|ei| real.contains(&ei)))?;
    // Both ends of a wire stand in these enclosures: the rows of other devices place nothing here.
    for ei in &real {
        add_rows(&mut prj, &*db.get(&ROWS_AT, *ei as u64)?);
    }
    // A rule for cables, which its wires need not know, may name a crossing of a door here.
    let crossings: BTreeSet<u64> = prj.layout.enclosures.iter().flat_map(|e| &e.door_crossings).map(|c| c.id).collect();
    prj.layout.route_rules = if crossings.is_empty() {
        (*rules).clone()
    } else {
        let known: BTreeSet<u64> = rules.iter().map(|r| r.id).collect();
        let concerns = |r: &&RouteRule| known.contains(&r.id) || r.objects().any(|(.., o)| crossings.contains(&o));
        db.input::<(), Vec<RouteRule>>("route_rules", &())?.iter().filter(concerns).cloned().collect()
    };
    Ok(Some(prj))
}

/// The harnesses laid out in an enclosure, by their tags.
type Designed = BTreeMap<String, u64>;

fn harness_routes(db: &Db, id: u64) -> Result<Routes, Error> {
    let (h, conns) = (db.input::<u64, Harness>("harness", &id)?, db.input::<(), Conns>("conns", &())?);
    // With the cores of its cables that are in no harness or another one.
    let cables: BTreeSet<&str> = conns.iter().filter(|c| c.harness == h.tag && !c.cable.is_empty()).map(|c| c.cable.as_str()).collect();
    let own: Vec<Connection> = conns.iter().filter(|c| c.harness == h.tag || cables.contains(c.cable.as_str())).cloned().collect();
    let mut prj = project(db, &device_pages(db, &own)?, Some(&|_| true))?;
    for ei in 0..prj.layout.enclosures.len() {
        add_rows(&mut prj, &*db.get(&ROWS_AT, ei as u64)?);
    }
    prj.layout.route_rules = Vec::clone(&*db.input::<(), Vec<RouteRule>>("route_rules", &())?);
    Ok(bundles::of(&prj, &own, &h))
}

/// The ways along the bundles for the connections `sub`.
fn routes_in(db: &Db, sub: &[Connection]) -> Result<Routes, Error> {
    let designed = db.input::<(), Designed>("designed", &())?;
    let ids: BTreeSet<u64> = sub.iter().filter_map(|c| designed.get(&c.harness).copied()).collect();
    let mut out = Routes::new();
    for id in ids {
        out.extend(db.get(&HARNESS_ROUTES, id)?.iter().map(|(k, w)| (*k, w.clone())));
    }
    Ok(out)
}

fn wiring_of(db: &Db, k: u64) -> Result<Raw, Error> {
    let wires = db.get(&WIRE_CONNS, k)?;
    let sub = &wires.0;
    let Some(prj) = lineup_host(db, k)? else {
        return Ok(Raw { wired: Wired { routed: Vec::new(), ends: Vec::new(), routed_at: Vec::new(), open: Vec::new(), open_at: Vec::new() }, overfull: false });
    };
    let crosses = prj.layout.enclosures.iter().any(|e| !e.door_crossings.is_empty());
    let cables = if crosses { CableClasses::clone(&*db.get(&CABLE_CLASSES, k)?) } else { CableClasses::default() };
    let mut wired = panel::wire_connections_of(&prj, sub, &cables, &routes_in(db, sub)?);
    crate::routing3d::manual::follow_doors(&prj, sub, &cables, &mut wired);
    let overfull = panel::overfull(&prj, &wired.routed);
    if !overfull {
        crate::routing3d::manual::follow_ducts(&prj, &mut wired.routed, &wired.ends);
    }
    Ok(Raw { wired, overfull })
}

fn rerouted(db: &Db, k: u64) -> Result<Vec<RoutedWire>, Error> {
    let raw = db.get(&WIRING_OF, k)?;
    let mut routed = raw.wired.routed.clone();
    if let Some(prj) = lineup_host(db, k)? {
        panel::reroute(&prj, &mut routed, &raw.wired.ends);
        crate::routing3d::manual::follow_ducts(&prj, &mut routed, &raw.wired.ends);
    }
    Ok(routed)
}

/// The first pass of every line-up, by their order.
fn raws(db: &Db) -> Result<Vec<Arc<Raw>>, Error> {
    (0..db.get(&LINEUPS, ())?.len() as u64).map(|k| db.get(&WIRING_OF, k)).collect()
}

fn wiring(db: &Db, (): ()) -> Result<Vec<RoutedWire>, Error> {
    let (groups, conns, raws) = (db.get(&GROUPS, ())?, db.input::<(), Conns>("conns", &())?, raws(db)?);
    // A duct overfull anywhere sends every wire through the second pass, as in the legacy build.
    let forced = raws.iter().any(|r| r.overfull);
    let mut routed = Vec::new();
    for (k, raw) in raws.iter().enumerate() {
        let lists = if forced && !raw.wired.routed.is_empty() { (*db.get(&REROUTED, k as u64)?).clone() } else { raw.wired.routed.clone() };
        routed.extend(raw.wired.routed_at.iter().map(|n| groups[k][*n]).zip(lists));
    }
    routed.sort_by_key(|(n, _)| *n);
    for (n, w) in &mut routed {
        (w.net, w.potential) = (conns[*n].net.clone(), conns[*n].potential.clone());
    }
    Ok(routed.into_iter().map(|(_, w)| w).collect())
}

/// What the line-ups leave open and every connection whose first end is not placed, in the order of the connections, as
/// [`panel::wire_connections`] gives them.
fn open_wires(db: &Db, (): ()) -> Result<Vec<OpenWire>, Error> {
    let (groups, conns, raws) = (db.get(&GROUPS, ())?, db.input::<(), Conns>("conns", &())?, raws(db)?);
    let mut left: HashMap<usize, &OpenWire> = HashMap::new();
    for (k, raw) in raws.iter().enumerate() {
        left.extend(raw.wired.open_at.iter().map(|n| groups[k][*n]).zip(&raw.wired.open));
    }
    let (unplaced, texts) = (groups.get(raws.len()).map_or(&[][..], Vec::as_slice), all_wire_texts(db)?);
    let mut open = Vec::new();
    // Over all groups: two points of one device placed part by part can stand in different ones.
    let mut linked: HashSet<(&str, &str)> = HashSet::new();
    for t in in_order(&texts) {
        let (from, to) = (t.from.as_str(), t.to.as_str());
        let wired = match t.links {
            Links::Always => true,
            Links::Once => linked.insert((from.min(to), from.max(to))),
            Links::Never => false,
        };
        let reason = if unplaced.binary_search(&t.n).is_ok() { Some(panel::NOT_PLACED) } else { left.get(&t.n).map(|w| w.reason) };
        if let Some(reason) = reason.filter(|_| wired) {
            let c = &conns[t.n];
            open.push(OpenWire { from: from.into(), to: to.into(), net: c.net.clone(), potential: c.potential.clone(), number: c.number.clone(), cable: c.cable.clone(), reason });
        }
    }
    Ok(open)
}

fn ends(db: &Db, (): ()) -> Result<Ends, Error> {
    let (conns, texts, clamps) = (db.input::<(), Conns>("conns", &())?, all_wire_texts(db)?, db.get(&CLAMPS, ())?);
    let wires = in_order(&texts).into_iter().map(|t| (t.from.clone(), t.to.clone(), conns[t.n].cross_section.clone()));
    Ok(Ends::of(wires).with_clamps(HashMap::clone(&clamps)))
}

/// [`panel::clamps`]: of the connection points of the parts of the devices.
fn clamps(db: &Db, (): ()) -> Result<HashMap<String, panel::Clamp>, Error> {
    if !panel::has_clamps(&*db.input::<(), Project>("rest", &())?) {
        return Ok(HashMap::new());
    }
    let conns = db.input::<(), Conns>("conns", &())?;
    let mut prj = project(db, &device_pages(db, &conns)?, None)?;
    all_rows(db, &mut prj)?;
    Ok(panel::clamps(&prj, &conns))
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
    add_cables(db, &mut prj)?;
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
    add_cables(db, &mut prj)?;
    let known = db.input::<(), BTreeMap<String, f32>>("known_lengths", &())?;
    for c in &mut prj.cables {
        c.length = known.get(&c.tag).copied().unwrap_or_default();
    }
    prj.field = (*f).clone();
    for (tag, length) in &*db.input::<(), BTreeMap<String, String>>("extra_lengths", &())? {
        prj.put_device_value(tag, field::EXTRA_LENGTH, length);
    }
    Ok(field::joined(&prj, &jobs, &split, &laid))
}

fn pending(db: &Db, i: u64) -> Result<Vec<PageChanges>, Error> {
    let revisions = db.input::<(), Vec<Revision>>("revisions", &())?;
    if revisions.get(i as usize).is_none() {
        return Ok(Vec::new());
    }
    let mut prj = Project::clone(&*db.input::<(), Project>("rest", &())?);
    add_cables(db, &mut prj)?;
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

/// The pages with symbols of the devices of an enclosure.
fn weight_pages(db: &Db, ei: u64) -> Result<BTreeSet<usize>, Error> {
    let (e, of) = (db.get(&STUB, ei)?, db.get(&TAG_PAGES, ())?);
    Ok(e.items.iter().filter(|i| !i.tag.is_empty()).filter_map(|i| of.get(&i.tag)).flatten().copied().collect())
}

fn weight(db: &Db, ei: u64) -> Result<Weight, Error> {
    // The symbols tell terminal strips and their terminals; the other enclosures their placed terminals.
    let mut prj = project(db, &*db.get(&WEIGHT_PAGES, ei)?, Some(&|e| e == ei as usize))?;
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
    /// The input `devices`: the parts of each row.
    devices: ByDevice<DeviceData>,
    /// The IDs of the harnesses laid out in an enclosure.
    harnesses: BTreeSet<u64>,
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
        // A removed page or enclosure (their inputs go by position) takes its inputs and the results read from them along.
        let shape = (prj.pages.len(), prj.layout.enclosures.len());
        let held = self.shape.unwrap_or_default();
        let gone = |now: usize, held: usize| (now as u64..held as u64).collect::<Vec<u64>>();
        self.db.remove_inputs("symbols", &gone(shape.0, held.0));
        for name in ["enclosure", "ducts", "duct_runs"] {
            self.db.remove_inputs(name, &gone(shape.1, held.1));
        }
        self.sync_devices(prj, changes.filter(|_| self.shape.is_some()));
        // A database that holds nothing yet takes everything.
        let known = changes.filter(|_| self.shape == Some(shape));
        self.shape = Some(shape);
        if !Arc::ptr_eq(&self.conns, conns) {
            self.conns = conns.clone();
            self.db.set_input("conns", &(), conns.clone(), low);
        }
        // An edit of a device value names no more than the device.
        let tags = prj.names.keys().chain(prj.devices.keys()).filter(|_| !prj.field.is_empty());
        let extra = tags.filter_map(|t| Some((t.to_string(), prj.device_own(t, field::EXTRA_LENGTH)?.into_owned())));
        self.db.set_input("extra_lengths", &(), extra.collect::<BTreeMap<_, _>>(), low);
        // The names of the devices, which a new tag changes, are in none of these inputs (`netlist::queries::rest`).
        let of_devices = |i: Input| matches!(i, Input::Page(_) | Input::Pages | Input::Record(..) | Input::Device(_) | Input::Area("devices" | "names"));
        if changes.is_none_or(|c| !c.iter().all(of_devices)) {
            self.db.set_input("strips", &(), prj.strips.clone(), low);
            let mut rest = bare(prj);
            self.db.set_input("cables", &(), std::mem::take(&mut rest.cables), low);
            self.db.set_input("rest", &(), rest, low);
            self.db.set_input("route_rules", &(), prj.layout.route_rules.clone(), low);
            self.db.set_input("field", &(), prj.field.clone(), low);
            let known = prj.cables.iter().filter(|c| !prj.field.is_empty() && c.length_known(prj)).map(|c| (c.tag.clone(), c.length));
            self.db.set_input("known_lengths", &(), known.collect::<BTreeMap<_, _>>(), low);
            // Of two with the same ID or tag (an older file) the last one counts here.
            let designed: Designed = prj.harnesses.iter().filter(|h| bundles::designed(h)).map(|h| (h.tag.clone(), h.id)).collect();
            let gone: Vec<u64> = self.harnesses.difference(&designed.values().copied().collect()).copied().collect();
            self.db.remove_inputs("harness", &gone);
            self.harnesses = designed.values().copied().collect();
            for h in prj.harnesses.iter().filter(|h| bundles::designed(h)) {
                // What its ways depend on.
                let read = Harness { id: h.id, tag: h.tag.clone(), space: h.space, nodes: h.nodes.clone(), segments: h.segments.clone(), ..Default::default() };
                self.db.set_input("harness", &h.id, read, low);
            }
            self.db.set_input("designed", &(), designed, low);
            self.db.set_input("revisions", &(), prj.revisions.clone(), low);
        }
        self.db.set_input("pages", &(), prj.pages.len(), low);
        for (i, p) in prj.pages.iter().enumerate() {
            if known.is_some_and(|c| !c.page_may_differ(p.id)) {
                continue;
            }
            self.compared += 1;
            let symbols: Vec<SymbolInst> = p.symbols.iter().map(panel::undrawn).collect();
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
        for (ei, e) in enclosures.as_arcs().iter().enumerate() {
            if known.is_some_and(|c| !c.enclosure_may_differ(e.id)) {
                continue;
            }
            self.compared += 1;
            if self.enclosures.get(ei).is_none_or(|have| !Arc::ptr_eq(have, e) && have != e) {
                match self.enclosures.get_mut(ei) {
                    Some(have) => *have = e.clone(),
                    None => self.enclosures.push(e.clone()),
                }
                self.db.set_input("enclosure", &(ei as u64), e.clone(), low);
            }
        }
    }

    /// Takes the parts of the device rows, all these queries read of them (`panel::device_points`,
    /// `strips::device_parts`): those of the rows `changes` name, or of every row.
    fn sync_devices(&mut self, prj: &Project, changes: Option<&ChangeSet>) {
        if changes.is_some_and(|c| !c.beyond_pages()) {
            return;
        }
        let parts = |row: &DeviceData| DeviceData { parts: row.parts.clone(), ..Default::default() };
        let area = |c: &ChangeSet| c.contains(Input::Area("devices"));
        // The area without a row: a change that does not say which.
        let named = changes.and_then(|c| c.devices().filter(|rows| !rows.is_empty() || !area(c)));
        let Some(named) = named else {
            self.devices = prj.devices.iter().map(|(tag, row)| (tag.clone(), parts(row))).collect();
            self.db.set_input("devices", &(), self.devices.clone(), Durability::Low);
            return;
        };
        if named.is_empty() {
            return;
        }
        let is_named = |tag: &&String| matches!(Input::device(tag), Input::Device(hash) if named.contains(&hash));
        let tags: BTreeSet<String> = prj.devices.keys().chain(self.devices.keys()).filter(is_named).cloned().collect();
        let mut changed = false;
        for tag in tags {
            match (prj.devices.get(&tag), self.devices.get(&tag)) {
                (Some(row), Some(have)) if row.parts == have.parts => {}
                (Some(row), _) => {
                    self.devices.insert(tag, parts(row));
                    changed = true;
                }
                (None, _) => changed |= self.devices.remove(&tag).is_some(),
            }
        }
        if changed {
            self.db.set_input("devices", &(), self.devices.clone(), Durability::Low);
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
    /// legacy function takes over if a query fails); the open wires as the same `Arc` while they stay equal.
    pub fn wiring(&self, prj: &Project, conns: &[Connection]) -> (Vec<RoutedWire>, Arc<Vec<OpenWire>>) {
        match (self.db.get(&WIRING, ()), self.db.get(&OPEN_WIRES, ())) {
            (Ok(routed), Ok(open)) => ((*routed).clone(), open),
            _ => {
                let (routed, open) = crate::routing3d::manual::wiring(prj, conns);
                (routed, Arc::new(open))
            }
        }
    }

    /// [`Ends::new`] of the project last synced: the same `Arc` as the call before while they stay equal.
    pub fn ends(&self, prj: &Project, conns: &[Connection]) -> Arc<Ends> {
        self.db.get(&ENDS, ()).unwrap_or_else(|_| Arc::new(Ends::new(prj, conns)))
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
