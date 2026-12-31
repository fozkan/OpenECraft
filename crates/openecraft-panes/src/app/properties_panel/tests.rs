use super::super::testkit::{click, click_nth, frame, PropertiesKit};
use super::*;

/// One frame of the pane for what is selected.
fn pane(kit: &mut PropertiesKit, ui: &mut egui::Ui) -> PropertiesOut {
    let idx = kit.session.index.clone();
    properties_pane(kit.state(), &idx, ui)
}

#[test]
fn a_wire_is_edited_without_the_window() {
    let prj = openecraft_core::sample::demo_project();
    let (pi, wi, id) = prj.pages.iter().enumerate().find_map(|(i, pg)| pg.wires.iter().position(|w| !w.cable.is_empty()).map(|w| (i, w, pg.wires[w].id))).expect("a cabled wire");
    let cable = prj.cable(&prj.pages[pi].wires[wi].cable).unwrap().id;
    let mut kit = PropertiesKit::new(prj, pi);
    kit.editor.selection = [id].into();
    let ctx = egui::Context::default();
    click(&ctx, "Hide automatic wire and cable labels", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    assert!(kit.session.prj.pages[pi].wires[wi].hide_labels);
    kit.one_step();
    let rev = kit.session.history.rev;
    let out = click(&ctx, "Rename cable…", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    assert_eq!((out.rename_cable, kit.session.history.rev, kit.session.has_open_ops()), (Some(cable), rev, false));
}

#[test]
#[allow(deprecated)]
fn the_number_says_where_it_comes_from() {
    use openecraft_core::geom::p;
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 5, a: p(40.0, 60.0), b: p(200.0, 60.0), number: "7".into(), ..Default::default() });
    let unit = openecraft_core::netlist::Net { wires: vec![(0, 5)], ..Default::default() };
    assert_eq!(number_source(&prj, &unit).as_deref(), Some(tr("from the wire")));
    let mut cd = ConnDef { id: 9, pos: p(100.0, 60.0), number: "W7".into(), ..Default::default() };
    cd.bind(&prj.pages[0].wires);
    prj.pages[0].conn_defs.push(cd);
    assert_eq!(number_source(&prj, &unit), Some(tr_fmt!("from the definition point on page {}", prj.pages[0].name)));
    // A point placed for the number is the number itself.
    prj.pages[0].conn_defs[0].hidden = true;
    assert_eq!(number_source(&prj, &unit), None);
}

#[test]
fn the_values_of_points_placed_by_hand_say_where_they_come_from() {
    use openecraft_core::geom::p;
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 5, a: p(40.0, 60.0), b: p(200.0, 60.0), ..Default::default() });
    prj.pages[0].wires.push(Wire { id: 6, a: p(200.0, 60.0), b: p(200.0, 120.0), ..Default::default() });
    let net = openecraft_core::netlist::Net { wires: vec![(0, 5), (0, 6)], ..Default::default() };
    for (id, pos, color, cable) in [(8, p(100.0, 60.0), "BU", "-W1"), (9, p(200.0, 100.0), "", "-W2")] {
        let mut cd = ConnDef { id, pos, color: color.into(), cable: cable.into(), ..Default::default() };
        cd.bind(&prj.pages[0].wires);
        prj.pages[0].conn_defs.push(cd);
    }
    let on_6 = point_values(&prj, &net, 6);
    assert_eq!((on_6.color.text.as_str(), on_6.cable.text.as_str()), ("BU", "-W2"), "the colour of the connection, the cable of the wire");
    let page = prj.pages[0].name.clone();
    assert_eq!(point_source(&prj, &net, on_6.color.source), Some(tr_fmt!("from the definition point on page {}", page)));
    assert_eq!(point_source(&prj, &net, on_6.cross_section.source), None);
}

#[test]
fn a_hose_is_edited_without_the_window() {
    use openecraft_core::fluid::{self, LineType};
    let press = openecraft_core::sample::EXAMPLES.iter().find(|e| e.key == "pneumatic_press").unwrap();
    let mut kit = PropertiesKit::new((press.build)(), 0);
    let hose = |w: &&Wire| kit.session.analysis.open.net_of_wire(w.id).is_some_and(|n| n.fluid && !n.mixed);
    let id = kit.session.prj.pages.iter().flat_map(|pg| &pg.wires).find(hose).expect("a hose").id;
    let line = |kit: &PropertiesKit| fluid::config_of(&kit.session.prj, kit.session.analysis.open.net_of_wire(id).unwrap()).line;
    let now = line(&kit);
    let other = LineType::ALL.into_iter().find(|t| *t != now).unwrap();
    let ctx = egui::Context::default();
    // The type stands in the form after the texts above it that can name it too.
    let mut draw = |ui: &mut egui::Ui| super::super::process_ui::hose_properties(&mut kit.session, ui, id);
    let (_, texts) = frame(&ctx, Vec::new(), &mut draw);
    let n = texts.iter().filter(|(t, _)| t.contains(now.title())).count() - 1;
    click_nth(&ctx, now.title(), n, egui::PointerButton::Primary, egui::Modifiers::NONE, &mut draw);
    let (_, texts) = frame(&ctx, Vec::new(), &mut draw);
    let n = texts.iter().filter(|(t, _)| t.contains(other.title())).count() - 1;
    click_nth(&ctx, other.title(), n, egui::PointerButton::Primary, egui::Modifiers::NONE, &mut draw);
    assert_eq!(line(&kit), other);
    kit.one_step();
}

/// The demo project with the first symbol of the device -K1 selected; its page, row and id.
fn contactor() -> (PropertiesKit, usize, usize, u64) {
    let prj = openecraft_core::sample::demo_project();
    let (pi, si, id) = prj.pages.iter().enumerate().find_map(|(i, pg)| pg.symbols.iter().position(|s| s.tag == "-K1").map(|s| (i, s, pg.symbols[s].id))).unwrap();
    let mut kit = PropertiesKit::new(prj, pi);
    kit.editor.selection = [id].into();
    (kit, pi, si, id)
}

#[test]
fn a_symbol_is_edited_without_the_window() {
    let (mut kit, pi, si, _) = contactor();
    let ctx = egui::Context::default();
    let out = click(&ctx, "Mirror", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    assert!(out.messages.is_empty() && kit.session.prj.pages[pi].symbols[si].mirror);
    kit.one_step();
}

#[test]
fn the_tabs_of_a_symbol_ask_the_window_for_parts_and_jumps() {
    let (mut kit, pi, _, id) = contactor();
    let ctx = egui::Context::default();
    let rev = kit.session.history.rev;
    click(&ctx, "Parts", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    assert_eq!(kit.tab, PropTab::Parts);
    let out = click(&ctx, "Add part…", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    assert_eq!(out.part, Some(PartAsk::Select("-K1".into())));
    kit.tab = PropTab::Connections;
    let out = click(&ctx, " ◀", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    assert_eq!(out.jump, Some((pi, id)), "the function itself is in the list");
    // Ctrl+Tab goes to the next tab and is taken.
    kit.tab = PropTab::Device;
    let idx = kit.session.index.clone();
    let (out, _) = frame(&ctx, Vec::new(), &mut |ui| properties_pane(PropertiesState { tab_step: Some(false), ..kit.state() }, &idx, ui));
    assert!(out.tab_stepped && kit.tab == PropTab::Display);
    assert_eq!((kit.session.history.rev, kit.session.has_open_ops()), (rev, false));
}

#[test]
fn a_further_placement_is_listed_with_the_name_of_its_function() {
    let mut prj = Project::default();
    let mut page = Page::new(1, "1", "", PageKind::Schematic);
    page.symbols = vec![
        SymbolInst { id: 10, sym: "term".into(), tag: "-X1".into(), label: "7".into(), ..Default::default() },
        SymbolInst { id: 11, sym: "no".into(), tag: "-K1".into(), pins: vec!["13".into(), "14".into()], ..Default::default() },
        SymbolInst { id: 12, sym: "term".into(), tag: "-X1".into(), function: 10, ..Default::default() },
        SymbolInst { id: 13, sym: "no".into(), tag: "-K1".into(), function: 11, ..Default::default() },
        SymbolInst { id: 14, sym: "no".into(), tag: "-K1".into(), function: 11, pins: vec!["13".into()], ..Default::default() },
    ];
    prj.pages = vec![page].into();
    let names: Vec<String> = prj.pages[0].symbols.iter().map(|s| function_name(&prj, s)).collect();
    assert_eq!(names, ["7", "13-14", "7", "13-14", "13"]);
}

/// Clicks the icon button whose name begins with `label`.
fn click_icon(ctx: &egui::Context, label: &str, kit: &mut PropertiesKit) -> PropertiesOut {
    super::super::testkit::click_icon(ctx, label, &mut |ui| pane(kit, ui))
}

#[test]
fn several_objects_are_edited_without_the_window() {
    let prj = openecraft_core::sample::demo_project();
    let pi = prj.pages.iter().position(|pg| pg.wires.iter().any(|w| !w.cable.is_empty()) && pg.symbols.iter().filter(|s| !s.tag.is_empty()).count() > 1).expect("a page with a cable");
    let mut kit = PropertiesKit::new(prj, pi);
    let pg = &kit.session.prj.pages[pi];
    let cabled = pg.wires.iter().find(|w| !w.cable.is_empty()).unwrap().id;
    kit.editor.selection = pg.symbols.iter().filter(|s| !s.tag.is_empty()).take(2).map(|s| s.id).chain([cabled]).collect();
    let ctx = egui::Context::default();
    // The commands run in the window.
    let rev = kit.session.history.rev;
    assert_eq!(click_icon(&ctx, "Rotate", &mut kit).run, Some(Cmd::Rotate));
    assert_eq!((kit.session.history.rev, kit.session.has_open_ops()), (rev, false));
    // The menus of the row write by themselves, one step each.
    click_icon(&ctx, "Align", &mut kit);
    let out = click(&ctx, super::super::arrange_ui::align_title(openecraft_core::arrange::Align::ALL[0]), egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    assert!(out.messages.is_empty(), "{:?}", out.messages);
    assert_eq!(kit.session.history.rev, rev + 1);
    // A button of the wires is a step of its own too; it is there when only wires are shown.
    click(&ctx, "All (3)", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    click(&ctx, "Wire (1)", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    let out = click(&ctx, "Remove from cable", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    assert!(out.messages.is_empty());
    assert!(kit.session.prj.pages[pi].wires.iter().find(|w| w.id == cabled).unwrap().cable.is_empty());
    assert_eq!(kit.session.history.rev, rev + 2);
}

#[test]
fn the_page_asks_for_its_properties_and_a_locked_page_is_not_edited() {
    let (mut kit, pi, ..) = contactor();
    let one = kit.editor.selection.clone();
    kit.editor.selection.clear();
    let ctx = egui::Context::default();
    let out = click(&ctx, "Structure (function / location)…", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    assert_eq!(out.page_props, Some(pi));
    let mut prj = Project::clone(&kit.session.prj);
    prj.pages[pi].locked = true;
    let mut kit = PropertiesKit::new(prj, pi);
    kit.editor.selection = one;
    let rev = kit.session.history.rev;
    click(&ctx, "Mirror", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    assert_eq!((kit.session.history.rev, kit.session.has_open_ops()), (rev, false));
}

/// The demo project with the terminals of -X1 called `labels` selected, on the Parts tab; their ids.
fn terminals(labels: &[&str]) -> (PropertiesKit, Vec<u64>) {
    let prj = openecraft_core::sample::demo_project();
    let list = openecraft_core::strips::terminals(&prj, "-X1");
    let found: Vec<_> = labels.iter().map(|l| list.iter().find(|t| t.label == *l).unwrap()).collect();
    let (page, ids) = (found[0].page, found.iter().map(|t| t.id).collect::<Vec<_>>());
    let mut kit = PropertiesKit::new(prj, page);
    kit.editor.selection = ids.iter().copied().collect();
    kit.tab = PropTab::Parts;
    (kit, ids)
}

/// Bug #2413: the part list of the whole strip was shown for one terminal, so a change of its part changed all.
#[test]
fn the_part_of_a_terminal_is_chosen_for_it_alone_unless_the_strip_is_chosen() {
    let (mut kit, ids) = terminals(&["2"]);
    let ctx = egui::Context::default();
    let (_, texts) = frame(&ctx, Vec::new(), &mut |ui| pane(&mut kit, ui));
    assert!(!texts.iter().any(|(t, _)| t.contains("Parts of")), "the list of the strip is not shown as that of the terminal");
    let out = click(&ctx, "Choose part…", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    let Some(PartAsk::Terminals(strip, scope)) = out.part else { panic!("{:?}", out.part) };
    assert_eq!((strip.as_str(), scope.name.as_str(), scope.ids.as_ref(), scope.count), ("-X1", "-X1:2", Some(&ids), 1));
    click(&ctx, "Whole strip (4 terminals)", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    let (_, texts) = frame(&ctx, Vec::new(), &mut |ui| pane(&mut kit, ui));
    assert!(texts.iter().any(|(t, _)| t.contains("Parts of the whole strip -X1")));
    let out = click(&ctx, "Choose part…", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    assert!(matches!(out.part, Some(PartAsk::Terminals(_, s)) if s.ids.is_none()));
}

#[test]
fn selected_terminals_go_back_to_the_part_of_the_strip_in_one_step() {
    let (mut kit, ids) = terminals(&["2", "3"]);
    let db = PartsDb::default();
    let before = Project::clone(&kit.session.prj);
    let set = super::super::windows::set_terminal_part;
    assert_eq!(set(&mut kit.session, &db, "-X1", Some(&ids), Some("GEN.TB-35")).unwrap(), None);
    let own = |kit: &PropertiesKit| openecraft_core::strips::own_parts::blocks(&kit.session.prj, "-X1").iter().filter(|b| b.own).count();
    assert_eq!(own(&kit), 2);
    kit.session.undo();
    assert_eq!(*kit.session.prj, before, "one undo step");
    kit.session.redo();
    let rev = kit.session.history.rev;
    let ctx = egui::Context::default();
    let out = click(&ctx, "Back to the part of the strip", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    assert!(out.messages.is_empty());
    assert_eq!((own(&kit), kit.session.history.rev), (0, rev + 1));
}

/// A page with two interruption points (901, 902) and a contact (903), `selection` of them selected.
fn points(selection: &[u64]) -> PropertiesKit {
    let mut prj = Project::default();
    let symbol = |id, sym: &str, x| SymbolInst { id, sym: sym.into(), pos: openecraft_core::geom::p(x, 60.0), ..Default::default() };
    prj.pages[0].symbols = vec![symbol(901, "intr", 40.0), symbol(902, "intr", 80.0), symbol(903, "no", 120.0)];
    let mut kit = PropertiesKit::new(prj, 0);
    kit.editor.selection = selection.iter().copied().collect();
    kit
}

const HINT: &str = "The direction only counts with Chain";

fn texts(kit: &mut PropertiesKit) -> Vec<String> {
    frame(&egui::Context::default(), Vec::new(), &mut |ui| pane(kit, ui)).1.into_iter().map(|(t, _)| t).collect()
}

#[test]
fn what_interruption_points_refer_to_is_changed_in_their_properties_in_one_step() {
    for selection in [&[901][..], &[901, 902]] {
        let mut kit = points(selection);
        let shown = texts(&mut kit);
        assert!(shown.iter().any(|t| t == "Interruption points refer to") && shown.iter().any(|t| t == HINT), "{shown:?}");
        let (rev, before) = (kit.session.history.rev, Project::clone(&kit.session.prj));
        let ctx = egui::Context::default();
        click(&ctx, "All other points of the name", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
        click(&ctx, "Chain: outgoing", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
        assert_eq!((kit.session.prj.xref.interruptions, kit.session.history.rev), (InterruptionMode::Chain, rev + 1));
        assert!(!texts(&mut kit).iter().any(|t| t == HINT));
        kit.session.undo();
        assert_eq!(*kit.session.prj, before);
    }
}

#[test]
fn what_interruption_points_refer_to_is_shown_for_them_alone() {
    for selection in [&[903][..], &[901, 903], &[]] {
        let shown = texts(&mut points(selection));
        assert!(!shown.iter().any(|t| t == "Interruption points refer to" || t == HINT), "{selection:?}: {shown:?}");
    }
}

#[test]
fn what_interruption_points_refer_to_stays_on_a_released_page() {
    let mut kit = points(&[901]);
    kit.session.prj.test_edit().pages[0].locked = true;
    let ctx = egui::Context::default();
    click(&ctx, "All other points of the name", egui::Modifiers::NONE, &mut |ui| pane(&mut kit, ui));
    let (_, shown) = frame(&ctx, Vec::new(), &mut |ui| pane(&mut kit, ui));
    assert!(!shown.iter().any(|(t, _)| t.starts_with("Chain:")), "the list stays closed");
}

#[test]
fn a_mounting_layout_page_shows_its_defaults_with_nothing_selected() {
    let prj = openecraft_core::sample::demo_project();
    let page = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let id = prj.pages[page].id;
    let mut kit = PropertiesKit::new(prj, page);
    let ctx = egui::Context::default();
    let shown = |kit: &mut PropertiesKit| {
        frame(&ctx, Vec::new(), &mut |ui| pane(kit, ui));
        frame(&ctx, Vec::new(), &mut |ui| pane(kit, ui)).1
    };
    let texts = shown(&mut kit);
    for text in ["Add view", "Default: views", "Default: tags", "Default: overall dimensions", "Default: dimension style", "Apply application defaults"] {
        assert!(texts.iter().find(|(t, _)| t.contains(text)).is_some(), "{text}");
    }
    // A view has its own card, with the choice to take what the page has.
    kit.editor.select_view(Some((id, 0)));
    let texts = shown(&mut kit);
    assert!(!texts.iter().any(|(t, _)| t.contains("Default: views")) && texts.iter().any(|(t, _)| t == "Visibility"));
}
