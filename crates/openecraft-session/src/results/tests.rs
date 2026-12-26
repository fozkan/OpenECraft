use super::*;
use openecraft_core::analysis::{Analysis, Issue, Severity};
use openecraft_core::ext::Check;
use openecraft_core::fsys::{Fs, MemoryFs};
use openecraft_core::sample::{demo_project, EXAMPLES};
use openecraft_core::settings::{with_levels, Levels};
use openecraft_core::store::cache::Context;
use openecraft_core::store::layout::with_open_cache;
use openecraft_core::store::{ProjectFolderStore, ProjectStore};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

const MANIFEST: &str = "/mem/results-cache/plant/Plant.oecproj";

/// A project folder with a results cache, and checks that count their runs.
struct Folder {
    fs: Fs,
    checks: Vec<Check>,
    runs: Arc<AtomicUsize>,
}

/// What an open did.
struct Open {
    an: Analysis,
    cache: QueryDb,
    /// Page scans made (two for each page, a netlist each).
    scanned: usize,
    /// Checks of [`Folder::checks`] run.
    ran: usize,
    wrote: bool,
}

/// The checks of [`Folder`]: one that reads everything and one that declares its reads, stored
/// both, and one of a plugin, which is not.
const CHECKS: usize = 3;

impl Folder {
    fn new() -> Folder {
        let fs: Fs = Arc::new(MemoryFs::default());
        ProjectFolderStore::create_in(&fs, Path::new(MANIFEST), &demo_project()).unwrap();
        let runs = Arc::new(AtomicUsize::new(0));
        let (all, declared, plugin) = (runs.clone(), runs.clone(), runs.clone());
        let found = |of: &Project| of.parts.iter().take(3).map(|p| openecraft_core::issue!(Severity::Warning, None, "{}: selected part {} is no longer assigned to this device", p.number, p.description)).collect::<Vec<Issue>>();
        let mut whole = Check::declared("all", "All", |_: &Project| (), |_| Vec::new());
        whole.reads = Default::default();
        whole.run = Arc::new(move |prj, _| {
            all.fetch_add(1, Ordering::Relaxed);
            Ok(found(prj))
        });
        let declared = Check::declared("declared", "Declared", |prj| prj.info.name.clone(), move |name| {
            declared.fetch_add(1, Ordering::Relaxed);
            vec![openecraft_core::issue!(Severity::Info, None, "Property arrangement {} is not used", name)]
        });
        let mut foreign = whole.clone();
        foreign.name = "plugin".into();
        foreign.run = Arc::new(move |_, _| {
            plugin.fetch_add(1, Ordering::Relaxed);
            Ok(Vec::new())
        });
        let stored = |c: Check| Check { stored: true, ..c };
        let checks = vec![stored(whole), stored(declared), foreign];
        assert_eq!(checks.len(), CHECKS);
        Folder { fs, checks, runs }
    }

    fn place(&self, build: &str) -> Place {
        with_open_cache(Context::new(b"the user", build), || {
            let store = ProjectFolderStore::open_in(&self.fs, Path::new(MANIFEST)).unwrap();
            store.load().unwrap();
            store.results().unwrap()
        })
    }

    /// The open of `prj` as [`crate::session::Session`] builds it, equal to one without the cache.
    fn open(&self, prj: &Project) -> Open {
        self.open_in(prj, "build")
    }

    fn open_in(&self, prj: &Project, build: &str) -> Open {
        let analyse = |cache: &mut QueryDb| crate::session::analyse(prj, cache, None, Vec::new(), |p, a, q| openecraft_api::run_checks_in(q, &self.checks, p, a), &|_| {});
        let fresh = analyse(&mut QueryDb::default());
        self.runs.store(0, Ordering::Relaxed);
        let mut cache = QueryDb::default();
        let adopted = adopt(self.place(build), prj, &mut cache).unwrap();
        let an = analyse(&mut cache);
        let (scanned, ran) = (cache.scanned(), self.runs.load(Ordering::Relaxed));
        assert_same(&an, &fresh);
        let write = adopted.keep(&mut cache);
        let wrote = write.is_some();
        if let Some(write) = write {
            assert_eq!(write.run(&|| false), Ok(true));
        }
        Open { an, cache, scanned, ran, wrote }
    }
}

fn assert_same(a: &Analysis, b: &Analysis) {
    assert!(a.netlist == b.netlist && a.open == b.open && a.index == b.index && a.connections == b.connections);
    assert!(a.wiring == b.wiring && a.routing == b.routing);
    assert_eq!(a.issues, b.issues);
}

fn schematics(prj: &Project) -> usize {
    prj.pages.iter().filter(|p| prj.analysed(p)).count()
}

fn counts(open: &Open) -> (usize, usize, bool) {
    (open.scanned, open.ran, open.wrote)
}

#[test]
fn a_reopened_project_computes_nothing_of_what_is_kept() {
    let (folder, prj) = (Folder::new(), demo_project());
    let all = 2 * schematics(&prj);
    assert!(all > 2);
    let first = folder.open(&prj);
    assert_eq!(counts(&first), (all, CHECKS, true));
    assert!(!first.an.issues.is_empty());
    let again = folder.open(&prj);
    assert_eq!(counts(&again), (0, 1, false), "the check of the plugin only");
    assert_eq!(again.cache.recomputed("page_scan"), 0);
}

#[test]
fn one_changed_page_is_scanned_alone() {
    let (folder, mut prj) = (Folder::new(), demo_project());
    folder.open(&prj);
    let page = prj.pages.iter().position(|p| prj.analysed(p) && !p.wires.is_empty()).unwrap();
    prj.pages[page].wires.pop();
    // Its findings may be of any page: every check runs.
    assert_eq!(counts(&folder.open(&prj)), (2, CHECKS, true));
    assert_eq!(counts(&folder.open(&prj)), (0, 1, false));
}

#[test]
fn a_changed_part_or_symbol_is_never_taken_from_before() {
    use openecraft_core::symlib::{SymbolLibrary, UserSymbol};
    let (folder, mut prj) = (Folder::new(), demo_project());
    let all = 2 * schematics(&prj);
    let before = folder.open(&prj).an.issues;
    prj.parts[0].description.push_str(" (changed)");
    let changed = folder.open(&prj);
    assert_eq!(counts(&changed), (0, CHECKS, true), "a page scan reads no part");
    assert_ne!(changed.an.issues, before);
    openecraft_core::symlib::merge(&mut prj.symbols, SymbolLibrary { symbols: vec![UserSymbol { name: "new".into(), ..Default::default() }] });
    assert_eq!(counts(&folder.open(&prj)), (all, CHECKS, true), "every page reads the symbols");
}

/// The bottom terminal of a block is on another page than the terminal that stands on it: the
/// scan of the unchanged page reads it, so it is not taken from before.
#[test]
fn a_scan_that_reads_another_page_follows_it() {
    use openecraft_core::model::{Page, PageKind};
    use openecraft_core::strips::{set_level, terminals};
    let (folder, mut prj) = (Folder::new(), demo_project());
    let find = |prj: &Project, label: &str| terminals(prj, "-X1").into_iter().find(|t| t.label == label).unwrap();
    let upper = find(&prj, "2");
    prj.pages[upper.page].symbols[upper.sym].label = "1+".into();
    prj.parts.iter_mut().find(|p| p.number == "GEN.TB-2.5").unwrap().tech_data.push_str("\nLevels: 3");
    let upper = find(&prj, "1+");
    set_level(&mut prj, "-X1", &upper, 2).unwrap();
    prj.normalize();
    let bottom = find(&prj, "1");
    let sym = prj.pages[bottom.page].symbols.remove(bottom.sym);
    let mut page = Page::default();
    (page.id, page.name, page.kind) = (prj.new_id(), "9".into(), PageKind::Schematic);
    page.symbols.push(sym);
    prj.pages.push(page);
    folder.open(&prj);
    assert_eq!(folder.open(&prj).scanned, 0);
    prj.pages.last_mut().unwrap().symbols[0].label = "B".into();
    assert_eq!(folder.open(&prj).scanned, 4, "its page and the page standing on its block");
}

#[test]
fn another_language_setting_or_build_takes_nothing() {
    use openecraft_i18n::{with_lang, Lang};
    let (folder, prj) = (Folder::new(), demo_project());
    let all = 2 * schematics(&prj);
    let miss = (all, CHECKS, true);
    assert_eq!(counts(&with_lang(Lang::En, || folder.open(&prj))), miss);
    assert_eq!(counts(&with_lang(Lang::De, || folder.open(&prj))), miss);
    assert_eq!(counts(&with_lang(Lang::De, || folder.open(&prj))), (0, 1, false));
    let mut levels = Levels::default();
    levels.user.insert("project.min_text_height".into(), "3".into());
    with_lang(Lang::De, || {
        with_levels(levels, || {
            assert_eq!(counts(&folder.open(&prj)), miss);
            assert_eq!(counts(&folder.open(&prj)), (0, 1, false));
            assert_eq!(counts(&folder.open_in(&prj, "next build")), miss);
        });
    });
}

#[test]
fn a_damaged_cache_is_built_again() {
    let (folder, prj) = (Folder::new(), demo_project());
    folder.open(&prj);
    let file = Path::new(MANIFEST).parent().unwrap().join(folder.place("build").file());
    let mut bytes = folder.fs.read(&file).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 1;
    folder.fs.write(&file, &bytes).unwrap();
    assert_eq!(counts(&folder.open(&prj)), (2 * schematics(&prj), CHECKS, true));
    assert_eq!(counts(&folder.open(&prj)), (0, 1, false));
}

/// Results that do not decode (they pass the hash: written by the program) are misses.
#[test]
fn results_that_do_not_read_are_computed() {
    let (folder, prj) = (Folder::new(), demo_project());
    folder.open(&prj);
    let place = folder.place("build");
    let spoilt: Results = place.read().into_keys().map(|name| (name, b"{}".to_vec())).collect();
    assert_eq!(place.write(|| Some(spoilt)).run(&|| false), Ok(true));
    let open = folder.open(&prj);
    assert_eq!((open.scanned, open.ran), (2 * schematics(&prj), CHECKS));
}

/// After an open from the cache, a check that declares its reads runs again only when an edit
/// changes them, as after an open that ran it; what was adopted is not taken for the edit.
#[test]
fn the_findings_taken_follow_the_edits_after_the_open() {
    let (folder, mut prj) = (Folder::new(), demo_project());
    folder.open(&prj);
    let mut cache = folder.open(&prj).cache;
    let mut run = |prj: &Project| {
        folder.runs.store(0, Ordering::Relaxed);
        let an = crate::session::analyse(prj, &mut cache, None, Vec::new(), |p, a, q| openecraft_api::run_checks_in(q, &folder.checks, p, a), &|_| {});
        (folder.runs.load(Ordering::Relaxed), an.issues)
    };
    prj.parts[0].description.push_str(" (changed)");
    let (ran, issues) = run(&prj);
    assert_eq!(ran, 2, "not the one that declares the name");
    assert!(issues.iter().any(|i| i.message().contains("(changed)")));
    prj.info.name = "renamed".into();
    let (ran, issues) = run(&prj);
    assert_eq!(ran, CHECKS);
    assert!(issues.iter().any(|i| i.message().contains("renamed")));
}

/// The built-in checks of the first samples (all of them take minutes): what the cache gives equals a full run, and none runs.
#[test]
fn the_samples_reopen_with_the_findings_of_a_full_run() {
    let mut folder = Folder::new();
    folder.checks = openecraft_api::Plugins::new(Vec::<String>::new()).checks().cloned().collect();
    assert!(folder.checks.iter().filter(|c| c.stored).count() > 40);
    let mut found = 0;
    for sample in EXAMPLES.iter().take(5) {
        let prj = (sample.build)();
        folder.open(&prj);
        let kept = folder.place("build").read();
        for check in folder.checks.iter().filter(|c| c.stored && c.runs(&prj)) {
            assert!(kept.keys().any(|name| name.starts_with("check/") && name.ends_with(&format!("/{}", check.name))), "{}: the findings of {} do not read back", sample.key, check.name);
        }
        let open = folder.open(&prj);
        assert_eq!((open.scanned, open.wrote), (0, false), "{}", sample.key);
        found += open.an.issues.len();
    }
    assert!(found > 0);
}
