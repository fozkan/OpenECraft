//! The conflicts of a merge of git resolved with a side per value (roadmap 3.29 PR 7): the files git left unmerged are merged
//! again from their three sides, as the merge driver does, with the sides the user took. A page that one side deleted
//! and the other changed is one conflict, whichever of its two files git names: both stay or both go. A file of records that
//! one side emptied, and git so deleted, is merged record by record.

use super::super::canonical::{written, Node};
use super::analysis::{is_index, STRUCTURES};
use super::{client_clash, client_conflict, field_named, graphics, group_file, keep_names, keep_rows, merge_both, names_of, number, segments, values_file, Change, Found, Side};
use crate::storage::{group_kind, parse_id_key, Files, BY_DEVICE, PAGES, ROWS};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The place of a conflict about a whole file: one side deleted it, the other changed it.
pub const WHOLE_FILE: &str = "modify/delete";

/// The sides taken, by the file and the place of a [`Conflict`].
pub type Choices = BTreeMap<(String, String), Side>;

/// A place at which both sides differ.
#[derive(Clone, Debug, PartialEq)]
pub struct Conflict {
    pub file: String,
    pub place: String,
    pub change: Change,
    /// What the base, ours and theirs have there: a text as it is, all else as the files hold it; none where a side has nothing.
    pub values: [Option<String>; 3],
    /// A side can be taken. Not of a change that no value of the file shows (what a side of an older layout removed):
    /// it stays as the merge has it.
    pub free: bool,
}

/// The files resolved, and what was in conflict.
#[derive(Debug, Default)]
pub struct Resolved {
    /// The content by path; none: the file goes.
    pub files: BTreeMap<String, Option<Vec<u8>>>,
    pub conflicts: Vec<Conflict>,
}

/// Merges the files `unmerged` of the three sides with the sides `taken`; where none is, as [`super::merge_files`] does.
pub fn resolve(base: &Files, ours: &Files, theirs: &Files, unmerged: &BTreeSet<String>, taken: &Choices) -> Resolved {
    let mut out = Resolved::default();
    let page_of = |name: &str| graphics::page_file(name).unwrap_or_else(|| name.to_string());
    let mut pages = BTreeSet::new();
    for name in unmerged {
        let page = page_of(name);
        let whole = page.starts_with(&format!("{PAGES}/")) && base.contains_key(&page) && ours.contains_key(&page) != theirs.contains_key(&page);
        if whole {
            if pages.insert(page.clone()) {
                deleted(&mut out, &page, [base, ours, theirs], taken);
            }
            continue;
        }
        let emptied = b"{}".to_vec();
        let side = |files: &'_ Files| files.get(name).cloned().or_else(|| (group_file(name) && base.contains_key(name)).then(|| emptied.clone()));
        match (base.get(name), side(ours), side(theirs)) {
            (b, Some(o), Some(t)) => {
                let here = taken.iter().filter(|((file, _), _)| file == name).map(|((_, place), side)| (place.clone(), *side)).collect();
                let (content, mut found) = merge_both(name, base, b, [&o, &t], &here);
                if client_clash(name, &o, &t).is_some() {
                    found = vec![Found::new("/".into(), Change::Refused(client_conflict(name)))];
                }
                let holds = !group_file(name) || content.iter().any(|byte| !byte.is_ascii_whitespace() && !b"{}".contains(byte));
                out.files.insert(name.clone(), holds.then_some(content));
                out.conflicts.extend(found.into_iter().filter(|f| f.change.is_conflict() || matches!(f.change, Change::Refused(_))).map(|f| conflict(name, f)));
            }
            (Some(_), Some(_), None) | (Some(_), None, Some(_)) => deleted(&mut out, name, [base, ours, theirs], taken),
            // git placed a side under another name (a rename it saw).
            _ => {
                let refused = openecraft_i18n::tr("Git took it for a renamed file").to_string();
                out.conflicts.push(conflict(name, Found::new("/".into(), Change::Refused(refused))));
            }
        }
    }
    out
}

/// What the deletion of an object or page that stays by its conflict removed from other files, which git takes without a
/// conflict as only the deleting side changed them: the values and the data of its device, the name of that, the rows of
/// the structure and the place of a page. `merged`: the files of the project as they are merged with the sides `taken`. The
/// files that change. Not of a side of an older layout, which holds these values in other files.
pub fn bring_back(merged: &Files, [base, ours, theirs]: [&Files; 3], conflicts: &[Conflict], taken: &Choices) -> Files {
    let mut out = Files::new();
    for (by, from, gone_in) in [(Side::Theirs, ours, theirs), (Side::Ours, theirs, ours)] {
        let stays = |c: &&Conflict| c.change == Change::Deleted(by) && !values_file(&c.file) && taken.get(&(c.file.clone(), c.place.clone())).map_or(c.place == WHOLE_FILE || by == Side::Theirs, |side| *side != by);
        let mut ids = BTreeSet::new();
        let mut pages = Vec::new();
        for c in conflicts.iter().filter(stays) {
            if c.place == WHOLE_FILE {
                let drawing = drawing_of(&c.file);
                std::iter::once(&c.file).chain(&drawing).filter_map(|file| read(from, file)).for_each(|node| ids_of(&node, true, &mut ids));
                pages.extend(c.file.strip_prefix(&format!("{PAGES}/")).and_then(|file| file.strip_suffix(".json")));
            } else if let Some(node) = c.values[if by == Side::Theirs { 1 } else { 2 }].as_ref().and_then(|text| serde_json::from_str(text).ok()) {
                ids_of(&node, true, &mut ids);
            }
        }
        if ids.is_empty() {
            continue;
        }
        // What the deleting side still has, it changed on purpose.
        let mut live = BTreeSet::new();
        gone_in.keys().filter(|name| name.ends_with(".json") || is_index(name)).filter(|name| !values_file(name)).filter_map(|name| read(gone_in, name)).for_each(|node| ids_of(&node, false, &mut live));
        ids.retain(|id| !live.contains(id));

        if let Some(name) = merged.keys().find(|name| is_index(name)) {
            if let (Some(before), Some(b), Some(f)) = (read(&out, name).or_else(|| read(merged, name)), read(gone_in, name), read(from, name)) {
                let mut index = before.clone();
                keep_names(&mut index, [&f, &b]);
                devices_again(&mut index, &f, &mut ids, &live);
                pages_again(&mut index, &f, &pages);
                if index != before {
                    out.insert(name.clone(), written(&index));
                }
            }
        }
        // A side without rows has no file.
        let empty = || Node::Map(Vec::new());
        let [o, t, f] = [ours, theirs, from].map(|side| read(side, STRUCTURES).unwrap_or_else(empty));
        let before = read(&out, STRUCTURES).or_else(|| read(merged, STRUCTURES)).unwrap_or_else(empty);
        let mut next = keep_rows(before.clone(), &[&o, &t], read(base, STRUCTURES).as_ref());
        if let Some(Node::List(rows)) = field_mut(&mut next, "segments") {
            // A row the object names comes back with its description.
            for row in rows.iter_mut().filter(|row| ids.contains(&number(row, "id"))) {
                if let Some(was) = segments(&f).iter().find(|was| number(was, "id") == number(row, "id")) {
                    row.clone_from(was);
                }
            }
        }
        if next != before {
            out.insert(STRUCTURES.into(), written(&next));
        }
        records_again(&mut out, merged, from, conflicts, &ids);
    }
    out
}

/// Puts the records of `ids` that `from` has into the files of the values and of the data of devices, but not those that are
/// a conflict of their own.
fn records_again(out: &mut Files, merged: &Files, from: &Files, conflicts: &[Conflict], ids: &BTreeSet<u64>) {
    let kind = |name: &str| group_kind(name).filter(|kind| group_file(name) && (*kind == ROWS || BY_DEVICE.contains(kind)));
    let entries = |node: Option<Node>| if let Some(Node::Map(entries)) = node { entries } else { Vec::new() };
    let mut present: BTreeSet<(&str, String)> = conflicts.iter().filter_map(|c| Some((kind(&c.file)?, c.place.clone()))).collect();
    for name in merged.keys() {
        let Some(kind) = kind(name) else { continue };
        present.extend(entries(read(merged, name)).into_iter().map(|(key, _)| (kind, key)));
    }
    for name in from.keys() {
        let Some(kind) = kind(name) else { continue };
        let mut lost = entries(read(from, name));
        lost.retain(|(key, _)| parse_id_key(key).is_some_and(|id| ids.contains(&id)) && !present.contains(&(kind, key.clone())));
        if lost.is_empty() {
            continue;
        }
        let mut all = entries(read(out, name).or_else(|| read(merged, name)));
        all.extend(lost);
        all.sort_by_key(|(key, _)| parse_id_key(key));
        out.insert(name.clone(), written(&Node::Map(all)));
    }
}

/// Makes the names of the devices among `ids` that the merge kept for what refers to them alone ([`keep_names`]) names of
/// devices again, unless another device has the name now. The rows of the structure they name join `ids`.
fn devices_again(index: &mut Node, from: &Node, ids: &mut BTreeSet<u64>, live: &BTreeSet<u64>) {
    let own = |row: &Node| ["kind", "structure", "name", "verbatim"].map(|field| field_named(row, field).cloned());
    let taken: Vec<_> = names_of(index).iter().filter(|row| field_named(row, "removed").is_none()).map(own).collect();
    let Some(Node::List(rows)) = field_mut(index, "project").and_then(|project| field_mut(project, "names")) else { return };
    for was in names_of(from) {
        let id = number(was, "id");
        if !ids.contains(&id) {
            continue;
        }
        if field_named(was, "kind").is_some() {
            // A cable or harness is an object of its own, and stays deleted.
            ids.remove(&id);
            continue;
        }
        if let Some(Node::List(levels)) = field_named(was, "structure") {
            ids.extend(levels.iter().filter_map(|level| if let Node::Value(level) = level { level.as_u64() } else { None }).filter(|level| !live.contains(level)));
        }
        if let Some(Node::Map(fields)) = rows.iter_mut().find(|row| number(row, "id") == id).filter(|_| !taken.contains(&own(was))) {
            fields.retain(|(key, _)| key != "removed");
        }
    }
}

/// Puts `pages` back into the order of the pages, each behind the page it follows in `from`.
fn pages_again(index: &mut Node, from: &Node, pages: &[&str]) {
    let (Some(Node::List(order)), Some(Node::List(was))) = (field_mut(index, PAGES), field_named(from, PAGES)) else { return };
    for (at, page) in was.iter().enumerate() {
        if !order.contains(page) && matches!(page, Node::Value(Value::String(name)) if pages.contains(&name.as_str())) {
            let behind = was[..at].iter().rev().find_map(|before| order.iter().position(|page| page == before));
            order.insert(behind.map_or(0, |at| at + 1), page.clone());
        }
    }
}

/// The IDs of the objects in `node`, with `refs` also those it only names; not of a name a merge kept ([`keep_names`]).
fn ids_of(node: &Node, refs: bool, out: &mut BTreeSet<u64>) {
    match node {
        Node::Map(fields) => {
            if (refs || fields.len() > 1) && field_named(node, "removed").is_none() {
                out.extend(Some(number(node, "id")).filter(|id| *id != 0));
            }
            fields.iter().for_each(|(_, value)| ids_of(value, refs, out));
        }
        Node::List(list) => list.iter().for_each(|value| ids_of(value, refs, out)),
        Node::Value(_) => {}
    }
}

fn read(files: &Files, name: &str) -> Option<Node> {
    serde_json::from_slice(files.get(name)?).ok()
}

fn field_mut<'a>(node: &'a mut Node, name: &str) -> Option<&'a mut Node> {
    match node {
        Node::Map(fields) => fields.iter_mut().find(|(key, _)| key == name).map(|(_, value)| value),
        _ => None,
    }
}

/// The graphics file of the page file `name`.
fn drawing_of(name: &str) -> Option<String> {
    name.strip_suffix(".json").filter(|_| name.starts_with(&format!("{PAGES}/"))).map(|stem| format!("{stem}{}", graphics::EXT))
}

/// The file `name`, with the drawing of a page, that one side deleted and the other changed: as the side taken has it.
fn deleted(out: &mut Resolved, name: &str, sides: [&Files; 3], taken: &Choices) {
    let by = if sides[1].contains_key(name) { Side::Theirs } else { Side::Ours };
    let kept = if by == Side::Ours { Side::Theirs } else { Side::Ours };
    let keep = taken.get(&(name.to_string(), WHOLE_FILE.to_string())).is_none_or(|side| *side == kept);
    let from = sides[if kept == Side::Ours { 1 } else { 2 }];
    let drawing = drawing_of(name).filter(|drawing| sides.iter().any(|side| side.contains_key(drawing)));
    let files: Vec<String> = std::iter::once(name.to_string()).chain(drawing).collect();
    for file in files.clone() {
        let content = from.get(&file).filter(|_| keep).cloned();
        out.files.insert(file, content);
    }
    // The drawing too: it can be all that changed.
    let values = sides.map(|side| side.contains_key(name).then(|| files.iter().filter_map(|file| side.get(file)).map(|content| String::from_utf8_lossy(content).trim_end().to_string()).collect::<Vec<_>>().join("\n")));
    out.conflicts.push(Conflict { file: name.to_string(), place: WHOLE_FILE.into(), change: Change::Deleted(by), values, free: true });
}

fn conflict(file: &str, found: Found) -> Conflict {
    let free = found.values.is_some();
    let values = found.values.map_or([None, None, None], |values| values.map(|node| node.as_ref().map(shown)));
    Conflict { file: file.to_string(), place: found.place, change: found.change, values, free }
}

fn shown(node: &Node) -> String {
    match node {
        Node::Value(Value::String(text)) => text.clone(),
        node => String::from_utf8_lossy(&written(node)).trim_end().to_string(),
    }
}

#[cfg(test)]
mod tests;
