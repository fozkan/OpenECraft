use super::*;
use crate::model::properties::{Group, PropDef};
use crate::model::{DeviceData, PlacedProp, SymbolInst};
use crate::properties::{define, get, set, Object};

fn user(key: &str, class: ObjectClass) -> PropDef {
    PropDef { key: key.into(), name: key.into(), class, group: Group::User, ..Default::default() }
}

fn project() -> Project {
    let mut prj = Project::default();
    prj.devices.insert("-M1".into(), DeviceData::default());
    prj.pages[0].symbols.push(SymbolInst { id: 10, sym: "motor3".into(), tag: "-M1".into(), ..Default::default() });
    prj
}

#[test]
fn definitions_are_found_by_id_name_and_short_name() {
    let mut prj = project();
    define(&mut prj, user("user.colour_code", ObjectClass::Device)).unwrap();
    let s = Schema::of(&prj);
    let b = s.by_name("device.rated_voltage").unwrap();
    assert_eq!(s.by_id(b.id).unwrap().key, "device.rated_voltage");
    assert_eq!(s.by_short_name(ObjectClass::Device, "rated_voltage").unwrap().unwrap().id, b.id);
    let u = s.by_name("user.colour_code").unwrap();
    assert!(!u.id.is_builtin() && !u.id.is_none());
    assert_eq!(s.by_id(u.id).unwrap().key, "user.colour_code");
    assert_eq!(s.by_short_name(ObjectClass::Device, "colour_code").unwrap().unwrap().id, u.id);
    assert!(s.by_short_name(ObjectClass::Cable, "colour_code").unwrap().is_none());
    assert!(s.by_id(PropId(0)).is_none() && s.by_name("nope").is_none());
    assert!(s.all(ObjectClass::Device).any(|d| d.key == "user.colour_code"));
    assert!(s.all(ObjectClass::Cable).all(|d| d.key != "user.colour_code"));
    assert_eq!(s.iter().count(), properties::all_defs(&prj).count());
}

#[test]
fn every_builtin_is_found_by_its_id_and_name() {
    let prj = Project::default();
    let s = Schema::of(&prj);
    for d in properties::builtin() {
        assert_eq!(s.by_id(d.id).unwrap().key, d.key);
        assert_eq!(s.by_name(&d.key).unwrap().id, d.id);
        assert_eq!(properties::def(&prj, &d.key).unwrap().id, d.id);
    }
}

#[test]
fn an_ambiguous_short_name_names_both_definitions() {
    let mut prj = project();
    define(&mut prj, user("user.note", ObjectClass::Device)).unwrap();
    let e = Schema::of(&prj).by_short_name(ObjectClass::Device, "note").unwrap_err();
    assert!(e.contains("device.note") && e.contains("user.note"), "{e}");
}

#[test]
fn rename_keeps_the_id_and_the_values() {
    let mut prj = project();
    define(&mut prj, user("user.colour_code", ObjectClass::Device)).unwrap();
    let id = Schema::of(&prj).by_name("user.colour_code").unwrap().id;
    let dev = Object::Device("-M1".into());
    set(&mut prj, &dev, "user.colour_code", "red").unwrap();
    prj.pages[0].symbols[0].props.push(PlacedProp { key: "user.colour_code".into(), ..Default::default() });
    assert_eq!(rename(&mut prj, id, "user.colour").unwrap(), 0, "the value is a row of the id: nothing to move");
    let s = Schema::of(&prj);
    assert!(s.by_name("user.colour_code").is_none());
    assert_eq!(s.by_id(id).unwrap().key, "user.colour");
    assert_eq!(get(&prj, &dev, "user.colour"), "red");
    assert_eq!(prj.pages[0].symbols[0].props[0].key, "user.colour");
    // refused: a taken name, a built-in one, a built-in property, an unknown id
    define(&mut prj, user("user.other", ObjectClass::Device)).unwrap();
    assert!(rename(&mut prj, id, "user.other").is_err());
    assert!(rename(&mut prj, id, "device.note").is_err());
    let note = Schema::of(&prj).by_name("device.note").unwrap().id;
    assert!(rename(&mut prj, note, "user.x").is_err());
    assert!(rename(&mut prj, PropId(0), "user.x").is_err());
}

#[test]
fn rename_moves_indexed_keys_function_defaults_and_scheme_entries() {
    let mut prj = project();
    define(&mut prj, PropDef { indices: 2, ..user("user.colour_code", ObjectClass::Device) }).unwrap();
    let id = Schema::of(&prj).by_name("user.colour_code").unwrap().id;
    let dev = Object::Device("-M1".into());
    set(&mut prj, &dev, "user.colour_code[2]", "blue").unwrap();
    let mut f = crate::model::functions::FunctionDef::default();
    f.defaults.insert("user.colour_code[1]".into(), "red".into());
    prj.property_db.functions.push(f);
    let entry = PlacedProp { key: "user.colour_code[1]".into(), ..Default::default() };
    prj.property_db.schemes.push(crate::model::props::Scheme { entries: vec![entry], ..Default::default() });
    assert_eq!(rename(&mut prj, id, "user.colour").unwrap(), 1, "only the default of the function is text");
    assert_eq!(get(&prj, &dev, "user.colour[2]"), "blue");
    assert_eq!(prj.property_db.functions[0].defaults.get("user.colour[1]").map(String::as_str), Some("red"));
    assert!(!prj.property_db.functions[0].defaults.contains_key("user.colour_code[1]"));
    assert_eq!(prj.property_db.schemes[0].entries[0].key, "user.colour[1]");
}

#[test]
fn rename_follows_into_the_formats_of_report_definitions() {
    use crate::model::forms::{ReportColumn, ReportDef, ReportRoot, ReportSort};
    let mut prj = project();
    define(&mut prj, user("user.colour_code", ObjectClass::Device)).unwrap();
    let id = Schema::of(&prj).by_name("user.colour_code").unwrap().id;
    let column = |format: &str| ReportColumn { format: format.into(), ..Default::default() };
    prj.forms.report_defs = vec![
        ReportDef { name: "other".into(), root: ReportRoot::Device, columns: vec![column("device.description"), column("broken &")], ..Default::default() },
        ReportDef {
            name: "colours".into(),
            root: ReportRoot::Device,
            filter: "user.colour_code <> \"\"".into(),
            sorts: vec![ReportSort { format: "colour_code".into(), descending: true }],
            groups: vec!["user.colour_code".into()],
            columns: vec![column("\"user.colour_code: \" & user.colour_code"), column("device.description")],
            ..Default::default()
        },
    ];
    // The same definitions in two standards, one that no list names.
    prj.standards.order = vec!["acme".into()];
    for standard in ["acme", "other"] {
        prj.standards.libraries.entry(standard.into()).or_default().report_definition = prj.forms.report_defs.clone();
    }
    prj.standards.libraries.get_mut("other").unwrap().report_definition.remove(0);
    let other = prj.forms.report_defs[0].clone();
    rename(&mut prj, id, "user.colour").unwrap();
    assert_eq!(prj.forms.report_defs[0], other);
    assert_eq!(prj.standards.libraries["acme"].report_definition, prj.forms.report_defs);
    assert_eq!(prj.standards.libraries["other"].report_definition, prj.forms.report_defs[1..]);
    let formats: Vec<&str> = prj.forms.report_defs[1].formats().map(String::as_str).collect();
    // `colour` alone is the built-in colour of a device there.
    assert_eq!(formats, ["user.colour <> \"\"", "", "user.colour", "user.colour", "\"user.colour_code: \" & user.colour", "device.description"]);
}

#[test]
fn rename_follows_into_the_items_of_the_project_and_its_standards() {
    // Not `site`: the short name of the built-in `project.site` means that one.
    let mut prj = project();
    define(&mut prj, user("user.hall", ObjectClass::Page)).unwrap();
    define(&mut prj, user("user.hall_two", ObjectClass::Page)).unwrap();
    let id = Schema::of(&prj).by_name("user.hall").unwrap().id;
    // The items of the old name, or of the new one.
    let items = |key: &str, short: &str| {
        let text = format!("{{prop:{key}}} {{prop:{short}}} {{{{prop:user.hall}} {{prop:user.hall_two}} {{page}}");
        let placed = || PlacedProp { key: key.into(), ..Default::default() };
        let arrangement = crate::model::props::Scheme { name: "A".into(), entries: vec![placed()], ..Default::default() };
        let item = serde_json::json!({ "type": "Text", "pos": { "x": 1, "y": 2 }, "text": text.clone(), "size": 2, "anchor": "Left" });
        let block: crate::model::forms::Form = serde_json::from_value(serde_json::json!({ "name": "B", "items": [item] })).unwrap();
        let line = Prim::Text { pos: crate::geom::p(1.0, 2.0), text: text.clone(), size: 2.0, anchor: crate::symbols::Anchor::Left, angle: None, color: None, width_factor: 1.0 };
        let block_of_page = Prim::PropertyBlock(crate::symbols::PropertyBlock {
            rows: vec![BlockRow::Property(key.into()), BlockRow::Text("user.hall".into())],
            pos: crate::geom::p(1.0, 2.0),
            step: crate::geom::p(0.0, 3.0),
            size: 2.0,
            anchor: crate::symbols::Anchor::Left,
            angle: 0.0,
            align: crate::symbols::BlockAlign::Start,
            color: None,
        });
        let frame = crate::model::frame::PlotFrame { name: "F".into(), artwork: vec![line, block_of_page], ..Default::default() };
        let mut symbol = SymbolInst { id: 1, sym: "motor3".into(), tag: "-M1".into(), props: vec![placed()], ..Default::default() };
        symbol.values.edit(|v| v.insert(key.into(), "x".into()));
        let mut template = crate::model::page_templates::PageTemplate { name: "T".into(), values: [(key.to_string(), "x".to_string())].into(), ..Default::default() };
        template.content.symbols.push(symbol);
        template.content.texts.push(crate::model::TextItem { id: 2, text, ..Default::default() });
        crate::model::standards::Library { property_scheme: vec![arrangement], title_block: vec![block], plot_frame: vec![frame], page_template: vec![template], ..Default::default() }
    };
    let old = items("user.hall", "hall");
    prj.property_db.schemes = old.property_scheme.clone();
    prj.forms.title_blocks = old.title_block.clone();
    prj.forms.frames = old.plot_frame.clone();
    prj.page_templates = old.page_template.clone();
    // The same in two standards, one that no list names.
    prj.standards.order = vec!["acme".into()];
    for standard in ["acme", "other"] {
        prj.standards.libraries.insert(standard.into(), old.clone());
    }
    assert_eq!(rename(&mut prj, id, "user.plant").unwrap(), 0, "only values of the project count");
    // The short name stops with the rename: the placeholder says the key.
    let new = items("user.plant", "user.plant");
    for standard in ["acme", "other"] {
        assert_eq!(prj.standards.libraries[standard], new, "{standard}");
    }
    assert_eq!((&prj.property_db.schemes, &prj.forms.title_blocks), (&new.property_scheme, &new.title_block));
    assert_eq!((&prj.forms.frames, &prj.page_templates), (&new.plot_frame, &new.page_template));
}

#[test]
fn rename_follows_into_the_symbols_of_the_project_and_its_standards() {
    let mut prj = project();
    define(&mut prj, user("user.site", ObjectClass::Device)).unwrap();
    let id = Schema::of(&prj).by_name("user.site").unwrap().id;
    let symbol = |key: &str| {
        let block = || Prim::PropertyBlock(crate::symbols::PropertyBlock {
            rows: vec![BlockRow::Property(key.into()), BlockRow::Text("user.site".into())],
            pos: crate::geom::p(1.0, 2.0),
            step: crate::geom::p(0.0, 3.0),
            size: 2.0,
            anchor: crate::symbols::Anchor::Left,
            angle: 0.0,
            align: crate::symbols::BlockAlign::Start,
            color: None,
        });
        let hidden = Prim::When { when: "true".into(), draw: Box::new(block()) };
        let shipped = crate::symlib::from_def(crate::symbols::builtin("coil").unwrap(), &[]);
        crate::symlib::UserSymbol { key: "user:site".into(), prims: vec![block(), hidden], default_values: [(key.to_string(), "x".to_string())].into(), ..shipped }
    };
    prj.symbols.push(symbol("user.site"));
    for standard in ["acme", "other"] {
        prj.standards.libraries.entry(standard.into()).or_default().symbol.push(symbol("user.site"));
    }
    rename(&mut prj, id, "user.plant").unwrap();
    assert_eq!(prj.symbols[0], symbol("user.plant"));
    for standard in ["acme", "other"] {
        assert_eq!(prj.standards.libraries[standard].symbol[0], symbol("user.plant"), "{standard}");
    }
    // Named by none of them, the list stays the same snapshot.
    let before = prj.symbols.clone();
    define(&mut prj, user("user.other", ObjectClass::Device)).unwrap();
    let id = Schema::of(&prj).by_name("user.other").unwrap().id;
    rename(&mut prj, id, "user.more").unwrap();
    assert!(prj.symbols.same_snapshot(&before));
}

#[test]
fn rename_follows_into_the_texts_of_pages_and_report_forms_and_the_conditions_of_rules() {
    use crate::model::forms::{FormLayout, ReportForm, ReportScheme};
    use crate::model::rules::{Check, Condition, Level, Op, RuleSet, Scope};
    use crate::model::TextItem;
    use crate::options::Item;
    // Not `site`: the short name of the built-in `project.site` means that one.
    let mut prj = project();
    define(&mut prj, user("user.hall", ObjectClass::Project)).unwrap();
    let id = Schema::of(&prj).by_name("user.hall").unwrap().id;
    let text = |id: u64, key: &str| TextItem { id, text: format!("Site {{prop:{key}}}, {{{{prop:user.hall}}}} {{page}}"), ..Default::default() };
    let form = |key: &str| {
        let item = |kind: &str| -> crate::model::forms::FormItem {
            let mut item = serde_json::json!({ "type": kind, "text": format!("{{prop:{key}}} {{Terminal}}"), "size": 2 });
            item[if kind == "Text" { "pos" } else { "a" }] = serde_json::json!({ "x": 1, "y": 2 });
            if kind == "Text" {
                item["anchor"] = "Left".into();
            }
            serde_json::from_value(item).unwrap()
        };
        ReportForm { layout: Some(FormLayout { header: vec![item("Text"), item("Qr")], row: vec![item("Text")], ..Default::default() }), ..Default::default() }
    };
    let kind: crate::model::ReportId = serde_json::from_value("parts_list".into()).unwrap();
    let library = |key: &str| crate::model::standards::Library {
        report_form: [(kind, form(key))].into(),
        report_scheme: vec![ReportScheme { name: "Compact".into(), kind, form: form(key) }],
        ..Default::default()
    };
    let rules = |key: &str| {
        let field = format!("prop:{key}");
        let check = |field: &str| Check::new(Scope::Project, &[(field, Op::NotEmpty, "")], (field, Op::Equals, "x"), Level::Info, "Site");
        RuleSet { id: "own".into(), checks: vec![check(&field), check("prop:user.hall_code"), check("user.hall")], ..Default::default() }
    };
    let mut page = prj.pages[0].clone();
    (page.id, page.texts) = (900, vec![text(901, "user.hall"), text(902, "hall")]);
    page.switched_off.push(crate::options::SwitchedOff { index: 0, item: Item::Text(text(903, "user.hall")) });
    prj.pages.push(page);
    prj.forms.reports = library("user.hall").report_form;
    prj.forms.schemes = library("user.hall").report_scheme;
    prj.electrical.rule_sets = vec![rules("user.hall")];
    for standard in ["acme", "other"] {
        prj.standards.libraries.insert(standard.into(), library("user.hall"));
    }
    rename(&mut prj, id, "user.plant").unwrap();
    let page = prj.pages.iter().find(|p| p.id == 900).unwrap();
    assert_eq!(page.texts, [text(901, "user.plant"), text(902, "user.plant")]);
    let Item::Text(off) = &page.switched_off[0].item else { panic!("a text") };
    assert_eq!(off.text, text(903, "user.plant").text, "switched off");
    let new = library("user.plant");
    assert_eq!((&prj.forms.reports, &prj.forms.schemes), (&new.report_form, &new.report_scheme));
    assert!(prj.standards.libraries.values().all(|l| *l == new));
    assert_eq!(prj.electrical.rule_sets, [rules("user.plant")]);
    let conditions: Vec<&Condition> = prj.electrical.rule_sets[0].checks.iter().map(|c| &c.require).collect();
    assert_eq!(conditions.iter().map(|c| c.field.as_str()).collect::<Vec<_>>(), ["prop:user.plant", "prop:user.hall_code", "user.hall"]);
}

/// A translation is found by its text, so it follows the text that names the property.
#[test]
fn rename_keeps_the_translations_of_the_texts_and_the_stamp() {
    let mut prj = project();
    define(&mut prj, user("user.hall", ObjectClass::Project)).unwrap();
    let id = Schema::of(&prj).by_name("user.hall").unwrap().id;
    prj.languages.targets = vec!["de".into()];
    prj.languages.set("Hall {prop:user.hall}", "de", "Halle {prop:user.hall}");
    prj.languages.set("Hall", "de", "Halle");
    prj.languages.add_keep("ACME {prop:user.hall}");
    prj.forms.stamp.draft = "Draft {prop:user.hall}".into();
    rename(&mut prj, id, "user.plant").unwrap();
    assert_eq!(prj.languages.translate("Hall {prop:user.plant}", "de"), "Halle {prop:user.plant}");
    assert_eq!(prj.languages.translate("Hall", "de"), "Halle");
    assert_eq!(prj.languages.dictionary.len(), 2);
    assert!(prj.languages.keeps("ACME {prop:user.plant}"));
    assert_eq!(prj.forms.stamp.draft, "Draft {prop:user.plant}");
}

#[test]
fn a_short_name_that_means_another_property_stays_in_the_placeholders() {
    let mut prj = project();
    define(&mut prj, user("user.hall", ObjectClass::Page)).unwrap();
    let id = Schema::of(&prj).by_name("user.hall").unwrap().id;
    // A free project property of that name wins where the placeholder is filled.
    prj.info.properties.insert("hall".into(), "Plant 1".into());
    let item = serde_json::json!({ "type": "Text", "pos": { "x": 1, "y": 2 }, "text": "{prop:hall} {prop: user.hall}", "size": 2, "anchor": "Left" });
    prj.forms.title_blocks = vec![serde_json::from_value(serde_json::json!({ "name": "B", "items": [item] })).unwrap()];
    rename(&mut prj, id, "user.plant").unwrap();
    let crate::model::forms::FormItem::Text { text, .. } = &prj.forms.title_blocks[0].items[0] else { panic!("a text") };
    assert_eq!(text, "{prop:hall} {prop: user.hall}", "a key after a blank is no key where it is filled either");
}

#[test]
fn rename_follows_into_the_formats_of_view_definitions() {
    use crate::model::forms::{LevelKey, ReportColumn, ReportRoot, ReportSort, ViewDef, ViewInput, ViewLevel};
    let mut prj = project();
    define(&mut prj, user("user.colour_code", ObjectClass::Device)).unwrap();
    let id = Schema::of(&prj).by_name("user.colour_code").unwrap().id;
    prj.forms.view_defs = vec![ViewDef {
        name: "colours".into(),
        root: ReportRoot::Device,
        filter: "user.colour_code <> \"\"".into(),
        levels: vec![ViewLevel { by: LevelKey::Structure }, ViewLevel { by: LevelKey::Format("colour_code".into()) }],
        leaf: "device.tag & \" \" & user.colour_code".into(),
        sorts: vec![ReportSort { format: "user.colour_code".into(), descending: false }],
        columns: vec![ReportColumn { format: "user.colour_code -- the code".into(), ..Default::default() }],
        inputs: vec![ViewInput { name: "text".into(), of: vec!["device.tag".into(), "user.colour_code".into()], ..Default::default() }],
        ..Default::default()
    }];
    rename(&mut prj, id, "user.colour").unwrap();
    let formats: Vec<&str> = prj.forms.view_defs[0].formats().map(String::as_str).collect();
    // `colour` alone is the built-in colour of a device there.
    assert_eq!(formats, ["user.colour <> \"\"", "user.colour", "device.tag & \" \" & user.colour", "user.colour", "user.colour -- the code", "device.tag", "user.colour"]);
}

#[test]
fn rename_follows_into_the_comparison_schemes() {
    use crate::model::comparison::{Compared, ComparisonScheme, KindRule, MatchKey};
    let mut prj = project();
    define(&mut prj, user("user.asset_code", ObjectClass::Device)).unwrap();
    let id = Schema::of(&prj).by_name("user.asset_code").unwrap().id;
    let key = |format: &str| MatchKey { format: format.into(), within: false };
    let device = KindRule {
        kind: Compared::Device,
        keys: vec![key("device.tag"), key("\"user.asset_code \" & user.asset_code"), key("asset_code & device.tag")],
        properties: vec!["device.tag".into(), "user.asset_code".into(), "user.asset_code[2]".into(), "user.asset_code_other".into()],
        added_removed: true,
    };
    let scheme = ComparisonScheme { name: "assets".into(), kinds: vec![ComparisonScheme::standard().kinds[0].clone(), device], settings: true };
    prj.comparison_schemes = vec![ComparisonScheme::standard(), scheme.clone()];
    // The same scheme in two standards, one that no list names.
    prj.standards.order = vec!["acme".into()];
    for standard in ["acme", "other"] {
        prj.standards.libraries.entry(standard.into()).or_default().comparison_scheme = vec![scheme.clone()];
    }
    rename(&mut prj, id, "user.asset_no").unwrap();
    assert_eq!(prj.comparison_schemes[0], ComparisonScheme::standard());
    let renamed = &prj.comparison_schemes[1];
    assert_eq!(renamed.kinds[0], scheme.kinds[0]);
    assert_eq!(renamed.kinds[1].keys, [key("device.tag"), key("\"user.asset_code \" & user.asset_no"), key("asset_no & device.tag")]);
    assert_eq!(renamed.kinds[1].properties, ["device.tag", "user.asset_no", "user.asset_no[2]", "user.asset_code_other"]);
    for standard in ["acme", "other"] {
        assert_eq!(&prj.standards.libraries[standard].comparison_scheme[0], renamed, "{standard}");
    }
}

#[test]
fn rename_follows_into_the_set_of_a_report_definition_and_the_formats_at_its_elements() {
    use crate::model::forms::{ReportColumn, ReportDef, ReportRoot};
    let mut prj = project();
    // Not `note`, which is also the built-in note of a function.
    define(&mut prj, user("user.memo", ObjectClass::Function)).unwrap();
    let id = Schema::of(&prj).by_name("user.memo").unwrap().id;
    let column = |format: &str| ReportColumn { format: format.into(), ..Default::default() };
    prj.forms.report_defs = vec![ReportDef {
        name: "notes".into(),
        root: ReportRoot::Device,
        each: "device_functions[user.memo <> \"\"]".into(),
        groups: vec!["memo".into()],
        columns: vec![column("memo & \"; note\" -- the note"), column("user.memo"), column("device.description")],
        ..Default::default()
    }];
    rename(&mut prj, id, "user.long_remark").unwrap();
    let formats: Vec<&str> = prj.forms.report_defs[0].formats().map(String::as_str).collect();
    assert_eq!(formats, ["", "device_functions[user.long_remark <> \"\"]", "long_remark", "long_remark & \"; note\" -- the note", "user.long_remark", "device.description"]);
}

#[test]
fn rename_leaves_the_names_of_the_rows_of_an_analysis_and_follows_at_the_project() {
    use crate::model::forms::{ReportColumn, ReportDef, ReportRoot};
    let mut prj = project();
    define(&mut prj, user("user.voltage", ObjectClass::Project)).unwrap();
    let id = Schema::of(&prj).by_name("user.voltage").unwrap().id;
    let column = |format: &str| ReportColumn { format: format.into(), ..Default::default() };
    let columns = vec![column("voltage"), column("net.voltage"), column("project.user.voltage")];
    prj.forms.report_defs = vec![ReportDef { name: "nets".into(), root: ReportRoot::Net, columns, ..Default::default() }];
    rename(&mut prj, id, "user.supply").unwrap();
    let formats: Vec<&str> = prj.forms.report_defs[0].columns.iter().map(|c| c.format.as_str()).collect();
    assert_eq!(formats, ["voltage", "net.voltage", "project.user.supply"]);
}

#[test]
fn rename_is_refused_when_an_orphaned_value_holds_the_new_key() {
    let mut prj = project();
    define(&mut prj, user("user.a", ObjectClass::Device)).unwrap();
    let id = Schema::of(&prj).by_name("user.a").unwrap().id;
    prj.devices.get_mut("-M1").unwrap().values.insert("user.b".into(), "orphan".into());
    assert!(rename(&mut prj, id, "user.b").is_err());
    assert_eq!(Schema::of(&prj).by_id(id).unwrap().key, "user.a");
    assert_eq!(prj.devices["-M1"].values["user.b"], "orphan");
}

#[test]
fn remove_works_by_id() {
    let mut prj = project();
    define(&mut prj, user("user.a", ObjectClass::Device)).unwrap();
    let id = Schema::of(&prj).by_name("user.a").unwrap().id;
    set(&mut prj, &Object::Device("-M1".into()), "user.a", "x").unwrap();
    assert_eq!(remove(&mut prj, id).unwrap(), 1);
    assert!(Schema::of(&prj).by_id(id).is_none());
    assert!(remove(&mut prj, id).is_err());
}

#[test]
fn a_property_shown_at_a_cable_definition_line_is_renamed_and_removed_with_its_definition() {
    use crate::model::CableDef;
    let mut prj = project();
    define(&mut prj, user("user.routing", ObjectClass::Cable)).unwrap();
    let id = Schema::of(&prj).by_name("user.routing").unwrap().id;
    let mut def = CableDef { id: 20, cable: "-W1".into(), ..Default::default() };
    def.show(vec!["user.routing".into(), "cable.tag".into()]);
    prj.pages[0].cable_defs.push(def);
    rename(&mut prj, id, "user.route").unwrap();
    assert_eq!(prj.pages[0].cable_defs[0].shown_keys(), ["user.route", "cable.tag"]);
    crate::properties::undefine(&mut prj, "user.route").unwrap();
    assert_eq!(prj.pages[0].cable_defs[0].shown_keys(), ["cable.tag"]);
}
