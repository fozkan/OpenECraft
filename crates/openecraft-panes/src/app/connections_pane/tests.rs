use super::*;
use openecraft_core::engine::Origin;
use openecraft_core::netlist::pin_designation;
use openecraft_core::{conndef, sample, wirenum};

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

/// A session of `prj` with its analysis built.
fn session(prj: Project) -> Session {
    let mut s = Session::new(prj, None);
    s.wait_opened(&plugins());
    s
}

/// The demo and every example.
fn samples() -> Vec<(String, Project)> {
    let mut out = vec![("demo".to_string(), sample::demo_project())];
    out.extend(sample::EXAMPLES.iter().map(|e| (e.key.to_string(), (e.build)())));
    out
}

/// The wires of a unit as page and id.
type Wires = Vec<(usize, u64)>;

/// The lines (title and wires) the pane drew before it drew the view: made from the analysis on
/// every frame.
fn navigator_lines(prj: &Project, an: &Analysis, filter: &str) -> Vec<(String, Wires)> {
    let f = filter.to_lowercase();
    let mut rows: Vec<(String, String, Wires)> = Vec::new();
    let points = conndef::Index::all(prj);
    for net in wirenum::units(prj, &an.open).iter().filter(|n| !n.wires.is_empty()) {
        let number = wirenum::number_in(prj, &points, net);
        let mut pins: Vec<String> = net.pins.iter().map(|p| pin_designation(prj, *p)).collect();
        pins.sort_by(|a, b| natural_cmp(a, b));
        pins.dedup();
        let text = pins.join(" – ");
        if !f.is_empty() && !number.to_lowercase().contains(&f) && !text.to_lowercase().contains(&f) && !net.name.to_lowercase().contains(&f) {
            continue;
        }
        rows.push((number, text, net.wires.clone()));
    }
    rows.sort_by(|a, b| natural_cmp(&a.0, &b.0).then_with(|| natural_cmp(&a.1, &b.1)));
    rows.into_iter().map(|(number, text, wires)| (if number.is_empty() { format!("–  {text}") } else { format!("{number}  {text}") }, wires)).collect()
}

/// The lines the pane draws now.
fn pane_lines(pane: &ConnectionsPane) -> Vec<(String, Wires)> {
    pane.units().map(|u| (u.title(), u.wires.clone())).collect()
}

/// A frame of the pane as the editor draws it: the view brought up to date, then the pane.
fn frame(ctx: &egui::Context, pane: &mut ConnectionsPane, s: &mut Session) {
    pane.update(s, &plugins(), &PaneViews::default());
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() }, |ui| {
        pane.ui(ui, s, true);
    })
    .textures_delta
    .clear();
}

#[test]
fn the_pane_draws_the_connections_and_order_of_before_on_every_sample() {
    let mut wired = 0;
    for (name, prj) in samples() {
        let mut s = session(prj);
        let all = navigator_lines(&s.prj, &s.analysis, "");
        wired += usize::from(!all.is_empty());
        // A piece of a number and of a connection point, as typed.
        let number = all.iter().map(|l| l.0.split("  ").next().unwrap_or_default()).find(|n| n.len() > 1 && *n != "–").map(|n| n[1..].to_string()).unwrap_or_default();
        let point = all.first().map(|l| l.0.rsplit(' ').next().unwrap_or_default().to_lowercase()).unwrap_or_default();
        for filter in ["", "-k", "x1", number.as_str(), point.as_str()] {
            let mut pane = ConnectionsPane { filter: filter.to_string(), shown: true, ..Default::default() };
            pane.update(&mut s, &plugins(), &PaneViews::default());
            assert_eq!(pane_lines(&pane), navigator_lines(&s.prj, &s.analysis, filter), "{name}, filter {filter:?}");
        }
    }
    assert!(wired > 2, "the samples have wires: {wired}");
}

#[test]
fn the_units_are_built_once_per_analysis_and_an_idle_frame_evaluates_none() {
    let ctx = egui::Context::default();
    let mut s = session(sample::demo_project());
    let mut pane = ConnectionsPane::default();
    frame(&ctx, &mut pane, &mut s);
    assert_eq!(s.views_evaluated(), 0, "the first frame shows the pane, the next one asks for the view");
    frame(&ctx, &mut pane, &mut s);
    let all = s.views_evaluated();
    assert!(all > 0 && all == pane.units().count(), "{all}");
    for _ in 0..3 {
        frame(&ctx, &mut pane, &mut s);
    }
    assert_eq!(s.views_evaluated(), all, "idle frames evaluate no row");
    // Typing in the filter evaluates nothing.
    pane.filter = "-k".into();
    frame(&ctx, &mut pane, &mut s);
    assert_eq!(s.views_evaluated(), all);
    assert!(pane.units().count() < all);
    // An edit is built with its analysis, once; a pane not drawn asks for nothing.
    pane.update(&mut s, &plugins(), &PaneViews::default());
    let page = s.prj.pages.iter().position(|p| !p.symbols.is_empty()).unwrap();
    let before = s.analysis.id;
    s.edit(Origin::default(), "move", |p| p.pages[page].symbols[0].pos.x += 8.0);
    s.refresh(&plugins(), false);
    assert_ne!(s.analysis.id, before);
    pane.update(&mut s, &plugins(), &PaneViews::default());
    assert_eq!(s.views_evaluated(), all, "not drawn: nothing");
    for _ in 0..3 {
        frame(&ctx, &mut pane, &mut s);
    }
    assert_eq!(s.views_evaluated() - all, openecraft_view::wire_units(&s.prj, &s.analysis).len(), "one build for the new analysis");
}

/// #1230 review: a view that could not be had was asked for again (and the pane repainted) on
/// every frame.
#[test]
fn a_view_that_cannot_be_had_is_asked_for_again_only_after_a_change() {
    let mut s = session(sample::demo_project());
    let mut plugins = plugins();
    plugins.set_enabled("project_views", false);
    let mut pane = ConnectionsPane { shown: true, ..Default::default() };
    pane.update(&mut s, &plugins, &PaneViews::default());
    assert!(pane.kept.is_none() && pane.error.is_some());
    assert!(pane.is_current(&s), "the error holds: no repaint and no new request every frame");
    pane.filter = "k".into();
    assert!(!pane.is_current(&s));
    plugins.set_enabled("project_views", true);
    pane.shown = true;
    pane.update(&mut s, &plugins, &PaneViews::default());
    assert!(pane.kept.is_some() && pane.error.is_none());
}

/// F06.7: a click chooses one connection, Ctrl adds or takes away, Shift chooses a range.
#[test]
fn connections_are_chosen_like_files() {
    let ctx = egui::Context::default();
    let mut s = session(sample::demo_project());
    let mut pane = ConnectionsPane::default();
    frame(&ctx, &mut pane, &mut s);
    frame(&ctx, &mut pane, &mut s);
    let all: Vec<u64> = pane.units().map(|u| u.wires[0].1).collect();
    let (plain, ctrl, shift) = (egui::Modifiers::default(), egui::Modifiers::COMMAND, egui::Modifiers::SHIFT);
    pane.choose(all[1], plain);
    assert_eq!(pane.chosen, BTreeSet::from([all[1]]));
    pane.choose(all[4], shift);
    assert_eq!(pane.chosen, all[1..=4].iter().copied().collect());
    pane.choose(all[2], ctrl);
    assert!(!pane.chosen.contains(&all[2]) && pane.chosen.len() == 3);
    pane.choose(all[6], ctrl);
    assert_eq!(pane.chosen.len(), 4);
    pane.choose(all[0], plain);
    assert_eq!(pane.chosen, BTreeSet::from([all[0]]));
    // The values of several: what they share, nothing where they differ.
    let unit = |number: &str, color: &str| WireUnit { number: number.into(), color: color.into(), ..Default::default() };
    let (a, b) = (unit("1", "BU"), unit("2", "BU"));
    assert_eq!(Typed::of(&[&a, &b]), Typed { color: "BU".into(), ..Default::default() });
}

/// F06.7: the pane offers to carry a changed number over while other connections have the old one and one has the new.
#[test]
fn the_connections_that_still_have_a_changed_number_are_counted() {
    let mut prj = sample::demo_project();
    let open = openecraft_core::netlist::Netlist::build(&prj, false);
    let units: Vec<Wires> = wirenum::units(&prj, &open).iter().filter(|u| !u.wires.is_empty() && !u.fluid).take(3).map(|u| u.wires.clone()).collect();
    conndef::set_numbers(&mut prj, &units.iter().map(|w| (w.as_slice(), "Q12")).collect::<Vec<_>>(), true);
    assert_eq!(still_numbered(&session(prj.clone()), "Q12", "Q15"), 0);
    conndef::set_number(&mut prj, &units[0], "Q15", true);
    assert_eq!(still_numbered(&session(prj), "Q12", "Q15"), 2);
}
