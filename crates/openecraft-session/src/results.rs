//! What the analysis of an opened project takes from the results cache of its folder
//! (`openecraft_core::store::results`, roadmap 2.11) and keeps there:
//!
//! - the scans of each page for the netlists, by the page and the symbols of the project: a
//!   page changed since the last open is the only one scanned again;
//! - the findings of the built-in checks (`Check::stored`), by the whole project: most of the
//!   time of an open. A check reads what it likes of the project and its analysis, so any
//!   change of the project runs them again;
//! - the findings of the checks of WASM plugins (`Declared::content`, roadmap 2.13), by the hash of
//!   the module and the content of what it is sent: it can read nothing else, so a change of something
//!   it does not read asks it nothing.
//!
//! The language, the settings and the dictionary of this computer are part of all these names; the
//! cache itself fits one build only. The open writes them, and the close those of the project as
//! the session left it in its folder ([`Later`]). The page index is not kept: hashing the page
//! costs what building its entries does. The connections, the wiring and the routing are not kept
//! either.

use crate::worker::{read_issues, write_issues};
use openecraft_core::analysis::{Issue, QueryDb};
use openecraft_core::ext::Findings;
use openecraft_core::model::Project;
use openecraft_core::storage::stamps;
use openecraft_core::store::cache::Write;
use openecraft_core::store::layout::FolderGraphics;
use openecraft_core::store::results::{Keys, Place, Results, CONTENT};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The results of a project adopted from its folder, until the analysis is built.
pub(crate) struct Adopted {
    place: Place,
    around: String,
    keys: Keys,
    kept: Results,
}

/// What the results read besides the project.
pub(crate) fn around() -> String {
    openecraft_core::translation::with_system(|dictionary| format!("{:?}", (openecraft_i18n::lang().code(), openecraft_core::settings::installed(), dictionary)))
}

fn scan(page: &str) -> String {
    format!("scan/{page}")
}

fn checks(project: &str) -> String {
    format!("check/{project}/")
}

fn content(around: &str) -> String {
    format!("{CONTENT}{}/", stamps::hash(around.as_bytes()))
}

/// Gives the queries of `cache` the results kept at `place` that are those of `prj`, for the
/// next analysis of `prj` and its checks. None for a project without keys: nothing is taken or kept.
pub(crate) fn adopt(place: Place, prj: &Project, cache: &mut QueryDb) -> Option<Adopted> {
    let around = around();
    let keys = Keys::of(prj, &around)?;
    let kept = place.read();
    let scans: Vec<Option<&[u8]>> = keys.pages.iter().map(|page| kept.get(&scan(page)).map(Vec::as_slice)).collect();
    if scans.iter().any(Option::is_some) {
        cache.net_queries_mut().adopt_scans(prj, &scans);
    }
    let below = |prefix: String| kept.iter().filter_map(|(name, bytes)| Some((name.strip_prefix(&prefix)?.to_string(), read_issues(std::str::from_utf8(bytes).ok()?).ok()?))).collect();
    cache.checks_mut().adopt(Findings { checks: below(checks(&keys.project)), content: below(content(&around)) });
    Some(Adopted { place, around, keys, kept })
}

impl Adopted {
    /// The write of the results of the analysis built in `cache`, when they are not those kept;
    /// none either when a setting changed while it was built. `scanned`: pages the build of the open scanned.
    pub(crate) fn keep(self, cache: &mut QueryDb, scanned: usize) -> Option<Write> {
        let found = cache.checks_mut().take_found();
        if around() != self.around {
            return None;
        }
        let (by_check, by_content) = (checks(&self.keys.project), content(&self.around));
        let held = |prefix: &str, name: &String| self.kept.contains_key(&format!("{prefix}{name}"));
        if scanned == 0 && found.checks.keys().all(|name| held(&by_check, name)) && found.content.keys().all(|name| held(&by_content, name)) {
            // Everything was taken from the cache.
            return None;
        }
        let results = collect(&self.keys, cache, Texts::of(&found, &self.around));
        (results != self.kept).then(|| self.place.write(move || Some(results)))
    }
}

/// Findings as they are kept. Only what reads back as it was found: a text that is not in the catalog
/// does not.
struct Texts {
    /// By check.
    checks: Vec<(String, Vec<u8>)>,
    /// By their name in the cache.
    content: Vec<(String, Vec<u8>)>,
}

impl Texts {
    fn of(found: &Findings, around: &str) -> Texts {
        let written = |issues: &Vec<Issue>| write_issues(issues).ok().filter(|text| read_issues(text).is_ok_and(|read| read == *issues));
        let texts = |prefix: &str, found: &BTreeMap<String, Vec<Issue>>| found.iter().filter_map(|(name, issues)| Some((format!("{prefix}{name}"), written(issues)?.into_bytes()))).collect();
        Texts { checks: texts("", &found.checks), content: texts(&content(around), &found.content) }
    }
}

/// The results of the project of `keys`, the one `cache` was last asked about.
fn collect(keys: &Keys, cache: &mut QueryDb, found: Texts) -> Results {
    let prefix = checks(&keys.project);
    let scans = keys.pages.iter().zip(cache.net_queries_mut().scans()).filter_map(|(page, bytes)| Some((scan(page), bytes?)));
    scans.chain(found.checks.into_iter().map(|(check, text)| (format!("{prefix}{check}"), text))).chain(found.content).collect()
}

/// What a session keeps to write the results of its project when it leaves the folder: the
/// findings of the last run of its checks.
#[derive(Default)]
pub(crate) struct Later {
    /// [`around`] as it was in every run of the checks since the open; none once it changed: the
    /// queries may hold a finding made before, which must not get the name of the settings of now.
    around: Option<String>,
    /// What the checks found in the committed project of a history revision.
    found: Option<(u64, Findings)>,
}

/// A run of the checks that notes what it finds ([`watch`]).
pub(crate) struct Watch(String);

/// What a run of the checks found, for [`Later::checked`].
pub(crate) struct Noted {
    around: Option<String>,
    found: Option<Findings>,
}

/// Has the next run of the checks on `cache` note what it finds.
pub(crate) fn watch(cache: &mut QueryDb) -> Watch {
    cache.checks_mut().adopt(Findings::default());
    Watch(around())
}

impl Watch {
    /// The run is over. `whole`: it was on the committed project and the analysis a reopen
    /// builds, not on an edit still open or with the 3D routing of an earlier state.
    pub(crate) fn end(self, cache: &mut QueryDb, whole: bool) -> Noted {
        let found = cache.checks_mut().take_found();
        let same = self.0 == around();
        Noted { around: same.then_some(self.0), found: (same && whole).then_some(found) }
    }
}

impl Later {
    /// A project was opened and analysed with `around` (none: it changed meanwhile).
    pub(crate) fn opened(around: Option<String>) -> Later {
        Later { around, found: None }
    }

    /// The analysis is built anew: the findings are of the one before.
    pub(crate) fn rebuilt(&mut self) {
        self.found = None;
    }

    pub(crate) fn checked(&mut self, rev: u64, run: Noted) {
        if run.around != self.around {
            self.around = None;
        }
        self.found = run.found.filter(|_| self.around.is_some()).map(|found| (rev, found));
    }

    /// The findings are those of the revision `rev`.
    pub(crate) fn holds(&self, rev: u64) -> bool {
        self.found.as_ref().is_some_and(|(of, _)| *of == rev)
    }

    /// The write of the results of `prj`, the committed project of the findings, which the folder
    /// of `place` and `drawings` holds; `cache` was last asked about it. None without findings.
    pub(crate) fn write(&self, place: Place, mut prj: Project, mut cache: QueryDb, drawings: Arc<FolderGraphics>) -> Option<Write> {
        let around = self.around.clone()?;
        let found = Texts::of(&self.found.as_ref()?.1, &around);
        Some(place.write(move || {
            // An edited drawing is still in memory: named by its file, as the next open reads it.
            prj.bind_graphics(&drawings.binder(&|_| true));
            Some(collect(&Keys::of(&prj, &around)?, &mut cache, found))
        }))
    }
}

#[cfg(test)]
mod tests;
