use super::*;

#[test]
fn a_manufacturer_name_becomes_its_code() {
    assert_eq!(manufacturer_code("Phoenix Contact"), Some("PXC"));
    assert_eq!(manufacturer_code("Siemens"), Some("SIE"));
    assert_eq!(manufacturer_code("Weidmüller"), Some("WEI"));
    assert_eq!(manufacturer_code("Schneider electric"), Some("SE"));
    assert_eq!(manufacturer_code("wago"), Some("WAGO"));
    assert_eq!(manufacturer_code("PXC"), Some("PXC"));
    assert_eq!(manufacturer_code("Beckhoff"), None);
    assert_eq!(manufacturer_name("sie"), Some("Siemens"));
}

#[test]
fn codes_and_names_are_unique() {
    for (i, (c, n)) in MANUFACTURERS.iter().enumerate() {
        for (d, m) in &MANUFACTURERS[i + 1..] {
            assert_ne!(key(c), key(d));
            assert_ne!(key(n), key(m), "{n}");
        }
        assert_eq!(manufacturer_code(n), Some(*c));
    }
}

#[test]
fn electrical_values_are_written_one_way() {
    for (text, unit, want) in [
        ("24", 'V', "24 V"),
        ("24V", 'V', "24 V"),
        ("24 V", 'V', "24 V"),
        ("24V DC", 'V', "24 V DC"),
        ("DC 24V", 'V', "24 V DC"),
        ("24 V AC/DC", 'V', "24 V AC/DC"),
        ("0,6kV", 'V', "0.6 kV"),
        ("0.6/1kV", 'V', "0.6/1 kV"),
        ("230-480", 'V', "230–480 V"),
        ("0...250V", 'V', "0–250 V"),
        ("0…250V", 'V', "0–250 V"),
        ("120 mA", 'A', "120 mA"),
        ("3KW", 'W', "3KW"),
        ("3kW", 'W', "3 kW"),
        ("0", 'V', ""),
        ("", 'V', ""),
    ] {
        assert_eq!(electrical_value(text, unit), want, "{text}");
        assert_eq!(electrical_value(want, unit), want, "{want} again");
    }
}

#[test]
fn values_it_cannot_read_stay_as_they_are() {
    for text in ["3 x 230/400 V AC", "1,000 V", "3RT2015", "24DC-K", "≤ 0.2", "ACME 5"] {
        assert_eq!(electrical_value(text, 'V'), text);
    }
}

#[test]
fn single_pieces_are_one_quantity_unit() {
    for text in ["Piece", "piece", "Stück", "Stk.", "pcs"] {
        assert_eq!(quantity_unit(text), "Piece");
    }
    assert_eq!(quantity_unit("m"), "m");
}

#[test]
fn a_part_is_tidied_and_found_by_the_name_of_its_manufacturer() {
    let mut p = Part { manufacturer: "SIE".into(), supplier: "siemens".into(), voltage: "24".into(), quantity_unit: "Stück".into(), certificates: "IEC 62061\r\nIEC 61508\nUL: E1".into(), ..Default::default() };
    part(&mut p, &crate::BUILT_IN);
    assert_eq!((p.manufacturer.as_str(), p.supplier.as_str(), p.voltage.as_str(), p.quantity_unit.as_str()), ("Siemens", "Siemens", "24 V", "Piece"));
    assert_eq!(p.certificates, "IEC 62061\nIEC 61508\nUL: E1");
    assert!(p.matches_text("siemens") && p.matches_text("SIE"));
    let before = p.clone();
    part(&mut p, &crate::BUILT_IN);
    assert_eq!(p, before);
}

#[test]
fn the_manufacturer_codes_are_documented() {
    let docs = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/features/parts.md")).unwrap();
    for (code, name) in MANUFACTURERS {
        assert!(docs.contains(&format!("| `{code}` | {name} |")), "{code}");
    }
    for (alias, code) in ALIASES {
        assert!(docs.contains(&format!("| {alias} | `{code}` |")), "{alias}");
    }
}

#[test]
fn an_import_writes_the_name_the_catalogs_have() {
    let read = |maker: &str| {
        let mut p = Part { manufacturer: maker.into(), supplier: maker.into(), ..Default::default() };
        part(&mut p, &crate::BUILT_IN);
        assert_eq!(p.manufacturer, p.supplier);
        p.manufacturer
    };
    for (maker, name) in [("SIE", "Siemens"), ("sie", "Siemens"), ("Weidmueller", "Weidmüller"), ("JAN", "Janitza"), ("Janitza electronics", "Janitza"), ("SE", "Schneider Electric"), ("Beckhoff", "Beckhoff"), ("SIEX", "SIEX"), ("", "")] {
        assert_eq!(read(maker), name, "{maker}");
    }
}

#[test]
fn a_part_is_found_by_the_code_and_the_name() {
    for maker in ["PXC", "Phoenix Contact"] {
        let p = Part { number: "2904600".into(), manufacturer: maker.into(), ..Default::default() };
        assert!(p.matches_text("pxc") && p.matches_text("phoenix") && !p.matches_text("siemens"), "{maker}");
    }
}
