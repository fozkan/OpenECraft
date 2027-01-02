//! The list of the Pages pane (roadmap F02.1): a view of pages without levels drawn as a table with the columns of
//! the view, any property of a page. The cells of properties that can be changed are edited in place, one undo step
//! each. Only the cells on screen are read, and those of the column sorted by, once for a state of the project.

use super::navigator::{followed, page_icon, page_menu, page_view, PageAction, PageMarks, PageView, PagesEnv, PagesOut};
use super::properties_ui::key_picker;
use super::windows::{page_step, PageAt, PageStep};
use super::{edit_copy, page_dnd, plug_sides_ui, remote_ui};
use crate::session::Session;
use egui::RichText;
use openecraft_api::params::text;
use openecraft_api::Plugins;
use openecraft_core::forms::{ReportColumn, ViewDef};
use openecraft_core::model::released::Refusal;
use openecraft_core::model::Project;
use openecraft_core::properties::{self, DataType, Object, ObjectClass, OverrideLevel, PropDef};
use openecraft_core::structure::{check_identifier_in, Aspect, Dt};
use openecraft_i18n::{lang, tr, tr_fmt, Lang};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::table::{Column, Sort, Table};
use std::collections::{BTreeSet, HashMap};

#[cfg(test)]
thread_local! {
    /// How many cells were read from the project on this thread.
    static READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The cell typed into.
struct Edit {
    page: u64,
    key: String,
    text: String,
    /// The text it began with.
    before: String,
    /// The field asked for the keyboard.
    focused: bool,
    /// The field was drawn in this frame and has the keyboard.
    drawn: bool,
    /// Given up with Esc.
    dropped: bool,
}

/// What the list of a project window keeps between frames.
#[derive(Default)]
pub struct PageListUi {
    /// The state of the project, the language and the formats the cells are of.
    of: Option<(u64, Lang, Vec<String>)>,
    /// The state of the page list then ([`PageMarks::stamp`]).
    stamp: u64,
    /// The cells read so far, by page id and column.
    cells: HashMap<(u64, usize), String>,
    /// The pages last sorted: by what, as the view gave them and in their order.
    order: Option<(Sort, Vec<usize>, Vec<usize>)>,
    edit: Option<Edit>,
    /// The ids of the pages it was opened for; none: all pages.
    only: Option<BTreeSet<u64>>,
}

impl PageListUi {
    /// Lists only the pages `only`, by id, or all of them.
    pub fn list_only(&mut self, only: Option<BTreeSet<u64>>) {
        self.only = only;
    }

    /// The ids of the pages it is limited to.
    pub fn only(&self) -> Option<&BTreeSet<u64>> {
        self.only.as_ref()
    }

    /// Forgets the cells when the project, the language or the columns changed. A gesture on a page changes the project
    /// in every frame: the list waits for its end, but for the names and descriptions of the pages.
    fn follow(&mut self, session: &Session, def: &ViewDef, stamp: u64) {
        let of = (session.prj.generation(), lang(), def.columns.iter().map(|c| c.format.clone()).collect::<Vec<_>>());
        let waits = |last: &(u64, Lang, Vec<String>)| session.has_open_ops() && self.stamp == stamp && (last.1, &last.2) == (of.1, &of.2);
        if self.of.as_ref().is_some_and(|last| *last == of || waits(last)) {
            return;
        }
        (self.of, self.stamp, self.order) = (Some(of), stamp, None);
        self.cells.clear();
    }

    /// The text of the column `c` of the view at the page `i`.
    fn cell(&mut self, prj: &Project, def: &ViewDef, i: usize, c: usize) -> &str {
        let page = prj.pages[i].id;
        self.cells.entry((page, c)).or_insert_with(|| {
            #[cfg(test)]
            READ.with(|n| n.set(n.get() + 1));
            openecraft_view::object_cell(prj, &Object::Page(page), &def.columns[c].format)
        })
    }

    /// `pages` in the order of `sort`, whose column 0 is that of the icons.
    fn ordered(&mut self, prj: &Project, def: &ViewDef, pages: Vec<usize>, sort: Option<Sort>) -> Vec<usize> {
        let Some((sort, c)) = sort.and_then(|s| Some((s, s.column.checked_sub(1)?))) else { return pages };
        if let Some((_, _, order)) = self.order.as_ref().filter(|(by, of, _)| *by == sort && *of == pages) {
            return order.clone();
        }
        // The cells of all pages are read: formats find the symbols of devices without a walk through the pages.
        let _kept = properties::keep_device_symbols(prj);
        for &i in &pages {
            self.cell(prj, def, i, c);
        }
        let text = |i: usize| self.cells.get(&(prj.pages[i].id, c)).map_or("", String::as_str);
        let mut order = pages.clone();
        order.sort_by(|&a, &b| sort.compare(text(a), text(b)));
        self.order = Some((sort, pages, order.clone()));
        order
    }
}

/// A column as drawn.
struct Shown {
    key: String,
    title: String,
    /// The property its cells change; none: they are read only.
    def: Option<PropDef>,
}

/// The name of a column: its header, without one the name of the property in the language of the moment.
fn title_of(prj: &Project, c: &ReportColumn) -> String {
    let key = c.format.trim();
    if c.header.is_empty() { properties::valid_key(prj, key).map_or_else(|| key.to_string(), |d| d.title_of(key)) } else { text(&c.header).to_string() }
}

/// The property of a page the format `key` names, if the editor may change it at a page.
fn editable(prj: &Project, key: &str) -> Option<PropDef> {
    let at_page = |d: &&PropDef| openecraft_core::schema::applies(d, ObjectClass::Page) && (d.field || d.allows(OverrideLevel::Object));
    properties::valid_key(prj, key).filter(|d| d.editable() && !d.is_list() && !d.setting).filter(at_page).cloned()
}

/// The value the page has of its own, without an inherited one.
fn own_value(prj: &Project, page: u64, key: &str, d: &PropDef) -> String {
    let page = Object::Page(page);
    if d.field { properties::get(prj, &page, key) } else { properties::stored(prj, &page, key).unwrap_or_default().to_string() }
}

/// What a field holds for the value `own`: a line break of a long text is written as `\n`, as in *Edit in table*.
fn field_text(d: &PropDef, own: &str) -> String {
    let text = d.edit_text(own, "");
    if d.ty == DataType::MultiLine { text.replace('\n', "\\n") } else { text }
}

/// The value typed into a field.
fn typed_value(d: &PropDef, typed: &str) -> String {
    let typed = if d.ty == DataType::MultiLine { typed.replace("\\n", "\n") } else { typed.to_string() };
    d.entry_text(&typed, "")
}

/// Gives the page `page` the value `value` of the property `key`, one undo step. The devices of a page move along with
/// its structure, as the page properties offer and `set_page` does. A page that is gone changes nothing.
pub fn set_cell(session: &mut Session, page: u64, key: &str, value: &str) -> Result<(), String> {
    let prj: &Project = &session.prj;
    let Some(i) = prj.pages.iter().position(|p| p.id == page) else { return Ok(()) };
    if prj.pages[i].locked {
        return Err(Refusal::of(prj, [page]).refuse());
    }
    if let Some(aspect) = Aspect::ALL.into_iter().find(|a| key.strip_prefix("page.") == Some(a.key())) {
        let mut structure = Dt::of_page(&prj.pages[i]);
        *structure.get_mut(aspect) = check_identifier_in(&prj.structures.notation, aspect, value)?;
        let at = PageAt::of(prj, i);
        return page_step(session, at, PageStep::Structure(structure, true));
    }
    edit_copy(session, "set_property_value", |prj| openecraft_core::tables::set_property(prj, &Object::Page(page), key, value))
}

/// The menu of the columns (their order, which are shown) and the menu of the properties to add: the columns when the
/// user changed them. At least one stays.
fn columns_menu(ui: &mut egui::Ui, prj: &Project, columns: &[ReportColumn], can: bool, view_only: bool) -> Option<Vec<ReportColumn>> {
    let mut chosen = None;
    let menu = ui.add_enabled_ui(can, |ui| {
        ui.horizontal(|ui| {
            // Stays open while several columns are moved.
            let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
            egui::containers::menu::MenuButton::new(tr("Columns")).config(config).ui(ui, |ui| {
                for (at, c) in columns.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let mut press = |enabled: bool, icon: Icon, label: &str| ui.add_enabled_ui(enabled, |ui| icons::button(ui, icon, label).clicked()).inner;
                        let up = press(at > 0, Icon::ChevronUp, tr("Move up"));
                        let down = press(at + 1 < columns.len(), Icon::ChevronDown, tr("Move down"));
                        let removed = press(columns.len() > 1, Icon::Delete, tr("Remove"));
                        ui.label(title_of(prj, c));
                        if up || down || removed {
                            let mut changed = columns.to_vec();
                            let column = changed.remove(at);
                            if !removed {
                                changed.insert(if up { at - 1 } else { at + 1 }, column);
                            }
                            chosen = Some(changed);
                        }
                    });
                }
            });
            // Without a header: the list shows the name of the property in the language of each user.
            if let Some(key) = key_picker(ui, prj, &[ObjectClass::Page], false, tr("Add property")).filter(|key| columns.iter().all(|c| c.format.trim() != key)) {
                chosen = Some(columns.iter().cloned().chain([ReportColumn { format: key, ..Default::default() }]).collect());
            }
        });
    });
    menu.response.on_disabled_hover_text(if view_only { tr("Read only") } else { tr("The plugin of this command is switched off") });
    chosen
}

/// Why the page `page` is read only here: its project is only viewed, another user has locked it or working sections keep it.
fn shut(env: &PagesEnv<'_>, page: u64) -> Option<String> {
    if env.view_only { Some(tr("Read only").to_string()) } else { env.limits.read_only(page) }
}

/// What the cells drawn in a frame ask for.
struct Asked {
    action: PageAction,
    /// The cell to type into from the next frame on.
    edit: Option<Edit>,
    /// A value chosen: page, property, value.
    set: Option<(u64, String, String)>,
}

/// The rows of the list.
struct Rows<'a> {
    prj: &'a Project,
    view: &'a PageView,
    columns: &'a [Shown],
    /// The page shown.
    page: usize,
    marks: &'a PageMarks,
    env: &'a PagesEnv<'a>,
}

impl Rows<'_> {
    /// Draws the table; the pages in the order shown.
    fn table(&self, ui: &mut egui::Ui, list: &mut PageListUi, asked: &mut Asked) -> Vec<usize> {
        let heads: Vec<Column> = std::iter::once(Column::new("page", "").fixed(44.0)).chain(self.columns.iter().map(|c| Column::new(c.key.clone(), c.title.clone()))).collect();
        let mut table = Table::new(ui, "page_list", &heads);
        let listed = |i: &usize| list.only.as_ref().is_none_or(|only| only.contains(&self.prj.pages[*i].id));
        let pages: Vec<usize> = self.view.tree.rows.iter().map(|&r| self.view.pages[r]).filter(listed).collect();
        let fitted = table.auto_size_column();
        if fitted.is_some() || table.fit_all_requested() {
            // The widths are measured at the first pages, as in Edit in table.
            let sample = |c: usize, list: &mut PageListUi| pages.iter().take(500).map(|&i| list.cell(self.prj, &self.view.def, i, c).replace('\n', " ")).collect::<Vec<_>>();
            if table.fit_all_requested() {
                let texts: Vec<Vec<String>> = (0..heads.len()).map(|at| at.checked_sub(1).map(|c| sample(c, list)).unwrap_or_default()).collect();
                table.fit_all_content(ui, |at| texts[at].iter().map(String::as_str));
            } else if let Some(c) = fitted.and_then(|at| at.checked_sub(1)) {
                let texts = sample(c, list);
                table.fit_content(ui, c + 1, texts.iter().map(String::as_str));
            }
        }
        let mut order = list.ordered(self.prj, &self.view.def, pages, table.sort());
        table.hold_order(ui, &mut order);
        if let Some(at) = order.iter().position(|&i| i == self.page).filter(|_| self.env.scroll) {
            table = table.scroll_to(at);
        }
        table.show(ui, order.len(), |_, _| {}, |_, mut row| {
            let i = order[row.index()];
            let pg = &self.prj.pages[i];
            let shut = shut(self.env, pg.id);
            row.set_selected(i == self.page || self.marks.is_marked(i));
            row.col(|ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Button::new(page_icon(pg.kind)).frame(false));
                    if let Some((mark, color)) = remote_ui::page_lock_mark(&self.env.limits, pg.id) {
                        ui.label(RichText::new(mark).color(color));
                    }
                });
                self.press(ui, (i, 0), &pg.kind.label(), shut.as_deref(), None, asked);
            });
            for c in 0..self.columns.len() {
                row.col(|ui| self.cell(ui, (i, c), shut.as_deref(), list, asked));
            }
        });
        order
    }

    /// The cell of the column `c` at the page `i`; `shut`: why the page is read only here.
    fn cell(&self, ui: &mut egui::Ui, (i, c): (usize, usize), shut: Option<&str>, list: &mut PageListUi, asked: &mut Asked) {
        let (page, column) = (&self.prj.pages[i], &self.columns[c]);
        let def = column.def.as_ref().filter(|_| !page.locked && shut.is_none());
        if let Some(d) = def.filter(|d| matches!(d.ty, DataType::Bool | DataType::Choice)) {
            if let Some(value) = self.choice(ui, page.id, &column.key, d) {
                asked.set = Some((page.id, column.key.clone(), value));
            }
            return;
        }
        if let Some(edit) = list.edit.as_mut().filter(|e| def.is_some() && e.page == page.id && e.key == column.key) {
            let id = egui::Id::unique(("page_list_field", page.id, &column.key));
            let r = ui.add(egui::TextEdit::singleline(&mut edit.text).id(id).desired_width(ui.available_width()));
            if edit.focused {
                edit.drawn = r.has_focus();
                edit.dropped = !edit.drawn && ui.input(|i| i.key_pressed(egui::Key::Escape));
            } else {
                r.request_focus();
                (edit.focused, edit.drawn) = (true, true);
            }
            return;
        }
        let shown = list.cell(self.prj, &self.view.def, i, c);
        ui.add(egui::Label::new(shown.replace('\n', " ")).truncate().selectable(false));
        self.press(ui, (i, c + 1), shown, shut, def.map(|d| (column.key.as_str(), d)), asked);
    }

    /// A value picked from a list: the one chosen when the user changed it (empty: none of its own).
    fn choice(&self, ui: &mut egui::Ui, page: u64, key: &str, d: &PropDef) -> Option<String> {
        let own = own_value(self.prj, page, key, d);
        let options: Vec<(String, String)> = if d.ty == DataType::Bool {
            vec![("true".into(), tr("Yes").into()), ("false".into(), tr("No").into())]
        } else {
            d.choices.iter().map(|c| (c.clone(), d.choice_title(c))).collect()
        };
        let value = properties::get(self.prj, &Object::Page(page), key);
        let shown = RichText::new(options.iter().find(|o| o.0 == value).map_or(value.as_str(), |o| o.1.as_str()));
        let shown = if own.is_empty() { shown.weak() } else { shown };
        let mut v = own.clone();
        egui::ComboBox::from_id_salt(("page_list_choice", page, key)).selected_text(shown).width(ui.available_width()).show_ui(ui, |ui| {
            ui.selectable_value(&mut v, String::new(), "–");
            for (value, title) in &options {
                ui.selectable_value(&mut v, value.clone(), title);
            }
        });
        (v != own).then_some(v)
    }

    /// The mouse on a cell, `at` its page and its place in the row: a click opens the page or marks it, a double click
    /// types into the cell (`edits`: its property) or opens the page properties, a right click opens the menu of the page.
    fn press(&self, ui: &mut egui::Ui, at: (usize, usize), shown: &str, shut: Option<&str>, edits: Option<(&str, &PropDef)>, asked: &mut Asked) {
        let i = at.0;
        let begin = || {
            edits.map(|(key, d)| {
                let page = self.prj.pages[i].id;
                let before = field_text(d, &own_value(self.prj, page, key, d));
                Edit { page, key: key.to_string(), text: before.clone(), before, focused: false, drawn: false, dropped: false }
            })
        };
        let r = ui.interact(ui.max_rect(), egui::Id::unique(("page_list_cell", at)), egui::Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, shown));
        if r.clicked() {
            let m = ui.input(|input| input.modifiers);
            asked.action = if m.shift || m.command { PageAction::Mark(i, m.shift) } else { PageAction::Goto(i) };
        }
        if r.double_clicked() {
            asked.edit = begin();
            if asked.edit.is_none() {
                asked.action = PageAction::Properties(i);
            }
        }
        r.context_menu(|ui| {
            if edits.is_some() {
                if ui.button(tr("Edit")).clicked() {
                    asked.edit = begin();
                    ui.close();
                }
                ui.separator();
            }
            asked.action = std::mem::replace(&mut asked.action, PageAction::None).or(page_menu(ui, self.prj, self.env, self.marks, i));
        });
        let hint = edits.map(|_| tr("Double-click to change the value"));
        let lines: Vec<&str> = [Some(shown), shut, hint].into_iter().flatten().filter(|l| !l.is_empty()).collect();
        if !lines.is_empty() {
            r.on_hover_text(lines.join("\n"));
        }
    }
}

/// How many pages the list was opened for, and the way back to all of them.
fn only_row(ui: &mut egui::Ui, prj: &Project, list: &mut PageListUi) {
    let Some(only) = &list.only else { return };
    let n = prj.pages.iter().filter(|p| only.contains(&p.id)).count();
    ui.horizontal(|ui| {
        ui.label(tr_fmt!("Selected pages: {}", n));
        if ui.button(tr("Show all pages")).clicked() {
            list.only = None;
        }
    });
}

/// The Pages pane with the view `def` drawn as a table ([`super::pane_views::is_page_list`]), the pages marked with
/// `marks` as in the tree.
pub fn page_list_pane(session: &mut Session, plugins: &Plugins, def: ViewDef, marks: &mut PageMarks, list: &mut PageListUi, env: &PagesEnv<'_>, ui: &mut egui::Ui) -> PagesOut {
    let mut out = PagesOut { action: PageAction::None, probe: page_dnd::Probe::off(), painter: ui.painter().clone(), columns: None, error: None };
    only_row(ui, &session.prj, list);
    let can = !env.view_only && plug_sides_ui::can_store(plugins, &session.prj, &def);
    let view = match page_view(session, plugins, def, env) {
        Ok(view) => view,
        Err(e) => {
            ui.weak(e);
            return out;
        }
    };
    list.follow(session, &view.def, env.stamp);
    let prj: &Project = &session.prj;
    let chosen = columns_menu(ui, prj, &view.def.columns, can, env.view_only);
    if let Some(e) = &view.error {
        ui.weak(e.as_str());
    }
    let columns: Vec<Shown> = view.def.columns.iter().map(|c| Shown { key: c.format.trim().to_string(), title: title_of(prj, c), def: editable(prj, c.format.trim()) }).collect();
    let mut asked = Asked { action: PageAction::None, edit: None, set: None };
    let order = Rows { prj, view: &view, columns: &columns, page: session.page, marks, env }.table(ui, list, &mut asked);
    let mut set = asked.set;
    // A field without the keyboard, or scrolled out of the table, is done.
    if let Some(edit) = list.edit.take_if(|e| !std::mem::take(&mut e.drawn)) {
        let open = shut(env, edit.page).is_none() && !edit.dropped && edit.text != edit.before;
        if let Some(d) = editable(prj, &edit.key).filter(|_| open) {
            set = Some((edit.page, edit.key, typed_value(&d, &edit.text)));
        }
    }
    if asked.edit.is_some() {
        list.edit = asked.edit;
        ui.ctx().request_repaint();
    }
    if let Some((page, key, value)) = set {
        out.error = set_cell(session, page, &key, &value).err();
    }
    followed(marks, &asked.action, session.page, env.stamp, &order);
    out.action = asked.action;
    out.columns = chosen.map(|c| (view.def, c));
    out
}

#[cfg(test)]
mod tests;
