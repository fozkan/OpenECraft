use super::*;
use crate::macro_class::instances::{create, pin, set_values, Given};
use crate::macros::MacroLibrary;
use crate::model::Section;
use serde_json::{from_value, json};

/// The pump station of the plan: a supply, a feeder for each pump, star-delta above 5.5 kW, and a switched heater.
pub(super) fn library() -> MacroLibrary {
    let page = |name: &str, tag: &str| {
        json!({
            "name": name, "kind": "Page", "page_description": format!("{name} {{number}}"),
            "clip": {
                "symbols": [{"id": 1, "sym": "no_contact", "tag": tag, "pos": {"x": 40.0, "y": 40.0}}],
                "wires": [{"id": 2, "a": {"x": 80.0, "y": 40.0}, "b": {"x": 80.0, "y": 60.0}}],
                "texts": [{"id": 3, "text": "{number}", "size": 2.5}]
            }
        })
    };
    let mut feeder = page("Pump feeder", "-M1");
    feeder["variant"] = json!("DOL");
    let mut star = page("Star-delta", "-M1");
    star["name"] = json!("SD");
    star["clip"]["symbols"].as_array_mut().unwrap().push(json!({"id": 4, "sym": "no_contact", "tag": "-K1", "pos": {"x": 60.0, "y": 40.0}}));
    feeder["variants"] = json!([star]);
    let station = json!({
        "name": "Pump station",
        "parameters": [
            {"name": "pumps", "kind": "number", "default": "2"},
            {"name": "power", "kind": "number", "default": "4"},
            {"name": "heater", "kind": "bool", "default": "false"}
        ],
        "components": [
            {"key": "supply", "macro": "Supply"},
            {"key": "pump", "macro": "Pump feeder", "count": "pumps",
             "values": {"number": "index", "variant": "if(power > 5.5, \"SD\", \"DOL\")"},
             "structure": {"location": "join(\"\", \"P\", index)"}},
            {"key": "heater", "macro": "Heater", "enable": "heater"}
        ]
    });
    from_value(json!({"macros": [station, page("Supply", "-Q1"), feeder, page("Heater", "-E1")]})).unwrap()
}

pub(super) fn given(list: &[(&str, &str)]) -> Given {
    list.iter().map(|(k, v)| (k.to_string(), Some(v.to_string()))).collect()
}

pub(super) fn set(prj: &mut Project, id: u64, list: &[(&str, &str)]) {
    set_values(prj, id, &given(list), &Given::new()).unwrap();
}

pub(super) fn station(prj: &mut Project, name: &str, function: &str) -> u64 {
    let id = create(prj, &library(), name, "Pump station").unwrap();
    set_values(prj, id, &Given::new(), &given(&[("function", function)])).unwrap();
    id
}

/// An empty project with the station generated.
pub(super) fn generated() -> (Project, u64) {
    let mut prj = Project::new_default();
    let id = station(&mut prj, "North", "PU1");
    generate(&mut prj, id).unwrap();
    (prj, id)
}

pub(super) fn paths(made: &[Made]) -> Vec<&str> {
    made.iter().map(|m| m.path.as_str()).collect()
}

/// The components of the pages in their order, `-` for one of the user.
pub(super) fn order(prj: &Project) -> Vec<&str> {
    prj.pages.iter().map(|p| p.made_by.as_ref().map_or("-", |by| by.path.as_str())).collect()
}

pub(super) fn page<'a>(prj: &'a Project, path: &str) -> &'a Page {
    prj.pages.iter().find(|p| p.made_by.as_ref().is_some_and(|by| by.path == path)).unwrap()
}

#[test]
fn a_station_gives_its_pages_and_a_second_run_nothing() {
    let mut prj = Project::new_default();
    let id = station(&mut prj, "North", "PU1");
    set(&mut prj, id, &[("pumps", "3")]);
    let run = generate(&mut prj, id).unwrap();
    assert_eq!((paths(&run.inserted), run.changed.len(), run.errors.len()), (vec!["supply", "pump[1]", "pump[2]", "pump[3]"], 0, 0));
    assert_eq!(order(&prj), ["-", "supply", "pump[1]", "pump[2]", "pump[3]"]);
    let names: Vec<&str> = prj.pages.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["1", "2", "3", "4", "5"]);
    let second = page(&prj, "pump[2]");
    assert_eq!((second.function.as_str(), second.location.as_str(), second.description.as_str(), second.texts[0].text.as_str()), ("PU1", "P2", "Pump feeder 2", "2"));
    assert_eq!(second.symbols[0].tag, "=PU1+P2-M1", "the tag moves into the structure of the page");
    assert_eq!(page(&prj, "supply").symbols[0].tag, "=PU1-Q1");
    // Every object names its component.
    for p in &prj.pages[1..] {
        let by = Some(MadeBy { instance: id, path: p.made_by.clone().unwrap().path });
        assert!(ops::all_ids(p).len() == 3 && p.generated);
        for x in ops::all_ids(p).into_iter().chain([p.id]) {
            assert_eq!(super::super::made_by(&prj, x).unwrap().unwrap().1.made_by, by);
        }
    }
    let before = prj.clone();
    assert_eq!(generate(&mut prj, id).unwrap(), Run::default());
    assert!(prj == before && prj.next_id == before.next_id);
    let mut read = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(generate(&mut read, id).unwrap(), Run::default());
}

#[test]
fn a_run_inserts_changes_and_deletes_what_no_longer_fits_and_nothing_else() {
    let (mut prj, id) = generated();
    let (first, second) = (page(&prj, "pump[1]").clone(), page(&prj, "pump[2]").clone());
    let others = (prj.pages[0].clone(), page(&prj, "supply").clone());
    // Star-delta, one pump more and the heater.
    set(&mut prj, id, &[("power", "7.5"), ("pumps", "3"), ("heater", "true")]);
    let run = generate(&mut prj, id).unwrap();
    assert_eq!((paths(&run.inserted), paths(&run.changed), run.deleted.len(), run.conflicts.len()), (vec!["pump[3]", "heater"], vec!["pump[1]", "pump[2]"], 0, 0));
    assert!((&prj.pages[0], page(&prj, "supply")) == (&others.0, &others.1));
    for (was, path, number) in [(first, "pump[1]", 1), (second, "pump[2]", 2)] {
        let now = page(&prj, path);
        assert_eq!((now.id, &now.name, now.description.as_str(), now.symbols.len()), (was.id, &was.name, format!("Star-delta {number}").as_str(), 2));
        assert_eq!((now.symbols[0].id, &now.symbols[0].tag, now.generated_box().unwrap().variant.as_str()), (was.symbols[0].id, &was.symbols[0].tag, "SD"));
    }
    let third = page(&prj, "pump[3]");
    assert_eq!((third.symbols.len(), third.description.as_str(), third.generated_box().unwrap().variant.as_str()), (2, "Star-delta 3", "SD"));
    assert_eq!(generate(&mut prj, id).unwrap(), Run::default());
    // A page that was deleted comes back between its neighbours, also those that are not generated; one of a component that is switched off goes.
    prj.pages.retain(|p| p.component_of(id) != Some("pump[3]") && p.component_of(id) != Some("supply"));
    pin(&mut prj, id, "pump[2]", Some(Pin::Off)).unwrap();
    pin(&mut prj, id, "pump[1]", Some(Pin::Detached)).unwrap();
    let run = generate(&mut prj, id).unwrap();
    assert_eq!((paths(&run.inserted), paths(&run.deleted), run.changed.len()), (vec!["supply", "pump[3]"], vec!["pump[2]"], 0));
    assert_eq!(order(&prj), ["-", "supply", "pump[1]", "pump[3]", "heater"]);
    // A newer macro, and one pump less.
    let (mut prj, id) = generated();
    set(&mut prj, id, &[("pumps", "1")]);
    let mut lib = library();
    lib.macros[1].clip.texts[0].text = "New".into();
    macro_boxes::update_macro(&mut prj, &lib, Some("Supply"));
    let run = generate(&mut prj, id).unwrap();
    assert_eq!((paths(&run.changed), paths(&run.deleted)), (vec!["supply"], vec!["pump[2]"]));
    assert_eq!(page(&prj, "supply").texts[0].text, "New");
}

#[test]
fn a_component_that_fails_stops_itself_only() {
    let mut prj = Project::new_default();
    let id = station(&mut prj, "North", "PU1");
    set(&mut prj, id, &[("heater", "true")]);
    generate(&mut prj, id).unwrap();
    let mut m = macros::kept(&prj, "Pump station").unwrap().clone();
    let put = |prj: &mut Project, m: &Macro| *prj.component_classes.iter_mut().find(|k| k.name == m.name).unwrap() = m.clone().into();
    // The number of pumps fails: their pages stay.
    m.components[1].count = "pumps / 0".into();
    put(&mut prj, &m);
    prj.pages.retain(|p| p.component_of(id) != Some("heater"));
    let run = generate(&mut prj, id).unwrap();
    assert_eq!((paths(&run.inserted), run.deleted.len(), run.errors.len(), run.errors[0].0.as_str()), (vec!["heater"], 0, 1, "pump"));
    // A structure identifier no page can have.
    m.components[1].count = "3".into();
    m.components[1].structure.insert("location".into(), "if(index = 3, \"P 3\", join(\"\", \"P\", index))".into());
    put(&mut prj, &m);
    let run = generate(&mut prj, id).unwrap();
    assert_eq!((run.inserted.len(), run.changed.len(), run.errors.len(), run.errors[0].0.as_str()), (0, 0, 1, "pump[3]"));
}

#[test]
fn a_macro_of_the_standards_of_the_project_works_in_a_configuration_as_in_a_rule() {
    let mut prj = Project::new_default();
    let mut supply = library().macros[1].clone();
    supply.page_description = "Supply of acme".into();
    prj.standards.libraries.entry("acme".into()).or_default().component_class.push(supply.into());
    prj.standards.order = vec!["acme".into()];
    let id = station(&mut prj, "North", "PU1");
    assert!(macros::kept(&prj, "Supply").is_none(), "it stays in its standard alone");
    let run = generate(&mut prj, id).unwrap();
    assert_eq!((paths(&run.inserted), run.errors.len()), (vec!["supply", "pump[1]", "pump[2]"], 0));
    let supply = page(&prj, "supply");
    assert_eq!(supply.description, "Supply of acme");
    assert_eq!(supply.generated_box().unwrap().children.len(), 2, "its symbol and its text");
    assert_eq!(generate(&mut prj, id).unwrap(), Run::default());
}

#[test]
fn the_pages_come_into_the_section_of_the_configuration() {
    let mut prj = Project::new_default();
    let (a, b) = (sections::add(&mut prj, 0, "Pumps"), sections::add(&mut prj, 0, "Other"));
    for section in [a, b] {
        let mut page = Page::new(prj.new_id(), &sections::next_page_name(&prj, section), "", crate::model::PageKind::Schematic);
        page.section = section;
        prj.pages.push(page);
    }
    let id = station(&mut prj, "North", "PU1");
    let into = |prj: &mut Project, s: u64| prj.configuration.instances[0].section = s;
    into(&mut prj, a);
    generate(&mut prj, id).unwrap();
    let names = |prj: &Project| prj.pages.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&prj), ["1", "1.1", "1.2", "1.3", "1.4", "2.1"]);
    // Another section afterwards: only new pages come there.
    into(&mut prj, b);
    set(&mut prj, id, &[("pumps", "3")]);
    generate(&mut prj, id).unwrap();
    assert_eq!(order(&prj), ["-", "-", "supply", "pump[1]", "pump[2]", "-", "pump[3]"]);
    // A section without pages, and none: the top level.
    let c = Section { id: prj.new_id(), number: "0".into(), ..Default::default() };
    prj.sections.insert(0, c.clone());
    prj.pages.retain(|p| p.made_by.is_none());
    into(&mut prj, c.id);
    set(&mut prj, id, &[("pumps", "0")]);
    generate(&mut prj, id).unwrap();
    assert_eq!(names(&prj), ["1", "0.1", "1.1", "2.1"]);
    prj.pages.retain(|p| p.made_by.is_none());
    into(&mut prj, 0);
    generate(&mut prj, id).unwrap();
    assert_eq!((order(&prj), prj.pages[1].section), (vec!["-", "supply", "-", "-"], 0));
}

#[test]
fn rules_and_configurations_leave_the_pages_of_each_other_alone() {
    let (mut prj, id) = generated();
    let south = station(&mut prj, "South", "PU2");
    generate(&mut prj, south).unwrap();
    assert_eq!(page(&prj, "supply").component_of(south), None);
    prj.pages[2].locked = true;
    let own = prj.pages.clone();
    prj.configuration.rules.push(crate::config::Rule { macro_name: "Heater".into(), ..Default::default() });
    let run = crate::config::generate(&mut prj, &library()).unwrap();
    assert_eq!((run.removed, run.kept, run.pages.len()), (0, 0, 1));
    assert_eq!(prj.pages[0..own.len()], own[0..own.len()]);
    for id in [id, south] {
        assert_eq!(generate(&mut prj, id).unwrap(), Run::default());
    }
    prj.configuration.rules.clear();
    assert_eq!(crate::config::generate(&mut prj, &library()).unwrap().removed, 1);
    assert_eq!(prj.pages, own);
}

#[test]
fn a_page_a_project_option_switches_off_is_not_generated_again() {
    let (mut prj, id) = generated();
    let members = [page(&prj, "pump[1]").id].into();
    prj.model_options.options.push(crate::options::ModelOption { name: "One".into(), active: false, members, ..Default::default() });
    crate::options::settle(&mut prj);
    assert_eq!(order(&prj), ["-", "supply", "pump[2]"]);
    let before = prj.clone();
    assert_eq!(generate(&mut prj, id).unwrap(), Run::default());
    assert!(prj == before);
    assert!(delete(&mut prj, id, Some(Pages::Delete)).unwrap_err().contains("switch"));
    assert!(prj == before);
    assert_eq!(delete(&mut prj, id, Some(Pages::Keep)).unwrap().len(), 3);
    assert!(prj.whole_pages().all(|p| !p.generated && p.made_by.is_none() && p.generated_box().is_none()));
}

#[test]
fn a_configuration_is_deleted_with_or_without_its_pages() {
    let (prj, id) = generated();
    let refused = |mut prj: Project, pages| {
        let before = prj.clone();
        let e = delete(&mut prj, id, pages).unwrap_err();
        assert!(prj == before);
        e
    };
    assert!(refused(prj.clone(), None).contains("North"));
    let mut released = prj.clone();
    released.pages[2].locked = true;
    refused(released.clone(), Some(Pages::Keep));
    refused(released, Some(Pages::Delete));
    let mut kept = prj.clone();
    assert_eq!(delete(&mut kept, id, Some(Pages::Keep)).unwrap(), ["2", "3", "4"]);
    assert!(kept.configuration.instances.is_empty() && kept.pages.len() == 4 && kept.pages.iter().all(|p| !p.generated && p.macro_boxes.is_empty()));
    // The last page leaves an empty one.
    let mut gone = prj.clone();
    gone.pages.remove(0);
    delete(&mut gone, id, Some(Pages::Delete)).unwrap();
    assert!(gone.pages.len() == 1 && gone.pages[0].is_empty() && !gone.pages[0].generated);
    // Without pages nothing is asked.
    let mut plain = Project::new_default();
    let id = station(&mut plain, "North", "PU1");
    assert!(delete(&mut plain, id, None).unwrap().is_empty());
}

#[test]
fn the_page_of_a_detached_component_belongs_to_the_user() {
    let (mut prj, id) = generated();
    pin(&mut prj, id, "pump[2]", Some(Pin::Detached)).unwrap();
    set(&mut prj, id, &[("pumps", "1")]);
    assert_eq!(generate(&mut prj, id).unwrap(), Run::default(), "also when the component is gone");
    let own = page(&prj, "pump[2]").clone();
    assert_eq!(delete(&mut prj, id, Some(Pages::Delete)).unwrap(), ["2", "3"]);
    assert_eq!((prj.pages.len(), prj.pages[1].id, &prj.pages[1].symbols), (2, own.id, &own.symbols));
    assert!(!prj.pages[1].generated && prj.pages[1].made_by.is_none() && prj.pages[1].macro_boxes.is_empty());
}

#[test]
fn a_page_has_the_structure_of_the_variant_that_is_drawn() {
    let mut lib = library();
    let feeder = &mut lib.macros[2];
    feeder.parameters = from_value(json!([{"name": "size", "default": "1"}])).unwrap();
    feeder.clip.installation = "MAIN".into();
    feeder.variants[0].clip.installation = "SDELTA".into();
    let mut prj = Project::new_default();
    let id = create(&mut prj, &lib, "North", "Pump station").unwrap();
    set(&mut prj, id, &[("power", "7.5")]);
    generate(&mut prj, id).unwrap();
    let first = page(&prj, "pump[1]");
    assert_eq!((first.installation.as_str(), first.location.as_str()), ("SDELTA", "P1"));
}

#[test]
fn a_page_of_a_macro_with_parameters_has_its_children() {
    let mut lib = library();
    lib.macros[1].parameters = from_value(json!([{"name": "size", "default": "1"}])).unwrap();
    let mut prj = Project::new_default();
    let id = create(&mut prj, &lib, "North", "Pump station").unwrap();
    generate(&mut prj, id).unwrap();
    let supply = page(&prj, "supply");
    let items = &supply.generated_box().unwrap().children;
    assert!(items.values().any(|c| c.item == supply.symbols[0].id), "{items:?}");
    assert_eq!(generate(&mut prj, id).unwrap(), Run::default());
}

/// Of a copy of the project whose numbers went on differently.
#[test]
fn pages_taken_from_another_project_stay_with_their_configuration() {
    use crate::compare::{diff, take_all, Item, Section};
    let all = |a: &Project, b: &Project| diff(a, b).into_iter().filter(|d| d.kind != crate::revision::ChangeKind::Added).map(|d| d.item).collect::<Vec<_>>();
    let base = Project::new_default();
    let mut from = base.clone();
    let north = station(&mut from, "North", "PU1");
    generate(&mut from, north).unwrap();
    // The id of the configuration names a text here.
    let mut to = base.clone();
    to.pages[0].texts.push(crate::model::TextItem { id: north, text: "Mine".into(), ..Default::default() });
    to.next_id = from.next_id;
    let items: Vec<Item> = all(&to, &from).into_iter().filter(|i| *i != Item::Page(to.pages[0].id)).collect();
    take_all(&mut to, &from, &items);
    let here = to.configuration.instances[0].id;
    assert_ne!(here, north);
    let pages = to.pages.len();
    let run = generate(&mut to, here).unwrap();
    assert!(run.inserted.is_empty() && to.pages.len() == pages, "{:?}", paths(&run.inserted));
    // Taken once more it keeps the id it got.
    let kept = to.pages.clone();
    take_all(&mut to, &from, &[Item::Section(Section::Configuration)]);
    assert_eq!((to.configuration.instances[0].id, &to.pages), (here, &kept));

    // Another configuration of the same id: the pages taken alone are none of its.
    let mut other = base.clone();
    let south = station(&mut other, "South", "PU2");
    assert_eq!(south, north);
    let taken: Vec<Item> = from.pages.iter().filter(|p| p.made_by.is_some()).map(|p| Item::Page(p.id)).collect();
    take_all(&mut other, &from, &taken);
    assert!(other.pages.len() > taken.len() && other.pages.iter().all(|p| p.made_by.is_none() && p.generated_box().is_none()));
    // The configurator taken alone does not get the pages of the one it replaces.
    let mut other = base.clone();
    let south = station(&mut other, "South", "PU2");
    generate(&mut other, south).unwrap();
    take_all(&mut other, &from, &[Item::Section(Section::Configuration)]);
    let id = other.configuration.instances[0].id;
    assert!(id != south && other.pages.iter().all(|p| p.component_of(id).is_none()));
    // Not either when it comes again after a change: the id is free, but the pages still name it.
    let mut later = from.clone();
    set_values(&mut later, north, &Given::new(), &given(&[("function", "PU3")])).unwrap();
    take_all(&mut other, &later, &[Item::Section(Section::Configuration)]);
    let id = other.configuration.instances[0].id;
    assert!(id != south && other.pages.iter().all(|p| p.component_of(id).is_none()));
}

#[test]
fn configurations_without_structure_identifiers_are_told_by_their_names() {
    use crate::compare::{take_all, Item, Section};
    let base = Project::new_default();
    let (mut from, mut to) = (base.clone(), base);
    let north = create(&mut from, &library(), "North", "Pump station").unwrap();
    let south = create(&mut to, &library(), "South", "Pump station").unwrap();
    assert_eq!(north, south);
    generate(&mut to, south).unwrap();
    take_all(&mut to, &from, &[Item::Section(Section::Configuration)]);
    let id = to.configuration.instances[0].id;
    assert!(id != south && to.pages.iter().all(|p| p.component_of(id).is_none()));
}

#[test]
fn a_configuration_that_comes_back_has_its_pages_again() {
    use crate::compare::{take, Item, Section};
    let (base, id) = generated();
    let mut prj = base.clone();
    let part = Item::Section(Section::Configuration);
    take(&mut prj, &Project::new_default(), &part);
    assert!(prj.configuration.instances.is_empty());
    take(&mut prj, &base, &part);
    assert_eq!(prj.configuration.instances[0].id, id);
    assert!(generate(&mut prj, id).unwrap().inserted.is_empty());
}

#[test]
fn a_taken_page_whose_items_got_other_ids_still_follows() {
    use crate::compare::{diff, take_all};
    let base = Project::new_default();
    let mut from = base.clone();
    let north = station(&mut from, "North", "PU1");
    generate(&mut from, north).unwrap();
    // The project gave none of these ids yet: the items get others.
    let mut to = base;
    let items: Vec<_> = diff(&to, &from).into_iter().filter(|d| d.kind != crate::revision::ChangeKind::Added).map(|d| d.item).collect();
    take_all(&mut to, &from, &items);
    let id = to.configuration.instances[0].id;
    let ids = |prj: &Project| page(prj, "pump[2]").symbols.iter().map(|s| s.id).collect::<Vec<_>>();
    assert_ne!(ids(&to), ids(&from));
    set(&mut to, id, &[("pumps", "1"), ("power", "7.5")]);
    let run = generate(&mut to, id).unwrap();
    assert_eq!((paths(&run.changed), paths(&run.deleted), run.conflicts.len()), (vec!["pump[1]"], vec!["pump[2]"], 0), "{run:?}");
}

#[test]
fn a_configuration_taken_back_keeps_its_section_and_pages_when_both_were_renamed() {
    use crate::compare::{take, Item, Section as Part};
    let (mut old, id) = generated();
    let section = old.new_id();
    old.sections.push(Section { id: section, number: "1".into(), ..Default::default() });
    old.configuration.instances[0].section = section;
    let mut now = old.clone();
    now.sections[0].number = "2".into();
    now.configuration.instances[0].name = "North 1".into();
    let pages = now.pages.clone();
    take(&mut now, &old, &Item::Section(Part::Configuration));
    assert_eq!((&now.configuration, &now.pages), (&old.configuration, &pages));
    assert_eq!(now.configuration.instances[0].id, id);
}
