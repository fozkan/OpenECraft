use super::*;
use crate::model::{Cable, Page, PageKind, Part, SymbolInst};

fn project() -> Project {
    let mut prj = Project::default();
    let mut page = Page::new(7, "2", "Motor", PageKind::Schematic);
    page.symbols.push(SymbolInst { id: 9, sym: "coil".into(), tag: "-K1".into(), ..Default::default() });
    prj.pages.insert(0, page);
    prj.sync_device_ids();
    prj.cables.push(Cable { tag: "-W1".into(), length: 5.0, ..Default::default() });
    prj.parts.push(Part { number: "P-1".into(), price: 12.5, width: 22.5, ..Default::default() });
    prj
}

/// The text of `prj` with `value` in place of the value at `pointer`.
fn with(prj: &Project, pointer: &str, value: Value) -> String {
    let mut json: Value = serde_json::from_str(&prj.to_json()).unwrap();
    *json.pointer_mut(pointer).unwrap_or_else(|| panic!("{pointer}")) = value;
    json.to_string()
}

/// The error of a file names the field and the objects it belongs to.
#[test]
fn a_file_without_a_number_is_refused_with_field_and_object() {
    let prj = project();
    for (pointer, path, objects) in [("/pages/0/symbols/0/pos/x", "pages[0].symbols[0].pos.x", "2, -K1"), ("/cables/0/length", "cables[0].length", "-W1"), ("/parts/0/width", "parts[0].width", "P-1")] {
        let text = with(&prj, pointer, Value::Null);
        let e = Project::read_json(&text).unwrap_err();
        assert!(e.contains(&format!("{path} ({objects})")), "{e}");
        let place = Place::not_read(&text).unwrap();
        let file: Value = serde_json::from_str(&text).unwrap();
        for (at, holds) in [("/pages/0", pointer.starts_with("/pages")), ("/cables", pointer.starts_with("/cables")), ("/parts/0", pointer.starts_with("/parts"))] {
            assert_eq!(place.is_in(file.pointer(at).unwrap().to_string().as_bytes()), holds, "{pointer} in {at}");
        }
    }
}

/// A place without a name on the way is found by the field, with or without the field of the project before it.
#[test]
fn a_number_of_the_settings_is_found_in_their_file() {
    let mut prj = project();
    prj.electrical.supply.voltage = 230.0;
    let text = with(&prj, "/electrical/supply/voltage", Value::Null);
    assert!(Project::read_json(&text).unwrap_err().contains("electrical.supply.voltage"));
    let place = Place::not_read(&text).unwrap();
    assert!(place.is_in(br#"{"supply":{"voltage":null}}"#) && place.is_in(br#"{"project":{"electrical":{"supply":{"voltage":null}}}}"#));
    assert!(!place.is_in(br#"{"supply":{"voltage":230}}"#) && !place.is_in(br#"{"voltage":null}"#) && !place.is_in(b"{"));
}

/// Prices and machine times say "unknown" with 0: the file is read, and the user is told.
#[test]
fn a_price_that_is_no_number_is_read_as_unknown_and_told() {
    let mut prj = project();
    prj.parts[0].prices.insert("CHF".into(), Default::default());
    prj.layout.manufacturing.feedback.push(Default::default());
    for (pointer, path) in [("/parts/0/price", "parts[0].price (P-1)"), ("/parts/0/prices/CHF/price", "parts[0].prices.CHF.price (P-1)"), ("/layout/manufacturing/feedback/0/time", "layout.manufacturing.feedback[0].time")] {
        for odd in [Value::Null, serde_json::json!(1e39)] {
            let (read, notes) = Project::read_json_told(&with(&prj, pointer, odd)).unwrap();
            assert!(notes.len() == 1 && notes[0].contains(path), "{notes:?}");
            assert!(read.checked_json().is_ok(), "{pointer}");
        }
    }
    // Beside another place that is missing the file stays refused, with that place.
    let mut json: Value = serde_json::from_str(&with(&prj, "/parts/0/price", Value::Null)).unwrap();
    json["cables"][0]["length"] = Value::Null;
    assert!(Project::read_json(&json.to_string()).unwrap_err().contains("cables[0].length"));
    assert_eq!(Project::read_json_told(&prj.to_json()).unwrap().1, Vec::<String>::new());
}

/// No text of a project is given to a writer that could not be read again; one read back is the project.
#[test]
fn a_number_that_is_not_finite_is_never_written() {
    type Set = fn(&mut Project, f32);
    let odd: [(&str, Set); 4] = [
        ("pages[0].symbols[0].pos.x (2, -K1)", |p, v| p.pages[0].symbols[0].pos.x = v),
        ("cables[0].length (-W1)", |p, v| p.cables[0].length = v),
        ("electrical.supply.voltage", |p, v| p.electrical.supply.voltage = v),
        // An optional number would be read back as "not set" without a word.
        ("electrical.rule_sets[0].limits.voltage_drop", |p, v| {
            p.electrical.rule_sets = vec![Default::default()];
            p.electrical.rule_sets[0].limits.voltage_drop = Some(v);
        }),
    ];
    for (place, set) in odd {
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut prj = project();
            set(&mut prj, v);
            let e = prj.checked_json().unwrap_err();
            assert!(e.contains(place), "{e}");
        }
    }
    let mut prj = project();
    prj.parts[0].price = f32::NAN;
    let read = Project::read_json(&prj.checked_json().unwrap()).unwrap();
    assert_eq!((read.parts[0].price, read.parts[0].width), (0.0, 22.5));
}

/// A number too large for its field, which the reader of a tagged value takes as infinite, opens and is told.
#[test]
fn a_number_too_large_for_its_field_is_told_on_opening_and_not_saved() {
    let mut prj = project();
    let line = openecraft_parts::Prim2d::Line { a: [0.0; 2], b: [1.0; 2] };
    prj.parts[0].model_2d = Some(openecraft_parts::Shared::new(openecraft_parts::Model2d { prims: vec![line], ..Default::default() }));
    let (read, notes) = Project::read_json_told(&with(&prj, "/parts/0/model_2d/prims/0/b/1", serde_json::json!(1e39))).unwrap();
    assert!(notes.len() == 1 && notes[0].contains("parts[0].model_2d.prims[0].b[1] (P-1)"), "{notes:?}");
    assert!(read.checked_json().unwrap_err().contains("P-1"));
}

#[test]
fn a_text_is_looked_through_only_for_numbers_too_large() {
    for text in ["1e39", "3.5E+38", "[1.2e100]", "1e038", "1000000000000000000000000000000000000000"] {
        assert!(may_be_too_large(text), "{text}");
    }
    // Wherever it stands in the blocks the text is read in.
    for before in 0..130 {
        let at = |text: &str| format!("{}{text}{}", " ".repeat(before), "e ".repeat(40));
        assert!(may_be_too_large(&at("1e39")) && may_be_too_large(&at(&"1".repeat(39))), "{before}");
        assert!(!may_be_too_large(&at("1e36")), "{before}");
        assert!(!may_be_too_large(&at(&"1".repeat(38)).replace('e', "x")), "{before}");
    }
    for text in ["1e30", "12.5e-39", "\"name39\"", "one e39", "123456789012345678901234567890", ""] {
        assert!(!may_be_too_large(text), "{text}");
    }
}

/// The copy the program keeps for itself holds the work of the user with such a number too.
#[test]
fn a_text_for_the_program_itself_keeps_a_number_no_file_can_hold() {
    let mut prj = project();
    (prj.cables[0].length, prj.pages[0].symbols[0].pos.y, prj.parts[0].width) = (f32::INFINITY, f32::NAN, 23.0);
    let text = prj.json_with_odd().unwrap();
    assert!(Project::read_json(&text).is_err(), "no other reader takes it for a project file");
    let back = Project::from_json_with_odd(&text).unwrap();
    assert!(back.cables[0].length.is_infinite() && back.pages[0].symbols[0].pos.y.is_infinite());
    assert_eq!((back.parts[0].width, back.pages[0].symbols[0].tag.as_str()), (23.0, "-K1"));
    prj.cables[0].length = f32::NEG_INFINITY;
    assert_eq!(Project::from_json_with_odd(&prj.json_with_odd().unwrap()).unwrap().cables[0].length, f32::NEG_INFINITY, "with its sign");
    // A wider field would not give it back.
    prj.layout.plot.reference = Some(crate::model::panel::GeoReference { easting: f64::NAN, ..Default::default() });
    assert!(prj.json_with_odd().is_none());
}

#[test]
fn numbers_calculations_take_are_found_wherever_they_stand() {
    let mut prj = project();
    // Only drawn, or a copy.
    let line = openecraft_parts::Prim2d::Line { a: [0.0; 2], b: [f32::NAN; 2] };
    prj.parts[0].model_2d = Some(openecraft_parts::Shared::new(openecraft_parts::Model2d { prims: vec![line], ..Default::default() }));
    prj.pages[0].texts.push(crate::model::TextItem { angle: f32::NAN, ..Default::default() });
    assert_eq!(calculated_with(&prj), Vec::<String>::new());
    prj.cables[0].length = f32::INFINITY;
    prj.electrical.supply.voltage = f32::NAN;
    prj.parts[0].width = f32::INFINITY;
    prj.parts[0].mounting_data.power_loss = f32::NAN;
    prj.pages[0].scale = f32::INFINITY;
    prj.pages[0].symbols[0].pos.x = f32::NAN;
    prj.pages[0].wires.push(crate::model::Wire { id: 11, length: f32::NAN, bend: Some([crate::geom::p(f32::NAN, 0.0); 2]), ..Default::default() });
    let found = calculated_with(&prj);
    for place in ["cables[0].length (-W1)", "electrical.supply.voltage", "parts[0].width (P-1)", "parts[0].mounting_data.power_loss (P-1)", "pages[0].scale (2)", "pages[0].symbols[0].pos (2, -K1)", "pages[0].wires[0] (2, 11)", "pages[0].wires[0].length (2, 11)"] {
        assert!(found.iter().any(|f| f == place), "{place}: {found:?}");
    }
    assert_eq!(found.len(), 8, "{found:?}");
}

/// Versions before wrote NaN as `null`, which an optional field reads as "not set": a limit that is gone lets a check pass, so
/// it is refused like a missing number; anything else is told. Data of others keeps its `null`.
#[test]
fn a_null_in_an_optional_field_is_never_silent() {
    let mut prj = project();
    prj.electrical.rule_sets.push(crate::model::rules::RuleSet { name: "Plant".into(), active: true, ..Default::default() });
    prj.parts[0].eplan_variants.push(serde_json::json!({ "symbol": null }).into());
    let sound = prj.to_json();
    let (back, told) = Project::read_json_told(&sound).unwrap();
    assert!(told.is_empty() && back.parts[0].eplan_variants == prj.parts[0].eplan_variants, "{told:?}");
    let file: Value = serde_json::from_str(&sound).unwrap();
    for limit in ["voltage_drop", "disconnect_final", "disconnect_distribution", "min_cross_section_power", "min_cross_section_control", "load_reserve", "max_unbalance"] {
        let mut file = file.clone();
        file["electrical"]["rule_sets"][0]["limits"][limit] = Value::Null;
        let e = Project::read_json(&file.to_string()).unwrap_err();
        assert!(e.contains(&format!("electrical.rule_sets[0].limits.{limit} (Plant)")) && e.contains("rescue_project"), "{e}");
    }
    let mut other = file.clone();
    other["pages"][0]["symbols"][0]["level"] = Value::Null;
    let (_, told) = Project::read_json_told(&other.to_string()).unwrap();
    assert!(told.len() == 1 && told[0].contains("pages[0].symbols[0].level") && told[0].contains("not set"), "{told:?}");
    other["pages"][0]["symbols"][0]["level"] = serde_json::json!(-3);
    let (_, told) = Project::read_json_told(&other.to_string()).unwrap();
    assert!(told.len() == 1 && told[0].contains("1 terminal levels"), "{told:?}");
}

/// Every optional number of the data is a limit ([`LIMITS`]) or listed here, as one no check misses when it is told.
#[test]
fn every_optional_number_is_known() {
    const TOLD: [&str; 37] = ["weight", "zone", "transmittance", "frame", "offset", "stock", "ordered", "margin_y", "latitude", "longitude", "mounting_origin", "mounting_size", "elevation", "angle", "size", "at", "line_weight", "column", "row", "key", "bend", "text_size", "tighter", "x", "y", "z", "below_height", "end_size", "height", "plate_height", "region", "tag_height", "tag_legend_at", "tag_min", "title_height", "row_strip", "scale"];
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut dirs = vec![src.join("model"), src.join("props"), src.join("../../openecraft-parts/src")];
    let mut files = vec![src.join("model.rs"), src.join("symbols.rs")];
    while let Some(dir) = dirs.pop() {
        for path in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
            if path.is_dir() { dirs.push(path) } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("tests.rs") { files.push(path) }
        }
    }
    let mut found = 0;
    for file in files {
        // What no file holds (a drawing being read) is no data.
        let mut data = true;
        for line in std::fs::read_to_string(&file).unwrap().lines() {
            let line = line.trim();
            if line.starts_with("#[derive(") {
                data = line.contains("Deserialize");
            }
            if !data {
                continue;
            }
            let Some((name, of)) = line.strip_prefix("pub ").and_then(|line| line.split_once(": Option<")) else { continue };
            if !line.contains("fn ") && ["f32", "f64", "[f32", "[f64"].iter().any(|n| of.starts_with(n)) {
                found += 1;
                assert!(LIMITS.contains(&name) != TOLD.contains(&name), "{} in {}: a limit a check passes without belongs into LIMITS, any other here", name, file.display());
            }
        }
    }
    assert!(found > 30, "{found}");
}

#[test]
fn what_defines_connections_and_cables_is_calculated_with() {
    let mut prj = project();
    let pg = &mut prj.pages[0];
    pg.conn_defs.push(crate::model::ConnDef { pos: crate::geom::p(f32::NAN, 1.0), ..Default::default() });
    pg.cable_defs.push(crate::model::CableDef { a: crate::geom::p(1.0, f32::NAN), ..Default::default() });
    pg.junctions.push(crate::model::Junction { pos: crate::geom::p(f32::INFINITY, 1.0), ..Default::default() });
    let odd = calculated_with(&prj);
    assert!(["conn_defs[0]", "cable_defs[0]", "junctions[0]"].iter().all(|of| odd.iter().any(|path| path.contains(of))), "{odd:?}");
}

/// The conditions of the NFPA tables are whole numbers: one that is too large or no whole number is refused, a missing
/// one is told.
#[test]
fn the_conditions_of_the_nfpa_tables_are_never_read_wrong_in_silence() {
    let mut prj = project();
    let nfpa = &mut prj.electrical.conditions.nfpa;
    (nfpa.insulation, nfpa.terminals, nfpa.conductors) = (Some(75), Some(60), Some(6));
    let (back, told) = Project::read_json_told(&prj.to_json()).unwrap();
    assert!(told.is_empty() && back.electrical.conditions.nfpa == prj.electrical.conditions.nfpa, "{told:?}");
    for field in ["insulation", "terminals", "conductors"] {
        let pointer = format!("/electrical/conditions/nfpa/{field}");
        for wrong in [serde_json::json!(1e39), serde_json::json!(5_000_000_000u64), serde_json::json!(-1), serde_json::json!(62.5)] {
            assert!(Project::read_json(&with(&prj, &pointer, wrong.clone())).is_err(), "{field} {wrong}");
        }
        let (_, told) = Project::read_json_told(&with(&prj, &pointer, Value::Null)).unwrap();
        assert!(told.len() == 1 && told[0].contains(&format!("electrical.conditions.nfpa.{field}")), "{field}: {told:?}");
    }
}
