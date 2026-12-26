use super::*;

#[test]
fn a_place_names_its_innermost_object() {
    let names = [Names::from([(5, "page 1".to_string()), (12, "-K1".to_string())]), Names::from([(9, "-K9".to_string())])];
    let at = |file: &str, place: &str| object_at(file, place, &names);
    assert_eq!(at("pages/5.json", "symbols[12].pos").as_deref(), Some("-K1"));
    assert_eq!(at("pages/5.json", "symbols[9]").as_deref(), Some("-K9"), "the other side has it");
    assert_eq!(at("pages/5.json", "description").as_deref(), Some("page 1"));
    assert_eq!(at("pages/5.graphics.json", "/").as_deref(), Some("page 1"));
    assert_eq!(at("data/devices/0.0-15.json", "0.12.part").as_deref(), Some("-K1"));
    assert_eq!(at("data/property_rows/0.0-255.json", "rows[row:12.3.0].value").as_deref(), Some("-K1"));
    assert_eq!(at("library/general/part/a/12.json", "price"), None);
}
