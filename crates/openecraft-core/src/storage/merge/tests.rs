use super::*;
use crate::model::{Page, Project};
use crate::sample::demo_project;
use crate::storage::{join, split, INDEX};

fn merged(path: &str, base: &str, ours: &str, theirs: &str) -> (String, Vec<String>) {
    let m = merge_file(path, base.as_bytes(), ours.as_bytes(), theirs.as_bytes()).unwrap();
    (String::from_utf8(m.content).unwrap(), m.conflicts)
}

/// The file `json` as the canonical writer writes it.
fn canon(json: &str) -> String {
    String::from_utf8(crate::storage::canonical::written(&serde_json::from_str(json).unwrap())).unwrap()
}

/// The page file `json` as the merge driver writes it: through the model type, the
/// values at their default left out.
fn canon_page(json: &str) -> String {
    merged("pages/1.json", json, json, json).0
}

/// Merges every file of two projects that come from `base`, like git with the merge
/// driver: files only one side changed are taken from it.
fn merge_projects(base: &Project, ours: &Project, theirs: &Project) -> (Project, Vec<String>) {
    let (out, conflicts) = merge_files(&split(base).unwrap(), &split(ours).unwrap(), &split(theirs).unwrap());
    (join(&out).unwrap().0, conflicts)
}

#[test]
fn an_unchanged_file_is_written_as_it_was_saved() {
    let mut prj = demo_project();
    prj.pages[1].symbols[0].pos.x = 0.1;
    for (path, content) in split(&prj).unwrap() {
        let m = merge_file(&path, &content, &content, &content).unwrap();
        assert!(m.content == content && m.conflicts.is_empty(), "{path}");
        // Also when both sides made the same change to an older file.
        assert!(merge_file(&path, b"{}", &content, &content).unwrap().content == content, "{path}");
    }
}

#[test]
fn fields_changed_by_one_side_are_taken() {
    let base = r#"{"id":1,"name":"1","description":"","symbols":[]}"#;
    let ours = r#"{"id":1,"name":"2","description":"","symbols":[]}"#;
    let theirs = r#"{"id":1,"name":"1","description":"Pump","symbols":[],"locked":true}"#;
    let (out, conflicts) = merged("pages/1.json", base, ours, theirs);
    assert_eq!(out, canon_page(r#"{"id":1,"name":"2","description":"Pump","locked":true}"#));
    assert!(out.contains("\"locked\": true") && !out.contains("symbols"), "{out}");
    assert!(conflicts.is_empty());
    // A file of no model type is merged as the JSON it holds.
    let (raw, raw_conflicts) = merged("data/layout.json", base, ours, theirs);
    assert_eq!(raw, canon(r#"{"id":1,"name":"2","description":"Pump","symbols":[],"locked":true}"#));
    assert!(raw_conflicts.is_empty());
    // A field one side set back to its default goes, if the other left it.
    let (out, conflicts) = merged("pages/1.json", theirs, theirs, base);
    assert_eq!(out, canon_page(base));
    assert!(conflicts.is_empty());
}

#[test]
fn records_of_a_list_are_merged_by_their_id() {
    let base = r#"{"symbols":[{"id":2,"tag":"-K1","pos":[1.0,2.0]},{"id":3,"tag":"-K2","pos":[5.0,2.0]},{"id":4,"tag":"-K3","pos":[9.0,2.0]}]}"#;
    // We moved -K1 and removed -K3, they renamed -K2 and added two symbols behind it.
    let ours = r#"{"symbols":[{"id":2,"tag":"-K1","pos":[1.0,8.0]},{"id":3,"tag":"-K2","pos":[5.0,2.0]}]}"#;
    let theirs = r#"{"symbols":[{"id":2,"tag":"-K1","pos":[1.0,2.0]},{"id":3,"tag":"-Q2","pos":[5.0,2.0]},{"id":7,"tag":"-F1","pos":[0.5,0.5]},{"id":8,"tag":"-F2","pos":[0.5,0.5]},{"id":4,"tag":"-K3","pos":[9.0,2.0]}]}"#;
    let (out, conflicts) = merged("pages/1.json", base, ours, theirs);
    assert_eq!(out, canon_page(r#"{"symbols":[{"id":2,"tag":"-K1","pos":[1,8]},{"id":3,"tag":"-Q2","pos":[5,2]},{"id":7,"tag":"-F1","pos":[0.5,0.5]},{"id":8,"tag":"-F2","pos":[0.5,0.5]}]}"#));
    assert!(conflicts.is_empty(), "{conflicts:?}");
}

#[test]
fn what_both_sides_changed_is_a_conflict_and_keeps_ours() {
    let base = r#"{"symbols":[{"id":2,"tag":"-K1","pos":[1.0,2.0]},{"id":3,"tag":"-K2"}]}"#;
    let ours = r#"{"symbols":[{"id":2,"tag":"-Q1","pos":[1.0,3.0]}]}"#;
    let theirs = r#"{"symbols":[{"id":2,"tag":"-M1","pos":[4.0,2.0]},{"id":3,"tag":"-K9"}]}"#;
    let (out, conflicts) = merged("pages/1.json", base, ours, theirs);
    assert_eq!(out, canon_page(ours));
    // The position (a point is one value, not x from them and y from us), the tag and the
    // symbol we removed and they changed.
    assert_eq!(conflicts, ["symbols[2].pos", "symbols[2].tag", "symbols[3]"]);
    // The other way round the symbol they removed stays, as we changed it.
    let (out, conflicts) = merged("pages/1.json", base, theirs, ours);
    assert_eq!(out, canon_page(theirs));
    assert_eq!(conflicts.len(), 3);
    // A point only one side moved is taken.
    let moved = r#"{"symbols":[{"id":2,"tag":"-K1","pos":[4.0,2.0]},{"id":3,"tag":"-K2"}]}"#;
    assert_eq!(merged("pages/1.json", base, base, moved), (canon_page(moved), Vec::new()));
    // In a file of no model type a list of numbers without ids is one value.
    let (base, ours, theirs) = (r#"{"a":{"v":[1,2]}}"#, r#"{"a":{"v":[1,3]}}"#, r#"{"a":{"v":[4,2]}}"#);
    assert_eq!(merged("data/layout.json", base, ours, theirs), (canon(ours), vec!["a.v".to_string()]));
    // A file of another kind on one side.
    assert_eq!(merged("data/layout.json", "{}", "[1]", r#"{"a":1}"#).1, ["/"]);
    assert!(merge_file("pages/1.json", b"", b"{", b"{}").unwrap_err().contains("pages/1.json"));
}

#[test]
fn two_new_objects_with_the_same_id_are_a_conflict() {
    let base = r#"{"symbols":[{"id":2,"tag":"-K1"}]}"#;
    let ours = r#"{"symbols":[{"id":2,"tag":"-K1"},{"id":9,"tag":"-S1"}]}"#;
    let theirs = r#"{"symbols":[{"id":2,"tag":"-K1"},{"id":9,"tag":"-P1"}]}"#;
    let (out, conflicts) = merged("pages/1.json", base, ours, theirs);
    assert_eq!(out, canon_page(ours));
    assert_eq!(conflicts, ["symbols[9]"]);
    // The same object added on both sides (a merge taken over before) is none.
    assert!(merged("pages/1.json", base, ours, ours).1.is_empty());
    // Neither is a page file that is new on both sides with the same content; with
    // another content it is another page with the same id.
    assert!(merged("pages/9.json", "", ours, ours).1.is_empty());
    assert_eq!(merged("pages/9.json", "", ours, theirs), (canon_page(ours), vec!["/".to_string()]));
    // The order of a list that is new on both sides holds the records of both.
    assert_eq!(merged("data/cables/order.json", "", r#"["1"]"#, r#"["2"]"#), (canon(r#"["1","2"]"#), Vec::new()));
}

#[test]
fn orders_and_the_id_counter_merge_without_conflicts() {
    // Both sides added a page: the order of the pages in the index.
    let base = r#"{"layout":1,"pages":["1","2","3"],"project":{"format":2,"info":{"name":"A"}}}"#;
    let ours = r#"{"layout":1,"pages":["1","10","2","3"],"project":{"format":2,"info":{"name":"A"}}}"#;
    let theirs = r#"{"layout":1,"pages":["1","2","11","3"],"project":{"format":2,"info":{"name":"B"}}}"#;
    let (out, conflicts) = merged("plant.oecp", base, ours, theirs);
    assert_eq!(out, canon(r#"{"layout":1,"pages":["1","10","2","11","3"],"project":{"format":2,"info":{"name":"B"}}}"#));
    assert!(conflicts.is_empty());
    // One removed a part, the other added two.
    let (out, conflicts) = merged("data/parts/order.json", r#"["a","b","c"]"#, r#"["a","c"]"#, r#"["x","a","b","c","y"]"#);
    assert_eq!((out.as_str(), conflicts.len()), (canon(r#"["x","a","c","y"]"#).as_str(), 0));
    // Other lists of texts are one value: the pins of a symbol keep their places.
    assert_eq!(merged("pages/1.json", r#"{"pins":["1","2"]}"#, r#"{"pins":["3","2"]}"#, r#"{"pins":["1","4"]}"#).1, ["pins"]);
    // Both sides created objects: the larger counter.
    assert_eq!(merged("data/next_id.json", "100", "140", "112").0, "140\n");
    assert_eq!(merged("data/next_id.json", "100", "105", "112"), ("112\n".to_string(), Vec::new()));
}

#[test]
fn an_index_of_a_newer_layout_is_not_merged() {
    let index = |layout: u32, name: &str| format!(r#"{{"layout":{layout},"pages":["1"],"project":{{"format":2,"info":{{"name":"{name}"}}}}}}"#);
    let (base, ours) = (index(crate::storage::LAYOUT, "A"), index(crate::storage::LAYOUT, "B"));
    assert!(merge_file("p.oecp", base.as_bytes(), ours.as_bytes(), ours.as_bytes()).is_ok());
    let newer = index(crate::storage::LAYOUT + 1, "C");
    for (o, t) in [(&ours, &newer), (&newer, &ours)] {
        let err = merge_file("p.oecp", base.as_bytes(), o.as_bytes(), t.as_bytes()).unwrap_err();
        assert!(err.contains("newer version"), "{err}");
    }
    // The other files do not name a layout.
    assert!(merge_file("pages/1.json", b"{}", br#"{"layout":9}"#, br#"{"layout":9,"a":1}"#).is_ok());
}

#[test]
fn an_index_of_a_newer_format_is_not_merged() {
    use crate::model::{FORMAT, NEWEST_FORMAT};
    let named = |format: &str, name: &str| format!(r#"{{"layout":{},"pages":["1"],"project":{{"format":{format},"info":{{"name":"{name}"}}}}}}"#, crate::storage::LAYOUT);
    let index = |format: crate::model::FileFormat, name: &str| named(&format.number().to_string(), name);
    let (base, ours) = (index(FORMAT, "A"), index(FORMAT, "B"));
    let newer = index(NEWEST_FORMAT + 1, "C");
    // A dated format, by number or as a text, and a text that names no format.
    let (dated, as_text, unknown) = (named("20990115", "D"), named(r#""2099.01.15""#, "E"), named(r#""soon""#, "F"));
    // The index of a split project and `project.json` of a project folder.
    for file in ["p.oecp", "project.json"] {
        assert!(merge_file(file, base.as_bytes(), ours.as_bytes(), ours.as_bytes()).is_ok(), "{file}");
        for (o, t) in [(&ours, &newer), (&newer, &ours)] {
            let err = merge_file(file, base.as_bytes(), o.as_bytes(), t.as_bytes()).unwrap_err();
            assert!(err.contains("newer version") && err.contains(&format!("format {}", NEWEST_FORMAT + 1)), "{file}: {err}");
        }
        for theirs in [&dated, &as_text] {
            let err = merge_file(file, base.as_bytes(), ours.as_bytes(), theirs.as_bytes()).unwrap_err();
            assert!(err.contains("format 2099.01.15") && err.contains("release of 2099.01.15"), "{file}: {err}");
        }
        assert!(merge_file(file, base.as_bytes(), ours.as_bytes(), unknown.as_bytes()).is_err(), "{file}");
    }
    // The other files do not name the format of the project.
    assert!(merge_file("pages/1.json", b"{}", br#"{"project":{"format":99}}"#, br#"{"project":{"format":99},"a":1}"#).is_ok());
}

#[test]
fn projects_edited_on_two_branches_merge_file_by_file() {
    let base = demo_project();
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    // We: a page renamed, a symbol moved, a device changed, a page added.
    ours.pages[0].description = "Ours".into();
    ours.pages[1].symbols[0].pos.x += 10.0;
    let tag = ours.devices.keys().next().unwrap().clone();
    ours.devices.get_mut(&tag).unwrap().description = "Ours".into();
    let id = ours.new_id();
    ours.pages.push(Page::new(id, "90", "Ours", crate::model::PageKind::Schematic));
    // They: another symbol of the same page moved, another page changed, the project
    // renamed, a part removed.
    theirs.pages[1].symbols[1].pos.y += 10.0;
    theirs.pages[2].description = "Theirs".into();
    theirs.info.name = "Theirs".into();
    let part = theirs.parts.pop().unwrap();

    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert_eq!((merged.pages[0].description.as_str(), merged.pages[2].description.as_str()), ("Ours", "Theirs"));
    assert_eq!(merged.pages[1].symbols[0].pos, ours.pages[1].symbols[0].pos);
    assert_eq!(merged.pages[1].symbols[1].pos, theirs.pages[1].symbols[1].pos);
    assert_eq!(merged.devices[&tag].description, "Ours");
    assert_eq!(merged.info.name, "Theirs");
    assert_eq!(merged.pages.len(), base.pages.len() + 1);
    assert!(!merged.parts.iter().any(|p| p.number == part.number));
    assert_eq!(merged.next_id, ours.next_id);
    assert!(crate::verify::verify_with(&merged, &crate::analysis::Analysis::build(&merged)).findings.iter().all(|f| f.severity != crate::issue::Severity::Error));

    // Both sides create an object: the same id on two pages. The files merge, the
    // verification finds the id and repairs it.
    let id = theirs.new_id();
    theirs.pages.push(Page::new(id, "91", "Theirs", crate::model::PageKind::Schematic));
    let (mut merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert_eq!(conflicts.len(), 1, "{conflicts:?}");
    assert!(conflicts[0].starts_with(&format!("pages/{id}.json")));
    assert_eq!(merged.pages.len(), ours.pages.len());
    assert!(split(&merged).unwrap().contains_key(INDEX));
    let _ = crate::verify::repair(&mut merged);
    assert!(crate::verify::verify_with(&merged, &crate::analysis::Analysis::build(&merged)).findings.iter().all(|f| !f.repairable));
}

#[test]
fn property_rows_are_merged_by_object_and_property() {
    use crate::properties::{self, DataType, Object, ObjectClass, PropDef};
    let mut base = demo_project();
    for key in ["user.a", "user.b"] {
        properties::define(&mut base, PropDef { key: key.into(), name: key.into(), class: ObjectClass::Device, ty: DataType::Text, ..Default::default() }).unwrap();
    }
    let mut tags = base.devices.keys().cloned();
    let (tag, other) = (tags.next().unwrap(), tags.next().unwrap());
    let device = Object::Device(tag);
    properties::set(&mut base, &device, "user.a", "base").unwrap();
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    // Different properties and objects: no conflict; the same one changed on both sides is one.
    properties::set(&mut ours, &device, "user.b", "ours").unwrap();
    properties::set(&mut theirs, &Object::Device(other.clone()), "user.a", "theirs").unwrap();
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert_eq!(properties::get(&merged, &device, "user.a"), "base");
    assert_eq!(properties::get(&merged, &device, "user.b"), "ours");
    assert_eq!(properties::get(&merged, &Object::Device(other.clone()), "user.a"), "theirs");
    properties::set(&mut ours, &Object::Device(other.clone()), "user.a", "ours too").unwrap();
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert_eq!(conflicts.len(), 1, "{conflicts:?}");
    assert_eq!(properties::get(&merged, &Object::Device(other), "user.a"), "ours too", "ours is kept");
}

#[test]
fn two_sides_moving_different_identifiers_do_not_conflict() {
    use crate::structure::Aspect::{Function as F, Location as L};
    let mut base = demo_project();
    for (aspect, id) in [(F, "M1"), (F, "M2"), (F, "M3"), (L, "L1"), (L, "L2")] {
        base.structures.define(aspect, id, "");
    }
    base.normalize();
    let at = |prj: &Project, aspect: crate::structure::Aspect, id: &str| prj.structures.segments.iter().position(|s| s.aspect == aspect && s.identifier == id).unwrap();
    // The first move in each of two levels.
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.structures.move_segment(F, "M3", Some("M1")).unwrap();
    theirs.structures.move_segment(L, "L2", Some("L1")).unwrap();
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert!(at(&merged, F, "M3") < at(&merged, F, "M1") && at(&merged, L, "L2") < at(&merged, L, "L1"));
    // Two moves in a level that has its keys.
    let base = merged;
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.structures.move_segment(F, "M2", Some("M3")).unwrap();
    theirs.structures.move_segment(F, "M1", None).unwrap();
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert!(at(&merged, F, "M2") < at(&merged, F, "M3") && at(&merged, F, "M3") < at(&merged, F, "M1"));
}

/// The known limit: the first move keys the whole level, so two sides that each make the
/// first move in one level that holds different rows on each side give its rows different
/// keys, and the structure file conflicts (ours is kept).
#[test]
fn first_moves_in_one_level_with_different_rows_conflict() {
    use crate::structure::Aspect::Function as F;
    let mut base = demo_project();
    for id in ["M1", "M2", "M3"] {
        base.structures.define(F, id, "");
    }
    base.normalize();
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.structures.define(F, "M4", "");
    ours.normalize();
    ours.structures.move_segment(F, "M4", Some("M1")).unwrap();
    theirs.structures.move_segment(F, "M3", Some("M1")).unwrap();
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(!conflicts.is_empty() && conflicts.iter().all(|c| c.contains("structures")), "{conflicts:?}");
    assert_eq!(merged.structures.segment(F, "M1").map(|s| s.sort_key.as_str()), ours.structures.segment(F, "M1").map(|s| s.sort_key.as_str()), "ours is kept");
}

#[test]
fn a_new_identifier_in_a_keyed_level_does_not_make_a_later_move_conflict() {
    use crate::structure::Aspect::Function as F;
    let mut base = demo_project();
    for id in ["M1", "M2", "M3"] {
        base.structures.define(F, id, "");
    }
    base.normalize();
    base.structures.move_segment(F, "M2", Some("M1")).unwrap();
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.structures.define(F, "M4", "");
    ours.normalize();
    ours.structures.move_segment(F, "M1", Some("M2")).unwrap();
    theirs.structures.move_segment(F, "M3", Some("M2")).unwrap();
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let at = |id: &str| merged.structures.segments.iter().position(|s| s.aspect == F && s.identifier == id).unwrap();
    assert!(at("M1") < at("M2") && at("M3") < at("M2"), "both moves are kept");
}

#[test]
fn moves_in_two_strips_and_a_new_terminal_merge_without_conflicts() {
    use crate::strips::{move_before, terminals};
    let mut base = demo_project();
    // Terminals 2 and 3 of -X1 make a strip -X2 of their own; both strips have a stored order,
    // as an older file has it, which the open turns into keys.
    for t in terminals(&base, "-X1").into_iter().filter(|t| t.label == "2" || t.label == "3") {
        base.pages[t.page].symbols[t.sym].tag = "-X2".into();
    }
    base.strips.entry("-X1".into()).or_default().order = vec!["1".into(), "PE".into()];
    base.strips.entry("-X2".into()).or_default().order = vec!["2".into(), "3".into()];
    base.normalize();
    let labels = |prj: &Project, strip: &str| terminals(prj, strip).into_iter().map(|t| t.label).collect::<Vec<_>>();
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    move_before(&mut ours, "-X1", "PE", Some("1")).unwrap();
    move_before(&mut theirs, "-X2", "3", Some("2")).unwrap();
    // They also draw a terminal 0 on -X1: it has no key and takes its place by designation,
    // right before the first keyed number (`manual_rank`).
    let t = terminals(&theirs, "-X1")[0].clone();
    let mut new = theirs.pages[t.page].symbols[t.sym].clone();
    new.id = theirs.new_id();
    new.label = "0".into();
    new.sort_key.clear();
    new.pos.x += 300.0;
    theirs.pages[t.page].symbols.push(new);
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert_eq!(labels(&merged, "-X1"), ["PE", "0", "1"]);
    assert_eq!(labels(&merged, "-X2"), ["3", "2"]);
}

/// A move changes the key of the moved terminal alone (roadmap 2.21), so two sides that each
/// move a terminal of one strip merge without a conflict, and both moves are kept.
#[test]
fn two_moves_in_one_strip_merge_without_conflicts() {
    use crate::strips::{move_before, set_order, terminals};
    let mut base = demo_project();
    set_order(&mut base, "-X1", &["1", "2", "3", "PE"].map(String::from));
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    move_before(&mut ours, "-X1", "3", Some("1")).unwrap();
    move_before(&mut theirs, "-X1", "PE", Some("2")).unwrap();
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert_eq!(terminals(&merged, "-X1").into_iter().map(|t| t.label).collect::<Vec<_>>(), ["3", "1", "PE", "2"]);
}

/// A page of the demo as layout 2 wrote it: on one line, every value at its default spelled out.
fn layout_2_page(prj: &Project, pg: &Page) -> String {
    use crate::model::structure_refs::{pages_scope, store_form, Rows};
    store_form(&Rows::of_project(&prj.complete()), || pages_scope(|| serde_json::to_string(pg))).unwrap()
}

#[test]
fn a_page_of_layout_2_merges_with_one_of_this_layout_by_its_values() {
    let prj = demo_project();
    let pg = &prj.pages[1];
    // A symbol that is not turned: the files of this layout leave its rotation out.
    let k = pg.symbols.iter().position(|s| s.rot == 0).unwrap();
    let path = format!("pages/{}.json", pg.id);
    let base = layout_2_page(&prj, pg);
    assert!(base.contains("\"rot\":0"), "{base}");
    // We saved with this version (the defaults left out) and changed the description,
    // they still wrote layout 2 and turned a symbol.
    let mut ours = prj.clone();
    ours.pages[1].description = "Ours".into();
    let ours_file = split(&ours).unwrap()[&path].clone();
    let unturned = &serde_json::from_slice::<serde_json::Value>(&ours_file).unwrap()["symbols"][k];
    assert!(unturned["id"] == pg.symbols[k].id && unturned.get("rot").is_none(), "{unturned}");
    let mut theirs = prj.clone();
    theirs.pages[1].symbols[k].rot = 1;
    let (out, conflicts) = merged(&path, &base, std::str::from_utf8(&ours_file).unwrap(), &layout_2_page(&theirs, &theirs.pages[1]));
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let mut both = ours.clone();
    both.pages[1].symbols[k].rot = 1;
    // The merged page is the file this version writes of both changes.
    assert_eq!(out, String::from_utf8(split(&both).unwrap()[&path].clone()).unwrap());
}

#[test]
fn records_added_to_a_list_the_other_side_emptied_are_kept() {
    let mut prj = demo_project();
    let pg = prj.pages[1].id;
    let path = format!("pages/{pg}.json");
    prj.pages[1].symbols.truncate(1);
    let file = |prj: &Project| String::from_utf8(split(prj).unwrap()[&path].clone()).unwrap();
    // We removed the only symbol (the list is left out), they added one.
    let mut ours = prj.clone();
    ours.pages[1].symbols.clear();
    assert!(!file(&ours).contains("\"symbols\""));
    let mut theirs = prj.clone();
    let mut added = theirs.pages[1].symbols[0].clone();
    added.id = theirs.new_id();
    added.pos.x += 20.0;
    theirs.pages[1].symbols.push(added.clone());
    let (out, conflicts) = merged(&path, &file(&prj), &file(&ours), &file(&theirs));
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let mut both = ours.clone();
    both.pages[1].symbols.push(added);
    assert_eq!(out, file(&both));
}

#[test]
fn fields_the_model_does_not_know_are_kept() {
    // A newer version wrote a field into a strip record; we changed the spares.
    let base = r#"{"-X1":{"spares":1}}"#;
    let ours = r#"{"-X1":{"spares":2}}"#;
    let theirs = r#"{"-X1":{"spares":1,"future":{"a":1}}}"#;
    for (ours, theirs) in [(ours, theirs), (theirs, ours)] {
        let (out, conflicts) = merged("data/strips/a/X1.json", base, ours, theirs);
        assert!(conflicts.is_empty(), "{conflicts:?}");
        assert_eq!(out, canon(r#"{"-X1":{"spares":2,"future":{"a":1}}}"#));
    }
    // Also where neither side touched it.
    let (base, ours) = (r#"{"-X1":{"spares":1,"future":3}}"#, r#"{"-X1":{"spares":2,"future":3}}"#);
    let theirs = r#"{"-X1":{"spares":1,"future":3,"pe_rail":true}}"#;
    assert_eq!(merged("data/strips/a/X1.json", base, ours, theirs), (canon(r#"{"-X1":{"spares":2,"future":3,"pe_rail":true}}"#), Vec::new()));
}

#[test]
fn a_side_the_model_cannot_read_is_merged_without_the_defaults_of_the_others() {
    let prj = demo_project();
    let pg = &prj.pages[1];
    let k = pg.symbols.iter().position(|s| s.label.is_empty() && s.rot == 0).unwrap();
    let path = format!("pages/{}.json", pg.id);
    // Base and theirs of layout 2 (every default written out); they gave a symbol a label.
    let base = layout_2_page(&prj, pg);
    let mut theirs = prj.clone();
    theirs.pages[1].symbols[k].label = "X1".into();
    let theirs = layout_2_page(&theirs, &theirs.pages[1]);
    // Ours of a newer version: a kind of page this one does not know, the defaults left out.
    let mut ours: serde_json::Value = serde_json::from_slice(&split(&prj).unwrap()[&path]).unwrap();
    ours["kind"] = "Hologram".into();
    ours["description"] = "Ours".into();
    let ours = ours.to_string();
    for (o, t) in [(&ours, &theirs), (&theirs, &ours)] {
        let (out, conflicts) = merged(&path, &base, o, t);
        assert!(conflicts.is_empty(), "{conflicts:?}");
        let out: serde_json::Value = serde_json::from_str(&out).unwrap();
        let symbol = &out["symbols"][k];
        assert_eq!((out["kind"].as_str(), out["description"].as_str(), symbol["label"].as_str()), (Some("Hologram"), Some("Ours"), Some("X1")));
        // The values at their default stay left out.
        assert!(symbol.get("rot").is_none() && symbol.get("mirror").is_none(), "{symbol}");
    }
}

#[test]
fn revisions_templates_and_baselines_of_layout_2_merge_by_their_values() {
    use crate::model::page_templates::PageTemplate;
    use crate::model::revision::Revision;
    let mut prj = demo_project();
    let mut template = PageTemplate { name: "Motor".into(), ..Default::default() };
    template.content.symbols.push(crate::model::SymbolInst { rot: 0, ..prj.pages[1].symbols[0].clone() });
    prj.page_templates.push(template);
    prj.revisions.push(Revision { name: "A".into(), ..Default::default() });
    let file = |prj: &Project, path: &str| String::from_utf8(split(prj).unwrap()[path].clone()).unwrap();
    // The file as layout 2 wrote it: every default written out, on one line.
    let layout_2 = |prj: &Project, path: &str| match path {
        "data/page_templates.json" => serde_json::to_string(&prj.page_templates).unwrap(),
        _ => serde_json::to_string(&prj.revisions).unwrap(),
    };
    let base = layout_2(&prj, "data/page_templates.json");
    assert!(base.contains("\"rot\":0"), "{base}");
    // They turned the symbol of the template (layout 2); our upgrade wrote the file in this
    // layout and changed nothing (a list of records without ids is one value).
    for path in ["data/page_templates.json", "data/revisions.json"] {
        let mut theirs = prj.clone();
        theirs.page_templates[0].content.symbols[0].rot = 1;
        theirs.revisions[0].description = "Theirs".into();
        let (out, conflicts) = merged(path, &layout_2(&prj, path), &file(&prj, path), &layout_2(&theirs, path));
        assert!(conflicts.is_empty(), "{path}: {conflicts:?}");
        assert_eq!(out, file(&theirs, path));
    }
    // A baseline is read as one.
    let mut with = prj.clone();
    with.baselines.push(crate::model::compare::Baseline { name: "As built".into(), project: crate::model::compare::Stored(prj.clone().into()), ..Default::default() });
    // Files before #1178 held them; they are written no more.
    let files = split(&with).unwrap();
    assert!(!files.keys().any(|path| path.starts_with("data/baselines/")));
    let (path, content) = (&"data/baselines/As built.json".to_string(), &serde_json::to_vec(&with.baselines[0]).unwrap());
    assert!(through_of(path).is_some());
    assert!(merge_file(path, content, content, content).unwrap().conflicts.is_empty());
}

#[test]
fn a_merge_with_a_side_of_an_older_layout_has_the_older_layout() {
    let index = |layout: u32, name: &str| format!(r#"{{"layout":{layout},"pages":["1"],"project":{{"format":2,"info":{{"name":"{name}"}}}}}}"#);
    let layout = |out: &str| serde_json::from_str::<serde_json::Value>(out).unwrap()["layout"].as_u64();
    let (base, upgraded, old) = (index(2, "A"), index(crate::storage::LAYOUT, "A"), index(2, "B"));
    for (o, t) in [(&upgraded, &old), (&old, &upgraded)] {
        let (out, conflicts) = merged("p.oecp", &base, o, t);
        assert!(conflicts.is_empty(), "{conflicts:?}");
        assert_eq!(layout(&out), Some(2), "{out}");
    }
    // Both upgraded: this layout.
    let theirs = index(crate::storage::LAYOUT, "B");
    assert_eq!(layout(&merged("p.oecp", &base, &upgraded, &theirs).0), Some(crate::storage::LAYOUT as u64));
}

#[test]
fn a_file_edited_by_hand_is_written_canonical_with_the_same_meaning() {
    let prj = demo_project();
    let mut typed = 0;
    for (path, content) in split(&prj).unwrap().into_iter().filter(|(path, _)| path.ends_with(".json") || path == INDEX) {
        let canonical = canonical_file(&path, &content).unwrap();
        assert!(canonical.content == content && !canonical.untyped, "{path}");
        // On one line, keys sorted, values at their default written: the same file again.
        let mut value: serde_json::Value = serde_json::from_slice(&content).unwrap();
        if let Some(fields) = value.as_object_mut().filter(|_| path.starts_with("pages/") && !path.ends_with(crate::storage::graphics::EXT)) {
            fields.insert("locked".into(), false.into());
            fields.entry("texts").or_insert(serde_json::json!([]));
        }
        let edited = serde_json::to_vec(&value).unwrap();
        let once = canonical_file(&path, &edited).unwrap().content;
        // The key order is known for the files of a model type; others keep the order they have.
        if through_of(&path).is_some() {
            assert!(once == content, "{path}: {}", String::from_utf8_lossy(&once));
            typed += 1;
        } else {
            assert_eq!(serde_json::from_slice::<serde_json::Value>(&once).unwrap(), serde_json::from_slice::<serde_json::Value>(&content).unwrap(), "{path}");
        }
        assert!(canonical_file(&path, &once).unwrap().content == once, "{path}");
    }
    assert!(typed > 10, "{typed}");
    assert!(canonical_file("pages/1.json", b"{\"id\": 1,").is_err());
}

#[test]
fn a_typed_file_that_does_not_read_as_its_type_is_marked_untyped() {
    let prj = demo_project();
    let files = split(&prj).unwrap();
    let (path, content) = files.iter().find(|(path, _)| path.starts_with("pages/")).unwrap();
    let mut value: serde_json::Value = serde_json::from_slice(content).unwrap();
    value["locked"] = "no".into();
    assert!(canonical_file(path, &serde_json::to_vec(&value).unwrap()).unwrap().untyped);
    // A file of no model type is never untyped.
    assert!(!canonical_file("data/order.json", b"[1, 2]").unwrap().untyped);
}

#[test]
fn graphics_and_engineering_of_one_page_changed_on_two_branches_merge_cleanly() {
    use crate::model::Shape;
    let mut base = demo_project();
    let p = base.pages.iter().position(|pg| !pg.symbols.is_empty()).unwrap();
    for _ in 0..2 {
        let id = base.new_id();
        base.pages[p].graphics_mut().shapes_mut().push(Shape { id, ..Default::default() });
    }
    // Ours: the drawing of the page; theirs: a symbol of the same page.
    let mut ours = base.clone();
    ours.pages[p].graphics_mut().shapes_mut()[0].dashed = true;
    let line = ours.new_id();
    ours.pages[p].graphics_mut().shapes_mut().push(Shape { id: line, ..Default::default() });
    let mut theirs = base.clone();
    theirs.pages[p].symbols[0].pos.x += 8.0;
    let mut both = ours.clone();
    both.pages[p].symbols[0].pos.x += 8.0;
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert!(merged == both);
    // The graphics file through its type: each side changed another line of it.
    let mut theirs = base.clone();
    theirs.pages[p].graphics_mut().shapes_mut()[1].dashed = true;
    let mut both = ours.clone();
    both.pages[p].graphics_mut().shapes_mut()[1].dashed = true;
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert!(merged == both);
}

#[test]
fn two_branches_that_both_draw_on_a_page_without_graphics_merge() {
    use crate::model::Shape;
    let mut base = demo_project();
    let id = base.new_id();
    base.pages.push(Page::new(id, "9", "Empty", crate::model::PageKind::Schematic));
    let path = crate::storage::graphics::path(id);
    assert!(!split(&base).unwrap().contains_key(&path));
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.pages.last_mut().unwrap().graphics_mut().shapes_mut().push(Shape { id: 1 << 40, ..Default::default() });
    theirs.pages.last_mut().unwrap().graphics_mut().shapes_mut().push(Shape { id: 1 << 41, ..Default::default() });
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert_eq!(merged.pages.last().unwrap().graphics().shapes().len(), 2);
}

/// Each page file of layout 3 holds the whole page; the index names layout 3.
fn layout_3(prj: &Project) -> crate::storage::Files {
    crate::storage::layout_3_files(prj)
}

#[test]
fn a_page_file_of_layout_3_merged_with_the_files_of_layout_4_keeps_the_shapes_of_both() {
    use crate::model::Shape;
    let mut base = demo_project();
    let p = base.pages.iter().position(|pg| !pg.symbols.is_empty()).unwrap();
    let first = base.new_id();
    base.pages[p].graphics_mut().shapes_mut().push(Shape { id: first, ..Default::default() });
    // Ours, with the version before: a shape more. Theirs, saved by this version: the page's description.
    let mut ours = base.clone();
    let added = ours.new_id();
    ours.pages[p].graphics_mut().shapes_mut().push(Shape { id: added, dashed: true, ..Default::default() });
    let mut theirs = base.clone();
    theirs.pages[p].description = "Theirs".into();
    let (out, conflicts) = merge_files(&layout_3(&base), &layout_3(&ours), &split(&theirs).unwrap());
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let merged = join(&out).unwrap().0;
    let ids: Vec<u64> = merged.pages[p].graphics().shapes().iter().map(|s| s.id).collect();
    assert_eq!(ids, [first, added]);
    assert_eq!(merged.pages[p].description, "Theirs");
}

#[test]
fn a_page_file_and_a_graphics_file_with_different_documents_are_a_conflict() {
    use crate::document::Document;
    let mut prj = demo_project();
    let id = prj.new_id();
    let mut doc = Page::new(id, "8", "Data sheet", crate::model::PageKind::Document);
    *doc.graphics_mut().document_mut() = Some(Document::new("sheet.pdf", b"%PDF-1.4 test"));
    prj.pages.push(doc);
    let (old, new) = (layout_3(&prj), split(&prj).unwrap());
    let (page, drawn) = (format!("pages/{id}.json"), crate::storage::graphics::path(id));
    // The page file of layout 3 beside the graphics file: the same document is the page's.
    let mut files = new.clone();
    files.insert(page.clone(), old[&page].clone());
    assert!(join(&files).unwrap().0 == prj);
    // Another document in the page file: neither is taken.
    let mut other = prj.clone();
    *other.pages.last_mut().unwrap().graphics_mut().document_mut() = Some(Document::new("other.pdf", b"%PDF-1.4 other"));
    let theirs = layout_3(&other);
    files.insert(page.clone(), theirs[&page].clone());
    files.extend(theirs.into_iter().filter(|(name, _)| name.starts_with(crate::storage::EMBEDDED)));
    let err = join(&files).unwrap_err();
    assert!(err.contains(&page) && err.contains(&drawn), "{err}");
}

#[test]
fn an_emptied_list_of_a_graphics_file_merges_with_a_shape_the_other_side_added() {
    use crate::model::{ImageItem, Shape};
    let mut base = demo_project();
    for _ in 0..2 {
        let id = base.new_id();
        base.pages[0].graphics_mut().shapes_mut().push(Shape { id, ..Default::default() });
    }
    let image = base.new_id();
    base.pages[0].graphics_mut().images_mut().push(ImageItem { id: image, ..Default::default() });
    let mut ours = base.clone();
    ours.pages[0].graphics_mut().shapes_mut().clear();
    let mut theirs = base.clone();
    let added = theirs.new_id();
    theirs.pages[0].graphics_mut().shapes_mut().push(Shape { id: added, ..Default::default() });
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert_eq!(merged.pages[0].graphics().shapes().iter().map(|s| s.id).collect::<Vec<_>>(), [added]);
    assert_eq!(merged.pages[0].graphics().images().len(), 1);
}

#[test]
fn erasing_the_last_line_of_a_page_and_drawing_on_it_merge() {
    use crate::model::Shape;
    let mut base = demo_project();
    let line = base.new_id();
    base.pages[0].graphics_mut().shapes_mut().push(Shape { id: line, ..Default::default() });
    // Through the store, as a save writes it: the graphics file stays, empty.
    let mut ours = base.clone();
    ours.pages[0].graphics_mut().shapes_mut().clear();
    let path = crate::storage::graphics::path(base.pages[0].id);
    let mut ours_files = split(&base).unwrap();
    let set = crate::store::Changeset::between(Some(&base), &ours).unwrap();
    assert!(!set.removed.contains(&path));
    ours_files.extend(set.pages.clone());
    let mut theirs = base.clone();
    let added = theirs.new_id();
    theirs.pages[0].graphics_mut().shapes_mut().push(Shape { id: added, ..Default::default() });
    let (out, conflicts) = merge_files(&split(&base).unwrap(), &ours_files, &split(&theirs).unwrap());
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert_eq!(join(&out).unwrap().0.pages[0].graphics().shapes().iter().map(|s| s.id).collect::<Vec<_>>(), [added]);
    // A file one side removed and the other changed is a conflict, as in git.
    let mut removed = split(&base).unwrap();
    removed.remove(&path);
    let (_, conflicts) = merge_files(&split(&base).unwrap(), &removed, &split(&theirs).unwrap());
    assert_eq!(conflicts, [format!("{path}: modify/delete")]);
}

#[test]
fn two_new_pages_with_the_same_id_conflict_in_both_their_files() {
    use crate::model::{Dimension, Shape};
    let base = demo_project();
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    let id = ours.new_id();
    assert_eq!(theirs.new_id(), id);
    let mut wiring = Page::new(id, "91", "Wiring", crate::model::PageKind::Schematic);
    wiring.graphics_mut().shapes_mut().push(Shape { id: 1 << 40, ..Default::default() });
    let mut cover = Page::new(id, "91", "Cover", crate::model::PageKind::Schematic);
    cover.graphics_mut().shapes_mut().push(Shape { id: 1 << 41, ..Default::default() });
    cover.graphics_mut().dimensions_mut().push(Dimension { id: 1 << 42, ..Default::default() });
    ours.pages.push(wiring.clone());
    theirs.pages.push(cover);
    let (page, drawn) = (format!("pages/{id}.json"), crate::storage::graphics::path(id));
    let (_, conflicts) = merge_projects(&base, &ours, &theirs);
    assert_eq!(conflicts, [format!("{drawn}: /"), format!("{page}: /")]);
    // The driver too: a graphics file new on both sides is two objects.
    let (o, t) = (split(&ours).unwrap(), split(&theirs).unwrap());
    assert_eq!(merge_file(&drawn, b"", &o[&drawn], &t[&drawn]).unwrap().conflicts, ["/"]);
    // Only one of them drawn: the page file conflicts.
    let mut plain = base.clone();
    let mut undrawn = wiring;
    undrawn.graphics_mut().shapes_mut().clear();
    plain.pages.push(undrawn);
    let (_, conflicts) = merge_projects(&base, &plain, &theirs);
    assert_eq!(conflicts, [format!("{page}: /")]);
}

/// The demo with the cables -W1 to -W3 of client 0, all in the group file `0.0-15`.
fn with_three_cables() -> Project {
    let mut prj = demo_project();
    prj.cables.clear();
    for counter in 1..=3 {
        prj.cables.push(crate::model::Cable { id: crate::objectid::make(0, counter), tag: format!("-W{counter}"), ..Default::default() });
    }
    prj
}

#[test]
fn two_branches_that_change_different_records_of_one_group_file_merge_cleanly() {
    let base = with_three_cables();
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.cables[0].description = "Ours".into();
    theirs.cables[2].length = 12.0;
    let group = "data/cables/0.0-15.json";
    let (b, o, t) = (split(&base).unwrap(), split(&ours).unwrap(), split(&theirs).unwrap());
    assert!(b[group] != o[group] && b[group] != t[group]);
    let m = merge_file(group, &b[group], &o[group], &t[group]).unwrap();
    assert!(m.conflicts.is_empty(), "{:?}", m.conflicts);
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert_eq!((merged.cables[0].description.as_str(), merged.cables[2].length), ("Ours", 12.0));
    // As the writer writes the group file.
    let mut both = ours.clone();
    both.cables[2].length = 12.0;
    assert!(m.content == split(&both).unwrap()[group]);
    // The same record changed on both sides is a conflict that keeps ours.
    theirs.cables[0].description = "Theirs".into();
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert_eq!(conflicts, ["data/cables/0.0-15.json: 0.1.description"]);
    assert_eq!(merged.cables[0].description, "Ours");
}

#[test]
fn two_branches_that_change_different_devices_of_one_group_file_merge_cleanly() {
    let base = crate::storage::with_keyed_maps(demo_project());
    let names = base.complete().names.clone();
    // Two devices whose rows share a group file.
    let tags: Vec<String> = base.devices.keys().filter(|t| names.get(*t).is_some()).cloned().collect();
    let group_of = |tag: &String| crate::storage::group_path("data/devices", *names.get(tag).unwrap());
    let (a, b) = tags.iter().flat_map(|a| tags.iter().map(move |b| (a, b))).find(|(a, b)| a != b && group_of(a) == group_of(b)).unwrap();
    let group = group_of(a);
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.devices.get_mut(a).unwrap().description = "Ours".into();
    theirs.devices.get_mut(b).unwrap().description = "Theirs".into();
    let (bf, of, tf) = (split(&base).unwrap(), split(&ours).unwrap(), split(&theirs).unwrap());
    assert!(bf[&group] != of[&group] && bf[&group] != tf[&group]);
    assert!(of.iter().chain(&tf).filter(|(name, content)| bf.get(*name) != Some(content)).all(|(name, _)| *name == group));
    let m = merge_file(&group, &bf[&group], &of[&group], &tf[&group]).unwrap();
    assert!(m.conflicts.is_empty(), "{:?}", m.conflicts);
    let mut both = ours.clone();
    both.devices.get_mut(b).unwrap().description = "Theirs".into();
    assert!(m.content == split(&both).unwrap()[&group]);
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert_eq!((merged.devices.get(a).unwrap().description.as_str(), merged.devices.get(b).unwrap().description.as_str()), ("Ours", "Theirs"));
    // The same device changed on both sides is a conflict that keeps ours.
    theirs.devices.get_mut(a).unwrap().description = "Theirs".into();
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert_eq!(conflicts, [format!("{group}: {}.description", crate::storage::id_key(*names.get(a).unwrap()))]);
    assert_eq!(merged.devices.get(a).unwrap().description, "Ours");
}

#[test]
fn records_added_to_one_group_file_on_two_branches_merge() {
    let base = with_three_cables();
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    // Each side adds a cable to the range of the base and one to a range new on both sides.
    for (side, counters) in [(&mut ours, [4, 20]), (&mut theirs, [5, 21])] {
        for counter in counters {
            side.cables.push(crate::model::Cable { id: crate::objectid::make(0, counter), tag: format!("-W{counter}"), ..Default::default() });
        }
    }
    let (project, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let tags: Vec<&str> = project.cables.iter().map(|c| c.tag.as_str()).collect();
    // Theirs behind the record they follow in their order, as for every list.
    assert_eq!(tags, ["-W1", "-W2", "-W3", "-W5", "-W21", "-W4", "-W20"]);
    // Two new cables with the same id are two objects: a conflict.
    let new = r#"{"0.20":{"id":20,"tag":"-W20"}}"#;
    let other = r#"{"0.20":{"id":20,"tag":"-W99"}}"#;
    assert_eq!(merged("data/cables/0.16-31.json", "", new, other).1, ["0.20"]);
    assert!(merged("data/cables/0.16-31.json", "", new, new).1.is_empty());
}

#[test]
fn a_cable_removed_on_a_branch_of_layout_4_is_a_conflict_with_an_upgraded_branch() {
    // The upgraded branch holds cable 20 in its group file; the branch of layout 4 removed its file.
    let (out, conflicts) = merged("data/cables/order.json", r#"["17","20"]"#, r#"["0.17","0.20"]"#, r#"["17"]"#);
    assert_eq!(conflicts, ["[0.20]"]);
    assert_eq!(out, canon(r#"["0.17"]"#));
    // A cable added on that branch is no conflict; neither is an order of one layout.
    assert!(merged("data/cables/order.json", r#"["17"]"#, r#"["0.17"]"#, r#"["17","21"]"#).1.is_empty());
    assert!(merged("data/cables/order.json", r#"["17","20"]"#, r#"["17","20","22"]"#, r#"["17"]"#).1.is_empty());
}

#[test]
fn removing_the_last_cable_of_a_range_and_adding_one_to_it_merge() {
    use crate::store::{MemoryStore, ProjectStore};
    let base = with_three_cables();
    // The files each side's store holds after its commit.
    let files = |side: &Project| {
        let mut store = MemoryStore::new(&base).unwrap();
        let set = store.changes(Some(&base), side, false).unwrap();
        store.commit(&set).unwrap();
        (1..=40).map(|n| format!("data/cables/0.{}-{}.json", n / 16 * 16, n / 16 * 16 + 15)).chain(split(side).unwrap().into_keys()).filter_map(|name| Some((name.clone(), store.read_file(&name).unwrap()?))).collect::<crate::storage::Files>()
    };
    // Ours removes the cables of the range; theirs adds one to it.
    let mut ours = base.clone();
    ours.cables.clear();
    ours.cables.push(crate::model::Cable { id: crate::objectid::make(0, 40), tag: "-W40".into(), ..Default::default() });
    let mut theirs = base.clone();
    theirs.cables.push(crate::model::Cable { id: crate::objectid::make(0, 9), tag: "-W9".into(), ..Default::default() });
    let (ours_files, theirs_files) = (files(&ours), files(&theirs));
    assert_eq!(ours_files.get("data/cables/0.0-15.json").map(Vec::as_slice), Some(&b"{}\n"[..]));
    let (out, conflicts) = merge_files(&split(&base).unwrap(), &ours_files, &theirs_files);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let tags: Vec<String> = join(&out).unwrap().0.cables.iter().map(|c| c.tag.clone()).collect();
    assert_eq!(tags, ["-W40", "-W9"]);
}

/// The files of a project as a project folder holds them: the parts in their library files.
fn folder_files(prj: &Project) -> crate::storage::Files {
    let mut files = split(prj).unwrap();
    crate::storage::library::extract(&mut files).unwrap();
    files
}

/// `files` of a project folder read back.
fn join_folder(files: &crate::storage::Files) -> Project {
    let library: crate::storage::Files = files.iter().filter(|(p, _)| crate::storage::library::standard_of(p).is_some()).map(|(p, c)| (p.clone(), c.clone())).collect();
    let mut rest: crate::storage::Files = files.iter().filter(|(p, _)| !library.contains_key(*p)).map(|(p, c)| (p.clone(), c.clone())).collect();
    crate::storage::library::restore(&mut rest, &library).unwrap();
    join(&rest).unwrap().0
}

#[test]
fn two_branches_that_change_different_parts_merge_cleanly() {
    let base = crate::storage::with_odd_parts(demo_project());
    let n = base.parts.len();
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.parts[n - 7].description = "Ours".into();
    theirs.parts[n - 6].price = 12.5;
    // Each adds a part, too.
    ours.parts.push(openecraft_parts::Part { number: "OURS.1".into(), ..Default::default() });
    theirs.parts.push(openecraft_parts::Part { number: "theirs.1".into(), ..Default::default() });
    let mut both = ours.clone();
    both.parts[n - 6].price = 12.5;
    // Theirs behind the part it follows in their order, as for every list.
    both.parts.insert(n, theirs.parts[n].clone());
    // The split files and the files of a project folder: each part a file of its own, the order merged by name.
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert!(merged.parts == both.parts);
    let (out, conflicts) = merge_files(&folder_files(&base), &folder_files(&ours), &folder_files(&theirs));
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert!(join_folder(&out).parts == both.parts);
    // One part changed on both sides is merged field by field as a part, in both forms.
    let mut field = base.clone();
    field.parts[n - 7].price = 3.0;
    let stem = crate::storage::part_file::stem(&base.parts[n - 7].number);
    for (path, sides) in [(format!("data/parts/{stem}.json"), [split(&base), split(&ours), split(&field)]), (format!("library/general/part/{stem}.json"), [Ok(folder_files(&base)), Ok(folder_files(&ours)), Ok(folder_files(&field))])] {
        let [b, o, t] = sides.map(Result::unwrap);
        let m = merge_file(&path, &b[&path], &o[&path], &t[&path]).unwrap();
        assert!(m.conflicts.is_empty(), "{path}: {:?}", m.conflicts);
        let mut expected = ours.clone();
        expected.parts[n - 7].price = 3.0;
        let written = if path.starts_with("data/") { split(&expected).unwrap() } else { folder_files(&expected) };
        assert!(m.content == written[&path], "{path}");
    }
    // A value both changed differently is a conflict that keeps ours.
    theirs.parts[n - 7].description = "Theirs".into();
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert_eq!(conflicts, [format!("data/parts/{stem}.json: description")]);
    assert_eq!(merged.parts[n - 7].description, "Ours");
}

#[test]
fn two_branches_that_change_different_items_of_the_further_library_kinds_merge_cleanly() {
    use crate::model::{forms::ReportForm, rules::RuleSet, ReportId};
    let (parts, cables) = (ReportId::new("parts_list"), ReportId::new("cable_overview"));
    let mut base = demo_project();
    base.electrical.rule_sets = ["A", "B"].map(|name| RuleSet { name: name.into(), ..Default::default() }).into();
    base.forms.reports.insert(parts, ReportForm { title: "Parts".into(), ..Default::default() });
    base.forms.reports.insert(cables, ReportForm { title: "Cables".into(), ..Default::default() });
    for (line, de) in [("Motor", "Motor"), ("Pump", "Pumpe")] {
        base.languages.dictionary.insert(line.into(), BTreeMap::from([("de".to_string(), de.to_string())]));
    }
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.electrical.rule_sets[0].description = "Ours".into();
    theirs.electrical.rule_sets[1].description = "Theirs".into();
    ours.forms.reports.get_mut(&parts).unwrap().rows = 10;
    theirs.forms.reports.get_mut(&cables).unwrap().rows = 20;
    // The dictionary is one file: different entries of it are merged entry by entry.
    ours.languages.dictionary.get_mut("Motor").unwrap().insert("fr".into(), "Moteur".into());
    theirs.languages.dictionary.get_mut("Pump").unwrap().insert("fr".into(), "Pompe".into());
    let mut both = ours.clone();
    both.electrical.rule_sets[1].description = "Theirs".into();
    both.forms.reports.get_mut(&cables).unwrap().rows = 20;
    both.languages.dictionary.get_mut("Pump").unwrap().insert("fr".into(), "Pompe".into());
    let (out, conflicts) = merge_files(&folder_files(&base), &folder_files(&ours), &folder_files(&theirs));
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let merged = join_folder(&out);
    assert!(merged.electrical == both.electrical);
    assert!(merged.forms.reports == both.forms.reports);
    assert_eq!(merged.languages.dictionary, both.languages.dictionary);
    // The same entry translated differently is a conflict that keeps ours.
    theirs.languages.dictionary.get_mut("Motor").unwrap().insert("fr".into(), "Moteur électrique".into());
    let (out, conflicts) = merge_files(&folder_files(&base), &folder_files(&ours), &folder_files(&theirs));
    assert_eq!(conflicts.len(), 1, "{conflicts:?}");
    assert!(conflicts[0].starts_with("library/general/dictionary/"), "{conflicts:?}");
    assert_eq!(join_folder(&out).languages.dictionary["Motor"]["fr"], "Moteur");
}

#[test]
fn a_part_removed_on_a_branch_of_layout_5_is_a_conflict_with_a_branch_of_part_files() {
    // The branch of part files holds the part `SIE.Y` in `SIE/Y.json`; the branch of layout 5 removed its file.
    let base = r#"["SIE.X~11111111","SIE.Y~22222222"]"#;
    for path in ["data/parts/order.json", "library/general/part.order.json"] {
        let (out, conflicts) = merged(path, base, r#"["SIE/X","SIE/Y"]"#, r#"["SIE.X~11111111"]"#);
        assert_eq!(conflicts, ["[SIE.Y~22222222]"], "{path}");
        assert_eq!(out, canon(r#"["SIE/X","SIE/Y"]"#));
        assert_eq!(merged(path, base, r#"["SIE.X~11111111"]"#, r#"["SIE/X","SIE/Y"]"#).1, ["[SIE.Y~22222222]"], "{path}");
    }
    // A part added on that branch is no conflict; neither is an order of one layout, nor a removal the other side made too.
    assert!(merged("data/parts/order.json", r#"["SIE.X~11111111"]"#, r#"["SIE/X"]"#, r#"["SIE.X~11111111","SIE.Z~33333333"]"#).1.is_empty());
    assert!(merged("data/parts/order.json", r#"["SIE/X","SIE/Y"]"#, r#"["SIE/X","SIE/Y","SIE/Z"]"#, r#"["SIE/X"]"#).1.is_empty());
    assert!(merged("data/parts/order.json", base, r#"["SIE.Y~22222222","SIE/X"]"#, r#"["SIE.X~11111111"]"#).1.is_empty());
    assert!(merged("data/symbols/order.json", base, r#"["SIE/X","SIE/Y"]"#, r#"["SIE.X~11111111"]"#).1.is_empty());
}

#[test]
fn a_branch_of_layout_9_that_added_items_merges_with_a_branch_of_their_library_files() {
    use crate::model::{forms::ReportForm, rules::RuleSet, ReportId};
    // The records exist in the base, without items of the further kinds.
    let mut base = demo_project();
    base.electrical.diversity = 0.8;
    base.languages.targets = vec!["de".into()];
    base.forms.default_title_block = "TB".into();
    // Ours is of this version: its items are library files.
    let mut ours = base.clone();
    ours.forms.reports.insert(ReportId::new("parts_list"), ReportForm { title: "Parts".into(), ..Default::default() });
    ours.electrical.rule_sets.push(RuleSet { name: "Ours".into(), ..Default::default() });
    ours.languages.dictionary.insert("Motor".into(), BTreeMap::from([("de".to_string(), "Motor".to_string())]));
    // Theirs is still of layout 9: its items are in the records.
    let mut theirs = base.clone();
    theirs.forms.reports.insert(ReportId::new("cable_overview"), ReportForm { title: "Cables".into(), ..Default::default() });
    theirs.electrical.rule_sets.push(RuleSet { name: "Theirs".into(), ..Default::default() });
    theirs.languages.dictionary.insert("Pump".into(), BTreeMap::from([("de".to_string(), "Pumpe".to_string())]));
    let old = crate::storage::library::layout_9_files;
    for (o, t) in [(folder_files(&ours), old(&theirs)), (old(&theirs), folder_files(&ours))] {
        let (out, conflicts) = merge_files(&old(&base), &o, &t);
        assert!(conflicts.is_empty(), "{conflicts:?}");
        // Read: the items of both, those of the records after those of the files.
        let merged = join_folder(&out);
        let forms: BTreeSet<&str> = merged.forms.reports.keys().map(|r| r.as_str()).collect();
        assert_eq!(forms, BTreeSet::from(["cable_overview", "parts_list"]));
        let sets: Vec<&str> = merged.electrical.rule_sets.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(sets, ["Ours", "Theirs"]);
        assert_eq!(merged.languages.dictionary.keys().collect::<Vec<_>>(), ["Motor", "Pump"]);
    }
    // An item of the base that one side moved and the other changed in its record: a conflict, not a loss.
    let mut base = base.clone();
    base.forms.reports.insert(ReportId::new("parts_list"), ReportForm { title: "Parts".into(), ..Default::default() });
    let mut changed = base.clone();
    changed.forms.reports.get_mut(&ReportId::new("parts_list")).unwrap().rows = 20;
    let (_, conflicts) = merge_files(&old(&base), &folder_files(&base), &old(&changed));
    assert_eq!(conflicts, ["data/forms.json: reports"]);
}

#[test]
fn a_dictionary_both_branches_add_merges_without_a_conflict() {
    let base = demo_project();
    assert!(base.languages.dictionary.is_empty());
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.languages.dictionary.insert("Motor".into(), BTreeMap::from([("de".to_string(), "Motor".to_string())]));
    theirs.languages.dictionary.insert("Pump".into(), BTreeMap::from([("de".to_string(), "Pumpe".to_string())]));
    for side in [&mut ours, &mut theirs] {
        side.sync_library_ids(&base);
    }
    let (out, conflicts) = merge_files(&folder_files(&base), &folder_files(&ours), &folder_files(&theirs));
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert_eq!(join_folder(&out).languages.dictionary.keys().collect::<Vec<_>>(), ["Motor", "Pump"]);
}

/// A labeling scheme named `name`.
fn labeling_scheme(name: &str) -> crate::model::marking::Scheme {
    crate::model::marking::Scheme { name: name.into(), ..Default::default() }
}

#[test]
fn two_branches_that_change_different_labeling_schemes_merge_cleanly() {
    let mut base = demo_project();
    base.marking.schemes = vec![labeling_scheme("A"), labeling_scheme("B")];
    base.sync_library_ids(&demo_project());
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.marking.schemes[0].separator = ",".into();
    theirs.marking.schemes[1].header = false;
    // A scheme each side adds is a file of its own.
    ours.marking.schemes.push(labeling_scheme("Ours"));
    ours.sync_library_ids(&base);
    let (out, conflicts) = merge_files(&folder_files(&base), &folder_files(&ours), &folder_files(&theirs));
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let merged = join_folder(&out);
    let mut both = ours.clone();
    both.marking.schemes[1].header = false;
    assert_eq!(merged.marking, both.marking);
    assert_eq!(merged.library_ids["labeling_scheme"], both.library_ids["labeling_scheme"]);
    // The same scheme changed on both sides is a conflict of its file.
    theirs.marking.schemes[0].separator = "|".into();
    let (_, conflicts) = merge_files(&folder_files(&base), &folder_files(&ours), &folder_files(&theirs));
    assert_eq!(conflicts.len(), 1, "{conflicts:?}");
    assert!(conflicts[0].starts_with("library/general/labeling_scheme/"), "{conflicts:?}");
}

#[test]
fn a_branch_of_layout_10_that_added_labeling_schemes_merges_with_a_branch_of_their_library_files() {
    let old = crate::storage::library::layout_10_files;
    let mut base = demo_project();
    base.marking.device_material = "OWN.MARK".into();
    // Ours is of this version: its schemes are library files; theirs keeps them in the marking settings.
    let mut ours = base.clone();
    ours.marking.schemes.push(labeling_scheme("Ours"));
    let mut theirs = base.clone();
    theirs.marking.schemes.push(labeling_scheme("Theirs"));
    for (o, t) in [(folder_files(&ours), old(&theirs)), (old(&theirs), folder_files(&ours))] {
        let (out, conflicts) = merge_files(&old(&base), &o, &t);
        assert!(conflicts.is_empty(), "{conflicts:?}");
        // Read: the schemes of both, those of the marking settings after those of the files.
        let merged = join_folder(&out);
        let names: Vec<&str> = merged.marking.schemes.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Ours", "Theirs"]);
        assert_eq!(merged.marking.device_material, "OWN.MARK");
    }
    // A scheme of the base that one side moved and the other changed in the marking settings: a conflict, not a loss.
    let mut base = base.clone();
    base.marking.schemes.push(labeling_scheme("Shared"));
    let mut changed = base.clone();
    changed.marking.schemes[0].bom = false;
    let (_, conflicts) = merge_files(&old(&base), &folder_files(&base), &old(&changed));
    assert_eq!(conflicts.len(), 1, "{conflicts:?}");
    assert!(conflicts[0].ends_with("marking.schemes"), "{conflicts:?}");
}

#[test]
fn the_last_labeling_scheme_removed_on_a_branch_of_layout_10_is_a_conflict_with_an_upgraded_branch() {
    let old = crate::storage::library::layout_10_files;
    let mut base = demo_project();
    base.marking.device_material = "OWN.MARK".into();
    base.marking.schemes.push(labeling_scheme("Shared"));
    // Theirs is still of layout 10 and removed the only scheme; ours was saved by this version.
    let mut emptied = base.clone();
    emptied.marking.schemes.clear();
    let index = crate::storage::INDEX;
    for (o, t) in [(folder_files(&base), old(&emptied)), (old(&emptied), folder_files(&base))] {
        let (_, conflicts) = merge_files(&old(&base), &o, &t);
        assert_eq!(conflicts, [format!("{index}: project.marking.schemes[Shared]")]);
    }
    // Two upgraded branches, or a branch of layout 10 that kept the scheme, merge cleanly.
    let mut kept = base.clone();
    kept.pages[0].description = "Theirs".into();
    for theirs in [folder_files(&kept), old(&kept)] {
        let (_, conflicts) = merge_files(&old(&base), &folder_files(&base), &theirs);
        assert!(conflicts.is_empty(), "{conflicts:?}");
    }
}

#[test]
fn a_labeling_scheme_added_under_one_name_on_branches_of_layout_10_and_11_does_not_open_without_a_word() {
    let old = crate::storage::library::layout_10_files;
    let base = demo_project();
    let mut ours = base.clone();
    ours.marking.schemes.push(crate::model::marking::Scheme { name: "Printer".into(), separator: ",".into(), ..Default::default() });
    let mut theirs = base.clone();
    theirs.marking.schemes.push(crate::model::marking::Scheme { name: "Printer".into(), separator: "|".into(), ..Default::default() });
    // The files merge (the library file is new on one side), and reading names both places.
    let (out, conflicts) = merge_files(&old(&base), &folder_files(&ours), &old(&theirs));
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let library: crate::storage::Files = out.iter().filter(|(p, _)| crate::storage::library::standard_of(p).is_some()).map(|(p, c)| (p.clone(), c.clone())).collect();
    let mut rest: crate::storage::Files = out.iter().filter(|(p, _)| !library.contains_key(*p)).map(|(p, c)| (p.clone(), c.clone())).collect();
    let err = crate::storage::library::restore(&mut rest, &library).unwrap_err();
    assert!(err.contains("project.json: project.marking.schemes[Printer] differs from library/general/labeling_scheme/"), "{err}");
}

#[test]
fn two_branches_that_each_add_a_labeling_scheme_merge_the_order_of_the_kind() {
    let mut base = demo_project();
    base.marking.schemes = vec![labeling_scheme("A")];
    base.sync_library_ids(&demo_project());
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.marking.schemes.push(labeling_scheme("Ours"));
    theirs.marking.schemes.push(labeling_scheme("Theirs"));
    ours.sync_library_ids(&base);
    theirs.sync_library_ids(&base);
    let order = "library/general/labeling_scheme.order.json";
    let (b, o, t) = (folder_files(&base), folder_files(&ours), folder_files(&theirs));
    // Both sides changed the order file: the driver merges it as an order.
    let merged = merge_file(order, &b[order], &o[order], &t[order]).unwrap();
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    let mut stems: Vec<String> = serde_json::from_slice(&merged.content).unwrap();
    assert_eq!(stems[0], crate::storage::file_stem("A"));
    stems.sort();
    let mut all = ["A", "Ours", "Theirs"].map(crate::storage::file_stem);
    all.sort();
    assert_eq!(stems, all);
    let (out, conflicts) = merge_files(&b, &o, &t);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let mut names: Vec<String> = join_folder(&out).marking.schemes.into_iter().map(|s| s.name).collect();
    names.sort();
    assert_eq!(names, ["A", "Ours", "Theirs"]);
}

#[test]
fn labeling_schemes_both_branches_removed_are_no_conflict() {
    let old = crate::storage::library::layout_10_files;
    let mut base = demo_project();
    base.marking.device_material = "OWN.MARK".into();
    base.marking.schemes = vec![labeling_scheme("A"), labeling_scheme("B")];
    let mut emptied = base.clone();
    emptied.marking.schemes.clear();
    // Upgraded or not, a branch that removed the schemes as well brings no file back.
    for (o, t) in [(folder_files(&emptied), old(&emptied)), (old(&emptied), folder_files(&emptied)), (folder_files(&emptied), folder_files(&emptied))] {
        let (out, conflicts) = merge_files(&old(&base), &o, &t);
        assert!(conflicts.is_empty(), "{conflicts:?}");
        assert!(join_folder(&out).marking.schemes.is_empty());
    }
    // Two upgraded branches where one removed the schemes and the other moved them: a conflict.
    let index = crate::storage::INDEX;
    let (_, conflicts) = merge_files(&old(&base), &folder_files(&emptied), &folder_files(&base));
    assert_eq!(conflicts, [format!("{index}: project.marking.schemes[A]"), format!("{index}: project.marking.schemes[B]")]);
}

#[test]
fn a_labeling_scheme_the_upgraded_branch_removed_as_well_is_no_conflict() {
    let old = crate::storage::library::layout_10_files;
    let mut base = demo_project();
    base.marking.device_material = "OWN.MARK".into();
    base.marking.schemes = vec![labeling_scheme("A"), labeling_scheme("B")];
    let mut emptied = base.clone();
    emptied.marking.schemes.clear();
    // Ours, upgraded, removed A and moved B into a file; theirs, of layout 10, removed both.
    let mut ours = base.clone();
    ours.marking.schemes.remove(0);
    let index = crate::storage::INDEX;
    for (o, t) in [(folder_files(&ours), old(&emptied)), (old(&emptied), folder_files(&ours))] {
        let (_, conflicts) = merge_files(&old(&base), &o, &t);
        assert_eq!(conflicts, [format!("{index}: project.marking.schemes[B]")]);
    }
}

#[test]
fn labeling_schemes_an_upgraded_branch_keeps_in_its_record_under_a_repeated_name_are_no_conflict() {
    let old = crate::storage::library::layout_10_files;
    let mut base = demo_project();
    base.marking.schemes = vec![labeling_scheme("A"), labeling_scheme("A")];
    let mut emptied = base.clone();
    emptied.marking.schemes.clear();
    // The upgraded branch keeps them in the marking settings and moves no file: git takes the removal.
    let upgraded = folder_files(&base);
    assert!(!upgraded.keys().any(|p| p.starts_with("library/general/labeling_scheme/")));
    for (o, t) in [(upgraded.clone(), old(&emptied)), (old(&emptied), upgraded.clone())] {
        let (out, conflicts) = merge_files(&old(&base), &o, &t);
        assert!(conflicts.is_empty(), "{conflicts:?}");
        assert!(join_folder(&out).marking.schemes.is_empty());
    }
}

/// Every project is written in [`crate::model::FORMAT`]: a merge of the files keeps it, also where the
/// standards of the sides are a conflict.
#[test]
fn a_merged_index_keeps_the_format() {
    use crate::model::FORMAT;
    let frame = |name: &str| crate::model::frame::PlotFrame { name: name.into(), ..Default::default() };
    let plain = demo_project();
    let mut base = plain.clone();
    base.standards.libraries.entry("iec".into()).or_default().plot_frame.push(frame("A"));
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.standards.libraries.entry("nfpa".into()).or_default().plot_frame.push(frame("B"));
    theirs.standards.libraries.clear();
    let (files, conflicts) = merge_files(&split(&base).unwrap(), &split(&ours).unwrap(), &split(&theirs).unwrap());
    assert_eq!(conflicts, ["project.oecp: project.standards"]);
    let merged = join(&files).unwrap().0;
    assert!(merged.standards.libraries.contains_key("nfpa"));
    assert_eq!(crate::storage::index_format(&files[INDEX]), Some(FORMAT));
    let mut renamed = plain.clone();
    renamed.info.name = "Renamed".into();
    let (files, _) = merge_files(&split(&plain).unwrap(), &split(&renamed).unwrap(), &split(&plain).unwrap());
    assert_eq!(crate::storage::index_format(&files[INDEX]), Some(FORMAT));
}

#[test]
fn the_client_file_of_two_copies_with_one_number_is_a_clash() {
    let file = |computer: &str| format!("{{\n  \"number\": 12,\n  \"name\": \"working copy\",\n  \"computer\": \"{computer}\"\n}}\n").into_bytes();
    assert_eq!(client_clash("data/clients/12.json", &file("aa"), &file("bb")), Some((12, "aa".into(), "bb".into())));
    assert_eq!(client_clash("P/data/clients/12.json", &file("aa"), &file("aa")), None, "the same copy");
    assert_eq!(client_clash("data/12.json", &file("aa"), &file("bb")), None, "no client file");
    assert_eq!(client_clash("data/clients/12.json", &file(""), &file("bb")), None, "no computer of ours");
}

#[test]
fn pages_added_on_two_branches_merge_in_the_page_order_of_a_project_folder() {
    let base = demo_project();
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    let id = ours.new_id();
    ours.pages.push(Page::new(id, "90", "Ours", crate::model::PageKind::Schematic));
    theirs.next_id += 100;
    let id = theirs.new_id();
    theirs.pages.push(Page::new(id, "91", "Theirs", crate::model::PageKind::Schematic));
    // `project.json` names the pages as the index of a split project does.
    let index = |prj: &Project| split(prj).unwrap().into_iter().find(|(path, _)| path.ends_with(&format!(".{}", crate::storage::INDEX_EXT))).unwrap().1;
    let merged = merge_file("project.json", &index(&base), &index(&ours), &index(&theirs)).unwrap();
    assert!(merged.conflicts.is_empty(), "{:?}", merged.conflicts);
    let text = String::from_utf8(merged.content).unwrap();
    assert!(text.contains(&format!("\"{}\"", ours.pages.last().unwrap().id)) && text.contains(&format!("\"{}\"", theirs.pages.last().unwrap().id)), "{text}");
}

fn report_definition(name: &str) -> crate::model::forms::ReportDef {
    let column = crate::model::forms::ReportColumn { header: "Page".into(), format: "page.name".into(), ..Default::default() };
    crate::model::forms::ReportDef { name: name.into(), columns: vec![column], ..Default::default() }
}

#[test]
fn two_branches_that_change_different_report_definitions_merge_cleanly() {
    let mut base = demo_project();
    base.forms.report_defs = vec![report_definition("a"), report_definition("b")];
    base.sync_library_ids(&demo_project());
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.forms.report_defs[0].title = "Ours".into();
    theirs.forms.report_defs[1].total = true;
    // A definition each side adds is a file of its own.
    ours.forms.report_defs.push(report_definition("ours"));
    ours.sync_library_ids(&base);
    theirs.forms.report_defs.push(report_definition("theirs"));
    theirs.sync_library_ids(&base);
    let (out, conflicts) = merge_files(&folder_files(&base), &folder_files(&ours), &folder_files(&theirs));
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let merged = join_folder(&out);
    let mut names: Vec<&str> = merged.forms.report_defs.iter().map(|d| d.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["a", "b", "ours", "theirs"]);
    assert_eq!(merged.forms.report_defs.iter().find(|d| d.name == "a").unwrap().title, "Ours");
    assert!(merged.forms.report_defs.iter().find(|d| d.name == "b").unwrap().total);
    // The same definition changed on both sides is a conflict of its file.
    theirs.forms.report_defs[0].title = "Theirs".into();
    let (_, conflicts) = merge_files(&folder_files(&base), &folder_files(&ours), &folder_files(&theirs));
    assert_eq!(conflicts.len(), 1, "{conflicts:?}");
    assert!(conflicts[0].starts_with("library/general/report_definition/"), "{conflicts:?}");
}

fn view_definition(name: &str) -> crate::model::forms::ViewDef {
    crate::model::forms::ViewDef { name: name.into(), root: crate::model::forms::ReportRoot::Device, ..Default::default() }
}

#[test]
fn two_branches_that_change_different_view_definitions_merge_cleanly() {
    let mut base = demo_project();
    base.forms.view_defs = vec![view_definition("a"), view_definition("b")];
    base.sync_library_ids(&demo_project());
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.forms.view_defs[0].title = "Ours".into();
    theirs.forms.view_defs[1].filter = "device.parts".into();
    // A definition each side adds is a file of its own.
    ours.forms.view_defs.push(view_definition("ours"));
    ours.sync_library_ids(&base);
    theirs.forms.view_defs.push(view_definition("theirs"));
    theirs.sync_library_ids(&base);
    let (out, conflicts) = merge_files(&folder_files(&base), &folder_files(&ours), &folder_files(&theirs));
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let merged = join_folder(&out).forms.view_defs;
    let mut names: Vec<&str> = merged.iter().map(|d| d.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["a", "b", "ours", "theirs"]);
    assert_eq!(merged.iter().find(|d| d.name == "a").unwrap().title, "Ours");
    assert_eq!(merged.iter().find(|d| d.name == "b").unwrap().filter, "device.parts");
    // The same definition changed on both sides is a conflict of its file.
    theirs.forms.view_defs[0].title = "Theirs".into();
    let (_, conflicts) = merge_files(&folder_files(&base), &folder_files(&ours), &folder_files(&theirs));
    assert_eq!(conflicts.len(), 1, "{conflicts:?}");
    assert!(conflicts[0].starts_with("library/general/view_definition/"), "{conflicts:?}");
}

#[test]
fn two_branches_that_change_different_import_schemes_merge_cleanly() {
    use crate::model::integration::{ExportProfile, ImportScheme, Missing};
    let scheme = |name: &str| ImportScheme { name: name.into(), ..ImportScheme::default() };
    let mut base = demo_project();
    base.integration.import_schemes = vec![scheme("a"), scheme("b")];
    base.sync_library_ids(&demo_project());
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.integration.import_schemes[0].missing = Missing::Mark;
    theirs.integration.import_schemes[1].system = "erp".into();
    // A scheme or a profile each side adds is a file of its own.
    ours.integration.import_schemes.push(scheme("ours"));
    ours.sync_library_ids(&base);
    theirs.integration.export_profiles.push(ExportProfile { name: "theirs".into(), exporter: "device_list".into(), ..ExportProfile::default() });
    theirs.sync_library_ids(&base);
    let (out, conflicts) = merge_files(&folder_files(&base), &folder_files(&ours), &folder_files(&theirs));
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let merged = join_folder(&out);
    let mut names: Vec<&str> = merged.integration.import_schemes.iter().map(|s| s.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["a", "b", "ours"]);
    let of = |name: &str| merged.integration.import_schemes.iter().find(|s| s.name == name).unwrap();
    assert_eq!((of("a").missing, of("b").system.as_str()), (Missing::Mark, "erp"));
    assert_eq!(merged.integration.export_profiles.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["theirs"]);
    // The same scheme changed on both sides is a conflict of its file.
    theirs.integration.import_schemes[0].missing = Missing::Delete;
    let (_, conflicts) = merge_files(&folder_files(&base), &folder_files(&ours), &folder_files(&theirs));
    assert_eq!(conflicts.len(), 1, "{conflicts:?}");
    assert!(conflicts[0].starts_with("library/general/import_scheme/"), "{conflicts:?}");
}

fn revision_style(name: &str) -> crate::model::revision_style::RevisionStyle {
    crate::model::revision_style::RevisionStyle { name: name.into(), ..crate::model::revision_style::RevisionStyle::builtin() }
}

#[test]
fn two_branches_that_change_different_revision_styles_merge_cleanly() {
    use crate::model::revision_style::{Deleted, PageMarker};
    let mut base = demo_project();
    base.revision_marking.styles = vec![revision_style("a"), revision_style("b")];
    base.sync_library_ids(&demo_project());
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.revision_marking.styles[0].deleted = Deleted::Outline;
    theirs.revision_marking.styles[1].page_marker = PageMarker::Margin;
    // A style each side adds is a file of its own; one side chooses a style by its ID.
    ours.revision_marking.styles.push(revision_style("ours"));
    ours.sync_library_ids(&base);
    theirs.revision_marking.styles.push(revision_style("theirs"));
    theirs.sync_library_ids(&base);
    let b = theirs.library_id("revision_style", "b");
    theirs.choose_revision_style(&b).unwrap();
    let (out, conflicts) = merge_files(&folder_files(&base), &folder_files(&ours), &folder_files(&theirs));
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let merged = join_folder(&out);
    let mut names: Vec<&str> = merged.revision_marking.styles.iter().map(|s| s.name.as_str()).collect();
    names.sort();
    assert_eq!(names, ["a", "b", "ours", "theirs"]);
    assert_eq!(merged.revision_marking.styles.iter().find(|s| s.name == "a").unwrap().deleted, Deleted::Outline);
    assert_eq!(merged.revision_style().name, "b");
    assert_eq!(merged.revision_style().page_marker, PageMarker::Margin);
    // The same style changed on both sides is a conflict of its file.
    theirs.revision_marking.styles[0].deleted = Deleted::StruckThrough;
    let (_, conflicts) = merge_files(&folder_files(&base), &folder_files(&ours), &folder_files(&theirs));
    assert_eq!(conflicts.len(), 1, "{conflicts:?}");
    assert!(conflicts[0].starts_with("library/general/revision_style/"), "{conflicts:?}");
}

#[test]
fn a_branch_of_layout_12_that_added_a_report_definition_merges_with_a_branch_of_their_library_files() {
    let old = crate::storage::library::layout_12_files;
    let base = demo_project();
    let mut ours = base.clone();
    ours.forms.report_defs.push(report_definition("ours"));
    let mut theirs = base.clone();
    theirs.forms.report_defs.push(report_definition("theirs"));
    for (o, t) in [(folder_files(&ours), old(&theirs)), (old(&theirs), folder_files(&ours))] {
        let (out, conflicts) = merge_files(&old(&base), &o, &t);
        assert!(conflicts.is_empty(), "{conflicts:?}");
        // Read: the definitions of both, those of the forms after those of the files.
        let names: Vec<String> = join_folder(&out).forms.report_defs.into_iter().map(|d| d.name).collect();
        assert_eq!(names, ["ours", "theirs"]);
    }
}

/// A branch from before format 2026.12.21 writes the ids of properties as numbers; merged with
/// one that writes them `"client.counter"`, a definition and its rows are the same record on both.
#[test]
fn property_ids_merge_across_the_formats_that_write_them() {
    let old = |name: &str, extra: &str| format!(r#"{{ "properties": [ {{ "id": 196608, "key": "user.a", "name": "{name}" }}{extra} ] }}"#);
    let base = old("A", "");
    let ours = r#"{ "properties": [ { "id": "2.65536", "key": "user.a", "name": "A new" } ] }"#;
    let theirs = old("A", r#", { "id": 196609, "key": "user.b", "name": "B", "format": { "text": "{user.a}", "bindings": [ { "start": 1, "end": 7, "id": 196608 } ] } }"#);
    let (text, conflicts) = merged("data/property_db.json", &base, ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let lib: crate::properties::Library = serde_json::from_str(&text).unwrap();
    let ids: Vec<String> = lib.properties.iter().map(|d| format!("{} {} {}", d.id, d.key, d.name)).collect();
    assert_eq!(ids, ["2.65536 user.a A new", "2.65537 user.b B"]);
    assert_eq!(lib.properties[1].format.bindings[0].id.to_string(), "2.65536");
    assert!(!text.contains("196608"), "{text}");
    // Rows by object, property and index, whichever form a side wrote.
    let rows = |prop: &str, value: &str| format!(r#"{{ "format": 20261221, "property_rows": [ {{ "object": 5, "prop": {prop}, "value": {{ "text": "{value}" }} }} ] }}"#);
    let (_, conflicts) = merged("data/rows.json", &rows("196608", "x"), &rows(r#""2.65536""#, "x"), &rows("196608", "y"));
    assert!(conflicts.is_empty(), "{conflicts:?}");
}

#[test]
fn values_of_one_object_merge_by_property() {
    use crate::model::prop_value::PropValue;
    use crate::model::properties::PropId;
    let mut base = demo_project();
    let (a, b) = (base.pages[0].id, base.pages[1].id);
    base.property_rows.set(a, PropId(12), 0, Some(PropValue::Text("base".into())));
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.property_rows.set(a, PropId(5), 0, Some(PropValue::Bool(true)));
    theirs.property_rows.set(a, PropId(12), 0, Some(PropValue::Text("theirs".into())));
    theirs.property_rows.set(b, PropId(12), 0, Some(PropValue::Text("b".into())));
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert_eq!(merged.property_rows.get(a, PropId(12), 0), Some(&PropValue::Text("theirs".into())));
    assert_eq!(merged.property_rows.get(a, PropId(5), 0), Some(&PropValue::Bool(true)));
    assert_eq!(merged.property_rows.get(b, PropId(12), 0), Some(&PropValue::Text("b".into())));
    // The same value changed on both sides is a conflict that keeps ours.
    ours.property_rows.set(a, PropId(12), 0, Some(PropValue::Text("ours".into())));
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert_eq!(conflicts.len(), 1, "{conflicts:?}");
    assert_eq!(merged.property_rows.get(a, PropId(12), 0), Some(&PropValue::Text("ours".into())));
}

#[test]
fn values_given_to_one_object_on_both_sides_merge_by_property() {
    // The object had no values in the base: both sides add its record.
    let ours = r#"{"0.17": {"id": 17, "values": {"0.5": {"bool": true}}}}"#;
    let theirs = r#"{"0.17": {"id": 17, "values": {"0.12": {"text": "x"}}}}"#;
    for base in ["", "{}"] {
        let (out, conflicts) = merged("data/property_rows/0.0-255.json", base, ours, theirs);
        assert!(conflicts.is_empty(), "{conflicts:?}");
        assert!(out.contains("\"0.5\"") && out.contains("\"0.12\""), "{out}");
    }
    // The same value given on both sides is a conflict.
    let theirs = r#"{"0.17": {"id": 17, "values": {"0.5": {"bool": false}}}}"#;
    assert_eq!(merged("data/property_rows/0.0-255.json", "", ours, theirs).1.len(), 1);
}

/// Two branches that record different keys of one system merge without a conflict in the file of
/// the system (layout 8); the same key given to two objects is a conflict that keeps ours.
#[test]
fn foreign_keys_of_one_system_merge_key_by_key() {
    let mut base = demo_project();
    let (a, b) = (base.pages[0].id, base.pages[1].id);
    base.foreign_keys.put("eplan", "P0", Some(a));
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.foreign_keys.put("eplan", "P1", Some(a));
    theirs.foreign_keys.put("eplan", "P2", Some(b));
    theirs.foreign_keys.put("erp", "4711", Some(b));
    let (out, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert_eq!((out.foreign_keys.object("eplan", "P0"), out.foreign_keys.object("eplan", "P1"), out.foreign_keys.object("eplan", "P2")), (Some(a), Some(a), Some(b)));
    assert_eq!(out.foreign_keys.foreign("erp", b), Some("4711"));
    theirs.foreign_keys.put("eplan", "P1", Some(b));
    let (out, conflicts) = merge_projects(&base, &ours, &theirs);
    assert_eq!(conflicts.len(), 1, "{conflicts:?}");
    assert_eq!(out.foreign_keys.object("eplan", "P1"), Some(a));
}

#[test]
fn constraints_of_both_sides_are_kept() {
    use crate::model::panel::{Constraint, ConstraintRef};
    let mut base = demo_project();
    let items: Vec<u64> = base.layout.enclosures[0].items.iter().take(2).map(|i| i.id).collect();
    let add = |prj: &mut Project, client: u16, value: f32| {
        let refs = items.iter().map(|item| ConstraintRef { item: *item, point: "origin".into() }).collect();
        prj.layout.enclosures[0].constraints.push(Constraint { id: crate::objectid::make(client, 9000), refs, value, ..Default::default() });
    };
    add(&mut base, 0, 1.0);
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    add(&mut ours, 1, 2.0);
    add(&mut theirs, 2, 3.0);
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let mut values: Vec<f32> = merged.layout.enclosures[0].constraints.iter().map(|c| c.value).collect();
    values.sort_by(f32::total_cmp);
    assert_eq!(values, [1.0, 2.0, 3.0]);
}

#[test]
fn dimensions_of_both_sides_are_kept_and_the_units_of_one() {
    use crate::model::panel::{LayoutDimension, LayoutUnits};
    let base = demo_project();
    let add = |prj: &mut Project, client: u16, offset: f32| prj.layout.enclosures[0].face_dimensions.push(LayoutDimension { id: crate::objectid::make(client, 9000), offset, ..Default::default() });
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    add(&mut ours, 1, 20.0);
    add(&mut theirs, 2, 30.0);
    theirs.layout.units = LayoutUnits::Inches;
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let mut offsets: Vec<f32> = merged.layout.enclosures[0].face_dimensions.iter().map(|d| d.offset).collect();
    offsets.sort_by(f32::total_cmp);
    assert_eq!((offsets, merged.layout.units), (vec![20.0, 30.0], LayoutUnits::Inches));
}

/// A symbol of the device `tag` on page `page` of `prj`; its id.
fn place(prj: &mut Project, page: usize, tag: &str) -> u64 {
    let id = prj.new_id();
    let symbol = crate::model::SymbolInst { id, tag: tag.into(), device: Default::default(), ..prj.pages[1].symbols[0].clone() };
    prj.pages[page].symbols.push(symbol);
    prj.sync_device_ids();
    id
}

fn tag_of(prj: &Project, symbol: u64) -> &str {
    &prj.pages.iter().flat_map(|pg| &pg.symbols).find(|s| s.id == symbol).unwrap().tag
}

#[test]
fn a_tag_given_on_two_branches_is_one_device_and_every_symbol_shows_it() {
    let base = demo_project();
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    theirs.id_floor.0 = ours.peek_id().1 + 1000;
    let (a, b) = (place(&mut ours, 0, "-K990"), place(&mut theirs, 1, "-K990"));
    assert_ne!(ours.names["-K990"], theirs.names["-K990"]);
    let (files, conflicts) = merge_files(&split(&base).unwrap(), &split(&ours).unwrap(), &split(&theirs).unwrap());
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let merged = join(&files).unwrap().0;
    assert_eq!((tag_of(&merged, a), tag_of(&merged, b)), ("-K990", "-K990"));
    assert_eq!(merged.names["-K990"], ours.names["-K990"].min(theirs.names["-K990"]));
    // The page that names the other id is written again before its row goes.
    assert!(crate::storage::pages_stale(Some(&files[INDEX]), files.get("data/structures.json").map(Vec::as_slice), &merged));
}

#[test]
fn a_device_removed_on_one_branch_and_placed_again_on_the_other_keeps_its_tag() {
    let mut base = demo_project();
    let first = place(&mut base, 0, "-K990");
    for swapped in [false, true] {
        let (mut removes, mut places) = (base.clone(), base.clone());
        removes.pages[0].symbols.retain(|s| s.id != first);
        removes.sync_device_ids();
        assert!(!removes.names.contains_key("-K990"));
        let added = place(&mut places, 1, "-K990");
        let (merged, conflicts) = if swapped { merge_projects(&base, &places, &removes) } else { merge_projects(&base, &removes, &places) };
        assert!(conflicts.is_empty(), "{conflicts:?}");
        assert_eq!((tag_of(&merged, added), merged.names.get("-K990")), ("-K990", base.names.get("-K990")));
    }
}

#[test]
fn texts_that_are_not_translated_survive_the_folder_and_two_branches_that_add_some_merge() {
    let mut base = demo_project();
    base.languages.targets = vec!["de".into()];
    base.languages.add_keep("Siemens");
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.languages.add_keep("OEC-%0");
    ours.languages.remove_keep("Siemens");
    theirs.languages.add_keep("Phoenix");
    assert_eq!(join_folder(&folder_files(&ours)).languages, ours.languages);
    let (out, conflicts) = merge_files(&folder_files(&base), &folder_files(&ours), &folder_files(&theirs));
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert_eq!(join_folder(&out).languages.keep.keys().collect::<Vec<_>>(), ["OEC-%0", "Phoenix"]);
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert_eq!(merged.languages.keep.keys().collect::<Vec<_>>(), ["OEC-%0", "Phoenix"]);
}

/// A project with the configuration `name` of a station, made as `client`.
fn with_configuration(prj: &Project, client: u16, name: &str) -> Project {
    let lib = serde_json::from_str(r#"{"macros": [{"name": "Station", "parameters": [{"name": "pumps", "kind": "number", "default": "2"}], "components": [{"key": "pump", "macro": "Pump", "count": "pumps"}]},
        {"name": "Pump", "kind": "Page", "clip": {"texts": [{"id": 1, "text": "P", "size": 2.5}]}}]}"#).unwrap();
    let mut prj = prj.clone();
    prj.client = client;
    crate::macro_class::instances::create(&mut prj, &lib, name, "Station").unwrap();
    prj
}

#[test]
fn configurations_added_on_both_sides_are_both_there_and_resolve() {
    // Also where the base has a configuration already, and options.
    let mut later = with_configuration(&demo_project(), 0, "First");
    later.sync_library_ids(&Project::default());
    let mut without = later.clone();
    without.configuration = Default::default();
    later.configuration.options.push(crate::config::ConfigOption { name: "LINE".into(), ..Default::default() });
    for base in [without, later] {
        let (ours, theirs) = (with_configuration(&base, 5, "Ours"), with_configuration(&base, 6, "Theirs"));
        let files = |prj: &Project| {
            let mut files = split(prj).unwrap();
            crate::storage::library::extract(&mut files).unwrap();
            files
        };
        assert_eq!(files(&base).contains_key("data/configuration.json"), !base.configuration.is_empty());
        let (mut out, conflicts) = merge_files(&files(&base), &files(&ours), &files(&theirs));
        // The counters of the two clients aside.
        let conflicts: Vec<_> = conflicts.iter().filter(|c| !c.ends_with(": client") && !c.contains("next_id")).collect();
        assert!(conflicts.is_empty(), "{conflicts:?}");
        let library = out.iter().filter(|(p, _)| crate::storage::library::is_file(p)).map(|(p, c)| (p.clone(), c.clone())).collect();
        out.retain(|p, _| !crate::storage::library::is_file(p));
        crate::storage::library::restore(&mut out, &library).unwrap();
        let merged = join(&out).unwrap().0;
        let names: Vec<&str> = merged.configuration.instances.iter().map(|i| i.name.as_str()).collect();
        assert_eq!((names.len(), names.contains(&"Ours"), names.contains(&"Theirs")), (base.configuration.instances.len() + 2, true, true));
        assert_eq!((merged.component_classes.len(), merged.configuration.options.len()), (2, base.configuration.options.len()));
        for i in &merged.configuration.instances {
            assert_eq!(crate::macro_class::instances::tree(&merged, i).unwrap().len(), 3);
        }
    }
}

#[test]
fn crossings_two_branches_change_on_one_door_merge_by_their_id() {
    use crate::routing3d::DoorCrossing;
    let mut base = demo_project();
    let ids = [base.new_id(), base.new_id(), base.new_id()];
    let crossing = |id: u64, y: f32| DoorCrossing { id, name: format!("C{id}"), y, width: 50.0, ..Default::default() };
    base.layout.enclosures[0].door_crossings = vec![crossing(ids[0], 100.0), crossing(ids[1], 300.0)];
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.layout.enclosures[0].door_crossings[0].y = 150.0;
    theirs.layout.enclosures[0].door_crossings[1].length = 200.0;
    theirs.layout.enclosures[0].door_crossings.push(crossing(ids[2], 500.0));
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let expected = vec![crossing(ids[0], 150.0), DoorCrossing { length: 200.0, ..crossing(ids[1], 300.0) }, crossing(ids[2], 500.0)];
    assert_eq!(merged.layout.enclosures[0].door_crossings, expected);
    assert!(ids.iter().all(|id| merged.object_ids().contains(id)));
}

/// The split files of `prj` as a version before format 2026.12.24 wrote them: the routes laid by hand beside the rules.
fn with_points_beside_the_rules(prj: &Project) -> crate::storage::Files {
    use serde_json::{json, Value};
    let mut files = split(prj).unwrap();
    let mut layout: Value = serde_json::from_slice(&files["data/layout.json"]).unwrap();
    let (laid, rules): (Vec<Value>, Vec<Value>) = layout["route_rules"].as_array().unwrap().iter().cloned().partition(|r| r["steps"][0].get("point").is_some());
    layout["controls"] = laid.iter().map(|r| json!({ "key": r["applies_to"]["Route"], "points": r["steps"].as_array().unwrap().iter().map(|s| s["point"].clone()).collect::<Vec<_>>() })).collect();
    layout["route_rules"] = rules.into();
    files.insert("data/layout.json".into(), canon(&layout.to_string()).into_bytes());
    files
}

const LAID: [&str; 2] = ["-Q1:2|-K1:1", "-Q1:4|-K1:3"];

fn with_routes_laid_by_hand() -> Project {
    use crate::model::routing3d::{ControlPoint, RouteRule, RouteStep, RuleTarget, Take};
    let mut prj = demo_project();
    let (id, enclosure) = (prj.new_id(), prj.layout.enclosures[0].id);
    prj.layout.route_rules.push(RouteRule { id, applies_to: RuleTarget::Wires, steps: vec![RouteStep::Object { take: Take::Avoid, object: 1 }], ..Default::default() });
    for (key, x) in LAID.into_iter().zip([100.0, 200.0]) {
        prj.edit_control(key, |c| c.points = vec![ControlPoint { enclosure, at: [x, 300.0, 0.0], ..Default::default() }]);
    }
    prj.sync_device_ids();
    prj
}

/// The rules that lay a route by hand: their routes and where their first point is.
fn laid(prj: &Project) -> Vec<(String, f32)> {
    let mut all: Vec<_> = prj.layout.route_rules.iter().filter(|r| r.lays()).map(|r| (r.route().unwrap().to_string(), r.laid().0[0].at[0])).collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

#[test]
fn copies_that_converted_their_points_apart_merge_into_one_rule_for_each_route() {
    let base = with_points_beside_the_rules(&with_routes_laid_by_hand());
    // Ours, opened by this version: a device renamed. Theirs, opened apart, so its rules have other IDs: a point moved.
    let mut ours = join(&base).unwrap().0;
    crate::ops::rename_device(&mut ours, "-K1", "-K77");
    let mut theirs = join(&base).unwrap().0;
    for _ in 0..5 {
        theirs.new_id();
    }
    for n in 0..theirs.layout.route_rules.len() {
        if theirs.layout.route_rules[n].lays() {
            theirs.layout.route_rules[n].id = theirs.new_id();
        }
    }
    theirs.edit_control(LAID[1], |c| c.points[0].at[0] = 250.0);
    assert!(ours.layout.route_ids().values().all(|id| !theirs.layout.route_ids().values().any(|x| x == id)));
    let expected = [("-Q1:2|-K77:1".to_string(), 100.0), ("-Q1:4|-K77:3".to_string(), 250.0)];
    // The other way round, and with a side no version has converted yet, too.
    let (ours, theirs, unopened) = (split(&ours).unwrap(), split(&theirs).unwrap(), with_points_beside_the_rules(&theirs));
    for (a, b) in [(&ours, &theirs), (&theirs, &ours), (&ours, &unopened), (&unopened, &ours)] {
        let (out, conflicts) = merge_files(&base, a, b);
        assert!(conflicts.is_empty(), "{conflicts:?}");
        let merged = join(&out).unwrap().0;
        assert_eq!(laid(&merged), expected);
        assert_eq!(merged.layout.route_rules.len(), 3);
        assert!(merged.layout.route_rules.iter().all(|r| r.id != 0) && merged.layout.laid().len() == 2);
    }
}

#[test]
fn a_route_laid_by_hand_on_two_branches_is_a_conflict_in_its_rule() {
    let base = demo_project();
    let side = |x: f32, skip: usize| {
        let mut prj = base.clone();
        for _ in 0..skip {
            prj.new_id();
        }
        let enclosure = prj.layout.enclosures[0].id;
        prj.edit_control(LAID[0], |c| c.points = vec![crate::model::routing3d::ControlPoint { enclosure, at: [x, 300.0, 0.0], ..Default::default() }]);
        prj.sync_device_ids();
        prj
    };
    let (ours, theirs) = (side(100.0, 0), side(200.0, 3));
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.len() == 1 && conflicts[0].starts_with("data/layout.json: route_rules["), "{conflicts:?}");
    assert_eq!(laid(&merged), [(LAID[0].to_string(), 100.0)]);
    // Laid the same way on both, there is nothing to decide.
    let (merged, conflicts) = merge_projects(&base, &ours, &side(100.0, 3));
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert_eq!(merged.layout.route_rules.len(), 1);
}

/// The files of a folder before layout 29: the items of the standards in the index.
fn files_with_standards_in_the_index(prj: &Project) -> crate::storage::Files {
    let mut files = split(prj).unwrap();
    crate::storage::library::extract_with(&mut files, |_| true, &prj.standards.libraries.keys().cloned().collect()).unwrap();
    files
}

fn blocks<'a>(prj: &'a mut Project, standard: &str) -> &'a mut Vec<crate::model::forms::Form> {
    &mut prj.standards.libraries.get_mut(standard).unwrap().title_block
}

#[test]
fn two_branches_that_change_different_items_of_a_standard_merge_cleanly() {
    let base = crate::storage::library::with_standards(demo_project());
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    let line: crate::model::forms::Form = serde_json::from_str(r#"{"items": [{"type": "Text", "pos": {"x": 1, "y": 2}, "text": "T", "size": 2, "anchor": "Left"}]}"#).unwrap();
    blocks(&mut ours, "acme")[0].items = line.items.clone();
    blocks(&mut theirs, "acme")[1].items = line.items.clone();
    // Each adds one, too.
    blocks(&mut ours, "acme").push(crate::model::forms::Form { name: "Ours".into(), ..Default::default() });
    blocks(&mut theirs, "acme").push(crate::model::forms::Form { name: "Theirs".into(), ..Default::default() });
    let (out, conflicts) = merge_files(&folder_files(&base), &folder_files(&ours), &folder_files(&theirs));
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let mut merged = join_folder(&out);
    let names: BTreeSet<String> = blocks(&mut merged, "acme").iter().map(|b| b.name.clone()).collect();
    assert_eq!(names, ["Client", "Cover", "Ours", "Theirs"].map(String::from).into());
    assert!(blocks(&mut merged, "acme").iter().filter(|b| b.items.len() == 1).count() == 2);
    assert_eq!(merged.standards.ids, base.standards.ids);
}

#[test]
fn an_item_of_a_standard_one_branch_removed_while_the_other_moved_it_into_a_file_is_a_conflict() {
    let base = crate::storage::library::with_standards(demo_project());
    let mut older = base.clone();
    blocks(&mut older, "acme").remove(1);
    let index = |files: &crate::storage::Files| files[crate::storage::INDEX].clone();
    let (before, removed, moved) = (index(&files_with_standards_in_the_index(&base)), index(&files_with_standards_in_the_index(&older)), index(&folder_files(&base)));
    for (ours, theirs) in [(&removed, &moved), (&moved, &removed)] {
        let merged = merge_file("project.json", &before, ours, theirs).unwrap();
        assert!(merged.conflicts.iter().any(|c| c == "project.standards.libraries/acme/title_block[Cover]"), "{:?}", merged.conflicts);
    }
    // The index whose items are in files still counts as one with standards.
    assert!(holds_standards(&serde_json::from_slice(&moved).unwrap()));
}

/// Two branches that change different pins of one plug's definition merge; the same pin changed on
/// both is a conflict. The comparison shows the plug as changed.
#[test]
fn the_pins_of_a_plug_definition_merge_one_by_one() {
    use crate::plugs::{add_pins, define, definition, remove_pins, Definition};
    use crate::symbols::PinKind;
    let mut base = demo_project();
    define(&mut base, "-X90", Definition::default()).unwrap();
    add_pins(&mut base, "-X90", &["1".into(), "2".into()], None).unwrap();
    base.normalize();
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    add_pins(&mut ours, "-X90", &["3".into()], Some(PinKind::Male)).unwrap();
    add_pins(&mut theirs, "-X90", &["4".into()], None).unwrap();
    remove_pins(&mut theirs, "-X90", &["1".into()]).unwrap();
    let (both, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let pins = &definition(&both, "-X90").unwrap().pins;
    assert_eq!(pins.iter().map(|(l, k)| (l.as_str(), *k)).collect::<Vec<_>>(), [("2", PinKind::Pair), ("3", PinKind::Male), ("4", PinKind::Pair)]);
    assert!(crate::compare::diff(&ours, &base).iter().any(|d| d.item == crate::compare::Item::Plug("-X90".into())));
    add_pins(&mut theirs, "-X90", &["3".into()], Some(PinKind::Female)).unwrap();
    assert!(!merge_projects(&base, &ours, &theirs).1.is_empty());
}

#[test]
fn the_outline_of_a_device_box_merges_as_one_value() {
    use crate::device_boxes;
    use crate::geom::p;
    let mut base = demo_project();
    let corners = vec![p(40.0, 40.0), p(80.0, 40.0), p(80.0, 60.0), p(120.0, 60.0), p(120.0, 100.0), p(40.0, 100.0)];
    let id = device_boxes::add_outline_box(&mut base, 0, &corners, "-A77", "").unwrap();
    let with = |x: f32, text: &str| {
        let mut prj = base.clone();
        let mut to = corners.clone();
        to[3].x = x;
        to[4].x = x;
        device_boxes::set_outline(&mut prj, 0, id, &to).unwrap();
        prj.pages[0].symbols.iter_mut().find(|s| s.id == id).unwrap().function_text = text.into();
        prj
    };
    let outline = |prj: &Project| device_boxes::corners(prj, prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap()).unwrap()[3].x;
    // One side moves corners, the other writes the text: both are kept.
    let (out, conflicts) = merge_projects(&base, &with(160.0, ""), &with(120.0, "Pump"));
    assert!(conflicts.is_empty(), "{conflicts:?}");
    assert_eq!(outline(&out), 160.0);
    assert_eq!(out.pages[0].symbols.iter().find(|s| s.id == id).unwrap().function_text, "Pump");
    // Both move corners: a conflict, ours is kept whole.
    let (out, conflicts) = merge_projects(&base, &with(160.0, ""), &with(200.0, ""));
    assert!(!conflicts.is_empty());
    assert_eq!(outline(&out), 160.0);
}

/// A project with the report blocks `names`, a page for each, as `format` before the IDs has them when `old`.
fn with_blocks(names: &[&str], old: bool) -> Project {
    use crate::model::report_blocks::{ReportBlock, ReportPart};
    let mut prj = demo_project();
    for name in names {
        let mut page = Page::new(prj.new_id(), name, "", crate::model::PageKind::Report(crate::model::ReportKind::TerminalDiagram.into()));
        page.report = Some(ReportPart { block: (*name).into(), ..Default::default() });
        prj.pages.push(page);
        prj.report_blocks.push(ReportBlock { name: (*name).into(), ..Default::default() });
    }
    if !old {
        prj.settle_report_blocks();
    }
    prj
}

/// The names of the blocks, and for each page of a block the name of the page and its block.
fn blocks_of(prj: &Project) -> (Vec<String>, Vec<(String, String)>) {
    let of = |pg: &Page| pg.report.as_ref().and_then(|r| prj.report_blocks.iter().find(|b| r.is_of(b))).map(|b| (pg.name.clone(), b.name.clone()));
    (prj.report_blocks.iter().map(|b| b.name.clone()).collect(), prj.pages.iter().filter_map(of).collect())
}

#[test]
fn report_blocks_of_two_branches_merge_one_by_one_and_keep_their_pages() {
    // The base also as an older version wrote it: both sides gave its blocks the same IDs.
    for old in [false, true] {
        let base = with_blocks(&["A", "B"], old);
        let (mut ours, mut theirs) = (with_blocks(&["A", "B"], false), with_blocks(&["A", "B"], false));
        ours.use_client(1);
        theirs.use_client(2);
        assert!(crate::report_blocks::rename_block(&mut ours, "A", "Strips"));
        theirs.report_blocks[1].groups = "-X1".into();
        // A page more of the renamed block, and a block of its new name.
        let mut page = theirs.pages.iter().find(|pg| pg.name == "A").unwrap().clone();
        (page.id, page.name) = (theirs.new_id(), "A.1".into());
        theirs.pages.push(page);
        let id = theirs.new_id();
        theirs.report_blocks.push(crate::report_blocks::ReportBlock { id, name: "Strips".into(), ..Default::default() });
        let (mut merged, conflicts) = merge_projects(&base, &ours, &theirs);
        assert!(conflicts.iter().all(|c| !c.contains("report_blocks") && !c.contains("pages/")), "{conflicts:?}");
        merged.normalize();
        let (names, mut pages) = blocks_of(&merged);
        pages.sort();
        assert_eq!(names, ["Strips", "B", "Strips (2)"], "older base: {old}");
        assert_eq!(pages, [("A".into(), "Strips".into()), ("A.1".into(), "Strips".into()), ("B".into(), "B".to_string())]);
        assert_eq!(merged.report_blocks[1].groups, "-X1");
    }
}

/// A version that does not know the IDs saved one side: its blocks keep the IDs the other side has.
#[test]
fn a_side_that_lost_the_ids_of_its_report_blocks_merges_with_the_other() {
    let mut base = with_blocks(&["A"], true);
    let id = base.new_id();
    base.report_blocks[0].id = id;
    base.settle_report_blocks();
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.report_blocks[0].id = 0;
    ours.report_blocks[0].groups = "-X1".into();
    theirs.report_blocks[0].function = "=F1".into();
    let (mut merged, _) = merge_projects(&base, &ours, &theirs);
    merged.normalize();
    assert_eq!(blocks_of(&merged), (vec!["A".to_string()], vec![("A".to_string(), "A".to_string())]));
    let block = &merged.report_blocks[0];
    assert_eq!((block.id, block.groups.as_str(), block.function.as_str()), (id, "-X1", "=F1"));
}

/// Both branches added rows and generated the block: its next generation leaves one page for each part of the report.
#[test]
fn pages_generated_on_both_branches_are_there_once_after_the_next_generation() {
    use crate::forms::ReportForm;
    use crate::report_blocks::{generate_all_with, outdated, report_pages, ReportBlock};
    let reports = |rows: usize| {
        let mut reg = crate::ext::Registry::default();
        reg.report("of_plugin", "Of a plugin", move |_: &Project, _: &crate::analysis::Analysis| {
            let mut t = crate::table::Table::new(["Row"]);
            (0..rows).for_each(|i| t.push(vec![i.to_string()], None));
            Ok(t)
        });
        reg.reports
    };
    let kind = crate::model::ReportId::new("of_plugin");
    let mut base = demo_project();
    base.forms.reports.insert(kind, ReportForm { rows: 10, ..Default::default() });
    let id = base.new_id();
    base.report_blocks.push(ReportBlock { id, name: "List".into(), kind, per_group: false, auto: true, ..Default::default() });
    generate_all_with(&mut base, reports(5)).unwrap();
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.use_client(1);
    theirs.use_client(2);
    generate_all_with(&mut ours, reports(15)).unwrap();
    generate_all_with(&mut theirs, reports(25)).unwrap();
    let (mut merged, _) = merge_projects(&base, &ours, &theirs);
    merged.normalize();
    let pages = |prj: &Project| report_pages(prj, Some("List")).into_iter().map(|i| (prj.pages[i].id, prj.pages[i].report.as_ref().unwrap().first)).collect::<Vec<_>>();
    let before = pages(&merged);
    assert_eq!(before.len(), 4, "the second page twice: {before:?}");
    let stale = |prj: &Project| {
        let mut an = crate::analysis::Analysis::build(prj);
        an.set_reports(reports(25));
        outdated(prj, &an)
    };
    assert!(stale(&merged));
    assert_eq!(generate_all_with(&mut merged, reports(25)), Ok(3));
    let after = pages(&merged);
    assert_eq!(after.iter().map(|p| p.1).collect::<Vec<_>>(), [0, 10, 20]);
    assert!(after.iter().all(|p| before.contains(p)) && !stale(&merged));
}

/// One side moves the text of a cable definition line, the other chooses what it shows.
#[test]
fn a_cable_definition_changed_on_both_sides_merges_by_field() {
    let mut base = demo_project();
    base.pages[1].cable_defs.push(crate::model::CableDef { id: 880_021, cable: "-W1".into(), ..Default::default() });
    base.fix_next_id();
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    let at = base.pages[1].cable_defs.len() - 1;
    ours.pages[1].cable_defs[at].text_offset = crate::geom::p(8.0, -4.0);
    theirs.pages[1].cable_defs[at].shield_offset = crate::geom::p(0.0, 12.0);
    theirs.pages[1].cable_defs[at].show(vec!["cable.function_text".into(), "cable.tag".into()]);
    let (merged, conflicts) = merge_projects(&base, &ours, &theirs);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let def = &merged.pages[1].cable_defs[at];
    assert_eq!((def.text_offset, def.shown_keys()), (crate::geom::p(8.0, -4.0), vec!["cable.function_text", "cable.tag"]));
    assert_eq!(def.shield_offset, crate::geom::p(0.0, 12.0));
    assert_eq!(join(&split(&merged).unwrap()).unwrap().0, merged, "the folder keeps them");
    let text = String::from_utf8(split(&base).unwrap().iter().filter(|(k, _)| k.starts_with("pages/")).flat_map(|(_, v)| v.to_vec()).collect()).unwrap();
    assert!(!text.contains("text_offset") && !text.contains("shield_offset") && !text.contains("\"shown\""), "left out at their default");
}
