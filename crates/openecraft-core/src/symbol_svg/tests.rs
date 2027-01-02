use super::*;
use crate::model::symlib::UserPin;
use crate::symbols::{FieldKind, LabelSide};

fn back(text: &str) -> UserSymbol {
    let mut u = UserSymbol { key: "svg".into(), name: "file".into(), ..Default::default() };
    symbol_parts(text).unwrap().apply_to(&mut u);
    u
}

fn line(color: Option<[u8; 3]>, width: f32, dashed: Dash) -> Prim {
    Prim::Line { a: p(0.1, -4.0), b: p(12.7, 1.0 / 3.0), dashed, color, width }
}

fn full() -> UserSymbol {
    let pts = vec![p(0.0, 0.0), p(8.0, 0.0), p(8.0, 4.0)];
    let poly = |closed, fill, color, paint| Prim::Poly { pts: pts.clone(), closed, fill, color, width: 0.5, dashed: Dash::Solid, paint };
    let text = |text: &str, angle, width_factor| Prim::Text { pos: p(1.6, 2.4), text: text.into(), size: 2.5, anchor: Anchor::Right, angle, color: Some([200, 0, 0]), width_factor };
    let mut prims: Vec<Prim> = Dash::ALL.into_iter().map(|d| line(None, 0.0, d)).collect();
    prims.extend([
        line(Some([255, 0, 0]), 0.7, Dash::DashDot),
        line(Some([0, 0, 0]), 0.0, Dash::Solid),
        poly(true, true, Some([1, 2, 3]), Paint { fill_color: Some([255, 255, 255]), no_stroke: false }),
        poly(true, true, Some([1, 2, 3]), Paint { fill_color: Some([9, 8, 7]), no_stroke: true }),
        poly(false, true, None, Paint::default()),
        Prim::Path { pts: pts.clone(), closed: false, fill: false, color: None, width: 0.35, dashed: Dash::Solid, paint: Paint::default() },
        Prim::Circle { c: p(3.3, 4.4), r: 1.25, fill: true, color: None, width: 0.0, dashed: Dash::Dotted, paint: Paint::default() },
        text(" a < b & \"c\" ", None, 1.0),
        text("turned", Some(90.0), 0.8),
        text("", Some(0.0), 1.0),
        Prim::Field { kind: FieldKind::Label, pos: p(4.0, -8.0), size: 2.5, anchor: Anchor::Left, angle: None },
        Prim::When { when: "n > 1".into(), draw: Box::new(line(None, 0.0, Dash::Solid)) },
    ]);
    let pin = |x: f32, label: &str| UserPin { pos: p(x, 4.0), label: label.into(), ..Default::default() };
    UserSymbol {
        key: "svg".into(),
        name: "Motor \"3/4\" <ä>".into(),
        letter: "M".into(),
        prims,
        pins: vec![pin(0.0, "U1"), pin(4.0, "V1"), pin(8.0, "W1")],
        bridges: vec![(0, 2)],
        pin_directions: [(1, 4)].into(),
        pin_label_sides: [(2, LabelSide::Left)].into(),
        ..Default::default()
    }
}

#[test]
fn a_symbol_comes_back_whole() {
    let u = full();
    let text = symbol_svg(&u, false);
    assert_eq!(back(&text), u, "{text}");
}

#[test]
fn what_svg_holds_is_plain() {
    let u = UserSymbol { prims: vec![line(Some([255, 0, 0]), 0.7, Dash::Dashed)], ..Default::default() };
    let text = symbol_svg(&u, false);
    assert!(!text.contains(SVG_GRAPHIC) && text.contains("stroke=\"#ff0000\"") && text.contains("stroke-width=\"0.7\""), "{text}");
}

#[test]
fn changes_of_another_program_are_read() {
    let u = full();
    // The second connection point moved, the first taken out, a line added.
    let text = symbol_svg(&u, false).replace("translate(4 4)", "translate(4 8)").replace("</svg>", "<line x1=\"0\" y1=\"0\" x2=\"1\" y2=\"0\" stroke=\"blue\" stroke-width=\"1\"/></svg>");
    let first = text.find(&format!("<g {SVG_PIN}")).unwrap();
    let end = first + text[first..].find("</g>").unwrap() + 4;
    let v = back(&format!("{}{}", &text[..first], &text[end..]));
    assert_eq!(v.pins.iter().map(|q| (q.label.as_str(), q.pos)).collect::<Vec<_>>(), [("V1", p(4.0, 8.0)), ("W1", p(8.0, 4.0))]);
    assert!(v.bridges.is_empty());
    assert_eq!(v.pin_directions, [(0, 4)].into());
    assert_eq!(v.prims.last(), Some(&Prim::Line { a: p(0.0, 0.0), b: p(1.0, 0.0), dashed: Dash::Solid, color: Some([0, 0, 255]), width: 1.0 }));
}

#[test]
fn the_bridges_are_the_lines_of_their_layer() {
    let u = full();
    let text = symbol_svg(&u, false);
    for name in [GRAPHICS, BRIDGES, PINS] {
        assert_eq!(text.matches(&format!("inkscape:label=\"{name}\"")).count(), 1);
    }
    // Its connection point moved: the bridge stays at it.
    assert_eq!(back(&text.replace("translate(8 4)", "translate(8 12)")).bridges, [(0, 2)]);
    let line = text.lines().find(|l| l.contains(BRIDGE)).unwrap();
    // Deleted, moved to another connection point, drawn with a pen nearly from point to point.
    assert!(back(&text.replace(line, "")).bridges.is_empty());
    assert_eq!(back(&text.replace(line, &line.replace("x2=\"8\"", "x2=\"4\""))).bridges, [(0, 1)]);
    let pen = |d: &str| back(&text.replace(line, &format!("{line}<path d=\"{d}\" stroke=\"red\"/>")));
    let v = pen("M 4.1,4 L 7.8,4.1");
    assert_eq!((v.bridges, v.prims.len()), (vec![(0, 2), (1, 2)], u.prims.len()));
    // One that links nothing is a graphic.
    let v = pen("M 4,4 L 6,9");
    assert_eq!((v.bridges, v.prims.len()), (vec![(0, 2)], u.prims.len() + 1));
}

#[test]
fn the_grid_is_a_locked_layer_that_is_not_read() {
    let u = full();
    let text = symbol_svg(&u, true);
    assert!(text.contains("sodipodi:insensitive=\"true\" data-oec-layer=\"Grid\"") && text.contains("M 0 ") && text.contains("M 4 "), "{text}");
    assert!(!symbol_svg(&u, false).contains("Grid"));
    assert_eq!(back(&text), u);
}

#[test]
fn the_texts_of_a_connection_point_change_its_fields() {
    let pin = |label: &str| UserPin { pos: p(4.0, 4.0), label: label.into(), ..Default::default() };
    let u = UserSymbol { pins: vec![pin("U1")], pin_directions: [(0, 5)].into(), ..Default::default() };
    let text = symbol_svg(&u, false);
    assert!(text.contains(">CONTACT_DIRECTION: up down<"), "{text}");
    let changed = text
        .replace(">U1<", "><tspan>L1 &amp; N</tspan><")
        .replace("DESIGNATION_SIDE: auto", "DESIGNATION_SIDE: Below")
        .replace("CONTACT_DIRECTION: up down", "CONTACT_DIRECTION: left, right")
        .replace("INTERNAL: no", "INTERNAL: yes")
        .replace("FLUID_PORT: none", "FLUID_PORT: pilot")
        .replace(">WHEN: <", ">WHEN: n > 1<");
    let v = back(&changed);
    assert_eq!(v.pins, [UserPin { internal: true, when: "n > 1".into(), ..pin("L1 & N") }]);
    assert_eq!((v.pin_directions, v.pin_label_sides, v.fluid_ports), ([(0, 10)].into(), [(0, LabelSide::Below)].into(), [(0, PortKind::Pilot)].into()));

    // A value that is none keeps the one before and is told.
    let parts = symbol_parts(&text.replace("up down", "sideways")).unwrap();
    assert_eq!(parts.skipped, 1);
    assert_eq!(back(&text.replace("up down", "sideways")), back(&text));
    // Without its texts a connection point keeps its data; one without a designation, or with an odd one, comes back.
    let bare = text.lines().filter(|l| !l.starts_with("<text")).collect::<String>();
    assert_eq!(back(&bare).pins, u.pins);
    for label in ["", "WHEN: x", " U1 "] {
        assert_eq!(back(&symbol_svg(&UserSymbol { pins: vec![pin(label)], ..Default::default() }, false)).pins, [pin(label)]);
    }
}

#[test]
fn a_drawing_of_another_program_gives_colours_widths_line_types_and_texts() {
    let svg = r##"<?xml version="1.0"?><!-- <line x1="0"/> --><svg width="20mm" height="10mm" viewBox="0 0 40 20">
        <g stroke="#00f" stroke-width="2" stroke-dasharray="8 2 1 2"><line x1="10" y1="10" x2="30" y2="10"/></g>
        <text x="10" y="20" style="font-size:5px;text-anchor:middle"><tspan x="10" y="20">A &amp; B</tspan></text>
        <image x="0" y="0" width="1" height="1" href="photo.png"/>
    </svg>"##;
    let parts = symbol_parts(svg).unwrap();
    assert_eq!(parts.skipped, 1, "a picture beside the drawing");
    assert!(matches!(&parts.prims[0], Prim::Line { dashed: Dash::DashDot, color: Some([0, 0, 255]), width, a, b } if *width == 1.0 && b.x - a.x == 10.0), "{:?}", parts.prims);
    assert!(matches!(&parts.prims[1], Prim::Text { text, anchor: Anchor::Center, .. } if text == "A & B"), "{:?}", parts.prims);
    assert!(symbol_parts("<html></html>").is_err());
}

#[test]
fn the_fills_of_a_logo_are_read_as_they_are_drawn() {
    let parts = |body: &str| symbol_parts(&format!("<svg viewBox=\"0 0 40 40\">{body}</svg>")).unwrap().prims;
    let filled = |prim: &Prim, color: Option<[u8; 3]>| matches!(prim, Prim::Poly { fill: true, color: c, paint, .. } if *c == color && paint.no_stroke);
    // Black without a fill given, white and named colours, nothing for a box without a fill and a stroke.
    let prims = parts(r##"<path d="M0 0h40v40H0z" fill="none"/><rect width="9" height="9"/><rect width="8" height="8" fill="#fff"/><rect width="7" height="7" fill="tomato"/><rect width="6" height="6" fill="hsl(120, 100%, 25%)"/>"##);
    assert_eq!(prims.len(), 4, "{prims:?}");
    for (prim, color) in prims.iter().zip([None, Some([255, 255, 255]), Some([255, 99, 71]), Some([0, 128, 0])]) {
        assert!(filled(prim, color), "{prim:?}");
    }
    // A ring inside that is not closed is left out too.
    let prims = parts(r#"<path d="M0 0L30 0L30 30L0 30M10 10L10 20L20 20L20 10"/>"#);
    assert!(matches!(&prims[..], [Prim::Poly { pts, .. }] if pts.len() > 8), "{prims:?}");
}

#[test]
fn a_drawing_of_another_program_keeps_its_size() {
    // A box of 32 x 12 units on a grid of 4.
    let size = |root: &str| {
        let svg = format!("<svg {root}><g transform=\"translate(4 0)\"><rect y=\"4\" width=\"32\" height=\"12\" fill=\"none\" stroke=\"black\"/></g></svg>");
        symbol_parts(&svg).unwrap().size()
    };
    // As Inkscape writes a document in mm.
    assert_eq!(size(r#"width="40mm" height="20mm" viewBox="0 0 40 20""#), p(32.0, 12.0));
    let px = 25.4 / 96.0;
    for (root, x, y) in [
        // A view box in other units than the size.
        (r#"width="40mm" height="20mm" viewBox="0 0 400 200""#, 0.1, 0.1),
        (r#"width="4cm" height="2cm" viewBox="10 10 20 10""#, 2.0, 2.0),
        (r#"width="1in" height="0.5in" viewBox="0 0 40 20""#, 0.635, 0.635),
        // 40 px in every unit, and a drawing without a size.
        (r#"width="40" height="20" viewBox="0 0 40 20""#, px, px),
        (r#"width="40px" height="20px""#, px, px),
        (r#"width="30pt" height="15pt" viewBox="0 0 40 20""#, px, px),
        (r#"width="2.5pc" height="1.25pc" viewBox="0 0 40 20""#, px, px),
        (r#"width="100%" height="100%" viewBox="0 0 40 20""#, px, px),
        (r#"viewBox="0 0 40 20""#, px, px),
        ("", px, px),
        // A size in px that is not the view box.
        (r#"width="80" height="40" viewBox="0 0 40 20""#, 2.0 * px, 2.0 * px),
        // Without a view box a unit is a pixel, whatever the size.
        (r#"width="40mm" height="20mm""#, px, px),
        // One side gives the other.
        (r#"width="80mm" viewBox="0 0 40 20""#, 2.0, 2.0),
        (r#"height="40mm" viewBox="0 0 40 20""#, 2.0, 2.0),
        // A page of another shape than the view box.
        (r#"width="40mm" height="40mm" viewBox="0 0 40 20""#, 1.0, 1.0),
        (r#"width="40mm" height="40mm" viewBox="0 0 40 20" preserveAspectRatio="xMidYMid slice""#, 2.0, 2.0),
        (r#"width="40mm" height="40mm" viewBox="0 0 40 20" preserveAspectRatio="none""#, 1.0, 2.0),
    ] {
        assert!(size(root).dist(p(32.0 * x, 12.0 * y)) < 1e-3, "{root}: {:?}", size(root));
    }
    // The symbol OpenECraft wrote stays in mm without a size.
    let u = UserSymbol { prims: vec![line(None, 0.0, Dash::Solid)], ..Default::default() };
    let text = symbol_svg(&u, false);
    let start = text.find(" width=").unwrap();
    let end = text.find(" viewBox=").unwrap();
    assert_eq!(back(&format!("{}{}", &text[..start], &text[end..])).prims, u.prims);
}
