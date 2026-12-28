use super::*;

/// A DXF file from `code value` lines: tables, blocks and entities.
fn drawing(tables: &str, blocks: &str, entities: &str) -> String {
    let body = |s: &str| s.trim().lines().flat_map(|l| l.trim().splitn(2, ' ').map(str::to_string).collect::<Vec<_>>()).collect::<Vec<_>>().join("\n");
    let mut out = String::new();
    for (name, content) in [("TABLES", tables), ("BLOCKS", blocks), ("ENTITIES", entities)] {
        out.push_str(&format!("0\nSECTION\n2\n{name}\n"));
        if !content.trim().is_empty() {
            out.push_str(&body(content));
            out.push('\n');
        }
        out.push_str("0\nENDSEC\n");
    }
    out.push_str("0\nEOF\n");
    out
}

const TABLES: &str = "0 TABLE\n2 LAYER\n0 LAYER\n2 FRAME\n70 0\n0 LAYER\n2 HELP\n70 0\n290 0\n0 LAYER\n2 OFF\n70 0\n62 -1\n0 LAYER\n2 FROZEN\n70 1\n0 ENDTAB
    0 TABLE\n2 STYLE\n0 STYLE\n2 NARROW\n70 0\n40 0\n41 0.8\n0 ENDTAB";

/// A 400 x 35 title strip in a block with a border around the sheet, a label in a
/// narrow style, fields (one invisible), a logo block (once more on a layer that is
/// off), a construction line, lines on layers off and frozen, a multiline text, an
/// aligned text and a hatch.
const BLOCKS: &str = "0 BLOCK\n2 LOGO\n10 0\n20 0\n0 CIRCLE\n10 0\n20 0\n40 5\n0 ENDBLK
    0 BLOCK\n2 STRIP\n10 0\n20 0
    0 LINE\n8 FRAME\n10 0\n20 0\n11 0\n21 280
    0 LINE\n8 FRAME\n10 0\n20 20\n11 400\n21 20
    0 LINE\n8 FRAME\n10 0\n20 20\n11 400\n21 20
    0 LWPOLYLINE\n90 4\n70 1\n10 200\n20 0\n10 400\n20 0\n10 400\n20 35\n10 200\n20 35
    0 LWPOLYLINE\n90 2\n70 0\n10 100\n20 5\n42 1\n10 110\n20 5
    0 LINE\n8 HELP\n10 0\n20 10\n11 400\n21 10
    0 TEXT\n8 FRAME\n7 NARROW\n10 225\n20 30\n40 1.5\n1 SCALE
    0 TEXT\n10 390\n20 5\n40 2.5\n50 90\n1 SHEET
    0 TEXT\n10 120\n20 30\n40 2\n1 JOB DESCRIPTION
    0 ATTDEF\n10 300\n20 10\n11 300\n21 10\n40 3.5\n41 0.8\n72 1\n74 2\n1 TITLE\n3 Title\n2 DRAWINGTITLE1
    0 ATTDEF\n10 250\n20 10\n40 2.5\n1 X\n3 Other\n2 OTHERFIELD
    0 INSERT\n2 LOGO\n10 20\n20 15\n41 2\n42 2
    0 INSERT\n8 OFF\n2 LOGO\n10 60\n20 15
    0 LINE\n8 OFF\n10 0\n20 12\n11 400\n21 12
    0 LINE\n8 frozen\n10 0\n20 14\n11 400\n21 14
    0 MTEXT\n10 150\n20 5\n40 2\n41 50\n71 1\n1 NOTES
    0 TEXT\n10 160\n20 20\n11 190\n21 20\n40 2\n72 3\n1 ALIGNED
    0 ATTDEF\n10 350\n20 25\n40 2\n70 1\n1 H\n3 Hidden\n2 HIDDENFIELD
    0 HATCH\n2 SOLID
    0 ENDBLK";

fn map() -> HashMap<String, String> {
    mapping("drawingtitle1 = {page.description}; JOB DESCRIPTION={prop:project.description};")
}

fn texts(tb: &TitleBlock) -> Vec<(P, String, f32, Anchor, f32, f32)> {
    tb.items
        .iter()
        .filter_map(|i| match i {
            FormItem::Text { pos, text, size, anchor, width_factor, angle, .. } => Some((*pos, text.clone(), *size, *anchor, *width_factor, *angle)),
            _ => None,
        })
        .collect()
}

fn lines(tb: &TitleBlock) -> Vec<(P, P)> {
    tb.items.iter().filter_map(|i| if let FormItem::Line { a, b, .. } = i { Some((*a, *b)) } else { None }).collect()
}

fn near(a: P, b: P) -> bool {
    (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() < 0.01
}

#[test]
fn a_block_becomes_a_title_block() {
    let text = drawing(TABLES, BLOCKS, "");
    let tb = read(&text, Some("strip"), &map(), Some(area("0,0,400,35").unwrap()), 1.0).unwrap();
    assert_eq!((tb.width, tb.height), (400.0, 35.0));
    // The separator once (it is drawn twice), the closed rectangle, the bulge as an arc,
    // the logo's circle; the border cut at the edge of the area, the lines not plotted
    // (not to plot, off, frozen in any case) left out.
    let l = lines(&tb);
    assert_eq!(l.iter().filter(|(a, b)| near(*a, p(0.0, 15.0)) && near(*b, p(400.0, 15.0))).count(), 1);
    assert!(l.contains(&(p(0.0, 35.0), p(0.0, 0.0))), "{l:?}");
    assert!(!l.iter().any(|(a, b)| a.y > 35.0 || b.y > 35.0 || [25.0, 23.0, 21.0].iter().any(|y| near(*a, p(0.0, *y)) && near(*b, p(400.0, *y)))));
    assert!(l.contains(&(p(200.0, 35.0), p(400.0, 35.0))) && l.contains(&(p(200.0, 0.0), p(200.0, 35.0))));
    let arc: Vec<&(P, P)> = l.iter().filter(|(a, b)| a.x >= 100.0 && b.x <= 110.0 && a.y > 29.0).collect();
    assert!(arc.len() >= 8 && arc.iter().all(|(a, b)| (a.dist(p(105.0, 30.0)) - 5.0).abs() < 0.01 && (b.dist(p(105.0, 30.0)) - 5.0).abs() < 0.01), "{arc:?}");
    assert!(near(arc[0].0, p(100.0, 30.0)) && near(arc[arc.len() - 1].1, p(110.0, 30.0)));
    // Counter-clockwise from left to right: the half circle below the chord, y down.
    assert!(arc.iter().all(|(a, _)| a.y >= 30.0 - 0.01));
    // Scaled by 2 around its insertion point.
    let logo: Vec<&(P, P)> = l.iter().filter(|(a, _)| a.dist(p(20.0, 20.0)) < 10.5).collect();
    assert!(logo.len() >= 8 && logo.iter().all(|(a, b)| (a.dist(p(20.0, 20.0)) - 10.0).abs() < 0.01 && (b.dist(p(20.0, 20.0)) - 10.0).abs() < 0.01), "{logo:?}");
    // Its circle on layer 0 takes the layer of the reference: off, so not drawn.
    assert!(!l.iter().any(|(a, _)| a.dist(p(60.0, 20.0)) < 5.5), "{l:?}");
    let t = texts(&tb);
    // The label keeps its narrow style and its place, the middle of its line.
    let scale = t.iter().find(|x| x.1 == "SCALE").unwrap();
    assert!(near(scale.0, p(225.0, 4.25)) && (scale.2 - 1.5).abs() < 1e-4 && scale.4 == 0.8, "{scale:?}");
    // Fields and texts become placeholders, by tag (any case) and by text.
    let title = t.iter().find(|x| x.1 == "{page.description}").unwrap();
    assert!(near(title.0, p(300.0, 25.0)) && title.3 == Anchor::Center && title.4 == 0.8, "{title:?}");
    assert!(t.iter().any(|x| x.1 == "{prop:project.description}"));
    assert_eq!(t.iter().find(|x| x.1 == "SHEET").unwrap().5, 90.0);
    // 41 of a multiline text is the width of its frame, not a width factor.
    assert_eq!(t.iter().find(|x| x.1 == "NOTES").unwrap().4, 1.0);
    // An aligned text runs from its first point, fitted into the length to the second.
    let aligned = tb.items.iter().find_map(|i| match i {
        FormItem::Text { pos, text, anchor, max_width, .. } if text == "ALIGNED" => Some((*pos, *anchor, *max_width)),
        _ => None,
    });
    assert_eq!(aligned, Some((p(160.0, 14.0), Anchor::Left, 30.0)));
    // An attribute without a placeholder is left out and named; an invisible one is not
    // drawn.
    assert!(!t.iter().any(|x| x.1 == "X" || x.1 == "H"));
    assert_eq!((tb.unmapped.clone(), tb.skipped.clone()), (vec!["OTHERFIELD".to_string()], vec!["HATCH".to_string()]));
}

#[test]
fn inserts_bring_their_attributes() {
    // The strip inserted in the drawing: its fields come as attributes with values.
    let blocks = "0 BLOCK\n2 TB\n10 0\n20 0\n0 LINE\n10 0\n20 0\n11 100\n21 0\n0 ATTDEF\n10 5\n20 5\n40 2\n1 -\n2 JOBNO\n0 ENDBLK";
    let entities = "0 INSERT\n66 1\n2 TB\n10 50\n20 100
        0 ATTRIB\n10 55\n20 105\n40 2\n1 4711\n2 JOBNO\n0 SEQEND";
    let text = drawing("", blocks, entities);
    let tb = read(&text, None, &mapping("JOBNO={project}"), None, 1.0).unwrap();
    let t = texts(&tb);
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].1, "{project}");
    // Without an area: the extents of what is read, in the bottom right corner of the
    // title block area.
    assert_eq!((tb.width, tb.height), (100.0, 6.0));
    assert!(near(t[0].0, p(305.0, 26.0)), "{t:?}");
    assert!(lines(&tb).contains(&(p(300.0, 32.0), p(400.0, 32.0))));
}

#[test]
fn a_drawing_of_a_title_block_brings_its_fields() {
    // A title block written as a drawing of its own: its fields are attribute definitions.
    let entities = "0 LINE\n10 0\n20 0\n11 100\n21 0
        0 ATTDEF\n10 5\n20 5\n40 2\n1 -\n3 Job\n2 JOBNO
        0 ATTDEF\n10 50\n20 5\n40 2\n1 -\n3 Other\n2 OTHER";
    let tb = read(&drawing("", "", entities), None, &mapping("JOBNO={project}"), None, 1.0).unwrap();
    assert_eq!(texts(&tb).iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), ["{project}"]);
    assert_eq!(tb.unmapped, ["OTHER"]);
}

#[test]
fn lines_over_the_area_are_cut_at_its_edges() {
    // A sheet frame with the title block in its bottom right corner: the border and a
    // separator running on give the outer edges and the separator of the block.
    let entities = "0 LWPOLYLINE\n90 4\n70 1\n10 0\n20 0\n10 420\n20 0\n10 420\n20 297\n10 0\n20 297
        0 LINE\n10 240\n20 0\n11 240\n21 40
        0 LINE\n10 240\n20 40\n11 420\n21 40
        0 LINE\n10 200\n20 20\n11 420\n21 20
        0 LINE\n10 100\n20 100\n11 200\n21 200";
    let tb = read(&drawing("", "", entities), None, &HashMap::new(), Some(area("240,0,420,40").unwrap()), 1.0).unwrap();
    let l = lines(&tb);
    // 180 mm wide: at the right of the 400 mm title block area.
    let want = [(p(220.0, 40.0), p(400.0, 40.0)), (p(400.0, 40.0), p(400.0, 0.0)), (p(220.0, 40.0), p(220.0, 0.0)), (p(220.0, 0.0), p(400.0, 0.0)), (p(220.0, 20.0), p(400.0, 20.0))];
    assert_eq!(l.len(), want.len(), "{l:?}");
    assert!(want.iter().all(|(a, b)| l.iter().any(|(c, d)| near(*a, *c) && near(*b, *d))), "{l:?}");
}

#[test]
fn multiline_texts_stand_on_their_attachment_point() {
    // Bottom left and middle left, two lines: the last line ends on the point, the
    // middle of both lines lies on it.
    let entities = "0 LINE\n10 0\n20 0\n11 100\n21 32
        0 MTEXT\n10 10\n20 10\n40 2.5\n71 7\n1 A\\PB
        0 MTEXT\n10 50\n20 10\n40 2.5\n71 4\n1 C\\PD
        0 MTEXT\n10 80\n20 10\n40 2.5\n71 7\n1 E";
    let tb = read(&drawing("", "", entities), None, &HashMap::new(), Some(area("0,0,100,32").unwrap()), 1.0).unwrap();
    let t = texts(&tb);
    let first = |s: &str| t.iter().find(|x| x.1 == s).unwrap().clone();
    // Forms draw the further lines 1.4 times the size below the first one; y down.
    let (bottom, middle, single) = (first("A\nB"), first("C\nD"), first("E"));
    assert!((bottom.0.y + bottom.2 * 1.4 - (32.0 - 11.25)).abs() < 1e-3, "{bottom:?}");
    assert!((middle.0.y + middle.2 * 0.7 - 22.0).abs() < 1e-3, "{middle:?}");
    assert!((single.0.y - (32.0 - 11.25)).abs() < 1e-3, "{single:?}");
}

#[test]
fn line_weights_by_layer_block_and_polyline_width() {
    let tables = "0 TABLE\n2 LAYER\n0 LAYER\n2 FRAME\n70 0\n370 70\n0 ENDTAB";
    let blocks = "0 BLOCK\n2 THIN\n10 0\n20 0\n0 LINE\n370 -2\n10 0\n20 0\n11 100\n21 0\n0 ENDBLK";
    let entities = "0 LINE\n8 FRAME\n10 0\n20 0\n11 100\n21 0
        0 LINE\n8 FRAME\n370 -1\n10 0\n20 5\n11 100\n21 5
        0 LINE\n8 FRAME\n370 35\n10 0\n20 10\n11 100\n21 10
        0 LINE\n370 -3\n10 0\n20 15\n11 100\n21 15
        0 LWPOLYLINE\n90 2\n70 0\n43 1\n10 0\n20 20\n10 100\n20 20
        0 INSERT\n2 THIN\n370 50\n10 0\n20 25";
    let tb = read(&drawing(tables, blocks, entities), None, &HashMap::new(), None, 1.0).unwrap();
    // By drawing y: y down, at the bottom of the 32 mm title block area.
    let weight = |y: f32| tb.items.iter().find_map(|i| match i {
        FormItem::Line { a, width, .. } if (a.y - (32.0 - y)).abs() < 0.01 => Some(*width),
        _ => None,
    });
    assert_eq!([0.0, 5.0, 10.0, 15.0, 20.0, 25.0].map(weight), [Some(0.7), Some(0.7), Some(0.35), Some(0.25), Some(1.0), Some(0.5)]);
}

#[test]
fn mapping_area_and_errors() {
    let m = mapping(" A = {project} ;B={page};;=x;C");
    assert_eq!((m.get("A").map(String::as_str), m.get("B").map(String::as_str), m.len()), (Some("{project}"), Some("{page}"), 2));
    assert_eq!(area("0, 0, 400, 35"), Ok([0.0, 0.0, 400.0, 35.0]));
    assert!(area("0,0,400").is_err() && area("1,1,1,5").is_err());
    let text = drawing("", BLOCKS, "");
    assert!(read(&text, Some("NONE"), &map(), None, 1.0).unwrap_err().contains("NONE"));
    assert!(read(&text, Some("STRIP"), &map(), Some([1000.0, 1000.0, 1100.0, 1050.0]), 1.0).unwrap_err().contains("nothing"));
}

/// The elements of drawing entities read at 1:`scale`.
fn read_at(tables: &str, blocks: &str, entities: &str, scale: f32) -> TitleBlock {
    read(&drawing(tables, blocks, entities), None, &HashMap::new(), None, scale).unwrap()
}

#[test]
fn a_drawing_at_a_scale_comes_in_its_size_on_paper() {
    let entities = "0 LINE\n370 50\n10 0\n20 0\n11 3600\n21 0
        0 LINE\n10 0\n20 0\n11 0\n21 600
        0 LWPOLYLINE\n90 2\n70 0\n43 10\n10 0\n20 300\n10 3600\n20 300
        0 TEXT\n10 100\n20 100\n40 36\n1 Title";
    let tb = read_at("", "", entities, 1.0);
    assert_eq!(suggested_scale(&tb), 20.0, "at 1:10 it fits, but its texts are 3.6 mm high");
    let tb = read_at("", "", entities, 20.0);
    assert_eq!((tb.width, tb.height, suggested_scale(&tb)), (180.0, 30.0, 1.0));
    assert!((texts(&tb)[0].2 - 1.8).abs() < 1e-4);
    // A line weight is one on paper, the width of a polyline is drawn.
    let widths: Vec<f32> = tb.items.iter().filter_map(|i| if let FormItem::Line { width, .. } = i { Some(*width) } else { None }).collect();
    assert!(widths.len() == 3 && widths.iter().zip([0.5, 0.25, 0.5]).all(|(w, want)| (w - want).abs() < 1e-4), "{widths:?}");
    let area = Some([0.0, 0.0, 1800.0, 600.0]);
    assert_eq!(read(&drawing("", "", entities), None, &HashMap::new(), area, 20.0).unwrap().width, 90.0, "the area is in drawing units");
    for scale in [0.0, -1.0, f32::NAN] {
        assert!(read(&drawing("", "", entities), None, &HashMap::new(), None, scale).is_err());
    }
}

#[test]
fn colours_come_from_the_element_its_layer_or_its_block() {
    let tables = "0 TABLE\n2 LAYER\n0 LAYER\n2 RED\n70 0\n62 1\n0 ENDTAB";
    let blocks = "0 BLOCK\n2 B\n10 0\n20 0\n0 LINE\n62 0\n10 0\n20 0\n11 100\n21 0\n0 ENDBLK";
    let entities = "0 LINE\n8 RED\n10 0\n20 5\n11 100\n21 5
        0 LINE\n8 RED\n62 5\n10 0\n20 10\n11 100\n21 10
        0 LINE\n8 RED\n62 7\n10 0\n20 15\n11 100\n21 15
        0 INSERT\n2 B\n62 3\n10 0\n20 20
        0 TEXT\n420 20680\n10 5\n20 25\n40 2\n1 T";
    let tb = read_at(tables, blocks, entities, 1.0);
    let line = |y: f32| tb.items.iter().find_map(|i| match i {
        FormItem::Line { a, color, .. } if (a.y - (TITLE_H.max(tb.height) - y + 5.0)).abs() < 0.01 => Some(*color),
        _ => None,
    });
    assert_eq!([5.0, 10.0, 15.0, 20.0].map(line), [Some(Some([255, 0, 0])), Some(Some([0, 0, 255])), Some(None), Some(Some([0, 255, 0]))]);
    assert!(tb.items.iter().any(|i| matches!(i, FormItem::Text { color: Some([0, 80, 200]), .. })));
}

#[test]
fn a_level_solid_is_a_filled_rectangle() {
    let level = "0 SOLID\n62 3\n10 10\n20 10\n11 30\n21 10\n12 10\n22 20\n13 30\n23 20";
    let turned = "0 SOLID\n10 50\n20 0\n11 60\n21 10\n12 40\n22 10\n13 50\n23 20";
    let triangle = "0 SOLID\n10 0\n20 0\n11 5\n21 0\n12 0\n22 5";
    let frame = "0 LINE\n10 0\n20 0\n11 400\n21 0\n0 LINE\n10 0\n20 0\n11 0\n21 32";
    let tb = read_at("", "", &[frame, level].join("\n"), 1.0);
    let fills: Vec<_> = tb.items.iter().filter_map(|i| if let FormItem::Rect { a, b, fill: true, color, .. } = i { Some((*a, *b, *color)) } else { None }).collect();
    assert_eq!(fills, [(p(10.0, 12.0), p(30.0, 22.0), Some([0, 255, 0]))]);
    assert!(tb.skipped.is_empty());
    for other in [turned, triangle] {
        assert_eq!(read_at("", "", &[frame, other].join("\n"), 1.0).skipped, ["SOLID"], "a form has no such fill");
    }
}

#[test]
fn placeholders_written_in_the_drawing_stay() {
    let entities = "0 TEXT\n10 5\n20 5\n40 2\n1 {sheet}/{sheets}\n0 MTEXT\n10 5\n20 15\n40 2\n71 1\n1 {\\fArial;Plain}";
    let tb = read_at("", "", entities, 1.0);
    assert_eq!(texts(&tb).iter().map(|t| t.1.as_str()).collect::<Vec<_>>(), ["{sheet}/{sheets}", "Plain"]);
}

#[test]
fn a_line_or_rectangle_of_another_size_keeps_its_condition() {
    let show = Show { filled: "{rev.2.name}".into(), ..Default::default() };
    let with = |mut item: FormItem| {
        *item.show_mut() = show.clone();
        item
    };
    let line = |x1: f32, y1: f32, x2: f32, y2: f32| FormItem::line(p(x1, y1), p(x2, y2), 0.25);
    let rect = |x: f32, y: f32| FormItem::Rect { a: p(100.0, 0.0), b: p(x, y), width: 0.25, fill: false, color: None, dashed: false, show: show.clone() };
    let held = vec![with(line(0.0, 5.0, 50.0, 5.0)), rect(120.0, 10.0)];
    // The line longer, the rectangle larger to both sides, and new lines beside them.
    let mut found = vec![line(0.0, 5.0, 80.0, 5.0), line(0.0, 5.0, 0.0, 30.0), line(200.0, 0.0, 200.0, 9.0)];
    found.extend(drawn(&rect(140.0, 25.0)));
    let items = merged(held, found);
    let conditional = items.iter().filter(|i| *i.show() == show).count();
    assert_eq!((items.len(), conditional), (7, 5), "{items:?}");
    assert!(items.contains(&with(line(0.0, 5.0, 80.0, 5.0))));
}

#[test]
fn a_solid_hatch_is_a_filled_area_with_its_holes() {
    let ring = |flag: u8, pts: &[(f32, f32)]| {
        let corners: String = pts.iter().map(|(x, y)| format!("10\n{x}\n20\n{y}\n")).collect();
        format!("92\n{flag}\n72\n0\n73\n1\n93\n{}\n{corners}97\n0\n", pts.len())
    };
    let square = |x: f32, y: f32, s: f32| [(x, y), (x + s, y), (x + s, y + s), (x, y + s), (x, y)];
    let hatch = |pattern: &str, colour: &str, rings: &[String]| format!("0\nHATCH\n8\n0\n{colour}10\n0\n20\n0\n30\n0\n2\n{pattern}\n70\n1\n91\n{}\n{}75\n0\n76\n1\n98\n0\n", rings.len(), rings.concat());
    // A frame with an island in its hole, a rectangle and a pattern.
    let nested = hatch("SOLID", "62\n1\n", &[ring(3, &square(0.0, 0.0, 30.0)), ring(2, &square(5.0, 5.0, 20.0)), ring(2, &square(10.0, 10.0, 5.0))]);
    let drawing = nested + &hatch("SOLID", "62\n1\n", &[ring(3, &square(40.0, 0.0, 10.0))]) + &hatch("ANSI31", "", &[ring(3, &square(60.0, 0.0, 10.0))]);
    let block = title_block_dxf(&[FormItem::line(p(0.0, 0.0), p(9.0, 0.0), 0.25)], &[], None);
    let tb = read(&block.replacen("2\nENTITIES\n", &format!("2\nENTITIES\n{drawing}"), 1), None, &HashMap::new(), None, 1.0).unwrap();
    let areas: Vec<(usize, usize)> = tb.items.iter().filter_map(|i| if let FormItem::Area { pts, holes, .. } = i { Some((pts.len(), holes.len())) } else { None }).collect();
    assert_eq!(areas, [(4, 1)], "{:?}", tb.items);
    let filled = tb.items.iter().filter(|i| matches!(i, FormItem::Rect { fill: true, .. })).count();
    assert_eq!((filled, tb.skipped), (2, vec!["HATCH".to_string()]));
}

#[test]
fn the_spikes_of_a_hatch_over_points_are_left_out() {
    let pts = [(298.0, 179.0), (270.0, 139.0), (270.005, 139.0), (270.0, 139.0), (302.0, 111.0), (302.0, 111.005), (302.0, 111.0), (302.005, 111.0), (302.0, 111.0), (302.0, 110.995), (302.0, 111.0), (246.0, 67.0), (350.0, 87.0), (349.995, 87.0), (350.0, 87.0), (298.0, 179.0), (298.0, 178.995)];
    let ring: String = pts.iter().map(|(x, y)| format!("10\n{x}\n20\n{y}\n")).collect();
    let hatch = format!("0\nHATCH\n8\n0\n10\n0\n20\n0\n30\n0\n2\nSOLID\n70\n1\n91\n1\n92\n7\n72\n0\n73\n1\n93\n17\n{ring}97\n0\n75\n0\n76\n1\n98\n0\n");
    let block = title_block_dxf(&[FormItem::line(p(0.0, 0.0), p(9.0, 0.0), 0.25)], &[], None);
    let tb = read(&block.replacen("2\nENTITIES\n", &format!("2\nENTITIES\n{hatch}"), 1), None, &HashMap::new(), None, 1.0).unwrap();
    let corners = tb.items.iter().find_map(|i| if let FormItem::Area { pts, .. } = i { Some(pts.len()) } else { None });
    assert_eq!(corners, Some(5), "{:?}", tb.items);
}

#[test]
fn rectangles_with_a_common_side_move_together() {
    let show = Show { filled: "{rev.2.name}".into(), ..Default::default() };
    let rect = |x: f32, y: f32| FormItem::Rect { a: p(x, y), b: p(x + 20.0, y + 10.0), width: 0.25, fill: false, color: None, dashed: false, show: show.clone() };
    for (x, y) in [(120.0, 0.0), (100.0, 10.0)] {
        let held = vec![rect(100.0, 0.0), rect(x, y)];
        let mut after = held.clone();
        after.iter_mut().for_each(|item| item.translate(p(10.0, 3.0)));
        // The reader takes the common side once.
        let mut found: Vec<FormItem> = Vec::new();
        for line in after.iter().flat_map(drawn) {
            if !found.iter().any(|f| same(f, &line, p(0.0, 0.0))) {
                found.push(line);
            }
        }
        assert_eq!(found.len(), 7);
        let items = merged(held, found);
        assert_eq!(items.len(), 2, "{items:?}");
        assert!(items.iter().all(|i| *i.show() == show), "{items:?}");
    }
}

#[test]
fn codes_on_one_place_all_get_their_box() {
    let side = |x1: f32, y1: f32, x2: f32, y2: f32| FormItem::line(p(x1, y1), p(x2, y2), 0.1);
    let mut items = vec![side(10.0, 10.0, 30.0, 10.0), side(10.0, 30.0, 30.0, 30.0), side(10.0, 10.0, 10.0, 30.0), side(30.0, 10.0, 30.0, 30.0)];
    for name in ["one", "two"] {
        items.push(FormItem::Text {
            pos: p(20.0, 20.0),
            text: format!("{QR_MARK} {name}"),
            size: 2.0,
            anchor: Anchor::Left,
            label: false,
            max_width: 0.0,
            width_factor: crate::model::width_factor(1.0),
            bold: false,
            italic: false,
            angle: 0.0,
            color: None,
            show: Show::default(),
        });
    }
    let codes = with_boxes(items);
    assert!(matches!(codes.as_slice(), [FormItem::Qr { .. }, FormItem::Qr { .. }]), "{codes:?}");
}

#[test]
fn an_area_with_a_corner_that_is_not_finite_is_refused() {
    for text in ["nan,0,400,35", "0,0,inf,35", "0,0,400,1e39"] {
        assert!(area(text).is_err(), "{text}");
    }
}
