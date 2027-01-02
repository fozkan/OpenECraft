//! The dialog after an import of parts: what each part got from the file and what
//! could not be read, or why the file was not imported. It shows the parts in the
//! parts management and opens the bug report with what the import knows about the
//! file (`openecraft_edz::report`).

use super::*;
use crate::style::Level;
use egui::Color32;
use openecraft_edz::report::{PartFacts, Report};
use openecraft_ui::part_editor::size_text;

/// Height of the list of the imported parts.
pub const LIST_HEIGHT: f32 = 132.0;
/// Most the facts of a part take before they scroll.
pub const FACTS_HEIGHT: f32 = 260.0;

/// The dialog of the last import.
pub struct PartsImport {
    pub report: Report,
    /// The part whose facts are shown.
    pub selected: usize,
    /// What the import took from the EPLAN master data folder.
    pub found: openecraft_edz::master_data::Found,
    /// What a BMEcat catalog was read with.
    pub catalog: Option<Box<parts::CatalogParts>>,
}

impl PartsImport {
    pub fn new(report: Report) -> PartsImport {
        // The first part with a problem is what the user has to see.
        let selected = report.outcome.as_ref().ok().and_then(|parts| parts.iter().position(|p| !p.problems.is_empty())).unwrap_or(0);
        PartsImport { report, selected, found: Default::default(), catalog: None }
    }
}

/// What the user chose in the dialog.
#[derive(Clone, Debug, PartialEq)]
pub enum Chosen {
    Nothing,
    /// Show this part in the parts management.
    Show(String),
    ReportBug,
    /// Choose the EPLAN master data folder, or (false) stop using one.
    MasterData(bool),
    /// Choose the class of the imported parts.
    Classes,
    Close,
}

/// The result in one sentence and whether it is a failure.
pub fn headline(report: &Report) -> (Level, String) {
    match &report.outcome {
        Err(_) if report.source.name.is_empty() => (Level::Error, tr("The file could not be imported as parts.").to_string()),
        Err(_) => (Level::Error, tr_fmt!("{} could not be imported as parts.", report.source.name)),
        Ok(parts) => {
            let level = if report.with_problems() > 0 { Level::Warning } else { Level::Ok };
            match &parts[..] {
                [part] => (level, tr_fmt!("Imported {} into the parts database", part.number)),
                more => (level, tr_fmt!("Imported {} parts into the database", more.len())),
            }
        }
    }
}

/// The file: its name, what it is and its size.
pub fn file_line(report: &Report) -> String {
    let source = &report.source;
    let facts = format!("{} · {}", source.kind.title(), size_text(source.size as u64));
    if source.name.is_empty() {
        facts
    } else {
        format!("{} · {facts}", source.name)
    }
}

/// The message of the import for the list of messages: the headline, with the parts or
/// the reason as detail.
pub fn message(report: &Report) -> Message {
    let (level, text) = headline(report);
    let detail = match &report.outcome {
        Err(error) => error.clone(),
        Ok(parts) => {
            let mut detail = match &parts[..] {
                [part] => part.description.clone(),
                more => {
                    let mut numbers: Vec<&str> = more.iter().take(5).map(|p| p.number.as_str()).collect();
                    if more.len() > 5 {
                        numbers.push("…");
                    }
                    numbers.join(", ")
                }
            };
            if report.merged > 0 {
                detail = format!("{detail}\n{}", tr_fmt!("Merged with the parts already known: {}", report.merged));
            }
            detail
        }
    };
    Message { text, detail, level }
}

/// The facts of a part: what could not be read first, as it is what the user has to
/// know, then what the part got.
pub fn part_facts(ui: &mut egui::Ui, part: &PartFacts, warning: Color32) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(&part.number).strong().monospace());
        ui.label(&part.description);
    });
    if !part.problems.is_empty() {
        ui.label(RichText::new(tr("Problems")).strong().color(warning));
        for problem in &part.problems {
            ui.horizontal_wrapped(|ui| {
                icons::show(ui, Icon::Warning, 12.0);
                ui.label(RichText::new(problem.text()).color(warning));
            });
            for missing in problem.missing() {
                ui.label(missing.text()).on_hover_text(&missing.placement.reason);
            }
        }
        ui.add_space(4.0);
    }
    for item in &part.items {
        if item.missing() {
            ui.weak(item.text());
        } else {
            ui.horizontal(|ui| {
                icons::show(ui, Icon::Check, 12.0);
                ui.label(item.text());
            });
        }
    }
}

/// The EPLAN master data folder (desktop): which one, what the import took from it and
/// what it lacks.
pub fn master_data(ui: &mut egui::Ui, folder: Option<&std::path::Path>, found: &openecraft_edz::master_data::Found, warning: Color32) -> Chosen {
    let mut chosen = Chosen::Nothing;
    ui.horizontal_wrapped(|ui| {
        match folder {
            Some(folder) => ui.label(tr_fmt!("EPLAN master data: {}", folder.display())),
            None => ui.weak(tr("No EPLAN master data folder: symbols that macros only name stay unmapped.")),
        }
        .on_hover_text(tr("A folder of EPLAN symbol library exports (.esl, Master data › Symbols › Export); an import takes the definitions its macros lack from it"));
        if ui.small_button(tr("Choose folder…")).clicked() {
            chosen = Chosen::MasterData(true);
        }
        if folder.is_some() && ui.small_button(tr("Remove")).clicked() {
            chosen = Chosen::MasterData(false);
        }
    });
    if !found.definitions.is_empty() {
        ui.label(tr_fmt!("{} symbol definitions taken from the EPLAN master data", found.definitions.len()));
    }
    if let Some(error) = &found.error {
        ui.label(RichText::new(tr_fmt!("The EPLAN master data could not be read: {}", error)).color(warning));
    } else if folder.is_some() && !found.missing.is_empty() {
        ui.label(RichText::new(tr_fmt!("Not in the EPLAN master data: {}", found.missing.join(", "))).color(warning));
    }
    chosen
}

pub fn form(ui: &mut egui::Ui, import: &mut PartsImport, folder: Option<Option<&std::path::Path>>) -> Chosen {
    let dark = ui.visuals().dark_mode;
    let normal = ui.visuals().text_color();
    let warning = Level::Warning.color(dark, normal);
    let report = &import.report;
    let (level, text) = headline(report);
    ui.label(RichText::new(text).strong().color(level.color(dark, normal)));
    ui.weak(file_line(report));
    ui.add_space(4.0);
    let mut chosen = Chosen::Nothing;
    match &report.outcome {
        Err(error) => {
            ui.label(tr_fmt!("Reason: {}", error));
            if report.source.kind == openecraft_edz::report::Kind::Unknown {
                ui.label(tr("The file is none of the formats parts are read from: CSV, JSON, BMEcat, EPLAN XML, EDZ or the ZIP package of an enclosure configurator."));
            }
        }
        Ok(parts) => {
            if report.merged > 0 {
                ui.label(tr_fmt!("Merged with the parts already known: {}", report.merged));
            }
            if let Some(catalog) = &import.catalog {
                if !catalog.scheme.is_empty() {
                    ui.label(tr_fmt!("Read with the import scheme {}", catalog.scheme));
                }
                if let Some(error) = &catalog.tree_error {
                    ui.label(RichText::new(tr_fmt!("The classes cannot be read: {}", error)).color(warning));
                }
            }
            let problems = report.with_problems();
            if problems > 0 && parts.len() > 1 {
                ui.label(RichText::new(tr_fmt!("{} parts were not imported completely", problems)).color(warning));
            }
            import.selected = import.selected.min(parts.len().saturating_sub(1));
            if parts.len() > 1 {
                let row = ui.text_style_height(&egui::TextStyle::Body) + ui.spacing().item_spacing.y;
                egui::ScrollArea::vertical().id_salt("imported_parts").max_height(LIST_HEIGHT).auto_shrink([false, true]).show_rows(ui, row, parts.len(), |ui, rows| {
                    for i in rows {
                        let part = &parts[i];
                        let text = format!("{}   {}", part.number, part.description);
                        let text = if part.problems.is_empty() { RichText::new(text) } else { RichText::new(text).color(warning) };
                        if ui.add(egui::Button::selectable(import.selected == i, text).truncate()).clicked() {
                            import.selected = i;
                        }
                    }
                });
                ui.separator();
            }
            if let Some(part) = parts.get(import.selected) {
                egui::ScrollArea::vertical().id_salt("imported_facts").max_height(FACTS_HEIGHT).show(ui, |ui| part_facts(ui, part, warning));
            }
        }
    }
    if let Some(folder) = folder {
        ui.add_space(4.0);
        if let c @ Chosen::MasterData(_) = master_data(ui, folder, &import.found, warning) {
            chosen = c;
        }
    }
    let report = &import.report;
    if report.reportable() {
        ui.add_space(4.0);
        ui.weak(tr("A bug report takes along what the import knows about the file; the file itself is not sent."));
    }
    ui.separator();
    ui.horizontal(|ui| {
        if let Some(part) = report.outcome.as_ref().ok().and_then(|parts| parts.get(import.selected)) {
            if icons::text_button(ui, Icon::Parts, tr("Show in parts management")).clicked() {
                chosen = Chosen::Show(part.number.clone());
            }
            if icons::text_button(ui, Icon::Structure, tr("Choose class…")).on_hover_text(tr("Gives all imported parts a class and, by the import scheme, its product group")).clicked() {
                chosen = Chosen::Classes;
            }
        }
        if report.reportable() && icons::text_button(ui, Icon::Bug, tr("Report a bug…")).clicked() {
            chosen = Chosen::ReportBug;
        }
        if ui.button(tr("Close")).clicked() {
            chosen = Chosen::Close;
        }
    });
    chosen
}
