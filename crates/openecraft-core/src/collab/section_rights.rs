//! Edit rights limited to working sections (roadmap 2.39, ADR 0012). A grant whose scope is `project/section` gives the
//! rights [`ProjectRight::EditPages`] and [`ProjectRight::EditProject`] of its role on the objects of that section only; no
//! project name holds a `/`, so an older server or client gives such a grant no effect. The project server judges what a
//! save makes of the stored project operation by operation ([`SectionRights::admit`]): every object an operation touches
//! has to be in a section of the grants both before and after it, and what is no object of a section is refused. The same
//! judge keeps a branch to its working section and the project off a section a branch holds ([`held`]).

use super::{needs, Access, Policy, ProjectRight, Right, Target};
use crate::engine::{diff, FieldValue, Object, PropRef, TypedOp, PROJECT};
use crate::model::panel::Layout;
use crate::model::prop_rows::PropRows;
use crate::model::structure::Structures;
use crate::model::{ByDevice, Cable, Page, Project, SymbolInst};
use crate::ops::rename_device;
use crate::properties::keep_device_symbols;
use crate::routing3d::glands;
use crate::structure::page_full_name;
use crate::working_sections::{all, cables_of, members, Members};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_parts::access::matches;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub mod held;
mod read_only;

pub use read_only::ReadOnly;

/// The project pattern and the working section of the scope `project/section`; none for a scope without a section.
pub fn section_scope(scope: &str) -> Option<(&str, &str)> {
    scope.split_once('/').map(|(project, section)| (project.trim(), section.trim()))
}

/// Refuses grants on a working section that would not do what they say. In settings that hold them already they do no
/// harm: a denial takes the right away in the whole project, the others give nothing.
pub fn check_section_grants(policy: &Policy<ProjectRight>) -> Result<(), String> {
    for g in &policy.grants {
        let Some((project, section)) = section_scope(g.scope()) else { continue };
        if project.is_empty() || section.is_empty() {
            return Err(format!("'{}' is no scope: a grant on a working section is for 'project/section'", g.scope()));
        }
        if g.deny {
            return Err(format!("the grant on '{}' cannot deny: rights are taken away on whole projects only", g.scope()));
        }
        if !policy.rights_of(&g.role).is_some_and(|r| r.contains(&ProjectRight::EditPages) || r.contains(&ProjectRight::EditProject)) {
            return Err(format!("the grant on '{}' gives nothing: on a working section only edit_pages and edit_project count, which the role '{}' lacks", g.scope(), g.role.trim()));
        }
    }
    Ok(())
}

/// Where a right applies: `None` on the whole project, else in the named sections.
type Reach = Option<Vec<String>>;

/// The edit rights of a user with grants on working sections of a project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SectionRights {
    pages: Reach,
    data: Reach,
    /// May change review records and inspection results, which belong to no section.
    review: bool,
}

impl SectionRights {
    /// The edit rights `access` gives on `project`; none without a grant on a section of it: the rights on the whole
    /// project are all there is then.
    pub fn of(access: &Access<ProjectRight>, project: &str) -> Option<SectionRights> {
        let on_sections: Vec<_> = access.entries.iter().filter_map(|e| section_scope(&e.scope).filter(|(p, s)| matches(p, project) && !s.is_empty()).map(|(_, s)| (e, s))).collect();
        if on_sections.is_empty() {
            return None;
        }
        let reach = |right: ProjectRight| {
            // A denial wins; one on a section, which the settings refuse, takes the right everywhere.
            let denied = access.entries.iter().any(|e| e.deny && e.rights.contains(&right) && matches(section_scope(&e.scope).map_or(&e.scope, |(p, _)| p), project));
            match () {
                _ if denied => Some(Vec::new()),
                _ if access.allows(project, right) => None,
                _ => Some(on_sections.iter().filter(|(e, _)| e.rights.contains(&right)).map(|(_, s)| s.to_string()).collect()),
            }
        };
        let review = [ProjectRight::Review, ProjectRight::EditPages, ProjectRight::EditProject].iter().any(|r| access.allows(project, *r));
        Some(SectionRights { pages: reach(ProjectRight::EditPages), data: reach(ProjectRight::EditProject), review })
    }

    /// Whether the right (of the two edit rights) is given somewhere in the project.
    pub fn reaches(&self, right: ProjectRight) -> bool {
        match right {
            ProjectRight::EditPages => self.pages.as_ref().is_none_or(|s| !s.is_empty()),
            ProjectRight::EditProject => self.data.as_ref().is_none_or(|s| !s.is_empty()),
            _ => false,
        }
    }

    /// Whether the user may lock `target`: a page that is in their sections or shows a device or cable that is; the
    /// project data once one of their sections exists.
    pub fn may_lock(&self, prj: &Project, target: Target) -> Result<(), String> {
        let (reach, right) = match target {
            Target::Page(_) => (&self.pages, ProjectRight::EditPages),
            Target::Project => (&self.data, ProjectRight::EditProject),
        };
        let Some(sections) = reach else { return Ok(()) };
        let limit = Limit { scope: Scope::Rights(right), sections: sections.clone(), held: [Held::of(prj, prj, sections)?, Held::default()] };
        let held = &limit.held[0];
        match target {
            Target::Project if all(prj).any(|d| sections.iter().any(|s| s == d.name.trim())) => Ok(()),
            Target::Project => Err(limit.outside(tr("The project data"))),
            Target::Page(id) => match prj.pages.iter().find(|p| p.id == id) {
                Some(p) if held.pages.contains(&id) || p.symbols.iter().any(|s| held.devices.contains(&s.tag)) || cables_of(p).any(|(_, tag)| held.cables.contains(tag)) => Ok(()),
                Some(p) => Err(limit.outside(&page_full_name(p))),
                None => Err(limit.outside(&id.to_string())),
            },
        }
    }

    /// Judges the change from the stored project `before` to `after`, with the reason of a refusal. What a client keeps
    /// beside the content (counters, its own number, the ids of library items) stays as stored.
    pub fn admit(&self, before: &Project, after: &mut Project) -> Result<(), String> {
        if self.pages.is_none() && self.data.is_none() {
            return Ok(());
        }
        if self.data.is_some() {
            after.numbering = before.numbering.clone();
            after.library_ids = before.library_ids.clone();
            after.standards.ids = before.standards.ids.clone();
        }
        (after.format, after.client, after.next_id) = (before.format, before.client, before.next_id);
        // Whatever other rights the user has: a changed filter would widen the ones limited to it.
        if !all(before).eq(all(after)) {
            return Err(tr("Working sections are changed only by users whose rights are not limited to one").into());
        }
        let judge = judged(before, after, |was, now| self.judge(before, was, now))?;
        judge.pages.iter().chain(&judge.data).try_for_each(|limit| judge.unmoved(limit))
    }

    /// What of the stored project the user may not edit, as [`SectionRights::admit`] judges a save.
    pub fn read_only(&self, stored: &Project) -> ReadOnly {
        let mut out = ReadOnly::default();
        if self.pages.is_some() || self.data.is_some() {
            out.add(self.judge(stored, stored, stored));
        }
        out
    }

    /// The judge of the change from `was` to `now`, with the sections `defs` defines.
    fn judge<'a>(&self, defs: &Project, was: &'a Project, now: &'a Project) -> Result<Judge<'a>, String> {
        let pages = Limit::of(ProjectRight::EditPages, &self.pages, defs, [was, now])?;
        let data = Limit::of(ProjectRight::EditProject, &self.data, defs, [was, now])?;
        Ok(Judge::of(was, now, pages, data, self.review))
    }
}

/// Judges the change from `before` to `after` operation by operation with the judge `judge` makes of two states, and gives
/// the judge of the whole change.
fn judged<'a>(before: &'a Project, after: &'a Project, judge: impl for<'b> Fn(&'b Project, &'b Project) -> Result<Judge<'b>, String>) -> Result<Judge<'a>, String> {
    let whole = judge(before, after)?;
    let ops = diff(before, after);
    let found = ops.iter().try_for_each(|op| whole.op(op));
    // A rename also changes the data of the whole project that names the device: the rest is judged without it.
    match found.is_err().then(|| whole.renamed(&ops)).flatten() {
        Some(renamed) => {
            let judge = judge(&renamed, after)?;
            diff(&renamed, after).iter().try_for_each(|op| judge.op(op))?;
        }
        None => found?,
    }
    Ok(whole)
}

/// The objects the sections of a right hold in one state of the project.
#[derive(Default)]
struct Held {
    pages: BTreeSet<u64>,
    devices: BTreeSet<String>,
    cables: BTreeSet<String>,
}

impl Held {
    /// What the sections named `sections`, defined as in `defs`, hold of `prj`. A section there is not holds nothing; one whose
    /// filter fails is an error.
    fn of(defs: &Project, prj: &Project, sections: &[String]) -> Result<Held, String> {
        let _kept = keep_device_symbols(prj);
        let mut held = Held::default();
        for name in sections {
            let Some(def) = all(defs).find(|d| d.name.trim() == name) else { continue };
            held.add(prj, members(prj, def)?);
        }
        Ok(held)
    }

    /// Adds what a section with the members `found` holds of `prj`.
    fn add(&mut self, prj: &Project, found: Members) {
        self.devices.extend(prj.device_tags().into_iter().filter(|t| found.has_device(prj, t)).map(String::from));
        match found {
            Members::Pages(ids) => {
                self.cables.extend(first_pages(prj).into_iter().filter(|(_, page)| ids.contains(page)).map(|(tag, _)| tag.to_string()));
                self.pages.extend(ids);
            }
            Members::Cables(tags) => self.cables.extend(tags),
            Members::Devices(_) => {}
        }
    }
}

/// The page each cable is first drawn on (as `Members::has_cable` has it).
fn first_pages(prj: &Project) -> BTreeMap<&str, u64> {
    let mut first = BTreeMap::new();
    for p in &prj.pages {
        cables_of(p).for_each(|(_, tag)| _ = first.entry(tag).or_insert(p.id));
    }
    first
}

/// What a limit is for.
#[derive(Clone, Copy, PartialEq)]
enum Scope {
    /// A right given on sections: only their objects may change.
    Rights(ProjectRight),
    /// A branch limited to a section: only its objects may change.
    Branch,
    /// The project while branches hold sections: everything but their objects may change.
    Held,
}

/// A limit to sections, with what they hold before and after the change.
struct Limit {
    scope: Scope,
    /// As they are named in a refusal.
    sections: Vec<String>,
    held: [Held; 2],
}

impl Limit {
    /// The sections are those `defs` defines, in both states.
    fn of(right: ProjectRight, reach: &Reach, defs: &Project, [was, now]: [&Project; 2]) -> Result<Option<Limit>, String> {
        reach.as_ref().map(|sections| Ok(Limit { scope: Scope::Rights(right), sections: sections.clone(), held: [Held::of(defs, was, sections)?, Held::of(defs, now, sections)?] })).transpose()
    }

    fn outside(&self, what: &str) -> String {
        let sections = self.sections.join(", ");
        match self.scope {
            Scope::Rights(right) if self.sections.is_empty() => needs(right.title()),
            Scope::Rights(_) => tr_fmt!("{} is outside the working sections you may change ({})", what, sections),
            Scope::Branch => tr_fmt!("{} is outside the working section {}, which this branch is limited to", what, sections),
            Scope::Held => tr_fmt!("{} is in a working section that a branch holds: {}. Merge the branch or release the section first", what, sections),
        }
    }

    /// Whether what `held` tells of the state `at` (0: before) is an object that may change.
    fn has(&self, at: usize, held: impl Fn(&Held) -> bool) -> bool {
        held(&self.held[at]) != (self.scope == Scope::Held)
    }

    /// The object may change in each of the states it is in, and it is in one of them.
    fn holds(&self, what: &str, there: [bool; 2], held: impl Fn(&Held) -> bool) -> Result<(), String> {
        let inside = (there.contains(&true) || self.scope == Scope::Held) && (0..2).all(|at| !there[at] || self.has(at, &held));
        if inside { Ok(()) } else { Err(self.outside(what)) }
    }
}

/// One state of the project with what is in it.
struct Side<'a> {
    prj: &'a Project,
    pages: HashMap<u64, &'a Page>,
    symbols: HashMap<u64, &'a SymbolInst>,
    devices: BTreeSet<&'a str>,
    cables: BTreeSet<&'a str>,
}

impl<'a> Side<'a> {
    fn of(prj: &'a Project) -> Side<'a> {
        Side {
            prj,
            pages: prj.pages.iter().map(|p| (p.id, p)).collect(),
            symbols: prj.pages.iter().flat_map(|p| &p.symbols).map(|s| (s.id, s)).collect(),
            devices: prj.device_tags(),
            cables: prj.cables.iter().map(|c| c.tag.as_str()).chain(first_pages(prj).into_keys()).collect(),
        }
    }
}

/// What an item of a page belongs to besides its page.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Owner {
    Device(String),
    Cable(String),
}

fn owner_of_symbol(s: &SymbolInst) -> Option<Owner> {
    match s.is_cable_symbol() {
        _ if s.tag.is_empty() => None,
        true => Some(Owner::Cable(s.tag.clone())),
        false => Some(Owner::Device(s.tag.clone())),
    }
}

fn owner_of(o: &Object) -> Option<Owner> {
    let cable = |tag: &String| (!tag.is_empty()).then(|| Owner::Cable(tag.clone()));
    match o {
        Object::Symbol(s) => owner_of_symbol(s),
        Object::Wire(w) => cable(&w.cable),
        Object::ConnDef(d) => cable(&d.cable),
        Object::CableDef(d) => cable(&d.cable),
        _ => None,
    }
}

/// The symbol `a` with the texts of `b`.
fn with_texts_of(a: &SymbolInst, b: &SymbolInst) -> SymbolInst {
    SymbolInst { tag: b.tag.clone(), label: b.label.clone(), function_text: b.function_text.clone(), values: b.values.clone(), ..a.clone() }
}

/// Whether `a` becomes `b` by its texts alone: its designation, not its place, its drawing or its connections.
fn only_texts(a: &Object, b: &Object) -> bool {
    match (a, b) {
        (Object::Symbol(a), Object::Symbol(b)) => with_texts_of(a, b) == **b,
        (Object::Wire(a), Object::Wire(b)) => crate::model::Wire { cable: b.cable.clone(), ..(**a).clone() } == **b,
        (Object::ConnDef(a), Object::ConnDef(b)) => crate::model::ConnDef { cable: b.cable.clone(), ..(**a).clone() } == **b,
        (Object::CableDef(a), Object::CableDef(b)) => crate::model::CableDef { cable: b.cable.clone(), ..(**a).clone() } == **b,
        _ => false,
    }
}

/// Whether the texts of a symbol differ, which belong to its device.
fn texts_differ(a: &Object, b: &Object) -> bool {
    matches!((a, b), (Object::Symbol(a), Object::Symbol(b)) if with_texts_of(a, b) != **a)
}

/// Whose a property row is.
enum RowOf {
    Page(u64),
    Item(u64, Option<Owner>),
    Data(Owner),
    Project,
}

struct Judge<'a> {
    was: Side<'a>,
    now: Side<'a>,
    /// The limit of [`ProjectRight::EditPages`] and of [`ProjectRight::EditProject`]; `None`: the whole project.
    pages: Option<Limit>,
    data: Option<Limit>,
    review: bool,
    /// The ids of all objects before, and of those that are not on a page.
    ids: HashSet<u64>,
    off_pages: HashSet<u64>,
}

impl<'a> Judge<'a> {
    fn of(was: &'a Project, now: &'a Project, pages: Option<Limit>, data: Option<Limit>, review: bool) -> Judge<'a> {
        let (ids, off_pages) = (was.object_ids().into_iter().collect(), was.ids_off_pages().into_iter().collect());
        Judge { was: Side::of(was), now: Side::of(now), pages, data, review, ids, off_pages }
    }

    /// It keeps the project off the sections that branches hold.
    fn guards(&self) -> bool {
        self.data.as_ref().is_some_and(|l| l.scope == Scope::Held)
    }

    /// It keeps a branch to its section.
    fn on_branch(&self) -> bool {
        self.data.as_ref().is_some_and(|l| l.scope == Scope::Branch)
    }

    fn op(&self, op: &TypedOp) -> Result<(), String> {
        match op {
            TypedOp::Create { at, object: Object::Page(p) } | TypedOp::Delete { at, object: Object::Page(p) } if at.parent == PROJECT => self.whole_page(p),
            TypedOp::Create { at, object } => self.new_id(object.id()).and_then(|()| self.item(at.parent, None, Some(object))),
            TypedOp::Delete { at, object } => self.item(at.parent, Some(object), None),
            TypedOp::SetProp { object, page: PROJECT, .. } => self.page(&self.pages, *object),
            TypedOp::SetProp { object, page, prop, .. } => {
                let of = |side: &Side| side.symbols.get(object).map(|s| Object::Symbol(Box::new((*s).clone())));
                match (of(&self.was), of(&self.now)) {
                    (Some(a), Some(b)) if matches!(prop, PropRef::SymbolTag | PropRef::SymbolLabel | PropRef::SymbolFunctionText) || self.page(&self.pages, *page).is_ok() => self.item(*page, Some(&a), Some(&b)),
                    _ => self.page(&self.pages, *page),
                }
            }
            TypedOp::Update { object, before: Object::Page(a), after: Object::Page(b), .. } => {
                // What an option switched off holds belongs to the option.
                if a.switched_off_items() != b.switched_off_items() {
                    self.project("model_options")?;
                }
                self.page(&self.pages, *object)
            }
            TypedOp::Update { page, before, after, .. } => self.item(*page, Some(before), Some(after)),
            TypedOp::Reorder { parent, .. } if *parent != PROJECT => self.page(&self.pages, *parent),
            TypedOp::Reorder { .. } => self.project("pages"),
            TypedOp::Device { tag, .. } => self.device(&self.data, tag),
            TypedOp::DeviceId { tag, after, .. } => self.device_id(tag, *after),
            TypedOp::RenameDevice { before, after, .. } if self.was.prj.devices.contains_key(before) => self.device(&self.data, before).and_then(|()| self.device(&self.data, after)),
            TypedOp::RenameDevice { before, after, .. } => self.named(before).and_then(|()| self.named(after)),
            TypedOp::SetField { before, after } => self.field(before, after),
            // The parts, the records of plugins, the foreign keys and what comes later: of no section.
            TypedOp::PartRow { .. } => self.project("parts"),
            TypedOp::Record { .. } => self.project("records"),
            // The counters, which a merge leaves as they are in the project.
            TypedOp::Allocate { .. } if self.on_branch() => Ok(()),
            TypedOp::Allocate { .. } => self.project("numbering"),
            TypedOp::ForeignKey { .. } => self.project("foreign_keys"),
            TypedOp::Move { .. } | TypedOp::RenameSegment { .. } | TypedOp::SwitchOption { .. } => self.unsplit(),
        }
    }

    /// The project before with the devices renamed that both rights hold before and after, as [`rename_device`] does it
    /// everywhere; none without such a device. A tag that is in use is not taken, nor one a cable has too.
    // shortcut: a walk over the project per rename, once a save is refused without them; rename them in one walk if
    // saves that renumber a large section get slow.
    fn renamed(&self, ops: &[TypedOp]) -> Option<Project> {
        let mut out: Option<Project> = None;
        for op in ops {
            let TypedOp::RenameDevice { before, after, .. } = op else { continue };
            let held = [&self.pages, &self.data].into_iter().flatten().all(|l| l.has(0, |h| h.devices.contains(before)) && l.has(1, |h| h.devices.contains(after)));
            let in_use = |prj: &Project| prj.device_tags().contains(after.as_str());
            if held && !self.was.cables.contains(before.as_str()) && !in_use(out.as_ref().unwrap_or(self.was.prj)) {
                rename_device(out.get_or_insert_with(|| self.was.prj.clone()), before, after);
            }
        }
        out
    }

    /// Data of the project as a whole: only with the right on all of it.
    fn project(&self, field: &str) -> Result<(), String> {
        match &self.data {
            None => Ok(()),
            Some(limit) => match limit.scope {
                Scope::Held => Ok(()),
                Scope::Rights(right) if limit.sections.is_empty() => Err(needs(right.title())),
                Scope::Rights(_) => Err(tr_fmt!("Data of the whole project ({}) is outside the working sections you may change ({})", field, limit.sections.join(", "))),
                Scope::Branch => Err(tr_fmt!("Data of the whole project ({}) is outside the working section {}, which this branch is limited to", field, limit.sections.join(", "))),
            },
        }
    }

    /// A change of what is no object of a section: only with both rights on the whole project.
    fn both(&self, field: &str) -> Result<(), String> {
        self.project(field)?;
        if self.guards() { Ok(()) } else { self.unsplit() }
    }

    /// A change that is not told object by object.
    fn unsplit(&self) -> Result<(), String> {
        self.project("pages")?;
        self.pages.as_ref().map_or(Ok(()), |limit| Err(limit.outside(tr("The project data"))))
    }

    fn page(&self, limit: &Option<Limit>, id: u64) -> Result<(), String> {
        let Some(limit) = limit else { return Ok(()) };
        let sides = [self.was.pages.get(&id), self.now.pages.get(&id)];
        let name = sides.iter().flatten().next().map_or_else(|| id.to_string(), |p| page_full_name(p));
        limit.holds(&name, sides.map(|p| p.is_some()), |h| h.pages.contains(&id))
    }

    fn device(&self, limit: &Option<Limit>, tag: &str) -> Result<(), String> {
        limit.as_ref().map_or(Ok(()), |l| l.holds(tag, [&self.was, &self.now].map(|s| s.devices.contains(tag)), |h| h.devices.contains(tag)))
    }

    fn cable(&self, limit: &Option<Limit>, tag: &str) -> Result<(), String> {
        limit.as_ref().map_or(Ok(()), |l| l.holds(tag, [&self.was, &self.now].map(|s| s.cables.contains(tag)), |h| h.cables.contains(tag)))
    }

    fn owner(&self, limit: &Option<Limit>, owner: &Owner) -> Result<(), String> {
        match owner {
            Owner::Device(tag) => self.device(limit, tag),
            Owner::Cable(tag) => self.cable(limit, tag),
        }
    }

    /// The hidden id of a device follows its symbols and its data: either right gives it.
    fn named(&self, tag: &str) -> Result<(), String> {
        self.device(&self.pages, tag).or_else(|_| self.device(&self.data, tag))
    }

    /// The device `tag` gets another name: its row is data, its symbols (`drawn`: it has some) are of the pages.
    fn renames(&self, tag: &str, drawn: bool) -> Result<(), String> {
        if drawn {
            self.device(&self.pages, tag)?;
        }
        if self.was.prj.devices.contains_key(tag) { self.device(&self.data, tag) } else { self.named(tag) }
    }

    fn device_id(&self, tag: &str, id: Option<u64>) -> Result<(), String> {
        self.named(tag)?;
        let Some(id) = id.filter(|id| self.ids.contains(id)) else { return Ok(()) };
        // An id that was in use comes from a device renamed here; anything else would share the data of the other object.
        match self.was.prj.names.iter().find(|(_, had)| **had == id) {
            Some((from, _)) => self.named(from),
            None => self.both("names"),
        }
    }

    /// A new object does not take the id of one that is not on a page (one of a page would be there twice, which
    /// [`diff`] tells as a change of all pages).
    fn new_id(&self, id: u64) -> Result<(), String> {
        if self.off_pages.contains(&id) { self.both("names") } else { Ok(()) }
    }

    /// A page added or removed with all it holds.
    fn whole_page(&self, p: &Page) -> Result<(), String> {
        self.page(&self.data, p.id)?;
        let new = !self.was.pages.contains_key(&p.id);
        if new {
            std::iter::once(p.id).chain(crate::options::item_ids(p)).try_for_each(|id| self.new_id(id))?;
        }
        let symbols = p.symbols.iter().chain(p.switched_off_items().iter().flat_map(|s| s.item.symbols()));
        symbols.filter_map(owner_of_symbol).try_for_each(|o| self.owner(&self.data, &o))?;
        cables_of(p).try_for_each(|(_, tag)| self.cable(&self.data, tag))
    }

    /// An item of page `page` changed from `a` to `b` (`None`: added, removed). It belongs to its page and to its device or
    /// cable: on a page of the section everything is allowed but adding, removing or renaming what belongs to a device or
    /// cable outside, on another page only the texts of what belongs to a device or cable of the section.
    fn item(&self, page: u64, a: Option<&Object>, b: Option<&Object>) -> Result<(), String> {
        let (was, is) = (a.and_then(owner_of), b.and_then(owner_of));
        let function = |o: Option<&Object>| if let Some(Object::Symbol(s)) = o { s.function } else { 0 };
        let same = a.is_some() && b.is_some() && was == is && function(a) == function(b);
        let owners = || [&was, &is].into_iter().flatten().try_for_each(|o| self.owner(&self.pages, o));
        // The texts of a symbol of a device that a branch holds are the branch's on every page.
        if !same || self.guards() && a.zip(b).is_some_and(|(a, b)| texts_differ(a, b)) {
            owners()?;
        }
        let on_page = self.page(&self.pages, page);
        match (a, b) {
            (Some(a), Some(b)) if on_page.is_err() && was.is_some() && is.is_some() && only_texts(a, b) && owners().is_ok() => Ok(()),
            _ => on_page,
        }
    }

    /// A field of the project besides its pages, device rows and parts.
    fn field(&self, before: &FieldValue, after: &FieldValue) -> Result<(), String> {
        use FieldValue as F;
        match (before, after) {
            (F::review(_), _) | (F::inspection(_), _) => match () {
                _ if self.review => Ok(()),
                _ if self.on_branch() => self.project(after.name()),
                _ => Err(needs(ProjectRight::Review.title())),
            },
            (F::property_rows(a), F::property_rows(b)) => self.rows(a, b),
            (F::pages(_), _) => self.unsplit(),
            _ if self.data.is_none() => Ok(()),
            // What a working copy keeps beside the content.
            (F::next_id(_) | F::client(_) | F::format(_) | F::library_ids(_), _) if self.on_branch() => Ok(()),
            // Ids that repeat: the objects are not told apart.
            (F::devices(_) | F::names(_), _) if self.guards() => self.unsplit(),
            // The accepted messages about what was deleted go with it.
            (F::check_settings(_), _) if !self.guards() && self.accepted_followed() => Ok(()),
            (F::cables(a), F::cables(b)) => self.cables(a, b),
            (F::strips(a), F::strips(b)) => self.by_device("strips", a, b),
            (F::plugs(a), F::plugs(b)) => self.by_device("plugs", a, b),
            (F::plc_cards(a), F::plc_cards(b)) => self.by_device("plc_cards", a, b),
            (F::structures(a), F::structures(b)) => self.structures(a, b),
            (F::layout(a), F::layout(b)) if !self.on_branch() && !self.guards() && self.glands_of_cables(a, b) => Ok(()),
            _ => self.project(after.name()),
        }
    }

    /// The check settings changed only by what follows from deleted objects ([`crate::checks::follow`]).
    fn accepted_followed(&self) -> bool {
        let mut now = self.now.prj.clone();
        now.check_settings = self.was.prj.check_settings.clone();
        crate::checks::follow(&mut now, self.was.prj, None);
        now.check_settings == self.now.prj.check_settings
    }

    /// Whether the layout got nothing but the cable glands the program adds by itself for the cables of the sections
    /// ([`glands::follow`]): new ones, at most one for each end of such a cable.
    fn glands_of_cables(&self, a: &Layout, b: &Layout) -> bool {
        let Some(added) = glands::only_added(self.now.prj, a, b).filter(|_| a.auto_glands) else { return false };
        let limits = [&self.pages, &self.data];
        let cables = if self.pages.is_none() { self.now.cables.len() } else { limits.into_iter().flatten().map(|l| l.held[1].cables.len()).max().unwrap_or(0) };
        let ids: HashSet<u64> = added.iter().copied().collect();
        ids.len() == added.len() && ids.is_disjoint(&self.ids) && added.len() <= 2 * cables
    }

    fn cables(&self, a: &[Cable], b: &[Cable]) -> Result<(), String> {
        let by_id = |list: &'_ [Cable]| -> BTreeMap<u64, usize> { list.iter().enumerate().map(|(i, c)| (c.id, i)).collect() };
        let (was, is) = (by_id(a), by_id(b));
        let staying = |list: &[Cable]| list.iter().map(|c| c.id).filter(|id| was.contains_key(id) && is.contains_key(id)).collect::<Vec<_>>();
        if was.len() != a.len() || is.len() != b.len() || staying(a) != staying(b) {
            self.project("cables")?;
        }
        for id in was.keys().chain(is.keys()) {
            let (x, y) = (was.get(id).map(|i| &a[*i]), is.get(id).map(|i| &b[*i]));
            if let (Some(x), Some(y)) = (x, y) {
                if Cable::same_list(std::slice::from_ref(x), std::slice::from_ref(y)) {
                    continue;
                }
            }
            if x.is_none() && self.ids.contains(id) {
                self.project("cables")?;
            }
            [x, y].into_iter().flatten().try_for_each(|c| self.cable(&self.data, &c.tag))?;
        }
        Ok(())
    }

    /// A table with a row per device.
    fn by_device<T: PartialEq>(&self, field: &str, a: &ByDevice<T>, b: &ByDevice<T>) -> Result<(), String> {
        let changed: BTreeSet<&String> = a.keys().chain(b.keys()).filter(|t| a.get(t.as_str()) != b.get(t.as_str())).collect();
        if changed.is_empty() {
            return self.project(field);
        }
        changed.into_iter().try_for_each(|tag| self.device(&self.data, tag))
    }

    /// The identifiers of pages and devices come and go with these; a definition is data of the project.
    fn structures(&self, a: &Structures, b: &Structures) -> Result<(), String> {
        let beside = Structures { segments: b.segments.clone(), ..a.clone() } == *b;
        let kept = a.segments.iter().all(|s| b.segments.contains(s) || !s.defined && !b.segments.iter().any(|t| t.id == s.id || (t.aspect == s.aspect && t.identifier == s.identifier)));
        let new = b.segments.iter().filter(|s| !a.segments.contains(s)).all(|s| !s.defined && s.description.is_empty() && !self.ids.contains(&s.id));
        if beside && kept && new { Ok(()) } else { self.project("structures") }
    }

    /// The property rows, each of the object it is about.
    fn rows(&self, a: &PropRows, b: &PropRows) -> Result<(), String> {
        let stray = |rows: &PropRows| {
            let mut rows = rows.clone();
            rows.remove_where(|_| true);
            rows
        };
        if stray(a) != stray(b) {
            self.both("property_rows")?;
        }
        let (a, b) = (a.group_by(Some), b.group_by(Some));
        let changed: BTreeSet<u64> = a.keys().chain(b.keys()).filter(|id| a.get(id) != b.get(id)).copied().collect();
        let (was, is) = (rows_of(self.was.prj, &changed), rows_of(self.now.prj, &changed));
        for id in changed {
            let owners: Vec<&RowOf> = [&was, &is].into_iter().filter_map(|of| of.get(&id)).flatten().collect();
            if owners.is_empty() {
                self.both("property_rows")?;
            }
            owners.into_iter().try_for_each(|of| match of {
                RowOf::Page(id) => self.page(&self.pages, *id),
                RowOf::Item(page, owner) if self.guards() => self.page(&self.pages, *page).and_then(|()| owner.as_ref().map_or(Ok(()), |o| self.owner(&self.pages, o))),
                RowOf::Item(page, owner) => self.page(&self.pages, *page).or_else(|e| owner.as_ref().map_or(Err(e), |o| self.owner(&self.pages, o))),
                RowOf::Data(owner) => self.owner(&self.data, owner),
                RowOf::Project => self.project("property_rows"),
            })?;
        }
        Ok(())
    }

    /// No object there before and after came into the sections or left them, whatever moved it: it would be in reach of
    /// the next change, or out of reach unseen.
    fn unmoved(&self, limit: &Limit) -> Result<(), String> {
        let [was, is] = &limit.held;
        let names = |what: String, came: bool| match came {
            true => tr_fmt!("{} would come into the working sections you may change ({})", what, limit.sections.join(", ")),
            false => tr_fmt!("{} would leave the working sections you may change ({})", what, limit.sections.join(", ")),
        };
        let page = |id: &u64| self.was.pages.get(id).filter(|_| self.now.pages.contains_key(id)).map(|p| names(page_full_name(p), is.pages.contains(id)));
        let device = |t: &String| (self.was.devices.contains(t.as_str()) && self.now.devices.contains(t.as_str())).then(|| names(t.clone(), is.devices.contains(t)));
        let cable = |t: &String| (self.was.cables.contains(t.as_str()) && self.now.cables.contains(t.as_str())).then(|| names(t.clone(), is.cables.contains(t)));
        let moved = was.pages.symmetric_difference(&is.pages).find_map(page);
        let moved = moved.or_else(|| was.devices.symmetric_difference(&is.devices).find_map(device));
        let moved = moved.or_else(|| was.cables.symmetric_difference(&is.cables).find_map(cable));
        // A device is its hidden id, whatever tag it has now.
        let had = &self.was.prj.names;
        let retagged = self.now.prj.names.iter().filter(|(tag, id)| had.get(tag.as_str()) != Some(*id));
        let mut from = retagged.flat_map(|(tag, id)| had.iter().filter(move |(_, old)| *old == id).map(move |(old, _)| (old, tag)));
        let renamed = || from.find(|(old, tag)| was.devices.contains(*old) != is.devices.contains(*tag)).map(|(old, tag)| names(old.clone(), is.devices.contains(tag)));
        moved.or_else(renamed).map_or(Ok(()), Err)
    }
}

/// The holders of the ids `ids` in `prj`: an id two objects share has both.
fn rows_of(prj: &Project, ids: &BTreeSet<u64>) -> HashMap<u64, Vec<RowOf>> {
    let mut out: HashMap<u64, Vec<RowOf>> = HashMap::new();
    let mut add = |id: u64, of: RowOf| {
        if ids.contains(&id) {
            out.entry(id).or_default().push(of);
        }
    };
    for p in &prj.pages {
        add(p.id, RowOf::Page(p.id));
        let owners: HashMap<u64, Owner> = p.symbols.iter().filter_map(|s| Some((s.id, owner_of_symbol(s)?))).collect();
        crate::options::item_ids(p).into_iter().for_each(|id| add(id, RowOf::Item(p.id, owners.get(&id).cloned())));
        p.switched_off_items().iter().flat_map(|s| s.item.symbols()).for_each(|s| add(s.id, RowOf::Item(p.id, None)));
    }
    let mut known = HashSet::new();
    let devices = prj.names.iter().map(|(tag, id)| (*id, tag)).chain(prj.devices.iter().flat_map(|(tag, d)| d.parts.iter().map(move |r| (r.id, tag))));
    for (id, tag) in devices {
        known.insert(id);
        add(id, RowOf::Data(Owner::Device(tag.clone())));
    }
    for c in &prj.cables {
        for id in std::iter::once(c.id).chain(c.row_ids()) {
            known.insert(id);
            add(id, RowOf::Data(Owner::Cable(c.tag.clone())));
        }
    }
    prj.ids_off_pages().into_iter().chain([0]).filter(|id| !known.contains(id)).for_each(|id| add(id, RowOf::Project));
    out
}

#[cfg(test)]
mod tests;
