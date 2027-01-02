use super::*;

#[test]
fn table_csv_escapes_cells() {
    let mut t = Table::new(["Tag", "Text"]);
    t.push(vec!["-K1".into(), "a;b".into()], Some((0, 1)));
    assert_eq!(t.to_csv(), "Tag;Text\n-K1;\"a;b\"\n");
    assert_eq!(t.targets, vec![Some((0, 1))]);
    assert_eq!(t.widths, vec![1.0, 1.0]);
}

#[test]
fn headers_are_keys_and_match_their_translations() {
    let t = Table::with_widths(&[("Page", 1.0), ("Description", 4.0)]);
    assert_eq!(t.header_keys(), ["Page", "Description"]);
    assert_eq!(t.column("Description"), Some(1));
    assert_eq!(t.column(translate("Description", Lang::De)), Some(1));
    assert_eq!(t.column("Seite"), Some(0));
    assert_eq!(t.column("nothing"), None);
    let owned = Table::new(vec![String::from("Eigene Spalte")]);
    assert_eq!(owned.column("Eigene Spalte"), Some(0));
    assert_eq!(owned.header_texts(), ["Eigene Spalte"]);
    assert_eq!(openecraft_i18n::with_lang(Lang::De, || t.header_text(0).to_string()), translate("Page", Lang::De));
}

/// F09.10: a form made with metres finds the column when the project shows feet, and the other way round.
#[test]
fn a_length_column_is_found_in_either_unit() {
    let feet = Table::with_widths(&[("Cable", 1.0), ("Total length (ft)", 1.0), ("Length (ft)", 1.0)]);
    assert_eq!((feet.column("Length (m)"), feet.column("Total length (m)"), feet.column("Length (ft)")), (Some(2), Some(1), Some(2)));
    assert_eq!(feet.column(translate("Length (m)", Lang::De)), Some(2));
    let metres = Table::new(vec![String::from("Length (m)")]);
    assert_eq!((metres.column("Length (ft)"), metres.column("Length (mm)")), (Some(0), None));
}
