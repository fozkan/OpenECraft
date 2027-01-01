//! Project templates in the editor: the templates of the backstage (the bundled ones
//! and those of the user: the templates folder the command line shares, in the
//! browser the storage of the editor), the values asked for by a parametric template,
//! saving the project as a template and the Template pane (name, parameters, formulas
//! and the conditions of the pages).

use super::{edit_copy, keep_refusal, show_refusal, stale_list};
use crate::session::Session;
use openecraft_core::engine::{self, FieldValue, Op, TypedOp};
use openecraft_core::model::Project;
use openecraft_core::project_templates::{self as templates, TemplateFormula, TemplateParameter};
use openecraft_i18n::tr;
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu;
use openecraft_ui::table::{Column, Table, wrapped_cell_height};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Storage key of the templates of the user where there is no templates folder.
pub const STORAGE_KEY: &str = "project_templates";

#[derive(Default)]
pub struct TemplatesUi {
    pub open: bool,
    /// Templates of the user kept by the editor (browser).
    pub stored: Vec<Project>,
    /// The templates to choose from; read again after a change.
    pub library: Option<Vec<(Project, bool)>>,
    pub errors: Vec<String>,
    pub start: Option<Start>,
    pub save: Option<Save>,
    /// The names of the templates used lately, last first (`crate::recent`).
    pub recent: Vec<String>,
}

/// A template a project is started from: the name, creator and date of the project and
/// the values of the parameters of a parametric template.
pub struct Start {
    pub template: Project,
    pub values: BTreeMap<String, String>,
    pub name: String,
    /// Created by and the date of the new project.
    pub creator: String,
    pub date: String,
    /// The project takes up the US conventions (`openecraft_core::us::adopt`); off: metric and IEC.
    pub us: bool,
}

/// The project to save as a template.
pub struct Save {
    pub name: String,
    pub description: String,
}

impl TemplatesUi {
    /// With the templates of the user kept by the editor.
    pub fn new(stored: Vec<Project>) -> TemplatesUi {
        TemplatesUi { stored, ..Default::default() }
    }

    /// Reads the templates again when they are shown next.
    pub fn reload(&mut self) {
        self.library = None;
    }
}

/// Folder of the templates of the user; `None` in the browser.
pub fn folder() -> Option<PathBuf> {
    openecraft_client::places::templates_dir()
}

/// Where the pane keeps the reason of a refused click.
pub const ERROR_KEY: &str = "template_error";

/// A click of the pane that adds or removes a row: one undo step each.
pub enum Step {
    /// A new parameter, named after the number of the parameters.
    AddParameter,
    /// Removes the parameter of the row and the name; refused when the row holds another name now.
    DeleteParameter(usize, String),
    /// A new formula, named after the number of the formulas.
    AddFormula,
    /// Removes the formula of the row and the name; refused when the row holds another name now.
    DeleteFormula(usize, String),
}

/// The fields the pane edits: the template and the condition of every page.
pub struct Draft {
    pub template: templates::TemplateDefinition,
    pub conditions: Vec<String>,
}

/// The Template pane: the project as a template; true when the user asks to save it as a template. The fields
/// edit a copy that becomes an edit of the session while it is typed (one undo step when the typing ends); the
/// clicks that add or remove a row are steps of their own, a refused one shows its reason on top of the pane.
#[allow(clippy::too_many_lines)]
pub fn template_pane(session: &mut Session, ui: &mut egui::Ui) -> bool {
    show_refusal(ui, ERROR_KEY);
    let defaults: BTreeMap<String, String> = templates::values(&session.prj.template, &BTreeMap::new()).unwrap_or_default().into_iter().collect();
    let problems = templates::problems(&session.prj);
    let (name_hint, mut steps) = (session.prj.info.name.clone(), Vec::new());
    let mut prj = Draft { template: session.prj.template.clone(), conditions: session.prj.pages.iter().map(|p| p.condition.clone()).collect() };
    let mut save = false;
    egui::ScrollArea::vertical().id_salt("template_pane").auto_shrink([false, false]).show(ui, |ui| {
        ui.weak(tr("Parameters are asked for when a project is started from the template; formulas work out further values. Both fill {NAME} in the texts of the project. A page with a condition (REPORTS=yes) is left out when it does not hold."));
        ui.add_space(4.0);
        openecraft_ui::ui_kit::card(ui, |ui| {
            egui::Grid::new("template_info").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                ui.label(tr("Name"));
                ui.add(egui::TextEdit::singleline(&mut prj.template.name).hint_text(name_hint).desired_width(260.0));
                ui.end_row();
                ui.label(tr("Description"));
                ui.add(egui::TextEdit::singleline(&mut prj.template.description).desired_width(f32::INFINITY));
                ui.end_row();
            });
        });
        ui.add_space(6.0);
        openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::card_header_with(ui, tr("Parameters"), |ui| {
                if icons::text_button(ui, Icon::Plus, tr("Parameter")).clicked() {
                    steps.push(Step::AddParameter);
                }
            });
            let param_cols = [
                Column::new("name", tr("Name")),
                Column::new("label", tr("Label")),
                Column::new("unit", tr("Unit")),
                Column::new("default", tr("Default")),
                Column::new("choices", tr("Choices (separated by commas)")),
                Column::new("numeric", tr("Numeric")).fixed(64.0),
                Column::new("actions", "").fixed(32.0),
            ];
            let mut param_table = Table::new(ui, "template_parameters", &param_cols).max_height(260.0);
            let param_choices: Vec<String> = prj.template.parameters.iter().map(|p| p.choices.join(", ")).collect();
            if param_table.fit_all_requested() {
                param_table.fit_all_content(ui, |col| -> Vec<&str> {
                    match col {
                        0 => prj.template.parameters.iter().take(500).map(|p| p.name.as_str()).collect(),
                        1 => prj.template.parameters.iter().take(500).map(|p| p.label.as_str()).collect(),
                        2 => prj.template.parameters.iter().take(500).map(|p| p.unit.as_str()).collect(),
                        3 => prj.template.parameters.iter().take(500).map(|p| p.default.as_str()).collect(),
                        4 => param_choices.iter().take(500).map(String::as_str).collect(),
                        _ => Vec::new(),
                    }
                });
            } else if let Some(col) = param_table.auto_size_column() {
                match col {
                    0 => param_table.fit_content(ui, col, prj.template.parameters.iter().map(|p| p.name.as_str())),
                    1 => param_table.fit_content(ui, col, prj.template.parameters.iter().map(|p| p.label.as_str())),
                    2 => param_table.fit_content(ui, col, prj.template.parameters.iter().map(|p| p.unit.as_str())),
                    3 => param_table.fit_content(ui, col, prj.template.parameters.iter().map(|p| p.default.as_str())),
                    4 => param_table.fit_content(ui, col, param_choices.iter().map(String::as_str)),
                    _ => {}
                }
            }
            let mut param_order: Vec<usize> = (0..prj.template.parameters.len()).collect();
            if let Some(sort) = param_table.sort() {
                param_order.sort_by(|&a, &b| {
                    let cell = |i: usize| match sort.column {
                        0 => prj.template.parameters[i].name.as_str(),
                        1 => prj.template.parameters[i].label.as_str(),
                        2 => prj.template.parameters[i].unit.as_str(),
                        3 => prj.template.parameters[i].default.as_str(),
                        4 => param_choices[i].as_str(),
                        _ => "",
                    };
                    sort.compare(cell(a), cell(b))
                });
            }
            param_table.hold_order(ui, &mut param_order);
            param_table.show(ui, param_order.len(), |_, _| {}, |row_ui, mut row| {
                let i = param_order[row.index()];
                let p = &mut prj.template.parameters[i];
                let menu = row_menu::begin(row_ui, ("parameter", row_menu::content(p)));
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        let w = ui.available_width().max(40.0);
                        ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(w));
                    });
                });
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        let w = ui.available_width().max(40.0);
                        ui.add(egui::TextEdit::singleline(&mut p.label).desired_width(w));
                    });
                });
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        let w = ui.available_width().max(32.0);
                        ui.add(egui::TextEdit::singleline(&mut p.unit).desired_width(w));
                    });
                });
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        let w = ui.available_width().max(40.0);
                        ui.add(egui::TextEdit::singleline(&mut p.default).desired_width(w));
                    });
                });
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        let mut choices = p.choices.join(", ");
                        let w = ui.available_width().max(40.0);
                        if ui.add(egui::TextEdit::singleline(&mut choices).desired_width(w)).changed() {
                            p.choices = choices.split(',').map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect();
                        }
                    });
                });
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        ui.checkbox(&mut p.number, "");
                    });
                });
                row.col(|ui| {
                    if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                        steps.push(Step::DeleteParameter(i, p.name.clone()));
                    }
                });
                menu.end_at(row_ui, &[row.response().rect]);
            });
        });
        ui.add_space(6.0);
        openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::card_header_with(ui, tr("Formulas"), |ui| {
                if icons::text_button(ui, Icon::Plus, tr("Formula")).on_hover_text(tr("sqrt, abs, round(x, digits), ceil, floor, min, max, if(condition, then, else), step(x, limit, value, …, otherwise); & joins texts")).clicked() {
                    steps.push(Step::AddFormula);
                }
            });
            let form_cols = [
                Column::new("name", tr("Name")),
                Column::new("label", tr("Label")),
                Column::new("unit", tr("Unit")),
                Column::new("formula", tr("Formula")),
                Column::new("value", tr("Value")),
                Column::new("actions", "").fixed(32.0),
            ];
            let mut form_table = Table::new(ui, "template_formulas", &form_cols).max_height(260.0);
            let form_vals: Vec<String> = prj.template.formulas.iter().map(|f| defaults.get(&f.name).cloned().unwrap_or_default()).collect();
            if form_table.fit_all_requested() {
                form_table.fit_all_content(ui, |col| -> Vec<&str> {
                    match col {
                        0 => prj.template.formulas.iter().take(500).map(|f| f.name.as_str()).collect(),
                        1 => prj.template.formulas.iter().take(500).map(|f| f.label.as_str()).collect(),
                        2 => prj.template.formulas.iter().take(500).map(|f| f.unit.as_str()).collect(),
                        3 => prj.template.formulas.iter().take(500).map(|f| f.formula.as_str()).collect(),
                        4 => form_vals.iter().take(500).map(String::as_str).collect(),
                        _ => Vec::new(),
                    }
                });
            } else if let Some(col) = form_table.auto_size_column() {
                match col {
                    0 => form_table.fit_content(ui, col, prj.template.formulas.iter().map(|f| f.name.as_str())),
                    1 => form_table.fit_content(ui, col, prj.template.formulas.iter().map(|f| f.label.as_str())),
                    2 => form_table.fit_content(ui, col, prj.template.formulas.iter().map(|f| f.unit.as_str())),
                    3 => form_table.fit_content(ui, col, prj.template.formulas.iter().map(|f| f.formula.as_str())),
                    4 => form_table.fit_content(ui, col, form_vals.iter().map(String::as_str)),
                    _ => {}
                }
            }
            let mut form_order: Vec<usize> = (0..prj.template.formulas.len()).collect();
            if let Some(sort) = form_table.sort() {
                form_order.sort_by(|&a, &b| {
                    let cell = |i: usize| match sort.column {
                        0 => prj.template.formulas[i].name.as_str(),
                        1 => prj.template.formulas[i].label.as_str(),
                        2 => prj.template.formulas[i].unit.as_str(),
                        3 => prj.template.formulas[i].formula.as_str(),
                        4 => form_vals[i].as_str(),
                        _ => "",
                    };
                    sort.compare(cell(a), cell(b))
                });
            }
            form_table.hold_order(ui, &mut form_order);
            form_table.show(ui, form_order.len(), |_, _| {}, |row_ui, mut row| {
                let i = form_order[row.index()];
                let f = &mut prj.template.formulas[i];
                let menu = row_menu::begin(row_ui, ("formula", row_menu::content(f)));
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        let w = ui.available_width().max(40.0);
                        ui.add(egui::TextEdit::singleline(&mut f.name).desired_width(w));
                    });
                });
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        let w = ui.available_width().max(40.0);
                        ui.add(egui::TextEdit::singleline(&mut f.label).desired_width(w));
                    });
                });
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        let w = ui.available_width().max(32.0);
                        ui.add(egui::TextEdit::singleline(&mut f.unit).desired_width(w));
                    });
                });
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        let w = ui.available_width().max(40.0);
                        ui.add(egui::TextEdit::singleline(&mut f.formula).hint_text(tr("e.g. round(POWER_KW * 2, 1)")).desired_width(w));
                    });
                });
                row.col(|ui| {
                    ui.add(egui::Label::new(&form_vals[i]).truncate()).on_hover_text(&form_vals[i]);
                });
                row.col(|ui| {
                    if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                        steps.push(Step::DeleteFormula(i, f.name.clone()));
                    }
                });
                menu.end_at(row_ui, &[row.response().rect]);
            });
        });
        ui.add_space(6.0);
        openecraft_ui::ui_kit::card(ui, |ui| {
            openecraft_ui::ui_kit::card_header(ui, tr("Page conditions"));
            let page_cols = [
                Column::new("page", tr("Page")),
                Column::new("description", tr("Description")),
                Column::new("condition", tr("Condition")),
            ];
            let mut page_table = Table::new(ui, "template_pages", &page_cols).max_height(260.0);
            let page_count = session.prj.pages.len().min(prj.conditions.len());
            if page_table.fit_all_requested() {
                page_table.fit_all_content(ui, |col| -> Vec<&str> {
                    match col {
                        0 => session.prj.pages.iter().take(page_count).take(500).map(|pg| pg.name.as_str()).collect(),
                        1 => session.prj.pages.iter().take(page_count).take(500).map(|pg| pg.description.as_str()).collect(),
                        _ => prj.conditions.iter().take(page_count).take(500).map(String::as_str).collect(),
                    }
                });
            } else if let Some(col) = page_table.auto_size_column() {
                match col {
                    0 => page_table.fit_content(ui, col, session.prj.pages.iter().take(page_count).map(|pg| pg.name.as_str())),
                    1 => page_table.fit_content(ui, col, session.prj.pages.iter().take(page_count).map(|pg| pg.description.as_str())),
                    _ => page_table.fit_content(ui, col, prj.conditions.iter().take(page_count).map(String::as_str)),
                }
            }
            let mut page_order: Vec<usize> = (0..page_count).collect();
            if let Some(sort) = page_table.sort() {
                page_order.sort_by(|&a, &b| {
                    let cell = |i: usize| match sort.column {
                        0 => session.prj.pages[i].name.as_str(),
                        1 => session.prj.pages[i].description.as_str(),
                        _ => prj.conditions[i].as_str(),
                    };
                    sort.compare(cell(a), cell(b))
                });
            }
            let page_wrap = page_table.wrap();
            page_table.hold_order(ui, &mut page_order);
            page_table.show_wrapped(ui, page_order.len(), |ui, widths, base_height| {
                let font = egui::TextStyle::Body.resolve(ui.style());
                page_order.iter().map(|&i| {
                    let pg = &session.prj.pages[i];
                    [pg.name.as_str(), pg.description.as_str()].iter().enumerate().fold(base_height, |h, (c, txt)| {
                        let Some(&w) = widths.get(c) else { return h };
                        h.max(wrapped_cell_height(ui, txt, &font, w))
                    })
                }).collect()
            }, |_, _| {}, |_, mut row| {
                let i = page_order[row.index()];
                let pg = &session.prj.pages[i];
                let condition = &mut prj.conditions[i];
                row.col(|ui| {
                    let label = if page_wrap { egui::Label::new(&pg.name).wrap() } else { egui::Label::new(&pg.name).truncate() };
                    ui.add(label).on_hover_text(&pg.name);
                });
                row.col(|ui| {
                    let label = if page_wrap { egui::Label::new(&pg.description).wrap() } else { egui::Label::new(&pg.description).truncate() };
                    ui.add(label).on_hover_text(&pg.description);
                });
                row.col(|ui| {
                    ui.push_id(i, |ui| {
                        let w = ui.available_width().max(40.0);
                        ui.add(egui::TextEdit::singleline(condition).hint_text(tr("always")).desired_width(w));
                    });
                });
            });
        });
        ui.add_space(6.0);
        openecraft_ui::ui_kit::card(ui, |ui| {
            for p in &problems {
                ui.colored_label(crate::style::lock(), p);
            }
            save = icons::text_button(ui, Icon::Template, tr("Save as project template…")).clicked();
        });
    });
    let writes = session.prj.writes();
    let mut error = open_template(session, prj).err();
    let acted = !steps.is_empty() || session.prj.writes() != writes;
    for step in steps {
        if let Err(e) = template_step(session, step) {
            error = Some(e);
        }
    }
    keep_refusal(ui.ctx(), ERROR_KEY, error, acted);
    save
}

/// The template and the page conditions `after` instead of the project's, as an edit that stays open while the
/// user types: one undo step at the commit after the gesture.
pub fn open_template(session: &mut Session, after: Draft) -> Result<(), String> {
    let prj: &Project = &session.prj;
    let conditions_changed = prj.pages.len() != after.conditions.len() || prj.pages.iter().zip(&after.conditions).any(|(p, c)| p.condition != *c);
    let mut ops = Vec::new();
    if after.template != prj.template {
        ops.push(TypedOp::set_field(FieldValue::template(prj.template.clone()), FieldValue::template(after.template)));
    }
    if conditions_changed {
        // Only here the project is copied: the conditions are page fields, set by the pages' ids (old files may repeat them).
        let mut next = prj.clone();
        for (i, c) in after.conditions.into_iter().enumerate().take(prj.pages.len()).filter(|(i, c)| prj.pages[*i].condition != *c) {
            next.pages[i].condition = c;
        }
        ops.extend(engine::diff(prj, &next));
    }
    if ops.is_empty() {
        return Ok(());
    }
    session.apply_ops(ops.into_iter().map(Op::Typed).collect()).map_err(|e| e.to_string())
}

/// Runs the click `step` as one undo step (an edit still open is committed first); a refused one changes nothing.
pub fn template_step(session: &mut Session, step: Step) -> Result<(), String> {
    let stale = || Err(stale_list().to_string());
    match step {
        Step::AddParameter => edit_copy(session, "add_template_parameter", |prj| {
            let n = prj.template.parameters.len() + 1;
            prj.template.parameters.push(TemplateParameter { name: format!("PARAMETER{n}"), ..Default::default() });
            Ok(())
        }),
        Step::DeleteParameter(i, name) => edit_copy(session, "delete_template_parameter", |prj| {
            if prj.template.parameters.get(i).is_none_or(|p| p.name != name) {
                return stale();
            }
            prj.template.parameters.remove(i);
            Ok(())
        }),
        Step::AddFormula => edit_copy(session, "add_template_formula", |prj| {
            let n = prj.template.formulas.len() + 1;
            prj.template.formulas.push(TemplateFormula { name: format!("VALUE{n}"), formula: "0".into(), ..Default::default() });
            Ok(())
        }),
        Step::DeleteFormula(i, name) => edit_copy(session, "delete_template_formula", |prj| {
            if prj.template.formulas.get(i).is_none_or(|f| f.name != name) {
                return stale();
            }
            prj.template.formulas.remove(i);
            Ok(())
        }),
    }
}

/// The label of a parameter or formula in the current language, else its name.
pub fn label(label: &str, name: &str) -> String {
    if label.is_empty() { name.to_string() } else { templates::shown(label) }
}
