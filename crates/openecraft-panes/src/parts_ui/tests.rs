use super::*;
use openecraft_core::sample::demo_project;

fn read(kind: ModelKind, bytes: &str) -> pe::Model {
    pe::read_model(kind, "C:/models/part.x", bytes.as_bytes()).unwrap()
}

#[test]
fn imported_models_go_to_the_requested_part() {
    let mut prj = demo_project();
    let mut db = PartsDb::default();
    let mut ui = PartsUi::default();
    let svg = r#"<svg width="45mm" height="74mm" viewBox="0 0 45 74"><rect x="0" y="0" width="45" height="74"/></svg>"#;
    // Without a requested target nothing happens.
    assert!(ui.assign_model("front.svg", read(ModelKind::Front2d, svg), &mut db, &mut prj).is_err());

    ui.model_target = Some((Source::Database, "GEN.CT-9A-24DC".into()));
    ui.assign_model("front.svg", read(ModelKind::Front2d, svg), &mut db, &mut prj).unwrap();
    assert_eq!(db.get("GEN.CT-9A-24DC").unwrap().model_2d.as_ref().unwrap().prims.len(), 1);
    assert!(ui.model_target.is_none());

    // Project parts are found as well.
    let obj = "v 0 0 0\nv 30 0 0\nv 30 20 0\nv 0 20 10\nf 1 2 3\nf 1 3 4\n";
    prj.parts.push(Part { number: "NEW.PART".into(), ..Default::default() });
    ui.model_target = Some((Source::Project, "NEW.PART".into()));
    let msg = ui.assign_model("C:/models/part.obj", pe::read_model(ModelKind::Mesh3d, "C:/models/part.obj", obj.as_bytes()).unwrap(), &mut db, &mut prj).unwrap();
    assert!(msg.contains("part.obj"), "{msg}");
    let part = prj.parts.iter().find(|p| p.number == "NEW.PART").unwrap();
    assert_eq!(part.model_3d.as_ref().unwrap().triangles.len(), 2);

    // Files that are no model are rejected when they are read.
    assert!(pe::read_model(ModelKind::Mesh3d, "x.step", b"no step file").is_err());
}

#[test]
fn dropped_parts_come_from_the_project_the_database_the_catalog_or_the_server() {
    let mut prj = Project::default();
    // The default database holds the example catalog; this one is empty.
    let mut db = PartsDb::new(Vec::new());
    assert_eq!(drop_source(&prj, &db, "GEN.LMP-GN-24"), DropSource::Catalog);
    assert_eq!(drop_source(&prj, &db, "SRV.ONLY-1"), DropSource::Server);
    db.push(Part { number: "SRV.ONLY-1".into(), ..Default::default() });
    assert_eq!(drop_source(&prj, &db, "SRV.ONLY-1"), DropSource::Local, "imported into the database");
    prj.parts.push(Part { number: "PRJ.OWN".into(), ..Default::default() });
    assert_eq!(drop_source(&prj, &db, "PRJ.OWN"), DropSource::Local);
}

#[test]
fn part_selection_keeps_its_size() {
    let (prj, db) = (demo_project(), PartsDb::new(parts::default_catalog()));
    let mut parts_ui = PartsUi::default();
    parts_ui.select_for("-K1");
    let ctx = egui::Context::default();
    let mut heights = Vec::new();
    for _ in 0..40 {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1600., 1200.))), ..Default::default() };
        ctx.run_ui(input, |ui| {
            parts_ui.selector(&ui.ctx().clone(), &db, &prj);
        })
        .textures_delta
        .clear();
        heights.push(ctx.memory(|m| m.area_rect(egui::Id::unique(SELECTOR))).expect("window shown").height());
    }
    // It grew by its rows above and below the list every frame, up to the screen.
    assert!(heights[39] < 700. && heights[39] == heights[20], "{heights:?}");
}

#[test]
fn the_part_selection_keeps_the_part_it_replaces_until_it_closes() {
    let (prj, db) = (demo_project(), PartsDb::new(parts::default_catalog()));
    let old = prj.devices["-K1"].parts[0].number.clone();
    let mut parts_ui = PartsUi::default();
    parts_ui.replace_for("-K1", &old);
    let ctx = egui::Context::default();
    for _ in 0..3 {
        let chosen = ctx.run_ui(egui::RawInput::default(), |ui| assert!(parts_ui.selector(&ui.ctx().clone(), &db, &prj).is_none()));
        chosen.drop_without_applying_deltas();
    }
    assert_eq!(parts_ui.replacing(), Some(old.as_str()));
    // Opened to add a part, it replaces none.
    parts_ui.select_for("-K1");
    assert!(parts_ui.selector_open() && parts_ui.replacing().is_none());
}

/// For a rail the rails are offered, for a cable the cables, and nothing that asks about a device.
#[test]
fn the_part_selection_for_a_place_offers_parts_of_its_kind() {
    let (prj, db) = (demo_project(), PartsDb::new(parts::default_catalog()));
    let place = |at, counted| Place { at, owner: "+CAB1".into(), name: "Mounting rail".into(), device: String::new(), quantity: 1.0, counted };
    for (place, old, text, other) in [
        (place(At::Item(1, 2), Counted::Length), "GEN.RAIL-TS35-1M", "GEN.RAIL-TS15-1M", "GEN.DUCT-40X40"),
        (place(At::Cable(3), Counted::Cable), "GEN.CBL-4G1.5", "GEN.CBL-5G2.5", "GEN.RAIL-TS15-1M"),
    ] {
        for (text, offered) in [(text, true), (other, false)] {
            let mut parts_ui = PartsUi::default();
            parts_ui.replace_at(place.clone(), old);
            // In small letters, so that the field is told from the part.
            parts_ui.sel_filter.text = text.to_lowercase();
            let ctx = egui::Context::default();
            let mut draw = |ui: &mut egui::Ui| assert!(parts_ui.selector(&ui.ctx().clone(), &db, &prj).is_none());
            // The groups of the tree open over some frames.
            let shown = (0..6).map(|_| crate::test_steps::shown_now(&ctx, &mut draw)).last().unwrap();
            assert_eq!(shown.iter().any(|t| t == text), offered, "{text}: {shown:?}");
            assert!(!shown.iter().any(|t| t == "Device selection"));
        }
    }
}

#[test]
fn project_parts_wait_for_a_project() {
    let ctx = egui::Context::default();
    let mut prj = demo_project();
    let mut db = PartsDb::default();
    let mut ui = PartsUi { source: Source::Project, no_project: true, ..Default::default() };
    ctx.run_ui(egui::RawInput::default(), |root| {
        ui.manager(root, &mut db, &mut prj, None);
    })
    .drop_without_applying_deltas();
    assert!(ui.source == Source::Database, "the project parts tab is greyed out");
}

#[test]
fn the_project_tree_filters_through_the_search_index_of_the_parts() {
    use openecraft_core::store::parts_index::{self, Entry, PartsIndex};
    let list: Vec<Part> = ["ACME.K1", "ACME.K2", "ACME.New"].iter().map(|n| Part { number: n.to_string(), description: format!("{n} contactor"), ..Default::default() }).collect();
    let mut index = PartsIndex::default();
    for p in &list[..2] {
        index.files.insert(p.number.clone(), vec![Entry { number: p.number.clone(), text: parts_index::text(p), ..Default::default() }]);
    }
    // An entry whose part differs in memory counts as unknown.
    let mut edited = list.clone();
    edited[1].description = "K1 too".into();
    let narrowing = index.narrowing(&list);
    let numbers = |parts: Vec<&Part>| parts.into_iter().map(|p| p.number.clone()).collect::<Vec<_>>();
    // The part the index does not know stays; the other is left out by its text.
    assert_eq!(numbers(tree_parts(Source::Project, Some(&narrowing), "k1", &list)), ["ACME.K1", "ACME.New"]);
    assert_eq!(numbers(tree_parts(Source::Database, Some(&narrowing), "k1", &list)).len(), 3);
    assert_eq!(numbers(tree_parts(Source::Project, None, "k1", &list)).len(), 3);
    assert_eq!(numbers(tree_parts(Source::Project, Some(&index.narrowing(&edited)), "k1", &edited)), ["ACME.K1", "ACME.K2", "ACME.New"]);
    // Only a text filter of the project's parts asks for the index.
    let mut ui = PartsUi { source: Source::Project, ..Default::default() };
    assert!(!ui.filters_project_text());
    ui.filter.text = "k1".into();
    assert!(ui.filters_project_text());
    ui.source = Source::Database;
    assert!(!ui.filters_project_text());
}

#[test]
fn part_selection_stays_on_a_small_screen() {
    // A part with very long values on a small screen: the window stays inside it, so
    // that its title bar and close button can be reached (#774).
    let long = "Contactor, 3 main contacts, 1 auxiliary contact, coil 24 V DC, screw terminals, AC-3".repeat(4);
    let part = Part { number: "SIE.3RT2015".into(), description: long.clone(), mounting: long.clone(), accessories: vec![long], ..Default::default() };
    let (prj, db) = (demo_project(), PartsDb::new(vec![part]));
    let mut parts_ui = PartsUi::default();
    parts_ui.select_for("-K1");
    parts_ui.sel_matching = false;
    parts_ui.sel_part = Some("SIE.3RT2015".into());
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(700., 450.));
    let ctx = egui::Context::default();
    let mut rect = egui::Rect::NOTHING;
    for _ in 0..10 {
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        ctx.run_ui(input, |ui| {
            parts_ui.selector(&ui.ctx().clone(), &db, &prj);
        })
        .textures_delta
        .clear();
        rect = ctx.memory(|m| m.area_rect(egui::Id::unique(SELECTOR))).expect("window shown");
    }
    assert!(screen.expand(0.5).contains_rect(rect) && rect.width() <= screen.width() * 0.95 + 1.0, "{rect:?} on {screen:?}");
}

#[test]
fn checked_parts_are_deleted_only_from_the_list_they_were_checked_in() {
    let mut prj = demo_project();
    let mut db = PartsDb::default();
    let part = Part { number: "TEST.CHECKED".into(), ..Default::default() };
    db.push(part.clone());
    prj.parts.push(part);
    let mut ui = PartsUi::default();
    // Checked in the database's list, then the project's parts are shown: nothing of them is deleted (#1024).
    ui.checked_parts.insert("TEST.CHECKED".into());
    ui.confirm = Some(Confirm::DeleteChecked);
    ui.source = Source::Project;
    let (in_db, in_prj) = (db.len(), prj.parts.len());
    assert_eq!(ui.delete_checked(&mut db, &mut prj), 0);
    assert_eq!((db.len(), prj.parts.len()), (in_db, in_prj));
    assert!(ui.checked_parts.is_empty() && ui.confirm.is_none());
    // Checked in the project's list, the part goes from there only.
    ui.checked_parts.insert("TEST.CHECKED".into());
    ui.selected = Some("TEST.CHECKED".into());
    assert_eq!(ui.delete_checked(&mut db, &mut prj), 1);
    assert!(prj.parts.iter().all(|p| p.number != "TEST.CHECKED") && db.get("TEST.CHECKED").is_some());
    assert!(ui.selected.is_none() && ui.checked_parts.is_empty());
}

/// The middle of the text `text` drawn in `shapes`.
fn text_at(shapes: &[egui::epaint::ClippedShape], text: &str) -> Option<egui::Pos2> {
    fn find(shape: &egui::Shape, text: &str) -> Option<egui::Pos2> {
        match shape {
            egui::Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.rect.center().to_vec2()),
            egui::Shape::Vec(v) => v.iter().find_map(|s| find(s, text)),
            _ => None,
        }
    }
    shapes.iter().find_map(|c| find(&c.shape, text))
}

#[test]
fn the_confirmation_of_a_bulk_delete_is_drawn_in_the_pane() {
    // The pane draws on a copy of the project; a click outside its rect is no edit (`view_may_edit`), so a
    // confirmation centred on the screen would leave the deletion of project parts on the copy (#1024).
    let (mut prj, mut db) = (demo_project(), PartsDb::default());
    let mut parts_ui = PartsUi::default();
    parts_ui.checked_parts.extend(db.iter().take(2).map(|p| p.number.clone()));
    parts_ui.confirm = Some(Confirm::DeleteChecked);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1400., 900.));
    let pane = egui::Rect::from_min_max(egui::pos2(950., 0.), egui::pos2(1400., 900.));
    let ctx = egui::Context::default();
    let mut at = None;
    for _ in 0..3 {
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            ui.scope_builder(egui::UiBuilder::new().max_rect(pane), |ui| {
                parts_ui.manager(ui, &mut db, &mut prj, None);
            });
        });
        at = text_at(&out.shapes, "Delete the 2 checked parts?");
        out.textures_delta.clear();
    }
    let at = at.expect("confirmation shown");
    assert!(pane.contains(at), "{at:?} outside {pane:?}");
}

#[test]
fn the_tree_marks_the_parts_of_the_project_with_findings() {
    use openecraft_core::issue::Severity;
    let part = |number: &str| Part { number: number.into(), group: "Relays, contactors".into(), ..Default::default() };
    let (mut prj, mut db) = (Project { parts: vec![part("ACME.1"), part("ACME.2")], ..Default::default() }, PartsDb::new(vec![part("ACME.1")]));
    let color = format!("{:?}", crate::style::warning());
    let mut marked = |source, marks: &[&str]| {
        let mut ui = PartsUi { source, marks: marks.iter().map(|n| (n.to_string(), (Severity::Warning, vec!["Faulty".to_string()]))).collect(), ..Default::default() };
        // A filter opens the groups.
        ui.filter.text = "ACME".into();
        let ctx = egui::Context::default();
        let mut shapes = 0;
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1400., 900.))), ..Default::default() };
            let mut out = ctx.run_ui(input, |root| _ = ui.manager(root, &mut db, &mut prj, None));
            assert!(text_at(&out.shapes, "ACME.1").is_some() || shapes == 0);
            shapes = out.shapes.iter().filter(|s| format!("{:?}", s.shape).contains(&color)).count();
            out.textures_delta.clear();
        }
        shapes
    };
    let (none, one, two) = (marked(Source::Project, &[]), marked(Source::Project, &["ACME.1"]), marked(Source::Project, &["ACME.1", "ACME.2"]));
    assert!(none < one && one < two, "{none} {one} {two}");
    assert_eq!(marked(Source::Database, &["ACME.1"]), marked(Source::Database, &[]), "the findings are about the parts of the project");
}

#[test]
fn a_collected_datasheet_opens_for_a_part_of_the_project_and_not_for_one_of_the_database() {
    let (mut prj, mut db) = (demo_project(), PartsDb::default());
    let part = Part { number: "TEST.SHEET".into(), datasheet: "document:manual.pdf".into(), ..Default::default() };
    prj.parts.push(part.clone());
    let ctx = egui::Context::default();
    openecraft_ui::links::offer(&ctx, 0);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1400., 900.));
    let input = || egui::RawInput { screen_rect: Some(screen), ..Default::default() };
    let drawn = |out: egui::FullOutput, text: &str| {
        let at = text_at(&out.shapes, text);
        out.drop_without_applying_deltas();
        at.is_some()
    };
    let in_manager = |source: Source, db: &mut PartsDb, prj: &mut Project| {
        let mut parts_ui = PartsUi { source, selected: Some(part.number.clone()), ..Default::default() };
        parts_ui.editor.tab = PartTab::Links;
        (0..3).map(|_| drawn(ctx.run_ui(input(), |ui| _ = parts_ui.manager(ui, db, prj, None)), "Open datasheet")).last().unwrap()
    };
    let in_selection = |db: &PartsDb, prj: &Project| {
        let mut parts_ui = PartsUi::default();
        parts_ui.select_for("-K1");
        parts_ui.sel_part = Some(part.number.clone());
        (0..3).map(|_| drawn(ctx.run_ui(input(), |ui| _ = parts_ui.selector(&ui.ctx().clone(), db, prj)), "Links")).last().unwrap()
    };
    assert!(in_manager(Source::Project, &mut db, &mut prj) && in_selection(&db, &prj));
    // Transferred to the database it names a file of the project it came from, not of the one in front.
    assert!(parts::transfer_project_to_db(&prj, &mut db, "2026-12-29") > 0 && db.get(&part.number).is_some());
    assert!(!in_manager(Source::Database, &mut db, &mut prj) && !in_selection(&db, &prj));
    assert!(in_manager(Source::Project, &mut db, &mut prj));
}

/// Without the network: the details of the part selected are asked for already, and the search for the successor goes to
/// an address without encryption, which is refused before anything is sent (`openecraft_client::encryption`).
#[test]
fn the_menu_of_a_part_of_the_data_portal_selects_it_and_goes_to_its_successor() {
    use crate::test_steps::{choose, row_menu};
    use openecraft_parts::portal::SearchResult;
    let part = |number: &str, successor: &str| Part { number: number.into(), description: "Relay".into(), successor: successor.into(), ..Default::default() };
    let mut b = portal::Browser::default();
    b.result = Some(SearchResult { total: 2, parts: vec![part("A.1", "B.1"), part("A.2", "B.2")], ..Default::default() });
    b.detail = Some(("A.2".into(), None));
    let (mut client, ctx) = (ServerClient::default(), egui::Context::default());
    client.url = "http://parts.invalid".into();
    assert!(openecraft_client::encryption::refused(&client.url).is_some());
    let mut pane = |ui: &mut egui::Ui| {
        _ = portal::browser(ui, &mut b, &mut client, &[]);
        client.busy()
    };
    let menu = row_menu(&ctx, "A.2  Relay", 0, &mut pane);
    // Once beside the details and once in the menu.
    for entry in [tr("Add to the parts database").to_string(), tr_fmt!("Successor {}", "B.2")] {
        assert_eq!(menu.iter().filter(|t| **t == entry).count(), 2, "{menu:?}");
    }
    let busy = choose(&ctx, &tr_fmt!("Successor {}", "B.2"), &mut pane);
    assert_eq!(busy.last(), Some(&true));
    assert_eq!((b.text.as_str(), b.selected.as_deref()), ("B.2", Some("B.2")));
    assert_eq!(client.status, tr("Searching…"));
}

/// Roadmap F08.5: opened for an area the selection offers no part to replace, and closes once the area is gone.
#[test]
fn the_part_selection_of_an_area_closes_with_the_area() {
    let (mut prj, db) = (demo_project(), PartsDb::new(parts::default_catalog()));
    let id = strips::terminals(&prj, "-X1")[1].id;
    strips::areas::set_main(&mut prj, "-X1", &[id], true).unwrap();
    let wish = area_wish(&prj, "-X1", id).unwrap();
    assert!(wish.title.contains('2') && wish.title.contains("PE"), "{}", wish.title);
    let mut parts_ui = PartsUi::default();
    parts_ui.select_for_area("-X1", id);
    let ctx = egui::Context::default();
    let mut draw = |prj: &Project| ctx.run_ui(egui::RawInput::default(), |ui| assert!(parts_ui.selector(&ui.ctx().clone(), &db, prj).is_none())).drop_without_applying_deltas();
    draw(&prj);
    draw(&prj);
    prj.strips.entry("-X1".into()).or_default().no_main_terminals = true;
    draw(&prj);
    assert!(!parts_ui.selector_open());
}

#[test]
fn a_png_becomes_the_picture_of_the_part_and_is_saved_with_it() {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(400, 200, image::Rgb([200, 30, 30])).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let mut prj = demo_project();
    let number = prj.parts[0].number.clone();
    let (mut db, mut ui) = (PartsDb::default(), PartsUi::default());
    ui.ask_model(Source::Project, number.clone());
    ui.assign_model("front.png", pe::read_model(ModelKind::Picture, "front.png", png.get_ref()).unwrap(), &mut db, &mut prj).unwrap();
    let picture = |prj: &Project| prj.parts.iter().find(|p| p.number == number).unwrap().picture.clone();
    let small = image::load_from_memory(&openecraft_parts::base64::decode(&picture(&prj)).unwrap()).unwrap();
    assert_eq!((small.width(), small.height()), (192, 96), "scaled down as by an EDZ import");
    assert_eq!(picture(&Project::from_json(&prj.to_json()).unwrap()), picture(&prj));

    // The parts database keeps it too, another file changes nothing.
    db.push(prj.parts.iter().find(|p| p.number == number).unwrap().clone());
    let saved = serde_json::to_string(&db.to_vec()).unwrap();
    let back: Vec<Part> = serde_json::from_str(&saved).unwrap();
    assert!(back.iter().any(|p| p.picture == picture(&prj)));
    assert!(pe::read_model(ModelKind::Picture, "front.png", b"no picture").is_err());
}

#[test]
fn a_part_of_the_project_is_found_by_a_manufacturer_of_the_database() {
    use crate::test_steps::shown_now;
    use openecraft_core::store::parts_index::{self, Entry, PartsIndex};
    let part = |number: &str, maker: &str| Part { number: number.into(), manufacturer: maker.into(), group: "Relays, contactors".into(), ..Default::default() };
    let list = vec![part("X.1", "ACME"), part("X.2", "ABB")];
    let mut index = PartsIndex::default();
    for p in &list {
        index.files.insert(p.number.clone(), vec![Entry { number: p.number.clone(), text: parts_index::text(p), ..Default::default() }]);
    }
    let index = index.narrowing(&list);
    let (mut prj, mut db) = (Project { parts: list, ..Default::default() }, PartsDb::new(Vec::new()));
    let mut found = |db: &mut PartsDb| {
        let mut ui = PartsUi { source: Source::Project, ..Default::default() };
        ui.filter.text = "holt".into();
        let (ctx, mut last) = (egui::Context::default(), Vec::new());
        for _ in 0..3 {
            last = shown_now(&ctx, &mut |root| _ = ui.manager(root, db, &mut prj, Some(&index)));
        }
        last.iter().any(|t| t.contains("X.1"))
    };
    assert!(!found(&mut db));
    db.manufacturers.set(None, "ACME", "Holt").unwrap();
    assert!(found(&mut db));
}

#[test]
fn the_list_of_manufacturers_is_shown_and_restored() {
    use crate::test_steps::{click, shown_now};
    let (mut prj, mut db) = (Project::default(), PartsDb::new(Vec::new()));
    db.manufacturers.set(None, "0ACME", "Holt").unwrap();
    let mut ui = PartsUi::default();
    let ctx = egui::Context::default();
    assert!(!shown_now(&ctx, &mut |root| _ = ui.manager(root, &mut db, &mut prj, None)).iter().any(|t| t == "Holt"));
    ui.show_makers = true;
    assert!(shown_now(&ctx, &mut |root| _ = ui.manager(root, &mut db, &mut prj, None)).iter().any(|t| t == "Holt"));
    click(&ctx, tr("Restore the built-in entries"), |root| _ = ui.manager(root, &mut db, &mut prj, None));
    assert!(!db.manufacturers.is_built_in(), "asked first");
    click(&ctx, tr("Restore"), |root| _ = ui.manager(root, &mut db, &mut prj, None));
    assert!(db.manufacturers.is_built_in());
}

#[test]
fn the_json_export_takes_the_symbols_along_unless_it_is_switched_off() {
    use openecraft_core::symlib::{UserPin, UserSymbol};
    let mut prj = demo_project();
    prj.symbols.push(UserSymbol { key: "user:own".into(), name: "Own".into(), pins: vec![UserPin { label: "1".into(), ..Default::default() }], ..Default::default() });
    let part = Part { number: "ACME.1".into(), symbol: "user:own".into(), ..Default::default() };
    prj.parts.push(part.clone());
    let mut ui = PartsUi { source: Source::Project, selected: Some("ACME.1".into()), ..Default::default() };
    let copies = |json: &str| serde_json::from_str::<PartsDb>(json).unwrap().get("ACME.1").unwrap().symbols.clone();
    let taken = copies(&ui.json_of(prj.parts.clone(), &prj));
    assert_eq!(openecraft_parts::symbol_copies::key(&taken[0]), Some("user:own"));
    // Those of the database carry what they were saved with.
    ui.source = Source::Database;
    let stored = Part { symbols: taken.clone(), ..part };
    assert_eq!(copies(&ui.json_of(vec![stored.clone()], &prj)), taken);
    ui.export_symbols = false;
    assert!(copies(&ui.json_of(vec![stored], &prj)).is_empty());

    // On request of the part editor the part of the project gets them; the pane's edit is one of the project.
    ui.editor.symbol_copies = Some(pe::SymbolCopies::Make);
    assert_eq!(ui.symbol_copies(&mut prj, "ACME.1"), None);
    assert_eq!(prj.parts.last().unwrap().symbols, taken);
    assert_eq!(ui.symbol_copies(&mut prj, "ACME.1"), None, "asked once");
}

#[test]
fn the_comparison_takes_only_what_is_listed_and_ticked() {
    let part = |description: &str, current: &str| Part { number: "A.1".into(), description: description.into(), current: current.into(), ..Default::default() };
    let mut prj = Project { parts: vec![part("Mine", "10 A")], ..Default::default() };
    let mut compare = compare::Compare::new(&prj, &PartsDb::new(vec![part("Theirs", "12 A")]));
    compare.kept.insert(("A.1".into(), "description".into()));
    // The database changed after the list was made: the note was never shown.
    let later = PartsDb::new(vec![Part { note: "late".into(), ..part("Theirs", "16 A") }]);
    assert_eq!(compare.apply(&mut prj, &later), ["A.1"]);
    let a = &prj.parts[0];
    assert_eq!((a.description.as_str(), a.current.as_str(), a.note.as_str()), ("Mine", "16 A", ""));
}

#[test]
fn the_comparison_closes_with_its_project() {
    let prj = Project::default();
    let mut parts = PartsUi::default();
    parts.follow_project(1);
    parts.compare = Some(compare::Compare::new(&prj, &PartsDb::new(Vec::new())));
    parts.follow_project(1);
    assert!(parts.compare.is_some(), "the same project stays");
    parts.follow_project(2);
    assert!(parts.compare.is_none(), "another one came to the front");
}
