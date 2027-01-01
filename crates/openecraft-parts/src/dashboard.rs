//! Dashboard of the parts server: figures and distributions of the parts (per
//! manufacturer, group, catalog, lifecycle, month of the last change, the share with
//! files and models), shown as graphs on the web page (`GET /api/v1/dashboard`).

use crate::portal::{FacetValue, Lifecycle};
use crate::{date_from_unix, Manufacturers, Part};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Longest list of a distribution; the rest is summed up as [`OTHERS`].
pub const MAX_VALUES: usize = 10;
/// Value of the remaining entries of a shortened distribution.
pub const OTHERS: &str = "\u{0}others";
/// Months of the change history.
pub const MONTHS: usize = 12;
/// Parts in the list of the latest changes.
pub const RECENT: usize = 8;

/// How completely the parts are described: parts with each kind of data.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Coverage {
    pub description: usize,
    pub price: usize,
    pub dimensions: usize,
    pub model_2d: usize,
    pub model_3d: usize,
    pub files: usize,
    pub datasheet: usize,
    /// Parts with links to the manufacturer's pages and files.
    pub links: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dashboard {
    pub parts: usize,
    pub catalogs: usize,
    pub manufacturers: usize,
    pub revision: u64,
    /// Files of the parts (attachments).
    pub files: usize,
    /// Bytes of the files.
    pub file_size: u64,
    /// Parts per manufacturer, most first ([`MAX_VALUES`], then [`OTHERS`]).
    pub by_manufacturer: Vec<FacetValue>,
    /// Parts per top group (`Electrical`, `Fluid`, …).
    pub by_top_group: Vec<FacetValue>,
    pub by_group: Vec<FacetValue>,
    /// Parts per catalog id (empty: without catalog).
    pub by_catalog: Vec<FacetValue>,
    /// Parts per lifecycle (`Active`, `PhaseOut`, `Discontinued`).
    pub by_lifecycle: Vec<FacetValue>,
    /// Parts by the month of their last change (`2026-11`), the last [`MONTHS`]
    /// months, oldest first.
    pub changes: Vec<FacetValue>,
    pub coverage: Coverage,
    /// The parts changed last (without models), newest first.
    pub recent: Vec<Part>,
    /// Users per role (only for administrators).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub users: Vec<FacetValue>,
}

/// The values with their counts, most first (equal counts by name), shortened to
/// [`MAX_VALUES`] with the rest as [`OTHERS`].
pub fn ranked(counts: BTreeMap<String, usize>) -> Vec<FacetValue> {
    let mut list: Vec<FacetValue> = counts.into_iter().map(|(value, count)| FacetValue { value, count }).collect();
    list.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| crate::natural_cmp(&a.value, &b.value)));
    if list.len() > MAX_VALUES {
        let rest: usize = list[MAX_VALUES - 1..].iter().map(|v| v.count).sum();
        list.truncate(MAX_VALUES - 1);
        list.push(FacetValue { value: OTHERS.into(), count: rest });
    }
    list
}

/// The month (`2026-11`) of a Unix time.
pub fn month(secs: u64) -> String {
    date_from_unix(secs)[..7].to_string()
}

/// The [`MONTHS`] months up to the one of `now`, oldest first.
pub fn last_months(now: u64) -> Vec<String> {
    let current = month(now);
    let (mut y, mut m): (i32, i32) = (current[..4].parse().unwrap_or(1970), current[5..].parse().unwrap_or(1));
    let mut out = Vec::new();
    for _ in 0..MONTHS {
        out.push(format!("{y:04}-{m:02}"));
        m -= 1;
        if m == 0 {
            m = 12;
            y -= 1;
        }
    }
    out.reverse();
    out
}

/// The dashboard of `parts` at the time `now` (Unix time), with the manufacturers of their
/// parts database.
pub fn dashboard(parts: &[Part], now: u64, makers: &Manufacturers) -> Dashboard {
    let mut tally = Tally::new(now);
    parts.iter().for_each(|p| tally.add(p, makers));
    tally.finish()
}

/// Builds the [`Dashboard`] one part at a time, so that the parts need not be in
/// memory together (the parts server reads them one by one from its database).
pub struct Tally {
    d: Dashboard,
    months: Vec<String>,
    makers: BTreeMap<String, usize>,
    tops: BTreeMap<String, usize>,
    groups: BTreeMap<String, usize>,
    catalogs: BTreeMap<String, usize>,
    life: BTreeMap<String, usize>,
    changes: BTreeMap<String, usize>,
    /// The parts changed last (without models), newest first, at most [`RECENT`].
    recent: Vec<Part>,
}

impl Tally {
    /// An empty dashboard at the time `now` (Unix time).
    pub fn new(now: u64) -> Tally {
        let months = last_months(now);
        Tally {
            d: Dashboard::default(),
            changes: months.iter().map(|m| (m.clone(), 0)).collect(),
            months,
            makers: BTreeMap::new(),
            tops: BTreeMap::new(),
            groups: BTreeMap::new(),
            catalogs: BTreeMap::new(),
            life: Lifecycle::ALL.iter().map(|l| (format!("{l:?}"), 0)).collect(),
            recent: Vec::new(),
        }
    }

    pub fn add(&mut self, p: &Part, makers: &Manufacturers) {
        let count = |map: &mut BTreeMap<String, usize>, key: &str| *map.entry(key.trim().to_string()).or_default() += 1;
        let d = &mut self.d;
        d.parts += 1;
        if !p.manufacturer.trim().is_empty() {
            count(&mut self.makers, makers.shown(&p.manufacturer));
        }
        count(&mut self.tops, &format!("{:?}", p.top_group));
        if !p.group.trim().is_empty() {
            count(&mut self.groups, &p.group);
        }
        count(&mut self.catalogs, &p.catalog);
        count(&mut self.life, &format!("{:?}", p.lifecycle));
        if p.modified > 0 {
            if let Some(n) = self.changes.get_mut(&month(p.modified)) {
                *n += 1;
            }
        }
        let c = &mut d.coverage;
        c.description += usize::from(!p.description.trim().is_empty());
        c.price += usize::from(p.price > 0.0);
        c.dimensions += usize::from(p.width > 0.0 && p.height > 0.0);
        c.model_2d += usize::from(p.model_2d.as_ref().is_some_and(|m| !m.prims.is_empty()));
        c.model_3d += usize::from(p.model_3d.as_ref().is_some_and(|m| !m.triangles.is_empty()));
        c.files += usize::from(!p.attachments.is_empty());
        c.links += usize::from(!p.links.is_empty());
        c.datasheet += usize::from(!p.datasheet_url().is_empty() || p.attachments.iter().any(|a| a.kind == crate::portal::AttachmentKind::Datasheet));
        d.files += p.attachments.len();
        d.file_size += p.attachments.iter().map(|a| a.size).sum::<u64>();
        if p.modified > 0 {
            // Parts of one change share their time and revision: the lower number first.
            let newer = |q: &Part| (q.modified, q.revision).cmp(&(p.modified, p.revision)).then_with(|| crate::natural_cmp(&p.number, &q.number)).is_ge();
            let at = self.recent.iter().take_while(|q| newer(q)).count();
            if at < RECENT {
                self.recent.insert(at, crate::portal::brief(p));
                self.recent.truncate(RECENT);
            }
        }
    }

    pub fn finish(self) -> Dashboard {
        let mut d = self.d;
        d.manufacturers = self.makers.len();
        d.by_manufacturer = ranked(self.makers);
        d.by_top_group = ranked(self.tops);
        d.by_group = ranked(self.groups);
        d.by_catalog = ranked(self.catalogs);
        let life = self.life;
        d.by_lifecycle = Lifecycle::ALL.iter().map(|l| format!("{l:?}")).map(|k| FacetValue { count: life[&k], value: k }).collect();
        let changes = self.changes;
        d.changes = self.months.into_iter().map(|m| FacetValue { count: changes[&m], value: m }).collect();
        d.recent = self.recent;
        d
    }
}

#[cfg(test)]
mod tests;
