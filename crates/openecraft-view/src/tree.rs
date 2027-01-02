//! Views as definitions (roadmap 2.41, `docs/roadmap/plans/2-41-views.md`): a [`ViewDef`]
//! evaluated in two steps. [`rows`] runs its formats once per object; [`tree`] filters the rows
//! by the inputs and a work area and groups them level by level, running none. The titles and
//! cells of rows are made one by one for those shown ([`row_title`], [`cells`]).

use crate::harnesses::{harness_items, HarnessItem};
use crate::messages::{comment_rows, issue_rows, CommentRow, IssueRow};
use crate::places::{CardPlace, pair_sides, plc_points, plug_contacts, plug_sides, strip_terminals, unplaced_rows, Keys, PlcPoint, PlugContact, PlugSide, StripTerminal, UnplacedRow};
use crate::project::{device_title, sort_groups, structure_tree, Node};
use openecraft_core::analysis::Analysis;
use openecraft_core::block_format::{self, compare, describe, evaluate_text, Dep, ERROR_TEXT};
use openecraft_core::format_lang::{parse, paths, print, Expr, Kind, Span, Value};
use openecraft_core::forms::{LevelKey, ReportRoot, ViewDef};
use openecraft_core::index::Index;
use openecraft_core::model::{natural_cmp, ConnDef, Project, Wire};
use openecraft_core::parts::PartsDb;
use openecraft_core::properties::{keep_device_symbols, Object, ObjectClass};
use openecraft_core::schema::path::naming;
use openecraft_core::sections;
use openecraft_core::netlist::{pin_designation, Connection, ConnectionKey, PinRef};
use openecraft_core::structure::{self, Dt, WorkArea};
use openecraft_core::unplaced;
use openecraft_core::{conndef, potentials, wirenum};
use openecraft_i18n::{tr, tr_fmt};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// An object of a view.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub object: Object,
    /// What a row of a numbering unit, a message, a comment or a place shows and leads to.
    pub item: Option<Box<Item>>,
    /// The group keys of each level; several only for further designations, the own one first.
    keys: Vec<Vec<String>>,
    /// The texts of each input, lower case.
    search: Vec<Vec<String>>,
}

/// What a row of a kind outside the properties of the project carries: its names are read without
/// the interpreter.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// Root `wire_unit`.
    Unit(WireUnit),
    /// Root `issue`.
    Issue(IssueRow),
    /// Root `comment`.
    Comment(CommentRow),
    /// Root `plc_point`: the channel and where its card is.
    PlcPoint(PlcPoint, std::sync::Arc<CardPlace>),
    /// Root `strip_terminal`.
    StripTerminal(StripTerminal),
    /// Root `plug_contact`.
    PlugContact(PlugContact),
    /// Root `plug_side`.
    PlugSide(PlugSide),
    /// Root `unplaced`.
    Unplaced(UnplacedRow),
    /// Root `harness_item`.
    Harness(HarnessItem),
}

impl Item {
    /// The value of one of its names ([`WIRE_NAMES`], [`crate::ISSUE_NAMES`], [`crate::COMMENT_NAMES`],
    /// [`crate::CHANNEL_NAMES`], [`crate::TERMINAL_NAMES`], [`crate::CONTACT_NAMES`],
    /// [`crate::UNPLACED_NAMES`], [`crate::HARNESS_NAMES`]).
    fn value(&self, text: &str) -> Option<Value> {
        match self {
            Item::Unit(u) => u.value(text),
            Item::Issue(i) => i.value(text),
            Item::Comment(c) => c.value(text),
            Item::PlcPoint(p, place) => p.value(place, text),
            Item::StripTerminal(t) => t.value(text),
            Item::PlugContact(c) => c.value(text),
            Item::PlugSide(s) => s.value(text),
            Item::Unplaced(u) => u.value(text),
            Item::Harness(h) => h.value(text),
        }
    }

    fn title(&self) -> String {
        match self {
            Item::Unit(u) => u.title(),
            Item::Issue(i) => i.issue.message(),
            Item::Comment(c) => c.title(),
            Item::PlcPoint(p, _) => p.title(),
            Item::StripTerminal(t) => t.title(),
            Item::PlugContact(c) => c.title(),
            Item::PlugSide(s) => s.title(),
            Item::Unplaced(u) => u.item.title.clone(),
            Item::Harness(h) => h.title(),
        }
    }
}

impl Row {
    /// The numbering unit of a row of the root `wire_unit`.
    pub fn unit(&self) -> Option<&WireUnit> {
        match self.item.as_deref() {
            Some(Item::Unit(u)) => Some(u),
            _ => None,
        }
    }

    /// The message of a row of the root `issue`.
    pub fn issue(&self) -> Option<&IssueRow> {
        match self.item.as_deref() {
            Some(Item::Issue(i)) => Some(i),
            _ => None,
        }
    }

    /// The comment of a row of the root `comment`.
    pub fn comment(&self) -> Option<&CommentRow> {
        match self.item.as_deref() {
            Some(Item::Comment(c)) => Some(c),
            _ => None,
        }
    }

    /// The channel of a row of the root `plc_point`.
    pub fn plc_point(&self) -> Option<&PlcPoint> {
        match self.item.as_deref() {
            Some(Item::PlcPoint(p, _)) => Some(p),
            _ => None,
        }
    }

    /// The terminal of a row of the root `strip_terminal`.
    pub fn strip_terminal(&self) -> Option<&StripTerminal> {
        match self.item.as_deref() {
            Some(Item::StripTerminal(t)) => Some(t),
            _ => None,
        }
    }

    /// The pin of a row of the root `plug_contact`.
    pub fn plug_contact(&self) -> Option<&PlugContact> {
        match self.item.as_deref() {
            Some(Item::PlugContact(c)) => Some(c),
            _ => None,
        }
    }

    /// The side of a pin of a row of the root `plug_side`.
    pub fn plug_side(&self) -> Option<&PlugSide> {
        match self.item.as_deref() {
            Some(Item::PlugSide(s)) => Some(s),
            _ => None,
        }
    }

    /// What a row of the root `unplaced` would place.
    pub fn unplaced(&self) -> Option<&UnplacedRow> {
        match self.item.as_deref() {
            Some(Item::Unplaced(u)) => Some(u),
            _ => None,
        }
    }

    /// What a row of the root `harness_item` stands for.
    pub fn harness_item(&self) -> Option<&HarnessItem> {
        match self.item.as_deref() {
            Some(Item::Harness(h)) => Some(h),
            _ => None,
        }
    }
}

/// A numbering unit of the connections (root `wire_unit`, `wirenum::units`) with the texts its row
/// shows, made once per analysis ([`wire_units`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WireUnit {
    /// Its wire number; empty when it has none.
    pub number: String,
    /// The connection points it joins, sorted, ` – ` between them.
    pub points: String,
    /// The name of its net.
    pub name: String,
    /// Its wires as page and id; the first leads to it and keys its row ([`Object::Wire`]). Of an
    /// unplaced connection the symbol it starts from.
    pub wires: Vec<(usize, u64)>,
    /// An unplaced connection: the id of its definition point; 0 for a drawn one.
    pub plan: u64,
    /// The tags of the devices its first connection starts from and leads to; empty when it joins
    /// no two devices.
    pub source: String,
    pub target: String,
    /// The potential, its own or the one passed on to it, with the colour and the cross-section
    /// its first wire is made with.
    pub potential: String,
    pub color: String,
    pub cross_section: String,
    /// The connection class and the cable of the first of its wires that has one.
    pub class: String,
    pub cable: String,
    /// The full name of the page of its first wire.
    pub page: String,
}

/// The names a view of numbering units reads, without the interpreter ([`WireUnit`]).
pub const WIRE_NAMES: [&str; 11] =
    ["wire.number", "wire.points", "wire.name", "wire.source", "wire.target", "wire.potential", "wire.color", "wire.cross_section", "wire.class", "wire.cable", "wire.page"];

impl WireUnit {
    /// The value of one of [`WIRE_NAMES`].
    fn value(&self, text: &str) -> Option<Value> {
        let values = [&self.number, &self.points, &self.name, &self.source, &self.target, &self.potential, &self.color, &self.cross_section, &self.class, &self.cable, &self.page];
        let at = WIRE_NAMES.iter().position(|n| *n == text.trim())?;
        Some(Value::Text(values[at].clone()))
    }

    /// What names it to a command: its first wire, or the point of an unplaced one.
    pub fn id(&self) -> u64 {
        if self.plan != 0 { self.plan } else { self.wires[0].1 }
    }

    /// The title of its row: the number, `–` without one, and the connection points.
    pub fn title(&self) -> String {
        if self.number.is_empty() {
            format!("–  {}", self.points)
        } else {
            format!("{}  {}", self.number, self.points)
        }
    }
}

/// The numbering units of the analysis `an` of `prj` that have wires and the unplaced connections, in the order of the kind: by
/// number, then by the connection points.
pub fn wire_units(prj: &Project, an: &Analysis) -> Vec<WireUnit> {
    let points = conndef::Index::all(prj);
    let wires: HashMap<u64, &Wire> = prj.pages.iter().flat_map(|p| p.wires.iter()).map(|w| (w.id, w)).collect();
    // The colour and cross-section each wire shows, and the first connection over it.
    let mut passed = HashMap::new();
    let made: HashMap<u64, potentials::WireProps> = an.open.nets.iter().filter(|n| !n.wires.is_empty()).flat_map(|n| potentials::net_values(prj, &an.netlist, n, &mut passed)).collect();
    let mut over: HashMap<u64, &Connection> = HashMap::new();
    // The connections of a net share the list of its wires: gone through once.
    let mut gone_through = std::collections::HashSet::new();
    for c in an.connections.iter().filter(|c| gone_through.insert((c.wires.as_ptr(), c.wires.len()))) {
        for w in c.wires.iter() {
            over.entry(w.1).or_insert(c);
        }
    }
    let tag = |q: PinRef| prj.pages.get(q.page).and_then(|p| p.symbols.get(q.sym)).map(|s| s.tag.clone()).unwrap_or_default();
    let mut units: Vec<WireUnit> = wirenum::units(prj, &an.open)
        .iter()
        .filter(|n| !n.wires.is_empty())
        .map(|net| {
            let mut pins: Vec<String> = net.pins.iter().map(|p| pin_designation(prj, *p)).collect();
            pins.sort_by(|a, b| natural_cmp(a, b));
            pins.dedup();
            let first = net.wires[0];
            let of = |f: fn(&Wire) -> &String| net.wires.iter().filter_map(|w| wires.get(&w.1)).map(|w| f(w)).find(|v| !v.is_empty()).cloned().unwrap_or_default();
            let props = made.get(&first.1).cloned().unwrap_or_default();
            let ends = net.wires.iter().find_map(|w| over.get(&w.1)).map(|c| (tag(c.a), tag(c.b)));
            let (source, target) = ends.unwrap_or_default();
            WireUnit {
                number: wirenum::number_in(prj, &points, net),
                points: pins.join(" – "),
                name: net.name.clone(),
                wires: net.wires.clone(),
                source,
                target,
                potential: props.potential,
                color: props.color,
                cross_section: props.cross_section,
                class: of(|w| &w.class),
                cable: of(|w| &w.cable),
                page: prj.page_full_name(&prj.pages[first.0]),
                plan: 0,
            }
        })
        .collect();
    // The unplaced connections, by the points that plan them.
    let mut plans: HashMap<ConnectionKey, (u64, &ConnDef)> = HashMap::new();
    for cd in prj.pages.iter().flat_map(|p| &p.conn_defs) {
        if let Some((a, b)) = cd.planned() {
            plans.entry(ConnectionKey::new(a.into(), b.into())).or_insert((cd.id, cd));
        }
    }
    let unplaced = an.connections.iter().filter(|c| !plans.is_empty() && c.wires.is_empty()).filter_map(|c| plans.get(&c.key).map(|p| (c, p)));
    units.extend(unplaced.map(|(c, &(plan, cd))| WireUnit {
        number: c.number.clone(),
        points: format!("{} – {}", pin_designation(prj, c.a), pin_designation(prj, c.b)),
        name: c.net.clone(),
        wires: vec![(c.a.page, prj.pages[c.a.page].symbols[c.a.sym].id)],
        source: tag(c.a),
        target: tag(c.b),
        potential: c.potential.clone(),
        color: c.color.clone(),
        cross_section: c.cross_section.clone(),
        class: cd.class.clone(),
        cable: c.cable.clone(),
        page: String::new(),
        plan,
    }));
    units.sort_by(|a, b| natural_cmp(&a.number, &b.number).then_with(|| natural_cmp(&a.points, &b.points)));
    units
}

/// The objects a view keeps, before its inputs and a work area.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViewRows {
    /// In the order shown.
    pub rows: Vec<Row>,
    /// The first message of a format that failed at an object.
    pub error: Option<String>,
    /// Every row of devices read nothing but its own device as its formats ran (its row of the
    /// device table, its symbols, the pages they are on): an update evaluates only the rows of the
    /// devices that changed there ([`updates_by_device`]).
    pub own_reads: bool,
}

/// What the user of a view chose.
#[derive(Clone, Debug, Default)]
pub struct ViewParams<'a> {
    /// The text typed, by the name of its input.
    pub inputs: BTreeMap<String, String>,
    pub area: Option<&'a WorkArea>,
    /// The ids of the pages a page filter keeps; none: all pages.
    pub pages: Option<&'a BTreeSet<u64>>,
    /// The object of the editor (the page open), shown whatever the work area and the page filter.
    pub current: Option<Object>,
    /// The parts database, for the functions of the parts missing in the project (root `unplaced`).
    pub parts: Option<&'a PartsDb>,
}

/// A group of a view with the groups below it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TreeNode {
    /// `1:=A1.P2`: the number of the level and the key; unique among its siblings.
    pub key: String,
    pub title: String,
    /// The rows directly in the group, as indices into [`ViewRows::rows`].
    pub rows: Vec<usize>,
    pub children: Vec<TreeNode>,
    /// The rows here and below, once per place.
    pub count: usize,
    /// Below a structure level: devices are titled without their structure.
    pub structured: bool,
    /// The number of the rows of the group above that come before this one; `None`: after all of
    /// them. Only the panel layout stands among the pages.
    pub among: Option<usize>,
}

impl TreeNode {
    /// The group the keys `path` lead to from this one.
    pub fn at(&self, path: &[String]) -> Option<&TreeNode> {
        path.iter().try_fold(self, |node, key| node.children.iter().find(|c| c.key == *key))
    }

    /// The index of its level in [`ViewDef::levels`]; `None` for the root.
    pub fn level(&self) -> Option<usize> {
        self.key.split_once(':').and_then(|(n, _)| n.parse::<usize>().ok()).and_then(|n| n.checked_sub(1))
    }

    /// Its key without the number of the level: a structure, a designation, the id of a section or
    /// of an enclosure, empty for the group of the panel layout.
    pub fn id(&self) -> &str {
        self.key.split_once(':').map_or("", |(_, id)| id)
    }

    fn count_rows(&mut self) {
        self.count = self.rows.len() + self.children.iter().map(|c| c.count).sum::<usize>();
    }
}

/// Refuses a definition that no view can show, with the reason.
pub fn check(def: &ViewDef) -> Result<(), String> {
    let listed = matches!(
        def.root,
        ReportRoot::Device | ReportRoot::Page | ReportRoot::Cable | ReportRoot::WireUnit | ReportRoot::Issue | ReportRoot::Comment | ReportRoot::PlcPoint | ReportRoot::StripTerminal | ReportRoot::PlugContact | ReportRoot::PlugSide | ReportRoot::Unplaced | ReportRoot::HarnessItem
    );
    if !listed {
        return Err(tr("A view cannot list this kind of object yet").into());
    }
    let of_pages = |by: &LevelKey| matches!(by, LevelKey::PageTree | LevelKey::Section | LevelKey::PanelLayout);
    let of_devices = |by: &LevelKey| matches!(by, LevelKey::Structure | LevelKey::Type);
    let fits = |by: &LevelKey| match def.root {
        ReportRoot::Page => !of_devices(by),
        ReportRoot::Device => !of_pages(by),
        // A cable stands in the structure of its tag; its type is a format.
        ReportRoot::Cable => !of_pages(by) && *by != LevelKey::Type,
        _ => !of_devices(by) && !of_pages(by),
    };
    if !def.levels.iter().all(|l| fits(&l.by)) {
        return Err(tr("A level of the view does not group this kind of object").into());
    }
    let levels = def.levels.iter().filter_map(|l| match &l.by {
        LevelKey::Format(f) => Some(f),
        _ => None,
    });
    let needed: Vec<&String> = levels.chain(def.sorts.iter().map(|s| &s.format)).chain(def.inputs.iter().flat_map(|i| &i.of)).collect();
    if needed.iter().any(|f| f.trim().is_empty()) || def.inputs.iter().any(|i| i.of.is_empty()) {
        return Err(tr("A level, a sort and an input of a view need a format").into());
    }
    if def.inputs.iter().enumerate().any(|(i, input)| input.name.trim().is_empty() || def.inputs[..i].iter().any(|o| o.name == input.name)) {
        return Err(tr("The inputs of a view need names of their own").into());
    }
    if def.columns.iter().any(|c| c.aggregate.is_some() || c.optional || c.tags || c.device_links) {
        return Err(tr("A column of a view has only a header, a format and a width").into());
    }
    let formats = needed.into_iter().chain([&def.filter, &def.leaf]).chain(def.columns.iter().map(|c| &c.format));
    for f in formats.filter(|f| !f.trim().is_empty()) {
        block_format::parse(f).map_err(|e| describe(f, &e))?;
    }
    Ok(())
}

#[cfg(test)]
thread_local! {
    /// How many values [`value`] has read on this thread.
    static EVALUATED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The value of a format at an object. The tag and the further designations of a device, which
/// the shipped views read for every row, are read without the interpreter. `own` turns false when
/// the format read anything but the device itself ([`ViewRows::own_reads`]).
fn value(prj: &Project, object: &Object, text: &str, own: &mut bool) -> Value {
    #[cfg(test)]
    EVALUATED.with(|n| n.set(n.get() + 1));
    if let Object::Device(tag) = object {
        match text.trim() {
            "device.tag" => return Value::Text(tag.clone()),
            structure::FURTHER_DESIGNATIONS => return Value::Text(structure::further_designations(prj, tag).join("\n")),
            _ => {}
        }
    }
    match evaluate_text(prj, object, text) {
        Ok(c) => {
            *own &= c.deps.iter().all(|d| reads_own(d, object));
            c.value
        }
        Err(e) => Value::Error(describe(text, &e)),
    }
}

/// Whether a recorded read is one of the device `object` itself: a value of its own or its
/// classes. A read of a set, a page or another object is not, nor a read at another kind of object.
fn reads_own(dep: &Dep, object: &Object) -> bool {
    matches!(object, Object::Device(_))
        && match dep {
            Dep::Value(o, _) | Dep::Own(o, _) | Dep::Classes(o) => o == object,
            Dep::Element(..) | Dep::Hop(..) | Dep::Label(_) => false,
        }
}

/// A value as a key, a title or a cell.
fn shown(v: Value) -> String {
    match v {
        Value::Error(_) => ERROR_TEXT.to_string(),
        v => v.text(),
    }
}

/// The structures a device is listed under: its own, then those of its further designations.
fn structures_of(prj: &Project, tag: &str) -> Vec<String> {
    let mut keys = vec![Dt::parse(tag).structure()];
    for d in structure::further_designations(prj, tag).iter().filter(|d| structure::is_designation(d)) {
        let st = Dt::parse(d).structure();
        if !st.is_empty() && !keys.contains(&st) {
            keys.push(st);
        }
    }
    keys
}

/// The objects of a view in the order shown, with what [`tree`] groups and filters by. A view of
/// the analysis ([`needs_analysis`]) takes [`rows_in`].
pub fn rows(prj: &Project, idx: &Index, def: &ViewDef) -> Result<ViewRows, String> {
    rows_in(prj, idx, None, def)
}

/// Whether the rows of the view come from an analysis of the project: the numbering units, the
/// channels of the PLC cards and the pins of the plugs (what they are connected to), the harnesses and the
/// messages of its check ([`Analysis::issues`]).
pub fn needs_analysis(def: &ViewDef) -> bool {
    matches!(def.root, ReportRoot::WireUnit | ReportRoot::Issue | ReportRoot::PlcPoint | ReportRoot::PlugContact | ReportRoot::PlugSide | ReportRoot::HarnessItem)
}

/// [`rows`] with the analysis `an` of `prj`, which a view of numbering units, PLC
/// channels, plug pins or messages needs.
pub fn rows_in(prj: &Project, idx: &Index, an: Option<&Analysis>, def: &ViewDef) -> Result<ViewRows, String> {
    rows_with(prj, idx, an, &HashMap::new(), None, def)
}

/// [`rows_in`] with the titles of the checks by their names (`checks`), which a message shows and
/// is found by; a check without one shows its name. `db`: the parts database a view of what is not
/// placed reads ([`ViewParams::parts`]).
pub fn rows_with(prj: &Project, idx: &Index, an: Option<&Analysis>, checks: &HashMap<String, String>, db: Option<&PartsDb>, def: &ViewDef) -> Result<ViewRows, String> {
    check(def)?;
    // The formats of a view read the properties of each object: its symbols are found without a walk through the pages.
    let _kept = reads_formats(def).then(|| keep_device_symbols(prj));
    let item = |i: Item| Some(Box::new(i));
    let connected = || an.ok_or_else(|| tr("A view of PLC channels or plug pins needs the analysis of the project").to_string());
    let mut keys = Keys::default();
    let objects: Vec<(Object, Option<Box<Item>>)> = match def.root {
        ReportRoot::WireUnit => {
            let an = an.ok_or_else(|| tr("A view of numbering units needs the analysis of the project").to_string())?;
            wire_units(prj, an).into_iter().map(|u| (Object::Wire(u.id()), item(Item::Unit(u)))).collect()
        }
        ReportRoot::Issue => {
            let an = an.ok_or_else(|| tr("A view of messages needs the check of the project").to_string())?;
            issue_rows(prj, &an.issues, checks).into_iter().map(|i| (Object::Issue(i.issue.finding_key()), item(Item::Issue(i)))).collect()
        }
        ReportRoot::Comment => comment_rows(prj).into_iter().map(|c| (Object::Comment(c.id), item(Item::Comment(c)))).collect(),
        ReportRoot::PlcPoint => plc_points(prj, connected()?).into_iter().map(|(p, place)| (keys.object("plc", p.card(), p.address()), item(Item::PlcPoint(p, place)))).collect(),
        ReportRoot::StripTerminal => strip_terminals(prj).into_iter().map(|t| (keys.object("terminal", &t.strip, &t.label), item(Item::StripTerminal(t)))).collect(),
        ReportRoot::PlugContact => plug_contacts(prj, connected()?).into_iter().map(|c| (keys.object("pin", &c.plug, &c.label), item(Item::PlugContact(c)))).collect(),
        ReportRoot::PlugSide => {
            let an = connected()?;
            side_objects(plug_sides(prj, an, |_| true), &mut keys).map(|(object, s)| (object, item(Item::PlugSide(s)))).collect()
        }
        ReportRoot::Unplaced => unplaced_rows(prj, db).into_iter().map(|u| (u.object(&mut keys), item(Item::Unplaced(u)))).collect(),
        ReportRoot::HarnessItem => {
            let an = an.ok_or_else(|| tr("A view of harnesses needs the analysis of the project").to_string())?;
            harness_items(prj, idx, an).into_iter().map(|h| (h.object(&mut keys), item(Item::Harness(h)))).collect()
        }
        ReportRoot::Cable => prj.cables.iter().map(|c| (Object::Cable(c.tag.clone()), None)).collect(),
        ReportRoot::Page => prj.pages.iter().map(|p| (Object::Page(p.id), None)).collect(),
        _ => unplaced::all_devices(prj, idx).into_iter().map(|t| (Object::Device(t.clone()), None)).collect(),
    };
    let mut error = None;
    let mut own_reads = def.root == ReportRoot::Device;
    let mut sorted: Vec<(Row, Vec<Value>)> = objects.into_iter().filter_map(|(object, item)| row(prj, def, object, item, &mut error, &mut own_reads)).collect();
    sorted.sort_by(|a, b| {
        let mut orders = def.sorts.iter().zip(a.1.iter().zip(&b.1)).map(|(s, (x, y))| if s.descending { compare(y, x) } else { compare(x, y) });
        orders.find(|o| o.is_ne()).unwrap_or(Ordering::Equal)
    });
    Ok(ViewRows { rows: sorted.into_iter().map(|(row, _)| row).collect(), error, own_reads })
}

/// Whether the rows of the view run formats at objects of the project, beyond the tag and the further
/// designations of a device.
fn reads_formats(def: &ViewDef) -> bool {
    let levels = def.levels.iter().any(|l| matches!(&l.by, LevelKey::Format(_)));
    matches!(def.root, ReportRoot::Device | ReportRoot::Page | ReportRoot::Cable | ReportRoot::PlugSide) && !is_local(def) && (levels || !def.filter.trim().is_empty() || !def.sorts.is_empty() || !def.inputs.is_empty())
}

/// The row of `object` with its sort values; none when the filter leaves it out. The first failure
/// of a format goes to `error`; `own` turns false when a format read beyond the device ([`value`]).
fn row(prj: &Project, def: &ViewDef, object: Object, item: Option<Box<Item>>, error: &mut Option<String>, own: &mut bool) -> Option<(Row, Vec<Value>)> {
    let mut read = |object: &Object, text: &str| -> Value {
        let v = item_value(prj, object, item.as_deref(), text, own);
        if let (Value::Error(message), None) = (&v, &*error) {
            *error = Some(message.clone());
        }
        v
    };
    let tag = match &object {
        Object::Device(tag) => tag.as_str(),
        _ => "",
    };
    if !def.filter.trim().is_empty() && !read(&object, &def.filter).truth() {
        return None;
    }
    let keys = def
        .levels
        .iter()
        .map(|l| match &l.by {
            LevelKey::Structure => match &object {
                Object::Cable(tag) => vec![Dt::parse(tag).structure()],
                _ => structures_of(prj, tag),
            },
            LevelKey::Type => vec![structure::type_designation(prj, tag).unwrap_or_default()],
            LevelKey::Format(f) => vec![shown(read(&object, f))],
            // Grouped from the project by the tree: the pages carry no key.
            LevelKey::PageTree | LevelKey::Section | LevelKey::PanelLayout => Vec::new(),
        })
        .collect();
    let mut text = |f: &String| match read(&object, f) {
        Value::Error(_) => String::new(),
        v => v.text().to_lowercase(),
    };
    let search = def.inputs.iter().map(|i| i.of.iter().map(&mut text).collect()).collect();
    let by = def.sorts.iter().map(|s| read(&object, &s.format)).collect();
    Some((Row { object, item, keys, search }, by))
}

/// Whether a row of the view reads nothing but its device's tag and row of the device table (and
/// the parts of the project, for its type), so that only the rows of the devices that changed are
/// evaluated again ([`update_rows`]): the levels are built-in keys or the tag or the further
/// designations, and so are the filter and the texts of the inputs; it sorts by nothing but the tag.
pub fn is_local(def: &ViewDef) -> bool {
    let own = |f: &str| matches!(f.trim(), "" | "device.tag" | structure::FURTHER_DESIGNATIONS);
    def.root == ReportRoot::Device
        && def.sorts.is_empty()
        && own(&def.filter)
        && def.levels.iter().all(|l| match &l.by {
            LevelKey::Format(f) => own(f),
            _ => true,
        })
        && def.inputs.iter().flat_map(|i| &i.of).all(|f| own(f))
}

/// Whether an update of the rows evaluates only those of the devices that changed ([`update_rows`]):
/// the view is local, or it lists devices in the order of their tags and every row read only its own
/// device ([`ViewRows::own_reads`]). Not while a format failed: the message goes with its cause only
/// when all rows are evaluated.
pub fn updates_by_device(def: &ViewDef, rows: &ViewRows) -> bool {
    is_local(def) || (def.root == ReportRoot::Device && def.sorts.is_empty() && rows.own_reads && rows.error.is_none())
}

/// The order of the rows of a view that sorts by nothing: that of [`Index::sorted_tags`].
fn tag_order(a: &str, b: &str) -> Ordering {
    natural_cmp(a, b).then_with(|| a.cmp(b))
}

/// Brings `rows` of a view updated by device ([`updates_by_device`]) up to date for the devices
/// `tags`, which may have been added, removed or changed: their rows are made again from `prj` and
/// `idx`, the others kept. Gives how many rows were evaluated.
pub fn update_rows(prj: &Project, idx: &Index, def: &ViewDef, rows: &mut ViewRows, tags: &BTreeSet<String>) -> usize {
    debug_assert!(updates_by_device(def, rows));
    // shortcut: a few rows read faster through the pages than with a lookup made of all of them; the bound is a guess, measure it with `speed.rs`.
    let _kept = (reads_formats(def) && tags.len() > 16).then(|| keep_device_symbols(prj));
    fn tag_of(r: &Row) -> &str {
        match &r.object {
            Object::Device(t) => t,
            _ => "",
        }
    }
    // Devices without a symbol are listed too; they come and go with more than their own row.
    let unplaced: BTreeSet<&str> = unplaced::devices(prj, idx).into_iter().map(String::as_str).collect();
    let mut tags = tags.clone();
    tags.extend(rows.rows.iter().map(tag_of).filter(|t| !idx.devices.contains_key(*t) && !unplaced.contains(t)).map(String::from));
    let held: BTreeSet<&str> = rows.rows.iter().map(tag_of).filter(|t| unplaced.contains(t)).collect();
    tags.extend(unplaced.difference(&held).map(|t| t.to_string()));
    let mut evaluated = 0;
    for tag in &tags {
        let at = rows.rows.partition_point(|r| tag_order(tag_of(r), tag) == Ordering::Less);
        let held = rows.rows.get(at).is_some_and(|r| tag_of(r) == tag);
        let listed = idx.devices.contains_key(tag) || unplaced.contains(tag.as_str());
        let made = listed.then(|| row(prj, def, Object::Device(tag.clone()), None, &mut rows.error, &mut rows.own_reads)).flatten();
        evaluated += usize::from(listed);
        match (held, made) {
            (true, Some((r, _))) => rows.rows[at] = r,
            (true, None) => {
                rows.rows.remove(at);
            }
            (false, Some((r, _))) => rows.rows.insert(at, r),
            (false, None) => {}
        }
    }
    evaluated
}

/// The groups of the rows the inputs and the work area keep, below a root node with an empty key
/// and title. Runs no format. The titles are in the language of the moment.
pub fn tree(prj: &Project, def: &ViewDef, rows: &ViewRows, params: &ViewParams) -> Result<TreeNode, String> {
    let mut wanted: Vec<(usize, String)> = Vec::new();
    for (name, text) in &params.inputs {
        let i = def.inputs.iter().position(|i| i.name == *name).ok_or_else(|| tr_fmt!("The view {} has no input named {}", def.name, name))?;
        if !text.is_empty() {
            wanted.push((i, text.to_lowercase()));
        }
    }
    // The page of each row of a view of pages, by its place in the project.
    let at: HashMap<u64, usize> = if def.root == ReportRoot::Page { prj.pages.iter().enumerate().map(|(i, p)| (p.id, i)).collect() } else { HashMap::new() };
    let pages: Vec<usize> = rows.rows.iter().map(|r| if let Object::Page(id) = r.object { at.get(&id).copied().unwrap_or(usize::MAX) } else { usize::MAX }).collect();
    let in_filter = |i: usize| match (&rows.rows[i].object, params.pages) {
        (object, Some(_)) if params.current.as_ref() == Some(object) => true,
        (Object::Page(id), Some(kept)) => kept.contains(id),
        _ => true,
    };
    let in_area = |i: usize| match (&rows.rows[i].object, params.area) {
        (_, None) => true,
        (object, _) if params.current.as_ref() == Some(object) => true,
        (Object::Device(tag), Some(area)) => area.shows_device(tag),
        (Object::Page(_), Some(area)) => prj.pages.get(pages[i]).is_some_and(|p| area.shows_page(p)),
        _ => true,
    };
    let kept = |i: usize| in_area(i) && in_filter(i) && wanted.iter().all(|(w, text)| rows.rows[i].search[*w].iter().any(|t| t.contains(text.as_str())));
    let shown = (0..rows.rows.len()).filter(|&i| kept(i)).collect();
    let mut root = TreeNode::default();
    Grouping { prj, def, rows: &rows.rows, pages }.fill(&mut root, 0, shown);
    Ok(root)
}

/// The grouping of one run of [`tree`].
struct Grouping<'a> {
    prj: &'a Project,
    def: &'a ViewDef,
    rows: &'a [Row],
    /// The index of the page of each row in a view of pages.
    pages: Vec<usize>,
}

impl Grouping<'_> {
    /// Puts `rows` into `node`, grouped by the levels from `level` on.
    fn fill(&self, node: &mut TreeNode, level: usize, rows: Vec<usize>) {
        match self.def.levels.get(level).map(|l| &l.by) {
            None => node.rows = rows,
            Some(LevelKey::Structure) => {
                let mut groups = self.structures(level, &rows);
                if groups.iter().all(|g| g.0.is_empty()) {
                    return self.fill(node, level + 1, rows);
                }
                sort_groups(&self.prj.structures, &mut groups);
                node.children = structure_tree(self.prj, groups).into_iter().map(|n| self.structure_node(n, level)).collect();
            }
            Some(LevelKey::PageTree) => {
                let by_page: HashMap<usize, usize> = rows.iter().map(|&i| (self.pages[i], i)).collect();
                let shown: Vec<usize> = rows.iter().map(|&i| self.pages[i]).collect();
                node.children = crate::project::page_tree(self.prj, &shown).iter().map(|g| self.page_group(g, level, &by_page)).collect();
            }
            Some(LevelKey::Section) => {
                if self.prj.sections.is_empty() {
                    return self.fill(node, level + 1, rows);
                }
                let mut by_section: HashMap<u64, Vec<usize>> = HashMap::new();
                for i in rows {
                    by_section.entry(sections::of_page(self.prj, self.pages[i])).or_default().push(i);
                }
                self.section(node, level, 0, &mut by_section);
            }
            Some(LevelKey::PanelLayout) => {
                let enclosure = |i: usize| self.prj.pages.get(self.pages[i]).and_then(|p| p.kind.enclosure());
                let mut enclosures: Vec<(u64, Vec<usize>)> = Vec::new();
                let mut others = Vec::new();
                let mut among = None;
                for i in rows {
                    let Some(e) = enclosure(i) else {
                        others.push(i);
                        continue;
                    };
                    among.get_or_insert(others.len());
                    match enclosures.iter_mut().find(|p| p.0 == e) {
                        Some(p) => p.1.push(i),
                        None => enclosures.push((e, vec![i])),
                    }
                }
                self.fill(node, level + 1, others);
                if let Some(among) = among {
                    let mut group = TreeNode { key: format!("{}:", level + 1), title: tr("Panel layout").to_string(), among: Some(among), ..Default::default() };
                    for (e, rows) in enclosures {
                        let mut child = TreeNode { key: format!("{}:{e}", level + 1), title: crate::project::panel_title(self.prj, e), ..Default::default() };
                        self.fill(&mut child, level + 1, rows);
                        group.children.push(child);
                    }
                    group.count_rows();
                    node.children.push(group);
                }
            }
            Some(by) => {
                let mut groups: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
                for i in rows {
                    groups.entry(self.rows[i].keys[level][0].as_str()).or_default().push(i);
                }
                let mut groups: Vec<(&str, Vec<usize>)> = groups.into_iter().collect();
                groups.sort_by(|a, b| a.0.is_empty().cmp(&b.0.is_empty()).then_with(|| natural_cmp(a.0, b.0)));
                for (key, rows) in groups {
                    let title = match by {
                        _ if !key.is_empty() => key,
                        LevelKey::Type => tr("(no part)"),
                        _ => tr("(none)"),
                    };
                    let mut child = TreeNode { key: format!("{}:{key}", level + 1), title: title.to_string(), structured: node.structured, ..Default::default() };
                    self.fill(&mut child, level + 1, rows);
                    node.children.push(child);
                }
            }
        }
        node.count_rows();
    }

    /// A group of the page tree with the groups below it; `by_page` gives the row of a page.
    fn page_group(&self, g: &crate::project::Group, level: usize, by_page: &HashMap<usize, usize>) -> TreeNode {
        let title = if g.designation.is_empty() { tr("(no structure)").to_string() } else { crate::project::group_title(self.prj, g) };
        let mut node = TreeNode { key: format!("{}:{}", level + 1, g.designation), title, ..Default::default() };
        self.fill(&mut node, level + 1, g.pages.iter().map(|p| by_page[p]).collect());
        node.children.extend(g.children.iter().map(|c| self.page_group(c, level, by_page)));
        node.count_rows();
        node
    }

    /// The rows of the pages directly in the section `id` (0: none) into `node`, then every
    /// section below it, also those without pages shown; `by_section` gives the rows of each.
    fn section(&self, node: &mut TreeNode, level: usize, id: u64, by_section: &mut HashMap<u64, Vec<usize>>) {
        self.fill(node, level + 1, by_section.remove(&id).unwrap_or_default());
        for c in sections::children(self.prj, id) {
            let mut child = TreeNode { key: format!("{}:{c}", level + 1), title: sections::title(self.prj, c), ..Default::default() };
            self.section(&mut child, level, c, by_section);
            node.children.push(child);
        }
        node.count_rows();
    }

    /// The rows by structure: each under its own, then those listed there by a further designation.
    fn structures(&self, level: usize, rows: &[usize]) -> Vec<(String, Vec<usize>)> {
        let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
        let mut places: HashMap<&str, usize> = HashMap::new();
        let own = rows.iter().map(|&i| (i, &self.rows[i].keys[level][0]));
        let further = rows.iter().flat_map(|&i| self.rows[i].keys[level][1..].iter().map(move |k| (i, k)));
        for (i, key) in own.chain(further) {
            let at = *places.entry(key).or_insert_with(|| {
                groups.push((key.clone(), Vec::new()));
                groups.len() - 1
            });
            groups[at].1.push(i);
        }
        groups
    }

    /// A level of the structure tree: the groups of its own rows, then the deeper structures.
    fn structure_node(&self, n: Node<usize>, level: usize) -> TreeNode {
        let title = if n.structure.is_empty() { tr("(no structure)").to_string() } else { n.title };
        let mut node = TreeNode { key: format!("{}:{}", level + 1, n.structure), title, structured: true, ..Default::default() };
        self.fill(&mut node, level + 1, n.items);
        node.children.extend(n.children.into_iter().map(|c| self.structure_node(c, level)));
        node.count_rows();
        node
    }
}

/// The title of a row in a group ([`TreeNode::structured`]).
pub fn row_title(prj: &Project, def: &ViewDef, row: &Row, structured: bool) -> String {
    match &row.item {
        Some(_) if !def.leaf.trim().is_empty() => shown(value_of(prj, row, &def.leaf)),
        Some(item) => item.title(),
        None => object_title(prj, def, &row.object, structured),
    }
}

/// [`row_title`] of a row that is its object alone (a device, a page, a cable).
pub fn object_title(prj: &Project, def: &ViewDef, object: &Object, structured: bool) -> String {
    if !def.leaf.trim().is_empty() {
        return shown(value(prj, object, &def.leaf, &mut true));
    }
    match object {
        Object::Device(tag) => device_title(prj, tag, structured),
        other => other.title(prj),
    }
}

/// The texts of a row in the columns of the view.
pub fn cells(prj: &Project, def: &ViewDef, row: &Row) -> Vec<String> {
    def.columns.iter().map(|c| if c.format.trim().is_empty() { String::new() } else { shown(value_of(prj, row, &c.format)) }).collect()
}

/// The text of the format `format` at `object`: a cell of a list whose rows are their objects alone, which reads only
/// those on screen.
pub fn object_cell(prj: &Project, object: &Object, format: &str) -> String {
    if format.trim().is_empty() { String::new() } else { shown(value(prj, object, format, &mut true)) }
}

/// The value of a format at a row: the names of a numbering unit, a message, a comment or a place
/// from its [`Item`].
fn value_of(prj: &Project, row: &Row, text: &str) -> Value {
    item_value(prj, &row.object, row.item.as_deref(), text, &mut true)
}

/// The value of a format at a row: one name of its item is read without the interpreter, those in a longer
/// format are replaced by their values.
fn item_value(prj: &Project, object: &Object, item: Option<&Item>, text: &str, own: &mut bool) -> Value {
    let Some(item) = item else { return value(prj, object, text, own) };
    if let Some(v) = item.value(text) {
        return v;
    }
    let at = reads_at(Some(item));
    value(prj, at.as_ref().unwrap_or(object), &with_values(prj, item, text), own)
}

/// The format `text` with the names of `item` in it written as their values (`plug.side = "male"`), and the
/// properties of a function as `empty` for a side of a plug pin without a symbol, which is read at its plug.
fn with_values(prj: &Project, item: &Item, text: &str) -> String {
    let mut out = text.to_string();
    let Ok(expr) = parse(text) else { return out };
    let unplaced = matches!(item, Item::PlugSide(s) if s.place().is_none());
    let mut names: Vec<(Span, Value)> = paths(&expr)
        .into_iter()
        .filter_map(|segs| {
            let (last, before) = segs.split_last()?;
            if before.iter().any(|s| s.index.is_some()) {
                return None;
            }
            let path: Vec<String> = segs.iter().map(|s| s.name.clone()).collect();
            let named = if last.index.is_none() { item.value(&path.join(".")) } else { None };
            let v = named.or_else(|| (unplaced && only_of_functions(prj, &path)).then_some(Value::Empty))?;
            let end = match &last.index {
                Some(i) => i.span.end + text[i.span.end..].find(']')? + 1,
                None => last.span.end,
            };
            Some((Span { start: segs[0].span.start, end }, v))
        })
        .collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.0.start));
    for (span, v) in names {
        let kind = match v {
            Value::Bool(b) => Kind::Bool(b),
            Value::Num(n) => Kind::Num(n),
            Value::Empty => Kind::Empty,
            v => Kind::Text(v.text().to_string()),
        };
        out.replace_range(span.start..span.end, &print(&Expr { kind, span }));
    }
    out
}

/// Whether the names denote a property that a placed plug pin has and a device has not.
fn only_of_functions(prj: &Project, names: &[String]) -> bool {
    // Without a hop: `function.` counts as one from a device too, but leads nowhere there.
    let has = |class| naming(prj, &[class, ObjectClass::Part], names).map(|found| matches!(found, Some((0, _))));
    has(ObjectClass::Function) == Ok(true) && has(ObjectClass::Device) == Ok(false)
}

/// The object whose properties the formats of a row read, when it is not its own: a side of a plug pin reads
/// its placed symbol, or the plug.
fn reads_at(item: Option<&Item>) -> Option<Object> {
    match item {
        Some(Item::PlugSide(s)) => Some(s.reads()),
        _ => None,
    }
}

/// The sides with their objects, `side:<plug>:<pin> <side>`.
fn side_objects<'a>(sides: Vec<PlugSide>, keys: &'a mut Keys) -> impl Iterator<Item = (Object, PlugSide)> + 'a {
    sides.into_iter().map(|s| (keys.object("side", &s.row.plug, &format!("{} {}", s.row.label, s.row.side.name())), s))
}

/// The rows of the pins of `plug` and of the plug coupled with it, a row for each side, in plug order and with
/// no view applied: what the plug window shows.
pub fn side_rows(prj: &Project, an: &Analysis, plug: &str) -> Vec<Row> {
    side_objects(pair_sides(prj, an, plug), &mut Keys::default()).map(|(object, s)| Row { object, item: Some(Box::new(Item::PlugSide(s))), keys: Vec::new(), search: Vec::new() }).collect()
}

/// The wires of each cable by tag: page index, wire id and core.
pub type CableWires = std::collections::BTreeMap<String, Vec<(usize, u64, String)>>;

/// The place a row leads to, as page and item: the first main function of a device, else its
/// first auxiliary or other one, its first overview symbol or device box; the first wire of a
/// numbering unit; the first core of a cable (of the wires of each cable, `cables`:
/// [`openecraft_core::render::cable_wires`]); the target of a message; the symbol of a
/// channel, a terminal or a pin; the first place of an item of a harness.
pub fn target(idx: &Index, cables: &CableWires, row: &Row) -> Option<(usize, u64)> {
    match row.item.as_deref() {
        Some(Item::Unit(unit)) => return unit.wires.first().copied(),
        Some(Item::Issue(i)) => return i.issue.target,
        Some(Item::Comment(_) | Item::Unplaced(_)) => return None,
        Some(Item::PlcPoint(p, _)) => return p.place(),
        Some(Item::StripTerminal(t)) => return t.place,
        Some(Item::PlugContact(c)) => return c.place,
        Some(Item::PlugSide(s)) => return s.place(),
        Some(Item::Harness(h)) => return h.places.first().copied(),
        None => {}
    }
    let tag = match &row.object {
        Object::Device(tag) => tag,
        Object::Cable(tag) => return cables.get(tag)?.first().map(|c| (c.0, c.1)),
        _ => return None,
    };
    let dev = idx.devices.get(tag)?;
    [&dev.mains, &dev.auxs, &dev.others, &dev.overviews, &dev.boxes].into_iter().find_map(|locs| locs.first()).map(|l| (l.page, l.sym_id))
}

#[cfg(test)]
mod tests;
