//! What a git merge of two branches does before it is made (roadmap 3.31, decision D-R1): the
//! files of the common base and of both sides are merged as [`super::merge_files`] does, and all
//! that both sides touched is listed. The conflicts are those of the merge itself, not of rules
//! of their own, so the list holds every one the merge driver reports.
//!
//! Whether a tag of a [`Kind::Tag`] was given automatically or typed is not told: the marks are
//! operations of the history (`TypedOp::Allocate`), not in the files compared here. An object is
//! compared within one file: a symbol moved on one side whose property values changed on the
//! other is not listed.

use super::super::canonical::Node;
use super::{check_versions, client_clash, format_of, merge_files_recorded, Change};
use crate::model::names::{Kind as Named, ObjectName, Texts};
use crate::model::structure::Structures;
use crate::model::FileFormat;
use crate::storage::{Files, Index, INDEX_EXT};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const STRUCTURES: &str = "data/structures.json";

/// Something both sides of a merge touched.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub file: String,
    /// The place in the file as the merge driver names it (`symbols[2].pos`, `modify/delete`).
    pub place: String,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// Both sides edited one property or object, or one edited what the other deleted.
    Change(Change),
    /// The merge brings different objects of the two sides under one tag, also when it keeps only
    /// one of their names. The same id on both sides: two devices that both sides made with it.
    Tag { kind: Named, tag: String, ours: Vec<u64>, theirs: Vec<u64> },
    /// Two working copies took one client number, by the ids of their computers ([`client_clash`]).
    Client { number: u16, ours: String, theirs: String },
    /// The sides are in different file formats: the merged project takes the newer one.
    Format { ours: FileFormat, theirs: FileFormat },
}

/// What both sides did since `base`, in the order of the files; then the versions and the tags.
/// The files are those of a split project or of a project folder, by their path in it.
pub fn analyse(base: &Files, ours: &Files, theirs: &Files) -> Vec<Finding> {
    let (merged, found) = merge_files_recorded(base, ours, theirs);
    let mut findings: Vec<Finding> = found.into_iter().map(|(file, found)| Finding { file, place: found.place, kind: Kind::Change(found.change) }).collect();
    clients(base, ours, theirs, &mut findings);
    if let Some(index) = merged.keys().find(|name| is_index(name)) {
        versions(index, ours, theirs, &mut findings);
        tags(index, base, ours, theirs, &merged, &mut findings);
    }
    findings
}

pub(crate) fn is_index(name: &str) -> bool {
    name == "project.json" || name.strip_suffix(INDEX_EXT).is_some_and(|stem| stem.ends_with('.') && !stem.contains('/'))
}

/// The client files the driver refuses: those both sides changed. Their conflicts are the clash.
fn clients(base: &Files, ours: &Files, theirs: &Files, findings: &mut Vec<Finding>) {
    for (file, o) in ours {
        let Some(t) = theirs.get(file).filter(|t| base.get(file).is_none_or(|b| b != o && b != *t)) else { continue };
        let Some((number, ours, theirs)) = client_clash(file, o, t) else { continue };
        let kind = Kind::Client { number, ours, theirs };
        let mut listed = false;
        for finding in findings.iter_mut().filter(|f| f.file == *file) {
            finding.kind = kind.clone();
            listed = true;
        }
        if !listed {
            findings.push(Finding { file: file.clone(), place: "/".into(), kind });
        }
    }
}

/// The versions of the index `file` on both sides: git runs the driver only on an index both
/// sides changed, so a side upgraded alone would merge without a word.
fn versions(file: &str, ours: &Files, theirs: &Files, findings: &mut Vec<Finding>) {
    let sides = [ours, theirs].map(|side| side.get(file).and_then(|bytes| serde_json::from_slice::<Node>(bytes).ok()));
    if !findings.iter().any(|f| f.file == file && matches!(f.kind, Kind::Change(Change::Refused(_)))) {
        if let Some(message) = sides.iter().flatten().find_map(|side| check_versions(side).err()) {
            findings.push(Finding { file: file.into(), place: "/".into(), kind: Kind::Change(Change::Refused(message)) });
        }
    }
    if let [Some(ours), Some(theirs)] = sides.map(|side| side.as_ref().and_then(format_of)) {
        if ours != theirs {
            findings.push(Finding { file: file.into(), place: "project.format".into(), kind: Kind::Format { ours, theirs } });
        }
    }
}

pub(crate) type Tags = BTreeMap<(Named, u64), String>;

/// The tags of devices, cables and harnesses by id, as the index names them. None of a project
/// written before the index held them. `removed`: also the names only one side of an earlier merge had, or the
/// merge of these sides keeps for what refers to them ([`ObjectName::removed`]).
pub(crate) fn tags_of(index: &str, files: &Files, removed: bool) -> Tags {
    let names = files.get(index).and_then(|bytes| serde_json::from_slice::<Index>(bytes).ok()).map(|index| index.project).and_then(|fields| serde_json::from_str::<Vec<ObjectName>>(fields.get("names")?.get()).ok()).unwrap_or_default();
    let structures: Structures = files.get(STRUCTURES).and_then(|bytes| serde_json::from_slice(bytes).ok()).unwrap_or_default();
    let texts = Texts::of(&structures);
    names.into_iter().filter(|name| removed || !name.removed).map(|name| ((name.kind, name.id), name.tag(&texts))).collect()
}

fn by_tag(tags: &Tags) -> BTreeMap<(Named, &str), Vec<u64>> {
    let mut out: BTreeMap<(Named, &str), Vec<u64>> = BTreeMap::new();
    for ((kind, id), tag) in tags {
        out.entry((*kind, tag)).or_default().push(*id);
    }
    out
}

fn tags(index: &str, base: &Files, ours: &Files, theirs: &Files, merged: &Files, findings: &mut Vec<Finding>) {
    let [b, o, t, m] = [base, ours, theirs, merged].map(|side| tags_of(index, side, false));
    let [b_ids, o_ids, t_ids, m_ids] = [&b, &o, &t, &m].map(by_tag);
    let ids_of = |key| [&b_ids, &o_ids, &t_ids, &m_ids].map(|side| side.get(&key).map(Vec::as_slice).unwrap_or_default());
    // The tags that are not on the same objects everywhere.
    let keys: BTreeSet<(Named, &str)> = o_ids.keys().chain(m_ids.keys()).copied().filter(|key| ids_of(*key).windows(2).any(|sides| sides[0] != sides[1])).collect();
    if keys.is_empty() {
        return;
    }
    let wanted: BTreeSet<&str> = keys.iter().map(|(_, tag)| *tag).collect();
    let on = [base, ours, theirs].map(|side| placed(side, &tags_of(index, side, true), &wanted));
    let has = |side: &Tags, kind: Named, id: u64, tag: &str| side.get(&(kind, id)).is_some_and(|other| other == tag);
    for (kind, tag) in keys {
        let [in_base, in_ours, in_theirs, ids] = ids_of((kind, tag));
        let [on_base, on_ours, on_theirs] = on.each_ref().map(|side| side.get(tag).map(Vec::as_slice).unwrap_or_default());
        // A symbol that is the same on both sides: one device, taken over before or given an id by both.
        if on_ours.iter().any(|symbol| on_theirs.contains(symbol)) {
            continue;
        }
        let (from_ours, from_theirs): (Vec<u64>, Vec<u64>) = match ids[..] {
            // Several objects that no side alone has under the tag. A level that ours renamed gives
            // it to an object that theirs added under the old one.
            [_, _, ..] if ![&o, &t].iter().any(|side| ids.iter().all(|id| has(side, kind, *id, tag))) => {
                ids.iter().partition(|id| has(&o, kind, **id, tag) || (!has(&t, kind, **id, tag) && o.contains_key(&(kind, **id))))
            }
            // Made by both under one id. Not placed on both sides, nothing tells two devices from one.
            [id] if in_ours == [id] && in_theirs == [id] && !b.contains_key(&(kind, id)) && !on_ours.is_empty() && !on_theirs.is_empty() => (vec![id], vec![id]),
            // Different objects on the sides, and the merge drops one of them: what the other side
            // placed of it joins the object that stays. A side that only kept the tag brings nothing.
            _ => {
                let gave = |ids: &[u64], symbols: &[Placed]| ids.iter().any(|id| !in_base.contains(id)) || symbols.iter().any(|s| !on_base.iter().any(|was| was.0 == s.0 && was.1["id"] == s.1["id"]));
                let only = |side: &[u64], other: &[u64]| side.iter().copied().filter(|id| !other.contains(id)).collect::<Vec<u64>>();
                let sides = (only(in_ours, in_theirs), only(in_theirs, in_ours));
                if sides.0.is_empty() || sides.1.is_empty() || !gave(in_ours, on_ours) || !gave(in_theirs, on_theirs) {
                    continue;
                }
                sides
            }
        };
        let place = format!("project.names[{}]", from_theirs.first().or(from_ours.first()).copied().unwrap_or_default());
        findings.push(Finding { file: index.into(), place, kind: Kind::Tag { kind, tag: tag.into(), ours: from_ours, theirs: from_theirs } });
    }
}

/// A symbol or cable line: its page file and what that holds of it.
type Placed = (String, Value);

/// The symbols and cable lines with one of the tags `wanted`, by tag. A page names a device or cable by its id
/// (`names`), since format 2026.12.22, or by its tag: here each has its tag.
fn placed(files: &Files, names: &Tags, wanted: &BTreeSet<&str>) -> BTreeMap<String, Vec<Placed>> {
    let mut out: BTreeMap<String, Vec<Placed>> = BTreeMap::new();
    for (name, bytes) in files.iter().filter(|(name, _)| name.starts_with("pages/")) {
        let page: Value = serde_json::from_slice(bytes).unwrap_or_default();
        for (list, field, kind) in [("symbols", "tag", Named::Device), ("cable_defs", "cable", Named::Cable)] {
            for item in page[list].as_array().into_iter().flatten() {
                let by_id = || names.get(&(kind, item[field]["id"].as_u64()?)).map(String::as_str);
                if let Some(tag) = item[field].as_str().or_else(by_id).filter(|tag| wanted.contains(tag)) {
                    let mut item = item.clone();
                    item[field] = tag.into();
                    out.entry(tag.into()).or_default().push((name.clone(), item));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
