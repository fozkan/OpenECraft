use super::*;
use crate::{default_catalog, ConnectionPoint, Exit};

#[test]
fn csv_roundtrip() {
    let parts = default_catalog();
    let csv = to_csv(&parts);
    let back = from_csv(&csv).unwrap();
    assert_eq!(parts.len(), back.len());
    for (a, b) in parts.iter().zip(&back) {
        assert_eq!(a.number, b.number);
        assert_eq!(a.functions, b.functions);
        assert_eq!(a.accessories, b.accessories);
        assert_eq!((a.accessory, a.accessory_mount, &a.fits), (b.accessory, b.accessory_mount, &b.fits), "{}", a.number);
        assert_eq!(a.description, b.description);
    }
}

#[test]
fn accessories_in_csv() {
    let part = Part { number: "OWN.AUX".into(), accessory: true, accessory_mount: crate::AccessoryMount::Left, fits: vec!["OWN.K1".into(), "OWN.K2".into()], ..Default::default() };
    let back = from_csv(&to_csv(std::slice::from_ref(&part))).unwrap();
    assert_eq!((back[0].accessory, back[0].accessory_mount, back[0].fits.clone()), (true, crate::AccessoryMount::Left, part.fits));
    // Files without the columns read plain parts.
    let plain = from_csv("Part number;Accessories
OWN.K1;OWN.AUX
").unwrap();
    assert_eq!((plain[0].accessory, plain[0].accessory_mount, plain[0].accessories.clone()), (false, crate::AccessoryMount::Auto, vec!["OWN.AUX".to_string()]));
}

#[test]
fn required_accessories_and_variants_in_csv() {
    let base = Part { number: "OWN.K1".into(), description: "Contactor".into(), accessories: vec!["OWN.AUX".into(), "OWN.SUP".into()], required_accessories: vec!["OWN.SUP".into()], ..Default::default() };
    let variant = Part { number: "OWN.K1-24V".into(), variant_of: "OWN.K1".into(), voltage: "24 V".into(), ..Default::default() };
    let back = from_csv(&to_csv(&[base.clone(), variant.clone()])).unwrap();
    assert_eq!((back[0].accessories.clone(), back[0].required_accessories.clone()), (base.accessories, base.required_accessories));
    assert_eq!((back[1].variant_of.as_str(), back[1].voltage.as_str()), ("OWN.K1", "24 V"));
    // The variant row keeps what it leaves empty at its default, so it takes it from its base.
    assert_eq!(&crate::variant::resolve(&back[1], &|n| back.iter().find(|p| p.number == n)).description, "Contactor");
    assert_eq!(back[1], variant, "a sparse variant reads back as it was written");
    // A required accessory is an accessory, also when the file lists it in one column only.
    let only = from_csv("Part number;Accessories;Required accessories\nOWN.K2;OWN.AUX;OWN.SUP, OWN.AUX\n").unwrap();
    assert_eq!((only[0].accessories.clone(), only[0].required_accessories.clone()), (vec!["OWN.AUX".to_string(), "OWN.SUP".to_string()], vec!["OWN.SUP".to_string(), "OWN.AUX".to_string()]));
    // Files without the columns (older exports) have neither.
    let old = from_csv("Part number;Accessories\nOWN.K3;OWN.AUX\n").unwrap();
    assert!(old[0].required_accessories.is_empty() && old[0].variant_of.is_empty());
}

#[test]
fn part_numbers_with_a_comma_keep_it_in_csv() {
    let part = Part { number: "PXC.T".into(), accessories: vec!["PXC.UT2,5-BU".into(), "PXC.D".into()], required_accessories: vec!["PXC.UT2,5-BU".into()], fits: vec!["PXC.UT2,5".into()], ..Default::default() };
    let back = from_csv(&to_csv(std::slice::from_ref(&part))).unwrap();
    assert_eq!((&back[0].accessories, &back[0].required_accessories, &back[0].fits), (&part.accessories, &part.required_accessories, &part.fits));
    // Without a comma in a number the cells stay as older versions write them.
    assert!(to_csv(&[Part { number: "X".into(), accessories: vec!["A".into(), "B".into()], ..Default::default() }]).contains(";A,B;"));
}

#[test]
fn a_variant_that_only_requires_an_accessory_keeps_the_accessories_of_its_base() {
    let base = Part { number: "OWN.K1".into(), accessories: vec!["OWN.A".into(), "OWN.B".into()], ..Default::default() };
    let variant = Part { number: "OWN.K1-24V".into(), variant_of: "OWN.K1".into(), required_accessories: vec!["OWN.A".into()], ..Default::default() };
    let back = from_csv(&to_csv(&[base, variant.clone()])).unwrap();
    assert_eq!(back[1], variant, "the variant row reads back as it was written");
    let resolved = crate::variant::resolve(&back[1], &|n| back.iter().find(|p| p.number == n));
    assert_eq!((resolved.accessories.clone(), resolved.required_accessories.clone()), (vec!["OWN.A".to_string(), "OWN.B".to_string()], vec!["OWN.A".to_string()]));
}

#[test]
fn json_import() {
    let db = PartsDb::default();
    let json = serde_json::to_string(&db).unwrap();
    assert_eq!(import(&json).unwrap().len(), db.len());
}

#[test]
fn connection_points_in_csv() {
    let mut part = Part { number: "OWN.K1".into(), ..Default::default() };
    part.connection_points = vec![
        ConnectionPoint { pin: "A1".into(), pos: [5.5, 0.0, 60.0], exit: Exit::Up, ..Default::default() },
        ConnectionPoint { pin: "14".into(), pos: [40.0, 74.0, 55.25], exit: Exit::Down, ..Default::default() },
    ];
    let csv = to_csv(std::slice::from_ref(&part));
    let header = csv.lines().next().unwrap();
    assert!(header.contains(";Connection points;Catalog;Lifecycle;Successor;Clearance top;") && header.ends_with(";Terminal type;Wall mounting;Floor mounting;Restricted areas;Mounting points;Components;Accessory;Accessory mounting;Fits;Links;Required accessories;Variant of;Variant;Archive links;Accessory list;Descriptions;Notes;Prices;Variant rule;Discrepancies"));
    assert!(csv.contains("A1:5.5/0/60/up|14:40/74/55.25/down"));
    assert_eq!(from_csv(&csv).unwrap()[0].connection_points, part.connection_points);
    // Files without the column (older exports) have no points.
    let old = "Part number;Description
OWN.K2;Relay
";
    assert!(from_csv(old).unwrap()[0].connection_points.is_empty());
}


#[test]
fn typed_mounting_data_in_csv() {
    let mut part = Part { number: "X.1".into(), ..Default::default() };
    part.mounting_data.power_loss = 7.5;
    part.mounting_data.set("Mounting holes", "M5: 9,12; 69,72");
    part.mounting_data.set("Door cutout", "Ø30.5");
    assert!(part.mounting_data.set("Front cutout", "45 x 60 @ 0/-10"));
    assert_eq!(part.mounting_data.front_cutouts.len(), 1);
    let csv = to_csv(std::slice::from_ref(&part));
    assert!(csv.lines().next().unwrap().contains(";Front cutout;"), "{csv}");
    let back = from_csv(&csv).unwrap();
    assert_eq!(back[0].mounting_data, part.mounting_data);
    // Values that cannot be read stay in the technical data.
    let text = "Part number;Power loss;Door cutout\nY.1;a lot;Ø22.5\n";
    let y = &from_csv(text).unwrap()[0];
    assert_eq!(y.mounting_data.door_cutouts, [crate::PlacedCutout::centered(crate::Cutout::Round { d: 22.5 })]);
    assert_eq!(y.tech_data, "Power loss: a lot");
}

#[test]
fn import_moves_technical_data_into_typed_fields() {
    let text = "Part number;Technical data\nZ.1;\"Power loss: 4 W\nCoil voltage: 24 V\"\n";
    let z = &crate::import(text).unwrap()[0];
    assert_eq!(z.mounting_data.power_loss, 4.0);
    assert_eq!(z.tech_data, "Coil voltage: 24 V");
}

#[test]
fn assembly_components_in_csv() {
    let mut part = Part { number: "ASM.1".into(), ..Default::default() };
    part.components = vec![crate::Component { number: "A".into(), quantity: 2.0 }, crate::Component { number: "B".into(), quantity: 1.0 }];
    let csv = to_csv(std::slice::from_ref(&part));
    assert!(csv.contains("A:2|B"));
    assert_eq!(from_csv(&csv).unwrap()[0].components, part.components);
    assert_eq!(crate::components_from_text("X:1,5 | Y"), vec![crate::Component { number: "X".into(), quantity: 1.5 }, crate::Component { number: "Y".into(), quantity: 1.0 }]);
}

#[test]
fn links_in_csv() {
    let mut part = Part { number: "L.1".into(), datasheet: "https://example.com/l1.pdf".into(), ..Default::default() };
    part.links = vec![crate::PartLink::new(crate::LinkKind::ProductPage, "https://example.com/p/L1"), crate::PartLink::new(crate::LinkKind::Edz, "https://example.com/L1.edz").titled("EPLAN macro")];
    let csv = to_csv(std::slice::from_ref(&part));
    assert!(csv.contains("ProductPage https://example.com/p/L1 | Edz https://example.com/L1.edz EPLAN macro"), "{csv}");
    let back = &from_csv(&csv).unwrap()[0];
    assert_eq!((back.datasheet.as_str(), &back.links), (part.datasheet.as_str(), &part.links));
}

fn source_claim(value: &str, source: &str) -> crate::PartSource {
    crate::PartSource { value: value.into(), source: source.into(), url: "https://example.com/p".into(), retrieved: "2026-12-01".into(), ..Default::default() }
}

#[test]
fn discrepancies_round_trip_in_csv() {
    let part = Part {
        number: "LEV.ET563-W".into(),
        description: "NEMA 5-15R receptacle".into(),
        discrepancies: vec![crate::Discrepancy {
            field: "description".into(),
            reason: "The specs table and the NEMA badge give 5-15R; the description names 5-20R.".into(),
            sources: vec![source_claim("NEMA 5-20R", "Leviton product page, description"), source_claim("NEMA 5-15R", "Leviton product page, specs")],
        }],
        ..Default::default()
    };
    let csv = to_csv(std::slice::from_ref(&part));
    assert!(csv.lines().next().unwrap().ends_with(";Discrepancies"), "{csv}");
    assert!(csv.contains("description") && csv.contains("NEMA 5-20R"), "{csv}");
    assert_eq!(from_csv(&csv).unwrap()[0].discrepancies, part.discrepancies);
}

#[test]
fn several_discrepancies_and_archive_urls_round_trip_in_csv() {
    let part = Part {
        number: "PASA.SS720".into(),
        description: "Wall plate".into(),
        discrepancies: vec![
            crate::Discrepancy {
                field: "tech_data".into(),
                reason: "The MasterSpec lists both magnetic and non-magnetic; the part keeps the value of the drawing.".into(),
                sources: vec![
                    crate::PartSource { archive_url: Some("https://web.archive.org/web/2026/https://example.com/ms".into()), ..source_claim("magnetic", "Pass & Seymour MasterSpec") },
                    source_claim("non-magnetic", "Pass & Seymour MasterSpec, other paragraph"),
                ],
            },
            crate::Discrepancy {
                field: "mounting_data.hole_thread".into(),
                reason: "The opening is given as 1.59 in and as 1.5938 in; the part keeps 1.5938 in.".into(),
                sources: vec![source_claim("1.59 in", "Pass & Seymour MasterSpec"), source_claim("1.5938 in", "Pass & Seymour MasterSpec, drawing")],
            },
        ],
        ..Default::default()
    };
    let back = from_csv(&to_csv(std::slice::from_ref(&part))).unwrap();
    assert_eq!(back[0].discrepancies, part.discrepancies);
    assert_eq!(back[0].discrepancies[0].sources[0].archive(), Some("https://web.archive.org/web/2026/https://example.com/ms"));
    assert_eq!(back[0].discrepancies[0].sources[1].archive_url, None);
}

#[test]
fn discrepancy_csv_keeps_empty_values_and_special_characters() {
    let part = Part {
        number: "X.1".into(),
        discrepancies: vec![crate::Discrepancy {
            field: "description".into(),
            reason: "Kept \"as-is\"; the note says a, b\nand c.".into(),
            sources: vec![
                crate::PartSource { value: String::new(), source: "page, specs".into(), url: "https://example.com/a?q=1,2".into(), archive_url: Some(String::new()), retrieved: String::new() },
                crate::PartSource { value: "say \"hello\"; 1,2".into(), source: "line\nbreak".into(), url: String::new(), archive_url: None, retrieved: "2026-12-01".into() },
            ],
        }],
        ..Default::default()
    };
    let csv = to_csv(std::slice::from_ref(&part));
    assert_eq!(from_csv(&csv).unwrap()[0].discrepancies, part.discrepancies);
}

#[test]
fn csv_without_discrepancies_leaves_them_empty() {
    let plain = Part { number: "L.1".into(), description: "Receptacle".into(), ..Default::default() };
    let csv = to_csv(std::slice::from_ref(&plain));
    let row = csv.lines().nth(1).unwrap();
    assert!(row.ends_with(';'), "{csv}");
    assert!(!row.contains("[]"), "{csv}");
    assert!(from_csv(&csv).unwrap()[0].discrepancies.is_empty());
    // Files without the column (older exports) and an empty cell have none.
    let old = from_csv("Part number;Description\nL.2;Relay\n").unwrap();
    assert!(old[0].discrepancies.is_empty());
    let empty = from_csv("Part number;Discrepancies\nL.3;\nL.4;[]\n").unwrap();
    assert!(empty[0].discrepancies.is_empty() && empty[1].discrepancies.is_empty());
}

#[test]
fn malformed_discrepancies_are_refused() {
    let err = from_csv("Part number;Discrepancies\nL.5;{not json\n").unwrap_err();
    assert!(err.contains("discrepancies of 'L.5'"), "{err}");
    let err = from_csv("Part number;Discrepancies\nL.6;{\"field\":\"description\"}\n").unwrap_err();
    assert!(err.contains("discrepancies of 'L.6'"), "{err}");
}

#[test]
fn archive_links_in_csv() {
    const WAYBACK: &str = "https://web.archive.org/web/20261223194350/https://example.com/l1.pdf";
    let mut part = Part { number: "L.1".into(), ..Default::default() };
    part.links = vec![
        crate::PartLink::new(crate::LinkKind::Datasheet, "https://example.com/l1.pdf").archived(WAYBACK),
        crate::PartLink::new(crate::LinkKind::ProductPage, "https://example.com/p/L1"),
        crate::PartLink::new(crate::LinkKind::Edz, "https://example.com/L1.edz").titled("EPLAN macro").archived("https://web.archive.org/web/2026/https://example.com/L1.edz"),
    ];
    let csv = to_csv(std::slice::from_ref(&part));
    // The Links column stays as older versions write it.
    assert!(csv.contains("Datasheet https://example.com/l1.pdf | ProductPage https://example.com/p/L1 | Edz https://example.com/L1.edz EPLAN macro"), "{csv}");
    assert!(csv.contains(&format!("https://example.com/l1.pdf {WAYBACK} | https://example.com/L1.edz https://web.archive.org/web/2026/https://example.com/L1.edz")), "{csv}");
    let back = &from_csv(&csv).unwrap()[0];
    assert_eq!(&back.links, &part.links);
}

#[test]
fn archive_links_match_by_address_when_links_are_reordered() {
    let text = "Part number;Links;Archive links\nL.2;ProductPage https://example.com/p | Datasheet https://example.com/a.pdf;https://example.com/a.pdf https://archive.example.com/a.pdf | https://example.com/p https://archive.example.com/p\n";
    let back = &from_csv(text).unwrap()[0];
    assert_eq!(back.links[0].archive(), Some("https://archive.example.com/p"));
    assert_eq!(back.links[1].archive(), Some("https://archive.example.com/a.pdf"));
}

/// A link to the address of the datasheet field holds the archived copy of the datasheet: import keeps it.
#[test]
fn the_archived_copy_of_the_datasheet_field_survives_csv() {
    const SHEET: &str = "https://example.com/a.pdf";
    let link = crate::PartLink::new(crate::LinkKind::Datasheet, SHEET).titled("Data").archived("https://archive.example.com/a.pdf");
    let part = Part { number: "L.6".into(), datasheet: SHEET.into(), links: vec![link], ..Default::default() };
    let back = &from_csv(&to_csv(std::slice::from_ref(&part))).unwrap()[0];
    assert_eq!((back.datasheet.as_str(), &back.links), (SHEET, &part.links));
    assert_eq!(back.all_links()[0].archive(), Some("https://archive.example.com/a.pdf"));
    // Without an archived copy the link says nothing the field does not.
    let plain = Part { links: vec![crate::PartLink::new(crate::LinkKind::Datasheet, SHEET)], ..part };
    assert!(from_csv(&to_csv(std::slice::from_ref(&plain))).unwrap()[0].links.is_empty());
}

#[test]
fn a_bar_in_an_archive_address_does_not_cut_it() {
    let link = crate::PartLink::new(crate::LinkKind::Datasheet, "https://example.com/a.pdf").archived("https://archive.example.com/?q=a|b");
    let part = Part { number: "L.7".into(), links: vec![link], ..Default::default() };
    let back = &from_csv(&to_csv(std::slice::from_ref(&part))).unwrap()[0];
    assert_eq!(back.links[0].archive(), Some("https://archive.example.com/?q=a%7Cb"));
}

#[test]
fn csv_without_archive_links_leaves_them_empty() {
    let old = from_csv("Part number;Links\nL.3;Datasheet https://example.com/a.pdf\n").unwrap();
    assert_eq!(old[0].links, [crate::PartLink::new(crate::LinkKind::Datasheet, "https://example.com/a.pdf")]);
    assert_eq!(old[0].links[0].archive_url, None);
}

#[test]
fn malformed_or_unmatched_archive_links_are_ignored() {
    let text = "Part number;Links;Archive links\nL.4;Datasheet https://example.com/a.pdf | ProductPage https://example.com/p;only-one-token | https://example.com/missing https://archive.example.com/missing | https://example.com/a.pdf https://archive.example.com/a.pdf extra | https://example.com/a.pdf https://archive.example.com/a.pdf\n";
    let back = &from_csv(text).unwrap()[0];
    assert_eq!(back.links[0].archive(), Some("https://archive.example.com/a.pdf"));
    assert_eq!(back.links[1].archive_url, None);
    // Like the Links column, an address that is no web address is kept and refused later.
    let kept = from_csv("Part number;Links;Archive links\nL.5;Datasheet https://example.com/a.pdf;https://example.com/a.pdf javascript:alert(1)\n").unwrap();
    assert_eq!(kept[0].links[0].archive(), Some("javascript:alert(1)"));
    assert!(!kept[0].links[0].archive_is_web());
}

#[test]
fn comment_lines_before_the_header_are_skipped() {
    let parts = [Part { number: "A-1".into(), description: "Relay".into(), ..Default::default() }];
    let text = format!("# format=openecraft-parts;server_version=0.1.2\n#second\n{}", to_csv(&parts));
    let read = import(&text).unwrap();
    assert_eq!(read.len(), 1);
    assert_eq!((read[0].number.as_str(), read[0].description.as_str()), ("A-1", "Relay"));
}

#[test]
fn numbers_that_are_not_finite_read_as_zero() {
    let back = from_csv("Part number;Price;Width;Height;Depth;Weight
OWN.K1;NaN;inf;-inf;nan;1,5
").unwrap();
    let p = &back[0];
    assert_eq!((p.price, p.width, p.height, p.depth, p.weight), (0.0, 0.0, 0.0, 0.0, 1.5));
    assert_eq!(*p, back[0].clone(), "a part equals its clone");
}

#[test]
fn a_slash_in_the_part_number_is_kept_in_csv() {
    let part = Part { number: "WAGO.750-306/000-005".into(), description: "End module".into(), accessories: vec!["TB.LNPG/M63".into()], ..Default::default() };
    let csv = to_csv(std::slice::from_ref(&part));
    assert!(csv.contains("WAGO.750-306/000-005"), "{csv}");
    let back = from_csv(&csv).unwrap();
    assert_eq!(back[0].number, "WAGO.750-306/000-005");
    assert_eq!(back[0].accessories, ["TB.LNPG/M63"]);
}

#[test]
fn a_whole_variant_comes_back_whole() {
    let base = Part { number: "OWN.K1".into(), accessories: vec!["OWN.A".into()], weight: 2.0, ..Default::default() };
    let variant = Part { number: "OWN.K1-24V".into(), variant_of: "OWN.K1".into(), variant: "24V".into(), ..Default::default() };
    let back = from_csv(&to_csv(&[base, variant])).unwrap();
    assert_eq!((back[1].variant_of.as_str(), back[1].variant.as_str()), ("OWN.K1", "24V"));
    let whole = crate::variant::resolve(&back[1], &|n| back.iter().find(|p| p.number == n));
    assert!(whole.accessories.is_empty() && whole.weight == 0.0, "nothing is taken from the base");
}

#[test]
fn erp_and_pdm_numbers_have_columns_only_when_a_part_has_one() {
    let plain = Part { number: "ACME.1".into(), ..Default::default() };
    assert!(!to_csv(std::slice::from_ref(&plain)).contains("ERP number"), "a file without them is written as before");
    let numbered = Part { number: "ACME.2".into(), erp_number: "100-200".into(), pdm_number: "D 7".into(), ..Default::default() };
    let back = from_csv(&to_csv(&[plain.clone(), numbered.clone()])).unwrap();
    assert_eq!(back.iter().map(|p| (p.erp_number.as_str(), p.pdm_number.as_str())).collect::<Vec<_>>(), [("", ""), ("100-200", "D 7")]);
    let json = serde_json::to_string(&plain).unwrap();
    assert!(!json.contains("erp_number") && !json.contains("pdm_number"), "{json}");
    assert_eq!(serde_json::from_str::<Part>(&serde_json::to_string(&numbered).unwrap()).unwrap(), numbered);
}

#[test]
fn the_class_has_columns_only_when_a_part_has_one() {
    let plain = Part { number: "ACME.1".into(), ..Default::default() };
    assert!(!to_csv(std::slice::from_ref(&plain)).contains("Class"), "a file without them is written as before");
    let class = crate::classes::PartClass { system: "TEST-1.0".into(), code: "12-01".into(), name: "Blinkers; round".into() };
    let classed = Part { number: "ACME.2".into(), class, ..Default::default() };
    let back = from_csv(&to_csv(&[plain.clone(), classed.clone()])).unwrap();
    assert!(back[0].class.is_empty());
    assert_eq!(back[1].class, classed.class);
    assert!(!serde_json::to_string(&plain).unwrap().contains("class"));
    assert_eq!(serde_json::from_str::<Part>(&serde_json::to_string(&classed).unwrap()).unwrap(), classed);
}

#[test]
fn the_symbols_of_the_functions_have_a_column_only_when_a_part_names_one() {
    let plain = Part { number: "ACME.1".into(), functions: vec![FunctionTemplate::new(FnKind::Coil, "A1 A2")], ..Default::default() };
    assert!(!to_csv(std::slice::from_ref(&plain)).contains("Function symbols"), "a file without them is written as before");
    let mut named = Part { number: "ACME.2".into(), functions: vec![FunctionTemplate::new(FnKind::Coil, "A1 A2"), FunctionTemplate::new(FnKind::No, "13 14"), FunctionTemplate::new(FnKind::Nc, "21 22")], ..Default::default() };
    named.functions[1].symbol = "user:a|b;c".into();
    named.set_default_function(Some(2));
    let back = from_csv(&to_csv(&[plain.clone(), named.clone()])).unwrap();
    assert_eq!((&back[0].functions, &back[1].functions), (&plain.functions, &named.functions));
}
