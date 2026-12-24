#![allow(unused_imports)]
use openecraft_core::props::*;
// uses of the module
use openecraft_i18n::{tr, tr_const, tr_fmt};
use openecraft_core::geom::{p, P};
use openecraft_core::model::*;
use openecraft_core::properties;
use openecraft_core::symlib::Symbols;
use std::sync::OnceLock;
use openecraft_core::model::{default_anchor, is_left, migrate};
use openecraft_core::model::props::Scheme;

#[test]
fn unbound_core_marker_values_remain_individually_editable() {
    let mut prj=Project::default();
    prj.pages[0].symbols=vec![SymbolInst {id:10,values:[("function.cable_core[1]".into(),"BN".into())].into(),..Default::default()}];
    let object=properties::Object::Function(10);
    assert_eq!(function_property_text(&prj,10,"function.cable_core[1]"),"BN");
    properties::set(&mut prj,&object,"function.cable_core[1]","BU").unwrap();
    let reopened=Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(function_property_text(&reopened,10,"function.cable_core[1]"),"BU");
}

#[test]
fn cable_fields_and_placed_part_properties_follow_an_explicit_reference_with_a_custom_caption() {
    let mut prj=project();
    prj.parts.push(Part {number:"CABLE".into(),manufacturer:"Cable maker".into(),..Default::default()});
    prj.cables.push(Cable {id:80,tag:"-W1".into(),part:"CABLE".into(),cable_type:"Initial cable".into(),length:25.,..Default::default()});
    let mut symbol=prj.pages[0].symbols[0].clone();symbol.id=999;symbol.tag="Custom caption".into();
    symbol.values.insert("function.cable".into(),"-W1".into());
    assert_eq!(text(&prj,0,&symbol,&placed("cable.type")),"Initial cable");
    assert_eq!(symbol_property_text(&prj,0,&symbol,"cable.type"),"Initial cable");
    assert_eq!(text(&prj,0,&symbol,&placed("part.manufacturer")),"Cable maker");
    prj.cables[0].cable_type="Edited cable".into();
    assert_eq!(symbol_property_text(&prj,0,&symbol,"cable.type"),"Edited cable");
    symbol.values.insert("function.cable".into(),"-Missing".into());symbol.tag="-W1".into();
    assert_eq!(symbol_property_text(&prj,0,&symbol,"cable.type"),"");
    assert_eq!(text(&prj,0,&symbol,&placed("part.manufacturer")),"");
    symbol.values.remove("function.cable");
    assert_eq!(symbol_property_text(&prj,0,&symbol,"cable.type"),"Edited cable");
}

#[test]
fn shared_graphics_render_each_cable_context_and_update_after_inventory_edits() {
    use openecraft_core::symbols::{Anchor,BlockAlign,BlockRow,PropertyBlock,Prim,Func};
    let mut prj=Project::default();
    let block=PropertyBlock {rows:vec![BlockRow::Property("cable.type".into())],pos:p(10.,10.),step:p(0.,3.5),
        size:2.5,anchor:Anchor::Left,angle:0.,align:BlockAlign::Start,color:None};
    prj.symbols.push(openecraft_core::symlib::UserSymbol {key:"user:cable_context".into(),func:Func::Graphic,
        show_tag:false,prims:vec![Prim::PropertyBlock(block)],..Default::default()});
    for (id,tag,value) in [(20,"-W1","First cable"),(30,"-W2","Second cable")] {
        prj.cables.push(Cable {id,tag:tag.into(),cable_type:value.into(),..Default::default()});
        prj.pages[0].symbols.push(SymbolInst {id:id+1,sym:"user:cable_context".into(),pos:p(id as f32,20.),tag:"Caption".into(),
            values:std::collections::BTreeMap::from([("function.cable".into(),tag.into())]).into(),..Default::default()});
    }
    let before=openecraft_core::svg::page_svg_with(&prj, &openecraft_core::analysis::Analysis::build(&prj), 0);assert!(before.contains("First cable") && before.contains("Second cable"));
    prj.cables[0].cable_type="Edited cable".into();
    let saved=Project::from_json(&prj.to_json()).unwrap();let after=openecraft_core::svg::page_svg_with(&saved, &openecraft_core::analysis::Analysis::build(&saved), 0);
    assert!(after.contains("Edited cable") && after.contains("Second cable"));assert!(!after.contains("First cable"));
}

#[test]
fn property_blocks_follow_the_page_and_project_while_retaining_the_selected_function_part() {
    let mut prj=project();
    prj.sections.push(Section {id:100,number:"1".into(),..Default::default()});
    prj.pages[0].section=100;prj.pages[0].name="1.16".into();prj.pages[0].description="CPU".into();
    let mut second=Page::new(101,"1.17","Inputs",PageKind::Schematic);second.section=100;prj.pages.push(second);
    prj.pages.push(Page::new(102,"99","Outside",PageKind::Schematic));
    prj.parts.push(Part {number:"SECOND".into(),..Default::default()});
    prj.devices.get_mut("-K1").unwrap().parts.push(PartRef {number:"SECOND".into(),count:1,total:false, ..Default::default()});
    prj.pages[0].symbols[0].values.insert("function.part_number".into(),"SECOND".into());
    let symbol=&prj.pages[0].symbols[0];
    for (key,expected) in [("page.local_name","16"),("page.section_pages","2"),("page.description","CPU"),("part.number","SECOND")] {
        assert_eq!(symbol_property_text(&prj,0,symbol,key),expected,"{key}");
    }
    prj.pages[0].name="1.20".into();prj.info.name="Edited plant".into();
    let symbol=&prj.pages[0].symbols[0];
    assert_eq!(symbol_property_text(&prj,0,symbol,"page.local_name"),"20");
    assert_eq!(symbol_property_text(&prj,0,symbol,"project.name"),"Edited plant");
}

fn project() -> Project {
    let mut prj = Project::default();
    prj.parts.push(Part { number: "SIE.3RT2015".into(), type_number: "3RT2015-1BB41".into(), manufacturer: "Siemens".into(), ..Default::default() });
    prj.devices.insert(
        "-K1".into(),
        DeviceData { description: "Main contactor".into(), parts: vec![PartRef { number: "SIE.3RT2015".into(), count: 1, total:false, ..Default::default() }], ..Default::default() },
    );
    prj.pages[0].symbols.push(SymbolInst { id: 50, sym: "coil".into(), tag: "-K1".into(), pins: vec!["A1".into(), "A2".into()], ..Default::default() });
    prj
}

fn placed(key: &str) -> PlacedProp {
    PlacedProp { key: key.into(), ..Default::default() }
}

#[test]
fn texts_come_from_device_function_and_parts() {
    let prj = project();
    let s = &prj.pages[0].symbols[0];
    assert_eq!(text(&prj, 0, s, &placed("function.pins")), "A1 A2");
    assert_eq!(text(&prj, 0, s, &placed("device.description")), "Main contactor");
    assert_eq!(text(&prj, 0, s, &placed("device.parts")), "SIE.3RT2015");
    assert_eq!(text(&prj, 0, s, &placed("device.type_numbers")), "3RT2015-1BB41");
    assert_eq!(text(&prj, 0, s, &placed("part.manufacturer")), "Siemens");
    assert_eq!(text(&prj, 0, s, &placed("project.name")), "New project");
    assert_eq!(text(&prj, 0, s, &placed("unknown.key")), "");
    let named = PlacedProp { name: true, ..placed("device.description") };
    assert_eq!(text(&prj, 0, s, &named), "Device description: Main contactor");
}

#[test]
fn older_fixed_kinds_are_converted_to_keys() {
    let json = r#"{"sym":"coil","tag":"-K1","props":[{"kind":"PartNumber","offset":{"x":1.0,"y":2.0},"size":2.0},{"kind":"Structure"}]}"#;
    let mut s: SymbolInst = serde_json::from_str(json).unwrap();
    migrate(&mut s);
    assert_eq!(s.props[0].key, "device.parts");
    assert_eq!(s.props[1].key, "device.structure");
    let out = serde_json::to_string(&s).unwrap();
    assert!(!out.contains("\"kind\""), "{out}");
    for k in PropKind::ALL {
        assert!(openecraft_core::properties::valid_key(&Project::default(), k.key()).is_some(), "{k:?}");
    }
}

#[test]
fn added_properties_stack_downwards() {
    let symbols = Symbols::default();
    let mut s = SymbolInst { sym: "coil".into(), ..Default::default() };
    add(&symbols, &mut s, "device.description");
    add(&symbols, &mut s, "device.parts");
    assert_eq!(s.props[0].offset, reference(&symbols, &s));
    assert!((s.props[1].offset.y - s.props[0].offset.y - 2.8).abs() < 1e-4);
}

#[test]
fn schemes_are_captured_applied_and_updated() {
    let mut prj = project();
    let symbols = prj.symbol_table();
    let mut s = prj.pages[0].symbols[0].clone();
    add(&symbols, &mut s, "device.description");
    add(&symbols, &mut s, "device.rated_voltage");
    s.props[1].name = true;
    let scheme = capture(&symbols, &s, "Mine");
    assert_eq!(scheme.entries[0].offset, p(0.0, 0.0));
    define_scheme(&mut prj, scheme).unwrap();
    assert!(define_scheme(&mut prj, Scheme { name: "Part data".into(), ..Default::default() }).is_err());
    assert!(define_scheme(&mut prj, Scheme { name: "Bad".into(), entries: vec![placed("nope")], ..Default::default() }).is_err());

    // Another symbol at another place gets the same arrangement relative to it.
    prj.pages[0].symbols.push(SymbolInst { id: 51, sym: "coil".into(), tag: "-K2".into(), pos: p(100.0, 40.0), ..Default::default() });
    assert_eq!(apply_to(&mut prj, "Mine", &[51]).unwrap(), 1);
    let t = &prj.pages[0].symbols[1];
    assert_eq!(t.scheme, id(&prj, "Mine"));
    assert_eq!(t.props.len(), 2);
    assert!(t.props[1].name);
    assert_eq!(t.props[0].offset, reference(&symbols, t));

    // Changing the scheme updates every symbol using it.
    let mut changed = scheme_of(&prj, "Mine");
    changed.entries.push(placed("device.parts"));
    define_scheme(&mut prj, changed).unwrap();
    assert_eq!(reapply(&mut prj, "Mine"), 1);
    assert_eq!(prj.pages[0].symbols[1].props.len(), 3);
    remove_scheme(&mut prj, "Mine");
    assert!(prj.pages[0].symbols[1].scheme.is_empty());
    assert!(apply_to(&mut prj, "Mine", &[51]).is_err());
}

#[test]
fn a_text_changed_at_a_symbol_is_kept_on_a_save_until_its_scheme_is_removed() {
    use openecraft_core::model::options::{Item, Parked};
    let read = |prj: &Project| Project::from_json(&prj.to_json()).unwrap();
    let mut prj = Project::default();
    define_scheme(&mut prj, Scheme { name: "Mine".into(), entries: vec![placed("device.description")], ..Default::default() }).unwrap();
    prj.pages[0].symbols.push(SymbolInst { id: 51, sym: "coil".into(), ..Default::default() });
    assert_eq!(apply_to(&mut prj, "Mine", &[51]).unwrap(), 1);
    assert!(!read(&prj).pages[0].symbols[0].props[0].local);
    prj.pages[0].symbols[0].props[0].local = true;
    assert!(read(&prj).pages[0].symbols[0].props[0].local);
    // Also where it is kept beside the pages.
    let page = prj.pages[0].clone();
    let mut off = Project::default();
    off.model_options.hold(vec![Parked { page: page.id, index: 0, item: Item::Symbol(Box::new(page.symbols[0].clone())), order: Vec::new() }]);
    let kept = |prj: &Project| prj.switched_off().any(|item| item.symbols().iter().any(|s| s.props[0].local));
    assert!(kept(&off) && kept(&Project::read_json(&off.to_json()).unwrap()));
    let mut revision = Project::default();
    revision.revisions.push(openecraft_core::revision::Revision { pages: openecraft_core::revision::Snapshot(std::sync::Arc::new(vec![page].into())), ..Default::default() });
    assert!(read(&revision).revisions[0].pages.0[0].symbols[0].props[0].local);
    // Without its scheme there is nothing to keep the text from.
    remove_scheme(&mut prj, "Mine");
    let s = &prj.pages[0].symbols[0];
    assert!(s.scheme.is_empty() && s.props.len() == 1 && !s.props[0].local);
}

fn scheme_of(prj: &Project, name: &str) -> Scheme {
    scheme(prj, name).cloned().unwrap()
}

#[test]
fn builtin_schemes_use_defined_properties() {
    let prj = Project::default();
    for s in builtin_schemes() {
        assert!(!s.title().is_empty());
        for e in &s.entries {
            assert!(openecraft_core::properties::valid_key(&prj, &e.key).is_some(), "{}: {}", s.name, e.key);
        }
    }
}

fn id(prj: &Project, name: &str) -> String {
    prj.library_id(KIND, name)
}

fn arrangement(name: &str) -> Scheme {
    Scheme {
        name: name.into(),
        entries: vec![PlacedProp { key: "device.description".into(), offset: p(1.0, 2.0), ..Default::default() }],
        pin_labels: Some(ArrangedText { size: 3.0, ..Default::default() }),
        contact_image: Some(ArrangedText { offset: p(5.0, 0.0), text: PropText { bold: true, ..Default::default() }, ..Default::default() }),
        ..Default::default()
    }
}

#[test]
fn an_arrangement_goes_through_a_library_file_with_its_entries_and_defaults() {
    let mut prj = project();
    define_scheme(&mut prj, arrangement("Contactor")).unwrap();
    set_default(&mut prj, "coil", "Contactor").unwrap();
    let lib = properties::Library { schemes: prj.property_db.schemes.clone(), symbol_schemes: prj.property_db.symbol_schemes.clone(), ..Default::default() };
    let back = properties::Library::from_json(&lib.to_json()).unwrap();
    assert_eq!(back, lib);
    let mut other = project();
    assert_eq!(properties::merge_library(&mut other, back), 2);
    assert_eq!(other.property_db.schemes, prj.property_db.schemes);
    assert_eq!(other.property_db.symbol_schemes.get("coil"), Some(&id(&other, "Contactor")));
    // A library file of an older version has neither the entries nor the defaults.
    let old = properties::Library::from_json(r#"{"schemes":[{"name":"Old","entries":[]}]}"#).unwrap();
    assert!(old.symbol_schemes.is_empty() && old.schemes[0].pin_labels.is_none() && old.schemes[0].contact_image.is_none());
    assert!(!old.to_json().contains("pin_labels"));
    let reopened = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(reopened.property_db, prj.property_db);
}

#[test]
fn a_new_symbol_gets_the_default_arrangement_of_its_variant_or_function_definition() {
    use openecraft_core::ops::{new_symbol, PlaceCtx};
    let mut prj = project();
    define_scheme(&mut prj, arrangement("Contactor")).unwrap();
    define_scheme(&mut prj, Scheme { name: "Plain".into(), entries: vec![placed("device.parts")], ..Default::default() }).unwrap();
    let def = prj.symbol("coil").unwrap();
    let place = |prj: &mut Project| new_symbol(prj, 0, &PlaceCtx::default(), &def, p(40.0, 40.0), 0, false);
    let none = place(&mut prj);
    assert!(none.props.is_empty() && none.scheme.is_empty());

    // The function definition of the symbol decides first ...
    openecraft_core::functions::define(&mut prj, openecraft_core::functions::FunctionDef { key: "coil_fn".into(), name: "Coil".into(), symbol: "coil".into(), scheme: "Plain".into(), ..Default::default() }).unwrap();
    let s = place(&mut prj);
    assert_eq!((s.scheme.clone(), s.props.iter().map(|e| e.key.as_str()).collect::<Vec<_>>()), (id(&prj, "Plain"), vec!["device.parts"]));

    // ... the default of the symbol variant wins over it.
    set_default(&mut prj, "coil", "Contactor").unwrap();
    let s = place(&mut prj);
    assert_eq!(s.scheme, id(&prj, "Contactor"));
    assert_eq!(s.props.len(), 1);
    assert_eq!(s.pin_text.as_ref().map(|a| a.size), Some(3.0));
    assert!(s.contact_text.is_some());

    // A symbol with a scheme of its own keeps it.
    let mut own = SymbolInst { sym: "coil".into(), scheme: "Plain".into(), ..Default::default() };
    assert!(!properties::apply_default_scheme(&prj, &mut own) && own.props.is_empty());

    assert!(set_default(&mut prj, "coil", "Missing").is_err());
    assert!(set_default(&mut prj, "nothing", "Plain").is_err());
    set_default(&mut prj, "coil", "").unwrap();
    assert!(prj.property_db.symbol_schemes.is_empty());
}

#[test]
fn many_schemes_are_edited_together_and_placed_again_all_or_none() {
    let mut prj = project();
    for n in ["A", "B"] {
        define_scheme(&mut prj, arrangement(n)).unwrap();
    }
    apply_to(&mut prj, "A", &[50]).unwrap();
    let before = prj.clone();
    // A failing edit leaves every scheme as it was.
    let mut seen = 0;
    let failed = edit_many(&mut prj, &[], |s| {
        seen += 1;
        s.entries[0].text.bold = true;
        if s.name == "B" { Err("no".into()) } else { Ok(true) }
    });
    assert!(failed.is_err() && seen == 2);
    assert_eq!(prj, before);
    assert!(edit_many(&mut prj, &["Missing".into()], |_| Ok(true)).is_err());
    assert!(edit_many(&mut prj, &["Description".into()], |_| Ok(true)).is_err(), "built-in schemes stay");

    let (changed, symbols) = edit_many(&mut prj, &[], |s| {
        s.entries[0].text.bold = true;
        Ok(true)
    })
    .unwrap();
    assert_eq!((changed, symbols), (vec!["A".to_string(), "B".to_string()], 1));
    assert!(prj.pages[0].symbols[0].props[0].text.bold, "the symbol using A is placed again");
    assert!(prj.property_db.schemes.iter().all(|s| s.entries[0].text.bold));
    let (changed, _) = edit_many(&mut prj, &["B".into()], |s| Ok(s.name == "A")).unwrap();
    assert!(changed.is_empty());
}

#[test]
fn schemes_nothing_uses_are_listed() {
    let mut prj = project();
    for n in ["Used", "Variant", "Function", "Unused"] {
        define_scheme(&mut prj, arrangement(n)).unwrap();
    }
    apply_to(&mut prj, "Used", &[50]).unwrap();
    set_default(&mut prj, "no", "Variant").unwrap();
    prj.property_db.functions.push(openecraft_core::functions::FunctionDef { key: "mine".into(), scheme: "Function".into(), ..Default::default() });
    assert_eq!(unused_schemes(&prj).iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Unused"]);
    remove_scheme(&mut prj, "Unused");
    assert!(unused_schemes(&prj).is_empty());
}

#[test]
fn a_library_merge_keeps_the_default_arrangements_the_project_chose() {
    let mut prj = project();
    define_scheme(&mut prj, arrangement("Mine")).unwrap();
    set_default(&mut prj, "coil", "Mine").unwrap();
    let lib = properties::Library {
        schemes: vec![arrangement("Theirs")],
        symbol_schemes: [("coil", "Theirs"), ("no", "Theirs"), ("nc", "Missing")].into_iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
        ..Default::default()
    };
    // The scheme and the default of the variant that had none; not the default of "coil",
    // not one naming a scheme that does not exist.
    assert_eq!(properties::merge_library(&mut prj, lib), 2);
    assert_eq!(prj.property_db.symbol_schemes.get("coil"), Some(&id(&prj, "Mine")));
    assert_eq!(prj.property_db.symbol_schemes.get("no").map(String::as_str), Some("Theirs"));
    assert!(!prj.property_db.symbol_schemes.contains_key("nc"));
}

#[test]
fn removing_a_scheme_removes_the_defaults_naming_it() {
    use openecraft_core::ops::{new_symbol, PlaceCtx};
    let mut prj = project();
    define_scheme(&mut prj, arrangement("Contactor")).unwrap();
    define_scheme(&mut prj, Scheme { name: "Plain".into(), entries: vec![placed("device.parts")], ..Default::default() }).unwrap();
    openecraft_core::functions::define(&mut prj, openecraft_core::functions::FunctionDef { key: "coil_fn".into(), name: "Coil".into(), symbol: "coil".into(), scheme: "Plain".into(), ..Default::default() }).unwrap();
    set_default(&mut prj, "coil", "Contactor").unwrap();
    remove_scheme(&mut prj, "Contactor");
    assert!(prj.property_db.symbol_schemes.is_empty());
    // The function definition decides again; a new scheme of the old name is no default.
    assert_eq!(properties::default_scheme(&prj, "coil").map(|s| s.name.as_str()), Some("Plain"));
    define_scheme(&mut prj, arrangement("Contactor")).unwrap();
    assert_eq!(properties::default_scheme(&prj, "coil").map(|s| s.name.as_str()), Some("Plain"));
    remove_scheme(&mut prj, "Plain");
    assert!(properties::default_scheme(&prj, "coil").is_none());
    let def = prj.symbol("coil").unwrap();
    assert!(new_symbol(&mut prj, 0, &PlaceCtx::default(), &def, p(40.0, 40.0), 0, false).scheme.is_empty());
}

#[test]
fn the_default_of_a_scaled_symbol_is_the_one_of_its_library_key() {
    let mut prj = project();
    define_scheme(&mut prj, arrangement("Contactor")).unwrap();
    prj.symbols.push(openecraft_core::symlib::UserSymbol { key: "user:x".into(), ..Default::default() });
    set_default(&mut prj, "user:x@0.5", "Contactor").unwrap();
    assert!(prj.property_db.symbol_schemes.contains_key("user:x"));
    assert_eq!(properties::default_scheme(&prj, "user:x").map(|s| s.name.as_str()), Some("Contactor"));
    let mut scaled = SymbolInst { sym: "user:x@0.5".into(), ..Default::default() };
    assert!(properties::apply_default_scheme(&prj, &mut scaled));
    assert_eq!(scaled.scheme, id(&prj, "Contactor"));
}

#[test]
fn taking_the_settings_of_a_placed_property_copies_size_and_alignment() {
    let mut scheme = Scheme { name: "S".into(), entries: vec![placed("device.parts"), placed("device.description")], ..Default::default() };
    let from = PlacedProp { key: "device.parts".into(), size: 5.0, anchor: openecraft_core::symbols::Anchor::Right, offset: p(9.0, 9.0), text: PropText { bold: true, ..Default::default() }, ..Default::default() };
    assert!(take_settings(&mut scheme, &from));
    let e = &scheme.entries[0];
    assert_eq!((e.size, e.anchor, e.text.bold), (5.0, openecraft_core::symbols::Anchor::Right, true));
    assert_ne!(e.offset, from.offset, "the place stays");
    assert_eq!(scheme.entries[1], placed("device.description"));
    assert!(!take_settings(&mut scheme, &from));
}

#[test]
fn an_arrangement_is_chosen_first_by_the_symbol_then_by_the_variant_then_by_the_function_definition() {
    let mut prj = project();
    for n in ["Own", "Variant", "Function"] {
        define_scheme(&mut prj, Scheme { name: n.into(), entries: vec![placed("device.parts")], ..Default::default() }).unwrap();
    }
    let function = id(&prj, "Function");
    openecraft_core::functions::define(&mut prj, openecraft_core::functions::FunctionDef { key: "coil_fn".into(), name: "Coil".into(), symbol: "coil".into(), scheme: function, ..Default::default() }).unwrap();
    let chosen = |prj: &Project, s: &SymbolInst| {
        let mut s = s.clone();
        properties::apply_default_scheme(prj, &mut s);
        scheme(prj, &s.scheme).map(|x| x.name.clone())
    };
    let new = SymbolInst { sym: "coil".into(), ..Default::default() };
    assert_eq!(chosen(&prj, &new).as_deref(), Some("Function"));
    set_default(&mut prj, "coil", "Variant").unwrap();
    assert_eq!(chosen(&prj, &new).as_deref(), Some("Variant"));
    let own = SymbolInst { scheme: id(&prj, "Own"), ..new.clone() };
    assert_eq!(chosen(&prj, &own).as_deref(), Some("Own"));
    // Without any: no arrangement, the symbol shows nothing.
    let bare = SymbolInst { sym: "no".into(), ..Default::default() };
    assert_eq!(chosen(&prj, &bare), None);
    // A built-in arrangement has an ID of its own too.
    set_default(&mut prj, "no", "Description").unwrap();
    assert_eq!(prj.property_db.symbol_schemes["no"], Project::derived_library_id(KIND, "Description"));
    assert_eq!(chosen(&prj, &bare).as_deref(), Some("Description"));
}

#[test]
fn renaming_an_arrangement_keeps_every_reference_also_the_names_of_older_files() {
    let mut prj = project();
    define_scheme(&mut prj, arrangement("Contactor")).unwrap();
    apply_to(&mut prj, "Contactor", &[50]).unwrap();
    set_default(&mut prj, "coil", "Contactor").unwrap();
    let was = id(&prj, "Contactor");
    // An older file names it: a function definition and a second symbol.
    prj.property_db.functions.push(openecraft_core::functions::FunctionDef { key: "mine".into(), symbol: "coil".into(), scheme: "Contactor".into(), ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 51, sym: "coil".into(), scheme: "Contactor".into(), ..Default::default() });
    assert_eq!(scheme(&prj, "Contactor").unwrap().name, "Contactor", "a name still resolves");
    assert_eq!(prj.scheme_usage()["Contactor"], 2);
    let svg = openecraft_analysis::page_svg(&prj, 0);

    let before = prj.clone();
    rename_scheme(&mut prj, "Contactor", " Relay ").unwrap();
    prj.sync_library_ids(&before);
    assert_eq!(id(&prj, "Relay"), was);
    assert!(prj.pages[0].symbols.iter().all(|s| s.scheme == was));
    assert_eq!(prj.property_db.symbol_schemes["coil"], was);
    assert_eq!(prj.property_db.functions.last().unwrap().scheme, was);
    assert_eq!(scheme(&prj, &was).unwrap().name, "Relay");
    assert_eq!(properties::default_scheme(&prj, "coil").unwrap().name, "Relay");
    assert_eq!(prj.scheme_usage()["Relay"], 2);
    assert_eq!(reapply(&mut prj.clone(), "Relay"), 2);
    assert!(unused_schemes(&prj).is_empty());
    assert_eq!(openecraft_analysis::page_svg(&prj, 0), svg, "the drawing does not change");

    // A new arrangement of the old name is another one.
    let renamed = prj.clone();
    define_scheme(&mut prj, arrangement("Contactor")).unwrap();
    prj.sync_library_ids(&renamed);
    assert_ne!(id(&prj, "Contactor"), was);
    assert_eq!(id(&prj, "Relay"), was);
    assert_eq!(scheme(&prj, &was).unwrap().name, "Relay");

    assert!(rename_scheme(&mut prj, "Relay", "Contactor").is_err(), "taken");
    assert!(rename_scheme(&mut prj, "Relay", "Description").is_err(), "built-in");
    assert!(rename_scheme(&mut prj, "Relay", " ").is_err());
    assert!(rename_scheme(&mut prj, "Description", "Mine").is_err(), "a built-in one stays");
    assert!(rename_scheme(&mut prj, "Missing", "Mine").is_err());
}

#[test]
fn a_project_saved_with_ids_reads_them_back() {
    let mut prj = project();
    define_scheme(&mut prj, arrangement("Contactor")).unwrap();
    apply_to(&mut prj, "Contactor", &[50]).unwrap();
    rename_scheme(&mut prj, "Contactor", "Relay").unwrap();
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(scheme(&back, &back.pages[0].symbols[0].scheme).map(|s| s.name.as_str()), Some("Relay"));
}

#[test]
fn an_exported_library_names_its_arrangements_so_that_another_project_keeps_a_renamed_one() {
    let mut prj = project();
    define_scheme(&mut prj, arrangement("Contactor")).unwrap();
    rename_scheme(&mut prj, "Contactor", "Relay").unwrap();
    let relay = id(&prj, "Relay");
    assert_ne!(relay, Project::derived_library_id(KIND, "Relay"), "the ID of its old name");
    set_default(&mut prj, "coil", "Relay").unwrap();
    prj.property_db.functions.push(openecraft_core::functions::FunctionDef { key: "mine".into(), symbol: "coil".into(), scheme: relay.clone(), ..Default::default() });
    let lib = library_for_export(&prj);
    assert_eq!(lib.symbol_schemes["coil"], "Relay");
    assert_eq!(lib.functions.last().unwrap().scheme, "Relay");
    let mut other = project();
    properties::merge_library(&mut other, properties::Library::from_json(&lib.to_json()).unwrap());
    assert_eq!(properties::default_scheme(&other, "coil").map(|s| s.name.as_str()), Some("Relay"));
    let mine = other.property_db.functions.iter().find(|d| d.key == "mine").unwrap();
    assert_eq!(scheme(&other, &mine.scheme).map(|s| s.name.as_str()), Some("Relay"));

    // The rows to pick from are keyed by the ID references hold; a name of an older file resolves to it.
    assert!(choices(&prj).iter().any(|(r, _)| *r == relay));
    assert_eq!(id_of(&prj, "Relay").as_deref(), Some(relay.as_str()));
    assert_eq!(id_of(&prj, &relay).as_deref(), Some(relay.as_str()));
    assert_eq!(id_of(&prj, "Missing"), None);
}
