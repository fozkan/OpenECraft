use super::*;
use crate::builtin::testing::*;
use openecraft_core::model::{Cable,SymbolInst};

#[test]
fn a_second_terminal_part_no_terminal_uses_is_named() {
    let mut s = demo_session();
    let prj = s.project_mut().unwrap();
    for i in 0..3 {
        let id = prj.new_id();
        prj.pages[1].symbols.push(openecraft_core::model::SymbolInst { id, sym: "term".into(), tag: "-X77".into(), label: (i + 1).to_string(), pos: openecraft_core::geom::p(300.0 + 10.0 * i as f32, 250.0), ..Default::default() });
    }
    let first = run(&mut s, "add_device_part", json!({ "tag": "-X77", "part": "GEN.TB-2.5" })).unwrap();
    assert!(first["unused_parts"].is_null(), "{first}");
    let second = run(&mut s, "add_device_part", json!({ "tag": "-X77", "part": "GEN.TB-35" })).unwrap();
    assert_eq!(second["unused_parts"], json!(["GEN.TB-35"]));
    // Counted for the whole strip, it is in the bill of materials.
    let index = second["index"].clone();
    run(&mut s, "set_device_part_quantity", json!({ "tag": "-X77", "index": index, "count": 1, "total": true })).unwrap();
    assert!(openecraft_core::strips::unused_terminal_parts(s.project().unwrap(), "-X77").is_empty());
}

#[test]
fn renaming_a_selected_cable_marker_does_not_rename_a_device_sharing_its_tag() {
    let mut s=new_session();let prj=s.project_mut().unwrap();
    prj.cables.push(Cable {id:10,tag:"-W1".into(),..Default::default()});
    prj.devices.entry("-W1".into()).or_default();
    prj.pages[0].symbols.push(SymbolInst {id:11,sym:"coil".into(),tag:"-W1".into(),values:[("function.cable".into(),"-W1".into())].into(),..Default::default()});
    prj.pages[0].symbols.push(SymbolInst {id:12,sym:"coil".into(),tag:"-W1".into(),..Default::default()});
    let renamed=run(&mut s,"rename_symbol_device",json!({"id":11,"new_tag":"-W2"})).unwrap();
    assert_eq!(renamed["changed"],true);let prj=s.project().unwrap();
    assert_eq!(prj.cables[0].tag,"-W2");assert_eq!(prj.pages[0].symbols[0].tag,"-W2");
    assert_eq!(prj.pages[0].symbols[1].tag,"-W1");assert!(prj.devices.contains_key("-W1"));
    let before=prj.to_json();assert!(run(&mut s,"rename_symbol_device",json!({"id":11,"new_tag":"bad tag"})).is_err());
    assert_eq!(s.project().unwrap().to_json(),before);
    run(&mut s,"rename_device",json!({"tag":"-W2","new_tag":"-W3"})).unwrap();
    assert_eq!(s.project().unwrap().cables[0].tag,"-W3");
}

#[test]
fn physical_devices_without_a_schematic_or_extras_remain_listed() {
    let mut s=demo_session();let prj=s.project_mut().unwrap();
    prj.devices.entry("-PhysicalOnly".into()).or_default().parts.push(parts::PartRef {number:"PRIMARY".into(),count:1,total:false, ..Default::default()});
    prj.layout.enclosures[0].items.push(openecraft_core::panel::PanelItem {id:999,tag:"-PhysicalOnly".into(),..Default::default()});
    let devices=run(&mut s,"list_devices",json!({})).unwrap();
    assert_eq!(devices.as_array().unwrap().iter().filter(|d|d["tag"]=="-PhysicalOnly").count(),1);
}

#[test]
fn material_owners_follow_rename_and_suppressed_unplaced_devices_remain_accessible() {
    let mut s=demo_session();
    let prj=s.project_mut().unwrap();
    let child=prj.devices.entry("-Owned".into()).or_default();
    child.values.insert("device.material_owner".into(),"-X1".into());
    child.values.insert("device.exclude_from_bom".into(),"true".into());
    prj.layout.enclosures[0].owner_device="-X1".into();prj.layout.enclosures[0].items[0].owner_device="-X1".into();
    run(&mut s,"rename_device",json!({"tag":"-X1","new_tag":"-X9"})).unwrap();
    let devices=run(&mut s,"list_devices",json!({})).unwrap();
    let child=devices.as_array().unwrap().iter().find(|d|d["tag"]=="-Owned").unwrap();
    assert_eq!(child["owner_device"],"-X9");assert_eq!(child["bom_excluded"],true);
    assert_eq!(s.project().unwrap().layout.enclosures[0].owner_device,"-X9");
    assert_eq!(s.project().unwrap().layout.enclosures[0].items[0].owner_device,"-X9");
    run(&mut s,"set_properties",json!({"object":"device:-Owned","values":{"device.material_owner":"-K1","device.exclude_from_bom":false}})).unwrap();
    let prj=s.project().unwrap();let reopened=Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(reopened.device_own("-Owned", "device.material_owner").unwrap_or_default(),"-K1");
    assert_eq!(reopened.device_own("-Owned", "device.exclude_from_bom").unwrap_or_default(),"false");
}

#[test]
fn material_only_devices_and_body_bindings_survive_renaming_and_reserve_their_tags() {
    let mut s=demo_session();let number=s.project().unwrap().devices["-X1"].parts[0].number.clone();
    run(&mut s,"add_device_part",json!({"tag":"-U1","part":number,"count":3,"total":true})).unwrap();
    s.project_mut().unwrap().layout.enclosures.push(openecraft_core::panel::Enclosure {name:"Body".into(),device_tag:"-U1".into(),..Default::default()});
    run(&mut s,"rename_device",json!({"tag":"-U1","new_tag":"-U2"})).unwrap();
    assert_eq!(s.project().unwrap().layout.enclosures.last().unwrap().device_tag,"-U2");
    assert!(s.project().unwrap().devices["-U2"].parts[0].total);
    assert!(run(&mut s,"rename_device",json!({"tag":"-K1","new_tag":"-U2"})).is_err());
    assert_eq!(s.project().unwrap().next_tag("","U"),"-U3");
}

#[test]
fn literal_part_assignments_are_editable_and_keep_distinct_primary_and_extra_counts() {
    let mut s=demo_session();
    let number=s.project().unwrap().devices["-X1"].parts[0].number.clone();
    let added=run(&mut s,"add_device_part",json!({"tag":"-X1","part":number,"count":2,"total":true})).unwrap();
    let index=added["index"].as_u64().unwrap();assert_eq!(added["part"]["total"],true);
    assert!(index>1);assert!(!s.project().unwrap().devices["-X1"].parts[0].total);
    run(&mut s,"set_device_part_quantity",json!({"tag":"-X1","index":index,"count":0})).unwrap();
    assert_eq!(s.project().unwrap().devices["-X1"].parts[index as usize-1].quantity(),0);
    assert!(run(&mut s,"set_device_part_quantity",json!({"tag":"-X1","index":index,"total":false})).is_err());
    assert!(s.project().unwrap().devices["-X1"].parts[index as usize-1].total);
    let changed=run(&mut s,"set_device_part_quantity",json!({"tag":"-X1","index":index,"count":4,"total":false})).unwrap();
    assert_eq!(changed["part"]["count"],4);assert!(!s.project().unwrap().devices["-X1"].parts[index as usize-1].total);
    let added=run(&mut s,"add_device_part",json!({"tag":"-PhysicalOnly","part":number,"count":3,"total":true})).unwrap();
    assert_eq!(added["index"],1);
    let devices=run(&mut s,"list_devices",json!({})).unwrap();
    assert!(devices.as_array().unwrap().iter().any(|d|d["tag"]=="-PhysicalOnly" && d["parts"][0]["count"]==3));
}

#[test]
fn part_references_have_ids_and_roles_and_are_replaced_and_removed_by_id() {
    // Roadmap 2.22 PR 2: a part reference is a row of its device with an id of its own.
    let mut prj = Project::default();
    prj.parts.push(parts::Part { number: "T.K1".into(), accessories: vec!["T.AUX".into()], ..Default::default() });
    prj.parts.push(parts::Part { number: "T.K2".into(), accessories: vec!["T.AUX".into()], ..Default::default() });
    prj.parts.push(parts::Part { number: "T.AUX".into(), accessory: true, fits: vec!["T.K1".into(), "T.K2".into()], ..Default::default() });
    let id = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id, sym: "no".into(), tag: "-K1".into(), ..Default::default() });
    let mut s = with_project(prj);
    let main = run(&mut s, "add_device_part", json!({ "tag": "-K1", "part": "T.K1" })).unwrap()["part"].clone();
    let aux = run(&mut s, "add_device_part", json!({ "tag": "-K1", "part": "T.AUX" })).unwrap()["part"].clone();
    assert!(main["id"].as_u64().unwrap() != 0 && aux["id"].as_u64().unwrap() != main["id"].as_u64().unwrap());
    assert_eq!((aux["role"].as_str(), &aux["accessory_of"]), (Some("accessory"), &main["id"]));
    let listed = run(&mut s, "list_devices", json!({})).unwrap();
    let rows = &listed.as_array().unwrap().iter().find(|d| d["tag"] == "-K1").unwrap()["parts"];
    assert_eq!((rows[0]["role"].as_str(), rows[1]["accessory_of"].as_str()), (Some("main"), Some("T.K1")));
    // Replacing keeps the id and the accessory; an accessory cannot take the place of the main part.
    let id = main["id"].as_u64().unwrap();
    assert!(run(&mut s, "replace_device_part", json!({ "tag": "-K1", "id": id, "part": "T.AUX" })).is_err());
    run(&mut s, "replace_device_part", json!({ "tag": "-K1", "id": id, "part": "T.K2" })).unwrap();
    let rows = &s.project().unwrap().devices["-K1"].parts;
    assert_eq!((rows[0].id, rows[0].number.as_str(), rows[1].accessory_of), (id, "T.K2", id));
    // Reopened, the rows keep their ids; removing the main part takes its accessory.
    let reopened = Project::from_json(&s.project().unwrap().to_json()).unwrap();
    assert_eq!(&reopened.devices["-K1"].parts, rows);
    let removed = run(&mut s, "remove_device_part", json!({ "tag": "-K1", "id": id })).unwrap();
    assert_eq!(removed["removed"], json!(["T.K2", "T.AUX"]));
    assert!(s.project().unwrap().devices.get("-K1").is_none_or(|d| d.parts.is_empty()));
    assert!(run(&mut s, "remove_device_part", json!({ "tag": "-K1", "id": id })).is_err());
}

#[test]
fn invalid_literal_counts_and_assignment_indices_do_not_change_the_selected_slot() {
    let mut s=demo_session();let number=s.project().unwrap().devices["-X1"].parts[0].number.clone();
    assert!(run(&mut s,"add_device_part",json!({"tag":"-X1","part":number,"count":0})).is_err());
    assert!(run(&mut s,"add_device_part",json!({"tag":"","part":number,"count":1})).is_err());
    assert!(run(&mut s,"set_device_part_quantity",json!({"tag":"-X1","index":100,"count":2})).is_err());
    run(&mut s,"add_device_part",json!({"tag":"-Maximum","part":number,"count":1_000_000,"total":true})).unwrap();
    assert!(run(&mut s,"add_device_part",json!({"tag":"-Maximum","part":number,"count":1,"total":true})).is_err());
    assert_eq!(s.project().unwrap().devices["-Maximum"].parts[0].count,1_000_000);
}

#[test]
fn a_deleted_device_leaves_the_pages_and_the_layout() {
    let mut s=demo_session();
    let prj=s.project().unwrap();
    let it=prj.layout.enclosures.iter().flat_map(|e|&e.items).find(|it|!it.tag.is_empty() && it.terminal.is_empty() && prj.pages.iter().any(|p|p.symbols.iter().any(|x|x.tag==it.tag))).unwrap();
    let tag=it.tag.clone();
    let done=run(&mut s,"delete_device",json!({"tag":tag})).unwrap();
    assert!(done["symbols"].as_u64().unwrap()>0 && done["items"].as_u64().unwrap()>0);
    let prj=s.project().unwrap();
    assert!(!prj.pages.iter().flat_map(|p|&p.symbols).any(|x|x.tag==tag));
    assert!(!prj.layout.enclosures.iter().flat_map(|e|&e.items).any(|it|it.tag==tag));
    assert!(!prj.devices.contains_key(&tag));
    assert!(run(&mut s,"delete_device",json!({"tag":tag})).unwrap_err().contains(&tag));
}

mod typed {
    use super::*;
    use crate::builtin::TYPED;
    use crate::Plugins;
    use openecraft_core::changes::{ChangeSet, Input};
    use openecraft_core::engine::{Op, Origin};
    use openecraft_core::history::History;
    use openecraft_core::model::Project;
    use openecraft_core::sample::demo_project;

    /// Runs `name` as a transaction: only typed ops, change set holds `area`, undo restores the
    /// project exactly (ids included), redo makes the change again.
    fn step(prj: &Project, name: &str, args: Value, area: &'static str) -> Project {
        let plugins = Plugins::new(Vec::<String>::new());
        crate::builtin::step_testing::on_released_pages(&plugins, prj, name, &args);
        let mut work = prj.clone();
        let mut h = History::new(&work);
        plugins.run_txn(plugins.command(name).unwrap(), &mut h, &mut work, Origin::Cli, true, args.as_object().unwrap()).unwrap();
        assert_ne!(&work, prj, "{name} changed nothing");
        let ops = &h.log().entries().last().unwrap().txn.ops;
        assert!(ops.iter().all(|o| matches!(o, Op::Typed(t) if !t.is_whole_objects())), "{name} set the objects whole: {ops:?}");
        assert!(ChangeSet::of_ops(ops).contains(Input::Area(area)), "{name}: no key for {area}");
        let after = work.clone();
        h.undo(&mut work);
        assert_eq!(&work, prj, "{name}: undo");
        assert_eq!(work.names, prj.names);
        h.redo(&mut work);
        assert_eq!(work, after, "{name}: redo");
        after
    }

    #[test]
    fn the_converted_commands_are_listed_and_have_a_context_body() {
        let p = Plugins::new(Vec::<String>::new());
        for n in ["add_device_part", "set_device_part_quantity", "add_accessory", "select_part", "replace_part", "remove_device_part", "replace_device_part", "add_accessories"] {
            assert!(TYPED.contains(&n) && p.command(n).unwrap().ctx.is_some(), "{n}");
        }
        for n in ["rename_device", "delete_device", "rename_symbol_device", "renumber_devices"] {
            assert!(TYPED.contains(&n) && p.command(n).unwrap().ctx.is_some(), "{n}");
        }
    }

    #[test]
    fn assigning_a_part_is_a_device_row_and_a_part_op() {
        let prj = demo_project();
        let number = openecraft_core::parts::catalog().iter().find(|p| !prj.parts.iter().any(|q| q.number == p.number)).unwrap().number.clone();
        let after = step(&prj, "add_device_part", json!({ "tag": "-K1", "part": number, "count": 2 }), "devices");
        assert!(after.parts.iter().any(|p| p.number == number));
        assert_eq!(after.devices["-K1"].parts.last().unwrap().count, 2);
        step(&prj, "add_device_part", json!({ "tag": "-K1", "part": number }), "parts");
    }

    #[test]
    fn changing_a_quantity_is_one_device_row_op() {
        let mut prj = demo_project();
        prj.devices.entry("-K1".into()).or_default().parts.push(openecraft_core::model::PartRef { number: "GEN.CT-9A-24DC".into(), count: 1, total: false, ..Default::default() });
        let after = step(&prj, "set_device_part_quantity", json!({ "tag": "-K1", "index": prj.devices["-K1"].parts.len(), "count": 5 }), "devices");
        assert_eq!(after.devices["-K1"].parts.last().unwrap().count, 5);
    }

    #[test]
    fn adding_an_accessory_is_typed() {
        let prj = demo_project();
        let after = step(&prj, "add_accessory", json!({ "tag": "-K1", "part": "GEN.AUX-1NO1NC" }), "devices");
        assert!(after.devices["-K1"].parts.iter().any(|r| r.number == "GEN.AUX-1NO1NC"));
    }

    #[test]
    fn selecting_a_part_is_typed() {
        let mut prj = demo_project();
        // Scrambled designations, so that the part's templates fill them again.
        for s in prj.pages.iter_mut().flat_map(|p| &mut p.symbols).filter(|s| s.tag == "-K1" && s.sym == "no") {
            s.pins = vec!["x".into(), "y".into()];
        }
        let old = prj.devices["-K1"].parts[0].number.clone();
        let coil = |p: &&parts::Part| !p.accessory && p.number != old && p.functions.iter().any(|f| f.kind == parts::FnKind::Coil) && p.functions.iter().filter(|f| f.kind == parts::FnKind::No).count() >= 3;
        let number = parts::catalog().iter().find(coil).unwrap().number.clone();
        let after = step(&prj, "select_part", json!({ "tag": "-K1", "part": number }), "devices");
        assert_eq!(after.devices["-K1"].parts[0].number, number);
        assert!(after.pages.iter().flat_map(|p| &p.symbols).any(|s| s.tag == "-K1" && s.sym == "no" && s.pins != ["x", "y"]));
    }

    #[test]
    fn replacing_a_part_is_typed_and_keeps_the_designations() {
        let prj = demo_project();
        let row = prj.devices["-K1"].parts[0].clone();
        let pins = |p: &openecraft_core::model::Project| p.pages.iter().flat_map(|pg| &pg.symbols).filter(|s| s.tag == "-K1").map(|s| s.pins.clone()).collect::<Vec<_>>();
        let number = parts::catalog().iter().find(|p| !p.accessory && p.number != row.number).unwrap().number.clone();
        let after = step(&prj, "replace_part", json!({ "tag": "-K1", "old": row.number, "part": number }), "devices");
        assert_eq!((after.devices["-K1"].parts[0].number.as_str(), after.devices["-K1"].parts[0].count), (number.as_str(), row.count));
        assert_eq!(pins(&after), pins(&prj));
    }
}

#[test]
fn the_device_commands_that_reach_the_whole_project_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let tag = prj.layout.enclosures.iter().flat_map(|e| &e.items).find(|it| !it.tag.is_empty() && it.terminal.is_empty() && prj.pages.iter().any(|pg| pg.symbols.iter().any(|x| x.tag == it.tag))).unwrap().tag.clone();
    let renamed = step(&p, &prj, "rename_device", json!({ "tag": tag, "new_tag": "-Z9" }), true, &[]);
    let id = renamed.pages.iter().flat_map(|pg| &pg.symbols).find(|x| x.tag == "-Z9").unwrap().id;
    step(&p, &renamed, "rename_symbol_device", json!({ "id": id, "new_tag": "-Z8" }), true, &[]);
    step(&p, &prj, "delete_device", json!({ "tag": tag }), true, &[]);
    step(&p, &prj, "renumber_devices", json!({ "format": "{letter}{page}{column}" }), true, &[]);
}

/// Two devices that exchange their tags keep their ids when the step is read from the journal of the project folder.
#[test]
fn devices_renumbered_into_each_others_tags_keep_their_ids_in_the_journal() {
    use crate::builtin::step_testing::{setup, typed_ops};
    use openecraft_core::engine::{journal::Line, replay, ClientId, Op, Origin, Txn};
    let (p, _) = setup();
    let mut s = new_session();
    for (tag, x) in [("-K2", 100), ("-K1", 160)] {
        run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": x, "y": 100, "tag": tag })).unwrap();
    }
    let mut prj = s.project().unwrap().clone();
    prj.normalize();
    let ids = (prj.names["-K1"], prj.names["-K2"]);
    let (ops, after) = typed_ops(&p, &prj, "renumber_devices", json!({}));
    assert_eq!((after.names["-K2"], after.names["-K1"]), ids, "{ops:?}");
    let txn = Txn::new(ClientId(1), Origin::Cli, "renumber_devices", 0, ops.into_iter().map(Op::Typed).collect());
    let line: Line = serde_json::from_str(&Line::at(1, 1, "a1b2", &txn, 0).to_json()).unwrap();
    let mut report = replay::Report::default();
    replay::replay(&mut prj, &line, &mut report);
    assert!(report.conflicts.is_empty(), "{report:?}");
    assert_eq!(prj.names, after.names);
    assert!(prj == after);
}

#[test]
fn renaming_a_device_is_one_op_keyed_by_its_id_and_undo_restores_that_id() {
    use crate::builtin::step_testing::{assert_renames_by_id, setup, typed_ops};
    use openecraft_core::engine::TypedOp;
    let (p, mut prj) = setup();
    prj.normalize();
    let tag = prj.pages.iter().flat_map(|pg| &pg.symbols).find(|s| !s.tag.is_empty() && prj.names.contains_key(&s.tag)).unwrap().tag.clone();
    let id = prj.names[&tag];
    let (ops, after) = typed_ops(&p, &prj, "rename_device", json!({ "tag": tag, "new_tag": "-Z9" }));
    assert_eq!(after.names.get("-Z9"), Some(&id));
    assert!(!after.names.contains_key(&tag));
    let renames: Vec<_> = ops.iter().filter(|o| matches!(o, TypedOp::RenameDevice { .. })).collect();
    assert_eq!(renames, [&TypedOp::RenameDevice { id, before: tag.clone(), after: "-Z9".into() }]);
    assert!(!ops.iter().any(|o| matches!(o, TypedOp::DeviceId { .. })), "{ops:?}");
    assert_eq!(assert_renames_by_id(&p, &prj, "rename_device", json!({ "tag": tag, "new_tag": "-Z9" })), 1);
    let sym = after.pages.iter().flat_map(|pg| &pg.symbols).find(|s| s.tag == "-Z9").unwrap().id;
    assert_eq!(assert_renames_by_id(&p, &after, "rename_symbol_device", json!({ "id": sym, "new_tag": "-Z8" })), 1);
}

#[test]
fn the_rename_device_command_refuses_a_tag_that_exists() {
    use crate::builtin::step_testing::setup;
    use openecraft_core::engine::Origin;
    let (p, mut prj) = setup();
    prj.normalize();
    let tags: Vec<String> = prj.names.keys().filter(|t| prj.pages.iter().flat_map(|pg| &pg.symbols).any(|s| &s.tag == *t)).take(2).cloned().collect();
    let mut work = prj.clone();
    let mut h = openecraft_core::history::History::new(&work);
    let args = json!({ "tag": tags[0], "new_tag": tags[1] });
    let result = p.run_txn(p.command("rename_device").unwrap(), &mut h, &mut work, Origin::Cli, true, args.as_object().unwrap());
    assert!(result.is_err());
    assert!(work == prj);
}

#[test]
fn a_join_keeps_the_id_of_the_tag_that_existed_and_is_no_rename_op() {
    use openecraft_core::engine::{diff, TypedOp};
    let (_, mut prj) = crate::builtin::step_testing::setup();
    prj.normalize();
    let tags: Vec<String> = prj.names.keys().filter(|t| prj.pages.iter().flat_map(|pg| &pg.symbols).any(|s| &s.tag == *t)).take(2).cloned().collect();
    let (from, to) = (tags[0].clone(), tags[1].clone());
    let (kept, lost) = (prj.names[&to], prj.names[&from]);
    let mut after = prj.clone();
    openecraft_core::ops::rename_device(&mut after, &from, &to);
    assert_eq!(after.names.get(&to), Some(&kept));
    assert!(!after.names.values().any(|i| *i == lost));
    let ops = diff(&prj, &after);
    assert!(!ops.iter().any(|o| matches!(o, TypedOp::RenameDevice { .. })), "{ops:?}");
}

#[test]
fn renaming_a_cable_moves_its_id_with_one_rename_op() {
    use crate::builtin::step_testing::{assert_renames_by_id, setup};
    use openecraft_core::model::{Cable, SymbolInst};
    let (p, mut prj) = setup();
    let (cable, symbol) = (prj.new_id(), prj.new_id());
    prj.cables.push(Cable { id: cable, tag: "-W77".into(), ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: symbol, tag: "-W77".into(), values: [("function.cable".to_string(), "-W77".to_string())].into(), ..Default::default() });
    prj.normalize();
    assert!(prj.names.contains_key("-W77"));
    assert_eq!(assert_renames_by_id(&p, &prj, "rename_cable", json!({ "cable": "-W77", "tag": "-W78" })), 1);
    assert_eq!(assert_renames_by_id(&p, &prj, "rename_symbol_device", json!({ "id": symbol, "new_tag": "-W79" })), 1);
}

#[test]
fn list_placements_names_the_representation_type_of_every_place_of_a_device() {
    let mut s = demo_session();
    let out = run(&mut s, "list_placements", json!({ "tag": "-M1" })).unwrap();
    let rows = out.as_array().unwrap();
    assert!(!rows.is_empty());
    for r in rows {
        assert_eq!(r["type"], "multi_line");
        assert!(r["page"].is_string() && r["enclosure"].is_null());
        assert_eq!((&r["main_allowed"], &r["analysed"]), (&json!(true), &json!(true)));
        assert!(r["function"] == r["id"] && r["main"].is_boolean());
    }
    assert!(rows.iter().any(|r| r["main"] == true));
    // A planned device is one, placed nowhere; a symbol without a tag belongs to none.
    s.project_mut().unwrap().devices.entry("-M99".into()).or_default();
    assert_eq!(run(&mut s, "list_placements", json!({ "tag": " -M99 " })).unwrap(), json!([]));
    for unknown in ["-NOPE", ""] {
        assert!(run(&mut s, "list_placements", json!({ "tag": unknown })).unwrap_err().contains("No device"), "{unknown:?}");
    }
}

#[test]
fn a_panel_item_is_a_2d_and_a_3d_placement_with_its_poses() {
    use openecraft_core::panel::{self, Enclosure, ItemKind, PanelItem, SitePlace};
    let mut s = new_session();
    let prj = s.project_mut().unwrap();
    let room = panel::new_room(prj, "+R1", 5000.0, 4000.0, 2500.0);
    let rail = PanelItem { id: 9001, kind: ItemKind::Rail, x: 50.0, y: 100.0, w: 400.0, h: 35.0, d: 7.5, ..Default::default() };
    let device = |id, tag: &str| PanelItem { id, kind: ItemKind::Device, tag: tag.into(), x: 200.0, y: 300.0, w: 40.0, h: 90.0, d: 60.0, ..Default::default() };
    let cabinet = Enclosure { id: 9000, name: "+C1".into(), room: room.id, site: Some(SitePlace { x: 1000.0, z: 500.0, angle: 90.0 }), items: vec![rail, device(9002, "-K1"), device(9003, "-K2")], ..Default::default() };
    prj.layout.enclosures = vec![room, cabinet].into();
    run(&mut s, "mount_panel_item", json!({ "enclosure": "+C1", "id": 9002, "handle": "start", "receiver": "start" })).unwrap();
    let rows = run(&mut s, "list_placements", json!({ "tag": "-K1" })).unwrap();
    let [flat, solid] = rows.as_array().unwrap().as_slice() else { panic!("{rows}") };
    assert_eq!((&flat["type"], &solid["type"]), (&json!("panel_2d"), &json!("layout_3d")));
    // One item: the same place, function and ID in both.
    for key in ["id", "enclosure", "x", "y", "function", "main"] {
        assert_eq!(flat[key], solid[key], "{key}");
    }
    assert!(flat.get("pose").is_none());
    // Over the plate (25 / 25 / 20 in a cabinet 800 high), unturned.
    assert_eq!(solid["pose"], json!({ "at": [75.0, 612.5, 27.5], "rotation": [0.0, 0.0, 0.0, 1.0] }));
    assert_eq!(solid["size"], json!([40.0, 90.0, 60.0]));
    assert_eq!(solid["support"], json!({ "id": 9001, "at": [0.0, -27.5, 7.5], "rotation": [0.0, 0.0, 0.0, 1.0] }));
    let quarter = (std::f64::consts::FRAC_1_SQRT_2 * 1e4).round() / 1e4;
    assert_eq!(solid["room"], json!({ "name": "+R1", "at": [1027.5, 612.5, 425.0], "rotation": [0.0, quarter, 0.0, quarter] }));
    // On the plate itself, outside a room.
    s.project_mut().unwrap().layout.enclosures[1].room = 0;
    let rows = run(&mut s, "list_placements", json!({ "tag": "-K2" })).unwrap();
    assert!(rows[1]["pose"].is_object() && rows[1]["support"].is_null() && rows[1]["room"].is_null());
}

#[test]
fn new_devices_take_their_tags_by_the_format_of_the_project() {
    let mut s = new_session();
    let by_place = "letter & pad_digits(page, 2) & \".\" & column & row";
    let set = run(&mut s, "device_tags", json!({ "by_format": true, "format": by_place })).unwrap();
    assert_eq!((set["by_format"].as_bool(), set["format"].as_str(), set["reuse"].as_str()), (Some(true), Some(by_place), Some("never")));
    // A format of the syntax of older versions is stored as its expression.
    let set = run(&mut s, "device_tags", json!({ "format": "{letter}{page:2}.{column}{row}" })).unwrap();
    assert_eq!(set["format"].as_str(), Some(by_place));
    // Settings that cannot be read change nothing.
    assert!(run(&mut s, "device_tags", json!({ "format": "page & \".\" & n" })).is_err());
    assert!(run(&mut s, "device_tags", json!({ "letter": "Q" })).is_err());
    assert!(run(&mut s, "device_tags", json!({ "reuse": "sometimes" })).is_err());
    assert_eq!(s.project().unwrap().device_tags.format, by_place);
    run(&mut s, "device_tags", json!({ "letter": "Q", "letter_format": "{letter}{page}{n:2}" })).unwrap();
    assert_eq!(s.project().unwrap().device_tags.letters["Q"], "letter & page & pad(n, 2)");
    let prj = s.project().unwrap();
    let page = prj.pages[0].name.clone();
    let f = openecraft_core::frame::of_page(prj, 0);
    let (x, y) = (f.area().min.x + f.column_width() * 1.5, f.area().min.y + f.row_height() * 1.5);
    let padded = format!("{page:0>2}");
    let next = run(&mut s, "next_device_tag", json!({ "letter": "K", "page": page, "x": x, "y": y })).unwrap();
    assert_eq!(next["tag"], format!("-K{padded}.2B"));
    assert_eq!(run(&mut s, "next_device_tag", json!({ "letter": "Q", "page": page, "x": x, "y": y })).unwrap()["tag"], format!("-Q{page}01"));
    assert_eq!(run(&mut s, "next_device_tag", json!({ "letter": "K" })).unwrap()["tag"], "-K1");
    run(&mut s, "place_symbol", json!({ "page": page, "symbol": "coil", "x": x, "y": y })).unwrap();
    run(&mut s, "place_symbol", json!({ "page": page, "symbol": "coil", "x": x, "y": y + 4.0 })).unwrap();
    let tags: Vec<String> = s.project().unwrap().pages[0].symbols.iter().map(|s| s.tag.clone()).collect();
    assert_eq!(tags[tags.len() - 2..], [format!("-K{padded}.2B"), format!("-K{padded}.2B.2")]);
    // The offline run takes the project's format when none is given, and widths in a format given.
    run(&mut s, "renumber_devices", json!({ "format": "letter & pad_digits(page, 3) & n", "dry_run": true })).unwrap();
    assert!(run(&mut s, "renumber_devices", json!({ "dry_run": true })).unwrap()["renamed"].as_array().unwrap().is_empty());
}

/// -Q1 of issue #1132: a 3-pole MCB with its main function on page 5 (part 5SY6316, placed in the panel layout) and an
/// auxiliary contact 13/14 on page 8. Gives the project, the main function and the contact.
fn mcb() -> (Project, u64, u64) {
    use openecraft_core::model::{PageKind, SymbolInst};
    use openecraft_core::panel::{self, Face};
    let mut prj = Project::new_default();
    for i in 0..8 {
        ops::add_page(&mut prj, PageKind::Schematic, i);
    }
    let enclosure = panel::new_enclosure(&mut prj, "", "+CAB1");
    prj.layout.enclosures.push(enclosure);
    let (main, aux) = (prj.new_id(), prj.new_id());
    prj.pages[4].symbols.push(SymbolInst { id: main, sym: "cb3".into(), tag: "-Q1".into(), pos: p(100.0, 100.0), ..Default::default() });
    prj.pages[7].symbols.push(SymbolInst { id: aux, sym: "no".into(), tag: "-Q1".into(), pins: vec!["13".into(), "14".into()], pos: p(100.0, 100.0), ..Default::default() });
    prj.devices.entry("-Q1".into()).or_default().parts.push(parts::PartRef { number: "5SY6316".into(), count: 1, total: false, ..Default::default() });
    panel::place_device_on(&mut prj, 0, "-Q1", p(50.0, 50.0), Face::Plate).unwrap();
    prj.normalize();
    (prj, main, aux)
}

/// Runs `name` as one step checked by [`crate::builtin::step_testing::step`] (undo and redo restore the project and its
/// ids exactly) and checks that undo also gives every device its id back.
fn retag_step(p: &crate::Plugins, prj: &Project, name: &str, args: Value) -> Project {
    use openecraft_core::engine::Origin;
    let after = crate::builtin::step_testing::step(p, prj, name, args.clone(), true, &[]);
    let mut work = prj.clone();
    let mut h = openecraft_core::history::History::new(&work);
    p.run_txn(p.command(name).unwrap(), &mut h, &mut work, Origin::Cli, true, args.as_object().unwrap()).unwrap();
    h.undo(&mut work);
    assert_eq!(work.names, prj.names, "{name}: undo gives the devices their ids back");
    assert!(work == *prj);
    after
}

fn page_of(prj: &Project, id: u64) -> String {
    prj.pages.iter().find(|pg| pg.symbols.iter().any(|s| s.id == id)).unwrap().name.clone()
}

fn tag_of(prj: &Project, id: u64) -> &str {
    &prj.pages.iter().flat_map(|pg| &pg.symbols).find(|s| s.id == id).unwrap().tag
}

fn part_numbers(prj: &Project, tag: &str) -> Vec<String> {
    prj.devices.get(tag).map(|d| d.parts.iter().map(|p| p.number.clone()).collect()).unwrap_or_default()
}

/// The devices of the bill of materials line of `part`.
fn bom_devices(prj: &Project, part: &str) -> String {
    let tool = crate::output::find("report").unwrap();
    let a = json!({ "kind": "bill_of_materials" });
    let bom = (tool.run)(&crate::Plugins::new(Vec::<String>::new()), Some(&mut prj.clone()), &Args(a.as_object().unwrap()), &mut crate::output::NoFiles).unwrap();
    let rows = bom["rows"].as_array().unwrap();
    let row = rows.iter().find(|r| r.as_array().unwrap().iter().any(|c| c == part)).unwrap_or_else(|| panic!("no line of {part}: {rows:?}"));
    row[7].as_str().unwrap().to_string()
}

fn panel_tags(prj: &Project) -> Vec<String> {
    prj.layout.enclosures.iter().flat_map(|e| &e.items).map(|it| it.tag.to_string()).collect()
}

#[test]
fn retagging_a_placed_function_moves_that_function_only_and_back_again() {
    let (p, (prj, main, aux)) = (crate::Plugins::new(Vec::<String>::new()), mcb());
    let q1 = prj.device_id("-Q1").unwrap();
    // A: the contact leaves -Q1 for a new device -Q2; -Q1 keeps its main function, part and panel item.
    let a = retag_step(&p, &prj, "update_symbol", json!({ "page": page_of(&prj, aux), "id": aux, "tag": "-Q2" }));
    let q2 = a.device_id("-Q2").expect("a new device");
    assert_ne!(q2, q1);
    assert_eq!((a.device_id("-Q1"), tag_of(&a, main), tag_of(&a, aux)), (Some(q1), "-Q1", "-Q2"));
    assert_eq!((part_numbers(&a, "-Q1"), part_numbers(&a, "-Q2")), (vec!["5SY6316".to_string()], vec![]));
    assert_eq!(panel_tags(&a), ["-Q1"]);
    let idx = Index::build(&a);
    assert_eq!((idx.devices["-Q2"].mains.len(), idx.devices["-Q2"].auxs.len()), (0, 1), "the check reports an auxiliary function without main function");
    // B: back to -Q1, which it joins; -Q2 has no function left and is deleted.
    let b = retag_step(&p, &a, "update_symbol", json!({ "page": page_of(&a, aux), "id": aux, "tag": "-Q1" }));
    assert_eq!((b.device_id("-Q1"), b.device_id("-Q2"), tag_of(&b, aux)), (Some(q1), None, "-Q1"));
    assert!(!b.devices.contains_key("-Q2"));
    assert_eq!(b.names, prj.names);
    assert_eq!(part_numbers(&b, "-Q1"), ["5SY6316"]);
}

#[test]
fn retagging_the_main_function_takes_its_part_and_panel_item_along() {
    // C, and the regression of #1053: the panel item and the part list follow the function, not the old tag.
    let (p, (prj, main, aux)) = (crate::Plugins::new(Vec::<String>::new()), mcb());
    let q1 = prj.device_id("-Q1").unwrap();
    let c = retag_step(&p, &prj, "update_symbol", json!({ "page": page_of(&prj, main), "id": main, "tag": "-Q3" }));
    let q3 = c.device_id("-Q3").expect("a new device");
    assert_ne!(q3, q1);
    assert_eq!((c.device_id("-Q1"), tag_of(&c, main), tag_of(&c, aux)), (Some(q1), "-Q3", "-Q1"));
    assert_eq!((part_numbers(&c, "-Q3"), part_numbers(&c, "-Q1")), (vec!["5SY6316".to_string()], vec![]));
    assert_eq!(panel_tags(&c), ["-Q3"]);
    assert_eq!(bom_devices(&c, "5SY6316"), "-Q3", "the bill of materials counts the part under the new tag (#1077)");
    assert_eq!(c.layout.enclosures[0].items[0].device.id(), Some(q3), "the panel item is bound to the new device");
    assert!(openecraft_core::panel::locate(&c, "-Q1").is_none());
    let idx = Index::build(&c);
    assert_eq!((idx.devices["-Q1"].mains.len(), idx.devices["-Q1"].auxs.len()), (0, 1), "the check reports an auxiliary function without main function");
    assert_eq!(idx.devices["-Q3"].mains.len(), 1);
}

#[test]
fn renaming_the_device_takes_every_function_part_and_panel_item_along() {
    // D: the device keeps its id; nothing leaves it.
    let (p, (prj, main, aux)) = (crate::Plugins::new(Vec::<String>::new()), mcb());
    let q1 = prj.device_id("-Q1").unwrap();
    let d = retag_step(&p, &prj, "rename_device", json!({ "tag": "-Q1", "new_tag": "-Q4" }));
    assert_eq!((d.device_id("-Q4"), d.device_id("-Q1")), (Some(q1), None));
    assert_eq!((tag_of(&d, main), tag_of(&d, aux)), ("-Q4", "-Q4"));
    assert_eq!(part_numbers(&d, "-Q4"), ["5SY6316"]);
    assert_eq!(panel_tags(&d), ["-Q4"]);
    // E: a rename onto a device that exists is refused unless it is asked to merge.
    let e = retag_step(&p, &d, "update_symbol", json!({ "page": page_of(&d, aux), "id": aux, "tag": "-Q2" }));
    assert!(run(&mut with_project(e), "rename_device", json!({ "tag": "-Q4", "new_tag": "-Q2" })).is_err());
}

/// E of issue #1132: -Q1 joins -Q2 in one undo step and nothing of either is lost (roadmap 2.17).
#[test]
fn a_device_renamed_onto_another_joins_it() {
    use openecraft_core::properties::{get, put, Object};
    let (p, (mut prj, main, aux)) = (crate::Plugins::new(Vec::<String>::new()), mcb());
    let other = prj.new_id();
    prj.pages[0].symbols.push(openecraft_core::model::SymbolInst { id: other, sym: "cb1".into(), tag: "-Q2".into(), pos: p_at(200.0), ..Default::default() });
    let q2 = prj.devices.entry("-Q2".into()).or_default();
    q2.parts.push(parts::PartRef { number: "B".into(), count: 2, ..Default::default() });
    q2.description = "kept".into();
    prj.normalize();
    let (from, into) = (Object::Device("-Q1".into()), Object::Device("-Q2".into()));
    prj.devices.get_mut("-Q1").unwrap().description = "dropped".into();
    put(&mut prj, &from, "device.note", "moved");
    put(&mut prj, &from, "device.power_loss", "7");
    put(&mut prj, &from, "device.comment", "dropped");
    put(&mut prj, &into, "device.comment", "kept");
    prj.normalize();
    let id = prj.device_id("-Q2");
    let err = run(&mut with_project(prj.clone()), "rename_device", json!({ "tag": "-Q1", "new_tag": "-Q2" })).unwrap_err();
    assert!(err.contains("already exists"), "{err}");
    let e = retag_step(&p, &prj, "rename_device", json!({ "tag": "-Q1", "new_tag": "-Q2", "merge": true }));
    assert_eq!((e.device_id("-Q2"), e.device_id("-Q1"), e.devices.contains_key("-Q1")), (id, None, false));
    assert_eq!((tag_of(&e, main), tag_of(&e, aux), tag_of(&e, other)), ("-Q2", "-Q2", "-Q2"));
    assert_eq!(part_numbers(&e, "-Q2"), ["B", "5SY6316"]);
    let roles: Vec<_> = e.devices["-Q2"].parts.iter().map(|r| r.role).collect();
    assert_eq!(roles, [parts::PartRole::Main, parts::PartRole::Further]);
    assert_eq!(panel_tags(&e), ["-Q2"]);
    assert_eq!(e.layout.enclosures[0].items[0].device.id(), id, "the panel item is bound to the device that stays");
    assert_eq!(e.devices["-Q2"].description, "kept");
    assert_eq!([get(&e, &into, "device.note"), get(&e, &into, "device.power_loss"), get(&e, &into, "device.comment")], ["moved", "7", "kept"]);
    assert_eq!(Index::build(&e).devices["-Q2"].mains.len(), 2, "two main functions, which the checks report");
}

/// What names the merged device by its hidden id or in a list of the fluid systems follows, once each.
#[test]
fn links_and_fluid_lists_follow_a_merged_device() {
    use openecraft_core::model::{electrofluid::DeviceGroup, preplanning::{PlannedDevice, Segment}, plugs::PlugData};
    use openecraft_core::properties::{get, put, Object};
    let (mut prj, ..) = mcb();
    for (i, tag) in ["-Q2", "-X2", "-V1"].into_iter().enumerate() {
        prj.pages[0].symbols.push(openecraft_core::model::SymbolInst { id: 910 + i as u64, sym: "cb1".into(), tag: tag.into(), pos: p_at(200.0 + 40.0 * i as f32), ..Default::default() });
    }
    prj.next_id = 1000;
    prj.devices.entry("-Q2".into()).or_default().parts.push(parts::PartRef { number: "B".into(), ..Default::default() });
    prj.normalize();
    put(&mut prj, &Object::Device("-Q1".into()), "device.exclude_from_bom", "true");
    let (old, mate) = (prj.device_id("-Q1"), prj.device_id("-X2"));
    prj.plugs.insert("-X2".into(), PlugData { mate: old, ..Default::default() });
    prj.plugs.insert("-Q1".into(), PlugData { mate, ..Default::default() });
    prj.preplanning.segments.push(Segment { devices: vec![PlannedDevice { refined: old.unwrap(), ..Default::default() }], ..Default::default() });
    prj.fluid.groups.push(DeviceGroup { tag: "-KH1".into(), members: vec!["-Q1".into(), "-V1".into(), "-Q2".into()], ..Default::default() });
    prj.fluid.groups.push(DeviceGroup { tag: "-Q2".into(), members: vec!["-Q1".into(), "-V1".into()], ..Default::default() });
    prj.fluid.links.insert("-V1".into(), vec!["-Q1".into(), "-Q2".into()]);
    prj.fluid.links.insert("-Q2".into(), vec!["-Q1".into()]);
    openecraft_core::placement_ops::merge_device(&mut prj, "-Q1", "-Q2");
    let new = prj.device_id("-Q2");
    assert_eq!((prj.plugs["-X2"].mate, prj.plugs["-Q2"].mate), (new, mate));
    assert_eq!(Some(prj.preplanning.segments[0].devices[0].refined), new);
    let members = |i: usize| prj.fluid.groups[i].members.iter().map(|m| m.as_str()).collect::<Vec<_>>();
    assert_eq!((members(0), members(1)), (vec!["-Q2", "-V1"], vec!["-V1"]), "once, and no group in itself");
    let links: Vec<_> = prj.fluid.links.iter().map(|(k, v)| (k.as_str(), v.len())).collect();
    assert_eq!(links, [("-V1", 1)]);
    assert_ne!(get(&prj, &Object::Device("-Q2".into()), "device.exclude_from_bom"), "true", "its own part is still ordered");
}

/// What a device has once stays one after a merge: its place in the field, its key of another system, its test results.
#[test]
fn a_merge_leaves_one_place_and_one_test_record_and_keeps_ordered_parts_and_foreign_keys() {
    use openecraft_core::model::{field::Place, inspection::TestResult, plc_hw::Station};
    use openecraft_core::placement_ops::{merge_device, merge_problem};
    use openecraft_core::properties::{put, Object};
    let (mut prj, ..) = mcb();
    prj.pages[0].symbols.push(SymbolInst { id: 910, sym: "cb1".into(), tag: "-Q2".into(), pos: p_at(200.0), ..Default::default() });
    prj.next_id = 1000;
    prj.normalize();
    put(&mut prj, &Object::Device("-Q2".into()), "device.exclude_from_bom", "true");
    put(&mut prj, &Object::Device("-Q2".into()), "device.driven_by", "-Q1");
    let (old, new) = (prj.device_id("-Q1").unwrap(), prj.device_id("-Q2").unwrap());
    prj.foreign_keys.put("eplan", "a", Some(old));
    prj.foreign_keys.put("eplan", "b", Some(new));
    prj.foreign_keys.put("erp", "c", Some(old));
    prj.field.places.push(Place { tag: "-Q1".into(), node: 1, ..Default::default() });
    prj.field.places.push(Place { tag: "-Q2".into(), node: 2, ..Default::default() });
    let result = |tag: &str| TestResult { circuit: tag.into(), polarity: "ok".into(), ..Default::default() };
    prj.inspection.results = vec![result("-Q1"), result("-Q2")];
    assert!(merge_problem(&prj, "-Q1", "-Q2").is_some(), "both were tested");
    prj.inspection.results[1].polarity.clear();
    assert_eq!(merge_problem(&prj, "-Q1", "-Q2"), None);
    let mut heads = prj.clone();
    heads.plc.stations = ["-Q1", "-Q2"].into_iter().map(|tag| Station { tag: tag.into(), ..Default::default() }).collect();
    assert!(merge_problem(&heads, "-Q1", "-Q2").is_some(), "both are the head of a station");

    merge_device(&mut prj, "-Q1", "-Q2");
    assert_eq!(prj.field.places.iter().map(|p| (p.tag.as_str(), p.node)).collect::<Vec<_>>(), [("-Q2", 2)]);
    assert_eq!(prj.inspection.results.iter().map(|r| (r.circuit.as_str(), r.polarity.as_str())).collect::<Vec<_>>(), [("-Q2", "ok")]);
    assert_ne!(prj.device_own("-Q2", "device.exclude_from_bom").as_deref(), Some("true"), "the part of -Q1 is still ordered");
    assert!(prj.device_own("-Q2", "device.driven_by").is_none());
    let key = |system: &str, foreign: &str| prj.foreign_keys.object(system, foreign);
    assert_eq!((key("eplan", "a"), key("eplan", "b"), key("erp", "c")), (Some(old), Some(new), Some(new)));
}

#[test]
fn the_conflicts_of_a_merge_are_listed_and_a_value_is_chosen() {
    use openecraft_core::properties::{get, put, Object};
    let mut s = demo_session();
    for (tag, note) in [("-K1", "one"), ("-Q1", "two")] {
        put(s.project_mut().unwrap(), &Object::Device(tag.into()), "device.note", note);
    }
    let before = s.project().unwrap().to_json();
    let found = run(&mut s, "list_merge_conflicts", json!({ "tag": "-K1", "into": "-Q1" })).unwrap();
    assert_eq!(s.project().unwrap().to_json(), before);
    assert_eq!(found["problem"], Value::Null);
    let note = found["conflicts"].as_array().unwrap().iter().find(|c| c["key"] == "device.note").unwrap();
    assert_eq!((&note["kind"], &note["kept"], &note["dropped"]), (&json!("value"), &json!("two"), &json!("one")));
    for args in [json!({ "tag": "-K1", "into": "-K1" }), json!({ "tag": "-K1", "into": "-NOT-THERE" })] {
        assert!(run(&mut s, "list_merge_conflicts", args.clone()).is_err(), "{args}");
    }
    let mut merge = |args: Value| {
        let mut all = json!({ "tag": "-K1", "new_tag": "-Q1" });
        all.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        run(&mut s, "rename_device", all)
    };
    assert!(merge(json!({ "take": ["device.note"] })).is_err(), "take needs merge");
    assert!(merge(json!({ "merge": true, "take": ["device.asset"] })).is_err(), "no conflict");
    assert!(merge(json!({ "merge": true, "take": "device.note" })).is_err(), "no list");
    merge(json!({ "merge": true, "take": ["device.note"] })).unwrap();
    assert_eq!(get(s.project().unwrap(), &Object::Device("-Q1".into()), "device.note"), "one");
}

#[test]
fn devices_that_cannot_be_merged_are_refused_and_stay_as_they_are() {
    let (mut prj, ..) = mcb();
    prj.cables.push(openecraft_core::model::Cable { id: 900, tag: "-W1".into(), ..Default::default() });
    for tag in ["-Q1", "-X1"] {
        prj.strips.insert(tag.into(), openecraft_core::model::StripData { spares: 1, ..Default::default() });
    }
    prj.pages[0].symbols.push(openecraft_core::model::SymbolInst { id: 901, sym: "terminal".into(), tag: "-X1".into(), label: "1".into(), pos: p_at(200.0), ..Default::default() });
    prj.normalize();
    for new in ["-W1", "-X1"] {
        let mut s = with_project(prj.clone());
        assert!(run(&mut s, "rename_device", json!({ "tag": "-Q1", "new_tag": new, "merge": true })).is_err(), "{new}");
        assert_eq!(s.project().unwrap().to_json(), prj.to_json(), "{new}");
    }
    let mut locked = prj.clone();
    locked.pages[7].locked = true;
    locked.strips.remove("-Q1");
    assert!(run(&mut with_project(locked), "rename_device", json!({ "tag": "-Q1", "new_tag": "-X1", "merge": true })).is_err(), "a released page");
}

fn p_at(x: f32) -> openecraft_core::geom::P {
    p(x, 100.0)
}

#[test]
fn the_only_function_of_a_device_moved_to_a_free_tag_renames_the_device() {
    let (p, (prj, main, aux)) = (crate::Plugins::new(Vec::<String>::new()), mcb());
    let a = retag_step(&p, &prj, "update_symbol", json!({ "page": page_of(&prj, aux), "id": aux, "tag": "-Q2" }));
    let q2 = a.device_id("-Q2").unwrap();
    let moved = retag_step(&p, &a, "update_symbol", json!({ "page": page_of(&a, aux), "id": aux, "tag": "-Q5" }));
    assert_eq!((moved.device_id("-Q5"), moved.device_id("-Q2"), tag_of(&moved, main)), (Some(q2), None, "-Q1"));
    // The main function, now the only function of -Q1, moves to a free tag: the device is renamed and keeps its id,
    // part, panel item and bill of materials line (#1077).
    let q1 = prj.device_id("-Q1").unwrap();
    let renamed = retag_step(&p, &a, "update_symbol", json!({ "page": page_of(&a, main), "id": main, "tag": "-Q6" }));
    assert_eq!((renamed.device_id("-Q6"), renamed.device_id("-Q1"), tag_of(&renamed, main)), (Some(q1), None, "-Q6"));
    assert_eq!(part_numbers(&renamed, "-Q6"), ["5SY6316"]);
    assert_eq!(panel_tags(&renamed), ["-Q6"]);
    assert_eq!(bom_devices(&renamed, "5SY6316"), "-Q6");
    assert!(!renamed.devices.contains_key("-Q1"));
    // Both functions move to -Q7 one after the other: the main function takes the part and panel item to a new device,
    // the contact joins it and -Q1, left without a function, is deleted.
    let whole = retag_step(&p, &prj, "update_symbol", json!({ "page": page_of(&prj, main), "id": main, "tag": "-Q7" }));
    let whole = retag_step(&p, &whole, "update_symbol", json!({ "page": page_of(&whole, aux), "id": aux, "tag": "-Q7" }));
    assert_eq!((part_numbers(&whole, "-Q7"), part_numbers(&whole, "-Q1")), (vec!["5SY6316".to_string()], vec![]));
    assert_eq!(panel_tags(&whole), ["-Q7"]);
    assert_eq!(bom_devices(&whole, "5SY6316"), "-Q7");
    assert!(!whole.devices.contains_key("-Q1"));
}

#[test]
fn a_selected_part_fills_the_functions_and_brings_its_accessory_and_assembly() {
    use parts::{Component, FnKind, FunctionTemplate, Part};
    let mut s = new_session();
    let prj = s.project_mut().unwrap();
    let main = Part {
        number: "T.K1".into(),
        functions: vec![FunctionTemplate::new(FnKind::Coil, "A1 A2"), FunctionTemplate::new(FnKind::No, "13 14"), FunctionTemplate::new(FnKind::No, "23 24"), FunctionTemplate::new(FnKind::Nc, "31 32")],
        accessories: vec!["T.AUX".into()],
        components: vec![Component { number: "T.BODY".into(), quantity: 1.0 }, Component { number: "T.SCREW".into(), quantity: 4.0 }],
        ..Default::default()
    };
    let aux = Part { number: "T.AUX".into(), accessory: true, functions: vec![FunctionTemplate::new(FnKind::No, "53 54")], ..Default::default() };
    let body = Part { number: "T.BODY".into(), components: vec![Component { number: "T.SCREW".into(), quantity: 2.0 }], ..Default::default() };
    let screw = Part { number: "T.SCREW".into(), ..Default::default() };
    prj.parts.extend([main, aux, body, screw]);
    let sym = |id: u64, sym: &str, x: f32| SymbolInst { id, sym: sym.into(), tag: "-K1".into(), pos: openecraft_core::geom::p(x, 50.0), ..Default::default() };
    let id: Vec<u64> = (0..5).map(|_| prj.new_id()).collect();
    prj.pages[0].symbols.extend([sym(id[0], "coil", 10.0), sym(id[1], "no", 30.0), sym(id[2], "no", 50.0), sym(id[3], "no", 70.0)]);
    // A further placement of the second contact is not a function of its own.
    prj.pages[0].symbols.push(SymbolInst { function: id[2], ..sym(id[4], "no", 90.0) });
    prj.devices.entry("-K1".into()).or_default();

    let r = run(&mut s, "select_part", json!({ "tag": "-K1", "part": "T.K1" })).unwrap();
    let paired: Vec<(u64, String)> = r["paired"].as_array().unwrap().iter().map(|p| (p["id"].as_u64().unwrap(), p["template"]["pins"].as_str().unwrap().to_string())).collect();
    assert_eq!(paired, vec![(id[0], "A1 A2".into()), (id[1], "13 14".into()), (id[2], "23 24".into())]);
    // The third contact has no template yet, the NC template no function.
    assert_eq!(r["unpaired"], json!([{ "id": id[3] }]));
    assert_eq!(r["open"].as_array().unwrap().len(), 1);
    assert_eq!(r["open"][0]["pins"], "31 32");
    assert_eq!(r["replaced"], json!([]));
    let pins = |s: &Session, id: u64| s.project().unwrap().pages[0].symbols.iter().find(|x| x.id == id).unwrap().pins.join(" ");
    assert_eq!((pins(&s, id[0]), pins(&s, id[1]), pins(&s, id[2])), ("A1 A2".into(), "13 14".into(), "23 24".into()));
    assert!(pins(&s, id[4]).is_empty());

    // The accessory brings the template of the third contact.
    run(&mut s, "add_accessory", json!({ "tag": "-K1", "part": "T.AUX" })).unwrap();
    let prj = s.project().unwrap();
    assert_eq!(parts::attached_to(prj, None, "-K1", "T.AUX").map(|p| p.number.clone()).as_deref(), Some("T.K1"));
    let pairing = parts::pair_templates(prj, None, "-K1");
    assert!(pairing.unpaired.is_empty());
    assert_eq!(pairing.pairs.iter().find(|(f, _)| f.id == id[3]).map(|(_, t)| t.pins.as_str()), Some("53 54"));
    // The main part is an assembly: its parts, nested ones too, go into the bill of materials.
    assert_eq!(parts::assembly_components(prj, "T.K1", 1.0), vec![("T.BODY".to_string(), 1.0), ("T.SCREW".to_string(), 6.0)]);

    // Selecting another part replaces the main part in its place; an accessory cannot be selected.
    s.project_mut().unwrap().parts.push(Part { number: "T.K2".into(), functions: vec![FunctionTemplate::new(FnKind::Coil, "A1 A2")], ..Default::default() });
    run(&mut s, "select_part", json!({ "tag": "-K1", "part": "T.K2" })).unwrap();
    let numbers: Vec<&str> = s.project().unwrap().devices["-K1"].parts.iter().map(|r| r.number.as_str()).collect();
    assert_eq!(numbers, vec!["T.K2", "T.AUX"]);
    assert!(run(&mut s, "select_part", json!({ "tag": "-K1", "part": "T.AUX" })).is_err());
    assert!(run(&mut s, "select_part", json!({ "tag": "-K1", "part": "NO.SUCH" })).is_err());

    // Replacing a part swaps that one only; a part the device does not have is refused.
    run(&mut s, "replace_part", json!({ "tag": "-K1", "old": "T.K2", "part": "T.K1" })).unwrap();
    let numbers: Vec<&str> = s.project().unwrap().devices["-K1"].parts.iter().map(|r| r.number.as_str()).collect();
    assert_eq!(numbers, vec!["T.K1", "T.AUX"]);
    assert!(run(&mut s, "replace_part", json!({ "tag": "-K1", "old": "T.K2", "part": "T.K1" })).is_err());
    assert!(run(&mut s, "replace_part", json!({ "tag": "-K9", "old": "T.K1", "part": "T.K2" })).is_err());
}

/// Roadmap 2.22, done-when, on the rows of the part references: a device refers to a main part
/// with a required accessory and an assembly, and their function templates fill its functions.
/// A function keeps its template; an open one is placed with `place_open_template`.
#[test]
fn a_main_part_with_its_required_accessory_and_assembly_fills_the_functions_by_their_templates() {
    use parts::{Component, FnKind, FunctionTemplate, Part, PartRole};
    let mut s = new_session();
    let prj = s.project_mut().unwrap();
    let main = Part {
        number: "T.K1".into(),
        functions: vec![FunctionTemplate::new(FnKind::Coil, "A1 A2"), FunctionTemplate::new(FnKind::No, "13 14"), FunctionTemplate::new(FnKind::Nc, "21 22")],
        accessories: vec!["T.AUX".into()],
        required_accessories: vec!["T.AUX".into()],
        components: vec![Component { number: "T.BODY".into(), quantity: 1.0 }],
        ..Default::default()
    };
    let aux = Part { number: "T.AUX".into(), accessory: true, fits: vec!["T.K1".into()], functions: vec![FunctionTemplate::new(FnKind::No, "53 54")], ..Default::default() };
    let body = Part { number: "T.BODY".into(), components: vec![Component { number: "T.SCREW".into(), quantity: 2.0 }], ..Default::default() };
    prj.parts.extend([main, aux, body, Part { number: "T.SCREW".into(), ..Default::default() }]);
    let sym = |id: u64, sym: &str, x: f32| SymbolInst { id, sym: sym.into(), tag: "-K1".into(), pos: openecraft_core::geom::p(x, 50.0), ..Default::default() };
    let id: Vec<u64> = (0..3).map(|_| prj.new_id()).collect();
    prj.pages[0].symbols.extend([sym(id[0], "coil", 10.0), sym(id[1], "no", 30.0), sym(id[2], "no", 50.0)]);
    let page = prj.pages[0].name.clone();

    let r = run(&mut s, "select_part", json!({ "tag": "-K1", "part": "T.K1" })).unwrap();
    assert_eq!(r["accessories"], json!(["T.AUX"]));
    let prj = s.project().unwrap();
    let rows = &prj.devices["-K1"].parts;
    let roles: Vec<(&str, PartRole)> = rows.iter().map(|r| (r.number.as_str(), r.role)).collect();
    assert_eq!(roles, [("T.K1", PartRole::Main), ("T.AUX", PartRole::Accessory)]);
    assert_eq!(rows[1].accessory_of, rows[0].id);
    // The templates of the main part and of its accessory fill the functions, which keep them.
    let pins = |prj: &Project, id: u64| prj.pages[0].symbols.iter().find(|x| x.id == id).map(|x| (x.pins.join(" "), x.template)).unwrap();
    assert_eq!([pins(prj, id[0]), pins(prj, id[1]), pins(prj, id[2])], [("A1 A2".into(), 1), ("13 14".into(), 2), ("53 54".into(), 4)]);
    // The assembly goes into the bill of parts with its components.
    let bill: Vec<(String, f32, usize)> = openecraft_core::bill::bill_of_parts(prj, &Index::build(prj), openecraft_core::bill::Scope::Project).into_iter().map(|r| (r.part, r.quantity, r.within.len())).collect();
    assert_eq!(bill, [("T.K1".into(), 1.0, 0), ("T.BODY".into(), 1.0, 1), ("T.SCREW".into(), 2.0, 2), ("T.AUX".into(), 1.0, 0)]);

    // The accessory's contact moved before the main part's keeps its template, though it has no designations now.
    let prj = s.project_mut().unwrap();
    for x in prj.pages[0].symbols.iter_mut().filter(|x| x.id == id[2]) {
        (x.pos.x, x.pins) = (20.0, Vec::new());
    }
    let pairing = parts::pair_templates(prj, None, "-K1");
    assert_eq!(pairing.pairs.iter().find(|(f, _)| f.id == id[2]).map(|(_, t)| t.pins.as_str()), Some("53 54"));
    assert_eq!(run(&mut s, "unpaired_functions", json!({ "tag": "-K1" })).unwrap(), json!([]));
    assert_eq!(run(&mut s, "open_templates", json!({ "tag": "-K1" })).unwrap(), json!([{ "template": 3, "kind": "Nc", "pins": "21 22" }]));

    // The open NC template is placed as a function of its own that keeps it.
    let r = run(&mut s, "place_open_template", json!({ "tag": "-K1", "page": page, "x": 70.0, "y": 50.0 })).unwrap();
    assert_eq!((r["template"].clone(), r["open"].clone(), r["tag"].clone()), (json!(3), json!([]), json!("-K1")));
    let prj = s.project().unwrap();
    let placed = prj.pages[0].symbols.iter().find(|x| Some(x.id) == r["id"].as_u64()).unwrap();
    assert_eq!((placed.pins.join(" "), placed.template), ("21 22".to_string(), 3));
    assert!(parts::pair_templates(prj, None, "-K1").open.is_empty());
    assert!(prj.file_format() >= openecraft_core::model::DATED_FORMAT);
    assert!(run(&mut s, "place_open_template", json!({ "tag": "-K1", "page": page, "x": 90.0, "y": 50.0 })).is_err(), "no template is open any more");
}

/// Roadmap 2.22: the queries of the open templates only read (no step, no start of a revision,
/// offered in the assistant's ask mode); the three commands are typed.
#[test]
fn the_template_queries_only_read_and_the_template_commands_are_typed() {
    let p = crate::Plugins::new(Vec::<String>::new());
    for n in ["open_templates", "unpaired_functions", "place_open_template"] {
        assert!(crate::builtin::TYPED.contains(&n) && p.command(n).unwrap().ctx.is_some(), "{n}");
    }
    for n in ["open_templates", "unpaired_functions"] {
        assert_eq!(crate::builtin::effect(n), crate::Effect::Read, "{n}");
    }
    assert_eq!(crate::builtin::effect("place_open_template"), crate::Effect::Change);
}

/// Roadmap 2.22: on a page with a location a short tag names another device (`+MP-K1`), which
/// would keep a template of the parts of `-K1`; the open template is not placed there.
#[test]
fn an_open_template_is_not_placed_as_a_function_of_another_device() {
    use parts::{FnKind, FunctionTemplate, Part, PartRef};
    let mut s = new_session();
    let prj = s.project_mut().unwrap();
    prj.parts.push(Part { number: "T.K1".into(), functions: vec![FunctionTemplate::new(FnKind::Nc, "21 22")], ..Default::default() });
    prj.devices.entry("-K1".into()).or_default().parts.push(PartRef { number: "T.K1".into(), count: 1, total: false, ..Default::default() });
    let page = prj.pages[0].name.clone();
    run(&mut s, "set_page", json!({ "page": page, "location": "MP" })).unwrap();
    let before = s.project().unwrap().to_json();
    assert!(run(&mut s, "place_open_template", json!({ "tag": "-K1", "page": page, "x": 70.0, "y": 50.0 })).is_err());
    assert_eq!(s.project().unwrap().to_json(), before);
}

/// Roadmap 2.22, decision 9: required accessories come with a selected part unless the project
/// setting says not to; `add_accessories` adds those still missing.
#[test]
fn a_selected_part_brings_its_required_accessories_and_the_setting_turns_this_off() {
    use parts::Part;
    let mut s = new_session();
    let prj = s.project_mut().unwrap();
    prj.parts.push(Part { number: "T.K1".into(), accessories: vec!["T.AUX".into()], required_accessories: vec!["T.AUX".into()], ..Default::default() });
    prj.parts.push(Part { number: "T.AUX".into(), accessory: true, fits: vec!["T.K1".into()], ..Default::default() });
    for tag in ["-K1", "-K2"] {
        let id = prj.new_id();
        prj.pages[0].symbols.push(SymbolInst { id, sym: "coil".into(), tag: tag.into(), ..Default::default() });
    }
    let r = run(&mut s, "select_part", json!({ "tag": "-K1", "part": "T.K1" })).unwrap();
    assert_eq!(r["accessories"], json!(["T.AUX"]));
    let rows = &s.project().unwrap().devices["-K1"].parts;
    assert_eq!((rows[1].role, rows[1].accessory_of), (parts::PartRole::Accessory, rows[0].id));

    run(&mut s, "set_setting", json!({ "key": "skip_required_accessories", "value": "true" })).unwrap();
    let r = run(&mut s, "select_part", json!({ "tag": "-K2", "part": "T.K1" })).unwrap();
    assert_eq!(r["accessories"], json!([]));
    assert_eq!(s.project().unwrap().devices["-K2"].parts.len(), 1);
    let r = run(&mut s, "add_accessories", json!({ "tag": "-K2" })).unwrap();
    assert_eq!(r["added"], json!(["T.AUX"]));
    assert_eq!(run(&mut s, "add_accessories", json!({ "tag": "-K2" })).unwrap()["added"], json!([]));
    assert!(run(&mut s, "add_accessories", json!({ "tag": "-K9" })).is_err());
}

/// Issue #748: one 24-channel KNX switch actuator is drawn as an overview with its bus connection
/// and channel by channel on the circuit pages. Every channel keeps the template it was placed
/// from with its designations and its name, refers to the overview and the overview to all
/// channels; the bill of materials counts the actuator once; a renamed device keeps all of it;
/// a channel placed once too often is found.
#[test]
fn a_24_channel_knx_actuator_spans_pages_as_one_device_and_is_counted_once() {
    let mut s = new_session();
    let prj = s.project_mut().unwrap();
    for name in ["2", "3", "4"] {
        let id = prj.new_id();
        prj.pages.push(openecraft_core::model::Page::new(id, name, "", openecraft_core::model::PageKind::Schematic));
    }
    let main = run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "box1", "tag": "-K1", "x": 40, "y": 40 })).unwrap()["id"].as_u64().unwrap();
    run(&mut s, "select_part", json!({ "tag": "-K1", "part": "GEN.KNX-SA-24-16A" })).unwrap();
    let open = run(&mut s, "open_templates", json!({ "tag": "-K1" })).unwrap();
    assert_eq!(open.as_array().unwrap().len(), 24);
    assert_eq!(open[0], json!({ "template": 2, "kind": "No", "pins": "1 2", "description": "Channel A" }));
    let mut channels = Vec::new();
    for (i, page) in ["2", "3", "4"].iter().flat_map(|p| std::iter::repeat_n(*p, 8)).enumerate() {
        let r = run(&mut s, "place_open_template", json!({ "tag": "-K1", "page": page, "x": 20 + 40 * (i % 8), "y": 60 })).unwrap();
        channels.push(r["id"].as_u64().unwrap());
    }
    assert_eq!(run(&mut s, "open_templates", json!({ "tag": "-K1" })).unwrap(), json!([]));
    let prj = s.project().unwrap();
    let symbol = |prj: &Project, id: u64| prj.pages.iter().flat_map(|p| &p.symbols).find(|x| x.id == id).cloned().unwrap();
    let x = symbol(prj, channels[23]);
    assert_eq!((x.pins.join(" "), x.function_text.as_str(), x.template), ("47 48".to_string(), "Channel X", 25));
    assert_eq!(symbol(prj, main).pins.join(" "), "KNX+ KNX-");
    let bill = openecraft_core::bill::bill_of_parts(prj, &Index::build(prj), openecraft_core::bill::Scope::Project);
    assert_eq!(bill.iter().filter(|r| r.part == "GEN.KNX-SA-24-16A").map(|r| r.quantity).collect::<Vec<_>>(), [1.0]);

    // Renamed, the device keeps its channels and their references.
    run(&mut s, "rename_device", json!({ "tag": "-K1", "new_tag": "-K5" })).unwrap();
    let refs = |s: &mut crate::builtin::testing::Session, id: u64| run(s, "list_cross_references", json!({ "id": id })).unwrap()[0]["references"].as_array().unwrap().clone();
    let to_main = refs(&mut s, channels[12]);
    assert_eq!((to_main.len(), to_main[0]["page"].clone(), to_main[0]["id"].as_u64()), (1, json!("1"), Some(main)));
    assert_eq!(refs(&mut s, main).len(), 24);
    let prj = s.project().unwrap();
    let m = symbol(prj, channels[12]);
    assert_eq!((m.tag.as_str(), m.function_text.as_str(), m.pins.join(" ")), ("-K5", "Channel M", "25 26".to_string()));
    let knx = run(&mut s, "list_knx_devices", json!({})).unwrap();
    assert_eq!((knx[0]["tag"].clone(), knx[0]["functions_placed"].clone(), knx[0]["functions"].clone()), (json!("-K5"), json!(25), json!(25)));

    // A 25th channel is one more than the actuator has.
    let extra = run(&mut s, "place_symbol", json!({ "page": "4", "symbol": "no", "tag": "-K5", "x": 20, "y": 120 })).unwrap()["id"].as_u64().unwrap();
    assert_eq!(run(&mut s, "unpaired_functions", json!({ "tag": "-K5" })).unwrap(), json!([{ "id": extra }]));
}

/// Roadmap 4.4: a base with two variants chosen by the location of the device.
fn ruled() -> Session {
    use openecraft_core::parts::Part;
    let mut s = new_session();
    let variant = |n: &str, rule: &str| Part { number: n.into(), variant_of: "T.K".into(), variant: n.into(), variant_rule: rule.into(), ..Default::default() };
    let prj = s.project_mut().unwrap();
    prj.parts.extend([Part { number: "T.K".into(), description: "Contactor".into(), price: 5.0, ..Default::default() }, variant("T.K-A", "device.location = \"A1\""), variant("T.K-B", "device.location = \"B1\""), variant("T.K-H", "")]);
    for (tag, x) in [("+A1-K1", 10.0), ("+C1-K2", 50.0)] {
        let id = prj.new_id();
        prj.pages[0].symbols.push(SymbolInst { id, sym: "coil".into(), tag: tag.into(), pos: openecraft_core::geom::p(x, 50.0), ..Default::default() });
    }
    s
}

fn main_of(s: &Session, tag: &str) -> String {
    s.project().unwrap().devices[tag].parts[0].number.clone()
}

#[test]
fn two_devices_exchange_their_tags_with_all_that_is_theirs() {
    let mut s = demo_session();
    let of = |s: &Session, tag: &str| {
        let prj = s.project().unwrap();
        let mut ids: Vec<u64> = prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| s.tag == tag).map(|s| s.id).collect();
        ids.extend(prj.layout.enclosures.iter().flat_map(|e| &e.items).filter(|i| i.tag == tag).map(|i| i.id));
        let parts: Vec<String> = prj.devices.get(tag).map(|d| d.parts.iter().map(|p| p.number.clone()).collect()).unwrap_or_default();
        (prj.device_id(tag), ids, parts)
    };
    let before = (of(&s, "-K1"), of(&s, "-Q1"));
    assert!(before.0 != before.1 && !before.0.1.is_empty() && !before.1.1.is_empty());
    run(&mut s, "exchange_device_tags", json!({ "tag": "-K1", "other": "-Q1" })).unwrap();
    assert_eq!((of(&s, "-Q1"), of(&s, "-K1")), before);
    let tags = s.project().unwrap().all_tags();
    assert!(!tags.iter().any(|t| t.contains('_')), "no tag of the way there is left: {tags:?}");
    run(&mut s, "exchange_device_tags", json!({ "tag": "-Q1", "other": "-K1" })).unwrap();
    assert_eq!((of(&s, "-K1"), of(&s, "-Q1")), before);
    let cable = s.project().unwrap().cables[0].tag.clone();
    for other in ["-K1", "-NOT-THERE", cable.as_str()] {
        assert!(run(&mut s, "exchange_device_tags", json!({ "tag": "-K1", "other": other })).is_err(), "{other}");
    }
    assert_eq!((of(&s, "-K1"), of(&s, "-Q1")), before);
    // A released page of either refuses it.
    let page = s.project().unwrap().pages.iter().position(|p| p.symbols.iter().any(|s| s.tag == "-Q1")).unwrap();
    s.project_mut().unwrap().pages[page].locked = true;
    assert!(run(&mut s, "exchange_device_tags", json!({ "tag": "-K1", "other": "-Q1" })).is_err());
}

#[test]
fn selecting_a_base_takes_the_variant_whose_rule_holds() {
    let mut s = ruled();
    let r = run(&mut s, "select_part", json!({ "tag": "+A1-K1", "part": "T.K" })).unwrap();
    assert_eq!((r["part"].as_str(), main_of(&s, "+A1-K1").as_str()), (Some("T.K-A"), "T.K-A"));
    run(&mut s, "select_part", json!({ "tag": "+C1-K2", "part": "T.K" })).unwrap();
    assert_eq!(main_of(&s, "+C1-K2"), "T.K", "no rule holds");
    run(&mut s, "select_part", json!({ "tag": "+C1-K2", "part": "T.K-B" })).unwrap();
    assert_eq!(main_of(&s, "+C1-K2"), "T.K-B", "a variant that was asked for itself");
    // Two rules that hold, and one that cannot be read, are refused with the variants named.
    run(&mut s, "set_part_data", json!({ "part": "T.K-B", "variant_rule": "device.location = \"A1\"" })).unwrap();
    let e = run(&mut s, "select_part", json!({ "tag": "+A1-K1", "part": "T.K" })).unwrap_err();
    assert!(e.contains("T.K-A") && e.contains("T.K-B"), "{e}");
    assert!(run(&mut s, "set_part_data", json!({ "part": "T.K-B", "variant_rule": "device.location = " })).is_err());
    assert!(run(&mut s, "set_part_data", json!({ "part": "T.K", "variant_rule": "true" })).is_err(), "no variant");
}

#[test]
fn select_variants_follows_the_rules_and_keeps_what_was_chosen_by_hand() {
    let mut s = ruled();
    for (tag, part) in [("+A1-K1", "T.K-B"), ("+C1-K2", "T.K-H")] {
        run(&mut s, "select_part", json!({ "tag": tag, "part": part })).unwrap();
    }
    let id = s.project().unwrap().devices["+A1-K1"].parts[0].id;
    let r = run(&mut s, "select_variants", json!({})).unwrap();
    assert_eq!(r, json!({ "changed": [{ "tag": "+A1-K1", "old": "T.K-B", "part": "T.K-A" }], "problems": [] }));
    assert_eq!((main_of(&s, "+A1-K1").as_str(), main_of(&s, "+C1-K2").as_str()), ("T.K-A", "T.K-H"));
    assert_eq!(s.project().unwrap().devices["+A1-K1"].parts[0].id, id);
    // Its rule holds no longer: the base again.
    run(&mut s, "set_part_data", json!({ "part": "T.K-A", "variant_rule": "false" })).unwrap();
    run(&mut s, "select_variants", json!({ "tag": "+A1-K1" })).unwrap();
    assert_eq!(main_of(&s, "+A1-K1"), "T.K");
}

#[test]
fn part_data_is_set_per_language_and_currency() {
    let mut s = ruled();
    run(&mut s, "set_part_data", json!({ "part": "T.K", "language": "DE", "description": "Schütz", "currency": "chf", "price": 6.5, "price_unit": 10 })).unwrap();
    let prj = s.project_mut().unwrap();
    let p = prj.parts.iter().find(|p| p.number == "T.K").unwrap();
    assert_eq!((p.description.as_str(), p.description_in("de"), p.price), ("Contactor", "Schütz", 5.0));
    assert_eq!(p.price_in("CHF").map(|l| (l.price, l.price_unit)), Some((6.5, 10)));
    prj.languages.source = "de".into();
    prj.info.properties.insert(openecraft_core::settings::PART_CURRENCY.into(), "CHF".into());
    let shown = openecraft_core::parts::shown_part(prj, "T.K").unwrap();
    assert_eq!((shown.description.as_str(), shown.price, shown.currency.as_str()), ("Schütz", 6.5, "CHF"));
    assert!(run(&mut s, "set_part_data", json!({ "part": "T.K", "currency": "USD", "price_unit": 5 })).is_err());
    run(&mut s, "set_part_data", json!({ "part": "T.K", "language": "de", "description": "", "currency": "CHF", "price": 0 })).unwrap();
    let p = s.project().unwrap().parts.iter().find(|p| p.number == "T.K").unwrap();
    assert!(p.descriptions.is_empty() && p.prices.is_empty());
}

#[test]
fn the_part_data_commands_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, mut prj) = setup();
    let row = prj.devices["-K1"].parts[0].clone();
    let base = prj.parts.iter().find(|q| q.number == row.number).unwrap().clone();
    prj.parts.push(openecraft_core::parts::Part { number: "T.V".into(), variant_of: base.number.clone(), variant: "V".into(), variant_rule: "true".into(), ..base });
    step(&p, &prj, "set_part_data", json!({ "part": row.number, "language": "de", "description": "Schütz" }), true, &[]);
    let after = step(&p, &prj, "select_variants", json!({ "tag": "-K1" }), true, &[]);
    assert_eq!(after.devices["-K1"].parts[0].number, "T.V");
}

/// Roadmap F13.4: a placed part brings its required accessories in the same undo step and names the optional ones;
/// a shared list is made and edited by commands.
#[test]
fn a_placed_part_brings_its_required_accessories_and_offers_the_others() {
    use parts::{FnKind, FunctionTemplate, Part};
    let mut s = new_session();
    let prj = s.project_mut().unwrap();
    prj.parts.push(Part { number: "T.K1".into(), functions: vec![FunctionTemplate::new(FnKind::Coil, "A1 A2")], ..Default::default() });
    prj.parts.extend(["T.A", "T.B", "T.C"].map(|n| Part { number: n.into(), accessory: true, ..Default::default() }));
    let page = prj.pages[0].name.clone();
    let list = run(&mut s, "set_accessory_list", json!({ "name": "Contacts", "parts": ["T.A", { "part": "T.B", "count": 2 }], "complete": true })).unwrap()["list"].clone();
    run(&mut s, "set_part_accessory", json!({ "part": "T.K1", "accessory": list, "required": true })).unwrap();
    run(&mut s, "set_part_accessory", json!({ "part": "T.K1", "accessory": "T.C" })).unwrap();
    assert!(run(&mut s, "set_part_accessory", json!({ "part": "T.A", "accessory": "T.C" })).is_err());
    assert!(run(&mut s, "set_accessory_list", json!({ "list": list, "parts": [{ "count": 2 }] })).is_err());
    let lists = run(&mut s, "list_accessory_lists", json!({})).unwrap();
    assert_eq!(lists, json!([{ "list": list, "name": "Contacts", "complete": true, "parts": [{ "part": "T.A", "count": 1 }, { "part": "T.B", "count": 2 }], "used_by": ["T.K1"] }]));

    let r = run(&mut s, "place_part", json!({ "page": page, "part": "T.K1", "x": 60, "y": 60 })).unwrap();
    assert_eq!(r["accessories"], json!(["T.A", "T.B"]));
    let offered = r["offered_accessories"].as_array().unwrap();
    assert_eq!((offered.len(), &offered[0]["accessory"]["number"], &offered[0]["required"]), (1, &json!("T.C"), &json!(false)));
    let tag = r["tag"].as_str().unwrap().to_string();
    assert_eq!(s.project().unwrap().devices[&tag].parts.iter().map(|r| r.count).collect::<Vec<_>>(), [1, 1, 2]);

    run(&mut s, "remove_part_accessory", json!({ "part": "T.K1", "accessory": list })).unwrap();
    assert_eq!(s.project().unwrap().devices[&tag].parts.len(), 3, "the device keeps its accessories");
}

/// Roadmap F13.4: each command is one step of typed ops, and undo takes the placed device with its accessories back.
#[test]
fn the_accessory_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::Chain;
    use parts::{FnKind, FunctionTemplate, Part};
    let mut prj = openecraft_core::sample::demo_project();
    prj.parts.push(Part { number: "T.K1".into(), functions: vec![FunctionTemplate::new(FnKind::Coil, "A1 A2")], ..Default::default() });
    prj.parts.extend(["T.A", "T.B"].map(|n| Part { number: n.into(), accessory: true, ..Default::default() }));
    let mut c = Chain::new(prj);
    c.step("set_accessory_list", json!({ "name": "Contacts", "parts": ["T.A"] }));
    let list = c.prj.parts.iter().find(|p| p.is_accessory_list()).unwrap().number.clone();
    c.step("set_accessory_list", json!({ "list": list, "complete": true }));
    c.step("set_part_accessory", json!({ "part": "T.K1", "accessory": list, "required": true }));
    let had: Vec<String> = c.prj.devices.keys().cloned().collect();
    c.step("place_part", json!({ "page": "2", "part": "T.K1", "x": 60, "y": 60 }));
    let tag = c.prj.devices.keys().find(|t| !had.contains(t)).unwrap().clone();
    assert_eq!(c.prj.devices[&tag].parts.iter().map(|r| r.number.as_str()).collect::<Vec<_>>(), ["T.K1", "T.A"]);
    c.step("set_accessory_list", json!({ "list": list, "parts": ["T.A", "T.B"] }));
    c.step("add_accessory", json!({ "tag": tag, "part": list }));
    assert_eq!(c.prj.devices[&tag].parts.last().unwrap().number, "T.B");
    c.step("remove_part_accessory", json!({ "part": "T.K1", "accessory": list }));
}

#[test]
fn devices_are_created_listed_placed_and_deleted_without_a_symbol() {
    let mut s = demo_session();
    let made = run(&mut s, "create_devices", json!({ "tag": "-P90", "count": 2, "part": "GEN.LMP-GN-24", "description": "Ready" })).unwrap();
    assert_eq!(made["created"], json!(["-P90", "-P91"]));
    let find = |s: &mut Session, tag: &str| run(s, "list_unplaced_devices", json!({})).unwrap().as_array().unwrap().iter().find(|d| d["tag"] == tag).cloned();
    let p90 = find(&mut s, "-P90").unwrap();
    assert_eq!((&p90["description"], &p90["parts"][0]["number"]), (&json!("Ready"), &json!("GEN.LMP-GN-24")));
    // The device has its part before it is placed; its function takes the template.
    let page = s.project().unwrap().pages.iter().find(|p| p.is_editable() && p.symbols.iter().any(|s| s.tag == "-K1")).unwrap().name.clone();
    run(&mut s, "place_open_template", json!({ "tag": "-P90", "page": page, "x": 400.0, "y": 280.0 })).unwrap();
    assert!(find(&mut s, "-P90").is_none(), "placed");
    // Issue #1848: a device whose part has no function templates is found too, and a part can be chosen for it.
    run(&mut s, "create_devices", json!({ "tag": "-Q95" })).unwrap();
    assert!(find(&mut s, "-Q95").is_some());
    run(&mut s, "select_part", json!({ "tag": "-Q95", "part": "GEN.LMP-GN-24" })).unwrap();
    assert_eq!(find(&mut s, "-Q95").unwrap()["parts"][0]["number"], "GEN.LMP-GN-24");
    run(&mut s, "delete_device", json!({ "tag": "-Q95" })).unwrap();
    assert!(find(&mut s, "-Q95").is_none());
    // Without a tag: the letters of the part's symbol, in the structure given.
    let made = run(&mut s, "create_devices", json!({ "part": "GEN.LMP-GN-24", "structure": "=B7" })).unwrap();
    assert_eq!(made["created"], json!(["=B7-P1"]));
    for args in [json!({ "tag": "-P91" }), json!({ "tag": "-K90", "structure": "=B7" }), json!({ "tag": "-K90", "part": "NO.SUCH" }), json!({ "tag": "-K90", "count": 0 })] {
        assert!(run(&mut s, "create_devices", args.clone()).is_err(), "{args}");
    }
}

#[test]
fn devices_only_their_data_is_left_of_are_listed_until_deleted() {
    use openecraft_core::model::DeviceData;
    let mut s = demo_session();
    let tags = |s: &mut Session| run(s, "list_unplaced_devices", json!({})).unwrap().as_array().unwrap().iter().map(|d| d["tag"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let before = tags(&mut s);
    // A record without a part: neither the check nor list_unplaced knows it.
    s.project_mut().unwrap().devices.insert("-Q95".into(), DeviceData { description: "Pump".into(), ..Default::default() });
    let mut with = before.clone();
    with.push("-Q95".into());
    let listed = tags(&mut s);
    assert_eq!(listed.iter().collect::<std::collections::BTreeSet<_>>(), with.iter().collect());
    run(&mut s, "delete_device", json!({ "tag": "-Q95" })).unwrap();
    assert_eq!(tags(&mut s), before);
    // A device of the plant layout has its place there.
    let prj = s.project_mut().unwrap();
    prj.devices.insert("-Q96".into(), DeviceData { description: "Fan".into(), ..Default::default() });
    prj.field.places.push(openecraft_core::model::field::Place { tag: "-Q96".into(), ..Default::default() });
    assert_eq!(tags(&mut s), before);
}

/// F25.8: a device placed without a tag gets it from the offline run, each command being one undo step.
#[test]
fn a_device_placed_without_a_tag_is_numbered_later() {
    use crate::builtin::step_testing::{refused, setup, step};
    let (p, _) = setup();
    let prj = Project::new_default();
    let page = prj.pages[0].id;
    refused(&p, &prj, "device_tags", json!({ "insertion": "never" }));
    let prj = step(&p, &prj, "device_tags", json!({ "insertion": "empty" }), true, &[]);
    let prj = step(&p, &prj, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": 80, "y": 40 }), true, &[page]);
    assert_eq!(prj.pages[0].symbols[0].tag, "");
    let prj = step(&p, &prj, "renumber_devices", json!({ "untagged": true }), true, &[page]);
    assert_eq!(prj.pages[0].symbols[0].tag, "-K1");
}

/// F25.8: copies without a choice of their own follow the project, one given goes before it.
#[test]
fn copies_follow_the_paste_setting_of_the_project() {
    use crate::builtin::step_testing::{refused, setup, step};
    let (p, _) = setup();
    let prj = Project::new_default();
    let page = prj.pages[0].id;
    let mut prj = step(&p, &prj, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": 80, "y": 40 }), true, &[page]);
    let id = prj.pages[0].symbols[0].id;
    refused(&p, &prj, "device_tags", json!({ "paste": "other" }));
    assert!(!serde_json::to_string(&prj.device_tags).unwrap().contains("paste"), "the default is not stored");
    let copy = json!({ "page": "1", "ids": [id], "dx": 0, "dy": 40 });
    let last = |prj: &Project| prj.pages[0].symbols.last().unwrap().tag.clone();
    for (paste, tag) in [("keep", "-K1"), ("later", "-K1?"), ("new", "-K2")] {
        prj = step(&p, &prj, "device_tags", json!({ "paste": paste }), true, &[]);
        assert_eq!(last(&step(&p, &prj, "copy_items", copy.clone(), true, &[page])), tag);
        let mut given = copy.clone();
        given["tags"] = json!("new");
        assert_eq!(last(&step(&p, &prj, "copy_items", given, true, &[page])), "-K2", "{paste}: the choice given goes first");
    }
}

/// F25.8: the automatic numbering is switched off for groups of devices.
#[test]
fn groups_of_devices_are_left_out_of_the_automatic_numbering() {
    use crate::builtin::step_testing::{refused, setup, step};
    let (p, _) = setup();
    let prj = Project::new_default();
    let page = prj.pages[0].id;
    let place = |prj: &Project, symbol: &str, x: i32| step(&p, prj, "place_symbol", json!({ "page": "1", "symbol": symbol, "x": x, "y": 40 }), true, &[page]);
    let last = |prj: &Project| prj.pages[0].symbols.last().unwrap().tag.clone();
    let prj = place(&prj, "coil", 80);
    let id = prj.pages[0].symbols[0].id;
    refused(&p, &prj, "device_tags", json!({ "not_numbered": "general, other" }));
    assert!(!serde_json::to_string(&prj.device_tags).unwrap().contains("not_numbered"), "the default is not stored");
    let off = step(&p, &prj, "device_tags", json!({ "not_numbered": "plugs, general" }), true, &[]);
    assert_eq!(last(&place(&off, "coil", 160)), "-K1?");
    assert_eq!(last(&place(&off, "term", 160)), "-X1");
    let copy = json!({ "page": "1", "ids": [id], "dx": 0, "dy": 40 });
    assert_eq!(last(&step(&p, &off, "copy_items", copy.clone(), true, &[page])), "-K1");
    let mut given = copy;
    given["tags"] = json!("new");
    assert_eq!(last(&step(&p, &off, "copy_items", given, true, &[page])), "-K2", "the choice given goes first");
    let on = step(&p, &off, "device_tags", json!({ "not_numbered": "" }), true, &[]);
    assert_eq!(last(&place(&on, "coil", 160)), "-K2");
}

#[test]
fn a_copy_counts_the_number_before_the_letters_by_the_setting() {
    use crate::builtin::step_testing::{setup, step};
    let (p, _) = setup();
    let prj = Project::new_default();
    let page = prj.pages[0].id;
    let prj = step(&p, &prj, "place_symbol", json!({ "page": "1", "symbol": "coil", "tag": "-2K5", "x": 80, "y": 40 }), true, &[page]);
    let copy = json!({ "page": "1", "ids": [prj.pages[0].symbols[0].id], "dx": 0, "dy": 40 });
    let last = |prj: &Project| prj.pages[0].symbols.last().unwrap().tag.clone();
    assert_eq!(last(&step(&p, &prj, "copy_items", copy.clone(), true, &[page])), "-K2");
    assert!(!serde_json::to_string(&prj.device_tags).unwrap().contains("paste_prefix"), "the default is not stored");
    let on = step(&p, &prj, "device_tags", json!({ "paste_prefix": true }), true, &[]);
    let back: openecraft_core::allocation::DeviceTags = serde_json::from_str(&serde_json::to_string(&on.device_tags).unwrap()).unwrap();
    assert!(back.paste_prefix, "read back");
    assert_eq!(last(&step(&p, &on, "copy_items", copy, true, &[page])), "-3K5");
}

#[test]
fn a_part_brings_its_schematic_and_3d_macros_and_snaps_by_its_mounting_points() {
    use crate::builtin::step_testing::{setup, step};
    use openecraft_core::macros::Macro;
    use openecraft_core::ops::Clip;
    use openecraft_core::panel::{ItemKind, PanelItem, PanelMacro};
    let (p, mut prj) = setup();
    let part = |number: &str, w: f32, h: f32, d: f32| parts::Part { number: number.into(), width: w, height: h, depth: d, ..Default::default() };
    prj.parts.push(parts::Part { required_accessories: vec!["T.CAP".into()], ..part("T.DRIVE", 60.0, 120.0, 100.0) });
    prj.parts.push(parts::Part { accessory: true, fits: vec!["T.DRIVE".into()], ..part("T.CAP", 40.0, 30.0, 10.0) });
    prj.parts.push(part("T.CHOKE", 50.0, 80.0, 60.0));
    // The maker's macros: two symbols of a device, and the drive with a cap on it and a choke beside it.
    let symbol = |id, sym: &str, y| SymbolInst { id, sym: sym.into(), tag: "-K1".into(), pos: openecraft_core::geom::p(0.0, y), ..Default::default() };
    let m = Macro { name: "Drive".into(), clip: Clip { symbols: vec![symbol(1, "coil", 0.0), symbol(2, "no", 40.0)], ..Default::default() }, ..Default::default() };
    let item = |id, kind, part: &str, x, z, (w, h, d), on| PanelItem { id, kind, part: part.into(), x, z, w, h, d, mounted_on: on, ..Default::default() };
    let items = vec![
        item(1, ItemKind::Device, "T.DRIVE", 0.0, 0.0, (60.0, 120.0, 100.0), 0),
        item(2, ItemKind::Accessory, "T.CAP", 10.0, 100.0, (40.0, 30.0, 10.0), 1),
        item(3, ItemKind::Device, "T.CHOKE", 80.0, 0.0, (50.0, 80.0, 60.0), 0),
    ];
    prj.layout.macros.push(PanelMacro { name: "Drive 3D".into(), items, ..Default::default() });
    prj.normalize();

    // The commands of the part, each one undo step.
    let prj = step(&p, &prj, "set_part_mounting", json!({ "part": "T.DRIVE", "points": "handle foot 30/120/0; receiver front 0/0/100 60 x 120" }), true, &[]);
    let prj = step(&p, &prj, "set_part_macro", json!({ "part": "T.DRIVE", "macro": serde_json::to_string(&m).unwrap(), "panel_macro": "Drive 3D" }), true, &[]);

    // Its schematic macro is drawn on a page, for a new device with the part and its accessory.
    let page = prj.pages.iter().find(|p| p.is_editable()).unwrap().name.clone();
    let count = |prj: &Project| prj.pages.iter().map(|p| p.symbols.len()).sum::<usize>();
    let placed = step(&p, &prj, "place_part", json!({ "page": page, "part": "T.DRIVE", "x": 100, "y": 100 }), true, &[]);
    assert_eq!(count(&placed), count(&prj) + 2);
    let tag = placed.devices.iter().find(|(_, d)| d.parts.iter().any(|r| r.number == "T.DRIVE")).unwrap().0.clone();
    assert_eq!(placed.pages.iter().flat_map(|p| &p.symbols).filter(|s| s.tag == tag).count(), 2);
    assert_eq!(placed.devices[&tag].parts.iter().map(|r| r.number.as_str()).collect::<Vec<_>>(), ["T.DRIVE", "T.CAP"]);

    // Its 3D macro comes with it into the enclosure: what the device has is billed once.
    let mut s = with_project(placed);
    let e = run(&mut s, "add_enclosure", json!({ "name": "+T1", "width": 600, "height": 800, "depth": 300 })).unwrap()["name"].as_str().unwrap().to_string();
    let it = run(&mut s, "place_cabinet_device", json!({ "enclosure": e, "tag": tag, "x": 200, "y": 300 })).unwrap();
    let (id, brought) = (it["id"].as_u64().unwrap(), it["macro_items"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect::<Vec<_>>());
    let find = |s: &Session, id: u64| s.project().unwrap().layout.enclosures.iter().find_map(|e| e.item(id)).unwrap().clone();
    let (drive, cap, choke) = (find(&s, id), find(&s, brought[0]), find(&s, brought[1]));
    assert_eq!((cap.part.as_str(), cap.x - drive.x, cap.z - drive.z, cap.mounted_on, cap.bom_excluded), ("T.CAP", 10.0, 100.0, id, true));
    assert_eq!((choke.part.as_str(), choke.x - drive.x, choke.y - drive.y, choke.bom_excluded), ("T.CHOKE", 80.0, 0.0, false));
    assert!(drive.group != 0 && drive.group == cap.group && drive.group == choke.group);

    // Placing it again moves it and brings nothing twice.
    let n = s.project().unwrap().layout.enclosures.iter().map(|e| e.items.len()).sum::<usize>();
    let it = run(&mut s, "place_cabinet_device", json!({ "enclosure": e, "tag": tag, "x": 200, "y": 320 })).unwrap();
    assert!(it.get("macro_items").is_none());
    let (id, moved) = (it["id"].as_u64().unwrap(), find(&s, cap.id));
    assert_eq!((moved.mounted_on, moved.y - cap.y, find(&s, id).group), (id, 20.0, cap.group));
    assert_eq!(s.project().unwrap().layout.enclosures.iter().map(|e| e.items.len()).sum::<usize>(), n);

    // It snaps by its own handle, and takes others on its placement area.
    let plate = run(&mut s, "place_mounting_plate", json!({ "enclosure": e, "x": 50, "y": 400, "width": 200, "height": 200, "thickness": 3 })).unwrap()["id"].clone();
    let it = run(&mut s, "mount_panel_item", json!({ "enclosure": e, "id": id, "support": plate, "handle": "point:foot", "receiver": "middle" })).unwrap();
    assert_eq!((it["x"].as_f64(), it["y"].as_f64(), it["handle"].as_str()), (Some(120.0), Some(380.0), Some("point:foot")));
    let points = run(&mut s, "list_mounting_points", json!({ "enclosure": e, "id": id })).unwrap();
    assert!(points[0]["receivers"].as_array().unwrap().iter().any(|r| r["key"] == "area:front:top_left"), "{points}");
    let on = run(&mut s, "mount_panel_item", json!({ "enclosure": e, "id": choke.id, "support": id, "handle": "top_left", "receiver": "area:front:top_left" })).unwrap();
    assert_eq!((on["x"].as_f64(), on["y"].as_f64(), on["mounted_on"].as_u64()), (Some(120.0), Some(380.0), Some(id)));

    // The project keeps them, and refuses what does not fit the part.
    let prj = s.project().unwrap();
    let again = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(again.parts.iter().find(|p| p.number == "T.DRIVE"), prj.parts.iter().find(|p| p.number == "T.DRIVE"));
    let before = prj.to_json();
    for (name, bad) in [
        ("set_part_mounting", json!({ "part": "T.DRIVE", "points": "handle foot" })),
        ("set_part_mounting", json!({ "part": "T.NONE" })),
        ("set_part_macro", json!({ "part": "T.CAP2", "panel_macro": "Drive 3D" })),
        ("set_part_macro", json!({ "part": "T.DRIVE", "panel_macro": "None" })),
        ("set_part_macro", json!({ "part": "T.DRIVE", "macro": "{}" })),
    ] {
        assert!(run(&mut s, name, bad.clone()).is_err(), "{name} {bad}");
    }
    assert_eq!(s.project().unwrap().to_json(), before);
    assert!(run(&mut s, "set_part_macro", json!({ "part": "T.DRIVE" })).unwrap()["macro"].is_null());
}

#[test]
fn a_variant_keeps_what_it_inherits_when_it_gets_mounting_points() {
    let (_, mut prj) = crate::builtin::step_testing::setup();
    let mut base = parts::Part { number: "T.B".into(), description: "Base".into(), native_macro: Some(json!({ "name": "M" }).into()), ..Default::default() };
    assert!(base.mounting_data.set("Mounting points", "handle foot 1/2/3") && base.mounting_data.set("Power loss", "7"));
    prj.parts.push(base);
    prj.parts.push(parts::Part { number: "T.V".into(), variant_of: "T.B".into(), ..Default::default() });
    prj.normalize();
    let mut s = with_project(prj);
    let own = |s: &Session| s.project().unwrap().parts.iter().find(|p| p.number == "T.V").unwrap().clone();
    let before = own(&s);
    // Only shown: the points of the base, and the variant still takes them from it.
    assert_eq!(run(&mut s, "set_part_mounting", json!({ "part": "T.V" })).unwrap()["points"], "handle foot 1/2/3");
    assert_eq!(own(&s), before);
    let set = run(&mut s, "set_part_mounting", json!({ "part": "T.V", "points": "receiver top 1/1/1" })).unwrap();
    assert_eq!((set["points"].as_str(), set["handles"].as_array().unwrap().len()), (Some("receiver top 1/1/1"), 0));
    let v = own(&s);
    assert_eq!((v.description.as_str(), v.native_macro.is_none(), v.mounting_data.get("Power loss").as_deref()), ("", true, Some("7")));
    // Its own macro away, it has that of its base again.
    assert_eq!(run(&mut s, "set_part_macro", json!({ "part": "T.V" })).unwrap()["macro"], "M");
    assert_eq!(own(&s).description, "");
}

#[test]
fn a_device_placed_on_another_face_leaves_what_was_on_it() {
    let (_, mut prj) = crate::builtin::step_testing::setup();
    prj.parts.push(parts::Part { number: "T.D".into(), width: 60.0, height: 90.0, depth: 50.0, ..Default::default() });
    prj.parts.push(parts::Part { number: "T.C".into(), accessory: true, width: 10.0, height: 10.0, depth: 5.0, ..Default::default() });
    prj.devices.entry("-T9".into()).or_default().parts.push(parts::PartRef { number: "T.D".into(), count: 1, ..Default::default() });
    prj.normalize();
    let mut s = with_project(prj);
    let e = run(&mut s, "add_enclosure", json!({ "name": "+T1", "width": 600, "height": 800, "depth": 300 })).unwrap()["name"].clone();
    let at = |face: &str| json!({ "enclosure": e, "tag": "-T9", "x": 100, "y": 100, "face": face });
    let id = run(&mut s, "place_cabinet_device", at("plate")).unwrap()["id"].clone();
    let cap = run(&mut s, "place_accessory", json!({ "enclosure": e, "part": "T.C", "face": "plate", "x": 110, "y": 110 })).unwrap()["id"].as_u64().unwrap();
    run(&mut s, "mount_panel_item", json!({ "enclosure": e, "id": cap, "support": id, "handle": "middle", "receiver": "middle" })).unwrap();
    run(&mut s, "place_cabinet_device", at("door")).unwrap();
    let it = s.project().unwrap().layout.enclosures.iter().find_map(|e| e.item(cap)).unwrap().clone();
    assert_eq!((it.mounted_on, it.pair.is_empty()), (0, true));
}

#[test]
fn a_part_is_saved_in_the_project() {
    let mut s = demo_session();
    let made = run(&mut s, "save_project_part", json!({ "part": { "number": "OWN.1", "description": "First" } })).unwrap();
    assert_eq!(made, json!({ "saved": "OWN.1", "replaced": false }));
    assert_eq!(run(&mut s, "save_project_part", json!({ "part": { "number": " OWN.1 ", "description": "Second" } })).unwrap()["replaced"], true);
    let own: Vec<_> = s.project().unwrap().parts.iter().filter(|p| p.number == "OWN.1").map(|p| p.description.clone()).collect();
    assert_eq!(own, ["Second"]);
    assert!(run(&mut s, "save_project_part", json!({ "part": { "number": " " } })).is_err());
}

#[test]
fn a_part_of_the_project_is_copied_with_its_variants() {
    use crate::builtin::step_testing::{refused, setup, step};
    use openecraft_core::parts::Part;
    let (p, mut prj) = setup();
    let variant = |id: &str| Part { number: format!("T.A-{id}"), variant_of: "T.A".into(), variant: id.into(), ..Default::default() };
    prj.parts.extend([Part { number: "T.A".into(), voltage: "24 V".into(), erp_number: "100".into(), ..Default::default() }, variant("V1"), variant("V2")]);
    let numbers = |prj: &openecraft_core::model::Project| prj.parts.iter().filter(|p| p.number.starts_with("T.B") || p.number.ends_with("_COPY")).map(|p| (p.number.clone(), p.variant_of.clone())).collect::<Vec<_>>();
    let pair = |n: &str, of: &str| (n.to_string(), of.to_string());
    let alone = step(&p, &prj, "copy_project_part", json!({ "part": "T.A" }), true, &[]);
    assert_eq!(numbers(&alone), [pair("T.A_COPY", "")]);
    let one = step(&p, &prj, "copy_project_part", json!({ "part": "T.A", "to": "T.B", "variants": ["T.A-V2"] }), true, &[]);
    assert_eq!(numbers(&one), [pair("T.B", ""), pair("T.B-V2", "T.B")]);
    let copy = one.parts.iter().find(|p| p.number == "T.B").unwrap();
    assert_eq!((copy.voltage.as_str(), copy.erp_number.as_str()), ("24 V", ""));
    let all = step(&p, &prj, "copy_project_part", json!({ "part": "T.A", "to": "T.B", "all_variants": true }), true, &[]);
    assert_eq!(numbers(&all).len(), 3);
    for args in [json!({ "part": "T.NONE" }), json!({ "part": "T.A", "to": "T.A-V1" }), json!({ "part": "T.A", "variants": ["T.A"] })] {
        refused(&p, &prj, "copy_project_part", args);
    }
}

/// Saved under a new number a part keeps the error of a value a rescue copy lost.
#[test]
fn a_part_saved_under_a_new_number_keeps_what_is_unknown_of_it() {
    use openecraft_core::model::{checks::UnknownValue, unreadable::unknown};
    let mut s = demo_session();
    let mut part = s.project().unwrap().parts[0].clone();
    let at = ["parts".to_string(), format!("number={}", part.number), "mounting_data".into(), "power_loss".into()];
    let prj = s.project_mut().unwrap();
    prj.parts[0].mounting_data.power_loss = 0.0;
    prj.check_settings.unknown_values = vec![UnknownValue { at: at.into(), ..Default::default() }];
    part.mounting_data.power_loss = 0.0;
    part.number = "OWN.2".into();
    run(&mut s, "save_project_part", json!({ "part": part })).unwrap();
    assert_eq!(unknown::unknown(s.project().unwrap()).count(), 2);
    // One of the same series that is entered in full stays without an error.
    part.number = "OWN.3".into();
    part.mounting_data.power_loss = 12.0;
    run(&mut s, "save_project_part", json!({ "part": part })).unwrap();
    assert_eq!(s.project().unwrap().check_settings.unknown_values.len(), 2);
}

#[test]
fn the_symbol_variants_of_a_part_are_listed_chosen_and_removed() {
    use crate::builtin::step_testing::{setup, step};
    use openecraft_core::symlib::ema;
    let macro_of = |label: &str| format!(r#"<EplanPxfRoot Name="Relay" Type="WindowMacro">
        <MacroVariant MacroFuncType="1" VariantId="0" ReferencePoint="0/0/0"><ESymLib ID="0" Name="SPECIAL"/><O4><O26><O17 A1261="0" A1262="13" A1263="0" A1381="300" A1382="3" A1383="7" A185="A1"><S61x183 A1061="1"/><S40x1201 A762="8/0"/></O17></O26></O4></MacroVariant>
        <MacroVariant MacroFuncType="1" VariantId="1" ReferencePoint="0/0/0"><ESymLib ID="0" Name="SPECIAL"/><O4><O26><O17 A1261="0" A1262="13" A1263="0" A1381="300" A1382="3" A1383="7" A185="{label}"><S61x183 A1061="1"/><S40x1201 A762="8/0"/></O17></O26></O4></MacroVariant></EplanPxfRoot>"#);
    let import = |label: &str| {
        let variants = ema::decode(&macro_of(label)).unwrap();
        parts::Part { number: "T.REL".into(), eplan_variants: variants.iter().map(|v| json!(v).into()).collect(), ..Default::default() }
    };
    let (p, mut prj) = setup();
    prj.parts.push(import("B1"));
    prj.normalize();
    let page = prj.pages.iter().find(|p| p.is_editable()).unwrap().name.clone();
    let mut s = with_project(prj.clone());
    let list = |s: &mut Session| run(s, "list_part_variants", json!({ "part": "T.REL" })).unwrap()["variants"].as_array().unwrap().clone();
    let all = list(&mut s);
    let (first, second) = (all[0]["key"].as_str().unwrap().to_string(), all[1]["key"].as_str().unwrap().to_string());
    assert_eq!(all.iter().map(|v| v["default"].as_bool().unwrap()).collect::<Vec<_>>(), [true, false]);

    // The default is what `place_part` places; each change is one undo step.
    let place = |prj: &Project| step(&p, prj, "place_part", json!({ "page": page, "part": "T.REL", "x": 100, "y": 100 }), true, &[]);
    let placed = |prj: &Project, key: &str| prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| s.sym == key).count();
    assert_eq!(placed(&place(&prj), &first), 1);
    let prj = step(&p, &prj, "set_part_variant_default", json!({ "part": "T.REL", "variant": second }), true, &[]);
    let prj = place(&prj);
    assert_eq!((placed(&prj, &first), placed(&prj, &second)), (0, 1));

    // A symbol placed keeps its definition when its variant goes.
    let removed = step(&p, &prj, "remove_part_variant", json!({ "part": "T.REL", "variant": second }), true, &[]);
    assert_eq!((&removed.pages, &removed.symbols), (&prj.pages, &prj.symbols));
    assert!(removed.symbol(&second).is_some_and(|d| d.pins.len() == 1));
    assert_eq!(placed(&place(&removed), &first), 1, "the main function is placed again");

    // Another import brings the new graphics and keeps the choice, in a saved project too.
    let mut again = Project::from_json(&removed.to_json()).unwrap();
    assert!(parts::refresh_in_project(&mut again, &import("C1")));
    assert_eq!(list(&mut with_project(again)).iter().map(|v| v["key"].as_str().unwrap()).collect::<Vec<_>>(), [first.as_str()]);

    let mut s = with_project(removed.clone());
    for (part, variant) in [("T.REL", second.as_str()), ("T.NONE", first.as_str())] {
        for name in ["set_part_variant_default", "remove_part_variant"] {
            assert!(run(&mut s, name, json!({ "part": part, "variant": variant })).is_err(), "{name} {part}");
        }
    }
    assert_eq!(s.project().unwrap(), &removed);
}

#[test]
fn a_part_of_the_project_is_deleted_only_when_nothing_uses_it() {
    use crate::builtin::step_testing::{refused, setup, step};
    let (p, mut prj) = setup();
    prj.parts.push(openecraft_core::parts::Part { number: "OWN.1".into(), ..Default::default() });
    let after = step(&p, &prj, "delete_project_part", json!({ "part": "OWN.1" }), true, &[]);
    assert_eq!(after.parts.len(), prj.parts.len() - 1);
    let used = prj.devices.iter().find_map(|(_, d)| d.parts.first()).unwrap().number.clone();
    assert!(refused(&p, &prj, "delete_project_part", json!({ "part": used })).contains("still used"));
    assert!(refused(&p, &prj, "delete_project_part", json!({ "part": "own.1" })).contains("not in the project"));
}

#[test]
fn a_function_of_a_part_gets_its_symbol_and_the_mark_of_the_default() {
    use crate::builtin::step_testing::{refused, setup, step};
    use openecraft_core::parts::{FnKind, FunctionTemplate, Part};
    use openecraft_core::symlib::{UserPin, UserSymbol};
    let (p, mut prj) = setup();
    let pins = ["1", "2"].map(|l| UserPin { label: l.into(), ..Default::default() }).to_vec();
    prj.symbols.push(UserSymbol { key: "user:own_no".into(), name: "Own contact".into(), function_kind: Some(FnKind::No), pins, ..Default::default() });
    let functions = vec![FunctionTemplate::new(FnKind::Coil, "A1 A2"), FunctionTemplate::new(FnKind::No, "13 14"), FunctionTemplate::new(FnKind::No, "23 24")];
    prj.parts.push(Part { number: "T.K".into(), functions, ..Default::default() });
    prj.parts.push(Part { number: "T.K-V2".into(), variant_of: "T.K".into(), ..Default::default() });
    prj.normalize();
    let page = prj.pages.iter().find(|p| p.is_editable()).unwrap().name.clone();

    // One step each, which `step` undoes and redoes.
    let prj = step(&p, &prj, "set_part_function", json!({ "part": "T.K", "function": 2, "symbol": "user:own_no" }), true, &[]);
    let prj = step(&p, &prj, "set_part_function", json!({ "part": "T.K", "function": 3, "symbol": "user:own_no", "default": true }), true, &[]);
    let list = |prj: &Project, part: &str| -> Vec<Value> { run(&mut with_project(prj.clone()), "list_part_functions", json!({ "part": part })).unwrap()["functions"].as_array().unwrap().clone() };
    assert_eq!(list(&prj, "T.K")[2], json!({ "function": 3, "kind": "No", "pins": "23 24", "description": "", "symbol": "user:own_no", "default": true, "sizes": "" }));
    assert_eq!(list(&prj, "T.K")[0]["default"], false);

    // The part is placed with it, its other functions with theirs.
    let mut s = with_project(prj.clone());
    let placed = run(&mut s, "place_part", json!({ "page": page, "part": "T.K", "x": 100, "y": 100 })).unwrap();
    let tag = placed["tag"].as_str().unwrap().to_string();
    let symbol = |s: &Session, id: &Value| s.project().unwrap().pages.iter().flat_map(|p| &p.symbols).find(|x| Some(x.id) == id.as_u64()).map(|x| (x.sym.clone(), x.pins.join(" "))).unwrap();
    assert_eq!(symbol(&s, &placed["id"]), ("user:own_no".to_string(), "23 24".to_string()));
    let open = run(&mut s, "open_templates", json!({ "tag": tag })).unwrap();
    assert_eq!(open, json!([{ "template": 1, "kind": "Coil", "pins": "A1 A2" }, { "template": 2, "kind": "No", "pins": "13 14", "symbol": "user:own_no" }]));
    let contact = run(&mut s, "place_open_template", json!({ "tag": tag, "template": 2, "page": page, "x": 150, "y": 100 })).unwrap();
    assert_eq!(symbol(&s, &contact["id"]), ("user:own_no".to_string(), "13 14".to_string()));

    // The sizes of the ports, taken away again with an empty text.
    let sized = step(&p, &prj, "set_part_function", json!({ "part": "T.K", "function": 1, "sizes": " G1/4; G1/8 " }), true, &[]);
    assert_eq!((&list(&sized, "T.K")[0]["sizes"], &list(&sized, "T.K")[1]["sizes"]), (&json!("G1/4; G1/8"), &json!("")));
    let plain = step(&p, &sized, "set_part_function", json!({ "part": "T.K", "function": 1, "sizes": "" }), true, &[]);
    assert_eq!(list(&plain, "T.K"), list(&prj, "T.K"));

    // A variant has functions of its own once one is changed; the base keeps its own.
    let own = step(&p, &prj, "set_part_function", json!({ "part": "T.K-V2", "function": 3, "symbol": "", "default": false }), true, &[]);
    assert_eq!(list(&own, "T.K-V2")[2]["symbol"], "");
    assert_eq!(list(&own, "T.K"), list(&prj, "T.K"));

    for (args, why) in [
        (json!({ "part": "T.NONE", "function": 1 }), "Unknown part"),
        (json!({ "part": "T.K", "function": 4, "default": true }), "has no function 4"),
        (json!({ "part": "T.K", "function": 0, "default": true }), "has no function 0"),
        (json!({ "part": "T.K", "function": 1, "symbol": "user:none" }), "no symbol of the project"),
        (json!({ "part": "T.K", "function": 1, "symbol": "plc_in" }), "connection points"),
    ] {
        let err = refused(&p, &prj, "set_part_function", args);
        assert!(err.contains(why), "{err}");
    }
}

#[test]
fn a_part_takes_its_symbol_into_another_project() {
    use crate::builtin::step_testing::{refused, setup, step};
    use openecraft_core::parts::{FnKind, FunctionTemplate, Part};
    use openecraft_core::symlib::{UserPin, UserSymbol};
    let (p, mut prj) = setup();
    let own = |name: &str| UserSymbol { key: "user:own_no".into(), name: name.into(), function_kind: Some(FnKind::No), pins: ["1", "2"].map(|l| UserPin { label: l.into(), ..Default::default() }).to_vec(), ..Default::default() };
    prj.normalize();
    let empty = prj.clone();
    prj.symbols.push(own("Own contact"));
    prj.parts.push(Part { number: "T.K".into(), functions: vec![FunctionTemplate { symbol: "user:own_no".into(), ..FunctionTemplate::new(FnKind::No, "13 14") }], ..Default::default() });
    prj.normalize();
    let prj = step(&p, &prj, "copy_part_symbols", json!({ "part": "T.K", "date": "2026-12-29" }), true, &[]);
    let list = |prj: &Project| run(&mut with_project(prj.clone()), "list_part_functions", json!({ "part": "T.K" })).unwrap();
    assert_eq!(list(&prj)["symbols"], json!([{ "key": "user:own_no", "name": "Own contact", "from_key": "user:own_no", "from_name": "Own contact", "date": "2026-12-29" }]));
    let part = json!({ "part": prj.parts.iter().find(|x| x.number == "T.K").unwrap() });

    // One step, which `step` undoes and redoes, brings the part and its symbol; it is placed with it.
    let other = step(&p, &empty, "save_project_part", part.clone(), true, &[]);
    assert_eq!(other.symbols.last().map(|u| u.name.as_str()), Some("Own contact"));
    let page = other.pages.iter().find(|p| p.is_editable()).unwrap().name.clone();
    let placed = step(&p, &other, "place_part", json!({ "page": page, "part": "T.K", "x": 100, "y": 100 }), true, &[]);
    assert!(placed.pages.iter().flat_map(|p| &p.symbols).any(|s| s.sym == "user:own_no"));

    // Where the project has another drawing, its symbol stays unless it is said to go.
    let mut clashing = empty.clone();
    clashing.symbols.push(own("Contact of another"));
    clashing.normalize();
    let names = |prj: &Project| prj.symbols.iter().filter(|u| u.key.starts_with("user:own_no")).map(|u| (u.key.clone(), u.name.clone())).collect::<Vec<_>>();
    let pair = |key: &str, name: &str| (key.to_string(), name.to_string());
    let named = |prj: &Project| list(prj)["functions"][0]["symbol"].as_str().unwrap().to_string();
    let beside = step(&p, &clashing, "save_project_part", part.clone(), true, &[]);
    assert_eq!((names(&beside), named(&beside)), (vec![pair("user:own_no", "Contact of another"), pair("user:own_no_import_1", "Own contact")], "user:own_no_import_1".into()));
    let with = |clash: &str| {
        let mut args = part.clone();
        args["clash"] = json!(clash);
        args
    };
    let kept = step(&p, &clashing, "save_project_part", with("keep"), true, &[]);
    assert_eq!((names(&kept), named(&kept)), (vec![pair("user:own_no", "Contact of another")], "user:own_no".into()));
    let replaced = step(&p, &clashing, "save_project_part", with("replace"), true, &[]);
    assert_eq!((names(&replaced), named(&replaced)), (vec![pair("user:own_no", "Own contact")], "user:own_no".into()));
    assert!(refused(&p, &clashing, "save_project_part", with("both")).contains("rename, keep, replace"));

    // The answer can be given later.
    let later = step(&p, &beside, "use_part_symbols", json!({ "part": "T.K", "clash": "keep" }), true, &[]);
    assert_eq!(named(&later), "user:own_no");
    let later = step(&p, &later, "use_part_symbols", json!({ "part": "T.K", "clash": "replace" }), true, &[]);
    assert_eq!(names(&later)[0], pair("user:own_no", "Own contact"));
    for (name, args) in [("copy_part_symbols", json!({ "part": "T.NONE" })), ("use_part_symbols", json!({ "part": "T.NONE", "clash": "keep" }))] {
        let err = refused(&p, &prj, name, args);
        assert!(err.contains("Unknown part"), "{name}: {err}");
    }
}

/// #2748: scope, group and own tags of the offline numbering, with a clash listed by the dry run and refused by the run.
#[test]
fn devices_are_numbered_by_scope_in_a_group_and_with_tags_of_their_own() {
    use crate::builtin::step_testing::{refused, setup, step};
    let (p, _) = setup();
    let mut prj = Project::new_default();
    for (i, tag) in ["-K1", "-K1?", "-KT1", "=A2-KA1", "=A2.P1-K7"].into_iter().enumerate() {
        let id = prj.new_id();
        prj.pages[0].symbols.push(openecraft_core::model::SymbolInst { id, sym: "coil".into(), pos: p_at(60.0 + 40.0 * i as f32), tag: tag.into(), ..Default::default() });
    }
    prj.normalize();
    let tags = |prj: &Project| prj.pages[0].symbols.iter().map(|s| s.tag.clone()).collect::<Vec<_>>();
    let numbered = |args: Value| tags(&step(&p, &prj, "renumber_devices", args, true, &[]));
    assert_eq!(numbered(json!({ "group": true })), ["-K1", "-K2", "-KT3", "=A2-KA1", "=A2.P1-K1"]);
    assert_eq!(numbered(json!({ "only_open": true })), ["-K1", "-K2", "-KT1", "=A2-KA1", "=A2.P1-K7"]);
    assert_eq!(numbered(json!({ "structure": "=A2", "start": 5 })), ["-K1", "-K1?", "-KT1", "=A2-KA5", "=A2.P1-K5"]);
    assert_eq!(numbered(json!({ "devices": "-KT1, =A2.P1-K7", "start": 5 })), ["-K1", "-K1?", "-KT5", "=A2-KA1", "=A2.P1-K5"]);
    assert_eq!(numbered(json!({ "tags": { "-K1?": "-K30" } })), ["-K1", "-K30", "-KT1", "=A2-KA1", "=A2.P1-K1"]);

    let clash = json!({ "devices": "-K1?", "tags": { "-K1?": "-KT1" } });
    let e = refused(&p, &prj, "renumber_devices", clash.clone());
    assert!(e.contains("-K1? › -KT1") && e.contains("already exists"), "{e}");
    let mut dry = clash;
    dry["dry_run"] = json!(true);
    let command = p.command("renumber_devices").unwrap();
    let mut copy = prj.clone();
    let plan = p.run(command, &mut copy, dry.as_object().unwrap()).unwrap();
    assert_eq!((&plan["renamed"][0]["new"], &plan["clashes"][0]["old"]), (&json!("-KT1"), &json!("-K1?")));
    assert!(plan["clashes"][0]["reason"].is_string() && tags(&copy) == tags(&prj));

    for wrong in [json!({ "devices": "-K99" }), json!({ "tags": { "-K99": "-K1" } }), json!({ "devices": "-K1", "tags": { "-KT1": "-KT9" } }), json!({ "structure": "A2" }), json!({ "tags": { "-K1": 7 } })] {
        refused(&p, &prj, "renumber_devices", wrong);
    }
}

/// F04.4: a moved function adopts the tag of its new neighbour in the step of the move.
#[test]
fn a_moved_function_adopts_its_tag_again_by_every_command_that_moves_it() {
    use crate::builtin::step_testing::{refused, setup, step};
    let (p, _) = setup();
    let mut prj = Project::new_default();
    let page = prj.pages[0].id;
    for (tag, y) in [("-X1", 40.0), ("-X2", 120.0)] {
        let id = prj.new_id();
        prj.pages[0].symbols.push(SymbolInst { id, sym: "term".into(), tag: tag.into(), label: "1".into(), pos: openecraft_core::geom::p(40.0, y), ..Default::default() });
    }
    prj.sync_device_ids();
    let prj = step(&p, &prj, "set_setting", json!({ "key": "search_direction", "value": "Left" }), true, &[]);
    let prj = step(&p, &prj, "place_symbol", json!({ "page": "1", "symbol": "term", "x": 80, "y": 40 }), true, &[page]);
    let id = prj.pages[0].symbols.last().unwrap().id;
    let of = |prj: &Project| prj.pages[0].symbols.iter().find(|s| s.id == id).map(|s| (s.tag.clone(), s.adopted)).unwrap();
    assert_eq!(of(&prj), ("-X1".into(), true));
    for (command, args) in [
        ("move_items", json!({ "page": "1", "ids": [id], "dx": 0, "dy": 80 })),
        ("update_symbol", json!({ "page": "1", "id": id, "y": 120 })),
        ("move_placement", json!({ "id": id, "page": "1", "x": 80, "y": 120 })),
    ] {
        assert_eq!(of(&step(&p, &prj, command, args, true, &[page])), ("-X2".into(), true), "{command}");
    }
    let typed = step(&p, &prj, "update_symbol", json!({ "page": "1", "id": id, "tag": "-X1" }), true, &[page]);
    assert_eq!(of(&typed), ("-X1".into(), false), "typed, the same tag is its own");
    let moved = step(&p, &typed, "move_items", json!({ "page": "1", "ids": [id], "dx": 0, "dy": 80 }), true, &[page]);
    assert_eq!(of(&moved), ("-X1".into(), false));
    let adopted = step(&p, &moved, "adopt_device_tag", json!({ "id": id }), true, &[page]);
    assert_eq!(of(&adopted), ("-X2".into(), true));
    refused(&p, &prj, "adopt_device_tag", json!({ "id": prj.pages[0].symbols[0].id }));
}

#[test]
fn the_bill_of_materials_is_listed_in_groups_with_what_can_be_edited() {
    let mut s = demo_session();
    let all = run(&mut s, "list_bill_of_materials", json!({})).unwrap();
    let parts = all[0]["parts"].as_array().unwrap().clone();
    assert_eq!(all.as_array().unwrap().len(), 1);
    let (line, used) = parts.iter().find_map(|l| Some((l, l["devices"].as_array()?.iter().find(|d| d["id"].is_u64() && d["index"].is_u64() && d["quantity"].as_f64() == d["count"].as_f64())?))).unwrap();
    run(&mut s, "set_device_part_quantity", json!({ "tag": used["tag"], "index": used["index"], "count": used["count"].as_u64().unwrap() + 2 })).unwrap();
    let now = run(&mut s, "list_bill_of_materials", json!({ "part": line["part"], "group_by": "manufacturer" })).unwrap();
    let found = now.as_array().unwrap().iter().flat_map(|g| g["parts"].as_array().unwrap()).find(|l| l["part"] == line["part"]).unwrap();
    assert_eq!(found["quantity"].as_f64().unwrap(), line["quantity"].as_f64().unwrap() + 2.0);
    assert!(run(&mut s, "list_bill_of_materials", json!({ "group_by": "colour" })).unwrap_err().contains("colour"));
}

/// Every place is given another part by the command and the arguments the list names.
#[test]
fn the_bill_of_materials_names_the_command_for_the_part_of_each_place() {
    let mut s = demo_session();
    let all = run(&mut s, "list_bill_of_materials", json!({})).unwrap();
    let places: Vec<Value> = all[0]["parts"].as_array().unwrap().iter().flat_map(|l| l["places"].as_array().unwrap().clone()).collect();
    for (command, name, keys, part) in [
        ("set_enclosure", "Enclosure body", vec!["enclosure"], "ZZ-BODY"),
        ("set_panel_item", "Mounting rail", vec!["enclosure", "id"], "GEN.RAIL-TS15-1M"),
        ("apply_cable_part", "-W1", vec!["cable"], "GEN.CBL-5G2.5"),
    ] {
        let named = |p: &&Value| p["command"] == command && p["name"].as_str().is_some_and(|n| n.ends_with(name));
        let place = places.iter().find(named).unwrap_or_else(|| panic!("no place for {command}"));
        let mut args = json!({ "part": part });
        for key in keys {
            args[key] = place[key].clone();
        }
        run(&mut s, command, args).unwrap();
        let now = run(&mut s, "list_bill_of_materials", json!({ "part": part })).unwrap();
        assert_eq!(now[0]["parts"][0]["places"][0]["name"], place["name"], "{command}");
    }
}

#[test]
fn the_bill_of_materials_is_listed_in_several_levels_and_by_a_property() {
    let mut s = demo_session();
    let total = |listed: &Value| listed.as_array().unwrap().iter().flat_map(|g| g["parts"].as_array().unwrap()).map(|l| l["quantity"].as_f64().unwrap()).sum::<f64>();
    let all = run(&mut s, "list_bill_of_materials", json!({ "group_by": "none" })).unwrap();
    assert!(all[0]["group"] == "" && all[0]["path"].is_null(), "as before");
    let one = run(&mut s, "list_bill_of_materials", json!({ "group_by": "part.manufacturer" })).unwrap();
    assert_eq!(one, run(&mut s, "list_bill_of_materials", json!({ "group_by": "manufacturer" })).unwrap());
    let two = run(&mut s, "list_bill_of_materials", json!({ "group_by": "location,device.tag" })).unwrap();
    assert!(two.as_array().unwrap().iter().all(|g| g["path"].as_array().unwrap().len() == 2 && g["path"][1] == g["group"]));
    assert!(two.as_array().unwrap().iter().any(|g| g["group"] == "-K1"), "{two}");
    assert!((total(&two) - total(&all)).abs() < 0.05);
}

#[test]
fn the_parts_get_position_numbers_that_can_be_set_and_removed() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let numbered = step(&p, &prj, "number_bill_of_materials", json!({ "start": 100, "step": 5, "sort_by": "description" }), true, &[]);
    let numbers: BTreeSet<u32> = numbered.bill_numbers.numbers.values().copied().collect();
    assert_eq!(numbers.iter().copied().collect::<Vec<_>>(), (0..numbers.len() as u32).map(|i| 100 + 5 * i).collect::<Vec<_>>());
    let part = numbered.bill_numbers.numbers.keys().next().unwrap().clone();
    let set = step(&p, &numbered, "set_bill_position", json!({ "part": part, "number": 7 }), true, &[]);
    assert_eq!(set.bill_numbers.numbers[&part], 7);
    let without = step(&p, &set, "set_bill_position", json!({ "part": part }), true, &[]);
    assert!(!without.bill_numbers.numbers.contains_key(&part));
    assert!(step(&p, &set, "remove_bill_positions", json!({}), true, &[]).bill_numbers.is_empty());

    let mut s = demo_session();
    run(&mut s, "number_bill_of_materials", json!({ "restart": "manufacturer" })).unwrap();
    let listed = run(&mut s, "list_bill_of_materials", json!({ "group_by": "manufacturer" })).unwrap();
    assert!(listed.as_array().unwrap().iter().all(|g| g["parts"][0]["position"] == 1));
    assert_eq!(run(&mut s, "number_bill_of_materials", json!({ "only_missing": true })).unwrap()["changed"], 0);
    assert!(run(&mut s, "number_bill_of_materials", json!({ "only_missing": true, "restart": "never" })).is_err());
    assert!(run(&mut s, "number_bill_of_materials", json!({ "start": 0 })).is_err());
    assert!(run(&mut s, "set_bill_position", json!({ "part": "NOPE.1", "number": 3 })).unwrap_err().contains("NOPE.1"));
}

#[test]
fn a_position_number_that_another_part_has_is_answered_with_that_part() {
    let mut s = demo_session();
    let numbers = run(&mut s, "number_bill_of_materials", json!({})).unwrap()["numbers"].as_object().unwrap().clone();
    let parts: Vec<&String> = numbers.keys().take(2).collect();
    let set = run(&mut s, "set_bill_position", json!({ "part": parts[0], "number": numbers[parts[1]] })).unwrap();
    assert_eq!(set["same_position"], json!([parts[1]]));
    // Material of the wiring is known by the bill, without data of the project.
    let unnamed = numbers.keys().find(|n| !s.project().unwrap().parts.iter().any(|p| p.number == **n)).cloned();
    run(&mut s, "remove_bill_positions", json!({})).unwrap();
    if let Some(part) = unnamed {
        run(&mut s, "set_bill_position", json!({ "part": part, "number": 3 })).unwrap();
    }
}

#[test]
fn a_project_part_without_a_device_is_listed_until_it_is_placed() {
    let mut s = demo_session();
    let mut lamp = parts::default_catalog().into_iter().find(|p| p.number == "GEN.LMP-GN-24").unwrap();
    lamp.number = "ZZ.LAMP".into();
    s.project_mut().unwrap().parts.push(lamp);
    let listed = |s: &mut Session, args: Value| run(s, "list_parts_without_device", args).unwrap().as_array().unwrap().iter().map(|l| l["part"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert!(listed(&mut s, json!({})).contains(&"ZZ.LAMP".to_string()));
    assert_eq!(listed(&mut s, json!({ "part": "zz.lamp" })), ["ZZ.LAMP"]);
    let page = s.project().unwrap().pages.iter().find(|p| p.is_editable()).unwrap().name.clone();
    run(&mut s, "place_part", json!({ "page": page, "part": "ZZ.LAMP", "x": 20, "y": 20 })).unwrap();
    assert!(listed(&mut s, json!({ "part": "zz.lamp" })).is_empty());
    let bill = run(&mut s, "list_bill_of_materials", json!({ "part": "zz.lamp" })).unwrap();
    assert_eq!(bill[0]["parts"][0]["quantity"].as_f64(), Some(1.0));
}

#[test]
fn all_open_functions_of_a_device_are_placed_in_one_step() {
    let mut s = demo_session();
    let page = s.project().unwrap().pages.iter().find(|p| p.is_editable() && p.symbols.iter().any(|s| s.tag == "-K1")).unwrap().name.clone();
    let open = run(&mut s, "open_templates", json!({ "tag": "-K1" })).unwrap().as_array().unwrap().len();
    assert!(open > 1, "-K1 has spare contacts");
    let before = s.project().unwrap().clone();
    let args = |x: f32, dx: f32| json!({ "tag": "-K1", "page": page, "x": x, "y": 270.0, "dx": dx });
    assert!(run(&mut s, "place_open_functions", args(20.0, 0.0)).is_err(), "on each other");
    assert!(run(&mut s, "place_open_functions", args(20.0, 9000.0)).is_err(), "the second lies beyond the page");
    assert_eq!(*s.project().unwrap(), before, "nothing of a refused step stays");
    let done = run(&mut s, "place_open_functions", args(20.0, 16.0)).unwrap();
    let placed = done["placed"].as_array().unwrap();
    assert_eq!((placed.len(), &done["open"]), (open, &json!([])));
    assert!(placed.iter().all(|p| p["tag"] == "-K1"));
    let xs: std::collections::BTreeSet<String> = placed.iter().map(|p| p["x"].to_string()).collect();
    assert_eq!(xs.len(), open, "one beside the other");
    assert!(run(&mut s, "place_open_functions", args(20.0, 16.0)).is_err(), "nothing is open any more");
    // One taken off the page with its data is the one that is placed again.
    let id = placed[0]["id"].as_u64().unwrap();
    run(&mut s, "unplace_function", json!({ "id": id })).unwrap();
    let again = run(&mut s, "place_open_functions", args(20.0, 16.0)).unwrap();
    assert_eq!(again["placed"].as_array().unwrap().iter().map(|p| p["id"].as_u64()).collect::<Vec<_>>(), [Some(id)]);
}

#[test]
fn the_function_texts_of_a_device_are_listed_and_brought_into_line() {
    let mut s = demo_session();
    let list = |s: &mut Session| run(s, "list_function_texts", json!({ "tag": "-K1" })).unwrap().as_array().unwrap().clone();
    let rows = list(&mut s);
    assert!(rows.len() > 1, "{rows:?}");
    let one = rows[1]["id"].clone();
    run(&mut s, "set_function_texts", json!({ "tag": "-K1", "texts": [{ "id": one, "text": "Pump on" }] })).unwrap();
    assert_eq!(list(&mut s)[1]["text"], "Pump on");
    let done = run(&mut s, "set_function_texts", json!({ "tag": "-K1", "text": "Pump" })).unwrap();
    assert_eq!((done["changed"].as_array().unwrap().len(), &done["released"]), (rows.len(), &json!([])));
    assert!(list(&mut s).iter().all(|r| r["text"] == "Pump"));
    for args in [json!({ "tag": "-K1" }), json!({ "tag": "-K1", "text": "a", "texts": [] }), json!({ "tag": "-K1", "texts": [{ "id": one }] }), json!({ "tag": "-Q1", "texts": [{ "id": one, "text": "a" }] }), json!({ "tag": "-NOT-THERE", "text": "a" })] {
        assert!(run(&mut s, "set_function_texts", args.clone()).is_err(), "{args}");
    }
    assert!(run(&mut s, "list_function_texts", json!({ "tag": "-NOT-THERE" })).is_err());
}

#[test]
fn areas_of_a_part_are_pasted_into_many_as_one_step() {
    use crate::builtin::step_testing::{refused, setup, step};
    use openecraft_core::parts::Part;
    let (p, mut prj) = setup();
    prj.parts.extend([
        Part { number: "T.A".into(), voltage: "400 V".into(), width: 45.0, price: 5.0, ..Default::default() },
        Part { number: "T.B".into(), order_number: "2".into(), power: "4 kW".into(), ..Default::default() },
        Part { number: "T.C".into(), variant_of: "T.B".into(), ..Default::default() },
        Part { number: "T.L".into(), accessory_list: openecraft_core::parts::AccessoryList::Complete, ..Default::default() },
    ]);
    let args = |parts: Value, areas: Value| json!({ "from": "T.A", "parts": parts, "areas": areas });
    let done = step(&p, &prj, "paste_part_data", args(json!(["T.B", "T.C"]), json!(["technical", "mounting"])), true, &[]);
    for number in ["T.B", "T.C"] {
        // T.C takes what it has from T.B.
        let part = openecraft_core::parts::project_part(&done, number).unwrap();
        assert_eq!((part.voltage.as_str(), part.power.as_str(), part.width, part.price, part.order_number.as_str()), ("400 V", "", 45.0, 0.0, "2"), "{number}");
    }
    assert!(refused(&p, &prj, "paste_part_data", args(json!(["T.B"]), json!(["wishes"]))).contains("purchasing"), "names the areas there are");
    for (parts, areas) in [(json!(["T.B", "T.NONE"]), json!(["texts"])), (json!(["T.A"]), json!(["texts"])), (json!(["T.L"]), json!(["texts"])), (json!([]), json!(["texts"])), (json!(["T.B"]), json!([])), (json!([7]), json!(["texts"]))] {
        refused(&p, &prj, "paste_part_data", args(parts, areas));
    }
}

#[test]
fn parts_are_compared_by_command() {
    use openecraft_core::parts::Part;
    let mut s = new_session();
    s.project_mut().unwrap().parts.extend([
        Part { number: "T.A".into(), tech_data: "Poles: 3\nCoil voltage: 24 V DC".into(), ..Default::default() },
        Part { number: "T.B".into(), tech_data: "Poles: 3\nCoil voltage: 230 V AC".into(), ..Default::default() },
    ]);
    let all = run(&mut s, "compare_parts", json!({ "parts": ["T.A", "T.B"] })).unwrap();
    let rows = |v: &Value| v["rows"].as_array().unwrap().clone();
    assert!(rows(&all).iter().any(|r| r["key"] == "Poles" && r["differs"] == false));
    let some = run(&mut s, "compare_parts", json!({ "parts": ["T.A", "T.B"], "differences": true })).unwrap();
    assert!(rows(&some).iter().all(|r| r["differs"] == true));
    assert!(rows(&some).contains(&json!({ "field": "tech_data", "area": "technical", "key": "Coil voltage", "values": ["24 V DC", "230 V AC"], "differs": true })));
    for parts in [json!(["T.A"]), json!(["T.A", "T.A"]), json!(["T.A", "T.NONE"])] {
        assert!(run(&mut s, "compare_parts", json!({ "parts": parts })).is_err());
    }
}

#[test]
fn parts_are_monitored_changed_and_taken_off_the_list() {
    let mut s = demo_session();
    let part = s.project().unwrap().devices["-K1"].parts[0].number.clone();
    assert_eq!(run(&mut s, "set_monitored_part", json!({ "part": part, "section": "Paint shop" })).unwrap()["allowed"], 1);
    run(&mut s, "set_monitored_part", json!({ "part": part, "allowed": 4 })).unwrap();
    let list = |s: &mut Session| run(s, "list_monitored_parts", json!({})).unwrap();
    let found = list(&mut s);
    let first = &found["entries"][0];
    assert_eq!((&first["total_allowed"], &first["section"]), (&json!(5), &json!("Paint shop")));
    assert_eq!(first["spare"].as_f64().unwrap(), 5.0 - first["used"].as_f64().unwrap());
    assert!(!found["unlisted"].as_array().unwrap().iter().any(|u| u["part"] == part.as_str()));
    let set = run(&mut s, "set_monitored_part", json!({ "index": 1, "allowed": 0 })).unwrap();
    assert_eq!((&set["part"], &set["allowed"], &set["section"]), (&json!(part), &json!(0), &json!("Paint shop")), "what is left out stays");
    let before = s.project().unwrap().to_json();
    for (name, args) in [("set_monitored_part", json!({})), ("set_monitored_part", json!({ "index": 1, "part": " " })), ("set_monitored_part", json!({ "index": 3, "allowed": 1 })), ("set_monitored_part", json!({ "part": "A", "allowed": -1 })), ("remove_monitored_part", json!({ "index": 0 }))] {
        assert!(run(&mut s, name, args.clone()).is_err(), "{name} {args}");
    }
    assert_eq!(s.project().unwrap().to_json(), before);
    run(&mut s, "remove_monitored_part", json!({ "index": 1 })).unwrap();
    assert_eq!(list(&mut s)["entries"].as_array().unwrap().len(), 1);
}

/// The table of the export bill_quantities_csv with another quantity of one device that shares its part with a second.
#[test]
fn an_edited_quantity_of_the_exported_bill_comes_back_as_one_step() {
    use crate::builtin::step_testing::{setup, step};
    use openecraft_core::model::DeviceData;
    use openecraft_core::parts::{Part, PartRef};
    let (p, mut prj) = setup();
    prj.parts.push(Part { number: "ZZ-1".into(), ..Default::default() });
    for (tag, count) in [("-Z81", 2), ("-Z82", 3)] {
        prj.devices.insert(tag.into(), DeviceData { parts: vec![PartRef { number: "ZZ-1".into(), count, total: true, ..Default::default() }], ..Default::default() });
    }
    prj.sync_device_ids();
    let export = p.exporter("bill_quantities_csv").unwrap();
    let Export::Text(csv) = (export.run)(&prj, &openecraft_analysis::builtin_analysis(&prj), &Args(&Default::default())).unwrap().content else { panic!("a text") };
    let row = csv.lines().find(|l| l.contains("-Z82")).unwrap();
    assert!(row.ends_with(";3;3;yes"), "{row}");
    let edited = csv.replace(row, &row.replace(";3;3;yes", ";8;3;yes"));
    let after = step(&p, &prj, "import_bill_quantities", json!({ "text": edited, "dry_run": false }), true, &[]);
    assert_eq!((after.devices["-Z81"].parts[0].count, after.devices["-Z82"].parts[0].count), (2, 8));

    let mut s = with_project(prj);
    let before = s.project().unwrap().clone();
    let dry = run(&mut s, "import_bill_quantities", json!({ "text": edited })).unwrap();
    assert_eq!((&dry["applied"], &dry["changed"], &dry["ambiguous"]), (&json!(false), &json!(1), &json!(0)));
    let change = dry["rows"].as_array().unwrap().iter().find(|r| r["key"] == "-Z82 ZZ-1").unwrap();
    assert_eq!((&change["changes"][0]["old"], &change["changes"][0]["new"]), (&json!("3"), &json!("8")));
    let same = run(&mut s, "import_bill_quantities", json!({ "text": csv, "dry_run": false })).unwrap();
    assert_eq!((&same["applied"], &same["changed"]), (&json!(false), &json!(0)));
    assert!(*s.project().unwrap() == before);
}

#[test]
fn copies_to_number_later_are_numbered_alone() {
    let mut s = demo_session();
    let prj = s.project().unwrap();
    let (page, id) = prj.pages.iter().find_map(|p| Some((p.name.clone(), p.symbols.iter().find(|s| s.tag == "-Q1")?.id))).unwrap();
    let to = prj.pages.iter().rfind(|p| p.is_editable()).unwrap().name.clone();
    let before = prj.all_tags();
    run(&mut s, "copy_items", json!({ "page": page, "ids": [id], "dx": 0, "dy": 0, "to_page": to, "tags": "later" })).unwrap();
    let all = run(&mut s, "renumber_devices", json!({ "only_open": true, "dry_run": true })).unwrap();
    assert_eq!(all["renamed"].as_array().unwrap().len(), 1);
    assert!(all["renamed"][0]["old"].as_str().unwrap().ends_with("-Q1?"));
    run(&mut s, "renumber_devices", json!({ "only_open": true })).unwrap();
    let now = s.project().unwrap().all_tags();
    assert!(before.iter().all(|t| now.contains(t)) && now.len() == before.len() + 1 && !now.iter().any(|t| t.contains('?')));
}

#[test]
fn project_parts_take_the_chosen_fields_of_a_database_in_one_step() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let mut part = prj.parts.iter().find(|p| prj.devices.values().any(|d| d.parts.iter().any(|r| r.number == p.number))).unwrap().clone();
    let number = part.number.clone();
    (part.description, part.current) = ("From the database".into(), "99 A".into());
    let database = json!([part]);
    let mut s = demo_session();
    let found = run(&mut s, "list_project_part_differences", json!({ "database": database })).unwrap();
    let fields: Vec<&str> = found["different"][0]["fields"].as_array().unwrap().iter().map(|f| f["field"].as_str().unwrap()).collect();
    assert_eq!((found["different"][0]["part"].as_str(), fields), (Some(number.as_str()), vec!["current", "description"]));
    assert!(!found["only_in_project"].as_array().unwrap().is_empty());
    let after = step(&p, &prj, "sync_project_parts", json!({ "database": database, "keep": "description" }), true, &[]);
    let of = |prj: &Project| prj.parts.iter().find(|p| p.number == number).map(|p| (p.description.clone(), p.current.clone())).unwrap();
    assert_eq!(of(&after), (of(&prj).0, "99 A".to_string()));
    assert!(run(&mut s, "sync_project_parts", json!({ "database": database, "parts": "NOPE.1" })).unwrap_err().contains("NOPE.1"));
    assert!(run(&mut s, "sync_project_parts", json!({ "database": [1] })).is_err());
}
