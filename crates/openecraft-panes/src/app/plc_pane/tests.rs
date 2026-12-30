use super::*;
use openecraft_core::engine::Origin;
use openecraft_core::plc::{self, AddressKey};
use openecraft_core::sample;
use openecraft_core::unplaced::{plc_channels, Unplaced};

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

/// A session of `prj` with its analysis built.
fn session(prj: Project) -> Session {
    let mut s = Session::new(prj, None);
    s.wait_opened(&plugins());
    s
}

/// A line of the pane: its text and what it leads to or places.
type Line = (String, Result<(usize, u64), Unplaced>);

/// The cards (title and lines) the pane drew before it drew the view: made on every frame.
fn navigator_cards(prj: &Project, an: &Analysis) -> Vec<(String, Vec<Line>)> {
    let points = plc::points(prj, &an.netlist);
    let unplaced = plc_channels(prj);
    // Since F10.9 a card without channels is listed too.
    let mut cards: Vec<String> = points.iter().map(|p| p.card.clone()).chain(unplaced.iter().map(|u| u.tag.clone())).chain(plc::cards(prj)).collect();
    cards.sort_by(|a, b| natural_cmp(a, b));
    cards.dedup();
    let line = |p: &plc::Point| {
        let kind = p.io_kind();
        let mut text = format!("{}  {kind}  {}", p.address, p.function_text);
        if p.channel == p.address && !p.channel.is_empty() {
            text = format!("{} ({})  {kind}  {}", p.channel, p.terminal, p.function_text);
        } else if !p.channel.is_empty() {
            text = format!("{} ({})  {text}", p.channel, p.terminal);
        }
        if !p.connected.is_empty() {
            text = format!("{text}  › {}", p.connected);
        }
        (text, Ok((p.page, p.id)))
    };
    let of = |card: &String| {
        let placed: Vec<&plc::Point> = points.iter().filter(|p| &p.card == card).collect();
        let open: Vec<&Unplaced> = unplaced.iter().filter(|u| &u.tag == card).collect();
        let mut rows: Vec<(AddressKey, Line)> = placed
            .iter()
            .map(|p| (plc::address_key(&p.address), line(p)))
            .chain(open.iter().map(|u| (plc::address_key(&u.label), (format!("{}  –", u.label), Err((*u).clone())))))
            .collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        let title = if open.is_empty() { format!("{card}  ({})", placed.len()) } else { tr_fmt!("{}  ({} placed, {} free)", card, placed.len(), open.len()) };
        (title, rows.into_iter().map(|r| r.1).collect())
    };
    let mut out: Vec<_> = cards.iter().map(of).collect();
    // The pane lists them by station and rack.
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The cards the pane draws now.
fn pane_cards(pane: &PlcPane) -> Vec<(String, Vec<Line>)> {
    let line = |p: &PlcPoint| match p {
        PlcPoint::Placed(_) => (p.title(), Ok(p.place().unwrap())),
        PlcPoint::Free(u) => (p.title(), Err(u.clone())),
        PlcPoint::Card(_) => unreachable!("a card without channels has none"),
    };
    let mut out: Vec<_> = pane.cards().map(|(card, points)| (card_title(card, points), points.iter().map(line).collect())).collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// A frame of the pane as the editor draws it: the view brought up to date, then the pane.
fn frame(ctx: &egui::Context, pane: &mut PlcPane, s: &mut Session) {
    pane.update(s, &plugins(), &PaneViews::default());
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() }, |ui| {
        pane.ui(ui, s, &[]);
    })
    .textures_delta
    .clear();
}

#[test]
fn the_pane_draws_the_cards_and_channels_of_before_on_every_sample() {
    let (mut placed, mut free) = (0, 0);
    let samples = std::iter::once(sample::demo_project()).chain(sample::EXAMPLES.iter().map(|e| (e.build)()));
    for (i, prj) in samples.enumerate() {
        let mut s = session(prj);
        let mut pane = PlcPane { shown: true, ..Default::default() };
        pane.update(&mut s, &plugins(), &PaneViews::default());
        let before = navigator_cards(&s.prj, &s.analysis);
        placed += before.iter().flat_map(|c| &c.1).filter(|l| l.1.is_ok()).count();
        free += before.iter().flat_map(|c| &c.1).filter(|l| l.1.is_err()).count();
        assert_eq!(pane_cards(&pane), before, "sample {i}");
    }
    assert!(placed > 5 && free > 5, "the samples have channels: {placed} placed, {free} free");
}

#[test]
fn the_channels_are_built_once_per_analysis_and_an_idle_frame_evaluates_none() {
    let ctx = egui::Context::default();
    let mut s = session(sample::demo_project());
    let mut pane = PlcPane::default();
    frame(&ctx, &mut pane, &mut s);
    assert_eq!(s.views_evaluated(), 0, "the first frame shows the pane, the next one asks for the view");
    frame(&ctx, &mut pane, &mut s);
    let all = s.views_evaluated();
    // A card without channels has a row of its own.
    assert_eq!(all, pane.cards().map(|c| c.1.len().max(1)).sum::<usize>());
    assert!(all > 0);
    for _ in 0..3 {
        frame(&ctx, &mut pane, &mut s);
    }
    assert_eq!(s.views_evaluated(), all, "idle frames evaluate no row");
    let page = s.prj.pages.iter().position(|p| !p.symbols.is_empty()).unwrap();
    s.edit(Origin::default(), "move", |p| p.pages[page].symbols[0].pos.x += 8.0);
    s.refresh(&plugins(), false);
    for _ in 0..3 {
        frame(&ctx, &mut pane, &mut s);
    }
    assert_eq!(s.views_evaluated(), 2 * all, "one build for the new analysis");
}

#[test]
fn a_view_that_cannot_be_had_is_asked_for_again_only_after_a_change() {
    let mut s = session(sample::demo_project());
    let mut off = plugins();
    off.set_enabled("project_views", false);
    let mut pane = PlcPane { shown: true, ..Default::default() };
    pane.update(&mut s, &off, &PaneViews::default());
    assert!(pane.cards().next().is_none() && pane.error.is_some());
    assert!(pane.is_current(&s), "the error holds: no repaint and no new request every frame");
}

#[test]
fn every_channel_placed_while_an_analysis_is_built_leaves_the_free_ones() {
    let mut s = session(sample::demo_project());
    // Builds that never end: the analysis shown stays the empty one.
    s.set_runner(Some(openecraft_jobs::Runner::new(std::mem::forget, || {})));
    let mut pane = PlcPane { shown: true, ..Default::default() };
    pane.update(&mut s, &plugins(), &PaneViews::default());
    let free: Vec<Unplaced> = pane.cards().flat_map(|c| &c.1).filter_map(|p| if let PlcPoint::Free(u) = p { Some(u.clone()) } else { None }).collect();
    assert!(free.len() > 1);
    let page = s.prj.pages.iter().position(|p| !p.symbols.is_empty()).unwrap();
    for u in &free[..2] {
        s.edit(Origin::default(), "place", |p| {
            let id = p.new_id();
            p.pages[page].symbols.push(openecraft_core::model::SymbolInst { id, sym: u.symbol.into(), tag: u.tag.clone(), label: u.label.clone(), ..Default::default() });
        });
        s.commit(true);
        s.refresh(&plugins(), false);
        assert_eq!(s.analysis.id, 0);
        pane.shown = true;
        pane.update(&mut s, &plugins(), &PaneViews::default());
        assert_eq!(pane_cards(&pane), navigator_cards(&s.prj, &s.analysis), "{}", u.label);
    }
}

/// The demo with two stations of a rack each: `-A1` on the first, `-A9` (no channels) on the
/// second, `-A3` (no channels) on none.
fn two_stations() -> Project {
    use openecraft_core::model::plc_hw::{Rack, Station};
    let mut prj = sample::demo_project();
    for (station, rack, card) in [("S1", "0", "-A1"), ("S2", "1", "-A9")] {
        let (id, rack_id) = (prj.new_id(), prj.new_id());
        prj.plc.stations.push(Station { id, name: station.into(), racks: vec![Rack { id: rack_id, number: rack.into(), ..Default::default() }], ..Default::default() });
        let c = prj.plc_cards.entry(card.into()).or_default();
        (c.station, c.rack, c.rack_number, c.station_name) = (id, rack_id, String::new(), String::new());
    }
    prj.plc_cards.entry("-A3".into()).or_default();
    prj
}

/// The headings of the groups and the cards with their free channels, as an outline.
fn outline(g: &Group, depth: usize, out: &mut Vec<String>) {
    for sub in &g.groups {
        out.push(format!("{}{}", "  ".repeat(depth), sub.heading));
        outline(sub, depth + 1, out);
    }
    for (card, points) in &g.cards {
        let free = points.iter().filter(|p| matches!(p, PlcPoint::Free(_))).count();
        out.push(format!("{}{card} {free}", "  ".repeat(depth)));
    }
}

#[test]
fn the_cards_stand_below_their_station_and_rack_with_their_free_channels_and_the_filter_narrows_them() {
    let mut s = session(two_stations());
    let mut pane = PlcPane { shown: true, ..Default::default() };
    pane.update(&mut s, &plugins(), &PaneViews::default());
    let mut lines = Vec::new();
    outline(&pane.kept, 0, &mut lines);
    let at = |text: &str| lines.iter().position(|l| l.trim_start().starts_with(text)).unwrap_or_else(|| panic!("no {text} in {lines:#?}"));
    let free = lines[at("-A1 ")].trim().rsplit(' ').next().unwrap().parse::<usize>().unwrap();
    assert!(free > 0, "{lines:#?}");
    assert_eq!([at("S1"), at(&tr_fmt!("Rack {}", "0")), at("-A1 ")], [0, 1, 2], "{lines:#?}");
    assert_eq!(lines[at("-A1 ")], format!("    -A1 {free}"));
    assert_eq!(&lines[at("S2")..at("S2") + 3], ["S2".to_string(), format!("  {}", tr_fmt!("Rack {}", "1")), "    -A9 0".into()]);
    assert!(at(tr("No station")) > at("S2"));
    assert!(at("-A3 ") > at(tr("No station")));
    assert_eq!(lines[at("-A3 ")], "  -A3 0", "below No station, without the lone rack without a number: {lines:#?}");
    assert!(pane.cards().any(|c| c.0 == "-A9" && c.1.is_empty()), "a card without channels is listed");

    pane.filter = "-a9".into();
    assert!(!pane.is_current(&s), "a new filter asks for the view again");
    pane.shown = true;
    pane.update(&mut s, &plugins(), &PaneViews::default());
    assert_eq!(pane.cards().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["-A9"]);
    pane.filter = "S1".into();
    pane.shown = true;
    pane.update(&mut s, &plugins(), &PaneViews::default());
    assert!(pane.cards().all(|c| c.0 == "-A1") && pane.cards().count() == 1);

    let mut by_type = PaneViews::default();
    by_type.choose(&ReportRoot::PlcPoint, "plc_by_type");
    pane.filter.clear();
    pane.shown = true;
    pane.update(&mut s, &plugins(), &by_type);
    assert_eq!(pane.def.name, "plc_by_type");
    assert!(pane.cards().any(|c| c.0 == "-A9"), "the other view lists the cards too");
}
