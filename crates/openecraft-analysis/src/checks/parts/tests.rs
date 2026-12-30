use super::*;
use openecraft_core::model::integration::ItemLink;
use openecraft_core::parts::Part;

fn part(number: &str) -> Part {
    Part { number: number.into(), description: "Contactor".into(), manufacturer: "ACME".into(), ..Default::default() }
}

fn project(parts: Vec<Part>) -> Project {
    Project { parts, ..Default::default() }
}

#[test]
fn every_text_about_a_property_has_one_that_names_the_part() {
    // The other texts are those of other checks or of the shared parts of OpenECraft.
    let other = ["licence", "prefix", "order number", "type number", "given twice", "only in case", "same file"];
    for t in quality::TEXTS {
        assert!(property_text(t).is_some() || other.iter().any(|o| t.contains(o)), "{t}");
    }
    assert!(PROPERTIES.iter().all(|t| quality::TEXTS.iter().any(|q| property_text(q) == Some(t))), "one whose text is gone");
}

#[test]
fn each_faulty_property_is_one_finding_of_its_part() {
    let faulty = Part { width: -5.0, voltage: "24".into(), ..part("ACME.2") };
    let found = check_properties(&project(vec![part("ACME.1"), faulty, Part { description: String::new(), ..part("ACME.3") }]));
    let seen: Vec<(Severity, String, &str)> = found.iter().map(|i| (i.severity, i.message(), i.parts[0].as_str())).collect();
    assert_eq!(
        seen,
        [
            (Severity::Warning, "Part ACME.2: the width -5 is not plausible".to_string(), "ACME.2"),
            (Severity::Warning, "Part ACME.2: the voltage '24' needs its unit, e.g. V".to_string(), "ACME.2"),
            (Severity::Info, "Part ACME.3: the description is missing".to_string(), "ACME.3"),
        ]
    );
    // The same fault of two parts is two findings, and a changed value the same one.
    let of = |number: &str, width: f32| check_properties(&project(vec![Part { width, ..part(number) }]))[0].finding_key();
    assert_ne!(of("ACME.1", -5.0), of("ACME.2", -5.0));
    assert_eq!(of("ACME.1", -5.0), of("ACME.1", -6.0));
}

#[test]
fn a_number_given_twice_is_one_finding() {
    let found = check_twice(&given_twice(&project(vec![part("ACME.1"), part("ACME.2"), part("ACME.1")])));
    assert_eq!(found.iter().map(|i| (i.message(), i.parts.clone())).collect::<Vec<_>>(), [("2 parts have the part number ACME.1".to_string(), vec!["ACME.1".to_string()])]);
}

#[test]
fn one_erp_or_pdm_number_belongs_to_one_part() {
    let numbered = |number: &str, erp: &str, pdm: &str| Part { erp_number: erp.into(), pdm_number: pdm.into(), ..part(number) };
    // The same number in both systems is no fault, nor is a part listed twice.
    let mut prj = project(vec![numbered("A.1", "100", "7"), numbered("A.2", "", "7"), numbered("A.3", "7", ""), numbered("A.3", "7", ""), part("A.4")]);
    let messages = |prj: &Project| check_system_numbers(&system_numbers(prj)).iter().map(|i| i.message()).collect::<Vec<_>>();
    assert_eq!(messages(&prj), ["The parts A.1, A.2 have the same PDM number 7"]);
    prj.integration.items.insert("A.2".into(), ItemLink { erp_number: "100".into(), ..Default::default() });
    assert!(messages(&prj).contains(&"The parts A.1, A.2 have the same ERP number 100".to_string()), "the number of an ERP import counts");
    prj.parts[1].erp_number = "101".into();
    assert_eq!(messages(&prj).len(), 1, "the number of the part comes first");
}

#[test]
fn a_part_that_takes_its_fields_from_a_base_is_checked_with_them() {
    let variant = Part { number: "ACME.1-V2".into(), variant_of: "ACME.1".into(), voltage: "24".into(), ..Default::default() };
    let found = check_properties(&project(vec![variant, part("ACME.1")]));
    assert_eq!(found.iter().map(Issue::message).collect::<Vec<_>>(), ["Part ACME.1-V2: the voltage '24' needs its unit, e.g. V"]);
}

#[test]
fn parts_without_a_number_do_not_share_one() {
    assert!(given_twice(&project(vec![part(""), part("")])).is_empty(), "each is reported for its missing number");
}

#[test]
fn a_faulty_discrepancy_is_a_finding_of_its_part() {
    use openecraft_core::parts::{Discrepancy, PartSource};
    let faulty = Part {
        discrepancies: vec![Discrepancy {
            field: "not_a_field".into(),
            reason: "The specs table is kept.".into(),
            sources: vec![PartSource { value: "A".into(), source: "Specs".into(), url: "https://example.com/p".into(), retrieved: "2026-12-01".into(), ..Default::default() }],
        }],
        ..part("ACME.4")
    };
    let found = check_properties(&project(vec![faulty]));
    assert_eq!(found.iter().map(Issue::message).collect::<Vec<_>>(), ["Part ACME.4: the discrepancy field 'not_a_field' is no field of a part"]);
}

#[test]
fn two_faults_of_one_kind_of_a_part_have_keys_of_their_own() {
    use openecraft_core::parts::ListPrice;
    let prices = [("EUR", -1.0), ("USD", -2.0)].map(|(currency, price)| (currency.to_string(), ListPrice { price, ..Default::default() }));
    let found = check_properties(&project(vec![Part { prices: prices.into(), ..part("ACME.1") }]));
    assert_eq!(found.len(), 2);
    assert_ne!(found[0].finding_key(), found[1].finding_key(), "accepting one leaves the other open");
}

#[test]
fn a_function_whose_symbol_cannot_be_placed_is_one_finding() {
    use openecraft_core::parts::{FnKind, FunctionTemplate};
    let f = |kind, pins: &str, symbol: &str| FunctionTemplate { symbol: symbol.into(), ..FunctionTemplate::new(kind, pins) };
    let functions = vec![f(FnKind::Coil, "A1 A2", "coil"), f(FnKind::No, "13 14", "user:gone"), f(FnKind::Nc, "21 22", "plc_in"), f(FnKind::Nc, "31 32", "")];
    let mut prj = project(vec![Part { functions, ..part("ACME.1") }, part("ACME.2")]);
    let found = |prj: &Project| check_symbols(&faulty_symbols(prj));
    assert_eq!(
        found(&prj).iter().map(|i| (i.message(), i.parts.clone())).collect::<Vec<_>>(),
        [
            ("Part ACME.1, function 2 (13 14): the project has no symbol user:gone".to_string(), vec!["ACME.1".to_string()]),
            ("Part ACME.1, function 3 (21 22): the symbol plc_in has another number of connection points".to_string(), vec!["ACME.1".to_string()]),
        ]
    );
    let pins = ["13", "14"].map(|l| openecraft_core::symlib::UserPin { label: l.into(), ..Default::default() }).to_vec();
    prj.symbols.push(openecraft_core::symlib::UserSymbol { key: "user:gone".into(), pins, ..Default::default() });
    assert_eq!(found(&prj).len(), 1, "the project has it now");
}
