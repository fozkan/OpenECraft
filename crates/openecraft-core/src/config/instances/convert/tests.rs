use super::super::tests::{given, library, page, paths};
use super::*;
use crate::config;
use crate::macro_class::instances::{set_values, Given};
use crate::model::TextItem;
use serde_json::{from_value, json};

fn option(name: &str, choices: &[&str], value: &str) -> ConfigOption {
    ConfigOption { name: name.into(), choices: choices.iter().map(|c| c.to_string()).collect(), value: value.into() }
}

fn rule(m: &str, variant: &str, values: &str, condition: &str) -> Rule {
    Rule { macro_name: m.into(), variant: variant.into(), values: values.into(), condition: condition.into(), ..Default::default() }
}

/// A feeder that is DOL or star-delta, and a heater, with their pages.
fn configurator() -> Project {
    let mut prj = Project::new_default();
    prj.configuration.options = vec![option("STARTER", &["DOL", "SD"], "DOL"), option("LINE", &[], "L1"), option("heater", &["yes", "no"], "yes")];
    prj.configuration.rules = vec![
        rule("Pump feeder", "", "number=Pump {LINE}, {LINE}", "STARTER=DOL"),
        rule("Pump feeder", "SD", "number=Pump {LINE}", "STARTER=SD & LINE!=L9"),
        rule("Heater", "", "number=7", "heater=yes"),
    ];
    assert_eq!(config::generate(&mut prj, &library()).unwrap().pages.len(), 2);
    prj
}

fn set(prj: &mut Project, id: u64, list: &[(&str, &str)]) {
    set_values(prj, id, &given(list), &Given::new()).unwrap();
}

/// The page without what names its generator.
fn drawn(p: &Page) -> Page {
    let mut p = p.clone();
    p.drop_provenance();
    p
}

/// Converts `prj` and checks that nothing on a page changed, and that nothing is to be done when nothing was before.
fn converts(prj: &Project, lib: &MacroLibrary) -> (Project, Converted) {
    let mut next = prj.clone();
    let done = convert(&mut next, lib, None).unwrap();
    assert!(next.whole_pages().map(drawn).eq(prj.whole_pages().map(drawn)));
    assert!((&next.devices, &next.cables, &next.names) == (&prj.devices, &prj.cables, &prj.names));
    assert!(next.configuration.rules.is_empty() && next.whole_pages().all(|p| !p.is_of_rules()));
    if done.outdated.is_empty() {
        assert_eq!(plan(&next, done.instance, &BTreeSet::new(), &BTreeSet::new()).unwrap(), Run::default());
    }
    (next, done)
}

/// Refused with the project as it was, for this reason.
fn refused(prj: &Project, lib: &MacroLibrary) -> String {
    let mut next = prj.clone();
    let e = convert(&mut next, lib, None).unwrap_err();
    assert!(next == *prj && next.next_id == prj.next_id);
    e
}

#[test]
fn three_rules_convert_and_the_next_run_does_nothing() {
    let prj = configurator();
    let (mut now, done) = converts(&prj, &library());
    assert_eq!(done.renamed, [("STARTER".to_string(), "starter".to_string()), ("LINE".into(), "line".into())]);
    assert_eq!((paths(&done.pages), done.outdated.len(), done.kept_options.len(), now.configuration.options.len()), (vec!["rule1", "rule3"], 0, 0, 0));
    let i = &now.configuration.instances[0];
    assert_eq!((i.id, i.name.as_str(), i.macro_name.as_str()), (done.instance, NAME, NAME));
    let m = macros::kept(&now, NAME).unwrap();
    let rules: Vec<(&str, &str, &str)> = m.components.iter().map(|c| (c.key.as_str(), c.enable.as_str(), c.values["number"].as_str())).collect();
    assert_eq!(rules, [
        ("rule1", "starter = \"DOL\"", "\"Pump \" & line & \", \" & line"),
        ("rule2", "starter = \"SD\" and line <> \"L9\"", "\"Pump \" & line"),
        ("rule3", "heater = \"yes\"", "\"7\""),
    ]);
    assert_eq!(m.components[1].values[VARIANT], "\"SD\"");
    // Every object names its component, also after saving and opening.
    now = Project::from_json(&now.to_json()).unwrap();
    assert_eq!(generate(&mut now, done.instance).unwrap(), Run::default());
    let by = Some(MadeBy { instance: done.instance, path: "rule1".into() });
    assert!(ops::all_ids(&now.pages[1]).into_iter().all(|id| config::made_by(&now, id).unwrap().unwrap().1.made_by == by));
    // The rules have nothing left to take away.
    assert_eq!(config::generate(&mut now, &library()).unwrap(), config::Generated::default());
    assert_eq!(now.pages.len(), 3);
    // It then follows as every configuration does: the heater goes, the starter is that of the other rule.
    set(&mut now, done.instance, &[("starter", "SD"), ("line", "L2"), ("heater", "no")]);
    let run = generate(&mut now, done.instance).unwrap();
    assert_eq!((paths(&run.inserted), paths(&run.deleted), run.conflicts.len()), (vec!["rule2"], vec!["rule1", "rule3"], 0));
    assert_eq!((page(&now, "rule2").description.as_str(), page(&now, "rule2").symbols.len()), ("Star-delta Pump L2", 2));
}

#[test]
fn what_was_changed_by_hand_is_known_after_the_conversion() {
    let mut prj = configurator();
    let id = prj.new_id();
    let feeder = &mut prj.pages[1];
    feeder.texts[0].text = "Kitchen pump".into();
    feeder.texts.push(TextItem { id, text: "Mine".into(), ..Default::default() });
    // An item that was deleted.
    let gone = prj.pages[2].texts.remove(0).id;
    let (symbol, name) = (prj.pages[1].symbols[0].clone(), prj.pages[1].name.clone());
    let (mut now, done) = converts(&prj, &library());
    assert!(now.pages[2].generated_box().unwrap().children.values().any(|c| c.item == gone));
    set(&mut now, done.instance, &[("line", "L2")]);
    let run = generate(&mut now, done.instance).unwrap();
    assert_eq!((paths(&run.changed), run.conflicts.len(), run.edits.len(), run.edits[0].name.as_str()), (vec!["rule1"], 0, 1, "Kitchen pump"));
    let feeder = page(&now, "rule1");
    let texts: Vec<&str> = feeder.texts.iter().map(|t| t.text.as_str()).collect();
    assert_eq!((texts, feeder.description.as_str(), &feeder.name), (vec!["Kitchen pump", "Mine"], "Pump feeder Pump L2, L2", &name));
    assert_eq!((feeder.symbols[0].id, &feeder.symbols[0].tag), (symbol.id, &symbol.tag));
    // A page with something of the user is not deleted either.
    set(&mut now, done.instance, &[("starter", "SD"), ("heater", "no")]);
    let run = generate(&mut now, done.instance).unwrap();
    assert_eq!((paths(&run.inserted), run.deleted.len(), run.conflicts.len()), (vec!["rule2"], 0, 2));
}

#[test]
fn a_value_set_by_hand_on_a_strip_in_a_cabinet_is_known_after_the_conversion() {
    use crate::panel::{Enclosure, PanelItem};
    use crate::properties::{self, Object};
    const SITE: &str = "device.mounting_site";
    let mut lib = library();
    lib.macros[3].clip = from_value(json!({
        "symbols": [{"id": 1, "sym": "term", "tag": "-X1", "label": "1", "pos": {"x": 40.0, "y": 40.0}}],
        "devices": {"-X1": {"values": {SITE: "Field {number}"}}}
    }))
    .unwrap();
    let mut prj = Project::new_default();
    prj.configuration.options = vec![option("LINE", &[], "L1")];
    prj.configuration.rules = vec![rule("Heater", "", "number={LINE}", "")];
    config::generate(&mut prj, &lib).unwrap();
    let tag = prj.pages.last().unwrap().symbols[0].tag.clone();
    let strip = Object::Device(tag.clone());
    assert_eq!(properties::get(&prj, &strip, SITE), "Field L1");
    prj.layout.enclosures.push(Enclosure { items: vec![PanelItem { tag, ..Default::default() }], ..Default::default() });
    properties::set(&mut prj, &strip, SITE, "Cabinet 2").unwrap();
    let (mut now, done) = converts(&prj, &lib);
    set(&mut now, done.instance, &[("line", "L2")]);
    let run = generate(&mut now, done.instance).unwrap();
    assert_eq!((run.changed.len(), run.conflicts.len()), (0, 1), "{run:?}");
    assert_eq!(properties::get(&now, &strip, SITE), "Cabinet 2");
}

/// Generated from whole pages with devices, cables and wires, and numbered since.
#[test]
fn generated_demo_pages_count_as_unchanged() {
    let demo = crate::sample::demo_project();
    let mut lib = MacroLibrary::default();
    for (i, _) in demo.pages.iter().enumerate().filter(|(_, p)| p.kind == PageKind::Schematic && !ops::all_ids(p).is_empty()) {
        lib.macros.push(macros::capture(&demo, i, None, &format!("Page {i}")).unwrap());
    }
    let mut prj = Project::new_default();
    prj.configuration.rules = lib.macros.iter().map(|m| rule(&m.name, "", "", "")).collect();
    config::generate(&mut prj, &lib).unwrap();
    let (now, done) = converts(&prj, &lib);
    assert!(done.pages.len() > 2 && done.outdated.is_empty());
    for p in now.pages.iter().filter(|p| p.generated) {
        assert!(!by_hand::is_changed(&now, p) && !by_hand::has_own(&now, p), "{}", p.description);
        let rows: Vec<String> = by_hand::rows(&now, p).into_iter().filter(|r| r.by_hand).map(|r| r.tag).collect();
        assert!(rows.is_empty(), "{}: {rows:?}", p.description);
    }
}

#[test]
fn conditions_hold_as_before() {
    let options = [option("A b", &[], ""), option("LET", &[], ""), option("a_b", &[], "")];
    let conditions = [
        "", " & ", "A b=x", "A b!=x", "A b = x | y ", "A b!=x|y", "A b=", "A b!=", "A b=|x", "A b=2", "A b=a=b", "A b=\"q\"\\n", "A b=true", "A b=x & LET!=1|2 & a_b=",
        "A b=x|y & LET=x", "A b!=a -- b", "A b=ä", "A b=X",
    ];
    let values = ["", "x", "y", "X", "2", "2.0", "02", "a=b", "\"q\"\\n", "true", "1", "a -- b", "ä", "a  -- b"];
    let mut held = 0;
    for condition in conditions {
        for value in values {
            for other in ["x", "1", ""] {
                let mut prj = Project::new_default();
                prj.configuration.options = options.to_vec();
                prj.configuration.options[0].value = value.into();
                prj.configuration.options[1].value = other.into();
                prj.configuration.rules = vec![rule("Heater", "", "", condition)];
                let before = prj.configuration.holds(condition).unwrap();
                let done = convert(&mut prj, &library(), None).unwrap();
                let tree = instances::tree(&prj, &prj.configuration.instances[0]).unwrap();
                assert_eq!(tree[1].state, if before { State::On } else { State::Off }, "{condition} with {value:?} and {other:?}");
                assert_eq!(done.renamed, [("A b".to_string(), "a_b_2".to_string()), ("LET".into(), "let_2".into())]);
                held += usize::from(before);
            }
        }
    }
    assert!(held > 100);
}

#[test]
fn a_condition_is_kept_for_the_values_an_option_does_not_have_now() {
    let (mut now, done) = converts(&configurator(), &library());
    let mut before = configurator();
    for starter in ["DOL", "SD"] {
        for line in ["L1", "L9", ""] {
            for heater in ["yes", "no"] {
                for (o, v) in before.configuration.options.iter_mut().zip([starter, line, heater]) {
                    o.value = v.into();
                }
                set(&mut now, done.instance, &[("starter", starter), ("line", line), ("heater", heater)]);
                let mut old = before.clone();
                config::generate(&mut old, &library()).unwrap();
                let mut new = now.clone();
                generate(&mut new, done.instance).unwrap();
                let shown = |prj: &Project| {
                    let mut pages: Vec<_> = prj.pages.iter().filter(|p| p.generated).map(|p| (p.made_by.clone().unwrap().path, p.description.clone(), p.texts[0].text.clone(), p.symbols.len())).collect();
                    pages.sort();
                    pages
                };
                assert_eq!(shown(&new), shown(&old), "{starter} {line} {heater}");
            }
        }
    }
    // A choice there was not is none now.
    assert!(set_values(&mut now, done.instance, &given(&[("starter", "Soft")]), &Given::new()).is_err());
}

#[test]
fn options_get_words_and_fill_the_placeholders_of_their_names() {
    let word = |names: &[&str]| words(names.iter().copied(), "option", &[INDEX, PART, VARIANT]);
    assert_eq!(word(&["a", "A", "a_2", "IF", "part", "Index", "1.5 kW", "Ä", "_", "x y", "Größe"]), ["a", "a_3", "a_2", "if_2", "part_2", "index_2", "option_1_5_kw", "option", "option_2", "x_y", "gr__e"]);
    // The option is read by its name, without a value of the rule.
    let mut prj = Project::new_default();
    let mut lib = library();
    lib.macros[1].clip.texts[0].text = "{MOTOR 1}: {number}".into();
    prj.configuration.options = vec![option("MOTOR 1", &[], "M"), option("OTHER", &[], "x")];
    prj.configuration.rules = vec![rule("Supply", "", "number=\"{OTHER}\\", "")];
    config::generate(&mut prj, &lib).unwrap();
    let (mut now, done) = converts(&prj, &lib);
    set(&mut now, done.instance, &[("motor_1", ""), ("other", "y")]);
    generate(&mut now, done.instance).unwrap();
    assert_eq!(now.pages[1].texts[0].text, ": \"y\\");
}

#[test]
fn a_refusal_names_every_reason_and_changes_nothing() {
    let lib = library();
    let ready = configurator();
    let with = |f: &dyn Fn(&mut Project)| {
        let mut prj = ready.clone();
        f(&mut prj);
        refused(&prj, &lib)
    };
    let e = with(&|p| p.configuration.rules.extend([rule("Gone", "", "", "STARTER=SD"), rule("Lost", "", "", "")]));
    assert!(e.contains("Gone") && e.contains("Lost"), "{e}");
    assert!(with(&|p| p.configuration.rules.clear()).contains("no rules"));
    // Read only when the clause before it holds, so that a run does not find it.
    let e = with(&|p| p.configuration.rules[0].condition = "STARTER=SD & COLOUR=red".into());
    assert!(e.contains("Rule 1") && e.contains("COLOUR"), "{e}");
    assert!(with(&|p| p.configuration.options[1].value = "L1 ".into()).contains("LINE"));
    assert!(with(&|p| p.configuration.options[1].value = "{number}".into()).contains("LINE"));
    // A value that is none of the choices, which the rules took.
    let e = with(&|p| p.configuration.options[0].value = "Soft".into());
    assert!(e.contains("STARTER") && e.contains("Soft"), "{e}");
    assert!(with(&|p| p.configuration.options.push(option("LINE", &[], "L2"))).contains("LINE"));
    assert!(with(&|p| p.configuration.rules[1].values = "number={A {LINE}}".into()).contains("Rule 2"));
    // A value that only another value reads: the rule filled it in, a component would not.
    let e = with(&|p| p.configuration.rules[1].values = "number={size}; size=3".into());
    assert!(e.contains("Rule 2") && e.contains("Pump feeder"), "{e}");
    assert!(with(&|p| p.pages[1].locked = true).contains(&ready.pages[1].name));
    // A page from before the pages named their rules.
    let e = with(&|p| {
        p.pages[2].made_by = None;
        p.pages[2].macro_boxes.clear();
    });
    assert!(e.contains("Page 3"), "{e}");
    let mut taken = ready.clone();
    assert!(convert(&mut taken, &lib, Some("Heater")).unwrap_err().contains("Heater") && taken == ready);
    // A macro that contains others: the rule inserts its own page only.
    let mut nested = lib.clone();
    nested.macros[3].components = vec![Component { key: "supply".into(), macro_name: "Supply".into(), ..Default::default() }];
    let mut prj = ready.clone();
    prj.configuration.rules[2].values.clear();
    assert!(refused(&prj, &nested).contains("Rule 3"));
    // The value variant is a placeholder for the rule, the choice of the drawing for a component.
    let mut placeholder = lib.clone();
    placeholder.macros[2].variants[0].clip.texts[0].text = "{variant}".into();
    assert!(refused(&prj, &placeholder).contains("Rule 2"));
}

#[test]
fn an_outdated_configurator_converts_and_the_next_run_catches_up() {
    let mut prj = configurator();
    prj.configuration.options[1].value = "L2".into();
    // Its rule is gone, and its key is no word.
    let stale = |p: &mut Page| {
        p.made_by.as_mut().unwrap().path = "Rule 9".into();
        p.generated_box_mut().unwrap().made_by.as_mut().unwrap().path = "Rule 9".into();
    };
    stale(&mut prj.pages[2]);
    prj.configuration.rules[0].key = "Main rule".into();
    prj.pages[1].made_by.as_mut().unwrap().path = "Main rule".into();
    prj.pages[1].generated_box_mut().unwrap().made_by.as_mut().unwrap().path = "Main rule".into();
    let (mut now, done) = converts(&prj, &library());
    assert_eq!((paths(&done.pages), paths(&done.outdated)), (vec!["main_rule", "Rule 9"], vec!["main_rule", "Rule 9"]));
    let run = generate(&mut now, done.instance).unwrap();
    assert_eq!((paths(&run.changed), paths(&run.deleted), paths(&run.inserted), run.conflicts.len()), (vec!["main_rule"], vec!["Rule 9"], vec!["rule3"], 0));
    assert_eq!((now.pages[1].id, now.pages[1].description.as_str()), (prj.pages[1].id, "Pump feeder Pump L2, L2"));
    // The macro changed since: what was drawn from the old one is not known, so nothing is written over.
    let prj = configurator();
    let mut lib = library();
    lib.macros[3].clip.texts[0].text = "New {number}".into();
    let (mut now, done) = converts(&prj, &lib);
    assert_eq!(paths(&done.outdated), ["rule3"]);
    let run = generate(&mut now, done.instance).unwrap();
    assert_eq!((run.conflicts.len(), paths(&run.changed).len()), (1, 0));
    assert!(now.pages.iter().map(drawn).eq(prj.pages.iter().map(drawn)));
}

#[test]
fn pages_and_boxes_a_project_option_switches_off_convert_too() {
    use crate::options::{settle, ModelOption};
    let mut prj = configurator();
    let page_off = [prj.pages[1].id].into();
    let items_off = ops::all_ids(&prj.pages[2]).into_iter().collect();
    let off = |name: &str, members, condition: &str| ModelOption { name: name.into(), active: false, members, condition: condition.into(), ..Default::default() };
    prj.model_options.options = vec![off("Page", page_off, "LINE=L7 & heater=no"), off("Items", items_off, "")];
    settle(&mut prj);
    assert!(prj.pages.len() == 2 && prj.pages[1].macro_boxes.is_empty());
    let (now, done) = converts(&prj, &library());
    assert_eq!((paths(&done.pages), done.outdated.len()), (vec!["rule3", "rule1"], 0));
    // The options a condition reads stay as they are.
    assert_eq!(done.kept_options, ["LINE", "heater"]);
    assert_eq!(crate::options::by_conditions(&now), crate::options::by_conditions(&prj));
}

#[test]
fn the_variant_of_a_macro_with_parameters_becomes_a_value() {
    let mut lib = library();
    lib.macros[2].parameters = from_value(json!([{"name": "size", "kind": "number", "default": "1"}])).unwrap();
    let mut prj = Project::new_default();
    prj.configuration.options = vec![option("SIZE", &[], "3.0")];
    prj.configuration.rules = vec![rule("Pump feeder", "SD", "size={SIZE}; number=1", ""), rule("Pump feeder", "", "number=2", "")];
    config::generate(&mut prj, &lib).unwrap();
    assert_eq!(prj.pages[1].generated_box().unwrap().variant, "SD");
    // The project keeps this macro: no library is needed.
    let (mut now, done) = converts(&prj, &MacroLibrary::default());
    assert!(done.outdated.is_empty());
    let b = page(&now, "rule1").generated_box().unwrap();
    assert_eq!((b.variant.as_str(), b.values[VARIANT].as_str(), b.children.is_empty()), ("", "SD", false));
    // An outdated one too: its page follows in place.
    prj.configuration.options[0].value = "4".into();
    let (mut later, again) = converts(&prj, &MacroLibrary::default());
    assert_eq!(paths(&again.outdated), ["rule1"]);
    set(&mut now, done.instance, &[("size", "4")]);
    for (prj, id) in [(&mut now, done.instance), (&mut later, again.instance)] {
        let run = generate(prj, id).unwrap();
        assert_eq!((paths(&run.changed), run.conflicts.len()), (vec!["rule1"], 0));
        assert_eq!(page(prj, "rule1").symbols.len(), 2);
    }
    // The rule and a value both name it.
    prj.configuration.rules[0].values.push_str("; variant=DOL");
    assert!(refused(&prj, &lib).contains("Rule 1"));
}

#[test]
fn a_rule_with_a_macro_of_a_standard_converts() {
    let mut lib = library();
    let heater = lib.macros.pop().unwrap();
    let mut prj = Project::new_default();
    prj.standards.libraries.entry("acme".into()).or_default().component_class.push(heater.into());
    prj.standards.order = vec!["acme".into()];
    prj.configuration.rules = vec![rule("Supply", "", "number=1", ""), rule("Heater", "", "number=7", "")];
    config::generate(&mut prj, &lib).unwrap();
    let (now, done) = converts(&prj, &lib);
    assert_eq!((paths(&done.pages), done.outdated.len()), (vec!["rule1", "rule2"], 0));
    assert!(macros::kept(&now, "Heater").is_none(), "it stays in its standard alone");
    assert!(!page(&now, "rule2").generated_box().unwrap().prints.is_empty());
    // The name of a macro of a standard is taken.
    assert!(convert(&mut prj, &lib, Some("Heater")).is_err());
}

#[test]
fn a_second_conversion_gets_another_name() {
    let mut prj = configurator();
    convert(&mut prj, &library(), None).unwrap();
    prj.configuration.rules = vec![rule("Supply", "", "number=1", "")];
    config::generate(&mut prj, &library()).unwrap();
    let before = prj.pages.clone();
    let done = convert(&mut prj, &library(), None).unwrap();
    assert_eq!((prj.configuration.instances[1].name.as_str(), done.pages.len()), ("Configurator 2", 1));
    assert_eq!(prj.pages[..3], before[..3]);
}
