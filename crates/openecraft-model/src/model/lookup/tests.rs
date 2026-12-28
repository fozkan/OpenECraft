use super::*;
use crate::geom::p;

/// A page with symbols and wires anywhere, some of them long, bent or far off.
fn project() -> Project {
    let mut seed = 11u32;
    let mut below = |n: u32| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((seed >> 16) % n) as f32
    };
    let mut prj = Project::default();
    for id in 1..=400u64 {
        let (a, b) = (p(below(400), below(280)), p(below(400), below(280)));
        let b = if id % 9 == 0 { b } else { p(a.x + below(20), a.y) };
        let bend = (id % 11 == 0).then_some([p(30.0, -40.0), p(-10.0, 50.0)]);
        prj.pages[0].wires.push(Wire { id, a, b, bend, ..Default::default() });
        let sym = ["coil", "no", "nothing_by_this_name"][id as usize % 3];
        prj.pages[0].symbols.push(SymbolInst { id: 1000 + id, sym: sym.into(), pos: p(below(400), below(280)), rot: id as u8 % 4, tag: format!("-K{}", id % 50), ..Default::default() });
    }
    prj.pages[0].wires.push(Wire { id: 500, a: p(-3e7, 10.0), b: p(3e7, 10.0), ..Default::default() });
    prj.pages[0].wires.push(Wire { id: 7, a: p(1.0, 1.0), b: p(2.0, 1.0), ..Default::default() });
    prj
}

fn check(prj: &Project) {
    let page = &prj.pages[0];
    let mut found = [0, 0];
    for k in 0..300 {
        let at = p((k * 37 % 400) as f32, (k * 53 % 280) as f32);
        let r = R::from_points(at, at + p((k % 40) as f32, (k % 7) as f32 * 5.0));
        let runs = |w: &&Wire| w.sheet_segments().any(|(a, b)| r.crosses(a, b) || R::from_points(a, b).overlaps(&r));
        let near: Vec<u64> = of(prj, 0).wires_near(&r).filter(|w| runs(w)).map(|w| w.id).collect();
        let all: Vec<u64> = page.wires.iter().filter(runs).map(|w| w.id).collect();
        assert_eq!(near, all);
        let inside: Vec<(u64, R)> = of(prj, 0).symbols_in(&r).map(|(s, b)| (s.id, b)).collect();
        let every: Vec<(u64, R)> = page.symbols.iter().filter_map(|s| Some((s.id, s.bounds(&*prj.symbol(&s.sym)?)))).filter(|(_, b)| b.overlaps(&r)).collect();
        assert_eq!(inside, every);
        found = [found[0] + all.len(), found[1] + every.len()];
    }
    assert!(found[0] > 300 && found[1] > 300, "{found:?}");
    for id in 0..600 {
        assert_eq!(of(prj, 0).wire(id).map(std::ptr::from_ref), page.wires.iter().find(|w| w.id == id).map(std::ptr::from_ref));
    }
    for tag in ["-K1", "-K49", "-K50", ""] {
        let ids = |v: Vec<(usize, &SymbolInst)>| v.into_iter().map(|(i, s)| (i, s.id)).collect::<Vec<_>>();
        assert_eq!(ids(tagged(prj, 0, Some(tag))), ids(page.symbols.iter().enumerate().filter(|(_, s)| s.tag == tag).collect()));
    }
    assert_eq!(tagged(prj, 0, None).len(), page.symbols.len());
}

#[test]
fn a_page_is_looked_up_as_it_is_read() {
    let mut prj = project();
    check(&prj);
    // Every write is seen, whoever holds the page.
    prj.pages[0].wires[3].a = p(200.0, 200.0);
    prj.pages[0].symbols[4].pos = p(200.0, 200.0);
    prj.pages[0].symbols[5].tag = "-K1".into();
    prj.pages[0].wires.remove(20);
    check(&prj);
    let before = prj.clone();
    prj.pages[0].symbols.remove(0);
    check(&prj);
    check(&before);
}

#[test]
fn a_changed_symbol_definition_changes_the_bounds() {
    use crate::symlib::{UserPin, UserSymbol};
    let mut prj = Project::default();
    let symbol = |x: f32| UserSymbol { key: "user:a".into(), pins: vec![UserPin { pos: p(x, 0.0), label: "1".into(), ..Default::default() }, UserPin { pos: p(0.0, 5.0), label: "2".into(), ..Default::default() }], ..Default::default() };
    prj.symbols.push(symbol(5.0));
    prj.pages[0].symbols.push(SymbolInst { id: 1, sym: "user:a".into(), pos: p(100.0, 100.0), ..Default::default() });
    let there = |prj: &Project| of(prj, 0).symbols_in(&R::from_points(p(130.0, 90.0), p(140.0, 110.0))).count();
    assert_eq!(there(&prj), 0);
    prj.symbols[0] = symbol(50.0);
    assert_eq!(there(&prj), 1);
}

#[test]
fn the_lookups_of_several_pages_are_kept_in_turn() {
    let mut prj = project();
    for id in 2..=3 {
        let page = Page { id: 9000 + id, ..prj.pages[0].clone() };
        prj.pages.push(page);
    }
    let kept: Vec<Rc<Kept>> = (0..3).map(|i| of(&prj, i).kept).collect();
    assert!((0..3).all(|i| Rc::ptr_eq(&of(&prj, i).kept, &kept[i])));
    // A changed page and one of a closed project go; the others stay.
    prj.pages[1].wires.remove(0);
    assert!(!Rc::ptr_eq(&of(&prj, 1).kept, &kept[1]));
    assert!(Rc::ptr_eq(&of(&prj, 2).kept, &kept[2]));
    LAST.with_borrow(|last| assert_eq!(last.len(), 3));
}
