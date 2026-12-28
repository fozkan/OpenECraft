use super::*;
// uses of the module
use crate::session::Session;
use openecraft_core::engine::Origin;
use openecraft_core::model::ReportKind;
use openecraft_core::report_blocks::{self, ReportBlock};
use openecraft_jobs::{Runner, Work};
use std::sync::{Arc, Mutex};

type Queue = Arc<Mutex<Vec<Work>>>;

/// The editor with the demo project and a report block, and the work its session hands to threads, which the test runs.
fn app() -> (App, egui::Context, Queue) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = openecraft_core::sample::demo_project();
    prj.report_blocks.push(ReportBlock { name: "Devices".into(), kind: ReportKind::DeviceList.into(), per_group: true, ..Default::default() });
    app.session = Session::new(prj, None);
    app.closed = false;
    app.session.wait_opened(&app.plugins);
    let queue = Queue::default();
    let q = queue.clone();
    app.session.set_runner(Some(Runner::new(move |work| q.lock().unwrap().push(work), || {})));
    (app, ctx, queue)
}

fn rename(app: &mut App, name: &str) {
    app.session.edit(Origin::Editor, "rename_project", |p| p.info.name = name.into());
}

/// The work handed over so far, done on a thread, and the start of the next frame.
fn frame(app: &mut App, ctx: &egui::Context, queue: &Queue) {
    let work: Vec<_> = std::mem::take(&mut *queue.lock().unwrap());
    for w in work {
        std::thread::spawn(w).join().unwrap();
    }
    app.run_waiting(ctx, false);
    app.session.refresh(&app.plugins, false);
}

fn block_pages(app: &App) -> usize {
    report_blocks::report_pages(&app.session.prj, Some("Devices")).len()
}

#[test]
fn a_click_after_an_edit_generates_once_the_workers_are_done() {
    let (mut app, ctx, queue) = app();
    rename(&mut app, "First");
    let analysis = app.session.analysis.id;
    app.request_report_block(&ctx, 0);
    app.request_report_block(&ctx, 0);
    assert_eq!((app.session.analysis.id, block_pages(&app)), (analysis, 0), "nothing is built or generated in the frame of the click");
    assert_eq!(app.waiting.len(), 1, "the second click is the same command");
    // An edit meanwhile, which moves the block: it is found by its name, in the edited project.
    app.session.edit(Origin::Editor, "edit_report_blocks", |p| p.report_blocks.insert(0, ReportBlock { name: "Other".into(), kind: ReportKind::BillOfMaterials.into(), ..Default::default() }));
    let rev = app.session.history.rev;
    for _ in 0..20 {
        frame(&mut app, &ctx, &queue);
    }
    assert!(app.waiting.is_empty() && block_pages(&app) > 0);
    assert!(report_blocks::report_pages(&app.session.prj, Some("Other")).is_empty());
    assert_eq!(app.session.history.rev, rev + 1, "generated once");
}

#[test]
fn all_blocks_are_generated_from_the_analysis_of_the_workers() {
    let (mut app, ctx, queue) = app();
    rename(&mut app, "First");
    app.generate_report_blocks(&ctx);
    assert_eq!(block_pages(&app), 0);
    for _ in 0..20 {
        frame(&mut app, &ctx, &queue);
    }
    let reference = openecraft_analysis::checked_analysis(&app.session.prj);
    let block = app.session.prj.report_blocks[0].clone();
    assert_eq!(block_pages(&app), report_blocks::block_pages(&app.session.prj, &reference, &block).len());
}

#[test]
fn another_project_drops_what_waits_for_the_one_before() {
    let (mut app, ctx, queue) = app();
    rename(&mut app, "First");
    app.when_analysed(&ctx, "", Vec::new(), |_, _| panic!("of the project before"));
    assert_eq!(app.waiting.len(), 1);
    app.replace_project(openecraft_core::sample::demo_project(), None);
    assert!(app.waiting.is_empty());
    frame(&mut app, &ctx, &queue);
}

#[test]
fn typing_left_open_is_committed_before_the_command_runs() {
    let (mut app, ctx, queue) = app();
    rename(&mut app, "First");
    app.when_analysed_edit(&ctx, "", Vec::new(), |app, _| {
        assert!(app.session.analysis_current() && !app.session.has_open_ops());
        app.session.probe.tag = Some("ran".into());
    });
    let mut blocks = app.session.prj.report_blocks.clone();
    blocks[0].groups = "-K*".into();
    super::super::report_blocks_ui::open_report_blocks(&mut app.session, blocks).unwrap();
    for _ in 0..20 {
        frame(&mut app, &ctx, &queue);
    }
    assert_eq!(app.session.probe.tag.as_deref(), Some("ran"));
}

#[test]
fn a_command_waits_for_the_end_of_a_gesture_and_can_be_dropped() {
    let (mut app, ctx, queue) = app();
    rename(&mut app, "First");
    app.request_report_block(&ctx, 0);
    app.when_analysed(&ctx, "dropped", Vec::new(), |_, _| panic!("no longer wanted"));
    app.forget_waiting("dropped");
    let page = app.session.prj.pages.iter().position(|p| !p.texts.is_empty()).unwrap();
    let text = app.session.prj.pages[page].texts[0].id;
    assert!(app.editor.edit_text_in_place(&app.session.prj, page, text));
    assert!(app.editor.busy());
    for _ in 0..20 {
        frame(&mut app, &ctx, &queue);
    }
    assert_eq!((app.waiting.len(), block_pages(&app)), (1, 0));
    app.editor.text_frame = None;
    for _ in 0..20 {
        frame(&mut app, &ctx, &queue);
    }
    assert!(app.waiting.is_empty() && block_pages(&app) > 0);
}

#[test]
fn without_threads_a_command_runs_at_once() {
    let (mut app, ctx, _) = app();
    app.session.set_runner(None);
    rename(&mut app, "First");
    app.request_report_block(&ctx, 0);
    assert!(app.waiting.is_empty() && block_pages(&app) > 0);
}
