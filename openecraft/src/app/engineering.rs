use openecraft_ui::icons::{self, Icon};
use openecraft_i18n::{tr, tr_fmt};
use super::App;
use crate::dock::{Pane, ToolPane};
use crate::editor::Tool;
use crate::io::Purpose;
use openecraft_core::macro_boxes;
use openecraft_panes::app::insert_center_ui::{insert_center_step, Done, Step as InsertStep};
use openecraft_core::macros::{self, Macro, MacroKind};
use openecraft_core::properties::PropDef;
use openecraft_core::model::*;
use openecraft_core::marking::{self, WireText};
use openecraft_core::parts;
use crate::insert_center::{CatalogNode, Entry};
use egui::{vec2, RichText};
pub(crate) use openecraft_panes::app::engineering::*;
use openecraft_panes::app::engineering::steps::{self, Open, Step};

mod representations;

impl App {
    /// Opens the save dialog for the selection (window macro) or the page (page macro).
    pub(super) fn save_as_macro(&mut self, whole_page: bool) {
        let items = self.editor.items(&self.session.prj, self.session.page);
        let page = &self.session.prj.pages[self.session.page];
        let m = if whole_page {
            macros::capture(&self.session.prj, self.session.page, None, &page.description)
        } else {
            macros::capture(&self.session.prj, self.session.page, Some(&items), "")
        };
        let Ok(m) = m else { return };
        self.eng.saving = Some(m);
        self.eng.saving_variant.clear();
    }

    /// Inserts the macro when the question about its property definitions is answered (`accept`: yes).
    fn insert_macro_now(&mut self, ctx: &egui::Context, m: Macro, accept: bool) {
        if m.kind == MacroKind::Page {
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

    /// Inserts the macro `i` of the library with the values typed in the list; the question about its property
    /// definitions keeps them.
    fn insert_listed_macro(&mut self, ctx: &egui::Context, i: usize) {
        let m = self.macro_lib.macros[i].with_variant(&self.eng.macro_variant).unwrap_or_else(|| self.macro_lib.macros[i].clone());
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
        self.notify(ctx, tr_fmt!("Page macro {} inserted as page {}", m.name, self.session.prj.pages[at].name));
    }

    fn window_macro_ready(&mut self, ctx: &egui::Context, m: Macro) {
        if self.place_on_mounting(ctx, &m, &self.eng.macro_values.clone()) {
            return;
        }
        let m = match self.session.prj.pages.get(self.session.page) {
            Some(page) => m.for_page(page),
            None => m,
        };
        self.editor.insert = Some(m.resolve(&self.eng.macro_values));
        self.editor.insert_macro = Some((m, self.eng.macro_values.clone()));
        self.editor.set_tool(Tool::Insert);
        self.set_workspace(super::Workspace::Schematic);
    }

    /// Opens the question about the missing definitions of a macro that is to be
    /// inserted without placeholder values.
    pub(super) fn ask_macro_properties(&mut self, m: Macro, missing: Vec<PropDef>) {
        self.eng.macro_values.clear();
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
        let (mut save, mut cancel) = (false, false);
        let (window, esc) = self.dialogs.window(ctx, tr("Save as macro"), "save_macro", None);
        window.resizable(false).show(ctx, |ui| {
            ui.label(if m.kind == MacroKind::Page { tr_fmt!("Page macro: {}", m.summary()) } else { tr_fmt!("Window macro: {}", m.summary()) });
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
                ui.label(tr("Description"));
                ui.text_edit_multiline(&mut m.description);
                ui.end_row();
            });
            ui.weak(tr("Placeholders like {MOTOR} in tags, texts and function texts are filled in when inserting."));
            ui.horizontal(|ui| {
                save = ui.add_enabled_ui(!m.name.trim().is_empty(), |ui| icons::text_button(ui, Icon::Save, tr("Save"))).inner.clicked();
                cancel = ui.button(tr("Cancel")).clicked();
            });
        });
        if save {
            let m = self.eng.saving.take().unwrap();
            let variant = self.eng.saving_variant.trim().to_string();
            let name = m.name.clone();
            let existed = self.macro_lib.get(&name).is_some();
            let replaced = self.macro_lib.upsert_variant(m, &variant);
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

    /// A category of the macro list and the levels below it.
    fn macro_node(&self, ui: &mut egui::Ui, node: &CatalogNode, searching: bool, pick: &mut Option<String>) {
        openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(RichText::new(&node.title).strong()).default_open(true).open(searching.then_some(true)), ("mcat", &node.prefix), |ui| {
            for child in &node.children {
                self.macro_node(ui, child, searching, pick);
            }
            for (_, e) in &node.items {
                if let Entry::Macro(name) = e {
                    self.macro_row(ui, name, pick);
                }
            }
        });
    }

    /// A macro of the macro list; a click selects it.
    fn macro_row(&self, ui: &mut egui::Ui, name: &str, pick: &mut Option<String>) {
        let Some(m) = self.macro_lib.get(name) else { return };
        let icon = if m.kind == MacroKind::Page { "🗋" } else { "☐" };
        let sel = self.eng.macro_sel.as_deref() == Some(name);
        if ui.selectable_label(sel, format!("{icon} {}", m.name)).on_hover_text(&m.description).clicked() {
            *pick = Some(m.name.clone());
        }
    }

    #[allow(clippy::too_many_lines)]
    pub(super) fn macros_pane(&mut self, ui: &mut egui::Ui) {
        use openecraft_ui::ui_kit::{card, card_header, toolbar};
        let ctx = &ui.ctx().clone();
        let mut action = None;
        let can_save_selection = !self.editor.selection.is_empty() && self.session.prj.pages[self.session.page].kind == PageKind::Schematic;
        let mut save = None;
        let mut take = None;
        ui.scope(|ui| {
            toolbar(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.eng.macro_filter).hint_text(tr("Filter…")).desired_width(160.0));
                    if ui.add_enabled_ui(can_save_selection, |ui| icons::text_button(ui, Icon::Save, tr("Save selection as macro…"))).inner.clicked() {
                        save = Some(false);
                    }
                    if ui.button(tr("Save page as macro…")).clicked() {
                        save = Some(true);
                    }
                    ui.menu_button(tr("Library"), |ui| {
                        if ui.button(tr("Export macros (JSON)…")).clicked() {
                            action = Some(MacroAction::Export);
                        }
                        if ui.button(tr("Import macros…")).clicked() {
                            action = Some(MacroAction::Import);
                        }
                    });
                    let boxes: Vec<(usize, u64, String, macro_boxes::State)> = macro_boxes::all(&self.session.prj)
                        .into_iter()
                        .map(|(pi, b)| (pi, b.id, b.name.clone(), macro_boxes::state(&self.macro_lib, b)))
                        .collect();
                    let at = |pi: usize, id: u64| steps::BoxAt { page: pi, page_id: self.session.prj.pages[pi].id, id };
                    let outdated = boxes.iter().filter(|b| b.3 == macro_boxes::State::Outdated).count();
                    ui.menu_button(tr_fmt!("Macro boxes ({})", boxes.len()), |ui| {
                        if ui.add_enabled(outdated > 0, egui::Button::new(tr_fmt!("Update {} changed macros", outdated))).on_hover_text(tr("Replaces the content of the macro boxes whose macro changed in the library")).clicked() {
                            action = Some(MacroAction::UpdateBoxes(None));
                            ui.close();
                        }
                        ui.separator();
                        if boxes.is_empty() {
                            ui.weak(tr("Window macros inserted from now on are recorded as macro boxes."));
                        }
                        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                            for (pi, id, name, st) in &boxes {
                                let page = &self.session.prj.pages[*pi].name;
                                let (state, color) = match st {
                                    macro_boxes::State::Current => (tr("current"), ui.visuals().weak_text_color()),
                                    macro_boxes::State::Outdated => (tr("changed in the library"), crate::style::warning()),
                                    macro_boxes::State::Missing => (tr("not in the library"), crate::style::error()),
                                };
                                ui.horizontal(|ui| {
                                    if icons::button(ui, Icon::Next, tr("Show")).clicked() {
                                        action = Some(MacroAction::GotoBox(*pi, *id));
                                    }
                                    ui.label(tr_fmt!("Page {}: {}", page, name));
                                    ui.colored_label(color, state);
                                    if *st == macro_boxes::State::Outdated && icons::button(ui, Icon::Download, tr("Update every placement of this macro")).clicked() {
                                        action = Some(MacroAction::UpdateBoxes(Some(name.clone())));
                                    }
                                    if icons::button(ui, Icon::Save, tr("Save the box content as the macro in the library")).clicked() {
                                        action = Some(MacroAction::SaveBox(at(*pi, *id)));
                                    }
                                    if icons::button(ui, Icon::Close, tr("Remove the macro box (its items stay)")).clicked() {
                                        action = Some(MacroAction::RemoveBox(at(*pi, *id)));
                                    }
                                });
                            }
                        });
                    });
                });
            });
            ui.add_space(6.0);
            egui::Panel::left("macros_list_panel").resizable(true).default_size(240.0).size_range(160.0..=420.0).show(ui, |ui| {
                card(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("macrolist").auto_shrink([false, false]).show(ui, |ui| {
                        // The tree of the Insert center: category levels split at " / ", the same search.
                        let search = crate::insert_center::InsertCenter { query: self.eng.macro_filter.clone(), ..Default::default() };
                        let tree = self.eng.macro_tree.macros(&self.macro_lib, &search);
                        let searching = !search.query.trim().is_empty();
                        let mut pick = None;
                        for node in &tree.children {
                            self.macro_node(ui, node, searching, &mut pick);
                        }
                        let loose: Vec<&str> = tree.items.iter().filter_map(|(_, e)| match e { Entry::Macro(n) => Some(n.as_str()), _ => None }).collect();
                        if !loose.is_empty() {
                            openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(RichText::new(tr("(no category)")).strong()).default_open(true), "mcat_none", |ui| {
                                for name in loose {
                                    self.macro_row(ui, name, &mut pick);
                                }
                            });
                        }
                        if self.macro_lib.macros.is_empty() {
                            ui.weak(tr("No macros yet. Select items in a schematic and save them as a macro."));
                        }
                        if let Some(name) = pick {
                            self.eng.macro_sel = Some(name);
                            self.eng.macro_values.clear();
                            self.eng.macro_variant.clear();
                        }
                    });
                });
            });
            egui::CentralPanel::default().show(ui, |ui| {
                let Some(i) = self.eng.macro_sel.as_ref().and_then(|n| self.macro_lib.macros.iter().position(|m| &m.name == n)) else {
                    card(ui, |ui| {
                        ui.weak(tr("Select a macro."));
                    });
                    return;
                };
                let source = self.representation_source();
                let values = &mut self.eng.macro_values;
                let variant = &mut self.eng.macro_variant;
                let m = &mut self.macro_lib.macros[i];
                if m.with_variant(variant).is_none() {
                    variant.clear();
                }
                let shown = m.with_variant(variant).unwrap_or_else(|| m.clone());
                egui::ScrollArea::vertical().id_salt("macrodetail").auto_shrink([false, false]).show(ui, |ui| {
                    card(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.heading(&m.name);
                            ui.weak(if m.kind == MacroKind::Page { "page macro" } else { "window macro" });
                        });
                        egui::Grid::new("macroprops").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                            ui.label(tr("Category"));
                            ui.add(egui::TextEdit::singleline(&mut m.category).hint_text(tr("e.g. Motors / Star-delta")));
                            ui.end_row();
                            ui.label(tr("Description"));
                            ui.text_edit_multiline(&mut m.description);
                            ui.end_row();
                            if m.kind == MacroKind::Page {
                                ui.label(tr("Page description"));
                                ui.text_edit_singleline(&mut m.page_description);
                                ui.end_row();
                            }
                        });
                        let names = m.variant_names();
                        ui.horizontal_wrapped(|ui| {
                            ui.label(tr("Variant"));
                            egui::ComboBox::from_id_salt("mvariant").selected_text(shown.main_variant().to_string()).show_ui(ui, |ui| {
                                for n in &names {
                                    if ui.selectable_label(shown.main_variant() == n, n).clicked() {
                                        *variant = n.clone();
                                    }
                                }
                            });
                            let own = shown.main_variant() == m.main_variant();
                            if !own && icons::text_button(ui, Icon::Delete, tr("Delete variant")).clicked() {
                                action = Some(MacroAction::DeleteVariant(i, shown.main_variant().to_string()));
                            }
                            if names.len() == 1 {
                                ui.weak(tr("Save a selection under this name with another variant to add one."));
                            }
                        });
                        ui.weak(shown.summary());
                        take = representations::card(ui, m, &source).map(|key| (i, key));
                    });
                    ui.add_space(6.0);
                    card(ui, |ui| {
                        clip_preview(ui, &self.session.prj, &shown.clip, vec2(ui.available_width().clamp(180.0, 420.0), 200.0));
                    });
                    let placeholders = shown.placeholders();
                    if !placeholders.is_empty() {
                        ui.add_space(6.0);
                        card(ui, |ui| {
                            card_header(ui, tr("Value sets"));
                            let mut remove = None;
                            egui::ScrollArea::horizontal().id_salt("valuesets_h").auto_shrink([false, true]).show(ui, |ui| {
                                egui::Grid::new("valuesets").striped(true).num_columns(placeholders.len() + 2).show(ui, |ui| {
                                    ui.label(RichText::new(tr("Name")).strong());
                                    for ph in &placeholders {
                                        ui.label(RichText::new(format!("{{{ph}}}")).strong());
                                    }
                                    ui.label("");
                                    ui.end_row();
                                    for (vi, vs) in m.value_sets.iter_mut().enumerate() {
                                        ui.add_sized([110.0, ui.spacing().interact_size.y], egui::TextEdit::singleline(&mut vs.name));
                                        for ph in &placeholders {
                                            ui.add_sized([100.0, ui.spacing().interact_size.y], egui::TextEdit::singleline(vs.values.entry(ph.clone()).or_default()));
                                        }
                                        if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                                            remove = Some(vi);
                                        }
                                        ui.end_row();
                                    }
                                });
                            });
                            if let Some(vi) = remove {
                                m.value_sets.remove(vi);
                            }
                            if icons::text_button(ui, Icon::Plus, tr("Value set")).clicked() {
                                let name = format!("Set {}", m.value_sets.len() + 1);
                                m.value_sets.push(macros::ValueSet { name, values: values.clone() });
                            }
                        });
                        ui.add_space(6.0);
                        card(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                card_header(ui, tr("Insert with"));
                                egui::ComboBox::from_id_salt("useset").selected_text(tr("value set…")).show_ui(ui, |ui| {
                                    for vs in &m.value_sets {
                                        if ui.button(&vs.name).clicked() {
                                            *values = vs.values.clone();
                                        }
                                    }
                                });
                            });
                            egui::Grid::new("insertvalues").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                                for ph in &placeholders {
                                    ui.label(format!("{{{ph}}}"));
                                    ui.text_edit_singleline(values.entry(ph.clone()).or_default());
                                    ui.end_row();
                                }
                            });
                        });
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        let label = if m.kind == MacroKind::Page { tr("➕ Insert as new page") } else { tr("➕ Insert (click into the page)") };
                        if ui.button(label).clicked() {
                            action = Some(MacroAction::Insert(i));
                        }
                        if icons::text_button(ui, Icon::Delete, tr("Delete macro")).clicked() {
                            action = Some(MacroAction::Delete(i));
                        }
                    });
                });
            });
        });
        if let Some(whole_page) = save {
            self.save_as_macro(whole_page);
        }
        if let Some((i, key)) = take {
            self.add_macro_representation(ctx, i, key);
        }
        match action {
            Some(MacroAction::Insert(i)) => self.insert_listed_macro(ctx, i),
            Some(MacroAction::Delete(i)) => {
                self.macro_lib.macros.remove(i);
                self.eng.macro_sel = None;
            }
            Some(MacroAction::UpdateBoxes(name)) => {
                let held = self.pages_held_by_others();
                self.engineering_step(ctx, Step::UpdateBoxes { name, held });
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
            Some(MacroAction::RemoveBox(at)) => self.engineering_step(ctx, Step::RemoveBox(at)),
            Some(MacroAction::DeleteVariant(i, name)) => {
                self.macro_lib.macros[i].remove_variant(&name);
                self.eng.macro_variant.clear();
            }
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
