//! The inputs of symbols in the panes (roadmap 2.48): the values of a placed symbol, the preview
//! of the symbol editor, the inputs a symbol declares and the condition of its selected elements.
//! A field with typed text gives its value when it is left, so that a half typed condition is
//! never checked; every change goes through `openecraft_core::symbol_inputs`.

use egui::RichText;
use openecraft_core::symbol_inputs::{condition, Definition};
use openecraft_core::symlib::{Hit, InputKind, SymbolInput, UserSymbol};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use openecraft_ui::icons::{self, Icon};

/// A text field that gives its text when it is left with another one than `now`.
pub fn typed(ui: &mut egui::Ui, id: egui::Id, now: &str, width: f32, hint: &str) -> Option<String> {
    let mut text = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_else(|| now.to_string());
    let field = ui.add(egui::TextEdit::singleline(&mut text).id(id.with("field")).desired_width(width).hint_text(hint));
    if field.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text));
        return None;
    }
    ui.data_mut(|d| d.remove::<String>(id));
    (field.lost_focus() && text.trim() != now).then(|| text.trim().to_string())
}

/// The field of the value `value` of an input (none: its default draws). Gives the new value when
/// the user changed it, `None` in it to go back to the default.
pub fn value_field(ui: &mut egui::Ui, id: egui::Id, input: &SymbolInput, value: Option<&str>) -> Option<Option<String>> {
    let shown = value.or(input.default.as_deref());
    let mut changed = None;
    ui.horizontal(|ui| {
        if input.kind == InputKind::Bool {
            let mut on = shown == Some("true");
            if ui.checkbox(&mut on, "").changed() {
                changed = Some(Some(on.to_string()));
            }
        } else if input.values.is_empty() {
            changed = typed(ui, id, shown.unwrap_or_default(), 120.0, "").map(Some);
        } else {
            egui::ComboBox::from_id_salt(id).selected_text(shown.unwrap_or("–")).show_ui(ui, |ui| {
                for choice in &input.values {
                    if ui.selectable_label(shown == Some(choice), choice).clicked() {
                        changed = Some(Some(choice.clone()));
                    }
                }
            });
        }
        if shown.is_none() {
            ui.label(RichText::new(tr("No value")).color(openecraft_ui::style::warning()));
        } else if value.is_some() && input.default.is_some() && icons::button(ui, Icon::Undo, tr("Back to the default")).clicked() {
            changed = Some(None);
        }
    });
    changed.filter(|new| new.as_deref() != value)
}

const KINDS: [(InputKind, &str); 3] = [(InputKind::Bool, tr_const!("Yes / no")), (InputKind::Number, tr_const!("Number")), (InputKind::Text, tr_const!("Text"))];

/// The inputs of the symbol `u` as a list to change; gives the change to make.
pub fn inputs_list(ui: &mut egui::Ui, u: &UserSymbol) -> Option<Definition> {
    let mut change = None;
    let set = |inputs: Vec<SymbolInput>| Some(Definition { inputs: Some(inputs), ..Default::default() });
    egui::CollapsingHeader::new(tr_fmt!("Inputs ({})", u.inputs.len())).id_salt("symbol_inputs").default_open(!u.inputs.is_empty()).show(ui, |ui| {
        ui.weak(tr("Parameters of the symbol, such as the number of outlets; elements can be there on a condition over them"));
        for (i, input) in u.inputs.iter().enumerate() {
            let id = egui::Id::unique(("symbol_input", &u.key, i));
            let with = |f: &dyn Fn(&mut SymbolInput)| {
                let mut inputs = u.inputs.clone();
                f(&mut inputs[i]);
                inputs
            };
            ui.horizontal_wrapped(|ui| {
                if let Some(name) = typed(ui, id.with("name"), &input.name, 90.0, tr("Name")) {
                    change = Some(Definition { rename: Some((input.name.clone(), name)), ..Default::default() });
                }
                let kind = KINDS.iter().find(|(k, _)| *k == input.kind).map_or("", |(_, title)| title);
                egui::ComboBox::from_id_salt(id.with("kind")).selected_text(tr(kind)).show_ui(ui, |ui| {
                    for (kind, title) in KINDS {
                        if ui.selectable_label(kind == input.kind, tr(title)).clicked() && kind != input.kind {
                            // Values of another kind mean nothing any more.
                            change = set(with(&|x| (x.kind, x.default, x.values) = (kind, (kind == InputKind::Bool).then(|| "false".to_string()), Vec::new())));
                        }
                    }
                });
                if icons::button(ui, Icon::Delete, tr("Delete input")).clicked() {
                    let mut inputs = u.inputs.clone();
                    inputs.remove(i);
                    change = set(inputs);
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Default"));
                if input.kind == InputKind::Bool {
                    let mut on = input.default.as_deref() == Some("true");
                    if ui.checkbox(&mut on, "").changed() {
                        change = set(with(&|x| x.default = Some(on.to_string())));
                    }
                } else if let Some(text) = typed(ui, id.with("default"), input.default.as_deref().unwrap_or_default(), 60.0, tr("None")) {
                    change = set(with(&|x| x.default = Some(text.clone()).filter(|t| !t.is_empty())));
                }
                if input.kind != InputKind::Bool {
                    ui.label(tr("Values"));
                    if let Some(text) = typed(ui, id.with("values"), &input.values.join("; "), 110.0, tr("Any")) {
                        change = set(with(&|x| x.values = text.split(';').map(str::trim).filter(|v| !v.is_empty()).map(str::to_string).collect()));
                    }
                }
            });
        }
        if icons::text_button(ui, Icon::Plus, tr("Add input")).clicked() {
            let name = (1..).map(|n| format!("input{n}")).find(|n| u.inputs.iter().all(|i| i.name != *n)).unwrap_or_default();
            let mut inputs = u.inputs.clone();
            inputs.push(SymbolInput { name, default: Some("false".into()), ..Default::default() });
            change = set(inputs);
        }
    });
    change
}

/// The condition of the selected elements `hits` of `u`, one field for all of them; gives the change to make.
pub fn condition_field(ui: &mut egui::Ui, u: &UserSymbol, hits: &[Hit]) -> Option<Definition> {
    let of = |hit: &Hit| match *hit {
        Hit::Pin(i) => u.pins.get(i).map(|pin| pin.when.clone()),
        Hit::Prim(i) => u.prims.get(i).map(condition),
    };
    let conditions: Vec<String> = hits.iter().filter_map(of).collect();
    let first = conditions.first()?;
    if u.inputs.is_empty() && conditions.iter().all(String::is_empty) {
        return None;
    }
    let same = conditions.iter().all(|c| c == first);
    ui.label(tr("Condition")).on_hover_text(tr("The element is there while this holds for the inputs of the symbol, e.g. usb or outlets >= 2; empty: always"));
    let id = egui::Id::unique(("symbol_condition", &u.key, hits.iter().map(|h| format!("{h:?}")).collect::<String>()));
    let when = typed(ui, id, if same { first } else { "" }, 180.0, if same { tr("Always there") } else { tr("Different conditions") })?;
    let mut change = Definition::default();
    for hit in hits {
        match *hit {
            Hit::Pin(i) => _ = change.pins.insert(i, when.clone()),
            Hit::Prim(i) => _ = change.graphics.insert(i, when.clone()),
        }
    }
    Some(change)
}
