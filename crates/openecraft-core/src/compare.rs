//! Comparing two states of a project and taking differences over: another project
//! file or a revision: a release or a checkpoint keeps the whole project, a revision released
//! before #1178 its pages only.
//! Elements are matched by id (pages, cables, enclosures) or by name (devices,
//! parts, potentials, strips, plugs, PLC cards); everything else is compared per
//! section.

use crate::model::config::ConfigInstance;
use crate::model::structure::StructureSegment;
use crate::model::report_blocks::ReportBlock;
use crate::model::{natural_cmp, ByDevice, Page, Project};
use crate::revision::{ChangeKind, Snapshot};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
pub use crate::model::compare::Stored;

pub mod changes;
pub mod matching;

/// The project as a revision keeps it: without revisions and review.
pub fn stored_copy(prj: &Project) -> Project {
    let mut copy = prj.clone();
    copy.revisions.clear();
    copy.baselines.clear();
    copy.review = Default::default();
    copy.inspection = Default::default();
    copy
}

/// The project revision `i` keeps ([`crate::revision::Revision::project`]): of its release or of
/// the checkpoint; none for a revision released before #1178, a draft and one in review.
pub fn kept_project(prj: &Project, i: usize) -> Option<Arc<Project>> {
    prj.revisions.get(i).filter(|r| !r.project.is_default()).map(|r| r.project.0.clone())
}

/// The project as it was at revision `i`: the project it keeps ([`kept_project`]), otherwise the
/// project with the pages of the revision (its devices, parts and settings are then the ones of
/// now).
pub fn at_revision(prj: &Project, i: usize) -> Option<Arc<Project>> {
    let r = prj.revisions.get(i)?;
    Some(kept_project(prj, i).unwrap_or_else(|| Arc::new(with_revision_pages(prj, &r.pages))))
}

/// The changes of the project since revision `i` that are not on its pages: devices, terminal
/// strips, plugs, PLC cards, cables, harnesses, enclosures, parts, potentials, connection
/// classes and settings (steps 1 to 5 of [`changes::changes`]; the pages are
/// [`crate::revision::pending_since`]). None for a revision without a project of its own
/// ([`kept_project`]).
pub fn since_revision(prj: &Project, i: usize) -> Vec<changes::ObjectChange> {
    let Some(old) = kept_project(prj, i) else { return Vec::new() };
    (1..changes::STEPS.len()).flat_map(|k| changes::step(&old, prj, k)).collect()
}

/// The project with the pages of revision `i` (for comparing with a revision).
pub fn with_revision_pages(prj: &Project, pages: &Snapshot) -> Project {
    let mut copy = stored_copy(prj);
    copy.pages = pages.0.as_ref().clone();
    // The snapshot holds its property values as text; the rows of the pages now are not its.
    let ids: BTreeSet<u64> = copy.pages.iter().flat_map(|p| std::iter::once(p.id).chain(crate::options::item_ids(p))).collect();
    copy.property_rows.remove_where(|o| ids.contains(&o));
    copy
}

/// Parts of the project compared as a whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    Info,
    WireNumbering,
    Wires,
    Layout,
    PlcHardware,
    Symbols,
    Forms,
    ReportBlocks,
    Configuration,
    Marking,
    Fluid,
    Process,
    Languages,
    Structures,
    PageTemplates,
    PageTypes,
    Scripts,
    NumberingSchemes,
    ComparisonSchemes,
    WorkflowBundles,
    MemberNumberings,
    DesignationSchemes,
    PartsImportSchemes,
    CollectedFiles,
    Macros,
    MacroUpdateSchemes,
    Records,
    Layers,
    Workflow,
    Standards,
}

impl Section {
    const ALL: [Section; 30] = [
        Section::Info,
        Section::WireNumbering,
        Section::Wires,
        Section::Layout,
        Section::PlcHardware,
        Section::Symbols,
        Section::Forms,
        Section::ReportBlocks,
        Section::Configuration,
        Section::Marking,
        Section::Fluid,
        Section::Process,
        Section::Languages,
        Section::Structures,
        Section::PageTemplates,
        Section::PageTypes,
        Section::Scripts,
        Section::NumberingSchemes,
        Section::ComparisonSchemes,
        Section::WorkflowBundles,
        Section::MemberNumberings,
        Section::DesignationSchemes,
        Section::PartsImportSchemes,
        Section::CollectedFiles,
        Section::Macros,
        Section::MacroUpdateSchemes,
        Section::Records,
        Section::Layers,
        Section::Workflow,
        Section::Standards,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Section::Info => tr("Project properties"),
            Section::WireNumbering => tr("Wire numbering"),
            Section::Wires => tr("Wire colours and cross-sections"),
            Section::Layout => tr("Panel layout settings"),
            Section::PlcHardware => tr("PLC hardware"),
            Section::Symbols => tr("Project symbols"),
            Section::Forms => tr("Title blocks and report forms"),
            Section::ReportBlocks => tr("Report blocks"),
            Section::Configuration => tr("Configurator"),
            Section::Marking => tr("Marking"),
            Section::Fluid => tr("Fluid power settings"),
            Section::Process => tr("PCT loops"),
            Section::Languages => tr("Languages and dictionary"),
            Section::Structures => tr("Structure identifiers"),
            Section::PageTemplates => tr("Page templates"),
            Section::PageTypes => tr("Page types"),
            Section::Scripts => tr("Stored scripts"),
            Section::NumberingSchemes => tr("Numbering schemes of the library items"),
            Section::ComparisonSchemes => tr("Comparison schemes"),
            Section::WorkflowBundles => tr("Workflow bundles"),
            Section::MemberNumberings => tr("Numbering schemes of terminals and pins"),
            Section::DesignationSchemes => tr("Numbering schemes of wires and devices"),
            Section::PartsImportSchemes => tr("Import schemes of parts"),
            Section::CollectedFiles => tr("Collected files"),
            Section::Macros => tr("Macros"),
            Section::MacroUpdateSchemes => tr("Update schemes of macros"),
            Section::Records => tr("Records of plugins"),
            Section::Layers => tr("Layers"),
            Section::Workflow => tr("Approvers"),
            Section::Standards => tr("Standards"),
        }
    }

    fn same(self, a: &Project, b: &Project) -> bool {
        match self {
            Section::Info => info_without_settings(a) == info_without_settings(b),
            Section::WireNumbering => a.wire_numbering == b.wire_numbering,
            Section::Wires => wires(a) == wires(b),
            Section::Layout => layout_settings(a) == layout_settings(b),
            // The IDs of the bus systems and stations are each project's own: compared by name.
            Section::PlcHardware => a.plc.by_name() == b.plc.by_name(),
            Section::Symbols => a.symbols == b.symbols,
            Section::Forms => a.forms == b.forms,
            Section::ReportBlocks => same_blocks(a, b),
            Section::Configuration => a.configuration == b.configuration,
            Section::Marking => a.marking == b.marking,
            Section::Fluid => a.fluid == b.fluid,
            Section::Process => a.pct_loops == b.pct_loops,
            Section::Languages => a.languages == b.languages,
            Section::Structures => a.structures.same_content(&b.structures),
            Section::PageTemplates => a.page_templates == b.page_templates,
            Section::PageTypes => a.page_types == b.page_types,
            Section::Scripts => a.scripts == b.scripts,
            Section::NumberingSchemes => a.numbering_schemes == b.numbering_schemes,
            Section::ComparisonSchemes => a.comparison_schemes == b.comparison_schemes,
            Section::WorkflowBundles => a.scheme_bundles == b.scheme_bundles,
            Section::MemberNumberings => a.member_numberings == b.member_numberings,
            Section::DesignationSchemes => a.designation_schemes == b.designation_schemes,
            Section::PartsImportSchemes => a.parts_import_schemes == b.parts_import_schemes,
            Section::CollectedFiles => a.collected_files == b.collected_files,
            Section::Macros => a.component_classes == b.component_classes,
            Section::MacroUpdateSchemes => a.macro_update_schemes == b.macro_update_schemes,
            Section::Records => a.record_kinds == b.record_kinds && a.records == b.records,
            Section::Layers => a.layers == b.layers && a.line_types == b.line_types && a.default_layers == b.default_layers,
            Section::Workflow => a.workflow == b.workflow,
            Section::Standards => a.standards == b.standards,
        }
    }

    fn take(self, to: &mut Project, from: &Project) {
        match self {
            Section::Info => {
                // The settings belong to the wires section: `to` keeps its own.
                let kept: Vec<(String, String)> = to.info.properties.iter().filter(|(k, _)| is_setting(k)).map(|(k, v)| (k.clone(), v.clone())).collect();
                to.info = crate::properties::info_with_rows(from).into_owned();
                to.info.properties.retain(|k, _| !is_setting(k));
                to.info.properties.extend(kept);
                to.property_rows.remove_where(|o| o == 0);
                to.move_values_to_rows();
            }
            Section::WireNumbering => to.wire_numbering = from.wire_numbering.clone(),
            Section::Wires => {
                to.wire_defaults = from.wire_defaults.clone();
                to.wire_colors = from.wire_colors;
                to.wire_settings = from.wire_settings.clone();
                let values = crate::settings::project_values(from);
                for d in crate::settings::defs() {
                    let _ = crate::settings::set(to, &d.key, values.get(&d.key).map_or("", String::as_str));
                }
            }
            Section::Layout => {
                let enclosures = std::mem::take(&mut to.layout.enclosures);
                to.layout = layout_settings(from);
                to.layout.enclosures = enclosures;
                // Its lists name devices by the tags: the ids of `from` name others here.
                to.bind_devices_of("layout");
            }
            Section::PlcHardware => {
                // The IDs belong to `to`: a bus system or station it has keeps its ID, a new one gets its own (`from` may be another project).
                let mut hw = from.plc.by_name();
                for n in &mut hw.networks {
                    n.id = match to.plc.bus_id(&n.name) {
                        0 => to.new_id(),
                        id => id,
                    };
                }
                for c in &mut hw.configurations {
                    c.id = match to.plc.configuration(&c.name) {
                        Some(old) => old.id,
                        None => to.new_id(),
                    };
                }
                for s in &mut hw.stations {
                    s.id = match to.plc.station_id(&s.name) {
                        0 => to.new_id(),
                        id => id,
                    };
                }
                for p in &mut hw.ports {
                    p.id = match to.plc.port_of(&p.device, &p.name) {
                        Some(old) => old.id,
                        None => to.new_id(),
                    };
                }
                hw.resolve_own_names();
                // The cards of `to` stay on the stations of their names.
                to.plc_cards = to.plc.cards_named(&to.plc_cards);
                hw.resolve_cards(&mut to.plc_cards);
                to.plc = hw;
                // Racks come without IDs, the cards name them by number.
                to.settle_racks();
                // The cables of the bus connections by their tags too.
                to.bind_devices_of("plc");
            }
            Section::Symbols => to.symbols = from.symbols.clone(),
            Section::Forms => to.forms = from.forms.clone(),
            Section::ReportBlocks => {
                // The pages of `to` belong to its blocks by their IDs, which are others in another project.
                let used = used_ids(to);
                let mut blocks = from.report_blocks.clone();
                for b in &mut blocks {
                    b.id = match block_here(to, from, b.id, &b.name) {
                        Some(id) => id,
                        None if b.id != 0 && !used.contains(&b.id) && given(to, b.id) => b.id,
                        None => to.new_id(),
                    };
                }
                to.report_blocks = blocks;
                to.settle_report_blocks();
            }
            Section::Configuration => {
                take_configurations(to, from, &[]);
            }
            Section::Marking => to.marking = from.marking.clone(),
            Section::Fluid => {
                to.fluid = from.fluid.clone();
                to.bind_devices_of("fluid");
            }
            Section::Process => {
                to.pct_loops = from.pct_loops.clone();
                to.bind_devices_of("pct_loops");
            }
            Section::Languages => to.languages = from.languages.clone(),
            Section::Structures => {
                // The ids belong to `to`: an identifier it has keeps its id, a new one gets its own (`from` may be another project),
                // and a row only `to` has stays, undefined, until nothing needs it.
                let old = std::mem::take(&mut to.structures.segments);
                to.structures = from.structures.clone();
                for s in &mut to.structures.segments {
                    s.id = old.iter().find(|o| o.aspect == s.aspect && o.identifier == s.identifier).map_or(0, |o| o.id);
                }
                for o in old {
                    if !to.structures.segments.iter().any(|s| s.aspect == o.aspect && s.identifier == o.identifier) {
                        to.structures.segments.push(StructureSegment { sort_key: String::new(), ..o.undefined() });
                    }
                }
                to.structures.sort();
                to.fix_next_id();
                to.sync_structure_ids();
            }
            Section::PageTemplates => to.page_templates = from.page_templates.clone(),
            Section::PageTypes => to.page_types = from.page_types.clone(),
            Section::Scripts => to.scripts = from.scripts.clone(),
            Section::NumberingSchemes => to.numbering_schemes = from.numbering_schemes.clone(),
            Section::ComparisonSchemes => to.comparison_schemes = from.comparison_schemes.clone(),
            Section::WorkflowBundles => to.scheme_bundles = from.scheme_bundles.clone(),
            Section::MemberNumberings => to.member_numberings = from.member_numberings.clone(),
            Section::DesignationSchemes => to.designation_schemes = from.designation_schemes.clone(),
            Section::PartsImportSchemes => to.parts_import_schemes = from.parts_import_schemes.clone(),
            Section::CollectedFiles => to.collected_files = from.collected_files.clone(),
            Section::Macros => to.component_classes = from.component_classes.clone(),
            Section::MacroUpdateSchemes => to.macro_update_schemes = from.macro_update_schemes.clone(),
            Section::Records => {
                to.record_kinds = from.record_kinds.clone();
                // `from` may be another project, whose ids name other objects here.
                let here = std::mem::take(&mut to.records);
                let used: BTreeSet<u64> = to.object_ids().into_iter().collect();
                for (id, record) in &from.records {
                    let mut new = *id;
                    // A new ID may be that of another record of `from`, which would take this one's place.
                    while used.contains(&new) && !here.contains_key(&new) || new != *id && from.records.contains_key(&new) {
                        new = to.new_id();
                    }
                    to.records.insert(new, record.clone());
                }
            }
            Section::Layers => {
                to.layers = from.layers.clone();
                to.line_types = from.line_types.clone();
                to.default_layers = from.default_layers.clone();
            }
            Section::Workflow => to.workflow = from.workflow.clone(),
            Section::Standards => to.standards = from.standards.clone(),
        }
    }
}

/// The report blocks but for their hidden IDs, which are each project's own.
fn same_blocks(a: &Project, b: &Project) -> bool {
    let unlinked = |prj: &Project| -> Vec<ReportBlock> { prj.report_blocks.iter().map(|b| ReportBlock { id: 0, ..b.clone() }).collect() };
    a.report_blocks == b.report_blocks || unlinked(a) == unlinked(b)
}

/// The ID of the report block of `to` that the block `id` named `name` of `from` is: in another state of the same
/// project the one of its ID, which may have been renamed since; in another project, whose IDs name others here, the
/// one of its name.
fn block_here(to: &Project, from: &Project, id: u64, name: &str) -> Option<u64> {
    let has = |prj: &Project, id: u64| prj.report_blocks.iter().any(|b| b.id == id);
    let same = !to.info.id.is_empty() && to.info.id == from.info.id;
    if same && has(to, id) {
        return Some(id);
    }
    to.report_blocks.iter().find(|b| b.name == name && !(same && has(from, b.id))).map(|b| b.id)
}

/// `to` will not give `id` later: it is of another client, or below the counter of its own.
fn given(to: &Project, id: u64) -> bool {
    crate::objectid::client_of(id) != to.client || crate::objectid::given_counter(id).is_none_or(|n| n < to.next_id.max(to.id_floor.0))
}

/// Whether `a` and `b`, of the same id, are one configuration, renamed or moved at most: in another project the id
/// can be that of any other. Two without structure identifiers are told by their names alone.
fn same_configuration(a: &ConfigInstance, b: &ConfigInstance) -> bool {
    let placed = a.structure.values().any(|v| !v.is_empty());
    a.macro_name == b.macro_name && (a.name == b.name || placed && a.structure == b.structure)
}

/// The same for one that has another id here, taken before.
fn equal_configuration(a: &ConfigInstance, b: &ConfigInstance) -> bool {
    (&a.macro_name, &a.name, &a.structure) == (&b.macro_name, &b.name, &b.structure)
}

/// Takes the configurator over. Returns the ids the configurations of `from` have in `to`: one that `to` has keeps its
/// id there, also when it had to get another one before; the others get a free one where theirs is taken.
/// An id that a page of a configuration replaced before still names is taken too, unless `from` has a page like it: its
/// configuration comes back. The pages `taken` now name those of `from`.
fn take_configurations(to: &mut Project, from: &Project, taken: &[u64]) -> BTreeMap<u64, u64> {
    let mut here = std::mem::take(&mut to.configuration.instances);
    let mut used: BTreeSet<u64> = to.object_ids().into_iter().chain(here.iter().map(|h| h.id)).collect();
    let named: Vec<(&Page, u64)> = to.whole_pages().filter(|p| !taken.contains(&p.id)).filter_map(|p| Some((p, p.made_by.as_ref()?.instance))).collect();
    let theirs: BTreeMap<u64, &Page> = from.whole_pages().map(|p| (p.id, p)).collect();
    let back: BTreeSet<u64> = named.iter().filter(|(p, _)| theirs.get(&p.id) == Some(p)).map(|(_, id)| *id).collect();
    used.extend(named.into_iter().map(|(_, id)| id).filter(|id| !back.contains(id)));
    let mut configuration = from.configuration.clone();
    let mut ids: BTreeMap<u64, u64> = BTreeMap::new();
    let mut kept = BTreeSet::new();
    for i in &configuration.instances {
        if let Some(k) = here.iter().position(|h| h.id == i.id && same_configuration(h, i)) {
            ids.insert(i.id, here.remove(k).id);
            kept.insert(i.id);
        }
    }
    for i in &configuration.instances {
        if ids.contains_key(&i.id) {
            continue;
        }
        let new = match here.iter().position(|h| equal_configuration(h, i)) {
            Some(k) => here.remove(k).id,
            None if !used.contains(&i.id) => i.id,
            None => std::iter::repeat_with(|| to.new_id()).find(|id| !used.contains(id) && from.configuration.instance(*id).is_none()).unwrap_or_default(),
        };
        used.insert(new);
        ids.insert(i.id, new);
    }
    for i in &mut configuration.instances {
        // Of another project the section is one of the same number, or none.
        let number = |prj: &Project| prj.sections.iter().find(|s| s.id == i.section).map(|s| s.number.clone());
        if !kept.contains(&i.id) && (number(from).is_none() || number(from) != number(to)) {
            i.section = 0;
        }
        i.id = ids[&i.id];
    }
    to.configuration = configuration;
    to.fix_next_id();
    ids
}

fn is_setting(key: &str) -> bool {
    crate::settings::defs().any(|d| d.key == key)
}

/// The project properties without the settings, which the wires section compares.
fn info_without_settings(prj: &Project) -> crate::model::ProjectInfo {
    let mut info = crate::properties::info_with_rows(prj).into_owned();
    info.properties.retain(|k, _| !is_setting(k));
    info
}

/// The wires section; the settings by their project values, which hold the field older
/// versions kept `warn_moved` in.
fn wires(prj: &Project) -> (&crate::model::potentials::WireDefaults, bool, crate::model::WireSettings, crate::model::properties::Values) {
    (&prj.wire_defaults, prj.wire_colors, crate::model::WireSettings { warn_moved: false, ..prj.wire_settings.clone() }, crate::settings::project_values(prj))
}

fn layout_settings(prj: &Project) -> crate::panel::Layout {
    crate::panel::Layout { enclosures: Default::default(), ..prj.layout.clone() }
}

/// An element that differs.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Item {
    Page(u64),
    PageOrder,
    Device(String),
    Part(String),
    Potential(String),
    ConnectionClass(String),
    Cable(u64),
    Harness(u64),
    Enclosure(u64),
    Strip(String),
    Plug(String),
    PlcCard(String),
    Section(Section),
}

impl Item {
    /// Kind of element, e.g. "Device".
    pub fn kind_title(&self) -> &'static str {
        match self {
            Item::Page(_) | Item::PageOrder => tr("Page"),
            Item::Device(_) => tr("Device"),
            Item::Part(_) => tr("Part"),
            Item::Potential(_) => tr("Potential"),
            Item::ConnectionClass(_) => tr("Connection class"),
            Item::Cable(_) => tr("Cable"),
            Item::Harness(_) => tr("Harness"),
            Item::Enclosure(_) => tr("Enclosure"),
            Item::Strip(_) => tr("Terminal strip"),
            Item::Plug(_) => tr("Plug"),
            Item::PlcCard(_) => tr("PLC card"),
            Item::Section(_) => tr("Settings"),
        }
    }
}

/// A difference of the current project (`Added`: only in the current project,
/// `Removed`: only in the other one) with a name and details.
#[derive(Clone, Debug, PartialEq)]
pub struct Difference {
    pub item: Item,
    pub kind: ChangeKind,
    pub name: String,
    pub details: Vec<String>,
}

fn keyed<T: PartialEq>(
    current: &[T],
    other: &[T],
    key: impl Fn(&T) -> String,
    item: impl Fn(String) -> Item,
    out: &mut Vec<Difference>,
) {
    for c in current {
        let k = key(c);
        match other.iter().find(|o| key(o) == k) {
            None => out.push(Difference { item: item(k.clone()), kind: ChangeKind::Added, name: k, details: Vec::new() }),
            Some(o) if o != c => out.push(Difference { item: item(k.clone()), kind: ChangeKind::Modified, name: k, details: Vec::new() }),
            Some(_) => {}
        }
    }
    for o in other.iter().filter(|o| !current.iter().any(|c| key(c) == key(o))) {
        let k = key(o);
        out.push(Difference { item: item(k.clone()), kind: ChangeKind::Removed, name: k, details: Vec::new() });
    }
}

fn mapped<T: PartialEq>(current: &ByDevice<T>, other: &ByDevice<T>, item: impl Fn(String) -> Item, out: &mut Vec<Difference>) {
    let keys: BTreeSet<&String> = current.keys().chain(other.keys()).collect();
    for k in keys {
        let kind = match (current.get(k), other.get(k)) {
            (Some(_), None) => ChangeKind::Added,
            (None, Some(_)) => ChangeKind::Removed,
            (Some(a), Some(b)) if a != b => ChangeKind::Modified,
            _ => continue,
        };
        out.push(Difference { item: item(k.clone()), kind, name: k.clone(), details: Vec::new() });
    }
}

pub fn page_name(pg: &Page) -> String {
    let name = crate::structure::page_full_name(pg);
    if pg.description.is_empty() {
        name
    } else {
        format!("{name} {}", pg.description)
    }
}

/// Differences of `current` to `other`.
pub fn diff(current: &Project, other: &Project) -> Vec<Difference> {
    let mut out = Vec::new();
    let (o, c) = (crate::properties::pages_with_rows(other), crate::properties::pages_with_rows(current));
    for pc in crate::revision::compare(&*crate::line::with_shown_cores(other, &o), &*crate::line::with_shown_cores(current, &c)) {
        let page = current.pages.iter().chain(other.pages.iter()).find(|p| p.id == pc.page_id);
        let whole = pc.changes.iter().find(|c| c.what == "Page" && c.kind != ChangeKind::Modified);
        let kind = whole.map(|c| c.kind).unwrap_or(ChangeKind::Modified);
        let details = if whole.is_some() {
            Vec::new()
        } else {
            pc.changes.iter().map(|c| format!("{} {} {}", tr(c.what), c.kind.title(), c.label).trim().to_string()).collect()
        };
        out.push(Difference { item: Item::Page(pc.page_id), kind, name: page.map(page_name).unwrap_or(pc.name), details });
    }
    // Pages in another order.
    let order = |p: &Project| p.pages.iter().map(|pg| pg.id).filter(|id| current.pages.iter().any(|c| c.id == *id) && other.pages.iter().any(|o| o.id == *id)).collect::<Vec<_>>();
    if order(current) != order(other) && !out.iter().any(|d| matches!(d.item, Item::Page(_))) {
        out.push(Difference { item: Item::PageOrder, kind: ChangeKind::Modified, name: tr("Page order").into(), details: Vec::new() });
    }
    mapped(&crate::properties::devices_with_rows(current), &crate::properties::devices_with_rows(other), Item::Device, &mut out);
    keyed(&current.parts, &other.parts, |p| p.number.clone(), Item::Part, &mut out);
    keyed(&current.potentials, &other.potentials, |p| p.name.clone(), Item::Potential, &mut out);
    keyed(&current.connection_classes, &other.connection_classes, |c| c.name.clone(), Item::ConnectionClass, &mut out);
    let cable = |prj: &Project, id: u64| prj.cables.iter().find(|c| c.id == id).map(|c| c.tag.clone()).unwrap_or_default();
    let mut ids = Vec::new();
    keyed(&crate::properties::cables_with_rows(current), &crate::properties::cables_with_rows(other), |c| c.id.to_string(), |k| Item::Cable(k.parse().unwrap_or(0)), &mut ids);
    keyed(&current.harnesses, &other.harnesses, |h| h.id.to_string(), |k| Item::Harness(k.parse().unwrap_or(0)), &mut ids);
    keyed(current.layout.enclosures.as_arcs(), other.layout.enclosures.as_arcs(), |e| e.id.to_string(), |k| Item::Enclosure(k.parse().unwrap_or(0)), &mut ids);
    for mut d in ids {
        d.name = match d.item {
            Item::Cable(id) => Some(cable(current, id)).filter(|t| !t.is_empty()).unwrap_or_else(|| cable(other, id)),
            Item::Harness(id) => current.harnesses.iter().chain(other.harnesses.iter()).find(|h| h.id == id).map(|h| h.tag.clone()).unwrap_or_default(),
            Item::Enclosure(id) => current.layout.enclosures.iter().chain(other.layout.enclosures.iter()).find(|e| e.id == id).map(|e| e.name.clone()).unwrap_or_default(),
            _ => d.name,
        };
        out.push(d);
    }
    mapped(&current.strips, &other.strips, Item::Strip, &mut out);
    mapped(&current.plugs, &other.plugs, Item::Plug, &mut out);
    mapped(&current.plc.cards_named(&current.plc_cards), &other.plc.cards_named(&other.plc_cards), Item::PlcCard, &mut out);
    for s in Section::ALL {
        if !s.same(current, other) {
            out.push(Difference { item: Item::Section(s), kind: ChangeKind::Modified, name: s.title().into(), details: Vec::new() });
        }
    }
    out.sort_by(|a, b| {
        item_rank(&a.item).cmp(&item_rank(&b.item)).then_with(|| page_pos(current, other, &a.item).cmp(&page_pos(current, other, &b.item))).then_with(|| natural_cmp(&a.name, &b.name))
    });
    out
}

fn item_rank(item: &Item) -> u8 {
    match item {
        Item::Page(_) | Item::PageOrder => 0,
        Item::Device(_) => 1,
        Item::Part(_) => 2,
        Item::Potential(_) | Item::ConnectionClass(_) => 3,
        Item::Cable(_) => 4,
        Item::Harness(_) => 5,
        Item::Enclosure(_) => 6,
        Item::Strip(_) => 7,
        Item::Plug(_) => 8,
        Item::PlcCard(_) => 9,
        Item::Section(_) => 10,
    }
}

fn page_pos(current: &Project, other: &Project, item: &Item) -> usize {
    let Item::Page(id) = item else { return 0 };
    current.pages.iter().position(|p| p.id == *id).or_else(|| other.pages.iter().position(|p| p.id == *id)).unwrap_or(usize::MAX)
}

/// A page's id and those of its items, the drawn ones without loading them.
fn page_ids(pg: &Page) -> Vec<u64> {
    std::iter::once(pg.id).chain(crate::options::item_ids(pg)).collect()
}

/// Every object id in use (those of `Project::object_ids`).
fn used_ids(prj: &Project) -> BTreeSet<u64> {
    prj.pages.iter().flat_map(page_ids).chain(prj.ids_off_pages()).collect()
}

/// Further placements whose function is not on their page, and the functions of the pages taken.
#[derive(Default)]
struct Links {
    /// The id a symbol of a taken page has now, by its id in the other project.
    symbols: BTreeMap<u64, u64>,
    /// Placements by their id now, with the id of their function in the other project.
    away: Vec<(u64, u64)>,
    /// The strips taken, whose jumpers name the symbols by their ids in the other project.
    strips: Vec<String>,
    /// The cables taken (ids), whose cores name the symbols by their ids in the other project.
    cables: Vec<u64>,
    /// The harnesses taken (ids), whose single wires name symbols by ids in the other project.
    harnesses: Vec<u64>,
    /// Whether a page was taken: its symbols, wires, connection and cable definitions name devices and cables
    /// by the ids of the other project.
    pages: bool,
    /// The pages taken (their ids now) that a configuration generated.
    generated: Vec<u64>,
    /// The ids the configurations of the other project have now, when the configurator was taken.
    configurations: Option<BTreeMap<u64, u64>>,
}

impl Links {
    /// Points the placements to their functions once all pages are taken; one whose function did not
    /// come along keeps its data as a function of its own.
    fn finish(self, to: &mut Project, from: &Project) {
        // The devices and cables of the pages taken by their tags, once for all of them.
        if self.pages {
            to.bind_devices_of("pages");
        }
        // A page whose configuration is not here becomes one drawn by hand, like a copied one: another
        // configuration can have its id.
        for page in to.pages.iter_mut().filter(|p| self.generated.contains(&p.id)) {
            let theirs = page.made_by.as_ref().map_or(0, |by| by.instance);
            let id = match &self.configurations {
                Some(ids) => ids.get(&theirs).copied(),
                None => from.configuration.instance(theirs).and_then(|i| {
                    let here = &to.configuration;
                    let kept = here.instance(theirs).filter(|h| same_configuration(h, i));
                    kept.or_else(|| here.instances.iter().find(|h| equal_configuration(h, i))).map(|h| h.id)
                }),
            };
            match id {
                Some(id) => page.renumber_configuration(id),
                None => page.drop_provenance(),
            }
        }
        for tag in &self.strips {
            if let Some(data) = to.strips.get_mut(tag.as_str()) {
                data.links = crate::model::jumper_links::remapped(&data.links, |id| Some(self.symbols.get(&id).copied().unwrap_or(id)));
            }
        }
        for c in to.cables.iter_mut().filter(|c| self.cables.contains(&c.id)) {
            c.remap_connections(|id| Some(self.symbols.get(&id).copied().unwrap_or(id)));
        }
        if !self.cables.is_empty() {
            to.migrate_shields();
        }
        for h in to.harnesses.iter_mut().filter(|h| self.harnesses.contains(&h.id)) {
            h.remap_wires(|id| Some(self.symbols.get(&id).copied().unwrap_or(id)));
        }
        // A harness of an older file names its connections by text: they become members here.
        if !self.harnesses.is_empty() {
            crate::line::migrate_harnesses(to);
        }
        for &(id, function) in &self.away {
            let Some(s) = to.pages.iter_mut().filter(|p| p.symbols.iter().any(|s| s.id == id)).flat_map(|p| &mut p.symbols).find(|s| s.id == id) else { continue };
            s.function = self.symbols.get(&function).copied().unwrap_or(function);
            let linked = s.clone();
            if to.function_place(&linked).is_some() {
                continue;
            }
            if let Some(s) = to.pages.iter_mut().filter(|p| p.symbols.iter().any(|s| s.id == id)).flat_map(|p| &mut p.symbols).find(|s| s.id == id) {
                s.function = function;
                crate::placements::detach_lone(&mut [s], from, crate::properties::row_texts);
            }
        }
        if !self.away.is_empty() {
            to.move_values_to_rows();
        }
    }
}

/// Gives the objects of a page taken from another project new ids where they
/// are not to be kept (`keep`); each kept id is taken once.
fn renumber_page(prj: &mut Project, page: &mut Page, keep: &mut BTreeSet<u64>, links: &mut Links) {
    let old: Vec<u64> = page.symbols.iter().map(|s| s.id).collect();
    let on_page: BTreeSet<u64> = old.iter().copied().collect();
    let mut new = BTreeMap::new();
    let mut fresh = |id: &mut u64| {
        if !keep.remove(id) {
            let old = std::mem::replace(id, prj.new_id());
            new.insert(old, *id);
        }
    };
    fresh(&mut page.id);
    crate::options::item_ids_mut(page, fresh);
    for (&old, s) in old.iter().zip(&page.symbols) {
        links.symbols.insert(old, s.id);
        if s.is_placement() && !on_page.contains(&s.function) {
            links.away.push((s.id, s.function));
        }
    }
    crate::placements::remap(page, |id| new.get(&id).copied());
    // One deleted since names an item that is gone: not one that has its id now.
    let fresh: BTreeSet<u64> = new.values().copied().collect();
    page.renumber_macro_items(|id| new.get(&id).copied().unwrap_or(if fresh.contains(&id) { 0 } else { id }));
}

fn take_keyed<T: Clone>(to: &mut Vec<T>, from: &[T], key: impl Fn(&T) -> bool) {
    match (to.iter().position(&key), from.iter().find(|x| key(x))) {
        (Some(i), Some(x)) => to[i] = x.clone(),
        (Some(i), None) => {
            to.remove(i);
        }
        (None, Some(x)) => to.push(x.clone()),
        (None, None) => {}
    }
}

fn take_mapped<T: Clone>(to: &mut ByDevice<T>, from: &ByDevice<T>, key: &str) {
    match from.get(key) {
        Some(v) => {
            to.insert(key.to_string(), v.clone());
        }
        None => {
            to.remove(key);
        }
    }
}

/// Makes `item` of `to` equal to that of `from` (inserts, replaces or removes it).
pub fn take(to: &mut Project, from: &Project, item: &Item) {
    let mut links = Links::default();
    take_item(to, from, item, &mut links);
    links.finish(to, from);
}

fn take_item(to: &mut Project, from: &Project, item: &Item, links: &mut Links) {
    match item {
        Item::Page(id) => {
            let at = to.pages.iter().position(|p| p.id == *id);
            match (at, from.pages.iter().position(|p| p.id == *id)) {
                (Some(i), None) => {
                    to.pages.remove(i);
                }
                (at, Some(fi)) => {
                    // The values come as text and are moved into rows again below.
                    let mut page = crate::properties::pages_with_rows(from)[fi].clone();
                    if let Some(i) = at {
                        let old = &to.pages[i];
                        let gone: BTreeSet<u64> = page_ids(old).into_iter().collect();
                        to.property_rows.remove_where(|o| gone.contains(&o));
                    }
                    // The page keeps the ids of the page it replaces and those that are free
                    // and that `to` will not give later: of another client, or below the
                    // counter of its own (an item restored from a baseline keeps its id).
                    let used = used_ids(to);
                    let mut keep: BTreeSet<u64> = page_ids(&page).into_iter().filter(|id| !used.contains(id) && given(to, *id)).collect();
                    if let Some(i) = at {
                        keep.extend(page_ids(&to.pages[i]));
                    }
                    // Its report block as `to` has it; one only `from` has by its ID where that is free, else by its name.
                    if let Some(r) = page.report.as_mut().filter(|r| r.block_id != 0) {
                        let free = !used.contains(&r.block_id) && given(to, r.block_id);
                        r.block_id = block_here(to, from, r.block_id, &r.block).unwrap_or(if free { r.block_id } else { 0 });
                    }
                    // The options of `to` say what is in effect. What they switch off stays as `to` has it; a
                    // page that comes back brings it along.
                    page.fit_switched_off(&to.model_options, |item| at.is_none() && !used.contains(&item.id()) && given(to, item.id()));
                    if let Some(i) = at {
                        page.take_switched_off_items(&to.pages[i]);
                    }
                    renumber_page(to, &mut page, &mut keep, links);
                    // A shield of `from` whose id another cable of `to` has is no shield of it.
                    let cable = |prj: &Project, id: u64| prj.cables.iter().find(|c| c.shields.iter().any(|s| s.id == id)).map(|c| c.id);
                    page.map_shields(|id| if cable(to, id).is_some_and(|here| cable(from, id) != Some(here)) { 0 } else { id });
                    links.pages = true;
                    if page.made_by.as_ref().is_some_and(|by| by.instance != 0) {
                        links.generated.push(page.id);
                    }
                    match at {
                        Some(i) => to.pages[i] = page,
                        None => {
                            // After the page that precedes it in `from`.
                            let before = from.pages[..fi].iter().rev().find_map(|p| to.pages.iter().position(|t| t.id == p.id));
                            let i = before.map(|b| b + 1).unwrap_or(0);
                            to.pages.insert(i, page);
                        }
                    }
                    to.move_values_to_rows();
                }
                (None, None) => {}
            }
        }
        Item::PageOrder => {
            // Pages of both in the order of `from`; others stay behind their predecessor.
            let mut key = -1.0;
            let mut keys = BTreeMap::new();
            for pg in &to.pages {
                key = match from.pages.iter().position(|f| f.id == pg.id) {
                    Some(i) => i as f64,
                    None => key + 0.001,
                };
                keys.insert(pg.id, key);
            }
            to.pages.sort_by(|a, b| keys[&a.id].total_cmp(&keys[&b.id]));
        }
        Item::Device(k) => {
            if let Some(id) = to.device_id(k) {
                to.property_rows.remove_where(|o| o == id);
            }
            take_mapped(&mut to.devices, &crate::properties::devices_with_rows(from), k);
            to.move_values_to_rows();
        }
        Item::Part(k) => take_keyed(&mut to.parts, &from.parts, |p| p.number == *k),
        Item::Potential(k) => take_keyed(&mut to.potentials, &from.potentials, |p| p.name == *k),
        Item::ConnectionClass(k) => {
            take_keyed(&mut to.connection_classes, &from.connection_classes, |c| c.name == *k);
            // A class taken away leaves no wire referring to it.
            if to.connection_class(k).is_none() {
                to.rename_class_references(k, "");
            }
        }
        Item::Cable(id) => {
            to.property_rows.remove_where(|o| o == *id);
            take_keyed(&mut to.cables, &crate::properties::cables_with_rows(from), |c| c.id == *id);
            to.move_values_to_rows();
            links.cables.push(*id);
        }
        // Their devices by the tags: the ids of `from` name others here.
        Item::Harness(id) => {
            take_keyed(&mut to.harnesses, &from.harnesses, |h| h.id == *id);
            to.bind_devices_of("harnesses");
            links.harnesses.push(*id);
        }
        Item::Enclosure(id) => {
            take_keyed(to.layout.enclosures.as_arcs_mut(), from.layout.enclosures.as_arcs(), |e| e.id == *id);
            to.bind_devices_of("layout");
        }
        Item::Strip(k) => {
            take_mapped(&mut to.strips, &from.strips, k);
            links.strips.push(k.clone());
        }
        Item::Plug(k) => take_mapped(&mut to.plugs, &from.plugs, k),
        Item::PlcCard(k) => {
            // The station by name: its ID in `from` means nothing in `to`.
            take_mapped(&mut to.plc_cards, &from.plc.cards_named(&from.plc_cards), k);
            to.plc.resolve_cards(&mut to.plc_cards);
            to.settle_racks();
        }
        Item::Section(Section::Configuration) => links.configurations = Some(take_configurations(to, from, &links.generated)),
        Item::Section(s) => s.take(to, from),
    }
}

/// Takes several items over; returns a message for the status line.
pub fn take_all(to: &mut Project, from: &Project, items: &[Item]) -> String {
    let mut links = Links::default();
    for item in items {
        take_item(to, from, item, &mut links);
    }
    links.finish(to, from);
    tr_fmt!("{} differences taken over", items.len())
}

#[cfg(test)]
mod tests;
