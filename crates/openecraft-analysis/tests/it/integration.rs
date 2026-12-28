use openecraft_integration::integration::*;
use openecraft_core::sample::demo_project;

use openecraft_core::model::Project;
use openecraft_core::analysis::Analysis;
use std::collections::BTreeMap;

fn setup() -> (Project, Analysis) {
    let prj = demo_project();
    let an = openecraft_analysis::checked_analysis(&prj);
    (prj, an)
}

fn first_part(prj: &Project, an: &Analysis) -> String {
    bom(prj, an).first().expect("demo project has a BOM").part.clone()
}

#[test]
fn changes_on_both_sides_are_conflicts() {
    let (mut prj, an) = setup();
    let part = first_part(&prj, &an);
    let c = connector("erp").unwrap();
    export(&mut prj, &an, c, "2026-10-01");
    // Changed in the project after the export …
    part_mut(&mut prj, &part).unwrap().description = "Local text".into();
    // … unchanged in the ERP system: the import keeps the project's value.
    let exported = (c.export)(&demo_project(), &an);
    assert!(import(&prj, &an, c, &exported, &BTreeMap::new()).unwrap().changes.is_empty());
    // … and changed there as well: a conflict.
    let text = format!("part_number;description\n{part};ERP text\n");
    let p = import(&prj, &an, c, &text, &BTreeMap::new()).unwrap();
    assert_eq!(p.conflicts(), 1);
    assert_eq!(apply(&mut prj, &an, c, &p.changes, false, ""), 0);
    assert_eq!(prj.integration.log.last().unwrap().conflicts, 1);
    assert_eq!(apply(&mut prj, &an, c, &p.changes, true, ""), 1);
    assert_eq!(prj.parts.iter().find(|x| x.number == part).unwrap().description, "ERP text");
}

#[test]
fn erp_import_takes_over_numbers_prices_and_stock() {
    let (mut prj, an) = setup();
    let part = first_part(&prj, &an);
    let c = connector("erp").unwrap();
    let text = format!("Material;Matnr;Preis;Bestand;Lieferzeit\n{part};4711;12,50;7;14\nNOPE.PART;1;1;1;1\n");
    let mapping = BTreeMap::from([("erp_number".to_string(), "Matnr".to_string())]);
    let p = import(&prj, &an, c, &text, &mapping).unwrap();
    assert_eq!(p.records, 2);
    assert_eq!(p.unmatched, vec!["NOPE.PART".to_string()]);
    let fields: Vec<Field> = p.changes.iter().map(|c| c.field).collect();
    assert!(fields.contains(&Field::ErpNumber) && fields.contains(&Field::Stock) && fields.contains(&Field::LeadTime), "{fields:?}");
    let n = apply(&mut prj, &an, c, &p.changes, false, "2026-10-24");
    assert_eq!(n, p.changes.len());
    let link = &prj.integration.items[&part];
    assert_eq!((link.erp_number.as_str(), link.stock, link.lead_time), ("4711", Some(7.0), Some(14)));
    assert_eq!(prj.parts.iter().find(|x| x.number == part).unwrap().price, 12.5);
    assert_eq!(prj.integration.log.last().unwrap().direction, Direction::Import);
    // Parts are found by their ERP number alone afterwards.
    let again = import(&prj, &an, c, "erp_number;stock\n4711;9\n", &BTreeMap::new()).unwrap();
    assert_eq!(again.changes.len(), 1);
    assert_eq!(again.changes[0].key, part);
}

#[test]
fn every_connector_has_an_id_of_its_own_and_exports() {
    let (prj, an) = setup();
    for (i, c) in CONNECTORS.iter().enumerate() {
        assert!(CONNECTORS[..i].iter().all(|o| o.id != c.id), "{}", c.id);
        assert!(!c.accepts.is_empty());
        let text = (c.export)(&prj, &an);
        assert!(!text.is_empty(), "{}", c.id);
        // Exports read back by the same connector change nothing.
        let p = import(&prj, &an, c, &text, &BTreeMap::new()).unwrap();
        assert!(p.changes.is_empty(), "{}: {:?}", c.id, p.changes);
        assert!(p.unmatched.is_empty(), "{}: {:?}", c.id, p.unmatched);
    }
    for s in System::ALL {
        assert!(CONNECTORS.iter().any(|c| c.system == s), "{s:?}");
    }
}

#[test]
fn plm_lifecycle_and_obsolete_parts_warning() {
    let (mut prj, an) = setup();
    let c = connector("plm").unwrap();
    let used = prj.devices.iter().find_map(|(_, d)| d.parts.first().map(|r| r.number.clone())).unwrap();
    let text = format!(r#"{{"items": [{{"part_number": "{used}", "item_id": "PLM-1", "revision": "B", "lifecycle": "Obsolete"}}]}}"#);
    let p = import(&prj, &an, c, &text, &BTreeMap::new()).unwrap();
    assert_eq!(p.changes.len(), 3);
    apply(&mut prj, &an, c, &p.changes, false, "");
    let issues = problems(&prj);
    assert_eq!(issues.len(), 1);
    assert!(issues[0].message().contains(&used));
    assert!(openecraft_analysis::checked_analysis(&prj).issues.iter().any(|i| i.message() == issues[0].message()));
}

#[test]
fn procurement_rounds_to_packs_and_reads_confirmations() {
    let (mut prj, an) = setup();
    let part = first_part(&prj, &an);
    part_mut(&mut prj, &part).unwrap().pack_quantity = 50;
    let c = connector("procurement").unwrap();
    let text = (c.export)(&prj, &an);
    let rows = openecraft_parts::parse_csv(&text);
    let col = |f: Field| rows[0].iter().position(|h| h == f.code()).unwrap();
    let row = rows.iter().find(|r| r[col(Field::PartNumber)] == part).unwrap();
    assert_eq!(number(&row[col(Field::ToOrder)]).unwrap() % 50.0, 0.0);
    let confirm = format!("Artikel;Bestellstatus;Liefertermin\n{part};confirmed;2026-11-02\n");
    let p = import(&prj, &an, c, &confirm, &BTreeMap::new()).unwrap();
    apply(&mut prj, &an, c, &p.changes, false, "");
    assert_eq!(prj.integration.items[&part].order_status, "confirmed");
    assert_eq!(prj.integration.items[&part].delivery, "2026-11-02");
}

/// Roadmap 4.4: a price goes out and comes back in the currency chosen for the project.
#[test]
fn prices_go_out_and_come_back_in_the_chosen_currency() {
    let (mut prj, an) = setup();
    let number = first_part(&prj, &an);
    let part = |prj: &Project| prj.parts.iter().find(|p| p.number == number).unwrap().clone();
    let own = part(&prj);
    prj.info.properties.insert(openecraft_core::settings::PART_CURRENCY.into(), "XTS".into());
    let an = openecraft_analysis::checked_analysis(&prj);
    let c = connector("erp").unwrap();
    let rows = openecraft_parts::parse_csv(&(c.export)(&prj, &an));
    let at = |code: &str| rows[0].iter().position(|h| column_field(h, &BTreeMap::new()).is_some_and(|f| f.code() == code)).unwrap();
    let row = rows.iter().find(|r| r.contains(&number)).unwrap();
    assert_eq!((row[at("price")].as_str(), row[at("currency")].as_str()), ("", "XTS"), "no price in it");
    let p = import(&prj, &an, c, &format!("part_number;price\n{number};7.5\n"), &BTreeMap::new()).unwrap();
    apply(&mut prj, &an, c, &p.changes, true, "");
    let after = part(&prj);
    assert_eq!((after.price, &after.currency, after.price_in("XTS").map(|l| l.price)), (own.price, &own.currency, Some(7.5)));
}

/// The files have the price of a single unit: a part priced per 10 comes back unchanged, and a new price is one of a
/// single unit too, with and without a currency chosen for the project (roadmap 4.4).
#[test]
fn a_price_per_several_units_survives_the_erp_file() {
    let (mut prj, an) = setup();
    let number = first_part(&prj, &an);
    let c = connector("erp").unwrap();
    let list = openecraft_parts::ListPrice { price: 90.0, price_unit: 10 };
    let at = prj.parts.iter().position(|p| p.number == number).unwrap();
    (prj.parts[at].price, prj.parts[at].price_unit) = (50.0, 10);
    prj.parts[at].prices.insert("XTS".into(), list);
    let own = prj.parts[at].currency.clone();
    for (chosen, single, currency) in [("", "5", own.as_str()), ("XTS", "9", "XTS")] {
        prj.info.properties.insert(openecraft_core::settings::PART_CURRENCY.into(), chosen.into());
        let same = import(&prj, &an, c, &(c.export)(&prj, &an), &BTreeMap::new()).unwrap();
        assert!(same.changes.iter().all(|c| c.field != Field::Price), "{chosen}: {:?}", same.changes);
        let same = import(&prj, &an, c, &format!("part_number;price\n{number};{single}\n"), &BTreeMap::new()).unwrap();
        assert!(same.changes.is_empty(), "{chosen}: {:?}", same.changes);
        let p = import(&prj, &an, c, &format!("part_number;price\n{number};7.5\n"), &BTreeMap::new()).unwrap();
        apply(&mut prj, &an, c, &p.changes, true, "");
        assert_eq!(prj.parts[at].price_in(currency), Some(openecraft_parts::ListPrice { price: 75.0, price_unit: 10 }), "{chosen}");
    }
}
