//! The editing functions of `ops` as typed operations: instead of changing the project they
//! return the ops that do (`engine::TypedOp`, addressed by hidden ids), which a session
//! applies as one undo step that keeps the ids of what it creates, deletes and restores.

use super::*;
use crate::engine::{copy_objects, diff, page_ops, Op};

/// Runs `f` on a copy of the project and returns its result with the ops that turn the
/// project into what `f` made of it: the ops of everything `f` changed beyond the objects
/// of page `page` first (counters, library, parts: [`diff`]), then the ops of those objects.
/// `None` when ids of the page repeat.
pub fn emit<R>(prj: &Project, page: usize, f: impl FnOnce(&mut Project) -> R) -> Option<(R, Vec<Op>)> {
    let mut after = prj.clone();
    let result = f(&mut after);
    let typed = page_ops(prj.pages.get(page)?, after.pages.get(page)?)?;
    // Only the objects go through typed ops; the rest of the page stays with the other fields.
    copy_objects(&prj.pages[page], &mut after.pages[page]);
    let mut ops: Vec<Op> = diff(prj, &after).into_iter().map(Op::Typed).collect();
    ops.extend(typed.into_iter().map(Op::Typed));
    Some((result, ops))
}

/// [`new_symbol`] and the creation of the symbol: its id, with the ops.
pub fn place_symbol_ops(prj: &Project, page: usize, ctx: &PlaceCtx, def: &SymbolDef, pos: P, rot: u8, mirror: bool) -> Option<(u64, Vec<Op>)> {
    emit(prj, page, |p| {
        let s = new_symbol(p, page, ctx, def, pos, rot, mirror);
        let id = s.id;
        p.pages[page].symbols.push(s);
        id
    })
}

/// [`translate`] by `d`.
pub fn move_ops(prj: &Project, page: usize, sel: &BTreeSet<u64>, attached: &[(u64, bool)], d: P) -> Option<Vec<Op>> {
    emit(prj, page, |p| translate(&mut p.pages[page], sel, attached, d)).map(|(_, ops)| ops)
}

/// [`rotate`] the selection by a quarter turn.
pub fn rotate_ops(prj: &Project, page: usize, sel: &BTreeSet<u64>) -> Option<Vec<Op>> {
    emit(prj, page, |p| {
        let symbols = p.symbol_table();
        rotate(&symbols, &mut p.pages[page], sel)
    })
    .map(|(_, ops)| ops)
}

/// [`delete`] the selection.
pub fn delete_ops(prj: &Project, page: usize, sel: &BTreeSet<u64>) -> Option<Vec<Op>> {
    emit(prj, page, |p| delete(&mut p.pages[page], sel)).map(|(_, ops)| ops)
}

/// [`paste`] the clip: the ids of the new objects with the ops.
pub fn paste_ops(prj: &Project, page: usize, clip: &Clip, at: P) -> Option<(BTreeSet<u64>, Vec<Op>)> {
    paste_ops_as(prj, page, clip, at, PasteTags::New)
}

/// [`paste_ops`] with the tags of the devices there already as `tags` says ([`paste_as`]).
pub fn paste_ops_as(prj: &Project, page: usize, clip: &Clip, at: P, tags: impl Into<PasteRule>) -> Option<(BTreeSet<u64>, Vec<Op>)> {
    emit(prj, page, |p| paste_as(p, page, clip, at, tags).items)
}
