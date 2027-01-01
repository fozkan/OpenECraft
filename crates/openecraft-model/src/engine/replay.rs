//! The replay of journal lines over a project (plan 3.26 PR 3): the lines of the operation
//! journal the files do not hold yet are applied again when the project is opened. An op is
//! checked first: when its target holds the new value already (an object that exists for a
//! create, one that is gone for a delete, the place taken for a move or reorder) it counts as
//! applied; when it holds the old value it is applied; anything else is stale. A stale op
//! that sets an object, a device row or a field whole is merged with what the project holds
//! where the two changed different properties ([`merge`]); the rest are conflicts, kept with
//! the op that would take the line's value ([`Conflict::ours`]), and the project keeps its
//! own there. Replaying a line twice therefore gives the same project.

use std::collections::{HashMap, HashSet};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::model::options::ModelOptions;
use crate::model::records::Record;
use crate::model::Project;

use super::journal::{Line, LineOp};
use super::object::{find, id_count, key_id, list_len, Object, Place, PropRef, TypedOp, Value};
use super::op::{on_page, FieldValue, Op};

/// A change of a line that the project holds otherwise: what it addresses, the property and
/// the op that would put the line's value there (none when the target is gone or the op
/// cannot be put over what is there).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Conflict {
    /// The sequence number of the line.
    pub seq: u64,
    /// What the op addresses: an object id, `device:<tag>`, `field:<name>`, `part:<index>`,
    /// `segment:<id>`, `foreign_key:<system>/<id>`, `record:<id>` or `option:<name>`.
    pub target: String,
    /// The property or the properties (`/`-paths of the values, `,`-separated, each key as
    /// [`path_key`] writes it) that differ.
    pub property: String,
    /// Built anew over the project a conflict is read for ([`Report::settle`]).
    #[serde(skip)]
    pub ours: Option<TypedOp>,
    /// The op of the line.
    pub line: TypedOp,
    /// A whole step that may not go in: `line` is its first op, there is no `ours`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<Box<LeftOut>>,
    /// A program made the change, no person: it may decide the conflict itself. Not known: a person's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub program: bool,
}

/// A step of a person that was left out whole when it was made again on files another program changed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LeftOut {
    pub command: String,
    /// Who made it; empty: not known.
    #[serde(default)]
    pub author: String,
    /// Why, as the user reads it.
    pub reason: String,
    pub ops: Vec<TypedOp>,
}

impl LeftOut {
    /// The step as a line, to be replayed.
    pub fn line(&self) -> Line {
        Line { ops: self.ops.iter().cloned().map(LineOp::Typed).collect(), ..Line::at(0, 0, "", &super::Txn::new(super::ClientId(0), super::Origin::Editor, &self.command, 0, Vec::new()), 0) }
    }
}

impl Conflict {
    /// Whether `other` is this conflict, whatever the project holds now. A step found again has another number.
    pub fn is(&self, other: &Conflict) -> bool {
        match (&self.step, &other.step) {
            (Some(a), Some(b)) => a.ops == b.ops,
            (None, None) => (&self.target, &self.property, &self.line) == (&other.target, &other.property, &other.line),
            _ => false,
        }
    }

    /// The step `step` of the line `seq`, the `n`th left out of it, whose first op is `line`.
    pub fn left_out(seq: u64, n: usize, line: TypedOp, step: LeftOut) -> Conflict {
        Conflict { seq, target: format!("step:{seq}:{n}"), property: String::new(), ours: None, line, step: Some(Box::new(step)), program: false }
    }

    /// The values of the property that differs as JSON: the files' (what `p` holds now) and the
    /// line's, none where there is none (an object deleted or not there, a device row taken away).
    /// Several properties of an object give an object of their paths and values.
    pub fn values(&self, p: &Project) -> (Option<Json>, Option<Json>) {
        let op = in_names_of(p, &self.line).unwrap_or_else(|_| self.line.clone());
        let (now, line) = sides(p, &op);
        // The id of a device the project does not have as the target names it.
        let shown = |v: Option<Json>| match at_paths(v, &self.property) {
            Some(Json::String(s)) => Some(Json::String(key_id(&s).map_or(s, crate::model::structure_refs::missing_row_text))),
            v => v,
        };
        (shown(now), shown(line))
    }

    /// Whether the line's value can be put over `p` as it is now: there is an op for it, and `p`
    /// holds the value it was built over. An edit of another property of the object since does not count.
    pub fn fits(&self, p: &mut Project) -> bool {
        let Some(op) = &self.ours else { return false };
        if self.property.starts_with('/') {
            let (now, built_over) = (sides(p, op).0, sides(p, &op.inverse()).1);
            return now.is_some() && at_paths(now, &self.property) == at_paths(built_over, &self.property);
        }
        let fits = op.apply(p).is_ok();
        if fits {
            _ = op.inverse().apply(p);
        }
        fits
    }

    /// Puts the line's value over `p` as it is now (other conflicts of the object taken
    /// before): the op built over `p` and applied.
    pub fn take(&self, p: &mut Project) -> Retaken {
        let Ok(op) = in_names_of(p, &self.line) else { return Retaken::Not };
        match replay_op(p, &op) {
            Outcome::Applied(op) | Outcome::Merged(op) => Retaken::Put(op),
            Outcome::Already => Retaken::Already,
            Outcome::Conflict(_, _, Some(op)) if op.apply(p).is_ok() => Retaken::Put(op),
            Outcome::Conflict(..) => Retaken::Not,
        }
    }
}

/// What [`Conflict::take`] did.
#[derive(Clone, Debug, PartialEq)]
pub enum Retaken {
    /// The op that put the line's value.
    Put(TypedOp),
    /// The project holds the line's value already.
    Already,
    /// It cannot be put: the object or its place is gone.
    Not,
}

fn json<T: Serialize>(v: &T) -> Option<Json> {
    serde_json::to_value(v).ok()
}

/// The value of the target of `op` in `p` and the value the op puts there, as JSON.
fn sides(p: &Project, op: &TypedOp) -> (Option<Json>, Option<Json>) {
    let object = |id: u64| find(p, id).and_then(|(_, o)| json(&o));
    let place = |id: u64| find(p, id).and_then(|(at, _)| json(&at));
    match op {
        TypedOp::Create { object: o, .. } => (object(o.id()), json(o)),
        TypedOp::Delete { object: o, .. } => (object(o.id()), None),
        TypedOp::SetProp { object, prop, after, .. } => (prop.get(p, *object).as_ref().and_then(value), value(after)),
        TypedOp::Update { object: id, after, .. } => (object(*id), json(after)),
        TypedOp::Move { object, to, .. } => (place(*object), json(to)),
        TypedOp::Reorder { object, parent, to, .. } => (place(*object), json(&Place { parent: *parent, index: *to })),
        TypedOp::Device { tag, after, .. } => (p.devices.get(tag).and_then(json), after.as_ref().and_then(json)),
        TypedOp::DeviceId { tag, after, .. } => (p.names.get(tag.as_str()).map(|id| Json::from(*id)), after.map(Json::from)),
        TypedOp::RenameDevice { id, after, .. } => (p.names.tag_of(*id).map(Json::from), Some(Json::from(after.as_str()))),
        TypedOp::PartRow { at, after, .. } => (p.parts.get(*at).and_then(json), after.as_ref().and_then(json)),
        TypedOp::SetField { before, after } => (json(&before.current(p)), json(&**after)),
        TypedOp::RenameSegment { id, after, .. } => (p.structures.segments.iter().find(|s| s.id == *id).map(|s| Json::from(s.identifier.as_str())), Some(Json::from(after.as_str()))),
        TypedOp::ForeignKey { system, foreign, after, .. } => (p.foreign_keys.object(system, foreign).map(Json::from), after.map(Json::from)),
        TypedOp::Allocate { group, scope, after, .. } => (p.numbering.counter(group, scope).map(Json::from), after.map(Json::from)),
        TypedOp::SwitchOption { option, after, .. } => (p.model_options.get(option).map(|o| Json::from(o.active)), Some(Json::from(*after))),
        TypedOp::Record { id, after, .. } => (p.records.get(id).and_then(json), after.as_ref().and_then(json)),
    }
}

/// Whether the target of `op` differs between `a` and `b`.
pub fn differs(op: &TypedOp, a: &Project, b: &Project) -> bool {
    sides(a, op).0 != sides(b, op).0
}

/// Whether what a step changed of the target of `op`, from its state `was[0]` to `was[1]`, is still all changed from
/// `is[0]` to `is[1]`, the states with the changes of others in them; an object made or deleted must be the same.
/// The identifiers only in use follow the pages and devices: a change of them is none of the step.
pub(super) fn still_changes(op: &TypedOp, was: [&Project; 2], is: [&Project; 2]) -> bool {
    let [from, to] = was.map(|p| sides(p, op).0);
    let now = is.map(|p| sides(p, op).0);
    if from.is_none() || to.is_none() {
        return [from, to] == now;
    }
    let structures = matches!(op, TypedOp::SetField { after, .. } if after.name() == "structures");
    let paths = |mut states: [Option<Json>; 2]| {
        if structures {
            let segments = states.iter_mut().flatten().filter_map(|v| v.get_mut("segments")?.as_array_mut());
            segments.for_each(|rows| rows.retain(|row| row.get("defined") == Some(&Json::Bool(true))));
        }
        let mut out = Vec::new();
        changed_paths(states[0].as_ref(), states[1].as_ref(), "", &mut out);
        out
    };
    let after: HashSet<String> = paths(now).into_iter().collect();
    paths([from, to]).iter().all(|p| after.contains(p))
}

/// The paths of the values that differ between `a` and `b`, as [`merge_json`] parts them with the rows of lists.
fn changed_paths(a: Option<&Json>, b: Option<&Json>, path: &str, out: &mut Vec<String>) {
    match (a, b) {
        _ if a == b => {}
        (Some(Json::Object(x)), Some(Json::Object(y))) => {
            let keys: std::collections::BTreeSet<&String> = x.keys().chain(y.keys()).collect();
            keys.into_iter().for_each(|key| changed_paths(x.get(key), y.get(key), &format!("{path}/{}", path_key(key)), out));
        }
        _ => match (rows_of(a), rows_of(b)) {
            // The rows that came or went have a path each: a list that comes with its first row or goes with its last is one too.
            (Some(x), Some(y)) => {
                if !same_order(&x, &y) {
                    out.push(format!("{path}/~order"));
                }
                let (x, y) = (by_key(&x), by_key(&y));
                let keys: std::collections::BTreeSet<&str> = x.keys().chain(y.keys()).copied().collect();
                keys.into_iter().for_each(|key| changed_paths(x.get(key).copied(), y.get(key).copied(), &format!("{path}/{}", path_key(key)), out));
            }
            _ => out.push(path.to_string()),
        },
    }
}

/// The rows of a list by what identifies each.
type Rows<'a> = Vec<(String, &'a Json)>;

/// The rows of a list by their id, a value of a property by its object, property and index; none when a row has
/// neither or two have the same. No list is one without rows.
fn rows_of(list: Option<&Json>) -> Option<Rows<'_>> {
    let Some(list) = list else { return Some(Vec::new()) };
    let mut seen = HashSet::new();
    let key = |row: &Json| match row.get("id") {
        Some(Json::Number(n)) => Some(n.to_string()),
        Some(Json::String(s)) => Some(s.clone()),
        _ => Some(format!("{}.{}.{}", row.get("object")?, row.get("prop")?, row.get("index").and_then(Json::as_u64).unwrap_or(0))),
    };
    list.as_array()?.iter().map(|row| key(row).filter(|key| seen.insert(key.clone())).map(|key| (key, row))).collect()
}

fn by_key<'a>(rows: &'a Rows) -> HashMap<&'a str, &'a Json> {
    rows.iter().map(|(key, row)| (key.as_str(), *row)).collect()
}

/// Whether the rows both lists hold are in the same order.
fn same_order(a: &Rows, b: &Rows) -> bool {
    let (in_a, in_b) = (by_key(a), by_key(b));
    a.iter().filter(|(key, _)| in_b.contains_key(key.as_str())).map(|(key, _)| key).eq(b.iter().filter(|(key, _)| in_a.contains_key(key.as_str())).map(|(key, _)| key))
}

/// A value of a property as JSON without the name of its kind (`{"text": "A"}` is `"A"`).
fn value(v: &Value) -> Option<Json> {
    match json(v)? {
        Json::Object(m) if m.len() == 1 => m.into_iter().next().map(|(_, v)| v),
        other => Some(other),
    }
}

/// The part of `v` at the `/`-paths of `property` (`,`-separated): one value for one path, an
/// object of the paths for several; `v` itself where the property is no path.
fn at_paths(v: Option<Json>, property: &str) -> Option<Json> {
    let v = v?;
    let paths: Vec<&str> = property.split(',').filter(|s| s.starts_with('/')).collect();
    match paths[..] {
        [] => Some(v),
        [path] => at_path(&v, path).cloned(),
        _ => Some(Json::Object(paths.iter().filter_map(|path| Some((path_text(path), at_path(&v, path)?.clone()))).collect())),
    }
}

/// The value at one path of [`Conflict::property`].
fn at_path<'a>(v: &'a Json, path: &str) -> Option<&'a Json> {
    path.split('/').skip(1).try_fold(v, |v, key| v.get(path_text(key)))
}

/// A key in a path of [`Conflict::property`]: a `/` or `,` of its own (the name of a library item, a text) parts no path.
fn path_key(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1").replace(',', "~2")
}

/// A path of [`Conflict::property`], or a key of one, as people read it.
pub fn path_text(path: &str) -> String {
    path.replace("~2", ",").replace("~1", "/").replace("~0", "~")
}

/// What a replay did, counted by op.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// Lines replayed.
    pub lines: usize,
    /// Ops applied as they are.
    pub applied: usize,
    /// Ops whose target held the new value already.
    pub already: usize,
    /// Stale ops merged with the project's changes of other properties.
    pub merged: usize,
    /// Ops of whole fields whose values a line does not hold (written by the fold at once): not replayed.
    pub lost: usize,
    pub conflicts: Vec<Conflict>,
    /// The ids of new objects of a line that the project has for an object of another kind, or in another place: counted in
    /// `already`, as an object moved since is in another place too.
    pub other: Vec<u64>,
}

impl Report {
    /// Whether the replay changed the project.
    pub fn changed(&self) -> bool {
        self.applied + self.merged > 0
    }

    /// The conflicts as they stand over `p`, the project after the whole replay: each op that
    /// takes the line's value is built over `p` (a later line may have changed the object),
    /// a conflict whose value `p` holds is dropped, and of the conflicts of one target and
    /// property only the last line's stays, none where that line puts back what the first one
    /// found (a change taken back).
    pub fn settle(&mut self, p: &Project) {
        if self.conflicts.is_empty() {
            return;
        }
        let mut scratch = p.clone();
        let mut settled: Vec<Conflict> = Vec::new();
        for c in self.conflicts.drain(..) {
            if c.step.is_some() {
                settled.push(c);
                continue;
            }
            // The device a line names by its id may have been renamed by a later line.
            let Ok(op) = in_names_of(&scratch, &c.line) else {
                settled.push(c);
                continue;
            };
            match replay_op(&mut scratch, &op) {
                Outcome::Applied(op) | Outcome::Merged(op) => {
                    _ = op.inverse().apply(&mut scratch);
                    settled.push(Conflict { ours: Some(op), ..c });
                }
                Outcome::Already => {}
                Outcome::Conflict(target, property, ours) => settled.push(Conflict { target, property, ours, ..c }),
            }
        }
        let key = |c: &Conflict| (c.target.clone(), c.property.clone());
        let given = |op: &TypedOp, c: &Conflict| at_paths(sides(p, op).1, &c.property);
        let mut found = std::collections::HashMap::new();
        for c in &settled {
            found.entry(key(c)).or_insert_with(|| given(&c.line.inverse(), c));
        }
        let mut seen = std::collections::HashSet::new();
        settled.reverse();
        settled.retain(|c| c.step.is_some() || seen.insert(key(c)) && found.get(&key(c)) != Some(&given(&c.line, c)));
        settled.reverse();
        self.conflicts = settled;
    }
}

/// What one op did.
enum Outcome {
    Applied(TypedOp),
    Already,
    Merged(TypedOp),
    Conflict(String, String, Option<TypedOp>),
}

/// Replays `line` over `p`.
pub fn replay(p: &mut Project, line: &Line, report: &mut Report) {
    replay_with(p, line, report, false);
}

/// Replays `line`, a change of others, over `p` where the line's values win: the op of a
/// conflict ([`Conflict::ours`]) is put at once, before the next op of the line is checked
/// (the conflict is reported all the same, the op counted applied). Of a list only the rows the
/// line changed are put.
pub fn replay_theirs(p: &mut Project, line: &Line, report: &mut Report) {
    replay_with(p, line, report, true);
}

fn replay_with(p: &mut Project, line: &Line, report: &mut Report, theirs: bool) {
    report.lines += 1;
    let mut done = Vec::new();
    for op in &line.ops {
        let op = match op {
            LineOp::Typed(op) => {
                if let TypedOp::Create { at, object } = op {
                    let other = |(there, now): (Place, Object)| now.kind() != object.kind() || there.parent != at.parent;
                    report.other.extend(find(p, object.id()).is_some_and(other).then(|| object.id()));
                }
                op
            }
            LineOp::Fields(_) => {
                report.lost += 1;
                continue;
            }
            LineOp::ReplaceProject => continue,
        };
        // A device named by its id (line version 2) is named by its tag now, after the ops before it.
        let named = match named(p, op) {
            Ok(named) => named,
            Err(id) => {
                report.conflicts.push(Conflict { seq: line.seq, target: format!("device:{}", crate::model::structure_refs::missing_row_text(id)), property: "id".into(), ours: None, line: op.clone(), step: None, program: line.front_end != super::Origin::Editor });
                continue;
            }
        };
        let by_tag = named.as_ref().unwrap_or(op);
        let mut outcome = replay_op(p, by_tag);
        if !theirs && matches!(outcome, Outcome::Conflict(..)) {
            // The properties only the line changed are put: the conflict is about the others.
            if let Some(rest) = beside_conflict(p, by_tag, false).filter(|rest| rest.apply(p).is_ok()) {
                report.merged += 1;
                done.push(Op::Typed(rest));
                outcome = replay_op(p, by_tag);
            }
        }
        if !matches!(outcome, Outcome::Conflict(..)) {
            report.conflicts.retain(|c| c.step.is_some() || !settled_by(p, c, by_tag));
        }
        match outcome {
            Outcome::Applied(op) => {
                report.applied += 1;
                done.push(Op::Typed(op));
            }
            Outcome::Already => {
                report.already += 1;
                // An op that only binds what stays to another device (`op::rebinds`) has no value to compare.
                if by_tag.only_binds() && by_tag.apply(p).is_ok() {
                    done.push(Op::Typed(by_tag.clone()));
                }
            }
            Outcome::Merged(op) => {
                report.merged += 1;
                done.push(Op::Typed(op));
            }
            Outcome::Conflict(target, property, ours) => {
                let ours = if theirs { beside_conflict(p, by_tag, true).or(ours) } else { ours };
                if let Some(op) = ours.as_ref().filter(|_| theirs) {
                    if op.apply(p).is_ok() {
                        report.applied += 1;
                        done.push(Op::Typed(op.clone()));
                    }
                }
                report.conflicts.push(Conflict { seq: line.seq, target, property, ours, line: op.clone(), step: None, program: line.front_end != super::Origin::Editor });
            }
        }
    }
    // As the end of a step ([`Project::apply_step`]).
    if !done.is_empty() {
        p.bind_step(&done);
        if !done.iter().all(on_page) {
            p.settle_device_refs();
        }
    }
}

/// The op that takes `object` from where it is (`at`) to `to`: a reorder within its parent, a move otherwise.
fn relocate(object: u64, at: Place, to: Place) -> TypedOp {
    if at.parent == to.parent {
        TypedOp::Reorder { object, parent: to.parent, from: at.index, to: to.index }
    } else {
        TypedOp::Move { object, from: at, to }
    }
}

/// `op` when it can be put over `p` as it is (tried, then taken back): a create, move or reorder.
fn fitting(p: &mut Project, op: TypedOp) -> Option<TypedOp> {
    op.apply(p).ok()?;
    _ = op.inverse().apply(p);
    Some(op)
}

/// `op` with the devices it names by id ([`key_id`]) named by the tags `p` has for them; none when
/// it names none so; the id when `p` has no device with it or the op gives it as the text of
/// another property than the tag of a symbol. A device op of version 2 follows the id it carries to
/// the tag the device has now (renamed since); without that id in `p` it keeps its tag, unless
/// another device holds the tag now (the id then).
fn named(p: &Project, op: &TypedOp) -> Result<Option<TypedOp>, u64> {
    let tag = |key: &str| key_id(key).map(|id| p.names.tag_of(id).map(str::to_string).ok_or(id)).transpose();
    let follow = |key: &str, id: u64| match p.names.tag_of(id) {
        Some(now) => Ok((now != key).then(|| now.to_string())),
        None if p.names.get(key).is_some_and(|other| *other != id) => Err(id),
        None => Ok(None),
    };
    let text = |v: &Value| match v {
        Value::Text(key) => tag(key),
        _ => Ok(None),
    };
    Ok(match op {
        TypedOp::Device { tag: key, id, before, after } => match id {
            Some(id) => follow(key, *id)?,
            None => tag(key)?,
        }
        .map(|tag| TypedOp::Device { tag, id: *id, before: before.clone(), after: after.clone() }),
        // The tag holds an id of the op: it is not renamed since. In an exchange of two ids the other tag has it for a moment.
        TypedOp::DeviceId { tag: key, before, after } if p.names.get(key.as_str()).is_some_and(|now| [*before, *after].contains(&Some(*now))) => None,
        TypedOp::DeviceId { tag: key, before, after } => match (key_id(key), before.or(*after)) {
            (None, Some(id)) => p.names.tag_of(id).filter(|now| now != key).map(str::to_string),
            _ => tag(key)?,
        }
        .map(|tag| TypedOp::DeviceId { tag, before: *before, after: *after }),
        TypedOp::SetProp { object, page, prop: PropRef::SymbolTag, before, after } => match (text(before)?, text(after)?) {
            (None, None) => None,
            (b, a) => Some(TypedOp::SetProp {
                object: *object,
                page: *page,
                prop: PropRef::SymbolTag,
                before: b.map_or_else(|| before.clone(), Value::Text),
                after: a.map_or_else(|| after.clone(), Value::Text),
            }),
        },
        // Only the tag of a symbol names a device: an id in the text of another property has no tag to stand for.
        TypedOp::SetProp { before, after, .. } => match [before, after].into_iter().find_map(|v| match v {
            Value::Text(key) => key_id(key),
            _ => None,
        }) {
            Some(id) => return Err(id),
            None => None,
        },
        _ => None,
    })
}

/// `op` as [`named`] names its devices in `p`; the id of a device `p` does not have.
fn in_names_of(p: &Project, op: &TypedOp) -> Result<TypedOp, u64> {
    named(p, op).map(|named| named.unwrap_or_else(|| op.clone()))
}

/// Of a line's op in conflict with `p`, what it changes beside the conflict: the op that puts
/// the properties only the line changed, over `p` as it is; none when there is nothing to put.
/// `theirs`: the op that puts all the line changed, of a list the rows it changed.
fn beside_conflict(p: &Project, op: &TypedOp, theirs: bool) -> Option<TypedOp> {
    match op {
        TypedOp::Update { object, page, before, after } => {
            let (_, now) = find(p, *object)?;
            let rest = merge_beside(before, after, &now, theirs).filter(|rest| theirs || *rest != now)?;
            Some(TypedOp::Update { object: *object, page: *page, before: now, after: rest })
        }
        TypedOp::Device { tag, id, before: Some(before), after: Some(after) } => {
            let now = p.devices.get(tag)?.clone();
            let rest = merge_beside(&**before, &**after, &now, theirs).filter(|rest| theirs || *rest != now)?;
            Some(TypedOp::Device { tag: tag.clone(), id: *id, before: Some(Box::new(now)), after: Some(Box::new(rest)) })
        }
        // The content they parked is put already.
        TypedOp::SetField { before, after } if parks(before) || parks(after) => None,
        TypedOp::SetField { before, after } if before.name() == after.name() && !op.is_whole_objects() => {
            let now = before.current(p);
            let rest = merge_beside(&**before, &**after, &now, theirs).filter(|rest| theirs || !rest.same(&now))?;
            Some(TypedOp::SetField { before: std::sync::Arc::new(now), after: std::sync::Arc::new(rest) })
        }
        _ => None,
    }
}

/// Whether `op`, a later line's that `p` agrees with, settles the conflict `c`: it deletes the
/// object, creates again the one `c` deletes, or sets the property of `c` to what `p` holds.
fn settled_by(p: &Project, c: &Conflict, op: &TypedOp) -> bool {
    if target_of(op) != c.target {
        return false;
    }
    if matches!((&c.line, op), (_, TypedOp::Delete { .. }) | (TypedOp::Delete { .. }, TypedOp::Create { .. })) {
        return true;
    }
    let paths = c.property.starts_with('/');
    let same_property = match op {
        TypedOp::Update { .. } | TypedOp::Device { .. } | TypedOp::SetField { .. } => paths || c.property.is_empty(),
        _ => !paths && property_of(op) == c.property,
    };
    if !same_property {
        return false;
    }
    let (now, after) = sides(p, op);
    let (now, after) = (at_paths(now, &c.property), at_paths(after, &c.property));
    after == now && after != at_paths(sides(p, &op.inverse()).1, &c.property)
}

/// What `op` addresses, as [`Conflict::target`] names it.
pub fn target_of(op: &TypedOp) -> String {
    match op {
        TypedOp::Create { object, .. } | TypedOp::Delete { object, .. } => object.id().to_string(),
        TypedOp::SetProp { object, .. } | TypedOp::Update { object, .. } | TypedOp::Move { object, .. } | TypedOp::Reorder { object, .. } => object.to_string(),
        TypedOp::Device { tag, .. } | TypedOp::DeviceId { tag, .. } => format!("device:{tag}"),
        TypedOp::RenameDevice { before, .. } => format!("device:{before}"),
        TypedOp::PartRow { at, .. } => format!("part:{at}"),
        TypedOp::SetField { after, .. } => format!("field:{}", after.name()),
        TypedOp::RenameSegment { id, .. } => format!("segment:{id}"),
        TypedOp::ForeignKey { system, foreign, .. } => format!("foreign_key:{system}/{foreign}"),
        TypedOp::Allocate { group, scope, .. } => format!("counter:{group}/{scope}"),
        TypedOp::SwitchOption { option, .. } => format!("option:{option}"),
        TypedOp::Record { id, .. } => format!("record:{id}"),
    }
}

/// Applies `op`; an op that does not apply (a place that is gone, an id held twice) is a conflict without an op.
fn put(p: &mut Project, op: &TypedOp, target: &str) -> Outcome {
    match op.apply(p) {
        Ok(()) => Outcome::Applied(op.clone()),
        Err(_) => Outcome::Conflict(target.to_string(), property_of(op), None),
    }
}

/// The property a conflict of `op` names where no value differs: its place for a create,
/// delete, move or reorder, the property it sets, none for a value set whole.
fn property_of(op: &TypedOp) -> String {
    match op {
        TypedOp::Create { .. } | TypedOp::Delete { .. } | TypedOp::Move { .. } | TypedOp::Reorder { .. } => "place".into(),
        TypedOp::SetProp { prop, .. } => format!("{prop:?}"),
        TypedOp::DeviceId { .. } => "id".into(),
        TypedOp::RenameDevice { .. } => "tag".into(),
        TypedOp::RenameSegment { .. } => "identifier".into(),
        TypedOp::ForeignKey { .. } => "object".into(),
        TypedOp::Allocate { .. } => "counter".into(),
        TypedOp::SwitchOption { .. } => "active".into(),
        TypedOp::Update { .. } | TypedOp::Device { .. } | TypedOp::PartRow { .. } | TypedOp::SetField { .. } | TypedOp::Record { .. } => String::new(),
    }
}

/// Whether the value is options with content parked in them, as versions before roadmap 2.23 wrote them.
fn parks(value: &FieldValue) -> bool {
    matches!(value, FieldValue::model_options(o) if o.parked.0)
}

/// A change of the options in a line of an older version: the content it parked or put back, then the options.
fn replay_parked(p: &mut Project, op: &TypedOp, before: &FieldValue, after: &FieldValue) -> Outcome {
    let (FieldValue::model_options(b), FieldValue::model_options(a)) = (before, after) else {
        return Outcome::Conflict(format!("field:{}", after.name()), String::new(), None);
    };
    let start = (p.pages.clone(), p.model_options.clone());
    crate::options::follow_parked(p, b, a);
    // The options alone: their content is where it belongs now.
    let with = |p: &Project, o: &ModelOptions| FieldValue::model_options(ModelOptions { options: o.options.clone(), ..p.model_options.clone() });
    let mut conflict = None;
    match merge(&with(p, b), &with(p, a), &with(p, &p.model_options)) {
        Ok(FieldValue::model_options(merged)) => p.model_options.options = merged.options,
        Ok(_) => {}
        Err((paths, _)) => conflict = Some(paths.join(",")),
    }
    crate::options::settle(p);
    match conflict {
        // Over the content as it is settled now.
        Some(property) => {
            let set = TypedOp::SetField { before: std::sync::Arc::new(with(p, &p.model_options)), after: std::sync::Arc::new(with(p, a)) };
            Outcome::Conflict("field:model_options".into(), property, Some(set))
        }
        None if start.0 == p.pages && start.1 == p.model_options => Outcome::Already,
        None => Outcome::Applied(op.clone()),
    }
}

/// Replays a create of `object` at `at` (`op`).
fn replay_create(p: &mut Project, op: &TypedOp, at: Place, object: &Object) -> Outcome {
    if id_count(p, object.id()) > 0 {
        return Outcome::Already;
    }
    match put(p, op, &object.id().to_string()) {
        // A place past the end of a shorter list (objects the line's project has and this one lacks): its end.
        Outcome::Conflict(target, why, None) => {
            let end = list_len(p, at.parent, object).filter(|n| at.index > *n).map(|index| TypedOp::Create { at: Place { parent: at.parent, index }, object: object.clone() });
            Outcome::Conflict(target, why, end.and_then(|op| fitting(p, op)))
        }
        done => done,
    }
}

fn replay_op(p: &mut Project, op: &TypedOp) -> Outcome {
    match op {
        TypedOp::Create { at, object } => replay_create(p, op, *at, object),
        TypedOp::Delete { object, .. } => {
            let target = object.id().to_string();
            match find(p, object.id()) {
                None => Outcome::Already,
                // Where it is now.
                Some((at, now)) if now == *object => put(p, &TypedOp::Delete { at, object: object.clone() }, &target),
                Some((at, now)) => Outcome::Conflict(target, String::new(), Some(TypedOp::Delete { at, object: now })),
            }
        }
        TypedOp::SetProp { object, page, prop, before, after } => {
            let target = object.to_string();
            match prop.get(p, *object) {
                None => Outcome::Conflict(target, format!("{prop:?}"), None),
                Some(now) if now == *after => Outcome::Already,
                Some(now) if now == *before => put(p, op, &target),
                Some(now) => Outcome::Conflict(target, format!("{prop:?}"), Some(TypedOp::SetProp { object: *object, page: *page, prop: *prop, before: now, after: after.clone() })),
            }
        }
        TypedOp::Update { object, page, before, after } => {
            let target = object.to_string();
            let Some((_, now)) = find(p, *object) else { return Outcome::Conflict(target, String::new(), None) };
            if now == *after {
                return Outcome::Already;
            }
            if now == *before {
                return put(p, op, &target);
            }
            let update = |after| TypedOp::Update { object: *object, page: *page, before: now.clone(), after };
            match merge(before, after, &now) {
                // What the line changed, the project holds already.
                Ok(merged) if merged == now => Outcome::Already,
                Ok(merged) => merged_put(p, &update(merged), &target),
                Err((paths, ours)) => Outcome::Conflict(target, paths.join(","), ours.map(update)),
            }
        }
        TypedOp::Move { object, from, to } => {
            let target = object.to_string();
            match find(p, *object) {
                Some((at, _)) if at == *to => Outcome::Already,
                Some((at, _)) if at == *from => put(p, op, &target),
                Some((at, _)) => Outcome::Conflict(target, "place".into(), fitting(p, relocate(*object, at, *to))),
                None => Outcome::Conflict(target, "place".into(), None),
            }
        }
        TypedOp::Reorder { object, parent, from, to } => {
            let target = object.to_string();
            match find(p, *object) {
                Some((at, _)) if at.parent == *parent && at.index == *to => Outcome::Already,
                Some((at, _)) if at.parent == *parent && at.index == *from => put(p, op, &target),
                Some((at, _)) => Outcome::Conflict(target, "place".into(), fitting(p, relocate(*object, at, Place { parent: *parent, index: *to }))),
                None => Outcome::Conflict(target, "place".into(), None),
            }
        }
        TypedOp::Device { tag, id, before, after } => {
            let target = format!("device:{tag}");
            let now = p.devices.get(tag).cloned().map(Box::new);
            if now == *after {
                return Outcome::Already;
            }
            if now == *before {
                return put(p, op, &target);
            }
            let device = |after| TypedOp::Device { tag: tag.clone(), id: *id, before: now.clone(), after };
            match (before, after, &now) {
                (Some(b), Some(a), Some(n)) => match merge(&**b, &**a, &**n) {
                    Ok(merged) if merged == **n => Outcome::Already,
                    Ok(merged) => merged_put(p, &device(Some(Box::new(merged))), &target),
                    Err((paths, ours)) => Outcome::Conflict(target, paths.join(","), ours.map(|o| device(Some(Box::new(o))))),
                },
                _ => Outcome::Conflict(target, String::new(), Some(device(after.clone()))),
            }
        }
        TypedOp::DeviceId { tag, before, after } => {
            let target = format!("device:{tag}");
            match p.names.get(tag.as_str()).copied() {
                now if now == *after => Outcome::Already,
                now if now == *before => put(p, op, &target),
                now => Outcome::Conflict(target, "id".into(), Some(TypedOp::DeviceId { tag: tag.clone(), before: now, after: *after })),
            }
        }
        TypedOp::RenameDevice { id, before, after } => {
            let target = format!("device:{before}");
            if p.names.get(after.as_str()) == Some(id) && p.names.get(before.as_str()) != Some(id) {
                return Outcome::Already;
            }
            if p.names.get(before.as_str()) == Some(id) {
                return put(p, op, &target);
            }
            Outcome::Conflict(target, "tag".into(), None)
        }
        TypedOp::PartRow { at, before, after } => {
            let target = format!("part:{at}");
            let now = p.parts.get(*at);
            match (before, after) {
                (None, Some(x)) if p.parts.contains(x) => Outcome::Already,
                (Some(b), None) if !p.parts.contains(b) => Outcome::Already,
                // Where it is now.
                (Some(b), None) if now != Some(&**b) => {
                    let at = p.parts.iter().position(|x| x == &**b).unwrap_or(*at);
                    put(p, &TypedOp::PartRow { at, before: before.clone(), after: None }, &format!("part:{at}"))
                }
                (Some(_), Some(x)) if now == Some(&**x) => Outcome::Already,
                (Some(b), Some(_)) if now != Some(&**b) => {
                    Outcome::Conflict(target, String::new(), now.map(|n| TypedOp::PartRow { at: *at, before: Some(Box::new(n.clone())), after: after.clone() }))
                }
                _ => put(p, op, &target),
            }
        }
        TypedOp::SetField { before, after } if parks(before) || parks(after) => replay_parked(p, op, before, after),
        TypedOp::SetField { before, after } => {
            let target = format!("field:{}", after.name());
            if after.is_in(p) {
                return Outcome::Already;
            }
            if before.is_in(p) || before.name() != after.name() {
                return put(p, op, &target);
            }
            let now = std::sync::Arc::new(before.current(p));
            // The counter of the ids never goes back: a number is given once.
            if matches!((&*now, &**after), (FieldValue::next_id(now), FieldValue::next_id(line)) if now >= line) {
                return Outcome::Already;
            }
            let set = |after| TypedOp::SetField { before: now.clone(), after: std::sync::Arc::new(after) };
            // Whole pages, device rows or parts are not merged: their ops are of their own.
            if op.is_whole_objects() {
                return Outcome::Conflict(target, String::new(), Some(set((**after).clone())));
            }
            match merge(&**before, &**after, &*now) {
                Ok(merged) if merged.same(&now) => Outcome::Already,
                Ok(merged) => merged_put(p, &set(merged), &target),
                Err((paths, ours)) => Outcome::Conflict(target, paths.join(","), ours.map(set)),
            }
        }
        TypedOp::RenameSegment { id, before, after } => {
            let target = format!("segment:{id}");
            match p.structures.segments.iter().find(|s| s.id == *id).map(|s| s.identifier.as_str()) {
                Some(now) if now == after => Outcome::Already,
                Some(now) if now == before => put(p, op, &target),
                _ => Outcome::Conflict(target, "identifier".into(), None),
            }
        }
        TypedOp::ForeignKey { system, foreign, before, after } => {
            let target = format!("foreign_key:{system}/{foreign}");
            match p.foreign_keys.object(system, foreign) {
                now if now == *after => Outcome::Already,
                now if now == *before => put(p, op, &target),
                now => Outcome::Conflict(target, "object".into(), Some(TypedOp::ForeignKey { system: system.clone(), foreign: foreign.clone(), before: now, after: *after })),
            }
        }
        TypedOp::Allocate { group, scope, value, before, after } => replay_allocate(p, op, (group, scope, value), *before, *after),
        TypedOp::SwitchOption { option, after, .. } => replay_switch(p, op, option, *after),
        TypedOp::Record { id, before, after } => replay_record(p, *id, before.as_deref(), after.as_deref()),
    }
}

/// [`replay_op`] of a [`TypedOp::SwitchOption`] of `option`.
fn replay_switch(p: &mut Project, op: &TypedOp, option: &str, after: bool) -> Outcome {
    match p.model_options.get(option).map(|o| o.active) {
        None => Outcome::Conflict(target_of(op), property_of(op), None),
        Some(now) if now == after => Outcome::Already,
        Some(_) => put(p, op, &target_of(op)),
    }
}

/// [`replay_op`] of a [`TypedOp::Record`]: field by field, with the merge rule of each where the project holds another value.
fn replay_record(p: &mut Project, id: u64, before: Option<&Record>, after: Option<&Record>) -> Outcome {
    let target = format!("record:{id}");
    let now = p.records.get(&id).cloned();
    let op = |after: Option<&Record>| TypedOp::Record { id, before: now.clone().map(Box::new), after: after.cloned().map(Box::new) };
    if now.as_ref() == after {
        return Outcome::Already;
    }
    let (Some(b), Some(a), Some(n)) = (before, after, now.as_ref()) else {
        return if now.as_ref() == before { put(p, &op(after), &target) } else { Outcome::Conflict(target, String::new(), Some(op(after))) };
    };
    let (mut merged, mut differ) = (n.clone(), Vec::new());
    for field in b.changed(a) {
        let (old, new, here) = (b.fields.get(field), a.fields.get(field), n.fields.get(field));
        if here == old {
            merged.put(field, new);
        } else if here != new {
            match a.merge.get(field).copied().unwrap_or_default().merge(old, here, new) {
                Some(v) => merged.put(field, Some(&v)),
                None => {
                    differ.push(path_key(field));
                    // What the op of the conflict sets; the other fields keep what their rule gives.
                    merged.put(field, new);
                }
            }
        }
    }
    if b.merge != a.merge {
        merged.merge.clone_from(&a.merge);
    }
    if !differ.is_empty() {
        return Outcome::Conflict(target, differ.join(","), Some(op(Some(&merged))));
    }
    if merged == *n { Outcome::Already } else { put(p, &op(Some(&merged)), &target) }
}

/// [`replay_op`] of a [`TypedOp::Allocate`] of the counter `group` / `scope`.
fn replay_allocate(p: &mut Project, op: &TypedOp, (group, scope, value): (&String, &String, &String), before: Option<u64>, after: Option<u64>) -> Outcome {
    let target = format!("counter:{group}/{scope}");
    match p.numbering.counter(group, scope) {
        now if now == after => Outcome::Already,
        now if now == before => put(p, op, &target),
        // A counter never goes back: one the files moved past the line's value has given its numbers already.
        now if now >= after => Outcome::Already,
        now => merged_put(p, &TypedOp::Allocate { group: group.clone(), scope: scope.clone(), value: value.clone(), before: now, after }, &target),
    }
}

/// [`put`] of a merged op.
fn merged_put(p: &mut Project, op: &TypedOp, target: &str) -> Outcome {
    match put(p, op, target) {
        Outcome::Applied(op) => Outcome::Merged(op),
        other => other,
    }
}

/// The three-way merge of `after`, the line's value, into `now`, the project's, both
/// changed from `before`: a property (a key of the values as JSON, at any depth) that only
/// one of them changed takes that change. Where both changed the same property to different
/// values, the paths of those properties, with the value that takes the line's (none when it
/// does not read back).
pub fn merge<T: Serialize + DeserializeOwned>(before: &T, after: &T, now: &T) -> Result<T, (Vec<String>, Option<T>)> {
    let json = |v: &T| serde_json::to_value(v).ok();
    let (Some(b), Some(a), Some(n)) = (json(before), json(after), json(now)) else { return Err((vec![String::new()], None)) };
    let mut paths = Vec::new();
    let (theirs, ours) = merge_json(Some(&b), Some(&a), Some(&n), "", &mut paths, false);
    let read = |v: Option<Json>| v.and_then(|v| serde_json::from_value::<T>(v).ok());
    if paths.is_empty() {
        return read(theirs).ok_or_else(|| (vec![String::new()], None));
    }
    Err((paths, read(ours)))
}

/// [`merge`] where the two conflict: `now` with the changes of the properties only the line
/// changed, with `theirs` those of all it changed and the rows of lists merged one by one; none
/// when it does not read back.
fn merge_beside<T: Serialize + DeserializeOwned>(before: &T, after: &T, now: &T, theirs: bool) -> Option<T> {
    let (kept, ours) = merge_json(Some(&json(before)?), Some(&json(after)?), Some(&json(now)?), "", &mut Vec::new(), theirs);
    serde_json::from_value(if theirs { ours } else { kept }?).ok()
}

/// The merged value where both changed a property, once with the project's value there and
/// once with the line's; `None`: no such key. `rows`: lists are merged row by row ([`merge_rows`]).
fn merge_json(b: Option<&Json>, a: Option<&Json>, n: Option<&Json>, path: &str, paths: &mut Vec<String>, rows: bool) -> (Option<Json>, Option<Json>) {
    if a == b || a == n {
        return (n.cloned(), n.cloned());
    }
    if n == b {
        return (a.cloned(), a.cloned());
    }
    if let (Some(Json::Object(b)), Some(Json::Object(a)), Some(Json::Object(n))) = (b, a, n) {
        let (mut theirs, mut ours) = (serde_json::Map::new(), serde_json::Map::new());
        let mut keys: Vec<&String> = b.keys().chain(a.keys()).chain(n.keys()).collect();
        keys.sort();
        keys.dedup();
        for key in keys {
            let (t, o) = merge_json(b.get(key), a.get(key), n.get(key), &format!("{path}/{}", path_key(key)), paths, rows);
            if let Some(t) = t {
                theirs.insert(key.clone(), t);
            }
            if let Some(o) = o {
                ours.insert(key.clone(), o);
            }
        }
        return (Some(Json::Object(theirs)), Some(Json::Object(ours)));
    }
    if let (true, Some(b), Some(a), Some(n)) = (rows, rows_of(b), rows_of(a), rows_of(n)) {
        let merged = Some(Json::Array(merge_rows(&b, &a, &n)));
        return (merged.clone(), merged);
    }
    paths.push(path.to_string());
    (n.cloned(), a.cloned())
}

/// The rows of `n`, the project's list, with those the line changed from `b` to `a` as the line has them. The order is
/// the project's, the line's where the line moved rows; a row under another one (`parent`) brings that along.
fn merge_rows(b: &Rows, a: &Rows, n: &Rows) -> Vec<Json> {
    let (first, second) = if same_order(b, a) { (n, a) } else { (a, n) };
    let (in_b, in_a, in_n, in_first) = (by_key(b), by_key(a), by_key(n), by_key(first));
    // The rows only the second list has, by the row of the first they follow.
    let mut follow: HashMap<Option<&str>, Vec<&str>> = HashMap::new();
    let mut last = None;
    for (key, _) in second {
        if in_first.contains_key(key.as_str()) {
            last = Some(key.as_str());
        } else {
            follow.entry(last).or_default().push(key);
        }
    }
    let mut keys = follow.remove(&None).unwrap_or_default();
    for (key, _) in first {
        keys.push(key);
        keys.extend(follow.remove(&Some(key.as_str())).unwrap_or_default());
    }
    let get = |rows: &HashMap<&str, &Json>, key: &str| rows.get(key).copied().cloned();
    let mut held = HashSet::new();
    let mut out: Vec<Json> = Vec::new();
    for key in keys {
        let row = merge_json(in_b.get(key).copied(), in_a.get(key).copied(), in_n.get(key).copied(), "", &mut Vec::new(), true).1;
        if let Some(row) = row {
            held.insert(key.to_string());
            out.push(row);
        }
    }
    let mut i = 0;
    while let Some(row) = out.get(i) {
        let above = row.get("parent").and_then(Json::as_u64).map(|id| id.to_string()).filter(|id| !held.contains(id));
        if let Some((id, row)) = above.and_then(|id| get(&in_a, &id).or_else(|| get(&in_n, &id)).map(|row| (id, row))) {
            held.insert(id);
            out.push(row);
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests;
