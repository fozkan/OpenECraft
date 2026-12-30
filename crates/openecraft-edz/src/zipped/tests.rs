use super::*;
use openecraft_core::zip::ZipWriter;
use openecraft_parts::BUILT_IN;
use sevenz_rust2::{ArchiveEntry, ArchiveWriter};

fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new("2026-12-28");
    for (name, data) in files {
        zip.add(name, data);
    }
    zip.finish()
}

fn part_xml(number: &str, more: &str) -> Vec<u8> {
    format!(r#"<partsmanagement><part P_ARTICLE_PARTNR="{number}" P_ARTICLE_DESCR1="en_US@Terminal;" {more}/></partsmanagement>"#).into_bytes()
}

/// An EDZ file (7-Zip) with a part, its picture and `padding` bytes more.
fn edz(number: &str, padding: usize) -> Vec<u8> {
    let manifest = format!(r#"<manifest><packages><package type="part" key="{number}"><items><item type="picture" locator="a.png"/></items></package></packages></manifest>"#);
    let mut w = ArchiveWriter::new(std::io::Cursor::new(Vec::new())).unwrap();
    for (name, data) in [("manifest.xml", manifest.into_bytes()), ("items/partxml/a.part.xml", part_xml(number, "")), ("items/picture/a.png", b"PNG".to_vec()), ("padding.bin", vec![0; padding])] {
        w.push_archive_entry(ArchiveEntry::new_file(name), Some(data.as_slice())).unwrap();
    }
    w.finish().unwrap().into_inner()
}

const MACRO: &[u8] = br#"<EplanPxfRoot Name="a" Type="WindowMacro"/>"#;

fn load(bytes: &[u8]) -> Result<Edz, String> {
    assert!(package::is_zip(bytes));
    read(bytes, None, &[], &BUILT_IN)
}

fn numbers(edz: &Edz) -> Vec<&str> {
    edz.parts.iter().map(|p| p.number.as_str()).collect()
}

/// Regression: every ZIP archive was taken for an enclosure package (#2379).
#[test]
fn parts_xml_and_edz_files_are_read_from_a_zip() {
    let read = load(&zip(&[("download/part.xml", &part_xml("ACME.1", "")), ("download/readme.txt", b"hello")])).unwrap();
    assert_eq!((numbers(&read), read.parts[0].description.as_str()), (vec!["ACME.1"], "Terminal"));
    let read = load(&zip(&[("ACME.2.edz", &edz("ACME.2", 0))])).unwrap();
    assert_eq!(numbers(&read), ["ACME.2"]);
    assert_eq!(read.files.iter().map(|f| (f.part.as_str(), f.name.as_str())).collect::<Vec<_>>(), [("ACME.2", "a.png")]);
}

#[test]
fn all_parts_of_a_zip_are_read_each_once() {
    let bytes = zip(&[
        ("part.xml", &part_xml("ACME.1", r#"P_ARTICLE_REF_CONSTRUCTION_NAME="holes""#)),
        ("holes.xml", br#"<partsmanagement><construction P_PART_CONSTRUCTION_NAME="holes"><drillingPosition dimension1="3" type="1" xpos="5" ypos="6"/></construction></partsmanagement>"#),
        ("parts.csv", b"Part number;Description\nACME.1;Other\nACME.3;Relay\n"),
        ("notes.csv", b"a;b\n1;2\n"),
        ("a.edz", &edz("ACME.2", 0)),
        ("again.edz", &edz("ACME.2", 0)),
    ]);
    let read = load(&bytes).unwrap();
    assert_eq!(numbers(&read), ["ACME.2", "ACME.1", "ACME.3"]);
    assert_eq!((read.parts[1].description.as_str(), read.parts[1].mounting_data.holes.len()), ("Terminal", 1), "the drilling pattern of the file beside it");
    assert_eq!(read.files.len(), 1);
}

#[test]
fn the_macro_beside_a_parts_xml_belongs_to_its_part() {
    let read = load(&zip(&[("part.xml", &part_xml("ACME.1", "")), ("macros/a.ema", MACRO)])).unwrap();
    assert_eq!(read.files.iter().map(|f| (f.part.as_str(), f.name.as_str())).collect::<Vec<_>>(), [("ACME.1", "a.ema")]);
}

#[test]
fn an_archive_without_parts_says_what_it_holds() {
    let error = load(&zip(&[("x/2006_3D.ema", MACRO), ("x/2006.ems", MACRO), ("info.pdf", b"%PDF")])).unwrap_err();
    assert!(error.contains("EPLAN macros") && error.contains("2006_3D.ema, 2006.ems.") && !error.contains("info.pdf"), "{error}");
    let names: Vec<String> = (0..7).map(|i| format!("{i}.pdf")).collect();
    let error = load(&zip(&names.iter().map(|n| (n.as_str(), &b"%PDF"[..])).collect::<Vec<_>>())).unwrap_err();
    assert!(error.ends_with("only: 0.pdf, 1.pdf, 2.pdf, 3.pdf, 4.pdf, …"), "{error}");
    let error = load(&zip(&[("notes.csv", b"a;b\n1;2\n")])).unwrap_err();
    assert!(error.starts_with("notes.csv: "), "{error}");
    // A ZIP archive in the archive is not opened.
    let inner = zip(&[("part.xml", &part_xml("ACME.1", ""))]);
    for name in ["inner.zip", "inner.edz"] {
        let error = load(&zip(&[(name, &inner)])).unwrap_err();
        assert!(error.contains("no parts data") && error.contains(name), "{error}");
    }
}

#[test]
fn a_damaged_file_in_the_archive_is_named() {
    let mut broken = edz("ACME.2", 0);
    broken.truncate(40);
    let error = load(&zip(&[("part.xml", &part_xml("ACME.1", "")), ("a.edz", &broken)])).unwrap_err();
    assert!(error.starts_with("a.edz: "), "{error}");
}

#[test]
fn a_bill_of_materials_makes_an_enclosure_package() {
    let bytes = zip(&[("CSV_article_list\\bill-of-material.csv", b"1360000;1;Pc(s.);AX Compact enclosure;4028177813168\n"), ("part.xml", &part_xml("ACME.1", ""))]);
    assert!(is_package(&bytes));
    assert_eq!(numbers(&load(&bytes).unwrap()), ["1360000"]);
}

#[test]
fn archives_over_the_limits_are_refused() {
    // The limit counts what the EDZ files in the archive unpack to, all together.
    let bytes = zip(&[("a.edz", &edz("ACME.1", 1 << 20)), ("b.edz", &edz("ACME.2", 1 << 20))]);
    assert!(bytes.len() < 1 << 16);
    let limited = |limit| read_with_limit(&bytes, None, &[], &BUILT_IN, limit);
    assert_eq!(limited(3 << 20).unwrap().parts.len(), 2);
    assert!(limited(3 << 19).unwrap_err().starts_with("b.edz: the EDZ archive unpacks to more than"));
    let large = zip(&[("part.xml", &vec![b' '; 1 << 20])]);
    assert!(read_with_limit(&large, None, &[], &BUILT_IN, 1 << 16).unwrap_err().contains("more than"));
    // An EDZ file written as ZIP archive keeps the limit too.
    let zipped = zip(&[("manifest.xml", b"<manifest/>"), ("items/partxml/a.xml", &part_xml("ACME.1", "")), ("padding.bin", &vec![0; 1 << 20])]);
    assert!(read_with_limit(&zip(&[("a.edz", &zipped)]), None, &[], &BUILT_IN, 1 << 19).unwrap_err().starts_with("a.edz: "));
    let names: Vec<String> = (0..=MAX_FILES).map(|i| format!("{i}.xml")).collect();
    let many = zip(&names.iter().map(|n| (n.as_str(), &b""[..])).collect::<Vec<_>>());
    assert!(load(&many).unwrap_err().contains("10000 files"));
}

#[test]
fn the_manufacturers_of_the_database_name_the_parts_of_every_file() {
    let mut makers = Manufacturers::default();
    makers.set(Some("SE"), "SE", "Sample Cables").unwrap();
    let xml = part_xml("SE.1", r#"P_ARTICLE_MANUFACTURER="SE""#);
    let maker = |edz: Result<Edz, String>| edz.unwrap().parts.remove(0).manufacturer;
    assert_eq!(maker(read(&zip(&[("part.xml", &xml)]), None, &[], &makers)), "Sample Cables");
    // The browser gives no path of the file.
    assert_eq!(maker(crate::folder::read_with_library(std::path::Path::new("part.xml"), &xml, &[], &makers)), "Sample Cables");
    let mut w = ArchiveWriter::new(std::io::Cursor::new(Vec::new())).unwrap();
    w.push_archive_entry(ArchiveEntry::new_file("items/partxml/a.part.xml"), Some(xml.as_slice())).unwrap();
    let edz = w.finish().unwrap().into_inner();
    assert_eq!(maker(crate::folder::read_with_library(std::path::Path::new("a.edz"), &edz, &[], &makers)), "Sample Cables");
    assert_eq!(maker(read(&zip(&[("a.edz", &edz)]), None, &[], &makers)), "Sample Cables");
    assert_eq!(maker(load(&zip(&[("part.xml", &xml)]))), "Schneider Electric");
}
