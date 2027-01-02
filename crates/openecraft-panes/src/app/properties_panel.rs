//! The property editor (pane and window, F2): the selected symbol in tabs (data,
//! parts, display, properties, connections), the wires, texts and graphics, the common
//! fields of a multiple selection, or the page.

use super::*;
use crate::editor::Tool;
use openecraft_api::Plugins;
use openecraft_core::device_boxes;
use openecraft_core::model::line::ShieldExtent;
use openecraft_core::model::{ConnectionEnd, PinLabel};
use openecraft_core::netlist::{pin_designation, PinRef};
use openecraft_core::parts::PartsDb;
use openecraft_core::symbols::{Anchor, Func};
use openecraft_core::{ops, placements, potentials, properties, wirenum};
use openecraft_ui::ui_kit;
use openecraft_ui::row_menu::{self, Offered};
use super::remote_ui::PageLimits;
use steps::{BoxEdit, Edits, Open, PageRef, Step, SymbolFields, WireFields};

pub mod shared;
pub mod steps;
pub mod terminal_part;

/// Why what is shown is read only, with the lock.
pub fn lock_note(ui: &mut egui::Ui, why: &str) {
    ui.horizontal_wrapped(|ui| {
        icons::show(ui, Icon::Lock, 14.0);
        ui.label(RichText::new(why).color(crate::style::lock()));
    });
}

/// What the Properties pane draws on: the session, the state of the pane and what it reads of the window. Its parts draw
/// on it, one per kind of object; what they need done by the window they collect in `asked`.
pub struct PropertiesState<'a> {
    pub session: &'a mut Session,
    pub plugins: &'a Plugins,
    pub parts_db: &'a PartsDb,
    /// Has the macros of the boxes the project does not keep.
    pub macro_lib: &'a openecraft_core::macros::MacroLibrary,
    pub editor: &'a mut Editor,
    /// The tab of a symbol's properties shown.
    pub tab: &'a mut PropTab,
    /// The property grids of the device and the function.
    pub grids: &'a mut properties_ui::PropertiesUi,
    /// The window of the project in front, for what `grids` keeps of it: all project windows share them.
    pub project: u32,
    /// Ctrl+Tab for the tabs of the pane: whether it goes back. Taken once ([`PropertiesOut::tab_stepped`]).
    pub tab_step: Option<bool>,
    /// The locks of the other users and what working sections keep of the project in front.
    pub limits: PageLimits<'a>,
    /// What working sections keep of the selection (of the page without one): the reason, and whether nothing of it may change.
    pub outside: Option<(String, bool)>,
    /// What new mounting layout pages get (Settings › Mounting layout).
    pub mounting_defaults: &'a openecraft_core::model::MountingDefaults,
    /// What new 3D model view pages get (Settings › Model view).
    pub model_defaults: &'a openecraft_core::model::MountingDefaults,
    /// The page can be edited by this user now.
    pub editable: bool,
    /// The project in front may only be viewed here.
    pub view_only: bool,
    /// The commands for several objects ([`SEVERAL_COMMANDS`]) as they are now, when several are selected.
    pub commands: Vec<super::commands_ui::CommandState>,
    pub asked: PropertiesOut,
}

/// The commands the pane offers for several objects selected.
pub const SEVERAL_COMMANDS: [Cmd; 5] = [Cmd::Rotate, Cmd::Mirror, Cmd::Delete, Cmd::Align, Cmd::Distribute];

/// What the Properties pane asks of the window.
#[derive(Default)]
pub struct PropertiesOut {
    /// The messages to show, in order.
    pub messages: Vec<Message>,
    /// Ctrl+Tab was taken.
    pub tab_stepped: bool,
    /// The properties of the page (its row) open.
    pub page_props: Option<usize>,
    /// The command runs on the selection.
    pub run: Option<Cmd>,
    /// The symbol with the id is shown on the page.
    pub jump: Option<(usize, u64)>,
    /// The dialog to rename the cable with the id opens.
    pub rename_cable: Option<u64>,
    /// The dialog to rename a device opens with the new tag.
    pub rename_device: Option<(String, String)>,
    /// The picker of Replace symbol opens.
    pub replace_symbol: Option<super::replace_symbol::Picker>,
    /// The device is shown in the panel layout.
    pub focus_device: Option<String>,
    pub part: Option<PartAsk>,
    /// Align core labels opens for the cable definition selected.
    pub align_core_labels: bool,
}

impl PropertiesOut {
    pub fn error(&mut self, text: String) {
        self.messages.push(Message { text, level: crate::style::Level::Error, ..Default::default() });
    }
}

/// What the parts of a device ask of the parts window.
#[derive(Debug, PartialEq, Eq)]
pub enum PartAsk {
    /// The part with the number is shown.
    Show(String),
    /// A part is chosen for the device.
    Select(String),
    /// A part is chosen for the device in place of its part with the number.
    Replace(String, String),
    /// A part is chosen for terminals of the strip.
    Terminals(String, crate::parts_ui::TerminalScope),
}

pub fn wire_labels_ui(ui: &mut egui::Ui, labels: &mut Vec<openecraft_core::model::wiring::WireLabel>) {
    use openecraft_core::model::wiring::{WireLabel, WireLabelKind};
    ui.collapsing(tr("Placed wire labels"), |ui| {
        let mut remove = None;
        for (index, label) in labels.iter_mut().enumerate() {
            let menu = row_menu::begin(ui, ("wire label", row_menu::content(label)));
            ui.push_id(index, |ui| {
                ui.horizontal(|ui| {
                    let title = |kind| match kind {
                        WireLabelKind::Core => tr("Core"), WireLabelKind::Cable => tr("Cable"),
                        WireLabelKind::Number => tr("Wire number"), WireLabelKind::Color => tr("Colour"),
                        WireLabelKind::CrossSection => tr("Cross-section"), WireLabelKind::Unknown => tr("Unknown"),
                    };
                    egui::ComboBox::from_id_salt("kind").selected_text(title(label.kind)).show_ui(ui, |ui| {
                        for kind in WireLabelKind::ALL {
                            ui.selectable_value(&mut label.kind, kind, title(kind));
                        }
                    });
                    if ui.button(tr("Delete")).offered(tr("Delete")).clicked() {remove = Some(index);}
                });
                egui::Grid::new("layout").num_columns(2).show(ui, |ui| {
                    ui.label(tr("Position"));
                    ui.add(egui::DragValue::new(&mut label.along).speed(0.01).range(0.0..=1.0).clamp_existing_to_range(false));ui.end_row();
                    ui.label(tr("Offset"));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut label.offset.x).speed(0.1).prefix("X "));
                        ui.add(egui::DragValue::new(&mut label.offset.y).speed(0.1).prefix("Y "));
                    });ui.end_row();
                    ui.label(tr("Size"));
                    ui.add(egui::DragValue::new(&mut label.size).speed(0.1).range(0.5..=100.0).clamp_existing_to_range(false));ui.end_row();
                    ui.label(tr("Angle"));
                    ui.add(egui::DragValue::new(&mut label.angle).speed(1.0));ui.end_row();
                    ui.label(tr("Width"));
                    ui.add(egui::DragValue::new(&mut label.width).speed(0.2).range(0.0..=500.0).clamp_existing_to_range(false).suffix(" mm")).on_hover_text(tr("Box width; the text wraps at it (0: as wide as the text)"));ui.end_row();
                });
            });
            menu.end(ui);
        }
        if let Some(index) = remove {labels.remove(index);}
        if ui.button(tr("Add row")).clicked() {labels.push(WireLabel::default());}
    });
}

/// The button behind the field of a wire number: the next one no connection has.
pub fn next_number_button(ui: &mut egui::Ui, prj: &Project, open: &openecraft_core::netlist::Netlist, number: &mut String) {
    let tip = tr("Next free number: the last digits counted on; for an empty field the first free one of the wire numbering");
    if icons::button(ui, Icon::Next, tip).clicked() {
        *number = wirenum::next_free(prj, open, number);
    }
}

/// The tabs of a symbol's properties.
/// What the Belongs to device field does with the text typed when it loses the focus.
#[derive(Debug, PartialEq, Eq)]
pub enum TagEdit {
    /// Nothing changes: the same tag, Esc, or an empty field.
    Keep,
    /// The function moves to the device with this complete tag.
    Move(String),
}

/// The text `typed` (relative to the page structure `here`) for a function of the device
/// `current`; `cancelled` when Esc ended the input. An empty tag is not applied.
pub fn tag_edit(typed: &str, current: &str, here: &Dt, cancelled: bool) -> TagEdit {
    let typed = typed.trim();
    if cancelled || typed.is_empty() {
        return TagEdit::Keep;
    }
    let tag = here.complete(typed);
    if tag == current { TagEdit::Keep } else { TagEdit::Move(tag) }
}

/// [`tag_edit`] for a text `typed` in the notation `n` of the project. The text as shown
/// keeps the tag, also where reading it back would give another one (a stored tag that
/// holds a sign of the notation).
pub fn typed_tag_edit(n: &openecraft_core::structure::notation::Notation, typed: &str, current: &str, here: &Dt, cancelled: bool) -> TagEdit {
    if typed.trim() == n.show(&here.relative(current)) {
        return TagEdit::Keep;
    }
    tag_edit(&n.read(typed), current, here, cancelled)
}

/// The note below the field while typing: an empty tag (error), or the device the
/// function moves to. `typed` and the note are in the notation `n` of the project.
pub fn tag_note_of(n: &openecraft_core::structure::notation::Notation, typed: &str, current: &str, here: &Dt, idx: &Index) -> Option<(String, bool)> {
    if typed.trim().is_empty() {
        return Some((tr("Enter a device tag – an empty tag is not applied.").to_string(), true));
    }
    match typed_tag_edit(n, typed, current, here, false) {
        TagEdit::Keep => None,
        TagEdit::Move(tag) if idx.devices.contains_key(&tag) => Some((tr_fmt!("Moves this function to the existing device {}", n.show(&tag)), false)),
        TagEdit::Move(tag) => Some((tr_fmt!("Moves this function to the new device {}", n.show(&tag)), false)),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PropTab {
    #[default]
    Device,
    Parts,
    Display,
    Properties,
    Connections,
    /// The PLC box, its structure data and its subdevices (F10.1).
    Plc,
}

impl PropTab {
    pub fn title(self) -> &'static str {
        match self {
            PropTab::Device => tr("Data"),
            PropTab::Parts => tr("Parts"),
            PropTab::Display => tr("Display"),
            PropTab::Properties => tr("Properties"),
            PropTab::Connections => tr("Connections"),
            PropTab::Plc => tr("PLC"),
        }
    }
}

/// Widths of the connection point fields, one per column of the rows of four, for
/// designations `texts` points wide in fields whose frame has `padding` on each side
/// (the button padding, larger in tablet mode). A symbol with one connection point
/// gets a field as wide as the other fields, wider for a longer designation; with
/// several, each column is as wide as its longest designation, from two characters up
/// to `cap`, the width four fields of a row may each take.
pub fn pin_column_widths(texts: &[f32], padding: f32, cap: f32) -> Vec<f32> {
    // The frame on both sides and room for the cursor.
    let fitted = |text: f32| text + 2.0 * padding + 2.0;
    if let [text] = texts {
        return vec![fitted(*text).max(120.0)];
    }
    let narrow = fitted(18.0);
    let mut widths = vec![narrow; texts.len().min(4)];
    for (i, text) in texts.iter().enumerate() {
        widths[i % 4] = widths[i % 4].max(fitted(*text));
    }
    widths.into_iter().map(|width| width.min(cap.max(narrow))).collect()
}

/// The Properties pane: the properties of the selection drawn without writing, then what the user did is written as
/// open edits and named steps (`steps::apply`).
pub fn properties_pane(mut st: PropertiesState<'_>, idx: &Index, ui: &mut egui::Ui) -> PropertiesOut {
    let mut edits = Edits::default();
    st.properties_draw(ui, idx, &mut edits);
    st.take_left_entry(ui, &mut edits);
    let changed_macro = edits.steps.iter().find_map(|s| if let Step::MacroValues { macro_box, .. } = s { Some(*macro_box) } else { None });
    let done = steps::apply(st.session, st.plugins, st.parts_db, edits);
    if let Some(id) = changed_macro.filter(|_| !st.editor.selection.is_empty()) {
        st.reselect_macro(id);
    }
    let mut asked = st.asked;
    asked.messages.extend(done.notices.into_iter().map(|text| Message { text, ..Default::default() }));
    // A refusal that stays while the user drags (a size) is told once, not at every frame.
    let ctx = ui.ctx();
    let told = ui.scope_id().with("properties_error_told");
    let last: Vec<String> = ctx.data(|d| d.get_temp(told)).unwrap_or_default();
    for error in done.errors.iter().filter(|e| !last.contains(e)) {
        asked.error(error.clone());
    }
    ctx.data_mut(|d| d.insert_temp(told, done.errors));
    asked
}

impl PropertiesState<'_> {
    /// Leaves what is gone out of the selection after the macro `id` changed; the macro is selected if nothing is left.
    fn reselect_macro(&mut self, id: u64) {
        let page = &self.session.prj.pages[self.session.page];
        let all = ops::all_ids(page);
        self.editor.selection.retain(|item| all.contains(item));
        if let Some(b) = page.macro_boxes.iter().find(|b| b.id == id).filter(|_| self.editor.selection.is_empty()) {
            self.editor.selection = openecraft_core::macro_boxes::live_items(page, b);
        }
    }

    /// The settings of a mounting layout page: of the dimension or the view selected, else its views and what it writes.
    /// Whether something of the page is selected.
    #[allow(clippy::too_many_lines)]
    fn mounting_properties(&mut self, ui: &mut egui::Ui, pi: usize, opens: &mut Vec<Open>) -> bool {
        use super::mounting_views_ui::{add_view_menu, dimension_card, give_to_dimensions, give_to_views, page_options, view_card, view_list, Ask, PageShows};
        let prj = &self.session.prj;
        let pg = &prj.pages[pi];
        let page = PageRef { index: pi, id: pg.id };
        let before = openecraft_core::render::mounting_views(prj, pi);
        if before.is_empty() && pg.mounting_views.is_empty() {
            return false;
        }
        let mut views = before.clone();
        let mut shows = PageShows::of(pg);
        let selected = self.editor.selected_view(prj, pi);
        let items = self.editor.selected_items(prj, pi);
        let others = items.get(1..).unwrap_or_default();
        if let Some((n, dim)) = self.editor.selected_dimension(prj, pi) {
            ui_kit::card(ui, |ui| {
                match dimension_card(ui, &pg.mounting_defaults, &mut views[n], dim, items.len()) {
                    Some(Ask::Default) => {
                        if let Some(look) = views[n].dim_look_mut(dim) {
                            shows.defaults.take_look(look);
                        }
                    }
                    Some(Ask::All) => give_to_dimensions(&mut views, (n, dim), others, None),
                    Some(_) => {
                        views = self.editor.views_without_selected(prj, pi).unwrap_or_default();
                        self.editor.after_view_deleted();
                    }
                    None if views[n] != before[n] => give_to_dimensions(&mut views, (n, dim), others, Some(&before[n])),
                    None => {}
                }
                if ui.link(tr("Settings of the view")).clicked() {
                    self.editor.select_view(Some((pg.id, n)));
                }
            });
        } else if let Some(n) = selected {
            ui_kit::card(ui, |ui| {
                match view_card(ui, prj, pg, &mut views, n, items.len()) {
                    Some(Ask::Delete) => {
                        views = self.editor.views_without_selected(prj, pi).unwrap_or_default();
                        self.editor.after_view_deleted();
                    }
                    Some(Ask::All) => give_to_views(prj, pg, &mut views, n, others, None),
                    Some(Ask::Default) => {
                        shows.defaults.take_view(&mut views[n]);
                        // The gaps belong to the whole group.
                        for i in openecraft_core::model::FaceView::group(&views, n) {
                            views[i].gaps = views[n].gaps;
                        }
                    }
                    Some(Ask::Dimension(dim)) => self.editor.select_view_items(pg.id, &[(n, Some(dim))]),
                    None if views[n] != before[n] => give_to_views(prj, pg, &mut views, n, others, Some(&before[n])),
                    None => {}
                }
                if !others.is_empty() {
                    return;
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.selectable_label(self.editor.measures_view(), tr("Add dimension")).clicked() {
                        self.editor.measure_view(prj, pi);
                    }
                    let tips = [tr("Draw a rectangle: this part is added as a new, larger view"), tr("Draw a rectangle: the view shows only this part of the face")];
                    for ((detail, text), tip) in [(true, tr("Add detail view")), (false, tr("Crop view"))].into_iter().zip(tips) {
                        if ui.selectable_label(self.editor.picks_region() == Some(detail), text).on_hover_text(tip).clicked() {
                            self.editor.pick_region(prj, pi, detail);
                        }
                    }
                });
            });
        } else {
            ui_kit::card(ui, |ui| {
                ui_kit::fold_group(ui, "mountviewlist", tr("Views"), &views.len().to_string(), false, true, |ui| {
                    if let Some(n) = view_list(ui, prj, pg, &mut views) {
                        self.editor.select_view(Some((pg.id, n)));
                    }
                    if let Some((id, face, door_inside)) = ui.menu_button(tr("Add view"), |ui| add_view_menu(ui, prj, pg.kind)).inner.flatten() {
                        if let Some(e) = prj.layout.enclosures.iter().find(|e| e.id == id) {
                            let mut next = openecraft_core::render::next_face_view(prj, pg.kind, &views, e, face);
                            next.door_inside = door_inside;
                            openecraft_core::render::face_views::add(prj, pg.kind, &pg.mounting_defaults, &mut views, next);
                            self.editor.select_view(Some((pg.id, views.len() - 1)));
                        }
                    }
                });
                page_options(ui, &mut shows, self.mounting_defaults);
            });
            ui.add_space(6.0);
        }
        if shows.defaults.gaps != pg.mounting_defaults.gaps && !pg.mounting_views.is_empty() {
            openecraft_core::render::face_views::arrange_all(prj, pg.kind, &shows.defaults, &mut views);
        }
        if shows != PageShows::of(pg) {
            let views = (views != before).then_some(views);
            opens.push(Open::MountingPage { page, shows: Box::new(shows), views });
        } else if views != before {
            opens.push(Open::MountingViews { page, views });
        }
        selected.is_some()
    }

    /// The settings of a 3D model view page: of the dimension or the view selected, else its views and what it writes.
    /// Whether something of the page is selected.
    #[allow(clippy::too_many_lines)]
    fn model_properties(&mut self, ui: &mut egui::Ui, pi: usize, opens: &mut Vec<Open>) -> bool {
        use super::model_views_ui::{add_view_menu, dimension_card, give_to_dimensions, give_to_views, page_options, view_card, view_list};
        use super::mounting_views_ui::{Ask, PageShows};
        let prj = &self.session.prj;
        let pg = &prj.pages[pi];
        let page = PageRef { index: pi, id: pg.id };
        let before = openecraft_core::render::model_views::model_views(prj, pi);
        if before.is_empty() && pg.model.placed.is_empty() {
            return false;
        }
        let mut views = before.clone();
        let mut shows = PageShows::of_model(pg);
        let selected = self.editor.selected_view(prj, pi);
        let items = self.editor.selected_items(prj, pi);
        let others = items.get(1..).unwrap_or_default();
        if let Some((n, dim)) = self.editor.selected_dimension(prj, pi) {
            ui_kit::card(ui, |ui| {
                match dimension_card(ui, &pg.model.defaults, &mut views[n], dim, items.len()) {
                    Some(Ask::Default) => {
                        if let Some(look) = views[n].dim_look_mut(dim) {
                            shows.defaults.take_look(look);
                        }
                    }
                    Some(Ask::All) => give_to_dimensions(&mut views, (n, dim), others, None),
                    Some(_) => {
                        views = self.editor.model_views_without_selected(prj, pi).unwrap_or_default();
                        self.editor.after_view_deleted();
                    }
                    None if views[n] != before[n] => give_to_dimensions(&mut views, (n, dim), others, Some(&before[n])),
                    None => {}
                }
                if ui.link(tr("Settings of the view")).clicked() {
                    self.editor.select_view(Some((pg.id, n)));
                }
            });
        } else if let Some(n) = selected {
            ui_kit::card(ui, |ui| {
                match view_card(ui, prj, pg, &mut views, n, items.len()) {
                    Some(Ask::Delete) => {
                        views = self.editor.model_views_without_selected(prj, pi).unwrap_or_default();
                        self.editor.after_view_deleted();
                    }
                    Some(Ask::All) => give_to_views(prj, pg, &mut views, n, others, None),
                    Some(Ask::Default) => {
                        shows.defaults.take_model_view(&mut views[n]);
                        for i in openecraft_core::model::ViewPlace::group(&views, n) {
                            views[i].gaps = views[n].gaps;
                        }
                    }
                    Some(Ask::Dimension(dim)) => self.editor.select_view_items(pg.id, &[(n, Some(dim))]),
                    None if views[n] != before[n] => give_to_views(prj, pg, &mut views, n, others, Some(&before[n])),
                    None => {}
                }
                if !others.is_empty() {
                    return;
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.selectable_label(self.editor.measures_view(), tr("Add dimension")).clicked() {
                        self.editor.measure_view(prj, pi);
                    }
                    let tips = [tr("Draw a rectangle: this part is added as a new, larger view"), tr("Draw a rectangle: the view shows only this part of the model")];
                    for ((detail, text), tip) in [(true, tr("Add detail view")), (false, tr("Crop view"))].into_iter().zip(tips) {
                        if ui.selectable_label(self.editor.picks_region() == Some(detail), text).on_hover_text(tip).clicked() {
                            self.editor.pick_region(prj, pi, detail);
                        }
                    }
                });
            });
        } else {
            ui_kit::card(ui, |ui| {
                ui_kit::fold_group(ui, "modelviewlist", tr("Views"), &views.len().to_string(), false, true, |ui| {
                    if let Some(n) = view_list(ui, prj, pg, &mut views) {
                        self.editor.select_view(Some((pg.id, n)));
                    }
                    if let Some((id, dir, doors)) = ui.menu_button(tr("Add view"), |ui| add_view_menu(ui, prj, pg.kind)).inner.flatten() {
                        if let Some(e) = prj.layout.enclosures.iter().find(|e| e.id == id) {
                            let mut next = openecraft_core::render::model_views::next_model_view(prj, pg.kind, &views, e, dir);
                            next.doors = doors;
                            openecraft_core::render::model_views::add(prj, pg.kind, &pg.model.defaults, &mut views, next);
                            self.editor.select_view(Some((pg.id, views.len() - 1)));
                        }
                    }
                });
                page_options(ui, &mut shows, self.model_defaults);
            });
            ui.add_space(6.0);
        }
        if shows.defaults.gaps != pg.model.defaults.gaps && !pg.model.placed.is_empty() {
            openecraft_core::render::model_views::arrange_all(prj, pg.kind, &shows.defaults, &mut views);
        }
        if shows != PageShows::of_model(pg) {
            let views = (views != before).then_some(views);
            opens.push(Open::ModelPage { page, shows: Box::new(shows), views });
        } else if views != before {
            opens.push(Open::ModelViews { page, views });
        }
        selected.is_some()
    }

    #[allow(clippy::too_many_lines)]
    fn properties_draw(&mut self, ui: &mut egui::Ui, idx: &Index, out: &mut Edits) {
        // The pane's tab and the window are titled Properties already.
        let sel: Vec<u64> = self.editor.selection.iter().copied().collect();
        let pi = self.session.page;
        // On a page working sections keep, some of the selection may still change: then the reason stands there alone.
        let read_only = if self.session.prj.pages[pi].locked {
            Some((tr("Released page – read only").to_string(), true))
        } else {
            super::remote_ui::page_holder(&self.session.prj, self.limits.shared, pi).map(|user| (tr_fmt!("Locked by {} – read only", user), true)).or_else(|| self.outside.clone())
        };
        if let Some((text, nothing)) = read_only {
            lock_note(ui, &text);
            if nothing {
                ui.disable();
            }
        }
        if let Some((b, m)) = super::macro_values_ui::placed_macro(&self.session.prj, self.macro_lib, pi, &self.editor.selection) {
            if let Some(values) = super::macro_values_ui::values_card(ui, &self.session.prj, self.session.prj.generation(), b, m) {
                out.steps.push(Step::MacroValues { macro_box: b.id, values, library: super::macro_values_ui::to_hand(&self.session.prj, b, m) });
            }
            ui.add_space(6.0);
        }
        if sel.is_empty() {
            let pg = &self.session.prj.pages[pi];
            let page_name = self.session.prj.page_full_name(pg);
            let page_kind = pg.kind.label();
            let mut description = pg.description.clone();
            let mut open_page_props = false;
            ui_kit::identity_header(ui, Icon::SchematicPage, &page_name, &page_kind, None, |_| {});
            ui.add_space(6.0);
            ui_kit::card(ui, |ui| {
                ui_kit::fold_group(ui, "pagegeneral", tr("General"), &pg.description, false, true, |ui| {
                    ui.label(tr("Description"));
                    let r = ui.add(egui::TextEdit::singleline(&mut description).desired_width(ui.available_width()));
                    if let Some((text, chosen)) = super::languages_ui::suggestion_popup(&r, &self.session.prj, &description) {
                        out.steps.push(Step::Suggestion { text: Open::PageDescription { page: PageRef { index: pi, id: pg.id }, text }, chosen });
                    }
                    if ui.link(tr("Structure (function / location)…")).on_hover_text(tr("Page properties")).clicked() {
                        open_page_props = true;
                    }
                });
            });
            if description != pg.description {
                out.opens.push(Open::PageDescription { page: PageRef { index: pi, id: pg.id }, text: description });
            }
            if open_page_props {
                self.asked.page_props = Some(pi);
            }
            ui.add_space(6.0);
            let kind = pg.kind;
            if matches!(kind, PageKind::Mounting(_)) && self.editor.selection.is_empty() && self.mounting_properties(ui, pi, &mut out.opens) {
                return;
            }
            if matches!(kind, PageKind::Model(_)) && self.editor.selection.is_empty() && self.model_properties(ui, pi, &mut out.opens) {
                return;
            }
            if matches!(self.editor.tool, Tool::Junction(_)) {
                ui_kit::card(ui, |ui| self.junction_tool_properties(ui));
                ui.add_space(6.0);
            } else if self.editor.places_point() {
                ui_kit::card(ui, |ui| self.point_tool_properties(ui));
                ui.add_space(6.0);
            }
            ui.weak(self.editor.hint());
            return;
        }
        if sel.len() > 1 {
            ui_kit::card(ui, |ui| {
                ui_kit::card_header(ui, &tr_fmt!("{} objects selected", sel.len()));
                ui.horizontal_wrapped(|ui| {
                    for state in &self.commands {
                        let c = state.cmd;
                        if crate::commands::def(c).kind == crate::commands::Kind::Menu {
                            let r = icons::button(ui, crate::commands::def(c).icon, tr(crate::commands::def(c).title));
                            egui::Popup::menu(&r).show(|ui| {
                                if crate::commands::changes_page(c) && !self.editable {
                                    ui.weak(tr("The page is read only"));
                                } else if let Some(e) = super::arrange_ui::arrange_menu(self.session, self.plugins, &self.editor.selection, c, ui) {
                                    self.asked.error(e);
                                }
                            });
                        } else if super::commands_ui::command_icon(ui, &self.editor.shortcuts, state) {
                            self.asked.run = Some(c);
                        }
                    }
                });
            });
            ui.add_space(6.0);
            let shown = self.several_properties(ui, pi, out);
            if let Some((strip, ids)) = terminal_part::terminals_of(&self.session.prj, pi, &shown).filter(|(_, ids)| ids.len() == shown.len()) {
                let prj = &self.session.prj;
                let held = prj.pages[pi].symbols.iter().filter(|s| shown.contains(&s.id)).find_map(|s| function_held(prj, &self.limits, pi, s));
                ui.add_space(6.0);
                self.terminal_part_card(ui, &strip, &ids, held.as_deref(), out);
            }
            let prj = &self.session.prj;
            let is_interruption = |s: &SymbolInst| prj.symbol(&s.sym).is_some_and(|d| d.func == Func::Interruption);
            let interruptions: Vec<usize> = prj.pages[pi].symbols.iter().enumerate().filter(|(_, s)| shown.contains(&s.id) && is_interruption(s)).map(|(i, _)| i).collect();
            // What only interruption points have is shown for them alone.
            if !interruptions.is_empty() && interruptions.len() == shown.len() {
                ui_kit::card(ui, |ui| {
                    if let Some(step) = super::drawing_ui::interruption_direction(ui, &self.session.prj, self.plugins, pi, &interruptions) {
                        self.drawing_steps(vec![step]);
                    }
                    if interruptions.len() > 1 {
                        self.interruption_names(ui, pi, &interruptions);
                    }
                    self.interruption_texts(ui, pi, &interruptions);
                });
            }
            // Last: the lists are long, and the buttons above stay in sight.
            self.shared_cards(ui, pi, &shown, out);
            return;
        }
        let id = sel[0];
        let page = &self.session.prj.pages[pi];
        if let Some(si) = page.symbols.iter().position(|s| s.id == id) {
            self.symbol_properties(ui, idx, pi, si, out);
        } else if self.session.analysis.open.net_of_wire(id).is_some_and(|n| n.fluid && !n.mixed) && page.wires.iter().any(|w| w.id == id) {
            super::process_ui::hose_properties(self.session, ui, id);
        } else if let Some(wi) = page.wires.iter().position(|w| w.id == id) {
            self.wire_properties(ui, pi, wi, id, out);
        } else {
            self.graphic_properties(ui, id);
        }
    }

    /// The tab bar of a symbol's properties; returns the tab shown.
    fn props_tab_bar(&mut self, ui: &mut egui::Ui, device: bool, pins: bool, display: bool, plc: bool) -> PropTab {
        let tabs: Vec<PropTab> = [
            (PropTab::Device, true),
            (PropTab::Parts, device),
            (PropTab::Display, display),
            (PropTab::Properties, true),
            (PropTab::Connections, pins || device),
            (PropTab::Plc, plc),
        ]
        .into_iter()
        .filter(|(_, on)| *on)
        .map(|(t, _)| t)
        .collect();
        if !tabs.contains(self.tab) {
            *self.tab = PropTab::Device;
        }
        if let Some(back) = self.tab_step.take() {
            self.asked.tab_stepped = true;
            *self.tab = openecraft_ui::tabs::cycle(&tabs, *self.tab, back);
        }
        let pairs: Vec<(PropTab, &str)> = tabs.iter().map(|&t| (t, t.title())).collect();
        ui_kit::segmented_tabs(ui, "prop_tabs", &pairs, self.tab);
        ui.add_space(6.0);
        *self.tab
    }

    /// Outline of a device box; its connection points are placed with the tool.
    fn device_box_fields(&mut self, ui: &mut egui::Ui, pi: usize, s: &SymbolInst, points: usize, out: &mut Edits) {
        use openecraft_core::model::DeviceBoxRole as Role;
        let Some(r) = device_boxes::rect(&self.session.prj, s) else { return };
        let page = PageRef::of(&self.session.prj, pi);
        let (mut w, mut h) = (r.width(), r.height());
        let title = |role| match role {
            Role::Device => tr("Device"),
            Role::Extension => tr("Extension"),
            Role::View => tr("Pin view"),
        };
        let mut role = s.box_role;
        let mut device = None;
        let tags: Vec<String> = if role.is_device() { Vec::new() } else { self.session.prj.all_tags().into_iter().filter(|t| *t != s.tag).collect() };
        let here = openecraft_core::structure::scope(&self.session.prj.pages[pi], s.pos);
        let notation = self.session.prj.structures.notation.clone();
        ui_kit::hairline(ui);
        egui::Grid::new("devbox").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label(tr("Width"));
            ui.add(egui::DragValue::new(&mut w).speed(1.0).range(4.0..=2000.0).clamp_existing_to_range(false).suffix(" mm"));
            ui.end_row();
            ui.label(tr("Height"));
            ui.add(egui::DragValue::new(&mut h).speed(1.0).range(4.0..=2000.0).clamp_existing_to_range(false).suffix(" mm"));
            ui.end_row();
            ui.label(tr("Connection points"));
            ui.label(points.to_string());
            ui.end_row();
            ui.label(tr("Role")).on_hover_text(tr("Device: the box is the device. Extension: more connection points of a device placed elsewhere. Pin view: shows connection points the device already has; wires drawn here connect to them"));
            egui::ComboBox::from_id_salt(("devbox_role", s.id)).selected_text(title(role)).show_ui(ui, |ui| {
                for option in [Role::Device, Role::Extension, Role::View] {
                    ui.selectable_value(&mut role, option, title(option));
                }
            });
            ui.end_row();
            if !s.box_role.is_device() {
                ui.label(tr("Device"));
                egui::ComboBox::from_id_salt(("devbox_device", s.id)).selected_text(notation.show(&here.relative(&s.tag))).show_ui(ui, |ui| {
                    for tag in &tags {
                        if ui.selectable_label(false, notation.show(&here.relative(tag))).clicked() {
                            device = Some(tag.clone());
                        }
                    }
                });
                ui.end_row();
            }
        });
        let mut scaled = s.scale_texts;
        if ui.checkbox(&mut scaled, tr("Texts in the page scale")).on_hover_text(tr("On schematic pages the texts of the box are drawn in the scale of the page: at 1 : 2 half as large. On other pages they keep their size")).changed() {
            out.opens.push(Open::DeviceBox { page, id: s.id, edit: BoxEdit::ScaleTexts(scaled) });
        }
        if let Some(outer) = device_boxes::outer_box(&self.session.prj, &self.session.prj.pages[pi], s.id).filter(|_| s.box_role.is_device()) {
            let mut nested = device_boxes::nested_in(&s.tag, &outer.tag);
            let label = tr_fmt!("Nested in {}", notation.show(&here.relative(&outer.tag)));
            if ui.checkbox(&mut nested, label).on_hover_text(tr("Puts the device tag of the box around it before its own, or takes it away again; the device is renamed everywhere")).changed() {
                out.opens.push(Open::DeviceBox { page, id: s.id, edit: BoxEdit::Nested(nested) });
            }
        }
        if role != s.box_role {
            out.opens.push(Open::DeviceBox { page, id: s.id, edit: BoxEdit::Role(role) });
        }
        if let Some(tag) = device {
            out.opens.push(Open::DeviceBox { page, id: s.id, edit: BoxEdit::Tag(tag) });
        }
        if s.box_role == Role::View {
            let prj = &self.session.prj;
            let all = device_boxes::device_pins(prj, &s.tag);
            let shown = device_boxes::shown_pins(prj, &prj.pages[pi], s.id);
            let mut wanted = shown.clone();
            ui.label(tr("Connection points shown"));
            if all.is_empty() {
                ui.weak(tr("The device has no connection points to show"));
            }
            ui.horizontal_wrapped(|ui| {
                for pin in &all {
                    let mut on = shown.contains(pin);
                    if ui.checkbox(&mut on, pin).changed() {
                        wanted.retain(|d| d != pin);
                        if on {
                            wanted.push(pin.clone());
                        }
                    }
                }
            });
            if wanted != shown {
                out.opens.push(Open::DeviceBox { page, id: s.id, edit: BoxEdit::Pins(wanted) });
            }
        }
        if (w - r.width()).abs() > 0.01 || (h - r.height()).abs() > 0.01 {
            let to = openecraft_core::geom::R::from_points(r.min, r.min + openecraft_core::geom::p(w, h));
            out.opens.push(Open::DeviceBox { page, id: s.id, edit: BoxEdit::Resize(to) });
        }
        if icons::text_button(ui, Icon::DeviceConnection, tr("Place connection points"))
            .on_hover_text(tr("Click on the outline of the box: each point is a connection of its device, numbered on"))
            .clicked()
        {
            self.editor.set_tool(Tool::Place(openecraft_core::symbols::DEVICE_POINT));
        }
    }

    /// The device box a connection point belongs to and the place of its designation.
    fn device_point_fields(&mut self, ui: &mut egui::Ui, pi: usize, edited: &mut SymbolInst, out: &mut Edits) {
        let s = &edited.clone();
        let prj = &self.session.prj;
        let page = &prj.pages[pi];
        let boxes = device_boxes::boxes(page);
        let current = device_boxes::box_of(prj, page, s).or_else(|| boxes.iter().find(|b| !s.tag.is_empty() && b.1 == s.tag).map(|b| b.0));
        let here = Dt::of_page(page);
        let name = |tag: &str, text: &str| {
            let tag = prj.structures.notation.show(&here.relative(tag));
            match text.lines().next().filter(|t| !t.is_empty()) {
                Some(t) => format!("{tag}  {t}"),
                None => tag,
            }
        };
        let (auto_at, auto_anchor) = prj.symbol(&s.sym).map(|def| {
            let (q, a, _) = openecraft_core::render::pin_label_at(&def, &SymbolInst { pin_label: None, ..s.clone() }, 0);
            // Where it stands now: a shift of the arrangement is added to the one placed by hand too.
            let arranged = s.pin_text.as_ref().is_some_and(|t| t.offset != Default::default());
            let [x, y] = if arranged { [0.0; 2] } else { openecraft_core::settings::pin_label_placing(prj, pi).offset };
            (q - s.pos + openecraft_core::geom::p(x, y), a)
        }).unwrap_or((openecraft_core::geom::P::default(), Anchor::Left));
        let mut chosen = None;
        let mut label = s.pin_label;
        ui_kit::hairline(ui);
        egui::Grid::new("devpoint").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label(tr("Device box")).on_hover_text(tr("The device box whose device this point is a connection of; placed on a box, the point takes its device"));
            let shown = current.and_then(|id| boxes.iter().find(|b| b.0 == id)).map(|b| name(&b.1, &b.2)).unwrap_or_else(|| tr("(none)").to_string());
            egui::ComboBox::from_id_salt(("devpoint_box", s.id)).selected_text(shown).show_ui(ui, |ui| {
                for (id, tag, text) in boxes.iter().filter(|b| !b.1.is_empty()) {
                    if ui.selectable_label(Some(*id) == current, name(tag, text)).clicked() {
                        chosen = Some(*id);
                    }
                }
            });
            ui.end_row();
            ui.label(tr("Designation"));
            ui.horizontal(|ui| {
                let mut placed = label.is_some();
                if ui.checkbox(&mut placed, tr("Placed by hand")).on_hover_text(tr("Drag the designation of the selected point to place it")).changed() {
                    label = placed.then_some(PinLabel { offset: auto_at, anchor: auto_anchor });
                }
                if let Some(l) = &mut label {
                    for (a, text) in [(Anchor::Left, tr("Left")), (Anchor::Center, tr("Centre")), (Anchor::Right, tr("Right"))] {
                        ui.selectable_value(&mut l.anchor, a, text);
                    }
                }
            });
            ui.end_row();
        });
        if let Some(b) = chosen {
            out.opens.push(Open::PointBox { page: PageRef::of(&self.session.prj, pi), id: s.id, device_box: b });
        }
        // Written with the other fields of the symbol.
        edited.pin_label = label;
    }

    /// Of a further placement: where its function is drawn, as a link to it.
    fn placement_of(&mut self, ui: &mut egui::Ui, s: &SymbolInst) {
        if !s.is_placement() {
            return;
        }
        let Some((page, function)) = self.session.prj.function_place(s).map(|(page, f)| (page, f.id)) else {
            match placements::link_fault(&self.session.prj, s) {
                // Nothing is wrong: the function is hidden with its option or left out with its page.
                Some(fault @ placements::Fault::Away) => ui.weak(fault.message(&s.tag)),
                Some(fault) => ui.colored_label(crate::style::warning(), fault.message(&s.tag)),
                None => return,
            };
            return;
        };
        let name = self.session.prj.page_full_name(&self.session.prj.pages[page]);
        if ui.link(tr_fmt!("Further placement of the function on page {}", name)).on_hover_text(tr("Its label, function text and properties are those of the function; editing them here changes the function.")).clicked() {
            self.asked.jump = Some((page, function));
        }
    }

    #[allow(clippy::too_many_lines)]
    pub fn symbol_properties(&mut self, ui: &mut egui::Ui, idx: &Index, pi: usize, si: usize, out: &mut Edits) {
        let s = self.session.prj.pages[pi].symbols[si].clone();
        let Some(def) = self.session.prj.symbol(&s.sym) else {
            ui.label(tr_fmt!("Unknown symbol {}", s.sym));
            return;
        };
        let page = &self.session.prj.pages[pi];
        let here = openecraft_core::structure::scope(page, s.pos);
        let sym_icon = if device_boxes::is_box(&s) {
            Icon::DeviceBox
        } else {
            match def.func {
                Func::Terminal => Icon::Terminal,
                Func::Plug(_) => Icon::Plug,
                Func::Plc => Icon::Plc,
                Func::Potential => Icon::Potential,
                Func::Interruption => Icon::Interruption,
                Func::Connection => Icon::DeviceConnection,
                _ => Icon::Symbol,
            }
        };
        let pos_text = tr_fmt!("{} / {} mm  (column {})", format!("{:.0}", s.pos.x), format!("{:.0}", s.pos.y), openecraft_core::frame::column_of(&self.session.prj, pi, s.pos));
        // The item id names the symbol in the commands of the plugins and on the command line.
        let pos_text = format!("{pos_text}\n{}", tr_fmt!("Id {}", s.id));
        let tag_chip = (!s.tag.is_empty()).then(|| self.session.prj.structures.notation.show(&here.relative(&s.tag)));
        let can_replace = !self.view_only && self.editable && self.plugins.command("update_symbol").is_some() && !super::replace_symbol::targets(&self.session.prj, pi, &[s.id].into()).is_empty();
        let replace = ui_kit::identity_header(ui, sym_icon, tr(def.name), &pos_text, tag_chip.as_deref(), |ui| {
            can_replace && icons::button(ui, Icon::ReplaceSymbol, tr("Replace symbol…")).clicked()
        });
        if replace {
            match super::replace_symbol::Picker::new(&self.session.prj, pi, &[s.id].into()) {
                Ok(picker) => self.asked.replace_symbol = Some(picker),
                Err(e) => self.asked.error(e),
            }
        }
        // Which symbol it is: the key tells a copy in the project (`user:…`) from the built-in one of the same name.
        ui.weak(tr_fmt!("Symbol: {}", openecraft_core::symlib::library_key(&s.sym)));
        ui.add_space(6.0);
        let shield_point = s.is_shield_point();
        let device = def.func.has_tag() && !s.tag.is_empty() && !shield_point;
        let intr = def.func == Func::Interruption;
        let plc = device && openecraft_core::plc_hw::is_plc_device(&self.session.prj, &s.tag);
        // Also where the symbol draws its tag as part of its picture or has none: properties are placed at it all the same.
        let placing = def.func.has_tag() || def.func == Func::Potential;
        let tab = self.props_tab_bar(ui, device, !def.pins.is_empty(), placing || intr, plc);
        let page_id = PageRef::of(&self.session.prj, pi);
        let mut edited = s.clone();
        // The label and the text of a further placement are those of its function.
        let fields_before = SymbolFields::shown(&self.session.prj, &s);
        edited.label.clone_from(&fields_before.label);
        edited.function_text.clone_from(&fields_before.function_text);
        self.placement_of(ui, &s);
        // A further placement has the tag of its function; one whose link does not hold can be given it.
        let linked = self.session.prj.function_place(&s).is_some();
        let held = function_held(&self.session.prj, &self.limits, pi, &s);
        let why = held.clone().unwrap_or_default();
        let mut scale = None;
        // Terminals: the level of the symbol (that of the strip where it has none).
        // Not for a terminal outside the schematic: it has no level.
        let level_now = (def.func == Func::Terminal)
            .then(|| openecraft_core::strips::terminals(&self.session.prj, &s.tag).into_iter().find(|t| t.id == s.id).map(|t| t.level))
            .flatten();
        let mut level_set: Option<u8> = None;
        let mut direction = None;
        let mut typed: Option<String> = None;
        // A number left typed for another symbol goes to it first, not lost.
        if let Some((id, text)) = super::engineering::pending_number(ui, egui::Id::unique("terminal_number"), |id| id == s.id) {
            let at = self.session.prj.pages.iter().enumerate().find_map(|(i, p)| p.symbols.iter().find(|x| x.id == id).map(|x| (i, x.tag.clone())));
            if let Some((i, tag)) = at {
                out.opens.push(Open::TerminalKey { page: PageRef::of(&self.session.prj, i), symbol: id, tag, key: text });
            }
        }
        // The structure in effect where the symbol is: the page's or a structure box's.
        let page = &self.session.prj.pages[pi];
        let sources: Vec<(String, String)> = openecraft_core::structure::sources(page, s.pos, &s.tag)
            .into_iter()
            .map(|(a, v, src)| {
                let from = match src {
                    openecraft_core::structure::Source::Page => tr("inherited from the page").to_string(),
                    openecraft_core::structure::Source::Box(id) => {
                        let ids = page.structure_boxes.iter().find(|b| b.id == id).map(|b| b.identifiers()).unwrap_or_default();
                        tr_fmt!("inherited from structure box {}", ids)
                    }
                    openecraft_core::structure::Source::Region(id) => {
                        let name = page.regions.iter().find(|r| r.id == id).map(|r| openecraft_core::structure_boxes::region_name(page, r)).unwrap_or_default();
                        tr_fmt!("inherited from region {}", name)
                    }
                    openecraft_core::structure::Source::Device => tr("set on the device").to_string(),
                };
                (a.format(&v), from)
            })
            .collect();
        let mut tag_note: Option<(String, bool)> = None;
        // A device box takes its connection points to another device.
        let box_points = if device_boxes::is_box(&s) { device_boxes::points_of(&self.session.prj, &self.session.prj.pages[pi], s.id) } else { Vec::new() };
        if tab == PropTab::Device {
            let can_assign = self.plugins.command("assign_function_definition").is_some();
            ui_kit::card(ui, |ui| {
                if intr {
                    direction = super::drawing_ui::interruption_direction(ui, &self.session.prj, self.plugins, pi, &[si]);
                }
                egui::Grid::new("sprops").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    if shield_point {
                        shield_point_rows(ui, &self.session.prj, &s, out);
                    } else if def.func.has_tag() {
                        let (label, tip) = match def.func {
                            Func::Terminal => (tr("Terminal strip"), ""),
                            Func::Plc => (tr("PLC card"), ""),
                            Func::Plug(_) => (tr("Plug"), ""),
                            _ => (tr("Belongs to device"), tr("The device this function belongs to. Another tag moves the function to that device (Enter applies, Esc restores); Rename device below renames the whole device.")),
                        };
                        let r = ui.label(label);
                        if !tip.is_empty() {
                            r.on_hover_text(tip);
                        }
                        ui.horizontal(|ui| {
                            // Shown relative to the page structure, stored complete; typed into a
                            // copy and applied when the field loses the focus (one undo step).
                            let key = ui.scope_id().with(("device_tag", s.id));
                            let notation = self.session.prj.structures.notation.clone();
                            let now = notation.show(&here.relative(&edited.tag));
                            let mut typed: String = ui.data_mut(|d| d.get_temp(key)).unwrap_or_else(|| now.clone());
                            // A connection point is typed with its designation: `-A1:L`.
                            let known = |t: &str| idx.devices.contains_key(&here.complete(&notation.read(t)));
                            let entered = |typed: &str| -> (String, String) {
                                let (tag, designation) = if def.func == Func::Connection { device_boxes::split_point(typed, known) } else { (typed, "") };
                                (tag.to_string(), designation.to_string())
                            };
                            ui.add_enabled_ui(!linked, |ui| {
                                let r = ui
                                    .add(egui::TextEdit::singleline(&mut typed).id(key.with("edit")).desired_width(90.0).font(egui::TextStyle::Monospace))
                                    .on_hover_text(tr_fmt!("Complete tag: {}\nAspects missing here are taken from the page (=function +location) or the structure box the symbol lies in.", notation.show(&edited.tag)));
                                if r.lost_focus() {
                                    let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                                    let (tag, designation) = entered(&typed);
                                    if let TagEdit::Move(tag) = typed_tag_edit(&notation, &tag, &edited.tag, &here, esc) {
                                        edited.set_tag(tag);
                                    }
                                    if !esc && !designation.is_empty() && edited.pins.len() == 1 {
                                        edited.pins[0] = designation;
                                    }
                                }
                                tag_note = if r.has_focus() { tag_note_of(&notation, &entered(&typed).0, &edited.tag, &here, idx) } else { None };
                                if r.has_focus() {
                                    ui.data_mut(|d| d.insert_temp(key, typed));
                                } else {
                                    ui.data_mut(|d| d.remove::<String>(key));
                                }
                                // Assign to an existing device (e.g. contact → coil)
                                egui::ComboBox::from_id_salt("assign").selected_text("…").width(30.0).show_ui(ui, |ui| {
                                    for tag in idx.sorted_tags() {
                                        let dev = &idx.devices[tag];
                                        let fits = match def.func {
                                            Func::Aux(_) => !dev.mains.is_empty(),
                                            Func::Terminal | Func::Plc | Func::Plug(_) => !dev.others.is_empty(),
                                            _ => true,
                                        };
                                        if fits && ui.selectable_label(*tag == edited.tag, notation.show(tag)).clicked() {
                                            edited.set_tag(tag.clone());
                                        }
                                    }
                                })
                                .response
                                .on_hover_text(tr("Assign to existing device"));
                            });
                        });
                        ui.end_row();
                        if let Some((text, error)) = tag_note.take() {
                            ui.label("");
                            if error {
                                ui.colored_label(crate::style::error(), text);
                            } else {
                                ui.weak(text);
                            }
                            ui.end_row();
                        }
                        if (ops::search_direction(&self.session.prj, pi).is_some() || ops::SearchMode::of(&self.session.prj, &s) == ops::SearchMode::BoxesOnly) && !linked && openecraft_core::adoption::can_adopt(&self.session.prj, pi, &s) {
                            ui.label("");
                            if openecraft_core::adoption::finds_none(&self.session.prj, pi, &s) {
                                ui.colored_label(crate::style::warning(), tr("No neighbour to adopt the tag from; it keeps the one it had"));
                            } else if s.adopted {
                                ui.weak(tr("Adopted from the neighbour")).on_hover_text(tr("The tag of the nearest function in the search direction; moved, it adopts again. A typed tag is its own and stays."));
                            } else if ui.small_button(tr("Adopt tag")).on_hover_text(tr("Takes the tag of the nearest function in the search direction, now and whenever it is moved")).clicked() {
                                out.steps.push(Step::AdoptTag { symbol: s.id });
                            }
                            ui.end_row();
                        }
                        if !sources.is_empty() {
                            ui.label(tr("Structure")).on_hover_text(tr("Where the structure of the device comes from: aspects equal to the structure around the symbol are inherited and follow when it moves into or out of a structure box; other aspects are the device's own and stay."));
                            ui.vertical(|ui| {
                                for (value, from) in &sources {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(RichText::new(value).monospace());
                                        ui.weak(from);
                                    });
                                }
                            });
                            ui.end_row();
                        }
                    }
                    let label_name = match def.func {
                        Func::Terminal => Some(tr("Terminal number")),
                        Func::Plug(_) => Some(tr("Pin")),
                        Func::Plc => Some(tr("Address")),
                        Func::Potential => Some(tr("Potential name")),
                        Func::Interruption => Some(tr("Name")),
                        _ => None,
                    };
                    if let Some(name) = label_name {
                        ui.label(name);
                        ui.add_enabled_ui(held.is_none(), |ui| {
                            if def.func == Func::Terminal {
                                // The key of the terminal (`3`, `3@2`); one with `@` waits for Enter.
                                typed = super::engineering::number_field(ui, egui::Id::unique("terminal_number"), s.id, &self.session.prj.terminal_key(self.session.prj.function_of(&s)), 120.0);
                            } else {
                                ui.add(openecraft_ui::ui_kit::text_field(ui, &mut edited.label, 120.0)).on_disabled_hover_text(&why);
                            }
                        });
                        ui.end_row();
                    }
                    symbolic_address_row(ui, self.session, &self.limits, &s, held.as_deref(), out);
                    if let Some(now) = level_now {
                        ui.label(tr("Terminal level"));
                        level_set = super::engineering::level_field(ui, ui.make_persistent_id(("terminal_level", s.id)), now).1;
                        ui.end_row();
                    }
                    if def.func.has_tag() {
                        ui.label(tr("Function text"));
                        let written = &mut edited.function_text;
                        let field = egui::TextEdit::multiline(written).desired_rows(2).desired_width(ui.available_width().max(140.0));
                        let r = ui.add_enabled(held.is_none(), field).on_disabled_hover_text(&why);
                        if let Some((text, chosen)) = super::languages_ui::suggestion_popup(&r, &self.session.prj, written) {
                            out.steps.push(Step::Suggestion { text: Open::FunctionText { page: page_id, symbols: vec![s.id], text }, chosen });
                        }
                        ui.end_row();
                    }
                    ui.label(tr("Function definition"));
                    let picked = ui.add_enabled_ui(can_assign, |ui| properties_ui::function_def_combo(ui, &self.session.prj, s.id));
                    if !can_assign {
                        picked.response.on_disabled_hover_text(tr("The plugin Properties is switched off"));
                    }
                    if let Some(key) = picked.inner {
                        out.steps.push(Step::FunctionDefinition { symbol: s.id, key });
                    }
                    ui.end_row();
                    if openecraft_core::functions::primary_partner(&self.session.prj, &s, 0).is_some() && self.session.prj.function_of(&s).conductor_can_pass() {
                        ui.label(tr("Primary"));
                        let mut passes = self.session.prj.function_of(&s).conductor_passes();
                        let hint = tr("The conductor runs through the current transformer in one piece: the connection goes from the device before it to the device behind it, and no wire ends at P1 and P2");
                        if ui.add_enabled(can_assign, egui::Checkbox::new(&mut passes, tr("The conductor passes through"))).on_hover_text(hint).changed() {
                            let values = serde_json::json!({ openecraft_core::functions::CONDUCTOR_PASSES: if passes { "true" } else { "" } });
                            out.steps.push(Step::Command { name: "set_properties", args: serde_json::json!({ "object": format!("function:{}", s.id), "values": values }) });
                        }
                        ui.end_row();
                    }
                    if let Some(step) = continuous_points(ui, &self.session.prj, &s, &def, can_assign) {
                        out.steps.push(step);
                    }
                    if def.show_pin_labels {
                        ui.label(tr("Connection points"));
                        // Fixed rows of four: a wrapping row in a grid cell would overlap the
                        // row below it. The fields grow with their designations, the same width
                        // down a column.
                        let font = egui::TextStyle::Body.resolve(ui.style());
                        let texts: Vec<f32> = edited
                            .pins
                            .iter()
                            .map(|pin| ui.painter().layout_no_wrap(pin.clone(), font.clone(), ui.visuals().text_color()).size().x)
                            .collect();
                        // Four fields side by side in the width there is.
                        let cap = (ui.available_width() - 3.0 * ui.spacing().item_spacing.x) / 4.0;
                        let widths = pin_column_widths(&texts, ui.spacing().button_padding.x, cap);
                        ui.vertical(|ui| {
                            for row in edited.pins.chunks_mut(4) {
                                ui.horizontal(|ui| {
                                    for (pin, width) in row.iter_mut().zip(&widths) {
                                        ui.add(egui::TextEdit::singleline(pin).desired_width(*width));
                                    }
                                });
                            }
                        });
                        ui.end_row();
                    }
                    if def.func.has_tag() && !edited.pins.is_empty() {
                        ui.label(tr("Source or target")).on_hover_text(tr("A connection point set as source or target is that end of each of its connections, whatever the project option says"));
                        ui.vertical(|ui| {
                            let custom = edited.pin_ends.len();
                            let badge = if custom == 0 { String::new() } else { format!("{custom}/{}", edited.pins.len()) };
                            let summary = if custom == 0 { tr("As set for the project") } else { tr("Source or target") };
                            if ui_kit::collapse_toggle(ui, ui.make_persistent_id(("pin_ends_open", s.id)), summary, &badge, custom > 0) {
                                ui.add_space(4.0);
                                pin_ends_field(ui, s.id, &edited.pins, &mut edited.pin_ends);
                            }
                        });
                        ui.end_row();
                    }
                    let (base, mut factor) = openecraft_core::symlib::scale_of(&s.sym);
                    if base.starts_with(openecraft_core::symlib::PREFIX) {
                        ui.label(tr("Scale"));
                        let (lo, hi) = openecraft_core::symlib::SCALE_RANGE;
                        let r = ui.add(egui::DragValue::new(&mut factor).range(lo..=hi).clamp_existing_to_range(false).speed(0.01).max_decimals(3).prefix("× "));
                        if r.on_hover_text(tr("Draws the symbol larger or smaller; its texts keep their size and connected wires follow")).changed() {
                            scale = Some(factor);
                        }
                        ui.end_row();
                    }
                    for (input, value) in openecraft_core::symbol_inputs::inputs_of(&self.session.prj, &s.sym) {
                        ui.label(&input.name);
                        let id = egui::Id::unique(("symbol_input_value", s.id, &input.name));
                        let giver = super::macro_values_ui::giver(&self.session.prj, pi, s.id, &input.name);
                        let field = ui.add_enabled_ui(giver.is_none(), |ui| super::symbol_inputs_ui::value_field(ui, id, &input, value.as_deref()));
                        if let Some(of) = giver {
                            field.response.on_hover_text(tr_fmt!("Input {} is given by the macro {}. Change the values of the macro", input.name, of));
                        }
                        if let Some(value) = field.inner {
                            out.steps.push(Step::SymbolInput { symbol: s.id, name: input.name.clone(), value });
                        }
                        ui.end_row();
                    }
                });
                ui_kit::hairline(ui);
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr("Orientation"));
                    if icons::button(ui, Icon::Undo, tr("Rotate left")).clicked() {
                        edited.rot = (edited.rot + 3) % 4;
                    }
                    ui.label(format!("{}°", edited.rot as u32 * 90));
                    if icons::button(ui, Icon::Rotate, tr("Rotate right")).clicked() {
                        edited.rot = (edited.rot + 1) % 4;
                    }
                    ui.checkbox(&mut edited.mirror, tr("Mirror"));
                    if let Func::Aux(_) = def.func {
                        if def.auto_number && ui.button(tr("Renumber contact")).on_hover_text(tr("Next free contact numbers on this device")).clicked() {
                            out.steps.push(Step::RenumberContact { page: page_id, symbol: s.id });
                        }
                    }
                });
                if device_boxes::is_box(&edited) {
                    self.device_box_fields(ui, pi, &edited, box_points.len(), out);
                } else if def.func == Func::Connection && !shield_point {
                    self.device_point_fields(ui, pi, &mut edited, out);
                }
            });
        }
        // A terminal with a level of its own moves to another strip only where its level is
        // free there.
        if def.func == Func::Terminal && edited.tag != s.tag {
            if let Err(e) = openecraft_core::strips::check_strip_change(&self.session.prj, pi, si, &edited.tag) {
                edited.tag.clone_from(&s.tag);
                self.asked.error(e);
            }
        }
        // The key of a terminal as typed, with or without a level, goes through the checked
        // step: every change of it can change the blocks of the strip.
        if let Some(key) = typed {
            out.opens.push(Open::TerminalKey { page: page_id, symbol: s.id, tag: s.tag.clone(), key });
        }
        if let Some(step) = direction {
            self.drawing_steps(vec![step]);
        }
        if let Some(level) = level_set {
            out.opens.push(Open::TerminalLevel { page: page_id, symbol: s.id, tag: s.tag.clone(), level });
        }
        if let Some(factor) = scale {
            out.opens.push(Open::Scale { page: page_id, symbol: s.id, factor });
        }
        // Turned and mirrored with its wires; the tag moves the function to another device.
        if edited.tag != s.tag {
            out.steps.push(Step::MoveToDevice { page: page_id, symbol: s.id, tag: edited.tag.clone() });
        }
        if edited.rot != s.rot {
            out.steps.push(Step::Rotate { page: page_id, symbol: s.id, rot: edited.rot });
        }
        if edited.mirror != s.mirror {
            out.opens.push(Open::Orient { page: page_id, symbol: s.id, mirror: edited.mirror });
        }
        let fields_after = SymbolFields::of(&edited);
        if !fields_before.same(&fields_after) {
            out.opens.push(Open::Symbol { page: page_id, symbol: s.id, before: Box::new(fields_before), after: Box::new(fields_after) });
        }

        // Device data
        if def.func.has_tag() && !edited.tag.is_empty() && !shield_point {
            let mut data = self.session.prj.devices.get(&edited.tag).cloned().unwrap_or_default();
            let before = data.clone();
            if tab == PropTab::Device {
                ui.add_space(6.0);
                let enc_name = openecraft_core::panel::locate(&self.session.prj, &edited.tag)
                    .map(|(ei, _)| self.session.prj.layout.enclosures[ei].name.clone());
                let mut focus_panel = false;
                let object = properties::Object::Device(edited.tag.clone());
                let own_xref = properties::stored(&self.session.prj, &object, openecraft_core::references::DEVICE_DISPLAY_PROPERTY).map(|v| v.into_owned()).unwrap_or_default();
                let rename_id = ui.scope_id().with(("rename", &edited.tag));
                let mut new_tag: String = ui.data_mut(|d| d.get_temp(rename_id)).unwrap_or_else(|| edited.tag.clone());
                let problem = ops::symbol_rename_problem(&self.session.prj, edited.id, new_tag.trim());
                let meets = openecraft_core::placement_ops::meets_device(&self.session.prj, &edited.tag, new_tag.trim());
                let can_rename = self.plugins.command("rename_symbol_device").is_some();
                let cable_rename = edited.values.get("function.cable") == Some(&edited.tag) && self.session.prj.cable(&edited.tag).is_some();
                let mut merge = false;
                ui_kit::card(ui, |ui| {
                    ui_kit::card_header_with(ui, &tr_fmt!("Device {}", edited.tag), |ui| {
                        if let Some(enc) = &enc_name {
                            if icons::text_button(ui, Icon::Database, &tr_fmt!("Show in panel layout ({})", enc)).clicked() {
                                focus_panel = true;
                            }
                        }
                    });
                    egui::Grid::new("devprops").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        ui.label(tr("Description"));
                        ui.add(egui::TextEdit::singleline(&mut data.description).desired_width(ui.available_width().max(140.0)));
                        ui.end_row();
                        ui.label(tr("Distribution board overview"));
                        if let Some(value) = super::report_page_ui::board_overview_field(ui, &self.session.prj, &edited.tag) {
                            out.opens.push(Open::Property { object: properties::Object::Device(edited.tag.clone()), key: "device.board_overview".to_string(), value });
                        }
                        ui.end_row();
                        ui.label(tr("Cross references"));
                        if let Some(value) = super::xref_ui::display_field(ui, "devxref", &own_xref, tr("Not set")) {
                            out.opens.push(Open::Property { object: object.clone(), key: openecraft_core::references::DEVICE_DISPLAY_PROPERTY.to_string(), value });
                        }
                        ui.end_row();
                        let title = if cable_rename { tr("Rename cable") } else { tr("Rename device") };
                        let hint = if cable_rename { tr("Changes the cable tag and its references") } else { tr("Changes the tag of all functions of this device") };
                        ui.label("");
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut new_tag).desired_width(90.0).font(egui::TextStyle::Monospace));
                            let ok = problem.is_none() && new_tag.trim() != edited.tag;
                            let button = ui.add_enabled(ok && can_rename, egui::Button::new(title)).on_hover_text(hint);
                            let button = if can_rename { button } else { button.on_disabled_hover_text(tr("The plugin Devices is switched off")) };
                            if button.clicked() {
                                out.steps.push(Step::RenameDevice { symbol: edited.id, tag: new_tag.trim().to_string() });
                            }
                            if meets && !cable_rename && can_rename {
                                merge = ui.button(tr("Merge devices")).on_hover_text(tr("Asks before the two devices are joined")).clicked();
                            }
                        });
                        ui.end_row();
                    });
                    if let Some(p) = problem {
                        ui.colored_label(crate::style::error(), p);
                    }
                });
                if merge {
                    self.asked.rename_device = Some((edited.tag.clone(), new_tag.trim().to_string()));
                }
                ui.data_mut(|d| d.insert_temp(rename_id, new_tag));
                if focus_panel {
                    self.asked.focus_device = Some(edited.tag.clone());
                }
            }
            if tab == PropTab::Plc {
                super::plc_ui::plc_properties(&self.session.prj, ui, &edited.tag, out);
            }
            // A terminal of a strip first asks for which terminals; the list below is of the whole strip.
            let terminals = if tab == PropTab::Parts { terminal_part::terminals_of(&self.session.prj, pi, &[s.id].into()) } else { None };
            let listed = match &terminals {
                Some((strip, ids)) => self.terminal_part_card(ui, strip, ids, held.as_deref(), out),
                None => true,
            };
            // Part assignment (several parts per device, e.g. contactor + auxiliary block)
            if tab == PropTab::Parts && listed {
                let mut remove = None;
                let mut replace = None;
                let mut show_part = None;
                let mut add_accessory: Option<String> = None;
                let mut select_part = false;
                let usage = parts::usage(&self.session.prj, None, &edited.tag);
                ui_kit::card(ui, |ui| {
                    let title = if terminals.is_some() { tr_fmt!("Parts of the whole strip {}", edited.tag) } else { tr_fmt!("Parts of {}", edited.tag) };
                    ui_kit::card_header(ui, &title);
                    egui::Grid::new("devparts").num_columns(2).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                        for (i, r) in data.parts.iter_mut().enumerate() {
                            let menu = row_menu::begin(ui, ("part", &edited.tag, row_menu::content(r)));
                            let known = self.session.prj.parts.iter().find(|p| p.number == r.number).map(|p| parts::shown(&self.session.prj, std::borrow::Cow::Borrowed(p)));
                            // Accessories show the part they are attached to.
                            let on = known.as_deref().filter(|p| p.accessory).map(|_| parts::attached_to(&self.session.prj, Some(self.parts_db), &edited.tag, &r.number).map(|m| m.number.clone()));
                            // A contact is on pins of the plug, which are counted.
                            let link = match &on {
                                None if !r.of_device() => ui.link(RichText::new(format!("{}  [{}]", r.number, r.pins.join(", "))).monospace()),
                                Some(Some(main)) => ui.link(RichText::new(format!("{}  ({})", r.number, main)).monospace()),
                                Some(None) => ui.link(RichText::new(&r.number).monospace().color(crate::style::warning())),
                                None => ui.link(RichText::new(&r.number).monospace()),
                            };
                            let link = match (known.as_deref(), &on) {
                                (Some(p), Some(None)) => link.on_hover_text(format!("{}\n{}", p.description, tr("The accessory fits none of the device's parts"))),
                                (Some(p), Some(Some(main))) => link.on_hover_text(format!("{}\n{}", p.description, tr_fmt!("Fits {}", main))),
                                (Some(p), None) => link.on_hover_text(format!("{}\n{}", p.description, p.template_summary())),
                                (None, _) => link.on_hover_text(tr("Not in the project parts – synchronize in parts management")),
                            };
                            if link.offered(tr("Show")).clicked() {
                                show_part = Some(r.number.clone());
                            }
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut r.count).range(if r.total { 0..=999 } else { 1..=999 }).clamp_existing_to_range(false).prefix("× "));
                                ui.checkbox(&mut r.total, tr("Total quantity")).on_hover_text(tr("Count once for the whole device or terminal strip"));
                                if !r.total { r.count = r.count.max(1); }
                                if icons::button(ui, Icon::ReplaceSymbol, tr("Replace part…")).clicked() {
                                    replace = Some(r.number.clone());
                                }
                                if icons::button(ui, Icon::Delete, tr("Remove part")).clicked() {
                                    remove = Some(i);
                                }
                            });
                            ui.end_row();
                            menu.end(ui);
                        }
                    });
                    ui_kit::hairline(ui);
                    ui.horizontal_wrapped(|ui| {
                        if icons::text_button(ui, Icon::Plus, tr("Add part…")).on_hover_text(tr("Part selection from the parts database")).clicked() {
                            select_part = true;
                        }
                        let choices = parts::accessory_choices(&self.session.prj, Some(self.parts_db), &edited.tag);
                        if !choices.is_empty() {
                            egui::ComboBox::from_id_salt("devacc").selected_text(tr("➕ Add accessory")).width(200.0).show_ui(ui, |ui| {
                                for (acc, main) in &choices {
                                    let text = if acc.is_accessory_list() { tr_fmt!("Whole accessory list: {}", acc.description) } else { format!("{}  ({})", acc.number, acc.description) };
                                    if ui.selectable_label(false, text).on_hover_text(tr_fmt!("Fits {}", main)).clicked() {
                                        add_accessory = Some(acc.number.clone());
                                    }
                                }
                            });
                        }
                        if !data.parts.is_empty()
                            && ui
                                .button(tr("Apply designations"))
                                .on_hover_text(tr("Takes the connection point designations of all functions of this device from the function templates of its parts"))
                                .clicked()
                        {
                            out.steps.push(Step::ApplyDesignations { tag: edited.tag.clone() });
                        }
                    });
                    if usage.values().any(|(_, a)| *a > 0) {
                        ui_kit::hairline(ui);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            for (kind, (placed, avail)) in &usage {
                                let txt = format!("{} {placed}/{avail}", tr(kind.title()));
                                let color = if placed > avail && !matches!(kind, parts::FnKind::Terminal | parts::FnKind::PlugPin) {
                                    crate::style::error()
                                } else if placed < avail {
                                    ui.visuals().weak_text_color()
                                } else {
                                    ui.visuals().text_color()
                                };
                                ui.label(RichText::new(txt).small().color(color)).on_hover_text(tr("placed / provided by the parts"));
                            }
                        });
                    }
                });
                if let Some(i) = remove {
                    out.steps.push(Step::RemovePart { tag: edited.tag.clone(), id: data.parts[i].id });
                }
                if let Some(n) = show_part {
                    self.asked.part = Some(PartAsk::Show(n));
                }
                if select_part {
                    self.asked.part = Some(PartAsk::Select(edited.tag.clone()));
                }
                if let Some(n) = replace {
                    self.asked.part = Some(PartAsk::Replace(edited.tag.clone(), n));
                }
                if let Some(n) = add_accessory {
                    out.steps.push(Step::AddAccessory { tag: edited.tag.clone(), number: n });
                }
            }
            if data != before {
                out.opens.push(Open::DeviceData { tag: edited.tag.clone(), before: Box::new(before), after: Box::new(data) });
            }
            if tab == PropTab::Properties {
                ui_kit::card(ui, |ui| {
                    ui_kit::card_header(ui, tr("Device properties"));
                    let object = properties::Object::Device(edited.tag.clone());
                    let edits = properties_ui::property_grid_edits(ui, (self.session.values(), self.plugins), &object, &mut self.grids.device_grid, "devgrid");
                    out.opens.extend(grid_edits(&object, edits));
                });
                ui.add_space(6.0);
            }

            // Cross references
            if let (PropTab::Connections, Some(dev)) = (tab, idx.devices.get(&edited.tag)) {
                let mut jump = None;
                ui_kit::card(ui, |ui| {
                    ui_kit::card_header(ui, tr("Cross references"));
                    for (kind, locs) in [(tr("Main"), &dev.mains), (tr("Aux"), &dev.auxs), ("", &dev.others), ("", &dev.overviews)] {
                        for loc in locs {
                            let menu = row_menu::begin(ui, ("cross reference", loc.page, loc.sym_id));
                            let inst = self.session.prj.pages[loc.page].symbols.iter().find(|x| x.id == loc.sym_id);
                            let Some(inst) = inst else { continue };
                            let dname = self.session.prj.symbol(&inst.sym).map(|d| tr(d.name)).unwrap_or("?");
                            let extra = function_name(&self.session.prj, inst);
                            let me = if loc.sym_id == s.id { " ◀" } else { "" };
                            if ui.link(format!("{} {kind} {dname} {extra}{me}", loc.reference(&self.session.prj))).offered(tr("Show")).clicked() {
                                jump = Some((loc.page, loc.sym_id));
                            }
                            menu.end(ui);
                        }
                    }
                });
                ui.add_space(6.0);
                if let Some((pg, id)) = jump {
                    self.asked.jump = Some((pg, id));
                }
            }
        }

        if tab == PropTab::Properties {
            ui_kit::card(ui, |ui| {
                ui_kit::card_header(ui, tr("Function properties"));
                let object = properties::Object::Function(s.id);
                let edits = properties_ui::property_grid_edits(ui, (self.session.values(), self.plugins), &object, &mut self.grids.function_grid, "fngrid");
                out.opens.extend(grid_edits(&object, edits));
            });
        }

        // Potentials at the connection points
        if tab == PropTab::Connections && !def.pins.is_empty() {
            ui_kit::card(ui, |ui| {
                ui_kit::card_header(ui, tr("Connections"));
                egui::Grid::new("pinnets").num_columns(2).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                    for i in 0..def.pins.len() {
                        let pin = PinRef { page: pi, sym: si, pin: i };
                        ui.label(RichText::new(pin_designation(&self.session.prj, pin)).monospace());
                        let nets = self.session.analysis.drawn(&self.session.prj);
                        let net = nets.pin_net.get(&(s.id, i)).map(|&n| potentials::name_at(&self.session.prj, nets, n));
                        let unconnected = self.session.analysis.netlist.unconnected.iter().any(|&(_, id, p)| id == s.id && p == i);
                        if unconnected {
                            ui.label(RichText::new(tr("open")).color(crate::style::lock()));
                        } else {
                            ui.label(net.unwrap_or_default());
                        }
                        ui.end_row();
                    }
                });
            });
        }
        if tab == PropTab::Display && self.session.prj.pages[pi].symbols.get(si).is_some_and(|x| x.id == s.id) {
            ui_kit::card(ui, |ui| {
                if placing {
                    self.placement_properties(ui, pi, si);
                }
                if intr {
                    self.interruption_texts(ui, pi, &[si]);
                }
            });
        }
    }

    /// The wire `wi` of page `pi` with the id `id`: its potential, its fields and the harnesses of its connections.
    #[allow(clippy::too_many_lines)]
    pub fn wire_properties(&mut self, ui: &mut egui::Ui, pi: usize, wi: usize, id: u64, out: &mut Edits) {
        let nl = self.session.analysis.drawn(&self.session.prj);
        if let Some(&n) = nl.wire_net.get(&id) {
            let net = &nl.nets[n];
            ui_kit::card(ui, |ui| {
                ui_kit::card_header(ui, &tr_fmt!("Potential: {}", potentials::name_at(&self.session.prj, nl, n)));
                ui.label(tr("Connected to:"));
                let mut v: Vec<String> = net.pins.iter().map(|p| pin_designation(&self.session.prj, *p)).collect();
                v.sort_by(|a, b| natural_cmp(a, b));
                v.dedup();
                ui.label(RichText::new(v.join(", ")).monospace());
                ui.weak(tr("All wires of this potential are highlighted."));
            });
            ui.add_space(6.0);
        }
        let open_net = self.session.analysis.open.wire_net.get(&id).map(|&n| self.session.analysis.open.nets[n].clone());
        let numbered = wirenum::unit_of_wire(&self.session.prj, &self.session.analysis.open, id);
        let number_now = numbered.as_ref().map(|n| wirenum::number_of(&self.session.prj, n)).unwrap_or_default();
        let manual = numbered.as_ref().is_some_and(|n| wirenum::fixed_in(&self.session.prj, &openecraft_core::conndef::Index::new(&self.session.prj, n.wires.iter().map(|w| w.0)), n));
        let number_from = numbered.as_ref().and_then(|n| number_source(&self.session.prj, n));
        let given = open_net.as_ref().map(|n| point_values(&self.session.prj, n, id)).unwrap_or_default();
        let mut number = number_now.clone();
        let here = Dt::of_page(&self.session.prj.pages[pi]);
        let notation = self.session.prj.structures.notation.clone();
        let cables: Vec<(String, Vec<String>)> = self.session.prj.cables.iter().map(|c| (c.tag.clone(), c.core_list())).collect();
        // Cores of the wire's cable already used by other connections
        let own: Vec<u64> = open_net.as_ref().map(|n| n.wires.iter().map(|w| w.1).collect()).unwrap_or_default();
        let cable_now = self.session.prj.pages[pi].wires[wi].cable.clone();
        let cable_id = self.session.prj.cable(&cable_now).map(|c| c.id);
        let can_rename_cable = super::cable_rename::can_rename(self.plugins);
        let mut rename_cable = None;
        let used: Vec<String> = openecraft_core::render::cable_wires(&self.session.prj, &self.session.analysis.connections)
            .remove(&cable_now)
            .unwrap_or_default()
            .into_iter()
            .filter(|x| !own.contains(&x.1))
            .map(|x| x.2)
            .collect();
        let harnesses: Vec<String> = self.session.prj.harnesses.iter().map(|h| h.tag.clone()).collect();
        // Connections of this wire's potential section, each with its own harness.
        let conns: Vec<(String, String, String)> = openecraft_core::harness::connections_of_wire(&self.session.analysis, id)
            .into_iter()
            .map(|i| {
                let c = &self.session.analysis.connections[i];
                (pin_designation(&self.session.prj, c.a), pin_designation(&self.session.prj, c.b), c.harness.clone())
            })
            .collect();
        let mut harness_change = None;
        let page_id = PageRef::of(&self.session.prj, pi);
        // Drawn on a copy of the wire; what the fields changed is written after the frame.
        // The core it shows: that of the row of its connection (plan 2.29 PR 3b-2).
        let mut w = {
            let wire = &self.session.prj.pages[pi].wires[wi];
            let cores = openecraft_core::netlist::wire_cores(&self.session.analysis.connections);
            let core = if wire.cable.is_empty() { wire.core.clone() } else { openecraft_core::render::shown_core(&self.session.prj.pages[pi], pi, &cores, wire).1.to_string() };
            openecraft_core::model::Wire { core, ..wire.clone() }
        };
        let w_before = WireFields::of(&w);
        let w = &mut w;
        ui_kit::card(ui, |ui| {
            if let Some(cable) = cable_id {
                if ui.add_enabled(can_rename_cable, egui::Button::new(tr("Rename cable…"))).clicked() {
                    rename_cable = Some(cable);
                }
            }
            egui::Grid::new("wprops1").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label(tr("Wire number"));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut number).hint_text(tr("not numbered")).desired_width(90.0))
                        .on_hover_text(tr("Applies to all wires of this connection; automatic numbering keeps manual numbers"));
                    next_number_button(ui, &self.session.prj, &self.session.analysis.open, &mut number);
                    if manual {
                        ui.weak(tr("manual"));
                    }
                    if let Some(from) = &number_from {
                        ui.weak(from.as_str());
                    }
                });
                ui.end_row();
                ui.label(tr("Labels"));
                ui.checkbox(&mut w.hide_labels, tr("Hide automatic wire and cable labels"));
                ui.end_row();
                ui.label(tr("Wire contacts"));
                egui::ComboBox::from_id_salt("wire_junction_policy").selected_text(tr(match w.explicit_junctions {
                    None=>"From page",Some(true)=>"Explicit junctions",Some(false)=>"Implicit junctions",
                })).show_ui(ui,|ui| {
                    ui.selectable_value(&mut w.explicit_junctions,None,tr("From page"));
                    ui.selectable_value(&mut w.explicit_junctions,Some(true),tr("Explicit junctions"));
                    ui.selectable_value(&mut w.explicit_junctions,Some(false),tr("Implicit junctions"));
                });
                ui.end_row();
                ui.label(tr("Cable"));
                let shown = if w.cable.is_empty() { "(none)".to_string() } else { notation.show(&here.relative(&w.cable)) };
                egui::ComboBox::from_id_salt("wcable").selected_text(shown).show_ui(ui, |ui| {
                    if ui.selectable_label(w.cable.is_empty(), "(none)").clicked() {
                        w.set_cable("");
                        w.core.clear();
                        (w.core_offset, w.cable_offset) = (None, None);
                    }
                    for (tag, _) in &cables {
                        if ui.selectable_label(w.cable == *tag, notation.show(tag)).clicked() && w.cable != *tag {
                            w.set_cable(tag.clone());
                            w.core.clear();
                            (w.core_offset, w.cable_offset) = (None, None);
                        }
                    }
                });
                ui.end_row();
                if let Some((_, cores)) = cables.iter().find(|(t, _)| *t == w.cable) {
                    ui.label(tr("Core"));
                    egui::ComboBox::from_id_salt("wcore").selected_text(w.core.clone()).show_ui(ui, |ui| {
                        for c in cores {
                            let text = if used.contains(c) { tr_fmt!("{}  (used)", c) } else { c.clone() };
                            ui.selectable_value(&mut w.core, c.clone(), text);
                        }
                    });
                    ui.end_row();
                }
                for (name, value) in [(openecraft_i18n::tr_const!("Colour"), &given.color), (openecraft_i18n::tr_const!("Cross-section"), &given.cross_section), (openecraft_i18n::tr_const!("Connection class"), &given.class), (openecraft_i18n::tr_const!("Cable"), &given.cable), (openecraft_i18n::tr_const!("Core"), &given.core)] {
                    if let Some(from) = open_net.as_ref().and_then(|n| point_source(&self.session.prj, n, value.source)) {
                        ui.label(tr(name));
                        ui.weak(from);
                        ui.end_row();
                    }
                }
                ui.label(tr("From"));
                ui.label(format!("{:.0} / {:.0}", w.a.x, w.a.y));
                ui.end_row();
                ui.label(tr("To"));
                ui.label(format!("{:.0} / {:.0}", w.b.x, w.b.y));
                ui.end_row();
            });
            if !w.cable.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    if w.core_offset.is_some() || w.cable_offset.is_some() {
                        ui.weak(tr("Core labels placed by hand"));
                        if ui.small_button(tr("Reset")).clicked() {
                            out.steps.push(Step::ResetCoreLabels { page: page_id, wire: id });
                        }
                    } else {
                        ui.weak(tr("Drag a core designation or cable tag directly to move only the text; no prior wire selection is needed."));
                    }
                });
            }
            let _parent = row_menu::within(("wire", page_id.id, id));
            wire_labels_ui(ui, &mut w.labels);
        });
        let shown = self.session.prj.pages[pi].wires[wi].clone();
        self.object_cards(ui, pi, vec![openecraft_core::engine::Object::Wire(Box::new(shown))], &[], None);
        if let Some((name, args)) = super::drawing_ui::wiring_order(ui, self.session, id) {
            out.steps.push(Step::Command { name, args });
        }
        if let Some(cable) = rename_cable {
            self.asked.rename_cable = Some(cable);
        }
        let w_after = WireFields::of(w);
        if !w_after.same(&w_before) {
            out.opens.push(Open::Wire { page: page_id, wire: id, before: Box::new(w_before), after: Box::new(w_after) });
        }
        if number != number_now {
            if let Some(net) = &numbered {
                let wires = net.wires.iter().filter_map(|&(page, wire)| self.session.prj.pages.get(page).map(|_| (PageRef::of(&self.session.prj, page), wire))).collect();
                out.opens.push(Open::WireNumber { wires, number: number.trim().to_string() });
            }
        }
        if let Some(connection) = super::drawing_ui::existing_connection(ui, self.session, id) {
            let (page, line, t) = openecraft_core::conndef::data_place(&self.session.prj, &self.session.analysis.open, self.session.page, id);
            let args = serde_json::json!({ "connection": connection, "page": self.session.prj.page_full_name(&self.session.prj.pages[page]), "line": line, "t": t });
            out.steps.push(Step::Command { name: "place_connection", args });
        }
        if !conns.is_empty() {
            ui.add_space(6.0);
            ui_kit::card(ui, |ui| {
                ui.label(RichText::new(tr("Connections / harness")).strong()).on_hover_text(tr("Each point-to-point connection can belong to a harness"));
                egui::Grid::new("wharness").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    for (i, (a, b, h)) in conns.iter().enumerate() {
                        ui.label(RichText::new(format!("{a} – {b}")).monospace());
                        let shown = if h.is_empty() { "(none)".to_string() } else { notation.show(&here.relative(h)) };
                        egui::ComboBox::from_id_salt(("wharness", i)).selected_text(shown).show_ui(ui, |ui| {
                            if ui.selectable_label(h.is_empty(), "(none)").clicked() {
                                harness_change = Some((a.clone(), b.clone(), String::new()));
                            }
                            for t in &harnesses {
                                if ui.selectable_label(t == h, notation.show(t)).clicked() {
                                    harness_change = Some((a.clone(), b.clone(), t.clone()));
                                }
                            }
                        });
                        ui.end_row();
                    }
                });
            });
        }
        if let Some((a, b, tag)) = harness_change {
            out.opens.push(Open::ConnectionHarness { a, b, tag });
        }
    }
}

/// Where the number of the connection `unit` comes from, when not from the points placed
/// for it: a definition point placed by hand (with its page) or a wire of an older file.
fn number_source(prj: &Project, unit: &openecraft_core::netlist::Net) -> Option<String> {
    let index = openecraft_core::conndef::Index::new(prj, unit.wires.iter().map(|w| w.0));
    match wirenum::number_value_in(prj, &index, unit).source {
        openecraft_core::conndef::Source::Wire => Some(tr("from the wire").to_string()),
        source => point_source(prj, unit, source),
    }
}

/// The values the definition points placed by hand give the connection `net`: the one
/// nearer the source where several give one; the cable and core of those on the wire `id`.
fn point_values(prj: &Project, net: &openecraft_core::netlist::Net, id: u64) -> openecraft_core::conndef::Values {
    let index = openecraft_core::conndef::Index::new(prj, net.wires.iter().map(|w| w.0));
    let points: Vec<&ConnDef> = wirenum::points_in(prj, &index, net).into_iter().filter(|c| !c.hidden).collect();
    let on_wire: Vec<&ConnDef> = points.iter().copied().filter(|c| c.line == id).collect();
    let wire = openecraft_core::conndef::values_of(&on_wire);
    openecraft_core::conndef::Values { cable: wire.cable, core: wire.core, ..openecraft_core::conndef::values_of(&points) }
}

/// "from the definition point on page …" for a value of the connection `net` given by a
/// point placed by hand.
fn point_source(prj: &Project, net: &openecraft_core::netlist::Net, source: openecraft_core::conndef::Source) -> Option<String> {
    let openecraft_core::conndef::Source::Point(id) = source else { return None };
    net.wires.iter().map(|w| &prj.pages[w.0]).find(|pg| pg.conn_defs.iter().any(|c| c.id == id && !c.hidden)).map(|pg| tr_fmt!("from the definition point on page {}", pg.name))
}

/// Why the label and the text of the symbol `s` on page `page` cannot be edited here: working sections keep them, or those
/// of a further placement are of a function that is not found or whose page is released or locked by another user.
pub fn function_held(prj: &Project, limits: &PageLimits<'_>, page: usize, s: &SymbolInst) -> Option<String> {
    let outside = |page: usize, s: &SymbolInst| {
        let id = prj.pages.get(page)?.id;
        limits.sections.iter().find_map(|l| l.texts(id, s).map(String::from))
    };
    if !s.is_placement() {
        return outside(page, s);
    }
    if let Err(refusal) = prj.editable_function(s.id) {
        return Some(refusal);
    }
    let (page, function) = prj.function_place(s)?;
    super::remote_ui::page_holder(prj, limits.shared, page).map(|user| tr_fmt!("Locked by {} – read only", user)).or_else(|| outside(page, function))
}

/// The open edits for what the user did in a property grid.
pub(super) fn grid_edits(object: &properties::Object, edits: Vec<properties_ui::GridEdit>) -> Vec<Open> {
    edits
        .into_iter()
        .map(|edit| match edit {
            properties_ui::GridEdit::Set(key, value) => Open::Property { object: object.clone(), key, value },
            properties_ui::GridEdit::Freeze(key) => Open::Freeze { object: object.clone(), key },
            properties_ui::GridEdit::Project(key, value) => Open::ProjectValue { key, value },
        })
        .collect()
}

/// The row of the symbolic address of a PLC point, that of its function for a further placement, as in the PLC overview;
/// of a module symbol those of its channels. `held`: why the texts of the function cannot be edited.
fn symbolic_address_row(ui: &mut egui::Ui, session: &Session, limits: &PageLimits<'_>, s: &SymbolInst, held: Option<&str>, out: &mut Edits) {
    use openecraft_core::model::plc_hw::bindings;
    use openecraft_core::{plc, settings};
    let prj = &session.prj;
    let f = prj.function_of(s);
    if !plc::is_plc(&prj.symbol_table(), f) {
        return;
    }
    // shortcut: reads all PLC points in every frame while target tracking is on, as the PLC overview does; keep them with the analysis when large projects get slow.
    let tracked: Vec<plc::Point> = if settings::get_bool(prj, settings::PLC_SYMBOLIC_AUTOMATIC) {
        plc::points(prj, &session.analysis.netlist).into_iter().filter(|p| p.id == f.id).collect()
    } else {
        Vec::new()
    };
    let mut field = |ui: &mut egui::Ui, channel: Option<usize>, key: String, now: &str| {
        let why = held.or_else(|| super::remote_ui::kept(&limits.sections, |l| l.plc_symbolic(prj, f.id, channel)));
        let determined = tracked.iter().find(|p| p.channel_index == channel).map_or("", |p| p.determined.as_str());
        let mut text = now.to_string();
        let edit = egui::TextEdit::singleline(&mut text).id_salt(("plc_symbolic", f.id, channel)).hint_text(determined).desired_width(160.0);
        let r = ui.add_enabled(why.is_none(), edit).on_disabled_hover_text(why.unwrap_or_default());
        if !determined.is_empty() {
            r.on_hover_text(tr_fmt!("Determined by target tracking: {}", determined));
        }
        if text != now {
            out.opens.push(Open::Property { object: properties::Object::Function(f.id), key, value: text });
        }
    };
    ui.label(tr("Symbolic address"));
    let channels = prj.symbol(&f.sym).map(|d| d.plc_channels.clone()).unwrap_or_default();
    if channels.is_empty() {
        field(ui, None, "plc.symbolic".into(), &f.own(prj, "plc.symbolic").unwrap_or_default());
    } else {
        let value = |name: &str, i: usize| bindings::value(prj, f.id, i, name).unwrap_or_default();
        let filled = (0..channels.len()).filter(|&i| !value("symbol", i).is_empty()).count();
        ui.vertical(|ui| {
            if ui_kit::collapse_toggle(ui, ui.make_persistent_id(("plc_symbolic_open", f.id)), tr("Channels"), &format!("{filled}/{}", channels.len()), filled > 0) {
                egui::Grid::new("plc_symbolic").num_columns(2).show(ui, |ui| {
                    for (i, c) in channels.iter().enumerate() {
                        let name = [c.designation.clone(), value("address", i)].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("  ");
                        ui.label(if name.is_empty() { (i + 1).to_string() } else { name });
                        field(ui, Some(i), bindings::key("symbol", i), &value("symbol", i));
                        ui.end_row();
                    }
                });
            }
        });
    }
    ui.end_row();
}

/// The end each connection point of `pins` presets.
fn pin_ends_field(ui: &mut egui::Ui, id: u64, pins: &[String], ends: &mut std::collections::BTreeMap<usize, ConnectionEnd>) {
    let title = |end: Option<ConnectionEnd>| match end {
        None => tr("As set for the project"),
        Some(ConnectionEnd::Source) => tr("Source"),
        Some(ConnectionEnd::Target) => tr("Target"),
    };
    ui.vertical(|ui| {
        for (i, pin) in pins.iter().enumerate() {
            let mut end = ends.get(&i).copied();
            ui.horizontal(|ui| {
                ui.label(if pin.is_empty() { (i + 1).to_string() } else { pin.clone() });
                egui::ComboBox::from_id_salt(("pin_end", id, i)).selected_text(title(end)).show_ui(ui, |ui| {
                    for v in [None, Some(ConnectionEnd::Source), Some(ConnectionEnd::Target)] {
                        ui.selectable_value(&mut end, v, title(v));
                    }
                });
            });
            match end {
                Some(e) => ends.insert(i, e),
                None => ends.remove(&i),
            };
        }
    });
}

/// What names a function in the list of its device: its label (of a further placement the one of its function), else
/// its connection points (of a further placement those it shows, else those of its function).
fn function_name(prj: &Project, s: &SymbolInst) -> String {
    let f = prj.function_of(s);
    let pins = if s.pins.iter().all(String::is_empty) { &f.pins } else { &s.pins };
    if f.label.is_empty() { pins.join("-") } else { f.label.clone() }
}

/// The cable and the shield a cable shield symbol stands for.
fn shield_point_rows(ui: &mut egui::Ui, prj: &Project, s: &SymbolInst, out: &mut Edits) {
    let mut choose = |cable: &str, shield: Option<u64>| out.steps.push(Step::ShieldPoint { symbol: s.id, cable: cable.to_string(), shield });
    ui.label(tr("Cable")).on_hover_text(tr("The cable whose shield this symbol connects"));
    let shown = if s.tag.is_empty() { tr("(none)").to_string() } else { prj.structures.notation.show(&s.tag) };
    egui::ComboBox::from_id_salt(("shield_point_cable", s.id)).selected_text(shown).show_ui(ui, |ui| {
        for c in prj.cables.iter().filter(|c| !c.tag.is_empty() && (c.is_shielded() || c.shields.iter().any(|x| x.extent != ShieldExtent::None))) {
            if ui.selectable_label(c.tag == s.tag, prj.structures.notation.show(&c.tag)).clicked() && c.tag != s.tag {
                let first = c.shields.iter().find(|x| x.extent != ShieldExtent::None).map(|x| x.id).filter(|_| !c.is_shielded());
                choose(&c.tag, first);
            }
        }
    });
    ui.end_row();
    let Some(c) = prj.cable(&s.tag) else { return };
    let text = |id: u64| c.shields.iter().find(|x| x.id == id).map(|x| super::cables_pane::shield_text(c, x));
    ui.label(tr("Shield"));
    egui::ComboBox::from_id_salt(("shield_point_shield", s.id)).selected_text(text(s.shield).unwrap_or_else(|| tr("(none)").to_string())).show_ui(ui, |ui| {
        for x in c.shields.iter().filter(|x| x.extent != ShieldExtent::None) {
            if ui.selectable_label(x.id == s.shield, super::cables_pane::shield_text(c, x)).clicked() && x.id != s.shield {
                choose(&c.tag, Some(x.id));
            }
        }
    });
    ui.end_row();
}

/// The choice which connection points of the splice `s` a conductor runs through uncut: none, one pair, or two of a splice of
/// four connections.
fn continuous_points(ui: &mut egui::Ui, prj: &Project, s: &SymbolInst, def: &openecraft_core::symbols::SymbolDef, can_assign: bool) -> Option<Step> {
    if s.func(def) != Func::Splice {
        return None;
    }
    let n = s.pins.len().min(def.pins.len());
    let pairs: Vec<(usize, usize)> = (0..n).flat_map(|a| (a + 1..n).map(move |b| (a, b))).collect();
    let name = |(a, b): (usize, usize)| format!("{}:{}", s.pins[a], s.pins[b]);
    let apart = |x: (usize, usize), y: (usize, usize)| x < y && [x.0, x.1].iter().all(|p| ![y.0, y.1].contains(p));
    let two = pairs.iter().flat_map(|x| pairs.iter().filter(|y| apart(*x, **y)).map(|y| vec![*x, *y]));
    let choices: Vec<Vec<(usize, usize)>> = pairs.iter().map(|p| vec![*p]).chain(two).collect();
    let text = |c: &[(usize, usize)]| c.iter().map(|p| name(*p)).collect::<Vec<_>>().join(" ");
    let now = prj.function_of(s).passages(def);
    let shown = if now.is_empty() { tr("None: every wire ends here").to_string() } else { text(&now) };
    ui.label(tr("Continuous connections"));
    let mut chosen = None;
    ui.add_enabled_ui(can_assign, |ui| {
        egui::ComboBox::from_id_salt("continuous_points").selected_text(shown).show_ui(ui, |ui| {
            if ui.selectable_label(now.is_empty(), tr("None: every wire ends here")).clicked() {
                chosen = Some(String::new());
            }
            for c in &choices {
                if ui.selectable_label(now == *c, text(c)).clicked() {
                    chosen = Some(text(c));
                }
            }
        }).response.on_hover_text(tr("The conductor between these connection points runs through the splice uncut and is one connection"));
    });
    ui.end_row();
    let values = serde_json::json!({ openecraft_core::functions::CONTINUOUS_POINTS: chosen? });
    Some(Step::Command { name: "set_properties", args: serde_json::json!({ "object": format!("function:{}", s.id), "values": values }) })
}

#[cfg(test)]
mod tests;
