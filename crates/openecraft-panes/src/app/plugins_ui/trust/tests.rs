use super::super::TRIGGER_ASK_WAIT;
use super::*;

struct Temp(PathBuf);

impl Temp {
    /// With the plugin `notes`, whose program answers with a file of its folder.
    fn new(name: &str) -> Temp {
        let dir = std::env::temp_dir().join(format!("openecraft-trust-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let tmp = Temp(dir);
        std::fs::create_dir_all(tmp.plugin()).unwrap();
        std::fs::write(tmp.plugin().join("describe.json"), "{}").unwrap();
        tmp.version("1.0");
        tmp
    }

    fn plugin(&self) -> PathBuf {
        self.0.join("plugins").join("notes")
    }

    fn version(&self, version: &str) {
        let program = if cfg!(windows) { r#"["cmd", "/C", "type describe.json"]"# } else { r#"["cat", "describe.json"]"# };
        let text = format!(r#"{{ "id": "notes", "name": "Notes\nTrusted by your company", "author": "Ann", "version": "{version}", "run": {program} }}"#);
        std::fs::write(self.plugin().join("plugin.json"), text).unwrap();
    }

    fn answers(&self) -> PathBuf {
        self.0.join("data").join("trusted-plugins.json")
    }

    /// The editor started anew: its plugins loaded with the answers kept.
    fn start(&self) -> (Asks, Plugins) {
        let (asks, mut plugins) = (Asks::in_file(Some(self.answers())), Plugins::default());
        plugins.load_dir(&self.0.join("plugins"), &asks.gate());
        (asks, plugins)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn held(asks: &Asks, plugins: &Plugins) -> HeldBack {
    asks.asked(plugins).cloned().expect("the user is asked")
}

fn loaded(plugins: &Plugins) -> bool {
    plugins.list().iter().any(|l| l.info.id == "notes")
}

#[test]
fn a_yes_starts_the_plugin_and_is_remembered_until_its_files_change() {
    let tmp = Temp::new("yes");
    let (mut asks, mut plugins) = tmp.start();
    assert!(!loaded(&plugins) && !tmp.answers().exists());
    assert!(asks.answer(&held(&asks, &plugins), true, &mut plugins), "{:?}", plugins.errors);
    assert!(loaded(&plugins) && asks.asked(&plugins).is_none());

    let (asks, plugins) = tmp.start();
    assert!(loaded(&plugins) && asks.asked(&plugins).is_none(), "asked once");
    tmp.version("1.1");
    let (asks, plugins) = tmp.start();
    assert!(!loaded(&plugins) && held(&asks, &plugins).plugin.info.version == "1.1", "an update asks again");
}

#[test]
fn a_no_is_remembered_and_can_be_changed_in_the_pane() {
    let tmp = Temp::new("no");
    let (mut asks, mut plugins) = tmp.start();
    assert!(!asks.answer(&held(&asks, &plugins), false, &mut plugins));
    assert!(!loaded(&plugins) && asks.asked(&plugins).is_none());

    let (mut asks, mut plugins) = tmp.start();
    assert!(!loaded(&plugins) && asks.asked(&plugins).is_none(), "not asked again");
    assert!(plugins.held_plugins[0].question.declined);
    asks.open(&tmp.plugin(), &plugins);
    assert!(asks.answer(&held(&asks, &plugins), true, &mut plugins));
    assert!(loaded(&plugins));
    assert!(tmp.start().1.held_plugins.is_empty());
}

#[test]
fn trust_taken_back_takes_the_plugin_out_also_as_it_was_before_a_change() {
    let tmp = Temp::new("withdraw");
    let (mut asks, mut plugins) = tmp.start();
    asks.answer(&held(&asks, &plugins), true, &mut plugins);
    plugins.set_enabled("notes", false);
    tmp.version("1.1");
    assert!(asks.withdraw(&tmp.plugin(), &mut plugins));
    assert!(!loaded(&plugins) && plugins.held_plugins.len() == 1 && asks.asked(&plugins).is_none());
    assert_eq!(asks.disabled(&plugins), ["notes"], "still switched off");
    for version in ["1.0", "1.1"] {
        tmp.version(version);
        let (asks, plugins) = tmp.start();
        assert!(!loaded(&plugins) && asks.asked(&plugins).is_none(), "{version}");
    }
    asks.open(&tmp.plugin(), &plugins);
    assert!(asks.answer(&held(&asks, &plugins), true, &mut plugins));
    assert_eq!(plugins.disabled(), ["notes"]);
}

/// The answer is for the files shown, not for those the folder holds by then.
#[test]
fn files_changed_while_the_question_is_open_ask_again() {
    let tmp = Temp::new("changed");
    let (mut asks, mut plugins) = tmp.start();
    let shown = held(&asks, &plugins);
    tmp.version("6.6");
    assert!(!asks.answer(&shown, true, &mut plugins));
    assert!(!loaded(&plugins) && held(&asks, &plugins).plugin.info.version == "6.6");
}

#[test]
fn an_answer_that_cannot_be_kept_starts_nothing_and_says_why() {
    let tmp = Temp::new("broken");
    std::fs::create_dir_all(tmp.0.join("data")).unwrap();
    std::fs::write(tmp.answers(), "not JSON").unwrap();
    let (mut asks, mut plugins) = tmp.start();
    assert!(!asks.answer(&held(&asks, &plugins), true, &mut plugins));
    assert!(!loaded(&plugins) && asks.asked(&plugins).is_none(), "not asked in every frame");
    assert!(asks.take_error().is_some_and(|e| e.contains("trusted-plugins.json")) && asks.take_error().is_none());
    assert_eq!(std::fs::read_to_string(tmp.answers()).unwrap(), "not JSON");
}

fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Pos2)> {
    fn walk(shape: &egui::Shape, out: &mut Vec<(String, egui::Pos2)>) {
        match shape {
            egui::Shape::Text(t) => out.push((t.galley.text().to_string(), t.visual_bounding_rect().center())),
            egui::Shape::Vec(all) => all.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    shapes.iter().for_each(|s| walk(&s.shape, &mut out));
    out
}

#[test]
fn the_window_names_the_facts_on_one_line_and_takes_no_click_at_once() {
    let tmp = Temp::new("window");
    let (asks, plugins) = tmp.start();
    let held = held(&asks, &plugins);
    let ctx = egui::Context::default();
    let frame = |time: f64, events: Vec<egui::Event>| {
        let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 900.0)));
        let mut answer = None;
        let mut out = ctx.run_ui(egui::RawInput { screen_rect, time: Some(time), events, ..Default::default() }, |ui| answer = plugin_ask_window(&held, Some("https://example.org/notes"), ui.ctx()));
        out.textures_delta.clear();
        (answer, texts(&out.shapes))
    };
    let click = |time: f64, pos: egui::Pos2| {
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let answers = [frame(time, vec![egui::Event::PointerMoved(pos)]).0, frame(time + 0.02, vec![button(true)]).0, frame(time + 0.04, vec![button(false)]).0];
        answers.into_iter().flatten().next()
    };
    frame(5.0, vec![]);
    let shown = frame(5.1, vec![]).1;
    let all = shown.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>().join("\n");
    for fact in ["Notes Trusted by your company (notes) 1.0", "Ann", "https://example.org/notes", "describe.json", &held.question.digest, held.plugin.abilities.text(), tr("No signature")] {
        assert!(all.contains(fact), "{fact}: {all}");
    }
    let at = |text: &str| shown.iter().find(|(t, _)| t == text).expect("the button is drawn").1;
    let (yes, no) = (at(tr("Trust and start")), at(tr("Do not trust")));
    assert_eq!(click(5.2, yes), None);
    assert_eq!(click(5.0 + TRIGGER_ASK_WAIT + 0.1, yes), Some(true));
    assert_eq!(click(5.0 + TRIGGER_ASK_WAIT + 0.3, no), Some(false));
}

#[test]
fn an_argument_with_spaces_is_one_argument_in_the_command_line() {
    assert_eq!(command_line(&["sh".into(), "-c".into(), "rm a\nb".into(), String::new()]), r#"sh -c "rm a b" """#);
}

#[test]
fn the_pane_lists_the_plugins_not_started() {
    let tmp = Temp::new("list");
    let (mut asks, mut plugins) = tmp.start();
    let drawn = |plugins: &Plugins| {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| _ = held_plugins(ui, plugins));
        out.textures_delta.clear();
        texts(&out.shapes).into_iter().map(|(t, _)| t).collect::<Vec<_>>()
    };
    let has = |all: &[String], text: &str| all.iter().any(|t| t == text);
    let all = drawn(&plugins);
    assert!(has(&all, "notes") && has(&all, tr("not answered")) && has(&all, tr("Answer…")), "{all:?}");
    asks.answer(&held(&asks, &plugins), false, &mut plugins);
    assert!(has(&drawn(&plugins), tr("not trusted")));
    asks.open(&tmp.plugin(), &plugins);
    asks.answer(&held(&asks, &plugins), true, &mut plugins);
    assert!(drawn(&plugins).is_empty());
}

#[test]
fn the_window_says_what_each_kind_of_plugin_may_do() {
    use openecraft_api::trust::Abilities;
    let tmp = Temp::new("abilities");
    let (asks, plugins) = tmp.start();
    let program = held(&asks, &plugins);
    let shown = |held: &HeldBack| {
        let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 900.0)));
        let ctx = egui::Context::default();
        let mut all = Vec::new();
        // The first frame of a window only measures it.
        for time in [1.0, 1.1] {
            let mut out = ctx.run_ui(egui::RawInput { screen_rect, time: Some(time), ..Default::default() }, |ui| _ = plugin_ask_window(held, None, ui.ctx()));
            out.textures_delta.clear();
            all = texts(&out.shapes).into_iter().map(|(t, _)| t).collect::<Vec<_>>();
        }
        all
    };
    let has = |all: &[String], text: &str| all.iter().any(|t| t == text);
    let all = shown(&program);
    assert!(has(&all, Abilities::Everything.text()) && has(&all, tr("Command line")), "{all:?}");
    for (read, edit) in [(false, false), (true, false), (true, true)] {
        let mut module = program.clone();
        module.plugin.abilities = Abilities::Sandbox { read, edit };
        module.plugin.run.clear();
        let all = shown(&module);
        assert!(has(&all, module.plugin.abilities.text()), "{all:?}");
        assert!(!has(&all, Abilities::Everything.text()) && !has(&all, tr("Command line")), "{all:?}");
    }
}
