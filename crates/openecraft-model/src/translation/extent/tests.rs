use super::super::{collect, missing, missing_words, remove_unused, translated};
use super::*;
use crate::model::properties::PropDef;
use crate::model::{PageKind, PlacedProp, PropFormat, PropLanguages, TextItem};

/// A schematic and a page of free graphics, each with the free text "Pump"; the function text "Motor" and a device with
/// the description "Motor" on the first.
fn project() -> Project {
    let mut prj = Project::default();
    prj.languages.targets = vec!["de".into()];
    prj.languages.set("Pump", "de", "Pumpe");
    prj.languages.set("Motor", "de", "Antrieb");
    let text = |id| TextItem { id, text: "Pump".into(), ..Default::default() };
    prj.pages[0].symbols = vec![SymbolInst { id: 11, sym: "motor3".into(), tag: "-M1".into(), function_text: "Motor".into(), ..Default::default() }];
    prj.pages[0].description.clear();
    prj.pages[0].texts = vec![text(20)];
    let mut graphic = prj.pages[0].clone();
    graphic.id = 900;
    graphic.name = "2".into();
    graphic.kind = PageKind::Graphic;
    graphic.symbols.clear();
    graphic.texts = vec![text(30)];
    prj.pages.push(graphic);
    prj.devices.entry("-M1".into()).or_default().description = "Motor".into();
    prj
}

#[test]
fn a_kind_of_text_switched_off_stays_as_it_is_and_the_same_word_elsewhere_does_not() {
    let mut prj = project();
    prj.languages.translate_texts(FUNCTION_TEXT, false);
    let de = translated(&prj, "de");
    assert_eq!(de.pages[0].symbols[0].function_text, "Motor");
    assert_eq!(de.devices["-M1"].description, "Antrieb");
    prj.languages.translate_texts(FUNCTION_TEXT, true);
    assert_eq!(translated(&prj, "de").pages[0].symbols[0].function_text, "Antrieb");
    assert!(prj.languages.skip_texts.is_empty());
}

#[test]
fn a_page_of_a_type_switched_off_is_skipped() {
    let mut prj = project();
    prj.languages.translate_pages("graphic", false);
    let de = translated(&prj, "de");
    assert_eq!((de.pages[0].texts[0].text.as_str(), de.pages[1].texts[0].text.as_str()), ("Pumpe", "Pump"));
    let off: Vec<String> = page_kinds(&prj).into_iter().filter(|c| !c.on).map(|c| c.key).collect();
    assert_eq!(off, ["graphic"]);
}

#[test]
fn what_is_switched_off_is_no_missing_word_and_not_collected_but_keeps_its_entry() {
    let mut prj = project();
    prj.pages[1].texts[0].text = "Sketch".into();
    assert_eq!(missing(&prj, "de"), ["Sketch"]);
    prj.languages.translate_pages("graphic", false);
    assert!(missing(&prj, "de").is_empty() && missing_words(&prj, "de").is_empty());
    assert_eq!(collect(&mut prj), 0);
    prj.languages.set("Sketch", "de", "Skizze");
    assert_eq!(remove_unused(&mut prj), 0, "the entry is in use again once the pages are switched on");
}

#[test]
fn the_display_languages_show_a_text_switched_off_once() {
    let mut prj = project();
    prj.languages.display = vec!["en".into(), "de".into()];
    let symbol = |prj: &Project| function_text(prj, &prj.pages[0].symbols[0]);
    let placed = |prj: &Project, key: &str, languages| {
        let pp = PlacedProp { key: key.into(), format: PropFormat { languages, ..Default::default() }, ..Default::default() };
        crate::props::text(prj, 0, &prj.pages[0].symbols[0], &pp)
    };
    assert_eq!(symbol(&prj), "Motor\nAntrieb");
    prj.languages.translate_texts(FUNCTION_TEXT, false);
    assert_eq!(symbol(&prj), "Motor");
    assert_eq!(placed(&prj, "function.function_text", PropLanguages::One("de".into())), "Motor", "also where one language is chosen");
    assert_eq!(placed(&prj, "device.description", PropLanguages::Source), "Motor\nAntrieb");
    prj.languages.translate_texts(DEVICE_DESCRIPTION, false);
    assert_eq!(placed(&prj, "device.description", PropLanguages::Source), "Motor");
    prj.languages.translate_texts(FUNCTION_TEXT, true);
    prj.languages.translate_pages("schematic", false);
    assert_eq!(symbol(&prj), "Motor");
    assert_eq!(shown(&prj, FREE_TEXT, Some(&prj.pages[0]), "Pump"), "Pump");
    assert_eq!(shown(&prj, FREE_TEXT, Some(&prj.pages[1]), "Pump"), "Pump\nPumpe");
}

#[test]
fn a_property_is_switched_off_for_one_kind_of_object_and_follows_its_new_key() {
    let mut prj = project();
    let def = PropDef { key: "user.hint".into(), name: "Hint".into(), class: ObjectClass::Device, kinds: vec![ObjectClass::Device, ObjectClass::Page], translate: true, ..Default::default() };
    crate::properties::define(&mut prj, def).unwrap();
    for object in [crate::properties::Object::Device("-M1".into()), crate::properties::Object::Page(prj.pages[0].id)] {
        crate::properties::set(&mut prj, &object, "user.hint", "Pump").unwrap();
    }
    let titles: Vec<(String, String)> = text_kinds(&prj).into_iter().skip(BUILTIN.len()).map(|c| (c.key, c.title)).collect();
    assert_eq!(titles, [("device.user.hint".to_string(), "Device: Hint".to_string()), ("page.user.hint".into(), "Page: Hint".into())]);
    prj.languages.translate_texts("device.user.hint", false);
    let hints = |prj: &Project| {
        let de = translated(prj, "de");
        let of = |o| crate::properties::get(&de, &o, "user.hint");
        (of(crate::properties::Object::Device("-M1".into())), of(crate::properties::Object::Page(prj.pages[0].id)))
    };
    assert_eq!(hints(&prj), ("Pump".into(), "Pumpe".into()));
    let id = prj.property_db.properties.iter().find(|d| d.key == "user.hint").unwrap().id;
    crate::schema::rename(&mut prj, id, "user.note").unwrap();
    assert_eq!(prj.languages.skip_texts.keys().collect::<Vec<_>>(), ["device.user.note"]);
}

#[test]
fn a_project_that_translates_everything_is_saved_as_before() {
    let mut prj = project();
    let json = serde_json::to_value(&prj.languages).unwrap();
    assert!(json.get("skip_texts").is_none() && json.get("skip_pages").is_none());
    prj.languages.translate_texts(FREE_TEXT, false);
    prj.languages.translate_pages("cover", false);
    let json = serde_json::to_value(&prj.languages).unwrap();
    assert_eq!((&json["skip_texts"], &json["skip_pages"]), (&serde_json::json!({ "text.text": {} }), &serde_json::json!({ "cover": {} })));
    assert_eq!(serde_json::from_value::<Languages>(json).unwrap(), prj.languages);
}

/// Every place the project gives a text has a kind that can be switched off.
#[test]
fn every_text_of_the_project_has_a_kind_in_the_list() {
    let mut prj = project();
    let kinds: BTreeSet<String> = text_kinds(&prj).into_iter().map(|c| c.key).collect();
    prj.info.description = "Plant".into();
    prj.wire_defaults.colors.push(crate::model::ColorCode { name: "light blue".into(), ..Default::default() });
    super::super::visit(&mut prj.clone(), &mut |_, at| {
        let key = format!("{}.{}", at.kind, base_key(&at.field));
        assert!(kinds.contains(&key), "{key}");
    });
}
