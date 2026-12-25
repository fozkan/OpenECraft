//! What a transaction changed, as a set of inputs of the query engine
//! (`openecraft-query`, roadmap 2.4): pages and enclosures by their hidden id, the other
//! top-level fields of the project as coarse areas, the rows of the device table by their tag
//! beside their area. Found from the patch of the transaction, the one diff of the engine.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use openecraft_query::{Key, StableKey};

use crate::engine::{Change, FieldValue, Object, ObjectKind, Op, Patch, PropRef, TypedOp, PROJECT};
use crate::model::structure::{Aspect, Dt};
use crate::model::structure_levels::at_or_below;
use crate::model::{Layout, Page, Project};

/// One input that can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Input {
    /// A page (hidden id) that was added, removed or edited.
    Page(u64),
    /// The list of pages: one added or removed, or the order changed.
    Pages,
    /// An enclosure of the panel layout (hidden id), as `Page`.
    Enclosure(u64),
    /// The panel layout beyond its enclosures (and their order).
    Layout,
    /// Any other top-level field of the project, by its name (library, settings, side tables).
    Area(&'static str),
    /// A row of the device table, by the hash of its tag ([`Input::device`]), always beside
    /// `Area("devices")`; 0: any row (a change that names none).
    Device(u64),
    /// A row of a group of records kept by a stable id (`"devices"`: the device table by the id of the device,
    /// [`crate::model::by_device`]), always beside the input of the group; 0: any row of the group.
    Record(&'static str, u64),
    /// Everything: the history no longer knows the changes.
    All,
}

impl Input {
    /// The key of the input in a query database.
    pub fn key(&self) -> Key {
        match self {
            Input::Page(id) => Key::new("page", id),
            Input::Pages => Key::new("pages", &()),
            Input::Enclosure(id) => Key::new("enclosure", id),
            Input::Layout => Key::new("layout", &()),
            Input::Area(name) => Key::new("area", *name),
            Input::Device(hash) => Key::new("device", hash),
            Input::Record(group, id) => Key::new(group, id),
            Input::All => Key::new("all", &()),
        }
    }

    /// The input of the device row `tag`: the stable hash of the tag, never 0.
    pub fn device(tag: &str) -> Input {
        let mut h = openecraft_query::Fnv::new();
        tag.feed(&mut h);
        Input::Device(h.finish().max(1))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeSet(pub BTreeSet<Input>);

impl ChangeSet {
    /// The change set of everything.
    pub fn all() -> ChangeSet {
        ChangeSet(BTreeSet::from([Input::All]))
    }

    /// The inputs changed by `patch`.
    pub fn of_patch(patch: &Patch) -> ChangeSet {
        let mut out = BTreeSet::new();
        for c in &patch.changes {
            match (&*c.before, &*c.after) {
                (FieldValue::pages(a), FieldValue::pages(b)) => by_id(a.as_arcs(), b.as_arcs(), |p| p.id, Input::Page, Input::Pages, &mut out),
                (FieldValue::layout(a), FieldValue::layout(b)) => layout(a, b, &mut out),
                (FieldValue::devices(a), FieldValue::devices(b)) => {
                    let changed: Vec<(&String, Option<u64>)> = a.iter().filter(|(tag, row)| b.get(tag.as_str()) != Some(*row)).map(|(tag, _)| (tag, a.id_of(tag.as_str()))).chain(b.keys().filter(|tag| a.get(tag.as_str()).is_none()).map(|tag| (tag, b.id_of(tag.as_str())))).collect();
                    let mut rows: BTreeSet<Input> = changed.iter().map(|(tag, _)| Input::device(tag)).collect();
                    // A row whose id is pending ([`crate::model::by_device::is_pending`]) names no record.
                    rows.extend(changed.iter().map(|(_, id)| Input::Record("devices", id.filter(|id| !crate::model::by_device::is_pending(*id)).unwrap_or(0))));
                    // The field differs beyond its rows (their ids): no row named, any may differ.
                    if changed.is_empty() {
                        rows.extend([Input::Device(0), Input::Record("devices", 0)]);
                    }
                    out.insert(Input::Area("devices"));
                    out.extend(rows);
                }
                _ => {
                    out.insert(Input::Area(c.field()));
                }
            }
        }
        ChangeSet(out)
    }

    /// The inputs changed by `ops`.
    pub fn of_ops(ops: &[Op]) -> ChangeSet {
        let mut set = ChangeSet::default();
        for op in ops {
            match op {
                Op::Rebase(p) => set.extend(&ChangeSet::of_patch(p)),
                Op::ReplaceProject => return ChangeSet::all(),
                Op::Typed(t) => set.of_typed(t),
            }
        }
        set
    }

    /// [`ChangeSet::of_ops`] for ops that were applied: `prj` is the project after them, which names the
    /// pages a [`TypedOp::RenameSegment`] or a [`TypedOp::SwitchOption`] changed (the op alone cannot) and the
    /// page that holds an object changed, which may have moved off the page its op names.
    pub fn of_ops_in(ops: &[Op], prj: &Project) -> ChangeSet {
        let mut set = ChangeSet::default();
        for op in ops {
            match op {
                Op::Typed(TypedOp::SwitchOption { option, .. }) => set.of_switch(Switched::of(prj, option, ops)),
                Op::Typed(TypedOp::RenameSegment { id, after, .. }) => set.of_rename(prj, *id, after),
                // The id of the op, and that of the row in the project after it, else of the device (a row deleted); a
                // device deleted with it has its `DeviceId` op, which names the id.
                Op::Typed(TypedOp::Device { tag, id, .. }) => {
                    let held = prj.devices.id_of(tag.as_str()).filter(|id| !crate::model::by_device::is_pending(*id)).or_else(|| prj.names.get(tag.as_str()).copied());
                    set.0.extend([Input::Area("devices"), Input::device(tag), Input::Record("devices", held.or(*id).unwrap_or(0))]);
                    set.0.extend(id.map(|id| Input::Record("devices", id)));
                }
                // An op applies wherever its object is, whatever page it names.
                Op::Typed(op @ (TypedOp::SetProp { object, page, .. } | TypedOp::Update { object, page, .. })) => {
                    set.of_typed(op);
                    set.0.extend(page_with(prj, *object, *page).map(Input::Page));
                }
                op => set.extend(&ChangeSet::of_ops(std::slice::from_ref(op))),
            }
        }
        set
    }

    /// The level `after` of the row `id` came from a rename: the pages and the fields that hold it or a
    /// level below it. Everything the op can reach when the row is not there.
    fn of_rename(&mut self, prj: &Project, id: u64, after: &str) {
        let Some(aspect) = prj.structures.segments.iter().find(|s| s.id == id).map(|s| s.aspect) else {
            return self.of_typed(&TypedOp::RenameSegment { id, before: String::new(), after: after.into() });
        };
        let holds = |text: &str| at_or_below(aspect, text, after);
        let page_holds = |pg: &Page| holds(Dt::of_page(pg).get(aspect)) || pg.held_structures().any(|dt| holds(dt.get(aspect)));
        self.0.extend(prj.pages.iter().filter(|pg| page_holds(pg)).map(|pg| Input::Page(pg.id)));
        self.0.insert(Input::Area("structures"));
        let level = |a: Aspect, text: &str| a == aspect && holds(text);
        if prj.report_blocks.iter().any(|b| level(Aspect::Function, &b.function) || level(Aspect::Location, &b.location)) {
            self.0.insert(Input::Area("report_blocks"));
        }
        if prj.preplanning.segments.iter().any(|s| level(Aspect::Function, &s.function) || level(Aspect::Location, &s.location)) {
            self.0.insert(Input::Area("preplanning"));
        }
        if prj.whole_pages().skip(prj.pages.len()).any(page_holds) || prj.model_options.lost_structures().any(|dt| holds(dt.get(aspect))) {
            self.0.insert(Input::Area("model_options"));
        }
    }

    /// An option was switched: the pages that hold something of it, in effect or not. Every page where that is not known.
    fn of_switch(&mut self, content: Option<Switched>) {
        self.0.insert(Input::Area("model_options"));
        let Some(content) = content else {
            self.0.insert(Input::Pages);
            return;
        };
        if !content.pages.is_empty() {
            self.0.insert(Input::Pages);
        }
        self.0.extend(content.pages.iter().map(|pg| Input::Page(pg.id)));
        self.0.extend(content.on.iter().map(|page| Input::Page(*page)));
    }

    /// A page object that is created, deleted or moved changes its page; a page changes the
    /// list of pages too; a property changes the page it is on.
    fn of_typed(&mut self, op: &TypedOp) {
        let page = |s: &mut ChangeSet, id: u64| {
            if id != PROJECT {
                s.0.insert(Input::Page(id));
            }
        };
        match op {
            TypedOp::Create { at, object } | TypedOp::Delete { at, object } => match object {
                Object::Page(pg) => {
                    self.0.extend([Input::Pages, Input::Page(pg.id)]);
                }
                _ => page(self, at.parent),
            },
            TypedOp::SetProp { object, page: on, .. } | TypedOp::Update { object, page: on, .. } => page(self, if *on == PROJECT { *object } else { *on }),
            TypedOp::Move { from, to, .. } => {
                page(self, from.parent);
                page(self, to.parent);
            }
            // An op without the id of the device does not name the row ([`ChangeSet::of_ops_in`] does): any row.
            TypedOp::Device { tag, id, .. } => {
                self.0.extend([Input::Area("devices"), Input::device(tag), Input::Record("devices", id.unwrap_or(0))]);
            }
            TypedOp::DeviceId { tag, before, after } => {
                self.0.extend([Input::Area("devices"), Input::Area("names"), Input::device(tag)]);
                self.0.extend([before, after].into_iter().flatten().map(|id| Input::Record("devices", *id)));
            }
            TypedOp::RenameDevice { id, before, after } => {
                self.0.extend([Input::Area("devices"), Input::Area("names"), Input::device(before), Input::device(after), Input::Record("devices", *id)]);
            }
            TypedOp::PartRow { .. } => {
                self.0.insert(Input::Area("parts"));
            }
            TypedOp::ForeignKey { .. } => {
                self.0.insert(Input::Area("foreign_keys"));
            }
            TypedOp::Allocate { .. } => {
                self.0.insert(Input::Area("numbering"));
            }
            TypedOp::Record { id, .. } => {
                self.0.extend([Input::Area("records"), Input::Record("records", *id)]);
            }
            TypedOp::Reorder { object, parent, .. } => match parent {
                &PROJECT => self.0.extend([Input::Pages, Input::Page(*object)]),
                parent => page(self, *parent),
            },
            // The op alone does not name the pages: all may differ ([`ChangeSet::of_ops_in`] names them).
            TypedOp::RenameSegment { .. } => {
                self.0.extend([Input::Pages, Input::Area("structures"), Input::Area("report_blocks"), Input::Area("preplanning"), Input::Area("model_options")]);
            }
            TypedOp::SwitchOption { .. } => self.of_switch(None),
            TypedOp::SetField { before, after } => self.extend(&ChangeSet::of_patch(&Patch { changes: vec![Change { before: before.clone(), after: after.clone() }] })),
        }
    }

    pub fn extend(&mut self, other: &ChangeSet) {
        self.0.extend(other.0.iter().copied());
    }

    pub fn contains(&self, input: Input) -> bool {
        self.0.contains(&input)
    }

    /// Whether the page with hidden id `id` (or any page, when the list of pages changed)
    /// may differ from what a query database holds. A database that holds nothing of the
    /// page compares it whatever this says.
    pub fn page_may_differ(&self, id: u64) -> bool {
        self.contains(Input::All) || self.contains(Input::Pages) || self.contains(Input::Page(id))
    }

    /// As [`ChangeSet::page_may_differ`] for the enclosure with hidden id `id`.
    pub fn enclosure_may_differ(&self, id: u64) -> bool {
        self.contains(Input::All) || self.contains(Input::Layout) || self.contains(Input::Enclosure(id))
    }

    /// Whether something beyond the pages changed (the panel layout, the library, a
    /// side table): what the project holds besides its pages is read again. A record of a group
    /// counts through the input of its group (`Area("devices")`), which is always beside it.
    pub fn beyond_pages(&self) -> bool {
        self.iter().any(|i| !matches!(i, Input::Page(_) | Input::Pages | Input::Record(..)))
    }

    /// Whether something beyond the pages and the rows of the device table changed.
    pub fn beyond_devices(&self) -> bool {
        self.iter().any(|i| !matches!(i, Input::Page(_) | Input::Pages | Input::Record(..) | Input::Device(_) | Input::Area("devices")))
    }

    /// The records of `group` that may differ, by id; `None`: any (everything changed, a row
    /// not named, or the group changed without naming its rows).
    pub fn records(&self, group: &str) -> Option<BTreeSet<u64>> {
        let mut out = BTreeSet::new();
        for input in self.iter() {
            match input {
                Input::All => return None,
                Input::Record(g, 0) if g == group => return None,
                Input::Record(g, id) if g == group => {
                    out.insert(id);
                }
                _ => {}
            }
        }
        // The group changed by a producer that names no records.
        if out.is_empty() && self.iter().any(|i| i == Input::Area("devices") && group == "devices") {
            return None;
        }
        Some(out)
    }

    /// The pages changed when that is all that changed among the objects: no page added, removed
    /// or moved, no device row or part, nothing unknown. Panel layout and the other fields beside
    /// the objects may be in the set. `None` otherwise.
    pub fn only_pages(&self) -> Option<Vec<u64>> {
        let mut pages = Vec::new();
        for input in self.iter() {
            match input {
                Input::Page(id) => pages.push(id),
                Input::Pages | Input::All | Input::Device(_) | Input::Area("devices" | "names" | "parts" | "pages") => return None,
                Input::Enclosure(_) | Input::Layout | Input::Area(_) | Input::Record(..) => {}
            }
        }
        Some(pages)
    }

    /// The device rows that may differ, by the hashes of their tags ([`Input::device`]); `None`: any.
    pub fn devices(&self) -> Option<BTreeSet<u64>> {
        let mut out = BTreeSet::new();
        for input in self.iter() {
            match input {
                Input::All | Input::Device(0) => return None,
                Input::Device(hash) => {
                    out.insert(hash);
                }
                _ => {}
            }
        }
        Some(out)
    }

    pub fn iter(&self) -> impl Iterator<Item = Input> + '_ {
        self.0.iter().copied()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The id of the page that is or holds `object`: `named` is looked at first, the others when it is not there.
fn page_with(prj: &Project, object: u64, named: u64) -> Option<u64> {
    let holds = |pg: &&Page| crate::engine::kind_on(pg, object).is_some();
    let page = |id: u64| prj.pages.iter().find(|pg| pg.id == id);
    page(named).filter(holds).or_else(|| page(object)).or_else(|| prj.pages.iter().find(holds)).map(|pg| pg.id)
}

/// Objects of `a` and `b` that exist on one side only or differ, by id; `order` when the ids
/// are listed in another order or other ids.
fn by_id<T: PartialEq>(a: &[T], b: &[T], id: impl Fn(&T) -> u64, item: fn(u64) -> Input, order: Input, out: &mut BTreeSet<Input>) {
    // Id 0 means "not assigned yet" and ids may repeat in old files: such lists have no usable keys, so any difference is the whole list.
    let unkeyed = |l: &[T]| l.iter().any(|x| id(x) == 0) || l.iter().map(&id).collect::<BTreeSet<_>>().len() != l.len();
    if unkeyed(a) || unkeyed(b) {
        if a != b {
            out.insert(order);
        }
        return;
    }
    if a.iter().map(&id).ne(b.iter().map(&id)) {
        out.insert(order);
    }
    let before: HashMap<u64, &T> = a.iter().map(|x| (id(x), x)).collect();
    let after: HashMap<u64, &T> = b.iter().map(|x| (id(x), x)).collect();
    out.extend(after.iter().filter(|(k, v)| before.get(k) != Some(v)).map(|(k, _)| item(*k)));
    out.extend(before.keys().filter(|k| !after.contains_key(k)).map(|k| item(*k)));
}

fn layout(a: &Layout, b: &Layout, out: &mut BTreeSet<Input>) {
    by_id(&a.enclosures, &b.enclosures, |e| e.id, Input::Enclosure, Input::Layout, out);
    // shortcut: clones the layout to compare all but the enclosures, upgrade when a layout edit shows in a profile.
    let mut rest = a.clone();
    rest.enclosures = b.enclosures.clone();
    if rest != *b {
        out.insert(Input::Layout);
    }
}

/// What a step did to an object ([`Objects`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObjectChange {
    Created,
    Changed,
    /// A symbol placed elsewhere on its page, or an object moved to another page.
    Moved,
    Deleted,
}

impl ObjectChange {
    pub const ALL: [ObjectChange; 4] = [ObjectChange::Created, ObjectChange::Changed, ObjectChange::Moved, ObjectChange::Deleted];

    pub fn name(self) -> &'static str {
        match self {
            ObjectChange::Created => "created",
            ObjectChange::Changed => "changed",
            ObjectChange::Moved => "moved",
            ObjectChange::Deleted => "deleted",
        }
    }
}

/// The names of the kinds of objects in [`Objects`]: the objects of the pages, the devices and the records of plugins.
pub const OBJECT_KINDS: [&str; 16] = [
    "page", "symbol", "wire", "text", "shape", "dimension", "image", "ref_drawing", "conn_def", "cable_def", "junction", "structure_box", "macro_box", "region", "device", "record",
];

/// The name of an object kind in [`OBJECT_KINDS`].
pub fn kind_name(kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Page => "page",
        ObjectKind::Symbol => "symbol",
        ObjectKind::Wire => "wire",
        ObjectKind::Text => "text",
        ObjectKind::Shape => "shape",
        ObjectKind::Dimension => "dimension",
        ObjectKind::Image => "image",
        ObjectKind::RefDrawing => "ref_drawing",
        ObjectKind::ConnDef => "conn_def",
        ObjectKind::CableDef => "cable_def",
        ObjectKind::Junction => "junction",
        ObjectKind::StructureBox => "structure_box",
        ObjectKind::MacroBox => "macro_box",
        ObjectKind::Region => "region",
    }
}

/// The ids of the objects that steps created, changed, moved or deleted, by the kind of change and the kind of
/// object ([`OBJECT_KINDS`]); ids only, never values. Found from the typed ops beside the [`ChangeSet`] of a step.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Objects {
    pub ids: BTreeMap<(ObjectChange, &'static str), BTreeSet<u64>>,
    /// Objects changed that the ops do not name (a field set whole, a level renamed, a project opened): the ids are not all.
    pub partial: bool,
}

impl Objects {
    /// Everything may have changed.
    pub fn unknown() -> Objects {
        Objects { partial: true, ..Default::default() }
    }

    /// The objects of applied `ops`: `prj` is the project after them, which gives the ids of device rows and the
    /// kind of an object an op names by its id only.
    pub fn of_ops_in(ops: &[Op], prj: &Project) -> Objects {
        let mut o = Objects::default();
        // The devices created or deleted with their id: their row is part of that.
        let with_id: BTreeSet<&str> = ops.iter().filter_map(|op| match op {
            Op::Typed(TypedOp::DeviceId { tag, .. }) => Some(tag.as_str()),
            _ => None,
        }).collect();
        for op in ops {
            match op {
                Op::Rebase(p) => o.partial |= p.changes.iter().any(|c| holds_objects(c.field())),
                Op::ReplaceProject => o.partial = true,
                Op::Typed(TypedOp::SwitchOption { option, after, .. }) => o.of_switch(Switched::of(prj, option, ops), *after),
                Op::Typed(t) => o.of_typed(t, prj, &with_id),
            }
        }
        o
    }

    fn add(&mut self, change: ObjectChange, kind: &'static str, id: u64) {
        self.ids.entry((change, kind)).or_default().insert(id);
    }

    /// The objects `object` brings or takes away: a page with what is on it.
    fn add_object(&mut self, change: ObjectChange, object: &Object) {
        self.add(change, kind_name(object.kind()), object.id());
        if let Object::Page(pg) = object {
            let all = crate::engine::objects_on(pg, |kind, id| self.add(change, kind_name(kind), id));
            self.partial |= !all;
        }
    }

    fn of_typed(&mut self, op: &TypedOp, prj: &Project, with_id: &BTreeSet<&str>) {
        // Looked up on the page the op names, not in the whole project: a batch has many of them.
        let kind_of = |page: u64, id: u64| prj.pages.iter().find(|pg| pg.id == page).and_then(|pg| crate::engine::kind_on(pg, id)).map(kind_name);
        match op {
            TypedOp::Create { object, .. } => self.add_object(ObjectChange::Created, object),
            TypedOp::Delete { object, .. } => self.add_object(ObjectChange::Deleted, object),
            TypedOp::SetProp { object, prop, .. } => {
                let change = if *prop == PropRef::SymbolPos { ObjectChange::Moved } else { ObjectChange::Changed };
                self.add(change, kind_name(prop.kind()), *object);
            }
            TypedOp::Update { object, before, .. } => self.add(ObjectChange::Changed, kind_name(before.kind()), *object),
            TypedOp::Move { object, to, .. } => match kind_of(to.parent, *object) {
                Some(kind) => self.add(ObjectChange::Moved, kind, *object),
                None => self.partial = true,
            },
            TypedOp::Reorder { object, parent, .. } => match if *parent == PROJECT { Some("page") } else { kind_of(*parent, *object) } {
                Some(kind) => self.add(ObjectChange::Changed, kind, *object),
                None => self.partial = true,
            },
            // The row of a device that stays (a first part assigned, the last value cleared) changes the device; one
            // created or deleted has its id from a `DeviceId` op beside this one.
            TypedOp::Device { tag, .. } => {
                if let Some(id) = prj.names.get(tag.as_str()).filter(|_| !with_id.contains(tag.as_str())) {
                    self.add(ObjectChange::Changed, "device", *id);
                }
            }
            TypedOp::DeviceId { before, after, .. } => match (before, after) {
                (None, Some(id)) => self.add(ObjectChange::Created, "device", *id),
                (Some(id), None) => self.add(ObjectChange::Deleted, "device", *id),
                (Some(_), Some(id)) => self.add(ObjectChange::Changed, "device", *id),
                (None, None) => {}
            },
            TypedOp::RenameDevice { id, .. } => self.add(ObjectChange::Changed, "device", *id),
            // The texts of every holder of the level change, unnamed.
            TypedOp::RenameSegment { .. } | TypedOp::SwitchOption { .. } => self.partial = true,
            TypedOp::SetField { after, .. } => self.partial |= holds_objects(after.name()),
            TypedOp::Record { id, before, after } => {
                let change = if before.is_none() { ObjectChange::Created } else if after.is_none() { ObjectChange::Deleted } else { ObjectChange::Changed };
                self.add(change, "record", *id);
            }
            TypedOp::PartRow { .. } | TypedOp::ForeignKey { .. } | TypedOp::Allocate { .. } => {}
        }
    }

    /// An option was switched: what belongs to it comes to its pages (`on`) or leaves them.
    fn of_switch(&mut self, content: Option<Switched>, on: bool) {
        let Some(content) = content else {
            self.partial = true;
            return;
        };
        let change = if on { ObjectChange::Created } else { ObjectChange::Deleted };
        for pg in content.pages {
            self.add(change, "page", pg.id);
            self.partial |= !crate::engine::objects_on(pg, |kind, id| self.add(change, kind_name(kind), id));
        }
        content.on.into_iter().for_each(|page| self.add(ObjectChange::Changed, "page", page));
        content.items.into_iter().for_each(|(kind, id)| self.add(change, kind, id));
        self.partial |= content.partial;
    }

    pub fn extend(&mut self, other: &Objects) {
        for (key, ids) in &other.ids {
            self.ids.entry(*key).or_default().extend(ids);
        }
        self.partial |= other.partial;
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty() && !self.partial
    }
}

/// What a [`TypedOp::SwitchOption`] puts into effect or takes out of it.
struct Switched<'a> {
    pages: Vec<&'a Page>,
    /// The pages of the project with items of the option, and these items by kind.
    on: BTreeSet<u64>,
    items: Vec<(&'static str, u64)>,
    /// A page has items whose kinds are not known: its drawing is not loaded.
    partial: bool,
}

impl<'a> Switched<'a> {
    /// The content of the option `name` in `prj`, the project after `ops`. `None` when it is not known: the option is
    /// gone, or another of the ops set the options, so that something else may belong to it than when it was switched.
    fn of(prj: &'a Project, name: &str, ops: &[Op]) -> Option<Switched<'a>> {
        let sets_options = |op: &Op| match op {
            Op::Rebase(p) => p.changes.iter().any(|c| c.field() == "model_options"),
            Op::Typed(TypedOp::SetField { after, .. }) => after.name() == "model_options",
            _ => false,
        };
        let members = &prj.model_options.get(name).filter(|_| !ops.iter().any(sets_options))?.members;
        let mut out = Switched { pages: prj.whole_pages().filter(|pg| members.contains(&pg.id)).collect(), on: BTreeSet::new(), items: Vec::new(), partial: false };
        for pg in &prj.pages {
            let known = out.items.len();
            let all = crate::engine::objects_on(pg, |kind, id| {
                if members.contains(&id) {
                    out.items.push((kind_name(kind), id));
                }
            });
            // The number of a wire goes with the wire.
            out.items.extend(pg.conn_defs.iter().filter(|c| c.hidden && !members.contains(&c.id) && members.contains(&c.line)).map(|c| ("conn_def", c.id)));
            out.items.extend(crate::options::macro_boxes_of(pg, members).into_iter().map(|id| ("macro_box", id)));
            out.items.extend(pg.switched_off_items().iter().filter(|s| s.item.is_in(members)).map(|s| (s.item.kind(), s.item.id())));
            let drawn = !all && pg.drawn_ids().iter().any(|id| members.contains(id));
            out.partial |= drawn;
            if drawn || out.items.len() > known {
                out.on.insert(pg.id);
            }
        }
        Some(out)
    }
}

/// Whether a field of the project holds the objects of [`Objects`].
fn holds_objects(field: &str) -> bool {
    matches!(field, "pages" | "devices" | "names" | "records")
}
