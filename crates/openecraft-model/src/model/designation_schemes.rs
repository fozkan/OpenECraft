//! The numbering schemes of wires and devices with the filters of a run (roadmap F25.3): a library kind whose items
//! the project keeps by a name. A project numbers by its own copy of a scheme ([`Project::wire_numbering`],
//! [`Project::device_tags`]), so a scheme changed later changes nothing until it is taken again. Which connections a
//! filter keeps, and how the groups of a numbering (roadmap F25.4) number, is `crate::wirenum` of `openecraft-design`.

use super::allocation::DeviceTags;
use super::potentials::PotentialKind;
use super::{NumberPer, NumberScheme, Project, WireNumbering};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde::{Deserialize, Serialize};

/// The library kind.
pub const KIND: &str = "designation_scheme";

/// A numbering scheme kept by its name; what it does not hold is none of its business.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesignationScheme {
    /// Its key as a library item ([`KIND`]).
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// How the wires are numbered: filter, what gets a number, the numbers and whether the pages show them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wires: Option<WireNumbering>,
    /// How new devices get their tags, with a format per identifying letter.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub devices: Option<DeviceTags>,
    /// The connections a run by the name of the scheme covers; none: those of `wires`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter: Option<ConnectionFilter>,
}

/// Which connections get a number. An empty list leaves nothing out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConnectionFilter {
    /// Not the connections of potentials of these kinds (e.g. PE).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skip_kinds: Vec<PotentialKind>,
    /// Only those of these trades.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub trades: Vec<Trade>,
    /// Only those at a function with one of these function definitions, by their keys.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub functions: Vec<String>,
    /// Only those carried by these conductors; hoses and pipes have none and stay.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub conductors: Vec<ConductorType>,
}

/// The trade of a connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trade {
    Electrical,
    /// Hoses and pipes.
    Fluid,
    /// Connections at a function of process engineering.
    Process,
}

impl Trade {
    pub const ALL: [Trade; 3] = [Trade::Electrical, Trade::Fluid, Trade::Process];

    pub const fn key(self) -> &'static str {
        match self {
            Trade::Electrical => "electrical",
            Trade::Fluid => "fluid",
            Trade::Process => "process",
        }
    }

    pub fn title(self) -> &'static str {
        tr(match self {
            Trade::Electrical => tr_const!("Electrical engineering"),
            Trade::Fluid => tr_const!("Fluid power"),
            Trade::Process => tr_const!("Process engineering"),
        })
    }
}

/// What carries a connection; of a connection with several the last one of this list counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConductorType {
    Wire,
    /// A core of a cable.
    Cable,
    /// A wire or a cable core of a harness.
    Bundle,
}

impl ConductorType {
    pub const ALL: [ConductorType; 3] = [ConductorType::Wire, ConductorType::Cable, ConductorType::Bundle];

    pub const fn key(self) -> &'static str {
        match self {
            ConductorType::Wire => "wire",
            ConductorType::Cable => "cable",
            ConductorType::Bundle => "bundle",
        }
    }

    pub fn title(self) -> &'static str {
        tr(match self {
            ConductorType::Wire => tr_const!("Single wires"),
            ConductorType::Cable => tr_const!("Cable cores"),
            ConductorType::Bundle => tr_const!("Wires of harnesses"),
        })
    }
}

/// A group of a wire numbering: the connections it takes and how it numbers them, with counters of its own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NumberGroup {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub by: GroupBy,
    /// Of a group by [`GroupBy::Device`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<GroupDevice>,
    /// Of a group by [`GroupBy::Property`]: the value of [`super::ConnDef::group`].
    #[serde(skip_serializing_if = "String::is_empty")]
    pub group: String,
    /// Of what `by` names only these; all of a group by [`GroupBy::General`].
    #[serde(flatten)]
    pub filter: ConnectionFilter,
    pub extent: Extent,
    pub scheme: NumberScheme,
    pub prefix: String,
    pub start: u32,
    /// As [`WireNumbering::format`].
    #[serde(skip_serializing_if = "String::is_empty")]
    pub format: String,
    #[serde(skip_serializing_if = "super::is_zero")]
    pub digits: u8,
    #[serde(skip_serializing_if = "super::is_one", default = "super::one")]
    pub step: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sub: Option<SubCounter>,
}

impl Default for NumberGroup {
    fn default() -> Self {
        WireNumbering::default().rest()
    }
}

/// What a group takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupBy {
    /// The connections its filter keeps.
    #[default]
    General,
    /// Those at a connection point of a PLC; its supply is none.
    Plc,
    /// Those at a connection point of one device.
    Device,
    /// Those with one value of the grouping property.
    Property,
}

impl GroupBy {
    pub const ALL: [GroupBy; 4] = [GroupBy::General, GroupBy::Plc, GroupBy::Device, GroupBy::Property];

    pub const fn key(self) -> &'static str {
        match self {
            GroupBy::General => "general",
            GroupBy::Plc => "plc",
            GroupBy::Device => "device",
            GroupBy::Property => "property",
        }
    }

    pub fn title(self) -> &'static str {
        tr(match self {
            GroupBy::General => tr_const!("All connections of the filter"),
            GroupBy::Plc => tr_const!("PLC connection points"),
            GroupBy::Device => tr_const!("Device"),
            GroupBy::Property => tr_const!("Grouping"),
        })
    }
}

/// How far one number of a group goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Extent {
    /// A whole connection, as [`NumberPer::Connection`].
    #[default]
    Connection,
    /// Every wire of a connection, as [`NumberPer::Wire`].
    Wire,
    /// All connections of a potential; one that the group takes brings the others.
    Potential,
}

impl Extent {
    pub const ALL: [Extent; 3] = [Extent::Connection, Extent::Wire, Extent::Potential];

    pub const fn key(self) -> &'static str {
        match self {
            Extent::Connection => "connection",
            Extent::Wire => "wire",
            Extent::Potential => "potential",
        }
    }

    pub fn title(self) -> &'static str {
        tr(match self {
            Extent::Connection => tr_const!("Connection"),
            Extent::Wire => tr_const!("Every wire"),
            Extent::Potential => tr_const!("Potential"),
        })
    }
}

/// A counter behind the designation: connections (or wires) with the same one get `.1`, `.2` …
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SubCounter {
    pub scope: SubScope,
    /// Between the two; empty: a full stop.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub separator: String,
}

impl SubCounter {
    pub fn separator(&self) -> &str {
        if self.separator.is_empty() { "." } else { &self.separator }
    }
}

/// Where a subcounter starts again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubScope {
    #[default]
    Potential,
    /// The page a connection starts on.
    Page,
    Project,
}

impl SubScope {
    pub const ALL: [SubScope; 3] = [SubScope::Potential, SubScope::Page, SubScope::Project];

    pub const fn key(self) -> &'static str {
        match self {
            SubScope::Potential => "potential",
            SubScope::Page => "page",
            SubScope::Project => "project",
        }
    }

    pub fn title(self) -> &'static str {
        tr(match self {
            SubScope::Potential => tr_const!("Every potential"),
            SubScope::Page => tr_const!("Every page"),
            SubScope::Project => tr_const!("Whole project"),
        })
    }
}

/// The device of a group, by its ID, so that a new tag changes nothing. Another project can have another device under that ID:
/// it holds in the project `project` only ([`Project::set_id`] keeps it there).
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupDevice {
    /// 0: none, of a scheme exported without its device.
    pub id: u64,
    /// [`super::ProjectInfo::id`] of the project that has the device.
    pub project: String,
}

impl GroupDevice {
    pub fn of(prj: &Project, tag: &str) -> Result<GroupDevice, String> {
        let id = prj.device_id(tag).ok_or_else(|| tr_fmt!("No device {}", tag))?;
        if prj.info.id.is_empty() {
            return Err(tr("The project has no project ID yet, which a group by device needs: save it as a new project first").into());
        }
        Ok(GroupDevice { id, project: prj.info.id.clone() })
    }

    /// The tag the device has now; none where the project does not have it.
    pub fn tag<'p>(&self, prj: &'p Project) -> Option<&'p str> {
        let here = !self.project.is_empty() && self.project == prj.info.id;
        prj.names.tag_of(self.id).filter(|_| here)
    }
}

impl NumberGroup {
    /// Its name, else its place among the groups (`at` from 0).
    pub fn title(&self, at: usize) -> String {
        if self.name.trim().is_empty() { tr_fmt!("Group {}", at + 1) } else { self.name.trim().to_string() }
    }

    /// Whether its format has no counter: all connections with the same text get one designation.
    pub fn same_text(&self) -> bool {
        self.scheme == NumberScheme::Format && !self.format.trim().is_empty() && !self.format.contains("{n}")
    }

    fn check(&self, at: usize) -> Result<(), String> {
        match self.by {
            GroupBy::Device if self.device.is_none() => Err(tr_fmt!("{}: a group by device needs a device", self.title(at))),
            GroupBy::Property if self.group.trim().is_empty() => Err(tr_fmt!("{}: a group by grouping needs its value", self.title(at))),
            _ => check_counter(self.step, self.digits),
        }
    }
}

fn check_counter(step: u32, digits: u8) -> Result<(), String> {
    if step == 0 {
        return Err(tr("The step must be 1 or more").into());
    }
    if digits > 9 {
        return Err(tr("The counter has at most 9 digits").into());
    }
    Ok(())
}

impl WireNumbering {
    /// Whether the wires of a connection can have a number each.
    pub fn by_wire(&self) -> bool {
        self.per == NumberPer::Wire || self.groups.iter().any(|g| g.extent == Extent::Wire)
    }

    /// How the connections no group takes are numbered, as a group: the filter of the settings counts for every group.
    pub fn rest(&self) -> NumberGroup {
        NumberGroup {
            name: String::new(),
            by: GroupBy::General,
            device: None,
            group: String::new(),
            filter: ConnectionFilter::default(),
            extent: if self.per == NumberPer::Wire { Extent::Wire } else { Extent::Connection },
            scheme: self.scheme,
            prefix: self.prefix.clone(),
            start: self.start,
            format: self.format.clone(),
            digits: self.digits,
            step: self.step,
            sub: None,
        }
    }

    /// Why it cannot number.
    pub fn check(&self) -> Result<(), String> {
        check_counter(self.step, self.digits)?;
        self.groups.iter().enumerate().try_for_each(|(at, g)| g.check(at))
    }

    /// The groups by a device the project does not have: they take no connection.
    pub fn without_device(&self, prj: &Project) -> Vec<String> {
        let lost = |g: &NumberGroup| g.by == GroupBy::Device && g.device.as_ref().is_none_or(|d| d.tag(prj).is_none());
        self.groups.iter().enumerate().filter(|(_, g)| lost(g)).map(|(at, g)| g.title(at)).collect()
    }
}

impl DesignationScheme {
    /// The filter of a run by its name.
    pub fn run_filter(&self) -> Option<&ConnectionFilter> {
        self.filter.as_ref().or(self.wires.as_ref().map(|w| &w.filter))
    }

    /// Whether the project numbers by what the scheme holds.
    pub fn in_use(&self, prj: &Project) -> bool {
        let held = self.wires.is_some() || self.devices.is_some();
        held && self.wires.as_ref().is_none_or(|w| *w == prj.wire_numbering) && self.devices.as_ref().is_none_or(|d| *d == prj.device_tags)
    }

    /// Why the project cannot keep or use it.
    pub fn check(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err(tr("The numbering scheme needs a name").into());
        }
        if let Some(w) = &self.wires {
            w.check()?;
        }
        self.devices.as_ref().map_or(Ok(()), DeviceTags::check)
    }
}

/// Adds the scheme to the project's own or replaces the one of its name.
pub fn set(prj: &mut Project, scheme: DesignationScheme) -> Result<(), String> {
    scheme.check()?;
    prj.refuse_shadowed(KIND, &scheme.name)?;
    match prj.designation_schemes.iter_mut().find(|s| s.name == scheme.name) {
        Some(own) => *own = scheme,
        None => prj.designation_schemes.push(scheme),
    }
    Ok(())
}

/// Removes the project's own scheme `name`.
pub fn remove(prj: &mut Project, name: &str) -> Result<(), String> {
    prj.refuse_shadowed(KIND, name)?;
    let at = prj.designation_schemes.iter().position(|s| s.name == name).ok_or_else(|| tr_fmt!("The project has no numbering scheme {}", name))?;
    prj.designation_schemes.remove(at);
    prj.drop_general_pin(KIND, name);
    Ok(())
}

/// The schemes of the project and its standards, by name.
pub fn all(prj: &Project) -> Vec<&DesignationScheme> {
    let mut all = prj.resolved_items(KIND, |s| s.designation_scheme);
    all.sort_by(|a, b| a.name.cmp(&b.name));
    all
}

/// The project numbers by a copy of what the scheme holds. Nothing is renumbered.
pub fn take(prj: &mut Project, scheme: &DesignationScheme) -> Result<(), String> {
    scheme.check()?;
    if scheme.wires.is_none() && scheme.devices.is_none() {
        return Err(tr_fmt!("The scheme {} holds no settings of wires or devices, only a filter", scheme.name));
    }
    if let Some(w) = &scheme.wires {
        prj.wire_numbering = w.clone();
    }
    if let Some(d) = &scheme.devices {
        prj.device_tags = d.clone();
    }
    Ok(())
}

#[cfg(test)]
mod tests;
