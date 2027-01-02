//! Distributed terminals (roadmap F08.9): one terminal drawn in pieces, each wired where it stands.

use openecraft_core::geom::p;
use openecraft_core::model::{Page, PageKind, Project, SymbolInst, Wire};
use openecraft_core::netlist::queries::NetQueries;
use openecraft_core::netlist::{connections, pin_designation, Netlist};
use openecraft_core::{ops, placement_ops, placements, strips, wirenum};
use std::collections::BTreeSet;

fn add(prj: &mut Project, page: usize, sym: &str, tag: &str, label: &str, y: f32) -> u64 {
    let id = prj.new_id();
    let pins = prj.symbol(sym).unwrap().pins.iter().map(|x| x.label.to_string()).collect();
    prj.pages[page].symbols.push(SymbolInst { id, sym: sym.into(), tag: tag.into(), label: label.into(), pos: p(60.0, y), pins, ..Default::default() });
    id
}

/// A wire from the connection point `a` (symbol, pin) to `b` on `page`.
fn wire(prj: &mut Project, page: usize, a: (u64, usize), b: (u64, usize)) {
    let at = |(id, pin): (u64, usize)| {
        let s = prj.pages[page].symbols.iter().find(|s| s.id == id).unwrap();
        prj.symbol(&s.sym).unwrap().pin_world(pin, s.pos, s.rot, s.mirror)
    };
    let (a, b) = (at(a), at(b));
    let id = prj.new_id();
    prj.pages[page].wires.push(Wire { id, a, b, ..Default::default() });
}

/// -K1 above terminal -X1:1 on the first page, a piece of the terminal above -K2 on the second. The ids of the terminal and
/// its piece.
fn distributed() -> (Project, u64, u64) {
    let mut prj = Project::new_default();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "90", "Second", PageKind::Schematic));
    let second = prj.pages.len() - 1;
    let (k1, x1) = (add(&mut prj, 0, "coil", "-K1", "", 40.0), add(&mut prj, 0, "term", "-X1", "1", 100.0));
    wire(&mut prj, 0, (k1, 1), (x1, 0));
    let piece = placement_ops::place(&mut prj, x1, second, "term", p(60.0, 40.0), 0, false).unwrap().id;
    let k2 = add(&mut prj, second, "coil", "-K2", "", 100.0);
    wire(&mut prj, second, (piece, 1), (k2, 0));
    prj.sync_device_ids();
    (prj, x1, piece)
}

/// The wired pairs of connection points by their designations, each pair sorted.
fn pairs(prj: &Project) -> Vec<[String; 2]> {
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let mut out: Vec<[String; 2]> = connections(prj, &nl, &open)
        .iter()
        .map(|c| {
            let mut ends = [pin_designation(prj, c.a), pin_designation(prj, c.b)];
            ends.sort();
            ends
        })
        .collect();
    out.sort();
    out
}

#[test]
fn a_piece_carries_the_potential_and_the_strip_has_one_terminal() {
    let (prj, x1, piece) = distributed();
    let net = |nl: &Netlist, id: u64, pin: usize| nl.pin_net[&(id, pin)];
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let far = prj.pages.last().unwrap().symbols.iter().find(|s| s.tag == "-K2").unwrap().id;
    assert_eq!((net(&nl, x1, 0), net(&nl, x1, 0)), (net(&nl, piece, 1), net(&nl, far, 0)));
    // With the sides apart each stands for itself.
    assert_ne!(net(&open, x1, 1), net(&open, piece, 1));
    assert_eq!(strips::terminals(&prj, "-X1").iter().map(|t| t.id).collect::<Vec<_>>(), [x1]);
    let rows = strips::rows(&prj, "-X1", &nl, &open);
    assert_eq!(rows.iter().map(|r| (r.label.as_str(), r.external.as_str(), r.internal.as_str())).collect::<Vec<_>>(), [("1", "-K1:A2", "-K2:A1")]);
    // Two wires, none between the pages.
    assert_eq!(pairs(&prj), [["-K1:A2", "-X1:1"], ["-K2:A1", "-X1:1"]]);
    assert!(!nl.unconnected.iter().any(|(_, id, pin)| [(far, 0), (piece, 1), (x1, 0)].contains(&(*id, *pin))));
}

#[test]
fn a_piece_follows_its_terminal_and_takes_its_place() {
    let (mut prj, x1, piece) = distributed();
    let find = |prj: &Project, id: u64| prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.id == id).cloned();
    let sym = prj.pages[0].symbols.iter().position(|s| s.id == x1).unwrap();
    prj.pages[0].symbols[sym].label = "7".into();
    assert_eq!(pairs(&prj), [["-K1:A2", "-X1:7"], ["-K2:A1", "-X1:7"]]);
    let before = prj.clone();
    ops::rename_device(&mut prj, "-X1", "-X5");
    let follow = placements::changes(&prj, &before);
    follow.apply(&mut prj, &before);
    assert_eq!(find(&prj, piece).unwrap().tag, "-X5");
    // The terminal deleted: the piece is the terminal then, with its designation.
    let before = prj.clone();
    prj.pages[0].symbols.retain(|s| s.id != x1);
    placements::changes(&prj, &before).apply(&mut prj, &before);
    let left = find(&prj, piece).unwrap();
    assert_eq!((left.function, left.piece, left.label.as_str()), (0, false, "7"));
    assert_eq!(strips::terminals(&prj, "-X5").len(), 1);
}

/// The piece that takes the place of a deleted terminal has its place on the strip: the area, the state, the levels above and the jumpers.
#[test]
fn the_heir_of_a_terminal_takes_its_place_on_the_strip() {
    use openecraft_core::model::{jumper_links::JumperLink, JumperKind};
    let (mut prj, x1, piece) = distributed();
    let (upper, next) = (add(&mut prj, 0, "term", "-X1", "2", 160.0), add(&mut prj, 0, "term", "-X1", "3", 220.0));
    for s in &mut prj.pages[0].symbols {
        if s.id == x1 {
            (s.opened, s.sides_swapped, s.area_start, s.area_part) = (true, true, true, "ACME.POT".into());
        } else if s.id == upper {
            (s.block, s.level) = (x1, Some(2));
        }
    }
    prj.strips.entry("-X1".into()).or_default().links = vec![JumperLink::new(x1, next, JumperKind::default())];
    let before = prj.clone();
    prj.pages[0].symbols.retain(|s| s.id != x1);
    placements::changes(&prj, &before).apply(&mut prj, &before);
    let find = |id: u64| prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.id == id).unwrap();
    let left = find(piece);
    assert_eq!((left.opened, left.sides_swapped, left.area_start, left.area_part.as_str()), (true, true, true, "ACME.POT"));
    assert_eq!(find(upper).block, piece);
    let link = &prj.strips["-X1"].links[0];
    assert_eq!((link.a.symbol, link.b.symbol), (piece, next));
}

#[test]
fn a_piece_needs_a_terminal_symbol_on_a_schematic_page() {
    let (mut prj, x1, piece) = distributed();
    // A piece of a piece is one of the terminal.
    let third = placement_ops::place(&mut prj, piece, 0, "term", p(120.0, 60.0), 0, false).unwrap().id;
    let s = prj.pages[0].symbols.iter().find(|s| s.id == third).unwrap();
    assert!(s.function == x1 && s.is_piece());
    assert!(placement_ops::place(&mut prj, x1, 0, "coil", p(160.0, 60.0), 0, false).is_err());
}

/// The nets of the editor, kept from edit to edit, are those built anew.
#[test]
fn the_kept_nets_follow_the_edits_of_a_piece() {
    let (mut prj, x1, piece) = distributed();
    let mut q = NetQueries::default();
    let mut same = |prj: &Project, what: &str| {
        q.sync(prj);
        let (nl, open) = q.netlists(prj);
        let (a, b) = (Netlist::build(prj, true), Netlist::build(prj, false));
        assert!(*nl == a && *open == b, "{what}: nets");
        assert!(*q.connections(prj, &nl, &open) == connections(prj, &a, &b), "{what}: connections");
    };
    same(&prj, "as made");
    let at = |prj: &Project, id: u64| prj.pages.iter().enumerate().find_map(|(i, p)| p.symbols.iter().position(|s| s.id == id).map(|k| (i, k))).unwrap();
    let (page, k) = at(&prj, x1);
    prj.pages[page].symbols[k].label = "4".into();
    same(&prj, "another designation");
    let (page, k) = at(&prj, piece);
    prj.pages[page].symbols[k].pos = p(200.0, 200.0);
    same(&prj, "the piece moved off its wire");
    prj.pages[page].symbols.remove(k);
    same(&prj, "the piece removed");
}

/// The symbol `id` wherever it is.
fn symbol(prj: &Project, id: u64) -> SymbolInst {
    prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.id == id).cloned().unwrap()
}

/// A terminal copied with its piece is one more terminal with one more piece, which shows the new designation; a piece
/// copied alone is a terminal.
#[test]
fn a_copied_piece_counts_only_without_its_terminal() {
    let mut prj = Project::new_default();
    let x1 = add(&mut prj, 0, "term", "-X1", "1", 100.0);
    let piece = placement_ops::place(&mut prj, x1, 0, "term", p(100.0, 40.0), 0, false).unwrap().id;
    let count = |prj: &Project| strips::terminals(prj, "-X1").len();
    let clip = ops::copy_with_data(&prj, 0, &BTreeSet::from([x1, piece]));
    let pasted = ops::paste_mapped(&mut prj, 0, &clip, p(200.0, 100.0));
    let [terminal, second] = [x1, piece].map(|id| symbol(&prj, pasted.ids[&id]));
    assert!(second.is_piece() && second.function == terminal.id && terminal.label != "1");
    assert_eq!((count(&prj), pin_designation(&prj, place_of(&prj, second.id))), (2, pin_designation(&prj, place_of(&prj, terminal.id))));
    let clip = ops::copy_with_data(&prj, 0, &BTreeSet::from([piece]));
    let pasted = ops::paste_mapped(&mut prj, 0, &clip, p(300.0, 100.0));
    let alone = symbol(&prj, pasted.ids[&piece]);
    assert!(!alone.is_placement() && !alone.piece && ![&terminal.label, "1"].contains(&alone.label.as_str()), "{}", alone.label);
    assert_eq!(count(&prj), 3);
}

/// The first connection point of the symbol `id`.
fn place_of(prj: &Project, id: u64) -> openecraft_core::netlist::PinRef {
    prj.pages.iter().enumerate().find_map(|(page, p)| p.symbols.iter().position(|s| s.id == id).map(|sym| openecraft_core::netlist::PinRef { page, sym, pin: 0 })).unwrap()
}

/// The wires at a terminal and at its piece have one number where the strip gives the sides of its terminals one.
#[test]
fn the_wire_number_goes_on_at_a_piece() {
    let (mut prj, ..) = distributed();
    let joined = |prj: &Project| {
        let open = Netlist::build(prj, false);
        let units = wirenum::units(prj, &open);
        let wired = |t: &wirenum::Through| t.units.iter().filter(|u| !units[**u].wires.is_empty()).count();
        wirenum::through(prj, &units).iter().map(|t| (t.strip.clone(), wired(t))).collect::<Vec<_>>()
    };
    assert_eq!(joined(&prj), []);
    prj.strips.entry("-X1".into()).or_default().same_number = true;
    assert_eq!(joined(&prj), [("-X1".to_string(), 2)]);
}

/// A jumper at the terminal carries the potential of its piece on.
#[test]
fn a_jumper_goes_on_at_a_piece() {
    let (mut prj, ..) = distributed();
    let second = prj.pages.len() - 1;
    let x2 = add(&mut prj, 0, "term", "-X1", "2", 280.0);
    let k4 = add(&mut prj, 0, "coil", "-K4", "", 340.0);
    wire(&mut prj, 0, (x2, 1), (k4, 0));
    prj.sync_device_ids();
    ["1", "2"].iter().for_each(|key| strips::set_jumper(&mut prj, "-X1", key, 1));
    let nl = Netlist::build(&prj, true);
    let far = prj.pages[second].symbols.iter().find(|s| s.tag == "-K2").unwrap().id;
    assert_eq!(nl.pin_net[&(k4, 0)], nl.pin_net[&(far, 0)]);
    assert_eq!(strips::terminals(&prj, "-X1").len(), 2);
}

/// The connection point of a piece in the panel layout is that of its terminal.
#[test]
fn a_piece_has_the_connection_points_of_its_terminal() {
    use openecraft_core::panel::{device_points, point_of, PlacedPoint};
    let (prj, x1, piece) = distributed();
    let demo = openecraft_core::sample::demo_project();
    let any = demo.layout.enclosures.iter().flat_map(|e| &e.items).find_map(|i| device_points(&demo, i).pop()).unwrap();
    let points = [PlacedPoint { pin: "2".into(), terminal: "1".into(), ..any }];
    let at = |id: u64| point_of(&prj, &points, prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.id == id).unwrap(), 1);
    assert_eq!([at(x1), at(piece)], [Some(&points[0]); 2]);
}

/// A clamp is one on however many pages wires are drawn to it: those at the terminal and at its piece count together, whether
/// its part tells how many it takes or not.
#[test]
fn the_wires_at_a_terminal_and_its_piece_are_counted_together() {
    let found = |prj: &Project, check: &str| -> Vec<(Option<(usize, u64)>, String)> {
        let an = openecraft_analysis::checked_analysis(prj);
        an.issues.iter().filter(|i| i.check == check).map(|i| (i.target, i.message())).collect()
    };
    let (mut prj, x1, piece) = distributed();
    assert_eq!(found(&prj, "terminal_clamps"), [], "one wire at each side");
    // A second wire at the upper side, drawn at the piece.
    let second = prj.pages.len() - 1;
    let k3 = add(&mut prj, second, "coil", "-K3", "", 10.0);
    wire(&mut prj, second, (k3, 1), (piece, 0));
    prj.sync_device_ids();
    let hints = found(&prj, "terminal_clamps");
    assert_eq!((hints.len(), hints[0].0), (1, Some((0, x1))), "{hints:?}");
    assert!(hints[0].1.starts_with("-X1:1 (1): 2 wires at one clamp"), "{hints:?}");

    // With a part that takes one wire at that side.
    let point = openecraft_core::parts::ConnectionPoint { pin: "1".into(), max_wires: 1, ..Default::default() };
    let functions = vec![openecraft_core::parts::FunctionTemplate::new(openecraft_core::parts::FnKind::Terminal, "1 2")];
    prj.parts.push(openecraft_core::parts::Part { number: "ZZ.TERM".into(), functions, connection_points: vec![point], ..Default::default() });
    prj.devices.entry("-X1".into()).or_default().parts.push(openecraft_core::model::PartRef { number: "ZZ.TERM".into(), count: 1, ..Default::default() });
    assert_eq!(found(&prj, "terminal_clamps"), []);
    assert_eq!(found(&prj, "clamp_wires"), [(Some((0, x1)), "-X1:1 (1): 2 wires end there, the connection point takes 1".to_string())]);
}

/// The strip of [`distributed`] with a part of `points` connection points a, b, c …, and the terminal shows a and b.
fn with_points(points: &str) -> (Project, u64, u64) {
    use openecraft_core::parts::{FnKind, FunctionTemplate, Part};
    let (mut prj, x1, piece) = distributed();
    prj.parts.push(Part { number: "ACME.POT".into(), functions: vec![FunctionTemplate::new(FnKind::Terminal, points)], ..Default::default() });
    strips::areas::set_part(&mut prj, "-X1", x1, "ACME.POT").unwrap();
    prj.pages[0].symbols.iter_mut().find(|s| s.id == x1).unwrap().pins = vec!["a".into(), "b".into()];
    prj.pages.last_mut().unwrap().symbols.retain(|s| s.id != piece);
    (prj, x1, piece)
}

/// A new piece shows the next connection points of the part, none where all are shown or none are named.
#[test]
fn a_new_piece_takes_the_free_connection_points_of_the_part() {
    let (mut prj, x1, _) = with_points("a b c d e");
    let mut place = |x: f32| {
        let id = placement_ops::place(&mut prj, x1, 0, "term", p(x, 200.0), 0, false).unwrap().id;
        prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap().pins.clone()
    };
    assert_eq!([place(20.0), place(60.0), place(100.0)], [["c", "d"], ["e", ""], ["", ""]]);
    assert!(strips::distributed::findings(&prj, "-X1", &prj.pieces()).is_empty());
    let (plain, _, piece) = distributed();
    let s = plain.pages.iter().flat_map(|p| &p.symbols).find(|s| s.id == piece).unwrap();
    assert!(s.pins.iter().all(String::is_empty), "{:?}", s.pins);
}

#[test]
fn a_point_drawn_twice_and_one_the_part_lacks_are_named() {
    let (mut prj, x1, _) = with_points("a b c d");
    let piece = placement_ops::place(&mut prj, x1, 0, "term", p(20.0, 200.0), 0, false).unwrap().id;
    let mut found = |pins: [&str; 2]| {
        prj.pages[0].symbols.iter_mut().find(|s| s.id == piece).unwrap().pins = pins.map(String::from).to_vec();
        strips::distributed::findings(&prj, "-X1", &prj.pieces())
    };
    assert!(found(["c", "d"]).is_empty());
    let twice = found(["b", "c"]);
    assert!(twice.len() == 1 && twice[0].1 == [x1, piece], "{twice:?}");
    let unknown = found(["c", "z"]);
    assert!(unknown.len() == 1 && unknown[0].1 == [piece] && unknown[0].0.contains("ACME.POT"), "{unknown:?}");
}

/// A piece that shows further connection points of the part has clamps of its own; wires at one point drawn twice are at one.
#[test]
fn a_piece_with_points_of_its_own_has_clamps_of_its_own() {
    let found = |prj: &Project, check: &str| -> Vec<String> { openecraft_analysis::checked_analysis(prj).issues.iter().filter(|i| i.check == check).map(|i| i.message()).collect() };
    let (mut prj, x1, _) = with_points("a b c d");
    // Two wires at one point share a twin ferrule otherwise, which the check takes.
    prj.layout.twin_ferrules = false;
    let page = prj.pages.len() - 1;
    let piece = placement_ops::place(&mut prj, x1, page, "term", p(60.0, 40.0), 0, false).unwrap().id;
    let k3 = add(&mut prj, page, "coil", "-K3", "", 10.0);
    wire(&mut prj, page, (k3, 1), (piece, 0));
    prj.sync_device_ids();
    assert_eq!(found(&prj, "terminal_clamps"), [""; 0], "a at the terminal, c at the piece");
    let k4 = add(&mut prj, page, "coil", "-K4", "", 200.0);
    wire(&mut prj, page, (k4, 0), (piece, 0));
    prj.sync_device_ids();
    let hints = found(&prj, "terminal_clamps");
    assert!(hints.len() == 1 && hints[0].starts_with("-X1:1 (c): 2 wires at one clamp"), "{hints:?}");
    let part = prj.parts.iter_mut().find(|p| p.number == "ACME.POT").unwrap();
    part.connection_points = vec![openecraft_core::parts::ConnectionPoint { pin: "c".into(), max_wires: 1, ..Default::default() }];
    assert_eq!((found(&prj, "terminal_clamps").len(), found(&prj, "clamp_wires")), (0, vec!["-X1:1 (c): 2 wires end there, the connection point takes 1".to_string()]));
    // The piece shows a, as the terminal does: with the wire there it is one of three.
    prj.pages[page].symbols.iter_mut().find(|s| s.id == piece).unwrap().pins = vec!["a".into(), "".into()];
    let hints = found(&prj, "terminal_clamps");
    assert!(hints.len() == 1 && hints[0].starts_with("-X1:1 (1): 3 wires at one clamp"), "{hints:?}");
}

/// As many pieces as the connection points of the part take, or as many as are asked for.
#[test]
fn a_terminal_is_distributed_until_all_its_points_are_drawn() {
    let (mut prj, x1, _) = with_points("a b c d e f g");
    let row = |i: usize| Ok(p(20.0 + 20.0 * i as f32, 200.0));
    let made = placement_ops::distribute(&mut prj, x1, 0, None, row).unwrap();
    let pins: Vec<Vec<String>> = made.iter().map(|m| prj.pages[0].symbols.iter().find(|s| s.id == m.id).unwrap().pins.clone()).collect();
    assert_eq!(pins, [["c", "d"], ["e", "f"], ["g", ""]]);
    assert!(strips::distributed::open_points(&prj, x1).is_empty() && strips::distributed::findings(&prj, "-X1", &prj.pieces()).is_empty());
    assert!(placement_ops::distribute(&mut prj, x1, 0, None, row).is_err(), "nothing is left");
    // A piece stands for its terminal; a number asks for more than the part names.
    assert_eq!(placement_ops::distribute(&mut prj, made[0].id, 0, Some(2), |i| Ok(p(20.0 + 20.0 * i as f32, 240.0))).unwrap().len(), 2);
    assert_eq!(strips::terminals(&prj, "-X1").len(), 1);
    let k1 = prj.pages[0].symbols.iter().find(|s| s.tag == "-K1").unwrap().id;
    assert!(placement_ops::distribute(&mut prj, k1, 0, Some(1), row).is_err());
}

/// A piece that looks closed while its terminal is open would mislead: the cross of an open terminal is at every piece, on
/// the page and in a drawing.
#[test]
fn every_piece_of_an_open_terminal_is_drawn_open() {
    let (mut prj, x1, _) = distributed();
    let second = prj.pages.len() - 1;
    let lines = |prj: &Project| [0, second].map(|page| openecraft_analysis::page_svg(prj, page).matches("<line").count());
    let drawing = |prj: &Project| openecraft_analysis::pages_dxf(prj, &[second]);
    let (closed, plain) = (lines(&prj), drawing(&prj));
    let sym = prj.pages[0].symbols.iter().position(|s| s.id == x1).unwrap();
    prj.pages[0].symbols[sym].opened = true;
    let open = lines(&prj);
    assert_eq!([open[0] - closed[0], open[1] - closed[1]], [2, 2]);
    assert_ne!(drawing(&prj), plain);
    prj.pages[0].symbols[sym].opened = false;
    assert_eq!(lines(&prj), closed);
}

#[test]
fn an_opened_terminal_parts_its_pieces_too() {
    let (mut prj, x1, piece) = distributed();
    let sym = prj.pages[0].symbols.iter().position(|s| s.id == x1).unwrap();
    let k = |prj: &Project, tag: &str, pin: usize| {
        let id = prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.tag == tag).unwrap().id;
        openecraft_core::netlist::as_drawn(prj, &Netlist::build(prj, true)).pin_net[&(id, pin)]
    };
    assert_eq!(k(&prj, "-K1", 1), k(&prj, "-K2", 0));
    prj.pages[0].symbols[sym].opened = true;
    assert_ne!(k(&prj, "-K1", 1), k(&prj, "-K2", 0));
    // Each side is one net on both pages, and the two sides are apart on either.
    let closed = Netlist::build(&prj, true);
    let nl = openecraft_core::netlist::as_drawn(&prj, &closed);
    let net = |id: u64, pin: usize| nl.pin_net[&(id, pin)];
    assert_eq!((net(x1, 0), net(x1, 1)), (net(piece, 0), net(piece, 1)));
    assert_ne!(net(piece, 0), net(piece, 1));
}
