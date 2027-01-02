//! Offline numbering of device tags and pages (in the spirit of EPLAN's "Number
//! devices" and "Renumber pages"). Device tags are numbered per structure and
//! identifying letter in schematic order (page, column by column or row by row) after a
//! format such as `letter & n` (`-K1`), `letter & page & column` (`-K34`) or the
//! NFPA style `page & column & letter` (`-34CR`); the device keeps its structure, and
//! everything that refers to its tag follows (see [`ops::rename_device`]). Pages are
//! numbered with a start value and step, optionally restarting per structure and
//! keeping sub-pages (`3.a`); in every section counting starts again after the
//! section's number (`2.3.1`), the sections themselves can be numbered 1, 2, 3 …
//! The device formats are those of the tags given on placement ([`crate::allocation::TagFormat`]),
//! expressions of the format language (`pad_digits(page, 2)` writes page 9 as `09`; the syntax
//! `{letter}{n}` of older versions is still read), and every tag a run gives is marked as given
//! automatically.

use crate::allocation::{TagFormat, DEVICE};
use crate::geom::P;
use crate::index::{Index, Loc};
use crate::model::Project;
use crate::ops;
use crate::sections;
use crate::structure::{self, Dt};
use openecraft_i18n::tr_fmt;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Formats offered for device tags: (format, example).
pub const DEVICE_FORMATS: [(&str, &str); 5] = [
    ("letter & n", "-K1"),
    ("letter & page & \".\" & n", "-K3.1"),
    ("letter & page & column", "-K34"),
    ("page & column & letter", "-34K"),
    ("letter & pad_digits(page, 2) & \".\" & column & row", "-K03.4B"),
];

/// Settings of the device numbering.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceNumbering {
    /// An expression of the format language ([`TagFormat`]): `letter`: identifying letter(s), `n`:
    /// counter, `page`: page name, `column` / `row`: where the device's main function stands;
    /// `pad_digits(page, 2)`: at least two digits.
    pub format: String,
    pub start: u32,
    pub step: u32,
    /// Only devices whose main function is on these pages (indices); empty = all.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<usize>,
    /// Only these identifying letters (e.g. `K`, `Q`); empty = all.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub letters: Vec<String>,
    /// Terminal strips, plugs and PLC cards keep their tags.
    pub skip_terminals: bool,
    /// Counts row by row (left to right, then down) instead of column by column.
    pub by_rows: bool,
    /// Only the devices whose tag is to be numbered later (`-K1?`), terminal strips, plugs and PLC cards too; all
    /// others keep their tags.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub only_open: bool,
    /// Only these devices, by tag; empty = all.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub devices: BTreeSet<String>,
    /// Only the devices of this structure and of what lies below it, as entered ([`Dt::filter`]); empty = all.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub structure: String,
    /// One counter for the devices of different identifying letters (`-K1`, `-KT2`) instead of one per letter.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub group: bool,
    /// The devices without a tag get one too ([`untagged`]), also with [`Self::only_open`].
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub untagged: bool,
    /// Tags given by hand in the preview, by the tag of the device, in place of the one the numbering gives. The other
    /// devices are counted as without them.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub tags: BTreeMap<String, String>,
}

impl Default for DeviceNumbering {
    fn default() -> Self {
        DeviceNumbering {
            format: DEVICE_FORMATS[0].0.into(),
            start: 1,
            step: 1,
            pages: Vec::new(),
            letters: Vec::new(),
            skip_terminals: true,
            by_rows: false,
            only_open: false,
            devices: BTreeSet::new(),
            structure: String::new(),
            group: false,
            untagged: false,
            tags: BTreeMap::new(),
        }
    }
}

pub use crate::structure::letters_of;


/// Where a device is numbered from: its first main function, otherwise its first
/// other function (terminal, PLC point …), otherwise its first auxiliary function.
fn anchor(prj: &Project, idx: &Index, tag: &str, by_rows: bool) -> Option<Loc> {
    let d = idx.devices.get(tag)?;
    let first = |v: &[Loc]| v.iter().min_by(|a, b| key(prj, a.page, a.pos, by_rows).cmp(&key(prj, b.page, b.pos, by_rows))).copied();
    first(&d.mains).or_else(|| first(&d.others)).or_else(|| first(&d.auxs))
}

/// Schematic order: page, column, top to bottom, left to right; by rows: page, row, left to right, top to bottom.
type Order = (usize, usize, i64, i64);

fn key(prj: &Project, page: usize, pos: P, by_rows: bool) -> Order {
    let frame = crate::frame::of_page(prj, page);
    let (x, y) = ((pos.x * 10.0) as i64, (pos.y * 10.0) as i64);
    if by_rows {
        return (page, frame.row_index(pos), x, y);
    }
    (page, frame.column_index(pos), y, x)
}

/// Where a device to number stands.
struct Place {
    page: usize,
    pos: P,
    untagged: Option<Untagged>,
}

/// A device without a tag: its main function with its letters, and the structure its tag goes to.
struct Untagged {
    id: u64,
    letter: String,
    scope: Dt,
}

/// The main functions without a tag on the analysed pages, by page index and id: devices whose tag is still to be
/// given. One drawn without a tag on a single-line or overview page is none.
pub fn untagged(prj: &Project) -> Vec<(usize, u64)> {
    let on = |(i, pg): (usize, &'_ crate::model::Page)| pg.symbols.iter().filter(|s| s.tag.is_empty() && !s.auxiliary && !s.is_cable_symbol() && crate::placements::draws_main(prj, s) && !letter_of(prj, s).is_empty()).map(|s| (i, s.id)).collect::<Vec<_>>();
    prj.pages.iter().enumerate().filter(|(_, pg)| prj.analysed(pg)).flat_map(on).collect()
}

fn letter_of(prj: &Project, s: &crate::model::SymbolInst) -> String {
    prj.symbol(&s.sym).map(|d| crate::letter_codes::letter(prj, &d)).unwrap_or_default()
}

/// A device a run numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct PlannedDevice {
    /// Empty for a device without a tag ([`Self::untagged`]).
    pub old: String,
    /// The same as `old` when the device has its number already.
    pub new: String,
    /// Why the device cannot get the tag `new`: it is none, or another device has it then too.
    pub problem: Option<String>,
    /// The page (index) and the id of the main function of a device without a tag.
    pub untagged: Option<(usize, u64)>,
}

/// The new tags of the devices the settings cover: (old, new), only changed ones, in
/// schematic order; the old one of a device without a tag is empty (see [`device_plan`]).
pub fn plan_devices(prj: &Project, opts: &DeviceNumbering) -> Vec<(String, String)> {
    device_plan(prj, opts).into_iter().filter(|d| d.new != d.old).map(|d| (d.old, d.new)).collect()
}

/// The devices the settings cover with their new tags, in schematic order. Devices with a function on a
/// released page are left out; a format or a structure that cannot be read ([`TagFormat::parse`],
/// [`Dt::filter`]) covers none. A device without a tag is none of [`DeviceNumbering::devices`].
pub fn device_plan(prj: &Project, opts: &DeviceNumbering) -> Vec<PlannedDevice> {
    let (Ok(format), Ok(within)) = (TagFormat::parse(&opts.format), Dt::filter(&opts.structure)) else { return Vec::new() };
    let idx = Index::build(prj);
    let locked: HashSet<&str> = prj.pages.iter().filter(|pg| pg.locked).flat_map(|pg| pg.symbols.iter().map(|s| s.tag.as_str())).collect();
    let terminal = |tag: &str| {
        prj.strips.contains_key(tag)
            || prj.plugs.contains_key(tag)
            || prj.plc_cards.contains_key(tag)
            || idx.devices.get(tag).is_some_and(|d| d.mains.is_empty() && !d.others.is_empty())
    };
    let mut todo: Vec<(Order, String, Place)> = Vec::new();
    let mut keep: HashSet<String> = HashSet::new();
    // The letters of the devices that count with the others but keep their tags: their numbers are taken too.
    let mut beside: BTreeSet<String> = BTreeSet::new();
    for tag in idx.devices.keys() {
        let dt = Dt::parse(tag);
        let letters = letters_of(&dt.name).filter(|l| opts.letters.is_empty() || opts.letters.iter().any(|x| x.eq_ignore_ascii_case(l)));
        let covered = anchor(prj, &idx, tag, opts.by_rows).filter(|l| {
            letters.is_some()
                && (opts.pages.is_empty() || opts.pages.contains(&l.page))
                && (opts.devices.is_empty() || opts.devices.contains(tag))
                && within.as_ref().is_none_or(|w| w.accepts(&dt))
                && !locked.contains(tag.as_str())
                && (!opts.only_open || structure::is_open_tag(tag))
                && !(opts.skip_terminals && !opts.only_open && terminal(tag))
        });
        match covered {
            Some(l) => todo.push((key(prj, l.page, l.pos, opts.by_rows), tag.clone(), Place { page: l.page, pos: l.pos, untagged: None })),
            None => {
                if opts.group && !(opts.skip_terminals && terminal(tag)) {
                    beside.extend(letters);
                }
                keep.insert(tag.clone());
            }
        }
    }
    // Cables and harnesses share the tag space, devices that are not placed (or not
    // on analysed pages) keep their tags.
    keep.extend(prj.cables.iter().map(|c| c.tag.clone()));
    keep.extend(prj.harnesses.iter().map(|h| h.tag.clone()));
    let moving: HashSet<&str> = todo.iter().map(|t| t.1.as_str()).collect();
    keep.extend(prj.unplaced_tags().filter(|t| !moving.contains(t)).map(String::from));
    keep.extend(prj.all_tags().into_iter().filter(|t| !moving.contains(t.as_str())));
    let bare = if opts.untagged && opts.devices.is_empty() { untagged(prj) } else { Vec::new() };
    // One shown on a released page too stays as it is, as a device with a tag does.
    let released: HashSet<u64> = prj.pages.iter().filter(|p| p.locked).flat_map(|p| &p.symbols).filter(|s| s.is_placement()).map(|s| s.function).collect();
    for (page, id) in bare.into_iter().filter(|(page, id)| !prj.pages[*page].locked && !released.contains(id) && (opts.pages.is_empty() || opts.pages.contains(page))) {
        let Some(s) = prj.pages[page].symbols.iter().find(|s| s.id == id) else { continue };
        let letter = letter_of(prj, s);
        let scope = structure::scope(&prj.pages[page], s.pos);
        if (opts.letters.is_empty() || opts.letters.iter().any(|x| x.eq_ignore_ascii_case(&letter))) && within.as_ref().is_none_or(|w| w.accepts(&scope)) {
            todo.push((key(prj, page, s.pos, opts.by_rows), String::new(), Place { page, pos: s.pos, untagged: Some(Untagged { id, letter, scope }) }));
        }
    }
    todo.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    // Counted in u64: a start near the largest u32 cannot overflow.
    let step = u64::from(opts.step.max(1));
    let mut counters: BTreeMap<String, u64> = BTreeMap::new();
    let mut used = keep.clone();
    let mut out: Vec<PlannedDevice> = Vec::new();
    for (_, tag, loc) in todo {
        let (dt, letter) = match &loc.untagged {
            Some(u) => (u.scope.clone(), u.letter.clone()),
            None => {
                let dt = Dt::parse(&tag);
                let letter = letters_of(&dt.name).unwrap_or_default();
                (dt, letter)
            }
        };
        let frame = crate::frame::of_page(prj, loc.page);
        // A rung numbered after the page names the page itself.
        let page = if crate::frame::rung_names_page(prj, loc.page, loc.pos) { "" } else { prj.pages[loc.page].name.as_str() };
        let (column, row) = (crate::frame::column_of(prj, loc.page, loc.pos), frame.row_of(loc.pos));
        let filled = format.fill(&letter, page, &column, &row);
        let base = filled.head;
        let make = |dt: &Dt, name: String| Dt { name: format!("-{name}"), ..dt.clone() }.tag();
        let numbered = |letter: &str, n: u64| {
            let f = format.fill(letter, page, &column, &row);
            f.counter.map(|(digits, after)| make(&dt, format!("{}{n:0digits$}{after}", f.head)))
        };
        let new = if let Some((digits, after)) = filled.counter {
            // The counter of a group is the one of the format without the letters.
            let shared = opts.group.then(|| format.fill("", page, &column, &row)).and_then(|f| Some((f.head, f.counter?.1)));
            let (head, tail) = shared.as_ref().map_or((&base, &after), |(head, tail)| (head, tail));
            let c = counters.entry(format!("{}{head}{{n}}{tail}", dt.structure())).or_insert(opts.start.into());
            loop {
                let n = *c;
                let t = make(&dt, format!("{base}{n:0digits$}{after}"));
                *c += step;
                if !used.contains(&t) && !beside.iter().any(|l| numbered(l, n).is_some_and(|t| keep.contains(&t))) {
                    break t;
                }
            }
        } else {
            let plain = make(&dt, base.clone());
            if used.contains(&plain) {
                (2..).map(|k| make(&dt, format!("{base}.{k}"))).find(|t| !used.contains(t)).unwrap_or(plain)
            } else {
                plain
            }
        };
        used.insert(new.clone());
        let new = opts.tags.get(&tag).filter(|_| loc.untagged.is_none()).map_or(new, |own| own.trim().to_string());
        out.push(PlannedDevice { old: tag, new, problem: None, untagged: loc.untagged.map(|u| (loc.page, u.id)) });
    }
    if out.iter().any(|d| opts.tags.contains_key(&d.old)) {
        mark_problems(&mut out, &keep, &opts.tags);
    }
    out
}

/// Marks the devices of `plan` whose new tag is none or is one of `keep` or of another device of the plan. Only tags
/// given by hand (`own`) can be so: the numbering gives each once.
fn mark_problems(plan: &mut [PlannedDevice], keep: &HashSet<String>, own: &BTreeMap<String, String>) {
    let mut times: HashMap<String, usize> = HashMap::new();
    for d in plan.iter() {
        *times.entry(d.new.clone()).or_default() += 1;
    }
    for d in plan {
        let wrong = if own.contains_key(&d.old) && d.new != d.old { ops::check_renamed_tag(&d.old, &d.new).err() } else { None };
        d.problem = wrong
            .or_else(|| keep.contains(&d.new).then(|| tr_fmt!("Device {} already exists", d.new)))
            .or_else(|| (times[&d.new] > 1).then(|| tr_fmt!("Two devices of this run would get the tag {}", d.new)));
    }
}

/// The devices and cables whose tags are still to be numbered, in natural order, each with the page and the id of its
/// first symbol.
pub fn open_tags(prj: &Project) -> Vec<(String, Option<(usize, u64)>)> {
    let places: BTreeMap<&str, (usize, u64)> = prj.pages.iter().enumerate().rev().flat_map(|(i, pg)| pg.symbols.iter().rev().map(move |s| (s.tag.as_str(), (i, s.id)))).collect();
    let mut tags: Vec<String> = prj.all_tags().into_iter().chain(prj.unplaced_tags().map(String::from)).chain(prj.cables.iter().map(|c| c.tag.clone())).filter(|t| crate::structure::is_open_tag(t)).collect();
    tags.sort_by(|a, b| crate::model::natural_cmp(a, b));
    tags.dedup();
    tags.into_iter().map(|tag| (tag.clone(), places.get(tag.as_str()).copied())).collect()
}

/// Renumbers the devices (see [`device_plan`]); returns the renamed ones. Every new tag is
/// marked as given automatically, but for those given by hand. A plan with a problem renames none.
pub fn renumber_devices(prj: &mut Project, opts: &DeviceNumbering) -> Vec<(String, String)> {
    let mut plan = device_plan(prj, opts);
    if plan.iter().any(|d| d.problem.is_some()) {
        return Vec::new();
    }
    plan.retain(|d| d.new != d.old);
    // Through temporary tags, so that swapped tags do not merge two devices.
    for (i, p) in plan.iter().enumerate().filter(|(_, p)| p.untagged.is_none()) {
        ops::rename_device(prj, &p.old, &format!("\u{1}{i}"));
    }
    for (i, p) in plan.iter().enumerate() {
        match p.untagged {
            Some((page, id)) => {
                // Its further placements show the same device.
                let shows = |s: &crate::model::SymbolInst| s.id == id || s.is_placement() && s.function == id;
                let pages: Vec<usize> = (0..prj.pages.len()).filter(|i| *i == page || prj.pages[*i].symbols.iter().any(shows)).collect();
                for i in pages {
                    prj.pages[i].symbols.iter_mut().filter(|s| shows(s)).for_each(|s| s.set_tag(p.new.clone()));
                }
            }
            None => ops::rename_device(prj, &format!("\u{1}{i}"), &p.new),
        }
        if p.untagged.is_some() || !opts.tags.contains_key(&p.old) {
            prj.numbering.record(DEVICE, &p.new, &p.new, None);
        }
    }
    plan.into_iter().map(|p| (p.old, p.new)).collect()
}

/// Settings of the page numbering.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageNumbering {
    pub start: u32,
    pub step: u32,
    /// Counting starts again on every page whose structure differs from the page
    /// before.
    pub per_structure: bool,
    /// Pages with a suffix (`3.a`, `3.1`) stay sub-pages of the page before.
    pub subpages: bool,
    /// The sections are numbered 1, 2, 3 … on every level first.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sections: bool,
    /// Only these pages (indices); empty = all.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<usize>,
}

impl Default for PageNumbering {
    fn default() -> Self {
        PageNumbering { start: 1, step: 1, per_structure: false, subpages: true, sections: false, pages: Vec::new() }
    }
}

/// New page names: (page index, new name) of the pages that change. Released pages
/// keep their name, and their sub-pages stay below it.
pub fn plan_pages(prj: &Project, opts: &PageNumbering) -> Vec<(usize, String)> {
    let step = u64::from(opts.step.max(1));
    let renumbered = if opts.sections { sections::renumbered(prj) } else { Default::default() };
    let mut n: Option<u64> = None;
    // The page the sub-pages that follow belong to, by its new name; a released one keeps its own.
    let mut parent = String::new();
    let mut structure_before: Option<String> = None;
    let mut section_before: Option<u64> = None;
    let mut out = Vec::new();
    for (i, pg) in prj.pages.iter().enumerate() {
        if !opts.pages.is_empty() && !opts.pages.contains(&i) {
            continue;
        }
        let s = prj.page_designation(pg);
        let section = sections::of_page(prj, i);
        if (opts.per_structure && structure_before.as_ref().is_some_and(|b| *b != s)) || section_before.is_some_and(|b| b != section) {
            n = None;
        }
        structure_before = Some(s);
        section_before = Some(section);
        let prefix = match renumbered.get(&section) {
            Some(full) => sections::prefix_of(prj, full),
            None => sections::prefix(prj, section),
        };
        let suffix = sections::local_name(prj, i).split_once('.').map(|(_, x)| x).filter(|x| !x.is_empty());
        let name = match (opts.subpages, suffix, n) {
            (true, Some(sfx), Some(_)) => format!("{parent}.{sfx}"),
            _ => {
                let next = n.map_or(opts.start.into(), |c| c + step);
                n = Some(next);
                parent = match (pg.locked, suffix) {
                    (false, _) => format!("{prefix}{next}"),
                    (true, Some(sfx)) if opts.subpages => pg.name.strip_suffix(&format!(".{sfx}")).unwrap_or(&pg.name).to_string(),
                    (true, _) => pg.name.clone(),
                };
                match (opts.subpages, suffix) {
                    (true, Some(sfx)) => format!("{parent}.{sfx}"),
                    _ => format!("{prefix}{next}"),
                }
            }
        };
        if name != pg.name && !pg.locked {
            out.push((i, name));
        }
    }
    out
}

/// Renumbers the pages (and the sections, see [`sections::renumber`]); returns how
/// many pages were renamed. The new name of each is marked as given automatically.
pub fn renumber_pages(prj: &mut Project, opts: &PageNumbering) -> usize {
    let before: Vec<String> = prj.pages.iter().map(|p| p.name.clone()).collect();
    if opts.sections {
        sections::renumber(prj);
    }
    for (i, name) in plan_pages(prj, opts) {
        prj.pages[i].name = name;
    }
    let renamed: Vec<usize> = (0..before.len()).filter(|&i| prj.pages[i].name != before[i]).collect();
    renamed.iter().for_each(|&i| prj.page_number_given(i));
    renamed.len()
}

#[cfg(test)]
mod tests;
