use super::*;

/// A page with an interruption point at 100 / 100, turned by `rot`, and a wire from it to `end`.
fn point_with_wire(rot: u8, end: Option<P>) -> (Project, u64) {
    let mut prj = Project::default();
    prj.pages.push(crate::model::Page::default());
    let id = prj.new_id();
    let page = prj.pages.len() - 1;
    prj.pages[page].symbols.push(SymbolInst { id, sym: POINT.into(), pos: p(100.0, 100.0), rot, label: "L1".into(), pins: vec![String::new()], ..Default::default() });
    if let Some(end) = end {
        let wire = prj.new_id();
        prj.pages[page].wires.push(crate::model::Wire { id: wire, a: p(100.0, 100.0), b: end, ..Default::default() });
    }
    (prj, id)
}

#[test]
fn a_type_draws_a_filled_arrow_in_the_direction_of_flow() {
    let arrow = |outgoing| {
        let def = point_def(outgoing).unwrap();
        let Some(Prim::Poly { pts, closed: true, fill: true, .. }) = def.prims.iter().find(|q| matches!(q, Prim::Poly { .. })) else { panic!("{:?}", def.prims) };
        (pts[1], def.prims.iter().filter(|q| matches!(q, Prim::Line { .. })).count())
    };
    // The tip of an incoming point is its connection point, with a line behind the arrow.
    assert_eq!(arrow(false), (p(0.0, 0.0), 1));
    assert_eq!(arrow(true), (p(0.0, 2.6), 0));
    let (mut prj, id) = point_with_wire(3, None);
    let shipped = prj.symbol(POINT).unwrap();
    let page = prj.pages.len() - 1;
    let filled = |prj: &Project| drawn_def(prj, &shipped, &prj.pages[page].symbols[0]).prims.iter().any(|q| matches!(q, Prim::Poly { fill: true, .. }));
    assert!(!filled(&prj));
    set_direction(&mut prj, page, id, Some(true));
    assert!(filled(&prj));
}

#[test]
fn a_type_puts_the_symbol_beside_its_wire() {
    let right = (0..4).find(|&rot| p(0.0, 1.0).transform(rot, false).x > 0.5).unwrap();
    let left = (right + 2) % 4;
    let run = |rot, end, steps: &[Option<bool>]| {
        let (mut prj, id) = point_with_wire(rot, end);
        let page = prj.pages.len() - 1;
        for &d in steps {
            set_direction(&mut prj, page, id, d);
        }
        let s = prj.pages[page].symbols[0].clone();
        assert_eq!((s.pos, s.label.as_str()), (p(100.0, 100.0), "L1"));
        (s.rot, s.text_side)
    };
    let (to_right, to_left) = (Some(p(200.0, 100.0)), Some(p(20.0, 100.0)));
    // At the left end of a conductor, drawn over it or beside it.
    assert_eq!(run(right, to_right, &[Some(false)]), (left, TextSide::Left));
    assert_eq!(run(left, to_right, &[Some(false)]), (left, TextSide::Left));
    assert_eq!(run(left, to_right, &[Some(false), Some(true)]), (left, TextSide::Left));
    assert_eq!(run(right, to_left, &[Some(true)]), (right, TextSide::Right));
    // Without a wire the arrow keeps pointing to the right.
    assert_eq!(run(right, None, &[Some(false)]), (left, TextSide::Left));
    assert_eq!(run(right, None, &[Some(false), Some(true)]), (right, TextSide::Right));
    // Without a type again, the texts go back to their automatic places.
    assert_eq!(run(right, to_left, &[Some(true), None]), (right, TextSide::Auto));
}
