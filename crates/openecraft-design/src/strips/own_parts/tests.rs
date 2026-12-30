use super::*;
use crate::bill::{bill_of_parts, totals, Scope};
use crate::index::Index;
use crate::model::{PartRef, SymbolInst};
use crate::parts::{FunctionTemplate, Part};

const GREY: &str = "WAGO 2006-1201";
const PE: &str = "WAGO 2006-1207";
const BLUE: &str = "WAGO 2006-1204";

fn part(number: &str, width: f32, tech: &str) -> Part {
    let functions = vec![FunctionTemplate { kind: FnKind::Terminal, ..Default::default() }];
    Part { number: number.into(), functions, width, height: 60.0, depth: 40.0, tech_data: tech.into(), ..Default::default() }
}

/// Strip -X1 with the terminals 1 to 3 and the PE terminal 4 (symbol ids 1 to 4) and the part of the issue for all.
fn strip() -> Project {
    let mut prj = bare();
    prj.devices.entry("-X1".into()).or_default().parts = vec![PartRef { number: GREY.into(), count: 1, ..Default::default() }];
    prj.settle_part_refs();
    prj
}

fn bare() -> Project {
    let parts = vec![part(GREY, 7.5, ""), part(PE, 10.0, "Terminal type: PE"), part(BLUE, 7.5, "")];
    let mut prj = Project { parts, ..Default::default() };
    for id in 1..=4u64 {
        let sym = if id == 4 { "term_pe" } else { "term" };
        prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), tag: "-X1".into(), label: id.to_string(), pos: crate::geom::p(20.0 * id as f32, 60.0), ..Default::default() });
    }
    prj
}

fn set(prj: &mut Project, ids: Option<&[u64]>, number: Option<&str>) -> Vec<String> {
    set_part(prj, &PartsDb::default(), "-X1", ids, number).unwrap()
}

fn on_rail(prj: &Project) -> Vec<String> {
    blocks(prj, "-X1").into_iter().map(|b| b.part).collect()
}

fn own(prj: &Project) -> Vec<bool> {
    blocks(prj, "-X1").into_iter().map(|b| b.own).collect()
}

fn bill(prj: &Project) -> Vec<(String, f32)> {
    totals(&bill_of_parts(prj, &Index::build(prj), Scope::Project))
}

fn rows(prj: &Project) -> Vec<&str> {
    prj.devices["-X1"].parts.iter().map(|r| r.number.as_str()).collect()
}

#[test]
fn the_part_of_one_terminal_is_its_own() {
    let mut prj = strip();
    assert_eq!(bill(&prj), [(GREY.to_string(), 4.0)]);
    assert!(set(&mut prj, Some(&[4]), Some(PE)).is_empty());
    assert_eq!((on_rail(&prj), own(&prj)), (vec![GREY.to_string(), GREY.into(), GREY.into(), PE.into()], vec![false, false, false, true]));
    assert_eq!(bill(&prj), [(GREY.to_string(), 3.0), (PE.to_string(), 1.0)]);
    assert_eq!(super::super::strip_length(&prj, "-X1"), 3.0 * 7.5 + 10.0);
    // Another one in its place: the first leaves the strip.
    set(&mut prj, Some(&[4]), Some(BLUE));
    assert_eq!(bill(&prj), [(GREY.to_string(), 3.0), (BLUE.to_string(), 1.0)]);
    // Back to the part of the strip.
    set(&mut prj, Some(&[4]), None);
    assert_eq!((bill(&prj), rows(&prj), own(&prj)), (vec![(GREY.to_string(), 4.0)], vec![GREY], vec![false; 4]));
}

#[test]
fn selected_terminals_and_the_whole_strip() {
    let mut prj = strip();
    set(&mut prj, Some(&[2, 3]), Some(BLUE));
    assert_eq!(on_rail(&prj), [GREY, BLUE, BLUE, GREY]);
    assert_eq!(bill(&prj), [(GREY.to_string(), 2.0), (BLUE.to_string(), 2.0)]);
    let row = prj.devices["-X1"].parts[0].id;
    set(&mut prj, None, Some(PE));
    assert_eq!((on_rail(&prj), own(&prj)), (vec![PE.to_string(); 4], vec![false; 4]));
    assert_eq!((bill(&prj), prj.devices["-X1"].parts[0].id), (vec![(PE.to_string(), 4.0)], row), "in place of the part of the strip");
    // One the strip has for a terminal already.
    set(&mut prj, Some(&[1]), Some(GREY));
    set(&mut prj, None, Some(GREY));
    assert_eq!((bill(&prj), own(&prj)), (vec![(GREY.to_string(), 4.0)], vec![false; 4]));
}

#[test]
fn a_new_pe_part_leaves_the_other_pe_terminals_alone() {
    let mut prj = strip();
    prj.pages[0].symbols[2].sym = "term_pe".into();
    assert!(set(&mut prj, Some(&[4]), Some(PE)).is_empty());
    assert_eq!(on_rail(&prj), [GREY, GREY, GREY, PE]);
}

#[test]
fn terminals_without_any_part_that_take_the_new_one_are_named() {
    let mut prj = bare();
    prj.strips.entry("-X1".into()).or_default().spares = 1;
    assert_eq!(set(&mut prj, Some(&[4]), Some(GREY)), ["1", "2", "3", "5"]);
    assert!(set(&mut prj, Some(&[1]), Some(BLUE)).is_empty());
    assert_eq!(on_rail(&prj), [BLUE, GREY, GREY, GREY]);
    // The last part of a strip is not lost with the reference of its terminal.
    let mut prj = bare();
    prj.parts.push(Part { number: "PLAIN".into(), ..Default::default() });
    set(&mut prj, Some(&[4]), Some("PLAIN"));
    assert_eq!(on_rail(&prj), ["", "", "", "PLAIN"]);
    set(&mut prj, Some(&[4]), None);
    assert_eq!(rows(&prj), ["PLAIN"]);
    set(&mut prj, None, Some("PLAIN"));
    assert_eq!(bill(&prj), [("PLAIN".to_string(), 4.0)]);
}

#[test]
fn the_other_parts_of_the_strip_stay() {
    let mut prj = strip();
    prj.parts.push(Part { number: "BRACKET".into(), subgroup: super::super::END_BRACKET_GROUP.into(), ..Default::default() });
    prj.parts.push(Part { number: "MARKER".into(), accessory: true, fits: vec![GREY.into(), PE.into()], ..Default::default() });
    prj.parts.push(Part { number: "PLATE".into(), accessory: true, ..Default::default() });
    prj.parts.iter_mut().find(|p| p.number == BLUE).unwrap().required_accessories = vec!["PLATE".into()];
    let (db, rows_now) = (PartsDb::default(), |prj: &Project| rows(prj).into_iter().map(String::from).collect::<Vec<_>>());
    prj.devices.get_mut("-X1").unwrap().parts.push(PartRef { number: "BRACKET".into(), count: 1, ..Default::default() });
    prj.settle_part_refs();
    parts::add_accessory(&mut prj, &db, "-X1", "MARKER", 4).unwrap();
    // The accessory the part requires comes and goes with it.
    set(&mut prj, Some(&[4]), Some(BLUE));
    assert_eq!(rows_now(&prj), [GREY, "BRACKET", "MARKER", BLUE, "PLATE"]);
    set(&mut prj, Some(&[4]), None);
    assert_eq!(rows_now(&prj), [GREY, "BRACKET", "MARKER"]);
    // The accessory of a part that leaves the strip goes to the one that fits.
    set(&mut prj, Some(&[1, 2, 3, 4]), Some(PE));
    assert_eq!(rows_now(&prj), ["BRACKET", "MARKER", PE]);
    let parts = &prj.devices["-X1"].parts;
    assert_eq!(parts[1].accessory_of, parts[2].id);
}

#[test]
fn a_terminal_on_an_upper_level_stands_for_its_block() {
    let mut prj = strip();
    super::super::set_symbol_level(&mut prj, "-X1", 0, 1, 2).unwrap();
    prj.pages[0].symbols[1].block = 1;
    assert_eq!(blocks_of(&prj, "-X1", &[1, 2]).unwrap(), [1].into());
    set(&mut prj, Some(&[2]), Some(BLUE));
    assert_eq!(on_rail(&prj), [BLUE, GREY, GREY]);
}

#[test]
fn what_is_no_terminal_or_no_terminal_part_is_refused() {
    let mut prj = strip();
    prj.parts.push(Part { number: "MARKER".into(), accessory: true, ..Default::default() });
    prj.parts.push(Part { number: "COIL".into(), functions: vec![FunctionTemplate { kind: FnKind::Coil, ..Default::default() }], ..Default::default() });
    let before = prj.to_json();
    let mut refused = |ids: Option<&[u64]>, number| set_part(&mut prj, &PartsDb::default(), "-X1", ids, Some(number)).unwrap_err();
    for number in ["MARKER", "COIL", "NONE"] {
        assert!(refused(Some(&[4]), number).contains(number));
    }
    assert!(refused(Some(&[99]), PE).contains("99"));
    refused(Some(&[]), PE);
    assert!(set_part(&mut prj, &PartsDb::default(), "-X9", None, Some(PE)).is_err());
    assert_eq!(prj.to_json(), before);
}

/// A copy of the symbol `of` in the library of the project.
fn copied(prj: &mut Project, of: &str) -> String {
    let copy = crate::symlib::from_def(&prj.symbol(of).unwrap(), &prj.symbols);
    let key = copy.key.clone();
    prj.symbols.push(copy);
    key
}

#[test]
fn a_pe_terminal_drawn_with_a_copied_symbol_takes_the_pe_part() {
    let mut prj = strip();
    prj.devices.get_mut("-X1").unwrap().parts.push(PartRef { number: PE.into(), count: 1, ..Default::default() });
    prj.settle_part_refs();
    let shipped = (on_rail(&prj), bill(&prj));
    assert_eq!(shipped.0, [GREY, GREY, GREY, PE]);
    let copy = copied(&mut prj, "term_pe");
    let again = copied(&mut prj, &copy);
    let swiss = copied(&mut prj, "ch_term_pe");
    for key in [&copy, &again, &swiss] {
        prj.pages[0].symbols[3].sym = key.clone();
        assert_eq!((on_rail(&prj), bill(&prj)), shipped, "{key}");
    }
    let plain = copied(&mut prj, "term");
    prj.pages[0].symbols[3].sym = plain;
    assert_eq!(on_rail(&prj), [GREY; 4], "a copy of an ordinary terminal");
}

#[test]
fn copied_pe_terminals_are_joined_by_the_mounting_rail() {
    let mut prj = bare();
    let copy = copied(&mut prj, "term_pe");
    prj.pages[0].symbols[3].sym = copy.clone();
    prj.pages[0].symbols[2].sym = copy;
    prj.strips.entry("-X1".into()).or_default().pe_rail = true;
    assert_eq!(super::super::rail_groups(&prj), [[("-X1".to_string(), "3".to_string()), ("-X1".into(), "4".into())]]);
    assert!(super::super::on_rail(&prj, "-X1", "4") && !super::super::on_rail(&prj, "-X1", "1"));
}
