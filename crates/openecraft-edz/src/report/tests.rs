use super::*;
use openecraft_parts::{Mesh3d, Model2d, Prim2d};
use sevenz_rust2::{ArchiveEntry, ArchiveWriter};
use std::io::Cursor;

/// A 7-Zip archive with these files.
fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = ArchiveWriter::new(Cursor::new(Vec::new())).unwrap();
    for (name, data) in files {
        w.push_archive_entry(ArchiveEntry::new_file(name), Some(*data)).unwrap();
    }
    w.finish().unwrap().into_inner()
}

const MACRO_3D: &str = r#"<?xml version="1.0" encoding="utf-8" ?>
<EplanPxfRoot Name="Drive_3D" Type="WindowMacro" Version="2.8.12713" PxfVersion="1.23">
 <MacroVariant MacroFuncType="10" VariantId="0">
  <O161 A1="161/2"><Stream Id="62491"><![CDATA[#,1,1{33,2,16,1>{}{}9,4,0/0/0,1/0/0}]]></Stream></O161>
 </MacroVariant>
</EplanPxfRoot>"#;

fn no_front_views() -> FrontViews {
    Box::new(|_| None)
}

#[test]
fn the_kind_of_a_file_is_told_by_its_content() {
    assert_eq!(Kind::of(&archive(&[("manifest.xml", b"<manifest/>")])), Kind::Edz);
    let zip = |name: &str| {
        let mut zip = openecraft_core::zip::ZipWriter::new("2026-12-28");
        zip.add(name, b"x");
        zip.finish()
    };
    assert_eq!(Kind::of(&zip("CSV_article_list\\bill-of-material.csv")), Kind::Package);
    assert_eq!(Kind::of(&zip("part.xml")), Kind::Zip);
    assert_eq!(Kind::of(b"PK\x03\x04 damaged"), Kind::Zip);
    assert_eq!(Kind::of(b"<partsmanagement><part P_ARTICLE_PARTNR=\"A.1\"/></partsmanagement>"), Kind::EplanXml);
    assert_eq!(Kind::of(b"<?xml version=\"1.0\"?><BMECAT version=\"2005\"/>"), Kind::Bmecat);
    assert_eq!(Kind::of(b" [{\"number\":\"A.1\"}]"), Kind::Json);
    assert_eq!(Kind::of(b"number;description\nA.1;Relay"), Kind::Csv);
    // UTF-16 with a byte order mark is text.
    let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain("number;description".encode_utf16().flat_map(u16::to_le_bytes)).collect();
    assert_eq!(Kind::of(&utf16), Kind::Csv);
    assert_eq!(Kind::of(&[0x89, b'P', b'N', b'G', 0xFF, 0x00]), Kind::Unknown);
    assert_eq!(Kind::of(b""), Kind::Unknown);
}

#[test]
fn the_facts_of_a_part_list_what_it_got() {
    let mut part = Part { number: "A.1".into(), description: "Drive".into(), manufacturer: "A".into(), width: 90.0, height: 250.0, depth: 230.0, ..Default::default() };
    part.picture = "data".into();
    part.mounting_data.holes = vec![[6.0, 249.0], [6.0, 5.0]];
    part.model_3d = Some(Mesh3d { vertices: vec![[0.0; 3], [90.0, 0.0, 0.0], [0.0, 250.0, 230.0]], triangles: vec![[0, 1, 2]], colors: Vec::new() }.into());
    part.eplan_variants = vec![
        serde_json::json!({"function_type": 1, "symbol": {"key": "a"}, "variant_id": 0, "unresolved": [{"master": "LIB/7/0", "designations": ["1", "2"]}, {}, {"master": "LIB/8/0", "drawing_only": true}]}).into(),
        serde_json::json!({"function_type": 6, "symbol": {"key": "b"}}).into(),
        serde_json::json!({"source": "Drive_3D.ema", "error": "1 bodies of the 3D macro have no mesh this version reads"}).into(),
    ];
    let drawn: FrontViews = Box::new(|_| Some(Model2d { width: 90.0, height: 250.0, prims: vec![Prim2d::Line { a: [0.0, 0.0], b: [90.0, 250.0] }] }.into()));
    let facts = PartFacts::of(&part, Kind::Edz, &drawn);
    assert_eq!((facts.number.as_str(), facts.description.as_str()), ("A.1", "Drive"));
    assert_eq!(
        facts.items,
        [
            Item::Manufacturer("A".into()),
            Item::Size([90.0, 250.0, 230.0]),
            Item::Holes(2),
            Item::Picture,
            Item::Macro { representations: 2, schematic: 1 },
            Item::FrontView { elements: 1, from_macro: true },
            Item::Model { triangles: 1, size: [90.0, 250.0, 230.0] },
        ]
    );
    assert_eq!(facts.problems[0], Problem::Macro { file: "Drive_3D.ema".into(), error: "1 bodies of the 3D macro have no mesh this version reads".into() });
    assert_eq!(facts.items[1].text(), "Size: 90.0 × 250.0 × 230.0 mm");
    // Each designation is a connection, and so is a placement without one.
    assert_eq!(facts.problems[1].text(), "Connections of the EPLAN macro missing in its symbols: 3");
    let lines = |problem: &Problem| problem.missing().iter().map(Missing::text).collect::<Vec<_>>();
    assert_eq!(lines(&facts.problems[1]), ["1, 2 · LIB/7/0: the library symbol is not in the file", "the macro names no library symbol for it"]);
    assert_eq!(facts.problems[2].text(), "Symbols of the EPLAN macro without connections that are not drawn: 1");
    assert_eq!(lines(&facts.problems[2]), ["LIB/8/0: the library symbol is not in the file"]);
    assert_eq!(facts.problems.len(), 3);

    // A front view of its own counts as that; a part without models says so.
    part.model_2d = Some(Model2d { width: 90.0, height: 250.0, prims: vec![Prim2d::Line { a: [0.0, 0.0], b: [1.0, 1.0] }; 3] }.into());
    assert!(PartFacts::of(&part, Kind::Edz, &drawn).items.contains(&Item::FrontView { elements: 3, from_macro: false }));
    let plain = PartFacts::of(&Part { number: "B.1".into(), ..Default::default() }, Kind::Csv, &no_front_views());
    assert_eq!(plain.items, [Item::NoFrontView, Item::NoModel]);
    assert!(plain.items.iter().all(Item::missing) && plain.problems.is_empty());
}

#[test]
fn the_facts_count_accessories_required_ones_and_components() {
    let part = Part {
        number: "A.2".into(),
        accessories: vec!["A.SUP".into(), "A.AUX".into()],
        required_accessories: vec!["A.SUP".into()],
        components: vec![openecraft_parts::Component { number: "A.C".into(), quantity: 2.0 }],
        ..Default::default()
    };
    let facts = PartFacts::of(&part, Kind::EplanXml, &no_front_views());
    assert_eq!(facts.items[2..], [Item::Accessories(2), Item::RequiredAccessories(1), Item::Components(1)]);
    assert_eq!(Item::RequiredAccessories(1).text(), "Required accessories: 1");
    // Without required ones there is no line for them.
    let optional = Part { required_accessories: Vec::new(), ..part };
    assert!(!PartFacts::of(&optional, Kind::EplanXml, &no_front_views()).items.iter().any(|i| matches!(i, Item::RequiredAccessories(_))));
}

#[test]
fn a_macro_the_file_lacks_is_a_problem_of_eplan_data_only() {
    let part = Part { number: "A.1".into(), eplan_macro: r"$(MD_MACROS)\Vendor\A1.ema".into(), ..Default::default() };
    assert_eq!(PartFacts::of(&part, Kind::EplanXml, &no_front_views()).problems, [Problem::MacroMissing("A1.ema".into())]);
    assert!(PartFacts::of(&part, Kind::Json, &no_front_views()).problems.is_empty());
}

#[test]
fn the_details_of_an_archive_list_its_files_and_macros() {
    let manifest = b"<manifest version=\"2.0\"><packages><package type=\"part\" key=\"A.1\"/></packages></manifest>";
    let bytes = archive(&[("manifest.xml", manifest), ("items/macro/Vendor/Drive_3D.ema", MACRO_3D.as_bytes()), ("items/partxml/A.1.part.xml", b"<partsmanagement/>")]);
    let source = Source::read(r"C:\Users\someone\Downloads\Drive.edz", &bytes);
    assert_eq!((source.name.as_str(), source.size, source.kind), ("Drive.edz", bytes.len(), Kind::Edz));
    let d = &source.details;
    assert!(!d.contains("someone"), "the folders of the file are not told: {d}");
    assert!(d.contains(&format!("- File: `Drive.edz`, {} bytes, EDZ archive (7-Zip)", bytes.len())), "{d}");
    assert!(d.contains("#### Archive: 3 files"), "{d}");
    // The macro: who wrote it, its representations and how its mesh begins.
    assert!(d.contains("`items/macro/Vendor/Drive_3D.ema`") && d.contains("WindowMacro, EPLAN 2.8.12713, representations 10, meshes `#,1,1{33,2,16,1`"), "{d}");
    assert!(d.contains("#### manifest.xml\n```xml\n<manifest version=\"2.0\">"), "{d}");
}

#[test]
fn the_details_of_other_files_tell_how_they_begin() {
    let csv = Source::read("parts.csv", "number;description\nA.1;Relay `K1`\n".as_bytes());
    assert!(csv.details.contains("- File: `parts.csv`, 34 bytes, CSV\n- Lines: 2\n- Starts with: `number;description A.1;Relay 'K1' `"), "{}", csv.details);
    let unknown = Source::read("", &[0x89, b'P', b'N', b'G', 0xFF]);
    assert!(unknown.details.contains("`(no name)`") && unknown.details.contains("- Starts with the bytes: 89 50 4E 47 FF"), "{}", unknown.details);
    // An archive that cannot be unpacked says why.
    let mut broken = archive(&[("manifest.xml", b"<manifest/>")]);
    broken.truncate(20);
    assert!(Source::read("broken.edz", &broken).details.contains("- Archive: not a readable EDZ archive"));
}

#[test]
fn a_failed_import_becomes_a_bug_report() {
    let source = Source::read("parts.csv", b"number\nA.1");
    let report = Report::failed(source, "the file has no column with part numbers".into());
    assert!(report.reportable() && report.with_problems() == 0);
    let issue = report.issue();
    assert_eq!(issue.title, "Parts import failed: the file has no column with part numbers");
    assert_eq!(issue.what, "Importing `parts.csv` as parts failed: the file has no column with part numbers");
    assert!(issue.steps.contains("Choose `parts.csv`"));
    assert!(issue.details.starts_with("\n### Parts import\n") && issue.details.ends_with("- Result: failed: the file has no column with part numbers\n"), "{}", issue.details);
}

#[test]
fn an_incomplete_import_reports_its_problems_in_english() {
    let problem = Problem::Macro { file: "Drive_3D.ema".into(), error: "no mesh".into() };
    let parts = vec![
        PartFacts { number: "A.1".into(), items: vec![Item::Picture], ..Default::default() },
        PartFacts { number: "A.2".into(), items: vec![Item::NoModel], problems: vec![problem], ..Default::default() },
    ];
    let report = Report { source: Source::read("", b"number\nA.1"), outcome: Ok(parts), merged: 1 };
    assert_eq!(report.with_problems(), 1);
    assert!(report.reportable());
    // Also when the user works in another language.
    let issue = with_lang(Lang::De, || report.issue());
    assert_eq!(issue.title, "Parts import incomplete: The macro Drive_3D.ema was not read completely: no mesh");
    assert!(issue.what.starts_with("Importing a parts file as parts left something out"));
    let d = &issue.details;
    assert!(d.contains("- Result: 2 parts, 1 merged into known parts, 1 with problems"), "{d}");
    // The part with the problem comes first.
    let (second, first) = (d.find("#### Part `A.1`").unwrap(), d.find("#### Part `A.2`").unwrap());
    assert!(first < second && d.contains("- No 3D model: a box of the mounting dimensions is drawn\n- Problem: The macro Drive_3D.ema"), "{d}");

    // Nothing to report when all was read.
    let fine = Report { source: Source::read("", b"x"), outcome: Ok(vec![PartFacts::default()]), merged: 0 };
    assert!(!fine.reportable());
}

/// A breaker as a window macro: a device connection point the reader knows, the three poles
/// as one library symbol, `extra` functions.
fn breaker(extra: &str) -> String {
    format!(
        r#"<EplanPxfRoot Name="Breaker" Type="WindowMacro" Version="2.2.6338">
 <MacroVariant MacroFuncType="1" VariantId="0" ReferencePoint="0/0/0">
  <ESymLib ID="0" Name="SPECIAL"/><ESymLib ID="1" Name="IEC_symbol"/><O4><O26>
   <O17 A1="17/1" A1261="0" A1262="17" A1263="0" A185="U1"><S61x183 A1061="1"/></O17>
   <O17 A1="17/2" A1261="1" A1262="77" A1263="0" A1381="200" A1382="5" A1383="1" A185="1;2;3;4;5;6"><P11 P20006="-Q1"/><S61x183 A1061="1"/><S40x1201 A762="20/0"/></O17>
   {extra}
  </O26></O4>
 </MacroVariant>
</EplanPxfRoot>"#
    )
}

#[test]
fn a_bug_report_names_the_connections_of_a_macro_that_are_missing_and_why() {
    let facts = |macro_text: &str, mappings: &[openecraft_core::symlib::UserSymbol]| {
        let variants = openecraft_core::symlib::ema::decode_with_library(macro_text, mappings).unwrap();
        let part = Part { number: "A.1".into(), eplan_variants: variants.iter().map(|v| serde_json::json!(v).into()).collect(), ..Default::default() };
        PartFacts::of(&part, Kind::Edz, &no_front_views())
    };
    let report = |facts: PartFacts| Report { source: Source::read("Breaker.edz", b""), outcome: Ok(vec![facts]), merged: 0 };
    let incomplete = facts(&breaker(""), &[]);
    assert_eq!(incomplete.problems[0].missing()[0].text(), "-Q1 · 1, 2, 3, 4, 5, 6 · IEC_symbol/77/0: the library symbol is not in the file");
    let issue = with_lang(Lang::De, || report(incomplete).issue());
    assert_eq!(issue.title, "Parts import incomplete: Connections of the EPLAN macro missing in its symbols: 6");
    let line = "- Problem: Connections of the EPLAN macro missing in its symbols: 6\n  - representation 1/0, O17, device `-Q1`, points `1, 2, 3, 4, 5, 6`, symbol `IEC_symbol/77/0`, function `200/5/1`: function master or pin layout unavailable\n";
    assert!(issue.details.contains(line), "{}", issue.details);

    // A function without a connection point misses none: only its symbol is not drawn.
    let shaft = r#"<O17 A1="17/3" A1261="1" A1262="78" A1263="0" A1381="200"><S61x183 A1061="0" A1063="0"/></O17>"#;
    let problems = facts(&breaker(shaft), &[]).problems;
    assert_eq!(problems.iter().map(|p| p.missing().len()).collect::<Vec<_>>(), [1, 1]);
    assert_eq!(problems[1].text(), "Symbols of the EPLAN macro without connections that are not drawn: 1");

    // A definition of the symbol gives all connections; one with other points says so.
    let definition = |points: usize| openecraft_core::symlib::UserSymbol { key: "user:eplan-lib:IEC_symbol:77:0".into(), pins: vec![Default::default(); points], ..Default::default() };
    assert!(facts(&breaker(""), &[definition(6)]).problems.is_empty());
    let other = facts(&breaker(""), &[definition(4)]).problems;
    assert!(other[0].missing()[0].text().ends_with("the definition of the library symbol has other connection points"), "{other:?}");
}

#[test]
fn a_bug_report_lists_the_first_missing_connections_of_many() {
    let problem = Problem::Unresolved(vec![Missing { representation: "1/0".into(), ..Default::default() }; 33]);
    let part = PartFacts { number: "A.1".into(), problems: vec![problem], ..Default::default() };
    let details = Report { source: Source::read("", b"x"), outcome: Ok(vec![part]), merged: 0 }.issue().details;
    assert_eq!(details.matches("  - representation 1/0").count(), 30);
    assert!(details.contains("  - … and 3 more\n"), "{details}");
}

/// A breaker as a vendor's macro draws it, in two representations numbered differently: the
/// three poles as one library symbol, two current transformers with unnamed points inside it.
fn breaker_with_transformers() -> String {
    let view = |variant: u32| {
        let device = format!(r#"<P150 P20013="Q" P20014="{}"/>"#, variant + 1);
        let transformer = |x: u32| {
            format!(r#"<O17 A1="17/{variant}{x}" A1261="1" A1262="55" A1263="0" A1381="1202" A1382="1" A1383="1" A185=";">{device}<S61x183 A1061="1"/><S40x1201 A762="{x}/-32"/></O17>"#)
        };
        format!(
            r#"<MacroVariant MacroFuncType="1" VariantId="{variant}" ReferencePoint="0/0/0"><ESymLib ID="1" Name="IEC_symbol"/><O4><O26>{}{}
<O17 A1261="1" A1262="77" A1263="0" A1381="506" A1382="3" A1383="1" A185="1;2;3;4;5;6">{device}<S61x183 A1061="1"/></O17></O26></O4></MacroVariant>"#,
            transformer(0),
            transformer(8)
        )
    };
    format!(r#"<EplanPxfRoot Name="Breaker" Type="WindowMacro">{}{}</EplanPxfRoot>"#, view(0), view(1))
}

#[test]
fn a_connection_missing_in_several_representations_is_told_once() {
    use openecraft_core::symlib::{ema, UserSymbol};
    let part = |mappings: &[UserSymbol]| {
        let variants = ema::decode_with_library(&breaker_with_transformers(), mappings).unwrap();
        Part { number: "A.1".into(), eplan_variants: variants.iter().map(|v| serde_json::json!(v).into()).collect(), ..Default::default() }
    };
    let facts = PartFacts::of(&part(&[]), Kind::Edz, &no_front_views());
    let [problem] = &facts.problems[..] else { panic!("{:?}", facts.problems) };
    // Six poles and two points of each transformer; the same symbol twice in one representation is two.
    assert_eq!(problem.text(), "Connections of the EPLAN macro missing in its symbols: 10");
    let unnamed = "IEC_symbol/55/0 (connection points without designation: 2): the library symbol is not in the file";
    assert_eq!(problem.missing().iter().map(Missing::text).collect::<Vec<_>>(), ["1, 2, 3, 4, 5, 6 · IEC_symbol/77/0: the library symbol is not in the file", unnamed, unnamed]);
    assert!(problem.missing().iter().all(|m| m.representation == "1/0, 1/1"));
    let details = Report { source: Source::read("", b"x"), outcome: Ok(vec![facts]), merged: 0 }.issue().details;
    assert!(details.contains("  - representation 1/0, 1/1, O17, points without designation `2`, symbol `IEC_symbol/55/0`, function `1202/1/1`: "), "{details}");

    // An export of the symbol library gives them all, each pole named once.
    let points = |n: u32| (0..n).map(|i| format!(r#"<S48x823 A861="{i}" A862="{}/{}"/>"#, i / 2 * 8, i % 2 * 8)).collect::<String>();
    let symbol = |number: u32, n: u32| format!(r#"<O20 A1="20/{number}" A241="S{number}" A242="{number}"><O45 A1="45/{number}">{}</O45></O20>"#, points(n));
    let export = format!(r#"<EplanPxfRoot Name="IEC_symbol" Type="SymbolLibrary"><O46 A1="46/1">{}{}</O46></EplanPxfRoot>"#, symbol(55, 2), symbol(77, 6));
    let complete = part(&ema::definitions::read(&export, &[]).unwrap().0);
    assert!(PartFacts::of(&complete, Kind::Edz, &no_front_views()).problems.is_empty());
    for v in &complete.eplan_variants {
        let labels: Vec<&str> = v["symbol"]["pins"].as_array().unwrap().iter().map(|pin| pin["label"].as_str().unwrap_or_default()).collect();
        assert_eq!(labels, ["", "", "", "", "1", "2", "3", "4", "5", "6"]);
    }
}
