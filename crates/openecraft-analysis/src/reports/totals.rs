//! Quantities to order: the cable length per cable type and the bars of the wiring
//! ducts and mounting rails (and, if the panel rules say so, the busbar systems) per
//! part.

use super::in_unit;
use openecraft_core::model::{natural_cmp, Project};
use openecraft_core::panel::{self, ItemKind};
use openecraft_core::table::Table;
use openecraft_i18n::{tr, tr_const, tr_fmt};

/// A length with the cables that have none: `12.5 + ?`, `?` without any.
fn uncertain(sum: f32, unknown: bool) -> String {
    match (sum > 0.0, unknown) {
        (true, false) => format!("{sum:.1}"),
        (true, true) => format!("{sum:.1} + ?"),
        (false, true) => "?".into(),
        (false, false) => "0.0".into(),
    }
}

/// The length a cable part is sold in, in metres: its data `Stock length` (`100 m`, a number
/// without a unit in metres).
fn drum_length(prj: &Project, part: &str) -> Option<f32> {
    let part = panel::part_by_number(prj, part)?;
    let text = part.tech_value("Stock length")?.replace(',', ".");
    let end = text.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(text.len());
    let factor = match text[end..].trim().to_ascii_lowercase().as_str() {
        "" | "m" => 1.0,
        "mm" => 0.001,
        "km" => 1000.0,
        _ => return None,
    };
    text[..end].parse::<f32>().ok().map(|v| v * factor).filter(|v| v.is_finite() && *v > 0.0)
}

/// The cables of a row of [`cable_totals`].
#[derive(Default)]
struct Group {
    part: String,
    cable_type: String,
    /// Cores × cross-section.
    size: String,
    cables: usize,
    /// The lengths entered, in metres.
    lengths: Vec<f32>,
    /// A cable has no length.
    unknown: bool,
}

impl Group {
    /// The drums of `drum` metres its cables are cut from, no cable in two pieces: a cable that is
    /// longer than a drum is named, as it cannot be cut from any.
    fn drums(&self, drum: f32) -> String {
        // In mm, which the tolerance of the bars is in.
        let lengths: Vec<f32> = self.lengths.iter().map(|l| l * 1000.0).collect();
        let n = panel::bars_needed(&lengths, drum * 1000.0);
        let n = if self.unknown { format!("{n} + ?") } else { n.to_string() };
        if self.lengths.iter().any(|l| *l > drum + 1e-3) { tr_fmt!("{} (a cable is longer than the drum)", n) } else { n }
    }
}

/// The cables summed per part, those without a part per type, cores and cross-section, with the
/// drums to order for a part sold in a fixed length; a total row below.
pub(super) fn cable_totals(prj: &Project) -> Table {
    let unit = prj.wire_settings.cable_length_unit;
    let mut t = Table::with_widths(&[
        (tr_const!("Part number"), 1.4),
        (tr_const!("Type"), 1.8),
        (tr_const!("Cores × cross-section"), 1.2),
        (tr_const!("Cables"), 0.6),
        (in_unit(unit, "Total length (m)"), 0.9),
        (in_unit(unit, "Longest cable (m)"), 0.9),
        (in_unit(unit, "Drum length (m)"), 0.8),
        (tr_const!("Drums needed"), 0.8),
    ]);
    let mut groups: Vec<Group> = Vec::new();
    for c in &prj.cables {
        let cores = c.core_list().len();
        let size = match (cores, c.cross_section.trim()) {
            (0, cs) => cs.to_string(),
            (n, "") => n.to_string(),
            (n, cs) => format!("{n} × {cs}"),
        };
        let ty = if !c.cable_type.is_empty() || c.part.is_empty() {
            c.cable_type.clone()
        } else {
            openecraft_core::parts::shown_part(prj, &c.part).map(|p| if p.type_number.is_empty() { p.description.clone() } else { p.type_number.clone() }).unwrap_or_default()
        };
        let same = |g: &Group| if c.part.is_empty() { g.part.is_empty() && g.cable_type == ty && g.size == size } else { g.part == c.part };
        let i = match groups.iter().position(same) {
            Some(i) => i,
            None => {
                groups.push(Group { part: c.part.clone(), cable_type: ty, size, ..Default::default() });
                groups.len() - 1
            }
        };
        let g = &mut groups[i];
        g.cables += 1;
        if c.length.is_finite() && c.length > 0.0 {
            g.lengths.push(c.length);
        } else {
            g.unknown = true;
        }
    }
    groups.sort_by(|a, b| a.part.is_empty().cmp(&b.part.is_empty()).then_with(|| natural_cmp(&a.part, &b.part)).then_with(|| natural_cmp(&a.cable_type, &b.cable_type)).then_with(|| natural_cmp(&a.size, &b.size)));
    for g in &groups {
        let longest = g.lengths.iter().copied().fold(0.0, f32::max);
        let drum = drum_length(prj, &g.part);
        t.push(vec![
            g.part.clone(),
            g.cable_type.clone(),
            g.size.clone(),
            g.cables.to_string(),
            uncertain(unit.from_metres(g.lengths.iter().sum()), g.unknown),
            if longest > 0.0 { format!("{:.1}", unit.from_metres(longest)) } else { "?".into() },
            drum.map_or("–".into(), |d| format!("{:.1}", unit.from_metres(d))),
            drum.map_or("–".into(), |d| g.drums(d)),
        ], None);
    }
    if !groups.is_empty() {
        let n: usize = groups.iter().map(|g| g.cables).sum();
        let length: f32 = groups.iter().flat_map(|g| &g.lengths).sum();
        let mut row = vec![String::new(), String::new(), tr("Total").into(), n.to_string(), uncertain(unit.from_metres(length), groups.iter().any(|g| g.unknown))];
        row.resize(8, String::new());
        t.push(row, None);
    }
    t
}

/// The wiring ducts and mounting rails of the panel layout summed per part (cut
/// lengths of all enclosures), with the bars of their stock length needed for them;
/// the busbar systems too with [`openecraft_core::panel::PanelRules::busbars_in_totals`]; below them the
/// cable carriers of the plant layout ([`openecraft_core::field::carriers`]).
pub(super) fn ducts_rails_totals(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Part number"), 1.4),
        (tr_const!("Description"), 2.6),
        (tr_const!("Pieces"), 0.6),
        (tr_const!("Total length (mm)"), 0.9),
        (tr_const!("Stock length (mm)"), 0.9),
        (tr_const!("Bars needed"), 0.7),
    ]);
    // (kind, part, cut lengths)
    let mut groups: Vec<(ItemKind, String, Vec<f32>)> = Vec::new();
    let listed = |k: ItemKind| matches!(k, ItemKind::Duct | ItemKind::Rail) || (k == ItemKind::Busbar && prj.layout.checks.busbars_in_totals);
    for e in &prj.layout.enclosures {
        let items = e.items.iter().filter(|i| listed(i.kind) && !i.part.is_empty() && !i.bom_excluded && !openecraft_core::parts::excluded_from_bom(prj, &i.tag));
        for i in items {
            let length = (i.length() * 10.0).round() / 10.0;
            match groups.iter_mut().find(|g| g.1 == i.part) {
                Some(g) => g.2.push(length),
                None => groups.push((i.kind, i.part.clone(), vec![length])),
            }
        }
    }
    // Ducts first, then rails and busbar systems, each by part number.
    let rank = |k: ItemKind| [ItemKind::Duct, ItemKind::Rail].iter().position(|x| *x == k).unwrap_or(2);
    groups.sort_by(|a, b| rank(a.0).cmp(&rank(b.0)).then_with(|| natural_cmp(&a.1, &b.1)));
    for (_, part, pieces) in groups {
        let stock = panel::stock_length(prj, &part);
        let description = openecraft_core::parts::shown_part(prj, &part).map(|p| p.description.clone()).unwrap_or_default();
        let bars = if stock > 0.0 { panel::bars_needed(&pieces, stock).to_string() } else { "–".into() };
        let total: f32 = pieces.iter().sum();
        let stock = if stock > 0.0 { panel::mm_text(stock) } else { "–".into() };
        t.push(vec![part, description, pieces.len().to_string(), panel::mm_text(total), stock, bars], None);
    }
    for c in openecraft_core::field::carriers(prj) {
        let description = openecraft_core::parts::shown_part(prj, &c.part).map(|p| p.description.clone()).unwrap_or_default();
        let stock = c.stock.map_or("–".into(), panel::mm_text);
        let bars = c.pieces().map_or("–".into(), |n| n.to_string());
        t.push(vec![c.part.clone(), description, c.lengths.len().to_string(), panel::mm_text(c.lengths.iter().sum()), stock, bars], None);
    }
    t
}

#[cfg(test)]
mod tests;
