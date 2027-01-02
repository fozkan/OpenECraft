//! Operations: typed ones (`object.rs`), and the changes of the whole project (rebase, replace).

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::model::document::Document;
use crate::model::*;

use super::object::{Object, PropRef, TypedOp, PROJECT};
use super::page_ids::PageIds;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    /// A change made to the project and to every step of the history alike (what other
    /// users of a shared project did): the steps are rewritten, none is undone across it.
    Rebase(Box<Patch>),
    /// The whole project was replaced (opened, loaded again): nothing is undone across it,
    /// so the log holds it as the first entry. It carries no patch (a diff of two whole
    /// projects would cost time and keep the old one alive); nothing applies or undoes it.
    ReplaceProject,
    /// A typed operation over objects addressed by their hidden id.
    Typed(TypedOp),
}

#[derive(Clone, Debug, PartialEq)]
pub enum EngineError {
    /// The field is not what the op expects (changed by someone else).
    Stale(String),
    /// No object has this id.
    Missing(u64),
    /// The op cannot be applied to this project whatever it holds (a clash of ids, a place that is not there, a value of the wrong type).
    Invalid(String),
    /// The step would bring a number that is not finite, which no file can hold, or one beyond its limit ([`crate::limits`]): the message names its place (translated).
    NotFinite(String),
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            EngineError::Stale(n) => write!(f, "project field {n} changed meanwhile"),
            EngineError::Missing(id) => write!(f, "object {id} does not exist"),
            EngineError::Invalid(m) | EngineError::NotFinite(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for EngineError {}

/// One changed top-level field of the project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    /// Shared, so that a transaction, its inverse and its log entries hold each value once.
    pub before: Arc<FieldValue>,
    pub after: Arc<FieldValue>,
}

impl Change {
    /// Name of the changed project field.
    pub fn field(&self) -> &'static str {
        self.after.name()
    }
}

/// The changed top-level fields of a project, with their old and new values.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Patch {
    pub changes: Vec<Change>,
}

/// The one list of the fields of `Project` with their types (all but `id_floor` and
/// `symbol_cache`, whose `PartialEq` is always true, as `history.rs` relies on). It makes
/// `FieldValue`, a field's value with its own type: nothing passes through serde on the
/// way, so runtime data such as `PageTable::targets` survives. The destructuring has no
/// `..`, so a new model field does not compile until it is listed here.
macro_rules! project_fields {
    ($($f:ident: $t:ty),* $(,)?) => {
        // Variants are the project's own fields, sized as they are; each value lives in a patch only.
        #[allow(non_camel_case_types, clippy::large_enum_variant)]
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        pub enum FieldValue {
            $($f($t)),*
        }

        impl FieldValue {
            /// The names of all fields.
            pub const NAMES: &[&str] = &[$(stringify!($f)),*];

            pub fn name(&self) -> &'static str {
                match self { $(FieldValue::$f(_) => stringify!($f)),* }
            }

            /// The value of the same field of `p` now.
            pub fn current(&self, p: &Project) -> FieldValue {
                match self { $(FieldValue::$f(_) => FieldValue::$f(p.$f.clone())),* }
            }

            /// Whether `self` and `other` hold the same value, a cable length, a number of a harness, a frame measure or a
            /// value of the buildings that is not a number too (`==` never finds such a value equal to itself).
            pub fn same(&self, other: &FieldValue) -> bool {
                match (self, other) {
                    (FieldValue::cables(a), FieldValue::cables(b)) => Cable::same_list(a, b),
                    (FieldValue::harnesses(a), FieldValue::harnesses(b)) => harness::Harness::same_list(a, b),
                    (FieldValue::forms(a), FieldValue::forms(b)) => a.same(b),
                    (FieldValue::layout(a), FieldValue::layout(b)) => a.same(b),
                    (FieldValue::review(a), FieldValue::review(b)) => a.same(b),
                    (FieldValue::property_db(a), FieldValue::property_db(b)) => a.same(b),
                    (FieldValue::field(a), FieldValue::field(b)) => a.same(b),
                    _ => shared_list::same(self, other),
                }
            }

            pub(super) fn is_in(&self, p: &Project) -> bool {
                // A cable length, a number of a harness, a frame measure or a value of the buildings that is not a number is
                // never `==` to itself.
                if let FieldValue::cables(v) = self {
                    return Cable::same_list(&p.cables, v);
                }
                if let FieldValue::harnesses(v) = self {
                    return harness::Harness::same_list(&p.harnesses, v);
                }
                if let FieldValue::forms(v) = self {
                    return p.forms.same(v);
                }
                if let FieldValue::layout(v) = self {
                    return p.layout.same(v);
                }
                if let FieldValue::review(v) = self {
                    return p.review.same(v);
                }
                if let FieldValue::property_db(v) = self {
                    return p.property_db.same(v);
                }
                if let FieldValue::field(v) = self {
                    return p.field.same(v);
                }
                if let FieldValue::pages(v) = self {
                    return p.pages.len() == v.len() && p.pages.iter().zip(v).all(|(a, b)| std::ptr::eq(a, b) || shared_list::same(a, b));
                }
                match self { $(FieldValue::$f(v) => shared_list::same(&p.$f, v)),* }
            }

            pub(super) fn put(&self, p: &mut Project) {
                match self { $(FieldValue::$f(v) => p.$f = v.clone()),* }
            }
        }

        /// The changed fields of `b` against `a`, in the order of the list.
        fn changed(a: &Project, b: &Project) -> Vec<Change> {
            let Project { $($f: _,)* id_floor: _, symbol_cache: _, function_places: _, stored_names: _ } = a;
            let mut out = Vec::new();
            $(if a.$f != b.$f && !same_floats(stringify!($f), a, b) && !shared_list::same(&a.$f, &b.$f) {
                out.push(Change { before: Arc::new(FieldValue::$f(a.$f.clone())), after: Arc::new(FieldValue::$f(b.$f.clone())) });
            })*
            out
        }

        /// [`changed`] without the pages, device rows, device ids and parts (which [`TypedOp`] has ops of its own for):
        /// their values are not cloned.
        pub fn changed_beside_objects(a: &Project, b: &Project) -> Vec<Change> {
            let mut out = Vec::new();
            $(if !matches!(stringify!($f), "pages" | "devices" | "names" | "parts") && (given(stringify!($f), a, b) || a.$f != b.$f && !same_floats(stringify!($f), a, b) && !shared_list::same(&a.$f, &b.$f)) {
                out.push(Change { before: Arc::new(FieldValue::$f(a.$f.clone())), after: Arc::new(FieldValue::$f(b.$f.clone())) });
            })*
            out
        }

        /// The field `name` of both, also when it did not change.
        fn field_of(name: &str, a: &Project, b: &Project) -> Option<Change> {
            match name {
                $(stringify!($f) => Some(Change { before: Arc::new(FieldValue::$f(a.$f.clone())), after: Arc::new(FieldValue::$f(b.$f.clone())) }),)*
                _ => None,
            }
        }
    };
}

/// Whether the field named `f` is the counters and `b` gave values automatically that `a` did not (the counters may
/// stay where they were: a gap filled, a tag of its own).
fn given(f: &str, a: &Project, b: &Project) -> bool {
    f == "numbering" && a.numbering.given != b.numbering.given
}

/// Whether the field named `f` is the cables, the harnesses, the forms, the field wiring, the layout, the review or the
/// property library and `a` and `b` hold the same ones: a cable length, a harness length or topology position, a measure
/// of a plot frame or the route network, a value of the buildings, a position of the review or a placement that is not
/// a number is never `==` to itself.
fn same_floats(f: &str, a: &Project, b: &Project) -> bool {
    match f {
        "cables" => Cable::same_list(&a.cables, &b.cables),
        "harnesses" => harness::Harness::same_list(&a.harnesses, &b.harnesses),
        "forms" => a.forms.same(&b.forms),
        "field" => a.field.same(&b.field),
        "layout" => a.layout.same(&b.layout),
        "review" => a.review.same(&b.review),
        "property_db" => a.property_db.same(&b.property_db),
        _ => false,
    }
}

project_fields!(
    format: crate::model::FileFormat,
    info: ProjectInfo,
    pages: crate::model::PageList,
    sections: Vec<Section>,
    parts: Vec<Part>,
    import_sources: BTreeMap<String, openecraft_parts::Shared<serde_json::Value>>,
    foreign_keys: foreign_keys::ForeignKeys,
    devices: ByDevice<DeviceData>,
    layout: Layout,
    cables: Vec<Cable>,
    wire_numbering: WireNumbering,
    device_tags: crate::model::allocation::DeviceTags,
    numbering: crate::model::allocation::Numbering,
    potentials: Vec<potentials::PotentialDef>,
    wire_defaults: potentials::WireDefaults,
    connection_classes: Vec<potentials::ConnectionClass>,
    wire_colors: bool,
    wire_settings: WireSettings,
    strips: ByDevice<StripData>,
    plugs: ByDevice<plugs::PlugData>,
    plc_cards: ByDevice<PlcCard>,
    plc: plc_hw::Hardware,
    revisions: Vec<revision::Revision>,
    harnesses: Vec<harness::Harness>,
    symbols: symlib::SymbolList,
    forms: forms::Forms,
    report_blocks: Vec<report_blocks::ReportBlock>,
    configuration: config::Configuration,
    template: project_template::TemplateDefinition,
    marking: marking::Settings,
    fluid: fluid::FluidSettings,
    pct_loops: Vec<process::PctLoop>,
    languages: translation::Languages,
    wiring_marks: Vec<wiring::WiringMark>,
    mounting_marks: Vec<mounting::MountingMark>,
    preplanning: preplanning::Preplanning,
    structures: structure::Structures,
    page_templates: Vec<page_templates::PageTemplate>,
    page_types: Vec<crate::model::page_types::PageType>,
    scripts: Vec<crate::model::scripts::Script>,
    numbering_schemes: Vec<crate::model::numbering_schemes::ItemScheme>,
    comparison_schemes: Vec<crate::model::comparison::ComparisonScheme>,
    scheme_bundles: crate::model::workflow_bundle::SchemeBundles,
    member_numberings: Vec<crate::model::member_numbering::MemberNumbering>,
    designation_schemes: Vec<crate::model::designation_schemes::DesignationScheme>,
    parts_import_schemes: Vec<crate::model::parts_import_scheme::PartsImportScheme>,
    collected_files: Vec<Document>,
    monitored_parts: Vec<crate::model::monitored::MonitoredPart>,
    component_classes: Vec<openecraft_parts::Shared<crate::model::macros::Macro>>,
    macro_update_schemes: Vec<crate::model::macro_box::MacroUpdateScheme>,
    bill_numbers: crate::model::bill_numbers::BillNumbers,
    record_kinds: BTreeMap<String, crate::model::records::RecordKind>,
    records: BTreeMap<u64, crate::model::records::Record>,
    layers: Vec<graphics::Layer>,
    line_types: Vec<graphics::LineTypeDef>,
    plot_table: Option<graphics::PlotTable>,
    default_layers: graphics::DefaultLayers,
    workflow: revision::Workflow,
    baselines: Vec<compare::Baseline>,
    review: review::Review,
    inspection: inspection::Inspection,
    electrical: electrical::Electrical,
    grid: grid::Grid,
    property_db: properties::Library,
    accept_properties_from_macros: properties::AcceptProperties,
    field: field::Field,
    subprojects: subproject::Subprojects,
    model_options: options::ModelOptions,
    xref: CrossRefs,
    check_settings: checks::CheckSettings,
    revision_marking: revision_style::RevisionMarking,
    protection: crate::model::protection::Protections,
    integration: integration::Integration,
    clients: crate::objectid::Clients,
    names: crate::model::name_table::NameTable,
    library_ids: BTreeMap<String, BTreeMap<String, String>>,
    standards: crate::model::standards::Standards,
    property_rows: crate::model::prop_rows::PropRows,
    simulation: crate::model::simulation::Simulation,
    extra: crate::model::extra::Extra,
    next_id: u64,
    client: u16,
);

/// The typed ops of the changed fields beside the objects: the foreign keys key by key
/// ([`TypedOp::ForeignKey`]), the counters by value given ([`TypedOp::Allocate`]), the records of plugins one by one ([`TypedOp::Record`]), every other field whole ([`TypedOp::SetField`]).
pub(super) fn beside_ops(changes: Vec<Change>) -> impl Iterator<Item = TypedOp> {
    changes.into_iter().flat_map(|c| match (&*c.before, &*c.after) {
        (FieldValue::foreign_keys(a), FieldValue::foreign_keys(b)) => super::tables::foreign_key_ops(a, b),
        (FieldValue::records(a), FieldValue::records(b)) => super::tables::record_ops(a, b),
        (FieldValue::numbering(a), FieldValue::numbering(b)) => super::tables::numbering_ops(a, b),
        _ => vec![TypedOp::SetField { before: c.before, after: c.after }],
    })
}

/// The ops beside `ops` that turn `before` into `after` where one device or cable was made two: a tag has another id
/// while the id it had is at another tag. What goes on showing the tag has no changed text, so it would keep the old id
/// and follow that to the other tag ([`Project::settle_device_refs`]): these ops put it once more as it is, bound to the
/// new id.
pub(super) fn rebinds(before: &Project, after: &Project, ops: &[TypedOp]) -> Vec<TypedOp> {
    let split: HashSet<&str> = before.names.iter().filter(|(tag, id)| after.names.get(tag.as_str()).is_some_and(|now| now != *id) && after.names.tag_of(**id).is_some()).map(|(tag, _)| tag.as_str()).collect();
    if split.is_empty() && !before.cable_made_two(after) {
        return Vec::new();
    }
    let was: std::collections::HashMap<u64, &SymbolInst> = before.pages.iter().flat_map(|pg| &pg.symbols).map(|s| (s.id, s)).collect();
    let stays = |s: &SymbolInst| split.contains(s.tag.as_str()) && was.get(&s.id).is_some_and(|w| w.tag == s.tag && w.device.id() != s.device.id());
    let tag = |s: &SymbolInst| super::object::Value::Text(s.tag.clone());
    let symbols = after.pages.iter().flat_map(|pg| pg.symbols.iter().filter(|s| stays(s)).map(|s| TypedOp::SetProp { object: s.id, page: pg.id, prop: PropRef::SymbolTag, before: tag(s), after: tag(s) }));
    let set: HashSet<&str> = ops.iter().filter_map(|op| if let TypedOp::SetField { after, .. } = op { Some(after.name()) } else { None }).collect();
    let fields = before.rebound_fields(after).into_iter().filter(|name| !set.contains(name)).filter_map(|name| field_of(name, before, after));
    let page = |pg: Page| Object::Page(Box::new(pg));
    // What is switched off on a page has no ops of its own: the page whole.
    let off = before.rebound_off_pages(after).into_iter().map(|(old, now)| TypedOp::Update { object: now.id, page: PROJECT, before: page(old), after: page(now) });
    symbols.chain(cable_rebinds(before, after)).chain(off).chain(fields.map(|c| TypedOp::SetField { before: c.before, after: c.after })).collect()
}

/// The [`rebinds`] of what shows a cable on a page. The value before is the one after with the id it was bound to: the
/// ops before it made every other change.
fn cable_rebinds(before: &Project, after: &Project) -> Vec<TypedOp> {
    let mut was = std::collections::HashMap::new();
    for pg in &before.pages {
        was.extend(pg.wires.iter().map(|w| (w.id, (w.cable.as_str(), w.cable_ref))));
        was.extend(pg.conn_defs.iter().map(|c| (c.id, (c.cable.as_str(), c.cable_ref))));
        was.extend(pg.cable_defs.iter().map(|c| (c.id, (c.cable.as_str(), c.cable_ref))));
        was.extend(pg.symbols.iter().filter(|s| s.is_cable_symbol()).map(|s| (s.id, (s.tag.as_str(), s.cable_ref))));
    }
    let old = |id: u64, text: &str, now: crate::model::device_ref::CableRef| was.get(&id).filter(|(tag, old)| *tag == text && old.id() != now.id()).map(|(_, old)| *old);
    let mut ops = Vec::new();
    for pg in &after.pages {
        let mut put = |before: Object, after: Object| ops.push(TypedOp::Update { object: after.id(), page: pg.id, before, after });
        for w in &pg.wires {
            if let Some(cable_ref) = old(w.id, &w.cable, w.cable_ref) {
                put(Object::Wire(Box::new(Wire { cable_ref, ..w.clone() })), Object::Wire(Box::new(w.clone())));
            }
        }
        for c in &pg.conn_defs {
            if let Some(cable_ref) = old(c.id, &c.cable, c.cable_ref) {
                put(Object::ConnDef(Box::new(ConnDef { cable_ref, ..c.clone() })), Object::ConnDef(Box::new(c.clone())));
            }
        }
        for c in &pg.cable_defs {
            if let Some(cable_ref) = old(c.id, &c.cable, c.cable_ref) {
                put(Object::CableDef(Box::new(CableDef { cable_ref, ..c.clone() })), Object::CableDef(Box::new(c.clone())));
            }
        }
        for s in pg.symbols.iter().filter(|s| s.is_cable_symbol()) {
            if let Some(cable_ref) = old(s.id, &s.tag, s.cable_ref) {
                put(Object::Symbol(Box::new(SymbolInst { cable_ref, ..s.clone() })), Object::Symbol(Box::new(s.clone())));
            }
        }
    }
    ops
}

impl Patch {
    /// The patch from `before` to `after`; `None` exactly when the projects are equal.
    pub fn between(before: &Project, after: &Project) -> Option<Patch> {
        let changes = changed(before, after);
        (!changes.is_empty()).then_some(Patch { changes })
    }

    pub fn inverse(&self) -> Patch {
        Patch { changes: self.changes.iter().rev().map(|c| Change { before: Arc::clone(&c.after), after: Arc::clone(&c.before) }).collect() }
    }

    fn apply(&self, p: &mut Project) -> Result<(), EngineError> {
        // Every field once (as `between` makes them): all are checked first, so a failure changes nothing.
        if let Some(c) = self.changes.iter().find(|c| !c.before.is_in(p)) {
            return Err(EngineError::Stale(c.field().into()));
        }
        self.changes.iter().for_each(|c| c.after.put(p));
        if self.changes.iter().any(|c| matches!(c.field(), "pages" | "layout" | "harnesses" | "field" | "names" | "cables" | "pct_loops" | "electrical" | "review" | "inspection" | "fluid" | "plc" | "simulation" | "wiring_marks")) {
            p.settle_device_refs();
        }
        Ok(())
    }
}

/// What the end of a step binds again: the tags a names op of `ops` gave another id ([`TypedOp::DeviceId`],
/// [`TypedOp::RenameDevice`], the names field) and the symbols whose text an op of `ops` set (`None`: every
/// symbol, the pages were set whole). A text set binds against the names as they are then, and the names
/// ops of the step may come after it (two tags swapped through a third). A symbol whose text the step did
/// not set keeps its id: the row decides its text ([`Project::settle_device_refs`]).
pub fn renamed(ops: &[Op]) -> (HashSet<&str>, Option<HashSet<u64>>) {
    let (mut tags, mut symbols) = (HashSet::new(), Some(HashSet::new()));
    for op in ops {
        match op {
            Op::Typed(TypedOp::DeviceId { tag, after: Some(_), .. } | TypedOp::RenameDevice { after: tag, .. }) => {
                tags.insert(tag.as_str());
            }
            Op::Typed(TypedOp::SetProp { object, prop: PropRef::SymbolTag, .. }) => {
                if let Some(ids) = &mut symbols {
                    ids.insert(*object);
                }
            }
            Op::Typed(TypedOp::SetField { before, after }) => match (&**before, &**after) {
                (FieldValue::names(old), FieldValue::names(new)) => tags.extend(new.into_iter().filter(|(t, id)| old.get(t.as_str()) != Some(*id)).map(|(t, _)| t.as_str())),
                (_, FieldValue::pages(_)) => symbols = None,
                _ => {}
            },
            _ => {}
        }
    }
    (tags, symbols)
}

/// Whether `op` changes what pages hold, or their properties, and nothing beside them (no page added, removed or moved).
pub fn on_page(op: &Op) -> bool {
    match op {
        Op::Typed(TypedOp::Create { at, .. } | TypedOp::Delete { at, .. }) => at.parent != PROJECT,
        Op::Typed(TypedOp::SetProp { .. } | TypedOp::Update { .. }) => true,
        Op::Typed(TypedOp::Move { from, to, .. }) => from.parent != PROJECT && to.parent != PROJECT,
        Op::Typed(TypedOp::Reorder { parent, .. }) => *parent != PROJECT,
        _ => false,
    }
}

/// The ids of the objects and pages the typed ops of `ops` name.
fn touched(ops: &[Op]) -> HashSet<u64> {
    ops.iter().filter_map(|op| if let Op::Typed(t) = op { Some(t.objects()) } else { None }).flatten().collect()
}

/// Whether `op` sets the counter of ids, which names nothing in the project.
pub(super) fn is_id_counter(op: &Op) -> bool {
    matches!(op, Op::Typed(TypedOp::SetField { after, .. }) if after.name() == "next_id")
}

/// Applies `ops` with `apply` up to the first that fails, and gives its index and error.
fn first_error(ops: &[Op], mut apply: impl FnMut(&Op) -> Result<(), EngineError>) -> Option<(usize, EngineError)> {
    ops.iter().enumerate().find_map(|(i, op)| apply(op).err().map(|e| (i, e)))
}

/// Whether no holder of a device or cable on a page `op` does not name can be bound to another one by it: an op on a page,
/// the id of a device (one with a tag shown elsewhere has its id already), a field no holder and no name is in.
fn keeps_other_pages(op: &Op) -> bool {
    match op {
        Op::Typed(TypedOp::DeviceId { .. }) => true,
        Op::Typed(TypedOp::SetField { after, .. }) => !matches!(after.name(), "names" | "cables" | "devices" | "parts") && !Project::REF_FIELDS.contains(&after.name()),
        op => on_page(op),
    }
}

impl Project {
    /// Binds the symbols whose text the ops `ops` of a step set and that show a tag they gave another id
    /// to the device it names now ([`renamed`]): one walk over the symbols, however many devices the step renamed.
    pub(crate) fn bind_step(&mut self, ops: &[Op]) {
        let (tags, symbols) = renamed(ops);
        self.bind_shown(&tags, symbols.as_ref());
    }

    /// Applies the ops of a step in order; when one fails, takes back the earlier ones (an op that
    /// fails has changed nothing). Either way the symbols are then bound ([`Project::bind_step`]) and,
    /// where an op reached beyond the pages, settled: whole fields that came back one by one agree on
    /// the texts of the devices only now. The counter of ids asks for that only where a page the ops name is
    /// not settled.
    pub fn apply_step(&mut self, ops: &[Op]) -> Result<(), EngineError> {
        let failed = first_error(ops, |op| op.apply(self));
        self.end_step(ops, None, failed)
    }

    /// [`Project::apply_step`] of the ops that make this project `working`: they differ on the pages `pages` only and in what
    /// follows from them. The pages are shared with it, with what their holders are bound to, and only the holders beside
    /// the pages are bound again. `ids` as in [`Project::apply_step_on`].
    pub(crate) fn apply_step_to(&mut self, ops: &[Op], working: &Project, pages: &[u64], ids: &mut PageIds) -> Result<(), EngineError> {
        let failed = self.first_error_on(ops, ids);
        self.end_step(ops, Some((working, pages)), failed)
    }

    /// [`Project::apply_step`] that searches the pages of the step alone where `ids`, kept by the caller from step to
    /// step, says that no other page has to do with it.
    pub fn apply_step_on(&mut self, ops: &[Op], ids: &mut PageIds) -> Result<(), EngineError> {
        let failed = self.first_error_on(ops, ids);
        self.end_step(ops, None, failed)
    }

    /// [`first_error`] of `ops` applied to this project, on the pages of the step alone where `ids` allows it.
    fn first_error_on(&mut self, ops: &[Op], ids: &mut PageIds) -> Option<(usize, EngineError)> {
        if ops.is_empty() {
            return None;
        }
        let Some(on) = ids.pages_of_step(self, ops) else {
            super::stats::searched_step();
            return first_error(ops, |op| op.apply(self));
        };
        // The pages of the step in a project of their own, with what an op on them reads beside them.
        let blank = Arc::new(Page::default());
        let pages = on.iter().map(|&i| std::mem::replace(&mut self.pages.as_arcs_mut()[i], blank.clone())).collect();
        let mut part = Project { pages, names: std::mem::take(&mut self.names), ..Default::default() };
        let failed = first_error(ops, |op| op.apply(if is_id_counter(op) { &mut *self } else { &mut part }));
        self.names = part.names;
        for (i, page) in on.into_iter().zip(part.pages.drain(..)) {
            self.pages.as_arcs_mut()[i] = page;
        }
        failed
    }

    /// Ends a step whose ops are applied up to the one that failed, if any ([`Project::apply_step`]); `to` as in
    /// [`Project::apply_step_to`].
    fn end_step(&mut self, ops: &[Op], to: Option<(&Project, &[u64])>, failed: Option<(usize, EngineError)>) -> Result<(), EngineError> {
        let back: Vec<Op> = failed.as_ref().map_or_else(Vec::new, |(i, _)| ops[..*i].iter().rev().map(Op::inverse).collect());
        back.iter().for_each(|o| _ = o.apply(self));
        let done = if failed.is_some() { &back[..] } else { ops };
        if let Some((working, pages)) = to.filter(|_| failed.is_none() && ops.iter().all(keeps_other_pages)) {
            self.pages.share(&working.pages, pages);
            if ops.iter().any(|op| matches!(op, Op::Typed(TypedOp::DeviceId { .. }))) {
                self.bind_devices_beside_pages();
            }
            // Ops of the pages alone bind nothing beyond them, so a project never synced stays as it is.
            debug_assert!(ops.iter().all(on_page) || self.clone().bound_ids() == { let mut whole = self.clone(); whole.settle_device_refs(); whole.bound_ids() }, "a step left holders bound to other devices");
            return Ok(());
        }
        self.bind_step(done);
        // The counter of ids names no device: with it (a drag that splits a wire) the pages of the ops alone are looked at.
        let settled = done.iter().all(on_page) || done.iter().all(|op| on_page(op) || is_id_counter(op)) && self.pages_settled(&touched(done));
        if !settled {
            super::stats::settled_refs();
            self.settle_device_refs();
        }
        failed.map_or(Ok(()), |(_, e)| Err(e))
    }
}

impl Op {
    pub fn inverse(&self) -> Op {
        match self {
            Op::Rebase(p) => Op::Rebase(Box::new(p.inverse())),
            Op::ReplaceProject => Op::ReplaceProject,
            Op::Typed(t) => Op::Typed(t.inverse()),
        }
    }

    pub fn apply(&self, p: &mut Project) -> Result<(), EngineError> {
        match self {
            Op::Rebase(patch) => patch.apply(p),
            Op::ReplaceProject => Ok(()),
            Op::Typed(t) => t.apply(p),
        }
    }
}

#[cfg(test)]
mod tests;
