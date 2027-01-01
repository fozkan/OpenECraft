use super::*;
use crate::geom::{p, P};
use crate::model::Wire;
use crate::netlist::{connections, pin_designation, Netlist};
use crate::ops::{self, PlaceCtx};
use crate::symbols::CABLE_SHIELD;

fn place(prj: &mut Project, sym: &str, tag: &str, label: &str, at: P) -> u64 {
    let def = prj.symbol(sym).unwrap();
    let mut s = ops::new_symbol(prj, 0, &PlaceCtx::default(), &def, at - def.pins[0].pos, 0, false);
    if sym != CABLE_SHIELD {
        s.set_tag(tag);
        s.label = label.into();
    }
    let id = s.id;
    prj.pages[0].symbols.push(s);
    id
}

fn wire(prj: &mut Project, a: P, b: P) {
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a, b, ..Default::default() });
}

/// The shield of -W1 drawn at both ends: one wired to -X1:PE, which is on PE, the other to -X2:PE. Gives the two symbols.
fn drawn() -> (Project, [u64; 2]) {
    let mut prj = Project::default();
    for (id, tag) in [(9001, "-W1"), (9002, "-W2")] {
        prj.cables.push(Cable { id, tag: tag.into(), cores: "1 2".into(), shields: vec![Shield { id: id + 10, ..Default::default() }], ..Default::default() });
    }
    let (shield, other) = (p(40.0, 100.0), p(140.0, 100.0));
    let points = [shield, other].map(|at| place(&mut prj, CABLE_SHIELD, "", "", at));
    for (strip, from) in [("-X1", shield), ("-X2", other)] {
        place(&mut prj, "term_pe", strip, "PE", from + p(40.0, 0.0));
        wire(&mut prj, from, from + p(40.0, 0.0));
    }
    let earth = p(80.0, 60.0);
    place(&mut prj, "pot_pe", "", "PE", earth);
    wire(&mut prj, earth, shield + p(40.0, 0.0));
    for id in points {
        choose(&mut prj, id, "-W1", None).unwrap();
    }
    prj.bind_devices();
    (prj, points)
}

fn point(prj: &Project, id: u64) -> &SymbolInst {
    prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.id == id).unwrap()
}

fn messages(prj: &Project) -> Vec<(Severity, String)> {
    problems(prj).iter().map(|i| (i.severity, i.message())).collect()
}

#[test]
fn a_new_shield_point_has_no_tag_and_becomes_no_device() {
    let mut prj = Project::default();
    place(&mut prj, "coil", "-K1", "", p(40.0, 40.0));
    let id = place(&mut prj, CABLE_SHIELD, "", "", p(100.0, 100.0));
    assert_eq!((point(&prj, id).tag.as_str(), point(&prj, id).shield), ("", 0));
    let (prj, _) = drawn();
    assert!(!prj.all_tags().iter().any(|t| t == "-W1") && !prj.devices.contains_key("-W1"), "{:?}", prj.all_tags());
    assert!(!crate::index::Index::build(&prj).devices.contains_key("-W1"));
}

#[test]
fn the_shield_is_connected_where_it_is_wired_and_takes_no_core() {
    let (prj, points) = drawn();
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let all = connections(&prj, &nl, &open);
    let of: Vec<_> = all.iter().filter(|c| [c.a, c.b].iter().any(|e| points.contains(&prj.pages[0].symbols[e.sym].id))).collect();
    let mut ends: Vec<Vec<String>> = of.iter().map(|c| [c.a, c.b].map(|e| pin_designation(&prj, e)).into_iter().collect()).collect();
    ends.iter_mut().for_each(|e| e.sort());
    ends.sort();
    assert_eq!(ends, [["-W1:SH", "-X1:PE"], ["-W1:SH", "-X2:PE"]], "no connection between the two symbols");
    assert!(of.iter().all(|c| c.cable.is_empty() && c.core.is_empty() && c.potential == "PE"), "the shield carries PE to its other end: {of:?}");
    assert_ne!(open.pin_net[&(points[0], 0)], open.pin_net[&(points[1], 0)]);
    assert!(prj.cables[0].core_rows.is_empty());
}

#[test]
fn choosing_takes_the_overall_shield_or_the_one_given_and_refuses_what_does_not_fit() {
    let (mut prj, [id, _]) = drawn();
    let coil = place(&mut prj, "coil", "-K1", "", p(300.0, 40.0));
    let before = prj.clone();
    assert!(choose(&mut prj, coil, "-W1", None).is_err());
    assert!(choose(&mut prj, id, "-W9", None).is_err());
    assert!(choose(&mut prj, id, "-W1", Some(9012)).is_err(), "the shield of another cable");
    prj.cables[1].shields[0].extent = ShieldExtent::None;
    assert!(choose(&mut prj, id, "-W2", None).is_err());
    prj.cables[1].shields[0].extent = ShieldExtent::All;
    assert_eq!(prj, before);
    let pair = |id, extent| Shield { id, extent, ..Default::default() };
    prj.cables[1].shields = vec![pair(9021, ShieldExtent::Group), pair(9022, ShieldExtent::Group)];
    assert!(choose(&mut prj, id, "-W2", None).is_err(), "which of the two is not said");
    assert_eq!(choose(&mut prj, id, "-W2", Some(9022)), Ok(9022));
    assert_eq!((point(&prj, id).tag.as_str(), point(&prj, id).pins[0].as_str()), ("-W2", "SH2"));
    // A shield only the type of the cable names gets its row.
    prj.cables[1].shields.clear();
    prj.cables[1].cable_type = "LiYCY".into();
    let made = choose(&mut prj, id, "-W2", None).unwrap();
    assert_eq!(prj.cables[1].shields.iter().map(|s| (s.id, s.extent)).collect::<Vec<_>>(), [(made, ShieldExtent::All)]);
    // Typed as a tag it is the same choice, never a tag alone.
    assert!(crate::placement_ops::retag(&mut prj, id, "-K1").is_err());
    assert_eq!(crate::placement_ops::retag(&mut prj, id, "-W1"), Ok(true));
    assert_eq!((point(&prj, id).shield, point(&prj, id).values.cable()), (9011, "-W1"));
}

#[test]
fn the_point_follows_its_cable_by_the_id_of_the_shield() {
    let (mut prj, [id, _]) = drawn();
    ops::rename_cable(&mut prj, "-W1", "-W7");
    prj.bind_devices();
    assert_eq!((point(&prj, id).tag.as_str(), point(&prj, id).shield), ("-W7", 9011));
    // The tags of two cables exchanged in the file alone: the symbol stays with its shield.
    prj.cables[0].tag = "-W2".into();
    prj.cables[1].tag = "-W7".into();
    prj.bind_devices();
    assert_eq!((point(&prj, id).tag.as_str(), point(&prj, id).values.cable()), ("-W2", "-W2"));
}

#[test]
fn a_cable_or_shield_that_is_gone_is_reported_and_never_replaced() {
    let (mut prj, [id, _]) = drawn();
    let mut gone = prj.clone();
    gone.cables[0].shields.clear();
    gone.bind_devices();
    assert_eq!(messages(&gone), [(Severity::Warning, "-W1: the shield of this symbol is no longer there".to_string())]);
    ops::remove_cable(&mut prj, 0);
    // Another cable takes the tag.
    prj.cables[0].tag = "-W1".into();
    prj.bind_devices();
    assert_eq!((point(&prj, id).tag.as_str(), prj.cables[0].shields[0].id), ("", 9012));
    assert_eq!(messages(&prj).len(), 2);
    assert!(messages(&prj).iter().all(|m| m.0 == Severity::Warning && m.1.contains("no cable is chosen")), "{:?}", messages(&prj));
}

#[test]
fn a_copy_has_the_shield_of_the_copied_cable_or_none() {
    let (mut prj, [id, _]) = drawn();
    let clip = ops::copy_with_data(&prj, 0, &[id].into());
    let with = ops::paste(&mut prj, 0, &clip, p(40.0, 200.0));
    let new = point(&prj, *with.iter().next().unwrap()).clone();
    let cable = prj.cable(&new.tag).expect("the clip brings its cable");
    assert_ne!((new.tag.as_str(), new.shield), ("-W1", 9011));
    assert_eq!(cable.shields[0].id, new.shield);
    assert_eq!(messages(&prj).iter().filter(|m| m.1.starts_with("-W1:")).count(), 0);
    // A clip without the cable.
    let bare = ops::copy(&prj.pages[0], &[id].into());
    let cables = prj.cables.len();
    let with = ops::paste(&mut prj, 0, &bare, p(40.0, 240.0));
    let new = point(&prj, *with.iter().next().unwrap()).clone();
    assert_eq!((new.tag.as_str(), new.shield, prj.cables.len()), ("", 0, cables));
}

#[test]
fn a_drawn_shield_and_its_ends_do_not_contradict_each_other_silently() {
    let (mut prj, [_, second]) = drawn();
    assert_eq!(messages(&prj), []);
    let is = |prj: &Project| messages(prj).into_iter().map(|m| m.0).collect::<Vec<_>>();
    for (ends, want) in [(ShieldEnds::First, Severity::Warning), (ShieldEnds::None, Severity::Warning)] {
        prj.cables[0].shields[0].ends = ends;
        assert_eq!(is(&prj), [want], "{ends:?}");
    }
    assert!(messages(&prj)[0].1.starts_with("-W1: shield SH is drawn at 2 points"), "{:?}", messages(&prj));
    prj.pages[0].symbols.retain(|s| s.id != second);
    prj.cables[0].shields[0].ends = ShieldEnds::First;
    assert_eq!(is(&prj), []);
    prj.cables[0].shields[0].ends = ShieldEnds::Both;
    assert_eq!(is(&prj), [Severity::Info], "both is what nobody set");
    // The ends of a shield over a group cannot be set.
    prj.cables[0].shields[0].extent = ShieldExtent::Group;
    assert_eq!(is(&prj), []);
    prj.cables[0].shields[0].extent = ShieldExtent::None;
    assert_eq!(is(&prj), [Severity::Warning]);
}

#[test]
fn a_renamed_shield_renames_its_points_but_not_what_was_typed() {
    let (mut prj, [first, second]) = drawn();
    prj.pages[0].symbols.iter_mut().find(|s| s.id == second).unwrap().pins[0] = "S".into();
    prj.cables[0].shields[0].name = "Braid".into();
    redesignate(&mut prj, 0, 9011, "SH");
    assert_eq!([first, second].map(|id| point(&prj, id).pins[0].clone()), ["Braid", "S"]);
}

#[test]
fn a_symbol_without_a_shield_writes_no_field() {
    let (prj, [id, _]) = drawn();
    assert!(!serde_json::to_string(&SymbolInst::default()).unwrap().contains("shield"));
    let text = serde_json::to_string(point(&prj, id)).unwrap();
    assert!(text.contains("\"shield\":9011"), "{text}");
}

#[test]
fn a_shield_joined_to_the_wire_of_a_core_leaves_the_core_its_connection() {
    let mut prj = Project::default();
    prj.cables.push(Cable { id: 9001, tag: "-W1".into(), cores: "PE".into(), shields: vec![Shield { id: 9011, ..Default::default() }], ..Default::default() });
    place(&mut prj, "term_pe", "-X1", "PE", p(84.0, 136.0));
    place(&mut prj, "term_pe", "-X2", "PE", p(84.0, 168.0));
    // From the lower side of -X1:PE to -X2:PE, the shield joined between them.
    wire(&mut prj, p(84.0, 144.0), p(84.0, 168.0));
    let core = prj.pages[0].wires.last_mut().unwrap();
    (core.cable, core.core) = ("-W1".into(), "PE".into());
    let core = core.id;
    let point = place(&mut prj, CABLE_SHIELD, "", "", p(100.0, 148.0));
    choose(&mut prj, point, "-W1", None).unwrap();
    wire(&mut prj, p(100.0, 148.0), p(84.0, 148.0));
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let all = connections(&prj, &nl, &open);
    let listed: Vec<_> = all.iter().map(|c| (pin_designation(&prj, c.a), pin_designation(&prj, c.b), c.cable.as_str(), c.core.as_str())).collect();
    assert_eq!(listed, [("-X1:PE".into(), "-X2:PE".into(), "-W1", "PE"), ("-W1:SH".into(), "-X1:PE".into(), "", "")]);
    assert_eq!(crate::netlist::wire_cores(&all).get(&(0, core)), Some(&("-W1", "PE")));
}
