//! The right-click menu of a row: the buttons the row has already, by name (roadmap 1.16, point 2 of #221).
//!
//! A pane marks where a row begins and ends ([`begin`], [`Row::end`]). The icon buttons between are the entries of its
//! menu, others are added with [`Offered::offered`]. An entry presses its button: what the menu does, how it is undone
//! and when it is greyed cannot differ from the row. Where the actions stand elsewhere in the pane and work on the
//! selected row, that part is marked with [`actions`], and the rows open its menu with [`Offered::opens`]: a right
//! click selects the row first.

use egui::text_selection::LabelSelectionState;
use egui::{Context, Id, Popup, Rect, Response, SetOpenCommand, Ui, ViewportId};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt::Write;
use std::hash::{DefaultHasher, Hasher};

/// A button of a row, as the menu shows it.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    label: String,
    enabled: bool,
    /// Why it is greyed.
    reason: String,
    /// A switch, and whether it is on.
    on: Option<bool>,
}

/// A row or a part with actions being drawn.
struct Open {
    id: Id,
    layer: egui::LayerId,
    entries: Vec<Entry>,
    /// A row inside this one took the right click: this one opens no menu for it.
    taken: bool,
    /// The first line of the menu: what the entries work on.
    name: String,
}

/// The menu of a row or a part with actions.
#[derive(Clone, Default)]
struct Entries {
    name: String,
    list: Vec<Entry>,
    /// When the part with the actions was drawn last: one that is not drawn any more has none.
    pass: Pass,
}

thread_local! {
    /// The rows being drawn, the innermost last.
    static OPEN: RefCell<Vec<Open>> = const { RefCell::new(Vec::new()) };
    /// The parents of the rows being drawn ([`within`]), the innermost last.
    static PARENTS: RefCell<Vec<Id>> = const { RefCell::new(Vec::new()) };
    /// How often all menus were closed ([`close_all`]): the rows have other names after it.
    static CLOSED: Cell<u64> = const { Cell::new(0) };
}

/// Closes the menus of all rows, and an entry chosen does nothing: another project is shown, whose objects may have the
/// same IDs.
pub fn close_all() {
    CLOSED.set(CLOSED.get() + 1);
}

/// The entry chosen in the menu of a row: its place among the entries of the same name, and the pass it was chosen in.
#[derive(Clone, Default)]
struct Pressed {
    label: String,
    nth: usize,
    pass: Pass,
}

/// A pass of a window: each window counts its own.
#[derive(Clone, Copy, Default, PartialEq)]
struct Pass {
    window: ViewportId,
    nr: u64,
}

impl Pass {
    fn now(ctx: &Context) -> Pass {
        Pass { window: ctx.viewport_id(), nr: ctx.cumulative_pass_nr() }
    }

    /// At most [`WAITS`] passes before `now`, in the same window.
    fn just_before(self, now: Pass) -> bool {
        self.window == now.window && now.nr.checked_sub(self.nr).is_some_and(|passes| passes <= WAITS)
    }
}

/// How often each row name was drawn in the last pass of each window.
#[derive(Clone, Default)]
struct Drawn(HashMap<ViewportId, (u64, HashMap<Id, usize>)>);

/// The rows of the same name drawn before in this pass.
fn drawn_before(ctx: &Context, name: Id) -> usize {
    let now = Pass::now(ctx);
    ctx.data_mut(|d| {
        let (nr, names) = d.get_temp_mut_or_default::<Drawn>(Id::unique("row_menu_drawn")).0.entry(now.window).or_default();
        if *nr != now.nr {
            *nr = now.nr;
            names.clear();
        }
        let count = names.entry(name).or_default();
        *count += 1;
        *count - 1
    })
}

/// What names a row whose object has no ID: all that `object` holds. When it is changed, the menu open for it closes.
pub fn content(object: &impl std::fmt::Debug) -> u64 {
    struct Hashed(DefaultHasher);
    impl Write for Hashed {
        fn write_str(&mut self, text: &str) -> std::fmt::Result {
            self.0.write(text.as_bytes());
            Ok(())
        }
    }
    let mut hashed = Hashed(DefaultHasher::new());
    let _ = write!(hashed, "{object:?}");
    hashed.0.finish()
}

/// The rows until this is dropped are those of one parent ([`within`]).
#[must_use = "the rows drawn while it lives are those of the parent"]
pub struct Within(usize);

impl Drop for Within {
    fn drop(&mut self) {
        PARENTS.with_borrow_mut(|parents| parents.truncate(self.0));
    }
}

/// The rows drawn while the answer lives belong to `parent`, an object that is selected elsewhere: what names them in
/// [`begin`] and [`Offered::opens`] may be the same in another parent, as a number or a content. Rows inside a row belong
/// to that one without this.
pub fn within(parent: impl std::hash::Hash + std::fmt::Debug) -> Within {
    PARENTS.with_borrow_mut(|parents| {
        parents.push(Id::unique(("row_menu_parent", parents.last().copied(), parent)));
        Within(parents.len() - 1)
    })
}

/// What the row about to be drawn is in: the project shown, the parent given and the row around it.
fn around() -> (u64, Option<Id>, Option<Id>) {
    (CLOSED.get(), PARENTS.with_borrow(|parents| parents.last().copied()), OPEN.with_borrow(|open| open.last().map(|o| o.id)))
}

/// The passes a chosen entry waits for its button: one that is not drawn any more is not pressed later.
const WAITS: u64 = 3;

/// A row being drawn ([`begin`]). Dropped without [`Row::end`] it has no menu.
#[must_use = "a row has a menu once it ends"]
pub struct Row {
    id: Id,
    depth: usize,
    top: f32,
    /// Pressed long on a touch screen, or clicked right, where no button is.
    asked: bool,
}

impl Drop for Row {
    fn drop(&mut self) {
        OPEN.with_borrow_mut(|open| open.truncate(self.depth));
    }
}

fn open(ui: &Ui, id: Id) -> Row {
    let depth = OPEN.with_borrow_mut(|open| {
        open.push(Open { id, layer: ui.layer_id(), entries: Vec::new(), taken: false, name: String::new() });
        open.len() - 1
    });
    Row { id, depth, top: ui.cursor().top(), asked: false }
}

/// A row begins at the cursor of `ui`: before its first cell in a grid, before its `ui.horizontal` elsewhere. `id` names
/// what the row shows, not its place, which another row may take while the menu is open: the ID of the object, or its
/// [`content`] where it has none. A name that is unique only inside a parent (the number of a rack) goes with the parent's,
/// here or by [`within`]. Rows of the same name are told apart by their order.
pub fn begin(ui: &Ui, id: impl std::hash::Hash + std::fmt::Debug) -> Row {
    let name = Id::unique(("row_menu", ui.scope_id(), around(), id));
    let id = match drawn_before(ui.ctx(), name) {
        0 => name,
        n => name.with(n),
    };
    let mut row = open(ui, id);
    // Below the buttons of the row, where it was drawn last; no stop of the Tab key.
    let place = row.id.with("place");
    for (i, rect) in ui.data(|d| d.get_temp::<Vec<Rect>>(place)).unwrap_or_default().into_iter().enumerate() {
        row.asked |= ui.interact(rect, place.with(i), egui::Sense::CLICK).secondary_clicked();
    }
    row
}

/// `ui.label(text)`, with the rectangle of each of its lines for [`Row::end_at`]: in `ui.horizontal_wrapped` a label begins
/// after what stands before it and goes on in the next line, so that its [`Response::rect`] covers its neighbours too.
/// It paints as `Label::ui` of egui 0.38 does, without the underline of a label that has the focus or is highlighted and
/// without the hover text of one that is cut off: to be compared at the next update of egui.
pub fn label(ui: &mut Ui, text: impl Into<egui::WidgetText>) -> Vec<Rect> {
    let (pos, galley, response) = egui::Label::new(text).layout_in_ui(ui);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), galley.text()));
    let lines = galley.rows.iter().map(|row| row.rect_without_leading_space().translate(pos.to_vec2())).filter(|line| line.width() > 0.0).collect();
    if ui.is_rect_visible(response.rect) {
        let color = ui.visuals().text_color();
        if ui.style().interaction.selectable_labels {
            LabelSelectionState::label_text_selection(ui, &response, pos, galley, color, egui::Stroke::NONE);
        } else {
            ui.painter().galley(pos, galley, color);
        }
    }
    lines
}

/// The part of a pane begins whose buttons work on the selected row; `group` names it for [`Offered::opens`].
pub fn actions(ui: &Ui, group: &str) -> Row {
    open(ui, group_id(group))
}

fn group_id(group: &str) -> Id {
    // An entry chosen waits under this name: not for the project shown after it.
    Id::unique(("row_menu_actions", CLOSED.get(), group))
}

impl Row {
    /// The menu begins with `name`, what its entries work on: where one of them deletes.
    pub fn named(self, name: &str) -> Row {
        OPEN.with_borrow_mut(|open| {
            if let Some(o) = open.get_mut(self.depth) {
                o.name = name.to_string();
            }
        });
        self
    }

    fn entries(&self) -> Entries {
        OPEN.with_borrow_mut(|open| open.get_mut(self.depth).map(|o| Entries { name: std::mem::take(&mut o.name), list: std::mem::take(&mut o.entries), pass: Pass::default() }).unwrap_or_default())
    }

    /// Whether the right click is for this row, drawn at `parts`: the innermost row with a menu takes it, not those around it.
    fn takes(&self, ui: &Ui, parts: &[Rect]) -> bool {
        let asked = self.asked || (ui.input(|i| i.pointer.secondary_clicked()) && parts.iter().any(|part| ui.rect_contains_pointer(*part)));
        asked && OPEN.with_borrow_mut(|open| {
            let free = open.get(self.depth).is_some_and(|o| !o.taken);
            open.iter_mut().take(self.depth).for_each(|o| o.taken = true);
            free
        })
    }

    /// The row is drawn, in a grid after `ui.end_row()`: a right click anywhere on it, over the width of `ui`, opens
    /// its menu. Without a button it has none.
    pub fn end(self, ui: &Ui) {
        let across = ui.max_rect().union(ui.min_rect()).intersect(ui.clip_rect()).x_range();
        let rect = Rect::from_x_y_ranges(across, self.top..=(ui.cursor().top() - ui.spacing().item_spacing.y).max(self.top));
        self.end_at(ui, &[rect]);
    }

    /// [`Row::end`] for what stands beside others in one line of `ui`: `parts` is where each piece of it is drawn, of a
    /// label each line ([`label`]). Not the rectangle around them: where the line is broken it covers the neighbours.
    pub fn end_at(self, ui: &Ui, parts: &[Rect]) {
        let entries = self.entries();
        if entries.list.is_empty() {
            return;
        }
        let parts: Vec<Rect> = parts.iter().map(|part| part.intersect(ui.clip_rect())).filter(|part| part.is_positive()).collect();
        let asked = self.takes(ui, &parts);
        let around = parts.iter().copied().reduce(Rect::union).unwrap_or(Rect::ZERO);
        ui.data_mut(|d| d.insert_temp(self.id.with("place"), parts));
        let response = ui.interact(around, self.id, egui::Sense::hover());
        menu(&response, Popup::default_response_id(&response), asked, self.id, &entries);
    }

    /// The part with the actions is drawn: its buttons are the menu of the rows that open it.
    pub fn end_actions(self, ctx: &Context) {
        let entries = Entries { pass: Pass::now(ctx), ..self.entries() };
        ctx.data_mut(|d| d.insert_temp(self.id, entries));
    }
}

/// The menu `id` with `entries` at `response`, opened where it was `asked` for; an entry chosen waits for its button in
/// `of`.
fn menu(response: &Response, id: Id, asked: bool, of: Id, entries: &Entries) {
    let ctx = &response.ctx;
    let again = id.with("again");
    let mut popup = Popup::context_menu(response).id(id).open_memory(asked.then_some(SetOpenCommand::Bool(true)));
    // A right click while the menu is open closes it; the next frame opens it at the new spot.
    if ctx.data_mut(|d| d.remove_temp::<bool>(again)).is_some() {
        popup = popup.open_memory(SetOpenCommand::Bool(true));
    } else if asked && Popup::is_id_open(ctx, id) {
        ctx.data_mut(|d| d.insert_temp(again, true));
        ctx.request_repaint();
    }
    popup.show(|ui| {
        if !entries.name.is_empty() {
            ui.add(egui::Label::new(egui::RichText::new(&entries.name).weak()).selectable(false));
        }
        for (i, e) in entries.list.iter().enumerate() {
            let r = ui.add_enabled(e.enabled, egui::Button::selectable(e.on == Some(true), &e.label));
            let r = if e.reason.is_empty() { r } else { r.on_disabled_hover_text(&e.reason) };
            if r.clicked() {
                let nth = entries.list[..i].iter().filter(|o| o.label == e.label).count();
                let pass = Pass::now(ui.ctx());
                ui.data_mut(|d| {
                    d.insert_temp(of.with("pressed"), Pressed { label: e.label.clone(), nth, pass });
                    d.insert_temp(chosen_id(pass.window), pass);
                });
                ui.ctx().request_repaint();
                ui.close();
            }
        }
    });
}

/// The answers of buttons and rows, for the menus of this module.
pub trait Offered {
    /// The menu of the row being drawn has this button as `label`; the icon buttons are in it already.
    #[must_use]
    fn offered(self, label: &str) -> Self;
    /// The menu of the row being drawn has an entry `label` that is no click on this: whether it was chosen. For what does
    /// something else when it is clicked, or nothing.
    #[must_use]
    fn chosen(&self, label: &str) -> bool;
    /// [`Offered::offered`] for a check box: the entry turns `on` over, and the answer is `changed()`.
    #[must_use]
    fn offered_switch(self, label: &str, on: &mut bool) -> Self;
    /// `on_disabled_hover_text` that the menu shows too, for the button added to it last.
    #[must_use]
    fn refused(self, why: &str) -> Self;
    /// A right click on this row chooses it, unless it is `selected` already, and opens the menu of the part `group`
    /// ([`actions`], drawn after the rows where the selection is a place). `object` names what the row shows, as in
    /// [`begin`]: where another object takes the place of the row, the menu closes, although the row is `selected`.
    #[must_use]
    fn opens(self, group: &str, object: impl std::hash::Hash + std::fmt::Debug, selected: bool) -> Self;
}

impl Offered for Response {
    fn offered(mut self, label: &str) -> Response {
        if self.chosen(label) {
            press(&mut self);
        }
        self
    }

    fn chosen(&self, label: &str) -> bool {
        let entry = Entry { label: label.to_string(), enabled: self.enabled(), reason: String::new(), on: None };
        let place = OPEN.with_borrow_mut(|open| {
            // What stands in a menu or window of its own is no button of the row.
            let row = open.last_mut().filter(|o| o.layer == self.layer_id)?;
            let nth = row.entries.iter().filter(|e| e.label == entry.label).count();
            row.entries.push(entry);
            Some((row.id.with("pressed"), nth))
        });
        let Some((id, nth)) = place else { return false };
        let now = Pass::now(&self.ctx);
        let pressed = self.ctx.data_mut(|d| {
            let p = d.get_temp::<Pressed>(id)?;
            let mine = p.label == label && p.nth == nth;
            let waits = p.pass.just_before(now);
            if mine || !waits {
                d.remove_temp::<Pressed>(id);
            }
            Some(mine && waits)
        });
        pressed == Some(true) && self.enabled()
    }

    fn offered_switch(self, label: &str, on: &mut bool) -> Response {
        let before = self.clicked();
        let mut r = self.offered(label);
        OPEN.with_borrow_mut(|open| {
            if let Some(e) = open.last_mut().filter(|o| o.layer == r.layer_id).and_then(|o| o.entries.last_mut()) {
                e.on = Some(*on);
            }
        });
        if r.clicked() && !before {
            *on = !*on;
            r.mark_changed();
        }
        r
    }

    fn refused(self, why: &str) -> Response {
        OPEN.with_borrow_mut(|open| {
            if let Some(e) = open.last_mut().filter(|o| o.layer == self.layer_id).and_then(|o| o.entries.last_mut()) {
                e.reason = why.to_string();
            }
        });
        self.on_disabled_hover_text(why)
    }

    fn opens(mut self, group: &str, object: impl std::hash::Hash + std::fmt::Debug, selected: bool) -> Response {
        let group = group_id(group);
        let object = Id::unique(("row_menu_object", around(), object));
        let due = self.id.with("row_menu_due").with(object);
        // The actions are those of the row chosen before until it is drawn chosen.
        let now = Pass::now(&self.ctx);
        let asked = self.ctx.data(|d| d.get_temp::<Pass>(due)).is_some_and(|at| at.just_before(now));
        let entries = self.ctx.data(|d| d.get_temp::<Entries>(group)).filter(|e| e.pass.just_before(now)).unwrap_or_default();
        if entries.list.is_empty() {
            // None yet, or a part that has none for this row.
            if asked {
                self.ctx.request_repaint();
            }
        } else {
            self.ctx.data_mut(|d| d.remove_temp::<Pass>(due));
            menu(&self, self.id.with("row_menu").with(object), asked, group, &entries);
        }
        if self.secondary_clicked() {
            OPEN.with_borrow_mut(|open| open.iter_mut().for_each(|o| o.taken = true));
            self.ctx.data_mut(|d| d.insert_temp(due, now));
            self.ctx.request_repaint();
            if !selected {
                press(&mut self);
            }
        }
        self
    }
}

fn chosen_id(window: ViewportId) -> Id {
    Id::unique(("row_menu_chosen", window))
}

/// Whether an entry was chosen in the passes of this window just before: its button is pressed now, although no input came to the view.
pub fn pressing(ctx: &Context) -> bool {
    let now = Pass::now(ctx);
    ctx.data(|d| d.get_temp::<Pass>(chosen_id(now.window))).is_some_and(|at| at.just_before(now))
}

/// `response` counts as clicked, as by the Enter key.
fn press(response: &mut Response) {
    response.flags.insert(egui::response::Flags::FAKE_PRIMARY_CLICKED);
}

#[cfg(test)]
mod tests;
