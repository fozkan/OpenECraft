use crate::macros::MacroExt;
use super::*;
use crate::macros::{from_page, Macro};
use crate::sample::demo_project;

/// Library with the demo's motor page as page macro "Motor" in two variants and its
/// control page as "Control".
fn library() -> MacroLibrary {
    let prj = demo_project();
    let mut lib = MacroLibrary::default();
    let mut motor = from_page(&prj.pages[1], "Motor");
    motor.page_description = "Motor {NAME}".into();
    lib.upsert_variant(motor.clone(), "");
    let mut star_delta: Macro = motor.clone();
    star_delta.page_description = "Star-delta {NAME}".into();
    lib.upsert_variant(star_delta, "B");
    lib.upsert_variant(from_page(&prj.pages[2], "Control"), "");
    lib
}

fn option(name: &str, choices: &[&str], value: &str) -> ConfigOption {
    ConfigOption { name: name.into(), choices: choices.iter().map(|c| c.to_string()).collect(), value: value.into() }
}

fn rule(m: &str, variant: &str, values: &str, condition: &str) -> Rule {
    Rule { macro_name: m.into(), variant: variant.into(), values: values.into(), condition: condition.into(), ..Default::default() }
}

#[test]
fn conditions() {
    let cfg = Configuration { options: vec![option("STARTER", &["DOL", "SD"], "SD"), option("LINE", &[], "2")], ..Default::default() };
    assert_eq!(cfg.holds(""), Ok(true));
    assert_eq!(cfg.holds("STARTER=SD"), Ok(true));
    assert_eq!(cfg.holds("STARTER=DOL"), Ok(false));
    assert_eq!(cfg.holds("STARTER!=DOL & LINE=1|2"), Ok(true));
    assert_eq!(cfg.holds("STARTER=SD & LINE=3"), Ok(false));
    assert!(cfg.holds("COLOUR=red").unwrap_err().contains("Unknown option COLOUR"));
    assert!(cfg.holds("STARTER").is_err());
    assert_eq!(parse_values(" NAME = Pump 1 ; X=; =y"), BTreeMap::from([("NAME".into(), "Pump 1".into()), ("X".into(), "".into())]));
}

#[test]
fn generation_follows_the_options_and_replaces_its_pages() {
    let lib = library();
    let mut prj = Project::new_default();
    prj.configuration = Configuration {
        options: vec![option("STARTER", &["DOL", "SD"], "DOL"), option("LINE", &[], "L3")],
        rules: vec![
            rule("Motor", "", "NAME=Conveyor {LINE}", "STARTER=DOL"),
            rule("Motor", "B", "NAME=Conveyor {LINE}", "STARTER=SD"),
            rule("Control", "", "", ""),
        ],
        ..Default::default()
    };
    let g = generate(&mut prj, &lib).unwrap();
    assert_eq!((g.removed, g.pages.len()), (0, 2));
    assert_eq!(prj.pages.len(), 3);
    assert_eq!(prj.pages[1].description, "Motor Conveyor L3");
    assert!(prj.pages[1].generated && prj.pages[2].generated && !prj.pages[0].generated);
    assert!(!prj.pages[1].symbols.is_empty());

    // Other option: the page of the other rule takes the place of the first; the own page and the
    // one that stays the same are not touched.
    let control = prj.pages[2].name.clone();
    let link = crate::model::integration::DocLink { number: "DOC-C".into(), ..Default::default() };
    prj.integration.page_links.insert(prj.pages[2].id, link.clone());
    prj.configuration.options[0].value = "SD".into();
    let g = generate(&mut prj, &lib).unwrap();
    assert_eq!((g.removed, g.kept, g.pages.len()), (1, 1, 1));
    assert_eq!(prj.pages.len(), 3);
    let again = prj.pages.iter().find(|p| p.name == control).unwrap();
    assert_eq!(prj.integration.page_links.iter().collect::<Vec<_>>(), [(&again.id, &link)]);
    assert_eq!(prj.pages[1].description, "Star-delta Conveyor L3");
    // Device tags stay unique over the generated pages.
    let an = crate::analysis::Analysis::build(&prj);
    assert!(!an.issues.iter().any(|i| i.message().contains("main function placed")), "{:?}", an.issues.iter().map(|i| i.message()).collect::<Vec<_>>());
}

#[test]
fn problems_stop_the_generation() {
    let lib = library();
    let mut prj = Project::new_default();
    prj.configuration = Configuration { options: vec![option("STARTER", &["DOL", "SD"], "Y-D")], rules: vec![rule("Motor", "C", "", ""), rule("Pump", "", "", "X=1")], ..Default::default() };
    let p = problems(&prj.configuration, &lib);
    assert_eq!(p, vec!["Rule 1: Motor has no variant C", "Rule 2: no macro Pump", "Rule 2: Unknown option X", "Option STARTER: Y-D is not one of its choices"]);
    let before = prj.clone();
    assert!(generate(&mut prj, &lib).is_err());
    assert_eq!(prj, before);
    // Released generated pages are not thrown away.
    prj.configuration = Configuration { options: vec![], rules: vec![rule("Control", "", "", "")], ..Default::default() };
    generate(&mut prj, &lib).unwrap();
    prj.pages[1].locked = true;
    assert!(generate(&mut prj, &lib).unwrap_err().contains("released"));
}

#[test]
fn a_doubled_equals_sign_is_a_syntax_error() {
    let cfg = Configuration { options: vec![ConfigOption { name: "STARTER".into(), value: "DOL".into(), ..Default::default() }], ..Default::default() };
    assert!(cfg.holds("STARTER == DOL").unwrap_err().contains("needs OPTION=value"));
    assert!(cfg.holds("STARTER=DOL").unwrap());
}

/// The start page, then the pages of a motor rule that reads LINE and of a control rule that reads nothing.
fn two_rules(lib: &MacroLibrary) -> Project {
    let mut prj = Project::new_default();
    prj.configuration = Configuration { options: vec![option("LINE", &[], "L1")], rules: vec![rule("Motor", "", "NAME=Pump {LINE}", ""), rule("Control", "", "", "")], ..Default::default() };
    let g = generate(&mut prj, lib).unwrap();
    assert_eq!((g.removed, g.kept, g.pages.len()), (0, 0, 2));
    prj
}

/// Every object of the pages of the rules answers with its rule.
fn assert_named(prj: &Project, pages: &[(usize, &str)]) {
    for (i, key) in pages {
        let page = &prj.pages[*i];
        assert_eq!(page.made_by, Some(MadeBy { instance: 0, path: key.to_string() }));
        let items = crate::ops::all_ids(page);
        assert!(items.len() > 5);
        for id in items.into_iter().chain([page.id]) {
            let (on, b) = made_by(prj, id).unwrap().unwrap_or_else(|| panic!("{id} names no rule"));
            assert_eq!((on.id, b.made_by.as_ref()), (page.id, page.made_by.as_ref()));
        }
    }
    assert_eq!(made_by(prj, prj.pages[0].id), Some(None), "drawn by hand");
    assert_eq!(made_by(prj, u64::MAX), None);
}

#[test]
fn every_generated_object_names_its_rule() {
    let lib = library();
    let mut prj = two_rules(&lib);
    assert_named(&prj, &[(1, "rule1"), (2, "rule2")]);
    prj = Project::from_json(&prj.to_json()).unwrap();
    assert_named(&prj, &[(1, "rule1"), (2, "rule2")]);
    assert_eq!(generate(&mut prj, &lib).unwrap(), Generated { kept: 2, ..Default::default() });
    // A rule before them changes their numbers, not their keys.
    prj.configuration.rules.insert(0, rule("Control", "", "", ""));
    let (motor, control) = (prj.pages[1].clone(), prj.pages[2].clone());
    let g = generate(&mut prj, &lib).unwrap();
    assert_eq!((g.removed, g.kept, g.pages.len()), (0, 2, 1));
    assert!(prj.pages[2] == motor && prj.pages[3] == control, "its page comes before theirs");
    assert_named(&prj, &[(1, "rule3"), (2, "rule1"), (3, "rule2")]);
    assert_eq!(prj.configuration.rule(prj.pages[2].made_by.as_ref().unwrap()).unwrap().0, 2);
    // What is drawn on such a page belongs to no rule; the number of a wire does.
    let id = prj.new_id();
    let wire = prj.pages[2].wires[0].id;
    prj.pages[2].texts.push(TextItem { id, text: "by hand".into(), ..Default::default() });
    let point = prj.new_id();
    prj.pages[2].conn_defs.push(ConnDef { id: point, line: wire, hidden: true, ..Default::default() });
    assert_eq!(made_by(&prj, id), Some(None));
    assert!(made_by(&prj, point).unwrap().is_some());
}

#[test]
fn an_option_changes_only_the_pages_that_read_it() {
    let lib = library();
    let mut prj = two_rules(&lib);
    prj.pages[2].texts.push(TextItem { id: 900_000, text: "by hand".into(), ..Default::default() });
    let (motor, control) = (prj.pages[1].clone(), prj.pages[2].clone());
    let link = crate::model::integration::DocLink { number: "DOC-M".into(), ..Default::default() };
    prj.integration.page_links.insert(motor.id, link.clone());
    prj.configuration.options[0].value = "L2".into();
    let g = generate(&mut prj, &lib).unwrap();
    assert_eq!((g.removed, g.kept, g.pages), (1, 1, vec![motor.name.clone()]));
    assert_eq!(prj.pages[2], control);
    assert_eq!((prj.pages[1].description.as_str(), &prj.pages[1].name), ("Motor Pump L2", &motor.name));
    assert_eq!(prj.pages[1].macro_boxes[0].values, BTreeMap::from([("NAME".into(), "Pump L2".into())]), "the values it reads");
    assert_eq!(prj.integration.page_links.iter().collect::<Vec<_>>(), [(&prj.pages[1].id, &link)]);
}

#[test]
fn a_page_whose_items_an_option_switches_off_stays_too() {
    let lib = library();
    let mut prj = two_rules(&lib);
    let members = crate::ops::all_ids(&prj.pages[2]).into_iter().collect();
    prj.model_options.options.push(crate::options::ModelOption { name: "Control".into(), active: false, members, ..Default::default() });
    crate::options::settle(&mut prj);
    assert!(prj.pages[2].macro_boxes.is_empty() && prj.pages[2].generated_box().is_some());
    let before = prj.clone();
    assert_eq!(generate(&mut prj, &lib).unwrap().kept, 2);
    assert!(prj == before);
}

#[test]
fn a_changed_macro_replaces_its_pages() {
    let mut lib = library();
    let mut prj = two_rules(&lib);
    let control = prj.pages[2].clone();
    lib.macros.iter_mut().find(|m| m.name == "Motor").unwrap().page_description = "Drive {NAME}".into();
    let g = generate(&mut prj, &lib).unwrap();
    assert_eq!((g.removed, g.kept), (1, 1));
    assert_eq!((prj.pages[1].description.as_str(), &prj.pages[2]), ("Drive Pump L1", &control));
    lib.macros.iter_mut().find(|m| m.name == "Control").unwrap().clip.texts.push(TextItem { id: 1, text: "NEW".into(), ..Default::default() });
    let g = generate(&mut prj, &lib).unwrap();
    assert_eq!((g.removed, g.kept), (1, 1));
    assert!(prj.pages[2].texts.iter().any(|t| t.text == "NEW"));
}

#[test]
fn a_copied_page_has_no_rule_and_stays() {
    let lib = library();
    let mut prj = two_rules(&lib);
    crate::transfer::duplicate_pages(&mut prj, &[1], None).unwrap();
    let copy = prj.pages[2].clone();
    assert!(!copy.generated && copy.made_by.is_none() && copy.macro_boxes.is_empty() && !copy.symbols.is_empty());
    assert_eq!(made_by(&prj, copy.symbols[0].id), Some(None));
    prj.configuration.options[0].value = "L2".into();
    generate(&mut prj, &lib).unwrap();
    assert_eq!((prj.pages.len(), &prj.pages[2]), (4, &copy));
}

#[test]
fn pages_and_rules_of_older_versions_get_their_rule() {
    let lib = library();
    let mut prj = two_rules(&lib);
    for p in prj.pages.iter_mut().skip(1) {
        p.made_by = None;
        p.macro_boxes.clear();
    }
    // Two branches each added a rule: the keys are the same after the merge.
    prj.configuration.rules[1].key = "rule1".into();
    let names: Vec<String> = prj.pages.iter().map(|p| p.name.clone()).collect();
    let g = generate(&mut prj, &lib).unwrap();
    assert_eq!((g.removed, g.kept, g.pages.len()), (2, 0, 2));
    assert_eq!(prj.pages.iter().map(|p| p.name.clone()).collect::<Vec<_>>(), names);
    assert_named(&prj, &[(1, "rule1"), (2, "rule2")]);
    // The key of a deleted rule is not given again while its page is there.
    prj.configuration.rules.remove(1);
    assert_eq!(prj.new_rule_key(), "rule3");
    assert_eq!(generate(&mut prj, &lib).unwrap().removed, 1);
    assert_eq!((prj.pages.len(), prj.new_rule_key().as_str()), (2, "rule2"));
}

#[test]
fn the_values_a_macro_reads_are_those_of_all_its_variants_and_of_values() {
    let mut m = library().get("Motor").unwrap().clone();
    m.page_description = "{A-1}".into();
    // In tags too, which are stored in forms of their own.
    m.clip.symbols[0].set_tag("-{TAG}");
    m.clip.wires[0].set_cable("-{CABLE}");
    let given = |v: &[(&str, &str)]| v.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<BTreeMap<_, _>>();
    let read = m.values_read(&given(&[("A-1", "{B}"), ("B", "1"), ("C", "2"), ("CABLE", "W1"), ("NAME", "x"), ("TAG", "K1")]));
    assert_eq!(read, given(&[("A-1", "{B}"), ("B", "1"), ("CABLE", "W1"), ("NAME", "x"), ("TAG", "K1")]));
}

#[test]
fn a_page_drawn_by_hand_with_the_id_of_a_generated_one_stays() {
    let lib = library();
    let mut prj = two_rules(&lib);
    let mut own = prj.pages[2].clone();
    own.drop_provenance();
    own.id = prj.pages[1].id;
    prj.pages[0] = own.clone();
    prj.configuration.options[0].value = "L2".into();
    assert_eq!(generate(&mut prj, &lib).unwrap().removed, 1);
    assert_eq!((prj.pages.len(), &prj.pages[0], prj.pages[1].description.as_str()), (3, &own, "Motor Pump L2"));
    prj.configuration.rules.clear();
    generate(&mut prj, &lib).unwrap();
    assert_eq!(prj.pages, vec![own].into());
}

/// The editor generates with macros it saved itself, later with the library as read from its file.
#[test]
fn a_library_read_from_its_file_keeps_the_pages() {
    let demo = demo_project();
    let mut lib = MacroLibrary::default();
    for (i, page) in demo.pages.iter().enumerate().filter(|(_, p)| p.kind == PageKind::Schematic) {
        lib.upsert_variant(crate::macros::capture(&demo, i, None, &format!("Page {}", page.name)).unwrap(), "");
    }
    let mut prj = Project::new_default();
    prj.configuration.rules = lib.macros.iter().map(|m| rule(&m.name, "", "", "")).collect();
    let n = prj.configuration.rules.len();
    assert!(n > 2);
    generate(&mut prj, &lib).unwrap();
    prj.pages[1].texts.push(TextItem { id: 900_000, text: "by hand".into(), ..Default::default() });
    let lib = MacroLibrary::from_json(&lib.to_json()).unwrap();
    let mut prj = Project::from_json(&prj.to_json()).unwrap();
    let before = prj.clone();
    assert_eq!(generate(&mut prj, &lib).unwrap(), Generated { kept: n, ..Default::default() });
    assert!(prj == before);
}

#[test]
fn the_project_keeps_a_macro_with_parameters_its_pages_come_from() {
    let mut lib = library();
    let m = lib.macros.iter_mut().find(|m| m.name == "Motor").unwrap();
    m.parameters = serde_json::from_value(serde_json::json!([{"name": "size"}])).unwrap();
    let m = m.clone();
    let mut prj = Project::new_default();
    prj.configuration.rules = vec![rule("Motor", "", "size=true", "")];
    generate(&mut prj, &lib).unwrap();
    assert_eq!(crate::macros::kept(&prj, "Motor"), Some(&m));
    // Also where every page stays, as in a project generated before.
    prj.component_classes.clear();
    generate(&mut prj, &lib).unwrap();
    assert_eq!(crate::macros::kept(&prj, "Motor"), Some(&m));
}
