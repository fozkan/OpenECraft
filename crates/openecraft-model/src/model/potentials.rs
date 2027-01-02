//! Data of `crate::potentials` that the project file holds (see `docs/architecture.md`).


use serde::{Deserialize, Serialize};
use super::options::Item;
use super::Project;
use openecraft_i18n::tr;

/// Colour and cross-section of wires whose net has no defined potential, and the wire
/// colour codes the project adds to those of IEC 60757.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct WireDefaults {
    pub color: String,
    pub cross_section: String,
    /// Wire type (conductor construction), e.g. `H07V-K`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub wire_type: String,
    /// Part number of the wire.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub part: String,
    /// The defaults also reach the connections of a defined potential, for each value the potential does not
    /// set (decision D-06-1): on in new projects, off where the file does not have it, so that a project
    /// from before shows what it did.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub through_potentials: bool,
    /// Colour codes of the project (`LBU` light blue, `DBU` dark blue), accepted wherever a
    /// wire colour is.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<ColorCode>,
}

/// A wire colour code the project defines: its code (upper case letters), its name and the
/// colour it is drawn in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ColorCode {
    pub code: String,
    pub name: String,
    pub rgb: [u8; 3],
}

/// The highest frequency a potential can be given, in Hz.
pub const MAX_FREQUENCY: f32 = 100_000.0;

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PotentialDef {
    /// Potential name as on the potential connection points, e.g. `L1`.
    pub name: String,
    pub kind: PotentialKind,
    /// e.g. "400 V AC".
    pub voltage: String,
    /// In Hz; 0: not set.
    #[serde(skip_serializing_if = "is_zero")]
    pub frequency: f32,
    /// The potentials a consumer on this one may also be connected to (`N`, `L2`, `L3` for `L1`). Empty: not stated,
    /// nothing is checked.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub counters: Vec<String>,
    /// Wire colour (IEC 60757 code, e.g. "BK", or one of [`WireDefaults::colors`]).
    pub color: String,
    /// e.g. "2.5 mm²".
    pub cross_section: String,
    /// Wire type (conductor construction), e.g. `H07V-K`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub wire_type: String,
    /// Part number of the wire.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub part: String,
    pub description: String,
    /// Layer whose colour, line type and line weight its connections are drawn with
    /// (`openecraft_model::graphics::Look`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub layer: String,
}

/// A connection class (`Control 24 V`, `Safety` …): the colour, cross-section and wire type
/// that the wires referring to it by name take unless set on the wire. Wires of one class
/// stay electrically separate; the class only gives values.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ConnectionClass {
    pub name: String,
    /// Wire colour (IEC 60757 code, e.g. "BU").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub color: String,
    /// e.g. "0.75 mm²".
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cross_section: String,
    /// Conductor construction / type, e.g. H07V-K.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub wire_type: String,
    /// Part number of the wire.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub part: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PotentialKind {
    /// Phase conductor.
    L,
    N,
    Pe,
    DcPlus,
    DcMinus,
    Signal,
    #[default]
    Other,
}

impl WireDefaults {
    pub fn is_default(&self) -> bool {
        *self == WireDefaults::default()
    }
}

impl PotentialKind {
    pub const ALL: [PotentialKind; 7] = [
        PotentialKind::L,
        PotentialKind::N,
        PotentialKind::Pe,
        PotentialKind::DcPlus,
        PotentialKind::DcMinus,
        PotentialKind::Signal,
        PotentialKind::Other,
    ];

    pub fn title(self) -> &'static str {
        match self {
            PotentialKind::L => tr("Phase (L)"),
            PotentialKind::N => tr("Neutral (N)"),
            PotentialKind::Pe => tr("Protective earth (PE)"),
            PotentialKind::DcPlus => tr("DC +"),
            PotentialKind::DcMinus => tr("DC -"),
            PotentialKind::Signal => tr("Signal"),
            PotentialKind::Other => tr("Other"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    /// IEC 60204-1 (machinery): power circuits black, DC control blue.
    Iec60204,
    /// IEC 60445 phase colours: L1 brown, L2 black, L3 grey.
    Iec60445,
}

impl Preset {
    pub const ALL: [Preset; 2] = [Preset::Iec60204, Preset::Iec60445];

    pub fn title(self) -> &'static str {
        match self {
            Preset::Iec60204 => tr("IEC 60204-1 (machinery: phases BK, DC control BU)"),
            Preset::Iec60445 => tr("IEC 60445 (phases BN, BK, GY)"),
        }
    }

    pub fn defs(self) -> Vec<PotentialDef> {
        let phases = match self {
            Preset::Iec60204 => ["BK", "BK", "BK"],
            Preset::Iec60445 => ["BN", "BK", "GY"],
        };
        let def = |name: &str, kind, voltage: &str, color: &str, cs: &str| PotentialDef {
            name: name.into(),
            kind,
            voltage: voltage.into(),
            color: color.into(),
            cross_section: cs.into(),
            ..Default::default()
        };
        vec![
            def("L1", PotentialKind::L, "400 V AC", phases[0], "2.5 mm²"),
            def("L2", PotentialKind::L, "400 V AC", phases[1], "2.5 mm²"),
            def("L3", PotentialKind::L, "400 V AC", phases[2], "2.5 mm²"),
            def("N", PotentialKind::N, "230 V AC", "BU", "2.5 mm²"),
            def("PE", PotentialKind::Pe, "", "GNYE", "2.5 mm²"),
            def("+24V", PotentialKind::DcPlus, "24 V DC", "BU", "0.75 mm²"),
            def("0V", PotentialKind::DcMinus, "24 V DC", "BU", "0.75 mm²"),
        ]
    }

    /// Default for wires without a defined potential (DC control circuits).
    pub fn wire_defaults(self) -> WireDefaults {
        WireDefaults { color: "BU".into(), cross_section: "0.75 mm²".into(), ..Default::default() }
    }
}

/// Gives the counter potentials of `potentials` that name the potential `old` its new name.
pub fn rename_counters(potentials: &mut [PotentialDef], old: &str, new: &str) {
    if !old.is_empty() {
        potentials.iter_mut().flat_map(|d| &mut d.counters).filter(|c| *c == old).for_each(|c| *c = new.to_string());
    }
}

impl Project {
    pub fn potential(&self, name: &str) -> Option<&PotentialDef> {
        self.potentials.iter().find(|p| p.name == name)
    }

    /// The connection class `name`; none for an empty or unknown name.
    pub fn connection_class(&self, name: &str) -> Option<&ConnectionClass> {
        (!name.is_empty()).then(|| self.connection_classes.iter().find(|c| c.name == name)).flatten()
    }

    /// The locked pages whose wires or connection definition points refer to the class `name`:
    /// renaming or removing it would change them.
    pub fn class_released(&self, name: &str) -> super::released::Refusal {
        let off = |item: &Item| match item {
            Item::Wire(w) => w.class == name,
            Item::ConnDef(c) => c.class == name,
            _ => false,
        };
        let uses = |pg: &&super::Page| pg.wires.iter().any(|w| w.class == name) || pg.conn_defs.iter().any(|c| c.class == name) || pg.switched_off_items().iter().any(|s| off(&s.item));
        super::released::Refusal::of(self, self.pages.iter().filter(uses).map(|pg| pg.id))
    }

    /// Gives the wires and connection definition points of class `from` the class `to`
    /// (none for an empty `to`), refused when that would change a released page
    /// ([`Project::class_released`]). Returns the number of wires changed.
    pub fn move_class_references(&mut self, from: &str, to: &str) -> Result<usize, String> {
        let released = self.class_released(from);
        if !released.is_empty() {
            return Err(released.refuse());
        }
        Ok(self.rename_class_references(from, to))
    }

    /// Gives the wires and connection definition points of class `from` the class `to`
    /// (none for an empty `to`), locked pages and switched-off content too. Returns the number of wires changed.
    pub fn rename_class_references(&mut self, from: &str, to: &str) -> usize {
        let mut n = 0;
        for pg in self.whole_pages_mut_if(|pg| pg.wires.iter().any(|w| w.class == from) || pg.conn_defs.iter().any(|c| c.class == from)) {
            for w in pg.wires.iter_mut().filter(|w| w.class == from) {
                w.class = to.to_string();
                n += 1;
            }
            for c in pg.conn_defs.iter_mut().filter(|c| c.class == from) {
                c.class = to.to_string();
            }
        }
        self.each_switched_off_mut(&mut |item| match item {
            Item::Wire(w) if w.class == from => {
                w.class = to.to_string();
                n += 1;
            }
            Item::ConnDef(c) if c.class == from => c.class = to.to_string(),
            _ => {}
        });
        n
    }

    /// Starts the potential definitions of a new project.
    pub fn apply_preset(&mut self, preset: Preset) {
        for d in preset.defs() {
            match self.potentials.iter_mut().find(|p| p.name == d.name) {
                // It names nothing else: that stays.
                Some(p) => *p = PotentialDef { frequency: p.frequency, counters: std::mem::take(&mut p.counters), wire_type: std::mem::take(&mut p.wire_type), part: std::mem::take(&mut p.part), layer: std::mem::take(&mut p.layer), ..d },
                None => self.potentials.push(d),
            }
        }
        // A preset names a colour and a cross-section only.
        let WireDefaults { color, cross_section, .. } = preset.wire_defaults();
        self.wire_defaults = WireDefaults { color, cross_section, ..std::mem::take(&mut self.wire_defaults) };
    }

    /// A new, empty project with the default potential definitions and rules for the ends of cables.
    pub fn new_default() -> Project {
        let mut prj = Project::default();
        prj.wire_settings.cable_ends = super::cable_ends::EndRules::standard();
        prj.apply_preset(Preset::Iec60204);
        prj
    }

    /// A new project of a user: [`Project::new_default`] with an ID of its own.
    pub fn new_with_id() -> Project {
        let mut prj = Project::new_default();
        prj.info.id = crate::uuid::v7();
        prj.wire_defaults.through_potentials = true;
        prj
    }

    /// Gives the project a new ID: a project of its own, whose objects have other GUIDs in
    /// exchange files.
    pub fn renew_id(&mut self) {
        self.set_id(crate::uuid::v7());
    }

    /// Gives the project the ID `id`. Its devices keep theirs, so the groups of the wire numbering by one of them go along
    /// ([`GroupDevice`](super::designation_schemes::GroupDevice)).
    pub fn set_id(&mut self, id: String) {
        let before = std::mem::replace(&mut self.info.id, id);
        let of_schemes = self.designation_schemes.iter_mut().filter_map(|s| s.wires.as_mut()).flat_map(|w| &mut w.groups);
        for device in self.wire_numbering.groups.iter_mut().chain(of_schemes).filter_map(|g| g.device.as_mut()).filter(|d| d.project == before) {
            device.project.clone_from(&self.info.id);
        }
    }

    /// The GUID of the object `id` in exchange files ([`crate::objectid::guid`]).
    pub fn guid(&self, id: u64) -> String {
        crate::objectid::guid(&self.info.id, id)
    }
}
