use super::*;
use openecraft_core::model::frame::PlotFrame;
use openecraft_core::model::numbering_schemes::{ItemScheme, Segment};
use openecraft_core::sample::demo_project;

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

fn frame(name: &str, width: f32) -> PlotFrame {
    PlotFrame { name: name.into(), custom: [width, 297.0], ..Default::default() }
}

/// The demo with a frame `house` of General, `acme` and `works`, a frame `only` of `works`, a list of its own for
/// the macros and a pinned symbol.
fn project() -> Project {
    let mut prj = demo_project();
    prj.forms.frames.push(frame("house", 420.0));
    let s = &mut prj.standards;
    s.order = vec!["acme".into(), "works".into()];
    s.kinds.insert("macro".into(), vec!["works".into()]);
    s.masters.insert(GENERAL.into(), "S:/library".into());
    s.libraries.entry("acme".into()).or_default().plot_frame.push(frame("house", 430.0));
    let works = s.libraries.entry("works".into()).or_default();
    works.plot_frame.push(frame("house", 440.0));
    works.plot_frame.push(frame("only", 441.0));
    s.kinds.insert("symbol".into(), vec!["nfpa".into(), "iec".into()]);
    s.pins.entry("symbol".into()).or_default().insert("coil".into(), "iec".into());
    prj
}

fn session() -> Session {
    Session::new(project(), None)
}

fn item(session: &Session, kind: &str, key: &str) -> ItemRow {
    Listing::of(&session.prj).items.into_iter().find(|r| r.kind == kind && r.key == key).unwrap_or_else(|| panic!("{kind} {key} is listed"))
}

/// Runs `step`: one undo step that takes the project back exactly.
fn one_step(s: &mut Session, step: &Step) -> Vec<Said> {
    let (before, rev) = (Project::clone(&s.prj), s.history.rev);
    let said = run(s, &plugins(), step).unwrap();
    let after = Project::clone(&s.prj);
    assert_ne!(after, before, "the step changed the project");
    assert_eq!(s.history.rev, rev + 1, "one undo step");
    s.undo();
    assert_eq!(Project::clone(&s.prj), before);
    s.redo();
    assert_eq!(Project::clone(&s.prj), after);
    said
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|n| n.to_string()).collect()
}

/// The pane, drawn and used with the mouse.
struct Pane {
    ctx: egui::Context,
    s: Session,
    st: StandardsUi,
}

fn find(shape: &egui::Shape, text: &str, out: &mut Vec<egui::Pos2>) {
    match shape {
        egui::Shape::Text(t) if t.galley.text() == text => out.push(t.pos + t.galley.size() / 2.0),
        egui::Shape::Vec(v) => v.iter().for_each(|s| find(s, text, out)),
        _ => {}
    }
}

impl Pane {
    fn new(s: Session) -> Pane {
        Pane { ctx: egui::Context::default(), s, st: StandardsUi::default() }
    }

    fn frame(&mut self, events: Vec<egui::Event>, text: &str) -> Vec<egui::Pos2> {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000., 900.))), events, ..Default::default() };
        let plugins = plugins();
        let mut full = self.ctx.clone().run_ui(input, |ui| standards_pane(&mut self.s, &plugins, &mut self.st, ui));
        let mut at = Vec::new();
        full.shapes.iter().for_each(|c| find(&c.shape, text, &mut at));
        full.textures_delta.clear();
        at
    }

    fn at(&mut self, text: &str) -> egui::Pos2 {
        for _ in 0..2 {
            self.frame(Vec::new(), text);
        }
        *self.frame(Vec::new(), text).first().unwrap_or_else(|| panic!("{text} is in the pane"))
    }

    fn button(&mut self, pos: egui::Pos2, pressed: bool) {
        self.frame(vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }], "");
    }

    fn click(&mut self, text: &str) {
        let pos = self.at(text);
        self.button(pos, true);
        self.button(pos, false);
    }
}

#[test]
fn the_pane_shows_what_list_standards_answers() {
    let mut s = session();
    let shown = Listing::of(&s.prj);
    let answer = run_named(&mut s, &plugins(), "list_standards", json!({})).unwrap();
    assert_eq!(json!(shown.order), answer["order"]);
    assert_eq!(json!(shown.kinds.iter().map(|k| k.kind).collect::<Vec<_>>()), answer["can_hold"]);
    let own: BTreeMap<_, _> = shown.kinds.iter().filter(|k| k.own).map(|k| (k.kind, &k.list)).collect();
    assert_eq!(json!(own), answer["kinds"]);
    let mut pins: BTreeMap<&str, BTreeMap<&str, &str>> = BTreeMap::new();
    for r in &shown.items {
        if let Some(pin) = &r.pin {
            pins.entry(r.kind).or_default().insert(&r.key, pin);
        }
    }
    assert_eq!(json!(pins), answer["pins"]);
    let masters: BTreeMap<_, _> = shown.standards.iter().filter_map(|(n, r)| r.master.as_ref().map(|m| (n, m))).collect();
    assert_eq!(json!(masters), answer["masters"]);
    let followed: Vec<_> = shown.standards.iter().filter(|(_, r)| r.followed).map(|(n, _)| n).collect();
    assert_eq!(json!(followed), answer["followed"]);
    // `items` of the command leaves General out.
    let held: BTreeMap<_, _> = shown.standards.iter().filter(|(n, r)| *n != GENERAL && !r.items.is_empty()).map(|(n, r)| (n, &r.items)).collect();
    assert_eq!(json!(held), answer["items"]);
}

#[test]
fn every_item_shows_the_standard_it_resolves_from() {
    let mut s = session();
    let shown = Listing::of(&s.prj);
    let held: usize = s.prj.resolved_keys().iter().map(|(_, keys)| keys.len()).sum();
    assert_eq!(shown.items.iter().filter(|r| r.kind != "symbol").count(), held);
    let placed: BTreeSet<&str> = s.prj.pages.iter().flat_map(|p| &p.symbols).map(|i| i.library_key()).collect();
    assert!(!placed.is_empty());
    for key in placed {
        assert!(shown.items.iter().any(|r| r.kind == "symbol" && r.key == key), "{key}");
    }
    for r in &shown.items {
        assert!(!standard_text(r).is_empty(), "{r:?}");
        let answer = run_named(&mut s, &plugins(), "resolve_library_item", json!({ "kind": r.kind, "key": r.key })).unwrap();
        if answer["standard"].is_string() {
            assert_eq!(json!(r.standard), answer["standard"], "{r:?}");
        } else {
            assert_eq!(r.standard.as_deref(), Some(GENERAL), "a symbol of the project: {r:?}");
        }
    }
    let house = item(&s, "plot_frame", "house");
    assert_eq!((house.standard.as_deref(), house.found_in), (Some("acme"), names(&["acme", "works", GENERAL])));
    assert_eq!(item(&s, "plot_frame", "only").standard.as_deref(), Some("works"));
}

#[test]
fn a_standard_dragged_in_the_pane_reorders_the_list_as_one_undo_step() {
    let mut p = Pane::new(session());
    let (from, to) = (p.at("1. acme"), p.at("2. works"));
    let (before, rev) = (Project::clone(&p.s.prj), p.s.history.rev);
    p.button(from, true);
    for t in [0.3_f32, 0.7, 1.0] {
        p.frame(vec![egui::Event::PointerMoved(from + (to + egui::vec2(0.0, 5.0) - from) * t)], "");
    }
    assert_eq!(p.s.history.rev, rev, "nothing changes while it is dragged");
    p.button(to + egui::vec2(0.0, 5.0), false);
    assert_eq!(p.s.prj.standards.order, names(&["works", "acme"]));
    assert_eq!(p.s.history.rev, rev + 1);
    assert_eq!(item(&p.s, "plot_frame", "house").standard.as_deref(), Some("works"));
    p.at("1. works");
    p.s.undo();
    assert_eq!(Project::clone(&p.s.prj), before);
    p.at("1. acme");
}

#[test]
fn a_pin_is_set_and_taken_back_in_the_menu_of_the_item() {
    let mut p = Pane::new(session());
    p.st.filter = "house".into();
    let rev = p.s.history.rev;
    p.click("acme");
    p.click("Pin to works");
    assert_eq!(p.s.prj.standards.pin("plot_frame", "house"), Some("works"));
    assert_eq!(p.s.history.rev, rev + 1);
    p.click("works (pinned)");
    p.click("First of the list");
    assert_eq!(p.s.prj.standards.pin("plot_frame", "house"), None);
    assert_eq!(p.s.history.rev, rev + 2);
    p.at("acme");
}

#[test]
fn each_change_is_one_undo_step() {
    let mut s = session();
    one_step(&mut s, &Step::Order { kind: String::new(), order: names(&["works", "acme"]) });
    one_step(&mut s, &Step::Order { kind: "plot_frame".into(), order: names(&["acme"]) });
    assert!(Listing::of(&s.prj).own("plot_frame"));
    one_step(&mut s, &Step::Order { kind: "plot_frame".into(), order: Vec::new() });
    assert_eq!(Listing::of(&s.prj).list("plot_frame"), names(&[GENERAL]), "a kind can have General alone");
    one_step(&mut s, &Step::ProjectList("plot_frame".into()));
    assert_eq!(Listing::of(&s.prj).list("plot_frame"), names(&["works", "acme", GENERAL]));
    let pin = |standard: Option<&str>| Step::Pin { kind: "plot_frame".into(), key: "house".into(), standard: standard.map(str::to_string) };
    one_step(&mut s, &pin(Some("acme")));
    one_step(&mut s, &pin(None));
    one_step(&mut s, &Step::Order { kind: String::new(), order: Vec::new() });
    assert_eq!(title_text(&s.prj), None);
}

#[test]
fn a_change_says_which_pages_it_draws_otherwise() {
    let mut prj = project();
    prj.pages[0].frame = "house".into();
    let page = prj.pages[0].name.clone();
    let mut s = Session::new(prj, None);
    let said = one_step(&mut s, &Step::Pin { kind: "plot_frame".into(), key: "house".into(), standard: Some("works".into()) });
    assert_eq!(said, vec![Said { text: format!("plot_frame house: works instead of acme, on the pages {page}"), released: false }]);
    let answer = json!({ "changed": [{ "kind": "plot_frame", "key": "a", "from": null, "to": "acme", "pages": ["1"], "released": ["1"], "report_blocks": [] }] });
    assert!(super::said(&answer).iter().any(|l| l.released && l.text.ends_with(": 1")));
}

#[test]
fn a_refused_change_is_shown_and_changes_nothing() {
    let mut prj = project();
    prj.pages[0].frame = "only".into();
    let mut p = Pane::new(Session::new(prj, None));
    let (before, rev) = (Project::clone(&p.s.prj), p.s.history.rev);
    let step = Step::Order { kind: String::new(), order: names(&["acme"]) };
    let error = run(&mut p.s, &plugins(), &step).unwrap_err();
    assert!(error.contains("only"), "{error}");
    assert_eq!((Project::clone(&p.s.prj), p.s.history.rev), (before, rev));
    p.st.said = Some((p.s.prj.generation(), Err(error.clone())));
    p.at(&error);
}

#[test]
fn a_pin_no_standard_can_serve_is_listed_with_its_standard() {
    let mut prj = project();
    let pins = prj.standards.pins.entry("plot_frame".into()).or_default();
    pins.insert("gone".into(), "acme".into());
    pins.insert("only".into(), "acme".into());
    let s = Session::new(prj, None);
    let (gone, only) = (item(&s, "plot_frame", "gone"), item(&s, "plot_frame", "only"));
    assert_eq!((gone.standard.as_deref(), gone.pin.as_deref()), (None, Some("acme")));
    assert_eq!(standard_text(&gone), "none (pinned to acme)");
    assert_eq!(standard_text(&only), "works (pinned to acme, which does not have it)");
}

#[test]
fn a_numbering_scheme_is_listed_like_every_held_kind() {
    let scheme = |name: &str| ItemScheme { kind: "symbol".into(), segments: vec![Segment { key: "group".into(), name: name.into(), step: 1 }] };
    let mut prj = project();
    prj.numbering_schemes.push(scheme("House"));
    prj.standards.libraries.entry("acme".into()).or_default().numbering_scheme.push(scheme("Acme"));
    let mut p = Pane::new(Session::new(prj, None));
    let listing = Listing::of(&p.s.prj);
    assert!(listing.kinds.iter().any(|k| k.kind == "numbering_scheme"), "the kind can have a list of its own");
    assert_eq!(listing.standards["acme"].items["numbering_scheme"], 1);
    let row = item(&p.s, "numbering_scheme", "symbol");
    assert_eq!((row.standard.as_deref(), row.found_in), (Some("acme"), names(&["acme", GENERAL])));
    p.st.filter = "numbering".into();
    p.at("numbering_scheme");
    one_step(&mut p.s, &Step::Pin { kind: "numbering_scheme".into(), key: "symbol".into(), standard: Some(GENERAL.into()) });
    assert_eq!(item(&p.s, "numbering_scheme", "symbol").standard.as_deref(), Some(GENERAL));
}

#[test]
fn the_field_for_a_new_standard_takes_one_name() {
    let mut p = Pane::new(session());
    p.st.name = "din,nfpa".into();
    p.click("dinnfpa");
    let enter = |pressed| egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
    p.frame(vec![enter(true)], "");
    p.frame(vec![enter(false)], "");
    assert_eq!(p.s.prj.standards.order, names(&["acme", "works", "dinnfpa"]));
}

#[test]
fn a_standard_moves_beside_another_and_never_behind_general() {
    let list = names(&["a", "b", "c", GENERAL]);
    assert_eq!(moved(&list, "a", "b", true), Some(names(&["b", "a", "c"])));
    assert_eq!(moved(&list, "c", "a", false), Some(names(&["c", "a", "b"])));
    assert_eq!(moved(&list, "a", GENERAL, true), Some(names(&["b", "c", "a"])));
    assert_eq!(moved(&list, "a", "b", false), None, "it is there already");
    assert_eq!(moved(&list, GENERAL, "a", false), None);
    assert_eq!(moved(&list, "x", "a", false), None);
}

#[test]
fn the_title_bar_names_the_list_unless_general_stands_alone() {
    assert_eq!(title_text(&project()).as_deref(), Some("acme › works › general"));
    assert_eq!(title_text(&demo_project()), None);
}

#[test]
fn a_master_folder_of_a_standard_is_set_followed_and_taken_away_in_one_step_each() {
    let mut s = session();
    let master = |s: &Session| Listing::of(&s.prj).standards["acme"].clone();
    one_step(&mut s, &Step::Master { standard: "acme".into(), folder: "S:/acme".into() });
    assert_eq!((master(&s).master.as_deref(), master(&s).followed), (Some("S:/acme"), false));
    one_step(&mut s, &Step::Follow { standard: "acme".into(), apply: true });
    assert!(master(&s).followed && !s.prj.standards.follows(GENERAL));
    one_step(&mut s, &Step::Follow { standard: "acme".into(), apply: false });
    one_step(&mut s, &Step::Master { standard: "acme".into(), folder: String::new() });
    assert_eq!(master(&s).master, None);
    assert_eq!(s.prj.standards.master(GENERAL), Some("S:/library"), "General's stays");
}
