//! Three-way merge of one file of a split project, for the merge driver of a version
//! control system (git calls it with the common ancestor and both versions of a file
//! that changed on both sides).
//!
//! The JSON is merged record by record instead of line by line: fields of a record,
//! entries of a map and the records of a list that have an `id` are merged on their
//! own, so two people who changed different symbols of a page, or different fields
//! of one, do not conflict; nor do two who changed different records of one group file
//! (`data/cables/0.16-31.json`, the rows of the devices `data/devices/0.0-15.json`). A part file (`data/parts/SIE/3RT2015-1BB41.json`, or its library
//! file in a project folder) is merged field by field as a part. What both sides changed differently is a conflict: the
//! file keeps the value of this side (`ours`) and the conflict is reported.
//!
//! Object ids are not coordinated between branches: two sides that each added an
//! object may have given it the same id. Within one file this is reported as a
//! conflict; across files only the project verification finds it
//! (`crate::verify`, which also repairs it). Two working copies that took the same client
//! number clash in its client file ([`client_clash`]): the local copy is renumbered as a
//! whole before the merge (`resolve_client_clash` of the command line), which one file
//! cannot do.
//!
//! What both sides did is recorded with its kind ([`Change`]): the driver reports the conflicts
//! among them, the merge analysis ([`analysis`]) all.

pub mod analysis;
mod choices;

pub use choices::{bring_back, resolve, Choices, Conflict, Resolved, WHOLE_FILE};

use super::canonical::{written, Node};
use super::graphics::{self, Graphics};
use super::library::Envelope;
use super::Group;
use crate::model::properties::PropId;
use crate::model::structure_refs::{self, Rows};
use crate::model::{compare::Baseline, harness::Harness, page_templates::PageTemplate, plugs::PlugData, revision::Revision, Cable, DeviceData, Page, PlcCard, StripData};
use openecraft_parts::Part;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// A file read through its model type and written again: with its values at their default
/// written out (`split`: false) or left out as the split files have them.
type Through = fn(&[u8], bool) -> Option<Node>;

/// How the files of a kind are read: pages, the records and files of the model types the
/// driver knows. Other files are merged as the JSON they hold.
fn through_of(path: &str) -> Option<Through> {
    let parts: Vec<&str> = path.split(['/', '\\']).collect();
    let name = *parts.last()?;
    if !name.ends_with(".json") || name == "order.json" || name.ends_with(".order.json") {
        return None;
    }
    // A part in a project folder: the library file of the part (`library/<standard>/part/…`).
    if parts.iter().rposition(|part| *part == super::library::DIR).is_some_and(|at| parts.get(at + 2) == Some(&"part") && parts.len() > at + 3) {
        return Some(through::<Envelope<Part>>);
    }
    if parts.len() >= 2 && parts[parts.len() - 2] == "pages" {
        return Some(if name.ends_with(graphics::EXT) { through::<Graphics<'static>> } else { page });
    }
    let data = parts.iter().rposition(|part| *part == "data")?;
    // A field in one file (`data/<field>.json`).
    if parts.len() == data + 2 {
        return match name {
            "revisions.json" => Some(through::<Vec<Revision>>),
            "page_templates.json" => Some(through::<Vec<PageTemplate>>),
            // An empty dictionary one side wrote (layout 9) and the other left out (its entries moved to
            // the library file) is the same value, not a removal.
            "languages.json" => Some(through::<crate::model::translation::Languages>),
            _ => None,
        };
    }
    // A record lies in a folder of its field (`data/<field>/<x>/<key>.json`); the records of a
    // grouped kind in its group files (`data/<kind>/<range>.json`, [`group_file`]).
    if parts.len() < data + 3 {
        return None;
    }
    if parts.len() == data + 3 {
        match parts[data + 1] {
            "cables" => return Some(through::<Group<Cable>>),
            "harnesses" => return Some(through::<Group<Harness>>),
            "devices" => return Some(through::<Group<DeviceData>>),
            "strips" => return Some(through::<Group<StripData>>),
            "plugs" => return Some(through::<Group<PlugData>>),
            "plc_cards" => return Some(through::<Group<PlcCard>>),
            _ => {}
        }
    }
    Some(match parts[data + 1] {
        "baselines" => through::<Baseline>,
        "devices" => through::<BTreeMap<String, DeviceData>>,
        "strips" => through::<BTreeMap<String, StripData>>,
        "plugs" => through::<BTreeMap<String, PlugData>>,
        "plc_cards" => through::<BTreeMap<String, PlcCard>>,
        "cables" => through::<Cable>,
        "harnesses" => through::<Harness>,
        "parts" => through::<Part>,
        "records" => through::<BTreeMap<String, crate::model::records::Record>>,
        _ => return None,
    })
}

/// How the sides of a file are read ([`through_of`]). A harness file whose sides all name nodes, segments, protections and
/// fixings by texts (before format 2026.12.28) is merged as the JSON it holds: its project keeps that format, and the
/// builds of it read no numbers there.
fn through_for(path: &str, sides: &[&Node]) -> Option<Through> {
    fn named_by(node: &Node, number: bool) -> bool {
        const KINDS: [&str; 4] = ["nodes", "segments", "protections", "fixings"];
        let own = KINDS.into_iter().filter_map(|kind| field_named(node, kind)).any(|list| {
            matches!(list, Node::List(records) if records.iter().any(|r| match field_named(r, "id") {
                Some(Node::Value(Value::Number(_))) => number,
                Some(Node::Value(Value::String(_))) => !number,
                _ => false,
            }))
        });
        // A group file holds the harnesses by their keys.
        own || matches!(node, Node::Map(fields) if fields.iter().any(|(_, record)| matches!(record, Node::Map(_)) && named_by(record, number)))
    }
    let older = path.split(['/', '\\']).any(|part| part == "harnesses") && sides.iter().any(|side| named_by(side, false)) && !sides.iter().any(|side| named_by(side, true));
    through_of(path).filter(|_| !older)
}

fn node_of<T: Serialize>(value: &T, split: bool) -> Option<Node> {
    let text = if split { crate::model::split_form(|| serde_json::to_string(value)) } else { serde_json::to_string(value) };
    serde_json::from_str(&text.ok()?).ok()
}

/// A record names devices by the ids of rows the driver does not have: they are written as they were read.
fn through<T: Serialize + DeserializeOwned>(bytes: &[u8], split: bool) -> Option<Node> {
    let value = serde_json::from_slice::<T>(bytes).ok()?;
    structure_refs::store_form(&Rows::default(), || structure_refs::holders_scope(|| node_of(&value, split)))
}

/// A page names its identifiers by the ids of rows the driver does not have: they are
/// written as they were read.
fn page(bytes: &[u8], split: bool) -> Option<Node> {
    let pg: Page = serde_json::from_slice(bytes).ok()?;
    let rows: Rows = structure_refs::rows_of_file(&pg);
    structure_refs::store_form(&rows, || structure_refs::pages_scope(|| node_of(&pg, split)))
}

/// The merged file and what could not be merged.
#[derive(Clone, Debug, PartialEq)]
pub struct Merged {
    pub content: Vec<u8>,
    /// Where both sides differ (path in the file); the value of `ours` was kept.
    pub conflicts: Vec<String>,
}

/// A side of a merge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Ours,
    Theirs,
}

/// What both sides of a merge did at one place.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// One value changed differently: ours is kept.
    Value,
    /// Two new objects under one id or in one file: ours is kept.
    SameId,
    /// Deleted by this side, changed by the other.
    Deleted(Side),
    /// Different properties of one object changed: the merge takes both.
    Object,
    /// The driver does not merge the file, with its message: a newer layout or format, or no valid file.
    Refused(String),
}

impl Change {
    /// The driver reports it as a conflict.
    pub fn is_conflict(&self) -> bool {
        matches!(self, Change::Value | Change::SameId | Change::Deleted(_))
    }
}

/// A [`Change`] and where in the file it is.
#[derive(Clone, Debug, PartialEq)]
struct Found {
    place: String,
    change: Change,
    /// The values of the base, ours and theirs that a side can be taken of ([`resolve`]); none where none can.
    values: Option<Box<[Option<Node>; 3]>>,
}

impl Found {
    fn new(place: String, change: Change) -> Found {
        Found { place, change, values: None }
    }
}

/// Merges the versions `ours` and `theirs` of the file `path` of a split project
/// (path as in [`super::Files`]; only its name matters) that both come from `base`
/// (empty: the file is new on both sides).
pub fn merge_file(path: &str, base: &[u8], ours: &[u8], theirs: &[u8]) -> Result<Merged, String> {
    let (content, found) = merge_recorded(path, base, ours, theirs, &BTreeMap::new())?;
    Ok(Merged { content, conflicts: found.into_iter().filter(|f| f.change.is_conflict()).map(|f| f.place).collect() })
}

/// [`merge_file`] with everything both sides did ([`Change`]) and the sides `taken` at the places of conflicts.
fn merge_recorded(path: &str, base: &[u8], ours: &[u8], theirs: &[u8], taken: &BTreeMap<String, Side>) -> Result<(Vec<u8>, Vec<Found>), String> {
    let parse = |side: &str, bytes: &[u8]| serde_json::from_slice::<Node>(bytes).map_err(|e| openecraft_i18n::tr_fmt!("Not a valid project file: {}", format!("{path} ({side}): {e}")));
    let base_bytes = (!base.iter().all(u8::is_ascii_whitespace)).then_some(base);
    let mut base_node = base_bytes.map(|bytes| parse("base", bytes)).transpose()?;
    let (mut ours_node, mut theirs_node) = (parse("ours", ours)?, parse("theirs", theirs)?);
    let through = through_for(path, &base_node.iter().chain([&ours_node, &theirs_node]).collect::<Vec<_>>());
    let typed = read_typed(through, base_bytes.zip(base_node.as_mut()).into_iter().chain([(ours, &mut ours_node), (theirs, &mut theirs_node)]).collect());
    // A group file new on both sides holds the records each side added to its range; the file of a
    // library item of which a project has one (the dictionary) is the same item on both sides, and so is
    // that of the configurator, which both sides may write with their first configuration.
    let group = group_file(path);
    let one = super::library::one_item_file(path) || path.replace('\\', "/").ends_with("data/configuration.json");
    let base_node = base_node.or_else(|| (group || one).then(|| Node::Map(Vec::new())));
    let (mut base, mut ours, mut theirs) = (base_node, ours_node, theirs_node);
    // The order of a grouped kind of a side before layout 5 names the records by the number of
    // their id: in the form of this layout (`client.counter`) for the merge.
    let older_orders = if group_order(path) {
        let mut sides: Vec<&mut Node> = base.iter_mut().chain([&mut ours, &mut theirs]).collect();
        let older: Vec<bool> = sides.iter().map(|side| numbered_order(side)).collect();
        let mixed = older.iter().any(|o| *o) && sides.iter().any(|side| keyed_order(side));
        if mixed {
            sides.iter_mut().for_each(|side| to_keys(side));
        }
        mixed.then(|| (older[older.len() - 2], older[older.len() - 1]))
    } else {
        None
    };
    // Property ids written as numbers by a side before format 2026.12.21: in the form of the other
    // side (`client.counter`), so that a definition is the same record on both.
    if path.ends_with("property_db.json") {
        let mut sides: Vec<&mut Node> = base.iter_mut().chain([&mut ours, &mut theirs]).collect();
        let mut dotted = false;
        sides.iter_mut().for_each(|side| prop_ids_of(side, &mut |id| dotted |= matches!(id, Value::String(_))));
        if dotted {
            sides.iter_mut().for_each(|side| prop_ids_of(side, &mut |id| {
                if let Some(n) = id.as_u64().and_then(|n| u32::try_from(n).ok()) {
                    *id = Value::String(PropId::from_legacy(n).to_string());
                }
            }));
        }
    }
    if path.replace('\\', "/").ends_with("data/layout.json") {
        one_rule_per_route(base.iter_mut().chain([&mut ours, &mut theirs]).collect());
    }
    if path.replace('\\', "/").ends_with("data/report_blocks.json") {
        let known: Vec<(String, u64)> = base.iter().chain([&ours, &theirs]).flat_map(block_ids).collect();
        base.iter_mut().chain([&mut ours, &mut theirs]).for_each(|side| name_block_ids(side, &known));
    }
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    // The order of a list, also that of a kind of the library (`library/general/part.order.json`).
    let index = name.ends_with(&format!(".{}", super::INDEX_EXT));
    let page_order = index || name == "project.json";
    // A record of the property values is that of an object that exists elsewhere: added on both
    // sides, its values merge by property.
    let records = group && !values_file(path);
    let mut m = Merge { order: name == "order.json" || name.ends_with(".order.json"), index, page_order, filed: page_order, group: records, objects: objects_of(path), taken, at: Vec::new(), found: Vec::new() };
    // The index of a split project, or `project.json` of a project folder (its pages are
    // merged as the order of the pages like those of the index, `page_order`; `m.index`
    // stays off for it).
    if m.index || name == "project.json" {
        // A side written with a layout or file format this version does not know is
        // not merged under the rules of this one. (Only the index names them: the
        // driver of an older version cannot tell for the other files.)
        for side in base.iter().chain([&ours, &theirs]) {
            check_versions(side)?;
        }
    }
    if let (Some(base), true) = (&base, record_file(path)) {
        merge_record_fields(base, &mut ours, &mut theirs);
    }
    if path.ends_with("record_kinds.json") {
        newer_kinds(&mut ours, &mut theirs);
    }
    let mut merged = match (&ours, &theirs) {
        // The id counter: both sides counted on from the same value.
        (Node::Value(Value::Number(a)), Node::Value(Value::Number(b))) if name == "next_id.json" => Node::Value(a.as_u64().max(b.as_u64()).into()),
        // Two new files of the same name are two objects (two pages with the same
        // id), not versions of one.
        (Node::Map(_), _) | (_, Node::Map(_)) if base.is_none() && ours != theirs => {
            match m.conflict(Change::SameId, None, Some(&ours), Some(&theirs)) {
                Some(Side::Theirs) => theirs.clone(),
                _ => ours.clone(),
            }
        }
        _ => m.object(m.objects == Objects::File, base.as_ref(), &ours, &theirs),
    };
    if m.index {
        // The files a side of an older layout added are in its form (git merges only what both
        // changed): the merge takes the older layout, so that the next commit writes every file.
        if let (Some(a), Some(b), Node::Map(fields)) = (layout_of(&ours), layout_of(&theirs), &mut merged) {
            if let Some((_, layout)) = fields.iter_mut().find(|(key, _)| key == "layout") {
                *layout = Node::Value(a.min(b).into());
            }
        }
    }
    // A record a side before layout 5 removed is still in the group file of the side of this
    // layout: a conflict, so that the removal is not lost without a word.
    if let (Some((ours_older, theirs_older)), Some(Node::List(base_keys))) = (older_orders, &base) {
        let has = |side: &Node, key: &Node| matches!(side, Node::List(list) if list.contains(key));
        for key in base_keys {
            let lost = |older: &Node, is_older: bool, newer: &Node, is_newer: bool| is_older && !is_newer && !has(older, key) && has(newer, key);
            if let (Some(by), Node::Value(Value::String(key))) = (side_of(lost(&ours, ours_older, &theirs, theirs_older), lost(&theirs, theirs_older, &ours, ours_older)), key) {
                m.found.push(Found::new(format!("[{key}]"), Change::Deleted(by)));
            }
        }
    }
    // A part a side before layout 6 removed may still be in its part file on the side that wrote
    // the part files, which names it otherwise (an old name is a hash of the number): every part
    // the older side removed and the newer side no longer names is a conflict, so that the
    // removal is not lost without a word.
    if let (true, Some(Node::List(base_keys))) = (part_order(path), &base) {
        let has = |side: &Node, key: &Node| matches!(side, Node::List(list) if list.contains(key));
        let lost = |older: &Node, newer: &Node, key: &Node| !part_stems(older) && part_stems(newer) && !has(older, key) && !has(newer, key);
        for key in base_keys {
            let Node::Value(Value::String(stem)) = key else { continue };
            if let Some(by) = side_of(lost(&ours, &theirs, key), lost(&theirs, &ours, key)).filter(|_| !stem.contains('/')) {
                m.found.push(Found::new(format!("[{stem}]"), Change::Deleted(by)));
            }
        }
    }
    // The labeling schemes one side removed while the other moved them into files (`lost_schemes`).
    // The file format of the merged index: the newer of the two sides, and the standards format when the
    // merged standards hold items (one side added them, the other wrote the older format).
    if m.index || name == "project.json" {
        lost_schemes(base.as_ref(), &ours, &theirs, &mut m.found);
        lost_standard_items(base.as_ref(), &ours, &theirs, &mut m.found);
        keep_names(&mut merged, [&ours, &theirs]);
        let newest = [&ours, &theirs].into_iter().filter_map(format_of).max();
        let content = holds_standards(&merged).then_some(crate::model::STANDARDS_FORMAT);
        if let (Some(format), Node::Map(fields)) = (newest.max(content), &mut merged) {
            if let Some((_, Node::Map(project))) = fields.iter_mut().find(|(key, _)| key == "project") {
                if let Some((_, value)) = project.iter_mut().find(|(key, _)| key == "format") {
                    *value = Node::Value(format.number().into());
                }
            }
        }
    }
    // The pages are files of their own and name their identifiers by the id of a row: a row one
    // side dropped as unused may be named by a page of the other side.
    let merged = if name == "structures.json" { keep_rows(merged, &[&ours, &theirs], base.as_ref()) } else { merged };
    Ok((rewritten(through, typed, merged), m.found))
}

/// The side of which something holds, ours first.
fn side_of(ours: bool, theirs: bool) -> Option<Side> {
    if ours {
        Some(Side::Ours)
    } else {
        theirs.then_some(Side::Theirs)
    }
}

/// Refuses an index of a layout or file format this version does not know.
fn check_versions(index: &Node) -> Result<(), String> {
    if let Some(layout) = layout_of(index) {
        super::check_layout(layout)?;
    }
    if let Some(Node::Value(format)) = field_named(index, "project").and_then(|project| field_named(project, "format")) {
        crate::archive::refuse_newer(crate::model::file_format::of_value(format).unwrap_or(crate::model::FileFormat::from(u32::MAX)))?;
    }
    Ok(())
}

/// The routes laid by hand of the panel layouts `sides` (the base, if any, ours, theirs): the points a side before
/// format 2026.12.24 holds become routing rules once another side has the new form, and the rules that lay the same
/// route get one ID, so that a project converted in two copies apart has one rule for each route. A rule no side has
/// converted keeps the ID 0 and is named by its route; it gets one when the project is opened.
fn one_rule_per_route(mut sides: Vec<&mut Node>) {
    use crate::model::routing3d::{points_to_rules, RouteRule, RouteSetting};
    fn list<T: DeserializeOwned>(side: &Node, name: &str) -> Option<Vec<T>> {
        field_named(side, name).map_or(Some(Vec::new()), |list| serde_json::from_str(&serde_json::to_string(list).ok()?).ok())
    }
    let write = |side: &mut Node, name: &str, list: Option<Node>| {
        let Node::Map(fields) = side else { return };
        let Some(list) = list else { return };
        let empty = matches!(&list, Node::List(l) if l.is_empty());
        match fields.iter().position(|(k, _)| k == name) {
            Some(n) if empty => drop(fields.remove(n)),
            Some(n) => fields[n].1 = list,
            None if empty => {}
            None => fields.push((name.into(), list)),
        }
    };
    let lays = |rule: &Node| matches!(field_named(rule, "steps"), Some(Node::List(steps)) if steps.iter().any(|s| field_named(s, "point").or(field_named(s, "beside")).is_some()));
    let old = |side: &Node| matches!(field_named(side, "controls"), Some(Node::List(list)) if list.iter().any(|c| field_named(c, "points").or(field_named(c, "follow")).is_some()));
    let new = |side: &Node| matches!(field_named(side, "route_rules"), Some(Node::List(list)) if list.iter().any(lays));
    if sides.iter().any(|side| new(side)) {
        for side in sides.iter_mut().filter(|side| old(side)) {
            let (Some(mut settings), Some(mut rules)) = (list::<RouteSetting>(side, "controls"), list::<RouteRule>(side, "route_rules")) else { continue };
            points_to_rules(&mut settings, &mut rules, &mut |_| 0);
            let nodes = structure_refs::store_form(&Rows::default(), || structure_refs::holders_scope(|| (node_of(&settings, true), node_of(&rules, true))));
            write(side, "controls", nodes.0);
            write(side, "route_rules", nodes.1);
        }
    }
    // The ID of the rule for each route: that of the base, else the smaller one of both sides.
    let mut ids: BTreeMap<String, u64> = BTreeMap::new();
    let of = |side: &Node| match field_named(side, "route_rules") {
        Some(Node::List(rules)) => rules.iter().filter(|r| lays(r)).filter_map(|r| Some((route_of(r)?, number(r, "id")))).collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    let based = sides.len() == 3;
    for (n, side) in sides.iter().enumerate() {
        for (route, id) in of(side).into_iter().filter(|(_, id)| *id != 0) {
            let known = ids.entry(route).or_insert(id);
            if n > 0 && !(based && of(sides[0]).iter().any(|(_, base)| base == known)) {
                *known = id.min(*known);
            }
        }
    }
    for side in sides {
        let Node::Map(fields) = side else { continue };
        let Some((_, Node::List(rules))) = fields.iter_mut().find(|(k, _)| k == "route_rules") else { continue };
        let mut done = BTreeSet::new();
        for rule in rules.iter_mut().filter(|r| lays(r)) {
            let Some(route) = route_of(rule).filter(|r| done.insert(r.clone())) else { continue };
            if let (Some(id), Node::Map(fields)) = (ids.get(&route), rule) {
                if let Some((_, value)) = fields.iter_mut().find(|(k, _)| k == "id") {
                    *value = Node::Value((*id).into());
                }
            }
        }
    }
}

/// The names and IDs of the report blocks `side` that have one.
fn block_ids(side: &Node) -> Vec<(String, u64)> {
    let Node::List(blocks) = side else { return Vec::new() };
    blocks.iter().map(|b| (block_name(b), number(b, "id"))).filter(|(_, id)| *id != 0).collect()
}

fn block_name(block: &Node) -> String {
    match field_named(block, "name") {
        Some(Node::Value(Value::String(name))) => name.clone(),
        _ => String::new(),
    }
}

/// The report blocks `side` of an older file with the IDs opening it gives them
/// ([`crate::model::Project::settle_report_blocks`]), so that the blocks of all sides merge one by one. A block whose ID
/// an older version dropped takes the one the block of its name has on another side (`known`).
fn name_block_ids(side: &mut Node, known: &[(String, u64)]) {
    let Node::List(blocks) = side else { return };
    let mut taken: BTreeSet<u64> = blocks.iter().map(|b| number(b, "id")).collect();
    for block in blocks.iter_mut().filter(|b| number(b, "id") == 0) {
        let name = block_name(block);
        let named = crate::model::report_blocks::id_by_name(&name, |id| taken.contains(&id));
        let other = known.iter().find(|(n, id)| *n == name && !taken.contains(id)).map(|(_, id)| *id);
        let id = if known.iter().any(|(_, id)| *id == named) { named } else { other.unwrap_or(named) };
        taken.insert(id);
        if let Node::Map(fields) = block {
            fields.retain(|(key, _)| key != "id");
            fields.insert(0, ("id".into(), Node::Value(id.into())));
        }
    }
}

/// The key of the one route a routing rule is for.
fn route_of(rule: &Node) -> Option<String> {
    let target = field_named(rule, "applies_to")?;
    match field_named(target, "Route").or(field_named(target, "Wire"))? {
        Node::Value(Value::String(key)) => Some(key.clone()),
        // A cable: its ID in the store form.
        Node::Map(_) => field_named(target, "Route").map(|key| format!("cable {}", number(key, "id"))),
        _ => None,
    }
}

/// Whether `path` is a file of a record of a plugin, `data/records/<x>/<id>.json`.
fn record_file(path: &str) -> bool {
    path.replace('\\', "/").split('/').collect::<Vec<_>>().windows(2).any(|w| w == ["data", "records"])
}

/// Gives both sides the definition of the higher version of every kind of records they define differently.
fn newer_kinds(ours: &mut Node, theirs: &mut Node) {
    let (Node::Map(a), Node::Map(b)) = (ours, theirs) else { return };
    for (key, mine) in a {
        let Some((_, other)) = b.iter_mut().find(|(k, _)| k == key) else { continue };
        match number(mine, "version").cmp(&number(other, "version")) {
            std::cmp::Ordering::Less => mine.clone_from(other),
            std::cmp::Ordering::Greater => other.clone_from(mine),
            std::cmp::Ordering::Equal => {}
        }
    }
}

/// Gives both sides the merged value of every field of a record both changed whose merge rule has one
/// ([`crate::model::records::MergeRule`]).
fn merge_record_fields(base: &Node, ours: &mut Node, theirs: &mut Node) {
    use crate::model::records::Record;
    type Records = BTreeMap<String, Record>;
    let read = |side: &Node| serde_json::to_string(side).ok().and_then(|text| serde_json::from_str::<Records>(&text).ok());
    let (Some(old), Some(mut a), Some(mut b)) = (read(base), read(ours), read(theirs)) else { return };
    let mut changed = false;
    for (id, mine) in &mut a {
        let (Some(old), Some(other)) = (old.get(id), b.get_mut(id)) else { continue };
        for (field, rule) in mine.merge.clone() {
            let (was, here, there) = (old.fields.get(&field), mine.fields.get(&field), other.fields.get(&field));
            if here == there || here == was || there == was {
                continue;
            }
            if let Some(value) = rule.merge(was, here, there) {
                mine.put(&field, Some(&value));
                other.put(&field, Some(&value));
                changed = true;
            }
        }
    }
    let node = |side: &Records| serde_json::to_string(side).ok().and_then(|text| serde_json::from_str::<Node>(&text).ok());
    if let (true, Some(a), Some(b)) = (changed, node(&a), node(&b)) {
        (*ours, *theirs) = (a, b);
    }
}

/// The rows of the names of the project an index holds.
fn names_of(index: &Node) -> &[Node] {
    match field_named(index, "project").and_then(|project| field_named(project, "names")) {
        Some(Node::List(rows)) => rows,
        _ => &[],
    }
}

/// Puts the names of devices and cables only one side still has into the merged index, marked `removed`
/// ([`crate::model::names::ObjectName::removed`]): a page or record of that side may name them by id, and would
/// show no tag. Whether there was one.
fn keep_names(merged: &mut Node, sides: [&Node; 2]) -> bool {
    let mut present: BTreeSet<u64> = names_of(merged).iter().map(|row| number(row, "id")).collect();
    let harness = |row: &Node| matches!(field_named(row, "kind"), Some(Node::Value(Value::String(kind))) if kind == "harness");
    let mut kept = Vec::new();
    for row in sides.into_iter().flat_map(names_of).filter(|row| !harness(row)) {
        if let (true, Node::Map(fields)) = (present.insert(number(row, "id")), row) {
            let mut fields = fields.clone();
            fields.retain(|(key, _)| key != "removed");
            fields.push(("removed".into(), Node::Value(true.into())));
            kept.push(Node::Map(fields));
        }
    }
    if kept.is_empty() {
        return false;
    }
    let Node::Map(fields) = merged else { return false };
    let Some((_, Node::Map(project))) = fields.iter_mut().find(|(key, _)| key == "project") else { return false };
    match project.iter_mut().find(|(key, _)| key == "names") {
        Some((_, Node::List(rows))) => {
            rows.extend(kept);
            rows.sort_by_key(|row| number(row, "id"));
        }
        _ => {
            project.retain(|(key, _)| key != "names");
            project.push(("names".into(), Node::List(kept)));
        }
    }
    true
}

/// The client number whose client file (`data/clients/<n>.json`) names another computer on
/// each side, with the computer IDs of ours and theirs: two working copies took it before
/// either pushed (resolved by `resolve_client_clash`, [`crate::working_copy::resolve_here`]).
pub fn client_clash(path: &str, ours: &[u8], theirs: &[u8]) -> Option<(u16, String, String)> {
    if !client_file(path) {
        return None;
    }
    let read = |bytes: &[u8]| serde_json::from_slice::<crate::objectid::Client>(bytes).ok();
    let (ours, theirs) = (read(ours)?, read(theirs)?);
    (ours.number == theirs.number && !ours.computer.is_empty() && ours.computer != theirs.computer).then_some((ours.number, ours.computer, theirs.computer))
}

/// Whether `path` (in a project folder or split project) is a client file, `data/clients/<n>.json`.
pub fn client_file(path: &str) -> bool {
    let path = path.replace('\\', "/");
    path.rfind("data/clients/").map(|at| &path[at + "data/clients/".len()..]).is_some_and(|rest| !rest.contains('/') && rest.ends_with(".json"))
}

/// The error for a client file that git merged as text with both versions left in it: two
/// working copies took the same number, which taking one version would not resolve.
pub fn client_conflict(path: &str) -> String {
    openecraft_i18n::tr_fmt!("{} holds a merge conflict of git: two working copies took the same client number. Abort the merge (git merge --abort), run resolve_client_clash in a copy of one of the two branches, commit and merge again (a merge, not a rebase: git pull --no-rebase); set up the merge driver; taking one version would keep ids used twice", path)
}

/// A file of a split project (path as in [`merge_file`]) in the form the writer gives it, with
/// the same meaning: one property per line and, for a file of a model type, the keys in the
/// writer's order and the values at their default left out. For files edited by hand or by
/// another program (`fmt` of the command line).
pub fn canonical_file(path: &str, bytes: &[u8]) -> Result<Canonical, String> {
    let mut node = serde_json::from_slice::<Node>(bytes).map_err(|e| openecraft_i18n::tr_fmt!("Not a valid project file: {}", format!("{path}: {e}")))?;
    let through = through_for(path, &[&node]);
    let typed = read_typed(through, vec![(bytes, &mut node)]);
    Ok(Canonical { content: rewritten(through, typed, node), untyped: through.is_some() && !typed })
}

/// Whether a file reads as the model type of its kind; not for a kind the driver has no type for.
pub fn reads(path: &str, bytes: &[u8]) -> bool {
    through_of(path).is_some_and(|through| through(bytes, false).is_some())
}

/// A file in the form the writer gives it ([`canonical_file`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Canonical {
    pub content: Vec<u8>,
    /// A file of a model type that does not read as it (a value of another kind, a key a type
    /// without room for others does not know): written as the JSON it holds.
    pub untyped: bool,
}

/// A file of a model type is merged with its defaults written out: a side that left one
/// out (this version) and a side that wrote it (layout 2) hold the same value, and an
/// emptied list is a list, not a field removed. Only if every side reads as the type and
/// keeps every key: a side of a newer version may hold more. Otherwise every side is
/// merged as the JSON it holds, without the values the type knows at their default.
/// Returns whether the sides were read as the type.
fn read_typed(through: Option<Through>, mut sides: Vec<(&[u8], &mut Node)>) -> bool {
    let Some(through) = through else { return false };
    let full: Vec<Option<Node>> = sides.iter().map(|(bytes, _)| through(bytes, false)).collect();
    let typed = sides.iter().zip(&full).all(|((_, raw), full)| full.as_ref().is_some_and(|full| holds(full, raw)));
    for ((bytes, node), full) in sides.iter_mut().zip(full) {
        match (full, typed) {
            (Some(full), true) => **node = full,
            (Some(full), false) => {
                if let Some(split) = through(bytes, true) {
                    drop_defaults(node, &full, &split);
                }
            }
            (None, _) => {}
        }
    }
    typed
}

/// The content of a file: written by the model type again if it was read as one (the defaults
/// left out, the keys in the writer's order).
fn rewritten(through: Option<Through>, typed: bool, node: Node) -> Vec<u8> {
    let node = through.filter(|_| typed).and_then(|through| through(&written(&node), true)).unwrap_or(node);
    written(&node)
}

/// The file is a group file of a grouped kind, or the file of a large record of one
/// (`data/cables/0.16-31.json`, `data/cables/0.52.json`): records keyed by id.
fn group_file(path: &str) -> bool {
    let path = path.replace('\\', "/");
    let Some(at) = path.rfind("data/") else { return false };
    let rest = &path[at..];
    super::group_kind(rest).is_some_and(|kind| rest[5 + kind.len() + 1..].split('/').count() == 1 && rest.ends_with(".json") && !rest.ends_with("/order.json"))
}

/// The file is a group file of the property values of objects (`data/property_rows/0.0-255.json`).
fn values_file(path: &str) -> bool {
    let path = path.replace('\\', "/");
    path.rfind("data/").is_some_and(|at| super::group_kind(&path[at..]) == Some(super::ROWS))
}

/// The file is the order of a grouped kind (`data/cables/order.json`).
fn group_order(path: &str) -> bool {
    let path = path.replace('\\', "/");
    let Some(at) = path.rfind("data/") else { return false };
    let rest = &path[at..];
    super::group_kind(rest).is_some() && rest.ends_with("/order.json") && rest.matches('/').count() == 2
}

/// The file is the order of the parts (`data/parts/order.json`, `library/<standard>/part.order.json`).
fn part_order(path: &str) -> bool {
    let parts: Vec<&str> = path.split(['/', '\\']).collect();
    matches!(parts[..], [.., "data", "parts", "order.json"] | [.., super::library::DIR, _, "part.order.json"])
}

/// The field `name` of an object.
fn field_named<'a>(node: &'a Node, name: &str) -> Option<&'a Node> {
    match node {
        Node::Map(fields) => fields.iter().find(|(key, _)| key == name).map(|(_, value)| value),
        _ => None,
    }
}

/// The names of the labeling schemes the index of a project folder holds in the marking settings.
fn held_schemes(index: &Node) -> BTreeSet<&str> {
    let list = field_named(index, "project").and_then(|project| field_named(project, "marking")).and_then(|marking| field_named(marking, "schemes"));
    let Some(Node::List(list)) = list else { return BTreeSet::new() };
    list.iter()
        .filter_map(|scheme| match field_named(scheme, "name") {
            Some(Node::Value(Value::String(name))) => Some(name.as_str()),
            _ => None,
        })
        .collect()
}

/// The names of the labeling schemes the index of a project folder names as library files (`filed`).
fn filed_schemes(index: &Node) -> BTreeSet<&str> {
    match field_named(index, "filed").and_then(|filed| field_named(filed, "labeling_scheme")) {
        Some(Node::List(keys)) => keys
            .iter()
            .filter_map(|key| match key {
                Node::Value(Value::String(key)) => Some(key.as_str()),
                _ => None,
            })
            .collect(),
        _ => BTreeSet::new(),
    }
}

/// The labeling schemes the base held in `project.json` (a folder before layout 11) that one side
/// removed while the other moved them into library files: a conflict each, so that the removal is not
/// lost without a word (git takes the library files the other side added, which bring them back).
fn lost_schemes(base: Option<&Node>, ours: &Node, theirs: &Node, found: &mut Vec<Found>) {
    let Some(base) = base else { return };
    let (base_filed, sides) = (filed_schemes(base), [(held_schemes(ours), filed_schemes(ours)), (held_schemes(theirs), filed_schemes(theirs))]);
    for name in held_schemes(base).into_iter().filter(|name| !base_filed.contains(name)) {
        let gone = |(held, filed): &(BTreeSet<&str>, BTreeSet<&str>)| !held.contains(name) && !filed.contains(name);
        let moved = |(_, filed): &(BTreeSet<&str>, BTreeSet<&str>)| filed.contains(name);
        if let Some(by) = side_of(gone(&sides[0]) && moved(&sides[1]), gone(&sides[1]) && moved(&sides[0])) {
            found.push(Found::new(format!("project.marking.schemes[{name}]"), Change::Deleted(by)));
        }
    }
}

/// Items of standards: `<standard>/<kind>` and key.
type Keys = BTreeSet<(String, String)>;

/// The items of the standards the index holds (`project.standards.libraries`), as `<standard>/<kind>` and key.
fn held_standards(index: &Node) -> Keys {
    let libraries = field_named(index, "project").and_then(|project| field_named(project, "standards")).and_then(|standards| field_named(standards, "libraries"));
    let mut out = BTreeSet::new();
    let Some(Node::Map(libraries)) = libraries else { return out };
    for (standard, library) in libraries {
        let Node::Map(kinds) = library else { continue };
        for (kind, items) in kinds {
            out.extend(super::library::keys_held(kind, items).into_iter().map(|key| (super::library::kind_in(standard, kind), key)));
        }
    }
    out
}

/// The items of the standards the index of a project folder names as library files (`filed`), as [`held_standards`].
fn filed_standards(index: &Node) -> Keys {
    let Some(Node::Map(filed)) = field_named(index, "filed") else { return BTreeSet::new() };
    let keys = |keys: &Node| match keys {
        Node::List(keys) => keys.iter().filter_map(|key| match key {
            Node::Value(Value::String(key)) => Some(key.clone()),
            _ => None,
        }).collect(),
        _ => Vec::new(),
    };
    filed.iter().filter(|(kind, _)| kind.contains('/')).flat_map(|(kind, held)| keys(held).into_iter().map(|key| (kind.clone(), key))).collect()
}

/// [`lost_schemes`] of the items of the standards other than General, which the base held in `project.json` (a folder
/// before layout 29).
fn lost_standard_items(base: Option<&Node>, ours: &Node, theirs: &Node, found: &mut Vec<Found>) {
    let Some(base) = base else { return };
    let base_filed = filed_standards(base);
    let sides = [ours, theirs].map(|side| (held_standards(side), filed_standards(side)));
    for item in held_standards(base).difference(&base_filed) {
        let gone = |(held, filed): &(Keys, Keys)| !held.contains(item) && !filed.contains(item);
        let moved = |(_, filed): &(Keys, Keys)| filed.contains(item);
        if let Some(by) = side_of(gone(&sides[0]) && moved(&sides[1]), gone(&sides[1]) && moved(&sides[0])) {
            found.push(Found::new(format!("project.standards.libraries/{}[{}]", item.0, item.1), Change::Deleted(by)));
        }
    }
}

/// An order of the parts that names part files (`SIE/3RT2015-1BB41`, layout 6 and later), not
/// only the files of the older names (`<name>~<hash>`).
fn part_stems(node: &Node) -> bool {
    matches!(node, Node::List(list) if list.iter().any(|key| matches!(key, Node::Value(Value::String(key)) if key.contains('/'))))
}

/// An order that names records by the number of their id (a grouped kind before layout 5).
fn numbered_order(node: &Node) -> bool {
    matches!(node, Node::List(list) if list.iter().any(|key| matches!(key, Node::Value(Value::String(key)) if !key.contains('.') && key.parse::<u64>().is_ok())))
}

/// An order that names records by `client.counter`.
fn keyed_order(node: &Node) -> bool {
    matches!(node, Node::List(list) if list.iter().any(|key| matches!(key, Node::Value(Value::String(key)) if key.contains('.'))))
}

/// The order with every number of an id written as `client.counter`.
fn to_keys(node: &mut Node) {
    if let Node::List(list) = node {
        for key in list.iter_mut() {
            if let Node::Value(Value::String(text)) = key {
                if let Ok(id) = text.parse::<u64>() {
                    *text = super::id_key(id);
                }
            }
        }
    }
}

/// Calls `f` with the ids of the property definitions of a property library and the ids their
/// formats are bound to.
fn prop_ids_of(lib: &mut Node, f: &mut impl FnMut(&mut Value)) {
    let Node::Map(fields) = lib else { return };
    let Some((_, Node::List(defs))) = fields.iter_mut().find(|(k, _)| k == "properties") else { return };
    for def in defs {
        let Node::Map(def) = def else { continue };
        for (key, node) in def.iter_mut() {
            match (key.as_str(), node) {
                ("id", Node::Value(id)) => f(id),
                ("format", Node::Map(format)) => {
                    let Some((_, Node::List(bindings))) = format.iter_mut().find(|(k, _)| k == "bindings") else { continue };
                    for b in bindings {
                        if let Node::Map(b) = b {
                            if let Some((_, Node::Value(id))) = b.iter_mut().find(|(k, _)| k == "id") {
                                f(id);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// The file format an index names (`project.format`).
fn format_of(index: &Node) -> Option<crate::model::FileFormat> {
    let Node::Map(fields) = index else { return None };
    let Some(Node::Map(project)) = get(fields, "project") else { return None };
    match get(project, "format") {
        Some(Node::Value(format)) => crate::model::file_format::of_value(format),
        _ => None,
    }
}

/// Whether a standard of the index holds an item: in the index (`project.standards.libraries`), or in a library file,
/// whose keys the index of a folder names.
fn holds_standards(index: &Node) -> bool {
    if !filed_standards(index).is_empty() {
        return true;
    }
    let Node::Map(fields) = index else { return false };
    let Some(Node::Map(project)) = get(fields, "project") else { return false };
    let Some(Node::Map(standards)) = get(project, "standards") else { return false };
    matches!(get(standards, "libraries"), Some(Node::Map(libraries)) if libraries.iter().any(|(_, library)| !empty(library)))
}

/// The layout an index names.
fn layout_of(index: &Node) -> Option<u32> {
    let Node::Map(fields) = index else { return None };
    match fields.iter().find(|(key, _)| key == "layout") {
        Some((_, Node::Value(Value::Number(layout)))) => Some(layout.as_u64().unwrap_or(0) as u32),
        _ => None,
    }
}

/// Whether `typed` (a file read through its model type) holds every key of `raw` (the file):
/// the type lost no field it does not know. An empty value is none to lose.
fn holds(typed: &Node, raw: &Node) -> bool {
    match (typed, raw) {
        (Node::Map(t), Node::Map(r)) => r.iter().all(|(key, value)| empty(value) || t.iter().find(|(k, _)| k == key).is_some_and(|(_, t)| holds(t, value))),
        (Node::List(t), Node::List(r)) => t.len() == r.len() && t.iter().zip(r).all(|(t, r)| holds(t, r)),
        _ => true,
    }
}

fn empty(node: &Node) -> bool {
    match node {
        Node::Value(Value::Null | Value::Bool(false)) => true,
        Node::Value(Value::String(text)) => text.is_empty(),
        Node::Value(Value::Number(n)) => n.as_f64() == Some(0.0),
        Node::List(list) => list.is_empty(),
        Node::Map(map) => map.is_empty(),
        Node::Value(_) => false,
    }
}

fn get<'a>(map: &'a [(String, Node)], key: &str) -> Option<&'a Node> {
    map.iter().find(|(k, _)| k == key).map(|(_, node)| node)
}

/// Removes from `raw` the fields the model type leaves out at their default: those `full` (the
/// file read through the type, defaults written out) has and `split` (the same, defaults left
/// out) has not.
fn drop_defaults(raw: &mut Node, full: &Node, split: &Node) {
    match (raw, full, split) {
        (Node::Map(r), Node::Map(f), Node::Map(s)) => {
            r.retain(|(key, _)| get(f, key).is_none() || get(s, key).is_some());
            for (key, node) in r.iter_mut() {
                if let (Some(f), Some(s)) = (get(f, key), get(s, key)) {
                    drop_defaults(node, f, s);
                }
            }
        }
        (Node::List(r), Node::List(f), Node::List(s)) if r.len() == f.len() && f.len() == s.len() => {
            for ((r, f), s) in r.iter_mut().zip(f).zip(s) {
                drop_defaults(r, f, s);
            }
        }
        _ => {}
    }
}

/// Where a file holds objects at its top (the records of a list are objects wherever they are).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Objects {
    None,
    /// The file is one object: a page, a part, an item of the library.
    File,
    /// Its entries are: a group file, the data of a device.
    Entries,
}

fn objects_of(path: &str) -> Objects {
    let parts: Vec<&str> = path.split(['/', '\\']).collect();
    if !parts.last().is_some_and(|name| name.ends_with(".json") && *name != "order.json" && !name.ends_with(".order.json")) {
        return Objects::None;
    }
    if group_file(path) {
        return Objects::Entries;
    }
    if parts.contains(&super::library::DIR) || (parts.len() >= 2 && parts[parts.len() - 2] == super::PAGES) {
        return Objects::File;
    }
    match parts.iter().rposition(|part| *part == "data").map(|at| &parts[at + 1..]) {
        Some(["devices" | "strips" | "plugs" | "plc_cards", _, ..]) => Objects::Entries,
        Some(["cables" | "harnesses" | "parts" | "symbols", _, ..]) => Objects::File,
        _ => Objects::None,
    }
}

/// An object without the records it holds, which are objects of their own.
fn own(node: &Node) -> Node {
    match node {
        Node::Map(fields) => Node::Map(fields.iter().filter(|(_, value)| !matches!(value, Node::List(list) if by_id(list).is_some())).map(|(key, value)| (key.clone(), own(value))).collect()),
        other => other.clone(),
    }
}

struct Merge<'a> {
    /// The file is the order of the records of a list.
    order: bool,
    /// The file is the index of a split project.
    index: bool,
    /// The `pages` of the file are the order of the pages: the index, or `project.json` of a
    /// project folder.
    page_order: bool,
    /// The file is the index or `project.json` of a project folder: the lists of its `filed` are
    /// names (`storage::Filed`).
    filed: bool,
    /// The file is a group file: its entries are records ([`group_file`]).
    group: bool,
    objects: Objects,
    /// The side taken at the place of a conflict.
    taken: &'a BTreeMap<String, Side>,
    /// Path to what is merged.
    at: Vec<String>,
    found: Vec<Found>,
}

type Entries<'a> = Vec<(String, &'a Node)>;

impl Merge<'_> {
    fn found(&mut self, change: Change) {
        self.found.push(Found::new(if self.at.is_empty() { "/".into() } else { self.at.join("") }, change));
    }

    /// Records a conflict with its values; the side taken here.
    fn conflict(&mut self, change: Change, base: Option<&Node>, ours: Option<&Node>, theirs: Option<&Node>) -> Option<Side> {
        self.found(change);
        let found = self.found.last_mut()?;
        found.values = Some(Box::new([base, ours, theirs].map(|node| node.cloned())));
        self.taken.get(&found.place).copied()
    }

    /// One value that both sides changed: that of the side taken, else ours.
    fn value(&mut self, base: Option<&Node>, ours: &Node, theirs: &Node) -> Node {
        match self.conflict(Change::Value, base, Some(ours), Some(theirs)) {
            Some(Side::Theirs) => theirs.clone(),
            _ => ours.clone(),
        }
    }

    /// [`Merge::merge`] of what is an object if `object`: records that both sides changed it when
    /// none of its own properties is a conflict.
    fn object(&mut self, object: bool, base: Option<&Node>, ours: &Node, theirs: &Node) -> Node {
        let from = self.found.len();
        let merged = self.merge(base, ours, theirs);
        if let Some(base) = base.filter(|base| object && ours != theirs && *base != ours && *base != theirs) {
            let at = self.at.concat().len();
            // A conflict behind a `[` is one of a record the object holds.
            let conflict = self.found[from..].iter().any(|f| f.change.is_conflict() && !f.place.get(at..).unwrap_or_default().contains('['));
            let (b, o, t) = (own(base), own(ours), own(theirs));
            if !conflict && b != o && b != t && o != t {
                self.found(Change::Object);
            }
        }
        merged
    }

    fn merge(&mut self, base: Option<&Node>, ours: &Node, theirs: &Node) -> Node {
        if ours == theirs || base == Some(theirs) {
            return ours.clone();
        }
        if base == Some(ours) {
            return theirs.clone();
        }
        match (ours, theirs) {
            // A point is one value, as a list of numbers is: a place neither side chose is no merge.
            (Node::Map(_), Node::Map(_)) if ours.is_point() && theirs.is_point() => self.value(base, ours, theirs),
            (Node::Map(o), Node::Map(t)) => {
                let b = match base {
                    Some(Node::Map(b)) => fields(b),
                    _ => Vec::new(),
                };
                let sep = if self.at.is_empty() { "" } else { "." };
                // The records of a group file: the same id added on both sides is two objects.
                let records = self.group && self.at.is_empty();
                Node::Map(self.entries(b, fields(o), fields(t), |key| format!("{sep}{key}"), records))
            }
            (Node::List(o), Node::List(t)) => {
                let base_list = match base {
                    Some(Node::List(b)) => b.as_slice(),
                    _ => &[],
                };
                let names = self.order || (self.page_order && self.at == ["pages"]) || (self.filed && self.at.len() == 2 && self.at[0] == "filed");
                match (keyed(base_list, names), keyed(o, names), keyed(t, names)) {
                    (Some(b), Some(o), Some(t)) => Node::List(self.entries(b, o, t, |key| format!("[{key}]"), true).into_iter().map(|(_, node)| node).collect()),
                    _ => self.value(base, ours, theirs),
                }
            }
            _ => self.value(base, ours, theirs),
        }
    }

    /// Merges entries with unique keys (fields of a record, records of a list): in the
    /// order of `ours`, what `theirs` added behind the entry it follows there.
    /// `records`: two entries added under the same key are two objects, not one.
    fn entries(&mut self, base: Entries, ours: Entries, theirs: Entries, label: impl Fn(&str) -> String, records: bool) -> Vec<(String, Node)> {
        let mut out: Vec<(String, Node)> = Vec::new();
        let objects = self.at.is_empty() && self.objects == Objects::Entries;
        for (key, o) in &ours {
            self.at.push(label(key));
            match (find(&base, key), find(&theirs, key)) {
                (b, Some(t)) => {
                    if records && b.is_none() && *o != t {
                        // The same id for two new objects.
                        let taken = self.conflict(Change::SameId, None, Some(o), Some(t));
                        out.push((key.clone(), if taken == Some(Side::Theirs) { t.clone() } else { (*o).clone() }));
                    } else {
                        out.push((key.clone(), self.object(records || objects, b, o, t)));
                    }
                }
                (None, None) => out.push((key.clone(), (*o).clone())),
                // Removed by them.
                (Some(b), None) => {
                    if b != *o && self.conflict(Change::Deleted(Side::Theirs), Some(b), Some(o), None) != Some(Side::Theirs) {
                        out.push((key.clone(), (*o).clone()));
                    }
                }
            }
            self.at.pop();
        }
        let mut before: Option<&str> = None;
        for (i, (key, t)) in theirs.iter().enumerate() {
            let new = match find(&base, key) {
                _ if find(&ours, key).is_some() => false,
                // Removed by us, changed by them: stays removed unless their side is taken.
                Some(b) => {
                    b != *t && {
                        self.at.push(label(key));
                        let taken = self.conflict(Change::Deleted(Side::Ours), Some(b), None, Some(t));
                        self.at.pop();
                        taken == Some(Side::Theirs)
                    }
                }
                None => true,
            };
            if new {
                // Behind the entry it follows; in front if it comes before all of ours.
                let leads = before.is_none() && theirs[i + 1..].iter().any(|(k, _)| find(&ours, k).is_some());
                let at = before.and_then(|b| out.iter().position(|(k, _)| k == b)).map_or(if leads { 0 } else { out.len() }, |i| i + 1);
                out.insert(at, (key.clone(), (*t).clone()));
            }
            if out.iter().any(|(k, _)| k == key) {
                before = Some(key);
            }
        }
        out
    }
}

/// The rows of the structure management ([`crate::model::structure`]) of a node.
fn segments(node: &Node) -> &[Node] {
    match node {
        Node::Map(fields) => match fields.iter().find(|(k, _)| k == "segments") {
            Some((_, Node::List(rows))) => rows,
            _ => &[],
        },
        _ => &[],
    }
}

fn number(row: &Node, name: &str) -> u64 {
    match row {
        Node::Map(fields) => fields.iter().find(|(k, _)| k == name).and_then(|(_, v)| if let Node::Value(Value::Number(n)) = v { n.as_u64() } else { None }).unwrap_or(0),
        _ => 0,
    }
}

/// The row without its definition: what a row a side removed deliberately comes back as.
fn undefined(row: &Node) -> Node {
    match row {
        Node::Map(fields) => Node::Map(fields.iter().filter(|(k, _)| k != "defined" && k != "description").cloned().collect()),
        other => other.clone(),
    }
}

/// The merged structure file with every row back that a side still had (a defined one without
/// its definition: the removal stands, the next save drops the row when no page names it,
/// losing it would lose the structure of a page that does), and the rows above a row that is
/// there (a level without the level above would read as a top level).
fn keep_rows(merged: Node, sides: &[&Node], base: Option<&Node>) -> Node {
    let Node::Map(mut fields) = merged else { return merged };
    let Some(at) = fields.iter().position(|(k, _)| k == "segments") else {
        // Nothing merged to keep rows in: a side with rows, none in the result.
        if sides.iter().all(|side| segments(side).is_empty()) {
            return Node::Map(fields);
        }
        fields.push(("segments".into(), Node::List(Vec::new())));
        return keep_rows(Node::Map(fields), sides, base);
    };
    let Node::List(rows) = &mut fields[at].1 else { return Node::Map(fields) };
    let mut present: std::collections::BTreeSet<u64> = rows.iter().map(|r| number(r, "id")).collect();
    let before = rows.len();
    let from = |id: u64| sides.iter().copied().chain(base).flat_map(segments).find(|r| number(r, "id") == id).cloned();
    for row in sides.iter().flat_map(|side| segments(side)) {
        let id = number(row, "id");
        if id != 0 && present.insert(id) {
            rows.push(undefined(row));
        }
    }
    let mut i = 0;
    while i < rows.len() {
        let parent = number(&rows[i], "parent");
        if parent != 0 && !present.contains(&parent) {
            if let Some(row) = from(parent) {
                present.insert(parent);
                rows.push(undefined(&row));
            }
        }
        i += 1;
    }
    if rows.len() > before {
        // As the writer orders them: by aspect, then id.
        rows.sort_by_key(|r| (number(r, "aspect"), number(r, "id")));
    }
    Node::Map(fields)
}

fn fields(map: &[(String, Node)]) -> Entries<'_> {
    map.iter().map(|(k, v)| (k.clone(), v)).collect()
}

fn find<'a>(list: &Entries<'a>, key: &str) -> Option<&'a Node> {
    list.iter().find(|(k, _)| k == key).map(|(_, node)| *node)
}

fn keyed(list: &[Node], names: bool) -> Option<Entries<'_>> {
    if names {
        by_text(list)
    } else {
        by_id(list)
    }
}

/// The records of a list by their `id`; none if a record has none or ids repeat. A
/// property row has none: it is named by its object, property and index.
fn by_id(list: &[Node]) -> Option<Entries<'_>> {
    let mut seen = BTreeSet::new();
    list.iter()
        .map(|node| {
            let Node::Map(fields) = node else { return None };
            let number = |name: &str| match fields.iter().find(|(k, _)| k == name) {
                Some((_, Node::Value(Value::Number(n)))) => Some(n.to_string()),
                // The id of a property definition, `"client.counter"`.
                Some((_, Node::Value(Value::String(text)))) if name == "id" && text.contains('.') => PropId::parse(text).map(|p| p.to_string()),
                _ => None,
            };
            // The property of a row, written as a number before format 2026.12.21.
            let prop = || match fields.iter().find(|(k, _)| k == "prop") {
                Some((_, Node::Value(v))) => serde_json::from_value::<PropId>(v.clone()).ok().map(|p| p.to_string()),
                _ => None,
            };
            let id = match number("id") {
                // A routing rule no side has given an ID yet ([`one_rule_per_route`]).
                Some(id) if id == "0" && route_of(node).is_some() => format!("route:{}", route_of(node)?),
                Some(id) => id,
                None => format!("row:{}.{}.{}", number("object")?, prop()?, number("index").unwrap_or_else(|| "0".into())),
            };
            seen.insert(id.clone()).then_some((id, node))
        })
        .collect()
}

/// The names of a list of names; none if it holds something else or a name repeats.
fn by_text(list: &[Node]) -> Option<Entries<'_>> {
    let mut seen = BTreeSet::new();
    list.iter()
        .map(|node| match node {
            Node::Value(Value::String(name)) if seen.insert(name.clone()) => Some((name.clone(), node)),
            _ => None,
        })
        .collect()
}

/// Merges every file of two split projects that come from `base`, like git with the
/// merge driver: files only one side changed are taken from it, a file one side removed
/// and the other changed is a conflict (the changed file is kept). The graphics file of a
/// page of `base` that both sides drew on first is merged from an empty one (git cannot
/// tell the driver, which takes such files for two objects). Returns the files and the
/// conflicts (`<file>: <place>`).
pub fn merge_files(base: &super::Files, ours: &super::Files, theirs: &super::Files) -> (super::Files, Vec<String>) {
    let (out, found) = merge_files_recorded(base, ours, theirs);
    let conflicts = found.into_iter().filter_map(|(name, found)| match found.change {
        Change::Refused(message) => panic!("{message}"),
        change => change.is_conflict().then(|| format!("{name}: {}", found.place)),
    });
    (out, conflicts.collect())
}

/// The file `name` that both sides hold and changed since `b` of the files `base`, with everything both did; one the
/// driver refuses keeps ours. The graphics file of a page of `base` that both drew on first is merged from an empty one.
fn merge_both(name: &str, base: &super::Files, b: Option<&Vec<u8>>, [o, t]: [&Vec<u8>; 2], taken: &BTreeMap<String, Side>) -> (Vec<u8>, Vec<Found>) {
    let drawn_first = b.is_none() && graphics::page_file(name).is_some_and(|page| base.contains_key(&page));
    let b = if drawn_first { b"{}".as_slice() } else { b.map(Vec::as_slice).unwrap_or_default() };
    merge_recorded(name, b, o, t, taken).unwrap_or_else(|message| (o.clone(), vec![Found::new("/".into(), Change::Refused(message))]))
}

/// [`merge_files`] with everything both sides did, by file; a file the driver refuses keeps ours.
fn merge_files_recorded(base: &super::Files, ours: &super::Files, theirs: &super::Files) -> (super::Files, Vec<(String, Found)>) {
    let mut out = super::Files::new();
    let mut found = Vec::new();
    let names: BTreeSet<&String> = ours.keys().chain(theirs.keys()).collect();
    for name in names {
        let content = match (base.get(name), ours.get(name), theirs.get(name)) {
            (_, Some(o), Some(t)) if o == t => Some(o.clone()),
            (Some(b), Some(o), Some(t)) if b == o => Some(t.clone()),
            (Some(b), Some(o), Some(t)) if b == t => Some(o.clone()),
            (b, Some(o), Some(t)) => {
                let (content, here) = merge_both(name, base, b, [o, t], &BTreeMap::new());
                found.extend(here.into_iter().map(|f| (name.clone(), f)));
                Some(content)
            }
            (None, o, t) => o.or(t).cloned(),
            (Some(b), Some(kept), None) | (Some(b), None, Some(kept)) if b != kept => {
                let by = if ours.contains_key(name) { Side::Theirs } else { Side::Ours };
                found.push((name.clone(), Found::new(WHOLE_FILE.into(), Change::Deleted(by))));
                Some(kept.clone())
            }
            // Removed by one side.
            (Some(_), _, _) => None,
        };
        if let Some(content) = content {
            out.insert(name.clone(), content);
        }
    }
    // An index one side alone changed was taken as it is, without the names it removed. (git calls no
    // driver for such a file: there `verify` lists what names a removed device.)
    for name in [super::INDEX, "project.json"] {
        let (Some(content), Some(o), Some(t)) = (out.get(name), ours.get(name), theirs.get(name)) else { continue };
        if o == t {
            continue;
        }
        let read = |bytes: &[u8]| serde_json::from_slice::<Node>(bytes).ok();
        if let (Some(mut merged), Some(o), Some(t)) = (read(content), read(o), read(t)) {
            if keep_names(&mut merged, [&o, &t]) {
                out.insert(name.into(), written(&merged));
            }
        }
    }
    (out, found)
}

#[cfg(test)]
mod tests;
