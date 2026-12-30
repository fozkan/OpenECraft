//! The done-when of roadmap 2.4: after random sequences of edits on the sample projects,
//! the incremental result of every query (kept in one `QueryDb`) equals a fresh full
//! recompute. The seed is fixed and every table is compared in order.

use openecraft_analysis::{checks, reports};
use openecraft_core::analysis::{Analysis, QueryDb};
use openecraft_core::changes::ChangeSet;
use openecraft_core::engine::{Op, Origin, Patch, PropRef, TypedOp, Value};
use openecraft_core::geom::p;
use openecraft_core::model::{PageKind, Project, ReportId};
use openecraft_core::symbols::Func;
use openecraft_session::session::Session;
use std::sync::Arc;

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

fn schematics(prj: &Project) -> Vec<usize> {
    (0..prj.pages.len()).filter(|&i| prj.pages[i].kind == PageKind::Schematic).collect()
}

/// One random edit; returns what it did, for the message of a failure.
fn edit(prj: &mut Project, rng: &mut Rng) -> String {
    let pages = schematics(prj);
    let page = pages[rng.below(pages.len())];
    match rng.below(16) {
        0 | 1 if !prj.pages[page].symbols.is_empty() => {
            let i = rng.below(prj.pages[page].symbols.len());
            let d = p(10.0 * (rng.below(5) as f32 - 2.0), 10.0 * (rng.below(5) as f32 - 2.0));
            prj.pages[page].symbols[i].pos = prj.pages[page].symbols[i].pos + d;
            format!("move symbol {i} of page {page}")
        }
        2 if !prj.pages[page].wires.is_empty() => {
            let i = rng.below(prj.pages[page].wires.len());
            prj.pages[page].wires.remove(i);
            format!("remove wire {i} of page {page}")
        }
        3 if !prj.pages[page].symbols.is_empty() => {
            let i = rng.below(prj.pages[page].symbols.len());
            prj.pages[page].symbols[i].tag = format!("-Z{}", rng.below(9));
            format!("retag symbol {i} of page {page}")
        }
        4 => {
            let mut copy = prj.pages[page].clone();
            copy.id = prj.new_id();
            for s in &mut copy.symbols {
                s.id = prj.new_id();
            }
            for w in &mut copy.wires {
                w.id = prj.new_id();
            }
            prj.pages.push(copy);
            format!("copy page {page}")
        }
        5 if pages.len() > 1 => {
            prj.pages.remove(page);
            format!("remove page {page}")
        }
        6 => {
            let explicit = prj.pages[page].values.get("page.explicit_wire_junctions").is_some_and(|v| v == "true");
            prj.pages[page].values.insert("page.explicit_wire_junctions".into(), (!explicit).to_string());
            format!("toggle explicit junctions of page {page}")
        }
        7 if prj.pages[page].wires.len() > 1 => {
            // a wire between two existing pin ends
            let (i, j) = (rng.below(prj.pages[page].wires.len()), rng.below(prj.pages[page].wires.len()));
            let mut w = prj.pages[page].wires[i].clone();
            w.b = prj.pages[page].wires[j].b;
            w.bend = None;
            w.id = prj.new_id();
            prj.pages[page].wires.push(w);
            format!("add wire {i}-{j} on page {page}")
        }
        8 => {
            // the symbol library changes: a new definition, or a renamed one
            if prj.symbols.is_empty() || rng.below(2) == 0 {
                let key = format!("user.{}", prj.symbols.len());
                prj.symbols.push(openecraft_core::model::symlib::UserSymbol { key, ..Default::default() });
            } else {
                let i = rng.below(prj.symbols.len());
                prj.symbols[i].name.push('x');
            }
            "change the symbol library".into()
        }
        9 | 10 if !prj.devices.is_empty() => {
            let (i, number) = (rng.below(prj.devices.len()), prj.parts.get(rng.below(prj.parts.len())).map(|p| p.number.clone()));
            let tag = prj.devices.keys().nth(i).unwrap().clone();
            let row = prj.devices.get_mut(&tag).unwrap();
            match (rng.below(4), number) {
                (0, _) => row.description.push('x'),
                (1, _) => drop(row.parts.pop()),
                (2, Some(number)) => row.parts.push(openecraft_core::parts::PartRef { number, count: 1, ..Default::default() }),
                _ => drop(prj.devices.remove(tag.as_str())),
            }
            format!("change the row of {tag}")
        }
        11 if !prj.cables.is_empty() => {
            let i = rng.below(prj.cables.len());
            let c = &mut prj.cables[i];
            match rng.below(4) {
                0 => c.length += 1.0,
                1 => c.description.push('x'),
                2 => c.diameter += 1.0,
                _ => c.cross_section = "2.5".into(),
            }
            format!("change cable {i}")
        }
        12 if !prj.strips.is_empty() => {
            let tag = prj.strips.keys().nth(rng.below(prj.strips.len())).unwrap().clone();
            let row = prj.strips.get_mut(&tag).unwrap();
            match rng.below(4) {
                0 => row.spares += 1,
                1 => row.manual_accessories = !row.manual_accessories,
                2 => row.jumpers.clear(),
                _ => row.order.reverse(),
            }
            format!("change strip {tag}")
        }
        13 => {
            match rng.below(3) {
                0 => prj.info.description.push('x'),
                1 => prj.wire_colors = !prj.wire_colors,
                _ => prj.layout.ferrules = !prj.layout.ferrules,
            }
            "change a project property".into()
        }
        14 if !prj.layout.enclosures.is_empty() => {
            let e = rng.below(prj.layout.enclosures.len());
            prj.layout.enclosures.remove(e);
            format!("remove enclosure {e}")
        }
        _ => {
            let with_items: Vec<usize> = (0..prj.layout.enclosures.len()).filter(|&e| !prj.layout.enclosures[e].items.is_empty()).collect();
            if with_items.is_empty() {
                prj.info.name = format!("{} {}", prj.info.name, rng.below(9));
                return "rename the project".into();
            }
            let e = with_items[rng.below(with_items.len())];
            let i = rng.below(prj.layout.enclosures[e].items.len());
            prj.layout.enclosures[e].items[i].x += 5.0 * (rng.below(5) as f32 - 2.0);
            format!("move item {i} of enclosure {e}")
        }
    }
}

/// Every derived value of `a` (kept) and `b` (fresh) must be equal.
fn assert_same(prj: &Project, a: &mut Analysis, b: &mut Analysis, what: &str) {
    assert!(a.netlist == b.netlist, "netlist after {what}");
    assert!(a.open == b.open, "open netlist after {what}");
    assert!(a.index == b.index, "index after {what}");
    assert!(a.connections == b.connections, "connections after {what}");
    assert!(a.wiring == b.wiring, "wiring after {what}");
    assert!(a.open_wires == b.open_wires, "open wires after {what}");
    assert!(a.weights == b.weights, "weights after {what}");
    assert!(a.ends == b.ends, "ends after {what}");
    assert!(a.duct_fill == b.duct_fill, "duct fill after {what}");
    assert!(a.field == b.field, "field plan after {what}");
    assert!(a.changes == b.changes, "revision changes after {what}");
    assert!(a.routing == b.routing, "routing after {what}");
    for h in &prj.harnesses {
        use openecraft_core::harness::{topology, wires, Wired};
        let ws = wires(prj, b, &h.tag);
        assert!(*a.harness_topology(prj, h) == topology::build(prj, b, h, &ws), "topology of {} after {what}", h.tag);
        assert!(*a.harness_wires(prj, h) == ws, "wires of {} after {what}", h.tag);
    }
    let all = reports::builtin();
    a.set_reports(all.iter().cloned());
    b.set_reports(all.iter().cloned());
    for r in &all {
        assert!(a.report(prj, ReportId::new(&r.name)) == b.report(prj, ReportId::new(&r.name)), "report {} after {what}", r.name);
    }
}

/// `change_set`: tell the database what changed, as the session does, instead of letting it
/// compare everything. `old_file`: pages without hidden ids (id 0), as in files of old versions.
fn run(name: &str, build: impl Fn() -> Project, seed: u64, steps: usize, change_set: bool, old_file: bool) {
    let (mut prj, mut rng, mut db) = (build(), Rng(seed), QueryDb::default());
    if old_file {
        prj.pages.iter_mut().for_each(|p| p.id = 0);
    }
    let all = checks::builtin();
    let mut log = vec!["the start".to_string()];
    let mut undo: Option<Project> = None;
    for _ in 0..=steps {
        let what = format!("{name}: {}", log.join(", "));
        let mut kept = db.analyse(&prj);
        let mut fresh = Analysis::build(&prj);
        assert_same(&prj, &mut kept, &mut fresh, &what);
        for c in &all {
            let own = (c.run)(&prj, &fresh).unwrap_or_default();
            let incremental = db.checks_mut().issues(c, &prj, &kept).unwrap_or_else(|| (c.run)(&prj, &kept).unwrap_or_default());
            assert!(own == incremental, "check {} after {what}", c.name);
        }
        let before = prj.clone();
        // Every fourth step or so takes the one before back.
        match undo.take().filter(|_| rng.below(4) == 0) {
            Some(back) => {
                prj = back;
                log.push("undo".into());
            }
            None => {
                log.push(edit(&mut prj, &mut rng));
                undo = Some(before.clone());
            }
        }
        if change_set {
            let set = Patch::between(&before, &prj).map(|p| ChangeSet::of_patch(&p)).unwrap_or_default();
            db.set_changes(set);
        }
        log.drain(..log.len().saturating_sub(4));
    }
}

/// The steps "Wiring" and "Ducts" of the analysis after one edit of the property `prop` of the symbol `id`, committed as
/// the editor does: what ran again, by name. The op is made before and the comparison after, neither is counted.
fn panel_work(s: &mut Session, cache: &mut QueryDb, id: u64, prop: PropRef, value: Value) -> (Analysis, Vec<(&'static str, usize)>) {
    const NAMES: [&str; 11] = ["tags_in", "wire_texts", "placed_in", "placed", "wire_pages", "wiring_of", "wiring", "open_wires", "ends", "weight_pages", "enclosure_weight"];
    let (op, rev) = (Op::Typed(TypedOp::set(&s.prj, id, prop, value).expect("symbol")), s.history.rev);
    s.edit_ops(Origin::Editor, "edit", vec![op]).expect("edit");
    let before = NAMES.map(|n| cache.recomputed(n));
    cache.set_changes(s.history.changes_since(rev));
    let an = cache.analyse(&s.prj);
    let ran = NAMES.iter().zip(before).map(|(n, was)| (*n, cache.recomputed(n) - was)).collect();
    let fresh = Analysis::build(&s.prj);
    assert!(an.connections == fresh.connections && an.wiring == fresh.wiring && an.open_wires == fresh.open_wires, "wiring");
    assert!(an.ends == fresh.ends && an.duct_fill == fresh.duct_fill && an.weights == fresh.weights, "ducts");
    (an, ran)
}

/// A tag is a text on the wires of its symbol: the wires of other pages, the line-ups it does not reach and their weights stay,
/// on a small and on a larger project alike.
#[test]
fn a_retagged_symbol_runs_the_wiring_and_the_ducts_of_its_page_only() {
    let work = [100, 300].map(|pages| {
        let mut s = Session::new(openecraft_core::sample::scale_project(pages), None);
        let mut cache = QueryDb::default();
        let first = cache.analyse(&s.prj);
        assert!(!first.wiring.is_empty() && first.weights.len() == s.prj.layout.enclosures.len());
        // Two main functions in the middle of the second 32 pages, so that their wires start on those, too.
        let main = |s: &openecraft_core::model::SymbolInst, prj: &Project| s.tag.starts_with("=C") && prj.symbol(&s.sym).is_some_and(|d| matches!(d.func, Func::Main { .. }));
        let wired_on = |page: usize, sym: usize| first.connections.iter().any(|c| c.joint.is_empty() && [c.a, c.b].iter().any(|e| (e.page, e.sym) == (page, sym)));
        let two = |page: usize| {
            let on = &s.prj.pages[page].symbols;
            let mut found = (0..on.len()).filter(|&i| main(&on[i], &s.prj) && wired_on(page, i)).map(|i| on[i].id);
            Some((found.next()?, found.next()?))
        };
        let (free, wired) = (44..54).find_map(two).expect("a page with two wired devices");

        // Off its wires first: another edit, not counted here.
        let (moved, _) = panel_work(&mut s, &mut cache, free, PropRef::SymbolPos, Value::Pos(p(50.0, 7.0)));
        let (an, alone) = panel_work(&mut s, &mut cache, free, PropRef::SymbolTag, Value::Text("-K9001".into()));
        assert!(Arc::ptr_eq(&an.connections, &moved.connections), "a tag is no part of the connections");
        assert!(Arc::ptr_eq(&an.ends, &moved.ends) && Arc::ptr_eq(&an.open_wires, &moved.open_wires), "no wire shows the tag");
        let (tagged, with_wires) = panel_work(&mut s, &mut cache, wired, PropRef::SymbolTag, Value::Text("-K9002".into()));
        assert!(tagged.open_wires.iter().any(|w| w.from.starts_with("-K9002") || w.to.starts_with("-K9002")), "its wires show the new tag");
        (alone, with_wires)
    });
    assert_eq!(work[0], work[1], "the work does not grow with the project");
    let ran = |of: &[(&str, usize)], names: &[&str]| -> Vec<usize> { names.iter().map(|n| of.iter().find(|(x, _)| x == n).expect("counted").1).collect() };
    let (alone, with_wires) = &work[1];
    let once = ["tags_in", "wire_texts", "placed_in"];
    let never = ["placed", "wiring_of", "wiring", "enclosure_weight"];
    let joined = ["open_wires", "ends"];
    assert_eq!((ran(alone, &once), ran(alone, &never), ran(alone, &joined)), (vec![1; 3], vec![0; 4], vec![0; 2]), "without wires: {alone:?}");
    assert_eq!((ran(with_wires, &once), ran(with_wires, &never), ran(with_wires, &joined)), (vec![1; 3], vec![0; 4], vec![1; 2]), "with wires: {with_wires:?}");
}

#[test]
fn random_edits_keep_every_query_equal_to_a_fresh_recompute() {
    for (change_set, old_file) in [(false, false), (true, false), (true, true)] {
        let seed = 0x5eed_0001 + 0x100 * (change_set as u64 + 2 * old_file as u64);
        run("demo", openecraft_core::sample::demo_project, seed, 20, change_set, old_file);
        for (n, e) in openecraft_core::sample::EXAMPLES.iter().take(4).enumerate() {
            run(e.key, e.build, seed + 1 + n as u64, 16, change_set, old_file);
        }
    }
}
