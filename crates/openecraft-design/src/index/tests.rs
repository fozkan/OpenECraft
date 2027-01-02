use super::*;
use crate::geom::p;
use crate::model::{Page, PageKind, SymbolInst};

/// [`Index::interruption_targets`] puts only the pages in order it takes counterparts from; the
/// result is that of the points of the name all in schematic order.
#[test]
fn the_counterparts_of_a_point_are_those_of_all_points_in_schematic_order() {
    let mut prj = Project::default();
    for page in 0..5u64 {
        let mut pg = Page::new(page + 1, &(page + 1).to_string(), "", PageKind::Schematic);
        // From right to left and from bottom to top, so that the order of a page is not that of its symbols.
        for i in 0..page % 4 {
            let pos = p(300.0 - 90.0 * i as f32, 200.0 - 40.0 * (i % 2) as f32);
            pg.symbols.push(SymbolInst { id: 100 * (page + 1) + i, sym: "intr".into(), label: "L1".into(), pos, mirror: i == 1, ..Default::default() });
        }
        prj.pages.push(pg);
    }
    let index = Index::build(&prj);
    let (name, points) = index.interruptions.iter().next().unwrap();
    assert_eq!(points.len(), 6);
    for mode in [InterruptionMode::All, InterruptionMode::Star, InterruptionMode::Pairs, InterruptionMode::Chain] {
        prj.xref.interruptions = mode;
        let mut all = points.clone();
        all.sort_by_key(|l| l.order(&prj));
        assert_ne!(all, *points);
        for (at, me) in all.iter().enumerate() {
            let expected: Vec<Loc> = match mode {
                InterruptionMode::All => all.iter().filter(|l| l.sym_id != me.sym_id).copied().collect(),
                InterruptionMode::Star if at == 0 => all[1..].to_vec(),
                InterruptionMode::Star => vec![all[0]],
                InterruptionMode::Pairs => all.get(at ^ 1).copied().into_iter().collect(),
                InterruptionMode::Chain => chain_targets(&prj, &all, at).0,
            };
            assert_eq!(index.interruption_targets(&prj, name, me.sym_id), expected, "{mode:?} {}", me.sym_id);
        }
    }
}

#[test]
fn an_edit_of_a_cable_line_patches_the_index_as_a_new_one_reads_it() {
    use crate::model::CableDef;
    let mut prj = Project::default();
    prj.pages.push(crate::model::Page::new(2, "2", "", crate::model::PageKind::Schematic));
    for (page, id) in [(0, 20), (1, 21)] {
        prj.pages[page].cable_defs.push(CableDef { id, a: p(80., 60.), b: p(40., 60.), cable: "-W1".into(), ..Default::default() });
    }
    let mut db = query::IndexDb::default();
    assert_eq!(db.build(&prj), Index::build(&prj));
    assert_eq!(db.build(&prj).cable_lines["-W1"].iter().map(|l| (l.page, l.sym_id, l.pos)).collect::<Vec<_>>(), [(0, 20, p(40., 60.)), (1, 21, p(40., 60.))]);
    prj.pages[1].cable_defs[0].a.x = 20.;
    assert_eq!(db.build(&prj), Index::build(&prj));
    prj.pages[1].cable_defs[0].cable = "-W2".into();
    assert_eq!(db.build(&prj), Index::build(&prj));
    prj.pages[1].cable_defs.clear();
    let idx = db.build(&prj);
    assert_eq!(idx, Index::build(&prj));
    assert_eq!(idx.cable_lines.keys().collect::<Vec<_>>(), ["-W1"]);
    assert_eq!(db.merges(), 1, "the edits patch the index");
}
