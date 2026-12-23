use super::*;
use openecraft_api::{Info, Origin, Plugin, Plugins, Registry, Text};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};

struct Counted(Arc<AtomicUsize>);

impl Plugin for Counted {
    fn info(&self) -> Info {
        Info { id: "counted".into(), name: Text::Borrowed("Counted"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        let runs = self.0.clone();
        reg.pane("runs", "Runs", "", move |_| {
            runs.fetch_add(1, Ordering::SeqCst);
            Ok(Table::new(["Runs"]))
        });
        Ok(())
    }
}

/// Draws the pane in the window `project` at `generation`.
fn draw(ctx: &egui::Context, st: &mut PluginsUi, plugins: &Plugins, project: u32, generation: u64) {
    let prj = openecraft_core::sample::demo_project();
    ctx.run_ui(egui::RawInput::default(), |ui| {
        plugin_panes(ui, st, plugins, project, &prj, generation);
    })
    .drop_without_applying_deltas();
}

/// Draws until the table of the state is there.
fn settle(ctx: &egui::Context, st: &mut PluginsUi, plugins: &Plugins, project: u32, generation: u64) {
    for _ in 0..2000 {
        draw(ctx, st, plugins, project, generation);
        if st.pane_tables.get(&(project, st.pane.clone())).is_some_and(|((g, _), _)| *g == generation) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the table was not made");
}

#[test]
fn a_plugin_pane_is_made_again_only_when_the_project_changes() {
    let runs = Arc::new(AtomicUsize::new(0));
    let mut plugins = Plugins::default();
    plugins.add(&Counted(runs.clone()), Origin::BuiltIn).unwrap();
    let (mut st, ctx) = (PluginsUi::default(), egui::Context::default());
    settle(&ctx, &mut st, &plugins, 0, 1);
    draw(&ctx, &mut st, &plugins, 0, 1);
    assert_eq!(runs.load(Ordering::SeqCst), 1, "the same state keeps the table");
    settle(&ctx, &mut st, &plugins, 0, 2);
    assert_eq!(runs.load(Ordering::SeqCst), 2, "a change makes it again");
    // The project of another window has a table of its own, the first one keeps its.
    settle(&ctx, &mut st, &plugins, 1, 3);
    assert_eq!(runs.load(Ordering::SeqCst), 3);
    draw(&ctx, &mut st, &plugins, 0, 2);
    assert!(st.pane_jobs.is_empty());
    st.forget_project(1);
    assert_eq!(st.pane_tables.keys().map(|(p, _)| *p).collect::<Vec<_>>(), [0]);
}

/// A plugin whose pane answers when the test lets it.
struct Slow(Arc<AtomicUsize>, Arc<Mutex<Receiver<()>>>);

impl Plugin for Slow {
    fn info(&self) -> Info {
        Info { id: "slow".into(), name: Text::Borrowed("Slow"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        let (runs, go) = (self.0.clone(), self.1.clone());
        reg.pane("slow", "Slow", "", move |_| {
            runs.fetch_add(1, Ordering::SeqCst);
            go.lock().unwrap().recv().map_err(|e| e.to_string())?;
            Ok(Table::new(["Slow"]))
        });
        Ok(())
    }
}

#[test]
fn a_slow_plugin_pane_holds_up_no_frame_and_is_asked_once_at_a_time() {
    let (runs, (let_go, go)) = (Arc::new(AtomicUsize::new(0)), channel());
    let mut plugins = Plugins::default();
    plugins.add(&Slow(runs.clone(), Arc::new(Mutex::new(go))), Origin::BuiltIn).unwrap();
    let (mut st, ctx) = (PluginsUi::default(), egui::Context::default());
    // The frames go on while the plugin works, and the changes meanwhile start no second run.
    for generation in 1..5 {
        draw(&ctx, &mut st, &plugins, 0, generation);
    }
    assert!(st.pane_tables.is_empty());
    assert_eq!(st.pane_jobs.len(), 1);
    let_go.send(()).unwrap();
    let_go.send(()).unwrap();
    settle(&ctx, &mut st, &plugins, 0, 4);
    assert_eq!(runs.load(Ordering::SeqCst), 2, "once for the first state, once for the last");
}

struct Lamp;

impl Plugin for Lamp {
    fn info(&self) -> Info {
        Info { id: "lamp".into(), name: Text::Borrowed("Lamp"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.symbol(openecraft_core::model::symlib::UserSymbol { key: "user:plugin_lamp".into(), name: "Lamp".into(), library: "Plugin".into(), letter: "P".into(), ..Default::default() });
        Ok(())
    }
}

#[test]
fn adding_the_plugin_symbols_is_one_step_and_adds_each_once() {
    let mut plugins = Plugins::default();
    plugins.add(&Lamp, Origin::BuiltIn).unwrap();
    let mut session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    let steps = session.history.undo_steps();
    assert_eq!(add_plugin_symbols(&mut session, &plugins), Ok(1));
    assert!(session.prj.symbol("user:plugin_lamp").is_some());
    assert_eq!(session.history.undo_steps(), steps + 1);
    assert_eq!(add_plugin_symbols(&mut session, &plugins), Ok(0), "the project has it already");
    assert_eq!(session.history.undo_steps(), steps + 1, "no empty step");
}

#[test]
fn the_form_of_a_command_takes_the_page_and_the_selection() {
    use openecraft_api::params::{optional, param, Kind};
    let params = [
        param("page", Kind::Str, ""),
        param("id", Kind::Int, ""),
        param("ids", Kind::Ids, ""),
        optional("x", Kind::Num, ""),
        // Optional ones keep their default, such as all pages.
        optional("page", Kind::Str, ""),
    ];
    assert_eq!(prefill(&params, Some("=A1/3"), &[12]), ["=A1/3", "12", "12", "", ""]);
    // Several items: no single id.
    assert_eq!(prefill(&params, Some("3"), &[12, 14]), ["3", "", "12,14", "", ""]);
    assert_eq!(prefill(&params, None, &[]), ["", "", "", "", ""]);
    let args = form_args(&params, &prefill(&params, Some("3"), &[12, 14])).unwrap();
    assert_eq!(args["ids"], serde_json::json!([12, 14]));
}

/// The window opens under the pointer of a user who draws: a click right then allows nothing.
#[test]
fn a_click_right_after_the_question_of_a_script_opened_answers_nothing() {
    fn place(shape: &egui::Shape, text: &str) -> Option<egui::Pos2> {
        match shape {
            egui::Shape::Text(t) if t.galley.text() == text => Some(t.visual_bounding_rect().center()),
            egui::Shape::Vec(all) => all.iter().find_map(|s| place(s, text)),
            _ => None,
        }
    }
    let script: Script = serde_json::from_value(serde_json::json!({ "name": "tidy", "on": {}, "steps": [] })).unwrap();
    let ctx = egui::Context::default();
    let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0)));
    let frame = |time: f64, events: Vec<egui::Event>| {
        let mut answer = None;
        let mut out = ctx.run_ui(egui::RawInput { screen_rect, time: Some(time), events, ..Default::default() }, |ui| answer = trigger_ask_window(&script, &[], ui.ctx()));
        out.textures_delta.clear();
        (answer, out.shapes.iter().find_map(|s| place(&s.shape, tr("Let it run"))))
    };
    let click = |time: f64, pos: egui::Pos2| {
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let answers = [frame(time, vec![egui::Event::PointerMoved(pos)]).0, frame(time + 0.02, vec![button(true)]).0, frame(time + 0.04, vec![button(false)]).0];
        answers.into_iter().flatten().next()
    };
    frame(5.0, vec![]);
    let at = frame(5.1, vec![]).1.expect("the button is drawn");
    assert_eq!(click(5.2, at), None);
    assert_eq!(click(5.0 + TRIGGER_ASK_WAIT + 0.1, at), Some(true));
    // Gone for a frame (another project shown) and back: the wait starts over.
    ctx.run_ui(egui::RawInput { screen_rect, time: Some(8.0), ..Default::default() }, |_| {}).textures_delta.clear();
    frame(8.1, vec![]);
    assert_eq!(click(8.2, at), None);
}
