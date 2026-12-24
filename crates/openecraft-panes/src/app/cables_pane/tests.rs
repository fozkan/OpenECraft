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
    for (pi, pg) in prj.pages.iter().enumerate() {
        for w in pg.wires.iter().filter(|w| !w.cable.is_empty()) {
            cores.entry(w.cable.as_str()).or_default().push((w.core.clone(), pi, w.id));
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
        let mut s = Session::new(prj, None);
        s.analysis = openecraft_core::analysis::Analysis::build(&s.prj);
        let mut pane = CablesPane { shown: true, ..Default::default() };
        pane.update(&mut s, &plugins(), &PaneViews::default());
        let before = navigator_cables(&s.prj);
        cabled += usize::from(before.iter().any(|c| !c.1.is_empty()));
        assert_eq!(pane_cables(&pane, &s), before, "sample {i}");
    }
    assert!(cabled > 1, "the samples have cables with cores: {cabled}");
}

/// A frame of the pane as the editor draws it: the view brought up to date, then the pane.
fn frame(ctx: &egui::Context, pane: &mut CablesPane, s: &mut Session) {
    pane.update(s, &plugins(), &PaneViews::default());
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() }, |ui| {
        pane.ui(ui, s, &CablesCan { add: true, rename: true, target: "" });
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
