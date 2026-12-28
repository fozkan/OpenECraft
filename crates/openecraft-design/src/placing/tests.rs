use super::*;
use crate::ops;

const PAPER: R = R { min: P { x: 0.0, y: 0.0 }, max: P { x: 420.0, y: 297.0 } };

fn inst(prj: &Project, key: &str, pos: P, rot: u8, mirror: bool) -> SymbolInst {
    SymbolInst { pos, rot, mirror, ..ops::symbol_preview(prj, &prj.symbol(key).unwrap()) }
}

/// A page with the symbol `key` drawn as `tag`.
fn page_with(key: &str, pos: P, tag: &str) -> Project {
    let mut prj = Project::default();
    let mut s = inst(&prj, key, pos, 0, false);
    s.id = prj.new_id();
    s.set_tag(tag);
    prj.pages[0].symbols.push(s);
    prj
}

#[test]
fn the_pitch_follows_the_symbol_and_the_axis() {
    let prj = Project::default();
    let pitch = |key: &str, rot: u8, down: bool| super::pitch(&prj.symbol(key).unwrap(), &inst(&prj, key, p(100.0, 100.0), rot, false), down);
    // Terminals side by side meet the poles of a device; in line they leave room for the wire.
    assert_eq!((pitch("term", 0, false), pitch("term", 0, true)), (8.0, 16.0));
    assert_eq!((pitch("term", 1, false), pitch("term", 1, true)), (16.0, 8.0));
    // A device has room for its tag, a wide one more.
    assert_eq!(pitch("coil", 0, false), 16.0);
    assert!(pitch("motor3", 0, false) >= 24.0);
}

#[test]
fn a_row_runs_along_the_drag_and_ends_with_the_page() {
    let prj = Project::default();
    let def = prj.symbol("term").unwrap();
    let first = inst(&prj, "term", p(100.0, 100.0), 0, false);
    let row = |to: P| super::row(&def, &first, to, PAPER);
    assert_eq!(row(p(100.0, 100.0)), [p(100.0, 100.0)]);
    assert_eq!(row(p(104.0, 100.0)), [p(100.0, 100.0)], "short of the pitch");
    assert_eq!(row(p(118.0, 106.0)), [p(100.0, 100.0), p(108.0, 100.0), p(116.0, 100.0)]);
    assert_eq!(row(p(84.0, 100.0)), [p(100.0, 100.0), p(92.0, 100.0), p(84.0, 100.0)]);
    assert_eq!(row(p(104.0, 132.0)), [p(100.0, 100.0), p(100.0, 116.0), p(100.0, 132.0)]);
    let long = row(p(900.0, 100.0));
    assert!(long.last().unwrap().x > 400.0 && long.iter().all(|q| q.x < 420.0), "{long:?}");
}

#[test]
fn points_that_lead_the_same_way_refuse_a_symbol_and_facing_ones_do_not() {
    let prj = page_with("coil", p(100.0, 100.0), "-K1");
    let at = |key: &str, x: f32, y: f32, rot: u8, mirror: bool| overlap(&prj, 0, &[inst(&prj, key, p(x, y), rot, mirror)]);
    // The insertion point, whatever the rotation.
    for rot in 0..4 {
        assert!(at("no", 100.0, 100.0, rot, rot == 1).unwrap().contains("-K1"), "{rot}");
    }
    // Its connection points are 4 mm above and below: a contact in line touches with the point that faces it.
    assert_eq!(at("no", 100.0, 108.0, 0, false), None);
    assert_eq!(at("no", 100.0, 108.0, 2, true), None);
    // The outer pole of a contact beside it leads up as the coil does; mirrored it lies on the other side.
    let why = at("main3", 84.0, 100.0, 0, false).expect("pole 3 on the coil");
    assert!(why.contains("-K1") && why.contains("100 / 96"), "{why}");
    assert!(at("main3", 116.0, 100.0, 0, true).is_some());
    assert_eq!(at("main3", 116.0, 100.0, 0, false), None);
    // Turned, its points leave the place.
    assert_eq!(at("main3", 84.0, 100.0, 1, false), None);
}

#[test]
fn one_symbol_on_a_taken_point_refuses_the_row() {
    let prj = page_with("term", p(116.0, 100.0), "-X1");
    let row: Vec<_> = [100.0, 108.0, 116.0].map(|x| inst(&prj, "term", p(x, 100.0), 0, false)).into();
    assert_eq!(overlap(&prj, 0, &row[..2]), None);
    assert!(overlap(&prj, 0, &row).unwrap().contains("-X1"));
}

#[test]
fn a_device_box_and_graphics_take_no_place() {
    let prj = page_with(DEVICE_BOX, p(100.0, 100.0), "-A1");
    assert_eq!(overlap(&prj, 0, &[inst(&prj, "coil", p(100.0, 100.0), 0, false)]), None);
}

#[test]
fn pasting_onto_taken_points_stays_possible() {
    let mut prj = page_with("coil", p(100.0, 100.0), "-K1");
    let clip = ops::copy(&prj.pages[0], &[prj.pages[0].symbols[0].id].into());
    assert_eq!(ops::paste(&mut prj, 0, &clip, p(100.0, 100.0)).len(), 1);
    let at: Vec<P> = prj.pages[0].symbols.iter().map(|s| s.pos).collect();
    assert_eq!(at, [p(100.0, 100.0); 2]);
}
