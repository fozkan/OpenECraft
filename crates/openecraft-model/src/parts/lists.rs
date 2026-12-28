//! The accessories of a part and the shared accessory lists of the project (roadmap F13.4): what a
//! part offers and requires, and the edits of both. A list is a record among the project parts
//! ([`AccessoryList`]) the parts refer to by its key, so an edit of it reaches all of them.

use super::{accessory, add_to_device, attached_to, ensure_in_project, find_part, main_row, stored_part, AccessoryList, Component, Part, PartRef, PartRole, PartsDb};
use crate::model::Project;
use openecraft_i18n::{tr, tr_fmt};

/// Whether `acc` fits the part `main`, also through one of its accessory lists.
pub fn accessory_fits(prj: &Project, db: Option<&PartsDb>, acc: &Part, main: &Part) -> bool {
    accessory::fits_with(acc, main, &|n| stored_part(prj, db, n))
}

/// Whether a part placed as a device or selected for one brings its required accessories: unless the
/// setting [`crate::settings::SKIP_REQUIRED_ACCESSORIES`] is on.
pub fn adds_required_accessories(prj: &Project) -> bool {
    !crate::settings::get_bool(prj, crate::settings::SKIP_REQUIRED_ACCESSORIES)
}

/// Refuses an accessory list where a part is assigned: its accessories are added to a part instead.
pub fn refuse_list(part: &Part) -> Result<(), String> {
    match part.is_accessory_list() {
        true => Err(tr_fmt!("{} is an accessory list: add its accessories to a part of the device", part.description)),
        false => Ok(()),
    }
}

/// A required accessory a part of a device lacks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingAccessory {
    /// The row of the part.
    pub of: u64,
    /// The accessory, or the list one has to be chosen from (`choose`).
    pub number: String,
    pub count: u32,
    pub choose: bool,
}

/// The required accessories the parts of a device lack (roadmap 2.22), in the order of the rows. One is
/// present when an accessory row of it accompanies the part. Of a list inserted complete each accessory is
/// required, of a list to choose from any one. The counts are for all units of the part's row.
pub fn missing_required_accessories(prj: &Project, db: Option<&PartsDb>, tag: &str) -> Vec<MissingAccessory> {
    let Some(device) = prj.devices.get(tag) else { return Vec::new() };
    let mut out: Vec<MissingAccessory> = Vec::new();
    for r in device.parts.iter().filter(|r| r.role != PartRole::Accessory && !r.total) {
        let Some(part) = find_part(prj, db, &r.number).filter(|p| accessory::can_hold(p)) else { continue };
        let has = |number: &str| device.parts.iter().any(|a| a.role == PartRole::Accessory && a.number == number && a.accessory_of == r.id);
        for number in &part.required_accessories {
            let list = stored_part(prj, db, number).filter(|l| l.is_accessory_list());
            let lacks: Vec<(String, u32, bool)> = match list {
                Some(l) if l.accessory_list == AccessoryList::Complete => accessory::list_positions(l).filter(|(n, _)| !has(n)).map(|(n, count)| (n.to_string(), count, false)).collect(),
                Some(l) if l.components.is_empty() || accessory::list_positions(l).any(|(n, _)| has(n)) => Vec::new(),
                Some(_) => vec![(number.clone(), 1, true)],
                None if has(number) => Vec::new(),
                // A list whose record is not at hand is no part to add.
                None => vec![(number.clone(), 1, number.starts_with(accessory::LIST_KEY))],
            };
            for (number, count, choose) in lacks {
                if !out.iter().any(|m| m.of == r.id && m.number == number) {
                    out.push(MissingAccessory { of: r.id, number, count: count.saturating_mul(r.pieces().max(1)), choose });
                }
            }
        }
    }
    out
}

/// Adds the required accessories the device lacks as accessory rows of their part, only those of the row
/// `holder` when given; gives the numbers added. One to choose from a list is left to the user.
pub fn add_required_accessories(prj: &mut Project, db: &PartsDb, tag: &str, holder: Option<u64>) -> Vec<String> {
    prj.settle_part_refs();
    let missing: Vec<MissingAccessory> = missing_required_accessories(prj, Some(db), tag).into_iter().filter(|m| !m.choose && holder.is_none_or(|h| h == m.of)).collect();
    for m in &missing {
        push_accessory(prj, db, tag, m.of, &m.number, m.count);
    }
    missing.into_iter().map(|m| m.number).collect()
}

fn push_accessory(prj: &mut Project, db: &PartsDb, tag: &str, of: u64, number: &str, count: u32) {
    ensure_in_project(prj, db, number);
    let row = PartRef { number: number.into(), count, id: prj.new_id(), role: PartRole::Accessory, accessory_of: of, ..Default::default() };
    prj.devices.entry(tag.to_string()).or_default().parts.push(row);
}

/// Assigns `count` units of the part `number` to device `tag`, as the device selection does: a part the
/// device did not have brings its required accessories, unless the project turned that off.
pub fn assign_part(prj: &mut Project, db: &PartsDb, tag: &str, number: &str, count: u32) -> Result<(), String> {
    if let Some(part) = find_part(prj, Some(db), number) {
        refuse_list(&part)?;
    }
    let had = main_row(prj, tag, number).is_some();
    add_to_device(prj, db, tag, number, count);
    if !had {
        bring_required(prj, db, tag, number);
    }
    Ok(())
}

/// Adds the accessories the part `number` just assigned to device `tag` requires, unless the project turned
/// that off.
pub(super) fn bring_required(prj: &mut Project, db: &PartsDb, tag: &str, number: &str) {
    if !adds_required_accessories(prj) {
        return;
    }
    // A new row gets its id and role first.
    prj.settle_part_refs();
    if let Some(row) = main_row(prj, tag, number) {
        add_required_accessories(prj, db, tag, Some(row));
    }
}

/// The numbers the part `number` needs to bring its accessories that neither the project, the database nor the
/// catalog has: its required accessories, its accessory lists and the accessories in them.
pub fn unknown_accessories(prj: &Project, db: &PartsDb, number: &str) -> Vec<String> {
    let Some(part) = find_part(prj, Some(db), number) else { return Vec::new() };
    let mut out: Vec<String> = Vec::new();
    for n in part.required_accessories.iter().chain(part.accessories.iter().filter(|n| n.starts_with(accessory::LIST_KEY))) {
        match stored_part(prj, Some(db), n) {
            None => out.push(n.clone()),
            Some(l) if l.is_accessory_list() => out.extend(accessory::list_positions(l).filter(|(n, _)| stored_part(prj, Some(db), n).is_none()).map(|(n, _)| n.to_string())),
            Some(_) => {}
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The accessories of `part` that can be chosen with it, before it is on a device: its accessory lists,
/// each followed by the accessories in it, and its other accessories.
pub fn accessories_offered(prj: &Project, db: Option<&PartsDb>, part: &Part) -> Vec<Part> {
    // Of the database only the parts that fit are read.
    let fitting = db.into_iter().flat_map(|d| d.summaries().iter().filter(|s| accessory::fits(s, part)).map(|s| d.whole(s)));
    let pool: Vec<&Part> = prj.parts.iter().chain(fitting).chain(super::catalog()).collect();
    let mut out: Vec<Part> = Vec::new();
    for acc in accessory::accessories_of(pool, part) {
        let members = accessory::list_positions(acc).filter(|_| acc.is_accessory_list()).filter_map(|(n, _)| stored_part(prj, db, n)).filter(|m| !m.is_accessory_list());
        for p in std::iter::once(acc).chain(members) {
            if !out.iter().any(|o| o.number == p.number) {
                out.push(p.clone());
            }
        }
    }
    out
}

/// Accessories of a device's parts that can still be added: from the database, the project parts and the
/// built-in catalog, each with the part it fits, in the order of the device's parts. A list whose
/// accessories are all on the device is left out.
pub fn accessory_choices(prj: &Project, db: Option<&PartsDb>, tag: &str) -> Vec<(Part, String)> {
    let mains = super::device_parts(prj, db, tag);
    let present = |number: &str| mains.iter().any(|m| m.number == number);
    let mut out: Vec<(Part, String)> = Vec::new();
    for main in &mains {
        for acc in accessories_offered(prj, db, main) {
            let there = if acc.is_accessory_list() { accessory::list_positions(&acc).all(|(n, _)| present(n)) } else { present(&acc.number) };
            if !there && !out.iter().any(|(p, _)| p.number == acc.number) {
                out.push((acc, main.number.clone()));
            }
        }
    }
    out
}

/// Adds the accessories of the list `list` the device lacks, `count` times their quantities, to the part
/// that refers to the list. Returns that part.
pub(super) fn add_list(prj: &mut Project, db: &PartsDb, tag: &str, list: &Part, count: u32) -> Result<String, String> {
    let main = attached_to(prj, Some(db), tag, &list.number).map(|m| m.number.clone()).ok_or_else(|| tr_fmt!("{} fits none of the parts of {}", list.description, tag))?;
    if list.components.is_empty() {
        return Err(tr_fmt!("The accessory list {} is empty", list.description));
    }
    prj.settle_part_refs();
    let of = main_row(prj, tag, &main).ok_or_else(|| tr_fmt!("{} fits none of the parts of {}", list.description, tag))?;
    ensure_in_project(prj, db, &list.number);
    for (number, quantity) in accessory::list_positions(list) {
        let there = prj.devices[tag].parts.iter().any(|r| r.number == number && r.accessory_of == of);
        if !there {
            push_accessory(prj, db, tag, of, number, quantity.saturating_mul(count.max(1)));
        }
    }
    Ok(main)
}

// ---------------------------------------------------------------------- edits of the part data

/// What an edit of an accessory list changes; none keeps what it has.
#[derive(Clone, Debug, Default)]
pub struct ListEdit {
    pub name: Option<String>,
    pub parts: Option<Vec<Component>>,
    pub complete: Option<bool>,
}

/// A key for a new accessory list, never given twice.
pub fn new_list_key() -> String {
    format!("{}{}", accessory::LIST_KEY, crate::uuid::v7().replace('-', "").to_uppercase())
}

/// Changes the accessory list `key` of the project, or makes a new one without a key; gives the key. A
/// name another list has, and an entry that is no accessory, are refused.
pub fn set_accessory_list(prj: &mut Project, db: &PartsDb, key: Option<&str>, edit: ListEdit) -> Result<String, String> {
    if let Some(key) = key {
        if !prj.parts.iter().any(|p| p.number == key && p.is_accessory_list()) {
            return Err(tr_fmt!("No accessory list {}", key));
        }
    }
    let name = edit.name.as_deref().map(str::trim);
    if name.map_or(key.is_none(), str::is_empty) {
        return Err(tr("An accessory list needs a name").into());
    }
    if let Some(name) = name {
        if prj.parts.iter().any(|p| p.is_accessory_list() && Some(p.number.as_str()) != key && p.description.trim().to_lowercase() == name.to_lowercase()) {
            return Err(tr_fmt!("Another accessory list has the name {}", name));
        }
    }
    let mut positions: Vec<Component> = Vec::new();
    for c in edit.parts.iter().flatten() {
        match find_part(prj, Some(db), &c.number) {
            None => return Err(tr_fmt!("Unknown part: {}", c.number)),
            Some(p) if !p.accessory => return Err(tr_fmt!("{} is no accessory: an accessory list holds accessories only", c.number)),
            Some(_) => {}
        }
        // The same accessory given twice counts twice.
        match positions.iter_mut().find(|p| p.number == c.number) {
            Some(p) => p.quantity += c.quantity,
            None => positions.push(c.clone()),
        }
    }
    for c in &positions {
        ensure_in_project(prj, db, &c.number);
    }
    let key = match key {
        Some(key) => key.to_string(),
        None => {
            let key = new_list_key();
            prj.parts.push(accessory::new_list(key.clone(), ""));
            key
        }
    };
    let list = prj.parts.iter_mut().find(|p| p.number == key).expect("there or made");
    if let Some(name) = name {
        list.description = name.to_string();
    }
    if edit.parts.is_some() {
        list.components = positions;
    }
    if let Some(complete) = edit.complete {
        list.accessory_list = if complete { AccessoryList::Complete } else { AccessoryList::Choice };
    }
    Ok(key)
}

/// Gives the project part `number` the accessory or accessory list `acc`, or changes whether it is required
/// (none keeps it, a new one is optional). An accessory and a list cannot hold accessories.
pub fn set_part_accessory(prj: &mut Project, db: &PartsDb, number: &str, acc: &str, required: Option<bool>) -> Result<(), String> {
    let part = super::project_part(prj, number).ok_or_else(|| tr_fmt!("Unknown part: {}", number))?;
    if !accessory::can_hold(&part) {
        return Err(tr_fmt!("{} is an accessory or an accessory list: it cannot have accessories", number));
    }
    if number == acc || find_part(prj, Some(db), acc).is_none() {
        return Err(tr_fmt!("Unknown part: {}", acc));
    }
    // A variant that takes the lists from its base gets its own.
    let (mut accessories, mut needed) = (part.accessories.clone(), part.required_accessories.clone());
    ensure_in_project(prj, db, acc);
    if !accessories.iter().any(|a| a == acc) {
        accessories.push(acc.to_string());
    }
    if let Some(required) = required {
        needed.retain(|a| a != acc);
        if required {
            needed.push(acc.to_string());
        }
    }
    let part = prj.parts.iter_mut().find(|p| p.number == number).expect("found above");
    (part.accessories, part.required_accessories) = (accessories, needed);
    Ok(())
}

/// Takes the accessory or accessory list `acc` from the project part `number`; the rows of devices stay.
pub fn remove_part_accessory(prj: &mut Project, number: &str, acc: &str) -> Result<(), String> {
    let part = prj.parts.iter_mut().find(|p| p.number == number).ok_or_else(|| tr_fmt!("Unknown part: {}", number))?;
    let before = part.accessories.len();
    part.accessories.retain(|a| a != acc);
    part.required_accessories.retain(|a| a != acc);
    if part.accessories.len() == before {
        return Err(tr_fmt!("{} has no accessory {}", number, acc));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
