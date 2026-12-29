//! The pane *Standards* (roadmap 3.6): the ordered list a library item is looked up in, the lists of single
//! kinds, the standards with their master folders, and every item with the standard it comes from and its pin.
//! What it shows is a [`Listing`], made from the project; every change is a command of the plugin `standards`,
//! one undo step each ([`run`]).

use super::library_items_ui::{cell, columns, text};
use super::plugins_ui::run_named;
use crate::session::Session;
use egui::{RichText, Sense};
use openecraft_api::Plugins;
use openecraft_canvas::{dropped, panel_ui::drop_line};
use openecraft_core::model::standards::{GENERAL, HELD};
use openecraft_core::model::Project;
use openecraft_core::symbols;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::ui_kit;
use openecraft_ui::row_menu;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// How many names a line about a change lists.
const NAMES: usize = 10;

#[derive(Default)]
pub struct StandardsUi {
    pub open: bool,
    /// The kind whose list is shown; empty: the project's list.
    pub kind: String,
    filter: String,
    /// The name typed for a standard to add.
    name: String,
    /// The state of the project (`Prj::generation`) the listing is of.
    listing: Option<(u64, Listing)>,
    /// The master folder the user chose here, for the editor to trust it.
    pub chosen: Option<String>,
    /// The standard whose items the user wants synchronized, for the editor to show the dialog.
    pub sync: Option<String>,
    /// What the last change did, or why it was refused, with the state of the project it left.
    said: Option<(u64, Result<Vec<Said>, String>)>,
}

/// A change of the pane: one command, one undo step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// The standards in front of General for a kind (empty: for the project).
    Order { kind: String, order: Vec<String> },
    /// Takes a kind back to the project's list.
    ProjectList(String),
    /// The master folder of a standard; empty: none.
    Master { standard: String, folder: String },
    /// Whether the newer items of a master folder are taken without asking.
    Follow { standard: String, apply: bool },
    /// Pins an item to a standard; `None` takes the pin back.
    Pin { kind: String, key: String, standard: Option<String> },
}

/// A line about what a change did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub text: String,
    /// It names released pages that are drawn otherwise now.
    pub released: bool,
}

/// A standard of the project.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StandardRow {
    /// How many items it holds, by kind.
    pub items: BTreeMap<&'static str, usize>,
    /// It draws symbols shipped with the program.
    pub symbols: bool,
    pub master: Option<String>,
    /// The newer items of its master folder are taken without asking.
    pub followed: bool,
}

/// The list of a kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KindRow {
    pub kind: &'static str,
    /// The kind has a list of its own.
    pub own: bool,
    /// Its standards, General last.
    pub list: Vec<String>,
}

/// A library item and the standard it is found in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemRow {
    pub kind: &'static str,
    pub key: String,
    /// `None`: a pinned item no standard of the list has.
    pub standard: Option<String>,
    /// The standard it is pinned to.
    pub pin: Option<String>,
    /// The standards of the kind's list that have it, first match first.
    pub found_in: Vec<String>,
}

/// What the pane shows of a project.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    /// The project's list, General last.
    pub order: Vec<String>,
    pub kinds: Vec<KindRow>,
    /// Every standard the project names or holds and the shipped ones, by name.
    pub standards: BTreeMap<String, StandardRow>,
    pub items: Vec<ItemRow>,
}

impl Listing {
    pub fn of(prj: &Project) -> Listing {
        let s = &prj.standards;
        let owned = |list: Vec<&str>| list.into_iter().map(str::to_string).collect::<Vec<_>>();
        let kinds: Vec<KindRow> = HELD.iter().map(|kind| KindRow { kind, own: s.kinds.contains_key(*kind), list: owned(s.list(kind)) }).collect();
        let order = owned(s.list(""));
        let mut names: BTreeSet<String> = kinds.iter().flat_map(|k| k.list.iter().cloned()).chain(order.iter().cloned()).collect();
        names.extend(s.libraries.keys().chain(s.masters.keys()).cloned());
        names.extend(symbols::STANDARDS.iter().filter(|n| symbols::holds(n)).map(|n| n.to_string()));
        let standards = names
            .into_iter()
            .map(|name| {
                let held = prj.shelf(&name).map(|shelf| shelf.keys()).unwrap_or_default();
                let items = held.into_iter().filter(|(_, keys)| !keys.is_empty()).map(|(kind, keys)| (kind, keys.len())).collect();
                let row = StandardRow { items, symbols: symbols::holds(&name), master: s.master(&name).map(str::to_string), followed: s.follows(&name) };
                (name, row)
            })
            .collect();
        Listing { order, kinds, standards, items: items(prj) }
    }

    /// The list of `kind` (empty: the project's), General last.
    pub fn list(&self, kind: &str) -> &[String] {
        self.kinds.iter().find(|k| k.kind == kind).map_or(&self.order, |k| &k.list)
    }

    /// Whether `kind` has a list of its own.
    pub fn own(&self, kind: &str) -> bool {
        self.kinds.iter().any(|k| k.kind == kind && k.own)
    }

    /// The items whose kind, key or standard contains `filter`.
    fn filtered(&self, filter: &str) -> Vec<&ItemRow> {
        let filter = filter.trim().to_lowercase();
        let has = |text: &str| text.to_lowercase().contains(&filter);
        self.items.iter().filter(|r| filter.is_empty() || has(r.kind) || has(&r.key) || r.standard.as_deref().is_some_and(has)).collect()
    }
}

/// Every item the standards hold, then the symbols: those the project holds, those its pages place and the pinned ones.
fn items(prj: &Project) -> Vec<ItemRow> {
    let s = &prj.standards;
    let pin = |kind: &str, key: &str| s.pins.get(kind).and_then(|pins| pins.get(key)).cloned();
    let pinned = |kind: &str| s.pins.get(kind).into_iter().flat_map(|pins| pins.keys().cloned());
    let mut out = Vec::new();
    for (kind, found) in prj.resolved_keys().into_iter().filter(|(kind, _)| *kind != "symbol") {
        let list = s.list(kind);
        let mut keys: BTreeMap<String, Option<String>> = pinned(kind).map(|key| (key, None)).collect();
        keys.extend(found.into_iter().map(|(key, at)| (key, Some(at.standard.to_string()))));
        out.extend(keys.into_iter().map(|(key, standard)| {
            let found_in = list.iter().filter(|n| prj.shelf(n).is_some_and(|shelf| shelf.has(kind, &key))).map(|n| n.to_string()).collect();
            ItemRow { kind, pin: pin(kind, &key), standard, found_in, key }
        }));
    }
    let list = s.list("symbol");
    let mut keys: BTreeSet<String> = prj.pages.iter().flat_map(|p| &p.symbols).map(|s| s.library_key().to_string()).collect();
    keys.extend(prj.shelves().flat_map(|s| s.keys_of("symbol")).map(|k| k.into_owned()));
    keys.extend(pinned("symbol"));
    for key in keys {
        let drawn = symbols::standards_of(&key);
        let at = prj.symbol_standard(&key).map(|r| r.standard);
        let pin = pin("symbol", &key);
        if at.is_none() && pin.is_none() {
            continue;
        }
        let found_in = list.iter().filter(|n| drawn.contains(n) || prj.shelf(n).is_some_and(|s| s.has("symbol", &key))).map(|n| n.to_string()).collect();
        out.push(ItemRow { kind: "symbol", standard: at.map(str::to_string), pin, found_in, key });
    }
    out
}

/// The standards of the project in the title bar, first match first; `None` while General stands alone.
pub fn title_text(prj: &Project) -> Option<String> {
    let list = prj.standards.list("");
    (list.len() > 1).then(|| list.join(" › "))
}

/// The standards of `list` in front of General with `name` moved to the place of `onto` or `after` it; nothing goes
/// behind General. `None` when the order stays.
pub fn moved(list: &[String], name: &str, onto: &str, after: bool) -> Option<Vec<String>> {
    let before: Vec<String> = list.iter().filter(|n| *n != GENERAL).cloned().collect();
    if name == onto || !before.iter().any(|n| n == name) {
        return None;
    }
    let mut order: Vec<String> = before.iter().filter(|n| *n != name).cloned().collect();
    let at = order.iter().position(|n| n == onto).map_or(order.len(), |i| i + usize::from(after));
    order.insert(at, name.to_string());
    (order != before).then_some(order)
}

/// Runs `step` as its command, one undo step; what the change does to the pages and report blocks. A refused one
/// changes nothing.
pub fn run(session: &mut Session, plugins: &Plugins, step: &Step) -> Result<Vec<Said>, String> {
    let answer = match step {
        Step::Order { kind, order } if kind.is_empty() => run_named(session, plugins, "set_standards", json!({ "order": order.join(",") })),
        // An empty order would take the kind back to the project's list.
        Step::Order { kind, order } => {
            let order = if order.is_empty() { GENERAL.to_string() } else { order.join(",") };
            run_named(session, plugins, "set_standards", json!({ "order": order, "kind": kind }))
        }
        Step::ProjectList(kind) => run_named(session, plugins, "set_standards", json!({ "order": "", "kind": kind })),
        Step::Master { standard, folder } => run_named(session, plugins, "set_library_master", json!({ "folder": folder, "standard": standard })),
        Step::Follow { standard, apply } => run_named(session, plugins, "set_library_follow", json!({ "mode": if *apply { "apply" } else { "offer" }, "standard": standard })),
        Step::Pin { kind, key, standard } => run_named(session, plugins, "pin_library_item", json!({ "kind": kind, "key": key, "standard": standard.as_deref().unwrap_or_default() })),
    }?;
    Ok(said(&answer))
}

/// The lines about the items a change draws otherwise (`changed` of the answer of the commands).
fn said(answer: &Value) -> Vec<Said> {
    let names = |v: &Value| {
        let all: Vec<&str> = v.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let shown = all.iter().take(NAMES).copied().collect::<Vec<_>>().join(", ");
        (!all.is_empty()).then(|| if all.len() > NAMES { format!("{shown}, …") } else { shown })
    };
    let mut out = Vec::new();
    for c in answer["changed"].as_array().into_iter().flatten() {
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        let standard = |v: &Value| v.as_str().map_or_else(|| tr("built-in").to_string(), str::to_string);
        let (kind, key, from, to) = (text(&c["kind"]), text(&c["key"]), standard(&c["from"]), standard(&c["to"]));
        let (pages, blocks) = (names(&c["pages"]), names(&c["report_blocks"]));
        if pages.is_none() && blocks.is_none() {
            out.push(Said { text: tr_fmt!("{} {}: {} instead of {}", kind, key, to, from), released: false });
        }
        if let Some(pages) = pages {
            out.push(Said { text: tr_fmt!("{} {}: {} instead of {}, on the pages {}", kind, key, to, from, pages), released: false });
        }
        if let Some(blocks) = blocks {
            out.push(Said { text: tr_fmt!("{} {}: {} instead of {}, in the report blocks {}", kind, key, to, from, blocks), released: false });
        }
        if let Some(released) = names(&c["released"]) {
            out.push(Said { text: tr_fmt!("Released pages drawn otherwise now: {}", released), released: true });
        }
    }
    out
}

/// A standard dragged in the list of a kind.
struct Dragged {
    kind: String,
    name: String,
}

/// Draws the pane and runs what was clicked.
pub fn standards_pane(session: &mut Session, plugins: &Plugins, st: &mut StandardsUi, ui: &mut egui::Ui) {
    let generation = session.prj.generation();
    let old = st.listing.as_ref().is_none_or(|(of, _)| *of != generation);
    // Not while something is dragged: the rows stay under the pointer.
    if old && (st.listing.is_none() || !ui.input(|i| i.pointer.any_down())) {
        st.listing = Some((generation, Listing::of(&session.prj)));
    }
    let Some((made_of, listing)) = st.listing.take() else { return };
    st.said.take_if(|(of, _)| *of != generation);
    let mut step = None;
    list_card(&listing, st, ui, &mut step);
    match &st.said {
        Some((_, Err(e))) => {
            ui.colored_label(crate::style::error(), e);
        }
        Some((_, Ok(lines))) if !lines.is_empty() => {
            egui::ScrollArea::vertical().id_salt("standards_said").max_height(80.0).auto_shrink([false, true]).show(ui, |ui| {
                for line in lines {
                    match line.released {
                        true => ui.colored_label(ui.visuals().warn_fg_color, &line.text),
                        false => ui.weak(&line.text),
                    };
                }
            });
        }
        _ => {}
    }
    ui.add_space(4.0);
    item_list(&listing, &mut st.filter, ui, &mut step);
    st.listing = Some((made_of, listing));
    if let Some(step) = step {
        let done = run(session, plugins, &step);
        if done.is_ok() {
            st.name.clear();
            st.listing = None;
            if let Step::Master { folder, .. } = &step {
                st.chosen = Some(folder.clone()).filter(|f| !f.is_empty());
            }
        }
        st.said = Some((session.prj.generation(), done));
        ui.ctx().request_repaint();
    }
}

/// The list of the chosen kind: its standards with their items and master folders, in the order they are looked in.
fn list_card(listing: &Listing, st: &mut StandardsUi, ui: &mut egui::Ui, step: &mut Option<Step>) {
    ui_kit::toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("List for"));
            let title = |kind: &str| match kind {
                "" => tr("all kinds without a list of their own").to_string(),
                kind if listing.own(kind) => tr_fmt!("{} (own list)", kind),
                kind => kind.to_string(),
            };
            egui::ComboBox::from_id_salt("standards_kind").selected_text(title(&st.kind)).width(260.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut st.kind, String::new(), title(""));
                for k in &listing.kinds {
                    ui.selectable_value(&mut st.kind, k.kind.to_string(), title(k.kind));
                }
            });
            if listing.own(&st.kind) {
                if icons::text_button(ui, Icon::Undo, tr("Use the project's list")).on_hover_text(tr("Removes the list of this kind: its items are looked up in the project's list again")).clicked() {
                    *step = Some(Step::ProjectList(st.kind.clone()));
                }
            } else if !st.kind.is_empty() {
                ui.weak(tr("The project's list; a change here gives the kind a list of its own."));
            }
        });
    });
    let kind = st.kind.clone();
    let list = listing.list(&kind);
    let front: Vec<String> = list.iter().filter(|n| *n != GENERAL).cloned().collect();
    let order = |order: Vec<String>| Some(Step::Order { kind: kind.clone(), order });
    ui_kit::card(ui, |ui| {
        ui.weak(tr("An item is taken from the first standard that has it, down to General. Drag a standard to reorder the list."));
        egui::Grid::new("standards_list").num_columns(4).striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
            for title in [tr("Standard"), tr("Items"), tr("Master library"), ""] {
                ui.label(RichText::new(title).strong());
            }
            ui.end_row();
            for (i, name) in list.iter().enumerate() {
                let menu = row_menu::begin(ui, ("standard", name));
                let general = name == GENERAL;
                let r = ui.add(egui::Button::selectable(false, format!("{}. {}", i + 1, name)).sense(if general { Sense::hover() } else { Sense::click_and_drag() }));
                if !general {
                    r.dnd_set_drag_payload(Dragged { kind: kind.clone(), name: name.clone() });
                }
                if r.dnd_hover_payload::<Dragged>().is_some_and(|d| d.kind == kind && d.name != *name) {
                    let after = drop_line(ui, r.rect);
                    if let Some(d) = dropped::<Dragged>(&r) {
                        if let Some(o) = moved(list, &d.name, name, after) {
                            *step = order(o);
                        }
                    }
                }
                let row = listing.standards.get(name).cloned().unwrap_or_default();
                let count = row.items.values().sum::<usize>();
                let detail = row.items.iter().map(|(kind, n)| format!("{kind}: {n}")).collect::<Vec<_>>().join("\n");
                let text = if row.symbols && !general { tr_fmt!("{} and the shipped symbols", count) } else { count.to_string() };
                let r = ui.label(text);
                if !detail.is_empty() {
                    r.on_hover_text(detail);
                }
                ui.horizontal(|ui| master_cell(name, &row, ui, &mut st.sync, step));
                ui.horizontal(|ui| {
                    if general {
                        ui.weak(tr("always last"));
                        return;
                    }
                    let mut button = |icon, tip, to: Option<Vec<String>>| {
                        if ui.add_enabled_ui(to.is_some(), |ui| icons::button(ui, icon, tip)).inner.clicked() {
                            if let Some(to) = to {
                                *step = order(to);
                            }
                        }
                    };
                    let beside = |j: Option<usize>, after| j.and_then(|j| front.get(j)).and_then(|onto| moved(list, name, onto, after));
                    button(Icon::ChevronUp, tr("Move up"), beside(i.checked_sub(1), false));
                    button(Icon::ChevronDown, tr("Move down"), beside(Some(i + 1), true));
                    button(Icon::Delete, tr("Take out of the list (its items stay)"), Some(front.iter().filter(|n| *n != name).cloned().collect()));
                });
                ui.end_row();
                menu.end(ui);
            }
        });
        ui.horizontal_wrapped(|ui| {
            let mut add = None;
            egui::ComboBox::from_id_salt("standards_add").selected_text(tr("Add a standard")).width(180.0).show_ui(ui, |ui| {
                for name in listing.standards.keys().filter(|n| !list.contains(n)) {
                    if ui.selectable_label(false, name).clicked() {
                        add = Some(name.clone());
                    }
                }
            });
            let field = ui.add(egui::TextEdit::singleline(&mut st.name).hint_text(tr("New standard, e.g. acme")).desired_width(180.0));
            st.name.retain(|c| c != ','); // it separates the standards of the command: one name would add two
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let clicked = ui.add_enabled_ui(!st.name.trim().is_empty(), |ui| icons::button(ui, Icon::Plus, tr("Add"))).inner.clicked();
            if (entered || clicked) && !st.name.trim().is_empty() {
                add = Some(st.name.trim().to_string());
            }
            // A new one goes last, before General: it changes nothing another standard has.
            if let Some(name) = add {
                *step = order(front.iter().cloned().chain([name]).collect());
            }
        });
    });
}

/// The master folder of the standard `name`: chosen, taken away, followed and synchronized from.
fn master_cell(name: &str, row: &StandardRow, ui: &mut egui::Ui, sync: &mut Option<String>, step: &mut Option<Step>) {
    match &row.master {
        Some(folder) => ui.label(folder),
        None => ui.weak("–"),
    };
    let files = openecraft_ui::io::has_file_system();
    if files && icons::button(ui, Icon::FolderOpen, tr("Choose the folder of the master library")).clicked() {
        if let Some(folder) = openecraft_ui::io::pick_folder() {
            *step = Some(Step::Master { standard: name.to_string(), folder });
        }
    }
    if row.master.is_none() {
        return;
    }
    let mut follow = row.followed;
    if ui.checkbox(&mut follow, tr("follow")).on_hover_text(tr("Its newer items are taken without asking when the project is opened; otherwise they are offered")).changed() {
        *step = Some(Step::Follow { standard: name.to_string(), apply: follow });
    }
    if files && icons::button(ui, Icon::Compare, tr("Synchronize with the master library")).clicked() {
        *sync = Some(name.to_string());
    }
    if icons::button(ui, Icon::Delete, tr("Take the master library away (the items stay)")).clicked() {
        *step = Some(Step::Master { standard: name.to_string(), folder: String::new() });
    }
}

/// The items with the standard they come from; the standard's menu pins one or takes its pin back.
fn item_list(listing: &Listing, filter: &mut String, ui: &mut egui::Ui, step: &mut Option<Step>) {
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(filter).hint_text(tr("Filter by kind, key or standard")).desired_width(240.0));
    });
    let rows = listing.filtered(filter);
    if rows.is_empty() {
        ui.weak(tr("(no entries)"));
        return;
    }
    let row_height = ui.spacing().interact_size.y;
    let widths = columns(ui, [150.0, 220.0, 190.0, 200.0], 1);
    ui.push_id("standards_items", |ui| {
        ui.horizontal(|ui| {
            for (title, width) in [tr("Kind"), tr("Key"), tr("Standard"), tr("Found in")].into_iter().zip(widths) {
                text(ui, width, RichText::new(title).strong());
            }
        });
        // Only the rows in view are drawn: a project may have thousands of items.
        egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, row_height, rows.len(), |ui, range| {
            for r in &rows[range] {
                ui.horizontal(|ui| {
                    text(ui, widths[0], r.kind);
                    text(ui, widths[1], &r.key);
                    cell(ui, widths[2], |ui| standard_menu(r, ui, widths[2], step));
                    text(ui, widths[3], r.found_in.join(", "));
                });
            }
        });
    });
}

/// The standard of an item as a menu of the standards it can be pinned to.
fn standard_menu(r: &ItemRow, ui: &mut egui::Ui, width: f32, step: &mut Option<Step>) {
    let shown = standard_text(r);
    if r.pin.is_none() && r.found_in.is_empty() {
        ui.add(egui::Label::new(shown).truncate());
        return;
    }
    let pin = |standard| Some(Step::Pin { kind: r.kind.to_string(), key: r.key.clone(), standard });
    egui::ComboBox::from_id_salt((r.kind, &r.key)).selected_text(shown).width(width - 8.0).truncate().show_ui(ui, |ui| {
        if ui.selectable_label(r.pin.is_none(), tr("First of the list")).clicked() && r.pin.is_some() {
            *step = pin(None);
        }
        for name in &r.found_in {
            let on = r.pin.as_ref() == Some(name);
            if ui.selectable_label(on, tr_fmt!("Pin to {}", name)).clicked() && !on {
                *step = pin(Some(name.clone()));
            }
        }
    });
}

/// The standard an item comes from, as its row shows it.
pub fn standard_text(r: &ItemRow) -> String {
    match (&r.standard, &r.pin) {
        (Some(standard), Some(pin)) if standard == pin => tr_fmt!("{} (pinned)", standard),
        (Some(standard), Some(pin)) => tr_fmt!("{} (pinned to {}, which does not have it)", standard, pin),
        (Some(standard), None) => standard.clone(),
        (None, Some(pin)) => tr_fmt!("none (pinned to {})", pin),
        (None, None) => String::new(),
    }
}

#[cfg(test)]
mod tests;
