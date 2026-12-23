use super::*;
use crate::builtin::testing::*;
use openecraft_core::model::{Cable,SymbolInst};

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
    run(&mut s,"add_device_part",json!({"tag":"-Maximum","part":number,"count":u32::MAX,"total":true})).unwrap();
    assert!(run(&mut s,"add_device_part",json!({"tag":"-Maximum","part":number,"count":1,"total":true})).is_err());
    assert_eq!(s.project().unwrap().devices["-Maximum"].parts[0].count,u32::MAX);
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
    prj.layout.enclosures = vec![room, cabinet];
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
    run(&mut s, "place_symbol", json!({ "page": page, "symbol": "coil", "x": x, "y": y + 1.0 })).unwrap();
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
