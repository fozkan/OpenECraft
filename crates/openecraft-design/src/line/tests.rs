use super::*;
use crate::geom::{p, P};
use crate::model::connection::PinKey;
use crate::model::{Cable, ConnDef, SymbolInst, Wire};

fn coil(prj: &mut Project, x: f32, tag: &str) {
    let def = crate::symbols::builtin("coil").unwrap();
    let id = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id, sym: "coil".into(), pos: p(x, 70.0), tag: tag.into(), pins: def.pins.iter().map(|x| x.label.to_string()).collect(), ..Default::default() });
}

fn wire(prj: &mut Project, a: P, b: P, core: &str) {
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a, b, cable: "-W1".into(), core: core.into(), ..Default::default() });
}

/// -K1 and -K2 joined at A1 by core 1 and at A2 by core 2 of -W1 (cores 1 2 3).
fn project() -> Project {
    let mut prj = Project::default();
    coil(&mut prj, 60.0, "-K1");
    coil(&mut prj, 140.0, "-K2");
    wire(&mut prj, p(60.0, 66.0), p(140.0, 66.0), "1");
    wire(&mut prj, p(60.0, 74.0), p(140.0, 74.0), "2");
    let id = prj.new_id();
    prj.cables.push(Cable { id, tag: "-W1".into(), cores: "1 2 3".into(), ..Default::default() });
    prj
}

type Carried = Vec<(String, ConnectionKey)>;

/// The core of each connection as the wires give it, and as the rows give it.
fn both(prj: &Project) -> (Carried, Carried) {
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let mut wires: Vec<_> = crate::netlist::connections(prj, &nl, &open).into_iter().filter(|c| !c.core.is_empty()).map(|c| (c.core, c.key)).collect();
    let mut rows: Vec<_> = prj.cables[0].core_rows.iter().filter_map(|r| r.connection.map(|k| (r.name.clone(), k))).collect();
    wires.sort();
    rows.sort();
    (wires, rows)
}

#[test]
fn the_rows_take_the_connections_of_the_wires_once() {
    let mut prj = project();
    assert!(migrate(&mut prj));
    let (wires, rows) = both(&prj);
    assert_eq!(wires.len(), 2);
    assert_eq!(wires, rows);
    assert!(!migrate(&mut prj));
    assert!(!sync(&mut prj));
    // Saved and read again, the rows are the same and need no migration.
    let mut back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(back.cables, prj.cables);
    assert!(!migrate(&mut back));
}

#[test]
fn the_rows_follow_an_edit_of_the_wires() {
    let mut prj = project();
    sync(&mut prj);
    // The cores exchanged: each row takes the other connection.
    let before = prj.clone();
    prj.pages[0].wires[0].core = "2".into();
    prj.pages[0].wires[1].core = "1".into();
    follow(&mut prj, &before, None);
    let (wires, rows) = both(&prj);
    assert_eq!(wires, rows);
    assert_eq!(prj.cables[0].core_rows.len(), 2);
    // A core no wire names any more is freed; its row stays.
    let before = prj.clone();
    prj.pages[0].wires[1].cable.clear();
    prj.pages[0].wires[1].core.clear();
    let page = prj.pages[0].id;
    follow(&mut prj, &before, Some(&[page]));
    assert_eq!(prj.cables[0].core_row("1").and_then(|r| r.connection), None);
    let (wires, rows) = both(&prj);
    assert_eq!(wires, rows);
}

#[test]
fn a_core_assigned_without_wires_is_kept() {
    let mut prj = project();
    let key = ConnectionKey::new((1, 0), (2, 0));
    prj.cables[0].core_row_mut("3", || 99).unwrap().connection = Some(key);
    sync(&mut prj);
    assert_eq!(prj.cables[0].core_row("3").and_then(|r| r.connection), Some(key));
    // An edit beside the wires leaves the rows alone.
    let before = prj.clone();
    prj.pages[0].symbols[0].tag = "-K3".into();
    follow(&mut prj, &before, None);
    assert_eq!(prj.cables, before.cables);
}

#[test]
fn a_core_the_cable_lacks_gets_no_row() {
    let mut prj = project();
    prj.pages[0].wires[1].core = "7".into();
    sync(&mut prj);
    assert_eq!(prj.cables[0].core_rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["1"]);
}

/// Plan 2.29, PR 3: the cable and core of a connection are those of the row that carries it, a wire's when no row does.
#[test]
fn the_connections_read_the_core_of_the_row_that_carries_them() {
    let mut prj = project();
    prj.pages[0].wires[1].cable.clear();
    prj.pages[0].wires[1].core.clear();
    sync(&mut prj);
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let drawn = crate::netlist::connections_of(&prj, &nl, &open, |_| true);
    let free = drawn.iter().find(|c| c.core.is_empty()).unwrap().key;
    prj.cables[0].core_row_mut("3", || 99).unwrap().connection = Some(free);
    let cores = |prj: &Project| -> Vec<(String, String)> {
        let mut v: Vec<_> = crate::netlist::connections(prj, &nl, &open).into_iter().map(|c| (c.cable, c.core)).collect();
        v.sort();
        v
    };
    assert_eq!(cores(&prj), [("-W1".to_string(), "1".to_string()), ("-W1".into(), "3".into())]);
    // A row of a designation the cable lacks is not read.
    prj.cables[0].cores = "1 2".into();
    assert_eq!(cores(&prj), [(String::new(), String::new()), ("-W1".into(), "1".into())]);
}

#[test]
fn a_reconnected_core_is_read_from_its_wire() {
    let read = |prj: &Project| {
        let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
        (crate::netlist::connections(prj, &nl, &open), crate::netlist::connections_of(prj, &nl, &open, |_| true))
    };
    // The two wires change places, both with a core: each connection is still drawn by a wire of
    // the cable, so the rows stay as they were. Then the second without one: the row of the first
    // follows its wire to the other connection (PR 3b-2).
    for cores in [2, 1] {
        let mut prj = project();
        if cores == 1 {
            prj.pages[0].wires[1].cable.clear();
            prj.pages[0].wires[1].core.clear();
        }
        sync(&mut prj);
        let before = prj.clone();
        let (first, second) = (prj.pages[0].wires[0].clone(), prj.pages[0].wires[1].clone());
        (prj.pages[0].wires[0].a, prj.pages[0].wires[0].b) = (second.a, second.b);
        (prj.pages[0].wires[1].a, prj.pages[0].wires[1].b) = (first.a, first.b);
        follow(&mut prj, &before, None);
        assert_eq!(prj.cables == before.cables, cores == 2);
        let (connections, wires) = read(&prj);
        assert_eq!(connections, wires);
        assert_eq!(connections.iter().filter(|c| !c.core.is_empty()).count(), cores);
    }
}

#[test]
fn the_rows_follow_the_core_of_a_pre_planned_point() {
    let mut prj = project();
    prj.pages[0].wires.pop();
    let (a, b) = (prj.pages[0].symbols[0].id, prj.pages[0].symbols[1].id);
    let id = prj.new_id();
    let point = ConnDef { id, from: Some(PinKey(a, 1)), to: Some(PinKey(b, 1)), cable: "-W1".into(), core: "2".into(), ..Default::default() };
    prj.pages[0].conn_defs.push(point);
    sync(&mut prj);
    let key = ConnectionKey::new((a, 1), (b, 1));
    assert_eq!(prj.cables[0].core_row("2").and_then(|r| r.connection), Some(key));
    let before = prj.clone();
    prj.pages[0].conn_defs[0].core = "3".into();
    follow(&mut prj, &before, None);
    assert_eq!(prj.cables[0].core_row("2").and_then(|r| r.connection), None);
    assert_eq!(prj.cables[0].core_row("3").and_then(|r| r.connection), Some(key));
}

/// -W1 with core 1 on the first wire, the second wire without cable, its connection on core 3 by
/// its row only.
fn carried_by_a_row_only() -> Project {
    let mut prj = project();
    prj.pages[0].wires[1].cable.clear();
    prj.pages[0].wires[1].core.clear();
    sync(&mut prj);
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let free = crate::netlist::connections_of(&prj, &nl, &open, |_| true).into_iter().find(|c| c.core.is_empty()).unwrap().key;
    prj.cables[0].core_row_mut("3", || 99).unwrap().connection = Some(free);
    prj
}

/// Plan 2.29, PR 3b: a wire reads the cable and core of the row that carries its connection; the
/// net of a wire without cable is among the cored ones through the row.
#[test]
fn a_wire_reads_the_core_of_the_row_that_carries_its_connection() {
    let prj = carried_by_a_row_only();
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let cored = crate::netlist::cored(&prj, &nl, &open);
    assert_eq!(cored, crate::netlist::connections(&prj, &nl, &open));
    let cores = crate::netlist::wire_cores(&cored);
    let [first, second] = [0, 1].map(|i| (0, prj.pages[0].wires[i].id));
    assert_eq!(cores.get(&first), Some(&("-W1", "1")));
    assert_eq!(cores.get(&second), Some(&("-W1", "3")));
    assert_eq!(crate::netlist::wire_cores_on_page(&cored, 0), cores);
    assert!(crate::netlist::wire_cores_on_page(&cored, 1).is_empty());
    // Without the row the second wire is no cable's and its net not a cored one.
    let mut free = prj.clone();
    free.cables[0].core_rows.retain(|r| r.name != "3");
    let cored = crate::netlist::cored(&free, &nl, &open);
    assert_eq!(cored.len(), 1);
    assert_eq!(crate::netlist::wire_cores(&cored).get(&second), None);
}

/// Plan 2.29, PR 3b: the connections of a net without traced routes share its wires; where they
/// run on different cores a wire is left out and keeps its own fields.
#[test]
fn a_wire_of_connections_on_different_cores_is_left_out() {
    let mut prj = carried_by_a_row_only();
    coil(&mut prj, 220.0, "-K3");
    wire(&mut prj, p(140.0, 74.0), p(220.0, 74.0), "");
    prj.pages[0].wires[2].cable.clear();
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let cored = crate::netlist::cored(&prj, &nl, &open);
    let second = (0, prj.pages[0].wires[1].id);
    let held: Vec<_> = cored.iter().filter(|c| c.wires.contains(&second)).map(|c| (c.cable.as_str(), c.core.as_str(), c.route_traced)).collect();
    assert_eq!(held.len(), 2, "{held:?}");
    assert_eq!(crate::netlist::wire_cores(&cored).get(&second), None);
}

/// Plan 2.29, PR 3b: the net a pre-planned point is drawn by is among the cored ones, so the point
/// is no connection of its own there.
#[test]
fn a_drawn_pre_planned_point_is_no_cored_connection_of_its_own() {
    let mut prj = project();
    prj.pages[0].wires[1].cable.clear();
    prj.pages[0].wires[1].core.clear();
    let (a, b) = (prj.pages[0].symbols[0].id, prj.pages[0].symbols[1].id);
    let id = prj.new_id();
    prj.pages[0].conn_defs.push(ConnDef { id, from: Some(PinKey(a, 1)), to: Some(PinKey(b, 1)), ..Default::default() });
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let all = crate::netlist::connections(&prj, &nl, &open);
    let cored = crate::netlist::cored(&prj, &nl, &open);
    assert_eq!(cored.len(), 2);
    assert!(cored.iter().all(|c| all.contains(c)));
}

/// Plan 2.29, PR 3b-2: below the funnel a pair a row carries is a core of its own, with the colour
/// its core names (`potentials::core_props`), where its wires name no cable; a colour set on the
/// wire stays.
#[test]
fn a_pair_a_row_carries_takes_the_colour_its_core_names_without_wire_fields() {
    let mut prj = project();
    prj.cables[0].cores = "BN BU".into();
    for w in &mut prj.pages[0].wires {
        w.cable.clear();
        w.core.clear();
    }
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let keys: Vec<ConnectionKey> = crate::netlist::connections_of(&prj, &nl, &open, |_| true).iter().map(|c| c.key).collect();
    assert_eq!(keys.len(), 2);
    prj.cables[0].core_row_mut("BN", || 98).unwrap().connection = Some(keys[0]);
    let read = |prj: &Project| -> Vec<(String, String, String)> {
        let mut v: Vec<_> = crate::netlist::connections(prj, &nl, &open).into_iter().filter(|c| c.key == keys[0]).map(|c| (c.cable, c.core, c.color)).collect();
        v.sort();
        v
    };
    assert_eq!(read(&prj), [("-W1".to_string(), "BN".to_string(), "BN".to_string())]);
    // The wires' reading (the load migration's) has no core.
    assert!(crate::netlist::connections_of(&prj, &nl, &open, |_| true).iter().all(|c| c.cable.is_empty()));
    for w in &mut prj.pages[0].wires {
        w.color = "OG".into();
    }
    assert_eq!(read(&prj), [("-W1".to_string(), "BN".to_string(), "OG".to_string())]);
}

/// The row of a core a wire names for another connection (a wire reconnected) is out of date: the
/// pair it still carries reads neither the core nor its colour.
#[test]
fn a_row_out_of_date_gives_no_colour_below_the_funnel() {
    let mut prj = project();
    prj.cables[0].cores = "BN BU".into();
    let w = &mut prj.pages[0].wires;
    (w[0].cable, w[0].core) = Default::default();
    w[1].core = "BN".into();
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let plain = crate::netlist::connections_of(&prj, &nl, &open, |_| true).into_iter().find(|c| c.cable.is_empty()).unwrap();
    prj.cables[0].core_row_mut("BN", || 98).unwrap().connection = Some(plain.key);
    let read = crate::netlist::connections(&prj, &nl, &open).into_iter().find(|c| c.key == plain.key).unwrap();
    assert_eq!((read.cable, read.core, read.color), (String::new(), String::new(), plain.color));
}

/// The connections, the cable and core each wire shows and the colour each wire is drawn in.
type Shown = (Vec<crate::netlist::Connection>, Vec<(u64, String, String)>, Vec<(u64, String)>);

/// A connection beside that of a wire, on the net of the wire, has a core of another cable from its row alone: a step
/// that draws something else leaves that row.
#[test]
fn a_drawn_step_leaves_the_rows_no_wire_names() {

    let def = Project::default().symbol("lamp").unwrap().clone();
    let lamp = |id: u64, x: f32| crate::model::SymbolInst { id, sym: "lamp".into(), tag: format!("-P{id}"), pos: p(x, 10.0) - def.pins[0].pos, pins: vec!["1".into(), "2".into()], ..Default::default() };
    let wire = |id: u64, a: f32, b: f32, cable: &str, core: &str| Wire { id, a: p(a, 10.0), b: p(b, 10.0), cable: cable.into(), core: core.into(), ..Default::default() };
    let mut prj = Project { next_id: 1000, ..Default::default() };
    prj.pages[0].symbols = vec![lamp(1, 10.0), lamp(2, 50.0), lamp(3, 90.0), lamp(4, 150.0), lamp(5, 190.0)];
    prj.pages[0].wires = vec![wire(11, 10.0, 50.0, "-W1", "1"), wire(13, 150.0, 190.0, "-W3", "1")];
    prj.cables = serde_json::from_value(serde_json::json!([{"id": 21, "tag": "-W1", "cores": "1 2"}, {"id": 22, "tag": "-W2", "cores": "1 2"}, {"id": 23, "tag": "-W3", "cores": "1 2"}])).unwrap();
    follow(&mut prj, &Project::default(), None);
    prj.pages[0].wires.push(wire(12, 50.0, 90.0, "", ""));
    prj.cables[1].core_row_mut("2", || 900).unwrap().connection = Some(ConnectionKey::new((2, 0), (3, 0)));
    let rows = |prj: &Project| prj.cables.iter().flat_map(|c| c.core_rows.iter().map(|r| (c.id, r.name.clone(), r.connection))).filter(|r| r.2.is_some()).collect::<Vec<_>>();
    let start = rows(&prj);
    assert_eq!(start.len(), 3);
    let (first, mut was) = (prj.clone(), prj.clone());
    let shown = show_cores(&mut was);
    let mut next = was.clone();
    next.pages[0].wires.iter_mut().find(|w| w.id == 13).unwrap().core = "2".into();
    follow_drawn(&mut next, &was, &shown);
    assert_eq!(rows(&next)[..2], start[..2]);
    assert_eq!(cores_of(&next, "-W3")[0].2, "2");
    assert_eq!(next.pages[0].wires[0], first.pages[0].wires[0]);
}

/// What a project shows of its cores ([`Shown`]).
fn shown(prj: &Project) -> Shown {
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let connections = crate::netlist::connections(prj, &nl, &open);
    let cores = crate::netlist::wire_cores(&connections);
    let labels = prj.pages[0].wires.iter().map(|w| {
        let (cable, core) = crate::netlist::wire_core(&cores, 0, w);
        (w.id, cable.to_string(), core.to_string())
    });
    let labels = labels.collect();
    let mut colors: Vec<_> = crate::potentials::wire_colors(prj, &nl, &open, None).into_iter().collect();
    colors.sort();
    (connections, labels, colors)
}

/// Plan 2.29, PR 3b-2: a project read with the cores on its wires moves them onto the rows and
/// clears the wire fields, and shows the same connections, core labels and colours; saved, it
/// holds no core on a wire and saves again the same.
#[test]
fn a_loaded_project_moves_the_cores_of_its_wires_onto_the_rows() {
    let mut old = project();
    old.cables[0].cores = "BN BU GNYE".into();
    old.pages[0].wires[0].core = "BN".into();
    old.pages[0].wires[1].core = "BU".into();
    let mut prj = Project::from_json(&old.to_json()).unwrap();
    assert!(migrate(&mut prj));
    assert!(prj.pages[0].wires.iter().all(|w| w.core.is_empty() && w.cable == "-W1"));
    assert_eq!(shown(&prj), shown(&old));
    assert_eq!(shown(&prj).2.iter().map(|c| c.1.as_str()).collect::<Vec<_>>(), ["BN", "BU"]);
    let saved = prj.to_json();
    assert!(!saved.contains("\"core\":\"BN\""));
    let mut back = Project::from_json(&saved).unwrap();
    assert!(!migrate(&mut back));
    assert_eq!(back.to_json(), saved);
}

/// Parallel cores between the same two points share a key (plan 2.20, question 9): one row
/// carries it, so the wires keep their fields and read as before.
#[test]
fn parallel_cores_keep_their_wire_fields() {
    let mut old = project();
    old.pages[0].wires[1].a = p(60.0, 66.0);
    old.pages[0].wires[1].b = p(140.0, 66.0);
    old.pages[0].wires[1].bend = Some([p(0.0, -10.0), p(0.0, -10.0)]);
    let mut prj = old.clone();
    migrate(&mut prj);
    assert_eq!(shown(&prj), shown(&old));
}

/// Plan 2.29, PR 3b-2: with the core on its row, the row follows a wire reconnected to other
/// connection points, and is freed when the wire loses its cable.
#[test]
fn a_row_follows_its_wire_once_the_wire_field_is_cleared() {
    let mut prj = project();
    coil(&mut prj, 220.0, "-K3");
    migrate(&mut prj);
    assert!(prj.pages[0].wires.iter().all(|w| w.core.is_empty()));
    // The wire of core 1 now runs from -K2 to -K3.
    let before = prj.clone();
    (prj.pages[0].wires[0].a, prj.pages[0].wires[0].b) = (p(140.0, 66.0), p(220.0, 66.0));
    follow(&mut prj, &before, None);
    let (k2, k3) = (prj.pages[0].symbols[1].id, prj.pages[0].symbols[2].id);
    let key = prj.cables[0].core_row("1").and_then(|r| r.connection).unwrap();
    assert_eq!(key.ends().map(|e| e.0), [k2, k3]);
    let read = shown(&prj).0;
    assert!(read.iter().any(|c| c.key == key && c.core == "1"));
    // Without a cable the wire's connection is on no core.
    let before = prj.clone();
    prj.pages[0].wires[0].set_cable("");
    follow(&mut prj, &before, None);
    assert_eq!(prj.cables[0].core_row("1").and_then(|r| r.connection), None);
    assert!(shown(&prj).0.iter().all(|c| c.core != "1"));
}

/// Plan 2.29, PR 3b-2: a core given to a wire by an edit goes onto its row in the step, and a row
/// edit is not undone by the next edit.
#[test]
fn a_core_given_to_a_wire_goes_onto_its_row() {
    let mut prj = project();
    migrate(&mut prj);
    let before = prj.clone();
    prj.pages[0].wires[1].core = "3".into();
    follow(&mut prj, &before, None);
    assert!(prj.pages[0].wires[1].core.is_empty());
    assert!(prj.cables[0].core_row("3").and_then(|r| r.connection).is_some());
    assert_eq!(prj.cables[0].core_row("2").and_then(|r| r.connection), None);
    // The row moved back to core 2 by hand stays through an edit of the wires.
    let key = prj.cables[0].core_row("3").unwrap().connection;
    prj.cables[0].core_row_mut("3", || 0).unwrap().connection = None;
    prj.cables[0].core_row_mut("2", || 0).unwrap().connection = key;
    let before = prj.clone();
    prj.pages[0].wires[0].color = "RD".into();
    follow(&mut prj, &before, None);
    assert_eq!(prj.cables[0].core_row("2").unwrap().connection, key);
}

/// The core each wire of cable `tag` shows, by wire id.
fn showing(prj: &Project, tag: &str) -> Vec<(u64, String)> {
    let mut v: Vec<_> = cores_of(prj, tag).into_iter().map(|w| (w.1, w.2)).collect();
    v.sort();
    v
}

/// Plan 2.29, PR 3b-2: copied wires take the cores they show from the rows with them, and the step of
/// the paste puts them onto the rows of the pasted cable; a saved macro holds them too.
#[test]
fn copied_wires_take_their_cores_from_the_rows_with_them() {
    let mut prj = project();
    migrate(&mut prj);
    let all: BTreeSet<u64> = crate::ops::all_ids(&prj.pages[0]).into_iter().collect();
    let clip = crate::ops::copy_with_data(&prj, 0, &all);
    let mut cores: Vec<&str> = clip.wires.iter().map(|w| w.core.as_str()).collect();
    cores.sort_unstable();
    assert_eq!(cores, ["1", "2"]);
    let m = crate::macros::capture(&prj, 0, None, "m").unwrap();
    assert!(m.clip.wires.iter().all(|w| !w.core.is_empty()));
    let before = prj.clone();
    crate::ops::paste(&mut prj, 0, &clip, p(0.0, 100.0));
    follow(&mut prj, &before, None);
    let tag = prj.cables.iter().map(|c| c.tag.clone()).find(|t| t != "-W1").unwrap();
    let pasted: Vec<String> = showing(&prj, &tag).into_iter().map(|w| w.1).collect();
    assert_eq!(pasted, ["1", "2"]);
    assert!(prj.pages[0].wires.iter().all(|w| w.core.is_empty()));
    assert_eq!(showing(&prj, "-W1"), showing(&before, "-W1"));
}

/// Plan 2.29, PR 3b-2: a wire switched off with its option, or with its page, keeps the core of its row
/// in its field and is on the row again when switched back on.
#[test]
fn a_switched_off_wire_keeps_its_core() {
    for whole_page in [false, true] {
        let mut prj = project();
        let id = prj.new_id();
        prj.pages.insert(0, Page::new(id, "0", "", crate::model::PageKind::Schematic));
        migrate(&mut prj);
        let was = showing(&prj, "-W1");
        let member = if whole_page { prj.pages[1].id } else { prj.pages[1].wires[0].id };
        openecraft_model::options::define(&mut prj, "alt", "", "").unwrap();
        openecraft_model::options::assign(&mut prj, "alt", &[member]).unwrap();
        for active in [false, true] {
            let before = prj.clone();
            openecraft_model::options::set_active(&mut prj, "alt", active).unwrap();
            follow(&mut prj, &before, None);
        }
        assert_eq!(showing(&prj, "-W1"), was, "whole page: {whole_page}");
        assert!(prj.pages[1].wires.iter().all(|w| w.core.is_empty()));
    }
}

/// Plan 2.29, PR 3b-2: correcting a core given twice frees the row the wire named, not the row of the
/// other wire that carries that core.
#[test]
fn correcting_a_core_given_twice_keeps_the_other_wire_on_its_row() {
    let mut prj = project();
    migrate(&mut prj);
    let (w1, w2) = (prj.pages[0].wires[0].id, prj.pages[0].wires[1].id);
    let before = prj.clone();
    assign(&mut prj, &[(0, w2, "1".into())]);
    follow(&mut prj, &before, None);
    // Core 1 is W1's: W2 keeps its field.
    assert_eq!(prj.pages[0].wires[1].core, "1");
    let k1 = prj.cables[0].core_row("1").and_then(|r| r.connection);
    let before = prj.clone();
    assign(&mut prj, &[(0, w2, "2".into())]);
    follow(&mut prj, &before, None);
    assert_eq!(prj.cables[0].core_row("1").and_then(|r| r.connection), k1);
    assert_eq!(showing(&prj, "-W1"), [(w1, "1".to_string()), (w2, "2".to_string())]);
    assert!(prj.pages[0].wires.iter().all(|w| w.core.is_empty()));
}

/// Plan 2.29, PR 3b-2: another core list moves a row its renaming left under a designation that is gone
/// onto the free core, so its wire shows that core.
#[test]
fn another_core_list_moves_a_row_left_under_a_gone_designation() {
    let mut prj = project();
    migrate(&mut prj);
    let (w1, w2) = (prj.pages[0].wires[0].id, prj.pages[0].wires[1].id);
    let old = prj.cables[0].core_list();
    prj.cables[0].cores = "2 3 4".into();
    assert_eq!(crate::ops::remap_cable_cores(&mut prj, "-W1", &old), 1);
    assert_eq!(showing(&prj, "-W1"), [(w1, "3".to_string()), (w2, "2".to_string())]);
}

/// Plan 2.29, PR 3b-2: taking the cable off one of two wires of a connection keeps the row, which the
/// other wire still shows.
#[test]
fn leaving_the_cable_on_one_wire_of_a_connection_keeps_its_core() {
    let mut prj = project();
    let first = prj.pages[0].wires[0].clone();
    prj.pages[0].wires[0].b = p(100.0, 66.0);
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a: p(100.0, 66.0), b: first.b, ..first });
    migrate(&mut prj);
    let k1 = prj.cables[0].core_row("1").and_then(|r| r.connection);
    assert!(k1.is_some());
    let before = prj.clone();
    let gone = prj.pages[0].wires[0].id;
    prj.pages[0].wires[0].set_cable("");
    assign(&mut prj, &[(0, gone, String::new())]);
    follow(&mut prj, &before, None);
    assert_eq!(prj.cables[0].core_row("1").and_then(|r| r.connection), k1);
    assert!(showing(&prj, "-W1").contains(&(id, "1".to_string())));
}

/// Plan 2.29, PR 3b-2: an edit of a page gives the same rows whether the page alone tells that its connections stay
/// or the netlists of the project are compared.
#[test]
fn an_edit_of_a_page_gives_the_rows_the_netlists_give() {
    let edits: [fn(&mut Page); 5] = [
        |page| page.symbols[0].pos.y = 90.0,
        |page| {
            page.symbols[1].pos.x = 150.0;
            page.wires[0].b.x = 150.0;
            page.wires[1].b.x = 150.0;
        },
        |page| page.wires[0].b = p(140.0, 74.0),
        |page| drop(page.wires.remove(0)),
        |page| page.wires[1].set_cable(""),
    ];
    let mut prj = project();
    migrate(&mut prj);
    let page = prj.pages[0].id;
    for (i, edit) in edits.into_iter().enumerate() {
        let mut quick = prj.clone();
        edit(&mut quick.pages[0]);
        let mut whole = quick.clone();
        follow(&mut quick, &prj, Some(&[page]));
        follow(&mut whole, &prj, None);
        assert_eq!(quick.cables, whole.cables, "edit {i}");
        assert!(quick.pages == whole.pages, "edit {i}");
    }
}

/// F09.10: the cores of a cable beside those of its part; without data of the part there is no answer, not a good one.
#[test]
fn the_cores_are_compared_with_those_of_the_part() {
    let mut prj = Project::new_default();
    for (number, data) in [("OTHER", "Cores: BN BK GY GNYE"), ("BARE", "Cross-section: 1.5 mm²"), ("SAME", "Cores: VT BK GY BK BN")] {
        prj.parts.push(crate::parts::Part { number: number.into(), group: "Cables".into(), tech_data: data.into(), ..Default::default() });
    }
    let of = |part: &str| against_part(&prj, &Cable { cores: "BN BK GY VT BK".into(), part: part.into(), ..Default::default() });
    let found = of("OTHER").unwrap();
    assert_eq!(found.in_part, [true, true, true, false, false], "the second BK is one too many");
    assert_eq!(found.missing, ["GNYE"]);
    let found = of("SAME").unwrap();
    assert!(found.in_part.iter().all(|x| *x) && found.missing.is_empty(), "in any order");
    for part in ["", "BARE", "UNKNOWN"] {
        assert_eq!(of(part), None, "{part}");
    }
}
