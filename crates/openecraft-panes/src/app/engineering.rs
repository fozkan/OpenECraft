//! Engineering windows: macros, terminal strips, PLC overview and marking.

use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_ui::table::{Column as TableColumn, Table as UiTable, wrapped_cell_height};
use openecraft_i18n::{tr, tr_fmt};
use crate::editor::{EguiDraw, Palette};
use crate::session::Session;
use super::member_numbers_ui::CardOut;
use super::remote_ui::kept;
use super::replace_symbol::Outside;
use openecraft_api::Plugins;
use openecraft_core::collab::{kept_boxes, ReadOnly};
use crate::insert_center::{CatalogNode, Entry};
use openecraft_core::macro_class::{MacroClassExt, VARIANT};
use openecraft_core::macros::{self, Macro, MacroKind, MacroLibrary};
use openecraft_core::store::library_sync;
use openecraft_core::properties::PropDef;
use openecraft_core::model::*;
use openecraft_core::ops::Clip;
use openecraft_core::render::{self, Draw, Ink};
use openecraft_core::member_order::{Move, SortBy};
use openecraft_core::marking::{self, Category, Column, Scheme};
use openecraft_core::{item_numbers, macro_boxes, plc, strips, symbols};
use egui::{vec2, RichText};
use std::collections::BTreeMap;
use std::sync::Arc;

pub mod representations;
pub mod steps;
use steps::{Open, Step};

#[derive(Default)]
pub struct EngineeringUi {
    pub show_macros: bool,
    pub macro_filter: String,
    /// The macro list as the tree of the Insert center (`insert_center::macro_tree`).
    pub macro_tree: crate::insert_center::CatalogCache,
    /// Name of the selected macro.
    pub macro_sel: Option<String>,
    /// Placeholder values for the next insertion.
    pub macro_values: BTreeMap<String, String>,
    /// The selected macro with those values.
    pub macro_checked: super::macro_class_ui::Checked,
    /// Macro waiting for its name (save dialog) and the variant to save it as.
    pub saving: Option<Macro>,
    /// It was made of a drawing file: its handle is entered, not clicked.
    pub saving_drawing: bool,
    /// Macro to insert once the question about its missing property definitions is answered.
    pub accepting: Option<(Macro, Vec<PropDef>)>,
    pub saving_variant: String,
    /// Variant of the selected macro.
    pub macro_variant: String,
    pub show_strips: bool,
    pub show_potentials: bool,
    pub strip: String,
    /// The marked terminals and the numbering of the strip.
    pub numbering: super::member_numbers_ui::NumberingUi,
    /// Joined terminals take falling levels: the first one is on the top level.
    pub falling: bool,
    /// The kind of jumper lines of the drawing become (none: saddle jumpers).
    pub drawn_kind: Option<JumperKind>,
    /// The tag typed for a new terminal strip (New terminal strip dialog).
    pub new_strip: Option<String>,
    /// The Generate terminals dialog.
    pub generate: Option<super::terminal_gen_ui::GenerateUi>,
    /// The Optimize terminals drawn in pieces dialog.
    pub optimize: Option<super::terminal_optimize_ui::OptimizeUi>,
    pub show_plc: bool,
    pub card: String,
    pub show_revisions: bool,
    pub show_marking: bool,
    /// What working sections keep of the card shown, and of the macro boxes.
    pub card_kept: super::remote_ui::Answers,
    pub boxes_kept: super::remote_ui::Answers,
    /// The text the list of the macro boxes is filtered by.
    pub boxes_filter: String,
    /// The state the list shows (none: every one), and whether its tree goes by page instead of by macro.
    pub boxes_state: Option<macro_boxes::State>,
    pub boxes_by_page: bool,
    /// The macro box whose data are open in the list.
    pub box_data: Option<BoxForm>,
    /// The update scheme chosen above the list, by its name; empty: every box.
    pub update_scheme: String,
}

/// The version, source and description of a macro box as typed so far.
pub struct BoxForm {
    pub id: u64,
    /// What the box stated when the form was opened: one that states something else now (undo, another project) closes it.
    was: (macros::MacroData, String),
    data: macros::MacroData,
    description: String,
}

impl BoxForm {
    fn of(b: &macro_boxes::MacroBox) -> Self {
        BoxForm { id: b.id, was: (b.data.clone(), b.description.clone()), data: b.data.clone(), description: b.description.clone() }
    }

    fn is_of(&self, b: &macro_boxes::MacroBox) -> bool {
        self.id == b.id && self.was.0 == b.data && self.was.1 == b.description
    }
}

pub enum MacroAction {
    Insert(usize),
    Export,
    Import,
    /// The outdated boxes of the macro given, of every macro without one, and of the update scheme given.
    UpdateBoxes { name: Option<String>, scheme: Option<macro_box::MacroUpdateScheme> },
    /// The update scheme of this name is opened in the pane of the schemes; empty: a new one.
    EditScheme(String),
    GotoBox(usize, u64),
    SaveBox(steps::BoxAt),
    RemoveBox(steps::BoxAt),
    /// The selection of the open page goes into the box, or out of it (`true`).
    BoxItems { id: u64, release: bool },
    /// The box gets this version, source and description.
    BoxData { id: u64, data: macros::MacroData, description: String },
}

/// What the window does after the Macros pane.
#[derive(Default)]
pub struct MacrosOut {
    /// Asks for the name of a new macro: the whole page (`true`) or the selection.
    pub save: Option<bool>,
    pub action: Option<MacroAction>,
    /// The macro of the library to take a further representation type into, and the type.
    pub take: Option<(usize, &'static str)>,
    /// Why changes of the parameters, combinations or bindings of the macro were refused.
    pub refused: Vec<String>,
}

/// A category of the macro list and the levels below it.
fn macro_node(ui: &mut egui::Ui, lib: &MacroLibrary, selected: Option<&str>, node: &CatalogNode, searching: bool, pick: &mut Option<String>) {
    openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(RichText::new(&node.title).strong()).default_open(true).open(searching.then_some(true)), ("mcat", &node.prefix), |ui| {
        for child in &node.children {
            macro_node(ui, lib, selected, child, searching, pick);
        }
        for (_, e) in &node.items {
            if let Entry::Macro(name) = e {
                macro_row(ui, lib, selected, name, pick);
            }
        }
    });
}

/// A macro of the macro list; a click selects it.
fn macro_row(ui: &mut egui::Ui, lib: &MacroLibrary, selected: Option<&str>, name: &str, pick: &mut Option<String>) {
    let Some(m) = lib.get(name) else { return };
    let icon = if m.is_page() { "🗋" } else { "☐" };
    let sel = selected == Some(name);
    if ui.selectable_label(sel, format!("{icon} {}", m.name)).on_hover_text(&m.description).opens("macros", name, sel).clicked() {
        *pick = Some(m.name.clone());
    }
}

/// The rows of a grid for the description, the version and the source of a macro.
pub fn data_fields(ui: &mut egui::Ui, data: &mut macros::MacroData, description: &mut String) {
    ui.label(tr("Description"));
    ui.text_edit_multiline(description);
    ui.end_row();
    ui.label(tr("Version"));
    ui.text_edit_singleline(&mut data.version).on_hover_text(tr("Version of the macro, e.g. 1.2"));
    ui.end_row();
    ui.label(tr("Source project"));
    ui.text_edit_singleline(&mut data.source_project).on_hover_text(tr("Project the macro was made in"));
    ui.end_row();
    ui.label(tr("Source"));
    ui.text_edit_singleline(&mut data.reference).on_hover_text(tr("Source of the macro, e.g. a drawing number"));
    ui.end_row();
}

/// The form of the data of a macro box below its row, while it is open; gives what to do once it is applied.
fn box_form(ui: &mut egui::Ui, form: &mut BoxForm) -> Option<MacroAction> {
    egui::Grid::new(("boxdata", form.id)).num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| data_fields(ui, &mut form.data, &mut form.description));
    ui.button(tr("Apply")).clicked().then(|| MacroAction::BoxData { id: form.id, data: form.data.clone(), description: form.description.clone() })
}

/// A placed macro in the list: the place of its page, its id, the name of its macro and its state.
type Placed = (usize, u64, String, macro_boxes::State);

/// A level of the tree of the macro boxes: a macro by its name, or a page by its id (0: a macro) with its full name.
struct BoxLevel<'a> {
    page: u64,
    name: String,
    boxes: Vec<&'a Placed>,
}

/// How the list of the macro boxes names a state.
fn state_name(state: macro_boxes::State) -> &'static str {
    match state {
        macro_boxes::State::Current => tr("current"),
        macro_boxes::State::Outdated => tr("changed in the library"),
        macro_boxes::State::Missing => tr("not in the library"),
    }
}

/// The levels of the tree of the macro boxes `boxes`, which are in the order of the pages, with those of the state `state`
/// (none: every one) whose macro, page or state has the text `wanted` (lower case, empty: every one). Macros are sorted
/// by name, pages stay in the order of the project.
fn box_levels<'a>(prj: &Project, boxes: &'a [Placed], by_page: bool, state: Option<macro_boxes::State>, wanted: &str) -> Vec<BoxLevel<'a>> {
    let has = |text: &str| text.to_lowercase().contains(wanted);
    let mut levels: BTreeMap<(usize, &str), Vec<&Placed>> = BTreeMap::new();
    for b in boxes {
        let (page, _, name, now) = b;
        if state.is_none_or(|s| s == *now) && (wanted.is_empty() || has(name) || has(state_name(*now)) || has(&prj.page_full_name(&prj.pages[*page]))) {
            levels.entry(if by_page { (*page, "") } else { (0, name.as_str()) }).or_default().push(b);
        }
    }
    let level = |((page, name), boxes): ((usize, &str), _)| {
        let pg = &prj.pages[page];
        let (page, name) = if by_page { (pg.id, tr_fmt!("Page {}", prj.page_full_name(pg))) } else { (0, name.to_string()) };
        BoxLevel { page, name, boxes }
    };
    let mut levels: Vec<BoxLevel> = levels.into_iter().map(level).collect();
    if !by_page {
        levels.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    }
    levels
}

/// The filter of the list of the macro boxes, and how its tree goes.
fn box_filter(ui: &mut egui::Ui, st: &mut EngineeringUi) {
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut st.boxes_filter).hint_text(tr("Filter…")).desired_width(200.0)).on_hover_text(tr("Macro, page or state"));
        ui.selectable_value(&mut st.boxes_by_page, false, tr("By macro"));
        ui.selectable_value(&mut st.boxes_by_page, true, tr("By page"));
    });
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut st.boxes_state, None, tr("All states"));
        for state in [macro_boxes::State::Current, macro_boxes::State::Outdated, macro_boxes::State::Missing] {
            ui.selectable_value(&mut st.boxes_state, Some(state), state_name(state));
        }
    });
}

/// The choice of the update scheme `chosen` above the list of the macro boxes; gives the one chosen, and nothing for one
/// the project does not have any more, as after an undo: then nothing is updated until another one is chosen.
fn scheme_row<'a>(ui: &mut egui::Ui, prj: &'a Project, chosen: &mut String, action: &mut Option<MacroAction>) -> Result<Option<&'a macro_box::MacroUpdateScheme>, ()> {
    let schemes = macro_boxes::schemes::schemes(prj);
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Update scheme"));
        // Buttons, as a list that opens would close the menu it is in.
        ui.selectable_value(chosen, String::new(), tr("All macro boxes"));
        for s in &schemes {
            ui.selectable_value(chosen, s.name.clone(), &s.name);
        }
        let known = schemes.iter().any(|s| s.name == *chosen);
        if ui.small_button(if known { tr("Edit scheme…") } else { tr("New scheme…") }).clicked() {
            *action = Some(MacroAction::EditScheme(if known { chosen.clone() } else { String::new() }));
        }
    });
    if chosen.is_empty() {
        return Ok(None);
    }
    let Some(scheme) = schemes.into_iter().find(|s| s.name == *chosen) else {
        ui.colored_label(crate::style::warning(), tr_fmt!("No update scheme {}", chosen));
        return Err(());
    };
    let unmatched = macro_boxes::schemes::unmatched(prj, scheme);
    if !unmatched.is_empty() {
        ui.colored_label(crate::style::warning(), tr_fmt!("Nothing in the project fits: {}", unmatched.join(", ")));
    }
    Ok(Some(scheme))
}

/// The Macros pane: the library with the macro selected in it, changed in place. `selection`: something is selected
/// on the page. `source`: where a further representation type comes from. `sections`: what working sections keep off the
/// project; the boxes there stay as they are, which the update tells before.
#[allow(clippy::too_many_lines)]
pub fn macros_pane(session: &Session, lib: &mut MacroLibrary, st: &mut EngineeringUi, selection: bool, source: &representations::Source, sections: &[Arc<ReadOnly>], ui: &mut egui::Ui) -> MacrosOut {
    use openecraft_ui::ui_kit::{card, card_header, toolbar};
    let mut out = MacrosOut::default();
    let (mut delete, mut delete_variant) = (None, None);
    let mut number: Option<(String, String)> = None;
    // The library changes without the project: the answers are those of one time over a button.
    let (mut answers, mut asked) = (std::mem::take(&mut st.boxes_kept), false);
    // The macro clicked in the list and the changes of the one shown.
    let (mut pick, mut changes) = (None, None);
    let can_save_selection = selection && session.prj.pages[session.page].kind == PageKind::Schematic;
    ui.scope(|ui| {
        toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::TextEdit::singleline(&mut st.macro_filter).hint_text(tr("Filter…")).desired_width(160.0));
                if ui.add_enabled_ui(can_save_selection, |ui| icons::text_button(ui, Icon::Save, tr("Save selection as macro…"))).inner.clicked() {
                    out.save = Some(false);
                }
                if ui.button(tr("Save page as macro…")).on_hover_text(tr("Several pages marked in the page list become one macro")).clicked() {
                    out.save = Some(true);
                }
                ui.menu_button(tr("Library"), |ui| {
                    if ui.button(tr("Export macros (JSON)…")).clicked() {
                        out.action = Some(MacroAction::Export);
                    }
                    if ui.button(tr("Import macros…")).on_hover_text(tr("A DXF or DWG drawing becomes a macro")).clicked() {
                        out.action = Some(MacroAction::Import);
                    }
                });
                let boxes: Vec<Placed> = macro_boxes::all(&session.prj)
                    .into_iter()
                    .map(|(pi, b)| (pi, b.id, b.name.clone(), macro_boxes::state(&session.prj, lib, b)))
                    .collect();
                let at = |pi: usize, id: u64| steps::BoxAt { page: pi, page_id: session.prj.pages[pi].id, id };
                // Counted only while the text is shown.
                let left = |lib: &MacroLibrary, choice: macro_boxes::Choice| vec![kept_boxes(&session.prj, lib, choice, sections).1.map(|(count, why)| Outside { count, why }.label())];
                let mut told = |button: egui::Response, lib: &MacroLibrary, choice: macro_boxes::Choice| {
                    if sections.is_empty() || !button.hovered() {
                        return button;
                    }
                    asked = true;
                    match &answers.of(session, sections, &format!("boxes {choice:?}"), || left(lib, choice))[0] {
                        Some(left) => button.on_hover_text(left),
                        None => button,
                    }
                };
                // A click into the filter leaves the list open.
                let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
                egui::containers::menu::MenuButton::new(tr_fmt!("Macro boxes ({})", boxes.len())).config(config).ui(ui, |ui| {
                    // Also those that are current while the project has another macro of the name; looked up only while the list is open.
                    let offered: std::collections::BTreeSet<u64> =
                        macro_boxes::all(&session.prj).into_iter().filter(|(_, b)| macro_boxes::to_update(&session.prj, lib, b)).map(|(_, b)| b.id).collect();
                    let scheme = scheme_row(ui, &session.prj, &mut st.update_scheme, &mut out.action);
                    let choice = macro_boxes::Choice { name: None, scheme: scheme.unwrap_or_default() };
                    let chosen = match scheme {
                        Ok(Some(_)) => macro_boxes::all(&session.prj).into_iter().filter(|(pi, b)| offered.contains(&b.id) && choice.takes(&session.prj, lib, &session.prj.pages[*pi], b)).count(),
                        Ok(None) => offered.len(),
                        Err(()) => 0,
                    };
                    let update = ui.add_enabled(chosen > 0, egui::Button::new(tr_fmt!("Update {} changed macros", chosen))).on_hover_text(tr("Replaces the content of the macro boxes whose macro changed in the library"));
                    if told(update, lib, choice).clicked() {
                        out.action = Some(MacroAction::UpdateBoxes { name: None, scheme: choice.scheme.cloned() });
                        ui.close();
                    }
                    ui.separator();
                    if boxes.is_empty() {
                        ui.weak(tr("Macros inserted from now on are recorded as macro boxes."));
                    }
                    // One box needs no filter, and a filter that does not show hides nothing.
                    let (state, wanted) = if boxes.len() > 1 {
                        box_filter(ui, st);
                        (st.boxes_state, st.boxes_filter.trim().to_lowercase())
                    } else {
                        (None, String::new())
                    };
                    let levels = box_levels(&session.prj, &boxes, st.boxes_by_page, state, &wanted);
                    if levels.is_empty() && !boxes.is_empty() {
                        ui.weak(tr("No macro box fits the filter."));
                    }
                    let form = &mut st.box_data;
                    // As high as an open form needs it: a menu would keep it at the height of the rows.
                    egui::ScrollArea::vertical().max_height(320.0).min_scrolled_height(320.0).show(ui, |ui| {
                        for level in &levels {
                            // What is looked for is not left in a closed level.
                            let open = (!wanted.is_empty()).then_some(true);
                            let head = egui::CollapsingHeader::new(format!("{} ({})", level.name, level.boxes.len())).default_open(true).open(open);
                            openecraft_ui::tree::node(ui, head, ("macro boxes", level.page, &level.name), |ui| {
                                for (pi, id, name, st) in level.boxes.iter().copied() {
                                    let page = &session.prj.pages[*pi].name;
                                    let color = match st {
                                        macro_boxes::State::Current => ui.visuals().weak_text_color(),
                                        macro_boxes::State::Outdated => crate::style::warning(),
                                        macro_boxes::State::Missing => crate::style::error(),
                                    };
                                    let Some(b) = session.prj.pages[*pi].macro_boxes.iter().find(|b| b.id == *id) else { continue };
                                    ui.horizontal(|ui| {
                                        if icons::button(ui, Icon::SchematicPage, tr("Show")).clicked() {
                                            out.action = Some(MacroAction::GotoBox(*pi, *id));
                                        }
                                        ui.label(tr_fmt!("Page {}: {}", page, name));
                                        if !b.data.version.is_empty() {
                                            ui.weak(&b.data.version).on_hover_text(tr("Version"));
                                        }
                                        let label = ui.colored_label(color, state_name(*st));
                                        // What the box was placed from, looked up only while the text is shown.
                                        let had = (*st == macro_boxes::State::Outdated && label.hovered()).then_some(b);
                                        let had = had.and_then(|b| macro_boxes::origin(&session.prj, b)).zip(macros::find(&session.prj, lib, name)).filter(|(had, m)| had != m);
                                        if let Some((had, m)) = had {
                                            label.on_hover_ui(|ui| {
                                                // A tooltip does not scroll.
                                                let fields = library_sync::macro_diff(had, m);
                                                super::library_sync_ui::diff_grid(ui, &fields[..fields.len().min(20)], [tr("Project"), tr("Source")]);
                                            });
                                        }
                                        let update = offered.contains(id).then(|| icons::button(ui, Icon::Download, tr("Update every placement of this macro")));
                                        if update.is_some_and(|b| told(b, lib, Some(name.as_str()).into()).clicked()) {
                                            out.action = Some(MacroAction::UpdateBoxes { name: Some(name.clone()), scheme: None });
                                        }
                                        if icons::button(ui, Icon::Save, tr("Save the box content as the macro in the library")).clicked() {
                                            out.action = Some(MacroAction::SaveBox(at(*pi, *id)));
                                        }
                                        if selection && *pi == session.page {
                                            if ui.small_button(tr("Add selection")).on_hover_text(tr("Take the selection into the macro box; an update of the box replaces it")).clicked() {
                                                out.action = Some(MacroAction::BoxItems { id: *id, release: false });
                                            }
                                            if ui.small_button(tr("Take selection out")).on_hover_text(tr("Take the selection out of the macro box; its items stay on the page")).clicked() {
                                                out.action = Some(MacroAction::BoxItems { id: *id, release: true });
                                            }
                                        }
                                        if icons::button(ui, Icon::Close, tr("Remove the macro box (its items stay)")).clicked() {
                                            out.action = Some(MacroAction::RemoveBox(at(*pi, *id)));
                                        }
                                        let open = form.as_ref().is_some_and(|f| f.is_of(b));
                                        if ui.selectable_label(open, tr("Data")).on_hover_text(tr("Version, source and description of the macro")).clicked() {
                                            *form = (!open).then(|| BoxForm::of(b));
                                        }
                                    });
                                    if let Some(applied) = form.as_mut().filter(|f| f.is_of(b)).and_then(|f| box_form(ui, f)) {
                                        out.action = Some(applied);
                                    }
                                }
                            });
                        }
                    });
                    if out.action.is_some() {
                        ui.close();
                    }
                });
            });
        });
        ui.add_space(6.0);
        egui::Panel::left("macros_list_panel").resizable(true).default_size(240.0).size_range(160.0..=420.0).show(ui, |ui| {
            card(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("macrolist").auto_shrink([false, false]).show(ui, |ui| {
                    // The tree of the Insert center: category levels split at " / ", the same search.
                    let search = crate::insert_center::InsertCenter { query: st.macro_filter.clone(), ..Default::default() };
                    let tree = st.macro_tree.macros(&lib.macros.iter().collect::<Vec<_>>(), &lib.order, &search);
                    let searching = !search.query.trim().is_empty();
                    for node in &tree.children {
                        macro_node(ui, lib, st.macro_sel.as_deref(), node, searching, &mut pick);
                    }
                    let loose: Vec<&str> = tree.items.iter().filter_map(|(_, e)| match e { Entry::Macro(n) => Some(n.as_str()), _ => None }).collect();
                    if !loose.is_empty() {
                        openecraft_ui::tree::node(ui, egui::CollapsingHeader::new(RichText::new(tr("(no category)")).strong()).default_open(true), "mcat_none", |ui| {
                            for name in loose {
                                macro_row(ui, lib, st.macro_sel.as_deref(), name, &mut pick);
                            }
                        });
                    }
                    if lib.macros.is_empty() {
                        ui.weak(tr("No macros yet. Select items in a schematic and save them as a macro."));
                    }
                });
            });
        });
        egui::CentralPanel::default().show(ui, |ui| {
            let Some(i) = st.macro_sel.as_ref().and_then(|n| lib.macros.iter().position(|m| &m.name == n)) else {
                card(ui, |ui| {
                    ui.weak(tr("Select a macro."));
                });
                return;
            };
            let values = &mut st.macro_values;
            let variant = &mut st.macro_variant;
            let m = &mut lib.macros[i];
            if m.with_variant(variant).is_none() {
                variant.clear();
            }
            let checked = &mut st.macro_checked;
            checked.update(&session.prj, session.prj.generation(), m, variant, values);
            // Of a macro with parameters the drawing its values choose.
            let placed = checked.placed.as_ref().and_then(|p| p.as_ref().ok());
            let shown = m.drawn(placed.map_or(variant.as_str(), |p| &p.variant)).unwrap_or_else(|| m.clone());
            egui::ScrollArea::vertical().id_salt("macrodetail").auto_shrink([false, false]).show(ui, |ui| {
                card(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.heading(&m.name);
                        if m.kind == MacroKind::Page {
                            ui.weak(tr("Whole page"));
                        }
                    });
                    egui::Grid::new("macroprops").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        ui.label(tr("Category"));
                        ui.add(egui::TextEdit::singleline(&mut m.category).hint_text(tr("e.g. Motors / Star-delta")));
                        ui.end_row();
                        ui.label(tr("Item number"));
                        // Without a number of its own the one its category and name give is the hint.
                        let derived = item_numbers::macro_number(&m.category, &m.name).map(|n| n.to_string()).unwrap_or_default();
                        let id = egui::Id::unique(("macro_number", &m.name));
                        number = super::symbol_inputs_ui::typed(ui, id, &m.number, ui.spacing().text_edit_width, &derived).map(|n| (m.name.clone(), n));
                        ui.end_row();
                        data_fields(ui, &mut m.data, &mut m.description);
                        if m.is_page() {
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
                                    if m.is_class() {
                                        values.remove(VARIANT);
                                    }
                                }
                            }
                        });
                        let own = shown.main_variant() == m.main_variant();
                        if !own && icons::text_button(ui, Icon::Delete, tr("Delete variant")).clicked() {
                            delete_variant = Some(shown.main_variant().to_string());
                        }
                        if names.len() == 1 {
                            ui.weak(tr("Save a selection under this name with another variant to add one."));
                        }
                    });
                    if let Some(standard) = session.prj.shadowed(macros::LIBRARY_KIND, &m.name) {
                        ui.label(tr_fmt!("The standard {} has a macro of this name: that one is inserted.", standard));
                    }
                    ui.weak(shown.summary());
                    out.take = representations::card(ui, m, source).map(|key| (i, key));
                });
                ui.add_space(6.0);
                card(ui, |ui| {
                    clip_preview(ui, &session.prj, placed.map_or(&shown.clip, |p| &p.clip), vec2(ui.available_width().clamp(180.0, 420.0), 200.0));
                    if let Some(Err(refused)) = &checked.placed {
                        ui.colored_label(crate::style::warning(), refused);
                    }
                });
                ui.add_space(6.0);
                changes = Some((i, super::macro_class_ui::class_cards(ui, &session.prj, m, &checked.problems)));
                let names_of_values = shown.value_names();
                let label = |name: &String| if m.parameters.iter().any(|p| p.name == *name) { name.clone() } else { format!("{{{name}}}") };
                let labels: Vec<(&String, String)> = names_of_values.iter().map(|n| (n, label(n))).collect();
                if !labels.is_empty() {
                    ui.add_space(6.0);
                    card(ui, |ui| {
                        card_header(ui, tr("Value sets"));
                        let mut remove = None;
                        let mut cols = vec![TableColumn::new("name", tr("Name"))];
                        for (ph, label) in &labels {
                            cols.push(TableColumn::new(format!("ph:{ph}"), label.clone()));
                        }
                        cols.push(TableColumn::new("actions", "").fixed(32.0));
                        let mut table = UiTable::new(ui, ("valuesets", &m.name), &cols).max_height(240.0);
                        if table.fit_all_requested() {
                            table.fit_all_content(ui, |col| -> Vec<&str> {
                                if col == 0 {
                                    m.value_sets.iter().take(500).map(|vs| vs.name.as_str()).collect()
                                } else if let Some((ph, _)) = labels.get(col - 1) {
                                    m.value_sets.iter().take(500).map(|vs| vs.values.get(*ph).map_or("", String::as_str)).collect()
                                } else {
                                    Vec::new()
                                }
                            });
                        } else if let Some(col) = table.auto_size_column() {
                            if col == 0 {
                                table.fit_content(ui, col, m.value_sets.iter().map(|vs| vs.name.as_str()));
                            } else if let Some((ph, _)) = labels.get(col - 1) {
                                table.fit_content(ui, col, m.value_sets.iter().map(|vs| vs.values.get(*ph).map_or("", String::as_str)));
                            }
                        }
                        let mut order: Vec<usize> = (0..m.value_sets.len()).collect();
                        if let Some(sort) = table.sort() {
                            order.sort_by(|&a, &b| {
                                let cell = |i: usize| {
                                    if sort.column == 0 {
                                        m.value_sets[i].name.as_str()
                                    } else if let Some((ph, _)) = labels.get(sort.column - 1) {
                                        m.value_sets[i].values.get(*ph).map_or("", String::as_str)
                                    } else {
                                        ""
                                    }
                                };
                                sort.compare(cell(a), cell(b))
                            });
                        }
                        table.hold_order(ui, &mut order);
                        table.show(ui, order.len(), |_, _| {}, |row_ui, mut row| {
                            let vi = order[row.index()];
                            let vs = &mut m.value_sets[vi];
                            let menu = row_menu::begin(row_ui, ("value set", &m.name, row_menu::content(vs)));
                            row.col(|ui| {
                                ui.push_id(vi, |ui| {
                                    let w = ui.available_width().max(40.0);
                                    ui.add(egui::TextEdit::singleline(&mut vs.name).desired_width(w));
                                });
                            });
                            for (ph, _) in &labels {
                                row.col(|ui| {
                                    ui.push_id((vi, *ph), |ui| {
                                        let w = ui.available_width().max(40.0);
                                        ui.add(egui::TextEdit::singleline(vs.values.entry(ph.to_string()).or_default()).desired_width(w));
                                    });
                                });
                            }
                            row.col(|ui| {
                                if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                                    remove = Some(vi);
                                }
                            });
                            menu.end_at(row_ui, &[row.response().rect]);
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
                            if let Some(chosen) = super::macro_values_ui::set_menu(ui, egui::Id::unique("useset"), &checked.sets, values) {
                                *values = chosen;
                            }
                        });
                        egui::Grid::new("insertvalues").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                            for (ph, label) in &labels {
                                ui.label(label);
                                // What follows from the other values is shown until one is typed.
                                let follows = checked.values.get(*ph).map_or("", String::as_str);
                                ui.add(egui::TextEdit::singleline(values.entry(ph.to_string()).or_default()).hint_text(follows));
                                ui.end_row();
                            }
                        });
                    });
                }
                ui.add_space(6.0);
                let menu = row_menu::actions(ui, "macros");
                ui.horizontal_wrapped(|ui| {
                    let label = match m.kind {
                        MacroKind::Window => tr("➕ Insert (click into the page)"),
                        MacroKind::Page => tr("➕ Insert as new page"),
                        MacroKind::Pages => tr("➕ Insert as new pages"),
                    };
                    if ui.button(label).offered(label).clicked() {
                        out.action = Some(MacroAction::Insert(i));
                    }
                    if icons::text_button(ui, Icon::Delete, tr("Delete macro")).clicked() {
                        delete = Some(i);
                    }
                });
                menu.end_actions(ui.ctx());
            });
        });
    });
    // Before the click that left the field: it may insert the macro or show another one.
    if let Some((i, changes)) = changes {
        out.refused.extend(changes.into_iter().filter_map(|c| super::macro_class_ui::apply(&mut lib.macros[i], &mut st.macro_values, &mut st.macro_variant, c).err()));
    }
    if let Some((name, n)) = number {
        out.refused.extend(item_numbers::set_macro_number(&mut lib.macros, &name, &n).err());
    }
    if let Some(name) = pick {
        st.macro_sel = Some(name);
        st.macro_values.clear();
        st.macro_variant.clear();
    }
    if let (Some(name), Some(m)) = (delete_variant, st.macro_sel.as_ref().and_then(|n| lib.macros.iter_mut().find(|m| &m.name == n))) {
        m.remove_variant(&name);
        st.macro_variant.clear();
    }
    if let Some(i) = delete {
        lib.macros.remove(i);
        st.macro_sel = None;
    }
    if asked {
        st.boxes_kept = answers;
    }
    out
}

/// Scaled drawing of a macro's items.
pub fn clip_preview(ui: &mut egui::Ui, prj: &Project, clip: &Clip, size: egui::Vec2) {
    let (resp, painter) = ui.allocate_painter(size, egui::Sense::hover());
    let pal = Palette::new(ui.visuals().dark_mode);
    painter.rect_filled(resp.rect, 4.0, pal.paper);
    let b = clip.drawing_bounds().expand(4.0);
    if !b.is_valid() {
        return;
    }
    let zoom = ((size.x - 8.0) / b.width()).min((size.y - 8.0) / b.height()).min(4.0);
    let origin = resp.rect.center() - vec2(b.center().x, b.center().y) * zoom;
    let mut d = EguiDraw { painter: &painter, origin, zoom, pal: &pal, force: None, mirror: None, textures: None, links: Vec::new() };
    for w in &clip.wires {
        d.line(w.a, w.b, render::WIRE_W, Ink::Wire, false);
    }
    for s in &clip.shapes {
        render::draw_shape(&mut d, s, Ink::Line);
    }
    for s in &clip.symbols {
        if let Some(def) = clip.symbol(prj,&s.sym) {
            render::draw_placed_symbol(&mut d, prj, &def, s, Ink::Line);
        }
    }
    for t in &clip.texts {
        d.text(t.pos, t.text.lines().next().unwrap_or(""), t.size, symbols::Anchor::Left, render::VAnchor::Middle, Ink::Text);
    }
}

/// A click of the scheme editor, run as one undo step ([`steps::Step::Scheme`]).
#[derive(Clone, Debug, PartialEq)]
pub enum SchemeClick {
    /// The scheme of this name is used for the export.
    Select(String),
    /// A new project scheme (a copy of the selected one), selected.
    Copy(Scheme),
    /// The project scheme of this name is removed.
    Remove(String),
    /// The project scheme as it was drawn and as the click left it (separator, options, markers, columns).
    Set(Scheme, Scheme),
    /// A column of the scheme (by its code) moved before another one (none: to the end).
    Move { scheme: String, column: String, before: Option<String> },
}

/// Why the clicks of the scheme editor that run the commands of the wiring plugin are unavailable.
pub fn wiring_off() -> &'static str {
    tr("The plugin of wiring is switched off")
}

/// Choice of the labeling scheme and editing of the project's own schemes, drawn on `s`, a copy of the project's
/// settings: the name typed is written into `s` (an open edit), every click is handed back to run as a step. A scheme
/// of a standard is shown read only.
/// `commands`: the commands of the wiring plugin are there; the clicks that run them are greyed out otherwise.
#[allow(clippy::too_many_lines)]
pub fn scheme_editor(ui: &mut egui::Ui, prj: &Project, s: &mut marking::Settings, commands: bool) -> Option<SchemeClick> {
    let all = marking::schemes(prj);
    let current = marking::scheme(prj, None).unwrap_or_default();
    let title = |name: &str| prj.shadowed("labeling_scheme", name).map_or_else(|| name.to_string(), |standard| tr_fmt!("{} (standard {})", name, standard));
    let shadowed = prj.shadowed("labeling_scheme", &current.name);
    let mut click = None;
    ui.horizontal(|ui| {
        let combo = ui
            .add_enabled_ui(commands, |ui| {
                egui::ComboBox::from_id_salt("marking_scheme").width(260.0).selected_text(title(&current.name)).show_ui(ui, |ui| {
                    for x in &all {
                        if ui.selectable_label(x.name == current.name, title(&x.name)).clicked() && x.name != current.name {
                            click = Some(SchemeClick::Select(x.name.clone()));
                        }
                    }
                })
            })
            .inner
            .response;
        combo.on_disabled_hover_text(wiring_off());
        if ui.add_enabled(commands, egui::Button::new(tr("Copy"))).on_hover_text(tr("New project scheme from the selected one")).on_disabled_hover_text(wiring_off()).clicked() {
            let mut name = tr_fmt!("{} (copy)", current.name);
            while all.iter().any(|x| x.name == name) {
                name.push('+');
            }
            click = Some(SchemeClick::Copy(Scheme { name, ..current.clone() }));
        }
        let own = shadowed.is_none() && s.schemes.iter().any(|x| x.name == current.name);
        if own && ui.add_enabled(commands, egui::Button::new(tr("Remove"))).on_disabled_hover_text(wiring_off()).clicked() {
            click = Some(SchemeClick::Remove(current.name.clone()));
        }
    });
    let Some(x) = s.schemes.iter_mut().find(|x| shadowed.is_none() && x.name == current.name) else {
        let cols: Vec<&str> = current.columns.iter().map(|c| c.title()).collect();
        ui.weak(tr_fmt!("Columns: {}", cols.join(", ")));
        match shadowed {
            Some(standard) => ui.colored_label(crate::style::lock(), tr_fmt!("The labeling scheme comes from the standard {}: copy it to change it", standard)),
            None => ui.weak(tr("Built-in scheme: copy it to change it.")),
        };
        return click;
    };
    let old_name = x.name.clone();
    // The clicks change a copy, handed back with the scheme as drawn.
    let before = x.clone();
    let mut after = x.clone();
    egui::Grid::new("marking_scheme_grid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
        ui.label(tr("Name"));
        ui.text_edit_singleline(&mut x.name);
        ui.end_row();
        ui.label(tr("Separator"));
        ui.horizontal(|ui| {
            for (sep, title) in [(";", tr("Semicolon")), (",", tr("Comma")), ("\t", tr("Tab"))] {
                if ui.add_enabled(commands, egui::Button::selectable(after.separator == sep, title)).on_disabled_hover_text(wiring_off()).clicked() {
                    after.separator = sep.into();
                }
            }
        });
        ui.end_row();
        ui.label(tr("Options"));
        ui.horizontal(|ui| {
            ui.add_enabled(commands, egui::Checkbox::new(&mut after.header, tr("Header row"))).on_disabled_hover_text(wiring_off());
            ui.add_enabled(commands, egui::Checkbox::new(&mut after.one_row_per_label, tr("One row per label"))).on_disabled_hover_text(wiring_off());
            ui.checkbox(&mut after.bom, tr("Byte order mark"));
        });
        ui.end_row();
        ui.label(tr("Markers"));
        ui.horizontal(|ui| {
            for c in Category::ALL {
                let mut on = after.categories.is_empty() || after.categories.contains(&c);
                if ui.add_enabled(commands, egui::Checkbox::new(&mut on, c.title())).on_disabled_hover_text(wiring_off()).changed() {
                    if after.categories.is_empty() {
                        after.categories = Category::ALL.to_vec();
                    }
                    after.categories.retain(|k| *k != c);
                    if on {
                        after.categories.push(c);
                        after.categories.sort();
                    }
                    if after.categories.len() == Category::ALL.len() {
                        after.categories.clear();
                    }
                }
            }
        });
        ui.end_row();
        ui.label(tr("Columns"));
        ui.horizontal_wrapped(|ui| {
            let mut remove = None;
            let mut step = None;
            let n = before.columns.len();
            for (i, c) in before.columns.iter().enumerate() {
                ui.group(|ui| {
                    if ui.add_enabled_ui(commands && i > 0, |ui| icons::button(ui, Icon::ChevronLeft, tr("Move left"))).inner.on_disabled_hover_text(wiring_off()).clicked() {
                        step = Some((i, true));
                    }
                    ui.label(c.title());
                    if ui.add_enabled_ui(commands && i + 1 < n, |ui| icons::button(ui, Icon::ChevronRight, tr("Move right"))).inner.on_disabled_hover_text(wiring_off()).clicked() {
                        step = Some((i, false));
                    }
                    if n > 1 && ui.add_enabled_ui(commands, |ui| icons::button(ui, Icon::Close, tr("Remove"))).inner.on_disabled_hover_text(wiring_off()).clicked() {
                        remove = Some(i);
                    }
                });
            }
            // Moved by the command, so the step is typed.
            let codes: Vec<String> = before.columns.iter().map(|c| c.code().to_string()).collect();
            if let Some((column, to)) = step.and_then(|(i, up)| openecraft_core::model::list_step(&codes, i, up)) {
                click = Some(SchemeClick::Move { scheme: before.name.clone(), column, before: to });
            }
            if let Some(i) = remove {
                after.columns.remove(i);
            }
            ui.add_enabled_ui(commands, |ui| {
                ui.menu_button("+", |ui| {
                    let missing: Vec<Column> = Column::ALL.into_iter().filter(|c| !before.columns.contains(c)).collect();
                    for c in missing {
                        if ui.button(c.title()).clicked() {
                            after.columns.push(c);
                        }
                    }
                })
            });
        });
        ui.end_row();
    });
    if after != before {
        click = Some(SchemeClick::Set(before, after));
    }
    // A name stored with blanks around it (an old file) stays as it is until the user renames the scheme.
    let new_name = x.name.trim().to_string();
    if new_name != old_name.trim() {
        if new_name.is_empty() || all.iter().any(|y| y.name == new_name && y.name != old_name && !marking::is_builtin(&y.name)) {
            x.name = old_name;
        } else {
            x.name = new_name.clone();
            if s.scheme == old_name || s.scheme == old_name.trim() || s.scheme.is_empty() {
                s.scheme = new_name;
            }
        }
    }
    click
}

/// A field for the level of a terminal (1 to 9) that hands the new level over only when
/// dragging stops or the field is left, not at every step; a stored level out of range is
/// shown as it is, not clamped.
pub fn level_field(ui: &mut egui::Ui, id: egui::Id, current: u8) -> (egui::Response, Option<u8>) {
    let mut level = ui.data(|d| d.get_temp::<u8>(id)).unwrap_or(current);
    let field = ui.add(egui::DragValue::new(&mut level).range(1..=strips::MAX_LEVEL).clamp_existing_to_range(false));
    if field.changed() {
        ui.data_mut(|d| d.insert_temp(id, level));
    }
    let mut done = None;
    if !field.dragged() && !field.has_focus() {
        if let Some(l) = ui.data(|d| d.get_temp::<u8>(id)) {
            ui.data_mut(|d| d.remove::<u8>(id));
            done = (l != current).then_some(l);
        }
    }
    (field, done)
}

/// The number field of a terminal: a new number without `@` is handed over at every key,
/// as before; one with `@` (a key such as `3@2` being typed, or the key of a terminal
/// with a level of its own) only with Enter or when the field is left, and Escape gives
/// it up. The text being typed is kept under `slot` for terminal `id`; `slot` is an id
/// without the scope of a parent (`egui::Id::unique`), the same wherever the field is drawn,
/// so that [`pending_number`] finds a text whose field went away.
pub fn number_field(ui: &mut egui::Ui, slot: egui::Id, id: u64, current: &str, width: f32) -> Option<String> {
    let typed: Option<(u64, String)> = ui.data(|d| d.get_temp(slot));
    let mut text = typed.filter(|(t, _)| *t == id).map_or_else(|| current.to_string(), |(_, text)| text);
    let field = ui.add_sized([width, ui.spacing().interact_size.y], egui::TextEdit::singleline(&mut text));
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    // Only the field of `id` clears what is kept for `id`.
    let mine = ui.data(|d| d.get_temp::<(u64, String)>(slot)).is_some_and(|(t, _)| t == id);
    if !text.contains('@') && !current.contains('@') {
        if mine {
            ui.data_mut(|d| d.remove::<(u64, String)>(slot));
        }
        return (text != current).then_some(text);
    }
    if field.lost_focus() || !field.has_focus() {
        if mine {
            ui.data_mut(|d| d.remove::<(u64, String)>(slot));
        }
        // `mine`: the row was scrolled out of its table while the number was typed.
        return ((field.lost_focus() || mine) && !escape && text != current).then_some(text);
    }
    if field.changed() {
        ui.data_mut(|d| d.insert_temp(slot, (id, text)));
    }
    None
}

/// A number typed into the field under `slot` of a terminal whose field is no longer
/// shown (the selection or the strip changed before Enter): handed over once, so that it
/// is not lost.
pub fn pending_number(ui: &mut egui::Ui, slot: egui::Id, shown: impl Fn(u64) -> bool) -> Option<(u64, String)> {
    let typed: (u64, String) = ui.data(|d| d.get_temp(slot))?;
    if shown(typed.0) {
        return None;
    }
    ui.data_mut(|d| d.remove::<(u64, String)>(slot));
    Some(typed)
}

/// Hands a number typed for terminal symbol `id` over as the terminal strip window does:
/// a key with a level through the checked step, any other as a new designation.
pub fn commit_number(prj: &mut Project, id: u64, text: &str) -> Result<(), String> {
    let Some((page, sym, tag)) = prj.pages.iter().enumerate().find_map(|(pi, pg)| pg.symbols.iter().position(|s| s.id == id).map(|si| (pi, si, pg.symbols[si].tag.clone()))) else {
        return Ok(());
    };
    if strips::parse_key(text).1.is_some() {
        openecraft_core::panel::set_terminal_key(prj, &tag, id, text).map(|_| ())
    } else {
        openecraft_core::panel::relabel_terminal(prj, &tag, page, sym, text)
    }
}

/// What the Terminal strips pane asks of the editor after drawing.
#[derive(Default)]
pub struct StripsOut {
    /// Why what was typed was refused.
    pub errors: Vec<String>,
    /// The clicks, one undo step each.
    pub steps: Vec<Step>,
    /// The dialog of a new terminal strip is to be opened.
    pub new_strip: bool,
    /// The page and the terminal to show.
    pub jump: Option<(usize, u64)>,
    /// The part selection is to be opened for the area of a strip that begins at a terminal.
    pub area_part: Option<(String, u64)>,
}

/// The menu of the reports that show `strip`. `can`: whether the commands are there, else why not.
fn strip_reports(ui: &mut egui::Ui, strip: &str, data: &StripData, can: (bool, &str), steps: &mut Vec<Step>) {
    let menu = ui.add_enabled_ui(can.0, |ui| {
        let shown = StripReport::ALL.len() - data.left_out.len();
        ui.menu_button(tr_fmt!("Reports: {} of {}", shown, StripReport::ALL.len()), |ui| {
            for report in StripReport::ALL {
                let mut on = !data.left_out.contains(&report);
                if ui.checkbox(&mut on, report.report().title()).changed() {
                    let mut reports = data.left_out.clone();
                    if on {
                        reports.remove(&report);
                    } else {
                        reports.insert(report);
                    }
                    steps.push(Step::LeftOut { strip: strip.to_string(), reports });
                }
            }
        })
        .response
        .on_hover_text(tr("The reports that show this strip"));
    });
    menu.response.on_disabled_hover_text(can.1);
}

/// Why the strip shown may not be changed, by what each control writes; nothing without working sections.
#[derive(Default)]
struct StripKept {
    /// The settings of the strip and its jumpers: data of its device.
    data: Option<String>,
    spares: Option<String>,
    sort: Option<String>,
    renumber: Option<String>,
    list: Vec<strips::Terminal>,
    /// Why each terminal of `list` stays in its place.
    moves: Vec<Option<String>>,
}

impl StripKept {
    fn of(prj: &Project, strip: &str, sections: &[Arc<ReadOnly>]) -> StripKept {
        if sections.is_empty() || strip.is_empty() {
            return StripKept::default();
        }
        let list = strips::terminals(prj, strip);
        let mut moves = vec![None; list.len()];
        for l in sections {
            for (to, why) in moves.iter_mut().zip(l.moves_terminals(prj, strip, &list)) {
                *to = to.take().or(why.map(str::to_string));
            }
        }
        let text = |why: Option<&str>| why.map(str::to_string);
        StripKept {
            data: text(kept(sections, |l| l.device(strip))),
            spares: text(kept(sections, |l| l.spares(prj, strip))),
            sort: text(kept(sections, |l| l.sorts_strip(prj, strip, &list))),
            renumber: text(kept(sections, |l| l.renumbers(prj, strip))),
            list,
            moves,
        }
    }
}

impl StripKept {
    /// Why the terminals may not get another order that is written on all of them.
    fn order(&self) -> Option<&str> {
        self.moves.iter().find_map(Option::as_deref)
    }

    /// Why the marked terminals `ids`, which move together, stay in their places and on their blocks.
    fn marked(&self, ids: &[u64]) -> Option<&str> {
        self.list.iter().zip(&self.moves).filter(|(t, _)| ids.contains(&t.id)).find_map(|(_, why)| why.as_deref())
    }
}

/// The areas of `strip` with their parts and the menu that changes them; gives the main terminal whose area is to get
/// another part. `can`: whether the commands are there, else why not.
fn strip_areas(ui: &mut egui::Ui, session: &Session, strip: &str, can: (bool, &str), sections: &[Arc<ReadOnly>], steps: &mut Vec<Step>) -> Option<u64> {
    let mut asked = None;
    let prj = &session.prj;
    for a in strips::areas::areas(prj, strip) {
        let (Some(id), [first, ..], Some(last)) = (a.main, a.terminals.as_slice(), a.terminals.last()) else { continue };
        ui.horizontal_wrapped(|ui| {
            ui.label(if first.id == last.id { tr_fmt!("Area {}", first.key) } else { tr_fmt!("Area {} to {}", first.key, last.key) });
            let shut = kept(sections, |l| l.terminal_state(prj, first));
            let shown = if a.part.is_empty() { tr("Part of the strip") } else { &a.part };
            let menu = ui.add_enabled_ui(can.0 && shut.is_none(), |ui| {
                ui.menu_button(shown, |ui| {
                    if ui.button(tr("Choose a part…")).on_hover_text(tr("The terminal parts that fit the terminals of the area")).clicked() {
                        asked = Some(id);
                        ui.close();
                    }
                    if ui.add_enabled(!a.part.is_empty(), egui::Button::new(tr("Part of the strip"))).clicked() {
                        steps.push(Step::AreaPart { strip: strip.to_string(), id, part: String::new() });
                        ui.close();
                    }
                });
            });
            menu.response.on_disabled_hover_text(shut.unwrap_or(can.1));
            if a.open() > 0 {
                ui.weak(tr_fmt!("{} open templates", a.open()));
            }
        });
    }
    asked
}

/// The Terminal strips pane: what was typed or dragged becomes an open edit, the clicks are given back.
/// `can_add`: a new terminal strip may be made now. `sections`: what working sections keep off the project, with the reason.
#[allow(clippy::too_many_lines)]
pub fn strips_pane(session: &mut Session, plugins: &Plugins, st: &mut EngineeringUi, can_add: bool, sections: &[Arc<ReadOnly>], ui: &mut egui::Ui) -> StripsOut {
    let mut out = StripsOut::default();
    let tags = strips::strip_tags(&session.prj);
    if !tags.contains(&st.strip) {
        st.strip = tags.first().cloned().unwrap_or_default();
    }
    let strip = st.strip.clone();
    // A number left typed in a strip shown before goes to its terminal first.
    if let Some((id, text)) = pending_number(ui, egui::Id::unique("strip_number"), |id| strips::terminals(&session.prj, &strip).iter().any(|t| t.id == id)) {
        out.errors.extend(steps::number_terminal(session, id, &text).err());
    }
    let rows = strips::rows(&session.prj, &strip, session.analysis.drawn(&session.prj), &session.analysis.open);
    let scope = openecraft_api::CheckRun { scope: openecraft_api::RunScope::Items(rows.iter().filter_map(|r| r.terminal.as_ref()).map(|t| (t.page, t.id)).collect()), ..Default::default() };
    let mut check = false;
    let ids: Vec<u64> = rows.iter().filter_map(|r| r.terminal.as_ref()).map(|t| t.id).collect();
    st.numbering.keep(&ids);
    let layout = strips::strip_layout(&session.prj, &strip);
    let jumpers = strips::strip_jumpers(&session.prj, &strip);
    let level_problems = strips::level_problems(&session.prj, &strip);
    let data = session.prj.strips.get(&strip).cloned().unwrap_or_default();
    let commands = steps::terminals_on(plugins);
    let off = steps::terminals_off();
    let shut = StripKept::of(&session.prj, &strip, sections);
    // Why a control is unavailable: what keeps it, else the plugin.
    let why = |kept: &Option<String>| kept.clone().unwrap_or_else(|| off.clone());
    let settings = commands && shut.data.is_none();
    let marked_ids = st.numbering.ids();
    let marked = shut.marked(&marked_ids);
    let mut spares = data.spares;
    // Typing and dragging stay open; the clicks are steps.
    let mut opens: Vec<Open> = Vec::new();
    ui.scope(|ui| {
        if tags.is_empty() {
            ui.weak(tr("No terminal strips: place terminals in a schematic first."));
            out.new_strip = ui.add_enabled(can_add, egui::Button::new(tr("New terminal strip…"))).clicked();
            return;
        }
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Strip"));
                egui::ComboBox::from_id_salt("strip").selected_text(&strip).show_ui(ui, |ui| {
                    for t in &tags {
                        ui.selectable_value(&mut st.strip, t.clone(), t);
                    }
                    ui.separator();
                    out.new_strip = ui.add_enabled(can_add, egui::Button::new(tr("New terminal strip…"))).clicked();
                });
                ui.separator();
                ui.label(tr("Spare terminals"));
                ui.add_enabled(shut.spares.is_none(), egui::DragValue::new(&mut spares).range(0..=strips::MAX_SPARES).clamp_existing_to_range(false)).on_disabled_hover_text(why(&shut.spares));
                if ui.add_enabled(can_add, egui::Button::new(tr("Generate terminals…"))).on_hover_text(tr("Terminals by a numbering pattern, to be placed later")).clicked() {
                    st.generate = Some(super::terminal_gen_ui::GenerateUi::new(&strip));
                }
                ui.separator();
                if ui.add_enabled(commands && shut.renumber.is_none(), egui::Button::new(tr("Renumber 1 … n"))).on_hover_text(tr("In strip order; PE and other non-numeric terminals keep their designation")).on_disabled_hover_text(why(&shut.renumber)).clicked() {
                    out.steps.push(Step::Renumber(strip.clone()));
                }
                ui.toggle_value(&mut st.numbering.open, tr("Number by rule…")).on_hover_text(tr("Start, step, prefix, sequence and what becomes of letters, levels, N and PE"));
                let no_sort = |by: SortBy| if by == SortBy::Designation { shut.sort.as_deref() } else { shut.order() };
                if let Some(by) = super::member_numbers_ui::sort_menu(ui, &SortBy::ALL, commands, no_sort) {
                    out.steps.push(Step::Sort { strip: strip.clone(), by });
                }
                let no_optimize = marked.map(str::to_string).or_else(|| shut.renumber.clone());
                let optimize = ui.add_enabled(commands && no_optimize.is_none(), egui::Button::new(tr("Optimize pieces…")));
                if optimize.on_hover_text(tr("Collects the drawings of terminals drawn in pieces into complete terminals; the marked rows, or all of the strip")).on_disabled_hover_text(why(&no_optimize)).clicked() {
                    st.optimize = Some(super::terminal_optimize_ui::OptimizeUi::new(&session.prj, &strip, st.numbering.ids()));
                }
                if let Some(to) = super::member_numbers_ui::ends_buttons(ui, &st.numbering, &ids, marked.or((!commands).then_some(off.as_str()))) {
                    out.steps.push(Step::MoveMarked { strip: strip.clone(), ids: st.numbering.ids(), to });
                }
                if !st.numbering.marked.is_empty() {
                    let levels = openecraft_ui::ui_kit::menu_button_if(ui, commands && marked.is_none(), tr("Levels"), |ui| {
                        ui.checkbox(&mut st.falling, tr("First terminal on the top level"));
                        let mut join = |ui: &mut egui::Ui, levels: Option<u8>, text: &str| {
                            if ui.button(text).clicked() {
                                out.steps.push(Step::Join { strip: strip.clone(), ids: st.numbering.ids(), levels, falling: st.falling });
                                ui.close();
                            }
                        };
                        join(ui, None, tr("Join the marked rows into one terminal"));
                        for n in 2..=4 {
                            join(ui, Some(n), &tr_fmt!("Join the marked rows in groups of {}", n));
                        }
                        if ui.button(tr("Split into single terminals")).clicked() {
                            out.steps.push(Step::Split { strip: strip.clone(), ids: st.numbering.ids() });
                            ui.close();
                        }
                    });
                    levels.on_disabled_hover_text(marked.unwrap_or(&off));
                }
                if !st.numbering.marked.is_empty() && !data.no_main_terminals {
                    let chosen: Vec<&strips::Terminal> = rows.iter().filter_map(|r| r.terminal.as_ref()).filter(|t| st.numbering.marked.contains(&t.id)).collect();
                    let kept_state = chosen.iter().find_map(|t| kept(sections, |l| l.terminal_state(&session.prj, t)));
                    let main = !chosen.iter().all(|t| session.prj.pages[t.page].symbols[t.sym].area_start);
                    let button = ui.add_enabled(commands && kept_state.is_none(), egui::Button::new(if main { tr("Make main terminals") } else { tr("Make ordinary terminals") }));
                    let hint = tr("A main terminal begins an area of the strip that reaches to the next one: a device on the rail that can have a part of its own");
                    if button.on_hover_text(hint).on_disabled_hover_text(kept_state.unwrap_or(&off)).clicked() {
                        out.steps.push(Step::SetMain { strip: strip.clone(), ids: st.numbering.ids(), main });
                    }
                }
                if !st.numbering.marked.is_empty() {
                    let chosen: Vec<&strips::Terminal> = rows.iter().filter_map(|r| r.terminal.as_ref()).filter(|t| st.numbering.marked.contains(&t.id)).collect();
                    let kept_state = chosen.iter().find_map(|t| kept(sections, |l| l.terminal_state(&session.prj, t)));
                    let open = !chosen.iter().any(|t| session.prj.pages[t.page].symbols[t.sym].opened);
                    let button = ui.add_enabled(commands && kept_state.is_none(), egui::Button::new(if open { tr("Open terminals") } else { tr("Close terminals") }));
                    let hint = tr("The sides of an open terminal are separate nets in the drawing and the lists; protection, cable sizing, loads and short circuit are calculated with it closed");
                    if button.on_hover_text(hint).on_disabled_hover_text(kept_state.unwrap_or(&off)).clicked() {
                        out.steps.push(Step::SetOpen { strip: strip.clone(), ids: st.numbering.ids(), open });
                    }
                    let swap = ui.add_enabled(commands && kept_state.is_none(), egui::Button::new(tr("Swap sides")));
                    if swap.on_hover_text(tr("Swaps the external and internal side of the marked terminals")).on_disabled_hover_text(kept_state.unwrap_or(&off)).clicked() {
                        out.steps.push(Step::SwapSides { strip: strip.clone(), ids: st.numbering.ids() });
                    }
                }
                ui.separator();
                let mut auto = !data.manual_accessories;
                if ui
                    .add_enabled(settings, egui::Checkbox::new(&mut auto, tr("Automatic accessories")))
                    .on_hover_text(tr("End brackets and end plates from the tech data of the terminal parts (End bracket, End plate)"))
                    .on_disabled_hover_text(why(&shut.data))
                    .changed()
                {
                    out.steps.push(Step::Accessories { strip: strip.clone(), automatic: auto });
                }
                let mut main = !data.no_main_terminals;
                if ui
                    .add_enabled(settings, egui::Checkbox::new(&mut main, tr("Use main terminals")))
                    .on_hover_text(tr("The main terminals divide the strip into areas with parts of their own; without it the strip is one device with its own parts"))
                    .on_disabled_hover_text(why(&shut.data))
                    .changed()
                {
                    out.steps.push(Step::MainTerminals { strip: strip.clone(), on: main });
                }
                let mut rail = data.pe_rail;
                if ui
                    .add_enabled(settings, egui::Checkbox::new(&mut rail, tr("PE over the mounting rail")))
                    .on_hover_text(tr("The PE terminals contact the mounting rail: connected with each other and with those of the other such strips of the board"))
                    .on_disabled_hover_text(why(&shut.data))
                    .changed()
                {
                    out.steps.push(Step::PeRail { strip: strip.clone(), on: rail });
                }
                let mut same = data.same_number;
                if ui
                    .add_enabled(settings, egui::Checkbox::new(&mut same, tr("Same wire number on both sides")))
                    .on_hover_text(tr("Feed-through terminals: the wires on both sides of a terminal get the same wire number when the connections are numbered"))
                    .on_disabled_hover_text(why(&shut.data))
                    .changed()
                {
                    out.steps.push(Step::SameNumber { strip: strip.clone(), on: same });
                }
                let mut below = data.external_below;
                if ui
                    .add_enabled(commands, egui::Checkbox::new(&mut below, tr("External side at the bottom")))
                    .on_hover_text(tr("The lower side of the terminals is the external one in the terminal diagram and the terminal connections, e.g. for a strip between the devices above and the field below"))
                    .on_disabled_hover_text(&off)
                    .changed()
                {
                    out.steps.push(Step::ExternalBelow { strip: strip.clone(), on: below });
                }
                strip_reports(ui, &strip, &data, (settings, &why(&shut.data)), &mut out.steps);
            });
        });
        if st.numbering.open {
            let plan = |ids: &[u64], rule: &openecraft_core::member_numbers::Numbering| {
                if let Some(why) = shut.sort.as_deref().or_else(|| shut.order()).filter(|_| rule.sort) {
                    return Err(why.to_string());
                }
                let changes = openecraft_core::member_numbers::plan_terminals(&session.prj, &session.analysis.netlist, &session.analysis.connections, &strip, ids, rule)?;
                super::member_numbers_ui::open_changes(&session.prj, changes, sections)
            };
            match super::member_numbers_ui::numbering_card(ui, &session.prj, &mut st.numbering, true, (!commands).then_some(off.as_str()), plan) {
                Some(CardOut::Assign) => out.steps.push(Step::Number { strip: strip.clone(), args: super::member_numbers_ui::args("strip", &strip, &st.numbering.ids(), &st.numbering.rule) }),
                Some(CardOut::Scheme(args)) => out.steps.push(Step::NumberingScheme(args)),
                None => {}
            }
        }
        openecraft_ui::ui_kit::card(ui, |ui| {
            egui::CollapsingHeader::new(RichText::new(tr("Strip on the rail")).strong()).id_salt("strip_layout").default_open(true).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for e in &layout {
                        let text = RichText::new(e.kind.title()).monospace();
                        let accessory = matches!(e.kind, strips::ElementKind::EndBracket | strips::ElementKind::EndPlate);
                        let label = if accessory { ui.label(text.weak()) } else { ui.label(text) };
                        if !e.part.is_empty() {
                            label.on_hover_text(format!("{} – {:.1} mm", e.part, e.width));
                        }
                    }
                    ui.separator();
                    ui.label(tr_fmt!("{} mm", format!("{:.1}", layout.iter().map(|e| e.width).sum::<f32>())));
                });
                let accessories = layout.iter().any(|e| matches!(e.kind, strips::ElementKind::EndBracket | strips::ElementKind::EndPlate));
                if !data.manual_accessories && !accessories && !layout.is_empty() {
                    ui.weak(tr("The terminal parts name no end brackets or end plates (tech data End bracket, End plate)."));
                }
                if let Some(id) = strip_areas(ui, session, &strip, (commands, &off), sections, &mut out.steps) {
                    out.area_part = Some((strip.clone(), id));
                }
                for j in &jumpers {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tr_fmt!("Jumper {}", j.number));
                        let mut kind = j.kind;
                        let combo = ui
                            .add_enabled_ui(settings, |ui| {
                                egui::ComboBox::from_id_salt(("jkind", j.number)).selected_text(strips::jumper_kind_title(kind)).show_ui(ui, |ui| {
                                    for k in JumperKind::ALL {
                                        ui.selectable_value(&mut kind, k, strips::jumper_kind_title(k));
                                    }
                                })
                            })
                            .inner
                            .response;
                        combo.on_disabled_hover_text(why(&shut.data));
                        if kind != j.kind {
                            out.steps.push(Step::JumperKind { strip: strip.clone(), jumper: j.number, kind });
                        }
                        ui.label(RichText::new(if j.part.is_empty() { "–" } else { &j.part }).monospace());
                        ui.label(j.length_text());
                        ui.label(j.span_text());
                        if !j.broken.is_empty() {
                            ui.label(j.broken_text());
                        }
                        if let Some(problem) = j.problem_text(&strip) {
                            ui.colored_label(crate::style::lock(), problem);
                        }
                    });
                }
            });
            let drawn = openecraft_core::drawn_jumpers::drawn(&session.prj, &session.analysis.connections, &strip, st.drawn_kind.unwrap_or(JumperKind::Saddle));
            if !drawn.is_empty() {
                egui::CollapsingHeader::new(tr_fmt!("Lines drawn between terminals: {}", drawn.len())).id_salt("strip_drawn").show(ui, |ui| {
                    for d in &drawn {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(d.title()).monospace());
                            match &d.why {
                                Some(why) => ui.weak(tr_fmt!("stays a wire: {}", why.text())),
                                None => ui.label(tr("a jumper fits")),
                            };
                        });
                    }
                    ui.horizontal(|ui| {
                        let kind = st.drawn_kind.get_or_insert(JumperKind::Saddle);
                        egui::ComboBox::from_id_salt("drawn_kind").selected_text(strips::jumper_kind_title(*kind)).show_ui(ui, |ui| {
                            for k in [JumperKind::Saddle, JumperKind::PlugIn, JumperKind::Busbar] {
                                ui.selectable_value(kind, k, strips::jumper_kind_title(k));
                            }
                        });
                        let fits = drawn.iter().any(|d| d.why.is_none());
                        let off = if settings { tr("No line can become a jumper").to_string() } else { why(&shut.data) };
                        if ui.add_enabled(settings && fits, egui::Button::new(tr("Make jumpers of the lines"))).on_disabled_hover_text(off).clicked() {
                            out.steps.push(Step::DrawnJumpers { strip: strip.clone(), kind: *kind });
                        }
                    });
                });
            }
            // The findings of the last check that are about a terminal of the strip.
            let covers = scope.covering(&session.prj);
            let findings: Vec<_> = session.analysis.issues.iter().filter(|i| !i.accepted && covers(i)).collect();
            let shown: Vec<String> = findings.iter().map(|i| i.message()).collect();
            // The check leaves out the levels of a strip without data of its own.
            let others: Vec<&String> = level_problems.iter().filter(|p| !shown.contains(p)).collect();
            for problem in &others {
                ui.colored_label(crate::style::lock(), *problem);
            }
            ui.horizontal(|ui| {
                // Without a check of the project as it is, none found is no result.
                if !session.issues_current() {
                    ui.weak(tr("The findings are those of an earlier state of the project"));
                    let why = tr("Only while the messages are of an earlier state and the project as it is now is analysed");
                    check = ui.add_enabled(session.can_check_scoped(), egui::Button::new(tr("Check this strip"))).on_disabled_hover_text(why).clicked();
                } else if findings.is_empty() && others.is_empty() {
                    ui.weak(tr("The check found nothing about the terminals of this strip"));
                } else if !findings.is_empty() {
                    ui.label(tr_fmt!("Findings of the check: {}", findings.len()));
                }
            });
            for (i, message) in findings.iter().zip(&shown) {
                let text = RichText::new(message).color(if i.severity == openecraft_core::issue::Severity::Error { crate::style::error() } else { crate::style::lock() });
                match i.target.filter(|t| t.1 != 0) {
                    Some(target) => {
                        if ui.add(egui::Label::new(text).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            out.jump = Some(target);
                        }
                    }
                    None => {
                        ui.label(text);
                    }
                }
            }
            ui.weak(tr("Terminals with the same jumper number are bridged (same potential). Spare terminals are counted in the bill of materials."));
        });
        ui.add_space(4.0);
        let cols = [
            TableColumn::new("move", "").fixed(76.0),
            TableColumn::new("terminal", tr("Terminal")),
            TableColumn::new("level", tr("Level")),
            TableColumn::new("jumper", tr("Jumper")),
            TableColumn::new("external", tr("External (top)")),
            TableColumn::new("internal", tr("Internal (bottom)")),
            TableColumn::new("potential", tr("Potential")),
            TableColumn::new("function_text", tr("Function text")),
            TableColumn::new("location", tr("Location")),
            TableColumn::new("type", tr("Type")),
        ];
        let mut table = UiTable::new(ui, "strip_terminals", &cols);
        let levels: Vec<String> = rows.iter().map(|r| if r.terminal.is_some() { r.level.to_string() } else { String::new() }).collect();
        let jumpers: Vec<String> = rows.iter().map(|r| if r.terminal.is_some() { r.jumper.to_string() } else { String::new() }).collect();
        let external = |r: &strips::Row| match &r.terminal {
            Some(t) if session.prj.pages[t.page].symbols[t.sym].sides_swapped => format!("{} {}", r.external, tr("(sides swapped)")).trim_start().to_string(),
            Some(_) => r.external.clone(),
            None => tr("spare").to_string(),
        };
        let external: Vec<String> = rows.iter().map(external).collect();
        let ext_texts: Vec<&str> = external.iter().map(String::as_str).collect();
        let fn_texts: Vec<&str> = rows.iter().map(|r| r.function_text.as_str()).collect();
        let type_of = |t: &strips::Terminal| {
            let symbol = &session.prj.pages[t.page].symbols[t.sym];
            let kind = tr(strips::terminal_type(&session.prj, symbol));
            if symbol.opened { tr_fmt!("{} (open)", kind) } else { kind.to_string() }
        };
        let types: Vec<String> = rows.iter().map(|r| r.terminal.as_ref().map_or_else(String::new, type_of)).collect();
        if table.fit_all_requested() {
            table.fit_all_content(ui, |col| -> Vec<&str> {
                match col {
                    1 => rows.iter().take(500).map(|r| r.label.as_str()).collect(),
                    2 => levels.iter().take(500).map(String::as_str).collect(),
                    3 => jumpers.iter().take(500).map(String::as_str).collect(),
                    4 => ext_texts.iter().take(500).copied().collect(),
                    5 => rows.iter().take(500).map(|r| r.internal.as_str()).collect(),
                    6 => rows.iter().take(500).map(|r| r.potential.as_str()).collect(),
                    7 => fn_texts.iter().take(500).copied().collect(),
                    8 => rows.iter().take(500).map(|r| r.location.as_str()).collect(),
                    9 => types.iter().take(500).map(String::as_str).collect(),
                    _ => Vec::new(),
                }
            });
        } else if let Some(col) = table.auto_size_column() {
            match col {
                1 => table.fit_content(ui, col, rows.iter().map(|r| r.label.as_str())),
                2 => table.fit_content(ui, col, levels.iter().map(String::as_str)),
                3 => table.fit_content(ui, col, jumpers.iter().map(String::as_str)),
                4 => table.fit_content(ui, col, ext_texts.iter().copied()),
                5 => table.fit_content(ui, col, rows.iter().map(|r| r.internal.as_str())),
                6 => table.fit_content(ui, col, rows.iter().map(|r| r.potential.as_str())),
                7 => table.fit_content(ui, col, fn_texts.iter().copied()),
                8 => table.fit_content(ui, col, rows.iter().map(|r| r.location.as_str())),
                9 => table.fit_content(ui, col, types.iter().map(String::as_str)),
                _ => {}
            }
        }
        let mut order: Vec<usize> = (0..rows.len()).collect();
        let sorted = table.sort().is_some();
        if let Some(sort) = table.sort() {
            order.sort_by(|&a, &b| {
                let cell = |i: usize| match sort.column {
                    1 => rows[i].label.as_str(),
                    2 => levels[i].as_str(),
                    3 => jumpers[i].as_str(),
                    4 => ext_texts[i],
                    5 => rows[i].internal.as_str(),
                    6 => rows[i].potential.as_str(),
                    7 => fn_texts[i],
                    8 => rows[i].location.as_str(),
                    9 => types[i].as_str(),
                    _ => "",
                };
                sort.compare(cell(a), cell(b))
            });
        }
        let placed = rows.iter().filter(|r| r.terminal.is_some()).count();
        let wrap = table.wrap();
        table.hold_order(ui, &mut order);
        table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            order.iter().map(|&i| {
                let r = &rows[i];
                [(4, ext_texts[i]), (5, r.internal.as_str()), (6, r.potential.as_str()), (7, fn_texts[i]), (8, r.location.as_str()), (9, types[i].as_str())]
                    .into_iter()
                    .fold(base_height, |h, (c, txt)| {
                        let Some(&w) = widths.get(c) else { return h };
                        h.max(wrapped_cell_height(ui, txt, &font, w))
                    })
            }).collect()
        }, |_, _| {}, |row_ui, mut row| {
            let i = order[row.index()];
            let r = &rows[i];
            let Some(t) = &r.terminal else {
                row.col(|_| {});
                row.col(|ui| {
                    ui.weak(&r.label);
                });
                row.col(|_| {});
                row.col(|_| {});
                row.col(|ui| {
                    ui.weak(tr("spare"));
                });
                for _ in 0..5 {
                    row.col(|_| {});
                }
                return;
            };
            let menu = row_menu::begin(row_ui, ("terminal", t.id));
            let cell_label = |ui: &mut egui::Ui, txt: &str| {
                let label = if wrap { egui::Label::new(txt).wrap() } else { egui::Label::new(txt).truncate() };
                ui.add(label).on_hover_text(txt);
            };
            row.col(|ui| {
                let mut moved = None;
                ui.horizontal(|ui| {
                    st.numbering.mark(ui, &ids, t.id);
                    let kept = if st.numbering.marked.contains(&t.id) { marked } else { shut.moves.get(i).and_then(Option::as_deref) };
                    if let Some(why) = kept {
                        ui.label(RichText::new("🔒").color(crate::style::lock())).on_hover_text(why);
                        return;
                    }
                    if ui.add_enabled_ui(!sorted && commands && i > 0, |ui| icons::button(ui, Icon::ChevronUp, tr("Move up"))).inner.refused(&off).clicked() {
                        moved = Some(true);
                    }
                    if ui.add_enabled_ui(!sorted && commands && i + 1 < placed, |ui| icons::button(ui, Icon::ChevronDown, tr("Move down"))).inner.refused(&off).clicked() {
                        moved = Some(false);
                    }
                });
                // A marked row takes the other marked ones along.
                if let Some(up) = moved.filter(|_| st.numbering.marked.contains(&t.id)) {
                    out.steps.push(Step::MoveMarked { strip: strip.clone(), ids: st.numbering.ids(), to: Move::Steps(if up { -1 } else { 1 }) });
                    moved = None;
                }
                // Moving through the command, so the step is typed; the designations as they are.
                if let Some((terminal, before)) = moved.and_then(|up| strips::step(&session.prj, &strip, i, up)) {
                    out.steps.push(Step::Move { strip: strip.clone(), terminal, before });
                }
            });
            row.col(|ui| {
                // A new designation as the window always gave it, at every key; a typed key with a
                // level (`3@2`) with Enter, through the checked step.
                let named = kept(sections, |l| l.terminal(&session.prj, t));
                let w = ui.available_width().max(40.0);
                let field = ui.add_enabled_ui(named.is_none(), |ui| number_field(ui, egui::Id::unique("strip_number"), t.id, &r.label, w));
                if let Some(why) = named {
                    field.response.on_disabled_hover_text(why);
                }
                if let Some(label) = field.inner {
                    if strips::parse_key(&label).1.is_some() {
                        out.steps.push(Step::Key { strip: strip.clone(), id: t.id, key: label });
                    } else {
                        opens.push(Open::Relabel { strip: strip.clone(), page: t.page, sym: t.sym, id: t.id, label });
                    }
                }
            });
            row.col(|ui| {
                let levelled = kept(sections, |l| l.level(&session.prj, &shut.list, t));
                let (field, level) = ui.add_enabled_ui(levelled.is_none(), |ui| level_field(ui, ui.make_persistent_id(("strip_level", t.id)), r.level)).inner;
                field.on_disabled_hover_text(levelled.unwrap_or_default()).on_hover_text(tr("Level of a multi-level terminal: upper levels sit on the block of the terminal before, or on the block of their designation where a terminal of it has its level on the symbol"));
                if let Some(level) = level {
                    out.steps.push(Step::Level { strip: strip.clone(), terminal: t.clone(), level });
                }
            });
            row.col(|ui| {
                ui.push_id(t.id, |ui| {
                    // Jumpers know the terminal by its key (`designation@level` on a level of its symbol).
                    let mut j = r.jumper;
                    let jumper = ui.add_enabled(shut.data.is_none(), egui::DragValue::new(&mut j).range(0..=99).clamp_existing_to_range(false));
                    if jumper.on_hover_text(tr("0 = no jumper")).on_disabled_hover_text(why(&shut.data)).changed() {
                        opens.push(Open::Jumper { strip: strip.clone(), key: t.key.clone(), jumper: j });
                    }
                });
            });
            row.col(|ui| cell_label(ui, ext_texts[i]));
            row.col(|ui| cell_label(ui, &r.internal));
            row.col(|ui| cell_label(ui, &r.potential));
            row.col(|ui| cell_label(ui, fn_texts[i]));
            row.col(|ui| {
                if wrap {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                }
                if ui.link(&r.location).offered(tr("Show")).clicked() {
                    out.jump = Some((t.page, t.id));
                }
            });
            row.col(|ui| cell_label(ui, &types[i]));
            menu.end_at(row_ui, &[row.response().rect]);
        });
    });
    if check {
        session.check_scoped(plugins, &scope);
    }
    if spares != data.spares {
        opens.insert(0, Open::Spares { strip: strip.clone(), spares });
    }
    for open in opens {
        out.errors.extend(steps::open_edit(session, open).err());
    }
    out
}

/// What the PLC overview pane asks of the editor after drawing.
#[derive(Default)]
pub struct PlcOverviewOut {
    /// Why the data typed for the card was refused.
    pub error: Option<String>,
    /// Why what was typed for the points was refused (a released page): notes, not errors.
    pub notes: Vec<String>,
    /// The click that changes the project, one undo step.
    pub step: Option<Step>,
    /// The symbol table is to be saved (CSV).
    pub csv: bool,
    /// A symbol table is to be opened.
    pub import: bool,
    /// The page and the object to show.
    pub jump: Option<(usize, u64)>,
    /// The point to show in every view.
    pub probe: Option<plc::Point>,
}

/// The PLC overview pane: what was typed becomes an open edit, the clicks are given back. `sections`: what working
/// sections keep off the project, with the reason.
#[allow(clippy::too_many_lines)]
pub fn plc_overview_pane(session: &mut Session, plugins: &Plugins, st: &mut EngineeringUi, sections: &[Arc<ReadOnly>], ui: &mut egui::Ui) -> PlcOverviewOut {
    let mut out = PlcOverviewOut::default();
    let cards = plc::cards(&session.prj);
    if !st.card.is_empty() && !cards.contains(&st.card) {
        st.card.clear();
    }
    let card = st.card.clone();
    let points: Vec<plc::Point> =
        plc::points(&session.prj, session.analysis.drawn(&session.prj)).into_iter().filter(|p| card.is_empty() || p.card == card).collect();
    // Addresses used more than once, with the message of the check.
    let mut duplicates = std::collections::HashMap::new();
    for (addr, list) in plc::duplicate_addresses(&session.prj, &session.analysis.netlist) {
        let mut used: Vec<&str> = list.iter().map(|p| p.card.as_str()).collect();
        used.dedup();
        let message = if used.len() > 1 { tr_fmt!("PLC address {} used on several cards: {}", addr, used.join(", ")) } else { tr_fmt!("PLC address {} used {} times on card {}", addr, list.len(), used[0]) };
        for p in &list {
            duplicates.insert((p.id, p.channel_index), message.clone());
        }
    }
    let mut data = session.prj.plc_cards.get(&card).cloned().unwrap_or_default();
    let before = data.clone();
    let station = session.prj.plc.station_by_id(data.station).cloned();
    let (mut readdress, mut export) = (false, false);
    let mut edits: Vec<(plc::Point, String, String, String)> = Vec::new();
    ui.scope(|ui| {
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Card"));
                egui::ComboBox::from_id_salt("plccard").selected_text(if card.is_empty() { tr("all cards") } else { &card }).show_ui(ui, |ui| {
                    ui.selectable_value(&mut st.card, String::new(), tr("all cards"));
                    for c in &cards {
                        ui.selectable_value(&mut st.card, c.clone(), c);
                    }
                });
                ui.separator();
                export = icons::text_button(ui, Icon::Download, tr("Export symbol table (CSV)…")).on_hover_text(tr("Name; Data Type; Logical Address; Comment – for PLC programming tools")).clicked();
                out.import = icons::text_button(ui, Icon::Upload, tr("Import symbol table…")).on_hover_text(tr("Takes the comments as function texts (matched by address)")).clicked();
            });
        });
        if !card.is_empty() {
            openecraft_ui::ui_kit::card(ui, |ui| {
                let shut = kept(sections, |l| l.device(&card));
                let start = st.card_kept.kept(session, sections, &format!("start {card}"), |l| l.starts(&session.prj, &card));
                let addressed = st.card_kept.kept(session, sections, &format!("addresses {card}"), |l| l.readdresses(&session.prj, &card));
                let (start, addressed) = (start.as_deref(), addressed.as_deref());
                super::remote_ui::kept_note(ui, shut);
                ui.horizontal_wrapped(|ui| {
                    if shut.is_some() {
                        ui.disable();
                    }
                    ui.label(tr("Start byte"));
                    ui.add_enabled(start.is_none(), egui::DragValue::new(&mut data.start_byte).range(0..=65535).clamp_existing_to_range(false)).on_disabled_hover_text(start.or(shut).unwrap_or_default());
                    ui.label(tr("Rack"));
                    // A card on a station picks one of its racks, one without station keeps a number.
                    match &station {
                        Some(station) => {
                            super::plc_ui::rack_combo(ui, "plccardrack", &mut data.rack, station);
                            if data.rack != before.rack {
                                data.rack_number.clear();
                            }
                        }
                        None => _ = ui.add(egui::TextEdit::singleline(&mut data.rack_number).desired_width(40.0)),
                    }
                    ui.label(tr("Slot"));
                    ui.add(egui::TextEdit::singleline(&mut data.slot).desired_width(40.0));
                    ui.label(tr("Description"));
                    ui.add(openecraft_ui::ui_kit::text_field(ui, &mut data.description, 180.0));
                });
                // The addresses are on the pages, whatever the settings of the card.
                ui.horizontal(|ui| {
                    readdress = ui
                        .add_enabled(steps::plc_on(plugins) && addressed.is_none(), egui::Button::new(tr("Readdress card")))
                        .on_hover_text(tr("Consecutive addresses from the start byte, in schematic order"))
                        .on_disabled_hover_text(addressed.unwrap_or(steps::plc_off()))
                        .clicked();
                });
            });
            ui.add_space(4.0);
        }
        egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
            egui::Grid::new("plcpoints").striped(true).num_columns(9).spacing([10.0, 4.0]).show(ui, |ui| {
                for h in [tr("Card"), tr("Channel"), tr("Terminal"), tr("Address"), tr("Type"), tr("Symbolic address"), tr("Function text"), tr("Connected to"), tr("Location")] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                // One cell per widget: a scope (push_id) would put the whole row into
                // one cell. The ids follow the point, so a row keeps the focus when
                // its new address sorts it elsewhere.
                let shown = session.probe.shown(&session.prj, &session.analysis, session.page, &[], &points);
                for p in &points {
                    let menu = row_menu::begin(ui, (p.id, p.channel_index));
                    let key = (p.id, p.channel_index);
                    let probed = shown.plc.contains(&(p.page, p.id, p.channel_index));
                    if ui.selectable_label(probed, &p.card).clicked() {
                        out.probe = Some(p.clone());
                    }
                    ui.label(&p.channel);
                    ui.label(&p.terminal);
                    let mut addr = p.address.clone();
                    let mut edit = egui::TextEdit::singleline(&mut addr).id_salt(("plcaddr", key));
                    if duplicates.contains_key(&key) {
                        edit = edit.text_color(ui.visuals().error_fg_color);
                    }
                    let shut = kept(sections, |l| l.plc_point(&session.prj, p.id, p.channel_index));
                    let named = kept(sections, |l| l.plc_symbolic(&session.prj, p.id, p.channel_index));
                    // A field that may not change shows why.
                    let field = |ui: &mut egui::Ui, width: f32, edit: egui::TextEdit<'_>, why: Option<&str>| {
                        let size = [width, ui.spacing().interact_size.y];
                        ui.add_enabled_ui(why.is_none(), |ui| ui.add_sized(size, edit)).inner.on_disabled_hover_text(why.unwrap_or_default())
                    };
                    let r = field(ui, 70.0, edit, shut);
                    if let Some(message) = duplicates.get(&key) {
                        r.on_hover_text(message);
                    }
                    ui.label(p.io_kind());
                    let mut symbolic = p.symbolic.clone();
                    // Without one entered the field shows the one determined (E-10-036).
                    let r = field(ui, 160.0, egui::TextEdit::singleline(&mut symbolic).id_salt(("plcsym", key)).hint_text(p.determined.as_str()), named);
                    if !p.determined.is_empty() {
                        r.on_hover_text(tr_fmt!("Determined by target tracking: {}", p.determined));
                    }
                    let mut text = p.function_text.clone();
                    field(ui, 200.0, egui::TextEdit::singleline(&mut text).id_salt(("plctext", key)), shut);
                    if addr != p.address || text != p.function_text || symbolic != p.symbolic {
                        edits.push((p.clone(), addr, symbolic, text));
                    }
                    ui.label(&p.connected);
                    if ui.link(&p.location).offered(tr("Show")).clicked() {
                        out.jump = Some((p.page, p.id));
                    }
                    ui.end_row();
                    menu.end(ui);
                }
            });
            if points.is_empty() {
                ui.weak(tr("No PLC inputs / outputs placed."));
            }
        });
    });
    if data != before {
        out.error = super::plc_ui::open_card(session, &card, data).err();
    }
    for (point, address, symbolic, comment) in edits {
        out.notes.extend(steps::open_edit(session, Open::PlcPoint { point: Box::new(point), address, symbolic, comment }).err());
    }
    if readdress {
        out.step = Some(Step::Readdress(card));
    }
    out.csv = export;
    out
}
