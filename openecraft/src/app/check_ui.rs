use openecraft_i18n::{tr, tr_fmt};
use super::App;
use openecraft_ui::icons::{self, Icon};
use openecraft_api::params::text;
use openecraft_core::checks;
use egui::RichText;
pub(crate) use openecraft_panes::app::check_ui::*;

impl App {
    /// Does what the Messages pane asked.
    pub(super) fn check_asked(&mut self, ctx: &egui::Context, out: CheckOut) {
        for e in out.errors {
            self.notify_error(ctx, e);
        }
        if let Some(csv) = out.csv {
            self.export(ctx, "check.csv".into(), ("CSV", "csv"), csv);
        }
        if let Some((pg, id)) = out.jump {
            self.goto(pg, id);
        }
        if let Some(number) = out.part {
            self.parts_ui.show_part(&number, true);
        }
        if out.show_layout {
            self.show_pane(crate::dock::Pane::LayoutView);
        }
        if let Some(issue) = out.ask {
            self.ask_about_issue(&issue);
        }
    }

    fn check_edit(&mut self, ctx: &egui::Context, step: Step) {
        if let Err(e) = check_step(&mut self.session, &self.plugins, step) {
            self.notify_error(ctx, e);
        }
    }

    pub(super) fn check_settings_body(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        let checks: Vec<(String, String, String)> = self.plugins.checks().map(|c| (c.name.clone(), text(&c.title).to_string(), c.explanation.as_ref().map_or_else(|| c.name.clone(), |t| format!("{}\n\n{}", c.name, text(t))))).collect();
        // Unknown while the issues shown are not those of the project as it is.
        let (known, stale) = self.session.stale_accepted().map_or((false, Vec::new()), |s| (true, s));
        let (mut export, mut import) = (false, false);
        let commands = commands_on(&self.plugins);
        let (user, date) = (self.user_name(), self.today());
        // Typing a note edits the copy (an open edit, see `open_check_settings`), the clicks become steps.
        let mut settings = self.session.prj.check_settings.clone();
        let s = &mut settings;
        // The checks switched off and the levels of the check scheme the project uses.
        let (disabled, levels) = (self.session.prj.checks().disabled_checks(), self.session.prj.checks().message_levels());
        let mut step = None;
        ui.scope(|ui| {
            openecraft_ui::ui_kit::toolbar(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    export = ui.button(tr("Export check scheme…")).on_hover_text(tr("Checks switched off and message levels as a file for other projects")).clicked();
                    import = ui.button(tr("Import check scheme…")).clicked();
                });
            });
            openecraft_ui::ui_kit::card(ui, |ui| {
                egui::CollapsingHeader::new(RichText::new(tr("Checks")).strong()).default_open(true).show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("checks").max_height(240.0).show(ui, |ui| {
                        for (name, title, hover) in &checks {
                            let mut on = !disabled.contains(name);
                            if ui.add_enabled(commands, egui::Checkbox::new(&mut on, title)).on_hover_text(hover).on_disabled_hover_text(plugin_off()).changed() {
                                step = Some(Step::Check(name.clone(), on));
                            }
                        }
                    });
                });
            });
            openecraft_ui::ui_kit::card(ui, |ui| {
                egui::CollapsingHeader::new(RichText::new(tr_fmt!("Changed message levels ({})", levels.len())).strong()).show(ui, |ui| {
                    let mut remove = None;
                    for (code, level) in &levels {
                        ui.horizontal(|ui| {
                            ui.monospace(code);
                            ui.label(level_title(*level));
                            if icons::button(ui, Icon::Delete, tr("As defined by the check")).clicked() {
                                remove = Some(code.clone());
                            }
                        });
                    }
                    if let Some(c) = remove {
                        step = Some(Step::RemoveLevel(c));
                    }
                    if levels.is_empty() {
                        ui.weak(tr("Right click a message in the Messages pane to change its level."));
                    }
                });
            });
            openecraft_ui::ui_kit::card(ui, |ui| {
                egui::CollapsingHeader::new(RichText::new(tr_fmt!("Accepted messages ({})", s.accepted.len())).strong()).show(ui, |ui| {
                    let mut reopen = s.reopen_changed;
                    let hint = tr("Off: a message stays accepted while its check finds it about the same objects, also after a rename");
                    if ui.add_enabled(commands, egui::Checkbox::new(&mut reopen, tr("Show accepted messages again when their text changes"))).on_hover_text(hint).on_disabled_hover_text(plugin_off()).changed() {
                        step = Some(Step::ReopenChanged(reopen));
                    }
                    let mut remove = None;
                    egui::ScrollArea::vertical().id_salt("accepted").max_height(220.0).show(ui, |ui| {
                        for (i, a) in s.accepted.iter_mut().enumerate() {
                            ui.horizontal_wrapped(|ui| {
                                if icons::button(ui, Icon::Delete, tr("Take the acceptance back")).clicked() {
                                    remove = Some(i);
                                }
                                let gone = known.then(|| stale.contains(&a.id));
                                let msg = if gone == Some(true) { RichText::new(&a.message).weak().strikethrough() } else { RichText::new(&a.message) };
                                let hover = match gone {
                                    Some(true) => tr("No longer reported"),
                                    Some(false) => tr("Still reported"),
                                    None => tr("Not known until the project is checked again"),
                                };
                                ui.label(msg).on_hover_text(hover);
                                ui.weak(format!("{} {}", a.user, a.date));
                            });
                            ui.add(egui::TextEdit::singleline(&mut a.note).hint_text(tr("Note")).desired_width(f32::INFINITY));
                        }
                    });
                    if let Some(i) = remove {
                        step = Some(Step::Unaccept(s.accepted[i].id.clone()));
                    }
                    if !stale.is_empty() && ui.button(tr_fmt!("Remove the {} messages no longer reported", stale.len())).clicked() {
                        step = Some(Step::RemoveStale(stale.clone()));
                    }
                });
            });
            openecraft_ui::ui_kit::card(ui, |ui| step = agents_section(ui, &self.session.prj, &self.session.analysis.issues, s, commands, &user, &date).or(step.take()));
        });
        if let Err(e) = open_check_settings(&mut self.session, settings) {
            self.notify_error(ctx, e);
        }
        if let Some(step) = step {
            self.check_edit(ctx, step);
        }
        if export {
            self.export(ctx, "check_scheme.json".into(), (tr("Check scheme (JSON)"), "json"), checks::scheme_json(&self.session.prj));
        }
        if import {
            self.io.open(ctx, crate::io::Purpose::CheckScheme);
        }
    }
}

#[cfg(test)]
mod tests;
