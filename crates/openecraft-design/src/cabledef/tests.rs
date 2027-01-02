use super::*;
use crate::geom::p;

fn project() -> Project {
    let mut prj = Project::default();
    for (i, x) in [20.0, 28.0, 36.0].into_iter().enumerate() {
        prj.pages[0].wires.push(Wire { id: 10 + i as u64, a: p(x, 20.0), b: p(x, 80.0), ..Default::default() });
    }
    prj.fix_next_id();
    prj
}

fn five_wires() -> Project {
    let mut prj = project();
    for (id, x) in [(13, 44.), (14, 52.)] {
        prj.pages[0].wires.push(Wire { id, a: p(x, 20.), b: p(x, 80.), ..Default::default() });
    }
    prj.cables.push(Cable { id: 90, tag: "-W1".into(), cores: "BN BK GY GNYE".into(), cross_section: "1.5".into(), ..Default::default() });
    prj.fix_next_id();
    prj
}

#[test]
fn a_rejected_new_cable_keeps_a_correctable_definition_without_inventing_a_cable() {
    for target in ["", "-Unknown"] {
        let mut prj = project();
        prj.pages[0].wires[0].cable = "-Other".into();
        prj.pages[0].wires[0].core = "BN".into();
        let before = prj.clone();
        let id = add(&mut prj, 0, p(16., 50.), p(40., 50.), target);
        assert_eq!(prj.cables, before.cables);
        assert_eq!(prj.pages[0].wires, before.pages[0].wires);
        assert_eq!(prj.pages[0].cable_defs[0].cable, target);
        assert_eq!(problems(&prj)[0].target, Some((0, id)));
        assert_eq!(Project::from_json(&prj.to_json()).unwrap(), prj);
        // The user can select a real cable and explicitly clear the conflict.
        prj.cables.push(Cable { id: 90, tag: "-W1".into(), cores: "1 2 3".into(), ..Default::default() });
        prj.pages[0].cable_defs[0].cable = "-W1".into();
        prj.pages[0].wires[0].cable.clear();
        prj.pages[0].wires[0].core.clear();
        assert_eq!(apply(&mut prj, 0, id), 3);
        assert!(problems(&prj).is_empty());
    }
}

#[test]
fn an_imported_core_without_a_cable_is_a_conflict_and_is_never_overwritten() {
    let mut prj = project();
    prj.pages[0].wires[0].core = "Imported".into();
    let wires = prj.pages[0].wires.clone();
    let preview = plan(&prj, 0, p(16., 50.), p(40., 50.), "");
    assert_eq!(preview.conflicts, [10]);
    assert!(!preview.can_apply());
    let id = add(&mut prj, 0, p(16., 50.), p(40., 50.), "");
    assert_eq!(apply(&mut prj, 0, id), 0);
    assert!(prj.cables.is_empty());
    assert_eq!(prj.pages[0].wires, wires);
}

#[test]
fn an_imported_unknown_cable_reference_does_not_create_an_unrelated_unused_cable() {
    let mut prj = project();
    prj.pages[0].wires[0].cable = "-Unknown".into();
    let wires = prj.pages[0].wires.clone();
    let preview = plan(&prj, 0, p(16., 50.), p(40., 50.), "-Unknown");
    assert_eq!(preview.conflicts, [10]);
    let id = add(&mut prj, 0, p(16., 50.), p(40., 50.), "-Unknown");
    assert!(prj.cables.is_empty());
    assert_eq!(prj.pages[0].wires, wires);
    assert_eq!(prj.pages[0].cable_defs[0].id, id);
    assert_eq!(prj.pages[0].cable_defs[0].cable, "-Unknown");
}

#[test]
fn indexed_previews_follow_other_pages_edits_and_undo() {
    let mut prj = five_wires();
    let mut other = Page::new(100, "2", "", PageKind::Schematic);
    other.wires.push(Wire { id: 101, cable: "-W1".into(), core: "BN".into(), ..Default::default() });
    prj.pages.push(other);
    let mut history = openecraft_model::history::History::new(&prj);
    let check = |prj: &Project| {
        let uses: Vec<_> = prj.pages.iter().enumerate().flat_map(|(pi, pg)| pg.wires.iter().filter(|w| w.cable == "-W1").map(move |w| (pi, w.id, w.core.clone()))).collect();
        for b in [p(32., 50.), p(56., 50.)] {
            assert_eq!(plan_with_uses(prj, 0, p(16., 50.), b, "-W1", &uses), plan(prj, 0, p(16., 50.), b, "-W1"));
        }
        plan_with_uses(prj, 0, p(16., 50.), p(32., 50.), "-W1", &uses).free_cores
    };
    assert!(!check(&prj).contains(&"BN".into()));
    prj.pages[1].wires[0].core = "BK".into();
    commit(&mut history, &prj);
    assert!(!check(&prj).contains(&"BK".into()));
    history.undo(&mut prj);
    assert!(!check(&prj).contains(&"BN".into()));
    history.redo(&mut prj);
    assert!(!check(&prj).contains(&"BK".into()));
}

#[test]
fn five_crossings_need_five_cores_and_never_partially_assign_in_either_direction() {
    for (a, b) in [(p(16., 50.), p(56., 50.)), (p(56., 50.), p(16., 50.))] {
        let mut prj = five_wires();
        let before = prj.clone();
        let preview = plan(&prj, 0, a, b, "-W1");
        assert_eq!(prj, before, "preview is read-only");
        assert_eq!((preview.crossed.len(), preview.free_cores.len(), preview.missing.len(), preview.unassigned()), (5, 4, 1, 5));
        assert!(!preview.can_apply());
        let id = add(&mut prj, 0, a, b, "-W1");
        assert_eq!(prj.pages[0].wires, before.pages[0].wires);
        assert_eq!(prj.cables, before.cables, "never invent a larger physical cable");
        assert_eq!(apply(&mut prj, 0, id), 0);
        assert_eq!(texts(&prj), ["-W1", "4x1.5"]);
        assert_eq!(problems(&prj).len(), 1);
        assert_eq!(problems(&prj)[0].target, Some((0, id)));
        prj.cables[0].cores = "BN BK GY BU GNYE".into();
        assert_eq!(apply(&mut prj, 0, id), 5);
        let actual: Vec<&str> = preview.crossed.iter().map(|id| prj.pages[0].wires.iter().find(|w| w.id == *id).unwrap().core.as_str()).collect();
        assert_eq!(actual, ["BN", "BK", "GY", "BU", "GNYE"]);
        assert!(problems(&prj).is_empty());
        let assigned = prj.clone();
        assert_eq!(apply(&mut prj, 0, id), 5);
        assert_eq!(prj, assigned, "reapplying keeps existing core order and positions");
        assert_eq!(Project::from_json(&prj.to_json()).unwrap(), prj);
    }
}

#[test]
fn other_pages_and_other_cables_keep_their_assignments_and_label_positions() {
    let mut prj = five_wires();
    prj.cables[0].cores = "BN BK GY BU GNYE".into();
    prj.pages[0].wires[0].cable = "-W1".into();
    prj.pages[0].wires[0].core = "BN".into();
    prj.pages[0].wires[0].core_offset = Some(p(3., 4.));
    prj.pages[0].wires[1].cable = "-Other".into();
    prj.pages[0].wires[1].core = "1".into();
    let mut other = Page::new(100, "2", "", PageKind::Schematic);
    other.wires.push(Wire { id: 101, a: p(20., 20.), b: p(20., 80.), cable: "-W1".into(), core: "BK".into(), ..Default::default() });
    prj.pages.push(other);
    let before = prj.clone();
    let id = add(&mut prj, 0, p(16., 50.), p(56., 50.), "-W1");
    assert_eq!(apply(&mut prj, 0, id), 1);
    assert_eq!(prj.pages[0].wires, before.pages[0].wires);
    assert_eq!(prj.pages[1], before.pages[1]);
    let preview = plan(&prj, 0, p(16., 50.), p(56., 50.), "-W1");
    assert_eq!(preview.conflicts, [11]);
    assert_eq!(preview.free_cores, ["GY", "BU", "GNYE"]);
    // An explicit correction resolves both the conflict and the shortage.
    prj.pages[0].wires[1].cable.clear(); prj.pages[0].wires[1].core.clear();
    prj.cables[0].cores.push_str(" RD");
    assert_eq!(apply(&mut prj, 0, id), 5);
    assert_eq!(prj.pages[0].wires[0], before.pages[0].wires[0]);
    assert_eq!(prj.pages[1], before.pages[1]);
    assert!(prj.pages[0].wires.iter().all(|w| w.core != "BK"));
}

#[test]
fn duplicate_core_names_do_not_create_extra_free_cores() {
    let mut prj = five_wires();
    prj.cables[0].cores = "BN BN BK GY GNYE".into();
    let preview = plan(&prj, 0, p(16., 50.), p(56., 50.), "-W1");
    assert_eq!(preview.free_cores.len(), 4);
    assert_eq!(preview.missing.len(), 1);
    add(&mut prj, 0, p(16., 50.), p(56., 50.), "-W1");
    assert!(prj.pages[0].wires.iter().all(|w| w.cable.is_empty()));
}

#[test]
fn fresh_cable_and_corrected_assignment_survive_undo_and_redo() {
    let mut prj = five_wires();
    let before = prj.clone();
    let mut history = openecraft_model::history::History::new(&prj);
    let id = add(&mut prj, 0, p(56., 50.), p(16., 50.), "");
    let tag = prj.pages[0].cable_defs.iter().find(|d| d.id == id).unwrap().cable.clone();
    assert_eq!(prj.cable(&tag).unwrap().cores, "1 2 3 4 5");
    assert!(prj.pages[0].wires.iter().all(|w| w.cable == tag));
    let after = prj.clone();
    commit(&mut history, &prj); history.undo(&mut prj); assert_eq!(prj, before);
    history.redo(&mut prj); assert_eq!(prj, after);
}

#[test]
fn crossed_wires_in_order() {
    let prj = project();
    assert_eq!(crossed_wires(&prj.pages[0], p(40.0, 50.0), p(16.0, 50.0)), vec![12, 11, 10]);
    assert!(crossed_wires(&prj.pages[0], p(40.0, 90.0), p(16.0, 90.0)).is_empty());
}

#[test]
fn new_cable_gets_numbered_cores() {
    let mut prj = project();
    let id = add(&mut prj, 0, p(16.0, 50.0), p(32.0, 50.0), "");
    assert_eq!(prj.cables.len(), 1);
    assert_eq!(prj.cables[0].cores, "1 2");
    let tag = prj.cables[0].tag.clone();
    assert_eq!(prj.pages[0].cable_defs[0].id, id);
    let cores: Vec<(&str, &str)> = prj.pages[0].wires.iter().map(|w| (w.cable.as_str(), w.core.as_str())).collect();
    assert_eq!(cores, vec![(tag.as_str(), "1"), (tag.as_str(), "2"), ("", "")]);
    assert!(problems(&prj).is_empty());
}

#[test]
fn existing_cable_keeps_used_cores() {
    let mut prj = project();
    prj.cables.push(Cable { id: 90, tag: "-W5".into(), cores: "BN BK GY".into(), ..Default::default() });
    prj.pages[0].wires[1].cable = "-W5".into();
    prj.pages[0].wires[1].core = "BN".into();
    add(&mut prj, 0, p(16.0, 50.0), p(40.0, 50.0), "-W5");
    let cores: Vec<&str> = prj.pages[0].wires.iter().map(|w| w.core.as_str()).collect();
    assert_eq!(cores, vec!["BK", "BN", "GY"]);
}

#[test]
fn problems_unknown_cable_and_nothing_crossed() {
    let mut prj = project();
    prj.pages[0].cable_defs.push(CableDef { id: 1, a: p(0.0, 0.0), b: p(4.0, 0.0), cable: "-W9".into(), shield: false, ..Default::default() });
    prj.cables.push(Cable { id: 90, tag: "-W5".into(), ..Default::default() });
    prj.pages[0].cable_defs.push(CableDef { id: 2, a: p(0.0, 0.0), b: p(4.0, 0.0), cable: "-W5".into(), shield: false, ..Default::default() });
    let issues = problems(&prj);
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0].severity, Severity::Error);
}

#[test]
fn numbered_core_list() {
    assert_eq!(numbered_cores(3, true), "1 2 3 GNYE");
    assert_eq!(numbered_cores(2, false), "1 2");
}

#[test]
fn cores_sit_where_the_cable_definition_line_crosses() {
    let mut prj = project();
    add(&mut prj, 0, p(16.0, 50.0), p(40.0, 35.0), "");
    let page = &prj.pages[0];
    for w in &page.wires {
        let t = core_position(page, w, &w.cable);
        let y = w.a.y + (w.b.y - w.a.y) * t;
        let on_line = 50.0 + (w.a.x - 16.0) * (35.0 - 50.0) / 24.0;
        assert!((y - on_line).abs() < 1e-3, "{} {y} {on_line}", w.id);
    }
    let other = Wire { id: 99, a: p(60.0, 20.0), b: p(60.0, 80.0), cable: page.wires[0].cable.clone(), ..Default::default() };
    assert_eq!(core_position(page, &other, &other.cable), 0.3, "not crossed: at 30 %");
}

#[test]
fn definition_line_crosses_drawn_bend() {
    let mut prj = Project::default();
    let w = Wire {id: 1, a: p(0.,0.), b: p(40.,0.), bend: Some([p(0.,16.),p(0.,16.)]), ..Default::default()};
    prj.pages[0].wires.push(w);
    let pg = &prj.pages[0];
    assert!(crossed_wires(pg,p(20.,-1.),p(20.,1.)).is_empty());
    assert_eq!(crossed_wires(pg,p(20.,11.),p(20.,13.)), [1]);
}

/// Makes what `prj` changed since the committed project one step of `h`, as the typed ops of the change.
fn commit(h: &mut openecraft_model::history::History, prj: &Project) -> bool {
    let ops = openecraft_model::engine::diff(h.committed(), prj).into_iter().map(openecraft_model::engine::Op::Typed).collect();
    h.track_ops(prj, ops, "")
}

/// The texts at the first cable definition line.
fn texts(prj: &Project) -> Vec<String> {
    label(prj, &prj.pages[0], &prj.pages[0].cable_defs[0]).into_iter().map(|l| l.text).collect()
}

#[test]
fn the_line_shows_the_properties_chosen_for_it_in_their_order() {
    use crate::properties::{self, Object};
    let mut prj = five_wires();
    let id = add(&mut prj, 0, p(16., 50.), p(40., 50.), "-W1");
    prj.cables[0].cable_type = "NYM-J".into();
    assert_eq!(texts(&prj), ["-W1", "NYM-J", "4x1.5"]);
    let mut part = crate::parts::Part { number: "LAPP.1".into(), manufacturer: "Lapp".into(), ..Default::default() };
    part.description = "Control cable".into();
    prj.parts.push(part);
    prj.cables[0].part = "LAPP.1".into();
    properties::set(&mut prj, &Object::Cable("-W1".into()), "cable.function_text", "Supply\nPump").unwrap();
    let def = prj.pages[0].cable_defs.iter_mut().find(|d| d.id == id).unwrap();
    def.show(["part.manufacturer", "cable.tag", "cable.function_text", "part.number", "cable.description"].map(String::from).to_vec());
    // A text of two lines takes two, a property without a value none.
    assert_eq!(texts(&prj), ["Lapp", "-W1", "Supply", "Pump", "LAPP.1"]);
    let lines = label(&prj, &prj.pages[0], &prj.pages[0].cable_defs[0]);
    assert_eq!(lines.iter().map(|l| l.tag).collect::<Vec<_>>(), [false, true, false, false, false], "only the tag is written larger");
    prj.pages[0].cable_defs[0].show(Vec::new());
    assert!(texts(&prj).is_empty());
    assert_eq!(Project::from_json(&prj.to_json()).unwrap(), prj, "an empty choice is kept");
    prj.pages[0].cable_defs[0].show(CABLE_DEF_SHOWN.map(String::from).to_vec());
    assert_eq!(prj.pages[0].cable_defs[0].shown, None, "the usual ones are no choice");
}

#[test]
fn a_moved_text_turns_with_its_line_and_stays_when_the_line_is_moved() {
    let mut def = CableDef { a: p(10., 20.), b: p(40., 20.), text_offset: p(6., -4.), shield: true, shield_offset: p(2., 8.), ..Default::default() };
    def.map(|q| q + p(3.3, 7.7));
    assert_eq!(def.text_offset, p(6., -4.));
    def.map(|q| p(-q.y, q.x));
    assert!(def.text_offset.dist(p(4., 6.)) < 0.001 && def.shield_offset.dist(p(-8., 2.)) < 0.001, "{def:?}");
}

/// F09.10: the notations of a cable give its cores and cross-section.
#[test]
fn a_notation_gives_cores_and_cross_section() {
    let of = |t: &str| core_notation(t).unwrap().unwrap_or_else(|| panic!("{t}"));
    for (text, cores, size) in [
        ("4x1.5", "1 2 3 4", "1.5 mm²"),
        ("4G1.5", "1 2 3 GNYE", "1.5 mm²"),
        ("5g2,5 mm2", "1 2 3 4 GNYE", "2.5 mm²"),
        (" 3 x 10 mm² ", "1 2 3", "10 mm²"),
        ("2×2×0.5", "1 2 3 4", "0.5 mm²"),
        ("3x14 AWG", "1 2 3", "14 AWG"),
        ("4G", "1 2 3 GNYE", ""),
        ("2x", "1 2", ""),
        ("4G 1.5 mm²", "1 2 3 GNYE", "1.5 mm²"),
        ("4 G 2,5", "1 2 3 GNYE", "2.5 mm²"),
        ("5G 16", "1 2 3 4 GNYE", "16 mm²"),
        ("4 g 14 AWG", "1 2 3 GNYE", "14 AWG"),
    ] {
        assert_eq!(of(text), (cores.to_string(), size.to_string()), "{text}");
    }
    for list in ["", "BN BK GY GNYE", "1 2 3", "1", "1.1 1.2", "1X 2X 3X", "1x1 1x2", "1GNYE", "4PE", "GNYE", "1G 2G 3G", "1 G 2", "1G 2 3", "G 1.5"] {
        assert_eq!(core_notation(list), Ok(None), "{list}");
    }
    for wrong in ["0x1.5", "99999999999999999999x1", "1001x1", "4x0", "4G1.5.2", "4x1.5kg", "3x120+70", "2x2x", "0G1.5"] {
        let why = core_notation(wrong).unwrap_err();
        assert!(why.starts_with(wrong), "{why}");
    }
}

/// The connections stay on the cores at their place, and a notation refused changes nothing.
#[test]
fn cores_entered_as_a_notation_keep_the_wires() {
    let mut prj = five_wires();
    prj.pages[0].wires[1].set_cable("-W1");
    prj.pages[0].wires[1].core = "BK".into();
    assert_eq!(set_cores(&mut prj, 0, "4G2.5"), Ok(Vec::new()));
    assert_eq!((prj.cables[0].cores.as_str(), prj.cables[0].cross_section.as_str(), prj.pages[0].wires[1].core.as_str()), ("1 2 3 GNYE", "2.5 mm²", "2"));
    let before = prj.clone();
    set_cores(&mut prj, 0, "0x4").unwrap_err();
    assert!(prj == before);
    // Without a cross-section the one it has stays.
    set_cores(&mut prj, 0, "3G").unwrap();
    assert_eq!((prj.cables[0].cores.as_str(), prj.cables[0].cross_section.as_str()), ("1 2 GNYE", "2.5 mm²"));
}

/// `2x2x0.5` says which cores are twisted with each other (roadmap F06.6).
#[test]
fn the_notation_of_the_cores_gives_their_pairs() {
    let mut c = Cable::default();
    let mut pairs = |text: &str| {
        enter_cores(&mut c, text).unwrap();
        c.core_pairs.clone()
    };
    assert_eq!(pairs("2x2x0.5"), "1 1 2 2");
    assert_eq!(pairs("WH BN GN YE"), "1 1 2 2", "renamed cores stay twisted");
    assert_eq!(pairs("WH BN GN"), "", "other cores");
    assert_eq!([pairs("2 x 4 x 0,75"), pairs("3x1x1.5"), pairs("2x2x14 AWG"), pairs("4G1.5"), pairs("4x1.5")], ["1 1 1 1 2 2 2 2", "", "1 1 2 2", "", ""]);
}

/// Cores added or left out, as the cables generated from the connections do, leave the others in their pairs.
#[test]
fn added_and_removed_cores_keep_the_pairs_of_the_others() {
    let mut c = Cable { cores: "1 2 3 4 GNYE".into(), core_pairs: "1 1 2 2".into(), ..Default::default() };
    let mut of = |names: &[&str]| {
        c.order_cores(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
        (c.cores.clone(), c.core_pairs.clone())
    };
    assert_eq!(of(&["1", "2", "3", "4", "5", "GNYE"]), ("1 2 3 4 5 GNYE".into(), "1 1 2 2".into()));
    assert_eq!(of(&["1", "3", "4", "GNYE"]), ("1 3 4 GNYE".into(), "1 2 2".into()));
}
