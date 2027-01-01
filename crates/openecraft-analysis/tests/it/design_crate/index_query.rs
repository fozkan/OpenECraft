use openecraft_core::index::query::*;
// uses of the module
use openecraft_core::changes::ChangeSet;
use openecraft_core::index::Index;
use openecraft_core::model::{PageKind, Project};
use openecraft_core::sample;

fn assert_same(prj: &Project, idx: &Index, what: &str) {
    let old = Index::build(prj);
    assert_eq!(old, *idx, "{what}: merged index differs from Index::build");
    // Same order too, not only the same content.
    assert_eq!(format!("{old:?}"), format!("{idx:?}"), "{what}");
}

#[test]
fn merged_index_equals_the_legacy_build_on_all_samples() {
    let mut projects: Vec<(String, Project)> = sample::EXAMPLES.iter().map(|e| (e.key.to_string(), (e.build)())).collect();
    projects.push(("demo".into(), sample::demo_project()));
    for (name, prj) in projects {
        assert_same(&prj, &IndexDb::default().build(&prj), &name);
    }
}

#[test]
fn a_page_with_a_missing_id_still_gets_an_index() {
    let mut prj = sample::demo_project();
    for p in &mut prj.pages {
        p.id = 0;
    }
    let mut db = IndexDb::default();
    assert_same(&prj, &db.build(&prj), "ids missing");
    prj.pages.swap(0, 1);
    assert_same(&prj, &db.build(&prj), "pages swapped");
}

#[test]
fn an_unchanged_project_recomputes_nothing_and_an_unrelated_edit_too() {
    let mut prj = sample::bench_project(20, 1);
    let mut db = IndexDb::default();
    db.build(&prj);
    let (pages, merged) = (db.recomputed("page_index"), db.merges());
    assert_eq!((pages, merged), (prj.pages.len(), 1));
    assert_eq!(db.changed_tags(), None, "the first build merges all");
    prj.info.name = "Renamed".into();
    db.build(&prj);
    assert_eq!((db.recomputed("page_index"), db.merges()), (pages, merged));
    assert_eq!(db.changed_tags(), Some(&std::collections::BTreeSet::new()));
}

#[test]
fn an_edit_recomputes_its_page_and_early_cut_off_spares_the_merge() {
    let mut prj = sample::bench_project(20, 1);
    let mut db = IndexDb::default();
    db.build(&prj);
    let (pages, merged) = (db.recomputed("page_index"), db.merges());
    // The title is not part of the index: the page is read again, its result is equal.
    prj.pages[5].description = "other".into();
    db.build(&prj);
    assert_eq!(db.recomputed("page_index"), pages + 1);
    assert_eq!(db.merges(), merged);
    assert!(db.changed_tags().is_some_and(|t| t.is_empty()));
}

#[test]
fn renaming_a_device_tag_recomputes_the_pages_holding_it_only() {
    let mut prj = sample::demo_project();
    let mut db = IndexDb::default();
    db.build(&prj);
    let tag = Index::build(&prj).devices.iter().max_by_key(|(_, d)| d.mains.iter().chain(&d.auxs).map(|l| l.page).collect::<std::collections::BTreeSet<_>>().len()).map(|(t, _)| t.clone()).unwrap();
    let mut held = 0;
    for page in &mut prj.pages {
        let mut here = false;
        for s in page.symbols.iter_mut().filter(|s| s.tag == tag) {
            s.tag = "ZZ99".into();
            here = true;
        }
        held += usize::from(here);
    }
    assert!(held >= 1 && held < prj.pages.len());
    let (pages, merged) = (db.recomputed("page_index"), db.merges());
    let idx = db.build(&prj);
    assert_eq!(db.recomputed("page_index") - pages, held);
    assert_eq!(db.merges(), merged, "the merge is patched");
    assert!(idx.devices.contains_key("ZZ99") && !idx.devices.contains_key(&tag));
    assert_eq!(db.changed_tags(), Some(&[tag, "ZZ99".to_string()].into_iter().collect()));
    assert_same(&prj, &idx, "renamed");
}

#[test]
fn edits_keep_the_result_equal_to_a_full_build() {
    let mut prj = sample::bench_project(12, 3);
    let mut db = IndexDb::default();
    db.build(&prj);
    prj.pages.remove(4);
    assert_same(&prj, &db.build(&prj), "page removed");
    let moved = prj.pages.remove(2);
    prj.pages.push(moved);
    assert_same(&prj, &db.build(&prj), "page moved");
    let s = prj.pages[3].symbols.iter().position(|s| !s.tag.is_empty()).unwrap();
    prj.pages[3].symbols.remove(s);
    assert_same(&prj, &db.build(&prj), "symbol removed");
    // A cloned database is a snapshot: same results, nothing computed again.
    let (pages, merged) = (db.recomputed("page_index"), db.merges());
    let mut copy = db.clone();
    assert_same(&prj, &copy.build(&prj), "clone");
    assert_eq!((copy.recomputed("page_index"), copy.merges()), (pages, merged));
}

#[test]
fn a_star_source_set_and_taken_back_is_patched_into_the_index() {
    let mut prj = sample::demo_project();
    let mut db = IndexDb::default();
    let idx = db.build(&prj);
    assert!(idx.star_sources.is_empty());
    let (name, at) = idx.interruptions.iter().find(|(_, l)| l.len() > 1).map(|(n, l)| (n.clone(), l[1])).unwrap();
    let set = |prj: &mut Project, value: &str| openecraft_core::properties::put(prj, &openecraft_core::properties::Object::Function(at.sym_id), openecraft_core::references::STAR_PROPERTY, value);
    let merged = db.merges();
    set(&mut prj, "true");
    let idx = db.build(&prj);
    assert_same(&prj, &idx, "source set");
    assert_eq!(idx.star_sources.get(&name), Some(&vec![at]));
    set(&mut prj, "");
    let idx = db.build(&prj);
    assert_same(&prj, &idx, "source taken back");
    assert!(idx.star_sources.is_empty() && db.merges() == merged);
}

/// Roadmap 1.4: a drag has an index built in every frame, which copies the one before only while it is held.
#[test]
fn an_edit_writes_into_the_index_given_up_and_leaves_one_still_held_alone() {
    let mut prj = sample::bench_project(20, 1);
    let mut db = IndexDb::default();
    let place = |idx: &Index| (std::ptr::from_ref(&*idx.devices), std::ptr::from_ref(&*idx.interruptions));
    let idx = db.build(&prj);
    let first = place(&idx);
    drop(idx);
    let page = prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag.starts_with("-K"))).unwrap();
    let at = prj.pages[page].symbols.iter().position(|s| s.tag.starts_with("-K")).unwrap();
    for step in 1..4 {
        prj.pages[page].symbols[at].pos.x += 4.0;
        let idx = db.build(&prj);
        assert_same(&prj, &idx, "moved");
        assert_eq!(place(&idx), first, "step {step} copied the index");
    }
    // One that is held stays as it was built.
    let (held, before) = (db.build(&prj), Index::build(&prj));
    prj.pages[page].symbols[at].tag = "-K999".into();
    let idx = db.build(&prj);
    assert_same(&prj, &idx, "renamed");
    assert_eq!(held, before);
    assert_ne!(held, idx);
}

#[test]
fn the_analysis_takes_its_index_from_the_queries() {
    let prj = sample::demo_project();
    let mut cache = openecraft_core::analysis::QueryDb::default();
    let an = cache.analyse(&prj);
    assert_same(&prj, &an.index, "analysis");
    let again = cache.analyse(&prj);
    assert_same(&prj, &again.index, "second analysis");
}

fn fresh_entries(prj: &Project) -> (usize, usize) {
    let mut db = IndexDb::default();
    db.build(prj);
    db.entries()
}

#[test]
fn removed_pages_take_their_inputs_and_results_along() {
    let mut prj = sample::bench_project(30, 1);
    let mut db = IndexDb::default();
    db.build(&prj);
    let before = db.entries();
    assert_eq!(before, (31, 30), "symbols and a page each; a result per page");
    prj.pages.drain(3..13);
    assert_same(&prj, &db.build(&prj), "removed");
    assert_eq!(db.entries(), (21, 20));
    assert_eq!(db.entries(), fresh_entries(&prj));
    // Keys by position (ids missing) replace the keys by id: none of those stays.
    for p in &mut prj.pages {
        p.id = 0;
    }
    assert_same(&prj, &db.build(&prj), "ids missing");
    assert_eq!(db.entries(), fresh_entries(&prj));
    prj.pages.truncate(5);
    assert_same(&prj, &db.build(&prj), "fewer by position");
    assert_eq!(db.entries(), (6, 5));
}

#[test]
fn a_page_that_comes_back_under_its_key_is_indexed_from_its_new_content() {
    let mut prj = sample::bench_project(12, 3);
    let mut db = IndexDb::default();
    db.build(&prj);
    let page = prj.pages.remove(4);
    assert_same(&prj, &db.build(&prj), "removed");
    let mut back = prj.pages[6].clone();
    back.id = page.id;
    for s in &mut back.symbols {
        if !s.tag.is_empty() {
            s.tag.push_str("-NEW");
        }
    }
    prj.pages.insert(4, back);
    let ran = db.recomputed("page_index");
    assert_same(&prj, &db.build(&prj), "back with other content");
    assert_eq!(db.recomputed("page_index"), ran + 1);
}

#[test]
fn a_project_replaced_by_a_smaller_one_keeps_nothing_of_the_old_pages() {
    let mut db = IndexDb::default();
    db.build(&sample::demo_project());
    db.build(&sample::bench_project(40, 1));
    let small = sample::bench_project(6, 2);
    assert_same(&small, &db.build(&small), "small");
    assert_eq!(db.entries(), fresh_entries(&small));
}

#[test]
fn a_flag_of_a_page_type_reaches_the_index_without_a_page_edit() {
    use openecraft_core::engine::Patch;
    use openecraft_core::model::page_types::PageType;
    let mut prj = sample::demo_project();
    let i = prj.pages.iter().position(|pg| pg.kind == PageKind::Schematic && pg.symbols.iter().any(|s| !s.tag.is_empty())).unwrap();
    prj.page_types.push(PageType { key: "draft".into(), base: "schematic".into(), analysed: true, ..Default::default() });
    prj.pages[i].type_key = "draft".into();
    let mut db = IndexDb::default();
    let before = db.build(&prj);
    let on_page = |idx: &Index| idx.devices.values().flat_map(|d| d.mains.iter().chain(&d.auxs).chain(&d.others)).filter(|l| l.page == i).count();
    assert!(on_page(&before) > 0);
    let mut off = prj.clone();
    off.page_types[0].analysed = false;
    let ran = db.recomputed("page_index");
    let changes = ChangeSet::of_patch(&Patch::between(&prj, &off).unwrap());
    let idx = db.build_changed(&off, Some(&changes));
    assert_eq!(on_page(&idx), 0, "the page left the index");
    assert_same(&off, &idx, "flag cleared");
    assert_eq!(db.recomputed("page_index"), ran + 1, "only its page is read again");
    // Back again, as an undo does.
    let changes = ChangeSet::of_patch(&Patch::between(&off, &prj).unwrap());
    assert_eq!(db.build_changed(&prj, Some(&changes)), before);
}

/// xorshift64: the same sequence on every machine.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

#[test]
fn a_patched_merge_equals_a_full_one_and_names_the_tags_that_differ() {
    let mut prj = sample::bench_project(30, 2);
    let mut db = IndexDb::default();
    let mut before = db.build(&prj);
    let mut rng = Rng(41);
    for step in 0..200 {
        let page = 1 + rng.below(prj.pages.len() - 1);
        let n = prj.pages[page].symbols.len();
        let what = match rng.below(5) {
            _ if n == 0 => "none",
            0 => {
                let i = rng.below(n);
                prj.pages[page].symbols[i].tag = format!("-Z{}", rng.below(6));
                "retag"
            }
            1 => {
                prj.pages[page].symbols.remove(rng.below(n));
                "remove"
            }
            2 => {
                let s = prj.pages[page].symbols[rng.below(n)].clone();
                let other = 1 + rng.below(prj.pages.len() - 1);
                let id = prj.new_id();
                prj.pages[other].symbols.push(openecraft_core::model::SymbolInst { id, ..s });
                "copy to another page"
            }
            3 => {
                prj.pages[page].symbols[rng.below(n)].pos.x += 4.0;
                "move"
            }
            _ => {
                prj.pages[page].wires.retain(|w| w.cable.is_empty());
                "wires off cables"
            }
        };
        let merges = db.merges();
        let idx = db.build(&prj);
        assert_same(&prj, &idx, &format!("step {step}: {what}"));
        assert_eq!(db.merges(), merges, "step {step}: {what} patches");
        let differ: std::collections::BTreeSet<String> = before.devices.keys().chain(idx.devices.keys()).filter(|t| before.devices.get(*t) != idx.devices.get(*t)).cloned().collect();
        let named = db.changed_tags().unwrap();
        assert!(differ.is_subset(named), "step {step}: {what}: {differ:?} not in {named:?}");
        before = idx;
    }
}
