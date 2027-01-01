use super::*;
use crate::model::TextItem;
use crate::sample::demo_project;

#[test]
fn matching_case_and_whole_words() {
    let q = Query::new("pump");
    assert!(q.matches("Pump 1").unwrap() && q.matches("Waterpump").unwrap());
    let case = Query { case_sensitive: true, ..Query::new("pump") };
    assert!(!case.matches("Pump 1").unwrap());
    let word = Query { whole_word: true, ..Query::new("pump") };
    assert!(word.matches("Pump 1").unwrap() && !word.matches("Waterpump").unwrap() && !word.matches("pump_2").unwrap());
    assert_eq!(q.replace("Pump and pump", "Fan").unwrap(), Some("Fan and Fan".to_string()));
    assert_eq!(q.replace("motor", "Fan").unwrap(), None);
    assert!(!Query::new("").matches("anything").unwrap());
    assert_eq!(Query::new("ä").replace("Bär bär", "a").unwrap(), Some("Bar bar".to_string()));
}

#[test]
fn finds_devices_texts_and_terminals() {
    let prj = demo_project();
    let hits = find(&prj, &Query::new("-K1")).unwrap();
    assert!(hits.iter().any(|h| h.kind == Kind::Device && h.text == "-K1"));
    assert_eq!(hits.iter().filter(|h| h.kind == Kind::Device && h.text == "-K1").count(), 1, "one hit per device");
    let terminals = find(&prj, &Query { kinds: vec![Kind::Terminal], ..Query::new("-X1:") }).unwrap();
    assert_eq!(terminals.len(), 4);
    assert!(terminals.iter().all(|h| h.page.is_some() && h.item != 0));
    let parts = find(&prj, &Query { kinds: vec![Kind::Part], ..Query::new("GEN.") }).unwrap();
    assert!(!parts.is_empty());
    assert_eq!(Kind::from_code("wire_number"), Some(Kind::WireNumber));
    assert!(Kind::Text.replaceable() && !Kind::Device.replaceable());
}

#[test]
fn replace_changes_texts_but_not_released_pages() {
    let mut prj = demo_project();
    let page = prj.pages.iter().position(|p| p.symbols.iter().any(|s| !s.function_text.is_empty())).unwrap();
    let original = prj.pages[page].symbols.iter().find(|s| !s.function_text.is_empty()).unwrap().function_text.clone();
    let word = original.split_whitespace().next().unwrap().to_string();
    let q = Query { kinds: vec![Kind::FunctionText], ..Query::new(&word) };
    prj.pages.iter_mut().for_each(|p| p.locked = true);
    assert_eq!(replace(&mut prj, &q, "X"), Ok(0), "released pages stay");
    prj.pages.iter_mut().for_each(|p| p.locked = false);
    assert!(replace(&mut prj, &q, "XYZ").unwrap() > 0);
    assert!(find(&prj, &Query::new("XYZ")).unwrap().iter().any(|h| h.kind == Kind::FunctionText));
}

#[test]
fn matches_ignoring_case_keep_their_place_when_lower_case_changes_lengths() {
    // ẞ is one byte longer than ß, İ one byte shorter than its lower case form: the
    // lengths even out, the positions do not.
    let q = Query::new("ab");
    assert_eq!(q.replace("\u{1E9E}ab\u{130}", "x").unwrap(), Some("\u{1E9E}x\u{130}".to_string()));
    assert_eq!(Query::new("straße").replace("STRAẞE 1", "Weg").unwrap(), Some("Weg 1".to_string()));
    // A match that ends inside the lower case form of one character is none.
    assert_eq!(Query::new("i").replace("\u{130}", "x").unwrap(), None);
    let word = Query { whole_word: true, ..Query::new("ab") };
    assert!(word.matches("\u{1E9E} AB \u{130}").unwrap() && !word.matches("\u{1E9E}AB").unwrap());
}

#[test]
fn terminals_on_a_level_of_their_symbol_are_found_by_their_key() {
    let mut prj = demo_project();
    let t = crate::strips::terminals(&prj, "-X1")[0].clone();
    let mut upper = prj.pages[t.page].symbols[t.sym].clone();
    upper.id = prj.new_id();
    upper.level = Some(2);
    prj.pages[t.page].symbols.push(upper);
    let hits = find(&prj, &Query { kinds: vec![Kind::Terminal], ..Query::new("-X1:1@2") }).unwrap();
    assert_eq!(hits.iter().map(|h| h.text.as_str()).collect::<Vec<_>>(), ["-X1:1@2"]);
}

fn with_power() -> Project {
    use crate::properties::{self, DataType, Group, Object, ObjectClass, PropDef};
    let mut prj = demo_project();
    let def = PropDef {
        key: "user.drive_power".into(),
        name: "Drive power".into(),
        class: ObjectClass::Device,
        group: Group::Drive,
        ty: DataType::Quantity,
        unit_group: "power".into(),
        unit: "kW".into(),
        ..Default::default()
    };
    properties::define(&mut prj, def).unwrap();
    properties::set(&mut prj, &Object::Device("-K1".into()), "user.drive_power", "5,5 kW").unwrap();
    properties::set(&mut prj, &Object::Device("-Q1".into()), "user.drive_power", "1800 W").unwrap();
    prj
}

fn tags(prj: &Project, q: &Query) -> Vec<String> {
    find(prj, q).unwrap().into_iter().map(|h| h.text.split(':').next().unwrap_or_default().trim_start_matches("Device ").to_string()).collect()
}

#[test]
fn text_search_reads_the_values_of_defined_properties() {
    let prj = with_power();
    let hits = find(&prj, &Query { kinds: vec![Kind::Property], ..Query::new("5.5") }).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].kind, Kind::Property);
    assert!(hits[0].text.contains("-K1") && hits[0].text.contains("Drive power") && hits[0].text.contains("5.5 kW"), "{}", hits[0].text);
    assert!(hits[0].page.is_some() && hits[0].item != 0);
    // Without a kind it is part of the whole search; a value is no text to replace.
    assert!(find(&prj, &Query::new("5.5 kW")).unwrap().iter().any(|h| h.kind == Kind::Property));
    assert!(!Kind::Property.replaceable());
}

#[test]
fn a_named_property_is_compared_in_any_unit() {
    let prj = with_power();
    let q = |property: &str, compare: &str| Query { kinds: vec![Kind::Property], property: property.into(), compare: compare.into(), ..Default::default() };
    assert_eq!(tags(&prj, &q("user.drive_power", "> 2 kW")), ["-K1"]);
    assert_eq!(tags(&prj, &q("drive_power", "< 2000 W")), ["-Q1"]);
    assert_eq!(tags(&prj, &q("Drive power", ">= 1.8 kW")).len(), 2);
    // A built-in property by its name, a bare number in its own unit.
    assert!(check(&prj, &q("device.rated_power", "> 0")).is_ok());
    // Text of the named property only.
    assert_eq!(tags(&prj, &Query { property: "user.drive_power".into(), ..Query::new("1.8") }), ["-Q1"]);
}

#[test]
fn an_unknown_property_or_a_comparison_without_one_is_refused() {
    let prj = with_power();
    let bad = |property: &str, compare: &str| check(&prj, &Query { property: property.into(), compare: compare.into(), ..Query::new("x") });
    assert!(bad("no_such", "> 1 kW").unwrap_err().contains("no_such"));
    assert!(bad("", "> 1 kW").is_err());
    assert!(bad("user.drive_power", "> ").is_err());
    assert!(bad("user.drive_power", "> 1 kW").is_ok());
    // Such a query is refused, not answered with nothing.
    assert!(find(&prj, &Query { kinds: vec![Kind::Property], property: "no_such".into(), ..Query::new("x") }).is_err());
}

#[test]
fn finds_the_wire_number_of_a_definition_point() {
    use crate::geom::p;
    use crate::model::{ConnDef, Project, Wire};
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 10, a: p(40., 40.), b: p(80., 40.), ..Default::default() });
    prj.pages[0].conn_defs.push(ConnDef { id: 11, line: 10, t: 0.5, pos: p(60., 40.), number: "W7".into(), ..Default::default() });
    let hits = find(&prj, &Query { kinds: vec![Kind::WireNumber], ..Query::new("W7") }).unwrap();
    assert_eq!(hits.iter().map(|h| (h.item, h.text.as_str())).collect::<Vec<_>>(), [(10, "W7")]);
}

#[test]
fn switched_off_content_is_found_on_request_with_its_option() {
    use crate::options;
    let mut prj = demo_project();
    let (text, page) = (prj.new_id(), prj.pages[3].id);
    prj.pages[2].texts.push(TextItem { id: text, text: "Trace heating".into(), ..Default::default() });
    prj.pages[3].description = "Heating page".into();
    options::define(&mut prj, "Heating", "", "").unwrap();
    options::assign(&mut prj, "Heating", &[text, page]).unwrap();
    let q = Query::new("heating");
    assert_eq!(find(&prj, &q).unwrap().len(), 2);
    assert!(find_switched_off(&prj, &q).unwrap().is_empty(), "in effect");
    let name = prj.pages[2].name.clone();
    options::set_active(&mut prj, "Heating", false).unwrap();
    assert!(find(&prj, &q).unwrap().is_empty());
    let hits = find_switched_off(&prj, &q).unwrap();
    assert_eq!(hits.len(), 2, "{hits:?}");
    assert!(hits.iter().all(|h| h.option == "Heating"));
    assert!(hits.iter().any(|h| (h.kind, h.item, &h.page) == (Kind::Text, text, &name)) && hits.iter().any(|h| (h.kind, h.item) == (Kind::Page, 0)));
    // The name of the page that only holds the text is no hit: the page is in effect.
    assert!(find_switched_off(&prj, &Query { kinds: vec![Kind::Page], ..Query::new(&name) }).unwrap().iter().all(|h| h.page != name));
}

fn texts(prj: &Project, q: &Query) -> Vec<String> {
    find(prj, q).unwrap().into_iter().map(|h| h.text).collect()
}

/// Two pages of the structures =A1+L1 and =A1.B2+L2 with the devices -M1, -M12 and -KM1, a text and a cable each.
fn structured() -> Project {
    let mut prj = demo_project();
    let mut first = prj.pages.iter().find(|p| p.symbols.iter().any(|s| s.tag == "-K1")).unwrap().clone();
    let sample = first.symbols.iter().find(|s| s.tag == "-K1").unwrap().clone();
    first.symbols.clear();
    first.wires.clear();
    first.conn_defs.clear();
    prj = Project::default();
    let mut pages = Vec::new();
    for (function, location, prefix) in [("A1", "L1", "=A1+L1"), ("A1.B2", "L2", "=A1.B2+L2")] {
        let mut pg = first.clone();
        pg.id = prj.new_id();
        (pg.function, pg.location, pg.name) = (function.into(), location.into(), format!("P{}", pages.len()));
        for name in ["-M1", "-M12", "-KM1"] {
            pg.symbols.push(crate::model::SymbolInst { id: prj.new_id(), tag: format!("{prefix}{name}"), function_text: "Feed pump".into(), ..sample.clone() });
        }
        pg.texts = vec![TextItem { id: prj.new_id(), text: "Feed pump 12".into(), ..Default::default() }];
        pages.push(pg);
    }
    prj.pages = pages.into();
    prj
}

#[test]
fn a_pattern_with_a_structure_finds_only_the_tags_below_it() {
    let prj = structured();
    let devices = |text: &str, structure: &str| texts(&prj, &Query { mode: Mode::Wildcard, kinds: vec![Kind::Device], structure: structure.into(), ..Query::new(text) });
    assert_eq!(devices("M1*", ""), ["=A1+L1-M1", "=A1+L1-M12", "=A1.B2+L2-M1", "=A1.B2+L2-M12"]);
    assert_eq!(devices("M1*", "=A1.B2"), ["=A1.B2+L2-M1", "=A1.B2+L2-M12"]);
    assert_eq!(devices("M1*", "=A1").len(), 4, "a level above");
    assert_eq!(devices("-M1", "+L1"), ["=A1+L1-M1"]);
    assert_eq!(devices("M1?", "=A1+L1"), ["=A1+L1-M12"]);
    assert_eq!(devices("*M1", "+L1"), ["=A1+L1-M1", "=A1+L1-KM1"]);
    assert!(devices("M1*", "=A2").is_empty());
    assert!(check(&prj, &Query { structure: "A1".into(), ..Query::new("x") }).unwrap_err().contains("A1"));
}

#[test]
fn a_regular_expression_finds_and_replaces_with_its_groups_on_the_pages_given() {
    let mut prj = structured();
    let q = Query { mode: Mode::Regex, case_sensitive: true, pages: vec![prj.pages[1].id], kinds: vec![Kind::Text], ..Query::new(r"(\w+) pump (\d+)") };
    let hits = find(&prj, &q).unwrap();
    assert_eq!(hits.iter().map(|h| (h.page, h.text.as_str())).collect::<Vec<_>>(), [(Some(1), "Feed pump 12")]);
    assert_eq!(replace(&mut prj, &q, "P$2 ($1)"), Ok(1));
    assert_eq!((prj.pages[0].texts[0].text.as_str(), prj.pages[1].texts[0].text.as_str()), ("Feed pump 12", "P12 (Feed)"));
    let bad = Query { mode: Mode::Regex, ..Query::new("(M1") };
    assert!(find(&prj, &bad).unwrap_err().contains("(M1"));
    assert!(replace(&mut prj, &bad, "x").is_err());
}

#[test]
fn replacing_keeps_to_the_structure() {
    let mut prj = structured();
    let q = Query { structure: "+L2".into(), kinds: vec![Kind::FunctionText, Kind::Text], ..Query::new("pump") };
    assert_eq!(replace(&mut prj, &q, "fan"), Ok(4));
    assert!(prj.pages[0].symbols.iter().all(|s| s.function_text == "Feed pump") && prj.pages[1].symbols.iter().all(|s| s.function_text == "Feed fan"));
    // A dollar is a group only in a regular expression.
    assert_eq!(Query::new("fan").replace("fan", "$1"), Ok(Some("$1".into())));
}

#[test]
fn potentials_and_macro_boxes_are_found_by_name() {
    let mut prj = demo_project();
    let on_pages = texts(&prj, &Query { kinds: vec![Kind::Potential], ..Query::new("L1") });
    assert!(!on_pages.is_empty() && on_pages.iter().all(|t| t.contains("L1")));
    prj.potentials.push(crate::model::potentials::PotentialDef { name: "SPARE9".into(), ..Default::default() });
    let hits = find(&prj, &Query { kinds: vec![Kind::Potential], ..Query::new("spare9") }).unwrap();
    assert_eq!(hits.iter().map(|h| (h.page, h.item)).collect::<Vec<_>>(), [(None, 0)]);
    let (page, item) = prj.pages.iter().enumerate().find_map(|(i, p)| Some((i, p.symbols.first()?.id))).unwrap();
    prj.pages[page].macro_boxes.push(crate::model::macro_box::MacroBox { id: 1 << 40, name: "Motor starter".into(), items: vec![1 << 41, item], ..Default::default() });
    let hits = find(&prj, &Query { kinds: vec![Kind::Macro], ..Query::new("starter") }).unwrap();
    assert_eq!(hits.iter().map(|h| (h.page, h.item)).collect::<Vec<_>>(), [(Some(page), item)]);
}
