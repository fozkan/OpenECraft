use super::*;
use openecraft_core::engine::Origin;
use openecraft_core::sample;

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

/// #577 review: the cable navigator listed the wires of a designation the cable has twice
/// at both of its cores.
#[test]
fn the_wires_of_a_repeated_core_designation_are_listed_once() {
    let list: Vec<String> = ["BK", "BK", "GY", "BN"].map(String::from).to_vec();
    let used: Vec<(String, usize, u64)> = vec![("BK".to_string(), 0, 7), ("GY".to_string(), 1, 8), ("GY".to_string(), 1, 9)];
    let rows = core_wires(&list, &used);
    assert_eq!(rows.iter().map(Vec::len).collect::<Vec<_>>(), [1, 0, 2, 0]);
    assert_eq!(rows[0][0].2, 7);
}

/// The wire of a core: its designation, page and id.
type Core = (String, usize, u64);

/// The cables with the wires of their cores (core, page, wire id) as the pane listed them before
/// it drew the view: the wires of every page read on every frame.
fn navigator_cables(prj: &Project) -> Vec<(String, Vec<Core>)> {
    let mut cores: std::collections::HashMap<&str, Vec<Core>> = Default::default();
    // The core each wire shows: its field, or since plan 2.29 PR 3b-2 its row.
    let shown: std::collections::HashMap<(usize, u64), String> = prj.cables.iter().flat_map(|c| openecraft_core::line::cores_of(prj, &c.tag)).map(|(pi, id, core)| ((pi, id), core)).collect();
    for (pi, pg) in prj.pages.iter().enumerate() {
        for w in pg.wires.iter().filter(|w| !w.cable.is_empty()) {
            cores.entry(w.cable.as_str()).or_default().push((shown.get(&(pi, w.id)).cloned().unwrap_or_else(|| w.core.clone()), pi, w.id));
        }
    }
    prj.cables.iter().map(|c| (c.tag.clone(), cores.get(c.tag.as_str()).cloned().unwrap_or_default())).collect()
}

/// The cables the pane lists now, with the wires of their cores as the connections read them.
fn pane_cables(pane: &CablesPane, s: &Session) -> Vec<(String, Vec<Core>)> {
    let wires = openecraft_core::render::cable_wires(&s.prj, &s.analysis.connections);
    pane.tags().map(|t| (t.clone(), wires.get(t).into_iter().flatten().map(|(pi, id, core)| (core.clone(), *pi, *id)).collect())).collect()
}

#[test]
fn the_pane_lists_the_cables_and_cores_of_before_on_every_sample() {
    let mut cabled = 0;
    let samples = std::iter::once(sample::demo_project()).chain(sample::EXAMPLES.iter().map(|e| (e.build)()));
    for (i, prj) in samples.enumerate() {
        // As built, with the cores on the rows (plan 2.29 PR 3b-2).
        let before = navigator_cables(&prj);
        let mut s = Session::new(prj, None);
        s.analysis = openecraft_core::analysis::Analysis::build(&s.prj);
        let mut pane = CablesPane { shown: true, ..Default::default() };
        pane.update(&mut s, &plugins(), &PaneViews::default());
        cabled += usize::from(before.iter().any(|c| !c.1.is_empty()));
        assert_eq!(pane_cables(&pane, &s), before, "sample {i}");
    }
    assert!(cabled > 1, "the samples have cables with cores: {cabled}");
}

/// A frame of the pane as the editor draws it: the view brought up to date, then the pane.
fn frame(ctx: &egui::Context, pane: &mut CablesPane, s: &mut Session) {
    pane.update(s, &plugins(), &PaneViews::default());
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() }, |ui| {
        pane.ui(ui, s, &CablesCan { add: true, rename: true, cores: true, target: "", sections: &[] });
    })
    .textures_delta
    .clear();
}

#[test]
fn an_idle_frame_evaluates_no_cable_and_an_edit_the_cables_once() {
    let ctx = egui::Context::default();
    let mut s = Session::new(sample::demo_project(), None);
    let mut pane = CablesPane::default();
    frame(&ctx, &mut pane, &mut s);
    assert_eq!(s.views_evaluated(), 0, "the first frame shows the pane, the next one asks for the view");
    frame(&ctx, &mut pane, &mut s);
    let all = s.views_evaluated();
    assert!(all > 0 && all == s.prj.cables.len());
    for _ in 0..3 {
        frame(&ctx, &mut pane, &mut s);
    }
    assert_eq!(s.views_evaluated(), all, "idle frames evaluate no row");
    s.edit(Origin::default(), "retype", |p| p.cables[0].cable_type = "NYM-J 5x1.5".into());
    for _ in 0..3 {
        frame(&ctx, &mut pane, &mut s);
    }
    assert_eq!(s.views_evaluated(), 2 * all, "the cables once after the edit");
}

/// #1230 review: a view that could not be had was asked for again (and the pane repainted) on
/// every frame.
#[test]
fn a_view_that_cannot_be_had_is_asked_for_again_only_after_a_change() {
    let mut s = Session::new(sample::demo_project(), None);
    let mut plugins = plugins();
    plugins.set_enabled("project_views", false);
    let mut pane = CablesPane { shown: true, ..Default::default() };
    pane.update(&mut s, &plugins, &PaneViews::default());
    assert!(pane.kept.is_none() && pane.error.is_some());
    assert!(pane.is_current(&s), "the error holds: no repaint and no new request every frame");
    s.edit(Origin::default(), "retype", |p| p.cables[0].cable_type = "NYM-J 5x1.5".into());
    assert!(!pane.is_current(&s));
    plugins.set_enabled("project_views", true);
    pane.shown = true;
    pane.update(&mut s, &plugins, &PaneViews::default());
    assert!(pane.kept.is_some() && pane.error.is_none());
    assert_eq!(pane.tags().cloned().collect::<Vec<_>>(), s.prj.cables.iter().map(|c| c.tag.clone()).collect::<Vec<_>>());
}

/// Plan 2.29, PR 6: the pane offers the connections of a cable to its cores, and its commands
/// assign and free a core, mark a spare and add and remove a shield, each one undo step.
#[test]
fn the_pane_assigns_cores_marks_spares_and_edits_shields() {
    let mut s = Session::new(sample::demo_project(), None);
    s.analysis = openecraft_core::analysis::Analysis::build(&s.prj);
    let plugins = plugins();
    let cable = s.prj.cables.iter().find(|c| s.analysis.connections.iter().any(|k| k.cable == c.tag)).expect("a cable with cores").clone();
    let core = cable.core_list().last().cloned().unwrap();
    // A connection another core carries is refused by the command, so it is not offered; free that core first.
    let held: Vec<(String, String, ConnectionKey)> = s.prj.cables.iter().flat_map(|c| c.core_rows.iter().filter_map(|r| Some((c.tag.clone(), r.name.clone(), r.connection?)))).collect();
    let choices = core_choices(&s.prj, &s.analysis.connections, &cable.tag, &core);
    assert!(held.iter().filter(|h| !(h.0 == cable.tag && h.1 == core)).all(|h| choices.iter().all(|c| c.0 != h.2)));
    for (tag, name, _) in held.iter().filter(|h| h.0 == cable.tag) {
        super::super::plugins_ui::run_named(&mut s, &plugins, "assign_core", assign(tag, name, None).1).unwrap();
    }
    let choices = core_choices(&s.prj, &s.analysis.connections, &cable.tag, &core);
    let (key, label) = choices.first().cloned().expect("a connection on the cable");
    assert_eq!(choices.iter().filter(|c| c.0 == key).count(), 1, "each connection once");
    assert!(label.contains(" - "), "{label}");
    assert_eq!(connection_label(&s.prj, &s.analysis.connections, key).as_deref(), Some(label.as_str()));
    let run = |s: &mut Session, (name, args): (&str, Value)| super::super::plugins_ui::run_named(s, &plugins, name, args).unwrap();
    let row = |s: &Session| s.prj.cable(&cable.tag).unwrap().core_row(&core).cloned();
    run(&mut s, assign(&cable.tag, &core, Some(key)));
    assert_eq!(row(&s).unwrap().connection, Some(key));
    run(&mut s, assign(&cable.tag, &core, None));
    assert_eq!(row(&s).unwrap().connection, None);
    run(&mut s, ("set_core_spare", json!({ "cable": cable.tag, "core": core, "spare": true })));
    assert!(row(&s).unwrap().spare);
    run(&mut s, ("add_shield", json!({ "cable": cable.tag, "extent": "all" })));
    let c = s.prj.cable(&cable.tag).unwrap().clone();
    let shield = c.shields.last().unwrap();
    assert_eq!(shield_text(&c, shield), tr_fmt!("{}: over all cores", tr("Shield")));
    run(&mut s, ("remove_shield", json!({ "cable": cable.tag, "shield": shield.id })));
    assert_eq!(s.prj.cable(&cable.tag).unwrap().shields.len(), cable.shields.len());
    s.undo();
    assert_eq!(s.prj.cable(&cable.tag).unwrap().shields.len(), cable.shields.len() + 1);
}

#[test]
fn a_group_shield_names_its_cores() {
    let mut c = Cable { tag: "-W1".into(), cores: "BK BU".into(), ..Default::default() };
    c.core_rows = vec![openecraft_core::model::line::Core { id: 5, name: "BU".into(), ..Default::default() }];
    let s = Shield { id: 6, name: "S1".into(), extent: ShieldExtent::Group, cores: vec![5], ends: Default::default() };
    assert_eq!(shield_text(&c, &s), tr_fmt!("{}: over the cores {}", "S1", "BU"));
    let none = Shield { extent: ShieldExtent::None, cores: Vec::new(), ..s };
    assert_eq!(shield_text(&c, &none), tr_fmt!("{}: none", "S1"));
}

/// The row of a core a wire names follows that wire, so the pane does not offer to change it.
#[test]
fn the_cores_the_drawing_names_are_known() {
    let mut prj = sample::demo_project();
    for w in prj.pages.iter_mut().flat_map(|p| &mut p.wires) {
        w.core.clear();
    }
    for d in prj.pages.iter_mut().flat_map(|p| &mut p.conn_defs) {
        d.core.clear();
    }
    assert!(named_cores(&prj).is_empty(), "a wire of a cable without a core names none");
    let w = prj.pages.iter_mut().flat_map(|p| &mut p.wires).next().unwrap();
    (w.cable, w.core) = ("-W1".into(), "BK".into());
    assert_eq!(named_cores(&prj).into_iter().collect::<Vec<_>>(), [("-W1".to_string(), "BK".to_string())]);
}

/// Plan 2.29, PR 4: a hose line is offered the hoses no other core carries, which its command takes.
#[test]
fn a_core_of_a_hose_line_is_offered_hoses() {
    let mut s = Session::new((sample::EXAMPLES.iter().find(|e| e.key == "pneumatic_press").unwrap().build)(), None);
    s.analysis = openecraft_core::analysis::Analysis::build(&s.prj);
    assert!(hose_labels(&s.prj, &s.analysis.open).is_empty(), "no line carries hoses");
    let plugins = plugins();
    let run = |s: &mut Session, (name, args): (&str, Value)| super::super::plugins_ui::run_named(s, &plugins, name, args).unwrap();
    run(&mut s, ("add_cable", json!({ "tag": "-H1", "cores": "1 2", "media": "hose" })));
    let hoses = hose_labels(&s.prj, &s.analysis.open);
    let (key, label) = hose_choices(&s.prj, &hoses, "-H1", "1").first().cloned().expect("a hose");
    assert!(label.contains(" - "), "{label}");
    run(&mut s, assign("-H1", "1", Some(key)));
    assert_eq!(s.prj.cable("-H1").unwrap().core_row("1").unwrap().connection, Some(key));
    assert!(hose_choices(&s.prj, &hoses, "-H1", "1").iter().any(|h| h.0 == key), "its own stays offered");
    assert!(hose_choices(&s.prj, &hoses, "-H1", "2").iter().all(|h| h.0 != key), "another core carries it");
}

/// F09.10: missing data reads as not verified, never as enough.
#[test]
fn the_pane_says_whether_the_rated_voltage_suffices() {
    openecraft_i18n::with_lang(openecraft_i18n::Lang::En, || {
        let carried = cable_voltage::Carried { stated: Some(400.0), between: Some(400.0), connections: 1, ..Default::default() };
        let of = |rated: Option<f32>, open: usize| CableVoltage { cable: 1, tag: "-W1".into(), text: "U".into(), of_part: false, rated, carried: cable_voltage::Carried { open, ..carried.clone() } };
        assert_eq!(voltage_text(&of(Some(500.0), 0)).unwrap(), "Rated voltage U: enough for 400 V");
        assert_eq!(voltage_text(&of(Some(300.0), 1)).unwrap(), "Rated voltage U: too low for 400 V");
        assert!(voltage_text(&of(Some(500.0), 1)).unwrap().contains("not verified"));
        assert!(voltage_text(&of(None, 0)).unwrap().contains("not verified"));
        assert_eq!(voltage_text(&CableVoltage { carried: Default::default(), ..of(None, 0) }), None);
    });
}

/// F09.10: the text of the filter box keeps the cables whose tag, type or part contains it, in the grouped views too.
#[test]
fn the_filter_box_keeps_the_cables_that_contain_its_text() {
    let mut s = Session::new(sample::demo_project(), None);
    for args in [json!({ "tag": "=T1-W901", "cable_type": "XYZ-J 5x1.5" }), json!({ "tag": "=T1-W902" }), json!({ "tag": "=T2-W903" })] {
        super::super::plugins_ui::run_named(&mut s, &plugins(), "add_cable", args).unwrap();
    }
    s.edit(Origin::default(), "part", |p| p.cables.iter_mut().find(|c| c.tag == "=T1-W902").unwrap().part = "MAKER.xyz".into());
    let expected = std::collections::BTreeSet::from(["=T1-W901", "=T1-W902"].map(String::from));
    let mut pane = CablesPane { filter: "xyz".into(), ..Default::default() };
    let shown = |pane: &mut CablesPane, s: &mut Session, views: &PaneViews| {
        pane.shown = true;
        pane.update(s, &plugins(), views);
        assert!(pane.error.is_none(), "{:?}", pane.error);
        pane.tags().cloned().collect::<std::collections::BTreeSet<_>>()
    };
    let mut views = PaneViews::default();
    for name in ["cables", "cables_by_structure", "cables_by_type", "cables_by_part"] {
        views.choose(&ReportRoot::Cable, name);
        assert_eq!(shown(&mut pane, &mut s, &views), expected, "{name}");
    }
    pane.filter = "w903".into();
    assert!(!pane.is_current(&s), "another text asks the view again");
    assert_eq!(shown(&mut pane, &mut s, &views), std::collections::BTreeSet::from(["=T2-W903".to_string()]));
    pane.filter.clear();
    assert_eq!(shown(&mut pane, &mut s, &views).len(), s.prj.cables.len());
}

/// F09.10: a part that states no cores is said to be not verified; one the cable matches says nothing.
#[test]
fn the_pane_names_what_the_cable_lacks_of_its_part() {
    assert_eq!(part_text(Some(&AgainstPart { in_part: vec![true], missing: Vec::new() })), None);
    let (text, open) = part_text(Some(&AgainstPart { in_part: vec![false], missing: vec!["BU".into(), "GNYE".into()] })).unwrap();
    assert!(!open && text.ends_with(": BU GNYE"), "{text}");
    let (text, open) = part_text(None).unwrap();
    assert!(open && text.contains("not verified"), "{text}");
    // Kept for the cables with a part, anew after an edit.
    let ctx = egui::Context::default();
    let mut s = Session::new(sample::demo_project(), None);
    let mut pane = CablesPane::default();
    frame(&ctx, &mut pane, &mut s);
    frame(&ctx, &mut pane, &mut s);
    let with_part = s.prj.cables.iter().filter(|c| !c.part.is_empty()).count();
    assert!(with_part > 0 && pane.drawn.parts.len() == with_part);
    assert!(pane.drawn.parts.values().flatten().all(|a| a.missing.is_empty()), "the demo has the cores of its parts");
}
