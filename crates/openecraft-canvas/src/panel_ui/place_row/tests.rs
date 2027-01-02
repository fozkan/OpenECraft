use super::*;
use openecraft_core::model::DeviceData;
use openecraft_core::parts::{DrillingPattern, Part, PartRef};

fn project() -> Project {
    let mut prj = Project { next_id: 100, ..Default::default() };
    prj.parts.push(Part { number: "WIDE".into(), width: 40.0, height: 80.0, depth: 60.0, ..Default::default() });
    for n in 1..=5 {
        prj.devices.insert(format!("-K{n}"), DeviceData { parts: vec![PartRef { number: "WIDE".into(), count: 1, ..Default::default() }], ..Default::default() });
    }
    let rail = PanelItem { id: 1, kind: ItemKind::Rail, x: 50.0, y: 100.0, w: 150.0, h: 35.0, d: 7.5, ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 2, name: "+CAB1".into(), width: 600.0, height: 800.0, depth: 250.0, items: vec![rail], ..Default::default() });
    prj
}

#[test]
fn devices_are_chosen_with_ctrl_and_shift() {
    let listed: Vec<String> = panel::devices_to_place(&project()).into_iter().map(|d| d.tag).collect();
    assert_eq!(listed.len(), 5);
    let (none, ctrl, shift) = (egui::Modifiers::NONE, egui::Modifiers::COMMAND, egui::Modifiers::SHIFT);
    let mut ui = PanelUi { view: View::ThreeD, ..Default::default() };
    let row = |tags: &[&str]| Tool::PlaceRow(tags.iter().map(|t| t.to_string()).collect());
    ui.pick_to_place("-K4", &listed, none);
    assert!(ui.tool == Tool::PlaceDevice("-K4".into()) && ui.view == View::ThreeD);
    // Backwards to the second, in that order; a row is placed in the front view.
    ui.pick_to_place("-K2", &listed, shift);
    assert!(ui.tool == row(&["-K4", "-K3", "-K2"]) && ui.view == View::Front);
    ui.pick_to_place("-K5", &listed, ctrl);
    ui.pick_to_place("-K3", &listed, ctrl);
    assert_eq!(ui.tool, row(&["-K4", "-K2", "-K5"]));
    assert!(ui.placing("-K5") && !ui.placing("-K3"));
    ui.pick_to_place("-K1", &listed, none);
    assert_eq!(ui.tool, Tool::PlaceDevice("-K1".into()));
    ui.pick_to_place("-K1", &listed, ctrl);
    assert_eq!(ui.tool, Tool::Select);
    // In a room one by one.
    ui.in_room = true;
    ui.pick_to_place("-K1", &listed, none);
    ui.pick_to_place("-K2", &listed, ctrl);
    assert_eq!(ui.tool, Tool::PlaceDevice("-K2".into()));
}

#[test]
fn what_finds_no_room_stays_to_be_placed() {
    let mut prj = project();
    let mut ui = PanelUi::default();
    let tags: Vec<String> = (1..=5).map(|n| format!("-K{n}")).collect();
    ui.set_place_tool(tags.clone());
    // The preview is what a click places. The rail takes three of 40 mm.
    let ghost = ui.row_at(&prj, 0, &tags, p(70.0, 120.0));
    assert_eq!((ghost.items.len(), ghost.left.len()), (3, 2));
    ui.place_row(&mut prj, 0, &tags, p(70.0, 120.0));
    let placed: Vec<f32> = prj.layout.enclosures[0].items.iter().filter(|i| ui.selection.contains(&i.id)).map(|i| i.x).collect();
    assert_eq!(placed, ghost.items.iter().map(|i| i.x).collect::<Vec<_>>());
    assert_eq!(ui.tool, Tool::PlaceRow(vec!["-K4".into(), "-K5".into()]));
    ui.turn_row();
    assert_eq!(ui.place_options.to, End::Bottom);
}

#[test]
fn a_row_on_the_inside_of_the_door_goes_the_way_it_is_seen() {
    let prj = project();
    let tags: Vec<String> = (1..=2).map(|n| format!("-K{n}")).collect();
    for (door_inside, to_the_right) in [(false, true), (true, false)] {
        let ui = PanelUi { face: Face::Door, door_inside, ..Default::default() };
        let row = ui.row_at(&prj, 0, &tags, p(300.0, 400.0));
        assert_eq!(row.items.len(), 2);
        assert_eq!(row.items[0].x < row.items[1].x, to_the_right);
    }
}

#[test]
fn a_row_hangs_by_the_handle_chosen() {
    let prj = project();
    let tags = ["-K1".to_string()];
    let mut ui = PanelUi::default();
    assert_eq!(ui.row_at(&prj, 0, &tags, p(300.0, 400.0)).items[0].rect().center(), p(300.0, 400.0));
    ui.handle = Some("top_left".into());
    assert_eq!(ui.row_at(&prj, 0, &tags, p(300.0, 400.0)).items[0].rect().min, p(300.0, 400.0));
}

#[test]
fn the_options_count_in_a_cabinet_as_it_is_seen() {
    let mut ui = PanelUi { face: Face::Door, door_inside: true, ..Default::default() };
    ui.place_options = PlaceOptions { offset: p(10.0, 5.0), count: 3, ..Default::default() };
    let here = ui.options_here();
    assert_eq!((here.to, here.offset, here.count), (End::Left, p(-10.0, 5.0), 3));
    ui.door_inside = false;
    assert_eq!(ui.options_here(), ui.place_options);
    ui.in_room = true;
    assert_eq!(ui.options_here(), PlaceOptions::default());
}

#[test]
fn what_hangs_on_the_pointer_is_what_a_click_places() {
    let mut prj = project();
    let db = PartsDb::default();
    let mut ui = PanelUi::default();
    ui.set_tool(Tool::PlaceDevice("-K1".into()));
    assert!(ui.hang(&prj, &db, 0, Face::Plate, p(100.0, 120.0), 1.0).unwrap().options.is_none());
    ui.place_options.centred = true;
    let hung = ui.hang(&prj, &db, 0, Face::Plate, p(100.0, 120.0), 1.0).unwrap();
    // In the middle of the rail from 50 to 200.
    assert_eq!(hung.items().iter().map(|i| i.x).collect::<Vec<_>>(), [105.0]);
    ui.place_device(&mut prj, 0, "-K1", hung.at, Face::Plate, Some(&hung));
    assert_eq!(prj.layout.find_device("-K1").map(|(_, i)| (i.x, i.mounted_on)), Some((105.0, 1)));
    // More than there is room for.
    ui.place_options = PlaceOptions { count: 3, ..Default::default() };
    let lamp = PanelItem { kind: ItemKind::Accessory, x: 20.0, y: 500.0, w: 30.0, h: 30.0, d: 10.0, ..Default::default() };
    assert_eq!(ui.place_repeated(&mut prj, 0, vec![lamp]).len(), 1);
    assert!(ui.status.contains('3'));
}

#[test]
fn what_is_placed_is_fitted_with_the_drilling_pattern_chosen() {
    let mut prj = project();
    let pattern = |name: &str| DrillingPattern { name: name.into(), holes: vec![[10.0, 10.0]], ..Default::default() };
    prj.parts[0].mounting_data.patterns = vec![pattern("REAR"), pattern("TURNED")];
    let db = PartsDb::default();
    let mut ui = PanelUi { place_pattern: Some("REAR".into()), ..Default::default() };
    let of = |prj: &Project, tag: &str| prj.layout.find_device(tag).map(|(_, i)| i.pattern.clone());
    // With and without the other options.
    for (tag, centred) in [("-K1", false), ("-K2", true)] {
        ui.place_options.centred = centred;
        ui.set_tool(Tool::PlaceDevice(tag.into()));
        let hung = ui.hang(&prj, &db, 0, Face::Plate, p(400.0, 400.0), 1.0).unwrap();
        assert!(hung.items().iter().all(|i| i.pattern == "REAR"));
        ui.place_device(&mut prj, 0, tag, hung.at, Face::Plate, Some(&hung));
        assert_eq!(of(&prj, tag).as_deref(), Some("REAR"));
    }
    ui.place_options.centred = false;
    ui.place_row(&mut prj, 0, &["-K3".into(), "-K4".into()], p(300.0, 600.0));
    assert_eq!((of(&prj, "-K3"), of(&prj, "-K4")), (Some("REAR".into()), Some("REAR".into())));
    // One the part lacks leaves it with the part's own.
    ui.place_pattern = Some("FRONT".into());
    ui.place_row(&mut prj, 0, &["-K5".into()], p(300.0, 200.0));
    assert_eq!(of(&prj, "-K5").as_deref(), Some(""));
}

#[test]
fn what_is_placed_gets_the_clearances_typed_in() {
    let mut prj = project();
    let db = PartsDb::default();
    let clearances = OwnClearances { left: Some(10.0), ..Default::default() };
    let mut ui = PanelUi::default();
    ui.place_options.clearances = clearances;
    ui.set_tool(Tool::PlaceDevice("-K1".into()));
    let hung = ui.hang(&prj, &db, 0, Face::Plate, p(400.0, 400.0), 1.0).unwrap();
    ui.place_device(&mut prj, 0, "-K1", hung.at, Face::Plate, Some(&hung));
    assert_eq!(prj.layout.find_device("-K1").unwrap().1.clearances, clearances);
    let row = ui.row_at(&prj, 0, &["-K2".into(), "-K3".into()], p(300.0, 600.0)).items;
    assert_eq!(row[1].x - row[0].x, 50.0);
}
