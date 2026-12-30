use super::*;
use crate::sample::demo_project;

/// (group code, value) pairs of a DXF file.
fn pairs(dxf: &str) -> Vec<(i32, &str)> {
    let lines: Vec<&str> = dxf.lines().collect();
    assert_eq!(lines.len() % 2, 0, "odd number of lines");
    lines.chunks(2).map(|c| (c[0].trim().parse().expect("group code"), c[1])).collect()
}

#[test]
fn page_as_dxf() {
    let prj = demo_project();
    let dxf = pages_dxf_with(&prj, &Analysis::build(&prj), &[1], true);
    let p = pairs(&dxf);
    assert_eq!(p.last(), Some(&(0, "EOF")));
    let count = |kind: &str| p.iter().filter(|x| **x == (0, kind)).count();
    assert_eq!(count("SECTION"), 4);
    assert_eq!(count("ENDSEC"), 4);
    assert!(count("LINE") > 50);
    assert!(count("TEXT") > 20);
    assert!(count("CIRCLE") > 0);
    assert_eq!(count("POLYLINE") + count("INSERT"), count("SEQEND"));
    // Every entity is on one of our layers (blocks are on layer 0).
    let layers: Vec<&str> = p.windows(2).filter(|w| w[0].0 == 0 && !["BLOCK", "ENDBLK"].contains(&w[0].1) && w[1].0 == 8).map(|w| w[1].1).collect();
    assert!(layers.iter().all(|l| LAYERS.iter().any(|(n, _)| n == l)), "{layers:?}");
    assert!(layers.contains(&"OEC_WIRES") && layers.contains(&"OEC_XREF"));
    // Every text in the text style of the table.
    assert!(p.windows(2).any(|w| w[0] == (0, "STYLE") && w[1] == (2, TEXT_STYLE)));
    assert_eq!(count("TEXT") + count("ATTRIB") + count("ATTDEF"), p.iter().filter(|x| **x == (7, TEXT_STYLE)).count());
    // Device tags are texts; y is flipped (page top = PAGE_H).
    assert!(p.contains(&(1, "-Q1")));
    let frame_top = p.windows(2).any(|w| w[0] == (20, "287.000") || w[1] == (20, "287.000"));
    assert!(frame_top);
}

#[test]
fn pages_side_by_side_and_unicode() {
    let prj = demo_project();
    let dxf = pages_dxf_with(&prj, &Analysis::build(&prj), &[1, 2], true);
    let max_x = pairs(&dxf).iter().filter(|(c, _)| *c == 10).filter_map(|(_, v)| v.parse::<f32>().ok()).fold(0.0, f32::max);
    assert!(max_x > 420.0 + 20.0, "{max_x}");
    assert_eq!(dxf_text("1.5 mm²"), "1.5 mm\\U+00B2");
}

#[test]
fn characters_beyond_the_basic_plane() {
    // The code has four digits: a surrogate pair.
    assert_eq!(dxf_text("Ω \u{1F600}"), "\\U+03A9 \\U+D83D\\U+DE00");
}

#[test]
fn a_symbol_alone_as_a_drawing() {
    let def = crate::symbols::builtin("no").unwrap();
    let symbol = crate::model::SymbolInst { sym: "no".into(), pos: crate::geom::p(10.0, 10.0), ..Default::default() };
    let dxf = drawing_dxf(30.0, |d| crate::render::draw_symbol(d, def, &symbol, Ink::Line));
    assert!(dxf.starts_with("0\nSECTION\n2\nHEADER\n") && dxf.ends_with("0\nENDSEC\n0\nEOF\n"));
    let p = pairs(&dxf);
    assert!(p.contains(&(0, "LINE")) && p.contains(&(8, "OEC_LINES")));
    assert!(!p.iter().any(|(c, v)| *c == 2 && v.starts_with("USER_")));
}

/// A block reference: block name and attributes (tag, value, flags).
type Reference<'a> = (&'a str, Vec<(&'a str, &'a str, &'a str)>);

/// The block references of a DXF drawing.
fn inserts<'a>(p: &[(i32, &'a str)]) -> Vec<Reference<'a>> {
    let mut out = Vec::new();
    let mut k = 0;
    while k < p.len() {
        if p[k] == (0, "INSERT") {
            let name = p[k + 1..].iter().find(|(c, _)| *c == 2).unwrap().1;
            let mut attribs = Vec::new();
            k += 1;
            while p[k] != (0, "SEQEND") {
                if p[k] == (0, "ATTRIB") {
                    let end = p[k + 1..].iter().position(|(c, _)| *c == 0).unwrap() + k + 1;
                    let get = |code: i32| p[k..end].iter().find(|(c, _)| *c == code).map_or("", |x| x.1);
                    attribs.push((get(2), get(1), get(70)));
                }
                k += 1;
            }
            out.push((name, attribs));
        }
        k += 1;
    }
    out
}

/// The block definitions of a DXF drawing: name and the tags of their attribute definitions.
fn block_defs<'a>(p: &[(i32, &'a str)]) -> Vec<(&'a str, Vec<&'a str>)> {
    let mut out = Vec::new();
    for (k, x) in p.iter().enumerate() {
        if *x == (0, "BLOCK") {
            let name = p[k + 1..].iter().find(|(c, _)| *c == 2).unwrap().1;
            let end = p[k..].iter().position(|x| *x == (0, "ENDBLK")).unwrap() + k;
            let tags = (k..end).filter(|&i| p[i] == (0, "ATTDEF")).map(|i| p[i + 1..end].iter().find(|(c, _)| *c == 2).unwrap().1).collect();
            out.push((name, tags));
        }
    }
    out
}

#[test]
fn symbols_as_blocks_with_attributes() {
    let prj = demo_project();
    let page = prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag == "-K1")).unwrap();
    let dxf = pages_dxf_with(&prj, &crate::analysis::Analysis::build(&prj), &[page], true);
    let p = pairs(&dxf);
    let refs = inserts(&p);
    let defs = block_defs(&p);
    // A block reference per symbol, with its full device tag and symbol hidden.
    let symbols: Vec<_> = prj.pages[page].symbols.iter().filter(|s| prj.symbol(&s.sym).is_some()).collect();
    assert_eq!(refs.len(), symbols.len());
    let mut tags: Vec<&str> = refs.iter().map(|(_, a)| a.iter().find(|x| x.0 == TAG_ATTRIBUTE).unwrap().1).collect();
    let mut expected: Vec<&str> = symbols.iter().map(|s| s.tag.as_str()).collect();
    tags.sort();
    expected.sort();
    assert_eq!(tags, expected);
    assert!(refs.iter().all(|(_, a)| a.iter().any(|x| x.0 == SYMBOL_ATTRIBUTE && x.2 == "1")));
    // The tag, the function text and the connection points are visible attributes.
    let k1 = refs.iter().find(|(_, a)| a.contains(&(TAG_ATTRIBUTE, "-K1", "1"))).unwrap();
    assert!(k1.1.iter().any(|x| x.0 == "TAG" && x.1.ends_with("K1") && x.2 == "0"), "{k1:?}");
    assert!(refs.iter().any(|(_, a)| a.iter().any(|x| x.0 == "PIN_1" && !x.1.is_empty())));
    assert!(refs.iter().any(|(_, a)| a.iter().any(|x| x.0 == "FUNCTION_TEXT")));
    // Every block is defined once, before it is used, with the attributes its references carry.
    assert!(p.iter().position(|x| *x == (2, "BLOCKS")) < p.iter().position(|x| *x == (2, "ENTITIES")));
    assert!(defs.len() < refs.len(), "equal symbols share a block");
    for (name, attribs) in &refs {
        assert!(name.starts_with("OEC_") && name.len() <= 31, "{name}");
        let tags = &defs.iter().find(|d| d.0 == *name).unwrap().1;
        assert_eq!(&attribs.iter().map(|x| x.0).collect::<Vec<_>>(), tags);
    }
    let mut names: Vec<&str> = defs.iter().map(|d| d.0).collect();
    names.dedup();
    assert_eq!(names.len(), defs.len());
}

#[test]
fn equal_symbols_share_a_block() {
    use crate::model::*;
    let mut prj = Project::default();
    for (id, x, rot, tag) in [(90, 40.0, 0, "-S1"), (91, 140.0, 0, "-S2"), (92, 240.0, 1, "-S3")] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: "no".into(), pos: crate::geom::p(x, 100.0), rot, tag: tag.into(), ..Default::default() });
    }
    let dxf = pages_dxf_with(&prj, &crate::analysis::Analysis::build(&prj), &[0], true);
    let p = pairs(&dxf);
    let refs = inserts(&p);
    assert_eq!(refs.len(), 3);
    // The tags differ, the graphics not: one block; turned, another one.
    assert_eq!(refs[0].0, refs[1].0);
    assert_ne!(refs[0].0, refs[2].0);
    assert_eq!(block_defs(&p).len(), 2);
    assert_eq!(refs.iter().map(|(_, a)| a.iter().find(|x| x.0 == "TAG").unwrap().1).collect::<Vec<_>>(), ["-S1", "-S2", "-S3"]);
    // The names follow from the content: the same in every export.
    assert_eq!(dxf, pages_dxf_with(&prj, &crate::analysis::Analysis::build(&prj), &[0], true));
    // Inserted at the symbol: the block holds the graphics relative to it.
    let at = p.iter().position(|x| *x == (0, "INSERT")).unwrap();
    assert!(p[at..at + 8].contains(&(10, "40.000")) && p[at..at + 8].contains(&(20, "197.000")), "{:?}", &p[at..at + 8]);
}

/// #1023: nanoCAD draws invisible attributes unless their layer is off, and heeds no alignment.
#[test]
fn hidden_attributes_are_on_a_layer_that_is_off() {
    let prj = demo_project();
    let page = prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag == "-K1")).unwrap();
    let dxf = pages_dxf_with(&prj, &Analysis::build(&prj), &[page], true);
    let p = pairs(&dxf);
    let layers: Vec<_> = p.windows(4).filter(|w| w[0] == (0, "LAYER") && w[1].0 == 2).map(|w| (w[1].1, w[3].1)).collect();
    assert!(layers.contains(&(HIDDEN_LAYER, "-8")), "{layers:?}");
    assert!(layers.iter().all(|(name, color)| color.starts_with('-') == (*name == HIDDEN_LAYER)), "{layers:?}");
    let mut hidden = 0;
    for entity in p.chunk_by(|_, b| b.0 != 0) {
        if ["ATTDEF", "ATTRIB"].contains(&entity[0].1) {
            assert_eq!(entity.contains(&(8, HIDDEN_LAYER)), entity.contains(&(70, "1")), "{entity:?}");
            hidden += entity.contains(&(70, "1")) as usize;
        } else {
            assert!(!entity.contains(&(8, HIDDEN_LAYER)), "{entity:?}");
        }
    }
    assert!(hidden > 0);
}

#[test]
fn texts_start_where_their_alignment_puts_them() {
    // The start of the baseline and the aligned point, from the anchor.
    let points = |h, v, angle| {
        let st = TextStyle { angle, ..TextStyle::plain(2.0, h, v) };
        let dxf = drawing_dxf(100.0, |d| d.styled_text(P { x: 50.0, y: 40.0 }, "A2", &st, Ink::Text));
        let p = pairs(&dxf);
        let text = p.iter().position(|x| *x == (0, "TEXT")).unwrap();
        let value = |code| p[text..].iter().find(|x| x.0 == code).unwrap().1.parse::<f32>().unwrap();
        assert_eq!(value(73), 0.0, "every text stands on its baseline");
        ((value(10) - 50.0, value(20) - 60.0), (value(11) - 50.0, value(21) - 60.0))
    };
    let near = |a: (f32, f32), b: (f32, f32)| assert!((a.0 - b.0).abs() < 0.002 && (a.1 - b.1).abs() < 0.002, "{a:?} {b:?}");
    let width = crate::text::drawn_width("A2", 2.0, false);
    let below = |v| 2.0 * crate::render::baseline(v);
    let (start, aligned) = points(Anchor::Left, VAnchor::Middle, 0.0);
    near(start, (0.0, -below(VAnchor::Middle)));
    near(aligned, start);
    let (start, aligned) = points(Anchor::Center, VAnchor::Top, 0.0);
    near(start, (-width / 2.0, -below(VAnchor::Top)));
    near(aligned, (0.0, -below(VAnchor::Top)));
    let (start, aligned) = points(Anchor::Right, VAnchor::Bottom, 0.0);
    near(start, (-width, -below(VAnchor::Bottom)));
    near(aligned, (0.0, -below(VAnchor::Bottom)));
    // Upwards: the text ends at the point, its capitals are to the left of the baseline.
    let (start, aligned) = points(Anchor::Right, VAnchor::Middle, 90.0);
    near(start, (below(VAnchor::Middle), -width));
    near(aligned, (below(VAnchor::Middle), 0.0));
}

/// #1023: nanoCAD ignores the vertical alignment of attributes, and drew the designation A2
/// below the coil of -K1 by its top as if it stood on its baseline, into the coil. Every text
/// stands on its baseline now, the aligned point on the baseline below the anchor.
#[test]
fn every_text_stands_on_its_baseline() {
    let prj = demo_project();
    let page = prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag == "-K1" && &*s.sym == "coil")).unwrap();
    let dxf = pages_dxf_with(&prj, &Analysis::build(&prj), &[page], true);
    let p = pairs(&dxf);
    let mut a2 = 0;
    for entity in p.chunk_by(|_, b| b.0 != 0) {
        let kind = entity[0].1;
        if !["TEXT", "ATTDEF", "ATTRIB"].contains(&kind) {
            continue;
        }
        let value = |code| entity.iter().find(|x| x.0 == code).map(|x| x.1);
        assert_eq!(value(if kind == "TEXT" { 73 } else { 74 }), Some("0"), "{entity:?}");
        if value(50).is_none() {
            let y = |code| value(code).unwrap().parse::<f32>().unwrap();
            assert!((y(20) - y(21)).abs() < 0.002, "the aligned point is on the baseline: {entity:?}");
        }
        a2 += (kind == "ATTRIB" && value(1) == Some("A2")) as usize;
    }
    assert!(a2 > 0, "the designation A2 is an attribute");
}

#[test]
fn exploded_symbols_keep_their_texts() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let page = prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag == "-K1")).unwrap();
    let exploded = pages_dxf_with(&prj, &an, &[page], false);
    let blocks = pages_dxf_with(&prj, &an, &[page], true);
    let (e, b) = (pairs(&exploded), pairs(&blocks));
    assert!(!e.contains(&(0, "INSERT")) && !e.contains(&(2, "BLOCKS")) && !e.contains(&(0, "ATTRIB")));
    // The texts of the exploded drawing are the texts and the visible attributes of the
    // other, the texts of a block once per reference.
    let texts = |p: &[(i32, &str)], from: usize, to: usize| -> Vec<String> {
        (from..to).filter(|&k| p[k] == (0, "TEXT") || p[k] == (0, "ATTRIB")).filter_map(|k| {
            let end = p[k + 1..].iter().position(|(c, _)| *c == 0).unwrap() + k + 1;
            (!p[k..end].contains(&(70, "1"))).then(|| p[k..end].iter().find(|(c, _)| *c == 1).unwrap().1.to_string())
        }).collect()
    };
    let start = b.iter().position(|x| *x == (2, "ENTITIES")).unwrap();
    let mut shown = texts(&b, start, b.len());
    for (name, _) in inserts(&b) {
        let def = b.iter().enumerate().position(|(i, x)| *x == (2, name) && b[..i].iter().rev().find(|(c, _)| *c == 0) == Some(&(0, "BLOCK"))).unwrap();
        let end = b[def..].iter().position(|x| *x == (0, "ENDBLK")).unwrap() + def;
        shown.extend(texts(&b, def, end));
    }
    let mut exploded_texts = texts(&e, 0, e.len());
    exploded_texts.sort();
    shown.sort();
    assert_eq!(exploded_texts, shown);
}

/// #577 review: colliding DXF names were numbered in the order of the layer list, so a
/// move swapped them, and a returned DXF put the items on the other layer.
#[test]
fn moving_a_layer_keeps_the_dxf_names_of_layers_that_collide() {
    let mut prj = Project::default();
    for name in ["Notes_1", "Notes 1"] {
        prj.layers.push(crate::graphics::Layer::new(name));
    }
    let before = exported_layers(&prj);
    assert_eq!((before["user_notes_1"].as_str(), before["user_notes_1_2"].as_str()), ("Notes 1", "Notes_1"), "byte order");
    crate::graphics::move_layer(&mut prj, "Notes 1", Some("Notes_1")).unwrap();
    assert_eq!(exported_layers(&prj), before);
}

/// A page of the demo with the plan of a 10 m wall (layer WALLS) as reference drawing.
fn page_on_plan() -> (crate::model::Project, usize, u64) {
    let mut prj = demo_project();
    let page = 1;
    let plan = ["0", "SECTION", "2", "ENTITIES", "0", "LINE", "8", "WALLS", "10", "0", "20", "0", "11", "10000", "21", "0", "0", "ENDSEC", "0", "EOF", ""].join("\n");
    let (id, _) = crate::ref_drawing::add(&mut prj, crate::ref_drawing::Owner::Page(page), "plan.dxf", &plan).unwrap();
    (prj, page, id)
}

#[test]
fn a_page_in_the_coordinates_of_its_reference_drawing() {
    let (mut prj, page, id) = page_on_plan();
    let r = prj.pages[page].graphics().ref_drawings()[0].clone();
    let line = crate::model::Shape { id: prj.new_id(), kind: crate::model::ShapeKind::Line, a: r.place(P { x: 2000.0, y: 1000.0 }), b: r.place(P { x: 4000.0, y: 1000.0 }), ..Default::default() };
    prj.pages[page].graphics_mut().shapes_mut().push(line);
    let an = Analysis::build(&prj);
    let dxf = page_dxf_in_reference(&prj, &an, page, id, false, true).unwrap();
    let p = pairs(&dxf);
    // Its ends (as a LINE or the vertices of a POLYLINE).
    let at = |x: f32, y: f32| p.windows(2).any(|w| [10, 11].contains(&w[0].0) && w[1].0 == w[0].0 + 10 && w[0].1.parse::<f32>().is_ok_and(|v| (v - x).abs() < 1.0) && w[1].1.parse::<f32>().is_ok_and(|v| (v - y).abs() < 1.0));
    assert!(at(2000.0, 1000.0) && at(4000.0, 1000.0), "the line lies where it lies in the plan");
    let layers: Vec<&str> = p.windows(2).filter(|w| w[0].0 == 0 && w[1].0 == 8).map(|w| w[1].1).collect();
    assert!(!layers.contains(&"OEC_FRAME"), "no plot frame");
    assert!(!layers.iter().any(|l| l.contains("WALLS")), "without the reference drawing");
    let with = pairs_owned(&page_dxf_in_reference(&prj, &an, page, id, true, true).unwrap());
    assert!(with.iter().any(|(c, v)| *c == 8 && v == "USER_PLAN_WALLS"), "the reference drawing on a layer of its own");
    assert!(with.iter().any(|(c, v)| *c == 11 && v.parse::<f32>().is_ok_and(|x| (x - 10000.0).abs() < 0.5)), "in its own coordinates");
    assert!(page_dxf_in_reference(&prj, &an, 0, id, false, true).is_err(), "not a reference drawing of that page");
}

fn pairs_owned(dxf: &str) -> Vec<(i32, String)> {
    pairs(dxf).into_iter().map(|(c, v)| (c, v.to_string())).collect()
}

#[test]
fn a_filled_sector_is_a_fan_of_solids() {
    let mut prj = crate::model::Project::default();
    let id = prj.new_id();
    let sector = crate::model::Shape { id, kind: crate::model::ShapeKind::Arc, a: P { x: 100.0, y: 100.0 }, b: P { x: 140.0, y: 100.0 }, sweep: 90.0, pie: true, fill: true, ..Default::default() };
    prj.pages[0].graphics_mut().shapes_mut().push(sector);
    let count = |prj: &crate::model::Project| {
        let dxf = pages_dxf_with(prj, &Analysis::build(prj), &[0], false);
        pairs(&dxf).iter().filter(|x| **x == (0, "SOLID")).count()
    };
    let filled = count(&prj);
    prj.pages[0].graphics_mut().shapes_mut()[0].fill = false;
    // One triangle from the centre per piece of the arc (90° in 5° steps).
    assert_eq!(filled - count(&prj), 18);
}

#[test]
fn a_spline_is_a_polyline_along_its_curve_in_dxf() {
    let mut prj = crate::model::Project::default();
    let id = prj.new_id();
    let pts = vec![P { x: 20.0, y: 20.0 }, P { x: 40.0, y: 30.0 }, P { x: 60.0, y: 20.0 }];
    prj.pages[0].graphics_mut().shapes_mut().push(crate::model::Shape { id, kind: crate::model::ShapeKind::Polyline, pts, spline: true, ..Default::default() });
    let vertices = |prj: &crate::model::Project| {
        let dxf = pages_dxf_with(prj, &Analysis::build(prj), &[0], false);
        pairs(&dxf).iter().filter(|x| **x == (0, "VERTEX")).count()
    };
    let curve = vertices(&prj);
    prj.pages[0].graphics_mut().shapes_mut()[0].spline = false;
    let corners = vertices(&prj);
    // R12 has no SPLINE: the curve is the line through many points along it.
    assert!(curve >= corners + 2 * 8 - 1, "{curve} {corners}");
}

#[test]
fn a_filled_arrow_head_is_a_solid_in_dxf() {
    let mut prj = crate::model::Project::default();
    let id = prj.new_id();
    let line = crate::model::Shape { id, a: P { x: 20.0, y: 20.0 }, b: P { x: 60.0, y: 20.0 }, ..Default::default() };
    prj.pages[0].graphics_mut().shapes_mut().push(line);
    let solids = |prj: &crate::model::Project| {
        let dxf = pages_dxf_with(prj, &Analysis::build(prj), &[0], false);
        pairs(&dxf).iter().filter(|x| **x == (0, "SOLID")).count()
    };
    assert_eq!(solids(&prj), 0);
    prj.pages[0].graphics_mut().shapes_mut()[0].end_arrow = crate::model::LineEnd::Filled;
    assert_eq!(solids(&prj), 1);
}

#[test]
fn a_line_type_of_the_table_is_written_as_its_strokes_on_a_continuous_layer() {
    let mut prj = crate::model::Project::default();
    prj.line_types.push(crate::graphics::LineTypeDef { name: "Long".into(), pattern: vec![3.0, -1.0], ..Default::default() });
    let mut layer = crate::graphics::Layer::new("Long lines");
    layer.set_line_type("Long", &prj.line_types);
    prj.layers.push(layer);
    let id = prj.new_id();
    prj.pages[0].graphics_mut().shapes_mut().push(crate::model::Shape { id, a: P { x: 20.0, y: 20.0 }, b: P { x: 60.0, y: 20.0 }, layer: "Long lines".into(), ..Default::default() });
    let dxf = pages_dxf_with(&prj, &Analysis::build(&prj), &[0], false);
    let pairs = pairs(&dxf);
    // Ten strokes of 3 mm, none of them dashed again by the layer.
    let at = pairs.iter().position(|x| x.0 == 2 && x.1.starts_with("USER_LONG")).unwrap();
    assert_eq!(pairs[at..].iter().take(8).find(|x| x.0 == 6).map(|x| x.1), Some("CONTINUOUS"), "{dxf}");
    let strokes = pairs.windows(2).filter(|w| w[0] == (0, "POLYLINE") && w[1].0 == 8 && w[1].1.starts_with("USER_LONG")).count();
    assert_eq!(strokes, 10, "{dxf}");
}

/// #768 review: a shape whose own line type is solid or of the table, on a layer of the DASHED type, is not dashed
/// again by its layer; a shape of the layer's line type stays dashed.
#[test]
fn a_shape_with_its_own_line_type_is_not_dashed_by_a_dashed_layer() {
    let mut prj = crate::model::Project::default();
    prj.line_types.push(crate::graphics::LineTypeDef { name: "Long".into(), pattern: vec![3.0, -1.0], ..Default::default() });
    let mut layer = crate::graphics::Layer::new("Hidden");
    layer.line_type = crate::graphics::LineType::Dashed;
    prj.layers.push(layer);
    for (y, line_type) in [(20.0, "solid"), (40.0, "Long"), (60.0, "")] {
        let id = prj.new_id();
        let mut s = crate::model::Shape { id, a: P { x: 20.0, y }, b: P { x: 60.0, y }, layer: "Hidden".into(), ..Default::default() };
        crate::graphics::set_shape_line_type(&mut s, line_type, &prj.line_types);
        prj.pages[0].graphics_mut().shapes_mut().push(s);
    }
    let dxf = pages_dxf_with(&prj, &Analysis::build(&prj), &[0], false);
    let pairs = pairs(&dxf);
    // The line type of each LINE and POLYLINE on the layer (None: by layer).
    let mut types: Vec<(&str, Option<&str>)> = Vec::new();
    for (i, w) in pairs.windows(2).enumerate() {
        if w[0].0 == 0 && matches!(w[0].1, "LINE" | "POLYLINE") && w[1] == (8, "USER_HIDDEN") {
            let own = pairs[i + 2..].iter().take_while(|x| x.0 != 0).find(|x| x.0 == 6).map(|x| x.1);
            types.push((w[0].1, own));
        }
    }
    assert_eq!(types.iter().filter(|t| **t == ("LINE", Some("CONTINUOUS"))).count(), 1, "{types:?}");
    assert_eq!(types.iter().filter(|t| **t == ("POLYLINE", Some("CONTINUOUS"))).count(), 10, "{types:?}");
    assert_eq!(types.iter().filter(|t| **t == ("LINE", Some("DASHED"))).count(), 1, "{types:?}");
    assert!(types.iter().all(|t| t.1.is_some()), "{types:?}");
    // The layer keeps its line type.
    let table = &dxf[dxf.find("USER_HIDDEN").unwrap()..];
    assert!(table[..table.find("\n0\nENDTAB").unwrap()].contains("6\nDASHED"), "{dxf}");
}

#[test]
fn wires_carry_the_colours_of_their_colour_attribute() {
    let mut prj = crate::model::Project { wire_colors: true, ..Default::default() };
    for (y, color) in [(40.0, "BU"), (80.0, "GNYE")] {
        let id = prj.new_id();
        prj.pages[0].wires.push(crate::model::Wire { id, a: P { x: 20.0, y }, b: P { x: 80.0, y }, color: color.into(), ..Default::default() });
    }
    let dxf = pages_dxf_with(&prj, &Analysis::build(&prj), &[0], false);
    let entities: Vec<&str> = dxf.split("\n0\n").filter(|e| !e.starts_with("LAYER\n")).collect();
    let with = |[r, g, b]: [u8; 3]| -> Vec<&str> {
        let code = format!("\n420\n{}\n", (r as u32) << 16 | (g as u32) << 8 | b as u32);
        entities.iter().copied().filter(|e| e.contains(&code)).collect()
    };
    let [blue] = crate::potentials::color_parts("BU")[..] else { panic!("one colour") };
    assert_eq!(with(blue).len(), 1, "{dxf}");
    assert!(with(blue)[0].contains(&format!("\n62\n{}\n", crate::graphics::aci_of(blue))));
    // Green-yellow: the yellow dashed over the green.
    let [green, yellow] = crate::potentials::color_parts("GNYE")[..] else { panic!("two colours") };
    assert_eq!(with(green).len(), 1, "{dxf}");
    assert!(with(yellow).iter().any(|e| e.contains("\n6\nDASHED\n")), "{dxf}");
    // Without the colours on, the wires take the colour of their layer.
    prj.wire_colors = false;
    assert!(!pages_dxf_with(&prj, &Analysis::build(&prj), &[0], false).contains("\n420\n"));
}

#[test]
fn an_example_without_a_colouring_revision_style_keeps_its_wire_colours() {
    let prj = crate::sample::EXAMPLES.iter().find(|e| e.level == 3).map(|e| (e.build)()).unwrap();
    let pages: Vec<usize> = (0..prj.pages.len()).collect();
    let dxf = pages_dxf_with(&prj, &Analysis::build(&prj), &pages, false);
    assert!(dxf.split("\n0\n").any(|e| !e.starts_with("LAYER\n") && e.contains("\n420\n")));
}

#[test]
fn black_wires_take_the_line_colour_of_the_background() {
    let mut prj = crate::model::Project { wire_colors: true, ..Default::default() };
    let id = prj.new_id();
    prj.pages[0].wires.push(crate::model::Wire { id, a: P { x: 20.0, y: 40.0 }, b: P { x: 80.0, y: 40.0 }, color: "BK".into(), ..Default::default() });
    let dxf = pages_dxf_with(&prj, &Analysis::build(&prj), &[0], false);
    let wires: Vec<&str> = dxf.split("\n0\n").filter(|e| e.starts_with("LINE\n") && e.contains("\n62\n")).collect();
    assert_eq!(wires.len(), 1, "{dxf}");
    assert!(wires[0].contains("\n62\n7\n") && !wires[0].contains("\n420\n"), "{}", wires[0]);
}

/// Wires left, right and down from (100, 60), and a connection symbol at (40, 40) on no
/// wire, drawn as a dot or as the diagonal of a T, with the ring of a symbol that fits no wires.
fn junction_page(style: crate::model::TeeStyle, dot: bool) -> crate::model::Project {
    use crate::model::{Junction, TeeDir, Wire};
    let mut prj = crate::model::Project::default();
    prj.wire_settings.tee = style;
    let page = &mut prj.pages[0];
    for (id, b) in [(1, P { x: 60.0, y: 60.0 }), (2, P { x: 140.0, y: 60.0 }), (3, P { x: 100.0, y: 86.0 })] {
        page.wires.push(Wire { id, a: P { x: 100.0, y: 60.0 }, b, ..Default::default() });
    }
    page.junctions.push(Junction { id: 4, pos: P { x: 40.0, y: 40.0 }, dir: TeeDir::Down, variant: 3, dot, ..Default::default() });
    prj
}

/// Centre and radius of a circle.
type Round = (P, f32);

/// The circles and the filled circles (donuts: a closed polyline of two half circles with a
/// width) of the first page's DXF, as centre and outer radius.
fn rounds(prj: &crate::model::Project) -> (Vec<Round>, Vec<Round>) {
    use crate::dxf_geometry::{num, point};
    let dxf = pages_dxf_with(prj, &Analysis::build(prj), &[0], false);
    let ents = crate::dxf_geometry::parse(&dxf).unwrap().entities;
    let (mut circles, mut donuts) = (Vec::new(), Vec::new());
    for (k, e) in ents.iter().enumerate() {
        match e[0].1.as_str() {
            "CIRCLE" => circles.push((point(e, 10), num(e, 40, 0.0))),
            "POLYLINE" if num(e, 40, 0.0) > 0.0 => {
                let v: Vec<_> = ents[k + 1..].iter().take_while(|v| v[0].1 == "VERTEX").collect();
                assert_eq!(v.len(), 2, "two half circles");
                assert!(num(e, 70, 0.0) as i32 & 1 == 1 && num(e, 41, 0.0) == num(e, 40, 0.0), "closed and as wide all round");
                assert!(v.iter().all(|v| num(v, 42, 0.0) == 1.0), "half circles");
                let (a, b) = (point(v[0], 10), point(v[1], 10));
                donuts.push(((a + b) * 0.5, a.dist(b) / 2.0 + num(e, 40, 0.0) / 2.0));
            }
            _ => {}
        }
    }
    (circles, donuts)
}

#[test]
fn junction_dots_are_filled_and_rings_stay_open() {
    use crate::model::TeeStyle;
    let (frame_circles, frame_donuts) = rounds(&crate::model::Project::default());
    let found = |style, dot| {
        let (c, d) = rounds(&junction_page(style, dot));
        // Every filled circle lies on the circle of its outline (for readers without widths).
        for x in &d {
            assert!(c.iter().any(|y| y.0.same(x.0) && (y.1 - x.1).abs() < 1e-3), "{x:?} in {c:?}");
        }
        (c.len() - frame_circles.len(), d.len() - frame_donuts.len(), d.iter().map(|x| x.1).fold(0.0, f32::max))
    };
    let counts = |style, dot| {
        let (c, d, _) = found(style, dot);
        (c, d)
    };
    let ring = crate::render::JUNCTION_R * 0.7;
    // The T of the wires gets a filled dot; the symbol on no wire its ring, open.
    let (circles, filled, r) = found(TeeStyle::Dot, false);
    assert_eq!((circles, filled), (2, 1));
    assert!(r < ring, "the dot, not the ring");
    // A large dot is filled as large.
    let (_, filled, large) = found(TeeStyle::LargeDot, false);
    assert_eq!(filled, 1);
    assert!(large > r, "{large} > {r}");
    // A plain T has no dot; a connection symbol drawn as a dot is filled inside its open ring.
    assert_eq!(counts(TeeStyle::None, false), (1, 0));
    assert_eq!(counts(TeeStyle::None, true), (2, 1));
    // The reader takes a filled dot as the circle it fills.
    let prj = junction_page(TeeStyle::Dot, false);
    let dxf = pages_dxf_with(&prj, &Analysis::build(&prj), &[0], false);
    let geo = crate::dxf_geometry::geometry(&dxf).unwrap().0;
    let circles = geo.iter().filter(|g| matches!(g.1.clone().plain(), crate::dxf_geometry::Geo::Circle(..))).count();
    assert_eq!(circles, frame_circles.len() + frame_donuts.len() + 2 + 1);
}

#[test]
fn a_symbol_drawing_reads_back_as_the_same_graphics_pins_and_bridges() {
    let p = crate::geom::p;
    let u = crate::model::symlib::UserSymbol {
        key: "dxf_round".into(),
        name: "Round".into(),
        prims: vec![
            crate::symbols::Prim::Line { a: p(2.0, 3.0), b: p(8.0, 3.0), dashed: Default::default(), color: None, width: 0.0 },
            crate::symbols::Prim::Circle { c: p(5.0, 9.0), r: 2.0, fill: false, color: None, width: 0.0, dashed: Default::default(), paint: Default::default() },
            crate::symbols::Prim::Poly { pts: vec![p(2.0, 12.0), p(8.0, 12.0), p(5.0, 15.0)], closed: true, fill: false, color: None, width: 0.0, dashed: Default::default(), paint: Default::default() },
        ],
        pins: vec![
            crate::symlib::UserPin { pos: p(2.0, 3.0), label: "1".into(), ..Default::default() },
            crate::symlib::UserPin { pos: p(8.0, 3.0), label: "2".into(), ..Default::default() },
            crate::symlib::UserPin { pos: p(5.0, 15.0), label: String::new(), ..Default::default() },
        ],
        bridges: vec![(0, 1), (1, 2)],
        ..Default::default()
    };
    let dxf = symbol_dxf(&u);
    assert!(pairs(&dxf).contains(&(0, "CIRCLE")));
    assert_eq!(dxf.matches("0\nLINE\n8\nOEC_BRIDGE\n").count(), 2, "one LINE per bridge");
    assert!(!dxf.contains("0\nINSERT\n8\nOEC_LOGIC\n2\nOEC_BRIDGE\n"), "bridges are lines, not blocks");
    assert!(!dxf.contains(&format!("8\n{}\nLINE", crate::dxf::LOGIC_LAYER)));
    assert_eq!(dxf.matches("CIRCLE\n8\nOEC_LOGIC").count(), 1, "the pin block draws one circle");
    let back = crate::dxf_geometry::symbol_parts(&dxf).expect("a DXF drawing");
    assert_eq!(back.prims.len(), 3, "{:?}", back.prims);
    assert_eq!(back.pins.iter().map(|pin| pin.pos).collect::<Vec<_>>(), u.pins.iter().map(|pin| pin.pos).collect::<Vec<_>>(), "coordinates come back as exported");
    assert!(matches!(back.prims[1], crate::symbols::Prim::Circle { r, .. } if (r - 2.0).abs() < 1e-3));
    let labels: Vec<&str> = back.pins.iter().map(|pin| pin.label.as_str()).collect();
    assert_eq!(labels, ["1", "2", ""]);
    let crate::symbols::Prim::Line { a, b, .. } = back.prims[0].clone() else { panic!("first graphic is the line") };
    assert_eq!((back.pins[0].pos, back.pins[1].pos), (a, b), "pins sit on the ends of the line they bridge");
    assert_eq!(back.bridges, vec![(0, 1), (1, 2)]);
}

#[test]
fn symbol_settings_and_pin_settings_come_back_as_fields() {
    let p = crate::geom::p;
    let u = crate::model::symlib::UserSymbol {
        key: "dxf_fields".into(),
        name: "Fuse".into(),
        letter: "F".into(),
        show_tag: true,
        default_label: "SICH".into(),
        func: crate::symbols::Func::Terminal,
        pins: vec![
            crate::symlib::UserPin { pos: p(0.0, 0.0), label: "1".into(), internal: true, ..Default::default() },
            crate::symlib::UserPin { pos: p(0.0, 5.0), label: "2".into(), ..Default::default() },
        ],
        pin_directions: [(0, 2)].into_iter().collect(),
        pin_label_sides: [(1, crate::symbols::LabelSide::Above)].into_iter().collect(),
        ..Default::default()
    };
    let dxf = symbol_dxf(&u);
    assert!(dxf.contains("SHOW_TAG"));
    let mut back = crate::model::symlib::UserSymbol { key: "dxf_fields".into(), name: "file".into(), ..Default::default() };
    crate::dxf_geometry::symbol_parts(&dxf).expect("a DXF drawing").apply_to(&mut back);
    assert_eq!(back.name, "Fuse");
    assert_eq!(back.letter, "F");
    assert!(back.show_tag);
    assert_eq!(back.default_label, "SICH");
    assert!(matches!(back.func, crate::symbols::Func::Terminal));
    assert!(back.pins[0].internal && !back.pins[1].internal);
    assert_eq!(back.pin_directions.get(&0), Some(&2));
    assert_eq!(back.pin_label_sides.get(&1), Some(&crate::symbols::LabelSide::Above));
}

#[test]
fn a_symbol_imports_at_the_position_it_was_exported_from() {
    let p = crate::geom::p;
    let u = crate::model::symlib::UserSymbol {
        key: "dxf_place".into(),
        name: "Place".into(),
        prims: vec![crate::symbols::Prim::Line { a: p(0.0, 0.0), b: p(10.0, 0.0), dashed: Default::default(), color: None, width: 0.0 }],
        pins: vec![crate::symlib::UserPin { pos: p(0.0, 0.0), label: "1".into(), ..Default::default() }],
        ..Default::default()
    };
    let mut back = crate::model::symlib::UserSymbol { key: "dxf_place".into(), name: "file".into(), ..Default::default() };
    crate::dxf_geometry::symbol_parts(&symbol_dxf(&u)).expect("a DXF drawing").apply_to(&mut back);
    assert_eq!(back.pins[0].pos, p(0.0, 0.0));
    let crate::symbols::Prim::Line { a, b, .. } = &back.prims[0] else { panic!("a line") };
    assert_eq!((*a, *b), (p(0.0, 0.0), p(10.0, 0.0)));
}

#[test]
fn a_drawing_with_two_symbol_blocks_is_refused() {
    let u = crate::model::symlib::UserSymbol { key: "dxf_two".into(), name: "Two".into(), ..Default::default() };
    let dxf = symbol_dxf(&u);
    let extra = "0\nINSERT\n8\nOEC_LOGIC\n2\nOEC_SYMBOL\n10\n0\n20\n0\n66\n1\n0\nSEQEND\n8\nOEC_LOGIC\n";
    let two = dxf.replacen("0\nSEQEND\n8\nOEC_LOGIC\n", &format!("0\nSEQEND\n8\nOEC_LOGIC\n{extra}"), 1);
    assert!(crate::dxf_geometry::symbol_parts(&two).is_err());
}

#[test]
fn an_appended_drawing_keeps_the_symbol_and_shifts_its_pins() {
    let p = crate::geom::p;
    let mut open = crate::model::symlib::UserSymbol {
        key: "dxf_open".into(),
        name: "Open".into(),
        letter: "K".into(),
        prims: vec![crate::symbols::Prim::Line { a: p(0.0, 0.0), b: p(10.0, 0.0), dashed: Default::default(), color: None, width: 0.0 }],
        pins: vec![crate::symlib::UserPin { pos: p(0.0, 0.0), label: "1".into(), ..Default::default() }],
        ..Default::default()
    };
    let drawing = crate::model::symlib::UserSymbol {
        key: "dxf_part".into(),
        name: "Part".into(),
        letter: "X".into(),
        prims: vec![crate::symbols::Prim::Line { a: p(0.0, 0.0), b: p(4.0, 0.0), dashed: Default::default(), color: None, width: 0.0 }],
        pins: vec![crate::symlib::UserPin { pos: p(0.0, 0.0), label: "A".into(), ..Default::default() }, crate::symlib::UserPin { pos: p(4.0, 0.0), label: "B".into(), ..Default::default() }],
        bridges: vec![(0, 1)],
        ..Default::default()
    };
    crate::dxf_geometry::symbol_parts(&symbol_dxf(&drawing)).expect("a DXF drawing").append_to(&mut open);
    assert_eq!(open.prims.len(), 2);
    assert_eq!(open.pins.len(), 3);
    assert_eq!(open.pins[1].pos, p(16.0, 0.0), "on the grid of the connection points");
    assert_eq!(open.pins[2].pos, p(20.0, 0.0));
    assert_eq!(open.bridges, vec![(1, 2)]);
    assert_eq!(open.letter, "K", "the settings of the open symbol stay");
}

#[test]
fn a_second_symbol_block_on_another_layer_is_refused() {
    let u = crate::model::symlib::UserSymbol { key: "dxf_layer".into(), name: "Layer".into(), ..Default::default() };
    let dxf = symbol_dxf(&u);
    let extra = "0\nINSERT\n8\n0\n2\nOEC_SYMBOL\n10\n0\n20\n0\n";
    let two = dxf.replacen("0\nSEQEND\n8\nOEC_LOGIC\n", &format!("{extra}0\nSEQEND\n8\nOEC_LOGIC\n"), 1);
    assert!(crate::dxf_geometry::symbol_parts(&two).is_err());
}

#[test]
fn an_insert_of_an_undefined_block_is_refused() {
    let u = crate::model::symlib::UserSymbol { key: "dxf_ref".into(), name: "Ref".into(), ..Default::default() };
    let dxf = symbol_dxf(&u);
    let extra = "0\nINSERT\n8\n0\n2\nNOT_DEFINED\n10\n0\n20\n0\n";
    let bad = dxf.replacen("0\nSEQEND\n8\nOEC_LOGIC\n", &format!("{extra}0\nSEQEND\n8\nOEC_LOGIC\n"), 1);
    assert!(crate::dxf_geometry::symbol_parts(&bad).is_err());
}

#[test]
fn a_drawing_with_too_many_objects_is_refused() {
    let u = crate::model::symlib::UserSymbol { key: "dxf_many".into(), name: "Many".into(), ..Default::default() };
    let dxf = symbol_dxf(&u);
    let line = "0\nLINE\n8\n0\n10\n0\n20\n0\n11\n1\n21\n1\n";
    let many = line.repeat(crate::dxf_geometry::MAX_OBJECTS + 1);
    let big = dxf.replacen("0\nSEQEND\n8\nOEC_LOGIC\n", &format!("{many}0\nSEQEND\n8\nOEC_LOGIC\n"), 1);
    assert!(crate::dxf_geometry::symbol_parts(&big).is_err());
}

#[test]
fn an_unsupported_object_of_a_symbol_is_reported_as_skipped() {
    let u = crate::model::symlib::UserSymbol { key: "dxf_skip".into(), name: "Skip".into(), ..Default::default() };
    let dxf = symbol_dxf(&u);
    let extra = "0\nHATCH\n8\n0\n";
    let with = dxf.replacen("0\nSEQEND\n8\nOEC_LOGIC\n", &format!("{extra}0\nSEQEND\n8\nOEC_LOGIC\n"), 1);
    let parts = crate::dxf_geometry::symbol_parts(&with).expect("a DXF drawing");
    assert_eq!(parts.skipped, 1);
}

#[test]
fn symbol_and_pin_fields_have_height_one() {
    let p = crate::geom::p;
    let u = crate::model::symlib::UserSymbol {
        key: "dxf_height".into(),
        name: "Height".into(),
        prims: vec![crate::symbols::Prim::Line { a: p(0.0, 0.0), b: p(10.0, 0.0), dashed: Default::default(), color: None, width: 0.0 }],
        pins: vec![crate::symlib::UserPin { pos: p(0.0, 0.0), label: "1".into(), ..Default::default() }],
        ..Default::default()
    };
    let dxf = symbol_dxf(&u);
    assert!(!dxf.contains("40\n2.5000\n"));
    assert!(dxf.contains("40\n1.0000\n1\n\n3\nNAME\n2\nNAME\n70\n1\n"));
    assert!(dxf.contains("40\n1.0000\n1\n\n3\nDESIGNATION\n2\nDESIGNATION\n70\n1\n"), "pin fields");
}

#[test]
fn the_symbol_block_sits_above_the_objects_and_is_inserted_at_its_centre() {
    let p = crate::geom::p;
    let u = crate::model::symlib::UserSymbol {
        key: "dxf_block".into(),
        name: "Block".into(),
        prims: vec![crate::symbols::Prim::Line { a: p(0.0, 0.0), b: p(10.0, 0.0), dashed: Default::default(), color: None, width: 0.0 }],
        ..Default::default()
    };
    let dxf = symbol_dxf(&u);
    // The highest object is at y 0: the last field is 10 mm higher; the centre of the fields is the insertion point.
    assert!(dxf.contains("2\nOEC_SYMBOL\n10\n10.5000\n20\n43.7500\n"), "{dxf}");
    // The block draws nothing: its definition holds hidden fields only.
    let block = dxf.split("0\nBLOCK\n8\n0\n2\nOEC_SYMBOL\n").nth(1).unwrap().split("0\nENDBLK").next().unwrap();
    assert_eq!(block.matches("0\nATTDEF\n").count(), crate::dxf::SYMBOL_FIELDS.len());
    assert!(!block.contains("0\nLINE\n") && !block.contains("0\nTEXT\n"), "{block}");
}

#[test]
fn a_dynamic_text_comes_back_as_a_field_of_its_kind() {
    use crate::symbols::{Anchor, FieldKind, Prim};
    let p = crate::geom::p;
    let field = Prim::Field { kind: FieldKind::Pin(2), pos: p(3.0, 4.0), size: 2.0, anchor: Anchor::Center, angle: Some(90.0) };
    let u = crate::model::symlib::UserSymbol {
        key: "dxf_field".into(),
        name: "Field".into(),
        prims: vec![field.clone()],
        pins: vec![crate::symlib::UserPin { pos: p(0.0, 0.0), label: "1".into(), ..Default::default() }],
        ..Default::default()
    };
    let dxf = symbol_dxf(&u);
    assert!(dxf.contains("1\n<CONNECTION POINT 2>\n"), "a TEXT with the token");
    let mut back = crate::model::symlib::UserSymbol { key: "dxf_field".into(), name: "file".into(), ..Default::default() };
    crate::dxf_geometry::symbol_parts(&dxf).expect("a DXF drawing").apply_to(&mut back);
    assert_eq!(back.prims, vec![field]);
}

#[test]
fn an_attribute_block_comes_back_with_its_rows_and_layout() {
    use crate::symbols::{Anchor, BlockAlign, BlockRow, FieldKind, Prim, PropertyBlock};
    let p = crate::geom::p;
    let block = PropertyBlock {
        rows: vec![BlockRow::Property("DESIGNATION".into()), BlockRow::Text("Motor".into()), BlockRow::Field(FieldKind::Tag)],
        pos: p(2.0, -3.0),
        step: p(0.0, -2.5),
        size: 1.5,
        anchor: Anchor::Left,
        angle: 0.0,
        align: BlockAlign::Middle,
        color: Some([10, 20, 30]),
    };
    let u = crate::model::symlib::UserSymbol {
        key: "dxf_block_rows".into(),
        name: "Rows".into(),
        prims: vec![Prim::PropertyBlock(block.clone())],
        pins: vec![crate::symlib::UserPin { pos: p(0.0, 0.0), label: "1".into(), ..Default::default() }],
        ..Default::default()
    };
    let dxf = symbol_dxf(&u);
    assert!(dxf.contains("1\n<PROPERTY DESIGNATION>\n") && dxf.contains("1\nMotor\n") && !dxf.contains("OEC_BLOCK"), "one TEXT a row");
    let mut back = crate::model::symlib::UserSymbol { key: "dxf_block_rows".into(), name: "file".into(), ..Default::default() };
    crate::dxf_geometry::symbol_parts(&dxf).expect("a DXF drawing").apply_to(&mut back);
    let row = |i: usize| block.row_pos(i, block.rows.len());
    let color = Some([10, 20, 30]);
    assert_eq!(back.prims, vec![
        Prim::PropertyBlock(PropertyBlock { rows: vec![BlockRow::Property("DESIGNATION".into())], pos: row(0), step: p(0.0, 0.0), size: 1.5, anchor: Anchor::Left, angle: 0.0, align: BlockAlign::Start, color }),
        Prim::Text { pos: row(1), text: "Motor".into(), size: 1.5, anchor: Anchor::Left, angle: None, color, width_factor: 1.0 },
        Prim::Field { kind: FieldKind::Tag, pos: row(2), size: 1.5, anchor: Anchor::Left, angle: None },
    ]);
}

#[test]
fn texts_and_attribute_blocks_are_no_blocks_of_the_drawing() {
    let dxf = symbol_dxf(&crate::model::symlib::UserSymbol { key: "dxf_markers".into(), name: "Markers".into(), ..Default::default() });
    // OEC_TEXT is a layer name here; no block of that name is defined.
    assert!(dxf.match_indices("\n2\nOEC_TEXT\n").all(|(i, _)| dxf[..i].ends_with("LAYER")) && !dxf.contains("\n2\nOEC_BLOCK\n"), "only the pin, symbol and picture blocks");
}

#[test]
fn every_field_kind_and_property_is_written_as_its_token_and_comes_back() {
    use crate::symbols::{Anchor, FieldKind, Prim};
    let p = crate::geom::p;
    let kinds = [FieldKind::Tag, FieldKind::TagName, FieldKind::Label, FieldKind::FunctionText, FieldKind::Pin(1), FieldKind::Product(2)];
    let prims: Vec<Prim> = kinds.iter().enumerate().map(|(i, kind)| Prim::Field { kind: *kind, pos: p(i as f32 * 4.0, 0.0), size: 2.0, anchor: Anchor::Left, angle: None }).collect();
    let u = crate::model::symlib::UserSymbol {
        key: "dxf_tokens".into(),
        name: "Tokens".into(),
        prims: prims.clone(),
        pins: vec![crate::symlib::UserPin { pos: p(0.0, 0.0), label: "1".into(), ..Default::default() }],
        ..Default::default()
    };
    let dxf = symbol_dxf(&u);
    for token in ["<DEVICE TAG>", "<DEVICE NAME ONLY>", "<LABEL>", "<FUNCTION TEXT>", "<CONNECTION POINT 1>", "<PRODUCT DESIGNATION LEVELS 2>"] {
        assert!(dxf.contains(&format!("1\n{token}\n")), "{token}");
    }
    let mut back = crate::model::symlib::UserSymbol { key: "dxf_tokens".into(), name: "file".into(), ..Default::default() };
    crate::dxf_geometry::symbol_parts(&dxf).expect("a DXF drawing").apply_to(&mut back);
    assert_eq!(back.prims, prims);
}

#[test]
fn an_image_comes_back_as_an_image_with_its_picture() {
    use crate::symbols::Prim;
    let p = crate::geom::p;
    let data = "QUJD".repeat(120);
    let corners = [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 5.0), p(0.0, 5.0)];
    let image = Prim::Image { name: "logo.png".into(), data: data.clone().into(), corners };
    let u = crate::model::symlib::UserSymbol {
        key: "dxf_image".into(),
        name: "Image".into(),
        prims: vec![image.clone()],
        pins: vec![crate::symlib::UserPin { pos: p(0.0, 0.0), label: "1".into(), ..Default::default() }],
        ..Default::default()
    };
    let dxf = symbol_dxf(&u);
    assert!(dxf.contains("2\nOEC_IMAGE\n"));
    assert_eq!(dxf.matches("logo.png").count(), 1, "only the NAME field, no placeholder text");
    let mut back = crate::model::symlib::UserSymbol { key: "dxf_image".into(), name: "file".into(), ..Default::default() };
    crate::dxf_geometry::symbol_parts(&dxf).expect("a DXF drawing").apply_to(&mut back);
    assert_eq!(back.prims, vec![image]);
}

#[test]
fn a_part_picture_comes_back_with_its_picture_and_source() {
    use crate::symbols::{PictureSource, Prim};
    let p = crate::geom::p;
    let picture = Prim::PartPicture { source: PictureSource::Part(2), corners: [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 5.0), p(0.0, 5.0)], name: "pic.png".into(), data: "QUJD".repeat(120).into() };
    let u = crate::model::symlib::UserSymbol {
        key: "dxf_part_picture".into(),
        name: "Picture".into(),
        prims: vec![picture.clone()],
        pins: vec![crate::symlib::UserPin { pos: p(0.0, 0.0), label: "1".into(), ..Default::default() }],
        ..Default::default()
    };
    let dxf = symbol_dxf(&u);
    assert!(dxf.contains("2\nOEC_IMAGE\n"));
    let mut back = crate::model::symlib::UserSymbol { key: "dxf_part_picture".into(), name: "file".into(), ..Default::default() };
    crate::dxf_geometry::symbol_parts(&dxf).expect("a DXF drawing").apply_to(&mut back);
    assert_eq!(back.prims, vec![picture]);
}

#[test]
fn default_properties_and_auto_number_come_back() {
    let mut defaults = std::collections::BTreeMap::new();
    defaults.insert("Note".to_string(), "check \"wiring\"\nfirst".to_string());
    defaults.insert("Signal name".to_string(), "K1".to_string());
    let u = crate::model::symlib::UserSymbol { key: "dxf_defaults".into(), name: "Defaults".into(), default_values: defaults.clone(), auto_number: true, ..Default::default() };
    let dxf = symbol_dxf(&u);
    let mut back = crate::model::symlib::UserSymbol { key: "dxf_defaults".into(), name: "file".into(), ..Default::default() };
    crate::dxf_geometry::symbol_parts(&dxf).expect("a DXF drawing").apply_to(&mut back);
    assert_eq!(back.default_values, defaults);
    assert!(back.auto_number);
    let u = crate::model::symlib::UserSymbol { key: "dxf_origin".into(), name: "Origin".into(), based_on: "iec/relay".into(), ema_revision: Some("7".into()), ..Default::default() };
    let mut back = crate::model::symlib::UserSymbol { key: "dxf_origin".into(), name: "file".into(), ..Default::default() };
    crate::dxf_geometry::symbol_parts(&symbol_dxf(&u)).expect("a DXF drawing").apply_to(&mut back);
    assert_eq!((back.based_on.as_str(), back.ema_revision.as_deref()), ("iec/relay", Some("7")));
}

/// `u` exported and read back.
fn round_trip(u: &UserSymbol) -> UserSymbol {
    let mut back = UserSymbol { key: u.key.clone(), name: "file".into(), ..Default::default() };
    crate::dxf_geometry::symbol_parts(&symbol_dxf(u)).expect("a DXF drawing").apply_to(&mut back);
    back
}

fn pin(x: f32, y: f32, label: &str, when: &str) -> crate::symlib::UserPin {
    crate::symlib::UserPin { pos: p(x, y), label: label.into(), when: when.into(), ..Default::default() }
}

fn text(pos: P, text: &str, size: f32, angle: Option<f32>) -> Prim {
    Prim::Text { pos, text: text.into(), size, anchor: Anchor::Left, angle, color: None, width_factor: 1.0 }
}

#[test]
fn inputs_and_conditions_come_back_whether_they_show_or_not() {
    use crate::symbols::FieldKind;
    use crate::symlib::{InputKind, SymbolInput};
    let when = |when: &str, draw: Prim| Prim::When { when: when.into(), draw: Box::new(draw) };
    let line = Prim::Line { a: p(0.0, 0.0), b: p(8.0, 0.0), dashed: Default::default(), color: None, width: 0.0 };
    let corners = [p(0.0, 0.0), p(4.0, 0.0), p(4.0, 4.0), p(0.0, 4.0)];
    let u = UserSymbol {
        key: "dxf_inputs".into(),
        name: "Inputs".into(),
        inputs: vec![
            SymbolInput { name: "usb".into(), default: Some("false".into()), ..Default::default() },
            SymbolInput { name: "outlets".into(), kind: InputKind::Number, default: Some("1".into()), values: vec!["1".into(), "2".into()] },
        ],
        prims: vec![
            when("usb", line.clone()),
            when("outlets >= 2", when("usb", Prim::Circle { c: p(4.0, 4.0), r: 2.0, fill: false, color: None, width: 0.0, dashed: Default::default(), paint: Default::default() })),
            when("usb", Prim::Field { kind: FieldKind::Pin(1), pos: p(1.0, 1.0), size: 2.0, anchor: Anchor::Left, angle: None }),
            when("usb", Prim::PartPicture { source: crate::symbols::PictureSource::Part(1), corners, name: String::new(), data: Default::default() }),
            line,
        ],
        pins: vec![pin(0.0, 0.0, "1", ""), pin(8.0, 0.0, "2", "usb"), pin(8.0, 0.0, "3", "outlets >= 2")],
        // Two of the points lie in one place: the bridges tell them apart.
        bridges: vec![(0, 2), (0, 1), (1, 2)],
        ..Default::default()
    };
    let back = round_trip(&u);
    assert_eq!((&back.inputs, &back.prims), (&u.inputs, &u.prims));
    assert_eq!(back.pins.iter().map(|x| (x.label.as_str(), x.when.as_str())).collect::<Vec<_>>(), [("1", ""), ("2", "usb"), ("3", "outlets >= 2")]);
    assert_eq!(back.bridges, u.bridges);
}

#[test]
fn fills_colours_and_widths_come_back_in_the_order_of_the_graphics() {
    let square = vec![p(0.0, 0.0), p(4.0, 0.0), p(4.0, 4.0), p(0.0, 4.0)];
    let red = Some([255, 0, 0]);
    let u = UserSymbol {
        key: "dxf_fill".into(),
        name: "Fill".into(),
        prims: vec![
            Prim::Poly { pts: square.clone(), closed: true, fill: true, color: None, width: 0.0, dashed: Default::default(), paint: Default::default() },
            Prim::Line { a: p(0.0, 0.0), b: p(8.0, 0.0), dashed: true.into(), color: None, width: 0.0 },
            Prim::Circle { c: p(4.0, 4.0), r: 1.0, fill: true, color: None, width: 0.0, dashed: Default::default(), paint: Default::default() },
            Prim::Line { a: p(0.0, 0.0), b: p(8.0, 0.0), dashed: Default::default(), color: red, width: 0.0 },
            Prim::Line { a: p(0.0, 0.0), b: p(8.0, 0.0), dashed: true.into(), color: None, width: 0.5 },
            Prim::Poly { pts: square.clone(), closed: true, fill: false, color: red, width: 0.5, dashed: Default::default(), paint: Default::default() },
            Prim::Circle { c: p(4.0, 4.0), r: 2.0, fill: false, color: red, width: 0.0, dashed: Default::default(), paint: Default::default() },
            Prim::Poly { pts: square.clone(), closed: true, fill: false, color: None, width: 0.0, dashed: Default::default(), paint: Default::default() },
            Prim::Path { pts: square, closed: false, fill: false, color: red, width: 0.7, dashed: true.into(), paint: Default::default() },
            Prim::Text { pos: p(1.0, 1.0), text: "Red".into(), size: 2.0, anchor: Anchor::Center, angle: None, color: red, width_factor: 1.0 },
        ],
        ..Default::default()
    };
    assert_eq!(round_trip(&u).prims, u.prims);
}

#[test]
fn a_text_keeps_its_place_size_and_angle() {
    let prims = vec![
        text(p(1.0, 2.0), "small", 0.8, None),
        text(p(5.0, 5.0), "up", 2.5, Some(90.0)),
        text(p(5.0, 9.0), "slanted", 2.0, Some(30.0)),
        text(p(0.0, 0.0), "over", 2.0, Some(180.0)),
        text(p(0.0, 0.0), " {braces} ", 2.0, None),
        text(p(0.0, 0.0), "two\nlines", 2.0, None),
    ];
    let u = UserSymbol { key: "dxf_text".into(), name: "Text".into(), prims, pins: vec![pin(0.0, 0.0, "1", "")], ..Default::default() };
    let back = round_trip(&round_trip(&u));
    assert_eq!(back.prims.len(), u.prims.len());
    for (a, b) in back.prims.iter().zip(&u.prims) {
        let (Prim::Text { pos, text, size, angle, .. }, Prim::Text { pos: pos0, text: text0, size: size0, angle: angle0, .. }) = (a, b) else { panic!("{a:?} for {b:?}") };
        assert_eq!((text, angle), (text0, angle0));
        assert!(pos.dist(*pos0) < 0.01 && (size - size0).abs() < 1e-3, "{a:?} for {b:?}");
    }
}

#[test]
fn a_value_no_dxf_text_holds_comes_back_and_the_file_is_ascii() {
    let name = " Schütz \u{1F600} \\U+0041 ^J ";
    let long = "Größe 1 ".repeat(100);
    let u = UserSymbol {
        key: "dxf_values".into(),
        name: name.into(),
        default_function_text: "first\nsecond".into(),
        default_values: [("Note".to_string(), long.clone())].into_iter().collect(),
        pins: vec![pin(0.0, 0.0, "Ü1", "")],
        ..Default::default()
    };
    let dxf = symbol_dxf(&u);
    assert!(dxf.is_ascii());
    assert!(dxf.lines().all(|l| l.len() <= 255), "a text has at most 255 characters");
    let back = round_trip(&u);
    assert_eq!((back.name.as_str(), back.default_function_text.as_str(), back.pins[0].label.as_str()), (name, "first\nsecond", "Ü1"));
    assert_eq!(back.default_values.get("Note"), Some(&long));
}

#[test]
fn a_connection_point_added_or_deleted_in_the_cad_program_moves_the_others() {
    use crate::symbols::FieldKind;
    let shows = |i| Prim::Field { kind: FieldKind::Pin(i), pos: p(1.0, 1.0), size: 2.0, anchor: Anchor::Left, angle: None };
    let u = UserSymbol { key: "dxf_pins".into(), name: "Pins".into(), prims: vec![shows(0), shows(1)], pins: vec![pin(0.0, 0.0, "1", ""), pin(4.0, 0.0, "2", "")], ..Default::default() };
    let dxf = symbol_dxf(&u);
    let first = dxf.find("0\nINSERT\n8\nOEC_LOGIC\n2\nOEC_PIN\n").expect("a connection point");
    let end = first + dxf[first..].find("0\nSEQEND\n").expect("its end");
    let added = "0\nINSERT\n8\nOEC_LOGIC\n2\nOEC_PIN\n10\n8\n20\n-4\n";
    let parts = crate::dxf_geometry::symbol_parts(&format!("{}{added}{}", &dxf[..first], &dxf[end..])).expect("a DXF drawing");
    assert_eq!(parts.pins.iter().map(|x| (x.label.as_str(), x.pos)).collect::<Vec<_>>(), [("2", p(4.0, 0.0)), ("", p(8.0, 4.0))]);
    assert_eq!(parts.prims, vec![shows(0)], "the field of the deleted point is gone, the other shows its point");
}

#[test]
fn an_appended_drawing_brings_its_inputs_and_gets_free_designations() {
    use crate::symbols::FieldKind;
    use crate::symlib::SymbolInput;
    let shows = |i, x| Prim::Field { kind: FieldKind::Pin(i), pos: p(x, 1.0), size: 2.0, anchor: Anchor::Left, angle: None };
    let mut open = UserSymbol { key: "dxf_a".into(), pins: vec![pin(0.0, 0.0, "1", "")], ..Default::default() };
    let input = SymbolInput { name: "usb".into(), default: Some("false".into()), ..Default::default() };
    // Left of its origin: the drawing goes right of the symbol all the same.
    let drawing = UserSymbol { key: "dxf_b".into(), inputs: vec![input.clone()], prims: vec![shows(1, 0.0)], pins: vec![pin(-4.0, 0.0, "1", ""), pin(0.0, 0.0, "2", "usb"), pin(0.0, 4.0, "1", "usb")], ..Default::default() };
    crate::dxf_geometry::symbol_parts(&symbol_dxf(&drawing)).expect("a DXF drawing").append_to(&mut open);
    assert_eq!(open.inputs, vec![input]);
    assert_eq!(open.pins.iter().map(|x| (x.label.as_str(), x.pos)).collect::<Vec<_>>(), [("1", p(0.0, 0.0)), ("3", p(8.0, 0.0)), ("2", p(12.0, 0.0)), ("3", p(12.0, 4.0))]);
    assert_eq!(open.prims, vec![shows(2, 12.0)]);
}

#[test]
fn blocks_that_multiply_or_measures_that_are_not_finite_are_refused() {
    let mut blocks = String::new();
    for i in 0..7 {
        blocks.push_str(&format!("0\nBLOCK\n2\nB{i}\n10\n0\n20\n0\n"));
        blocks.push_str(&format!("0\nINSERT\n2\nB{}\n10\n0\n20\n0\n", i + 1).repeat(10));
        blocks.push_str("0\nENDBLK\n");
    }
    // The last block draws nothing: what counts is the work of reading it 100,000,000 times.
    blocks.push_str("0\nBLOCK\n2\nB7\n10\n0\n20\n0\n0\nENDBLK\n");
    let bomb = format!("0\nSECTION\n2\nBLOCKS\n{blocks}0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{}0\nENDSEC\n0\nEOF\n", "0\nINSERT\n2\nB0\n10\n0\n20\n0\n".repeat(10));
    assert!(crate::dxf_geometry::symbol_parts(&bomb).is_err());
    let filled = Prim::Circle { c: p(4.0, 4.0), r: 2.5, fill: true, color: None, width: 0.0, dashed: Default::default(), paint: crate::symbols::Paint { fill_color: None, no_stroke: true } };
    let dxf = symbol_dxf(&UserSymbol { key: "dxf_inf".into(), prims: vec![filled], ..Default::default() });
    let at = dxf.find("\n72\n2\n10\n").expect("the arc centre") + "\n72\n2\n10\n".len();
    let end = at + dxf[at..].find('\n').unwrap();
    let parts = crate::dxf_geometry::symbol_parts(&format!("{}1e39{}", &dxf[..at], &dxf[end..])).expect("a DXF drawing");
    assert!(parts.prims.is_empty() && parts.skipped == 1, "a graphic that is not finite is not read: {:?}", parts.prims);
}

#[test]
fn the_layers_of_a_symbol_are_only_in_its_drawing() {
    let page = pages_dxf_with(&demo_project(), &Analysis::build(&demo_project()), &[1], true);
    assert!(!page.contains(LOGIC_LAYER) && !page.contains(BRIDGE_LAYER));
    assert!(symbol_dxf(&UserSymbol::default()).contains(BRIDGE_LAYER));
}

#[test]
fn a_drawing_scaled_beyond_every_number_gives_no_graphic() {
    let text = "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nB\n10\n0\n20\n0\n0\nLINE\n10\n1e30\n20\n0\n11\n0\n21\n1\n0\nENDBLK\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nINSERT\n2\nB\n10\n0\n20\n0\n41\n1e30\n0\nENDSEC\n0\nEOF\n";
    let parts = crate::dxf_geometry::symbol_parts(text).expect("a DXF drawing");
    assert_eq!((parts.prims.len(), parts.skipped), (0, 1));
}

/// A line of 100 x 50 and a circle in a drawing in millimetres.
const DXF: &str = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n10\n20\n10\n11\n110\n21\n60\n0\nCIRCLE\n8\n0\n10\n60\n20\n35\n40\n10\n0\nENDSEC\n0\nEOF\n";

#[test]
fn a_dxf_drawing_is_scaled_to_the_width_and_keeps_its_proportions() {
    let pins = crate::symbol_image::parse_pins("1:0,8").unwrap();
    let u = crate::dxf_geometry::drawing_symbol(&[], "Part", DXF, 20.0, None, pins).unwrap();
    assert_eq!((u.name.as_str(), u.pins.len()), ("Part", 1));
    let Prim::Line { a, b, .. } = &u.prims[0] else { panic!("{:?}", u.prims) };
    assert!(a.dist(p(0.0, 10.0)) < 1e-3 && b.dist(p(20.0, 0.0)) < 1e-3, "{a:?} {b:?}");
    assert!(matches!(&u.prims[1], Prim::Circle { r, .. } if (r - 2.0).abs() < 1e-3));
    let low = crate::dxf_geometry::drawing_symbol(&[], "Part", DXF, 20.0, Some(5.0), Vec::new()).unwrap();
    assert!(matches!(&low.prims[1], Prim::Circle { r, .. } if (r - 1.0).abs() < 1e-3));
    assert!(crate::dxf_geometry::drawing_symbol(&[], "Part", "no drawing", 20.0, None, Vec::new()).is_err());
}

#[test]
fn outlines_keep_their_colour_width_and_fill() {
    let prims = vec![
        Prim::Line { a: p(0.0, 0.0), b: p(10.0, 0.0), dashed: Default::default(), color: Some([255, 0, 0]), width: 0.25 },
        Prim::Poly { pts: vec![p(0.0, 0.0), p(5.0, 0.0), p(0.0, 5.0)], closed: true, fill: true, color: Some([0, 0, 255]), width: 0.0, dashed: Default::default(), paint: Default::default() },
        Prim::Circle { c: p(20.0, 0.0), r: 2.0, fill: false, color: Some([0, 128, 0]), width: 0.0, dashed: Default::default(), paint: Default::default() },
    ];
    let u = UserSymbol { key: "dxf_outline".into(), name: "Outline".into(), prims: prims.clone(), pins: vec![pin(0.0, 0.0, "1", "")], ..Default::default() };
    // Drawn as objects the CAD program shows (a SOLID for the fill), not kept only in the JSON of the symbol.
    let dxf = symbol_dxf(&u);
    assert!(dxf.contains("0\nSOLID\n") && dxf.contains("420\n") && dxf.contains("370\n25\n"), "{dxf}");
    assert_eq!(round_trip(&u).prims, prims);
}

#[test]
fn a_filled_circle_is_a_solid_hatch_and_comes_back_filled() {
    let u = UserSymbol {
        key: "dxf_dot".into(),
        name: "Dot".into(),
        prims: vec![Prim::Circle { c: p(20.0, 5.0), r: 2.0, fill: true, color: Some([255, 0, 0]), width: 0.0, dashed: Default::default(), paint: Default::default() }],
        pins: vec![pin(0.0, 0.0, "1", "")],
        ..Default::default()
    };
    let dxf = symbol_dxf(&u);
    assert!(dxf.contains("0\nHATCH\n") && dxf.contains("2\nSOLID\n") && !dxf.contains("0\nPOLYLINE\n"), "{dxf}");
    assert_eq!(round_trip(&u).prims, u.prims);
}

#[test]
fn a_filled_polygon_of_five_corners_is_a_solid_hatch_and_comes_back_filled() {
    let pts = vec![p(0.0, 0.0), p(6.0, 0.0), p(7.0, 4.0), p(3.0, 7.0), p(-1.0, 4.0)];
    let u = UserSymbol {
        key: "dxf_pent".into(),
        name: "Pentagon".into(),
        prims: vec![Prim::Poly { pts: pts.clone(), closed: true, fill: true, color: Some([0, 0, 255]), width: 0.0, dashed: Default::default(), paint: Default::default() }],
        pins: vec![pin(0.0, 0.0, "1", "")],
        ..Default::default()
    };
    let dxf = symbol_dxf(&u);
    assert!(dxf.contains("0\nHATCH\n") && dxf.contains("0\nPOLYLINE\n"), "the fill and its outline: {dxf}");
    assert_eq!(round_trip(&u).prims, u.prims);
}

/// Outline and fill are two objects of a drawing, each with its colour, and one graphic of the symbol.
#[test]
fn shapes_with_an_outline_and_a_fill_of_their_own_come_back() {
    use crate::symbols::Paint;
    let (red, blue) = (Some([255, 0, 0]), Some([0, 0, 255]));
    let square = vec![p(0.0, 0.0), p(4.0, 0.0), p(4.0, 4.0), p(0.0, 4.0)];
    let five = vec![p(0.0, 0.0), p(6.0, 0.0), p(7.0, 4.0), p(3.0, 7.0), p(-1.0, 4.0)];
    let poly = |pts: &Vec<P>, fill, color, width, dashed: bool, paint| Prim::Poly { pts: pts.clone(), closed: true, fill, color, width, dashed: dashed.into(), paint };
    let circle = |fill, color, width, dashed: bool, paint| Prim::Circle { c: p(4.0, 4.0), r: 3.0, fill, color, width, dashed: dashed.into(), paint };
    let two = Paint { fill_color: blue, no_stroke: false };
    let only_fill = Paint { fill_color: None, no_stroke: true };
    for prim in [
        poly(&square, true, red, 0.5, false, two),
        poly(&five, true, red, 0.5, true, two),
        poly(&five, true, None, 0.0, false, two),
        poly(&square, true, red, 0.0, false, only_fill),
        poly(&five, true, None, 0.0, false, only_fill),
        poly(&square, false, red, 0.35, true, Paint::default()),
        circle(true, red, 0.5, true, two),
        circle(true, None, 0.0, false, two),
        circle(true, red, 0.0, false, only_fill),
        circle(false, red, 0.7, true, Paint::default()),
    ] {
        let u = UserSymbol { key: "dxf_paint".into(), name: "Paint".into(), prims: vec![prim.clone()], ..Default::default() };
        assert_eq!(round_trip(&u).prims, [prim]);
    }
}

#[test]
fn a_cad_hatch_with_rounded_corners_is_one_filled_polygon() {
    // A rectangle of 20 × 14 with two corners rounded outwards and one cut inwards (a clockwise bulge).
    let dxf = "0\nSECTION\n2\nENTITIES\n0\nHATCH\n8\n0\n62\n1\n10\n0.0\n20\n0.0\n30\n0.0\n2\nSOLID\n70\n1\n71\n0\n91\n1\n92\n6\n72\n1\n73\n1\n93\n7\n\
               10\n0.0\n20\n0.0\n42\n0.0\n10\n15.0\n20\n0.0\n42\n0.41421356\n10\n20.0\n20\n5.0\n42\n0.0\n10\n20.0\n20\n9.0\n42\n0.41421356\n\
               10\n15.0\n20\n14.0\n42\n0.0\n10\n5.0\n20\n14.0\n42\n-0.41421356\n10\n0.0\n20\n9.0\n42\n0.0\n97\n0\n75\n0\n76\n1\n98\n0\n0\nENDSEC\n0\nEOF\n";
    let parts = crate::dxf_geometry::symbol_parts(dxf).expect("a DXF drawing");
    let [Prim::Poly { pts, closed: true, fill: true, color: Some([255, 0, 0]), .. }] = parts.prims.as_slice() else {
        panic!("one filled polygon: {:?}", parts.prims);
    };
    let area = pts.iter().zip(pts.iter().cycle().skip(1)).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f32>().abs() / 2.0;
    let quarter = std::f32::consts::PI * 25.0 / 4.0;
    let expected = 20.0 * 14.0 - 2.0 * (25.0 - quarter) - quarter;
    assert!((area - expected).abs() < 0.2, "{area} instead of {expected}");
    assert!(pts.iter().zip(pts.iter().cycle().skip(1)).all(|(a, b)| a.dist(*b) > 1e-3), "a corner twice: {pts:?}");
}

/// The graphics of the symbol read from a drawing with these entities (codes and values by blanks).
fn drawn(entities: &[&str]) -> Vec<Prim> {
    let codes = entities.iter().flat_map(|e| e.split_whitespace()).map(|x| format!("{x}\n")).collect::<String>();
    let dxf = format!("0\nSECTION\n2\nENTITIES\n{codes}0\nENDSEC\n0\nEOF\n");
    crate::dxf_geometry::symbol_parts(&dxf).expect("a DXF drawing").prims
}

#[test]
fn an_outline_and_the_hatch_in_it_are_one_graphic_with_both_colours() {
    let circle = "0 CIRCLE 8 0 62 1 10 5.0 20 5.0 40 5.0";
    let round = "0 HATCH 8 0 62 5 2 SOLID 70 1 91 1 92 1 93 1 72 2 10 5.0 20 5.0 40 5.0 50 0.0 51 360.0 73 1 97 0 75 0 76 1 98 0";
    let both = |prims: &[Prim]| matches!(prims, [Prim::Circle { fill: true, color: Some([255, 0, 0]), paint, .. }] if paint.fill_color == Some([0, 0, 255]) && !paint.no_stroke);
    let prims = drawn(&[circle, round]);
    assert!(both(&prims), "{prims:?}");
    let prims = drawn(&[round, circle]);
    assert!(both(&prims), "the outline over the hatch: {prims:?}");
    // A hatch in the line colour cannot be named beside a red outline: both stay.
    let prims = drawn(&[&round.replace("62 5 ", ""), circle]);
    assert_eq!(prims.len(), 2, "{prims:?}");
    // The hatch begins at another corner and runs the other way round; the width is that of the outline.
    let rect = "0 LWPOLYLINE 8 0 62 1 370 50 90 4 70 1 10 0.0 20 0.0 10 9.0 20 0.0 10 9.0 20 4.0 10 0.0 20 4.0";
    let fill = "0 HATCH 8 0 62 5 2 SOLID 70 1 91 1 92 2 72 0 73 1 93 4 10 9.0 20 4.0 10 9.0 20 0.0 10 0.0 20 0.0 10 0.0 20 4.0 97 0 75 0 76 1 98 0";
    let prims = drawn(&[rect, fill]);
    assert!(matches!(prims.as_slice(), [Prim::Poly { closed: true, fill: true, color: Some([255, 0, 0]), width, paint, .. }] if *width == 0.5 && paint.fill_color == Some([0, 0, 255])), "{prims:?}");
}

#[test]
fn a_rounded_outline_is_one_polygon_and_merges_with_its_hatch() {
    let corners = "10 0.0 20 0.0 42 0.0 10 15.0 20 0.0 42 0.41421356 10 20.0 20 5.0 42 0.0 10 20.0 20 14.0 42 0.0 10 0.0 20 14.0 42 0.0";
    let outline = format!("0 LWPOLYLINE 8 0 90 5 70 1 {corners}");
    let fill = format!("0 HATCH 8 0 62 5 2 SOLID 70 1 91 1 92 2 72 1 73 1 93 5 {corners} 97 0 75 0 76 1 98 0");
    let prims = drawn(&[&outline]);
    assert!(matches!(prims.as_slice(), [Prim::Poly { closed: true, fill: false, .. }]), "{prims:?}");
    let prims = drawn(&[&outline, &fill]);
    assert!(matches!(prims.as_slice(), [Prim::Poly { closed: true, fill: true, color: None, paint, .. }] if paint.fill_color == Some([0, 0, 255])), "{prims:?}");
}

#[test]
fn a_hatch_of_another_size_stays_beside_the_outline() {
    let prims = drawn(&[
        "0 CIRCLE 8 0 10 5.0 20 5.0 40 5.0",
        "0 HATCH 8 0 62 5 2 SOLID 70 1 91 1 92 1 93 1 72 2 10 5.0 20 5.0 40 3.0 50 0.0 51 360.0 73 1 97 0 75 0 76 1 98 0",
    ]);
    assert_eq!(prims.len(), 2, "{prims:?}");
}

#[test]
fn the_symbol_block_sits_above_the_texts_too() {
    use crate::symbols::{Anchor, BlockAlign, BlockRow, FieldKind, PropertyBlock};
    let p = crate::geom::p;
    let rows = vec![BlockRow::Property("DESIGNATION".into()), BlockRow::Text("Motor".into()), BlockRow::Field(FieldKind::Tag)];
    let block = PropertyBlock { rows, pos: p(0.0, -26.0), step: p(0.0, -5.0), size: 3.0, anchor: Anchor::Left, angle: 0.0, align: BlockAlign::Start, color: None };
    let turned = Prim::Text { pos: p(0.0, -20.0), text: "A long text upwards".into(), size: 3.0, anchor: Anchor::Center, angle: Some(90.0), color: None, width_factor: 1.0 };
    let half = crate::text::drawn_width("A long text upwards", 3.0, false) / 2.0;
    let field = Prim::Field { kind: FieldKind::Label, pos: p(0.0, -30.0), size: 3.0, anchor: Anchor::Left, angle: None };
    // The height each text reaches at least, in the drawing (y up).
    for (prim, highest) in [(Prim::PropertyBlock(block), 36.0), (turned, 20.0 + half), (field, 30.0)] {
        let line = Prim::Line { a: p(0.0, 0.0), b: p(10.0, 0.0), dashed: Default::default(), color: None, width: 0.0 };
        let dxf = symbol_dxf(&crate::model::symlib::UserSymbol { key: "dxf_above".into(), name: "Above".into(), prims: vec![line, prim.clone()], ..Default::default() });
        let y: f32 = dxf.split("0\nINSERT\n8\nOEC_LOGIC\n2\nOEC_SYMBOL\n10\n").nth(1).unwrap().lines().nth(2).unwrap().parse().unwrap();
        // The insertion point is 33.75 mm above the last field, that 10 mm above the highest object.
        let bottom = y - 33.75;
        assert!(bottom >= highest + 10.0 && bottom < highest + 14.0, "{prim:?}: {bottom} above {highest}");
    }
}

#[test]
fn black_and_white_graphics_of_a_symbol_keep_their_colour() {
    use crate::geom::p;
    let square = vec![p(0.0, 0.0), p(5.0, 0.0), p(5.0, 5.0), p(0.0, 5.0)];
    let prims: Vec<Prim> = [[0, 0, 0], [255, 255, 255], [1, 2, 3]]
        .into_iter()
        .flat_map(|c| {
            let text = Prim::Text { pos: p(1.0, 9.0), text: "x".into(), size: 2.0, anchor: crate::symbols::Anchor::Left, angle: None, color: Some(c), width_factor: 1.0 };
            [Prim::Poly { pts: square.clone(), closed: true, fill: true, color: Some(c), width: 0.0, dashed: Default::default(), paint: Default::default() }, text]
        })
        .collect();
    let u = crate::model::symlib::UserSymbol { key: "dxf_black".into(), name: "Black".into(), prims, ..Default::default() };
    let colours = |prims: &[Prim]| prims.iter().map(|q| match q { Prim::Poly { color, .. } | Prim::Text { color, .. } => *color, _ => None }).collect::<Vec<_>>();
    let back = crate::dxf_geometry::symbol_parts(&symbol_dxf(&u)).expect("a DXF drawing").prims;
    assert_eq!(colours(&back), colours(&u.prims));
}

#[test]
fn a_png_of_a_symbol_is_an_image_object_a_cad_program_can_move() {
    use crate::geom::p;
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x03\0\0\0\x07".to_vec();
    bytes.resize(600, 9);
    let data = crate::document::Document::new("", &bytes).data;
    // Turned by 90 degrees, between two lines: the order of the graphics is kept.
    let corners = [p(10.0, 1.0), p(10.0, 7.0), p(4.0, 7.0), p(4.0, 1.0)];
    let line = |y| Prim::Line { a: p(0.0, y), b: p(9.0, y), dashed: Default::default(), color: None, width: 0.0 };
    let prims = vec![line(1.0), Prim::Image { name: "logo ü.png".into(), data: data.clone(), corners }, line(2.0)];
    let u = crate::model::symlib::UserSymbol { key: "dxf_png".into(), name: "Png".into(), prims: prims.clone(), pins: vec![pin(0.0, 0.0, "1", "")], ..Default::default() };
    // A name another file has is left out.
    let files = crate::dxf::symbol_pictures(&u, "part", |name, _| name == "part_1.png");
    assert_eq!(files.iter().map(|f| (f.name.as_str(), f.pixels)).collect::<Vec<_>>(), [("part_2.png", [3, 7])]);
    assert_eq!(files[0].bytes, bytes);
    let dxf = crate::dxf::symbol_dxf_with(&u, &files, false);
    assert!(!dxf.contains("0\nINSERT\n8\nOEC_LOGIC\n2\nOEC_IMAGE\n"));
    let read = |dxf: &str| crate::dxf_geometry::symbol_parts(dxf).expect("a DXF drawing");
    assert_eq!(read(&dxf).prims, prims);
    // Moved in the CAD program, which wrote the whole path of the file.
    let moved = dxf.replace("10\n4.0000\n20\n-1.0000\n30\n0.0\n11\n", "10\n14.0000\n20\n4.0000\n30\n0.0\n11\n").replace("1\npart_2.png\n", "1\nC:\\Work\\PART_2.png\n");
    let back = read(&moved);
    assert_eq!(back.prims[1], Prim::Image { name: "logo ü.png".into(), data, corners: corners.map(|q| q + p(10.0, -5.0)) });
    // A picture the drawing does not hold is reported.
    let other = read(&dxf.replace("1\npart_2.png\n", "1\nother.png\n"));
    assert_eq!((other.prims.len(), other.skipped), (2, 1));
    // One placed in the CAD program comes from its file beside the drawing, asked for without its folder.
    let placed = dxf.replace("1\npart_2.png\n", "1\n/home/user/other.png\n");
    let beside = |content: &[u8]| {
        let content = content.to_vec();
        crate::dxf_geometry::symbol_parts_beside(&placed, move |name| (name == "other.png").then(|| content.clone())).expect("a DXF drawing")
    };
    let read = beside(&bytes);
    assert_eq!((read.prims.len(), read.skipped), (3, 0));
    assert!(matches!(&read.prims[1], Prim::Image { name, data, .. } if name == "other.png" && *data == files_data(&bytes)));
    assert_eq!(beside(b"no picture").skipped, 1);
    // A picture replaced by another one of the same name is the new one; a file that is no picture replaces nothing.
    let replaced = |content: Vec<u8>| crate::dxf_geometry::symbol_parts_beside(&dxf, move |_| Some(content.clone())).expect("a DXF drawing").prims;
    let mut new = bytes.clone();
    new.push(1);
    assert!(matches!(&replaced(new.clone())[1], Prim::Image { name, data, .. } if name == "part_2.png" && *data == files_data(&new)));
    assert_eq!(replaced(bytes.clone()), prims);
    assert_eq!(replaced(b"no picture".to_vec()), prims);
}

fn files_data(bytes: &[u8]) -> openecraft_parts::Shared<String> {
    crate::document::Document::new("", bytes).data
}

#[test]
fn a_hatch_boundary_with_a_clockwise_arc_or_ellipse_bulges_the_right_way() {
    // The lower half of a disc: a line from (10, 0) to (0, 0) below which the boundary runs back. A clockwise edge
    // (73 = 0) counts its angles clockwise too: from (10, 0) at 0 degrees by 180 degrees over (5, -5).
    let hatch = |arc: &str| format!("0 HATCH 8 0 62 5 2 SOLID 70 1 91 1 92 1 93 2 72 1 10 0.0 20 0.0 11 10.0 21 0.0 {arc} 97 0 75 0 76 1 98 0");
    for (arc, depth) in [
        ("72 2 10 5.0 20 0.0 40 5.0 50 0.0 51 180.0 73 0", 5.0),
        ("72 3 10 5.0 20 0.0 11 5.0 21 0.0 40 0.4 50 0.0 51 180.0 73 0", 2.0),
    ] {
        let prims = drawn(&[&hatch(arc)]);
        let [Prim::Poly { pts, fill: true, .. }] = prims.as_slice() else { panic!("{prims:?}") };
        // The graphics begin at the origin, y down: the straight side is at the top.
        let top: Vec<f32> = pts.iter().filter(|q| q.y.abs() < 1e-3).map(|q| q.x).collect();
        let width = top.iter().copied().fold(0.0, f32::max) - top.iter().copied().fold(f32::MAX, f32::min);
        assert!((width - 10.0).abs() < 0.01, "{pts:?}");
        assert!((pts.iter().map(|q| q.y).fold(0.0, f32::max) - depth).abs() < 0.05, "{pts:?}");
        // The way along the boundary has no jump: every step of the arc is short.
        assert!(pts.windows(2).filter(|w| w[0].dist(w[1]) > 2.0).count() <= 1, "{pts:?}");
    }
}

#[test]
fn graphics_of_a_drawing_take_the_colour_and_width_of_their_layer() {
    let layers = "0\nLAYER\n2\nRED\n70\n0\n62\n1\n370\n50\n0\nLAYER\n2\nORANGE\n70\n0\n62\n-30\n0\nLAYER\n2\nWHITE\n70\n0\n62\n7\n0\nLAYER\n2\nOEC_LINES\n70\n0\n62\n3\n";
    let line = |layer: &str, y: u32, codes: &str| format!("0\nLINE\n8\n{layer}\n{codes}10\n0.0\n20\n{y}.0\n11\n9.0\n21\n{y}.0\n");
    let entities = [
        line("RED", 0, ""),
        line("RED", 1, "62\n256\n370\n-1\n"),
        line("RED", 2, "62\n5\n370\n25\n"),
        line("RED", 3, "62\n7\n370\n-3\n"),
        line("ORANGE", 4, ""),
        line("WHITE", 5, ""),
        line("OEC_LINES", 6, ""),
        "0\nINSERT\n8\nRED\n2\nPART\n10\n0.0\n20\n7.0\n".to_string(),
        "0\nTEXT\n8\nRED\n10\n0.0\n20\n9.0\n40\n2.0\n1\nabc\n".to_string(),
    ];
    let dxf = format!(
        "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n{layers}0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nPART\n10\n0.0\n20\n0.0\n{}0\nENDBLK\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{}0\nENDSEC\n0\nEOF\n",
        line("0", 0, ""),
        entities.concat()
    );
    let red = Some([255, 0, 0]);
    let looks: Vec<_> = crate::dxf_geometry::symbol_parts(&dxf).expect("a DXF drawing").prims.iter().map(|q| match q {
        Prim::Line { color, width, .. } => (*color, *width),
        Prim::Text { color, .. } => (*color, -1.0),
        q => panic!("{q:?}"),
    }).collect();
    // The layers of a symbol drawing (OEC_…) are the look of the drawing, not of the graphics.
    let orange = Some(crate::graphics::aci_rgb(30));
    assert_eq!(looks, [(red, 0.5), (red, 0.5), (Some([0, 0, 255]), 0.25), (None, 0.0), (orange, 0.0), (None, 0.0), (None, 0.0), (red, 0.5), (red, -1.0)]);
}

#[test]
fn the_picture_a_part_picture_shows_without_a_part_is_an_image_object() {
    use crate::geom::p;
    use crate::symbols::PictureSource;
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x03\0\0\0\x07".to_vec();
    bytes.resize(600, 9);
    let data = crate::document::Document::new("", &bytes).data;
    let corners = |x: f32| [p(x, 1.0), p(x + 6.0, 1.0), p(x + 6.0, 5.0), p(x, 5.0)];
    let prims = vec![
        Prim::PartPicture { source: PictureSource::Part(2), name: "logo.png".into(), data, corners: corners(1.0) },
        // Without a picture of its own there is nothing to show: it stays a block.
        Prim::PartPicture { source: PictureSource::Function, name: String::new(), data: Default::default(), corners: corners(11.0) },
    ];
    let u = crate::model::symlib::UserSymbol { key: "dxf_part_png".into(), name: "Png".into(), prims: prims.clone(), pins: vec![pin(0.0, 0.0, "1", "")], ..Default::default() };
    let files = crate::dxf::symbol_pictures(&u, "part", |_, _| false);
    assert_eq!(files.iter().map(|f| (f.prim, f.name.as_str())).collect::<Vec<_>>(), [(0, "part_1.png")]);
    let dxf = crate::dxf::symbol_dxf_with(&u, &files, false);
    assert_eq!((dxf.matches("0\nIMAGE\n").count(), dxf.matches("0\nINSERT\n8\nOEC_LOGIC\n2\nOEC_IMAGE\n").count()), (1, 1));
    assert_eq!(crate::dxf_geometry::symbol_parts(&dxf).expect("a DXF drawing").prims, prims);
}

#[test]
fn a_graphic_in_a_block_of_an_older_drawing_is_read() {
    use crate::geom::p;
    let line = |a, b, dashed: bool| Prim::Line { a, b, dashed: dashed.into(), color: Some([255, 0, 0]), width: 0.5 };
    let (first, graphic) = (line(p(0.0, 0.0), p(9.0, 0.0), false), line(p(1.0, 2.0), p(4.0, 2.0), true));
    let u = crate::model::symlib::UserSymbol { key: "dxf_old".into(), name: "Old".into(), prims: vec![first.clone()], pins: vec![pin(0.0, 0.0, "1", "")], ..Default::default() };
    let block = "0\nBLOCK\n8\n0\n2\nOEC_$GRAPHIC_1\n70\n2\n10\n0.0\n20\n0.0\n0\nLINE\n8\n0\n10\n1.0\n20\n-2.0\n11\n4.0\n21\n-2.0\n0\nENDBLK\n8\n0\n";
    let insert = |angle: &str| format!(
        "0\nINSERT\n8\nOEC_LOGIC\n2\nOEC_$GRAPHIC_1\n10\n5.0\n20\n-3.0\n50\n{angle}\n66\n1\n0\nATTRIB\n8\nOEC_LOGIC\n10\n0.0\n20\n0.0\n40\n1.0\n1\n{}\n2\nPRIM\n70\n1\n0\nSEQEND\n8\nOEC_LOGIC\n",
        crate::dxf::setting_text(&graphic)
    );
    let read = |angle: &str| {
        let dxf = crate::dxf::symbol_dxf(&u).replacen("2\nBLOCKS\n", &format!("2\nBLOCKS\n{block}"), 1).replacen("2\nENTITIES\n", &format!("2\nENTITIES\n{}", insert(angle)), 1);
        crate::dxf_geometry::symbol_parts(&dxf).expect("a DXF drawing")
    };
    // Moved in the CAD program: the graphic of the field with all it has.
    let moved = read("0.0");
    assert_eq!((moved.prims, moved.skipped), (vec![line(p(6.0, 5.0), p(9.0, 5.0), true), first.clone()], 0));
    // Turned: as it is drawn.
    let turned = read("90.0").prims;
    assert!(turned.len() == 2 && turned.contains(&first), "{turned:?}");
    assert!(turned.iter().any(|q| matches!(q, Prim::Line { a, b, dashed: crate::symbols::Dash::Solid, .. } if (a.x - b.x).abs() < 0.01 && ((a.y - b.y).abs() - 3.0).abs() < 0.01)), "{turned:?}");
}

#[test]
fn a_hatch_with_a_hole_or_a_pattern_covers_nothing() {
    let ring = |at: f32, r: f32| format!("92 1 93 1 72 2 10 {at:.1} 20 5.0 40 {r:.1} 50 0.0 51 360.0 73 1 97 0");
    let hatch = |name: &str, paths: &[String]| format!("0 HATCH 8 0 62 5 2 {name} 70 1 91 {} {} 75 0 76 1 98 0", paths.len(), paths.join(" "));
    let fills = |hatch: &str| drawn(&[hatch]).iter().map(|q| matches!(q, Prim::Circle { fill: true, .. })).collect::<Vec<_>>();
    assert_eq!(fills(&hatch("SOLID", &[ring(5.0, 5.0), ring(5.0, 2.0)])), [false, false], "a ring");
    assert_eq!(fills(&hatch("SOLID", &[ring(5.0, 5.0), ring(25.0, 2.0)])), [true, true], "two discs beside each other");
    assert_eq!(fills(&hatch("ANSI31", &[ring(5.0, 5.0)])), [false]);
}

#[test]
fn a_kept_graphic_comes_back_to_its_place_after_an_attribute_block() {
    use crate::symbols::{BlockAlign, BlockRow, PropertyBlock};
    let line = |y: f32| Prim::Line { a: p(0.0, y), b: p(9.0, y), dashed: Default::default(), color: None, width: 0.0 };
    let rows = ["A", "", "C"].map(|t| BlockRow::Text(t.into())).to_vec();
    let block = PropertyBlock { rows, pos: p(0.0, 20.0), step: p(0.0, 4.0), size: 2.0, anchor: crate::symbols::Anchor::Left, angle: 0.0, align: BlockAlign::Start, color: None };
    let kept = Prim::Path { pts: vec![p(0.0, 5.0), p(9.0, 5.0), p(9.0, 8.0)], closed: false, fill: false, color: None, width: 0.5, dashed: true.into(), paint: Default::default() };
    let prims = vec![Prim::PropertyBlock(block), line(1.0), kept.clone(), line(2.0)];
    let u = UserSymbol { key: "dxf_order".into(), name: "Order".into(), prims, pins: vec![pin(0.0, 0.0, "1", "")], ..Default::default() };
    let back = round_trip(&u).prims;
    assert_eq!(back.len(), 5, "the block is a text for each of its two rows: {back:?}");
    assert_eq!(back[2..], [line(1.0), kept, line(2.0)]);
}

#[test]
fn a_text_that_reads_like_a_token_stays_a_text() {
    let text = |text: &str| Prim::Text { pos: p(1.0, 1.0), text: text.into(), size: 2.0, anchor: crate::symbols::Anchor::Left, angle: None, color: None, width_factor: 1.0 };
    let prims = vec![text("<LABEL>"), text("<PROPERTY X>"), text("<L1>")];
    let u = UserSymbol { key: "dxf_literal".into(), name: "Literal".into(), prims: prims.clone(), pins: vec![pin(0.0, 0.0, "1", "")], ..Default::default() };
    assert_eq!(round_trip(&u).prims, prims);
}

#[test]
fn the_width_factor_of_a_text_comes_back() {
    let with = |factor: f32| {
        let mut prim = text(p(1.0, 2.0), "narrow", 2.0, None);
        if let Prim::Text { width_factor, .. } = &mut prim {
            *width_factor = factor;
        }
        prim
    };
    let prims = vec![with(0.8), with(1.0), with(1.5)];
    let u = UserSymbol { key: "dxf_width".into(), name: "Width".into(), prims, pins: vec![pin(0.0, 0.0, "1", "")], ..Default::default() };
    let factors: Vec<f32> = round_trip(&u).prims.iter().map(|x| if let Prim::Text { width_factor, .. } = x { *width_factor } else { panic!("{x:?}") }).collect();
    assert_eq!(factors, [0.8, 1.0, 1.5]);
}

#[test]
fn the_grid_of_a_symbol_is_not_read_back() {
    let line = Prim::Line { a: p(0.0, 0.0), b: p(8.0, 4.0), dashed: Default::default(), color: None, width: 0.0 };
    let pin = crate::model::symlib::UserPin { pos: p(0.0, -4.0), ..Default::default() };
    let u = UserSymbol { key: "dxf_grid".into(), name: "Grid".into(), prims: vec![line], pins: vec![pin], ..Default::default() };
    let (plain, with) = (symbol_dxf_with(&u, &[], false), symbol_dxf_with(&u, &[], true));
    // 64 mm around a symbol of 8 x 8 mm, a point every 4 mm.
    let points = |dxf: &str| dxf.matches(&format!("0\nPOINT\n8\n{GRID_LAYER}\n")).count();
    assert_eq!(points(&plain), 0);
    assert!((1200..1300).contains(&points(&with)), "{}", points(&with));
    let read = |dxf: &str| {
        let mut back = UserSymbol::default();
        crate::dxf_geometry::symbol_parts(dxf).expect("a DXF drawing").apply_to(&mut back);
        back
    };
    assert_eq!(read(&with), read(&plain));
}

/// A line, an open and a closed polygon and a circle of each line type.
fn graphics_of_every_line_type() -> Vec<Prim> {
    use crate::symbols::Dash;
    let mut prims = Vec::new();
    for (i, dashed) in Dash::ALL.into_iter().enumerate() {
        let y = 20.0 * i as f32;
        prims.push(Prim::Line { a: p(0.0, y), b: p(30.0, y), dashed, color: None, width: 0.0 });
        for closed in [false, true] {
            let x = if closed { 80.0 } else { 40.0 };
            prims.push(Prim::Poly { pts: vec![p(x, y), p(x + 30.0, y), p(x + 30.0, y + 8.0)], closed, fill: false, color: None, width: 0.5, dashed, paint: Default::default() });
        }
        prims.push(Prim::Circle { c: p(130.0, y), r: 6.0, fill: false, color: None, width: 0.0, dashed, paint: Default::default() });
    }
    prims
}

#[test]
fn the_line_types_of_symbol_graphics_are_those_of_cad_programs() {
    let u = UserSymbol { key: "user:types".into(), name: "Types".into(), prims: graphics_of_every_line_type(), ..Default::default() };
    let dxf = symbol_dxf(&u);
    for name in ["DASHED", "DASHDOT", "DOT", "DIVIDE"] {
        assert!(dxf.contains(&format!("0\nLTYPE\n2\n{name}\n")), "{name}");
        assert_eq!(dxf.matches(&format!("\n6\n{name}\n")).count(), 4, "{name}");
    }
    assert_eq!(round_trip(&u).prims, u.prims);
}

#[test]
fn line_types_of_other_programs_become_the_nearest() {
    use crate::symbols::Dash;
    for (name, dash) in [
        ("Continuous", Dash::Solid),
        ("HIDDEN2", Dash::Dashed),
        ("DASHEDX2", Dash::Dashed),
        ("CENTER", Dash::DashDot),
        ("DashDot2", Dash::DashDot),
        ("DOTX2", Dash::Dotted),
        ("PHANTOM", Dash::DashDotDot),
        ("ACAD_ISO05W100", Dash::DashDot),
    ] {
        let table = "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLTYPE\n0\nLTYPE\n2\nACAD_ISO05W100\n49\n24.0\n49\n-3.0\n49\n0.0\n49\n-3.0\n0\nENDTAB\n0\nENDSEC\n";
        let dxf = format!("{table}0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n6\n{name}\n10\n0.0\n20\n0.0\n11\n20.0\n21\n0.0\n0\nENDSEC\n0\nEOF\n");
        let mut u = UserSymbol::default();
        crate::dxf_geometry::symbol_parts(&dxf).unwrap().apply_to(&mut u);
        assert!(matches!(u.prims[..], [Prim::Line { dashed, .. }] if dashed == dash), "{name}: {:?}", u.prims);
    }
}

#[test]
fn symbol_dxf_larger_than_5_mb_imports_up_to_20_mb() {
    let comment_line = format!("999\n{}\n", "x".repeat(995));
    let mut six_mb = String::with_capacity(6 << 20);
    six_mb.push_str("0\nSECTION\n2\nHEADER\n");
    while six_mb.len() < (6 << 20) {
        six_mb.push_str(&comment_line);
    }
    six_mb.push_str("0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0.0\n20\n0.0\n11\n10.0\n21\n0.0\n0\nENDSEC\n0\nEOF\n");
    let parts = crate::dxf_geometry::symbol_parts(&six_mb).expect("a 6 MB DXF drawing imports");
    assert_eq!(parts.prims.len(), 1);

    let too_big = " ".repeat((20 << 20) + 1);
    let err = crate::dxf_geometry::symbol_parts(&too_big).err().expect("drawing > 20 MB should fail");
    assert_eq!(err, "The drawing has more than 20 MB");
}

/// #2548: the capitals of A2 reached 0.2 mm into the outline of the coil above it, and those of a
/// designation on the side of the symbol lay across it.
#[test]
fn connection_point_designations_are_clear_of_the_outline() {
    use crate::model::{LabelSide, PinPlacement};
    for sides in [None, Some([LabelSide::Below, LabelSide::Above]), Some([LabelSide::Above, LabelSide::Below])] {
        let mut kit = crate::testkit::Kit::new();
        let k = kit.sym("coil", 100.0, 100.0, "-K1", "");
        if let Some(sides) = sides {
            let s = kit.prj.pages[0].symbols.iter_mut().find(|s| s.id == k).unwrap();
            (0..2).for_each(|i| s.set_pin_placement(i, PinPlacement { side: Some(sides[i]), offset: P::default() }));
        }
        let dxf = pages_dxf_with(&kit.prj, &Analysis::build(&kit.prj), &[0], false);
        let p = pairs(&dxf);
        // The baseline and the top of the capitals, from the middle of the coil upwards.
        let middle = crate::frame::of_page(&kit.prj, 0).size().1 - 100.0;
        let letters = |name: &str| {
            let text = p.chunk_by(|_, b| b.0 != 0).find(|e| e[0].1 == "TEXT" && e.contains(&(1, name))).unwrap();
            let value = |code| text.iter().find(|x| x.0 == code).unwrap().1.parse::<f32>().unwrap();
            (value(20) - middle, value(20) - middle + value(40))
        };
        // The outline is 2 mm from the middle, its line 0.25 mm wide.
        let edge = 2.0 + crate::draw::SYMBOL_W / 2.0;
        assert!(letters("A1").0 > edge, "{sides:?}: {:?}", letters("A1"));
        assert!(letters("A2").1 < -edge, "{sides:?}: {:?}", letters("A2"));
    }
}
