//! The views a session keeps (roadmap 2.41, `docs/roadmap/plans/2-41-views.md`): the rows of each
//! view asked for, brought up to date only when it is asked for again ([`Session::view`]), so a view
//! no pane shows costs nothing. A local view ([`openecraft_view::is_local`]) evaluates again only
//! the rows of the devices that changed: the tags the index names ([`IndexDb::changed_tags`]) and
//! the rows of the device table the history names ([`ChangeSet::devices`]). A view of devices
//! whose rows read only their own devices as their formats ran ([`ViewRows::own_reads`]) evaluates
//! again those and the rows of the devices on the pages that changed, as long as nothing beyond
//! the pages and the device table changed and no page counts its columns on from those before it
//! (the place of a device); any other view evaluates all its rows once after a
//! change, and so does every view that is not local after a change of the language. A view of the
//! analysis (the numbering units, the PLC channels, the plug pins,
//! [`openecraft_view::needs_analysis`]) is built once per analysis, whatever changed; a view of the
//! messages again when the messages, the project or the language changed, since a check run of a
//! part of the project changes the messages of the same analysis; a view of what is not placed also
//! when the parts database given changed.
//!
//! [`Session::view`]: crate::session::Session::view
//! [`IndexDb::changed_tags`]: openecraft_core::index::IndexDb::changed_tags

use openecraft_core::analysis::Analysis;
use openecraft_core::changes::{ChangeSet, Input};
use openecraft_core::forms::{ReportRoot, ViewDef};
use openecraft_core::index::Index;
use openecraft_core::issue::Issue;
use openecraft_core::model::Project;
use openecraft_core::parts::PartsDb;
use openecraft_view::{is_local, needs_analysis, rows_with, update_rows, updates_by_device, ViewRows};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A view as last brought up to date.
struct Kept {
    def: ViewDef,
    rows: ViewRows,
    /// The history revision of the update.
    rev: u64,
    /// The tags the index changed since; `None`: any.
    stale: Option<BTreeSet<String>>,
    /// What the ops open at the update changed: dropped or committed, they change it again.
    open: ChangeSet,
    /// The id of the analysis of the update ([`Analysis::id`]).
    analysis: u64,
    /// The language the rows were evaluated in.
    lang: openecraft_i18n::Lang,
    /// The messages of a view of messages and the language they were read in.
    issues: Option<(Vec<Issue>, openecraft_i18n::Lang)>,
    /// The tags on each page by its id, kept for a view whose rows read only their own devices: a
    /// symbol removed from a page changes its device without changing the index.
    on_pages: HashMap<u64, BTreeSet<String>>,
    /// The parts database given.
    parts: Option<PartsDb>,
}

/// The views of a session by name.
#[derive(Default)]
pub(crate) struct Views {
    kept: BTreeMap<String, Kept>,
    /// The rows evaluated, for tests and benchmarks.
    evaluated: usize,
}

impl Views {
    /// The index was built again, changing `tags` (`None`: any).
    pub(crate) fn index_changed(&mut self, tags: Option<&BTreeSet<String>>) {
        for k in self.kept.values_mut() {
            match (&mut k.stale, tags) {
                (Some(stale), Some(tags)) => stale.extend(tags.iter().cloned()),
                (stale, _) => *stale = None,
            }
        }
    }

    /// The rows of `def` for `prj`, its index `idx` and its analysis `an` at history revision `rev`.
    /// `since` gives the changes of the history after a revision, `open` those of the ops not
    /// committed yet; `checks` the titles of the checks by name, asked for only when the rows of a
    /// view of messages are made; `parts` is the parts database ([`openecraft_view::ViewParams::parts`]).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn rows(&mut self, prj: &Project, idx: &Index, an: &Analysis, checks: impl FnOnce() -> HashMap<String, String>, def: ViewDef, parts: Option<&PartsDb>, rev: u64, since: impl FnOnce(u64) -> ChangeSet, open: ChangeSet) -> Result<&ViewRows, String> {
        let name = def.name.clone();
        let lang = openecraft_i18n::lang();
        let read = (def.root == ReportRoot::Issue).then(openecraft_i18n::lang);
        let tags = match self.kept.get_mut(&name).filter(|k| k.def == def) {
            Some(k) if k.parts.as_ref() != parts => None,
            Some(k) if def.root == ReportRoot::Issue => k.issues.as_ref().filter(|(issues, lang)| k.rev == rev && k.open == open && *issues == an.issues && Some(*lang) == read).map(|_| BTreeSet::new()),
            // Every empty analysis (a project opened, a build after pages or devices changed) has the ID 0.
            Some(k) if needs_analysis(&def) => (k.analysis == an.id && (an.id != 0 || (k.rev == rev && k.open == open))).then(BTreeSet::new),
            Some(k) => {
                let mut changed = since(k.rev);
                changed.extend(&k.open);
                changed.extend(&open);
                (k.rev, k.open) = (rev, open.clone());
                let stale = k.stale.replace(BTreeSet::new());
                let translated = std::mem::replace(&mut k.lang, lang) != lang;
                if is_local(&def) {
                    local_tags(prj, idx, &k.rows, stale, &changed)
                } else if translated {
                    None
                } else if updates_by_device(&def, &k.rows) {
                    page_tags(prj, idx, &k.rows, stale, &changed, &mut k.on_pages)
                } else {
                    stale.filter(|s| s.is_empty() && changed.is_empty())
                }
            }
            None => None,
        };
        match tags {
            Some(tags) if tags.is_empty() => {}
            Some(tags) => {
                let k = self.kept.get_mut(&name).expect("kept above");
                self.evaluated += update_rows(prj, idx, &k.def, &mut k.rows, &tags);
            }
            None => {
                // A large parts database is copied only when it changed.
                let kept_parts = self.kept.get_mut(&name).and_then(|k| k.parts.take()).filter(|p| Some(p) == parts).or_else(|| parts.cloned());
                let checks = if def.root == ReportRoot::Issue { checks() } else { HashMap::new() };
                let rows = rows_with(prj, idx, Some(an), &checks, parts, &def).inspect_err(|_| {
                    self.kept.remove(&name);
                })?;
                self.evaluated += match def.root {
                    ReportRoot::Page => prj.pages.len(),
                    ReportRoot::Cable => prj.cables.len(),
                    ReportRoot::WireUnit | ReportRoot::Issue | ReportRoot::Comment | ReportRoot::PlcPoint | ReportRoot::StripTerminal | ReportRoot::PlugContact | ReportRoot::PlugSide | ReportRoot::Unplaced | ReportRoot::HarnessItem => rows.rows.len(),
                    _ => idx.devices.len() + openecraft_core::unplaced::devices(prj, idx).len(),
                };
                let issues = read.map(|lang| (an.issues.clone(), lang));
                let on_pages = if !is_local(&def) && updates_by_device(&def, &rows) { prj.pages.iter().map(|p| (p.id, tags_on(p))).collect() } else { HashMap::new() };
                self.kept.insert(name.clone(), Kept { def, rows, rev, stale: Some(BTreeSet::new()), open, analysis: an.id, lang, issues, on_pages, parts: kept_parts });
            }
        }
        Ok(&self.kept[&name].rows)
    }

    /// The parts database the rows of the view `name` were made with.
    pub(crate) fn parts(&self, name: &str) -> Option<&PartsDb> {
        self.kept.get(name)?.parts.as_ref()
    }

    /// The rows evaluated so far by all views.
    pub(crate) fn evaluated(&self) -> usize {
        self.evaluated
    }
}

/// The tags whose rows a local view evaluates again: those the index changed (`stale`) and those
/// whose row of the device table changed; `None`: all, when either is not known or the parts of
/// the project (the types of the devices) changed.
fn local_tags(prj: &Project, idx: &Index, rows: &ViewRows, stale: Option<BTreeSet<String>>, changed: &ChangeSet) -> Option<BTreeSet<String>> {
    let mut tags = stale?;
    if changed.contains(Input::All) || changed.contains(Input::Area("parts")) {
        return None;
    }
    let devices = changed.devices()?;
    if !devices.is_empty() {
        // Also the devices without a symbol, and those listed whose row is gone.
        let listed = rows.rows.iter().filter_map(|r| if let openecraft_core::properties::Object::Device(t) = &r.object { Some(t) } else { None });
        let mut all: BTreeSet<&String> = idx.devices.keys().chain(prj.devices.keys()).chain(listed).collect();
        // shortcut: hashes every tag of the project to find the rows named, upgrade when a profile shows it.
        all.retain(|t| matches!(Input::device(t), Input::Device(h) if devices.contains(&h)));
        tags.extend(all.into_iter().cloned());
    }
    Some(tags)
}

/// The tags of the symbols on a page.
fn tags_on(page: &openecraft_core::model::Page) -> BTreeSet<String> {
    page.symbols.iter().filter(|s| !s.tag.is_empty()).map(|s| s.tag.clone()).collect()
}

/// The tags whose rows a view of rows that read only their own devices evaluates again: those of
/// [`local_tags`] and the tags on the pages that changed, before (`on_pages`, brought up to date)
/// and after; `None`: all, when anything beyond the pages and the device table changed (the list of
/// pages, the library, the parts, the side tables), or a page while the columns of the pages count
/// on, since the place of a device then depends on the pages before its own.
fn page_tags(prj: &Project, idx: &Index, rows: &ViewRows, stale: Option<BTreeSet<String>>, changed: &ChangeSet, on_pages: &mut HashMap<u64, BTreeSet<String>>) -> Option<BTreeSet<String>> {
    if changed.iter().any(|i| !matches!(i, Input::Page(_) | Input::Device(_) | Input::Record("devices", _) | Input::Area("devices" | "names"))) {
        return None;
    }
    let mut tags = local_tags(prj, idx, rows, stale, changed)?;
    let pages: Vec<u64> = changed.iter().filter_map(|i| if let Input::Page(id) = i { Some(id) } else { None }).collect();
    if !pages.is_empty() && openecraft_core::frame::columns_count_on(prj) {
        return None;
    }
    for id in pages {
        let now = prj.pages.iter().find(|p| p.id == id).map(tags_on).unwrap_or_default();
        tags.extend(on_pages.remove(&id).into_iter().flatten().chain(now.iter().cloned()));
        on_pages.insert(id, now);
    }
    Some(tags)
}

#[cfg(test)]
mod tests;
