use super::*;
use crate::bill::{groups, nested, GroupBy, Line};
use crate::builtin_analysis;
use openecraft_core::geom::p;
use openecraft_core::panel::{MountingPlane, PanelItem};
use openecraft_core::sample;

fn lines(prj: &Project, by: GroupBy) -> Vec<Line> {
    groups(prj, &builtin_analysis(prj), by).into_iter().flat_map(|g| g.lines).collect()
}

fn of<'a>(lines: &'a [Line], part: &str) -> &'a [Place] {
    lines.iter().find(|l| l.part == part && !l.places.is_empty()).map_or(&[], |l| &l.places)
}

/// What the report names an enclosure or a cable for can be gone to, and no place counts what the report does not.
#[test]
fn the_places_are_those_the_report_counts() {
    use openecraft_core::parts::mechanics::RAIL_STANDOFF;
    use openecraft_core::production::BUSBAR_HOLDER;
    for mut prj in std::iter::once(sample::demo_project()).chain(sample::EXAMPLES.iter().take(4).map(|e| (e.build)())) {
        // Its screws are counted by the program.
        prj.layout.hardware = false;
        let all = lines(&prj, GroupBy::None);
        for l in &all {
            assert!(l.places.iter().all(|at| l.others.contains(&at.owner)), "{}", l.part);
            let pieces: f32 = l.places.iter().filter(|at| at.counted != Counted::Length).map(|at| at.quantity).sum();
            assert!(pieces <= l.quantity + 1e-2, "{}: {pieces} of {}", l.part, l.quantity);
            if [RAIL_STANDOFF, BUSBAR_HOLDER].contains(&l.part.as_str()) {
                continue;
            }
            for name in &l.others {
                let known = prj.layout.enclosures.iter().any(|e| e.name == *name && !e.is_room());
                assert!(!known || l.places.iter().any(|at| at.owner == *name), "{} in {name}", l.part);
            }
        }
        assert_eq!(all.iter().flat_map(|l| &l.places).filter(|at| matches!(at.at, At::Cable(_))).count(), prj.cables.iter().filter(|c| !c.part.is_empty()).count());
    }
}

#[test]
fn each_place_tells_where_its_part_is_stored_and_what_counts_it() {
    let prj = sample::demo_project();
    let all = lines(&prj, GroupBy::None);
    let e = &prj.layout.enclosures[0];
    let body = &of(&all, panel::ENCLOSURE_PART)[0];
    assert_eq!((body.at, body.quantity, body.counted, body.command()), (At::Enclosure(e.id), 1.0, Counted::Each, Some("set_enclosure")));
    let rails = of(&all, panel::RAIL_PART);
    let held: Vec<At> = e.items.iter().filter(|i| i.part == panel::RAIL_PART).map(|i| At::Item(e.id, i.id)).collect();
    assert_eq!(rails.iter().map(|r| r.at).collect::<Vec<_>>(), held);
    assert!(rails.iter().all(|r| r.counted == Counted::Length && (r.quantity - 0.43).abs() < 1e-3 && r.command() == Some("set_panel_item")));
    let cable = &of(&all, "GEN.CBL-4G1.5")[0];
    assert_eq!((cable.title().as_str(), cable.quantity_text().as_str(), cable.command()), ("-W1", "15 m", Some("apply_cable_part")));
}

#[test]
fn what_is_left_out_of_the_bill_has_no_place() {
    let mut prj = sample::demo_project();
    let e = &mut prj.layout.enclosures[0];
    e.bom_excluded = true;
    e.items.iter_mut().filter(|i| i.part == panel::RAIL_PART).for_each(|i| i.bom_excluded = true);
    let found = by_part(&prj);
    assert!(!found.contains_key(panel::ENCLOSURE_PART) && !found.contains_key(panel::RAIL_PART));
    assert!(found.contains_key(panel::DUCT_PART));
}

#[test]
fn the_parts_a_system_gives_an_enclosure_cannot_be_replaced_there() {
    let mut prj = Project::default();
    let mut e = panel::new_enclosure(&mut prj, "", "+CAB1");
    let bayed = panel::SYSTEMS.iter().find(|s| s.data.bayable).unwrap();
    panel::apply_system(&mut e, bayed.id(), Some((800.0, 2000.0, 600.0)));
    e.planes.push(MountingPlane { id: 77, name: "Door plate".into(), part: "ZZ-PLATE".into(), ..Default::default() });
    e.items.push(PanelItem { id: 78, kind: ItemKind::Accessory, part: "ZZ-LAMP".into(), ..Default::default() });
    let id = e.id;
    prj.layout.enclosures.push(e);
    let found = by_part(&prj);
    let all: Vec<&Place> = found.values().flatten().collect();
    let replaced: Vec<At> = all.iter().filter(|at| at.command().is_some()).map(|at| at.at).collect();
    assert!([At::Enclosure(id), At::Plane(id, 77), At::Item(id, 78)].iter().all(|at| replaced.contains(at)) && replaced.len() == 3, "{replaced:?}");
    assert!(all.iter().filter(|at| at.command().is_none()).count() > 1, "its side panels and its rear wall");
    assert_eq!(found["ZZ-PLATE"][0].title(), "+CAB1 · Door plate");
}

#[test]
fn a_cable_without_a_length_is_unknown_by_the_metre_and_one_else() {
    let mut prj = sample::demo_project();
    prj.cables[0].length = 0.0;
    let part = prj.cables[0].part.clone();
    for (unit, text) in [("m", "?"), ("", "1")] {
        prj.parts.iter_mut().filter(|p| p.number == part).for_each(|p| p.quantity_unit = unit.into());
        assert_eq!(by_part(&prj)[&part][0].quantity_text(), text, "{unit}");
    }
}

/// A line in pieces for each location keeps its places once.
#[test]
fn a_split_line_has_its_places_where_no_device_needs_it() {
    let mut prj = sample::demo_project();
    let data = openecraft_core::model::DeviceData { parts: vec![openecraft_core::parts::PartRef { number: panel::RAIL_PART.into(), count: 2, total: true, ..Default::default() }], ..Default::default() };
    prj.devices.insert("=A1+L1-Z1".into(), data);
    prj.sync_device_ids();
    let pieces: Vec<(Vec<String>, usize, usize)> = nested(&prj, &builtin_analysis(&prj), &[GroupBy::Location])
        .into_iter()
        .flat_map(|g| g.lines.into_iter().map(move |l| (g.path.clone(), l)))
        .filter(|(_, l)| l.part == panel::RAIL_PART)
        .map(|(path, l)| (path, l.uses.len(), l.places.len()))
        .collect();
    assert_eq!(pieces, [(vec!["+L1".to_string()], 1, 0), (vec![String::new()], 0, 3)]);
    let item = panel::new_profile(&mut prj, ItemKind::Rail, "", p(0.0, 0.0), p(100.0, 0.0));
    prj.layout.enclosures[0].items.push(item);
    assert!(!by_part(&prj).contains_key(""), "nothing is counted without a part");
}
