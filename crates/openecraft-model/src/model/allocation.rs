//! The counters of automatic values and the tag formats of new devices (roadmap 2.31,
//! `docs/architecture/operations.md#allocation`): the data of the module `allocation`, which gives
//! the values. Counters are kept per group and scope key, preview their next value and reuse freed
//! values when they fill gaps; the values a step gives are kept until the engine makes each an
//! `TypedOp::Allocate`, the mark of a value given automatically. A counter of a tag in a structure is kept under
//! the ids of the structure's rows ([`scope_by_ids`]), so that renaming a level keeps it.

use std::collections::{BTreeMap, BTreeSet};

use super::structure::{Aspect, Dt, Structures};
use crate::symbols::{Func, SymbolDef, DEVICE_BOX};

use openecraft_i18n::{tr, tr_fmt};
use serde::{Deserialize, Serialize};


/// The group of device tags.
pub const DEVICE: &str = "device";

/// The group of page numbers. They have no counter: the next one is found among the pages (`crate::sections`), and the
/// scope of a mark is the id of its page, as several pages can have one name.
pub const PAGE: &str = "page";

/// Whether a freed value is given again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reuse {
    /// Never: the counter goes on after the highest value it gave.
    #[default]
    Never,
    /// The lowest free value is given (the gaps deleted or renamed objects left).
    FillGaps,
}

/// A value given automatically by the step being made (not stored): the engine makes it an `Allocate` op.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Given {
    pub group: String,
    pub scope: String,
    pub value: String,
    /// Where the counter of the scope stands after it.
    pub next: Option<u64>,
}

/// The counters of the project: the next number by group and scope key.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Numbering {
    pub counters: BTreeMap<String, BTreeMap<String, u64>>,
    /// The values given automatically since the last step (never stored, never compared).
    #[serde(skip)]
    pub given: Vec<Given>,
}

impl PartialEq for Numbering {
    fn eq(&self, other: &Numbering) -> bool {
        self.counters == other.counters
    }
}

impl Numbering {
    pub fn is_empty(&self) -> bool {
        self.counters.is_empty()
    }

    /// Where the counter of `group` and `scope` stands; `None`: it gave nothing yet.
    pub fn counter(&self, group: &str, scope: &str) -> Option<u64> {
        self.counters.get(group)?.get(scope).copied()
    }

    /// Puts the counter of `group` and `scope` at `next` (`None` takes it away).
    pub fn set_counter(&mut self, group: &str, scope: &str, next: Option<u64>) {
        match next {
            Some(n) => {
                self.counters.entry(group.to_string()).or_default().insert(scope.to_string(), n);
            }
            None => {
                if let Some(g) = self.counters.get_mut(group) {
                    g.remove(scope);
                    if g.is_empty() {
                        self.counters.remove(group);
                    }
                }
            }
        }
    }

    /// Takes over the counters of `other` that stand further (a merge: no value either side gave is given again).
    pub fn merge(&mut self, other: &Numbering) {
        for (group, scopes) in &other.counters {
            for (scope, next) in scopes {
                if self.counter(group, scope).is_none_or(|n| n < *next) {
                    self.set_counter(group, scope, Some(*next));
                }
            }
        }
    }

    /// The number `counter` gives next, nothing changes: with [`Reuse::FillGaps`] the lowest free one from its start,
    /// otherwise the first free one after where the counter stands (after the highest in use when it gave nothing yet).
    /// A number is free when no name of `names` and no value given in this step has it.
    pub fn preview<'n>(&self, counter: &Counter, names: impl IntoIterator<Item = &'n str>) -> u64 {
        let scope = counter.scope();
        let mut used: BTreeSet<u64> = names.into_iter().filter_map(|t| counter.number(t)).collect();
        used.extend(self.given.iter().filter(|g| g.group == counter.group && g.scope == scope).filter_map(|g| counter.number(&g.value)));
        let step = counter.step.max(1);
        let mut n = match counter.reuse {
            Reuse::FillGaps => counter.start,
            // A counter still under its text (its rows came after it) counts too.
            Reuse::Never => match [scope, counter.pattern()].iter().filter_map(|s| self.counter(&counter.group, s)).max() {
                Some(next) => next.max(counter.start),
                None => used.last().map_or(counter.start, |m| (m + step).max(counter.start)),
            },
        };
        while used.contains(&n) {
            n += step;
        }
        n
    }

    /// Files the counters kept under the text of a structure (`=A1-K{n}`, as written before) under the ids of its rows
    /// (`@=12-K{n}`) where every level has one, keeping the further of two that meet. Changes nothing when all are.
    pub fn key_by_ids(&mut self, structures: &Structures) -> bool {
        let mut any = false;
        for scopes in self.counters.values_mut() {
            let moved: Vec<(String, String)> = scopes.keys().filter_map(|s| scope_by_ids(structures, s).map(|k| (s.clone(), k))).collect();
            any |= !moved.is_empty();
            for (old, new) in moved {
                let Some(next) = scopes.remove(&old) else { continue };
                let n = scopes.entry(new).or_insert(next);
                *n = (*n).max(next);
            }
        }
        any
    }

    /// The ids of the structure rows the counters are kept under: the rows stay while a counter names them, so that
    /// an identifier no longer used keeps its counter when it comes back.
    pub fn row_ids(&self) -> BTreeSet<u64> {
        self.counters.values().flat_map(|scopes| scopes.keys()).flat_map(|k| scope_ids(k)).collect()
    }

    /// Moves the counters of the rows that went into another one (`joined`: the row that went, the one it joined, as
    /// [`Structures::rename_rows`] gives them) to that one, keeping the further of two that meet.
    pub fn join_rows(&mut self, joined: &[(u64, u64)]) {
        if joined.is_empty() {
            return;
        }
        let to = |id: u64| joined.iter().find(|(gone, _)| *gone == id).map_or(id, |(_, kept)| *kept);
        for scopes in self.counters.values_mut() {
            let moved: Vec<(String, String)> = scopes.keys().filter_map(|k| Some((k.clone(), map_ids(k, to)?))).filter(|(a, b)| a != b).collect();
            for (old, new) in moved {
                let Some(next) = scopes.remove(&old) else { continue };
                let n = scopes.entry(new).or_insert(next);
                *n = (*n).max(next);
            }
        }
    }

    /// Gives the next value of `counter` ([`Numbering::preview`]) and marks it as given automatically.
    pub fn allocate<'n>(&mut self, counter: &Counter, names: impl IntoIterator<Item = &'n str>) -> String {
        let n = self.preview(counter, names);
        let value = counter.value(n);
        self.record(&counter.group, &counter.scope(), &value, Some(n + counter.step.max(1)));
        value
    }

    /// Marks `value` as given automatically in `scope` of `group`; the counter moves on to `next` (it never goes back).
    pub fn record(&mut self, group: &str, scope: &str, value: &str, next: Option<u64>) {
        if let Some(n) = next {
            let n = self.counter(group, scope).map_or(n, |c| c.max(n));
            self.set_counter(group, scope, Some(n));
        }
        self.given.push(Given { group: group.into(), scope: scope.into(), value: value.into(), next: self.counter(group, scope) });
    }

    /// Marks the name `name` of the page `id` as given automatically, in place of a mark this step gave it before.
    pub(crate) fn mark_page(&mut self, id: u64, name: &str) {
        self.unmark_page(id);
        self.record(PAGE, &id.to_string(), name, None);
    }

    /// Takes back the mark this step gave the page `id`; whether there was one.
    pub(crate) fn unmark_page(&mut self, id: u64) -> bool {
        let (scope, n) = (id.to_string(), self.given.len());
        self.given.retain(|g| g.group != PAGE || g.scope != scope);
        self.given.len() < n
    }

    /// Marks the tag `tag`, found without a counter, as given automatically; no counter moves.
    pub fn mark_tag(&mut self, tag: &str) {
        self.record(DEVICE, tag, tag, None);
    }
}

/// The first character of a scope key that writes its structure by the ids of the rows.
const BY_ID: char = '@';

/// The scope key of the pattern `pattern` (`=A1+CAB1-K{n}`) with its structure, the text before the last `-` ahead of
/// the counter, written by the ids of the rows of its levels (`@=12+15-K{n}`), so that a rename of a level changes
/// nothing; `None` without a structure, when a level has no row yet or when it is one already.
pub fn scope_by_ids(structures: &Structures, pattern: &str) -> Option<String> {
    let head = pattern.split("{n}").next()?;
    let (structure, rest) = pattern.split_at(head.rfind('-')?);
    let dt = Dt::parse_structure(structure);
    if structure.is_empty() || structure.starts_with(BY_ID) || dt.structure() != structure {
        return None;
    }
    let mut key = String::from(BY_ID);
    for a in Aspect::ALL.into_iter().filter(|a| !dt.get(*a).is_empty()) {
        let id = structures.segment(a, dt.get(a)).map(|row| row.id).filter(|id| *id != 0)?;
        key.push_str(&a.format(&id.to_string()));
    }
    Some(key + rest)
}

/// The structure of a scope key by ids (`=12+15` of `@=12+15-K{n}`); none for a key of text.
fn id_structure(key: &str) -> Option<&str> {
    let rest = key.strip_prefix(BY_ID)?;
    let head = rest.split("{n}").next()?;
    Some(&rest[..head.rfind('-')?])
}

/// The ids of the rows a scope key names (12 and 15 of `@=12+15-K{n}`).
pub fn scope_ids(key: &str) -> Vec<u64> {
    id_structure(key).map_or_else(Vec::new, |s| s.split(|c: char| !c.is_ascii_digit()).filter_map(|d| d.parse().ok()).collect())
}

/// `key` with each id of its structure replaced by `f` of it; none for a key of text.
fn map_ids(key: &str, f: impl Fn(u64) -> u64) -> Option<String> {
    let structure = id_structure(key)?;
    let mut out = String::from(BY_ID);
    let mut digits = String::new();
    for c in structure.chars().chain([' ']) {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        if !digits.is_empty() {
            out.push_str(&digits.parse().map_or(digits.clone(), |id| f(id).to_string()));
            digits.clear();
        }
        if c != ' ' {
            out.push(c);
        }
    }
    Some(out + &key[1 + structure.len()..])
}

/// A counter of a group: the values `prefix`, number, `suffix`, counted per scope key.
#[derive(Clone, Debug, PartialEq)]
pub struct Counter {
    pub group: String,
    pub prefix: String,
    pub suffix: String,
    /// Least digits of the number (leading zeros).
    pub digits: usize,
    pub start: u64,
    pub step: u64,
    pub reuse: Reuse,
    /// The scope key when it is not the pattern: the structure by the ids of its rows ([`scope_by_ids`]).
    pub key: Option<String>,
}

impl Counter {
    /// The pattern of the values (`=A1-K{n}`).
    pub fn pattern(&self) -> String {
        format!("{}{{n}}{}", self.prefix, self.suffix)
    }

    /// The scope key the counter is kept under: [`Counter::key`], else the pattern.
    pub fn scope(&self) -> String {
        self.key.clone().unwrap_or_else(|| self.pattern())
    }

    pub fn value(&self, n: u64) -> String {
        format!("{}{n:0width$}{}", self.prefix, self.suffix, width = self.digits)
    }

    /// The number of `value` when it has the pattern of the counter.
    pub fn number(&self, value: &str) -> Option<u64> {
        let digits = value.strip_prefix(&self.prefix)?.strip_suffix(&self.suffix)?;
        (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then(|| digits.parse().ok()).flatten()
    }
}

pub use openecraft_base::tag_format::{upgrade, Field, Filled, TagFormat};

/// The tag a function gets when its symbol is placed and neither a tag is given nor one adopted (roadmap F25.8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Insertion {
    /// The next one by the format of the project.
    #[default]
    Number,
    /// One to be numbered later: a free number and `?` (`-K1?`). No counter moves on.
    Later,
    /// None: the device numbering gives it one. Device boxes, terminals, plugs and PLC cards, whose points need their
    /// device, and symbols placed for a part are numbered all the same.
    Empty,
}

impl Insertion {
    pub const ALL: [Insertion; 3] = [Insertion::Number, Insertion::Later, Insertion::Empty];

    pub fn key(self) -> &'static str {
        match self {
            Insertion::Number => "number",
            Insertion::Later => "later",
            Insertion::Empty => "empty",
        }
    }

    fn is_default(&self) -> bool {
        *self == Insertion::default()
    }
}

/// The tags of pasted devices that the target has already (roadmap F25.8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PasteTags {
    /// They are devices of their own with the next free tags.
    #[default]
    New,
    /// They keep their tags: the functions join the device of the target, whose main function, parts
    /// and data stay; a pasted main function of it is an auxiliary one. Cables get tags of their own
    /// all the same, as a core is there only once.
    Keep,
    /// They are devices of their own with a tag to be numbered later: a free number and `?`
    /// (`-K1?`, [`crate::structure::is_open_tag`]). No counter moves on.
    Later,
}

impl PasteTags {
    pub const ALL: [PasteTags; 3] = [PasteTags::New, PasteTags::Keep, PasteTags::Later];
    pub const KEYS: [&'static str; 3] = ["new", "keep", "later"];

    pub fn key(self) -> &'static str {
        match self {
            PasteTags::New => "new",
            PasteTags::Keep => "keep",
            PasteTags::Later => "later",
        }
    }

    pub fn from_key(key: &str) -> Option<PasteTags> {
        PasteTags::ALL.into_iter().find(|t| t.key() == key)
    }

    fn is_default(&self) -> bool {
        *self == PasteTags::default()
    }
}

/// How a paste gives tags: the choice, and whether the groups the project does not number keep theirs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PasteRule {
    pub tags: PasteTags,
    /// The devices of [`DeviceTags::not_numbered`] keep their tags; a choice made for the one paste goes before them.
    pub by_group: bool,
}

impl From<PasteTags> for PasteRule {
    fn from(tags: PasteTags) -> PasteRule {
        PasteRule { tags, by_group: false }
    }
}

/// The groups of devices whose automatic numbering can be switched off (roadmap F25.8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceGroup {
    General,
    Fluid,
    Boxes,
    Terminals,
    Plugs,
    Plc,
}

impl DeviceGroup {
    pub const ALL: [DeviceGroup; 6] = [DeviceGroup::General, DeviceGroup::Fluid, DeviceGroup::Boxes, DeviceGroup::Terminals, DeviceGroup::Plugs, DeviceGroup::Plc];

    pub fn key(self) -> &'static str {
        match self {
            DeviceGroup::General => "general",
            DeviceGroup::Fluid => "fluid",
            DeviceGroup::Boxes => "boxes",
            DeviceGroup::Terminals => "terminals",
            DeviceGroup::Plugs => "plugs",
            DeviceGroup::Plc => "plc",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            DeviceGroup::General => tr("General devices"),
            DeviceGroup::Fluid => tr("Fluid devices"),
            DeviceGroup::Boxes => tr("Device boxes"),
            DeviceGroup::Terminals => tr("Terminal strips"),
            DeviceGroup::Plugs => tr("Plugs"),
            DeviceGroup::Plc => tr("PLC cards"),
        }
    }

    pub fn from_key(key: &str) -> Option<DeviceGroup> {
        DeviceGroup::ALL.into_iter().find(|g| g.key() == key)
    }

    /// The group of a device drawn with the symbol `def`.
    pub fn of(def: &SymbolDef) -> DeviceGroup {
        match def.func {
            _ if def.key == DEVICE_BOX => DeviceGroup::Boxes,
            Func::Terminal => DeviceGroup::Terminals,
            Func::Plug(_) => DeviceGroup::Plugs,
            Func::Plc => DeviceGroup::Plc,
            _ if def.is_fluid() => DeviceGroup::Fluid,
            _ => DeviceGroup::General,
        }
    }

    /// Whether its devices can do without a tag; the points of the others need their device.
    fn untagged(self) -> bool {
        matches!(self, DeviceGroup::General | DeviceGroup::Fluid)
    }
}

/// How the tags of new devices are made (roadmap F25.7 and F25.8).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "StoredTags")]
pub struct DeviceTags {
    /// New devices get their tag by the format; off: identifying letters and a counter per structure (`-K1`).
    pub by_format: bool,
    pub format: String,
    /// Formats of single identifying letters (`Q`), before `format`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub letters: BTreeMap<String, String>,
    pub start: u32,
    pub step: u32,
    pub reuse: Reuse,
    #[serde(skip_serializing_if = "Insertion::is_default")]
    pub insertion: Insertion,
    /// The tags of pasted devices when neither the user nor the command says it.
    #[serde(skip_serializing_if = "PasteTags::is_default")]
    pub paste: PasteTags,
    /// A copy with a tag of its own counts the number before the letters when its tag has one (`-2K5` → `-3K5`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub paste_prefix: bool,
    /// The groups whose devices get no number when they are placed or pasted.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub not_numbered: BTreeSet<DeviceGroup>,
}

/// The settings as stored: formats of the syntax of #952 are converted into expressions when read ([`upgrade`]), in
/// files and in the operations of journals and histories alike.
#[derive(Deserialize)]
#[serde(default)]
struct StoredTags {
    by_format: bool,
    format: String,
    letters: BTreeMap<String, String>,
    start: u32,
    step: u32,
    reuse: Reuse,
    insertion: Insertion,
    paste: PasteTags,
    paste_prefix: bool,
    not_numbered: BTreeSet<DeviceGroup>,
}

impl Default for StoredTags {
    fn default() -> StoredTags {
        let d = DeviceTags::default();
        StoredTags { by_format: d.by_format, format: d.format, letters: d.letters, start: d.start, step: d.step, reuse: d.reuse, insertion: d.insertion, paste: d.paste, paste_prefix: d.paste_prefix, not_numbered: d.not_numbered }
    }
}

impl From<StoredTags> for DeviceTags {
    fn from(s: StoredTags) -> DeviceTags {
        let up = |f: String| upgrade(&f).unwrap_or(f);
        DeviceTags { by_format: s.by_format, format: up(s.format), letters: s.letters.into_iter().map(|(l, f)| (l, up(f))).collect(), start: s.start, step: s.step, reuse: s.reuse, insertion: s.insertion, paste: s.paste, paste_prefix: s.paste_prefix, not_numbered: s.not_numbered }
    }
}

/// The format of tags without position: letters and counter.
pub const PLAIN: &str = "letter & n";

/// The format of tags by position the settings start with: `Q9.2B` for a breaker on page 9, column 2, row B.
pub const BY_PLACE: &str = "letter & page & \".\" & column & row";

impl Default for DeviceTags {
    fn default() -> DeviceTags {
        DeviceTags { by_format: false, format: BY_PLACE.into(), letters: BTreeMap::new(), start: 1, step: 1, reuse: Reuse::Never, insertion: Insertion::Number, paste: PasteTags::New, paste_prefix: false, not_numbered: BTreeSet::new() }
    }
}

impl DeviceTags {
    pub fn is_default(&self) -> bool {
        *self == DeviceTags::default()
    }

    /// The tag a device drawn with `def` gets when it is placed: [`DeviceTags::insertion`], in a group that is not
    /// numbered one that uses up no number. A splice and a device placed for a
    /// part (`of_part`) always have a tag.
    pub fn insertion_of(&self, def: &SymbolDef, of_part: bool) -> Insertion {
        let group = DeviceGroup::of(def);
        match self.not_numbered.contains(&group) {
            false => self.insertion,
            true if self.insertion == Insertion::Empty && group.untagged() && def.func != Func::Splice && !of_part => Insertion::Empty,
            true => Insertion::Later,
        }
    }

    /// The tags of pasted devices and of macros when neither the user nor the command says it.
    pub fn paste_rule(&self) -> PasteRule {
        PasteRule { tags: self.paste, by_group: true }
    }

    /// The format of the identifying letters `letter` as written ([`PLAIN`] when tags are not made by format).
    pub fn format_of(&self, letter: &str) -> &str {
        if !self.by_format {
            return PLAIN;
        }
        self.letters.iter().find(|(l, _)| l.eq_ignore_ascii_case(letter)).map_or(&self.format, |(_, f)| f)
    }

    /// Whether every format can be read; the first reason when one cannot.
    pub fn check(&self) -> Result<(), String> {
        TagFormat::parse(&self.format)?;
        for (letter, f) in &self.letters {
            if letter.is_empty() || !letter.chars().all(|c| c.is_alphabetic()) {
                return Err(tr_fmt!("'{}' is not an identifying letter", letter));
            }
            TagFormat::parse(f).map_err(|e| tr_fmt!("Format of {}: {}", letter, e))?;
        }
        if self.step == 0 {
            return Err(tr("The step must be 1 or more").into());
        }
        Ok(())
    }
}
