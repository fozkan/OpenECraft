//! OpenECraft – an open source electrical CAE editor (schematics, device tags,
//! cross references, reports) inspired by EPLAN Electric P8.
//!
//! Runs natively on Windows, Linux and macOS and in the browser (WebAssembly).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg_attr(not(test), warn(clippy::too_many_lines))]

mod app;
#[cfg(test)]
mod conventions;
#[cfg(test)]
mod glyphs;

use openecraft_canvas::{editor, jobs, panel_ui};
use openecraft_session::session;
use openecraft_panes::{io, mounting_ui, wiring_ui, parts_ui, insert_center, plugin_commands, frame_stats, recent, stored, vault, assistant, updater, autosave, parts_folders, browser_projects, shutdown};
use openecraft_remote::{remote, startup, server_save};
use openecraft_shell::{commands, dock, gestures, monitors, page_views, pane_windows, projects, ribbon, shortcuts, style, workspaces};

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    env_logger::init();
    io::install_computer();
    io::install_ids();
    openecraft_client::pins::install();
    io::install_settings();
    // `--system-title-bar` keeps the title bar of the system from the start and turns its
    // setting on: for graphics drivers that draw the window shifted without it (#339).
    let system_title_bar = std::env::args().any(|a| a == "--system-title-bar");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("OpenECraft")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([800.0, 500.0])
            // The quick access row is the title bar (`app/window_frame_ui.rs`).
            .with_decorations(!openecraft_ui::io::OWN_TITLE_BAR || system_title_bar)
            .with_icon(icon()),
        ..Default::default()
    };
    // `--wiring` opens the wiring assistant (touch screens in the workshop), another
    // argument is a project file to open (file association of the installer) or a share
    // link (`…#project=…`, `openecraft_core::share`).
    let wiring = std::env::args().any(|a| a == "--wiring");
    let argument = std::env::args().skip(1).find(|a| !a.starts_with("--"));
    let shared = argument.as_deref().and_then(openecraft_core::share::code_of).map(String::from);
    // Kept absolute: the next start may run in another folder (Reopen last project).
    let file = argument.filter(|_| shared.is_none()).map(|f| std::path::absolute(&f).map_or(f, |p| p.display().to_string()));
    // A server project of a link (`#server=…&open=…`) is opened by the web editor only.
    openecraft_ui::io::run_window("OpenECraft", eframe::storage_dir("OpenECraft"), || {
        eframe::run_native(
            "OpenECraft",
            options,
            Box::new(move |cc| {
                openecraft_ui::io::dialogs_over(cc);
                app::App::write_caches_beside(&cc.egui_ctx);
                Ok(started(cc, None, wiring, system_title_bar, file, shared.as_deref()))
            }),
        )
    })
}

/// The editor with what its start opens. It is large: on the heap before the first step, so that the steps
/// do not copy it on the stack of the main thread (`build.rs`).
fn started(cc: &eframe::CreationContext<'_>, link: Option<Result<startup::ServerProject, String>>, wiring: bool, system_title_bar: bool, file: Option<String>, shared: Option<&str>) -> Box<app::App> {
    let mut app = Box::new(app::App::new(cc));
    app.link(&cc.egui_ctx, link);
    app.start(wiring, system_title_bar, file);
    app.open_shared(&cc.egui_ctx, shared);
    app.open_workspace_of_command_line(&cc.egui_ctx);
    app
}

/// Window and taskbar icon (`assets/icon.png`, generated with `installer/icon.py`).
#[cfg(not(target_arch = "wasm32"))]
fn icon() -> egui::IconData {
    let img = image::load_from_memory(include_bytes!("../../assets/icon.png")).expect("bundled icon").into_rgba8();
    egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() }
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast;
    eframe::WebLogger::init(log::LevelFilter::Info).ok();
    io::install_computer();
    io::install_ids();
    io::install_settings();
    openecraft_ui::io::send_site_cookies();
    // The language chosen before (as `App` stores it), otherwise the one of the browser.
    let stored = web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(openecraft_ui::language::STORAGE_KEY).ok().flatten())
        .and_then(|code| openecraft_i18n::Lang::from_code(code.trim_matches('"')));
    let browser = || web_sys::window().and_then(|w| w.navigator().language()).and_then(|code| openecraft_i18n::Lang::from_code(&code));
    if let Some(lang) = stored.or_else(browser) {
        openecraft_i18n::set_lang(lang);
    }
    // The worker of the page (`worker.js`) has no window: it only searches routings and
    // runs jobs (`run_job`).
    let Some(window) = web_sys::window() else { return };
    // `…/#wiring` opens the wiring assistant (tablets in the workshop), `…/#project=…`
    // the project of a share link, `…/#server=…&open=…` a project of a project server
    // (`openecraft_core::share`); a server project wins over a share code beside it.
    let hash = window.location().hash().unwrap_or_default();
    let wiring = hash.split(['#', '&']).any(|part| part == "wiring");
    let origin = window.location().origin().unwrap_or_default();
    let linked = openecraft_core::share::server_project_of(&hash)
        .map(|(server, name)| openecraft_core::share::server_address(&server, &origin).map(|url| startup::ServerProject { url, name }));
    let shared = openecraft_core::share::code_of(&hash).map(String::from).filter(|_| !matches!(linked, Some(Ok(_))));
    wasm_bindgen_futures::spawn_local(async move {
        let document = window.document().expect("no document");
        let canvas = document
            .get_element_by_id("openecraft_canvas")
            .expect("canvas missing")
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .expect("not a canvas");
        // The texts of the language before anything is shown or generated in it.
        openecraft_ui::io::fetch_language(openecraft_i18n::chosen_lang()).await;
        let result = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(move |cc| {
                    app::App::write_caches_beside(&cc.egui_ctx);
                    Ok(started(cc, linked, wiring, false, None, shared.as_deref()))
                }),
            )
            .await;
        if let Some(loading) = document.get_element_by_id("loading") {
            match result {
                Ok(()) => loading.remove(),
                Err(e) => {
                    loading.set_inner_html("<p>OpenECraft failed to start. See the browser console for details.</p>");
                    panic!("Failed to start eframe: {e:?}");
                }
            }
        }
    });
}

/// The 3D routing of a project in a language (`openecraft_session::session::search_routing`):
/// called in the worker of the page (`worker.js`), a second instance of this module.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn search_routing(project: &str, lang: &str, prebuilt: &str) -> Result<String, wasm_bindgen::JsValue> {
    openecraft_session::session::search_routing(project, lang, prebuilt).map_err(|e| wasm_bindgen::JsValue::from_str(&e))
}

/// Runs a job of a named kind (`openecraft_session::worker::KINDS`: the checks of the
/// project) on its input: called in the worker of the page (`worker.js`).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn run_job(kind: &str, input: &str) -> Result<String, wasm_bindgen::JsValue> {
    openecraft_session::worker::run(kind, input).map_err(|e| wasm_bindgen::JsValue::from_str(&e))
}

/// Whether this instance has the texts of a language (`worker.js` fetches the
/// catalog of one it lacks: `i18n/<code>.tsv`).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn language_loaded(lang: &str) -> bool {
    openecraft_i18n::Lang::from_code(lang).is_none_or(openecraft_i18n::loaded)
}

/// Hands this instance the catalog of a language (`worker.js`).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn install_language(lang: &str, catalog: String) {
    if let Some(lang) = openecraft_i18n::Lang::from_code(lang) {
        openecraft_i18n::install(lang, catalog);
    }
}

/// The check job of the editor on a generated project, for the measurement in a browser
/// (`openecraft/jobs-test.js`, roadmap 1.6): the input written on the page's thread as
/// after an edit, the job run and cancelled by the editor's [`openecraft_ui::io::JobWorker`].
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub struct JobProbe {
    worker: openecraft_ui::io::JobWorker,
    prj: openecraft_core::model::Project,
    input: String,
    job: u64,
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
impl JobProbe {
    /// A benchmark project of `pages` pages (`sample::bench_project`).
    #[wasm_bindgen::prelude::wasm_bindgen(constructor)]
    pub fn new(pages: usize) -> Result<JobProbe, wasm_bindgen::JsValue> {
        let worker = openecraft_ui::io::JobWorker::new(&egui::Context::default()).ok_or("no worker")?;
        let prj = openecraft_core::sample::bench_project(pages, openecraft_core::sample::BENCH_SEED);
        Ok(JobProbe { worker, prj, input: String::new(), job: 0 })
    }

    /// Writes the input of the check job as the editor does after an edit; its length.
    pub fn write_input(&mut self) -> Result<usize, wasm_bindgen::JsValue> {
        let plugins = openecraft_session::worker::plugins(Some(openecraft_ui::io::today));
        let queries = openecraft_core::analysis::QueryDb::default();
        self.input = openecraft_session::worker::check_input(&self.prj, &plugins, &queries, openecraft_i18n::Lang::En)?;
        Ok(self.input.len())
    }

    /// Sends the check job to the worker.
    pub fn start(&mut self) {
        self.job += 1;
        self.worker.run(self.job, openecraft_session::worker::CHECK, "en", &self.input, false);
    }

    /// The number of issues the job found once it answered, none before; an error if the
    /// worker could not start or stopped.
    pub fn answer(&mut self) -> Result<Option<usize>, wasm_bindgen::JsValue> {
        match self.worker.take(self.job) {
            None if self.worker.failed() => Err("the worker stopped".into()),
            None => Ok(None),
            Some(answer) => Ok(Some(openecraft_session::worker::read_issues(&answer?)?.len())),
        }
    }

    /// Cancel of the status bar: stops the worker with the job it runs.
    pub fn cancel(&mut self) {
        self.worker.cancel();
    }

    /// The job is running or answered (false once cancelled).
    pub fn checking(&self) -> bool {
        self.worker.knows(self.job)
    }
}
