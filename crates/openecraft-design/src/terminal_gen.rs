//! Terminals generated from a numbering pattern (roadmap F08.10): the designations of one terminal,
//! counted up for as many as wanted. They are on no page yet ([`Project::unplaced_functions`]) but on
//! their strip already, with their blocks: the rail, the bill of materials and the terminal diagram
//! show them, and each stays the same terminal when it is placed.

use crate::model::{Project, SymbolInst};
use crate::strips::{self, Terminal, MAX_LEVEL, MAX_SPARES};
use crate::{ops, properties};
use openecraft_i18n::{tr, tr_fmt};

/// What to generate: the designations of the first block, bottom level first, and how many blocks.
#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub designations: Vec<String>,
    pub count: u32,
    /// Every designation is a terminal of its own instead of a level of one block.
    pub single: bool,
}

impl Pattern {
    /// Reads designations separated by commas, semicolons or blanks: `1, 1a, 1b, 1PE`. A range that
    /// goes on after them says how many (`1, 1a, 1b, 1PE, 2-4PE`: up to the fourth), as does one of
    /// numbers alone (`1-6`); then `count` is 1.
    pub fn read(designations: &str, count: u32, single: bool) -> Result<Pattern, String> {
        let mut designations: Vec<String> = designations.split([',', ';', ' ']).map(str::trim).filter(|d| !d.is_empty()).map(String::from).collect();
        let Some(more) = range(&mut designations) else { return Ok(Pattern { designations, count, single }) };
        if count > 1 {
            return Err(tr("Give either a range or the number of terminals").into());
        }
        Ok(Pattern { designations, count: more.saturating_add(1), single })
    }

    /// The designations of every block, in order.
    fn blocks(&self) -> Result<Vec<Vec<String>>, String> {
        if self.designations.is_empty() {
            return Err(tr("Give at least one designation, e.g. 1 or 1, 1a, 1b, 1PE").into());
        }
        if self.count == 0 || u64::from(self.count) * self.designations.len() as u64 > u64::from(MAX_SPARES) {
            return Err(tr_fmt!("Between 1 and {} terminals can be generated at once", MAX_SPARES));
        }
        if !self.single && self.designations.len() > usize::from(MAX_LEVEL) {
            return Err(tr_fmt!("A terminal has at most {} levels", MAX_LEVEL));
        }
        if let Some(d) = self.designations.iter().find(|d| d.contains('@')) {
            return Err(tr_fmt!("{}: the level comes from the place in the pattern, not from the designation", d));
        }
        (0..self.count).map(|n| self.designations.iter().map(|d| counted(d, n)).collect()).collect()
    }
}

/// Takes the range at the end off `list` and gives how many terminals follow the first one.
fn range(list: &mut Vec<String>) -> Option<u32> {
    let last = list.last()?.clone();
    let number = |d: &str| {
        let digits = &d[d.find(|c: char| c.is_ascii_digit())?..];
        digits[..digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len())].parse::<u32>().ok()
    };
    if let [_] = list[..] {
        let (from, to) = last.split_once('-')?;
        let plain = |d: &str| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit());
        let more = number(to)?.checked_sub(number(from)?).filter(|_| plain(from) && plain(to))?;
        list[0] = from.to_string();
        return Some(more);
    }
    let (first, end) = (list[0].clone(), list[list.len() - 2].clone());
    let more = last.match_indices('-').find_map(|(at, _)| {
        let (from, to) = (&last[..at], &last[at + 1..]);
        let more = number(to)?.checked_sub(number(&end)?).filter(|n| *n > 0)?;
        (counted(&first, 1).ok()? == from && counted(&end, more).ok()? == to).then_some(more)
    })?;
    list.pop();
    Some(more)
}

/// `designation` with its first number counted up by `n`, as many digits as it has at least.
fn counted(designation: &str, n: u32) -> Result<String, String> {
    if n == 0 {
        return Ok(designation.to_string());
    }
    let start = designation.find(|c: char| c.is_ascii_digit()).ok_or_else(|| tr_fmt!("{} has no number to count up", designation))?;
    let rest = &designation[start..];
    let digits = &rest[..rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len())];
    let number = digits.parse::<u32>().ok().and_then(|v| v.checked_add(n)).ok_or_else(|| tr_fmt!("The number of {} is too large to count up", designation))?;
    Ok(format!("{}{:0width$}{}", &designation[..start], number, &rest[digits.len()..], width = digits.len()))
}

/// The designations [`generate`] would give `strip`, block by block, or why it would not.
pub fn plan(prj: &Project, strip: &str, pattern: &Pattern) -> Result<Vec<Vec<String>>, String> {
    let blocks = pattern.blocks()?;
    let mut taken: std::collections::HashSet<String> = strips::all_terminals(prj, strip).into_iter().map(|t| t.label).collect();
    if let Some(twice) = blocks.iter().flatten().find(|d| !taken.insert((*d).clone())) {
        return Err(tr_fmt!("{}: terminal {} would be there twice", strip, twice));
    }
    Ok(blocks)
}

/// Generates the terminals of `pattern` on `strip` without placing them, a new strip where there is
/// none of this tag; a designation with `PE` is a protective earth terminal. Gives the designations
/// block by block.
pub fn generate(prj: &mut Project, strip: &str, pattern: &Pattern) -> Result<Vec<Vec<String>>, String> {
    let blocks = plan(prj, strip, pattern)?;
    if !strips::strip_tags(prj).iter().any(|t| t == strip) {
        ops::add_strip(prj, strip)?;
    }
    let before = strips::all_terminals(prj, strip);
    let mut made = Vec::new();
    for block in &blocks {
        let mut base = 0;
        for (level, label) in (1u8..).zip(block) {
            let id = add(prj, strip, label, if pattern.single { 1 } else { level }, base)?;
            made.push(id);
            if base == 0 && !pattern.single {
                base = id;
            }
        }
    }
    let whole = if pattern.single { 1 } else { pattern.designations.len() };
    keep_together(prj, strip, &before, &made, whole);
    Ok(blocks)
}

fn add(prj: &mut Project, strip: &str, label: &str, level: u8, base: u64) -> Result<u64, String> {
    let sym = if label.contains("PE") { strips::PE_SYMBOL } else { "term" };
    let def = prj.symbol(sym).ok_or_else(|| tr_fmt!("Unknown symbol: {}", sym))?;
    let id = prj.new_id();
    let mut s = SymbolInst { id, label: label.to_string(), level: (level > 1).then_some(level), block: base, ..ops::symbol_preview(prj, &def) };
    s.set_tag(strip);
    properties::apply_default_scheme(prj, &mut s);
    prj.keep_unplaced(s, 0);
    Ok(id)
}

/// The new terminals take their places by designation, as a placed one does. Where that would take
/// the levels of a block apart, they stand at the end of the strip in the order of the pattern.
fn keep_together(prj: &mut Project, strip: &str, before: &[Terminal], made: &[u64], whole: usize) {
    let list = strips::all_terminals(prj, strip);
    let together = made.chunks(whole).all(|block| {
        let first = list.iter().position(|t| block.contains(&t.id)).unwrap_or_default();
        list[first..].iter().take(whole).all(|t| block.contains(&t.id))
    });
    if together {
        return;
    }
    let order: Vec<Terminal> = before.iter().chain(made.iter().filter_map(|id| list.iter().find(|t| t.id == *id))).cloned().collect();
    let moved: Vec<bool> = order.iter().map(|t| made.contains(&t.id)).collect();
    strips::store_order_of_all(prj, &order, &moved);
}

#[cfg(test)]
mod tests;
