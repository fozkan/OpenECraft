use super::*;
use crate::interchange::{Action, Kind, Matched, Proposal};
use crate::sample::demo_project;

/// A DXF file from `code value` pairs (one per line, separated by a blank).
fn dxf(header: &str, blocks: &str, entities: &str) -> String {
    let body = |s: &str| s.trim().lines().flat_map(|l| l.trim().splitn(2, ' ').map(str::to_string).collect::<Vec<_>>()).collect::<Vec<_>>().join("\n");
    let mut out = String::new();
    for (name, content) in [("HEADER", header), ("BLOCKS", blocks), ("ENTITIES", entities)] {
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

fn import(text: &str, fit: bool) -> (Project, DxfImport) {
    let mut prj = Project::default();
    let r = import_page(&mut prj, text, "Old drawing", 0, DxfOptions { fit, symbols: None }).unwrap();
    let given = prj.numbering.given.last().unwrap();
    assert_eq!((given.group.as_str(), given.scope.clone()), (openecraft_core::allocation::PAGE, prj.pages[1].id.to_string()), "its number is marked");
    (prj, r)
}

#[test]
fn entities_become_lines_and_texts() {
    let text = dxf(
        "",
        "",
        "0 LINE\n8 0\n10 0\n20 0\n11 100\n21 0
         0 LWPOLYLINE\n90 3\n70 1\n10 0\n20 10\n10 10\n20 10\n10 10\n20 20
         0 CIRCLE\n10 50\n20 50\n40 5
         0 ARC\n10 50\n20 50\n40 10\n50 0\n51 90
         0 POLYLINE\n66 1\n70 0\n0 VERTEX\n10 0\n20 30\n0 VERTEX\n10 20\n20 30\n0 SEQEND
         0 TEXT\n10 0\n20 40\n40 3.5\n1 Motor %%c 20
         0 MTEXT\n10 0\n20 60\n40 2.5\n71 1\n1 {\\fArial;Line 1}\\PLine 2
         0 HATCH\n2 SOLID",
    );
    let (prj, r) = import(&text, false);
    let page = &prj.pages[r.page];
    assert_eq!((page.kind, page.description.as_str()), (PageKind::Schematic, "Old drawing"));
    assert_eq!(r.texts, 2);
    // Line, closed triangle, circle, arc and a polyline of one segment (a line).
    assert_eq!((r.lines, r.shapes), (2, 5));
    let kinds: Vec<ShapeKind> = page.graphics().shapes().iter().map(|s| s.kind).collect();
    assert_eq!(kinds, [ShapeKind::Line, ShapeKind::Polygon, ShapeKind::Circle, ShapeKind::Arc, ShapeKind::Line]);
    assert_eq!(r.skipped, vec!["HATCH".to_string()]);
    let texts: Vec<&str> = page.texts.iter().map(|t| t.text.as_str()).collect();
    assert!(texts.contains(&"Motor Ø 20") && texts.contains(&"Line 1\nLine 2"), "{texts:?}");
    // 1:1, y flipped: the drawing's top (y = 60 + text) is at the top of the area.
    let line = page.graphics().shapes().iter().find(|s| (s.a.x - s.b.x).abs() > 99.0).unwrap();
    assert!((line.b.x - line.a.x).abs() - 100.0 < 0.01);
    let area = crate::frame::PlotFrame::default().area();
    assert!(page.graphics().shapes().iter().all(|s| crate::graphics::shape_bounds(s).min.y >= area.min.y - 0.01));
}

#[test]
fn blocks_are_placed_scaled_and_rotated() {
    let text = dxf(
        "",
        "0 BLOCK\n2 BOX\n10 5\n20 5\n0 LINE\n10 5\n20 5\n11 15\n21 5\n0 ENDBLK",
        "0 INSERT\n2 BOX\n10 100\n20 100\n41 2\n42 2\n50 90
         0 LINE\n10 0\n20 0\n11 1\n21 0",
    );
    let (prj, r) = import(&text, false);
    let page = &prj.pages[r.page];
    assert_eq!(r.lines, 2);
    // The block line (10 long, scaled 2, turned 90°) runs vertically, 20 long.
    let l = page.graphics().shapes().iter().find(|s| (s.a.y - s.b.y).abs() > 1.0).unwrap();
    assert!(((l.a.y - l.b.y).abs() - 20.0).abs() < 0.01 && (l.a.x - l.b.x).abs() < 0.01, "{l:?}");
}

#[test]
fn large_drawings_are_scaled_to_the_page_and_units_are_respected() {
    let text = dxf("", "", "0 LINE\n10 0\n20 0\n11 4000\n21 1000");
    let (prj, r) = import(&text, true);
    assert!(r.scale < 0.1);
    let area = crate::frame::PlotFrame::default().area();
    for s in prj.pages[r.page].graphics().shapes() {
        for q in [s.a, s.b] {
            assert!(area.expand(0.01).contains(q), "{q:?}");
        }
    }
    // Inches: a 1" line is 25.4 mm.
    let text = dxf("9 $INSUNITS\n70 1", "", "0 LINE\n10 0\n20 0\n11 1\n21 0");
    let (prj, r) = import(&text, false);
    let s = &prj.pages[r.page].graphics().shapes()[0];
    assert!(((s.b.x - s.a.x).abs() - 25.4).abs() < 0.01);
}

#[test]
fn source_coordinates_survive_units_fitting_and_page_translation() {
    let text = dxf("9 $INSUNITS\n70 5", "", "0 LINE\n10 -20\n20 30\n11 400\n21 100");
    for fit in [false, true] {
        let (prj, r) = import(&text, fit);
        assert_eq!(r.source_min, p(-200.0, 300.0));
        assert_eq!(r.source_max, p(4000.0, 1000.0));
        let line = &prj.pages[r.page].graphics().shapes()[0];
        let recover = |q: P| p((q.x - r.page_origin.x) / r.scale + r.source_min.x,
                              r.source_max.y - (q.y - r.page_origin.y) / r.scale);
        for (actual, expected) in [(recover(line.a), p(-200.0, 300.0)), (recover(line.b), p(4000.0, 1000.0))] {
            assert!((actual.x - expected.x).abs() < 0.001 && (actual.y - expected.y).abs() < 0.001);
        }
        assert_eq!(r.page_origin, crate::frame::PlotFrame::default().area().min);
    }
}

#[test]
fn exported_pages_come_back() {
    let demo = demo_project();
    let page = demo.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag == "-K1")).unwrap();
    let text = crate::dxf::pages_dxf_with(&demo, &crate::analysis::Analysis::build(&demo), &[page], true);
    let (prj, r) = import(&text, true);
    assert!(r.lines > 50 && r.texts > 5, "{r:?}");
    assert!(prj.pages[r.page].texts.iter().any(|t| t.text.contains("-K1")));
}

#[test]
fn a_text_keeps_its_width_factor() {
    let (prj, r) = import(&dxf("", "", "0 TEXT\n10 0\n20 0\n40 3.5\n41 0.8\n1 Narrow\n0 TEXT\n10 0\n20 40\n40 3.5\n1 Usual\n0 MTEXT\n10 0\n20 60\n40 2.5\n41 50\n1 Framed"), false);
    let factors: Vec<(&str, f32)> = prj.pages[r.page].texts.iter().map(|t| (t.text.as_str(), t.width_factor)).collect();
    // 41 of a multiline text is the width of its frame.
    assert_eq!(factors, [("Narrow", 0.8), ("Usual", 1.0), ("Framed", 1.0)]);
}

#[test]
fn text_codes() {
    assert_eq!(clean_text("%%d90 \\U+00B1x"), "°90 ±x");
    assert_eq!(clean_text("{\\H2.5;\\C1;Red}\\Pnext"), "Red\nnext");
    assert_eq!(clean_text("a\\\\b"), "a\\b");
}

#[test]
fn files_that_are_no_dxf_are_refused() {
    let mut prj = Project::default();
    assert!(import_page(&mut prj, "hello", "x", 0, DxfOptions::default()).is_err());
    assert!(import_page(&mut prj, &dxf("", "", ""), "x", 0, DxfOptions::default()).unwrap_err().contains("nothing"));
    assert_eq!(prj.pages.len(), 1);
}

#[test]
fn texts_turn_with_their_block() {
    let text = dxf(
        "",
        "0 BLOCK\n2 LBL\n10 0\n20 0\n0 TEXT\n10 0\n20 0\n40 2.5\n50 10\n1 HELLO\n0 ENDBLK",
        "0 INSERT\n2 LBL\n10 100\n20 100\n41 2\n42 2\n50 90",
    );
    let (prj, r) = import(&text, false);
    let t = &prj.pages[r.page].texts[0];
    assert!((t.angle - 100.0).abs() < 0.01, "{t:?}");
    assert!((t.size - 5.0).abs() < 0.01, "{t:?}");
}

#[test]
fn blocks_in_a_mirrored_block_turn_the_other_way() {
    // IN: a line along x, turned 90° inside OUT; OUT is inserted mirrored in x.
    let blocks = "0 BLOCK\n2 IN\n10 0\n20 0\n0 LINE\n10 0\n20 0\n11 10\n21 0\n0 ENDBLK
                  0 BLOCK\n2 OUT\n10 0\n20 0\n0 INSERT\n2 IN\n10 0\n20 0\n50 90\n0 ENDBLK";
    let d = parse(&dxf("", blocks, "0 INSERT\n2 OUT\n10 0\n20 0\n41 -1\n42 1")).unwrap();
    let mut geo = Vec::new();
    entities(&d, &d.entities, Tf::ID, 0, "0", &mut geo, &mut BTreeSet::new());
    // Turned up to (0, 10); mirroring in x leaves it there.
    let Geo::Line(a, b, _) = &geo[0].1 else { panic!("{geo:?}") };
    assert!(a.x.abs() < 0.01 && a.y.abs() < 0.01 && b.x.abs() < 0.01 && (b.y - 10.0).abs() < 0.01, "{a:?} {b:?}");
}

const BLOCKS: &str = "0 BLOCK\n2 MOTOR\n10 5\n20 5\n0 CIRCLE\n10 5\n20 5\n40 5\n0 LINE\n10 5\n20 10\n11 5\n21 20\n0 ATTDEF\n10 0\n20 0\n40 2.5\n1 M1\n2 TAG\n0 ENDBLK";
const INSERTS: &str = "0 INSERT\n2 MOTOR\n66 1\n10 100\n20 100\n0 ATTRIB\n10 110\n20 100\n40 2.5\n1 -M1\n2 TAG\n0 ATTRIB\n10 110\n20 105\n40 2.5\n1 Pump drive\n2 DESC\n0 ATTRIB\n10 110\n20 95\n40 2.5\n1 5.5 kW\n2 RATING\n0 ATTRIB\n10 110\n20 90\n40 2.5\n1 red\n2 COLOR\n0 SEQEND
     0 INSERT\n2 MOTOR\n66 1\n10 200\n20 100\n50 90\n0 ATTRIB\n10 210\n20 100\n40 2.5\n1 -M2\n2 name\n0 SEQEND";

fn import_symbols(map: Option<AttMap>) -> (Project, DxfImport) {
    let mut prj = Project::default();
    let r = import_page(&mut prj, &dxf("", BLOCKS, INSERTS), "Old drawing", 0, DxfOptions { fit: false, symbols: map }).unwrap();
    (prj, r)
}

#[test]
fn blocks_become_symbols_and_attributes_tags() {
    let (prj, r) = import_symbols(Some(AttMap::default()));
    assert_eq!(r.symbols, 2);
    // One definition for both references: the block's circle and line.
    let def = prj.symbols.iter().find(|s| s.name == "MOTOR").unwrap();
    assert_eq!(prj.symbols.len(), 1);
    assert_eq!(def.prims.len(), 2);
    // With the prefix of user symbols the project finds it again (#2156).
    assert_eq!(def.key, "user:dxf:motor");
    assert!(prj.symbol(&def.key).is_some());
    assert!(def.prims.iter().any(|q| matches!(q, crate::symbols::Prim::Circle { .. })));
    assert!(def.prims.iter().any(|q| matches!(q, crate::symbols::Prim::Line { .. })));
    let page = &prj.pages[r.page];
    let (m1, m2) = (&page.symbols[0], &page.symbols[1]);
    assert_eq!((m1.sym.as_str(), m1.tag.as_str(), m1.function_text.as_str()), (def.key.as_str(), "-M1", "Pump drive"));
    assert_eq!(prj.devices["-M1"].values["device.technical"], "5.5 kW");
    // Names of attributes are not case sensitive; 90 degrees counter-clockwise are 3 quarter turns clockwise.
    assert_eq!((m2.tag.as_str(), m2.rot), ("-M2", 3));
    // 100 mm to the right on the drawing are 100 mm on the page.
    assert!((m2.pos.x - m1.pos.x - 100.0).abs() < 0.01 && (m2.pos.y - m1.pos.y).abs() < 0.01);
    // The attribute without a mapping stays a text, the block's geometry is no page graphics.
    assert_eq!(page.texts.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), vec!["red"]);
    assert_eq!(r.lines, 0);
}

#[test]
fn attribute_mapping_can_be_chosen() {
    assert!(AttMap::parse("COLOR=colour").is_err());
    let (prj, r) = import_symbols(Some(AttMap::parse("COLOR=function_text,DESC=device.description,TAG=tag,RATING=part").unwrap()));
    let s = &prj.pages[r.page].symbols[0];
    assert_eq!((s.tag.as_str(), s.function_text.as_str()), ("-M1", "red"));
    assert_eq!(prj.devices["-M1"].values["device.description"], "Pump drive");
    assert_eq!(prj.devices["-M1"].parts[0].number, "5.5 kW");
    assert!(AttMap::parse("TAG").is_err());
}

#[test]
fn without_the_option_blocks_stay_graphics() {
    let (prj, r) = import_symbols(None);
    assert_eq!((r.symbols, prj.symbols.len()), (0, 0));
    assert_eq!((r.lines, r.shapes), (2, 4));
}

#[test]
fn scaled_references_stay_graphics() {
    let text = dxf("", BLOCKS, "0 INSERT\n2 MOTOR\n10 0\n20 0\n41 2\n42 2");
    let mut prj = Project::default();
    let r = import_page(&mut prj, &text, "x", 0, DxfOptions { fit: false, symbols: Some(AttMap::default()) }).unwrap();
    assert_eq!((r.symbols, prj.symbols.len()), (0, 0));
    assert!(r.lines > 0);
}

#[test]
fn import_keeps_existing_device_data_and_parts_once() {
    let ins = |x: i32| format!("0 INSERT\n2 MOTOR\n66 1\n10 {x}\n20 0\n0 ATTRIB\n1 -M1\n2 TAG\n0 ATTRIB\n1 5.5 kW\n2 RATING\n0 ATTRIB\n1 ABC-1\n2 PART\n0 SEQEND");
    let text = dxf("", BLOCKS, &format!("{}\n{}", ins(0), ins(50)));
    let mut prj = Project::default();
    prj.devices.entry("-M1".into()).or_default().values.insert("device.technical".into(), "7.5 kW".into());
    let opts = || DxfOptions { fit: false, symbols: Some(AttMap::default()) };
    import_page(&mut prj, &text, "x", 0, opts()).unwrap();
    import_page(&mut prj, &text, "x", 0, opts()).unwrap();
    let dev = &prj.devices["-M1"];
    assert_eq!(dev.values["device.technical"], "7.5 kW");
    assert_eq!(dev.parts.iter().filter(|r| r.number == "ABC-1").count(), 1);
}

/// Where a point of the drawing lies on the page.
fn on_page(r: &DxfImport, q: P) -> P {
    p(r.page_origin.x + (q.x - r.source_min.x) * r.scale, r.page_origin.y + (r.source_max.y - q.y) * r.scale)
}

fn near(a: P, b: P) -> bool {
    (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() < 0.01
}

#[test]
fn curves_stay_curves_on_the_layers_of_the_drawing() {
    let tables = "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n\
        0\nLAYER\n2\nWIRES\n70\n0\n62\n5\n\
        0\nLAYER\n2\nHIDDEN\n70\n0\n62\n-7\n\
        0\nLAYER\n2\nNOPLOT\n70\n4\n62\n1\n290\n0\n\
        0\nENDTAB\n0\nENDSEC\n";
    let text = dxf(
        "",
        "",
        "0 LINE\n8 WIRES\n10 0\n20 0\n11 100\n21 0
         0 CIRCLE\n8 0\n10 50\n20 50\n40 10
         0 ARC\n8 HIDDEN\n10 120\n20 50\n40 15\n50 0\n51 90
         0 LWPOLYLINE\n8 WIRES\n90 3\n70 0\n10 0\n20 100\n42 0.5\n10 40\n20 100\n10 40\n20 140
         0 ELLIPSE\n10 200\n20 100\n11 20\n21 0\n40 0.5\n41 0\n42 6.283185307
         0 SPLINE\n71 3\n72 8\n73 4\n40 0\n40 0\n40 0\n40 0\n40 1\n40 1\n40 1\n40 1\n10 100\n20 100\n10 110\n20 120\n10 130\n20 110\n10 140\n20 130
         0 TEXT\n8 NOPLOT\n10 150\n20 100\n40 3.5\n1 Note",
    )
    .replacen("0\nSECTION\n2\nBLOCKS", &format!("{tables}0\nSECTION\n2\nBLOCKS"), 1);
    let (prj, r) = import(&text, false);
    let page = &prj.pages[r.page];
    let of = |kind: ShapeKind| page.graphics().shapes().iter().filter(|s| s.kind == kind).collect::<Vec<_>>();
    // The line, the straight segment of the polyline, the arc and the bulge, the
    // circle, the ellipse and the spline.
    assert_eq!((of(ShapeKind::Line).len(), of(ShapeKind::Arc).len(), of(ShapeKind::Polyline).len()), (2, 2, 1));
    assert_eq!((r.lines, r.shapes, r.texts), (2, 7, 1));
    let circle = of(ShapeKind::Circle)[0];
    assert!(near(circle.a, on_page(&r, p(50.0, 50.0))) && (circle.a.dist(circle.b) - 10.0).abs() < 0.01, "{circle:?}");
    let arc = of(ShapeKind::Arc).into_iter().find(|s| s.layer == "HIDDEN").unwrap();
    assert!(near(arc.a, on_page(&r, p(120.0, 50.0))) && near(arc.b, on_page(&r, p(135.0, 50.0))) && (arc.sweep - 90.0).abs() < 0.01, "{arc:?}");
    // The bulge 0.5 from (0, 100) to (40, 100): 4 atan 0.5 = 106.26°, radius 25,
    // counter-clockwise below the chord.
    let bulge = of(ShapeKind::Arc).into_iter().find(|s| s.layer == "WIRES").unwrap();
    assert!(near(bulge.b, on_page(&r, p(0.0, 100.0))) && (bulge.a.dist(bulge.b) - 25.0).abs() < 0.01 && (bulge.sweep - 106.26).abs() < 0.01, "{bulge:?}");
    assert!(near(bulge.a, on_page(&r, p(20.0, 115.0))), "{bulge:?}");
    let ellipse = of(ShapeKind::Ellipse)[0];
    assert!(near(ellipse.a, on_page(&r, p(180.0, 110.0))) && near(ellipse.b, on_page(&r, p(220.0, 90.0))) && ellipse.angle == 0.0, "{ellipse:?}");
    // The spline (a Bézier curve) runs through its ends and its middle, not along its
    // control points.
    let spline = &of(ShapeKind::Polyline)[0].pts;
    assert!(spline.len() > 10);
    assert!(near(spline[0], on_page(&r, p(100.0, 100.0))) && near(*spline.last().unwrap(), on_page(&r, p(140.0, 130.0))));
    assert!(near(spline[spline.len() / 2], on_page(&r, p(120.0, 115.0))), "{:?}", spline[spline.len() / 2]);
    // Layers with the state the drawing gives them; layer 0 is the default layer.
    assert_eq!(r.layers, ["HIDDEN", "NOPLOT", "WIRES"]);
    let layer = |name: &str| prj.layers.iter().find(|l| l.name == name).map(|l| (l.visible, l.locked, l.print));
    assert_eq!((layer("WIRES"), layer("HIDDEN"), layer("NOPLOT")), (Some((true, false, true)), Some((false, false, true)), Some((true, true, false))));
    // Their colours: blue (5), 7 (black or white) the default, red (1).
    let color = |name: &str| prj.layers.iter().find(|l| l.name == name).and_then(|l| l.color);
    assert_eq!((color("WIRES"), color("HIDDEN"), color("NOPLOT")), (Some([0, 0, 255]), None, Some([255, 0, 0])));
    assert_eq!(circle.layer, "");
    assert_eq!(page.texts[0].layer, "NOPLOT");
    // A second import uses the layers the project has.
    let mut prj2 = prj.clone();
    import_page(&mut prj2, &text, "Again", 1, DxfOptions { fit: false, symbols: None }).unwrap();
    assert_eq!(prj2.layers.len(), 3);
}

#[test]
fn curves_follow_their_block() {
    let blocks = "0 BLOCK\n2 RING\n10 0\n20 0\n0 ARC\n10 0\n20 0\n40 10\n50 0\n51 90\n0 CIRCLE\n10 0\n20 0\n40 5\n0 ENDBLK";
    let curves = |insert: &str| {
        let d = parse(&dxf("", blocks, insert)).unwrap();
        let mut geo = Vec::new();
        entities(&d, &d.entities, Tf::ID, 0, "0", &mut geo, &mut BTreeSet::new());
        geo.into_iter().map(|g| g.1).collect::<Vec<_>>()
    };
    // Scaled 2 and turned 90°: from (0, 20) to (-20, 0).
    let g = curves("0 INSERT\n2 RING\n10 0\n20 0\n41 2\n42 2\n50 90");
    let (Geo::Arc(c, r, start, sweep, _), Geo::Circle(_, cr, _)) = (&g[0], &g[1]) else { panic!("{g:?}") };
    assert!(near(*c, p(0.0, 0.0)) && (r - 20.0).abs() < 0.01 && (start - 90.0).abs() < 0.01 && (sweep - 90.0).abs() < 0.01 && (cr - 10.0).abs() < 0.01, "{g:?}");
    // Mirrored in x the arc runs from (0, 10) to (-10, 0): it starts where it ended.
    let g = curves("0 INSERT\n2 RING\n10 0\n20 0\n41 -1\n42 1");
    let Geo::Arc(_, _, start, sweep, _) = &g[0] else { panic!("{g:?}") };
    assert!((start - 90.0).abs() < 0.01 && (sweep - 90.0).abs() < 0.01, "{g:?}");
    // Scaled unequally they become polylines along the curve.
    let g = curves("0 INSERT\n2 RING\n10 0\n20 0\n41 2\n42 1");
    let (Geo::Poly(arc, false, _), Geo::Poly(circle, true, _)) = (&g[0], &g[1]) else { panic!("{g:?}") };
    assert!(near(arc[0], p(20.0, 0.0)) && near(*arc.last().unwrap(), p(0.0, 10.0)) && arc.len() > 10);
    assert!(circle.iter().any(|q| near(*q, p(10.0, 0.0))) && circle.iter().any(|q| near(*q, p(0.0, 5.0))));
}

#[test]
fn polylines_with_bulges_and_parts_of_ellipses() {
    // A slot: two straight sides and two half circles (bulge 1), closed.
    let slot = "0 LWPOLYLINE\n90 4\n70 1\n10 0\n20 0\n10 20\n20 0\n42 1\n10 20\n20 10\n10 0\n20 10\n42 1";
    let d = parse(&dxf("", "", slot)).unwrap();
    let mut geo = Vec::new();
    entities(&d, &d.entities, Tf::ID, 0, "0", &mut geo, &mut BTreeSet::new());
    let g: Vec<&Geo> = geo.iter().map(|g| &g.1).collect();
    assert_eq!(g.len(), 4, "{g:?}");
    let Geo::Arc(c, r, start, sweep, _) = g[1] else { panic!("{g:?}") };
    assert!(near(*c, p(20.0, 5.0)) && (r - 5.0).abs() < 0.01 && (start + 90.0).abs() < 0.01 && (sweep - 180.0).abs() < 0.01, "{g:?}");
    assert!(matches!(g[3], Geo::Arc(c, ..) if near(*c, p(0.0, 5.0))), "{g:?}");
    // A quarter of an ellipse stays a polyline along it.
    let quarter = "0 ELLIPSE\n10 0\n20 0\n11 20\n21 0\n40 0.5\n41 0\n42 1.5707963";
    let d = parse(&dxf("", "", quarter)).unwrap();
    let mut geo = Vec::new();
    entities(&d, &d.entities, Tf::ID, 0, "0", &mut geo, &mut BTreeSet::new());
    let Geo::Poly(pts, false, _) = &geo[0].1 else { panic!("{geo:?}") };
    assert!(near(pts[0], p(20.0, 0.0)) && near(*pts.last().unwrap(), p(0.0, 10.0)));
}

#[test]
fn elements_on_layer_0_of_a_block_take_the_layer_of_its_reference() {
    let blocks = "0 BLOCK\n2 INNER\n10 0\n20 0\n0 LINE\n8 0\n10 0\n20 0\n11 1\n21 0\n0 ENDBLK
        0 BLOCK\n2 OUTER\n10 0\n20 0\n0 LINE\n8 0\n10 0\n20 10\n11 1\n21 10\n0 LINE\n8 OWN\n10 0\n20 20\n11 1\n21 20\n0 INSERT\n8 0\n2 INNER\n10 0\n20 30\n0 ENDBLK";
    let d = parse(&dxf("", blocks, "0 INSERT\n8 SYMBOLS\n2 OUTER\n10 0\n20 0\n0 INSERT\n2 OUTER\n10 50\n20 0")).unwrap();
    let mut geo = Vec::new();
    entities(&d, &d.entities, Tf::ID, 0, "0", &mut geo, &mut BTreeSet::new());
    let layers: Vec<&str> = geo.iter().map(|g| g.0.as_str()).collect();
    // On layer 0 the reference's layer, also through a block inside on layer 0; a layer
    // of its own stays; a reference on layer 0 leaves them on 0.
    assert_eq!(layers, ["SYMBOLS", "OWN", "SYMBOLS", "0", "OWN", "0"]);
}

#[test]
fn layers_are_matched_in_any_case() {
    let mut prj = Project::default();
    prj.layers.push(crate::model::graphics::Layer { name: "Wires".into(), visible: true, locked: false, print: true, color: None, ..Default::default() });
    let r = import_page(&mut prj, &dxf("", "", "0 LINE\n8 WIRES\n10 0\n20 0\n11 100\n21 0\n0 LINE\n8 wires\n10 0\n20 10\n11 100\n21 10"), "x", 0, DxfOptions::default()).unwrap();
    assert_eq!((prj.layers.len(), r.layers.clone()), (1, vec!["Wires".to_string()]));
    assert!(prj.pages[r.page].graphics().shapes().iter().all(|s| s.layer == "Wires"));
}

#[test]
fn white_layers_keep_the_default_colour() {
    let color = |pairs: &[(i32, &str)]| layer_color(&pairs.iter().map(|(c, v)| (*c, v.to_string())).collect());
    // White would vanish on the white page, as black or white (7) does.
    assert_eq!((color(&[(62, "7")]), color(&[(62, "255")]), color(&[(62, "250"), (420, "16777215")])), (None, None, None));
    assert_eq!((color(&[(62, "251")]), color(&[(62, "254")])), (Some([80, 80, 80]), Some([190, 190, 190])));
    assert_eq!(color(&[(62, "7"), (420, "16711680")]), Some([255, 0, 0]));
}

#[test]
fn layers_of_an_own_export_come_back() {
    let mut prj = demo_project();
    let page = prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag == "-K1")).unwrap();
    prj.layers.push(crate::model::graphics::Layer { name: "My wires".into(), visible: true, locked: false, print: true, color: None, ..Default::default() });
    let id = prj.new_id();
    prj.pages[page].graphics_mut().shapes_mut().push(Shape { id, kind: ShapeKind::Line, a: p(30.0, 30.0), b: p(80.0, 30.0), layer: "My wires".into(), ..Default::default() });
    let before = prj.layers.clone();
    let text = crate::dxf::pages_dxf_with(&prj, &crate::analysis::Analysis::build(&prj), &[page], true);
    for _ in 0..2 {
        let r = import_page(&mut prj, &text, "Again", page, DxfOptions::default()).unwrap();
        // The layers by kind of the export are the default layer, a project layer
        // comes back to itself.
        assert_eq!(prj.layers, before);
        assert_eq!(r.layers, ["My wires"]);
        let shapes = prj.pages[r.page].graphics().shapes();
        assert_eq!(shapes.iter().filter(|s| s.layer == "My wires").count(), 1);
        assert!(shapes.iter().all(|s| s.layer.is_empty() || s.layer == "My wires"));
        assert!(prj.pages[r.page].texts.iter().all(|t| t.layer.is_empty()));
    }
}

#[test]
fn symbols_as_blocks_come_back_like_exploded_ones() {
    let demo = demo_project();
    let an = crate::analysis::Analysis::build(&demo);
    let page = demo.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag == "-K1")).unwrap();
    let (blocks, a) = import(&crate::dxf::pages_dxf_with(&demo, &an, &[page], true), true);
    let (exploded, b) = import(&crate::dxf::pages_dxf_with(&demo, &an, &[page], false), true);
    assert_eq!((a.lines, a.shapes, a.texts), (b.lines, b.shapes, b.texts));
    let texts = |prj: &Project, page: usize| {
        let mut t: Vec<String> = prj.pages[page].texts.iter().map(|t| format!("{} {:.1} {:.1}", t.text, t.pos.x, t.pos.y)).collect();
        t.sort();
        t
    };
    // The hidden attributes (full tag, symbol) are no texts of the page.
    assert_eq!(texts(&blocks, a.page), texts(&exploded, b.page));
}

#[test]
fn invisible_attributes_are_left_out() {
    let text = dxf(
        "",
        "0 BLOCK\n8 0\n2 B\n70 2\n10 0\n20 0\n0 LINE\n8 0\n10 0\n20 0\n11 10\n21 0\n0 ENDBLK",
        "0 INSERT\n8 0\n66 1\n2 B\n10 0\n20 0\n0 ATTRIB\n8 0\n10 0\n20 5\n40 2.5\n1 shown\n2 A\n70 0\n0 ATTRIB\n8 0\n10 0\n20 8\n40 2.5\n1 hidden\n2 H\n70 1\n0 SEQEND\n8 0",
    );
    let (prj, r) = import(&text, false);
    let texts: Vec<&str> = prj.pages[r.page].texts.iter().map(|t| t.text.as_str()).collect();
    assert_eq!(texts, ["shown"]);
    assert_eq!(r.lines, 1);
}

#[test]
fn values_that_are_no_finite_number_become_no_coordinates() {
    let text = dxf(
        "",
        "",
        "0 LINE\n8 0\n10 nan\n20 0\n11 100\n21 inf
         0 LWPOLYLINE\n90 2\n70 0\n10 NaN\n20 10\n42 -inf\n10 10\n20 1e39
         0 SPLINE\n71 1\n10 0\n20 0\n10 10\n20 nan\n40 0\n40 0\n40 nan\n40 1",
    );
    let (prj, _) = import(&text, false);
    let page = format!("{:?}", prj.pages[0]);
    // Whole words: a field may have `inf` in its name.
    assert!(!page.split(|c: char| !c.is_alphanumeric() && c != '_').any(|word| matches!(word, "NaN" | "inf")), "{page}");
}

#[test]
fn a_text_keeps_the_height_of_its_capitals_through_export_and_import() {
    let text = dxf("", "", "0 TEXT\n10 0\n20 40\n40 3.5\n1 HEIGHT");
    let (prj, r) = import(&text, false);
    assert!((prj.pages[r.page].texts[0].size - 3.5).abs() < 1e-4, "the height of a CAD text is that of its capitals");
    // Exported: the height of the capitals.
    let mut prj = Project::default();
    prj.pages[0].kind = PageKind::Graphic;
    prj.pages[0].texts.push(TextItem { id: 9, pos: P { x: 50.0, y: 50.0 }, text: "HEIGHT".into(), size: 2.5, ..Default::default() });
    let height = |prj: &Project| {
        let out = crate::dxf::pages_dxf_with(prj, &crate::analysis::Analysis::build(prj), &[0], true);
        let at = out.find("HEIGHT").unwrap();
        let before = &out[..at];
        let h = before.rfind("\n40\n").unwrap();
        before[h + 4..].lines().next().unwrap().trim().parse::<f32>().unwrap()
    };
    assert!((height(&prj) - 2.5).abs() < 1e-3, "{}", height(&prj));
}

/// Two references of a block with the tags -M1 (with data) and -M2.
fn tagged() -> String {
    dxf("", BLOCKS, INSERTS)
}

fn as_symbols() -> DxfOptions {
    DxfOptions { fit: false, symbols: Some(AttMap::default()) }
}

fn rows(p: &Proposal, kind: Kind) -> Vec<(&str, Action)> {
    p.rows.iter().filter(|r| r.kind == kind).map(|r| (r.key.as_str(), r.action)).collect()
}

fn device<'a>(p: &'a Proposal, tag: &str) -> &'a crate::interchange::Row {
    p.rows.iter().find(|r| r.kind == Kind::Device && r.key == tag).unwrap()
}

/// The changes of a device as field, old and new value.
fn changes<'a>(p: &'a Proposal, tag: &str) -> Vec<(&'a str, &'a str, &'a str)> {
    device(p, tag).changes.iter().map(|c| (c.field.as_str(), c.old.as_str(), c.new.as_str())).collect()
}

#[test]
fn a_drawing_is_proposed_without_changing_the_project() {
    let prj = Project::default();
    let p = propose(&prj, &tagged(), "Old drawing", 0, as_symbols()).unwrap();
    assert!(p.whole && prj == Project::default());
    let mut done = prj.clone();
    let r = import_page(&mut done, &tagged(), "Old drawing", 0, as_symbols()).unwrap();
    assert_eq!(rows(&p, Kind::Document), [(done.pages[r.page].name.as_str(), Action::Add)]);
    assert_eq!(rows(&p, Kind::Symbol), [("MOTOR", Action::Add)]);
    assert_eq!(rows(&p, Kind::Device), [("-M1", Action::Add), ("-M2", Action::Add)]);
    assert_eq!(changes(&p, "-M1"), [("device.technical", "", "5.5 kW")]);
    assert_eq!((device(&p, "-M1").object, device(&p, "-M1").matched), (None, None));
}

#[test]
fn a_second_import_finds_the_devices_by_their_tag() {
    let mut prj = Project::default();
    import_page(&mut prj, &tagged(), "Old drawing", 0, as_symbols()).unwrap();
    // Without IDs, as in a project of an older version; -M2 is a symbol without data of its own.
    prj.devices.remove("-M2");
    assert_eq!(prj.device_id("-M1"), None);
    let p = propose(&prj, &tagged(), "Old drawing", 1, as_symbols()).unwrap();
    assert_eq!(rows(&p, Kind::Symbol), [("MOTOR", Action::Unchanged)]);
    assert_eq!(rows(&p, Kind::Device), [("-M1", Action::Unchanged), ("-M2", Action::Unchanged)]);
    assert_eq!((device(&p, "-M2").object, device(&p, "-M2").matched), (None, Some(Matched::Key)));

    // With them the row names the device; its data are rows of the project now.
    prj.move_values_to_rows();
    let p = propose(&prj, &tagged(), "Old drawing", 1, as_symbols()).unwrap();
    assert_eq!(rows(&p, Kind::Device), [("-M1", Action::Unchanged), ("-M2", Action::Unchanged)]);
    assert!(prj.device_id("-M1").is_some());
    assert_eq!((device(&p, "-M1").object, device(&p, "-M1").matched), (prj.device_id("-M1"), Some(Matched::Key)));

    // Another value of the drawing does not replace the one of the project; a new part is added.
    let other = tagged().replace("5.5 kW", "7.5 kW").replace("\n2\nCOLOR", "\n2\nPART");
    let p = propose(&prj, &other, "Old drawing", 1, as_symbols()).unwrap();
    assert_eq!(device(&p, "-M1").action, Action::Change);
    assert_eq!(changes(&p, "-M1"), [("part", "", "red")]);
}

#[test]
fn a_block_drawn_otherwise_becomes_another_symbol_and_says_so() {
    let mut prj = Project::default();
    import_page(&mut prj, &tagged(), "Old drawing", 0, as_symbols()).unwrap();
    let wider = dxf("", &BLOCKS.replace("40 5\n", "40 6\n"), INSERTS);
    let p = propose(&prj, &wider, "Old drawing", 1, as_symbols()).unwrap();
    assert_eq!(rows(&p, Kind::Symbol), [("MOTOR", Action::Add)]);
    assert!(p.rows.iter().find(|r| r.kind == Kind::Symbol).unwrap().reason.contains("another symbol of this name"));
}

#[test]
fn a_tag_of_several_blocks_is_one_device() {
    let p = propose(&Project::default(), &tagged().replace("-M2", "-M1"), "Old drawing", 0, as_symbols()).unwrap();
    assert_eq!(rows(&p, Kind::Device), [("-M1", Action::Add)]);
    assert!(device(&p, "-M1").reason.starts_with("2 blocks"), "{p:?}");
}

#[test]
fn only_blocks_with_a_tag_are_offered_as_symbols() {
    assert!(tagged_blocks(&tagged()));
    assert!(!tagged_blocks(&tagged().replace("\n2\nTAG", "\n2\nCOLOR").replace("\n2\nname", "\n2\nCOLOR")));
    assert!(!tagged_blocks(&dxf("", "", "0 LINE\n10 0\n20 0\n11 100\n21 0")));
    assert!(!tagged_blocks("no drawing"));
    // Without the option the drawing is graphics alone.
    let p = propose(&Project::default(), &tagged(), "x", 0, DxfOptions { fit: false, symbols: None }).unwrap();
    assert!(rows(&p, Kind::Symbol).is_empty() && rows(&p, Kind::Device).is_empty());
    assert!(propose(&Project::default(), "no drawing", "x", 0, as_symbols()).is_err());
}

#[test]
fn logic_blocks_are_not_symbols_of_the_page_import() {
    let blocks = "0 BLOCK\n2 OEC_PIN\n10 0\n20 0\n0 ENDBLK\n0 BLOCK\n2 OEC_BRIDGE\n10 0\n20 0\n0 ENDBLK";
    let inserts = "0 INSERT\n2 OEC_PIN\n8 OEC_LOGIC\n10 1\n20 1\n0 INSERT\n2 OEC_BRIDGE\n8 OEC_LOGIC\n10 2\n20 2\n0 LINE\n10 0\n20 0\n11 5\n21 0";
    let mut prj = Project::default();
    let r = import_page(&mut prj, &dxf("", blocks, inserts), "Old drawing", 0, DxfOptions { fit: false, symbols: None }).unwrap();
    assert_eq!(r.symbols, 0);
    assert!(prj.symbols.is_empty());
    assert_eq!(r.lines, 1, "the ordinary line is still imported");
}

#[test]
fn the_drawing_of_a_symbol_opened_as_a_page_is_its_graphics_only() {
    use crate::symbols::{Anchor, FieldKind, Prim};
    let u = crate::model::symlib::UserSymbol {
        key: "motor".into(),
        name: "Motor".into(),
        letter: "M".into(),
        prims: vec![
            Prim::Line { a: p(0.0, 0.0), b: p(8.0, 0.0), dashed: Default::default(), color: None, width: 0.0 },
            Prim::Circle { c: p(4.0, 4.0), r: 2.0, fill: true, color: None, width: 0.0, dashed: Default::default(), paint: Default::default() },
            Prim::Field { kind: FieldKind::Tag, pos: p(1.0, 1.0), size: 2.0, anchor: Anchor::Left, angle: None },
            Prim::Image { name: "logo.png".into(), data: "QUJD".to_string().into(), corners: [p(0.0, 0.0), p(4.0, 0.0), p(4.0, 4.0), p(0.0, 4.0)] },
        ],
        pins: vec![crate::model::symlib::UserPin { pos: p(0.0, 0.0), label: "1".into(), ..Default::default() }],
        ..Default::default()
    };
    for symbols in [None, Some(AttMap::default())] {
        let mut prj = Project::default();
        let r = import_page(&mut prj, &crate::dxf::symbol_dxf(&u), "x", 0, DxfOptions { fit: false, symbols }).unwrap();
        assert_eq!((r.symbols, prj.symbols.len(), prj.devices.len()), (0, 0, 0), "the name of the symbol is no device");
        assert_eq!((r.lines, r.texts), (1, 1), "no markers nor settings; the dynamic text shows its token");
        assert!(r.shapes > 1, "the filled circle");
    }
}

#[test]
fn a_turned_text_of_a_block_keeps_its_direction() {
    let text = dxf("", "0 BLOCK\n2 SIGN\n10 0\n20 0\n0 TEXT\n10 0\n20 0\n40 2.5\n1 UP\n50 90\n0 ENDBLK", "0 INSERT\n2 SIGN\n10 0\n20 0");
    let mut prj = Project::default();
    import_page(&mut prj, &text, "x", 0, DxfOptions { fit: false, symbols: Some(AttMap::default()) }).unwrap();
    assert!(matches!(prj.symbols[0].prims[0], crate::symbols::Prim::Text { angle: Some(a), .. } if a == 90.0), "{:?}", prj.symbols[0].prims);
}

#[test]
fn cad_hatches_come_back_as_filled_shapes() {
    let text = dxf(
        "",
        "",
        "0 HATCH\n2 SOLID\n70 1\n91 1\n92 7\n72 0\n73 1\n93 4\n10 0\n20 0\n10 10\n20 0\n10 10\n20 10\n10 0\n20 10\n97 0\n75 0\n76 1\n98 0\n\
         0 HATCH\n2 SOLID\n70 1\n91 1\n92 0\n93 1\n72 2\n10 5\n20 5\n40 3\n50 0\n51 360\n73 1\n97 0\n75 0\n76 1\n98 0",
    );
    let (prj, r) = import(&text, false);
    let shapes = prj.pages[r.page].graphics().shapes();
    assert!(shapes.iter().any(|s| s.kind == ShapeKind::Polygon && s.fill && s.pts.len() == 4), "{shapes:?}");
    assert!(shapes.iter().any(|s| s.kind == ShapeKind::Circle && s.fill), "{shapes:?}");
}

#[test]
fn a_cad_hatch_of_an_ellipse_comes_back_as_a_filled_ellipse() {
    let text = dxf(
        "",
        "",
        "0 HATCH\n2 SOLID\n70 1\n91 1\n92 5\n93 1\n72 3\n10 -30.0\n20 88.0\n11 75.0\n21 -0.9\n40 0.25\n50 0\n51 360\n73 1\n97 0\n75 0\n76 1\n98 0",
    );
    let (prj, r) = import(&text, false);
    let shapes = prj.pages[r.page].graphics().shapes();
    assert!(shapes.iter().any(|s| s.kind == ShapeKind::Ellipse && s.fill), "{shapes:?}");
}

#[test]
fn an_outline_and_the_hatch_of_its_boundary_are_one_filled_shape() {
    let text = dxf(
        "",
        "",
        "0 ELLIPSE\n8 0\n10 -30.0\n20 88.0\n11 75.0\n21 -0.9\n40 0.25\n41 0\n42 6.2831853\n\
         0 HATCH\n2 SOLID\n70 1\n91 1\n92 5\n93 1\n72 3\n10 -30.0\n20 88.0\n11 75.0\n21 -0.9\n40 0.25\n50 0\n51 360\n73 1\n97 0\n75 0\n76 1\n98 0",
    );
    let (prj, r) = import(&text, false);
    let shapes = prj.pages[r.page].graphics().shapes();
    let ellipses: Vec<_> = shapes.iter().filter(|s| s.kind == ShapeKind::Ellipse).collect();
    assert_eq!(ellipses.len(), 1, "{shapes:?}");
    assert!(ellipses[0].fill);
}

/// The shapes of the page imported from a drawing with these entities.
fn page_shapes(entities: &str) -> Vec<Shape> {
    let (prj, r) = import(&dxf("", "", entities), false);
    prj.pages[r.page].graphics().shapes().to_vec()
}

const ROUNDED: &str = "10 0\n20 0\n42 0\n10 15\n20 0\n42 0.41421356\n10 20\n20 5\n42 0\n10 20\n20 14\n42 0\n10 0\n20 14\n42 0";

#[test]
fn a_rounded_outline_is_one_polygon_on_the_page_and_merges_with_its_hatch() {
    let outline = format!("0 LWPOLYLINE\n90 5\n70 1\n{ROUNDED}");
    let shapes = page_shapes(&outline);
    assert!(matches!(shapes.as_slice(), [s] if s.kind == ShapeKind::Polygon && !s.fill && s.pts.len() > 5), "{shapes:?}");
    let shapes = page_shapes(&format!("{outline}\n0 HATCH\n62 5\n2 SOLID\n70 1\n91 1\n92 2\n72 1\n73 1\n93 5\n{ROUNDED}\n97 0\n75 0\n76 1\n98 0"));
    assert!(matches!(shapes.as_slice(), [s] if s.kind == ShapeKind::Polygon && s.fill && s.color == Some([0, 0, 255])), "{shapes:?}");
}

#[test]
fn shapes_and_texts_of_a_page_keep_their_own_colour() {
    let text = dxf(
        "",
        "",
        "0 LINE\n62 1\n10 0\n20 0\n11 10\n21 0\n0 CIRCLE\n420 1122867\n10 5\n20 5\n40 3\n0 LINE\n10 0\n20 9\n11 10\n21 9\n\
         0 LINE\n62 255\n10 0\n20 12\n11 10\n21 12\n0 TEXT\n62 3\n10 0\n20 20\n40 3\n1 Green",
    );
    let (prj, r) = import(&text, false);
    let colours: Vec<_> = prj.pages[r.page].graphics().shapes().iter().map(|s| s.color).collect();
    // By layer and white (invisible on the page) take the colour of the layer.
    assert_eq!(colours, [Some([255, 0, 0]), Some([17, 34, 51]), None, None]);
    assert_eq!(prj.pages[r.page].texts[0].color, Some([0, 255, 0]));
}

#[test]
fn an_outline_drawn_over_a_hatch_stays_on_the_page() {
    let hatch = "0 HATCH\n62 5\n2 SOLID\n70 1\n91 1\n92 1\n93 1\n72 2\n10 5\n20 5\n40 3\n50 0\n51 360\n73 1\n97 0\n75 0\n76 1\n98 0";
    let shapes = page_shapes(&format!("{hatch}\n0 CIRCLE\n62 1\n10 5\n20 5\n40 3"));
    let looks: Vec<_> = shapes.iter().map(|s| (s.fill, s.color)).collect();
    assert_eq!(looks, [(true, Some([0, 0, 255])), (false, Some([255, 0, 0]))]);
}

#[test]
fn shapes_of_a_page_keep_their_own_line_width() {
    // 370 in 1/100 mm; by layer (-1) and none are the normal line. The scale of the page does not change it.
    let entities = "0 LINE\n370 50\n10 0\n20 0\n11 5000\n21 0\n0 LINE\n370 -1\n10 0\n20 9\n11 10\n21 9\n0 LINE\n10 0\n20 12\n11 10\n21 12";
    for fit in [false, true] {
        let (prj, r) = import(&dxf("", "", entities), fit);
        let widths: Vec<_> = prj.pages[r.page].graphics().shapes().iter().map(|s| s.width).collect();
        assert_eq!(widths, [0.5, 0.0, 0.0], "fit: {fit}");
    }
    // The hatch over an outline takes the width of the outline.
    let shapes = page_shapes(
        "0 CIRCLE\n370 70\n10 5\n20 5\n40 3\n\
         0 HATCH\n62 5\n2 SOLID\n70 1\n91 1\n92 1\n93 1\n72 2\n10 5\n20 5\n40 3\n50 0\n51 360\n73 1\n97 0\n75 0\n76 1\n98 0",
    );
    assert!(matches!(shapes.as_slice(), [s] if s.fill && s.width == 0.7), "{shapes:?}");
}

#[test]
fn a_drawing_is_placed_on_an_open_page_at_the_scale_chosen_with_its_layers() {
    let text = dxf("9 $INSUNITS\n70 5", "", "0 LINE\n8 PLAN\n10 0\n20 0\n11 100\n21 50\n0 CIRCLE\n8 0\n10 50\n20 25\n40 5\n0 TEXT\n8 PLAN\n10 0\n20 0\n40 0.5\n1 Pump");
    let mut prj = demo_project();
    let before = prj.clone();
    let d = DrawingClip::read(&prj, &text).unwrap();
    assert_eq!(prj, before, "reading changes nothing");
    // Centimetres, larger than any page and not scaled down.
    assert!(near(d.size, p(1000.0, 500.0)), "{:?}", d.size);
    let clip = d.into_clip(0.1, ("Mine", ""));
    let (pages, at) = (prj.pages.len(), p(40.0, 60.0));
    let ids = crate::ops::paste(&mut prj, 0, &clip, at);
    assert_eq!((prj.pages.len(), ids.len()), (pages, 3));
    let graphics = prj.pages[0].graphics();
    let shapes: Vec<_> = graphics.shapes().iter().filter(|s| ids.contains(&s.id)).collect();
    // The top left corner of the drawing lies at the click, give or take the grid.
    assert!(shapes[0].a.dist(at + p(0.0, 50.0)) <= crate::geom::GRID && near(shapes[0].b - shapes[0].a, p(100.0, -50.0)), "{:?}", shapes[0]);
    assert!((shapes[1].a.dist(shapes[1].b) - 5.0).abs() < 0.01);
    assert_eq!((shapes[0].layer.as_str(), shapes[1].layer.as_str()), ("PLAN", "Mine"));
    let t = prj.pages[0].texts.iter().find(|t| ids.contains(&t.id)).unwrap();
    assert_eq!((t.text.as_str(), t.layer.as_str()), ("Pump", "PLAN"));
    assert!((t.size - 0.5).abs() < 0.01);
    // A second one takes the layer that is there now.
    crate::ops::paste(&mut prj, 0, &clip, at);
    assert_eq!(prj.layers.iter().filter(|l| l.name == "PLAN").count(), 1);
    assert!(DrawingClip::read(&prj, "no drawing").is_err());
}

#[test]
fn a_drawing_becomes_a_macro_with_its_layers_measured_from_its_top_left_corner() {
    let text = dxf("9 $INSUNITS\n70 4", "", "0 LINE\n8 PLAN\n10 100\n20 100\n11 140\n21 120\n0 TEXT\n8 0\n10 100\n20 100\n40 3\n1 Pump");
    let read = || DrawingClip::read(&Project::default(), &text).unwrap();
    let m = read().into_macro(2.0, "Pump unit.v2.dwg").unwrap();
    assert_eq!((m.name.as_str(), m.data.reference.as_str(), m.kind), ("Pump unit.v2", "Pump unit.v2.dwg", crate::model::macros::MacroKind::Window));
    assert_eq!(m.clip.anchor, Some(p(0.0, 0.0)));
    assert!(near(m.clip.shapes[0].a, p(0.0, 40.0)) && near(m.clip.shapes[0].b, p(80.0, 0.0)), "{:?}", m.clip.shapes[0]);
    assert!((m.clip.texts[0].size - 6.0).abs() < 0.01);
    assert!(m.clip.layers.iter().any(|l| l.name == "PLAN"));
    // Numbers no file can hold are an error.
    let mut huge = read();
    huge.clip.shapes[0].a.x = f32::INFINITY;
    assert!(huge.into_macro(1.0, "a.dxf").is_err());
    let mut many = read();
    many.clip.shapes = vec![many.clip.shapes[0].clone(); MAX_OBJECTS + 1];
    assert!(many.into_macro(1.0, "a.dxf").unwrap_err().contains("50000"));
}

#[test]
fn a_small_text_of_a_drawing_that_is_enlarged_keeps_its_height_to_the_rest() {
    let text = dxf("9 $INSUNITS\n70 4", "", "0 LINE\n8 0\n10 0\n20 0\n11 10\n21 5\n0 TEXT\n8 0\n10 0\n20 0\n40 0.2\n1 Pump");
    let clip = DrawingClip::read(&Project::default(), &text).unwrap().into_clip(20.0, ("", ""));
    assert!((clip.texts[0].size - 4.0).abs() < 0.01, "{}", clip.texts[0].size);
    assert!(near(clip.shapes[0].b - clip.shapes[0].a, p(200.0, -100.0)), "{:?}", clip.shapes[0]);
}

/// The flat pattern of a copper bar is read back at 1:1 with its developed length, hole, slot and bend lines.
#[test]
fn the_flat_pattern_of_a_copper_bar_is_read_back() {
    use openecraft_core::manufacturing::bars::{BarHole, Bend, CopperBar, CopperBarExt};
    let bend = |angle: f32| Bend { angle, ..Default::default() };
    let bar = CopperBar {
        name: "L1".into(),
        width: 40.0,
        thickness: 5.0,
        segments: vec![100.0, 200.0, 100.0],
        bends: vec![bend(90.0), bend(-90.0)],
        holes: vec![BarHole { segment: 0, at: 20.0, diameter: 9.0, across: 10.0, ..Default::default() }, BarHole { segment: 1, at: 100.0, diameter: 11.0, slot: 30.0, ..Default::default() }],
        ..Default::default()
    };
    let source = Project::default();
    let flat = bar.flat(&source.layout.manufacturing.bar_rules);
    let (prj, r) = import(&openecraft_core::manufacturing::bar_dxf::dxf(&source, &bar).unwrap(), false);
    let shapes = prj.pages[r.page].graphics().shapes().to_vec();
    let on = |kind: ShapeKind, layer: &str| shapes.iter().filter(|s| s.kind == kind && s.layer.as_str() == layer).collect::<Vec<_>>();
    let (bends, holes, outline, slots) = (on(ShapeKind::Line, "BEND"), on(ShapeKind::Circle, "HOLE_D9.0"), on(ShapeKind::Polygon, "BAR"), on(ShapeKind::Polygon, "CUTOUT"));
    assert_eq!((bends.len(), holes.len(), outline.len(), slots.len()), (2, 1, 1, 1), "{shapes:?}");
    let length = |s: &Shape| s.pts.iter().map(|q| q.x).fold(f32::MIN, f32::max) - s.pts.iter().map(|q| q.x).fold(f32::MAX, f32::min);
    assert!((length(outline[0]) - flat.length).abs() < 0.01 && (length(slots[0]) - 30.0).abs() < 0.1);
    assert!(((bends[0].a.x - bends[1].a.x).abs() - (flat.bends[1].at - flat.bends[0].at)).abs() < 0.01);
    assert!((holes[0].a.dist(holes[0].b) - 4.5).abs() < 0.01);
}
