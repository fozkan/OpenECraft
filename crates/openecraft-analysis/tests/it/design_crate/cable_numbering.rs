use openecraft_core::cable_numbering::{self, apply, plan, Options};
use openecraft_core::geom::p;
use openecraft_core::model::*;
use openecraft_core::netlist::{connections, Connection, Netlist};
use std::collections::BTreeSet;

/// Cables with these tags, their definition lines one beside the other in this order.
fn project(tags: &[&str]) -> Project {
    let mut prj = Project::new_default();
    for (i, tag) in tags.iter().enumerate() {
        let (cable, line, x) = (prj.new_id(), prj.new_id(), 20.0 + 20.0 * i as f32);
        prj.cables.push(Cable { id: cable, tag: tag.to_string(), ..Default::default() });
        prj.pages[0].cable_defs.push(CableDef { id: line, a: p(x, 50.0), b: p(x + 10.0, 50.0), cable: tag.to_string(), ..Default::default() });
    }
    prj
}

fn drawn(prj: &Project) -> Vec<Connection> {
    connections(prj, &Netlist::build(prj, true), &Netlist::build(prj, false))
}

fn numbered(mut prj: Project, o: &Options) -> Vec<String> {
    let plan = plan(&prj, &drawn(&prj), o);
    apply(&mut prj, &plan);
    // The lines follow their cables.
    let tags: Vec<String> = prj.cables.iter().map(|c| c.tag.clone()).collect();
    assert_eq!(prj.pages[0].cable_defs.iter().map(|d| d.cable.clone()).collect::<Vec<_>>(), tags);
    tags
}

#[test]
fn only_open_tags_are_numbered_or_all_are() {
    let tags = ["-W1", "-W8", "-W?", "-W4", "-W2?"];
    assert_eq!(numbered(project(&tags), &Options { keep_existing: true, ..Default::default() }), ["-W1", "-W8", "-W2", "-W4", "-W3"]);
    assert_eq!(numbered(project(&tags), &Options::default()), ["-W1", "-W2", "-W3", "-W4", "-W5"]);
    assert_eq!(numbered(project(&tags), &Options { start: 20, step: 4, ..Default::default() }), ["-W20", "-W24", "-W28", "-W32", "-W36"]);
}

#[test]
fn identifying_letters_are_kept_or_replaced() {
    let tags = ["-WF9", "-WG1", "-WF?", "-WG7"];
    assert_eq!(numbered(project(&tags), &Options::default()), ["-WF1", "-WG1", "-WF2", "-WG2"], "kept unless told otherwise");
    assert_eq!(numbered(project(&tags), &Options { keep_letters: false, ..Default::default() }), ["-W1", "-W2", "-W3", "-W4"]);
}

#[test]
fn tags_change_places_and_each_structure_counts_on_its_own() {
    assert_eq!(numbered(project(&["-W2", "-W1"]), &Options::default()), ["-W1", "-W2"]);
    assert_eq!(numbered(project(&["=A1-W7", "=A2-W8", "=A1-W9"]), &Options::default()), ["=A1-W1", "=A2-W1", "=A1-W2"]);
}

#[test]
fn what_names_a_cable_follows_when_two_change_places() {
    let mut prj = project(&["-W2", "-W1"]);
    for (i, tag) in ["-W2", "-W1"].into_iter().enumerate() {
        let id = prj.new_id();
        let x = 20.0 + 20.0 * i as f32;
        prj.pages[0].wires.push(Wire { id, a: p(x, 100.0), b: p(x, 120.0), cable: tag.into(), core: "BK".into(), ..Default::default() });
        prj.field.route_mut(tag).via = vec![10 + i as u64];
    }
    let plan = plan(&prj, &drawn(&prj), &Options::default());
    apply(&mut prj, &plan);
    assert_eq!(prj.pages[0].wires.iter().map(|w| (w.cable.as_str(), w.core.as_str())).collect::<Vec<_>>(), [("-W1", "BK"), ("-W2", "BK")]);
    assert_eq!([prj.field.route_mut("-W1").via[0], prj.field.route_mut("-W2").via[0]], [10, 11]);
    let [first, second] = [prj.cables[0].id, prj.cables[1].id];
    assert_eq!([prj.pages[0].cable_defs[0].cable_ref.id(), prj.pages[0].cable_defs[1].cable_ref.id()], [Some(first), Some(second)], "bound to their rows");
}

#[test]
fn a_tag_a_device_has_too_goes_to_no_other_cable() {
    let with_device = |tags: &[&str], tag: &str| {
        let mut prj = project(tags);
        prj.devices.insert(tag.into(), DeviceData::default());
        prj
    };
    assert_eq!(numbered(with_device(&["-W2", "-W1"], "-W1"), &Options::default()), ["-W2", "-W3"]);
    assert_eq!(numbered(with_device(&["-W1", "-W5"], "-W1"), &Options::default()), ["-W1", "-W2"], "its own it may keep");
}

/// Every cable once more through the whole project took 15 s here.
#[test]
fn a_large_project_is_numbered_in_one_pass() {
    let mut prj = openecraft_core::sample::bench_project(500, 1);
    let plan = plan(&prj, &drawn(&prj), &Options { start: 7, ..Default::default() });
    assert!(plan.renamed.len() > 100);
    let started = std::time::Instant::now();
    apply(&mut prj, &plan);
    assert!(started.elapsed() < openecraft_base::timing::limit(std::time::Duration::from_secs(3)), "{:?}", started.elapsed());
}

#[test]
fn manual_cables_come_first_and_tags_in_use_and_released_cables_stay() {
    let mut prj = project(&["-W5", "-W6", "-W7"]);
    prj.cables[0].generated = true;
    assert_eq!(numbered(prj, &Options { manual_first: true, ..Default::default() }), ["-W3", "-W1", "-W2"]);
    let only = Options { only: BTreeSet::from(["-W6".to_string()]), start: 5, ..Default::default() };
    assert_eq!(numbered(project(&["-W5", "-W6", "-W7"]), &only), ["-W5", "-W6", "-W7"], "5 is taken, 6 is its own");
    let mut prj = project(&["-W5", "-W6"]);
    prj.pages[0].locked = true;
    assert_eq!(plan(&prj, &drawn(&prj), &Options::default()), cable_numbering::Plan { released: vec!["-W5".into(), "-W6".into()], ..Default::default() });
}
