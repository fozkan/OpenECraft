//! The texts of the I/O points of a card in its symbol: address, description and location of the n-th one; and those of
//! the entries of a list property, which are repeated the same way.

use super::SymbolEditor;
use openecraft_core::block_format::lists::MAX_ENTRIES;
use openecraft_core::format_lang::{entry_text, split_entry, At};
use openecraft_core::geom::{p, P};
use openecraft_core::properties::{io_point, split_key, IO_ADDRESS, IO_DESCRIPTION, IO_LOCATION};
use openecraft_core::symbols::{Anchor, BlockAlign, BlockRow, Prim, PropertyBlock};
use openecraft_core::symlib::{self, Hit, UserSymbol};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::ui_kit;

/// The most I/O points a symbol shows: the indices of the properties.
const MAX: usize = 128;

/// How the texts of an I/O point are repeated for the following ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Repeat {
    /// The number of I/O points, the selected one included.
    pub points: usize,
    /// From one I/O point to the next, in mm.
    pub distance: P,
}

impl Default for Repeat {
    fn default() -> Self {
        Repeat { points: 8, distance: p(0.0, 5.0) }
    }
}

fn rows(prim: &Prim) -> &[BlockRow] {
    if let Prim::PropertyBlock(block) = prim.plain() { &block.rows } else { &[] }
}

fn numbers(prim: &Prim) -> impl Iterator<Item = usize> + '_ {
    rows(prim).iter().filter_map(|row| if let BlockRow::Property(key) = row { number(key) } else { None })
}

/// The key of a list and the place and part of its entry: `user.io`, `[2]`, `address`.
fn entry(key: &str) -> Option<(&str, Vec<At>, &str)> {
    let (list, rest) = key.split_at(key.find('[')?);
    let (at, part) = split_entry(rest)?;
    Some((list, at, part))
}

/// The number of the I/O point or of the entry of a list a key shows; none for an entry with a name.
fn number(key: &str) -> Option<usize> {
    match entry(key) {
        Some((_, at, _)) => if let Some(At::Number(n)) = at.first() { Some(*n) } else { None },
        None => io_point(key).map(|(_, n)| n),
    }
}

/// The key with its number raised by `by`; `None` for one without a number, or beyond the last there is.
fn raised(key: &str, by: usize) -> Option<String> {
    let n = number(key)? + by;
    match entry(key) {
        Some((list, mut at, part)) => (n <= MAX_ENTRIES).then(|| {
            at[0] = At::Number(n);
            format!("{list}{}", entry_text(&at, part))
        }),
        None => (n <= MAX).then(|| format!("{}[{n}]", split_key(key).0)),
    }
}

/// Whether the graphics show an entry of a list.
fn shows_entry(prim: &Prim) -> bool {
    rows(prim).iter().any(|row| matches!(row, BlockRow::Property(key) if number(key).is_some() && entry(key).is_some()))
}

/// What the symbol editor shows for such a text: there is no card to read.
pub fn sample(key: &str) -> Option<String> {
    if let Some((_, at, part)) = entry(key) {
        let places: Vec<String> = at.iter().map(|a| match a { At::Number(n) => n.to_string(), At::Name(name) => name.clone() }).collect();
        return Some(format!("{part} {}", places.join(".")));
    }
    let (base, n) = io_point(key)?;
    Some(match base {
        IO_ADDRESS => format!("I{}.{}", (n - 1) / 8, (n - 1) % 8),
        IO_LOCATION => format!("/1.{n}"),
        _ => tr_fmt!("Description {}", n),
    })
}

/// Adds the three texts of the I/O point after the last one the symbol shows, side by side from `at`, and selects them.
pub fn add(se: &mut SymbolEditor, u: &mut UserSymbol, at: P) {
    let shown = |prim: &Prim| rows(prim).iter().filter_map(|row| if let BlockRow::Property(key) = row { io_point(key).map(|(_, n)| n) } else { None }).max();
    let n = u.prims.iter().filter_map(shown).max().unwrap_or(0) + 1;
    if n > MAX {
        return;
    }
    let first = u.prims.len();
    for (key, x) in [(IO_ADDRESS, 0.0), (IO_DESCRIPTION, 12.0), (IO_LOCATION, 47.0)] {
        u.prims.push(Prim::PropertyBlock(PropertyBlock {
            rows: vec![BlockRow::Property(format!("{key}[{n}]"))],
            pos: at + p(x, 0.0), step: p(0.0, 3.0), size: 2.5, anchor: Anchor::Left, angle: 0.0, align: BlockAlign::Start, color: None,
        }));
    }
    se.group = (first..u.prims.len()).map(Hit::Prim).collect();
    se.hit = se.group.last().copied();
}

/// Copies the graphics of `group` for the following I/O points or entries of a list, `repeat.points` with the present one, each copy
/// `repeat.distance` further with the numbers of its points raised; connection points are not copied. Gives the copies.
pub fn repeat(u: &mut UserSymbol, group: &[Hit], repeat: Repeat) -> Vec<Hit> {
    let prims: Vec<Prim> = group.iter().filter_map(|h| if let Hit::Prim(i) = h { u.prims.get(*i).cloned() } else { None }).collect();
    let used: Vec<usize> = prims.iter().flat_map(numbers).collect();
    let (Some(low), Some(high)) = (used.iter().min(), used.iter().max()) else { return Vec::new() };
    // A selection with the texts of several points goes on after its last one.
    let span = high - low + 1;
    let first = u.prims.len();
    for k in 1..repeat.points {
        let more = |prim: &Prim| rows(prim).iter().all(|row| !matches!(row, BlockRow::Property(key) if number(key).is_some() && raised(key, k * span).is_none()));
        if !prims.iter().all(more) {
            break;
        }
        for prim in &prims {
            let mut copy = prim.clone();
            if let Prim::PropertyBlock(block) = copy.plain_mut() {
                for row in &mut block.rows {
                    if let BlockRow::Property(key) = row {
                        if let Some(next) = raised(key, k * span) {
                            *key = next;
                        }
                    }
                }
            }
            u.prims.push(copy);
            symlib::translate_hit(u, Hit::Prim(u.prims.len() - 1), repeat.distance * k as f32);
        }
    }
    (first..u.prims.len()).map(Hit::Prim).collect()
}

/// The card of a selection with such a text: repeats it for the following I/O points.
pub fn card(ui: &mut egui::Ui, se: &mut SymbolEditor, u: &mut UserSymbol, group: &[Hit]) {
    if !group.iter().any(|h| matches!(h, Hit::Prim(i) if u.prims.get(*i).is_some_and(|prim| numbers(prim).next().is_some()))) {
        return;
    }
    let list = group.iter().any(|h| matches!(h, Hit::Prim(i) if u.prims.get(*i).is_some_and(shows_entry)));
    ui_kit::card(ui, |ui| {
        ui_kit::card_header(ui, if list { tr("Entries of a list") } else { tr("I/O points") });
        let r = &mut se.io_repeat;
        crate::app::attrs::property_grid(ui, "io_repeat", |ui| {
            ui.label(if list { tr("Number of entries") } else { tr("Number of points") });
            ui.add(egui::DragValue::new(&mut r.points).range(2..=MAX).clamp_existing_to_range(false));
            ui.end_row();
            ui.label(tr("Distance"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut r.distance.x).speed(0.5).prefix("X "));
                ui.add(egui::DragValue::new(&mut r.distance.y).speed(0.5).prefix("Y "));
            });
            ui.end_row();
        });
        if ui.button(tr("Repeat")).on_hover_text(if list { tr("Copies the selection for the following entries of the list") } else { tr("Copies the selection for the following I/O points of the card") }).clicked() {
            let copies = repeat(u, group, *r);
            if !copies.is_empty() {
                se.group = group.iter().copied().chain(copies).collect();
            }
        }
    });
}

#[cfg(test)]
mod tests;
