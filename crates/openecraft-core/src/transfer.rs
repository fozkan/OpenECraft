//! Copying pages and objects from one project into another (dragging them between
//! the windows of two projects). The copies get new ids of the target and are drawn
//! in the target's standard: symbols, parts, plot frames, title blocks, report schemes
//! and layers are looked up in the target by their key, and the target's own
//! definitions are never replaced. Only a definition the target lacks is copied from
//! the source with the objects that use it. The source is not changed.
//!
//! Pages keep their content (terminal designations, fixed wire numbers; the other wire
//! numbers are cleared until the wires are numbered in the target): a device, terminal
//! strip, plug or cable whose tag the target uses already gets a new tag on all copied
//! pages at once. Objects are pasted as by the clipboard. Pages and objects follow the
//! same rules for project options, PLC stations and property definitions.

use openecraft_i18n::{tr, tr_fmt};
use crate::geom::P;
use crate::model::*;
use crate::model::plc_hw::{BusSystem, Station};
use crate::ops::{self, Clip};
use crate::subproject::tags_of;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

pub mod adapt;
pub use adapt::{preview, Adapt, PageAdapt, Preview};

/// What a copy added to the target. The definitions are those the target lacked and
/// that came from the source with the objects that use them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Copied {
    /// The new pages, in their order.
    pub pages: Vec<u64>,
    /// The new objects on them, or on the target page.
    pub objects: BTreeSet<u64>,
    /// Keys of the symbols that came along.
    pub symbols: Vec<String>,
    /// Numbers of the parts that came along.
    pub parts: Vec<String>,
    /// Names of the plot frames that came along.
    pub frames: Vec<String>,
    /// Names of the title blocks that came along.
    pub title_blocks: Vec<String>,
    /// Names of the report schemes that came along.
    pub schemes: Vec<String>,
    /// Names of the report definitions that came along with their pages.
    pub report_defs: Vec<String>,
    /// Keys of the page types that came along.
    pub page_types: Vec<String>,
    /// Names of the layers that came along.
    pub layers: Vec<String>,
    /// Names of the line types that came along with shapes and layers that use them.
    pub line_types: Vec<String>,
    /// Names of the macros with parameters that came along with their macro boxes.
    pub macros: Vec<String>,
    /// Names of the connection classes that came along with wires of the class.
    pub connection_classes: Vec<String>,
    /// Names of the project options that came along with content of the pages.
    pub options: Vec<String>,
    /// Names of the options that came along without their configurator condition: it
    /// names options of the configurator the target lacks, or does not hold there.
    pub unconditioned: Vec<String>,
    /// Names of the bus systems that came along with PLC stations.
    pub networks: Vec<String>,
    /// Keys of the property definitions that came along with values that use them.
    pub properties: Vec<String>,
    /// Device and cable tags of the copies that the target used, with the tags the
    /// copies got; also the PLC stations whose name the target used for another one.
    pub renamed: Vec<(String, String)>,
    /// The device and cable tags of the copied pages with those of the copies.
    pub tags: BTreeMap<String, String>,
    /// Files of reference drawings that lost their link: relative to a project folder
    /// that is not known.
    pub unlinked: Vec<String>,
}

impl Copied {
    /// How many definitions were copied because the target lacked them.
    pub fn definitions(&self) -> usize {
        self.symbols.len() + self.parts.len() + self.frames.len() + self.title_blocks.len() + self.schemes.len() + self.report_defs.len() + self.page_types.len() + self.layers.len() + self.line_types.len() + self.macros.len() + self.connection_classes.len() + self.options.len() + self.networks.len() + self.properties.len()
    }
}

/// Whether pages of this kind can be copied into another project: not those that show
/// objects of their own project (panel layout, buildings).
pub fn copies(kind: PageKind) -> bool {
    !matches!(kind, PageKind::Mounting(_) | PageKind::Drilling(_) | PageKind::Model(_) | PageKind::InstallationPlan(_))
}

/// The objects `sel` of page `page_i` of `from` as a clip for `to`: with the data of
/// their devices, cables, parts and strips (property rows as text values), and with the
/// symbol definitions only that `to` cannot draw from its own library.
fn clip_for(from: &Project, page_i: usize, sel: &BTreeSet<u64>, to: &Project) -> Clip {
    let mut clip = ops::copy_with_data(from, page_i, sel);
    clip.symbol_defs.retain(|d| to.symbol(&d.key).is_none());
    clip
}

/// Copies the line types of `from` named in `used` that `to` lacks; with an entry of the name
/// of its own `to` draws the lines in its own.
fn copy_line_types<'a>(from: &Project, to: &mut Project, used: impl Iterator<Item = &'a String>, copied: &mut Copied) {
    for name in used.filter(|n| !n.is_empty()) {
        if crate::graphics::find_line_type(&to.line_types, name).is_some() {
            continue;
        }
        if let Some(t) = from.line_types.iter().find(|t| &t.name == name) {
            to.line_types.push(t.clone());
            copied.line_types.push(name.clone());
        }
    }
}

/// Copies the layers of `from` named in `used` that `to` lacks, with their line types.
fn copy_layers<'a>(from: &Project, to: &mut Project, used: impl Iterator<Item = &'a String>, copied: &mut Copied) {
    for name in used.filter(|n| !n.is_empty()) {
        if to.layers.iter().any(|l| &l.name == name) {
            continue;
        }
        if let Some(layer) = from.layers.iter().find(|l| &l.name == name) {
            copy_line_types(from, to, std::iter::once(&layer.line_type_name), copied);
            to.layers.push(layer.clone());
            copied.layers.push(name.clone());
        }
    }
}

/// Copies the connection classes of `from` named in `used` (by wires and connection
/// definition points) that `to` lacks.
fn copy_classes<'a>(from: &Project, to: &mut Project, used: impl Iterator<Item = &'a String>, copied: &mut Copied) {
    for name in used {
        if to.connection_class(name).is_some() {
            continue;
        }
        if let Some(class) = from.connection_class(name) {
            to.connection_classes.push(class.clone());
            copied.connection_classes.push(name.clone());
        }
    }
}

/// Copies the macros with parameters of `from` placed on `page` that `to` lacks, each as the standards of `from` give
/// it. One a standard of `to` has is that of `to`.
fn copy_macros(from: &Project, to: &mut Project, page: &Page, copied: &mut Copied) {
    for b in &page.macro_boxes {
        if to.library_component_class(&b.name).is_none() {
            // One without parameters is only kept for a configuration, which does not come along.
            if let Some(m) = from.library_component_class(&b.name).filter(|m| m.is_class()) {
                to.component_classes.push(m.clone().into());
                copied.macros.push(b.name.clone());
            }
        }
    }
}

/// The layers the items of a clip are on, texts of symbols and wires too.
fn clip_layers(clip: &Clip) -> impl Iterator<Item = &String> {
    clip.texts.iter().map(|t| &t.layer)
        .chain(clip.shapes.iter().map(|s| &s.layer))
        .chain(clip.dimensions.iter().map(|d| &d.layer))
        .chain(clip.images.iter().map(|i| &i.layer))
        .chain(clip.symbols.iter().flat_map(crate::graphics::symbol_text_layers))
        .chain(clip.wires.iter().flat_map(crate::graphics::wire_text_layers))
}

/// The layers the items of a page are on, texts of symbols and wires too.
fn page_layers(pg: &Page) -> impl Iterator<Item = &String> {
    let g = pg.graphics();
    pg.texts.iter().map(|t| &t.layer)
        .chain(g.shapes().iter().map(|s| &s.layer))
        .chain(g.dimensions().iter().map(|d| &d.layer))
        .chain(g.images().iter().map(|i| &i.layer))
        .chain(pg.symbols.iter().flat_map(crate::graphics::symbol_text_layers))
        .chain(pg.wires.iter().flat_map(crate::graphics::wire_text_layers))
}

/// Copies the title block `name`, the one the standards of `from` find, when `to` has none of that name.
fn copy_title_block(from: &Project, to: &mut Project, name: &str, copied: &mut Copied) {
    if name.is_empty() || crate::forms::names(to).iter().any(|n| n == name) {
        return;
    }
    if let Some(form) = from.library_title_block(name) {
        to.forms.title_blocks.push(form.clone());
        copied.title_blocks.push(name.to_string());
    }
}

/// Copies the plot frame, title block, report definition and report scheme a page names when `to` has
/// none of that name; with the name of its own `to` draws the page in its own. The frame
/// is the one `from`'s standards find. A report scheme is one of the page's report kind.
fn copy_page_forms(from: &Project, to: &mut Project, page: &Page, copied: &mut Copied) {
    if !page.frame.is_empty() && !crate::frame::names(to).contains(&page.frame) {
        if let Some(frame) = from.library_plot_frame(&page.frame) {
            to.forms.frames.push(frame.clone());
            copied.frames.push(frame.name.clone());
            copy_title_block(from, to, &frame.title_block, copied);
        }
    }
    copy_title_block(from, to, &page.title_block, copied);
    if let PageKind::Report(kind) = page.kind {
        let frozen = page.report.as_ref().is_some_and(|r| r.frozen.is_some());
        if !frozen && to.library_report_definition(kind.as_str()).is_none() {
            if let Some(d) = from.library_report_definition(kind.as_str()) {
                to.forms.report_defs.push(d.clone());
                copied.report_defs.push(d.name.clone());
            }
        }
    }
    let scheme = page.report.as_ref().map(|r| r.scheme.as_str()).unwrap_or_default();
    if let (PageKind::Report(kind), false) = (page.kind, scheme.is_empty()) {
        if to.library_report_scheme(kind, scheme).is_none() {
            if let Some(s) = from.library_report_scheme(kind, scheme) {
                to.forms.schemes.push(s.clone());
                copied.schemes.push(s.name.clone());
            }
        }
    }
}

/// Copies the page type of the project `from` that `page` names when `to` has none of that key.
fn copy_page_type(from: &Project, to: &mut Project, page: &Page, copied: &mut Copied) {
    if page.type_key.is_empty() || to.page_types.iter().any(|t| t.key == page.type_key) {
        return;
    }
    if let Some(t) = from.page_types.iter().find(|t| t.key == page.type_key) {
        to.page_types.push(t.clone());
        copied.page_types.push(t.key.clone());
    }
}

/// Copies the symbols the pages use and the parts `parts` that `to` lacks from `from`.
fn copy_library(from: &Project, to: &mut Project, pages: &crate::model::PageList, parts: &BTreeSet<String>, copied: &mut Copied) {
    let keys: BTreeSet<&str> = pages.iter().flat_map(|p| p.symbols.iter()).map(|s| crate::symlib::library_key(&s.sym)).collect();
    for key in keys {
        if to.symbol(key).is_some() {
            continue;
        }
        // Also one that only a standard of the source holds; a shipped key is drawn by the standards of the target.
        if let Some(def) = crate::symlib::project_symbol(from, key).filter(|_| key.starts_with(crate::symlib::PREFIX)) {
            // Its place in the order of the source says nothing here.
            to.symbols.push(crate::symlib::UserSymbol { sort_key: String::new(), ..def.clone() });
            copied.symbols.push(key.to_string());
        }
    }
    // A variant comes with the bases `to` lacks, also one `to` has already (roadmap 2.22).
    for number in parts {
        let added = openecraft_parts::variant::push_with_bases(&mut to.parts, number, &|n| from.parts.iter().find(|p| p.number == n).cloned());
        copied.parts.extend(added);
    }
}

/// A path of a reference drawing relative to the folder of its project.
fn relative(path: &str) -> bool {
    !path.is_empty() && !Path::new(path).is_absolute() && !path.starts_with(['/', '\\']) && path.get(1..2) != Some(":")
}

/// `path` with its `.` and `..` resolved by name.
fn plain_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir if matches!(out.components().next_back(), Some(Component::Normal(_))) => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// The folders the reference drawings of the source and of the target are relative to
/// (`ref_drawing::base_folder` of their files): `None` for a project without a folder.
#[derive(Clone, Copy, Debug, Default)]
pub struct Folders<'a> {
    pub from: Option<&'a Path>,
    pub to: Option<&'a Path>,
}

/// A folder as an absolute path (`""`: the current folder), `None` where that is not known.
fn absolute(folder: &Path) -> Option<PathBuf> {
    let folder = if folder.as_os_str().is_empty() { Path::new(".") } else { folder };
    let full = plain_path(&std::path::absolute(folder).ok()?);
    full.is_absolute().then_some(full)
}

/// The path a reference drawing of the source keeps in the target: a relative one
/// rebased onto the target's folder, or absolute for a target without a folder; `None`
/// when the source's folder is not known.
fn rebased(path: &str, folders: Folders) -> Option<String> {
    if !relative(path) {
        return Some(path.to_string());
    }
    let file = plain_path(&absolute(folders.from?)?.join(path));
    Some(crate::ref_drawing::stored_path(&file, folders.to.and_then(absolute).as_deref()))
}

/// The source with the chosen pages only, changed as `plan` says, the device and cable tags `to`
/// uses renamed on all of them at once (one rename against the target's tags of before the copy, marked
/// there as given automatically), and the property rows of the pages and their objects as text values.
fn staged(from: &Project, pages: &[usize], to: &mut Project, plan: &adapt::Plan, copied: &mut Copied) -> Result<Project, String> {
    let mut stage = from.without_pages();
    stage.pages = pages.iter().map(|&i| from.pages[i].clone()).collect();
    // Copied whole: what an option switches off is in effect until the target has its options.
    stage.pages.iter_mut().for_each(Page::switch_all_on);
    crate::placements::detach_lone(&mut stage.pages.iter_mut().flat_map(|p| &mut p.symbols).collect::<Vec<_>>(), from, crate::properties::row_texts);
    let tags = tags_of(&stage.pages);
    // A device with nothing but rows has no entry of its own.
    for t in &tags {
        if !stage.devices.contains_key(t) && stage.device_id(t).is_some_and(|id| stage.property_rows.has_object(id)) {
            stage.devices.insert(t.clone(), Default::default());
        }
    }
    plan.apply(from, &mut stage, to, copied)?;
    stage.pages = crate::properties::pages_with_rows(&stage).into_owned();
    stage.devices = crate::properties::devices_with_rows(&stage).into_owned();
    stage.cables = crate::properties::cables_with_rows(&stage).into_owned();
    Ok(stage)
}

/// The name the page `page` copied to position `at` of `to` gets: its number within its
/// section (`local`) in the section it comes into, or the next free one there (with page
/// numbers per designation: among the pages of its designation), and whether that is a new number.
fn page_name(to: &Project, at: usize, local: &str, page: &Page) -> (String, bool) {
    let section = crate::sections::section_at(to, at);
    let name = format!("{}{local}", crate::sections::prefix(to, section));
    if local.is_empty() || crate::sections::name_taken(to, &name, page) {
        (crate::sections::next_page_name_like(to, section, page), true)
    } else {
        (name, false)
    }
}

/// A name of a PLC station that `to` has none of: `name` with a number.
fn free_station_name(to: &Project, name: &str) -> String {
    (2..).map(|n| format!("{name} {n}")).find(|n| !to.plc.stations.iter().any(|s| &s.name == n)).unwrap_or_default()
}

/// The device tags of the copies in the target (`copied`) and the tags the target used
/// that they replaced (`renamed`): which head devices of PLC stations came along.
#[derive(Default)]
struct Heads {
    copied: BTreeSet<String>,
    renamed: BTreeMap<String, String>,
}

/// The PLC stations of the source taken into the target: their IDs there by their IDs in the source.
#[derive(Default)]
struct Stations(BTreeMap<u64, u64>);

impl Stations {
    /// The ID in `to` of the station `id` of `from` that a copied PLC card is on.
    /// The station comes along when `to` has none like it: under its name, or under a
    /// free one where `to`'s station of that name is another (so that the card joins no
    /// station of the target). A station like it that an earlier copy brought along is
    /// taken again. Its bus system comes along when `to` lacks it, its controller like
    /// the card's station, and its head device is kept when it came along or `to` has no
    /// other device of that tag. `None`: no station of that ID in `from`.
    fn take(&mut self, from: &Project, to: &mut Project, id: u64, heads: &Heads, copied: &mut Copied) -> Option<u64> {
        if let Some(n) = self.0.get(&id) {
            return Some(*n);
        }
        let source = from.plc.station_by_id(id)?;
        let name = source.name.as_str();
        // A station that is its own controller's controller loses that controller.
        self.0.insert(id, 0);
        // The bus system of that name in `to`, or the source's under a new ID.
        let bus = match from.plc.bus(source.bus) {
            Some(net) if to.plc.network(&net.name).is_none() => {
                let id = to.new_id();
                to.plc.networks.push(BusSystem { id, ..net.clone() });
                copied.networks.push(net.name.clone());
                id
            }
            Some(net) => to.plc.bus_id(&net.name),
            None => 0,
        };
        // The configuration project of that name in `to`, or the source's under a new ID.
        let configuration = match from.plc.configurations.iter().find(|c| source.configuration != 0 && c.id == source.configuration) {
            Some(c) => match to.plc.configuration(&c.name) {
                Some(have) => have.id,
                None => {
                    let id = to.new_id();
                    to.plc.configurations.push(crate::model::plc_hw::Configuration { id, ..c.clone() });
                    id
                }
            },
            None => 0,
        };
        let controller = self.take(from, to, source.controller, heads, copied).unwrap_or(0);
        let tag = heads.renamed.get(source.tag.as_str()).map_or(source.tag.as_str(), |t| t.as_str()).into();
        let station = Station { controller, tag, bus, configuration, racks: from.plc.named(source).racks, ..source.clone() };
        // Alike apart from the ID, which is each project's own, and the racks, which the cards make by number.
        let alike = |x: &&Station| Station { id: x.id, name: x.name.clone(), tag: x.tag.clone(), racks: x.racks.clone(), ..station.clone() } == **x;
        let same = to.plc.stations.iter().find(|x| x.name == name);
        let taken = match same {
            Some(same) if Station { id: same.id, racks: same.racks.clone(), ..station.clone() } == *same => same.id,
            _ => match to.plc.stations.iter().filter(alike).min_by_key(|x| x.name != name) {
                Some(x) => x.id,
                None => {
                    let new = if same.is_some() { free_station_name(to, name) } else { name.to_string() };
                    let other_head = !heads.copied.contains(station.tag.as_str()) && (to.devices.contains_key(station.tag.as_str()) || to.device_id(&station.tag).is_some());
                    let tag = if other_head { Default::default() } else { station.tag.clone() };
                    let id = to.new_id();
                    to.plc.stations.push(Station { id, name: new, tag, ..station });
                    id
                }
            },
        };
        let taken_name = to.plc.station_name(taken).to_string();
        if taken_name != name {
            copied.renamed.push((name.to_string(), taken_name));
        }
        self.0.insert(id, taken);
        Some(taken)
    }
}

/// Copies the device, strip, plug, PLC card and cable data of the staged pages into `to`;
/// returns the numbers of the parts they name. A PLC card's station comes along as
/// [`Stations::take`] says.
fn copy_device_data(stage: &Project, to: &mut Project, copied: &mut Copied) -> BTreeSet<String> {
    let tags = tags_of(&stage.pages);
    // The stations of the stage name their head devices by the new tags already.
    let heads = Heads { copied: tags.iter().cloned().collect(), renamed: BTreeMap::new() };
    // The parts of the areas of terminal strips stand at their main terminals.
    let mut parts: BTreeSet<String> = stage.pages.iter().flat_map(|p| &p.symbols).map(|s| s.area_part.clone()).filter(|n| !n.is_empty()).collect();
    let mut stations = Stations::default();
    for t in &tags {
        if let Some(d) = stage.devices.get(t) {
            parts.extend(d.parts.iter().map(|p| p.number.clone()));
            let mut d = d.clone();
            crate::model::part_refs::renew(&mut d.parts, &mut || to.new_id());
            to.devices.insert(t.clone(), d);
        }
        if let Some(s) = stage.strips.get(t) {
            to.strips.insert(t.clone(), s.clone());
        }
        if let Some(p) = stage.plugs.get(t) {
            // The counterpart is a device of the other project.
            to.plugs.insert(t.clone(), crate::model::plugs::PlugData { mate: None, ..p.clone() });
        }
        if let Some(card) = stage.plc_cards.get(t) {
            // An ID of `stage` means nothing in `to`: the rack goes by its number.
            let mut card = PlcCard { rack: 0, rack_number: stage.plc.card_rack(card).to_string(), ..card.clone() };
            card.station = stations.take(stage, to, card.station, &heads, copied).unwrap_or(0);
            to.plc_cards.insert(t.clone(), card);
        }
    }
    to.settle_racks();
    for c in stage.cables.iter().filter(|c| tags.contains(&c.tag)) {
        if !c.part.is_empty() {
            parts.insert(c.part.clone());
        }
        let id = to.new_id();
        let mut cable = Cable { id, ..c.clone() };
        // Its cores keep their connections until the symbols they name have their new ids.
        cable.renew_ids(|_| true, || to.new_id());
        to.cables.push(cable);
    }
    to.migrate_shields();
    parts
}

/// Copies the definitions of the properties of `from` that the value keys `keys` name and
/// `to` does not know.
fn copy_properties<'a>(from: &Project, to: &mut Project, keys: impl Iterator<Item = &'a String>, copied: &mut Copied) {
    let used: BTreeSet<&str> = keys.map(|k| crate::properties::split_key(k).0).collect();
    let known: BTreeSet<String> = crate::schema::Schema::of(to).iter().map(|d| d.key.clone()).collect();
    let properties: Vec<_> = from.property_db.properties.iter().filter(|d| used.contains(d.key.as_str()) && !known.contains(&d.key)).cloned().collect();
    if properties.is_empty() {
        return;
    }
    copied.properties.extend(properties.iter().map(|d| d.key.clone()));
    crate::properties::merge_library(to, crate::properties::Library { properties, ..Default::default() });
}

/// Content of project options on the pages and items `ids`: refused when the target has the option
/// of that name switched the other way (what is shown would be hidden there, what is hidden shown).
fn check_options(from: &Project, ids: &BTreeSet<u64>, to: &Project) -> Result<(), String> {
    for o in from.model_options.options.iter().filter(|o| o.members.iter().any(|id| ids.contains(id))) {
        if to.model_options.get(&o.name).is_some_and(|t| t.active != o.active) {
            return Err(if o.active { tr_fmt!("Activate option {} in the target project first", o.name) } else { tr_fmt!("Activate option {} first: it hides content of these pages", o.name) });
        }
    }
    Ok(())
}

/// The options of `from` take the copies (`new`: old id to new id) of their members
/// along: into the target's option of that name, or into a copy of the option.
fn copy_options(from: &Project, to: &mut Project, new: &BTreeMap<u64, u64>, copied: &mut Copied) {
    for o in &from.model_options.options {
        let copy = |id: u64| new.get(&id).copied();
        if !o.members.iter().any(|id| copy(*id).is_some()) {
            continue;
        }
        match to.model_options.options.iter_mut().find(|t| t.name == o.name) {
            Some(t) => t.take_members(o, copy),
            None => {
                // A condition on configurator options the target lacks would fail there
                // (every clause is looked at), one that says otherwise would switch the copies.
                let names_known = o.condition.split('&').all(|c| c.trim().is_empty() || to.configuration.holds(c).is_ok());
                let condition = if names_known && to.configuration.holds(&o.condition) == Ok(o.active) { o.condition.clone() } else { String::new() };
                if condition.is_empty() && !o.condition.trim().is_empty() {
                    copied.unconditioned.push(o.name.clone());
                }
                let mut taken = crate::options::ModelOption { members: Default::default(), sections: Default::default(), condition, ..o.clone() };
                taken.take_members(o, copy);
                to.model_options.options.push(taken);
                copied.options.push(o.name.clone());
            }
        }
    }
}

/// Copies the pages `pages` (ids) of `from` into `to`, inserted at position `at`
/// (clamped) in their order. Pages of the panel layout and of buildings are refused:
/// they show objects of their project. A reference drawing linked relative to the
/// source's folder is linked relative to the target's (`folders`), or by its absolute
/// path for a target without a folder; without the source's folder it loses its link.
pub fn copy_pages_between(from: &Project, pages: &[u64], to: &mut Project, at: usize, folders: Folders) -> Result<Copied, String> {
    let chosen = pages.iter().map(|id| from.pages.iter().position(|p| p.id == *id).ok_or_else(|| tr_fmt!("No page with id {}", id))).collect::<Result<Vec<_>, _>>()?;
    copy_pages_at(from, &chosen, to, at, Some(folders))
}

/// Duplicates the pages `pages` (places) of `prj`, inserted at position `at` (clamped;
/// `None`: after the last of them) in their order, as a copy into the same project: the copies get free page names and
/// their devices, strips, plugs and cables new tags by the project's numbering, so that
/// their cross references stay among the copies. Pages are addressed by their place,
/// so that projects whose pages share ids or names are copied too.
pub fn duplicate_pages(prj: &mut Project, pages: &[usize], at: Option<usize>) -> Result<Copied, String> {
    duplicate_pages_adapted(prj, pages, at, &Adapt::default())
}

/// [`duplicate_pages`] with the changes `adapt` on the way.
pub fn duplicate_pages_adapted(prj: &mut Project, pages: &[usize], at: Option<usize>, adapt: &Adapt) -> Result<Copied, String> {
    let at = at.unwrap_or_else(|| pages.iter().max().map_or(prj.pages.len(), |i| i + 1));
    let from = prj.clone();
    copy_pages_adapted(&from, pages, prj, at, None, adapt)
}

/// Copies the pages at the places `chosen` of `from` into `to`, as
/// [`copy_pages_between`]; `folders: None` for a copy within the project, whose
/// reference drawings keep their paths.
pub fn copy_pages_at(from: &Project, chosen: &[usize], to: &mut Project, at: usize, folders: Option<Folders>) -> Result<Copied, String> {
    copy_pages_adapted(from, chosen, to, at, folders, &Adapt::default())
}

/// [`copy_pages_at`] with the changes `adapt` on the way (roadmap F02.4). After an error `to` can
/// be changed in part: an edit runs it on a copy.
pub fn copy_pages_adapted(from: &Project, chosen: &[usize], to: &mut Project, at: usize, folders: Option<Folders>, adapt: &Adapt) -> Result<Copied, String> {
    if chosen.is_empty() {
        return Err(tr("Choose the pages to copy").into());
    }
    for &i in chosen {
        let pg = from.pages.get(i).ok_or_else(|| tr("No such page").to_string())?;
        if !copies(pg.kind) {
            return Err(tr_fmt!("Page {}: pages of the panel layout and of buildings stay in their project", pg.name));
        }
    }
    let whole = |pg: &Page| std::iter::once(pg.id).chain(crate::options::item_ids(pg)).chain(pg.switched_off_items().iter().map(|s| s.item.id())).collect::<Vec<_>>();
    let ids: BTreeSet<u64> = chosen.iter().flat_map(|&i| whole(&from.pages[i])).collect();
    check_options(from, &ids, to)?;
    let mut copied = Copied::default();
    let mut at = at.min(to.pages.len());
    let plan = adapt::Plan::new(from, chosen, to, at, folders.is_none(), adapt)?;
    let stage = staged(from, chosen, to, &plan, &mut copied)?;
    let first_cable = to.cables.len();
    let parts = copy_device_data(&stage, to, &mut copied);
    let tags = tags_of(&stage.pages);
    // The shields of the copied cables by their ids in `from`; also of a cable of the target the copies join.
    let shields: BTreeMap<u64, u64> = from.cables.iter().filter_map(|c| Some(c.shields_in(to.cable(copied.tags.get(&c.tag)?)?))).flatten().collect();
    // The keys of the fields of a page or a symbol are built in: no definition to copy.
    let values = stage.pages.iter().flat_map(|p| p.values.rest().keys().chain(p.symbols.iter().flat_map(|s| s.values.rest().keys())))
        .chain(tags.iter().filter_map(|t| stage.devices.get(t)).flat_map(|d| d.values.keys()))
        .chain(stage.cables.iter().filter(|c| tags.contains(&c.tag)).flat_map(|c| c.values.keys()));
    copy_properties(&stage, to, values, &mut copied);
    copy_library(&stage, to, &stage.pages, &parts, &mut copied);
    // Those of switched-off wires too: they come back with their option.
    let held = to.switched_off().filter_map(|item| match item {
        crate::options::Item::ConnDef(c) => Some(&c.number),
        _ => None,
    });
    let numbers: BTreeSet<String> = to.whole_pages().flat_map(|p| p.conn_defs.iter().map(|c| &c.number)).chain(held).filter(|n| !n.is_empty()).cloned().collect();
    // The new ids of each copied page by the old ones (a page chosen twice is copied twice).
    let mut new = BTreeMap::new();
    // Those of all copied pages, for the placements of a function on another one.
    let mut pages_new: Vec<(u64, BTreeMap<u64, u64>)> = Vec::new();
    for (n, (pg, &i)) in stage.pages.iter().zip(chosen).enumerate() {
        copy_page_forms(&stage, to, pg, &mut copied);
        copy_page_type(&stage, to, pg, &mut copied);
        copy_layers(&stage, to, page_layers(pg), &mut copied);
        copy_line_types(&stage, to, pg.graphics().shapes().iter().map(|s| &s.line_type), &mut copied);
        copy_macros(&stage, to, pg, &mut copied);
        copy_classes(&stage, to, pg.wires.iter().map(|w| &w.class).chain(pg.conn_defs.iter().map(|c| &c.class)), &mut copied);
        let mut page = pg.clone();
        new.clear();
        let mut renew = |id: &mut u64| {
            let n = to.new_id();
            new.insert(*id, n);
            *id = n;
        };
        renew(&mut page.id);
        crate::options::item_ids_mut(&mut page, renew);
        page.map_shields(|id| shields.get(&id).copied().unwrap_or(0));
        // In the place of the page it replaces, under its id: what leads to that page leads to the copy.
        let place = plan.take_place(n, to);
        let end = at;
        if let Some((place, old)) = &place {
            (at, page.id) = (*place, old.id);
            new.insert(pg.id, old.id);
        }
        let given = plan.name(n, crate::sections::local_name(from, i), to, at, place.as_ref().map(|(_, old)| old), &mut page)?;
        page.drop_provenance();
        // The boxes of window macros and the open line ends name the items by their ids.
        for b in &mut page.macro_boxes {
            b.id = to.new_id();
            b.items = b.items.iter().filter_map(|id| new.get(id)).copied().collect();
            b.children.retain(|_, c| new.get(&c.item).map(|id| c.item = *id).is_some());
        }
        page.macro_boxes.retain(|b| !b.items.is_empty());
        // Those take the new ids with the placements below (`placements::remap`).
        page.moved_lines.retain(|l| new.contains_key(&l.wire));
        for l in page.moved_lines.iter_mut().filter(|l| !new.contains_key(&l.symbol)) {
            (l.symbol, l.point) = (0, 0);
        }
        page.locked = false;
        // A fixed number the target uses already (a copy within the project) would name two
        // potentials: it goes, as with pasted objects; an automatic one goes anyway.
        page.conn_defs.retain(|c| !c.hidden || (c.fixes_number() && !numbers.contains(&c.number)));
        for c in page.conn_defs.iter_mut().filter(|c| numbers.contains(&c.number)) {
            c.number.clear();
        }
        // A path relative to the source's folder would name another file in the target's.
        for r in page.graphics_mut().ref_drawings_mut().iter_mut() {
            match folders.map(|f| rebased(&r.path, f)) {
                Some(Some(path)) => r.path = path,
                Some(None) => copied.unlinked.push(std::mem::take(&mut r.path)),
                None => {}
            }
        }
        // A report block of the source is no block of the target.
        if let Some(r) = &mut page.report {
            r.block.clear();
            r.block_id = 0;
            r.held = false;
            // The page ids its rows lead to are those of the source.
            if let Some(table) = r.frozen.as_mut().filter(|_| folders.is_some()) {
                table.links.clear();
            }
        }
        copied.pages.push(page.id);
        copied.objects.extend(crate::options::item_ids(&page));
        at = ops::insert_page(to, at, page) + 1;
        if given {
            to.page_number_given(at - 1);
        }
        if let Some((_, old)) = &place {
            to.pages[at - 1].section = old.section;
            // The page taken out and the copy put in leave the place of the next one where it was.
            at = end;
        }
        copy_options(from, to, &new, &mut copied);
        pages_new.push((copied.pages[copied.pages.len() - 1], new.clone()));
    }
    for (id, own) in &pages_new {
        if let Some(page) = to.pages.iter_mut().find(|p| p.id == *id) {
            let new = |f: u64| own.get(&f).or_else(|| pages_new.iter().find_map(|(_, new)| new.get(&f))).copied();
            // A connection planned to a symbol that is not copied stays with the source.
            let lone: BTreeSet<u64> = page.conn_defs.iter().filter(|c| c.planned().is_some_and(|(a, b)| new(a.0).is_none() || new(b.0).is_none())).map(|c| c.id).collect();
            page.conn_defs.retain(|c| !lone.contains(&c.id));
            copied.objects.retain(|id| !lone.contains(id));
            // A wiring order names the connection points that came along; one that did not is on no net of the copy.
            for c in page.conn_defs.iter_mut() {
                c.order.retain(|k| new(k.0).is_some());
            }
            // A terminal on the block of one that was not copied stands on none: its old ID names
            // the original (or, in another project, any symbol).
            for s in page.symbols.iter_mut().filter(|s| s.block != 0 && new(s.block).is_none()) {
                s.block = 0;
            }
            crate::placements::remap(page, new);
        }
    }
    // The jumpers of the copied strips join the copies of their terminals; a terminal not copied is left out of its chain.
    let old: BTreeSet<u64> = pages_new.iter().flat_map(|(_, m)| m.keys().copied()).collect();
    for t in &tags {
        if let (Some(data), Some(strip)) = (stage.strips.get(t).filter(|d| !d.links.is_empty()), to.strips.get_mut(t)) {
            let symbols: Vec<&crate::model::SymbolInst> = stage.pages.iter().flat_map(|p| &p.symbols).filter(|s| &s.tag == t).collect();
            let kept = crate::model::jumper_links::copied(&data.links, &old, &symbols, t);
            strip.links = crate::model::jumper_links::remapped(&kept, |id| pages_new.iter().find_map(|(_, m)| m.get(&id)).copied());
        }
    }
    // The cores of the copied cables carry the connections between the copies; one to a symbol not copied is freed.
    for c in &mut to.cables[first_cable..] {
        c.remap_connections(|id| pages_new.iter().find_map(|(_, m)| m.get(&id)).copied());
    }
    crate::options::settle(to);
    to.move_values_to_rows();
    to.sync_device_ids();
    Ok(copied)
}

/// Copies the objects `sel` of page `page` (id) of `from` onto page `target` (id) of
/// `to`, their top left corner at `at` (`None`: where they were), as a paste: device
/// tags taken in the target get new numbers. Options, PLC stations and property
/// definitions follow the rules of [`copy_pages_between`]. The target page must be a
/// page drawn by hand that is not released.
pub fn copy_objects(from: &Project, page: u64, sel: &BTreeSet<u64>, to: &mut Project, target: u64, at: Option<P>) -> Result<Copied, String> {
    copy_objects_to(from, page, sel, to, target, |corner| at.unwrap_or(corner))
}

/// [`copy_objects`], moved by `by` from where they were (objects dragged onto a page of `to`).
pub fn copy_objects_by(from: &Project, page: u64, sel: &BTreeSet<u64>, to: &mut Project, target: u64, by: P) -> Result<Copied, String> {
    copy_objects_to(from, page, sel, to, target, |corner| corner + by)
}

/// Why no objects can be copied onto the page: it is released, or not drawn by hand.
pub fn takes_objects(prj: &Project, page: &Page) -> Result<(), String> {
    if page.locked {
        return Err(tr_fmt!("Page {} is released: it cannot be changed", page.name));
    }
    if !prj.drawn_by_hand(page) {
        return Err(prj.built_in_cover_hint(page).unwrap_or_else(|| tr_fmt!("Objects are copied onto a schematic, overview or graphics page only; page {} is none of them", page.name)));
    }
    Ok(())
}

/// Copies as [`copy_objects`]; `place` gives the top left corner of the copy from that of the objects.
fn copy_objects_to(from: &Project, page: u64, sel: &BTreeSet<u64>, to: &mut Project, target: u64, place: impl FnOnce(P) -> P) -> Result<Copied, String> {
    let i = from.pages.iter().position(|p| p.id == page).ok_or_else(|| tr_fmt!("No page with id {}", page))?;
    let k = to.pages.iter().position(|p| p.id == target).ok_or_else(|| tr_fmt!("No page with id {}", target))?;
    takes_objects(to, &to.pages[k])?;
    let mut clip = clip_for(from, i, sel, to);
    if clip.is_empty() {
        return Err(tr("Choose the objects to copy").into());
    }
    check_options(from, sel, to)?;
    let mut copied = Copied::default();
    copy_layers(from, to, clip_layers(&clip), &mut copied);
    copy_line_types(from, to, clip.shapes.iter().map(|s| &s.line_type), &mut copied);
    copy_classes(from, to, clip.wires.iter().map(|w| &w.class).chain(clip.conn_defs.iter().map(|c| &c.class)), &mut copied);
    let values = clip.symbols.iter().flat_map(|s| s.values.rest().keys()).chain(clip.devices.values().flat_map(|d| d.values.keys())).chain(clip.cables.iter().flat_map(|c| c.values.keys()));
    copy_properties(from, to, values, &mut copied);
    let parts: BTreeSet<String> = to.parts.iter().map(|p| p.number.clone()).collect();
    let cards: BTreeSet<String> = to.plc_cards.keys().cloned().collect();
    copied.symbols.extend(clip.symbol_defs.iter().map(|d| d.key.clone()));
    // The stations of new cards come along as with pages, after the paste.
    clip.plc_stations.clear();
    let at = place(clip.bounds().min);
    let pasted = ops::paste_mapped(to, k, &clip, at);
    copied.objects = pasted.items.clone();
    copied.renamed.extend(pasted.renamed.iter().cloned());
    let heads = Heads {
        copied: to.pages[k].symbols.iter().filter(|s| pasted.items.contains(&s.id) && !s.tag.is_empty()).map(|s| s.tag.clone()).collect(),
        renamed: pasted.renamed.into_iter().collect(),
    };
    let mut stations = Stations::default();
    let new_cards: Vec<String> = to.plc_cards.keys().filter(|t| !cards.contains(*t)).cloned().collect();
    for t in new_cards {
        // The paste names the station of the card (the clip's are left out above): that of `from`.
        let name = to.plc_cards[&t].station_name.clone();
        if let Some(n) = stations.take(from, to, from.plc.station_id(&name), &heads, &mut copied) {
            if let Some(card) = to.plc_cards.get_mut(&t) {
                card.station = n;
                card.station_name.clear();
            }
        }
    }
    // The cards name their racks by number, the copied stations bring theirs without IDs.
    to.settle_racks();
    copy_options(from, to, &pasted.ids, &mut copied);
    copied.parts.extend(to.parts.iter().filter(|p| !parts.contains(&p.number)).map(|p| p.number.clone()));
    to.move_values_to_rows();
    Ok(copied)
}

#[cfg(test)]
mod tests;
