use super::*;
use crate::sample::demo_project;

#[test]
fn the_interface_document_holds_the_whole_harness() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let doc = document(&prj, &an, None).unwrap();
    assert_eq!(doc["format"], FORMAT);
    assert_eq!(doc["version"], FORMAT_VERSION);
    let h = &doc["harnesses"][0];
    assert_eq!(h["tag"], "-WH1");
    let ws = harness::wires(&prj, &an, "-WH1");
    assert_eq!(h["wires"].as_array().unwrap().len(), ws.len());
    assert_eq!(h["wire_count"], ws.len());
    let w = &h["wires"][0];
    for key in ["number", "net", "color", "cross_section_mm2", "length_mm", "length_source", "cut_length_mm", "from", "to", "segments"] {
        assert!(!w[key].is_null(), "{key}");
    }
    assert!(w["from"]["strip_mm"].as_f64().unwrap() > 0.0);
    assert!(w["cut_length_mm"].as_f64().unwrap() >= w["length_mm"].as_f64().unwrap());
    assert_eq!(h["topology"]["source"], "layout");
    assert!(!h["topology"]["segments"].as_array().unwrap().is_empty());
    // Every connector is at a node of the topology.
    assert!(h["connectors"].as_array().unwrap().iter().all(|c| c["node"].is_string()));
    // One harness by its tag, an unknown one is an error.
    assert_eq!(document(&prj, &an, Some("-WH1")).unwrap()["harnesses"].as_array().unwrap().len(), 1);
    assert!(document(&prj, &an, Some("-WH9")).is_err());
}

#[test]
fn processing_list_in_processing_order() {
    let mut prj = demo_project();
    prj.layout.routing.cut_wire = 50.0;
    let an = Analysis::build(&prj);
    let csv = processing_list(&prj, &an, None).unwrap();
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], PROCESSING_COLUMNS.join(";"));
    assert_eq!(lines.len(), harness::wires(&prj, &an, "-WH1").len() + 1);
    let rows: Vec<Vec<&str>> = lines[1..].iter().map(|l| l.split(';').collect()).collect();
    assert!(rows.iter().all(|r| r.len() == PROCESSING_COLUMNS.len()));
    let col = |n: &str| PROCESSING_COLUMNS.iter().position(|c| *c == n).unwrap();
    // Numbered in order, cut lengths in steps of 50 mm, sorted by cross-section.
    for (i, r) in rows.iter().enumerate() {
        assert_eq!(r[col("sequence")], (i + 1).to_string());
        let cut: f32 = r[col("cut_length_mm")].parse().unwrap();
        assert_eq!(cut % 50.0, 0.0, "{cut}");
    }
    let cs: Vec<f32> = rows.iter().map(|r| r[col("cross_section_mm2")].parse().unwrap()).collect();
    assert!(cs.windows(2).all(|w| w[0] <= w[1]));
    assert_eq!(cut_length(&prj, 101.0), 150.0);
}

#[test]
fn the_bundle_in_3d() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    crate::harness::topology::store(&mut prj, &an, "-WH1").unwrap();
    let seg = harness::Place::Id(prj.harnesses[0].segments[0].id);
    prj.harnesses[0].protections.push(harness::Protection { id: 9001, name: "P1".into(), segment: seg.clone(), start: 0.1, end: 0.9, ..Default::default() });
    prj.harnesses[0].fixings.push(harness::Fixing { id: 9002, name: "F1".into(), segment: seg, location: 0.5, ..Default::default() });
    let s = solids(&prj, &an, &prj.harnesses[0]);
    let t = crate::harness::topology::of(&prj, &an, "-WH1").unwrap();
    assert_eq!(s.len(), t.segments.len() + 2 + t.nodes.len());
    assert!(s.iter().any(|x| x.name == "P1" && !x.triangles.is_empty()));
}

#[test]
fn tubes_and_sub_polylines() {
    let p = vec![[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 100.0, 0.0]];
    assert_eq!(tube(&p, 2.0).len(), 32);
    let part = sub_polyline(&p, 0.25, 0.75);
    assert_eq!(part, vec![[50.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 50.0, 0.0]]);
    assert_eq!(view([1.0, 2.0, 3.0]), [1.0, -2.0, 3.0]);
}

/// Plan 2.29, PR 3: a wire of a harness shows the core of the row that carries its connection, also
/// where its wires name none (the harness reads the connections, as KBL does).
#[test]
fn a_harness_wire_shows_the_core_of_the_row_that_carries_it() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let ws = harness::wires(&prj, &an, "-WH1");
    let w = ws.iter().find(|w| w.cable.is_empty() && an.connections.iter().filter(|c| c.key == w.key).count() == 1).unwrap();
    let id = prj.new_id();
    prj.cables.push(openecraft_core::model::Cable { id, tag: "-W90".into(), cores: "1 2".into(), ..Default::default() });
    prj.cables.last_mut().unwrap().core_row_mut("2", || id + 1).unwrap().connection = Some(w.key);
    let doc = document(&prj, &Analysis::build(&prj), Some("-WH1")).unwrap();
    let cored: Vec<_> = doc["harnesses"][0]["wires"].as_array().unwrap().iter().filter(|x| x["cable"] == "-W90").map(|x| (x["number"].clone(), x["core"].clone())).collect();
    assert_eq!(cored, [(json!(w.number), json!("2"))]);
}

/// The demo project with a stored topology of -WH1 and with protections, fixings and a part on its segments and nodes.
fn with_places() -> Project {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    crate::harness::topology::store(&mut prj, &an, "-WH1").unwrap();
    let ids: Vec<u64> = (0..4).map(|_| prj.new_id()).collect();
    let h = &mut prj.harnesses[0];
    let segment = harness::Place::Id(h.segments[1].id);
    h.protections.push(harness::Protection { id: ids[0], name: "P1".into(), end: 1.0, ..Default::default() });
    h.protections.push(harness::Protection { id: ids[1], name: "P2".into(), segment: segment.clone(), start: 0.25, end: 0.75, ..Default::default() });
    h.protections.push(harness::Protection { id: ids[2], name: "P3".into(), segment: "S99".into(), end: 1.0, ..Default::default() });
    h.fixings.push(harness::Fixing { id: ids[3], name: "F1".into(), part: "TIE-200".into(), segment, location: 0.5, ..Default::default() });
    h.parts.push(harness::ExtraPart { part: "LABEL-1".into(), node: harness::Place::Id(h.nodes[0].id), ..Default::default() });
    prj
}

/// The harness `h` of a file in the form before format 2026.12.28: the names as the IDs.
fn in_texts(h: &mut Value) {
    let mut names = std::collections::HashMap::new();
    for kind in ["nodes", "segments", "protections", "fixings"] {
        for r in h[kind].as_array_mut().into_iter().flatten() {
            let name = r.as_object_mut().unwrap().remove("name").unwrap();
            names.insert(r["id"].as_u64().unwrap(), name.clone());
            r["id"] = name;
        }
    }
    for (kind, fields) in [("segments", &["start", "end"][..]), ("protections", &["segment"]), ("fixings", &["segment"]), ("parts", &["node"])] {
        for r in h[kind].as_array_mut().into_iter().flatten() {
            for field in fields {
                if let Some(name) = r.get(*field).and_then(Value::as_u64).map(|id| names[&id].clone()) {
                    r[*field] = name;
                }
            }
        }
    }
}

/// The files of the project folder of `prj` before format 2026.12.28.
fn older_folder(prj: &Project, format: u32) -> openecraft_core::storage::Files {
    let mut files = openecraft_core::storage::split(prj).unwrap();
    for (name, content) in files.iter_mut() {
        let mut v: Value = if name.starts_with("data/harnesses/") || name == openecraft_core::storage::INDEX { serde_json::from_slice(content).unwrap() } else { continue };
        if name == openecraft_core::storage::INDEX {
            v["project"]["format"] = format.into();
        } else {
            v.as_object_mut().into_iter().flatten().filter(|(_, h)| h.is_object()).for_each(|(_, h)| in_texts(h));
        }
        *content = serde_json::to_vec_pretty(&v).unwrap();
    }
    files
}

/// What a harness gives other programs: the interface, KBL and the bundle in 3D.
fn exports(prj: &Project) -> (Value, String, Vec<(String, usize)>) {
    let an = Analysis::build(prj);
    let h = &prj.harnesses[0];
    (harness_data(prj, &an, h), crate::kbl::container(prj, &an, h), solids(prj, &an, h).into_iter().map(|s| (s.name, s.triangles.len())).collect())
}

#[test]
fn a_project_from_before_the_numeric_ids_opens_saves_and_reloads_with_equal_exports() {
    use openecraft_core::{archive, storage};
    let prj = with_places();
    let expected = exports(&prj);
    let triangles = |name: &str| expected.2.iter().find(|s| s.0 == name).unwrap().1;
    assert!(triangles("P2") > 0 && triangles("P3") == 0, "the sleeve on S99 covers nothing");
    let mut file: Value = serde_json::from_str(&prj.to_json()).unwrap();
    file["harnesses"].as_array_mut().unwrap().iter_mut().for_each(in_texts);
    assert_eq!((&file["harnesses"][0]["fixings"][0]["id"], &file["harnesses"][0]["protections"][2]["segment"]), (&"F1".into(), &"S99".into()));
    // A development format and the one 0.1.8 writes.
    for format in [20_261_224, 20_261_227] {
        file["format"] = format.into();
        let folder = older_folder(&prj, format);
        assert!(folder.iter().any(|(name, content)| name.starts_with("data/harnesses/") && String::from_utf8_lossy(content).contains("\"S99\"")));
        let (from_file, conv) = archive::convert(&file.to_string()).unwrap();
        let (from_folder, _) = storage::join(&folder).unwrap();
        let h = &from_file.harnesses[0];
        let count = h.record_ids().count();
        assert_eq!(count, h.nodes.len() + h.segments.len() + 4);
        assert!(conv.steps.contains(&format!("{count} nodes, segments, protections and fixings of harnesses given IDs")), "{:?}", conv.steps);
        assert_eq!(from_folder.harnesses, from_file.harnesses, "the same IDs both ways");
        for old in [from_file, from_folder] {
            assert_eq!(exports(&old), expected);
            let (again, conv) = archive::convert(&old.to_json()).unwrap();
            assert!(conv.steps.is_empty() && again.harnesses == old.harnesses, "{:?}", conv.steps);
            let (split, _) = storage::join(&storage::split(&old).unwrap()).unwrap();
            assert_eq!(split.harnesses, old.harnesses);
            assert_eq!((exports(&again), exports(&split)), (expected.clone(), expected.clone()));
        }
    }
}

#[test]
fn branches_that_move_different_nodes_merge_also_with_one_from_before_the_numeric_ids() {
    use openecraft_core::storage::{join, merge::merge_files, split};
    // The base as it was, opened on both branches apart.
    let base = older_folder(&with_places(), 20_261_227);
    let open = || join(&base).unwrap().0;
    let (mut ours, mut theirs) = (open(), open());
    ours.harnesses[0].nodes[0].pos[0] = 111.0;
    theirs.harnesses[0].nodes[1].pos[1] = 222.0;
    theirs.harnesses[0].fixings[0].location = 0.125;
    let older = older_folder(&theirs, 20_261_227);
    let (ours, theirs) = (split(&ours).unwrap(), split(&theirs).unwrap());
    let converted = split(&open()).unwrap();
    for (base, ours, theirs) in [(&converted, &ours, &theirs), (&base, &ours, &theirs), (&base, &ours, &older), (&base, &older, &ours)] {
        let (merged, conflicts) = merge_files(base, ours, theirs);
        assert!(conflicts.is_empty(), "{conflicts:?}");
        let prj = join(&merged).unwrap().0;
        let h = &prj.harnesses[0];
        assert_eq!((h.nodes[0].pos[0], h.nodes[1].pos[1], h.fixings[0].location), (111.0, 222.0, 0.125));
        assert_eq!(h.record_ids().collect::<Vec<_>>(), open().harnesses[0].record_ids().collect::<Vec<_>>());
        assert_eq!(h.fixings[0].segment, harness::Place::Id(h.segments[1].id));
    }
}
