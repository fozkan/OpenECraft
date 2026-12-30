use super::*;
use super::super::test_steps::{last_step, one_step, project};
// uses of the module
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::harness::topology;
use openecraft_core::harness::{self, End, Fixing, Harness, Place, Protection};

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

fn session() -> Session {
    Session::new(openecraft_core::sample::demo_project(), None)
}

fn pane_context() -> egui::Context {
    egui::Context::default()
}

fn input() -> egui::RawInput {
    egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }
}

fn step(session: &mut Session, step: Step) -> Result<Option<String>, String> {
    harness_step(session, &plugins(), step)
}

/// The row and id of the harness of the tag.
fn row(session: &Session, tag: &str) -> (usize, u64) {
    let i = session.prj.harnesses.iter().position(|h| h.tag == tag).expect("harness");
    (i, session.prj.harnesses[i].id)
}

fn harness<'a>(session: &'a Session, tag: &str) -> &'a Harness {
    session.prj.harnesses.iter().find(|h| h.tag == tag).expect("harness")
}

/// Nothing changed and no step was recorded.
fn refused(session: &mut Session, step_: Step) {
    let (before, rev) = (project(session), session.history.rev);
    assert!(step(session, step_).is_err());
    assert_eq!(project(session), before);
    assert_eq!(session.history.rev, rev);
    assert!(!session.has_open_ops());
}

#[test]
fn drawing_the_pane_twice_writes_nothing() {
    let mut session = session();
    session.analysis_now(&plugins());
    let (before, rev) = (project(&session), session.history.rev);
    let mut st = HarnessUi { sel: Some("-WH1".into()), ..Default::default() };
    let ctx = pane_context();
    for _ in 0..2 {
        let mut out = HarnessOut::default();
        ctx.run_ui(input(), |ui| {
            out = harness_pane(&mut session, &plugins(), &mut st, ui);
        })
        .drop_without_applying_deltas();
        assert!(!out.report && out.nailboard.is_none() && out.export.is_none() && out.errors.is_empty());
    }
    assert_eq!(st.sel.as_deref(), Some("-WH1"));
    assert_eq!(project(&session), before);
    assert_eq!(session.history.rev, rev);
    assert!(!session.has_open_ops() && !session.can_undo());
}

/// The sections of the selected harness drawn on a copy of it, as the pane does.
fn draw_sections(session: &mut Session, tag: &str, commands: bool) -> (Harness, Vec<Step>) {
    let plugins = plugins();
    session.analysis_now(&plugins);
    let (row, id) = row(session, tag);
    let source = session.prj.harnesses[row].clone();
    let ws = harness::wires(&session.prj, &session.analysis, tag);
    let t = topology::build(&session.prj, &session.analysis, &source, &ws);
    let devices: Vec<String> = harness::connectors(&ws).into_iter().map(|c| c.device).collect();
    let (mut h, mut steps) = (source, Vec::new());
    let at = At { row, id, commands, origin: [0.0; 3] };
    let ctx = pane_context();
    ctx.run_ui(input(), |ui| {
        let mut view = 0;
        topology_section(ui, &mut view, &mut h, &t, 0, at, &mut steps);
        protections_section(ui, &mut h, &t, at, &mut steps);
        ends_section(ui, &mut h, &devices);
    })
    .drop_without_applying_deltas();
    (h, steps)
}

#[test]
fn the_sections_change_a_copy_of_the_harness_only_by_what_the_user_does() {
    let mut session = session();
    assert!(!session.prj.harnesses[0].wires.is_empty());
    let source = session.prj.harnesses[0].clone();
    let (h, steps) = draw_sections(&mut session, "-WH1", true);
    assert_eq!(h, source);
    assert!(steps.is_empty());
    // An entry of the end treatment that holds no setting stays as the project has it.
    session.prj.test_edit().harnesses[0].ends.push(End { device: "-X1".into(), ..Default::default() });
    session.commit(true);
    let source = session.prj.harnesses[0].clone();
    let (h, steps) = draw_sections(&mut session, "-WH1", true);
    assert_eq!(h, source);
    assert!(steps.is_empty());
}

#[test]
fn a_new_harness_is_one_named_step_and_gives_its_tag() {
    let mut session = session();
    let n = session.prj.harnesses.len();
    let tag = one_step(&mut session, "create_harness", |s| step(s, Step::Add(String::new()))).unwrap().unwrap();
    let again = one_step(&mut session, "create_harness", |s| step(s, Step::Add(String::new()))).unwrap().unwrap();
    assert_ne!(tag, again);
    assert_eq!(session.prj.harnesses.len(), n + 2);
    let (a, b) = (harness(&session, &tag), harness(&session, &again));
    assert!(a.id != 0 && a.id != b.id);
    // The tag counts as given automatically: its counter moved on (#1476).
    assert!(session.prj.numbering.counters.values().flat_map(|c| c.keys()).any(|scope| scope.contains("-WH")), "{:?}", session.prj.numbering.counters);
}

#[test]
fn deleting_a_harness_is_one_named_step_and_a_stale_row_is_refused() {
    let mut session = session();
    let (i, id) = row(&session, "-WH1");
    refused(&mut session, Step::Remove(i, id + 1));
    refused(&mut session, Step::Remove(i + 7, id));
    one_step(&mut session, "delete_harness", |s| step(s, Step::Remove(i, id))).unwrap();
    assert!(session.prj.harnesses.iter().all(|h| h.tag != "-WH1"));
    refused(&mut session, Step::Remove(i, id));
}

#[test]
fn taking_a_connection_out_is_one_named_step_and_a_connection_that_is_gone_is_refused() {
    let mut session = session();
    let (i, id) = row(&session, "-WH1");
    let n = session.prj.harnesses[i].wires.len();
    let k = Member::Wire(session.prj.harnesses[i].wires[0]);
    refused(&mut session, Step::Unassign(i, id + 1, k.clone()));
    refused(&mut session, Step::Unassign(i, id, Member::Wire("999001:0-999002:1".parse().unwrap())));
    refused(&mut session, Step::Unassign(i, id, Member::Line(999_001)));
    one_step(&mut session, "assign_harness", |s| step(s, Step::Unassign(i, id, k.clone()))).unwrap();
    assert_eq!(session.prj.harnesses[i].wires.len(), n - 1);
    refused(&mut session, Step::Unassign(i, id, k));
}

#[test]
fn storing_and_dropping_the_topology_run_the_commands_of_the_plugin() {
    let mut session = session();
    let (i, id) = row(&session, "-WH1");
    assert!(session.prj.harnesses[i].nodes.is_empty());
    one_step(&mut session, "store_harness_topology", |s| step(s, Step::Store(i, id))).unwrap();
    assert!(!session.prj.harnesses[i].nodes.is_empty());
    one_step(&mut session, "clear_harness_topology", |s| step(s, Step::Clear(i, id))).unwrap();
    assert!(session.prj.harnesses[i].nodes.is_empty());
    refused(&mut session, Step::Store(i, id + 1));
    let cabinet = session.prj.layout.enclosures[0].name.clone();
    one_step(&mut session, "place_harness", |s| step(s, Step::Place(i, id, Some(cabinet.clone())))).unwrap();
    assert_eq!(session.prj.harnesses[i].space, session.prj.layout.enclosures[0].id);
    one_step(&mut session, "release_harness", |s| step(s, Step::Place(i, id, None))).unwrap();
    assert!(session.prj.harnesses[i].space == 0 && !session.prj.harnesses[i].nodes.is_empty());
    refused(&mut session, Step::Place(i, id, Some("+NOWHERE".into())));
    refused(&mut session, Step::Clear(i + 7, id));
}

#[test]
fn protections_and_fixings_are_one_named_step_each() {
    let mut session = session();
    let (i, id) = row(&session, "-WH1");
    one_step(&mut session, "set_harness_protection", |s| step(s, Step::AddProtection(i, id))).unwrap();
    one_step(&mut session, "set_harness_protection", |s| step(s, Step::AddProtection(i, id))).unwrap();
    let ids: Vec<&str> = session.prj.harnesses[i].protections.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(ids, ["P1", "P2"]);
    let id_of = |session: &Session| session.prj.harnesses[i].protections[1].id;
    assert_eq!(session.prj.harnesses[i].protections[1], Protection { id: id_of(&session), name: "P2".into(), end: 1.0, ..Default::default() });
    one_step(&mut session, "set_harness_fixing", |s| step(s, Step::AddFixing(i, id, "S1".into()))).unwrap();
    // The derived topology is stored for it: the fixing stays on its segment.
    let h = &session.prj.harnesses[i];
    let segment = h.segments.iter().find(|s| s.name == "S1").unwrap().id;
    assert_eq!(h.fixings, [Fixing { id: h.fixings[0].id, name: "F1".into(), segment: Place::Id(segment), location: 0.5, ..Default::default() }]);
    // By index and id: another protection at the row, or one gone, is refused.
    refused(&mut session, Step::RemoveProtection(i, id, 0, "P2".into()));
    refused(&mut session, Step::RemoveProtection(i, id, 5, "P1".into()));
    refused(&mut session, Step::RemoveProtection(i, id + 1, 0, "P1".into()));
    refused(&mut session, Step::RemoveFixing(i, id, 0, "F2".into()));
    one_step(&mut session, "set_harness_protection", |s| step(s, Step::RemoveProtection(i, id, 0, "P1".into()))).unwrap();
    assert_eq!(session.prj.harnesses[i].protections.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["P2"]);
    one_step(&mut session, "set_harness_fixing", |s| step(s, Step::RemoveFixing(i, id, 0, "F1".into()))).unwrap();
    assert!(session.prj.harnesses[i].fixings.is_empty());
    refused(&mut session, Step::RemoveFixing(i, id, 0, "F1".into()));
}

#[test]
fn with_the_harness_plugin_switched_off_the_commands_are_refused_and_change_nothing() {
    let mut plugins = plugins();
    plugins.set_enabled("harnesses", false);
    assert!(!commands_on(&plugins));
    let mut session = session();
    let (i, id) = row(&session, "-WH1");
    session.prj.test_edit().harnesses[i].protections.push(Protection { id: 9001, name: "P1".into(), ..Default::default() });
    session.prj.test_edit().harnesses[i].fixings.push(Fixing { id: 9002, name: "F1".into(), ..Default::default() });
    session.commit(true);
    let (before, rev) = (project(&session), session.history.rev);
    let clicks = [Step::Store(i, id), Step::Clear(i, id), Step::Place(i, id, None), Step::AddProtection(i, id), Step::AddFixing(i, id, "S1".into()), Step::RemoveProtection(i, id, 0, "P1".into()), Step::RemoveFixing(i, id, 0, "F1".into())];
    for click in clicks {
        assert_eq!(harness_step(&mut session, &plugins, click), Err(plugin_off().to_string()));
    }
    assert_eq!(project(&session), before);
    assert_eq!(session.history.rev, rev);
    // What the pane does without a command still works.
    harness_step(&mut session, &plugins, Step::Add(String::new())).unwrap();
}

#[test]
fn a_command_does_not_reach_a_harness_another_one_shares_its_tag_with() {
    let mut session = session();
    let (i, id) = row(&session, "-WH1");
    let tag = session.prj.harnesses[i].tag.clone();
    session.prj.test_edit().harnesses.push(Harness { id: id + 1_000, tag, ..Default::default() });
    session.commit(true);
    refused(&mut session, Step::Store(i, id));
    refused(&mut session, Step::AddProtection(i, id));
    // Edits of the row itself are by row and id.
    one_step(&mut session, "remove_harness", |s| step(s, Step::Remove(i + 1, id + 1_000))).unwrap();
    session.prj.test_edit().harnesses[i].tag = " -WH1".into();
    session.commit(true);
    refused(&mut session, Step::Clear(i, id));
}

#[test]
fn typing_is_one_step_when_it_ends_and_the_selection_follows_a_renamed_harness() {
    let mut session = session();
    let before = project(&session);
    let rev = session.history.rev;
    let mut st = HarnessUi { sel: Some("-WH1".into()), ..Default::default() };
    for (tag, description) in [("-WH", "Do"), ("-WH2", "Door")] {
        let mut after = session.prj.harnesses.clone();
        after[0].tag = tag.into();
        after[0].description = description.into();
        after[0].length = 2.5;
        after[0].part = "HARN-1".into();
        edit_harnesses(&mut session, &mut st, after).unwrap();
        assert_eq!(st.sel.as_deref(), Some(tag), "the selection follows the tag");
    }
    assert_eq!(session.history.rev, rev, "still open");
    session.commit(true);
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    let h = &session.prj.harnesses[0];
    assert_eq!((h.tag.as_str(), h.description.as_str(), h.length, h.part.as_str()), ("-WH2", "Door", 2.5, "HARN-1"));
    session.undo();
    assert_eq!(project(&session), before);
    session.redo();
    assert_eq!(session.prj.harnesses[0].tag, "-WH2");
}

#[test]
fn typing_in_the_sections_is_one_step_when_it_ends() {
    let mut session = session();
    let id = session.prj.harnesses[0].id;
    step(&mut session, Step::Store(0, id)).unwrap();
    let before = project(&session);
    let rev = session.history.rev;
    for (part, location) in [("CL", 0.2), ("CLIP-7", 0.8)] {
        let mut after = session.prj.harnesses.clone();
        after[0].protections = vec![Protection { id: 9001, name: "P1".into(), part: part.into(), end: 1.0, ..Default::default() }];
        after[0].nodes[0].pos[0] = location;
        after[0].segments[0].length = 120.0;
        after[0].ends = vec![End { device: "-X1".into(), terminal: part.into(), ..Default::default() }];
        open_harnesses(&mut session, after).unwrap_or_else(|e| panic!("{e}"));
    }
    assert_eq!(session.history.rev, rev, "still open");
    session.commit(true);
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    assert_eq!(session.prj.harnesses[0].protections[0].part, "CLIP-7");
    session.undo();
    assert_eq!(project(&session), before);
}

#[test]
fn a_length_that_is_not_a_number_neither_stops_the_edits_nor_the_steps() {
    let mut session = session();
    session.commit(true);
    // Others brought them: an edit made here cannot.
    session.sync(|prj| {
        let mut prj = prj.clone();
        prj.harnesses.push(Harness { id: 77, tag: "-WH7".into(), length: f32::NAN, ..Default::default() });
        prj.harnesses[0].nodes.push(openecraft_core::model::harness::Node { id: 9001, name: "N1".into(), pos: [f32::NAN, 1.0, 2.0], ..Default::default() });
        prj
    });
    let rev = session.history.rev;
    // Drawn and handed back as it is: nothing to write.
    let same = session.prj.harnesses.clone();
    open_harnesses(&mut session, same).unwrap();
    assert!(!session.has_open_ops());
    // A change beside the number is made and committed; the number is kept.
    let mut after = session.prj.harnesses.clone();
    after[0].description = "Door".into();
    open_harnesses(&mut session, after).unwrap();
    session.commit(true);
    assert_eq!(session.history.rev, rev + 1);
    assert!(session.prj.harnesses[1].length.is_nan() && session.prj.harnesses[0].nodes[0].pos[0].is_nan());
    // A step changes the harnesses next to them: one undo step each, undone and redone.
    let (i, id) = row(&session, "-WH1");
    let n = session.prj.harnesses.len();
    step(&mut session, Step::Add(String::new())).unwrap();
    assert_eq!((session.history.rev, last_step(&session)), (rev + 2, "create_harness".to_string()));
    step(&mut session, Step::Remove(i, id)).unwrap();
    assert_eq!((session.history.rev, last_step(&session)), (rev + 3, "delete_harness".to_string()));
    assert_eq!(session.prj.harnesses.len(), n);
    session.undo();
    session.undo();
    assert_eq!(session.prj.harnesses.len(), n);
    assert!(session.prj.harnesses[1].length.is_nan());
    session.redo();
    session.redo();
    assert!(session.prj.harnesses.iter().any(|h| h.length.is_nan()));
}

#[test]
fn an_entry_whose_id_the_commands_would_not_find_alone_is_removed_by_its_place() {
    let mut session = session();
    let (i, id) = row(&session, "-WH1");
    let protection = |id: u64, name: &str, part: &str| Protection { id, name: name.into(), part: part.into(), end: 1.0, ..Default::default() };
    session.prj.test_edit().harnesses[i].protections = vec![protection(9001, "P1", "a"), protection(9002, "P1", "b"), protection(9003, " P2", "c")];
    session.commit(true);
    assert!(!by_command(&["P1", "P1", " P2"], 0) && !by_command(&["P1", "P1", " P2"], 2) && by_command(&["P1", "P2"], 1));
    one_step(&mut session, "remove_harness_protection", |s| step(s, Step::RemoveProtection(i, id, 1, "P1".into()))).unwrap();
    let parts: Vec<&str> = session.prj.harnesses[i].protections.iter().map(|p| p.part.as_str()).collect();
    assert_eq!(parts, ["a", "c"]);
    // Without the plugin it works too: no command is run.
    let mut plugins = plugins();
    plugins.set_enabled("harnesses", false);
    harness_step(&mut session, &plugins, Step::RemoveProtection(i, id, 1, " P2".into())).unwrap();
    assert_eq!(session.prj.harnesses[i].protections.len(), 1);
    assert_eq!(last_step(&session), "remove_harness_protection");
}

#[test]
fn a_tag_is_trimmed_when_its_edit_is_committed_not_while_it_is_typed() {
    let mut session = session();
    let mut st = HarnessUi { sel: Some("-WH1".into()), ..Default::default() };
    // Typed one character at a time: the blank inside the tag stays.
    for typed in ["-", "-W", "-WH", "-WH ", "-WH 1"] {
        let mut after = session.prj.harnesses.clone();
        after[0].tag = typed.into();
        edit_harnesses(&mut session, &mut st, after).unwrap();
        assert_eq!(session.prj.harnesses[0].tag, typed);
        assert_eq!(st.sel.as_deref(), Some(typed));
    }
    session.commit(true);
    assert_eq!(session.prj.harnesses[0].tag, "-WH 1");
    // Blanks around a tag typed go when the field loses focus; the selection follows the trimmed tag.
    let rev = session.history.rev;
    for typed in [" ", " -WH2", " -WH2 "] {
        let mut after = session.prj.harnesses.clone();
        after[0].tag = typed.into();
        edit_harnesses(&mut session, &mut st, after).unwrap();
        assert_eq!(session.prj.harnesses[0].tag, typed);
    }
    let mut after = session.prj.harnesses.clone();
    trim_tag(&mut after[0]);
    edit_harnesses(&mut session, &mut st, after).unwrap();
    assert_eq!(session.prj.harnesses[0].tag, "-WH2");
    assert_eq!(st.sel.as_deref(), Some("-WH2"));
    session.commit(true);
    assert_eq!(session.history.rev, rev + 1, "one undo step");
}

#[test]
fn a_tag_with_blanks_around_it_of_a_file_gets_its_own_message() {
    let mut session = session();
    session.prj.test_edit().harnesses[0].tag = "-WH2 ".into();
    session.commit(true);
    let (i, id) = row(&session, "-WH2 ");
    let err = step(&mut session, Step::Store(i, id)).unwrap_err();
    assert!(err.contains("blanks"), "{err}");
}

#[test]
fn a_connection_of_an_older_file_that_names_nothing_is_taken_out() {
    let mut session = session();
    let (i, id) = row(&session, "-WH1");
    let ends = ["-K99:1".to_string(), "-X99:2".to_string()];
    session.prj.test_edit().harnesses[i].connections.push(ends.clone().map(Into::into));
    session.commit(true);
    one_step(&mut session, "unassign_harness_connection", |s| step(s, Step::Unassign(i, id, Member::Older(ends.clone())))).unwrap();
    assert!(session.prj.harnesses[i].connections.is_empty());
    refused(&mut session, Step::Unassign(i, id, Member::Older(ends)));
}

#[test]
fn of_two_members_with_the_same_text_the_menu_removes_the_one_clicked() {
    use super::super::test_steps::{choose, click, row_menu};
    use openecraft_i18n::{tr, tr_fmt};
    let mut prj = openecraft_core::sample::demo_project();
    // Two cables of the same tag, as a merge may leave them.
    let lines = [prj.new_id(), prj.new_id()];
    let cable = prj.cables[0].clone();
    prj.cables.extend(lines.map(|id| openecraft_core::model::Cable { id, tag: "-W900".into(), ..cable.clone() }));
    let id = prj.new_id();
    prj.harnesses = vec![Harness { id, tag: "-WH7".into(), lines: lines.to_vec(), ..Default::default() }];
    let mut session = Session::new(prj, None);
    session.analysis_now(&plugins());
    assert_eq!(session.prj.harnesses[0].lines, lines);
    let mut st = HarnessUi { sel: Some("-WH7".into()), ..Default::default() };
    let ctx = pane_context();
    let mut pane = |ui: &mut egui::Ui| {
        harness_pane(&mut session, &plugins(), &mut st, ui);
        session.prj.harnesses[0].lines.clone()
    };
    click(&ctx, &tr_fmt!("Connections ({})", 2), &mut pane);
    assert_eq!(row_menu(&ctx, "-W900", 1, &mut pane), [tr("Remove from the harness")]);
    assert_eq!(choose(&ctx, tr("Remove from the harness"), &mut pane).last(), Some(&vec![lines[0]]));
}
