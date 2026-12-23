use super::*;

/// Two symbol libraries; `A247` of the records names a different library on purpose.
const EXPORT: &str = r#"<?xml version="1.0" encoding="utf-8" ?>
<EplanPxfRoot Name="Plant" Type="Project">
<ESymLib Name="LAMPS" ID="0"/>
<ESymLib Name="SWITCHES" ID="1"/>
<O76 A1="76/1" A1426="1"/>
<O46 A1="46/1"><P11 P15011="en_US@Lamps;"/>
<O20 A1="20/1" A241="LMP" A242="5" A247="1"><P11 P16011="en_US@Signal lamp;de_DE@Meldeleuchte;"/>
<O45 A1="45/1">
<S48x823 A861="1" A862="0/-4" A863="4"/>
<S48x823 A861="0" A862="0/4" A863="1"/>
<O31 A1="31/1" A531="0/4" A532="0/-4"/>
<O90 A1="90/1" A1661="-2/-2" A1662="2/2"/>
<S53x5 A771="20010"><O30 A511="-Tag"/></S53x5>
</O45>
<O45 A1="45/2">
<S48x823 A861="0" A862="-4/0" A863="8"/>
<S48x823 A861="1" A862="4/0" A863="2"/>
<O31 A1="31/2" A531="-4/0" A532="4/0"/>
</O45>
</O20>
<O20 A1="20/2" A241="EMPTY" A242="6" A247="1"/>
</O46>
<O46 A1="46/2">
<O20 A1="20/3" A241="NO" A242="5" A247="0"><O45 A1="45/3"><S48x823 A861="0" A862="0/2"/><S48x823 A861="1"/><O34 A1="34/1" A621="0/0;2/2;0/2" A623="0"/></O45></O20>
</O46>
</EplanPxfRoot>"#;

#[test]
fn a_project_export_is_known_by_its_root() {
    assert!(is_project_export(EXPORT));
    assert!(is_project_export("<EplanPxfRoot\n  Name=\"Plant\"\n  Type=\"Project\">"));
    assert!(!is_project_export(r#"<?xml version="1.0"?><EplanPxfRoot Name="Lamp" Type="WindowMacro"><O17/></EplanPxfRoot>"#));
    assert!(!is_project_export("<Article><Type>Project</Type></Article>"));
}

#[test]
fn the_export_of_one_symbol_library_is_read_as_that_library() {
    // EPLAN's Master data › Symbols › Export writes one library, named by its root, without the table.
    let esl = r#"<?xml version="1.0" encoding="utf-8" ?>
<EplanPxfRoot Name="LAMPS" Type="SymbolLibrary" Version="2022.0.17561">
<O46 A1="46/1"><O20 A1="20/1" A241="LMP" A242="5"><O45 A1="45/1"><S48x823 A861="0" A862="0/4" A863="1"/></O45></O20></O46>
</EplanPxfRoot>"#;
    assert!(is_definitions_export(esl) && !is_project_export(esl));
    assert!(is_definitions_export(EXPORT));
    assert!(!is_definitions_export(r#"<EplanPxfRoot Name="Lamp" Type="WindowMacro"><O17/></EplanPxfRoot>"#));
    let (defs, missing) = read(esl, &wanted("LAMPS/5").unwrap()).unwrap();
    assert!(missing.is_empty());
    assert_eq!(defs.iter().map(|d| (d.key.as_str(), d.library.as_str())).collect::<Vec<_>>(), [("user:eplan-lib:LAMPS:5:0", "LAMPS")]);
}

#[test]
fn the_libraries_are_the_blocks_in_the_order_of_the_table() {
    let (defs, missing) = read(EXPORT, &[]).unwrap();
    assert!(missing.is_empty());
    let keys: Vec<&str> = defs.iter().map(|d| d.key.as_str()).collect();
    assert_eq!(keys, ["user:eplan-lib:LAMPS:5:0", "user:eplan-lib:LAMPS:5:1", "user:eplan-lib:SWITCHES:5:0"]);
    let lamp = &defs[0];
    assert_eq!(lamp.name, "Signal lamp (LMP, A)");
    assert_eq!(lamp.library, "LAMPS");
    // Y down, in the order of the connection point indices, with their directions.
    assert_eq!(lamp.pins, [UserPin { pos: p(0., -4.), label: "1".into(), internal: false, ..Default::default() }, UserPin { pos: p(0., 4.), label: "2".into(), internal: false, ..Default::default() }]);
    assert_eq!(lamp.pin_directions.iter().map(|(i, d)| (*i, *d)).collect::<Vec<_>>(), [(0, 1), (1, 4)]);
    // The line and the circle; the property placement is left out.
    assert_eq!(lamp.prims.len(), 2);
    assert_eq!(lamp.prims[0], Prim::Line { a: p(0., -4.), b: p(0., 4.), dashed: false, color: None, width: 0.0 });
    assert_eq!(defs[1].pins.iter().map(|pin| pin.pos).collect::<Vec<_>>(), [p(-4., 0.), p(4., 0.)]);
    let switch = &defs[2];
    assert_eq!(switch.pins.iter().map(|pin| pin.pos).collect::<Vec<_>>(), [p(0., -2.), p(0., 0.)]);
    assert!(switch.pin_directions.is_empty());
    assert!(matches!(&switch.prims[0], Prim::Poly { closed: false, pts, .. } if pts.len() == 3));
    // A record after the last library belongs to none.
    let outside = EXPORT.replace("</EplanPxfRoot>", "<O20 A1=\"20/9\" A241=\"OUT\" A242=\"7\"><O45 A1=\"45/9\"/></O20>\n</EplanPxfRoot>");
    assert_eq!(read(&outside, &[]).unwrap().0.len(), 3);
    assert_eq!(read(&outside, &wanted("SWITCHES/7").unwrap()).unwrap().1, ["SWITCHES/7"]);
}

#[test]
fn only_the_wanted_symbols_are_read_and_the_others_named() {
    let wanted = wanted("LAMPS/5/1, SWITCHES/5, SWITCHES/9, LAMPS/6, LAMPS/5/7").unwrap();
    let (defs, missing) = read(EXPORT, &wanted).unwrap();
    assert_eq!(defs.iter().map(|d| d.key.as_str()).collect::<Vec<_>>(), ["user:eplan-lib:LAMPS:5:1", "user:eplan-lib:SWITCHES:5:0"]);
    assert_eq!(missing, ["SWITCHES/9", "LAMPS/6", "LAMPS/5/7"]);
    assert!(super::wanted("LAMPS").is_err());
    assert!(super::wanted("LAMPS/5/A").is_err());
    assert!(read("<EplanPxfRoot/>", &[]).is_err());
}

#[test]
fn a_library_without_its_block_is_refused_instead_of_shifting_the_others() {
    let extra = EXPORT.replace("<ESymLib Name=\"SWITCHES\" ID=\"1\"/>", "<ESymLib Name=\"SWITCHES\" ID=\"1\"/>\n<ESymLib Name=\"MOTORS\" ID=\"2\"/>");
    let error = read(&extra, &[]).unwrap_err();
    assert!(error.contains('3') && error.contains('2'), "{error}");
    // A block without attributes is a library block too.
    let bare = EXPORT.replace("<O46 A1=\"46/2\">", "<O46>");
    let keys: Vec<String> = read(&bare, &[]).unwrap().0.into_iter().map(|d| d.key).collect();
    assert_eq!(keys.last().map(String::as_str), Some("user:eplan-lib:SWITCHES:5:0"));
    assert!(read(&bare.replace("<O46>", ""), &[]).is_err());
}

#[test]
fn a_huge_connection_point_index_is_labelled_without_overflow() {
    let huge = EXPORT.replace("<S48x823 A861=\"1\" A862=\"0/-4\" A863=\"4\"/>", "<S48x823 A861=\"4294967295\" A862=\"0/-4\" A863=\"4\"/>");
    let (defs, _) = read(&huge, &wanted("LAMPS/5/0").unwrap()).unwrap();
    assert_eq!(defs[0].pins.iter().map(|pin| pin.label.as_str()).collect::<Vec<_>>(), ["1", "4294967296"]);
}

#[test]
fn a_read_definition_maps_the_placements_of_a_window_macro() {
    let (defs, _) = read(EXPORT, &[]).unwrap();
    let ema = r#"<EplanPxfRoot Name="Lamp" Type="WindowMacro">
<MacroVariant MacroFuncType="1" VariantId="0" ReferencePoint="0/0/0">
<ESymLib ID="7" Name="LAMPS"/><O4><O26>
<O17 A185="X1;X2" A1261="7" A1262="5" A1263="0"><S40x1201 A762="20/40"/></O17>
</O26></O4></MacroVariant></EplanPxfRoot>"#;
    let v = crate::symlib::ema::decode_with_library(ema, &defs).unwrap();
    assert!(v[0].unresolved.is_empty(), "{:?}", v[0].unresolved);
    assert_eq!(v[0].symbol.pins.iter().map(|pin| (pin.label.as_str(), pin.pos)).collect::<Vec<_>>(), [("X1", p(20., -44.)), ("X2", p(20., -36.))]);
}

#[test]
fn a_project_needs_the_masters_its_macros_miss_and_on_refresh_its_definitions() {
    let mut prj = crate::model::Project::default();
    for key in ["user:eplan-lib:LIB:A:12:3", "user:eplan-lib:LAMPS:5:x", "user:lamp"] {
        prj.symbols.push(UserSymbol { key: key.into(), ..Default::default() });
    }
    let unresolved = serde_json::json!({"symbol": {"key": "user:ema:m:1:0"}, "unresolved": [{"master": "SPECIAL/70/2"}, {"master": "LIB:A/12/3"}]});
    prj.parts.push(openecraft_parts::Part { number: "A.1".into(), eplan_variants: vec![unresolved.into()], ..Default::default() });
    let named = |l: &str, n: &str, v: usize| (l.to_string(), n.to_string(), Some(v));
    // The definitions the project has, drawn or corrected by hand, are kept unless asked
    // to be read again.
    assert_eq!(needed(&prj, false), [named("SPECIAL", "70", 2)]);
    assert_eq!(needed(&prj, true), [named("LIB:A", "12", 3), named("SPECIAL", "70", 2)]);
}
