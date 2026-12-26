use super::*;
use crate::builtin::testing::*;
use openecraft_core::model::symlib::UserSymbol;

#[test]
fn list_library_items_gives_kind_key_id_and_hash_through_the_plugins() {
    let mut s = demo_session();
    s.project_mut().unwrap().symbols.push(UserSymbol { key: "user:x".into(), name: "X".into(), ..Default::default() });
    let all = run(&mut s, "list_library_items", json!({})).unwrap();
    let items = all["items"].as_array().unwrap();
    let expected = library::items(s.project().unwrap()).unwrap();
    assert_eq!(items.len(), expected.items.len());
    assert_eq!(all["skipped"], json!([]));
    let symbol = items.iter().find(|i| i["kind"] == "symbol" && i["key"] == "user:x").unwrap().clone();
    assert_eq!(symbol["id"], s.project().unwrap().library_id("symbol", "user:x"));
    assert_eq!(symbol["hash"].as_str().unwrap().len(), 64);
    // Only one kind; the hash follows the content.
    let symbols = run(&mut s, "list_library_items", json!({ "kind": "symbol" })).unwrap();
    assert!(symbols["items"].as_array().unwrap().iter().all(|i| i["kind"] == "symbol"));
    s.project_mut().unwrap().symbols.iter_mut().find(|u| u.key == "user:x").unwrap().name = "Y".into();
    let edited = run(&mut s, "list_library_items", json!({ "kind": "symbol" })).unwrap();
    let after = edited["items"].as_array().unwrap().iter().find(|i| i["key"] == "user:x").unwrap().clone();
    assert_ne!(after["hash"], symbol["hash"]);
    assert_eq!(after["id"], symbol["id"]);
    let unknown = run(&mut s, "list_library_items", json!({ "kind": "nothing" })).unwrap_err();
    assert!(unknown.contains("nothing") && unknown.contains("title_block, plot_frame") && unknown.contains("dictionary"), "{unknown}");
    // A repeated symbol key: both entries are skipped, the others are still listed.
    let twin = s.project().unwrap().symbols.iter().find(|u| u.key == "user:x").unwrap().clone();
    s.project_mut().unwrap().symbols.push(twin);
    let repeated = run(&mut s, "list_library_items", json!({ "kind": "symbol" })).unwrap();
    assert_eq!(repeated["skipped"], json!([{ "standard": "general", "kind": "symbol", "key": "user:x", "reason": "repeated_key" }, { "standard": "general", "kind": "symbol", "key": "user:x", "reason": "repeated_key" }]));
    assert!(repeated["items"].as_array().unwrap().iter().all(|i| i["key"] != "user:x"));
    assert_eq!(repeated["items"].as_array().unwrap().len(), symbols["items"].as_array().unwrap().len() - 1);
}

#[test]
fn a_pin_whose_item_is_gone_is_taken_back_by_its_id() {
    let mut s = demo_session();
    let prj = s.project_mut().unwrap();
    prj.symbols.push(UserSymbol { key: "user:x".into(), name: "X".into(), ..Default::default() });
    // An ID of its own, as a sync from another folder gives it: not the one derived from the key.
    prj.library_ids.entry("symbol".into()).or_default().insert("user:x".into(), "0192f0a0-0000-7000-8000-000000000001".into());
    let pinned = run(&mut s, "pin_library_revision", json!({ "kind": "symbol", "key": "user:x" })).unwrap();
    let id = pinned["revision_pins"]["symbol"][0].as_str().unwrap().to_string();
    assert_eq!(id, "0192f0a0-0000-7000-8000-000000000001", "{pinned}");
    // The item goes: no key finds the pin any more, its ID does.
    s.project_mut().unwrap().symbols.retain(|u| u.key != "user:x");
    assert!(run(&mut s, "pin_library_revision", json!({ "kind": "symbol", "key": "user:x", "unpin": true })).is_err());
    run(&mut s, "pin_library_revision", json!({ "kind": "symbol", "key": id, "unpin": true })).unwrap();
    assert!(s.project().unwrap().standards.revision_pins.is_empty());
}

#[test]
fn list_library_items_only_reads() {
    assert_eq!(crate::builtin::effect("list_library_items"), crate::Effect::Read);
    let mut s = demo_session();
    let before = s.project().unwrap().clone();
    run(&mut s, "list_library_items", json!({})).unwrap();
    assert!(*s.project().unwrap() == before);
}

// The by-name imports keep the project's newer revisions (3.13 PR 6).

use openecraft_core::engine::Origin;
use openecraft_core::forms::{Form, FormItem, ReportDef};
use openecraft_core::fsys::{Fs, MemoryFs};
use openecraft_core::geom::p;
use openecraft_core::sample::demo_project;
use openecraft_core::model::properties::PropDef;
use openecraft_core::properties::ObjectClass;
use openecraft_core::store::history::{Name, Writer};
use openecraft_core::store::layout::ProjectFolderStore;
use openecraft_core::store::{Changeset, ProjectStore};
use std::path::PathBuf;

/// A project folder on a memory file system holding `prj`, then `edits` of it, each saved with
/// a writer of revision lines: the file system, the folder and the project as saved last.
fn folder_with(name: &str, prj: Project, edits: &[&dyn Fn(&mut Project)]) -> (Fs, PathBuf, Project) {
    let fs: Fs = MemoryFs::shared();
    let manifest = PathBuf::from(format!("/mem/{name}/Plant.oecproj"));
    ProjectFolderStore::create_in(&fs, &manifest, &prj).unwrap();
    let mut prj = ProjectFolderStore::open_in(&fs, &manifest).unwrap().load().unwrap().project;
    let mut w = Writer::new(Origin::Cli, Name::Session("s".into())).with_record(Default::default());
    for edit in edits {
        let mut next = prj.clone();
        edit(&mut next);
        let mut store = ProjectFolderStore::open_in(&fs, &manifest).unwrap();
        store.load().unwrap();
        store.commit_with(&Changeset::between(Some(&prj), &next).unwrap(), Some(&mut w)).unwrap();
        prj = next;
    }
    (fs, manifest.parent().unwrap().to_path_buf(), prj)
}

fn block(name: &str, width: f32) -> Form {
    Form { name: name.into(), items: vec![FormItem::Line { a: p(0.0, 0.0), b: p(10.0, 0.0), width, color: None, dashed: false, show: Default::default() }] }
}

fn definition(name: &str, title: &str) -> ReportDef {
    ReportDef { name: name.into(), title: title.into(), ..Default::default() }
}

#[test]
fn a_form_library_with_older_revisions_of_a_title_block_and_a_report_definition_keeps_the_projects() {
    let mut prj = demo_project();
    prj.forms.title_blocks.push(block("TB", 0.1));
    prj.forms.report_defs.push(definition("pages", "Pages"));
    let (fs, dir, prj) = folder_with("forms", prj, &[&|p| {
        p.forms.title_blocks.iter_mut().find(|f| f.name == "TB").unwrap().items = block("TB", 0.2).items;
        p.forms.report_defs.iter_mut().find(|d| d.name == "pages").unwrap().title = "Pages 2".into();
    }]);
    // The first revisions and new items: the old ones are left out and named, the new ones taken.
    let mut lib = FormLibrary { title_blocks: vec![block("TB", 0.1), block("New", 0.5)], report_defs: vec![definition("pages", "Pages"), definition("new", "New")], ..Default::default() };
    let older = forms_without_older(&*fs, Some(&dir), &prj, &mut lib).unwrap();
    assert_eq!(older, vec!["report_definition:pages".to_string(), "title_block:TB".to_string()]);
    assert_eq!(lib.title_blocks.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["New"]);
    assert_eq!(lib.report_defs, [definition("new", "New")]);
    let mut merged = prj.clone();
    let n = forms::merge(&mut merged, lib);
    assert_eq!((n.title_blocks, n.report_defs), (1, 1));
    assert_eq!(merged.forms.report_defs.iter().find(|d| d.name == "pages").unwrap(), &definition("pages", "Pages 2"));
    assert_eq!(merged.forms.title_blocks.iter().find(|f| f.name == "TB").unwrap(), &block("TB", 0.2));
    // A revision the project does not know is newer: taken as before.
    let mut lib = FormLibrary { title_blocks: vec![block("TB", 0.3)], report_defs: vec![definition("pages", "Pages 3")], ..Default::default() };
    assert!(forms_without_older(&*fs, Some(&dir), &prj, &mut lib).unwrap().is_empty());
    assert_eq!(lib.title_blocks, [block("TB", 0.3)]);
    assert_eq!(lib.report_defs, [definition("pages", "Pages 3")]);
    // A project not in a folder has no history: nothing is left out.
    let mut lib = FormLibrary { title_blocks: vec![block("TB", 0.1)], ..Default::default() };
    assert!(forms_without_older(&*fs, None, &prj, &mut lib).unwrap().is_empty());
    assert_eq!(lib.title_blocks.len(), 1);
}

fn zone(name: &str) -> properties::Library {
    properties::Library { properties: vec![PropDef { key: "user.zone".into(), name: name.into(), class: ObjectClass::Device, ..Default::default() }], ..Default::default() }
}

#[test]
fn a_property_library_with_an_older_revision_of_a_definition_keeps_the_projects() {
    let mut prj = demo_project();
    properties::merge_library(&mut prj, zone("Zone"));
    let (fs, dir, prj) = folder_with("properties", prj, &[&|p| {
        properties::merge_library(p, zone("Zone 2"));
    }]);
    let mut lib = zone("Zone");
    assert_eq!(properties_without_older(&*fs, Some(&dir), &prj, &mut lib).unwrap(), vec!["property:user.zone".to_string()]);
    assert!(lib.properties.is_empty());
    let mut lib = zone("Zone 3");
    assert!(properties_without_older(&*fs, Some(&dir), &prj, &mut lib).unwrap().is_empty());
    let mut merged = prj.clone();
    assert_eq!(properties::merge_library(&mut merged, lib), 1);
    assert_eq!(merged.property_db.properties.iter().find(|d| d.key == "user.zone").unwrap().name, "Zone 3");
}

#[test]
fn an_older_revision_of_a_renamed_property_keeps_the_projects_definition_and_key() {
    let mut prj = demo_project();
    let before = prj.clone();
    properties::merge_library(&mut prj, zone("Zone"));
    // Added in an edit: a library ID of its own, not the one derived from the key.
    prj.follow_library_ids(&before);
    let first = prj.property_db.properties.iter().find(|d| d.key == "user.zone").unwrap().clone();
    assert!(!first.id.is_none());
    let (fs, dir, prj) = folder_with("renamed", prj, &[&|p| {
        let before = p.clone();
        let d = p.property_db.properties.iter_mut().find(|d| d.key == "user.zone").unwrap();
        d.key = "user.area".into();
        d.name = "Area".into();
        p.follow_library_ids(&before);
    }]);
    let library = |d: PropDef| properties::Library { properties: vec![d], ..Default::default() };
    // The import finds the property by its id and would give it its old key and name back.
    let mut merged = prj.clone();
    properties::merge_library(&mut merged, library(first.clone()));
    assert!(!merged.property_db.properties.iter().any(|d| d.key == "user.area"));
    let mut lib = library(first.clone());
    assert_eq!(properties_without_older(&*fs, Some(&dir), &prj, &mut lib).unwrap(), vec!["property:user.zone".to_string()]);
    assert!(lib.properties.is_empty());
    // A revision the project does not know is taken, under the old key too.
    let mut lib = library(PropDef { name: "Zone 3".into(), ..first });
    assert!(properties_without_older(&*fs, Some(&dir), &prj, &mut lib).unwrap().is_empty());
    assert_eq!(lib.properties.len(), 1);
}

#[test]
fn only_items_of_the_library_are_named_as_older() {
    let mut prj = demo_project();
    prj.forms.title_blocks.extend([block("A", 0.1), block("B", 0.1)]);
    let (fs, dir, prj) = folder_with("named", prj, &[&|p| {
        for f in p.forms.title_blocks.iter_mut().filter(|f| ["A", "B"].contains(&f.name.as_str())) {
            f.items = block("", 0.2).items;
        }
    }]);
    // A merge that turns B back beside A, the only item of the library.
    let merge = |p: &mut Project, lib: FormLibrary| {
        forms::merge(p, lib);
        p.forms.title_blocks.iter_mut().find(|f| f.name == "B").unwrap().items = block("", 0.1).items;
    };
    let mut lib = FormLibrary { title_blocks: vec![block("A", 0.1)], ..Default::default() };
    let older = without_older(&*fs, Some(&dir), &prj, &mut lib, merge, |lib, older| lib.title_blocks.retain(|f| !older("title_block", &f.name))).unwrap();
    assert_eq!(older, vec!["title_block:A".to_string()]);
    assert!(lib.title_blocks.is_empty());
}
