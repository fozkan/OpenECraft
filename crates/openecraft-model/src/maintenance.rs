//! Project maintenance (roadmap 3.23): what the project no longer uses, listed and
//! removed in one go (`compress`), and accepted check messages no finding matches any
//! more (`resolved_state`). What the pages of a revision still show stays. A filter by structure
//! limits `compress` to what has a place within it.

use crate::issue::Issue;
use crate::model::structure::Aspect;
use crate::model::Project;
use crate::planning::{self, Completed};
use crate::structure::{complete_at, Dt, PageAspectKind};
use crate::{parts, props, properties, structure, translation};
use std::collections::BTreeSet;

/// What [`compress`] removes.
#[derive(Clone, Debug)]
pub struct Opts {
    pub parts: bool,
    pub structure: bool,
    pub translations: bool,
    pub schemes: bool,
    pub unknown: bool,
    /// The completed planning data ([`planning::completed`]); not by default, since the planned power and
    /// voltage are nowhere else.
    pub planning: bool,
    /// Only what lies within this structure ([`Dt::filter`]). The parts, translations, property arrangements and page
    /// codes have no place in the structure and stay then.
    pub within: Option<Dt>,
}

impl Default for Opts {
    fn default() -> Self {
        Opts { parts: true, structure: true, translations: true, schemes: true, unknown: true, planning: false, within: None }
    }
}

/// Items of the project, by kind.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Items {
    /// Part numbers.
    pub parts: Vec<String>,
    /// Structure identifiers and page codes with their prefix (`=A1`, `&EFS`).
    pub structure: Vec<String>,
    /// Source lines of the dictionary.
    pub translations: Vec<String>,
    /// Names of property arrangements.
    pub schemes: Vec<String>,
    /// Planned devices with their segment (`Plant/Area: =A1-M1`), and segments (`Plant/Area`).
    pub planning: Vec<String>,
}

/// What [`compress`] removes (`remove`, with the number of unknown property rows) and what
/// it keeps although the current pages do not use it, because a revision shows it (`kept`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub remove: Items,
    pub unknown: usize,
    pub kept: Items,
    identifiers: Vec<(Aspect, String)>,
    codes: Vec<(&'static PageAspectKind, String)>,
    completed: Completed,
}

/// The objects with property rows that lie within `filter`: pages, symbols, devices and cables. Others, such as the
/// project itself, have no place in the structure of their own.
fn objects_within(prj: &Project, filter: &Dt) -> BTreeSet<u64> {
    let tagged = |tag: &str| filter.accepts(&Dt::parse(tag));
    let mut out = BTreeSet::new();
    for pg in &prj.pages {
        out.extend(filter.accepts(&Dt::of_page(pg)).then_some(pg.id));
        out.extend(pg.symbols.iter().filter(|s| tagged(&complete_at(pg, s.pos, &s.tag))).map(|s| s.id));
    }
    out.extend(prj.devices.keys().filter(|tag| tagged(tag)).filter_map(|tag| prj.device_id(tag)));
    out.extend(prj.cables.iter().filter(|c| tagged(&c.tag)).map(|c| c.id));
    out
}

/// What [`compress`] would remove, without changing the project.
pub fn plan(prj: &Project, opts: &Opts) -> Plan {
    // The pages of the revisions as a project of their own: what they use stays. The projects the revisions keep are their own.
    let shown = Project { pages: prj.revisions.iter().flat_map(|r| r.pages.0.iter().cloned()).collect(), ..Default::default() };
    // What an inactive option holds is used too: it is needed when the option is active again.
    let whole = prj.whole_project();
    let mut p = Plan::default();
    let whole_project = opts.within.is_none();
    let within = |dt: &Dt| opts.within.as_ref().is_none_or(|f| f.accepts(dt));
    if opts.parts && whole_project {
        (p.remove.parts, p.kept.parts) = parts::unused_and_shown(prj);
    }
    if opts.structure {
        let in_revisions: BTreeSet<(Aspect, String)> = structure::overview(&shown).into_iter().filter(|u| u.pages > 0 || u.devices > 0).map(|u| (u.aspect, u.id)).collect();
        let overview = structure::overview(&whole);
        let held = |aspect: Aspect| -> BTreeSet<String> {
            // Used directly, or named by report blocks, planning segments and page templates.
            let mut ids: BTreeSet<String> = overview.iter().filter(|u| u.aspect == aspect && (u.pages > 0 || u.devices > 0)).map(|u| u.id.clone()).collect();
            let dts = prj.page_templates.iter().map(|t| t.structure.get(aspect).to_string());
            let texts = |f: &str, l: &str| match aspect {
                Aspect::Function => f.to_string(),
                Aspect::Location => l.to_string(),
                _ => String::new(),
            };
            let named = prj.report_blocks.iter().map(|b| texts(&b.function, &b.location)).chain(prj.preplanning.segments.iter().map(|s| texts(&s.function, &s.location)));
            ids.extend(dts.chain(named).filter(|id| !id.is_empty()));
            // The levels above a used identifier are used too (`=A1` of `=A1.B`).
            for id in ids.clone() {
                let mut at = id.as_str();
                while let Some((up, _, _)) = crate::model::structure::split_level(aspect, at) {
                    ids.insert(up.to_string());
                    at = up;
                }
            }
            ids
        };
        let held: Vec<(Aspect, BTreeSet<String>)> = Aspect::ALL.into_iter().map(|a| (a, held(a))).collect();
        let is_held = |a: Aspect, id: &str| held.iter().any(|(x, ids)| *x == a && ids.contains(id));
        // An identifier alone lies in no other aspect: a filter that names one too leaves it out.
        let placed = |a: Aspect, id: &str| {
            let mut dt = Dt::default();
            *dt.get_mut(a) = id.to_string();
            within(&dt)
        };
        for u in overview.into_iter().filter(|u| u.defined && !is_held(u.aspect, &u.id) && placed(u.aspect, &u.id)) {
            let name = format!("{}{}", u.aspect.prefix(), u.id);
            if in_revisions.contains(&(u.aspect, u.id.clone())) {
                p.kept.structure.push(name);
            } else {
                p.remove.structure.push(name);
                p.identifiers.push((u.aspect, u.id));
            }
        }
        let codes_in_revisions: BTreeSet<(&str, String)> = structure::code_overview(&shown).into_iter().filter(|u| u.pages > 0).map(|u| (u.kind.key, u.id)).collect();
        for u in structure::code_overview(&whole).into_iter().filter(|u| u.defined && u.pages == 0 && whole_project) {
            let name = format!("{}{}", u.kind.prefix, u.id);
            if codes_in_revisions.contains(&(u.kind.key, u.id.clone())) {
                p.kept.structure.push(name);
            } else {
                p.remove.structure.push(name);
                p.codes.push((u.kind, u.id));
            }
        }
    }
    if opts.translations && whole_project {
        let dict = &prj.languages.dictionary;
        let used = |p: &Project| translation::used_entries(dict, &translation::lines_in_use(p));
        let (lines, in_revisions) = (used(&whole), used(&shown));
        for line in dict.keys().filter(|l| !lines.contains(*l)) {
            if in_revisions.contains(line) { &mut p.kept.translations } else { &mut p.remove.translations }.push(line.clone());
        }
    }
    if opts.schemes && whole_project {
        let in_revisions = shown.scheme_usage();
        for s in props::unused_schemes(&whole) {
            if in_revisions.contains_key(&s.name) { &mut p.kept.schemes } else { &mut p.remove.schemes }.push(s.name.clone());
        }
    }
    if opts.unknown {
        p.unknown = match &opts.within {
            None => properties::unknown_rows(prj),
            Some(filter) => {
                let objects = objects_within(prj, filter);
                properties::unknown_rows_of(prj, |id| objects.contains(&id))
            }
        };
    }
    if opts.planning {
        p.completed = planning::completed(prj, &within);
        p.remove.planning.clone_from(&p.completed.names);
    }
    p
}

/// Removes what the project no longer uses: parts no device has, structure identifiers and
/// page codes nothing uses, dictionary entries of texts that are gone, property arrangements
/// nothing takes, property rows no definition explains and, when asked for, completed planning data.
/// Returns what it removed and kept.
pub fn compress(prj: &mut Project, opts: &Opts) -> Plan {
    let p = plan(prj, opts);
    prj.parts.retain(|part| !p.remove.parts.contains(&part.number));
    for (aspect, id) in &p.identifiers {
        prj.structures.remove(*aspect, id);
    }
    for (kind, id) in &p.codes {
        prj.structures.remove_code(kind.key, id);
    }
    prj.languages.dictionary.retain(|line, _| !p.remove.translations.contains(line));
    prj.languages.machine.retain(|line, _| !p.remove.translations.contains(line));
    for name in &p.remove.schemes {
        props::remove_scheme(prj, name);
    }
    if opts.unknown {
        match &opts.within {
            None => properties::remove_unknown_rows(prj),
            Some(filter) => {
                let objects = objects_within(prj, filter);
                properties::remove_unknown_rows_of(prj, |id| objects.contains(&id))
            }
        };
    }
    planning::remove_completed(prj, &p.completed);
    p
}

/// The ids of the accepted messages that no finding of the checks in `ran` matches any more
/// (`issues`: what those checks found). Messages of other checks (switched off, of a
/// plugin that did not run) and of message levels switched off stay: they cannot be told.
pub fn resolved_state(prj: &Project, issues: &[Issue], ran: &[String]) -> Vec<String> {
    let checks = prj.checks();
    let off = |code: &str| checks.level(code) == Some(crate::model::checks::Level::Off);
    crate::checks::stale_accepted(prj, issues)
        .into_iter()
        .filter(|a| {
            let code = a.id.split(':').next().unwrap_or_default();
            let check = code.split('.').next().unwrap_or_default();
            ran.iter().any(|r| r == check) && !off(code)
        })
        .map(|a| a.id.clone())
        .collect()
}

/// Drops the accepted messages `ids`. Returns how many.
pub fn remove_resolved_state(prj: &mut Project, ids: &[String]) -> usize {
    let before = prj.check_settings.accepted.len();
    prj.check_settings.accepted.retain(|a| !ids.contains(&a.id));
    before - prj.check_settings.accepted.len()
}

#[cfg(test)]
mod tests;
