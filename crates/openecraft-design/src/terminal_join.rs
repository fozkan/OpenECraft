//! Joining marked terminals of a strip into multi-level terminals and splitting these again
//! (roadmap F08.6). A joined terminal keeps its designation and jumpers; its symbol gets the level
//! and the block it stands on ([`SymbolInst::level`], [`SymbolInst::block`]).

use openecraft_i18n::{tr, tr_fmt};
use crate::member_order::Members;
use crate::model::*;
use crate::strips::{self, Terminal, MAX_LEVEL};

/// The blocks on the rail that hold the marked `ids`, each with its terminals, bottom level first.
fn marked_blocks(prj: &Project, strip: &str, list: &[Terminal], ids: &[u64]) -> Result<Vec<Vec<Terminal>>, String> {
    if let Some(id) = ids.iter().find(|id| !list.iter().any(|t| t.id == **id)) {
        return Err(tr_fmt!("No terminal {} on strip {}", id, strip));
    }
    let units = Members::terminals(prj, list).units;
    let marked = units.into_iter().filter(|u| u.iter().any(|&i| ids.contains(&list[i].id)));
    Ok(marked
        .map(|u| {
            let mut block: Vec<Terminal> = u.into_iter().map(|i| list[i].clone()).collect();
            block.sort_by_key(|t| t.level);
            block
        })
        .collect())
}

/// Puts the terminals of each of `blocks` on the levels of one block, the first at the bottom, and
/// those of each of `groups` side by side at the place of the first of them. Refused, and nothing
/// changes, when two terminals would be one: the same designation on the same level.
fn set_blocks(prj: &mut Project, strip: &str, blocks: &[Vec<Terminal>], groups: &[Vec<Terminal>]) -> Result<(), String> {
    let before = strips::terminals(prj, strip);
    let mut old = Vec::new();
    for block in blocks {
        for (n, t) in block.iter().enumerate() {
            let s = &mut prj.pages[t.page].symbols[t.sym];
            old.push((t.page, t.sym, s.level, s.block));
            (s.level, s.block) = if n == 0 { (None, 0) } else { (Some(n as u8 + 1), block[0].id) };
        }
    }
    let after = strips::terminals(prj, strip);
    let touched = |id: u64| blocks.iter().flatten().any(|b| b.id == id);
    let all = strips::all_terminals(prj, strip);
    let twice = after.iter().find(|t| touched(t.id) && all.iter().any(|o| o.id != t.id && o.key == t.key)).map(|t| t.key.clone());
    if let Some(key) = twice {
        for (page, sym, level, block) in old {
            let s = &mut prj.pages[page].symbols[sym];
            (s.level, s.block) = (level, block);
        }
        return Err(tr_fmt!("{}: two terminals would be {}; number them first, so that every designation is there once", strip, key));
    }
    let mut order: Vec<&Terminal> = Vec::new();
    for t in &before {
        if order.iter().any(|o| o.id == t.id) {
            continue;
        }
        match groups.iter().find(|g| g.iter().any(|m| m.id == t.id)) {
            Some(g) => order.extend(g),
            None => order.push(t),
        }
    }
    if order.iter().map(|t| t.id).ne(after.iter().map(|t| t.id)) {
        let moved: Vec<bool> = order.iter().map(|t| groups.iter().flatten().any(|m| m.id == t.id)).collect();
        strips::store_order(prj, &order.iter().map(|t| (t.page, t.sym)).collect::<Vec<_>>(), &moved);
    }
    strips::areas::settle(prj, strip);
    Ok(())
}

/// Joins the marked terminals `ids` of `strip` into multi-level terminals, in strip order: all into
/// one (`levels`: `None`) or in groups of `levels`; what is left over stays or becomes single.
/// Marked blocks are joined with all their levels. `falling`: the first terminal of a group is on
/// the top level, else at the bottom. Returns the number of blocks made.
pub fn join(prj: &mut Project, strip: &str, ids: &[u64], levels: Option<u8>, falling: bool) -> Result<usize, String> {
    let list = strips::terminals(prj, strip);
    let all: Vec<Terminal> = marked_blocks(prj, strip, &list, ids)?.concat();
    let size = levels.map_or(all.len(), usize::from);
    if all.len() < 2 || size < 2 {
        return Err(tr("Mark at least two terminals to join").into());
    }
    if size > usize::from(MAX_LEVEL) {
        return Err(tr_fmt!("A terminal has at most {} levels", MAX_LEVEL));
    }
    let groups = all.chunks_exact(size);
    let count = groups.len();
    if count == 0 {
        return Err(tr_fmt!("Mark at least {} terminals for {} levels", size, size));
    }
    let mut blocks: Vec<Vec<Terminal>> = groups.clone().map(<[Terminal]>::to_vec).collect();
    if falling {
        blocks.iter_mut().for_each(|b| b.reverse());
    }
    blocks.extend(groups.remainder().iter().map(|t| vec![t.clone()]));
    set_blocks(prj, strip, &blocks, &blocks)?;
    Ok(count)
}

/// Splits the multi-level terminals of `strip` that hold a marked terminal of `ids` into single
/// ones, side by side from the bottom level on. Returns the number of blocks split.
pub fn split(prj: &mut Project, strip: &str, ids: &[u64]) -> Result<usize, String> {
    let list = strips::terminals(prj, strip);
    let blocks: Vec<Vec<Terminal>> = marked_blocks(prj, strip, &list, ids)?.into_iter().filter(|b| b.len() > 1).collect();
    let singles: Vec<Vec<Terminal>> = blocks.iter().flatten().map(|t| vec![t.clone()]).collect();
    if singles.is_empty() {
        return Err(tr("None of the marked terminals has several levels").into());
    }
    set_blocks(prj, strip, &singles, &blocks)?;
    Ok(blocks.len())
}
