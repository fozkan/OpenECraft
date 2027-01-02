//! The numbering schemes of wires and devices (roadmap F25.3) where their settings are: the row that uses and keeps
//! them, and the filter of the wire numbering. The pane *Schemes* edits, copies, exports and imports them.

use openecraft_core::functions;
use openecraft_core::model::designation_schemes::{self as schemes, ConductorType, ConnectionFilter, DesignationScheme, Trade};
use openecraft_core::model::Project;
use openecraft_core::potentials::PotentialKind;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use serde_json::{json, Value};

/// Whose settings a row is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Wires,
    Devices,
}

/// What is to be done after the row is drawn.
#[derive(Clone, Debug, PartialEq)]
pub enum RowOut {
    /// A command with its parameters.
    Run(&'static str, Value),
    /// The pane *Schemes* with the scheme of this name; empty: with a new one.
    Edit(String),
}

/// The schemes with settings of `part`: the one the project numbers by, a name to keep the settings by, and the way to
/// the pane *Schemes*.
pub fn schemes_row(ui: &mut egui::Ui, prj: &Project, part: Part, name: &mut String) -> Option<RowOut> {
    let holds = |s: &DesignationScheme| match part {
        Part::Wires => s.wires.is_some(),
        Part::Devices => s.devices.is_some(),
    };
    let all: Vec<&DesignationScheme> = schemes::all(prj).into_iter().filter(|s| holds(s)).collect();
    let used = all.iter().find(|s| s.in_use(prj)).map(|s| s.name.as_str());
    let mut out = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Scheme"));
        egui::ComboBox::from_id_salt("designation_scheme").selected_text(used.unwrap_or(tr("No scheme"))).show_ui(ui, |ui| {
            for s in &all {
                if ui.selectable_label(used == Some(s.name.as_str()), &s.name).on_hover_text(&s.description).clicked() {
                    out = Some(RowOut::Run("use_designation_scheme", json!({ "name": s.name })));
                }
            }
        });
        if ui.button(tr("Edit schemes…")).clicked() {
            out = Some(RowOut::Edit(used.unwrap_or_default().to_string()));
        }
        ui.label(tr("Name"));
        ui.add(egui::TextEdit::singleline(name).desired_width(120.0));
        let (key, named) = match part {
            Part::Wires => ("wires", name.trim()),
            Part::Devices => ("devices", name.trim()),
        };
        if ui.add_enabled(!named.is_empty(), egui::Button::new(tr("Save scheme"))).on_disabled_hover_text(tr("The numbering scheme needs a name")).clicked() {
            out = Some(RowOut::Run("set_designation_scheme", json!({ "name": named, "current": key })));
        }
    });
    out
}

/// A check box for each of `all`; what is on is in `on`.
fn boxes<T: Copy + PartialEq>(ui: &mut egui::Ui, all: &[T], title: fn(T) -> &'static str, on: &mut Vec<T>) {
    ui.horizontal_wrapped(|ui| {
        for v in all {
            let mut has = on.contains(v);
            if ui.checkbox(&mut has, title(*v)).changed() {
                on.retain(|x| x != v);
                if has {
                    on.push(*v);
                }
            }
        }
    });
}

/// The rows of `filter` in a grid of two columns.
pub fn filter_rows(ui: &mut egui::Ui, prj: &Project, filter: &mut ConnectionFilter) {
    ui.label(tr("No numbers for"));
    boxes(ui, &PotentialKind::ALL, PotentialKind::title, &mut filter.skip_kinds);
    ui.end_row();
    ui.label(tr("Only trades")).on_hover_text(tr("None chosen: all"));
    boxes(ui, &Trade::ALL, Trade::title, &mut filter.trades);
    ui.end_row();
    ui.label(tr("Only conductors")).on_hover_text(tr("None chosen: all; hoses and pipes stay"));
    boxes(ui, &ConductorType::ALL, ConductorType::title, &mut filter.conductors);
    ui.end_row();
    ui.label(tr("Only at function definitions")).on_hover_text(tr("None chosen: all"));
    ui.horizontal_wrapped(|ui| {
        let mut gone = None;
        for key in &filter.functions {
            ui.label(functions::get(prj, key).map_or_else(|| key.clone(), |d| d.title()));
            if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                gone = Some(key.clone());
            }
        }
        if let Some(gone) = gone {
            filter.functions.retain(|k| *k != gone);
        }
        egui::ComboBox::from_id_salt("filter_functions").selected_text(tr("Add")).show_ui(ui, |ui| {
            for d in functions::all(prj).filter(|d| !filter.functions.contains(&d.key)).collect::<Vec<_>>() {
                if ui.selectable_label(false, d.title()).on_hover_text(&d.key).clicked() {
                    filter.functions.push(d.key.clone());
                }
            }
        });
    });
    ui.end_row();
}

/// The groups of the numbering in their order, with those whose device the project does not have; the pane *Schemes* edits them.
pub fn groups_row(ui: &mut egui::Ui, prj: &Project) {
    let numbering = &prj.wire_numbering;
    if numbering.groups.is_empty() {
        return;
    }
    let names: Vec<String> = numbering.groups.iter().enumerate().map(|(at, g)| g.title(at)).collect();
    let hint = tr("Each group numbers the connections it takes in its own way, the settings here number the rest. To change the groups, save a scheme, edit it and use it again");
    ui.label(tr_fmt!("Groups, in this order: {}", names.join(", "))).on_hover_text(hint);
    let lost = numbering.without_device(prj);
    if !lost.is_empty() {
        ui.colored_label(crate::style::warning(), tr_fmt!("Groups by a device that is not in this project, which number nothing: {}", lost.join(", ")));
    }
}

/// The scheme whose filter limits the next run; empty: all wires.
pub fn run_filter(ui: &mut egui::Ui, prj: &Project, name: &mut String) {
    let all: Vec<&DesignationScheme> = schemes::all(prj).into_iter().filter(|s| s.run_filter().is_some()).collect();
    // One removed elsewhere, or by an undo, is not chosen any more.
    if !all.iter().any(|s| s.name == *name) {
        name.clear();
    }
    ui.label(tr("Filter"));
    let shown = if name.is_empty() { tr("All wires").to_string() } else { name.clone() };
    egui::ComboBox::from_id_salt("run_filter").selected_text(shown).show_ui(ui, |ui| {
        ui.selectable_value(name, String::new(), tr("All wires"));
        for s in all {
            ui.selectable_value(name, s.name.clone(), &s.name).on_hover_text(&s.description);
        }
    }).response.on_hover_text(tr("Only the wires the filter of this scheme keeps are numbered, the others keep their numbers"));
}

#[cfg(test)]
mod tests;
