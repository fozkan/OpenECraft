//! Numbering of the cables (roadmap F09.8): new tags per structure and identifying letters in
//! the order of the drawing, with a start value and an increment.

use crate::model::*;
use crate::netlist::Connection;
use crate::structure::{is_open_tag, letters_of, Dt};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The settings of a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub start: u32,
    pub step: u32,
    /// Only the cables whose tag has a question mark and those that share theirs are numbered.
    pub keep_existing: bool,
    /// The identifying letters of each cable stay (`WB`); otherwise all take those of the project.
    pub keep_letters: bool,
    /// Cables made by hand are numbered before the generated ones.
    pub manual_first: bool,
    /// Cables between the same two devices are numbered one after another.
    pub by_ends: bool,
    /// Only these cables; empty: all.
    pub only: BTreeSet<String>,
}

impl Default for Options {
    fn default() -> Self {
        Options { start: 1, step: 1, keep_existing: false, keep_letters: true, manual_first: false, by_ends: false, only: BTreeSet::new() }
    }
}

/// Page, column of the drawing from the left, from the top; a cable that is not drawn comes last.
type Place = (usize, i64, i64);

const NOWHERE: Place = (usize::MAX, 0, 0);

/// Where each cable is drawn first (its definition line, else its first connection), and the
/// devices its first connection joins.
fn places(prj: &Project, conns: &[Connection]) -> HashMap<String, (Place, (String, String))> {
    let at = |page: usize, q: crate::geom::P| (page, (q.x * 10.0) as i64, (q.y * 10.0) as i64);
    let mut lines: HashMap<&str, Place> = HashMap::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        for d in &pg.cable_defs {
            let place = lines.entry(&d.cable).or_insert(NOWHERE);
            *place = (*place).min(at(pi, d.a)).min(at(pi, d.b));
        }
    }
    let mut out: HashMap<String, (Place, (String, String))> = HashMap::new();
    for c in conns.iter().filter(|c| !c.cable.is_empty()) {
        let place = at(c.a.page, c.a.world(prj).unwrap_or_default());
        let tag = |p: crate::netlist::PinRef| prj.pages[p.page].symbols[p.sym].tag.clone();
        let (a, b) = (tag(c.a), tag(c.b));
        let ends = if a < b { (a, b) } else { (b, a) };
        let entry = out.entry(c.cable.clone()).or_insert((NOWHERE, Default::default()));
        if (place, &ends) < (entry.0, &entry.1) {
            *entry = (place, ends);
        }
    }
    for (tag, place) in lines {
        out.entry(tag.to_string()).or_default().0 = place;
    }
    out
}

/// What a run gives the cables.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// The cables that get another tag: id, old and new one.
    pub renamed: Vec<(u64, String, String)>,
    /// Cables to be numbered that keep their tag, as they belong to released pages ([`crate::ops::released_cables`]).
    pub released: Vec<String>,
}

/// The new tags of the cables. `conns`: the connections of the project.
pub fn plan(prj: &Project, conns: &[Connection], o: &Options) -> Plan {
    let places = places(prj, conns);
    let place = |c: &Cable| places.get(&c.tag).cloned().unwrap_or((NOWHERE, Default::default()));
    let mut times: HashMap<&str, usize> = HashMap::new();
    for c in &prj.cables {
        *times.entry(&c.tag).or_default() += 1;
    }
    let numbered = |c: &&Cable| {
        (o.only.is_empty() || o.only.contains(&c.tag)) && (!o.keep_existing || is_open_tag(&c.tag)) && times[c.tag.as_str()] == 1
    };
    let fixed = crate::ops::released_cables(prj);
    let (released, mut todo): (Vec<&Cable>, Vec<&Cable>) = prj.cables.iter().filter(numbered).partition(|c| fixed.contains(&c.tag));
    // Where the first cable between two devices is.
    let mut first: BTreeMap<(String, String), Place> = BTreeMap::new();
    for c in &todo {
        let (at, ends) = place(c);
        let p = first.entry(ends).or_insert(at);
        *p = (*p).min(at);
    }
    todo.sort_by_key(|c| {
        let (at, ends) = place(c);
        let group = if o.by_ends && !ends.0.is_empty() { (first[&ends], ends) } else { (at, Default::default()) };
        (o.manual_first && c.generated, group, at, c.id)
    });
    // A tag an ordinary device has too stays taken: only the cable that has it may keep it.
    let own: HashMap<&str, &str> = todo.iter().map(|c| (c.tag.as_str(), "")).collect();
    let shared = crate::ops::ordinary_device_tags(prj, &own);
    let moving: HashSet<&str> = own.keys().copied().filter(|t| !shared.contains(t)).collect();
    let mut used: HashSet<String> = prj.all_tags().into_iter().chain(prj.unplaced_tags().map(String::from)).filter(|t| !moving.contains(t.as_str())).collect();
    used.extend(prj.cables.iter().map(|c| &c.tag).chain(prj.harnesses.iter().map(|h| &h.tag)).filter(|t| !moving.contains(t.as_str())).cloned());
    let letters = crate::letter_codes::letter_for(prj, Some("cable"), "W");
    let mut counters: HashMap<String, u64> = HashMap::new();
    let mut out = Plan { released: released.iter().map(|c| c.tag.clone()).collect(), ..Default::default() };
    for c in todo {
        let dt = Dt::parse(&c.tag);
        let own = o.keep_letters.then(|| letters_of(&dt.name.replace('?', ""))).flatten();
        let head = Dt { name: format!("-{}", own.unwrap_or_else(|| letters.clone())), ..dt }.tag();
        let n = counters.entry(head.clone()).or_insert(o.start.into());
        let new = loop {
            let tag = format!("{head}{n}");
            *n += u64::from(o.step.max(1));
            if used.insert(tag.clone()) || (tag == c.tag && shared.contains(tag.as_str())) {
                break tag;
            }
        };
        if new != c.tag {
            out.renamed.push((c.id, c.tag.clone(), new));
        }
    }
    out
}

/// Gives the cables the tags of a [`plan`]; tags may change places.
pub fn apply(prj: &mut Project, plan: &Plan) {
    crate::ops::retag_cables(prj, &plan.renamed);
    for (_, _, new) in &plan.renamed {
        prj.numbering.record(crate::model::allocation::DEVICE, new, new, None);
    }
}
