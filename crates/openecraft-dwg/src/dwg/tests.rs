use super::*;
use acadrust::objects::ObjectType;
use openecraft_core::panel::Face;
use openecraft_core::sample::demo_project;

fn pages_dwg(prj: &Project, pages: &[usize]) -> Result<Vec<u8>, String> {
    pages_dwg_with(prj, &openecraft_analysis::builtin_analysis(prj), pages, true)
}

fn k1_page(prj: &Project) -> usize {
    prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag == "-K1")).unwrap()
}

#[test]
fn pages_as_dwg() {
    let demo = demo_project();
    let dwg = pages_dwg(&demo, &[k1_page(&demo)]).unwrap();
    assert!(dwg.starts_with(b"AC1018"));
    assert!(is_dwg(&dwg));
    let dxf = to_dxf(&dwg).unwrap();
    assert!(dxf.contains("\nOEC_WIRES\n") && dxf.contains("\nOEC_FRAME\n"));
}

#[test]
fn exported_pages_come_back() {
    let demo = demo_project();
    let page = k1_page(&demo);
    let mut prj = Project::default();
    let from_dxf = dxf_import::import_page(&mut prj, &openecraft_core::dxf::pages_dxf_with(&demo, &openecraft_analysis::builtin_analysis(&demo), &[page], true), "x", 0, DxfOptions::default()).unwrap();
    let mut prj = Project::default();
    let r = import_page(&mut prj, &pages_dwg(&demo, &[page]).unwrap(), "Old drawing", 0, DxfOptions::default()).unwrap();
    assert_eq!((r.lines, r.texts), (from_dxf.lines, from_dxf.texts), "{r:?}");
    assert!((r.scale - from_dxf.scale).abs() < 1e-3);
    assert_eq!(prj.pages[r.page].description, "Old drawing");
    assert!(prj.pages[r.page].texts.iter().any(|t| t.text.contains("-K1")));
}

#[test]
fn nc_data_as_dwg() {
    let demo = demo_project();
    let dxf = to_dxf(&nc_dwg(&demo, 0, Face::Plate).unwrap()).unwrap();
    assert!(dxf.contains("\nPLATE\n") && dxf.contains("HOLE_D"));
}

#[test]
fn rounded_cutouts_keep_their_arcs_as_dwg() {
    use openecraft_core::panel::{ItemKind, PanelItem};
    use openecraft_core::parts::{Cutout, Part, PlacedCutout};
    let mut demo = demo_project();
    let mut part = Part { number: "T.SLOT".into(), ..Default::default() };
    part.mounting_data.door_cutouts = vec![PlacedCutout { radius: 20.0, ..PlacedCutout::centered(Cutout::Rect { w: 92.0, h: 40.0 }) }];
    demo.parts.push(part);
    demo.layout.enclosures[0].items.push(PanelItem { id: 9000, kind: ItemKind::Device, tag: "-P900".into(), part: "T.SLOT".into(), face: Face::Door, x: 100.0, y: 400.0, w: 92.0, h: 40.0, ..Default::default() });
    let dxf = to_dxf(&nc_dwg(&demo, 0, Face::Door).unwrap()).unwrap();
    assert_eq!(dxf.lines().collect::<Vec<_>>().windows(2).filter(|l| l[0].trim() == "42" && l[1].trim().starts_with("-0.414")).count(), 4);
}

#[test]
fn drawings_are_told_apart_by_content() {
    let demo = demo_project();
    let page = k1_page(&demo);
    let mut prj = Project::default();
    let a = import_drawing(&mut prj, &pages_dwg(&demo, &[page]).unwrap(), "a", 0, DxfOptions::default()).unwrap();
    let b = import_drawing(&mut prj, openecraft_core::dxf::pages_dxf_with(&demo, &openecraft_analysis::builtin_analysis(&demo), &[page], true).as_bytes(), "b", 0, DxfOptions::default()).unwrap();
    assert_eq!(a.lines, b.lines);
    assert_eq!(prj.pages.len(), 3);
}

#[test]
fn files_that_are_no_dwg_are_refused() {
    assert!(!is_dwg(b"0\nSECTION\n"));
    assert!(!is_dwg(b"AC1"));
    assert!(to_dxf(b"hello").unwrap_err().contains("DWG"));
    assert!(to_dxf(b"AC1018 broken").is_err());
    let mut prj = Project::default();
    assert!(import_page(&mut prj, b"AC1015\0\0\0\0\0", "x", 0, DxfOptions::default()).is_err());
    assert_eq!(prj.pages.len(), 1);
}

/// The file header of a drawing of AutoCAD 2004 at `at`, decrypted.
fn file_header(dwg: &[u8], at: usize) -> Vec<u8> {
    dwg[at..at + FILE_HEADER].iter().zip(magic_sequence()).map(|(b, m)| b ^ m).collect()
}

#[test]
fn the_second_file_header_follows_an_empty_page_header() {
    // #1421: nanoCAD repaired the drawings, the empty page header in front of the copy was missing.
    let demo = demo_project();
    let dwg = pages_dwg(&demo, &[k1_page(&demo)]).unwrap();
    let at = dwg.len() - FILE_HEADER;
    assert_eq!(dwg[at - EMPTY_PAGE.len()..at], EMPTY_PAGE);
    assert_eq!(dwg[at..], dwg[0x80..0x80 + FILE_HEADER]);
    let mut header = file_header(&dwg, 0x80);
    assert!(header.starts_with(b"AcFssFcAJMB\0"));
    assert_eq!(header[0x34..0x3C], (at as u64).to_le_bytes());
    let crc = header[0x68..].to_vec();
    header[0x68..].fill(0);
    assert_eq!(crc, crc32(&header).to_le_bytes());
    assert_eq!(with_second_header(dwg.clone()), dwg);
    assert!(to_dxf(&dwg).unwrap().contains("\nOEC_WIRES\n"));
    for dwg in [nc_dwg(&demo, 0, Face::Plate).unwrap(), sheets_dwg(&demo, &openecraft_analysis::builtin_analysis(&demo), &[k1_page(&demo)], true).unwrap()] {
        assert_eq!(dwg[dwg.len() - FILE_HEADER - EMPTY_PAGE.len()..dwg.len() - FILE_HEADER], EMPTY_PAGE);
    }
    // Other bytes are left as they are.
    assert_eq!(with_second_header(b"AC1015 drawing".to_vec()), b"AC1015 drawing");
}

/// A DWG drawing with one text, its texts written in the code page `code_page`.
fn dwg_with_text(text: &str, code_page: &str) -> Vec<u8> {
    let dxf = format!("0\nSECTION\n2\nENTITIES\n0\nTEXT\n8\n0\n10\n10\n20\n10\n40\n2.5\n1\n{text}\n0\nENDSEC\n0\nEOF\n");
    let mut doc = DxfReader::from_reader(Cursor::new(dxf.into_bytes())).unwrap().read().unwrap();
    doc.version = VERSION;
    doc.header.code_page = code_page.into();
    DwgWriter::write_to_vec(&doc).unwrap()
}

#[test]
fn texts_of_a_dwg_keep_their_characters() {
    // In the code page, and beyond it (written as \U+03A9).
    let dwg = dwg_with_text(r"Ferrule 0.75 mm\U+00B2, 10 \U+03A9", "ANSI_1252");
    let mut prj = Project::default();
    let r = import_page(&mut prj, &dwg, "x", 0, DxfOptions::default()).unwrap();
    assert!(prj.pages[r.page].texts.iter().any(|t| t.text == "Ferrule 0.75 mm², 10 Ω"), "{:?}", prj.pages[r.page].texts);
    // A drawing of another code page.
    let dwg = dwg_with_text(r"\U+041A\U+043B\U+0435\U+043C\U+043C\U+0430", "ANSI_1251");
    let dxf = to_dxf(&dwg).unwrap();
    assert!(dxf.contains("\nКлемма\n") && !dxf.contains('\u{FFFD}'), "{dxf}");
    // As a DXF file the texts stay in the code page the file declares.
    let file = dxf_bytes(&dwg).unwrap();
    assert!(std::str::from_utf8(&file).is_err());
    assert!(file.windows(9).any(|w| w == b"ANSI_1251") && file.windows(6).any(|w| w == b"\xCA\xEB\xE5\xEC\xEC\xE0"));
    assert!(dxf_text(&file).contains("\nКлемма"));
}

/// A DXF file of the version `version` in the code page `code_page`, with one text.
fn legacy_dxf(version: &str, code_page: &str, text: &[u8]) -> Vec<u8> {
    let mut dxf = format!("0\r\nSECTION\r\n2\r\nHEADER\r\n9\r\n$ACADVER\r\n1\r\n{version}\r\n9\r\n$DWGCODEPAGE\r\n3\r\n{code_page}\r\n0\r\nENDSEC\r\n").into_bytes();
    dxf.extend_from_slice(b"0\r\nSECTION\r\n2\r\nENTITIES\r\n0\r\nTEXT\r\n8\r\n0\r\n10\r\n10\r\n20\r\n10\r\n40\r\n2.5\r\n1\r\n");
    dxf.extend_from_slice(text);
    dxf.extend_from_slice(b"\r\n0\r\nENDSEC\r\n0\r\nEOF\r\n");
    dxf
}

#[test]
fn texts_of_a_dxf_of_a_code_page_keep_their_characters() {
    let mut prj = Project::default();
    let r = import_drawing(&mut prj, &legacy_dxf("AC1018", "ANSI_1252", b"Ferrule 0.75 mm\xB2"), "x", 0, DxfOptions::default()).unwrap();
    assert!(prj.pages[r.page].texts.iter().any(|t| t.text == "Ferrule 0.75 mm²"), "{:?}", prj.pages[r.page].texts);
    assert!(dxf_text(&legacy_dxf("AC1018", "ANSI_1251", b"\xCA\xEB\xE5\xEC\xEC\xE0")).contains("\nКлемма\r\n"));
    // UTF-8 files stay UTF-8 whatever their header says, and so do files of AutoCAD 2007 on.
    assert!(dxf_text(&legacy_dxf("AC1018", "ANSI_1252", "mm²".as_bytes())).contains("\nmm²\r\n"));
    assert!(dxf_text(&legacy_dxf("AC1021", "ANSI_1252", b"mm\xB2")).contains("\nmm\u{FFFD}\r\n"));
}

/// The layouts of a drawing besides model space with the number of their entities.
fn layouts(doc: &CadDocument) -> Vec<(String, usize, f64, f64)> {
    let mut out: Vec<(i16, String, usize, f64, f64)> = doc
        .objects
        .values()
        .filter_map(|o| match o {
            ObjectType::Layout(l) if l.name != "Model" => {
                let n = doc.block_records.iter().find(|b| b.handle == l.block_record).map_or(0, |b| b.entity_handles.len());
                Some((l.tab_order, l.name.clone(), n, l.paper_width, l.paper_height))
            }
            _ => None,
        })
        .collect();
    out.sort_by_key(|l| l.0);
    out.into_iter().map(|(_, name, n, w, h)| (name, n, w, h)).collect()
}

#[test]
fn pages_as_sheets() {
    let demo = demo_project();
    let an = openecraft_analysis::builtin_analysis(&demo);
    let pages = [0, k1_page(&demo)];
    let doc = sheets(&demo, &an, &pages, true).unwrap();
    // A layout per page with its paper and the entities of the page; model space empty.
    let names: Vec<String> = pages.iter().map(|i| layout_name(&openecraft_core::structure::page_full_name(&demo.pages[*i]), &[])).collect();
    let got = layouts(&doc);
    assert_eq!(got.iter().map(|l| l.0.clone()).collect::<Vec<_>>(), names);
    let page = |i: usize| DxfReader::from_reader(Cursor::new(openecraft_core::dxf::pages_dxf_with(&demo, &an, &[i], true).into_bytes())).unwrap().read().unwrap().model_space_entities().count();
    for (l, i) in got.iter().zip(pages) {
        let (w, h) = openecraft_core::frame::of_page(&demo, i).size();
        assert_eq!((l.2, l.3), (f64::from(w), f64::from(h)));
        assert!(l.1 >= page(i) && page(i) > 20, "{l:?}");
    }
    assert_eq!(doc.model_space_entities().count(), 0);
    assert!(doc.layers.contains("OEC_WIRES") && doc.layers.contains("OEC_FRAME"));
    // Written as DXF and DWG of AutoCAD 2004, the layouts come back.
    let dxf = sheets_dxf(&demo, &an, &pages, true, Default::default()).unwrap();
    assert!(dxf.contains("AC1018") && dxf.contains("AcDbLayout"));
    let back = DxfReader::from_reader(Cursor::new(dxf.into_bytes())).unwrap().read().unwrap();
    assert_eq!(layouts(&back).iter().map(|l| (l.0.clone(), l.1)).collect::<Vec<_>>(), got.iter().map(|l| (l.0.clone(), l.1)).collect::<Vec<_>>());
    // Millimetres, metric, opened on the first layout.
    assert_eq!((back.header.insertion_units, back.header.measurement, back.header.show_model_space), (4, 1, false));
    let dwg = sheets_dwg(&demo, &an, &pages, true).unwrap();
    assert!(dwg.starts_with(b"AC1018"));
    let back = DwgReader::from_stream(Cursor::new(dwg)).read().unwrap();
    assert_eq!(layouts(&back).iter().map(|l| l.0.clone()).collect::<Vec<_>>(), names);
    assert_eq!((back.header.insertion_units, back.header.measurement, back.header.show_model_space), (4, 1, false));
}

#[test]
fn layout_names_are_valid_and_unique() {
    assert_eq!(layout_name("=A1+CAB1/3", &[]), "_A1+CAB1_3");
    assert_eq!(layout_name("Model", &[]), "Model (2)");
    assert_eq!(layout_name("1", &["1".to_string()]), "1 (2)");
    assert_eq!(layout_name(" ", &[]), "Page");
}

#[test]
fn sheets_keep_characters_beyond_ascii() {
    let demo = demo_project();
    let an = openecraft_analysis::builtin_analysis(&demo);
    let page = (0..demo.pages.len()).find(|&i| openecraft_core::dxf::pages_dxf_with(&demo, &an, &[i], true).contains(r"mm\U+00B2")).expect("a page with mm²");
    // In the DXF as \U+XXXX, which means the same in any code page.
    let dxf = sheets_dxf(&demo, &an, &[page], true, Default::default()).unwrap();
    assert!(dxf.is_ascii() && dxf.contains(r"mm\U+00B2") && !dxf.contains("U+FFFD"));
    // In the DWG in its code page: read back, the characters are there.
    assert!(to_dxf(&sheets_dwg(&demo, &an, &[page], true).unwrap()).unwrap().contains("mm²"));
}

/// The block references of a drawing with their attributes (tag, value), sorted.
fn references(doc: &CadDocument) -> Vec<(String, Vec<(String, String)>)> {
    let mut out: Vec<_> = doc
        .entities()
        .filter_map(|e| match e {
            EntityType::Insert(i) => Some((i.block_name.clone(), i.attributes.iter().map(|a| (a.tag.clone(), a.value.clone())).collect())),
            _ => None,
        })
        .collect();
    out.sort();
    out
}

#[test]
fn sheets_keep_symbols_as_blocks() {
    let demo = demo_project();
    let an = openecraft_analysis::builtin_analysis(&demo);
    let page = k1_page(&demo);
    let doc = sheets(&demo, &an, &[page], true).unwrap();
    let refs = references(&doc);
    assert_eq!(refs.len(), demo.pages[page].symbols.iter().filter(|s| demo.symbol(&s.sym).is_some()).count());
    let k1 = refs.iter().find(|r| r.1.contains(&(openecraft_core::dxf::TAG_ATTRIBUTE.into(), "-K1".into()))).expect("-K1");
    assert!(k1.1.iter().any(|(tag, value)| tag == "TAG" && value.ends_with("K1")), "{k1:?}");
    // The blocks are defined with the attributes, and the references are in the layout.
    let definition = doc.entities_in_block(&k1.0).filter(|e| matches!(e, EntityType::AttributeDefinition(_))).count();
    assert_eq!(definition, k1.1.len());
    assert!(doc.block_records.get(&k1.0).is_some_and(|b| b.flags.has_attributes));
    assert_eq!(doc.model_space_entities().count(), 0);
    // Written as DXF and as DWG, they come back.
    let dxf = sheets_dxf(&demo, &an, &[page], true, Default::default()).unwrap();
    assert_eq!(references(&DxfReader::from_reader(Cursor::new(dxf.into_bytes())).unwrap().read().unwrap()), refs);
    let dwg = sheets_dwg(&demo, &an, &[page], true).unwrap();
    assert_eq!(references(&DwgReader::from_stream(Cursor::new(dwg)).read().unwrap()), refs);
    // Side by side in model space too.
    let side_by_side = pages_dwg_with(&demo, &an, &[page], true).unwrap();
    assert_eq!(references(&DwgReader::from_stream(Cursor::new(side_by_side)).read().unwrap()), refs);
    // Exploded, there are none.
    assert!(references(&sheets(&demo, &an, &[page], false).unwrap()).is_empty());
}

#[test]
fn pages_as_a_drawing_of_autocad_2004() {
    let demo = demo_project();
    let an = openecraft_analysis::builtin_analysis(&demo);
    let pages = [0, k1_page(&demo)];
    let dxf = pages_dxf_2004(&demo, &an, &pages, true, Default::default()).unwrap();
    assert!(dxf.is_ascii());
    let back = DxfReader::from_reader(Cursor::new(dxf.into_bytes())).unwrap().read().unwrap();
    assert_eq!(back.version, DxfVersion::AC1018);
    // Millimetres, metric; the pages side by side in model space as the R12 drawing has them.
    assert_eq!((back.header.insertion_units, back.header.measurement), (4, 1));
    let r12 = DxfReader::from_reader(Cursor::new(openecraft_core::dxf::pages_dxf_with(&demo, &an, &pages, true).into_bytes())).unwrap().read().unwrap();
    assert_eq!(back.model_space_entities().count(), r12.model_space_entities().count());
    // #1023: the layer of the hidden attributes is off, texts start on their baseline. A text
    // aligned left on its baseline has no alignment point in a DWG (it reads back as 0, 0).
    let off = |doc: &CadDocument| doc.layers.iter().filter(|l| l.is_off()).map(|l| l.name.clone()).collect::<Vec<_>>();
    assert_eq!(off(&back), [openecraft_core::dxf::HIDDEN_LAYER]);
    let shifted = |doc: &CadDocument| doc.entities().filter(|e| match e {
        EntityType::Insert(i) => i.attributes.iter().any(|a| a.horizontal_alignment != acadrust::entities::HorizontalAlignment::Left && a.insertion_point.distance(&a.alignment_point) > 0.5),
        EntityType::Text(t) => t.alignment_point.is_some_and(|p| t.insertion_point.distance(&p) > 0.5),
        _ => false,
    }).count();
    assert!(shifted(&r12) > 20);
    assert_eq!(shifted(&back), shifted(&r12));
    // OpenECraft's layers, line types and text style, used by every text.
    assert!(back.layers.contains("OEC_WIRES") && back.line_types.contains("DASHED"));
    assert!(back.text_styles.get(openecraft_core::dxf::TEXT_STYLE).is_some_and(|s| s.font_file == "arial.ttf"));
    let texts: Vec<&str> = back.entities().filter_map(|e| match e {
        EntityType::Text(t) => Some(t.style.as_str()),
        _ => None,
    }).collect();
    assert!(texts.len() > 20 && texts.iter().all(|s| *s == openecraft_core::dxf::TEXT_STYLE), "{texts:?}");
    // The DWG is the same drawing.
    let dwg = DwgReader::from_stream(Cursor::new(pages_dwg_with(&demo, &an, &pages, true).unwrap())).read().unwrap();
    assert_eq!(dwg.model_space_entities().count(), back.model_space_entities().count());
    assert_eq!((off(&dwg), shifted(&dwg)), (off(&back), shifted(&back)));
    assert_eq!(off(&sheets(&demo, &an, &pages, true).unwrap()), off(&back));
    assert!(dwg.text_styles.get(openecraft_core::dxf::TEXT_STYLE).is_some());
    // Sheets have the text style too.
    assert!(sheets(&demo, &an, &pages, true).unwrap().text_styles.get(openecraft_core::dxf::TEXT_STYLE).is_some());
}

#[test]
fn junction_dots_stay_filled_in_a_dwg() {
    use openecraft_core::model::Wire;
    use openecraft_core::geom::{p, P};
    let mut prj = Project::default();
    for (id, b) in [(1, p(60.0, 60.0)), (2, p(140.0, 60.0)), (3, p(100.0, 86.0))] {
        prj.pages[0].wires.push(Wire { id, a: p(100.0, 60.0), b, ..Default::default() });
    }
    let dxf = to_dxf(&pages_dwg(&prj, &[0]).unwrap()).unwrap();
    // The dot as a polyline with a width, read back as the circle it fills, beside its outline.
    use openecraft_core::dxf_geometry::{geometry, num, parse, Geo};
    let ents = parse(&dxf).unwrap().entities;
    let width = |i: usize| match ents[i][0].1.as_str() {
        "LWPOLYLINE" => num(&ents[i], 43, 0.0).max(num(&ents[i], 40, 0.0)),
        "POLYLINE" => num(&ents[i], 40, 0.0).max(ents.get(i + 1).map_or(0.0, |v| num(v, 40, 0.0))),
        _ => 0.0,
    };
    assert!((0..ents.len()).any(|i| width(i) > 0.1), "a polyline with a width");
    let circles: Vec<(P, f32)> = geometry(&dxf).unwrap().0.into_iter().filter_map(|g| if let Geo::Circle(c, r, _) = g.1 { Some((c, r)) } else { None }).collect();
    assert_eq!(circles.len(), 2, "{circles:?}");
    assert!(circles[0].0.same(circles[1].0) && (circles[0].1 - circles[1].1).abs() < 1e-3, "{circles:?}");
}

/// A drawing with a block whose reference has the device tag -M1.
const TAGGED: &str = "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n8\n0\n2\nMOTOR\n70\n2\n10\n0\n20\n0\n3\nMOTOR\n0\nCIRCLE\n8\n0\n10\n0\n20\n0\n40\n5\n0\nENDBLK\n8\n0\n0\nENDSEC\n\
0\nSECTION\n2\nENTITIES\n0\nINSERT\n8\n0\n66\n1\n2\nMOTOR\n10\n50\n20\n50\n0\nATTRIB\n8\n0\n10\n60\n20\n50\n40\n2.5\n1\n-M1\n2\nTAG\n70\n0\n0\nSEQEND\n8\n0\n0\nENDSEC\n0\nEOF\n";

#[test]
fn a_dwg_is_proposed_like_its_dxf() {
    let dwg = from_dxf(TAGGED).unwrap();
    assert!(is_dwg(&dwg) && dxf_import::tagged_blocks(&drawing_dxf(&dwg).unwrap()));
    let opts = || DxfOptions { symbols: Some(Default::default()), ..Default::default() };
    let mut prj = Project::default();
    let p = propose_drawing(&prj, &dwg, "Old drawing", 0, opts()).unwrap();
    assert_eq!(prj, Project::default());
    let keys: Vec<&str> = p.rows.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(keys, ["2", "MOTOR", "-M1"]);
    assert_eq!(p, propose_drawing(&prj, TAGGED.as_bytes(), "Old drawing", 0, opts()).unwrap());
    let r = import_drawing(&mut prj, &dwg, "Old drawing", 0, opts()).unwrap();
    assert_eq!((prj.pages[r.page].name.as_str(), prj.symbols[0].name.as_str(), prj.pages[r.page].symbols[0].tag.as_str()), ("2", "MOTOR", "-M1"));
    assert!(propose_drawing(&prj, b"AC1018 damaged", "x", 0, opts()).unwrap_err().contains("DWG"));
}

/// A file with the header of a PNG picture.
fn png(w: u32, h: u32, len: usize) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    bytes.extend(w.to_be_bytes().into_iter().chain(h.to_be_bytes()));
    bytes.resize(len, 7);
    bytes
}

/// A symbol with every kind of graphic, a long picture and settings with characters beyond ASCII.
fn full_symbol() -> UserSymbol {
    use openecraft_core::geom::p;
    use openecraft_core::model::symlib::UserPin;
    use openecraft_core::symbols::{Anchor, BlockAlign, BlockRow, FieldKind, PictureSource, Prim, PropertyBlock};
    let rect = |x: f32, fill, color, width| Prim::Poly { pts: vec![p(x, 0.0), p(x + 9.0, 0.0), p(x + 9.0, 6.0), p(x, 6.0)], closed: true, fill, color, width, dashed: Default::default(), paint: Default::default() };
    let five = vec![p(0.0, 20.0), p(6.0, 20.0), p(8.0, 24.0), p(4.0, 28.0), p(0.0, 26.0)];
    let text = |y, text: &str, anchor, angle| Prim::Text { pos: p(30.0, y), text: text.into(), size: 3.0, anchor, angle, color: Some([200, 30, 90]), width_factor: 1.0 };
    UserSymbol {
        key: "full".into(),
        name: "Şalter ğü € 电".into(),
        letter: "Q".into(),
        prims: vec![
            rect(0.0, false, Some([12, 34, 56]), 0.7),
            rect(10.0, true, Some([0, 160, 0]), 0.0),
            rect(20.0, false, None, 0.0),
            Prim::Poly { pts: five, closed: true, fill: true, color: Some([1, 2, 3]), width: 0.0, dashed: Default::default(), paint: Default::default() },
            Prim::Poly { pts: vec![p(0.0, 40.0), p(5.0, 45.0), p(10.0, 40.0)], closed: false, fill: false, color: Some([255, 0, 0]), width: 0.35, dashed: Default::default(), paint: Default::default() },
            Prim::Line { a: p(0.0, 10.0), b: p(30.0, 10.0), dashed: true.into(), color: Some([255, 0, 0]), width: 0.5 },
            Prim::Line { a: p(0.0, 12.0), b: p(30.0, 12.0), dashed: Default::default(), color: None, width: 0.0 },
            Prim::Circle { c: p(20.0, 25.0), r: 4.0, fill: true, color: Some([9, 99, 199]), width: 0.0, dashed: Default::default(), paint: Default::default() },
            Prim::Circle { c: p(40.0, 25.0), r: 4.0, fill: false, color: Some([255, 128, 0]), width: 0.0, dashed: Default::default(), paint: Default::default() },
            text(30.0, " Şönt <x> 5 % ", Anchor::Center, Some(30.0)),
            text(34.0, "right", Anchor::Right, None),
            Prim::Field { kind: FieldKind::Label, pos: p(30.0, 38.0), size: 3.0, anchor: Anchor::Left, angle: Some(90.0) },
            Prim::PropertyBlock(PropertyBlock {
                rows: vec![BlockRow::Property("DESIGNATION".into())],
                pos: p(0.0, 50.0), step: p(0.0, 0.0), size: 2.5, anchor: Anchor::Left, angle: 0.0, align: BlockAlign::Start, color: Some([0, 0, 255]),
            }),
            Prim::Image { corners: [p(50.0, 0.0), p(70.0, 0.0), p(70.0, 10.0), p(50.0, 10.0)], name: "ölçü.png".into(), data: openecraft_core::document::Document::new("", &png(30, 15, 15_000)).data },
            Prim::PartPicture { corners: [p(50.0, 20.0), p(70.0, 20.0), p(70.0, 30.0), p(50.0, 30.0)], source: PictureSource::Part(1), name: String::new(), data: Default::default() },
        ],
        pins: vec![UserPin { pos: p(0.0, -5.0), label: "1".into(), ..Default::default() }, UserPin { pos: p(10.0, -5.0), label: "ü".into(), ..Default::default() }],
        ..Default::default()
    }
}

#[test]
fn a_symbol_as_dxf_2004_reads_back_like_the_dxf_it_is_made_from() {
    let read = |dxf: &str| {
        let parts = openecraft_core::dxf_geometry::symbol_parts(dxf).expect("a DXF drawing");
        assert_eq!(parts.skipped, 0);
        let mut u = UserSymbol::default();
        parts.apply_to(&mut u);
        u
    };
    let u = full_symbol();
    let dxf = symbol_dxf_2004(&u, &openecraft_core::dxf::symbol_pictures(&u, "Şalter 1", |_, _| false), true, Default::default()).unwrap();
    assert_eq!(header(dxf.as_bytes()).0, VERSION);
    assert!(dxf.is_ascii());
    // The picture is an object of its own, linked with its definition.
    let doc = DxfReader::from_reader(Cursor::new(dxf.clone().into_bytes())).and_then(|r| r.read()).unwrap();
    let image = doc.entities().find_map(|e| if let EntityType::RasterImage(i) = e { Some(i) } else { None }).expect("an IMAGE");
    let Some(ObjectType::ImageDefinition(def)) = image.definition_handle.and_then(|h| doc.objects.get(&h)) else { panic!("no definition") };
    assert_eq!((def.file_name.as_str(), def.size_in_pixels), ("Şalter 1_1.png", (30, 15)));
    assert!(matches!(doc.objects.get(&def.owner), Some(ObjectType::Dictionary(d)) if d.entries.len() == 1), "in the dictionary of the pictures");
    assert!(image.definition_reactor_handle.is_some_and(|h| matches!(doc.objects.get(&h), Some(ObjectType::ImageDefinitionReactor(_)))));
    let (direct, back) = (read(&openecraft_core::dxf::symbol_dxf(&u)), read(&dxf));
    assert_eq!(direct.prims.len(), u.prims.len());
    for (a, b) in direct.prims.iter().zip(&back.prims) {
        let show = |q| format!("{q:?}").chars().take(300).collect::<String>();
        assert!(a == b, "\n{}\n{}", show(a), show(b));
    }
    assert!(serde_json::to_string(&direct).unwrap() == serde_json::to_string(&back).unwrap(), "the settings or connection points differ");
}

#[test]
fn texts_of_every_language_come_back_from_a_symbol_as_dxf_2004() {
    use openecraft_core::geom::p;
    use openecraft_core::model::symlib::UserPin;
    use openecraft_core::symbols::{Anchor, Prim};
    // The languages of the app, then scripts and signs a user can type: Greek, Arabic, Hebrew, Hindi, Thai, units, a
    // character beyond the 16 bit range.
    let words = [
        "Motor switch", "Schütz Größe", "Départ câblé œuvre", "Señal año", "Proteção ligação", "Unità così", "Coëfficiënt",
        "Wyłącznik źródło", "Příkon žluťoučký", "Двигатель ёж", "Живлення їжак ґ", "Şalter ığdır İ", "Överström åtgärd", "Strømforsyning æ",
        "Sähkö käyttö", "Működtető tűrés", "Întrerupător țară", "电动机 保护", "モーター 漏電", "전동기 차단기",
        "Κινητήρας", "\u{645}\u{62d}\u{631}\u{643}", "\u{5de}\u{5e0}\u{5d5}\u{5e2}", "\u{92e}\u{94b}\u{91f}\u{930}", "\u{e21}\u{e2d}", "10 µF ±5 % Ω °C €", "\u{26a1}\u{1f50c}",
    ];
    for word in words {
        let text = Prim::Text { pos: p(0.0, 0.0), text: word.into(), size: 3.0, anchor: Anchor::Left, angle: None, color: None, width_factor: 1.0 };
        let pin = UserPin { pos: p(0.0, 5.0), label: word.into(), ..Default::default() };
        let u = UserSymbol { key: "word".into(), name: word.into(), prims: vec![text], pins: vec![pin], ..Default::default() };
        let dxf = symbol_dxf_2004(&u, &openecraft_core::dxf::symbol_pictures(&u, "Şalter 1", |_, _| false), true, Default::default()).unwrap();
        assert!(dxf.is_ascii(), "{word}");
        let mut back = UserSymbol::default();
        openecraft_core::dxf_geometry::symbol_parts(&dxf).expect("a DXF drawing").apply_to(&mut back);
        let shown = back.prims.iter().find_map(|q| if let Prim::Text { text, .. } = q { Some(text.as_str()) } else { None });
        assert_eq!((back.name.as_str(), shown, back.pins[0].label.as_str()), (word, Some(word), word));
    }
}

#[test]
fn a_text_keeps_its_width_factor_through_a_dwg() {
    use openecraft_core::model::TextItem;
    let mut prj = Project::default();
    for (id, factor) in [(1, 0.8), (2, 1.0)] {
        prj.pages[0].texts.push(TextItem { id, pos: openecraft_core::geom::p(60.0, 40.0 * id as f32), text: format!("Text {id}"), size: 3.0, width_factor: factor, ..Default::default() });
    }
    let dwg = pages_dwg(&prj, &[0]).unwrap();
    let mut back = Project::default();
    let r = import_drawing(&mut back, &dwg, "Back", 0, DxfOptions::default()).unwrap();
    let factor = |text: &str| back.pages[r.page].texts.iter().find(|t| t.text == text).map(|t| t.width_factor);
    assert_eq!((factor("Text 1"), factor("Text 2")), (Some(0.8), Some(1.0)));
}

/// A title block with every kind of element and setting.
fn every_form_item() -> Vec<FormItem> {
    use openecraft_core::forms::picture;
    use openecraft_core::geom::p;
    use openecraft_core::model::forms::Show;
    use openecraft_core::symbols::Anchor;
    let when = Show { filled: "{rev.2.name}".into(), ..Default::default() };
    let text = |x: f32, y: f32, text: &str, size: f32| FormItem::text(p(x, y), text, size, Anchor::Left);
    let mut styled = text(100.0, 6.0, "{page.description} ş", 3.0);
    if let FormItem::Text { max_width, width_factor, bold, italic, angle, color, show, .. } = &mut styled {
        (*max_width, *width_factor, *bold, *italic, *angle, *color, *show) = (40.0, 0.8, true, true, 90.0, Some([0, 80, 200]), when.clone());
    }
    vec![
        FormItem::Line { a: p(0.0, 0.0), b: p(400.0, 0.0), width: 0.5, color: None, dashed: false, show: Show::default() },
        FormItem::Line { a: p(50.0, 0.0), b: p(50.0, 32.0), width: 0.25, color: Some([200, 30, 30]), dashed: true, show: when },
        FormItem::Rect { a: p(0.0, 0.0), b: p(400.0, 32.0), width: 0.35, fill: false, color: None, dashed: false, show: Show::default() },
        FormItem::Rect { a: p(60.0, 4.0), b: p(80.0, 12.0), width: 0.5, fill: true, color: Some([0, 160, 60]), dashed: false, show: Show::default() },
        FormItem::label(p(2.0, 3.0), "Customer", 1.8, 0.0),
        styled,
        text(2.0, 12.0, "{prop:project.customer}\nSecond line", 2.5),
        text(2.0, 24.0, "{{escaped}} a < b > c", 2.5),
        FormItem::image(p(200.0, 2.0), p(230.0, 22.0), picture("logo.png", &png(32, 16, 0))),
        FormItem::image(p(240.0, 2.0), p(270.0, 22.0), None),
        FormItem::Qr { a: p(300.0, 2.0), size: 20.0, text: "{project}".into(), show: Show::default() },
        FormItem::Area {
            pts: vec![p(330.0, 2.0), p(360.0, 2.0), p(350.0, 20.0), p(345.0, 12.0), p(332.0, 20.0)],
            holes: vec![vec![p(336.0, 5.0), p(340.0, 5.0), p(338.0, 9.0)], vec![p(346.0, 5.0), p(350.0, 5.0), p(350.0, 9.0), p(346.0, 9.0)]],
            color: Some([237, 32, 36]),
            show: Show::default(),
        },
    ]
}

/// The elements read back from the drawing of `items`: DXF, DXF of 2004 and DWG.
fn read_back(items: &[FormItem], change: impl Fn(String) -> String) -> [Vec<FormItem>; 3] {
    use openecraft_core::dxf::{title_block_dxf, title_block_pictures};
    let files = title_block_pictures(items, "logo", |_, _| false);
    // The guides are not read back.
    let prj = openecraft_core::sample::demo_project();
    let schematic = prj.pages.iter().position(|p| p.kind == openecraft_core::model::PageKind::Schematic).unwrap();
    let page = Some(Guides { prj: &prj, page: schematic, frame: true, grid: true });
    let drawings = [title_block_dxf(items, &files, page), title_block_dxf_2004(items, &files, page, Default::default()).unwrap(), to_dxf(&title_block_dwg(items, &files, page).unwrap()).unwrap()];
    drawings.map(|dxf| openecraft_dxf::dxf_import::title_block::read(&change(dxf), None, &Default::default(), None, 1.0).unwrap().items)
}

#[test]
fn a_title_block_comes_back_from_dxf_and_dwg_as_it_was() {
    let builtin = openecraft_core::forms::builtin().into_iter().map(|f| f.items).filter(|items| !items.is_empty());
    for items in builtin.chain([every_form_item()]) {
        for (kind, back) in ["DXF", "DXF 2004", "DWG"].into_iter().zip(read_back(&items, |dxf| dxf)) {
            assert_eq!(back.len(), items.len(), "{kind}");
            for (back, item) in back.iter().zip(&items) {
                assert_eq!(back, item, "{kind}");
            }
        }
    }
}

#[test]
fn a_change_of_the_drawing_of_a_title_block_is_taken_over() {
    let items = vec![every_form_item().remove(4), every_form_item().remove(5)];
    let renamed = read_back(&items, |dxf| dxf.replace("\nCustomer\n", "\nClient\n"));
    for back in renamed {
        assert_eq!(back.len(), 2);
        assert!(back.contains(&items[1]), "the other text keeps its settings");
        assert!(back.iter().any(|i| matches!(i, FormItem::Text { text, .. } if text == "Client")), "{back:?}");
    }
}

#[test]
fn the_guides_of_a_title_block_are_on_a_locked_layer_that_is_not_plotted() {
    let prj = openecraft_core::sample::demo_project();
    let page = prj.pages.iter().position(|p| p.kind == openecraft_core::model::PageKind::Schematic).unwrap();
    let doc = title_block_2004(&every_form_item(), &[], Some(Guides { prj: &prj, page, frame: true, grid: true })).unwrap();
    for name in [openecraft_core::dxf::HELP_LAYER, openecraft_core::dxf::GRID_LAYER] {
        let layer = doc.layers.iter().find(|l| l.name == name).unwrap();
        assert!(layer.flags.locked && !layer.is_plottable);
    }
    for dxf in [ascii_dxf(&doc).unwrap(), to_dxf(&written_dwg(&doc).unwrap()).unwrap()] {
        let lines: Vec<&str> = dxf.lines().map(str::trim).collect();
        let on_help = |kind: &str| lines.split(|l| *l == "0").filter(|e| e.first() == Some(&kind) && e.contains(&openecraft_core::dxf::HELP_LAYER)).count();
        let frame = openecraft_core::frame::of_page(&prj, page);
        // The literal braces are not listed, the QR code is.
        let listed = 2 * openecraft_core::forms::PLACEHOLDERS.len();
        assert_eq!(on_help("TEXT"), frame.column_count() + frame.row_count() + listed, "the labels of the columns and rows, the placeholders");
        // A point of the grid every 4 mm inside the frame.
        let points = lines.split(|l| *l == "0").filter(|e| e.first() == Some(&"POINT") && e.contains(&openecraft_core::dxf::GRID_LAYER)).count();
        let border = frame.border();
        let all = (border.width() / 4.0) * (border.height() / 4.0);
        assert!((points as f32 / all - 1.0).abs() < 0.05, "{points} points, {all} squares");
        assert!(on_help("LINE") + on_help("LWPOLYLINE") + on_help("POLYLINE") > frame.column_count() + frame.row_count());
    }
}

#[test]
fn a_picture_added_to_the_drawing_of_a_title_block_is_read_from_its_file() {
    use openecraft_core::dxf::{title_block_dxf, title_block_pictures};
    use openecraft_core::forms::picture;
    use openecraft_core::geom::p;
    use openecraft_dxf::dxf_import::title_block::read_beside;
    let (logo, new) = (png(320, 94, 400), png(402, 132, 500));
    let items = [FormItem::image(p(10.0, 5.0), p(42.0, 14.4), picture("logo.png", &logo))];
    let dxf = title_block_dxf(&items, &title_block_pictures(&items, "a", |_, _| false), None);
    // As a CAD program adds it: with the path of the file.
    let image = "0\nIMAGE\n8\n0\n10\n100.0\n20\n-20.0\n11\n0.1\n21\n0.0\n12\n0.0\n22\n0.1\n13\n402.0\n23\n132.0\n340\nC4\n";
    let def = "0\nIMAGEDEF\n5\nC4\n1\n/home/me/new.png\n10\n402.0\n20\n132.0\n";
    let dxf = dxf.replacen("2\nENTITIES\n", &format!("2\nENTITIES\n{image}"), 1).replacen("2\nOBJECTS\n", &format!("2\nOBJECTS\n{def}"), 1);
    assert!(dxf.contains(image) && dxf.contains(def));
    let read = |beside: &dyn Fn(&str) -> Option<Vec<u8>>| read_beside(&dxf, None, &Default::default(), None, 1.0, beside).unwrap();

    let tb = read(&|name| (name == "new.png").then(|| new.clone()));
    assert!(tb.skipped.is_empty() && tb.items.len() == 2, "{:?}", tb.skipped);
    assert_eq!(tb.items[0], items[0], "the logo stays as it was");
    let FormItem::Image { a, b, picture: Some(added), .. } = &tb.items[1] else { panic!() };
    assert_eq!(added, &picture("new.png", &new).unwrap());
    assert!(a.dist(p(100.0, 6.8)) < 0.01 && b.dist(p(140.2, 20.0)) < 0.01, "{a:?} {b:?}");

    // Without its file it is named instead of taken for the logo.
    let tb = read(&|_| None);
    assert_eq!((tb.items.as_slice(), tb.skipped), (items.as_slice(), vec!["new.png".to_string()]));
}

#[test]
fn a_block_scaled_into_an_exported_title_block_comes_with_its_texts() {
    let prj = openecraft_core::sample::demo_project();
    let page = prj.pages.iter().position(|p| p.kind == openecraft_core::model::PageKind::Schematic).unwrap();
    let dxf = openecraft_core::dxf::title_block_dxf(&[], &[], Some(Guides { prj: &prj, page, frame: true, grid: true }));
    // A title block of a firm drawn 20 times its size, inserted at 1:20.
    let block = "0\nBLOCK\n8\n0\n2\nFIRM\n70\n2\n10\n0\n20\n0\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n2000\n21\n0\n0\nTEXT\n8\n0\n10\n40\n20\n40\n40\n50\n1\n<page.document>\n0\nENDBLK\n8\n0\n";
    let attrib = |y: f32, tag: &str, value: &str| format!("0\nATTRIB\n8\n0\n10\n302\n20\n{y}\n40\n2.5\n1\n{value}\n2\n{tag}\n70\n0\n");
    let insert = format!("0\nINSERT\n8\n0\n66\n1\n2\nFIRM\n10\n300\n20\n-30\n41\n0.05\n42\n0.05\n{}{}0\nSEQEND\n8\n0\n", attrib(-18.0, "TITLE", "<page.description>"), attrib(-10.0, "OWNER", "Firm"));
    let dxf = dxf.replacen("2\nBLOCKS\n", &format!("2\nBLOCKS\n{block}"), 1).replacen("2\nENTITIES\n", &format!("2\nENTITIES\n{insert}"), 1);
    assert!(dxf.contains(block) && dxf.contains(&insert));
    let exported = openecraft_dxf::dxf_import::title_block::exported;
    assert!(exported(&dxf).unwrap() && !exported(&dxf.replace("OEC_TITLE_BLOCK", "OTHER")).unwrap());

    let tb = openecraft_dxf::dxf_import::title_block::read(&dxf, None, &Default::default(), None, 1.0).unwrap();
    let mut texts: Vec<(&str, f32)> = tb.items.iter().filter_map(|i| if let FormItem::Text { text, size, .. } = i { Some((text.as_str(), *size)) } else { None }).collect();
    texts.sort_by(|a, b| a.0.cmp(b.0));
    assert_eq!(texts.iter().map(|t| t.0).collect::<Vec<_>>(), ["Firm", "{page.description}", "{page.document}"]);
    assert!(texts.iter().all(|t| (t.1 - 2.5).abs() < 0.01), "{texts:?}");
    let line = tb.items.iter().find_map(|i| if let FormItem::Line { a, b, .. } = i { Some((*a, *b)) } else { None }).unwrap();
    assert!(((line.0.x - line.1.x).abs() - 100.0).abs() < 0.01 && (line.0.y - 30.0).abs() < 0.01, "{line:?}");
}

#[test]
fn a_qr_code_of_a_title_block_is_a_square_with_its_content() {
    use openecraft_core::geom::p;
    use openecraft_core::model::forms::Show;
    let show = Show { filled: "{project}".into(), ..Default::default() };
    let code = |a, size, text: &str, show: &Show| FormItem::Qr { a, size, text: text.into(), show: show.clone() };
    let (old, big) = (code(p(300.0, 2.0), 20.0, "{project}", &show), code(p(300.0, 2.0), 30.0, "{project}", &show));
    let frame = FormItem::Rect { a: p(300.0, 2.0), b: p(320.0, 22.0), width: 0.5, fill: false, color: None, dashed: false, show: Show::default() };

    // Other content; a frame around the code stays.
    for back in read_back(&[frame.clone(), old.clone()], |dxf| dxf.replace("QR: <project>", "QR: https://a.b/<page.document>")) {
        assert_eq!(back, [frame.clone(), code(p(300.0, 2.0), 20.0, "https://a.b/{page.document}", &show)]);
    }
    // Resized: the drawing of the larger code with the settings of the smaller one.
    for back in read_back(std::slice::from_ref(&big), |dxf| dxf.replace("\"size\":30.0", "\"size\":20.0")) {
        assert_eq!(back, std::slice::from_ref(&big));
    }
    // A new one drawn in the CAD program, and a text without a square.
    let square = "0\nLWPOLYLINE\n8\n0\n90\n4\n70\n1\n10\n100\n20\n-5\n10\n115\n20\n-5\n10\n115\n20\n-20\n10\n100\n20\n-20\n";
    let text = |x: f32, text: &str| format!("0\nTEXT\n8\n0\n10\n{x}\n20\n-12\n40\n2\n1\n{text}\n");
    let added = format!("2\nENTITIES\n{square}{}{}", text(101.0, "qr:<page.document>"), text(200.0, "QR: plain"));
    let dxf = openecraft_core::dxf::title_block_dxf(std::slice::from_ref(&old), &[], None).replacen("2\nENTITIES\n", &added, 1);
    let back = openecraft_dxf::dxf_import::title_block::read(&dxf, None, &Default::default(), None, 1.0).unwrap().items;
    assert_eq!(back.len(), 3, "{back:?}");
    assert_eq!(back[0], old);
    assert!(back.contains(&code(p(100.0, 5.0), 15.0, "{page.document}", &Show::default())), "{back:?}");
    assert!(back.iter().any(|i| matches!(i, FormItem::Text { text, .. } if text == "QR: plain")));
}

#[test]
fn a_picture_of_a_title_block_can_be_a_box_with_its_name() {
    use openecraft_core::forms::picture;
    use openecraft_core::geom::p;
    use openecraft_dxf::dxf_import::title_block::read_beside;
    let (logo, new) = (png(320, 160, 400), png(400, 200, 500));
    assert!(picture("logo.png", &logo).is_some() && picture("mark.png", &new).is_some());
    let items = [FormItem::image(p(200.0, 2.0), p(230.0, 22.0), picture("logo.png", &logo)), FormItem::image(p(240.0, 2.0), p(260.0, 12.0), picture("mark.png", &new))];
    let drawings = [title_block_dxf_2004(&items, &[], None, Default::default()).unwrap(), to_dxf(&title_block_dwg(&items, &[], None).unwrap()).unwrap()];
    for dxf in drawings {
        // The class of picture files is always listed; an object of it starts with the code 0.
        let lines: Vec<&str> = dxf.lines().map(str::trim).collect();
        assert!(dxf.contains("IMAGE: logo.png") && !lines.windows(2).any(|l| l[0] == "0" && l[1].starts_with("IMAGE")));
        // The picture is in the file: another one of its name beside it is not taken.
        let tb = read_beside(&dxf, None, &Default::default(), None, 1.0, &|_| Some(new.clone())).unwrap();
        assert_eq!((tb.items.as_slice(), tb.skipped.len()), (items.as_slice(), 0));
    }
    // A box drawn in the CAD program names a file beside the drawing.
    let added = "2\nENTITIES\n0\nLWPOLYLINE\n8\n0\n90\n4\n70\n1\n10\n100\n20\n-5\n10\n120\n20\n-5\n10\n120\n20\n-15\n10\n100\n20\n-15\n0\nTEXT\n8\n0\n10\n101\n20\n-12\n40\n2\n1\nIMAGE: new.png\n";
    let dxf = openecraft_core::dxf::title_block_dxf(&items, &[], None).replacen("2\nENTITIES\n", added, 1);
    let read = |beside: &dyn Fn(&str) -> Option<Vec<u8>>| read_beside(&dxf, None, &Default::default(), None, 1.0, beside).unwrap();
    let tb = read(&|name| (name == "new.png").then(|| new.clone()));
    assert_eq!(tb.items[2..], [FormItem::image(p(100.0, 5.0), p(120.0, 15.0), picture("new.png", &new))]);
    let tb = read(&|_| None);
    assert_eq!((tb.items.as_slice(), tb.skipped), (items.as_slice(), vec!["new.png".to_string()]));
}

#[test]
fn a_dxf_file_is_written_for_programs_that_read_less() {
    use openecraft_core::geom::p;
    use openecraft_core::symbols::{Anchor, Prim};
    let line = Prim::Line { a: p(0.0, 0.0), b: p(20.0, 0.0), dashed: Default::default(), color: Some([250, 10, 10]), width: 0.5 };
    let text = Prim::Text { pos: p(0.0, 8.0), text: "Şalter Ω".into(), size: 2.5, anchor: Anchor::Left, angle: None, color: None, width_factor: 1.0 };
    let u = UserSymbol { key: "user:s".into(), name: "S".into(), prims: vec![line, text], ..Default::default() };
    let written = |style| symbol_dxf_2004(&u, &[], false, style).unwrap();
    // The colour and the width of the line, as it is read back.
    let read = |dxf: &str| {
        let parts = openecraft_core::dxf_geometry::symbol_parts(dxf).unwrap();
        let line = parts.prims.iter().find_map(|x| if let Prim::Line { color, width, .. } = x { Some((*color, *width)) } else { None }).unwrap();
        assert!(parts.prims.iter().any(|x| matches!(x, Prim::Text { text, .. } if text == "Şalter Ω")), "{:?}", parts.prims);
        line
    };
    let today = written(DxfStyle::default());
    assert!(today.contains("AC1018") && today.is_ascii());
    assert_eq!(read(&today), (Some([250, 10, 10]), 0.5));
    let index = written(DxfStyle { index_colors: true, ..Default::default() });
    assert!(!index.lines().any(|l| l.trim() == "420"));
    assert_eq!(read(&index), (Some([255, 0, 0]), 0.5));
    let thin = written(DxfStyle { no_line_weights: true, ..Default::default() });
    assert_eq!(read(&thin), (Some([250, 10, 10]), 0.0));
    let utf8 = written(DxfStyle { utf8: true, ..Default::default() });
    assert!(utf8.contains("AC1021") && utf8.contains("Şalter Ω") && !utf8.contains("\\U+015E"));
    assert_eq!(read(&utf8), read(&today));
}
