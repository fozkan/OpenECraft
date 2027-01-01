use super::*;
use crate::{bundled, count_value, Mesh3d, Shared};

const FV17: &str = "SJ.2CPX054002R9999";
const CABINET: &str = "SJ.2CPX052032R9999";

fn shipped() -> Vec<Part> {
    bundled::load("striebel_john").unwrap().parts
}

/// What an EDZ file of the data portal brings: another description, its own technical
/// data, a model, no fields and rows.
fn from_portal(number: &str) -> Part {
    Part {
        number: number.into(),
        order_number: "2CPX054002R9999".into(),
        manufacturer: "ABB Striebel & John GmbH".into(),
        description: "Verteilerfeld 1FB/7RH".into(),
        group: "Mechanics".into(),
        subgroup: "Housing accessory".into(),
        tech_data: "Colour: RAL 7035\nEAN: 4011617540021\nIP code: IP30".into(),
        width: 250.0,
        model_3d: Some(Shared::new(Mesh3d { vertices: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], triangles: vec![[0, 1, 2]], ..Default::default() })),
        ..Default::default()
    }
}

#[test]
fn an_import_of_the_same_number_keeps_what_it_lacks() {
    let known = shipped();
    let old = known.iter().find(|p| p.number == FV17).unwrap();
    let out = merge_imported(vec![from_portal(FV17)], &known);
    assert_eq!((out.merged, out.renamed.len(), out.parts.len()), (1, 0, 1));
    let p = &out.parts[0];
    // The import's values win.
    assert_eq!((p.description.as_str(), p.manufacturer.as_str()), ("Verteilerfeld 1FB/7RH", "ABB Striebel & John GmbH"));
    assert!(p.model_3d.is_some());
    // What it lacks stays: the fields and rows, the module spaces, the size, the price.
    assert_eq!((count_value(p, "Fields"), count_value(p, "Rows"), count_value(p, "Module spaces")), (Some(1), Some(7), Some(84)));
    assert_eq!((p.height, p.depth, p.price, p.type_number.as_str()), (old.height, old.depth, old.price, "FV17"));
    // The classification stays; the technical data are merged.
    assert_eq!((p.group.as_str(), p.subgroup.as_str()), ("Mounting", "Distribution panel"));
    assert!(p.tech_data.contains("Colour: RAL 7035") && p.tech_data.contains("IP code: IP30"), "{}", p.tech_data);
    assert_eq!(p.tech_data.matches("EAN:").count(), 1);
}

#[test]
fn an_import_of_another_number_is_the_part_of_its_order_number() {
    let known = shipped();
    // The cabinet of the import lists the panel by the import's number.
    let mut cabinet = Part { number: "STR.A37".into(), order_number: "2CPX052032R9999".into(), manufacturer: "Striebel & John".into(), ..Default::default() };
    cabinet.accessories = vec!["STR.FV17".into()];
    let other = Part { number: "STR.OTHER".into(), order_number: "2CPX999999R9999".into(), ..Default::default() };
    let out = merge_imported(vec![cabinet, from_portal("STR.FV17"), other], &known);
    assert_eq!(out.renamed, [("STR.A37".to_string(), CABINET.to_string()), ("STR.FV17".to_string(), FV17.to_string())]);
    assert_eq!((out.merged, out.number_of("STR.FV17"), out.number_of("STR.OTHER")), (2, FV17, "STR.OTHER"));
    let cab = out.parts.iter().find(|p| p.number == CABINET).unwrap();
    // The cabinet keeps its accessories; the import's reference became the known number.
    assert!(cab.accessories.iter().filter(|a| *a == FV17).count() == 1 && cab.accessories.len() > 10, "{:?}", cab.accessories);
    assert_eq!(count_value(cab, "Fields"), Some(3));
    assert!(out.parts.iter().any(|p| p.number == "STR.OTHER"));
}

#[test]
fn order_numbers_and_manufacturers() {
    let a = Part { number: "A.1".into(), order_number: "123456".into(), manufacturer: "Acme".into(), ..Default::default() };
    let b = Part { number: "B.1".into(), order_number: "123 456".into(), manufacturer: "Bolt".into(), ..Default::default() };
    let known = [&a, &b];
    let probe = |order: &str, maker: &str| find_known(&Part { number: "X".into(), order_number: order.into(), manufacturer: maker.into(), ..Default::default() }, &known, &BUILT_IN).map(|p| p.number.clone());
    // Two known parts of that order number: the one of the manufacturer.
    assert_eq!(probe("123-456", "BOLT GmbH"), Some("B.1".into()));
    assert_eq!(probe("123456", "Other"), None);
    // Too short to tell.
    assert_eq!(probe("12345", "Acme"), None);
    assert_eq!(find_known(&Part { number: "a.1".into(), ..Default::default() }, &known, &BUILT_IN).map(|p| p.number.as_str()), Some("A.1"));
}

#[test]
fn technical_data_line_by_line() {
    assert_eq!(merge_lines("Fields: 1\nRows: 7\nEAN: 1", "EAN: 2\nColour: grey\nRows: 7"), "Fields: 1\nRows: 7\nEAN: 2\nColour: grey");
    assert_eq!(merge_lines("", "A: 1"), "A: 1");
    assert_eq!(merge_lines("A: 1\nfree text", ""), "A: 1\nfree text");
}

/// Roadmap 2.22: a renamed base part keeps its variants.
#[test]
fn a_renamed_base_part_keeps_its_variants() {
    let mut parts = vec![Part { number: "T.NEW".into(), ..Default::default() }, Part { number: "T.24V".into(), variant_of: "T.OLD".into(), ..Default::default() }];
    rename_references(&mut parts, &[("T.OLD".into(), "T.NEW".into())]);
    assert_eq!(parts[1].variant_of, "T.NEW");
}

/// The variants of an EPLAN part share its order number: a new one is not taken for the known part (#1489).
#[test]
fn a_new_variant_is_not_merged_into_its_base() {
    let xml = r#"<partsmanagement><part P_ARTICLE_PARTNR="ACME.K1" P_ARTICLE_ORDERNR="3RT20151BB41" P_ARTICLE_MANUFACTURER="ACME">
      <variant P_ARTICLE_VARIANT="2" P_ARTICLE_VOLTAGE="230 V"/><variant P_ARTICLE_VARIANT="1" P_ARTICLE_VOLTAGE="24 V" P_ARTICLE_WEIGHT="5"/></part></partsmanagement>"#;
    let list = crate::from_eplan_xml(xml).unwrap();
    for number in ["ACME.K1", "SHIPPED.K1"] {
        let known = Part { number: number.into(), order_number: "3RT20151BB41".into(), manufacturer: "ACME".into(), voltage: "230 V".into(), ..Default::default() };
        let merged = merge_imported(list.clone(), [&known]);
        let mut db = crate::PartsDb::default();
        db.retain(|_| false);
        db.merge(vec![known]);
        db.merge(merged.parts);
        let (base, variant) = (db.get(number).unwrap().clone(), db.get("ACME.K1-V2").unwrap().clone());
        assert_eq!((base.variant_of.as_str(), base.variant.as_str(), base.voltage.as_str()), ("", "", "24 V"), "{number}");
        // Listed before its part, it keeps the values of the file.
        assert_eq!((variant.variant_of.as_str(), variant.voltage.as_str(), variant.weight), (number, "230 V", 0.0), "{number}");
    }
}

/// The other way round: a part is not taken for a known variant that has its order number, nor a variant of itself.
#[test]
fn a_part_is_not_merged_into_a_known_variant() {
    let part = |number: &str, of: &str, id: &str| Part { number: number.into(), variant_of: of.into(), variant: id.into(), order_number: "3RT20151BB41".into(), manufacturer: "ACME".into(), ..Default::default() };
    let known = part("OLD.BLUE", "OLD.K1", "2");
    let merged = merge_imported(vec![part("ACME.K1", "", ""), part("ACME.K1-V2", "ACME.K1", "2")], [&known]);
    assert_eq!((merged.merged, merged.renamed.len(), merged.parts.len()), (0, 0, 2));
    // Imported before variants were grouped, with its part deleted since: both are that one part.
    let known = part("ACME.K1-V2", "", "");
    let merged = merge_imported(vec![part("ACME.K1", "", ""), part("ACME.K1-V2", "ACME.K1", "2")], [&known]);
    assert_eq!(merged.parts.len(), 1);
    assert_eq!((merged.parts[0].variant_of.as_str(), merged.parts[0].variant.as_str()), ("", ""), "no variant of itself");
}

fn claim(field: &str, value: &str) -> crate::Discrepancy {
    crate::Discrepancy { field: field.into(), reason: "kept".into(), sources: vec![crate::PartSource { value: value.into(), ..Default::default() }] }
}

#[test]
fn imported_discrepancies_replace_the_known_list_unless_empty() {
    let known = Part { number: "A.1".into(), discrepancies: vec![claim("description", "old")], ..Default::default() };
    let imported = Part { number: "A.1".into(), discrepancies: vec![claim("tech_data", "new")], ..Default::default() };
    let merged = merge(&known, &imported);
    assert_eq!(merged.discrepancies, imported.discrepancies);
    let empty = Part { number: "A.1".into(), description: "kept".into(), ..Default::default() };
    let merged = merge(&known, &empty);
    assert_eq!(merged.discrepancies, known.discrepancies);
    assert_eq!(merged.description, "kept");
}

#[test]
fn a_known_part_with_the_code_is_of_the_manufacturer_of_the_import() {
    let of = |number: &str, maker: &str| Part { number: number.into(), order_number: "3RT20151BB41".into(), manufacturer: maker.into(), ..Default::default() };
    let (other, code) = (of("OTHER.1", "Other"), of("OWN.1", "PXC"));
    assert_eq!(find_known(&of("PXC.1", "Phoenix Contact"), &[&other, &code], &BUILT_IN).unwrap().number, "OWN.1");
    let name = of("OWN.2", "Phoenix Contact");
    assert_eq!(find_known(&of("PXC.1", "PXC"), &[&other, &name], &BUILT_IN).unwrap().number, "OWN.2");
}

#[test]
fn the_same_order_number_of_a_manufacturer_of_the_database_is_its_known_part() {
    let of = |number: &str, maker: &str| Part { number: number.into(), order_number: "ORDER-77".into(), manufacturer: maker.into(), ..Default::default() };
    let known = [of("A.1", "ACME"), of("B.1", "Other")];
    let mut makers = Manufacturers::default();
    assert_eq!(merge_imported(vec![of("X.1", "Holt")], &known).merged, 0);
    makers.set(None, "ACME", "Holt").unwrap();
    assert_eq!(merge_imported_with(vec![of("X.1", "Holt")], &known, &makers).parts[0].number, "A.1");
}
