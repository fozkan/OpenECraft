//! What the terminal diagram adds to a row and the legend of the panel layout.

use openecraft_core::panel::PanelItemExt;
use super::Table;
use openecraft_core::index::Index;
use openecraft_core::model::*;
use openecraft_core::netlist::{pin_designation, Connection, PinRef};
use openecraft_core::panel::ItemKind;
use openecraft_i18n::tr_const;

/// The conductor a terminal carries: `PE` and `N` for PE and N terminals (also those of
/// the national sets), otherwise by
/// the kind of its potential (`L`, `N`, `PE`, `+`, `-`; empty for other potentials).
fn conductor(prj: &Project, sym: &str, potential: &str) -> &'static str {
    use openecraft_core::model::potentials::PotentialKind as K;
    match openecraft_core::symbols::iec_equivalent(sym).unwrap_or(sym) {
        "term_pe" => "PE",
        "term_n" => "N",
        _ if potential.is_empty() => "",
        _ => match openecraft_core::electrical::net_kind(prj, potential) {
            // The phase of an outer conductor by its name (L1, L2.FI1 …), for the colours
            // of IEC 60445.
            K::L if potential.starts_with("L1") => "L1",
            K::L if potential.starts_with("L2") => "L2",
            K::L if potential.starts_with("L3") => "L3",
            K::L => "L",
            K::N => "N",
            K::Pe => "PE",
            K::DcPlus => "+",
            K::DcMinus => "-",
            _ => "",
        },
    }
}

/// The outer conductor (`L1` …) of each net leaving a pole of a protective device on its
/// load side (designation 2 on the first phase it is fed from, 4 on the second …; 1, 3 …
/// of a device fed at its even designations): an L terminal behind a circuit breaker
/// has a conductor without a named potential.
pub(super) fn phases_by_net(prj: &Project, nl: &openecraft_core::netlist::Netlist) -> std::collections::BTreeMap<usize, String> {
    let mut out = std::collections::BTreeMap::new();
    let turned = openecraft_core::sizing::fed_at_even(prj, nl);
    for f in openecraft_core::electrical::feeds(prj, nl) {
        let phases: Vec<&String> = f.phases.iter().collect();
        for s in prj.pages.iter().filter(|p| prj.analysed(p)).flat_map(|p| p.symbols.iter()).filter(|s| s.tag == f.device) {
            for pin in 0..s.pins.len() {
                let load = openecraft_core::sizing::on_line_side(s, pin, &turned) == Some(false);
                let Some(d) = openecraft_core::sizing::designation_number(s, pin).filter(|d| *d > 0 && load) else { continue };
                if let (Some(ph), Some(&n)) = (phases.get(((d - 1) / 2) as usize), nl.pin_net.get(&(s.id, pin))) {
                    out.entry(n).or_insert_with(|| (*ph).clone());
                }
            }
        }
    }
    out
}

/// What the terminal diagram adds to a row of a strip: the kind of its jumper (code of
/// [`JumperKind`]; [`JumperKind::RAIL`] for a PE terminal on the rail), its conductor (`L1`, `N`,
/// `PE` …) and the device and connection point wired directly to its external and
/// internal side with cable and core (`-F11:2 -W1 BN`, not every device of the
/// potential). These columns are read by the graphic, the table form leaves them out.
pub(super) fn terminal_extras(prj: &Project, conns: &[Connection], strip: &str, r: &openecraft_core::strips::Row, jumpers: &[openecraft_core::strips::Jumper], phase: Option<&str>) -> [String; 4] {
    let kind = match jumpers.iter().find(|j| r.jumper > 0 && j.number == r.jumper) {
        Some(j) => j.kind.code().to_string(),
        None if r.terminal.as_ref().is_some_and(|t| openecraft_core::strips::on_rail(prj, strip, &t.key)) => JumperKind::RAIL.to_string(),
        None => String::new(),
    };
    let Some(term) = &r.terminal else { return [kind, String::new(), String::new(), String::new()] };
    let sym = prj.pages[term.page].symbols[term.sym].sym.as_str();
    // Every connection point of the side: a terminal can have two clamps on a side.
    let pins = |bottom: bool| prj.symbol(sym).map_or(vec![usize::from(bottom)], |d| d.side_pins(bottom));
    let side = |bottom: bool| -> String {
        let ats: Vec<PinRef> = pins(bottom).into_iter().map(|pin| PinRef { page: term.page, sym: term.sym, pin }).collect();
        conns
            .iter()
            .filter_map(|c| if ats.contains(&c.a) { Some((c.b, c)) } else if ats.contains(&c.b) { Some((c.a, c)) } else { None })
            .filter(|(other, _)| (other.page, other.sym) != (term.page, term.sym))
            .map(|(other, c)| [pin_designation(prj, other), c.cable.clone(), c.core.clone()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" "))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let named = conductor(prj, sym, &r.potential);
    let conductor = if named.is_empty() { phase.unwrap_or("").to_string() } else { named.to_string() };
    let below = prj.strips.get(strip).is_some_and(|d| d.external_below);
    [kind, conductor, side(below), side(!below)]
}

/// Legend of the panel layout: the devices of every enclosure numbered top to bottom,
/// left to right, with description, part and position.
pub(super) fn panel_legend(prj: &Project, idx: &Index) -> Table {
    let find = |number: &str| openecraft_core::parts::find_part(prj, None, number);
    let listed = || prj.layout.enclosures.iter().flat_map(|e| &e.items).filter(|i| i.kind == ItemKind::Device || i.kind.is_profile()).filter_map(|i| find(&i.part));
    let part_cols: Vec<_> = super::PART_COLUMNS.iter().filter(|c| listed().any(|p| !(c.2)(&p).trim().is_empty())).collect();
    let mut cols = vec![(tr_const!("Enclosure"), 0.7), (tr_const!("Pos"), 0.4), (tr_const!("Device tag"), 0.9), (tr_const!("Description"), 2.0), (tr_const!("Part number"), 1.4)];
    cols.extend(part_cols.iter().map(|c| (c.0, c.1)));
    cols.extend([(tr_const!("Mounting"), 0.8), (tr_const!("Position (mm)"), 0.9), (tr_const!("Size (mm)"), 0.9), (tr_const!("Length (mm)"), 0.7)]);
    let mut t = Table::with_widths(&cols);
    let order = |a: &&openecraft_core::panel::PanelItem, b: &&openecraft_core::panel::PanelItem| a.face.order().cmp(&b.face.order()).then(a.y.round().total_cmp(&b.y.round())).then(a.x.total_cmp(&b.x));
    for e in &prj.layout.enclosures {
        // The devices, then the rails, ducts and busbars to cut to length with their
        // cross-section (width × height) and cut length.
        let mut devices: Vec<_> = e.items.iter().filter(|i| i.kind == ItemKind::Device).collect();
        devices.sort_by(order);
        let mut profiles: Vec<_> = e.items.iter().filter(|i| i.kind.is_profile()).collect();
        profiles.sort_by(|a, b| a.kind.layer().cmp(&b.kind.layer()).then(order(a, b)));
        for (n, it) in devices.into_iter().chain(profiles).enumerate() {
            let part = find(&it.part);
            let part = part.as_deref();
            let part_text = || part.map(|p| p.description_in(&prj.languages.source).to_string()).filter(|d| !d.is_empty());
            let (description, target, size, length) = if it.kind == ItemKind::Device {
                let data = prj.devices.get(&it.tag);
                let description = data.map(|d| d.description.clone()).filter(|d| !d.is_empty()).or_else(part_text).unwrap_or_default();
                let target = idx.devices.get(&it.tag).and_then(|d| d.mains.first().or(d.others.first())).map(|l| (l.page, l.sym_id));
                (description, target, format!("{:.0} × {:.0}", it.w, it.h), String::new())
            } else {
                (part_text().unwrap_or_else(|| it.kind.title().into()), None, it.profile_section(), openecraft_core::panel::mm_text(it.length()))
            };
            let mut row = vec![e.name.clone(), (n + 1).to_string(), it.tag.clone(), description, it.part.clone()];
            row.extend(part_cols.iter().map(|c| part.map(|p| (c.2)(p).to_string()).unwrap_or_default()));
            row.extend([it.face.title().into(), format!("{:.0} / {:.0}", it.x, it.y), size, length]);
            t.push(row, target);
        }
    }
    t
}

#[cfg(test)]
mod tests;
