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
        let write = adopted.keep(&mut cache, scanned);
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

/// What git or another program does to the files between two opens is found by the content of the project: a page
/// changed is scanned alone, and one changed back is not taken from a cache that holds the other state.
#[test]
fn a_page_changed_in_the_files_by_another_program_is_scanned_again() {
    let folder = Folder::new();
    let load = || ProjectFolderStore::open_in(&folder.fs, Path::new(MANIFEST)).unwrap().load().unwrap().project;
    // Another program, without the caches: it writes the files only.
    let change = |edit: &dyn Fn(&mut Project)| {
        let mut store = ProjectFolderStore::open_in(&folder.fs, Path::new(MANIFEST)).unwrap();
        let mut prj = store.load().unwrap().project;
        edit(&mut prj);
        store.save(&prj).unwrap();
    };
    folder.open(&load());
    assert_eq!(folder.open(&load()).scanned, 0);
    let page = load().pages.iter().position(|p| !p.wires.is_empty()).unwrap();
    let wire = load().pages[page].wires.last().unwrap().clone();
    change(&|prj| drop(prj.pages[page].wires.pop()));
    assert_eq!(counts(&folder.open(&load())), (2, CHECKS, true));
    change(&|prj| prj.pages[page].wires.push(wire.clone()));
    assert_eq!(counts(&folder.open(&load())), (2, CHECKS, true), "the cache holds the state between");
    assert_eq!(counts(&folder.open(&load())), (0, 1, false));
}

/// Two programs with the folder open, each with a state of its own: the last write is the cache, and
/// each takes from it what is of its own state only.
#[test]
fn two_programs_never_take_the_results_of_each_other() {
    let (folder, one) = (Folder::new(), demo_project());
    let mut two = one.clone();
    let page = two.pages.iter().position(|p| two.analysed(p) && !p.wires.is_empty()).unwrap();
    two.pages[page].wires.pop();
    two.parts[0].description.push_str(" (two)");
    folder.open(&one);
    for prj in [&two, &one, &two] {
        assert_eq!(counts(&folder.open(prj)), (2, CHECKS, true));
    }
    // Both began on the same cache and write one after the other.
    let (mut a, mut b) = (QueryDb::default(), QueryDb::default());
    let (first, second) = (adopt(folder.place("build"), &one, &mut a).unwrap(), adopt(folder.place("build"), &two, &mut b).unwrap());
    let run = |prj: &Project, cache: &mut QueryDb| crate::session::analyse(prj, cache, None, Vec::new(), |p, a, q| openecraft_api::run_checks_in(q, &folder.checks, p, a), &|_| {});
    run(&one, &mut a);
    run(&two, &mut b);
    let scanned = b.scanned();
    assert!(second.keep(&mut b, scanned).is_none(), "the cache is of the second");
    let scanned = a.scanned();
    assert_eq!(first.keep(&mut a, scanned).unwrap().run(&|| false), Ok(true));
    assert_eq!(counts(&folder.open(&one)), (0, 1, false));
    assert_eq!(counts(&folder.open(&two)), (2, CHECKS, true));
}

/// After any edit the results are those of a build without the cache ([`Folder::open_in`] compares), with
/// the built-in checks and the results of the state before in the cache.
#[test]
fn random_edits_between_opens_give_the_results_of_a_full_run() {
    let mut folder = Folder::new();
    folder.checks = openecraft_api::Plugins::new(Vec::<String>::new()).checks().cloned().collect();
    let mut prj = demo_project();
    folder.open(&prj);
    let mut state = 0x9e37_79b9_u64;
    let mut random = |n: usize| {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize % n.max(1)
    };
    for round in 0..16 {
        let drawn: Vec<usize> = (0..prj.pages.len()).filter(|i| prj.analysed(&prj.pages[*i]) && !prj.pages[*i].wires.is_empty() && !prj.pages[*i].symbols.is_empty()).collect();
        let page = drawn[random(drawn.len())];
        let (wire, symbol, part) = (random(prj.pages[page].wires.len()), random(prj.pages[page].symbols.len()), random(prj.parts.len()));
        let edited_page = round % 8 < 4;
        match round % 8 {
            0 => drop(prj.pages[page].wires.remove(wire)),
            1 => prj.pages[page].symbols[symbol].pos.x += 5.0,
            2 => prj.pages[page].symbols[symbol].tag.push('9'),
            3 => drop(prj.pages[page].symbols.remove(symbol)),
            4 => drop(prj.parts.remove(part)),
            5 => prj.electrical.conditions.ambient += 5.0,
            6 => {
                let tag = prj.devices.keys().nth(symbol).unwrap().clone();
                prj.devices.remove(tag.as_str());
            }
            _ => prj.xref.hide_contact_image ^= true,
        }
        let open = folder.open(&prj);
        assert!(open.wrote && if edited_page { open.scanned > 0 } else { open.scanned == 0 }, "round {round}: {}", open.scanned);
        assert_eq!((folder.open(&prj).scanned, folder.open(&prj).wrote), (0, false), "round {round}");
    }
}

/// The checks of the simulation read the device models of the plugins: their findings are kept while those are the
/// built-in ones, and neither taken nor kept while a plugin gives one.
#[test]
fn the_findings_of_the_simulation_are_kept_with_the_built_in_models_only() {
    use openecraft_api::{Info, Origin, Plugin, Plugins, Registry};
    use openecraft_core::simulation::models::Model;
    struct Silent;
    impl Plugin for Silent {
        fn info(&self) -> Info {
            Info { id: "silent".into(), name: "Silent".into(), version: String::new(), description: "".into() }
        }
        fn register(&self, reg: &mut Registry) -> Result<(), String> {
            reg.device_model(Model::new("silent", "Silent", |_, _, _| None));
            Ok(())
        }
    }
    let (mut folder, mut prj) = (Folder::new(), demo_project());
    // Something is found with the built-in models: no device of this name.
    prj.simulation.motions.push(openecraft_core::model::simulation::Motion { name: "M".into(), forward: vec!["-NONE".into()], ..Default::default() });
    let mut plugins = Plugins::new(Vec::<String>::new());
    let simulation = |plugins: &Plugins| plugins.checks().filter(|c| c.name.starts_with("simulation_")).cloned().collect::<Vec<Check>>();
    let kept = |folder: &Folder| folder.place("build").read().keys().filter(|name| name.contains("/simulation_")).count();
    folder.checks = simulation(&plugins);
    assert_eq!(folder.checks.len(), 3);
    let mut first = folder.open(&prj);
    assert_eq!((first.cache.checks_mut().recomputed(), kept(&folder)), (3, 3));
    assert_eq!(folder.open(&prj).cache.checks_mut().recomputed(), 0);
    plugins.add(&Silent, Origin::External("silent".into())).unwrap();
    folder.checks = simulation(&plugins);
    let mut other = folder.open(&prj);
    assert_eq!((other.cache.checks_mut().recomputed(), kept(&folder)), (3, 3), "not taken, and nothing new to write");
    prj.info.name.push('x');
    assert_eq!(folder.open(&prj).cache.checks_mut().recomputed(), 3);
    // Without the plugin the models are those of the build again: what was found with its model was not kept.
    plugins.set_enabled("silent", false);
    folder.checks = simulation(&plugins);
    assert_eq!(folder.open(&prj).cache.checks_mut().recomputed(), 3);
    assert_eq!(folder.open(&prj).cache.checks_mut().recomputed(), 0);
}

/// A check that names what it is made of, as those of a WASM plugin do, runs again only for another content of
/// what it reads, whatever else changed between the opens, and never with the settings of another open.
#[test]
fn findings_named_by_their_content_outlive_other_changes_of_the_project() {
    use openecraft_core::ext::Reads;
    use openecraft_core::report_queries::Area;
    use openecraft_i18n::{with_lang, Lang};
    let (mut folder, mut prj) = (Folder::new(), demo_project());
    let runs = folder.runs.clone();
    let mut check = Check::reading("module", "Module", &[Area::Parts], move |rd| {
        runs.fetch_add(1, Ordering::Relaxed);
        Ok(vec![Issue::plain(Severity::Info, format!("{} parts", rd.view(&[Area::Parts]).parts.len()), None)])
    });
    let Reads::Declared(declared) = &mut check.reads else { unreachable!() };
    declared.content = Some(Arc::new(|rd| openecraft_core::store::results::content_key(&rd.view(&[Area::Parts]), true, &"module")));
    folder.checks = vec![check];
    let open = |prj: &Project| {
        let open = folder.open(prj);
        (open.ran, open.wrote)
    };
    assert_eq!(open(&prj), (1, true));
    assert_eq!(open(&prj), (0, false));
    prj.info.name.push('x');
    prj.pages.pop();
    assert_eq!(open(&prj).0, 0, "it reads neither");
    prj.parts.pop();
    assert_eq!(open(&prj), (1, true));
    assert_eq!(open(&prj), (0, false));
    let other = if openecraft_i18n::lang() == Lang::De { Lang::En } else { Lang::De };
    assert_eq!(with_lang(other, || open(&prj)).0, 1);
}
