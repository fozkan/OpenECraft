use super::*;
use crate::sample::demo_project;
use crate::storage;

/// The files of `prj` as a project folder holds them, and the project read back from them.
fn folder_files(prj: &Project, held: &[&str]) -> (Files, Project) {
    let mut files = storage::split(prj).unwrap();
    extract_with(&mut files, |_| true, &held.iter().map(|s| s.to_string()).collect()).unwrap();
    let (library, mut rest): (Files, Files) = files.clone().into_iter().partition(|(rel, _)| standard_of(rel).is_some());
    super::super::restore(&mut rest, &library).unwrap();
    (files, storage::join(&rest).unwrap().0)
}

fn file(standard: &str, kind: &str, key: &str) -> String {
    format!("library/{standard}/{kind}/{}.json", stem_of(key))
}

#[test]
fn library_files_are_those_of_the_kinds_a_standard_can_hold() {
    for (rel, kind) in [("library/acme/title_block/a~1.json", "title_block"), ("library/nfpa-79/macro.order.json", "macro")] {
        assert!(!is_file(rel), "{rel} is none of General");
        assert_eq!((standard_of(rel).is_some(), kind_of(rel)), (true, Some(kind)), "{rel}");
    }
    // Parts stay General's; a name in capitals, of a device or with a path is no folder of a standard.
    for rel in ["library/acme/part/a.json", "library/acme/part/SIE/a.json", "library/ACME/title_block/a.json", "library/nul/title_block/a.json", "library/acme/title_block/x/a.json", "library/acme/title_block/.json", "library/acme/readme.txt", "library/acme.json"] {
        assert_eq!(standard_of(rel), None, "{rel}");
    }
    let named = Named::of(["acme", "general", "NUL"]);
    assert!(named.is_file("library/acme/title_block/a.json") && named.is_file("library/general/part/a.json"));
    assert!(!named.is_file("library/iec/title_block/a.json"));
}

#[test]
fn the_items_of_two_standards_go_into_files_and_come_back() {
    let prj = with_standards(demo_project());
    let (files, read) = folder_files(&prj, &[]);
    assert_eq!(read.standards, prj.standards);
    let mut again = storage::split(&read).unwrap();
    super::super::extract(&mut again).unwrap();
    assert_eq!(again, files, "the same bytes");
    // The list stays in the index, the items and their IDs are in their files.
    let index = String::from_utf8(files[INDEX].clone()).unwrap();
    assert!(index.contains("\"acme\"") && !index.contains("libraries") && !index.contains("Parts of the client"), "{index}");
    let id = prj.standards.ids["acme"]["title_block"]["Client"].clone();
    assert!(!index.contains(&id));
    let envelope: Envelope = serde_json::from_slice(&files[&file("acme", "title_block", "Client")]).unwrap();
    assert_eq!((envelope.id, envelope.standard.as_str(), envelope.key.as_str()), (id, "acme", "Client"));
    let order: Vec<String> = serde_json::from_slice(&files["library/acme/title_block.order.json"]).unwrap();
    assert_eq!(order, [stem_of("Client"), stem_of("Cover")]);
    // Two reports with a scheme of one name have two files.
    for key in ["parts_list/Compact", "device_list/Compact"] {
        let envelope: Envelope = serde_json::from_slice(&files[&file("acme", "report_scheme", key)]).unwrap();
        assert_eq!((envelope.key.as_str(), envelope.name.as_str()), (key, "Compact"));
    }
    // Without standards the files are those of before.
    let (plain, _) = folder_files(&demo_project(), &[]);
    assert!(plain.keys().all(|rel| standard_of(rel).is_none_or(|s| s == GENERAL)));
}

#[test]
fn an_item_without_an_id_gets_the_one_derived_from_its_standard() {
    let mut prj = with_standards(demo_project());
    prj.standards.ids.clear();
    let (files, read) = folder_files(&prj, &[]);
    let envelope: Envelope = serde_json::from_slice(&files[&file("acme", "title_block", "Client")]).unwrap();
    assert_eq!(envelope.id, Project::derived_standard_library_id("acme", "title_block", "Client"));
    assert!(read.standards.ids.is_empty(), "derived, not stored");
    assert_eq!(read.standard_library_id("acme", "title_block", "Client"), envelope.id);
}

#[test]
fn items_without_a_key_of_their_own_and_a_standard_held_back_stay_in_the_index() {
    let mut prj = with_standards(demo_project());
    let twice = prj.standards.libraries["acme"].title_block[0].clone();
    prj.standards.libraries.get_mut("acme").unwrap().title_block.push(twice);
    let (files, read) = folder_files(&prj, &["iec"]);
    assert_eq!(read.standards, prj.standards);
    assert!(!files.keys().any(|rel| rel.starts_with("library/acme/title_block") || rel.starts_with("library/iec/")));
    assert!(files.contains_key("library/acme/report_scheme.order.json"));
    let items = items_of(&files).unwrap();
    let acme: Vec<&str> = items.items.iter().filter(|i| i.standard == "acme" && i.kind == "title_block").map(|i| i.key.as_str()).collect();
    assert_eq!(acme, ["Cover"]);
    assert_eq!(items.skipped.iter().filter(|s| s.standard == "acme").map(|s| s.reason).collect::<Vec<_>>(), ["repeated_key", "repeated_key"]);
    // The one held back is listed with the ID it has in the index.
    let iec = items.items.iter().find(|i| i.standard == "iec" && i.kind == "title_block").unwrap();
    assert_eq!((iec.title(), &iec.id), ("iec:title_block:Client".to_string(), &prj.standards.ids["iec"]["title_block"]["Client"]));
}

#[test]
fn a_file_copied_from_another_standard_is_an_item_of_its_own() {
    let prj = with_standards(demo_project());
    let (files, _) = folder_files(&prj, &[]);
    let mut library: Files = files.iter().filter(|(rel, _)| standard_of(rel).is_some()).map(|(rel, c)| (rel.clone(), c.clone())).collect();
    library.insert(file("iec", "title_block", "Cover"), files[&file("acme", "title_block", "Cover")].clone());
    let mut rest: Files = files.iter().filter(|(rel, _)| !library.contains_key(*rel)).map(|(rel, c)| (rel.clone(), c.clone())).collect();
    super::super::restore(&mut rest, &library).unwrap();
    let read = storage::join(&rest).unwrap().0;
    assert_eq!(read.standards.libraries["iec"].title_block.len(), 2);
    assert_eq!(read.standard_library_id("iec", "title_block", "Cover"), Project::derived_standard_library_id("iec", "title_block", "Cover"));
    assert_eq!(read.standard_library_id("acme", "title_block", "Cover"), prj.standards.ids["acme"]["title_block"]["Cover"]);
}

#[test]
fn a_damaged_file_of_a_standard_is_named() {
    for content in [&b"{ half"[..], br#"{"format": 99, "id": "", "kind": "title_block", "standard": "acme", "key": "a", "name": "a", "item": {}}"#] {
        let library = Files::from([("library/acme/title_block/a.json".to_string(), content.to_vec())]);
        let err = super::super::restore(&mut storage::split(&Project::default()).unwrap(), &library).unwrap_err();
        assert!(err.contains("library/acme/title_block/a.json"), "{err}");
    }
}
