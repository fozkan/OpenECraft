use super::*;
use crate::{read_catalog, CatalogOptions};

/// A catalog of an invented supplier with an invented classification system.
const CATALOG: &str = r#"<BMECAT version="2005">
  <HEADER><CATALOG><CURRENCY>EUR</CURRENCY></CATALOG><SUPPLIER><SUPPLIER_NAME>Sample Parts Ltd</SUPPLIER_NAME></SUPPLIER></HEADER>
  <T_NEW_CATALOG>
    <CLASSIFICATION_SYSTEM>
      <CLASSIFICATION_SYSTEM_NAME>TEST-1.0</CLASSIFICATION_SYSTEM_NAME>
      <CLASSIFICATION_GROUPS>
        <CLASSIFICATION_GROUP><CLASSIFICATION_GROUP_ID>12</CLASSIFICATION_GROUP_ID><CLASSIFICATION_GROUP_NAME>Gadgets</CLASSIFICATION_GROUP_NAME></CLASSIFICATION_GROUP>
        <CLASSIFICATION_GROUP><CLASSIFICATION_GROUP_ID>12-01</CLASSIFICATION_GROUP_ID><CLASSIFICATION_GROUP_NAME>Blinkers</CLASSIFICATION_GROUP_NAME><CLASSIFICATION_GROUP_PARENT_ID>12</CLASSIFICATION_GROUP_PARENT_ID></CLASSIFICATION_GROUP>
      </CLASSIFICATION_GROUPS>
    </CLASSIFICATION_SYSTEM>
    <PRODUCT>
      <SUPPLIER_PID>100</SUPPLIER_PID>
      <PRODUCT_DETAILS><DESCRIPTION_SHORT>Blinker</DESCRIPTION_SHORT><MANUFACTURER_PID>B-1</MANUFACTURER_PID></PRODUCT_DETAILS>
      <PRODUCT_FEATURES>
        <REFERENCE_FEATURE_SYSTEM_NAME>TEST-1.0</REFERENCE_FEATURE_SYSTEM_NAME>
        <REFERENCE_FEATURE_GROUP_ID>1201</REFERENCE_FEATURE_GROUP_ID>
        <FEATURE><FNAME>T001</FNAME><FDESCR>Across</FDESCR><FVALUE>2.5</FVALUE><FUNIT>CMT</FUNIT></FEATURE>
        <FEATURE><FNAME>T002</FNAME><FDESCR>Colour of light</FDESCR><FVALUE>red</FVALUE></FEATURE>
        <FEATURE><FNAME>T003</FNAME><FDESCR>Mass</FDESCR><FVALUE>heavy</FVALUE></FEATURE>
        <FEATURE><FNAME>Width</FNAME><FVALUE>99</FVALUE><FUNIT>MMT</FUNIT></FEATURE>
        <FEATURE><FNAME>T004</FNAME><FVALUE>3</FVALUE></FEATURE>
      </PRODUCT_FEATURES>
      <PRODUCT_REFERENCE type="accessories"><PROD_ID_TO>200</PROD_ID_TO></PRODUCT_REFERENCE>
    </PRODUCT>
    <PRODUCT>
      <SUPPLIER_PID>200</SUPPLIER_PID>
      <PRODUCT_DETAILS><DESCRIPTION_SHORT>Socket</DESCRIPTION_SHORT><MANUFACTURER_PID>S-1</MANUFACTURER_PID></PRODUCT_DETAILS>
    </PRODUCT>
  </T_NEW_CATALOG>
</BMECAT>"#;

fn rule(feature: &str, property: &str, pattern: &str) -> FeatureRule {
    FeatureRule { feature: feature.into(), property: property.into(), pattern: pattern.into() }
}

fn scheme() -> PartsImportScheme {
    PartsImportScheme {
        name: "Sample".into(),
        suppliers: vec!["sample*".into()],
        system: "TEST".into(),
        prefix: "SMP".into(),
        number: "{prefix}.{order}-{type}".into(),
        features: vec![rule("across", "part.width", ""), rule("T002", "part.note", "light: {value}"), rule("T003", "part.weight", ""), rule("t002", "Lamp", "{feature} {value}")],
        groups: vec![GroupRule { class: "12".into(), group: "Signals".into(), subgroup: "Lamps".into() }],
        ..Default::default()
    }
}

#[test]
fn the_scheme_of_the_supplier_is_used_again_at_the_next_import() {
    let schemes = [PartsImportScheme { name: "Any".into(), ..Default::default() }, scheme()];
    assert!(schemes.iter().all(|s| s.problem().is_none()));
    let read = || read_catalog(CATALOG, CatalogOptions { schemes: &schemes, class: "12-01", ..Default::default() }).unwrap();
    let catalog = read();
    assert_eq!((catalog.scheme.as_str(), catalog.tree_error), ("Sample", None));
    let p = &catalog.parts[0];
    assert_eq!(p.number, "SMP.100-B-1");
    assert_eq!((p.class.system.as_str(), p.class.code.as_str(), p.class.name.as_str()), ("TEST-1.0", "12-01", "Blinkers"));
    // The rule of the class above holds for the one below it.
    assert_eq!((p.group.as_str(), p.subgroup.as_str()), ("Signals", "Lamps"));
    // A rule goes over what the name of another feature means.
    assert_eq!((p.width, p.note.as_str()), (25.0, "light: red"));
    // No weight: the value is kept. A feature can go to two places, and one without a rule is read as before.
    assert_eq!((p.weight, p.tech_value("weight")), (0.0, Some("heavy")));
    assert_eq!((p.tech_value("Lamp"), p.tech_value("T004")), (Some("Colour of light red"), Some("3")));
    assert_eq!(p.accessories, ["SMP.200-S-1"]);
    // The class chosen is that of every product.
    assert_eq!(catalog.parts[1].class, p.class);
    assert_eq!(read().parts, catalog.parts);
}

#[test]
fn the_class_comes_from_the_product_the_scheme_or_the_choice() {
    let with = |s: &PartsImportScheme, class: &str| read_catalog(CATALOG, CatalogOptions { scheme: Some(s), class, ..Default::default() });
    let plain = PartsImportScheme::default();
    let read = with(&plain, "").unwrap();
    // The name the product does not give comes from the tree.
    assert_eq!((read.parts[0].class.code.as_str(), read.parts[0].class.name.as_str()), ("1201", "Blinkers"));
    assert!(read.parts[1].class.is_empty());
    let given = PartsImportScheme { class: "12".into(), ..Default::default() };
    let codes: Vec<String> = with(&given, "").unwrap().parts.iter().map(|p| p.class.code.clone()).collect();
    assert_eq!(codes, ["12", "12"], "ECLASS is wanted and no product has it");
    let codes: Vec<String> = with(&PartsImportScheme { system: "TEST".into(), ..given }, "").unwrap().parts.iter().map(|p| p.class.code.clone()).collect();
    assert_eq!(codes, ["1201", "12"]);
    assert!(with(&plain, "77").unwrap_err().contains("77"));
    // The classes of a list go before those of the catalog.
    let tree = ClassTree::from_text("code;name\n77;Oddments\n").unwrap();
    let read = read_catalog(CATALOG, CatalogOptions { class: "77", tree: Some(tree), ..Default::default() }).unwrap();
    assert_eq!(read.parts[0].class.name, "Oddments");
}

#[test]
fn a_catalog_without_a_scheme_reads_as_before_and_with_a_broken_tree_too() {
    let plain = read_catalog(CATALOG, CatalogOptions::default()).unwrap();
    assert_eq!((plain.scheme.as_str(), plain.parts[0].number.as_str(), plain.parts[0].width), ("", "SAMPLE.B-1", 99.0));
    assert_eq!(plain.parts, crate::import(CATALOG).unwrap());
    let broken = CATALOG.replace("<CLASSIFICATION_GROUP_ID>12</CLASSIFICATION_GROUP_ID>", "<CLASSIFICATION_GROUP_ID>12</CLASSIFICATION_GROUP_ID><CLASSIFICATION_GROUP_PARENT_ID>1201</CLASSIFICATION_GROUP_PARENT_ID>");
    let read = read_catalog(&broken, CatalogOptions::default()).unwrap();
    assert!(read.tree.is_none() && read.tree_error.is_some());
    assert_eq!(read.parts.len(), 2);
}

#[test]
fn a_pattern_that_gives_one_number_twice_is_refused() {
    let s = PartsImportScheme { number: "{prefix}.{class}".into(), ..scheme() };
    assert!(read_catalog(CATALOG, CatalogOptions { scheme: Some(&s), class: "12", ..Default::default() }).unwrap_err().contains("several"));
    // A prefix alone joins the numbers of two makers.
    let s = PartsImportScheme { name: "Sample".into(), prefix: "SMP".into(), ..Default::default() };
    let product = |maker: &str, id: &str| format!("<PRODUCT><SUPPLIER_PID>{id}</SUPPLIER_PID><PRODUCT_DETAILS><DESCRIPTION_SHORT>Lamp</DESCRIPTION_SHORT><MANUFACTURER_NAME>{maker}</MANUFACTURER_NAME><MANUFACTURER_TYPE_DESCR>B-1</MANUFACTURER_TYPE_DESCR></PRODUCT_DETAILS></PRODUCT>");
    let text = format!("<BMECAT><HEADER/><T_NEW_CATALOG>{}{}</T_NEW_CATALOG></BMECAT>", product("One", "1"), product("Two", "2"));
    assert!(read_catalog(&text, CatalogOptions { scheme: Some(&s), ..Default::default() }).unwrap_err().contains("SMP.B-1"));
}

#[test]
fn what_a_scheme_cannot_hold_is_named() {
    let with = |change: fn(&mut PartsImportScheme)| {
        let mut s = scheme();
        change(&mut s);
        s.problem()
    };
    assert_eq!(with(|_| {}), None);
    assert_eq!(with(|s| s.name = " ".into()), Some(SchemeProblem::NoName));
    assert_eq!(with(|s| s.number = "{prefix}.{serial}".into()), Some(SchemeProblem::Placeholder("serial".into())));
    assert_eq!(with(|s| s.features[1].pattern = "{prefix}".into()), Some(SchemeProblem::Placeholder("prefix".into())));
    assert_eq!(with(|s| s.features[2].property = "part.number".into()), Some(SchemeProblem::Property("part.number".into())));
    assert_eq!(with(|s| s.features[2].property = "a: b".into()), Some(SchemeProblem::Property("a: b".into())));
    assert_eq!(with(|s| s.features[2].feature.clear()), Some(SchemeProblem::Feature(3)));
    assert_eq!(with(|s| s.groups[0].class = " ".into()), Some(SchemeProblem::Group(1)));
    assert_eq!(with(|s| s.groups = vec![GroupRule::default(); MAX_RULES + 1]), Some(SchemeProblem::TooLarge));
}

#[test]
fn places_are_filled_once() {
    let value = |name: &str| (name == "a").then_some("{b}");
    assert_eq!(fill("x{a}-{b}{a", value), "x{b}-{b}{a");
    assert_eq!(fill("", value), "");
}

#[test]
fn every_property_is_a_field_of_a_part() {
    for name in properties() {
        assert!(crate::is_part_field(name), "{name}");
    }
}
