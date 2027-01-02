//! The core rows of the cables written from the wires (plan 2.29, PR 2): the row of a core
//! holds the key of the connection it carries. A core given to a wire (its `core` field) is
//! moved onto the row in the step of the edit ([`follow`]), and a project read from files when
//! it is opened ([`migrate`]): the field is then cleared where the rows read the same
//! ([`settle`], PR 3b-2), so that the rows are what the core of a connection is read from.

use crate::model::connection::ConnectionKey;
use crate::model::{Cable, Page, PageList, Project, Wire};
use crate::netlist::{Connection, Netlist};
use crate::potentials::WireProps;
use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap, HashSet};

/// The cores of a cable beside those its part states ([`against_part`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgainstPart {
    /// For each core of the cable in its order, whether the part has it.
    pub in_part: Vec<bool>,
    /// The cores of the part the cable does not have.
    pub missing: Vec<String>,
}

/// The cores of `c` beside those of its part, a designation the part has twice counted twice. `None`: there is no
/// part or it states no cores, so that nothing can be said about them.
pub fn against_part(prj: &Project, c: &Cable) -> Option<AgainstPart> {
    let part = crate::parts::find_part(prj, None, &c.part).filter(|_| !c.part.is_empty())?;
    let mut left: Vec<String> = part.tech_value("Cores")?.split_whitespace().map(String::from).collect();
    if left.is_empty() {
        return None;
    }
    let in_part = c.core_list().iter().map(|core| left.iter().position(|l| l == core).map(|i| left.remove(i)).is_some()).collect();
    Some(AgainstPart { in_part, missing: left })
}

/// Writes the key of every connection whose wires name a cable and a core into the row of
/// that core, made where it is missing; a row that carried the key before for another core
/// is freed, also where the row of the core named cannot take it. Rows of cores no wire names are kept (assigned by a command), and so is the
/// connection of a row no wire names a core for. Whether a row changed.
pub fn sync(prj: &mut Project) -> bool {
    if !prj.pages.iter().flat_map(|pg| &pg.wires).any(|w| !w.cable.is_empty() && !w.core.is_empty()) {
        return false;
    }
    let (carried, drawn): (Vec<(String, String, ConnectionKey)>, HashSet<ConnectionKey>) = {
        let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
        // Only the nets of the wires that name a core, of the pre-planned points that may name a
        // drawn one and of the connections of the rows: the connections of a whole large project
        // cost minutes and gigabytes.
        let wires = prj.pages.iter().flat_map(|pg| &pg.wires).filter(|w| !w.cable.is_empty() && !w.core.is_empty()).filter_map(|w| open.wire_net.get(&w.id));
        let planned = prj.pages.iter().flat_map(|pg| &pg.conn_defs).filter_map(|cd| cd.planned()).filter_map(|(from, _)| open.pin_net.get(&(from.0, from.1)));
        let rows = prj.cables.iter().flat_map(|c| &c.core_rows).filter_map(|r| r.connection).flat_map(|k| k.ends()).filter_map(|end| open.pin_net.get(&end));
        let nets: HashSet<usize> = wires.chain(planned).chain(rows).copied().collect();
        let all = crate::netlist::connections_of(prj, &nl, &open, |i| nets.contains(&i));
        let drawn = all.iter().map(|c| c.key).collect();
        (all.into_iter().filter(|c| !c.cable.is_empty() && !c.core.is_empty()).map(|c| (c.cable, c.core, c.key)).collect(), drawn)
    };
    let mut changed = false;
    let named: HashSet<ConnectionKey> = carried.iter().map(|c| c.2).collect();
    let naming: HashSet<(String, String, ConnectionKey)> = carried.iter().cloned().collect();
    for (tag, core, key) in carried {
        let Some(i) = prj.cables.iter().position(|c| c.tag == tag) else { continue };
        if prj.cables[i].core_row(&core).is_some_and(|r| r.connection == Some(key)) {
            continue;
        }
        // The core a wire names replaces that of the rows carrying its connection.
        for r in prj.cables.iter_mut().flat_map(|c| &mut c.core_rows).filter(|r| r.connection == Some(key)) {
            r.connection = None;
            changed = true;
        }
        let cable = &prj.cables[i];
        // A row that carries a drawn connection no wire names a core for (its field moved onto the row), or whose
        // wire names the same core, keeps it: the wire keeps its field, and both read the core (`cable_cores` reports it).
        let taken = cable.core_row(&core).and_then(|r| r.connection).is_some_and(|k| {
            k != key && drawn.contains(&k) && (!named.contains(&k) || naming.contains(&(tag.clone(), core.clone(), k)))
        });
        if !cable.core_list().contains(&core) || taken {
            continue;
        }
        let id = if prj.cables[i].core_row(&core).is_some() { 0 } else { prj.new_id() };
        if let Some(row) = prj.cables[i].core_row_mut(&core, || id) {
            row.connection = Some(key);
            changed = true;
        }
    }
    changed
}

/// Once, for a project read from files: [`sync`] when a wire names a core of a cable whose
/// row carries no connection, then the core fields of the wires are cleared where the rows
/// read the same ([`settle`]); the `shielded` and `shield_ends` of a cable of an older file go
/// onto its shield rows ([`Project::migrate_shields`]), and the connections of its harnesses
/// onto their lines and wires ([`migrate_harnesses`], once the rows carry theirs). Whether a
/// row, a wire or a harness changed.
pub fn migrate(prj: &mut Project) -> bool {
    let shields = prj.migrate_shields();
    let cables: HashMap<&str, &crate::model::Cable> = prj.cables.iter().map(|c| (c.tag.as_str(), c)).collect();
    let unsynced = prj.pages.iter().flat_map(|pg| &pg.wires).filter(|w| !w.core.is_empty()).any(|w| {
        cables.get(w.cable.as_str()).is_some_and(|c| !c.core_row(&w.core).is_some_and(|r| r.connection.is_some()) && c.core_list().contains(&w.core))
    });
    let synced = unsynced && sync(prj);
    let cored = prj.pages.iter().enumerate().flat_map(|(pi, pg)| pg.wires.iter().filter(|w| !w.cable.is_empty() && !w.core.is_empty()).map(move |w| (pi, w.id))).collect();
    let settled = settle(prj, cored) || synced || shields;
    migrate_harnesses(prj) || settled
}

/// Moves the connections of a file written before the members ([`crate::model::harness::Harness::connections`]) onto
/// the lines that carry them and the single wires: when a project read from files is opened and
/// where harnesses come in from another project. One whose ends name no connection point stays
/// (reported by `harness::stale`). Whether anything moved.
pub fn migrate_harnesses(prj: &mut Project) -> bool {
    if prj.harnesses.iter().all(|h| h.connections.is_empty()) {
        return false;
    }
    let mut moved = false;
    for i in 0..prj.harnesses.len() {
        let pairs: Vec<(String, String)> = prj.harnesses[i].connections.iter().map(|c| (c[0].to_string(), c[1].to_string())).collect();
        let keys = crate::netlist::keys_of(prj, &pairs);
        let lines: Vec<Option<u64>> = keys.iter().map(|k| k.and_then(|k| prj.cables.iter().find(|c| c.core_of(k).is_some()).map(|c| c.id))).collect();
        let h = &mut prj.harnesses[i];
        let mut kept = Vec::new();
        for ((c, key), line) in std::mem::take(&mut h.connections).into_iter().zip(keys).zip(lines) {
            match (key, line) {
                (_, Some(id)) if !h.lines.contains(&id) => h.lines.push(id),
                (Some(key), None) if !h.wires.contains(&key) => h.wires.push(key),
                (None, _) => kept.push(c),
                _ => {}
            }
        }
        moved |= kept.len() < pairs.len();
        h.connections = kept;
    }
    moved
}

/// The wires of cable `tag` (page index, wire id, core) with the core each shows: that of the
/// rows of its connections, else its own field (as `render::cable_wires` gives them).
pub fn cores_of(prj: &Project, tag: &str) -> Vec<(usize, u64, String)> {
    cores_of_with(prj, tag, &OnceCell::new())
}

/// Cable and core of the wires (page, id) on a connection with a core.
pub type WireCores = HashMap<(usize, u64), (String, String)>;

/// [`cores_of`] for several cables of one project: `cores` is found once, by the first cable that needs it. It takes
/// the netlist of the whole project.
pub fn cores_of_with(prj: &Project, tag: &str, cores: &OnceCell<WireCores>) -> Vec<(usize, u64, String)> {
    let own = |prj: &Project| prj.pages.iter().enumerate().flat_map(|(pi, pg)| pg.wires.iter().filter(|w| w.cable == tag).map(move |w| (pi, w.id, w.core.clone()))).collect();
    // Without a row that carries a connection the wires show their own fields.
    if !prj.cables.iter().filter(|c| c.tag == tag).flat_map(|c| &c.core_rows).any(|r| r.connection.is_some()) {
        return own(prj);
    }
    let cores = cores.get_or_init(|| {
        let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
        let connections = crate::netlist::cored(prj, &nl, &open);
        crate::netlist::wire_cores(&connections).into_iter().map(|(wire, (cable, core))| (wire, (cable.to_string(), core.to_string()))).collect()
    });
    let shown = |pi: usize, w: &crate::model::Wire| match cores.get(&(pi, w.id)) {
        Some((cable, core)) if w.cable == *cable => core.clone(),
        _ => w.core.clone(),
    };
    prj.pages.iter().enumerate().flat_map(|(pi, pg)| pg.wires.iter().filter(|w| w.cable == tag).map(move |w| (pi, w.id, shown(pi, w)))).collect()
}

/// The core field of a wire: written here only, by [`assign`], [`put_cores`], [`settle`] and for
/// the wires that leave the pages ([`give_shown`], [`rekey`]).
fn field(w: &mut Wire, core: &str) {
    w.core = core.to_string();
}

/// The core field of wire `id` of page `pi` ([`field`]).
fn put_core(prj: &mut Project, (pi, id): (usize, u64), core: &str) {
    // Looked at first: a page written to is no longer shared.
    if !prj.pages[pi].wires.iter().any(|w| w.id == id && w.core != core) {
        return;
    }
    if let Some(w) = prj.pages[pi].wires.iter_mut().find(|w| w.id == id) {
        field(w, core);
    }
}

/// The cable and core each wire of the pages of `prj` shows from a row while its own field is empty:
/// by wire id.
fn shown_cores(prj: &Project) -> HashMap<u64, (String, String)> {
    if !prj.cables.iter().flat_map(|c| &c.core_rows).any(|r| r.connection.is_some()) {
        return HashMap::new();
    }
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    read_cores(&prj.pages, &crate::netlist::cored(prj, &nl, &open))
}

/// [`shown_cores`] of `pages` as `connections`, those of their project, read them.
fn read_cores(pages: &PageList, connections: &[Connection]) -> HashMap<u64, (String, String)> {
    let bare: HashSet<u64> = pages.iter().flat_map(|pg| &pg.wires).filter(|w| !w.cable.is_empty() && w.core.is_empty()).map(|w| w.id).collect();
    crate::netlist::wire_cores(connections).into_iter().filter(|((_, id), (_, core))| bare.contains(id) && !core.is_empty()).map(|((_, id), (cable, core))| (id, (cable.to_string(), core.to_string()))).collect()
}

/// Gives the wires `wires`, copies of wires of `prj` that leave its pages (a clip, a macro), the core
/// each shows from a row in its field, as a file before PR 3b-2 has it: the rows stay behind, and the
/// step that puts the wires on a page moves the core onto the row of their cable there ([`follow`]).
pub fn give_shown(prj: &Project, wires: &mut [Wire]) {
    if !wires.iter().any(|w| !w.cable.is_empty() && w.core.is_empty()) {
        return;
    }
    fill(&shown_cores(prj), wires);
}

/// The cores `shown` ([`shown_cores`]) in the empty fields of `wires`.
fn fill<'a>(shown: &HashMap<u64, (String, String)>, wires: impl IntoIterator<Item = &'a mut Wire>) {
    for w in wires.into_iter().filter(|w| w.core.is_empty()) {
        if let Some((_, core)) = shown.get(&w.id).filter(|s| s.0 == w.cable) {
            field(w, core);
        }
    }
}

/// Gives the wires the core of the row of their cable that carries a connection they are on, for a step that compares or
/// redraws them, also where another connection on the wire has none: another item on the net changes nothing of it. What
/// it filled, for [`follow_drawn`] or [`hide_cores`] at the end of the step.
pub fn show_cores(prj: &mut Project) -> HashMap<u64, (String, String)> {
    let bare = |w: &Wire| !w.cable.is_empty() && w.core.is_empty();
    if !reads_rows(prj, &prj.pages) {
        return HashMap::new();
    }
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let connections = crate::netlist::cored(prj, &nl, &open);
    // The connections of a net share one list of its wires.
    type Cores<'a> = BTreeSet<(&'a str, &'a str)>;
    let mut lists: HashMap<*const [(usize, u64)], (&Connection, Cores)> = HashMap::new();
    for c in connections.iter().filter(|c| !c.cable.is_empty() && !c.core.is_empty()) {
        lists.entry(std::sync::Arc::as_ptr(&c.wires)).or_insert_with(|| (c, BTreeSet::new())).1.insert((&c.cable, &c.core));
    }
    let mut cores: HashMap<u64, Cores> = HashMap::new();
    let cable: HashMap<u64, &str> = prj.pages.iter().flat_map(|pg| &pg.wires).map(|w| (w.id, w.cable.as_str())).collect();
    for (c, read) in lists.into_values() {
        // The core of another cable that a wire of the net names is that wire's to say.
        let named: HashSet<&str> = c.wires.iter().filter_map(|w| cable.get(&w.1).copied()).collect();
        for w in c.wires.iter() {
            cores.entry(w.1).or_default().extend(read.iter().filter(|r| Some(&r.0) == cable.get(&w.1) || !named.contains(r.0)));
        }
    }
    let one = |w: &Wire| {
        // A row of another core or cable on the wire is not the wire's to say: its field would take the connection from it.
        let mut on = cores.get(&w.id)?.iter();
        on.next().filter(|c| c.0 == w.cable && on.next().is_none()).map(|c| (w.id, (c.0.to_string(), c.1.to_string())))
    };
    let shown: HashMap<u64, (String, String)> = prj.pages.iter().flat_map(|pg| &pg.wires).filter(|w| bare(w)).filter_map(one).collect();
    prj.pages = filled(&prj.pages, &shown);
    shown
}

/// Clears what [`show_cores`] filled where the step left it.
pub fn hide_cores(prj: &mut Project, shown: &HashMap<u64, (String, String)>) {
    hide(prj, |w| shown.get(&w.id).is_some_and(|s| *s == (w.cable.clone(), w.core.clone())));
}

fn hide(prj: &mut Project, of: impl Fn(&Wire) -> bool) {
    for i in 0..prj.pages.len() {
        if prj.pages[i].wires.iter().any(&of) {
            prj.pages[i].wires.iter_mut().filter(|w| of(w)).for_each(|w| field(w, ""));
        }
    }
}

/// [`follow`] for a step that drew wires anew with the cores of a macro, since `was`; the wires of both have their
/// cores in the fields ([`show_cores`], which gave `shown` before the step). What the wires say is what holds, also
/// where a connection went over to another wire and where a wire has no core any more.
pub fn follow_drawn(prj: &mut Project, was: &Project, shown: &HashMap<u64, (String, String)>) {
    let old: HashMap<u64, (&String, &String)> = was.pages.iter().flat_map(|pg| &pg.wires).filter(|w| !w.cable.is_empty() && !w.core.is_empty()).map(|w| (w.id, (&w.cable, &w.core))).collect();
    let lost = prj.pages.iter().flat_map(|pg| &pg.wires).filter(|w| w.core.is_empty() && old.get(&w.id).is_some_and(|o| *o.0 == w.cable)).map(|w| w.id).collect();
    free(prj, &lost);
    follow(prj, was, None);
    if shown.is_empty() {
        return;
    }
    // A wire on the connection its row carries shows the core from there; the others keep it where that is not so.
    let on: HashSet<u64> = {
        let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
        let connections = crate::netlist::cored(prj, &nl, &open);
        let rows = crate::model::line::carried(&prj.cables, |_, _, _| true);
        let core: HashMap<u64, (&str, &str)> = prj.pages.iter().flat_map(|pg| &pg.wires).filter(|w| shown.contains_key(&w.id)).map(|w| (w.id, (w.cable.as_str(), w.core.as_str()))).collect();
        connections.iter().filter_map(|c| Some((c, *rows.get(&c.key)?))).flat_map(|(c, row)| c.wires.iter().map(|w| w.1).filter(|w| core.get(w) == Some(&row)).collect::<Vec<_>>()).collect()
    };
    hide(prj, |w| on.contains(&w.id));
    let rest = prj.pages.iter().enumerate().flat_map(|(pi, pg)| pg.wires.iter().filter(|w| !w.core.is_empty() && shown.contains_key(&w.id)).map(move |w| (pi, w.id))).collect();
    settle(prj, rest);
}

/// The pages `pages`, read with the rows of `prj` (its own pages or those a revision keeps), with the
/// core each wire shows in its field ([`give_shown`]): a comparison with pages of a file before
/// PR 3b-2, which hold the cores on the wires, reads the same where the core is the same.
pub fn with_shown_cores<'a>(prj: &Project, pages: &'a PageList) -> Cow<'a, PageList> {
    if !reads_rows(prj, pages) {
        return Cow::Borrowed(pages);
    }
    let mut read = prj.without_pages();
    read.pages = pages.clone();
    let shown = shown_cores(&read);
    Cow::Owned(filled(pages, &shown))
}

/// [`with_shown_cores`] of the pages of `prj` itself, whose connections are known: no netlist is built.
pub fn with_cores_of<'a>(prj: &Project, pages: &'a PageList, connections: &[Connection]) -> Cow<'a, PageList> {
    if !reads_rows(prj, pages) {
        return Cow::Borrowed(pages);
    }
    Cow::Owned(filled(pages, &read_cores(pages, connections)))
}

/// Whether a wire of `pages` names a cable and no core while a row of `prj` carries a connection.
fn reads_rows(prj: &Project, pages: &PageList) -> bool {
    prj.cables.iter().flat_map(|c| &c.core_rows).any(|r| r.connection.is_some()) && pages.iter().flat_map(|pg| &pg.wires).any(|w| !w.cable.is_empty() && w.core.is_empty())
}

/// `pages` with the cores `shown` in the empty fields of their wires; the pages without one stay shared.
fn filled(pages: &PageList, shown: &HashMap<u64, (String, String)>) -> PageList {
    let mut out = pages.clone();
    for pg in out.iter_mut().filter(|pg| pg.wires.iter().any(|w| w.core.is_empty() && shown.contains_key(&w.id))) {
        fill(shown, &mut pg.wires);
    }
    out
}

/// Writes the core fields of the wires `wires` (page index, wire id, core) as a file of an older
/// format has them, without the rows: for the samples, which [`sync`] gives their rows (a project
/// read from files moves them onto the rows, [`migrate`]).
pub fn put_cores(prj: &mut Project, wires: &[(usize, u64, String)]) {
    for (pi, id, core) in wires {
        put_core(prj, (*pi, *id), core);
    }
}

/// Frees the rows of the connections of the wires `freed`, which have no core any more.
fn free(prj: &mut Project, freed: &HashSet<u64>) {
    if freed.is_empty() {
        return;
    }
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let nets: HashSet<usize> = freed.iter().filter_map(|id| open.wire_net.get(id)).copied().collect();
    let connections: Vec<Connection> = crate::netlist::read_of(prj, &nl, &open, |i| nets.contains(&i)).into_iter().filter(|c| c.wires.iter().any(|w| freed.contains(&w.1))).collect();
    let keys: HashSet<ConnectionKey> = connections.iter().map(|c| c.key).collect();
    // A row stays while another wire of its connection names its cable: that wire shows the core.
    let cable_of = |(pi, id): (usize, u64)| prj.pages[pi].wires.iter().find(|w| w.id == id).map(|w| w.cable.clone());
    let named: HashSet<(ConnectionKey, String)> = connections.iter().flat_map(|c| c.wires.iter().filter(|w| !freed.contains(&w.1)).filter_map(|&w| Some((c.key, cable_of(w)?)))).collect();
    for cable in &mut prj.cables {
        for r in cable.core_rows.iter_mut().filter(|r| r.connection.is_some_and(|k| keys.contains(&k) && !named.contains(&(k, cable.tag.clone())))) {
            r.connection = None;
        }
    }
}

/// Gives the wires `wires` (page index, wire id, core) a core of the cable they name: the row
/// of that core carries their connection ([`sync`]); an empty core frees the rows of their
/// connections. The field is cleared again where the rows read the same ([`settle`]). Whether
/// a row or a wire changed.
pub fn assign(prj: &mut Project, wires: &[(usize, u64, String)]) -> bool {
    let fields = |prj: &Project| -> Vec<Option<String>> { wires.iter().map(|&(pi, id, _)| prj.pages[pi].wires.iter().find(|w| w.id == id).map(|w| w.core.clone())).collect() };
    let was = (prj.cables.clone(), fields(prj));
    let freed: HashSet<u64> = wires.iter().filter(|w| w.2.is_empty()).map(|w| w.1).collect();
    free(prj, &freed);
    for (pi, id, core) in wires {
        put_core(prj, (*pi, *id), core);
    }
    sync(prj);
    settle(prj, wires.iter().map(|w| (w.0, w.1)).collect());
    (prj.cables.clone(), fields(prj)) != was
}

/// What the core field of a wire decides on the nets `nets` of `open`: their connections, the
/// cable and core each wire shows ([`crate::netlist::wire_core`]) and its core label
/// ([`crate::potentials::row_core`]), and the values of each wire.
struct Read {
    connections: Vec<Connection>,
    shown: HashMap<(usize, u64), (String, String, String)>,
    props: HashMap<u64, WireProps>,
}

fn read(prj: &Project, nl: &Netlist, open: &Netlist, nets: &HashSet<usize>) -> Read {
    let connections = crate::netlist::read_of(prj, nl, open, |i| nets.contains(&i));
    let (mut shown, mut props, mut passed) = (HashMap::new(), HashMap::new(), HashMap::new());
    {
        let cores = crate::netlist::wire_cores(&connections);
        for net in nets.iter().map(|&i| &open.nets[i]) {
            for &(pi, id) in &net.wires {
                if let Some(w) = prj.pages[pi].wires.iter().find(|w| w.id == id) {
                    let (cable, core) = crate::netlist::wire_core(&cores, pi, w);
                    shown.insert((pi, id), (cable.to_string(), core.to_string(), crate::potentials::row_core(prj, net, w)));
                }
            }
            if !net.fluid {
                props.extend(crate::potentials::net_values(prj, nl, net, &mut passed));
            }
        }
    }
    Read { connections, shown, props }
}

/// Clears the core field of the wires `wires` (page index, id) that name a cable and a core,
/// where the connections, the core each wire shows and the values of the wires read the same
/// without it: their rows carry it. The others keep it (parallel cores of one key, a net of
/// several cores of the cable): the loaded project reads as before. Whether a field was cleared.
fn settle(prj: &mut Project, mut wires: Vec<(usize, u64)>) -> bool {
    let core_of = |prj: &Project, (pi, id): (usize, u64)| prj.pages[pi].wires.iter().find(|w| w.id == id && !w.cable.is_empty()).map(|w| w.core.clone()).filter(|c| !c.is_empty());
    let cores: HashMap<(usize, u64), String> = wires.iter().filter_map(|&w| Some((w, core_of(prj, w)?))).collect();
    wires.retain(|w| cores.contains_key(w));
    if wires.is_empty() {
        return false;
    }
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let nets: HashSet<usize> = wires.iter().filter_map(|w| open.wire_net.get(&w.1)).copied().collect();
    let was = read(prj, &nl, &open, &nets);
    for &w in &wires {
        put_core(prj, w, "");
    }
    // Each round puts the field back on the wires of what reads otherwise, until all reads as before.
    for _ in 0..4 {
        let now = read(prj, &nl, &open, &nets);
        let mut differ: HashSet<(usize, u64)> = HashSet::new();
        let changed: Vec<&Connection> = if was.connections.len() == now.connections.len() {
            was.connections.iter().zip(&now.connections).filter(|(a, b)| a != b).flat_map(|(a, b)| [a, b]).collect()
        } else {
            let gone = was.connections.iter().filter(|c| !now.connections.contains(c));
            gone.chain(now.connections.iter().filter(|c| !was.connections.contains(c))).collect()
        };
        differ.extend(changed.iter().flat_map(|c| c.wires.iter().copied()));
        differ.extend(was.shown.iter().filter(|(k, v)| now.shown.get(k) != Some(v)).map(|(k, _)| *k));
        let ids: HashSet<u64> = was.props.iter().filter(|(k, v)| now.props.get(k) != Some(v)).map(|(k, _)| *k).collect();
        let back: Vec<(usize, u64)> = wires.iter().copied().filter(|w| differ.contains(w) || ids.contains(&w.1)).collect();
        if back.is_empty() {
            if differ.is_empty() && ids.is_empty() {
                return true;
            }
            break;
        }
        for w in back {
            put_core(prj, w, &cores[&w]);
            wires.retain(|x| *x != w);
        }
        if wires.is_empty() {
            return false;
        }
    }
    for w in wires {
        put_core(prj, w, &cores[&w]);
    }
    false
}

/// After an edit since `before` that changed the wires or symbols of a page: a row whose
/// connection was drawn by wires of its cable there and is drawn by none any more takes the
/// one connection those wires are on now (a wire reconnected), or is freed where none of them
/// is a wire of the cable any more (deleted, or given another cable or none). Where they are on
/// several connections now (a pin placed twice) the row is freed and the core goes back onto
/// those wires: what is returned (page index, wire id, core) for [`settle_given`]. Rows of
/// connections no wire of their cable draws (`assign_core`) stay. A wire switched off (by its
/// option or with its page) takes the core of its freed row into its field.
fn rekey(prj: &mut Project, before: &Project, pages: Option<&[u64]>) -> Vec<(usize, u64, String)> {
    let mut back = Vec::new();
    if !prj.cables.iter().flat_map(|c| &c.core_rows).any(|r| r.connection.is_some()) {
        return back;
    }
    let changed: HashSet<u64> = before
        .pages
        .iter()
        .filter(|o| pages.is_none_or(|ids| ids.contains(&o.id)))
        .filter(|o| prj.pages.iter().find(|p| p.id == o.id).is_none_or(|p| p.wires != o.wires || p.symbols != o.symbols))
        .map(|o| o.id)
        .collect();
    if changed.is_empty() {
        return back;
    }
    // No netlist where the pages changed hold no wire of a cable.
    let cabled: Vec<u64> = before.pages.iter().filter(|pg| changed.contains(&pg.id)).flat_map(|pg| &pg.wires).filter(|w| !w.cable.is_empty()).map(|w| w.id).collect();
    if cabled.is_empty() {
        return back;
    }
    // Nor where an edit of pages alone left what these wires connect as it was (a symbol moved, a wire drawn elsewhere).
    if pages.is_some() && before.pages.len() == prj.pages.len() {
        let mut touched = before.pages.iter().zip(&prj.pages).filter(|(was, _)| changed.contains(&was.id));
        if touched.all(|(was, now)| was.id == now.id && crate::netlist::same_connections(prj, was, now)) {
            return back;
        }
    }
    let records: Vec<(u64, String, ConnectionKey, Vec<u64>)> = {
        let (nl, open) = (Netlist::build(before, true), Netlist::build(before, false));
        let nets: HashSet<usize> = cabled.iter().filter_map(|w| open.wire_net.get(w)).copied().collect();
        if nets.is_empty() {
            return back;
        }
        let rows = crate::model::line::carried(&before.cables, |_, _, _| true);
        let cable: HashMap<u64, &str> = before.pages.iter().flat_map(|pg| &pg.wires).map(|w| (w.id, w.cable.as_str())).collect();
        crate::netlist::read_of(before, &nl, &open, |i| nets.contains(&i))
            .into_iter()
            .filter_map(|c| {
                let &(tag, core) = rows.get(&c.key)?;
                let id = before.cables.iter().find(|x| x.tag == tag)?.id;
                let wires: Vec<u64> = c.wires.iter().map(|w| w.1).filter(|w| cable.get(w) == Some(&tag)).collect();
                (c.cable == tag && c.core == core && !wires.is_empty()).then(|| (id, core.to_string(), c.key, wires))
            })
            .collect()
    };
    if records.is_empty() {
        return back;
    }
    // A row the step wrote itself has another connection already.
    let held: HashSet<(u64, String, ConnectionKey)> = prj.cables.iter().flat_map(|c| c.core_rows.iter().filter_map(|r| Some((c.id, r.name.clone(), r.connection?)))).collect();
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let nets: HashSet<usize> = records.iter().flat_map(|r| r.3.iter().filter_map(|w| open.wire_net.get(w)).chain(r.2.ends().into_iter().filter_map(|e| open.pin_net.get(&e)))).copied().collect();
    let now = crate::netlist::read_of(prj, &nl, &open, |i| nets.contains(&i));
    let cable: HashMap<u64, String> = prj.pages.iter().flat_map(|pg| &pg.wires).map(|w| (w.id, w.cable.clone())).collect();
    let mut gone: HashMap<u64, (String, String)> = HashMap::new();
    for (id, core, key, wires) in records.into_iter().filter(|(id, core, key, _)| held.contains(&(*id, core.clone(), *key))) {
        let Some(i) = prj.cables.iter().position(|c| c.id == id) else { continue };
        let tag = prj.cables[i].tag.clone();
        let names = |w: &(usize, u64)| cable.get(&w.1) == Some(&tag);
        if now.iter().any(|c| c.key == key && c.wires.iter().any(names)) {
            continue;
        }
        let mut to: Vec<ConnectionKey> = now.iter().filter(|c| c.wires.iter().any(|w| wires.contains(&w.1) && names(w))).map(|c| c.key).collect();
        to.sort();
        to.dedup();
        let target = match to[..] {
            [] => {
                gone.extend(wires.iter().map(|w| (*w, (tag.clone(), core.clone()))));
                None
            }
            [k] => Some(k),
            _ => {
                for (pi, pg) in prj.pages.iter().enumerate() {
                    back.extend(pg.wires.iter().filter(|w| wires.contains(&w.id) && w.cable == tag && w.core.is_empty()).map(|w| (pi, w.id, core.clone())));
                }
                None
            }
        };
        if let Some(k) = target {
            for r in prj.cables.iter_mut().flat_map(|c| &mut c.core_rows).filter(|r| r.connection == Some(k)) {
                r.connection = None;
            }
        }
        if let Some(row) = prj.cables[i].core_rows.iter_mut().find(|r| r.name == core) {
            row.connection = target;
        }
    }
    // A wire switched off with its option, or with its page, keeps the core in its field: switched on, it is back on the row.
    if !gone.is_empty() {
        let mut keep = |w: &mut Wire| {
            if let Some((_, core)) = gone.get(&w.id).filter(|g| g.0 == w.cable && w.core.is_empty()) {
                field(w, core);
            }
        };
        prj.model_options.switched_off_pages_mut().flat_map(|pg| &mut pg.wires).for_each(&mut keep);
        prj.each_switched_off_mut(&mut |item| {
            if let crate::model::options::Item::Wire(w) = item {
                keep(w);
            }
        });
    }
    back
}

/// The id, cable and core of the wires and pre-planned points of `page` that name one.
fn named_on(page: &Page) -> impl Iterator<Item = (u64, &String, &String)> {
    let wires = page.wires.iter().map(|w| (w.id, &w.cable, &w.core));
    let planned = page.conn_defs.iter().filter(|cd| cd.planned().is_some()).map(|cd| (cd.id, &cd.cable, &cd.core));
    wires.chain(planned).filter(|(_, cable, core)| !cable.is_empty() || !core.is_empty())
}

/// After a change since `before` (one undo step): when it changed the cable or core of a
/// wire or of a pre-planned point, the rows follow ([`sync`]), and the row of a core none names any more is freed.
/// `pages`: the change touched these pages only.
pub fn follow(prj: &mut Project, before: &Project, pages: Option<&[u64]>) {
    let back = follow_rows(prj, before, pages);
    settle_given(prj, before, pages, &back);
}

/// The rows of [`follow`]: changes the cables only, not the pages (but for the wires an option
/// switched off, [`rekey`]). The cores to put back onto
/// wires (page index, wire id, core), for [`settle_given`].
#[must_use]
pub fn follow_rows(prj: &mut Project, before: &Project, pages: Option<&[u64]>) -> Vec<(usize, u64, String)> {
    if prj.cables.is_empty() {
        return Vec::new();
    }
    let back = rekey(prj, before, pages);
    let assigned = |p: &Project| -> BTreeSet<(u64, u64, String, String)> {
        p.pages
            .iter()
            .filter(|pg| pages.is_none_or(|ids| ids.contains(&pg.id)))
            .flat_map(|pg| named_on(pg).map(move |(id, cable, core)| (pg.id, id, cable.clone(), core.clone())))
            .collect()
    };
    if assigned(prj) == assigned(before) {
        return back;
    }
    let named = |p: &Project| -> BTreeSet<(String, String)> { p.pages.iter().flat_map(named_on).filter(|(.., core)| !core.is_empty()).map(|(_, cable, core)| (cable.clone(), core.clone())).collect() };
    let now = named(prj);
    let lost: BTreeSet<(String, String)> = named(before).difference(&now).cloned().collect();
    if !lost.is_empty() {
        let keys = named_keys(before, &lost);
        // Only a row that still carries a connection a lost field named, as before the step: not one that
        // carries another wire's core, nor one this step wrote (`assign`).
        let held = |tag: &str, core: &str| before.cables.iter().filter(|c| c.tag == tag).flat_map(|c| &c.core_rows).find(|r| r.name == core).and_then(|r| r.connection);
        for (tag, core) in &lost {
            let was = held(tag, core);
            if let Some(row) = prj.cables.iter_mut().filter(|c| c.tag == *tag).flat_map(|c| &mut c.core_rows).find(|r| r.name == *core) {
                if row.connection.is_some_and(|k| keys.contains(&k) && was == Some(k)) {
                    row.connection = None;
                }
            }
        }
    }
    sync(prj);
    back
}

/// The connections of `prj` that the fields of its wires and pre-planned points name with a cable
/// and core of `lost`.
fn named_keys(prj: &Project, lost: &BTreeSet<(String, String)>) -> HashSet<ConnectionKey> {
    let names = |cable: &String, core: &String| lost.contains(&(cable.clone(), core.clone()));
    let mut keys: HashSet<ConnectionKey> = prj.pages.iter().flat_map(|pg| &pg.conn_defs).filter(|cd| names(&cd.cable, &cd.core)).filter_map(|cd| cd.planned()).map(|(a, b)| ConnectionKey::new((a.0, a.1), (b.0, b.1))).collect();
    let wires: HashSet<u64> = prj.pages.iter().flat_map(|pg| &pg.wires).filter(|w| names(&w.cable, &w.core)).map(|w| w.id).collect();
    if !wires.is_empty() {
        let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
        let nets: HashSet<usize> = wires.iter().filter_map(|id| open.wire_net.get(id)).copied().collect();
        keys.extend(crate::netlist::read_of(prj, &nl, &open, |i| nets.contains(&i)).into_iter().filter(|c| c.wires.iter().any(|w| wires.contains(&w.1))).map(|c| c.key));
    }
    keys
}

/// The fields of [`follow`], after [`follow_rows`]: the cores `back` it returned go onto their wires,
/// and the cores the edit gave wires on `pages` are on the rows now: their fields go where the rows
/// read the same. Changes those pages only.
pub fn settle_given(prj: &mut Project, before: &Project, pages: Option<&[u64]>, back: &[(usize, u64, String)]) {
    if prj.cables.is_empty() {
        return;
    }
    let back: Vec<(usize, u64, String)> = back.iter().filter(|w| pages.is_none_or(|ids| prj.pages.get(w.0).is_some_and(|pg| ids.contains(&pg.id)))).cloned().collect();
    put_cores(prj, &back);
    let old: HashMap<u64, (&String, &String)> = before.pages.iter().filter(|pg| pages.is_none_or(|ids| ids.contains(&pg.id))).flat_map(|pg| &pg.wires).map(|w| (w.id, (&w.cable, &w.core))).collect();
    let given = prj
        .pages
        .iter()
        .enumerate()
        .filter(|(_, pg)| pages.is_none_or(|ids| ids.contains(&pg.id)))
        .flat_map(|(pi, pg)| pg.wires.iter().filter(|w| !w.core.is_empty() && old.get(&w.id) != Some(&(&w.cable, &w.core))).map(move |w| (pi, w.id)))
        .collect();
    settle(prj, given);
}

#[cfg(test)]
mod tests;
