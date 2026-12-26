use openecraft_analysis::checks;
use openecraft_core::geom::{p, P};
use openecraft_core::model::*;
use openecraft_core::routing::*;
use openecraft_core::symlib::Symbols;
use std::collections::BTreeSet;

/// A three pole main contact with a wire up from each upper and down from each lower
/// connection point.
fn contact_with_wires() -> (Project, u64) {
    let mut prj = Project::default();
    let id = sym(&mut prj, "main3", p(100.0, 100.0));
    let symbols = prj.symbol_table();
    for q in symbol_pins(&prj, &symbols, id) {
        let wid = prj.new_id();
        let far = p(q.x, if q.y < 100.0 { q.y - 16.0 } else { q.y + 16.0 });
        prj.pages[0].wires.push(Wire { id: wid, a: far, b: q, ..Default::default() });
    }
    (prj, id)
}

fn symbol_pins(prj: &Project, symbols: &Symbols, id: u64) -> Vec<P> {
    let s = prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap();
    let def = symbols.get(&s.sym).unwrap();
    (0..def.pins.len()).map(|i| def.pin_world(i, s.pos, s.rot, s.mirror)).collect()
}

fn all_attached(prj: &Project, id: u64) -> bool {
    symbol_pins(prj, &prj.symbol_table(), id).iter().all(|q| prj.pages[0].wires.iter().any(|w| w.a.same(*q) || w.b.same(*q)))
}

fn sym(prj: &mut Project, key: &str, pos: P) -> u64 {
    let id = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id, sym: key.into(), pos, ..Default::default() });
    id
}

fn wire(prj: &mut Project, a: P, b: P) -> u64 {
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a, b, ..Default::default() });
    id
}

#[test]
fn a_move_reconnects_the_lines_or_lists_a_warning_per_line_by_the_setting() {
    let moved_open = |warn: bool| {
        let (mut prj, id) = contact_with_wires();
        openecraft_core::settings::set(&mut prj, openecraft_core::settings::WARN_MOVED, if warn { "true" } else { "false" }).unwrap();
        move_selection(&mut prj, 0, &BTreeSet::from([id]), p(40.0, 0.0));
        let found = checks::check_moved_lines(&prj);
        (prj, id, found)
    };
    let (prj, id, found) = moved_open(false);
    assert!(all_attached(&prj, id) && prj.pages[0].moved_lines.is_empty() && found.is_empty());

    let (prj, id, found) = moved_open(true);
    assert!(!all_attached(&prj, id), "the lines stay where they were");
    assert_eq!(prj.pages[0].wires.len(), 6);
    assert_eq!(prj.pages[0].moved_lines.len(), 6);
    assert_eq!(found.len(), 6, "a warning per line: {found:?}");
    assert!(found.iter().all(|i| i.severity == openecraft_core::issue::Severity::Warning));

    // A line drawn to the device again is no longer listed.
    let (mut prj, id, _) = moved_open(true);
    let symbols = prj.symbol_table();
    let q = symbol_pins(&prj, &symbols, id)[0];
    let line = prj.pages[0].moved_lines[0];
    let w = prj.pages[0].wires.iter_mut().find(|w| w.id == line.wire).unwrap();
    *(if w.a.same(line.at) { &mut w.a } else { &mut w.b }) = q;
    assert_eq!(checks::check_moved_lines(&prj).len(), 5);
}

#[test]
fn a_moved_wire_leaving_what_stays_is_listed_once() {
    let mut prj = Project::default();
    let a = sym(&mut prj, "main3", p(100.0, 100.0));
    let b = sym(&mut prj, "main3", p(300.0, 100.0));
    let symbols = prj.symbol_table();
    let (qa, qb) = (symbol_pins(&prj, &symbols, a)[0], symbol_pins(&prj, &symbols, b)[0]);
    let w = wire(&mut prj, qa, qb);
    prj.wire_settings.warn_moved = true; // the field of older files is still read
    move_selection(&mut prj, 0, &BTreeSet::from([a, w]), p(0.0, 40.0));
    let found = checks::check_moved_lines(&prj);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(prj.pages[0].moved_lines.len(), 1);
}

/// Two contacts, a line from the first point of the one to that of the other, and the warnings on; the ids of both and the line.
fn two_joined() -> (Project, u64, u64, u64) {
    let mut prj = Project::default();
    let (a, b) = (sym(&mut prj, "main3", p(100.0, 100.0)), sym(&mut prj, "main3", p(300.0, 100.0)));
    let symbols = prj.symbol_table();
    let (qa, qb) = (symbol_pins(&prj, &symbols, a)[0], symbol_pins(&prj, &symbols, b)[0]);
    let w = wire(&mut prj, qa, qb);
    openecraft_core::settings::set(&mut prj, openecraft_core::settings::WARN_MOVED, "true").unwrap();
    (prj, a, b, w)
}

fn first_point(prj: &Project, id: u64) -> P {
    symbol_pins(prj, &prj.symbol_table(), id)[0]
}

#[test]
fn a_line_left_by_a_move_is_listed_by_its_connection_point_until_that_is_connected_again() {
    let (mut prj, a, _, w) = two_joined();
    let k1 = prj.pages[0].symbols.iter_mut().find(|s| s.id == a).unwrap();
    k1.set_tag("-K1");
    k1.pins = vec!["13".into()];
    move_selection(&mut prj, 0, &BTreeSet::from([a]), p(0.0, 60.0));
    let line = prj.pages[0].moved_lines[0];
    assert_eq!((line.wire, line.symbol, line.point), (w, a, 1));
    let found = checks::check_moved_lines(&prj);
    assert_eq!(found.len(), 1);
    assert!(found[0].message().contains("-K1:13"), "{}", found[0].message());

    // The open end goes elsewhere, and the device: the finding stays the same one, so one accepted stays accepted.
    let q = line.at;
    let is_a = prj.pages[0].wires[0].a.same(q);
    assert!(move_wire_end(&mut prj, 0, w, is_a, p(q.x, q.y - 20.0)));
    move_selection(&mut prj, 0, &BTreeSet::from([a]), p(0.0, 8.0));
    let again = checks::check_moved_lines(&prj);
    assert_eq!(again.iter().map(|i| i.finding_key()).collect::<Vec<_>>(), [found[0].finding_key()]);

    // Another line on the point, a deleted line and a deleted symbol end it.
    let to = first_point(&prj, a);
    let mut connected = prj.clone();
    wire(&mut connected, to, p(to.x, to.y - 12.0));
    assert!(checks::check_moved_lines(&connected).is_empty());
    let mut gone = prj.clone();
    gone.pages[0].wires.clear();
    assert!(checks::check_moved_lines(&gone).is_empty());
    prj.pages[0].symbols.retain(|s| s.id != a);
    assert!(checks::check_moved_lines(&prj).is_empty());
}

#[test]
fn an_entry_of_an_older_file_is_found_by_its_position() {
    let (mut prj, a, _, w) = two_joined();
    move_selection(&mut prj, 0, &BTreeSet::from([a]), p(0.0, 60.0));
    let line = &mut prj.pages[0].moved_lines[0];
    let at = line.at;
    (line.symbol, line.point) = (0, 0);
    let found = checks::check_moved_lines(&prj);
    assert_eq!(found.len(), 1);
    assert!(found[0].message().starts_with("Line left open at"), "{}", found[0].message());
    let is_a = prj.pages[0].wires[0].a.same(at);
    move_wire_end(&mut prj, 0, w, is_a, p(at.x, at.y - 20.0));
    assert!(checks::check_moved_lines(&prj).is_empty());
}

#[test]
fn a_line_that_leaves_a_point_with_another_line_is_listed_by_its_end() {
    let (mut prj, a, _, w) = two_joined();
    let q = first_point(&prj, a);
    wire(&mut prj, q, p(q.x, q.y - 40.0));
    move_selection(&mut prj, 0, &BTreeSet::from([w]), p(0.0, 20.0));
    let line = prj.pages[0].moved_lines.iter().find(|l| l.wire == w).unwrap();
    assert_eq!((line.symbol, line.point), (0, 0));
    assert_eq!(checks::check_moved_lines(&prj).len(), 1);
}

#[test]
fn a_line_connected_again_is_listed_anew_by_the_next_move() {
    let (mut prj, a, b, w) = two_joined();
    let before = prj.clone();
    move_selection(&mut prj, 0, &BTreeSet::from([a]), p(0.0, 60.0));
    // Connected again as it was; then the other device moves.
    prj.pages[0].symbols = before.pages[0].symbols.clone();
    assert!(checks::check_moved_lines(&prj).is_empty());
    move_selection(&mut prj, 0, &BTreeSet::from([b]), p(0.0, 60.0));
    assert_eq!(prj.pages[0].moved_lines.iter().map(|l| (l.wire, l.symbol)).collect::<Vec<_>>(), [(w, b)]);
    assert_eq!(checks::check_moved_lines(&prj).len(), 1);
}

#[test]
fn undo_takes_a_line_left_by_a_move_back_and_redo_lists_it_with_its_point() {
    let (mut prj, a, _, _) = two_joined();
    let mut h = openecraft_core::history::History::new(&prj);
    move_selection(&mut prj, 0, &BTreeSet::from([a]), p(0.0, 60.0));
    crate::model_crate::commit(&mut h, &prj);
    let lines = prj.pages[0].moved_lines.clone();
    h.undo(&mut prj);
    assert!(prj.pages[0].moved_lines.is_empty());
    h.redo(&mut prj);
    assert_eq!(prj.pages[0].moved_lines, lines);
    assert_eq!(lines[0].symbol, a);
}
