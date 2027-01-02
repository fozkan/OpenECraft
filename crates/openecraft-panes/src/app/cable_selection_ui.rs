//! The Select cable parts dialog (roadmap F09.9): the preselection list of the project and what a
//! run chooses. The run is the command `select_cable_parts` of the plugin `routing`; a change of the
//! settings is that of `cable_selection` with the parts only the library has ([`set_selection`]).

use crate::session::Session;
use openecraft_core::cable_selection::{self, Choice, Open, Range};
use openecraft_core::model::cable_selection::{CableChoice, CableSelection};
use openecraft_core::model::Project;
use openecraft_core::parts::{self, PartsDb};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use serde_json::{json, Value};

#[derive(Default)]
pub struct CablePartSelection {
    pub show: bool,
    /// Cables made by hand too.
    pub manual: bool,
    /// What a run would choose, with the project, the analysis and the settings it is of.
    preview: Option<((u64, u64, Range), Vec<Choice>)>,
    /// The cables it leaves as they are, as they belong to released pages.
    released: Vec<String>,
}

/// What a click in the dialog asks for.
#[derive(Default)]
pub struct CablePartOut {
    /// A command of the plugin `routing` and its arguments: one undo step.
    pub command: Option<(&'static str, Value)>,
    /// The settings changed: a step that also takes the parts new in the list into the project ([`set_selection`]).
    pub settings: Option<CableSelection>,
    pub close: bool,
}

/// The settings `set` of the automatic selection, with the parts new in the list: one may be in the parts library only,
/// where no run would find it.
pub fn set_selection(prj: &mut Project, parts_db: &PartsDb, set: CableSelection) {
    for c in &set.list {
        if !prj.wire_settings.cables.list.iter().any(|old| old.part == c.part) {
            parts::ensure_in_project(prj, parts_db, &c.part);
        }
    }
    prj.wire_settings.cables = set;
}

impl CablePartSelection {
    fn range(&self) -> Range {
        Range { manual: self.manual, ..Default::default() }
    }

    /// The arguments of `select_cable_parts`.
    pub fn args(&self) -> Value {
        json!({ "manual": self.manual })
    }

    /// What a run would choose; `None` while the project is analysed.
    pub fn preview(&mut self, session: &Session) -> Option<&Vec<Choice>> {
        // The connections of an older analysis can name what is gone.
        if !session.analysis_current() {
            return None;
        }
        let state = (session.prj.generation(), session.analysis.id, self.range());
        if self.preview.as_ref().is_none_or(|(of, _)| *of != state) {
            let plan = cable_selection::plan(&session.prj, &session.analysis.connections, &session.prj.wire_settings.cables, &state.2);
            self.released = cable_selection::released(&session.prj, &state.2);
            self.preview = Some((state, plan));
        }
        self.preview.as_ref().map(|(_, plan)| plan)
    }

    /// The contents of the dialog; `can`: the commands are there.
    pub fn ui(&mut self, ui: &mut egui::Ui, session: &Session, parts_db: &PartsDb, can: bool) -> CablePartOut {
        let mut out = CablePartOut::default();
        let now = &session.prj.wire_settings.cables;
        let mut set = now.clone();
        ui.label(tr("Each cable takes the first part of the list with enough cores for its connections and spares, never a thinner one or one for a lower voltage."));
        ui.add_space(4.0);
        ui.add_enabled_ui(can, |ui| preselection(ui, session, parts_db, &mut set));
        ui.checkbox(&mut self.manual, tr("Cables made by hand too"));
        ui.separator();
        let mut work = false;
        match self.preview(session) {
            None => {
                ui.weak(tr("The project is being analysed…"));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            }
            Some(plan) if plan.is_empty() => {
                ui.label(tr("No cable to choose a part for."));
            }
            Some(plan) => {
                work = plan.iter().any(|c| c.found.is_some());
                choices(ui, session, plan);
            }
        }
        if !self.released.is_empty() {
            ui.label(tr_fmt!("Unchanged, on released pages: {}", self.released.join(", ")));
        }
        ui.horizontal(|ui| {
            let button = ui.add_enabled(can && work, egui::Button::new(tr("Select cable parts")));
            let button = if can { button } else { button.on_disabled_hover_text(tr("The plugin of this command is switched off")) };
            if button.clicked() {
                out.command = Some(("select_cable_parts", self.args()));
            }
            out.close = ui.button(tr("Close")).clicked();
        });
        if set != *now && out.command.is_none() {
            out.settings = Some(set);
        }
        out
    }
}

/// The preselection list and the spare cores.
fn preselection(ui: &mut egui::Ui, session: &Session, parts_db: &PartsDb, set: &mut CableSelection) {
    // A value is taken when the drag or the typing ends: one step each.
    let number = |ui: &mut egui::Ui, id: (&str, usize), value: &mut f32, max: f32, suffix: &str| {
        let key = ui.make_persistent_id(id);
        let mut shown = ui.data(|d| d.get_temp::<f32>(key)).unwrap_or(*value);
        let r = ui.add(egui::DragValue::new(&mut shown).range(0.0..=max).clamp_existing_to_range(false).max_decimals(0).suffix(suffix.to_string()));
        if r.dragged() || r.has_focus() {
            ui.data_mut(|d| d.insert_temp(key, shown));
        } else if ui.data(|d| d.get_temp::<f32>(key)).is_some() || r.changed() {
            ui.data_mut(|d| d.remove_temp::<f32>(key));
            *value = shown;
        }
        r
    };
    if set.list.is_empty() {
        ui.weak(tr("The list is empty: every cable part is taken, the nearest cross-section and then the fewest cores first."));
    } else {
        let mut step: Option<(usize, isize)> = None;
        egui::ScrollArea::vertical().id_salt("cable_preselection").max_height(180.0).show(ui, |ui| {
            openecraft_ui::ui_kit::table("cable_preselection").num_columns(4).show(ui, |ui| {
                openecraft_ui::ui_kit::table_header(ui, &[tr("Part"), tr("Cores"), tr("Voltage up to"), ""]);
                let last = set.list.len() - 1;
                for (i, c) in set.list.iter_mut().enumerate() {
                    let part = session.prj.parts.iter().chain(parts::catalog()).find(|p| p.number == c.part);
                    ui.monospace(&c.part).on_hover_text(part.map_or(tr("Not in the project"), |p| p.description.as_str()));
                    ui.label(part.and_then(|p| p.tech_value("Cores")).unwrap_or("–"));
                    number(ui, ("cable_choice_voltage", i), &mut c.max_voltage, 1_000_000.0, " V").on_hover_text(tr("0: the voltage of the part, unlimited without one"));
                    ui.horizontal(|ui| {
                        if ui.add_enabled_ui(i > 0, |ui| icons::button(ui, Icon::ChevronUp, tr("Move up"))).inner.clicked() {
                            step = Some((i, -1));
                        }
                        if ui.add_enabled_ui(i < last, |ui| icons::button(ui, Icon::ChevronDown, tr("Move down"))).inner.clicked() {
                            step = Some((i, 1));
                        }
                        if icons::button(ui, Icon::Delete, tr("Remove from the list")).clicked() {
                            step = Some((i, 0));
                        }
                    });
                    ui.end_row();
                }
            });
        });
        match step {
            Some((i, 0)) => drop(set.list.remove(i)),
            Some((i, by)) => set.list.swap(i, i.saturating_add_signed(by)),
            None => {}
        }
    }
    ui.horizontal_wrapped(|ui| {
        ui.menu_button(tr("Add a cable part…"), |ui| {
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for p in parts::group_choices(&session.prj.parts, Some(parts_db), "Cables").iter().filter(|p| p.tech_value("Cores").is_some() && !set.list.iter().any(|c| c.part == p.number)) {
                    if ui.button(format!("{}  {}", p.number, p.description)).clicked() {
                        set.list.push(CableChoice { part: p.number.clone(), ..Default::default() });
                        ui.close();
                        break;
                    }
                }
            });
        });
        for (i, (value, text)) in [(&mut set.spares, tr("Spare cores")), (&mut set.spares_from, tr("from this many cores in use"))].into_iter().enumerate() {
            ui.label(text);
            let mut v = *value as f32;
            number(ui, ("cable_spares", i), &mut v, 1000.0, "");
            *value = v.max(0.0) as u32;
        }
    });
}

/// What a run chooses, with what it could not compare.
fn choices(ui: &mut egui::Ui, session: &Session, plan: &[Choice]) {
    egui::ScrollArea::vertical().id_salt("cable_part_choices").max_height(260.0).show(ui, |ui| {
        openecraft_ui::ui_kit::table("cable_part_choices").num_columns(4).show(ui, |ui| {
            openecraft_ui::ui_kit::table_header(ui, &[tr("Cable"), tr("Cores needed"), tr("Part"), tr("Not verified")]);
            for c in plan {
                ui.monospace(&c.tag);
                let used = c.need.used();
                ui.label(if c.need.spares > 0 { format!("{used} + {}", c.need.spares) } else { used.to_string() });
                match &c.found {
                    Some(f) => {
                        let same = session.prj.cable(&c.tag).is_some_and(|k| k.part == f.part.number);
                        ui.label(if same { f.part.number.clone() } else { tr_fmt!("{} (new)", f.part.number) }).on_hover_text(&f.part.description);
                        let open: Vec<&str> = f.open.iter().map(|o| match o {
                            Open::CrossSection => tr("Cross-section"),
                            Open::Voltage => tr("Voltage"),
                        }).collect();
                        ui.label(open.join(", ")).on_hover_text(tr("Data of the cable, its potentials or the part is missing, so this was not compared"));
                    }
                    None => {
                        ui.colored_label(openecraft_ui::style::error(), tr("No part of the list fits"));
                        ui.label("");
                    }
                }
                ui.end_row();
            }
        });
    });
}

#[cfg(test)]
mod tests;
