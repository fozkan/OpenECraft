use super::*;
// uses of the module
use openecraft_core::forms::{self, Form, FormItem, ReportForm, Stamp};
use openecraft_core::geom::p;
use openecraft_core::model::{Project, ReportId, ReportKind};
use openecraft_core::symbols::Anchor;
use egui::{Context, RawInput};
use openecraft_i18n::{tr, tr_fmt};

/// The elements after their properties were shown for a few frames with the element
/// `i` selected and nothing typed: no edit is reported.
fn shown(mut items: Vec<FormItem>, i: usize) -> Vec<FormItem> {
    let ctx = Context::default();
    let mut fu = FormsUi { item: Some(i), ..Default::default() };
    for n in 0..3 {
        let input = RawInput { time: Some(f64::from(n) * 0.1), ..Default::default() };
        let mut edit = Edit::None;
        ctx.run_ui(input, |ui| edit = item_properties(ui, &mut fu, &mut items)).drop_without_applying_deltas();
        assert_eq!(edit, Edit::None, "element {i}, frame {n}");
    }
    items
}

#[test]
fn showing_an_element_outside_the_area_keeps_its_position() {
    // A cover page built as a title block reaching above its area (#365).
    let items = vec![
        FormItem::image(p(8.0, -243.8), p(88.0, -211.8), None),
        FormItem::text(p(-20.0, 500.0), "{project}", 30.0, Anchor::Left),
        FormItem::line(p(-5.0, -100.0), p(450.0, -100.0), 3.0),
        FormItem::qr(p(300.0, -150.0), 250.0, "{project}"),
    ];
    for i in 0..items.len() {
        assert_eq!(shown(items.clone(), i), items, "element {i}");
    }
}

#[test]
fn showing_an_image_of_zero_size_keeps_it() {
    let items = vec![FormItem::image(p(8.0, -32.0), p(88.0, -32.0), None)];
    assert_eq!(shown(items.clone(), 0), items);
}

#[test]
fn a_built_in_report_moves_its_column_by_the_command_a_plugin_report_in_the_form() {
    let headers = openecraft_core::table::Table::new(["Tag", "Name"]);
    let mut form = ReportForm::default();
    let args = column_move(ReportKind::DeviceList.into(), "", &mut form, &headers, ("Name".into(), Some("Tag".into()))).unwrap();
    assert_eq!(args, serde_json::json!({ "kind": "device_list", "scheme": "", "column": "Name", "before": "Tag" }));
    assert_eq!(form, ReportForm::default(), "the command changes it");
    assert!(column_move(ReportId::new("plugin_report"), "", &mut form, &headers, ("Name".into(), Some("Tag".into()))).is_none());
    assert_eq!(form.columns, ["Name", "Tag"]);
}

/// The editor with `prj` open.
fn app(prj: Project) -> (egui::Context, App) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(prj, None);
    (ctx, app)
}

/// The demo with a page that chooses its title block and a title block named with blanks around (as older versions
/// stored it), and the same as an old file has it, with the page ids 0.
fn projects() -> [Project; 2] {
    let mut prj = openecraft_core::sample::demo_project();
    prj.pages[1].title_block = forms::COMPACT.into();
    prj.forms.title_blocks.push(Form { name: " Mine ".into(), items: Vec::new() });
    let mut old = prj.clone();
    old.pages.iter_mut().for_each(|pg| pg.id = 0);
    [prj, old]
}

fn project(app: &App) -> Project {
    Project::clone(&app.session.prj)
}

/// Runs `step`, checks that it wrote one undo step that takes the project back exactly, and redoes it.
fn one_step(app: &mut App, step: Step) {
    let before = project(app);
    let rev = app.session.history.rev;
    let name = format!("{step:?}");
    assert_eq!(forms_step(&mut app.session, &mut app.forms_ui, step), Ok(()), "{name}");
    let after = project(app);
    assert_ne!(after, before, "{name} changed the project");
    assert_eq!(app.session.history.rev, rev + 1, "{name} is one undo step");
    app.session.undo();
    assert_eq!(project(app), before, "{name} undone");
    app.session.redo();
    assert_eq!(project(app), after, "{name} redone");
}

/// The name field of the title blocks.
fn field() -> egui::Id {
    egui::Id::NULL.with(("forms_name", "tbname"))
}

/// `typed` was typed over the name `old` of the project in front and the field left (a frame without it).
fn leave(app: &mut App, ctx: &Context, old: Named, typed: &str) {
    app.forms_ui.typed_name = Some(TypedName { project: app.current, field: field(), old, typed: typed.into() });
    app.forms_typed_left(ctx);
}

/// Renames `old` as typed: one undo step once the field is left, that takes the project back exactly.
fn renamed(app: &mut App, ctx: &Context, old: Named, typed: &str) {
    let before = project(app);
    let rev = app.session.history.rev;
    let told = app.messages.len();
    leave(app, ctx, old, typed);
    assert_eq!(app.messages.len(), told, "{typed} refused");
    let after = project(app);
    assert_eq!(app.session.history.rev, rev + 1, "{typed} is one undo step");
    app.session.undo();
    assert_eq!(project(app), before, "{typed} undone");
    app.session.redo();
    assert_eq!(project(app), after, "{typed} redone");
}

/// The project of `app` analysed, so that the pane shows it.
fn opened(app: &mut App) {
    app.session.refresh(&app.plugins, false);
    while app.session.opening().is_some() {
        app.session.opening_shown();
        app.session.refresh(&app.plugins, false);
    }
    app.session.commit(true);
}

/// Draws the pane as the dock does.
fn pane(app: &mut App, ui: &mut egui::Ui) {
    let reports = super::super::windows::report_list(&app.session, "");
    let env = FormsEnv { project: app.current, reports: &reports, server_ok: false };
    let out = forms_pane(&mut app.session, &app.plugins, &mut app.forms_ui, &mut app.pages_ui, &env, &mut app.shell.drawing_export, ui);
    app.forms_asked(ui.ctx(), out);
}

/// Draws the pane for a frame, as `App` does.
fn frame(app: &mut App, ctx: &Context, n: u32) {
    let input = egui::RawInput { time: Some(f64::from(n) * 0.1), screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 1000.))), ..Default::default() };
    ctx.run_ui(input, |ui| pane(app, ui)).drop_without_applying_deltas();
    app.forms_typed_left(ctx);
}

#[test]
fn every_control_of_the_pane_is_one_undo_step() {
    for prj in projects() {
        let (ctx, mut app) = app(prj);
        let kind: ReportId = ReportKind::DeviceList.into();
        // The name as stored, blanks and all; the copy is named as trimmed.
        one_step(&mut app, Step::CopyTitleBlock(" Mine ".into()));
        assert_eq!((app.forms_ui.form.as_str(), app.forms_ui.item), ("Mine (copy)", None));
        one_step(&mut app, Step::DefaultTitleBlock(" Mine ".into()));
        assert_eq!(app.session.prj.forms.default_title_block, " Mine ");
        one_step(&mut app, Step::PageTypeTitleBlock("schematic".into(), " Mine ".into()));
        assert_eq!(app.session.prj.forms.page_type_title_blocks["schematic"], " Mine ");
        app.forms_ui.form = " Mine ".into();
        renamed(&mut app, &ctx, Named::TitleBlock(" Mine ".into()), "Ours ");
        assert_eq!((app.forms_ui.form.as_str(), app.session.prj.forms.default_title_block.as_str()), ("Ours", "Ours"));
        assert_eq!(app.session.prj.forms.page_type_title_blocks["schematic"], "Ours");
        let mut form = forms::find(&app.session.prj, "Ours").into_owned();
        form.items.push(FormItem::text(p(1.0, 1.0), "{project}", 2.5, Anchor::Left));
        one_step(&mut app, Step::Put("add_form_element", Box::new(Put::TitleBlock("Ours".into(), form))));
        one_step(&mut app, Step::NewTitleBlock);
        assert_eq!(app.forms_ui.form, "My title block");
        // The renamed title block chosen by the page too: deleting it gives the page the default.
        renamed(&mut app, &ctx, Named::TitleBlock("My title block".into()), "Page");
        super::super::edit_copy(&mut app.session, "page_title_block", |prj| {
            prj.pages[1].title_block = "Page".into();
            Ok(())
        })
        .unwrap();
        one_step(&mut app, Step::DeleteTitleBlock("Page".into()));
        assert!(app.session.prj.pages[1].title_block.is_empty());
        one_step(&mut app, Step::SuggestStamp);
        assert_eq!(app.session.prj.forms.stamp.draft, tr("DRAFT"));
        one_step(&mut app, Step::PageTypeTitleBlock("schematic".into(), String::new()));
        let stamp = Stamp { draft: "ENTWURF".into(), ..app.session.prj.forms.stamp.clone() };
        one_step(&mut app, Step::Put("stamp", Box::new(Put::Stamp(stamp))));
        one_step(&mut app, Step::NewScheme(kind, String::new()));
        let scheme = tr_fmt!("Scheme {}", 1);
        assert_eq!(app.forms_ui.scheme, scheme);
        renamed(&mut app, &ctx, Named::Scheme(kind, scheme), " Workshop");
        assert_eq!(app.forms_ui.scheme, "Workshop");
        let form = ReportForm { title: "Parts".into(), ..Default::default() };
        one_step(&mut app, Step::Put("reset_report_form", Box::new(Put::Report(kind, "Workshop".into(), form.clone()))));
        one_step(&mut app, Step::Put("add_report_filter", Box::new(Put::Report(kind, String::new(), form))));
        one_step(&mut app, Step::DeleteScheme(kind, "Workshop".into()));
        assert!(app.forms_ui.scheme.is_empty());
    }
}

#[test]
fn typing_over_several_frames_is_one_undo_step() {
    let (_, mut app) = app(openecraft_core::sample::demo_project());
    let (start, rev) = (project(&app), app.session.history.rev);
    for typed in ["D", "DR", "DRAFT"] {
        let stamp = Stamp { draft: typed.into(), ..app.session.prj.forms.stamp.clone() };
        assert_eq!(forms_edit(&mut app.session, &mut app.forms_ui, Edit::Open, Put::Stamp(stamp)), Ok(()));
    }
    assert_eq!(app.session.history.rev, rev, "open while typing");
    // A button before the commit: the typing becomes a step of its own first.
    assert_eq!(forms_step(&mut app.session, &mut app.forms_ui, Step::NewTitleBlock), Ok(()));
    assert_eq!(app.session.history.rev, rev + 2);
    app.session.undo();
    assert_eq!(app.session.prj.forms.stamp.draft, "DRAFT");
    app.session.undo();
    assert_eq!(project(&app), start);
}

#[test]
fn refused_names_change_nothing_and_are_told_when_the_field_is_left() {
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    let kind: ReportId = ReportKind::DeviceList.into();
    forms_step(&mut app.session, &mut app.forms_ui, Step::CopyTitleBlock(forms::STANDARD.into())).unwrap();
    forms_step(&mut app.session, &mut app.forms_ui, Step::NewScheme(kind, String::new())).unwrap();
    forms_step(&mut app.session, &mut app.forms_ui, Step::NewScheme(kind, String::new())).unwrap();
    let (copy, one, two) = (format!("{} (copy)", forms::STANDARD), tr_fmt!("Scheme {}", 1), tr_fmt!("Scheme {}", 2));
    let (before, rev) = (project(&app), app.session.history.rev);
    let refused = [
        (Named::TitleBlock(copy.clone()), " ".to_string(), tr("A title block needs a name").to_string()),
        (Named::TitleBlock(copy), forms::COMPACT.to_string(), tr_fmt!("{} exists already", forms::COMPACT)),
        (Named::Scheme(kind, one.clone()), String::new(), tr("The scheme needs a name").to_string()),
        (Named::Scheme(kind, one), format!(" {two}"), tr_fmt!("{} exists already", two)),
    ];
    for (old, typed, why) in refused {
        let told = app.messages.len();
        leave(&mut app, &ctx, old, &typed);
        assert!(app.forms_ui.typed_name.is_none());
        assert_eq!(app.messages.len(), told + 1, "{typed}");
        assert_eq!(app.messages.last().map(|m| m.text.as_str()), Some(why.as_str()));
    }
    assert_eq!(forms_step(&mut app.session, &mut app.forms_ui, Step::DeleteTitleBlock(forms::COMPACT.into())), Err(tr_fmt!("No title block of the project named {}", forms::COMPACT)));
    app.session.commit(true);
    assert_eq!((project(&app), app.session.history.rev), (before, rev));
}

#[test]
fn a_typed_name_is_renamed_once_its_field_is_left_also_by_another_tab() {
    let [prj, _] = projects();
    let (ctx, mut app) = app(prj);
    opened(&mut app);
    (app.forms_ui.open, app.forms_ui.tab, app.forms_ui.form) = (true, Tab::TitleBlocks, " Mine ".into());
    let (before, rev) = (project(&app), app.session.history.rev);
    for (typed, why) in [(forms::STANDARD, Some(tr_fmt!("{} exists already", forms::STANDARD))), ("Ours", None)] {
        app.forms_ui.tab = Tab::TitleBlocks;
        frame(&mut app, &ctx, 0);
        ctx.memory_mut(|m| m.request_focus(field()));
        app.forms_ui.typed_name = Some(TypedName { project: app.current, field: field(), old: Named::TitleBlock(" Mine ".into()), typed: typed.into() });
        // While the field has the focus the project keeps its name.
        for n in 1..4 {
            frame(&mut app, &ctx, n);
            assert!(app.forms_ui.typed_name.is_some(), "{typed}, frame {n}");
        }
        app.session.commit(true);
        assert_eq!((project(&app), app.session.history.rev), (before.clone(), rev));
        let told = app.messages.len();
        app.forms_ui.tab = Tab::Reports;
        frame(&mut app, &ctx, 4);
        assert!(app.forms_ui.typed_name.is_none());
        assert_eq!(app.messages.len(), told + usize::from(why.is_some()), "{typed}");
        if let Some(why) = why {
            assert_eq!(app.messages.last().map(|m| m.text.clone()), Some(why));
        }
    }
    app.session.commit(true);
    assert_eq!(app.session.history.rev, rev + 1, "one undo step");
    assert_eq!((app.forms_ui.form.as_str(), app.session.prj.forms.title_blocks.last().unwrap().name.as_str()), ("Ours", "Ours"));
}

#[test]
fn an_undo_while_typing_shows_the_stored_name_and_renames_nothing() {
    let [prj, _] = projects();
    let (ctx, mut app) = app(prj);
    leave(&mut app, &ctx, Named::TitleBlock(" Mine ".into()), "Ours");
    let ours = Named::TitleBlock("Ours".into());
    let t = TypedName { project: app.current, field: field(), old: ours.clone(), typed: "Ours 2".into() };
    assert_eq!(t.text(app.current, field(), &ours), Some("Ours 2"));
    assert_eq!(t.text(app.current + 1, field(), &ours), None, "another project");
    app.forms_ui.typed_name = Some(t);
    app.session.undo();
    let stored = Named::TitleBlock(" Mine ".into());
    assert_eq!(app.forms_ui.typed_name.as_ref().unwrap().text(app.current, field(), &stored), None);
    let (before, rev, told) = (project(&app), app.session.history.rev, app.messages.len());
    app.forms_typed_left(&ctx);
    assert!(app.forms_ui.typed_name.is_none());
    assert_eq!((project(&app), app.session.history.rev, app.messages.len()), (before, rev, told));
}

#[test]
fn saving_while_typing_saves_the_typed_name() {
    let path = std::env::temp_dir().join(format!("openecraft-forms-typed-{}.oec", std::process::id()));
    let [prj, _] = projects();
    let (ctx, mut app) = app(prj);
    app.session.file_name = Some(path.display().to_string());
    app.forms_ui.typed_name = Some(TypedName { project: app.current, field: field(), old: Named::TitleBlock(" Mine ".into()), typed: "Ours".into() });
    app.save(&ctx, false);
    let bytes = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    let (saved, ..) = crate::io::read_project(&path.display().to_string(), &bytes).unwrap();
    assert!(saved.forms.title_blocks.iter().any(|f| f.name == "Ours"));
}

#[test]
fn renaming_a_scheme_through_the_name_of_a_deleted_one_takes_none_of_its_blocks() {
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    let kind: ReportId = ReportKind::DeviceList.into();
    forms_step(&mut app.session, &mut app.forms_ui, Step::NewScheme(kind, String::new())).unwrap();
    forms_step(&mut app.session, &mut app.forms_ui, Step::NewScheme(kind, String::new())).unwrap();
    let (one, two, ten) = (tr_fmt!("Scheme {}", 1), tr_fmt!("Scheme {}", 2), tr_fmt!("Scheme {}", 10));
    let block = openecraft_core::model::report_blocks::ReportBlock { name: "B".into(), kind, scheme: one.clone(), ..Default::default() };
    super::super::edit_copy(&mut app.session, "add_report_block", |prj| {
        prj.report_blocks.push(block);
        Ok(())
    })
    .unwrap();
    one_step(&mut app, Step::DeleteScheme(kind, one.clone()));
    assert_eq!(app.session.prj.report_blocks.last().unwrap().scheme, "", "the block takes the report's form");
    // A block naming a scheme there is not, as older versions left them.
    super::super::edit_copy(&mut app.session, "report_block_scheme", |prj| {
        prj.report_blocks.last_mut().unwrap().scheme = one.clone();
        Ok(())
    })
    .unwrap();
    let (before, rev) = (project(&app), app.session.history.rev);
    // Typed key by key through the name of the deleted scheme while the field has the focus: nothing is renamed.
    for typed in ["Scheme ".to_string(), one.clone(), ten.clone()] {
        app.typed_into(&ctx, Some(TypedName { project: app.current, field: field(), old: Named::Scheme(kind, two.clone()), typed }), true);
        app.forms_typed_left(&ctx);
    }
    assert_eq!(project(&app), before);
    app.forms_typed_left(&ctx);
    assert_eq!(app.session.history.rev, rev + 1, "one undo step");
    assert_eq!(app.session.prj.report_blocks.last().unwrap().scheme, one, "the block is not taken over");
    assert!(forms::scheme_names(&app.session.prj, kind).contains(&ten));
}

#[test]
fn renamed_and_new_forms_keep_their_ids_in_the_project_folder() {
    let dir = std::env::temp_dir().join(format!("openecraft-forms-ids-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut prj = openecraft_core::sample::demo_project();
    prj.forms.title_blocks.push(Form { name: "TB".into(), items: Vec::new() });
    openecraft_core::store::ProjectFolder::create(&dir.join("plant"), &prj).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| openecraft_core::store::layout::is_manifest(p)).unwrap();
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    let loaded = openecraft_core::store::ProjectFolder::open(&manifest).unwrap().load().unwrap();
    app.session.replace(loaded.project, Some(manifest.display().to_string()), None);
    app.forms_ui.form = "TB".into();
    leave(&mut app, &ctx, Named::TitleBlock("TB".into()), "TB new");
    forms_step(&mut app.session, &mut app.forms_ui, Step::NewScheme(ReportKind::DeviceList.into(), String::new())).unwrap();
    // The operation journal's transactions reach the files with a fold.
    app.session.fold_now();
    let stored = openecraft_core::store::ProjectFolder::open(&manifest).unwrap().load().unwrap().project;
    assert_eq!(stored.library_ids["title_block"]["TB new"], Project::derived_library_id("title_block", "TB"));
    assert!(openecraft_core::uuid::is_v7(&stored.library_ids["report_scheme"][&tr_fmt!("Scheme {}", 1)]));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn showing_the_pane_over_odd_values_writes_nothing() {
    // A stamp and a report form with sizes no number (a file written by hand), a scheme named with blanks around.
    let mut prj = openecraft_core::sample::demo_project();
    let kind: ReportId = ReportKind::DeviceList.into();
    prj.forms.stamp.size = f32::NAN;
    prj.forms.stamp.draft = "DRAFT".into();
    let form = ReportForm { text_size: f32::NAN, ..Default::default() };
    prj.forms.reports.insert(kind, form.clone());
    prj.forms.schemes.push(forms::ReportScheme { name: " Mine ".into(), kind, form });
    let (ctx, mut app) = app(prj);
    opened(&mut app);
    assert!(app.session.report(kind).is_some(), "the report form is shown");
    app.forms_ui.open = true;
    let (rev, writes) = (app.session.history.rev, app.session.prj.writes());
    for (tab, scheme) in [(Tab::TitleBlocks, ""), (Tab::Reports, ""), (Tab::Reports, " Mine ")] {
        (app.forms_ui.tab, app.forms_ui.report, app.forms_ui.scheme) = (tab, Some(kind), scheme.into());
        for n in 0..3 {
            let input = egui::RawInput { time: Some(f64::from(n) * 0.1), screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 1000.))), ..Default::default() };
            ctx.run_ui(input, |ui| pane(&mut app, ui)).drop_without_applying_deltas();
            app.session.commit(true);
        }
        assert_eq!(app.forms_ui.scheme, scheme, "the scheme stays chosen");
    }
    assert_eq!((app.session.history.rev, app.session.prj.writes()), (rev, writes));
}

#[test]
fn the_buttons_work_with_the_sheets_plugin_switched_off() {
    let (_, mut app) = app(openecraft_core::sample::demo_project());
    app.plugins.set_enabled("sheets", false);
    one_step(&mut app, Step::NewTitleBlock);
    one_step(&mut app, Step::DefaultTitleBlock("My title block".into()));
}

#[test]
fn the_pane_runs_its_clicks_without_the_app_and_gives_back_the_rest() {
    use super::super::test_steps::{click, one_step, project};
    let ctx = Context::default();
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let mut session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    let (mut fu, mut pu) = (FormsUi::default(), openecraft_panes::app::pages_ui::PagesUi::default());
    let env = FormsEnv { project: 0, reports: &[], server_ok: true };
    let out = one_step(&mut session, "new_title_block", |s| click(&ctx, tr("New empty"), |ui| forms_pane(s, &plugins, &mut fu, &mut pu, &env, &mut Default::default(), ui)));
    assert!(out.errors.is_empty() && out.action.is_none());
    assert_eq!(fu.form, "My title block");
    let (before, rev) = (project(&session), session.history.rev);
    let out = click(&ctx, tr("Load"), |ui| forms_pane(&mut session, &plugins, &mut fu, &mut pu, &env, &mut Default::default(), ui));
    assert!(matches!(out.action, Some(Action::LoadCompany)));
    fu.tab = Tab::PageTemplates;
    let out = click(&ctx, tr("Insert page"), |ui| forms_pane(&mut session, &plugins, &mut fu, &mut pu, &env, &mut Default::default(), ui));
    assert!(out.templates.insert.is_some());
    assert_eq!((project(&session), session.history.rev), (before, rev), "the window inserts the page");
    fu.tab = Tab::Frames;
    let frames = session.prj.forms.frames.len();
    click(&ctx, tr("Copy as new"), |ui| forms_pane(&mut session, &plugins, &mut fu, &mut pu, &env, &mut Default::default(), ui));
    assert_eq!((session.prj.forms.frames.len(), session.history.rev), (frames + 1, rev + 1));
}

#[test]
fn a_title_block_of_a_standard_is_shown_read_only_and_copied_to_change_it() {
    let mut prj = openecraft_core::sample::demo_project();
    let block = |text: &str| Form { name: "Client".into(), items: vec![FormItem::text(p(5.0, 9.0), text, 4.0, Anchor::Left)] };
    prj.forms.title_blocks.push(block("general"));
    prj.standards.libraries.entry("acme".into()).or_default().title_block.push(block("acme"));
    prj.standards.order = vec!["acme".into()];
    let (ctx, mut app) = app(prj);
    opened(&mut app);
    app.forms_ui.form = "Client".into();
    let before = project(&app);
    let put = || Put::TitleBlock("Client".into(), block("edited"));
    for refused in [forms_edit(&mut app.session, &mut app.forms_ui, Edit::Open, put()), forms_edit(&mut app.session, &mut app.forms_ui, Edit::Step("add_form_element"), put()), forms_step(&mut app.session, &mut app.forms_ui, Step::DeleteTitleBlock("Client".into())), forms_rename(&mut app.session, &mut app.forms_ui, Named::TitleBlock("Client".into()), "Ours")] {
        assert!(refused.as_ref().is_err_and(|e| e.contains("acme")), "{refused:?}");
    }
    for n in 0..3 {
        frame(&mut app, &ctx, n);
    }
    assert_eq!(project(&app), before, "showing it writes nothing");
    // The copy is General's own, drawn as ACME has it.
    one_step(&mut app, Step::CopyTitleBlock("Client".into()));
    let name = app.forms_ui.form.clone();
    assert_eq!(app.session.prj.forms.title_blocks.iter().find(|f| f.name == name).unwrap().items, block("acme").items);
    assert!(app.session.prj.refuse_shadowed("title_block", &name).is_ok());
}

#[test]
fn a_report_scheme_of_a_standard_is_shown_read_only_and_a_new_scheme_changes_it() {
    let mut prj = openecraft_core::sample::demo_project();
    let kind: ReportId = ReportKind::DeviceList.into();
    let form = |title: &str| ReportForm { title: title.into(), ..Default::default() };
    let scheme = |title: &str| forms::ReportScheme { name: "Compact".into(), kind, form: form(title) };
    prj.forms.schemes.push(scheme("general"));
    let acme = prj.standards.libraries.entry("acme".into()).or_default();
    acme.report_scheme.push(scheme("acme"));
    acme.report_form.insert(kind, form("acme form"));
    prj.standards.order = vec!["acme".into()];
    let (ctx, mut app) = app(prj);
    opened(&mut app);
    (app.forms_ui.tab, app.forms_ui.report, app.forms_ui.scheme) = (Tab::Reports, Some(kind), "Compact".into());
    let before = project(&app);
    let put = |scheme: &str| Put::Report(kind, scheme.into(), form("edited"));
    for refused in [forms_edit(&mut app.session, &mut app.forms_ui, Edit::Open, put("Compact")), forms_edit(&mut app.session, &mut app.forms_ui, Edit::Open, put("")), forms_step(&mut app.session, &mut app.forms_ui, Step::DeleteScheme(kind, "Compact".into())), forms_rename(&mut app.session, &mut app.forms_ui, Named::Scheme(kind, "Compact".into()), "Ours")] {
        assert!(refused.as_ref().is_err_and(|e| e.contains("acme")), "{refused:?}");
    }
    for n in 0..3 {
        frame(&mut app, &ctx, n);
    }
    assert_eq!(project(&app), before, "showing it writes nothing");
    one_step(&mut app, Step::NewScheme(kind, "Compact".into()));
    let name = app.forms_ui.scheme.clone();
    assert_eq!(app.session.prj.forms.schemes.iter().find(|s| s.name == name).unwrap().form, form("acme"));
}

#[test]
fn an_imported_drawing_replaces_the_title_block_shown_or_is_a_new_one() {
    let mut prj = openecraft_core::sample::demo_project();
    prj.forms.title_blocks = vec![openecraft_core::forms::Form { name: "Firm".into(), items: vec![FormItem::line(p(0.0, 5.0), p(50.0, 5.0), 0.25)] }];
    let (ctx, mut app) = app(prj);
    let drawing = [FormItem::line(p(0.0, 9.0), p(70.0, 9.0), 0.25)];
    let dxf = openecraft_core::dxf::title_block_dxf(&drawing, &[], None);
    let names = |app: &App| app.session.prj.forms.title_blocks.iter().map(|f| f.name.clone()).collect::<Vec<_>>();

    // A built-in one is shown: nothing is asked.
    app.forms_ui.form = openecraft_core::forms::STANDARD.into();
    app.import_title_block_drawing(&ctx, "cad.dxf", dxf.as_bytes());
    assert!(app.forms_ui.import_ask.is_none());
    assert_eq!((names(&app), app.forms_ui.form.as_str()), (vec!["Firm".to_string(), "cad".into()], "cad"));

    app.forms_ui.form = "Firm".into();
    app.import_title_block_drawing(&ctx, "cad.dxf", dxf.as_bytes());
    let drawn = app.forms_ui.import_ask.take().expect("asks");
    app.add_drawn_title_block(&ctx, drawn, true);
    assert_eq!(names(&app), ["Firm", "cad"]);
    assert_eq!(app.session.prj.forms.title_blocks[0].items, drawing);
    app.session.undo();
    assert_ne!(app.session.prj.forms.title_blocks[0].items, drawing, "one step");

    app.import_title_block_drawing(&ctx, "cad.dxf", dxf.as_bytes());
    let drawn = app.forms_ui.import_ask.take().expect("asks");
    app.add_drawn_title_block(&ctx, drawn, false);
    assert_eq!(names(&app).len(), 3);

    // Any other drawing is refused.
    app.import_title_block_drawing(&ctx, "other.dxf", dxf.replace("OEC_TITLE_BLOCK", "OTHER").as_bytes());
    assert!(app.forms_ui.import_ask.is_none() && names(&app).len() == 3);

    // An SVG drawing goes the same way.
    let svg = title_block_svg::title_block_svg("Firm", &drawing);
    app.import_title_block_drawing(&ctx, "draw.svg", b"<svg><line x2=\"9\"/></svg>");
    assert!(app.forms_ui.import_ask.is_none());
    app.import_title_block_drawing(&ctx, "draw.svg", svg.as_bytes());
    let drawn = app.forms_ui.import_ask.take().expect("asks");
    assert_eq!(drawn.name, "draw");
    assert_eq!(drawn.items, drawing);
}

/// Another user deletes an element above the selected one while its menu is open: the selection is a place in the list.
#[test]
fn the_menu_of_an_element_closes_when_another_one_takes_its_place() {
    use super::super::test_steps::{choose, row_menu, shown_now};
    let texts = ["first", "second", "third"].map(|t| FormItem::text(p(0.0, 0.0), t, 2.5, Anchor::Left));
    let items = std::cell::RefCell::new(texts.to_vec());
    let mut fu = FormsUi::default();
    let mut pane = |ui: &mut egui::Ui| {
        let mut items = items.borrow_mut();
        if let Some(i) = item_list(ui, "items", &items, fu.item) {
            fu.item = Some(i);
        }
        _ = item_properties(ui, &mut fu, &mut items);
        items.clone()
    };
    let ctx = Context::default();
    let row = format!("{}: second", texts[1].kind_name());
    let shown = row_menu(&ctx, &row, 0, &mut pane);
    assert!(shown.iter().any(|t| t == tr("Delete")), "{shown:?}");
    items.borrow_mut().remove(0);
    let left = items.borrow().clone();
    assert_eq!(shown_now(&ctx, &mut pane).iter().filter(|t| *t == tr("Delete")).count(), 1, "the button of the pane only");
    assert_eq!(*items.borrow(), left);
    let row = format!("{}: third", texts[2].kind_name());
    row_menu(&ctx, &row, 0, &mut pane);
    assert_eq!(choose(&ctx, tr("Delete"), &mut pane).last(), Some(&left[..1].to_vec()));
}
