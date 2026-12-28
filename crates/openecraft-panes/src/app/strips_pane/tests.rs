use super::*;
use openecraft_core::engine::Origin;
use openecraft_core::strips::ElementKind;
use openecraft_core::symbols::Func;
use openecraft_core::{plugs, sample};

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

/// A session of `prj` with its analysis built.
fn session(prj: Project) -> Session {
    let mut s = Session::new(prj, None);
    s.wait_opened(&plugins());
    s
}

/// A line of the pane: its text, the symbol it leads to and the designation it places.
type Line = (String, Option<(usize, u64)>, Option<String>);
type Groups = Vec<(String, Vec<Line>)>;

/// The strips the pane drew before it drew the view: read from all pages on every frame.
fn navigator_strips(prj: &Project) -> Groups {
    let placed = |tag: &str, label: &str| {
        prj.pages.iter().enumerate().find_map(|(pi, pg)| {
            pg.symbols.iter().find(|s| s.tag == tag && s.label == label && prj.symbol(&s.sym).is_some_and(|d| s.func(&d) == Func::Terminal)).map(|s| (pi, s.id))
        })
    };
    let lines = |tag: &String| {
        let line = |e: &strips::Element| match &e.kind {
            ElementKind::Terminal(label) => Some((if e.levels.is_empty() { label.clone() } else { e.designations().join(" / ") }, placed(tag, label), None)),
            ElementKind::Spare(label) => Some((tr_fmt!("{} (spare)", label), None, Some(label.clone()))),
            _ => None,
        };
        strips::strip_layout(prj, tag).iter().filter_map(line).collect()
    };
    strips::strip_tags(prj).iter().map(|tag| (tag.clone(), lines(tag))).collect()
}

/// The plugs the pane drew before.
fn navigator_plugs(prj: &Project, an: &Analysis) -> Groups {
    let line = |r: &plugs::Row| match r.pins.first() {
        Some(p) => {
            let targets = [r.socket.as_str(), r.pin.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" | ");
            (if targets.is_empty() { r.label.clone() } else { format!("{}  › {targets}", r.label) }, Some((p.page, p.id)), None)
        }
        None => (tr_fmt!("{} (unused)", r.label), None, Some(r.label.clone())),
    };
    plugs::plug_tags(prj).iter().map(|plug| (plug.clone(), plugs::rows(prj, plug, &an.netlist, &an.open).iter().map(line).collect())).collect()
}

/// What the pane draws now.
fn pane_groups(pane: &StripsPane) -> (Groups, Groups) {
    let strips = pane.kept.strips.iter().flat_map(|g| &g.1).map(|(tag, list)| (tag.clone(), list.iter().map(|t| (t.title(), t.place, t.spare.then(|| t.label.clone()))).collect()));
    let plugs = pane.kept.plugs.iter().flat_map(|g| &g.1).map(|(tag, list)| (tag.clone(), list.iter().map(|p| (p.title(), p.place, p.place.is_none().then(|| p.label.clone()))).collect()));
    (strips.collect(), plugs.collect())
}

fn updated(s: &mut Session) -> StripsPane {
    let mut pane = StripsPane { shown: true, ..Default::default() };
    pane.update(s, &plugins(), &PaneViews::default());
    assert_eq!(pane.error, None);
    pane
}

/// A frame of the pane as the editor draws it: the views brought up to date, then the pane.
fn frame(ctx: &egui::Context, pane: &mut StripsPane, s: &mut Session) {
    pane.update(s, &plugins(), &PaneViews::default());
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() }, |ui| {
        pane.ui(ui, s, true, &[]);
    })
    .textures_delta
    .clear();
}

#[test]
fn the_pane_draws_the_strips_and_plugs_of_before_on_every_sample() {
    let (mut terminals, mut pins) = (0, 0);
    let samples = std::iter::once(sample::demo_project()).chain(sample::EXAMPLES.iter().map(|e| (e.build)()));
    for (i, mut prj) in samples.enumerate() {
        // The samples couple no plugs: the first two of each are.
        if let [a, b, ..] = plugs::plug_tags(&prj).as_slice() {
            plugs::couple(&mut prj, a, b).unwrap();
        }
        let mut s = session(prj);
        let before = (navigator_strips(&s.prj), navigator_plugs(&s.prj, &s.analysis));
        terminals += before.0.iter().map(|g| g.1.len()).sum::<usize>();
        pins += before.1.iter().map(|g| g.1.len()).sum::<usize>();
        assert_eq!(pane_groups(&updated(&mut s)), before, "sample {i}");
    }
    assert!(terminals > 5 && pins > 2, "the samples have {terminals} terminals and {pins} pins");
}

#[test]
fn a_strip_without_terminals_is_listed_and_shows_its_new_spare() {
    let mut prj = sample::demo_project();
    for tag in ["-X0", "-X99"] {
        prj.strips.insert(tag.into(), Default::default());
    }
    let mut s = session(prj);
    let pane = updated(&mut s);
    assert_eq!(pane_groups(&pane).0, navigator_strips(&s.prj));
    assert!(pane.kept.strips[0].1.iter().any(|g| g.0 == "-X99" && g.1.is_empty()));
    s.edit(Origin::default(), "spare", |p| {
        strips::add_spare(p, "-X99").unwrap();
    });
    assert!(!pane.is_current(&s));
    let strips = updated(&mut s).kept.strips.remove(0).1;
    assert!(strips.iter().any(|g| g.0 == "-X99" && g.1.len() == 1 && g.1[0].spare));
}

/// A view with a filter cannot tell whether it keeps a strip that has no row.
#[test]
fn a_strip_without_terminals_is_listed_only_in_a_view_without_a_filter() {
    let mut prj = sample::demo_project();
    prj.strips.insert("-X99".into(), Default::default());
    let view = |name: &str, filter: &str| ViewDef { name: name.into(), root: ReportRoot::StripTerminal, filter: filter.into(), ..Default::default() };
    prj.forms.view_defs = vec![view("all", ""), view("some", "strip.spare")];
    let mut s = session(prj);
    for (name, listed) in [("all", true), ("some", false)] {
        let mut views = PaneViews::default();
        views.choose(&ReportRoot::StripTerminal, name);
        let mut pane = StripsPane { shown: true, ..Default::default() };
        pane.update(&mut s, &plugins(), &views);
        assert_eq!(pane.error, None);
        assert_eq!(pane_groups(&pane).0.iter().any(|g| g.0 == "-X99"), listed, "{name}");
    }
}

#[test]
fn an_idle_frame_evaluates_no_terminal_and_an_edit_all_of_them_once() {
    let ctx = egui::Context::default();
    let mut s = session(sample::demo_project());
    let mut pane = StripsPane::default();
    frame(&ctx, &mut pane, &mut s);
    assert_eq!(s.views_evaluated(), 0, "the first frame shows the pane, the next one asks for the views");
    frame(&ctx, &mut pane, &mut s);
    let all = s.views_evaluated();
    assert_eq!(all, pane.kept.strips.iter().flat_map(|g| &g.1).map(|g| g.1.len()).sum::<usize>() + pane.kept.plugs.iter().flat_map(|g| &g.1).map(|g| g.1.len()).sum::<usize>());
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
    assert_eq!(s.views_evaluated(), 2 * all, "once after the edit");
}

#[test]
fn every_pin_placed_while_an_analysis_is_built_is_listed() {
    let mut s = session(sample::demo_project());
    // Builds that never end: the analysis shown stays the empty one.
    s.set_runner(Some(openecraft_jobs::Runner::new(std::mem::forget, || {})));
    let page = s.prj.pages.iter().position(|p| !p.symbols.is_empty()).unwrap();
    for label in ["1", "2"] {
        s.edit(Origin::default(), "place", |p| {
            let id = p.new_id();
            p.pages[page].symbols.push(openecraft_core::model::SymbolInst { id, sym: "plug_m".into(), tag: "-XP9".into(), label: label.into(), ..Default::default() });
        });
        s.commit(true);
        s.refresh(&plugins(), false);
        assert_eq!(s.analysis.id, 0);
        assert_eq!(pane_groups(&updated(&mut s)).1, navigator_plugs(&s.prj, &s.analysis), "{label}");
    }
}

/// A plug defined without a placed pin is listed with its pins, each with the symbol of its side;
/// one without pins too.
#[test]
fn a_defined_plug_is_listed_with_its_open_pins() {
    let mut prj = Project::default();
    for tag in ["-X10", "-X11"] {
        plugs::define(&mut prj, tag, plugs::Definition { side: Some(openecraft_core::symbols::PinKind::Male), ..Default::default() }).unwrap();
    }
    plugs::add_pins(&mut prj, "-X10", &["1".into(), "2".into()], None).unwrap();
    let mut s = session(prj);
    let pane = updated(&mut s);
    let listed: Vec<(String, Vec<(&str, &str)>)> = pane.kept.plugs.iter().flat_map(|g| &g.1).map(|(tag, pins)| (tag.clone(), pins.iter().map(|p| (p.label.as_str(), p.symbol)).collect())).collect();
    assert_eq!(listed, [("-X10".to_string(), vec![("1", "plug_m"), ("2", "plug_m")]), ("-X11".to_string(), Vec::new())]);
}
