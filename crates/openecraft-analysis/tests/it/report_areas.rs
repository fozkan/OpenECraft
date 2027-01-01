//! The device list, the bill of materials, the terminal diagram and the connection list are kept when a symbol is moved
//! without a change they show (`Area::PagesRead`, `Area::IndexRead`), and are never old: after every kind of edit each
//! is the table of an analysis built from nothing.

use openecraft_analysis::reports::builtin;
use openecraft_core::analysis::{Analysis, QueryDb};
use openecraft_core::ext::Report;
use openecraft_core::geom::{p, P};
use openecraft_core::model::structure::{Dt, StructureBox};
use openecraft_core::model::{Page, PageKind, PartRef, Project, ReportKind, SymbolInst, TextItem, Wire};
use openecraft_core::table::Table;
use openecraft_core::{frame, ops};
use std::collections::BTreeSet;
use std::sync::Arc;

const REPORTS: [ReportKind; 4] = [ReportKind::DeviceList, ReportKind::BillOfMaterials, ReportKind::TerminalDiagram, ReportKind::ConnectionList];

fn analysis(prj: &Project, cache: &mut QueryDb, reports: &[Report]) -> Analysis {
    let mut an = cache.analyse(prj);
    an.set_reports(reports.iter().cloned());
    an
}

/// The queries of a project edited again and again, as a session has them.
struct Kept {
    reports: Vec<Report>,
    cache: QueryDb,
    made: usize,
}

impl Kept {
    fn new() -> Kept {
        Kept { reports: builtin(), cache: QueryDb::default(), made: 0 }
    }

    /// The tables `kinds` of `prj` and how many of them were made for it, not kept.
    fn tables(&mut self, prj: &Project, kinds: &[ReportKind]) -> (Vec<Arc<Table>>, usize) {
        let an = analysis(prj, &mut self.cache, &self.reports);
        let tables = kinds.iter().map(|k| an.report(prj, *k).unwrap()).collect();
        assert!(an.reports_undeclared().is_empty(), "{:?}", an.reports_undeclared());
        let made = an.reports_computed() - self.made;
        self.made = an.reports_computed();
        (tables, made)
    }

    /// All four, compared with those made from nothing.
    fn compared(&mut self, prj: &Project, what: &str) -> usize {
        let (tables, made) = self.tables(prj, &REPORTS);
        same(&tables, &from_nothing(prj, &self.reports), what);
        made
    }
}

fn from_nothing(prj: &Project, reports: &[Report]) -> Vec<Arc<Table>> {
    let an = analysis(prj, &mut QueryDb::default(), reports);
    REPORTS.iter().map(|k| an.report(prj, *k).unwrap()).collect()
}

fn same(kept: &[Arc<Table>], fresh: &[Arc<Table>], what: &str) {
    for ((k, a), b) in REPORTS.iter().zip(kept).zip(fresh) {
        assert!(a == b, "{k:?} is old: {what}");
    }
}

/// Moves the symbol `id` by `d`, with the ends of the wires at it as the editor does, or alone.
fn shift(prj: &mut Project, page: usize, id: u64, d: P, with_wires: bool) {
    let sel = BTreeSet::from([id]);
    let ends = if with_wires { ops::attached_wire_ends(&prj.symbol_table(), &prj.pages[page], &sel) } else { Vec::new() };
    ops::translate(&mut prj.pages[page], &sel, &ends, d);
}

/// Symbols with a tag and with wires at them, by page and id.
fn wired(prj: &Project) -> Vec<(usize, u64)> {
    let table = prj.symbol_table();
    let mut out = Vec::new();
    for (page, pg) in prj.pages.iter().enumerate() {
        let tagged = |s: &&SymbolInst| !s.tag.is_empty() && table.get(&s.sym).is_some_and(|d| d.func.has_tag());
        out.extend(pg.symbols.iter().filter(tagged).filter(|s| !ops::attached_wire_ends(&table, pg, &BTreeSet::from([s.id])).is_empty()).map(|s| (page, s.id)));
    }
    out
}

fn symbol(prj: &mut Project, (page, id): (usize, u64)) -> &mut SymbolInst {
    prj.pages[page].symbols.iter_mut().find(|s| s.id == id).unwrap()
}

/// An edit of the wired symbol given; false: the project has nothing for it.
type Edit = (&'static str, fn(&mut Project, (usize, u64)) -> bool);

/// Edits after which the pages or the project outside them are read as another: every report is made again.
const CONTENTS: [Edit; 18] = [
    ("a device is retagged", |prj, at| {
        symbol(prj, at).set_tag("-Z901");
        true
    }),
    ("a function text", |prj, at| {
        symbol(prj, at).function_text = "Text Z".into();
        true
    }),
    ("a page is renamed", |prj, at| {
        prj.pages[at.0].name = "901".into();
        true
    }),
    ("a part of a device", |prj, at| {
        let tag = symbol(prj, at).tag.clone();
        prj.devices.entry(tag).or_default().parts.push(PartRef { number: "NEW.1".into(), count: 2, ..Default::default() });
        true
    }),
    ("a wire is deleted", |prj, at| prj.pages[at.0].wires.pop().is_some()),
    ("a wire is added", |prj, at| {
        let id = prj.new_id();
        let (a, b) = (prj.pages[at.0].wires[0].a, prj.pages[at.0].wires.last().unwrap().b);
        prj.pages[at.0].wires.push(Wire { id, a, b, ..Default::default() });
        true
    }),
    ("the colour of a wire", |prj, at| {
        prj.pages[at.0].wires[0].color = "PK".into();
        true
    }),
    ("a symbol is deleted", |prj, at| {
        prj.pages[at.0].symbols.retain(|s| s.id != at.1);
        true
    }),
    ("a symbol is turned", |prj, at| {
        let s = symbol(prj, at);
        s.rot = (s.rot + 1) % 4;
        true
    }),
    ("a page is added", |prj, _| {
        let id = prj.new_id();
        prj.pages.insert(0, Page::new(id, "900", "", PageKind::Schematic));
        true
    }),
    ("a page is deleted", |prj, at| {
        prj.pages.remove(at.0);
        true
    }),
    ("two pages change places", |prj, at| {
        let other = if at.0 == 0 { 1 } else { 0 };
        let there = other < prj.pages.len();
        if there {
            prj.pages.swap(at.0, other);
        }
        there
    }),
    ("the structure of a page", |prj, at| {
        prj.pages[at.0].function = "Z9".into();
        true
    }),
    ("a structure box", |prj, at| {
        let (id, q) = (prj.new_id(), symbol(prj, at).pos);
        prj.pages[at.0].structure_boxes.push(StructureBox { id, a: q - p(9.0, 9.0), b: q + p(9.0, 9.0), structure: Dt { location: "Z9".into(), ..Default::default() }, ..Default::default() });
        true
    }),
    ("a path function text", |prj, at| {
        let (id, pos) = (prj.new_id(), symbol(prj, at).pos);
        prj.pages[at.0].texts.push(TextItem { id, pos, text: "Path Z".into(), path_function: true, ..Default::default() });
        true
    }),
    ("another path function text counts", |prj, _| {
        openecraft_core::settings::set(prj, openecraft_core::settings::PATH_TEXT, "below").unwrap();
        true
    }),
    ("a path function text below in the field", |prj, at| {
        let (id, pos) = (prj.new_id(), symbol(prj, at).pos);
        openecraft_core::settings::set(prj, openecraft_core::settings::PATH_TEXT, "below").unwrap();
        prj.pages[at.0].texts.push(TextItem { id, pos: pos + p(0.0, 1.0), text: "Path Y".into(), path_function: true, ..Default::default() });
        true
    }),
    ("a ladder", |prj, at| {
        let (id, pos) = (prj.new_id(), symbol(prj, at).pos);
        prj.pages[at.0].texts.push(TextItem { id, pos, rungs: Some(Default::default()), ..Default::default() });
        true
    }),
];

/// A way to move a symbol; true: with its wires.
type Move = (&'static str, P, bool);

/// The moves of a symbol, with its wires or alone, near and far.
const MOVES: [Move; 6] = [
    ("down with its wires", P { x: 0.0, y: 2.0 }, true),
    ("right with its wires", P { x: 2.0, y: 0.0 }, true),
    ("far with its wires", P { x: 50.0, y: 0.0 }, true),
    ("off its wires", P { x: 2.0, y: 2.0 }, false),
    ("along its wires", P { x: 0.0, y: 2.0 }, false),
    ("far without its wires", P { x: -45.0, y: 30.0 }, false),
];

/// `edits` on the example `key`, then `symbols` symbols spread over it moved in each way of `moves`. Each is made on its
/// own and taken back before the next: kept as in a session, the four tables are those from nothing after the edit and
/// after the undo.
fn sweep(key: &str, edits: &[Edit], symbols: usize, moves: &[Move]) {
    let begun = std::time::Instant::now();
    let base = openecraft_core::sample::example(key).unwrap();
    let places = wired(&base);
    let Some(&first) = places.first() else { return };
    let mut kept = Kept::new();
    let before = from_nothing(&base, &kept.reports);
    assert_eq!(kept.compared(&base, key), 4, "{key}");
    let undone = |kept: &mut Kept, what: &str| {
        let (tables, made) = kept.tables(&base, &REPORTS);
        same(&tables, &before, &format!("{key} after the undo of: {what}"));
        made
    };
    for (what, edit) in edits {
        let mut prj = base.clone();
        if !edit(&mut prj, first) {
            continue;
        }
        assert_eq!(kept.compared(&prj, &format!("{key}: {what}")), 4, "{key}: {what}");
        assert_eq!(undone(&mut kept, what), 4, "{key}: undo of {what}");
    }
    let (mut moved, mut none) = (0, 0);
    for &(page, id) in places.iter().step_by(places.len().div_ceil(symbols)) {
        for &(what, d, with_wires) in moves {
            let mut prj = base.clone();
            shift(&mut prj, page, id, d, with_wires);
            let what = format!("symbol {id} {what}");
            let made = kept.compared(&prj, &format!("{key}: {what}"));
            undone(&mut kept, &what);
            (moved, none) = (moved + 1, none + usize::from(made == 0));
        }
    }
    println!("{key}: {none} of {moved} moves made none of the four reports again, {:.1} s", begun.elapsed().as_secs_f32());
}

/// The examples every edit is made on: small, without a mounting layout, which every analysis would route in 3D.
/// Terminals, coil and contacts, junctions and potentials.
#[test]
fn no_report_is_old_after_any_edit_of_the_relay() {
    sweep("self_holding_relay", &CONTENTS, 3, &MOVES);
}

/// Several circuit pages, a cable, interruption points and a property of the devices.
#[test]
fn no_report_is_old_after_any_edit_of_the_star_delta_starter() {
    sweep("star_delta_starter", &CONTENTS, 3, &MOVES);
}

/// Functions, locations and page sections, PLC cards, a plug and a single-line diagram.
#[test]
fn no_report_is_old_after_any_edit_of_the_pump_station() {
    sweep("pump_station", &CONTENTS, 3, &MOVES);
}

/// What other examples add: hoses, plugs with terminals of several levels, and a mounting layout, which the bill of
/// materials reads. The other examples are only in the ignored test below: most build on these or are slow to route.
#[test]
fn no_report_is_old_after_the_edits_other_examples_add_something_for() {
    for (key, what) in [("pneumatic_press", "a wire is deleted"), ("connector_handling", "a device is retagged"), ("mounting_planes", "a part of a device")] {
        let edit = CONTENTS.into_iter().find(|(name, _)| *name == what).unwrap();
        sweep(key, &[edit], 1, &MOVES[..1]);
    }
}

#[test]
#[ignore = "every edit on every example takes minutes, run by hand"]
fn no_report_is_old_after_any_edit_of_any_example() {
    for e in &openecraft_core::sample::EXAMPLES {
        sweep(e.key, &CONTENTS, 3, &MOVES);
    }
}

/// Edits one after the other, only one report asked for after each: what changed and changed back between two times a
/// report is asked for must not be lost.
#[test]
fn a_report_not_asked_for_at_every_edit_is_not_old() {
    let mut prj = relay();
    let mut kept = Kept::new();
    kept.compared(&prj, "the relay");
    let places = wired(&prj);
    let mut taken = None;
    for n in 0..48 {
        let at = places[n * 5 % places.len()];
        let what = match n % 6 {
            // Another net while the symbols move.
            0 => {
                taken = prj.pages[at.0].wires.pop();
                "a wire is gone"
            }
            3 => {
                prj.pages[at.0].wires.extend(taken.take());
                "the wire is back"
            }
            k => {
                let (name, d, with_wires) = MOVES[(n / 6 + k) % MOVES.len()];
                shift(&mut prj, at.0, at.1, d, with_wires);
                name
            }
        };
        let i = (n * 7 + n / 6) % 4;
        let (table, _) = kept.tables(&prj, &[REPORTS[i]]);
        let fresh = analysis(&prj, &mut QueryDb::default(), &kept.reports).report(&prj, REPORTS[i]).unwrap();
        assert!(table[0] == fresh, "{:?} is old after edit {n}: {what}", REPORTS[i]);
    }
    kept.compared(&prj, "the end");
}

fn relay() -> Project {
    openecraft_core::sample::example("self_holding_relay").unwrap()
}

/// The page and the id of the first symbol of the kind `sym` with the tag `tag`.
fn find(prj: &Project, sym: &str, tag: &str) -> (usize, u64) {
    prj.pages.iter().enumerate().find_map(|(i, pg)| pg.symbols.iter().find(|s| s.sym == sym && s.tag.ends_with(tag)).map(|s| (i, s.id))).unwrap()
}

/// The first small step that leaves the symbol at the same page reference.
fn step(prj: &Project, (page, id): (usize, u64)) -> P {
    let at = prj.pages[page].symbols.iter().find(|s| s.id == id).unwrap().pos;
    let steps = [p(0.0, 2.0), p(0.0, -2.0), p(2.0, 0.0), p(-2.0, 0.0)];
    steps.into_iter().find(|d| frame::reference(prj, page, at + *d) == frame::reference(prj, page, at)).unwrap()
}

/// The relay with an empty page behind its own, and the middle of a column of that page with its edge to the right.
fn with_free_page() -> (Project, usize, P, f32) {
    let mut prj = relay();
    prj.xref.row = false;
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "900", "", PageKind::Schematic));
    let page = prj.pages.len() - 1;
    let of = frame::of_page(&prj, page);
    let column = |x: f32| of.column_index(p(x, 100.0));
    let edge = |n: usize| (0..2000).map(|x| x as f32).find(|x| column(*x) == n).unwrap();
    let (left, right) = (edge(3), edge(4));
    (prj, page, p(((left + right) / 2.0).floor(), 100.0), right)
}

fn place(prj: &mut Project, page: usize, sym: &str, tag: &str, pos: P) -> (usize, u64) {
    let id = prj.new_id();
    let pins = prj.symbol(sym).unwrap().pins.iter().map(|x| x.label.to_string()).collect();
    let mut s = SymbolInst { id, sym: sym.into(), pos, pins, ..Default::default() };
    s.set_tag(tag);
    prj.pages[page].symbols.push(s);
    (page, id)
}

#[test]
fn a_wired_symbol_moved_with_its_wires_makes_no_report_again() {
    let mut prj = relay();
    let mut kept = Kept::new();
    assert_eq!(kept.compared(&prj, "the relay"), 4);
    let coil = find(&prj, "coil", "-K1");
    let d = step(&prj, coil);
    let (before, _) = kept.tables(&prj, &REPORTS);
    shift(&mut prj, coil.0, coil.1, d, true);
    let (after, made) = kept.tables(&prj, &REPORTS);
    assert_eq!(made, 0, "no report shows the move");
    assert!(before.iter().zip(&after).all(|(a, b)| Arc::ptr_eq(a, b)));
    assert_eq!(kept.compared(&prj, "moved with its wires"), 0);

    // Taken off its wires it is another circuit.
    shift(&mut prj, coil.0, coil.1, p(3.0, 0.0), false);
    assert_eq!(kept.compared(&prj, "off its wires"), 4);
    shift(&mut prj, coil.0, coil.1, p(-3.0, 0.0), false);
    assert_eq!(kept.compared(&prj, "on them again"), 4);

    // A potential names a net: its symbol is no function of a device.
    let potential = find(&prj, "pot_24", "");
    shift(&mut prj, potential.0, potential.1, p(0.0, 1.0), true);
    assert_eq!(kept.compared(&prj, "a potential"), 4);
}

#[test]
fn a_free_symbol_makes_the_reports_again_only_where_it_is_shown_elsewhere() {
    let (mut prj, page, middle, right) = with_free_page();
    let mut kept = Kept::new();
    let lamp = place(&mut prj, page, "lamp", "-P900", middle);
    assert_eq!(kept.compared(&prj, "a lamp"), 4);
    for n in 0..2 {
        shift(&mut prj, page, lamp.1, p(1.0, 2.0), false);
        assert_eq!(kept.compared(&prj, "within its column"), 0, "move {n}");
    }
    // The states compared last are those of the move before, not the first one.
    symbol(&mut prj, lamp).pos.x = right + 1.0;
    assert_eq!(kept.compared(&prj, "over the edge of its column"), 4);
    symbol(&mut prj, lamp).pos = middle;
    assert_eq!(kept.compared(&prj, "back"), 4);

    // Rows count once the references show them.
    prj.xref.row = true;
    kept.compared(&prj, "rows shown");
    let far = (0..200).map(|y| p(middle.x, 100.0 + y as f32)).find(|q| frame::reference(&prj, page, *q) != frame::reference(&prj, page, middle)).unwrap();
    symbol(&mut prj, lamp).pos = far;
    assert_eq!(kept.compared(&prj, "into another row"), 4);
    symbol(&mut prj, lamp).pos = middle;
    kept.compared(&prj, "back in its row");

    // Into a structure box beside it, in the same column.
    let id = prj.new_id();
    let corner = middle + p(0.0, 10.0);
    prj.xref.row = false;
    prj.pages[page].structure_boxes.push(StructureBox { id, a: corner - p(5.0, 3.0), b: corner + p(5.0, 3.0), structure: Dt { location: "Z9".into(), ..Default::default() }, ..Default::default() });
    kept.compared(&prj, "a structure box");
    symbol(&mut prj, lamp).pos = corner;
    assert_eq!(kept.compared(&prj, "into the structure box"), 4);
}

#[test]
fn a_contact_moved_past_another_changes_the_order_of_its_device_only() {
    let (mut prj, page, middle, _) = with_free_page();
    let mut kept = Kept::new();
    let contact = place(&mut prj, page, "no", "-K900", middle - p(3.0, 0.0));
    place(&mut prj, page, "no", "-K900", middle + p(0.0, 40.0));
    kept.compared(&prj, "two contacts");
    shift(&mut prj, page, contact.1, p(1.0, 0.0), false);
    assert_eq!(kept.compared(&prj, "before the other one still"), 0);
    shift(&mut prj, page, contact.1, p(5.0, 0.0), false);
    assert_eq!(kept.compared(&prj, "past the other one"), 2, "the device list and the bill of materials read the devices");
}

#[test]
fn a_property_with_a_format_makes_every_move_another_page() {
    use openecraft_core::model::properties::{FormatDef, Group, ObjectClass, PropDef};
    let (mut prj, page, middle, _) = with_free_page();
    let lamp = place(&mut prj, page, "lamp", "-P900", middle);
    let plain = PropDef { key: "user.note".into(), name: "Note".into(), class: ObjectClass::Device, group: Group::User, ..Default::default() };
    openecraft_core::properties::define(&mut prj, plain.clone()).unwrap();
    let mut kept = Kept::new();
    kept.compared(&prj, "a property of its own");
    shift(&mut prj, page, lamp.1, p(1.0, 0.0), false);
    assert_eq!(kept.compared(&prj, "a stored property reads no place"), 0);
    let shown = PropDef { key: "user.shown".into(), name: "Shown".into(), format: FormatDef { text: "project.name".into(), ..Default::default() }, ..plain };
    openecraft_core::properties::define(&mut prj, shown).unwrap();
    kept.compared(&prj, "a property with a format");
    shift(&mut prj, page, lamp.1, p(1.0, 0.0), false);
    assert_eq!(kept.compared(&prj, "a format may read any place"), 4);
}
