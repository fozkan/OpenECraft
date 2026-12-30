//! The parameters of a placed macro in Properties (roadmap 2.49): the fields give the values to set by the command
//! `set_macro_values`, which changes the macro in place. Offered are the values that have a combination.

use super::symbol_inputs_ui::value_field;
use openecraft_core::macro_boxes::{self, MacroBox};
use openecraft_core::macro_class::{choice, MacroClassExt, VARIANT};
use openecraft_core::macros::{Macro, MacroKind};
use openecraft_core::model::macro_class::{ChildKind, ParameterKind, Values};
use openecraft_core::model::Project;
use openecraft_i18n::tr;
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::ui_kit::{card, card_header};
use std::collections::{BTreeMap, BTreeSet};

/// The placed macro with parameters all of `selection` belongs to; without a selection the one that is the page.
pub fn placed_macro<'a>(prj: &'a Project, page: usize, selection: &BTreeSet<u64>) -> Option<(&'a MacroBox, &'a Macro)> {
    prj.pages[page].macro_boxes.iter().filter(|b| b.made_by.is_none() && selection.iter().all(|id| b.items.contains(id))).find_map(|b| {
        let m = macro_boxes::changeable(prj, b)?;
        ((!selection.is_empty() || m.kind == MacroKind::Page) && !m.parameter_list().is_empty()).then_some((b, m))
    })
}

/// The macro that gives the input `input` of the placed symbol `id` its value, by a parameter of that name or a binding:
/// it is changed there, not at the symbol.
pub fn giver<'a>(prj: &'a Project, page: usize, id: u64, input: &str) -> Option<&'a str> {
    prj.pages[page].macro_boxes.iter().find_map(|b| {
        let key = b.children.iter().find(|(_, c)| c.kind == ChildKind::Symbol && c.item == id)?.0;
        let m = macro_boxes::macro_of(prj, b)?;
        // The bindings do not reach a further representation type.
        let bound = b.representation.is_empty() && m.bindings.iter().any(|x| x.child == *key && x.property.strip_prefix("input.") == Some(input));
        (bound || m.parameter_list().iter().any(|p| p.name == input)).then_some(b.name.as_str())
    })
}

/// The values given to a placed macro, its variant among them.
fn given(b: &MacroBox) -> Values {
    let mut given = b.values.clone();
    if !b.variant.is_empty() {
        given.entry(VARIANT.into()).or_insert_with(|| b.variant.clone());
    }
    given
}

/// The card with the values of the placed macro `b` of the macro `m`; gives the values to set (none: not given any more).
pub fn values_card(ui: &mut egui::Ui, prj: &Project, b: &MacroBox, m: &Macro) -> Option<BTreeMap<String, Option<String>>> {
    card(ui, |ui| {
        card_header(ui, tr("Macro"));
        ui.label(&b.name);
        if let Some(why) = macro_boxes::update_first(prj, b) {
            ui.colored_label(openecraft_ui::style::warning(), why);
            ui.disable();
        }
        value_rows(ui, b.id, m, &given(b))
    })
}

/// The parameters of `m` as fields, for the object `id` that has the values `before`; gives the values to set (none:
/// not given any more).
pub fn value_rows(ui: &mut egui::Ui, id: u64, m: &Macro, before: &Values) -> Option<BTreeMap<String, Option<String>>> {
    let completed = m.complete(before);
    let mut now = before.clone();
    if let Err(refused) = &completed {
        ui.colored_label(openecraft_ui::style::warning(), refused);
    }
    egui::Grid::new(("macro_values", id)).num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        for p in m.parameter_list() {
            ui.label(if p.name == VARIANT { tr("Variant") } else { &p.name });
            let own = before.get(&p.name).filter(|v| !v.trim().is_empty());
            let shown = completed.as_ref().ok().and_then(|c| c.values.get(&p.name)).or(own).or(p.default.as_ref());
            let mut field = p.input();
            // What is shown is in effect already, not a default that would come instead.
            field.default = None;
            field.values = choice::offered(m, &p);
            // A check box has no list: it is held where the other value has no combination.
            let held = p.kind == ParameterKind::Bool && !field.values.is_empty() && field.values.iter().all(|v| Some(v) == shown);
            ui.horizontal(|ui| {
                let field_id = egui::Id::unique(("macro_value", id, &p.name));
                let new = ui.add_enabled_ui(!held, |ui| value_field(ui, field_id, &field, shown.map(String::as_str))).inner;
                if let Some(value) = new {
                    now = choice::choose(m, &now, &p.name, value.as_deref());
                }
                if own.is_some() && icons::button(ui, Icon::Undo, tr("Back to the default")).clicked() {
                    now = choice::choose(m, &now, &p.name, None);
                }
            });
            ui.end_row();
        }
        if let Some(part) = completed.as_ref().ok().map(|c| &c.part).filter(|part| !part.is_empty()) {
            ui.label(tr("Part"));
            ui.label(part);
            ui.end_row();
        }
    });
    let names: BTreeSet<&String> = before.keys().chain(now.keys()).collect();
    let set: BTreeMap<String, Option<String>> = names.into_iter().filter(|n| before.get(*n) != now.get(*n)).map(|n| (n.clone(), now.get(n).cloned())).collect();
    (!set.is_empty()).then_some(set)
}

#[cfg(test)]
mod tests;
