//! The lines of the history about one page or device (roadmap 3.29): when it was changed, by whom and what of it, for the
//! Git pane, which looks up the commit of each line by its [`line_key`].
//!
//! The changes of a device are those of its row, its name and its functions, wherever they are drawn. A symbol names its
//! device by the tag only, so the lines are read from the newest to the oldest with the tags as they were at each line,
//! starting from those of the project now: a renamed device keeps the changes made under its old tag, and a symbol
//! counts for the device it belonged to then.
//!
//! [`deletions`] tells who deleted the objects a comparison misses, and when (roadmap 2.25).

use crate::compare::changes::{fields, Kind};
use crate::compare::page_name;
use crate::engine::journal::{Line, LineOp};
use crate::engine::object::{Object, ObjectKind, Place, PropRef, Value};
use crate::engine::op::FieldValue;
use crate::engine::{objects_on, Origin, TypedOp};
use crate::fsys::FileSystem;
use crate::model::structure::{Aspect, Dt};
use crate::model::structure_levels::{at_or_below, renamed};
use crate::model::{Page, Project, SymbolInst};
use crate::revision::{symbol_details, text_details, wire_details};
use crate::store::history::parse_time;
use crate::store::journal_history::{files, order, ordered, parse, read_checked, touches, Segment};
use openecraft_i18n::tr_const;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

/// The changes of a line that are named; an import can have thousands.
const NAMED: usize = 5;

/// What the history is asked about, by its id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Subject {
    Page(u64),
    Device(u64),
}

/// The kind of what a change touched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Object(ObjectKind),
    Device,
    /// The line gives the id of the object alone.
    Unknown,
    /// Fields of the project set whole: the line does not say which objects changed.
    Fields,
}

/// A change of a line.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub kind: Kind,
    pub what: What,
    /// The tag, the name of the page or the fields; empty where the object has no name.
    pub name: String,
    /// The names of the properties, in English or as the files have them.
    pub properties: Vec<String>,
}

/// A line of the history about the subject.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Its segment (`client/name`) and what it is found by in the segment of a commit.
    pub segment: String,
    pub key: [u8; 32],
    pub time: String,
    pub author: String,
    pub command: String,
    /// The first changes of the subject in it, and how many more it has.
    pub changes: Vec<Change>,
    pub more: usize,
}

/// What the history says about a subject.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    /// The newest line first.
    pub entries: Vec<Entry>,
    /// The pages and devices the history saw deleted and the project does not have, with their last names.
    pub gone: Vec<(Subject, String)>,
    /// The day before which a clean-up dropped the lines.
    pub cleaned: Option<String>,
}

/// The names and the structure of a project, from which those at each line are found.
#[derive(Clone, Debug, Default)]
pub struct Names {
    /// The tag of each symbol with the page it is on, and the name of each page, by their ids.
    symbols: HashMap<u64, (String, u64)>,
    pages: HashMap<u64, String>,
    /// The id of each tag.
    devices: HashMap<String, u64>,
    /// The structure of each page and of the structure boxes and areas on it, by their ids, with the page.
    structures: HashMap<u64, (u64, Dt)>,
    /// The aspect of each level: the rename of one names it by the id alone.
    levels: HashMap<u64, Aspect>,
}

impl Names {
    pub fn of(prj: &Project) -> Names {
        let symbols = prj.pages.iter().flat_map(|page| page.symbols.iter().map(|s| (s.id, (s.tag.clone(), page.id))));
        Names {
            symbols: symbols.collect(),
            pages: prj.pages.iter().map(|page| (page.id, page_name(page))).collect(),
            devices: prj.names.iter().map(|(tag, id)| (tag.clone(), *id)).collect(),
            structures: prj.pages.iter().flat_map(structures_on).collect(),
            levels: prj.structures.segments.iter().map(|s| (s.id, s.aspect)).collect(),
        }
    }

    /// Whether `page` or a box on it is at the level `id` or below it, which is named `level`.
    fn is_at(&self, page: u64, id: u64, level: &str) -> bool {
        self.levels.get(&id).is_some_and(|aspect| self.structures.values().any(|(on, dt)| *on == page && at_or_below(*aspect, dt.get(*aspect), level)))
    }

    fn device(&self, tag: &str) -> Option<u64> {
        // A line of version 2 may name a device by its id.
        let by_id = tag.strip_prefix(crate::model::structure_refs::PENDING_MARK).and_then(|id| id.parse().ok());
        by_id.or_else(|| self.devices.get(tag).copied())
    }

    /// Whether `op` changes `subject` or something of it, by these names: those `after` the line or those before it.
    fn concern(&self, op: &LineOp, subject: Subject, after: bool) -> bool {
        let (LineOp::Typed(typed), Subject::Device(device)) = (op, subject) else {
            return match (op, subject) {
                (LineOp::Typed(TypedOp::RenameSegment { id, before, after: new }), Subject::Page(page)) => self.is_at(page, *id, if after { new } else { before }),
                (LineOp::Typed(_), Subject::Page(id) | Subject::Device(id)) => touches(op, id),
                (LineOp::ReplaceProject, _) => true,
                (LineOp::Fields(fields), Subject::Page(_)) => fields.iter().any(|f| f == "pages"),
                (LineOp::Fields(fields), Subject::Device(_)) => fields.iter().any(|f| matches!(f.as_str(), "pages" | "devices" | "names")),
            };
        };
        let is = |tag: &str| self.device(tag) == Some(device);
        match typed {
            TypedOp::Device { tag, id, .. } => id.map_or_else(|| is(tag), |id| id == device),
            TypedOp::Create { object, .. } if after => symbols_of(object).iter().any(|s| is(&s.tag)),
            TypedOp::Delete { object, .. } if !after => symbols_of(object).iter().any(|s| is(&s.tag)),
            TypedOp::Update { before, after: new, .. } => symbols_of(if after { new } else { before }).iter().any(|s| is(&s.tag)),
            TypedOp::SetProp { prop: PropRef::SymbolTag, before, after: new, .. } => matches!(if after { new } else { before }, Value::Text(tag) if is(tag)),
            TypedOp::SetProp { object, .. } | TypedOp::Move { object, .. } | TypedOp::Reorder { object, .. } => self.symbols.get(object).is_some_and(|(tag, _)| is(tag)),
            _ => touches(op, device),
        }
    }

    /// The change `op` is for `subject`, with the names after its line; none for one that names no object.
    fn change(&self, op: &LineOp, subject: Subject) -> Option<Change> {
        let LineOp::Typed(op) = op else {
            let name = if let LineOp::Fields(fields) = op { fields.join(", ").replace('_', " ") } else { String::new() };
            return Some(Change { kind: Kind::Changed, what: What::Fields, name, properties: Vec::new() });
        };
        let whole = |kind: Kind, what: What, name: String| Change { kind, what, name, properties: Vec::new() };
        let object = |kind: Kind, object: &Object| {
            let name = match object {
                Object::Page(page) => page_name(page),
                Object::Symbol(symbol) => symbol.tag.clone(),
                _ => String::new(),
            };
            whole(kind, What::Object(object.kind()), name)
        };
        // Where the line has the id of an object alone.
        let known = |kind: Kind, id: u64| match (self.pages.get(&id), self.symbols.get(&id)) {
            (Some(name), _) => whole(kind, What::Object(ObjectKind::Page), name.clone()),
            (_, Some((tag, _))) => whole(kind, What::Object(ObjectKind::Symbol), tag.clone()),
            _ => whole(kind, What::Unknown, String::new()),
        };
        let row = |before: bool, after: bool| match (before, after) {
            (false, true) => Kind::Added,
            (true, false) => Kind::Removed,
            _ => Kind::Changed,
        };
        Some(match op {
            TypedOp::Create { object: o, .. } => object(Kind::Added, o),
            TypedOp::Delete { object: o, .. } => object(Kind::Removed, o),
            TypedOp::Update { before, after, .. } => Change { properties: updated(before, after), ..object(Kind::Changed, after) },
            TypedOp::SetProp { object: id, prop, .. } => {
                let (kind, title) = property(*prop);
                Change { what: What::Object(kind), properties: vec![title.to_string()], ..known(Kind::Changed, *id) }
            }
            TypedOp::Move { object: id, .. } | TypedOp::Reorder { object: id, .. } => known(Kind::Moved, *id),
            TypedOp::Device { tag, before, after, .. } => {
                let properties = if let (Some(before), Some(after)) = (before, after) { fields(before, after).into_iter().map(|(name, ..)| name).collect() } else { Vec::new() };
                Change { properties, ..whole(row(before.is_some(), after.is_some()), What::Device, tag.clone()) }
            }
            TypedOp::DeviceId { tag, before, after } => whole(row(before.is_some(), after.is_some()), What::Device, tag.clone()),
            TypedOp::RenameDevice { after, .. } => Change { properties: vec![tr_const!("Device tag").into()], ..whole(Kind::Changed, What::Device, after.clone()) },
            TypedOp::ForeignKey { system, .. } => whole(Kind::Changed, What::Unknown, system.clone()),
            // The structure of the page, as when it is set on the page itself.
            TypedOp::RenameSegment { .. } => {
                let Subject::Page(page) = subject else { return None };
                Change { properties: vec![tr_const!("Structure").into()], ..known(Kind::Changed, page) }
            }
            _ => return None,
        })
    }

    /// The changes of property values of `subject` or something of it: an op sets those of the whole project.
    fn values(&self, op: &LineOp, subject: Subject) -> Vec<Change> {
        let LineOp::Typed(TypedOp::SetField { before, after }) = op else { return Vec::new() };
        let (FieldValue::property_rows(before), FieldValue::property_rows(after)) = (&**before, &**after) else { return Vec::new() };
        let change = |id: u64| {
            let symbol = self.symbols.get(&id);
            let (what, name) = match subject {
                Subject::Page(page) if page == id => (What::Object(ObjectKind::Page), self.pages.get(&id).cloned().unwrap_or_default()),
                Subject::Page(page) => (What::Object(ObjectKind::Symbol), symbol.filter(|(_, on)| *on == page)?.0.clone()),
                Subject::Device(device) if device == id => (What::Device, self.devices.iter().find(|(_, of)| **of == id).map(|(tag, _)| tag.clone()).unwrap_or_default()),
                Subject::Device(device) => (What::Object(ObjectKind::Symbol), symbol.filter(|(tag, _)| self.device(tag) == Some(device))?.0.clone()),
            };
            Some(Change { kind: Kind::Changed, what, name, properties: vec![tr_const!("Properties").into()] })
        };
        before.changed_objects(after).into_iter().filter_map(change).collect()
    }

    /// Takes the structure back to that before `op`.
    fn rewind_structure(&mut self, op: &TypedOp) {
        match op {
            TypedOp::Create { at, object } => structures_of(object, at.parent).iter().for_each(|(id, _)| _ = self.structures.remove(id)),
            TypedOp::Delete { at: Place { parent: page, .. }, object } | TypedOp::Update { page, before: object, .. } => self.structures.extend(structures_of(object, *page)),
            TypedOp::Move { object, from, .. } => {
                if let Some((page, _)) = self.structures.get_mut(object) {
                    *page = from.parent;
                }
            }
            TypedOp::SetProp { object, prop, before: Value::Text(before), .. } => {
                let aspect = match prop {
                    PropRef::PageFunction => Aspect::Function,
                    PropRef::PageInstallation => Aspect::Installation,
                    PropRef::PageLocation => Aspect::Location,
                    PropRef::PageProduct => Aspect::Product,
                    _ => return,
                };
                if let Some((_, dt)) = self.structures.get_mut(object) {
                    *dt.get_mut(aspect) = before.clone();
                }
            }
            TypedOp::RenameSegment { id, before, after } => {
                let Some(aspect) = self.levels.get(id).copied() else { return };
                for (_, dt) in self.structures.values_mut() {
                    if let Some(old) = renamed(aspect, dt.get(aspect), after, before) {
                        *dt.get_mut(aspect) = old;
                    }
                }
            }
            // The levels removed since.
            TypedOp::SetField { before, .. } => {
                if let FieldValue::structures(before) = &**before {
                    self.levels.extend(before.segments.iter().map(|s| (s.id, s.aspect)));
                }
            }
            _ => {}
        }
    }

    /// Takes the names back to those before `op`.
    fn rewind(&mut self, op: &TypedOp) {
        self.rewind_structure(op);
        match op {
            TypedOp::Create { object, .. } => symbols_of(object).iter().for_each(|s| _ = self.symbols.remove(&s.id)),
            TypedOp::Delete { at: Place { parent: page, .. }, object } | TypedOp::Update { page, before: object, .. } => {
                let page = if let Object::Page(page) = object { page.id } else { *page };
                self.symbols.extend(symbols_of(object).iter().map(|s| (s.id, (s.tag.clone(), page))));
                if let Object::Page(page) = object {
                    self.pages.insert(page.id, page_name(page));
                }
            }
            TypedOp::SetProp { object, page, prop: PropRef::SymbolTag, before: Value::Text(tag), .. } => _ = self.symbols.insert(*object, (tag.clone(), *page)),
            TypedOp::Move { object, from, .. } => {
                if let Some((_, page)) = self.symbols.get_mut(object) {
                    *page = from.parent;
                }
            }
            TypedOp::DeviceId { tag, before, .. } => match before {
                Some(id) => _ = self.devices.insert(tag.clone(), *id),
                None => _ = self.devices.remove(tag),
            },
            TypedOp::RenameDevice { id, before, after } => {
                self.devices.remove(after);
                self.devices.insert(before.clone(), *id);
            }
            _ => {}
        }
    }
}

fn symbols_of(object: &Object) -> &[SymbolInst] {
    match object {
        Object::Page(page) => &page.symbols,
        Object::Symbol(symbol) => std::slice::from_ref(symbol),
        _ => &[],
    }
}

/// The structure of a page and of the structure boxes and areas on it, by their ids, with the page.
fn structures_on(page: &Page) -> impl Iterator<Item = (u64, (u64, Dt))> + '_ {
    let boxes = page.structure_boxes.iter().map(|b| (b.id, &b.structure)).chain(page.regions.iter().map(|r| (r.id, &r.assigns)));
    std::iter::once((page.id, (page.id, Dt::of_page(page)))).chain(boxes.map(|(id, dt)| (id, (page.id, dt.clone()))))
}

/// The structures `object` has, on the page `page` where it is none itself.
fn structures_of(object: &Object, page: u64) -> Vec<(u64, (u64, Dt))> {
    match object {
        Object::Page(page) => structures_on(page).collect(),
        Object::StructureBox(b) => vec![(b.id, (page, b.structure.clone()))],
        Object::Region(r) => vec![(r.id, (page, r.assigns.clone()))],
        _ => Vec::new(),
    }
}

/// The properties of an object that differ.
fn updated(before: &Object, after: &Object) -> Vec<String> {
    let details = match (before, after) {
        (Object::Symbol(a), Object::Symbol(b)) => symbol_details(a, b),
        (Object::Wire(a), Object::Wire(b)) => wire_details(a, b),
        (Object::Text(a), Object::Text(b)) => text_details(a, b),
        _ => Vec::new(),
    };
    details.into_iter().map(|d| d.field.to_string()).collect()
}

/// What has the property and its name, as the comparison of two projects has it.
fn property(prop: PropRef) -> (ObjectKind, &'static str) {
    let title = match prop {
        PropRef::PageName => tr_const!("Page name"),
        PropRef::PageDescription => tr_const!("Description"),
        PropRef::PageSection => tr_const!("Section"),
        PropRef::PageFunction | PropRef::PageInstallation | PropRef::PageLocation | PropRef::PageProduct | PropRef::PageDesignation => tr_const!("Structure"),
        PropRef::PageLocked => tr_const!("Locked"),
        PropRef::PageCondition => tr_const!("Condition"),
        PropRef::PageTitleBlock => tr_const!("Title block"),
        PropRef::PageFrame => tr_const!("Plot frame"),
        PropRef::PageScale => tr_const!("Scale"),
        PropRef::PageGrid => tr_const!("Grid"),
        PropRef::PagePlan | PropRef::PageModel | PropRef::PageMountingFace | PropRef::PageMountingViews | PropRef::PageTagLegendAt | PropRef::PageHideEnclosureInfo | PropRef::PageHideScale | PropRef::PageMountingDefaults => tr_const!("View"),
        PropRef::PageType => tr_const!("Page type"),
        PropRef::SymbolTag => return (ObjectKind::Symbol, tr_const!("Device tag")),
        PropRef::SymbolLabel => return (ObjectKind::Symbol, tr_const!("Designation")),
        PropRef::SymbolFunctionText => return (ObjectKind::Symbol, tr_const!("Function text")),
        PropRef::SymbolPos => return (ObjectKind::Symbol, tr_const!("Position")),
        PropRef::SymbolRot => return (ObjectKind::Symbol, tr_const!("Rotation")),
        PropRef::SymbolMirror => return (ObjectKind::Symbol, tr_const!("Mirrored")),
    };
    (ObjectKind::Page, title)
}

/// What a line of a segment is found by, whatever its line end: its hash.
pub fn line_key(text: &[u8]) -> [u8; 32] {
    let text = text.strip_suffix(b"\n").unwrap_or(text);
    blake3::hash(text.strip_suffix(b"\r").unwrap_or(text)).into()
}

/// The lines of the history of `project_dir` about `subject`. `names`: those of the project now.
pub fn about(fs: &dyn FileSystem, project_dir: &Path, mut names: Names, subject: Subject) -> About {
    let (segments, contents): (Vec<Segment>, Vec<Vec<u8>>) = files(fs, project_dir).map(|(client, name, bytes)| (parse(&client, &name, &bytes), bytes)).unzip();
    let mut found = About { cleaned: segments.iter().map(|s| &s.cleaned).filter(|day| !day.is_empty()).max().cloned(), ..Default::default() };
    let mut known: HashSet<Subject> = names.pages.keys().map(|id| Subject::Page(*id)).chain(names.devices.values().map(|id| Subject::Device(*id))).collect();
    for (at, n) in order(&segments).into_iter().rev() {
        let (segment, line) = (&segments[at], &segments[at].lines[n]);
        // Conflicts kept for the user, no change of the project.
        if line.command == crate::store::replay::UNDECIDED {
            continue;
        }
        for op in line.ops.iter().rev() {
            let gone = match op {
                LineOp::Typed(TypedOp::Delete { object: Object::Page(page), .. }) => (Subject::Page(page.id), page_name(page)),
                LineOp::Typed(TypedOp::DeviceId { tag, before: Some(id), after }) if *after != Some(*id) => (Subject::Device(*id), tag.clone()),
                _ => continue,
            };
            if known.insert(gone.0) {
                found.gone.push(gone);
            }
        }
        let values: Vec<Change> = line.ops.iter().flat_map(|op| names.values(op, subject)).collect();
        let after: Vec<(bool, Option<Change>)> = line.ops.iter().map(|op| (names.concern(op, subject, true), names.change(op, subject))).collect();
        for op in line.ops.iter().rev() {
            if let LineOp::Typed(op) = op {
                names.rewind(op);
            }
        }
        let mut changes: Vec<Change> = Vec::new();
        let named = line.ops.iter().zip(after).filter_map(|(op, (concerned, change))| change.filter(|_| concerned || names.concern(op, subject, false)));
        for change in named.chain(values) {
            match changes.iter_mut().find(|c| (c.kind, c.what, &c.name) == (change.kind, change.what, &change.name)) {
                Some(same) => change.properties.into_iter().for_each(|p| if !same.properties.contains(&p) { same.properties.push(p) }),
                None => changes.push(change),
            }
        }
        if changes.is_empty() {
            continue;
        }
        let more = changes.len().saturating_sub(NAMED);
        changes.truncate(NAMED);
        let whole = &contents[at][..segment.ends[n] as usize];
        let start = whole[..whole.len() - 1].iter().rposition(|b| *b == b'\n').map_or(0, |end| end + 1);
        let (time, author, command) = (line.time.clone(), line.author.clone(), line.command.clone());
        found.entries.push(Entry { segment: segment.id(), key: line_key(&whole[start..]), time, author, command, changes, more });
    }
    found
}

/// The line of the history that deleted an object.
#[derive(Clone, Debug, PartialEq)]
pub struct Deletion {
    /// UTC, as the line has it.
    pub time: String,
    /// Empty in a line written before the history kept it.
    pub author: String,
    pub client: String,
    pub session: String,
    pub front_end: Origin,
    pub command: String,
}

/// What [`deletions`] finds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deletions {
    /// By the id of the object.
    pub found: BTreeMap<u64, Deletion>,
    /// The day before which a clean-up dropped the lines.
    pub cleaned: Option<String>,
    /// A part of the history is damaged or cannot be read: a later deletion can be in it, so the ones found are uncertain.
    pub incomplete: bool,
}

/// The lines in the order of their times: two computers number their lines alike, so after a merge the number does not
/// say which was last. The lines of one computer stay in their order, whatever its clock did, and a line without a time
/// stays behind the one before it.
fn by_time(lines: Vec<&Line>) -> Vec<&Line> {
    let (mut latest, mut last) = (HashMap::new(), i64::MIN);
    let mut timed: Vec<(i64, &Line)> = Vec::with_capacity(lines.len());
    for line in lines {
        let of_client = latest.entry(line.client.as_str()).or_insert(i64::MIN);
        last = parse_time(&line.time).unwrap_or(last).max(*of_client);
        *of_client = last;
        timed.push((last, line));
    }
    timed.sort_by_key(|(time, _)| *time);
    timed.into_iter().map(|(_, line)| line).collect()
}

/// The ids an op takes out of the project and those it puts in: a page with everything on it. An op that sets a list
/// whole, as that of the cables, names the ids only one side of it has.
fn gone_and_come(op: &TypedOp) -> (Vec<u64>, Vec<u64>) {
    let within = |object: &Object| {
        let mut ids = vec![object.id()];
        if let Object::Page(page) = object {
            objects_on(page, |_, id| ids.push(id));
        }
        ids
    };
    let differ = |before: Vec<u64>, after: Vec<u64>| {
        let (old, new): (HashSet<u64>, HashSet<u64>) = (before.iter().copied().collect(), after.iter().copied().collect());
        (before.into_iter().filter(|id| !new.contains(id)).collect(), after.into_iter().filter(|id| !old.contains(id)).collect())
    };
    match op {
        TypedOp::Create { object, .. } => (Vec::new(), within(object)),
        TypedOp::Delete { object, .. } => (within(object), Vec::new()),
        TypedOp::Update { before, after, .. } => differ(within(before), within(after)),
        TypedOp::DeviceId { before, after, .. } => differ(before.iter().copied().collect(), after.iter().copied().collect()),
        TypedOp::SetField { before, after } => match (&**before, &**after) {
            (FieldValue::cables(a), FieldValue::cables(b)) => differ(a.iter().map(|c| c.id).collect(), b.iter().map(|c| c.id).collect()),
            (FieldValue::harnesses(a), FieldValue::harnesses(b)) => differ(a.iter().map(|h| h.id).collect(), b.iter().map(|h| h.id).collect()),
            (FieldValue::layout(a), FieldValue::layout(b)) => differ(a.enclosures.iter().map(|e| e.id).collect(), b.enclosures.iter().map(|e| e.id).collect()),
            _ => Default::default(),
        },
        _ => Default::default(),
    }
}

/// The fields of the project that hold the objects of the kind `object`, as [`crate::compare::changes::ObjectChange`]
/// names it.
fn fields_of(object: &str) -> &'static [&'static str] {
    match object {
        "Device" | "Terminal strip" | "Plug" | "PLC card" => &["devices", "names"],
        "Cable" => &["cables"],
        "Harness" => &["harnesses"],
        "Enclosure" => &["layout"],
        // The pages and what is on them.
        _ => &["pages"],
    }
}

/// Who deleted each of `removed`, objects the project no longer has by id and kind (as
/// [`crate::compare::changes::ObjectChange::object`]), and when: the last line of the history of `project_dir` that took
/// it away. An object is left out when the history does not say so: its line was cleaned up, a later line put the object
/// back, so that something else took it away, or a later line set the field that holds it whole or replaced the project,
/// which may have done either. Once `cancelled` says so, the history is read no further and what is given means nothing.
pub fn deletions<'a>(fs: &dyn FileSystem, project_dir: &Path, removed: impl IntoIterator<Item = (u64, &'a str)>, cancelled: &dyn Fn() -> bool) -> Deletions {
    let mut wanted: HashMap<u64, &[&str]> = removed.into_iter().map(|(id, object)| (id, fields_of(object))).collect();
    let (segments, whole) = read_checked(fs, project_dir, cancelled);
    let mut out = Deletions { cleaned: segments.iter().map(|s| &s.cleaned).filter(|day| !day.is_empty()).max().cloned(), incomplete: !whole, ..Default::default() };
    for line in by_time(ordered(&segments)).into_iter().rev() {
        if wanted.is_empty() || cancelled() {
            break;
        }
        // Conflicts kept for the user, no change of the project.
        if line.command == crate::store::replay::UNDECIDED {
            continue;
        }
        for op in line.ops.iter().rev() {
            let op = match op {
                LineOp::Typed(op) => op,
                LineOp::Fields(set) => {
                    wanted.retain(|_, held| !set.iter().any(|field| held.contains(&field.as_str())));
                    continue;
                }
                LineOp::ReplaceProject => return out,
            };
            let (gone, come) = gone_and_come(op);
            for id in gone.into_iter().filter(|id| wanted.remove(id).is_some()) {
                let (time, author, client) = (line.time.clone(), line.author.clone(), line.client.clone());
                out.found.insert(id, Deletion { time, author, client, session: line.session.clone(), front_end: line.front_end, command: line.command.clone() });
            }
            come.iter().for_each(|id| _ = wanted.remove(id));
        }
    }
    out
}

#[cfg(test)]
mod tests;
