//! The macro a part brings from its maker (roadmap 4.5): [`Part::native_macro`] holds a window
//! macro, drawn when the part is placed on a page, whose panel layout representation is the 3D
//! macro of the part, the items that come with it in an enclosure.

use crate::macros::{Macro, MacroExt, MacroKind, PANEL_2D};
use crate::model::Project;
use crate::ops::Clip;
use crate::panel;
use crate::parts::{self, Part, PartRef, PartsDb};
use openecraft_i18n::{tr, tr_fmt};

/// Names a variant in the macro it has from its base, whose devices and items have the base.
fn name_variant(m: &mut Macro, part: &Part) {
    for clip in m.clips_mut() {
        if clip.devices.values().any(|d| d.parts.iter().any(|r| r.number == part.number)) {
            continue;
        }
        for d in clip.devices.values_mut() {
            for r in d.parts.iter_mut().filter(|r| r.number == part.variant_of) {
                r.number.clone_from(&part.number);
            }
        }
    }
    for panel in m.representations.iter_mut().filter_map(|r| r.panel.as_mut()) {
        if panel.items.iter().any(|i| i.part == part.number) {
            continue;
        }
        for i in panel.items.iter_mut().filter(|i| i.part == part.variant_of) {
            i.part.clone_from(&part.number);
        }
    }
}

/// The macro of a part, `None` for a part without one that can be read. A drawing none of whose
/// devices has the part gives it to its first one.
pub fn of_part(part: &Part) -> Option<Macro> {
    let mut m: Macro = serde::Deserialize::deserialize(&**part.native_macro.as_ref()?).ok()?;
    if !part.variant_of.is_empty() {
        name_variant(&mut m, part);
    }
    for clip in m.clips_mut() {
        let Some(first) = clip.symbols.iter().map(|s| &s.tag).find(|t| !t.is_empty()) else { continue };
        if !clip.devices.values().any(|d| d.parts.iter().any(|r| r.number == part.number)) {
            clip.devices.entry(first.clone()).or_default().parts.insert(0, PartRef { number: part.number.clone(), count: 1, ..Default::default() });
        }
        clip.parts.retain(|p| p.number != part.number);
        clip.parts.push(part.clone());
    }
    Some(m)
}

/// The macro drawn when part `number` is placed on a page, with what comes when the part is assigned.
pub fn schematic(prj: &Project, db: &PartsDb, number: &str) -> Option<Macro> {
    let mut m = of_part(&*parts::find_part(prj, Some(db), number)?).filter(|m| !m.clip.is_empty())?;
    m.clips_mut().filter(|c| !c.is_empty()).for_each(|c| with_required(prj, db, number, c));
    Some(m)
}

/// Gives a drawing of the macro of part `number` the record as the parts database has it, with its
/// bases and components, and the required accessories its device lacks.
fn with_required(prj: &Project, db: &PartsDb, number: &str, clip: &mut Clip) {
    let known = |n: &str| prj.parts.iter().any(|p| p.number == n);
    // A project of its own: `prj` takes the clip only when it is placed.
    let mut own = Project { parts: prj.parts.clone(), ..Default::default() };
    own.parts.extend(std::mem::take(&mut clip.parts).into_iter().filter(|p| p.number != number && !known(&p.number)));
    parts::ensure_in_project(&mut own, db, number);
    if parts::adds_required_accessories(prj) {
        for (tag, d) in std::mem::take(&mut clip.devices) {
            let has = d.parts.iter().any(|r| r.number == number);
            own.devices.insert(tag.clone(), d);
            if has {
                parts::add_required_accessories(&mut own, db, &tag, None);
            }
        }
        clip.devices = own.devices.iter().map(|(tag, d)| (tag.clone(), d.clone())).collect();
    }
    clip.parts = own.parts.into_iter().filter(|p| p.number == number || !known(&p.number)).collect();
}

/// Gives the part the macro `m`, `None` takes its own away.
pub fn set(part: &mut Part, m: Option<Macro>) -> Result<(), String> {
    let Some(mut m) = m else {
        part.native_macro = None;
        return Ok(());
    };
    if m.kind != MacroKind::Window {
        return Err(tr("A part takes a window macro, not a page macro").into());
    }
    let panel = m.representations.iter().find(|r| r.kind == PANEL_2D).and_then(|r| r.panel.as_ref());
    if panel.is_some_and(|p| !p.items.iter().any(|i| i.part == part.number)) {
        return Err(tr_fmt!("The 3D macro has no item of the part {}", part.number));
    }
    if m.clip.is_empty() && panel.is_none() {
        return Err(tr("The macro is empty").into());
    }
    if m.name.is_empty() {
        m.name.clone_from(&part.number);
    }
    // The part comes with the macro anyway, and the macros of others would grow with every copy.
    for clip in m.clips_mut() {
        clip.parts.retain(|p| p.number != part.number);
        clip.parts.iter_mut().for_each(|p| p.native_macro = None);
    }
    part.native_macro = Some(serde_json::to_value(&m).map_err(|e| e.to_string())?.into());
    Ok(())
}

/// Puts the further items of the 3D macro of its part around the item `id` just placed in the
/// enclosure `enc`, all of them as one group. Gives the ids of the new items.
pub fn place_panel_items(prj: &mut Project, enc: usize, id: u64) -> Vec<u64> {
    let item = prj.layout.enclosures.get(enc).and_then(|e| e.item(id));
    let part = item.and_then(|it| panel::part_by_number(prj, &it.part)).filter(|p| p.native_macro.is_some());
    let Some((m, parts)) = part.and_then(|p| of_part(&p)).and_then(|m| Some((m.panel(&Default::default())?, m.clip.parts))) else { return Vec::new() };
    let ids = panel::macros::insert_around(prj, enc, id, &m);
    // The macro has the parts of its items for a project that lacks them.
    for part in parts {
        let used = prj.layout.enclosures[enc].items.iter().any(|i| ids.contains(&i.id) && i.part == part.number);
        if used && !prj.parts.iter().any(|p| p.number == part.number) {
            crate::parts::add_part(prj, part);
        }
    }
    ids
}

/// Puts the devices `items` ([`panel::row::row`]) into the enclosure `enc`: one placed before moves there, another one
/// brings the further items of its 3D macro. Gives the ids of the devices and those of the further items.
pub fn place_devices(prj: &mut Project, enc: usize, items: Vec<panel::PanelItem>) -> (Vec<u64>, Vec<u64>) {
    let (mut ids, mut around) = (Vec::new(), Vec::new());
    for mut it in items {
        let old = prj.layout.find_device(&it.tag).map(|(e, i)| (e, i.clone()));
        let id = prj.new_id();
        it.id = id;
        ids.push(id);
        prj.layout.enclosures[enc].items.push(it);
        match old {
            Some((oe, was)) => panel::row::take_place(prj, enc, id, oe, was),
            None => around.extend(place_panel_items(prj, enc, id)),
        }
    }
    (ids, around)
}

/// Puts the accessories, rails, cable ducts or busbars `items` ([`panel::placing::placed`]) into the enclosure `enc`, an
/// accessory with the further items of its 3D macro. Gives the ids of the items and those of the further ones.
pub fn place_items(prj: &mut Project, enc: usize, items: Vec<panel::PanelItem>) -> (Vec<u64>, Vec<u64>) {
    let (mut ids, mut around) = (Vec::new(), Vec::new());
    for mut it in items {
        it.id = prj.new_id();
        let accessory = it.kind == panel::ItemKind::Accessory;
        if accessory {
            // A frame that joins two enclosures goes into the nearest opening made for it.
            panel::fit::into_opening(prj, enc, &mut it);
        }
        let id = panel::fit::add_panel(prj, enc, it);
        ids.push(id);
        if accessory {
            around.extend(place_panel_items(prj, enc, id));
        }
    }
    (ids, around)
}

#[cfg(test)]
mod tests;
