//! The rows of the roots on the terminal strips: the strips and their elements on the rail.

use super::{measured, number_value, text_value, DerivedRows};
use openecraft_core::format_lang::Value;
use openecraft_core::model::{Project, StripReport};
use openecraft_core::netlist::Netlist;
use openecraft_core::properties::DerivedKind;
use openecraft_core::strips::{self, ElementKind};
use openecraft_core::units::UnitGroup;
use openecraft_i18n::tr;
use std::collections::BTreeMap;

fn count(n: impl Into<f64>) -> Value {
    Value::Num(n.into())
}

/// A place along a strip in millimetres, also its start.
fn at_mm(x: f32) -> Value {
    match (x.to_string().parse::<f64>(), UnitGroup::Length.unit("mm")) {
        (Ok(x), Some(unit)) if x.is_finite() => Value::quantity(x, unit),
        _ => Value::Empty,
    }
}

/// The terminal strips, each leading to its first terminal: its terminals, spares, connected terminals, jumpers, its
/// length on the rail (`length_text` as the overview shows it), its parts, the pages of its terminals and whether the
/// strip overview shows it (`listed`).
pub(super) fn strips(prj: &Project, nl: &Netlist, open: &Netlist) -> DerivedRows {
    let mut rows = Vec::new();
    let tags = strips::strip_tags(prj);
    // The pages and the nets are gone through once, not for every strip and terminal.
    let _kept = strips::keep_strips(prj, &tags.iter().map(String::as_str).collect());
    let mut targets = strips::NetTargets::new(prj, open);
    for strip in &tags {
        let terms = strips::terminals(prj, strip);
        let layout = strips::strip_layout(prj, strip);
        let spares = prj.strips.get(strip).map_or(0, |d| d.spares as usize) + strips::unplaced_terminals(prj, strip).len();
        let connected = strips::rows_of(strip, nl, &mut targets).iter().filter(|r| r.terminal.is_some() && !(r.external.is_empty() && r.internal.is_empty())).count();
        let mut parts: BTreeMap<&str, usize> = BTreeMap::new();
        for e in layout.iter().filter(|e| !e.part.is_empty()) {
            *parts.entry(e.part.as_str()).or_default() += 1;
        }
        let parts: Vec<String> = parts.iter().map(|(p, n)| if *n > 1 { format!("{n}× {p}") } else { p.to_string() }).collect();
        let mut pages: Vec<String> = terms.iter().map(|t| prj.pages[t.page].name.clone()).collect();
        pages.dedup();
        let enclosure = prj.layout.find_device(strip).map(|(e, _)| prj.layout.enclosures[e].name.clone()).unwrap_or_default();
        let length: f32 = layout.iter().map(|e| e.width).sum();
        let values = vec![
            text_value(strip),
            text_value(&prj.devices.get(strip).map(|d| d.description.clone()).unwrap_or_default()),
            text_value(&enclosure),
            count(terms.len() as f64),
            count(spares as f64),
            count(connected as f64),
            count(strips::strip_jumpers(prj, strip).len() as f64),
            measured(length, UnitGroup::Length, "mm"),
            text_value(&format!("{length:.1}")),
            text_value(&parts.join(", ")),
            text_value(&pages.join(", ")),
            Value::Bool(prj.strip_listed(strip, StripReport::TerminalStripOverview)),
        ];
        rows.push((values, terms.first().map(|t| (t.page, t.id))));
    }
    DerivedRows::new(DerivedKind::TerminalStrip, rows)
}

/// The elements of the strips on the rail in their order, a terminal leading to its symbol: its number on the strip,
/// what it is as shown and as `kind` (`terminal`, `spare`, `end_bracket`, `end_plate`, the same in every language), the
/// jumper at its first level, its width and where it sits along the strip (`place` as the line-up shows it), and whether
/// the line-up shows the strip (`listed`).
pub(super) fn strip_elements(prj: &Project) -> DerivedRows {
    let mut rows = Vec::new();
    for strip in strips::strip_tags(prj) {
        let numbers = strips::jumper_numbers(prj, &strip);
        let terms = strips::terminals(prj, &strip);
        let listed = prj.strip_listed(&strip, StripReport::TerminalLineup);
        let mut x = 0.0;
        for (i, e) in strips::strip_layout(prj, &strip).into_iter().enumerate() {
            let (title, kind, label, target) = match &e.kind {
                ElementKind::Terminal(l) => (tr("Terminal"), "terminal", l.clone(), terms.iter().find(|t| &t.label == l).map(|t| (t.page, t.id))),
                ElementKind::Spare(l) => (tr("Spare terminal"), "spare", l.clone(), None),
                ElementKind::EndBracket => (tr("End bracket"), "end_bracket", String::new(), None),
                ElementKind::EndPlate => (tr("End plate"), "end_plate", String::new(), None),
            };
            let jumper = e.at_level(1).and_then(|l| numbers.get(l)).filter(|j| **j > 0).map(|j| j.to_string()).unwrap_or_default();
            let values = vec![
                text_value(&strip),
                count((i + 1) as f64),
                text_value(title),
                text_value(kind),
                text_value(&label),
                number_value(&jumper),
                text_value(&e.part),
                measured(e.width, UnitGroup::Length, "mm"),
                text_value(&format!("{:.1}", e.width)),
                at_mm(x),
                at_mm(x + e.width),
                text_value(&format!("{:.1} – {:.1}", x, x + e.width)),
                Value::Bool(listed),
            ];
            x += e.width;
            rows.push((values, target));
        }
    }
    DerivedRows::new(DerivedKind::StripElement, rows)
}
