//! Data of `crate::harness` that the project file holds (see `docs/architecture.md`).


use openecraft_parts::vec3::V3;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use super::connection::ConnectionKey;
use super::device_ref::{DeviceRef, DeviceText};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, remote = "Self")]
pub struct Harness {
    pub id: u64,
    /// Complete device tag, e.g. `=A1-WH1`.
    pub tag: String,
    #[serde(skip_serializing_if = "crate::model::stored_default")]
    pub description: String,
    /// Length in metres of wires that are not routed in the panel layout (field
    /// wiring); 0 = unknown.
    #[serde(skip_serializing_if = "crate::model::stored_default")]
    pub length: f32,
    /// Part number of the finished harness (bill of materials).
    #[serde(skip_serializing_if = "crate::model::stored_default")]
    pub part: String,
    /// The lines the harness owns (D-AG26, `docs/architecture/harness.md`): ids of
    /// [`crate::model::Project::cables`]; the connections their cores carry are wires of the harness.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<u64>,
    /// The single wires of the harness: connections no line of it carries, by their key (a wire
    /// is a line of one core in the domain model, which has no row of its own yet).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub wires: Vec<ConnectionKey>,
    /// The connections of a file written before the members: both ends as connection point
    /// designations (`-S1:13`), in [`crate::harness::key`] order, each end holding the device of
    /// its tag by id in memory ([`DeviceText`]). `crate::line::migrate` moves them onto
    /// [`Harness::lines`] and [`Harness::wires`]; one whose ends name no connection point stays.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub connections: Vec<[DeviceText; 2]>,
    /// Stored 3D topology: nodes and the segments between them. Empty: the topology
    /// is derived from the panel layout or generated ([`crate::harness::topology`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<Node>,
    /// The enclosure (cabinet or room) the harness is laid out in, by ID: the positions of its nodes and the points of its
    /// segments are coordinates of it (x right, y down, z from the rear wall). 0: none, they are layout coordinates.
    #[serde(skip_serializing_if = "crate::model::stored_default")]
    pub space: u64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub segments: Vec<Segment>,
    /// Wire protections (tape, tubes …) on segments.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub protections: Vec<Protection>,
    /// Fixings (clips, cable ties, grommets …) on segments.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fixings: Vec<Fixing>,
    /// End treatment of the connectors and pins: terminals, seals, cavity plugs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ends: Vec<End>,
    /// Further parts of the harness (accessories, co-pack parts, assemblies …).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<ExtraPart>,
}

impl Serialize for Harness {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        Harness::serialize(self, s)
    }
}

impl<'de> Deserialize<'de> for Harness {
    /// A harness of a file before format 2026.12.28 gets its IDs here ([`number_records`]), so also one in a revision, a
    /// baseline or a side of a merge.
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let mut value = Value::deserialize(d)?;
        number_records(&mut value);
        let mut h = Harness::deserialize(value).map_err(serde::de::Error::custom)?;
        h.bind_places();
        Ok(h)
    }
}

/// The nodes, segments, protections and fixings of a file before format 2026.12.28 have a text as their ID: it becomes
/// their name, and the ID follows from it and the harness, so that all who open the file give the same one. So does that of
/// a record written by hand without one.
fn number_records(harness: &mut Value) {
    // One without an ID is told apart by its tag.
    let id = match harness.get("id").and_then(Value::as_u64) {
        Some(id) if id != 0 => id.to_string(),
        _ => harness.get("tag").and_then(Value::as_str).unwrap_or_default().to_string(),
    };
    for kind in ["nodes", "segments", "protections", "fixings"] {
        let mut seen: std::collections::BTreeMap<String, u32> = Default::default();
        for r in harness.get_mut(kind).and_then(Value::as_array_mut).into_iter().flatten().filter_map(Value::as_object_mut) {
            let name = match r.get("id") {
                Some(Value::String(text)) => text.clone(),
                None => r.get("name").and_then(Value::as_str).unwrap_or_default().to_string(),
                Some(_) => continue,
            };
            // Of two with the same text each has an ID of its own.
            let n = seen.entry(name.clone()).or_default();
            r.insert("id".into(), crate::objectid::named(&format!("harness/{id}/{kind}/{name}/{n}")).into());
            *n += 1;
            r.insert("name".into(), name.into());
        }
    }
}

/// The node or segment of a harness that a segment, protection, fixing or further part names.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "PlaceForm", into = "PlaceForm")]
pub enum Place {
    /// None is named; for a protection: every segment.
    #[default]
    Unset,
    /// By ID; one that is gone is not taken for another of the same name.
    Id(u64),
    /// By a name no stored node or segment has: one of a derived topology, or of an older file.
    Name(String),
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum PlaceForm {
    Id(u64),
    Name(String),
}

impl From<PlaceForm> for Place {
    fn from(form: PlaceForm) -> Place {
        match form {
            PlaceForm::Id(0) => Place::Unset,
            PlaceForm::Id(id) => Place::Id(id),
            PlaceForm::Name(name) => name.into(),
        }
    }
}

impl From<Place> for PlaceForm {
    fn from(place: Place) -> PlaceForm {
        match place {
            Place::Unset => PlaceForm::Name(String::new()),
            Place::Id(id) => PlaceForm::Id(id),
            Place::Name(name) => PlaceForm::Name(name),
        }
    }
}

impl From<String> for Place {
    fn from(name: String) -> Place {
        if name.is_empty() { Place::Unset } else { Place::Name(name) }
    }
}

impl From<&str> for Place {
    fn from(name: &str) -> Place {
        name.to_string().into()
    }
}

impl Place {
    /// The place of the row with this ID, or by its name when it has none (a derived topology).
    pub fn of(id: u64, name: &str) -> Place {
        if id == 0 { name.into() } else { Place::Id(id) }
    }

    /// The index of the row it names among `rows` (ID and name).
    pub fn find<'a>(&self, mut rows: impl Iterator<Item = (u64, &'a str)>) -> Option<usize> {
        rows.position(|(id, name)| match self {
            Place::Unset => name.is_empty(),
            Place::Id(own) => id == *own,
            Place::Name(own) => name == own,
        })
    }

    /// Its text among `rows`: the name of the row, `#<ID>` for one that is gone.
    pub fn shown<'a>(&self, mut rows: impl Iterator<Item = (u64, &'a str)>) -> String {
        match self {
            Place::Unset => String::new(),
            Place::Id(own) => rows.find(|(id, _)| id == own).map_or_else(|| format!("#{own}"), |(_, name)| name.to_string()),
            Place::Name(name) => name.clone(),
        }
    }
}

impl Harness {
    /// The IDs of its nodes, segments, protections and fixings.
    pub fn record_ids(&self) -> impl Iterator<Item = u64> + '_ {
        let records = self.nodes.iter().map(|n| n.id).chain(self.segments.iter().map(|s| s.id));
        records.chain(self.protections.iter().map(|p| p.id)).chain(self.fixings.iter().map(|f| f.id)).filter(|id| *id != 0)
    }

    /// What names a node or a segment by name holds its ID from now on, where one of the name is stored.
    pub fn bind_places(&mut self) {
        let Harness { nodes, segments, protections, fixings, parts, .. } = self;
        let bind = |place: &mut Place, rows: &[(u64, String)]| {
            if !matches!(place, Place::Id(_)) {
                if let Some(i) = place.find(rows.iter().map(|(id, name)| (*id, name.as_str()))) {
                    *place = Place::of(rows[i].0, &rows[i].1);
                }
            }
        };
        let rows: Vec<(u64, String)> = nodes.iter().map(|n| (n.id, n.name.clone())).collect();
        segments.iter_mut().flat_map(|s| [&mut s.start, &mut s.end]).chain(parts.iter_mut().map(|p| &mut p.node)).for_each(|p| bind(p, &rows));
        let rows: Vec<(u64, String)> = segments.iter().map(|s| (s.id, s.name.clone())).collect();
        let covered = protections.iter_mut().map(|p| &mut p.segment).filter(|p| **p != Place::Unset);
        covered.chain(fixings.iter_mut().map(|f| &mut f.segment)).for_each(|p| bind(p, &rows));
    }

    /// Drops the stored topology. What names a node or a segment of it keeps the name, by which it is found in the derived one. It is laid out in no enclosure any more.
    pub fn drop_topology(&mut self) {
        self.space = 0;
        let named = |place: &mut Place, rows: &[(u64, String)]| {
            if let Some(i) = place.find(rows.iter().map(|(id, name)| (*id, name.as_str()))).filter(|_| *place != Place::Unset) {
                *place = rows[i].1.as_str().into();
            }
        };
        let rows: Vec<(u64, String)> = std::mem::take(&mut self.nodes).into_iter().map(|n| (n.id, n.name)).collect();
        self.parts.iter_mut().for_each(|p| named(&mut p.node, &rows));
        let rows: Vec<(u64, String)> = std::mem::take(&mut self.segments).into_iter().map(|s| (s.id, s.name)).collect();
        self.protections.iter_mut().map(|p| &mut p.segment).chain(self.fixings.iter_mut().map(|f| &mut f.segment)).for_each(|p| named(p, &rows));
    }

    /// Calls `f` with every number of the harness that is a float.
    fn each_float(&mut self, mut f: impl FnMut(&mut f32)) {
        let Harness { length, nodes, segments, protections, fixings, ends, .. } = self;
        f(length);
        for n in nodes {
            n.pos.iter_mut().chain(&mut n.mounted).for_each(&mut f);
            f(&mut n.bend_radius);
        }
        for s in segments {
            s.points.iter_mut().flatten().for_each(&mut f);
            f(&mut s.length);
        }
        for p in protections {
            f(&mut p.start);
            f(&mut p.end);
        }
        fixings.iter_mut().for_each(|x| f(&mut x.location));
        ends.iter_mut().for_each(|e| f(&mut e.strip));
    }

    /// Whether `self` and `other` hold the same values, a number that is not a number too (`==` never finds such a
    /// harness equal to itself).
    pub fn same(&self, other: &Harness) -> bool {
        self == other || {
            let (mut a, mut b) = (self.clone(), other.clone());
            let (mut bits_a, mut bits_b) = (Vec::new(), Vec::new());
            a.each_float(|x| bits_a.push(std::mem::take(x).to_bits()));
            b.each_float(|x| bits_b.push(std::mem::take(x).to_bits()));
            bits_a == bits_b && a == b
        }
    }

    /// [`Harness::same`] for two lists of harnesses.
    pub fn same_list(a: &[Harness], b: &[Harness]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.same(y))
    }

    /// After symbols got new ids: the wires name the symbols `new` gives for the old ones; a wire
    /// whose end it gives none for leaves the harness (as [`crate::model::Cable::remap_connections`]).
    pub fn remap_wires(&mut self, new: impl Fn(u64) -> Option<u64>) {
        self.wires = std::mem::take(&mut self.wires)
            .into_iter()
            .filter_map(|key| {
                let [a, b] = ConnectionKey::ends(&key);
                new(a.0).zip(new(b.0)).map(|(x, y)| ConnectionKey::new((x, a.1), (y, b.1)))
            })
            .collect();
    }
}

/// A node of the harness topology: connector position, branch point or a point
/// where the bundle changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Node {
    pub id: u64,
    /// `N1`, unique in the harness.
    pub name: String,
    /// Position, mm (layout coordinates, or those of [`Harness::space`]: x right, y down, z from the rear wall). Of a node
    /// mounted on an item it is used only when the item is gone.
    pub pos: V3,
    /// The item of the panel layout the node is mounted on, by ID; it stands where the item stands. 0: none.
    #[serde(skip_serializing_if = "crate::model::stored_default")]
    pub item: u64,
    /// Where the item stood when the node was mounted on it, in coordinates of the space.
    #[serde(skip_serializing_if = "crate::model::stored_default")]
    pub mounted: V3,
    /// Device tags of the connectors at this node, each with its device by id in memory.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub connectors: Vec<DeviceText>,
    /// Bend radius of the bundle at the node, mm; 0 = not given.
    pub bend_radius: f32,
}

/// A segment of the harness topology: the bundle between two nodes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Segment {
    pub id: u64,
    /// `S1`, unique in the harness.
    pub name: String,
    /// The nodes of both ends.
    pub start: Place,
    pub end: Place,
    /// No wire is laid through it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// Points of the centre curve between the two nodes, mm.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<V3>,
    /// Length on the formboard, mm; 0 = the length of the centre curve.
    pub length: f32,
}

/// Kind of a wire protection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProtectionKind {
    #[default]
    Tape,
    Tube,
    CorrugatedTube,
    Sleeve,
    HeatShrink,
}

/// A wire protection on (a part of) a segment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Protection {
    pub id: u64,
    /// `P1`, unique in the harness.
    pub name: String,
    pub kind: ProtectionKind,
    pub part: String,
    /// The segment; unset: every segment of the harness.
    pub segment: Place,
    /// Start and end along the segment, 0 … 1.
    pub start: f32,
    pub end: f32,
}

/// Kind of a fixing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FixingKind {
    #[default]
    Clip,
    CableTie,
    Grommet,
    Bracket,
}

/// A fixing on a segment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Fixing {
    pub id: u64,
    /// `F1`, unique in the harness.
    pub name: String,
    pub kind: FixingKind,
    pub part: String,
    pub segment: Place,
    /// Location along the segment, 0 … 1.
    pub location: f32,
}

/// End treatment of a connector (`pin` empty) or of one of its pins.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, remote = "Self")]
pub struct End {
    /// Device tag of the connector; the store form writes the id of the device.
    #[serde(serialize_with = "super::device_ref::pair::first", deserialize_with = "super::device_ref::pair::read_first")]
    pub device: String,
    /// The device of `device` by id, in memory only (set the text with [`End::set_device`]).
    #[serde(skip)]
    pub device_ref: DeviceRef,
    /// Connection point; empty: all pins of the device.
    pub pin: String,
    /// Part numbers of the terminal (crimp contact, ferrule, ring terminal) and of the
    /// single wire seal.
    pub terminal: String,
    pub seal: String,
    /// Part number of the plugs closing the unused cavities (device only).
    pub cavity_plug: String,
    /// Stripping length, mm; 0 = from the cross-section.
    pub strip: f32,
    /// KBL connector usage: "", "no end", "ring terminal", "splice" or "dangler".
    pub usage: String,
}

super::device_ref::ref_pairs!(End, |e| [super::device_ref::pair::device(e.device_ref, &e.device), 0], |e, [id, _]| if id != 0 {
    e.device_ref = DeviceRef(id);
});

impl End {
    /// Sets the device tag. The end is unbound until [`crate::Project::bind_devices`] (which every
    /// commit runs) looks the tag up: a tag that is a device joins that device.
    pub fn set_device(&mut self, tag: impl Into<String>) {
        self.device = tag.into();
        self.device_ref = Default::default();
    }
}

/// Puts the two ends of a stored connection in the order of [`crate::harness::key`] (each keeps
/// its device).
pub fn sort_ends(c: &mut [DeviceText; 2]) {
    if super::natural_cmp(&c[0], &c[1]) == std::cmp::Ordering::Greater {
        c.swap(0, 1);
    }
}

/// Kind of a further harness part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartKind {
    #[default]
    Accessory,
    CoPack,
    Assembly,
    Component,
}

/// A further part of the harness.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExtraPart {
    pub kind: PartKind,
    pub part: String,
    pub count: u32,
    pub description: String,
    /// Node the part sits at; unset: none.
    pub node: Place,
}

impl Default for ExtraPart {
    fn default() -> Self {
        ExtraPart { kind: PartKind::default(), part: String::new(), count: 1, description: String::new(), node: Place::Unset }
    }
}

impl PartKind {
    pub const ALL: [PartKind; 4] = [PartKind::Accessory, PartKind::CoPack, PartKind::Assembly, PartKind::Component];

    pub fn key(self) -> &'static str {
        match self {
            PartKind::Accessory => "accessory",
            PartKind::CoPack => "co_pack",
            PartKind::Assembly => "assembly",
            PartKind::Component => "component",
        }
    }

    pub fn from_key(key: &str) -> Option<PartKind> {
        PartKind::ALL.into_iter().find(|k| k.key() == key.trim().to_ascii_lowercase())
    }
}

impl FixingKind {
    pub const ALL: [FixingKind; 4] = [FixingKind::Clip, FixingKind::CableTie, FixingKind::Grommet, FixingKind::Bracket];

    pub fn key(self) -> &'static str {
        match self {
            FixingKind::Clip => "clip",
            FixingKind::CableTie => "cable_tie",
            FixingKind::Grommet => "grommet",
            FixingKind::Bracket => "bracket",
        }
    }

    pub fn from_key(key: &str) -> Option<FixingKind> {
        FixingKind::ALL.into_iter().find(|k| k.key() == key.trim().to_ascii_lowercase())
    }

    pub fn title(self) -> &'static str {
        openecraft_i18n::tr(match self {
            FixingKind::Clip => "Clip",
            FixingKind::CableTie => "Cable tie",
            FixingKind::Grommet => "Grommet",
            FixingKind::Bracket => "Bracket",
        })
    }
}

impl ProtectionKind {
    pub const ALL: [ProtectionKind; 5] = [ProtectionKind::Tape, ProtectionKind::Tube, ProtectionKind::CorrugatedTube, ProtectionKind::Sleeve, ProtectionKind::HeatShrink];

    pub fn key(self) -> &'static str {
        match self {
            ProtectionKind::Tape => "tape",
            ProtectionKind::Tube => "tube",
            ProtectionKind::CorrugatedTube => "corrugated_tube",
            ProtectionKind::Sleeve => "sleeve",
            ProtectionKind::HeatShrink => "heat_shrink",
        }
    }

    pub fn from_key(key: &str) -> Option<ProtectionKind> {
        ProtectionKind::ALL.into_iter().find(|k| k.key() == key.trim().to_ascii_lowercase())
    }

    pub fn title(self) -> &'static str {
        openecraft_i18n::tr(match self {
            ProtectionKind::Tape => "Tape",
            ProtectionKind::Tube => "Tube",
            ProtectionKind::CorrugatedTube => "Corrugated tube",
            ProtectionKind::Sleeve => "Braided sleeve",
            ProtectionKind::HeatShrink => "Heat shrink tube",
        })
    }
}

#[cfg(test)]
mod tests;
