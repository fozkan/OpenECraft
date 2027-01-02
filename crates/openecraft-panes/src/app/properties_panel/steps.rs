//! What the properties pane does to the project. Drawing only collects [`Open`] edits (typing,
//! dragging, combos and checkboxes: they stay open and become one undo step when the gesture
//! ends) and [`Step`]s (a click: one named undo step); [`apply`] writes them after the frame.
//! Everything is addressed by id and refused when the page, symbol or wire is gone or, for a
//! whole field, is no longer as it was drawn; a refused edit changes nothing.

use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::geom::{P, R};
use openecraft_core::model::wiring::WireLabel;
use openecraft_core::model::*;
use openecraft_core::netlist::Net;
use openecraft_core::parts::{self, PartsDb};
use openecraft_core::properties;
use openecraft_core::symbols::Func;
use openecraft_core::{device_boxes, harness, ops, panel, routing, strips, tables, wirenum};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeMap;

use super::super::{edit_copy, open_copy};
use super::super::plugins_ui::run_named;

fn same_p(a: P, b: P) -> bool {
    a.x.to_bits() == b.x.to_bits() && a.y.to_bits() == b.y.to_bits()
}

fn same_option_p(a: Option<P>, b: Option<P>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => same_p(a, b),
        (None, None) => true,
        _ => false,
    }
}

fn same_label(a: &WireLabel, b: &WireLabel) -> bool {
    a.kind == b.kind
        && a.along.to_bits() == b.along.to_bits()
        && same_p(a.offset, b.offset)
        && a.size.to_bits() == b.size.to_bits()
        && a.anchor == b.anchor
        && a.angle.to_bits() == b.angle.to_bits()
        && a.color == b.color
}

/// The fields of a symbol the pane edits by typing, besides its tag and its turn. The label and
/// the text of a further placement are those of its function.
#[derive(Clone, Debug)]
pub struct SymbolFields {
    pub label: String,
    pub function_text: String,
    pub pins: Vec<String>,
    pub pin_label: Option<PinLabel>,
    pub pin_ends: std::collections::BTreeMap<usize, openecraft_core::model::ConnectionEnd>,
}

impl SymbolFields {
    /// The fields of `s` as the pane shows them.
    pub fn shown(prj: &Project, s: &SymbolInst) -> SymbolFields {
        let f = prj.function_of(s);
        SymbolFields { label: f.label.clone(), function_text: f.function_text.clone(), ..SymbolFields::of(s) }
    }

    pub fn of(s: &SymbolInst) -> SymbolFields {
        SymbolFields { label: s.label.clone(), function_text: s.function_text.clone(), pins: s.pins.clone(), pin_label: s.pin_label, pin_ends: s.pin_ends.clone() }
    }

    /// Equal, the numbers compared by their bits (a number that is not a number equals itself).
    pub fn same(&self, other: &SymbolFields) -> bool {
        self.label == other.label
            && self.function_text == other.function_text
            && self.pins == other.pins
            && self.pin_ends == other.pin_ends
            && match (self.pin_label, other.pin_label) {
                (Some(a), Some(b)) => same_p(a.offset, b.offset) && a.anchor == b.anchor,
                (None, None) => true,
                _ => false,
            }
    }

    /// Writes what differs from `before` to the symbol, the label and the text to its function.
    fn put(self, before: &SymbolFields, prj: &mut Project, pi: usize, si: usize) -> Result<(), String> {
        if self.label != before.label || self.function_text != before.function_text {
            let f = function_mut(prj, pi, si)?;
            let (id, label) = (f.id, std::mem::replace(&mut f.label, self.label));
            f.function_text = self.function_text;
            openecraft_core::model::plugs::relabelled(prj, id, &label);
        }
        let s = &mut prj.pages[pi].symbols[si];
        s.pins = self.pins;
        s.pin_label = self.pin_label;
        s.pin_ends = self.pin_ends;
        Ok(())
    }
}

/// The fields of a wire the pane edits.
#[derive(Clone, Debug)]
pub struct WireFields {
    pub color: String,
    pub cross_section: String,
    pub wire_type: String,
    pub class: String,
    pub hide_labels: bool,
    pub explicit_junctions: Option<bool>,
    pub cable: String,
    pub core: String,
    pub core_offset: Option<P>,
    pub cable_offset: Option<P>,
    pub labels: Vec<WireLabel>,
}

impl WireFields {
    pub fn of(w: &Wire) -> WireFields {
        WireFields {
            color: w.color.clone(),
            cross_section: w.cross_section.clone(),
            wire_type: w.wire_type.clone(),
            class: w.class.clone(),
            hide_labels: w.hide_labels,
            explicit_junctions: w.explicit_junctions,
            cable: w.cable.clone(),
            core: w.core.clone(),
            core_offset: w.core_offset,
            cable_offset: w.cable_offset,
            labels: w.labels.clone(),
        }
    }

    /// Equal, the numbers compared by their bits (a number that is not a number equals itself).
    pub fn same(&self, other: &WireFields) -> bool {
        self.color == other.color
            && self.cross_section == other.cross_section
            && self.wire_type == other.wire_type
            && self.class == other.class
            && self.hide_labels == other.hide_labels
            && self.explicit_junctions == other.explicit_junctions
            && self.cable == other.cable
            && self.core == other.core
            && same_option_p(self.core_offset, other.core_offset)
            && same_option_p(self.cable_offset, other.cable_offset)
            && self.labels.len() == other.labels.len()
            && self.labels.iter().zip(&other.labels).all(|(a, b)| same_label(a, b))
    }

    /// The fields of wire `wi` of page `pi`, with the core it shows: that of the row of its
    /// connection (plan 2.29 PR 3b-2), else its own.
    pub fn shown(prj: &Project, pi: usize, wi: usize) -> WireFields {
        let w = &prj.pages[pi].wires[wi];
        let core = openecraft_core::line::cores_of(prj, &w.cable).into_iter().find(|c| c.0 == pi && c.1 == w.id).map_or_else(|| w.core.clone(), |c| c.2);
        WireFields { core, ..WireFields::of(w) }
    }

    /// Writes the fields onto `w` but the core, which goes onto the row of its connection
    /// ([`openecraft_core::line::assign`]).
    fn put(self, w: &mut Wire) {
        w.color = self.color;
        w.cross_section = self.cross_section;
        w.wire_type = self.wire_type;
        w.class = self.class;
        w.hide_labels = self.hide_labels;
        w.explicit_junctions = self.explicit_junctions;
        // The cable is bound again by the next commit; a cable left as it is keeps its binding.
        if w.cable != self.cable {
            w.set_cable(self.cable);
        }
        w.core_offset = self.core_offset;
        w.cable_offset = self.cable_offset;
        w.labels = self.labels;
    }
}

/// An edit of a device box.
#[derive(Clone, Debug)]
pub enum BoxEdit {
    Role(DeviceBoxRole),
    /// The device the box is an extension or a view of.
    Tag(String),
    /// The connection points a pin view shows.
    Pins(Vec<String>),
    Resize(R),
    /// Its texts in the scale of the page.
    ScaleTexts(bool),
    /// The tag of the box around it before its own.
    Nested(bool),
}

/// A page as the pane drew it: its position and its id. Old files repeat page ids, so an edit
/// is refused where the page at the position has another id, never made on the first page of the id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageRef {
    pub index: usize,
    pub id: u64,
}

impl PageRef {
    pub fn of(prj: &Project, index: usize) -> PageRef {
        PageRef { index, id: prj.pages[index].id }
    }
}

/// An edit that stays open while the user types, drags or picks from a combo, as one undo step
/// when the gesture ends. Pages, symbols and wires are given by id.
#[derive(Clone, Debug)]
pub enum Open {
    PageDescription { page: PageRef, text: String },
    /// The views placed by hand of a mounting layout page.
    MountingViews { page: PageRef, views: Vec<openecraft_core::model::FaceView> },
    /// What a mounting layout page writes and its views take from it, with the views that changed with it.
    MountingPage { page: PageRef, shows: Box<crate::app::mounting_views_ui::PageShows>, views: Option<Vec<openecraft_core::model::FaceView>> },
    /// The views placed by hand of a 3D model view page.
    ModelViews { page: PageRef, views: Vec<openecraft_core::model::ViewPlace> },
    /// What a 3D model view page writes and its views take from it, with the views that changed with it.
    ModelPage { page: PageRef, shows: Box<crate::app::mounting_views_ui::PageShows>, views: Option<Vec<openecraft_core::model::ViewPlace>> },
    /// The function text of several symbols.
    FunctionText { page: PageRef, symbols: Vec<u64>, text: String },
    Wire { page: PageRef, wire: u64, before: Box<WireFields>, after: Box<WireFields> },
    /// The number of a connection: its wires as (page, wire id).
    WireNumber { wires: Vec<(PageRef, u64)>, number: String },
    /// A connection, by its two connection points, goes to a harness (empty: none).
    ConnectionHarness { a: String, b: String, tag: String },
    Symbol { page: PageRef, symbol: u64, before: Box<SymbolFields>, after: Box<SymbolFields> },
    /// The symbol mirrored, with its wires.
    Orient { page: PageRef, symbol: u64, mirror: bool },
    Scale { page: PageRef, symbol: u64, factor: f32 },
    /// The key of a terminal (`3`, `3@2`) of the strip `tag` it was drawn with.
    TerminalKey { page: PageRef, symbol: u64, tag: String, key: String },
    TerminalLevel { page: PageRef, symbol: u64, tag: String, level: u8 },
    DeviceBox { page: PageRef, id: u64, edit: BoxEdit },
    /// The device box a connection point belongs to.
    PointBox { page: PageRef, id: u64, device_box: u64 },
    DeviceData { tag: String, before: Box<DeviceData>, after: Box<DeviceData> },
    /// The value of a property of an object, as the property grid sets it.
    Property { object: properties::Object, key: String, value: String },
    /// The value of a property frozen as a value of its own (it followed a format).
    Freeze { object: properties::Object, key: String },
    /// The value of a property for the whole project (empty: none).
    ProjectValue { key: String, value: String },
}

/// A click of the pane: one named undo step each.
#[derive(Clone, Debug)]
pub enum Step {
    /// The wires get the free cores of the cable in order.
    AssignCores { page: PageRef, wires: Vec<u64>, cable: String },
    LeaveCable { page: PageRef, wires: Vec<u64> },
    /// The connections (their two connection points) go to the harness (empty: none).
    Harness { ends: Vec<(String, String)>, tag: String },
    /// The core designation and the cable tag of a wire back to their places.
    ResetCoreLabels { page: PageRef, wire: u64 },
    /// Turns the symbol with its wires to `rot` quarter turns.
    Rotate { page: PageRef, symbol: u64, rot: u8 },
    /// Sets the value of an input of the symbol (none: its default) by the command `set_symbol_inputs` of the
    /// drawing plugin.
    SymbolInput { symbol: u64, name: String, value: Option<String> },
    /// Changes the values of a placed macro in place (none: not given any more) by the command `set_macro_values` of
    /// the drawing plugin; `library` (JSON) has the macro when the project does not keep it.
    MacroValues { macro_box: u64, values: BTreeMap<String, Option<String>>, library: Option<String> },
    /// Moves the function to the device with the complete tag.
    MoveToDevice { page: PageRef, symbol: u64, tag: String },
    /// Binds the cable shield symbol to a shield of the cable (none: the overall one) by the command
    /// `set_shield_point` of the routing plugin.
    ShieldPoint { symbol: u64, cable: String, shield: Option<u64> },
    RenumberContact { page: PageRef, symbol: u64 },
    /// Removes the part of the row `index` of the device, which must be `number`.
    /// Removes the part reference `id` with its accessories (roadmap 2.22).
    RemovePart { tag: String, id: u64 },
    AddAccessory { tag: String, number: String },
    /// The terminals `ids` of the strip (none: all) take the part of the strip again, not one of their own.
    StripPart { strip: String, ids: Option<Vec<u64>> },
    ApplyDesignations { tag: String },
    /// Runs the command `rename_symbol_device` of the devices plugin.
    RenameDevice { symbol: u64, tag: String },
    /// Runs the command `adopt_device_tag`.
    AdoptTag { symbol: u64 },
    /// Runs the command `assign_function_definition` of the properties plugin.
    FunctionDefinition { symbol: u64, key: String },
    /// Runs the command `name` of a plugin with `args`, as the PLC tab does with those of the plugin `plc`.
    Command { name: &'static str, args: serde_json::Value },
    /// A suggestion of the dictionaries chosen under a text field: `text` sets the field, the translations of
    /// `chosen` the project dictionary has not yet go into it.
    Suggestion { text: Open, chosen: openecraft_core::translation::Suggestion },
}

/// What the pane collected while it was drawn.
#[derive(Default)]
pub struct Edits {
    pub opens: Vec<Open>,
    pub steps: Vec<Step>,
}

/// What [`apply`] made of them: the messages to show.
#[derive(Default)]
pub struct Applied {
    pub notices: Vec<String>,
    pub errors: Vec<String>,
}

/// Why an edit of a field is refused: it is not as it was drawn.
pub fn changed() -> &'static str {
    tr("The object has changed in the meantime")
}

fn page_at(prj: &Project, page: PageRef) -> Result<usize, String> {
    prj.pages.get(page.index).filter(|p| p.id == page.id).map(|_| page.index).ok_or_else(|| tr_fmt!("No page with id {}", page.id))
}

fn symbol_at(prj: &Project, page: PageRef, id: u64) -> Result<(usize, usize), String> {
    let pi = page_at(prj, page)?;
    prj.pages[pi].symbols.iter().position(|s| s.id == id).map(|si| (pi, si)).ok_or_else(|| tr_fmt!("No symbol with id {}", id))
}

/// The function an edit of the label or the text of a symbol goes to: the symbol itself, at its
/// place (an old file can have its id twice), or the function of a further placement.
fn function_mut(prj: &mut Project, pi: usize, si: usize) -> Result<&mut SymbolInst, String> {
    let (id, placement) = (prj.pages[pi].symbols[si].id, prj.pages[pi].symbols[si].is_placement());
    if !placement {
        return Ok(&mut prj.pages[pi].symbols[si]);
    }
    let function = prj.editable_function(id)?;
    prj.pages.iter_mut().filter(move |p| p.symbols.iter().any(|s| s.id == function)).flat_map(|p| &mut p.symbols).find(|s| s.id == function).ok_or_else(|| tr_fmt!("No symbol with id {}", id))
}

fn wire_at(prj: &Project, page: PageRef, id: u64) -> Result<(usize, usize), String> {
    let pi = page_at(prj, page)?;
    prj.pages[pi].wires.iter().position(|w| w.id == id).map(|wi| (pi, wi)).ok_or_else(|| tr_fmt!("No wire with id {}", id))
}

fn assign_harness(prj: &mut Project, ends: &[(String, String)], tag: &str) -> Result<(), String> {
    if !tag.is_empty() && prj.harnesses.iter().all(|h| h.tag != tag) {
        return Err(tr_fmt!("No harness {}", tag));
    }
    for key in openecraft_core::netlist::keys_of(prj, ends) {
        harness::assign(prj, key.ok_or_else(|| tr("Unknown connection").to_string())?, tag);
    }
    Ok(())
}

impl Open {
    /// Makes the edit on `prj`, a copy of the project.
    fn write(self, prj: &mut Project) -> Result<(), String> {
        match self {
            Open::PageDescription { page, text } => {
                let pi = page_at(prj, page)?;
                prj.pages[pi].description = text;
            }
            Open::MountingViews { page, views } => {
                let pi = page_at(prj, page)?;
                prj.pages[pi].mounting_views = views;
            }
            Open::MountingPage { page, shows, views } => {
                let pi = page_at(prj, page)?;
                let pg = &mut prj.pages[pi];
                (pg.hide_enclosure_info, pg.hide_scale, pg.tag_legend_at) = (shows.hide_enclosure_info, shows.hide_scale, shows.legend_at);
                pg.mounting_defaults = shows.defaults;
                if let Some(views) = views {
                    pg.mounting_views = views;
                }
            }
            Open::ModelViews { page, views } => {
                let pi = page_at(prj, page)?;
                prj.pages[pi].model.placed = views;
            }
            Open::ModelPage { page, shows, views } => {
                let pi = page_at(prj, page)?;
                let pg = &mut prj.pages[pi];
                (pg.hide_enclosure_info, pg.hide_scale, pg.tag_legend_at) = (shows.hide_enclosure_info, shows.hide_scale, shows.legend_at);
                pg.model.defaults = shows.defaults;
                if let Some(views) = views {
                    pg.model.placed = views;
                }
            }
            Open::FunctionText { page, symbols, text } => {
                for id in symbols {
                    let (pi, si) = symbol_at(prj, page, id)?;
                    function_mut(prj, pi, si)?.function_text.clone_from(&text);
                }
            }
            Open::Wire { page, wire, before, after } => {
                let (pi, wi) = wire_at(prj, page, wire)?;
                if !WireFields::shown(prj, pi, wi).same(&before) {
                    return Err(changed().to_string());
                }
                let core = (after.core != before.core || after.cable != before.cable).then(|| after.core.clone());
                after.put(&mut prj.pages[pi].wires[wi]);
                if let Some(core) = core {
                    openecraft_core::line::assign(prj, &[(pi, wire, core)]);
                }
            }
            Open::WireNumber { wires, number } => {
                let mut at = Vec::new();
                for (page, id) in wires {
                    let (pi, _) = wire_at(prj, page, id)?;
                    at.push((pi, id));
                }
                wirenum::set(prj, &Net { wires: at, ..Default::default() }, &number, true);
            }
            Open::ConnectionHarness { a, b, tag } => assign_harness(prj, &[(a, b)], &tag)?,
            Open::Symbol { page, symbol, before, after } => {
                let (pi, si) = symbol_at(prj, page, symbol)?;
                if !SymbolFields::shown(prj, &prj.pages[pi].symbols[si]).same(&before) {
                    return Err(changed().to_string());
                }
                let turned = before.pin_ends != after.pin_ends;
                after.put(&before, prj, pi, si)?;
                if turned {
                    openecraft_core::netlist::ends::align_routes(prj);
                }
            }
            Open::Orient { page, symbol, mirror } => {
                let (pi, si) = symbol_at(prj, page, symbol)?;
                let rot = prj.pages[pi].symbols[si].rot;
                routing::orient(prj, pi, symbol, rot, mirror);
            }
            Open::Scale { page, symbol, factor } => {
                let (pi, _) = symbol_at(prj, page, symbol)?;
                ops::set_symbol_scale(prj, pi, symbol, factor)?;
            }
            Open::TerminalKey { page, symbol, tag, key } => {
                let (pi, si) = symbol_at(prj, page, symbol)?;
                if prj.pages[pi].symbols[si].tag != tag {
                    return Err(changed().to_string());
                }
                let terminal = if prj.pages[pi].symbols[si].is_placement() { prj.editable_function(symbol)? } else { symbol };
                panel::set_terminal_key(prj, &tag, terminal, &key)?;
            }
            Open::TerminalLevel { page, symbol, tag, level } => {
                let (pi, si) = symbol_at(prj, page, symbol)?;
                if prj.pages[pi].symbols[si].tag != tag {
                    return Err(changed().to_string());
                }
                let terminal = strips::terminal_at(prj, pi, si).ok_or_else(|| tr_fmt!("No symbol with id {}", symbol))?;
                panel::refitting(prj, &tag, |prj| strips::set_level(prj, &tag, &terminal, level))?;
            }
            Open::DeviceBox { page, id, edit } => {
                let pi = page_at(prj, page)?;
                match edit {
                    BoxEdit::Role(role) => device_boxes::set_role(prj, pi, id, role)?,
                    BoxEdit::Tag(tag) => device_boxes::set_tag(prj, pi, id, &tag),
                    BoxEdit::Pins(pins) => device_boxes::show_pins(prj, pi, id, &pins)?,
                    BoxEdit::Resize(to) => device_boxes::resize(prj, pi, id, to)?,
                    BoxEdit::ScaleTexts(on) => device_boxes::set_scale_texts(prj, pi, id, on)?,
                    BoxEdit::Nested(nested) => device_boxes::nest(prj, pi, id, nested)?,
                }
            }
            Open::PointBox { page, id, device_box } => {
                let pi = page_at(prj, page)?;
                device_boxes::assign(prj, pi, id, device_box)?;
            }
            Open::DeviceData { tag, before, after } => {
                if prj.devices.get(&tag).cloned().unwrap_or_default() != *before {
                    return Err(changed().to_string());
                }
                prj.devices.insert(tag, *after);
            }
            Open::Property { object, key, value } => tables::set_property(prj, &object, &key, &value)?,
            Open::Freeze { object, key } => properties::freeze(prj, &object, &key).map(|_| ())?,
            Open::ProjectValue { key, value } => properties::set_project_default(prj, &key, &value)?,
        }
        Ok(())
    }

    /// The error of the edit is no message for the user: the control that makes it is only
    /// shown where it cannot fail.
    fn quiet(&self) -> bool {
        matches!(self, Open::Scale { .. })
    }
}

/// Makes `open` as an edit that stays open.
pub fn open_edit(session: &mut Session, open: Open) -> Result<(), String> {
    open_copy(session, |prj| open.write(prj))
}

/// Runs the click `step` as one undo step (an edit still open is committed first). Gives the
/// message to show for it, if any; a step that is refused gives the reason and changes nothing.
pub fn properties_step(session: &mut Session, plugins: &Plugins, parts_db: &PartsDb, step: Step) -> Result<Option<String>, String> {
    match step {
        Step::AssignCores { page, wires, cable } => {
            let total = wires.len();
            let mut n = 0;
            edit_copy(session, "assign_wires_to_cable", |prj| {
                let pi = page_at(prj, page)?;
                for &id in &wires {
                    wire_at(prj, page, id)?;
                }
                if prj.cable(&cable).is_none() {
                    return Err(tr_fmt!("No cable {}", cable));
                }
                n = ops::assign_cores(prj, pi, &wires.iter().copied().collect(), &cable);
                Ok(())
            })?;
            Ok(Some(tr_fmt!("{} of {} wires assigned to cores of {}", n, total, cable)))
        }
        Step::LeaveCable { page, wires } => edit_copy(session, "remove_wires_from_cable", |prj| {
            let mut cores = Vec::new();
            for id in wires {
                let (pi, wi) = wire_at(prj, page, id)?;
                prj.pages[pi].wires[wi].set_cable("");
                cores.push((pi, id, String::new()));
            }
            openecraft_core::line::assign(prj, &cores);
            Ok(())
        })
        .map(|()| None),
        Step::Harness { ends, tag } => {
            // The command trims the tag: a harness with blanks around its own is out of its reach.
            if tag == tag.trim() && plugins.command("assign_harness").is_some() {
                let keys = openecraft_core::netlist::keys_of(&session.prj, &ends).into_iter().map(|k| k.map(|k| k.to_string())).collect::<Option<Vec<_>>>().ok_or_else(|| tr("Unknown connection").to_string())?;
                run_named(session, plugins, "assign_harness", serde_json::json!({ "harness": tag, "connections": keys.join(";") }))?;
            } else {
                edit_copy(session, "assign_connections_to_harness", |prj| assign_harness(prj, &ends, &tag))?;
            }
            Ok(Some(if tag.is_empty() { tr_fmt!("{} connections removed from their harness", ends.len()) } else { tr_fmt!("{} connections assigned to {}", ends.len(), tag) }))
        }
        Step::ResetCoreLabels { page, wire } => edit_copy(session, "reset_core_labels", |prj| {
            let (pi, wi) = wire_at(prj, page, wire)?;
            let w = &mut prj.pages[pi].wires[wi];
            w.core_offset = None;
            w.cable_offset = None;
            Ok(())
        })
        .map(|()| None),
        Step::Rotate { page, symbol, rot } => edit_copy(session, "rotate_symbol", |prj| {
            let (pi, si) = symbol_at(prj, page, symbol)?;
            let mirror = prj.pages[pi].symbols[si].mirror;
            routing::orient(prj, pi, symbol, rot, mirror);
            Ok(())
        })
        .map(|()| None),
        Step::MoveToDevice { page, symbol, tag } => edit_copy(session, "move_function_to_device", |prj| {
            let (pi, si) = symbol_at(prj, page, symbol)?;
            let s = prj.pages[pi].symbols[si].clone();
            // A terminal with a level of its own moves to another strip only where its level is free there.
            if prj.symbol(&s.sym).is_some_and(|d| s.func(&d) == Func::Terminal) {
                strips::check_strip_change(prj, pi, si, &tag)?;
            }
            openecraft_core::placement_ops::retag(prj, symbol, &tag).map(|_| ())
        })
        .map(|()| None),
        Step::RenumberContact { page, symbol } => edit_copy(session, "renumber_contact", |prj| {
            let (pi, si) = symbol_at(prj, page, symbol)?;
            let s = &prj.pages[pi].symbols[si];
            let Some(Func::Aux(kind)) = prj.symbol(&s.sym).map(|d| s.func(&d)) else { return Err(tr_fmt!("No symbol with id {}", symbol)) };
            let pins = ops::next_contact_pins(prj, &s.tag, kind, Some(s.id));
            prj.pages[pi].symbols[si].pins = pins;
            Ok(())
        })
        .map(|()| None),
        Step::RemovePart { tag, id } => edit_copy(session, "remove_device_part", |prj| {
            let data = prj.devices.get_mut(&tag).ok_or_else(|| changed().to_string())?;
            match openecraft_core::model::part_refs::remove(&mut data.parts, id).is_empty() {
                true => Err(changed().to_string()),
                false => Ok(()),
            }
        })
        .map(|()| None),
        Step::AddAccessory { tag, number } => edit_copy(session, "add_device_accessory", |prj| parts::add_accessory(prj, parts_db, &tag, &number, 1).map(|_| ())).map(|()| None),
        Step::StripPart { strip, ids } => super::super::windows::set_terminal_part(session, parts_db, &strip, ids.as_deref(), None),
        Step::ApplyDesignations { tag } => edit_copy(session, "apply_part_designations", |prj| {
            parts::apply_designations(prj, Some(parts_db), &tag);
            Ok(())
        })
        .map(|()| None),
        Step::SymbolInput { symbol, name, value } => run_named(session, plugins, "set_symbol_inputs", serde_json::json!({ "id": symbol, "values": { name: value } })).map(|_| None),
        Step::ShieldPoint { symbol, cable, shield } => run_named(session, plugins, "set_shield_point", serde_json::json!({ "id": symbol, "cable": cable, "shield": shield })).map(|_| None),
        Step::MacroValues { macro_box, values, library } => {
            let done = run_named(session, plugins, "set_macro_values", serde_json::json!({ "macro_box": macro_box, "values": values, "macro": library.unwrap_or_default() }))?;
            let title = |key: &str| properties::valid_key(&session.prj, key).map_or(key.to_string(), |d| d.title().to_string());
            let text = |o: &serde_json::Value, key: &str| o[key].as_str().unwrap_or_default().to_string();
            let lost: Vec<String> = done["overwritten"].as_array().into_iter().flatten().map(|o| format!("{} {}: {}", text(o, "device"), title(&text(o, "property")), text(o, "value")).trim().to_string()).collect();
            let mut notes = Vec::new();
            if !lost.is_empty() {
                notes.push(tr_fmt!("The macro wrote over values changed by hand: {}", lost.join("; ")));
            }
            let left: Vec<u64> = done["left"].as_array().into_iter().flatten().filter_map(serde_json::Value::as_u64).collect();
            if !left.is_empty() {
                notes.push(tr_fmt!("Did not follow the new values, check them: {}", left_items(&session.prj, &left)));
            }
            Ok((!notes.is_empty()).then(|| notes.join("\n")))
        }
        Step::RenameDevice { symbol, tag } => run_named(session, plugins, "rename_symbol_device", serde_json::json!({ "id": symbol, "new_tag": tag })).map(|_| None),
        Step::AdoptTag { symbol } => run_named(session, plugins, "adopt_device_tag", serde_json::json!({ "id": symbol })).map(|_| None),
        Step::FunctionDefinition { symbol, key } => run_named(session, plugins, "assign_function_definition", serde_json::json!({ "id": symbol, "function": key })).map(|_| None),
        Step::Command { name, args } => run_named(session, plugins, name, args).map(|_| None),
        Step::Suggestion { text, chosen } => edit_copy(session, "take_translation_suggestion", |prj| {
            text.write(prj)?;
            openecraft_core::translation::take(&mut prj.languages, &chosen);
            Ok(())
        })
        .map(|()| None),
    }
}

/// What `left` of `set_macro_values` lists, to read: the symbols by their designations, wires and
/// graphics by their number.
fn left_items(prj: &Project, left: &[u64]) -> String {
    let symbols = prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| left.contains(&s.id));
    let mut out: Vec<String> = symbols.map(|s| if s.label.is_empty() { s.tag.to_string() } else { format!("{}:{}", s.tag, s.label) }).collect();
    let others = left.len() - out.len();
    if others > 0 {
        out.push(tr_fmt!("wires and graphics changed by hand ({})", others));
    }
    out.join("; ")
}

/// Writes what the pane collected: the open edits, then the steps. Every refusal is an error of
/// its own; what was refused changed nothing.
pub fn apply(session: &mut Session, plugins: &Plugins, parts_db: &PartsDb, edits: Edits) -> Applied {
    let mut done = Applied::default();
    for open in edits.opens {
        let quiet = open.quiet();
        if let Err(e) = open_edit(session, open) {
            if quiet {
                log::warn!("{e}");
            } else {
                done.errors.push(e);
            }
        }
    }
    for step in edits.steps {
        match properties_step(session, plugins, parts_db, step) {
            Ok(notice) => done.notices.extend(notice),
            Err(e) => done.errors.push(e),
        }
    }
    done
}

#[cfg(test)]
mod tests;
