use super::*;
use crate::builtin::testing::*;

#[test]
fn panel_rotation_is_queryable_editable_and_validated_atomically_through_registry() {
    let mut s=demo();
    run(&mut s,"add_enclosure",json!({"name":"Rotations"})).unwrap();
    let created=run(&mut s,"place_mounting_plate",json!({"enclosure":"Rotations","width":20,"height":40})).unwrap();
    let id=created["id"].clone();
    let set=run(&mut s,"set_panel_item",json!({"enclosure":"Rotations","id":id,"rotation":-90})).unwrap();
    assert_eq!(set["rotation"],270);assert_eq!(set["w"],40.);assert_eq!(set["h"],20.);
    let before=s.project().unwrap().to_json();
    assert!(run(&mut s,"set_panel_item",json!({"enclosure":"Rotations","id":id,"x":900,"rotation":45})).is_err());
    assert_eq!(s.project().unwrap().to_json(),before);
    assert!(run(&mut s,"set_panel_item",json!({"enclosure":"Rotations","id":id,"rotation":0,"infer_rotation":true})).is_err());
    assert_eq!(s.project().unwrap().to_json(),before);
    let rotated=run(&mut s,"arrange_panel_items",json!({"enclosure":"Rotations","ids":[id],"action":"rotate"})).unwrap();
    assert_eq!(rotated["items"][0]["rotation"],0);
    assert_eq!(rotated["items"][0]["w"],20.);
    let inferred=run(&mut s,"set_panel_item",json!({"enclosure":"Rotations","id":id,"infer_rotation":true})).unwrap();
    assert!(inferred["rotation"].is_null());
}

#[test]
fn material_ownership_and_exclusion_are_editable_without_changing_mounts() {
    let mut s=demo();
    let e=run(&mut s,"add_enclosure",json!({"name":"Owned","owner_device":"-X1","bom_excluded":true})).unwrap();
    assert_eq!(e["owner_device"],"-X1");assert_eq!(e["bom_excluded"],true);
    let item=run(&mut s,"place_mounting_plate",json!({"enclosure":"Owned","width":100,"height":100,"thickness":2})).unwrap();
    let changed=run(&mut s,"set_panel_item",json!({"enclosure":"Owned","id":item["id"],"owner_device":"-X1","bom_excluded":true})).unwrap();
    assert_eq!(changed["owner_device"],"-X1");assert_eq!(changed["bom_excluded"],true);assert_eq!(changed["mounted_on"],0);
    let e=run(&mut s,"set_enclosure",json!({"enclosure":"Owned","owner_device":"","bom_excluded":false})).unwrap();
    assert_eq!(e["owner_device"],"");assert_eq!(e["bom_excluded"],false);
}

/// As the panel layout does it: the size comes from the part, the centre line stays and the devices sit on the new rail.
#[test]
fn another_part_of_a_rail_brings_its_cross_section() {
    let mut s = demo();
    let e = &s.project().unwrap().layout.enclosures[0];
    let name = e.name.clone();
    let rail = e.items.iter().find(|i| i.part == panel::RAIL_PART).unwrap().clone();
    let on_rail = e.items.iter().find(|i| i.seated_on(&rail)).unwrap().id;
    let part = "GEN.RAIL-TS35X15-1M";
    let mut direct = s.project().unwrap().clone();
    let it = run(&mut s, "set_panel_item", json!({ "enclosure": name, "id": rail.id, "part": part })).unwrap();
    assert_eq!(it["part"], part);
    let found = openecraft_core::parts::find_part(&direct, None, part).unwrap().into_owned();
    direct.parts.push(found);
    assert!(panel::change_profile(&mut direct, 0, rail.id, part));
    let (now, direct) = (&s.project().unwrap().layout.enclosures[0], &direct.layout.enclosures[0]);
    let (a, b) = (now.item(rail.id).unwrap(), direct.item(rail.id).unwrap());
    assert_eq!((a.x, a.y, a.w, a.h, a.d), (b.x, b.y, b.w, b.h, b.d));
    assert_eq!((a.center(), a.d), (rail.center(), 15.0));
    assert_eq!(now.item(on_rail).unwrap().z, direct.item(on_rail).unwrap().z);
    // A size given in the same call counts.
    let it = run(&mut s, "set_panel_item", json!({ "enclosure": name, "id": rail.id, "part": panel::RAIL_PART, "depth": 9.0 })).unwrap();
    assert_eq!(it["d"], 9.0);
}

#[test]
fn physical_article_changes_update_primary_assignments_and_keep_literal_spares() {
    let mut s=demo();let prj=s.project_mut().unwrap();
    let old=prj.devices["-M1"].parts[0].number.clone();
    let mut replacement=prj.parts.iter().find(|p|p.number==old).unwrap().clone();replacement.number="REPLACEMENT".into();prj.parts.push(replacement.clone());
    replacement.number="NEXT.PART".into();prj.parts.push(replacement);
    prj.devices.get_mut("-M1").unwrap().parts.push(openecraft_core::parts::PartRef {number:old.clone(),count:2,total:true, ..Default::default()});
    for symbol in prj.pages.iter_mut().flat_map(|p|&mut p.symbols).filter(|s|s.tag=="-M1") {symbol.values.insert("function.part_number".into(),old.clone());}
    prj.layout.enclosures.push(Enclosure {name:"Bound".into(),part:old.clone(),device_tag:"-M1".into(),..Default::default()});
    run(&mut s,"set_enclosure",json!({"enclosure":"Bound","part":"REPLACEMENT"})).unwrap();
    let prj=s.project().unwrap();assert_eq!(prj.devices["-M1"].parts[0].number,"REPLACEMENT");
    assert_eq!(prj.devices["-M1"].parts.last().unwrap().number,old);
    assert!(prj.pages.iter().flat_map(|p|&p.symbols).filter(|s|s.tag=="-M1").all(|s|s.values["function.part_number"]=="REPLACEMENT"));
    let prj=s.project_mut().unwrap();let id=prj.new_id();
    prj.layout.enclosures.last_mut().unwrap().items.push(PanelItem {id,kind:panel::ItemKind::MountingPlate,tag:"-M1".into(),part:"REPLACEMENT".into(),w:100.,h:200.,d:2.,..Default::default()});
    run(&mut s,"set_panel_item",json!({"enclosure":"Bound","id":id,"part":"NEXT.PART"})).unwrap();
    assert_eq!(s.project().unwrap().devices["-M1"].parts[0].number,"NEXT.PART");
    assert_eq!(s.project().unwrap().devices["-M1"].parts.last().unwrap().number,old);
}

#[test]
fn explicit_physical_frames_and_unnumbered_parts_round_trip_through_the_api() {
    let mut s=demo();let part=s.project().unwrap().layout.find_device("-X1").unwrap().1.part.clone();
    let e=run(&mut s,"add_enclosure",json!({"name":"Source body","implicit_plate":false,"mounting_origin":{"x":0,"y":0,"z":0}})).unwrap();
    assert_eq!(e["mounting_frame"][0],json!([0.,0.,0.]));
    assert!(!e["components"].as_array().unwrap().iter().any(|c|c["role"]=="Mounting plate"));
    let item=run(&mut s,"place_panel_device",json!({"enclosure":"Source body","tag":"-X1","part":part,"single_part":true,"width":8,"height":50,"depth":30})).unwrap();
    assert_eq!(item["single_part"],true);assert_eq!(item["terminal"],"");
    let points=run(&mut s,"get_panel_points",json!({"id":item["id"]})).unwrap();
    assert_eq!(points[0]["points"].as_array().unwrap().len(),2);
    assert!(run(&mut s,"set_enclosure",json!({"enclosure":"Source body","mounting_origin":{"x":1}})).is_err());
    let e=run(&mut s,"set_enclosure",json!({"enclosure":"Source body","mounting_origin":{},"implicit_plate":true})).unwrap();
    assert!(e["mounting_origin"].is_null());assert_eq!(e["implicit_plate"],true);
    // A plate that is not centred.
    let e=run(&mut s,"set_enclosure",json!({"enclosure":"Source body","mounting_origin":{"x":25,"y":20,"z":20},"mounting_size":{"width":500,"height":700}})).unwrap();
    assert_eq!(e["mounting_size"],json!([500.,700.]));
    assert!(run(&mut s,"set_enclosure",json!({"enclosure":"Source body","mounting_size":{"width":0,"height":1}})).is_err());
    let e=run(&mut s,"set_enclosure",json!({"enclosure":"Source body","mounting_size":{}})).unwrap();
    assert!(e["mounting_size"].is_null());
    // The door hinged on the right.
    assert_eq!(e["door_hinge"],"left");
    let e=run(&mut s,"set_enclosure",json!({"enclosure":"Source body","door_hinge":"right"})).unwrap();
    assert_eq!(e["door_hinge"],"right");
    assert!(run(&mut s,"set_enclosure",json!({"enclosure":"Source body","door_hinge":"top"})).is_err());
    // A double door: its leaves follow a new width; one leaf again.
    let e=run(&mut s,"set_enclosure",json!({"enclosure":"Source body","door_leaves":"2"})).unwrap();
    let width=e["size"][0].as_f64().unwrap();
    assert_eq!((e["door_leaves"][0]["hinge"].as_str(),e["door_leaves"][1]["hinge"].as_str(),e["door_leaves"][1]["x"].as_f64()),(Some("left"),Some("right"),Some(width/2.0)));
    let e=run(&mut s,"set_enclosure",json!({"enclosure":"Source body","width":width*2.0})).unwrap();
    assert_eq!(e["door_leaves"][1]["x"].as_f64(),Some(width));
    assert!(run(&mut s,"set_enclosure",json!({"enclosure":"Source body","door_leaves":"wide"})).unwrap_err().contains("door leaves"));
    let e=run(&mut s,"set_enclosure",json!({"enclosure":"Source body","door_leaves":""})).unwrap();
    assert_eq!(e["door_leaves"],json!([]));
}

#[test]
fn individual_terminals_are_created_queried_and_edited_through_the_registry() {
    let mut s=demo();
    let part=s.project().unwrap().layout.find_device("-X1").unwrap().1.part.clone();
    run(&mut s,"add_enclosure",json!({"name":"Terminals","assembly":true})).unwrap();
    let item=run(&mut s,"place_panel_device",json!({"enclosure":"Terminals","tag":"-X1","terminal":"1","part":part,
        "width":8,"height":50,"depth":30,"x":120,"y":200})).unwrap();
    assert_eq!(item["terminal"],"1");let id=item["id"].as_u64().unwrap();
    let points=run(&mut s,"get_panel_points",json!({"enclosure":"Terminals","id":id})).unwrap();
    assert_eq!(points.as_array().unwrap().len(),1);
    let points=points[0]["points"].as_array().unwrap();assert!(!points.is_empty());
    assert!(points.iter().all(|p|p["terminal"]=="1"));
    let item=run(&mut s,"set_panel_item",json!({"enclosure":"Terminals","id":id,"terminal":"2"})).unwrap();
    assert_eq!(item["terminal"],"2");assert_eq!(item["x"],120.);
}

fn demo() -> Session {
    let mut s = demo_session();
    s.project_mut().unwrap().info.name = "Demo".into();
    s
}

#[test]
fn open_assemblies_expose_explicit_plates_and_move_their_mounted_items() {
    let mut s=with_project(Project::default());
    let e=run(&mut s,"add_enclosure",json!({"name":"Open","assembly":true,"width":800,"height":600,"depth":300})).unwrap();
    assert_eq!(e["kind"],"assembly");assert!(e["components"].as_array().unwrap().is_empty());
    let plate=run(&mut s,"place_mounting_plate",json!({"enclosure":"Open","width":750,"height":550,"thickness":2})).unwrap()["id"].as_u64().unwrap();
    let child=run(&mut s,"place_mounting_plate",json!({"enclosure":"Open","width":100,"height":50,"x":20,"y":30,"z":2})).unwrap()["id"].as_u64().unwrap();
    run(&mut s,"set_panel_item",json!({"enclosure":"Open","id":child,"mounted_on":plate})).unwrap();
    run(&mut s,"set_panel_item",json!({"enclosure":"Open","id":plate,"x":40,"depth":5})).unwrap();
    let project=s.project().unwrap();let item=project.layout.enclosures[0].item(child).unwrap();
    assert_eq!((item.x,item.z,item.mounted_on),(60.,5.,plate));
    assert!(run(&mut s,"set_panel_item",json!({"enclosure":"Open","id":plate,"mounted_on":child})).is_err());
    run(&mut s,"set_panel_item",json!({"enclosure":"Open","id":child,"mounted_on":0})).unwrap();
    run(&mut s,"set_panel_item",json!({"enclosure":"Open","id":plate,"x":80})).unwrap();
    assert_eq!(s.project().unwrap().layout.enclosures[0].item(child).unwrap().x,60.);
    let e=run(&mut s,"set_enclosure",json!({"enclosure":"Open","assembly":false})).unwrap();
    assert_eq!(e["kind"],"cabinet");
    assert!(!e["components"].as_array().unwrap().iter().any(|c|c["role"]=="Mounting plate"));
}

#[test]
fn enclosures_bayed_with_a_cable_passage() {
    let mut s = demo();
    run(&mut s, "add_enclosure", json!({ "name": "+CAB2" })).unwrap();
    assert!(run(&mut s, "add_cable_passage", json!({ "enclosure": "+CAB1" })).unwrap_err().contains("no enclosure bayed"));
    let r = run(&mut s, "bay_enclosure", json!({ "enclosure": "+CAB2", "right_of": "+CAB1" })).unwrap();
    assert_eq!(r["lineup"], json!(["+CAB1", "+CAB2"]));
    assert!(run(&mut s, "bay_enclosure", json!({ "enclosure": "+CAB2", "right_of": "+CAB2" })).unwrap_err().contains("itself"));
    let p = run(&mut s, "add_cable_passage", json!({ "enclosure": "+CAB1", "y": 200, "diameter": 50 })).unwrap();
    assert_eq!((p["cutouts"].as_array().unwrap().len(), p["to"].as_str()), (2, Some("+CAB2")));
    let e = &run(&mut s, "list_enclosures", json!({ "enclosure": "+CAB1" })).unwrap()[0];
    assert_eq!(e["lineup"]["left_of"], "+CAB2");
    let passages = e["lineup"]["passages_right"].as_array().unwrap();
    assert_eq!(passages.len(), 1);
    assert!((passages[0]["y"].as_f64().unwrap() - 200.0).abs() < 0.01);
    let e = &run(&mut s, "list_enclosures", json!({ "enclosure": "+CAB2" })).unwrap()[0];
    assert_eq!((e["lineup"]["right_of"].as_str(), e["lineup"]["position"][0].as_f64()), (Some("+CAB1"), Some(600.0)));
    let r = run(&mut s, "bay_enclosure", json!({ "enclosure": "+CAB2" })).unwrap();
    assert_eq!(r["lineup"], json!(["+CAB2"]));
    // Moved in the order of the tree.
    let r = run(&mut s, "move_enclosure", json!({ "enclosure": "+CAB2", "to": "+CAB1" })).unwrap();
    assert_eq!((r["index"].as_u64(), &r["order"][0]), (Some(0), &json!("+CAB2")));
    let r = run(&mut s, "move_enclosure", json!({ "enclosure": "+CAB2", "to": "+CAB1", "after": true })).unwrap();
    assert_eq!(r["index"].as_u64(), Some(1));
}

#[test]
fn the_places_an_accessory_fits() {
    let mut s = demo();
    // A Striebel & John cabinet of 3 fields and 7 rows: its distribution panel of one
    // field (FV17) fits each field, one dropped into the middle leaves two.
    let cabinet = openecraft_core::parts::bundled::load("striebel_john").unwrap().parts.into_iter().find(|p| p.number == "SJ.2CPX052032R9999").unwrap();
    s.project_mut().unwrap().parts.push(cabinet);
    run(&mut s, "add_enclosure", json!({ "name": "+Z1", "part": "SJ.2CPX052032R9999" })).unwrap();
    let places = run(&mut s, "fitting_places", json!({ "enclosure": "+Z1", "part": "SJ.2CPX054002R9999" })).unwrap();
    let xs: Vec<f64> = places.as_array().unwrap().iter().map(|p| p["x"].as_f64().unwrap()).collect();
    assert_eq!((places[0]["kind"].as_str(), places[0]["height"].as_f64(), xs), (Some("slot"), Some(1050.0), vec![0.0, 250.0, 500.0]));
    let panel = run(&mut s, "place_accessory", json!({ "enclosure": "+Z1", "part": "SJ.2CPX054002R9999", "face": "plate", "x": 250, "y": 0 })).unwrap();
    // With its seven mounting rails.
    assert_eq!(panel["kind"], "mounting_plate");
    let e = s.project().unwrap().layout.enclosures.iter().find(|e| e.name == "+Z1").unwrap();
    assert_eq!(e.items.iter().filter(|i| i.kind == panel::ItemKind::Rail && i.mounted_on == panel["id"].as_u64().unwrap()).count(), 7);
    let places = run(&mut s, "fitting_places", json!({ "enclosure": "+Z1", "part": "SJ.2CPX054002R9999" })).unwrap();
    assert_eq!(places.as_array().unwrap().len(), 2);
    // Its plastic cover taken off.
    let id = panel["id"].as_u64().unwrap();
    assert_eq!(panel["uncovered"], false);
    let item = run(&mut s, "set_panel_item", json!({ "enclosure": "+Z1", "id": id, "cover": false })).unwrap();
    assert_eq!(item["uncovered"], true);
    // The insulating frame CZ3 that joins cabinets: only into the openings of the side
    // walls, placed by hand into the nearest one.
    let frames = run(&mut s, "fitting_places", json!({ "enclosure": "+Z1", "part": "SJ.2CPX052461R9999" })).unwrap();
    let kinds: Vec<(&str, &str)> = frames.as_array().unwrap().iter().map(|p| (p["kind"].as_str().unwrap(), p["face"].as_str().unwrap())).collect();
    assert_eq!(kinds, [("opening", "left"), ("opening", "right"), ("opening", "left"), ("opening", "right")]);
    let frame = run(&mut s, "place_accessory", json!({ "enclosure": "+Z1", "part": "SJ.2CPX052461R9999", "face": "left", "x": 100, "y": 100 })).unwrap();
    assert_eq!((frame["x"].as_f64(), frame["y"].as_f64(), frame["h"].as_f64()), (Some(5.0), Some(71.0), Some(232.0)), "the upper one");
    // A cabinet attached there: a new one like it, left of it.
    let r = run(&mut s, "attach_enclosure", json!({ "enclosure": "+Z1", "id": frame["id"] })).unwrap();
    assert_eq!((r["attached"].as_str(), r["lineup"].clone()), (Some("+Z2"), json!(["+Z2", "+Z1"])));
    assert!(run(&mut s, "attach_enclosure", json!({ "enclosure": "+Z1", "id": id })).is_err(), "the panel is no frame");
    // All covers at once.
    let r = run(&mut s, "set_covers", json!({ "cover": true })).unwrap();
    assert_eq!((r["changed"].as_u64(), r["fitted"].as_u64(), r["off"].as_u64()), (Some(1), Some(1), Some(0)));
    let r = run(&mut s, "set_covers", json!({ "enclosure": "+Z1", "cover": false })).unwrap();
    assert_eq!((r["changed"].as_u64(), r["off"].as_u64()), (Some(1), Some(1)));
    // Fits nothing in the demo cabinet.
    assert_eq!(run(&mut s, "fitting_places", json!({ "enclosure": "+CAB1", "part": "SJ.2CPX054002R9999" })).unwrap(), json!([]));
    assert!(run(&mut s, "fitting_places", json!({ "enclosure": "+CAB1", "part": "NO.SUCH" })).unwrap_err().contains("Unknown part"));
}

#[test]
fn a_device_is_fitted_with_a_drilling_pattern_of_its_part() {
    use openecraft_core::parts::{DrillingPattern, Part};
    let mut s = demo();
    let prj = s.project_mut().unwrap();
    let mut part = Part { number: "X.CB".into(), width: 90.0, height: 150.0, ..Default::default() };
    part.mounting_data.patterns = vec![DrillingPattern { name: "REAR".into(), holes: vec![[15.0, 10.0]], ..Default::default() }];
    prj.parts.push(Part { number: "X.OTHER".into(), ..part.clone() });
    prj.parts.push(Part { number: "X.PLAIN".into(), mounting_data: Default::default(), ..part.clone() });
    prj.parts.push(part);
    let id = prj.new_id();
    let name = prj.layout.enclosures[0].name.clone();
    prj.layout.enclosures[0].items.push(PanelItem { id, kind: panel::ItemKind::Device, part: "X.CB".into(), x: 100.0, y: 100.0, w: 90.0, h: 150.0, d: 80.0, ..Default::default() });
    let it = run(&mut s, "set_panel_item", json!({ "enclosure": name, "id": id, "pattern": "REAR" })).unwrap();
    assert_eq!((it["pattern"].as_str(), &it["patterns"]), (Some("REAR"), &json!(["REAR"])));
    let before = s.project().unwrap().to_json();
    assert!(run(&mut s, "set_panel_item", json!({ "enclosure": name, "id": id, "pattern": "TURNED" })).unwrap_err().contains("no drilling pattern TURNED"));
    assert_eq!(s.project().unwrap().to_json(), before);
    // Another part with the pattern keeps it, one without drops it.
    let it = run(&mut s, "set_panel_item", json!({ "enclosure": name, "id": id, "part": "X.OTHER" })).unwrap();
    assert_eq!(it["pattern"], "REAR");
    let it = run(&mut s, "set_panel_item", json!({ "enclosure": name, "id": id, "part": "X.PLAIN" })).unwrap();
    assert_eq!((&it["pattern"], &it["patterns"]), (&json!(""), &json!([])));
    run(&mut s, "set_panel_item", json!({ "enclosure": name, "id": id, "part": "X.CB", "pattern": "REAR" })).unwrap();
    let it = run(&mut s, "set_panel_item", json!({ "enclosure": name, "id": id, "pattern": "" })).unwrap();
    assert_eq!(it["pattern"], "");
    // A variant has the patterns of its base.
    s.project_mut().unwrap().parts.push(Part { number: "X.VAR".into(), variant_of: "X.CB".into(), ..Default::default() });
    run(&mut s, "set_panel_item", json!({ "enclosure": name, "id": id, "part": "X.VAR" })).unwrap();
    let it = run(&mut s, "set_panel_item", json!({ "enclosure": name, "id": id, "pattern": "REAR" })).unwrap();
    assert_eq!((it["pattern"].as_str(), &it["patterns"]), (Some("REAR"), &json!(["REAR"])));
}

#[test]
fn a_device_snaps_by_a_pair_of_points_onto_a_rail_and_reloads_as_it_was() {
    use openecraft_core::{archive, storage};
    let mut prj = Project::default();
    let rail = |id, y| PanelItem { id, kind: panel::ItemKind::Rail, x: 20.0, y, w: 400.0, h: 35.0, d: 7.5, ..Default::default() };
    let device = PanelItem { id: 903, kind: panel::ItemKind::Device, tag: "-K1".into(), x: 200.0, y: 210.0, w: 40.0, h: 90.0, d: 60.0, ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 900, name: "+C1".into(), items: vec![rail(901, 50.0), rail(902, 250.0), device], ..Default::default() });
    let mut s = with_project(prj);
    let read = |s: &mut Session, id: u64| run(s, "list_mounting_points", json!({ "enclosure": "+C1", "id": id })).unwrap()[0].clone();
    let end = read(&mut s, 902)["receivers"].as_array().unwrap().iter().find(|r| r["key"] == "end").unwrap()["at"].clone();
    assert_eq!(end, json!([420.0, 267.5, 7.5]));
    assert!(read(&mut s, 903).get("pair").is_none());
    // The nearest rail, by the right edge of the device on the right end of the rail.
    let it = run(&mut s, "mount_panel_item", json!({ "enclosure": "+C1", "id": 903, "handle": "end", "receiver": "end" })).unwrap();
    assert_eq!((&it["mounted_on"], &it["x"], &it["y"], &it["handle"], &it["receiver"]), (&json!(902), &json!(380.0), &json!(222.5), &json!("end"), &json!("end")));
    let mounted = read(&mut s, 903);
    assert_eq!(mounted["handles"].as_array().unwrap().iter().find(|h| h["key"] == "end").unwrap()["at"], end);
    assert_eq!(mounted["pair"], json!({ "support": 902, "rail": 902, "handle": "end", "receiver": "end", "holds": true }));
    // As a project folder and as one file.
    let prj = s.project().unwrap().clone();
    let (folder, _) = storage::join(&storage::split(&prj).unwrap()).unwrap();
    assert_eq!(folder.layout, prj.layout);
    let (file, _) = archive::read_project(prj.to_json().as_bytes()).unwrap();
    assert_eq!(file.layout, prj.layout);
    // The rail takes the device along; moved along the rail it leaves the point.
    run(&mut s, "set_panel_item", json!({ "enclosure": "+C1", "id": 902, "y": 300 })).unwrap();
    assert_eq!(read(&mut s, 903)["pair"]["holds"], true);
    let it = run(&mut s, "set_panel_item", json!({ "enclosure": "+C1", "id": 903, "x": 100 })).unwrap();
    assert_eq!((&it["mounted_on"], &it["handle"]), (&json!(902), &json!("")));
    // Refused without a change.
    let before = s.project().unwrap().to_json();
    for bad in [json!({ "id": 903, "handle": "start", "receiver": "end" }), json!({ "id": 901 }), json!({ "id": 1 }), json!({ "id": 903, "offset": -1 }), json!({ "id": 903, "handle": "top" })] {
        let mut args = bad.clone();
        args["enclosure"] = json!("+C1");
        assert!(run(&mut s, "mount_panel_item", args).is_err(), "{bad}");
    }
    assert_eq!(s.project().unwrap().to_json(), before);
}

#[test]
fn dimensions_of_the_layout_follow_their_items_reload_and_outlive_them() {
    use openecraft_core::{archive, storage};
    let mut prj = Project::default();
    let device = |id, tag: &str, x| PanelItem { id, kind: panel::ItemKind::Device, tag: tag.into(), x, y: 210.0, w: 40.0, h: 90.0, d: 60.0, ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 900, name: "+C1".into(), items: vec![device(901, "-K1", 100.0), device(902, "-K2", 200.0)], ..Default::default() });
    let mut s = with_project(prj);
    let added = run(&mut s, "add_panel_dimension", json!({ "enclosure": "+C1", "kind": "horizontal", "item": 901, "point": "top_right", "other": 902 })).unwrap();
    assert_eq!((&added["text"], &added["face"], &added["b"]["on"]["point"]), (&json!("60"), &json!("plate"), &json!("top_left")));
    let door = run(&mut s, "add_panel_dimension", json!({ "enclosure": "+C1", "face": "door", "kind": "vertical", "x1": 0, "y1": 10, "x2": 50, "y2": 35.5, "offset": -20 })).unwrap();
    assert_eq!((&door["text"], &door["offset"]), (&json!("25.5"), &json!(-20.0)));
    run(&mut s, "set_panel_item", json!({ "enclosure": "+C1", "id": 902, "x": 238.1 })).unwrap();
    run(&mut s, "set_layout_units", json!({ "units": "fraction" })).unwrap();
    let texts = |s: &mut Session| -> Vec<String> { run(s, "list_panel_dimensions", json!({ "enclosure": "+C1" })).unwrap()["dimensions"].as_array().unwrap().iter().map(|d| d["text"].as_str().unwrap().to_string()).collect() };
    assert_eq!(texts(&mut s), ["3 7/8\"", "1\""]);
    // As a project folder and as one file.
    let prj = s.project().unwrap().clone();
    let (folder, _) = storage::join(&storage::split(&prj).unwrap()).unwrap();
    assert_eq!(folder.layout, prj.layout);
    let (file, _) = archive::read_project(prj.to_json().as_bytes()).unwrap();
    assert_eq!(file.layout, prj.layout);

    let id = added["id"].clone();
    let edited = run(&mut s, "edit_panel_dimension", json!({ "enclosure": "+C1", "id": id, "kind": "aligned", "offset": 55 })).unwrap();
    assert_eq!((&edited["kind"], &edited["offset"], &edited["a"]), (&json!("aligned"), &json!(55.0), &json!({ "x": 140.0, "y": 210.0, "on": { "item": 901, "point": "top_right" } })));
    let edited = run(&mut s, "edit_panel_dimension", json!({ "enclosure": "+C1", "id": door["id"], "x2": 50, "y2": 61.8 })).unwrap();
    assert_eq!((&edited["a"]["y"], &edited["length"]), (&json!(10.0), &json!(51.8f32)));
    assert!(run(&mut s, "edit_panel_dimension", json!({ "enclosure": "+C1", "id": door["id"], "x2": 50, "y2": 10 })).is_err(), "no distance");
    // An item that goes leaves its end where it was, and undo gives both back (`step` checks it).
    let gone = crate::builtin::step_testing::step(&s.plugins, s.project().unwrap(), "delete_panel_items", json!({ "enclosure": "+C1", "ids": [902] }), true, &[]);
    let d = &gone.layout.enclosures[0].face_dimensions[0];
    assert_eq!((d.b.at, d.b.on.as_ref()), (p(238.1, 210.0), None));
    run(&mut s, "delete_panel_dimension", json!({ "enclosure": "+C1", "id": door["id"] })).unwrap();
    assert_eq!(texts(&mut s), ["3 7/8\""]);
    // Refused without a change.
    let before = s.project().unwrap().to_json();
    for (name, bad) in [
        ("add_panel_dimension", json!({ "item": 901 })),
        ("add_panel_dimension", json!({ "item": 901, "x1": 5, "y1": 5, "other": 902 })),
        ("add_panel_dimension", json!({ "item": 901, "other": 1 })),
        ("add_panel_dimension", json!({ "item": 901, "other": 902, "other_point": "nose" })),
        ("add_panel_dimension", json!({ "item": 901, "other": 902, "kind": "vertical" })),
        ("add_panel_dimension", json!({ "item": 901, "other": 902, "kind": "round" })),
        ("add_panel_dimension", json!({ "item": 901, "other": 902, "face": "wall_9" })),
        ("edit_panel_dimension", json!({ "id": 1 })),
        ("set_layout_units", json!({ "units": "feet" })),
    ] {
        let mut args = bad.clone();
        args["enclosure"] = json!("+C1");
        assert!(run(&mut s, name, args).is_err(), "{name} {bad}");
    }
    assert_eq!(s.project().unwrap().to_json(), before);
}

#[test]
fn a_constraint_of_each_kind_reloads_as_it_was_and_is_broken_by_a_move() {
    use openecraft_core::{archive, storage};
    let mut prj = Project::default();
    let device = |id, tag: &str, x| PanelItem { id, kind: panel::ItemKind::Device, tag: tag.into(), x, y: 210.0, w: 40.0, h: 90.0, d: 60.0, ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 900, name: "+C1".into(), items: vec![device(901, "-K1", 100.0), device(902, "-K2", 100.0)], ..Default::default() });
    let mut s = with_project(prj);
    let add = |s: &mut Session, extra: Value| {
        let mut args = json!({ "enclosure": "+C1", "item": 901 });
        args.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        run(s, "add_constraint", args)
    };
    for c in [
        json!({ "kind": "coincide", "other": 902, "point": "end", "other_point": "end" }),
        json!({ "kind": "align", "other": 902, "axis": "x" }),
        json!({ "kind": "distance", "other": 902 }),
        json!({ "kind": "offset", "other": 902, "axis": "x", "value": 0 }),
        json!({ "kind": "angle", "other": 902, "value": 360 }),
        json!({ "kind": "fix" }),
    ] {
        let added = add(&mut s, c.clone()).unwrap();
        assert_eq!((&added["state"], &added["driving"]), (&json!("satisfied"), &json!(true)), "{c}");
    }
    let states = |s: &mut Session| -> Vec<String> { run(s, "list_constraints", json!({ "enclosure": "+C1" })).unwrap().as_array().unwrap().iter().map(|c| c["state"].as_str().unwrap().to_string()).collect() };
    assert_eq!(states(&mut s), ["satisfied"; 6]);
    // As a project folder and as one file.
    let prj = s.project().unwrap().clone();
    assert_eq!(prj.layout.enclosures[0].constraints.len(), 6);
    let (folder, _) = storage::join(&storage::split(&prj).unwrap()).unwrap();
    assert_eq!(folder.layout, prj.layout);
    let (file, _) = archive::read_project(prj.to_json().as_bytes()).unwrap();
    assert_eq!(file.layout, prj.layout);
    // A move is not stopped; the check reports what it breaks.
    let found = |s: &Session| s.plugins.check(s.project().unwrap(), &openecraft_core::analysis::Analysis::build(s.project().unwrap())).iter().filter(|i| i.check == "layout_constraints").count();
    assert_eq!(found(&s), 0);
    run(&mut s, "set_panel_item", json!({ "enclosure": "+C1", "id": 902, "x": 130 })).unwrap();
    assert_eq!(states(&mut s), ["broken", "broken", "broken", "broken", "satisfied", "satisfied"]);
    assert_eq!(found(&s), 4);
    // The distance takes the new place, the offset only measures.
    let id = |s: &Session, i: usize| s.project().unwrap().layout.enclosures[0].constraints[i].id;
    let (distance, offset) = (id(&s, 2), id(&s, 3));
    assert_eq!(run(&mut s, "edit_constraint", json!({ "enclosure": "+C1", "id": distance, "value": 30 })).unwrap()["state"], "satisfied");
    let measuring = run(&mut s, "edit_constraint", json!({ "enclosure": "+C1", "id": offset, "driving": false })).unwrap();
    assert_eq!((&measuring["state"], &measuring["measured"]), (&json!("broken"), &json!(30.0)));
    assert_eq!(found(&s), 2);
    run(&mut s, "delete_constraint", json!({ "enclosure": "+C1", "id": distance })).unwrap();
    assert_eq!(states(&mut s).len(), 5);
    // Refused without a change.
    let before = s.project().unwrap().to_json();
    for bad in [
        json!({ "kind": "glue", "other": 902 }),
        json!({ "kind": "coincide" }),
        json!({ "kind": "coincide", "other": 901, "point": "end" }),
        json!({ "kind": "coincide", "other": 1 }),
        json!({ "kind": "coincide", "other": 902, "point": "corner" }),
        json!({ "kind": "coincide", "other": 902, "value": 5 }),
        json!({ "kind": "coincide", "other": 902, "axis": "x" }),
        json!({ "kind": "align", "other": 902 }),
        json!({ "kind": "offset", "other": 902, "axis": "w" }),
        json!({ "kind": "distance", "other": 902, "value": -1 }),
        json!({ "kind": "fix", "other": 902 }),
    ] {
        assert!(add(&mut s, bad.clone()).is_err(), "{bad}");
    }
    assert!(run(&mut s, "edit_constraint", json!({ "enclosure": "+C1", "id": distance, "value": 30 })).is_err());
    assert_eq!(s.project().unwrap().to_json(), before);
}

#[test]
fn a_device_placed_anew_keeps_its_constraints() {
    let mut s = demo();
    let e = s.project().unwrap().layout.enclosures.iter().find(|e| e.items.iter().filter(|i| i.kind == panel::ItemKind::Device && !i.tag.is_empty()).count() > 1).unwrap().clone();
    let devices: Vec<PanelItem> = e.items.iter().filter(|i| i.kind == panel::ItemKind::Device && !i.tag.is_empty()).take(2).cloned().collect();
    run(&mut s, "add_constraint", json!({ "enclosure": e.name, "kind": "distance", "item": devices[0].id, "other": devices[1].id })).unwrap();
    let placed = run(&mut s, "place_cabinet_device", json!({ "enclosure": e.name, "tag": devices[0].tag, "x": 300, "y": 300 })).unwrap();
    assert_ne!(placed["id"], devices[0].id);
    let c = run(&mut s, "list_constraints", json!({ "enclosure": e.name })).unwrap()[0].clone();
    assert_eq!(c["refs"][0]["item"], placed["id"]);
    assert!(c["measured"].is_number());
}

#[test]
fn accessories_items_and_arranging() {
    let mut s = demo();
    let g = run(&mut s, "place_accessory", json!({ "enclosure": "+CAB1", "part": "GEN.GLAND-M25", "face": "bottom", "anchor_x": "center:0", "y": 60 })).unwrap();
    assert_eq!((g["face"].as_str(), g["fastening"].as_str()), (Some("bottom"), Some("clip")));
    assert_eq!(g["x"], (600.0 - 36.0) / 2.0);
    assert!(run(&mut s, "place_accessory", json!({ "enclosure": "+CAB1", "part": "GEN.HANDLE-SWING", "face": "roof" })).unwrap_err().contains("cannot be mounted"));
    assert!(run(&mut s, "place_accessory", json!({ "enclosure": "+CAB1", "part": "GEN.GLAND-M25", "face": "lid" })).unwrap_err().contains("Unknown face"));
    let id = g["id"].as_u64().unwrap();
    let r = run(&mut s, "arrange_panel_items", json!({ "enclosure": "+CAB1", "ids": [id], "action": "pattern", "columns": 4, "pitch_x": 50 })).unwrap();
    assert_eq!(r["created"].as_array().unwrap().len(), 3);
    let m = run(&mut s, "set_panel_item", json!({ "enclosure": "+CAB1", "id": id, "fastening": "rivet_nut", "anchor_y": "end:40" })).unwrap();
    assert_eq!((m["fastening"].as_str(), m["anchor"][1].as_str()), (Some("rivet_nut"), Some("end:40")));
    assert!(run(&mut s, "arrange_panel_items", json!({ "enclosure": "+CAB1", "ids": [id], "action": "spin" })).unwrap_err().contains("Unknown action"));
}

#[test]
fn assemblies_and_macros() {
    let mut s = demo();
    let list = run(&mut s, "list_panel_macros", json!({})).unwrap();
    assert!(list.as_array().unwrap().iter().any(|m| m["name"] == "Filter fan with outlet filter" && m["faces"] == json!(["left", "right"])));
    let r = run(&mut s, "insert_panel_macro", json!({ "enclosure": "+CAB1", "macro": "Cable entry 5 x M25", "x": 100, "y": 60 })).unwrap();
    let ids: Vec<u64> = r["items"].as_array().unwrap().iter().map(|i| i["id"].as_u64().unwrap()).collect();
    assert_eq!(ids.len(), 5);
    let e = &run(&mut s, "list_enclosures", json!({ "enclosure": "+CAB1" })).unwrap()[0];
    assert_eq!(e["assemblies"][0]["items"].as_array().unwrap().len(), 5);
    run(&mut s, "save_panel_macro", json!({ "enclosure": "+CAB1", "ids": &ids[..2], "name": "Two glands" })).unwrap();
    let list = run(&mut s, "list_panel_macros", json!({})).unwrap();
    assert_eq!(list[0]["name"], "Two glands");
    assert_eq!(list[0]["built_in"], false);
    let g = run(&mut s, "group_panel_items", json!({ "enclosure": "+CAB1", "ids": ids })).unwrap();
    assert_eq!(g["group"], 0);
    let e = &run(&mut s, "list_enclosures", json!({ "enclosure": "+CAB1" })).unwrap()[0];
    assert!(e["assemblies"].as_array().unwrap().is_empty());
}

#[test]
fn copying_items() {
    let mut s = demo();
    let e = &s.project().unwrap().layout.enclosures[0];
    let rail = e.items.iter().find(|i| i.kind == panel::ItemKind::Rail).unwrap().id;
    let device = e.items.iter().find(|i| i.kind == panel::ItemKind::Device).unwrap().id;
    let before = e.items.len();
    let r = run(&mut s, "copy_panel_items", json!({ "enclosure": "+CAB1", "ids": [rail, device], "x": 10, "y": 20, "face": "door" })).unwrap();
    assert_eq!(r["devices_left_out"], 1);
    let items = r["items"].as_array().unwrap();
    assert!(items.iter().any(|i| i["kind"] == "rail") && items.iter().all(|i| i["face"] == "door" && i["kind"] != "device"));
    let min = |k: &str| items.iter().map(|i| i[k].as_f64().unwrap()).fold(f64::INFINITY, f64::min);
    assert_eq!((min("x"), min("y")), (10.0, 20.0));
    assert_eq!(s.project().unwrap().layout.enclosures[0].items.len(), before + items.len());
    assert!(run(&mut s, "copy_panel_items", json!({ "enclosure": "+CAB1", "ids": [device], "x": 0, "y": 0 })).unwrap_err().contains("Nothing to copy"));
    assert!(run(&mut s, "copy_panel_items", json!({ "enclosure": "+CAB1", "ids": [rail], "x": 0, "y": 0, "to": "+NONE" })).is_err());
}

#[test]
fn cable_glands_are_added_automatically_or_on_request() {
    let mut s = demo();
    assert_eq!(run(&mut s, "set_auto_glands", json!({ "on": false })).unwrap()["auto_glands"], false);
    assert!(!s.project().unwrap().layout.auto_glands);
    // Without its gland the demo's motor cable leaves +CAB1 through none: one is added.
    let prj = s.project_mut().unwrap();
    prj.layout.enclosures[0].items.retain(|i| !i.part.starts_with("GEN.GLAND"));
    let added = run(&mut s, "add_cable_glands", json!({})).unwrap();
    let list = added["added"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{added}");
    assert_eq!(list[0]["enclosure"], "+CAB1");
    assert!(list[0]["part"].as_str().unwrap().starts_with("GEN.GLAND-M"));
    assert!(run(&mut s, "add_cable_glands", json!({})).unwrap()["added"].as_array().unwrap().is_empty());
    assert_eq!(run(&mut s, "set_auto_glands", json!({ "on": true })).unwrap()["auto_glands"], true);
}

#[test]
fn the_panel_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::Chain;
    let mut c = Chain::new(demo().project().unwrap().clone());
    let part = c.prj.layout.find_device("-X1").unwrap().1.part.clone();
    let cabinet = openecraft_core::parts::bundled::load("striebel_john").unwrap().parts.into_iter().find(|p| p.number == "SJ.2CPX052032R9999").unwrap();
    c.prj.parts.push(cabinet);
    let item_of = |c: &Chain, enclosure: &str, part: &str| c.prj.layout.enclosures.iter().find(|e| e.name == enclosure).unwrap().items.iter().rev().find(|i| i.part == part).unwrap().id;
    // A cabinet with its distribution panel, a cover and an attached cabinet.
    c.step("add_enclosure", json!({ "name": "+Z1", "part": "SJ.2CPX052032R9999" }));
    c.step("place_accessory", json!({ "enclosure": "+Z1", "part": "SJ.2CPX054002R9999", "face": "plate", "x": 250, "y": 0 }));
    let plate = item_of(&c, "+Z1", "SJ.2CPX054002R9999");
    c.step("set_panel_item", json!({ "enclosure": "+Z1", "id": plate, "cover": false }));
    c.step("place_accessory", json!({ "enclosure": "+Z1", "part": "SJ.2CPX052461R9999", "face": "left", "x": 100, "y": 100 }));
    let frame = item_of(&c, "+Z1", "SJ.2CPX052461R9999");
    c.step("attach_enclosure", json!({ "enclosure": "+Z1", "id": frame }));
    c.step("set_covers", json!({ "cover": true }));
    // Bayed enclosures with a passage, moved in the tree.
    c.step("add_enclosure", json!({ "name": "+CAB2" }));
    c.step("bay_enclosure", json!({ "enclosure": "+CAB2", "right_of": "+CAB1" }));
    c.step("add_cable_passage", json!({ "enclosure": "+CAB1", "y": 200, "diameter": 50 }));
    c.step("set_enclosure", json!({ "enclosure": "+CAB2", "door_hinge": "right" }));
    c.step("bay_enclosure", json!({ "enclosure": "+CAB2" }));
    c.step("move_enclosure", json!({ "enclosure": "+CAB2", "to": "+CAB1" }));
    // Items.
    c.step("place_mounting_plate", json!({ "enclosure": "+CAB2", "width": 20, "height": 40 }));
    let id = c.prj.layout.enclosures.iter().find(|e| e.name == "+CAB2").unwrap().items.last().unwrap().id;
    c.step("set_panel_item", json!({ "enclosure": "+CAB2", "id": id, "rotation": -90 }));
    c.step("arrange_panel_items", json!({ "enclosure": "+CAB2", "ids": [id], "action": "rotate" }));
    for x in [100, 300] {
        c.step("place_profile", json!({ "enclosure": "+CAB2", "part": "GEN.RAIL-TS35-1M", "x": x, "y": 400, "length": 120 }));
    }
    let rails: Vec<u64> = c.prj.layout.enclosures.iter().find(|e| e.name == "+CAB2").unwrap().items.iter().filter(|i| i.kind == panel::ItemKind::Rail).map(|i| i.id).collect();
    for more in [json!({ "action": "length", "length": 150 }), json!({ "action": "pack_left", "gap": 5 }), json!({ "action": "fit", "gap": 5 })] {
        let mut args = json!({ "enclosure": "+CAB2", "ids": rails });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        c.step("arrange_panel_items", args);
    }
    c.step("place_panel_device", json!({ "enclosure": "+CAB2", "tag": "-X1", "part": part, "single_part": true, "width": 8, "height": 50, "depth": 30 }));
    c.step("place_devices_in_row", json!({ "enclosure": "+CAB2", "tags": ["-K1"], "x": 200, "y": 300, "direction": "bottom" }));
    c.step("place_cabinet_device", json!({ "enclosure": "+CAB2", "tag": "-K1", "x": 50, "y": 50 }));
    c.prj.parts.push(openecraft_core::parts::Part { number: "X.VFD".into(), group: "Drives".into(), width: 90.0, height: 180.0, depth: 120.0, ..Default::default() });
    c.step("place_part_device", json!({ "enclosure": "+CAB2", "part": "X.VFD", "x": 400, "y": 50 }));
    let e = c.prj.layout.enclosures.iter().find(|e| e.name == "+CAB1").unwrap();
    let (rail, device) = (e.items.iter().find(|i| i.kind == panel::ItemKind::Rail).unwrap().id, e.items.iter().find(|i| i.kind == panel::ItemKind::Device).unwrap().id);
    c.step("copy_panel_items", json!({ "enclosure": "+CAB1", "ids": [rail, device], "x": 10, "y": 20, "face": "door" }));
    c.step("mount_panel_item", json!({ "enclosure": "+CAB1", "id": device, "rail": rail, "receiver": "center" }));
    // Constraints.
    c.step("add_constraint", json!({ "enclosure": "+CAB1", "kind": "distance", "item": rail, "other": device }));
    let constraint = c.prj.layout.enclosures.iter().find(|e| e.name == "+CAB1").unwrap().constraints[0].id;
    c.step("edit_constraint", json!({ "enclosure": "+CAB1", "id": constraint, "value": 5 }));
    c.step("delete_constraint", json!({ "enclosure": "+CAB1", "id": constraint }));
    // Dimensions; an item that goes leaves its end where it was.
    c.step("add_panel_dimension", json!({ "enclosure": "+CAB1", "item": rail, "x2": 0, "y2": 0 }));
    let dimension = c.prj.layout.enclosures.iter().find(|e| e.name == "+CAB1").unwrap().face_dimensions[0].id;
    c.step("edit_panel_dimension", json!({ "enclosure": "+CAB1", "id": dimension, "offset": 5 }));
    c.step("set_layout_units", json!({ "units": "in" }));
    c.step("delete_panel_dimension", json!({ "enclosure": "+CAB1", "id": dimension }));
    // Saved views.
    c.step("save_layout_view", json!({ "view": "Front", "enclosure": "+CAB1", "yaw": 0, "pitch": 0 }));
    c.step("set_layout_view", json!({ "view": "Front", "new_name": "From the front", "home": true }));
    c.step("delete_layout_view", json!({ "view": "From the front" }));
    // Macros and groups.
    c.step("insert_panel_macro", json!({ "enclosure": "+CAB1", "macro": "Cable entry 5 x M25", "x": 100, "y": 60 }));
    let ids: Vec<u64> = c.prj.layout.enclosures.iter().find(|e| e.name == "+CAB1").unwrap().items.iter().rev().take(5).map(|i| i.id).collect();
    c.step("save_panel_macro", json!({ "enclosure": "+CAB1", "ids": &ids[..2], "name": "Two glands" }));
    c.step("insert_panel_macro", json!({ "enclosure": "+CAB1", "macro": "Two glands", "x": 300, "y": 60 }));
    c.step("save_panel_macro", json!({ "enclosure": "+CAB1", "ids": &ids[..3], "name": "Two glands", "update": true }));
    c.step("update_panel_macro", json!({ "macro": "Cable entry 5 x M25" }));
    c.step("group_panel_items", json!({ "enclosure": "+CAB1", "ids": ids }));
    // Cable glands.
    c.step("set_auto_glands", json!({ "on": false }));
    c.prj.layout.enclosures.iter_mut().for_each(|e| e.items.retain(|i| !i.part.starts_with("GEN.GLAND")));
    c.step("add_cable_glands", json!({}));
    // Mounting planes.
    c.step("add_mounting_plane", json!({ "enclosure": "+CAB2", "name": "Chain plane", "width": 200, "height": 200, "distance": 50 }));
    c.step("set_mounting_plane", json!({ "enclosure": "+CAB2", "plane": "Chain plane", "distance": 80 }));
    c.step("remove_mounting_plane", json!({ "enclosure": "+CAB2", "plane": "Chain plane" }));
    // Cutouts.
    c.step("place_cutout", json!({ "enclosure": "+CAB1", "x": 400, "y": 700, "shape": "hexagon", "diameter": 30 }));
    let cut = c.prj.layout.enclosures.iter().find(|e| e.name == "+CAB1").unwrap().items.last().unwrap().id;
    c.step("set_panel_item", json!({ "enclosure": "+CAB1", "id": cut, "shape": "slot", "width": 50, "angle": 20 }));
    c.step("delete_panel_items", json!({ "enclosure": "+CAB1", "ids": [cut] }));
    // Profiles, deleting and renaming.
    c.step("place_profile", json!({ "enclosure": "+CAB1", "part": "GEN.RAIL-TS35-1M", "x": 40, "y": 640, "length": 120 }));
    let profile = c.prj.layout.enclosures.iter().find(|e| e.name == "+CAB1").unwrap().items.last().unwrap().id;
    c.step("delete_panel_items", json!({ "enclosure": "+CAB1", "ids": [profile] }));
    c.step("rename_enclosure", json!({ "enclosure": "+CAB2", "new_name": "+CAB9" }));
    c.step("add_mounting_plane", json!({ "enclosure": "+CAB1", "name": "Template sheet" }));
    c.step("take_over_enclosure", json!({ "enclosure": "+CAB9", "template": "+CAB1" }));
    let reads = [
        ("get_panel_points", json!({ "enclosure": "+CAB1" })),
        ("list_enclosures", json!({})),
        ("enclosure_weight", json!({})),
        ("list_compartments", json!({ "enclosure": "+CAB1" })),
        ("fitting_places", json!({ "enclosure": "+CAB1", "part": "GEN.GLAND-M25" })),
        ("list_panel_macros", json!({})),
        ("similar_enclosures", json!({ "enclosure": "+CAB1" })),
        ("list_mounting_planes", json!({})),
        ("list_mounting_points", json!({ "enclosure": "+CAB1" })),
        ("list_constraints", json!({ "enclosure": "+CAB1" })),
        ("list_panel_dimensions", json!({ "enclosure": "+CAB1" })),
        ("list_layout_views", json!({})),
    ];
    c.reads(CTX_COMMANDS, &reads);
    c.covers(CTX_COMMANDS);
}

#[test]
fn a_rail_goes_onto_the_corner_of_a_plate_and_an_accessory_by_its_drill_hole() {
    use openecraft_core::{archive, storage};
    let mut prj = Project::default();
    let part = openecraft_core::parts::Part { number: "FAN".into(), width: 60.0, height: 40.0, depth: 20.0, tech_data: "Mounting holes: M4: 5,5; 50,30".into(), ..Default::default() };
    prj.parts.push(part);
    let plate = PanelItem { id: 901, kind: panel::ItemKind::MountingPlate, x: 100.0, y: 100.0, w: 300.0, h: 400.0, d: 3.0, ..Default::default() };
    let rail = PanelItem { id: 902, kind: panel::ItemKind::Rail, x: 20.0, y: 50.0, w: 200.0, h: 35.0, d: 7.5, ..Default::default() };
    let fan = PanelItem { id: 903, kind: panel::ItemKind::Accessory, part: "FAN".into(), x: 20.0, y: 600.0, w: 60.0, h: 40.0, d: 20.0, ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 900, name: "+C1".into(), width: 600.0, height: 800.0, depth: 300.0, items: vec![plate, rail, fan], ..Default::default() });
    let mut s = with_project(prj);
    // Without an item: the faces and plates with their points, of the accessory none.
    let all = run(&mut s, "list_mounting_points", json!({ "enclosure": "+C1" })).unwrap();
    let all = all.as_array().unwrap();
    assert!(all.iter().any(|i| i["id"] == 901 && i["receivers"].as_array().unwrap().len() == 9));
    assert!(all.iter().any(|i| i["id"] == 0 && i["face"] == "plate" && i["receivers"].as_array().unwrap().len() == 9));
    assert!(all.iter().all(|i| i["id"] != 903));
    let mount = |s: &mut Session, id: u64, support: u64, handle: &str, receiver: &str| run(s, "mount_panel_item", json!({ "enclosure": "+C1", "id": id, "support": support, "handle": handle, "receiver": receiver }));
    let it = mount(&mut s, 902, 901, "left", "top_left").unwrap();
    assert_eq!((&it["x"], &it["y"], &it["mounted_on"]), (&json!(100.0), &json!(82.5), &json!(901)));
    let it = mount(&mut s, 903, 901, "hole2", "middle").unwrap();
    assert_eq!((&it["x"], &it["y"], &it["handle"]), (&json!(200.0), &json!(270.0), &json!("hole2")));
    let prj = s.project().unwrap().clone();
    let (folder, _) = storage::join(&storage::split(&prj).unwrap()).unwrap();
    assert_eq!(folder.layout, prj.layout);
    let (file, _) = archive::read_project(prj.to_json().as_bytes()).unwrap();
    assert_eq!(file.layout, prj.layout);
    let fan = run(&mut s, "list_mounting_points", json!({ "enclosure": "+C1", "id": 903 })).unwrap()[0].clone();
    assert_eq!(fan["pair"], json!({ "support": 901, "handle": "hole2", "receiver": "middle", "holds": true }));
    // Another field leaves the pair, a move along the plate ends it.
    let it = run(&mut s, "set_panel_item", json!({ "enclosure": "+C1", "id": 903, "depth": 25 })).unwrap();
    assert_eq!(it["handle"], "hole2");
    let it = run(&mut s, "set_panel_item", json!({ "enclosure": "+C1", "id": 903, "x": 210 })).unwrap();
    assert_eq!((&it["mounted_on"], &it["handle"]), (&json!(901), &json!("")));
    assert!(mount(&mut s, 902, 901, "right", "top_left").is_err());
    let it = mount(&mut s, 903, 0, "middle", "middle").unwrap();
    assert_eq!(it["mounted_on"], 0);
}

#[test]
fn mounting_planes_are_added_changed_listed_and_removed() {
    let mut s = with_project(Project::default());
    run(&mut s, "add_enclosure", json!({ "name": "+C1", "width": 600, "height": 800, "depth": 300 })).unwrap();
    let plate = run(&mut s, "add_mounting_plane", json!({ "enclosure": "+C1", "x": 50, "y": 100, "width": 300, "height": 400, "distance": 60, "standoff_part": "P.STANDOFF" })).unwrap();
    assert_eq!((plate["name"].as_str(), plate["kind"].as_str(), plate["parallel_to"].as_str()), (Some("Plate 1"), Some("plate"), Some("plate")));
    assert_eq!(plate["standoffs"], 4);
    assert_eq!(plate["faces"][0]["face"], "plane1a");
    assert_eq!(plate["faces"][1]["title"], "Plate 1 from behind");
    let frame = run(&mut s, "add_mounting_plane", json!({ "enclosure": "+C1", "kind": "swing_frame", "parallel_to": "left", "hinge": "right", "name": "Frame" })).unwrap();
    assert_eq!((frame["parallel_to"].as_str(), frame["hinge"].as_str()), (Some("plate"), Some("right")));
    assert!(run(&mut s, "add_mounting_plane", json!({ "enclosure": "+C1", "name": "Frame" })).is_err());
    assert!(run(&mut s, "add_mounting_plane", json!({ "enclosure": "+C1", "parallel_to": "door" })).is_err());
    assert!(run(&mut s, "add_mounting_plane", json!({ "enclosure": "+C1", "kind": "shelf" })).is_err());
    // Items go onto its sides by their face keys and come back with them.
    let rear = run(&mut s, "place_panel_device", json!({ "enclosure": "+C1", "tag": "-K1", "face": "plane1b", "x": 10, "y": 20, "width": 40, "height": 50, "depth": 30 })).unwrap();
    assert_eq!(rear["face"], "plane1b");
    let id = rear["id"].as_u64().unwrap();
    let moved = run(&mut s, "set_panel_item", json!({ "enclosure": "+C1", "id": id, "face": "plane2a" })).unwrap();
    assert_eq!(moved["face"], "plane2a");
    run(&mut s, "set_panel_item", json!({ "enclosure": "+C1", "id": id, "face": "plane1b" })).unwrap();
    assert!(run(&mut s, "set_panel_item", json!({ "enclosure": "+C1", "id": id, "face": "plane3a" })).is_err());
    let e = &run(&mut s, "list_enclosures", json!({ "enclosure": "+C1" })).unwrap()[0];
    assert_eq!(e["planes"].as_array().unwrap().len(), 2);
    assert!(e["faces"].as_array().unwrap().iter().any(|f| f["face"] == "plane1b" && f["items"][0]["id"] == id));
    // Moving the plane moves what is on it: the item keeps its place on the sheet.
    let set = run(&mut s, "set_mounting_plane", json!({ "enclosure": "+C1", "plane": "Plate 1", "name": "Relays", "distance": 80 })).unwrap();
    assert_eq!((set["name"].as_str(), set["distance"].as_f64()), (Some("Relays"), Some(80.0)));
    {
        let prj = s.project().unwrap();
        let e = &prj.layout.enclosures[0];
        let it = e.item(id).unwrap();
        assert_eq!((it.x, it.y), (10.0, 20.0));
        assert_eq!(panel::item_box(e, it).1[2], panel::face_frame(e, Face::Plate)[0][2] + 80.0);
    }
    assert!(run(&mut s, "set_mounting_plane", json!({ "enclosure": "+C1", "plane": "2", "name": "Relays" })).is_err());
    assert_eq!(run(&mut s, "list_mounting_planes", json!({})).unwrap().as_array().unwrap().len(), 2);
    let gone = run(&mut s, "remove_mounting_plane", json!({ "enclosure": "+C1", "plane": "Relays" })).unwrap();
    assert_eq!((gone["removed"].as_str(), gone["items_removed"].as_u64()), (Some("Relays"), Some(1)));
    assert!(run(&mut s, "remove_mounting_plane", json!({ "enclosure": "+C1", "plane": "Relays" })).is_err());
    // A room has none.
    run(&mut s, "add_room", json!({ "name": "+R1", "width": 4000, "depth": 3000 })).unwrap();
    assert!(run(&mut s, "add_mounting_plane", json!({ "enclosure": "+R1" })).is_err());
}

#[test]
fn an_enclosure_says_when_the_model_of_its_part_is_not_used() {
    // A maker's enclosure of 400 × 500 × 200 mm whose 3D model is 600 mm high.
    let mut s = demo();
    let mut part = openecraft_core::parts::Part { number: "MAKER.BOX".into(), width: 400.0, height: 500.0, depth: 200.0, ..Default::default() };
    part.tech_data = "Enclosure system: compact".into();
    let mut mesh = openecraft_core::parts::Mesh3d::default();
    for tri in openecraft_core::parts::vec3::box_triangles([0.0; 3], [400.0, 600.0, 200.0]) {
        let base = mesh.vertices.len() as u32;
        mesh.vertices.extend(tri);
        mesh.triangles.push([base, base + 1, base + 2]);
    }
    part.model_3d = Some(mesh.into());
    s.project_mut().unwrap().parts.push(part);
    let e = run(&mut s, "add_enclosure", json!({ "name": "+BOX", "part": "MAKER.BOX" })).unwrap();
    assert_eq!(e["model_not_used"], "The 3D model of MAKER.BOX is 400 x 600 x 200 mm, the enclosure 400 x 500 x 200 mm: it is not used, the 3D view shows plain walls");
    let e = run(&mut s, "set_enclosure", json!({ "enclosure": "+BOX", "height": 600 })).unwrap();
    assert!(e["model_not_used"].is_null());
}

#[test]
fn the_form_of_separation_is_set_and_the_compartments_are_listed() {
    let mut s = with_project(Project::default());
    run(&mut s, "add_enclosure", json!({ "name": "+C1", "width": 600, "height": 800, "depth": 300 })).unwrap();
    let one = run(&mut s, "list_compartments", json!({ "enclosure": "+C1" })).unwrap();
    assert_eq!((one[0]["compartments"].as_array().unwrap().len(), &one[0]["separation"]), (1, &Value::Null));
    // A barrier across the whole inside, parallel to the roof: two compartments.
    let shelf = run(&mut s, "add_mounting_plane", json!({ "enclosure": "+C1", "kind": "barrier", "parallel_to": "roof", "x": -50, "y": -50, "width": 700, "height": 400, "distance": 200 })).unwrap();
    assert_eq!(shelf["kind"], "barrier");
    let set = run(&mut s, "set_enclosure", json!({ "enclosure": "+C1", "separation": "Form 2b" })).unwrap();
    assert_eq!(set["separation"], "2b");
    let two = run(&mut s, "list_compartments", json!({})).unwrap();
    assert_eq!((two[0]["compartments"].as_array().unwrap().len(), two[0]["separation"].as_str()), (2, Some("2b")));
    assert!(two[0]["problems"].as_array().unwrap().is_empty());
    assert!(run(&mut s, "set_enclosure", json!({ "enclosure": "+C1", "separation": "5" })).is_err());
    let cleared = run(&mut s, "set_enclosure", json!({ "enclosure": "+C1", "separation": "" })).unwrap();
    assert_eq!(cleared["separation"], Value::Null);
}

#[test]
fn the_panel_reads_answer_as_before_and_a_failing_one_changes_nothing() {
    use crate::builtin::step_testing::{attempt, refused, setup};
    let (p, prj) = setup();
    let read = |name: &str, args| attempt(&p, &prj, name, args).0.unwrap();
    let enclosures = read("list_enclosures", json!({}));
    assert_eq!(enclosures.as_array().unwrap().len(), prj.layout.enclosures.len());
    let one = read("list_enclosures", json!({ "enclosure": "+CAB1" }));
    assert_eq!((one.as_array().unwrap().len(), one[0]["name"].as_str()), (1, Some("+CAB1")));
    let points = read("get_panel_points", json!({ "enclosure": "+CAB1" }));
    let items = prj.layout.enclosures.iter().find(|e| e.name == "+CAB1").unwrap().items.len();
    assert_eq!(points.as_array().unwrap().len(), items);
    assert!(read("list_compartments", json!({ "enclosure": "+CAB1" }))[0]["compartments"].is_array());
    let macros = read("list_panel_macros", json!({}));
    assert!(macros.as_array().unwrap().iter().any(|m| m["name"] == "Cable entry 5 x M25" && m["built_in"] == true));
    assert!(read("list_mounting_planes", json!({})).is_array());
    assert!(read("fitting_places", json!({ "enclosure": "+CAB1", "part": "GEN.GLAND-M25" })).is_array());
    // A failing read changes nothing and makes no step.
    for name in ["list_enclosures", "get_panel_points", "list_compartments", "list_mounting_planes"] {
        assert!(refused(&p, &prj, name, json!({ "enclosure": "+NONE" })).contains("+NONE"), "{name}");
    }
    assert!(refused(&p, &prj, "fitting_places", json!({ "enclosure": "+NONE", "part": "GEN.GLAND-M25" })).contains("+NONE"));
    assert!(refused(&p, &prj, "fitting_places", json!({ "enclosure": "+CAB1", "part": "NO.SUCH.PART" })).contains("NO.SUCH.PART"));
}

#[test]
fn enclosure_weight_gives_the_figure_of_the_analysis_and_changes_nothing() {
    let mut s = demo();
    let prj = s.project_mut().unwrap();
    prj.parts.push(openecraft_core::parts::Part { number: "WEIGHED".into(), weight: 3.25, ..Default::default() });
    let e = &mut prj.layout.enclosures[0];
    let name = e.name.clone();
    e.items.push(PanelItem { id: 900_001, kind: panel::ItemKind::Accessory, part: "WEIGHED".into(), w: 50.0, h: 50.0, ..Default::default() });
    e.items.push(PanelItem { id: 900_002, kind: panel::ItemKind::Device, tag: "-NOPART".into(), w: 50.0, h: 50.0, ..Default::default() });
    let expected = openecraft_core::analysis::Analysis::build(s.project().unwrap()).weights[0].clone();
    let kg = |v: f32| (v as f64 * 1000.0).round() / 1000.0;
    let before = s.project().unwrap().to_json();

    let read = run(&mut s, "enclosure_weight", json!({ "enclosure": name })).unwrap();
    assert_eq!(read[0]["unit"], "kg");
    assert_eq!(read[0]["total"], kg(expected.total()));
    assert!(expected.total() >= 3.25, "{} kg", expected.total());
    assert!(read[0]["without_part"].as_array().unwrap().contains(&json!("-NOPART")), "{}", read[0]);
    assert!(expected.cables > 0.0 && expected.wires.0 > 0, "{expected:?}");
    assert_eq!((&read[0]["cables"], &read[0]["copper_bars"]), (&json!(kg(expected.cables)), &json!(0.0)));
    assert_eq!(read[0]["cables_not_counted"], json!([]));
    assert_eq!(read[0]["wires_not_counted"]["count"], expected.wires.0);
    assert_eq!(read[0]["complete"], false);
    assert_eq!(s.project().unwrap().to_json(), before, "reading changes nothing");
    let unknown = run(&mut s, "enclosure_weight", json!({ "enclosure": "+NONE" })).unwrap_err();
    assert_eq!(crate::kind_of(&unknown), crate::ErrorKind::NotFound);
}

#[test]
fn the_weight_of_a_room_names_the_cabinets_it_leaves_out() {
    let mut s = demo();
    let prj = s.project_mut().unwrap();
    let room = panel::new_room(prj, "+R1", 5000.0, 4000.0, 2500.0);
    prj.layout.enclosures[0].room = room.id;
    prj.layout.enclosures.push(room);
    let read = run(&mut s, "enclosure_weight", json!({ "enclosure": "+R1" })).unwrap();
    assert_eq!((&read[0]["cabinets_not_counted"], &read[0]["complete"]), (&json!(["+CAB1"]), &json!(false)), "{read}");
    let read = run(&mut s, "enclosure_weight", json!({ "enclosure": "+CAB1" })).unwrap();
    assert_eq!(read[0]["cabinets_not_counted"], json!([]));
}

#[test]
fn an_accessory_variant_takes_the_faces_of_its_base() {
    use openecraft_core::parts::Part;
    let mut s = demo();
    s.project_mut().unwrap().parts.push(Part { number: "X.HANDLE".into(), variant_of: "GEN.HANDLE-SWING".into(), ..Default::default() });
    let err = run(&mut s, "place_accessory", json!({ "enclosure": "+CAB1", "part": "X.HANDLE", "face": "roof" })).unwrap_err();
    assert!(err.contains("cannot be mounted"), "{err}");
}

#[test]
fn saving_or_updating_a_panel_macro_updates_its_placements() {
    let mut s = demo();
    let r = run(&mut s, "insert_panel_macro", json!({ "enclosure": "+CAB1", "macro": "Cable entry 5 x M25", "x": 100, "y": 60 })).unwrap();
    let ids: Vec<u64> = r["items"].as_array().unwrap().iter().map(|i| i["id"].as_u64().unwrap()).collect();
    run(&mut s, "save_panel_macro", json!({ "enclosure": "+CAB1", "ids": &ids[..2], "name": "Two glands" })).unwrap();
    for x in [300, 400] {
        run(&mut s, "insert_panel_macro", json!({ "enclosure": "+CAB1", "macro": "Two glands", "x": x, "y": 60 })).unwrap();
    }
    let members = |s: &mut Session| {
        let e = &s.project().unwrap().layout.enclosures[0];
        e.groups.iter().filter(|g| g.source == "Two glands").map(|g| e.items.iter().filter(|i| i.group == g.id).count()).collect::<Vec<_>>()
    };
    // Saved again with a third gland: offered, then taken.
    let offered = run(&mut s, "save_panel_macro", json!({ "enclosure": "+CAB1", "ids": &ids[..3], "name": "Two glands" })).unwrap();
    assert_eq!((offered["placements"].as_u64(), offered["updated"].as_u64()), (Some(2), Some(0)), "{offered}");
    assert_eq!(members(&mut s), [2, 2]);
    let taken = run(&mut s, "update_panel_macro", json!({ "macro": "Two glands" })).unwrap();
    assert_eq!(taken, json!({ "macro": "Two glands", "updated": 2, "enclosures": ["+CAB1"] }));
    assert_eq!(members(&mut s), [3, 3]);
    let saved = run(&mut s, "save_panel_macro", json!({ "enclosure": "+CAB1", "ids": &ids[..1], "name": "Two glands", "update": true })).unwrap();
    assert_eq!(saved["updated"], 2, "{saved}");
    assert_eq!(members(&mut s), [1, 1]);
    assert!(run(&mut s, "update_panel_macro", json!({ "macro": "Nothing" })).unwrap_err().contains("Nothing"));
}

/// Every terminal gives off its loss once, however and wherever the strip is placed, and a device is placed once (#1477).
#[test]
fn terminals_lose_their_power_once_and_a_device_is_placed_once() {
    let mut s = demo();
    let part = s.project().unwrap().layout.find_device("-X1").unwrap().1.part.clone();
    let loss = |s: &mut Session, e: &str| {
        let mut of = |command: &str, key: &str| run(s, command, json!({})).unwrap().as_array().unwrap().iter().find(|v| v["enclosure"] == e).unwrap()[key].as_f64().unwrap();
        (of("enclosure_climate", "power_loss_w"), of("temperature_rise", "power_loss_rated_w"))
    };
    let without = loss(&mut s, "+CAB1").0;
    for p in s.project_mut().unwrap().parts.iter_mut().filter(|p| p.number == part) {
        p.tech_data.push_str("\nPower loss: 1 W");
    }
    let three = (without + 3.0, without + 3.0);
    assert_eq!(loss(&mut s, "+CAB1"), three, "the strip placed as a whole");
    let terminal = |s: &mut Session, e: &str, t: &str| run(s, "place_panel_device", json!({ "enclosure": e, "tag": "-X1", "terminal": t, "part": part, "width": 5.2, "height": 48.6, "face": "plate", "x": 210, "y": 500 }));
    terminal(&mut s, "+CAB1", "1").unwrap();
    assert_eq!(loss(&mut s, "+CAB1"), three, "a terminal of it placed by itself too");
    // A terminal in another enclosure is lost there.
    run(&mut s, "add_enclosure", json!({ "name": "+CAB9" })).unwrap();
    terminal(&mut s, "+CAB9", "2").unwrap();
    assert_eq!(loss(&mut s, "+CAB1"), (without + 2.0, without + 2.0));
    assert_eq!(loss(&mut s, "+CAB9"), (1.0, 1.0));
    // Refused: the terminal again, in any enclosure, and a whole device again.
    let err = terminal(&mut s, "+CAB1", "2").unwrap_err();
    assert!(err.contains("-X1:2") && err.contains("+CAB9"), "{err}");
    for tag in ["-T1", "-X1"] {
        let err = run(&mut s, "place_panel_device", json!({ "enclosure": "+CAB9", "tag": tag, "width": 40, "height": 125 })).unwrap_err();
        assert!(err.contains(tag) && err.contains("+CAB1"), "{err}");
    }
    // Without the whole strip only the terminals placed count.
    let whole = s.project().unwrap().layout.enclosures[0].items.iter().find(|i| i.tag == "-X1" && i.terminal.is_empty()).unwrap().id;
    s.project_mut().unwrap().layout.enclosures[0].items.retain(|i| i.id != whole);
    assert_eq!(loss(&mut s, "+CAB1"), (without + 1.0, without + 1.0));
    // An unnumbered terminal block, and terminals of a strip the schematic does not have.
    run(&mut s, "add_enclosure", json!({ "name": "+CAB8" })).unwrap();
    run(&mut s, "place_panel_device", json!({ "enclosure": "+CAB8", "tag": "-X1", "part": part, "single_part": true, "width": 5.2, "height": 48.6 })).unwrap();
    assert_eq!(loss(&mut s, "+CAB8"), (1.0, 1.0));
    let r = openecraft_core::parts::PartRef { number: part.clone(), ..Default::default() };
    s.project_mut().unwrap().devices.entry("-X99".into()).or_default().parts.push(r);
    for t in ["1", "2"] {
        run(&mut s, "place_panel_device", json!({ "enclosure": "+CAB8", "tag": "-X99", "terminal": t, "part": part, "width": 5.2, "height": 48.6 })).unwrap();
    }
    assert_eq!(loss(&mut s, "+CAB8"), (3.0, 3.0));
    // Footprints without a tag stand for no device: any number of them.
    for x in [10, 60] {
        run(&mut s, "place_panel_device", json!({ "enclosure": "+CAB8", "tag": "", "width": 40, "height": 50, "x": x })).unwrap();
    }
}

#[test]
fn a_quarter_turn_turns_the_area_of_an_item() {
    let mut s = demo();
    run(&mut s, "add_enclosure", json!({ "name": "+CAB9" })).unwrap();
    let id = run(&mut s, "place_panel_device", json!({ "enclosure": "+CAB9", "tag": "", "width": 27, "height": 85, "x": 100, "y": 100 })).unwrap()["id"].clone();
    let mut turn = |args: Value| {
        let mut all = json!({ "enclosure": "+CAB9", "id": id });
        all.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        run(&mut s, "set_panel_item", all).unwrap();
        let e = s.project().unwrap().layout.enclosures.iter().find(|e| e.name == "+CAB9").unwrap();
        let it = e.items.iter().find(|i| Some(i.id) == id.as_u64()).unwrap();
        (it.w, it.h)
    };
    assert_eq!(turn(json!({ "rotation": 90 })), (85.0, 27.0));
    assert_eq!(turn(json!({ "rotation": 270 })), (85.0, 27.0), "a half turn covers the same area");
    assert_eq!(turn(json!({ "rotation": 0 })), (27.0, 85.0));
    assert_eq!(turn(json!({ "rotation": 90, "width": 90, "height": 30 })), (90.0, 30.0), "a size given counts");
}

#[test]
fn rails_and_ducts_are_placed_and_deleted() {
    let mut s = demo();
    run(&mut s, "add_enclosure", json!({ "name": "+CAB9" })).unwrap();
    let rail = run(&mut s, "place_profile", json!({ "enclosure": "+CAB9", "part": "GEN.RAIL-TS35-1M", "x": 50, "y": 100, "length": 400 })).unwrap();
    let duct = run(&mut s, "place_profile", json!({ "enclosure": "+CAB9", "part": "GEN.DUCT-40X60", "x": 10, "y": 20, "length": 500, "vertical": true })).unwrap();
    let items = |s: &Session| s.project().unwrap().layout.enclosures.iter().find(|e| e.name == "+CAB9").unwrap().items.clone();
    let kinds: Vec<_> = items(&s).iter().map(|i| (i.kind, i.x, i.y, if i.kind == ItemKind::Rail { i.w } else { i.h })).collect();
    assert_eq!(kinds, [(ItemKind::Rail, 50.0, 100.0, 400.0), (ItemKind::Duct, 10.0, 20.0, 500.0)]);
    let err = run(&mut s, "place_profile", json!({ "enclosure": "+CAB9", "part": "GEN.GLAND-M25", "x": 0, "y": 0, "length": 100 })).unwrap_err();
    assert!(err.contains("GEN.GLAND-M25"), "{err}");

    assert!(run(&mut s, "delete_panel_items", json!({ "enclosure": "+CAB9", "ids": [rail["id"], 999_999] })).is_err());
    assert_eq!(items(&s).len(), 2, "a failed command deletes nothing");
    assert_eq!(run(&mut s, "delete_panel_items", json!({ "enclosure": "+CAB9", "ids": [duct["id"]] })).unwrap()["deleted"], 1);
    assert_eq!(items(&s).iter().map(|i| i.kind).collect::<Vec<_>>(), [ItemKind::Rail]);
}

#[test]
fn devices_are_placed_in_a_row_on_a_rail() {
    let mut s = demo();
    run(&mut s, "add_enclosure", json!({ "name": "+NEW1", "width": 600, "height": 800, "depth": 250 })).unwrap();
    let rail = run(&mut s, "place_profile", json!({ "enclosure": "+NEW1", "part": panel::RAIL_PART, "x": 50, "y": 200, "length": 400 })).unwrap();
    // The devices of the demo move over in a row.
    let tags: Vec<String> = s.project().unwrap().layout.enclosures[0].items.iter().filter(|i| i.kind == ItemKind::Device && i.face == Face::Plate && i.terminal.is_empty()).map(|i| i.tag.clone()).take(3).collect();
    assert_eq!(tags.len(), 3);
    let out = run(&mut s, "place_devices_in_row", json!({ "enclosure": "+NEW1", "tags": tags, "x": 60, "y": 180, "gap": 5 })).unwrap();
    let items = out["items"].as_array().unwrap();
    assert_eq!((items.len(), &out["left"]), (3, &json!([])));
    for pair in items.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        assert!((b["x"].as_f64().unwrap() - a["x"].as_f64().unwrap() - a["w"].as_f64().unwrap() - 5.0).abs() < 0.01, "{a} {b}");
        assert_eq!(b["mounted_on"], rail["id"]);
    }
    for (wrong, value) in [("tags", json!(["-NONE9"])), ("tags", json!([""])), ("direction", json!("inwards")), ("gap", json!(-1))] {
        let mut args = json!({ "enclosure": "+NEW1", "tags": tags });
        args[wrong] = value;
        assert!(run(&mut s, "place_devices_in_row", args).is_err(), "{wrong}");
    }
}

#[test]
fn what_is_placed_takes_the_placement_options() {
    let mut s = demo();
    run(&mut s, "add_enclosure", json!({ "name": "+NEW1", "width": 600, "height": 800, "depth": 250 })).unwrap();
    let near = |v: &Value, want: f64| assert!((v.as_f64().unwrap() - want).abs() < 0.01, "{v} {want}");
    let rail = run(&mut s, "place_profile", json!({ "enclosure": "+NEW1", "part": panel::RAIL_PART, "x": 50, "y": 200, "length": 400, "count": 2, "direction": "bottom", "gap": 100 })).unwrap();
    let (second, high) = (rail["further"][0].clone(), rail["h"].as_f64().unwrap());
    near(&second["y"], 300.0 + high);
    assert_eq!((&second["x"], &second["w"]), (&rail["x"], &rail["w"]));
    // Both ends of the one beside it.
    let third = run(&mut s, "place_profile", json!({ "enclosure": "+NEW1", "part": panel::RAIL_PART, "x": 90, "y": 600, "length": 60, "adopt_length": "neighbour" })).unwrap();
    assert_eq!((&third["x"], &third["w"]), (&rail["x"], &rail["w"]));
    let tag = s.project().unwrap().layout.enclosures[0].items.iter().find(|i| i.kind == ItemKind::Device && i.face == Face::Plate && i.terminal.is_empty()).unwrap().tag.clone();
    let at = |more: Value| {
        let mut args = json!({ "enclosure": "+NEW1", "tag": tag, "x": 100, "y": 200 + high as i64 / 2, "handle": "middle" });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        args
    };
    let plain = run(&mut s, "place_cabinet_device", at(json!({}))).unwrap();
    assert_eq!(plain["mounted_on"], rail["id"]);
    // Placed again it is not in its own way.
    let device = run(&mut s, "place_cabinet_device", at(json!({ "offset_x": 2.5 }))).unwrap();
    near(&device["x"], plain["x"].as_f64().unwrap() + 2.5);
    let device = run(&mut s, "place_cabinet_device", at(json!({ "centred": true }))).unwrap();
    near(&device["x"], 250.0 - device["w"].as_f64().unwrap() / 2.0);
    for wrong in [json!({ "handle": "nowhere" }), json!({ "offset_x": 1e6 })] {
        assert!(run(&mut s, "place_cabinet_device", at(wrong.clone())).is_err(), "{wrong}");
    }
    let gland = |count: i64| json!({ "enclosure": "+NEW1", "part": "GEN.GLAND-M25", "face": "bottom", "x": 100, "y": 100, "count": count, "gap": 10 });
    let first = run(&mut s, "place_accessory", gland(3)).unwrap();
    assert_eq!(first["further"].as_array().unwrap().len(), 2);
    near(&first["further"][1]["x"], first["x"].as_f64().unwrap() + 2.0 * (first["w"].as_f64().unwrap() + 10.0));
    assert!(run(&mut s, "place_accessory", gland(0)).is_err());
}

#[test]
fn a_renamed_enclosure_takes_what_names_it_along() {
    use openecraft_core::model::manufacturing::{CopperBar, Job};
    let mut s = demo();
    for name in ["+CAB8", "+CAB9"] {
        run(&mut s, "add_enclosure", json!({ "name": name })).unwrap();
    }
    let prj = s.project_mut().unwrap();
    prj.layout.manufacturing.bars.push(CopperBar { enclosure: "+CAB9".into(), ..Default::default() });
    prj.layout.manufacturing.jobs.push(Job { enclosure: "+CAB9".into(), ..Default::default() });
    prj.pages[0].plan.rooms = vec!["+CAB8".into(), "+CAB9".into()];
    prj.pages[0].locked = true;
    assert!(run(&mut s, "rename_enclosure", json!({ "enclosure": "+CAB9", "new_name": "+CAB7" })).is_err(), "a released page names it");
    s.project_mut().unwrap().pages[0].locked = false;
    assert!(run(&mut s, "rename_enclosure", json!({ "enclosure": "+CAB9", "new_name": "+CAB8" })).is_err());
    let answer = run(&mut s, "rename_enclosure", json!({ "enclosure": "+CAB9", "new_name": "+CAB7" })).unwrap();
    assert_eq!(answer["enclosure"], "+CAB7");
    let prj = s.project().unwrap();
    assert_eq!((prj.layout.manufacturing.bars[0].enclosure.as_str(), prj.layout.manufacturing.jobs[0].enclosure.as_str()), ("+CAB7", "+CAB7"));
    assert_eq!(prj.pages[0].plan.rooms, ["+CAB8", "+CAB7"]);
}

#[test]
fn saved_views_are_replaced_by_name_and_one_of_an_enclosure_is_home() {
    let mut prj = Project::default();
    for (id, name) in [(900, "+C1"), (901, "+C2")] {
        prj.layout.enclosures.push(Enclosure { id, name: name.into(), ..Default::default() });
    }
    let mut s = with_project(prj);
    let first = run(&mut s, "save_layout_view", json!({ "view": " Door ", "enclosure": "+C1", "yaw": 45, "distance": 900, "x": 10, "home": true, "shown": ["layout_door_open", "layout_wires"] })).unwrap();
    assert_eq!((&first["name"], &first["home"], &first["x"]), (&json!("Door"), &json!(true), &json!(10.0)));
    assert_eq!(first["shown"], json!(["layout_wires", "layout_door_open"]), "in the order of the settings");
    run(&mut s, "save_layout_view", json!({ "view": "Rear", "enclosure": "+C1", "yaw": 180 })).unwrap();
    run(&mut s, "save_layout_view", json!({ "view": "Other", "enclosure": "+C2", "home": true })).unwrap();
    let homes = |s: &mut Session| -> Vec<String> {
        let all = run(s, "list_layout_views", json!({})).unwrap();
        all["views"].as_array().unwrap().iter().filter(|v| v["home"] == true).map(|v| v["name"].as_str().unwrap().to_string()).collect()
    };
    run(&mut s, "set_layout_view", json!({ "view": "Rear", "home": true })).unwrap();
    assert_eq!(homes(&mut s), ["Rear", "Other"], "one per enclosure");
    // Saved again: the same view, still home, with what is given now.
    let again = run(&mut s, "save_layout_view", json!({ "view": "Rear", "enclosure": "+C1", "yaw": 170, "section_axis": "z", "section_at": 80 })).unwrap();
    assert_eq!(again["section"], json!({ "axis": "z", "at": 80.0, "flip": false }));
    assert_eq!((&again["yaw"], &again["home"]), (&json!(170.0), &json!(true)));
    assert_eq!(run(&mut s, "list_layout_views", json!({})).unwrap()["views"].as_array().unwrap().len(), 3);
    for (command, args) in [
        ("save_layout_view", json!({ "view": " ", "enclosure": "+C1" })),
        ("save_layout_view", json!({ "view": "X", "enclosure": "+C9" })),
        ("save_layout_view", json!({ "view": "X", "enclosure": "+C1", "pitch": 90 })),
        ("save_layout_view", json!({ "view": "X", "enclosure": "+C1", "shown": ["wires"] })),
        ("save_layout_view", json!({ "view": "X", "enclosure": "+C1", "section_at": 5 })),
        ("save_layout_view", json!({ "view": "X", "enclosure": "+C1", "section_axis": "q", "section_at": 5 })),
        ("save_layout_view", json!({ "view": "X", "enclosure": "+C1", "section_axis": "x" })),
        ("set_layout_view", json!({ "view": "Rear", "new_name": "Door" })),
        ("set_layout_view", json!({ "view": "X", "home": true })),
        ("delete_layout_view", json!({ "view": "X" })),
    ] {
        assert!(run(&mut s, command, args.clone()).is_err(), "{command} {args}");
    }
    run(&mut s, "delete_layout_view", json!({ "view": "Rear" })).unwrap();
    assert_eq!(homes(&mut s), ["Other"]);
}

#[test]
fn cutouts_are_placed_by_their_middle_and_change_their_shape() {
    let mut s = demo_session();
    let place = |s: &mut Session, args: Value| {
        let mut a = json!({ "enclosure": "+CAB1", "x": 300, "y": 600 });
        a.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        run(s, "place_cutout", a)
    };
    let num = |v: &Value, k: &str| v[k].as_f64().unwrap() as f32;
    let round = place(&mut s, json!({ "shape": "round", "diameter": 22.5 })).unwrap();
    assert_eq!((round["shape"].as_str(), num(&round, "x"), num(&round, "w"), num(&round, "h")), (Some("round"), 288.75, 22.5, 22.5));
    let rect = place(&mut s, json!({ "width": 60, "height": 40, "radius": 5, "angle": 30 })).unwrap();
    assert_eq!((rect["shape"].as_str(), num(&rect, "radius"), num(&rect, "angle")), (Some("rect"), 5.0, 30.0));
    let hexagon = place(&mut s, json!({ "shape": "hexagon", "diameter": 30 })).unwrap();
    assert!((num(&hexagon, "h") - 30.0).abs() < 1e-3 && (num(&hexagon, "w") - 34.641).abs() < 1e-2 && (num(&hexagon, "x") + num(&hexagon, "w") / 2.0 - 300.0).abs() < 1e-2);
    // Another shape about the same middle.
    let id = hexagon["id"].clone();
    let octagon = run(&mut s, "set_panel_item", json!({ "enclosure": "+CAB1", "id": id, "shape": "octagon" })).unwrap();
    assert!((num(&octagon, "w") - 30.0).abs() < 1e-3 && (num(&octagon, "x") - 285.0).abs() < 1e-2);
    // A hexagon on its side is turned, not stretched, and turning on does not add up. A place given is that of its edges.
    let mut set = |args: Value| {
        let mut a = json!({ "enclosure": "+CAB1", "id": id });
        a.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        run(&mut s, "set_panel_item", a)
    };
    let side = set(json!({ "shape": "hexagon", "x": 200, "rotation": 0 })).unwrap();
    assert!(num(&side, "x") == 200.0 && (num(&side, "w") - 34.641).abs() < 1e-2);
    for (rotation, angle) in [(90, -90.0), (180, -180.0), (270, -270.0), (0, 0.0)] {
        let turned = set(json!({ "rotation": rotation })).unwrap();
        assert_eq!((num(&turned, "angle"), num(&turned, "w"), num(&turned, "h")), (angle, num(&side, "w"), num(&side, "h")));
    }
    // One size: of a width alone, and never of two that do not fit.
    let wide = set(json!({ "width": 69.282 })).unwrap();
    assert!((num(&wide, "w") - 69.282).abs() < 1e-2 && (num(&wide, "h") - 60.0).abs() < 1e-2);
    let round = set(json!({ "shape": "round", "width": 40 })).unwrap();
    assert_eq!((num(&round, "w"), num(&round, "h")), (40.0, 40.0));
    assert!(set(json!({ "width": 40, "height": 30 })).is_err());

    let before = s.project().unwrap().clone();
    for bad in [json!({ "width": 60 }), json!({ "width": 60, "height": 40, "radius": 21 }), json!({ "shape": "star", "diameter": 5 }), json!({ "shape": "round", "diameter": 20, "angle": 10 }), json!({ "shape": "slot", "width": 50, "height": 10, "radius": 2 }), json!({ "width": 60, "height": 40, "diameter": 20 }), json!({ "width": 0, "height": 40 }), json!({ "shape": "round", "width": 60, "height": 40 }), json!({ "shape": "hexagon", "width": 60, "height": 40 })] {
        assert!(place(&mut s, bad.clone()).is_err(), "{bad}");
    }
    // Only cutouts have a shape.
    let device = s.project().unwrap().layout.enclosures[0].items.iter().find(|i| i.kind == ItemKind::Device).unwrap().id;
    assert!(run(&mut s, "set_panel_item", json!({ "enclosure": "+CAB1", "id": device, "shape": "slot" })).is_err());
    assert_eq!(*s.project().unwrap(), before);
}

#[test]
fn a_cutout_takes_the_outline_of_corners_or_of_a_drawing() {
    let mut s = demo_session();
    let place = |s: &mut Session, args: Value| {
        let mut a = json!({ "enclosure": "+CAB1", "x": 300, "y": 600 });
        a.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        run(s, "place_cutout", a)
    };
    let made = place(&mut s, json!({ "outline": "0,0; 80,0; 80,30; 30,30; 30,60; 0,60" })).unwrap();
    assert_eq!((&made["shape"], &made["x"], &made["y"], &made["w"], &made["h"]), (&json!("outline"), &json!(260.0), &json!(570.0), &json!(80.0), &json!(60.0)));
    assert_eq!(made["outline"].as_array().unwrap().len(), 6);
    // The first corner repeated at the end is one.
    assert_eq!(place(&mut s, json!({ "outline": "0,0; 80,0; 80,60; 0,0" })).unwrap()["outline"].as_array().unwrap().len(), 3);
    // The NC data of the sheet read back: its largest outline is the plate.
    let dxf = openecraft_core::production::nc_dxf(s.project().unwrap(), 0, Face::Plate);
    let id = made["id"].clone();
    let plate = run(&mut s, "set_panel_item", json!({ "enclosure": "+CAB1", "id": id, "dxf": dxf })).unwrap();
    assert_eq!(plate["outline"].as_array().unwrap().len(), 4);
    // On its side it is turned, not stretched.
    let side = run(&mut s, "set_panel_item", json!({ "enclosure": "+CAB1", "id": id, "rotation": 90 })).unwrap();
    assert_eq!((&side["angle"], &side["w"], &side["h"]), (&json!(-90.0), &plate["w"], &plate["h"]));
    run(&mut s, "set_panel_item", json!({ "enclosure": "+CAB1", "id": id, "angle": 0 })).unwrap();
    // Another shape drops the outline.
    let round = run(&mut s, "set_panel_item", json!({ "enclosure": "+CAB1", "id": id, "shape": "round", "diameter": 20 })).unwrap();
    assert!(round["outline"].is_null() && round["w"] == 20.0);
    let before = s.project().unwrap().clone();
    for bad in [json!({ "outline": "0,0; 80" }), json!({ "outline": "0,0; 80,0" }), json!({ "outline": "0,0; 20,20; 20,0; 0,20" }), json!({ "outline": "0,0; 80,0; 80,30", "dxf": "0" }), json!({ "outline": "0,0; 80,0; 80,30", "width": 5 }), json!({ "dxf": "no drawing" }), json!({ "shape": "outline", "width": 20, "height": 20 })] {
        assert!(place(&mut s, bad.clone()).is_err(), "{bad}");
    }
    assert_eq!(*s.project().unwrap(), before);
}

#[test]
fn rails_are_fitted_and_items_packed_by_actions() {
    let mut s = demo();
    run(&mut s, "add_enclosure", json!({ "name": "+R1" })).unwrap();
    let rail = |s: &mut Session, x: i32| run(s, "place_profile", json!({ "enclosure": "+R1", "part": "GEN.RAIL-TS35-1M", "x": x, "y": 200, "length": 100 })).unwrap()["id"].clone();
    let ids = [rail(&mut s, 50), rail(&mut s, 300)];
    let act = |s: &mut Session, more: Value| {
        let mut args = json!({ "enclosure": "+R1", "ids": ids });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        run(s, "arrange_panel_items", args)
    };
    let before = s.project().unwrap().clone();
    for bad in [json!({ "action": "pack_up" }), json!({ "action": "fit_up" }), json!({ "action": "length" }), json!({ "action": "fit", "gap": -1 }), json!({ "action": "pack_left", "gap": 1000 })] {
        assert!(act(&mut s, bad.clone()).is_err(), "{bad}");
    }
    assert_eq!(*s.project().unwrap(), before);
    let places = |answer: &Value| [0, 1].map(|n| (answer["items"][n]["x"].as_f64().unwrap(), answer["items"][n]["w"].as_f64().unwrap()));
    let packed = act(&mut s, json!({ "action": "pack_left", "gap": 10 })).unwrap();
    assert_eq!(places(&packed), [(50.0, 100.0), (160.0, 100.0)]);
    assert!(packed.get("refused").is_none());
    let long = act(&mut s, json!({ "action": "length", "length": 110 })).unwrap();
    assert_eq!((places(&long), &long["refused"]), ([(50.0, 110.0), (160.0, 110.0)], &json!([])));
    // Only the left one has room there, and neither has an upper end.
    let fitted = act(&mut s, json!({ "action": "fit_left", "gap": 0 })).unwrap();
    assert_eq!(places(&fitted), [(0.0, 160.0), (160.0, 110.0)]);
    assert_eq!(act(&mut s, json!({ "action": "fit_top" })).unwrap()["refused"].as_array().unwrap().len(), 2);
}

#[test]
fn a_cabinet_takes_over_from_the_most_similar_one() {
    let mut prj = Project::default();
    let item = |id: u64, x: f32| PanelItem { id, kind: panel::ItemKind::Accessory, x, y: 100.0, w: 60.0, h: 80.0, d: 70.0, ..Default::default() };
    let cabinet = |id: u64, name: &str, items| Enclosure { id, name: name.into(), width: 600.0, height: 800.0, depth: 300.0, items, ..Default::default() };
    let riveted = PanelItem { fastening: panel::Fastening::RivetNut, ..item(921, 100.0) };
    prj.layout.enclosures = vec![cabinet(900, "+C1", vec![item(901, 100.0), item(902, 300.0)]), cabinet(910, "+C2", vec![]), cabinet(920, "+C3", vec![riveted]), cabinet(930, "+C3", vec![])].into();
    let sheet = panel::MountingPlane { id: 931, name: "Sheet".into(), w: 200.0, h: 200.0, distance: 50.0, thickness: 2.0, ..Default::default() };
    prj.layout.enclosures[3].planes.push(sheet);
    let mut s = with_project(prj);
    let list = run(&mut s, "similar_enclosures", json!({ "enclosure": "+C1" })).unwrap();
    let got: Vec<_> = list.as_array().unwrap().iter().map(|x| (x["enclosure"].as_str().unwrap(), x["percent"].as_u64().unwrap(), x["pairs"].as_u64().unwrap())).collect();
    assert_eq!(got, [("+C3", 62, 1), ("+C2", 25, 0), ("+C3", 25, 0)]);
    let done = run(&mut s, "take_over_enclosure", json!({ "enclosure": "+C1", "template": "+C3" })).unwrap();
    assert_eq!((&done["items_changed"], &done["open"][0]["items"], &done["plate"]), (&json!([901]), &json!([902]), &json!(false)));
    // Of two cabinets with one name the ID says which.
    let done = run(&mut s, "take_over_enclosure", json!({ "enclosure": "+C1", "template": list[2]["id"].to_string() })).unwrap();
    assert_eq!((&done["planes"][0]["name"], &done["items_changed"]), (&json!("Sheet"), &json!([])));
    let before = s.project().unwrap().clone();
    for template in ["+C1", "+C7", "0"] {
        assert!(run(&mut s, "take_over_enclosure", json!({ "enclosure": "+C1", "template": template })).is_err(), "{template}");
    }
    assert_eq!(*s.project().unwrap(), before);
}

#[test]
fn what_is_placed_is_fitted_with_the_drilling_pattern_given() {
    use openecraft_core::model::DeviceData;
    use openecraft_core::parts::{DrillingPattern, Part, PartRef};
    let mut prj = Project::default();
    let plain = Part { number: "X.PLAIN".into(), width: 90.0, height: 150.0, depth: 70.0, ..Default::default() };
    let mut part = Part { number: "X.CB".into(), ..plain.clone() };
    part.mounting_data.patterns = vec![DrillingPattern { name: "REAR".into(), holes: vec![[15.0, 10.0]], ..Default::default() }];
    for (tag, number) in [("-Q1", "X.CB"), ("-Q2", "X.PLAIN"), ("-Q3", "X.CB")] {
        prj.devices.insert(tag.into(), DeviceData { parts: vec![PartRef { number: number.into(), count: 1, ..Default::default() }], ..Default::default() });
    }
    prj.parts = vec![plain, part];
    prj.layout.enclosures.push(Enclosure { id: 900, name: "+C1".into(), width: 800.0, height: 1000.0, depth: 300.0, ..Default::default() });
    let mut s = with_project(prj);
    let at = |more: Value| {
        let mut args = json!({ "enclosure": "+C1", "x": 100, "y": 100 });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        args
    };
    // Held by the hole of the pattern.
    let it = run(&mut s, "place_cabinet_device", at(json!({ "tag": "-Q1", "pattern": "REAR", "handle": "hole1" }))).unwrap();
    assert_eq!((&it["pattern"], &it["x"], &it["y"]), (&json!("REAR"), &json!(85.0), &json!(90.0)));
    let before = s.project().unwrap().to_json();
    for (command, args) in [
        ("place_cabinet_device", at(json!({ "tag": "-Q2", "pattern": "REAR" }))),
        ("place_devices_in_row", at(json!({ "tags": ["-Q2"], "pattern": "REAR" }))),
        ("place_accessory", at(json!({ "part": "X.PLAIN", "face": "plate", "pattern": "REAR" }))),
        ("place_panel_device", at(json!({ "tag": "-Q2", "part": "X.PLAIN", "width": 90, "height": 150, "pattern": "REAR" }))),
    ] {
        assert!(run(&mut s, command, args).unwrap_err().contains("no drilling pattern REAR"), "{command}");
    }
    assert_eq!(s.project().unwrap().to_json(), before);
    // It moves with the pattern it has, until the part's own is asked for.
    let it = run(&mut s, "place_cabinet_device", at(json!({ "tag": "-Q1", "x": 300 }))).unwrap();
    assert_eq!(it["pattern"], "REAR");
    let it = run(&mut s, "place_cabinet_device", at(json!({ "tag": "-Q1", "pattern": "" }))).unwrap();
    assert_eq!(it["pattern"], "");
    // In a row those whose part has it.
    let row = run(&mut s, "place_devices_in_row", at(json!({ "tags": ["-Q1", "-Q2", "-Q3"], "pattern": "REAR" }))).unwrap();
    let patterns: Vec<&Value> = row["items"].as_array().unwrap().iter().map(|i| &i["pattern"]).collect();
    assert_eq!(patterns, [&json!("REAR"), &json!(""), &json!("REAR")]);
    let twice = run(&mut s, "place_accessory", at(json!({ "part": "X.CB", "face": "plate", "y": 500, "count": 2, "pattern": "REAR" }))).unwrap();
    assert_eq!((&twice["pattern"], &twice["further"][0]["pattern"]), (&json!("REAR"), &json!("REAR")));
}

#[test]
fn a_part_without_a_symbol_becomes_a_device_of_its_product_group() {
    use openecraft_core::parts::Part;
    let part = |number: &str, group: &str| Part { number: number.into(), group: group.into(), width: 90.0, height: 180.0, depth: 120.0, ..Default::default() };
    let mut prj = Project { parts: vec![part("X.VFD", "Drives"), part("X.SIGN", "Marking")], ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 900, name: "+C1".into(), width: 800.0, height: 1000.0, depth: 300.0, ..Default::default() });
    let mut s = with_project(prj);
    let before = s.project().unwrap().to_json();
    // One step, taken back as a whole.
    let mut work = s.project().unwrap().clone();
    let mut h = openecraft_core::history::History::new(&work);
    let args = json!({ "enclosure": "+C1", "part": "X.VFD", "x": 100, "y": 200 });
    let command = s.plugins.command("place_part_device").unwrap();
    let (it, _) = s.plugins.run_txn(command, &mut h, &mut work, openecraft_core::engine::Origin::Cli, false, args.as_object().unwrap()).unwrap();
    assert_eq!((&it["tag"], &it["function_definition"], &it["x"], &it["w"]), (&json!("+C1-T1"), &json!("fn.vfd"), &json!(100.0), &json!(90.0)));
    assert!(work.devices.contains_key("+C1-T1"));
    assert_eq!(h.undo_steps(), 1);
    h.undo(&mut work);
    assert_eq!(&work, s.project().unwrap());
    for args in [json!({ "enclosure": "+C1", "part": "X.SIGN" }), json!({ "enclosure": "+C1", "part": "X.NONE" }), json!({ "enclosure": "+C1", "part": "X.VFD", "face": "plate", "pattern": "REAR" })] {
        assert!(run(&mut s, "place_part_device", args.clone()).is_err(), "{args}");
    }
    assert_eq!(s.project().unwrap().to_json(), before);
    run(&mut s, "place_part_device", json!({ "enclosure": "+C1", "part": "X.VFD", "tag": "-T7" })).unwrap();
    assert!(run(&mut s, "place_part_device", json!({ "enclosure": "+C1", "part": "X.VFD", "tag": "-T7" })).unwrap_err().contains("-T7"));
}

#[test]
fn an_item_has_its_size_and_clearances_from_its_part_or_by_hand() {
    use openecraft_core::parts::Part;
    let drive = Part { number: "X.VFD".into(), group: "Drives".into(), width: 90.0, height: 180.0, depth: 120.0, tech_data: "Clearance: 100 mm".into(), ..Default::default() };
    let mut prj = Project { parts: vec![drive], ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 900, name: "+C1".into(), width: 800.0, height: 1000.0, depth: 300.0, ..Default::default() });
    let mut s = with_project(prj);
    let it = run(&mut s, "place_part_device", json!({ "enclosure": "+C1", "part": "X.VFD", "x": 100, "y": 200, "clearance_left": 10 })).unwrap();
    assert_eq!(it["clearances"], json!({ "left": 10.0 }));
    let mut set = |args: Value| {
        let mut all = json!({ "enclosure": "+C1", "id": it["id"] });
        all.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        run(&mut s, "set_panel_item", all)
    };
    let now = set(json!({ "width": 120, "depth": 50, "clearance_above": 40 })).unwrap();
    assert_eq!((&now["w"], &now["d"], &now["clearances"]), (&json!(120.0), &json!(50.0), &json!({ "above": 40.0, "left": 10.0 })));
    let now = set(json!({ "part_size": true })).unwrap();
    assert_eq!((&now["w"], &now["h"], &now["d"]), (&json!(90.0), &json!(180.0), &json!(120.0)));
    assert!(now["clearances"].is_object());
    assert_eq!(set(json!({ "part_clearances": true })).unwrap().get("clearances"), None);
    assert!(set(json!({ "clearance_below": -5 })).is_err());
    // One anchored to the right edge stays where it is, also at the next change.
    let wide = set(json!({ "anchor_x": "end:20", "width": 120 })).unwrap();
    let back = set(json!({ "part_size": true })).unwrap();
    assert_eq!((&back["x"], &back["w"]), (&wide["x"], &json!(90.0)));
    assert_eq!(set(json!({ "depth": 60 })).unwrap()["x"], wide["x"]);
}
