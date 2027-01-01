//! The parameters, combinations and bindings of a macro in the macros pane (roadmap 2.49): the lists
//! give a [`Change`], which [`apply`] makes in the macro of the library, and [`Checked`] is what the pane
//! shows of the macro with the values typed. A change that leaves the macro with a problem is made and
//! the problem listed: a new binding needs its expression first, and nothing is inserted until then.

use super::symbol_inputs_ui::typed;
use egui::{vec2, RichText};
use openecraft_core::format_lang;
use openecraft_core::macro_class::choice::{self, SetChoice};
use openecraft_core::macro_class::{MacroClassExt, Placed, PART, VARIANT};
use openecraft_core::macros::{fill, Macro, MacroExt, PANEL_2D, PREPLANNING};
use openecraft_core::model::macro_class::{Binding, Child, ChildKind, Children, Combination, Parameter, ParameterKind, Values};
use openecraft_core::model::Project;
use openecraft_core::ops::Clip;
use openecraft_core::symlib::{inputs, library_key, library_symbol};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu;
use openecraft_ui::ui_kit::{card, card_header};

/// A click or a field left in the lists of a macro; the numbers are places in its lists.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    AddParameter,
    /// Another name takes the values, the bindings and the placeholders of the old one along.
    SetParameter(usize, Parameter),
    RemoveParameter(usize),
    /// A new combination of the values typed, else of the defaults.
    AddRow,
    /// A value of a combination; none: the parameter is free in it.
    SetValue(usize, String, Option<String>),
    SetPart(usize, String),
    RemoveRow(usize),
    /// The values of the combination are those to insert with.
    ShowRow(usize),
    AddBinding,
    SetBinding(usize, Binding),
    /// The binding writes the item of the variant, which gets a key.
    BindItem(usize, String, Child),
    RemoveBinding(usize),
}

/// The drawings of a macro with the names of their variants.
fn drawings(m: &Macro) -> impl Iterator<Item = (&str, &Clip, &Children)> {
    std::iter::once((m.main_variant(), &m.clip, &m.children)).chain(m.variants.iter().map(|v| (v.name.as_str(), &v.clip, &v.children)))
}

fn drawings_mut(m: &mut Macro) -> impl Iterator<Item = (&mut Clip, &mut String, &mut Children)> {
    std::iter::once((&mut m.clip, &mut m.page_description, &mut m.children)).chain(m.variants.iter_mut().map(|v| (&mut v.clip, &mut v.page_description, &mut v.children)))
}

/// Whether a drawing of the macro has the placeholder `name`.
fn has_placeholder(m: &Macro, name: &str) -> bool {
    drawings(m).any(|(variant, _, _)| m.drawn(variant).is_some_and(|d| d.placeholders().iter().any(|p| p == name)))
}

/// Makes `change` in the macro `m`; `values` and `variant` are those chosen to insert it with.
pub fn apply(m: &mut Macro, values: &mut Values, variant: &mut String, change: Change) -> Result<(), String> {
    match change {
        Change::AddParameter => {
            let taken: Vec<String> = m.parameter_list().into_iter().map(|p| p.name).collect();
            let name = (1..).map(|n| format!("parameter{n}")).find(|n| !taken.contains(n)).unwrap_or_default();
            m.parameters.push(Parameter { name, default: Some("false".into()), ..Default::default() });
        }
        Change::SetParameter(i, new) => {
            let (from, to) = (m.parameters[i].name.clone(), new.name.clone());
            if from != to {
                if !inputs::valid_name(&to) || to == PART {
                    return Err(tr_fmt!("{} is no name of a parameter: lowercase letters, digits and _, not part and not a word of the format language", to));
                }
                if m.parameter_list().iter().any(|p| p.name == to) {
                    return Err(tr_fmt!("The parameter {} is there twice", to));
                }
                rename(m, values, &from, &to);
            }
            m.parameters[i] = new;
        }
        Change::RemoveParameter(i) => {
            let name = m.parameters.remove(i).name;
            m.combinations.iter_mut().for_each(|c| _ = c.values.remove(&name));
            if !has_placeholder(m, &name) {
                m.value_sets.iter_mut().for_each(|v| _ = v.values.remove(&name));
                values.remove(&name);
            }
        }
        Change::AddRow => {
            let given = |p: &Parameter| if p.name == VARIANT && !variant.is_empty() { Some(&*variant) } else { values.get(&p.name) };
            let value = |p: &Parameter| given(p).filter(|v| !v.trim().is_empty()).and_then(|v| p.check(v).ok()).or_else(|| p.default.clone());
            let row = m.parameter_list().iter().filter_map(|p| Some((p.name.clone(), value(p)?))).collect();
            m.combinations.push(Combination { values: row, part: String::new() });
        }
        Change::SetValue(row, name, value) => {
            let row = &mut m.combinations[row].values;
            match value {
                Some(value) => _ = row.insert(name, value),
                None => _ = row.remove(&name),
            }
        }
        Change::SetPart(row, part) => m.combinations[row].part = part,
        Change::RemoveRow(row) => _ = m.combinations.remove(row),
        Change::ShowRow(row) => {
            // The placeholders keep what was typed for them.
            for p in m.parameter_list() {
                values.remove(&p.name);
            }
            values.extend(m.combinations[row].values.clone());
            *variant = values.remove(VARIANT).unwrap_or_default();
            return Ok(());
        }
        Change::AddBinding => {
            m.name_children();
            let child = m.children.keys().next().cloned().unwrap_or_default();
            let property = if child.is_empty() { VARIANT } else { "function.function_text" };
            m.bindings.push(Binding { child, property: property.into(), value: String::new() });
        }
        Change::SetBinding(i, new) => m.bindings[i] = new,
        Change::BindItem(i, variant, child) => {
            let taken = |key: &String| drawings(m).any(|(_, _, children)| children.contains_key(key));
            let base = if child.kind == ChildKind::Text { "text" } else { "x" };
            let key = (1..).map(|n| format!("{base}{n}")).find(|key| !taken(key)).unwrap_or_default();
            let own = variant == m.main_variant();
            let children = if own { Some(&mut m.children) } else { m.variants.iter_mut().find(|v| v.name == variant).map(|v| &mut v.children) };
            if let Some(children) = children {
                children.insert(key.clone(), child);
                m.bindings[i].child = key;
                if child.kind == ChildKind::Text {
                    m.bindings[i].property = "text".into();
                }
            }
        }
        Change::RemoveBinding(i) => _ = m.bindings.remove(i),
    }
    if m.is_class() {
        m.name_children();
    }
    Ok(())
}

/// Gives everything that reads the parameter `from` the name `to`.
fn rename(m: &mut Macro, values: &mut Values, from: &str, to: &str) {
    let lists = m.combinations.iter_mut().map(|c| &mut c.values).chain(m.value_sets.iter_mut().map(|v| &mut v.values));
    for list in lists.chain([values]) {
        let Some(value) = list.remove(from) else { continue };
        // The fields leave a blank for every name: it does not take the place of what a placeholder of the new name has.
        if !value.trim().is_empty() || !list.contains_key(to) {
            list.insert(to.to_string(), value);
        }
    }
    for b in &mut m.bindings {
        b.value = format_lang::renamed(&b.value, from, to);
    }
    for c in &mut m.components {
        for rule in [&mut c.count, &mut c.enable].into_iter().chain(c.values.values_mut()).chain(c.structure.values_mut()) {
            *rule = format_lang::renamed(rule, from, to);
        }
        if c.macro_name.trim() == format!("{{{from}}}") {
            c.macro_name = format!("{{{to}}}");
        }
    }
    if has_placeholder(m, from) {
        let new = Values::from([(from.to_string(), format!("{{{to}}}"))]);
        for (clip, page_description, _) in drawings_mut(m) {
            *clip = Macro { clip: std::mem::take(clip), ..Default::default() }.resolve(&new);
            *page_description = fill(page_description, &new);
        }
        let (panel, planned) = (m.panel(&new), m.planned(&new));
        for r in &mut m.representations {
            r.clip = Macro { clip: std::mem::take(&mut r.clip), ..Default::default() }.resolve(&new);
            if r.kind == PANEL_2D && panel.is_some() {
                r.panel.clone_from(&panel);
            }
            if r.kind == PREPLANNING {
                r.planned = planned.clone().unwrap_or_default();
            }
        }
    }
}

/// What the pane shows of a macro with parameters; made again only when something of it changed, since a
/// macro of an EPLAN file can have hundreds of combinations.
#[derive(Default)]
pub struct Checked {
    of: Option<(Macro, String, Values, u64, openecraft_i18n::Lang)>,
    pub problems: Vec<String>,
    /// What the values typed insert, or why they are refused; none for a macro without parameters.
    pub placed: Option<Result<Placed, String>>,
    /// The values typed with those that follow from them.
    pub values: Values,
    /// The value sets beside the values typed.
    pub sets: Vec<SetChoice>,
}

impl Checked {
    /// Looks at `m` inserted as `variant` with `values`; `generation` is that of the project.
    pub fn update(&mut self, prj: &Project, generation: u64, m: &Macro, variant: &str, values: &Values) {
        let lang = openecraft_i18n::lang();
        if self.of.as_ref().is_some_and(|(of, v, given, g, l)| of == m && v == variant && given == values && *g == generation && *l == lang) {
            return;
        }
        let class = m.is_class().then(|| m.with_variant(variant)).flatten();
        self.problems = m.problems(prj);
        self.values = class.as_ref().and_then(|m| m.complete(values).ok()).map(|c| c.values).unwrap_or_default();
        self.sets = choice::value_sets(class.as_ref().unwrap_or(m), values);
        self.placed = class.map(|m| m.placed(prj, values));
        self.of = Some((m.clone(), variant.to_string(), values.clone(), generation, lang));
    }
}

const KINDS: [(ParameterKind, &str); 5] = [
    (ParameterKind::Bool, tr_const!("Yes / no")),
    (ParameterKind::Number, tr_const!("Number")),
    (ParameterKind::Text, tr_const!("Text")),
    (ParameterKind::Part, tr_const!("Part number")),
    (ParameterKind::Macro, tr_const!("Macro")),
];

/// The width of a column of the lists.
const CELL: f32 = 110.0;

/// The cards with the parameters, combinations and bindings of `m` and the `problems` they have; gives the
/// changes to make in their order. Without parameters or variants there is only the first.
pub fn class_cards(ui: &mut egui::Ui, prj: &Project, m: &Macro, problems: &[String]) -> Vec<Change> {
    let id = egui::Id::unique(("macro_class", &m.name));
    let mut changes = Vec::new();
    // Another macro may have a parameter of the same name.
    let _parent = row_menu::within(("macro", &m.name));
    card(ui, |ui| {
        card_header(ui, tr("Parameters"));
        ui.weak(tr("Chosen when the macro is inserted, such as the number of outlets. A symbol input of the same name takes the value; the values of a list are separated by ;"));
        for problem in problems {
            ui.colored_label(openecraft_ui::style::error(), problem);
        }
        parameters(ui, id, m, &mut changes);
    });
    if m.is_class() || !m.variants.is_empty() {
        ui.add_space(6.0);
        card(ui, |ui| {
            card_header(ui, tr("Combinations"));
            ui.weak(tr("The values that exist together, each with its part. Without a combination every value can be inserted."));
            combinations(ui, id, m, &mut changes);
        });
        ui.add_space(6.0);
        card(ui, |ui| {
            card_header(ui, tr("Bindings"));
            ui.weak(tr("Each writes a property of a symbol or text from an expression over the parameters, e.g. if(usb, \"With USB\", \"\")"));
            bindings(ui, id, prj, m, &mut changes);
        });
    }
    changes
}

/// Adds the text of a field that was left. A click on a button leaves the field in the same frame: the text comes first,
/// since the button may take a row away.
fn left(changes: &mut Vec<Change>, change: Change) {
    changes.insert(0, change);
}

fn parameters(ui: &mut egui::Ui, id: egui::Id, m: &Macro, changes: &mut Vec<Change>) {
    for (i, p) in m.parameters.iter().enumerate() {
        let id = id.with(("parameter", i));
        let mut set = |new: Parameter| left(changes, Change::SetParameter(i, new));
        let mut remove = false;
        let menu = row_menu::begin(ui, ("parameter", &p.name));
        ui.horizontal_wrapped(|ui| {
            if let Some(name) = typed(ui, id.with("name"), &p.name, CELL, tr("Name")) {
                set(Parameter { name, ..p.clone() });
            }
            let kind = KINDS.iter().find(|(k, _)| *k == p.kind).map_or("", |(_, title)| title);
            egui::ComboBox::from_id_salt(id.with("kind")).selected_text(tr(kind)).show_ui(ui, |ui| {
                for (kind, title) in KINDS {
                    if ui.selectable_label(kind == p.kind, tr(title)).clicked() && kind != p.kind {
                        // Values of another kind mean nothing any more.
                        set(Parameter { name: p.name.clone(), kind, default: (kind == ParameterKind::Bool).then(|| "false".into()), values: Vec::new() });
                    }
                }
            });
            ui.label(tr("Default"));
            if let Some(default) = value_cell(ui, id.with("default"), p, p.default.as_deref(), tr("None")) {
                set(Parameter { default, ..p.clone() });
            }
            if p.kind != ParameterKind::Bool {
                ui.label(tr("Values"));
                if let Some(text) = typed(ui, id.with("values"), &p.values.join("; "), 1.5 * CELL, tr("Any")) {
                    let values = text.split(';').map(str::trim).filter(|v| !v.is_empty()).map(str::to_string).collect();
                    set(Parameter { values, ..p.clone() });
                }
            }
            remove = icons::button(ui, Icon::Delete, tr("Delete parameter")).clicked();
        });
        menu.end(ui);
        if remove {
            changes.push(Change::RemoveParameter(i));
        }
    }
    if icons::text_button(ui, Icon::Plus, tr("Add parameter")).clicked() {
        changes.push(Change::AddParameter);
    }
}

/// The field of a value of `p` that can be left out, shown as `none` then; gives the new one.
fn value_cell(ui: &mut egui::Ui, id: egui::Id, p: &Parameter, value: Option<&str>, none: &str) -> Option<Option<String>> {
    let yes_no = ["true".to_string(), "false".to_string()];
    let choices = if p.kind == ParameterKind::Bool { &yes_no[..] } else { &p.values[..] };
    if choices.is_empty() {
        return typed(ui, id, value.unwrap_or_default(), CELL - 10.0, none).map(|text| Some(text).filter(|t| !t.is_empty()));
    }
    let title = |v: &str| match v {
        "true" if p.kind == ParameterKind::Bool => tr("yes").to_string(),
        "false" if p.kind == ParameterKind::Bool => tr("no").to_string(),
        v => v.to_string(),
    };
    let mut new = None;
    egui::ComboBox::from_id_salt(id).width(CELL).truncate().selected_text(value.map_or(none.to_string(), title)).show_ui(ui, |ui| {
        if ui.selectable_label(value.is_none(), none).clicked() {
            new = Some(None);
        }
        for choice in choices {
            if ui.selectable_label(value == Some(choice), title(choice)).clicked() {
                new = Some(Some(choice.clone()));
            }
        }
    });
    new.filter(|new| new.as_deref() != value)
}

/// A list of `rows` with a header, of which only the visible ones are drawn.
fn table<T: std::fmt::Debug>(ui: &mut egui::Ui, id: egui::Id, titles: &[&str], widths: &[f32], rows: &[T], mut row: impl FnMut(&mut egui::Ui, usize)) {
    if rows.is_empty() {
        return;
    }
    let height = ui.spacing().interact_size.y;
    egui::ScrollArea::horizontal().id_salt(id.with("h")).auto_shrink([false, true]).show(ui, |ui| {
        ui.horizontal(|ui| {
            for (title, width) in titles.iter().zip(widths) {
                cell(ui, *width, |ui| ui.add(egui::Label::new(RichText::new(*title).strong()).truncate()));
            }
        });
        egui::ScrollArea::vertical().id_salt(id.with("v")).max_height(12.0 * (height + ui.spacing().item_spacing.y)).show_rows(ui, height, rows.len(), |ui, shown| {
            for i in shown {
                let menu = row_menu::begin(ui, ("macro class", row_menu::content(&rows[i])));
                ui.horizontal(|ui| row(ui, i));
                menu.end(ui);
            }
        });
    });
}

fn cell<R>(ui: &mut egui::Ui, width: f32, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let size = vec2(width, ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(width);
        body(ui)
    })
    .inner
}

fn combinations(ui: &mut egui::Ui, id: egui::Id, m: &Macro, changes: &mut Vec<Change>) {
    let mut columns = m.parameter_list();
    // A name that is no parameter any more is a column too, so that its values can be taken out.
    for name in m.combinations.iter().flat_map(|c| c.values.keys()) {
        if !columns.iter().any(|p| p.name == *name) {
            columns.push(Parameter { name: name.clone(), kind: ParameterKind::Text, ..Default::default() });
        }
    }
    let titles: Vec<&str> = columns.iter().map(|p| p.name.as_str()).chain([tr("Part")]).collect();
    table(ui, id.with("combinations"), &titles, &vec![CELL; titles.len()], &m.combinations, |ui, row| {
        let c = &m.combinations[row];
        for p in &columns {
            let id = id.with(("combination", row, &p.name));
            if let Some(value) = cell(ui, CELL, |ui| value_cell(ui, id, p, c.values.get(&p.name).map(String::as_str), tr("any"))) {
                left(changes, Change::SetValue(row, p.name.clone(), value));
            }
        }
        if let Some(part) = cell(ui, CELL, |ui| typed(ui, id.with(("combination part", row)), &c.part, CELL - 10.0, tr("None"))) {
            left(changes, Change::SetPart(row, part));
        }
        if icons::button(ui, Icon::Eye, tr("Show the macro with these values")).clicked() {
            changes.push(Change::ShowRow(row));
        }
        if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
            changes.push(Change::RemoveRow(row));
        }
    });
    if icons::text_button(ui, Icon::Plus, tr("Add combination")).clicked() {
        changes.push(Change::AddRow);
    }
}

/// The item of a drawing as a list shows it: the symbol by its tag, the text by its first line.
fn item_title(clip: &Clip, child: Child) -> Option<String> {
    let line = |text: &str| text.lines().next().unwrap_or_default().to_string();
    match child.kind {
        ChildKind::Symbol => clip.symbols.iter().find(|s| s.id == child.item).map(|s| if s.tag.is_empty() { s.sym.clone() } else { s.tag.clone() }),
        ChildKind::Text => clip.texts.iter().find(|t| t.id == child.item).map(|t| line(&t.text)),
    }
}

fn child_title(m: &Macro, key: &str) -> String {
    if key.is_empty() {
        return tr("The macro itself").to_string();
    }
    let title = drawings(m).find_map(|(_, clip, children)| item_title(clip, *children.get(key)?));
    title.map_or(key.to_string(), |title| format!("{key} ({title})"))
}

/// The properties offered for the child `key`; others are typed.
fn offered(prj: &Project, m: &Macro, key: &str) -> Vec<String> {
    if key.is_empty() {
        return vec![VARIANT.into()];
    }
    let mut out: Vec<String> = Vec::new();
    for (_, clip, children) in drawings(m) {
        let Some(child) = children.get(key) else { continue };
        let found: Vec<String> = match child.kind {
            ChildKind::Text => vec!["text".into()],
            ChildKind::Symbol => {
                let Some(s) = clip.symbols.iter().find(|s| s.id == child.item) else { continue };
                let library = library_key(&s.sym);
                let u = clip.symbol_defs.iter().find(|u| u.key == library).or_else(|| library_symbol(prj, library));
                let inputs = u.iter().flat_map(|u| &u.inputs).map(|i| format!("input.{}", i.name));
                let device = [PART, "device.description"].into_iter().filter(|_| !s.tag.is_empty());
                inputs.chain(["function.function_text"].into_iter().chain(device).map(String::from)).collect()
            }
        };
        out.extend(found.into_iter().filter(|p| !out.contains(p)).collect::<Vec<_>>());
    }
    out
}

fn bindings(ui: &mut egui::Ui, id: egui::Id, prj: &Project, m: &Macro, changes: &mut Vec<Change>) {
    let widths = [1.5 * CELL, 2.0 * CELL, 3.0 * CELL];
    table(ui, id.with("bindings"), &[tr("Object"), tr("Property"), tr("Expression")], &widths, &m.bindings, |ui, i| {
        let (b, id) = (&m.bindings[i], id.with(("binding", i)));
        cell(ui, widths[0], |ui| {
            egui::ComboBox::from_id_salt(id.with("child")).width(widths[0]).truncate().selected_text(child_title(m, &b.child)).show_ui(ui, |ui| {
                let keys: std::collections::BTreeSet<&str> = drawings(m).flat_map(|(_, _, children)| children.keys()).map(String::as_str).chain([""]).collect();
                for key in keys {
                    if ui.selectable_label(b.child == key, child_title(m, key)).clicked() && b.child != key {
                        // The property stays where the new one has it.
                        let offered = offered(prj, m, key);
                        let property = if offered.contains(&b.property) { b.property.clone() } else { offered.first().cloned().unwrap_or_default() };
                        changes.push(Change::SetBinding(i, Binding { child: key.into(), property, ..b.clone() }));
                    }
                }
                // Texts get their key when they are chosen.
                for (variant, clip, children) in drawings(m) {
                    for t in &clip.texts {
                        let child = Child { kind: ChildKind::Text, item: t.id };
                        if children.values().any(|c| *c == child) {
                            continue;
                        }
                        let title = item_title(clip, child).unwrap_or_default();
                        let title = if m.variants.is_empty() { title } else { format!("{title} [{variant}]") };
                        if ui.push_id((variant, t.id), |ui| ui.selectable_label(false, title)).inner.clicked() {
                            changes.push(Change::BindItem(i, variant.to_string(), child));
                        }
                    }
                }
            });
        });
        cell(ui, widths[1], |ui| {
            if let Some(property) = typed(ui, id.with("property"), &b.property, widths[1] - 40.0, tr("Property")) {
                left(changes, Change::SetBinding(i, Binding { property, ..b.clone() }));
            }
            ui.menu_button("…", |ui| {
                for property in offered(prj, m, &b.child) {
                    if ui.button(&property).clicked() {
                        changes.push(Change::SetBinding(i, Binding { property, ..b.clone() }));
                        ui.close();
                    }
                }
            });
        });
        if let Some(value) = cell(ui, widths[2], |ui| typed(ui, id.with("value"), &b.value, widths[2] - 10.0, tr("Expression"))) {
            left(changes, Change::SetBinding(i, Binding { value, ..b.clone() }));
        }
        if icons::button(ui, Icon::Delete, tr("Remove")).clicked() {
            changes.push(Change::RemoveBinding(i));
        }
    });
    if icons::text_button(ui, Icon::Plus, tr("Add binding")).clicked() {
        changes.push(Change::AddBinding);
    }
}

#[cfg(test)]
mod tests;
