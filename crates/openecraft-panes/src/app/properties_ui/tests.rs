use super::*;
use openecraft_core::store::{layout, ProjectFolder};

fn zone(name: &str) -> Library {
    Library { properties: vec![PropDef { key: "user.zone".into(), name: name.into(), class: ObjectClass::Device, ..Default::default() }], ..Default::default() }
}

fn zone_name(session: &Session) -> String {
    session.prj.property_db.properties.iter().find(|d| d.key == "user.zone").unwrap().name.clone()
}

#[test]
fn a_property_library_with_an_older_revision_keeps_the_projects_definition_in_a_folder() {
    let dir = std::env::temp_dir().join(format!("openecraft-panes-properties-older-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut prj = openecraft_core::sample::demo_project();
    properties::merge_library(&mut prj, zone("Zone"));
    ProjectFolder::create(&dir.join("plant"), &prj).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let loaded = ProjectFolder::open(&manifest).unwrap().load().unwrap();
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    session.replace(loaded.project, Some(manifest.display().to_string()), None);
    assert_eq!(super::super::library_items_ui::folder(&session).as_deref(), Some(dir.join("plant").as_path()));
    edit_copy(&mut session, "rename_property", |prj| {
        prj.property_db.properties.iter_mut().find(|d| d.key == "user.zone").unwrap().name = "Zone 2".into();
        Ok(())
    })
    .unwrap();
    session.commit(true);
    // The edit waits for its fold: the import folds it before it reads the history.
    assert!(session.fold_due_in().is_some());
    let plugins = Plugins::new(Vec::<String>::new());
    let mut st = PropertiesUi::default();
    // The first revision: left out and named, as the command line's filter does.
    let notice = properties_step(&mut session, &plugins, &mut st, Step::Import(Box::new(zone("Zone")))).unwrap();
    assert_eq!(notice, Some(tr_fmt!("Imported {} entries of the property library; kept the project's newer revisions of {}", 0, "property:user.zone")));
    assert_eq!(zone_name(&session), "Zone 2");
    // A revision the project does not know: taken as before.
    let notice = properties_step(&mut session, &plugins, &mut st, Step::Import(Box::new(zone("Zone 3")))).unwrap();
    assert_eq!(notice, Some(tr_fmt!("Imported {} entries of the property library", 1)));
    assert_eq!(zone_name(&session), "Zone 3");
    let _ = std::fs::remove_dir_all(dir);
}

/// #1211: a default typed as a bare number is in the unit of the quantity, as in the value fields;
/// `check` alone reads it in SI.
#[test]
fn a_quantity_default_typed_as_a_bare_number_is_in_the_unit_of_the_definition() {
    let def = PropDef { key: "user.load".into(), name: "Load".into(), class: ObjectClass::Device, group: Group::User, ty: DataType::Quantity, unit_group: "power".into(), unit: "kW".into(), default: "7".into(), ..Default::default() };
    let mut prj = openecraft_core::sample::demo_project();
    properties::define(&mut prj, draft_definition(Draft { def: def.clone(), ..Default::default() }).unwrap()).unwrap();
    assert_eq!(properties::def(&prj, "user.load").unwrap().default, "7000");
    // One with a unit of its own, as the editor shows an existing default, keeps that unit.
    properties::define(&mut prj, draft_definition(Draft { def: PropDef { default: "750 W".into(), ..def.clone() }, ..Default::default() }).unwrap()).unwrap();
    assert_eq!(properties::def(&prj, "user.load").unwrap().default, "750");
    // Other types keep the text.
    let text = PropDef { ty: DataType::Text, unit_group: String::new(), unit: String::new(), ..def };
    assert_eq!(draft_definition(Draft { def: text, ..Default::default() }).unwrap().default, "7");
}
