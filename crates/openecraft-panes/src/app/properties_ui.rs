//! Property database window (definitions, function definitions, placement schemes,
//! values of any object) and the property grid shown in the property editor.

use openecraft_ui::icons::{self, Icon};
use openecraft_ui::table::{Column, Table, wrapped_cell_height};
use openecraft_i18n::{tr, tr_fmt};
use super::edit_copy;
use super::property_editors_ui::{self, EditorState};
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::block_format::{self, queries::Reader};
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::functions::{self, FnCategory, FunctionDef};
use openecraft_core::letter_codes;
use openecraft_core::model::*;
use openecraft_core::parts::FnKind;
use openecraft_core::properties::{self, DataType, FormatDef, Group, Library, Object, ObjectClass, Origin, OverrideLevel, PropDef, Protection};
use openecraft_core::props::{self, Scheme};
use openecraft_core::symbols::{self, Anchor};
use openecraft_core::units::UnitGroup;
use egui::RichText;
use openecraft_ui::ui_kit::{card, card_header, row_from_right, segmented_tabs, toolbar};
use openecraft_ui::row_menu::{self, Offered};

pub mod uses;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Definitions,
    Functions,
    Schemes,
    Values,
    Gallery,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Target {
    #[default]
    Project,
    Page,
    Device,
    Cable,
}

/// Filter and edit state of one property grid.
#[derive(Default)]
pub struct GridState {
    pub filter: String,
    /// Also groups that do not fit the function definition.
    pub all: bool,
    pub filled: bool,
    /// Value key and text being edited (taken over when the field loses focus).
    pub editing: Option<(String, String)>,
    pub error: Option<String>,
    /// Unit symbol the value of a quantity property is shown and typed in, by value key.
    pub units: std::collections::HashMap<String, String>,
    /// The property editor of a plugin that is open.
    pub editor: EditorState,
}

#[derive(Default)]
pub struct PropertiesUi {
    pub open: bool,
    pub tab: Tab,
    pub filter: String,
    pub class: Option<ObjectClass>,
    pub group: Option<Group>,
    /// User defined property being edited (new or existing).
    pub draft: Option<Draft>,
    /// Counts the drafts: the format dialog of a draft saves only into the same one.
    pub draft_gen: u64,
    /// The project the pane shows (`App::current` while it is drawn) and the one of the draft.
    pub project: u32,
    pub draft_project: u32,
    pub function: String,
    pub function_filter: String,
    pub scheme: String,
    pub new_scheme: String,
    pub target: Target,
    pub target_key: String,
    pub device_grid: GridState,
    pub function_grid: GridState,
    pub cable_grid: GridState,
    pub values_grid: GridState,
    /// The properties several selected symbols have in common.
    pub shared: super::properties_panel::shared::SharedGrids,
    pub gallery_filter: String,
    /// The entry of the gallery selected, with the object it is shown at and what it gives there.
    pub gallery: Option<(String, Option<(String, String)>)>,
    /// Where the user defined properties are used.
    pub uses: uses::UsesUi,
}

impl PropertiesUi {
    /// Opens a definition in the draft editor.
    pub fn edit(&mut self, mut d: PropDef) {
        open_kinds(&mut d);
        if d.ty == DataType::Quantity {
            d.default = d.format(&d.default);
        }
        self.set_draft(Some(Draft { choices: d.choices.join(", "), bounds: d.bounds.map(|b| b.text()).unwrap_or_default(), def: d }));
    }

    pub fn set_draft(&mut self, draft: Option<Draft>) {
        self.draft = draft;
        self.draft_gen += 1;
        self.draft_project = self.project;
    }

    /// The definition being edited for `project`, for the format dialog.
    pub fn draft_def(&self, project: u32) -> Option<&PropDef> {
        self.draft.as_ref().filter(|_| self.draft_project == project).map(|d| &d.def)
    }

    /// The generation of the draft being edited.
    pub fn draft_gen(&self) -> u64 {
        self.draft_gen
    }

    /// Gives the draft of generation `generation` the text of a format, if its format is still
    /// `opened`.
    pub fn set_draft_format(&mut self, generation: u64, opened: &str, text: &str) -> Result<(), String> {
        let same = generation == self.draft_gen;
        let Some(d) = self.draft.as_mut().map(|d| &mut d.def).filter(|d| same && d.format.text == opened) else {
            return Err(tr("The format changed while this dialog was open. Reopen it to edit the format.").into());
        };
        // A changed text brings no bindings: those of the old text would fall on other names.
        if d.format.text != text {
            d.format = FormatDef { text: text.into(), ..Default::default() };
        }
        Ok(())
    }
}

/// A definition being edited with the fields that are typed as text.
#[derive(Clone, Default)]
pub struct Draft {
    pub def: PropDef,
    /// Values of a selection list separated by commas.
    pub choices: String,
    /// `min..max`, either side may be empty.
    pub bounds: String,
}

/// What the pane asks of the app besides the steps.
pub enum Action {
    Import,
    Export,
    /// Open the format dialog for a definition.
    EditFormat(String),
    /// Open the format dialog for the definition being edited.
    FormatDraft,
    /// Show the object on its page.
    Show(Object),
}

/// A click of the pane: one undo step each. Entries are addressed by their key or name, with the row or the id
/// they were shown at: a step refuses when that changed.
pub enum Step {
    /// Saves the draft as a user defined property.
    Define(Box<Draft>),
    /// Removes the user defined property of the key and the id; one in use is refused.
    Undefine(String, properties::PropId),
    /// Removes the user defined properties nothing uses.
    RemoveUnused,
    /// A project function definition based on the one of the key, which is selected.
    DeriveFunction(String),
    /// Removes the project function definition of the key.
    DeleteFunction(String),
    /// Gives the project function definition of the key the item number (empty: takes it back).
    Number(String, String),
    /// Gives the function definition of the key a default value of the property of the second key.
    AddDefault(String, String),
    /// Removes the default value of the property of the second key from the function definition of the key.
    RemoveDefault(String, String),
    /// A new, empty placement scheme of the name, which is selected.
    NewScheme(String),
    /// A project scheme based on the built-in one of the name, which is selected.
    DuplicateScheme(String),
    /// Removes the project placement scheme of the name.
    DeleteScheme(String),
    /// Places the property of the key at the end of the scheme of the name.
    AddEntry(String, String),
    /// Removes the property of the row and the key from the scheme of the name.
    RemoveEntry(String, usize, String),
    /// Places the scheme of the name again at all symbols using it.
    Reapply(String),
    /// Sets the value of the key of the object (empty: removes it).
    Set(Object, String, String),
    /// Turns the value its format computes into the object's own value.
    Freeze(Object, String),
    /// Sets the value of the key for the whole project (empty: removes it).
    Project(String, String),
    /// Adds what a property library holds.
    Import(Box<Library>),
    /// Adds the entry of the property gallery to the project.
    FromGallery(String),
}

/// An edit of the function definition or placement scheme being typed into: it stays open while the user types or
/// drags, one undo step after the gesture.
pub enum Edit {
    Function(FunctionDef),
    Scheme(Scheme),
}

/// What a tab asks of the app after drawing.
#[derive(Default)]
pub struct Out {
    pub action: Option<Action>,
    pub steps: Vec<Step>,
    pub edit: Option<Edit>,
}

/// Whether `a` and `b` differ, a number that is not one too (`!=` never finds such a value equal to itself): compared
/// as printed, where NaN equals NaN and differs from infinity.
pub fn differ<T: PartialEq + std::fmt::Debug>(a: &T, b: &T) -> bool {
    a != b && format!("{a:?}") != format!("{b:?}")
}

// ------------------------------------------------------------------ definitions

/// Draws the property definitions; `commands`: the commands of the properties plugin are there.
#[allow(clippy::too_many_lines)]
pub fn definitions_tab(ui: &mut egui::Ui, prj: &Project, st: &mut PropertiesUi, out: &mut Out, commands: bool) {
    toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut st.filter).hint_text(tr("Filter")).desired_width(160.0));
            egui::ComboBox::from_id_salt("pdb_class").selected_text(st.class.map(|c| c.title()).unwrap_or(tr("All objects"))).show_ui(ui, |ui| {
                ui.selectable_value(&mut st.class, None, tr("All objects"));
                for c in ObjectClass::ALL {
                    ui.selectable_value(&mut st.class, Some(c), c.title());
                }
            });
            egui::ComboBox::from_id_salt("pdb_group").selected_text(st.group.map(|g| g.title()).unwrap_or(tr("All groups"))).show_ui(ui, |ui| {
                ui.selectable_value(&mut st.group, None, tr("All groups"));
                for g in Group::ALL {
                    ui.selectable_value(&mut st.group, Some(g), g.title());
                }
            });
            egui::ComboBox::from_id_salt("pdb_usage").selected_text(st.uses.filter.map_or(tr("Used and unused"), |u| u.title())).show_ui(ui, |ui| {
                ui.selectable_value(&mut st.uses.filter, None, tr("Used and unused"));
                for u in uses::Usage::ALL {
                    ui.selectable_value(&mut st.uses.filter, Some(u), u.title());
                }
            });
            if icons::text_button(ui, Icon::Plus, tr("User defined property")).clicked() {
                let class = st.class.filter(|c| *c != ObjectClass::Part).unwrap_or_default();
                st.set_draft(Some(Draft { def: PropDef { key: "user.".into(), class, group: Group::User, kinds: vec![class], ..Default::default() }, ..Default::default() }));
            }
            let unused = st.uses.unused();
            let remove = ui.add_enabled_ui(commands && !unused.is_empty(), |ui| icons::text_button(ui, Icon::Delete, tr("Remove unused"))).inner;
            if remove.on_hover_text(tr_fmt!("Removes the user properties nothing in the project uses, in one undo step: {}", unused.join(", "))).clicked() {
                out.steps.push(Step::RemoveUnused);
            }
        });
    });
    ui.add_space(4.0);
    let total: usize = properties::all_defs(prj).count();
    let values: usize = properties::all_defs(prj).map(|d| d.value_keys().len()).sum();
    ui.weak(tr_fmt!("{} property definitions with {} values including the indexed ones", total, values));
    if let Some(draft) = &mut st.draft {
        ui.add_space(4.0);
        let format_clicked = card(ui, |ui| draft_editor(ui, prj, draft));
        if format_clicked {
            out.action = Some(Action::FormatDraft);
        }
        let draft = st.draft.clone().unwrap_or_default();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button(tr("Save")).clicked() {
                out.steps.push(Step::Define(Box::new(draft)));
            }
            if ui.button(tr("Cancel")).clicked() {
                st.set_draft(None);
            }
        });
    }
    uses::places_card(ui, st, out);
    ui.add_space(6.0);
    let f = st.filter.to_lowercase();
    let rows: Vec<PropDef> = properties::all_defs(prj)
        .filter(|d| st.uses.shows(d))
        .filter(|d| st.class.is_none_or(|c| d.class == c) && st.group.is_none_or(|g| d.group == g))
        .filter(|d| f.is_empty() || d.title().to_lowercase().contains(&f) || d.key.contains(&f) || d.unit.to_lowercase() == f)
        .cloned()
        .collect();
    let mut edit = None;
    let mut remove = None;
    let mut find = None;
    card(ui, |ui| {
        let cols = [
            Column::new("name", tr("Name")),
            Column::new("key", tr("Key")),
            Column::new("object", tr("Object")),
            Column::new("group", tr("Group")),
            Column::new("type", tr("Type")),
            Column::new("unit", tr("Unit")),
            Column::new("uses", tr("Number of uses")),
            Column::new("actions", "").fixed(170.0),
        ];
        let mut table = Table::new(ui, "pdb_defs", &cols);
        let name = |d: &PropDef| if d.indices > 0 { format!("{} [1…{}]", d.title(), d.indices) } else { d.title() };
        let names: Vec<String> = rows.iter().map(|d| if d.deprecated { tr_fmt!("{} (deprecated)", name(d)) } else { name(d) }).collect();
        let counts: Vec<String> = rows.iter().map(|d| st.uses.count(&d.key).map(|n| n.to_string()).unwrap_or_default()).collect();
        let types: Vec<String> = rows.iter().map(|d| if d.ty == DataType::Choice && !d.choices.is_empty() { format!("{}: {}", d.ty.title(), d.choices.join(", ")) } else { d.ty.title().into() }).collect();
        if table.fit_all_requested() {
            table.fit_all_content(ui, |col| -> Vec<&str> {
                match col {
                    0 => names.iter().take(500).map(String::as_str).collect(),
                    1 => rows.iter().take(500).map(|d| d.key.as_str()).collect(),
                    2 => rows.iter().take(500).map(|d| d.class.title()).collect(),
                    3 => rows.iter().take(500).map(|d| d.group.title()).collect(),
                    4 => types.iter().take(500).map(String::as_str).collect(),
                    5 => rows.iter().take(500).map(|d| d.unit.as_str()).collect(),
                    6 => counts.iter().take(500).map(String::as_str).collect(),
                    _ => Vec::new(),
                }
            });
        } else if let Some(col) = table.auto_size_column() {
            match col {
                0 => table.fit_content(ui, col, names.iter().map(String::as_str)),
                1 => table.fit_content(ui, col, rows.iter().map(|d| d.key.as_str())),
                2 => table.fit_content(ui, col, rows.iter().map(|d| d.class.title())),
                3 => table.fit_content(ui, col, rows.iter().map(|d| d.group.title())),
                4 => table.fit_content(ui, col, types.iter().map(String::as_str)),
                5 => table.fit_content(ui, col, rows.iter().map(|d| d.unit.as_str())),
                6 => table.fit_content(ui, col, counts.iter().map(String::as_str)),
                _ => {}
            }
        }
        let mut order: Vec<usize> = (0..rows.len()).collect();
        if let Some(sort) = table.sort() {
            order.sort_by(|&a, &b| {
                let cell = |i: usize| match sort.column {
                    0 => names[i].as_str(),
                    1 => rows[i].key.as_str(),
                    2 => rows[i].class.title(),
                    3 => rows[i].group.title(),
                    4 => types[i].as_str(),
                    5 => rows[i].unit.as_str(),
                    6 => counts[i].as_str(),
                    _ => "",
                };
                sort.compare(cell(a), cell(b))
            });
        }
        let wrap = table.wrap();
        table.hold_order(ui, &mut order);
        table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            order.iter().map(|&i| {
                let d = &rows[i];
                [names[i].as_str(), d.key.as_str(), d.class.title(), d.group.title(), types[i].as_str(), d.unit.as_str()].iter().enumerate().fold(base_height, |h, (c, txt)| {
                    let Some(&w) = widths.get(c) else { return h };
                    h.max(wrapped_cell_height(ui, txt, &font, w))
                })
            }).collect()
        }, |_, _| {}, |row_ui, mut row| {
            let i = order[row.index()];
            let d = &rows[i];
            let menu = row_menu::begin(row_ui, ("definition", &d.key));
            let cell_label = |ui: &mut egui::Ui, rt: RichText, tip: &str| {
                let label = if wrap { egui::Label::new(rt).wrap() } else { egui::Label::new(rt).truncate() };
                ui.add(label).on_hover_text(tip);
            };
            row.col(|ui| cell_label(ui, RichText::new(&names[i]), &names[i]));
            row.col(|ui| cell_label(ui, RichText::new(&d.key).monospace().small(), &d.key));
            row.col(|ui| cell_label(ui, RichText::new(d.class.title()), d.class.title()));
            row.col(|ui| cell_label(ui, RichText::new(d.group.title()), d.group.title()));
            row.col(|ui| cell_label(ui, RichText::new(&types[i]), &types[i]));
            row.col(|ui| cell_label(ui, RichText::new(&d.unit), &d.unit));
            row.col(|ui| cell_label(ui, RichText::new(&counts[i]), tr("The objects with a value of it, and the formats, library items, settings and revisions that name it")));
            row.col(|ui| {
                ui.horizontal(|ui| {
                    if d.builtin {
                        let kind = if d.read_only { tr("computed") } else if d.field { tr("model") } else { tr("built-in") };
                        ui.weak(kind);
                    } else {
                        if icons::button(ui, Icon::Markup, tr("Edit")).clicked() {
                            edit = Some(d.clone());
                        }
                        if d.indices == 0 && ui.small_button(tr("Format…")).on_hover_text(tr("Edits the format of a block property as text or as a list of elements")).offered(tr("Format…")).clicked() {
                            out.action = Some(Action::EditFormat(d.key.clone()));
                        }
                        if icons::button(ui, Icon::Find, tr("Find where used")).clicked() {
                            find = Some(d.key.clone());
                        }
                        let used = st.uses.count(&d.key).is_some_and(|n| n > 0);
                        let why = if commands { tr("The property is in use; Find where used lists the places") } else { tr("The plugin of properties is switched off") };
                        if ui.add_enabled_ui(commands && !used, |ui| icons::button(ui, Icon::Delete, tr("Delete the property"))).inner.refused(why).clicked() {
                            remove = Some((d.key.clone(), d.id));
                        }
                    }
                });
            });
            menu.end_at(row_ui, &[row.response().rect]);
        });
    });
    if let Some(d) = edit {
        st.edit(d);
    }
    if let Some((key, id)) = remove {
        out.steps.push(Step::Undefine(key, id));
    }
    if find.is_some() {
        st.uses.shown = find;
    }
}

/// The definition a draft stands for: the typed fields parsed, a single kind left out.
pub fn draft_definition(draft: Draft) -> Result<PropDef, String> {
    let Draft { mut def, choices, bounds } = draft;
    def.choices = choices.split(',').map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect();
    def.bounds = properties::parse_bounds(&bounds)?;
    // A default typed as a bare number is in the unit of the definition, as in the value fields (#1211).
    if def.ty == DataType::Quantity {
        def.default = def.entry_text(&def.default, &def.unit);
    }
    if def.kinds == [def.class] {
        def.kinds.clear();
    }
    Ok(def)
}

/// A new object class takes the place of the old one among the kinds the property applies to.
pub fn change_class(d: &mut PropDef, old: ObjectClass) {
    if d.class != old {
        if let Some(at) = d.kinds.iter().position(|k| *k == old) {
            d.kinds.remove(at);
            if !d.kinds.contains(&d.class) {
                d.kinds.insert(at, d.class);
            }
        }
    }
}

/// A draft shows the kinds as the checkboxes: an empty list means the class alone.
pub fn open_kinds(d: &mut PropDef) {
    if d.kinds.is_empty() {
        d.kinds.push(d.class);
    }
}

/// Who may change the values of a property (roadmap 2.36).
fn protection_picker(ui: &mut egui::Ui, protection: &mut Protection) {
    let title = |p: Protection| match p {
        Protection::ReadOnly => tr("Read only"),
        Protection::Locked | Protection::Unknown => tr("Locked"),
        Protection::None => tr("None"),
    };
    egui::ComboBox::from_id_salt("pdb_protection").selected_text(title(*protection)).show_ui(ui, |ui| {
        for p in [Protection::None, Protection::ReadOnly, Protection::Locked] {
            ui.selectable_value(protection, p, title(p));
        }
    })
    .response
    .on_hover_text(tr("Read only: only imports, scripts and plugins change the values; locked: nothing changes them"));
}

fn description_rows(ui: &mut egui::Ui, d: &mut PropDef) {
    ui.label(tr("Description"));
    ui.text_edit_singleline(&mut d.description);
    ui.end_row();
    ui.label(tr("Deprecated"));
    ui.checkbox(&mut d.deprecated, tr("Not for new use")).on_hover_text(tr("The values stay and show; the property is no longer offered where it has none"));
    ui.end_row();
}

/// Shows a draft; gives whether its format is to be edited.
pub fn draft_editor(ui: &mut egui::Ui, prj: &Project, draft: &mut Draft) -> bool {
    let Draft { def: d, choices, bounds } = draft;
    let mut format = false;
    let exists = prj.property_db.properties.iter().any(|x| x.key == d.key);
    let class_before = d.class;
    egui::Grid::new("pdb_draft").num_columns(4).show(ui, |ui| {
        ui.label(tr("Key"));
        ui.add_enabled(!exists, openecraft_ui::ui_kit::text_field(ui, &mut d.key, 160.0).font(egui::TextStyle::Monospace));
        ui.label(tr("Name"));
        ui.text_edit_singleline(&mut d.name);
        ui.end_row();
        ui.label(tr("Object"));
        egui::ComboBox::from_id_salt("draft_class").selected_text(d.class.title()).show_ui(ui, |ui| {
            for c in ObjectClass::ALL.into_iter().filter(|c| *c != ObjectClass::Part) {
                ui.selectable_value(&mut d.class, c, c.title());
            }
        });
        change_class(d, class_before);
        ui.label(tr("Group"));
        egui::ComboBox::from_id_salt("draft_group").selected_text(d.group.title()).show_ui(ui, |ui| {
            for g in Group::ALL {
                ui.selectable_value(&mut d.group, g, g.title());
            }
        });
        ui.end_row();
        ui.label(tr("Applies to"));
        ui.horizontal_wrapped(|ui| {
            for c in ObjectClass::ALL.into_iter().filter(|c| *c != ObjectClass::Part) {
                let mut on = d.kinds.contains(&c);
                if ui.checkbox(&mut on, c.title()).changed() {
                    if on {
                        d.kinds.push(c);
                    } else {
                        d.kinds.retain(|k| *k != c);
                    }
                }
            }
        });
        ui.end_row();
        ui.label(tr("Type"));
        egui::ComboBox::from_id_salt("draft_type").selected_text(d.ty.title()).show_ui(ui, |ui| {
            for t in DataType::ALL.into_iter().chain([DataType::Quantity]) {
                ui.selectable_value(&mut d.ty, t, t.title());
            }
        });
        if d.ty == DataType::Quantity {
            let group = d.unit_group();
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("draft_unit_group").selected_text(group.map_or("–", |g| g.name())).show_ui(ui, |ui| {
                    for g in UnitGroup::ALL {
                        if ui.selectable_label(group == Some(*g), g.name()).clicked() && group != Some(*g) {
                            d.unit_group = g.key().to_string();
                            d.unit = g.base().symbol.to_string();
                        }
                    }
                });
                if let Some(g) = group {
                    egui::ComboBox::from_id_salt("draft_unit")
                        .selected_text(d.unit.as_str())
                        .width(60.0)
                        .show_ui(ui, |ui| {
                            for u in g.units() {
                                ui.selectable_value(&mut d.unit, u.symbol.to_string(), u.symbol);
                            }
                        })
                        .response
                        .on_hover_text(tr("Display unit; values are stored in SI"));
                }
            });
        } else {
            ui.label(tr("Unit"));
            ui.add(egui::TextEdit::singleline(&mut d.unit).desired_width(60.0));
        }
        ui.end_row();
        ui.label(tr("Indices"));
        ui.add(egui::DragValue::new(&mut d.indices).range(0..=500).clamp_existing_to_range(false)).on_hover_text(tr("0 = a single value; otherwise values [1] … [n]"));
        ui.label(tr("Default"));
        ui.text_edit_singleline(&mut d.default);
        ui.end_row();
        if d.ty == DataType::Choice {
            ui.label(tr("Choices"));
            ui.text_edit_singleline(choices).on_hover_text(tr("Values separated by commas"));
            ui.end_row();
        }
        if matches!(d.ty, DataType::Integer | DataType::Real | DataType::Quantity) {
            ui.label(tr("Bounds"));
            ui.add(egui::TextEdit::singleline(bounds).hint_text(tr("min..max")).desired_width(120.0)).on_hover_text(tr("Smallest and largest value as min..max, either side may be left out; a quantity in SI units (W, V, m, …)"));
            ui.end_row();
        }
        ui.label(tr("Pattern"));
        ui.add(openecraft_ui::ui_kit::text_field(ui, &mut d.pattern, 160.0)).on_hover_text(tr("Regular expression a value has to match"));
        ui.end_row();
        ui.label(tr("Protection"));
        protection_picker(ui, &mut d.protection);
        ui.end_row();
        if matches!(d.ty, DataType::Text | DataType::MultiLine) {
            ui.label(tr("Translation"));
            ui.checkbox(&mut d.translate, tr("Translate the values")).on_hover_text(tr("The values are texts in the source language: the dictionary translates them and the missing words list them"));
            ui.end_row();
        }
        description_rows(ui, d);
        ui.label(tr("Values may be set for")).on_hover_text(tr("The levels at which a value may be set: for the project, in a function definition, for a single object"));
        ui.horizontal(|ui| {
            let mut levels: Vec<OverrideLevel> = OverrideLevel::ALL.into_iter().filter(|l| d.allows(*l)).collect();
            let before = levels.clone();
            for l in OverrideLevel::ALL {
                let mut on = levels.contains(&l);
                if ui.checkbox(&mut on, tr(l.title())).changed() {
                    levels.retain(|x| *x != l);
                    if on {
                        levels.push(l);
                    }
                }
            }
            if levels != before {
                d.override_levels = OverrideLevel::stored(levels.iter().map(|l| l.key().to_string()).collect());
            }
        });
        ui.end_row();
        // A block property keeps its format when it is saved here; the format dialog changes it.
        if d.indices == 0 {
            ui.label(tr("Format"));
            ui.horizontal(|ui| {
                format |= ui.button(tr("Format…")).on_hover_text(tr("Edits the format of a block property as text or as a list of elements")).clicked();
                ui.add(egui::Label::new(RichText::new(d.format.text.as_str()).monospace().weak()).truncate());
            });
            ui.end_row();
        }
        if !d.format.is_empty() {
            // The sizes of the sets scan the whole project: kept for a second, not per frame.
            let sizes = {
                let (now, id) = (ui.input(|i| i.time), egui::Id::unique("block_format_set_sizes"));
                match ui.data(|m| m.get_temp::<(f64, block_format::SetSizes)>(id)).filter(|(at, _)| now - at < 1.0) {
                    Some((_, sizes)) => sizes,
                    None => {
                        let sizes = block_format::SetSizes::of(prj);
                        ui.data_mut(|m| m.insert_temp(id, (now, sizes)));
                        sizes
                    }
                }
            };
            if let Some(steps) = block_format::cost_with(d, &sizes) {
                ui.label(tr("Estimated steps"));
                steps_label(ui, steps);
                ui.end_row();
            }
        }
    });
    format
}

/// The premade properties: a list to search, and the selected one with a preview and the button that adds it.
pub fn gallery_tab(ui: &mut egui::Ui, prj: &Project, entries: &[&openecraft_core::property_gallery::Entry], st: &mut PropertiesUi, out: &mut Out, commands: bool) {
    use openecraft_core::property_gallery::preview;
    egui::Panel::left("gallery_list_panel").resizable(true).default_size(260.0).size_range(160.0..=440.0).show(ui, |ui| {
        card(ui, |ui| {
            ui.add(egui::TextEdit::singleline(&mut st.gallery_filter).hint_text(tr("Filter")).desired_width(f32::INFINITY));
            ui.add_space(4.0);
            egui::ScrollArea::vertical().id_salt("gallery_list").auto_shrink([false, false]).show(ui, |ui| {
                for e in entries.iter().filter(|e| e.matches(&st.gallery_filter)) {
                    let selected = st.gallery.as_ref().is_some_and(|(k, _)| *k == e.key);
                    if ui.selectable_label(selected, e.title()).on_hover_text(e.description()).opens("gallery", &e.key, selected).clicked() {
                        // Looked for once, when it is selected: it may read the whole project.
                        st.gallery = Some((e.key.to_string(), preview(prj, e).map(|(o, text)| (o.title(prj), text))));
                    }
                }
            });
        });
    });
    let menu = row_menu::actions(ui, "gallery");
    egui::CentralPanel::default().show(ui, |ui| {
        card(ui, |ui| {
            let Some((e, shown)) = st.gallery.as_ref().and_then(|(k, shown)| Some((entries.iter().find(|e| e.key == *k)?, shown))) else {
                ui.weak(tr("Select a premade property. It is not part of the project until you add it; then its format can be changed like that of any other."));
                return;
            };
            egui::ScrollArea::vertical().id_salt("gallery_details").auto_shrink([false, false]).show(ui, |ui| {
                card_header(ui, &e.title());
                ui.label(e.description());
                ui.weak(format!("{}: {}", tr("Object"), e.class.title()));
                ui.add_space(4.0);
                if ui.add_enabled(commands, egui::Button::new(tr("Add to project"))).offered(tr("Add to project")).refused(tr("The plugin of properties is switched off")).clicked() {
                    out.steps.push(Step::FromGallery(e.key.to_string()));
                }
                ui.add_space(6.0);
                match shown {
                    Some((object, text)) => {
                        ui.label(RichText::new(tr_fmt!("Preview at {}", object)).strong());
                        ui.label(RichText::new(text).monospace());
                    }
                    None => {
                        ui.weak(tr("No object of this project gives a text for it"));
                    }
                }
                ui.add_space(6.0);
                ui.label(RichText::new(tr("Format")).strong());
                ui.label(RichText::new(e.format.as_ref()).monospace());
            });
        });
    });
    menu.end_actions(ui.ctx());
}

/// The estimated steps of a format, in the warning colour above the limit of a slow one.
pub fn steps_label(ui: &mut egui::Ui, steps: u64) {
    let mut text = RichText::new(steps.to_string());
    if steps > block_format::EXPENSIVE_STEPS {
        text = text.color(ui.visuals().warn_fg_color);
    }
    let limits = (block_format::EXPENSIVE_STEPS, openecraft_core::format_lang::DEFAULT_BUDGET);
    ui.label(text).on_hover_text(tr_fmt!("A format of more than {} steps is slow; one may take at most {}", limits.0, limits.1));
}

// ------------------------------------------------------------- function definitions

pub fn functions_tab(ui: &mut egui::Ui, prj: &Project, st: &mut PropertiesUi, out: &mut Out, commands: bool) {
    let usage = functions::usage(prj);
    egui::Panel::left("fn_list_panel").resizable(true).default_size(260.0).size_range(160.0..=440.0).show(ui, |ui| {
        card(ui, |ui| {
            ui.add(egui::TextEdit::singleline(&mut st.function_filter).hint_text(tr("Filter")).desired_width(f32::INFINITY));
            ui.add_space(4.0);
            let f = st.function_filter.to_lowercase();
            egui::ScrollArea::vertical().id_salt("fn_list").auto_shrink([false, false]).show(ui, |ui| {
                for c in FnCategory::ALL {
                    let defs: Vec<&FunctionDef> = functions::all(prj).filter(|d| d.category == c && (f.is_empty() || d.title().to_lowercase().contains(&f) || d.key.contains(&f))).collect();
                    if defs.is_empty() {
                        continue;
                    }
                    egui::CollapsingHeader::new(c.title()).id_salt(("fncat", c)).default_open(!f.is_empty()).show(ui, |ui| {
                        for d in defs {
                            let n = usage.get(&d.key).copied().unwrap_or(0);
                            let label = if n > 0 { format!("{} ({n})", d.title()) } else { d.title() };
                            let text = if d.builtin { RichText::new(label) } else { RichText::new(label).strong() };
                            if ui.selectable_label(st.function == d.key, text).opens("function", &d.key, st.function == d.key).clicked() {
                                st.function = d.key.clone();
                            }
                        }
                    });
                }
            });
        });
    });
    egui::CentralPanel::default().show(ui, |ui| {
        egui::ScrollArea::vertical().id_salt("fn_details_scroll").auto_shrink([false, false]).show(ui, |ui| {
            let menu = row_menu::actions(ui, "function");
            function_details(ui, prj, st, out, commands);
            menu.end_actions(ui.ctx());
        });
    });
}

/// The item number of a project item, a row of a grid with two columns: gives the number typed once the field is left,
/// for the command `set_item_number`, which knows the numbers of the other items. The segments are the label's tooltip.
pub fn number_row(ui: &mut egui::Ui, prj: &Project, kind: &str, key: &str, now: &str) -> Option<String> {
    use openecraft_core::item_numbers;
    let segments = item_numbers::applying(prj, kind).map(|s| s.segments.iter().map(item_numbers::segment_name).collect::<Vec<_>>().join(" . ")).unwrap_or_default();
    ui.label(tr("Item number")).on_hover_text(segments);
    let id = ui.scope_id().with(("item_number", kind, key));
    let width = ui.available_width().clamp(60.0, 180.0);
    let typed = super::symbol_inputs_ui::typed(ui, id, now, width, "");
    ui.end_row();
    typed
}

#[allow(clippy::too_many_lines)]
pub fn function_details(ui: &mut egui::Ui, prj: &Project, st: &mut PropertiesUi, out: &mut Out, commands: bool) {
    let Some(d) = functions::get(prj, &st.function).cloned() else {
        card(ui, |ui| {
            ui.weak(tr("Select a function definition. Project definitions (bold) can be changed and are kept in property libraries."));
        });
        return;
    };
    if d.builtin {
        card(ui, |ui| {
            card_header(ui, &d.title());
            ui.label(RichText::new(&d.key).monospace().small().weak());
            ui.add_space(4.0);
            egui::Grid::new("fn_builtin").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label(tr("Category"));
                ui.label(d.category.title());
                ui.end_row();
                ui.label(tr("Function template"));
                ui.label(tr(d.kind.title()));
                ui.end_row();
                ui.label(tr("Identifying letter"));
                ui.label(&d.letter);
                ui.end_row();
                ui.label(tr("Symbol"));
                ui.label(prj.symbol(&d.symbol).map(|s| tr(s.name)).unwrap_or(""));
                ui.end_row();
                if d.declares_pairs() {
                    ui.label(tr("Current passes through"));
                    through_label(ui, &d);
                    ui.end_row();
                }
                ui.label(tr("Potential continues through the poles"));
                ui.label(if d.passes_potential() { tr("Yes") } else { tr("No") }).on_hover_text(tr("The wires after its poles (1 to 2, 3 to 4, N to N') take the potential before them, with its colour and cross-section: the wire after a circuit breaker is still L1"));
                ui.end_row();
                if functions::may_release_residual(d.kind) {
                    ui.label(tr("Residual current release (RCBO)"));
                    ui.label(if functions::releases_residual(prj, &d, &d.symbol) { tr("Yes") } else { tr("No") });
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            card_header(ui, tr("Property groups"));
            ui.label(d.category.groups().iter().map(|g| g.title()).collect::<Vec<_>>().join(", "));
            ui.add_space(6.0);
            if icons::text_button(ui, Icon::Plus, tr("Derive project definition")).on_hover_text(tr("A project definition based on this one, with its own defaults and scheme")).clicked() {
                out.steps.push(Step::DeriveFunction(d.key.clone()));
            }
        });
        return;
    }
    let schemes = props::choices(prj);
    let pdefs: Vec<(String, Option<PropDef>)> = d.defaults.keys().map(|k| (k.clone(), properties::valid_key(prj, k).cloned())).collect();
    let classes = [ObjectClass::Device, ObjectClass::Function, ObjectClass::Terminal, ObjectClass::PlcPoint];
    let symbol_name = prj.symbol(&d.symbol).map(|s| tr(s.name)).unwrap_or("");
    // Drawn on a copy: what the user types is an edit that stays open.
    let mut def = d.clone();
    card(ui, |ui| {
        card_header(ui, &d.title());
        ui.label(RichText::new(&d.key).monospace().small().weak());
        ui.add_space(4.0);
        egui::Grid::new("fn_edit").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label(tr("Name"));
            ui.text_edit_singleline(&mut def.name);
            ui.end_row();
            out.steps.extend(number_row(ui, prj, "function_definition", &d.key, &d.number).map(|n| Step::Number(d.key.clone(), n)));
            ui.label(tr("Category"));
            egui::ComboBox::from_id_salt("fn_cat").selected_text(def.category.title()).show_ui(ui, |ui| {
                for c in FnCategory::ALL {
                    ui.selectable_value(&mut def.category, c, c.title());
                }
            });
            ui.end_row();
            ui.label(tr("Function template"));
            egui::ComboBox::from_id_salt("fn_kind").selected_text(tr(def.kind.title())).height(320.0).show_ui(ui, |ui| {
                for k in FnKind::ALL {
                    ui.selectable_value(&mut def.kind, k, tr(k.title()));
                }
            });
            ui.end_row();
            ui.label(tr("Identifying letter"));
            ui.add(egui::TextEdit::singleline(&mut def.letter).desired_width(50.0));
            ui.end_row();
            ui.label(tr("Symbol"));
            egui::ComboBox::from_id_salt("fn_sym").selected_text(symbol_name).height(320.0).show_ui(ui, |ui| {
                for s in symbols::library() {
                    ui.selectable_value(&mut def.symbol, s.key.to_string(), tr(s.name));
                }
            });
            ui.end_row();
            ui.label(tr("Connection points"));
            ui.text_edit_singleline(&mut def.pins).on_hover_text(tr("Designations separated by blanks; empty: those of the symbol"));
            ui.end_row();
            // Pairs of a definition that does not read them (`FunctionDef::declares_pairs`) stay
            // stored, unused, until its kind does again.
            if def.declares_pairs() {
                ui.label(tr("Current passes through"));
                let points = functions::through_points(prj, &def);
                ui.horizontal(|ui| through_field(ui, &mut def, &points));
                ui.end_row();
            }
            ui.label(tr("Potential continues through the poles"));
            let mut passes = def.passes_potential();
            if ui.checkbox(&mut passes, "").on_hover_text(tr("The wires after its poles (1 to 2, 3 to 4, N to N') take the potential before them, with its colour and cross-section: the wire after a circuit breaker is still L1")).changed() {
                def.pass_potential = Some(passes);
            }
            ui.end_row();
            if functions::may_release_residual(def.kind) {
                ui.label(tr("Residual current release (RCBO)"));
                let mut releases = functions::releases_residual(prj, &def, &def.symbol);
                if ui.checkbox(&mut releases, "").on_hover_text(tr("The circuit breaker is the residual current device of its own circuit")).changed() {
                    def.residual_release = Some(releases);
                }
                ui.end_row();
            }
            ui.label(tr("Placement scheme"));
            let shown = props::id_of(prj, &def.scheme).and_then(|id| schemes.iter().find(|s| s.0 == id)).map(|s| s.1.clone()).unwrap_or_else(|| tr("(none)").into());
            egui::ComboBox::from_id_salt("fn_scheme").selected_text(shown).show_ui(ui, |ui| {
                ui.selectable_value(&mut def.scheme, String::new(), tr("(none)"));
                for (name, title) in &schemes {
                    ui.selectable_value(&mut def.scheme, name.clone(), title);
                }
            });
            ui.end_row();
            ui.label(tr("Description"));
            ui.text_edit_singleline(&mut def.description);
            ui.end_row();
        });
    });
    ui.add_space(6.0);
    card(ui, |ui| {
        card_header(ui, tr("Default values"));
        fn_defaults_table(ui, &d.key, &pdefs, &mut def, out);
        if let Some(k) = key_picker_at(ui, prj, &classes, true, Some(OverrideLevel::Function), tr("➕ Default value")) {
            out.steps.push(Step::AddDefault(d.key.clone(), k));
        }
    });
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if ui.button(tr("Duplicate")).offered(tr("Duplicate")).clicked() {
            out.steps.push(Step::DeriveFunction(d.key.clone()));
        }
        if ui.add_enabled_ui(commands, |ui| icons::text_button(ui, Icon::Delete, tr("Delete"))).inner.on_hover_text(tr("Symbols using it go back to their built-in definition")).refused(tr("The plugin of properties is switched off")).clicked() {
            out.steps.push(Step::DeleteFunction(d.key.clone()));
        }
    });
    if differ(&def, &d) {
        out.edit = Some(Edit::Function(def));
    }
}

// ---------------------------------------------------------------------- schemes

pub fn schemes_tab(ui: &mut egui::Ui, prj: &Project, st: &mut PropertiesUi, out: &mut Out, commands: bool) {
    let users = prj.scheme_usage();
    egui::Panel::left("scheme_list_panel").resizable(true).default_size(240.0).size_range(160.0..=420.0).show(ui, |ui| {
        card(ui, |ui| {
            row_from_right(ui, |ui| {
                if icons::button(ui, Icon::Plus, tr("New, empty placement scheme")).clicked() {
                    out.steps.push(Step::NewScheme(st.new_scheme.trim().into()));
                }
                let w = ui.available_width().max(80.0);
                ui.add(egui::TextEdit::singleline(&mut st.new_scheme).hint_text(tr("New scheme")).desired_width(w));
            });
            ui.add_space(4.0);
            egui::ScrollArea::vertical().id_salt("scheme_list").auto_shrink([false, false]).show(ui, |ui| {
                for s in props::all_schemes(prj) {
                    let n = users.get(&s.name).copied().unwrap_or(0);
                    let mut text = RichText::new(if n > 0 { format!("{} ({n})", s.title()) } else { s.title() });
                    if !s.builtin {
                        text = text.strong();
                    }
                    if ui.selectable_label(st.scheme == s.name, text).opens("scheme", &s.name, st.scheme == s.name).clicked() {
                        st.scheme = s.name.clone();
                    }
                }
            });
        });
    });
    let menu = row_menu::actions(ui, "scheme");
    egui::CentralPanel::default().show(ui, |ui| {
        egui::ScrollArea::vertical().id_salt("scheme_details_scroll").auto_shrink([false, false]).show(ui, |ui| {
            let Some(scheme) = props::scheme(prj, &st.scheme).cloned() else {
                card(ui, |ui| {
                    ui.weak(tr("Select a placement scheme. A scheme places properties beside symbols; symbols using it are updated when it changes."));
                });
                return;
            };
            let classes = ObjectClass::ALL;
            // One of a standard is changed there: shown, and copied to be changed.
            let standard = prj.shadowed(props::KIND, &scheme.name);
            if scheme.builtin || standard.is_some() {
                card(ui, |ui| {
                    card_header(ui, &scheme.title());
                    if let Some(standard) = standard {
                        ui.label(tr_fmt!("Standard: {}", standard));
                    }
                    for e in &scheme.entries {
                        ui.label(properties::def(prj, &e.key).map(|d| d.title_of(&e.key)).unwrap_or_else(|| e.key.clone()));
                    }
                    ui.add_space(6.0);
                    if ui.button(tr("Duplicate")).offered(tr("Duplicate")).clicked() {
                        out.steps.push(Step::DuplicateScheme(scheme.name.clone()));
                    }
                });
                return;
            }
            let titles: Vec<String> = scheme.entries.iter().map(|e| properties::def(prj, &e.key).map(|d| d.title_of(&e.key)).unwrap_or_else(|| e.key.clone())).collect();
            let layer_names: Vec<String> = prj.layers.iter().map(|l| l.name.clone()).collect();
            // Drawn on a copy: what the user types or drags is an edit that stays open.
            let mut s = scheme.clone();
            card(ui, |ui| {
                card_header(ui, &scheme.title());
                ui.horizontal(|ui| {
                    ui.label(tr("Description"));
                    ui.text_edit_singleline(&mut s.description);
                });
                let added = key_picker(ui, prj, &classes, false, tr("➕ Property"));
                ui.add_space(4.0);
                scheme_entries_table(ui, &scheme.name, &titles, &mut s, out);
                if let Some(k) = added {
                    out.steps.push(Step::AddEntry(scheme.name.clone(), k));
                }
            });
            ui.add_space(6.0);
            card(ui, |ui| {
                super::arrangement_ui::arranged(ui, "scheme_pin_labels", tr("Connection point designations"), &mut s.pin_labels, true, &layer_names);
                super::arrangement_ui::arranged(ui, "scheme_contact_image", tr("Contact image"), &mut s.contact_image, false, &layer_names);
                ui.weak(tr("Positions are relative to the lower right corner of the symbol."));
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled_ui(commands, |ui| ui.button(tr("Place again at all symbols using it"))).inner.offered(tr("Place again at all symbols using it")).refused(tr("The plugin of properties is switched off")).clicked() {
                    out.steps.push(Step::Reapply(scheme.name.clone()));
                }
                if icons::text_button(ui, Icon::Delete, tr("Delete")).on_hover_text(tr("Symbols using it keep their placed properties")).clicked() {
                    out.steps.push(Step::DeleteScheme(scheme.name.clone()));
                }
            });
            if differ(&s, &scheme) {
                out.edit = Some(Edit::Scheme(s));
            }
        });
    });
    menu.end_actions(ui.ctx());
}

pub fn anchor_combo(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, a: &mut Anchor) {
    let title = |a: Anchor| match a {
        Anchor::Left => tr("Left"),
        Anchor::Center => tr("Centre"),
        Anchor::Right => tr("Right"),
    };
    egui::ComboBox::from_id_salt(id).selected_text(title(*a)).width(70.0).show_ui(ui, |ui| {
        for x in [Anchor::Left, Anchor::Center, Anchor::Right] {
            ui.selectable_value(a, x, title(x));
        }
    });
}

// ----------------------------------------------------------------------- values

pub fn values_tab(ui: &mut egui::Ui, (values, plugins): (Reader<'_>, &Plugins), st: &mut PropertiesUi, out: &mut Out) {
    let prj = values.prj;
    let stats = properties::statistics(prj);
    if !stats.is_empty() {
        ui.weak(stats.iter().map(|(c, n)| format!("{}: {n}", c.title())).collect::<Vec<_>>().join("   "));
        ui.add_space(4.0);
    }
    let mut obj = None;
    toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (t, name) in [(Target::Project, tr("Project")), (Target::Page, tr("Page")), (Target::Device, tr("Device")), (Target::Cable, tr("Cable"))] {
                if ui.selectable_value(&mut st.target, t, name).changed() {
                    st.target_key.clear();
                }
            }
            let items: Vec<(String, String)> = match st.target {
                Target::Project => Vec::new(),
                Target::Page => prj.pages.iter().map(|p| (p.id.to_string(), format!("{} {}", p.name, p.description))).collect(),
                Target::Device => prj.all_tags().into_iter().map(|t| (t.clone(), t)).collect(),
                Target::Cable => prj.cables.iter().map(|c| (c.tag.clone(), c.tag.clone())).collect(),
            };
            if st.target != Target::Project {
                if st.target_key.is_empty() {
                    if let Some(first) = items.first() {
                        st.target_key = first.0.clone();
                    }
                }
                let shown = items.iter().find(|i| i.0 == st.target_key).map(|i| i.1.clone()).unwrap_or_default();
                egui::ComboBox::from_id_salt("values_obj").selected_text(shown).height(360.0).show_ui(ui, |ui| {
                    for (k, t) in &items {
                        ui.selectable_value(&mut st.target_key, k.clone(), t);
                    }
                });
            }
            obj = match st.target {
                Target::Project => Some(Object::Project),
                Target::Page => st.target_key.parse().ok().map(Object::Page),
                Target::Device if !st.target_key.is_empty() => Some(Object::Device(st.target_key.clone())),
                Target::Cable if !st.target_key.is_empty() => Some(Object::Cable(st.target_key.clone())),
                _ => None,
            };
        });
    });
    ui.add_space(6.0);
    card(ui, |ui| match obj {
        Some(obj) if obj.exists(prj) => {
            egui::ScrollArea::vertical().id_salt("values_grid").auto_shrink([false, false]).show(ui, |ui| {
                out.steps.extend(property_grid_edits(ui, (values, plugins), &obj, &mut st.values_grid, "values").into_iter().map(|e| e.step(&obj)));
            });
        }
        _ => {
            ui.weak(tr("Nothing to show"));
        }
    });
}

// ------------------------------------------------------------- property grid

/// What a row of the property grid asks for.
pub enum GridEdit {
    /// The value of the key, as text (empty: none of its own).
    Set(String, String),
    /// The value the format of the key computes becomes the value of its own.
    Freeze(String),
    /// The value of the key for the whole project, as text (empty: none).
    Project(String, String),
}

impl GridEdit {
    /// The step that makes the edit on `obj`.
    pub fn step(self, obj: &Object) -> Step {
        match self {
            GridEdit::Set(k, v) => Step::Set(obj.clone(), k, v),
            GridEdit::Freeze(k) => Step::Freeze(obj.clone(), k),
            GridEdit::Project(k, v) => Step::Project(k, v),
        }
    }
}

/// All properties of an object, grouped, with editors for the changeable ones; reads the project (block properties
/// through `values`) and gives what the user asked for. The editors of `plugins` are offered at the fields.
pub fn property_grid_edits(ui: &mut egui::Ui, (values, plugins): (Reader<'_>, &Plugins), obj: &Object, st: &mut GridState, id_source: &str) -> Vec<GridEdit> {
    let prj = values.prj;
    let mut edits = Vec::new();
    ui.horizontal_wrapped(|ui| {
        ui.add(egui::TextEdit::singleline(&mut st.filter).hint_text(tr("Filter")).desired_width(110.0));
        ui.checkbox(&mut st.filled, tr("With values only"));
        if properties::function_def(prj, obj).is_some() {
            ui.checkbox(&mut st.all, tr("All groups")).on_hover_text(tr("Also the groups that do not fit the function definition"));
        }
    });
    if let Some(e) = &st.error {
        ui.colored_label(crate::style::error(), e);
    }
    let f = st.filter.to_lowercase();
    let keys: Vec<(String, PropDef)> = properties::keys_of(prj, obj, !st.all, st.filled)
        .into_iter()
        .filter(|(k, d)| f.is_empty() || d.title_of(k).to_lowercase().contains(&f) || k.contains(&f))
        .map(|(k, d)| (k, d.clone()))
        .collect();
    for g in Group::ALL {
        let (lists, rows): (Vec<_>, Vec<_>) = keys.iter().filter(|(_, d)| d.group == g).partition::<Vec<&(String, PropDef)>, _>(|(_, d)| d.is_list());
        if rows.is_empty() && lists.is_empty() {
            continue;
        }
        let open = !f.is_empty() || st.filled || matches!(g, Group::General);
        egui::CollapsingHeader::new(format!("{} ({})", g.title(), rows.len() + lists.chunk_by(|a, b| a.1.key == b.1.key).count())).id_salt((id_source, g)).open(if !f.is_empty() || st.filled { Some(true) } else { None }).default_open(open).show(ui, |ui| {
            egui::Grid::new((id_source, "grid", g)).num_columns(2).striped(true).show(ui, |ui| {
                for (k, d) in rows {
                    property_row(ui, (values, plugins), obj, st, k, d, &mut edits);
                    ui.end_row();
                }
            });
            for entries in lists.chunk_by(|a, b| a.1.key == b.1.key) {
                list_rows(ui, values, obj, &entries[0].1, entries.iter().map(|(k, _)| k.as_str()), id_source);
            }
        });
    }
    let other = properties::undefined_values(prj, obj);
    if !other.is_empty() {
        egui::CollapsingHeader::new(tr_fmt!("Other values ({})", other.len())).id_salt((id_source, "other")).show(ui, |ui| {
            ui.weak(tr("Values without a property definition (free project properties, removed definitions)"));
            for (k, v) in other {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&k).monospace());
                    ui.label(v);
                });
            }
        });
    }
    edits
}

/// A list in one line that opens to its entries, a row for each with a column for every part.
fn list_rows<'k>(ui: &mut egui::Ui, values: Reader<'_>, obj: &Object, d: &PropDef, keys: impl Iterator<Item = &'k str>, id_source: &str) {
    let Some(list) = block_format::lists::list_of(d) else { return };
    let keys: Vec<&str> = keys.collect();
    let rows = keys.chunks(list.parts.len());
    let _kept = block_format::lists::keep(values.prj);
    egui::CollapsingHeader::new(format!("{} ({})", d.title(), rows.len())).id_salt((id_source, "list", &d.key)).show(ui, |ui| {
        egui::Grid::new((id_source, "entries", &d.key)).num_columns(list.parts.len() + 1).striped(true).show(ui, |ui| {
            ui.label("");
            for (part, _) in &list.parts {
                ui.weak(part);
            }
            ui.end_row();
            for row in rows {
                let entry = row[0].strip_prefix(d.key.as_str()).and_then(|r| r.rsplit_once('.')).map_or("", |(at, _)| at);
                ui.label(entry);
                for k in row {
                    let v = values.display(obj, k);
                    let shown = ui.add(egui::Label::new(if v.is_empty() { "–" } else { v.as_str() })).on_hover_text(*k);
                    if v == block_format::ERROR_TEXT {
                        if let Some(message) = block_format::error(values.prj, obj, k) {
                            shown.on_hover_text(message);
                        }
                    }
                }
                ui.end_row();
            }
        });
    });
}

/// Width of the value column of the property grid (egui shrinks grid columns otherwise).
pub const VALUE_WIDTH: f32 = 200.0;

/// The button that opens the value of a property of the type Link.
fn link_button(ui: &mut egui::Ui, d: &PropDef, link: &str) {
    if d.ty == DataType::Link && openecraft_ui::links::opens(ui.ctx(), link) && icons::button(ui, Icon::FolderOpen, tr("Open link")).clicked() {
        openecraft_ui::links::open(ui.ctx(), link);
    }
}

pub fn property_row(ui: &mut egui::Ui, (values, plugins): (Reader<'_>, &Plugins), obj: &Object, st: &mut GridState, k: &str, d: &PropDef, edits: &mut Vec<GridEdit>) {
    let prj = values.prj;
    let name = d.title_of(k);
    let hover = format!("{k}\n{}{}", d.ty.title(), if d.unit.is_empty() { String::new() } else { format!(", {}", d.unit) });
    let title = ui.add(egui::Label::new(&name).sense(egui::Sense::click())).on_hover_text(&hover);
    let origin = properties::origin(prj, obj, k);
    // A block property whose format gives the value: shown, with why it failed if it did. So is
    // a property its definition allows no value of its own for; one kept from before is marked.
    let no_own = !d.field && !d.setting && !d.allows(OverrideLevel::Object);
    if d.read_only || d.class == ObjectClass::Part || !d.editable() || no_own {
        let v = values.display(obj, k);
        let failure = if d.format.is_empty() { None } else { openecraft_core::block_format::error(prj, obj, k) };
        let kept = properties::unapplied(prj, obj, k);
        ui.horizontal(|ui| {
            ui.set_min_width(VALUE_WIDTH);
            if v.is_empty() {
                ui.weak("–");
            } else {
                let shown = ui.add(egui::Label::new(v).truncate());
                if let Some(message) = failure {
                    shown.on_hover_text(message);
                }
            }
            if let Some(kept) = &kept {
                ui.label(RichText::new("!").color(ui.visuals().warn_fg_color)).on_hover_text(tr_fmt!("A value of its own ({}) is kept but does not apply: the definition allows no value per object", d.format(kept)));
                if !d.read_only && d.protection.is_none() && icons::button(ui, Icon::Delete, tr("Remove the value")).clicked() {
                    edits.push(GridEdit::Set(k.to_string(), String::new()));
                }
            }
        });
        return;
    }
    if !d.setting && properties::project_value_allowed(d, k) {
        project_menu(values, obj, &title, k, d, edits);
    }
    let own = if d.field {
        values.get(obj, k)
    } else if d.setting {
        openecraft_core::settings::project_value(prj, k).unwrap_or_default()
    } else {
        properties::stored(prj, obj, k).unwrap_or_default().to_string()
    };
    let inherited = if own.is_empty() && !d.field { values.display(obj, k) } else { String::new() };
    // A block property that may be overridden shows the failure of its format as the hint.
    let failure = if d.format.is_empty() || !own.is_empty() { None } else { openecraft_core::block_format::error(prj, obj, k) };
    let mut commit = None;
    let mut freeze = false;
    ui.horizontal(|ui| {
        ui.set_min_width(VALUE_WIDTH);
        // The letter-code class is text (plugins add classes) chosen from the project's classes.
        let classes = k == letter_codes::DEVICE_CLASS;
        match d.ty {
            _ if classes || matches!(d.ty, DataType::Bool | DataType::Choice) => {
                let mut v = own.clone();
                let options: Vec<(String, String)> = if d.ty == DataType::Bool {
                    vec![("true".into(), tr("Yes").into()), ("false".into(), tr("No").into())]
                } else if classes {
                    letter_codes::classes(prj)
                } else {
                    d.choices.iter().map(|c| (c.clone(), d.choice_title(c))).collect()
                };
                // The class of a device without its own: the one of its symbol or part.
                let inherited = match obj {
                    Object::Device(tag) if classes => letter_codes::class_of_device(prj, tag).map(|c| letter_codes::class_title_in(prj, &c.class)).unwrap_or_default(),
                    _ if d.ty == DataType::Choice => d.choice_title(&inherited),
                    _ => inherited.clone(),
                };
                let shown = if v.is_empty() { inherited } else { options.iter().find(|o| o.0 == v).map_or_else(|| d.format(&v), |o| o.1.clone()) };
                let shown = if v.is_empty() && !shown.is_empty() { RichText::new(shown).weak() } else { RichText::new(shown) };
                let combo = egui::ComboBox::from_id_salt(("pval", k)).selected_text(shown).width(150.0).show_ui(ui, |ui| {
                    ui.selectable_value(&mut v, String::new(), "–");
                    for (value, title) in &options {
                        ui.selectable_value(&mut v, value.clone(), title);
                    }
                });
                if let Some(hint) = origin_hint(origin) {
                    combo.response.on_hover_text(hint);
                }
                if v != own {
                    commit = Some(v);
                }
            }
            _ => {
                let group = if d.ty == DataType::Quantity { d.unit_group() } else { None };
                let unit = st.units.get(k).cloned().unwrap_or_default();
                // A quantity is stored in SI: the field holds its number in the unit of the chooser.
                let shown_own = if group.is_some() { d.edit_text(&own, &unit) } else { own.clone() };
                let mut text = match &st.editing {
                    Some((ek, t)) if ek == k => t.clone(),
                    _ => shown_own.clone(),
                };
                let hint = if inherited.is_empty() && group.is_none() { RichText::new(&d.unit) } else { RichText::new(&inherited) };
                let edit = if d.ty == DataType::MultiLine {
                    egui::TextEdit::multiline(&mut text).desired_rows(2)
                } else {
                    egui::TextEdit::singleline(&mut text)
                };
                let r = ui.add(edit.hint_text(hint).desired_width(150.0));
                let r = match origin_hint(origin) {
                    Some(hint) => r.on_hover_text(hint),
                    None => r,
                };
                let r = match &failure {
                    Some(message) => r.on_hover_text(message.as_str()),
                    None => r,
                };
                if r.changed() {
                    st.editing = Some((k.to_string(), text.clone()));
                }
                if r.lost_focus() {
                    if let Some((_, t)) = st.editing.take_if(|(ek, _)| ek == k) {
                        if t != shown_own {
                            commit = Some(d.entry_text(&t, &unit));
                        }
                    }
                }
                if let Some(g) = group {
                    let shown = d.view_unit(&unit).map_or("", |u| u.symbol);
                    egui::ComboBox::from_id_salt(("pvunit", k)).selected_text(shown).width(54.0).show_ui(ui, |ui| {
                        for u in g.units() {
                            if ui.selectable_label(u.symbol == shown, u.symbol).clicked() {
                                st.units.insert(k.to_string(), u.symbol.to_string());
                            }
                        }
                    });
                }
            }
        }
        let field = property_editors_ui::Field { plugins, prj, objects: std::slice::from_ref(obj), key: k, def: d, value: &own };
        commit = commit.take().or(property_editors_ui::buttons(ui, &mut st.editor, &field));
        link_button(ui, d, if own.is_empty() { &inherited } else { &own });
        if !d.unit.is_empty() && !matches!(d.ty, DataType::Bool | DataType::Choice) && d.unit_group().is_none() {
            ui.weak(&d.unit);
        }
        if origin == Origin::Stored && !d.field && removes_own(ui, prj, obj, k, d) {
            commit = Some(String::new());
        }
        if !d.format.is_empty() && origin == Origin::Model && failure.is_none() && d.editable() && icons::button(ui, Icon::Freeze, tr("Freeze the value of the format as a value of its own")).clicked() {
            freeze = true;
        }
    });
    if freeze {
        edits.push(GridEdit::Freeze(k.to_string()));
    }
    if let Some(v) = commit {
        edits.push(GridEdit::Set(k.to_string(), v));
    }
}

/// The button that removes the value of its own, with the inherited one it hides; whether it was clicked.
fn removes_own(ui: &mut egui::Ui, prj: &Project, obj: &Object, k: &str, d: &PropDef) -> bool {
    if !properties::overridden(prj, obj, k) {
        return icons::button(ui, Icon::Delete, tr("Remove the value")).clicked();
    }
    let (value, level) = properties::inherited_origin(prj, obj, k).unwrap_or((String::new(), Origin::None));
    let mut text = tr_fmt!("Overridden: inherited value is {}", d.format(&value));
    if let Some(level) = origin_hint(level) {
        text = format!("{text}\n{level}");
    }
    ui.label(RichText::new("*").color(ui.visuals().warn_fg_color)).on_hover_text(text);
    icons::button(ui, Icon::Undo, tr("Reset to inherited")).clicked()
}

/// The menu of a row's name: the value shown set for the whole project, or the project value cleared (roadmap 2.14).
fn project_menu(values: Reader<'_>, obj: &Object, title: &egui::Response, k: &str, d: &PropDef, edits: &mut Vec<GridEdit>) {
    let prj = values.prj;
    let value = values.get(obj, k);
    let project = properties::project_default(prj, k);
    title.context_menu(|ui| {
        if ui.add_enabled(!value.is_empty() && properties::from_map(d, project) != value, egui::Button::new(tr("Set this value for the whole project"))).clicked() {
            edits.push(GridEdit::Project(k.to_string(), value.clone()));
        }
        if ui.add_enabled(!project.is_empty(), egui::Button::new(tr("Clear the value for the project"))).clicked() {
            edits.push(GridEdit::Project(k.to_string(), String::new()));
        }
    });
}

/// Where an inherited value comes from, as the hover text of its field.
fn origin_hint(origin: Origin) -> Option<String> {
    use openecraft_core::settings::SettingLevel;
    let level = |l: SettingLevel| tr_fmt!("From: {}", tr(l.title()));
    Some(match origin {
        Origin::FunctionDefinition => tr("From the function definition").into(),
        Origin::Part => tr("From the part data").into(),
        Origin::Region => tr("From a region that contains it").into(),
        Origin::Project => tr("Set for the project").into(),
        Origin::User => level(SettingLevel::User),
        Origin::Workstation => level(SettingLevel::Workstation),
        Origin::Company => level(SettingLevel::Company),
        Origin::Default => tr("Default of the definition").into(),
        _ => return None,
    })
}

/// Menu that offers the property keys of some object classes; returns the chosen key.
/// `editable`: only properties that can have values (function definition defaults).
pub fn key_picker(ui: &mut egui::Ui, prj: &Project, classes: &[ObjectClass], editable: bool, label: &str) -> Option<String> {
    key_menu(ui, prj, classes, (editable, false), None, label)
}

/// [`key_picker`] for the attribute blocks of a symbol, with the lists of its device: a block shows them, a formula at a
/// function cannot read them.
pub fn block_key_picker(ui: &mut egui::Ui, prj: &Project, classes: &[ObjectClass], label: &str) -> Option<String> {
    key_menu(ui, prj, classes, (false, true), None, label)
}

/// [`key_picker`] that offers only the properties whose value may be set at `level`.
pub fn key_picker_at(ui: &mut egui::Ui, prj: &Project, classes: &[ObjectClass], editable: bool, level: Option<OverrideLevel>, label: &str) -> Option<String> {
    key_menu(ui, prj, classes, (editable, false), level, label)
}

/// The menu of the pickers: only `editable` properties, with the `device_lists` at the functions.
fn key_menu(ui: &mut egui::Ui, prj: &Project, classes: &[ObjectClass], (editable, device_lists): (bool, bool), level: Option<OverrideLevel>, label: &str) -> Option<String> {
    let mut picked = None;
    // Stays open while the filter and index fields are used.
    let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    egui::containers::menu::MenuButton::new(label).config(config).ui(ui, |ui| {
        let id = ui.scope_id().with("key_filter");
        let mut f: String = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
        ui.add(egui::TextEdit::singleline(&mut f).hint_text(tr("Filter")).desired_width(200.0));
        let fl = f.to_lowercase();
        egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
            for c in classes {
                let defs: Vec<&PropDef> = properties::all_defs(prj).filter(|d| offered(d, *c, device_lists) && (!editable || (!d.read_only && !d.field && !d.is_list())) && !openecraft_core::settings::machine_only(&d.key) && level.is_none_or(|l| d.allows(l)) && (fl.is_empty() || d.title().to_lowercase().contains(&fl) || d.key.contains(&fl))).collect();
                if defs.is_empty() {
                    continue;
                }
                ui.label(RichText::new(c.title()).strong());
                for d in defs {
                    if d.is_list() {
                        if let Some(key) = entry_picker(ui, d, id) {
                            picked = Some(key);
                        }
                        continue;
                    }
                    if d.indices == 0 {
                        if ui.button(d.title()).on_hover_text(&d.key).clicked() {
                            picked = Some(d.key.clone());
                        }
                        continue;
                    }
                    ui.horizontal(|ui| {
                        let iid = id.with(&d.key);
                        let mut i: u16 = ui.data_mut(|x| x.get_temp(iid)).unwrap_or(1);
                        ui.add(egui::DragValue::new(&mut i).range(1..=d.indices).clamp_existing_to_range(true));
                        if ui.button(d.title()).on_hover_text(&d.key).clicked() {
                            picked = Some(format!("{}[{i}]", d.key));
                        }
                        ui.data_mut(|x| x.insert_temp(iid, i));
                    });
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(id, f));
        if picked.is_some() {
            ui.close();
        }
    });
    picked
}

/// Whether a picker offers `d` under the class `c`: its own, and with `device_lists` those of the device at its functions;
/// a deprecated one nowhere.
fn offered(d: &PropDef, c: ObjectClass, device_lists: bool) -> bool {
    !d.deprecated && (d.class == c || (device_lists && c == ObjectClass::Function && d.class == ObjectClass::Device && d.is_list()))
}

/// The lists a symbol can show with a button that places all entries of one; gives its key and the distance of the entries in mm.
pub fn whole_list_row(ui: &mut egui::Ui, lists: &[&PropDef]) -> Option<(String, f32)> {
    if lists.is_empty() {
        return None;
    }
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        let id = egui::Id::unique("place_list_distance");
        let mut distance: f32 = ui.data(|x| x.get_temp(id)).unwrap_or(5.0);
        for d in lists {
            if ui.button(tr_fmt!("Place all: {}", d.title())).on_hover_text(tr("Places the texts of every entry of the list, one row per entry; texts placed already stay where they are")).clicked() {
                chosen = Some((d.key.clone(), distance));
            }
        }
        ui.label(tr("Distance"));
        ui.add(egui::DragValue::new(&mut distance).range(0.5..=100.0).clamp_existing_to_range(false).speed(0.5).suffix(" mm"));
        ui.data_mut(|x| x.insert_temp(id, distance));
    });
    chosen
}

/// The number of an entry of a list and a button for each of its parts; gives the key of the part picked.
fn entry_picker(ui: &mut egui::Ui, d: &PropDef, id: egui::Id) -> Option<String> {
    use openecraft_core::format_lang::{entry_text, At};
    let list = block_format::lists::list_of(d)?;
    let mut picked = None;
    ui.horizontal(|ui| {
        let iid = id.with(&d.key);
        let mut at: Vec<usize> = ui.data_mut(|x| x.get_temp(iid)).unwrap_or_default();
        at.resize(list.levels.len(), 1);
        for (n, level) in at.iter_mut().zip(&list.levels) {
            ui.add(egui::DragValue::new(n).range(1..=block_format::lists::MAX_ENTRIES).clamp_existing_to_range(false)).on_hover_text(&level.name);
        }
        ui.label(d.title()).on_hover_text(&d.key);
        for (part, _) in &list.parts {
            if ui.button(part).clicked() {
                let places: Vec<At> = at.iter().map(|n| At::Number(*n)).collect();
                picked = Some(format!("{}{}", d.key, entry_text(&places, part)));
            }
        }
        ui.data_mut(|x| x.insert_temp(iid, at));
    });
    picked
}

/// Function definition of a symbol, with the definitions it can take; gives the key of the one picked.
pub fn function_def_combo(ui: &mut egui::Ui, prj: &Project, symbol_id: u64) -> Option<String> {
    let (_, s) = properties::find_symbol(prj, symbol_id)?;
    let current = functions::of_symbol(prj, s).map(|d| (d.key.clone(), d.title())).unwrap_or_default();
    let options: Vec<(String, String, bool)> = functions::fitting(prj, s).into_iter().map(|d| (d.key.clone(), d.title(), d.builtin)).collect();
    let mut chosen = None;
    egui::ComboBox::from_id_salt("fn_def").selected_text(current.1).width(170.0).show_ui(ui, |ui| {
        for (key, title, builtin) in &options {
            let text = if *builtin { RichText::new(title) } else { RichText::new(title).strong() };
            if ui.selectable_label(*key == current.0, text).clicked() {
                chosen = Some(key.clone());
            }
        }
    });
    chosen
}

// ------------------------------------------------------------------------ steps

/// Said when what a step is to change is not as it was shown.
fn stale() -> String {
    tr("The list changed since it was shown. Try again.").into()
}

/// The function definition or placement scheme `edit` instead of the project's, as an edit that stays open while the
/// user types or drags: one undo step at the commit after the gesture.
pub fn open_edit(session: &mut Session, edit: Edit) -> Result<(), String> {
    let before = session.prj.property_db.clone();
    let mut after = before.clone();
    match edit {
        Edit::Function(mut def) => {
            let at = after.functions.iter().position(|d| d.key == def.key).ok_or_else(stale)?;
            // The rules of `define_function`, but pairs that no longer fit stay while the symbol or
            // the points are typed: the field marks them.
            functions::follow_through(&after.functions[at], &mut def);
            if let Ok(t) = functions::refit_through(&def, &functions::through_points(&session.prj, &def)) {
                def.through = t;
            }
            after.functions[at] = def;
        }
        Edit::Scheme(scheme) => {
            let at = after.schemes.iter().position(|s| s.name == scheme.name).ok_or_else(stale)?;
            after.schemes[at] = scheme;
        }
    }
    if before.same(&after) {
        return Ok(());
    }
    // Made from the project's own field: the op fits.
    let op = TypedOp::set_field(FieldValue::property_db(before), FieldValue::property_db(after));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}

/// Runs the click `step` as one undo step; one refused changes nothing and gives the reason. On success the pane
/// state `st` follows (a draft saved is closed, a definition made is selected); a text for the user may come with it.
pub fn properties_step(session: &mut Session, plugins: &Plugins, st: &mut PropertiesUi, step: Step) -> Result<Option<String>, String> {
    match step {
        Step::Define(draft) => {
            edit_copy(session, "save_user_property", |prj| draft_definition(*draft).and_then(|d| properties::define(prj, d)))?;
            st.set_draft(None);
        }
        Step::FromGallery(entry) => {
            let answer = super::plugins_ui::run_named(session, plugins, "add_gallery_property", serde_json::json!({ "entry": entry }))?;
            return Ok(Some(tr_fmt!("Property {} added", answer["key"].as_str().unwrap_or_default())));
        }
        Step::Undefine(key, id) => {
            if !session.prj.property_db.properties.iter().any(|d| d.key == key && d.id == id) {
                return Err(stale());
            }
            super::plugins_ui::run_named(session, plugins, "remove_property_definition", serde_json::json!({ "key": key }))?;
            return Ok(Some(tr_fmt!("{} removed", key)));
        }
        Step::RemoveUnused => {
            let answer = super::plugins_ui::run_named(session, plugins, "remove_unused_properties", serde_json::json!({ "dry_run": false }))?;
            let keys: Vec<&str> = answer["removed"].as_array().into_iter().flatten().filter_map(|k| k.as_str()).collect();
            return Ok(Some(if keys.is_empty() { tr("Every user property is in use").to_string() } else { tr_fmt!("{} removed", keys.join(", ")) }));
        }
        Step::DeriveFunction(key) => {
            let mut made = String::new();
            edit_copy(session, "derive_function_definition", |prj| {
                let from = functions::get(prj, &key).cloned().ok_or_else(stale)?;
                let new = functions::derive(prj, &from);
                made = new.key.clone();
                functions::define(prj, new)
            })?;
            st.function = made;
        }
        Step::DeleteFunction(key) => {
            super::plugins_ui::run_named(session, plugins, "remove_function_definition", serde_json::json!({ "key": key }))?;
            if st.function == key {
                st.function.clear();
            }
        }
        Step::Number(key, number) => {
            super::plugins_ui::run_named(session, plugins, "set_item_number", serde_json::json!({ "kind": "function_definition", "key": key, "number": number }))?;
        }
        Step::AddDefault(function, key) => edit_copy(session, "add_function_default", |prj| {
            prj.property_db.functions.iter_mut().find(|d| d.key == function).ok_or_else(stale)?.defaults.entry(key).or_default();
            Ok(())
        })?,
        Step::RemoveDefault(function, key) => edit_copy(session, "remove_function_default", |prj| {
            prj.property_db.functions.iter_mut().find(|d| d.key == function).and_then(|d| d.defaults.remove(&key)).map(|_| ()).ok_or_else(stale)
        })?,
        Step::NewScheme(name) => {
            edit_copy(session, "new_property_scheme", |prj| {
                if props::scheme(prj, &name).is_some() {
                    return Err(tr_fmt!("{} exists already", name));
                }
                props::define_scheme(prj, Scheme { name: name.clone(), ..Default::default() })
            })?;
            st.scheme = name;
            st.new_scheme.clear();
        }
        Step::DuplicateScheme(name) => {
            let mut made = String::new();
            edit_copy(session, "duplicate_property_scheme", |prj| {
                let scheme = props::scheme(prj, &name).cloned().ok_or_else(stale)?;
                // A free name, as `functions::derive` finds one.
                made = tr_fmt!("{} (copy)", scheme.title());
                let mut n = 1;
                while props::scheme(prj, &made).is_some() {
                    n += 1;
                    made = tr_fmt!("{} (copy {})", scheme.title(), n);
                }
                props::define_scheme(prj, Scheme { name: made.clone(), builtin: false, ..scheme })
            })?;
            st.scheme = made;
        }
        Step::DeleteScheme(name) => {
            edit_copy(session, "delete_property_scheme", |prj| {
                prj.refuse_shadowed(props::KIND, &name)?;
                if !prj.property_db.schemes.iter().any(|s| s.name == name) {
                    return Err(stale());
                }
                props::remove_scheme(prj, &name);
                Ok(())
            })?;
            if st.scheme == name {
                st.scheme.clear();
            }
        }
        Step::AddEntry(name, key) => edit_copy(session, "add_scheme_property", |prj| {
            prj.refuse_shadowed(props::KIND, &name)?;
            let s = prj.property_db.schemes.iter_mut().find(|s| s.name == name).ok_or_else(stale)?;
            let y = s.entries.iter().map(|e| e.offset.y + 2.8).fold(0.0, f32::max);
            s.entries.push(PlacedProp { key, offset: openecraft_core::geom::p(0.0, y), ..Default::default() });
            Ok(())
        })?,
        Step::RemoveEntry(name, row, key) => edit_copy(session, "remove_scheme_property", |prj| {
            prj.refuse_shadowed(props::KIND, &name)?;
            let s = prj.property_db.schemes.iter_mut().find(|s| s.name == name).ok_or_else(stale)?;
            if s.entries.get(row).is_none_or(|e| e.key != key) {
                return Err(stale());
            }
            s.entries.remove(row);
            Ok(())
        })?,
        Step::Reapply(name) => {
            let answer = super::plugins_ui::run_named(session, plugins, "apply_property_scheme", serde_json::json!({ "name": name }))?;
            return Ok(Some(tr_fmt!("Scheme placed again at {} symbols", answer["symbols"].as_u64().unwrap_or(0))));
        }
        Step::Set(obj, key, value) => edit_copy(session, "set_property_value", |prj| {
            if !obj.exists(prj) {
                return Err(stale());
            }
            openecraft_core::tables::set_property(prj, &obj, &key, &value)
        })?,
        Step::Freeze(obj, key) => edit_copy(session, "freeze_property_value", |prj| {
            if !obj.exists(prj) {
                return Err(stale());
            }
            properties::freeze(prj, &obj, &key).map(|_| ())
        })?,
        Step::Project(key, value) => edit_copy(session, "set_project_value", |prj| properties::set_project_default(prj, &key, &value))?,
        Step::Import(library) => {
            // The project's newer revisions of items stay (3.13), as on the command line; the steps not folded yet count.
            session.fold_committed();
            let mut library = *library;
            let folder = super::library_items_ui::folder(session);
            let older = openecraft_api::builtin::library::properties_without_older(&openecraft_core::fsys::Native, folder.as_deref(), &session.prj, &mut library)?;
            let mut n = 0;
            edit_copy(session, "import_property_library", |prj| {
                n = properties::merge_library(prj, library);
                Ok(())
            })?;
            if !older.is_empty() {
                return Ok(Some(tr_fmt!("Imported {} entries of the property library; kept the project's newer revisions of {}", n, older.join(", "))));
            }
            return Ok(Some(tr_fmt!("Imported {} entries of the property library", n)));
        }
    }
    Ok(None)
}

/// Runs the steps the pane drew, the open edit first: the texts for the user (refusals too); a value that was refused
/// is shown by its grid instead.
pub fn run_steps(session: &mut Session, plugins: &Plugins, st: &mut PropertiesUi, out: Out) -> Vec<String> {
    let mut notices = Vec::new();
    if let Some(edit) = out.edit {
        notices.extend(open_edit(session, edit).err());
    }
    for step in out.steps {
        let value = matches!(step, Step::Set(..) | Step::Freeze(..) | Step::Project(..));
        match properties_step(session, plugins, st, step) {
            Ok(notice) => {
                if value {
                    st.values_grid.error = None;
                }
                notices.extend(notice);
            }
            Err(e) if value => st.values_grid.error = Some(e),
            Err(e) => notices.push(e),
        }
    }
    notices
}

/// The field of the pairs a definition's current passes through.
fn through_field(ui: &mut egui::Ui, def: &mut FunctionDef, points: &[String]) {
    // While the field has focus the typed text stays, with the stored pairs it was typed over;
    // the definition keeps its pairs until the text is valid. Stored once edited, empty
    // included: none. The typed text goes when the stored pairs change otherwise (undo), and
    // without focus the stored pairs show, marked where they do not fit the symbol and points.
    let id = ui.make_persistent_id(("fn_through", def.key.as_str()));
    let typed = id.with("typed");
    let stored = def.through_effective().0.to_string();
    let kept = ui.memory(|m| m.has_focus(id)).then(|| ui.data(|m| m.get_temp::<(String, String)>(typed))).flatten().filter(|(_, base)| *base == stored);
    let (mut text, mut base) = kept.unwrap_or_else(|| (stored.clone(), stored));
    let r = ui.add(egui::TextEdit::singleline(&mut text).id(id)).on_hover_text(tr("Pairs of connection points the current passes through, e.g. 1:2 3:4 5:6 N:N' (a direct energy meter); empty: none"));
    let checked = functions::check_through(&text, points);
    if let (Ok(norm), true) = (&checked, r.changed()) {
        def.through = Some(norm.clone());
        base = def.through_effective().0.to_string();
    }
    let error = if r.has_focus() { checked.err() } else { functions::refit_through(def, points).err() };
    if r.has_focus() {
        ui.data_mut(|m| m.insert_temp(typed, (text, base)));
    } else {
        ui.data_mut(|m| m.remove::<(String, String)>(typed));
    }
    let inherited = !r.has_focus() && def.through_effective().1;
    if let Some(e) = error {
        r.on_hover_text(e);
    }
    if inherited {
        ui.weak(tr("inherited from the symbol"));
    }
}

/// The pairs a definition's current passes through, marked where inherited from the
/// built-in definition of the symbol it is placed on.
fn through_label(ui: &mut egui::Ui, d: &FunctionDef) {
    let (text, inherited) = d.through_effective();
    ui.horizontal(|ui| {
        ui.label(text);
        if inherited {
            ui.weak(tr("inherited from the symbol"));
        }
    });
}

/// What the pane asks of the editor after drawing.
pub struct PropertyDbOut {
    /// The texts for the user, refusals too.
    pub notices: Vec<String>,
    pub action: Option<Action>,
}

/// Draws the pane, then makes what was typed an open edit and runs the clicks, one undo step each. The project shown
/// is set by the editor before (`PropertiesUi::project`).
pub fn property_db_pane(session: &mut Session, plugins: &Plugins, st: &mut PropertiesUi, ui: &mut egui::Ui) -> PropertyDbOut {
    let mut action = None;
    let mut out = Out::default();
    let commands = plugins.command("apply_property_scheme").is_some();
    ui.scope(|ui| {
        segmented_tabs(
            ui,
            "property_db_tabs",
            &[
                (Tab::Definitions, tr("Property definitions")),
                (Tab::Functions, tr("Function definitions")),
                (Tab::Schemes, tr("Placement schemes")),
                (Tab::Values, tr("Values")),
                (Tab::Gallery, tr("Gallery")),
            ],
            &mut st.tab,
        );
        ui.add_space(4.0);
        toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr("Import library…")).on_hover_text(tr("Adds user defined properties, function definitions and schemes of a property library file")).clicked() {
                    action = Some(Action::Import);
                }
                if ui.button(tr("Export library…")).on_hover_text(tr("Saves the project's own properties, function definitions and schemes for other projects")).clicked() {
                    action = Some(Action::Export);
                }
            });
        });
        ui.add_space(6.0);
        if st.tab == Tab::Definitions {
            let now = ui.input(|i| i.time);
            st.uses.update(session, st.project, ui.ctx(), now);
        }
        let prj = &session.prj;
        match st.tab {
            Tab::Definitions => definitions_tab(ui, prj, st, &mut out, commands),
            Tab::Functions => functions_tab(ui, prj, st, &mut out, commands),
            Tab::Schemes => schemes_tab(ui, prj, st, &mut out, commands),
            Tab::Values => values_tab(ui, (session.values(), plugins), st, &mut out),
            Tab::Gallery => gallery_tab(ui, prj, &plugins.gallery().collect::<Vec<_>>(), st, &mut out, commands),
        }
    });
    action = action.or(out.action.take());
    let notices = run_steps(session, plugins, st, out);
    PropertyDbOut { notices, action }
}

fn fn_defaults_table(ui: &mut egui::Ui, fn_key: &str, pdefs: &[(String, Option<PropDef>)], def: &mut FunctionDef, out: &mut Out) {
    let cols = [
        Column::new("property", tr("Property")),
        Column::new("value", tr("Value")).min(120.0),
        Column::new("actions", "").fixed(32.0),
    ];
    let mut table = Table::new(ui, "fn_defaults", &cols).max_height(240.0).scrolled();
    let titles: Vec<String> = pdefs.iter().map(|(k, pd)| pd.as_ref().map(|d| d.title_of(k)).unwrap_or_else(|| k.clone())).collect();
    let values: Vec<String> = pdefs.iter().map(|(k, _)| def.defaults.get(k).cloned().unwrap_or_default()).collect();
    if table.fit_all_requested() {
        table.fit_all_content(ui, |col| -> Vec<&str> {
            match col {
                0 => titles.iter().take(500).map(String::as_str).collect(),
                1 => values.iter().take(500).map(String::as_str).collect(),
                _ => Vec::new(),
            }
        });
    } else if let Some(col) = table.auto_size_column() {
        match col {
            0 => table.fit_content(ui, col, titles.iter().map(String::as_str)),
            1 => table.fit_content(ui, col, values.iter().map(String::as_str)),
            _ => {}
        }
    }
    let mut order: Vec<usize> = (0..pdefs.len()).collect();
    if let Some(sort) = table.sort() {
        order.sort_by(|&a, &b| {
            let cell = |i: usize| if sort.column == 0 { titles[i].as_str() } else { values[i].as_str() };
            sort.compare(cell(a), cell(b))
        });
    }
    table.hold_order(ui, &mut order);
    table.show(ui, order.len(), |_, _| {}, |row_ui, mut row| {
        let i = order[row.index()];
        let (k, pd) = &pdefs[i];
        let menu = row_menu::begin(row_ui, ("default", fn_key, k));
        row.col(|ui| {
            ui.label(&titles[i]).on_hover_text(k);
        });
        row.col(|ui| {
            if let Some(v) = def.defaults.get_mut(k) {
                ui.push_id(i, |ui| {
                    let w = ui.available_width().max(60.0);
                    let r = ui.add(egui::TextEdit::singleline(v).desired_width(w));
                    // A quantity is typed and kept in the unit of its property (#1211).
                    let checked = |d: &PropDef, v: &str| d.check(&d.entry_text(v, &d.unit)).map(|c| properties::to_map(d, &c));
                    if r.lost_focus() {
                        if let Some(norm) = pd.as_ref().and_then(|d| checked(d, v).ok()) {
                            *v = norm;
                        }
                    }
                    if let Some(Err(e)) = pd.as_ref().map(|d| checked(d, v)) {
                        r.on_hover_text(e);
                    } else if let Some(d) = pd.as_ref().filter(|d| !v.trim().is_empty() && !d.allows(OverrideLevel::Function)) {
                        r.on_hover_text(tr_fmt!("{} cannot be changed for a function definition", d.title()));
                    }
                });
            }
        });
        row.col(|ui| {
            if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                out.steps.push(Step::RemoveDefault(fn_key.to_string(), k.clone()));
            }
        });
        menu.end(row_ui);
    });
}

fn scheme_entries_table(ui: &mut egui::Ui, scheme_name: &str, titles: &[String], s: &mut Scheme, out: &mut Out) {
    let cols = [
        Column::new("property", tr("Property")),
        Column::new("x", "x").min(64.0),
        Column::new("y", "y").min(64.0),
        Column::new("size", tr("Size")).min(64.0),
        Column::new("alignment", tr("Alignment")).min(130.0),
        Column::new("actions", "").fixed(32.0),
    ];
    let mut table = Table::new(ui, "scheme_entries", &cols).max_height(260.0).scrolled();
    let xs: Vec<String> = s.entries.iter().map(|e| format!("{:.1}", e.offset.x)).collect();
    let ys: Vec<String> = s.entries.iter().map(|e| format!("{:.1}", e.offset.y)).collect();
    let sizes: Vec<String> = s.entries.iter().map(|e| format!("{:.1}", e.size)).collect();
    let aligns: Vec<&str> = s
        .entries
        .iter()
        .map(|e| match e.anchor {
            Anchor::Left => tr("Left"),
            Anchor::Center => tr("Centre"),
            Anchor::Right => tr("Right"),
        })
        .collect();
    if table.fit_all_requested() {
        table.fit_all_content(ui, |col| -> Vec<&str> {
            match col {
                0 => titles.iter().take(500).map(String::as_str).collect(),
                1 => xs.iter().take(500).map(String::as_str).collect(),
                2 => ys.iter().take(500).map(String::as_str).collect(),
                3 => sizes.iter().take(500).map(String::as_str).collect(),
                4 => aligns.iter().take(500).copied().collect(),
                _ => Vec::new(),
            }
        });
    } else if let Some(col) = table.auto_size_column() {
        match col {
            0 => table.fit_content(ui, col, titles.iter().map(String::as_str)),
            1 => table.fit_content(ui, col, xs.iter().map(String::as_str)),
            2 => table.fit_content(ui, col, ys.iter().map(String::as_str)),
            3 => table.fit_content(ui, col, sizes.iter().map(String::as_str)),
            4 => table.fit_content(ui, col, aligns.iter().copied()),
            _ => {}
        }
    }
    let mut order: Vec<usize> = (0..s.entries.len()).collect();
    if let Some(sort) = table.sort() {
        order.sort_by(|&a, &b| {
            let cell = |i: usize| match sort.column {
                0 => titles[i].as_str(),
                1 => xs[i].as_str(),
                2 => ys[i].as_str(),
                3 => sizes[i].as_str(),
                4 => aligns[i],
                _ => "",
            };
            sort.compare(cell(a), cell(b))
        });
    }
    table.hold_order(ui, &mut order);
    table.show(ui, order.len(), |_, _| {}, |row_ui, mut row| {
        let i = order[row.index()];
        let e = &mut s.entries[i];
        let menu = row_menu::begin(row_ui, ("entry", scheme_name, row_menu::content(e)));
        row.col(|ui| {
            ui.label(&titles[i]).on_hover_text(&e.key);
        });
        row.col(|ui| {
            ui.push_id(("sx", i), |ui| ui.add(egui::DragValue::new(&mut e.offset.x).speed(0.5).prefix("x ").suffix(" mm")));
        });
        row.col(|ui| {
            ui.push_id(("sy", i), |ui| ui.add(egui::DragValue::new(&mut e.offset.y).speed(0.5).prefix("y ").suffix(" mm")));
        });
        row.col(|ui| {
            ui.push_id(("ss", i), |ui| ui.add(egui::DragValue::new(&mut e.size).range(1.0..=10.0).clamp_existing_to_range(false).speed(0.1).suffix(" mm")));
        });
        row.col(|ui| {
            ui.horizontal(|ui| {
                anchor_combo(ui, ("scheme_anchor", i), &mut e.anchor);
                ui.checkbox(&mut e.name, tr("Name")).on_hover_text(tr("Shown as \"Name: value\""));
            });
        });
        row.col(|ui| {
            if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
                out.steps.push(Step::RemoveEntry(scheme_name.to_string(), i, e.key.clone()));
            }
        });
        menu.end(row_ui);
    });
}

#[cfg(test)]
mod tests;
