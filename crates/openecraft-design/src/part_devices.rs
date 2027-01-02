//! A device from a part, without a symbol in the schematic (roadmap F16.2): a part added in the panel layout
//! becomes a device of the project with the function definition of its product group
//! ([`crate::functions::of_part`]), which gives its letters too.

use crate::functions::{self, FunctionDef};
use crate::letter_codes::{class_of_part, letter_for};
use crate::model::Project;
use crate::parts::{self, Part, PartsDb};
use crate::structure::Dt;
use openecraft_i18n::tr_fmt;

/// The function definition of the device the part becomes; `None` for an accessory and for a part that is no device.
pub fn definition(part: &Part) -> Option<&'static FunctionDef> {
    if part.accessory || part.is_accessory_list() {
        return None;
    }
    functions::of_part(part)
}

/// Makes a device of part `number`, with the accessories it requires where the project adds them. Without a `tag` it gets
/// the next free one of its letters, in the structure of the enclosure `enc` it goes into. Gives its tag.
pub fn create(prj: &mut Project, db: &PartsDb, enc: usize, number: &str, tag: Option<&str>) -> Result<String, String> {
    let part = parts::find_part(prj, Some(db), number).ok_or_else(|| tr_fmt!("Unknown part: {}", number))?.into_owned();
    let def = definition(&part).ok_or_else(|| tr_fmt!("{} makes no device: it is an accessory, or its product group says nothing about its function", number))?;
    let tag = match tag.map(str::trim).filter(|t| !t.is_empty()) {
        Some(tag) if prj.devices.contains_key(tag) || prj.tags_in_use().any(|t| t == tag) => return Err(tr_fmt!("Device {} already exists", tag)),
        Some(tag) => tag.to_string(),
        None => {
            let letters = letter_for(prj, class_of_part(&part), if def.letter.is_empty() { "A" } else { &def.letter });
            let structure = structure(prj, enc);
            prj.allocate_device_tag(None, &structure, &letters)
        }
    };
    let required = parts::adds_required_accessories(prj);
    parts::select_part(prj, db, &tag, number, required)?;
    Ok(tag)
}

/// The structure of a new device in an enclosure: that of the devices in it, in an empty one the location it is named
/// after (`+CAB1`).
fn structure(prj: &Project, enc: usize) -> String {
    let Some(e) = prj.layout.enclosures.get(enc) else { return String::new() };
    if let Some(it) = e.items.iter().find(|i| !i.tag.is_empty()) {
        // Not within a device that has further ones.
        return Dt { product: String::new(), ..Dt::parse(&it.tag) }.structure();
    }
    let named = Dt::parse_structure(&e.name).structure();
    if named == e.name { named } else { String::new() }
}

#[cfg(test)]
mod tests;
