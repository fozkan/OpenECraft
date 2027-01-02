use openecraft_core::macros::*;
// uses of the module
use openecraft_core::model::*;
use openecraft_core::ops;
use std::collections::{BTreeMap, BTreeSet};
use openecraft_core::geom::p;
use openecraft_core::sample::demo_project;

#[test]
fn portable_definition_parameters_fill_visible_text_and_defaults_without_touching_source_identity() {
    let m:Macro=serde_json::from_value(serde_json::json!({"clip":{
        "symbols":[{"id":1,"sym":"user:{IDENTITY}","tag":"-X{UNIT}","pins":["{PIN}"]}],
        "symbol_defs":[{"key":"user:{IDENTITY}","letter":"X{UNIT}","default_label":"{LABEL}",
            "default_function_text":"{LOAD}","default_values":{"function.part_number":"{ARTICLE}"},
            "pins":[{"label":"{PIN}"}],"source_data":{"xml":"{SOURCE}"},
            "prims":[{"Text":{"pos":{"x":0,"y":0},"text":"For {LOAD}","size":2,"anchor":"Left"}},
                {"PropertyBlock":{"rows":[{"Text":"{NOTE}"},{"Property":"{PROPERTY_KEY}"}],
                    "pos":{"x":0,"y":0},"step":{"x":0,"y":2},"size":2,"anchor":"Left","angle":0,"align":"Start"}}]}]
    }})).unwrap();
    assert_eq!(m.placeholders(),["ARTICLE","LABEL","LOAD","NOTE","PIN","UNIT"]);
    let values=BTreeMap::from([("UNIT".into(),"7".into()),("LOAD".into(),"Pump".into()),("PIN".into(),"13".into()),
        ("LABEL".into(),"Terminal".into()),("ARTICLE".into(),"A1".into()),("NOTE".into(),"Spare".into())]);
    let clip=m.resolve(&values);let definition=&clip.symbol_defs[0];
    assert_eq!(definition.letter,"X7");assert_eq!(definition.default_label,"Terminal");
    assert_eq!(definition.default_function_text,"Pump");assert_eq!(definition.default_values["function.part_number"],"A1");
    assert_eq!(definition.pins[0].label,"13");assert_eq!(clip.symbols[0].pins[0],"13");
    assert_eq!(definition.key,"user:{IDENTITY}");assert_eq!(definition.source_data.as_ref().unwrap()["xml"],"{SOURCE}");
    let openecraft_core::symbols::Prim::Text {text,..}=&definition.prims[0] else {panic!()};assert_eq!(text,"For Pump");
    let openecraft_core::symbols::Prim::PropertyBlock(block)=&definition.prims[1] else {panic!()};
    assert_eq!(block.rows,[openecraft_core::symbols::BlockRow::Text("Spare".into()),openecraft_core::symbols::BlockRow::Property("{PROPERTY_KEY}".into())]);
    let mut project=Project::default();let ids=ops::paste(&mut project,0,&clip,p(10.,10.));
    let symbol=project.pages[0].symbols.iter().find(|s|ids.contains(&s.id)).unwrap();
    let installed=project.symbols.iter().find(|d|d.key==symbol.sym).unwrap();
    assert_eq!(installed.default_function_text,"Pump");assert_eq!(installed.pins[0].label,"13");
    assert_eq!(m.clip.symbol_defs[0].default_function_text,"{LOAD}");
}

#[test]
fn portable_cable_placeholders_resolve_inventory_and_all_references_together() {
    let m:Macro=serde_json::from_value(serde_json::json!({"clip":{
        "cables":[{"tag":"-W{UNIT}","part":"{ARTICLE}","cores":"{CORE}","values":{"cable.note":"{NOTE}"}}],
        "wires":[{"cable":"-W{UNIT}","core":"{CORE}"}],
        "conn_defs":[{"cable":"-W{UNIT}","core":"{CORE}"}],
        "cable_defs":[{"cable":"-W{UNIT}"}]
    }})).unwrap();
    assert_eq!(m.placeholders(),["ARTICLE","CORE","NOTE","UNIT"]);
    let clip=m.resolve(&BTreeMap::from([("UNIT".into(),"3".into()),("CORE".into(),"BN".into()),("ARTICLE".into(),"C1".into())]));
    assert_eq!(clip.cables[0].tag,"-W3");assert_eq!(clip.cables[0].part,"C1");assert_eq!(clip.cables[0].values["cable.note"],"{NOTE}");
    assert_eq!(clip.wires[0].cable,clip.cables[0].tag);assert_eq!(clip.wires[0].core,clip.cables[0].cores);
    assert_eq!(clip.conn_defs[0].cable,"-W3");assert_eq!(clip.cable_defs[0].cable,"-W3");
}

#[test]
fn portable_device_properties_and_owner_placeholders_resolve_with_tags() {
    let m:Macro=serde_json::from_value(serde_json::json!({"clip":{"devices":{
        "-K{UNIT}":{"values":{"device.rated_power":"{POWER}","device.material_owner":"-X{OWNER}"}}
    }}})).unwrap();
    assert_eq!(m.placeholders(),["OWNER","POWER","UNIT"]);
    let clip=m.resolve(&BTreeMap::from([("UNIT".into(),"3".into()),("OWNER".into(),"9".into()),("POWER".into(),"7.5".into())]));
    assert_eq!(clip.devices["-K3"].values["device.material_owner"],"-X9");
    assert_eq!(clip.devices["-K3"].values["device.rated_power"],"7.5");
}

#[test]
fn function_part_references_resolve_and_survive_merging_terminal_parts() {
    let m: Macro = serde_json::from_value(serde_json::json!({"clip":{
        "symbols":[{"sym":"term","tag":"-X1","label":"2","values":{"function.part_number":"{ARTICLE}","function.manufacturer":"{MAKER}"}}],
        "devices":{"-X1":{"parts":[{"number":"{ARTICLE}","count":1}]}},
        "parts":[{"number":"{ARTICLE}"}]
    }})).unwrap();
    assert_eq!(m.placeholders(), ["ARTICLE", "MAKER"]);
    let clip = m.resolve(&BTreeMap::from([("ARTICLE".into(), "A123".into()), ("MAKER".into(), "Vendor".into())]));
    let mut prj = Project::default();
    prj.devices.entry("-X1".into()).or_default().parts.push(openecraft_core::model::PartRef { number: "EXISTING".into(), count: 1, total:false, ..Default::default() });
    let ids = ops::paste(&mut prj, 0, &clip, p(40., 40.));
    let id = *ids.iter().find(|id| prj.pages[0].symbols.iter().any(|s| s.id == **id)).unwrap();
    let function = openecraft_core::properties::Object::Function(id);
    assert_eq!(openecraft_core::properties::get(&prj, &function, "part.number"), "A123");
    assert_eq!(openecraft_core::properties::get(&prj, &function, "function.part_index"), "2");
    assert_eq!(openecraft_core::properties::get(&prj, &function, "function.manufacturer"), "Vendor");
}

#[test]
fn portable_device_and_catalog_placeholders_resolve_together() {
    let m: Macro = serde_json::from_value(serde_json::json!({
        "clip": {
            "devices": {"-K{UNIT}": {"description": "{LOAD}", "parts": [{"number": "{ARTICLE}", "quantity": 1}]}},
            "parts": [{"number": "{ARTICLE}", "description": "{LOAD}", "descriptions": {"de": "{LOAD} de"}}]
        }
    })).unwrap();
    assert_eq!(m.placeholders(), ["ARTICLE", "LOAD", "UNIT"]);
    let clip = m.resolve(&BTreeMap::from([
        ("UNIT".into(), "7".into()), ("LOAD".into(), "Pump".into()), ("ARTICLE".into(), "A123".into()),
    ]));
    assert_eq!(clip.devices["-K7"].parts[0].number, "A123");
    assert_eq!(clip.devices["-K7"].description, "Pump");
    assert_eq!((clip.parts[0].number.as_str(), clip.parts[0].description.as_str()), ("A123", "Pump"));
    assert_eq!(clip.parts[0].descriptions["de"], "Pump de");
}

/// Window macro of the motor feeder on page 2 with placeholders.
fn motor_macro(prj: &Project) -> Macro {
    let page = &prj.pages[1];
    let sel: BTreeSet<u64> = page.symbols.iter().filter(|s| ["-Q1", "-K1", "-M1"].contains(&s.tag.as_str())).map(|s| s.id).collect();
    let mut m = from_selection(page, &sel, "DOL starter");
    for s in &mut m.clip.symbols {
        if s.tag == "-M1" {
            s.function_text = "{MOTOR}\n{POWER}".into();
        }
    }
    m.value_sets.push(ValueSet { name: "Pump".into(), values: BTreeMap::from([("MOTOR".into(), "Pump".into()), ("POWER".into(), "1.5 kW".into())]) });
    m
}

#[test]
fn placeholders_are_found_and_filled() {
    let prj = demo_project();
    let m = motor_macro(&prj);
    assert_eq!(m.placeholders(), vec!["MOTOR".to_string(), "POWER".to_string()]);
    let clip = m.resolve(&m.value_sets[0].values);
    let motor = clip.symbols.iter().find(|s| s.tag == "-M1").unwrap();
    assert_eq!(motor.function_text, "Pump\n1.5 kW");
    // Unknown placeholders stay; braces without a name are not placeholders.
    let mut set = BTreeSet::new();
    scan("{A} {} {not valid!} {B_2}", &mut set);
    assert_eq!(set.into_iter().collect::<Vec<_>>(), ["A", "B_2"]);
    assert_eq!(fill("{A}-{C}", &BTreeMap::from([("A".into(), "x".into())])), "x-{C}");
}

#[test]
fn inserted_window_macros_get_new_tags() {
    let mut prj = demo_project();
    let m = motor_macro(&prj);
    let clip = m.resolve(&m.value_sets[0].values);
    let ids = ops::paste(&mut prj, 1, &clip, p(240.0, 150.0));
    let tags: BTreeSet<String> = prj.pages[1].symbols.iter().filter(|s| ids.contains(&s.id)).map(|s| s.tag.clone()).collect();
    assert_eq!(tags, BTreeSet::from(["-K2".to_string(), "-M2".to_string(), "-Q2".to_string()]));
}

#[test]
fn page_macros_create_a_page() {
    let mut prj = demo_project();
    prj.pages[2].function = "CONV".into();
    let mut m = from_page(&prj.pages[2], "Control circuit");
    m.page_description = "Control {NAME}".into();
    assert_eq!(m.kind, MacroKind::Page);
    let pages = prj.pages.len();
    let at = insert_page(&mut prj, 3, &m, &BTreeMap::from([("NAME".into(), "pump".into())])).unwrap();
    assert_eq!((at, prj.pages.len()), (4, pages + 1));
    let new = &prj.pages[at];
    assert_eq!((new.description.as_str(), new.function.as_str(), new.name.as_str()), ("Control pump", "CONV", "9"));
    assert_eq!(new.symbols.len(), prj.pages[2].symbols.len());
    // Same positions as on the source page.
    let pos = |pg: &Page| pg.symbols.iter().map(|s| (s.pos.x as i32, s.pos.y as i32)).collect::<Vec<_>>();
    assert_eq!(pos(new), pos(&prj.pages[2]));
}

#[test]
fn a_page_macro_with_a_single_line_drawing_becomes_an_overview_page_after_one() {
    let mut prj = demo_project();
    let m = {
        let mut m = from_page(&prj.pages[2], "Motor");
        let mut single = from_page(&prj.pages[3], "single").clip;
        single.symbols.truncate(1);
        assert!(!m.set_representation(MacroRepresentation { kind: SINGLE_LINE.into(), clip: single, ..Default::default() }).unwrap());
        m
    };
    let single = m.representations[0].clip.symbols.len();
    assert_ne!(single, m.clip.symbols.len());
    prj.pages[0].kind = PageKind::Overview;
    let at = insert_page(&mut prj, 0, &m, &BTreeMap::new()).unwrap();
    assert_eq!((prj.pages[at].kind, prj.pages[at].symbols.len()), (PageKind::Overview, single));
    // After a schematic page the macro's own multi-line drawing makes a schematic page.
    let last = prj.pages.len() - 1;
    prj.pages[last].kind = PageKind::Schematic;
    let at = insert_page(&mut prj, last, &m, &BTreeMap::new()).unwrap();
    assert_eq!((prj.pages[at].kind, prj.pages[at].symbols.len()), (PageKind::Schematic, m.clip.symbols.len()));
    // A macro whose own drawing is single-line makes an overview page after any page.
    let own = Macro { representation: SINGLE_LINE.into(), representations: Vec::new(), ..m.clone() };
    let at = insert_page(&mut prj, at, &own, &BTreeMap::new()).unwrap();
    assert_eq!(prj.pages[at].kind, PageKind::Overview);
    // Without a single-line drawing a page macro stays a schematic page after an overview page.
    let plain = from_page(&prj.pages[2], "Plain");
    let at = insert_page(&mut prj, 0, &plain, &BTreeMap::new()).unwrap();
    assert_eq!(prj.pages[at].kind, PageKind::Schematic);
    // A generated page goes behind the last page and stays a schematic page, also after an overview page.
    let last = prj.pages.len() - 1;
    prj.pages[last].kind = PageKind::Overview;
    let at = append_page(&mut prj, &m, &BTreeMap::new()).unwrap();
    assert_eq!((at, prj.pages[at].kind, prj.pages[at].symbols.len()), (last + 1, PageKind::Schematic, m.clip.symbols.len()));
}

#[test]
fn library_upsert_and_merge() {
    let prj = demo_project();
    let mut lib = MacroLibrary::default();
    lib.upsert(motor_macro(&prj));
    let mut changed = motor_macro(&prj);
    changed.description = "new".into();
    lib.upsert(changed);
    assert_eq!(lib.macros.len(), 1);
    assert_eq!(lib.macros[0].description, "new");
    let other = MacroLibrary { macros: vec![from_page(&prj.pages[3], "PLC page")], ..Default::default() };
    assert_eq!(lib.merge(other), 1);
    let json = serde_json::to_string(&lib).unwrap();
    assert_eq!(serde_json::from_str::<MacroLibrary>(&json).unwrap(), lib);
}

#[test]
fn an_imported_library_brings_its_order_and_leaves_that_of_this_one() {
    let order = |all: &[(&str, &str)]| all.iter().map(|(n, k)| (n.to_string(), k.to_string())).collect::<BTreeMap<_, _>>();
    let file = MacroLibrary { order: order(&[("Motors", "a"), ("Lights", "b")]), ..Default::default() };
    let mut lib = MacroLibrary::default();
    lib.merge(file.clone());
    assert_eq!(lib.order, file.order);
    lib.order = order(&[("Motors", "c")]);
    lib.merge(file);
    assert_eq!(lib.order, order(&[("Motors", "c"), ("Lights", "b")]));
}

#[test]
fn library_files_hold_one_or_many_macros() {
    let m = Macro { name: "Motor".into(), ..Default::default() };
    let lib = MacroLibrary { macros: vec![m.clone()], ..Default::default() };
    assert_eq!(MacroLibrary::from_json(&serde_json::to_string(&lib).unwrap()).unwrap(), lib);
    assert_eq!(MacroLibrary::from_json(&serde_json::to_string(&m).unwrap()).unwrap(), lib);
    assert!(MacroLibrary::from_json("42").is_err());
}

#[test]
fn variants_are_saved_and_chosen() {
    let prj = demo_project();
    let mut lib = MacroLibrary::default();
    let dol = motor_macro(&prj);
    assert!(!lib.upsert_variant(dol.clone(), ""));
    let mut sd = from_selection(&prj.pages[1], &BTreeSet::new(), "DOL starter");
    sd.description = "Star-delta".into();
    assert!(!lib.upsert_variant(sd, "B"));
    let m = lib.get("DOL starter").unwrap();
    assert_eq!(m.variant_names(), ["A", "B"]);
    assert_eq!(m.with_variant("A").unwrap().clip, dol.clip);
    let b = m.with_variant("B").unwrap();
    assert!(b.clip.symbols.is_empty());
    assert_eq!((b.description.as_str(), b.variant.as_str()), ("Star-delta", "B"));
    assert!(b.variants.is_empty());
    assert!(m.with_variant("C").is_none());
    // Saving again replaces the variant; the macro's own variant can be renamed.
    assert!(lib.upsert_variant(dol.clone(), "B"));
    assert_eq!(lib.get("DOL starter").unwrap().with_variant("B").unwrap().clip, dol.clip);
    let m = lib.macros.iter_mut().find(|m| m.name == "DOL starter").unwrap();
    assert!(m.remove_variant("B"));
    assert!(!m.remove_variant("A"));
    assert_eq!(m.variant_names(), ["A"]);
}

#[test]
fn files_without_variants_still_load() {
    let lib = MacroLibrary::from_json(r#"{"macros":[{"name":"X","kind":"Page"}]}"#).unwrap();
    assert_eq!(lib.macros[0].variant_names(), ["A"]);
    let json = serde_json::to_string(&lib).unwrap();
    assert!(!json.contains("variants"));
}

#[test]
fn the_stored_library_is_read_back() {
    let lib = MacroLibrary { macros: vec![Macro { name: "Motor starter".to_string(), ..Default::default() }], ..Default::default() };
    assert_eq!(MacroLibrary::from_json(&lib.to_json()), Ok(lib));
    assert_eq!(MacroLibrary::from_json(&MacroLibrary::default().to_json()), Ok(MacroLibrary::default()));
}

fn custom_property_project() -> (Project, usize) {
    let mut prj = demo_project();
    openecraft_core::properties::define(&mut prj, openecraft_core::properties::PropDef { key: "user.colour_code".into(), name: "Colour code".into(), class: openecraft_core::properties::ObjectClass::Function, ..Default::default() }).unwrap();
    let i = prj.pages.iter().position(|pg| !pg.symbols.is_empty()).unwrap();
    prj.pages[i].symbols[0].values.insert("user.colour_code".into(), "A".into());
    (prj, i)
}

#[test]
fn macro_carries_the_definitions_its_values_use() {
    let (prj, i) = custom_property_project();
    let mut m = from_page(&prj.pages[i], "m");
    assert!(m.properties.is_empty());
    m.include_properties(&prj);
    assert_eq!(m.properties.len(), 1);
    assert_eq!(m.properties[0].key, "user.colour_code");
    let back: Macro = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
    assert_eq!(back.properties.len(), 1);
}

#[test]
fn old_macro_without_definitions_loads() {
    let m: Macro = serde_json::from_str(r#"{"name":"old","clip":{}}"#).unwrap();
    assert!(m.properties.is_empty());
    assert!(!serde_json::to_string(&m).unwrap().contains("properties"));
}

#[test]
fn inserting_follows_the_project_setting() {
    use openecraft_core::properties::AcceptProperties;
    let (src, i) = custom_property_project();
    let mut m = from_page(&src.pages[i], "m");
    m.include_properties(&src);
    let has = |prj: &Project| prj.property_db.properties.iter().any(|d| d.key == "user.colour_code");

    let mut prj = Project { accept_properties_from_macros: AcceptProperties::Never, ..Default::default() };
    assert!(import_properties(&mut prj, &m, true).is_empty());
    assert!(!has(&prj));

    prj.accept_properties_from_macros = AcceptProperties::Always;
    assert!(import_properties(&mut prj, &m, true).is_empty());
    assert!(has(&prj));

    let mut prj = Project::default();
    assert_eq!(prj.accept_properties_from_macros, AcceptProperties::Ask);
    let missing = import_properties(&mut prj, &m, true);
    assert_eq!(missing.len(), 1);
    assert!(!has(&prj));
    assert_eq!(accept_properties(&mut prj, &m), 1);
    assert!(has(&prj));
    assert!(import_properties(&mut prj, &m, true).is_empty());

    let mut prj = Project::default();
    assert!(import_properties(&mut prj, &m, false).is_empty());
    assert!(has(&prj));
}

#[test]
fn clashing_custom_ids_keep_the_definitions_of_the_target() {
    use openecraft_core::properties::{define, ObjectClass, PropDef};
    let (src, i) = custom_property_project();
    let mut m = from_page(&src.pages[i], "m");
    m.include_properties(&src);
    let mut prj = Project::default();
    define(&mut prj, PropDef { key: "user.other".into(), name: "Other".into(), class: ObjectClass::Function, ..Default::default() }).unwrap();
    // Both projects gave their first custom property the same id.
    prj.property_db.properties[0].id = m.properties[0].id;
    assert_eq!(accept_properties(&mut prj, &m), 1);
    let keys: Vec<&str> = prj.property_db.properties.iter().map(|d| d.key.as_str()).collect();
    assert!(keys.contains(&"user.other") && keys.contains(&"user.colour_code"));
    let ids: BTreeSet<_> = prj.property_db.properties.iter().map(|d| d.id).collect();
    assert_eq!(ids.len(), 2);
}

#[test]
fn variants_carry_and_keep_the_definitions() {
    let (src, i) = custom_property_project();
    let mut first = from_page(&src.pages[i], "m");
    first.clip = Default::default();
    let mut lib = MacroLibrary::default();
    lib.upsert_variant(first, "");
    let mut second = from_page(&src.pages[i], "m");
    second.include_properties(&src);
    assert_eq!(second.properties.len(), 1);
    lib.upsert_variant(second, "B");
    assert_eq!(lib.get("m").unwrap().properties.len(), 1);

    let mut m = from_page(&src.pages[i], "v");
    let variant = std::mem::take(&mut m.clip);
    m.variants.push(MacroVariant { name: "B".into(), clip: variant, ..Default::default() });
    m.include_properties(&src);
    assert_eq!(m.properties.len(), 1);
}

#[test]
fn captured_macros_carry_project_data_and_check_the_items() {
    let mut prj = demo_project();
    let motor = prj.pages[1].symbols.iter().find(|s| s.tag == "-M1").unwrap().clone();
    prj.devices.entry(motor.tag.clone()).or_default().description = "Pump".into();
    let m = capture(&prj, 1, Some(&[motor.id].into()), "Motor").unwrap();
    assert_eq!((m.kind, m.clip.symbols.len()), (MacroKind::Window, 1));
    assert_eq!(m.clip.devices["-M1"].description, "Pump");
    let page = capture(&prj, 1, None, "Feeder").unwrap();
    assert_eq!((page.kind, page.page_description.as_str()), (MacroKind::Page, prj.pages[1].description.as_str()));
    assert_eq!(page.clip.symbols.len(), prj.pages[1].symbols.len());
    assert!(capture(&prj, 1, Some(&BTreeSet::new()), "Empty").is_err());
    assert!(capture(&prj, 1, Some(&[motor.id, 999_999].into()), "Unknown").unwrap_err().contains("999999"));
}

#[test]
fn macros_are_picked_and_removed_by_name_and_variant() {
    let prj = demo_project();
    let mut lib = MacroLibrary::default();
    lib.upsert_variant(motor_macro(&prj), "");
    let mut sd = motor_macro(&prj);
    sd.clip.symbols.pop();
    lib.upsert_variant(sd.clone(), "B");
    assert_eq!(lib.pick(None, "").unwrap().clip, motor_macro(&prj).clip);
    let b = lib.pick(Some("DOL starter"), " B ").unwrap();
    assert_eq!((b.variant.as_str(), &b.clip), ("B", &sd.clip));
    assert!(lib.pick(Some("DOL starter"), "C").unwrap_err().contains('C'));
    assert!(lib.pick(Some("Nope"), "").is_err());
    lib.upsert(from_page(&prj.pages[2], "Control"));
    assert!(lib.pick(None, "").is_err());
    assert_eq!(lib.pick(Some("Control"), "").unwrap().kind, MacroKind::Page);

    assert!(lib.remove("DOL starter", "A").is_err());
    assert!(lib.remove("DOL starter", "C").is_err());
    lib.remove("DOL starter", "B").unwrap();
    assert_eq!(lib.get("DOL starter").unwrap().variant_names(), ["A"]);
    lib.remove("DOL starter", "").unwrap();
    assert!(lib.get("DOL starter").is_none());
    assert!(lib.remove("DOL starter", "").is_err());
    assert_eq!(lib.macros.len(), 1);
}

fn block_source() -> (Project, usize) {
    use openecraft_core::properties::{define, FormatDef, ObjectClass, PropDef};
    let (mut prj, i) = custom_property_project();
    let plain = |key: &str| PropDef { key: key.into(), name: key.into(), class: ObjectClass::Function, ..Default::default() };
    define(&mut prj, plain("user.code")).unwrap();
    define(&mut prj, PropDef { format: FormatDef { text: "\"<\" & user.code & \">\"".into(), ..Default::default() }, ..plain("user.lab2") }).unwrap();
    prj.pages[i].symbols[0].values.insert("user.lab2".into(), "stored".into());
    (prj, i)
}

fn function_in(prj: &mut Project, id: u64) -> openecraft_core::properties::Object {
    prj.pages[0].symbols.push(openecraft_core::model::SymbolInst { id, sym: "motor3".into(), tag: "-M1".into(), ..Default::default() });
    openecraft_core::properties::Object::Function(id)
}

#[test]
fn a_macro_carries_the_properties_the_formats_of_its_definitions_read() {
    let (src, i) = block_source();
    let mut m = from_page(&src.pages[i], "m");
    m.include_properties(&src);
    let keys: BTreeSet<&str> = m.properties.iter().map(|d| d.key.as_str()).collect();
    assert!(keys.contains("user.lab2") && keys.contains("user.code"), "{keys:?}");
}

#[test]
fn a_format_of_a_macro_reads_the_property_of_the_target_whatever_ids_clash() {
    use openecraft_core::properties::{define, get, set, ObjectClass, PropDef};
    let (src, i) = block_source();
    let mut m = from_page(&src.pages[i], "m");
    m.include_properties(&src);
    let code = m.properties.iter().find(|d| d.key == "user.code").unwrap().id;
    // The target's first custom property has the id the macro's `user.code` has.
    let mut prj = Project::default();
    define(&mut prj, PropDef { key: "user.price".into(), name: "Price".into(), class: ObjectClass::Function, ..Default::default() }).unwrap();
    prj.property_db.properties[0].id = code;
    let obj = function_in(&mut prj, 10);
    set(&mut prj, &obj, "user.price", "999").unwrap();
    accept_properties(&mut prj, &m);
    set(&mut prj, &obj, "user.code", "A7").unwrap();
    assert_eq!(get(&prj, &obj, "user.lab2"), "<A7>");
    let lab2 = openecraft_core::properties::def(&prj, "user.lab2").unwrap();
    let code = openecraft_core::properties::def(&prj, "user.code").unwrap().id;
    assert!(!lab2.format.bindings.is_empty() && lab2.format.bindings.iter().all(|b| b.id == code), "{:?}", lab2.format.bindings);
    assert_eq!(get(&prj, &obj, "user.price"), "999");
}

#[test]
fn a_format_of_a_macro_whose_property_is_not_in_it_is_looked_up_by_name() {
    use openecraft_core::properties::{define, get, set, ObjectClass, PropDef};
    let (src, i) = block_source();
    let mut m = from_page(&src.pages[i], "m");
    m.include_properties(&src);
    // An older macro: the property its format reads did not come along.
    let code = m.properties.iter().find(|d| d.key == "user.code").unwrap().id;
    m.properties.retain(|d| d.key != "user.code");
    let mut prj = Project::default();
    define(&mut prj, PropDef { key: "user.price".into(), name: "Price".into(), class: ObjectClass::Function, ..Default::default() }).unwrap();
    prj.property_db.properties[0].id = code;
    let obj = function_in(&mut prj, 10);
    set(&mut prj, &obj, "user.price", "999").unwrap();
    accept_properties(&mut prj, &m);
    // The foreign id is not kept: the format must not read the price.
    assert_eq!(get(&prj, &obj, "user.lab2"), openecraft_core::block_format::ERROR_TEXT);
    assert!(openecraft_core::properties::def(&prj, "user.lab2").unwrap().format.bindings.is_empty());
    define(&mut prj, PropDef { key: "user.code".into(), name: "Code".into(), class: ObjectClass::Function, ..Default::default() }).unwrap();
    set(&mut prj, &obj, "user.code", "B2").unwrap();
    assert_eq!(get(&prj, &obj, "user.lab2"), "<B2>");
}

/// The symbols of the pages `pages`, page by page.
fn drawn(prj: &Project, pages: impl IntoIterator<Item = usize>) -> Vec<Vec<SymbolInst>> {
    pages.into_iter().map(|i| prj.pages[i].symbols.clone()).collect()
}

#[test]
fn a_macro_of_several_pages_is_inserted_as_pages_whose_devices_stay_one() {
    let mut prj = demo_project();
    let m = capture_pages(&prj, &[1, 2, 3], "Conveyor").unwrap();
    assert_eq!((m.kind, m.pages.len()), (MacroKind::Pages, 2));
    // The data of a device on two of the pages is there once.
    assert!(m.clip.devices.contains_key("-K1") && m.pages.iter().all(|p| p.clip.devices.is_empty() && p.clip.symbol_defs.is_empty()));
    let was = drawn(&prj, 1..4);
    let wires: Vec<usize> = (1..4).map(|i| prj.pages[i].wires.len()).collect();
    let (pages, last) = (prj.pages.len(), prj.pages.len() - 1);
    let at = insert_pages(&mut prj, last, &m, &BTreeMap::new()).unwrap();
    assert_eq!((at.clone(), prj.pages.len()), (pages..pages + 3, pages + 3));
    assert_eq!(at.clone().map(|i| prj.pages[i].wires.len()).collect::<Vec<_>>(), wires);
    let now = drawn(&prj, at);
    let mut tags: BTreeMap<String, String> = BTreeMap::new();
    for (was, now) in was.iter().zip(&now) {
        assert_eq!(was.len(), now.len());
        for (a, b) in was.iter().zip(now) {
            assert_eq!((a.pos, a.rot, &a.sym), (b.pos, b.rot, &b.sym));
            assert_eq!(tags.entry(a.tag.clone()).or_insert_with(|| b.tag.clone()), &b.tag, "{} gets one tag on all pages", a.tag);
        }
    }
    let on = |page: &[SymbolInst], tag: &str| page.iter().any(|s| s.tag == tag);
    assert!(on(&was[0], "-K1") && on(&was[1], "-K1"));
    assert_ne!(tags["-K1"], "-K1");
    assert!(on(&now[0], &tags["-K1"]) && on(&now[1], &tags["-K1"]));
    assert_eq!(prj.devices.get(&tags["-K1"]).map(|d| d.parts.len()), prj.devices.get("-K1").map(|d| d.parts.len()));
    // In a project that has none of the tags they stay.
    let mut other = Project::default();
    let at = insert_pages(&mut other, 0, &m, &BTreeMap::new()).unwrap();
    for (was, now) in was.iter().zip(drawn(&other, at)) {
        assert_eq!(was.iter().map(|s| &s.tag).collect::<Vec<_>>(), now.iter().map(|s| &s.tag).collect::<Vec<_>>());
    }
}

#[test]
fn the_pages_of_a_macro_keep_their_structure_kind_and_placeholders() {
    let mut src = Project::default();
    src.pages[0] = Page::new(src.pages[0].id, "1", "Drive {NAME}", PageKind::Schematic);
    let id = src.new_id();
    src.pages.push(Page::new(id, "2", "Overview {NAME}", PageKind::Overview));
    src.pages[1].function = "B".into();
    for (i, text) in ["{NAME}", "{OTHER}"].into_iter().enumerate() {
        let id = src.new_id();
        src.pages[i].texts.push(TextItem { id, text: text.into(), pos: p(20.0, 20.0), ..Default::default() });
    }
    let m = capture_pages(&src, &[0, 1], "Drive").unwrap();
    assert_eq!(m.placeholders(), ["NAME", "OTHER"]);
    let values = BTreeMap::from([("NAME".into(), "pump".into()), ("OTHER".into(), "x".into()), ("NONE".into(), "y".into())]);
    assert_eq!(m.values_read(&values).into_keys().collect::<Vec<_>>(), ["NAME", "OTHER"]);
    let mut prj = Project::default();
    let at = insert_pages(&mut prj, 0, &m, &values).unwrap();
    let told: Vec<_> = at.map(|i| &prj.pages[i]).map(|pg| (pg.description.as_str(), pg.function.as_str(), pg.kind, pg.texts[0].text.as_str(), pg.texts[0].pos)).collect();
    assert_eq!(told, [("Drive pump", "", PageKind::Schematic, "pump", p(20.0, 20.0)), ("Overview pump", "B", PageKind::Overview, "x", p(20.0, 20.0))]);
}

#[test]
fn a_macro_of_several_pages_has_a_kind_of_its_own_and_is_refused_where_one_drawing_is_needed() {
    let mut prj = demo_project();
    let m = capture_pages(&prj, &[1, 2], "Conveyor").unwrap();
    assert!(openecraft_core::macro_class::MacroClassExt::placed(&m, &prj, &BTreeMap::new()).unwrap_err().contains("Conveyor"));
    assert!(append_page(&mut prj, &m, &BTreeMap::new()).is_err());
    let mut lib = MacroLibrary::default();
    lib.upsert(capture(&prj, 1, None, "Conveyor").unwrap());
    // One page is written as before.
    let old = lib.to_json();
    assert!(old.contains(r#""kind":"Page""#) && !old.contains(r#""pages""#));
    assert_eq!(MacroLibrary::from_json(&old).unwrap().to_json(), old);
    lib.upsert_variant(m.clone(), "B");
    // The kind is one a build without it does not read.
    assert!(lib.to_json().contains(r#""kind":"Pages""#));
    assert_eq!(MacroLibrary::from_json(&lib.to_json()).unwrap().to_json(), lib.to_json());
    let at = insert_pages(&mut prj, 0, &lib.pick(None, "B").unwrap(), &BTreeMap::new()).unwrap();
    assert_eq!(at.len(), 2);
    let at = insert_pages(&mut prj, 0, &lib.pick(None, "").unwrap(), &BTreeMap::new()).unwrap();
    assert_eq!(at.len(), 1);
    let single = MacroRepresentation { kind: SINGLE_LINE.into(), clip: m.clip.clone(), ..Default::default() };
    assert!(lib.macros[0].set_representation(single).is_err());
    let (macros, pages) = lib.split_pages();
    assert_eq!((macros.macros.len(), pages.macros.len()), (0, 1));
    lib.remove("Conveyor", "B").unwrap();
    assert_eq!(lib.macros[0].kind, MacroKind::Page);
    // Reports and other generated pages are not taken.
    prj.pages[2].kind = PageKind::Report(ReportKind::TableOfContents.into());
    assert!(capture_pages(&prj, &[1, 2], "X").is_err());
}
