use super::App;
use egui::RichText;
use openecraft_api::params::{text, Kind};
use openecraft_api::Command;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::table::{wrapped_cell_height, Column, Table};
use serde_json::Value;
pub(crate) use openecraft_panes::app::plugins_ui::*;

impl App {
    /// Whether a command of a plugin runs now ([`command_enabled`]).
    pub(super) fn plugin_command_enabled(&self, c: &Command) -> bool {
        command_enabled(&self.plugins, self.closed, c)
    }

    /// Why a command of a plugin is greyed out.
    pub(super) fn plugin_command_refusal(&self, c: &Command) -> String {
        command_refusal(&self.plugins, self.closed, c)
    }

    /// Opens the parameter form of a command (runs it at once when it has none).
    pub(super) fn start_plugin_command(&mut self, c: Command) {
        if !self.plugin_command_enabled(&c) {
            return;
        }
        self.plugin_cmds.used(&c.name);
        // Opened beside the page editor (from its ribbon or a tool pane such as Plugin commands):
        // its page and selection fill in the parameters naming them.
        let beside_page = matches!(self.active_doc, crate::dock::Pane::Page | crate::dock::Pane::PageView(_) | crate::dock::Pane::Tool(_));
        let pg = self.session.prj.pages.get(self.session.page).filter(|_| beside_page);
        let page = pg.map(openecraft_core::structure::page_full_name);
        let selection: Vec<u64> = pg.map(|_| self.editor.selection.iter().copied().collect()).unwrap_or_default();
        let texts = prefill(&c.params, page.as_deref(), &selection);
        self.plugins_ui.result = None;
        if c.params.is_empty() {
            self.run_plugin_command(&c, &[]);
        }
        self.plugins_ui.command = Some((c, texts));
    }

    fn run_plugin_command(&mut self, c: &Command, texts: &[String]) {
        // A translator may call a service: the Languages pane runs it beside the window, never on its thread.
        if c.name == openecraft_api::builtin::languages::MACHINE_TRANSLATE {
            let result = form_args(&c.params, texts).map(|args| {
                let text = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
                self.languages_ui.asked = Some((text("language"), text("translator")));
                self.languages_ui.open = true;
                tr("The machine translation runs beside the window; the Languages pane shows when it is done").to_string()
            });
            self.plugins_ui.result = Some(result);
            return;
        }
        let args = form_args(&c.params, texts);
        if let Some(args) = args.as_ref().ok().filter(|args| openecraft_api::builtin::languages::asks_translator(&c.name, args)) {
            self.languages_ui.asked_run = Some(args.clone());
            self.languages_ui.open = true;
            self.plugins_ui.result = Some(Ok(tr("The translation runs beside the window; the Languages pane shows it before it is applied").to_string()));
            return;
        }
        let result = args.and_then(|args| {
            let done = self.session.run_command(&self.plugins, c, openecraft_core::engine::Origin::Editor, &args)?;
            // The user named this master here: it is read without asking.
            if let (true, Some(folder)) = (c.name == "set_library_master", args.get("folder").and_then(|v| v.as_str())) {
                self.library_masters.trust(folder);
            }
            Ok(done)
        });
        if result.is_ok() {
            self.find_ui.clear_results();
        }
        self.plugins_ui.result = Some(result.map(|v| match v {
            Value::String(s) => s,
            Value::Null => tr("Done.").to_string(),
            v => serde_json::to_string_pretty(&v).unwrap_or_default(),
        }));
    }

    fn show_plugin_report(&mut self, ctx: &egui::Context, name: String, title: String) {
        self.when_analysed(ctx, format!("plugin_report {name}"), Vec::new(), move |app, _| {
            app.session.analysis_now(&app.plugins);
            let Some(r) = app.plugins.report(&name) else { return };
            let table = (r.run)(&app.session.prj, &app.session.analysis);
            app.plugins_ui.report = Some((name, title, table));
        });
    }

    /// Plugins whose checks, reports or menu entries changed: the analysis is rebuilt.
    fn plugins_changed(&mut self) {
        self.session.plugins_changed();
    }

    /// Loads the WASM plugin of a file the user chose, or asks about it first.
    pub(super) fn load_plugin_file(&mut self, ctx: &egui::Context, file: &str, bytes: Vec<u8>) {
        let result = self.plugins_ui.choose_file(&mut self.plugins, file, bytes);
        // Those kept may have been loaded before it.
        self.plugins_changed();
        if let Some(loaded) = result.transpose() {
            self.tell_plugin_file(ctx, file, loaded);
        }
    }

    /// Asks about the WASM plugin of a file; whether it is asked about one.
    fn plugin_file_window(&mut self, ctx: &egui::Context) -> bool {
        let Some(asked) = self.plugins_ui.asked_file() else { return false };
        let Some(trusted) = trust::file_ask_window(asked, ctx) else { return true };
        if let Some((file, loaded)) = self.plugins_ui.answer_file(&mut self.plugins, trusted) {
            self.plugins_changed();
            self.tell_plugin_file(ctx, &file, loaded);
        }
        true
    }

    fn tell_plugin_file(&mut self, ctx: &egui::Context, file: &str, loaded: Result<String, String>) {
        match loaded {
            Ok(id) => self.notify(ctx, loaded_text(&self.plugins, &id)),
            Err(e) => self.notify_failure(ctx, tr_fmt!("{} is no plugin that can be loaded.", crate::io::short_name(file)), e),
        }
    }

    pub(super) fn plugins_windows(&mut self, ctx: &egui::Context) {
        if let Some(company) = self.plugins_ui.trust.company_due() {
            self.plugins_ui.installs.start(installs::Step::Company(company), &mut self.plugins, &mut self.plugins_ui.trust, ctx);
        }
        if self.plugins_ui.installs.finish(&mut self.plugins, &mut self.plugins_ui.trust) {
            self.plugins_changed();
        }
        self.tell_trust_error(ctx);
        for note in self.plugins_ui.installs.take_notes() {
            self.notify_warning(ctx, note);
        }
        self.plugin_command_window(ctx);
        self.plugin_report_window(ctx);
        // One question at a time.
        if !self.plugin_file_window(ctx) && !self.plugin_trust_window(ctx) {
            self.script_trigger_window(ctx);
        }
    }

    /// Asks for an external plugin that was not started; whether it is asked about one.
    fn plugin_trust_window(&mut self, ctx: &egui::Context) -> bool {
        let Some(held) = self.plugins_ui.trust.asked(&self.plugins).cloned() else { return false };
        let source = self.plugins_ui.installs.source_of(&held.plugin.dir);
        if let Some(trusted) = trust::plugin_ask_window(&held, source.as_deref(), ctx) {
            if self.plugins_ui.trust.answer(&held, trusted, &mut self.plugins) {
                self.plugins_changed();
            }
        }
        true
    }

    /// Tells why the last answer about a plugin could not be kept.
    pub(super) fn tell_trust_error(&mut self, ctx: &egui::Context) {
        if let Some(e) = self.plugins_ui.trust.take_error() {
            self.notify_error(ctx, e);
        }
    }

    /// Asks for a stored script that was to run by itself after a change.
    fn script_trigger_window(&mut self, ctx: &egui::Context) {
        if self.closed {
            return;
        }
        let Some(script) = trigger_to_allow(&self.plugins, &self.plugins_ui, &self.session.prj) else { return };
        let Some(changes) = self.plugins.script_changes(&self.session.prj, &script.command()) else { return };
        if let Some(allowed) = trigger_ask_window(&script, &changes, ctx) {
            self.answer_script_trigger(&script, allowed);
        }
    }

    fn answer_script_trigger(&mut self, script: &openecraft_core::model::scripts::Script, allowed: bool) {
        let key = openecraft_api::trigger_key(script);
        if allowed {
            self.plugins.trust_trigger(key.clone());
            self.plugins_ui.trusted.push(key);
        } else {
            self.plugins_ui.declined.push(key);
        }
    }

    fn plugin_command_window(&mut self, ctx: &egui::Context) {
        let Some((cmd, mut texts)) = self.plugins_ui.command.take() else { return };
        let (window, esc) = self.dialogs.window(ctx, super::ribbon_ui::humanize(&cmd.name), "plugin_command", None);
        let mut open = !esc;
        let mut run = false;
        let mut cancel = false;
        window.open(&mut open).resizable(false).show(ctx, |ui| {
            ui.label(text(&cmd.help));
            if !cmd.params.is_empty() {
                egui::Grid::new("plugin_params").num_columns(2).show(ui, |ui| {
                    for (p, t) in cmd.params.iter().zip(texts.iter_mut()) {
                        let name = super::ribbon_ui::humanize(&p.name);
                        let name = if p.required { format!("{name} *") } else { name };
                        ui.label(name).on_hover_text(text(&p.help));
                        if p.kind == Kind::Bool && !p.required {
                            let label=match Kind::Bool.parse(t) {Some(Value::Bool(true))=>tr("Enabled"),Some(Value::Bool(false))=>tr("Disabled"),_=>tr("Use plugin default")};
                            egui::ComboBox::from_id_salt((&cmd.name,&p.name)).selected_text(label).show_ui(ui,|ui| {
                                ui.selectable_value(t,String::new(),tr("Use plugin default"));
                                ui.selectable_value(t,"true".into(),tr("Enabled"));
                                ui.selectable_value(t,"false".into(),tr("Disabled"));
                            });
                        } else if p.kind == Kind::Bool {
                            let mut on = Kind::Bool.parse(t) == Some(Value::Bool(true));
                            if ui.checkbox(&mut on, "").changed() {
                                *t = on.to_string();
                            }
                        } else {
                            ui.add(egui::TextEdit::singleline(t).hint_text(p.kind.hint()).desired_width(260.0));
                        }
                        ui.end_row();
                    }
                });
                ui.horizontal(|ui| {
                    run = icons::text_button(ui, Icon::Next, tr("Run")).clicked();
                    cancel = ui.button(tr("Cancel")).clicked();
                });
            }
            match &self.plugins_ui.result {
                Some(Ok(out)) => {
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| ui.monospace(out));
                }
                Some(Err(e)) => {
                    ui.separator();
                    ui.label(RichText::new(e).color(crate::style::error()));
                }
                None => {}
            }
        });
        if run {
            self.run_plugin_command(&cmd, &texts);
        }
        if open && !cancel {
            self.plugins_ui.command = Some((cmd, texts));
        }
    }

    fn plugin_report_window(&mut self, ctx: &egui::Context) {
        let Some((name, title, table)) = self.plugins_ui.report.take() else { return };
        let mut open = true;
        let (mut jump, mut export, mut refresh) = (None, false, false);
        egui::Window::new(title.as_str()).open(&mut open).default_size([700.0, 420.0]).show(ctx, |ui| {
            ui.horizontal(|ui| {
                export = ui.add_enabled_ui(table.is_ok(), |ui| icons::text_button(ui, Icon::Download, tr("Export CSV"))).inner.clicked();
                refresh = icons::text_button(ui, Icon::Rotate, tr("Update")).clicked();
            });
            ui.separator();
            match &table {
                Ok(t) => {
                    if t.rows.is_empty() {
                        ui.weak(tr("(no entries)"));
                    } else {
                        let headers = t.header_texts();
                        let columns: Vec<Column> = headers.iter().enumerate().map(|(index, &title)| Column::new(format!("col:{index}"), title)).collect();
                        let mut ui_table = Table::new(ui, ("plugin_report_grid", &name), &columns);
                        if ui_table.fit_all_requested() {
                            let sample: Vec<Vec<String>> = (0..columns.len()).map(|column| {
                                t.rows.iter().take(500).filter_map(|row| row.get(column)).map(|cell| cell.replace('\n', " ")).collect()
                            }).collect();
                            ui_table.fit_all_content(ui, |column| sample[column].iter().map(String::as_str));
                        } else if let Some(column) = ui_table.auto_size_column() {
                            let cells: Vec<_> = t.rows.iter().filter_map(|row| row.get(column)).map(|cell| cell.replace('\n', " ")).collect();
                            ui_table.fit_content(ui, column, cells.iter().map(String::as_str));
                        }
                        let mut order: Vec<usize> = (0..t.rows.len()).collect();
                        if let Some(sort) = ui_table.sort() {
                            // The total rows stay at the end.
                            let data_rows = t.rows.len().saturating_sub(t.sum_rows);
                            order[..data_rows].sort_by(|&left, &right| {
                                sort.compare(
                                    t.rows[left].get(sort.column).map_or("", String::as_str),
                                    t.rows[right].get(sort.column).map_or("", String::as_str),
                                )
                            });
                        }
                        let wrap = ui_table.wrap();
                        ui_table.hold_order(ui, &mut order);
                        ui_table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
                            let font = egui::TextStyle::Body.resolve(ui.style());
                            order.iter().map(|&idx| {
                                t.rows[idx].iter().enumerate().fold(base_height, |max_h, (col, cell)| {
                                    let Some(&w) = widths.get(col) else { return max_h };
                                    max_h.max(wrapped_cell_height(ui, cell, &font, w))
                                })
                            }).collect()
                        }, |_, _| {}, |_, mut row| {
                            let idx = order[row.index()];
                            let data = &t.rows[idx];
                            let target = t.targets.get(idx).copied().flatten();
                            for (i, cell) in data.iter().enumerate() {
                                row.col(|ui| {
                                    if wrap {
                                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                                    }
                                    if i == 0 && target.is_some() {
                                        if ui.link(cell).on_hover_text(cell).clicked() {
                                            jump = target;
                                        }
                                    } else {
                                        let label = if wrap {
                                            egui::Label::new(cell.as_str()).wrap()
                                        } else {
                                            egui::Label::new(cell.replace('\n', " ")).truncate()
                                        };
                                        ui.add(label).on_hover_text(cell);
                                    }
                                });
                            }
                        });
                    }
                }
                Err(e) => {
                    ui.label(RichText::new(e).color(crate::style::error()));
                }
            }
        });
        if let (true, Ok(t)) = (export, &table) {
            self.export(ctx, format!("{name}.csv"), ("CSV", "csv"), t.to_csv_bom());
        }
        if let Some((pg, id)) = jump {
            self.goto(pg, id);
        }
        if open || refresh {
            self.plugins_ui.report = Some((name.clone(), title.clone(), table));
        }
        if refresh {
            self.show_plugin_report(ctx, name, title);
        }
    }
}

#[cfg(test)]
mod tests;
