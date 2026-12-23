#![allow(unused_imports)]
use openecraft_core::netlist::*;
// uses of the module
use openecraft_core::netlist::paths::LocalRoutes;
use openecraft_core::netlist::queries::NetQueries;
use openecraft_core::netlist::landing::landings;
use openecraft_core::geom::P;
use openecraft_core::device_boxes;
use openecraft_core::model::{Page, PageKind, Project, SymbolInst};
use openecraft_core::symbols::{Func, SymbolDef};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::Arc;
use openecraft_core::geom::on_segment_interior;

#[test]
fn interruption_scope_separates_equal_names_without_changing_the_label() {
    let mut prj = Project::default();
    for (id, scope) in [(1, "CC1"), (2, "CC1"), (3, "CC2"), (4, "")] {
        let mut s = sym(id, "intr", p(id as f32 * 20., 40.), "", "L");
        if !scope.is_empty() {
            s.values.insert("function.connection_scope".into(), scope.into());
        }
        prj.pages[0].symbols.push(s);
    }
    let nets = Netlist::build(&prj, true);
    assert_eq!(nets.pin_net[&(1, 0)], nets.pin_net[&(2, 0)]);
    assert_ne!(nets.pin_net[&(1, 0)], nets.pin_net[&(3, 0)]);
    assert_ne!(nets.pin_net[&(1, 0)], nets.pin_net[&(4, 0)]);
    assert!(nets.nets.iter().all(|net| net.name == "L"));
    assert_eq!(prj.pages[0].symbols[0].label, "L");
    let restored: Project = serde_json::from_str(&serde_json::to_string(&prj).unwrap()).unwrap();
    assert_eq!(Netlist::build(&restored, true).pin_net, nets.pin_net);
}

#[test]
fn imported_junction_connects_paths_without_becoming_a_device_endpoint() {
    use openecraft_core::symlib::{UserPin, UserSymbol};
    let mut prj = Project::default();
    prj.symbols.push(UserSymbol {
        key: "user:junction".into(), func: Func::Junction,
        pins: vec![UserPin { pos: p(0., 0.), label: "a".into(), internal: false, ..Default::default() }, UserPin { pos: p(5., 0.), label: "a".into(), internal: false, ..Default::default() }],
        bridges: vec![(0, 1)], ..Default::default()
    });
    prj.symbols.push(UserSymbol {
        key: "user:end".into(), pins: vec![UserPin { pos: p(0., 0.), label: "1".into(), internal: false, ..Default::default() }], ..Default::default()
    });
    prj.pages[0].symbols = vec![
        SymbolInst { id: 1, sym: "user:end".into(), tag: "-A1".into(), pos: p(10., 20.), ..Default::default() },
        SymbolInst { id: 2, sym: "user:junction".into(), pos: p(20., 20.), ..Default::default() },
        SymbolInst { id: 3, sym: "user:end".into(), tag: "-A2".into(), pos: p(40., 20.), ..Default::default() },
    ];
    prj.pages[0].wires = vec![
        openecraft_core::model::Wire { id: 4, a: p(10., 20.), b: p(20., 20.), ..Default::default() },
        openecraft_core::model::Wire { id: 5, a: p(25., 20.), b: p(40., 20.), ..Default::default() },
    ];
    let nets = Netlist::build(&prj, true);
    assert_eq!(nets.pin_net.get(&(1, 0)), nets.pin_net.get(&(3, 0)));
    assert!(!nets.pin_net.contains_key(&(2, 0)));
    assert!(nets.nets.iter().any(|net| net.pins.len() == 2));
}
use openecraft_core::geom::p;
use openecraft_core::model::Wire;

fn sym(id: u64, key: &str, pos: P, tag: &str, label: &str) -> SymbolInst {
    let def = openecraft_core::symbols::builtin(key).unwrap();
    SymbolInst {
        id,
        sym: key.into(),
        pos,
        tag: tag.into(),
        label: label.into(),
        pins: def.pins.iter().map(|x| x.label.to_string()).collect(),
        ..Default::default()
    }
}

#[test]
fn wire_connects_pins_and_potential_names_net() {
    let mut prj = Project::default();
    let page = &mut prj.pages[0];
    page.symbols.push(sym(10, "pot_24", p(100.0, 40.0), "", "+24V"));
    page.symbols.push(sym(11, "coil", p(100.0, 100.0), "-K1", ""));
    // potential pin at (100,44), coil A1 at (100,96)
    page.wires.push(Wire { id: 20, a: p(100.0, 44.0), b: p(100.0, 96.0), ..Default::default() });
    let nl = Netlist::build(&prj, true);
    let n1 = nl.pin_net[&(11, 0)];
    assert_eq!(nl.nets[n1].name, "+24V");
    assert_eq!(nl.wire_net[&20], n1);
    // A2 is unconnected
    assert!(nl.unconnected.iter().any(|&(_, id, pin)| id == 11 && pin == 1));
}

#[test]
fn t_junction_connects() {
    let mut prj = Project::default();
    let page = &mut prj.pages[0];
    page.wires.push(Wire { id: 1, a: p(0.0, 0.0), b: p(40.0, 0.0), ..Default::default() });
    page.wires.push(Wire { id: 2, a: p(20.0, 0.0), b: p(20.0, 20.0), ..Default::default() });
    let nl = Netlist::build(&prj, true);
    assert_eq!(nl.wire_net[&1], nl.wire_net[&2]);
    assert_eq!(junctions(&prj, &prj.pages[0]).len(), 1);
}

/// Issue #317: terminals staggered by one grid step, the wire from the side of -X1:8
/// runs across the lower connection point of -X1:9. A wire drawn from that point
/// belongs to -X1:9 only; it does not branch off the wire passing over it.
#[test]
fn a_wire_from_a_connection_point_does_not_branch_off_a_wire_running_across_it() {
    let mut prj = Project::default();
    let page = &mut prj.pages[0];
    page.symbols.push(sym(1, "term", p(100.0, 100.0), "-X1", "8"));
    page.symbols.push(sym(2, "term", p(108.0, 92.0), "-X1", "9"));
    page.symbols.push(sym(3, "intr", p(160.0, 96.0), "", "2L1"));
    page.symbols.push(sym(4, "intr", p(160.0, 120.0), "", "1L3"));
    let lower = p(108.0, 96.0);
    // From the upper point of -X1:8 past the lower one of -X1:9 to 2L1.
    page.wires.push(Wire { id: 10, a: p(100.0, 96.0), b: p(160.0, 96.0), ..Default::default() });
    // Drawn from -X1:9 down to 1L3.
    page.wires.push(Wire { id: 11, a: lower, b: p(108.0, 120.0), ..Default::default() });
    page.wires.push(Wire { id: 12, a: p(108.0, 120.0), b: p(160.0, 120.0), ..Default::default() });
    let nl = Netlist::build(&prj, false);
    assert_eq!(nl.wire_net[&11], nl.pin_net[&(2, 1)], "the wire belongs to -X1:9");
    assert_ne!(nl.wire_net[&10], nl.wire_net[&11], "2L1 and 1L3 stay apart");
    assert_eq!(nl.wire_net[&10], nl.pin_net[&(1, 0)]);
    assert!(!junctions(&prj, &prj.pages[0]).iter().any(|q| q.same(lower)), "no connection dot");

    // A wire ending there from the other side joins them all, as does a connection symbol.
    let mut prj2 = prj.clone();
    prj2.pages[0].wires.push(Wire { id: 13, a: p(108.0, 80.0), b: lower, ..Default::default() });
    let nl = Netlist::build(&prj2, false);
    assert_eq!(nl.wire_net[&13], nl.wire_net[&11]);
    prj.pages[0].junctions.push(openecraft_core::model::Junction::new(openecraft_core::model::JunctionKind::Crossing, lower));
    let nl = Netlist::build(&prj, false);
    assert_eq!(nl.wire_net[&10], nl.wire_net[&11], "joined by a connection symbol");
    // On a point that is no connection point a wire end still makes a T-junction.
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 1, a: p(100.0, 96.0), b: p(160.0, 96.0), ..Default::default() });
    prj.pages[0].wires.push(Wire { id: 2, a: lower, b: p(108.0, 120.0), ..Default::default() });
    assert_eq!(Netlist::build(&prj, false).wire_net[&1], Netlist::build(&prj, false).wire_net[&2]);
}

#[test]
fn devices_in_the_cabinet_are_chained_before_field_devices() {
    let prj = openecraft_core::sample::demo_project();
    let nl = Netlist::build(&prj, true);
    let open = Netlist::build(&prj, false);
    let pairs: Vec<(String, String)> = connections(&prj, &nl, &open).into_iter().map(|c| (pin_designation(&prj, c.a), pin_designation(&prj, c.b))).collect();
    // 0 V: the two door lamps are bridged in the cabinet, one wire leaves for the valve.
    assert!(pairs.contains(&("-P1:X2".into(), "-P2:X2".into())), "{pairs:?}");
    assert!(pairs.contains(&("-P2:X2".into(), "-Y1:A2".into())));
    assert!(!pairs.iter().any(|(a, b)| a == "-Y1:A2" || (b == "-Y1:A2" && a == "-P1:X2")));
}

/// Pseudo-random wires (straight and diagonal, sharing end points): the row / column
/// shortcut of `junctions` finds the same dots as testing every end against every wire.
#[test]
fn junctions_match_the_exhaustive_count() {
    let mut page = Page::new(1, "1", "", PageKind::Schematic);
    let mut seed = 12345u64;
    let mut next = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 33) % 13) as f32 * 4.0
    };
    for id in 1..=120u64 {
        let a = p(next(), next());
        let b = match id % 3 {
            0 => p(a.x, next()),
            1 => p(next(), a.y),
            _ => p(next(), next()),
        };
        page.wires.push(Wire { id, a, b, ..Default::default() });
    }
    let mut expected: Vec<(i64, i64)> = wire_ends(&page)
        .values()
        .filter(|(q, n)| n + 2 * page.wires.iter().filter(|w| on_segment_interior(*q, w.a, w.b)).count() >= 3)
        .map(|(q, _)| q.key())
        .collect();
    let mut got: Vec<(i64, i64)> = junctions(&Project::default(), &page).iter().map(|q| q.key()).collect();
    expected.sort();
    got.sort();
    assert!(expected.len() > 5, "{expected:?}");
    assert_eq!(got, expected);
}

#[test]
fn wire_ends_touching_nothing_are_open() {
    let mut prj = Project::default();
    let page = &mut prj.pages[0];
    page.symbols.push(sym(11, "coil", p(100.0, 100.0), "-K1", ""));
    // From A1 (100,96) up into empty space, a branch ending on that wire.
    page.wires.push(Wire { id: 1, a: p(100.0, 96.0), b: p(100.0, 60.0), ..Default::default() });
    page.wires.push(Wire { id: 2, a: p(60.0, 80.0), b: p(100.0, 80.0), ..Default::default() });
    page.wires.push(Wire { id: 3, a: p(60.0, 80.0), b: p(60.0, 40.0), ..Default::default() });
    let open = open_wire_ends(&prj, &prj.pages[0]);
    assert_eq!(open, vec![(1, p(100.0, 60.0)), (3, p(60.0, 40.0))]);
}

#[test]
fn a_tap_with_its_own_cross_section_keeps_it() {
    // The bars of a busbar (300 mm²) from the supply to -K1, a tap off them (35 mm²) to
    // -K2: the connection to -K2 has the tap's cross-section, not the net's.
    let mut prj = Project::default();
    let page = &mut prj.pages[0];
    page.symbols.push(sym(10, "pot_24", p(100.0, 40.0), "", "+24V"));
    page.symbols.push(sym(11, "coil", p(100.0, 100.0), "-K1", ""));
    page.symbols.push(sym(12, "coil", p(200.0, 100.0), "-K2", ""));
    page.wires.push(Wire { id: 20, a: p(100.0, 44.0), b: p(100.0, 96.0), cross_section: "300 mm²".into(), ..Default::default() });
    page.wires.push(Wire { id: 21, a: p(100.0, 70.0), b: p(200.0, 70.0), cross_section: "35 mm²".into(), ..Default::default() });
    page.wires.push(Wire { id: 22, a: p(200.0, 70.0), b: p(200.0, 96.0), cross_section: "35 mm²".into(), ..Default::default() });
    let nl = Netlist::build(&prj, true);
    let open = Netlist::build(&prj, false);
    let conns = connections(&prj, &nl, &open);
    assert_eq!(conns.len(), 1);
    assert_eq!((pin_designation(&prj, conns[0].a), pin_designation(&prj, conns[0].b)), ("-K1:A1".to_string(), "-K2:A1".to_string()));
    assert_eq!(conns[0].cross_section, "35 mm²");
    assert_eq!(openecraft_core::potentials::props_of(&prj, &nl, &open.nets[0]).cross_section, "300 mm²", "the net's own");
}

#[test]
fn potentials_and_interruptions_without_pins_name_nothing() {
    // User symbols may have the function of a potential without a connection point.
    let mut prj = Project::default();
    for (key, func) in [("user:pot", Func::Potential), ("user:int", Func::Interruption)] {
        prj.symbols.push(openecraft_core::model::symlib::UserSymbol { key: key.into(), func, ..Default::default() });
    }
    let page = &mut prj.pages[0];
    page.symbols.push(SymbolInst { id: 10, sym: "user:pot".into(), pos: p(40.0, 40.0), label: "L1".into(), ..Default::default() });
    page.symbols.push(SymbolInst { id: 11, sym: "user:int".into(), pos: p(80.0, 40.0), label: "A".into(), ..Default::default() });
    let nl = Netlist::build(&prj, true);
    assert!(nl.nets.iter().all(|n| !n.named));
    let _ = openecraft_core::analysis::Analysis::build(&prj);
}
#[test]
fn internal_bridge_attachments_connect_without_becoming_device_endpoints() {
    let mut project = Project::default();
    let definition = openecraft_core::symlib::UserSymbol {
        key: "user:bridge".into(),
        pins: vec![
            openecraft_core::symlib::UserPin { pos: p(0.,0.), label: "1".into(), internal:false, ..Default::default() },
            openecraft_core::symlib::UserPin { pos: p(4.,0.), label: String::new(), internal:true, ..Default::default() },
            openecraft_core::symlib::UserPin { pos: p(8.,0.), label: "2".into(), internal:false, ..Default::default() },
        ],
        bridges:vec![(0,1),(1,2)], ..Default::default()
    };
    project.pages[0].symbols.push(SymbolInst { id:2,sym:definition.key.clone(),..Default::default() });
    project.symbols.push(definition);
    let nets=Netlist::build(&project,true);
    assert_eq!(nets.pin_net[&(2,0)],nets.pin_net[&(2,2)]);
    assert!(!nets.pin_net.contains_key(&(2,1)));
    assert_eq!(nets.connection_point_net[&(2,1)],nets.pin_net[&(2,0)]);
    assert_eq!(nets.nets.iter().map(|n|n.pins.len()).sum::<usize>(),2);
}

#[test]
fn junction_attachment_points_expose_wire_membership_without_device_pins() {
    let mut project=Project::default();
    let definition=openecraft_core::symlib::UserSymbol {
        key:"user:joint".into(),func:Func::Junction,
        pins:vec![openecraft_core::symlib::UserPin {pos:p(0.,0.),..Default::default()},openecraft_core::symlib::UserPin {pos:p(5.,0.),..Default::default()}],
        bridges:vec![(0,1)],..Default::default()
    };
    project.pages[0].symbols.push(SymbolInst {id:2,sym:definition.key.clone(),..Default::default()});
    project.pages[0].wires.push(openecraft_core::model::Wire {id:3,a:p(-5.,0.),b:p(0.,0.),..Default::default()});
    project.symbols.push(definition);
    let nets=Netlist::build(&project,true);
    assert!(nets.pin_net.is_empty());
    assert_eq!(nets.connection_point_net[&(2,0)],nets.wire_net[&3]);
    assert_eq!(nets.connection_point_net[&(2,1)],nets.wire_net[&3]);
    assert_eq!(nets.nets.len(),1);
    assert!(nets.nets[0].pins.is_empty());
}

#[test]
fn continuous_wire_connects_intermediate_terminal_bridge_attachments() {
    let mut project=Project::default();
    let definition=openecraft_core::symlib::UserSymbol {
        key:"user:terminal-rail".into(),func:Func::Terminal,
        pins:vec![
            openecraft_core::symlib::UserPin {pos:p(0.,0.),label:"1".into(),internal:false, ..Default::default() },
            openecraft_core::symlib::UserPin {pos:p(0.,2.),label:String::new(),internal:true, ..Default::default() },
        ],bridges:vec![(0,1)],..Default::default()
    };
    for (id,x) in [(10,0.),(11,10.),(12,20.)] {
        project.pages[0].symbols.push(SymbolInst {id,sym:definition.key.clone(),pos:p(x,0.),..Default::default()});
    }
    project.symbols.push(definition);
    project.pages[0].wires.push(openecraft_core::model::Wire {id:30,a:p(0.,2.),b:p(20.,2.),..Default::default()});
    let net=Netlist::build(&project,true);
    assert_eq!(net.pin_net[&(10,0)],net.pin_net[&(11,0)]);
    assert_eq!(net.pin_net[&(11,0)],net.pin_net[&(12,0)]);
    let open=Netlist::build(&project,false);
    assert_ne!(open.pin_net[&(10,0)],open.pin_net[&(11,0)]);
    assert_eq!(open.connection_point_net[&(10,1)],open.connection_point_net[&(11,1)]);
}

#[test]
fn decorative_pin_at_wire_crossing_does_not_join_the_conductors() {
    let mut project=Project::default();
    project.symbols.push(openecraft_core::symlib::UserSymbol {key:"user:art".into(),func:Func::Graphic,
        pins:vec![openecraft_core::symlib::UserPin {pos:p(0.,0.),..Default::default()}],..Default::default()});
    project.pages[0].symbols.push(SymbolInst {id:10,sym:"user:art".into(),..Default::default()});
    project.pages[0].wires=vec![openecraft_core::model::Wire {id:1,a:p(-10.,0.),b:p(10.,0.),..Default::default()},
                              openecraft_core::model::Wire {id:2,a:p(0.,-10.),b:p(0.,10.),..Default::default()}];
    let nets=Netlist::build(&project,true);
    assert_ne!(nets.wire_net[&1],nets.wire_net[&2]);
}
#[test]
fn decorative_symbols_do_not_create_device_endpoints() {
    let mut project=Project::default();
    let symbol=openecraft_core::symlib::UserSymbol {key:"user:decoration".into(),func:Func::Graphic,..Default::default()};
    project.pages[0].symbols.push(SymbolInst {id:2,sym:symbol.key.clone(),..Default::default()});
    project.symbols.push(symbol);
    assert!(!Func::Graphic.has_tag());
    assert!(Netlist::build(&project,true).pin_net.is_empty());
    assert!(openecraft_core::index::Index::build(&project).devices.is_empty());
}

#[test]
fn a_wire_passing_through_a_pin_on_an_implicit_page_does_not_join_it() {
    let mut project=Project::default();
    project.symbols.push(openecraft_core::symlib::UserSymbol {key:"user:point".into(),pins:vec![openecraft_core::symlib::UserPin::default()],..Default::default()});
    for (id,x) in [(1,0.),(2,20.)] {
        project.pages[0].symbols.push(SymbolInst {id,sym:"user:point".into(),tag:format!("-A{id}"),pos:p(x,0.),..Default::default()});
    }
    project.pages[0].wires.push(openecraft_core::model::Wire {id:10,a:p(0.,0.),b:p(40.,0.),..Default::default()});
    project.pages[0].wires.push(openecraft_core::model::Wire {id:11,a:p(20.,-20.),b:p(20.,20.),..Default::default()});
    let net=Netlist::build(&project,true);
    assert_ne!(net.pin_net.get(&(2,0)),net.pin_net.get(&(1,0)));
    assert_ne!(net.wire_net[&10],net.wire_net[&11],"the pin does not short the crossing wires");
}
