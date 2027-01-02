use openecraft_ui::icons::{self, Icon};
use openecraft_i18n::{tr, tr_fmt};
use super::App;
use crate::dock::{Pane, ToolPane};
use crate::editor::Tool;
use crate::io::Purpose;
use openecraft_core::collab::kept_boxes;
use openecraft_panes::app::replace_symbol::Outside;
use openecraft_core::macro_boxes;
use openecraft_panes::app::insert_center_ui::{insert_center_step, Done, Step as InsertStep};
use openecraft_core::macro_class::MacroClassExt;
use openecraft_core::macros::{self, Macro, MacroExt, MacroKind};
use openecraft_core::properties::PropDef;
use openecraft_core::marking::{self, WireText};
use openecraft_core::parts;
pub(crate) use openecraft_panes::app::engineering::*;
use openecraft_panes::app::engineering::steps::{self, Open, Step};

mod representations;

impl App {
    /// Opens the save dialog for the selection (window macro) or the page (page macro), with pages marked in the page
    /// list for all of them.
    pub(super) fn save_as_macro(&mut self, ctx: &egui::Context, whole_page: bool) {
        let items = self.editor.items(&self.session.prj, self.session.page);
        let m = if whole_page {
            let mut pages = self.chosen_pages();
            if pages.is_empty() {
                pages.push(self.session.page);
            }
            macros::capture_pages(&self.session.prj, &pages, &self.session.prj.pages[pages[0]].description)
        } else {
            macros::capture(&self.session.prj, self.session.page, Some(&items), "")
        };
        let mut m = match m {
            Ok(m) => m,
            Err(e) => {
                self.notify_warning(ctx, e);
                return;
            }
        };
        m.data.source_project.clone_from(&self.session.prj.info.name);
        self.editor.macro_handle = None;
        self.eng.saving = Some(m);
        self.eng.saving_variant.clear();
        self.eng.saving_drawing = false;
    }

    /// Opens the save dialog for the macro of a drawing file.
    pub(super) fn save_drawing_macro(&mut self, m: Macro) {
        // The click awaited for another macro would hide the dialog.
        if self.editor.tool == Tool::MacroHandle {
            self.editor.set_tool(Tool::Select);
        }
        self.editor.macro_handle = None;
        self.eng.saving = Some(m);
        self.eng.saving_variant.clear();
        self.eng.saving_drawing = true;
    }

    /// Generates the macros of the macro project into the library (roadmap 4.3).
    pub(super) fn generate_macros(&mut self, ctx: &egui::Context) {
        let msg = match macro_boxes::generate(&self.session.prj) {
            Ok(lib) => tr_fmt!("{} macros generated into the library", self.macro_lib.merge(lib)),
            Err(e) => e,
        };
        self.notify(ctx, msg);
    }

    /// Inserts the macro when the question about its property definitions is answered (`accept`: yes).
    pub(super) fn insert_macro_now(&mut self, ctx: &egui::Context, m: Macro, accept: bool) {
        if m.is_page() {
            let page = self.session.page;
            match insert_center_step(&mut self.session, InsertStep::InsertPage(page, m.clone(), self.eng.macro_values.clone(), accept)) {
                Ok(Done::Page(at)) => self.macro_page_inserted(ctx, &m, at),
                Ok(_) => {}
                Err(e) => self.notify_warning(ctx, e),
            }
        } else if accept {
            match insert_center_step(&mut self.session, InsertStep::TakeProperties(m.clone())) {
                Ok(_) => self.window_macro_ready(ctx, m),
                Err(e) => self.notify_warning(ctx, e),
            }
        } else {
            self.window_macro_ready(ctx, m);
        }
    }

    /// Inserts the macro `i` of the library, or the one the standards of the project have under its name, with the
    /// values typed in the list; the question about its property definitions keeps them.
    fn insert_listed_macro(&mut self, ctx: &egui::Context, i: usize) {
        let listed = &self.macro_lib.macros[i];
        let m = macros::find(&self.session.prj, &self.macro_lib, &listed.name).unwrap_or(listed);
        // That of a standard may lack the variant chosen in the list.
        let picked = macros::MacroLibrary { macros: vec![m.clone()], ..Default::default() }.pick(None, &self.eng.macro_variant);
        let m = match picked {
            Ok(m) => m,
            Err(e) => {
                self.notify_warning(ctx, e);
                return;
            }
        };
        let page = self.session.page;
        match insert_center_step(&mut self.session, InsertStep::Macro(page, m.clone(), self.eng.macro_values.clone())) {
            Ok(Done::Missing(missing)) => self.eng.accepting = Some((m, missing)),
            Ok(Done::Page(at)) => self.macro_page_inserted(ctx, &m, at),
            Ok(_) => self.window_macro_ready(ctx, m),
            Err(e) => self.notify_warning(ctx, e),
        }
    }

    fn macro_page_inserted(&mut self, ctx: &egui::Context, m: &Macro, at: usize) {
        self.goto_page(at, 0);
        let page = &self.session.prj.pages[at].name;
        let text = match m.pages.len() {
            0 => tr_fmt!("Macro {} inserted as page {}", m.name, page),
            n => tr_fmt!("Macro {} inserted as {} pages, the first is {}", m.name, n + 1, page),
        };
        self.notify(ctx, text);
    }

    fn window_macro_ready(&mut self, ctx: &egui::Context, m: Macro) {
        if self.place_on_mounting(ctx, &m, &self.eng.macro_values.clone()) {
            return;
        }
        let m = match self.session.prj.pages.get(self.session.page) {
            Some(page) => m.for_page(page),
            None => m,
        };
        match m.placed(&self.session.prj, &self.eng.macro_values) {
            Ok(placed) => self.editor.insert = Some(placed.clip),
            Err(e) => {
                self.notify_warning(ctx, e);
                return;
            }
        }
        self.editor.insert_macro = Some((m, self.eng.macro_values.clone()));
        self.editor.set_tool(Tool::Insert);
        self.set_workspace(super::Workspace::Schematic);
    }

    /// Opens the question about the missing definitions of a macro that is to be
    /// inserted with `values`; the macro list shows it, so they are not taken for those of another macro.
    pub(super) fn ask_macro_properties(&mut self, m: Macro, missing: Vec<PropDef>, values: std::collections::BTreeMap<String, String>) {
        self.eng.macro_sel = Some(m.name.clone());
        self.eng.macro_variant.clear();
        self.eng.macro_values = values;
        self.eng.accepting = Some((m, missing));
    }

    /// Asks whether the property definitions a macro brings along are taken over.
    pub(super) fn macro_properties_dialog(&mut self, ctx: &egui::Context) {
        let Some((m, missing)) = &self.eng.accepting else { return };
        let (mut yes, mut no, mut cancel) = (false, false, false);
        let (window, esc) = self.dialogs.window(ctx, tr("Property definitions of the macro"), "macro_properties", None);
        window.resizable(false).show(ctx, |ui| {
            ui.label(tr_fmt!("The macro {} uses {} property definitions the project does not have:", m.name, missing.len()));
            for d in missing {
                ui.label(format!("{} ({})", d.name, d.key));
            }
            ui.weak(tr("Without them the values stay in the project but the properties are not defined. The setting is under Settings > Further project settings."));
            ui.horizontal(|ui| {
                yes = ui.button(tr("Take over")).clicked();
                no = ui.button(tr("Insert without")).clicked();
                cancel = ui.button(tr("Cancel")).clicked();
            });
        });
        if yes || no || cancel || esc {
            let Some((m, _)) = self.eng.accepting.take() else { return };
            if cancel || esc {
                return;
            }
            self.insert_macro_now(ctx, m, yes);
        }
    }

    pub(super) fn save_macro_dialog(&mut self, ctx: &egui::Context) {
        let Some(m) = &mut self.eng.saving else { return };
        // The page waits for the click that sets the handle.
        if self.editor.tool == Tool::MacroHandle {
            return;
        }
        if let Some(handle) = self.editor.macro_handle.take() {
            m.clip.anchor = Some(handle);
        }
        let (mut save, mut cancel, mut pick) = (false, false, false);
        let (window, esc) = self.dialogs.window(ctx, tr("Save as macro"), "save_macro", None);
        window.resizable(false).show(ctx, |ui| {
            ui.label(match m.kind {
                MacroKind::Window => tr_fmt!("Selection: {}", m.summary()),
                MacroKind::Page => tr_fmt!("Whole page: {}", m.summary()),
                MacroKind::Pages => m.summary(),
            });
            egui::Grid::new("savemacro").num_columns(2).show(ui, |ui| {
                ui.label(tr("Name"));
                ui.text_edit_singleline(&mut m.name);
                ui.end_row();
                ui.label(tr("Category"));
                ui.add(egui::TextEdit::singleline(&mut m.category).hint_text(tr("e.g. Motors / Star-delta")));
                ui.end_row();
                ui.label(tr("Variant"));
                ui.add(egui::TextEdit::singleline(&mut self.eng.saving_variant).hint_text(macros::FIRST_VARIANT).desired_width(60.0))
                    .on_hover_text(tr("Another variant of an existing macro with this name (e.g. B), chosen when inserting"));
                ui.end_row();
                data_fields(ui, &mut m.data, &mut m.description);
                if m.kind == MacroKind::Window {
                    ui.label(tr("Insertion handle"));
                    ui.horizontal(|ui| {
                        // A drawing file is on no page to click into.
                        if self.eng.saving_drawing {
                            let at = m.clip.anchor.get_or_insert_default();
                            for (axis, value) in [("x ", &mut at.x), ("y ", &mut at.y)] {
                                ui.add(egui::DragValue::new(value).range(-1e6..=1e6).clamp_existing_to_range(false).speed(0.5).max_decimals(2).prefix(axis).suffix(" mm"))
                                    .on_hover_text(tr("The point of the drawing the macro hangs on the cursor by when it is inserted, from its top left corner"));
                            }
                            return;
                        }
                        match m.clip.anchor {
                            Some(at) => ui.label(tr_fmt!("x {} mm, y {} mm", format!("{:.2}", at.x), format!("{:.2}", at.y))),
                            None => ui.weak(tr("Top left corner")),
                        };
                        pick = ui.button(tr("Set by a click")).on_hover_text(tr("The point of the page the macro hangs on the cursor by when it is inserted")).clicked();
                        if m.clip.anchor.is_some() && ui.button(tr("Reset")).clicked() {
                            m.clip.anchor = None;
                        }
                    });
                    ui.end_row();
                }
            });
            ui.weak(tr("Placeholders like {MOTOR} in tags, texts and function texts are filled in when inserting."));
            ui.horizontal(|ui| {
                save = ui.add_enabled_ui(!m.name.trim().is_empty(), |ui| icons::text_button(ui, Icon::Save, tr("Save"))).inner.clicked();
                cancel = ui.button(tr("Cancel")).clicked();
            });
        });
        if pick {
            self.set_tool(Tool::MacroHandle);
        }
        if save {
            let mut m = self.eng.saving.take().unwrap();
            let variant = self.eng.saving_variant.trim().to_string();
            let name = m.name.clone();
            let existed = self.macro_lib.get(&name).is_some();
            let data = std::mem::take(&mut m.data);
            let replaced = self.macro_lib.upsert_variant(m, &variant);
            // They are of the macro, not of the variant: what is left empty stays.
            if let Some(saved) = self.macro_lib.macros.iter_mut().find(|m| m.name == name) {
                let was = std::mem::replace(&mut saved.data, data);
                saved.data.fill(was);
            }
            self.eng.macro_sel = Some(name.clone());
            self.eng.macro_variant = variant.clone();
            let msg = match (existed, replaced) {
                (false, _) => tr_fmt!("Macro {} saved", name),
                (true, true) => tr_fmt!("Variant {} of macro {} replaced", if variant.is_empty() { macros::FIRST_VARIANT } else { &variant }, name),
                (true, false) => tr_fmt!("Variant {} of macro {} saved", variant, name),
            };
            self.notify(ctx, msg);
            self.eng.show_macros = true;
        }
        if cancel || esc {
            self.eng.saving = None;
        }
    }

    /// Does what the Macros pane asked.
    pub(super) fn macros_asked(&mut self, ctx: &egui::Context, out: MacrosOut) {
        out.refused.into_iter().for_each(|e| self.notify_warning(ctx, e));
        if let Some(whole_page) = out.save {
            self.save_as_macro(ctx, whole_page);
        }
        if let Some((i, key)) = out.take {
            self.add_macro_representation(ctx, i, key);
        }
        match out.action {
            Some(MacroAction::Insert(i)) => self.insert_listed_macro(ctx, i),
            Some(MacroAction::UpdateBoxes { name, scheme }) => {
                let sections = self.sections();
                let (boxes, outside) = kept_boxes(&self.session.prj, &self.macro_lib, macro_boxes::Choice { name: name.as_deref(), scheme: scheme.as_ref() }, &sections);
                let held = self.pages_held_by_others().into_iter().chain(boxes).collect();
                self.engineering_step(ctx, Step::UpdateBoxes { name, scheme, held, outside: outside.map(|(count, why)| Outside { count, why }) });
            }
            Some(MacroAction::EditScheme(name)) => {
                self.schemes_ui.show(&self.session.prj, openecraft_core::model::macro_box::UPDATE_SCHEME, &name);
                self.show_pane(Pane::Tool(ToolPane::Schemes));
            }
            Some(MacroAction::GotoBox(pi, id)) => {
                if pi != self.session.page {
                    self.goto_page(pi, 0);
                }
                if let Some(b) = self.session.prj.pages[pi].macro_boxes.iter().find(|b| b.id == id) {
                    self.editor.selection = macro_boxes::live_items(&self.session.prj.pages[pi], b);
                }
            }
            Some(MacroAction::SaveBox(at)) => self.engineering_step(ctx, Step::SaveBox(at)),
            Some(MacroAction::BoxItems { id, release }) => {
                let ids: Vec<u64> = self.editor.selection.iter().copied().collect();
                self.named_step(ctx, "set_macro_box_items", serde_json::json!({ "macro_box": id, if release { "release" } else { "add" }: ids }));
            }
            Some(MacroAction::BoxData { id, data, description }) => {
                let args = serde_json::json!({ "macro_box": id, "version": data.version, "source_project": data.source_project, "reference": data.reference, "description": description });
                // Refused, as on a released page, the form keeps what was typed.
                if self.named_step(ctx, "set_macro_box_data", args).is_some() {
                    self.eng.box_data = None;
                }
            }
            Some(MacroAction::RemoveBox(at)) => self.engineering_step(ctx, Step::RemoveBox(at)),
            Some(MacroAction::Export) => {
                let json = serde_json::to_string_pretty(&self.macro_lib).unwrap_or_default();
                self.export(ctx, "macros.json".into(), ("JSON", "json"), json);
            }
            Some(MacroAction::Import) => self.io.open(ctx, Purpose::Macros),
            None => {}
        }
    }

    /// Runs the click `step` of an engineering pane as one undo step and shows its message, or why it was refused.
    pub(super) fn engineering_step(&mut self, ctx: &egui::Context, step: Step) {
        match steps::engineering_step(&mut self.session, &self.plugins, &self.parts_db, &mut self.macro_lib, step) {
            Ok(Some(msg)) => self.notify(ctx, msg),
            Ok(None) => {}
            Err(e) => self.notify_error(ctx, e),
        }
    }

    /// Makes what was typed or dragged in an engineering pane an edit that stays open; shows why it was refused.
    fn engineering_open(&mut self, ctx: &egui::Context, open: Open) {
        if let Err(e) = steps::open_edit(&mut self.session, open) {
            self.notify_error(ctx, e);
        }
    }

    /// Runs the command `name` as one undo step and shows its error, also
    /// that it is missing when its plugin is switched off.
    /// New terminal strip: the tag, checked while it is typed.
    pub(super) fn new_strip_dialog(&mut self, ctx: &egui::Context) {
        let Some(tag) = &self.eng.new_strip else { return };
        let problem = openecraft_core::ops::new_strip_problem(&self.session.prj, tag);
        let (window, esc) = self.dialogs.window(ctx, tr("New terminal strip"), "new_terminal_strip", None);
        let Some(tag) = &mut self.eng.new_strip else { return };
        let (mut add, mut cancel) = (false, false);
        window.resizable(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Device tag"));
                let field = ui.text_edit_singleline(tag);
                if ui.memory(|m| m.focused().is_none()) {
                    field.request_focus();
                }
                add = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            });
            if let Some(problem) = &problem {
                ui.colored_label(crate::style::error(), problem);
            }
            ui.horizontal(|ui| {
                add |= ui.add_enabled(problem.is_none(), egui::Button::new(tr("Add"))).clicked();
                cancel = ui.button(tr("Cancel")).clicked();
            });
        });
        if cancel || esc {
            self.eng.new_strip = None;
        } else if add && problem.is_none() {
            let tag = self.eng.new_strip.take().unwrap_or_default();
            if let Some(out) = self.named_step(ctx, "add_strip", serde_json::json!({ "strip": tag })) {
                self.eng.strip = out["strip"].as_str().unwrap_or_default().to_string();
                self.show_pane(Pane::Tool(ToolPane::TerminalStrips));
            }
        }
    }

    /// Generate terminals: the pattern with the designations it gives. It works on the project it was opened for, as
    /// [`App::optimize_terminals_dialog`] does.
    pub(super) fn generate_terminals_dialog(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.eng.generate.take() else { return };
        let project = dialog.project.unwrap_or(self.current);
        if self.session_of(project).is_some() {
            self.with_project(project, |app| app.generate_terminals_window(ctx, dialog));
        }
    }

    fn generate_terminals_window(&mut self, ctx: &egui::Context, mut dialog: openecraft_panes::app::terminal_gen_ui::GenerateUi) {
        let (window, esc) = self.dialogs.window(ctx, tr("Generate terminals"), "generate_terminals", None);
        let (mut args, mut cancel) = (None, false);
        window.resizable(false).show(ctx, |ui| {
            args = dialog.ui(ui, &self.session.prj);
            cancel = ui.button(tr("Cancel")).clicked();
        });
        let made = args.and_then(|args| self.named_step(ctx, "generate_terminals", args)).is_some();
        if !(made || cancel || esc) {
            self.eng.generate = Some(dialog);
        }
    }

    /// Optimize terminals drawn in pieces: the parts and what is kept. It works on the project it was opened for, whichever
    /// is in front, and goes with it.
    pub(super) fn optimize_terminals_dialog(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.eng.optimize.take() else { return };
        let project = dialog.project.unwrap_or(self.current);
        if self.session_of(project).is_some() {
            self.with_project(project, |app| app.optimize_terminals_window(ctx, dialog));
        }
    }

    fn optimize_terminals_window(&mut self, ctx: &egui::Context, mut dialog: openecraft_panes::app::terminal_optimize_ui::OptimizeUi) {
        let (window, esc) = self.dialogs.window(ctx, tr("Optimize terminals drawn in pieces"), "optimize_terminals", None);
        let (mut args, mut cancel) = (None, false);
        window.resizable(false).show(ctx, |ui| {
            args = dialog.ui(ui, &self.session.prj, self.session.prj.generation(), &self.plugins);
            cancel = ui.button(tr("Cancel")).clicked();
        });
        let done = args.and_then(|args| self.named_step(ctx, "optimize_terminals", args));
        if let Some(left) = done.as_ref().and_then(openecraft_panes::app::terminal_optimize_ui::left_out) {
            self.notify(ctx, left);
        }
        if !(done.is_some() || cancel || esc) {
            self.eng.optimize = Some(dialog);
        }
    }

    /// A spare terminal at the end of `strip`, to be placed from the Strips / plugs navigator.
    pub(super) fn add_spare_terminal(&mut self, ctx: &egui::Context, strip: &str) {
        if let Some(out) = self.named_step(ctx, "add_spare_terminal", serde_json::json!({ "strip": strip })) {
            let label = out["terminal"].as_str().unwrap_or_default().to_string();
            self.notify(ctx, tr_fmt!("Spare terminal {} added to {}", label, strip));
        }
    }

    pub(super) fn named_step(&mut self, ctx: &egui::Context, name: &str, args: serde_json::Value) -> Option<serde_json::Value> {
        let ran = super::plugins_ui::run_named(&mut self.session, &self.plugins, name, args);
        ran.map_err(|e| self.notify_error(ctx, e)).ok()
    }

    pub(super) fn marking_body(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        let markers = marking::markers(&self.session.prj, &self.session.analysis.index, &self.session.analysis.connections);
        let material = marking::material(&markers);
        let mut choices: Vec<(String, String)> = self
            .parts_db
            .summaries()
            .iter()
            .chain(parts::catalog())
            .filter(|p| p.group == "Marking")
            .map(|p| (p.number.clone(), p.description.clone()))
            .collect();
        choices.sort_by(|a, b| a.0.cmp(&b.0));
        choices.dedup_by(|a, b| a.0 == b.0);
        let mut export: Option<bool> = None;
        let mut clicks: Vec<Step> = Vec::new();
        let commands = steps::wiring_on(&self.plugins);
        // Drawn on a copy: what is typed stays open, the clicks are steps.
        let mut s = self.session.prj.marking.clone();
        ui.scope(|ui| {
            openecraft_ui::ui_kit::card(ui, |ui| {
                openecraft_ui::ui_kit::card_header(ui, tr("Wire markers"));
                for (text, title) in [(WireText::Number, tr("Wire number on both ends")), (WireText::Destination, tr("Destination: each end shows the connection point at the other end"))] {
                    if ui.radio(s.wire_text == text, title).clicked() && s.wire_text != text {
                        clicks.push(Step::WireText(text));
                    }
                }
            });
            openecraft_ui::ui_kit::card(ui, |ui| {
                openecraft_ui::ui_kit::card_header(ui, tr("Marker material"));
                egui::Grid::new("marking").num_columns(4).spacing([10.0, 6.0]).show(ui, |ui| {
                    let fields = [
                        (tr("Device markers"), steps::Material::Device),
                        (tr("Legend plates (door devices)"), steps::Material::Door),
                        (tr("Terminal markers"), steps::Material::Terminal),
                        (tr("Wire markers"), steps::Material::Wire),
                        (tr("Cable markers"), steps::Material::Cable),
                    ];
                    for (title, of) in fields {
                        let field = of.field(&mut s);
                        ui.label(title);
                        ui.add_sized([160.0, ui.spacing().interact_size.y], egui::TextEdit::singleline(field).font(egui::TextStyle::Monospace));
                        ui.menu_button("…", |ui| {
                            for (number, description) in &choices {
                                if ui.button(format!("{number}  {description}")).clicked() {
                                    clicks.push(Step::Material { of, number: number.clone() });
                                }
                            }
                            if choices.is_empty() {
                                ui.weak(tr("No parts of the product group Marking in the parts database."));
                            }
                        });
                        let pieces = material.iter().find(|m| m.0 == *field).map(|m| m.1).unwrap_or(0);
                        ui.label(tr_fmt!("{} pieces", pieces));
                        ui.end_row();
                    }
                });
            });
            openecraft_ui::ui_kit::card(ui, |ui| {
                openecraft_ui::ui_kit::card_header(ui, tr("Labeling scheme"));
                clicks.extend(scheme_editor(ui, &self.session.prj, &mut s, commands).map(Step::Scheme));
            });
            openecraft_ui::ui_kit::card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr_fmt!("{} markers", markers.iter().map(|m| m.count).sum::<u32>()));
                    if ui.button(tr("Export marking (CSV)…")).on_hover_text(tr("Device, terminal, wire and cable markers for marking software")).clicked() {
                        export = Some(false);
                    }
                    if ui.button(tr("Export marking (Excel)…")).on_hover_text(tr("Device, terminal, wire and cable markers for marking software")).clicked() {
                        export = Some(true);
                    }
                });
            });
        });
        self.engineering_open(ctx, Open::Marking(s));
        for step in clicks {
            self.engineering_step(ctx, step);
        }
        if let Some(excel) = export {
            let scheme = marking::scheme(&self.session.prj, None).unwrap_or_default();
            let markers = marking::markers(&self.session.prj, &self.session.analysis.index, &self.session.analysis.connections);
            if excel {
                self.export_bytes(ctx, "marking.xlsx".into(), ("Excel", "xlsx"), &marking::xlsx(&markers, &scheme));
            } else {
                let ext = if scheme.separator == "\t" { "txt" } else { "csv" };
                self.export(ctx, format!("marking.{ext}"), ("CSV", ext), marking::text(&markers, &scheme));
            }
        }
    }
}

#[cfg(test)]
mod tests;
