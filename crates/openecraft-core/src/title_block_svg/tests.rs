use super::*;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x04\0\0\0\x02\x08\x02\0\0\0";

fn items() -> Vec<FormItem> {
    let rev = Show { filled: "{rev.2.name}".into(), page_types: vec!["schematic".into()] };
    let text = |text: &str, bold: bool, max_width, angle, color| FormItem::Text {
        pos: p(12.3, 4.56),
        text: text.into(),
        size: 2.5,
        anchor: Anchor::Center,
        label: !bold,
        max_width,
        width_factor: 0.8,
        bold,
        italic: bold,
        angle,
        color,
        show: rev.clone(),
    };
    let rect = |width, fill, color, dashed| FormItem::Rect { a: p(1.0, 2.0), b: p(31.5, 9.25), width, fill, color, dashed, show: rev.clone() };
    let ring = |o: f32, s: f32| vec![p(o, o), p(o + s, o), p(o + s * 0.4, o + s)];
    vec![
        FormItem::Line { a: p(0.1, 0.0), b: p(400.0, 1.0 / 3.0), width: 0.5, color: None, dashed: true, show: rev.clone() },
        FormItem::Line { a: p(0.0, 0.0), b: p(0.0, 32.0), width: 0.25, color: Some([0, 0, 0]), dashed: false, show: Show::default() },
        rect(0.35, false, Some([200, 0, 0]), true),
        rect(0.0, true, None, false),
        rect(0.5, true, Some([1, 2, 3]), false),
        rect(0.0, false, None, false),
        text("{page.description} <a> & \"b\"", false, 40.0, 0.0, None),
        text("Two\nlines", true, 0.0, 90.0, Some([0, 0, 255])),
        text("", false, 0.0, 0.0, None),
        FormItem::image(p(100.0, 0.0), p(130.0, 30.0), crate::graphics::picture("logo.png", PNG)),
        FormItem::image(p(140.0, 0.0), p(170.0, 30.0), None),
        FormItem::Qr { a: p(200.0, 1.0), size: 20.0, text: "{page.document}".into(), show: Show::default() },
        FormItem::Area { pts: ring(230.0, 20.0), holes: Vec::new(), color: Some([9, 8, 7]), show: rev.clone() },
        FormItem::Area { pts: ring(260.0, 20.0), holes: vec![ring(265.0, 5.0)], color: None, show: rev },
    ]
}

#[test]
fn a_title_block_comes_back_whole() {
    let items = items();
    let text = title_block_svg("Firm \"A\" & B", &items);
    let back = title_block_items(&text).unwrap();
    assert_eq!(back.items, items, "{text}");
    assert!(back.skipped.is_empty());
}

#[test]
fn a_changed_element_keeps_its_other_settings() {
    let item = |text: &str, color| FormItem::Text { pos: p(10.0, 5.0), text: text.into(), size: 2.5, anchor: Anchor::Left, label: true, max_width: 40.0, width_factor: 1.0, bold: true, italic: false, angle: 0.0, color, show: Show { filled: "{rev.1.name}".into(), ..Default::default() } };
    let svg = title_block_svg("Firm", &[item("Drawn", None)]);
    let end = svg.rfind("Drawn").unwrap();
    let svg = format!("{}Checked{}", &svg[..end], &svg[end + 5..]).replace("fill=\"#000000\"", "fill=\"#ff0000\"");
    assert_eq!(title_block_items(&svg).unwrap().items, [item("Checked", Some([255, 0, 0]))]);
}

#[test]
fn moved_elements_and_new_ones_are_read() {
    let qr = |x: f32| FormItem::Qr { a: p(x, 1.0), size: 20.0, text: "{page}".into(), show: Show::default() };
    let line = |y: f32| FormItem::Line { a: p(0.0, y), b: p(50.0, y), width: 0.5, color: None, dashed: false, show: Show { filled: "{rev.1.name}".into(), ..Default::default() } };
    let svg = title_block_svg("Firm", &[qr(10.0), line(4.0)])
        .replace(&format!("<g {SVG_GRAPHIC}"), &format!("<g transform=\"translate(5 0)\" {SVG_GRAPHIC}"))
        .replace(" y1=\"4\"", " y1=\"6\"")
        .replace(" y2=\"4\"", " y2=\"6\"")
        .replace("</svg>", "<circle cx=\"5\" cy=\"5\" r=\"2\" fill=\"blue\" stroke=\"none\"/><image width=\"9\" height=\"9\" href=\"a/logo.png\"/></svg>");
    let back = title_block_items(&svg).unwrap();
    assert_eq!(back.items[..2], [qr(15.0), line(6.0)]);
    assert!(matches!(&back.items[2..], [FormItem::Area { pts, color: Some([0, 0, 255]), .. }] if pts.len() == 24));
    assert_eq!(back.skipped, ["logo.png"]);
}

#[test]
fn a_drawn_logo_keeps_its_holes_and_gets_no_outline() {
    // The letter D as a drawing program writes it: a path with two rings the opposite way round and only a fill.
    let line = FormItem::Line { a: p(0.0, 0.0), b: p(50.0, 0.0), width: 0.5, color: None, dashed: false, show: Show::default() };
    let with = |d: &str, style: &str| title_block_svg("Firm", std::slice::from_ref(&line)).replace("</svg>", &format!("<path d=\"{d}\" style=\"{style}\"/></svg>"));
    let read = |svg: String| title_block_items(&svg).unwrap().items[1..].to_vec();
    let d = "m 10,10 v 10 h 8 l 2,-5 z m 1,3 h 3 v 3 h -3 z";
    let area = |items: &[FormItem], holes: usize| matches!(items, [FormItem::Area { pts, holes: h, color: Some([237, 33, 36]), .. }] if pts.len() == 4 && h.len() == holes);
    let items = read(with(d, "fill:#ed2124;stroke-width:0.16"));
    assert!(area(&items, 1), "{items:?}");
    // The same way round it is filled, unless by the even-odd rule.
    let d = "m 10,10 v 10 h 8 l 2,-5 z m 1,3 v 3 h 3 v -3 z";
    assert_eq!(read(with(d, "fill:#ed2124")).len(), 2);
    assert!(area(&read(with(d, "fill:#ed2124;fill-rule:evenodd")), 1));
    // Two shapes beside each other stay two.
    assert_eq!(read(with("m 10,10 h 2 v 2 z m 9,0 h 2 v 2 z", "fill:#ed2124")).len(), 2);
}

#[test]
fn any_other_drawing_is_refused() {
    assert!(title_block_items("<svg><line x1=\"0\" y1=\"0\" x2=\"9\" y2=\"0\"/></svg>").is_err());
    assert!(title_block_items("0\nSECTION\n").is_err());
}
