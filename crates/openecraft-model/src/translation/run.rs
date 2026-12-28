//! A translation run (roadmap F22.5): what the system dictionary and a translator make of the open texts of some pages or
//! of the whole project, worked out first ([`Run`]), shown, then written as one change ([`Run::apply`]).

use super::{fill, missing_in, set, source_lines, system_entries, usable, used_entries, used_lines, Dictionary, Place};
use crate::model::Project;
use openecraft_i18n::tr;
use std::collections::{BTreeMap, BTreeSet};

/// Some pages with the devices and cables on them: the texts of a page and its objects, and the texts of the devices,
/// PLC cards and cables drawn there. The texts of the project as a whole (its description, potentials, harnesses,
/// control loops, revisions) are in no scope.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scope {
    pages: BTreeSet<u64>,
    devices: BTreeSet<String>,
    /// By id, as the places name them.
    cables: BTreeSet<String>,
}

impl Scope {
    /// The pages at the positions `pages`.
    pub fn of_pages(prj: &Project, pages: &[usize]) -> Scope {
        let mut out = Scope::default();
        let mut cables = BTreeSet::new();
        for pg in pages.iter().filter_map(|&i| prj.pages.get(i)) {
            out.pages.insert(pg.id);
            out.devices.extend(pg.symbols.iter().map(|s| s.tag.clone()).filter(|t| !t.is_empty()));
            let drawn = pg.cable_defs.iter().map(|d| &d.cable).chain(pg.wires.iter().map(|w| &w.cable)).chain(pg.conn_defs.iter().map(|d| &d.cable));
            cables.extend(drawn.filter(|t| !t.is_empty()).map(String::as_str));
        }
        out.cables = prj.cables.iter().filter(|c| cables.contains(c.tag.as_str())).map(|c| c.id.to_string()).collect();
        out
    }

    pub(super) fn holds(&self, at: &Place) -> bool {
        match (at.page, at.kind) {
            (Some(page), _) => self.pages.contains(&page),
            (None, "device" | "plc_card") => self.devices.contains(&at.object),
            (None, "cable") => self.cables.contains(&at.object),
            _ => false,
        }
    }
}

/// A translation a run makes: an entry of the dictionary in one language.
#[derive(Clone, Debug, PartialEq)]
pub struct RunLine {
    pub language: String,
    pub text: String,
    pub translation: String,
    /// Made by a translator, not from the system dictionary.
    pub machine: bool,
    /// How many places outside the scope use the text: they are translated too.
    pub elsewhere: usize,
}

/// What a run would write, made without a change of the project.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// The source language of the project the lines are in.
    source: String,
    scope: Option<Scope>,
    pub lines: Vec<RunLine>,
}

impl Run {
    /// The run on the texts in `scope` (none: the whole project) into `langs`, with what the system dictionary has.
    pub fn from_system(prj: &Project, langs: &[String], scope: Option<Scope>) -> Run {
        let within: BTreeSet<String> = used_lines(prj).into_iter().filter(|(_, places)| scope.as_ref().is_none_or(|s| places.iter().any(|at| s.holds(at)))).map(|(l, _)| l).collect();
        let found = system_entries(prj, &within, langs);
        let mut run = Run { source: prj.languages.source.clone(), scope, lines: Vec::new() };
        run.add(prj, found.into_iter().map(|((text, language), translation)| (language, text, translation)), false);
        run
    }

    fn add(&mut self, prj: &Project, lines: impl Iterator<Item = (String, String, String)>, machine: bool) {
        let new: Vec<RunLine> = lines.map(|(language, text, translation)| RunLine { language, text, translation, machine, elsewhere: 0 }).collect();
        let texts: Dictionary = new.iter().map(|l| (l.text.clone(), BTreeMap::new())).collect();
        let mut elsewhere: BTreeMap<String, usize> = BTreeMap::new();
        if let Some(scope) = &self.scope {
            for (line, places) in used_lines(prj) {
                for entry in super::placeholders::entries(&texts, &line) {
                    *elsewhere.entry(entry.to_string()).or_default() += places.iter().filter(|at| !scope.holds(at)).count();
                }
            }
        }
        self.lines.extend(new.into_iter().map(|l| RunLine { elsewhere: elsewhere.get(&l.text).copied().unwrap_or(0), ..l }));
    }

    /// The texts in the scope the run leaves without a translation into `lang`: what a translator is asked for.
    pub fn open(&self, prj: &Project, lang: &str) -> Vec<String> {
        let mut after = prj.clone();
        self.write(&mut after);
        missing_in(&after, lang, self.scope.as_ref())
    }

    /// Adds the answers `made` of a translator into `lang` by text; an empty one or one whose placeholders are not those
    /// of its text is left out.
    pub fn add_machine(&mut self, prj: &Project, lang: &str, made: BTreeMap<String, String>) {
        let made = made.into_iter().filter(|(text, t)| usable(text, t)).map(|(text, t)| (lang.to_string(), text, t.trim().to_string()));
        self.add(prj, made, true);
    }

    /// Writes the translations into the dictionary, those of a translator marked as machine-made; the project may have
    /// changed since: a text that has a translation by now or is used no longer is left out, and so is a language that is
    /// no target any more. Returns how many were written.
    pub fn apply(&self, prj: &mut Project) -> Result<usize, String> {
        if prj.languages.source != self.source {
            return Err(tr("The source language changed meanwhile").to_string());
        }
        Ok(self.write(prj))
    }

    fn write(&self, prj: &mut Project) -> usize {
        let texts: Dictionary = self.lines.iter().map(|l| (l.text.clone(), BTreeMap::new())).collect();
        let used = used_entries(&texts, &source_lines(prj));
        let mut n = 0;
        for l in self.lines.iter().filter(|l| used.contains(&l.text) && prj.languages.targets.contains(&l.language)).collect::<Vec<_>>() {
            if l.machine {
                n += fill(prj, &l.language, &BTreeMap::from([(l.text.clone(), l.translation.clone())])).0;
            } else if prj.languages.lookup(&l.text, &l.language).is_none() {
                set(prj, &l.text, &l.language, &l.translation);
                n += 1;
            }
        }
        n
    }
}

#[cfg(test)]
mod tests;
