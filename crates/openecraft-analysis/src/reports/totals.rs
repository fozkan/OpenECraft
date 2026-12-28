//! Quantities to order: the cable length per cable type and the bars of the wiring
//! ducts and mounting rails (and, if the panel rules say so, the busbar systems) per
//! part.

use openecraft_core::model::{natural_cmp, Project};
use openecraft_core::panel::{self, ItemKind};
use openecraft_core::table::Table;
use openecraft_i18n::{tr, tr_const};

/// A length with the cables that have none: `12.5 + ?`, `?` without any.
fn uncertain(sum: f32, unknown: bool) -> String {
    match (sum > 0.0, unknown) {
        (true, false) => format!("{sum:.1}"),
        (true, true) => format!("{sum:.1} + ?"),
        (false, true) => "?".into(),
        (false, false) => "0.0".into(),
    }
}

/// The cables summed per part, those without a part per type, cores and cross-section;
/// a total row below.
pub(super) fn cable_totals(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Part number"), 1.4),
        (tr_const!("Type"), 1.8),
        (tr_const!("Cores × cross-section"), 1.2),
        (tr_const!("Cables"), 0.6),
        (tr_const!("Total length (m)"), 0.9),
    ]);
    // (part, type, cores × cross-section, cables, length, without length)
    let mut groups: Vec<(String, String, String, usize, f32, bool)> = Vec::new();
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
        let same = |g: &(String, String, String, usize, f32, bool)| if c.part.is_empty() { g.0.is_empty() && g.1 == ty && g.2 == size } else { g.0 == c.part };
        let i = match groups.iter().position(same) {
            Some(i) => i,
            None => {
                groups.push((c.part.clone(), ty, size, 0, 0.0, false));
                groups.len() - 1
            }
        };
        let g = &mut groups[i];
        g.3 += 1;
        if c.length.is_finite() && c.length > 0.0 {
            g.4 += c.length;
        } else {
            g.5 = true;
        }
    }
    groups.sort_by(|a, b| a.0.is_empty().cmp(&b.0.is_empty()).then_with(|| natural_cmp(&a.0, &b.0)).then_with(|| natural_cmp(&a.1, &b.1)).then_with(|| natural_cmp(&a.2, &b.2)));
    for (part, ty, size, n, length, unknown) in &groups {
        t.push(vec![part.clone(), ty.clone(), size.clone(), n.to_string(), uncertain(*length, *unknown)], None);
    }
    if !groups.is_empty() {
        let n: usize = groups.iter().map(|g| g.3).sum();
        let length: f32 = groups.iter().map(|g| g.4).sum();
        t.push(vec![String::new(), String::new(), tr("Total").into(), n.to_string(), uncertain(length, groups.iter().any(|g| g.5))], None);
    }
    t
}

/// The wiring ducts and mounting rails of the panel layout summed per part (cut
/// lengths of all enclosures), with the bars of their stock length needed for them;
/// the busbar systems too with [`openecraft_core::panel::PanelRules::busbars_in_totals`].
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
    t
}

#[cfg(test)]
mod tests;
