//! The places in the panel layout and the cables behind a line of the bill of materials (F13.13): what counts a part without
//! a device, as `panel::layout_material` and `reports::bom_groups` count it.

use openecraft_core::model::Project;
use openecraft_core::panel::{self, ItemKind, Role};
use openecraft_core::parts::{excluded_from_bom, find_part};
use openecraft_i18n::tr;
use std::collections::HashMap;

/// Where a part is stored without a device, by ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum At {
    Enclosure(u64),
    /// Enclosure and mounting plane.
    Plane(u64, u64),
    /// Enclosure and item.
    Item(u64, u64),
    Cable(u64),
}

impl At {
    /// The command that gives the place another part.
    pub fn command(self) -> &'static str {
        match self {
            At::Enclosure(_) => "set_enclosure",
            At::Plane(..) => "set_mounting_plane",
            At::Item(..) => "set_panel_item",
            At::Cable(_) => "apply_cable_part",
        }
    }
}

/// What the quantity of a place follows from: it is never stored beside the part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counted {
    /// It counts once.
    Each,
    /// By the length of a rail, a duct or a busbar.
    Length,
    /// By the length of the cable; 0 where that is not known.
    Cable,
    /// The part itself follows from the system, the size and the build of the enclosure.
    Build,
}

/// A place that needs a part.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub at: At,
    /// The name of the enclosure or the tag of the cable, as [`super::Line::others`] has it.
    pub owner: String,
    /// What it is in the enclosure; empty for a cable.
    pub name: String,
    /// The device the enclosure or the item belongs to, whose part follows; mostly empty.
    pub device: String,
    /// Pieces, or metres where a length counts.
    pub quantity: f32,
    pub counted: Counted,
}

impl Place {
    pub fn title(&self) -> String {
        if self.name.is_empty() { self.owner.clone() } else { format!("{} · {}", self.owner, self.name) }
    }

    /// The quantity with its unit: `?` for a length that is not known.
    pub fn quantity_text(&self) -> String {
        match self.counted {
            Counted::Cable if self.quantity <= 0.0 => "?".into(),
            Counted::Cable | Counted::Length => format!("{} m", super::amount(self.quantity)),
            Counted::Each | Counted::Build => super::amount(self.quantity),
        }
    }

    /// Why the quantity cannot be changed at the part.
    pub fn why_counted(&self) -> &'static str {
        match self.counted {
            Counted::Each => tr("Each one in the project counts once"),
            Counted::Length => tr("Follows from the length of the rail, duct or busbar in the panel layout"),
            Counted::Cable => tr("Follows from the length of the cable"),
            Counted::Build => tr("Follows from the system, the size and the build of the enclosure"),
        }
    }

    /// The command that gives the place another part; none where the part follows from the enclosure.
    pub fn command(&self) -> Option<&'static str> {
        (self.counted != Counted::Build).then(|| self.at.command())
    }
}

/// The places by the number of the part they need, in the order of the project.
pub(super) fn by_part(prj: &Project) -> HashMap<String, Vec<Place>> {
    let mut out: HashMap<String, Vec<Place>> = HashMap::new();
    let mut add = |part: &str, place: Place| {
        if !part.is_empty() {
            out.entry(part.to_string()).or_default().push(place);
        }
    };
    for e in &prj.layout.enclosures {
        if !e.bom_excluded && !excluded_from_bom(prj, &e.device_tag) {
            for c in panel::components(e) {
                let (at, name, counted) = match c.role {
                    Role::Body => (At::Enclosure(e.id), c.role.title().to_string(), Counted::Each),
                    Role::Plane(id) => (At::Plane(e.id, id), panel::item_name(e, id), Counted::Each),
                    _ => (At::Enclosure(e.id), c.role.title().to_string(), Counted::Build),
                };
                add(&c.part, Place { at, owner: e.name.clone(), name, device: e.device_tag.clone(), quantity: c.count as f32, counted });
            }
        }
        for i in e.items.iter().filter(|i| !i.bom_excluded && !excluded_from_bom(prj, &i.tag)) {
            let (quantity, counted) = match i.kind {
                ItemKind::Accessory | ItemKind::MountingPlate => (1.0, Counted::Each),
                k if k.is_profile() => (i.length() / 1000.0, Counted::Length),
                _ => continue,
            };
            add(&i.part, Place { at: At::Item(e.id, i.id), owner: e.name.clone(), name: panel::item_name(e, i.id), device: i.tag.clone(), quantity, counted });
        }
    }
    for c in &prj.cables {
        let metered = || find_part(prj, None, &c.part).is_some_and(|p| p.quantity_unit == "m");
        let (quantity, counted) = match c.length {
            l if l.is_finite() && l > 0.0 => (l, Counted::Cable),
            _ if metered() => (0.0, Counted::Cable),
            _ => (1.0, Counted::Each),
        };
        add(&c.part, Place { at: At::Cable(c.id), owner: c.tag.clone(), name: String::new(), device: String::new(), quantity, counted });
    }
    out
}

#[cfg(test)]
mod tests;
