use super::*;
use std::path::Path;

struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Temp {
        let dir = std::env::temp_dir().join(format!("openecraft-installs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }

    fn asks(&self) -> Asks {
        Asks::in_file(Some(self.0.join("trusted-plugins.json")))
    }

    fn installs(&self) -> Installs {
        Installs::in_folder(Some(self.0.join("plugins")))
    }

    /// The source of the plugin `notes`, whose program answers with a file of its folder.
    fn source(&self, version: &str, more: &str) -> String {
        let dir = self.0.join("source");
        std::fs::create_dir_all(&dir).unwrap();
        let program = if cfg!(windows) { r#"["cmd", "/C", "type describe.json"]"# } else { r#"["cat", "describe.json"]"# };
        std::fs::write(dir.join("plugin.json"), format!(r#"{{ "id": "notes", "name": "Notes", "version": "{version}"{more}, "run": {program} }}"#)).unwrap();
        std::fs::write(dir.join("describe.json"), "{}").unwrap();
        dir.display().to_string()
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Does `step` and waits for its answer, with a yes to the question whether the plugin may start; whether the plugins changed.
fn step(tmp: &Temp, st: &mut Installs, plugins: &mut Plugins, step: Step) -> bool {
    let mut asks = tmp.asks();
    let mut changed = unanswered(st, plugins, &mut asks, step);
    if let Some(held) = asks.asked(plugins).cloned() {
        changed |= asks.answer(&held, true, plugins);
    }
    changed
}

/// Does `step` and answers nothing.
fn unanswered(st: &mut Installs, plugins: &mut Plugins, asks: &mut Asks, step: Step) -> bool {
    let mut changed = st.start(step, plugins, asks, &egui::Context::default());
    let start = std::time::Instant::now();
    while st.busy() {
        assert!(start.elapsed() < std::time::Duration::from_secs(60), "the step does not end");
        changed |= st.finish(plugins, asks);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    changed
}

/// The texts the pane draws.
fn drawn(st: &mut Installs, plugins: &Plugins) -> String {
    let ctx = egui::Context::default();
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))), ..Default::default() };
    let mut full = ctx.run_ui(input, |ui| _ = installed_plugins(ui, st, plugins));
    let texts: Vec<String> = std::mem::take(&mut full.shapes).into_iter().filter_map(|s| if let egui::Shape::Text(t) = s.shape { Some(t.galley.text().to_string()) } else { None }).collect();
    full.drop_without_applying_deltas();
    texts.join("\n")
}

fn version(plugins: &Plugins) -> Option<(&str, bool)> {
    plugins.list().iter().find(|l| l.info.id == "notes").map(|l| (l.info.version.as_str(), l.enabled))
}

#[test]
fn a_plugin_is_installed_loaded_updated_and_uninstalled_in_the_pane() {
    let tmp = Temp::new("steps");
    let (mut st, mut plugins) = (tmp.installs(), Plugins::default());
    st.source = format!("  {} ", tmp.source("1.0", ""));
    assert!(!step(&tmp, &mut st, &mut plugins, Step::Install));
    assert!(matches!(st.message(), Some(Ok(_))), "{:?}", st.message());
    assert!(st.source.is_empty() && version(&plugins).is_none(), "installing starts nothing of the plugin");
    let out = drawn(&mut st, &plugins);
    assert!(out.contains("notes") && out.contains("1.0") && out.contains(tr("Load plugin")), "{out}");

    assert!(step(&tmp, &mut st, &mut plugins, Step::Load("notes".into())), "{:?}", st.message());
    assert_eq!(version(&plugins), Some(("1.0", true)));
    assert!(!drawn(&mut st, &plugins).contains(tr("Load plugin")));

    step(&tmp, &mut st, &mut plugins, Step::Check);
    assert_eq!(st.message(), Some(&Ok(tr("All installed plugins are up to date").to_string())));
    tmp.source("1.1", "");
    step(&tmp, &mut st, &mut plugins, Step::Check);
    assert!(drawn(&mut st, &plugins).contains(&tr_fmt!("Update to {}", "1.1")));

    plugins.set_enabled("notes", false);
    assert!(step(&tmp, &mut st, &mut plugins, Step::Update("notes".into())), "{:?}", st.message());
    assert_eq!(version(&plugins), Some(("1.1", false)), "the new version runs, switched off as before");
    let out = drawn(&mut st, &plugins);
    assert!(out.contains("1.1") && !out.contains(&tr_fmt!("Update to {}", "1.1")), "{out}");

    assert!(step(&tmp, &mut st, &mut plugins, Step::Uninstall("notes".into())));
    assert_eq!(version(&plugins), None);
    assert!(!tmp.0.join("plugins").join("notes").exists());
    let out = drawn(&mut st, &plugins);
    assert!(!out.contains(tr("Check for updates")), "no plugin is left: {out}");
}

#[test]
fn a_refused_update_leaves_the_loaded_plugin_and_names_the_range() {
    let tmp = Temp::new("range");
    let (mut st, mut plugins) = (tmp.installs(), Plugins::default());
    st.source = tmp.source("1.0", "");
    step(&tmp, &mut st, &mut plugins, Step::Install);
    step(&tmp, &mut st, &mut plugins, Step::Load("notes".into()));
    let future = openecraft_api::API_VERSION + 1;
    tmp.source("2.0", &format!(r#", "api": {future}, "api_max": {future}"#));
    assert!(!step(&tmp, &mut st, &mut plugins, Step::Update("notes".into())));
    assert!(matches!(st.message(), Some(Err(e)) if e.contains(&future.to_string())), "{:?}", st.message());
    assert_eq!(version(&plugins), Some(("1.0", true)));
}

#[test]
fn an_installed_plugin_that_cannot_load_says_why_until_it_is_uninstalled() {
    let tmp = Temp::new("error");
    let (mut st, mut plugins) = (tmp.installs(), Plugins::default());
    st.source = tmp.source("1.0", "");
    step(&tmp, &mut st, &mut plugins, Step::Install);
    // As after an update of OpENECraft to a version outside the range of the plugin.
    let manifest = Path::new(&tmp.0).join("plugins").join("notes").join("plugin.json");
    let text = std::fs::read_to_string(&manifest).unwrap().replace(r#""version""#, r#""api": 99, "version""#);
    std::fs::write(&manifest, text).unwrap();
    plugins.load_dir(&tmp.0.join("plugins"), &openecraft_plugin_trust::Trust::signatures_only());
    assert_eq!(plugins.errors.len(), 1);
    st = tmp.installs();
    let out = drawn(&mut st, &plugins);
    assert!(out.contains(&plugins.errors[0]) && !out.contains(tr("Load plugin")), "{out}");
    step(&tmp, &mut st, &mut plugins, Step::Uninstall("notes".into()));
    assert!(plugins.errors.is_empty(), "{:?}", plugins.errors);
}

#[test]
fn a_browser_without_a_folder_shows_no_installed_plugins() {
    let plugins = Plugins::default();
    assert_eq!(drawn(&mut Installs::in_folder(None), &plugins), "");
}

#[test]
fn an_update_of_a_plugin_not_trusted_asks_at_once() {
    let tmp = Temp::new("held");
    let (mut st, mut plugins, mut asks) = (tmp.installs(), Plugins::default(), tmp.asks());
    st.source = tmp.source("1.0", "");
    unanswered(&mut st, &mut plugins, &mut asks, Step::Install);
    assert!(!unanswered(&mut st, &mut plugins, &mut asks, Step::Load("notes".into())));
    let held = asks.asked(&plugins).cloned().expect("asked");
    assert_eq!(st.source_of(&held.plugin.dir), Some(tmp.source("1.0", "")));
    asks.answer(&held, false, &mut plugins);
    assert!(asks.asked(&plugins).is_none());
    // Load plugin asks also after a no.
    unanswered(&mut st, &mut plugins, &mut asks, Step::Load("notes".into()));
    let held = asks.asked(&plugins).cloned().expect("asked again");
    asks.answer(&held, false, &mut plugins);

    tmp.source("1.1", "");
    assert!(!unanswered(&mut st, &mut plugins, &mut asks, Step::Update("notes".into())), "{:?}", st.message());
    let held = asks.asked(&plugins).cloned().expect("the new version asks");
    assert_eq!(held.plugin.info.version, "1.1");
    assert!(asks.answer(&held, true, &mut plugins));
    assert_eq!(version(&plugins), Some(("1.1", true)));
}
