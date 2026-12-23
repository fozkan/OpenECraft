//! Connection points with stable IDs and logic attributes (roadmap 2.43; AG-27 of
//! `docs/architecture/domain-model.md`, section "Connection points").
//!
//! A connection point is named by the hidden id of its function (symbol) and its point
//! number ([`SymbolInst::point_id`]), which stays when the symbol is replaced, when the
//! library symbol gains or loses pins and when the project is saved and opened again. A
//! dropped point gives its number up for good. Its logic attributes ([`ATTRIBUTES`]) are a
//! default of the symbol, overridden by a value set on the point ([`SymbolInst::point_values`]).

use crate::model::{Project, SymbolInst};
use crate::symbols::SymbolDef;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::HashSet;

/// What an attribute takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    /// One of the given words.
    Choice(&'static [&'static str]),
    /// A whole number of 0 or more.
    Count,
    /// `true` or `false`.
    Flag,
    /// Words separated by commas.
    List,
}

/// The logic attributes of a connection point (AG-27): name and kind. `designation` is the
/// designation of the point ([`SymbolInst::pins`]); `type` is derived from the symbol and
/// cannot be set.
pub const ATTRIBUTES: &[(&str, Kind)] = &[
    ("designation", Kind::Text),
    ("description", Kind::Text),
    ("type", Kind::Choice(&["electrical", "fluid", "internal"])),
    ("signal_type", Kind::Text),
    ("potential_type", Kind::Text),
    ("direction", Kind::Choice(&["in", "out", "both", "none"])),
    ("termination", Kind::Text),
    ("max_targets", Kind::Count),
    ("jumper_kinds", Kind::List),
    ("potential_transfer", Kind::Flag),
    ("fluid_port_type", Kind::Text),
];

/// The kind of attribute `name`; None for no attribute.
pub fn kind(name: &str) -> Option<Kind> {
    ATTRIBUTES.iter().find(|(n, _)| *n == name).map(|(_, k)| *k)
}

impl SymbolInst {
    /// The number of points as stored: those numbered, or one per designation; `n` for a
    /// symbol without either (placed in code, not fitted yet).
    fn points_len(&self, n: usize) -> usize {
        match (self.point_ids.len(), self.pins.len()) {
            (0, 0) => n,
            (0, pins) => pins,
            (ids, _) => ids,
        }
    }

    /// The stable number of the connection point of pin `pin` (1, 2, 3 … unless points were
    /// dropped or added since the symbol was placed).
    pub fn point_id(&self, pin: usize) -> u32 {
        match self.point_ids.get(pin) {
            Some(id) => *id,
            None if self.point_ids.is_empty() => pin as u32 + 1,
            // Pins added since the last fit get numbers after all others.
            None => self.point_ids.iter().copied().max().unwrap_or(0).max(self.point_max) + 1 + (pin - self.point_ids.len()) as u32,
        }
    }

    /// The pin of the connection point with number `id`; it may lie beyond the pins of the
    /// symbol when the numbers are those of the order of the pins.
    pub fn pin_of_point(&self, id: u32) -> Option<usize> {
        if self.point_ids.is_empty() {
            return (id > 0).then(|| id as usize - 1);
        }
        self.point_ids.iter().position(|x| *x == id)
    }

    /// Fits the points to a symbol with `n` pins by their place, as a replaced symbol keeps its
    /// wire ends (before the designations are fitted): the points of the pins it keeps keep
    /// their numbers, those it lacks are dropped with their values, new ones get numbers never
    /// given before. Returns the numbers of the dropped points.
    pub fn fit_points(&mut self, n: usize) -> Vec<u32> {
        let old = self.points_len(n);
        self.fit_points_by(old, &(0..n).map(|pin| (pin < old).then_some(pin)).collect::<Vec<_>>())
    }

    /// Fits the points to the pins of a library symbol that changed, `labels` its designations
    /// (AG-27): a point stays with the pin of its designation when both are unique, the others
    /// keep their order on the pins left. Designations, pin placements and wire ends go with
    /// their points. With as many pins as points nothing moves: designations of its own, such as
    /// a switch drawn with its outputs first, stay at their places. Returns the numbers of the dropped points.
    pub fn fit_points_to(&mut self, labels: &[&str]) -> Vec<u32> {
        let old = self.points_len(labels.len());
        if old == labels.len() {
            return self.fit_points(old);
        }
        let once = |l: &str| self.pins.iter().filter(|d| *d == l).count() == 1 && labels.iter().filter(|x| **x == l).count() == 1;
        let mut map: Vec<Option<usize>> = labels.iter().map(|l| self.pins.iter().position(|d| d == l).filter(|i| *i < old && once(l))).collect();
        let mut free = (0..old).filter(|i| !map.contains(&Some(*i))).collect::<Vec<_>>().into_iter();
        map.iter_mut().filter(|m| m.is_none()).for_each(|m| *m = free.next());
        if map.iter().enumerate().all(|(pin, m)| *m == (pin < old).then_some(pin)) {
            return self.fit_points(labels.len());
        }
        self.map_points(old, &map, labels)
    }

    /// Fits the `old` points to the pins of a symbol drawn with other values of its inputs: `map` gives
    /// the old pin of each new one, `labels` the designations of the new ones. A further placement
    /// has the points of its function. Returns the numbers of the dropped points.
    pub fn map_points(&mut self, old: usize, map: &[Option<usize>], labels: &[&str]) -> Vec<u32> {
        let pins = std::mem::take(&mut self.pins);
        self.pins = map.iter().zip(labels).map(|(m, l)| m.and_then(|i| pins.get(i).cloned()).unwrap_or_else(|| l.to_string())).collect();
        if !self.pin_placements.is_empty() {
            let placements = std::mem::take(&mut self.pin_placements);
            self.pin_placements = map.iter().map(|m| m.and_then(|i| placements.get(i).copied()).unwrap_or_default()).collect();
        }
        let ends = std::mem::take(&mut self.pin_ends);
        self.pin_ends = ends.into_iter().filter_map(|(i, e)| Some((map.iter().position(|m| *m == Some(i))?, e))).collect();
        // The settings of the texts of the points on the graphics (`PIN_2`, `PIN_2#2`) go with them.
        if self.user_defined.texts.keys().any(|name| name.starts_with("PIN_")) {
            let texts = std::mem::take(&mut self.user_defined.texts);
            let moved = |name: String| {
                let Some(rest) = name.strip_prefix("PIN_") else { return Some(name) };
                let (number, more) = rest.split_at(rest.find('#').unwrap_or(rest.len()));
                let old = number.parse::<usize>().ok()?.checked_sub(1)?;
                Some(format!("PIN_{}{more}", map.iter().position(|m| *m == Some(old))? + 1))
            };
            self.user_defined.texts = texts.into_iter().filter_map(|(name, set)| Some((moved(name)?, set))).collect();
        }
        if self.is_placement() {
            return Vec::new();
        }
        self.fit_points_by(old, map)
    }

    /// Fits the `old` points to new pins, `map` the old pin of each new one (None: a new point).
    fn fit_points_by(&mut self, old: usize, map: &[Option<usize>]) -> Vec<u32> {
        let n = map.len();
        let old: Vec<u32> = (0..old).map(|pin| self.point_id(pin)).collect();
        let dropped: Vec<u32> = old.iter().enumerate().filter(|(i, _)| !map.contains(&Some(*i))).map(|(_, id)| *id).collect();
        let mut ids: Vec<u32> = map.iter().map(|m| m.map_or(0, |i| old[i])).collect();
        let mut next = old.iter().copied().max().unwrap_or(0).max(self.point_max) + 1;
        let mut seen = HashSet::new();
        for id in &mut ids {
            if *id == 0 || !seen.insert(*id) {
                (*id, next) = (next, next + 1);
            }
        }
        self.point_max = match next - 1 {
            used if used as usize > n => used,
            _ => 0,
        };
        let in_order = ids.iter().enumerate().all(|(i, id)| *id as usize == i + 1);
        // Once a number was dropped, the list stays, so a pin added before the next fit cannot take it.
        self.point_ids = if in_order && self.point_max == 0 { Vec::new() } else { ids };
        let kept: HashSet<u32> = (0..n).map(|pin| self.point_id(pin)).collect();
        self.point_values.retain(|id, _| kept.contains(id));
        dropped
    }

    /// The value of attribute `name` at the connection point of pin `pin`: the one set on the
    /// point, else the default of the symbol (empty when it has none). None for no attribute.
    pub fn point_value(&self, def: &SymbolDef, pin: usize, name: &str) -> Option<String> {
        kind(name)?;
        let set = self.point_values.get(&self.point_id(pin)).and_then(|v| v.get(name)).cloned();
        Some(match name {
            "designation" => self.pins.get(pin).filter(|d| !d.is_empty()).cloned().unwrap_or_else(|| def.pins.get(pin).map(|p| p.label.to_string()).unwrap_or_default()),
            "type" => point_type(def, pin).into(),
            "fluid_port_type" => set.unwrap_or_else(|| def.fluid_ports.get(&pin).map(|k| format!("{k:?}").to_lowercase()).unwrap_or_default()),
            _ => set.unwrap_or_default(),
        })
    }

    /// Sets attribute `name` of the connection point of pin `pin`; an empty value drops the
    /// value set there, so the default of the symbol applies again.
    pub fn set_point_value(&mut self, pin: usize, name: &str, value: &str) -> Result<(), String> {
        let value = value.trim();
        let kind = kind(name).ok_or_else(|| tr_fmt!("Unknown connection point attribute: {}", name))?;
        match (name, kind) {
            ("type", _) => return Err(tr("The type of a connection point is derived from its symbol and cannot be set").to_string()),
            ("designation", _) => {
                if self.pins.len() <= pin {
                    self.pins.resize(pin + 1, String::new());
                }
                self.pins[pin] = value.to_string();
                return Ok(());
            }
            _ if value.is_empty() => {}
            (_, Kind::Choice(words)) if !words.contains(&value) => return Err(tr_fmt!("{} takes one of: {}", name, words.join(", "))),
            (_, Kind::Count) if value.parse::<u32>().is_err() => return Err(tr_fmt!("{} takes a whole number of 0 or more", name)),
            (_, Kind::Flag) if !matches!(value, "true" | "false") => return Err(tr_fmt!("{} takes true or false", name)),
            _ => {}
        }
        let id = self.point_id(pin);
        let values = self.point_values.entry(id).or_default();
        match kind {
            _ if value.is_empty() => {
                values.remove(name);
            }
            Kind::List => {
                values.insert(name.into(), value.split(',').map(str::trim).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(","));
            }
            _ => {
                values.insert(name.into(), value.into());
            }
        }
        if values.is_empty() {
            self.point_values.remove(&id);
        }
        Ok(())
    }
}

impl Project {
    /// Fits the placed symbols to their library symbols, which may have gained or lost pins:
    /// the connection points of each function ([`SymbolInst::fit_points_to`]; a further
    /// placement has those of its function) and a designation for each pin.
    pub fn fit_symbol_points(&mut self) {
        let symbols = self.symbol_table();
        self.fit_symbol_points_in(&symbols);
    }

    /// [`Project::fit_symbol_points`] with the symbol table `symbols` of the project.
    pub(crate) fn fit_symbol_points_in(&mut self, symbols: &crate::symlib::Symbols) {
        for s in self.pages.iter_mut().flat_map(|pg| &mut pg.symbols) {
            let Some(def) = symbols.get(&s.sym) else { continue };
            if !s.is_placement() {
                s.fit_points_to(&def.pins.iter().map(|p| p.label).collect::<Vec<_>>());
            }
            while s.pins.len() < def.pins.len() {
                s.pins.push(def.pins[s.pins.len()].label.to_string());
            }
            s.pins.truncate(def.pins.len());
        }
    }
}

/// The type of the connection point of pin `pin`: inside the symbol, a fluid port or electrical.
pub fn point_type(def: &SymbolDef, pin: usize) -> &'static str {
    if def.pins.get(pin).is_some_and(|p| p.internal) {
        "internal"
    } else if def.fluid_ports.contains_key(&pin) {
        "fluid"
    } else {
        "electrical"
    }
}

#[cfg(test)]
mod tests;
