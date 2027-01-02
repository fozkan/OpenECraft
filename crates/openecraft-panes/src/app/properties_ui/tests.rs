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

/// A formula at a function cannot read a list of its device; the attribute blocks of its symbol show it.
#[test]
fn the_lists_of_a_device_are_offered_only_for_attribute_blocks() {
    let mut list = PropDef { key: "user.io".into(), class: ObjectClass::Device, ..Default::default() };
    assert!(!offered(&list, ObjectClass::Function, true), "no list");
    list.format.text = "each point in device_functions\naddress: point.plc.address".into();
    assert!(offered(&list, ObjectClass::Function, true) && !offered(&list, ObjectClass::Function, false));
    assert!(offered(&list, ObjectClass::Device, false) && !offered(&list, ObjectClass::Page, true));
    list.deprecated = true;
    assert!(!offered(&list, ObjectClass::Device, false), "a deprecated property is not for new use");
}

#[test]
fn the_definitions_are_filtered_by_use_and_an_object_is_found_on_its_page() {
    let mut prj = openecraft_core::sample::demo_project();
    for key in ["user.used", "user.free"] {
        properties::define(&mut prj, PropDef { key: key.into(), name: key.into(), deprecated: key == "user.free", ..Default::default() }).unwrap();
    }
    let (page, symbol) = prj.pages.iter().enumerate().find_map(|(i, p)| Some((i, p.symbols.iter().find(|s| !s.tag.is_empty())?.clone()))).unwrap();
    properties::set(&mut prj, &Object::Device(symbol.tag.clone()), "user.used", "A").unwrap();
    let session = Session::new(prj, None);
    let ctx = egui::Context::default();
    let mut st = uses::UsesUi::default();
    let start = std::time::Instant::now();
    while st.count("user.used").is_none() {
        st.update(&session, 0, &ctx, 1.0);
        assert!(start.elapsed() < openecraft_base::timing::limit(std::time::Duration::from_secs(30)), "the job does not finish");
        std::thread::yield_now();
    }
    assert_eq!((st.count("user.used"), st.count("user.free"), st.count("device.speed")), (Some(1), Some(0), None));
    assert_eq!(st.unused(), ["user.free"]);
    let mut shown = |usage| {
        st.filter = usage;
        properties::all_defs(&session.prj).filter(|d| st.shows(d)).map(|d| d.key.clone()).collect::<Vec<_>>()
    };
    assert_eq!(shown(Some(uses::Usage::Used)), ["user.used"]);
    assert_eq!(shown(Some(uses::Usage::Unused)), ["user.free"]);
    assert_eq!(shown(Some(uses::Usage::Deprecated)), ["user.free"]);
    assert!(shown(None).len() > 2);
    assert_eq!(uses::place(&session.prj, &Object::Function(symbol.id)), Some((page, symbol.id)));
    assert_eq!(uses::place(&session.prj, &Object::Page(session.prj.pages[page].id)), Some((page, 0)));
    assert!(uses::place(&session.prj, &Object::Device(symbol.tag)).is_some());
    assert_eq!(uses::place(&session.prj, &Object::Project), None);
}
