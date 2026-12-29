use super::*;
use crate::app::plugins_ui::run_named;
use openecraft_api::Plugins;
use openecraft_core::plc_hw::Rack;

/// A station with rack 0 and the cards -A1 (CPU) to -A4 by slot, -A3 with two subdevices.
fn rack() -> (Session, u64) {
    let mut prj = Project::default();
    prj.plc.stations.push(Station { id: 1, name: "PLC1".into(), racks: vec![Rack { id: 2, number: "0".into(), ..Default::default() }], ..Default::default() });
    for (i, tag) in ["-A1", "-A2", "-A3", "-A4"].into_iter().enumerate() {
        let card = PlcCard { station: 1, rack: 2, slot: (i + 1).to_string(), cpu: i == 0, cpu_name: if i == 0 { "CPU1".into() } else { String::new() }, ..Default::default() };
        prj.plc_cards.insert(tag.into(), card);
    }
    prj.next_id = 10;
    (Session::new(prj, None), 2)
}

fn order(s: &Session, rack: u64) -> Vec<String> {
    plc_hw::rack_rows(&s.prj, rack).into_iter().map(|r| r.card).collect()
}

/// The rack table: a card moved up and down is one undo step each, the first and the last row go no further, and the
/// rack is numbered in the order of its table.
#[test]
fn the_rack_table_moves_cards_and_numbers_the_rack_one_step_each() {
    let plugins = Plugins::new(Vec::<String>::new());
    let (mut s, rack) = rack();
    assert_eq!(order(&s, rack), ["-A1", "-A2", "-A3", "-A4"]);
    assert_eq!(plc_hw::rack_rows(&s.prj, rack)[0].roles, ["CPU"]);
    assert!(move_args(&s.prj, "-A1", true).is_none() && move_args(&s.prj, "-A4", false).is_none());
    let args = move_args(&s.prj, "-A4", true).unwrap();
    run_named(&mut s, &plugins, "move_plc_card", args).unwrap();
    assert_eq!(order(&s, rack), ["-A1", "-A2", "-A4", "-A3"]);
    let args = move_args(&s.prj, "-A1", false).unwrap();
    run_named(&mut s, &plugins, "move_plc_card", args).unwrap();
    assert_eq!(order(&s, rack), ["-A2", "-A1", "-A4", "-A3"]);
    s.undo();
    assert_eq!(order(&s, rack), ["-A1", "-A2", "-A4", "-A3"], "one move is one step");
    let args = move_args(&s.prj, "-A2", false).unwrap();
    run_named(&mut s, &plugins, "move_plc_card", args).unwrap();
    assert_eq!(order(&s, rack), ["-A1", "-A4", "-A2", "-A3"]);
    run_named(&mut s, &plugins, "number_rack", json!({ "station": "PLC1", "number": "0", "start": 10, "step": 2 })).unwrap();
    let slots: Vec<String> = plc_hw::rack_rows(&s.prj, rack).into_iter().map(|r| r.slot).collect();
    assert_eq!(slots, ["10", "12", "14", "16"]);
    s.undo();
    assert_eq!(s.prj.plc_cards["-A4"].slot, "4", "numbering is one step");
    assert_eq!(order(&s, rack), ["-A1", "-A4", "-A2", "-A3"]);
}

/// A text typed in the PLC tab of a device is not taken for the device selected before the field was left.
#[test]
fn a_text_typed_for_a_device_does_not_go_to_the_next_one() {
    use crate::app::testkit::{click, frame};
    let (s, _) = rack();
    let ctx = egui::Context::default();
    let mut out = Edits::default();
    click(&ctx, "CPU1", egui::Modifiers::NONE, &mut |ui: &mut egui::Ui| plc_properties(&s.prj, ui, "-A1", &mut out));
    frame(&ctx, vec![egui::Event::Text("X".into())], &mut |ui: &mut egui::Ui| plc_properties(&s.prj, ui, "-A1", &mut out));
    for _ in 0..3 {
        frame(&ctx, Vec::new(), &mut |ui: &mut egui::Ui| plc_properties(&s.prj, ui, "-A2", &mut out));
    }
    assert!(out.steps.is_empty());
}

/// Somebody deletes the station while the menu of its rack is open: the pane shows the first station, whose rack has the
/// same number, and the menu closes.
#[test]
fn the_menu_of_a_rack_is_not_for_the_rack_of_that_number_in_another_station() {
    use crate::test_steps::{row_menu, shown_now};
    let made = |stations: &[(u64, &str)]| {
        let mut prj = Project::default();
        for &(id, name) in stations {
            prj.plc.stations.push(Station { id, name: name.into(), racks: vec![Rack { id: id + 1, number: "R7".into(), ..Default::default() }], ..Default::default() });
            prj.plc_cards.insert(format!("-A{id}"), PlcCard { station: id, rack: id + 1, slot: "1".into(), ..Default::default() });
        }
        prj.next_id = 100;
        Session::new(prj, None)
    };
    let plugins = Plugins::new(Vec::<String>::new());
    // The rack in the list of the racks, then the choice above the rack table.
    for (n, entry) in [(0, tr("Remove")), (1, tr("Number the slots"))] {
        let session = std::cell::RefCell::new(made(&[(1, "K1"), (3, "K2")]));
        let mut st = PlcUi { station: "K2".into(), rename: "K2".into(), rack: "R7".into(), ..Default::default() };
        let ctx = egui::Context::default();
        let mut pane = |ui: &mut egui::Ui| _ = plc_hw_pane(&mut session.borrow_mut(), &plugins, &mut st, &[], ui);
        let menu = row_menu(&ctx, "R7", n, &mut pane);
        assert!(menu.iter().any(|t| t == entry), "{menu:?}");
        let count = |texts: &[String]| texts.iter().filter(|t| *t == entry).count();
        let open = count(&shown_now(&ctx, &mut pane));
        *session.borrow_mut() = made(&[(1, "K1")]);
        assert_eq!(count(&shown_now(&ctx, &mut pane)), open - 1, "{entry}: the buttons of the pane stay, the menu does not");
    }
}
