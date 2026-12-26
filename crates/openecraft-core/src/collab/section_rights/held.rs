//! Working sections handed to branches, the subprojects of roadmap 2.39: a branch made of a section may change the objects
//! the section held then and the new ones its filter selects ([`crate::model::subproject::Subprojects::limit`]), and the
//! project keeps those objects as they are until the branch is merged or the section released
//! ([`crate::model::subproject::Subprojects::held`]). [`refused`] is the guard of both at the commit points, beside
//! [`crate::model::protection::refused`].

use super::{judged, Held, Judge, Limit, ReadOnly, Scope};
use crate::error_kind::{coded, ErrorKind};
use crate::model::Project;
use crate::properties::keep_device_symbols;
use crate::structure::page_full_name;
use crate::working_sections::{all, find, members, Members};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeSet;

pub use crate::model::subproject::{HeldSection, BRANCH_UPDATE};
use crate::model::subproject::Subprojects;

/// The command that gives a section back without a merge.
pub const RELEASE: &str = "release_working_section";
/// The commands that change what is held.
const COMMANDS: [&str; 5] = ["branch_create", "branch_merge", "branch_discard", RELEASE, BRANCH_UPDATE];

/// What the branch `branch` holds when it is limited to the section named `section` of `prj` now. Refused when another
/// branch or a subproject taken out as a file has an object of it.
pub fn take(prj: &Project, branch: &str, section: &str) -> Result<HeldSection, String> {
    let def = find(prj, section)?;
    let found = selected(prj, &def.name, &BTreeSet::new())?;
    let objects = ids_of(prj, &found);
    if objects.is_empty() {
        return Err(tr_fmt!("The working section {} holds nothing", section));
    }
    for h in prj.held_sections() {
        if let Some(id) = h.objects.iter().find(|id| objects.contains(id)) {
            return Err(tr_fmt!("{} is in the working section {} too, which the branch {} holds", name_of(prj, *id), h.section, h.branch));
        }
    }
    if let Some(c) = prj.subprojects.children.iter().find(|c| c.out && c.pages.iter().any(|p| found.pages.contains(p))) {
        return Err(tr_fmt!("Pages of subproject {} cannot be taken out again", c.name));
    }
    Ok(HeldSection { branch: branch.into(), section: section.into(), project: prj.info.id.clone(), objects, outside: BTreeSet::new() })
}

/// The ids of the pages, devices and cables of `held` in `prj`.
fn ids_of(prj: &Project, held: &Held) -> BTreeSet<u64> {
    let mut ids = held.pages.clone();
    ids.extend(held.devices.iter().filter_map(|tag| prj.device_id(tag)));
    ids.extend(prj.cables.iter().filter(|c| held.cables.contains(&c.tag)).map(|c| c.id));
    ids
}

/// The limit of a branch limited to `limit`, whose changes from `start` to `head` go on from `main`: what the branch made
/// is fixed too, whatever the section is in `main`, and what the section selects of `main` beside is not the branch's (the
/// project does not hold it).
pub fn carry(limit: &HeldSection, start: &Project, head: &Project, main: &Project) -> Result<HeldSection, String> {
    let [_, own] = states(limit, start, head)?;
    let mut objects = limit.objects.clone();
    objects.extend(ids_of(head, &own));
    let mut inside = Held::default();
    inside.add(main, Members::Pages(fixed(main, &objects).pages));
    let inside = ids_of(main, &inside);
    let outside = ids_of(main, &selected(main, &limit.section, &BTreeSet::new())?).into_iter().filter(|id| !objects.contains(id) && !inside.contains(id)).collect();
    Ok(HeldSection { branch: limit.branch.clone(), section: limit.section.clone(), project: main.info.id.clone(), objects, outside })
}

/// Holds `held` in its project; what a copy of another project brought goes.
pub fn hold(subprojects: &mut Subprojects, held: HeldSection) {
    subprojects.held.retain(|h| h.project == held.project);
    subprojects.held.push(held);
}

/// Gives back what the branch `branch` holds.
pub fn release(subprojects: &mut Subprojects, branch: &str) {
    subprojects.held.retain(|h| h.branch != branch);
}

fn name_of(prj: &Project, id: u64) -> String {
    let page = prj.pages.iter().find(|p| p.id == id).map(page_full_name);
    page.or_else(|| prj.names.tag_of(id).map(String::from)).or_else(|| prj.cables.iter().find(|c| c.id == id).map(|c| c.tag.clone())).unwrap_or_else(|| id.to_string())
}

/// Why the step from `before` to `after`, made by `command`, is refused: on a branch limited to a working section it changes
/// something outside, in the project something a branch holds; `None` when it may be committed.
// shortcut: both states of the project are walked for every step while a section is held; judge the pages the step names
// when that is felt on large projects.
pub fn refused(before: &Project, after: &Project, command: &str) -> Option<String> {
    let (was, now) = (&before.subprojects, &after.subprojects);
    if (&was.held, &was.limit, was.start) != (&now.held, &now.limit, now.start) && !COMMANDS.contains(&command) {
        return Some(coded(ErrorKind::Locked, tr("Only making, merging, discarding and releasing a branch changes which working sections are held").to_string()));
    }
    // An update brings what the project changed anywhere: `Branch::update` judged what stays the branch's.
    let limited = before.branch_limit().filter(|_| command != BRANCH_UPDATE).map_or(Ok(()), |limit| admit(limit, before, after));
    limited.and_then(|()| keep(before, after)).err().map(|e| coded(ErrorKind::Locked, e))
}

/// Judges the change of a branch limited to `limit` from `before` to `after`: every object it touches has to be one that the
/// section held when the branch was made, or a new one that the section selects.
pub fn admit(limit: &HeldSection, before: &Project, after: &Project) -> Result<(), String> {
    judged(before, after, |was, now| on_branch(limit, was, now)).map(|_| ())
}

/// The judge of a branch limited to `limit`.
fn on_branch<'a>(limit: &HeldSection, was: &'a Project, now: &'a Project) -> Result<Judge<'a>, String> {
    let of = || states(limit, was, now).map(|held| Some(Limit { scope: Scope::Branch, sections: vec![limit.section.clone()], held }));
    Ok(Judge::of(was, now, of()?, of()?, false))
}

/// The project keeps the objects of the sections still held in `after`.
fn keep(before: &Project, after: &Project) -> Result<(), String> {
    let held: Vec<&HeldSection> = before.held_sections().filter(|h| after.subprojects.held.contains(h)).collect();
    if held.is_empty() {
        return Ok(());
    }
    judged(before, after, |was, now| Ok(in_project(&held, was, now))).map(|_| ())
}

/// The judge of the project while the sections `held` are held.
fn in_project<'a>(held: &[&HeldSection], was: &'a Project, now: &'a Project) -> Judge<'a> {
    let objects: BTreeSet<u64> = held.iter().flat_map(|h| &h.objects).copied().collect();
    let sections: Vec<String> = held.iter().map(|h| format!("{} ({})", h.section, h.branch)).collect();
    let of = || Some(Limit { scope: Scope::Held, sections: sections.clone(), held: [fixed(was, &objects), fixed(now, &objects)] });
    Judge::of(was, now, of(), of(), true)
}

/// What of `prj` may not be edited, as [`refused`] judges a step: on a branch limited to a working section what is outside,
/// in the project what branches hold, each with the section and the branch it is held for.
pub fn read_only(prj: &Project) -> ReadOnly {
    let mut out = ReadOnly::default();
    if let Some(limit) = prj.branch_limit() {
        out.add(on_branch(limit, prj, prj));
    }
    prj.held_sections().for_each(|h| out.add(Ok(in_project(&[h], prj, prj))));
    out
}

/// What the section named `section` selects of `prj` now, without the report pages, which follow the whole project. A
/// section of pages holds the pages `fixed` too, with the devices and cables on them, whatever its filter tells of them now;
/// one the project deleted holds them alone.
fn selected(prj: &Project, section: &str, fixed: &BTreeSet<u64>) -> Result<Held, String> {
    let _kept = keep_device_symbols(prj);
    let mut held = Held::default();
    let def = all(prj).find(|d| d.name.trim() == section.trim());
    let mut found = def.map_or(Ok(Members::Pages(BTreeSet::new())), |def| members(prj, def))?;
    if let Members::Pages(ids) = &mut found {
        ids.extend(fixed);
    }
    held.add(prj, found);
    prj.pages.iter().filter(|p| p.report.is_some()).for_each(|p| _ = held.pages.remove(&p.id));
    Ok(held)
}

/// The objects of `prj` with the ids `objects`.
fn fixed(prj: &Project, objects: &BTreeSet<u64>) -> Held {
    Held {
        pages: prj.pages.iter().map(|p| p.id).filter(|id| objects.contains(id)).collect(),
        devices: prj.names.iter().filter(|(_, id)| objects.contains(id)).map(|(tag, _)| tag.clone()).collect(),
        cables: prj.cables.iter().filter(|c| objects.contains(&c.id)).map(|c| c.tag.clone()).collect(),
    }
}

/// What a branch limited to `limit` may change of the states `was` and `now`: the objects fixed when it was made and those
/// the section selects, but none that was there before outside of it.
fn states(limit: &HeldSection, was: &Project, now: &Project) -> Result<[Held; 2], String> {
    let with = |prj: &Project| -> Result<Held, String> {
        let mut held = fixed(prj, &limit.objects);
        let found = selected(prj, &limit.section, &held.pages)?;
        held.pages.extend(found.pages);
        held.devices.extend(found.devices);
        held.cables.extend(found.cables);
        let outside = fixed(prj, &limit.outside);
        held.pages.retain(|id| !outside.pages.contains(id));
        held.devices.retain(|tag| !outside.devices.contains(tag));
        held.cables.retain(|tag| !outside.cables.contains(tag));
        Ok(held)
    };
    let (before, mut after) = (with(was)?, with(now)?);
    let pages: BTreeSet<u64> = was.pages.iter().map(|p| p.id).collect();
    after.pages.retain(|id| before.pages.contains(id) || !pages.contains(id));
    // A device and a cable are their ids, whatever tag they have now.
    let (tags, cables) = (was.device_tags(), was.cables.iter().map(|c| (c.id, c.tag.as_str())).collect::<Vec<_>>());
    after.devices.retain(|tag| match now.device_id(tag).and_then(|id| was.names.tag_of(id)) {
        Some(had) => before.devices.contains(had),
        None => before.devices.contains(tag) || !tags.contains(tag.as_str()),
    });
    after.cables.retain(|tag| {
        let id = now.cables.iter().find(|c| c.tag == *tag).map(|c| c.id);
        let had = cables.iter().find(|(c, _)| Some(*c) == id).map_or(tag.as_str(), |(_, had)| had);
        before.cables.contains(had) || !cables.iter().any(|(_, t)| *t == had)
    });
    Ok([before, after])
}

#[cfg(test)]
mod tests;
