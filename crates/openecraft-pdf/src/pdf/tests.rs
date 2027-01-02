use super::*;
use super::decoded::{contents as plain, from_ascii85};
use openecraft_core::geom::p;
use openecraft_core::model::{PageKind, Wire};
use openecraft_core::plotstyle::OutputMode;
use openecraft_core::sample::demo_project;

fn document(prj: &Project) -> String {
    plain(&document_with(prj, &openecraft_analysis::builtin_analysis(prj)))
}


#[test]
fn document_structure_is_valid() {
    let prj = demo_project();
    let pdf = document_with(&prj, &openecraft_analysis::builtin_analysis(&prj));
    assert!(pdf.starts_with("%PDF-1.4\n") && pdf.ends_with("%%EOF\n"));
    assert!(pdf.is_ascii());
    // startxref points at the cross reference table, whose offsets point at the objects.
    let start: usize = pdf.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
    assert!(pdf[start..].starts_with("xref\n"));
    let table: Vec<&str> = pdf[start..].lines().skip(3).take_while(|l| !l.starts_with("trailer")).collect();
    for (i, entry) in table.iter().enumerate() {
        let off: usize = entry[..10].parse().unwrap();
        assert!(pdf[off..].starts_with(&format!("{} 0 obj", i + 1)), "object {}", i + 1);
    }
    // Stream lengths match.
    for part in pdf.split("<< /Length ").skip(1) {
        let len: usize = part[..part.find(' ').unwrap()].parse().unwrap();
        let body = &part[part.find("stream\n").unwrap() + 7..];
        assert!(body[len..].starts_with("\nendstream"));
    }
    assert_eq!(pdf.matches("/Type /Page ").count(), prj.pages.len());
    assert_eq!(pdf.matches("/Parent 4 0 R").count(), prj.pages.len(), "one bookmark per page");
}

#[test]
fn page_content_streams_are_compressed() {
    let prj = demo_project();
    let pdf = document_with(&prj, &openecraft_analysis::builtin_analysis(&prj));
    assert!(!pdf.contains(" RG ") && !pdf.contains(" Tf "), "no drawing operator is written in clear");
    assert!(pdf.matches(" /Filter [/ASCII85Decode /FlateDecode] >>\nstream\n").count() >= prj.pages.len());
    let decoded = plain(&pdf);
    assert!(decoded.contains(" RG ") && decoded.contains(" Tf "), "the decoded pages draw lines and text");
    assert!(decoded.len() > 2 * pdf.len(), "the pages shrink: {} of {} bytes", pdf.len(), decoded.len());
}

#[test]
fn bookmarks_follow_the_page_tree() {
    let mut prj = demo_project();
    for (i, kind) in [(0, "EAA"), (1, "EFS"), (2, "EFS")] {
        prj.pages[i].designation.insert("document".into(), kind.into());
    }
    prj.structures.define_code("document", "EFS", "Circuit diagrams", None);
    let flat = document(&prj);
    assert_eq!(flat.matches("/Parent 4 0 R").count(), prj.pages.len(), "without levels one bookmark per page");
    prj.structures.page_tree = vec!["document".into()];
    let pdf = document(&prj);
    let n = prj.pages.len();
    // Two groups and the pages without a document kind at the top; the pages in the groups.
    assert_eq!(pdf.matches("/Parent 4 0 R").count(), 2 + n - 3);
    assert!(pdf.contains("/Title (&EFS  Circuit diagrams)"), "the group is titled");
    assert_eq!(pdf.matches("/Title (").count(), n + 2 + 1, "pages, groups and the document info");
    assert!(pdf.contains(&format!("/Count {}", n + 2)), "the root counts every bookmark");
    assert!(pdf.contains("/Count 2 "), "the group counts its pages");
}

#[test]
fn cross_references_are_links() {
    let prj = demo_project();
    let pdf = document(&prj);
    // Contacts on page 3 refer to the coil, the coil's contact image to page 2 and 3,
    // report rows to their pages.
    assert!(pdf.matches("/Subtype /Link").count() > 10);
    assert!(pdf.contains("(-K1) Tj"));
}

/// F08.16: the pins of two coupled plugs name each other, each with a link to the page of the other.
#[test]
fn mated_pins_of_coupled_plugs_are_links() {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages.push(openecraft_core::model::Page::new(id, "2", "", PageKind::Schematic));
    for (page, sym, tag) in [(0, "plug_f", "-A1-X1"), (1, "plug_m", "-X5")] {
        let id = prj.new_id();
        prj.pages[page].symbols.push(openecraft_core::model::SymbolInst { id, sym: sym.into(), tag: tag.into(), label: "1".into(), pos: p(100.0, 100.0), ..Default::default() });
    }
    let before = document(&prj);
    openecraft_core::plugs::couple(&mut prj, "-A1-X1", "-X5").unwrap();
    let coupled = document(&prj);
    assert_eq!(coupled.matches("/Subtype /Link").count(), before.matches("/Subtype /Link").count() + 2);
    for text in ["(-X5 /2.", "(-A1-X1 /1."] {
        assert!(coupled.contains(text) && !before.contains(text), "{text}");
    }
}

#[test]
fn text_encoding_and_metrics() {
    assert_eq!(pdf_string("a(b)\\"), "a\\(b\\)\\\\");
    assert_eq!(pdf_string("1.5 mm² – x"), "1.5 mm\\262 \\226 x");
    assert_eq!(pdf_string("Ω"), "?");
    // Helvetica with capitals as high as the size (8 / 0.718 em), other WinAnsi letters as
    // wide as a digit.
    assert!((openecraft_core::text::drawn_width("A", 8.0, false) - 7.43).abs() < 0.01);
    assert!((openecraft_core::text::drawn_width("1.5 mm² – x", 8.0, false) - openecraft_core::text::drawn_width("1.5 mm0 0 x", 8.0, false)).abs() < 1e-4);
    // Text strings (bookmarks, title, file names): literals for ASCII, else UTF-16BE.
    assert_eq!(text_string("=A1/1 (Main)"), "(=A1/1 \\(Main\\))");
    assert_eq!(text_string("Łódź – Ω"), "<FEFF014100F30064017A00202013002003A9>");
    assert_eq!(text_string("𝔸"), "<FEFFD835DD38>");
}

#[test]
fn bookmarks_title_and_file_names_keep_their_letters() {
    let mut prj = demo_project();
    prj.info.name = "Zakład Łódź".into();
    prj.pages[0].description = "Zasilanie główne – łączniki".into();
    let pdf = document(&prj);
    let utf16 = |s: &str| s.encode_utf16().map(|u| format!("{u:04X}")).collect::<String>();
    assert!(pdf.contains(&format!("/Title <FEFF{}>", utf16("Zakład Łódź"))), "document title");
    let first = format!("{} {}", openecraft_core::structure::page_full_name(&prj.pages[0]), prj.pages[0].description);
    assert!(pdf.contains(&format!("/Title <FEFF{}>", utf16(&first))), "bookmark of the first page");
    assert!(!pdf.contains("Zak?ad"));
}

fn png(color_type: u8) -> Vec<u8> {
    let mut bytes=Vec::new();
    {
        let mut encoder=png::Encoder::new(&mut bytes,2,1);
        let color=if color_type==6 {png::ColorType::Rgba} else {png::ColorType::Rgb};
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer=encoder.write_header().unwrap();
        writer.write_image_data(&vec![128; if color_type==6 {8} else {6}]).unwrap();
    }
    bytes
}

#[test]
fn images_become_xobjects() {
    let mut prj = openecraft_core::model::Project::default();
    openecraft_core::graphics::add_image(&mut prj, 0, openecraft_core::geom::p(20.0, 20.0), "logo.png", &png(2), 40.0, "");
    let jpeg = [0xFF, 0xD8, 0xFF, 0xC0, 0, 11, 8, 0, 1, 0, 2, 3, 0, 0, 0, 0xFF, 0xD9];
    openecraft_core::graphics::add_image(&mut prj, 0, openecraft_core::geom::p(80.0, 20.0), "photo.jpg", &jpeg, 40.0, "");
    openecraft_core::graphics::add_image(&mut prj, 0, openecraft_core::geom::p(140.0, 20.0), "alpha.png", &png(6), 40.0, "");
    let pdf = document(&prj);
    assert!(pdf.is_ascii());
    assert_eq!(pdf.matches("/Subtype /Image").count(), 4);
    assert!(pdf.contains("/FlateDecode"));
    assert!(pdf.contains("/DCTDecode"));
    assert!(pdf.contains("/XObject << /Im0 "));
    assert!(pdf.contains("/SMask "));
    assert!(!pdf.contains("(alpha.png) Tj"));
}


/// The number of the object that contains the first `marker`.
fn object_with(pdf: &str, marker: &str) -> usize {
    let head = &pdf[..pdf.find(marker).unwrap()];
    let start = head.rfind(" 0 obj\n").unwrap();
    head[..start].rsplit('\n').next().unwrap().parse().unwrap()
}

#[test]
fn an_image_on_several_pages_is_written_once() {
    let mut prj = Project::default();
    openecraft_core::ops::add_page(&mut prj, PageKind::Schematic, 1);
    let jpeg = [0xFF, 0xD8, 0xFF, 0xC0, 0, 11, 8, 0, 1, 0, 2, 3, 0, 0, 0, 0xFF, 0xD9];
    for page in 0..2 {
        openecraft_core::graphics::add_image(&mut prj, page, p(20.0, 20.0), "logo.jpg", &jpeg, 40.0, "");
        openecraft_core::graphics::add_image(&mut prj, page, p(80.0, 20.0), "logo.jpg", &jpeg, 40.0, "");
    }
    openecraft_core::graphics::add_image(&mut prj, 1, p(140.0, 20.0), "alpha.png", &png(6), 40.0, "");
    let pdf = document(&prj);
    assert_eq!(pdf.matches("/Type /Page ").count(), 2);
    // The JPEG once for four uses, the PNG with its soft mask.
    assert_eq!(pdf.matches("/Subtype /Image").count(), 3);
    let jpeg_obj = object_with(&pdf, "/DCTDecode");
    assert_eq!(pdf.matches(&format!("/Im0 {jpeg_obj} 0 R /Im1 {jpeg_obj} 0 R")).count(), 2, "both pages use the same object twice");
    // The data is ASCII85 and decodes to the file.
    let body = &pdf[pdf.find("/DCTDecode").unwrap()..];
    let data = &body[body.find("stream\n").unwrap() + 7..];
    assert_eq!(from_ascii85(data), jpeg);
    assert!(!pdf.contains("ASCIIHexDecode"));
}

#[test]
fn palette_png_transparency_is_preserved_as_a_soft_mask() {
    let mut bytes=Vec::new();
    {
        let mut encoder=png::Encoder::new(&mut bytes,2,1);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_palette(vec![255,0,0,0,255,0]);
        encoder.set_trns(vec![255,0]);
        encoder.write_header().unwrap().write_image_data(&[0,1]).unwrap();
    }
    let image=pdf_image(&bytes).unwrap();
    assert!(image.dict.contains("/DeviceRGB"));
    assert!(image.mask.unwrap().dict.contains("/DeviceGray"));
    assert!(pdf_image(&bytes[..20]).is_none());
}

#[test]
fn styled_texts_fonts_rotation_and_hyperlinks() {
    use openecraft_core::geom::p;
    use openecraft_core::model::*;
    let mut prj = Project::default();
    let pg = &mut prj.pages[0];
    pg.texts.push(TextItem { id: 1, pos: p(100.0, 100.0), text: "Up".into(), angle: 90.0, bold: true, ..Default::default() });
    pg.texts.push(TextItem { id: 2, pos: p(50.0, 50.0), text: "Docs".into(), italic: true, underline: true, link: "https://example.org/a(b)".into(), ..Default::default() });
    let pdf = document(&prj);
    for name in ["Helvetica-Bold", "Helvetica-Oblique", "Helvetica-BoldOblique"] {
        assert!(pdf.contains(&format!("/BaseFont /{name}")), "{name}");
    }
    assert!(pdf.contains("/F2 ") && pdf.contains("/F3 ") && pdf.contains("/F4 "), "the page lists the four fonts");
    let up = pdf.lines().find(|l| l.ends_with("(Up) Tj ET")).expect("rotated text");
    assert!(up.contains("rg BT /F2 ") && up.contains(" 1.0000 -1.0000 ") && up.contains(" Tm "), "{up}");
    let docs = pdf.lines().find(|l| l.ends_with("(Docs) Tj ET")).expect("italic text");
    assert!(docs.contains("rg BT /F3 ") && docs.contains(" Td "), "{docs}");
    assert!(pdf.contains("/A << /S /URI /URI (https://example.org/a\\(b\\)) >>"), "{pdf}");
}

#[test]
fn texts_beyond_winansi_use_the_embedded_font() {
    use openecraft_core::geom::p;
    use openecraft_core::model::*;
    assert!(needs_unicode("Łódź") && needs_unicode("Ωμ") && !needs_unicode("Grüße 1.5 mm² – €") && !needs_unicode("a?"));
    assert_eq!(ascii85(b"Man "), "9jqo^~>");
    assert_eq!(ascii85(&[0, 0, 0, 0]), "z~>");
    assert_eq!(ascii85(b"M"), "9`~>");

    let plain = document(&Project::default());
    assert!(!plain.contains("/F5 "), "no font without such texts");

    let mut prj = Project::default();
    prj.pages[0].texts.push(TextItem { id: 1, pos: p(50.0, 50.0), text: "Łódź Ж".into(), bold: true, ..Default::default() });
    prj.pages[0].texts.push(TextItem { id: 2, pos: p(50.0, 70.0), text: "Wire 1.5 mm²".into(), ..Default::default() });
    let pdf = document(&prj);
    assert!(pdf.is_ascii(), "the file stays ASCII");
    assert!(pdf.contains("/Subtype /Type0 /BaseFont /OECUBU+Ubuntu-Light /Encoding /Identity-H"));
    assert!(pdf.contains("/FontFile2 ") && pdf.contains("/Filter [/ASCII85Decode /FlateDecode]"));
    assert!(pdf.contains("/F5 ") && pdf.contains(" 2 Tr "), "bold by stroking");
    let f = unicode_font().unwrap();
    let l = format!("<{:04X}> <0141>", f.glyph('Ł'));
    assert!(pdf.contains(&l), "ToUnicode maps the glyph back to the character");
    assert!(pdf.contains("(Wire 1.5 mm\\262) Tj"), "WinAnsi texts keep Helvetica");
}

#[test]
fn selected_pages_only_with_links_among_them() {
    let prj = openecraft_core::sample::demo_project();
    let an = openecraft_analysis::checked_analysis(&prj);
    let all = document_with(&prj, &an);
    let two = document_pages(&prj, &an, &[1, 2]);
    assert!(two.contains("/Count 2"));
    assert!(two.len() < all.len());
    let pages = |s: &str| s.matches("/Type /Page ").count();
    assert_eq!(pages(&two), 2);
    assert_eq!(pages(&all), prj.pages.len());
}

#[test]
fn characters_the_bundled_font_lacks_use_the_fallback_font() {
    // The Hack font of egui stands in for a system CJK font: it has glyphs the
    // Ubuntu font lacks.
    let fb = Font::parse(epaint_default_fonts::HACK_REGULAR).unwrap();
    let primary = unicode_font().unwrap();
    let c = ('\u{2000}'..='\u{2BFF}').find(|c| primary.glyph(*c) == 0 && fb.glyph(*c) != 0).unwrap();
    assert!(set_fallback_font(epaint_default_fonts::HACK_REGULAR.to_vec()) || fallback_font().is_some());
    let mut prj = demo_project();
    let id = prj.new_id();
    prj.pages[1].texts.push(openecraft_core::model::TextItem { id, pos: openecraft_core::geom::p(50.0, 50.0), text: format!("A{c}b"), size: 3.0, ..Default::default() });
    let an = openecraft_analysis::checked_analysis(&prj);
    let pdf = document_with(&prj, &an);
    assert!(pdf.contains("/F6 "), "fallback font used");
    assert!(pdf.contains("OECFBK+Fallback"));
}

#[test]
fn chinese_japanese_and_korean_texts_use_the_bundled_fonts() {
    let mut prj = demo_project();
    let id = prj.new_id();
    prj.pages[1].texts.push(openecraft_core::model::TextItem { id, pos: openecraft_core::geom::p(50.0, 50.0), text: "日本語 한국어".into(), size: 3.0, ..Default::default() });
    let an = openecraft_analysis::checked_analysis(&prj);
    let pdf = openecraft_i18n::with_lang(openecraft_i18n::Lang::Ja, || document_with(&prj, &an));
    assert!(pdf.contains("OECCJK+NotoSansJP"), "the font of the language comes first");
    assert!(pdf.contains("OECCJK+NotoSansKR"));
    assert!(pdf.contains("/F9 "));
}

fn export(prj: &Project, options: Options) -> String {
    let an = openecraft_analysis::builtin_analysis(prj);
    document_pages_with(prj, &an, &(0..prj.pages.len()).collect::<Vec<_>>(), options)
}

#[test]
fn plain_export_has_neither_layers_nor_metadata() {
    let pdf = document(&demo_project());
    assert!(!pdf.contains("/OCProperties") && !pdf.contains("/OutputIntents") && !pdf.contains("/Metadata"));
}

#[test]
fn layers_become_optional_content_groups() {
    let mut prj = demo_project();
    prj.pages[0].texts.push(openecraft_core::model::TextItem { layer: "Notes".into(), text: "hello".into(), ..Default::default() });
    let pdf = plain(&export(&prj, Options { pdfa: false, layers: true, ..Default::default() }));
    assert!(pdf.starts_with("%PDF-1.5\n"));
    assert!(pdf.contains("/OCProperties << /OCGs [") && pdf.contains("/Type /OCG /Name (Notes)"));
    assert!(pdf.contains("/Type /OCG /Name (Wires)"));
    // Every group the content opens is a property of its page, and every BDC has its EMC.
    assert!(pdf.contains("/Properties << /L0 "));
    assert!(pdf.matches("/OC /L").count() >= 2, "the pages open their groups");
    assert_eq!(pdf.matches("/OC /L").count(), pdf.matches("BDC").count());
    assert_eq!(pdf.matches("BDC").count(), pdf.matches("EMC\n").count());
}

#[test]
fn pdfa_embeds_fonts_and_carries_metadata_and_an_output_intent() {
    let mut prj = demo_project();
    prj.info.name = "Pumpe & <Co>".into();
    let pdf = plain(&export(&prj, Options { pdfa: true, layers: true, ..Default::default() }));
    assert!(pdf.starts_with("%PDF-1.7\n%"));
    assert!(pdf.contains("<pdfaid:part>3</pdfaid:part><pdfaid:conformance>B</pdfaid:conformance>"));
    assert!(pdf.contains("Pumpe &amp; &lt;Co&gt;"));
    assert!(pdf.contains("/Metadata 3 0 R") && pdf.contains("/OutputIntents [") && pdf.contains("/DestOutputProfile "));
    assert!(pdf.contains("/OCProperties") && pdf.contains("/D << /Name (Layers)"));
    assert!(pdf.contains("/ID [<"));
    // No standard font: everything used is embedded.
    assert!(!pdf.contains("/Type1") && !pdf.contains("/Helvetica"));
    assert!(pdf.contains("/FontFile2 "));
    assert!(!pdf.contains("/F1 ") && pdf.contains(" Tf "), "the texts are set, none in a standard font");
    // Annotations are printed; no device colour space other than RGB and gray.
    assert!(pdf.matches("/Subtype /Link").count() == pdf.matches("/F 4").count());
    assert!(!pdf.contains("DeviceCMYK"));
}

#[test]
fn pdfa_streams_have_exact_lengths_and_the_table_is_valid() {
    let pdf = export(&demo_project(), Options { pdfa: true, layers: false, ..Default::default() });
    let start: usize = pdf.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
    assert!(pdf[start..].starts_with("xref\n"));
    let table: Vec<&str> = pdf[start..].lines().skip(3).take_while(|l| !l.starts_with("trailer")).collect();
    for (i, entry) in table.iter().enumerate() {
        let off: usize = entry[..10].parse().unwrap();
        assert!(pdf[off..].starts_with(&format!("{} 0 obj", i + 1)), "object {}", i + 1);
    }
    // Every stream, whatever else its dictionary holds before /Length.
    let mut streams = 0;
    for obj in pdf.split(" 0 obj\n").skip(1) {
        let Some(at) = obj.find("stream\n") else { continue };
        let dict = &obj[..at];
        let Some(l) = dict.find("/Length ") else { continue };
        let len: usize = dict[l + 8..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap();
        assert!(obj[at + 7..][len..].starts_with("\nendstream"), "{dict}");
        streams += 1;
    }
    assert!(streams > 3);
}

fn with_document(pdfa: bool) -> String {
    let mut prj = demo_project();
    let id = prj.new_id();
    let mut doc = openecraft_core::model::Page::new(id, "8", "Data sheet", PageKind::Document);
    *doc.graphics_mut().document_mut() = Some(openecraft_core::document::Document::new("S\u{e4}ule \u{20ac}.pdf", b"%PDF-1.4 test"));
    prj.pages.push(doc);
    openecraft_core::revision::add_checkpoint(&mut prj, "B", "", "", "").unwrap();
    export(&prj, Options { pdfa, layers: false, ..Default::default() })
}

#[test]
fn pdfa_attachments_are_associated_files_with_an_appearance() {
    let pdf = with_document(true);
    assert!(pdf.contains("/AFRelationship /Data") && pdf.contains("/AF ["));
    assert!(pdf.contains("/Subtype /FileAttachment") && pdf.contains("/AP << /N ") && pdf.contains("/Name /Paperclip /F 4"));
    // The names are text strings (UTF-16), not WinAnsi octal.
    assert!(pdf.contains("/UF <FEFF") && pdf.contains("/Contents <FEFF"));
    assert!(!with_document(false).contains("/AFRelationship"));
}

#[test]
fn pdfa_never_references_notdef() {
    let mut prj = demo_project();
    // No bundled or fallback font has a private use character.
    prj.pages[0].texts.push(openecraft_core::model::TextItem { text: "a\u{e000}b".into(), ..Default::default() });
    let pdf = plain(&export(&prj, Options { pdfa: true, layers: false, ..Default::default() }));
    let mut shown = 0;
    for line in pdf.lines().filter(|l| l.contains(" Tj")) {
        for run in line.split('<').skip(1).filter_map(|r| r.split('>').next()) {
            shown += 1;
            assert!(run.as_bytes().chunks(4).all(|g| g != b"0000"), "{line}");
        }
    }
    assert!(shown > 0);
}

#[test]
fn colored_lines_of_the_frame_are_not_wires() {
    assert_eq!(ink_layer(Ink::Color([1, 2, 3])), ink_layer(Ink::Line));
    assert_ne!(ink_layer(Ink::Color([1, 2, 3])), ink_layer(Ink::Wire));
}

/// Every example project, the output modes, a paper format and an attached document are valid PDF/A-3b. Needs veraPDF
/// on the PATH (https://verapdf.org): `cargo test -p openecraft-pdf -- --ignored pdfa_passes_verapdf`.
#[test]
#[ignore]
fn pdfa_passes_verapdf() {
    let dir = std::env::temp_dir().join(format!("openecraft-pdfa-check-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let pdfa = Options { pdfa: true, layers: true, ..Default::default() };
    let mut files: Vec<(String, String)> = openecraft_core::sample::EXAMPLES.iter().map(|e| (e.key.to_string(), export(&(e.build)(), pdfa))).collect();
    files.push(("without layers".into(), export(&demo_project(), Options { layers: false, ..pdfa })));
    files.push(("grey".into(), export(&demo_project(), Options { output: OutputMode::Grey, ..pdfa })));
    files.push(("black".into(), export(&demo_project(), Options { output: OutputMode::BlackWhite, ..pdfa })));
    files.push(("document".into(), with_document(true)));
    for (name, pdf) in &files {
        std::fs::write(dir.join(format!("{name}.pdf")), pdf).unwrap();
    }
    // The command of veraPDF is a batch file on Windows.
    let program = if cfg!(windows) { "verapdf.bat" } else { "verapdf" };
    let out = std::process::Command::new(program).args(["--flavour", "3b", "--format", "text", "--verbose"]).arg(&dir).output().expect("verapdf on the PATH");
    let report = String::from_utf8_lossy(&out.stdout);
    let passed = report.lines().filter(|l| l.starts_with("PASS")).count();
    assert_eq!((passed, report.contains("FAIL")), (files.len(), false), "{report}");
    std::fs::remove_dir_all(&dir).unwrap();
}

// What other modules of openecraft-core show in a PDF.

#[test]
fn document_pages_are_attached_to_their_pages() {
    let mut prj = Project::default();
    let at = openecraft_core::ops::add_document_page(&mut prj, 0, "manual.pdf", b"%PDF-1.4 test");
    assert_eq!(prj.pages[at].kind, PageKind::Document);
    let pdf = document(&prj);
    assert!(pdf.contains("/Subtype /FileAttachment") && pdf.contains("/EmbeddedFiles"));
    // The file is stored ASCII85 encoded in the PDF.
    assert!(pdf.contains("/Filter /ASCII85Decode"));
    assert!(pdf.contains(&format!("stream\n{}\nendstream", ascii85(b"%PDF-1.4 test"))));
    assert!(!pdf.contains("ASCIIHexDecode"));
}

#[test]
fn the_pdf_export_reads_back_without_comments() {
    let prj = demo_project();
    let an = openecraft_analysis::checked_analysis(&prj);
    let pdf = document_with(&prj, &an);
    let a = crate::pdf_comments::read(pdf.as_bytes()).unwrap();
    assert!(a.is_empty(), "cross reference links are no comments: {a:?}");
}

/// A colour-dependent plot style table: colour 1 (red) prints blue, colour 7 (black) prints red.
fn plot_table() -> Vec<u8> {
    const OBJECT: i64 = -1006632961;
    let mut body = String::from("description=\"test\"
aci_table{
 0=\"Color_1\"
}
scale_factor=1.0
lineweight_table{
 0=0.000
 1=0.500
 2=0.700
}
plot_style{
");
    for n in 0..255 {
        let (color, lw, screen) = match n {
            0 => (0xC200_00FF_u32 as i64, 1, 100),
            1 => (OBJECT, 0, 50),
            6 => (0xC2FF_0000_u32 as i64, 2, 100),
            _ => (OBJECT, 0, 100),
        };
        body.push_str(&format!(" {n}{{
  name=\"Color_{}\"
  color={color}
  mode_color={color}
  screen={screen}
  lineweight={lw}
 }}
", n + 1));
    }
    body.push_str("}
");
    let mut out = "PIAFILEVERSION_2.0,CTBVER1,compress
pmzlibcodec".as_bytes().to_vec();
    out.extend_from_slice(&[0, 0, 1, 7]);
    out.extend(miniz_oxide::deflate::compress_to_vec_zlib(body.as_bytes(), 6));
    out
}

#[test]
fn the_pdf_applies_the_plot_style_table_and_the_mode() {
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 20, a: p(80., 60.), b: p(80., 140.), ..Default::default() });
    prj.fix_next_id();
    prj.plot_table = Some(openecraft_core::plotstyle::parse(&plot_table()).unwrap());
    let an = openecraft_analysis::builtin_analysis(&prj);
    let pdf = plain(&document_pages_with(&prj, &an, &[0], Default::default()));
    assert!(pdf.contains("1.000 0.000 0.000 RG"));
    let plain = Project::default();
    let an = openecraft_analysis::builtin_analysis(&plain);
    let normal = self::plain(&document_pages_with(&plain, &an, &[0], Default::default()));
    assert!(normal.contains("0.330 0.330 0.330 RG"), "the frame is grey");
    let bw = self::plain(&document_pages_with(&plain, &an, &[0], Options { output: OutputMode::BlackWhite, ..Default::default() }));
    assert!(!bw.contains("0.330 0.330 0.330 RG"), "the frame turns black");
}

#[test]
fn pdf_layers_survive_the_output_mode() {
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 20, a: p(80., 60.), b: p(80., 140.), ..Default::default() });
    prj.fix_next_id();
    let an = openecraft_analysis::builtin_analysis(&prj);
    let options = Options { layers: true, output: OutputMode::BlackWhite, ..Default::default() };
    let pdf = plain(&document_pages_with(&prj, &an, &[0], options));
    for name in ["Wires", "Frame"] {
        assert!(pdf.contains(&format!("/Name ({name})")), "{name} group");
    }
}

#[test]
fn text_with_a_width_factor_is_scaled_in_the_pdf() {
    let mut prj = Project::default();
    prj.pages[0].texts.push(openecraft_core::model::TextItem { text: "Narrow".into(), width_factor: 0.5, ..Default::default() });
    assert!(document(&prj).contains("50.0 Tz"));
}

#[test]
fn the_pdf_follows_the_language() {
    let mut prj = demo_project();
    prj.languages.targets = vec!["de".into()];
    let pdf = openecraft_core::translation::with_language(&prj, "de", document);
    assert!(pdf.starts_with("%PDF"));
}

// Moved from `openecraft_core::archive` with the PDF writer (core draws no PDF).
#[test]
fn the_pdf_of_an_archive_has_the_reports_of_the_host() {
    use openecraft_core::archive::{archive_with, ArchiveOptions};
    use openecraft_core::model::Page;
    use openecraft_core::zip::read_zip;
    const PDF_FILE: &str = "project.pdf";
    let mut prj = openecraft_core::model::Project::new_default();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "Contents", PageKind::Report(openecraft_core::model::ReportId::new("plugin_contents"))));
    let mut reg = openecraft_core::ext::Registry::default();
    reg.report("plugin_contents", "Contents", |_, _| {
        let mut t = openecraft_core::table::Table::new(["Page"]);
        t.push(vec!["Pump station".into()], Some((0, 0)));
        Ok(t)
    });
    let opts = ArchiveOptions { pdf: Some(document_with), ..Default::default() };
    let pdf = |bytes: Vec<u8>| plain(&String::from_utf8(read_zip(&bytes).unwrap().into_iter().find(|f| f.0 == PDF_FILE).unwrap().1).unwrap());
    let with = pdf(archive_with(&prj, &opts, openecraft_analysis::reports::builtin().into_iter().chain(reg.reports).collect()).unwrap());
    assert!(with.contains("(Pump station) Tj") && with.contains("/Subtype /Link"));
    // Without the plugin the page says that its report is missing.
    assert!(pdf(archive_with(&prj, &opts, openecraft_analysis::reports::builtin()).unwrap()).contains("is not available"));
}

#[test]
fn placed_property_texts_use_the_width_factor_and_the_mono_font() {
    use openecraft_core::geom::p;
    use openecraft_core::model::*;
    let mut prj = Project::default();
    prj.devices.insert("-K1".into(), DeviceData { description: "Main contactor".into(), ..Default::default() });
    let mut pp = PlacedProp { key: "device.description".into(), offset: p(30.0, 40.0), ..Default::default() };
    pp.text.width_factor = 0.8;
    pp.text.font = PropFont::Mono;
    prj.pages[0].symbols.push(SymbolInst { id: 50, sym: "coil".into(), tag: "-K1".into(), props: vec![pp], ..Default::default() });
    let pdf = document(&prj);
    let line = pdf.lines().find(|l| l.contains("(Main contactor) Tj")).expect("placed text");
    assert!(line.contains("80.0 Tz") && line.contains("/FM1 "), "{line}");
    assert!(pdf.contains("/BaseFont /Courier ") && pdf.contains("/FM1 "), "the page lists the mono fonts");
}

#[test]
fn bold_texts_are_aligned_by_the_widths_of_the_bold_font() {
    // Right-aligned: the baseline starts the width of the text before the anchor.
    let start = |bold: bool| {
        let mut d = PdfDraw::default();
        let st = TextStyle { bold, ..TextStyle::plain(2.0, Anchor::Right, VAnchor::Middle) };
        d.styled_text(p(100.0, 0.0), "little", &st, Ink::Text);
        let ops: Vec<&str> = d.ops.split_whitespace().collect();
        let td = ops.iter().position(|o| *o == "Td").unwrap();
        ops[td - 2].parse::<f32>().unwrap() / K
    };
    // Helvetica-Bold "little" is 2.056 em wide, Helvetica 1.778 em; at 2 / 0.718 = 2.79 mm.
    assert!((start(true) - (100.0 - 5.727)).abs() < 0.01, "{}", start(true));
    assert!((start(false) - (100.0 - 4.952)).abs() < 0.01, "{}", start(false));
}

#[test]
fn a_spline_is_drawn_with_bezier_curves() {
    use openecraft_core::model::*;
    let mut prj = Project::default();
    let pts = vec![p(20.0, 20.0), p(40.0, 30.0), p(60.0, 20.0)];
    prj.pages[0].graphics_mut().shapes_mut().push(Shape { id: 1, kind: ShapeKind::Polyline, pts, spline: true, ..Default::default() });
    let pdf = document(&prj);
    // From the first point (20 mm = 56.69 pt) one curve to each further point.
    let curve = pdf.split('\n').find(|l| l.contains("56.69 ") && l.contains(" c ")).unwrap_or_else(|| panic!("{pdf}"));
    assert_eq!(curve.matches(" c ").count(), 2, "{curve}");
    assert!(curve.trim_end().ends_with(" c S"), "{curve}");
}

/// The lamp circuit (schematic page 2, bill of materials page 3) with a device list on page 4,
/// a terminal -X1 (no main function) and a device -X9 with a part but no symbol.
fn linked_reports() -> Project {
    use openecraft_core::model::{DeviceData, PartRef, ReportKind, SymbolInst};
    let mut prj = openecraft_core::sample::example("lamp_circuit").unwrap();
    let id = prj.new_id();
    prj.pages[1].symbols.push(SymbolInst { id, sym: "term".into(), pos: p(300.0, 200.0), tag: "-X1".into(), label: "1".into(), pins: vec!["1".into(), "2".into()], ..Default::default() });
    let part = |n: &str| DeviceData { parts: vec![PartRef { number: n.into(), count: 1, total: false, ..Default::default() }], ..Default::default() };
    prj.devices.insert("-X1".into(), part("GEN.LMP-RD-24"));
    prj.devices.insert("-X9".into(), DeviceData { parts: vec![PartRef { number: "GEN.LMP-GN-24".into(), count: 1, total: true, ..Default::default() }], ..Default::default() });
    let mut list = prj.pages[2].clone();
    list.id = prj.new_id();
    list.kind = PageKind::Report(ReportKind::DeviceList.into());
    prj.pages.push(list);
    prj
}

/// The link annotations of a PDF whose destination is a position (not a whole page).
fn positioned_links(pdf: &str) -> Vec<&str> {
    pdf.split("/Subtype /Link").skip(1).filter_map(|a| a.split(">>").next()).filter(|a| a.contains("/XYZ")).collect()
}

#[test]
fn bill_of_materials_tags_link_to_their_main_functions() {
    let prj = linked_reports();
    let an = openecraft_analysis::checked_analysis(&prj);
    let bom = openecraft_core::report_blocks::page_table(&prj, &an, 2).unwrap();
    let devices = bom.rows.iter().map(|r| r.join(" ")).collect::<Vec<_>>().join(" ");
    assert!(devices.contains("-X1") && devices.contains("-X9"), "{devices}");
    let pdf = plain(&document_pages(&prj, &an, &[1, 2]));
    let links = positioned_links(&pdf);
    // -F1, -S1, -S2, -P1 and -P2; neither the terminal nor the device without a symbol.
    assert_eq!(links.len(), 5, "{links:?}");
    // -P1 at (60, 180) of page 2 (the first page of the file): 40 mm of room left and above.
    let main = an.index.devices["-P1"].mains[0];
    assert_eq!((main.page, main.pos), (1, p(60.0, 180.0)));
    let h = openecraft_core::frame::of_page(&prj, 1).height();
    let dest = format!("/Dest [6 0 R /XYZ {:.2} {:.2} null]", 20.0 * K, (h - 140.0) * K);
    assert!(links.iter().any(|l| l.contains(&dest)), "{dest} in {links:?}");
    // Without the schematic page the links are left out.
    assert!(positioned_links(&document_pages(&prj, &an, &[2])).is_empty());
}

#[test]
fn device_list_tags_link_to_their_main_functions() {
    let prj = linked_reports();
    let an = openecraft_analysis::checked_analysis(&prj);
    let list = openecraft_core::report_blocks::page_table(&prj, &an, 3).unwrap();
    assert!(list.rows.iter().any(|r| r[0] == "-X1"), "the terminal is listed");
    assert!(list.targets.iter().all(Option::is_some), "the rows still jump to their devices in the editor");
    let pdf = plain(&document_pages(&prj, &an, &[1, 3]));
    assert_eq!(positioned_links(&pdf).len(), 5);
    // The terminal has no main function: its row links to its page as before.
    assert_eq!(pdf.matches("/Subtype /Link").count(), 6);
    assert_eq!(pdf.split("/Subtype /Link").skip(1).filter(|a| a.split(">>").next().unwrap().contains("/Fit]")).count(), 1);
}

/// The x of the link annotation leading to the position `at` of the first page of the file.
fn link_x(pdf: &str, prj: &Project, at: P) -> f32 {
    let h = openecraft_core::frame::of_page(prj, 1).height();
    let dest = format!("/Dest [6 0 R /XYZ {:.2} {:.2} null]", (at.x - 40.0).max(0.0) * K, (h - (at.y - 40.0).max(0.0)) * K);
    let annot = pdf.split("/Subtype /Link").skip(1).find(|a| a.split(">>").next().unwrap().contains(&dest)).expect("a link to the position");
    annot.split("/Rect [").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap()
}

#[test]
fn a_later_tag_of_a_cell_links_where_the_pdf_draws_it() {
    use openecraft_core::model::PartRef;
    let mut prj = linked_reports();
    // -P2, -S1 and -X1 share a part: one cell lists the three.
    prj.devices.get_mut("-S1").unwrap().parts.push(PartRef { number: "GEN.LMP-RD-24".into(), count: 1, total: false, ..Default::default() });
    let an = openecraft_analysis::checked_analysis(&prj);
    let pdf = plain(&document_pages(&prj, &an, &[1, 2]));
    let shown = pdf.split(" Tj").filter_map(|s| s.rsplit_once(" Td (")).find(|(_, t)| t.contains("-S1") && t.starts_with('-') && !t.starts_with("-S1")).expect("a cell with -S1 after another tag");
    let (op, text) = shown;
    let words: Vec<&str> = op.rsplit("BT ").next().unwrap().split(' ').collect();
    let (fs, x0): (f32, f32) = (words[words.len() - 4].parse().unwrap(), words[words.len() - 2].parse().unwrap());
    let prefix = &text[..text.find("-S1").unwrap()];
    // Helvetica: the font size is the size over the height of its capitals.
    let expected = x0 + openecraft_core::text::drawn_width(prefix, fs * openecraft_core::text_height::HELVETICA_CAP, false);
    let at = an.index.devices["-S1"].mains[0].pos;
    assert!((link_x(&pdf, &prj, at) - expected).abs() < 0.1, "{} != {expected} for {text}", link_x(&pdf, &prj, at));
}

#[test]
fn report_pages_output_into_another_project_link_nowhere() {
    let prj = linked_reports();
    let an = openecraft_analysis::checked_analysis(&prj);
    let mut target = Project::default();
    openecraft_core::report_blocks::output_to_project(&prj, &an, &[2, 3], &mut target).unwrap();
    for page in &target.pages {
        if let Some(t) = page.report.as_ref().and_then(|r| r.frozen.as_ref()) {
            assert!(t.device_links.is_empty() && t.mains.is_empty() && t.tag_pages.is_empty());
        }
    }
    let all: Vec<usize> = (0..target.pages.len()).collect();
    assert!(positioned_links(&document_pages(&target, &openecraft_analysis::checked_analysis(&target), &all)).is_empty());
}

#[test]
fn free_drawings_are_pages_with_their_size_and_bookmark() {
    let draw = |d: &mut dyn Draw| {
        d.line(p(10.0, 10.0), p(100.0, 10.0), 0.25, Ink::Line, false);
        d.text(p(10.0, 20.0), "500 lx", 3.0, Anchor::Left, VAnchor::Top, Ink::Text);
    };
    let pdf = plain(&drawings("Lighting", &[Drawing { title: "Room 1".into(), size: (210.0, 297.0), draw: &draw }, Drawing { title: "Room 2".into(), size: (297.0, 210.0), draw: &draw }]));
    assert!(pdf.starts_with("%PDF-1.4") && pdf.trim_end().ends_with("%%EOF"));
    assert_eq!(pdf.matches("/Type /Page ").count(), 2);
    assert!(pdf.contains("/MediaBox [0 0 595.28 841.89]") && pdf.contains("/MediaBox [0 0 841.89 595.28]"));
    assert!(pdf.contains("/Title (Lighting)") && pdf.contains("/Title (Room 1)") && pdf.contains("/Title (Room 2)"));
    assert_eq!(pdf.matches("(500 lx) Tj").count(), 2, "what the pages draw");
    // No page: a document without pages and bookmarks.
    let none = drawings("Lighting", &[]);
    assert!(none.contains("/Type /Pages /Kids [] /Count 0") && none.contains("/Type /Outlines /Count 0"));
}

/// The demo project (A3 landscape) with its second page in A4 portrait.
fn mixed() -> Project {
    let mut prj = demo_project();
    prj.pages[1].frame = "A4 portrait".into();
    let sizes = [0, 1].map(|i| openecraft_core::frame::of_page(&prj, i).size());
    assert_eq!(sizes, [(420.0, 297.0), (210.0, 297.0)]);
    prj
}

fn on(paper: Paper, margin: f32) -> Options<'static> {
    Options { paper: Some(OnPaper::new(paper, margin).unwrap()), ..Default::default() }
}

/// The page objects of a PDF.
fn page_objects(pdf: &str) -> Vec<&str> {
    pdf.lines().filter(|l| l.starts_with("<< /Type /Page ")).collect()
}

/// The numbers in the brackets after `key`.
fn numbers(text: &str, key: &str) -> Vec<f32> {
    let after = &text[text.find(key).unwrap() + key.len()..];
    after[after.find('[').unwrap() + 1..after.find(']').unwrap()].split_whitespace().filter_map(|n| n.parse().ok()).collect()
}

#[test]
fn every_page_gets_the_paper_with_the_drawing_inside_the_margin() {
    let pdf = plain(&export(&mixed(), on(Paper::A4, 10.0)));
    let pages = page_objects(&pdf);
    // Turned as the drawing is: A3 landscape on A4 landscape, A4 portrait on A4 portrait.
    assert_eq!(numbers(pages[0], "/MediaBox"), [0.0, 0.0, 841.89, 595.28]);
    assert_eq!(numbers(pages[1], "/MediaBox"), [0.0, 0.0, 595.28, 841.89]);
    assert!(pages.iter().all(|p| p.contains("841.89") && p.contains("595.28")), "every page is A4");
    let margin = 10.0 * K;
    for (page, (w, h)) in pages.iter().zip([(420.0, 297.0), (210.0, 297.0)]) {
        let (sheet, fit) = (numbers(page, "/MediaBox"), numbers(page, FIT_KEY));
        let (scale, left, bottom) = (fit[0], fit[1], fit[2]);
        let (right, top) = (sheet[2] - left - w * K * scale, sheet[3] - bottom - h * K * scale);
        assert!((left - right).abs() < 0.05 && (top - bottom).abs() < 0.05, "in the middle: {left} {right} {top} {bottom}");
        assert!((left.min(bottom) - margin).abs() < 0.05, "as large as the margin allows: {left} {bottom}");
        // The drawing is cut at its own sheet, which lies inside the margin.
        assert!(pdf.contains(&format!("q {scale:.6} 0 0 {scale:.6} {left:.2} {bottom:.2} cm 0 0 {:.2} {:.2} re W n\n", w * K, h * K)));
    }
}

#[test]
fn links_lie_on_their_texts_and_lead_to_the_scaled_place() {
    let prj = mixed();
    let links = |pdf: &str| -> Vec<(Vec<f32>, Option<Vec<f32>>)> {
        let place = |l: &str| l.split("/XYZ ").nth(1).map(|at| at.split_whitespace().take(2).map(|n| n.parse().unwrap()).collect());
        pdf.lines().filter(|l| l.contains("/Subtype /Link") && l.contains("/Dest")).map(|l| (numbers(l, "/Rect"), place(l))).collect()
    };
    // One paper for all pages of one format, so that every link has the same fit.
    let prj_a3 = demo_project();
    let (full, small) = (links(&export(&prj_a3, Options::default())), links(&export(&prj_a3, on(Paper::A4, 10.0))));
    let pdf = export(&prj_a3, on(Paper::A4, 10.0));
    let fit = numbers(page_objects(&pdf)[0], FIT_KEY);
    let moved = |v: &[f32]| -> Vec<f32> { v.iter().enumerate().map(|(i, n)| fit[1 + i % 2] + n * fit[0]).collect() };
    let near = |a: &[f32], b: &[f32]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.03);
    assert!(full.len() > 10 && full.len() == small.len());
    assert!(full.iter().any(|l| l.1.is_some()), "links to a place");
    for (a, b) in full.iter().zip(&small) {
        assert!(near(&moved(&a.0), &b.0), "{a:?} {b:?}");
        assert!(a.1.is_some() == b.1.is_some() && a.1.iter().zip(&b.1).all(|(a, b)| near(&moved(a), b)), "{a:?} {b:?}");
    }
    // Between pages of different scales no target leaves its sheet.
    for (_, at) in links(&export(&prj, on(Paper::A4, 10.0))) {
        assert!(at.is_none_or(|at| at[0] <= 842.0 && at[1] <= 842.0));
    }
}

#[test]
fn a_margin_leaves_room_for_the_drawing() {
    assert_eq!(OnPaper::new(Paper::A4, 100.0).unwrap_err(), "A margin of 100 mm leaves no room on A4");
    for margin in [-1.0, f32::NAN, f32::INFINITY] {
        assert!(OnPaper::new(Paper::A4, margin).is_err(), "{margin}");
    }
    assert!(OnPaper::new(Paper::A4, 0.0).is_ok() && OnPaper::new(Paper::A4, 95.0).is_ok());
    assert!(OnPaper::new(Paper::Custom, 10.0).is_err());
}

#[test]
fn the_icon_of_an_attached_file_is_scaled_with_its_page() {
    let mut prj = Project::default();
    openecraft_core::ops::add_document_page(&mut prj, 0, "manual.pdf", b"%PDF-1.4 test");
    let rect = |options: Options| {
        let pdf = export(&prj, options);
        let fit = pdf.contains(FIT_KEY).then(|| page_objects(&pdf).iter().find(|p| p.contains("/Annots [") && !p.contains("/Annots []")).map(|p| numbers(p, FIT_KEY)).unwrap());
        (numbers(pdf.lines().find(|l| l.contains("/Subtype /FileAttachment")).unwrap(), "/Rect"), fit)
    };
    let ((full, _), (small, fit)) = (rect(Options::default()), rect(on(Paper::A4, 10.0)));
    let fit = fit.unwrap();
    assert!(full.iter().zip(&small).enumerate().all(|(i, (a, b))| (fit[1 + i % 2] + a * fit[0] - b).abs() < 0.03), "{full:?} {small:?}");
}

#[test]
fn comments_on_a_scaled_page_are_read_at_their_place_in_the_drawing() {
    let mut prj = demo_project();
    for (options, scale, left, bottom) in [
        (Options::default(), 1.0, 0.0, 0.0),
        // 420 x 297 mm on 277 x 190 mm: 190 / 297, 297 - 420 * 190 / 297 halved.
        (on(Paper::A4, 10.0), 190.0 / 297.0, 14.158, 10.0),
    ] {
        let pdf = export(&prj, options);
        // A viewer puts a note on the drawing, 100 mm from its left and 50 mm from its top.
        let at = |x: f32, y: f32| ((left + x * scale) * 72.0 / 25.4, (bottom + (297.0 - y) * scale) * 72.0 / 25.4);
        let ((l, t), (r, b)) = (at(100.0, 50.0), at(110.0, 60.0));
        let note = format!("/Annots [<< /Type /Annot /Subtype /Square /Rect [{l:.3} {b:.3} {r:.3} {t:.3}] /Contents (Check) /T (Anna) >> ");
        let read = crate::pdf_comments::read(pdf.replacen("/Annots [", &note, 1).as_bytes()).unwrap();
        let note = read.iter().find(|a| a.text == "Check").unwrap();
        assert!(note.rect.iter().zip([100.0, 50.0, 110.0, 60.0]).all(|(a, b)| (a - b).abs() < 0.05), "{:?}", note.rect);
        // The same note on both sheets is one comment.
        let done = crate::pdf_comments::import(&mut prj, pdf.replacen("/Annots [", &format!("/Annots [<< /Type /Annot /Subtype /Text /Rect [{l:.3} {b:.3} {r:.3} {t:.3}] /Contents (Once) /T (Anna) >> "), 1).as_bytes(), "me", &[], "2026-12-22").unwrap();
        assert_eq!(done.comments + done.skipped, 1);
    }
    assert_eq!(prj.review.live_comments().filter(|c| c.text == "Once").count(), 1);
}

#[test]
fn links_beyond_the_sheet_do_not_reach_the_margin() {
    let mut prj = openecraft_core::sample::example("star_delta_starter").unwrap();
    // An A3 drawing in an A4 frame: a part of it, links and all, lies beyond the sheet.
    let page = 1;
    prj.pages[page].frame = "A4 landscape".into();
    prj.pages[page].texts.push(openecraft_core::model::TextItem { id: 99_999, pos: p(350.0, 100.0), text: "https://example.com".into(), size: 5.0, ..Default::default() });
    let rects = |pdf: &str| -> Vec<Vec<f32>> {
        let list = pdf.lines().filter(|l| l.starts_with("<< /Type /Page ")).nth(page).unwrap();
        let refs = &list[list.find("/Annots [").unwrap() + 9..];
        let objects: Vec<&str> = refs[..refs.find(']').unwrap()].split(" 0 R").map(str::trim).filter(|n| !n.is_empty()).collect();
        objects.iter().map(|n| numbers(&pdf[pdf.find(&format!("\n{n} 0 obj\n")).unwrap()..], "/Rect")).collect()
    };
    let (full, small) = (export(&prj, Options::default()), export(&prj, on(Paper::Legal, 10.0)));
    let sheet = (297.0 * K, 210.0 * K);
    assert!(rects(&full).iter().any(|r| r[0] > sheet.0), "a link beyond the sheet");
    let fit = numbers(page_objects(&small)[page], FIT_KEY);
    let (left, bottom, right, top) = (fit[1], fit[2], fit[1] + sheet.0 * fit[0], fit[2] + sheet.1 * fit[0]);
    let kept = rects(&small);
    assert!(!kept.is_empty() && kept.len() < rects(&full).len());
    assert!(kept.iter().all(|r| r[0] >= left - 0.02 && r[1] >= bottom - 0.02 && r[2] <= right + 0.02 && r[3] <= top + 0.02), "{kept:?}");
}

#[test]
fn a_title_block_of_a_standard_is_printed() {
    use openecraft_core::forms::{Form, FormItem};
    let block = |text: &str| Form { name: "Client".into(), items: vec![FormItem::text(p(5.0, 9.0), text, 4.0, openecraft_core::symbols::Anchor::Left)] };
    let mut prj = demo_project();
    prj.forms.title_blocks.push(block("of General"));
    prj.pages[1].title_block = "Client".into();
    prj.standards.libraries.entry("acme".into()).or_default().title_block.push(block("of ACME"));
    let general = document(&prj);
    assert!(general.contains("(of General) Tj") && !general.contains("(of ACME) Tj"));
    prj.standards.order = vec!["acme".into()];
    let acme = document(&prj);
    assert!(acme.contains("(of ACME) Tj") && !acme.contains("(of General) Tj"));
}

#[test]
fn a_front_view_that_repeats_is_drawn_once_and_placed_at_every_device() {
    use openecraft_core::parts::{Model2d, Prim2d};
    let mut prj = demo_project();
    let mounting = prj.pages.iter().position(|p| matches!(p.kind, openecraft_core::model::PageKind::Mounting(_))).unwrap();
    let e = &mut prj.layout.enclosures[0];
    let mut it = e.items.iter().find(|i| i.kind == openecraft_core::panel::ItemKind::Device && i.face == openecraft_core::panel::Face::Plate).unwrap().clone();
    e.items.retain(|i| i.kind != openecraft_core::panel::ItemKind::Device);
    (it.part, it.w, it.h, it.rotation) = ("REPEATED".into(), 18.0, 90.0, None);
    for n in 0..4 {
        // The last one is wider and has a drawing of its own.
        let w = if n == 3 { 20.0 } else { 18.0 };
        e.items.push(openecraft_core::panel::PanelItem { id: 990_000 + n, tag: format!("-F9{n}"), x: 41.3 + 23.7 * n as f32, y: 77.1, w, ..it.clone() });
    }
    let mut prims: Vec<Prim2d> = (0..12).map(|i| Prim2d::Line { a: [1.0, i as f32], b: [17.0, i as f32 * 2.0] }).collect();
    prims.push(Prim2d::Text { pos: [2.0, 40.0], text: "FRONT".into(), size: 3.0 });
    prj.parts.push(openecraft_core::model::Part { number: "REPEATED".into(), model_2d: Some(Model2d { width: 18.0, height: 90.0, prims }.into()), ..Default::default() });
    // On a second page too: the document holds one drawing of each size.
    let mut copy = prj.pages[mounting].clone();
    copy.id = 990_100;
    prj.pages.push(copy);
    for layers in [false, true] {
        let pdf = plain(&export(&prj, Options { layers, ..Default::default() }));
        assert_eq!(pdf.matches("/Subtype /Form").count(), 2, "{layers}");
        assert_eq!((pdf.matches(" cm /V0 Do Q").count(), pdf.matches(" cm /V1 Do Q").count()), (6, 2), "{layers}");
        assert_eq!(pdf.matches("(FRONT) Tj").count(), 8, "{layers}");
    }
}

#[test]
fn a_comment_goes_to_the_page_it_was_made_on() {
    use crate::pdf_comments::{import, Imported};
    let mut prj = demo_project();
    let an = openecraft_analysis::builtin_analysis(&prj);
    let ids: Vec<u64> = prj.pages.iter().map(|p| p.id).collect();
    // A note on page `k` of the PDF.
    let noted = |pdf: &str, k: usize, text: &str| {
        let at = pdf.match_indices("/Annots [").nth(k).unwrap().0 + "/Annots [".len();
        format!("{}<< /Type /Annot /Subtype /Text /Rect [100 100 120 120] /Contents ({text}) /T (Anna) >> {}", &pdf[..at], &pdf[at..])
    };
    let add = |prj: &mut Project, pdf: String| import(prj, pdf.as_bytes(), "me", &[], "2026-12-28").unwrap();
    let page_of = |prj: &Project, text: &str| prj.review.live_comments().find(|c| c.text == text).map(|c| c.page);
    let one = Imported { comments: 1, ..Default::default() };

    let selection = document_pages_with(&prj, &an, &[2, 4], Options::default());
    assert_eq!(add(&mut prj, noted(&selection, 1, "Selection")), one);
    assert_eq!(page_of(&prj, "Selection"), Some(ids[4]));
    // The second language shows the same pages: the same note there is the same comment.
    let parts = ["A", "B"].map(|title| part(&prj, &an, &[2, 4], Options::default(), title.into())).into();
    let languages = document_of_parts(&prj, parts, Options::default());
    assert_eq!(add(&mut prj, noted(&languages, 2, "Language")), one);
    assert_eq!(page_of(&prj, "Language"), Some(ids[2]));
    assert_eq!(add(&mut prj, noted(&languages, 0, "Language")).skipped, 1);
    // Pages moved since the export, and a page deleted since.
    let all = document_with(&prj, &an);
    prj.pages.swap(0, 3);
    assert_eq!(add(&mut prj, noted(&all, 3, "Moved")), one);
    assert_eq!(page_of(&prj, "Moved"), Some(ids[3]));
    prj.pages.retain(|p| p.id != ids[1]);
    assert_eq!(add(&mut prj, noted(&all, 1, "Deleted")).outside, 1);
    // A page of its own somebody put into the PDF, and an export of an older version.
    let own = noted(&all, 4, "Foreign").replace(&format!(" /{PAGE_KEY} ({})", ids[4]), "");
    assert_eq!(add(&mut prj, own).outside, 1);
    let old = ids.iter().fold(noted(&all, 0, "Old"), |pdf, id| pdf.replace(&format!(" /{PAGE_KEY} ({id})"), ""));
    assert!(!old.contains(PAGE_KEY));
    assert_eq!(add(&mut prj, old), one);
    assert_eq!(page_of(&prj, "Old"), Some(prj.pages[0].id));
    // Pages without ids of their own are matched by their order.
    prj.pages[1].id = 0;
    assert!(!document_pages(&prj, &openecraft_analysis::builtin_analysis(&prj), &[0]).contains(PAGE_KEY));
}

/// The links over the parts of a long cross reference are placed with [`Draw::measure_to`]: the same places as
/// each beginning measured alone, in Helvetica and in the font of a text Helvetica cannot show.
#[test]
fn the_beginnings_of_a_text_measured_at_once_are_as_wide_as_each_alone() {
    let d = PdfDraw::default();
    for text in ["/2.1 =A1+CAB1/13.4 /15.4", "Ω1/2.1 Ж/13.4 中/15.4", ""] {
        let ends: Vec<usize> = text.char_indices().map(|(at, _)| at).chain([text.len()]).collect();
        let alone: Vec<f32> = ends.iter().map(|&end| d.measure(&text[..end], text, 1.8)).collect();
        assert_eq!(d.measure_to(text, &ends, 1.8), alone, "{text}");
    }
}

#[test]
fn links_open_with_the_zoom_asked_for() {
    let prj = demo_project();
    let views = |options: Options| -> Vec<String> {
        let pdf = export(&prj, options);
        pdf.lines().filter(|l| l.contains("/Subtype /Link") && l.contains("/Dest")).map(|l| l[l.find("0 R /").unwrap()..].to_string()).collect()
    };
    let keep = views(Options::default());
    let placed = keep.iter().filter(|v| v.contains("/XYZ")).count();
    assert!(placed > 0 && keep.iter().filter(|v| v.contains("/XYZ")).all(|v| v.contains(" null]")));
    let twice = views(Options { zoom: LinkZoom::parse("200 %").unwrap(), ..Default::default() });
    assert_eq!(twice.iter().filter(|v| v.contains(" 2.0000]")).count(), placed);
    assert!(views(Options { zoom: LinkZoom::Page, ..Default::default() }).iter().all(|v| v.contains("/Fit]")));
    // On smaller paper the drawing is enlarged by what the paper took from it.
    let small = views(Options { zoom: LinkZoom::Factor(1.0), ..on(Paper::A4, 0.0) });
    let factor: f32 = small.iter().find(|v| v.contains("/XYZ")).and_then(|v| v.split(']').next()?.split_whitespace().last()?.parse().ok()).unwrap();
    assert!((factor - 1.414).abs() < 0.02, "{factor}");
    for wrong in ["5", "9999", "big", "NaN"] {
        assert!(LinkZoom::parse(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn bookmarks_are_grouped_by_page_type() {
    let prj = demo_project();
    let mut types: Vec<String> = Vec::new();
    for page in &prj.pages {
        let title = prj.page_type(page).title();
        if !types.contains(&title) {
            types.push(title);
        }
    }
    let pdf = export(&prj, Options { bookmarks: Bookmarks::PageType, ..Default::default() });
    assert!(types.len() > 1);
    assert_eq!(pdf.matches("/Parent 4 0 R").count(), types.len(), "only the groups at the top");
    assert!(types.iter().all(|t| pdf.contains(&format!("/Title ({t}) /Parent 4 0 R"))), "{types:?}");
    assert!(pdf.contains(&format!("/Count {} >>", types.len() + prj.pages.len())), "every page has its bookmark");
}

#[test]
fn a_pattern_gives_the_texts_of_the_bookmarks() {
    let mut prj = demo_project();
    prj.info.properties.insert("lot".into(), "7".into());
    for page in &mut prj.pages {
        page.description.clear();
    }
    prj.pages[0].description = "Feed\nand drive".into();
    let titles = |text| {
        let pdf = export(&prj, Options { bookmark_text: text, ..Default::default() });
        [0, 1].map(|i| page_title(&prj, i, text)).map(|t| (pdf.contains(&format!("/Title {}", text_string(&t))), t))
    };
    assert_eq!(titles("Lot {prop:lot}: {sheet}"), [(true, "Lot 7: 1".into()), (true, "Lot 7: 2".into())]);
    // In one line; without a value the page has the bookmark it has without a pattern.
    assert_eq!(titles("{page.description}"), [(true, "Feed and drive".into()), (true, openecraft_core::structure::page_full_name(&prj.pages[1]))]);
    // The groups by page type keep their names.
    let pdf = export(&prj, Options { bookmark_text: "{sheet}", bookmarks: Bookmarks::PageType, ..Default::default() });
    assert!(pdf.contains(&format!("/Title {} /Parent 4 0 R", text_string(&prj.page_type(&prj.pages[0]).title()))));
}

#[test]
fn a_document_of_several_languages_holds_an_attached_file_once() {
    let mut prj = Project::default();
    let id = prj.new_id();
    let mut doc = openecraft_core::model::Page::new(id, "8", "Data sheet", PageKind::Document);
    *doc.graphics_mut().document_mut() = Some(openecraft_core::document::Document::new("sheet.pdf", b"%PDF-1.4 test"));
    prj.pages.push(doc);
    let an = openecraft_analysis::builtin_analysis(&prj);
    let sel: Vec<usize> = (0..prj.pages.len()).collect();
    for options in [Options::default(), Options { pdfa: true, ..Default::default() }] {
        let parts = ["A", "B"].map(|title| part(&prj, &an, &sel, options, title.into())).into();
        let pdf = document_of_parts(&prj, parts, options);
        assert_eq!(pdf.matches("/Type /EmbeddedFile ").count(), 1);
        assert_eq!(pdf.matches("/Subtype /FileAttachment").count(), 2, "an icon on the page of each language");
    }
}

#[test]
fn the_pages_of_the_devices_follow_with_links_both_ways() {
    let prj = demo_project();
    let an = openecraft_analysis::builtin_analysis(&prj);
    let options = Options { devices: Some(&Default::default()), ..Default::default() };
    let devices = device_pages::pages(&prj, &an, &(0..prj.pages.len()).collect::<Vec<_>>(), &Default::default());
    let (n, all) = (prj.pages.len(), prj.pages.len() + devices.len());
    let k1 = n + devices.iter().position(|d| d.tag == "-K1").unwrap();
    // The pages the links of page `k` of a PDF lead to.
    let targets = |pdf: &str, k: usize| -> Vec<usize> {
        let page = pdf.lines().filter(|l| l.starts_with("<< /Type /Page ")).nth(k).unwrap();
        let list = &page[page.find("/Annots [").unwrap() + 9..];
        let objects = list[..list.find(']').unwrap()].split(" 0 R").map(str::trim).filter(|o| !o.is_empty());
        objects.filter_map(|o| pdf[pdf.find(&format!("\n{o} 0 obj\n"))?..].lines().nth(2)?.split_once("/Dest [")?.1.split(' ').next()?.parse::<usize>().ok()).map(|o| (o - 6) / 3).collect()
    };
    let e = &an.index.devices["-K1"];
    let home = e.mains[0].page;
    let pdf = document_pages_with(&prj, &an, &(0..n).collect::<Vec<_>>(), options);
    assert_eq!(pdf.matches("/Type /Page ").count(), all);
    assert!(targets(&pdf, home).contains(&k1), "from the main function to the page of the device");
    let back = targets(&pdf, k1);
    assert!(back.contains(&home) && e.auxs.iter().all(|l| back.contains(&l.page)), "and to every placement: {back:?}");
    assert!(pdf.contains("/Title (Devices)") && pdf.contains("/Title (-K1)"));
    // Only the devices that match: the others have neither a page nor a link to one.
    let k1_only = device_pages::Choice::new(&prj, "-k1", "", "", "").unwrap();
    let chosen = document_pages_with(&prj, &an, &(0..n).collect::<Vec<_>>(), Options { devices: Some(&k1_only), ..Default::default() });
    assert_eq!(chosen.matches("/Type /Page ").count(), n + devices.iter().filter(|d| d.tag == "-K1").count());
    assert!((0..n).flat_map(|i| targets(&chosen, i)).filter(|t| *t >= n).all(|t| t == n) && targets(&chosen, home).contains(&n));
    // In two languages each part has its own.
    let parts = ["A", "B"].map(|title| part(&prj, &an, &(0..n).collect::<Vec<_>>(), options, title.into())).into();
    let two = document_of_parts(&prj, parts, options);
    assert_eq!(two.matches("/Type /Page ").count(), 2 * all);
    assert!(targets(&two, all + home).contains(&(all + k1)) && targets(&two, all + k1).iter().all(|t| *t >= all));
    // A note on the page of a device belongs to no page of the project.
    let at = pdf.match_indices("/Annots [").nth(k1).unwrap().0 + "/Annots [".len();
    let noted = format!("{}<< /Type /Annot /Subtype /Text /Rect [100 100 120 120] /Contents (Here) >> {}", &pdf[..at], &pdf[at..]);
    let done = crate::pdf_comments::import(&mut prj.clone(), noted.as_bytes(), "me", &[], "2026-12-28").unwrap();
    assert_eq!((done.comments, done.outside), (0, 1));
    assert!(!document_with(&prj, &an).contains("/Title (Devices)"));
}

#[test]
fn a_chain_of_links_leads_on_within_a_page_too() {
    let prj = demo_project();
    let an = openecraft_analysis::builtin_analysis(&prj);
    let e = &an.index.devices["-K1"];
    let page = e.mains[0].page;
    let count = |jump_chain: bool| document_pages_with(&prj, &an, &[page], Options { jump_chain, ..Default::default() }).matches("/Subtype /Link").count();
    let areas = device_pages::links(&prj, &an, &[page], &[], true);
    assert!(!areas[&page].is_empty());
    assert_eq!(count(true) - count(false), areas[&page].len());
}
