//! Data of `crate::harness` that the project file holds (see `docs/architecture.md`).


use openecraft_parts::vec3::V3;
use serde::{Deserialize, Serialize};
use super::connection::ConnectionKey;
use super::device_ref::{DeviceRef, DeviceText};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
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

impl Harness {
    /// Calls `f` with every number of the harness that is a float.
    fn each_float(&mut self, mut f: impl FnMut(&mut f32)) {
        let Harness { length, nodes, segments, protections, fixings, ends, .. } = self;
        f(length);
        for n in nodes {
            n.pos.iter_mut().for_each(&mut f);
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
    pub id: String,
    /// Position, mm (layout coordinates: x right, y down, z from the rear wall).
    pub pos: V3,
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
    pub id: String,
    /// Node ids of both ends.
    pub start: String,
    pub end: String,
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
    pub id: String,
    pub kind: ProtectionKind,
    pub part: String,
    /// Segment id; empty: every segment of the harness.
    pub segment: String,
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
    pub id: String,
    pub kind: FixingKind,
    pub part: String,
    pub segment: String,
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
    /// Node the part sits at; empty: none.
    pub node: String,
}

impl Default for ExtraPart {
    fn default() -> Self {
        ExtraPart { kind: PartKind::default(), part: String::new(), count: 1, description: String::new(), node: String::new() }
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
