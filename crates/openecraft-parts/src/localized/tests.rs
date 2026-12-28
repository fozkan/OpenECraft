use super::*;

fn part() -> Part {
    let mut p = Part { number: "T.K".into(), description: "Contactor".into(), note: "Coil".into(), price: 12.5, currency: "EUR".into(), price_unit: 10, ..Default::default() };
    p.descriptions = BTreeMap::from([("de".to_string(), "Schütz".to_string()), ("fr".to_string(), " ".to_string())]);
    p.prices = BTreeMap::from([("USD".to_string(), ListPrice { price: 14.0, price_unit: 1 }), ("CHF".to_string(), ListPrice::default())]);
    p
}

#[test]
fn a_part_shows_the_text_of_the_language_and_its_own_without_one() {
    let p = part();
    assert_eq!((p.description_in("de"), p.description_in("de-ch"), p.description_in("DE")), ("Schütz", "Schütz", "Schütz"));
    assert_eq!((p.description_in("fr"), p.description_in("es"), p.note_in("de")), ("Contactor", "Contactor", "Coil"), "an empty text is none");
    let mut p = part();
    p.set_description_in("de", "Leistungsschütz");
    p.set_description_in("es", "Contactor 9 A");
    assert_eq!((p.descriptions["de"].as_str(), p.description.as_str()), ("Leistungsschütz", "Contactor 9 A"), "what the language shows is written");
    p.take_language("en", "de");
    assert_eq!((p.description.as_str(), p.descriptions.len()), ("Leistungsschütz", 0));
}

#[test]
fn a_price_comes_from_the_list_of_the_currency_or_is_missing() {
    let p = part();
    assert_eq!(p.price_in("usd"), Some(ListPrice { price: 14.0, price_unit: 1 }));
    assert_eq!(p.price_in("EUR"), Some(ListPrice { price: 12.5, price_unit: 10 }));
    assert_eq!((p.price_in("CHF"), p.price_in("GBP")), (None, None), "no price is made up");
    let usd = p.shown("de", "USD").unwrap();
    assert_eq!((usd.description.as_str(), usd.price, usd.price_unit, usd.currency.as_str()), ("Schütz", 14.0, 1, "USD"));
    let gbp = p.shown("en", "GBP").unwrap();
    assert_eq!((gbp.price, gbp.currency.as_str()), (0.0, "GBP"));
    assert_eq!((p.shown("en", ""), p.shown("en", "EUR")), (None, None), "shown as it is");
}

#[test]
fn setting_a_price_keeps_the_others() {
    let mut p = part();
    p.set_price_in("EUR", 13.0);
    p.set_price_in("gbp", 11.0);
    p.set_price_in("USD", 0.0);
    assert!(p.set_price_unit_in("GBP", 5) && !p.set_price_unit_in("USD", 5));
    assert_eq!((p.price, p.prices.get("GBP"), p.prices.contains_key("USD")), (13.0, Some(&ListPrice { price: 11.0, price_unit: 5 }), false));
}

#[test]
fn texts_and_prices_survive_json_and_csv_and_old_parts_have_none() {
    let p = Part { variant_of: "T.BASE".into(), variant: "2".into(), variant_rule: "device.location = \"A1;B\"".into(), ..part() };
    assert_eq!(serde_json::from_str::<Part>(&serde_json::to_string(&p).unwrap()).unwrap(), p);
    let back = crate::from_csv(&crate::to_csv(std::slice::from_ref(&p))).unwrap();
    assert_eq!((&back[0].descriptions, &back[0].prices, &back[0].variant_rule), (&p.descriptions, &p.prices, &p.variant_rule));
    let old: Part = serde_json::from_str(r#"{"number":"A","description":"x"}"#).unwrap();
    assert!(old.descriptions.is_empty() && old.prices.is_empty());
    assert!(!serde_json::to_string(&old).unwrap().contains("prices"), "nothing new is written for a part without them");
}
