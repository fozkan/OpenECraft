use super::*;
use openecraft_core::engine::Origin;
use openecraft_core::model::potentials::PotentialDef;
use openecraft_core::parts::{FnKind, FunctionTemplate, Part, PartRef};
use openecraft_core::{sample, unplaced};

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

/// The groups the pane drew before it drew the view: title, then the entries of each device.
fn navigator_groups(prj: &Project, db: &PartsDb) -> Vec<(&'static str, Devices<Unplaced>)> {
    let lists = [(tr("PLC channels"), unplaced::plc_channels(prj)), (tr("Functions of the parts"), device_functions(prj, db)), (tr("Defined potentials"), unplaced::potentials(prj))];
    let grouped = |list: Vec<Unplaced>| {
        let mut tags: Vec<&String> = list.iter().map(|u| &u.tag).collect();
        tags.dedup();
        tags.into_iter().map(|tag| (tag.clone(), list.iter().filter(|u| &u.tag == tag).cloned().collect())).collect()
    };
    lists.into_iter().map(|(title, list)| (title, grouped(list))).collect()
}

/// The functions as they were found device by device, each with walks through all pages of its own.
fn device_functions(prj: &Project, db: &PartsDb) -> Vec<Unplaced> {
    let own = |k: FnKind| matches!(k, FnKind::Terminal | FnKind::PlugPin | FnKind::PlcInput | FnKind::PlcOutput | FnKind::PlcAnalogInput | FnKind::PlcAnalogOutput);
    let mut out = Vec::new();
    for tag in prj.devices.keys() {
        for f in openecraft_core::parts::reserve_functions(prj, Some(db), tag).into_iter().filter(|f| !own(f.kind)) {
            let pins = f.pin_list();
            let Some(symbol) = unplaced::symbol_with_pins(f.kind, pins.len()) else { continue };
            let title = [f.kind.title(), &pins.join("-"), f.description.trim()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
            out.push(Unplaced { tag: tag.clone(), symbol, label: String::new(), pins, title });
        }
    }
    out
}

fn pane_groups(pane: &UnplacedPane) -> Vec<(&'static str, Devices<Unplaced>)> {
    UnplacedPane::groups(&pane.kept).into_iter().map(|(title, devices)| (title, devices.into_iter().map(|(tag, items)| (tag, items.into_iter().cloned().collect())).collect())).collect()
}

/// Shows the pane and brings it up to date.
fn update(pane: &mut UnplacedPane, s: &mut Session, db: &PartsDb) {
    pane.shown = true;
    pane.update(s, &plugins(), &PaneViews::default(), db);
}

#[test]
fn the_pane_draws_the_groups_and_entries_of_before_on_every_sample_with_and_without_parts() {
    let samples: Vec<Project> = std::iter::once(sample::demo_project()).chain(sample::EXAMPLES.iter().map(|e| (e.build)())).collect();
    let mut found = [0; 3];
    for db in [PartsDb::default(), PartsDb::new(Vec::new())] {
        for (i, prj) in samples.iter().enumerate() {
            let mut s = Session::new(prj.clone(), None);
            let mut pane = UnplacedPane::default();
            update(&mut pane, &mut s, &db);
            assert_eq!(pane.error, None);
            let before = navigator_groups(&s.prj, &db);
            assert_eq!(pane_groups(&pane), before, "sample {i}, {} parts", db.len());
            for (n, group) in found.iter_mut().zip(&before) {
                *n += group.1.iter().map(|d| d.1.len()).sum::<usize>();
            }
        }
    }
    assert!(found[0] > 5 && found[1] > 5, "the samples have entries: {found:?}");
}

#[test]
fn the_rows_are_reused_and_follow_edits_undo_the_catalog_and_the_language() {
    let mut s = Session::new(sample::demo_project(), None);
    let mut db = PartsDb::new(vec![]);
    let mut pane = UnplacedPane::default();
    pane.update(&mut s, &plugins(), &PaneViews::default(), &db);
    assert_eq!(s.views_evaluated(), 0, "not shown: nothing");
    update(&mut pane, &mut s, &db);
    let original: Vec<Unplaced> = pane.entries().cloned().collect();
    let all = s.views_evaluated();
    assert_eq!(all, original.len());
    update(&mut pane, &mut s, &db);
    assert!(pane.is_current(&s, &db));
    assert_eq!(s.views_evaluated(), all, "an idle frame evaluates no row");

    let has = |pane: &UnplacedPane, tag: &str, label: &str| pane.entries().any(|u| u.tag == tag && u.label == label);
    s.edit(Origin::default(), "potential", |p| p.potentials.push(PotentialDef { name: "+48V".into(), ..Default::default() }));
    s.commit(true);
    assert!(!pane.is_current(&s, &db));
    update(&mut pane, &mut s, &db);
    assert!(has(&pane, "", "+48V"));
    s.undo();
    update(&mut pane, &mut s, &db);
    assert_eq!(pane.entries().cloned().collect::<Vec<_>>(), original);
    s.redo();
    update(&mut pane, &mut s, &db);
    assert!(has(&pane, "", "+48V"));

    // A part only the parts database knows.
    s.edit(Origin::default(), "device", |p| {
        p.devices.entry("-K99".into()).or_default().parts.push(PartRef { number: "catalog-relay".into(), ..Default::default() });
    });
    update(&mut pane, &mut s, &db);
    assert!(!has(&pane, "-K99", ""));
    db.push(Part { number: "catalog-relay".into(), functions: vec![FunctionTemplate::new(FnKind::No, "13 14")], ..Default::default() });
    assert!(!pane.is_current(&s, &db));
    update(&mut pane, &mut s, &db);
    let relay = |pane: &UnplacedPane| pane.entries().find(|u| u.tag == "-K99").cloned().unwrap();
    assert_eq!(relay(&pane).pins, ["13", "14"]);
    let before = s.views_evaluated();
    openecraft_i18n::with_lang(openecraft_i18n::Lang::De, || {
        assert!(!pane.is_current(&s, &db));
        update(&mut pane, &mut s, &db);
    });
    assert!(s.views_evaluated() > before, "made again in the other language");
    assert!(!pane.is_current(&s, &db), "back in the language before");
}

#[test]
fn a_view_that_cannot_be_had_is_asked_for_again_only_after_a_change() {
    let mut s = Session::new(sample::demo_project(), None);
    let mut off = plugins();
    off.set_enabled("project_views", false);
    let db = PartsDb::default();
    let mut pane = UnplacedPane { shown: true, ..Default::default() };
    pane.update(&mut s, &off, &PaneViews::default(), &db);
    assert!(pane.entries().next().is_none() && pane.error.is_some());
    assert!(pane.is_current(&s, &db), "the error holds: no repaint and no new request every frame");
}

#[test]
fn a_frame_draws_the_pane() {
    let ctx = egui::Context::default();
    let mut s = Session::new(sample::demo_project(), None);
    let (mut pane, db) = (UnplacedPane::default(), PartsDb::default());
    for _ in 0..4 {
        pane.update(&mut s, &plugins(), &PaneViews::default(), &db);
        ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() }, |ui| {
            pane.ui(ui, &s, &db, &[]);
        })
        .textures_delta
        .clear();
    }
    assert_eq!(s.views_evaluated(), pane.entries().count(), "four frames, one build");
}

#[test]
fn the_rows_come_back_when_the_plugin_of_the_view_is_switched_on_again() {
    let mut s = Session::new(sample::demo_project(), None);
    s.wait_opened(&plugins());
    let (mut pane, db) = (UnplacedPane { shown: true, ..Default::default() }, PartsDb::default());
    let mut off = plugins();
    off.set_enabled("project_views", false);
    pane.update(&mut s, &off, &PaneViews::default(), &db);
    assert!(pane.error.is_some());
    s.plugins_changed();
    s.refresh(&plugins(), false);
    update(&mut pane, &mut s, &db);
    assert!(pane.error.is_none() && pane.entries().next().is_some());
}

#[test]
fn an_edit_does_not_copy_the_parts_database_again() {
    let mut s = Session::new(sample::demo_project(), None);
    let (mut pane, mut db) = (UnplacedPane::default(), PartsDb::default());
    let first = |s: &Session| s.view_parts(VIEW).and_then(|db| db.iter().next()).map(std::ptr::from_ref);
    update(&mut pane, &mut s, &db);
    let kept = first(&s);
    assert!(kept.is_some());
    s.edit(Origin::default(), "potential", |p| p.potentials.push(PotentialDef { name: "+48V".into(), ..Default::default() }));
    update(&mut pane, &mut s, &db);
    assert!(pane.entries().any(|u| u.label == "+48V"));
    assert_eq!(first(&s), kept);
    db.push(Part { number: "T.NEW".into(), ..Default::default() });
    update(&mut pane, &mut s, &db);
    assert!(s.view_parts(VIEW) == Some(&db));
}

#[test]
fn a_view_chosen_shows_in_the_pane_and_the_insert_center_keeps_all_rows() {
    let mut prj = sample::demo_project();
    prj.potentials.push(PotentialDef { name: "+48V".into(), ..Default::default() });
    prj.forms.view_defs = vec![ViewDef { name: "of_devices".into(), root: ReportRoot::Unplaced, filter: "unplaced.device".into(), ..Default::default() }];
    let (mut s, db) = (Session::new(prj, None), PartsDb::default());
    let mut pane = UnplacedPane::default();
    update(&mut pane, &mut s, &db);
    let all: Vec<Unplaced> = pane.entries().cloned().collect();
    let mut views = PaneViews::default();
    views.choose(&ReportRoot::Unplaced, "of_devices");
    pane.shown = true;
    pane.update(&mut s, &plugins(), &views, &db);
    assert_eq!((&pane.error, &pane.failed), (&None, &None));
    assert!(pane.is_current(&s, &db));
    assert_eq!(pane.entries().cloned().collect::<Vec<_>>(), all);
    let shown: Vec<&String> = pane.chosen.iter().flatten().flat_map(|g| &g.1).map(|u| &u.1.tag).collect();
    assert!(!shown.is_empty() && shown.len() < all.len() && shown.iter().all(|t| !t.is_empty()), "{shown:?} of {}", all.len());
}

#[test]
fn potentials_are_listed_without_a_level_that_has_no_name() {
    let mut prj = Project::default();
    prj.potentials.push(openecraft_core::model::potentials::PotentialDef { name: "L7".into(), ..Default::default() });
    let mut s = Session::new(prj, None);
    let (mut pane, db) = (UnplacedPane::default(), PartsDb::default());
    let ctx = egui::Context::default();
    let mut texts = Vec::new();
    for _ in 0..4 {
        pane.update(&mut s, &plugins(), &PaneViews::default(), &db);
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 600.0))), ..Default::default() };
        let out = ctx.run_ui(input, |ui| _ = pane.ui(ui, &s, &db, &[]));
        texts = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect();
        out.drop_without_applying_deltas();
    }
    assert!(texts.iter().any(|t| t == "L7"), "{texts:?}");
    assert!(!texts.iter().any(|t| t.trim() == "(1)"), "{texts:?}");
}
