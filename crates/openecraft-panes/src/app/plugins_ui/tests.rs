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

fn sample_archive() -> Vec<u8> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins/wasm_sample");
    let mut zip = openecraft_core::zip::ZipWriter::new("2026-01-01");
    for name in ["plugin.json", "wasm_sample.wasm"] {
        zip.add(name, &std::fs::read(dir.join(name)).unwrap());
    }
    zip.finish()
}

/// A folder of a store of its own, removed at the end.
struct Place(std::path::PathBuf);

impl Place {
    fn new(name: &str) -> Place {
        let dir = std::env::temp_dir().join(format!("openecraft-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Place(dir)
    }

    fn store(&self) -> openecraft_ui::io::Store {
        openecraft_ui::io::Store::at(self.0.display().to_string())
    }

    /// The next session: what the editor loads from the store.
    fn session(&self, disabled: &[&str]) -> (PluginsUi, Plugins) {
        let mut st = PluginsUi::default().with_asks(trust::Asks::in_file(None)).with_store(self.store(), &egui::Context::default(), disabled.iter().map(|d| d.to_string()).collect());
        let mut plugins = Plugins::new(Vec::<String>::new());
        st.load_kept(&mut plugins);
        (st, plugins)
    }

    /// Writes `value` as the stored plugins.
    fn write(&self, value: Vec<u8>) {
        self.store().store(ARCHIVES_KEY, value);
    }

    /// The names of the archives stored.
    fn names(&self) -> Vec<String> {
        let store = self.store();
        store.load(&egui::Context::default(), ARCHIVES_KEY);
        let kept = store.poll().and_then(|(_, kept)| kept).unwrap();
        openecraft_core::zip::read_zip(&kept).unwrap().into_iter().map(|(name, _)| name).filter(|name| name != ANSWERS).collect()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = openecraft_core::zip::ZipWriter::new("2026-01-01");
    files.iter().for_each(|(name, data)| zip.add(name, data));
    zip.finish()
}

fn is_loaded(plugins: &Plugins) -> bool {
    plugins.list().iter().any(|l| l.info.id == "wasm_sample")
}

#[test]
fn a_kept_archive_that_does_not_load_is_kept_and_written_again_until_it_is_removed() {
    let place = Place::new("wasm-not-loaded");
    place.write(zip_of(&[("newer_api", b"no archive this version reads")]));
    let (mut st, mut plugins) = place.session(&["newer_api"]);
    assert_eq!((st.not_loaded.len(), st.disabled(&plugins)), (1, vec!["newer_api".to_string()]), "it stays switched off too");
    // Loading and removing another one writes the store: it is still there.
    st.load_file(&mut plugins, "sample.zip", sample_archive()).unwrap();
    assert_eq!(place.names(), ["wasm_sample", "newer_api"]);
    st.remove_file(&mut plugins, "wasm_sample");
    assert_eq!(place.names(), ["newer_api"]);
    let (mut st, plugins) = place.session(&[]);
    assert_eq!(st.not_loaded.len(), 1);
    st.remove_not_loaded(&plugins, "newer_api");
    assert!(place.names().is_empty() && place.session(&[]).0.not_loaded.is_empty());
}

#[test]
fn a_stored_zip_that_cannot_be_read_is_kept_beside_what_is_loaded_later() {
    let place = Place::new("wasm-unreadable");
    let whole = zip_of(&[("wasm_sample", &sample_archive())]);
    let mut damaged = whole.clone();
    let at = damaged.len() / 2;
    damaged[at] ^= 0xff;
    place.write(damaged.clone());
    let (mut st, mut plugins) = place.session(&[]);
    assert_eq!((st.not_loaded.len(), is_loaded(&plugins)), (1, false));
    st.load_file(&mut plugins, "sample.zip", sample_archive()).unwrap();
    assert_eq!(place.names(), ["wasm_sample", UNREADABLE]);
    let (mut st, plugins) = place.session(&[]);
    assert!(is_loaded(&plugins) && st.not_loaded[0].bytes == damaged, "byte for byte");
    st.remove_not_loaded(&plugins, UNREADABLE);
    assert_eq!(place.names(), ["wasm_sample"]);
    // A version that can read it finds the plugins in it.
    place.write(zip_of(&[(UNREADABLE, &whole)]));
    let (st, plugins) = place.session(&[]);
    assert!(is_loaded(&plugins) && st.not_loaded.is_empty());
}

#[test]
fn a_store_that_fails_to_read_is_not_written_over() {
    let place = Place::new("wasm-unread");
    // A folder in the place of the file: reading fails, and it is not missing.
    place.write(Vec::new());
    let file = std::fs::read_dir(&place.0).unwrap().next().unwrap().unwrap().path();
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    let (mut st, mut plugins) = place.session(&["other"]);
    assert!(st.unread && plugins.errors.len() == 1 && st.disabled(&plugins) == ["other"]);
    st.load_file(&mut plugins, "sample.zip", sample_archive()).unwrap();
    assert!(is_loaded(&plugins) && file.is_dir(), "for this session only");
}

#[test]
fn an_archive_whose_signature_does_not_match_is_refused_and_the_message_names_what_was_loaded() {
    let place = Place::new("wasm-signed");
    let (mut st, mut plugins) = place.session(&[]);
    let mut files = openecraft_core::zip::read_zip(&sample_archive()).unwrap();
    files.push(("plugin.sig.json".into(), br#"{ "key": "AAAA", "signature": "AAAA" }"#.to_vec()));
    let signed: Vec<(&str, &[u8])> = files.iter().map(|(n, d)| (n.as_str(), d.as_slice())).collect();
    let e = openecraft_i18n::with_lang(Lang::En, || st.load_file(&mut plugins, "signed.zip", zip_of(&signed)).unwrap_err());
    assert!(e.contains("signed.zip") && e.contains("does not match its files") && !is_loaded(&plugins), "{e}");
    // The same from the store: kept, not loaded.
    place.write(zip_of(&[("wasm_sample", &zip_of(&signed))]));
    let (st, plugins) = place.session(&[]);
    assert!(st.not_loaded.len() == 1 && !is_loaded(&plugins));

    let place = Place::new("wasm-unsigned");
    let (mut st, mut plugins) = place.session(&[]);
    let id = st.load_file(&mut plugins, "sample.zip", sample_archive()).unwrap();
    let text = openecraft_i18n::with_lang(Lang::En, || loaded_text(&plugins, &id));
    assert!(text.contains("Signature: No signature") && text.contains("it can read and change the open project") && text.contains("author"), "{text}");
}

#[test]
fn a_plugin_loaded_from_a_file_is_there_in_the_next_session_until_it_is_removed() {
    let ctx = egui::Context::default();
    let place = std::env::temp_dir().join(format!("openecraft-wasm-plugins-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&place);
    let start = |disabled: &[&str]| {
        let store = openecraft_ui::io::Store::at(place.display().to_string());
        PluginsUi::default().with_store(store, &ctx, disabled.iter().map(|d| d.to_string()).collect())
    };
    let new = || Plugins::new(Vec::<String>::new());
    let there = |plugins: &Plugins| plugins.list().iter().find(|l| l.info.id == "wasm_sample").map(|l| l.enabled);

    let (mut st, mut plugins) = (start(&[]), new());
    assert!(!st.load_kept(&mut plugins), "nothing is kept yet");
    st.load_file(&mut plugins, "sample.zip", sample_archive()).unwrap();
    assert!(st.load_file(&mut plugins, "broken.zip", b"broken".to_vec()).is_err());
    assert_eq!(there(&plugins), Some(true));

    let (mut st, mut plugins) = (start(&["wasm_sample"]), new());
    assert_eq!(st.disabled(&plugins), ["wasm_sample"], "a save before the store answered keeps it switched off");
    assert!(st.load_kept(&mut plugins) && !st.load_kept(&mut plugins));
    assert_eq!((there(&plugins), st.disabled(&plugins)), (Some(false), vec!["wasm_sample".to_string()]));
    st.remove_file(&mut plugins, "wasm_sample");
    assert_eq!(there(&plugins), None);

    let (mut st, mut plugins) = (start(&[]), new());
    assert!(!st.load_kept(&mut plugins), "removed for good");
    std::fs::remove_dir_all(&place).unwrap();
}

#[test]
fn a_plugin_from_a_file_is_asked_about_before_it_loads_and_a_no_keeps_nothing() {
    let place = Place::new("wasm-asked");
    let (mut st, mut plugins) = place.session(&[]);
    assert_eq!(st.choose_file(&mut plugins, "sample.zip", sample_archive()), Ok(None));
    let asked = st.asked_file().unwrap();
    assert_eq!((asked.file.as_str(), asked.info.id.as_str(), &asked.archive.signature), ("sample.zip", "wasm_sample", &Signature::None));
    assert!(!is_loaded(&plugins));
    assert!(st.answer_file(&mut plugins, false).is_none() && st.asked_file().is_none() && !is_loaded(&plugins));
    assert!(!is_loaded(&place.session(&[]).1), "nothing is kept");

    st.choose_file(&mut plugins, "sample.zip", sample_archive()).unwrap();
    assert_eq!(st.answer_file(&mut plugins, true), Some(("sample.zip".to_string(), Ok("wasm_sample".to_string()))));
    // The next session does not ask again, nor does the same file.
    let (mut st, mut plugins) = place.session(&[]);
    assert!(is_loaded(&plugins) && st.asked_file().is_none());
    assert_eq!(st.choose_file(&mut plugins, "sample.zip", sample_archive()), Ok(Some("wasm_sample".to_string())));
    // Another content asks, and a file that is no plugin is refused without a question.
    let mut files = openecraft_core::zip::read_zip(&sample_archive()).unwrap();
    files.push(("readme.txt".into(), b"new".to_vec()));
    let other: Vec<(&str, &[u8])> = files.iter().map(|(n, d)| (n.as_str(), d.as_slice())).collect();
    assert_eq!(st.choose_file(&mut plugins, "sample-2.zip", zip_of(&other)), Ok(None));
    assert!(st.choose_file(&mut plugins, "broken.zip", b"broken".to_vec()).is_err() && st.asked_file().is_none());
}

#[test]
fn a_file_of_a_plugin_the_company_chose_loads_unasked_and_another_version_not_even_after_a_yes() {
    use openecraft_plugin_trust::company::{Chosen, Company};
    let place = Place::new("wasm-company");
    let folder = Place::new("wasm-company-files");
    std::fs::create_dir_all(&folder.0).unwrap();
    for (name, data) in openecraft_core::zip::read_zip(&sample_archive()).unwrap() {
        std::fs::write(folder.0.join(name), data).unwrap();
    }
    let digest = openecraft_plugin_trust::files::Files::read(&folder.0).unwrap().digest().to_string();
    let session = |digest: Option<String>| {
        let plugins = digest.map(|d| Chosen { id: "wasm_sample".into(), digest: Some(d), ..Default::default() }).into_iter().collect();
        let asks = trust::Asks::in_file(None).with_company(Company { plugins, keys: Vec::new() });
        let mut st = PluginsUi::default().with_asks(asks).with_store(place.store(), &egui::Context::default(), Vec::new());
        let mut plugins = Plugins::new(Vec::<String>::new());
        st.load_kept(&mut plugins);
        (st, plugins)
    };
    // The user said yes before the company chose another version: the kept archive does not load, nor does the file.
    let (mut st, mut plugins) = session(None);
    assert_eq!(st.choose_file(&mut plugins, "sample.zip", sample_archive()), Ok(None));
    assert!(st.answer_file(&mut plugins, true).unwrap().1.is_ok());
    let (mut st, mut plugins) = session(Some("0".repeat(64)));
    assert!(!is_loaded(&plugins) && st.not_loaded.len() == 1);
    assert!(st.choose_file(&mut plugins, "sample.zip", sample_archive()).is_err() && st.asked_file().is_none() && !is_loaded(&plugins));
    st.remove_not_loaded(&plugins, "wasm_sample");
    // The one it chose, unsigned.
    let (mut st, mut plugins) = session(Some(digest));
    assert_eq!(st.choose_file(&mut plugins, "sample.zip", sample_archive()), Ok(Some("wasm_sample".to_string())));
    assert!(is_loaded(&plugins) && st.asked_file().is_none());
}

#[test]
fn a_kept_plugin_whose_key_was_withdrawn_asks_and_does_not_run() {
    use openecraft_plugin_trust::company::Company;
    use openecraft_plugin_trust::signature::{sign, SecretKey};
    let (place, folder) = (Place::new("wasm-withdrawn"), Place::new("wasm-withdrawn-files"));
    std::fs::create_dir_all(&folder.0).unwrap();
    for (name, data) in openecraft_core::zip::read_zip(&sample_archive()).unwrap() {
        std::fs::write(folder.0.join(name), data).unwrap();
    }
    // A key of this test only.
    let key = SecretKey::new([7; 32]);
    sign(&folder.0, &key).unwrap();
    let files: Vec<(String, Vec<u8>)> = ["plugin.json", "wasm_sample.wasm", "plugin.sig.json"].iter().map(|n| (n.to_string(), std::fs::read(folder.0.join(n)).unwrap())).collect();
    let signed = zip_of(&files.iter().map(|(n, d)| (n.as_str(), d.as_slice())).collect::<Vec<_>>());
    let start = |keys: Vec<_>, disabled: &[&str]| {
        let asks = trust::Asks::in_file(None).with_company(Company { plugins: Vec::new(), keys });
        let mut st = PluginsUi::default().with_asks(asks).with_store(place.store(), &egui::Context::default(), disabled.iter().map(|d| d.to_string()).collect());
        let mut plugins = Plugins::new(Vec::<String>::new());
        st.load_kept(&mut plugins);
        (st, plugins)
    };
    let (mut st, mut plugins) = start(vec![key.public()], &[]);
    assert_eq!(st.choose_file(&mut plugins, "signed.zip", signed.clone()), Ok(Some("wasm_sample".to_string())), "unasked");
    assert!(is_loaded(&start(vec![key.public()], &[]).1), "as long as the key is trusted");

    // Withdrawn between two starts: it asks, and a no keeps it without running it.
    let (mut st, mut plugins) = start(Vec::new(), &["wasm_sample"]);
    assert!(!is_loaded(&plugins) && matches!(st.asked_file().unwrap().archive.signature, Signature::Unknown(_)));
    assert_eq!(st.disabled(&plugins), ["wasm_sample"]);
    assert!(st.answer_file(&mut plugins, false).is_none() && st.asked_file().is_none() && !is_loaded(&plugins));
    assert_eq!(place.names(), ["wasm_sample"]);
    // Asked again at the next start; a yes holds from then on, and it stays switched off.
    let (mut st, mut plugins) = start(Vec::new(), &["wasm_sample"]);
    assert!(!is_loaded(&plugins) && st.asked_file().is_some());
    assert_eq!(st.answer_file(&mut plugins, true), Some(("wasm_sample".to_string(), Ok("wasm_sample".to_string()))));
    assert_eq!((st.disabled(&plugins), st.not_loaded.len()), (vec!["wasm_sample".to_string()], 0));
    let (mut st, mut plugins) = start(Vec::new(), &[]);
    assert!(is_loaded(&plugins) && st.asked_file().is_none());
    // Taken out, the answer goes with it.
    st.remove_file(&mut plugins, "wasm_sample");
    assert_eq!(st.choose_file(&mut plugins, "signed.zip", signed), Ok(None));
}

#[test]
fn a_kept_plugin_the_company_no_longer_names_asks_and_one_from_before_answers_were_kept_does_not() {
    let place = Place::new("wasm-answers");
    place.write(zip_of(&[("wasm_sample", &sample_archive())]));
    let (st, plugins) = place.session(&[]);
    assert!(is_loaded(&plugins) && st.asked_file().is_none(), "the user said yes before the update");
    // Kept without an answer, as after the company chose it by its digest; broken answers are none.
    for answers in [&b"{}"[..], b"broken"] {
        place.write(zip_of(&[("wasm_sample", &sample_archive()), (ANSWERS, answers)]));
        let (st, plugins) = place.session(&[]);
        assert!(!is_loaded(&plugins) && st.asked_file().is_some_and(|a| a.info.id == "wasm_sample"));
    }
}
