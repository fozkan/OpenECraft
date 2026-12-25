use super::*;
use crate::epr::chunk;
use crate::epr::file::File;
use crate::epr::tests::{chunk as build, record, Rec};

/// The symbol of a file with these records, texts, variants and options.
fn symbol(records: &[Vec<u8>], texts: &str, variants: &str, options: &[(i32, &str)]) -> Symbol {
    let bytes = |t: &str| t.chars().map(|c| c as u8).collect::<Vec<u8>>();
    let mut parts = vec![build("GRS", &records.concat(), &[]), build("STR", &bytes(texts), &[]), build("SEI", &bytes(variants), &[])];
    for (bit, name) in options {
        parts.push(build("OPT", &Rec::new(8).i32(4, *bit).0, &[build("STR", &bytes(name), &[])]));
    }
    let sym = build("SYM", &Rec::new(116).text(0, "Schalter").id(80, 1).0, &[build("GRD", &[0; 8], &parts)]);
    let file = [b"EP16".to_vec(), build("PRJ", &[0; 152], &[sym])].concat();
    File::read(&chunk::read(&file).unwrap()).symbols.remove(0)
}

/// A record shown only in `variant` (mode 0), from it on (1) or up to it (2).
fn in_variant(mut r: Vec<u8>, variant: u16, mode: u16) -> Vec<u8> {
    r[68..70].copy_from_slice(&variant.to_le_bytes());
    r[70..72].copy_from_slice(&mode.to_le_bytes());
    r
}

#[test]
fn choices_and_parameters_of_texts() {
    let on = |name: &str| name == "Öffner";
    let mut parameters = false;
    assert_eq!(resolve("%(\"Öffner\";12;14)", &on, &mut parameters), "12");
    assert_eq!(resolve("%(\"Wechsler\";96;%(\"Öffner\";11;13))", &on, &mut parameters), "11");
    assert_eq!(resolve("%(\"Wechsler\";21)", &on, &mut parameters), "");
    assert_eq!(resolve("PE", &on, &mut parameters), "PE");
    assert!(!parameters);
    assert_eq!(resolve("%<Typ> %<IdN>", &on, &mut parameters), "");
    assert!(parameters);
    // A text that only looks like a choice stays as it is.
    assert_eq!(resolve("100 %(", &on, &mut false), "100 %(");
}

#[test]
fn records_follow_the_variant_and_the_options() {
    let records = [
        // The first pole: moved to the left by 3.5 mm for every further variant.
        record(7, &[(0, -65), (0, -45)], &[(16, 1), (20, 2), (52, -35)]),
        // The second pole from the second variant on, its frame only in that variant.
        in_variant(record(7, &[(70, -65), (70, -45)], &[(16, 3), (20, 3)]), 1, 1),
        in_variant(record(1, &[(35, -25), (105, -25)], &[]), 1, 0),
        // Shown with the option, and the other way round.
        record(1, &[(0, 0), (20, 0)], &[(72, 1), (76, !1)]),
        record(1, &[(0, 10), (20, 10)], &[(72, 0), (76, !1)]),
        record(6, &[(-20, 5), (-3, 30)], &[(16, 2), (28, 4)]),
    ];
    let sym = symbol(&records, "-Q%C\x001\x003\0%(\"Hilfskontakt\";13;L)\0", "1polig\x002polig\x003polig\0", &[(1, "Hilfskontakt")]);
    assert_eq!((sym.variants.len(), sym.options.as_slice()), (3, [(1, "Hilfskontakt".to_string())].as_slice()));

    let one = draw(&sym, 0, 0, 0, &[]);
    assert_eq!(one.pins, [Pin { number: 1, pos: p(0.0, -6.5), name: "1".into() }]);
    let lines = |d: &Drawn| d.prims.iter().filter(|q| matches!(q, Prim::Line { .. })).count();
    // The line of the connection point and the line without the option.
    assert_eq!(lines(&one), 2);
    assert!(one.prims.contains(&Prim::Line { a: p(0.0, 1.0), b: p(2.0, 1.0), dashed: false, color: None, width: 0.0 }));
    assert!(one.prims.iter().any(|q| matches!(q, Prim::Text { text, anchor: Anchor::Right, .. } if text == "L")));

    let three = draw(&sym, 2, 1, 0, &[]);
    assert_eq!(three.pins.iter().map(|q| (q.number, q.pos)).collect::<Vec<_>>(), [(1, p(-7.0, -6.5)), (3, p(7.0, -6.5))]);
    assert!(three.prims.contains(&Prim::Line { a: p(0.0, 0.0), b: p(2.0, 0.0), dashed: false, color: None, width: 0.0 }));
    assert!(!three.prims.contains(&Prim::Line { a: p(3.5, -2.5), b: p(10.5, -2.5), dashed: false, color: None, width: 0.0 }));
    assert!(three.prims.iter().any(|q| matches!(q, Prim::Text { text, .. } if text == "13")));
    assert!(draw(&sym, 1, 0, 0, &[]).prims.contains(&Prim::Line { a: p(3.5, -2.5), b: p(10.5, -2.5), dashed: false, color: None, width: 0.0 }));
}

#[test]
fn shapes_pens_and_texts() {
    let pens = [Pen { number: 4, width: 7, color: [255, 0, 0], style: 1 }];
    let records = [
        record(1, &[(0, 0), (10, 0)], &[(64, 1)]),
        record(1, &[(0, 0), (10, 0)], &[(64, 4)]),
        record(5, &[(-30, -30), (30, 30)], &[(40, 1)]),
        record(5, &[(-30, -10), (30, 10)], &[]),
        record(4, &[(0, 0), (10, 0), (5, 10)], &[]),
        record(2, &[(0, 0), (0, 10), (10, 10), (10, 0)], &[]),
        record(6, &[(0, 0), (40, 60)], &[(16, 1), (28, 1)]),
        record(8, &[(0, 0)], &[]),
        record(99, &[(0, 0)], &[]),
    ];
    let d = draw(&symbol(&records, "M\r\n3~\0", "", &[]), 0, 0, 0, &pens);
    assert_eq!(d.prims[0], Prim::Line { a: p(0.0, 0.0), b: p(1.0, 0.0), dashed: true, color: None, width: 0.0 });
    assert_eq!(d.prims[1], Prim::Path { pts: vec![p(0.0, 0.0), p(1.0, 0.0)], closed: false, fill: false, color: Some([255, 0, 0]), width: 0.7, dashed: true, paint: Default::default() });
    assert_eq!(d.prims[2], Prim::Circle { c: p(0.0, 0.0), r: 3.0, fill: true, color: None, width: 0.0, dashed: false, paint: Default::default() });
    assert!(matches!(&d.prims[3], Prim::Poly { pts, closed: true, fill: false, .. } if pts.len() == 48));
    assert_eq!(d.prims[4], Prim::Poly { pts: vec![p(0.0, 0.0), p(1.0, 0.0), p(0.5, 1.0)], closed: true, fill: false, color: None, width: 0.0, dashed: false, paint: Default::default() });
    assert!(matches!(&d.prims[5], Prim::Poly { pts, closed: false, .. } if pts.len() == 17 && pts[16] == p(1.0, 0.0)));
    // Two lines share the height of the rectangle.
    let texts: Vec<_> = d.prims.iter().filter_map(|q| if let Prim::Text { pos, text, size, .. } = q { Some((text.as_str(), *pos, *size)) } else { None }).collect();
    assert_eq!(texts.len(), 2);
    assert_eq!((texts[0].0, texts[0].1, texts[1].0, texts[1].1), ("M", p(2.0, 1.5), "3~", p(2.0, 4.5)));
    assert!((texts[0].2 - 3.0 * 0.85).abs() < 0.001);
    assert_eq!(d.unknown, 1);
}
