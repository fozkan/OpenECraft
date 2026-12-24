use super::*;

#[test]
fn kinds_have_unique_keys_and_are_read_in_both_spellings() {
    for k in LinkKind::ALL {
        assert_eq!(LinkKind::from_key(k.key()), Some(k));
        assert_eq!(serde_json::to_string(&k).unwrap(), format!("\"{}\"", k.key()));
        assert_eq!(serde_json::from_str::<LinkKind>(&format!("\"{}\"", k.key())).unwrap(), k);
    }
    assert_eq!(LinkKind::from_key("product_page"), Some(LinkKind::ProductPage));
    assert_eq!(LinkKind::from_key("EDZ"), Some(LinkKind::Edz));
    assert_eq!(serde_json::from_str::<LinkKind>("\"device_description\"").unwrap(), LinkKind::DeviceDescription);
    assert_eq!(LinkKind::from_key("https://example.com"), None);
}

#[test]
fn the_address_suggests_the_kind() {
    for (url, kind) in [
        ("https://example.com/files/AB123.edz", LinkKind::Edz),
        ("https://example.com/cad/AB123.STEP?download=1", LinkKind::Model3d),
        ("https://example.com/AB123.dxf", LinkKind::Drawing),
        ("https://example.com/GSDML-V2.4-Acme-20240101.xml", LinkKind::DeviceDescription),
        ("https://example.com/AB123_manual_en.pdf", LinkKind::Manual),
        ("https://example.com/EU_declaration_of_conformity.pdf", LinkKind::Certificate),
        ("https://example.com/AB123.pdf", LinkKind::Datasheet),
        ("https://example.com/en/downloads/drives", LinkKind::Downloads),
        ("https://example.com/en/product/AB123", LinkKind::Other),
    ] {
        assert_eq!(LinkKind::guess(url), kind, "{url}");
    }
    assert_eq!(LinkKind::guess_named("https://example.com/doc/4711.pdf", "Operating instructions"), LinkKind::Manual);
}

#[test]
fn templates_take_the_fields_of_the_part() {
    let part = Part { number: "SIE.3RT2015-1BB41".into(), order_number: "3RT2015-1BB41".into(), type_number: "PT 2,5/1".into(), ..Default::default() };
    let t = PartLink::new(LinkKind::ProductPage, "https://example.com/p/{order_number}?t={type_number}");
    assert_eq!(t.expand(&part).url, "https://example.com/p/3RT2015-1BB41?t=PT%202%2C5%2F1");
    assert!(!t.misses_field(&part));
    assert!(t.misses_field(&Part { order_number: String::new(), ..part.clone() }));
    assert_eq!(PartLink::new(LinkKind::Downloads, "https://example.com/downloads").expand(&part).url, "https://example.com/downloads");
}

#[test]
fn the_site_names_a_link_without_a_name() {
    assert_eq!(PartLink::new(LinkKind::Other, "https://www.example.com/a/b?c").site(), "www.example.com");
    assert_eq!(PartLink::new(LinkKind::Other, " http://example.com ").site(), "example.com");
}

#[test]
fn only_web_addresses_pass_the_check() {
    let ok = vec![PartLink::new(LinkKind::Datasheet, "https://example.com/a.pdf").titled("Datasheet (German)")];
    assert!(check_links(&ok).is_ok());
    for bad in ["javascript:alert(1)", "file:///C:/a.pdf", "", "https://example.com/a b"] {
        assert!(check_links(&[PartLink::new(LinkKind::Other, bad)]).is_err(), "{bad}");
    }
    assert!(check_links(&vec![PartLink::new(LinkKind::Other, "https://example.com"); MAX_LINKS + 1]).is_err());
    assert!(check_links(&[PartLink::new(LinkKind::Other, format!("https://example.com/{}", "a".repeat(MAX_LINK_LEN)))]).is_err());
    assert!(check_links(&[PartLink::new(LinkKind::Other, "https://example.com").titled("a\nb")]).is_err());
}

#[test]
fn archive_addresses_follow_the_same_web_rules() {
    const WAYBACK: &str = "https://web.archive.org/web/20261223194350/https://pim.galco.com/Manufacturer/Thomas%20&%20Betts/TechDocument/Catalog%20Page/fittings_condcable_ranger_cp.pdf";
    assert!(is_http_url(WAYBACK));
    let ok = PartLink::new(LinkKind::Datasheet, "https://example.com/a.pdf").archived(WAYBACK);
    assert!(check_links(std::slice::from_ref(&ok)).is_ok());
    assert!(ok.archive_is_web());
    for bad in ["javascript:alert(1)", "file:///C:/a.pdf", "ftp://example.com/a.pdf", "mailto:anna@example.com", "https://example.com/a b", "https://"] {
        let link = PartLink::new(LinkKind::Datasheet, "https://example.com/a.pdf").archived(bad);
        assert!(check_links(&[link]).is_err(), "{bad}");
    }
    assert!(check_links(&[PartLink::new(LinkKind::Datasheet, "https://example.com/a.pdf").archived(format!("https://example.com/{}", "a".repeat(MAX_LINK_LEN)))]).is_err());
}

#[test]
fn archive_url_is_omitted_when_absent_and_kept_when_set() {
    let without = PartLink::new(LinkKind::Edz, "https://example.com/a.edz");
    let json = serde_json::to_string(&without).unwrap();
    assert_eq!(json, r#"{"kind":"Edz","url":"https://example.com/a.edz"}"#);
    assert_eq!(serde_json::from_str::<PartLink>(&json).unwrap(), without);
    // Catalog files written before the field stay readable.
    let old = serde_json::from_str::<PartLink>(r#"{"kind":"Datasheet","url":"https://example.com/a.pdf","title":"Sheet"}"#).unwrap();
    assert_eq!(old, PartLink::new(LinkKind::Datasheet, "https://example.com/a.pdf").titled("Sheet"));
    assert_eq!(old.archive_url, None);

    const WAYBACK: &str = "https://web.archive.org/web/20261223194350/https://example.com/a.pdf";
    let with = PartLink::new(LinkKind::Datasheet, "https://example.com/a.pdf").archived(WAYBACK);
    let json = serde_json::to_string(&with).unwrap();
    assert!(json.contains(r#""archive_url":"https://web.archive.org/web/20261223194350/https://example.com/a.pdf""#), "{json}");
    assert_eq!(serde_json::from_str::<PartLink>(&json).unwrap(), with);
}

#[test]
fn links_survive_the_text_form() {
    let links = vec![
        PartLink::new(LinkKind::ProductPage, "https://example.com/p/1"),
        PartLink::new(LinkKind::Manual, "https://example.com/m.pdf").titled("Manual (German)"),
    ];
    let text = links_to_text(&links, " | ");
    assert_eq!(text, "ProductPage https://example.com/p/1 | Manual https://example.com/m.pdf Manual (German)");
    assert_eq!(links_from_text(&text), links);
    // Without a kind the address decides.
    assert_eq!(links_from_text("https://example.com/a.edz\n\n"), vec![PartLink::new(LinkKind::Edz, "https://example.com/a.edz")]);
    // The text form of Links leaves the archived copy out.
    let archived = vec![PartLink::new(LinkKind::Datasheet, "https://example.com/a.pdf").archived("https://archive.example.com/a.pdf")];
    assert_eq!(links_to_text(&archived, " | "), "Datasheet https://example.com/a.pdf");
    assert_eq!(archive_links_to_text(&archived, " | "), "https://example.com/a.pdf https://archive.example.com/a.pdf");
}

#[test]
fn the_datasheet_field_is_the_first_datasheet_link() {
    let mut part = Part::default();
    assert_eq!(part.datasheet_url(), "");
    assert!(part.add_link(PartLink::new(LinkKind::Datasheet, "https://example.com/b.pdf")));
    assert_eq!(part.datasheet_url(), "https://example.com/b.pdf");
    part.datasheet = "https://example.com/a.pdf".into();
    assert_eq!(part.datasheet_url(), "https://example.com/a.pdf");
    // An address the part has already is not added again.
    assert!(!part.add_link(PartLink::new(LinkKind::Other, "https://example.com/a.pdf")));
    assert!(!part.add_link(PartLink::new(LinkKind::Other, " https://example.com/b.pdf")));
    assert!(!part.add_link(PartLink::new(LinkKind::Other, "")));
    let all = part.all_links();
    assert_eq!(all.len(), 2);
    assert_eq!(all[0], PartLink::new(LinkKind::Datasheet, "https://example.com/a.pdf"));
    assert_eq!(all[1].url, "https://example.com/b.pdf");
    // The archived copy of a link to the address of the datasheet field is kept.
    part.links.push(PartLink::new(LinkKind::Datasheet, "https://example.com/a.pdf").archived("https://archive.example.com/a.pdf"));
    let all = part.all_links();
    assert_eq!((all.len(), all[0].archive()), (2, Some("https://archive.example.com/a.pdf")));
}

#[test]
fn an_archived_copy_with_an_empty_field_is_left_out_alone() {
    let part = Part { order_number: "3RT/1".into(), ..Default::default() };
    let link = PartLink::new(LinkKind::ProductPage, "https://example.com/{order_number}").archived("https://archive.example.com/{type_number}");
    assert!(!link.misses_field(&part), "the link itself has its field");
    assert_eq!(link.expand(&part), PartLink::new(LinkKind::ProductPage, "https://example.com/3RT%2F1"));
    let part = Part { type_number: "PT 2".into(), ..part };
    assert_eq!(link.expand(&part).archive(), Some("https://archive.example.com/PT%202"));
}

#[test]
fn parts_without_links_keep_their_json() {
    let part = Part { number: "A".into(), ..Default::default() };
    let json = serde_json::to_string(&part).unwrap();
    assert!(!json.contains("\"links\""));
    let with = Part { links: vec![PartLink::new(LinkKind::Edz, "https://example.com/a.edz")], ..part };
    let json = serde_json::to_string(&with).unwrap();
    assert!(json.contains(r#""links":[{"kind":"Edz","url":"https://example.com/a.edz"}]"#), "{json}");
    assert_eq!(serde_json::from_str::<Part>(&json).unwrap(), with);
}
