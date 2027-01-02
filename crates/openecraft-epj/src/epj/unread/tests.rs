use super::*;
use openecraft_core::interchange::left_out;

/// An export with something of every kind the import leaves out.
const EXPORT: &str = r#"<?xml version="1.0" encoding="utf-8" ?>
<EplanPxfRoot Name="Demo" Type="Project">
 <ESymLib Name="SPECIAL" ID="0"/>
 <ESymLib Name="LIB" ID="1"/>
 <O14 A1="14/1"><P11 P99001="A &gt; B"/></O14>
 <O21 A902="Form"><P11 P12033="420" P12034="297"/></O21>
 <O46 A1="46/1"/>
 <O46 A1="46/2">
  <O20 A1="20/1" A241="Lamp" A242="20">
   <O45 A1="45/1">
    <S48x823 A861="0" A862="0/0" A863="1"/>
    <S48x823 A861="1" A862="0/10" A863="2"/>
   </O45>
  </O20>
 </O46>
 <O4 A1="4/1" A47="1" A1101="1 1:1">
  <P11 P11011="Supply" P11016="Form" P99002="NN"/>
  <O17 A1="17/1" A1261="1" A1262="20" A1263="0" A185="1;2"><P11 P20011="en_US@Pump;" P20100_1="ACME.1"/><P150 P20013="H" P20014="1"/><S40x1201 A762="100/200"/></O17>
  <O17 A1="17/2" A1261="1" A1262="20" A1263="0" A185="1;2"><P11 P20011="Fan"/><P150 P20013="H" P20014="2"/><S40x1201 A762="140/200"/></O17>
  <O17 A1="17/3" A1261="1" A1262="99" A1263="0" A185="1;2"><P150 P20013="H" P20014="3"/><S40x1201 A762="180/200"/></O17>
  <O17 A1="17/4" A1261="0" A1262="14" A1263="0"><S61x183 A1061="0"/><P150 P20013="A" P20014="9"/><S40x1201 A762="220/200"/></O17>
  <O59 A1="59/1" A1261="0" A1262="311"><P11 P31004="BN"/><S40x1201 A762="300/100"/></O59>
 </O4>
 <O4 A1="4/2" A47="8" A1101="1 1:2"><P11 P11011="Plate"/><O17 A1="17/9"/></O4>
 <O4 A1="4/3" A47="1" A1101="2 1:1">
  <P11 P11016="Form"/>
  <O17 A1="17/5" A1261="1" A1262="20" A1263="0" A185="1;2"><P150 P20013="H" P20014="1"/><S40x1201 A762="100/200"/></O17>
 </O4>
 <O4 A1="4/4" A47="1" A1101="1 1:7"><P11></O4>
 <!-- <O500 A1="500/1"/> -->
 <O900 A1="900/1" A5="a > b"><O901 A1="901/1"/></O900>
 <O900 A1="900/2"/>
</EplanPxfRoot>"#;

fn entries(text: &str) -> Vec<Entry> {
    left_out::kept(&super::super::import(text.as_bytes()).unwrap().project).1
}

/// The entries of a kind: page, item, value, object and count.
fn of(all: &[Entry], kind: Kind) -> Vec<(&str, &str, &str, &str, usize)> {
    all.iter().filter(|e| e.kind == kind).map(|e| (e.page_name.as_str(), e.item.as_str(), e.value.as_str(), e.object.as_str(), e.count)).collect()
}

#[test]
fn what_the_pages_lack_is_listed_object_by_object() {
    let all = entries(EXPORT);
    assert_eq!(of(&all, Kind::LayoutPage), [("2", "Plate", "", "4/2", 1)]);
    assert_eq!(of(&all, Kind::UnreadablePage), [("7", "", "", "4/4", 1)]);
    assert_eq!(of(&all, Kind::Symbol), [("1", "-H3", "LIB/99/0", "17/3", 1)]);
    // A function without a connection point draws nothing, so its device is not in the project.
    assert_eq!(of(&all, Kind::Function), [("1", "-A9", "", "17/4", 1)]);
    assert_eq!(of(&all, Kind::ConnectionPoint), [("1", "", "31004 = BN", "59/1", 1)]);
    // -H1 of another structure lost its tag.
    assert_eq!(of(&all, Kind::Tag), [("1_2", "-H1", "", "17/5", 1)]);
}

#[test]
fn a_property_not_read_is_listed_once_with_its_count_and_first_value() {
    let all = entries(EXPORT);
    let properties = of(&all, Kind::Property);
    assert_eq!(properties, [("", "O14 99001", "A > B", "14/1", 1), ("", "O17 20011", "Pump", "17/1", 2), ("", "O4 99002", "NN", "4/1", 1)]);
    let name = |item: &str| all.iter().find(|e| e.item == item).unwrap().name.as_str();
    assert_eq!((name("O17 20011"), name("O14 99001")), ("Function text", ""));
}

#[test]
fn a_property_is_read_only_where_the_import_uses_it() {
    let read = |record: &str, block: &str, name: &str| is_read(&xml::parse(record).unwrap(), block, name);
    // The designation of a terminal is its label, of another function it is lost.
    assert!(read(r#"<O17 A1381="100"/>"#, "P11", "P20030"));
    assert!(!read(r#"<O17 A1381="200"/>"#, "P11", "P20030"));
    assert!(read("<O17><S31x5/></O17>", "P11", "P20043"));
    assert!(!read("<O17/>", "P11", "P20043"));
    // The structure texts are read of a structure box only.
    assert!(read("<O88/>", "P150", "P1200"));
    assert!(!read("<O17/>", "P150", "P1200"));
}

#[test]
fn the_records_beside_the_pages_are_counted_by_name() {
    // O901 is part of an O900, O500 is in a comment, the tables and pages are read.
    assert_eq!(of(&entries(EXPORT), Kind::Record), [("", "O900", "", "900/1", 2)]);
}

#[test]
fn a_project_record_around_the_pages_is_looked_into() {
    let around = EXPORT.replace(r#"P99001="A &gt; B"/></O14>"#, r#"P99001="A"/>"#).replace("</EplanPxfRoot>", "</O14></EplanPxfRoot>");
    let all = entries(&around);
    assert_eq!(of(&all, Kind::Record), [("", "O900", "", "900/1", 2)]);
    assert!(of(&all, Kind::Property).iter().any(|e| e.1 == "O14 99001"));
}

#[test]
fn a_warning_of_an_object_with_an_entry_is_not_repeated() {
    assert_eq!(warning("library LIB/99/0"), None);
    assert_eq!(warning("connection definition point: internal connection topology unavailable"), None);
    let named = |text| warning(text).map(|e| (e.kind, e.name, e.item)).unwrap();
    assert_eq!(named("palette 12"), (Kind::Drawing, "Colour number".into(), "12".into()));
    assert_eq!(named("interruption point L1: no connection point in line").2, "L1");
    assert_eq!(named("O999"), (Kind::Record, String::new(), "O999".into()));
}

#[test]
fn a_long_value_is_shortened() {
    assert_eq!(shortened(&"ä".repeat(VALUE + 5)).chars().count(), VALUE + 1);
    assert_eq!(shortened(" en_US@Pump; "), "Pump");
}

#[test]
fn an_import_with_nothing_left_out_keeps_no_list() {
    let text = r#"<EplanPxfRoot Type="Project"><O21 A902="Form"><P11 P12033="420" P12034="297"/></O21><O4 A1="4/1" A47="1" A1101="1"><P11 P11016="Form"/></O4></EplanPxfRoot>"#;
    let got = super::super::import(text.as_bytes()).unwrap();
    assert!(got.project.import_sources.is_empty());
    assert!(!got.left_out.iter().any(|s| s.contains("Import report")), "{:?}", got.left_out);
}
