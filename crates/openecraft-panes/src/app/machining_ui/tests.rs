use super::*;
use crate::test_steps::{choose, click, no_step, one_step, row_menu, shown_now};
use openecraft_core::sample::demo_project;

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

/// A context without animations: a section clicked open is open in the next frame.
fn context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.global_style_mut(|s| s.animation_time = 0.0);
    ctx
}

/// Draws the pane until its sheets are of the project as it is now: the texts it shows then.
fn settled(ctx: &egui::Context, session: &mut Session, st: &mut MachiningUi) -> Vec<String> {
    let plugins = plugins();
    let now = session.prj.generation();
    for _ in 0..2000 {
        let texts = shown_now(ctx, &mut |ui| assert_eq!(machining_pane(session, &plugins, st, 0, ui), MachiningOut::default()));
        if st.sheets.as_ref().is_some_and(|(of, _)| of.0 == now) {
            return texts;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the sheets are not planned");
}

/// Opens the section `title`.
fn open(ctx: &egui::Context, session: &mut Session, st: &mut MachiningUi, title: &str) {
    settled(ctx, session, st);
    let plugins = plugins();
    no_step(session, |s| click(ctx, title, |ui| machining_pane(s, &plugins, st, 0, ui)));
}

#[test]
fn the_rows_hold_the_programs_of_the_hand_off() {
    let prj = demo_project();
    let list = handoff::programs(&prj, 0).unwrap();
    assert!(list.len() >= 3);
    let shown: Vec<Program> = sheet_rows(&prj, 0).into_iter().flat_map(|r| r.programs.unwrap()).collect();
    assert_eq!(shown, list);
}

#[test]
fn drawing_writes_nothing_and_plans_the_sheets_once() {
    let mut session = Session::new(demo_project(), None);
    let (ctx, mut st) = (context(), MachiningUi::default());
    let texts = no_step(&mut session, |s| settled(&ctx, s, &mut st));
    assert!(texts.iter().any(|t| t == "CAB1_plate.nc"), "{texts:?}");
    let planned = st.sheets.clone();
    for _ in 0..3 {
        settled(&ctx, &mut session, &mut st);
        assert!(st.job.is_none());
    }
    assert_eq!(st.sheets, planned);
}

/// F26.1: items without drilling data and items switched off are named, and then not every hole is made as drawn.
#[test]
fn assumed_and_switched_off_items_are_named() {
    let mut prj = demo_project();
    let texts = |prj: &Project| settled(&context(), &mut Session::new(prj.clone(), None), &mut MachiningUi::default());
    let has = |texts: &[String], what: &str| texts.iter().any(|t| t.contains(what));
    let before = texts(&prj);
    let assumed = sheet_rows(&prj, 0).iter().flat_map(|r| r.programs.as_ref().unwrap()).any(|p| !p.assumed.is_empty());
    assert_eq!(has(&before, "no drilling data"), assumed);
    assert!(!has(&before, "switched off"));
    let e = &mut prj.layout.enclosures[0];
    e.items.iter_mut().for_each(|it| it.not_machined = Some(true));
    let name = panel::item_name(e, e.items[0].id);
    let after = texts(&prj);
    assert!(after.iter().any(|t| t.contains("switched off") && t.contains(&name)), "{after:?}");
    assert!(!has(&after, "no drilling data") && !has(&after, "as drawn"), "{after:?}");
}

/// The hand-off fails as a whole; the pane names the face and still shows the others.
#[test]
fn a_machine_that_is_gone_stops_only_its_face() {
    let mut prj = demo_project();
    prj.layout.manufacturing.face_machines.insert("door".into(), "gone".into());
    assert!(handoff::programs(&prj, 0).is_err());
    let rows = sheet_rows(&prj, 0);
    let failed: Vec<&SheetRow> = rows.iter().filter(|r| r.programs.is_err()).collect();
    assert_eq!(failed.iter().map(|r| (r.place, r.machine.as_str())).collect::<Vec<_>>(), [(Place::Face("door"), "gone")]);
    assert!(rows.len() > 1);
    let mut session = Session::new(prj, None);
    let texts = settled(&context(), &mut session, &mut MachiningUi::default());
    assert!(texts.iter().any(|t| t.contains("no program") && t.contains("gone")), "{texts:?}");
    assert!(texts.iter().any(|t| t == "CAB1_plate.nc"));
}

#[test]
fn a_changed_machine_is_stored_in_one_step_and_keeps_what_changed_elsewhere() {
    let mut session = Session::new(demo_project(), None);
    let (plugins, ctx) = (plugins(), context());
    let from = machines::get(&session.prj, "drill_mill_iso").unwrap();
    let mut machine = from.clone();
    machine.tools.push(Tool { number: 77, kind: ToolKind::Mill, diameter: 7.5, height: 0.0 });
    let args = machine_args(&machine, Some(&from));
    assert_eq!(args, json!({ "id": "drill_mill_iso", "tools": machines::tools_text(&machine.tools) }));
    // While the tool is being added, another window changes the feed.
    run_named(&mut session, &plugins, "set_cnc_machine", json!({ "id": "drill_mill_iso", "feed": 900 })).unwrap();
    let mut st = MachiningUi { machine: machine.id.clone(), draft: Some(Draft { machine: machine.clone(), from: Some(from) }), ..Default::default() };
    open(&ctx, &mut session, &mut st, "Machines and tools");
    let out = one_step(&mut session, "set_cnc_machine", |s| click(&ctx, "Apply", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    assert_eq!(machines::get(&session.prj, "drill_mill_iso").unwrap(), Machine { feed: 900.0, ..machine });
    assert!(st.draft.is_none());
}

#[test]
fn a_tool_number_used_twice_is_not_stored() {
    let mut session = Session::new(demo_project(), None);
    let (plugins, ctx) = (plugins(), context());
    let from = machines::get(&session.prj, "drill_mill_iso").unwrap();
    let mut machine = from.clone();
    machine.tools[1].number = machine.tools[0].number;
    let mut st = MachiningUi { machine: machine.id.clone(), draft: Some(Draft { machine, from: Some(from) }), ..Default::default() };
    open(&ctx, &mut session, &mut st, "Machines and tools");
    assert!(settled(&ctx, &mut session, &mut st).iter().any(|t| t.contains("used twice")));
    no_step(&mut session, |s| click(&ctx, "Apply", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert!(st.draft.is_some());
}

#[test]
fn the_hand_off_records_a_job_and_a_changed_built_in_machine_goes_back() {
    let mut session = Session::new(demo_project(), None);
    let (plugins, ctx, mut st) = (plugins(), context(), MachiningUi::default());
    settled(&ctx, &mut session, &mut st);
    let out = one_step(&mut session, "manufacturing_handoff", |s| click(&ctx, "Hand off as a job", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert_eq!(out.notes, ["Handed off as job CAB1-1"]);
    // The machine of the sheets, changed in the project: removed, the built-in one is there again.
    run_named(&mut session, &plugins, "set_cnc_machine", json!({ "id": "drill_mill_iso", "feed": 900 })).unwrap();
    open(&ctx, &mut session, &mut st, "Machines and tools");
    settled(&ctx, &mut session, &mut st);
    one_step(&mut session, "set_cnc_machine", |s| click(&ctx, "Remove from the project", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert_eq!(machines::get(&session.prj, "drill_mill_iso").unwrap().feed, 600.0);
}

/// A number typed or dragged is one step when it is let go, and only that number is sent.
#[test]
fn a_number_of_the_strategy_is_one_step() {
    let mut session = Session::new(demo_project(), None);
    let (plugins, ctx, mut st) = (plugins(), context(), MachiningUi::default());
    open(&ctx, &mut session, &mut st, "Machining strategy");
    settled(&ctx, &mut session, &mut st);
    let before = session.prj.layout.manufacturing.strategy.clone();
    st.typing = Some(("tab_width", 2.0));
    one_step(&mut session, "machining_strategy", |s| {
        for _ in 0..3 {
            shown_now(&ctx, &mut |ui| machining_pane(s, &plugins, &mut st, 0, ui));
        }
    });
    assert_eq!(session.prj.layout.manufacturing.strategy, Strategy { tab_width: 2.0, ..before });
    assert!(st.typing.is_none());
}

#[test]
fn a_program_and_all_programs_are_saved() {
    let mut session = Session::new(demo_project(), None);
    let (plugins, ctx, mut st) = (plugins(), context(), MachiningUi::default());
    settled(&ctx, &mut session, &mut st);
    let list = handoff::programs(&session.prj, 0).unwrap();
    let mut pane = |ui: &mut egui::Ui| machining_pane(&mut session, &plugins, &mut st, 0, ui);
    let out = click(&ctx, "Save programs…", &mut pane);
    assert_eq!(out.export, Some(("cnc_programs", "CAB1_programs.zip".to_string(), json!({ "enclosure": "+CAB1" }))));
    let entries = row_menu(&ctx, &list[1].name, 0, &mut pane);
    assert!(entries.iter().any(|t| t == "Save this program"), "{entries:?}");
    let saved: Vec<(String, String)> = choose(&ctx, "Save this program", &mut pane).into_iter().filter_map(|out| out.save).collect();
    assert_eq!(saved, [(list[1].name.clone(), list[1].content.clone())]);
}

/// F26.1: the ticked faces, and the items selected in the panel layout.
#[test]
fn a_selection_of_faces_or_items_is_saved() {
    let mut session = Session::new(demo_project(), None);
    let id = session.prj.layout.enclosures[0].id;
    let (plugins, ctx) = (plugins(), context());
    let mut st = MachiningUi { picked: (id, ["plate".to_string(), "gone".to_string()].into()), items: [3, 5].into(), ..Default::default() };
    settled(&ctx, &mut session, &mut st);
    let mut pane = |ui: &mut egui::Ui| machining_pane(&mut session, &plugins, &mut st, 0, ui);
    let out = click(&ctx, "Save ticked faces…", &mut pane);
    assert_eq!(out.export, Some(("cnc_programs", "CAB1_faces.zip".to_string(), json!({ "enclosure": "+CAB1", "faces": "plate" }))));
    let out = click(&ctx, "Save selected items…", &mut pane);
    assert_eq!(out.export, Some(("cnc_programs", "selected_items.zip".to_string(), json!({ "items": "3,5" }))));
}

/// F26.1: a surface switched off is stored in one step, and the pane names it.
#[test]
fn a_surface_is_switched_off_in_the_strategy() {
    let mut session = Session::new(demo_project(), None);
    let (plugins, ctx, mut st) = (plugins(), context(), MachiningUi::default());
    open(&ctx, &mut session, &mut st, "Machining strategy");
    settled(&ctx, &mut session, &mut st);
    one_step(&mut session, "machining_strategy", |s| click(&ctx, "Side panel", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert_eq!(session.prj.layout.manufacturing.strategy.by_hand, BTreeSet::from([Surface::SidePanel]));
    assert!(settled(&ctx, &mut session, &mut st).iter().any(|t| t.contains("Made by hand") && t.contains("Side panel")));
}

/// The commands take an enclosure by its name: with two of a name they would take the first one.
#[test]
fn an_enclosure_that_shares_its_name_is_not_handed_off() {
    let mut prj = demo_project();
    let twin = openecraft_core::panel::Enclosure { id: 9001, ..prj.layout.enclosures[0].clone() };
    prj.layout.enclosures.push(twin);
    let mut session = Session::new(prj, None);
    let (plugins, ctx, mut st) = (plugins(), context(), MachiningUi { enclosure: Some(9001), ..Default::default() });
    assert!(settled(&ctx, &mut session, &mut st).iter().any(|t| t.contains("the same name")));
    for button in ["Hand off as a job", "Save programs…"] {
        let out = no_step(&mut session, |s| click(&ctx, button, |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
        assert_eq!(out, MachiningOut::default());
    }
}

#[test]
fn the_machine_of_a_file_is_taken_over_or_asked_about() {
    let (plugins, ctx) = (plugins(), context());
    let mut session = Session::new(demo_project(), None);
    let mut st = MachiningUi::default();
    let built_in = machines::get(&session.prj, "drill_mill_iso").unwrap();
    let text = |m: &Machine| machine_file::write(m).unwrap();
    // As the project has it.
    let note = no_step(&mut session, |s| load_machine(s, &plugins, &mut st, &text(&built_in))).unwrap();
    assert!(note.unwrap().contains("already"));
    assert!(no_step(&mut session, |s| load_machine(s, &plugins, &mut st, "{}")).is_err());
    // One the project has not.
    let own = Machine { id: "own_mill".into(), name: "Own mill".into(), ..built_in.clone() };
    one_step(&mut session, "import_cnc_machine", |s| load_machine(s, &plugins, &mut st, &text(&own)).unwrap());
    assert_eq!(machines::get(&session.prj, "own_mill").unwrap(), own);
    // Another one of the same id: nothing changes before the answer.
    let other = Machine { feed: 450.0, ..own.clone() };
    assert_eq!(no_step(&mut session, |s| load_machine(s, &plugins, &mut st, &text(&other))), Ok(None));
    settled(&ctx, &mut session, &mut st);
    one_step(&mut session, "import_cnc_machine", |s| click(&ctx, "Add as a new machine", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert_eq!((machines::get(&session.prj, "own_mill").unwrap().feed, machines::get(&session.prj, "own_mill_2").unwrap().feed), (own.feed, 450.0));
    assert!(st.file.is_none() && st.machine == "own_mill_2");
    load_machine(&mut session, &plugins, &mut st, &text(&other)).unwrap();
    settled(&ctx, &mut session, &mut st);
    one_step(&mut session, "import_cnc_machine", |s| click(&ctx, "Replace the machine", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert_eq!(machines::get(&session.prj, "own_mill").unwrap(), other);
}

#[test]
fn without_its_plugin_the_pane_changes_nothing_and_says_why() {
    let mut plugins = plugins();
    plugins.set_enabled("panel_manufacturing", false);
    let mut session = Session::new(demo_project(), None);
    let (ctx, mut st) = (context(), MachiningUi::default());
    let out = no_step(&mut session, |s| click(&ctx, "Hand off as a job", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert_eq!(out, MachiningOut::default());
    let texts = shown_now(&ctx, &mut |ui| machining_pane(&mut session, &plugins, &mut st, 0, ui));
    assert!(texts.iter().any(|t| t == "The plugin Panel manufacturing is switched off"), "{texts:?}");
}

/// Refreshes until the project is analysed and its wires are routed, as the window does.
fn analysed(session: &mut Session, plugins: &Plugins) {
    session.wait_opened(plugins);
    while !session.analysis_current() || session.analysis.routes_pending {
        std::thread::sleep(std::time::Duration::from_millis(10));
        session.refresh_analysis(plugins);
    }
}

#[test]
fn only_a_saved_wire_list_counts_as_exported() {
    let mut prj = demo_project();
    prj.info.id = "0190a8b4-7c1e-7d2a-9f00-123456789abc".into();
    let (plugins, ctx, mut st) = (plugins(), context(), MachiningUi::default());
    let mut session = Session::new(prj, None);
    analysed(&mut session, &plugins);
    // The click hands the list over; nothing is recorded before it is saved.
    let out = no_step(&mut session, |s| click(&ctx, "Save new wires…", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    let (name, extension, content) = out.wires.expect("a list");
    assert_eq!((name.as_str(), extension.as_str()), ("harness_processing.csv", "csv"));
    let wires = String::from_utf8(content).unwrap().lines().count() - 1;
    let note = one_step(&mut session, "mark_wires_exported", |s| record_wires(s, &plugins).unwrap());
    assert_eq!(note, format!("{wires} wires recorded as exported"));
    analysed(&mut session, &plugins);
    let out = no_step(&mut session, |s| click(&ctx, "Save new wires…", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert_eq!(out.wires, None, "nothing is new");
    assert_eq!(st.wires.as_ref().unwrap().1, Ok(WireCounts { exported: wires, ..Default::default() }));
}

#[test]
fn the_wires_selected_on_the_page_are_saved_alone_and_not_recorded() {
    let (plugins, ctx, mut st) = (plugins(), context(), MachiningUi::default());
    let mut session = Session::new(demo_project(), None);
    analysed(&mut session, &plugins);
    let single = |c: &&openecraft_core::netlist::Connection| c.a.page == c.b.page && c.cable.is_empty() && c.harness.is_empty() && c.joint.is_empty() && !c.wires.is_empty();
    let routed = harness::panel_wires(&session.prj, &session.analysis);
    let c = session.analysis.connections.iter().filter(single).find(|c| routed.iter().any(|(w, key)| *key == c.key && w.length > 0.0)).unwrap();
    let drawn: BTreeSet<u64> = c.wires.iter().filter(|w| w.0 == c.a.page).map(|w| w.1).collect();
    let selection = (c.a.page, drawn);
    // Nothing selected: the button does nothing.
    let out = no_step(&mut session, |s| click(&ctx, "Save selected wires…", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    assert_eq!(out.export, None);
    st.selection = selection;
    let chosen = selected_wires(&session, &st.selection);
    let out = no_step(&mut session, |s| click(&ctx, "Save selected wires…", |ui| machining_pane(s, &plugins, &mut st, 0, ui)));
    let (name, file, args) = out.export.expect("an export");
    assert_eq!((name, file.as_str()), ("harness_processing", "harness_processing.csv"));
    let list = (plugins.exporter(name).unwrap().run)(&session.prj, &session.analysis, &Args(args.as_object().unwrap())).unwrap();
    assert!(!chosen.is_empty());
    assert_eq!(list.text().unwrap().lines().count() - 1, chosen.len());
}
