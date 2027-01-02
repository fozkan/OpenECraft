//! The cores and shields of a line (roadmap 2.29, `docs/architecture/domain-model.md`,
//! "Bundles of connections"): rows with ids beside the core designations of a [`Cable`],
//! a core holding the [`ConnectionKey`] of the connection it carries.

use super::connection::ConnectionKey;
use super::routing3d::ShieldEnds;
use super::{Cable, Project};
use serde::{Deserialize, Serialize};

/// A core of a line that carries data: its connection or its spare mark. A designation of
/// [`Cable::cores`] without a row is a core without data.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Core {
    pub id: u64,
    /// The core's designation, one of [`Cable::cores`].
    pub name: String,
    /// The connection the core carries; `None` for a free core.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<ConnectionKey>,
    /// Reserved, not used.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub spare: bool,
    /// The colour of the core; empty: the one its designation names.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub color: String,
    /// The cross-section of the core; empty: the cable's.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cross_section: String,
}

/// The place of a core without a pair in [`Cable::core_pairs`].
pub const NO_PAIR: &str = "-";

/// What a shield covers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShieldExtent {
    /// Every core of the line.
    #[default]
    All,
    /// The cores of [`Shield::cores`].
    Group,
    /// Not part of the line's own build.
    External,
    /// No shield: the line has none, whatever its type or bus names.
    None,
}

impl ShieldExtent {
    pub const ALL: [ShieldExtent; 4] = [ShieldExtent::All, ShieldExtent::Group, ShieldExtent::External, ShieldExtent::None];

    pub fn key(self) -> &'static str {
        match self {
            ShieldExtent::All => "all",
            ShieldExtent::Group => "group",
            ShieldExtent::External => "external",
            ShieldExtent::None => "none",
        }
    }

    pub fn from_key(key: &str) -> Option<ShieldExtent> {
        ShieldExtent::ALL.into_iter().find(|e| e.key() == key.trim())
    }
}

/// The medium a line bundles (domain model `lines.media`): its cores are cores of a cable or a
/// busbar, the channels of a conduit or the hoses of a pipe or hose line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineMedia {
    #[default]
    Cable,
    Conduit,
    Pipe,
    Hose,
    Busbar,
}

impl LineMedia {
    pub const ALL: [LineMedia; 5] = [LineMedia::Cable, LineMedia::Conduit, LineMedia::Pipe, LineMedia::Hose, LineMedia::Busbar];

    pub fn key(self) -> &'static str {
        match self {
            LineMedia::Cable => "cable",
            LineMedia::Conduit => "conduit",
            LineMedia::Pipe => "pipe",
            LineMedia::Hose => "hose",
            LineMedia::Busbar => "busbar",
        }
    }

    pub fn from_key(key: &str) -> Option<LineMedia> {
        LineMedia::ALL.into_iter().find(|m| m.key() == key.trim())
    }

    pub fn is_cable(&self) -> bool {
        *self == LineMedia::Cable
    }

    /// Its cores carry the hoses of fluid nets, not electrical connections.
    pub fn is_fluid(self) -> bool {
        matches!(self, LineMedia::Pipe | LineMedia::Hose)
    }
}

/// A shield of a line.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shield {
    pub id: u64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub extent: ShieldExtent,
    /// The ids of the core rows a group shield covers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cores: Vec<u64>,
    /// Ends at which the shield is connected.
    #[serde(skip_serializing_if = "ShieldEnds::is_both")]
    pub ends: ShieldEnds,
}

/// The pair a pair index belongs to: the part before the dot, which counts its cores (`2`, `2.1` and `2.2` are one pair).
pub fn pair_number(index: &str) -> &str {
    index.split_once('.').map_or(index, |(pair, _)| pair)
}

impl Cable {
    /// The pair index of the first core named `name`; empty: it is twisted with no other.
    pub fn pair_of(&self, name: &str) -> &str {
        let at = self.cores.split_whitespace().position(|c| c == name.trim());
        at.and_then(|i| self.core_pairs.split_whitespace().nth(i)).filter(|p| *p != NO_PAIR).unwrap_or_default()
    }

    /// Sets the pair index of each core in their order; an empty one and [`NO_PAIR`] are none.
    pub fn set_pairs<'a>(&mut self, pairs: impl IntoIterator<Item = &'a str>) {
        let mut pairs: Vec<&str> = pairs.into_iter().map(|p| if p.trim().is_empty() { NO_PAIR } else { p.trim() }).collect();
        while pairs.last() == Some(&NO_PAIR) {
            pairs.pop();
        }
        self.core_pairs = pairs.join(" ");
    }

    /// The same cores in another order, with some more or fewer: the pair indexes go with their designations.
    pub fn order_cores(&mut self, names: &[String]) {
        let pairs: Vec<String> = names.iter().map(|n| self.pair_of(n).to_string()).collect();
        self.cores = names.join(" ");
        self.set_pairs(pairs.iter().map(String::as_str));
    }

    /// The row of the first core named `name`.
    pub fn core_row(&self, name: &str) -> Option<&Core> {
        self.core_rows.iter().find(|c| c.name == name.trim())
    }

    /// The row of the core named `name`, made with the id `id()` gives when it has none.
    /// `None` when the cable has no such core.
    pub fn core_row_mut(&mut self, name: &str, id: impl FnOnce() -> u64) -> Option<&mut Core> {
        let name = name.trim();
        if !self.core_list().iter().any(|c| c == name) {
            return None;
        }
        let at = match self.core_rows.iter().position(|c| c.name == name) {
            Some(at) => at,
            None => {
                self.core_rows.push(Core { id: id(), name: name.into(), ..Default::default() });
                self.core_rows.len() - 1
            }
        };
        Some(&mut self.core_rows[at])
    }

    /// After the designations changed: a row whose designation is gone takes the first
    /// designation without a row, so that its connection and values stay on the cable
    /// (a part with fewer cores). Rows left over stay, reported by `cable_cores`.
    pub fn fit_core_rows(&mut self) {
        let names = self.core_list();
        for i in 0..self.core_rows.len() {
            if names.contains(&self.core_rows[i].name) {
                continue;
            }
            let Some(free) = names.iter().find(|n| !self.core_rows.iter().any(|r| &r.name == *n)) else { break };
            self.core_rows[i].name = free.clone();
        }
    }

    /// Removes the rows of cores that are no longer designations of the cable. A row that carries
    /// a connection or belongs to a group shield stays; returns the names of those.
    pub fn drop_removed_core_rows(&mut self) -> Vec<String> {
        let names = self.core_list();
        let shielded: Vec<u64> = self.shields.iter().flat_map(|s| s.cores.iter().copied()).collect();
        self.core_rows.retain(|r| names.contains(&r.name) || r.connection.is_some() || shielded.contains(&r.id));
        self.core_rows.iter().filter(|r| !names.contains(&r.name)).map(|r| r.name.clone()).collect()
    }

    /// The core that carries `key`.
    pub fn core_of(&self, key: ConnectionKey) -> Option<&Core> {
        self.core_rows.iter().find(|c| c.connection == Some(key))
    }

    /// After the designations changed from `old`: a row whose name is gone takes the new
    /// designation at its old place, when that one has no row yet, and keeps its id and data.
    pub fn rename_core_rows(&mut self, old: &[String]) {
        let new = self.core_list();
        for i in 0..self.core_rows.len() {
            let name = &self.core_rows[i].name;
            if new.contains(name) {
                continue;
            }
            let Some(place) = old.iter().position(|o| o == name).and_then(|at| new.get(at)) else { continue };
            if !self.core_rows.iter().any(|c| &c.name == place) {
                self.core_rows[i].name = place.clone();
            }
        }
    }

    /// A copy pasted as another cable: its rows and shields get the ids `id()` gives, a group
    /// shield keeps its cores, and no core carries a connection (the copy's ends are other ones).
    pub fn copied(&self, mut id: impl FnMut() -> u64) -> Cable {
        let mut c = self.clone();
        c.id = id();
        c.renew_ids(|_| true, id);
        c.remap_connections(|_| None);
        c
    }

    /// The ids of the shields of this cable, each with that of the same shield in its copy `copy`.
    pub fn shields_in<'a>(&'a self, copy: &'a Cable) -> impl Iterator<Item = (u64, u64)> + 'a {
        self.shields.iter().zip(&copy.shields).map(|(from, to)| (from.id, to.id))
    }

    /// Gives the rows and shields whose id `renew` names the ids `id()` gives; a group shield
    /// follows its cores.
    pub fn renew_ids(&mut self, mut renew: impl FnMut(u64) -> bool, mut id: impl FnMut() -> u64) {
        let mut map = std::collections::HashMap::new();
        for core in self.core_rows.iter_mut().filter(|c| renew(c.id)) {
            let new = id();
            map.insert(core.id, new);
            core.id = new;
        }
        for shield in &mut self.shields {
            if renew(shield.id) {
                shield.id = id();
            }
            for k in &mut shield.cores {
                *k = map.get(k).copied().unwrap_or(*k);
            }
        }
    }

    /// After symbols got new ids: the connections of the cores name the symbols `new` gives
    /// for the old ones; a core whose end it gives none for is freed.
    pub fn remap_connections(&mut self, new: impl Fn(u64) -> Option<u64>) {
        for core in &mut self.core_rows {
            let Some(key) = core.connection else { continue };
            let [a, b] = key.ends();
            core.connection = new(a.0).zip(new(b.0)).map(|(x, y)| ConnectionKey::new((x, a.1), (y, b.1)));
        }
    }

    /// The shield row that decides whether the line has an overall shield: the first over all
    /// cores (yes) or of extent `none` (no). Group and external shields decide nothing.
    pub fn overall_shield(&self) -> Option<&Shield> {
        self.shields.iter().find(|s| matches!(s.extent, ShieldExtent::All | ShieldExtent::None))
    }

    /// The line has an overall shield: as its shield rows say (`overall_shield`), otherwise
    /// bus cables and cable types that name a shield (`CY`, `SY`, `(St)`, `C11Y`, "shield").
    pub fn is_shielded(&self) -> bool {
        match self.overall_shield() {
            Some(s) => s.extent == ShieldExtent::All,
            None => {
                let t = self.cable_type.to_ascii_uppercase();
                self.bus.is_some() || ["CY", "SY", "(ST)", "C11Y", "SHIELD", "SCREEN"].iter().any(|m| t.contains(m))
            }
        }
    }

    /// Ends at which the overall shield is connected: both without a row that decides.
    pub fn shield_ends(&self) -> ShieldEnds {
        self.overall_shield().map(|s| s.ends).unwrap_or_default()
    }

    /// Sets whether the line has an overall shield: the row that decides takes extent `all` or
    /// `none` and keeps its ends; without one a row with the id `id()` gives is made.
    pub fn set_shielded(&mut self, on: bool, id: impl FnOnce() -> u64) {
        let extent = if on { ShieldExtent::All } else { ShieldExtent::None };
        match self.shields.iter_mut().find(|s| matches!(s.extent, ShieldExtent::All | ShieldExtent::None)) {
            Some(s) => s.extent = extent,
            None => self.shields.push(Shield { id: id(), extent, ..Default::default() }),
        }
    }

    /// Sets the ends at which the overall shield is connected. Without a row that decides, one
    /// with the id `id()` gives is made that keeps what the type and bus say; ends at both need none.
    pub fn set_shield_ends(&mut self, ends: ShieldEnds, id: impl FnOnce() -> u64) {
        if self.overall_shield().is_none() {
            if ends.is_both() {
                return;
            }
            self.set_shielded(self.is_shielded(), id);
        }
        if let Some(s) = self.shields.iter_mut().find(|s| matches!(s.extent, ShieldExtent::All | ShieldExtent::None)) {
            s.ends = ends;
        }
    }

    /// Moves the `shielded` and `shield_ends` of a file written before the shield rows (kept in
    /// `extra` as fields this version does not know) onto the rows, with the ids `id()` gives:
    /// a set `shielded` becomes the row that decides, ends other than both go on it. Whether
    /// anything moved.
    pub fn migrate_shield(&mut self, mut id: impl FnMut() -> u64) -> bool {
        let (shielded, ends) = (self.extra.take("shielded"), self.extra.take("shield_ends"));
        if shielded.is_none() && ends.is_none() {
            return false;
        }
        if let Some(on) = shielded.as_ref().and_then(serde_json::Value::as_bool) {
            self.set_shielded(on, &mut id);
        }
        if let Some(ends) = ends.and_then(|e| serde_json::from_value::<ShieldEnds>(e).ok()) {
            self.set_shield_ends(ends, id);
        }
        true
    }

    /// The ids of the rows and shields.
    pub fn row_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.core_rows.iter().map(|c| c.id).chain(self.shields.iter().map(|s| s.id))
    }
}

/// The cable tag and core name of each connection a core row carries (plan 2.29, PR 3): what
/// the cores of the connections are read from. Rows of designations the cable lacks are left
/// out, and those `current` (cable tag, core name, connection) refuses; of a connection carried
/// by two cores (a finding of `cable_cores`) the first counts.
pub fn carried(cables: &[Cable], current: impl Fn(&str, &str, ConnectionKey) -> bool) -> std::collections::HashMap<ConnectionKey, (&str, &str)> {
    let mut out = std::collections::HashMap::new();
    for c in cables {
        let names = c.core_list();
        for r in c.core_rows.iter().filter(|r| names.contains(&r.name)) {
            if let Some(key) = r.connection.filter(|&key| current(&c.tag, &r.name, key)) {
                out.entry(key).or_insert((c.tag.as_str(), r.name.as_str()));
            }
        }
    }
    out
}

impl super::Page {
    /// Gives the shield points of the page, switched off or not, the shield `new` names for the one they have.
    pub fn map_shields(&mut self, new: impl Fn(u64) -> u64) {
        let off = self.switched_off.iter_mut().filter_map(|off| match &mut off.item {
            super::options::Item::Symbol(s) => Some(&mut **s),
            _ => None,
        });
        for s in self.symbols.iter_mut().chain(off).filter(|s| s.shield != 0) {
            s.shield = new(s.shield);
        }
    }
}

impl Project {
    /// [`Cable::migrate_shield`] of every cable: when a project read from files is opened, and where cables come in from
    /// elsewhere (a clip or macro, a subproject, another project). Whether anything moved.
    pub fn migrate_shields(&mut self) -> bool {
        let mut moved = false;
        for i in 0..self.cables.len() {
            let mut cable = std::mem::take(&mut self.cables[i]);
            moved |= cable.migrate_shield(|| self.new_id());
            self.cables[i] = cable;
        }
        moved
    }
}

#[cfg(test)]
mod tests;
