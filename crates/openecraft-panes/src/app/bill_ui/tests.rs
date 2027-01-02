use super::*;
use crate::app::testkit::{click, click_nth, frame};
use openecraft_core::parts::{Part, PartRef};

const NONE: egui::Modifiers = egui::Modifiers::NONE;

struct Kit {
    session: Session,
    plugins: Plugins,
    st: BillUi,
    ctx: egui::Context,
    view_only: bool,
}

impl Kit {
    /// The demo project with the part `ZZ-1` at two devices of its own, analysed as the window has it.
    fn new() -> Kit {
        let mut prj = openecraft_core::sample::demo_project();
        prj.parts.push(Part { number: "ZZ-1".into(), description: "Spare lamp".into(), ..Default::default() });
        for (tag, count) in [("=A1+L1-Z1", 2), ("=A2+L2-Z1", 3)] {
            let parts = vec![PartRef { number: "ZZ-1".into(), count, total: true, ..Default::default() }];
            prj.devices.insert(tag.into(), openecraft_core::model::DeviceData { parts, ..Default::default() });
        }
        prj.sync_device_ids();
        let plugins = Plugins::new(Vec::<String>::new());
        let mut session = Session::new(prj, None);
        session.wait_opened(&plugins);
        Kit { session, plugins, st: BillUi::default(), ctx: egui::Context::default(), view_only: false }
    }

    fn bill(&mut self) -> &mut Bill {
        self.st.projects.entry(0).or_default()
    }

    /// Frames until the rows are those of the project as it is now.
    fn settle(&mut self) {
        for _ in 0..4000 {
            self.session.refresh(&self.plugins, false);
            self.draw(Vec::new());
            let now = self.session.prj.generation();
            if self.bill().job.is_none() && self.session.analysis_current() && self.bill().of.clone().is_some_and(|of| of.0 == now && of.2 == self.st.projects[&0].by) {
                self.draw(Vec::new());
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the rows were not made");
    }

    fn draw(&mut self, events: Vec<egui::Event>) -> (BillOut, Vec<(String, egui::Rect)>) {
        let Kit { session, plugins, st, ctx, view_only } = self;
        frame(ctx, events, &mut |ui| bill_pane(session, plugins, st, 0, *view_only, &[], ui))
    }

    fn click(&mut self, text: &str) -> BillOut {
        let Kit { session, plugins, st, ctx, view_only } = self;
        click(ctx, text, NONE, &mut |ui| bill_pane(session, plugins, st, 0, *view_only, &[], ui))
    }

    /// Types `text` into the field at `at` and presses Enter; until then the history is at `rev`.
    fn type_at(&mut self, at: egui::Pos2, text: &str, rev: u64) {
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: NONE };
        self.draw(vec![egui::Event::PointerMoved(at)]);
        self.draw(vec![button(true)]);
        self.draw(vec![button(false)]);
        self.draw(Vec::new());
        self.draw(vec![egui::Event::Text(text.into())]);
        assert_eq!(self.session.history.rev, rev, "nothing is set while it is typed");
        let key = |pressed| egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: NONE };
        self.draw(vec![key(true)]);
        self.draw(vec![key(false)]);
    }

    fn count(&self, tag: &str) -> u32 {
        self.session.prj.devices[tag].parts[0].count
    }
}

fn line<'a>(bill: &'a Bill, part: &str) -> &'a Line {
    &bill.rows.iter().find(|r| r.line.part == part).expect("a line of the part").line
}

#[test]
fn drawing_the_pane_writes_nothing_in_every_grouping() {
    let mut kit = Kit::new();
    let (rev, writes) = (kit.session.history.rev, kit.session.prj.writes());
    let several = vec![GroupBy::Location, GroupBy::Property("part.supplier".into()), GroupBy::Property("device.tag".into())];
    for by in GroupBy::ALL.into_iter().map(|by| vec![by]).chain([several]) {
        kit.bill().by.clone_from(&by);
        kit.settle();
        assert_eq!(kit.draw(Vec::new()).0, BillOut::default());
        assert!(!kit.bill().order.is_empty(), "{by:?}");
        let by: Vec<GroupBy> = by.into_iter().filter(|b| *b != GroupBy::None).collect();
        assert_eq!(kit.bill().grouped, by);
    }
    assert_eq!((kit.session.history.rev, kit.session.prj.writes(), kit.session.has_open_ops()), (rev, writes, false));
}

/// On a project of thousands of parts the bill takes too long to be made in a frame, or in each.
#[test]
fn the_rows_stay_while_the_project_does_and_are_made_beside_the_window() {
    let mut kit = Kit::new();
    kit.settle();
    let made = kit.bill().of.clone();
    for _ in 0..5 {
        kit.draw(Vec::new());
        assert!(kit.bill().job.is_none() && kit.bill().of == made);
    }
    let rows = kit.bill().rows.len();
    let id = kit.session.prj.devices["=A1+L1-Z1"].parts[0].id;
    set_quantity(&mut kit.session, &kit.plugins, "=A1+L1-Z1", id, 7).unwrap();
    kit.draw(Vec::new());
    assert_eq!(kit.bill().rows.len(), rows, "the earlier rows stay until the new ones are there");
    kit.settle();
    assert_ne!(kit.bill().of, made);
    assert_eq!(line(kit.bill(), "ZZ-1").quantity, 10.0);
}

#[test]
fn a_quantity_is_one_undo_step_and_finds_its_reference_by_id() {
    let mut kit = Kit::new();
    kit.settle();
    let used = line(kit.bill(), "ZZ-1").uses[0].clone();
    // Another part came before it since the rows were made.
    let mut prj = Project::clone(&kit.session.prj);
    prj.devices.get_mut(&used.tag).unwrap().parts.insert(0, PartRef { number: "ZZ-0".into(), count: 1, total: true, ..Default::default() });
    prj.sync_device_ids();
    let mut session = Session::new(prj, None);
    session.wait_opened(&kit.plugins);
    let (before, rev) = (Project::clone(&session.prj), session.history.rev);
    set_quantity(&mut session, &kit.plugins, &used.tag, used.id, 9).unwrap();
    let counts: Vec<u32> = session.prj.devices[&used.tag].parts.iter().map(|p| p.count).collect();
    assert_eq!((counts.as_slice(), session.history.rev), ([1, 9].as_slice(), rev + 1));
    session.undo();
    assert_eq!(Project::clone(&session.prj), before);
    assert!(set_quantity(&mut session, &kit.plugins, "-NOPE1", 1, 2).is_err());
    assert!(set_quantity(&mut session, &kit.plugins, &used.tag, u64::MAX, 2).is_err(), "a reference that is gone");
}

#[test]
fn a_quantity_typed_in_the_list_is_set_when_the_field_is_left() {
    let mut kit = Kit::new();
    kit.bill().filter = "spare lamp".into();
    kit.settle();
    kit.click("ZZ-1");
    assert_eq!(kit.bill().selected.as_ref().map(|s| s.1.as_str()), Some("ZZ-1"));
    let (_, texts) = kit.draw(Vec::new());
    let tag = texts.iter().find(|t| t.0 == "=A1+L1-Z1").expect("its devices are shown").1;
    let field = texts.iter().find(|t| t.0 == "2" && (t.1.center().y - tag.center().y).abs() < 6.0).expect("its quantity").1.center();
    let rev = kit.session.history.rev;
    kit.type_at(field, "45", rev);
    assert_eq!((kit.count("=A1+L1-Z1"), kit.count("=A2+L2-Z1"), kit.session.history.rev), (45, 3, rev + 1), "one undo step");
}

/// The menu of the position numbers: one undo step each, and numbers that are there stay unless it is told otherwise.
#[test]
fn the_menu_numbers_the_parts_and_keeps_the_numbers_given() {
    let mut kit = Kit::new();
    kit.settle();
    assert!(!kit.bill().numbered && !Col::of(&[], false).contains(&Col::Position));
    let (before, rev) = (Project::clone(&kit.session.prj), kit.session.history.rev);
    kit.click("Position numbers");
    kit.click("Number the parts");
    assert_eq!(kit.session.history.rev, rev + 1);
    kit.settle();
    let numbers = kit.session.prj.bill_numbers.clone();
    let shown: Vec<Option<u32>> = kit.bill().rows.iter().map(|r| r.line.position).collect();
    assert_eq!(shown, (1..=shown.len() as u32).map(Some).collect::<Vec<_>>());

    kit.click("Position numbers");
    kit.click("Number the parts");
    assert_eq!(kit.session.prj.bill_numbers, numbers, "no part was without one");
    kit.settle();
    kit.click("Position numbers");
    kit.click("Remove the numbers");
    assert!(kit.session.prj.bill_numbers.is_empty());
    for _ in 0..2 {
        kit.session.undo();
    }
    assert_eq!(Project::clone(&kit.session.prj), before);
}

#[test]
fn a_position_number_is_typed_at_its_part_and_one_given_twice_is_told() {
    let mut kit = Kit::new();
    super::super::plugins_ui::run_named(&mut kit.session, &kit.plugins, "number_bill_of_materials", json!({})).unwrap();
    kit.bill().filter = "spare lamp".into();
    kit.settle();
    kit.click("ZZ-1");
    let (_, texts) = kit.draw(Vec::new());
    let title = texts.iter().find(|t| t.0 == "Position number").expect("the field").1;
    let given = kit.session.prj.bill_numbers.numbers["ZZ-1"];
    let field = texts.iter().find(|t| t.0 == given.to_string() && (t.1.center().y - title.center().y).abs() < 6.0).expect("its number").1.center();
    kit.type_at(field, "1", kit.session.history.rev);
    assert_eq!(kit.session.prj.bill_numbers.numbers["ZZ-1"], 1);
    kit.settle();
    let other = line(kit.bill(), "ZZ-1").same_position.clone();
    assert_eq!(other.len(), 1);
    let (_, texts) = kit.draw(Vec::new());
    assert!(texts.iter().any(|t| t.0.starts_with("The same position number") && t.0.contains(&other[0])), "{texts:?}");
}

#[test]
fn a_viewer_does_not_open_the_menu_of_the_position_numbers() {
    let mut kit = Kit::new();
    kit.view_only = true;
    kit.settle();
    kit.click("Position numbers");
    let (_, texts) = kit.draw(Vec::new());
    assert!(texts.iter().all(|t| t.0 != "Number the parts"));
}

#[test]
fn a_device_is_shown_and_its_part_replaced() {
    let mut kit = Kit::new();
    kit.bill().filter = "ZZ-1".into();
    kit.bill().by = vec![GroupBy::Location];
    kit.settle();
    assert_eq!(kit.bill().order.len(), 2, "a line for each location");
    kit.bill().selected = Some(("+L2".into(), "ZZ-1".into()));
    let out = {
        let Kit { session, plugins, st, ctx, .. } = &mut kit;
        // The first is the cell of the line, the last the link below it.
        click_nth(ctx, "=A2+L2-Z1", 1, egui::PointerButton::Primary, NONE, &mut |ui| bill_pane(session, plugins, st, 0, false, &[], ui))
    };
    let out = out.show.or_else(|| {
        let Kit { session, plugins, st, ctx, .. } = &mut kit;
        click_nth(ctx, "=A2+L2-Z1", 0, egui::PointerButton::Primary, NONE, &mut |ui| bill_pane(session, plugins, st, 0, false, &[], ui)).show
    });
    assert_eq!(out.as_deref(), Some("=A2+L2-Z1"));
    let out = {
        let Kit { session, plugins, st, ctx, .. } = &mut kit;
        crate::app::testkit::click_icon(ctx, "Replace part", &mut |ui| bill_pane(session, plugins, st, 0, false, &[], ui))
    };
    assert_eq!(out.replace, Some(("=A2+L2-Z1".into(), "ZZ-1".into())));
    kit.view_only = true;
    let out = {
        let Kit { session, plugins, st, ctx, .. } = &mut kit;
        crate::app::testkit::click_icon(ctx, "Replace part", &mut |ui| bill_pane(session, plugins, st, 0, true, &[], ui))
    };
    assert_eq!(out, BillOut::default(), "a viewer changes nothing");
}

#[test]
fn a_column_sorts_within_the_groups() {
    let mut kit = Kit::new();
    kit.bill().by = vec![GroupBy::Manufacturer];
    kit.settle();
    let bill = kit.bill();
    let cols = Col::of(&[GroupBy::Manufacturer], false);
    assert!(!cols.contains(&Col::Manufacturer), "the group is the manufacturer");
    let column = cols.iter().position(|c| *c == Col::Quantity).unwrap();
    bill.sort_rows(&cols, Some(Sort { column, descending: true }));
    for w in bill.order.windows(2) {
        let (a, b) = (&bill.rows[w[0]], &bill.rows[w[1]]);
        assert!(a.at <= b.at, "the groups stay together");
        let known = !a.line.unknown_length && !b.line.unknown_length;
        assert!(a.at < b.at || !known || a.line.quantity >= b.line.quantity - 0.01, "{} {}", a.quantity, b.quantity);
    }
}

/// The lines of the table: the title of a group, or a part.
fn shown(bill: &Bill) -> Vec<String> {
    bill.lines.iter().map(|&i| bill.rows.get(i).map_or_else(|| bill.text(i, Col::Group).trim().to_string(), |r| r.line.part.clone())).collect()
}

#[test]
fn the_groups_are_a_tree_that_folds_and_a_quantity_is_edited_in_one() {
    let mut kit = Kit::new();
    kit.bill().filter = "zz-1".into();
    kit.bill().by = vec![GroupBy::Property("part.number".into()), GroupBy::Location];
    kit.settle();
    let open = ["ZZ-1 (2)", "+L1 (1)", "ZZ-1", "+L2 (1)", "ZZ-1"];
    assert_eq!(shown(kit.bill()), open);
    kit.click("+L1 (1)");
    kit.draw(Vec::new());
    assert_eq!(shown(kit.bill()), ["ZZ-1 (2)", "+L1 (1)", "+L2 (1)", "ZZ-1"]);
    // The row left is the one of the second location.
    kit.bill().selected = Some(("ZZ-1 › +L2".into(), "ZZ-1".into()));
    let (_, texts) = kit.draw(Vec::new());
    let at = |text: &str, y: f32| texts.iter().find(|t| t.0 == text && (t.1.center().y - y).abs() < 6.0).expect("a cell").1.center();
    // Below the cell of the table with the same text.
    let tag = texts.iter().filter(|t| t.0 == "=A2+L2-Z1").map(|t| t.1.center()).max_by(|a, b| a.y.total_cmp(&b.y)).expect("its device is shown");
    assert!(texts.iter().all(|t| t.0 != "=A1+L1-Z1"), "only the devices of the group");
    let rev = kit.session.history.rev;
    kit.type_at(at("3", tag.y), "8", rev);
    assert_eq!((kit.count("=A1+L1-Z1"), kit.count("=A2+L2-Z1"), kit.session.history.rev), (2, 8, rev + 1));
    kit.settle();
    assert_eq!(shown(kit.bill()), ["ZZ-1 (2)", "+L1 (1)", "+L2 (1)", "ZZ-1"], "a group stays folded when the rows are made again");
    let quantities: Vec<f32> = kit.bill().rows.iter().filter(|r| r.line.part == "ZZ-1").map(|r| r.line.quantity).collect();
    assert_eq!(quantities, [2.0, 8.0]);
    kit.click("ZZ-1 (2)");
    kit.draw(Vec::new());
    assert_eq!(shown(kit.bill()), ["ZZ-1 (2)"]);
    // All of it, as by the key * on the group.
    let ctx = kit.ctx.clone();
    let id = kit.bill().nodes.iter().find(|n| n.title == "ZZ-1").unwrap().id;
    kit.click("ZZ-1 (2)");
    kit.bill().refold(&ctx, Some(id));
    kit.draw(Vec::new());
    assert_eq!(shown(kit.bill()), open);
}

#[test]
fn the_grouping_is_chosen_by_level_and_kept_for_the_next_project() {
    let mut kit = Kit::new();
    kit.settle();
    for pick in ["Not grouped", "Location", "Then by…", "Manufacturer"] {
        // The columns have such a title too: the entry of the list is drawn last.
        let Kit { session, plugins, st, ctx, .. } = &mut kit;
        let mut draw = |ui: &mut egui::Ui| bill_pane(session, plugins, st, 0, false, &[], ui);
        let (_, texts) = frame(ctx, Vec::new(), &mut draw);
        let n = texts.iter().filter(|t| t.0.contains(pick)).count() - 1;
        click_nth(ctx, pick, n, egui::PointerButton::Primary, NONE, &mut draw);
        kit.draw(Vec::new());
    }
    let chosen = vec![GroupBy::Location, GroupBy::Manufacturer];
    assert_eq!(kit.bill().by, chosen);
    kit.settle();
    assert!(kit.bill().nodes.iter().any(|n| n.depth == 1));
    kit.st.forget_project(0);
    kit.draw(Vec::new());
    assert_eq!(kit.bill().by, chosen);
}

#[test]
fn each_project_window_keeps_its_own_bill() {
    let mut kit = Kit::new();
    kit.bill().filter = "lamp".into();
    kit.settle();
    assert!(kit.st.ready(0) && !kit.st.ready(1));
    assert!(kit.st.projects.entry(1).or_default().filter.is_empty());
    kit.st.forget_project(0);
    assert!(!kit.st.ready(0) && kit.st.projects.contains_key(&1));
}

/// A narrow pane shortens the cells; nothing is drawn beside it.
#[test]
fn a_narrow_pane_keeps_everything_inside() {
    let mut kit = Kit::new();
    kit.bill().filter = "spare lamp".into();
    kit.settle();
    kit.click("ZZ-1");
    let Kit { session, plugins, st, .. } = &mut kit;
    let ctx = egui::Context::default();
    for _ in 0..3 {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(260.0, 600.0))), ..Default::default() };
        let mut used = egui::Rect::NOTHING;
        ctx.run_ui(input, |ui| {
            bill_pane(session, plugins, st, 0, false, &[], ui);
            used = ui.min_rect();
        })
        .drop_without_applying_deltas();
        assert!(used.width() <= 262.0, "{used:?}");
    }
}

#[test]
fn a_part_without_a_device_is_listed_and_dragged_out_of_the_pane() {
    use openecraft_ui::part_editor::PartDrag;
    let drag = |view_only: bool| {
        let mut kit = Kit::new();
        let mut prj = Project::clone(&kit.session.prj);
        prj.parts.push(Part { number: "ZZ.SPARE-1".into(), description: "Spare fuse".into(), ..Default::default() });
        kit.session = Session::new(prj, None);
        kit.session.wait_opened(&kit.plugins);
        kit.view_only = view_only;
        kit.bill().filter = "zz.spare".into();
        kit.settle();
        assert!(kit.bill().rows.iter().all(|r| r.line.part != "ZZ.SPARE-1") && kit.bill().spare.iter().all(|r| r.line.part != "ZZ-1"));
        kit.click("Parts without a device");
        let (_, texts) = kit.draw(Vec::new());
        assert_eq!(kit.bill().order.len(), 1, "filtered as the bill");
        let at = texts.iter().find(|t| t.0 == "ZZ.SPARE-1").expect("listed").1.center();
        kit.draw(vec![egui::Event::PointerMoved(at)]);
        kit.draw(vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: NONE }]);
        kit.draw(vec![egui::Event::PointerMoved(at + egui::vec2(60.0, 40.0))]);
        kit.draw(Vec::new());
        egui::DragAndDrop::payload::<PartDrag>(&kit.ctx).map(|d| d.number.clone())
    };
    assert_eq!(drag(false).as_deref(), Some("ZZ.SPARE-1"), "what a page takes");
    assert_eq!(drag(true), None, "a viewer places nothing");
}

#[test]
fn the_table_to_edit_is_exported_and_only_an_editor_reads_it_back() {
    let mut kit = Kit::new();
    kit.settle();
    assert_eq!(kit.click("Export CSV…").export, Some("bill_quantities_csv"));
    assert_eq!(kit.click("Export Excel…").export, Some("bill_quantities_xlsx"));
    assert!(kit.click("Import CSV / Excel…").import);
    for name in ["bill_quantities_csv", "bill_quantities_xlsx"] {
        assert!(kit.plugins.exporter(name).is_some(), "{name}");
    }
    kit.view_only = true;
    assert_eq!(kit.click("Export CSV…").export, Some("bill_quantities_csv"));
    assert!(!kit.click("Import CSV / Excel…").import, "a viewer changes nothing");
}

/// The places behind the line of `part`.
fn places(kit: &mut Kit, part: &str) -> Vec<Place> {
    line(kit.bill(), part).places.clone()
}

/// The pane with the line of `part` selected and nothing else in the table.
fn selected(part: &str) -> Kit {
    let mut kit = Kit::new();
    kit.bill().filter = part.into();
    kit.settle();
    kit.bill().selected = Some((String::new(), part.into()));
    kit
}

#[test]
fn a_place_in_the_panel_layout_is_shown_and_its_part_replaced() {
    let mut kit = selected(panel::ENCLOSURE_PART);
    let body = places(&mut kit, panel::ENCLOSURE_PART)[0].clone();
    assert_eq!(body.at, At::Enclosure(kit.session.prj.layout.enclosures[0].id));
    assert_eq!(kit.click(&body.title()).show_place, Some(body.at));
    for view_only in [false, true] {
        let Kit { session, plugins, st, ctx, .. } = &mut kit;
        let out = crate::app::testkit::click_icon(ctx, "Replace part", &mut |ui| bill_pane(session, plugins, st, 0, view_only, &[], ui));
        assert_eq!(out.replace_place, (!view_only).then(|| (body.clone(), panel::ENCLOSURE_PART.to_string())));
    }
}

#[test]
fn a_length_is_told_and_no_field() {
    let mut kit = selected(panel::RAIL_PART);
    let (_, texts) = kit.draw(Vec::new());
    assert_eq!(texts.iter().filter(|t| t.0 == "0.43 m").count(), 3);
    assert!(texts.iter().all(|t| !t.0.starts_with("Also for")), "the enclosure has its rows");
}

#[test]
fn a_part_is_replaced_at_each_kind_of_place_as_one_undo_step() {
    use crate::test_steps::project;
    let mut kit = Kit::new();
    kit.settle();
    let db = PartsDb::default();
    let rail = places(&mut kit, panel::RAIL_PART)[0].at;
    let cable = places(&mut kit, "GEN.CBL-4G1.5")[0].at;
    let body = places(&mut kit, panel::ENCLOSURE_PART)[0].at;
    let Kit { session, plugins, .. } = &mut kit;
    for (at, part) in [(rail, "GEN.RAIL-TS35X15-1M"), (cable, "GEN.CBL-5G2.5"), (body, "ZZ-1")] {
        let (before, steps) = (project(session), session.history.undo_steps());
        replace_at(session, plugins, &db, at, part).unwrap();
        let after = project(session);
        // The commands of a batch are one undo step, but a revision each.
        assert_eq!(session.history.undo_steps(), steps + 1, "one undo step");
        session.undo();
        assert_eq!(project(session), before, "undo");
        session.redo();
        assert_eq!(project(session), after, "redo");
        assert!(session.prj.parts.iter().any(|p| p.number == part), "{part} came into the project in the same step");
    }
    let At::Item(_, id) = rail else { panic!("an item") };
    let e = &session.prj.layout.enclosures[0];
    let it = e.item(id).unwrap();
    assert_eq!((it.part.as_str(), it.d, e.part.as_str()), ("GEN.RAIL-TS35X15-1M", 15.0, "ZZ-1"));
    assert_eq!(session.prj.cables.iter().find(|c| At::Cable(c.id) == cable).unwrap().part, "GEN.CBL-5G2.5");
}

#[test]
fn a_place_the_command_cannot_tell_apart_is_refused() {
    use crate::test_steps::refused;
    let mut kit = Kit::new();
    let mut prj = Project::clone(&kit.session.prj);
    let second = panel::new_enclosure(&mut prj, panel::ENCLOSURE_PART, "+CAB1");
    let mut built = panel::new_enclosure(&mut prj, "", "+CAB9");
    panel::apply_system(&mut built, panel::SYSTEMS[0].id(), None);
    let (second, built) = {
        let ids = (second.id, built.id);
        prj.layout.enclosures.extend([second, built]);
        ids
    };
    kit.session = Session::new(prj, None);
    kit.session.wait_opened(&kit.plugins);
    let Kit { session, plugins, .. } = &mut kit;
    let db = PartsDb::default();
    let mut error = |at, part: &str| refused(session, |s| replace_at(s, plugins, &db, at, part));
    assert!(error(At::Enclosure(second), "ZZ-1").contains("+CAB1"));
    assert!(error(At::Enclosure(built), panel::ENCLOSURE_PART).contains("+CAB9"), "its system and size give the body");
    error(At::Cable(u64::MAX), "GEN.CBL-5G2.5");
}

#[test]
fn a_part_without_a_device_is_removed_or_shown_from_its_menu() {
    use crate::test_steps::{choose, one_step, row_menu};
    let mut kit = Kit::new();
    let mut prj = Project::clone(&kit.session.prj);
    prj.parts.push(Part { number: "ZZ.SPARE-1".into(), ..Default::default() });
    kit.session = Session::new(prj, None);
    kit.session.wait_opened(&kit.plugins);
    kit.bill().filter = "zz.spare".into();
    kit.settle();
    kit.click("Parts without a device");
    let Kit { session, plugins, st, .. } = &mut kit;
    let ctx = egui::Context::default();
    let menu = row_menu(&ctx, "ZZ.SPARE-1", 0, &mut |ui| bill_pane(session, plugins, st, 0, true, &[], ui));
    assert!(!menu.iter().any(|t| t == "Remove from the project"), "a viewer removes nothing: {menu:?}");
    let ctx = egui::Context::default();
    row_menu(&ctx, "ZZ.SPARE-1", 0, &mut |ui| bill_pane(session, plugins, st, 0, false, &[], ui));
    let out = choose(&ctx, "Show in parts management", &mut |ui| bill_pane(session, plugins, st, 0, false, &[], ui));
    assert!(out.iter().any(|o| o.manage.as_deref() == Some("ZZ.SPARE-1")));
    let ctx = egui::Context::default();
    row_menu(&ctx, "ZZ.SPARE-1", 0, &mut |ui| bill_pane(session, plugins, st, 0, false, &[], ui));
    one_step(session, "delete_project_part", |s| choose(&ctx, "Remove from the project", &mut |ui| bill_pane(s, plugins, st, 0, false, &[], ui)));
    assert!(session.prj.parts.iter().all(|p| p.number != "ZZ.SPARE-1"));
}
