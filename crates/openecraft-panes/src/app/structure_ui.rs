//! Structure management window (IEC 81346): aspects of the pages, templates, the
//! letter codes of the device tags, the defined and used identifiers as a tree with
//! project-wide renaming, the codes of the page aspects (document kinds) in their
//! order, the page tree and the work areas.

use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_i18n::{tr, tr_fmt};
use super::{edit_copy, plugins_ui};
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::letter_codes::{self, LetterScheme};
use openecraft_core::page_tree::{self, Level};
use openecraft_core::structure::{self, Aspect, PageAspectKind, PageNumbers, Structures, PAGE_ASPECTS, TEMPLATES};
use egui::RichText;
use serde_json::json;
use std::collections::{BTreeSet, HashMap};

pub struct StructureUi {
    pub open: bool,
    pub template: usize,
    pub filter: String,
    pub new_aspect: Aspect,
    pub new_id: String,
    pub new_description: String,
    /// Identifier being renamed and the new name.
    pub renaming: Option<(Aspect, String, String)>,
    /// Identifiers whose levels below are hidden.
    pub collapsed: BTreeSet<(Aspect, String)>,
    /// Code of a page aspect being renamed and the new name.
    pub renaming_code: Option<(&'static PageAspectKind, String, String)>,
    pub new_code: String,
    pub new_code_description: String,
    /// Letter-code class whose code is being typed and the text so far.
    pub letter_code: Option<(String, String)>,
    pub letter_filter: String,
}

impl Default for StructureUi {
    fn default() -> Self {
        StructureUi {
            open: false,
            template: 0,
            filter: String::new(),
            new_aspect: Aspect::Function,
            new_id: String::new(),
            new_description: String::new(),
            renaming: None,
            collapsed: BTreeSet::new(),
            renaming_code: None,
            new_code: String::new(),
            new_code_description: String::new(),
            letter_code: None,
            letter_filter: String::new(),
        }
    }
}

pub enum Action {
    LoadTemplate,
    SaveTemplate,
    SortPages,
    /// A change of the project.
    Edit(Step),
}

/// A click of the pane that changes the project: one undo step each.
pub enum Step {
    /// Applies the template of the index: the aspects of the pages and its identifiers.
    Template(usize),
    /// Defines the identifiers used on pages and in device tags.
    DefineUsed,
    /// Removes the definitions no page or device uses.
    RemoveUnused,
    /// The aspects of the pages.
    Aspects(Vec<Aspect>),
    /// Switches a page aspect on or off (off removes its codes).
    PageAspect(&'static PageAspectKind, bool),
    /// Defines an identifier with the description, or gives a defined one the description.
    Define(Aspect, String, String),
    /// Removes the definition of an identifier.
    Remove(Aspect, String),
    /// Moves an identifier before another one of its level (None: to its end).
    Move(Aspect, String, Option<String>),
    /// Renames an identifier and the levels below it in the whole project.
    Rename(Aspect, String, String),
    /// Chooses the letter codes (none: the letters of the symbols).
    Letters(Option<LetterScheme>),
    /// Renames the devices whose letters do not fit the scheme.
    ConvertLetters(LetterScheme),
    /// Sets the code of a letter-code class (empty: none).
    LetterCode(String, String),
    /// Defines a code of a page aspect with the description.
    DefineCode(&'static PageAspectKind, String, String),
    /// Removes the definition of a code of a page aspect.
    RemoveCode(&'static PageAspectKind, String),
    /// Moves a code before another one (None: to the end).
    MoveCode(&'static PageAspectKind, String, Option<String>),
    /// Renames a code of a page aspect on all pages.
    RenameCode(&'static PageAspectKind, String, String),
    /// The levels of the page tree.
    PageTree(Vec<Level>),
    /// What page numbers count in.
    PageNumbers(PageNumbers),
    /// A new work area with a free name.
    AddWorkArea,
    /// Deletes the work area of the row and the name.
    DeleteWorkArea(usize, String),
    /// Adds the aspects, identifiers and work areas of a template file.
    MergeTemplate(Box<Structures>),
}

/// Sets the aspects and page aspects of `keys` by the command `set_structure_aspects`.
fn set_aspects(session: &mut Session, plugins: &Plugins, keys: Vec<&str>) -> Result<Option<String>, String> {
    let keys = keys.join(",");
    plugins_ui::run_named(session, plugins, "set_structure_aspects", json!({ "aspects": keys })).map(|_| None)
}

/// The structures `after` (the project's, edited) instead of the project's, as an edit that stays open while the
/// user types: one undo step at the commit after the gesture.
pub fn open_structures(session: &mut Session, after: Structures) -> Result<(), String> {
    if after == session.prj.structures {
        return Ok(());
    }
    // Made from the project's own field: the op fits.
    let op = TypedOp::set_field(FieldValue::structures(session.prj.structures.clone()), FieldValue::structures(after));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}

/// Runs the click `step` as one undo step; gives the message to show, if any. A step refused (a rename onto
/// released pages, a code that is not valid) gives the reason and changes nothing. A click that a command of the
/// structure plugin covers runs that command; renames (the released-pages prompt), templates, the choice of the
/// letter codes and deleting the work area of a row are steps of the pane.
pub fn structure_step(session: &mut Session, plugins: &Plugins, step: Step) -> Result<Option<String>, String> {
    let mut n = 0;
    match step {
        Step::Template(i) => {
            let Some(t) = TEMPLATES.get(i) else { return Ok(None) };
            edit_copy(session, "apply_structure_template", |prj| {
                n = structure::apply_template(&mut prj.structures, t);
                Ok(())
            })?;
            Ok(Some(tr_fmt!("{} structure identifiers added", n)))
        }
        Step::DefineUsed => {
            let answer = plugins_ui::run_named(session, plugins, "tidy_structure", json!({ "define_used": true }))?;
            Ok(Some(tr_fmt!("{} structure identifiers added", answer["defined"].as_u64().unwrap_or(0))))
        }
        Step::RemoveUnused => {
            let answer = plugins_ui::run_named(session, plugins, "tidy_structure", json!({ "define_used": false, "remove_unused": true }))?;
            Ok(Some(tr_fmt!("{} unused structure identifiers removed", answer["removed"].as_u64().unwrap_or(0))))
        }
        Step::Aspects(aspects) => {
            // The page aspects stay as they are: the command sets both.
            let s = &session.prj.structures;
            let keys: Vec<&str> = aspects.iter().map(|a| a.key()).chain(PAGE_ASPECTS.iter().filter(|k| s.page_aspect(k.key).is_some()).map(|k| k.key)).collect();
            set_aspects(session, plugins, keys)
        }
        Step::PageAspect(kind, on) => {
            // The aspects as stored (none: function and location) and the page aspects with `kind` switched.
            let s = &session.prj.structures;
            let pages = PAGE_ASPECTS.iter().filter(|k| if k.key == kind.key { on } else { s.page_aspect(k.key).is_some() });
            let keys: Vec<&str> = s.aspects.iter().map(|a| a.key()).chain(pages.map(|k| k.key)).collect();
            set_aspects(session, plugins, keys)
        }
        Step::Define(aspect, id, description) => plugins_ui::run_named(session, plugins, "define_structure", json!({ "aspect": aspect.key(), "id": id, "description": description })).map(|_| None),
        Step::Remove(aspect, id) => plugins_ui::run_named(session, plugins, "remove_structure", json!({ "aspect": aspect.key(), "id": id })).map(|_| None),
        Step::Move(aspect, id, before) => plugins_ui::run_named(session, plugins, "move_structure", plugins_ui::move_args(json!({ "aspect": aspect.key(), "id": id }), before)).map(|_| None),
        Step::Rename(aspect, old, new) => {
            edit_copy(session, "rename_structure", |prj| {
                n = openecraft_core::ops::rename_level(prj, aspect, &old, &new)?;
                Ok(())
            })?;
            Ok(Some(tr_fmt!("{} renamed: {} pages and devices", aspect.format(&old), n)))
        }
        Step::Letters(scheme) => edit_copy(session, "set_letter_codes", |prj| {
            prj.structures.letters = scheme.as_ref().map(letter_codes::stored);
            Ok(())
        })
        .map(|_| None),
        Step::ConvertLetters(scheme) => {
            edit_copy(session, "convert_letter_codes", |prj| {
                n = letter_codes::convert(prj, &scheme)?.len();
                Ok(())
            })?;
            Ok(Some(tr_fmt!("{} devices renamed", n)))
        }
        Step::LetterCode(class, code) => plugins_ui::run_named(session, plugins, "set_letter_code", json!({ "class": class, "code": code })).map(|_| None),
        Step::DefineCode(kind, id, description) => plugins_ui::run_named(session, plugins, "define_structure", json!({ "aspect": kind.key, "id": id, "description": description })).map(|_| None),
        Step::RemoveCode(kind, id) => plugins_ui::run_named(session, plugins, "remove_structure", json!({ "aspect": kind.key, "id": id })).map(|_| None),
        Step::MoveCode(kind, id, before) => plugins_ui::run_named(session, plugins, "move_structure", plugins_ui::move_args(json!({ "aspect": kind.key, "id": id }), before)).map(|_| None),
        Step::RenameCode(kind, old, new) => {
            let new = structure::check_code(kind, &new)?;
            edit_copy(session, "rename_structure", |prj| {
                n = structure::rename_code(prj, kind, &old, &new)?;
                Ok(())
            })?;
            Ok(Some(tr_fmt!("{} renamed: {} pages and devices", kind.format(&old), n)))
        }
        Step::PageTree(levels) => {
            let levels: Vec<&str> = levels.iter().map(|l| l.key()).collect();
            plugins_ui::run_named(session, plugins, "set_page_tree", json!({ "levels": levels.join(",") })).map(|_| None)
        }
        Step::PageNumbers(numbers) => {
            let numbers = match numbers {
                PageNumbers::PerSection => "per_section",
                PageNumbers::PerDesignation => "per_designation",
            };
            plugins_ui::run_named(session, plugins, "set_page_tree", json!({ "numbers": numbers })).map(|_| None)
        }
        Step::AddWorkArea => {
            let s = &session.prj.structures;
            let name = (1..).map(|n| tr_fmt!("Work area {}", n)).find(|n| s.work_area(n).is_none()).unwrap_or_default();
            plugins_ui::run_named(session, plugins, "set_work_area", json!({ "name": name })).map(|_| None)
        }
        Step::MergeTemplate(file) => {
            edit_copy(session, "apply_structure_template", |prj| {
                n = prj.structures.merge(&file);
                Ok(())
            })?;
            Ok(Some(tr_fmt!("{} structure identifiers added", n)))
        }
        // Not the command delete_work_area: it deletes every work area of the name, and old files may repeat names.
        Step::DeleteWorkArea(i, name) => edit_copy(session, "delete_work_area", |prj| {
            // The row clicked, unless the work areas changed since: then the first of the name.
            let areas = &mut prj.structures.work_areas;
            if let Some(i) = areas.get(i).is_some_and(|w| w.name == name).then_some(i).or_else(|| areas.iter().position(|w| w.name == name)) {
                areas.remove(i);
            }
            Ok(())
        })
        .map(|_| None),
    }
}

/// The code of every letter-code class in the project's scheme, editable: a changed code
/// makes the scheme the project's own.
pub fn letter_code_table(ui: &mut egui::Ui, st: &mut StructureUi, rows: &[letter_codes::CodeRow], action: &mut Option<Action>) {
    egui::CollapsingHeader::new(tr("Codes of the classes")).id_salt("letter_code_table").show(ui, |ui| {
        ui.weak(tr("A changed code makes the scheme the project's own; a project template passes it on. Devices keep their tags until they are renamed."));
        ui.add(egui::TextEdit::singleline(&mut st.letter_filter).hint_text(tr("Filter…")).desired_width(160.0));
        let f = st.letter_filter.to_lowercase();
        egui::ScrollArea::vertical().id_salt("letter_codes").max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
            egui::Grid::new("letter_code_grid").num_columns(3).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                ui.strong(tr("Class"));
                ui.strong(tr("Letters of the symbols"));
                ui.strong(tr("Code"));
                ui.end_row();
                for r in rows.iter().filter(|r| f.is_empty() || r.title.to_lowercase().contains(&f) || r.class.contains(&f)) {
                    ui.label(&r.title).on_hover_text(&r.class);
                    ui.label(RichText::new(&r.symbols).monospace());
                    let typing = st.letter_code.as_ref().filter(|(c, _)| *c == r.class).map(|(_, t)| t.clone());
                    let mut text = typing.clone().unwrap_or_else(|| r.code.clone().unwrap_or_default());
                    let resp = ui.add(egui::TextEdit::singleline(&mut text).font(egui::TextStyle::Monospace).desired_width(110.0).hint_text(tr("none")));
                    let resp = resp.on_hover_text(tr("Letters A to Z, further accepted codes after | (QA|FC); empty: the letters of the symbols"));
                    if resp.changed() {
                        st.letter_code = Some((r.class.clone(), text.clone()));
                    }
                    if resp.lost_focus() && typing.is_some() {
                        st.letter_code = None;
                        *action = Some(Action::Edit(Step::LetterCode(r.class.clone(), text)));
                    }
                    ui.end_row();
                }
            });
        });
    });
}

/// The codes of a page aspect: defined ones in their order (the order of the pages),
/// then the undefined ones in use.
/// Typing edits `structures`, the clicks become steps of `action`.
pub fn code_list(ui: &mut egui::Ui, st: &mut StructureUi, structures: &mut Structures, kind: &'static PageAspectKind, codes: &[structure::CodeUsage], action: &mut Option<Action>) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(format!("{} {}", kind.title(), kind.prefix)).strong());
        ui.label(tr("Classification"));
        // Read without adding the page aspect: a kind in use need not be switched on.
        let mut scheme = structures.page_aspect(kind.key).map(|p| p.scheme.clone()).unwrap_or_default();
        if ui.add(egui::TextEdit::singleline(&mut scheme).hint_text(tr("e.g. IEC 61355-1 (DCC)")).desired_width(160.0)).changed() {
            structures.page_aspect_mut(kind.key).scheme = scheme;
        }
    });
    let rows: Vec<&structure::CodeUsage> = codes.iter().filter(|u| u.kind == kind).collect();
    let defined: Vec<String> = rows.iter().filter(|u| u.defined).map(|u| u.id.clone()).collect();
    egui::ScrollArea::horizontal().id_salt(("structure_codes_scroll", kind.key)).auto_shrink([false, true]).show(ui, |ui| {
        egui::Grid::new(("structure_codes", kind.key)).num_columns(4).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
            ui.strong(tr("Code"));
            ui.strong(tr("Description"));
            ui.strong(tr("Pages"));
            ui.label("");
            ui.end_row();
            for r in rows {
                let menu = row_menu::begin(ui, ("code", kind.key, &r.id));
                match &mut st.renaming_code {
                    Some((k, old, new)) if *k == kind && *old == r.id => {
                        ui.horizontal(|ui| {
                            ui.label(kind.prefix);
                            ui.add(egui::TextEdit::singleline(new).desired_width(70.0));
                        });
                    }
                    _ => {
                        ui.label(RichText::new(kind.format(&r.id)).monospace().strong());
                    }
                }
                match structures.page_aspects.iter_mut().find(|p| p.key == kind.key).and_then(|p| p.entries.iter_mut().find(|c| c.id == r.id)) {
                    Some(c) => {
                        ui.add(egui::TextEdit::singleline(&mut c.description).min_size(egui::vec2(220.0, 0.0)));
                    }
                    None => {
                        ui.colored_label(crate::style::lock(), tr("not defined"));
                    }
                }
                ui.label(r.pages.to_string());
                ui.horizontal(|ui| {
                    if st.renaming_code.as_ref().is_some_and(|(k, old, _)| *k == kind && *old == r.id) {
                        if ui.button(tr("Rename")).on_hover_text(tr("Renames the code on all pages")).offered(tr("Rename")).clicked() {
                            if let Some((k, old, new)) = st.renaming_code.take() {
                                *action = Some(Action::Edit(Step::RenameCode(k, old, new)));
                            }
                        }
                        if icons::button(ui, Icon::Close, tr("Cancel")).clicked() {
                            st.renaming_code = None;
                        }
                        return;
                    }
                    if icons::button(ui, Icon::Markup, tr("Rename in the whole project")).clicked() {
                        st.renaming_code = Some((kind, r.id.clone(), r.id.clone()));
                    }
                    if !r.defined {
                        if icons::button(ui, Icon::Plus, tr("Define")).clicked() {
                            *action = Some(Action::Edit(Step::DefineCode(kind, r.id.clone(), String::new())));
                        }
                        return;
                    }
                    let at = defined.iter().position(|d| *d == r.id).unwrap_or(0);
                    if ui.add_enabled_ui(at > 0, |ui| icons::button(ui, Icon::ChevronUp, tr("Earlier in the order of the pages"))).inner.clicked() {
                        *action = Some(Action::Edit(Step::MoveCode(kind, r.id.clone(), Some(defined[at - 1].clone()))));
                    }
                    if ui.add_enabled_ui(at + 1 < defined.len(), |ui| icons::button(ui, Icon::ChevronDown, tr("Later in the order of the pages"))).inner.clicked() {
                        *action = Some(Action::Edit(Step::MoveCode(kind, r.id.clone(), defined.get(at + 2).cloned())));
                    }
                    if icons::button(ui, Icon::Delete, tr("Remove the definition (pages and devices keep the identifier)")).clicked() {
                        *action = Some(Action::Edit(Step::RemoveCode(kind, r.id.clone())));
                    }
                });
                ui.end_row();
                menu.end(ui);
            }
        });
    });
    ui.horizontal_wrapped(|ui| {
        ui.add(egui::TextEdit::singleline(&mut st.new_code).hint_text(tr("Code")).desired_width(70.0));
        ui.add(egui::TextEdit::singleline(&mut st.new_code_description).hint_text(tr("Description")).desired_width(200.0));
        let checked = structure::check_code(kind, &st.new_code);
        let id = checked.clone().unwrap_or_default();
        let free = !id.is_empty() && structures.code(kind.key, &id).is_none();
        if let Err(e) = &checked {
            ui.colored_label(crate::style::error(), e);
        }
        if ui.add_enabled_ui(free, |ui| icons::text_button(ui, Icon::Plus, tr("Add"))).inner.clicked() {
            *action = Some(Action::Edit(Step::DefineCode(kind, id, st.new_code_description.clone())));
            st.new_code.clear();
            st.new_code_description.clear();
        }
    });
}

/// The levels of the page tree, what page numbers count in and the sorting.
pub fn page_tree_settings(ui: &mut egui::Ui, structures: &Structures, action: &mut Option<Action>) {
    ui.label(RichText::new(tr("Page tree")).strong());
    ui.weak(tr("The levels of the pages grouped by structure: navigator, PDF bookmarks, table of contents and sorting. Without levels the pages are grouped by their whole designation."));
    let mut levels = page_tree::levels(structures);
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        let n = levels.len();
        let mut swap = None;
        let mut remove = None;
        for (i, l) in levels.iter().enumerate() {
            let menu = row_menu::begin(ui, ("page level", l.title()));
            let level = ui.group(|ui| {
                ui.label(format!("{} {}", l.prefix(), l.title()));
                if ui.add_enabled_ui(i > 0, |ui| icons::button(ui, Icon::Previous, tr("One level up"))).inner.clicked() {
                    swap = Some(i - 1);
                }
                if ui.add_enabled_ui(i + 1 < n, |ui| icons::button(ui, Icon::Next, tr("One level down"))).inner.clicked() {
                    swap = Some(i);
                }
                if icons::button(ui, Icon::Close, tr("Remove the level")).clicked() {
                    remove = Some(i);
                }
            });
            menu.end_at(ui, &[level.response.rect]);
        }
        if let Some(i) = swap {
            levels.swap(i, i + 1);
            changed = true;
        }
        if let Some(i) = remove {
            levels.remove(i);
            changed = true;
        }
        let free: Vec<Level> = Level::all().into_iter().filter(|l| !levels.contains(l)).collect();
        ui.add_enabled_ui(!free.is_empty(), |ui| {
            let r = icons::text_button(ui, Icon::Plus, tr("Add a level"));
            egui::Popup::menu(&r).show(|ui| {
                for l in free {
                    if ui.button(format!("{} {}", l.prefix(), l.title())).clicked() {
                        levels.push(l);
                        changed = true;
                        ui.close();
                    }
                }
            });
        });
    });
    if changed {
        *action = Some(Action::Edit(Step::PageTree(levels)));
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Page numbers count"));
        let mut numbers = structures.page_numbers;
        ui.radio_value(&mut numbers, PageNumbers::PerSection, tr("per section"));
        ui.radio_value(&mut numbers, PageNumbers::PerDesignation, tr("per designation (&EFS/1 and &EMA/1)"));
        if numbers != structures.page_numbers {
            *action = Some(Action::Edit(Step::PageNumbers(numbers)));
        }
        if icons::text_button(ui, Icon::Structure, tr("Sort pages by designation")).clicked() {
            *action = Some(Action::SortPages);
        }
    });
}

/// What the pane asks of the editor after drawing.
pub struct StructureOut {
    /// Why what was typed was refused.
    pub error: Option<String>,
    /// The click of the frame.
    pub action: Option<Action>,
}

/// Draws the pane on a copy of the structures and makes what was typed an open edit; the click is given back.
#[allow(clippy::too_many_lines)]
pub fn structure_pane(session: &mut Session, plugins: &Plugins, st: &mut StructureUi, ui: &mut egui::Ui) -> StructureOut {
    let mut action = None;
    let rows = structure::overview(&session.prj);
    let schemes: Vec<LetterScheme> = plugins.letter_schemes().cloned().collect();
    // From the analysis, which the check keeps up to date (not recomputed every frame).
    let not_fitting = session.analysis.issues.iter().filter(|i| i.check == "letter_codes").count();
    let codes = structure::code_overview(&session.prj);
    let letter_rows = letter_codes::code_rows(&session.prj);
    // Typing edits the copy (an open edit, see `open_structures`), the clicks become steps.
    let mut structures = session.prj.structures.clone();
    let structures = &mut structures;
    ui.scope(|ui| {
        egui::ScrollArea::vertical().id_salt("structure_pane").auto_shrink([false, false]).show(ui, |ui| {
            openecraft_ui::ui_kit::card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr("Template"));
                    egui::ComboBox::from_id_salt("structure_template").selected_text(tr(TEMPLATES[st.template].name)).show_ui(ui, |ui| {
                        for (i, t) in TEMPLATES.iter().enumerate() {
                            ui.selectable_value(&mut st.template, i, tr(t.name));
                        }
                    });
                    if ui.button(tr("Apply template")).on_hover_text(tr("Sets the aspects of the pages and adds the template's identifiers")).clicked() {
                        action = Some(Action::Edit(Step::Template(st.template)));
                    }
                    ui.separator();
                    if ui.button(tr("Load template…")).clicked() {
                        action = Some(Action::LoadTemplate);
                    }
                    if ui.button(tr("Save as template…")).on_hover_text(tr("Aspects, identifiers and work areas as a file for other projects")).clicked() {
                        action = Some(Action::SaveTemplate);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr("Aspects of the pages"));
                    let mut aspects = structures.page_aspects();
                    let mut changed = false;
                    for a in Aspect::ALL {
                        let mut on = aspects.contains(&a);
                        if ui.checkbox(&mut on, format!("{} {}", a.title(), a.prefix())).changed() {
                            changed = true;
                            if on {
                                aspects.push(a);
                            } else {
                                aspects.retain(|x| *x != a);
                            }
                        }
                    }
                    if changed {
                        aspects.sort();
                        action = Some(Action::Edit(Step::Aspects(aspects)));
                    }
                    for kind in PAGE_ASPECTS {
                        let mut on = structures.page_aspect(kind.key).is_some();
                        if ui.checkbox(&mut on, format!("{} {}", kind.title(), kind.prefix)).on_hover_text(tr("Part of the page designation only (=A1+CAB1&EFS/3): devices do not inherit it. Switching it off removes its codes")).changed() {
                            action = Some(Action::Edit(Step::PageAspect(kind, on)));
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr("Letter codes"));
                    let current = structures.letters.as_ref().map(letter_codes::resolve);
                    let shown = current.as_ref().map_or_else(|| tr("Letters of the symbols (not checked)").to_string(), letter_codes::title);
                    egui::ComboBox::from_id_salt("letter_scheme").selected_text(shown).width(260.0).show_ui(ui, |ui| {
                        if ui.selectable_label(current.is_none(), tr("Letters of the symbols (not checked)")).clicked() && current.is_some() {
                            action = Some(Action::Edit(Step::Letters(None)));
                        }
                        if let Some(c) = current.as_ref().filter(|c| !schemes.iter().any(|s| s.name == c.name)) {
                            ui.selectable_label(true, letter_codes::title(c)).on_hover_text(letter_codes::description(c));
                        }
                        for s in &schemes {
                            let on = current.as_ref().is_some_and(|c| c.name == s.name);
                            if ui.selectable_label(on, letter_codes::title(s)).on_hover_text(letter_codes::description(s)).clicked() && !on {
                                action = Some(Action::Edit(Step::Letters(Some(s.clone()))));
                            }
                        }
                    })
                    .response
                    .on_hover_text(tr("New devices get the letters of the scheme; the check compares the tags with it"));
                    if let Some(c) = &current {
                        if not_fitting > 0 {
                            ui.colored_label(crate::style::lock(), tr_fmt!("{} devices do not fit", not_fitting));
                            if icons::text_button(ui, Icon::Renumber, tr("Rename devices")).on_hover_text(tr("Gives the devices whose letters do not fit the code of their class (all their functions); a tag that is taken gets the next number")).clicked() {
                                action = Some(Action::Edit(Step::ConvertLetters(c.clone())));
                            }
                        } else {
                            ui.weak(tr("All devices fit"));
                        }
                    }
                });
                letter_code_table(ui, st, &letter_rows, &mut action);
            });
            ui.add_space(6.0);

            openecraft_ui::ui_kit::card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    openecraft_ui::ui_kit::card_header(ui, tr("Identifiers"));
                    ui.add(egui::TextEdit::singleline(&mut st.filter).hint_text(tr("Filter…")).desired_width(120.0));
                    if ui.button(tr("Define all used")).on_hover_text(tr("Adds the identifiers used on pages and in device tags")).clicked() {
                        action = Some(Action::Edit(Step::DefineUsed));
                    }
                    if ui.button(tr("Remove unused")).on_hover_text(tr("Removes the definitions no page or device uses")).clicked() {
                        action = Some(Action::Edit(Step::RemoveUnused));
                    }
                });
                let f = st.filter.to_lowercase();
                egui::ScrollArea::both().id_salt("structure_ids").max_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
                    egui::Grid::new("structure_grid").num_columns(5).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                        ui.strong(tr("Identifier"));
                        ui.strong(tr("Description"));
                        ui.strong(tr("Pages"));
                        ui.strong(tr("Devices"));
                        ui.label("");
                        ui.end_row();
                        // The identifiers as a tree of their levels (A1 › .P2); a filter lists the matches flat.
                        let tree = structure::tree_rows(&rows);
                        // The identifiers of each level in their order, for moving one among them.
                        let parent = |a: Aspect, id: &str| structure::levels(a, id).into_iter().rev().nth(1);
                        let mut siblings: HashMap<(Aspect, Option<String>), Vec<&String>> = HashMap::new();
                        for (_, a, id, _) in &tree {
                            siblings.entry((*a, parent(*a, id))).or_default().push(id);
                        }
                        let mut hidden: Option<(Aspect, usize)> = None;
                        for (i, (depth, aspect, id, own)) in tree.iter().enumerate() {
                            let menu = row_menu::begin(ui, ("identifier", aspect, id));
                            let (aspect, depth) = (*aspect, *depth);
                            let r = own.map(|k| &rows[k]);
                            let ident = aspect.format(id);
                            if !f.is_empty() {
                                let desc = r.map_or("", |r| r.description.as_str());
                                if !ident.to_lowercase().contains(&f) && !desc.to_lowercase().contains(&f) {
                                    continue;
                                }
                            } else {
                                if let Some((a, d)) = hidden {
                                    if a == aspect && depth > d {
                                        continue;
                                    }
                                    hidden = None;
                                }
                                if st.collapsed.contains(&(aspect, id.clone())) {
                                    hidden = Some((aspect, depth));
                                }
                            }
                            let children = f.is_empty() && tree.get(i + 1).is_some_and(|n| n.1 == aspect && n.0 > depth);
                            let depth = if f.is_empty() { depth } else { 0 };
                            match &mut st.renaming {
                                Some((a, old, new)) if *a == aspect && old == id => {
                                    ui.horizontal(|ui| {
                                        ui.label(aspect.prefix());
                                        ui.add(egui::TextEdit::singleline(new).desired_width(90.0));
                                    });
                                }
                                _ => {
                                    ui.horizontal(|ui| {
                                        ui.add_space(depth as f32 * 14.0);
                                        let key = (aspect, id.clone());
                                        let closed = st.collapsed.contains(&key);
                                        if children {
                                            let (icon, tip) = if closed { (Icon::ChevronRight, tr("Show the levels below")) } else { (Icon::ChevronDown, tr("Hide the levels below")) };
                                            if icons::button(ui, icon, tip).clicked() {
                                                if closed {
                                                    st.collapsed.remove(&key);
                                                } else {
                                                    st.collapsed.insert(key);
                                                }
                                            }
                                        } else if f.is_empty() {
                                            // In line with the identifiers that have a chevron.
                                            ui.add_space(ui.spacing().interact_size.y + ui.spacing().item_spacing.x);
                                        }
                                        let levels = structure::levels(aspect, id);
                                        let text = match levels.iter().rev().nth(1).filter(|_| depth > 0) {
                                            Some(above) => id[above.len()..].to_string(),
                                            None => ident.clone(),
                                        };
                                        ui.label(RichText::new(text).monospace().strong()).on_hover_text(format!("{ident}  {}", aspect.title()));
                                    });
                                }
                            }
                            match structures.segments.iter_mut().find(|e| e.defined && e.aspect == aspect && e.identifier == *id) {
                                Some(e) => {
                                    ui.add(egui::TextEdit::singleline(&mut e.description).min_size(egui::vec2(220.0, 0.0)));
                                }
                                None => {
                                    ui.colored_label(crate::style::lock(), tr("not defined"));
                                }
                            }
                            ui.label(r.map(|r| r.pages.to_string()).unwrap_or_default());
                            ui.label(r.map(|r| r.devices.to_string()).unwrap_or_default());
                            ui.horizontal(|ui| {
                                let renaming = st.renaming.as_ref().is_some_and(|(a, old, _)| *a == aspect && old == id);
                                if renaming {
                                    if ui.button(tr("Rename")).on_hover_text(tr("Renames the identifier and the levels below it on all pages and in all device tags")).offered(tr("Rename")).clicked() {
                                        if let Some((a, old, new)) = st.renaming.take() {
                                            action = Some(Action::Edit(Step::Rename(a, old, new)));
                                        }
                                    }
                                    if icons::button(ui, Icon::Close, tr("Cancel")).clicked() {
                                        st.renaming = None;
                                    }
                                } else {
                                    if icons::button(ui, Icon::Markup, tr("Rename in the whole project")).clicked() {
                                        st.renaming = Some((aspect, id.clone(), id.clone()));
                                    }
                                    let level = siblings.get(&(aspect, parent(aspect, id))).map_or(&[][..], Vec::as_slice);
                                    let at = level.iter().position(|s| *s == id).unwrap_or(0);
                                    // Among the rows of the level, which a filter hides.
                                    let movable = f.is_empty() && structures.segment(aspect, id).is_some();
                                    if ui.add_enabled_ui(movable && at > 0, |ui| icons::button(ui, Icon::ChevronUp, tr("Move up"))).inner.clicked() {
                                        action = Some(Action::Edit(Step::Move(aspect, id.clone(), Some(level[at - 1].clone()))));
                                    }
                                    if ui.add_enabled_ui(movable && at + 1 < level.len(), |ui| icons::button(ui, Icon::ChevronDown, tr("Move down"))).inner.clicked() {
                                        action = Some(Action::Edit(Step::Move(aspect, id.clone(), level.get(at + 2).map(|s| s.to_string()))));
                                    }
                                    if structures.entry(aspect, id).is_none() {
                                        if icons::button(ui, Icon::Plus, tr("Define")).clicked() {
                                            action = Some(Action::Edit(Step::Define(aspect, id.clone(), String::new())));
                                        }
                                    } else if icons::button(ui, Icon::Delete, tr("Remove the definition (pages and devices keep the identifier)")).clicked() {
                                        action = Some(Action::Edit(Step::Remove(aspect, id.clone())));
                                    }
                                }
                            });
                            ui.end_row();
                            menu.end(ui);
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    egui::ComboBox::from_id_salt("structure_new_aspect").selected_text(st.new_aspect.title()).show_ui(ui, |ui| {
                        for a in Aspect::ALL {
                            ui.selectable_value(&mut st.new_aspect, a, format!("{} {}", a.prefix(), a.title()));
                        }
                    });
                    ui.add(egui::TextEdit::singleline(&mut st.new_id).hint_text(tr("Identifier")).desired_width(90.0));
                    ui.add(egui::TextEdit::singleline(&mut st.new_description).hint_text(tr("Description")).desired_width(200.0));
                    let checked = structure::check_identifier(st.new_aspect, &st.new_id);
                    let id = checked.clone().unwrap_or_default();
                    let free = !id.is_empty() && structures.entry(st.new_aspect, &id).is_none();
                    if let Err(e) = &checked {
                        ui.colored_label(crate::style::error(), e);
                    }
                    if ui.add_enabled_ui(free, |ui| icons::text_button(ui, Icon::Plus, tr("Add"))).inner.clicked() {
                        action = Some(Action::Edit(Step::Define(st.new_aspect, id, st.new_description.clone())));
                        st.new_id.clear();
                        st.new_description.clear();
                    }
                });
                if structures.entries().next().is_some() {
                    ui.weak(tr("Identifiers in use that are not defined are reported by the check."));
                }
            });
            ui.add_space(6.0);
            let kinds: Vec<&'static PageAspectKind> = PAGE_ASPECTS.iter().filter(|k| structures.page_aspect(k.key).is_some() || codes.iter().any(|u| u.kind == *k)).collect();
            for kind in kinds {
                openecraft_ui::ui_kit::card(ui, |ui| {
                    code_list(ui, st, structures, kind, &codes, &mut action);
                });
                ui.add_space(6.0);
            }
            openecraft_ui::ui_kit::card(ui, |ui| {
                page_tree_settings(ui, structures, &mut action);
            });
            ui.add_space(6.0);

            openecraft_ui::ui_kit::card(ui, |ui| {
                openecraft_ui::ui_kit::card_header(ui, tr("Work areas"));
                ui.weak(tr("A work area limits the pages and devices in the navigator to a part of the project. Filters: empty = any, * = any characters; A1 also covers A1.2."));
                egui::ScrollArea::horizontal().id_salt("work_areas_scroll").auto_shrink([false, true]).show(ui, |ui| {
                    egui::Grid::new("work_areas").num_columns(Aspect::ALL.len() + 2).striped(true).show(ui, |ui| {
                        ui.strong(tr("Name"));
                        for a in Aspect::ALL {
                            ui.strong(format!("{} {}", a.title(), a.prefix()));
                        }
                        ui.label("");
                        ui.end_row();
                        for (i, w) in structures.work_areas.iter_mut().enumerate() {
                            let menu = row_menu::begin(ui, ("work area", row_menu::content(w)));
                            ui.add(openecraft_ui::ui_kit::text_field(ui, &mut w.name, 120.0));
                            for a in Aspect::ALL {
                                ui.add(egui::TextEdit::singleline(w.filter.get_mut(a)).desired_width(80.0));
                            }
                            if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                                action = Some(Action::Edit(Step::DeleteWorkArea(i, w.name.clone())));
                            }
                            ui.end_row();
                            menu.end(ui);
                        }
                    });
                });
                if icons::text_button(ui, Icon::Plus, tr("Work area")).clicked() {
                    action = Some(Action::Edit(Step::AddWorkArea));
                }
            });
        });
    });
    let error = open_structures(session, std::mem::take(structures)).err();
    StructureOut { error, action }
}
