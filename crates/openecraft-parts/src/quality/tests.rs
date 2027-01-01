use super::*;
use crate::portal::Attachment;

fn good() -> Part {
    Part {
        number: "ACME.1".into(),
        description: "Contactor".into(),
        manufacturer: "ACME".into(),
        licence: "Datasheet of ACME".into(),
        order_number: "1".into(),
        type_number: "1".into(),
        voltage: "230V/400 V AC".into(),
        current: "9 A".into(),
        power: "4 kW".into(),
        width: 45.0,
        datasheet: "https://example.com/1.pdf".into(),
        ..Default::default()
    }
}

fn numbered(number: &str) -> Part {
    let rest = number.split_once('.').map(|(_, rest)| rest).unwrap_or(number);
    Part { number: number.into(), order_number: rest.into(), type_number: rest.into(), ..good() }
}

fn one(part: Part, text: &str) {
    let found = problems(&part, &["ACME".into()], true);
    assert!(found.len() == 1 && found[0].contains(text), "{text}: {found:?}");
}

fn has(part: Part, text: &str) {
    let found = problems(&part, &["ACME".into()], true);
    assert!(found.iter().any(|f| f.contains(text)), "{text}: {found:?}");
}

#[test]
fn a_complete_part_passes() {
    assert_eq!(problems(&good(), &[], true), Vec::<String>::new());
    assert_eq!(problems(&good(), &["ACME".into(), "Acme".into()], true), Vec::<String>::new());
    // Texts without a number and values left empty are fine.
    let part = Part { voltage: String::new(), current: "see datasheet".into(), power: String::new(), datasheet: String::new(), ..good() };
    assert_eq!(problems(&part, &[], true), Vec::<String>::new());
}

#[test]
fn required_fields_are_missed() {
    one(Part { description: " ".into(), ..good() }, "description");
    one(Part { manufacturer: String::new(), ..good() }, "manufacturer");
    one(Part { licence: String::new(), ..good() }, "licence or source");
}

#[test]
fn only_shared_parts_need_a_licence() {
    let own = Part { licence: String::new(), ..good() };
    assert_eq!(problems(&own, &[], false), Vec::<String>::new());
    assert_eq!(check_parts(std::slice::from_ref(&own), false), Vec::new());
    assert_eq!(check_parts(&[own], true).len(), 1);
    // The other checks hold for every part.
    assert_eq!(problems(&Part { description: String::new(), ..good() }, &[], false).len(), 1);
}

#[test]
fn a_manufacturer_has_one_spelling() {
    one(Part { manufacturer: "Acme".into(), ..good() }, "spelled 'ACME'");
    one(Part { manufacturer: "ACME ".into(), ..good() }, "spelled 'ACME'");
}

#[test]
fn values_need_plausible_numbers_and_units() {
    one(Part { width: -1.0, ..good() }, "width");
    one(Part { height: f32::NAN, ..good() }, "height");
    one(Part { weight: 1e9, ..good() }, "weight");
    one(Part { price: f32::INFINITY, ..good() }, "price");
    one(Part { voltage: "24".into(), ..good() }, "voltage");
    one(Part { current: "AC 230 V".into(), ..good() }, "current");
    one(Part { power: "35 A".into(), ..good() }, "power");
    // Units of the bundled catalogs: a switch for inductive loads, a PV module, a storage.
    let part = Part { current: "10 AX".into(), power: "405 Wp".into(), ..good() };
    assert_eq!(problems(&part, &[], true), Vec::<String>::new());
    assert_eq!(problems(&Part { power: "4.8 kWh".into(), ..good() }, &[], true), Vec::<String>::new());
}

#[test]
fn an_archive_address_is_an_http_url() {
    const WAYBACK: &str = "https://web.archive.org/web/20261223194350/https://pim.galco.com/Manufacturer/Thomas%20&%20Betts/TechDocument/Catalog%20Page/fittings_condcable_ranger_cp.pdf";
    let ok = Part { links: vec![crate::PartLink::new(crate::LinkKind::Datasheet, "https://example.com/1.pdf").archived(WAYBACK)], ..good() };
    assert_eq!(problems(&ok, &[], true), Vec::<String>::new());
    assert_eq!(check_parts(std::slice::from_ref(&ok), true), Vec::new());
    for bad in ["javascript:alert(1)", "ftp://example.com/a.pdf", "https://example.com/a b", "not-a-url"] {
        one(Part { links: vec![crate::PartLink::new(crate::LinkKind::Datasheet, "https://example.com/1.pdf").archived(bad)], ..good() }, "archive address");
        let found = check_parts(&[Part { links: vec![crate::PartLink::new(crate::LinkKind::Datasheet, "https://example.com/1.pdf").archived(bad)], ..good() }], true);
        assert!(found.iter().any(|(_, f)| f.check == "part" && f.message.contains("archive address")), "{bad}: {found:?}");
    }
}

#[test]
fn a_datasheet_is_an_address_or_a_file_of_the_part() {
    let part = Part { datasheet: "1.pdf".into(), ..good() };
    one(part.clone(), "datasheet");
    let attached = Part { attachments: vec![Attachment { name: "1.pdf".into(), ..Default::default() }], ..part };
    assert_eq!(problems(&attached, &[], true), Vec::<String>::new());
}

fn checks(parts: &[Part]) -> Vec<(usize, &'static str, Severity)> {
    check_parts(parts, true).into_iter().map(|(i, f)| (i, f.check, f.severity)).collect()
}

#[test]
fn a_set_of_good_parts_passes() {
    assert_eq!(check_parts(&[good(), numbered("ACME.2")], true), Vec::new());
}

#[test]
fn numbers_given_twice_or_in_another_case_are_errors() {
    let parts = [good(), good(), Part { number: "acme.1".into(), ..good() }];
    assert_eq!(checks(&parts), vec![(1, "duplicate", Severity::Error), (2, "number_case", Severity::Error)]);
}

/// Manufacturer numbers that hold `/`, `\`, a leading or trailing `/`, `//` or `.` / `..`.
const KEPT_NUMBERS: &[&str] = &[
    "TB.LNPG/M63",
    "TB.LNPB/M63",
    "ASS.A-MCSSP-80200/G",
    "ETN.FAZ-B5/1-NA",
    "ALPHA.1181/15C",
    "FAN.R-2000iC/210F",
    "LUE.A3321/004",
    "WAGO.750-306/000-005",
    "PXC.0825670:/",
    "PXC.IBS RBC-T/",
    "PXC.SAC-4P-M12MS-M8FS SH BK/.../.",
    "PXC.SAC-3P-M12Y-2XM12FR-2LB/.../..",
    "TB.A//B",
    "TB.A\\B",
    "/TB.X",
];

#[test]
fn a_slash_in_the_part_number_is_kept() {
    for number in KEPT_NUMBERS {
        assert!(number_problems(number).is_empty(), "{number}");
        let part = numbered(number);
        assert_eq!(problems(&part, &[], true), Vec::<String>::new(), "{number}");
        assert_eq!(check_parts(std::slice::from_ref(&part), true), Vec::new(), "{number}");
        let stem = crate::part_file::stem(number);
        let parts: Vec<&str> = stem.split('/').collect();
        assert_eq!(parts.len(), 2, "{number}: {stem}");
        for name in parts {
            assert!(!name.is_empty() && name != "." && name != "..", "{number}: {stem}");
            assert!(!name.contains('\\') && !name.ends_with('.') && !name.ends_with(' '), "{number}: {stem}");
        }
    }
    // Two numbers that differ by `/` versus another character keep two files.
    let parts = [numbered("TB.LNPG/M63"), numbered("TB.LNPG_M63"), numbered("TB.LNPG%2FM63")];
    assert_eq!(check_parts(&parts, true), Vec::new());
}

/// Real manufacturer parts whose numbers, order numbers or type numbers hold `/`, `:` or `.`.
fn example(number: &str, manufacturer: &str, order_number: &str, type_number: &str, description: &str) -> Part {
    Part {
        number: number.into(),
        manufacturer: manufacturer.into(),
        order_number: order_number.into(),
        type_number: type_number.into(),
        description: description.into(),
        ..good()
    }
}

fn manufacturer_examples() -> [Part; 6] {
    [
        example("PXC.0825670", "Phoenix Contact", "0825670", "SD-WMS 3 (SY)R YE", "Wire marking tag"),
        example("PXC.0825670:/", "Phoenix Contact", "0825670:/", "SD-WMS 3 (SY)R YE:/", "Wire marking tag labelled /"),
        example("FES.5111184", "Festo", "5111184", "CMMT-AS-...-3A-...", "Servo drive"),
        example("HAR.09140060313", "HARTING", "09140060313", "Han-Modular hinged frame 6B a..b", "Hinged frame"),
        example("RIT.3584000", "Rittal", "3584000", "SV 3584.000", "Copper busbar"),
        example("SLZ.10.01.29.00396", "Schmalz", "10.01.29.00396", "SNGi-AE 10 1.2 V 10 IOL", "Electric needle gripper"),
    ]
}

#[test]
fn real_manufacturer_numbers_keep_special_characters_and_dots() {
    let parts = manufacturer_examples();
    for part in &parts {
        let (prefix, order) = part.number.split_once('.').unwrap();
        assert!(!prefix.is_empty() && order == part.order_number, "{}", part.number);
        assert!(!part.order_number.is_empty() && !part.type_number.is_empty(), "{}", part.number);
        assert!(number_problems(&part.number).is_empty(), "{}", part.number);
        assert_eq!(problems(part, &[], true), Vec::<String>::new(), "{}", part.number);
        assert_eq!(consistency(part, true, &BUILT_IN), Vec::new(), "{}", part.number);
        assert_eq!(check_parts(std::slice::from_ref(part), true), Vec::new(), "{}", part.number);
        let stem = crate::part_file::stem(&part.number);
        let names: Vec<&str> = stem.split('/').collect();
        assert_eq!(names.len(), 2, "{}: {stem}", part.number);
        for name in names {
            assert!(!name.is_empty() && name != "." && name != "..", "{}: {stem}", part.number);
            assert!(!name.contains('\\') && !name.ends_with('.') && !name.ends_with(' '), "{}: {stem}", part.number);
        }
    }
    // Phoenix Contact 0825670 and 0825670:/ are two products, told apart only by `:/`.
    assert_eq!(parts[0].number, "PXC.0825670");
    assert_eq!(parts[1].number, "PXC.0825670:/");
    assert_ne!(crate::part_file::stem(&parts[0].number), crate::part_file::stem(&parts[1].number));
    assert_eq!(parts[2].type_number.matches('.').count(), 6, "{}", parts[2].type_number);
    assert!(parts[2].type_number.contains("..."));
    assert_eq!(parts[3].type_number.matches('.').count(), 2, "{}", parts[3].type_number);
    assert!(parts[3].type_number.contains(".."));
    assert_eq!(parts[4].type_number.matches('.').count(), 1, "{}", parts[4].type_number);
    assert!(parts[5].order_number.matches('.').count() > 1, "{}", parts[5].order_number);
    assert_eq!(check_parts(&parts, true), Vec::new());
    assert!(!checks(&parts).iter().any(|(_, check, _)| *check == "file_clash"));
}

#[test]
fn a_malformed_part_number_is_an_error() {
    let missing = problems(&Part { number: String::new(), ..good() }, &[], true);
    assert!(missing.iter().any(|f| f.contains("part number is missing")), "{missing:?}");
    let blank = problems(&Part { number: "   ".into(), ..good() }, &[], true);
    assert!(blank.iter().any(|f| f.contains("part number is missing")), "{blank:?}");
    for (number, text) in [(".", "dots only"), ("..", "dots only"), ("TB.LNPG/\nM63", "control character"), (" TB.LNPG/M63", "blanks"), ("TB.LNPG/M63 ", "blanks")] {
        let found = problems(&Part { number: number.into(), ..good() }, &[], true);
        assert!(found.iter().any(|f| f.contains(text)), "{number:?}: {found:?}");
        assert!(!number_problems(number).is_empty(), "{number:?}");
    }
    // Two dots inside a segment stay allowed, as they were.
    assert!(number_problems("SIE..A1").is_empty());
}

#[test]
fn two_numbers_that_would_share_a_file_are_an_error() {
    // Distinct numbers keep distinct files under the percent-encoding of the stem.
    let numbers = ["ACME.A/B", "ACME.A_B", "ACME.A%2FB", "TB.LNPG/M63", "WAGO.750-306/000-005", "TB.A\\B", "TB.A%5CB"];
    let stems: std::collections::BTreeSet<String> = numbers.iter().map(|n| crate::part_file::stem(n).to_lowercase()).collect();
    assert_eq!(stems.len(), numbers.len(), "{stems:?}");
    // A clash of the 32-bit hash of two different numbers is reported. Long numbers
    // share the truncated rest, so only those 32 bits keep their files apart.
    let mut seen = std::collections::BTreeMap::new();
    let mut clash = None;
    let pad = "A".repeat(crate::part_file::MAX_REST);
    for i in 0..250_000 {
        let number = format!("X.{pad}{i}");
        let file = crate::part_file::stem(&number).to_lowercase();
        if let Some(first) = seen.insert(file, number.clone()) {
            clash = Some((first, number));
            break;
        }
    }
    let (first, second) = clash.expect("two numbers of a 32-bit hash clash");
    let parts = [numbered(&first), numbered(&second)];
    assert_eq!(checks(&parts), vec![(1, "file_clash", Severity::Error)]);
}

#[test]
fn a_manufacturer_is_spelled_as_its_code_or_as_most_parts_of_the_set() {
    // #1071: the bundled Schneider catalog wrote `Schneider electric`.
    let schneider = Part { number: "SE.1".into(), manufacturer: "Schneider electric".into(), ..good() };
    let found = check_parts(&[schneider], true);
    assert!(found.len() == 1 && found[0].1.message.contains("'Schneider Electric'"), "{found:?}");
    // A name no code has: the spelling of most parts.
    let parts = [good(), numbered("ACME.2"), Part { manufacturer: "Acme".into(), ..numbered("ACME.3") }];
    assert_eq!(checks(&parts), vec![(2, "part", Severity::Error)]);
}

#[test]
fn a_finding_keeps_its_text_and_values_to_be_translated() {
    let found = check_parts(&[good(), Part { width: -1.0, ..good() }], true);
    let texts: Vec<(&str, Vec<String>, String)> = found.into_iter().map(|(_, f)| (f.template, f.args, f.message)).collect();
    assert_eq!(texts, vec![(WIDTH, vec!["-1".to_string()], "the width -1 is not plausible".to_string()), (TWICE, vec!["ACME.1".to_string()], "the part number 'ACME.1' is given twice".to_string())]);
    assert!(texts.iter().all(|(text, ..)| TEXTS.contains(text)));
}

#[test]
fn a_current_far_above_power_over_voltage_is_a_warning() {
    // #1071: the Modicon M251 with its inrush current as its current.
    let plc = Part { voltage: "20,4…28,8 V".into(), current: "50 A".into(), power: "32,6…40,4 W".into(), ..good() };
    let found = check_parts(std::slice::from_ref(&plc), true);
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].1.check, found[0].1.severity), ("current_power", Severity::Warning));
    assert!(found[0].1.message.contains("about 2.0 A"), "{}", found[0].1.message);
    assert!(warnings(&Part { current: "1.7 A (inrush 50 A)".into(), ..plc.clone() }).is_empty());
    // Rated currents of contacts beside the power they switch, a power supply, an energy, units.
    for (voltage, current, power) in [
        ("24 V DC", "16 A (AC-3)", "7.5 kW / 400 V"),
        ("230 V AC / 24 V DC", "2.5 A", "60 W"),
        ("48 V DC (44.5 - 53.5 V)", "80 A", "4.8 kWh"),
        ("38.10 V (Voc)", "13.30 A (Isc)", "405 Wp"),
        ("24 V", "500 mA", "10 W"),
        ("24 V", "50 A", ""),
    ] {
        assert!(warnings(&Part { voltage: voltage.into(), current: current.into(), power: power.into(), ..good() }).is_empty(), "{current}");
    }
    assert_eq!(warnings(&Part { voltage: "24 V".into(), current: "5 kA".into(), power: "10 W".into(), ..good() }).len(), 1);
}

fn phoenix() -> Part {
    Part {
        number: "PXC.2904600".into(),
        manufacturer: "Phoenix Contact".into(),
        order_number: "2904600".into(),
        type_number: "QUINT4-PS/1AC/24DC/5".into(),
        ..good()
    }
}

#[test]
fn a_known_manufacturer_asks_for_its_code_in_the_part_number() {
    assert_eq!(problems(&phoenix(), &[], true), Vec::<String>::new());
    assert_eq!(problems(&Part { number: "pxc.2904600".into(), ..phoenix() }, &[], true), Vec::<String>::new());
    let found = problems(&Part { number: "SIE.2904600".into(), ..phoenix() }, &[], true);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("PXC") && found[0].contains("Phoenix Contact") && found[0].contains("PXC.2904600") && found[0].contains("SIE"), "{}", found[0]);
    let found = check_parts(&[Part { number: "SIE.2904600".into(), ..phoenix() }], true);
    assert_eq!((found[0].1.check, found[0].1.severity, found[0].1.template), ("part", Severity::Error, PREFIX_MISMATCH));
}

#[test]
fn a_present_order_number_is_the_suffix_of_the_part_number() {
    let found = problems(&Part { number: "PXC.QUINT4-PS/1AC/24DC/5".into(), ..phoenix() }, &[], true);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("PXC.2904600") && found[0].contains("type number") && found[0].contains("QUINT4-PS/1AC/24DC/5") && found[0].contains("order number"), "{}", found[0]);
    let found = problems(&Part { number: "PXC.OTHER".into(), ..phoenix() }, &[], true);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("PXC.2904600") && found[0].contains("OTHER") && found[0].contains("2904600"), "{}", found[0]);
    assert!(!found[0].contains("uses the type number"), "{}", found[0]);
}

#[test]
fn a_blank_order_number_is_an_error_for_shared_parts() {
    for order in ["", " "] {
        let part = Part { number: "PXC.QUINT4-PS/1AC/24DC/5".into(), order_number: order.into(), ..phoenix() };
        let found = problems(&part, &[], true);
        assert_eq!(found.len(), 1, "{order:?}: {found:?}");
        assert!(found[0].contains("order number is missing") && found[0].contains("PXC"), "{}", found[0]);
        let found = check_parts(std::slice::from_ref(&part), true);
        assert_eq!((found[0].1.check, found[0].1.severity, found[0].1.template), ("part", Severity::Error, MISSING_ORDER));
    }
}

#[test]
fn a_blank_type_number_is_an_error_for_shared_parts() {
    let part = Part { type_number: String::new(), ..phoenix() };
    let found = problems(&part, &[], true);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("type number is missing") && found[0].contains("2904600") && found[0].contains("product designation"), "{}", found[0]);
    let found = check_parts(&[part], true);
    assert_eq!((found[0].1.check, found[0].1.severity, found[0].1.template), ("part", Severity::Error, MISSING_TYPE));
    let part = Part { type_number: " ".into(), order_number: String::new(), ..phoenix() };
    let found = problems(&part, &[], true);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.iter().any(|f| f.contains("order number is missing")) && found.iter().any(|f| f.contains("type number is missing")), "{found:?}");
}

#[test]
fn incomplete_parts_of_ones_own_are_warnings() {
    let blank_order = Part { number: "PXC.QUINT4-PS/1AC/24DC/5".into(), order_number: String::new(), ..phoenix() };
    assert_eq!(problems(&blank_order, &[], false), Vec::<String>::new());
    let found = check_parts(std::slice::from_ref(&blank_order), false);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!((found[0].1.check, found[0].1.severity, found[0].1.template), ("part", Severity::Warning, MISSING_ORDER));
    let blank_type = Part { type_number: String::new(), ..phoenix() };
    assert_eq!(problems(&blank_type, &[], false), Vec::<String>::new());
    let found = check_parts(&[blank_type], false);
    assert_eq!((found[0].1.severity, found[0].1.template), (Severity::Warning, MISSING_TYPE));
    let mismatch = Part { number: "PXC.QUINT4-PS/1AC/24DC/5".into(), ..phoenix() };
    assert_eq!(problems(&mismatch, &[], false), Vec::<String>::new());
    let found = check_parts(&[mismatch], false);
    assert_eq!((found[0].1.severity, found[0].1.template), (Severity::Warning, ORDER_TYPE));
    // Shared catalogs still refuse the same part.
    assert!(!problems(&Part { number: "PXC.QUINT4-PS/1AC/24DC/5".into(), ..phoenix() }, &[], true).is_empty());
}

#[test]
fn an_unknown_manufacturer_keeps_its_own_prefix() {
    assert_eq!(problems(&good(), &[], true), Vec::<String>::new());
    let part = Part { number: "ACME.OTHER".into(), order_number: "1".into(), type_number: "OTHER".into(), ..good() };
    let found = problems(&part, &[], true);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("ACME.1") && found[0].contains("type number"), "{}", found[0]);
    let part = Part { manufacturer: "Beckhoff".into(), number: "BECK.CX5130".into(), order_number: "CX5130".into(), ..good() };
    assert_eq!(problems(&part, &[], true), Vec::<String>::new());
}

#[test]
fn a_part_number_without_a_dot_needs_the_prefix_and_the_order_number() {
    let found = problems(&Part { number: "2904600".into(), ..phoenix() }, &[], true);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("PXC.2904600") && found[0].contains("2904600"), "{}", found[0]);
    let found = problems(&Part { number: "QUINT4-PS/1AC/24DC/5".into(), ..phoenix() }, &[], true);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("PXC.2904600") && found[0].contains("type number"), "{}", found[0]);
    let part = Part { number: "2904600".into(), order_number: String::new(), ..phoenix() };
    let found = problems(&part, &[], true);
    assert!(found.iter().any(|f| f.contains("order number is missing")), "{found:?}");
}

/// The parts manager shows them beside the part, `check_parts` prints one for every part: why it is
/// so is in the documentation.
#[test]
fn the_findings_of_a_part_number_are_short() {
    for text in [PREFIX_MISMATCH, MISSING_ORDER, MISSING_TYPE, MISSING_TYPE_NO_ORDER, ORDER_TYPE, ORDER_MISMATCH, ORDER_NO_DOT_TYPE, ORDER_NO_DOT] {
        assert!(text.len() < 200, "{text}");
    }
}

fn source(value: &str) -> crate::PartSource {
    crate::PartSource { value: value.into(), source: "Specs".into(), url: "https://example.com/p".into(), retrieved: "2026-12-01".into(), ..Default::default() }
}

fn discrepancy(field: &str) -> crate::Discrepancy {
    crate::Discrepancy { field: field.into(), reason: "The specs table is kept.".into(), sources: vec![source("A"), source("B")] }
}

fn with_discrepancy(d: crate::Discrepancy) -> Part {
    Part { discrepancies: vec![d], ..good() }
}

#[test]
fn a_complete_discrepancy_passes() {
    let part = with_discrepancy(discrepancy("description"));
    assert_eq!(problems(&part, &[], true), Vec::<String>::new());
    assert_eq!(check_parts(std::slice::from_ref(&part), true), Vec::new());
    let nested = with_discrepancy(discrepancy("mounting_data.hole_thread"));
    assert_eq!(problems(&nested, &[], true), Vec::<String>::new());
}

#[test]
fn discrepancy_errors_keep_the_part_out() {
    one(with_discrepancy(crate::Discrepancy { field: String::new(), ..discrepancy("description") }), "no field");
    one(with_discrepancy(crate::Discrepancy { field: "  ".into(), ..discrepancy("description") }), "no field");
    has(with_discrepancy(crate::Discrepancy { field: "desc\nription".into(), ..discrepancy("description") }), "control character");
    one(with_discrepancy(discrepancy("not_a_field")), "no field of a part");
    let twice = Part { discrepancies: vec![discrepancy("description"), discrepancy("description")], ..good() };
    one(twice, "given twice");
    one(with_discrepancy(crate::Discrepancy { sources: Vec::new(), ..discrepancy("description") }), "no sources");
    one(with_discrepancy(crate::Discrepancy { sources: vec![source(" ")], ..discrepancy("description") }), "no value");
    one(with_discrepancy(crate::Discrepancy { sources: vec![crate::PartSource { value: "A\nB".into(), ..source("A") }], ..discrepancy("description") }), "control character");
    one(with_discrepancy(crate::Discrepancy { sources: vec![crate::PartSource { source: "Sp\tecs".into(), ..source("A") }], ..discrepancy("description") }), "control character");
    one(with_discrepancy(crate::Discrepancy { sources: vec![crate::PartSource { url: "ftp://example.com/a".into(), ..source("A") }], ..discrepancy("description") }), "source address");
    one(with_discrepancy(crate::Discrepancy { sources: vec![crate::PartSource { archive_url: Some("javascript:alert(1)".into()), ..source("A") }], ..discrepancy("description") }), "source address");
    let long = format!("https://example.com/{}", "a".repeat(crate::MAX_LINK_LEN));
    one(with_discrepancy(crate::Discrepancy { sources: vec![crate::PartSource { url: long, ..source("A") }], ..discrepancy("description") }), "longer than");
    let many = Part { discrepancies: (0..65).map(|_| discrepancy("description")).collect(), ..good() };
    has(many, "more than 64 discrepancies");
    let sources = crate::Discrepancy { sources: (0..65).map(|i| source(&format!("v{i}"))).collect(), ..discrepancy("description") };
    one(with_discrepancy(sources), "more than 64 sources");
    for part in [
        with_discrepancy(crate::Discrepancy { field: String::new(), ..discrepancy("description") }),
        with_discrepancy(discrepancy("not_a_field")),
        with_discrepancy(crate::Discrepancy { sources: Vec::new(), ..discrepancy("description") }),
    ] {
        assert!(check_parts(std::slice::from_ref(&part), true).iter().any(|(_, f)| f.check == "part" && f.severity == Severity::Error));
    }
}

#[test]
fn discrepancy_warnings_are_reported() {
    let no_reason = with_discrepancy(crate::Discrepancy { reason: "  ".into(), ..discrepancy("description") });
    assert_eq!(problems(&no_reason, &[], true), Vec::<String>::new());
    let found = check_parts(std::slice::from_ref(&no_reason), true);
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].1.check, found[0].1.severity), ("part", Severity::Warning));
    assert!(found[0].1.message.contains("no reason"), "{}", found[0].1.message);
    assert!(warnings(&no_reason).iter().any(|w| w.contains("no reason")));

    let bad_date = with_discrepancy(crate::Discrepancy { sources: vec![crate::PartSource { retrieved: "01.12.2026".into(), ..source("A") }], ..discrepancy("description") });
    assert_eq!(problems(&bad_date, &[], true), Vec::<String>::new());
    let found = check_parts(std::slice::from_ref(&bad_date), true);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1.severity, Severity::Warning);
    assert!(found[0].1.message.contains("YYYY-MM-DD"), "{}", found[0].1.message);
}

#[test]
fn discrepancy_texts_are_listed() {
    for text in [DISCREPANCY_FIELD, DISCREPANCY_FIELD_CONTROL, DISCREPANCY_FIELD_UNKNOWN, DISCREPANCY_FIELD_TWICE, DISCREPANCY_SOURCES, DISCREPANCY_VALUE, DISCREPANCY_VALUE_CONTROL, DISCREPANCY_SOURCE_CONTROL, DISCREPANCY_URL, DISCREPANCY_URL_LEN, DISCREPANCY_MANY, DISCREPANCY_SOURCES_MANY, DISCREPANCY_REASON, DISCREPANCY_DATE] {
        assert!(TEXTS.contains(&text), "{text}");
    }
}

#[test]
fn the_prefix_and_the_spelling_follow_the_manufacturers_of_the_parts_database() {
    let mut makers = Manufacturers::default();
    makers.set(None, "ACM", "Acme Controls").unwrap();
    let part = Part { number: "XYZ.K1".into(), manufacturer: "Acme Controls".into(), order_number: "K1".into(), type_number: "K1".into(), ..good() };
    let of = |part: &Part, makers: &Manufacturers| -> Vec<&'static str> { check_parts_with(std::slice::from_ref(part), false, makers).into_iter().map(|(_, f)| f.template).collect() };
    assert_eq!(of(&part, &makers), [PREFIX_MISMATCH]);
    assert_eq!(of(&part, &BUILT_IN), [""; 0]);
    let spelled = Part { number: "ACM.K1".into(), manufacturer: "ACME controls".into(), ..part };
    assert_eq!(of(&spelled, &makers), [SPELLING]);
    assert_eq!(of(&spelled, &BUILT_IN), [""; 0]);
}
