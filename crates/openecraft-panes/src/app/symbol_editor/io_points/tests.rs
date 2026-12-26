use super::*;

fn keys(u: &UserSymbol) -> Vec<String> {
    u.prims.iter().flat_map(rows).filter_map(|row| if let BlockRow::Property(key) = row { Some(key.clone()) } else { None }).collect()
}

fn pos(u: &UserSymbol, i: usize) -> P {
    if let Prim::PropertyBlock(block) = u.prims[i].plain() { block.pos } else { panic!("no block") }
}

#[test]
fn the_texts_of_the_first_point_are_added_and_repeated_with_their_numbers() {
    let (mut se, mut u) = (SymbolEditor::default(), UserSymbol::default());
    add(&mut se, &mut u, p(1.0, 2.0));
    assert_eq!(keys(&u), ["function.io_address[1]", "function.io_description[1]", "function.io_location[1]"]);
    u.prims.push(Prim::Line { a: p(0.0, 4.0), b: p(60.0, 4.0), width: 0.0, dashed: false, color: None });
    let group: Vec<Hit> = (0..4).map(Hit::Prim).chain([Hit::Pin(0)]).collect();
    let copies = repeat(&mut u, &group, Repeat { points: 3, distance: p(0.0, 5.0) });
    assert_eq!(copies, (4..12).map(Hit::Prim).collect::<Vec<_>>());
    assert_eq!(keys(&u)[6..], ["function.io_address[3]", "function.io_description[3]", "function.io_location[3]"]);
    assert_eq!((pos(&u, 4), pos(&u, 8)), (p(1.0, 7.0), p(1.0, 12.0)));
    assert!(matches!(&u.prims[11], Prim::Line { a, .. } if *a == p(0.0, 14.0)));
    // The next texts added are those of the next point.
    add(&mut se, &mut u, p(0.0, 0.0));
    assert_eq!(keys(&u)[9], "function.io_address[4]");
}

#[test]
fn texts_of_two_points_go_on_after_the_second_and_stop_at_the_last_index() {
    let (mut se, mut u) = (SymbolEditor::default(), UserSymbol::default());
    add(&mut se, &mut u, P::default());
    add(&mut se, &mut u, p(0.0, 5.0));
    let group: Vec<Hit> = (0..6).map(Hit::Prim).collect();
    repeat(&mut u, &group, Repeat { points: 2, distance: p(0.0, 10.0) });
    assert_eq!((keys(&u)[6].as_str(), keys(&u)[9].as_str()), ("function.io_address[3]", "function.io_address[4]"));
    let n = u.prims.len();
    assert_eq!(repeat(&mut u, &group, Repeat { points: 1000, distance: p(0.0, 1.0) }).len(), 63 * 6);
    assert!(u.prims.len() == n + 63 * 6 && !keys(&u).iter().any(|k| k.ends_with("[129]")));
}

#[test]
fn a_selection_without_such_a_text_is_not_repeated() {
    let mut u = UserSymbol { prims: vec![Prim::Circle { c: P::default(), r: 1.0, fill: false, color: None, width: 0.0, dashed: false, paint: Default::default() }], ..Default::default() };
    assert!(repeat(&mut u, &[Hit::Prim(0)], Repeat::default()).is_empty());
    assert_eq!((sample("function.io_address[10]").as_deref(), sample("function.label")), (Some("I1.1"), None));
}
