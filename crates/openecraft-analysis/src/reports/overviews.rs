//! The overviews of the assemblies and of the PLC cards a project uses, of the macros placed and of its own data (roadmap F14.1).

use openecraft_core::index::{DeviceEntry, Index};
use openecraft_core::model::plc_hw::{AddressArea, Scheme};
use openecraft_core::model::*;
use openecraft_core::parts;
use openecraft_core::properties::{self, Object};
use openecraft_core::table::Table;
use openecraft_core::{macro_boxes, macros, plc, plc_hw};
use openecraft_i18n::{tr, tr_const};

fn amount(quantity: f32) -> String {
    if quantity.fract() == 0.0 { format!("{quantity:.0}") } else { format!("{quantity:.2}") }
}

/// Where a device is drawn: its main function first.
fn place(e: &DeviceEntry) -> Option<&openecraft_core::index::Loc> {
    [&e.mains, &e.others, &e.boxes, &e.overviews, &e.auxs].into_iter().find_map(|l| l.first())
}

/// The assemblies among the lines of the bill of materials, each with its number in the project and below it its
/// components at any depth: how many one assembly has and how many the project needs with it.
pub(super) fn assembly_overview(prj: &Project, idx: &Index, an: &dyn openecraft_core::harness::Wired, ends: &openecraft_core::production::Ends) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Assembly part"), 1.8),
        (tr_const!("Nesting level"), 0.6),
        (tr_const!("Part number"), 1.8),
        (tr_const!("Qty per assembly"), 0.7),
        (tr_const!("Total quantity"), 0.7),
        (tr_const!("Description"), 2.8),
        (tr_const!("Manufacturer"), 1.0),
        (tr_const!("Order number"), 1.4),
        (tr_const!("Devices"), 1.8),
    ]);
    for (assembly, super::BomGroup { qty: total, open, used, .. }) in super::bom_groups(prj, idx, an, ends) {
        let components = parts::assembly_rows(prj, &assembly, 1.0);
        if components.is_empty() {
            continue;
        }
        let mut tags: Vec<&str> = Vec::new();
        for tag in &used {
            if !tag.is_empty() && !tags.contains(&tag.as_str()) {
                tags.push(tag);
            }
        }
        let target = tags.iter().find_map(|tag| idx.devices.get(*tag).and_then(place)).map(|l| (l.page, l.sym_id));
        let mut row = |level: usize, number: &str, one: String, all: f32, devices: String| {
            let part = parts::shown_part(prj, number);
            let text = |f: fn(&parts::Part) -> &String| part.as_deref().map(f).cloned().unwrap_or_default();
            let description = if part.is_some() { text(|p| &p.description) } else { tr("(part not in project – synchronize parts)").to_string() };
            // Metered cable and material of a harness without a length: the quantity is not known, or only in part.
            let all = if total == 0.0 { "?".to_string() } else if open { format!("{} + ?", amount(all)) } else { amount(all) };
            t.push(vec![assembly.clone(), level.to_string(), number.into(), one, all, description, text(|p| &p.manufacturer), text(|p| &p.order_number), devices], target);
        };
        row(0, &assembly, String::new(), total, tags.join(", "));
        for (within, number, one) in components {
            row(within.len(), &number, amount(one), one * total, String::new());
        }
    }
    t.other_tag_columns = vec![8];
    t
}

/// The PLC cards by station, rack and slot: what they are, how many of their points are drawn and the bytes they take
/// in the process image (none for a Rockwell station, whose addresses count from the slot).
pub(super) fn plc_card_overview(prj: &Project, idx: &Index) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Device tag"), 1.2),
        (tr_const!("Station"), 1.0),
        (tr_const!("Rack"), 0.6),
        (tr_const!("Slot number"), 0.5),
        (tr_const!("Role"), 1.0),
        (tr_const!("Part number"), 1.6),
        (tr_const!("Description"), 2.4),
        (tr_const!("Inputs used"), 0.6),
        (tr_const!("Outputs used"), 0.6),
        (tr_const!("Input bytes"), 0.8),
        (tr_const!("Output bytes"), 0.8),
        (tr_const!("Page"), 1.0),
    ]);
    let mut rows: Vec<(String, plc_hw::Module)> = plc_hw::card_modules(prj, &plc::cards(prj)).into_iter().map(|m| (plc_hw::station_of(prj, &m.card).map(|s| s.name.clone()).unwrap_or_default(), m)).collect();
    // Cards of no station last.
    rows.sort_by(|(a, m), (b, n)| a.is_empty().cmp(&b.is_empty()).then_with(|| natural_cmp(a, b)).then_with(|| (m.rack, m.slot).cmp(&(n.rack, n.slot))).then_with(|| natural_cmp(&m.card, &n.card)));
    for (station, m) in rows {
        let data = prj.plc_cards.get(&m.card);
        let number = parts::main_part(prj, None, &m.card).unwrap_or_default();
        let part = parts::shown_part(prj, number);
        let own = data.map(|d| d.description.clone()).filter(|d| !d.is_empty());
        let description = own.or_else(|| part.map(|p| p.description.clone())).or_else(|| m.description.as_ref().map(|d| d.name.clone())).unwrap_or_default();
        let bytes = |input: bool| {
            if plc_hw::scheme_of(prj, &m.card) == Scheme::Rockwell {
                return String::new();
            }
            let of = |a: &AddressArea| {
                let (first, last) = (a.bits().start / 8, a.bits().end.saturating_sub(1) / 8);
                if first == last { first.to_string() } else { format!("{first}-{last}") }
            };
            m.areas.iter().filter(|a| a.input() == input).map(of).collect::<Vec<_>>().join(", ")
        };
        let loc = idx.devices.get(&m.card).and_then(place);
        t.push(
            vec![
                m.card.clone(),
                station,
                data.map(|d| prj.plc.card_rack(d).to_string()).unwrap_or_default(),
                data.map(|d| d.slot.clone()).unwrap_or_default(),
                data.map(|d| plc_hw::roles(d).into_iter().map(tr).collect::<Vec<_>>().join(", ")).unwrap_or_default(),
                number.into(),
                description,
                m.inputs_used.to_string(),
                m.outputs_used.to_string(),
                bytes(true),
                bytes(false),
                loc.map(|l| l.reference(prj)).unwrap_or_default(),
            ],
            loc.map(|l| (l.page, l.sym_id)),
        );
    }
    t.other_tag_columns = vec![0];
    t
}

/// The window macros placed on the pages with the values of their placeholders. The value set is known only of a macro
/// with parameters, which the project keeps: the first one the values given are those of.
pub(super) fn placed_macros(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Macro"), 1.6),
        (tr_const!("Description"), 2.0),
        (tr_const!("Variant"), 0.8),
        (tr_const!("Value set"), 1.2),
        (tr_const!("Values"), 2.4),
        (tr_const!("Page"), 0.8),
    ]);
    let mut boxes = macro_boxes::all(prj);
    boxes.sort_by(|a, b| a.1.name.cmp(&b.1.name));
    for (page, b) in boxes {
        let kept = macros::kept(prj, &b.name);
        let set = kept.and_then(|m| m.value_sets.iter().find(|preset| !preset.values.is_empty() && preset.values == b.values)).map(|preset| preset.name.clone());
        let values = b.values.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ");
        let item = macro_boxes::live_items(&prj.pages[page], b).first().copied().unwrap_or(0);
        t.push(vec![b.name.clone(), kept.map(|m| m.description.clone()).unwrap_or_default(), b.variant.clone(), set.unwrap_or_default(), values, prj.page_full_name(&prj.pages[page])], Some((page, item)));
    }
    t
}

/// The properties of the project that have a value, in the order of their definitions, and its free ones by name. No settings.
pub(super) fn title_page(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[(tr_const!("Property"), 1.2), (tr_const!("Value"), 2.4)]);
    for (key, def) in properties::keys_of(prj, &Object::Project, true, true).into_iter().filter(|(_, d)| !d.setting) {
        let value = properties::display(prj, &Object::Project, &key);
        if !value.trim().is_empty() {
            t.push(vec![def.title_of(&key), value], None);
        }
    }
    for (name, value) in prj.info.properties.iter().filter(|(k, v)| !v.trim().is_empty() && properties::def(prj, k).is_none()) {
        t.push(vec![name.clone(), value.clone()], None);
    }
    t
}

#[cfg(test)]
mod tests;
