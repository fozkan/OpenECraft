//! Project data model: project → pages → placed symbols, wires, texts and graphics.
//!
//! Devices are identified by their device tag (e.g. `-K1`). All symbols that share a
//! tag belong to the same device: one *main function* (e.g. the coil) and any number
//! of *auxiliary functions* (e.g. its contacts). Cross references are derived from that.

use openecraft_i18n::{tr, tr_const, tr_fmt};
use crate::geom::{p, P};
use crate::symbols::{Anchor, SymbolRef};
pub use crate::symbols::LabelSide;
pub use panel::Layout;
pub use openecraft_parts::natural_cmp;
pub use openecraft_parts::{Part, PartRef};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::sync::{Mutex, OnceLock};

/// The project property that marks the text sizes of a project as heights of the capitals
/// (ISO 3098): set in every new project, missing in a file of an older version
/// (`text_sizes`).
pub const ISO_TEXT_HEIGHTS: &str = "project.iso_text_heights";

/// Version of the project file format written by this program (see
/// [`crate::archive::convert`]).
pub mod allocation;
pub mod translation;
pub mod wiring;
pub mod marking;
pub mod fluid;
pub mod process;
pub mod options;
pub mod page_templates;
pub mod shared_list;
pub mod lookup;
pub mod page_types;
pub mod records;
pub mod monitored;
pub mod numbering_schemes;
pub mod scripts;
pub mod bill_numbers;
pub mod graphics;
pub mod potentials;
pub mod cable_ends;
pub mod cable_selection;
pub mod wiring_rules;
pub mod checks;
pub mod mounting;
pub mod preplanning;
pub mod macro_box;
pub mod macro_class;
pub mod macros;
pub mod plugs;
pub mod terminal_blocks;
pub mod terminal_order;
pub mod jumper_links;
pub mod part_refs;
pub mod harness;
pub mod config;
pub mod project_template;
pub mod structure;
pub mod structure_levels;
pub mod structure_refs;
pub mod region;
pub mod names;
pub mod by_device;
pub mod name_table;
pub mod foreign_keys;
pub mod device_ref;
pub use by_device::ByDevice;
pub mod subproject;
pub mod review;
pub mod inspection;
pub mod revision;
pub mod revision_style;
pub mod revision_index;
pub mod released;
pub mod protection;
pub mod compare;
pub mod comparison;
pub mod workflow_bundle;
pub mod member_numbering;
pub mod designation_schemes;
pub mod parts_import_scheme;
pub mod connection;
pub mod line;
pub mod properties;
pub mod prop_value;
pub mod prop_rows;
pub mod electrical;
pub mod grid;
pub mod integration;
pub mod field;
pub mod plc_hw;
mod station_cards;
pub mod devdesc;
pub mod symlib;
pub mod forms;
pub mod report_blocks;
pub mod document;
pub mod routing3d;
pub mod panel;
pub mod ops;
pub mod functions;
pub mod safety;
pub mod simulation;
pub mod rules;
pub mod electrofluid;
pub mod frame;
pub mod manufacturing;
pub mod climate;
pub mod lighting;
pub mod props;
pub mod arrangement;
pub mod standards;
pub mod ref_drawing;
pub mod reference_format;
pub use reference_format::ReferenceFormat;
pub use ref_drawing::{RefDrawing, RefLayer};
pub use arrangement::*;
pub mod extra;
pub mod page_graphics;
pub mod unreadable;
pub mod file_format;
pub mod part_symbols;
pub use file_format::FileFormat;
pub use jumper_links::{JumperEnd, JumperLink};
pub use page_graphics::{PageGraphics, PageGraphicsMut, RecentPages};
pub use shared_list::{EnclosureList, PageList, SharedList};
/// The file format this version writes and the newest it reads: 3 has the hidden
/// object ids with the client table ([`crate::objectid`]), 4 the property rows
/// ([`crate::properties::rows`]), 5 a row with a hidden id for each level of a
/// structure identifier ([`crate::structure::segments`]), 6 the identifiers of pages and
/// structure boxes by the id of their row ([`structure_refs`]), 7 those of report blocks and
/// pre-planning segments too, 8 the names of devices, cables and harnesses as rows
/// ([`crate::names`]), then the dated ones up to [`NEWEST_FORMAT`], which names the devices and
/// cables of the holders by id. Every project is written in it ([`Project::file_format`]); files
/// of the formats before are converted when opened ([`crate::archive::convert`]).
pub const FORMAT: FileFormat = NEWEST_FORMAT;
/// The file format 9: standards other than General ([`standards`]), which the builds of
/// format 8 would open as General alone (roadmap 3.6). Only a project that has them and no
/// regions is written in it, so that those builds refuse it and still open every other one.
pub const STANDARDS_FORMAT: FileFormat = FileFormat::counted(9);
/// The file format 10: regions ([`region`]), whose identifiers are written by row, so that a
/// version of an older format refuses the file instead of keeping the regions as unknown data
/// and dropping their rows.
pub const REGIONS_FORMAT: FileFormat = FileFormat::counted(10);
/// The file format 2026.12.20 (0.1.7, the counted format 11
/// of its development builds named after the release) holds connection numbers on points
/// placed for them ([`ConnDef::hidden`]) and points of pre-planned connections
/// ([`ConnDef::from`], [`ConnDef::to`]), and the further placements and auxiliary functions of a
/// device ([`SymbolInst::function`], [`SymbolInst::auxiliary`]), messages accepted by a key
/// that names the objects of the finding ([`checks::Accepted::keyed`]), the counterparts of
/// plugs ([`plugs::PlugData::mate`]) and the order of terminals and plug pins as keys on their
/// symbols ([`SymbolInst::sort_key`]), planned devices refined into a device
/// ([`preplanning::PlannedDevice::refined`]) and planning objects with a kind, container, level
/// of detail or order ([`preplanning::PlannedDevice::object`]). The builds of format 10 (0.1.6)
/// know none of them: they would draw every such point, find no number on the wires, drop the ends
/// of the planned connections, take a further placement for a function of its own, show the
/// accepted messages as open again, drop the couplings of plugs, sort strips by designation and
/// drop the IDs of planned devices and their links to the devices they were refined into, so
/// they refuse the file. Settings of device tags of their own
/// ([`allocation::DeviceTags`]) need it too: their formats are expressions of the format language,
/// which those builds cannot read. A project without them is still written in
/// [`REGIONS_FORMAT`], [`STANDARDS_FORMAT`] or [`FORMAT`].
pub const DATED_FORMAT: FileFormat = FileFormat::dated(2026, 12, 20);
/// The file format 2026.12.21 writes the ids of
/// properties as `"client.counter"` ([`crate::properties::PropId`]; #1211, step b), where
/// [`DATED_FORMAT`] wrote numbers. The builds of 2026.12.20 (0.1.7) would not find the values
/// of the rows, so they refuse the file. Only a project that held a property id (a value
/// row, a property of its own), a part variant (`Part::variant_of`, which those builds would
/// show without the data of its base), a grid operator profile with checks ([`grid::Profile::checks`],
/// which those builds would drop on a save), a dictionary entry with placeholders
/// ([`translation::placeholders::has`], which those builds would take as a literal text), a check scheme with trades ([`checks::CheckScheme::trades`],
/// dropped on a save too), an item number of a symbol or function definition of its own
/// (dropped on a save as well, roadmap 3.7), a symbol with inputs or conditions
/// ([`symlib::SymbolInput`], roadmap 2.48), segment definitions or the hashes of a `refines` link
/// ([`preplanning::Preplanning::definitions`]), a panel item mounted by a pair of points
/// ([`panel::PanelItem::pair`]) or constraints between them ([`panel::Enclosure::constraints`], both dropped on a save too), stored scripts ([`Project::scripts`]), a property text changed at a symbol of a scheme ([`PlacedProp::local`], dropped on a save too) or a PLC station was written in it, also when only an item of a standard
/// holds them; every other stayed in [`DATED_FORMAT`] or older. Since 2026.12.21 the PLC cards, remote I/O and bus connections
/// refer to their station by its ID (roadmap 2.30 PR 2), which 0.1.7 would read as unassigned;
/// opening an older file gives its stations IDs ([`Project::upgrade_plc_ids`]).
pub const PROP_IDS_FORMAT: FileFormat = FileFormat::dated(2026, 12, 21);
/// The newest file format this version reads and writes. 2026.12.28 holds what came after 0.1.8, which writes
/// 2026.12.27 (the format 2026.12.24 of its development builds named after the release): line types of symbol graphics
/// by name ([`crate::symbols::Dash`]), which 0.1.8 cannot read, and the outlines of device boxes
/// ([`SymbolInst::outline`]), what AI agents may change of the checks and the seals of inspection reports and the wiring
/// order of a net ([`ConnDef::order`]) with the rules for it ([`wiring_rules`])
/// and the one a release keeps ([`revision::Revision::wiring`]), which it would drop on a save, as it would the names of drawn shields ([`CableDef::shield_name`]) and the earth resistance of the supply ([`electrical::Supply::earth_resistance`]).
/// A safety subsystem can be without a category and state an identical second channel ([`safety::Subsystem`]), both
/// left out where they say nothing: 0.1.8 would read a missing category as category 3. The installation conditions
/// can name the sizing tables and what those of the NFPA ask for ([`electrical::Conditions::nfpa`]), left out when not
/// set, which 0.1.8 would drop on a save, as it would the unit of cable lengths ([`WireSettings::cable_length_unit`]),
/// the colour of cable cores ([`WireSettings::core_colors`]),
/// the wire type, the part and the length of a definition
/// point ([`ConnDef`]) and the frequency, the counter potentials, the wire type and the part of a potential, a connection class and the project default
/// ([`potentials::WireDefaults`]). 2026.12.22 names the device or cable of a
/// holder by its id in the store form (`{"id": 17}`, roadmap 2.2b PR 5c: symbols, wires, connection
/// and cable definitions, the layout, harnesses, side tables). The builds before would read the ids
/// as no tag, so they refuse the file; every project is written in it. They would also drop the
/// routing rules ([`panel::Layout::route_rules`]), the crossings of the doors
/// ([`panel::Enclosure::door_crossings`]) and the numbering schemes ([`Project::numbering_schemes`]) on a save.
/// 2026.12.24 writes the points of routes laid by hand as steps of the routing rules (roadmap 2.27): the builds
/// before would refuse the steps or drop them. Opening an older file converts its points
/// ([`Project::upgrade_route_points`]). It also names the representation type of a macro box placed from a further
/// type of its macro ([`macro_box::MacroBox::representation`], roadmap 4.2), which the builds before would drop,
/// as they would the connection point a line was left from ([`MovedLine::symbol`], roadmap 1.25).
/// A text of a symbol can have a width factor ([`crate::symbols::Prim::Text`], roadmap 1.22), left out when it is 1.
/// The project can hold files collected from its links ([`Project::collected_files`], roadmap 3.23), which the builds
/// before would drop on a save, as they would the definition of a plug ([`plugs::PlugData::definition`]) and the pins a
/// part is on ([`crate::parts::PartRef::pins`], roadmap F08.15).
/// A symbol can be retired ([`symlib::UserSymbol::retired`], F05.4), left out when it is not.
/// A report block can keep a page for an empty result ([`report_blocks::ReportBlock::empty_page`], roadmap 2.33).
/// The project can have display languages ([`translation::Languages::display`]) and a free text the languages it
/// shows ([`TextItem::languages`], roadmap F22.3), both left out when not set.
/// A part can have mounting points and a macro of its maker (roadmap 4.5), which the builds before would drop on a save.
/// A free text can number the rungs of a ladder ([`TextItem::rungs`], #2766), left out when it does not.
/// A symbol can say that its tag was adopted from a neighbour ([`SymbolInst::adopted`], roadmap F04.4), left out when it was
/// not, which 0.1.8 would drop on a save: the tag counts as typed then.
/// The enclosures can have dimensions on their faces ([`panel::Enclosure::face_dimensions`]) and the layout units it is shown
/// in ([`panel::Layout::units`]), left out where there are none and for mm, which 0.1.8 would drop on a save.
/// The layout can have saved views of its 3D view ([`panel::Layout::views`], F16.6), left out where there are none, which
/// 0.1.8 would drop on a save.
/// A CNC machine can have a program format of its own ([`manufacturing::Dialect::Template`], roadmap F26.5), left out
/// where it has none, which 0.1.8 cannot read, and names of its programs ([`manufacturing::Machine::program_name`],
/// roadmap F26.2), left out at their default, which 0.1.8 would drop on a save.
/// The numbering schemes can hold the order of the tree ([`numbering_schemes::ItemScheme::order`], roadmap 3.7), left out
/// when nothing was moved, which 0.1.8 would drop on a save.
/// A terminal strip can be left out of reports ([`StripData::left_out`], roadmap F08.1), left out where it is in all of
/// them, which 0.1.8 would drop on a save.
/// A project option can be a choice of a group ([`options::ModelOption::group`], roadmap F12.6) and have sections
/// ([`options::ModelOption::sections`]), left out when it is of none and has none, which 0.1.8 would drop on a save.
/// A macro can have a version and a source ([`macros::MacroData`]), and a macro box holds them with the description of its
/// macro ([`macro_box::MacroBox::data`], roadmap F12.4), left out where there are none, which 0.1.8 would drop on a save.
/// The parts can have position numbers of the bill of materials ([`Project::bill_numbers`], roadmap F13.13), left out
/// where none are given, which 0.1.8 would drop on a save.
/// A project can have workflow bundles and the comparison and import scheme it uses ([`workflow_bundle::SchemeBundles`],
/// roadmap 2.53), left out where there are none, which 0.1.8 would drop on a save.
/// The project can have import schemes of parts ([`parts_import_scheme::PartsImportScheme`]) and its parts a class
/// (`openecraft_parts::classes::PartClass`, both roadmap F13.14), left out where there are none, which 0.1.8 would drop on a save.
/// The project can have update schemes of macros ([`macro_box::MacroUpdateScheme`], roadmap F12.5), left out where there are
/// none, which 0.1.8 would drop on a save.
/// Functions can be kept unplaced ([`Project::unplaced_functions`], roadmap F04.12), left out where there are none, which 0.1.8
/// would drop on a save.
/// The project can have a list of monitored parts ([`Project::monitored_parts`], roadmap F04.13), left out where there is
/// none, which 0.1.8 would drop on a save.
/// A terminal can be drawn in pieces ([`SymbolInst::piece`], roadmap F08.9), whose wires the builds before would take
/// for open.
/// The project can have numbering schemes of wires and devices ([`Project::designation_schemes`], roadmap F25.3), and the wire
/// numbering a filter and hidden numbers ([`WireNumbering::filter`], [`WireNumbering::hidden`]), left out when not set, which
/// 0.1.8 would drop on a save.
/// The wire numbering can have groups ([`WireNumbering::groups`]) and a connection definition point the grouping property
/// ([`ConnDef::group`], roadmap F25.4), left out when not set, which 0.1.8 would drop on a save.
/// 2026.12.28 writes numbers as the IDs of the nodes, segments, protections and fixings of harnesses and in what refers to
/// them (roadmap 2.42), where the builds before read texts. Reading an older file gives them ([`harness::Harness`]).
///
/// The one place that names the format of the unreleased work: the format of the last release
/// until a change needs a new one, which is named after the date of that change until its own
/// release renames it after the release's date (`docs/releasing.md`). Development builds thus
/// write a format every later release reads (as older, upgraded with a backup) and no earlier
/// one does.
pub const NEWEST_FORMAT: FileFormat = FileFormat::dated(2026, 12, 28);
/// See [`Project::id_floor`]: equal to every other one, so that it is never compared. The
/// counter, the drawn IDs the source of the pages on disk read after the open, and the counters this program has for itself
/// ([`crate::objectid::Numbers`]).
#[derive(Clone, Debug, Default)]
pub struct IdFloor(pub u64, pub page_graphics::DrawnIds, pub Option<std::sync::Arc<dyn crate::objectid::Numbers>>);

impl IdFloor {
    /// The counter `n` of `client`, or the next one after it that no other program of this computer gives.
    pub fn fit(&self, client: u16, n: u64) -> u64 {
        self.2.as_ref().map_or(n, |reserved| reserved.fit(client, n))
    }

    /// The same for a project edited beside this one (a branch, a program of an agent): counters of its own.
    pub fn apart(&self) -> Option<std::sync::Arc<dyn crate::objectid::Numbers>> {
        self.2.as_ref().map(|reserved| reserved.apart())
    }
}

impl PartialEq for IdFloor {
    fn eq(&self, _: &IdFloor) -> bool {
        true
    }
}

fn legacy_format() -> FileFormat {
    FileFormat::counted(0)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    /// File format version; files of older versions have none (0).
    #[serde(default = "legacy_format")]
    pub format: FileFormat,
    pub info: ProjectInfo,
    #[serde(with = "structure_refs::pages")]
    pub pages: PageList,
    /// Page sections (a tree, siblings in this order); see [`crate::sections`].
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<Section>,
    pub parts: Vec<Part>,
    /// Source-format records retained by importers for data without a native field.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub import_sources: BTreeMap<String, openecraft_parts::Shared<serde_json::Value>>,
    /// The IDs other systems gave the objects ([`foreign_keys`]), set by `TypedOp::ForeignKey`.
    #[serde(default, skip_serializing_if = "foreign_keys::ForeignKeys::is_empty")]
    pub foreign_keys: foreign_keys::ForeignKeys,
    /// Device level data (article assignment etc.) by device; calls by tag ([`ByDevice`]).
    pub devices: ByDevice<DeviceData>,
    /// Panel layout (enclosures, mounting plates, rails, ducts, devices).
    #[serde(serialize_with = "structure_refs::holders")]
    pub layout: Layout,
    pub cables: Vec<Cable>,
    pub wire_numbering: WireNumbering,
    /// How the tags of new devices are made (roadmap 2.31, F25.7).
    #[serde(skip_serializing_if = "allocation::DeviceTags::is_default")]
    pub device_tags: allocation::DeviceTags,
    /// The counters of automatic values (roadmap 2.31).
    #[serde(skip_serializing_if = "allocation::Numbering::is_empty")]
    pub numbering: allocation::Numbering,
    /// Potential definitions (kind, voltage, wire colour and cross-section).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub potentials: Vec<potentials::PotentialDef>,
    /// Wire colour and cross-section of nets without a defined potential.
    #[serde(skip_serializing_if = "potentials::WireDefaults::is_default")]
    pub wire_defaults: potentials::WireDefaults,
    /// Connection classes: colour, cross-section and wire type that wires refer to by name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub connection_classes: Vec<potentials::ConnectionClass>,
    /// Wires are drawn in their colour (schematic, PDF, SVG).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub wire_colors: bool,
    /// How wires cross and connect (jumps, T-connections) and follow a move.
    #[serde(skip_serializing_if = "WireSettings::is_default")]
    pub wire_settings: WireSettings,
    /// Terminal strip data (order, jumpers, spare terminals) keyed by strip tag.
    #[serde(skip_serializing_if = "ByDevice::is_empty")]
    pub strips: ByDevice<StripData>,
    /// Plug data (pin order) keyed by plug tag.
    #[serde(skip_serializing_if = "ByDevice::is_empty")]
    pub plugs: ByDevice<plugs::PlugData>,
    /// PLC card data (start address, rack / slot) keyed by card tag.
    #[serde(skip_serializing_if = "ByDevice::is_empty")]
    pub plc_cards: ByDevice<PlcCard>,
    /// PLC stations, bus systems, bus connections and device descriptions.
    #[serde(skip_serializing_if = "plc_hw::Hardware::is_empty", serialize_with = "structure_refs::holders")]
    pub plc: plc_hw::Hardware,
    /// Released revisions, oldest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub revisions: Vec<revision::Revision>,
    /// Wire harnesses with the connections they contain.
    #[serde(skip_serializing_if = "Vec::is_empty", serialize_with = "structure_refs::holders")]
    pub harnesses: Vec<harness::Harness>,
    /// Project symbol library (user symbols).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub symbols: symlib::SymbolList,
    /// Title blocks and report forms.
    pub forms: forms::Forms,
    /// Report blocks: report pages generated and updated together.
    #[serde(skip_serializing_if = "Vec::is_empty", with = "structure_refs::pages")]
    pub report_blocks: Vec<report_blocks::ReportBlock>,
    /// Options and generation rules of the configurator.
    #[serde(skip_serializing_if = "config::Configuration::is_empty")]
    pub configuration: config::Configuration,
    /// Name, parameters and formulas of a project template (`crate::project_templates`).
    #[serde(skip_serializing_if = "project_template::TemplateDefinition::is_empty")]
    pub template: project_template::TemplateDefinition,
    /// Marker texts and materials.
    #[serde(skip_serializing_if = "marking::Settings::is_default")]
    pub marking: marking::Settings,
    /// Defaults and numbering of hoses / pipes.
    #[serde(skip_serializing_if = "fluid::FluidSettings::is_default", serialize_with = "structure_refs::holders")]
    pub fluid: fluid::FluidSettings,
    /// PCT loops of the pre-planning.
    #[serde(skip_serializing_if = "Vec::is_empty", serialize_with = "structure_refs::holders")]
    pub pct_loops: Vec<process::PctLoop>,
    /// Source and target languages of the project texts with their dictionary.
    #[serde(skip_serializing_if = "translation::Languages::is_default")]
    pub languages: translation::Languages,
    /// Wired / problem marks of the wiring assistant.
    #[serde(skip_serializing_if = "Vec::is_empty", serialize_with = "structure_refs::holders")]
    pub wiring_marks: Vec<wiring::WiringMark>,
    /// Mounted / problem marks of the mounting assistant.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mounting_marks: Vec<mounting::MountingMark>,
    /// Pre-planning: segments with planned devices, segment templates.
    #[serde(skip_serializing_if = "preplanning::Preplanning::is_empty", with = "structure_refs::pages")]
    pub preplanning: preplanning::Preplanning,
    /// Structure management: defined identifiers, aspects of the pages, work areas.
    #[serde(skip_serializing_if = "structure::Structures::is_default")]
    pub structures: structure::Structures,
    /// Page templates defined for the project.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub page_templates: Vec<page_templates::PageTemplate>,
    /// The page types of the project (roadmap 2.38): its own and those taking the place of a built-in one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub page_types: Vec<page_types::PageType>,
    /// The stored scripts of the project (roadmap 2.44), each a command `script_<name>`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scripts: Vec<scripts::Script>,
    /// The numbering schemes of the project (roadmap 3.7), by the kind they number; a kind without one takes the
    /// shipped scheme (`openecraft_core::item_numbers::schemes`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub numbering_schemes: Vec<numbering_schemes::ItemScheme>,
    /// The comparison schemes of the project (roadmap 2.25), beside the shipped one
    /// (`openecraft_core::compare::matching::scheme`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub comparison_schemes: Vec<comparison::ComparisonScheme>,
    /// The workflow bundles of the project (roadmap 2.53) and the comparison and import scheme it uses.
    #[serde(skip_serializing_if = "workflow_bundle::SchemeBundles::is_default")]
    pub scheme_bundles: workflow_bundle::SchemeBundles,
    /// The numbering rules of terminals and plug pins kept by a name (roadmap F08.13).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub member_numberings: Vec<member_numbering::MemberNumbering>,
    /// The numbering schemes of wires and devices and the filters of a run (roadmap F25.3). [`Project::wire_numbering`]
    /// and [`Project::device_tags`] are the project's copies of those it uses.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub designation_schemes: Vec<designation_schemes::DesignationScheme>,
    /// The schemes BMEcat catalogs are imported with (roadmap F13.14).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parts_import_schemes: Vec<parts_import_scheme::PartsImportScheme>,
    /// The files collected from the links of the project (roadmap 3.23), each name once: a link `document:<name>`
    /// means the one of that name (`openecraft_core::collected_files`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub collected_files: Vec<document::Document>,
    /// The parts the project is meant to use, with their number (roadmap F04.13).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub monitored_parts: Vec<monitored::MonitoredPart>,
    /// The macros with parameters the project uses (roadmap 2.49, library kind `component_class`), as the library they
    /// were inserted from had them: a placed one can be updated without that library. Also every macro a configuration
    /// can contain ([`config::ConfigInstance`]), with parameters or not.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub component_classes: Vec<openecraft_parts::Shared<macros::Macro>>,
    /// Which placed macros an update takes, kept by a name (roadmap F12.5).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub macro_update_schemes: Vec<macro_box::MacroUpdateScheme>,
    /// The position numbers of the bill of materials (roadmap F13.13).
    #[serde(skip_serializing_if = "bill_numbers::BillNumbers::is_empty")]
    pub bill_numbers: bill_numbers::BillNumbers,
    /// The kinds of the records of plugins (roadmap 2.47), by their key `<plugin>.<name>`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub record_kinds: BTreeMap<String, records::RecordKind>,
    /// The records of plugins by their hidden ID, set by `TypedOp::Record`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub records: BTreeMap<u64, records::Record>,
    /// Layers of graphics, texts, dimensions and images (visibility, locking, print).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<graphics::Layer>,
    /// The line-type table: line types beside the built-in ones (`graphics::find_line_type`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub line_types: Vec<graphics::LineTypeDef>,
    /// Layers that new graphics, texts, dimensions and images land on.
    #[serde(skip_serializing_if = "graphics::DefaultLayers::is_default")]
    pub default_layers: graphics::DefaultLayers,
    /// Plot style table (imported `.ctb` / `.stb`) applied to the printed output.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plot_table: Option<graphics::PlotTable>,
    /// Approvers of revisions (release workflow).
    #[serde(skip_serializing_if = "revision::Workflow::is_default")]
    pub workflow: revision::Workflow,
    /// Stored states of the whole project of older files: read, never written. Reading turns them
    /// into revisions ([`Project::take_baselines`], #1178), so it is empty after it.
    #[serde(skip_serializing)]
    pub baselines: Vec<compare::Baseline>,
    /// Comments, redline / greenline markup, approvals and change requests.
    #[serde(skip_serializing_if = "review::Review::is_empty", serialize_with = "structure_refs::holders")]
    pub review: review::Review,
    /// Results of the inspection and test of the installation, per circuit.
    #[serde(skip_serializing_if = "inspection::Inspection::is_empty", serialize_with = "structure_refs::holders")]
    pub inspection: inspection::Inspection,
    /// Supply, installation conditions, safety functions and rule sets.
    #[serde(skip_serializing_if = "electrical::Electrical::is_default", serialize_with = "structure_refs::holders")]
    pub electrical: electrical::Electrical,
    /// Country, grid operator and site of the grid connection and the profiles of
    /// grid operators the project brings along (`crate::grid`).
    #[serde(skip_serializing_if = "grid::Grid::is_default")]
    pub grid: grid::Grid,
    /// User defined properties, function definitions and placement schemes.
    #[serde(skip_serializing_if = "properties::Library::is_empty")]
    pub property_db: properties::Library,
    /// Whether macros bring their property definitions along when inserted.
    #[serde(skip_serializing_if = "properties::AcceptProperties::is_default")]
    pub accept_properties_from_macros: properties::AcceptProperties,
    /// Field wiring: plant layout, route network, bonding and cable accessories.
    #[serde(skip_serializing_if = "field::Field::is_empty", serialize_with = "structure_refs::holders")]
    pub field: field::Field,
    /// Subprojects taken out of this project, or the project this one was taken from.
    #[serde(skip_serializing_if = "subproject::Subprojects::is_empty")]
    pub subprojects: subproject::Subprojects,
    /// Options that show or hide model content.
    #[serde(skip_serializing_if = "options::ModelOptions::is_empty", serialize_with = "structure_refs::holders")]
    pub model_options: options::ModelOptions,
    /// How cross references are shown (format, structure, interruption points).
    #[serde(skip_serializing_if = "CrossRefs::is_default")]
    pub xref: CrossRefs,
    /// Checks switched off, message levels and accepted messages of the project check.
    #[serde(skip_serializing_if = "checks::CheckSettings::is_default")]
    pub check_settings: checks::CheckSettings,
    /// The revision styles and the one the project marks its changes with (roadmap 3.19).
    #[serde(skip_serializing_if = "revision_style::RevisionMarking::is_default")]
    pub revision_marking: revision_style::RevisionMarking,
    /// Protected objects and devices (roadmap 2.36).
    #[serde(skip_serializing_if = "protection::Protections::is_empty")]
    pub protection: protection::Protections,
    /// Links to ERP, PDM, PLM, ECAD, MCAD, procurement and wiring machines.
    #[serde(skip_serializing_if = "integration::Integration::is_empty")]
    pub integration: integration::Integration,
    /// The clients that created objects ([`crate::objectid`]): who each client number
    /// of an object id stands for.
    pub clients: crate::objectid::Clients,
    /// The names of the devices by hidden id (roadmap 2.2b PR 2, [`name_table::NameTable`]):
    /// the id follows a rename. Written as the map `device_ids` by tag; the store form writes
    /// the rows of `stored_names` instead.
    #[serde(rename = "device_ids", skip_serializing_if = "name_table::NameTable::skip")]
    pub names: name_table::NameTable,
    /// The names of devices, cables and harnesses as rows: the store form only
    /// ([`crate::names`]); never filled in memory.
    #[serde(rename = "names", skip_serializing_if = "names::Stored::skip")]
    pub stored_names: names::Stored,
    /// The hidden IDs of the library items (UUIDv7, roadmap 3.4) by kind and key
    /// ([`Project::sync_library_ids`]): the ID follows a rename. An item without one has
    /// the ID derived from its key ([`Project::library_id`]). A project folder writes
    /// them into the library files (`storage::library`), not into `project.json`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub library_ids: BTreeMap<String, BTreeMap<String, String>>,
    /// The project's ordered standards, the pins and the items of the standards other than
    /// General (roadmap 3.6, [`standards`]); none: General alone.
    #[serde(skip_serializing_if = "standards::Standards::is_default")]
    pub standards: standards::Standards,
    /// Values of custom and unit properties by object and property id
    /// ([`crate::properties::rows`]), also rows this version cannot read.
    #[serde(skip_serializing_if = "crate::model::prop_rows::PropRows::is_empty")]
    pub property_rows: crate::model::prop_rows::PropRows,
    /// Scenarios of the simulation (`crate::simulation`).
    #[serde(skip_serializing_if = "simulation::Simulation::is_empty", serialize_with = "structure_refs::holders")]
    pub simulation: simulation::Simulation,
    pub next_id: u64,
    /// Client this working copy creates objects for (not stored; 0: a local install).
    #[serde(skip)]
    pub client: u16,
    /// Counter below which this working copy gives no new id (not stored, never
    /// compared): what the computer gave before ([`crate::working_copy`]) and, after an
    /// undo, what was given before it, so that neither undo nor a branch switch gives an
    /// id twice.
    #[serde(skip)]
    pub id_floor: IdFloor,
    /// Lookup table of the user symbols (not stored, never compared).
    #[serde(skip)]
    pub symbol_cache: crate::symlib::SymbolCache,
    /// Where the functions of further placements are drawn (not stored, never compared).
    #[serde(skip)]
    pub function_places: crate::placements::FunctionPlaces,
    /// Fields this version does not know, kept as they were read ([`extra::Extra`]).
    #[serde(flatten, skip_serializing_if = "extra::Extra::is_empty")]
    pub extra: extra::Extra,
}

impl Project {
    /// A copy without its pages, for the queries of the analysis that hold the pages apart.
    /// Lists every field, so a new one is a compile error here until it is copied.
    pub fn without_pages(&self) -> Project {
        let Project { format, info, pages: _, sections, parts, import_sources, foreign_keys, devices, layout, cables, wire_numbering, device_tags, numbering, potentials, wire_defaults, connection_classes, wire_colors, wire_settings, strips, plugs, plc_cards, plc, revisions, harnesses, symbols, forms, report_blocks, configuration, template, marking, fluid, pct_loops, languages, wiring_marks, mounting_marks, preplanning, structures, page_templates, page_types, scripts, numbering_schemes, comparison_schemes, scheme_bundles, member_numberings, designation_schemes, parts_import_schemes, collected_files, monitored_parts, component_classes, macro_update_schemes, bill_numbers, record_kinds, records, layers, line_types, default_layers, plot_table, workflow, baselines, review, inspection, electrical, grid, property_db, accept_properties_from_macros, field, subprojects, model_options, xref, check_settings, revision_marking, protection, integration, clients, names, stored_names: _, library_ids, standards, property_rows, simulation, next_id, client, id_floor, symbol_cache, function_places, extra } = self;
        Project {
            format: *format,
            info: info.clone(),
            pages: PageList::new(),
            sections: sections.clone(),
            parts: parts.clone(),
            import_sources: import_sources.clone(),
            foreign_keys: foreign_keys.clone(),
            devices: devices.clone(),
            layout: layout.clone(),
            cables: cables.clone(),
            wire_numbering: wire_numbering.clone(),
            device_tags: device_tags.clone(),
            numbering: numbering.clone(),
            potentials: potentials.clone(),
            wire_defaults: wire_defaults.clone(),
            connection_classes: connection_classes.clone(),
            wire_colors: *wire_colors,
            wire_settings: wire_settings.clone(),
            strips: strips.clone(),
            plugs: plugs.clone(),
            plc_cards: plc_cards.clone(),
            plc: plc.clone(),
            revisions: revisions.clone(),
            harnesses: harnesses.clone(),
            symbols: symbols.clone(),
            forms: forms.clone(),
            report_blocks: report_blocks.clone(),
            configuration: configuration.clone(),
            template: template.clone(),
            marking: marking.clone(),
            fluid: fluid.clone(),
            pct_loops: pct_loops.clone(),
            languages: languages.clone(),
            wiring_marks: wiring_marks.clone(),
            mounting_marks: mounting_marks.clone(),
            preplanning: preplanning.clone(),
            structures: structures.clone(),
            page_templates: page_templates.clone(),
            page_types: page_types.clone(),
            scripts: scripts.clone(),
            numbering_schemes: numbering_schemes.clone(),
            comparison_schemes: comparison_schemes.clone(),
            scheme_bundles: scheme_bundles.clone(),
            member_numberings: member_numberings.clone(),
            designation_schemes: designation_schemes.clone(),
            parts_import_schemes: parts_import_schemes.clone(),
            collected_files: collected_files.clone(),
            monitored_parts: monitored_parts.clone(),
            component_classes: component_classes.clone(),
            macro_update_schemes: macro_update_schemes.clone(),
            bill_numbers: bill_numbers.clone(),
            record_kinds: record_kinds.clone(),
            records: records.clone(),
            layers: layers.clone(),
            line_types: line_types.clone(),
            default_layers: default_layers.clone(),
            plot_table: plot_table.clone(),
            workflow: workflow.clone(),
            baselines: baselines.clone(),
            review: review.clone(),
            inspection: inspection.clone(),
            electrical: electrical.clone(),
            grid: grid.clone(),
            property_db: property_db.clone(),
            accept_properties_from_macros: *accept_properties_from_macros,
            field: field.clone(),
            subprojects: subprojects.clone(),
            model_options: model_options.clone(),
            xref: xref.clone(),
            check_settings: check_settings.clone(),
            revision_marking: revision_marking.clone(),
            protection: protection.clone(),
            simulation: simulation.clone(),
            integration: integration.clone(),
            clients: clients.clone(),
            names: names.clone(),
            stored_names: Default::default(),
            library_ids: library_ids.clone(),
            standards: standards.clone(),
            property_rows: property_rows.clone(),
            next_id: *next_id,
            client: *client,
            id_floor: id_floor.clone(),
            symbol_cache: symbol_cache.clone(),
            function_places: function_places.clone(),
            extra: extra.clone(),
        }
    }
}

impl Default for Project {
    fn default() -> Self {
        let mut prj = Project {
            format: FORMAT,
            info: ProjectInfo::default(),
            pages: PageList::new(),
            sections: Vec::new(),
            parts: Vec::new(),
            import_sources: BTreeMap::new(),
            foreign_keys: Default::default(),
            devices: ByDevice::new(),
            layout: Layout::default(),
            cables: Vec::new(),
            wire_numbering: WireNumbering::default(),
            device_tags: Default::default(),
            numbering: Default::default(),
            potentials: Vec::new(),
            wire_defaults: Default::default(),
            connection_classes: Vec::new(),
            wire_colors: false,
            wire_settings: Default::default(),
            strips: ByDevice::new(),
            plugs: ByDevice::new(),
            plc_cards: ByDevice::new(),
            plc: Default::default(),
            revisions: Vec::new(),
            harnesses: Vec::new(),
            symbols: Default::default(),
            forms: Default::default(),
            report_blocks: Vec::new(),
            marking: Default::default(),
            configuration: Default::default(),
            template: Default::default(),
            fluid: Default::default(),
            pct_loops: Vec::new(),
            wiring_marks: Vec::new(),
            mounting_marks: Vec::new(),
            preplanning: Default::default(),
            languages: Default::default(),
            structures: Default::default(),
            page_templates: Vec::new(),
            page_types: Vec::new(),
            scripts: Vec::new(),
            numbering_schemes: Vec::new(),
            comparison_schemes: Vec::new(),
            scheme_bundles: Default::default(),
            member_numberings: Vec::new(),
            designation_schemes: Vec::new(),
            parts_import_schemes: Vec::new(),
            collected_files: Vec::new(),
            monitored_parts: Vec::new(),
            component_classes: Vec::new(),
            macro_update_schemes: Vec::new(),
            bill_numbers: Default::default(),
            record_kinds: Default::default(),
            records: Default::default(),
            layers: Vec::new(),
            line_types: Vec::new(),
            default_layers: Default::default(),
            plot_table: None,
            workflow: Default::default(),
            baselines: Vec::new(),
            review: Default::default(),
            inspection: Default::default(),
            electrical: Default::default(),
            grid: Default::default(),
            property_db: Default::default(),
            field: Default::default(),
            subprojects: Default::default(),
            model_options: Default::default(),
            check_settings: Default::default(),
            revision_marking: Default::default(),
            protection: protection::Protections::default(),
            xref: Default::default(),
            accept_properties_from_macros: Default::default(),
            integration: Default::default(),
            clients: Default::default(),
            names: name_table::NameTable::new(),
            stored_names: Default::default(),
            library_ids: BTreeMap::new(),
            standards: Default::default(),
            property_rows: Default::default(),
            simulation: Default::default(),
            next_id: 1,
            client: 0,
            id_floor: IdFloor::default(),
            symbol_cache: Default::default(),
            function_places: Default::default(),
            extra: Default::default(),
        };
        let id = prj.new_id();
        prj.pages.push(Page::new(id, "1", "Schematic", PageKind::Schematic));
        prj
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectInfo {
    /// The permanent ID of the project (a UUID, given when it is created; empty in older
    /// files): with the id of an object it makes the GUID of the object in exchange files
    /// ([`crate::objectid::guid`]).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub id: String,
    pub name: String,
    pub description: String,
    pub company: String,
    pub creator: String,
    pub date: String,
    pub revision: String,
    /// Project property values ([`crate::properties`]) and free project properties,
    /// shown in title blocks as `{prop:Name}`.
    /// Empty when a file has none, without the mark of a new project's [`ISO_TEXT_HEIGHTS`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, String>,
    /// Logo of the project (e.g. the customer's): shown on the cover page and by the
    /// image elements of title blocks and report forms that have no picture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logo: Option<forms::Picture>,
    /// Where the cover page shows the logo; none: above the project name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_logo: Option<CoverLogo>,
}

/// Area of the logo on the cover page in mm from the top left corner of the drawing
/// area; the logo is fitted into it keeping its aspect ratio.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CoverLogo {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Default for ProjectInfo {
    fn default() -> Self {
        ProjectInfo {
            id: String::new(),
            name: "New project".into(),
            description: String::new(),
            company: String::new(),
            creator: String::new(),
            date: String::new(),
            revision: "A".into(),
            // New: its text sizes are heights of the capitals (`text_sizes`).
            properties: BTreeMap::from([(ISO_TEXT_HEIGHTS.to_string(), "true".to_string())]),
            logo: None,
            cover_logo: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PageKind {
    Schematic,
    Cover,
    Report(ReportId),
    /// 2D model view of the mounting plate of an enclosure (enclosure id).
    Mounting(u64),
    /// Drilling pattern of the faces of an enclosure (enclosure id): the holes and
    /// cutouts with their dimensions.
    Drilling(u64),
    /// Overview drawing (single-line, block diagram): symbols and wires are drawn
    /// but not evaluated.
    Overview,
    /// Free graphics (layout sketches, notes): not evaluated.
    Graphic,
    /// An embedded file (PDF, Office document, image).
    Document,
    /// Installation plan of a level of a building (level id): the rooms with their
    /// doors and windows and the installation devices with their symbols, tags and
    /// circuits; what it shows is [`Page::plan`].
    InstallationPlan(u64),
    /// 3D model view of an enclosure (enclosure id) in a parallel projection; what it
    /// shows is [`Page::model`].
    Model(u64),
}

impl PageKind {
    pub fn label(self) -> String {
        match self {
            PageKind::Schematic => tr("Schematic (multi-line)").into(),
            PageKind::Cover => tr("Cover sheet").into(),
            PageKind::Report(r) => tr_fmt!("Report: {}", r.title()),
            PageKind::Mounting(_) => tr("Mounting layout").into(),
            PageKind::Drilling(_) => tr("Drilling pattern").into(),
            PageKind::Overview => tr("Overview (not evaluated)").into(),
            PageKind::Graphic => tr("Graphics").into(),
            PageKind::Document => tr("Document (embedded file)").into(),
            PageKind::InstallationPlan(_) => tr("Installation plan").into(),
            PageKind::Model(_) => tr("Model view").into(),
        }
    }

    /// The enclosure a mounting layout, drilling pattern or model view page shows.
    pub fn enclosure(self) -> Option<u64> {
        match self {
            PageKind::Mounting(id) | PageKind::Drilling(id) | PageKind::Model(id) => Some(id),
            _ => None,
        }
    }

    /// Pages drawn by hand (symbols, wires, texts, graphics).
    pub fn is_drawing(self) -> bool {
        matches!(self, PageKind::Schematic | PageKind::Overview | PageKind::Graphic)
    }

    /// Pages that take texts, graphics and pictures by hand, if no symbols and wires.
    pub fn takes_graphics(self) -> bool {
        self.is_drawing() || matches!(self, PageKind::Mounting(_) | PageKind::Model(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
pub enum ReportKind {
    TableOfContents,
    DeviceList,
    BillOfMaterials,
    TerminalDiagram,
    TerminalLineup,
    TerminalStripOverview,
    TerminalConnections,
    /// The terminal diagram with a row for each pair of an external and an internal connection point.
    TerminalPoints,
    PlugDiagram,
    PinConnections,
    ConnectionList,
    DeviceConnections,
    PlcAssignment,
    PotentialList,
    PanelWiring,
    CableOverview,
    CableDiagram,
    CableConnections,
    CableSizing,
    RevisionOverview,
    HarnessData,
    DuctFill,
    PanelLegend,
    /// Holes and cutouts of the faces of the enclosures with their dimensions.
    DrillingPattern,
    /// Every cutout of the sheets with its shape, place and size.
    CutoutLegend,
    Climate,
    /// Temperature-rise verification of the enclosures by calculation (IEC 61439-1,
    /// 10.10.4: permissible power loss, IEC/TR 60890).
    TemperatureRise,
    Marking,
    HoseList,
    PctLoops,
    FluidNetlist,
    HoseConfiguration,
    TubingList,
    FluidDeviceGroups,
    ElectroFluid,
    RoutingList,
    BundleList,
    ShortCircuit,
    Selectivity,
    LoadCalculation,
    PowerSupplyBudget,
    SafetyFunctions,
    Verification,
    /// Inspection and test report of the installation (`crate::inspection`): the circuits.
    Inspection,
    /// Its data, visual inspection and verdict.
    InspectionSummary,
    /// Its sources of SELV, PELV and separated circuits.
    InspectionSources,
    FieldRouting,
    Bonding,
    RackElevation,
    PvStrings,
    InstallationCircuits,
    /// The rooms with the light they ask for and the light their luminaires give.
    Lighting,
    /// The identifiers and codes of the structure with their descriptions.
    StructureOverview,
    /// Cable lengths summed per cable type.
    CableTotals,
    /// Wiring ducts and mounting rails summed per part, with the stock bars needed.
    DuctsRailsTotals,
    /// The devices of each distribution board the user operates (protective, residual
    /// current and surge protective devices, switches) as a tree.
    BoardOverview,
    /// The copper bars developed flat; its graphical form draws each bar.
    CopperBars,
    /// The ratings of each assembly (IEC 61439) with what it is built into.
    AssemblyRatings,
    /// The KNX devices with their individual addresses, lines and bus current.
    KnxDevices,
    /// Every part where it is used, not summed (the bill of materials sums them).
    DevicePartsList,
    PlugOverview,
    PartCompanies,
    SymbolOverview,
    /// Title blocks, report forms and report definitions with the pages that use them.
    FormsOverview,
    FrameOverview,
    OptionsOverview,
    ConnectionTracking,
    /// The assemblies the project uses with their components.
    AssemblyOverview,
    /// The PLC cards with their place, the points used and the addresses they take.
    PlcCardOverview,
    /// The data of the project itself, for a title page.
    TitlePage,
    /// The macros placed on the pages with their variant and the values of their placeholders.
    PlacedMacros,
}

impl ReportKind {
    pub const ALL: [ReportKind; 71] = [
        ReportKind::TableOfContents,
        ReportKind::StructureOverview,
        ReportKind::DeviceList,
        ReportKind::BillOfMaterials,
        ReportKind::DevicePartsList,
        ReportKind::PartCompanies,
        ReportKind::TerminalDiagram,
        ReportKind::TerminalLineup,
        ReportKind::TerminalStripOverview,
        ReportKind::TerminalConnections,
        ReportKind::TerminalPoints,
        ReportKind::PlugDiagram,
        ReportKind::PinConnections,
        ReportKind::PlugOverview,
        ReportKind::ConnectionList,
        ReportKind::DeviceConnections,
        ReportKind::PlcAssignment,
        ReportKind::PotentialList,
        ReportKind::PanelWiring,
        ReportKind::CableOverview,
        ReportKind::CableTotals,
        ReportKind::CableDiagram,
        ReportKind::CableConnections,
        ReportKind::CableSizing,
        ReportKind::RevisionOverview,
        ReportKind::HarnessData,
        ReportKind::DuctFill,
        ReportKind::DuctsRailsTotals,
        ReportKind::CopperBars,
        ReportKind::PanelLegend,
        ReportKind::DrillingPattern,
        ReportKind::CutoutLegend,
        ReportKind::Climate,
        ReportKind::TemperatureRise,
        ReportKind::Marking,
        ReportKind::HoseList,
        ReportKind::PctLoops,
        ReportKind::FluidNetlist,
        ReportKind::HoseConfiguration,
        ReportKind::TubingList,
        ReportKind::FluidDeviceGroups,
        ReportKind::ElectroFluid,
        ReportKind::RoutingList,
        ReportKind::BundleList,
        ReportKind::ShortCircuit,
        ReportKind::Selectivity,
        ReportKind::LoadCalculation,
        ReportKind::PowerSupplyBudget,
        ReportKind::SafetyFunctions,
        ReportKind::Verification,
        ReportKind::Inspection,
        ReportKind::InspectionSummary,
        ReportKind::InspectionSources,
        ReportKind::FieldRouting,
        ReportKind::Bonding,
        ReportKind::RackElevation,
        ReportKind::PvStrings,
        ReportKind::InstallationCircuits,
        ReportKind::Lighting,
        ReportKind::BoardOverview,
        ReportKind::AssemblyRatings,
        ReportKind::KnxDevices,
        ReportKind::SymbolOverview,
        ReportKind::FormsOverview,
        ReportKind::FrameOverview,
        ReportKind::OptionsOverview,
        ReportKind::ConnectionTracking,
        ReportKind::AssemblyOverview,
        ReportKind::PlcCardOverview,
        ReportKind::TitlePage,
        ReportKind::PlacedMacros,
    ];

    /// English catalog key of the title.
    pub fn title_key(self) -> &'static str {
        match self {
            ReportKind::TableOfContents => tr_const!("Table of contents"),
            ReportKind::DeviceList => tr_const!("Device list"),
            ReportKind::BillOfMaterials => tr_const!("Bill of materials"),
            ReportKind::TerminalDiagram => tr_const!("Terminal diagram"),
            ReportKind::TerminalLineup => tr_const!("Terminal line-up"),
            ReportKind::TerminalStripOverview => tr_const!("Terminal strip overview"),
            ReportKind::TerminalConnections => tr_const!("Terminal connection diagram"),
            ReportKind::TerminalPoints => tr_const!("Terminal diagram by connection point"),
            ReportKind::PlugDiagram => tr_const!("Plug diagram"),
            ReportKind::PinConnections => tr_const!("Pin connection diagram"),
            ReportKind::DeviceConnections => tr_const!("Device connection diagram"),
            ReportKind::ConnectionList => tr_const!("Connection list"),
            ReportKind::PlcAssignment => tr_const!("PLC assignment list"),
            ReportKind::PotentialList => tr_const!("Potential overview"),
            ReportKind::PanelWiring => tr_const!("Wire list (panel routing)"),
            ReportKind::CableOverview => tr_const!("Cable overview"),
            ReportKind::CableDiagram => tr_const!("Cable diagram"),
            ReportKind::CableConnections => tr_const!("Cable connection diagram"),
            ReportKind::PanelLegend => tr_const!("Panel legend"),
            ReportKind::CableSizing => tr_const!("Cable sizing (voltage drop)"),
            ReportKind::RevisionOverview => tr_const!("Revision overview (changes)"),
            ReportKind::HarnessData => tr_const!("Harness data"),
            ReportKind::DuctFill => tr_const!("Duct fill levels"),
            ReportKind::DrillingPattern => tr_const!("Drilling pattern"),
            ReportKind::CutoutLegend => tr_const!("Cutout legend"),
            ReportKind::Climate => tr_const!("Enclosure climate"),
            ReportKind::TemperatureRise => tr_const!("Temperature-rise verification (IEC 61439-1)"),
            ReportKind::Marking => tr_const!("Marking"),
            ReportKind::HoseList => tr_const!("Hose list"),
            ReportKind::PctLoops => tr_const!("PCT loop overview"),
            ReportKind::FluidNetlist => tr_const!("Fluid netlist"),
            ReportKind::HoseConfiguration => tr_const!("Hose configuration"),
            ReportKind::TubingList => tr_const!("Tubing / piping list"),
            ReportKind::FluidDeviceGroups => tr_const!("Fluid device groups"),
            ReportKind::ElectroFluid => tr_const!("Electro-fluid cross reference"),
            ReportKind::RoutingList => tr_const!("Routing list (3D)"),
            ReportKind::BundleList => tr_const!("Bundle list"),
            ReportKind::ShortCircuit => tr_const!("Short circuit and disconnection"),
            ReportKind::Selectivity => tr_const!("Selectivity"),
            ReportKind::LoadCalculation => tr_const!("Load calculation"),
            ReportKind::PowerSupplyBudget => tr_const!("Power supply load budget"),
            ReportKind::SafetyFunctions => tr_const!("Safety functions (ISO 13849-1)"),
            ReportKind::Verification => tr_const!("Rule set verification"),
            ReportKind::Inspection => tr_const!("Inspection and test report"),
            ReportKind::InspectionSummary => tr_const!("Inspection and test report: summary"),
            ReportKind::InspectionSources => tr_const!("Inspection and test report: SELV, PELV and separation"),
            ReportKind::FieldRouting => tr_const!("Field cable routing"),
            ReportKind::Bonding => tr_const!("Equipotential bonding"),
            ReportKind::RackElevation => tr_const!("19-inch rack elevation"),
            ReportKind::PvStrings => tr_const!("PV strings"),
            ReportKind::InstallationCircuits => tr_const!("Installation circuits (cable lengths, voltage drop)"),
            ReportKind::Lighting => tr_const!("Lighting of the rooms (illuminance)"),
            ReportKind::StructureOverview => tr_const!("Structure overview"),
            ReportKind::CableTotals => tr_const!("Cable totals per type"),
            ReportKind::DuctsRailsTotals => tr_const!("Duct and rail totals (stock bars)"),
            ReportKind::BoardOverview => tr_const!("Distribution board overview"),
            ReportKind::CopperBars => tr_const!("Copper bars"),
            ReportKind::AssemblyRatings => tr_const!("Assembly ratings (IEC 61439)"),
            ReportKind::KnxDevices => tr_const!("KNX devices (individual addresses, bus current)"),
            ReportKind::DevicePartsList => tr_const!("Parts list (per device)"),
            ReportKind::PlugOverview => tr_const!("Plug overview"),
            ReportKind::PartCompanies => tr_const!("Manufacturers and suppliers"),
            ReportKind::SymbolOverview => tr_const!("Symbol overview"),
            ReportKind::FormsOverview => tr_const!("Forms documentation"),
            ReportKind::FrameOverview => tr_const!("Plot frame documentation"),
            ReportKind::OptionsOverview => tr_const!("Project options overview"),
            ReportKind::ConnectionTracking => tr_const!("Connection tracking"),
            ReportKind::AssemblyOverview => tr_const!("Assembly overview"),
            ReportKind::PlcCardOverview => tr_const!("PLC card overview"),
            ReportKind::TitlePage => tr_const!("Title page"),
            ReportKind::PlacedMacros => tr_const!("Placed macros"),
        }
    }

    /// Title in the current language.
    pub fn title(self) -> &'static str {
        tr(self.title_key())
    }

    /// Name of the report in files, on the command line and in the registry.
    pub fn name(self) -> &'static str {
        match self {
            ReportKind::TableOfContents => "table_of_contents",
            ReportKind::DeviceList => "device_list",
            ReportKind::BillOfMaterials => "bill_of_materials",
            ReportKind::TerminalDiagram => "terminal_diagram",
            ReportKind::TerminalLineup => "terminal_lineup",
            ReportKind::TerminalStripOverview => "terminal_strip_overview",
            ReportKind::TerminalConnections => "terminal_connections",
            ReportKind::TerminalPoints => "terminal_points",
            ReportKind::PlugDiagram => "plug_diagram",
            ReportKind::PinConnections => "pin_connections",
            ReportKind::ConnectionList => "connection_list",
            ReportKind::DeviceConnections => "device_connections",
            ReportKind::PlcAssignment => "plc_assignment",
            ReportKind::PotentialList => "potential_list",
            ReportKind::PanelWiring => "panel_wiring",
            ReportKind::CableOverview => "cable_overview",
            ReportKind::CableDiagram => "cable_diagram",
            ReportKind::CableConnections => "cable_connections",
            ReportKind::CableSizing => "cable_sizing",
            ReportKind::RevisionOverview => "revision_overview",
            ReportKind::HarnessData => "harness_data",
            ReportKind::DuctFill => "duct_fill",
            ReportKind::PanelLegend => "panel_legend",
            ReportKind::DrillingPattern => "drilling_pattern",
            ReportKind::CutoutLegend => "cutout_legend",
            ReportKind::Climate => "climate",
            ReportKind::TemperatureRise => "temperature_rise",
            ReportKind::Marking => "marking",
            ReportKind::HoseList => "hose_list",
            ReportKind::PctLoops => "pct_loops",
            ReportKind::FluidNetlist => "fluid_netlist",
            ReportKind::HoseConfiguration => "hose_configuration",
            ReportKind::TubingList => "tubing_list",
            ReportKind::FluidDeviceGroups => "fluid_device_groups",
            ReportKind::ElectroFluid => "electro_fluid",
            ReportKind::RoutingList => "routing_list",
            ReportKind::BundleList => "bundle_list",
            ReportKind::ShortCircuit => "short_circuit",
            ReportKind::Selectivity => "selectivity",
            ReportKind::LoadCalculation => "load_calculation",
            ReportKind::PowerSupplyBudget => "power_supply_budget",
            ReportKind::SafetyFunctions => "safety_functions",
            ReportKind::Verification => "verification",
            ReportKind::Inspection => "inspection",
            ReportKind::InspectionSummary => "inspection_summary",
            ReportKind::InspectionSources => "inspection_sources",
            ReportKind::FieldRouting => "field_routing",
            ReportKind::Bonding => "bonding",
            ReportKind::RackElevation => "rack_elevation",
            ReportKind::PvStrings => "pv_strings",
            ReportKind::InstallationCircuits => "installation_circuits",
            ReportKind::Lighting => "lighting",
            ReportKind::StructureOverview => "structure_overview",
            ReportKind::CableTotals => "cable_totals",
            ReportKind::DuctsRailsTotals => "ducts_rails_totals",
            ReportKind::BoardOverview => "board_overview",
            ReportKind::CopperBars => "copper_bars",
            ReportKind::AssemblyRatings => "assembly_ratings",
            ReportKind::KnxDevices => "knx_devices",
            ReportKind::DevicePartsList => "device_parts_list",
            ReportKind::PlugOverview => "plug_overview",
            ReportKind::PartCompanies => "part_companies",
            ReportKind::SymbolOverview => "symbol_overview",
            ReportKind::FormsOverview => "forms_overview",
            ReportKind::FrameOverview => "frame_overview",
            ReportKind::OptionsOverview => "options_overview",
            ReportKind::ConnectionTracking => "connection_tracking",
            ReportKind::AssemblyOverview => "assembly_overview",
            ReportKind::PlcCardOverview => "plc_card_overview",
            ReportKind::TitlePage => "title_page",
            ReportKind::PlacedMacros => "placed_macros",
        }
    }

    /// The built-in kind of a name ([`ReportKind::name`]) or of the variant name that
    /// files written before format 2 hold (`DeviceList`); `fuse_overview`, the report the
    /// import of Elektroplanung made its fuse overview sheets before, is the distribution
    /// board overview.
    pub fn from_name(name: &str) -> Option<ReportKind> {
        if name == "fuse_overview" {
            return Some(ReportKind::BoardOverview);
        }
        ReportKind::ALL.into_iter().find(|k| k.name() == name || format!("{k:?}") == name)
    }
}

/// Name of a report: a built-in kind ([`ReportKind::name`]) or a report of a plugin.
/// Interned, so that page kinds stay `Copy`; stored in files as the snake_case name
/// (files written before format 2 hold the variant names of the built-in kinds).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ReportId(&'static str);

fn intern(name: &str) -> &'static str {
    if let Some(k) = ReportKind::from_name(name) {
        return k.name();
    }
    static NAMES: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let mut names = NAMES.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    match names.get(name) {
        Some(s) => s,
        None => {
            let s: &'static str = Box::leak(name.to_string().into_boxed_str());
            names.insert(s);
            s
        }
    }
}

impl ReportId {
    pub fn new(name: &str) -> ReportId {
        ReportId(intern(name.trim()))
    }

    pub fn as_str(&self) -> &'static str {
        self.0
    }

    /// The built-in kind, if it is one.
    pub fn builtin(&self) -> Option<ReportKind> {
        ReportKind::ALL.into_iter().find(|k| k.name() == self.0)
    }

    /// Title in the current language: of the built-in kind, otherwise the name (the
    /// front ends know the titles of plugin reports).
    pub fn title(&self) -> String {
        self.builtin().map(|k| k.title().to_string()).unwrap_or_else(|| self.0.to_string())
    }
}

impl From<ReportKind> for ReportId {
    fn from(k: ReportKind) -> ReportId {
        ReportId(k.name())
    }
}

impl fmt::Debug for ReportId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ReportId({:?})", self.0)
    }
}

impl fmt::Display for ReportId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl Serialize for ReportId {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.0)
    }
}

impl<'de> Deserialize<'de> for ReportId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<ReportId, D::Error> {
        let name = String::deserialize(d)?;
        Ok(ReportId::new(&name))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
// The derived forms are `Page::serialize` and `Page::deserialize`; the traits (`page_graphics`)
// load the drawn fields of a page on disk before they write it.
#[serde(default, remote = "Self")]
pub struct Page {
    pub id: u64,
    /// Page number / name as shown in cross references, e.g. "3".
    pub name: String,
    #[serde(skip_serializing_if = "stored_default")]
    pub description: String,
    /// Section the page is in (its id); 0 = top level. The name starts with the
    /// section's number.
    #[serde(skip_serializing_if = "is_zero")]
    pub section: u64,
    /// Structure of the page (IEC 81346) without prefix signs: functional assignment
    /// (`==`), function (`=`), installation site (`++`), location (`+`), other aspect
    /// (`#`) and higher-level product (`-`). Devices placed on the page inherit it.
    #[serde(skip_serializing_if = "String::is_empty", with = "structure_refs::assignment")]
    pub assignment: String,
    #[serde(skip_serializing_if = "stored_default", with = "structure_refs::function")]
    pub function: String,
    #[serde(skip_serializing_if = "String::is_empty", with = "structure_refs::installation")]
    pub installation: String,
    #[serde(skip_serializing_if = "stored_default", with = "structure_refs::location")]
    pub location: String,
    #[serde(skip_serializing_if = "String::is_empty", with = "structure_refs::other")]
    pub other: String,
    #[serde(skip_serializing_if = "String::is_empty", with = "structure_refs::product")]
    pub product: String,
    /// Page aspects of the page designation (key → code, e.g. `document` → `EFS`),
    /// see `crate::structure::PAGE_ASPECTS`; devices do not inherit them. Keys this
    /// version does not know are kept.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub designation: BTreeMap<String, String>,
    /// Released page: no changes until it is unlocked.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// Inserted by the configurator: replaced when it generates again and the rule gives something else.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub generated: bool,
    /// The rule that generated the page; none on one generated by an older version.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub made_by: Option<macro_box::MadeBy>,
    /// On a page of a project template: `OPTION=value` (as in the configurator); a
    /// project started from the template leaves the page out when it does not hold.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub condition: String,
    /// Title block of this page; empty = the project's default.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title_block: String,
    /// Plot frame (paper format, columns, rows); empty = the project's default.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub frame: String,
    /// Drawing scale: real length per millimetre on the page (50 for 1 : 50). The
    /// sizes of shapes are shown in it, new dimensions measure in it.
    #[serde(skip_serializing_if = "is_unit")]
    pub scale: f32,
    /// Grid size of the page in mm (EPLAN's page property): the editor snaps to it on this
    /// page; 0 = none of its own, the user's grid size applies.
    #[serde(skip_serializing_if = "no_grid_size", deserialize_with = "grid_size")]
    pub grid: f32,
    /// File of a document page.
    #[serde(skip_serializing_if = "document_left_out")]
    document: Option<document::Document>,
    #[serde(skip_serializing_if = "is_schematic")]
    pub kind: PageKind,
    /// The page type (roadmap 2.38, [`page_types`]); empty: the built-in type of its kind.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub type_key: String,
    /// What an installation plan page shows.
    #[serde(default, skip_serializing_if = "PlanView::is_default")]
    pub plan: PlanView,
    /// What a model view page shows: direction, section, explosion, dimensions.
    #[serde(default, skip_serializing_if = "ModelView::is_default")]
    pub model: ModelView,
    /// Mounting layout pages: the one face of the enclosure the page shows alone, at a
    /// larger scale and with the legend plates of its devices (`device.legend`); none:
    /// all faces that carry items side by side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mounting_face: Option<panel::Face>,
    /// Mounting layout pages: the views placed by hand, each with its own place and scale; none: the faces side by
    /// side at one scale.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mounting_views: Vec<FaceView>,
    /// Mounting layout pages with views placed by hand: where the legend of the numbers stands, in mm from the top left
    /// corner of the drawing area; none: at the right.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_legend_at: Option<[f32; 2]>,
    /// Mounting layout pages: without the line at the bottom that names the enclosures and their size.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_enclosure_info: bool,
    /// Mounting layout pages: the scale is not written.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_scale: bool,
    /// Mounting layout pages: the settings of the views and dimensions without one of their own.
    #[serde(default, skip_serializing_if = "is_default")]
    pub mounting_defaults: MountingDefaults,
    /// Report pages: what part of the report the page shows (report blocks, pages
    /// output from other projects); none: the first rows of the whole report.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<report_blocks::ReportPart>,
    #[serde(skip_serializing_if = "stored_default")]
    pub symbols: Vec<SymbolInst>,
    #[serde(skip_serializing_if = "stored_default")]
    pub wires: Vec<Wire>,
    #[serde(skip_serializing_if = "stored_default")]
    pub texts: Vec<TextItem>,
    #[serde(skip_serializing_if = "graphics_left_out")]
    shapes: Vec<Shape>,
    #[serde(skip_serializing_if = "graphics_without")]
    dimensions: Vec<Dimension>,
    #[serde(skip_serializing_if = "graphics_without")]
    images: Vec<ImageItem>,
    /// Reference drawings under the page: drawings of other trades (DXF / DWG).
    #[serde(skip_serializing_if = "graphics_without")]
    ref_drawings: Vec<RefDrawing>,
    /// Connection definition points: define number, colour, cross-section and
    /// cable core of the connection they sit on.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub conn_defs: Vec<ConnDef>,
    /// Cable definition lines: the wires they cross are cores of the cable.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cable_defs: Vec<CableDef>,
    /// Directed T-junctions: where three wires meet, which wires are the targets of
    /// the connection (`netlist::junctions`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub junctions: Vec<Junction>,
    /// Page property values.
    #[serde(skip_serializing_if = "properties::PageValues::is_empty")]
    pub values: properties::PageValues,
    /// Window macros placed on the page (macro boxes).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub macro_boxes: Vec<macro_box::MacroBox>,
    /// Structure boxes: areas whose devices take other structure identifiers than
    /// the page's (`crate::structure::scope`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub structure_boxes: Vec<structure::StructureBox>,
    /// Regions: outlines whose objects take their structure identifiers and property
    /// values (`region::Region`, roadmap 2.37).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub regions: Vec<region::Region>,
    /// Lines left open by a move of their device ([`WireSettings::warn_moved`]): the
    /// check "Lines left by a move" lists those whose connection point is still open.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub moved_lines: Vec<MovedLine>,
    /// The items of the page that belong to inactive options (roadmap 2.23): the lists above hold
    /// only what is in effect, so that no reader takes these by mistake
    /// ([`Page::switched_off_items`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) switched_off: Vec<options::SwitchedOff>,
    /// Fields this version does not know, kept as they were read.
    #[serde(flatten, skip_serializing_if = "extra::Extra::is_empty")]
    pub extra: extra::Extra,
    /// The drawn fields while they are on disk (`page_graphics`): none while the fields above
    /// hold them.
    #[serde(skip)]
    disk: Option<std::sync::Arc<page_graphics::DiskCell>>,
}

/// An end of a wire that a move left where it was.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MovedLine {
    pub wire: u64,
    #[serde(skip_serializing_if = "stored_default")]
    pub at: P,
    /// The hidden ID of the symbol whose connection point lost the line; 0 for an end that was at none, and in older
    /// files: `at` alone finds it then.
    #[serde(skip_serializing_if = "is_zero")]
    pub symbol: u64,
    /// The stable number of that connection point ([`SymbolInst::point_id`]).
    #[serde(skip_serializing_if = "is_zero")]
    pub point: u32,
}

/// Axis of the 3D view of an enclosure: x to the right, y up, z towards the door.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis3 {
    X,
    #[default]
    Y,
    Z,
}

impl Axis3 {
    pub const ALL: [Axis3; 3] = [Axis3::X, Axis3::Y, Axis3::Z];

    pub fn key(self) -> &'static str {
        match self {
            Axis3::X => "x",
            Axis3::Y => "y",
            Axis3::Z => "z",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

/// Direction a model view looks from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewDir {
    Front,
    /// The inside of the front door (mirrored, seen from inside the enclosure).
    DoorInside,
    Right,
    Top,
    #[default]
    Iso,
    Back,
    Left,
    Bottom,
}

impl ViewDir {
    pub const ALL: [ViewDir; 8] = [ViewDir::Front, ViewDir::DoorInside, ViewDir::Back, ViewDir::Left, ViewDir::Right, ViewDir::Top, ViewDir::Bottom, ViewDir::Iso];

    /// Name shown (English, translate with `tr`).
    pub fn title(self) -> &'static str {
        match self {
            ViewDir::Front => tr_const!("Front"),
            ViewDir::DoorInside => tr_const!("Door (inside)"),
            ViewDir::Back => tr_const!("Rear"),
            ViewDir::Left => tr_const!("Left side"),
            ViewDir::Right => tr_const!("Right side"),
            ViewDir::Top => tr_const!("Top"),
            ViewDir::Bottom => tr_const!("Bottom"),
            ViewDir::Iso => tr_const!("Isometric"),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            ViewDir::Front => "front",
            ViewDir::DoorInside => "door_inside",
            ViewDir::Back => "back",
            ViewDir::Left => "left",
            ViewDir::Right => "right",
            ViewDir::Top => "top",
            ViewDir::Bottom => "bottom",
            ViewDir::Iso => "iso",
        }
    }

    /// The direction of a key (`front`, `door_inside`, `back`, `left`, `right`, `top`, `bottom`, `iso`), any case.
    pub fn of_key(key: &str) -> Option<ViewDir> {
        ViewDir::ALL.into_iter().find(|d| d.key().eq_ignore_ascii_case(key.trim()))
    }
}

/// The decimals of a length.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "i8", into = "i8")]
pub enum Decimals {
    /// As many as the length has, as far as they matter in its unit.
    #[default]
    Auto,
    Places(u8),
}

impl From<i8> for Decimals {
    fn from(n: i8) -> Self {
        u8::try_from(n).map_or(Decimals::Auto, |n| Decimals::Places(n.min(6)))
    }
}

impl From<Decimals> for i8 {
    fn from(d: Decimals) -> i8 {
        match d {
            Decimals::Auto => -1,
            Decimals::Places(n) => n.min(6) as i8,
        }
    }
}

/// The room between the views of a group along one axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "f32", into = "f32")]
pub enum Gap {
    /// None is kept: the views stand where they were put.
    #[default]
    Placed,
    /// In mm on the page, the same at every scale.
    Mm(f32),
}

impl From<f32> for Gap {
    fn from(mm: f32) -> Self {
        if mm >= 0.0 { Gap::Mm(mm) } else { Gap::Placed }
    }
}

impl From<Gap> for f32 {
    fn from(gap: Gap) -> f32 {
        match gap {
            Gap::Placed => -1.0,
            Gap::Mm(mm) => mm,
        }
    }
}

/// The unit a dimension of a [`FaceView`] states its length in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DimUnit {
    /// Millimetres, the unit not written.
    #[default]
    None,
    Mm,
    Cm,
    M,
    In,
}

impl DimUnit {
    pub const ALL: [DimUnit; 5] = [DimUnit::None, DimUnit::Mm, DimUnit::Cm, DimUnit::M, DimUnit::In];

    /// What stands behind the length, and the key of the unit; empty for none.
    pub fn symbol(self) -> &'static str {
        match self {
            DimUnit::None => "",
            DimUnit::Mm => "mm",
            DimUnit::Cm => "cm",
            DimUnit::M => "m",
            DimUnit::In => "in",
        }
    }

    /// `mm` millimetres written in this unit.
    pub fn text(self, mm: f32, decimals: Decimals) -> String {
        let (size, most) = match self {
            DimUnit::None | DimUnit::Mm => (1.0, 1),
            DimUnit::Cm => (10.0, 1),
            DimUnit::M => (1000.0, 3),
            DimUnit::In => (25.4, 2),
        };
        let value = f64::from(mm) / size;
        let number = match decimals {
            Decimals::Places(n) => format!("{value:.*}", usize::from(n)),
            Decimals::Auto => format!("{value:.most$}").trim_end_matches('0').trim_end_matches('.').to_string(),
        };
        if self == DimUnit::None { number } else { format!("{number} {}", self.symbol()) }
    }
}

/// What the line of a dimension of a [`FaceView`] ends with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DimEnd {
    /// A filled triangle.
    #[default]
    Filled,
    /// A triangle drawn as its outline.
    Closed,
    /// Two strokes from the tip.
    Open,
    /// A stroke across the end at 45 degrees.
    Oblique,
    Dot,
    None,
}

impl DimEnd {
    pub const ALL: [DimEnd; 6] = [DimEnd::Filled, DimEnd::Closed, DimEnd::Open, DimEnd::Oblique, DimEnd::Dot, DimEnd::None];

    pub const KEYS: [&'static str; Self::ALL.len()] = openecraft_base::enum_keys!(DimEnd);

    pub const fn key(self) -> &'static str {
        match self {
            DimEnd::Filled => "filled",
            DimEnd::Closed => "closed",
            DimEnd::Open => "open",
            DimEnd::Oblique => "oblique",
            DimEnd::Dot => "dot",
            DimEnd::None => "none",
        }
    }

    /// Whether it points along the line, so that on a short one it stands outside.
    pub fn is_arrow(self) -> bool {
        matches!(self, DimEnd::Filled | DimEnd::Closed | DimEnd::Open)
    }
}

/// How a dimension of a [`FaceView`] looks; what is none is as the page has it ([`MountingDefaults`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DimLook {
    /// The colour of its lines, arrows and text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    /// The height of its text in mm on the page; 0: the usual one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decimals: Option<Decimals>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<DimUnit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<DimEnd>,
    /// The length of an arrow or of the stroke in mm on the page; a dot is smaller.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_size: Option<f32>,
    /// Shown instead of the length when not empty.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
}

/// Takes `of` where it differs from `before`; without one, whatever it is.
fn take_changed<T: PartialEq + Clone>(own: &mut T, before: Option<&T>, of: &T) {
    if before.is_none_or(|b| b != of) {
        own.clone_from(of);
    }
}

impl DimLook {
    /// Takes the settings of `of` that differ from `before`; without one all but the text.
    pub fn take_settings(&mut self, of: &DimLook, before: Option<&DimLook>) {
        take_changed(&mut self.color, before.map(|b| &b.color), &of.color);
        take_changed(&mut self.height, before.map(|b| &b.height), &of.height);
        take_changed(&mut self.decimals, before.map(|b| &b.decimals), &of.decimals);
        take_changed(&mut self.unit, before.map(|b| &b.unit), &of.unit);
        take_changed(&mut self.end, before.map(|b| &b.end), &of.end);
        take_changed(&mut self.end_size, before.map(|b| &b.end_size), &of.end_size);
        if before.is_some_and(|b| b.text != of.text) {
            self.text.clone_from(&of.text);
        }
    }

    /// The size of the line ends the application gives, mm.
    pub const END_SIZE: f32 = 2.5;

    /// With what is none as `page` has it.
    fn or(&self, page: &DimLook) -> DimLook {
        DimLook { color: self.color.or(page.color), height: self.height.or(page.height), decimals: self.decimals.or(page.decimals), unit: self.unit.or(page.unit), end: self.end.or(page.end), end_size: self.end_size.or(page.end_size), text: self.text.clone() }
    }
}

/// How the tags of small devices are written in a [`FaceView`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TagOrientation {
    /// Horizontal where it fits, else upright.
    #[default]
    Automatic,
    Horizontal,
    Vertical,
}

impl TagOrientation {
    pub const ALL: [TagOrientation; 3] = [TagOrientation::Automatic, TagOrientation::Horizontal, TagOrientation::Vertical];

    pub fn key(self) -> &'static str {
        match self {
            TagOrientation::Automatic => "automatic",
            TagOrientation::Horizontal => "horizontal",
            TagOrientation::Vertical => "vertical",
        }
    }
}

/// What the views of a mounting layout page and their dimensions take that have no setting of their own. What is none
/// is as the application has it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MountingDefaults {
    /// The title of a view, as [`FaceView::title`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_height: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub below_height: Option<f32>,
    /// The colour of the title and of the text below; none: as the other texts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_color: Option<[u8; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plate_height: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_height: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_min: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_orientation: Option<TagOrientation>,
    /// Filled background behind device tags; none: filled on mounting layout, transparent on 3D model view.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_background: Option<bool>,
    /// The room between the views of a group, as [`FaceView::gaps`].
    #[serde(skip_serializing_if = "is_default")]
    pub gaps: [Option<Gap>; 2],
    /// The look of all dimensions; its text is not used.
    #[serde(skip_serializing_if = "is_default")]
    pub look: DimLook,
    /// The place of the overall dimensions; their looks are not used.
    #[serde(skip_serializing_if = "is_default")]
    pub overall_width: OverallDim,
    #[serde(skip_serializing_if = "is_default")]
    pub overall_height: OverallDim,
}

impl MountingDefaults {
    /// Without a setting of its own a device tag is made no smaller than this, mm on the page.
    pub const TAG_MIN: f32 = 2.0;
    /// The text heights of the description below a view and of the legend plates, mm on the page.
    pub const BELOW_HEIGHT: f32 = 2.5;
    pub const PLATE_HEIGHT: f32 = 1.6;

    /// The view with everything it leaves to the page and the application filled in.
    pub fn applied(&self, view: &FaceView) -> FaceView {
        let mut v = view.clone();
        let place = |of: &mut OverallDim, page: &OverallDim| {
            of.side = Some(of.side.or(page.side).unwrap_or_default());
            of.offset = Some(of.offset.or(page.offset).unwrap_or(OverallDim::OFFSET));
            of.look = of.look.or(&self.look);
        };
        place(&mut v.overall_width, &self.overall_width);
        place(&mut v.overall_height, &self.overall_height);
        for dim in &mut v.dims {
            dim.look = dim.look.or(&self.look);
        }
        v.gaps = [0, 1].map(|axis| Some(v.gaps[axis].or(self.gaps[axis]).unwrap_or_default()));
        v.title = v.title.or_else(|| self.title.clone());
        v.title_height = Some(v.title_height.or(self.title_height).unwrap_or(0.0));
        v.title_color = v.title_color.or(self.title_color);
        v.below_height = Some(v.below_height.or(self.below_height).unwrap_or(MountingDefaults::BELOW_HEIGHT));
        v.plate_height = Some(v.plate_height.or(self.plate_height).unwrap_or(MountingDefaults::PLATE_HEIGHT));
        v.tag_height = Some(v.tag_height.or(self.tag_height).unwrap_or(0.0));
        v.tag_min = Some(v.tag_min.or(self.tag_min).unwrap_or(MountingDefaults::TAG_MIN));
        v.tag_orientation = Some(v.tag_orientation.or(self.tag_orientation).unwrap_or_default());
        v.tag_background = Some(v.tag_background.or(self.tag_background).unwrap_or(true));
        v
    }

    /// Takes what `view` sets itself for the page; the view then leaves it to the page.
    pub fn take_view(&mut self, view: &mut FaceView) {
        fn take<T>(page: &mut Option<T>, own: &mut Option<T>) {
            if own.is_some() {
                *page = own.take();
            }
        }
        take(&mut self.title, &mut view.title);
        for (page, own) in self.gaps.iter_mut().zip(&mut view.gaps) {
            take(page, own);
        }
        take(&mut self.title_height, &mut view.title_height);
        take(&mut self.below_height, &mut view.below_height);
        take(&mut self.title_color, &mut view.title_color);
        take(&mut self.plate_height, &mut view.plate_height);
        take(&mut self.tag_height, &mut view.tag_height);
        take(&mut self.tag_min, &mut view.tag_min);
        take(&mut self.tag_orientation, &mut view.tag_orientation);
        take(&mut self.tag_background, &mut view.tag_background);
        for (page, own) in [(&mut self.overall_width, &mut view.overall_width), (&mut self.overall_height, &mut view.overall_height)] {
            take(&mut page.side, &mut own.side);
            take(&mut page.offset, &mut own.offset);
        }
    }

    /// Whether the view sets something itself that [`MountingDefaults::take_view`] would take.
    pub fn takes_from(&self, view: &FaceView) -> bool {
        let mut left = view.clone();
        self.clone().take_view(&mut left);
        left != *view
    }

    /// Takes the look `look` sets itself for all dimensions of the page; its text stays.
    pub fn take_look(&mut self, look: &mut DimLook) {
        let own = DimLook { text: String::new(), ..look.clone() };
        self.look = own.or(&self.look);
        *look = DimLook { text: std::mem::take(&mut look.text), ..DimLook::default() };
    }

    /// A [`ViewPlace`] with everything it leaves to the page and the application filled in.
    pub fn applied_model(&self, view: &ViewPlace) -> ViewPlace {
        let mut v = view.clone();
        let place = |of: &mut OverallDim, page: &OverallDim| {
            of.side = Some(of.side.or(page.side).unwrap_or_default());
            of.offset = Some(of.offset.or(page.offset).unwrap_or(OverallDim::OFFSET));
            of.look = of.look.or(&self.look);
        };
        place(&mut v.overall_width, &self.overall_width);
        place(&mut v.overall_height, &self.overall_height);
        for dim in &mut v.dims {
            dim.look = dim.look.or(&self.look);
        }
        v.gaps = [0, 1].map(|axis| Some(v.gaps[axis].or(self.gaps[axis]).unwrap_or_default()));
        v.title = v.title.or_else(|| self.title.clone());
        v.title_height = Some(v.title_height.or(self.title_height).unwrap_or(0.0));
        v.title_color = v.title_color.or(self.title_color);
        v.below_height = Some(v.below_height.or(self.below_height).unwrap_or(MountingDefaults::BELOW_HEIGHT));
        v.tag_height = Some(v.tag_height.or(self.tag_height).unwrap_or(0.0));
        v.tag_min = Some(v.tag_min.or(self.tag_min).unwrap_or(MountingDefaults::TAG_MIN));
        v.tag_orientation = Some(v.tag_orientation.or(self.tag_orientation).unwrap_or_default());
        v.tag_background = Some(v.tag_background.or(self.tag_background).unwrap_or(false));
        v.plate_height = Some(v.plate_height.or(self.plate_height).unwrap_or(MountingDefaults::PLATE_HEIGHT));
        v
    }

    /// Takes what `view` sets itself for the model view page; the view then leaves it to the page.
    pub fn take_model_view(&mut self, view: &mut ViewPlace) {
        fn take<T>(page: &mut Option<T>, own: &mut Option<T>) {
            if own.is_some() {
                *page = own.take();
            }
        }
        take(&mut self.title, &mut view.title);
        for (page, own) in self.gaps.iter_mut().zip(&mut view.gaps) {
            take(page, own);
        }
        take(&mut self.title_height, &mut view.title_height);
        take(&mut self.below_height, &mut view.below_height);
        take(&mut self.title_color, &mut view.title_color);
        take(&mut self.tag_height, &mut view.tag_height);
        take(&mut self.tag_min, &mut view.tag_min);
        take(&mut self.tag_orientation, &mut view.tag_orientation);
        take(&mut self.tag_background, &mut view.tag_background);
        take(&mut self.plate_height, &mut view.plate_height);
        for (page, own) in [(&mut self.overall_width, &mut view.overall_width), (&mut self.overall_height, &mut view.overall_height)] {
            take(&mut page.side, &mut own.side);
            take(&mut page.offset, &mut own.offset);
        }
    }

    /// Whether the model view sets something itself that [`MountingDefaults::take_model_view`] would take.
    pub fn takes_from_model(&self, view: &ViewPlace) -> bool {
        let mut left = view.clone();
        self.clone().take_model_view(&mut left);
        left != *view
    }
}

/// The side of a view its overall width or height is dimensioned at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DimSide {
    /// Below the view, left of it.
    #[default]
    Near,
    /// Above the view, right of it.
    Far,
    None,
}

/// The dimension of the overall width or height of a [`FaceView`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverallDim {
    /// None: as the page has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<DimSide>,
    /// Distance of the dimension line from the view, or from the title above it, in mm on the page; none: as the page
    /// has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<f32>,
    #[serde(skip_serializing_if = "is_default")]
    pub look: DimLook,
}

impl OverallDim {
    /// The distance the application gives, mm.
    pub const OFFSET: f32 = 6.0;
}

/// A dimension of a [`FaceView`]: one of its overall ones, or one of its own by its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DimRef {
    Width,
    Height,
    Own(usize),
}

/// A dimension of a [`FaceView`] between two points of the face, in real mm from its top left corner.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FaceDim {
    pub kind: DimKind,
    pub a: [f32; 2],
    pub b: [f32; 2],
    /// Distance of the dimension line from `a` in mm on the page, the same at every scale.
    pub offset: f32,
    #[serde(skip_serializing_if = "is_default")]
    pub look: DimLook,
}

/// One view of a mounting layout page placed by hand: a face of the enclosure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FaceView {
    /// The enclosure shown; none: that of the page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enclosure: Option<u64>,
    pub face: panel::Face,
    /// The middle of the view on the page in mm from the top left corner of the drawing area.
    pub at: [f32; 2],
    /// Real length per millimetre on the page (10: 1 : 10).
    pub scale: f32,
    /// Stands for itself. The other views of an enclosure are a group: they are dragged together and have one scale.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub independent: bool,
    /// Only this part of the face, in real mm from its top left corner: x, y, width, height; none: the whole face.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<[f32; 4]>,
    /// The width and height of what is shown are dimensioned.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub overall: bool,
    /// The overall width and height, where `overall` is set.
    #[serde(skip_serializing_if = "is_default")]
    pub overall_width: OverallDim,
    #[serde(skip_serializing_if = "is_default")]
    pub overall_height: OverallDim,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dims: Vec<FaceDim>,
    /// The room between the views of the group side by side and one above the other, the same in all its views; none:
    /// as the page has it.
    #[serde(skip_serializing_if = "is_default")]
    pub gaps: [Option<Gap>; 2],
    /// The title above the view, with the fields `{default}`, `{view}`, `{enclosure}` and `{scale}`; none: as the page
    /// has it, empty: no title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The text below the view.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title_below: String,
    /// The text height of the title in mm on the page; 0: made to fit the view, none: as the page has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_height: Option<f32>,
    /// The text height of the text below the view in mm on the page; none: as the page has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub below_height: Option<f32>,
    /// The colour of the title and of the text below; none: as the page has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_color: Option<[u8; 3]>,
    /// The letter of a detail: the region it shows is framed with it in the other views of the face.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_devices: bool,
    /// Without rails, ducts and busbars.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_profiles: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_tags: bool,
    /// Without the legend plates under the devices, which a view of a region shows.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_plates: bool,
    /// The text height of the legend plates in mm on the page; none: as the page has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plate_height: Option<f32>,
    /// The door and its devices are drawn dashed over the mounting plate.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub door_outline: bool,
    /// When showing `Face::Door`, draw its inside surface (mirrored, with cable ducts solid).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub door_inside: bool,
    /// Small devices show their own tag, made to fit, instead of a number of the legend.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub own_tags: bool,
    /// The text height of the device tags in mm on the page; 0: by the size of the device, none: as the page has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_height: Option<f32>,
    /// A tag which does not fit its device is made as small as this, in mm on the page, before a number takes its
    /// place; none: as the page has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_min: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_orientation: Option<TagOrientation>,
    /// Filled background behind device tags; none: filled on mounting layout, transparent on 3D model view.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_background: Option<bool>,
}

impl Default for FaceView {
    fn default() -> Self {
        FaceView { enclosure: None, face: panel::Face::default(), at: [0.0; 2], scale: 10.0, independent: false, region: None, overall: false, overall_width: OverallDim::default(), overall_height: OverallDim::default(), dims: Vec::new(), gaps: [None; 2], title: None, title_below: String::new(), title_height: None, below_height: None, title_color: None, detail: String::new(), hide_devices: false, hide_profiles: false, hide_tags: false, hide_plates: false, plate_height: None, door_outline: false, door_inside: false, own_tags: false, tag_height: None, tag_min: None, tag_orientation: None, tag_background: None }
    }
}

impl FaceView {
    /// Shows another face or enclosure: the region and the dimensions belong to the face before.
    pub fn show(&mut self, enclosure: Option<u64>, face: panel::Face) {
        if (enclosure, face) != (self.enclosure, self.face) {
            (self.enclosure, self.face, self.region) = (enclosure, face, None);
            if face != panel::Face::Door {
                self.door_inside = false;
            }
            self.dims.clear();
            self.detail.clear();
        }
    }

    /// The look of a dimension; none for one the view does not have.
    pub fn dim_look_mut(&mut self, dim: DimRef) -> Option<&mut DimLook> {
        match dim {
            DimRef::Width => Some(&mut self.overall_width.look),
            DimRef::Height => Some(&mut self.overall_height.look),
            DimRef::Own(n) => self.dims.get_mut(n).map(|d| &mut d.look),
        }
    }

    /// Takes the settings of `of` that differ from `before`: its title, what it shows, its tags and the places of its
    /// overall dimensions; without `before` all of them but the text below. The face, the place, the scale and the
    /// group stay.
    pub fn take_settings(&mut self, of: &FaceView, before: Option<&FaceView>) {
        macro_rules! take {
            ($($field:ident$(.$inner:ident)?),*) => { $(take_changed(&mut self.$field$(.$inner)?, before.map(|b| &b.$field$(.$inner)?), &of.$field$(.$inner)?);)* };
        }
        take!(title, title_height, below_height, title_color, hide_devices, hide_profiles, hide_tags, hide_plates, own_tags, plate_height);
        take!(tag_height, tag_min, tag_orientation, tag_background, overall, overall_width.side, overall_width.offset, overall_height.side, overall_height.offset);
        if of.face == panel::Face::Plate && self.face == panel::Face::Plate {
            take!(door_outline);
        }
        if of.face == panel::Face::Door && self.face == panel::Face::Door {
            take!(door_inside);
        }
        if before.is_some_and(|b| b.title_below != of.title_below) {
            self.title_below.clone_from(&of.title_below);
        }
    }

    /// Gives dimension `dim` the settings of dimension `from` of `of` that differ from `before`; without one its look.
    pub fn take_dim_settings(&mut self, dim: DimRef, of: &mut FaceView, from: DimRef, before: Option<&mut FaceView>) {
        let mut before = before;
        if let (Some(before), DimRef::Own(b), DimRef::Own(n), DimRef::Own(i)) = (before.as_deref(), from, from, dim) {
            if let (Some(was), Some(is), Some(own)) = (before.dims.get(b), of.dims.get(n), self.dims.get_mut(i)) {
                // Each stays at its side of its points.
                if was.offset != is.offset {
                    own.offset = is.offset.abs().copysign(own.offset);
                }
            }
        }
        if let (Some(before), true) = (before.as_deref(), dim == from) {
            for (own, was, is) in [(&mut self.overall_width, &before.overall_width, &of.overall_width), (&mut self.overall_height, &before.overall_height, &of.overall_height)] {
                take_changed(&mut own.side, Some(&was.side), &is.side);
                take_changed(&mut own.offset, Some(&was.offset), &is.offset);
            }
        }
        let was = before.as_mut().and_then(|b| b.dim_look_mut(from)).cloned();
        if let (Some(own), Some(look)) = (self.dim_look_mut(dim), of.dim_look_mut(from)) {
            own.take_settings(look, was.as_ref());
        }
    }

    /// Takes a dimension away; the other overall one stays.
    pub fn remove_dim(&mut self, dim: DimRef) {
        match dim {
            DimRef::Width => self.overall_width.side = Some(DimSide::None),
            DimRef::Height => self.overall_height.side = Some(DimSide::None),
            DimRef::Own(n) if n < self.dims.len() => {
                self.dims.remove(n);
            }
            DimRef::Own(_) => {}
        }
    }

    /// Puts view `i` alone at `at`; the gaps of its group, those it has from the page too, do not hold any more.
    pub fn move_alone(page: &MountingDefaults, views: &mut [FaceView], i: usize, at: [f32; 2]) {
        let gaps = page.applied(&views[i]).gaps;
        for n in FaceView::group(views, i) {
            for (own, gap) in views[n].gaps.iter_mut().zip(gaps) {
                if gap != Some(Gap::Placed) {
                    *own = Some(Gap::Placed);
                }
            }
        }
        views[i].at = at;
    }

    /// The views of the group of view `i`, itself among them.
    pub fn group(views: &[FaceView], i: usize) -> Vec<usize> {
        let of = &views[i];
        (0..views.len()).filter(|n| *n == i || !of.independent && !views[*n].independent && views[*n].enclosure == of.enclosure).collect()
    }

    /// Moves view `i` with its group.
    pub fn move_by(views: &mut [FaceView], i: usize, by: [f32; 2]) {
        for n in FaceView::group(views, i) {
            let at = views[n].at;
            views[n].at = [at[0] + by[0], at[1] + by[1]];
        }
    }

    /// Gives the group of view `i` the scale `scale`; its views keep their arrangement around view `i`.
    pub fn scale_to(views: &mut [FaceView], i: usize, scale: f32) {
        let (middle, by) = (views[i].at, views[i].scale / scale);
        for n in FaceView::group(views, i) {
            let at = views[n].at;
            views[n].at = [middle[0] + (at[0] - middle[0]) * by, middle[1] + (at[1] - middle[1]) * by];
            views[n].scale = scale;
        }
    }

    /// Shows another enclosure in the group of view `i`; a face it does not have (`faces`) becomes the mounting plate.
    pub fn show_enclosure(views: &mut [FaceView], i: usize, enclosure: Option<u64>, faces: &[panel::Face]) {
        for n in FaceView::group(views, i) {
            let face = Some(views[n].face).filter(|f| faces.contains(f)).unwrap_or_default();
            views[n].show(enclosure, face);
        }
    }
}

/// One view of a model view page: the direction it looks from, optional enclosure, scale,
/// section, explosion, crop/detail region, dimensions, titles, tags and where it stands on
/// the page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewPlace {
    /// The enclosure shown; none: that of the page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enclosure: Option<u64>,
    pub dir: ViewDir,
    /// The doors shown closed; otherwise they are left out and the inside shows.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub doors: bool,
    /// The overall width and height (depth in a top view) dimensioned; not in an
    /// isometric view.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub overall: bool,
    /// The overall width and height settings, where `overall` is set.
    #[serde(skip_serializing_if = "is_default")]
    pub overall_width: OverallDim,
    #[serde(skip_serializing_if = "is_default")]
    pub overall_height: OverallDim,
    /// The middle of the view on the page in mm from the top left corner of the drawing
    /// area; `None`: beside the other views.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<[f32; 2]>,
    /// Real length per millimetre on the page (10: 1 : 10); `None`: the page scale.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
    /// Stands for itself. The other views of an enclosure are a group: they are dragged
    /// together and share one scale.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub independent: bool,
    /// The room between the views of the group side by side and one above the other; none:
    /// as the page has it.
    #[serde(skip_serializing_if = "is_default")]
    pub gaps: [Option<Gap>; 2],
    /// The whole line-up the enclosure is bayed in.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub lineup: bool,
    /// Per-view section plane (optional).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<SectionPlane>,
    /// Per-view exploded view factor (0: not exploded).
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub explode: f32,
    #[serde(skip_serializing_if = "is_default")]
    pub explode_axis: Axis3,
    /// Cropped region in projected view mm from the solid's top-left: x, y, width, height.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<[f32; 4]>,
    /// The letter of a detail: the region it shows is framed with it in other views of the
    /// same enclosure and direction.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
    /// Dimensions between two points in projected view coordinates (real mm from the solid's
    /// top-left corner).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dims: Vec<FaceDim>,
    /// The title above the view, with `{default}`, `{view}`, `{enclosure}`, `{scale}`;
    /// none: as the page has it, empty: no title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The description below the view.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title_below: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_height: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub below_height: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_color: Option<[u8; 3]>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_devices: bool,
    /// Without rails, ducts and busbars.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_profiles: bool,
    /// Without device tags on the 3D view.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_tags: bool,
    /// Without legend plates under devices with `device.legend`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_plates: bool,
    /// Small devices show their own tag, made to fit, instead of a number of the legend.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub own_tags: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plate_height: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_height: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_min: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_orientation: Option<TagOrientation>,
    /// Filled background behind device tags; none: filled on mounting layout, transparent on 3D model view.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_background: Option<bool>,
}

impl ViewPlace {
    pub fn scale_value(&self) -> f32 {
        self.scale.unwrap_or(10.0).max(0.1)
    }

    pub fn at_value(&self) -> [f32; 2] {
        self.at.unwrap_or([150.0, 100.0])
    }

    /// Shows `enclosure` and `dir`; a crop and dimensions of another view go with it.
    pub fn show(&mut self, enclosure: Option<u64>, dir: ViewDir) {
        if self.enclosure != enclosure || self.dir != dir {
            (self.region, self.detail) = (None, String::new());
            self.dims.clear();
        }
        (self.enclosure, self.dir) = (enclosure, dir);
    }

    /// The look of a dimension; none for one the view does not have.
    pub fn dim_look_mut(&mut self, dim: DimRef) -> Option<&mut DimLook> {
        match dim {
            DimRef::Width => Some(&mut self.overall_width.look),
            DimRef::Height => Some(&mut self.overall_height.look),
            DimRef::Own(n) => self.dims.get_mut(n).map(|d| &mut d.look),
        }
    }

    /// Takes the settings of `of` that differ from `before`: its title, what it shows, its tags,
    /// doors/lineup/section/explosion and the places of its overall dimensions; without `before`
    /// all of them except the text below. The direction, place, scale and group stay.
    pub fn take_settings(&mut self, of: &ViewPlace, before: Option<&ViewPlace>) {
        macro_rules! take {
            ($($field:ident$(.$inner:ident)?),*) => { $(take_changed(&mut self.$field$(.$inner)?, before.map(|b| &b.$field$(.$inner)?), &of.$field$(.$inner)?);)* };
        }
        take!(title, title_height, below_height, title_color, hide_devices, hide_profiles, hide_tags, hide_plates, own_tags, plate_height);
        take!(tag_height, tag_min, tag_orientation, tag_background, overall, overall_width.side, overall_width.offset, overall_height.side, overall_height.offset);
        take!(doors, lineup, section, explode, explode_axis);
        if before.is_some_and(|b| b.title_below != of.title_below) {
            self.title_below.clone_from(&of.title_below);
        }
    }

    /// Gives dimension `dim` the settings of dimension `from` of `of` that differ from `before`; without one its look.
    pub fn take_dim_settings(&mut self, dim: DimRef, of: &mut ViewPlace, from: DimRef, before: Option<&mut ViewPlace>) {
        let mut before = before;
        if let (Some(before), DimRef::Own(b), DimRef::Own(n), DimRef::Own(i)) = (before.as_deref(), from, from, dim) {
            if let (Some(was), Some(is), Some(own)) = (before.dims.get(b), of.dims.get(n), self.dims.get_mut(i)) {
                if was.offset != is.offset {
                    own.offset = is.offset.abs().copysign(own.offset);
                }
            }
        }
        if let (Some(before), true) = (before.as_deref(), dim == from) {
            for (own, was, is) in [(&mut self.overall_width, &before.overall_width, &of.overall_width), (&mut self.overall_height, &before.overall_height, &of.overall_height)] {
                take_changed(&mut own.side, Some(&was.side), &is.side);
                take_changed(&mut own.offset, Some(&was.offset), &is.offset);
            }
        }
        let was = before.as_mut().and_then(|b| b.dim_look_mut(from)).cloned();
        if let (Some(own), Some(look)) = (self.dim_look_mut(dim), of.dim_look_mut(from)) {
            own.take_settings(look, was.as_ref());
        }
    }

    /// Deletes a dimension of the view (an overall one is switched off).
    pub fn remove_dim(&mut self, which: DimRef) {
        match which {
            DimRef::Width => self.overall_width.side = Some(DimSide::None),
            DimRef::Height => self.overall_height.side = Some(DimSide::None),
            DimRef::Own(n) if n < self.dims.len() => {
                self.dims.remove(n);
            }
            DimRef::Own(_) => {}
        }
    }

    /// Puts view `i` alone at `at`; the gaps of its group no longer hold.
    pub fn move_alone(page: &MountingDefaults, views: &mut [ViewPlace], i: usize, at: [f32; 2]) {
        let gaps = page.applied_model(&views[i]).gaps;
        for n in ViewPlace::group(views, i) {
            for (own, gap) in views[n].gaps.iter_mut().zip(gaps) {
                if gap != Some(Gap::Placed) {
                    *own = Some(Gap::Placed);
                }
            }
        }
        views[i].at = Some(at);
    }

    /// The views of the group of view `i`, itself among them.
    pub fn group(views: &[ViewPlace], i: usize) -> Vec<usize> {
        let of = &views[i];
        (0..views.len()).filter(|n| *n == i || !of.independent && !views[*n].independent && views[*n].enclosure == of.enclosure).collect()
    }

    /// Moves view `i` with its group.
    pub fn move_by(views: &mut [ViewPlace], i: usize, by: [f32; 2]) {
        for n in ViewPlace::group(views, i) {
            let at = views[n].at_value();
            views[n].at = Some([at[0] + by[0], at[1] + by[1]]);
        }
    }

    /// Gives the group of view `i` the scale `scale`; its views keep their arrangement around view `i`.
    pub fn scale_to(views: &mut [ViewPlace], i: usize, scale: f32) {
        let scale = scale.max(0.1);
        let (middle, by) = (views[i].at_value(), views[i].scale_value() / scale);
        for n in ViewPlace::group(views, i) {
            let at = views[n].at_value();
            views[n].at = Some([middle[0] + (at[0] - middle[0]) * by, middle[1] + (at[1] - middle[1]) * by]);
            views[n].scale = Some(scale);
        }
    }

    /// Shows another enclosure in the group of view `i`.
    pub fn show_enclosure(views: &mut [ViewPlace], i: usize, enclosure: Option<u64>) {
        for n in ViewPlace::group(views, i) {
            let dir = views[n].dir;
            views[n].show(enclosure, dir);
        }
    }
}

/// The plane a model view is cut at: what lies beyond `at` (mm, along `axis`) is left
/// out, or what lies before it with `flip`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SectionPlane {
    pub axis: Axis3,
    pub at: f32,
    pub flip: bool,
}

impl SectionPlane {
    /// A plane through the middle of the enclosure along `axis`: a new section shows the
    /// inside instead of cutting everything away.
    pub fn through_middle(axis: Axis3, e: &panel::Enclosure) -> Self {
        Self { axis, at: [e.width, e.height, e.depth][axis.index()] / 2.0, flip: false }
    }
}

/// A dimension of a model view drawn by hand between two points of the model (mm, the
/// coordinates of the 3D view).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HandDim {
    pub a: [f32; 3],
    pub b: [f32; 3],
}

/// What a 3D model view page ([`PageKind::Model`]) shows: its first view with the
/// section, the explosion and the hand dimensions, and further views beside it, all at
/// the scale of the page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelView {
    pub dir: ViewDir,
    /// A section view: the model cut open at a plane.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<SectionPlane>,
    /// Exploded view: how far the parts move apart (0: not exploded, 1: twice as far
    /// from the middle as they are) along `explode_axis`.
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub explode: f32,
    pub explode_axis: Axis3,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dimensions: Vec<HandDim>,
    /// The first view: doors, overall dimensions and place as in [`ViewPlace`].
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub doors: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub overall: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<[f32; 2]>,
    /// The views after the first one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<ViewPlace>,
    /// The whole line-up the enclosure is bayed in, not the enclosure alone.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub lineup: bool,
    /// Model views placed by hand with independent scales, crops, details, dimensions and
    /// titles; empty: automatic layout from `dir`/`views`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub placed: Vec<ViewPlace>,
    /// Page-level defaults for placed model views and their dimensions.
    #[serde(skip_serializing_if = "is_default")]
    pub defaults: MountingDefaults,
}

fn is_zero_f32(v: &f32) -> bool {
    *v == 0.0
}

/// A stored grid size (`Page::grid`) that is none of [`Page::GRIDS`]: not written, so a file never
/// gets one (a non-finite size would be written as `null`, which no `f32` reads).
fn no_grid_size(v: &f32) -> bool {
    !Page::GRIDS.contains(v)
}

/// Reads a stored grid size: one that is none of [`Page::GRIDS`] (too large for an `f32`, negative,
/// `null`, a size of a file edited by hand) is read as 0, none of its own.
fn grid_size<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    let g = Option::<f64>::deserialize(d)?.unwrap_or(0.0) as f32;
    Ok(if Page::GRIDS.contains(&g) { g } else { 0.0 })
}

impl ModelView {
    pub fn is_default(&self) -> bool {
        *self == ModelView::default()
    }

    /// The views of the page, the first one first.
    pub fn places(&self) -> Vec<ViewPlace> {
        std::iter::once(self.first()).chain(self.views.iter().cloned()).collect()
    }

    pub fn first(&self) -> ViewPlace {
        ViewPlace {
            dir: self.dir,
            doors: self.doors,
            overall: self.overall,
            at: self.at,
            section: self.section,
            explode: self.explode,
            explode_axis: self.explode_axis,
            ..ViewPlace::default()
        }
    }

    /// The first view from the front, with the top and the bottom among the further ones, none of the three placed by
    /// hand: the page then draws the front on the left and the top above the bottom beside it.
    pub fn front_top_bottom(&mut self) {
        self.placed.clear();
        (self.dir, self.at) = (ViewDir::Front, None);
        for dir in [ViewDir::Top, ViewDir::Bottom] {
            match self.views.iter_mut().find(|v| v.dir == dir) {
                Some(v) => v.at = None,
                None => self.views.push(ViewPlace { dir, ..ViewPlace::default() }),
            }
        }
    }

    /// Changes view `i` (0: the first one).
    pub fn set_place(&mut self, i: usize, v: ViewPlace) {
        if i == 0 {
            (self.dir, self.doors, self.overall, self.at) = (v.dir, v.doors, v.overall, v.at);
            self.section = v.section;
            self.explode = v.explode;
            self.explode_axis = v.explode_axis;
        } else if let Some(x) = self.views.get_mut(i - 1) {
            *x = v;
        }
    }
}

/// What an installation plan page ([`PageKind::InstallationPlan`]) shows besides the
/// rooms and the symbols of the devices.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlanView {
    /// The device tags beside the symbols.
    pub tags: bool,
    /// Symbols and connections in the colour of their circuit, with a legend of the
    /// circuits.
    pub circuit_colors: bool,
    /// The connections of the circuits from device to device.
    pub connections: bool,
    /// The location identifiers of the rooms (`+KIT`).
    pub room_names: bool,
    /// The descriptions of the rooms (`Kitchen`): those of their location identifiers in
    /// the structure management.
    pub room_descriptions: bool,
    /// The legend of the circuits and where it stands.
    pub legend: bool,
    pub legend_at: LegendAt,
    /// Font sizes in pt as printed: device tags (and cabinet names), rooms, legend.
    pub tag_size: f32,
    pub room_size: f32,
    pub legend_size: f32,
    /// Size of the device symbols and of the cabinet symbols in % (100: the usual plan
    /// symbol of 2.4 mm, the cabinet at its footprint).
    pub symbol_scale: f32,
    pub cabinet_scale: f32,
    /// The aspects of the device tags shown (the device name always): the full tag,
    /// or e.g. only the product aspect with the name (`-X1.6` of `=SD1+F1-X1.6`).
    #[serde(skip_serializing_if = "TagParts::is_all")]
    pub tag_parts: TagParts,
    /// The rooms (by name) the page is about: the drawing is centred on them, or fitted
    /// to them, and cut off at the edge of the drawing area; none: the whole level.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rooms: Vec<String>,
}

impl Default for PlanView {
    fn default() -> Self {
        PlanView {
            tags: true,
            circuit_colors: true,
            connections: true,
            room_names: true,
            room_descriptions: true,
            legend: true,
            legend_at: LegendAt::Right,
            tag_size: 6.5,
            room_size: 10.5,
            legend_size: 8.0,
            symbol_scale: 100.0,
            cabinet_scale: 100.0,
            tag_parts: TagParts::default(),
            rooms: Vec::new(),
        }
    }
}

/// Where the legend of an installation plan page stands: a column at a side, or a
/// band at the top or the bottom of the drawing area.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegendAt {
    #[default]
    Right,
    Left,
    Top,
    Bottom,
}

impl LegendAt {
    pub const ALL: [LegendAt; 4] = [LegendAt::Right, LegendAt::Left, LegendAt::Top, LegendAt::Bottom];

    /// Name shown (English, translate with `tr`).
    pub fn title(self) -> &'static str {
        match self {
            LegendAt::Right => tr_const!("Right"),
            LegendAt::Left => tr_const!("Left"),
            LegendAt::Top => tr_const!("Top"),
            LegendAt::Bottom => tr_const!("Bottom"),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            LegendAt::Right => "right",
            LegendAt::Left => "left",
            LegendAt::Top => "top",
            LegendAt::Bottom => "bottom",
        }
    }
}

/// Which aspects of a device tag (IEC 81346) are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TagParts {
    pub assignment: bool,
    pub function: bool,
    pub installation: bool,
    pub location: bool,
    pub other: bool,
    pub product: bool,
}

impl Default for TagParts {
    fn default() -> Self {
        TagParts { assignment: true, function: true, installation: true, location: true, other: true, product: true }
    }
}

impl TagParts {
    /// Only the device name (no aspect shown).
    pub const NONE: TagParts = TagParts { assignment: false, function: false, installation: false, location: false, other: false, product: false };

    const fn of(function: bool, installation: bool, location: bool, product: bool) -> TagParts {
        TagParts { assignment: function, function, installation, location, other: installation, product }
    }

    /// The usual choices: the full tag, location and device, function and device, the
    /// device alone.
    pub const PRESETS: [(&'static str, TagParts); 4] = [
        (tr_const!("Full tag"), TagParts::of(true, true, true, true)),
        (tr_const!("Location and device"), TagParts::of(false, false, true, true)),
        (tr_const!("Function and device"), TagParts::of(true, false, false, true)),
        (tr_const!("Device only"), TagParts::of(false, false, false, true)),
    ];

    pub fn is_all(&self) -> bool {
        *self == TagParts::default()
    }

    /// Tag `tag` with only these aspects (the device name always).
    pub fn apply(&self, tag: &str) -> String {
        if self.is_all() {
            tag.to_string()
        } else {
            structure::Dt::parse(tag).tag_with(|a| self.get(a))
        }
    }

    pub fn get_mut(&mut self, a: structure::Aspect) -> &mut bool {
        match a {
            structure::Aspect::Assignment => &mut self.assignment,
            structure::Aspect::Function => &mut self.function,
            structure::Aspect::Installation => &mut self.installation,
            structure::Aspect::Location => &mut self.location,
            structure::Aspect::Other => &mut self.other,
            structure::Aspect::Product => &mut self.product,
        }
    }

    pub fn get(&self, a: structure::Aspect) -> bool {
        let mut c = *self;
        *c.get_mut(a)
    }
}

impl PlanView {
    pub fn is_default(&self) -> bool {
        *self == PlanView::default()
    }
}

impl Default for Page {
    fn default() -> Self {
        Page::new(0, "1", "", PageKind::Schematic)
    }
}

impl Page {
    /// The own text of a property of the page ([`crate::properties::own`]).
    pub fn own<'a>(&'a self, prj: &'a Project, key: &str) -> Option<std::borrow::Cow<'a, str>> {
        crate::properties::own(prj, self.id, &self.values, key)
    }

    /// A schematic, overview or graphics page that is not released. A cover sheet with a layout of
    /// its own can be changed too, which only the project tells: ask [`Project::page_editable`].
    pub fn is_editable(&self) -> bool {
        self.kind.is_drawing() && !self.locked
    }

    /// Its texts and graphics can be changed: a page to edit, or a mounting layout page that is not released.
    pub fn takes_graphics(&self) -> bool {
        self.kind.takes_graphics() && !self.locked
    }

    /// The definition points of a file written before points had a line (plan 2.20) that give
    /// another number than their wire, with the number to give instead. There the number on
    /// the wires was the one shown, the point's only where it was applied last: the point
    /// takes one set by hand and gives none beside an automatic one.
    #[allow(deprecated)]
    fn outdated_numbers(&self) -> Vec<(usize, String)> {
        let of = |c: &ConnDef| {
            let w = self.wires.iter().find(|w| c.lies_on(w)).filter(|w| !w.number.is_empty() && w.number != c.number)?;
            Some(if w.number_fixed { w.number.clone() } else { String::new() })
        };
        let old = |c: &ConnDef| c.line == 0 && c.from.is_none() && !c.number.is_empty();
        self.conn_defs.iter().enumerate().filter(|(_, c)| old(c)).filter_map(|(i, c)| Some((i, of(c)?))).collect()
    }

    fn take_wire_numbers(&mut self) {
        for (i, number) in self.outdated_numbers() {
            self.conn_defs[i].number = number;
        }
    }

    /// [`bind_points`] for the points and wires of the page.
    pub fn bind_points(&mut self) {
        bind_points(&mut self.conn_defs, &self.wires);
    }

    /// The grid sizes in mm a page can keep, the editor offers and `set_page --grid` takes: EPLAN's
    /// sizes. On 8 and 16 mm some of the 4 mm connection points sit between grid points; the snap
    /// lines catch them.
    pub const GRIDS: [f32; 5] = [1.0, 2.0, 4.0, 8.0, 16.0];

    /// The grid size the page keeps, as shown and snapped to; none when the user's applies. A size
    /// that is none of [`Page::GRIDS`] (set in memory, NaN) or on a page that is no drawing gives
    /// none (a cover sheet can have a layout of its own); files are read and written through `grid_size` and `no_grid_size`.
    pub fn own_grid(&self) -> Option<f32> {
        Some(self.grid).filter(|g| (self.kind.is_drawing() || self.kind == PageKind::Cover) && Page::GRIDS.contains(g))
    }

    /// Sets the type of the page; one that is no drawing keeps no grid size, which nothing could
    /// show or clear there and which would come back with a drawing type.
    pub fn set_kind(&mut self, kind: PageKind) {
        self.kind = kind;
        if !kind.is_drawing() {
            self.grid = 0.0;
        }
    }

    pub fn new(id: u64, name: &str, description: &str, kind: PageKind) -> Page {
        Page {
            id,
            name: name.into(),
            description: description.into(),
            section: 0,
            assignment: String::new(),
            function: String::new(),
            installation: String::new(),
            location: String::new(),
            other: String::new(),
            product: String::new(),
            designation: BTreeMap::new(),
            locked: false,
            generated: false,
            made_by: None,
            condition: String::new(),
            title_block: String::new(),
            frame: String::new(),
            scale: 1.0,
            grid: 0.0,
            document: None,
            kind,
            type_key: String::new(),
            plan: PlanView::default(),
            model: ModelView::default(),
            mounting_face: None,
            mounting_views: Vec::new(),
            tag_legend_at: None,
            hide_enclosure_info: false,
            hide_scale: false,
            mounting_defaults: MountingDefaults::default(),
            report: None,
            symbols: Vec::new(),
            wires: Vec::new(),
            texts: Vec::new(),
            shapes: Vec::new(),
            dimensions: Vec::new(),
            images: Vec::new(),
            ref_drawings: Vec::new(),
            conn_defs: Vec::new(),
            cable_defs: Vec::new(),
            junctions: Vec::new(),
            values: Default::default(),
            macro_boxes: Vec::new(),
            structure_boxes: Vec::new(),
            regions: Vec::new(),
            moved_lines: Vec::new(),
            switched_off: Vec::new(),
            extra: Default::default(),
            disk: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.symbols.is_empty()
            && self.wires.is_empty()
            && self.texts.is_empty()
            && self.drawn_counts()[..3].iter().all(|n| *n == 0)
            && !self.drawn_unread()
            && self.conn_defs.is_empty()
            && self.cable_defs.is_empty()
            && self.junctions.is_empty()
            && self.structure_boxes.is_empty()
            && self.regions.is_empty()
    }
}

/// A section of pages, like a directory: holds pages and subsections. Its full
/// number (`2.3`) is the numbers of its parents and its own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Section {
    pub id: u64,
    /// Parent section; 0 = top level.
    #[serde(skip_serializing_if = "is_zero")]
    pub parent: u64,
    /// Number within the parent, e.g. `3` or `A`.
    pub number: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub struct SymbolInst {
    pub id: u64,
    /// Key into the symbol library.
    #[serde(skip_serializing_if = "stored_default")]
    pub sym: String,
    #[serde(skip_serializing_if = "stored_default")]
    pub pos: P,
    /// Quarter turns clockwise.
    #[serde(skip_serializing_if = "stored_default")]
    pub rot: u8,
    #[serde(skip_serializing_if = "stored_default")]
    pub mirror: bool,
    /// Device tag, e.g. `-K1`: the text of the name row of [`SymbolInst::device`] (derived;
    /// set it with [`SymbolInst::set_tag`]). The store form writes the id of the device or cable.
    #[serde(skip_serializing_if = "stored_default", serialize_with = "device_ref::pair::first", deserialize_with = "device_ref::pair::read_first")]
    pub tag: String,
    /// The hidden id of the device of `tag`, in memory only (roadmap 2.2b PR 3).
    #[serde(skip)]
    pub device: device_ref::DeviceRef,
    /// The hidden id of the cable of a cable symbol ([`SymbolInst::is_cable_symbol`]), in memory
    /// only; a cable symbol has no device.
    #[serde(skip)]
    pub cable_ref: device_ref::CableRef,
    /// Symbol specific designation: terminal number, potential name, PLC address,
    /// interruption point name, ...
    #[serde(skip_serializing_if = "stored_default")]
    pub label: String,
    #[serde(skip_serializing_if = "stored_default")]
    pub function_text: String,
    /// Connection point designations, one per symbol pin.
    #[serde(skip_serializing_if = "stored_default")]
    pub pins: Vec<String>,
    /// Stable numbers of the connection points, one per symbol pin (roadmap 2.43,
    /// module `points`); empty: 1, 2, 3 … in the order of the pins.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub point_ids: Vec<u32>,
    /// The highest connection point number given out, so that the number of a dropped point
    /// is not given again; 0: none beyond the points there are.
    #[serde(skip_serializing_if = "is_zero")]
    pub point_max: u32,
    /// Logic attributes set on connection points, by point number (`points::ATTRIBUTES`).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub point_values: BTreeMap<u32, properties::Values>,
    /// Tag block placed by hand: position of its top-left corner relative to `pos`. A symbol that
    /// writes its tag in a field (a terminal, a PLC point) writes it there instead, unless its tag
    /// block shows a function text: then the block alone is placed. A place of the field in
    /// `user_defined` goes before it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_offset: Option<P>,
    /// Place of the contact image of a coil or another main function; None: the one
    /// of the project ([`CrossRefs::contact_image_place`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact_image_place: Option<ContactImagePlace>,
    /// Contact image placed by hand: middle of the contact of its first row (a mirror)
    /// or the point where its lines cross (a cross) relative to `pos`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact_image_offset: Option<P>,
    /// Connection point designations placed by hand, one per symbol pin (missing or
    /// default ones are placed automatically).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pin_placements: Vec<PinPlacement>,
    /// Interruption points: side of the name and the cross reference.
    #[serde(skip_serializing_if = "TextSide::is_auto")]
    pub text_side: TextSide,
    /// Name of an interruption point placed by hand, or the text of the label field of another
    /// symbol (terminal number, PLC address); a place of the field in `user_defined` goes before it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_place: Option<TextPlace>,
    /// Interruption points: cross reference placed by hand.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xref_place: Option<TextPlace>,
    /// Interruption points: on a vertical conductor the name and the cross reference
    /// are turned along it (read from bottom to top), as they are on a horizontal one.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub text_along: bool,
    /// Terminals: level of this terminal of a multi-level block (1 = bottom; missing: 1). Files
    /// before roadmap 2.21 PR 2 could give it by the designation in the strip
    /// (`StripData::levels`), which the load moves here ([`terminal_blocks`]).
    #[serde(default, skip_serializing_if = "level_not_saved", deserialize_with = "terminal_level")]
    pub level: Option<u8>,
    /// Terminals and plug pins: place among the terminals of the strip or the pins of the plug,
    /// a key of [`crate::sort_key`]; empty: by designation among the keyed ones
    /// ([`terminal_order`], roadmap 2.21). Interruption points: place among those of the name, as
    /// set by hand; empty: after the keyed ones, in schematic order (roadmap F06.11).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sort_key: String,
    /// Terminals on an upper level: the hidden ID of the terminal whose block they stand on (0:
    /// it starts a block or stands alone), so that a sort, a renumbering or a new designation
    /// leaves the blocks as they are ([`terminal_blocks`], roadmap 2.21).
    #[serde(skip_serializing_if = "stored_default")]
    pub block: u64,
    /// Terminals: drawn open, so that its sides are not connected. What
    /// shows nets sees it open; the calculations reckon with it closed (roadmap F08.8, `netlist::as_drawn`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub opened: bool,
    /// Terminals: external and internal side are the other way round than its strip says
    /// ([`StripData::external_below`], roadmap F08.3).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sides_swapped: bool,
    /// Terminals: a main terminal, which begins an area of its strip that reaches to the next one (roadmap F08.5,
    /// `strips::areas`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub area_start: bool,
    /// Main terminals: number of the part of their area; empty: the parts of the strip.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub area_part: String,
    /// The function template of its device's parts it was paired with: its place in the
    /// templates of the parts, from 1; 0 is none ([`crate::parts::pair_templates`], roadmap 2.22).
    #[serde(skip_serializing_if = "is_zero")]
    pub template: u32,
    /// Shield points ([`SymbolInst::is_shield_point`]): the id of the shield row ([`line::Shield`]) the symbol
    /// connects, which also names its cable; 0: none chosen.
    #[serde(skip_serializing_if = "is_zero")]
    pub shield: u64,
    /// Further properties shown beside the symbol (part number, description …).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub props: Vec<PlacedProp>,
    /// Placement scheme the placed properties were taken from.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub scheme: String,
    /// Arrangement entry of the connection point designations (from the scheme).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin_text: Option<ArrangedText>,
    /// Arrangement entry of the contact image (from the scheme).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact_text: Option<ArrangedText>,
    /// Look of the tag block set by hand (height, angle, alignment, box width, bold,
    /// italic); None: as the page writes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_text: Option<TagText>,
    /// What is set at this placed symbol in place of what its symbol gives.
    #[serde(skip_serializing_if = "UserDefined::is_empty")]
    pub user_defined: UserDefined,
    /// Function definition; empty = the symbol's built-in one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub function_def: String,
    /// The hidden id of the symbol that is the function of this further placement (roadmap
    /// 2.19, [`crate::placements`]); 0: the symbol is a function itself.
    #[serde(skip_serializing_if = "is_zero")]
    pub function: u64,
    /// A further placement of a terminal that shows some of its connection points at another place, wired there
    /// (roadmap F08.9, [`SymbolInst::is_piece`]).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub piece: bool,
    /// A symbol of a main function that is not the main function of its device (roadmap 2.19,
    /// `set_main_function`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub auxiliary: bool,
    /// The tag was adopted from the neighbour in the search direction (roadmap F04.4) and is
    /// derived again when the symbol is moved; a tag set by hand ([`SymbolInst::set_tag`]) is its own.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub adopted: bool,
    /// Function, terminal and PLC connection point property values.
    #[serde(skip_serializing_if = "properties::SymbolValues::is_empty")]
    pub values: properties::SymbolValues,
    /// Shared logical channels shown by several representations of this device.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub plc_bindings: BTreeMap<usize,plc_hw::ChannelBinding>,
    /// Freely drawn device box: width and height of its outline, from `pos` towards
    /// +x / +y before the rotation (see [`crate::device_boxes`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<P>,
    /// Corners of a device box that is no rectangle, from `pos` before the rotation; `size` is
    /// then the extent of them, for versions that know rectangles only. Empty: a rectangle.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub outline: Vec<P>,
    /// Device box: on a schematic page its texts are drawn in the scale of the page
    /// ([`Page::scale`]).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub scale_texts: bool,
    /// Connection point designation placed by hand (symbols with one connection point,
    /// such as device connection points); None: beside the connection point.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin_label: Option<PinLabel>,
    /// Connection points that preset the end of their connections, by pin index; it
    /// wins over [`WireSettings::source_by`].
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub pin_ends: BTreeMap<usize, ConnectionEnd>,
    /// What a device box does for the device of its tag (see [`crate::device_boxes`]).
    #[serde(skip_serializing_if = "DeviceBoxRole::is_device")]
    pub box_role: DeviceBoxRole,
    /// Fields this version does not know, kept as they were read.
    #[serde(flatten, skip_serializing_if = "extra::Extra::is_empty")]
    pub extra: extra::Extra,
}

/// What a device box does for the device of its tag.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceBoxRole {
    /// The box is the device.
    #[default]
    Device,
    /// More connection points of a device placed elsewhere.
    Extension,
    /// Connection points a device placed elsewhere already has, shown again.
    View,
}

impl DeviceBoxRole {
    pub fn is_device(&self) -> bool {
        *self == DeviceBoxRole::Device
    }
}

/// Position of a connection point designation relative to the symbol position and
/// its alignment.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PinLabel {
    pub offset: P,
    pub anchor: crate::symbols::Anchor,
}

// A cable symbol keeps the tag of its cable as text: its `function.cable` value, which tells it is
// one, holds the tag as text too.
device_ref::ref_pairs!(
    SymbolInst,
    |s| [if s.is_cable_symbol() { 0 } else { device_ref::pair::device(s.device, &s.tag) }, 0],
    |s, [id, _]| if id != 0 {
        s.device = device_ref::DeviceRef(id);
    }
);

impl SymbolInst {
    /// Sets the device tag. The symbol is unbound until [`Project::bind_devices`] (which
    /// every commit runs) looks the tag up: a tag that exists joins that device.
    pub fn set_tag(&mut self, tag: impl Into<String>) {
        self.tag = tag.into();
        self.adopted = false;
        self.device = Default::default();
        self.cable_ref = Default::default();
    }

    /// Whether the symbol shows the tag of a cable (its `function.cable` value is its tag):
    /// a cable symbol belongs to the cable, not to a device.
    pub fn is_cable_symbol(&self) -> bool {
        !self.values.cable().is_empty() && self.values.cable() == self.tag
    }

    /// Whether the symbol is the connection point of a cable shield: a cable symbol that stands for the shield row
    /// [`SymbolInst::shield`] and is no function of a device, no core and no load.
    pub fn is_shield_point(&self) -> bool {
        self.library_key() == crate::symbols::CABLE_SHIELD
    }

    /// The cable of a shield point: no function data, it stands at the point itself and has no further placements.
    pub fn shield_cable(&self) -> &str {
        self.values.cable()
    }

    /// Makes a shield point show the shield `shield` of the cable `cable` (empty and 0: none).
    pub fn set_shield(&mut self, cable: &str, shield: u64) {
        self.set_tag(cable);
        self.values.set_cable(cable);
        self.shield = shield;
    }

    /// The own text of a property of the symbol ([`crate::properties::own`]).
    pub fn own<'a>(&'a self, prj: &'a Project, key: &str) -> Option<std::borrow::Cow<'a, str>> {
        crate::properties::own(prj, self.id, &self.values, key)
    }

    /// The key of the symbol this one places, without its scale factor
    /// ([`crate::symlib::scaled_key`]).
    pub fn library_key(&self) -> &str {
        crate::symlib::library_key(&self.sym)
    }

    /// Area of the symbol graphics in its own coordinates: the outline of a device box,
    /// else the symbol's.
    pub fn local_bounds(&self, def: &crate::symbols::SymbolDef) -> crate::geom::R {
        match self.size {
            Some(_) if self.outline.len() >= 3 => {
                let mut r = crate::geom::R::nothing();
                self.outline.iter().for_each(|q| r.extend(*q));
                r
            }
            Some(sz) => crate::geom::R::from_points(p(0.0, 0.0), sz),
            None => def.bounds,
        }
    }

    /// The corners on the page of a device box that is no rectangle (a device box is not
    /// mirrored).
    pub fn page_outline(&self) -> Option<Vec<P>> {
        (self.size.is_some() && self.outline.len() >= 3).then(|| self.outline.iter().map(|q| self.pos + q.transform(self.rot, false)).collect())
    }

    /// How much larger the texts of the symbol are drawn on `page`: those of a device box set
    /// to it follow the scale of a schematic page (1 : 2 draws them half as large).
    pub fn text_factor(&self, page: &Page) -> f32 {
        if self.scale_texts && page.kind == PageKind::Schematic { 1.0 / crate::graphics::page_scale(page) } else { 1.0 }
    }

    /// Area of the symbol graphics on the page (a device box is not mirrored).
    pub fn bounds(&self, def: &crate::symbols::SymbolDef) -> crate::geom::R {
        let b = self.local_bounds(def);
        let mirror = self.mirror && self.size.is_none();
        let mut r = crate::geom::R::nothing();
        for c in [b.min, p(b.max.x, b.min.y), b.max, p(b.min.x, b.max.y)] {
            r.extend(self.pos + c.transform(self.rot, mirror));
        }
        r
    }

    /// A cable marker follows its inventory; other explicit part references never fall back.
    pub fn selected_part_number<'a>(&self, prj: &'a Project) -> Option<&'a str> {
        if let Some(tag)=prj.function_of(self).own(prj, "function.cable") {
            return prj.cable(&tag).filter(|cable|!cable.part.is_empty()).map(|cable|cable.part.as_str())
        }
        if let Some(number) = prj.function_of(self).values.get("function.part_number") {
            if let Some(device) = prj.devices.get(&self.tag) {
                if let Some(part)=device.parts.iter().find(|p|p.number==*number) {return Some(part.number.as_str());}
            }
            return prj.cable(&self.tag).filter(|c| c.part == *number).map(|c| c.part.as_str());
        }
        self.assigned_part_number(prj, 1)
    }

    pub fn assigned_part_number<'a>(&self, prj: &'a Project, index: usize) -> Option<&'a str> {
        let index = index.checked_sub(1)?;
        if let Some(tag)=prj.function_of(self).own(prj, "function.cable") {
            return prj.cable(&tag).filter(|cable|index==0 && !cable.part.is_empty()).map(|cable|cable.part.as_str())
        }
        if let Some(device) = prj.devices.get(&self.tag) {
            return device.parts.get(index).map(|part| part.number.as_str());
        }
        prj.cable(&self.tag).filter(|c| index == 0 && !c.part.is_empty()).map(|c| c.part.as_str())
    }

    /// Electrical identity of an interruption point; its displayed name stays unchanged.
    pub fn interruption_key(&self) -> String {
        match Some(self.values.connection_scope()).filter(|scope| !scope.is_empty()) {
            Some(scope) => format!("\0{}\0{}", scope, self.label),
            None => self.label.clone(),
        }
    }

    /// Whether an interruption point is the source of a star, by its own value of `function.star_source`.
    pub fn is_star_source(&self) -> bool {
        self.values.get("function.star_source").is_some_and(|v| v == "true")
    }
}

/// The level of a terminal symbol in a project file: 2 to 9 is a level of its own, 0 and
/// 1 none. Anything else loads all the same and counts as no level
/// ([`SymbolInst::own_level`]); the check reports it. A whole number up to 255 is kept and
/// saved as it was; one that does not fit (negative, larger, not a whole number) is held
/// as 255 and left out when the project is saved.
///
/// Counted in [`BAD_LEVELS`], for the user.
fn terminal_level<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u8>, D::Error> {
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Raw {
        Whole(i64),
        Number(f64),
        Other(serde::de::IgnoredAny),
    }
    let raw: Option<Raw> = serde::Deserialize::deserialize(d)?;
    let bad = || {
        BAD_LEVELS.set(BAD_LEVELS.get() + 1);
        Some(u8::MAX)
    };
    let whole = |v: i64| match v {
        0 | 1 => None,
        2..=255 => Some(v as u8),
        _ => bad(),
    };
    Ok(match raw {
        None => None,
        Some(Raw::Whole(v)) => whole(v),
        Some(Raw::Number(v)) if v.fract() == 0.0 && v.abs() < 1e15 => whole(v as i64),
        Some(Raw::Number(_) | Raw::Other(_)) => bad(),
    })
}

thread_local! {
    /// The levels of terminals of the text being read that are none ([`terminal_level`]).
    static BAD_LEVELS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Whether the level of a terminal symbol is left out of the project file: none, or one
/// that did not fit when it was read (see [`terminal_level`]).
fn level_not_saved(level: &Option<u8>) -> bool {
    level.is_none_or(|l| l == u8::MAX)
}

/// Levels of multi-level terminals: 1 (bottom) to 9.
pub const MAX_TERMINAL_LEVEL: u8 = 9;

/// Designation and level of a terminal key typed by hand (`3`, `3@2`): `@` and one digit
/// of 1 to 9 right after a designation is a level (`3@1` is level 1, no level of its own);
/// anything else, also `1@0`, `3@` or `3@12`, is a designation as it is.
pub fn parse_terminal_key(text: &str) -> (&str, Option<u8>) {
    match text.rsplit_once('@') {
        Some((base, n)) if !base.is_empty() && n.len() == 1 => match n.as_bytes()[0] {
            d @ b'1'..=b'9' => (base, Some(d - b'0')),
            _ => (text, None),
        },
        _ => (text, None),
    }
}

impl Default for SymbolInst {
    fn default() -> Self {
        SymbolInst {
            id: 0,
            sym: String::new(),
            pos: p(0.0, 0.0),
            rot: 0,
            mirror: false,
            tag: String::new(),
            device: Default::default(),
            cable_ref: Default::default(),
            label: String::new(),
            function_text: String::new(),
            pins: Vec::new(),
            point_ids: Vec::new(),
            point_max: 0,
            point_values: BTreeMap::new(),
            tag_offset: None,
            contact_image_place: None,
            contact_image_offset: None,
            pin_placements: Vec::new(),
            text_side: TextSide::Auto,
            label_place: None,
            xref_place: None,
            text_along: false,
            level: None,
            sort_key: String::new(),
            block: 0,
            opened: false,
            sides_swapped: false,
            piece: false,
            area_start: false,
            area_part: String::new(),
            template: 0,
            shield: 0,
            props: Vec::new(),
            scheme: String::new(),
            pin_text: None,
            contact_text: None,
            tag_text: None,
            user_defined: UserDefined::default(),
            function_def: String::new(),
            function: 0,
            auxiliary: false,
            adopted: false,
            values: Default::default(),
            plc_bindings: BTreeMap::new(),
            size: None,
            outline: Vec::new(),
            scale_texts: false,
            pin_label: None,
            pin_ends: BTreeMap::new(),
            box_role: DeviceBoxRole::Device,
            extra: Default::default(),
        }
    }
}

impl SymbolInst {
    /// Placement of the designation of pin `i` (default: automatic).
    pub fn pin_placement(&self, i: usize) -> PinPlacement {
        self.pin_placements.get(i).copied().unwrap_or_default()
    }

    /// Places the designation of pin `i`; trailing automatic ones are not stored.
    pub fn set_pin_placement(&mut self, i: usize, label: PinPlacement) {
        if self.pin_placements.len() <= i {
            self.pin_placements.resize(i + 1, PinPlacement::default());
        }
        self.pin_placements[i] = label;
        while self.pin_placements.last().is_some_and(|l| l.is_auto()) {
            self.pin_placements.pop();
        }
    }

    /// Key of a terminal in the strip's jumpers and in references as the symbol alone gives
    /// it: its designation, and for a terminal on an upper level `designation@level` (`3@2`).
    /// One on the block of a terminal with another designation is called by its designation
    /// alone ([`Project::terminal_key`]).
    pub fn terminal_key(&self) -> String {
        match self.own_level() {
            Some(l) => format!("{}@{}", self.label, l),
            None => self.label.clone(),
        }
    }

    /// The level of a terminal set on the symbol, if it is one (2 to 9).
    pub fn own_level(&self) -> Option<u8> {
        self.level.filter(|l| (2..=MAX_TERMINAL_LEVEL).contains(l))
    }

    /// Shows the name and the cross reference of an interruption point on `side`,
    /// dropping texts placed by hand.
    pub fn set_text_side(&mut self, side: TextSide) {
        self.text_side = side;
        self.label_place = None;
        self.xref_place = None;
        // Turned texts belong to the automatic placement.
        if !side.is_auto() {
            self.text_along = false;
        }
    }

    /// Turns the name and the cross reference of a vertical interruption point along its
    /// conductor, or sets them horizontal again. Turning puts the side on automatic and
    /// drops the texts placed by hand (the caller checks that the point is vertical:
    /// [`crate::render::is_vertical_point`]); turning back leaves the placement as it is.
    pub fn set_text_along(&mut self, along: bool) {
        self.text_along = along;
        if along {
            self.set_text_side(TextSide::Auto);
        }
    }

    /// Are the name or the cross reference not placed automatically?
    pub fn texts_placed(&self) -> bool {
        !self.text_side.is_auto() || self.label_place.is_some() || self.xref_place.is_some() || self.text_along
    }
}

/// Where the name and the cross reference of an interruption point are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextSide {
    /// Horizontal points: the name above and the cross reference below the conductor,
    /// ending at the connection point (inside the page for points at its edge);
    /// vertical points: beside the arrow.
    #[default]
    Auto,
    Above,
    Below,
    Left,
    Right,
}

impl TextSide {
    pub const ALL: [TextSide; 5] = [TextSide::Auto, TextSide::Above, TextSide::Below, TextSide::Left, TextSide::Right];

    pub fn is_auto(&self) -> bool {
        *self == TextSide::Auto
    }

    /// Name in commands and files.
    pub fn code(self) -> &'static str {
        match self {
            TextSide::Auto => "auto",
            TextSide::Above => "above",
            TextSide::Below => "below",
            TextSide::Left => "left",
            TextSide::Right => "right",
        }
    }

    pub fn from_code(code: &str) -> Option<TextSide> {
        TextSide::ALL.into_iter().find(|s| s.code() == code)
    }

    pub fn title(self) -> &'static str {
        match self {
            TextSide::Auto => tr("Automatic"),
            TextSide::Above => tr("Above"),
            TextSide::Below => tr("Below"),
            TextSide::Left => tr("Left"),
            TextSide::Right => tr("Right"),
        }
    }
}

/// A symbol text placed by hand: its anchor point (vertically centred) relative to the
/// symbol position, its horizontal alignment and its rotation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextPlace {
    pub offset: P,
    #[serde(skip_serializing_if = "is_left", default = "default_anchor")]
    pub anchor: Anchor,
    /// Rotation in degrees, counter-clockwise on the page (90: reads from bottom to
    /// top), about the anchor point; the symbol's own turns do not change it.
    #[serde(skip_serializing_if = "is_zero", default)]
    pub angle: f32,
}

/// Placement of a connection point designation set by hand. Side and offset are in
/// the symbol's own orientation; the default is automatic placement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PinPlacement {
    /// Side of the connection point; None = chosen automatically.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<LabelSide>,
    /// Shift from the position of the side in mm.
    #[serde(skip_serializing_if = "is_zero")]
    pub offset: P,
}

impl PinPlacement {
    pub fn is_auto(&self) -> bool {
        *self == PinPlacement::default()
    }
}

/// Fixed placeable properties of older files (now property keys, see
/// [`PropKind::key`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PropKind {
    #[default]
    Description,
    PartNumber,
    TypeNumber,
    Manufacturer,
    Label,
    Pins,
    Structure,
}

/// A property shown at a position relative to a symbol.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlacedProp {
    /// Property key (with index), see [`crate::properties`].
    pub key: String,
    /// Anchor point of the text relative to the symbol position.
    pub offset: P,
    pub size: f32,
    #[serde(skip_serializing_if = "is_left", default = "default_anchor")]
    pub anchor: crate::symbols::Anchor,
    /// Shown as `Name: value`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub name: bool,
    /// Fixed property of older files, converted on loading.
    #[serde(rename = "kind", skip_serializing)]
    pub legacy: Option<PropKind>,
    /// Font, width factor, style, colour, layer, visibility.
    #[serde(skip_serializing_if = "is_zero")]
    pub text: PropText,
    /// Vertical alignment, angle, line spacing, languages.
    #[serde(skip_serializing_if = "is_zero")]
    pub format: PropFormat,
    /// Frame, fill and leader line.
    #[serde(rename = "box", skip_serializing_if = "is_zero")]
    pub text_box: PropBox,
    /// Fixed width and height, line breaks, hyphenation, shrinking.
    #[serde(skip_serializing_if = "is_zero")]
    pub fit: PropFit,
    /// Unit, decimal places, zero as blank, date format.
    #[serde(skip_serializing_if = "is_zero")]
    pub value: PropValueFormat,
    /// Docking, centring, base point, column and row.
    #[serde(skip_serializing_if = "is_zero")]
    pub position: PropPosition,
    /// Changed at the symbol: placing its scheme again keeps this text ("user defined").
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub local: bool,
}

impl Default for PlacedProp {
    fn default() -> Self {
        PlacedProp {
            key: String::new(),
            offset: p(4.0, 4.0),
            size: 2.0,
            anchor: crate::symbols::Anchor::Left,
            name: false,
            legacy: None,
            text: Default::default(),
            format: Default::default(),
            text_box: Default::default(),
            fit: Default::default(),
            value: Default::default(),
            position: Default::default(),
            local: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, remote = "Self")]
pub struct Wire {
    pub id: u64,
    #[serde(skip_serializing_if = "stored_default")]
    pub a: P,
    #[serde(skip_serializing_if = "stored_default")]
    pub b: P,
    /// Cubic control offsets from the start and end terminals, in page millimetres.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bend: Option<[P; 2]>,
    /// Wire colour set manually (e.g. "BK", "BU", "GNYE"); empty = from the
    /// potential definition or the project default.
    #[serde(skip_serializing_if = "stored_default")]
    pub color: String,
    /// Cross-section set manually (e.g. "1.5 mm²"); empty = automatic. Hoses and
    /// pipes (fluid nets): nominal size, e.g. "8 mm" or "DN25".
    #[serde(skip_serializing_if = "stored_default")]
    pub cross_section: String,
    /// Conductor construction/type, e.g. H07V-K or MKEM; empty = unspecified.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub wire_type: String,
    /// Name of the connection class whose values the wire takes unless set on it; empty = none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub class: String,
    /// Medium of a hose / pipe; None = the project's default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub medium: Option<fluid::Medium>,
    /// Length of a hose / pipe in metres; 0 = not set.
    #[serde(skip_serializing_if = "is_zero")]
    pub length: f32,
    /// Hose / tube / pipe configuration (line type, part, fittings, rating).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hose: Option<fluid::HoseConfig>,
    /// Wire (connection) number of an older file: moved onto a definition point on load
    /// ([`Project::normalize`]), so empty in a project read; plan 2.20, PR 4.
    #[serde(skip_serializing_if = "String::is_empty")]
    #[deprecated(note = "the number of a connection is on its definition points (`connection::set_number`, `wirenum::number_of`)")]
    pub number: String,
    /// Set manually: automatic numbering keeps it (an older file, as `number`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[deprecated(note = "the number of a connection is on its definition points (`connection::set_number`, `wirenum::number_of`)")]
    pub number_fixed: bool,
    /// Suppress automatic number and cable/core labels when annotations are placed separately.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_labels: bool,
    /// Explicit live labels, retained independently of automatic label visibility.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<wiring::WireLabel>,
    /// Per-wire junction policy; None inherits the page's legacy setting.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub explicit_junctions: Option<bool>,
    /// Tag of the cable this wire is a core of, and the core designation.
    #[serde(skip_serializing_if = "String::is_empty", serialize_with = "device_ref::pair::first", deserialize_with = "device_ref::pair::read_first")]
    pub cable: String,
    /// The cable of `cable` by id, in memory only (set the text with [`Wire::set_cable`]).
    #[serde(skip)]
    pub cable_ref: device_ref::CableRef,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub core: String,
    /// Core designation placed by hand: offset from its automatic position.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub core_offset: Option<P>,
    /// Cable tag placed by hand (on the wire that shows it): offset from its
    /// automatic position.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cable_offset: Option<P>,
    /// Fields this version does not know, kept as they were read.
    #[serde(flatten, skip_serializing_if = "extra::Extra::is_empty")]
    pub extra: extra::Extra,
}

device_ref::ref_pairs!(Wire, |w| [device_ref::pair::cable(w.cable_ref, &w.cable), 0], |w, [id, _]| if id != 0 {
    w.cable_ref = device_ref::CableRef(id);
});

impl Wire {
    /// Sets the cable tag. The wire is unbound until [`Project::bind_devices`] (which every
    /// commit runs) looks the tag up: a tag that is a cable joins that cable.
    pub fn set_cable(&mut self, tag: impl Into<String>) {
        self.cable = tag.into();
        self.cable_ref = Default::default();
    }

    /// Cubic handle vectors relative to the corresponding sheet endpoints.
    pub fn bezier_offsets(&self) -> [P; 2] {
        self.bend.unwrap_or([(self.b - self.a) * (1.0 / 3.0), (self.a - self.b) * (1.0 / 3.0)])
    }

    /// Point on the sheet wire at Bézier parameter t, from start to end.
    pub fn point_at(&self, t: f32) -> P {
        if self.bend.is_none() { return self.a + (self.b - self.a) * t; }
        let [c, d] = self.bezier_offsets();
        let s = 1.0 - t;
        self.a * (s*s*s) + (self.a + c) * (3.0*s*s*t) + (self.b + d) * (3.0*s*t*t) + self.b * (t*t*t)
    }

    /// Polyline shared by rendering and sheet geometry queries.
    pub fn drawn_points(&self) -> Vec<P> {
        if self.bend.is_none() { return vec![self.a, self.b]; }
        (0..=64).map(|i| self.point_at(i as f32 / 64.0)).collect()
    }

    /// Consecutive line segments used to display the sheet path.
    pub fn sheet_segments(&self) -> impl Iterator<Item = (P, P)> + '_ {
        let count = if self.bend.is_some() { 64 } else { 1 };
        (0..count).map(move |i| (self.point_at(i as f32 / count as f32), self.point_at((i + 1) as f32 / count as f32)))
    }

    /// Point indicating the outgoing direction at an endpoint of a sheet wire.
    pub fn leaving_towards(&self, end: P, fallback: P) -> P {
        if let Some([first,last]) = self.bend {
            if end.same(self.a) && first.len() > 0.001 { return end + first; }
            if end.same(self.b) && last.len() > 0.001 { return end + last; }
        }
        fallback
    }

    /// Whether the interior accepts an electrical contact (bent wires use terminals only).
    pub fn contact_inside(&self, q: P) -> bool {
        self.bend.is_none() && crate::geom::on_segment_interior(q, self.a, self.b)
    }

    /// Distance in page millimetres to the drawn path.
    pub fn distance_to(&self, q: P) -> f32 {
        if self.bend.is_none() { return crate::geom::dist_to_segment(q, self.a, self.b); }
        self.drawn_points().windows(2).map(|s| crate::geom::dist_to_segment(q, s[0], s[1])).fold(f32::INFINITY, f32::min)
    }

    /// Where the line `a`–`b` crosses the drawn wire first: the parameter on the line and the one on
    /// the wire, both 0 to 1.
    pub fn crossed_by(&self, a: P, b: P) -> Option<(f32, f32)> {
        use crate::geom::segment_crossing;
        if self.bend.is_none() {
            return Some((segment_crossing(a, b, self.a, self.b)?, segment_crossing(self.a, self.b, a, b)?));
        }
        let points = self.drawn_points();
        let segments = (points.len() - 1) as f32;
        points.windows(2).enumerate().filter_map(|(i, s)| {
            let on_line = segment_crossing(a, b, s[0], s[1])?;
            let on_piece = segment_crossing(s[0], s[1], a, b)?;
            Some((on_line, (i as f32 + on_piece) / segments))
        }).min_by(|left, right| left.0.total_cmp(&right.0))
    }

    /// The share of its drawn length from its end `a` at the place nearest to `q`, 0 to 1.
    pub fn share_at(&self, q: P) -> f32 {
        if self.bend.is_none() {
            return (self.a.dist(q) / self.a.dist(self.b).max(1e-4)).clamp(0.0, 1.0);
        }
        let (mut nearest, mut at, mut length) = (f32::INFINITY, 0.0, 0.0);
        for s in self.drawn_points().windows(2) {
            let (len, off) = (s[0].dist(s[1]), crate::geom::dist_to_segment(q, s[0], s[1]));
            if off < nearest {
                let (ab, aq) = (s[1] - s[0], q - s[0]);
                let along = ((aq.x * ab.x + aq.y * ab.y) / len.max(1e-4)).clamp(0.0, len);
                (nearest, at) = (off, length + along);
            }
            length += len;
        }
        (at / length.max(1e-4)).clamp(0.0, 1.0)
    }

    /// The place on the drawn wire at the share `t` of its length ([`Wire::share_at`]).
    pub fn at_share(&self, t: f32) -> P {
        if self.bend.is_none() {
            return self.point_at(t);
        }
        let points = self.drawn_points();
        let mut rest = points.windows(2).map(|s| s[0].dist(s[1])).sum::<f32>() * t.clamp(0.0, 1.0);
        for s in points.windows(2) {
            let len = s[0].dist(s[1]);
            if rest <= len {
                return s[0] + (s[1] - s[0]) * (rest / len.max(1e-4));
            }
            rest -= len;
        }
        self.b
    }

    /// Parameter of the sampled point nearest the pointer.
    pub fn drag_parameter(&self, q: P) -> f32 {
        (1..64).map(|i| i as f32 / 64.0).min_by(|a,b| self.point_at(*a).dist(q).total_cmp(&self.point_at(*b).dist(q))).unwrap_or(0.5)
    }

    pub fn requires_explicit_junctions(&self,page:&Page)->bool {
        self.explicit_junctions.unwrap_or_else(||page.values.explicit_wire_junctions())
    }

    pub fn junction_policy(&self)->&'static str {
        match self.explicit_junctions {None=>"inherit",Some(true)=>"explicit",Some(false)=>"implicit"}
    }

    /// Whether it carries a number of an older file or clip ([`Wire::clear_legacy_number`]).
    #[allow(deprecated)]
    pub fn has_legacy_number(&self) -> bool {
        !self.number.is_empty() || self.number_fixed
    }

    /// Forgets a number a wire of an older file or clip carries, read nowhere once its
    /// connection is numbered on definition points ([`Project::normalize`]).
    #[allow(deprecated)]
    pub fn clear_legacy_number(&mut self) {
        self.number.clear();
        self.number_fixed = false;
    }

    pub fn same_properties(&self,other:&Self)->bool {
        self.bend.is_none() && other.bend.is_none() && self.color==other.color && self.cross_section==other.cross_section && self.wire_type==other.wire_type && self.class==other.class
            && self.medium==other.medium && self.length==other.length && self.hose==other.hose
            && self.hide_labels==other.hide_labels
            && self.cable==other.cable && self.core==other.core && self.explicit_junctions==other.explicit_junctions
    }
}

/// `skip_serializing_if` for numbers at their default.
pub(crate) fn is_zero<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// A cable; its cores are assigned to wires (`Wire::cable` / `Wire::core`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Cable {
    pub id: u64,
    /// Complete device tag, e.g. `=A1-W1`.
    pub tag: String,
    /// Cable type, e.g. "H07RN-F 4G1.5".
    #[serde(skip_serializing_if = "stored_default")]
    pub cable_type: String,
    /// Core designations separated by blanks, e.g. "BN BK GY GNYE" or "1 2 3 GNYE".
    #[serde(skip_serializing_if = "stored_default")]
    pub cores: String,
    /// The twisted pair (or triple, or quad) of each core in the order of [`Self::cores`], separated by blanks, `-` for
    /// a core of none, e.g. "1 1 2 2" ([`Self::pair_of`]).
    #[serde(skip_serializing_if = "stored_default")]
    pub core_pairs: String,
    #[serde(skip_serializing_if = "stored_default")]
    pub cross_section: String,
    /// Length in metres.
    #[serde(skip_serializing_if = "stored_default")]
    pub length: f32,
    /// Part number (bill of materials: length × part).
    #[serde(skip_serializing_if = "stored_default")]
    pub part: String,
    #[serde(skip_serializing_if = "stored_default")]
    pub description: String,
    /// Network / bus cable for this bus system (`None`: ordinary cable).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bus: Option<devdesc::BusKind>,
    /// Outer diameter in mm; 0 = estimated from cores and cross-section.
    #[serde(skip_serializing_if = "is_zero")]
    pub diameter: f32,
    /// Cable property values.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub values: properties::Values,
    /// The medium the line bundles; a cable unless set ([`line::LineMedia`]).
    #[serde(skip_serializing_if = "line::LineMedia::is_cable")]
    pub media: line::LineMedia,
    /// The cores that carry data, by id (roadmap 2.29, [`line::Core`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub core_rows: Vec<line::Core>,
    /// The shields of the cable as rows ([`line::Shield`]); the overall one is what
    /// `shielded` and `shield_ends` of older files were (`Cable::migrate_shield`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shields: Vec<line::Shield>,
    /// Made by the automatic cable generation, whose next run may replace it; off for a cable
    /// made or taken over by hand.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub generated: bool,
    /// Its part is chosen by hand only: the automatic selection leaves it alone.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub manual_part: bool,
    /// Source and target are the other way round than the rules say ([`WireSettings::cable_ends`]).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub exchange_ends: bool,
    /// Fields this version does not know, kept as they were read.
    #[serde(flatten, skip_serializing_if = "extra::Extra::is_empty")]
    pub extra: extra::Extra,
}

impl Cable {
    /// Property of the rated voltage where it is not that of the part.
    pub const RATED_VOLTAGE: &str = "cable.voltage_rating";
    /// Property of a cable whose length is known (measured, given or bought ready-made): no planning writes over it.
    pub const FIXED_LENGTH: &str = "cable.fixed_length";

    /// The own text of a property of the cable ([`crate::properties::own`]).
    pub fn own<'a>(&'a self, prj: &'a Project, key: &str) -> Option<std::borrow::Cow<'a, str>> {
        crate::properties::own(prj, self.id, &self.values, key)
    }

    /// Whether its length is marked as known ([`Cable::FIXED_LENGTH`]).
    pub fn length_known(&self, prj: &Project) -> bool {
        self.own(prj, Cable::FIXED_LENGTH).is_some_and(|v| v == "true")
    }

    pub fn core_list(&self) -> Vec<String> {
        self.cores.split_whitespace().map(String::from).collect()
    }

    /// Whether `self` and `other` hold the same values, a length or diameter that is not a number too (`==` never
    /// finds such a cable equal to itself).
    pub fn same(&self, other: &Cable) -> bool {
        self == other || {
            let bare = |c: &Cable| Cable { length: 0.0, diameter: 0.0, ..c.clone() };
            self.length.to_bits() == other.length.to_bits() && self.diameter.to_bits() == other.diameter.to_bits() && bare(self) == bare(other)
        }
    }

    /// [`Cable::same`] for two lists of cables.
    pub fn same_list(a: &[Cable], b: &[Cable]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.same(y))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum NumberScheme {
    /// 1, 2, 3 … in schematic order.
    #[default]
    Sequential,
    /// Page, column and counter: `3.4.1`.
    PageColumn,
    /// Named potentials (L1, +24V …) keep their name, other connections are counted.
    Potential,
    /// After the format of the numbering settings (`{page}.{column}.{n}` …).
    Format,
}

impl NumberScheme {
    pub const ALL: [NumberScheme; 4] = [NumberScheme::Sequential, NumberScheme::PageColumn, NumberScheme::Potential, NumberScheme::Format];

    pub const fn key(self) -> &'static str {
        match self {
            NumberScheme::Sequential => "sequential",
            NumberScheme::PageColumn => "page_column",
            NumberScheme::Potential => "potential",
            NumberScheme::Format => "format",
        }
    }

    pub const KEYS: [&'static str; Self::ALL.len()] = openecraft_base::enum_keys!(Self);

    pub fn title(self) -> &'static str {
        match self {
            NumberScheme::Sequential => tr("Sequential (1, 2, 3 …)"),
            NumberScheme::PageColumn => tr("Page / column (3.4.1)"),
            NumberScheme::Potential => tr("Potential name (L1, +24V, otherwise counted)"),
            NumberScheme::Format => tr("Format (placeholders)"),
        }
    }
}

/// What gets a wire number of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum NumberPer {
    /// One number for all wires of a connection (its potential up to the next
    /// terminal), shared by the wires from device to device.
    #[default]
    Connection,
    /// Every wire between two device connection points its own number (pre-cut
    /// wires): a connection looped from A over B to C gets two.
    Wire,
}

impl NumberPer {
    pub const ALL: [NumberPer; 2] = [NumberPer::Connection, NumberPer::Wire];

    pub const fn key(self) -> &'static str {
        match self {
            NumberPer::Connection => "connection",
            NumberPer::Wire => "wire",
        }
    }

    pub const KEYS: [&'static str; Self::ALL.len()] = openecraft_base::enum_keys!(Self);

    pub fn title(self) -> &'static str {
        match self {
            NumberPer::Connection => tr("One number per connection (shared by its wires)"),
            NumberPer::Wire => tr("One number per wire (between two connection points)"),
        }
    }
}

/// Terminal strip data beyond the placed terminals.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct StripData {
    /// Terminal designations in strip order of an older file or clip: turned into the keys of
    /// the terminals on load ([`terminal_order::upgrade`]), so empty in a project read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    /// Terminal key -> jumper (bridge) number of an older file or clip: turned into
    /// [`StripData::links`] on load ([`jumper_links::upgrade`]), so empty in a project read.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub jumpers: BTreeMap<String, u32>,
    /// The jumpers: links between connection points of terminals of the strip; a jumper over n
    /// terminals is a chain of n-1 links (roadmap 2.21 PR 4).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<JumperLink>,
    /// Spare terminals (not in the schematic) at the end of the strip.
    #[serde(skip_serializing_if = "stored_default")]
    pub spares: u32,
    /// End brackets and end plates are not placed automatically.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub manual_accessories: bool,
    /// Terminal designation -> level of a multi-level terminal of an older file or clip (a
    /// terminal on level 2 or higher sat on the block of the terminal before it in strip
    /// order): turned into the levels and blocks of the terminals on load
    /// ([`terminal_blocks::upgrade`]), so empty in a project read.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub levels: BTreeMap<String, u8>,
    /// Jumper number -> kind of jumper (missing = plug-in jumper) of an older file or clip,
    /// which the upgrade puts on the links.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub jumper_kinds: BTreeMap<u32, JumperKind>,
    /// The PE terminals of the strip contact the mounting rail: they are connected with
    /// each other and with the PE terminals of the other such strips of the same board.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pe_rail: bool,
    /// Feed-through terminals for the wire numbers: the connections on both sides of a terminal
    /// of the strip carry one number (`wirenum::units`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub same_number: bool,
    /// The lower side of the terminals is the external one in the reports instead of the upper side.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub external_below: bool,
    /// The strip is one device: its main terminals ([`SymbolInst::area_start`]) begin no areas, and the parts are those of
    /// the strip alone.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_main_terminals: bool,
    /// The reports the strip is left out of.
    #[serde(skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub left_out: std::collections::BTreeSet<StripReport>,
}

/// A report on terminal strips one can be left out of ([`StripData::left_out`], roadmap F08.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StripReport {
    TerminalDiagram,
    TerminalConnections,
    TerminalStripOverview,
    TerminalLineup,
}

impl StripReport {
    pub const ALL: [StripReport; 4] = [StripReport::TerminalDiagram, StripReport::TerminalConnections, StripReport::TerminalStripOverview, StripReport::TerminalLineup];

    /// The built-in report it is; its name is the one of the switch in files and commands.
    pub fn report(self) -> ReportKind {
        match self {
            StripReport::TerminalDiagram => ReportKind::TerminalDiagram,
            StripReport::TerminalConnections => ReportKind::TerminalConnections,
            StripReport::TerminalStripOverview => ReportKind::TerminalStripOverview,
            StripReport::TerminalLineup => ReportKind::TerminalLineup,
        }
    }
}

impl Project {
    /// Whether the report `report` shows the terminal strip `strip`.
    pub fn strip_listed(&self, strip: &str, report: StripReport) -> bool {
        !self.strips.get(strip).is_some_and(|d| d.left_out.contains(&report))
    }
}

/// Rank of designation `label` in the manual order `order` of a strip or a plug: a listed
/// one at place i ranks 2i+1; one not listed ranks right after the listed designation of
/// its kind (the same text before the first digit: `PE`, `A3`; numbers are one kind) that
/// comes last by designation among those before it, so a new terminal or pin takes its
/// place among its neighbours by designation; right before the first listed one of its
/// kind when none of them comes before it, after the whole order when its kind is not
/// listed.
pub fn manual_rank(order: &[String], label: &str) -> usize {
    fn kind(l: &str) -> &str {
        l.find(|c: char| c.is_ascii_digit()).map_or(l, |i| &l[..i])
    }
    if let Some(i) = order.iter().position(|o| o == label) {
        return 2 * i + 1;
    }
    let own = kind(label);
    let same: Vec<(usize, &String)> = order.iter().enumerate().filter(|(_, o)| kind(o) == own).collect();
    let Some(&(first, _)) = same.first() else { return 2 * order.len() };
    same.into_iter().filter(|(_, o)| natural_cmp(o, label).is_lt()).max_by(|a, b| natural_cmp(a.1, b.1)).map_or(2 * first, |(j, _)| 2 * j + 2)
}

/// Sorts `items` in the manual order `order`: by the [`manual_rank`] of their designation,
/// worked out once per item, then by `then`.
pub fn sort_manually<T>(items: &mut Vec<T>, order: &[String], label: impl Fn(&T) -> &str, then: impl Fn(&T, &T) -> std::cmp::Ordering) {
    let mut ranked: Vec<(usize, T)> = items.drain(..).map(|t| (manual_rank(order, label(&t)), t)).collect();
    ranked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| then(&a.1, &b.1)));
    items.extend(ranked.into_iter().map(|(_, t)| t));
}

/// Moves item `i` of `v` before item `before` (`None`: to the end), both indexes before the
/// move; whether the order changed.
pub fn move_in_list<T>(v: &mut Vec<T>, i: usize, before: Option<usize>) -> bool {
    let at = before.unwrap_or(v.len());
    if i >= v.len() || at == i || at == i + 1 {
        return false;
    }
    let item = v.remove(i);
    v.insert(if at > i { at - 1 } else { at }, item);
    true
}

/// Moves the item `item` names before the one `before` names (`None`: to the end), as
/// [`move_in_list`]; `position` finds an item or says why it is missing. Whether the
/// order changed.
pub fn move_before_by<T, Q, E>(v: &mut Vec<T>, item: Q, before: Option<Q>, position: impl Fn(&[T], Q) -> Result<usize, E>) -> Result<bool, E> {
    let i = position(v, item)?;
    let at = before.map(|b| position(v, b)).transpose()?;
    Ok(move_in_list(v, i, at))
}

/// Where the up and down buttons move item `i` of `items`: the item and the one to put it
/// before (`None`: the end); `None` when it cannot move that way.
pub fn list_step<T: Clone>(items: &[T], i: usize, up: bool) -> Option<(T, Option<T>)> {
    let item = items.get(i)?.clone();
    if up {
        Some((item, Some(items.get(i.checked_sub(1)?)?.clone())))
    } else {
        items.get(i + 1)?;
        Some((item, items.get(i + 2).cloned()))
    }
}

/// How the terminals of a jumper are bridged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum JumperKind {
    /// Plug-in (centre) jumper, cut to length (tech data `Jumper: …` of the terminal part).
    #[default]
    PlugIn,
    /// Saddle (screw) jumper (tech data `Saddle jumper: …`).
    Saddle,
    /// Wire jumper: a wire from terminal to terminal, any level, no jumper part.
    Wire,
    /// Busbar the terminals sit on (N or PE busbar of a distribution board): one level,
    /// PE terminals too, no jumper part. An interrupted busbar is two of them.
    Busbar,
}

impl JumperKind {
    pub const ALL: [JumperKind; 4] = [JumperKind::PlugIn, JumperKind::Saddle, JumperKind::Wire, JumperKind::Busbar];

    /// The name of the kind in the current language.
    pub fn title(self) -> &'static str {
        match self {
            JumperKind::PlugIn => tr("Plug-in jumper"),
            JumperKind::Saddle => tr("Saddle jumper"),
            JumperKind::Wire => tr("Wire jumper"),
            JumperKind::Busbar => tr("Busbar bridge"),
        }
    }

    /// The jumper kind of a PE terminal on the mounting rail in the terminal diagram: a
    /// code like [`JumperKind::code`], not translated.
    pub const RAIL: &'static str = "rail";

    /// Name in commands, files and the hidden columns of reports (not translated).
    pub const fn code(self) -> &'static str {
        match self {
            JumperKind::PlugIn => "plug_in",
            JumperKind::Saddle => "saddle",
            JumperKind::Wire => "wire",
            JumperKind::Busbar => "busbar",
        }
    }

    /// Alias of [`JumperKind::code`] for [`openecraft_base::enum_keys!`].
    pub const fn key(self) -> &'static str {
        self.code()
    }

    /// All jumper kind codes in [`JumperKind::ALL`] order, for parameter metadata.
    pub const KEYS: [&'static str; Self::ALL.len()] = openecraft_base::enum_keys!(Self);

    pub fn from_code(code: &str) -> Option<JumperKind> {
        JumperKind::ALL.into_iter().find(|k| k.code().eq_ignore_ascii_case(code.trim()))
    }
}

/// PLC card (I/O module) data.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PlcCard {
    /// First byte of the card's inputs / outputs (I<start>.0, Q<start>.0).
    #[serde(skip_serializing_if = "stored_default")]
    pub start_byte: u32,
    /// First byte of the outputs when it differs from the inputs' (mixed modules).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_byte: Option<u32>,
    /// Hidden ID of the rack of its station the card is plugged into (0: none; roadmap 2.30 PR 3).
    #[serde(rename = "rack_id", skip_serializing_if = "is_zero")]
    pub rack: u64,
    /// The rack by its number, as older files, clips and cards without station hold it: put on
    /// the rack of that number of the card's station by [`Project::settle_racks`].
    #[serde(rename = "rack", skip_serializing_if = "String::is_empty")]
    pub rack_number: String,
    #[serde(skip_serializing_if = "stored_default")]
    pub slot: String,
    #[serde(skip_serializing_if = "stored_default")]
    pub description: String,
    /// Hidden ID of the station of the hardware configuration the card is plugged into (0: none).
    #[serde(rename = "station_id", skip_serializing_if = "is_zero")]
    pub station: u64,
    /// The station by name, as older files, clips and macros hold it: resolved to `station`
    /// where a station has that name, otherwise kept and reported.
    #[serde(rename = "station", skip_serializing_if = "String::is_empty")]
    pub station_name: String,
    /// Device description (overrides the one from the parts).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub device: String,
    /// The address areas of the card (roadmap 2.30 PR 4); empty: derived from the start bytes and
    /// the description (`plc_hw::modules`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub areas: Vec<plc_hw::AddressArea>,
    /// The card holds the CPU of its station (F10.1, E-10-109).
    #[serde(skip_serializing_if = "is_zero")]
    pub cpu: bool,
    /// The CPU identifier of a CPU card, without a period (E-10-175).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cpu_name: String,
    /// Bus coupler of a remote station; with `cpu` it makes the card a head station (E-10-007).
    #[serde(skip_serializing_if = "is_zero")]
    pub bus_coupler: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub power_supply: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub bus_distributor: bool,
    /// Placed on or integrated in the head station of its rack, not beside it.
    #[serde(skip_serializing_if = "is_zero")]
    pub on_head: bool,
    /// Key of the card in the manual order of its rack (`sort_key`); empty: after the keyed ones, by slot.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sort_key: String,
    /// Integrated modules with address ranges of their own (E-10-034), at most [`plc_hw::MAX_SUBDEVICES`].
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub subdevices: Vec<plc_hw::Subdevice>,
    /// Points of the card kept without a placed symbol (F10.2), by designation.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<plc_hw::CardPoint>,
    /// The free symbolic addresses of the card (F10.6, E-10-040).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub free_addresses: Vec<plc_hw::FreeAddress>,
}

impl PlcCard {
    /// A head station: a card with the CPU or the bus coupler of its station (E-10-109).
    pub fn is_head(&self) -> bool {
        self.cpu || self.bus_coupler
    }

    /// First byte of the inputs (`input`) or outputs.
    pub fn start(&self, input: bool) -> u32 {
        if input { self.start_byte } else { self.output_byte.unwrap_or(self.start_byte) }
    }

    /// First byte of the inputs or outputs of subdevice `index` (E-10-157): its own, else the card's.
    pub fn sub_start(&self, index: u8, input: bool) -> u32 {
        let own = self.subdevices.iter().find(|s| s.index == index).and_then(|s| if input { s.input_start } else { s.output_start });
        own.unwrap_or_else(|| self.start(input))
    }

    /// Moves the stored areas by as many bytes as the start bytes moved from those of `old`.
    pub fn follow_starts(&mut self, old: &PlcCard) {
        for input in [true, false] {
            let delta = i64::from(self.start(input)) - i64::from(old.start(input));
            for a in self.areas.iter_mut().filter(|a| a.input() == input) {
                a.start = (i64::from(a.start) + delta).clamp(0, u32::MAX.into()) as u32;
            }
        }
    }

    /// Sets the areas and the start bytes to their first input and output area.
    pub fn set_areas(&mut self, areas: Vec<plc_hw::AddressArea>) {
        let first = |input: bool| areas.iter().filter(|a| a.input() == input).map(|a| a.start).min();
        match (first(true), first(false)) {
            (Some(i), o) => (self.start_byte, self.output_byte) = (i, o.filter(|o| *o != i)),
            (None, Some(o)) => (self.start_byte, self.output_byte) = (o, None),
            (None, None) => {}
        }
        self.areas = areas;
    }
}

/// When a cross reference shows the structure of the page it points to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum XrefStructure {
    /// Only if it differs from the page the reference is on.
    #[default]
    Different,
    Always,
    Never,
}

/// How a cross reference names the page it points to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum XrefPage {
    /// The full page name (`/1.4.19.4`).
    #[default]
    Full,
    /// Only the number within the section if the target is in the section of the
    /// page the reference is on (`/19.4`), else the full name.
    LocalInSection,
}

/// Which counterparts an interruption point refers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum InterruptionMode {
    /// Every other point of the same name.
    #[default]
    All,
    /// The first point (in schematic order) is the source: it refers to all others,
    /// the others to it.
    Star,
    /// In schematic order, the 1st and 2nd, 3rd and 4th … refer to each other.
    Pairs,
    /// From page to page: an outgoing point (arrow to the right or down, or the property
    /// `function.interruption_direction` `Outgoing`) refers to the incoming points of the
    /// next page with the name, an incoming point to the outgoing points of the previous
    /// one (`+24V` running over many pages).
    Chain,
}

impl InterruptionMode {
    pub const ALL: [InterruptionMode; 4] = [InterruptionMode::All, InterruptionMode::Star, InterruptionMode::Pairs, InterruptionMode::Chain];

    /// Name in the command line and MCP.
    pub const fn code(self) -> &'static str {
        match self {
            InterruptionMode::All => "all",
            InterruptionMode::Star => "star",
            InterruptionMode::Pairs => "pairs",
            InterruptionMode::Chain => "chain",
        }
    }

    pub fn from_code(code: &str) -> Option<InterruptionMode> {
        Self::ALL.into_iter().find(|m| m.code().eq_ignore_ascii_case(code.trim()))
    }
}

/// How cross references are shown: `/3.4`, `/3.4.B`, `=A1/3.4` …
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CrossRefs {
    /// In front of the page name (default `/`).
    pub prefix: String,
    /// Between page and column (default `.`).
    pub separator: String,
    /// The row follows the column (`/3.4.B`, or `/3.4B` with an empty `row_separator`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub row: bool,
    /// Between column and row when [`Self::row`] is set; `None` reuses [`Self::separator`] (`/3.4.B`),
    /// `Some("")` joins them directly (`/3.4B`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_separator: Option<String>,
    #[serde(skip_serializing_if = "is_zero")]
    pub structure: XrefStructure,
    #[serde(skip_serializing_if = "is_zero")]
    pub page: XrefPage,
    #[serde(skip_serializing_if = "is_zero")]
    pub interruptions: InterruptionMode,
    /// Text of the cross references of interruption points, with placeholders
    /// (`{ref}`, `{device}:{pin}`, see [`crate::references::interruption_texts`]);
    /// a point may have its own ([`crate::references::TEXT_PROPERTY`]).
    #[serde(skip_serializing_if = "is_default_interruption_text")]
    pub interruption_text: String,
    /// The same of the points on fluid lines (roadmap F17.10); empty: as the other points.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub fluid_interruption_text: String,
    /// How many references of an interruption point stand side by side before the next row (F07.3); 0: all in one line,
    /// 1: one below the other.
    #[serde(skip_serializing_if = "is_zero")]
    pub interruption_columns: u32,
    /// How many references of an interruption point are drawn (F07.3), the others as their number; 0: all.
    #[serde(skip_serializing_if = "is_zero")]
    pub interruption_limit: u32,
    /// Coils draw no contact image.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_contact_image: bool,
    /// Main functions without a contact image of their own (motor protection switches,
    /// circuit breakers …) draw one too, listing their auxiliary contacts.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub contact_image_devices: bool,
    /// Where contact images are drawn unless a symbol has its own place.
    #[serde(skip_serializing_if = "is_zero")]
    pub contact_image_place: ContactImagePlace,
    /// How contact images are drawn: rows of contacts or a cross of references.
    #[serde(skip_serializing_if = "is_zero")]
    pub contact_image_form: ContactImageForm,
    /// A function lists only the first cross reference to the functions of each
    /// representation type (the first main function, device box), not all.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub first_only: bool,
    /// Further settings of how a reference is written (roadmap F07.4).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub format: ReferenceFormat,
    /// The pairs of representation types (their keys, from and to) between which functions show no
    /// cross references (roadmap F07.1); empty: all that count for cross references do.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unreferred: Vec<(String, String)>,
}

impl Default for CrossRefs {
    fn default() -> Self {
        CrossRefs {
            prefix: "/".into(),
            separator: ".".into(),
            row: false,
            row_separator: None,
            structure: XrefStructure::Different,
            page: XrefPage::Full,
            interruptions: InterruptionMode::All,
            interruption_text: DEFAULT_INTERRUPTION_TEXT.into(),
            fluid_interruption_text: String::new(),
            interruption_columns: 0,
            interruption_limit: 0,
            hide_contact_image: false,
            contact_image_devices: false,
            contact_image_place: ContactImagePlace::Symbol,
            contact_image_form: ContactImageForm::Mirror,
            first_only: false,
            format: ReferenceFormat::default(),
            unreferred: Vec::new(),
        }
    }
}

/// Where the contact image of a coil or another main function is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ContactImagePlace {
    /// Below the symbol, right of its connection points.
    #[default]
    Symbol,
    /// At the bottom of the page, above the title block, in the column of the symbol.
    PageBottom,
}

impl ContactImagePlace {
    pub const ALL: [ContactImagePlace; 2] = [ContactImagePlace::Symbol, ContactImagePlace::PageBottom];

    /// Name in the command line and MCP.
    pub const fn code(self) -> &'static str {
        match self {
            ContactImagePlace::Symbol => "symbol",
            ContactImagePlace::PageBottom => "bottom",
        }
    }

    pub const fn key(self) -> &'static str {
        self.code()
    }

    pub const KEYS: [&'static str; Self::ALL.len()] = openecraft_base::enum_keys!(Self);

    pub fn from_code(code: &str) -> Option<ContactImagePlace> {
        Self::ALL.into_iter().find(|p| p.code().eq_ignore_ascii_case(code.trim()))
    }
}

/// How the contact image of a coil or another main function is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ContactImageForm {
    /// A row per contact: a small contact symbol with its connection point designations
    /// and its cross reference.
    #[default]
    Mirror,
    /// A cross: the cross references below a normally open and a normally closed contact
    /// (and the main contacts, if there are any), without connection points.
    Cross,
}

impl ContactImageForm {
    pub const ALL: [ContactImageForm; 2] = [ContactImageForm::Mirror, ContactImageForm::Cross];

    /// Name in the command line and MCP.
    pub const fn code(self) -> &'static str {
        match self {
            ContactImageForm::Mirror => "mirror",
            ContactImageForm::Cross => "cross",
        }
    }

    pub const fn key(self) -> &'static str {
        self.code()
    }

    pub const KEYS: [&'static str; Self::ALL.len()] = openecraft_base::enum_keys!(Self);

    pub fn from_code(code: &str) -> Option<ContactImageForm> {
        Self::ALL.into_iter().find(|f| f.code().eq_ignore_ascii_case(code.trim()))
    }
}

/// The cross reference text of interruption points unless the project sets another.
pub const DEFAULT_INTERRUPTION_TEXT: &str = "{ref}";

/// The text of interruption points on fluid lines as ISO 1219-2 marks interrupted lines: the name, then the letter of the
/// medium with the page of the counterpart and its row and column there (`001-P4-B/2`).
pub const ISO_1219_INTERRUPTION_TEXT: &str = "{label}-{medium}{page}-{row}/{column}";

fn is_default_interruption_text(text: &String) -> bool {
    text == DEFAULT_INTERRUPTION_TEXT
}

impl CrossRefs {
    pub fn is_default(&self) -> bool {
        *self == CrossRefs::default()
    }

    /// Separator placed between column and row when [`Self::row`] is set: [`Self::row_separator`]
    /// if chosen, else [`Self::separator`].
    pub fn effective_row_separator(&self) -> &str {
        self.row_separator.as_deref().unwrap_or(&self.separator)
    }
}

/// How a wire passes over another one it does not connect to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum JumpStyle {
    /// Plain crossing: only the dots tell connections.
    #[default]
    None,
    /// A semicircle over the other wire.
    Arc,
    /// A square bridge over the other wire.
    Bridge,
    /// The wire is broken off on both sides of the other wire.
    Gap,
}

/// Which wire of a crossing jumps over the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum JumpWire {
    #[default]
    Vertical,
    Horizontal,
}

/// Mark of a T-connection of wires (three wires meeting; four or more always get a
/// dot, so that they differ from a crossing).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TeeStyle {
    #[default]
    Dot,
    LargeDot,
    /// A plain T without a mark.
    None,
}

/// How wires cross and connect on the pages, and whether moving rearranges them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct WireSettings {
    #[serde(skip_serializing_if = "is_zero")]
    pub jump: JumpStyle,
    #[serde(skip_serializing_if = "is_zero")]
    pub jump_wire: JumpWire,
    #[serde(skip_serializing_if = "is_zero")]
    pub tee: TeeStyle,
    /// A moved item's connections are routed anew (shortest way with the fewest bends
    /// and crossings) instead of stretching the wires.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub reroute: bool,
    /// Moving a device leaves its lines where they are and lists a warning per line
    /// to review ([`crate::checks`]) instead of reconnecting them with corners.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub warn_moved: bool,
    /// Which end of a connection is its source where neither an exchange, a preset on a
    /// connection point nor the drawing (directed T-junctions, drawn wire targets, cable
    /// sources) decides: the drawing overrides it (`netlist::ends`).
    #[serde(skip_serializing_if = "is_zero")]
    pub source_by: SourceBy,
    /// The unit the lengths of cables are entered and reported in; they are stored in metres.
    #[serde(skip_serializing_if = "is_zero")]
    pub cable_length_unit: CableLengthUnit,
    /// The colour the cores of cables are drawn in while wires are drawn in their colour ([`Project::wire_colors`]).
    #[serde(skip_serializing_if = "is_zero")]
    pub core_colors: CoreColors,
    /// The preselection list of the automatic cable selection.
    #[serde(skip_serializing_if = "cable_selection::CableSelection::is_default")]
    pub cables: cable_selection::CableSelection,
    /// Which end of a cable is its source: the first rule that tells its ends apart decides,
    /// without one the source of its first connection.
    #[serde(skip_serializing_if = "cable_ends::EndRules::is_empty")]
    pub cable_ends: cable_ends::EndRules,
    /// The part whose cores the wires crossed by a definition line drawn by hand get (empty: numbered cores).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub standard_cable: String,
    /// How nets without drawn targets are wired when the software works out their order: the first rule for a net counts.
    #[serde(skip_serializing_if = "wiring_rules::WiringRules::is_empty")]
    pub wiring_rules: wiring_rules::WiringRules,
}

/// How the source of a connection is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SourceBy {
    /// The end placed first (page, then left to right, top to bottom), as the
    /// connections are chained.
    #[default]
    Placement,
    /// The end whose device tag (with its structure identifiers) comes first.
    TagOrder,
}

/// The unit the lengths of cables are shown in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CableLengthUnit {
    #[default]
    Metre,
    Foot,
}

impl CableLengthUnit {
    const METRES_PER_FOOT: f64 = 0.3048;

    /// A length in metres in this unit; feet to a thousandth, so that a length entered in feet is shown as it was typed.
    pub fn from_metres(self, metres: f32) -> f32 {
        match self {
            CableLengthUnit::Metre => metres,
            CableLengthUnit::Foot => ((f64::from(metres) / Self::METRES_PER_FOOT * 1000.0).round() / 1000.0) as f32,
        }
    }

    pub fn to_metres(self, length: f32) -> f32 {
        match self {
            CableLengthUnit::Metre => length,
            CableLengthUnit::Foot => (f64::from(length) * Self::METRES_PER_FOOT) as f32,
        }
    }

    /// The length of a cable as its reports show it: metres as entered, feet to a tenth; empty without one.
    pub fn text(self, metres: f32) -> String {
        match self {
            _ if metres.is_nan() || metres <= 0.0 => String::new(),
            CableLengthUnit::Metre => metres.to_string(),
            CableLengthUnit::Foot => ((self.from_metres(metres) * 10.0).round() / 10.0).to_string(),
        }
    }
}

/// The colour the lines of cable cores are drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CoreColors {
    /// That of the core.
    #[default]
    Cable,
    /// That of the connection, as at a wire of no cable: by its potential.
    Potential,
}

/// The end of a connection a connection point presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectionEnd {
    Source,
    Target,
}

impl WireSettings {
    pub fn is_default(&self) -> bool {
        *self == WireSettings::default()
    }
}

/// Keys of the wire settings (command line, MCP).
macro_rules! keyed {
    ($t:ident { $($v:ident => $k:literal),* $(,)? }) => {
        impl $t {
            pub const ALL: &'static [$t] = &[$($t::$v),*];

            pub fn key(self) -> &'static str {
                match self { $($t::$v => $k),* }
            }

            pub fn from_key(key: &str) -> Option<$t> {
                $t::ALL.iter().copied().find(|v| v.key() == key.trim().to_ascii_lowercase())
            }
        }
    };
}

keyed!(JumpStyle { None => "none", Arc => "arc", Bridge => "bridge", Gap => "gap" });
keyed!(JumpWire { Vertical => "vertical", Horizontal => "horizontal" });
keyed!(TeeStyle { Dot => "dot", LargeDot => "large_dot", None => "none" });
keyed!(CoreColors { Cable => "cable", Potential => "potential" });
keyed!(SourceBy { Placement => "placement", TagOrder => "tag_order" });
keyed!(CableLengthUnit { Metre => "m", Foot => "ft" });
keyed!(ConnectionEnd { Source => "source", Target => "target" });

/// Settings of the automatic wire numbering.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WireNumbering {
    pub scheme: NumberScheme,
    /// Number every connection or every wire of it.
    #[serde(skip_serializing_if = "is_zero")]
    pub per: NumberPer,
    /// Put in front of counted numbers, e.g. "W".
    pub prefix: String,
    pub start: u32,
    /// Format of the scheme `Format`: `{n}` counter (counted per value of the rest of
    /// the format), `{page}`, `{column}`, `{row}`, `{potential}` (name of a named
    /// potential), `{kind}` (L, N, PE … of its definition), `{color}`,
    /// `{cross_section}`. Without `{n}`, connections with the same text share it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub format: String,
    /// Minimum digits of the counter (leading zeros).
    #[serde(skip_serializing_if = "is_zero")]
    pub digits: u8,
    /// Counting step.
    #[serde(skip_serializing_if = "is_one", default = "one")]
    pub step: u32,
    /// The connections that get a number; the others lose an automatic one.
    #[serde(flatten)]
    pub filter: designation_schemes::ConnectionFilter,
    /// Groups in their order: the first that takes a connection numbers it, its own way. Those no group takes are numbered by
    /// the settings above.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<designation_schemes::NumberGroup>,
    /// The pages do not show the numbers; labels placed on a wire still do.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

fn one() -> u32 {
    1
}

fn is_one(v: &u32) -> bool {
    *v == 1
}

impl Default for WireNumbering {
    fn default() -> Self {
        WireNumbering { scheme: NumberScheme::Sequential, per: NumberPer::Connection, prefix: String::new(), start: 1, format: String::new(), digits: 0, step: 1, filter: Default::default(), groups: Vec::new(), hidden: false }
    }
}

/// Vertical anchor of a text at its position.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum VAnchor {
    #[default]
    Top,
    Middle,
    Bottom,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextItem {
    pub id: u64,
    #[serde(skip_serializing_if = "stored_default")]
    pub pos: P,
    /// Placeholders such as `{page}` or `{prop:Name}` are filled in when the text is
    /// drawn (special texts, see `forms::fill`).
    #[serde(skip_serializing_if = "stored_default")]
    pub text: String,
    #[serde(skip_serializing_if = "is_text_size")]
    pub size: f32,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub layer: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    /// Rotation in degrees, counter-clockwise (90: reads from bottom to top).
    #[serde(skip_serializing_if = "is_zero")]
    pub angle: f32,
    /// Horizontal alignment of the lines at `pos`.
    #[serde(skip_serializing_if = "is_left", default = "default_anchor")]
    pub align: crate::symbols::Anchor,
    /// Which line `pos` is on: the first, the middle of the block or the last.
    #[serde(skip_serializing_if = "is_zero")]
    pub valign: VAnchor,
    /// Lines are wrapped at this width in mm; 0 = no wrapping.
    #[serde(skip_serializing_if = "is_zero")]
    pub width: f32,
    /// Width of the letters to their usual width (0.8: narrow lettering); see
    /// [`TextItem::factor`].
    #[serde(skip_serializing_if = "is_unit", default = "unit")]
    pub width_factor: f32,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub underline: bool,
    /// Border around the text.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub frame: bool,
    /// Opaque background in the paper colour (covers what is behind the text).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub background: bool,
    /// Hyperlink (URL) opened from the text.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub link: String,
    /// Path function text: the function text of the functions in its column that
    /// have none of their own.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub path_function: bool,
    /// Which languages of the project the text shows.
    #[serde(skip_serializing_if = "is_zero")]
    pub languages: PropLanguages,
    /// The text numbers the rungs of a ladder: it is drawn at each of them, `{rung}` in it is the
    /// number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rungs: Option<frame::Rungs>,
    /// Fields this version does not know, kept as they were read.
    #[serde(flatten, skip_serializing_if = "extra::Extra::is_empty")]
    pub extra: extra::Extra,
}

impl Default for TextItem {
    fn default() -> Self {
        TextItem {
            id: 0,
            pos: P::default(),
            text: String::new(),
            size: 3.0,
            layer: String::new(),
            color: None,
            angle: 0.0,
            align: crate::symbols::Anchor::Left,
            valign: VAnchor::Top,
            width: 0.0,
            width_factor: 1.0,
            bold: false,
            italic: false,
            underline: false,
            frame: false,
            background: false,
            link: String::new(),
            path_function: false,
            languages: PropLanguages::Source,
            rungs: None,
            extra: Default::default(),
        }
    }
}

impl TextItem {
    /// The width factor of its letters, 1 when it is not one a text can have (see
    /// [`WIDTH_FACTOR`]).
    pub fn factor(&self) -> f32 {
        width_factor(self.width_factor)
    }
}

/// The width factors a text can have.
pub const WIDTH_FACTOR: std::ops::RangeInclusive<f32> = 0.1..=10.0;

/// The width factor `f` of letters, 1 when it is not one a text can have.
pub fn width_factor(f: f32) -> f32 {
    Some(f).filter(|f| WIDTH_FACTOR.contains(f)).unwrap_or(1.0)
}

fn is_unit(v: &f32) -> bool {
    *v == 1.0
}

thread_local! {
    /// Writing the split files ([`split_form`]): values at their default are left out.
    static SPLIT_FORM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Writing the engineering file of a page ([`graphics_apart`]).
    static GRAPHICS_APART: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `work` with the graphics of a page left out of it (`storage::graphics`): a page is
/// written as its engineering file without a copy.
pub fn graphics_apart<R>(work: impl FnOnce() -> R) -> R {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            GRAPHICS_APART.with(|f| f.set(self.0));
        }
    }
    let _restore = Restore(GRAPHICS_APART.with(|f| f.replace(true)));
    work()
}

fn apart() -> bool {
    GRAPHICS_APART.with(|f| f.get())
}

/// `skip_serializing_if` of the graphics of a page: left out of its engineering file.
fn graphics_left_out<T>(list: &[T]) -> bool {
    apart() || (stored_default(&()) && list.is_empty())
}

fn graphics_without<T>(list: &[T]) -> bool {
    apart() || list.is_empty()
}

fn document_left_out(doc: &Option<document::Document>) -> bool {
    apart() || doc.is_none()
}

/// Runs `work` with the values at their default left out, as the split files write them
/// (plan 3.25). The project file (`.oec`) and the exchange form of plugins and tools
/// keep them; baselines in the split files leave them out too.
pub fn split_form<R>(work: impl FnOnce() -> R) -> R {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            SPLIT_FORM.with(|f| f.set(self.0));
        }
    }
    let _restore = Restore(SPLIT_FORM.with(|f| f.replace(true)));
    work()
}

/// `skip_serializing_if` of a value at its default that every file leaves out.
fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// `skip_serializing_if` of a value at its default that the split files leave out
/// ([`split_form`]).
pub fn stored_default<T: Default + PartialEq>(v: &T) -> bool {
    SPLIT_FORM.with(|f| f.get()) && *v == T::default()
}

/// [`stored_default`] of a scale of 1.
fn is_stored_unit(v: &f32) -> bool {
    stored_default(&()) && *v == 1.0
}

/// [`stored_default`] of the size of a new text ([`TextItem::default`]).
fn is_text_size(v: &f32) -> bool {
    stored_default(&()) && *v == TextItem::default().size
}

/// What a dimension that is not of an angle has as its leg.
fn is_origin(v: &P) -> bool {
    *v == P::default()
}

fn is_filled_arrow(v: &DimEnd) -> bool {
    *v == DimEnd::Filled
}

/// [`stored_default`] of the offset of a new dimension ([`Dimension::default`]).
fn is_dimension_offset(v: &f32) -> bool {
    stored_default(&()) && *v == Dimension::default().offset
}

/// [`stored_default`] of the kind of a page read without one ([`Page::default`]).
fn is_schematic(kind: &PageKind) -> bool {
    stored_default(&()) && *kind == PageKind::Schematic
}

fn unit() -> f32 {
    1.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ShapeKind {
    #[default]
    Line,
    Rect,
    /// Centre `a`, a point of the circle `b`.
    Circle,
    /// Inside the rectangle `a` – `b`.
    Ellipse,
    /// Centre `a`, start point `b`, `sweep` degrees counter-clockwise.
    Arc,
    /// Open line through `pts` (a curve with [`Shape::spline`]).
    Polyline,
    /// Closed area through `pts` (a curve with [`Shape::spline`]).
    Polygon,
    /// A kind of a later version, by its name: read, drawn as the line through `pts`
    /// and written back unchanged, so a save here keeps it.
    Other(&'static str),
}

impl ShapeKind {
    /// The kinds this version knows, by the names they are stored with.
    const KNOWN: [ShapeKind; 7] = [ShapeKind::Line, ShapeKind::Rect, ShapeKind::Circle, ShapeKind::Ellipse, ShapeKind::Arc, ShapeKind::Polyline, ShapeKind::Polygon];

    /// The name the kind is stored with.
    pub fn name(self) -> &'static str {
        match self {
            ShapeKind::Line => "Line",
            ShapeKind::Rect => "Rect",
            ShapeKind::Circle => "Circle",
            ShapeKind::Ellipse => "Ellipse",
            ShapeKind::Arc => "Arc",
            ShapeKind::Polyline => "Polyline",
            ShapeKind::Polygon => "Polygon",
            ShapeKind::Other(name) => name,
        }
    }

    /// The kind stored as `name`; [`ShapeKind::Other`] for a name this version does not
    /// know. Such names are kept for the life of the program, once each.
    pub fn named(name: &str) -> ShapeKind {
        if let Some(k) = Self::KNOWN.into_iter().find(|k| k.name() == name) {
            return k;
        }
        ShapeKind::Other(kept_name(name))
    }
}

/// `name` kept for the life of the program, once each: the names of kinds of a later
/// version ([`ShapeKind::Other`], [`LineEnd::Other`]).
fn kept_name(name: &str) -> &'static str {
    static KEPT: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(n) = kept.iter().find(|n| **n == name) {
        return n;
    }
    let n: &'static str = Box::leak(name.into());
    kept.push(n);
    n
}

impl Serialize for ShapeKind {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for ShapeKind {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let name = std::borrow::Cow::<'de, str>::deserialize(d)?;
        Ok(ShapeKind::named(&name))
    }
}

/// What the start or the end of an open shape (line, arc, polyline, open spline) ends
/// in: nothing or an arrow head (`graphics::arrows`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LineEnd {
    #[default]
    None,
    /// Two strokes from the tip.
    Open,
    /// A triangle drawn as its outline; the line stops at its base.
    Closed,
    /// A filled triangle; the line stops at its base.
    Filled,
    /// An end of a later version, by its name: read, drawn as none and written back
    /// unchanged, so a save here keeps it.
    Other(&'static str),
}

impl LineEnd {
    /// The ends this version knows, by the names they are stored with.
    pub const KNOWN: [LineEnd; 4] = [LineEnd::None, LineEnd::Open, LineEnd::Closed, LineEnd::Filled];

    /// The name the end is stored with and given on the command line.
    pub fn name(self) -> &'static str {
        match self {
            LineEnd::None => "none",
            LineEnd::Open => "open",
            LineEnd::Closed => "closed",
            LineEnd::Filled => "filled",
            LineEnd::Other(name) => name,
        }
    }

    /// The end stored as `name`; [`LineEnd::Other`] for a name this version does not know.
    pub fn named(name: &str) -> LineEnd {
        Self::KNOWN.into_iter().find(|k| k.name() == name).unwrap_or_else(|| LineEnd::Other(kept_name(name)))
    }

    pub fn is_none(&self) -> bool {
        *self == LineEnd::None
    }
}

impl Serialize for LineEnd {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for LineEnd {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let name = std::borrow::Cow::<'de, str>::deserialize(d)?;
        Ok(LineEnd::named(&name))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Shape {
    pub id: u64,
    #[serde(skip_serializing_if = "stored_default")]
    pub kind: ShapeKind,
    #[serde(skip_serializing_if = "stored_default")]
    pub a: P,
    #[serde(skip_serializing_if = "stored_default")]
    pub b: P,
    #[serde(skip_serializing_if = "stored_default")]
    pub dashed: bool,
    /// An entry of the line-type table (`graphics::find_line_type`) that replaces `dashed`
    /// and the line type of the layer; `dashed` then holds whether older versions draw
    /// it dashed. Empty = `dashed`, otherwise the line type of the layer.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub line_type: String,
    /// Length in mm of one pattern of the line type; 0 = the length of the line type.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pattern_length: f32,
    /// Corner points of polylines and polygons.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pts: Vec<P>,
    /// Arc angle in degrees.
    #[serde(skip_serializing_if = "is_zero")]
    pub sweep: f32,
    /// Arcs: closed by the two radii into a sector (pie of a circle). Stored beside
    /// the kind `Arc`: versions before this field show a sector as its arc and turn it
    /// into an arc for good when they save.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pie: bool,
    /// Polylines and polygons: the smooth curve through `pts` ([`crate::geom::catmull_rom`])
    /// instead of straight lines, a spline. Stored beside the kind `Polyline` or
    /// `Polygon`: versions before this field show a spline as the straight lines through
    /// its points.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spline: bool,
    /// Open shapes: the arrow head at the first point of the outline (the start of a
    /// line, an arc or a polyline); closed shapes draw none.
    #[serde(default, skip_serializing_if = "LineEnd::is_none")]
    pub start_arrow: LineEnd,
    /// Open shapes: the arrow head at the last point of the outline.
    #[serde(default, skip_serializing_if = "LineEnd::is_none")]
    pub end_arrow: LineEnd,
    /// Rectangles and ellipses: turned about the middle of `a` – `b` by this many
    /// degrees, counter-clockwise. Other shapes turn their points.
    #[serde(skip_serializing_if = "is_zero")]
    pub angle: f32,
    /// Line width in mm; 0 = the normal symbol line.
    #[serde(skip_serializing_if = "is_zero")]
    pub width: f32,
    /// Colour of the line, and of the fill without one of its own; none = the normal line colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    /// Closed shapes are filled.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub fill: bool,
    /// The colour of the fill; none: that of the line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_color: Option<[u8; 3]>,
    /// Only the fill is drawn. A shape without a fill keeps its outline.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_stroke: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub layer: String,
    /// Fields this version does not know, kept as they were read ([`extra::Extra`]).
    #[serde(flatten, skip_serializing_if = "extra::Extra::is_empty")]
    pub extra: extra::Extra,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DimKind {
    /// Parallel to the measured points.
    #[default]
    Aligned,
    Horizontal,
    Vertical,
    /// The radius of a circle: `a` is its centre, `b` the point on it the line goes to.
    Radius,
    /// The diameter of a circle: `a` is its centre, `b` a point on it.
    Diameter,
    /// The angle at `a` between the legs to `b` and along [`Dimension::leg`].
    Angle,
}

impl DimKind {
    pub const ALL: [DimKind; 6] = [Self::Aligned, Self::Horizontal, Self::Vertical, Self::Radius, Self::Diameter, Self::Angle];

    pub fn key(self) -> &'static str {
        match self {
            DimKind::Aligned => "aligned",
            DimKind::Horizontal => "horizontal",
            DimKind::Vertical => "vertical",
            DimKind::Radius => "radius",
            DimKind::Diameter => "diameter",
            DimKind::Angle => "angle",
        }
    }

    /// Whether it measures a distance between two points.
    pub fn is_linear(self) -> bool {
        matches!(self, DimKind::Aligned | DimKind::Horizontal | DimKind::Vertical)
    }
}

/// A dimension between the points `a` and `b`, or of a circle or an angle ([`DimKind`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dimension {
    pub id: u64,
    #[serde(skip_serializing_if = "stored_default")]
    pub kind: DimKind,
    #[serde(skip_serializing_if = "stored_default")]
    pub a: P,
    #[serde(skip_serializing_if = "stored_default")]
    pub b: P,
    /// Distance of the dimension line from the measured points (along the normal
    /// of the measuring direction). Of a radius or a diameter: how far the line goes on
    /// outside the circle, negative with the text inside. Of an angle: the radius of its
    /// arc, negative for the angle above 180 degrees round the other side.
    #[serde(skip_serializing_if = "is_dimension_offset")]
    pub offset: f32,
    /// From the corner `a` of an angle to a point on its second leg.
    #[serde(skip_serializing_if = "is_origin")]
    pub leg: P,
    /// Shown instead of the measured value when not empty.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// Before and after the measured value, e.g. `4 x `.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub prefix: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub suffix: String,
    /// What its line ends with.
    #[serde(skip_serializing_if = "is_filled_arrow")]
    pub end: DimEnd,
    /// Real length per millimetre on the page (drawing scale).
    #[serde(skip_serializing_if = "is_stored_unit")]
    pub scale: f32,
    #[serde(skip_serializing_if = "stored_default")]
    pub decimals: u8,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub unit: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub layer: String,
}

impl Default for Dimension {
    fn default() -> Self {
        Dimension {
            id: 0,
            kind: DimKind::Aligned,
            a: P::default(),
            b: P::default(),
            offset: 8.0,
            leg: P::default(),
            text: String::new(),
            prefix: String::new(),
            suffix: String::new(),
            end: DimEnd::Filled,
            scale: 1.0,
            decimals: 0,
            unit: String::new(),
            layer: String::new(),
        }
    }
}

/// A bitmap (PNG, JPEG) shown in the rectangle `a` – `b`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ImageItem {
    pub id: u64,
    #[serde(skip_serializing_if = "stored_default")]
    pub a: P,
    #[serde(skip_serializing_if = "stored_default")]
    pub b: P,
    #[serde(skip_serializing_if = "stored_default")]
    pub file: document::Document,
    /// Pixel size of the bitmap (keeps the aspect ratio when resized).
    #[serde(skip_serializing_if = "stored_default")]
    pub px: [u32; 2],
    #[serde(skip_serializing_if = "String::is_empty")]
    pub layer: String,
    /// Turned about the middle of `a` – `b` by this many degrees, counter-clockwise.
    #[serde(skip_serializing_if = "is_zero")]
    pub angle: f32,
}

/// The connections a definition point applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PointTargets {
    /// The connection of its line.
    #[default]
    This,
    /// Every connection of the bundle its line belongs to (not acted on yet).
    Bundle,
}

/// Connection definition point on a wire. It is bound to its line (`line`, `t`); `pos`
/// is kept beside them, so that a build that does not know the binding draws the point
/// and the next open binds it again by its place ([`Page::bind_points`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, remote = "Self")]
pub struct ConnDef {
    pub id: u64,
    #[serde(skip_serializing_if = "stored_default")]
    pub pos: P,
    /// The wire it sits on, 0 when it is on none (or names a pre-planned connection, `from` / `to`).
    #[serde(skip_serializing_if = "is_zero")]
    pub line: u64,
    /// Where on `line`: the share of its drawn length from its end `a`, 0 to 1.
    #[serde(skip_serializing_if = "is_zero")]
    pub t: f32,
    #[serde(skip_serializing_if = "is_zero")]
    pub targets: PointTargets,
    /// The source end of the connection of a point on no line (pre-planned, `line` 0,
    /// [`ConnDef::planned`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<connection::PinKey>,
    /// The target end of that connection.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<connection::PinKey>,
    /// How the net it sits on is wired: its connection points in the order they are joined, instead of the order of the
    /// drawing (roadmap F06.13). Those left out follow in the usual order; empty: this point says nothing.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<connection::PinKey>,
    /// With `order`: every other connection point is joined to the first one, not one to the next.
    #[serde(skip_serializing_if = "is_zero")]
    pub star: bool,
    /// With `order`: the software worked it out ([`wiring_rules`]) and may do so again; one set by hand it leaves alone.
    #[serde(skip_serializing_if = "is_zero")]
    pub worked_out: bool,
    /// It gives the number of its connection only and holds no other value ([`ConnDef::keep_number_only`]).
    #[serde(skip_serializing_if = "is_zero")]
    pub number_only: bool,
    /// The number is set by hand: automatic numbering keeps it.
    #[serde(skip_serializing_if = "is_zero")]
    pub fixed: bool,
    /// Placed for the number of its connection (numbering, a number typed for the
    /// connection), not by hand: drawn only as the number of its wire, never selected,
    /// and it goes with its wire ([`ConnDef::fixes_number`]).
    #[serde(skip_serializing_if = "is_zero")]
    pub hidden: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub number: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub color: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cross_section: String,
    /// Connection class the wires of the connection take.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub class: String,
    /// Wire type (conductor construction) the wires of the connection take, e.g. `H07V-K`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub wire_type: String,
    /// Part number of the wire.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub part: String,
    /// Length of the connection set by hand in metres (0: not set).
    #[serde(skip_serializing_if = "is_zero")]
    pub length: f32,
    /// Layer whose colour, line type and line weight the connection is drawn with.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub layer: String,
    /// Pair index of the cable cores the connection may be on ([`Cable::pair_of`]); empty: any.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pair: String,
    /// Cable and core of the wire it sits on.
    #[serde(skip_serializing_if = "String::is_empty", serialize_with = "device_ref::pair::first", deserialize_with = "device_ref::pair::read_first")]
    pub cable: String,
    /// The cable of `cable` by id, in memory only (set the text with [`ConnDef::set_cable`]).
    #[serde(skip)]
    pub cable_ref: device_ref::CableRef,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub core: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The grouping property of the connection: a group of the wire numbering can take those with one value of it
    /// ([`designation_schemes::GroupBy::Property`]).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub group: String,
}

device_ref::ref_pairs!(ConnDef, |w| [device_ref::pair::cable(w.cable_ref, &w.cable), 0], |w, [id, _]| if id != 0 {
    w.cable_ref = device_ref::CableRef(id);
});

/// Direction the stem of a directed T-junction points to (the bar lies across it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Default)]
pub enum TeeDir {
    Left,
    Right,
    Up,
    #[default]
    Down,
}

impl TeeDir {
    pub const ALL: [TeeDir; 4] = [TeeDir::Left, TeeDir::Right, TeeDir::Up, TeeDir::Down];

    /// Unit vector of the direction (y downwards).
    pub fn vector(self) -> P {
        match self {
            TeeDir::Left => p(-1.0, 0.0),
            TeeDir::Right => p(1.0, 0.0),
            TeeDir::Up => p(0.0, -1.0),
            TeeDir::Down => p(0.0, 1.0),
        }
    }

    pub fn opposite(self) -> TeeDir {
        match self {
            TeeDir::Left => TeeDir::Right,
            TeeDir::Right => TeeDir::Left,
            TeeDir::Up => TeeDir::Down,
            TeeDir::Down => TeeDir::Up,
        }
    }

    /// Turned by 90° clockwise.
    pub fn turned(self) -> TeeDir {
        match self {
            TeeDir::Left => TeeDir::Up,
            TeeDir::Up => TeeDir::Right,
            TeeDir::Right => TeeDir::Down,
            TeeDir::Down => TeeDir::Left,
        }
    }

    /// Directions of the two arms of the bar across a stem in this direction: the
    /// first arm is the left or upper one.
    pub fn arms(self) -> [TeeDir; 2] {
        match self {
            TeeDir::Up | TeeDir::Down => [TeeDir::Left, TeeDir::Right],
            TeeDir::Left | TeeDir::Right => [TeeDir::Up, TeeDir::Down],
        }
    }

    /// Name in commands and files: `left`, `right`, `up`, `down`.
    pub fn name(self) -> &'static str {
        match self {
            TeeDir::Left => "left",
            TeeDir::Right => "right",
            TeeDir::Up => "up",
            TeeDir::Down => "down",
        }
    }

    pub fn parse(name: &str) -> Option<TeeDir> {
        TeeDir::ALL.into_iter().find(|d| d.name().eq_ignore_ascii_case(name.trim()))
    }
}

/// Kind of a connection symbol ([`Junction`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum JunctionKind {
    /// Three wires: a directed T-junction with target tracing.
    #[default]
    Tee,
    /// Two wires at a right angle: a corner that automatic connections wire into.
    Corner,
    /// Four wires: two T-junctions joined, the straight line through it is the first
    /// target of both its ends, the arms across it their second targets.
    Crossing,
    /// Four wires: a star from the side the connection comes from to the three others,
    /// the opposite side first, then the left / upper, then the right / lower.
    Bridge,
    /// No wires: a break point, which automatic connections do not run across.
    Break,
}

/// Connection symbol: a directed T-junction (target tracing) or a corner.
///
/// A T-junction at a point where three wires meet says which of the three devices
/// the two physical wires start from and the order of their targets. Its three ports
/// are the stem (in `dir`) and the two arms of the bar across it; `variant` picks the
/// source port and the order of the two targets (`netlist::junctions`). The semantics
/// stay when it is drawn as a dot.
///
/// A corner has two arms at a right angle: `dir` is its vertical arm (up or down),
/// `variant` 1 puts the horizontal one to the left, 2 to the right.
///
/// A crossing has four arms and connects the wires passing through it: `dir` (up or
/// left) is the straight line through it, `variant` 1 wires the first end of that
/// line (`dir`) to the right / lower arm and the other end to the left / upper one,
/// `variant` 2 the other way round. A bridge has four arms as well: `dir` is the side
/// the connection comes from, wired to the three others.
///
/// A break point has no arms and connects nothing: it keeps two connection points that
/// face each other apart.
///
/// Automatic connections draw wires to connection points facing the free arms of
/// every kind.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Junction {
    pub id: u64,
    #[serde(skip_serializing_if = "stored_default")]
    pub pos: P,
    #[serde(skip_serializing_if = "is_zero")]
    pub kind: JunctionKind,
    #[serde(skip_serializing_if = "stored_default")]
    pub dir: TeeDir,
    /// T-junction: 1: from the first arm straight to the second arm, then to the stem;
    /// 2: from the second arm straight to the first arm, then to the stem;
    /// 3: from the stem to the first arm, then to the second arm;
    /// 4: from the stem to the second arm, then to the first arm.
    /// The first arm is the left or upper one. Corner: 1 left, 2 right.
    #[serde(skip_serializing_if = "stored_default")]
    pub variant: u8,
    /// Drawn as a connection dot instead of the directional symbol.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub dot: bool,
}

impl Junction {
    /// The usual symbol of a kind at `pos`: a T-junction with its stem down and the
    /// source there, a corner down / right, a crossing with a vertical line, a bridge
    /// fed from above.
    pub fn new(kind: JunctionKind, pos: P) -> Junction {
        let (dir, variant) = match kind {
            JunctionKind::Tee => (TeeDir::Down, 3),
            JunctionKind::Corner => (TeeDir::Down, 2),
            JunctionKind::Crossing => (TeeDir::Up, 2),
            JunctionKind::Bridge => (TeeDir::Up, 1),
            JunctionKind::Break => (TeeDir::default(), 0),
        };
        Junction { id: 0, pos, kind, dir, variant, dot: false }
    }

    /// A corner with the given vertical and horizontal arm.
    pub fn corner(pos: P, vertical: TeeDir, horizontal: TeeDir) -> Junction {
        let mut j = Junction { pos, kind: JunctionKind::Corner, ..Default::default() };
        j.set_corner_arms(vertical, horizontal);
        j
    }

    pub fn is_corner(&self) -> bool {
        self.kind == JunctionKind::Corner
    }

    /// A break point: it joins no wires at its point.
    pub fn is_break(&self) -> bool {
        self.kind == JunctionKind::Break
    }

    /// Connects the wires that pass through its point (crossings and bridges).
    pub fn connects(&self) -> bool {
        matches!(self.kind, JunctionKind::Crossing | JunctionKind::Bridge)
    }

    /// The straight line of a crossing: `Up` (vertical) or `Left` (horizontal).
    pub fn line(&self) -> TeeDir {
        match self.dir {
            TeeDir::Up | TeeDir::Down => TeeDir::Up,
            TeeDir::Left | TeeDir::Right => TeeDir::Left,
        }
    }

    /// The directions its wires leave in: a T-junction's stem and two arms, a
    /// corner's vertical and horizontal arm, all four of a crossing and a bridge.
    pub fn arms(&self) -> Vec<TeeDir> {
        match self.kind {
            JunctionKind::Tee => vec![self.dir, self.dir.arms()[0], self.dir.arms()[1]],
            JunctionKind::Corner => {
                let vertical = if matches!(self.dir, TeeDir::Up | TeeDir::Down) { self.dir } else { TeeDir::Down };
                vec![vertical, if self.variant == 1 { TeeDir::Left } else { TeeDir::Right }]
            }
            JunctionKind::Crossing | JunctionKind::Bridge => TeeDir::ALL.to_vec(),
            JunctionKind::Break => Vec::new(),
        }
    }

    /// The wires through the symbol as pairs of arms, in the order of their targets.
    pub fn links(&self) -> Vec<(TeeDir, TeeDir)> {
        match self.kind {
            JunctionKind::Tee => {
                let [a, b] = self.dir.arms();
                match self.variant {
                    1 => vec![(a, b), (a, self.dir)],
                    2 => vec![(b, a), (b, self.dir)],
                    4 => vec![(self.dir, b), (self.dir, a)],
                    _ => vec![(self.dir, a), (self.dir, b)],
                }
            }
            JunctionKind::Corner => {
                let arms = self.arms();
                vec![(arms[0], arms[1])]
            }
            JunctionKind::Crossing => {
                let line = self.line();
                let [s1, s2] = line.arms();
                if self.variant == 1 {
                    vec![(line, line.opposite()), (line, s2), (line.opposite(), s1)]
                } else {
                    vec![(line, line.opposite()), (line, s1), (line.opposite(), s2)]
                }
            }
            JunctionKind::Bridge => {
                let [a, b] = self.dir.arms();
                vec![(self.dir, self.dir.opposite()), (self.dir, a), (self.dir, b)]
            }
            JunctionKind::Break => Vec::new(),
        }
    }

    fn set_corner_arms(&mut self, vertical: TeeDir, horizontal: TeeDir) {
        self.dir = if matches!(vertical, TeeDir::Up | TeeDir::Down) { vertical } else { TeeDir::Down };
        self.variant = if horizontal == TeeDir::Left { 1 } else { 2 };
    }

    /// The ports keep their wires when the directions change by `map`: the stem
    /// follows, and the arms of a T-junction swap when the first one is no longer the
    /// left or upper.
    fn remap(&mut self, map: impl Fn(TeeDir) -> TeeDir) {
        match self.kind {
            JunctionKind::Corner => {
                let arms: Vec<TeeDir> = self.arms().into_iter().map(map).collect();
                let vertical = arms.iter().copied().find(|d| matches!(d, TeeDir::Up | TeeDir::Down)).unwrap_or(TeeDir::Down);
                let horizontal = arms.iter().copied().find(|d| matches!(d, TeeDir::Left | TeeDir::Right)).unwrap_or(TeeDir::Right);
                self.set_corner_arms(vertical, horizontal);
                return;
            }
            JunctionKind::Bridge => {
                self.dir = map(self.dir);
                return;
            }
            JunctionKind::Crossing => {
                // The line and the end of it wired to the left / upper arm.
                let links: Vec<(TeeDir, TeeDir)> = self.links().into_iter().map(|(a, b)| (map(a), map(b))).collect();
                let line = links[0].0;
                self.dir = if matches!(line, TeeDir::Up | TeeDir::Down) { TeeDir::Up } else { TeeDir::Left };
                let first_side = self.dir.arms()[0];
                let to_first = links[1..].iter().find(|(_, s)| *s == first_side).map(|(end, _)| *end);
                self.variant = if to_first == Some(self.dir) { 2 } else { 1 };
                return;
            }
            JunctionKind::Break => return,
            JunctionKind::Tee => {}
        }
        let first = map(self.dir.arms()[0]);
        self.dir = map(self.dir);
        if self.dir.arms()[0] != first {
            self.variant = match self.variant {
                1 => 2,
                2 => 1,
                3 => 4,
                4 => 3,
                v => v,
            };
        }
    }

    /// Turned by 90° clockwise with its wires: the same devices stay source and targets.
    pub fn turn(&mut self) {
        self.remap(TeeDir::turned);
    }

    /// Mirrored at a vertical axis with its wires.
    pub fn mirror(&mut self) {
        self.remap(|d| match d {
            TeeDir::Left | TeeDir::Right => d.opposite(),
            d => d,
        });
    }
}

/// Cable definition line from `a` to `b`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, remote = "Self")]
pub struct CableDef {
    pub id: u64,
    #[serde(skip_serializing_if = "stored_default")]
    pub a: P,
    #[serde(skip_serializing_if = "stored_default")]
    pub b: P,
    /// Complete tag of the cable.
    #[serde(skip_serializing_if = "stored_default", serialize_with = "device_ref::pair::first", deserialize_with = "device_ref::pair::read_first")]
    pub cable: String,
    /// The cable of `cable` by id, in memory only (set the text with [`CableDef::set_cable`]).
    #[serde(skip)]
    pub cable_ref: device_ref::CableRef,
    /// Draw a shield (ellipse around the crossing).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shield: bool,
    /// The shield of the cable the drawn one stands for, by its name ([`line::Shield::name`]); empty: none in particular.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub shield_name: String,
    /// How far the shield is from the middle of the line.
    #[serde(skip_serializing_if = "stored_default")]
    pub shield_offset: P,
    /// How far its texts are from their usual place at the end of the line.
    #[serde(skip_serializing_if = "stored_default")]
    pub text_offset: P,
    /// Keys of the properties of the cable shown at the line, in order; without them its tag,
    /// type and cores with cross-section ([`CableDef::shown_keys`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shown: Option<Vec<String>>,
    /// Drawn by the automatic cable generation, whose next run may replace it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub generated: bool,
}

device_ref::ref_pairs!(CableDef, |w| [device_ref::pair::cable(w.cable_ref, &w.cable), 0], |w, [id, _]| if id != 0 {
    w.cable_ref = device_ref::CableRef(id);
});

impl ConnDef {
    /// Sets the cable tag (see [`Wire::set_cable`]).
    pub fn set_cable(&mut self, tag: impl Into<String>) {
        self.cable = tag.into();
        self.cable_ref = Default::default();
    }

    /// Makes it a point for the number only: every other value of its connection goes (a wiring order stays: it is of the net).
    pub fn keep_number_only(&mut self) {
        let c = std::mem::take(self);
        *self = ConnDef {
            id: c.id, pos: c.pos, line: c.line, t: c.t, targets: c.targets, from: c.from, to: c.to,
            order: c.order, star: c.star, worked_out: c.worked_out,
            number: c.number, fixed: c.fixed, hidden: c.hidden, number_only: true,
            ..Default::default()
        };
    }

    /// Binds the point to the wire of `wires` under its place: its own line while it lies
    /// on it, else the first wire there. A point on no wire keeps its line (an orphan); a
    /// wire of no length holds none.
    pub fn bind(&mut self, wires: &[Wire]) {
        if self.planned().is_some() {
            return;
        }
        let own = wires.iter().find(|w| w.id == self.line && self.lies_on(w));
        if let Some(w) = own.or_else(|| wires.iter().find(|w| self.lies_on(w))) {
            self.line = w.id;
            self.t = w.share_at(self.pos);
        }
    }

    /// The connection of a pre-planned point (on no line): its source and target ends.
    pub fn planned(&self) -> Option<(connection::PinKey, connection::PinKey)> {
        self.from.zip(self.to).filter(|_| self.line == 0)
    }

    /// Whether it lies on `w`.
    pub fn lies_on(&self, w: &Wire) -> bool {
        !w.a.same(w.b) && w.distance_to(self.pos) < ON_WIRE
    }

    /// Whether it gives a number set by hand, which automatic numbering keeps: a point
    /// placed by hand always does, one placed for the number when `fixed`.
    pub fn fixes_number(&self) -> bool {
        !self.number.is_empty() && (self.fixed || !self.hidden)
    }
}

/// Brings the binding of `points` up to date with `wires`: a point on its line gets its share
/// there, one that is not (written by an older build, moved, its wire changed or gone) is bound
/// by its place ([`ConnDef::bind`]). One placed for a number ([`ConnDef::hidden`]) goes back onto its
/// line at its share, and goes when that is gone and no wire is at its place. Binding again changes
/// nothing.
pub fn bind_points(points: &mut Vec<ConnDef>, wires: &[Wire]) {
    if points.is_empty() {
        return;
    }
    let mut lines: BTreeMap<u64, &Wire> = BTreeMap::new();
    for w in wires {
        lines.entry(w.id).or_insert(w);
    }
    points.retain_mut(|c| {
        let line = lines.get(&c.line);
        match line {
            _ if c.planned().is_some() => {}
            Some(w) if c.lies_on(w) => c.t = w.share_at(c.pos),
            Some(w) if c.hidden => c.pos = w.at_share(c.t.clamp(0.0, 1.0)),
            _ => c.bind(wires),
        }
        !c.hidden || line.is_some() || lines.get(&c.line).is_some_and(|w| c.lies_on(w))
    });
}

/// The IDs of the points [`Project::migrate_wire_numbers`] places: that of each wire (page ID,
/// wire ID), and those in use.
#[derive(Default)]
struct PointIds {
    of_wire: std::collections::HashMap<(u64, u64), u64>,
    used: std::collections::HashSet<u64>,
}

/// How near to a wire a definition point lies on it, in millimetres.
pub const ON_WIRE: f32 = 0.01;

/// The properties a cable definition line shows as long as none are chosen for it.
pub const CABLE_DEF_SHOWN: [&str; 3] = ["cable.tag", "cable.type", "cable.size"];

impl CableDef {
    /// Sets the cable tag (see [`Wire::set_cable`]).
    pub fn set_cable(&mut self, tag: impl Into<String>) {
        self.cable = tag.into();
        self.cable_ref = Default::default();
    }

    /// The keys of the properties shown at the line, in order.
    pub fn shown_keys(&self) -> Vec<&str> {
        self.shown.as_ref().map_or_else(|| CABLE_DEF_SHOWN.to_vec(), |keys| keys.iter().map(String::as_str).collect())
    }

    /// Shows the properties `keys` at the line; the usual ones are kept as no choice.
    pub fn show(&mut self, keys: Vec<String>) {
        self.shown = Some(keys).filter(|keys| *keys != CABLE_DEF_SHOWN);
    }

    /// The middle of the shield drawn at the line.
    pub fn shield_middle(&self) -> P {
        (self.a + self.b) * 0.5 + self.shield_offset
    }

    /// The outline of the shield, an ellipse along the line; empty without one.
    pub fn shield_outline(&self) -> Vec<P> {
        let v = self.b - self.a;
        let len = v.len();
        if !self.shield || len < 0.1 {
            return Vec::new();
        }
        let (u, c) = (v * (1.0 / len), self.shield_middle());
        let n = p(-u.y, u.x);
        (0..48)
            .map(|i| {
                let t = (i as f32 / 48.0) * std::f32::consts::TAU;
                c + u * (t.cos() * len * 0.42) + n * (t.sin() * 1.6)
            })
            .collect()
    }

    /// Moves, turns or mirrors the line by `f`; what was moved by hand turns with it.
    pub fn map(&mut self, f: impl Fn(P) -> P) {
        for offset in [&mut self.text_offset, &mut self.shield_offset] {
            let turned = f(self.a + *offset) - f(self.a);
            if !turned.same(*offset) {
                *offset = turned;
            }
        }
        (self.a, self.b) = (f(self.a), f(self.b));
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DeviceData {
    /// Assigned parts (e.g. contactor + auxiliary contact block).
    #[serde(skip_serializing_if = "stored_default")]
    pub parts: Vec<PartRef>,
    #[serde(skip_serializing_if = "stored_default")]
    pub description: String,
    /// Single part number of files written by older versions.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub part: String,
    /// Device property values.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub values: properties::Values,
    /// Fields this version does not know, kept as they were read.
    #[serde(flatten, skip_serializing_if = "extra::Extra::is_empty")]
    pub extra: extra::Extra,
}

impl DeviceData {
    /// The place of the first part of the device as a whole: contacts on pins of a plug are none.
    pub fn first_part_at(&self) -> Option<usize> {
        self.parts.iter().position(PartRef::of_device)
    }

    /// The first part of the device as a whole, of a plug its housing ([`Self::first_part_at`]).
    pub fn first_part(&self) -> Option<&PartRef> {
        self.parts.iter().find(|r| r.of_device())
    }

    /// Gives the first part of the device the number `number`; a device without one gets it.
    pub fn set_first_part(&mut self, number: &str) {
        match self.first_part_at() {
            Some(i) => self.parts[i].number = number.to_string(),
            None => {
                self.add_part(PartRef { number: number.to_string(), ..Default::default() });
            }
        }
    }

    /// Adds a part of the device as a whole behind the others, before the contacts on pins; gives its place.
    pub fn add_part(&mut self, row: PartRef) -> usize {
        let at = self.parts.iter().position(|r| !r.of_device()).unwrap_or(self.parts.len());
        self.parts.insert(at, row);
        at
    }
}

impl PropKind {
    pub const ALL: [PropKind; 7] =
        [PropKind::Description, PropKind::PartNumber, PropKind::TypeNumber, PropKind::Manufacturer, PropKind::Label, PropKind::Pins, PropKind::Structure];

    /// Property key of the fixed properties of older files.
    pub fn key(self) -> &'static str {
        match self {
            PropKind::Description => "device.description",
            PropKind::PartNumber => "device.parts",
            PropKind::TypeNumber => "device.type_numbers",
            PropKind::Manufacturer => "device.manufacturers",
            PropKind::Label => "function.label",
            PropKind::Pins => "function.pins",
            PropKind::Structure => "device.structure",
        }
    }
}

/// Converts the placed properties of older files (fixed kinds) to property keys.
pub fn migrate(s: &mut SymbolInst) {
    for pp in &mut s.props {
        if let Some(kind) = pp.legacy.take() {
            if pp.key.is_empty() {
                pp.key = kind.key().into();
            }
        }
    }
}

pub fn default_anchor() -> Anchor {
    Anchor::Left
}

pub fn is_left(a: &Anchor) -> bool {
    *a == Anchor::Left
}

impl Project {
    /// A symbol this project can place: a built-in one, drawn as the project's standards
    /// for symbols draw it, or one of its user symbols.
    pub fn symbol(&self, key: &str) -> Option<SymbolRef> {
        // A placeholder that only keeps its place in a list, of which a page may have thousands.
        if key.is_empty() {
            return None;
        }
        self.symbol_table().get(key)
    }

    /// The symbols this project can place, as a snapshot that does not borrow the
    /// project (for loops that change it).
    pub fn symbol_table(&self) -> crate::symlib::Symbols {
        self.symbol_cache.table(&self.symbols, &self.standards)
    }

    /// The pages to look at for the symbols of the device `only`, of every device without one
    /// ([`crate::properties::device_pages`]); the pages `on`, when given.
    pub(crate) fn device_pages(&self, only: Option<&str>, on: Option<&[usize]>) -> Vec<usize> {
        on.map_or_else(|| crate::properties::device_pages(self, only), <[usize]>::to_vec)
    }

    /// A new id of this working copy's client. The counter of client 0 starts at 1 (id 0
    /// stands for none), that of every other client at 0.
    pub fn new_id(&mut self) -> u64 {
        let (id, next) = self.peek_id();
        self.next_id = next;
        id
    }

    /// The ID [`Project::new_id`] gives next and the counter after it, for an edit that
    /// builds its ops from the project without changing it.
    pub fn peek_id(&self) -> (u64, u64) {
        let n = self.next_id.max(self.id_floor.0).max(self.id_floor.1.floor(self.client)).max(u64::from(self.client == 0));
        let n = self.id_floor.fit(self.client, n);
        (crate::objectid::make(self.client, n), n + 1)
    }

    /// In a project template, a text holding a placeholder `{NAME}` of its parameters
    /// or formulas, filled when a project is started from it.
    pub fn placeholder(&self, text: &str) -> bool {
        let def = &self.template;
        def.parameters.iter().map(|p| &p.name).chain(def.formulas.iter().map(|f| &f.name)).any(|n| text.contains(&format!("{{{n}}}")))
    }

    /// Reads a project file and prepares it for editing ([`Project::normalize`]).
    pub fn from_json(text: &str) -> Result<Project, String> {
        Project::from_json_told(text).map(|(prj, _)| prj)
    }

    /// [`Project::from_json`], and what the user is to know of numbers the file holds that no project can
    /// ([`Project::read_json_told`]).
    pub fn from_json_told(text: &str) -> Result<(Project, Vec<String>), String> {
        let (mut prj, notes) = Project::read_json_told(text)?;
        prj.normalize();
        Ok((prj, notes))
    }

    /// The project of a file as it is written there, for a project handed on by the
    /// program itself. Read here, so that a crate reading projects does not get its
    /// own copy of the code for it.
    ///
    /// An error names the place in the file (`pages[2].kind: …`) and the object there: read a second time
    /// with the path tracked, so that reading a valid file costs nothing more.
    pub fn read_json(text: &str) -> Result<Project, String> {
        Project::read_json_told(text).map(|(prj, _)| prj)
    }

    /// [`Project::read_json`], and what the user is to know: the places read as "unknown" because the file holds no number
    /// there ([`unreadable`]), and the first number too large for its field, which keeps the project from being saved.
    pub fn read_json_told(text: &str) -> Result<(Project, Vec<String>), String> {
        let mut notes = Vec::new();
        let prj = match Project::parse_told(text) {
            Ok((prj, told)) => {
                notes = told;
                prj
            }
            Err(error) => {
                let Ok(mut project) = serde_json::from_str::<serde_json::Value>(text) else { return Err(error.message(None)) };
                let set = unreadable::set_unknown(&mut project);
                if set.is_empty() {
                    return Err(error.message(Some(&project)));
                }
                notes.extend(set.iter().map(|place| tr_fmt!("The file holds no number for {}: read as 0 (unknown).", place)));
                let (prj, told) = Project::parse_told(&project.to_string()).map_err(|e| e.message(Some(&project)))?;
                notes.extend(told);
                prj
            }
        };
        if !unreadable::may_be_too_large(text) {
            return Ok((prj, notes));
        }
        let prj = unreadable::written(&prj).into_owned();
        if let Some(path) = crate::finite::first_not_finite(&prj) {
            notes.push(unreadable::too_large(&prj, &path));
        }
        Ok((prj, notes))
    }

    /// [`Project::parse`], and what the file holds no value for: a limit is refused like a missing number, as a check would
    /// pass without it; other optional values are read as not set and told.
    fn parse_told(text: &str) -> Result<(Project, Vec<String>), unreadable::NotRead> {
        BAD_LEVELS.set(0);
        let prj = Project::parse(text)?;
        let mut told = Vec::new();
        let levels = BAD_LEVELS.take();
        if levels > 0 {
            told.push(tr_fmt!("The file holds {} terminal levels that are no level: they are left out when the project is saved.", levels));
        }
        if crate::finite::holds_null(text) {
            if let Ok(project) = serde_json::from_str::<serde_json::Value>(text) {
                let unset = unreadable::unset(&project, &prj);
                if let Some(path) = unset.iter().find(|path| unreadable::is_limit(path)) {
                    return Err(unreadable::NotRead { path: Some(path.clone()), error: "invalid type: null, expected a number".into() });
                }
                told.extend(unset.iter().map(|path| tr_fmt!("The file holds no value for {}: read as not set.", unreadable::place(&project, path))));
            }
        }
        Ok((prj, told))
    }

    fn parse(text: &str) -> Result<Project, unreadable::NotRead> {
        device_ref::take_read_ids();
        // The pages of a file name their structure identifiers by row: resolved when the whole project is read.
        structure_refs::reading(
            || {
                crate::phases::time("parse", || serde_json::from_str(text)).map_err(|e| {
                    let mut de = serde_json::Deserializer::from_str(text);
                    let path = match serde_path_to_error::deserialize::<_, Project>(&mut de) {
                        Err(at) if at.path().iter().next().is_some() => Some(at.path().to_string()),
                        _ => None,
                    };
                    unreadable::NotRead { path, error: e.to_string() }
                })
            },
            |prj: &mut Project| crate::phases::time("resolve", || prj.resolve_references()),
        )
    }

    /// What a file names by id, replaced by the texts of the rows: structure identifiers and device names.
    fn resolve_references(&mut self) {
        self.resolve_structure_refs();
        let rowless = self.resolve_names();
        // Parts read on other threads report theirs to `resolve_parts` (`structure_refs::reading_part`).
        if device_ref::take_read_ids() {
            self.resolve_device_keys(&rowless);
        }
    }

    /// Content of a project file: the store form, the pages name their structure identifiers by row
    /// ([`structure_refs`]). Empty when the drawing of a page on disk cannot be read: a writer of
    /// a file takes [`Project::checked_json`].
    pub fn to_json(&self) -> String {
        self.json().unwrap_or_default()
    }

    /// [`Project::to_json`] for whoever writes it to a file, a server or a vault: an error naming
    /// the page whose drawing cannot be read (`Page::graphics_checked`) or the number no file can hold
    /// ([`unreadable`]), never an empty text or one that cannot be opened again.
    pub fn checked_json(&self) -> Result<String, String> {
        let prj = unreadable::written(self);
        let text = prj.json()?;
        // The text is looked through first: a number that is not finite is written as `null`.
        match crate::finite::holds_null(&text).then(|| unreadable::refused(&prj)).flatten() {
            Some(why) => Err(why),
            None => Ok(text),
        }
    }

    /// The text of a project with numbers no file can hold, which only [`Project::from_json_with_odd`] reads; none when its
    /// text cannot be made.
    pub fn json_with_odd(&self) -> Option<String> {
        unreadable::text_with_odd(self, &self.json().ok()?)
    }

    /// The project of [`Project::json_with_odd`]: those numbers are infinite.
    pub fn from_json_with_odd(text: &str) -> Result<Project, String> {
        let value: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        device_ref::take_read_ids();
        let mut prj: Project = structure_refs::reading(|| serde_json::from_value(value).map_err(|e| e.to_string()), |prj: &mut Project| prj.resolve_references())?;
        prj.normalize();
        Ok(prj)
    }

    fn json(&self) -> Result<String, String> {
        let prj = self.complete();
        let text = structure_refs::store_form(&structure_refs::Rows::of_project(&prj), || serde_json::to_string_pretty(&*prj)).map_err(|e| e.to_string())?;
        let (stored, written) = (format!("\"format\": {},", prj.format.number()), format!("\"format\": {},", prj.file_format().number()));
        Ok(if stored == written { text } else { text.replacen(&stored, &written, 1) })
    }

    /// File format the project is written in: [`FORMAT`] for every project, whose store form names
    /// the devices of its holders by id (roadmap 2.2b PR 5c).
    pub fn file_format(&self) -> FileFormat {
        FORMAT
    }

    /// Whether pages have page aspects (designations): their signs are then reserved
    /// in structure identifiers.
    pub fn uses_page_aspects(&self) -> bool {
        self.pages.iter().any(|p| !p.designation.is_empty()) || !self.structures.page_aspects.is_empty()
    }

    /// [`Page::outdated_numbers`] corrected on every page: those of the revisions, their projects
    /// and switched-off ones too, so that a revision still equals the pages it was made of.
    fn take_wire_numbers(&mut self) {
        self.whole_pages_mut_if(|pg| !pg.outdated_numbers().is_empty()).for_each(Page::take_wire_numbers);
        let outdated = |pages: &PageList| pages.iter().any(|pg| !pg.outdated_numbers().is_empty());
        for r in self.revisions.iter_mut().filter(|r| outdated(&r.pages.0)) {
            std::sync::Arc::make_mut(&mut r.pages.0).iter_mut().for_each(Page::take_wire_numbers);
        }
        for r in self.revisions.iter_mut().filter(|r| outdated(&r.project.0.pages)) {
            std::sync::Arc::make_mut(&mut r.project.0).pages.iter_mut().for_each(Page::take_wire_numbers);
        }
    }

    /// Prepares a project read from files for editing: what it derives from them (the format,
    /// the counter of ids, the ids of devices and properties, the pins of symbols, the part
    /// assignments and rail mounts of older files) is a pure function of the files and the
    /// build. Its phases are measured ([`crate::phases`]).
    pub fn normalize(&mut self) {
        crate::phases::time("normalise", || {
            self.take_baselines();
            self.standards.normalize_names();
            self.repair_dxf_keys();
            crate::phases::time("ids", || {
                self.fix_next_id();
                self.settle_options();
                self.take_wire_numbers();
                self.migrate_wire_numbers();
                // The check schemes of files before their IDs get the hidden ID of their library item, the scheme the project uses is named by it (#1126).
                let ids = self.library_ids.get("check_scheme").cloned().unwrap_or_default();
                self.check_settings.resolve_ids(|name| ids.get(name).cloned().unwrap_or_else(|| Project::derived_library_id("check_scheme", name)));
                self.check_settings.schemes.iter_mut().for_each(crate::model::checks::CheckScheme::fold_none);
                // The check `connection_definitions` became `conflicting_definition_points` (plan 2.20, PR 5).
                let cs = &mut self.check_settings;
                for name in cs.disabled.iter_mut().filter(|n| *n == "connection_definitions") {
                    *name = "conflicting_definition_points".into();
                }
                let renamed = |code: &str| code.strip_prefix("connection_definitions.").map(|rest| format!("conflicting_definition_points.{rest}"));
                cs.levels = std::mem::take(&mut cs.levels).into_iter().map(|(code, level)| (renamed(&code).unwrap_or(code), level)).collect();
                for a in &mut cs.accepted {
                    if let Some(id) = renamed(&a.id) {
                        a.id = id;
                    }
                }
                // The checks switched off and the message levels of earlier versions become a check scheme (plan 2.34, PR 4).
                cs.upgrade();
                if self.clients.get(0).is_none() {
                    self.clients.add(crate::objectid::Client { number: 0, name: "local".into(), computer: String::new() });
                }
                self.sync_device_ids();
                self.upgrade_plc_ids();
                self.settle_report_blocks();
                self.upgrade_route_points();
                let floor = self.property_rows.next_prop_of(self.client);
                self.property_db.assign_ids_above(self.client, floor);
                // Values of files before format 4, and of built-in quantities before #1211, become rows.
                self.move_values_to_rows();
            });
            let symbols = crate::phases::time("symbol table", || self.symbol_table());
            crate::phases::time("pins", || self.normalize_pins(&symbols));
            self.upgrade_terminal_order(&symbols);
            self.upgrade_terminal_blocks(&symbols);
            self.upgrade_jumpers(&symbols);
            self.property_db.functions.iter_mut().for_each(|d| d.settle_kind(&symbols));
            crate::phases::time("parts", || {
                self.migrate_part_assignments();
                // After the migration: its rows get their ids and roles too (roadmap 2.22).
                self.settle_part_refs();
                self.refresh_rail_mounts();
            });
            if self.pages.is_empty() {
                let id = self.new_id();
                self.pages.push(Page::new(id, "1", "Schematic", PageKind::Schematic));
            }
            // Last: the numbers of older files are on points now, which need the newest format.
            self.format = self.file_format();
        })
    }

    /// Gives each placed symbol a designation and a connection point for each pin of its symbol
    /// in `symbols`, and migrates what older files held on a symbol.
    fn normalize_pins(&mut self, symbols: &crate::symlib::Symbols) {
        self.fit_symbol_points_in(symbols);
        for pg in &mut self.pages {
            pg.bind_points();
            pg.symbols.iter_mut().for_each(migrate);
        }
    }

    /// Gives the bus systems and stations of older files their hidden IDs and resolves the names
    /// that stations, connections and cards refer to them by (roadmap 2.30 PR 1 and 2); a baseline
    /// takes the IDs of the bus systems and stations of the same name here, so that it still equals
    /// what it was taken of. Also for hardware built by name, as an import or a test builds it.
    pub fn upgrade_plc_ids(&mut self) {
        for i in 0..self.plc.networks.len() {
            if self.plc.networks[i].id == 0 {
                self.plc.networks[i].id = self.new_id();
            }
        }
        for i in 0..self.plc.stations.len() {
            if self.plc.stations[i].id == 0 {
                self.plc.stations[i].id = self.new_id();
            }
        }
        for i in 0..self.plc.ports.len() {
            if self.plc.ports[i].id == 0 {
                self.plc.ports[i].id = self.new_id();
            }
        }
        for i in 0..self.plc.configurations.len() {
            if self.plc.configurations[i].id == 0 {
                self.plc.configurations[i].id = self.new_id();
            }
        }
        let ids: BTreeMap<String, u64> = self.plc.networks.iter().map(|n| (n.name.clone(), n.id)).collect();
        let stations = self.plc.station_ids();
        self.plc.resolve_own_names();
        self.plc.resolve_cards(&mut self.plc_cards);
        let mut baselines = std::mem::take(&mut self.baselines);
        let old = |p: &Project| p.plc.networks.iter().any(|n| n.id == 0) || p.plc.stations.iter().any(|s| s.id == 0);
        for b in baselines.iter_mut().filter(|b| old(&b.project.0)) {
            let prj = std::sync::Arc::make_mut(&mut b.project.0);
            for n in prj.plc.networks.iter_mut().filter(|n| n.id == 0) {
                n.id = ids.get(&n.name).copied().unwrap_or_else(|| self.new_id());
            }
            for s in prj.plc.stations.iter_mut().filter(|s| s.id == 0) {
                s.id = stations.get(&s.name).copied().unwrap_or_else(|| self.new_id());
            }
            prj.plc.resolve_own_names();
            prj.plc.resolve_cards(&mut prj.plc_cards);
        }
        // Racks (PR 3): one per number the cards of a station name; a baseline takes the IDs of the
        // racks of the same station and number here.
        self.settle_racks();
        let racks: BTreeMap<(String, String), u64> = self.plc.stations.iter().flat_map(|s| s.racks.iter().map(|r| ((s.name.clone(), r.number.clone()), r.id))).collect();
        let unsettled = |p: &Project| p.plc.stations.iter().flat_map(|s| &s.racks).any(|r| r.id == 0) || p.plc_cards.values().any(|c| c.station != 0 && !c.rack_number.is_empty());
        for b in baselines.iter_mut().filter(|b| unsettled(&b.project.0)) {
            let prj = std::sync::Arc::make_mut(&mut b.project.0);
            let (mut hw, mut cards) = (std::mem::take(&mut prj.plc), std::mem::take(&mut prj.plc_cards));
            hw.settle_racks(&mut cards, |st, n| racks.get(&(st.to_string(), n.to_string())).copied().unwrap_or_else(|| self.new_id()));
            (prj.plc, prj.plc_cards) = (hw, cards);
        }
        self.baselines = baselines;
    }

    /// Gives the racks of the PLC stations without ID one and puts the cards on the racks of their
    /// station by number, making the racks a station lacks ([`plc_hw::Hardware::settle_racks`]).
    pub fn settle_racks(&mut self) {
        let (mut hw, mut cards) = (std::mem::take(&mut self.plc), std::mem::take(&mut self.plc_cards));
        hw.settle_racks(&mut cards, |_, _| self.new_id());
        (self.plc, self.plc_cards) = (hw, cards);
    }

    /// Turns the orders by designation of strips and plugs in older files into keys on their
    /// terminals and pins ([`terminal_order::upgrade`], roadmap 2.21 PR 1); the keys go to the same
    /// symbols in the pages of revisions and of inactive options, so that a revision still equals the
    /// pages it was made of, and the project of a revision keys its own.
    fn upgrade_terminal_order(&mut self, symbols: &crate::symlib::Symbols) {
        for r in self.revisions.iter_mut() {
            let p = &r.project.0;
            if p.strips.values().any(|d| !d.order.is_empty()) || p.plugs.values().any(|d| !d.order.is_empty()) {
                std::sync::Arc::make_mut(&mut r.project.0).upgrade_terminal_order(symbols);
            }
        }
        if !self.strips.values().any(|d| !d.order.is_empty()) && !self.plugs.values().any(|d| !d.order.is_empty()) {
            return;
        }
        let mut all: Vec<&mut SymbolInst> = self.pages.iter_mut().flat_map(|p| p.symbols.iter_mut()).collect();
        let keys = terminal_order::upgrade(&mut all, self.strips.iter_mut(), self.plugs.iter_mut(), |s| terminal_order::member(symbols, s));
        self.each_switched_off_mut(&mut |item| {
            terminal_order::follow(item.symbols_mut(), &keys);
        });
        for r in self.revisions.iter_mut().filter(|r| r.pages.0.iter().any(|pg| terminal_order::follows(&pg.symbols, &keys))) {
            for pg in std::sync::Arc::make_mut(&mut r.pages.0).iter_mut() {
                terminal_order::follow(&mut pg.symbols, &keys);
            }
        }
    }

    /// Turns the jumpers by number of older files into links between their terminals
    /// ([`jumper_links::upgrade`], roadmap 2.21 PR 4), after the order is on the keys; the project
    /// of a revision turns its own.
    fn upgrade_jumpers(&mut self, symbols: &crate::symlib::Symbols) {
        for r in self.revisions.iter_mut().filter(|r| r.project.0.strips.values().any(jumper_links::is_legacy)) {
            std::sync::Arc::make_mut(&mut r.project.0).upgrade_jumpers(symbols);
        }
        if !self.strips.values().any(jumper_links::is_legacy) {
            return;
        }
        // The terminals of inactive options keep their jumpers too, after those of the pages (a key
        // on a page wins).
        let all: Vec<&SymbolInst> = self.pages.iter().flat_map(|p| &p.symbols).chain(crate::options::switched_off_in(&self.pages, &self.model_options).flat_map(|item| item.symbols())).collect();
        // After the blocks are on the terminals: a terminal on the block of another designation is
        // named by its designation alone, as before.
        let keys: std::collections::HashMap<u64, String> = all.iter().filter(|s| terminal_order::member(symbols, s) == Some(true)).map(|s| (s.id, self.terminal_key(s))).collect();
        jumper_links::upgrade(&all, self.strips.iter_mut(), |s| terminal_order::member(symbols, s) == Some(true), |s| keys.get(&s.id).cloned().unwrap_or_default());
    }

    /// Turns the levels by designation of the strips of older files into levels and blocks on
    /// their terminals ([`terminal_blocks::upgrade`], roadmap 2.21 PR 2), after their order
    /// became keys; revisions and inactive options as [`Project::upgrade_terminal_order`]: the project
    /// of a revision turns its own (since #1178 it holds the baselines of older files).
    fn upgrade_terminal_blocks(&mut self, symbols: &crate::symlib::Symbols) {
        for r in self.revisions.iter_mut().filter(|r| terminal_blocks::pending(&r.project.0)) {
            std::sync::Arc::make_mut(&mut r.project.0).upgrade_terminal_blocks(symbols);
        }
        if !terminal_blocks::pending(self) {
            return;
        }
        let analysed: Vec<bool> = self.pages.iter().map(|p| self.analysed(p)).collect();
        let mut all: Vec<(bool, &mut SymbolInst)> = self.pages.iter_mut().zip(&analysed).flat_map(|(p, a)| p.symbols.iter_mut().map(move |s| (*a, s))).collect();
        let blocks = terminal_blocks::upgrade(&mut all, self.strips.iter_mut(), |s| terminal_order::member(symbols, s));
        self.each_switched_off_mut(&mut |item| {
            terminal_blocks::follow(item.symbols_mut(), &blocks);
        });
        for r in self.revisions.iter_mut().filter(|r| r.pages.0.iter().any(|pg| terminal_blocks::follows(&pg.symbols, &blocks))) {
            for pg in std::sync::Arc::make_mut(&mut r.pages.0).iter_mut() {
                terminal_blocks::follow(&mut pg.symbols, &blocks);
            }
        }
    }

    /// The key of terminal symbol `s` in the jumpers of its strip and in references
    /// ([`SymbolInst::terminal_key`]): `designation@level` on an upper level, but the
    /// designation alone for one on the block of a terminal with another designation
    /// (`1`, `1+`, `1-`), which it names alone.
    pub fn terminal_key(&self, s: &SymbolInst) -> String {
        // A piece has the key of its terminal.
        let s = if s.is_piece() { self.function_of(s) } else { s };
        let base = if s.block != 0 && s.own_level().is_some() { terminal_blocks::base(self, s) } else { None };
        terminal_blocks::key(s, base.map(|b| b.label.as_str()))
    }

    /// Makes `next_id` larger than the counter of every id of `ids` of this client: ids in use
    /// that [`Project::fix_next_id`] did not see (the drawn ids of pages put on disk after it).
    pub fn pass_ids(&mut self, ids: impl IntoIterator<Item = u64>) {
        let max = ids.into_iter().filter(|id| crate::objectid::client_of(*id) == self.client).map(crate::objectid::counter_of).max();
        if let Some(max) = max {
            self.next_id = self.next_id.max(max + 1);
        }
    }

    /// Takes `ids` (those of the source of the pages on disk) as the drawn IDs of [`IdFloor`]:
    /// the IDs noted in the ones before stay passed.
    pub fn share_drawn_ids(&mut self, ids: &page_graphics::DrawnIds) {
        if !self.id_floor.1.is(ids) {
            self.next_id = self.next_id.max(self.id_floor.1.floor(self.client));
            self.id_floor.1 = ids.clone();
        }
    }

    /// Makes `next_id` larger than the counter of every id of this client in use (and,
    /// for client 0, than the ids reserved for subprojects).
    pub fn fix_next_id(&mut self) {
        // The targets of further placements too: a new object must not get the number of a missing one.
        let links = self.pages.iter().flat_map(|p| &p.symbols).map(|s| s.function).filter(|id| *id != 0);
        let max = self.object_ids().into_iter().chain(links).filter(|id| crate::objectid::client_of(*id) == self.client).filter_map(crate::objectid::given_counter).max();
        self.next_id = self.next_id.max(max.map_or(0, |m| m + 1));
        // Client 0 skips the ids reserved for subprojects: a working copy that took one
        // out keeps no counter of client 0 in the files.
        if self.client == 0 {
            self.next_id = self.next_id.max(self.subprojects.reserved_end());
        }
    }

    /// Moves the numbers older files keep on their wires onto points placed for them
    /// ([`ConnDef::hidden`]), one in the middle of each numbered wire; the next
    /// renumbering leaves one per connection (plan 2.20, PR 4). The pages of revisions,
    /// their projects and inactive options too: the point of a wire has the same ID in all of
    /// them, so that a revision still equals the pages it was made of, and on every computer
    /// and in every branch that opens the file ([`crate::objectid::derived`]).
    fn migrate_wire_numbers(&mut self) {
        let legacy = |pg: &Page| pg.wires.iter().any(Wire::has_legacy_number);
        let kept = || self.revisions.iter().any(|r| r.pages.0.iter().any(legacy) || r.project.0.pages.iter().any(legacy));
        if !self.whole_pages().any(legacy) && !kept() {
            return;
        }
        let mut ids = PointIds { used: self.object_ids().into_iter().collect(), ..Default::default() };
        let mut pages = std::mem::take(&mut self.pages);
        let mut options = std::mem::take(&mut self.model_options);
        let mut revisions = std::mem::take(&mut self.revisions);
        for pg in &mut pages {
            self.migrate_page_numbers(pg, &mut ids);
        }
        for pg in options.switched_off_pages_mut() {
            self.migrate_page_numbers(pg, &mut ids);
        }
        for r in revisions.iter_mut().filter(|r| r.pages.0.iter().any(legacy)) {
            std::sync::Arc::make_mut(&mut r.pages.0).iter_mut().for_each(|pg| self.migrate_page_numbers(pg, &mut ids));
        }
        for r in revisions.iter_mut().filter(|r| r.project.0.pages.iter().any(legacy)) {
            std::sync::Arc::make_mut(&mut r.project.0).pages.iter_mut().for_each(|pg| self.migrate_page_numbers(pg, &mut ids));
        }
        (self.pages, self.model_options, self.revisions) = (pages, options, revisions);
    }

    /// [`Project::migrate_wire_numbers`] of one page. A wire whose line holds a point placed
    /// for its number already (a clip or file that kept the point and wrote the number on
    /// the wire) gives that point its number instead, and its ID to the revisions.
    #[allow(deprecated)]
    fn migrate_page_numbers(&mut self, pg: &mut Page, ids: &mut PointIds) {
        // The first point placed for a number on each line.
        let mut placed: BTreeMap<u64, usize> = BTreeMap::new();
        for (i, c) in pg.conn_defs.iter().enumerate().filter(|(_, c)| c.hidden) {
            let first = placed.entry(c.line).or_insert(i);
            if c.id < pg.conn_defs[*first].id {
                *first = i;
            }
        }
        for w in pg.wires.iter_mut().filter(|w| w.has_legacy_number()) {
            if !w.number.is_empty() {
                let number = std::mem::take(&mut w.number);
                match placed.get(&w.id) {
                    Some(&i) => {
                        let c = &mut pg.conn_defs[i];
                        (c.number, c.fixed) = (number, w.number_fixed);
                        ids.of_wire.entry((pg.id, w.id)).or_insert(c.id);
                    }
                    None => {
                        let PointIds { of_wire, used } = &mut *ids;
                        let id = *of_wire.entry((pg.id, w.id)).or_insert_with(|| crate::objectid::derived(w.id).filter(|id| used.insert(*id)).unwrap_or_else(|| self.new_id()));
                        pg.conn_defs.push(ConnDef { id, pos: w.at_share(0.5), line: w.id, t: 0.5, hidden: true, fixed: w.number_fixed, number, ..Default::default() });
                    }
                }
            }
            w.number_fixed = false;
        }
    }

    /// Converts single part assignments of older files to part lists; old generic
    /// part numbers are mapped onto the catalog ("CT-9A-24DC" → "GEN.CT-9A-24DC").
    fn migrate_part_assignments(&mut self) {
        let catalog = openecraft_parts::default_catalog();
        let mut remapped = Vec::new();
        for dev in self.devices.values_mut() {
            let legacy = std::mem::take(&mut dev.part);
            if legacy.is_empty() || !dev.parts.is_empty() {
                continue;
            }
            let gen = format!("GEN.{legacy}");
            let number = if catalog.iter().any(|p| p.number == gen) {
                remapped.push((legacy.clone(), gen.clone()));
                gen
            } else {
                legacy
            };
            dev.parts.push(PartRef { number, count: 1, total:false, ..Default::default() });
        }
        for (old, new) in remapped {
            self.parts.retain(|p| p.number != old);
            if !self.parts.iter().any(|p| p.number == new) {
                if let Some(p) = catalog.iter().find(|p| p.number == new) {
                    self.parts.push(p.clone());
                }
            }
        }
    }

    /// All device tags used in the project.
    pub fn all_tags(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .pages
            .iter()
            .flat_map(|pg| pg.symbols.iter())
            .filter(|s| !s.tag.is_empty() && !s.is_shield_point())
            .map(|s| s.tag.clone())
            .collect();
        v.sort_by(|a, b| natural_cmp(a, b));
        v.dedup();
        v
    }

    /// Device tags in use apart from the placed symbols, cables and harnesses: devices
    /// of the device list, items of the cabinet layouts, terminal strips, plugs and PLC
    /// cards without placed functions and the symbols of inactive options. The row of a plug
    /// that holds only its counterpart (`PlugData::mate`) names no device: it is left when the
    /// plug is deleted, and the counterpart reports the plug as gone (`plugs::problems`).
    pub fn unplaced_tags(&self) -> impl Iterator<Item = &str> {
        let off = self.pages.iter().flat_map(|pg| &pg.switched_off).flat_map(|s| s.item.symbols()).map(|s| s.tag.as_str());
        self.tags_beside_pages().chain(off.filter(|t| !t.is_empty()))
    }

    /// The tags of [`Project::unplaced_tags`] that no page of the project holds: without its switched-off symbols.
    pub(crate) fn tags_beside_pages(&self) -> impl Iterator<Item = &str> {
        let off = self.model_options.held_items().flat_map(|item| item.symbols()).map(|s| s.tag.as_str());
        self.devices
            .keys()
            .chain(self.strips.keys())
            .chain(self.plugs.iter().filter(|(_, d)| !d.order.is_empty() || d.definition.is_some()).map(|(t, _)| t))
            .chain(self.plc_cards.keys())
            .map(String::as_str)
            .chain(self.layout.enclosures.iter().flat_map(|e| e.items.iter()).map(|i| i.tag.as_str()))
            .chain(self.layout.enclosures.iter().map(|e|e.device_tag.as_str()))
            .chain(off)
            .filter(|t| !t.is_empty())
    }

    pub fn cable(&self, tag: &str) -> Option<&Cable> {
        self.cables.iter().find(|c| c.tag == tag)
    }
}

