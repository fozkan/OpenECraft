use openecraft_core::geom::p;
use openecraft_core::model::line::{Shield, ShieldExtent};
use openecraft_core::model::*;
use openecraft_core::netlist::{connections, Connection, Netlist};
use openecraft_core::shield_symbol::{forget, hide, problems, show};
use openecraft_core::testkit::Kit;

const CABLE: &str = "-W1";

/// On each of two pages six wires between terminals, cores 1 to 6 and 7 to 12 of one cable.
fn two_pages() -> Project {
    let mut k = Kit::new();
    k.cable(CABLE, "1 2 3 4 5 6 7 8 9 10 11 12", "0.5 mm²", 5.0);
    let mut prj = k.prj;
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "", PageKind::Schematic));
    for i in 0..12 {
        let (page, x) = (i / 6, 20.0 + 10.0 * (i % 6) as f32);
        let id = prj.new_id();
        prj.pages[page].wires.push(Wire { id, a: p(x, 40.0), b: p(x, 80.0), cable: CABLE.into(), core: (i + 1).to_string(), ..Default::default() });
    }
    prj
}

fn drawn(prj: &Project) -> Vec<Connection> {
    connections(prj, &Netlist::build(prj, true), &Netlist::build(prj, false))
}

/// A definition line across the wires `from` to `to` (counted from 0) of a page.
fn line(prj: &mut Project, page: usize, from: usize, to: usize) -> u64 {
    let id = prj.new_id();
    let x = |i: usize| 20.0 + 10.0 * i as f32;
    prj.pages[page].cable_defs.push(CableDef { id, a: p(x(from) - 4.0, 60.0), b: p(x(to) + 4.0, 60.0), cable: CABLE.into(), ..Default::default() });
    id
}

fn name(prj: &mut Project, page: usize, id: u64, name: &str) -> Result<Option<u64>, String> {
    let c = drawn(prj);
    show(prj, &c, page, id, name)
}

/// The shields of the cable: name and cores.
fn shields(prj: &Project) -> Vec<(String, String)> {
    let c = prj.cable(CABLE).unwrap();
    let cores = |s: &Shield| s.cores.iter().map(|k| c.core_rows.iter().find(|r| r.id == *k).unwrap().name.as_str()).collect::<Vec<_>>().join(" ");
    c.shields.iter().map(|s| (s.name.clone(), cores(s))).collect()
}

fn texts(prj: &Project) -> Vec<String> {
    problems(prj, &drawn(prj)).iter().map(|i| i.message()).collect()
}

fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

#[test]
fn two_names_are_two_shields_and_one_name_on_two_pages_is_one() {
    let mut prj = two_pages();
    let (left, right, other) = (line(&mut prj, 0, 0, 1), line(&mut prj, 0, 2, 3), line(&mut prj, 1, 0, 1));
    let first = name(&mut prj, 0, left, "S1").unwrap();
    assert_ne!(name(&mut prj, 0, right, "S2").unwrap(), first);
    assert_eq!(shields(&prj), pairs(&[("S1", "1 2"), ("S2", "3 4")]));
    assert_eq!(name(&mut prj, 1, other, " S1 ").unwrap(), first);
    assert_eq!(shields(&prj), pairs(&[("S1", "1 2 7 8"), ("S2", "3 4")]));
    assert!(texts(&prj).is_empty(), "{:?}", texts(&prj));
    let before = prj.clone();
    name(&mut prj, 1, other, "S1").unwrap();
    assert_eq!(prj, before, "the same again changes nothing");
}

#[test]
fn a_shield_shown_once_is_renamed_and_one_shown_twice_is_not() {
    let mut prj = two_pages();
    let (left, other) = (line(&mut prj, 0, 0, 1), line(&mut prj, 1, 0, 1));
    let first = name(&mut prj, 0, left, "S1").unwrap();
    assert_eq!(name(&mut prj, 0, left, "S2").unwrap(), first);
    assert_eq!(shields(&prj), pairs(&[("S2", "1 2")]));
    name(&mut prj, 1, other, "S2").unwrap();
    assert_ne!(name(&mut prj, 1, other, "S3").unwrap(), first);
    assert_eq!(shields(&prj), pairs(&[("S2", "1 2 7 8"), ("S3", "7 8")]));
}

#[test]
fn a_shield_over_all_cores_is_shown_as_it_is() {
    let mut prj = two_pages();
    let id = prj.new_id();
    prj.cables[0].shields.push(Shield { id, name: "SH".into(), extent: ShieldExtent::All, ..Default::default() });
    let left = line(&mut prj, 0, 0, 1);
    assert_eq!(name(&mut prj, 0, left, "SH").unwrap(), Some(id));
    assert_eq!((shields(&prj), prj.cables[0].shields[0].extent), (pairs(&[("SH", "")]), ShieldExtent::All));
    assert!(texts(&prj).is_empty());
}

#[test]
fn a_new_shield_needs_a_core_and_a_nameless_one_none() {
    let mut prj = two_pages();
    let left = line(&mut prj, 0, 0, 1);
    prj.pages[0].wires.iter_mut().for_each(|w| w.set_cable(""));
    let before = prj.clone();
    assert!(name(&mut prj, 0, left, "S1").unwrap_err().contains("crosses no core"));
    assert_eq!(prj, before);
    assert_eq!(name(&mut prj, 0, left, "").unwrap(), None);
    assert!(prj.pages[0].cable_defs[0].shield && prj.cables[0].shields.is_empty() && texts(&prj).is_empty());
}

#[test]
fn the_check_names_what_a_drawn_shield_lacks() {
    let mut prj = two_pages();
    let left = line(&mut prj, 0, 0, 1);
    name(&mut prj, 0, left, "S1").unwrap();
    // The line drawn longer crosses a third core.
    prj.pages[0].cable_defs[0].b = p(44.0, 60.0);
    let found = problems(&prj, &drawn(&prj));
    assert_eq!((found.len(), found[0].target), (1, Some((0, left))));
    assert!(found[0].message().ends_with(": 3"), "{}", found[0].message());
    name(&mut prj, 0, left, "S1").unwrap();
    assert!(texts(&prj).is_empty());
    prj.cables[0].shields.clear();
    assert!(texts(&prj)[0].contains("is not a shield of cable -W1"));
    // Not drawn: nothing to report.
    hide(&mut prj, 0, left);
    assert!(texts(&prj).is_empty());
}

#[test]
fn a_removed_shield_leaves_its_lines() {
    let mut prj = two_pages();
    let (left, right) = (line(&mut prj, 0, 0, 1), line(&mut prj, 0, 2, 3));
    name(&mut prj, 0, left, "S1").unwrap();
    name(&mut prj, 0, right, "S2").unwrap();
    prj.cables[0].shields.remove(0);
    forget(&mut prj, CABLE, "S1");
    let at = |id: u64| prj.pages[0].cable_defs.iter().find(|d| d.id == id).map(|d| (d.shield, d.shield_name.as_str())).unwrap();
    assert_eq!((at(left), at(right)), ((false, ""), (true, "S2")));
}

#[test]
fn the_points_of_a_renamed_shield_take_its_new_name() {
    let mut prj = two_pages();
    let left = line(&mut prj, 0, 0, 1);
    let shield = name(&mut prj, 0, left, "S1").unwrap().unwrap();
    let id = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id, sym: openecraft_core::symbols::CABLE_SHIELD.into(), pos: p(20.0, 100.0), ..Default::default() });
    openecraft_core::shield_point::choose(&mut prj, id, CABLE, Some(shield)).unwrap();
    assert_eq!(prj.pages[0].symbols.last().unwrap().pins, ["S1"]);
    name(&mut prj, 0, left, "S2").unwrap();
    assert_eq!((shields(&prj), prj.pages[0].symbols.last().unwrap().pins.clone()), (pairs(&[("S2", "1 2")]), vec!["S2".to_string()]));
}
