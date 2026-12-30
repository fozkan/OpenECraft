//! What a report that names devices keeps with the parts of its table for the next one ([`Reader::keep`]): the project they
//! were made from, and which devices are others in the project of now ([`State::follow`]).

use openecraft_core::model::by_device::ByDevice;
use openecraft_core::model::{Page, Project};
use openecraft_core::netlist::{pages_read_alike, Connection, Netlist};
use openecraft_core::report_queries::{Area, Reader};
use openecraft_core::sizing;
use std::collections::HashSet;
use std::sync::Arc;

/// The project a table was made from, as its report reads it: [`Area::PagesRead`], [`Area::Rest`] and the nets.
pub(super) struct State {
    pub(super) prj: Project,
    rest: Arc<Project>,
    pub(super) netlist: Arc<Netlist>,
    pub(super) open: Arc<Netlist>,
    pub(super) connections: Arc<Vec<Connection>>,
}

/// What is another in the project of now, all of it by the tags of devices: a device got another tag, or the data kept
/// under a tag changed.
pub(super) struct Changed {
    /// The tags, those of before and those of now.
    pub(super) tags: HashSet<String>,
    /// Every symbol with one of `tags`, before or now, by page and place on it.
    pub(super) symbols: HashSet<(usize, usize)>,
    /// Those of them whose connection points may have another designation.
    pub(super) named: HashSet<(usize, usize)>,
    /// The exchanged ends of connections (`Layout::connection_sources`) are others.
    pub(super) sources: bool,
}

impl Changed {
    /// The nets of `open` with a connection point that may have another designation.
    pub(super) fn nets(&self, open: &Netlist) -> HashSet<usize> {
        if self.named.is_empty() {
            return HashSet::new();
        }
        let on = |net: &openecraft_core::netlist::Net| net.pins.iter().any(|p| self.named.contains(&(p.page, p.sym)));
        open.nets.iter().enumerate().filter(|(_, net)| on(net)).map(|(i, _)| i).collect()
    }
}

impl State {
    pub(super) fn read(rd: &Reader) -> State {
        let (rest, pages) = (rd.rest(), rd.project(&[Area::PagesRead]));
        let (netlist, open, connections) = rd.shared_nets();
        let mut prj = Project::clone(&rest);
        (prj.pages, prj.sections, prj.page_types) = (pages.pages.clone(), pages.sections.clone(), pages.page_types.clone());
        State { prj, rest, netlist, open, connections }
    }

    /// Goes on to the project of now where it differs by the tags of devices alone, for what a report shows with
    /// [`Area::PagesRead`]: the nets and the connections are the same, everything else of the project too, but for what it
    /// keeps by tag. `None`: something else changed, or a tag changed what its symbol is in the calculations; the state is
    /// then of no use any more. A report that asks for this must not read the panel layout, but for the exchanged ends.
    pub(super) fn follow(&mut self, rd: &Reader) -> Option<Changed> {
        let (rest, now) = (rd.rest(), rd.project(&[Area::PagesRead]));
        let (netlist, open, connections) = rd.shared_nets();
        if !Arc::ptr_eq(&self.netlist, &netlist) || !Arc::ptr_eq(&self.open, &open) || !Arc::ptr_eq(&self.connections, &connections) {
            return None;
        }
        if self.prj.sections != now.sections || self.prj.page_types != now.page_types || self.prj.pages.len() != now.pages.len() {
            return None;
        }
        let mut drawn = HashSet::new();
        // The pages of before with the tags of now: they may differ by small moves too, which make no table again.
        let mut was = self.prj.pages.clone();
        for (page, now) in was.as_arcs_mut().iter_mut().zip(now.pages.as_arcs()).filter(|(a, b)| !Arc::ptr_eq(a, b)) {
            if let Some(retagged) = with_tags(page, now, &mut drawn)? {
                *page = Arc::new(retagged);
            }
        }
        // The symbols without a tag are no device: one that gets a tag or loses it is not looked for among all of them.
        if drawn.contains("") {
            return None;
        }
        let mut tags = if Arc::ptr_eq(&self.rest, &rest) { HashSet::new() } else { changed_data(&self.rest, &rest)? };
        tags.extend(drawn.iter().cloned());
        let (mut symbols, mut named) = (HashSet::new(), HashSet::new());
        for (page, (a, b)) in self.prj.pages.as_arcs().iter().zip(now.pages.as_arcs()).enumerate().filter(|_| !tags.is_empty()) {
            for (i, (a, b)) in a.symbols.iter().zip(&b.symbols).enumerate().filter(|(_, (a, b))| tags.contains(&b.tag) || a.tag != b.tag) {
                symbols.insert((page, i));
                // The key of a terminal on the block of another says whether that one is in its strip.
                if a.tag != b.tag || b.block != 0 && drawn.contains(&b.tag) {
                    named.insert((page, i));
                }
            }
        }
        let before: Vec<(u64, bool)> = symbols.iter().map(|at| calculated(&self.prj, *at)).collect();
        let sources = self.rest.layout.connection_sources != rest.layout.connection_sources;
        self.prj.pages = now.pages.clone();
        if !Arc::ptr_eq(&self.rest, &rest) {
            // All that `changed_data` lets be another.
            let Project { devices, strips, plugs, plc_cards, layout, names, .. } = &*rest;
            (self.prj.devices, self.prj.strips, self.prj.plugs, self.prj.plc_cards) = (devices.clone(), strips.clone(), plugs.clone(), plc_cards.clone());
            (self.prj.layout, self.prj.names) = (layout.clone(), names.clone());
            self.rest = rest;
        }
        let same = symbols.iter().zip(before).all(|(at, before)| calculated(&self.prj, *at) == before) && pages_read_alike(&self.prj, &open, &was);
        same.then_some(Changed { tags, symbols, named, sources })
    }
}

/// The page `was` with the tags of `now` when they differ, those of before and of now put into `tags`; `None` when the
/// symbols are others.
fn with_tags(was: &Page, now: &Page, tags: &mut HashSet<String>) -> Option<Option<Page>> {
    if was.symbols.len() != now.symbols.len() || was.symbols.iter().zip(&now.symbols).any(|(a, b)| a.id != b.id) {
        return None;
    }
    if was.symbols.iter().zip(&now.symbols).all(|(a, b)| a.tag == b.tag) {
        return Some(None);
    }
    let mut page = was.clone();
    for (a, b) in page.symbols.iter_mut().zip(&now.symbols).filter(|(a, b)| a.tag != b.tag) {
        tags.extend([a.tag.clone(), b.tag.clone()]);
        a.set_tag(b.tag.clone());
    }
    Some(Some(page))
}

/// The tags under which the two projects without pages keep other data; `None` when they differ by anything else but the
/// panel layout, where a placed device has its tag too.
fn changed_data(was: &Project, now: &Project) -> Option<HashSet<String>> {
    let mut same = now.clone();
    (same.devices, same.strips, same.plugs, same.plc_cards) = (was.devices.clone(), was.strips.clone(), was.plugs.clone(), was.plc_cards.clone());
    (same.layout, same.names) = (was.layout.clone(), was.names.clone());
    if same != *was {
        return None;
    }
    let mut tags = HashSet::new();
    changed_rows(&was.devices, &now.devices, &mut tags);
    changed_rows(&was.strips, &now.strips, &mut tags);
    changed_rows(&was.plugs, &now.plugs, &mut tags);
    changed_rows(&was.plc_cards, &now.plc_cards, &mut tags);
    if was.names != now.names {
        for (a, b) in [(&was.names, &now.names), (&now.names, &was.names)] {
            tags.extend(a.iter().filter(|(tag, id)| b.get(tag.as_str()) != Some(*id)).map(|(tag, _)| tag.clone()));
        }
    }
    Some(tags)
}

fn changed_rows<T: PartialEq>(was: &ByDevice<T>, now: &ByDevice<T>, tags: &mut HashSet<String>) {
    if was == now {
        return;
    }
    let other = |a: &T, b: Option<&T>| !b.is_some_and(|b| std::ptr::eq(a, b) || a == b);
    tags.extend(was.iter().filter(|(tag, row)| other(row, now.get(tag.as_str()))).map(|(tag, _)| tag.clone()));
    tags.extend(now.iter().filter(|(tag, _)| !was.contains_key(tag.as_str())).map(|(tag, _)| tag.clone()));
}

/// All a tag has to do with what its symbol is in the calculations of phases and potentials: the function a further placement
/// shows ([`Project::function_of`]) and whether the device only isolates.
fn calculated(prj: &Project, (page, sym): (usize, usize)) -> (u64, bool) {
    let s = &prj.pages[page].symbols[sym];
    (prj.function_of(s).id, sizing::isolates_only(prj, &s.tag))
}

#[cfg(test)]
thread_local! {
    /// The strips and the rows of connections made on this thread, not kept.
    pub(super) static MADE: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

#[cfg(test)]
mod tests;
