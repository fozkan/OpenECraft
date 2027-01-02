use openecraft_i18n::tr;
use super::App;
use openecraft_core::model::{CableLengthUnit, CoreColors, JumpStyle, JumpWire, SourceBy, TeeStyle};
pub(crate) use openecraft_panes::app::wires_ui::*;

impl App {
    pub(super) fn wires_body(&mut self, ui: &mut egui::Ui) {
        let mut edited = self.session.prj.wire_settings.clone();
        let s = &mut edited;
        openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::card_header(ui, tr("Wires crossing without connection"));
            for v in JumpStyle::ALL {
                ui.radio_value(&mut s.jump, *v, jump_title(*v));
            }
            ui.add_enabled_ui(s.jump != JumpStyle::None, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr("Jumps over the other:"));
                    for v in JumpWire::ALL {
                        ui.radio_value(&mut s.jump_wire, *v, jump_wire_title(*v));
                    }
                });
            });
            openecraft_ui::ui_kit::hairline(ui);
            openecraft_ui::ui_kit::card_header(ui, tr("T-connections"));
            ui.horizontal_wrapped(|ui| {
                for v in TeeStyle::ALL {
                    ui.radio_value(&mut s.tee, *v, tee_title(*v));
                }
            });
            ui.weak(tr("Connections of four or more wires always have a dot."));
            openecraft_ui::ui_kit::hairline(ui);
            openecraft_ui::ui_kit::card_header(ui, tr("Preview"));
            preview(ui, s);
        });
        openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::card_header(ui, tr("Source and target of connections"));
            for v in SourceBy::ALL {
                ui.radio_value(&mut s.source_by, *v, source_by_title(*v));
            }
            ui.weak(tr("A connection point set as source or target wins; Exchange source and target on a wire turns one connection round."));
        });
        let can = self.plugins.command("standard_cable").is_some();
        let standard = openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::card_header(ui, tr("Standard cable"));
            ui.add_enabled_ui(can, |ui| standard_cable(ui, &self.session.prj, &self.parts_db)).inner
        });
        openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::card_header(ui, tr("Unit of cable lengths"));
            ui.horizontal_wrapped(|ui| {
                for v in CableLengthUnit::ALL {
                    ui.radio_value(&mut s.cable_length_unit, *v, cable_length_unit_title(*v));
                }
            });
            ui.weak(tr("In the window Cables and in the reports of cables. The bill of materials keeps the unit of its parts."));
        });
        openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::card_header(ui, tr("Colour of the cores of cables"));
            for v in CoreColors::ALL {
                ui.radio_value(&mut s.core_colors, *v, core_colors_title(*v));
            }
            ui.weak(tr("Only how the lines are drawn while View › Wire colours is on. A colour set on the wire itself wins, and reports keep the colour of the core."));
        });
        openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::card_header(ui, tr("Wiring order of nets"));
            wiring_rules(ui, &mut s.wiring_rules);
        });
        openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::card_header(ui, tr("Source and target of cables"));
            cable_end_rules(ui, &mut s.cable_ends);
        });
        openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::card_header(ui, tr("Moving"));
            ui.checkbox(&mut s.reroute, tr("Route the connections of moved items anew"));
            ui.weak(tr("Takes the way with the least weight: its length in grid steps, 1.2 per bend and 1.5 per wire crossed. Off: the wires stretch and keep their corners."));
        });
        if let Err(e) = open_wire_settings(&mut self.session, edited) {
            self.notify_error(ui.ctx(), e);
        }
        if let Some(Err(e)) = standard.map(|part| set_standard_cable(&mut self.session, &self.parts_db, &part)) {
            self.notify_error(ui.ctx(), e);
        }
        openecraft_ui::ui_kit::card(ui, |ui| {
            self.setting_row(ui, openecraft_core::settings::WARN_MOVED, tr("List a warning per line instead of reconnecting moved devices"));
            ui.weak(tr("Moving a device leaves its lines where they are; the check \"Lines left by a move\" lists each one that still ends open."));
        });
    }
}

/// One undo step: `part` (empty: none) as the standard cable of the project, which it comes into.
fn set_standard_cable(session: &mut crate::session::Session, db: &openecraft_core::parts::PartsDb, part: &str) -> Result<(), String> {
    super::edit_step(session, "standard_cable", |prj| {
        if !part.is_empty() {
            openecraft_core::parts::ensure_in_project(prj, db, part);
        }
        prj.wire_settings.standard_cable = part.to_string();
        Ok(())
    })
}

#[cfg(test)]
mod tests;
