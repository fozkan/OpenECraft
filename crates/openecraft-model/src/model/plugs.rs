//! Data of `crate::plugs` that the project file holds (see `docs/architecture.md`).


use super::{natural_cmp, Project};
use crate::symbols::PinKind;
use openecraft_i18n::tr;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Plug data beyond the placed pins.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PlugData {
    /// Pin designations in plug order of an older file or clip: turned into the keys of the
    /// pins on load (`model::terminal_order::upgrade`), so empty in a project read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    /// The device id ([`crate::Project::device_id`]) of the counterpart plug, whose pins mate
    /// with the pins of the same designation (E-08-098); set on both plugs by
    /// `plugs::couple`. A rename of either plug keeps the coupling.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mate: Option<u64>,
    /// The definition of the plug (F08.15): it exists with it also without a placed pin. `None`
    /// for a plug that is the sum of its placed pins.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub definition: Option<PlugDef>,
}

/// A plug as defined, apart from what is placed of it. Its housing is a part of its device, the
/// contacts on its pins are parts of the device too ([`openecraft_parts::PartRef::pins`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PlugDef {
    pub kind: PlugKind,
    /// The side new pins are of: pins, sockets or both as one component.
    pub side: PinKind,
    #[serde(skip_serializing_if = "String::is_empty")]
    #[serde(rename = "function_text")]
    pub text: String,
    /// The pins by designation, with what each is.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub pins: BTreeMap<String, PinKind>,
}

/// What a plug is mechanically.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlugKind {
    #[default]
    Plug,
    /// The free counterpart on a cable.
    Coupling,
    /// The counterpart fixed in a wall or a device.
    Receptacle,
}

impl PlugKind {
    pub const ALL: [PlugKind; 3] = [PlugKind::Plug, PlugKind::Coupling, PlugKind::Receptacle];

    /// Its name in commands.
    pub fn code(self) -> &'static str {
        match self {
            PlugKind::Plug => "plug",
            PlugKind::Coupling => "coupling",
            PlugKind::Receptacle => "receptacle",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            PlugKind::Plug => tr("Plug"),
            PlugKind::Coupling => tr("Coupling"),
            PlugKind::Receptacle => tr("Receptacle"),
        }
    }
}

/// The definition of the plug `tag`.
pub fn definition<'a>(prj: &'a Project, tag: &str) -> Option<&'a PlugDef> {
    prj.plugs.get(tag)?.definition.as_ref()
}

/// Gives the pin `old` of the definition of plug `tag` the designation `new`, with the parts on it;
/// not when the definition has no pin `old` or has `new` already.
pub fn rename_defined(prj: &mut Project, tag: &str, old: &str, new: &str) -> bool {
    if new.is_empty() || !definition(prj, tag).is_some_and(|d| d.pins.contains_key(old) && !d.pins.contains_key(new)) {
        return false;
    }
    if let Some(d) = prj.plugs.get_mut(tag).and_then(|p| p.definition.as_mut()) {
        if let Some(kind) = d.pins.remove(old) {
            d.pins.insert(new.to_string(), kind);
        }
    }
    if prj.devices.get(tag).is_some_and(|d| d.parts.iter().any(|r| r.pins.iter().any(|p| p == old))) {
        let rows = prj.devices.get_mut(tag).into_iter().flat_map(|d| &mut d.parts);
        rows.flat_map(|r| &mut r.pins).filter(|p| *p == old).for_each(|p| *p = new.to_string());
    }
    true
}

/// The symbol `id`, which had the designation `old`, got another one: the pin of the definition it
/// stands for is renamed with it, unless another symbol still shows that pin.
pub fn relabelled(prj: &mut Project, id: u64, old: &str) {
    let Some(s) = prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.id == id) else { return };
    let (tag, new) = (s.tag.clone(), s.label.clone());
    if new == old || definition(prj, &tag).is_none() || prj.pages.iter().flat_map(|p| &p.symbols).any(|s| s.tag == tag && s.label == old) {
        return;
    }
    rename_defined(prj, &tag, old, &new);
}

/// A plug pin symbol as placed in the schematic.
#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub page: usize,
    pub sym: usize,
    pub id: u64,
    pub label: String,
    pub kind: PinKind,
}

/// The tag of the counterpart plug of `plug` (E-08-098), as its row names it; also one coupled
/// one way only or no plug any more (`plugs::problems` reports those).
pub fn counterpart(prj: &Project, plug: &str) -> Option<String> {
    let id = prj.plugs.get(plug)?.mate?;
    prj.names.tag_of(id).map(String::from)
}

/// The plug whose pins mate with those of `plug` of the same designation: its counterpart, when that one names it back.
pub fn mating_plug(prj: &Project, plug: &str) -> Option<String> {
    counterpart(prj, plug).filter(|other| other != plug && counterpart(prj, other).as_deref() == Some(plug))
}

/// The plugs coupled both ways, each pair once (the smaller tag first): their pins of the same
/// designation mate.
pub fn coupled(prj: &Project) -> Vec<(String, String)> {
    let mut v = Vec::new();
    for (tag, _) in prj.plugs.iter() {
        if let Some(other) = mating_plug(prj, tag).filter(|other| natural_cmp(tag, other).is_lt()) {
            v.push((tag.clone(), other));
        }
    }
    v
}
