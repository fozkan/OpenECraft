//! Placing several devices in one go (roadmap F16.2): chosen in the list of the devices to place,
//! put down in a row with one click. The options something new is placed by.

use super::*;
use openecraft_core::panel::placement::End;
use openecraft_core::panel::{Clearances, OwnClearances};
use openecraft_core::panel::placing::{self, Length, PlaceOptions};
use openecraft_core::panel::row::{row, Row};

impl PanelUi {
    /// Whether the device `tag` is placed with the next click.
    pub(super) fn placing(&self, tag: &str) -> bool {
        match &self.tool {
            Tool::PlaceDevice(t) => t == tag,
            Tool::PlaceRow(tags) => tags.iter().any(|t| t == tag),
            _ => false,
        }
    }

    /// A click on a device to place: that one alone, with Ctrl another one (or one less), with
    /// Shift all from the last one chosen to it. `listed`: the devices the list shows.
    pub(super) fn pick_to_place(&mut self, tag: &str, listed: &[String], mods: egui::Modifiers) {
        let mut tags = match &self.tool {
            Tool::PlaceDevice(t) => vec![t.clone()],
            Tool::PlaceRow(tags) => tags.clone(),
            _ => Vec::new(),
        };
        let place = |t: &str| listed.iter().position(|l| l == t);
        let range = tags.last().and_then(|t| place(t)).zip(place(tag)).filter(|_| mods.shift);
        if self.in_room {
            // On the walls of a room devices are placed one by one.
            tags = vec![tag.into()];
        } else if mods.command {
            match tags.iter().position(|t| t == tag) {
                Some(i) => {
                    tags.remove(i);
                }
                None => tags.push(tag.into()),
            }
        } else if let Some((from, to)) = range {
            let mut more = listed[from.min(to)..=from.max(to)].to_vec();
            if from > to {
                more.reverse();
            }
            more.retain(|t| !tags.contains(t));
            tags.append(&mut more);
        } else {
            tags = vec![tag.into()];
        }
        self.set_place_tool(tags);
    }

    fn set_place_tool(&mut self, mut tags: Vec<String>) {
        match tags.len() {
            0 => self.set_tool(Tool::Select),
            1 => self.set_tool(Tool::PlaceDevice(tags.remove(0))),
            _ => self.choose_tool(Tool::PlaceRow(tags)),
        }
    }

    /// The button that places all devices the list shows.
    pub(super) fn place_all_button(&mut self, ui: &mut egui::Ui, listed: &[String]) {
        if listed.len() < 2 || self.in_room {
            return;
        }
        let tip = tr("Places all devices listed in one go, each beside the one before. Ctrl+click or Shift+click in the list chooses some of them.");
        if ui.add_enabled(self.shut.is_none(), egui::Button::new(tr_fmt!("Place {} devices in a row", listed.len()))).on_hover_text(tip).clicked() {
            self.set_place_tool(listed.to_vec());
        }
    }

    /// The direction and the gap of the row, above the view.
    pub(super) fn row_options_ui(&mut self, ui: &mut egui::Ui) {
        let Tool::PlaceRow(tags) = &self.tool else { return };
        ui.label(RichText::new(tr_fmt!("Placing {} devices in a row", tags.len())).strong());
        egui::ComboBox::from_id_salt("row_direction").selected_text(self.place_options.to.row_title()).show_ui(ui, |ui| {
            for to in End::ALL {
                ui.selectable_value(&mut self.place_options.to, to, to.row_title());
            }
        });
        ui.label(tr("Gap"));
        self.gap_value(ui);
    }

    fn gap_value(&mut self, ui: &mut egui::Ui) {
        ui.add(egui::DragValue::new(&mut self.place_options.gap).speed(0.5).range(0.0..=1000.0).clamp_existing_to_range(false).suffix(" mm"));
    }

    /// What the tool places by, as it is seen: the inside of the door is seen from behind. In a room things are placed
    /// without options.
    pub(super) fn options_here(&self) -> PlaceOptions {
        if self.in_room {
            return PlaceOptions::default();
        }
        let mut options = self.place_options;
        if self.view == View::Front && self.face == Face::Door && self.door_inside {
            options.offset.x = -options.offset.x;
            std::mem::swap(&mut options.clearances.left, &mut options.clearances.right);
            options.to = match options.to {
                End::Left => End::Right,
                End::Right => End::Left,
                to => to,
            };
        }
        options
    }

    /// The item of the tool whose handles are offered: the device, the first one of a row, the accessory.
    fn held_item(&self, prj: &Project, ei: usize) -> Option<PanelItem> {
        let zero = p(0.0, 0.0);
        let item = match &self.tool {
            Tool::PlaceDevice(tag) => panel::device_preview(prj, &prj.layout.enclosures[ei], tag, zero, self.face),
            Tool::PlaceRow(tags) => panel::device_preview(prj, &prj.layout.enclosures[ei], tags.first()?, zero, self.face),
            Tool::Accessory(part) => panel::accessory(prj, part, self.face, zero),
            _ => return None,
        };
        Some(self.with_pattern(prj, item))
    }

    /// An item that is placed, fitted with the drilling pattern chosen where its part has that one.
    pub(super) fn with_pattern(&self, prj: &Project, mut item: PanelItem) -> PanelItem {
        if let Some(name) = self.place_pattern.as_deref().filter(|_| !self.in_room) {
            placing::fit_pattern(prj, &mut item, name);
        }
        item
    }

    /// [`Self::with_pattern`] for the item `id` just placed.
    pub(super) fn fit_placed(&self, prj: &mut Project, ei: usize, id: u64) {
        let Some(at) = prj.layout.enclosures[ei].items.iter().position(|i| i.id == id) else { return };
        let item = self.with_pattern(prj, prj.layout.enclosures[ei].items[at].clone());
        prj.layout.enclosures[ei].items[at] = item;
    }

    /// The handle a row is held by, one of its first device: the one chosen last, else its middle.
    fn row_handle(&self, first: &PanelItem, parts: &[openecraft_core::parts::Part]) -> String {
        let keys = pairs_ui::keys(first, parts);
        self.handle.clone().filter(|h| keys.contains(h)).unwrap_or_else(|| "middle".into())
    }

    /// The options of the tool that places something, in a menu above the view.
    pub(super) fn place_options_button(&mut self, ui: &mut egui::Ui, prj: &Project, ei: usize) {
        let held = self.held_item(prj, ei);
        let (several, lengths) = (matches!(self.tool, Tool::Accessory(_)), self.tool.profile().is_some());
        if self.in_room || (held.is_none() && !lengths) {
            return;
        }
        let plain = PlaceOptions::default();
        let o = &self.place_options;
        let repeated = (several || lengths) && o.count > 1;
        let pattern = held.is_some() && self.place_pattern.as_ref().is_some_and(|name| !name.is_empty());
        let clear = held.is_some() && !o.clearances.is_empty();
        let set = o.offset != plain.offset || o.centred || pattern || clear || repeated || (lengths && o.length != plain.length);
        let button = ui.add(egui::Button::new(tr("Placement options")).selected(set)).on_hover_text(tr("Handle, offset, clearances, centring, repeating and length of what is placed. The preview shows what the click does."));
        egui::Popup::menu(&button).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            egui::Grid::new("place_options").num_columns(2).show(ui, |ui| {
                if let Some(item) = &held {
                    self.handle_row(ui, item, &prj.parts);
                    self.pattern_row(ui, prj, item);
                    clearance_row(ui, panel::item_clearances(prj, item), &mut self.place_options.clearances);
                }
                ui.label(tr("Offset")).on_hover_text(tr("From the point clicked to where it goes, to the right and down"));
                ui.horizontal(|ui| {
                    for (v, axis) in [(&mut self.place_options.offset.x, "X "), (&mut self.place_options.offset.y, "Y ")] {
                        ui.add(egui::DragValue::new(v).speed(0.5).range(-10000.0..=10000.0).clamp_existing_to_range(false).prefix(axis).suffix(" mm"));
                    }
                });
                ui.end_row();
                ui.checkbox(&mut self.place_options.centred, tr("Centred")).on_hover_text(tr("In the middle of the free space: between its neighbours, else on its rail or face"));
                ui.end_row();
                if lengths {
                    ui.label(tr("Length"));
                    ui.vertical(|ui| Length::ALL.into_iter().for_each(|l| _ = ui.radio_value(&mut self.place_options.length, l, l.title())));
                    ui.end_row();
                }
                if several || lengths {
                    ui.label(tr("Count"));
                    ui.add(egui::DragValue::new(&mut self.place_options.count).speed(0.1).range(1..=placing::MAX_COUNT).clamp_existing_to_range(false));
                    ui.end_row();
                    if self.place_options.count > 1 {
                        ui.label(tr("Direction"));
                        ui.vertical(|ui| End::ALL.into_iter().for_each(|to| _ = ui.radio_value(&mut self.place_options.to, to, to.row_title())));
                        ui.end_row();
                        ui.label(tr("Gap"));
                        self.gap_value(ui);
                        ui.end_row();
                    }
                }
            });
            if ui.button(tr("Reset")).clicked() {
                self.place_options = plain;
                self.handle = None;
                self.place_pattern = None;
            }
        });
    }

    fn handle_row(&mut self, ui: &mut egui::Ui, item: &PanelItem, parts: &[openecraft_core::parts::Part]) {
        let now = if matches!(self.tool, Tool::PlaceRow(_)) { self.row_handle(item, parts) } else { self.handle_of(item, parts).unwrap_or_default() };
        ui.label(tr("Handle"));
        // A list of its own would close the menu of the options.
        ui.menu_button(pairs_ui::handle_title(&now), |ui| {
            for key in pairs_ui::keys(item, parts) {
                if ui.radio(key == now, pairs_ui::handle_title(&key)).clicked() {
                    self.handle = Some(key);
                }
            }
        });
        ui.end_row();
    }

    /// The drilling patterns of the part, for one that has further ones.
    fn pattern_row(&mut self, ui: &mut egui::Ui, prj: &Project, item: &PanelItem) {
        let Some(part) = panel::part_by_number(prj, &item.part).filter(|part| !part.mounting_data.patterns.is_empty()) else { return };
        let own = tr("The part's own");
        let tip = tr("The holes and cutouts the device is fitted with: its part's own or a further pattern of the part (rear connection, turned)");
        ui.label(tr("Drilling pattern")).on_hover_text(tip);
        // As for the handle, a list of its own would close the menu.
        ui.menu_button(if item.pattern.is_empty() { own } else { item.pattern.as_str() }, |ui| {
            let further = part.mounting_data.patterns.iter().map(|dp| (dp.name.as_str(), dp.name.as_str()));
            for (name, title) in std::iter::once(("", own)).chain(further) {
                if ui.radio(item.pattern == name, title).clicked() {
                    self.place_pattern = Some(name.into());
                }
            }
        });
        ui.end_row();
    }

    /// Places an accessory or a rail, duct or busbar as often as there is room for it. Gives the ids.
    pub(super) fn place_repeated(&mut self, prj: &mut Project, ei: usize, items: Vec<PanelItem>) -> Vec<u64> {
        let (ids, _) = openecraft_core::part_macros::place_items(prj, ei, items);
        let count = self.options_here().count;
        if ids.len() < count {
            self.status = tr_fmt!("Placed {} of {}: no room for more", ids.len(), count);
        }
        ids
    }

    /// The next direction of the row, clockwise.
    pub(super) fn turn_row(&mut self) {
        self.place_options.to = match self.place_options.to {
            End::Right => End::Bottom,
            End::Bottom => End::Left,
            End::Left => End::Top,
            End::Top => End::Right,
        };
    }

    /// Where the row goes with the pointer at `q`, on the handle of the first device.
    pub(super) fn row_at(&self, prj: &Project, ei: usize, tags: &[String], q: P) -> Row {
        let first = tags.first().map(|t| self.with_pattern(prj, panel::device_preview(prj, &prj.layout.enclosures[ei], t, p(0.0, 0.0), self.face)));
        let at = first.and_then(|it| placing::corner_at(&it, &prj.parts, &self.row_handle(&it, &prj.parts), q)).unwrap_or(q);
        let Row { items, left } = row(prj, ei, tags, at, self.face, self.options_here());
        Row { items: items.into_iter().map(|it| self.with_pattern(prj, it)).collect(), left }
    }

    /// Places the row; the devices that find no room stay to be placed with the next click.
    pub(super) fn place_row(&mut self, prj: &mut Project, ei: usize, tags: &[String], q: P) {
        let Row { items, left } = self.row_at(prj, ei, tags, q);
        let (ids, _) = openecraft_core::part_macros::place_devices(prj, ei, items);
        self.status = if left.is_empty() { tr_fmt!("Devices placed: {}", ids.len()) } else { tr_fmt!("Devices placed: {}, no room here for {}", ids.len(), left.len()) };
        self.set_place_tool(left);
        self.selection = ids.into_iter().collect();
    }
}

/// The free space round an item in a table of two columns: `now` where none is given by hand.
pub(super) fn clearance_row(ui: &mut egui::Ui, now: Clearances, own: &mut OwnClearances) {
    ui.label(tr("Clearances")).on_hover_text(tr("Free space round the item, kept by the checks and by what is placed beside it: that of its part, or given by hand"));
    ui.vertical(|ui| {
        let sides = [(tr("Above"), now.top, &mut own.above), (tr("Below"), now.bottom, &mut own.below), (tr("Left"), now.left, &mut own.left), (tr("Right"), now.right, &mut own.right)];
        for (title, now, side) in sides {
            let mut v = side.unwrap_or(now);
            let field = egui::DragValue::new(&mut v).speed(0.5).range(0.0..=10000.0).clamp_existing_to_range(false).prefix(format!("{title} ")).suffix(" mm");
            if ui.add(field).changed() {
                *side = Some(v);
            }
        }
        if !own.is_empty() && ui.button(tr("Clearances of the part")).clicked() {
            *own = OwnClearances::default();
        }
    });
    ui.end_row();
}

#[cfg(test)]
mod tests;
