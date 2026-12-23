#![allow(unused_imports)]
use std::collections::BTreeSet;
use openecraft_core::symlib::ema::connections::*;
// uses of the module
use openecraft_core::symlib::ema::{xy, Frame, Variant};
use openecraft_core::geom::{p, P};
use openecraft_core::model::structure::{Dt, StructureBox};
use openecraft_core::model::{ConnDef, Junction, JunctionKind, SymbolInst, TeeDir};
use openecraft_core::symlib::UserSymbol;
use openecraft_parts::xml::Element;
use serde::{Deserialize, Serialize};
use openecraft_core::symlib::UserPin;

/// A device, two T-nodes (one turned), an angle, an interruption point, a connection
/// definition point and a structure box; the page is Y down from 100 mm.
const MACRO: &str = r#"<EplanPxfRoot Name="Feeder" Type="WindowMacro">
<MacroVariant MacroFuncType="1" VariantId="0" ReferencePoint="0/100/0">
<ESymLib ID="0" Name="SPECIAL"/><ESymLib ID="1" Name="LIB"/><O4><O26>
<O17 A185="1;2" A1261="1" A1262="5" A1263="0"><P11 P20006="-K1"/><S40x1201 A762="20/80"/></O17>
<O42 A1="42/1" A1261="0" A1262="64" A1263="0"><S40x1201 A762="20/90"/></O42>
<O42 A1="42/2" A1261="0" A1262="70" A1263="0"><S40x1201 A762="40/90"/></O42>
<O42 A1="42/3" A1261="0" A1262="64" A1263="0"><S40x1201 A762="60/90"><S39x761 A751="0" A752="1" A753="-1" A754="0"/></S40x1201></O42>
<O70 A1="70/1" A1261="0" A1262="8" A1263="0"><S40x1201 A762="5/90"/><P144 P20013="L" P20014="1"/><S53x5 A771="24811" A501="0/3"/></O70>
<O59 A1="59/1" A1261="0" A1262="45" A1263="0"><S40x1201 A762="20/70"/></O59>
<O88 A1="88/1" A1261="0" A1262="2" A1263="0" A1631="0/-30" A1632="70/0"><S40x1201 A762="0/95"/><P144 P1200="F1" P1400="C1"/><S89x5 A1651="0/-30" A1652="70/0"/></O88>
</O26></O4></MacroVariant></EplanPxfRoot>"#;

fn definition(key: &str, pins: &[(P, u8)]) -> UserSymbol {
    UserSymbol {
        key: key.into(),
        pins: pins.iter().enumerate().map(|(i, (q, _))| UserPin { pos: *q, label: (i + 1).to_string(), internal: false, ..Default::default() }).collect(),
        pin_directions: pins.iter().enumerate().map(|(i, (_, d))| (i, *d)).collect(),
        ..Default::default()
    }
}

/// The device and the SPECIAL definitions (up 1, right 2, down 4, left 8): a T-node
/// fed from the left, straight on to the right, then down; an angle from the left down;
/// an interruption point connecting to the right or the left.
fn definitions() -> Vec<UserSymbol> {
    vec![
        UserSymbol {
            key: "user:eplan-lib:LIB:5:0".into(),
            pins: vec![UserPin { pos: p(0., -4.), label: "1".into(), internal: false, ..Default::default() }, UserPin { pos: p(0., 4.), label: "2".into(), internal: false, ..Default::default() }],
            ..Default::default()
        },
        definition("user:eplan-lib:SPECIAL:64:0", &[(P::default(), 8), (P::default(), 2), (p(0., 2.), 4)]),
        definition("user:eplan-lib:SPECIAL:70:0", &[(P::default(), 8), (P::default(), 4)]),
        definition("user:eplan-lib:SPECIAL:8:0", &[(P::default(), 2), (P::default(), 8)]),
    ]
}

#[test]
fn connection_records_become_native_objects() {
    let v = &openecraft_core::symlib::ema::decode_with_library(MACRO, &definitions()).unwrap()[0];
    assert!(v.unresolved.is_empty(), "{:?}", v.unresolved);
    assert_eq!(v.devices.iter().map(|d| d.tag.as_str()).collect::<Vec<_>>(), ["-K1"], "a device with connection symbols is a window of its own");
    let c = &v.connections;
    let tee = |pos, dir, variant| Junction { id: 0, pos, kind: JunctionKind::Tee, dir, variant, dot: false };
    assert_eq!(
        c.junctions,
        [tee(p(20., 10.), TeeDir::Down, 1), Junction::corner(p(40., 10.), TeeDir::Down, TeeDir::Left), tee(p(60., 10.), TeeDir::Right, 2)]
    );
    // Turned towards the T-node in line with it, its connection point to the right.
    let intr = &c.interruptions[0];
    assert_eq!((intr.sym.as_str(), intr.label.as_str(), intr.pos, intr.rot), ("intr", "L1", p(5., 10.), 1));
    assert_eq!(c.conn_defs.iter().map(|x| x.pos).collect::<Vec<_>>(), [p(20., 30.)]);
    let b = &c.structure_boxes[0];
    assert_eq!((b.a, b.b, b.structure.function.as_str(), b.structure.location.as_str()), (p(0., 5.), p(70., 35.), "F1", "C1"));
    // The property texts of the interruption point and the box's own rectangle are the
    // native objects' to draw.
    assert!(v.symbol.prims.is_empty(), "{:?}", v.symbol.prims);

    let m = openecraft_core::macros::eplan_window(v).unwrap();
    assert!(m.autoconnect);
    assert_eq!((m.clip.symbols.len(), m.clip.junctions.len(), m.clip.conn_defs.len(), m.clip.structure_boxes.len()), (2, 3, 1, 1));
    assert_eq!(m.clip.symbols[1].sym, "intr");
}

#[test]
fn the_t_node_up_down_right_is_a_connection_symbol_too() {
    // SPECIAL 66 (TOUR) of the SITOP and Festo macros, as EPLAN's SPECIAL library defines it.
    let tour = MACRO.replacen(r#"A1262="64" A1263="0"><S40x1201 A762="20/90"/>"#, r#"A1262="66" A1263="0"><S40x1201 A762="20/90"/>"#, 1);
    let mut defs = definitions();
    defs.push(definition("user:eplan-lib:SPECIAL:66:0", &[(P::default(), 1), (P::default(), 4), (P::default(), 2)]));
    let v = &openecraft_core::symlib::ema::decode_with_library(&tour, &defs).unwrap()[0];
    assert!(v.unresolved.is_empty(), "{:?}", v.unresolved);
    let j = &v.connections.junctions[0];
    assert_eq!((j.pos, j.kind), (p(20., 10.), JunctionKind::Tee));
    assert_eq!(j.links()[0], (TeeDir::Up, TeeDir::Down));
    // Without its definition it waits for one, like the other T-nodes.
    let v = &openecraft_core::symlib::ema::decode_with_library(&tour, &definitions()).unwrap()[0];
    assert_eq!(v.unresolved.iter().map(|u| u.reason.as_str()).collect::<Vec<_>>(), ["connection symbol; its directions need the SPECIAL definition"]);
}

#[test]
fn connection_symbols_without_their_definition_stay_unresolved() {
    let v = &openecraft_core::symlib::ema::decode_with_library(MACRO, &definitions()[..1]).unwrap()[0];
    let unresolved: Vec<_> = v.unresolved.iter().map(|u| (u.master.as_str(), u.reason.as_str())).collect();
    let reason = "connection symbol; its directions need the SPECIAL definition";
    assert_eq!(unresolved, [("SPECIAL/64/0", reason), ("SPECIAL/64/0", reason)]);
    // The angle has a built-in definition.
    assert_eq!(v.connections.junctions, [Junction::corner(p(40., 10.), TeeDir::Down, TeeDir::Right)]);
    // The other records need no definition; the interruption point turns to the angle.
    assert_eq!((v.connections.interruptions.len(), v.connections.conn_defs.len(), v.connections.structure_boxes.len()), (1, 1, 1));
    assert_eq!(v.connections.interruptions[0].rot, 1);
}

#[test]
fn a_device_whose_connection_symbols_all_stay_unresolved_is_no_window() {
    let others = ["A1=\"42/2\"", "A1=\"42/3\"", "<O70", "<O59", "<O88"];
    let tee_only = MACRO.lines().filter(|l| !others.iter().any(|k| l.contains(k))).collect::<Vec<_>>().join("\n");
    let v = &openecraft_core::symlib::ema::decode_with_library(&tee_only, &definitions()[..1]).unwrap()[0];
    assert_eq!(v.unresolved.len(), 1);
    assert!(v.devices.is_empty() && v.connections.is_empty());
    assert_eq!(v.symbol.pins.len(), 2, "the device is the symbol itself");
    assert!(openecraft_core::macros::eplan_window(v).is_none());
    // With the definition of its T-node it is a window that draws its connections.
    let v = &openecraft_core::symlib::ema::decode_with_library(&tee_only, &definitions()).unwrap()[0];
    assert_eq!((v.devices.len(), v.connections.junctions.len()), (1, 1));
    assert!(openecraft_core::macros::eplan_window(v).is_some_and(|m| m.autoconnect));
}

#[test]
fn junction_kinds_follow_the_number_of_arms() {
    let at = Frame { origin: p(4., 4.), x: p(1., 0.), y: p(0., -1.) };
    let o = P::default();
    // Four arms: the straight line first, then the other target of each of its ends.
    let crossing = junction(&definition("x", &[(o, 1), (o, 4), (o, 2), (o, 8)]), at).unwrap();
    assert_eq!((crossing.kind, crossing.dot), (JunctionKind::Crossing, true));
    let pair = |x: TeeDir, y: TeeDir| if x < y { (x, y) } else { (y, x) };
    let links: BTreeSet<_> = crossing.links().into_iter().map(|(x, y)| pair(x, y)).collect();
    assert_eq!(links, [pair(TeeDir::Up, TeeDir::Down), pair(TeeDir::Up, TeeDir::Right), pair(TeeDir::Down, TeeDir::Left)].into());
    // A T-node fed from its stem, all points on one spot: a dot.
    let tee = junction(&definition("t", &[(o, 4), (o, 8), (o, 2)]), at).unwrap();
    assert_eq!((tee.dir, tee.variant, tee.dot), (TeeDir::Down, 3, true));
    // Two arms in line, repeated arms and missing directions are no junction.
    assert!(junction(&definition("l", &[(o, 2), (o, 8)]), at).is_none());
    assert!(junction(&definition("r", &[(o, 2), (o, 2), (o, 4)]), at).is_none());
    assert!(junction(&UserSymbol { pins: vec![UserPin::default(); 2], ..Default::default() }, at).is_none());
}

#[test]
fn angles_without_their_definition_connect_as_festo_draws_them() {
    // Variants A to D: right and down, right and up, up and left, left and down; the
    // mirrored ones stay unresolved.
    let angles: String = (0..5).map(|v| format!(r#"<O42 A1="42/{v}" A1261="0" A1262="70" A1263="{v}"><S40x1201 A762="{}/90"/></O42>"#, 20 + 10 * v)).collect();
    let text = MACRO.lines().filter(|l| !l.starts_with("<O42") && !l.starts_with("<O70") && !l.starts_with("<O59") && !l.starts_with("<O88")).collect::<Vec<_>>().join("\n").replace("</O17>", &format!("</O17>{angles}"));
    let v = &openecraft_core::symlib::ema::decode_with_library(&text, &definitions()[..1]).unwrap()[0];
    let corner = |x: f32, v, h| Junction::corner(p(x, 10.), v, h);
    assert_eq!(
        v.connections.junctions,
        [corner(20., TeeDir::Down, TeeDir::Right), corner(30., TeeDir::Up, TeeDir::Right), corner(40., TeeDir::Up, TeeDir::Left), corner(50., TeeDir::Down, TeeDir::Left)]
    );
    assert_eq!(v.unresolved.iter().map(|u| u.master.as_str()).collect::<Vec<_>>(), ["SPECIAL/70/4"]);
}
