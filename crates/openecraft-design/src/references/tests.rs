use super::*;
use crate::geom::{p, P};
use crate::model::Page;
use crate::symlib::UserSymbol;
use crate::symbols::{Anchor, BlockAlign, ContactKind, FieldKind, PropertyBlock};

fn circuit() -> Project {
    // Else done by the first index, which a test may not have built yet.
    install();
    let mut prj = Project::default();
    prj.symbols.extend([
        UserSymbol { key: "user:main".into(), func: Func::Main { mirror: false }, ..Default::default() },
        UserSymbol { key: "user:aux".into(), func: Func::Aux(ContactKind::No), show_tag: false,
            prims: vec![Prim::PropertyBlock(PropertyBlock { rows: vec![BlockRow::Field(FieldKind::Tag), BlockRow::Property(PROPERTY.into())],
                pos:p(0.,0.),step:p(0.,3.),size:2.,anchor:Anchor::Left,angle:0.,align:BlockAlign::Start,color:None })], ..Default::default() },
    ]);
    prj.pages = vec![Page::new(0, "11", "", crate::model::PageKind::Schematic), Page::new(0, "12", "", crate::model::PageKind::Schematic)].into();
    prj.pages[0].symbols = vec![SymbolInst { id: 1, sym: "user:main".into(), tag: "-K1".into(), pos: p(40., 40.), ..Default::default() }];
    prj.pages[1].symbols = vec![SymbolInst { id: 2, sym: "user:aux".into(), tag: "-K1".into(), pos: p(80., 40.), ..Default::default() }];
    prj
}

#[test]
fn fields_follow_page_edits_and_missing_main_functions_after_reopen() {
    let mut prj = circuit();
    let expected = Index::build(&prj).devices["-K1"].mains[0].reference_from(&prj, 1);
    assert_eq!(property(&prj, 1, &prj.pages[1].symbols[0], PROPERTY), expected);
    let def = prj.symbol("user:aux").unwrap();
    assert!(has_field(&def, &prj.pages[1].symbols[0]));
    prj.pages[0].name = "37a".into();
    prj = Project::from_json(&prj.to_json()).unwrap();
    let current = property(&prj, 1, &prj.pages[1].symbols[0], PROPERTY);
    assert!(current.contains("37a"));assert!(!current.contains("/11."));
    prj.pages[0].symbols.clear();
    assert_eq!(property(&prj, 1, &prj.pages[1].symbols[0], PROPERTY), "?");
}

#[test]
fn computed_property_cannot_be_frozen_by_stored_values_or_written() {
    let mut prj = circuit();
    prj.pages[1].symbols[0].values.insert(PROPERTY.into(), "old cached sheet".into());
    let object = crate::properties::Object::Function(2);
    assert_eq!(crate::properties::get(&prj, &object, PROPERTY), property(&prj, 1, &prj.pages[1].symbols[0], PROPERTY));
    assert!(crate::properties::set(&mut prj, &object, PROPERTY, "stale").is_err());
}

#[test]
fn placeholders_without_value_take_their_separator_along() {
    let value = |name: &str| match name {
        "a" => Some("A".to_string()),
        "b" | "c" => Some(String::new()),
        _ => None,
    };
    assert_eq!(fill("{a}:{b} {a}", value), "A:A");
    assert_eq!(fill("{b}:{a}", value), "A");
    assert_eq!(fill("{a}:{b}", value), "A");
    assert_eq!(fill("{b}:{c}", value), "");
    assert_eq!(fill("({a}) {x} {a", value), "(A) {x} {a");
    assert_eq!(fill("{{a}}", value), "{A}");
}

/// Interruption points `L+` on page 1 (`=SUP+C1`) and page 3 (`=DIS+C1`), where the
/// conductor runs to terminal `1` (connection point `a`) of `=SUP+C1-XD1`.
fn interrupted() -> Project {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "3", "", crate::model::PageKind::Schematic));
    for (page, function) in [(0, "SUP"), (1, "DIS")] {
        prj.pages[page].function = function.into();
        prj.pages[page].location = "C1".into();
        prj.pages[page].symbols.push(SymbolInst { id: page as u64 + 1, sym: "intr".into(), pos: p(20., 100.), label: "L+".into(), ..Default::default() });
    }
    prj.pages[1].symbols.push(SymbolInst { id: 3, sym: "term".into(), pos: p(60., 104.), tag: "=SUP+C1-XD1".into(), label: "1".into(), pins: vec!["a".into(), String::new()], ..Default::default() });
    prj.pages[1].wires.push(crate::model::Wire { id: 4, a: p(20., 100.), b: p(60., 100.), ..Default::default() });
    prj
}

fn shown(prj: &Project) -> String {
    let def = prj.symbol("intr").unwrap();
    text(&of_symbol(prj, &Index::build(prj), 0, &def, &prj.pages[0].symbols[0]))
}

#[test]
fn interruption_points_name_the_device_their_conductor_lands_on() {
    let mut prj = interrupted();
    let idx = Index::build(&prj);
    let reference = idx.interruptions["L+"].iter().find(|l| l.page == 1).unwrap().reference_from(&prj, 0);
    assert!(reference.starts_with("=DIS+C1/3."), "{reference}");
    assert_eq!(shown(&prj), reference);
    prj.xref.interruption_text = "{device}:{pin} {ref}".into();
    assert_eq!(shown(&prj), format!("=SUP+C1-XD1:1:a {reference}"));
    prj.xref.interruption_text = "{device.short}:{pin}".into();
    assert_eq!(shown(&prj), "-XD1:1:a");
    let column = crate::frame::column_of(&prj, 1, p(20., 100.));
    prj.pages[0].symbols[0].values.insert(TEXT_PROPERTY.into(), "{label} {page}.{column}".into());
    assert_eq!(shown(&prj), format!("L+ 3.{column}"));
    prj.pages[0].symbols[0].values.clear();
    // A tag entered on the page of the device gets that page's structure.
    prj.pages[1].symbols[1].tag = "-XD1".into();
    prj.pages[1].symbols[1].level = Some(2);
    prj.pages[1].symbols[1].pins[0].clear();
    prj.xref.interruption_text = "{device}:{pin}".into();
    assert_eq!(shown(&prj), "=DIS+C1-XD1:1@2");
    prj.xref.interruption_text = "{device.short}:{pin}".into();
    assert_eq!(shown(&prj), "=DIS-XD1:1@2");
    // Without a device the reference stands alone.
    prj.pages[1].wires.clear();
    prj.xref.interruption_text = "{device}:{pin} {ref}".into();
    assert_eq!(shown(&prj), reference);
    prj.xref.interruption_text = "{device.short}:{pin}".into();
    assert_eq!(shown(&prj), reference);
}

/// A line `001` cut between a shut-off valve on page 1 and another on page 4, and the conductor of [`interrupted`].
fn cut_line() -> Project {
    let mut prj = interrupted();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "4", "", crate::model::PageKind::Schematic));
    let pin = prj.symbol("fl_shutoff").unwrap().pin_world(0, P::default(), 0, false);
    for (page, id, at) in [(0, 10, p(60., 60.)), (2, 20, p(100., 140.))] {
        prj.pages[page].symbols.push(SymbolInst { id, sym: "intr".into(), pos: at, label: "001".into(), ..Default::default() });
        let end = at + p(40., 0.);
        prj.pages[page].symbols.push(SymbolInst { id: id + 1, sym: "fl_shutoff".into(), pos: end - pin, tag: format!("-QM{id}"), ..Default::default() });
        prj.pages[page].wires.push(crate::model::Wire { id: id + 2, a: at, b: end, ..Default::default() });
    }
    prj
}

/// The cross reference of the symbol `id` on a page.
fn shown_at(prj: &Project, page: usize, id: u64) -> String {
    let def = prj.symbol("intr").unwrap();
    text(&of_symbol(prj, &Index::build(prj), page, &def, prj.pages[page].symbols.iter().find(|s| s.id == id).unwrap()))
}

#[test]
fn points_on_fluid_lines_are_marked_after_iso_1219() {
    let mut prj = cut_line();
    let conductor = shown(&prj);
    prj.xref.fluid_interruption_text = crate::model::ISO_1219_INTERRUPTION_TEXT.into();
    let place = |prj: &Project, page: usize, pos: P| format!("{}/{}", crate::frame::row_at(prj, page, pos).unwrap(), crate::frame::column_at(prj, page, pos).unwrap());
    let (first, second) = (place(&prj, 0, p(60., 60.)), place(&prj, 2, p(100., 140.)));
    assert_ne!(first, second);
    let name = prj.pages[0].name.clone();
    assert_eq!((shown_at(&prj, 0, 10), shown_at(&prj, 2, 20)), (format!("001-P4-{second}"), format!("001-P{name}-{first}")), "the medium of the project: compressed air");
    assert_eq!(shown(&prj), conductor, "a conductor keeps the text of the others");
    // The medium set on the line on one of the pages counts for both ends.
    prj.pages[2].wires[0].medium = Some(Medium::HydraulicOil);
    assert_eq!((shown_at(&prj, 0, 10), shown_at(&prj, 2, 20)), (format!("001-H4-{second}"), format!("001-H{name}-{first}")));
    // Both follow the page and the place of the other.
    prj.pages[2].name = "7".into();
    assert_eq!(shown_at(&prj, 0, 10), format!("001-H7-{second}"));
    // A medium of a building has no letter.
    prj.pages[2].wires[0].medium = Some(Medium::HotWater);
    assert_eq!(shown_at(&prj, 0, 10), format!("001-7-{second}"));
    // A text of the point's own comes first and can use the placeholders too; on a conductor the medium is empty.
    prj.pages[0].symbols.iter_mut().find(|s| s.id == 10).unwrap().values.insert(TEXT_PROPERTY.into(), "{page}{row}".into());
    assert_eq!(shown_at(&prj, 0, 10), format!("7{}", &second[..1]));
    prj.xref.interruption_text = "{medium}{page}".into();
    assert_eq!(shown(&prj), "3");
}

#[test]
fn both_ends_of_a_line_show_the_same_medium_when_its_wires_disagree() {
    let mut prj = cut_line();
    prj.xref.fluid_interruption_text = "{medium}".into();
    prj.pages[0].wires.iter_mut().find(|w| w.id == 12).unwrap().medium = Some(Medium::Coolant);
    prj.pages[2].wires.iter_mut().find(|w| w.id == 22).unwrap().medium = Some(Medium::HydraulicOil);
    assert_eq!((shown_at(&prj, 0, 10), shown_at(&prj, 2, 20)), ("C".to_string(), "C".to_string()));
}

#[test]
fn a_fluid_line_that_ends_on_another_page_only_is_one_on_both() {
    let mut prj = cut_line();
    prj.xref.fluid_interruption_text = "{medium}{page}".into();
    prj.pages[0].wires.clear();
    assert_eq!(shown_at(&prj, 0, 10), "P4");
    prj.pages[2].wires.clear();
    assert!(shown_at(&prj, 0, 10).contains("/4."), "without a device the text of the others");
}

#[test]
fn every_placeholder_of_interruption_points_is_known() {
    let prj = cut_line();
    for name in PLACEHOLDERS {
        let mut prj = prj.clone();
        prj.xref.fluid_interruption_text = format!("x{{{name}}}");
        assert!(!shown_at(&prj, 0, 10).contains('{'), "{name}");
    }
}

#[test]
fn the_text_of_interruption_points_is_saved_only_when_it_differs() {
    let mut prj = interrupted();
    assert!(!prj.to_json().contains("interruption_text"));
    prj.xref.interruption_text = "{device.short}:{pin} {ref}".into();
    prj.xref.fluid_interruption_text = "{medium}{page}".into();
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(back.xref.fluid_interruption_text, "{medium}{page}");
    assert_eq!(back.xref.interruption_text, "{device.short}:{pin} {ref}");
    assert_eq!(Project::from_json(&interrupted().to_json()).unwrap().xref.interruption_text, crate::model::DEFAULT_INTERRUPTION_TEXT);
}

/// A PLC card `-A1` drawn as a box on page 1 and its inputs and outputs on page 2.
fn plc_card() -> Project {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "", crate::model::PageKind::Schematic));
    prj.pages[0].symbols.push(SymbolInst { id: 10, sym: "plcbox_di8".into(), tag: "-A1".into(), pos: p(60., 80.), ..Default::default() });
    for (id, sym, x, label) in [(11, "plc_out", 200., "Q0.0"), (12, "plc_in", 60., "I0.0")] {
        prj.pages[1].symbols.push(SymbolInst { id, sym: sym.into(), tag: "-A1".into(), label: label.into(), pos: p(x, 180.), ..Default::default() });
    }
    prj
}

#[test]
fn plc_points_and_the_main_function_of_their_card_refer_to_each_other() {
    let prj = plc_card();
    let idx = Index::build(&prj);
    let refs = |page: usize, i: usize| {
        let s = &prj.pages[page].symbols[i];
        of_symbol(&prj, &idx, page, &prj.symbol(&s.sym).unwrap(), s)
    };
    let card = idx.devices["-A1"].mains[0].reference_from(&prj, 1);
    assert_eq!(refs(1, 0), [Reference { text: card.clone(), page: Some(0), sym_id: 10 }]);
    assert_eq!(refs(1, 1), [Reference { text: card, page: Some(0), sym_id: 10 }]);
    // The card lists its points in schematic order, like the contacts of a coil.
    let points: Vec<String> = [12, 11].map(|id| {
        let loc = idx.devices["-A1"].plc_points.iter().find(|l| l.sym_id == id).unwrap();
        loc.reference_from(&prj, 0)
    }).into();
    assert_eq!(refs(0, 0).iter().map(|r| r.text.clone()).collect::<Vec<_>>(), points);
    assert!(refs(0, 0).iter().all(|r| r.page == Some(1)));
    // Without a main function the points refer to nothing (and ask for nothing).
    let mut alone = plc_card();
    alone.pages[0].symbols.clear();
    let idx = Index::build(&alone);
    let s = &alone.pages[1].symbols[0];
    assert!(of_symbol(&alone, &idx, 1, &alone.symbol(&s.sym).unwrap(), s).is_empty());
}

/// Main function `-K1` on page 1, its contacts (symbol key, designations, x) on page 2.
fn contactor(contacts: &[(&str, &[&str], f32)]) -> Project {
    // A page has private drawn fields: set the rest on a default one.
    let (mut first, mut second) = (Page::default(), Page::default());
    (first.name, second.name) = ("1".into(), "2".into());
    first.symbols = vec![SymbolInst { id: 1, sym: "coil".into(), tag: "-K1".into(), pos: p(40., 60.), ..Default::default() }];
    let pages = vec![first, second];
    let mut prj = Project { pages: pages.into(), ..Default::default() };
    for (i, (sym, pins, x)) in contacts.iter().enumerate() {
        prj.pages[1].symbols.push(SymbolInst { id: 10 + i as u64, sym: (*sym).into(), tag: "-K1".into(), pos: p(*x, 60.), pins: pins.iter().map(|p| p.to_string()).collect(), ..Default::default() });
    }
    prj
}

fn aux_ids(prj: &Project) -> Vec<u64> {
    let idx = Index::build(prj);
    aux_order(prj, "-K1", &idx.devices["-K1"].auxs).iter().map(|l| l.sym_id).collect()
}

#[test]
fn auxiliary_functions_are_ordered_by_their_designations_numeric_first() {
    let prj = contactor(&[("no", &["A1", "A2"], 60.), ("no", &[], 80.), ("no", &["43", "44"], 100.), ("no", &["5", "6"], 120.), ("no", &["11a", "12a"], 140.), ("no", &["13", "14"], 160.)]);
    // 5, 13, 43, then A1 before 11a (fewer characters), then the one without designations.
    assert_eq!(aux_ids(&prj), [13, 15, 12, 10, 14, 11]);
    // The main function lists them in that order.
    let def = prj.symbol("coil").unwrap();
    let refs: Vec<String> = of_symbol(&prj, &Index::build(&prj), 0, &def, &prj.pages[0].symbols[0]).into_iter().map(|r| r.text).collect();
    let column = |x: f32| crate::frame::reference(&prj, 1, p(x, 60.));
    assert_eq!(refs, [120., 160., 100., 60., 140., 80.].map(column));
}

#[test]
fn auxiliary_functions_of_the_device_definition_come_first_in_its_order() {
    use openecraft_parts::{FnKind, FunctionTemplate};
    let mut prj = contactor(&[("no", &["13", "14"], 60.), ("nc", &["21", "22"], 80.), ("no", &["53", "54"], 100.), ("no", &["43", "44"], 120.)]);
    prj.parts.push(crate::model::Part { number: "K".into(), functions: vec![FunctionTemplate::new(FnKind::Coil, "A1 A2"), FunctionTemplate::new(FnKind::Nc, "21 22"), FunctionTemplate::new(FnKind::No, "53 54"), FunctionTemplate::new(FnKind::No, "13 14")], ..Default::default() });
    prj.devices.insert("-K1".into(), crate::model::DeviceData { parts: vec![crate::model::PartRef { number: "K".into(), ..Default::default() }], ..Default::default() });
    // 21, 53, 13 as defined, then 43 outside the definition.
    assert_eq!(aux_ids(&prj), [11, 12, 10, 13]);
}

#[test]
fn a_variant_defines_the_auxiliary_functions_of_its_base() {
    use openecraft_parts::{FnKind, FunctionTemplate};
    let mut prj = contactor(&[("no", &["13", "14"], 60.), ("nc", &["21", "22"], 80.), ("no", &["53", "54"], 100.), ("no", &["43", "44"], 120.)]);
    prj.parts.push(crate::model::Part { number: "K".into(), functions: vec![FunctionTemplate::new(FnKind::Coil, "A1 A2"), FunctionTemplate::new(FnKind::Nc, "21 22"), FunctionTemplate::new(FnKind::No, "53 54"), FunctionTemplate::new(FnKind::No, "13 14")], ..Default::default() });
    prj.parts.push(crate::model::Part { number: "K.24V".into(), variant_of: "K".into(), voltage: "24 V".into(), ..Default::default() });
    prj.devices.insert("-K1".into(), crate::model::DeviceData { parts: vec![crate::model::PartRef { number: "K.24V".into(), ..Default::default() }], ..Default::default() });
    assert_eq!(aux_ids(&prj), [11, 12, 10, 13]);
}

#[test]
fn equal_designations_keep_the_schematic_order() {
    let prj = contactor(&[("no", &["13", "14"], 120.), ("no", &["13", "14"], 60.), ("no", &[], 140.), ("no", &[], 100.)]);
    assert_eq!(aux_ids(&prj), [11, 10, 13, 12]);
}

#[test]
fn only_the_first_reference_per_representation_type_is_shown_when_set() {
    let mut prj = contactor(&[("no", &["13", "14"], 60.), ("nc", &["21", "22"], 80.)]);
    prj.pages[0].symbols.push(SymbolInst { id: 2, sym: "coil".into(), tag: "-K1".into(), pos: p(200., 60.), ..Default::default() });
    let idx = Index::build(&prj);
    let (coil, no) = (prj.symbol("coil").unwrap(), prj.symbol("no").unwrap());
    let refs = |prj: &Project, page: usize, def: &SymbolDef, s: &SymbolInst| of_symbol(prj, &idx, page, def, s).len();
    assert_eq!(refs(&prj, 1, &no, &prj.pages[1].symbols[0]), 2, "both main functions");
    prj.xref.first_only = true;
    assert_eq!(refs(&prj, 1, &no, &prj.pages[1].symbols[0]), 1, "the first main function");
    // The contacts of a main function are no representation type of their own: all listed.
    assert_eq!(refs(&prj, 0, &coil, &prj.pages[0].symbols[0]), 2);
}

#[test]
fn a_function_outside_the_plot_frame_is_referred_to_without_column() {
    let mut prj = contactor(&[("no", &["13", "14"], 60.)]);
    let inside = Index::build(&prj).devices["-K1"].auxs[0].reference_from(&prj, 0);
    assert!(inside.starts_with("/2.") && inside.len() > 3, "{inside}");
    // Left of the border: page only, also with the row.
    prj.pages[1].symbols[0].pos = p(-20., 60.);
    prj.xref.row = true;
    let idx = Index::build(&prj);
    assert_eq!(idx.devices["-K1"].auxs[0].reference_from(&prj, 0), "/2");
    // The one outside still gets page and column of the one inside.
    let main = idx.devices["-K1"].mains[0].reference_from(&prj, 1);
    assert!(main.starts_with("/1.") && main.matches('.').count() == 2, "{main}");
    // Lists of locations keep the column of the nearest one.
    let location = idx.devices["-K1"].auxs[0].reference(&prj);
    assert!(location.starts_with("/2.") && location.len() > 3, "{location}");
    assert_eq!(location, crate::frame::reference(&prj, 1, p(-20., 60.)));
}

#[test]
fn an_interruption_point_outside_the_plot_frame_has_no_column() {
    let mut prj = interrupted();
    prj.pages[1].symbols[0].pos = p(-20., 100.);
    assert_eq!(shown(&prj), "=DIS+C1/3");
    // Its column placeholder is empty and takes the separator along.
    prj.xref.interruption_text = "{page}.{column}".into();
    assert_eq!(shown(&prj), "3");
    prj.pages[1].symbols[0].pos = p(20., 100.);
    let column = crate::frame::column_at(&prj, 1, p(20., 100.)).unwrap();
    assert_eq!(shown(&prj), format!("3.{column}"));
}

#[test]
fn a_huge_part_count_does_not_stall_the_order() {
    use openecraft_parts::{FnKind, FunctionTemplate};
    let mut prj = contactor(&[("no", &["43", "44"], 60.), ("no", &["13", "14"], 80.)]);
    prj.parts.push(crate::model::Part { number: "K".into(), functions: vec![FunctionTemplate::new(FnKind::No, "43 44")], ..Default::default() });
    prj.devices.insert("-K1".into(), crate::model::DeviceData { parts: vec![crate::model::PartRef { number: "K".into(), count: u32::MAX, total: true, ..Default::default() }], ..Default::default() });
    let started = std::time::Instant::now();
    assert_eq!(aux_ids(&prj), [10, 11]);
    assert!(started.elapsed() < openecraft_base::timing::limit(std::time::Duration::from_secs(2)));
}

#[test]
fn the_first_main_function_is_the_first_in_schematic_order() {
    let mut prj = contactor(&[("no", &["13", "14"], 60.)]);
    // Placed right to left: the one at the right comes first in the index.
    prj.pages[0].symbols[0].pos = p(300., 60.);
    prj.pages[0].symbols.push(SymbolInst { id: 2, sym: "coil".into(), tag: "-K1".into(), pos: p(40., 60.), ..Default::default() });
    prj.xref.first_only = true;
    let idx = Index::build(&prj);
    let no = prj.symbol("no").unwrap();
    let refs = of_symbol(&prj, &idx, 1, &no, &prj.pages[1].symbols[0]);
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].text, crate::frame::reference(&prj, 0, p(40., 60.)));
}

#[test]
fn the_display_switch_follows_the_property_chain() {
    let mut prj = contactor(&[("no", &["13", "14"], 60.)]);
    let s = prj.pages[1].symbols[0].clone();
    prj.devices.insert("-K1".into(), crate::model::DeviceData::default());
    prj.devices.get_mut("-K1").unwrap().values.insert(DEVICE_DISPLAY_PROPERTY.into(), "Always".into());
    assert_eq!(display(&prj, &s), Display::Always);
    // A project default of the function property comes before the device, as in the grid.
    prj.property_db.project_defaults.insert(DISPLAY_PROPERTY.into(), "Never".into());
    assert_eq!(display(&prj, &s), Display::Never);
    prj.property_db.project_defaults.clear();
    prj.devices.get_mut("-K1").unwrap().values.clear();
    prj.property_db.project_defaults.insert(DEVICE_DISPLAY_PROPERTY.into(), "Never".into());
    assert_eq!(display(&prj, &s), Display::Never);
}

#[test]
fn the_display_switch_of_a_function_wins_over_its_device() {
    let mut prj = contactor(&[("no", &["13", "14"], 60.)]);
    let s = prj.pages[1].symbols[0].clone();
    assert_eq!(display(&prj, &s), Display::Automatic);
    prj.devices.insert("-K1".into(), crate::model::DeviceData::default());
    prj.devices.get_mut("-K1").unwrap().values.insert(DEVICE_DISPLAY_PROPERTY.into(), "Never".into());
    assert_eq!(display(&prj, &s), Display::Never);
    let mut own = s.clone();
    own.values.insert(DISPLAY_PROPERTY.into(), "always".into());
    assert_eq!(display(&prj, &own), Display::Always);
    own.values.insert(DISPLAY_PROPERTY.into(), "Automatic".into());
    assert_eq!(display(&prj, &own), Display::Automatic);
    // An unknown value counts as none.
    own.values.insert(DISPLAY_PROPERTY.into(), "sometimes".into());
    assert_eq!(display(&prj, &own), Display::Never);
}

#[test]
fn projects_saved_before_load_with_every_reference_shown() {
    let mut prj = contactor(&[("no", &["13", "14"], 60.)]);
    let json = prj.to_json();
    assert!(!json.contains("first_only") && !json.contains("xref_display"));
    let old = Project::from_json(&json).unwrap();
    assert!(!old.xref.first_only);
    assert_eq!(display(&old, &old.pages[1].symbols[0]), Display::Automatic);
    prj.xref.first_only = true;
    assert!(Project::from_json(&prj.to_json()).unwrap().xref.first_only);
}

#[test]
fn the_column_of_an_interruption_point_follows_the_column_numbering_of_its_frame() {
    use crate::frame::{ColumnNumbering, PlotFrame};
    let mut prj = interrupted();
    crate::frame::set(&mut prj, PlotFrame { name: "Paths".into(), column_numbering: ColumnNumbering::Project, ..Default::default() }).unwrap();
    prj.forms.default_frame = "Paths".into();
    prj.xref.interruption_text = "{page}.{column}".into();
    // The counterpart in the first column of the second page: the strip there shows 11.
    assert_eq!(shown(&prj), "3.11");
    prj.xref.interruption_text = "{ref}".into();
    assert!(shown(&prj).ends_with(&format!("3{}11", prj.xref.separator)), "{}", shown(&prj));
}

/// A breaker `-Q1` (100) with its contact (101), a coil `-K1` (110) with its contact (111) on page 1; page 2 in
/// single-line, page 3 an overview.
fn drawn_again() -> Project {
    let symbol = |id: u64, sym: &str, tag: &str, x: f32, function: u64| SymbolInst { id, sym: sym.into(), tag: tag.into(), pos: p(x, 100.), function, ..Default::default() };
    let page = |name: &str, kind, symbols| {
        let mut page = Page::new(0, name, "", kind);
        page.symbols = symbols;
        page
    };
    use crate::model::PageKind::{Overview, Schematic};
    let pages = vec![
        page("1", Schematic, vec![symbol(100, "cb3", "-Q1", 60., 0), symbol(101, "no", "-Q1", 100., 0), symbol(110, "coil", "-K1", 160., 0), symbol(111, "no", "-K1", 220., 0)]),
        page("2", Schematic, vec![symbol(200, "sl_cb", "-Q1", 60., 100)]),
        page("3", Overview, vec![symbol(300, "sl_cb", "-Q1", 200., 100), symbol(301, "sl_cb", "-Q1", 60., 100), symbol(302, "no", "-K1", 100., 111), symbol(303, "coil", "-K1", 140., 110)]),
    ];
    Project { pages: pages.into(), ..Default::default() }
}

/// The symbols the references of symbol `id` lead to: all and those of its tag block.
fn targets(prj: &Project, id: u64) -> (Vec<u64>, Vec<u64>) {
    let (page, s) = prj.pages.iter().enumerate().find_map(|(i, pg)| pg.symbols.iter().find(|s| s.id == id).map(|s| (i, s))).unwrap();
    let (idx, def) = (Index::build(prj), prj.symbol(&s.sym).unwrap());
    let ids = |refs: Vec<Reference>| refs.iter().map(|r| r.sym_id).collect();
    (ids(super::shown(prj, &idx, page, &def, s)), ids(in_tag_block(prj, &idx, page, &def, s)))
}

#[test]
fn a_function_and_its_placements_refer_to_each_other() {
    let prj = drawn_again();
    let same = |id, want: &[u64]| assert_eq!(targets(&prj, id), (want.to_vec(), want.to_vec()), "{id}");
    // By type, then in schematic order, after the references to other functions.
    same(100, &[101, 200, 301, 300]);
    for placement in [200, 300, 301] {
        same(placement, &[100]);
    }
    // The placement of a contact refers to the contact, not to the coil.
    same(111, &[110, 302]);
    same(302, &[111]);
    // The contacts of a coil are in its contact image.
    assert_eq!(targets(&prj, 110), (vec![111, 303], vec![303]));
}

#[test]
fn the_first_placement_of_each_type_is_listed_when_only_the_first_is() {
    let mut prj = drawn_again();
    prj.xref.first_only = true;
    assert_eq!(targets(&prj, 100).0, [101, 200, 301]);
}

#[test]
fn a_symbol_that_is_not_linked_is_no_placement() {
    let mut prj = drawn_again();
    prj.pages[1].symbols[0].function = 0;
    assert_eq!(targets(&prj, 100).0, [101, 301, 300]);
    assert_eq!(targets(&prj, 200).0, [100]);
    // A link that does not hold refers to the main function.
    for wrong in [999, 302, 303, 100] {
        prj.pages[2].symbols[2].function = wrong;
        assert_eq!(targets(&prj, 302).0, [110], "{wrong}");
    }
}

#[test]
fn placements_come_after_the_linked_devices_of_the_other_discipline() {
    let mut prj = drawn_again();
    prj.fluid.links.insert("-K1".into(), vec!["-V1".into()]);
    let idx = Index::build(&prj);
    let refs = in_tag_block(&prj, &idx, 0, &prj.symbol("coil").unwrap(), &prj.pages[0].symbols[2]);
    assert_eq!(refs.iter().map(|r| (r.text == "-V1 ?", r.sym_id)).collect::<Vec<_>>(), [(true, 0), (false, 303)]);
}

#[test]
fn a_function_that_shows_no_references_lists_no_placements() {
    let mut prj = drawn_again();
    prj.pages[0].symbols[0].values.insert(DISPLAY_PROPERTY.into(), "Never".into());
    assert_eq!(targets(&prj, 100), (vec![], vec![]));
}

/// Many overviews of one device on several pages: each function finds its own, in schematic order.
#[test]
fn each_function_of_a_strip_finds_its_placements_among_many() {
    let mut prj = drawn_again();
    let terminal = |id: u64, n: u64, function: u64| SymbolInst { id, sym: "term".into(), tag: "-X1".into(), pos: p(10. + n as f32 * 5., 200.), function, ..Default::default() };
    prj.pages[0].symbols.extend((0..40).map(|n| terminal(1000 + n, n, 0)));
    for (page, first) in [(1, 2000), (2, 3000)] {
        // Right to left, so the order is not that of the list.
        prj.pages[page].symbols.extend((0..40).rev().map(|n| terminal(first + n, n, 1000 + n)));
    }
    prj.pages[2].symbols.push(SymbolInst { pos: p(60., 250.), ..terminal(4000, 0, 1005) });
    let idx = Index::build(&prj);
    for n in 0..40 {
        let found: Vec<u64> = placed(&prj, &idx.devices["-X1"], 1000 + n).iter().map(|l| l.sym_id).collect();
        // The page in multi-line before the overview page.
        let mut want = vec![2000 + n, 3000 + n];
        want.extend((n == 5).then_some(4000));
        assert_eq!(found, want, "{n}");
    }
}

#[test]
fn the_io_points_of_a_card_are_numbered_by_address_and_located() {
    use crate::properties::{self, Object, IO_ADDRESS, IO_DESCRIPTION, IO_LOCATION};
    let mut prj = plc_card();
    for (id, x, label, text) in [(13, 100., "I0.10", ""), (14, 140., "I0.2", "Stop"), (15, 180., "", "Spare")] {
        prj.pages[1].symbols.push(SymbolInst { id, sym: "plc_in".into(), tag: "-A1".into(), label: label.into(), function_text: text.into(), pos: p(x, 180.), ..Default::default() });
    }
    let idx = Index::build(&prj);
    let card = &prj.pages[0].symbols[0];
    assert_eq!(io_points(&prj, &idx, card).iter().map(|l| l.sym_id).collect::<Vec<_>>(), [12, 14, 13, 11, 15]);
    let show = |key: &str, n: usize| io_reference(&prj, &idx, 0, card, &format!("{key}[{n}]")).unwrap();
    assert_eq!((show(IO_ADDRESS, 2).text.as_str(), show(IO_DESCRIPTION, 2).text.as_str()), ("I0.2", "Stop"));
    let at = idx.devices["-A1"].plc_points.iter().find(|l| l.sym_id == 14).unwrap().reference_from(&prj, 0);
    assert_eq!(show(IO_LOCATION, 2), Reference { text: at.clone(), page: Some(1), sym_id: 14 });
    // Fewer points than the symbol has texts.
    assert_eq!(show(IO_LOCATION, 6), Reference { text: String::new(), page: None, sym_id: 0 });
    assert_eq!(io_reference(&prj, &idx, 0, card, PROPERTY), None);
    // The properties read the same, at the card alone, and are not written.
    let get = |id: u64, key: &str| properties::get(&prj, &Object::Function(id), key);
    assert_eq!((get(10, "function.io_address[2]"), get(10, "function.io_location[2]")), ("I0.2".into(), at));
    assert_eq!(get(12, "function.io_address[2]"), "");
    assert!(properties::set(&mut prj.clone(), &Object::Function(10), "function.io_address[2]", "I9.9").is_err());
}

#[test]
fn a_complete_module_shows_the_values_of_its_own_channels() {
    use crate::{properties::{self, Object}, symbols::PlcChannelDef, symlib::UserSymbol};
    for func in [Func::Main { mirror: false }, Func::Plc] {
        let mut prj = Project::default();
        prj.symbols.push(UserSymbol { key: "user:di".into(), func, plc_channels: (0..3).map(|i| PlcChannelDef { key: format!("c{i}"), index: i, input: Some(true), ..Default::default() }).collect(), ..Default::default() });
        prj.pages[0].symbols.push(SymbolInst { id: 10, sym: "user:di".into(), tag: "-A1".into(), pos: p(60., 80.), ..Default::default() });
        let card = Object::Function(10);
        for (key, value) in [("function.plc_address[1]", "I0.7"), ("function.plc_comment[1]", "Start"), ("function.plc_address[3]", "I0.0")] {
            properties::set(&mut prj, &card, key, value).unwrap();
        }
        let idx = Index::build(&prj);
        let symbol = &prj.pages[0].symbols[0];
        for (key, text) in [("function.io_address[1]", "I0.7"), ("function.io_description[1]", "Start"), ("function.io_location[1]", ""), ("function.io_address[2]", ""),
            ("function.io_address[3]", "I0.0"), ("function.io_address[4]", "")] {
            assert_eq!(io_reference(&prj, &idx, 0, symbol, key), Some(Reference { text: text.into(), page: None, sym_id: 0 }), "{func:?} {key}");
            assert_eq!(properties::get(&prj, &card, key), text, "{func:?} {key}");
        }
    }
}

/// The plug `-A1-X1` of a device, pins 1 and 2, on page 1 and the connector `-X5`, socket 1, on page 2, coupled; the
/// definition of `-X5` has pin 2 too.
fn mated() -> Project {
    install();
    let pages = vec![Page::new(100, "1", "", crate::model::PageKind::Schematic), Page::new(101, "2", "", crate::model::PageKind::Schematic)];
    let mut prj = Project { pages: pages.into(), ..Default::default() };
    for (page, id, sym, tag, label, x) in [(0, 1, "plug_m", "-A1-X1", "1", 60.0), (0, 2, "plug_m", "-A1-X1", "2", 200.0), (0, 3, "plug_m", "-A1-X1", "3", 340.0), (1, 4, "plug_f", "-X5", "1", 60.0)] {
        prj.pages[page].symbols.push(SymbolInst { id, sym: sym.into(), tag: tag.into(), label: label.into(), pos: p(x, 100.0), ..Default::default() });
    }
    prj.next_id = 1000;
    crate::plugs::define(&mut prj, "-X5", Default::default()).unwrap();
    crate::plugs::add_pins(&mut prj, "-X5", &["2".to_string()], None).unwrap();
    crate::plugs::couple(&mut prj, "-A1-X1", "-X5").unwrap();
    prj
}

/// The references the symbol `id` shows: text and symbol.
fn mates(prj: &Project, id: u64) -> Vec<(String, u64)> {
    let (page, s) = prj.pages.iter().enumerate().find_map(|(i, p)| Some((i, p.symbols.iter().find(|s| s.id == id)?))).unwrap();
    super::shown(prj, &Index::build(prj), page, &prj.symbol(&s.sym).unwrap(), s).into_iter().map(|r| (r.text, r.sym_id)).collect()
}

#[test]
fn mated_pins_of_two_tags_refer_to_each_other() {
    let mut prj = mated();
    let at = |prj: &Project, page: usize, sym: usize, from: usize| crate::properties::position_from(prj, page, prj.pages[page].symbols[sym].pos, from);
    assert_eq!(mates(&prj, 1), [(format!("-X5 {}", at(&prj, 1, 0, 0)), 4)]);
    assert_eq!(mates(&prj, 4), [(format!("-A1-X1 {}", at(&prj, 0, 0, 1)), 1)]);
    // Pin 2 is only defined, a pin 3 the counterpart does not have.
    assert_eq!((mates(&prj, 2), mates(&prj, 3)), (vec![("-X5".to_string(), 0)], vec![]));
    // The coupling follows a new tag of the plug and a new designation of the pin.
    crate::ops::rename_device(&mut prj, "-X5", "-X6");
    assert!(mates(&prj, 1)[0].0.starts_with("-X6 "));
    prj.pages[1].symbols[0].label = "3".into();
    crate::model::plugs::relabelled(&mut prj, 4, "1");
    assert_eq!((mates(&prj, 1).len(), mates(&prj, 3)[0].1), (0, 4));
    // Named by one side only it does not mate, uncoupled neither.
    let one_sided = { let mut p = prj.clone(); p.plugs.get_mut("-X6").unwrap().mate = None; p };
    assert!(mates(&one_sided, 3).is_empty() && mates(&one_sided, 4).is_empty());
    crate::plugs::uncouple(&mut prj, "-X6");
    assert!(mates(&prj, 3).is_empty() && mates(&prj, 4).is_empty());
}

#[test]
fn a_mating_pin_placed_several_times_is_listed_in_schematic_order() {
    let mut prj = mated();
    let mut add = |page: usize, id: u64, sym: &str, x: f32| {
        prj.pages[page].symbols.push(SymbolInst { id, sym: sym.into(), tag: "-X5".into(), label: "1".into(), pos: p(x, 100.0), ..Default::default() });
    };
    // Its male side does not mate with a male pin.
    add(1, 5, "plug_m", 100.0);
    add(0, 6, "plug_f", 380.0);
    let ids = |prj: &Project, id: u64| mates(prj, id).into_iter().map(|m| m.1).collect::<Vec<_>>();
    assert_eq!(ids(&prj, 1), [6, 4]);
    prj.xref.first_only = true;
    assert_eq!(ids(&prj, 1), [6]);
    prj.pages[0].symbols[0].values.insert(DISPLAY_PROPERTY.into(), "Never".into());
    assert_eq!((ids(&prj, 1), ids(&prj, 4)), (vec![], vec![1]), "each side has its own switch");
}

#[test]
fn plugs_without_a_coupling_and_the_two_sides_of_one_tag_show_no_references() {
    let mut prj = mated();
    crate::plugs::uncouple(&mut prj, "-X5");
    prj.pages[1].symbols[0].tag = "-A1-X1".into();
    assert!((1..=4).all(|id| mates(&prj, id).is_empty()));
}

/// Each pin asks in every frame: the pages of the counterpart are read once for all of them.
#[test]
fn thousands_of_mated_pins_are_found_at_once() {
    let mut prj = mated();
    for i in 0..5000u64 {
        for (page, sym, tag, first) in [(0, "plug_m", "-A1-X1", 10_000), (1, "plug_f", "-X5", 20_000)] {
            prj.pages[page].symbols.push(SymbolInst { id: first + i, sym: sym.into(), tag: tag.into(), label: format!("P{i}"), pos: p((i % 100) as f32 * 4.0, (i / 100) as f32 * 4.0), ..Default::default() });
        }
    }
    let idx = Index::build(&prj);
    let started = std::time::Instant::now();
    let found = prj.pages[0].symbols.iter().filter(|s| s.id >= 10_000).filter(|s| super::shown(&prj, &idx, 0, &prj.symbol(&s.sym).unwrap(), s).iter().any(|r| r.sym_id == s.id + 10_000)).count();
    assert_eq!(found, 5000);
    assert!(started.elapsed() < openecraft_base::timing::limit(std::time::Duration::from_secs(2)));
}
