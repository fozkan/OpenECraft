//! Runs a pane in a test without the window: frames of its own, clicks on its texts.

use super::commands_ui::CommandState;
use super::properties_panel::{PropTab, PropertiesOut, PropertiesState, SEVERAL_COMMANDS};
use crate::editor::Editor;
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::model::Project;
use openecraft_core::parts::PartsDb;

/// What the window holds for the Properties pane.
pub struct PropertiesKit {
    pub session: Session,
    pub plugins: Plugins,
    pub parts_db: PartsDb,
    pub macro_lib: openecraft_core::macros::MacroLibrary,
    pub editor: Editor,
    pub tab: PropTab,
    pub grids: super::properties_ui::PropertiesUi,
    pub mounting_defaults: openecraft_core::model::MountingDefaults,
    pub model_defaults: openecraft_core::model::MountingDefaults,
}

impl PropertiesKit {
    /// The project `prj` with its page `page` shown, analysed as the window has it.
    pub fn new(prj: Project, page: usize) -> PropertiesKit {
        let mut session = Session::new(prj, None);
        session.page = page;
        let plugins = Plugins::new(Vec::<String>::new());
        session.wait_opened(&plugins);
        session.refresh(&plugins, false);
        PropertiesKit { session, plugins, parts_db: PartsDb::default(), macro_lib: Default::default(), editor: Editor::default(), tab: PropTab::Device, grids: Default::default(), mounting_defaults: Default::default(), model_defaults: Default::default() }
    }

    pub fn state(&mut self) -> PropertiesState<'_> {
        PropertiesState {
            session: &mut self.session,
            plugins: &self.plugins,
            parts_db: &self.parts_db,
            macro_lib: &self.macro_lib,
            editor: &mut self.editor,
            tab: &mut self.tab,
            grids: &mut self.grids,
            project: 0,
            tab_step: None,
            limits: Default::default(),
            outside: None,
            mounting_defaults: &self.mounting_defaults,
            model_defaults: &self.model_defaults,
            editable: true,
            view_only: false,
            commands: SEVERAL_COMMANDS.map(|cmd| CommandState { cmd, enabled: true, on: false, refusal: None }).into(),
            asked: PropertiesOut::default(),
        }
    }

    /// Ends the gesture: what is open must become one undo step, which undo takes back exactly.
    pub fn one_step(&mut self) {
        assert!(self.session.has_open_ops(), "an edit is open");
        let (rev, changed) = (self.session.history.rev, Project::clone(&self.session.prj));
        self.session.commit(true);
        assert_eq!(self.session.history.rev, rev + 1, "one undo step");
        self.session.undo();
        assert_ne!(*self.session.prj, changed);
        self.session.redo();
        assert_eq!(*self.session.prj, changed);
    }
}

/// One frame of `ctx`: what `draw` returns and the texts drawn with their places.
pub fn frame<R>(ctx: &egui::Context, events: Vec<egui::Event>, draw: &mut dyn FnMut(&mut egui::Ui) -> R) -> (R, Vec<(String, egui::Rect)>) {
    frame_of(ctx, egui::vec2(900.0, 900.0), events, draw)
}

/// [`frame`] on a screen of the size `screen`: what lies beyond it is not drawn.
pub fn frame_of<R>(ctx: &egui::Context, screen: egui::Vec2, events: Vec<egui::Event>, draw: &mut dyn FnMut(&mut egui::Ui) -> R) -> (R, Vec<(String, egui::Rect)>) {
    let mut out = None;
    // Two clicks one after the other are no double click.
    let time = Some(ctx.input(|i| i.time) + 0.2);
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen)), events, time, ..Default::default() };
    let egui::FullOutput { shapes, mut textures_delta, .. } = ctx.run_ui(input, |ui| out = Some(draw(ui)));
    textures_delta.clear();
    let mut texts = Vec::new();
    for clipped in &shapes {
        texts_of(&clipped.shape, &mut texts);
    }
    (out.expect("drawn"), texts)
}

fn texts_of(shape: &egui::Shape, texts: &mut Vec<(String, egui::Rect)>) {
    match shape {
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| texts_of(s, texts)),
        egui::Shape::Text(t) => texts.push((t.galley.text().to_string(), t.visual_bounding_rect())),
        _ => {}
    }
}

/// Clicks the first text that contains `text` with the keys `modifiers` held: what the frame of the release returns.
pub fn click<R>(ctx: &egui::Context, text: &str, modifiers: egui::Modifiers, draw: &mut dyn FnMut(&mut egui::Ui) -> R) -> R {
    click_nth(ctx, text, 0, egui::PointerButton::Primary, modifiers, draw)
}

/// [`click`] with a button on the text `n` (from 0) of those that contain `text`.
pub fn click_nth<R>(ctx: &egui::Context, text: &str, n: usize, button: egui::PointerButton, modifiers: egui::Modifiers, draw: &mut dyn FnMut(&mut egui::Ui) -> R) -> R {
    frame(ctx, Vec::new(), draw);
    let (_, texts) = frame(ctx, Vec::new(), draw);
    let pos = texts.iter().filter(|(t, _)| t.contains(text)).nth(n).unwrap_or_else(|| panic!("{text} is not among {:?}", texts.iter().map(|(t, _)| t).collect::<Vec<_>>())).1.center();
    let event = |pressed| egui::Event::PointerButton { pos, button, pressed, modifiers };
    frame(ctx, vec![egui::Event::PointerMoved(pos), egui::Event::ModifiersChanged(modifiers)], draw);
    frame(ctx, vec![event(true)], draw);
    frame(ctx, vec![event(false)], draw).0
}

/// Clicks the icon button whose name begins with `label`: what the frame of the release returns.
pub fn click_icon<R>(ctx: &egui::Context, label: &str, draw: &mut dyn FnMut(&mut egui::Ui) -> R) -> R {
    ctx.enable_accesskit();
    frame(ctx, Vec::new(), draw);
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 900.0))), ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| _ = draw(ui));
    out.textures_delta.clear();
    let nodes = out.platform_output.accesskit_update.iter().flat_map(|u| u.nodes.iter());
    let at = nodes.filter(|(_, n)| n.label().is_some_and(|l| l.starts_with(label))).find_map(|(_, n)| n.bounds()).unwrap_or_else(|| panic!("no button {label}"));
    let pos = egui::pos2(((at.x0 + at.x1) / 2.0) as f32, ((at.y0 + at.y1) / 2.0) as f32);
    let event = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    frame(ctx, vec![egui::Event::PointerMoved(pos)], draw);
    frame(ctx, vec![event(true)], draw);
    frame(ctx, vec![event(false)], draw).0
}
